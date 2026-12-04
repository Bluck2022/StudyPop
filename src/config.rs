#![allow(dead_code)]
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct PopupDim {
    pub w: u32,
    pub h: u32,
}

impl Default for PopupDim {
    fn default() -> Self {
        Self { w: 460, h: 520 }
    }
}

impl PopupDim {
    pub fn clamped(&self) -> (i32, i32) {
        (self.w.clamp(360, 1200) as i32, self.h.clamp(340, 960) as i32)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PopupSizeConfig {
    pub mode: String, // "auto" | "custom"
    pub text: PopupDim,
    pub visual: PopupDim,
    pub interactive: PopupDim,
    pub code: PopupDim,
    pub deck_overrides: BTreeMap<String, PopupDim>,
}

impl Default for PopupSizeConfig {
    fn default() -> Self {
        Self {
            mode: "auto".to_string(),
            text: PopupDim { w: 460, h: 520 },
            visual: PopupDim { w: 640, h: 620 },
            interactive: PopupDim { w: 500, h: 640 },
            code: PopupDim { w: 620, h: 580 },
            deck_overrides: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub ui_lang: String, // "auto" | "zh" | "en" | "fi" | "sv" | "de" | "fr" | "es" | "ja"
    pub dialect: String,
    pub grammar_lang: String, // "auto" | "en" | "de" | "fr" | "es" | "sv" | "da" | "no" | "fi" | "ja" | "ko" | "zh-Hans"
    pub auto_mode: String, // "bubble" | "auto" | "off"
    pub auto_check_delay_ms: u32, // Typing pause debounce before auto-proofread (300..=10000 ms, default 1500)
    pub auto_select_all: bool,
    pub show_toast: bool,
    pub toast_seconds: f64,
    pub translate_target: String,
    pub translate_provider: String, // "auto" | "openai"
    pub translate_keep_open: bool,
    pub llm_base_url: String,
    pub llm_api_key: String,
    pub llm_model: String,
    pub lookup_hotkey: String, // Any custom combo, default "Ctrl+Q"
    pub lookup_target_lang: String, // "auto" (foreign<->zh-Hans) or any of the 22 supported languages
    pub default_save_deck: String, // Default deck when saving via hotkey / translate bar
    pub popup_enabled: bool,
    pub popup_interval_minutes: f64,
    pub popup_batch_size: usize,
    pub popup_deck: String,        // Legacy single deck ("ALL" or path)
    pub popup_decks: Vec<String>,  // Multi-select decks (empty = ALL decks)
    pub popup_mode: String,        // "smart" (due first, then cycle practice) | "due_only" (strict SRS)
    pub popup_position: String,    // "bottom_right" (default, always bottom-right) | "center"
    pub popup_auto_speak: bool,    // Auto-speak word/sentence cards when popup opens or advances
    pub popup_sizes: PopupSizeConfig, // Per-category & per-deck popup dimensions
    pub tts_voices: BTreeMap<String, String>, // Per-language preferred voice name (empty = auto Edge Natural)
    pub tts_rate: f64,             // Speech rate (0.6 ~ 1.5, default 0.95)
    pub analytics_consent: bool,   // Anonymous UTC daily active heartbeat consent (user toggleable)
    pub remote_config_url: String, // Static remote version config URL (default: https://update.juhani.top/config/studypop/windows/x64/stable.json)
}

impl AppConfig {
    /// Resolve target logical popup size (width, height) for a specific flashcard.
    /// Priority: explicit deck override (exact or closest parent deck) -> category preset (auto or custom).
    pub fn resolve_popup_size(&self, card: &crate::vocab::VocabCard) -> (i32, i32) {
        let deck = crate::vocab::normalize_deck(&card.deck);
        if !self.popup_sizes.deck_overrides.is_empty() {
            // Check exact match first, then walk up parent decks (A::B::C -> A::B -> A)
            let mut cur = deck.as_str();
            loop {
                if let Some(dim) = self.popup_sizes.deck_overrides.get(cur) {
                    return dim.clamped();
                }
                match cur.rfind("::") {
                    Some(pos) => cur = &cur[..pos],
                    None => break,
                }
            }
        }

        let k = card.kind.as_str();
        let is_visual = matches!(
            k,
            "image_card" | "mandala" | "image_occlusion" | "error_book" | "video"
        ) || !card.front_image.is_empty()
            || !card.back_image.is_empty()
            || !card.video_file.is_empty();
        let is_interactive = matches!(
            k,
            "mcq" | "multi_mcq" | "true_false" | "ordering" | "matching"
        );
        let is_code = matches!(k, "code" | "math" | "scenario");

        if self.popup_sizes.mode == "custom" {
            if is_visual {
                self.popup_sizes.visual.clamped()
            } else if is_interactive {
                self.popup_sizes.interactive.clamped()
            } else if is_code {
                self.popup_sizes.code.clamped()
            } else {
                self.popup_sizes.text.clamped()
            }
        } else if is_visual {
            (640, 620)
        } else if is_interactive {
            (500, 640)
        } else if is_code {
            (620, 580)
        } else {
            (460, 520)
        }
    }

    /// Effective list of selected popup decks (empty Vec = ALL decks; vec!["__NONE__"] = none selected).
    pub fn effective_popup_decks(&self) -> Vec<String> {
        if !self.popup_decks.is_empty() {
            if self.popup_decks.iter().any(|s| {
                let t = s.trim();
                t == "__NONE__" || t == "NONE"
            }) {
                return vec!["__NONE__".to_string()];
            }
            let cleaned: Vec<String> = self
                .popup_decks
                .iter()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty() && s != "ALL")
                .collect();
            return cleaned;
        }
        let legacy = self.popup_deck.trim();
        if legacy == "__NONE__" || legacy == "NONE" {
            return vec!["__NONE__".to_string()];
        }
        if !legacy.is_empty() && legacy != "ALL" {
            return vec![legacy.to_string()];
        }
        Vec::new()
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            ui_lang: "auto".to_string(),
            dialect: "American".to_string(),
            grammar_lang: "auto".to_string(),
            auto_mode: "bubble".to_string(),
            auto_check_delay_ms: 1500,
            auto_select_all: true,
            show_toast: true,
            toast_seconds: 3.5,
            translate_target: "en".to_string(),
            translate_provider: "auto".to_string(),
            translate_keep_open: false,
            llm_base_url: "https://api.deepseek.com/v1".to_string(),
            llm_api_key: String::new(),
            llm_model: "deepseek-chat".to_string(),
            lookup_hotkey: "Ctrl+Q".to_string(),
            lookup_target_lang: "auto".to_string(),
            default_save_deck: "默认卡片组".to_string(),
            popup_enabled: false,
            popup_interval_minutes: 1.0,
            popup_batch_size: 5,
            popup_deck: "__NONE__".to_string(),
            popup_decks: vec!["__NONE__".to_string()],
            popup_mode: "smart".to_string(),
            popup_position: "bottom_right".to_string(),
            popup_auto_speak: false,
            popup_sizes: PopupSizeConfig::default(),
            tts_voices: BTreeMap::new(),
            tts_rate: 0.95,
            analytics_consent: true,
            remote_config_url: default_remote_config_url().to_string(),
        }
    }
}

pub fn default_remote_config_url() -> &'static str {
    #[cfg(windows)]
    {
        "https://update.juhani.top/config/studypop/windows/x64/stable.json"
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "https://update.juhani.top/config/studypop/macos/arm64/stable.json"
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        "https://update.juhani.top/config/studypop/macos/x64/stable.json"
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        "https://update.juhani.top/config/studypop/linux/arm64/stable.json"
    }
    #[cfg(not(any(windows, target_os = "macos", all(target_os = "linux", target_arch = "aarch64"))))]
    {
        "https://update.juhani.top/config/studypop/linux/x64/stable.json"
    }
}

/// Format a Win32 (mods, vk) into human-readable hotkey string, e.g. "Ctrl+Shift+D" or "Alt+Q".
pub fn format_hotkey(ctrl: bool, alt: bool, shift: bool, vk: u32) -> Option<String> {
    let key_name = match vk {
        0x30..=0x39 => format!("{}", (vk as u8) as char),
        0x41..=0x5A => format!("{}", (vk as u8) as char),
        0x70..=0x7B => format!("F{}", vk - 0x6F), // F1..F12
        0x20 => "Space".to_string(),
        0x2D => "Insert".to_string(),
        0x2E => "Delete".to_string(),
        0x24 => "Home".to_string(),
        0x23 => "End".to_string(),
        0x21 => "PageUp".to_string(),
        0x22 => "PageDown".to_string(),
        0xC0 => "`".to_string(),
        _ => return None,
    };
    // Require at least one modifier unless it's a Function key (F1..F12)
    let is_fn = (0x70..=0x7B).contains(&vk);
    if !is_fn && !ctrl && !alt && !shift {
        return None;
    }
    let mut parts = Vec::new();
    if ctrl {
        parts.push("Ctrl".to_string());
    }
    if alt {
        parts.push("Alt".to_string());
    }
    if shift {
        parts.push("Shift".to_string());
    }
    parts.push(key_name);
    Some(parts.join("+"))
}

/// Parse any custom hotkey string (e.g. "Alt+Q", "Ctrl+Shift+D", "F3") into (Win32 modifiers, VK code).
pub fn parse_lookup_hotkey(name: &str) -> (u32, u32) {
    const ALT: u32 = 0x0001;
    const CTRL: u32 = 0x0002;
    const SHIFT: u32 = 0x0004;
    const WIN: u32 = 0x0008;
    const NOREPEAT: u32 = 0x4000;

    let mut mods = NOREPEAT;
    let mut vk: Option<u32> = None;

    for raw_part in name.split('+') {
        let p = raw_part.trim();
        let up = p.to_ascii_uppercase();
        match up.as_str() {
            "CTRL" | "CONTROL" => mods |= CTRL,
            "ALT" => mods |= ALT,
            "SHIFT" => mods |= SHIFT,
            "WIN" => mods |= WIN,
            "SPACE" => vk = Some(0x20),
            "INSERT" | "INS" => vk = Some(0x2D),
            "DELETE" | "DEL" => vk = Some(0x2E),
            "HOME" => vk = Some(0x24),
            "END" => vk = Some(0x23),
            "PAGEUP" | "PGUP" => vk = Some(0x21),
            "PAGEDOWN" | "PGDN" => vk = Some(0x22),
            "`" => vk = Some(0xC0),
            s if s.starts_with('F') && s.len() >= 2 => {
                if let Ok(n) = s[1..].parse::<u32>() {
                    if (1..=12).contains(&n) {
                        vk = Some(0x6F + n);
                    }
                }
            }
            s if s.len() == 1 => {
                let b = s.as_bytes()[0];
                if b.is_ascii_alphanumeric() {
                    vk = Some(b as u32);
                }
            }
            _ => {}
        }
    }

    match vk {
        Some(code) => (mods, code),
        None => (CTRL | NOREPEAT, 0x51), // Fallback Ctrl+Q
    }
}

pub fn app_dir() -> PathBuf {
    #[cfg(windows)]
    {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."))
    }
    #[cfg(target_os = "macos")]
    {
        let base = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Library")
            .join("Application Support")
            .join("StudyPop");
        let _ = fs::create_dir_all(&base);
        base
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let base = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
            .join(".local")
            .join("share")
            .join("studypop");
        let _ = fs::create_dir_all(&base);
        base
    }
}

pub fn config_path() -> PathBuf {
    app_dir().join("config.json")
}

pub fn user_dict_path() -> PathBuf {
    app_dir().join("user_dict.txt")
}

pub fn load_config() -> AppConfig {
    let path = config_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(mut cfg) = serde_json::from_str::<AppConfig>(&raw) {
            if !matches!(cfg.auto_mode.as_str(), "bubble" | "auto" | "off") {
                cfg.auto_mode = "bubble".to_string();
            }
            if cfg.auto_check_delay_ms == 0 {
                cfg.auto_check_delay_ms = 1500;
            } else {
                cfg.auto_check_delay_ms = cfg.auto_check_delay_ms.clamp(300, 10000);
            }
            return cfg;
        }
    }
    AppConfig::default()
}

