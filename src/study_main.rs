#![cfg_attr(windows, windows_subsystem = "windows")]

mod apkg;
mod config;
mod vocab;

use crate::config::{effective_ui_lang, load_config, save_config};

use crate::vocab::{
    apply_review, compute_next_schedule, create_deck, deck_matches, delete_deck, export_anki_csv,
    export_obsidian_markdown, format_duration_lang, list_all_decks, load_store, normalize_deck,
    now_unix, read_media_file, rename_deck, save_media_data_url, save_rich_card, save_store,
    unix_to_ymd, upsert_card, upsert_card_in_deck, RichCardPayload, DEFAULT_DECK,
};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
#[cfg(windows)]
use std::path::Path;
#[cfg(windows)]
use std::process::Command;
#[cfg(windows)]
use std::ptr::null;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU16, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::Duration;
#[cfg(windows)]
use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
#[cfg(windows)]
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
#[cfg(windows)]
use windows_sys::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetSystemMetrics, GetWindowTextLengthW, GetWindowTextW, IsIconic,
    IsWindowVisible, LoadImageW, SendMessageTimeoutW, SetForegroundWindow, ShowWindow, HICON,
    ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_DEFAULTSIZE, LR_SHARED, SMTO_ABORTIFHUNG, SMTO_NORMAL,
    SM_CXICON, SM_CXSMICON, SW_RESTORE, SW_SHOW, WM_GETICON, WM_SETICON,
};

#[cfg(any(target_os = "macos", target_os = "linux"))]
static UNIX_FOCUS_PROXY: OnceLock<tao::event_loop::EventLoopProxy<()>> = OnceLock::new();

const STUDY_HTML: &str = include_str!("../web/study.html");
const CARD_RENDERER_JS: &str = include_str!("../web/card_renderer.js");
const STUDY_FAVICON: &[u8] = include_bytes!("../assets/harper_study.ico");
const DEFAULT_PORT: u16 = 18765;
static BOUND_PORT: AtomicU16 = AtomicU16::new(DEFAULT_PORT);

#[cfg(windows)]
const STUDY_WIN_TITLES: &[&str] = &[
    "StudyPop 单词本",
    "StudyPop Vocabulary",
    "StudyPop Sanasto",
    "StudyPop Ordlista",
    "StudyPop Vokabeln",
    "StudyPop Vocabulaire",
    "StudyPop Vocabulario",
    "StudyPop 単語帳",
];

#[cfg(windows)]
fn snap_icon_px(px: i32, min_px: i32) -> i32 {
    let target = px.max(min_px);
    for &sz in &[16, 24, 32, 48, 64, 128, 256] {
        if target <= sz {
            return sz;
        }
    }
    256
}

#[cfg(windows)]
fn load_study_icon(big: bool) -> HICON {
    unsafe {
        let hinst = GetModuleHandleW(null());
        let px = if big {
            snap_icon_px(GetSystemMetrics(SM_CXICON), 64)
        } else {
            snap_icon_px(GetSystemMetrics(SM_CXSMICON), 16)
        };
        let h = LoadImageW(hinst, 1 as *const u16, IMAGE_ICON, px, px, LR_SHARED) as HICON;
        if !h.is_null() {
            return h;
        }
        LoadImageW(
            hinst,
            1 as *const u16,
            IMAGE_ICON,
            0,
            0,
            LR_DEFAULTSIZE | LR_SHARED,
        ) as HICON
    }
}

#[cfg(windows)]
unsafe fn apply_study_window_icon(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    static BIG_HICON: OnceLock<usize> = OnceLock::new();
    static SMALL_HICON: OnceLock<usize> = OnceLock::new();
    let big = *BIG_HICON.get_or_init(|| load_study_icon(true) as usize);
    let small = *SMALL_HICON.get_or_init(|| load_study_icon(false) as usize);

    if big != 0 {
        let mut cur_big: usize = 0;
        let ok = SendMessageTimeoutW(
            hwnd,
            WM_GETICON,
            ICON_BIG as usize,
            0,
            SMTO_ABORTIFHUNG | SMTO_NORMAL,
            250,
            &mut cur_big,
        );
        if ok == 0 || cur_big != big {
            let mut _res: usize = 0;
            SendMessageTimeoutW(
                hwnd,
                WM_SETICON,
                ICON_BIG as usize,
                big as isize,
                SMTO_ABORTIFHUNG | SMTO_NORMAL,
                250,
                &mut _res,
            );
        }
    }
    if small != 0 {
        let mut cur_small: usize = 0;
        let ok = SendMessageTimeoutW(
            hwnd,
            WM_GETICON,
            ICON_SMALL as usize,
            0,
            SMTO_ABORTIFHUNG | SMTO_NORMAL,
            250,
            &mut cur_small,
        );
        if ok == 0 || cur_small != small {
            let mut _res: usize = 0;
            SendMessageTimeoutW(
                hwnd,
                WM_SETICON,
                ICON_SMALL as usize,
                small as isize,
                SMTO_ABORTIFHUNG | SMTO_NORMAL,
                250,
                &mut _res,
            );
        }
    }
}

