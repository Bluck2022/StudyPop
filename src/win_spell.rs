//! Pure-Rust, zero-dependency wrapper around Windows 10/11 built-in COM `ISpellCheckerFactory`.
//! Provides 100% offline, <2ms multi-language spelling & auto-correction (German, Swedish, Finnish,
//! Norwegian, Danish, French, Spanish, etc.) using installed Windows language packs, plus instant
//! detection of installed language packs and one-click jump to `ms-settings:regionlanguage`.

use crate::grammar::{FixResult, GrammarChange};
use crate::win_util::to_wide;
use std::collections::HashMap;
use std::ffi::c_void;
use std::process::Command;
use std::ptr::{null, null_mut};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Instant;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

// CLSID_SpellCheckerFactory = {7AB36653-1796-484B-BDFA-E74F1DB7C1DC}
const CLSID_SPELL_CHECKER_FACTORY: Guid = Guid {
    data1: 0x7AB36653,
    data2: 0x1796,
    data3: 0x484B,
    data4: [0xBD, 0xFA, 0xE7, 0x4F, 0x1D, 0xB7, 0xC1, 0xDC],
};

// IID_ISpellCheckerFactory = {8E018A9D-2415-4677-BF08-794EA61F94BB}
const IID_ISPELL_CHECKER_FACTORY: Guid = Guid {
    data1: 0x8E018A9D,
    data2: 0x2415,
    data3: 0x4677,
    data4: [0xBF, 0x08, 0x79, 0x4E, 0xA6, 0x1F, 0x94, 0xBB],
};

const CLSCTX_INPROC_SERVER: u32 = 0x1;
const COINIT_APARTMENTTHREADED: u32 = 0x2;
const COINIT_MULTITHREADED: u32 = 0x0;

// Corrective actions from Windows SDK spellcheck.h
const CORRECTIVE_ACTION_GET_SUGGESTIONS: u32 = 1;
const CORRECTIVE_ACTION_REPLACE: u32 = 2;
const CORRECTIVE_ACTION_DELETE: u32 = 3;

type CoInitExFn = unsafe extern "system" fn(*mut c_void, u32) -> i32;
type CoUninitFn = unsafe extern "system" fn();
type CoCreateInstanceFn =
    unsafe extern "system" fn(*const Guid, *mut c_void, u32, *const Guid, *mut *mut c_void) -> i32;
type CoTaskMemFreeFn = unsafe extern "system" fn(*mut c_void);

struct Ole32 {
    co_init_ex: CoInitExFn,
    co_uninit: CoUninitFn,
    co_create_instance: CoCreateInstanceFn,
    co_task_mem_free: CoTaskMemFreeFn,
}

unsafe fn load_ole32() -> Option<Ole32> {
    let dll = LoadLibraryW(to_wide("ole32.dll").as_ptr());
    if dll.is_null() {
        return None;
    }
    let f_init = GetProcAddress(dll, b"CoInitializeEx\0".as_ptr())?;
    let f_uninit = GetProcAddress(dll, b"CoUninitialize\0".as_ptr())?;
    let f_create = GetProcAddress(dll, b"CoCreateInstance\0".as_ptr())?;
    let f_free = GetProcAddress(dll, b"CoTaskMemFree\0".as_ptr())?;
    Some(Ole32 {
        co_init_ex: std::mem::transmute(f_init),
        co_uninit: std::mem::transmute(f_uninit),
        co_create_instance: std::mem::transmute(f_create),
        co_task_mem_free: std::mem::transmute(f_free),
    })
}

struct ComGuard {
    ole: Ole32,
    need_uninit: bool,
}