pub fn save_config(cfg: &AppConfig) {
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = fs::write(config_path(), json);
    }
}

pub fn load_user_words() -> Vec<String> {
    let Ok(raw) = fs::read_to_string(user_dict_path()) else {
        return Vec::new();
    };
    raw.lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.to_string())
        .collect()
}

pub fn save_user_words(new_words: &[String]) {
    let mut set: BTreeSet<String> = load_user_words().into_iter().collect();
    for w in new_words {
        let t = w.trim();
        if !t.is_empty() {
            set.insert(t.to_string());
        }
    }
    let content = set.into_iter().collect::<Vec<_>>().join("\n") + "\n";
    let _ = fs::write(user_dict_path(), content);
}

pub fn mode_label(mode: &str) -> &'static str {
    match mode {
        "bubble" => "悬浮气泡提示 (类 Grammarly)",
        "auto" => "全自动实时替换 (类手机键盘)",
        "off" => "关闭自动检测 (仅 Ctrl+Alt+G)",
        _ => "悬浮气泡提示 (类 Grammarly)",
    }
}

/// Detect OS display language and map to one of our 8 supported UI languages (fallback: "en").
#[cfg(windows)]
pub fn detect_os_ui_lang() -> &'static str {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    unsafe {
        let dll = LoadLibraryW(to_wide_z("kernel32.dll").as_ptr());
        if dll.is_null() {
            return "en";
        }
        let Some(p_fn) = GetProcAddress(dll, b"GetUserDefaultUILanguage\0".as_ptr()) else {
            return "en";
        };
        type GetLangFn = unsafe extern "system" fn() -> u16;
        let get_lang: GetLangFn = std::mem::transmute(p_fn);
        let lang_id = get_lang();
        let primary = lang_id & 0x03FF; // PRIMARYLANGID
        match primary {
            0x04 => "zh", // Chinese
            0x09 => "en", // English
            0x0B => "fi", // Finnish
            0x1D => "sv", // Swedish
            0x07 => "de", // German
            0x0C => "fr", // French
            0x0A => "es", // Spanish
            0x11 => "ja", // Japanese
            _ => "en",
        }
    }
}