#[cfg(windows)]
fn get_win_title(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        let copied = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        String::from_utf16_lossy(&buf[..copied as usize])
    }
}

#[cfg(windows)]
fn is_study_app_title(title: &str) -> bool {
    let t = title.trim();
    if t.is_empty() {
        return false;
    }
    STUDY_WIN_TITLES
        .iter()
        .any(|&p| t.starts_with(p) || t.contains(p))
}

#[cfg(windows)]
unsafe extern "system" fn enum_find_study_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if IsWindowVisible(hwnd) != 0 || IsIconic(hwnd) != 0 {
        let mut cls = [0u16; 64];
        let len = GetClassNameW(hwnd, cls.as_mut_ptr(), cls.len() as i32);
        if len > 0 && String::from_utf16_lossy(&cls[..len as usize]) == "Chrome_WidgetWin_1" {
            let title = get_win_title(hwnd);
            if is_study_app_title(&title) {
                *(lparam as *mut usize) = hwnd as usize;
                return 0;
            }
        }
    }
    1
}

#[cfg(windows)]
fn find_study_window_hwnd() -> Option<HWND> {
    let mut found: usize = 0;
    unsafe {
        EnumWindows(
            Some(enum_find_study_proc),
            (&mut found as *mut usize) as LPARAM,
        );
    }
    if found != 0 {
        Some(found as HWND)
    } else {
        None
    }
}

#[cfg(windows)]
fn ensure_study_window_icon() {
    if let Some(hwnd) = find_study_window_hwnd() {
        unsafe {
            apply_study_window_icon(hwnd);
        }
    }
}

#[cfg(not(windows))]
fn ensure_study_window_icon() {}

