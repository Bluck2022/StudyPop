//! Embedded lightweight HTTP server for HarperWin's Stitch "Lumina Lexis" Control Center.
//! Uses zero extra background RAM when closed: simply opens an Edge/Chrome `--app=` window
//! pointing to `127.0.0.1:18766` when the user opens the Control Center.

use crate::config::{load_config, save_config, save_user_words};
use crate::vocab::{
    apply_review, create_deck, deck_matches, deck_matches_any, list_all_decks, load_store,
    normalize_deck, read_media_file, record_practice_review, save_media_data_url,
};
use crate::win_util::{apply_crisp_window_icon, extract_ico_png, get_window_text};
use crate::{app, post_ui, UiEvent};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::thread;
use std::time::Duration;
use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows_sys::Win32::System::Threading::GetCurrentProcess;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, IsIconic, IsWindowVisible, PostMessageW, SetForegroundWindow,
    ShowWindow, SW_RESTORE, SW_SHOW, WM_CLOSE,
};

const CONTROL_HTML: &str = include_str!("../web/control_center.html");
const POPUP_HTML: &str = include_str!("../web/popup.html");
const CARD_RENDERER_JS: &str = include_str!("../web/card_renderer.js");
const APP_FAVICON: &[u8] = include_bytes!("../assets/harper_win.ico");
pub const DEFAULT_CONTROL_PORT: u16 = 18766;

static BOUND_PORT: AtomicU16 = AtomicU16::new(DEFAULT_CONTROL_PORT);
static SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);

pub fn bound_port() -> u16 {
    BOUND_PORT.load(Ordering::Relaxed)
}

const SETTINGS_WIN_TITLES: &[&str] = &[
    "StudyPop 设置",
    "StudyPop Settings",
    "StudyPop Asetukset",
    "StudyPop Inställningar",
    "StudyPop Einstellungen",
    "StudyPop Paramètres",
    "StudyPop Ajustes",
    "StudyPop 設定",
];

fn is_settings_app_title(title: &str) -> bool {
    let t = title.trim();
    if t.is_empty() {
        return false;
    }
    SETTINGS_WIN_TITLES
        .iter()
        .any(|&p| t.starts_with(p) || t.contains(p))
}

const POPUP_WIN_TITLES: &[&str] = &[
    "StudyPop 学习卡片",
    "StudyPop Flashcards",
    "StudyPop Kertaus",
    "StudyPop Kort",
    "StudyPop Lernkarten",
    "StudyPop Cartes",
    "StudyPop Tarjetas",
    "StudyPop フラッシュカード",
];

fn is_closeable_app_title(title: &str) -> bool {
    let t = title.trim();
    POPUP_WIN_TITLES.iter().any(|&p| t.starts_with(p) || t.contains(p)) || is_settings_app_title(t)
}

fn is_browser_app_window(hwnd: HWND) -> bool {
    unsafe {
        if IsWindowVisible(hwnd) == 0 {
            return false;
        }
        let mut cls = [0u16; 64];
        let len = GetClassNameW(hwnd, cls.as_mut_ptr(), cls.len() as i32);
        if len <= 0 {
            return false;
        }
        let name = String::from_utf16_lossy(&cls[..len as usize]);
        name == "Chrome_WidgetWin_1"
    }
}

unsafe extern "system" fn enum_close_settings_proc(hwnd: HWND, _lparam: LPARAM) -> BOOL {
    if is_browser_app_window(hwnd) {
        let title = get_window_text(hwnd);
        if is_closeable_app_title(&title) {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
    }
    1
}

unsafe extern "system" fn enum_find_settings_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if is_browser_app_window(hwnd) || IsIconic(hwnd) != 0 {
        let mut cls = [0u16; 64];
        let len = GetClassNameW(hwnd, cls.as_mut_ptr(), cls.len() as i32);
        if len > 0 && String::from_utf16_lossy(&cls[..len as usize]) == "Chrome_WidgetWin_1" {
            let title = get_window_text(hwnd);
            if is_settings_app_title(&title) {
                *(lparam as *mut usize) = hwnd as usize;
                return 0;
            }
        }
    }
    1
}