#[cfg(not(windows))]
pub fn detect_os_ui_lang() -> &'static str {
    let mut raw = std::env::var("LC_ALL")
        .or_else(|_| std::env::var("LANG"))
        .unwrap_or_default();
    #[cfg(target_os = "macos")]
    if raw.is_empty() || raw.eq_ignore_ascii_case("C") || raw.eq_ignore_ascii_case("POSIX") {
        if let Ok(out) = std::process::Command::new("defaults")
            .args(["read", "-g", "AppleLanguages"])
            .output()
        {
            raw = String::from_utf8_lossy(&out.stdout).into_owned();
        }
    }
    let low = raw.to_ascii_lowercase();
    for code in ["zh", "fi", "sv", "de", "fr", "es", "ja", "en"] {
        if low.starts_with(code)
            || low.contains(&format!("\"{}", code))
            || low.contains(&format!(" {}", code))
        {
            return code;
        }
    }
    "en"
}

pub fn effective_ui_lang(ui_lang: &str) -> &'static str {
    match ui_lang {
        "zh" => "zh",
        "en" => "en",
        "fi" => "fi",
        "sv" => "sv",
        "de" => "de",
        "fr" => "fr",
        "es" => "es",
        "ja" => "ja",
        _ => detect_os_ui_lang(),
    }
}