#[cfg(windows)]
fn focus_existing_study_window() -> bool {
    if let Some(hwnd) = find_study_window_hwnd() {
        unsafe {
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            } else {
                ShowWindow(hwnd, SW_SHOW);
            }
            SetForegroundWindow(hwnd);
            apply_study_window_icon(hwnd);
        }
        return true;
    }
    false
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn focus_existing_study_window() -> bool {
    if let Some(proxy) = UNIX_FOCUS_PROXY.get() {
        let _ = proxy.send_event(());
        return true;
    }
    false
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn focus_existing_study_window() -> bool {
    false
}

#[cfg(windows)]
fn spawn_study_icon_enforcer() {
    thread::spawn(|| {
        for _ in 0..120 {
            thread::sleep(Duration::from_millis(60));
            if let Some(hwnd) = find_study_window_hwnd() {
                unsafe {
                    apply_study_window_icon(hwnd);
                }
                for delay_ms in [150u64, 350, 700, 1200, 2200, 4000] {
                    thread::sleep(Duration::from_millis(delay_ms));
                    if let Some(h) = find_study_window_hwnd() {
                        unsafe {
                            apply_study_window_icon(h);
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

fn extract_ico_png(ico: &'static [u8], target_size: u16) -> Option<&'static [u8]> {
    if ico.len() < 6 {
        return None;
    }
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    for i in 0..count {
        let off = 6 + i * 16;
        if off + 16 > ico.len() {
            break;
        }
        let w = if ico[off] == 0 { 256u16 } else { ico[off] as u16 };
        let size =
            u32::from_le_bytes([ico[off + 8], ico[off + 9], ico[off + 10], ico[off + 11]]) as usize;
        let img_off = u32::from_le_bytes([
            ico[off + 12],
            ico[off + 13],
            ico[off + 14],
            ico[off + 15],
        ]) as usize;
        if w == target_size && img_off + size <= ico.len() && size >= 8 {
            let slice = &ico[img_off..img_off + size];
            if slice.starts_with(b"\x89PNG\r\n\x1a\n") {
                return Some(slice);
            }
        }
    }
    None
}

fn main() {
    #[cfg(windows)]
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--selftest") {
        run_selftest();
        return;
    }

    // CLI / drag-and-drop import support (.apkg / .csv / .tsv / .md):
    //   StudyPopVocab.exe --import <file> [--deck <prefix>] [--report <out.json>] [--no-browser]
    //   (also supports --import-apkg or dragging a .apkg/.csv/.md file onto StudyPopVocab.exe)
    let mut import_path_arg: Option<String> = None;
    let mut import_deck_arg: Option<String> = None;
    let mut import_report_arg: Option<String> = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--import" | "--import-apkg" if i + 1 < args.len() => {
                import_path_arg = Some(args[i + 1].clone());
                i += 2;
            }
            "--deck" if i + 1 < args.len() => {
                import_deck_arg = Some(args[i + 1].clone());
                i += 2;
            }
            "--report" if i + 1 < args.len() => {
                import_report_arg = Some(args[i + 1].clone());
                i += 2;
            }
            a if import_path_arg.is_none() && {
                let low = a.to_ascii_lowercase();
                low.ends_with(".apkg") || low.ends_with(".csv") || low.ends_with(".tsv") || low.ends_with(".md")
            } => {
                import_path_arg = Some(a.to_string());
                i += 1;
            }
            _ => {
                i += 1;
            }
        }
    }
    if let Some(imp_file) = import_path_arg {
        let low = imp_file.to_ascii_lowercase();
        let res_json = match std::fs::read(&imp_file) {
            Ok(bytes) => {
                let r = if low.ends_with(".csv") || low.ends_with(".tsv") {
                    apkg::import_csv_bytes(&bytes, import_deck_arg.as_deref())
                } else if low.ends_with(".md") {
                    apkg::import_markdown_bytes(&bytes, import_deck_arg.as_deref())
                } else {
                    apkg::import_apkg_bytes(&bytes, import_deck_arg.as_deref())
                };
                match r {
                    Ok(rep) => json!({
                        "ok": true,
                        "imported_cards": rep.imported_cards,
                        "skipped_duplicates": rep.skipped_duplicates,
                        "imported_decks": rep.imported_decks,
                        "imported_media": rep.imported_media,
                        "format": rep.format
                    }),
                    Err(e) => json!({ "ok": false, "error": e }),
                }
            }
            Err(e) => json!({ "ok": false, "error": format!("Failed to read file: {}", e) }),
        };
        if let Some(rp) = import_report_arg {
            let _ = std::fs::write(rp, res_json.to_string());
        }
        if args.iter().any(|a| a == "--no-browser") {
            return;
        }
    }

    // If StudyPopVocab is already listening on DEFAULT_PORT, ask the long-lived server to focus/open the window
    // so the server process owns the persistent crisp HICON handle for the window's full lifetime.
    if let Ok(mut s) = TcpStream::connect(("127.0.0.1", DEFAULT_PORT)) {
        let _ = s.set_write_timeout(Some(Duration::from_secs(2)));
        let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
        let req = format!(
            "POST /api/focus HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            DEFAULT_PORT
        );
        if s.write_all(req.as_bytes()).is_ok() {
            let mut resp = [0u8; 64];
            let _ = s.read(&mut resp);
            return;
        }
        open_app_window(DEFAULT_PORT);
        return;
    }

    let listener = TcpListener::bind(("127.0.0.1", DEFAULT_PORT))
        .or_else(|_| TcpListener::bind(("127.0.0.1", 0)))
        .expect("Failed to bind local port");
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(DEFAULT_PORT);
    BOUND_PORT.store(port, Ordering::Relaxed);
    let _ = listener.set_nonblocking(true);

    let shutdown = Arc::new(AtomicBool::new(false));
    let last_ping = Arc::new(AtomicI64::new(now_unix()));
    let no_browser = args.iter().any(|a| a == "--no-browser");

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    if !no_browser {
        let sd_bg = shutdown.clone();
        let lp_bg = last_ping.clone();
        thread::spawn(move || {
            run_http_loop(listener, sd_bg, lp_bg);
        });
        run_unix_study_window(port, shutdown);
        return;
    }

    // Launch standalone modern desktop app window via Edge --app= (fallback Chrome / default browser)
    if !no_browser {
        open_app_window(port);
    }

    run_http_loop(listener, shutdown, last_ping);
}

fn run_http_loop(listener: TcpListener, shutdown: Arc<AtomicBool>, last_ping: Arc<AtomicI64>) {
    let start_ts = now_unix();
    let mut ever_connected = false;

    while !shutdown.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                ever_connected = true;
                last_ping.store(now_unix(), Ordering::Relaxed);
                let sd = shutdown.clone();
                let lp = last_ping.clone();
                thread::spawn(move || handle_client(stream, sd, lp));
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(25));
                let now = now_unix();
                // Rely on /api/shutdown beacon when window closes; keep a generous 1-hour fallback
                // so opening native file pickers or minimizing the app never kills the server.
                if ever_connected && now - last_ping.load(Ordering::Relaxed) > 3600 {
                    break;
                }
                if !ever_connected && now - start_ts > 120 {
                    break;
                }
            }
            Err(_) => {
                thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn run_unix_study_window(port: u16, shutdown: Arc<AtomicBool>) {
    use tao::dpi::LogicalSize;
    use tao::event::{Event, WindowEvent};
    use tao::event_loop::{ControlFlow, EventLoopBuilder};
    use tao::window::WindowBuilder;
    use wry::WebViewBuilder;

    let url = format!("http://127.0.0.1:{}/", port);
    let event_loop = EventLoopBuilder::<()>::with_user_event().build();
    let _ = UNIX_FOCUS_PROXY.set(event_loop.create_proxy());

    let window = WindowBuilder::new()
        .with_title("StudyPop Vocabulary")
        .with_inner_size(LogicalSize::new(1220.0, 780.0))
        .with_min_inner_size(LogicalSize::new(900.0, 600.0))
        .build(&event_loop)
        .expect("Failed to create StudyPopVocab window");

    #[cfg(target_os = "macos")]
    let _webview = WebViewBuilder::new()
        .with_url(&url)
        .build(&window)
        .expect("Failed to create StudyPopVocab WebView");

    #[cfg(target_os = "linux")]
    let _webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        let vbox = window.default_vbox().expect("Failed to get GTK default_vbox");
        WebViewBuilder::new()
            .with_url(&url)
            .build_gtk(vbox)
            .expect("Failed to create StudyPopVocab WebKitGTK WebView")
    };

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(()) => {
                window.set_minimized(false);
                window.set_visible(true);
                window.set_focus();
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                shutdown.store(true, Ordering::Relaxed);
                *control_flow = ControlFlow::Exit;
            }
            _ => {}
        }
    });
}

#[cfg(windows)]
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

#[cfg(windows)]
fn open_app_window(port: u16) {
    let url = format!("http://127.0.0.1:{}", port);
    let app_arg = format!("--app={}", url);
    let base_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    let profile_dir = base_dir.join("ui_profile_study");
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
                    "--window-size=1240,800",
                    "--proxy-bypass-list=127.0.0.1;localhost",
                ])
                .spawn()
                .is_ok()
            {
                spawn_study_icon_enforcer();
                return;
            }
        }
    }

    // Fallback to Windows default browser
    let _ = Command::new("cmd").args(["/C", "start", "", &url]).spawn();
}