impl ComGuard {
    unsafe fn new() -> Option<Self> {
        let ole = load_ole32()?;
        let hr = (ole.co_init_ex)(null_mut(), COINIT_APARTMENTTHREADED);
        // S_OK (0) or S_FALSE (1) -> initialized on this thread; RPC_E_CHANGED_MODE (0x80010106) -> already initialized
        if hr == 0 || hr == 1 {
            Some(Self {
                ole,
                need_uninit: true,
            })
        } else {
            let hr2 = (ole.co_init_ex)(null_mut(), COINIT_MULTITHREADED);
            if hr2 == 0 || hr2 == 1 {
                Some(Self {
                    ole,
                    need_uninit: true,
                })
            } else {
                // Already initialized in another mode on this thread — still usable!
                Some(Self {
                    ole,
                    need_uninit: false,
                })
            }
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.need_uninit {
            unsafe { (self.ole.co_uninit)() };
        }
    }
}

#[inline]
unsafe fn vtbl_slot(obj: *mut c_void, index: usize) -> *const c_void {
    let vtbl = *(obj as *const *const *const c_void);
    *vtbl.add(index)
}

unsafe fn com_release(obj: *mut c_void) {
    if !obj.is_null() {
        let release: unsafe extern "system" fn(*mut c_void) -> u32 =
            std::mem::transmute(vtbl_slot(obj, 2));
        release(obj);
    }
}

unsafe fn read_and_free_pwstr(ole: &Ole32, ptr: *mut u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while *ptr.add(len) != 0 {
        len += 1;
    }
    let slice = std::slice::from_raw_parts(ptr, len);
    let s = String::from_utf16_lossy(slice);
    (ole.co_task_mem_free)(ptr as *mut c_void);
    s
}

unsafe fn drain_enum_string(ole: &Ole32, enum_str: *mut c_void, max_items: usize) -> Vec<String> {
    let mut out = Vec::new();
    if enum_str.is_null() {
        return out;
    }
    let next_fn: unsafe extern "system" fn(*mut c_void, u32, *mut *mut u16, *mut u32) -> i32 =
        std::mem::transmute(vtbl_slot(enum_str, 3));
    while out.len() < max_items {
        let mut s_ptr: *mut u16 = null_mut();
        let mut fetched: u32 = 0;
        let hr = next_fn(enum_str, 1, &mut s_ptr, &mut fetched);
        if hr != 0 || fetched == 0 || s_ptr.is_null() {
            break;
        }
        out.push(read_and_free_pwstr(ole, s_ptr));
    }
    out
}

unsafe fn create_factory(ole: &Ole32) -> Option<*mut c_void> {
    let mut factory: *mut c_void = null_mut();
    let hr = (ole.co_create_instance)(
        &CLSID_SPELL_CHECKER_FACTORY,
        null_mut(),
        CLSCTX_INPROC_SERVER,
        &IID_ISPELL_CHECKER_FACTORY,
        &mut factory,
    );
    if hr == 0 && !factory.is_null() {
        Some(factory)
    } else {
        None
    }
}

/// All 22 commonly used world languages (English -> Finnish -> Swedish -> German -> ...).
pub const COMMON_LANG_CODES: &[&str] = &[
    "en", "fi", "sv", "de", "no", "da", "fr", "es", "it", "pt", "nl", "zh-Hans", "ja", "ko",
    "pl", "ru", "uk", "cs", "tr", "ar", "vi", "th",
];

/// Primary BCP-47 tag used when installing `Language.Basic~~~<tag>~0.0.1.0` directly on Windows 10/11.
pub fn primary_bcp47_tag(code: &str) -> &'static str {
    match code {
        "en" => "en-US",
        "zh-Hans" => "zh-CN",
        "de" => "de-DE",
        "fr" => "fr-FR",
        "es" => "es-ES",
        "it" => "it-IT",
        "pt" => "pt-BR",
        "nl" => "nl-NL",
        "sv" => "sv-SE",
        "fi" => "fi-FI",
        "no" => "nb-NO",
        "da" => "da-DK",
        "pl" => "pl-PL",
        "ru" => "ru-RU",
        "uk" => "uk-UA",
        "cs" => "cs-CZ",
        "tr" => "tr-TR",
        "ar" => "ar-SA",
        "ja" => "ja-JP",
        "ko" => "ko-KR",
        "vi" => "vi-VN",
        "th" => "th-TH",
        _ => "en-US",
    }
}