fn find_settings_window_hwnd() -> Option<HWND> {
    let mut found: usize = 0;
    unsafe {
        EnumWindows(
            Some(enum_find_settings_proc),
            (&mut found as *mut usize) as LPARAM,
        );
    }
    if found != 0 {
        Some(found as HWND)
    } else {
        None
    }
}

pub fn ensure_settings_window_icon() {
    if let Some(hwnd) = find_settings_window_hwnd() {
        unsafe {
            apply_crisp_window_icon(hwnd);
        }
    }
}

fn spawn_settings_icon_enforcer() {
    thread::spawn(|| {
        for _ in 0..120 {
            thread::sleep(Duration::from_millis(60));
            if let Some(hwnd) = find_settings_window_hwnd() {
                unsafe {
                    apply_crisp_window_icon(hwnd);
                }
                for delay_ms in [150u64, 350, 700, 1200, 2200, 4000] {
                    thread::sleep(Duration::from_millis(delay_ms));
                    if let Some(h) = find_settings_window_hwnd() {
                        unsafe {
                            apply_crisp_window_icon(h);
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

unsafe extern "system" fn enum_focus_settings_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if is_browser_app_window(hwnd) || IsIconic(hwnd) != 0 {
        let mut cls = [0u16; 64];
        let len = GetClassNameW(hwnd, cls.as_mut_ptr(), cls.len() as i32);
        if len > 0 && String::from_utf16_lossy(&cls[..len as usize]) == "Chrome_WidgetWin_1" {
            let title = get_window_text(hwnd);
            if is_settings_app_title(&title) {
                if IsIconic(hwnd) != 0 {
                    ShowWindow(hwnd, SW_RESTORE);
                } else {
                    ShowWindow(hwnd, SW_SHOW);
                }
                SetForegroundWindow(hwnd);
                apply_crisp_window_icon(hwnd);
                if lparam != 0 {
                    *(lparam as *mut bool) = true;
                }
                return 0;
            }
        }
    }
    1
}

/// Immediately close any open HarperWin Settings `--app=` browser window when exiting from tray.
pub fn close_control_center_window() {
    SHUTTING_DOWN.store(true, Ordering::SeqCst);
    unsafe {
        EnumWindows(Some(enum_close_settings_proc), 0);
    }
}

/// If a Settings window is already open (or minimized in taskbar), restore & focus it instead of opening a duplicate.
fn focus_existing_settings_window() -> bool {
    let mut found = false;
    unsafe {
        EnumWindows(
            Some(enum_focus_settings_proc),
            (&mut found as *mut bool) as LPARAM,
        );
    }
    found
}

pub fn start_control_server() -> u16 {
    let listener = match TcpListener::bind(("127.0.0.1", DEFAULT_CONTROL_PORT))
        .or_else(|_| TcpListener::bind(("127.0.0.1", 0)))
    {
        Ok(l) => l,
        Err(_) => return DEFAULT_CONTROL_PORT,
    };
    let port = listener
        .local_addr()
        .map(|a| a.port())
        .unwrap_or(DEFAULT_CONTROL_PORT);
    BOUND_PORT.store(port, Ordering::Relaxed);

    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            thread::spawn(move || handle_client(stream));
        }
    });
    port
}

pub fn open_control_center_window() {
    if focus_existing_settings_window() {
        return;
    }
    let port = BOUND_PORT.load(Ordering::Relaxed);
    open_control_center_port(port);
}

fn prepare_clean_profile(profile_dir: &Path) {
    let def_dir = profile_dir.join("Default");
    let _ = std::fs::create_dir_all(&def_dir);
    let first_run = profile_dir.join("First Run");
    if !first_run.exists() {
        let _ = std::fs::write(&first_run, b"");
    }
    let prefs_path = def_dir.join("Preferences");
    if !prefs_path.exists() {
        let prefs = r#"{"signin":{"allowed":false,"allowed_on_next_startup":false},"sync_promo":{"show_on_first_run_allowed":false},"browser":{"has_seen_welcome_page":true,"check_default_browser":false},"edge_first_run":{"fre_complete":true},"profile":{"exit_type":"Normal"}}"#;
        let _ = std::fs::write(&prefs_path, prefs);
    }
}

pub fn open_control_center_port(port: u16) {
    let url = format!("http://127.0.0.1:{}", port);
    let app_arg = format!("--app={}", url);
    let profile_dir = crate::config::app_dir().join("ui_profile_ctrl");
    prepare_clean_profile(&profile_dir);
    let user_data_arg = format!("--user-data-dir={}", profile_dir.display());

    let edge_candidates = [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
    ];

    for exe in &edge_candidates {
        if Path::new(exe).exists() {
            if Command::new(exe)
                .args([
                    &app_arg,
                    &user_data_arg,
                    "--disable-extensions",
                    "--disable-sync",
                    "--no-first-run",
                    "--no-default-browser-check",
                    "--disable-signin-promo",
                    "--disable-features=msEdgeFRE,msImplicitSignIn,msEdgeImplicitSignIn,msAccountConsistency,msEdgeMiniMenu,msEdgeSidebarV2,msUndersideButton",
                    "--force-dark-mode",
                    "--window-size=980,680",
                    "--proxy-bypass-list=127.0.0.1;localhost",
                ])
                .spawn()
                .is_ok()
            {
                spawn_settings_icon_enforcer();
                return;
            }
        }
    }

    let _ = Command::new("cmd").args(["/C", "start", "", &url]).spawn();
}

fn current_memory_mb() -> f64 {
    unsafe {
        let mut pmc: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        pmc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        if GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb) != 0 {
            return (pmc.WorkingSetSize as f64) / 1_048_576.0;
        }
    }
    0.0
}

fn build_state_json() -> Value {
    if SHUTTING_DOWN.load(Ordering::SeqCst) {
        return json!({ "ok": false, "shutdown": true });
    }
    let a = app();
    // Sync popup_decks, ui_lang, tts_voices & tts_rate from disk config.json so edits made in HarperStudy reflect live!
    let disk_cfg = load_config();
    let cfg = if let Ok(mut c) = a.config.lock() {
        c.popup_decks = disk_cfg.popup_decks;
        c.popup_deck = disk_cfg.popup_deck;
        c.popup_mode = disk_cfg.popup_mode;
        c.popup_position = disk_cfg.popup_position;
        c.popup_auto_speak = disk_cfg.popup_auto_speak;
        c.popup_sizes = disk_cfg.popup_sizes;
        c.ui_lang = disk_cfg.ui_lang;
        c.tts_voices = disk_cfg.tts_voices;
        c.tts_rate = disk_cfg.tts_rate;
        c.clone()
    } else {
        disk_cfg
    };
    let store = load_store();
    let now = crate::vocab::now_unix();
    let total = store.cards.len();
    let due = store.cards.iter().filter(|c| c.due_at <= now).count();
    let decks = list_all_decks(&store);
    let mut deck_counts = serde_json::Map::new();
    for d in &decks {
        let dt = store.cards.iter().filter(|c| deck_matches(&c.deck, d)).count();
        let dd = store.cards.iter().filter(|c| c.due_at <= now && deck_matches(&c.deck, d)).count();
        deck_counts.insert(d.clone(), json!({ "total": dt, "due": dd }));
    }
    let eff_popup_decks = cfg.effective_popup_decks();
    let popup_due = store
        .cards
        .iter()
        .filter(|c| c.due_at <= now && deck_matches_any(&c.deck, &eff_popup_decks))
        .count();
    let popup_total = store
        .cards
        .iter()
        .filter(|c| deck_matches_any(&c.deck, &eff_popup_decks))
        .count();
    let installed_tags = crate::win_spell::list_supported_languages();
    let mut ready_map = serde_json::Map::new();
    ready_map.insert("en".to_string(), Value::Bool(true)); // Built-in harper-core
    for &code in crate::win_spell::COMMON_LANG_CODES {
        if code == "en" {
            continue;
        }
        let ready = crate::win_spell::resolve_installed_tag(code).is_some();
        ready_map.insert(code.to_string(), Value::Bool(ready));
    }
    let mut install_map_json = serde_json::Map::new();
    for (k, st) in crate::win_spell::get_install_statuses() {
        install_map_json.insert(
            k,
            json!({
                "state": st.state,
                "message": st.message,
            }),
        );
    }
    let eff_ui_lang = crate::config::effective_ui_lang(&cfg.ui_lang);
    json!({
        "ok": true,
        "config": cfg,
        "effective_ui_lang": eff_ui_lang,
        "auto_start": crate::config::is_auto_start_enabled(),
        "total_cards": total,
        "due_cards": due,
        "popup_due_cards": popup_due,
        "popup_total_cards": popup_total,
        "popup_decks": eff_popup_decks,
        "decks": decks,
        "deck_counts": Value::Object(deck_counts),
        "memory_mb": current_memory_mb(),
        "installed_spell_langs": installed_tags,
        "lang_pack_ready": Value::Object(ready_map),
        "lang_install_status": Value::Object(install_map_json),
        "remote_status": crate::remote_mgr::get_status_json(),
    })
}

fn handle_client(mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let mut buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 8192];

    let header_end;
    loop {
        match stream.read(&mut tmp) {
            Ok(0) => return,
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                if let Some(pos) = find_bytes(&buf, b"\r\n\r\n") {
                    header_end = pos + 4;
                    break;
                }
                if buf.len() > 65536 {
                    return;
                }
            }
            Err(_) => return,
        }
    }

    let head_str = String::from_utf8_lossy(&buf[..header_end]).into_owned();
    let mut lines = head_str.lines();
    let req_line = lines.next().unwrap_or("");
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("GET").to_string();
    let full_path = parts.next().unwrap_or("/");
    let path = full_path.split('?').next().unwrap_or("/").to_string();

    let mut content_len: usize = 0;
    let mut range_hdr: Option<String> = None;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse().unwrap_or(0);
            } else if k.trim().eq_ignore_ascii_case("range") {
                range_hdr = Some(v.trim().to_string());
            }
        }
    }

    while buf.len() < header_end + content_len && buf.len() < 80_000_000 {
        match stream.read(&mut tmp) {
            Ok(0) | Err(_) => break,
            Ok(n) => buf.extend_from_slice(&tmp[..n]),
        }
    }
    let body_bytes = &buf[header_end..(header_end + content_len).min(buf.len())];
    let body_str = String::from_utf8_lossy(body_bytes);

    if method == "GET" && path.starts_with("/media/") {
        let name = &path["/media/".len()..];
        if let Some((ct, data)) = read_media_file(name) {
            send_media_with_range(&mut stream, ct, &data, range_hdr.as_deref());
        } else {
            send_response(&mut stream, "404 Not Found", "text/plain", b"not found");
        }
        return;
    }

    match (method.as_str(), path.as_str()) {
        ("GET", "/") | ("GET", "/index.html") => {
            send_response(
                &mut stream,
                "200 OK",
                "text/html; charset=utf-8",
                CONTROL_HTML.as_bytes(),
            );
        }
        ("GET", "/popup") => {
            send_response(
                &mut stream,
                "200 OK",
                "text/html; charset=utf-8",
                POPUP_HTML.as_bytes(),
            );
        }
        ("GET", "/shared/card_renderer.js") => {
            send_response(
                &mut stream,
                "200 OK",
                "application/javascript; charset=utf-8",
                CARD_RENDERER_JS.as_bytes(),
            );
        }
        ("GET", "/favicon.ico") => {
            send_response(&mut stream, "200 OK", "image/x-icon", APP_FAVICON);
        }
        ("GET", "/icon-256.png") => {
            if let Some(png) = extract_ico_png(APP_FAVICON, 256) {
                send_response(&mut stream, "200 OK", "image/png", png);
            } else {
                send_response(&mut stream, "200 OK", "image/x-icon", APP_FAVICON);
            }
        }
        ("GET", "/icon-64.png") => {
            if let Some(png) = extract_ico_png(APP_FAVICON, 64) {
                send_response(&mut stream, "200 OK", "image/png", png);
            } else {
                send_response(&mut stream, "200 OK", "image/x-icon", APP_FAVICON);
            }
        }
        ("GET", "/api/popup/session") => {
            crate::review_popup::ensure_web_popup_icon();
            send_json(&mut stream, &crate::review_popup::get_web_popup_session_json());
        }
        ("POST", "/api/popup/grade") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let rating = v.get("rating").and_then(|x| x.as_u64()).unwrap_or(3) as u8;
            let practice = v.get("practice_cycle").and_then(|x| x.as_bool()).unwrap_or(false);
            if !id.is_empty() {
                if practice && rating != 1 {
                    let _ = record_practice_review(id);
                } else {
                    let _ = apply_review(id, rating);
                }
            }
            send_json(&mut stream, &json!({ "ok": true }));
        }
        ("POST", "/api/popup/resize") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let mode = v.get("mode").and_then(|x| x.as_str()).unwrap_or("card");
            let idx = v.get("index").and_then(|x| x.as_u64()).map(|n| n as usize);
            crate::review_popup::resize_web_popup_window(mode, idx);
            send_json(&mut stream, &json!({ "ok": true }));
        }
        ("POST", "/api/media/upload") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let data_url = v.get("data_url").and_then(|x| x.as_str()).unwrap_or("");
            match save_media_data_url(data_url) {
                Ok(fname) => send_json(
                    &mut stream,
                    &json!({ "ok": true, "filename": fname, "url": format!("/media/{}", fname) }),
                ),
                Err(e) => send_json(&mut stream, &json!({ "ok": false, "error": e })),
            }
        }
        ("GET", "/api/state") => {
            ensure_settings_window_icon();
            send_json(&mut stream, &build_state_json());
        }
        ("POST", "/api/remote/check") => {
            let res = crate::remote_mgr::sync_remote_config(true);
            let st = crate::remote_mgr::get_status_json();
            match res {
                Ok(()) => send_json(&mut stream, &json!({ "ok": true, "remote_status": st })),
                Err(e) => send_json(&mut stream, &json!({ "ok": false, "error": e, "remote_status": st })),
            }
        }
        ("POST", "/api/remote/skip") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            if let Some(ver) = v.get("version").and_then(|x| x.as_str()) {
                crate::remote_mgr::skip_version(ver);
            }
            send_json(&mut stream, &json!({ "ok": true, "remote_status": crate::remote_mgr::get_status_json() }));
        }
        ("POST", "/api/remote/dismiss-announcement") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            if let Some(id) = v.get("id").and_then(|x| x.as_str()) {
                crate::remote_mgr::dismiss_announcement(id);
            }
            send_json(&mut stream, &json!({ "ok": true, "remote_status": crate::remote_mgr::get_status_json() }));
        }
        ("POST", "/api/config") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let a = app();
            let mut need_timer_reset = false;
            let mut new_dialect: Option<String> = None;
            let mut need_tr_cache_clear = false;

            if let Ok(mut cfg) = a.config.lock() {
                if let Some(ul) = v.get("ui_lang").and_then(|x| x.as_str()) {
                    if matches!(ul, "auto" | "zh" | "en" | "fi" | "sv" | "de" | "fr" | "es" | "ja") {
                        cfg.ui_lang = ul.to_string();
                    }
                }
                if let Some(m) = v.get("auto_mode").and_then(|x| x.as_str()) {
                    if matches!(m, "bubble" | "auto" | "off") {
                        cfg.auto_mode = m.to_string();
                    }
                }
                if let Some(ms) = v.get("auto_check_delay_ms").and_then(|x| x.as_u64()) {
                    cfg.auto_check_delay_ms = (ms as u32).clamp(300, 10000);
                }
                if let Some(d) = v.get("dialect").and_then(|x| x.as_str()) {
                    if matches!(d, "American" | "British" | "Canadian" | "Australian") {
                        cfg.dialect = d.to_string();
                        new_dialect = Some(d.to_string());
                    }
                }
                if let Some(gl) = v.get("grammar_lang").and_then(|x| x.as_str()) {
                    if gl == "auto" || crate::win_spell::COMMON_LANG_CODES.contains(&gl) {
                        cfg.grammar_lang = gl.to_string();
                    }
                }
                if let Some(lt) = v.get("lookup_target_lang").and_then(|x| x.as_str()) {
                    if lt == "auto" || crate::win_spell::COMMON_LANG_CODES.contains(&lt) {
                        cfg.lookup_target_lang = lt.to_string();
                    }
                }
                if let Some(b) = v.get("auto_select_all").and_then(|x| x.as_bool()) {
                    cfg.auto_select_all = b;
                }
                if let Some(b) = v.get("analytics_consent").and_then(|x| x.as_bool()) {
                    cfg.analytics_consent = b;
                }
                if let Some(b) = v.get("popup_enabled").and_then(|x| x.as_bool()) {
                    cfg.popup_enabled = b;
                    need_timer_reset = true;
                }
                if let Some(mins) = v.get("popup_interval_minutes").and_then(|x| x.as_f64()) {
                    if mins.is_finite() && mins >= 1.0 {
                        cfg.popup_interval_minutes = mins;
                        need_timer_reset = true;
                    }
                }
                if let Some(cnt) = v.get("popup_batch_size").and_then(|x| x.as_u64()) {
                    if cnt >= 1 {
                        cfg.popup_batch_size = cnt as usize;
                    }
                }
                if let Some(pm) = v.get("popup_mode").and_then(|x| x.as_str()) {
                    cfg.popup_mode = if pm == "due_only" {
                        "due_only".to_string()
                    } else {
                        "smart".to_string()
                    };
                }
                if let Some(pp) = v.get("popup_position").and_then(|x| x.as_str()) {
                    if matches!(pp, "auto" | "bottom_right" | "center") {
                        cfg.popup_position = pp.to_string();
                    }
                }
                if let Some(b) = v.get("popup_auto_speak").and_then(|x| x.as_bool()) {
                    cfg.popup_auto_speak = b;
                }
                if let Some(ps) = v.get("popup_sizes").and_then(|x| x.as_object()) {
                    if let Some(m) = ps.get("mode").and_then(|x| x.as_str()) {
                        cfg.popup_sizes.mode = if m == "custom" { "custom" } else { "auto" }.to_string();
                    }
                    let parse_dim = |obj: &serde_json::Map<String, Value>, key: &str| -> Option<crate::config::PopupDim> {
                        let d = obj.get(key)?.as_object()?;
                        let w = d.get("w")?.as_u64()? as u32;
                        let h = d.get("h")?.as_u64()? as u32;
                        Some(crate::config::PopupDim {
                            w: w.clamp(360, 1200),
                            h: h.clamp(340, 960),
                        })
                    };
                    if let Some(d) = parse_dim(ps, "text") { cfg.popup_sizes.text = d; }
                    if let Some(d) = parse_dim(ps, "visual") { cfg.popup_sizes.visual = d; }
                    if let Some(d) = parse_dim(ps, "interactive") { cfg.popup_sizes.interactive = d; }
                    if let Some(d) = parse_dim(ps, "code") { cfg.popup_sizes.code = d; }
                    if let Some(ov) = ps.get("deck_overrides").and_then(|x| x.as_object()) {
                        let mut clean_ov = std::collections::BTreeMap::new();
                        for (dk, dv) in ov {
                            let norm = normalize_deck(dk);
                            if let Some(do_obj) = dv.as_object() {
                                if let (Some(w), Some(h)) = (
                                    do_obj.get("w").and_then(|x| x.as_u64()),
                                    do_obj.get("h").and_then(|x| x.as_u64()),
                                ) {
                                    clean_ov.insert(
                                        norm,
                                        crate::config::PopupDim {
                                            w: (w as u32).clamp(360, 1200),
                                            h: (h as u32).clamp(340, 960),
                                        },
                                    );
                                }
                            }
                        }
                        cfg.popup_sizes.deck_overrides = clean_ov;
                    }
                }
                if let Some(arr) = v.get("popup_decks").and_then(|x| x.as_array()) {
                    let is_none = arr.iter().any(|item| {
                        item.as_str()
                            .map(|s| {
                                let t = s.trim();
                                t == "__NONE__" || t == "NONE"
                            })
                            .unwrap_or(false)
                    });
                    if is_none {
                        cfg.popup_decks = vec!["__NONE__".to_string()];
                        cfg.popup_deck = "__NONE__".to_string();
                    } else {
                        let mut clean = Vec::new();
                        for item in arr {
                            if let Some(s) = item.as_str() {
                                if s != "ALL" && !s.trim().is_empty() {
                                    let n = normalize_deck(s);
                                    if !clean.contains(&n) {
                                        clean.push(n);
                                    }
                                }
                            }
                        }
                        cfg.popup_decks = clean.clone();
                        cfg.popup_deck = if clean.is_empty() {
                            "ALL".to_string()
                        } else {
                            clean[0].clone()
                        };
                    }
                } else if let Some(pd) = v.get("popup_deck").and_then(|x| x.as_str()) {
                    let pt = pd.trim();
                    if pt == "__NONE__" || pt == "NONE" {
                        cfg.popup_deck = "__NONE__".to_string();
                        cfg.popup_decks = vec!["__NONE__".to_string()];
                    } else if pt.is_empty() || pt == "ALL" {
                        cfg.popup_deck = "ALL".to_string();
                        cfg.popup_decks.clear();
                    } else {
                        let n = normalize_deck(pt);
                        cfg.popup_deck = n.clone();
                        cfg.popup_decks = vec![n];
                    }
                }
                if let Some(sd) = v.get("default_save_deck").and_then(|x| x.as_str()) {
                    cfg.default_save_deck = normalize_deck(sd);
                }
                if let Some(p) = v.get("translate_provider").and_then(|x| x.as_str()) {
                    cfg.translate_provider = if p == "openai" {
                        "openai".to_string()
                    } else {
                        "auto".to_string()
                    };
                    need_tr_cache_clear = true;
                }
                if let Some(u) = v.get("llm_base_url").and_then(|x| x.as_str()) {
                    cfg.llm_base_url = u.trim().to_string();
                    need_tr_cache_clear = true;
                }
                if let Some(k) = v.get("llm_api_key").and_then(|x| x.as_str()) {
                    cfg.llm_api_key = k.trim().to_string();
                    need_tr_cache_clear = true;
                }
                if let Some(m) = v.get("llm_model").and_then(|x| x.as_str()) {
                    if !m.trim().is_empty() {
                        cfg.llm_model = m.trim().to_string();
                        need_tr_cache_clear = true;
                    }
                }
                if let Some(obj) = v.get("tts_voices").and_then(|x| x.as_object()) {
                    for (lang_k, val_v) in obj {
                        let lk = lang_k.trim().to_lowercase();
                        if !lk.is_empty() {
                            let vn = val_v.as_str().unwrap_or("").trim().to_string();
                            if vn.is_empty() {
                                cfg.tts_voices.remove(&lk);
                            } else {
                                cfg.tts_voices.insert(lk, vn);
                            }
                        }
                    }
                }
                if let Some(r) = v.get("tts_rate").and_then(|x| x.as_f64()) {
                    if (0.5..=1.8).contains(&r) {
                        cfg.tts_rate = (r * 100.0).round() / 100.0;
                    }
                }
                save_config(&cfg);
            }

            if let Some(en) = v.get("auto_start").and_then(|x| x.as_bool()) {
                if let Err(e) = crate::config::set_auto_start(en) {
                    send_json(&mut stream, &json!({ "ok": false, "error": e }));
                    return;
                }
            }
            if let Some(d) = new_dialect {
                if let Ok(mut eng) = a.grammar.lock() {
                    eng.set_dialect(&d);
                }
            }
            if need_tr_cache_clear {
                a.translator.clear_cache();
            }
            if need_timer_reset {
                post_ui(UiEvent::ResetPopupTimer);
            }
            post_ui(UiEvent::SyncMainControls);
            send_json(&mut stream, &build_state_json());
        }
        ("POST", "/api/hotkey") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let hk = v
                .get("hotkey")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if hk.is_empty() {
                send_json(&mut stream, &json!({ "ok": false, "error": "快捷键不能为空" }));
                return;
            }
            let (tx, rx) = std::sync::mpsc::channel::<bool>();
            post_ui(UiEvent::UpdateLookupHotkey {
                hotkey: hk.clone(),
                reply: tx,
            });
            let ok = rx.recv_timeout(Duration::from_secs(2)).unwrap_or(false);
            if ok {
                send_json(&mut stream, &build_state_json());
            } else {
                send_json(
                    &mut stream,
                    &json!({ "ok": false, "error": format!("{} 已被其他软件占用，请换一组组合键", hk) }),
                );
            }
        }
        ("POST", "/api/check") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let a = app();
            let cfg = a.config.lock().map(|c| c.clone()).unwrap_or_default();
            let lang = v
                .get("lang")
                .and_then(|x| x.as_str())
                .unwrap_or(&cfg.grammar_lang)
                .to_string();
            if let Ok(mut eng) = a.grammar.lock() {
                let multi = a.translator.check_grammar_multi(text, &lang, &cfg, &mut eng);
                let res = multi.fix;
                let changes: Vec<Value> = res
                    .changes
                    .iter()
                    .map(|c| {
                        json!({
                            "kind": c.kind,
                            "from": c.from,
                            "to": c.to,
                            "message": c.message,
                        })
                    })
                    .collect();
                send_json(
                    &mut stream,
                    &json!({
                        "ok": true,
                        "changed": res.changed,
                        "fixed": res.fixed,
                        "elapsed_ms": res.elapsed_ms,
                        "engine": multi.engine,
                        "note": multi.note,
                        "missing_lang_code": multi.missing_lang_code,
                        "missing_lang_name": multi.missing_lang_name,
                        "changes": changes,
                    }),
                );
            } else {
                send_json(&mut stream, &json!({ "ok": false, "error": "Grammar engine busy" }));
            }
        }
        ("POST", "/api/words") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let raw = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let words: Vec<String> = raw.split_whitespace().map(|s| s.to_string()).collect();
            if !words.is_empty() {
                if let Ok(mut eng) = app().grammar.lock() {
                    eng.add_words(&words);
                }
                save_user_words(&words);
            }
            send_json(&mut stream, &json!({ "ok": true, "added": words.len() }));
        }
        ("POST", "/api/action/translate-bar") => {
            post_ui(UiEvent::OpenTranslateBar);
            send_json(&mut stream, &json!({ "ok": true }));
        }
        ("POST", "/api/action/open-study") => {
            crate::launch_study_app();
            send_json(&mut stream, &json!({ "ok": true }));
        }
        ("POST", "/api/decks/create") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let name = v.get("name").and_then(|x| x.as_str()).unwrap_or("");
            match create_deck(name) {
                Ok(deck) => {
                    let mut st = build_state_json();
                    if let Some(obj) = st.as_object_mut() {
                        obj.insert("created_deck".to_string(), Value::String(deck));
                    }
                    send_json(&mut stream, &st);
                }
                Err(e) => send_json(&mut stream, &json!({ "ok": false, "error": e })),
            }
        }
        ("POST", "/api/action/popup-now") => {
            post_ui(UiEvent::TriggerPopupNow);
            send_json(&mut stream, &json!({ "ok": true }));
        }
        ("POST", "/api/action/install-lang-pack") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let code = v.get("lang").and_then(|x| x.as_str()).unwrap_or("");
            match crate::win_spell::start_install_language_pack(code) {
                Ok(()) => send_json(&mut stream, &build_state_json()),
                Err(e) => send_json(&mut stream, &json!({ "ok": false, "error": e })),
            }
        }
        ("POST", "/api/action/open-lang-settings") => {
            crate::win_spell::open_windows_language_settings();
            send_json(&mut stream, &json!({ "ok": true }));
        }
        _ => {
            send_response(&mut stream, "404 Not Found", "text/plain", b"Not Found");
        }
    }
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn send_json(stream: &mut TcpStream, v: &Value) {
    let data = serde_json::to_vec(v).unwrap_or_else(|_| b"{}".to_vec());
    send_response(stream, "200 OK", "application/json; charset=utf-8", &data);
}