#[cfg(not(windows))]
fn open_app_window(port: u16) {
    let url = format!("http://127.0.0.1:{}", port);
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(&url).spawn();
    #[cfg(not(target_os = "macos"))]
    let _ = std::process::Command::new("xdg-open").arg(&url).spawn();
}

fn handle_client(mut stream: TcpStream, shutdown: Arc<AtomicBool>, last_ping: Arc<AtomicI64>) {
    last_ping.store(now_unix(), Ordering::Relaxed);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
    let mut buf = Vec::with_capacity(8192);
    let mut tmp = vec![0u8; 65536];

    // Read headers + optional body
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
            Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return,
        }
    }

    let head_str = String::from_utf8_lossy(&buf[..header_end]).into_owned();
    let mut lines = head_str.lines();
    let req_line = lines.next().unwrap_or("");
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("GET").to_string();
    let full_path = parts.next().unwrap_or("/");
    let (path_s, query_s) = full_path.split_once('?').unwrap_or((full_path, ""));
    let path = path_s.to_string();
    let query = query_s.to_string();

    let mut content_len: usize = 0;
    let mut range_hdr: Option<String> = None;
    let mut expect_continue = false;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse().unwrap_or(0);
            } else if k.trim().eq_ignore_ascii_case("range") {
                range_hdr = Some(v.trim().to_string());
            } else if k.trim().eq_ignore_ascii_case("expect")
                && v.trim().eq_ignore_ascii_case("100-continue")
            {
                expect_continue = true;
            }
        }
    }

    let max_body = if path == "/api/import/apkg" {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(120)));
        160_000_000usize
    } else {
        80_000_000usize
    };

    if expect_continue && content_len <= max_body {
        let _ = stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
        let _ = stream.flush();
    }

    let target_len = (header_end + content_len).min(max_body);
    if target_len > buf.len() {
        buf.reserve(target_len - buf.len());
    }
    while buf.len() < target_len {
        match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                last_ping.store(now_unix(), Ordering::Relaxed);
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    let body_bytes = &buf[header_end..(header_end + content_len).min(buf.len())];

    last_ping.store(now_unix(), Ordering::Relaxed);

    if method == "POST"
        && matches!(
            path.as_str(),
            "/api/import/apkg" | "/api/import/csv" | "/api/import/md"
        )
    {
        if body_bytes.is_empty() {
            send_json(&mut stream, "400 Bad Request", &json!({ "ok": false, "error": "Empty file" }));
            return;
        }
        let deck_prefix = query.split('&').find_map(|pair| {
            let (k, v) = pair.split_once('=')?;
            if k == "deck" {
                let decoded = apkg::percent_decode_simple(v);
                let trimmed = decoded.trim().to_string();
                if trimmed.is_empty() { None } else { Some(trimmed) }
            } else {
                None
            }
        });
        let res = match path.as_str() {
            "/api/import/csv" => apkg::import_csv_bytes(body_bytes, deck_prefix.as_deref()),
            "/api/import/md" => apkg::import_markdown_bytes(body_bytes, deck_prefix.as_deref()),
            _ => apkg::import_apkg_bytes(body_bytes, deck_prefix.as_deref()),
        };
        match res {
            Ok(rep) => send_json(
                &mut stream,
                "200 OK",
                &json!({
                    "ok": true,
                    "imported_cards": rep.imported_cards,
                    "skipped_duplicates": rep.skipped_duplicates,
                    "imported_decks": rep.imported_decks,
                    "imported_media": rep.imported_media,
                    "format": rep.format
                }),
            ),
            Err(e) => send_json(&mut stream, "400 Bad Request", &json!({ "ok": false, "error": e })),
        }
        return;
    }

    let body_str = String::from_utf8_lossy(body_bytes);

    if method == "GET" && path.starts_with("/media/") {
        let name = &path["/media/".len()..];
        if let Some((ct, data)) = read_media_file(name) {
            send_media_with_range(&mut stream, ct, &data, range_hdr.as_deref());
        } else {
            send_response(&mut stream, "404 Not Found", "text/plain", b"not found", None);
        }
        return;
    }

    match (method.as_str(), path.as_str()) {
        ("GET", "/") | ("GET", "/index.html") => {
            send_response(&mut stream, "200 OK", "text/html; charset=utf-8", STUDY_HTML.as_bytes(), None);
        }
        ("GET", "/shared/card_renderer.js") => {
            send_response(&mut stream, "200 OK", "application/javascript; charset=utf-8", CARD_RENDERER_JS.as_bytes(), None);
        }
        ("GET", "/favicon.ico") => {
            send_response(&mut stream, "200 OK", "image/x-icon", STUDY_FAVICON, None);
        }
        ("GET", "/icon-256.png") => {
            if let Some(png) = extract_ico_png(STUDY_FAVICON, 256) {
                send_response(&mut stream, "200 OK", "image/png", png, None);
            } else {
                send_response(&mut stream, "200 OK", "image/x-icon", STUDY_FAVICON, None);
            }
        }
        ("GET", "/icon-64.png") => {
            if let Some(png) = extract_ico_png(STUDY_FAVICON, 64) {
                send_response(&mut stream, "200 OK", "image/png", png, None);
            } else {
                send_response(&mut stream, "200 OK", "image/x-icon", STUDY_FAVICON, None);
            }
        }
        ("POST", "/api/focus") => {
            if !focus_existing_study_window() {
                open_app_window(BOUND_PORT.load(Ordering::Relaxed));
            }
            send_json(&mut stream, "200 OK", &json!({ "ok": true }));
        }
        ("POST", "/api/media/upload") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let data_url = v.get("data_url").and_then(|x| x.as_str()).unwrap_or("");
            match save_media_data_url(data_url) {
                Ok(fname) => send_json(
                    &mut stream,
                    "200 OK",
                    &json!({ "ok": true, "filename": fname, "url": format!("/media/{}", fname) }),
                ),
                Err(e) => send_json(&mut stream, "400 Bad Request", &json!({ "ok": false, "error": e })),
            }
        }
        ("POST", "/api/cards/rich") => {
            match serde_json::from_str::<RichCardPayload>(&body_str) {
                Ok(payload) => match save_rich_card(payload) {
                    Ok(cards) => send_json(&mut stream, "200 OK", &json!({ "ok": true, "cards": cards, "count": cards.len() })),
                    Err(e) => send_json(&mut stream, "400 Bad Request", &json!({ "ok": false, "error": e })),
                },
                Err(e) => send_json(&mut stream, "400 Bad Request", &json!({ "ok": false, "error": format!("JSON 解析失败: {}", e) })),
            }
        }
        ("GET", "/api/ping") => {
            ensure_study_window_icon();
            send_json(&mut stream, "200 OK", &json!({ "ok": true }));
        }
        ("POST", "/api/shutdown") => {
            send_json(&mut stream, "200 OK", &json!({ "ok": true }));
            // Wait briefly in case it was just a page reload (F5) before exiting
            let sd = shutdown.clone();
            let lp = last_ping.clone();
            let closed_at = now_unix();
            thread::spawn(move || {
                thread::sleep(Duration::from_secs(3));
                if lp.load(Ordering::Relaxed) <= closed_at {
                    sd.store(true, Ordering::Relaxed);
                }
            });
        }
        ("GET", "/api/state") => {
            ensure_study_window_icon();
            let store = load_store();
            let now = now_unix();
            let today = unix_to_ymd(now);
            let cfg = load_config();
            let eff_ui_lang = effective_ui_lang(&cfg.ui_lang);
            let mut previews: HashMap<String, Vec<String>> = HashMap::new();
            for c in &store.cards {
                let pv: Vec<String> = (1..=4)
                    .map(|r| format_duration_lang(compute_next_schedule(c, r).0, eff_ui_lang))
                    .collect();
                previews.insert(c.id.clone(), pv);
            }
            let decks = list_all_decks(&store);
            let popup_decks = cfg.effective_popup_decks();
            send_json(
                &mut stream,
                "200 OK",
                &json!({
                    "cards": store.cards,
                    "decks": decks,
                    "popup_decks": popup_decks,
                    "daily_reviews": store.daily_reviews,
                    "now": now,
                    "today": today,
                    "previews": previews,
                    "ui_lang": cfg.ui_lang,
                    "effective_ui_lang": eff_ui_lang,
                    "grammar_lang": cfg.grammar_lang,
                    "tts_voices": cfg.tts_voices,
                    "tts_rate": cfg.tts_rate
                }),
            );
        }
        ("POST", "/api/tts-config") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let mut cfg = load_config();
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
            send_json(
                &mut stream,
                "200 OK",
                &json!({ "ok": true, "tts_voices": cfg.tts_voices, "tts_rate": cfg.tts_rate }),
            );
        }
        ("POST", "/api/popup-decks") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let mut clean = Vec::new();
            let mut is_none = false;
            if let Some(arr) = v.get("popup_decks").and_then(|x| x.as_array()) {
                for item in arr {
                    if let Some(s) = item.as_str() {
                        let st = s.trim();
                        if st == "__NONE__" || st == "NONE" {
                            is_none = true;
                            break;
                        }
                        if st != "ALL" && !st.is_empty() {
                            let n = normalize_deck(st);
                            if !clean.contains(&n) {
                                clean.push(n);
                            }
                        }
                    }
                }
            }
            let mut cfg = load_config();
            if is_none {
                cfg.popup_decks = vec!["__NONE__".to_string()];
                cfg.popup_deck = "__NONE__".to_string();
                save_config(&cfg);
                send_json(&mut stream, "200 OK", &json!({ "ok": true, "popup_decks": ["__NONE__"] }));
            } else {
                cfg.popup_decks = clean.clone();
                cfg.popup_deck = if clean.is_empty() {
                    "ALL".to_string()
                } else {
                    clean[0].clone()
                };
                save_config(&cfg);
                send_json(&mut stream, "200 OK", &json!({ "ok": true, "popup_decks": clean }));
            }
        }
        ("POST", "/api/ui-lang") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let ul = v.get("ui_lang").and_then(|x| x.as_str()).unwrap_or("auto");
            if matches!(ul, "auto" | "zh" | "en" | "fi" | "sv" | "de" | "fr" | "es" | "ja") {
                let mut cfg = load_config();
                cfg.ui_lang = ul.to_string();
                save_config(&cfg);
                let eff = effective_ui_lang(&cfg.ui_lang);
                send_json(&mut stream, "200 OK", &json!({ "ok": true, "ui_lang": cfg.ui_lang, "effective_ui_lang": eff }));
            } else {
                send_json(&mut stream, "400 Bad Request", &json!({ "ok": false, "error": "invalid ui_lang" }));
            }
        }
        ("POST", "/api/decks/create") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let name = v.get("name").and_then(|x| x.as_str()).unwrap_or("");
            match create_deck(name) {
                Ok(deck) => send_json(&mut stream, "200 OK", &json!({ "ok": true, "deck": deck })),
                Err(e) => send_json(&mut stream, "400 Bad Request", &json!({ "ok": false, "error": e })),
            }
        }
        ("POST", "/api/decks/rename") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let old_name = v.get("old_name").and_then(|x| x.as_str()).unwrap_or("");
            let new_name = v.get("new_name").and_then(|x| x.as_str()).unwrap_or("");
            match rename_deck(old_name, new_name) {
                Ok(deck) => send_json(&mut stream, "200 OK", &json!({ "ok": true, "deck": deck })),
                Err(e) => send_json(&mut stream, "400 Bad Request", &json!({ "ok": false, "error": e })),
            }
        }
        ("POST", "/api/decks/delete") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let name = v.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let delete_cards = v.get("delete_cards").and_then(|x| x.as_bool()).unwrap_or(false);
            match delete_deck(name, delete_cards) {
                Ok(()) => send_json(&mut stream, "200 OK", &json!({ "ok": true })),
                Err(e) => send_json(&mut stream, "400 Bad Request", &json!({ "ok": false, "error": e })),
            }
        }
        ("POST", "/api/cards") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let kind = v.get("kind").and_then(|x| x.as_str()).unwrap_or("word");
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let trans = v.get("translation").and_then(|x| x.as_str()).unwrap_or("");
            let ph = v.get("phonetic").and_then(|x| x.as_str()).unwrap_or("");
            let pos = v.get("pos_def").and_then(|x| x.as_str()).unwrap_or("");
            let note = v.get("note").and_then(|x| x.as_str()).unwrap_or("");
            let src = v.get("source").and_then(|x| x.as_str()).unwrap_or("");
            let deck = v.get("deck").and_then(|x| x.as_str()).unwrap_or(DEFAULT_DECK);
            match upsert_card_in_deck(kind, text, trans, ph, pos, note, src, deck) {
                Ok((card, is_new)) => send_json(&mut stream, "200 OK", &json!({ "ok": true, "card": card, "is_new": is_new })),
                Err(e) => send_json(&mut stream, "400 Bad Request", &json!({ "ok": false, "error": e })),
            }
        }
        ("POST", "/api/cards/update") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let mut store = load_store();
            let mut new_deck_opt: Option<String> = None;
            if let Some(c) = store.cards.iter_mut().find(|x| x.id == id) {
                if let Some(k) = v.get("kind").and_then(|x| x.as_str()) { c.kind = k.to_string(); }
                if let Some(d) = v.get("deck").and_then(|x| x.as_str()) {
                    let norm = normalize_deck(d);
                    c.deck = norm.clone();
                    new_deck_opt = Some(norm);
                }
                if let Some(t) = v.get("text").and_then(|x| x.as_str()) { c.text = t.trim().to_string(); }
                if let Some(tr) = v.get("translation").and_then(|x| x.as_str()) { c.translation = tr.trim().to_string(); }
                if let Some(ph) = v.get("phonetic").and_then(|x| x.as_str()) { c.phonetic = ph.trim().to_string(); }
                if let Some(n) = v.get("note").and_then(|x| x.as_str()) { c.note = n.trim().to_string(); }
                if let Some(s) = v.get("source").and_then(|x| x.as_str()) { c.source = s.trim().to_string(); }
                if let Some(nd) = new_deck_opt {
                    if !store.decks.iter().any(|x| normalize_deck(x) == nd) {
                        store.decks.push(nd);
                    }
                }
                let _ = save_store(&store);
                send_json(&mut stream, "200 OK", &json!({ "ok": true }));
            } else {
                send_json(&mut stream, "404 Not Found", &json!({ "ok": false, "error": "not found" }));
            }
        }
        ("POST", "/api/cards/delete") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let mut store = load_store();
            store.cards.retain(|c| c.id != id);
            let _ = save_store(&store);
            send_json(&mut stream, "200 OK", &json!({ "ok": true }));
        }
        ("POST", "/api/cards/reset") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let mut store = load_store();
            if let Some(c) = store.cards.iter_mut().find(|x| x.id == id) {
                c.due_at = now_unix();
                c.interval_days = 0.0;
                c.ease_factor = 2.5;
                c.reps = 0;
                c.state = "new".to_string();
                let _ = save_store(&store);
            }
            send_json(&mut stream, "200 OK", &json!({ "ok": true }));
        }
        ("POST", "/api/review") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let rating = v.get("rating").and_then(|x| x.as_u64()).unwrap_or(3) as u8;
            match apply_review(id, rating) {
                Ok(card) => send_json(&mut stream, "200 OK", &json!({ "ok": true, "card": card })),
                Err(e) => send_json(&mut stream, "400 Bad Request", &json!({ "ok": false, "error": e })),
            }
        }
        ("GET", "/api/export/obsidian") => {
            let store = load_store();
            let md = export_obsidian_markdown(&store);
            send_response(
                &mut stream,
                "200 OK",
                "text/markdown; charset=utf-8",
                md.as_bytes(),
                Some("attachment; filename=\"studypop-vocab-obsidian.md\""),
            );
        }
        ("GET", "/api/export/csv") | ("GET", "/api/export/anki") => {
            let store = load_store();
            let csv = export_anki_csv(&store);
            send_response(
                &mut stream,
                "200 OK",
                "text/csv; charset=utf-8",
                csv.as_bytes(),
                Some("attachment; filename=\"studypop-vocab.csv\""),
            );
        }
        _ => {
            send_json(&mut stream, "404 Not Found", &json!({ "ok": false, "error": "not found" }));
        }
    }
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn send_json(stream: &mut TcpStream, status: &str, v: &Value) {
    let body = v.to_string();
    send_response(stream, status, "application/json; charset=utf-8", body.as_bytes(), None);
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

fn send_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
    disposition: Option<&str>,
) {
    let mut header = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n",
        status,
        content_type,
        body.len()
    );
    if let Some(disp) = disposition {
        header.push_str(&format!("Content-Disposition: {}\r\n", disp));
    }
    header.push_str("\r\n");
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
}