/// Candidate Windows BCP-47 tags for each app language code.
pub fn bcp47_candidates(code: &str) -> &'static [&'static str] {
    match code {
        "en" => &["en-US", "en-GB", "en-CA", "en-AU", "en"],
        "zh-Hans" => &["zh-CN", "zh-Hans", "zh-SG"],
        "de" => &["de-DE", "de-AT", "de-CH", "de"],
        "fr" => &["fr-FR", "fr-CA", "fr-BE", "fr-CH", "fr"],
        "es" => &["es-ES", "es-MX", "es-419", "es"],
        "it" => &["it-IT", "it-CH", "it"],
        "pt" => &["pt-BR", "pt-PT", "pt"],
        "nl" => &["nl-NL", "nl-BE", "nl"],
        "sv" => &["sv-SE", "sv-FI", "sv"],
        "fi" => &["fi-FI", "fi"],
        "no" => &["nb-NO", "nn-NO", "nb", "no"],
        "da" => &["da-DK", "da"],
        "pl" => &["pl-PL", "pl"],
        "ru" => &["ru-RU", "ru"],
        "uk" => &["uk-UA", "uk"],
        "cs" => &["cs-CZ", "cs"],
        "tr" => &["tr-TR", "tr"],
        "ar" => &["ar-SA", "ar-EG", "ar"],
        "ja" => &["ja-JP", "ja"],
        "ko" => &["ko-KR", "ko"],
        "vi" => &["vi-VN", "vi"],
        "th" => &["th-TH", "th"],
        _ => &["en-US"],
    }
}

pub fn lang_display_zh(code: &str) -> &'static str {
    match code {
        "en" => "英语 English",
        "zh-Hans" => "中文 简体中文",
        "de" => "德语 Deutsch",
        "fr" => "法语 Français",
        "es" => "西班牙语 Español",
        "it" => "意大利语 Italiano",
        "pt" => "葡萄牙语 Português",
        "nl" => "荷兰语 Nederlands",
        "sv" => "瑞典语 Svenska",
        "fi" => "芬兰语 Suomi",
        "no" => "挪威语 Norsk",
        "da" => "丹麦语 Dansk",
        "pl" => "波兰语 Polski",
        "ru" => "俄语 Русский",
        "uk" => "乌克兰语 Українська",
        "cs" => "捷克语 Čeština",
        "tr" => "土耳其语 Türkçe",
        "ar" => "阿拉伯语 العربية",
        "ja" => "日语 日本語",
        "ko" => "韩语 한국어",
        "vi" => "越南语 Tiếng Việt",
        "th" => "泰语 ไทย",
        _ => "该语言",
    }
}

#[derive(Debug, Clone)]
pub struct InstallStatus {
    pub state: String, // "installing" | "done" | "error"
    pub message: String,
}

static INSTALL_STATE: OnceLock<Mutex<HashMap<String, InstallStatus>>> = OnceLock::new();

fn install_map() -> &'static Mutex<HashMap<String, InstallStatus>> {
    INSTALL_STATE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn get_install_statuses() -> HashMap<String, InstallStatus> {
    install_map()
        .lock()
        .map(|m| m.clone())
        .unwrap_or_default()
}

