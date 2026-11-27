//! StudyPop-style bottom-right scheduled flashcard review popup.
//! Exact 460x480 logical size, soft #f5f7fb canvas, white rounded card (#ffffff + #e0e6ef border),
//! 4 pastel rounded rating buttons (重来·1, 困难·2, 良好·3, 简单·4), Windows 11 rounded corners + shadow,
//! zero WebView overhead, directly synced with shared vocab.json SRS schedule.

use crate::config::{app_dir, effective_ui_lang, load_config};
use crate::vocab::{
    apply_review, card_prefers_wide, compute_next_schedule, deck_matches_any, format_duration_lang,
    format_duration_zh, load_store, now_unix, record_practice_review, VocabCard, DEFAULT_DECK,
};
use crate::win_util::{dpi_scale, get_window_text, sc, to_wide};
use serde_json::{json, Value};
use std::collections::hash_map::DefaultHasher;
use std::ffi::c_void;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::process::Command;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_SPACE};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

fn zero_rect() -> RECT {
    RECT { left: 0, top: 0, right: 0, bottom: 0 }
}

struct PopupState {
    hwnd: usize,
    cards: Vec<VocabCard>,
    index: usize,
    flipped: bool,
    preview_mode: bool,
    practice_cycle: bool,
    hover_zone: i32, // 0=none, 1=close, 2=card, 3=speak, 11..=14=grade 1..4
    // Hit rects computed on paint
    rc_header: RECT,
    rc_close: RECT,
    rc_card: RECT,
    rc_speak: RECT,
    rc_grades: [RECT; 4],
    // Cached fonts
    f_deck: usize,
    f_counter: usize,
    f_close: usize,
    f_word: usize,
    f_sentence: usize,
    f_phonetic: usize,
    f_trans: usize,
    f_sub: usize,
    f_btn: usize,
    f_btn_sub: usize,
    f_hint: usize,
}

impl Default for PopupState {
    fn default() -> Self {
        Self {
            hwnd: 0,
            cards: Vec::new(),
            index: 0,
            flipped: false,
            preview_mode: false,
            practice_cycle: false,
            hover_zone: 0,
            rc_header: zero_rect(),
            rc_close: zero_rect(),
            rc_card: zero_rect(),
            rc_speak: zero_rect(),
            rc_grades: [zero_rect(); 4],
            f_deck: 0,
            f_counter: 0,
            f_close: 0,
            f_word: 0,
            f_sentence: 0,
            f_phonetic: 0,
            f_trans: 0,
            f_sub: 0,
            f_btn: 0,
            f_btn_sub: 0,
            f_hint: 0,
        }
    }
}

static POPUP: OnceLock<Mutex<PopupState>> = OnceLock::new();

fn popup_state() -> &'static Mutex<PopupState> {
    POPUP.get_or_init(|| Mutex::new(PopupState::default()))
}

fn make_font(height_px: i32, weight: i32, face: &str) -> HFONT {
    let fw = to_wide(face);
    let mut lf: LOGFONTW = unsafe { std::mem::zeroed() };
    lf.lfHeight = -height_px;
    lf.lfWeight = weight;
    lf.lfCharSet = DEFAULT_CHARSET as u8;
    lf.lfQuality = CLEARTYPE_QUALITY as u8;
    let n = fw.len().min(lf.lfFaceName.len());
    lf.lfFaceName[..n].copy_from_slice(&fw[..n]);
    unsafe { CreateFontIndirectW(&lf) }
}

/// Enable Windows 11 rounded corners + drop shadow via dwmapi.dll (graceful no-op on older Windows).
pub unsafe fn enable_win11_rounded_corners(hwnd: HWND) {
    let dll = LoadLibraryW(to_wide("dwmapi.dll").as_ptr());
    if dll.is_null() {
        return;
    }
    let sym = b"DwmSetWindowAttribute\0";
    if let Some(proc) = GetProcAddress(dll, sym.as_ptr()) {
        type DwmSetAttrFn = unsafe extern "system" fn(HWND, u32, *const c_void, u32) -> i32;
        let f: DwmSetAttrFn = std::mem::transmute(proc);
        // DWMWA_WINDOW_CORNER_PREFERENCE = 33, DWMWCP_ROUND = 2
        let pref: u32 = 2;
        f(hwnd, 33, &pref as *const u32 as *const c_void, 4);
    }
}

fn tts_play_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn detect_card_tts_lang(text: &str, deck: &str, fallback_lang: &str) -> &'static str {
    let dl = deck.to_lowercase();
    if dl.contains("芬兰") || dl.contains("suomi") || dl.contains("finnish") {
        return "fi";
    }
    if dl.contains("瑞典") || dl.contains("svenska") || dl.contains("swedish") {
        return "sv";
    }
    if dl.contains("德语") || dl.contains("deutsch") || dl.contains("german") {
        return "de";
    }
    if dl.contains("法语") || dl.contains("français") || dl.contains("french") {
        return "fr";
    }
    if dl.contains("西班牙") || dl.contains("español") || dl.contains("spanish") {
        return "es";
    }
    if dl.contains("挪威") || dl.contains("norsk") || dl.contains("norwegian") {
        return "no";
    }
    if dl.contains("丹麦") || dl.contains("dansk") || dl.contains("danish") {
        return "da";
    }
    if dl.contains("日语") || dl.contains("日本") || dl.contains("japanese") {
        return "ja";
    }
    if dl.contains("韩语") || dl.contains("한국") || dl.contains("korean") {
        return "ko";
    }
    if dl.contains("中文") || dl.contains("汉语") || dl.contains("chinese") {
        return "zh-CN";
    }
    if dl.contains("英语") || dl.contains("英文") || dl.contains("english") {
        return "en";
    }

    // Script / diacritic heuristics
    if text.chars().any(|c| ('\u{3040}'..='\u{30ff}').contains(&c)) {
        return "ja";
    }
    if text.chars().any(|c| ('\u{ac00}'..='\u{d7af}').contains(&c)) {
        return "ko";
    }
    if text.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)) {
        return "zh-CN";
    }
    let tl = text.to_lowercase();
    if tl.contains('ß') || tl.contains('ü') {
        return "de";
    }
    if tl.contains('å') {
        return "sv";
    }
    if tl.contains('ñ') || tl.contains('¿') || tl.contains('¡') {
        return "es";
    }
    if tl.contains('ç') || tl.contains('é') || tl.contains('è') || tl.contains('ê') || tl.contains('œ') {
        return "fr";
    }
    if tl.contains("ää")
        || tl.contains("öö")
        || tl.contains("kiitos")
        || tl.contains("hyvä")
        || tl.contains("päivä")
        || tl.contains("mitä")
        || tl.contains("tämä")
        || tl.contains("paljon")
    {
        return "fi";
    }

    match fallback_lang {
        "fi" => "fi",
        "sv" => "sv",
        "de" => "de",
        "fr" => "fr",
        "es" => "es",
        "no" => "no",
        "da" => "da",
        "ja" => "ja",
        "ko" => "ko",
        "zh-Hans" | "zh" => "zh-CN",
        _ => "en",
    }
}