fn run_selftest() {
    // End-to-end test of VocabStore, SRS scheduler, Obsidian MD & Anki CSV export
    let (c1, _) = upsert_card(
        "word",
        "ephemeral",
        "短暂的；转瞬即逝的",
        "/ɪˈfem.ər.əl/",
        "[adjective] lasting for a very short time",
        "常用于形容流行趋势或美景",
        "Obsidian",
    )
    .expect("upsert word");
    let (c2, _) = upsert_card_in_deck(
        "sentence",
        "I appreciate your prompt response.",
        "非常感谢您及时的回复。",
        "",
        "",
        "商务邮件高频表达",
        "Chrome",
        "英语::Unit 1",
    )
    .expect("upsert sentence");
    assert!(deck_matches(&c2.deck, "英语"));
    assert!(deck_matches(&c2.deck, "英语::Unit 1"));
    assert!(!deck_matches(&c2.deck, "芬兰语"));

    let r1 = apply_review(&c1.id, 3).expect("review good");
    assert_eq!(r1.reps, 1);
    assert!((r1.interval_days - 1.0).abs() < 0.01);

    let store = load_store();
    let md = export_obsidian_markdown(&store);
    let csv = export_anki_csv(&store);
    assert!(md.contains("ephemeral") && md.contains("I appreciate your prompt response."));
    assert!(csv.contains("ephemeral") && csv.contains("英语::Unit 1"));

    // Clean up test cards and test deck so user starts with a clean vocab.json
    let mut clean = load_store();
    clean.cards.retain(|c| c.id != c1.id && c.id != c2.id);
    clean.decks.retain(|d| d != "英语::Unit 1" && d != "英语");
    clean.daily_reviews.clear();
    let _ = save_store(&clean);

    let out = vocab::vocab_path().with_file_name("study_selftest.txt");
    let _ = std::fs::write(
        out,
        format!(
            "STUDY_SELFTEST_OK\nword_next_interval_days={}\nmd_len={}\ncsv_len={}\n",
            r1.interval_days,
            md.len(),
            csv.len()
        ),
    );
}