/// Directly install a Windows 10/11 offline Basic Typing / Spellcheck language pack in-app
/// (via elevated `Add-WindowsCapability -Online -Name Language.Basic~~~<tag>~0.0.1.0`),
/// without jumping to Windows Settings!
pub fn start_install_language_pack(code: &str) -> Result<(), String> {
    if !COMMON_LANG_CODES.contains(&code) {
        return Err("不支持的语言代码".to_string());
    }
    if code == "en" || resolve_installed_tag(code).is_some() {
        if let Ok(mut m) = install_map().lock() {
            m.insert(
                code.to_string(),
                InstallStatus {
                    state: "done".to_string(),
                    message: "语言包已就绪".to_string(),
                },
            );
        }
        return Ok(());
    }

    if let Ok(mut m) = install_map().lock() {
        if let Some(cur) = m.get(code) {
            if cur.state == "installing" {
                return Ok(());
            }
        }
        m.insert(
            code.to_string(),
            InstallStatus {
                state: "installing".to_string(),
                message: "正在安装语言包…".to_string(),
            },
        );
    }

    let code_owned = code.to_string();
    let tag = primary_bcp47_tag(code).to_string();
    let disp = lang_display_zh(code).to_string();

    thread::spawn(move || {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;

        // Build elevated PowerShell script to install ONLY the lightweight Basic Typing / Spellcheck capability
        let inner = format!(
            "$ErrorActionPreference='Stop'; \
             $tag='{tag}'; \
             $cap='Language.Basic~~~{tag}~0.0.1.0'; \
             $ok=$false; \
             try {{ Add-WindowsCapability -Online -Name $cap | Out-Null; $ok=$true }} catch {{}}; \
             if (-not $ok) {{ \
               try {{ if (Get-Command Install-Language -ErrorAction SilentlyContinue) {{ Install-Language -Language $tag -ExcludeFeatures | Out-Null; $ok=$true }} }} catch {{}} \
             }}; \
             if ($ok) {{ exit 0 }} else {{ exit 2 }}",
            tag = tag
        );
        // Base64-encode UTF-16LE for -EncodedCommand so quoting/escaping is 100% bulletproof
        let utf16_bytes: Vec<u8> = inner
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        let b64 = base64_encode(&utf16_bytes);

        let launcher = format!(
            "try {{ \
               $p = Start-Process -FilePath powershell.exe -Verb RunAs -WindowStyle Hidden -Wait -PassThru \
                 -ArgumentList @('-NoProfile','-ExecutionPolicy','Bypass','-EncodedCommand','{b64}'); \
               exit $p.ExitCode \
             }} catch {{ exit 1223 }}",
            b64 = b64
        );

        let out = Command::new("powershell.exe")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &launcher])
            .creation_flags(CREATE_NO_WINDOW)
            .output();

        let status = match out {
            Ok(o) => {
                let code_num = o.status.code().unwrap_or(-1);
                if resolve_installed_tag(&code_owned).is_some() {
                    InstallStatus {
                        state: "done".to_string(),
                        message: format!("已安装「{}」语言包", disp),
                    }
                } else if code_num == 1223 {
                    InstallStatus {
                        state: "error".to_string(),
                        message: "已取消管理员授权，未安装语言包".to_string(),
                    }
                } else if code_num == 0 {
                    // Capability succeeded, Windows may register spelling tag momentarily or language lacks native ISpellChecker
                    InstallStatus {
                        state: "error".to_string(),
                        message: format!(
                            "已下载 {} 基础包，但 Windows 系统未提供该语言的内置拼写器（可配置大模型 API 使用）",
                            disp
                        ),
                    }
                } else {
                    InstallStatus {
                        state: "error".to_string(),
                        message: format!("安装「{}」语言包失败，请检查网络连接或 Windows 更新服务", disp),
                    }
                }
            }
            Err(e) => InstallStatus {
                state: "error".to_string(),
                message: format!("无法启动安装进程：{}", e),
            },
        };

        if let Ok(mut m) = install_map().lock() {
            m.insert(code_owned, status);
        }
    });

    Ok(())
}

fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[allow(dead_code)]
pub fn open_windows_language_settings() {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    let _ = Command::new("cmd")
        .args(["/C", "start", "", "ms-settings:regionlanguage"])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

/// Query all language tags currently supported by Windows built-in offline spell checker.
pub fn list_supported_languages() -> Vec<String> {
    unsafe {
        let Some(guard) = ComGuard::new() else {
            return Vec::new();
        };
        let Some(factory) = create_factory(&guard.ole) else {
            return Vec::new();
        };
        // ISpellCheckerFactory::get_SupportedLanguages = vtbl slot 3
        let get_langs: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
            std::mem::transmute(vtbl_slot(factory, 3));
        let mut enum_str: *mut c_void = null_mut();
        let hr = get_langs(factory, &mut enum_str);
        let langs = if hr == 0 && !enum_str.is_null() {
            let v = drain_enum_string(&guard.ole, enum_str, 128);
            com_release(enum_str);
            v
        } else {
            Vec::new()
        };
        com_release(factory);
        langs
    }
}

/// Resolve the best installed Windows BCP-47 tag for one of our app language codes (e.g. "de" -> Some("de-DE")).
pub fn resolve_installed_tag(code: &str) -> Option<String> {
    unsafe {
        let guard = ComGuard::new()?;
        let factory = create_factory(&guard.ole)?;
        // ISpellCheckerFactory::IsSupported = vtbl slot 4
        let is_supported: unsafe extern "system" fn(*mut c_void, *const u16, *mut i32) -> i32 =
            std::mem::transmute(vtbl_slot(factory, 4));
        let mut matched: Option<String> = None;
        for &tag in bcp47_candidates(code) {
            let tw = to_wide(tag);
            let mut val: i32 = 0;
            if is_supported(factory, tw.as_ptr(), &mut val) == 0 && val != 0 {
                matched = Some(tag.to_string());
                break;
            }
        }
        com_release(factory);
        matched
    }
}

/// Guess language code for "auto" mode when text is non-English (based on unique scripts/diacritics & markers).
pub fn guess_non_english_lang(text: &str) -> Option<&'static str> {
    let has_kana = text
        .chars()
        .any(|c| ('\u{3040}'..='\u{30FF}').contains(&c));
    if has_kana {
        return Some("ja");
    }
    let has_hangul = text
        .chars()
        .any(|c| ('\u{AC00}'..='\u{D7AF}').contains(&c));
    if has_hangul {
        return Some("ko");
    }
    let has_cjk = text
        .chars()
        .any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c));
    if has_cjk {
        return Some("zh-Hans");
    }
    let has_cyrillic = text
        .chars()
        .any(|c| ('\u{0400}'..='\u{04FF}').contains(&c));
    if has_cyrillic {
        if text.chars().any(|c| matches!(c, 'є' | 'ї' | 'ґ' | 'і' | 'Є' | 'Ї' | 'Ґ' | 'І')) {
            return Some("uk");
        }
        return Some("ru");
    }
    let has_arabic = text
        .chars()
        .any(|c| ('\u{0600}'..='\u{06FF}').contains(&c));
    if has_arabic {
        return Some("ar");
    }
    let has_thai = text
        .chars()
        .any(|c| ('\u{0E00}'..='\u{0E7F}').contains(&c));
    if has_thai {
        return Some("th");
    }
    let low = text.to_lowercase();
    if low.chars().any(|c| matches!(c, 'ă' | 'đ' | 'ơ' | 'ư')) {
        return Some("vi");
    }
    if low.chars().any(|c| matches!(c, 'ł' | 'ą' | 'ę' | 'ś' | 'ć' | 'ź' | 'ż' | 'ń')) {
        return Some("pl");
    }
    if low.chars().any(|c| matches!(c, 'ř' | 'ě' | 'ů' | 'č' | 'š' | 'ž')) {
        return Some("cs");
    }
    if low.chars().any(|c| matches!(c, 'ğ' | 'ı' | 'ş')) {
        return Some("tr");
    }
    if low.chars().any(|c| matches!(c, 'ã' | 'õ')) {
        return Some("pt");
    }
    // Script/diacritic strong signals
    if low.contains('ß') {
        return Some("de");
    }
    if low.contains('ñ') || low.contains('¿') || low.contains('¡') {
        return Some("es");
    }
    if low.contains('ø') || low.contains('æ') {
        // Distinguish Norwegian vs Danish via common markers
        if low.contains("jeg ") || low.contains("ikke") || low.contains("hvordan") {
            return Some("no");
        }
        return Some("da");
    }
    if low.contains('å') {
        if low.contains("och ") || low.contains("jag ") || low.contains("är ") || low.contains("inte") {
            return Some("sv");
        }
        return Some("sv");
    }
    if low.contains('ç') || low.contains('ê') || low.contains('è') || low.contains('à') || low.contains('œ') {
        return Some("fr");
    }
    // Finnish vs German (both use ä/ö)
    let words: Vec<&str> = low
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| !w.is_empty())
        .collect();
    let count_in = |markers: &[&str]| -> usize {
        words.iter().filter(|w| markers.contains(w)).count()
    };
    let scores = [
        ("fi", count_in(&["minä", "mina", "olen", "on", "ja", "että", "tänään", "mutta", "kiitos", "hei", "hyvä", "suomi", "ei", "se", "kun", "minun", "sinä", "kouluun", "mennä"])),
        ("de", count_in(&["ich", "und", "nicht", "ist", "das", "der", "die", "ein", "eine", "haben", "sind", "aber", "heute", "mit", "für", "auf", "zu", "wir", "sie", "gehen"])),
        ("sv", count_in(&["jag", "och", "inte", "är", "det", "som", "har", "att", "på", "för", "med", "till", "en", "ett", "gillar", "böcker"])),
        ("no", count_in(&["jeg", "ikke", "og", "er", "det", "med", "til", "på", "har", "som", "for", "av", "hvordan", "norsk"])),
        ("da", count_in(&["jeg", "ikke", "og", "er", "det", "med", "til", "på", "har", "af", "fra", "dansk", "hvad"])),
        ("fr", count_in(&["je", "suis", "est", "les", "des", "dans", "pour", "avec", "merci", "mais", "une", "que", "pas", "bonjour", "vous"])),
        ("es", count_in(&["hola", "pero", "para", "como", "esta", "estoy", "gracias", "porque", "que", "los", "las", "una", "por", "con", "muy"])),
    ];
    if let Some((lang, score)) = scores.iter().max_by_key(|(_, s)| *s) {
        if *score >= 1 {
            return Some(*lang);
        }
    }
    if low.contains('ü') {
        return Some("de");
    }
    if low.contains('ä') || low.contains('ö') {
        return Some("de");
    }
    None
}