fn percent_encode_tts(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            _ => {
                out.push_str(&format!("%{:02X}", b));
            }
        }
    }
    out
}

fn fetch_tts_mp3(lang: &str, text: &str) -> Option<Vec<u8>> {
    let truncated: String = text.trim().chars().take(180).collect();
    if truncated.is_empty() {
        return None;
    }
    let path = format!(
        "/translate_tts?ie=UTF-8&client=gtx&tl={}&q={}",
        lang,
        percent_encode_tts(&truncated)
    );
    unsafe {
        let ua = to_wide("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36");
        let h_session = WinHttpOpen(ua.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0);
        if h_session.is_null() {
            return None;
        }
        let _ = WinHttpSetTimeouts(h_session, 4000, 4000, 4000, 6000);
        let host = to_wide("translate.googleapis.com");
        let h_conn = WinHttpConnect(h_session, host.as_ptr(), 443, 0);
        if h_conn.is_null() {
            WinHttpCloseHandle(h_session);
            return None;
        }
        let verb = to_wide("GET");
        let wpath = to_wide(&path);
        let h_req = WinHttpOpenRequest(
            h_conn,
            verb.as_ptr(),
            wpath.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        );
        if h_req.is_null() {
            WinHttpCloseHandle(h_conn);
            WinHttpCloseHandle(h_session);
            return None;
        }
        let ok = WinHttpSendRequest(h_req, null(), 0, null(), 0, 0, 0) != 0
            && WinHttpReceiveResponse(h_req, null_mut()) != 0;
        let mut bytes = Vec::new();
        if ok {
            let mut buf = [0u8; 4096];
            loop {
                let mut avail: u32 = 0;
                if WinHttpQueryDataAvailable(h_req, &mut avail) == 0 || avail == 0 {
                    break;
                }
                let to_read = (avail as usize).min(buf.len()) as u32;
                let mut read: u32 = 0;
                if WinHttpReadData(h_req, buf.as_mut_ptr() as *mut c_void, to_read, &mut read) == 0
                    || read == 0
                {
                    break;
                }
                bytes.extend_from_slice(&buf[..read as usize]);
                if bytes.len() > 2 * 1024 * 1024 {
                    break;
                }
            }
        }
        WinHttpCloseHandle(h_req);
        WinHttpCloseHandle(h_conn);
        WinHttpCloseHandle(h_session);
        if bytes.len() > 256 {
            Some(bytes)
        } else {
            None
        }
    }
}

fn play_mp3_file(path: &std::path::Path) -> bool {
    let _guard = tts_play_lock().lock();
    unsafe {
        let dll = LoadLibraryW(to_wide("winmm.dll").as_ptr());
        if dll.is_null() {
            return false;
        }
        let sym = b"mciSendStringW\0";
        let Some(proc) = GetProcAddress(dll, sym.as_ptr()) else {
            return false;
        };
        type MciFn = unsafe extern "system" fn(*const u16, *mut u16, u32, HWND) -> u32;
        let mci: MciFn = std::mem::transmute(proc);
        let run = |cmd: &str| -> u32 {
            let w = to_wide(cmd);
            mci(w.as_ptr(), null_mut(), 0, null_mut())
        };
        let _ = run("close harper_tts");
        let open_cmd = format!("open \"{}\" type mpegvideo alias harper_tts", path.display());
        if run(&open_cmd) != 0 {
            return false;
        }
        let ok = run("play harper_tts wait") == 0;
        let _ = run("close harper_tts");
        ok
    }
}

/// Public multi-language natural TTS helper reused by the Stitch proofreading card.
pub fn speak_text_with_lang(text: String, lang_hint: String) {
    let deck_hint = match lang_hint.to_lowercase().as_str() {
        "fi" => "芬兰语",
        "sv" => "瑞典语",
        "de" => "德语",
        "fr" => "法语",
        "es" => "西班牙语",
        "no" | "nb" => "挪威语",
        "da" => "丹麦语",
        "ja" => "日语",
        "ko" => "韩语",
        "zh" | "zh-hans" | "zh-cn" => "中文",
        "en" => "英语",
        _ => "",
    };
    speak_async(text, deck_hint.to_string());
}