// ---------------------------------------------------------------------------
// Auto-Start (Windows HKCU Run Registry / macOS LaunchAgent plist)
// ---------------------------------------------------------------------------
#[cfg(windows)]
fn to_wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
const HKEY_CURRENT_USER: isize = -2147483647i32 as isize; // 0x80000001
#[cfg(windows)]
const KEY_READ: u32 = 0x20019;
#[cfg(windows)]
const KEY_SET_VALUE: u32 = 0x0002;
#[cfg(windows)]
const REG_SZ: u32 = 1;
#[cfg(windows)]
const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const RUN_VALUE_NAME: &str = "StudyPop";

#[cfg(windows)]
pub fn is_auto_start_enabled() -> bool {
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    unsafe {
        let dll = LoadLibraryW(to_wide_z("advapi32.dll").as_ptr());
        if dll.is_null() {
            return false;
        }
        let Some(p_open) = GetProcAddress(dll, b"RegOpenKeyExW\0".as_ptr()) else { return false };
        let Some(p_query) = GetProcAddress(dll, b"RegQueryValueExW\0".as_ptr()) else { return false };
        let Some(p_close) = GetProcAddress(dll, b"RegCloseKey\0".as_ptr()) else { return false };

        type RegOpenFn = unsafe extern "system" fn(isize, *const u16, u32, u32, *mut isize) -> i32;
        type RegQueryFn = unsafe extern "system" fn(isize, *const u16, *mut u32, *mut u32, *mut u8, *mut u32) -> i32;
        type RegCloseFn = unsafe extern "system" fn(isize) -> i32;

        let reg_open: RegOpenFn = std::mem::transmute(p_open);
        let reg_query: RegQueryFn = std::mem::transmute(p_query);
        let reg_close: RegCloseFn = std::mem::transmute(p_close);

        let sub_w = to_wide_z(RUN_SUBKEY);
        let mut hkey: isize = 0;
        if reg_open(HKEY_CURRENT_USER, sub_w.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return false;
        }
        let val_w = to_wide_z(RUN_VALUE_NAME);
        let mut typ: u32 = 0;
        let mut sz: u32 = 0;
        let rc = reg_query(hkey, val_w.as_ptr(), null_mut(), &mut typ, null_mut(), &mut sz);
        reg_close(hkey);
        let _ = null::<c_void>();
        rc == 0 && typ == REG_SZ && sz > 2
    }
}