fn send_media_with_range(stream: &mut TcpStream, content_type: &str, data: &[u8], range: Option<&str>) {
    let total = data.len();
    if let Some(r) = range {
        if let Some(spec) = r.strip_prefix("bytes=") {
            if let Some((s_str, e_str)) = spec.split_once('-') {
                let start: usize = s_str.trim().parse().unwrap_or(0);
                let end: usize = if e_str.trim().is_empty() {
                    total.saturating_sub(1)
                } else {
                    e_str.trim().parse().unwrap_or(total.saturating_sub(1)).min(total.saturating_sub(1))
                };
                if start < total && start <= end {
                    let slice = &data[start..=end];
                    let header = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Type: {}\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {}-{}/{}\r\nContent-Length: {}\r\nCache-Control: public, max-age=86400\r\nConnection: close\r\n\r\n",
                        content_type, start, end, total, slice.len()
                    );
                    let _ = stream.write_all(header.as_bytes());
                    let _ = stream.write_all(slice);
                    let _ = stream.flush();
                    return;
                }
            }
        }
    }
    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\nCache-Control: public, max-age=86400\r\nConnection: close\r\n\r\n",
        content_type, total
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(data);
    let _ = stream.flush();
}

fn send_response(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8]) {
    let header = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        status,
        content_type,
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}