fn speak_async(text: String, deck: String) {
    if text.trim().is_empty() {
        return;
    }
    thread::spawn(move || {
        let cfg = load_config();
        let lang = detect_card_tts_lang(&text, &deck, &cfg.grammar_lang);

        // 1. Primary: Natural neural MP3 TTS with local disk cache (fast, multi-language)
        let mut hasher = DefaultHasher::new();
        lang.hash(&mut hasher);
        text.trim().hash(&mut hasher);
        let key = format!("{}_{:016x}.mp3", lang, hasher.finish());
        let cache_dir = std::env::temp_dir().join("harper_tts_cache");
        let _ = std::fs::create_dir_all(&cache_dir);
        let mp3_path = cache_dir.join(key);

        let mut ready = mp3_path.exists()
            && std::fs::metadata(&mp3_path).map(|m| m.len() > 256).unwrap_or(false);
        if !ready {
            if let Some(data) = fetch_tts_mp3(lang, &text) {
                if std::fs::write(&mp3_path, data).is_ok() {
                    ready = true;
                }
            }
        }
        if ready && play_mp3_file(&mp3_path) {
            return;
        }

        // 2. Offline fallback: Windows SAPI5
        let escaped = text.replace('\'', "''").replace('\r', " ").replace('\n', " ");
        let script = format!(
            "Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.Rate = 0; $s.Speak('{}')",
            escaped
        );
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let _ = std::process::Command::new("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    });
}

fn pt_in_rect(rc: &RECT, x: i32, y: i32) -> bool {
    x >= rc.left && x < rc.right && y >= rc.top && y < rc.bottom
}

unsafe fn draw_round_box(
    hdc: HDC,
    rc: &RECT,
    radius: i32,
    fill_color: u32,
    border_color: u32,
    border_w: i32,
) {
    let brush = CreateSolidBrush(fill_color);
    let pen = CreatePen(PS_SOLID as i32, border_w, border_color);
    let old_b = SelectObject(hdc, brush as HGDIOBJ);
    let old_p = SelectObject(hdc, pen as HGDIOBJ);
    RoundRect(hdc, rc.left, rc.top, rc.right, rc.bottom, radius, radius);
    SelectObject(hdc, old_b);
    SelectObject(hdc, old_p);
    DeleteObject(brush as HGDIOBJ);
    DeleteObject(pen as HGDIOBJ);
}

unsafe fn draw_text_box(hdc: HDC, text: &str, rc: &RECT, font: HFONT, color: u32, flags: u32) {
    let w = to_wide(text);
    let old_f = SelectObject(hdc, font as HGDIOBJ);
    SetTextColor(hdc, color);
    SetBkMode(hdc, TRANSPARENT as i32);
    let mut r = *rc;
    DrawTextW(hdc, w.as_ptr(), (w.len().saturating_sub(1)) as i32, &mut r, flags);
    SelectObject(hdc, old_f);
}

unsafe fn paint_popup(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc_win = BeginPaint(hwnd, &mut ps);
    let mut client: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut client);
    let cw = (client.right - client.left).max(1);
    let ch = (client.bottom - client.top).max(1);

    // Double-buffered GDI paint for zero flicker
    let mem_dc = CreateCompatibleDC(hdc_win);
    let bmp = CreateCompatibleBitmap(hdc_win, cw, ch);
    let old_bmp = SelectObject(mem_dc, bmp as HGDIOBJ);

    let s = dpi_scale();
    let pad = sc(16, s);

    // 1. Dark Lumina Lexis canvas #0f1419 + crisp outer 1px border #2a3644
    let bg_brush = CreateSolidBrush(rgb(0x0f, 0x14, 0x19));
    FillRect(mem_dc, &client, bg_brush);
    DeleteObject(bg_brush as HGDIOBJ);

    let outer_pen = CreatePen(PS_SOLID as i32, sc(1, s), rgb(0x2a, 0x36, 0x44));
    let old_p = SelectObject(mem_dc, outer_pen as HGDIOBJ);
    let null_b = GetStockObject(NULL_BRUSH as i32);
    let old_b = SelectObject(mem_dc, null_b);
    Rectangle(mem_dc, 0, 0, cw, ch);
    SelectObject(mem_dc, old_p);
    SelectObject(mem_dc, old_b);
    DeleteObject(outer_pen as HGDIOBJ);

    if let Ok(mut st) = popup_state().lock() {
        let card_opt = st.cards.get(st.index).cloned();
        let total = st.cards.len();
        let cur_idx = st.index + 1;
        let flipped = st.flipped;
        let preview_mode = st.preview_mode;
        let practice_cycle = st.practice_cycle;
        let hover = st.hover_zone;

        // 2. Top Header: Emerald live dot + Deck title (left), pill counter "1 / 3" + "×" (right)
        let hdr_h = sc(30, s);
        let rc_header = RECT {
            left: pad,
            top: sc(12, s),
            right: cw - pad,
            bottom: sc(12, s) + hdr_h,
        };
        let close_sz = sc(28, s);
        let rc_close = RECT {
            left: cw - pad - close_sz,
            top: sc(12, s),
            right: cw - pad,
            bottom: sc(12, s) + close_sz,
        };
        let rc_counter = RECT {
            left: rc_close.left - sc(64, s),
            top: sc(15, s),
            right: rc_close.left - sc(8, s),
            bottom: sc(39, s),
        };
        let dot_sz = sc(9, s);
        let dot_y = rc_header.top + (hdr_h - dot_sz) / 2;
        let dot_rc = RECT {
            left: pad + sc(2, s),
            top: dot_y,
            right: pad + sc(2, s) + dot_sz,
            bottom: dot_y + dot_sz,
        };
        draw_round_box(mem_dc, &dot_rc, dot_sz, rgb(0x10, 0xb9, 0x81), rgb(0x10, 0xb9, 0x81), 1);

        let rc_deck = RECT {
            left: dot_rc.right + sc(8, s),
            top: rc_header.top,
            right: rc_counter.left - sc(8, s),
            bottom: rc_header.bottom,
        };

        let mut deck_name = match card_opt.as_ref() {
            Some(c) if !c.deck.is_empty() && c.deck != DEFAULT_DECK => c.deck.clone(),
            Some(c) if c.kind == "sentence" => "默认卡片组 · 句子".to_string(),
            _ => "默认卡片组 · 单词".to_string(),
        };
        if practice_cycle {
            deck_name.push_str(" · 轮播巩固");
        }
        draw_text_box(
            mem_dc,
            &deck_name,
            &rc_deck,
            st.f_deck as HFONT,
            rgb(0xef, 0xf1, 0xf5),
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
        // Dark pill behind counter
        draw_round_box(mem_dc, &rc_counter, sc(12, s), rgb(0x1d, 0x26, 0x30), rgb(0x2a, 0x36, 0x44), sc(1, s));
        draw_text_box(
            mem_dc,
            &format!("{} / {}", cur_idx.min(total), total),
            &rc_counter,
            st.f_counter as HFONT,
            rgb(0xb6, 0xc2, 0xcf),
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        if hover == 1 {
            draw_round_box(mem_dc, &rc_close, sc(8, s), rgb(0x24, 0x2f, 0x3b), rgb(0x36, 0x45, 0x56), 1);
        }
        draw_text_box(
            mem_dc,
            "×",
            &rc_close,
            st.f_close as HFONT,
            if hover == 1 { rgb(0xef, 0xf1, 0xf5) } else { rgb(0x8b, 0x98, 0xa8) },
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );

        // 3. Bottom 4 Dark Lumina Lexis Grade Buttons + Hint
        let hint_h = sc(20, s);
        let btn_h = sc(46, s);
        let rc_hint = RECT {
            left: pad,
            top: ch - sc(10, s) - hint_h,
            right: cw - pad,
            bottom: ch - sc(10, s),
        };
        let btn_top = rc_hint.top - sc(8, s) - btn_h;
        let gap = sc(8, s);
        let avail_w = cw - pad * 2;
        let btn_w = (avail_w - gap * 3) / 4;

        let grade_styles: [(&str, u32, u32, u32); 4] = [
            ("重来 · 1", rgb(0x3b, 0x1d, 0x24), rgb(0x7f, 0x1d, 0x1d), rgb(0xfc, 0xa5, 0xa5)),
            ("困难 · 2", rgb(0x36, 0x29, 0x16), rgb(0x92, 0x40, 0x0e), rgb(0xfc, 0xd3, 0x4d)),
            ("良好 · 3", rgb(0x1a, 0x2b, 0x4a), rgb(0x1d, 0x4e, 0xd8), rgb(0x93, 0xc5, 0xfd)),
            ("简单 · 4", rgb(0x0d, 0x33, 0x28), rgb(0x05, 0x96, 0x69), rgb(0x6e, 0xe7, 0xb7)),
        ];

        let mut rc_grades = [RECT { left: 0, top: 0, right: 0, bottom: 0 }; 4];
        for i in 0..4 {
            let x = pad + (i as i32) * (btn_w + gap);
            let r = RECT {
                left: x,
                top: btn_top,
                right: if i == 3 { cw - pad } else { x + btn_w },
                bottom: btn_top + btn_h,
            };
            rc_grades[i] = r;

            let (title, mut fill, border, fg) = grade_styles[i];
            if hover == 11 + i as i32 {
                // Slightly brighten fill on hover in dark mode
                let br = ((fill & 0xFF) as i32 + 16).min(255) as u8;
                let bg = (((fill >> 8) & 0xFF) as i32 + 16).min(255) as u8;
                let bb = (((fill >> 16) & 0xFF) as i32 + 16).min(255) as u8;
                fill = rgb(br, bg, bb);
            }
            draw_round_box(mem_dc, &r, sc(14, s), fill, border, sc(1, s));

            if flipped {
                if let Some(c) = card_opt.as_ref() {
                    let next_label = format_duration_zh(compute_next_schedule(c, (i + 1) as u8).0);
                    let r_top = RECT { left: r.left, top: r.top + sc(5, s), right: r.right, bottom: r.top + sc(25, s) };
                    let r_bot = RECT { left: r.left, top: r.top + sc(24, s), right: r.right, bottom: r.bottom - sc(4, s) };
                    draw_text_box(mem_dc, title, &r_top, st.f_btn as HFONT, fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                    draw_text_box(mem_dc, &next_label, &r_bot, st.f_btn_sub as HFONT, fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                }
            } else {
                draw_text_box(mem_dc, title, &r, st.f_btn as HFONT, fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            }
        }

        let hint_text = if preview_mode {
            "示例卡片 · 选中英文按 Ctrl+Q 加入单词本后即可定时复习"
        } else if practice_cycle {
            "轮播巩固 · 点「重来」会重新加入待复习 · 空格翻面 · R 朗读"
        } else {
            "点击卡片或按空格翻面 · R 朗读 · Esc 关闭 · 评分同步本地"
        };
        draw_text_box(
            mem_dc,
            hint_text,
            &rc_hint,
            st.f_hint as HFONT,
            rgb(0x8b, 0x98, 0xa8),
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );

        // 4. Center Dark Elevated Card (#171e26, border #2a3644, radius 22px)
        let rc_card = RECT {
            left: pad,
            top: rc_header.bottom + sc(10, s),
            right: cw - pad,
            bottom: btn_top - sc(12, s),
        };
        let card_border = if hover == 2 { rgb(0x10, 0xb9, 0x81) } else { rgb(0x2a, 0x36, 0x44) };
        draw_round_box(mem_dc, &rc_card, sc(22, s), rgb(0x17, 0x1e, 0x26), card_border, sc(1, s));

        // Top-left kind pill badge inside card
        if let Some(c) = card_opt.as_ref() {
            let is_sent_tag = c.kind == "sentence";
            let rc_badge = RECT {
                left: rc_card.left + sc(16, s),
                top: rc_card.top + sc(12, s),
                right: rc_card.left + sc(66, s),
                bottom: rc_card.top + sc(34, s),
            };
            let (bf, bb, bt, bl) = if is_sent_tag {
                (rgb(0x1a, 0x2b, 0x4a), rgb(0x1d, 0x4e, 0xd8), rgb(0x93, 0xc5, 0xfd), "句子")
            } else {
                (rgb(0x0d, 0x33, 0x28), rgb(0x05, 0x96, 0x69), rgb(0x6f, 0xfb, 0xbe), "单词")
            };
            draw_round_box(mem_dc, &rc_badge, sc(10, s), bf, bb, sc(1, s));
            draw_text_box(mem_dc, bl, &rc_badge, st.f_hint as HFONT, bt, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        }

        // Top-right speaker pill inside dark card
        let spk_w = sc(38, s);
        let spk_h = sc(28, s);
        let rc_speak = RECT {
            left: rc_card.right - sc(14, s) - spk_w,
            top: rc_card.top + sc(10, s),
            right: rc_card.right - sc(14, s),
            bottom: rc_card.top + sc(10, s) + spk_h,
        };
        if hover == 3 {
            draw_round_box(mem_dc, &rc_speak, sc(10, s), rgb(0x0d, 0x33, 0x28), rgb(0x10, 0xb9, 0x81), 1);
        } else {
            draw_round_box(mem_dc, &rc_speak, sc(10, s), rgb(0x1d, 0x26, 0x30), rgb(0x2a, 0x36, 0x44), 1);
        }
        draw_text_box(
            mem_dc,
            "🔊",
            &rc_speak,
            st.f_counter as HFONT,
            if hover == 3 { rgb(0x6f, 0xfb, 0xbe) } else { rgb(0xb6, 0xc2, 0xcf) },
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );

        if let Some(c) = card_opt.as_ref() {
            let is_sent = c.kind == "sentence" || c.text.chars().count() > 26;
            let inner_l = rc_card.left + sc(22, s);
            let inner_r = rc_card.right - sc(22, s);

            // Front word / sentence near top-center
            let rc_word = RECT {
                left: inner_l,
                top: rc_card.top + sc(48, s),
                right: inner_r,
                bottom: rc_card.top + sc(if is_sent { 130 } else { 98 }, s),
            };
            draw_text_box(
                mem_dc,
                &c.text,
                &rc_word,
                if is_sent { st.f_sentence as HFONT } else { st.f_word as HFONT },
                rgb(0xf8, 0xfa, 0xfc),
                DT_CENTER | DT_WORDBREAK | DT_NOPREFIX,
            );

            let mut next_y = rc_word.bottom + sc(2, s);
            if !c.phonetic.is_empty() {
                let rc_ph = RECT {
                    left: inner_l,
                    top: next_y,
                    right: inner_r,
                    bottom: next_y + sc(24, s),
                };
                draw_text_box(
                    mem_dc,
                    &c.phonetic,
                    &rc_ph,
                    st.f_phonetic as HFONT,
                    rgb(0x6f, 0xfb, 0xbe),
                    DT_CENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
                next_y += sc(26, s);
            }

            if flipped {
                // Dark Lumina Lexis inner meaning panel (#1d2630)
                let panel_top = next_y + sc(10, s);
                let panel_bot = (panel_top + sc(68, s)).min(rc_card.bottom - sc(46, s));
                let rc_panel = RECT {
                    left: inner_l,
                    top: panel_top,
                    right: inner_r,
                    bottom: panel_bot,
                };
                draw_round_box(
                    mem_dc,
                    &rc_panel,
                    sc(14, s),
                    rgb(0x1d, 0x26, 0x30),
                    rgb(0x2a, 0x36, 0x44),
                    sc(1, s),
                );
                let rc_tr = RECT {
                    left: rc_panel.left + sc(12, s),
                    top: rc_panel.top + sc(8, s),
                    right: rc_panel.right - sc(12, s),
                    bottom: rc_panel.bottom - sc(8, s),
                };
                draw_text_box(
                    mem_dc,
                    if c.translation.is_empty() { "（暂无中文释义）" } else { &c.translation },
                    &rc_tr,
                    st.f_trans as HFONT,
                    rgb(0x6f, 0xfb, 0xbe),
                    DT_CENTER | DT_VCENTER | DT_WORDBREAK | DT_NOPREFIX,
                );

                // POS definition + note + source below inner panel
                let mut extras = Vec::new();
                if !c.pos_def.is_empty() {
                    extras.push(c.pos_def.clone());
                }
                if !c.note.is_empty() {
                    extras.push(format!("📝 {}", c.note));
                }
                if !c.source.is_empty() {
                    extras.push(format!("来源：{}", c.source));
                }
                if !extras.is_empty() {
                    let rc_ex = RECT {
                        left: inner_l,
                        top: rc_panel.bottom + sc(8, s),
                        right: inner_r,
                        bottom: rc_card.bottom - sc(10, s),
                    };
                    draw_text_box(
                        mem_dc,
                        &extras.join("\n"),
                        &rc_ex,
                        st.f_sub as HFONT,
                        rgb(0xb6, 0xc2, 0xcf),
                        DT_CENTER | DT_WORDBREAK | DT_NOPREFIX,
                    );
                }
            } else {
                // Subtle prompt + source on unflipped front
                let prompt_txt = if !c.source.is_empty() {
                    format!("点击卡片查看释义  ·  来源：{}", c.source)
                } else {
                    "点击卡片或按空格查看释义".to_string()
                };
                let rc_src = RECT {
                    left: inner_l,
                    top: rc_card.bottom - sc(34, s),
                    right: inner_r,
                    bottom: rc_card.bottom - sc(12, s),
                };
                draw_text_box(
                    mem_dc,
                    &prompt_txt,
                    &rc_src,
                    st.f_hint as HFONT,
                    rgb(0x8b, 0x98, 0xa8),
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
            }
        }

        st.rc_header = rc_header;
        st.rc_close = rc_close;
        st.rc_card = rc_card;
        st.rc_speak = rc_speak;
        st.rc_grades = rc_grades;
    }

    BitBlt(hdc_win, 0, 0, cw, ch, mem_dc, 0, 0, SRCCOPY);
    SelectObject(mem_dc, old_bmp);
    DeleteObject(bmp as HGDIOBJ);
    DeleteDC(mem_dc);
    EndPaint(hwnd, &ps);
}

unsafe fn flip_current(hwnd: HWND) {
    if let Ok(mut st) = popup_state().lock() {
        if st.index < st.cards.len() {
            st.flipped = !st.flipped;
        }
    }
    InvalidateRect(hwnd, null(), 0);
}

unsafe fn grade_current(hwnd: HWND, rating: u8) {
    let mut should_hide = false;
    if let Ok(mut st) = popup_state().lock() {
        if let Some(card) = st.cards.get(st.index).cloned() {
            if !st.preview_mode {
                if st.practice_cycle && rating != 1 {
                    let _ = record_practice_review(&card.id);
                } else {
                    let _ = apply_review(&card.id, rating);
                }
            }
            if rating == 1 {
                // Forgotten card comes back at the end of this round
                st.cards.push(card);
            }
            st.index += 1;
            st.flipped = false;
            if st.index >= st.cards.len() {
                should_hide = true;
            }
        } else {
            should_hide = true;
        }
    }
    if should_hide {
        ShowWindow(hwnd, SW_HIDE);
    } else {
        InvalidateRect(hwnd, null(), 0);
    }
}

unsafe extern "system" fn review_popup_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            paint_popup(hwnd);
            return 0;
        }
        WM_MOUSEMOVE => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let mut changed = false;
            if let Ok(mut st) = popup_state().lock() {
                let zone = if pt_in_rect(&st.rc_close, x, y) {
                    1
                } else if pt_in_rect(&st.rc_speak, x, y) {
                    3
                } else if pt_in_rect(&st.rc_card, x, y) {
                    2
                } else if let Some(i) = st.rc_grades.iter().position(|r| pt_in_rect(r, x, y)) {
                    11 + i as i32
                } else {
                    0
                };
                if zone != st.hover_zone {
                    st.hover_zone = zone;
                    changed = true;
                }
            }
            if changed {
                InvalidateRect(hwnd, null(), 0);
            }
            return 0;
        }
        WM_LBUTTONDOWN => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let action = {
                let Ok(st) = popup_state().lock() else {
                    return 0;
                };
                if pt_in_rect(&st.rc_close, x, y) {
                    1
                } else if pt_in_rect(&st.rc_speak, x, y) {
                    3
                } else if pt_in_rect(&st.rc_card, x, y) {
                    2
                } else if let Some(i) = st.rc_grades.iter().position(|r| pt_in_rect(r, x, y)) {
                    11 + i as i32
                } else if pt_in_rect(&st.rc_header, x, y) {
                    99 // drag header
                } else {
                    0
                }
            };
            match action {
                1 => {
                    ShowWindow(hwnd, SW_HIDE);
                }
                2 => {
                    flip_current(hwnd);
                }
                3 => {
                    if let Ok(st) = popup_state().lock() {
                        if let Some(c) = st.cards.get(st.index) {
                            speak_async(c.text.clone(), c.deck.clone());
                        }
                    }
                }
                11..=14 => {
                    grade_current(hwnd, (action - 10) as u8);
                }
                99 => {
                    windows_sys::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
                    SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
                }
                _ => {}
            }
            return 0;
        }
        WM_KEYDOWN => {
            let vk = wparam as u16;
            if vk == VK_ESCAPE {
                ShowWindow(hwnd, SW_HIDE);
                return 0;
            } else if vk == VK_SPACE {
                flip_current(hwnd);
                return 0;
            } else if vk == b'R' as u16 {
                if let Ok(st) = popup_state().lock() {
                    if let Some(c) = st.cards.get(st.index) {
                        speak_async(c.text.clone(), c.deck.clone());
                    }
                }
                return 0;
            } else if (b'1' as u16..=b'4' as u16).contains(&vk) {
                grade_current(hwnd, (vk - b'0' as u16) as u8);
                return 0;
            }
        }
        WM_CLOSE => {
            ShowWindow(hwnd, SW_HIDE);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub unsafe fn init_review_popup(hinst: HINSTANCE) -> HWND {
    let cls = to_wide("HarperWinStudyPopCard");
    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW | CS_DROPSHADOW,
        lpfnWndProc: Some(review_popup_wndproc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: null_mut(),
        hCursor: LoadCursorW(null_mut(), IDC_HAND),
        hbrBackground: null_mut(),
        lpszMenuName: null(),
        lpszClassName: cls.as_ptr(),
    };
    RegisterClassW(&wc);

    let s = dpi_scale();
    let w = sc(460, s);
    let h = sc(480, s);
    let hwnd = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        cls.as_ptr(),
        to_wide("学习卡片 · StudyPop").as_ptr(),
        WS_POPUP,
        0,
        0,
        w,
        h,
        null_mut(),
        null_mut(),
        hinst,
        null(),
    );
    enable_win11_rounded_corners(hwnd);

    if let Ok(mut st) = popup_state().lock() {
        st.hwnd = hwnd as usize;
        st.f_deck = make_font(sc(15, s), FW_SEMIBOLD as i32, "Microsoft YaHei UI") as usize;
        st.f_counter = make_font(sc(13, s), FW_SEMIBOLD as i32, "Segoe UI") as usize;
        st.f_close = make_font(sc(22, s), FW_NORMAL as i32, "Segoe UI") as usize;
        st.f_word = make_font(sc(32, s), FW_BOLD as i32, "Segoe UI") as usize;
        st.f_sentence = make_font(sc(20, s), FW_SEMIBOLD as i32, "Segoe UI") as usize;
        st.f_phonetic = make_font(sc(14, s), FW_NORMAL as i32, "Consolas") as usize;
        st.f_trans = make_font(sc(19, s), FW_SEMIBOLD as i32, "Microsoft YaHei UI") as usize;
        st.f_sub = make_font(sc(13, s), FW_NORMAL as i32, "Microsoft YaHei UI") as usize;
        st.f_btn = make_font(sc(13, s), FW_SEMIBOLD as i32, "Microsoft YaHei UI") as usize;
        st.f_btn_sub = make_font(sc(11, s), FW_NORMAL as i32, "Microsoft YaHei UI") as usize;
        st.f_hint = make_font(sc(12, s), FW_NORMAL as i32, "Microsoft YaHei UI") as usize;
    }
    hwnd
}

static CYCLE_OFFSET: AtomicUsize = AtomicUsize::new(0);

#[derive(Default, Clone)]
struct WebPopupSession {
    cards: Vec<VocabCard>,
    practice_cycle: bool,
    preview_mode: bool,
    wants_wide: bool,
    position_pref: String,
}

static WEB_POPUP_SESSION: OnceLock<Mutex<WebPopupSession>> = OnceLock::new();

fn web_popup_session() -> &'static Mutex<WebPopupSession> {
    WEB_POPUP_SESSION.get_or_init(|| Mutex::new(WebPopupSession::default()))
}

const POPUP_TITLES: &[&str] = &[
    "StudyPop 学习卡片",
    "StudyPop Flashcards",
    "StudyPop Kertaus",
    "StudyPop Kort",
    "StudyPop Lernkarten",
    "StudyPop Cartes",
    "StudyPop Tarjetas",
    "StudyPop フラッシュカード",
];

fn is_web_popup_title(title: &str) -> bool {
    let t = title.trim();
    if t.is_empty() {
        return false;
    }
    if POPUP_TITLES.iter().any(|&p| t.starts_with(p) || t.contains(p)) {
        return true;
    }
    t.contains("127.0.0.1") && t.contains("/popup")
}

unsafe extern "system" fn enum_find_web_popup_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if IsWindowVisible(hwnd) != 0 || IsIconic(hwnd) != 0 {
        let mut cls = [0u16; 64];
        let len = GetClassNameW(hwnd, cls.as_mut_ptr(), cls.len() as i32);
        if len > 0 && String::from_utf16_lossy(&cls[..len as usize]) == "Chrome_WidgetWin_1" {
            let title = get_window_text(hwnd);
            if is_web_popup_title(&title) {
                *(lparam as *mut usize) = hwnd as usize;
                return 0;
            }
        }
    }
    1
}

unsafe fn force_popup_topmost_rect(hwnd: HWND, x: i32, y: i32, w: i32, h: i32) {
    if IsIconic(hwnd) != 0 {
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
    // Toggle NOTOPMOST -> TOPMOST to force DWM to raise the window above all normal foreground apps
    SetWindowPos(hwnd, HWND_NOTOPMOST, x, y, w, h, SWP_NOACTIVATE);
    SetWindowPos(
        hwnd,
        HWND_TOPMOST,
        x,
        y,
        w,
        h,
        SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_FRAMECHANGED,
    );
    let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
    if (ex & (WS_EX_TOPMOST as isize)) == 0 {
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | (WS_EX_TOPMOST as isize));
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            x,
            y,
            w,
            h,
            SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
    crate::win_util::apply_crisp_window_icon(hwnd);
}

pub fn ensure_web_popup_icon() {
    if let Some(hwnd) = find_web_popup_hwnd() {
        unsafe {
            crate::win_util::apply_crisp_window_icon(hwnd);
        }
    }
}

fn find_web_popup_hwnd() -> Option<HWND> {
    let mut found: usize = 0;
    unsafe {
        EnumWindows(
            Some(enum_find_web_popup_proc),
            (&mut found as *mut usize) as LPARAM,
        );
    }
    if found != 0 {
        Some(found as HWND)
    } else {
        None
    }
}

fn compute_popup_rect_sized(mode: &str, base_w: i32, base_h: i32, pos_pref: &str) -> (i32, i32, i32, i32) {
    unsafe {
        let s = dpi_scale();
        let mut work: RECT = std::mem::zeroed();
        if SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut RECT as *mut c_void, 0) == 0 {
            work = RECT {
                left: 0,
                top: 0,
                right: GetSystemMetrics(SM_CXSCREEN),
                bottom: GetSystemMetrics(SM_CYSCREEN) - sc(48, s),
            };
        }
        let avail_w = (work.right - work.left - sc(24, s)).max(sc(360, s));
        let avail_h = (work.bottom - work.top - sc(24, s)).max(sc(340, s));

        let (req_w, req_h, center_win) = if mode == "focus" {
            (880, 740, true)
        } else {
            // Default & "auto" & "bottom_right" all anchor reliably to bottom-right so background popups
            // never clash with active foreground windows in the center of the screen.
            (base_w, base_h, pos_pref == "center")
        };

        let w = sc(req_w, s).min(avail_w);
        let h = sc(req_h, s).min(avail_h);
        let margin = sc(16, s);
        let (x, y) = if center_win {
            (
                work.left + ((work.right - work.left) - w) / 2,
                work.top + ((work.bottom - work.top) - h) / 2,
            )
        } else {
            (
                (work.right - w - margin).max(work.left + sc(8, s)),
                (work.bottom - h - margin).max(work.top + sc(8, s)),
            )
        };
        (x, y, w, h)
    }
}

pub fn get_web_popup_session_json() -> Value {
    let sess = web_popup_session()
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();
    let cfg = load_config();
    let eff_ui_lang = effective_ui_lang(&cfg.ui_lang);
    let mut previews = serde_json::Map::new();
    for c in &sess.cards {
        let arr: Vec<Value> = (1u8..=4)
            .map(|r| Value::String(format_duration_lang(compute_next_schedule(c, r).0, eff_ui_lang)))
            .collect();
        previews.insert(c.id.clone(), Value::Array(arr));
    }
    json!({
        "ok": true,
        "cards": sess.cards,
        "previews": Value::Object(previews),
        "practice_cycle": sess.practice_cycle,
        "preview_mode": sess.preview_mode,
        "wants_wide": sess.wants_wide,
        "ui_lang": cfg.ui_lang,
        "effective_ui_lang": eff_ui_lang,
        "tts_voices": cfg.tts_voices,
        "tts_rate": cfg.tts_rate,
        "popup_auto_speak": cfg.popup_auto_speak,
        "grammar_lang": cfg.grammar_lang,
    })
}

pub fn resize_web_popup_window(mode: &str, card_index: Option<usize>) {
    let sess = web_popup_session()
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();
    let cfg = load_config();
    let idx = card_index.unwrap_or(0);
    let (base_w, base_h) = if let Some(card) = sess.cards.get(idx).or_else(|| sess.cards.first()) {
        cfg.resolve_popup_size(card)
    } else if sess.wants_wide {
        (640, 620)
    } else {
        (460, 520)
    };
    let (x, y, w, h) = compute_popup_rect_sized(mode, base_w, base_h, &cfg.popup_position);
    if let Some(hwnd) = find_web_popup_hwnd() {
        unsafe {
            force_popup_topmost_rect(hwnd, x, y, w, h);
        }
    }
}

fn prepare_popup_profile(profile_dir: &Path) {
    let def_dir = profile_dir.join("Default");
    let _ = std::fs::create_dir_all(&def_dir);
    let first_run = profile_dir.join("First Run");
    if !first_run.exists() {
        let _ = std::fs::write(&first_run, b"");
    }
    // Preserve warm Edge profile caches (including Online Natural voices) while stripping stale window_placement
    let prefs_path = def_dir.join("Preferences");
    if let Ok(raw) = std::fs::read_to_string(&prefs_path) {
        if let Ok(mut v) = serde_json::from_str::<Value>(&raw) {
            if let Some(obj) = v.as_object_mut() {
                obj.remove("window_placement");
                if let Some(b) = obj.get_mut("browser").and_then(|x| x.as_object_mut()) {
                    b.remove("window_placement");
                    b.remove("window_placement_popup");
                }
                if let Ok(out) = serde_json::to_string(&v) {
                    let _ = std::fs::write(&prefs_path, out);
                    return;
                }
            }
        }
    }
    let prefs = r#"{"signin":{"allowed":false,"allowed_on_next_startup":false},"sync_promo":{"show_on_first_run_allowed":false},"browser":{"has_seen_welcome_page":true,"check_default_browser":false},"edge_first_run":{"fre_complete":true},"profile":{"exit_type":"Normal"}}"#;
    let _ = std::fs::write(&prefs_path, prefs);
}

fn launch_adaptive_web_popup(x: i32, y: i32, w: i32, h: i32) {
    let port = crate::control_server::bound_port();
    let ts = now_unix();
    let url = format!("http://127.0.0.1:{}/popup?t={}", port, ts);
    let app_arg = format!("--app={}", url);
    let profile_dir = app_dir().join("ui_profile_popup");
    prepare_popup_profile(&profile_dir);
    let user_data_arg = format!("--user-data-dir={}", profile_dir.display());

    // Edge --window-size / --window-position expect logical DIPs
    let s = dpi_scale().max(1.0);
    let dip_w = ((w as f32) / s).round() as i32;
    let dip_h = ((h as f32) / s).round() as i32;
    let dip_x = ((x as f32) / s).round() as i32;
    let dip_y = ((y as f32) / s).round() as i32;
    let size_arg = format!("--window-size={},{}", dip_w.max(360), dip_h.max(360));
    let pos_arg = format!("--window-position={},{}", dip_x.max(0), dip_y.max(0));

    let edge_candidates = [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
    ];

    let mut launched = false;
    for exe in &edge_candidates {
        if Path::new(exe).exists() {
            if Command::new(exe)
                .args([
                    &app_arg,
                    &user_data_arg,
                    "--new-window",
                    "--disable-extensions",
                    "--disable-sync",
                    "--no-first-run",
                    "--no-default-browser-check",
                    "--disable-signin-promo",
                    "--disable-features=msEdgeFRE,msImplicitSignIn,msEdgeImplicitSignIn,msAccountConsistency,msEdgeMiniMenu,msEdgeSidebarV2,msUndersideButton",
                    "--autoplay-policy=no-user-gesture-required",
                    "--force-dark-mode",
                    &size_arg,
                    &pos_arg,
                    "--proxy-bypass-list=127.0.0.1;localhost",
                ])
                .spawn()
                .is_ok()
            {
                launched = true;
                break;
            }
        }
    }

    if !launched {
        let _ = Command::new("cmd").args(["/C", "start", "", &url]).spawn();
        return;
    }

    // Position exact physical pixel bounds + force HWND_TOPMOST reliably across Edge startup phases
    thread::spawn(move || {
        for _ in 0..120 {
            thread::sleep(Duration::from_millis(60));
            if let Some(hwnd) = find_web_popup_hwnd() {
                unsafe {
                    force_popup_topmost_rect(hwnd, x, y, w, h);
                }
                // Re-enforce after Edge finishes startup layout, initial web paint & async favicon fetch
                for delay_ms in [220u64, 500u64, 900u64, 1800u64, 3500u64] {
                    thread::sleep(Duration::from_millis(delay_ms));
                    if let Some(hwnd_cur) = find_web_popup_hwnd() {
                        unsafe {
                            let mut rc: RECT = std::mem::zeroed();
                            let _ = GetWindowRect(hwnd_cur, &mut rc);
                            let ex = GetWindowLongPtrW(hwnd_cur, GWL_EXSTYLE);
                            let is_top = (ex & (WS_EX_TOPMOST as isize)) != 0;
                            let bad_pos = (rc.left - x).abs() > 8
                                || (rc.top - y).abs() > 8
                                || ((rc.right - rc.left) - w).abs() > 16
                                || ((rc.bottom - rc.top) - h).abs() > 16;
                            if !is_top || bad_pos {
                                force_popup_topmost_rect(hwnd_cur, x, y, w, h);
                            } else {
                                crate::win_util::apply_crisp_window_icon(hwnd_cur);
                            }
                        }
                    } else {
                        break;
                    }
                }
                break;
            }
        }
    });
}

/// Show a round of review cards using the adaptive StudyPop v3.0 HTML5 popup window.
/// - Compact (480x540, bottom-right) for text/word/sentence cards
/// - Wide (720x650, center or bottom-right) automatically for Mandala / Image Occlusion / Image / ErrorBook cards
/// - Expandable to Focus (880x740, centered) via the top expand button
pub unsafe fn trigger_review_popup(
    batch_size: usize,
    deck_filters: &[String],
    popup_mode: &str,
    manual: bool,
) -> bool {
    // On scheduled ticks, do not interrupt an already-visible popup while the user is studying.
    if !manual && find_web_popup_hwnd().is_some() {
        return false;
    }

    let store = load_store();
    let now = now_unix();
    let pool: Vec<VocabCard> = store
        .cards
        .iter()
        .filter(|c| deck_matches_any(&c.deck, deck_filters))
        .cloned()
        .collect();
    let mut due: Vec<VocabCard> = pool
        .iter()
        .filter(|c| c.due_at <= now)
        .cloned()
        .collect();
    due.sort_by_key(|c| c.due_at);

    let take_n = batch_size.max(1);
    let mut preview_mode = false;
    let mut practice_cycle = false;
    let selected: Vec<VocabCard> = if !due.is_empty() {
        due.into_iter().take(take_n).collect()
    } else if !pool.is_empty() && (manual || popup_mode != "due_only") {
        practice_cycle = true;
        let mut all = pool;
        all.sort_by(|a, b| {
            a.last_reviewed_at
                .cmp(&b.last_reviewed_at)
                .then(a.due_at.cmp(&b.due_at))
                .then(a.id.cmp(&b.id))
        });
        let len = all.len();
        let count = take_n.min(len);
        let start = CYCLE_OFFSET.fetch_add(count, Ordering::Relaxed) % len;
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            out.push(all[(start + i) % len].clone());
        }
        out
    } else if manual {
        preview_mode = true;
        vec![
            VocabCard {
                id: "sample_1".to_string(),
                kind: "word".to_string(),
                text: "ephemeral".to_string(),
                phonetic: "/ɪˈfem.ər.əl/".to_string(),
                translation: "短暂的；转瞬即逝的".to_string(),
                pos_def: "[adjective] lasting for a very short time".to_string(),
                source: "示例卡片".to_string(),
                ..Default::default()
            },
            VocabCard {
                id: "sample_2".to_string(),
                kind: "cloze".to_string(),
                text: "在 StudyPop v3.0 中，用 {{c1::双大括号}} 即可快速制作挖空复习卡。".to_string(),
                cloze_index: 1,
                translation: "支持单个或多个 {{c1::...}} / {{c2::...}} 挖空自动拆卡".to_string(),
                source: "示例卡片".to_string(),
                ..Default::default()
            },
            VocabCard {
                id: "sample_3".to_string(),
                kind: "math".to_string(),
                text: "一元二次方程 $ax^2 + bx + c = 0$ 的求根公式是什么？".to_string(),
                translation: "$$x = \\frac{-b \\pm \\sqrt{b^2 - 4ac}}{2a}$$".to_string(),
                note: "在 StudyPop v3.0 中原生离线渲染 LaTeX 公式，图片/视频/代码/选择题弹窗均自动自适应放大。".to_string(),
                source: "示例卡片".to_string(),
                ..Default::default()
            },
        ]
    } else {
        return false;
    };

    let cfg = load_config();
    let wants_wide = selected.iter().any(card_prefers_wide);
    let pos_pref = cfg.popup_position.clone();
    let (init_w, init_h) = selected
        .first()
        .map(|c| cfg.resolve_popup_size(c))
        .unwrap_or((460, 520));

    if let Ok(mut ws) = web_popup_session().lock() {
        ws.cards = selected;
        ws.practice_cycle = practice_cycle;
        ws.preview_mode = preview_mode;
        ws.wants_wide = wants_wide;
        ws.position_pref = pos_pref.clone();
    }

    // Close existing popup window if user manually clicked "Preview Now"
    if let Some(old_hwnd) = find_web_popup_hwnd() {
        PostMessageW(old_hwnd, WM_CLOSE, 0, 0);
        thread::sleep(Duration::from_millis(120));
    }

    let (x, y, w, h) = compute_popup_rect_sized("card", init_w, init_h, &pos_pref);
    launch_adaptive_web_popup(x, y, w, h);
    true
}

#[allow(dead_code)]
pub fn ensure_module_loaded() -> usize {
    let _ = unsafe { GetModuleHandleW(null()) };
    popup_state().lock().map(|s| s.hwnd).unwrap_or(0)
}