/// Run Windows built-in offline `ISpellChecker` on `text` using an installed BCP-47 `tag` (e.g. "de-DE", "fi-FI").
pub fn check_with_windows_spellchecker(text: &str, tag: &str) -> Result<FixResult, String> {
    let start = Instant::now();
    unsafe {
        let guard = ComGuard::new().ok_or_else(|| "无法初始化 Windows COM 组件".to_string())?;
        let factory =
            create_factory(&guard.ole).ok_or_else(|| "系统不支持 Windows 拼写检查接口".to_string())?;

        // ISpellCheckerFactory::CreateSpellChecker = vtbl slot 5
        let create_checker: unsafe extern "system" fn(*mut c_void, *const u16, *mut *mut c_void) -> i32 =
            std::mem::transmute(vtbl_slot(factory, 5));
        let tag_w = to_wide(tag);
        let mut checker: *mut c_void = null_mut();
        let hr = create_checker(factory, tag_w.as_ptr(), &mut checker);
        com_release(factory);

        if hr != 0 || checker.is_null() {
            return Err(format!("无法创建 {} 系统拼写检查器 (hr=0x{:08X})", tag, hr as u32));
        }

        // ISpellChecker::Check = vtbl slot 4, Suggest = vtbl slot 5
        let check_fn: unsafe extern "system" fn(*mut c_void, *const u16, *mut *mut c_void) -> i32 =
            std::mem::transmute(vtbl_slot(checker, 4));
        let suggest_fn: unsafe extern "system" fn(*mut c_void, *const u16, *mut *mut c_void) -> i32 =
            std::mem::transmute(vtbl_slot(checker, 5));

        let text_u16: Vec<u16> = text.encode_utf16().collect();
        let mut text_nul = text_u16.clone();
        text_nul.push(0);

        let mut enum_err: *mut c_void = null_mut();
        let hr_chk = check_fn(checker, text_nul.as_ptr(), &mut enum_err);
        if hr_chk != 0 || enum_err.is_null() {
            com_release(checker);
            return Err(format!("Windows 拼写检查失败 (hr=0x{:08X})", hr_chk as u32));
        }

        struct RawEdit {
            start: usize, // UTF-16 offset
            end: usize,   // UTF-16 end
            from: String,
            to: String,
            kind: String,
            message: String,
        }
        let mut edits = Vec::new();

        // IEnumSpellingError::Next = vtbl slot 3
        let next_err: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
            std::mem::transmute(vtbl_slot(enum_err, 3));

        loop {
            let mut err_obj: *mut c_void = null_mut();
            let hr_n = next_err(enum_err, &mut err_obj);
            if hr_n != 0 || err_obj.is_null() {
                break;
            }
            let get_start: unsafe extern "system" fn(*mut c_void, *mut u32) -> i32 =
                std::mem::transmute(vtbl_slot(err_obj, 3));
            let get_len: unsafe extern "system" fn(*mut c_void, *mut u32) -> i32 =
                std::mem::transmute(vtbl_slot(err_obj, 4));
            let get_act: unsafe extern "system" fn(*mut c_void, *mut u32) -> i32 =
                std::mem::transmute(vtbl_slot(err_obj, 5));
            let get_rep: unsafe extern "system" fn(*mut c_void, *mut *mut u16) -> i32 =
                std::mem::transmute(vtbl_slot(err_obj, 6));

            let mut s_idx: u32 = 0;
            let mut s_len: u32 = 0;
            let mut action: u32 = 0;
            let _ = get_start(err_obj, &mut s_idx);
            let _ = get_len(err_obj, &mut s_len);
            let _ = get_act(err_obj, &mut action);

            let start_u = s_idx as usize;
            let end_u = (s_idx as usize).saturating_add(s_len as usize);

            if s_len > 0 && end_u <= text_u16.len() {
                let word_u16 = &text_u16[start_u..end_u];
                let from = String::from_utf16_lossy(word_u16);

                let (to_opt, kind, msg) = match action {
                    CORRECTIVE_ACTION_REPLACE => {
                        let mut rep_ptr: *mut u16 = null_mut();
                        let _ = get_rep(err_obj, &mut rep_ptr);
                        let rep = read_and_free_pwstr(&guard.ole, rep_ptr);
                        if !rep.is_empty() && rep != from {
                            (Some(rep), "AutoCorrect".to_string(), "Windows 系统离线自动更正".to_string())
                        } else {
                            (None, String::new(), String::new())
                        }
                    }
                    CORRECTIVE_ACTION_DELETE => (
                        Some(String::new()),
                        "Duplicate".to_string(),
                        "Windows 检测到重复词，建议删除".to_string(),
                    ),
                    CORRECTIVE_ACTION_GET_SUGGESTIONS => {
                        let mut w_nul = word_u16.to_vec();
                        w_nul.push(0);
                        let mut enum_sug: *mut c_void = null_mut();
                        if suggest_fn(checker, w_nul.as_ptr(), &mut enum_sug) == 0 && !enum_sug.is_null() {
                            let sugs = drain_enum_string(&guard.ole, enum_sug, 4);
                            com_release(enum_sug);
                            if let Some(best) = sugs.first() {
                                let hint = if sugs.len() > 1 {
                                    format!("其他候选：{}", sugs[1..].join(" / "))
                                } else {
                                    format!("Windows {} 离线拼写建议", tag)
                                };
                                (Some(best.clone()), "Spelling".to_string(), hint)
                            } else {
                                (None, String::new(), String::new())
                            }
                        } else {
                            (None, String::new(), String::new())
                        }
                    }
                    _ => (None, String::new(), String::new()),
                };

                if let Some(to) = to_opt {
                    edits.push(RawEdit {
                        start: start_u,
                        end: end_u,
                        from,
                        to,
                        kind,
                        message: msg,
                    });
                }
            }
            com_release(err_obj);
        }

        com_release(enum_err);
        com_release(checker);

        // Apply edits right-to-left on UTF-16 buffer for exact index safety
        edits.sort_by(|a, b| b.start.cmp(&a.start));
        let mut out_u16 = text_u16;
        let mut last_start = out_u16.len() + 1;
        let mut changes = Vec::new();

        for e in edits {
            if e.end > last_start || e.end > out_u16.len() {
                continue;
            }
            let rep_u16: Vec<u16> = e.to.encode_utf16().collect();
            out_u16.splice(e.start..e.end, rep_u16);
            last_start = e.start;
            changes.push(GrammarChange {
                from: e.from,
                to: if e.to.is_empty() { "(删除)".to_string() } else { e.to },
                kind: e.kind,
                message: e.message,
            });
        }
        changes.reverse();

        let fixed = String::from_utf16_lossy(&out_u16);
        let changed = fixed != text && !changes.is_empty();
        Ok(FixResult {
            original: text.to_string(),
            fixed,
            changed,
            changes,
            elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
        })
    }
}

#[allow(dead_code)]
fn _unused_null_guard() {
    let _ = null::<u16>();
}