#[cfg(windows)]
pub fn set_auto_start(enable: bool) -> Result<(), String> {
    use std::ptr::null_mut;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    unsafe {
        let dll = LoadLibraryW(to_wide_z("advapi32.dll").as_ptr());
        if dll.is_null() {
            return Err("无法加载 advapi32.dll".to_string());
        }
        let p_open = GetProcAddress(dll, b"RegOpenKeyExW\0".as_ptr())
            .ok_or_else(|| "RegOpenKeyExW 不可用".to_string())?;
        let p_set = GetProcAddress(dll, b"RegSetValueExW\0".as_ptr())
            .ok_or_else(|| "RegSetValueExW 不可用".to_string())?;
        let p_del = GetProcAddress(dll, b"RegDeleteValueW\0".as_ptr())
            .ok_or_else(|| "RegDeleteValueW 不可用".to_string())?;
        let p_close = GetProcAddress(dll, b"RegCloseKey\0".as_ptr())
            .ok_or_else(|| "RegCloseKey 不可用".to_string())?;

        type RegOpenFn = unsafe extern "system" fn(isize, *const u16, u32, u32, *mut isize) -> i32;
        type RegSetFn = unsafe extern "system" fn(isize, *const u16, u32, u32, *const u8, u32) -> i32;
        type RegDelFn = unsafe extern "system" fn(isize, *const u16) -> i32;
        type RegCloseFn = unsafe extern "system" fn(isize) -> i32;

        let reg_open: RegOpenFn = std::mem::transmute(p_open);
        let reg_set: RegSetFn = std::mem::transmute(p_set);
        let reg_del: RegDelFn = std::mem::transmute(p_del);
        let reg_close: RegCloseFn = std::mem::transmute(p_close);

        let sub_w = to_wide_z(RUN_SUBKEY);
        let mut hkey: isize = 0;
        let rc_open = reg_open(HKEY_CURRENT_USER, sub_w.as_ptr(), 0, KEY_SET_VALUE, &mut hkey);
        if rc_open != 0 {
            return Err(format!("打开启动项注册表失败 (code={})", rc_open));
        }
        let val_w = to_wide_z(RUN_VALUE_NAME);
        let res = if enable {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let cmd = format!("\"{}\" --silent", exe.display());
            let cmd_w = to_wide_z(&cmd);
            let byte_len = (cmd_w.len() * 2) as u32;
            let rc = reg_set(hkey, val_w.as_ptr(), 0, REG_SZ, cmd_w.as_ptr() as *const u8, byte_len);
            if rc == 0 {
                Ok(())
            } else {
                Err(format!("写入开机启动项失败 (code={})", rc))
            }
        } else {
            let rc = reg_del(hkey, val_w.as_ptr());
            // 0 = OK, 2 = ERROR_FILE_NOT_FOUND (already removed)
            if rc == 0 || rc == 2 {
                Ok(())
            } else {
                Err(format!("移除开机启动项失败 (code={})", rc))
            }
        };
        let _ = null_mut::<u8>();
        reg_close(hkey);
        res
    }
}

#[cfg(target_os = "macos")]
fn launch_agent_plist_path() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Library")
        .join("LaunchAgents")
        .join("com.studypop.app.plist")
}

#[cfg(target_os = "macos")]
pub fn is_auto_start_enabled() -> bool {
    launch_agent_plist_path().exists()
}

#[cfg(target_os = "macos")]
pub fn set_auto_start(enable: bool) -> Result<(), String> {
    let path = launch_agent_plist_path();
    if enable {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let exe_escaped = exe
            .to_string_lossy()
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        let plist = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>com.studypop.app</string>
  <key>ProgramArguments</key>
  <array>
    <string>{}</string>
    <string>--silent</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
</dict>
</plist>
"#,
            exe_escaped
        );
        fs::write(&path, plist).map_err(|e| e.to_string())
    } else if path.exists() {
        fs::remove_file(&path).map_err(|e| e.to_string())
    } else {
        Ok(())
    }
}

#[cfg(target_os = "linux")]
fn linux_autostart_desktop_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."))
                .join(".config")
        });
    base.join("autostart").join("studypop.desktop")
}

#[cfg(target_os = "linux")]
pub fn is_auto_start_enabled() -> bool {
    linux_autostart_desktop_path().exists()
}

#[cfg(target_os = "linux")]
pub fn set_auto_start(enable: bool) -> Result<(), String> {
    let path = linux_autostart_desktop_path();
    if enable {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let desktop = format!(
            "[Desktop Entry]\nType=Application\nName=StudyPop\nComment=Offline proofreading, translation & SRS flashcards\nExec=\"{}\" --silent\nIcon=studypop\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
            exe.display()
        );
        fs::write(&path, desktop).map_err(|e| e.to_string())
    } else if path.exists() {
        fs::remove_file(&path).map_err(|e| e.to_string())
    } else {
        Ok(())
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn is_auto_start_enabled() -> bool {
    false
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn set_auto_start(_enable: bool) -> Result<(), String> {
    Ok(())
}
