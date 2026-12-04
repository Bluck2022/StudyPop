//! Native Ubuntu / Linux Desktop App for StudyPop (amd64 & arm64):
//! - Ubuntu Top-Bar Tray Icon (`tray-icon` via Ayatana AppIndicator)
//! - Native GTK3 + WebKitGTK (`tao` + `wry`) Settings Control Center (`web/control_center.html`)
//! - Native always-on-top Bottom-Right / Centered Scheduled Flashcard Popup (`web/popup.html`)
//! - 3 Floating HUD Cards: Proofreading (`mac_proofread.html`), Word Lookup (`mac_lookup.html`), Live Translate (`mac_translate.html`)
//! - Wayland + X11 native selection/clipboard (`wl-paste`/`wl-copy`, `xclip`/`xsel`/`xdotool`/`wtype`)
//! - CLI / IPC triggers (`--lookup`, `--translate`, `--proofread`, `--settings`, `--install-shortcuts`)
//!   with one-click Ubuntu GNOME global shortcut registration via `gsettings`
//! - 20+ language offline spellcheck (`harper-core` English + `hunspell`) + Cloudflare RMC updates

use crate::config::{effective_ui_lang, load_config, save_config, save_user_words, PopupDim};
use crate::grammar::{GrammarChange, GrammarEngine};
use crate::linux_spell;
use crate::translator::{Translator, LANGUAGES};
use crate::vocab::{
    apply_review, compute_next_schedule, create_deck, deck_matches, deck_matches_any,
    format_duration_lang, guess_card_kind, list_all_decks, load_store, normalize_deck, now_unix,
    read_media_file, record_practice_review, save_media_data_url, upsert_card_in_deck, VocabCard,
    DEFAULT_DECK,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};
use tao::dpi::{LogicalPosition, LogicalSize};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget};
use tao::platform::unix::WindowExtUnix;
use tao::window::{Window, WindowBuilder, WindowId};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIconBuilder};
use wry::{WebView, WebViewBuilder, WebViewBuilderExtUnix};

const CONTROL_HTML: &str = include_str!("../web/control_center.html");
const POPUP_HTML: &str = include_str!("../web/popup.html");
const CARD_RENDERER_JS: &str = include_str!("../web/card_renderer.js");
const HUD_PROOFREAD_HTML: &str = include_str!("../web/mac_proofread.html");
const HUD_LOOKUP_HTML: &str = include_str!("../web/mac_lookup.html");
const HUD_TRANSLATE_HTML: &str = include_str!("../web/mac_translate.html");
const APP_ICON_PNG: &[u8] = include_bytes!("../docs/assets/harper_win_icon.png");

const DEFAULT_CONTROL_PORT: u16 = 18766;
static BOUND_PORT: AtomicU16 = AtomicU16::new(DEFAULT_CONTROL_PORT);
static SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);
static LAST_POPUP_UNIX: AtomicU64 = AtomicU64::new(0);

#[derive(Debug)]
enum LinuxUiEvent {
    Menu(MenuEvent),
    OpenSettings,
    OpenPopup { w: i32, h: i32, center: bool },
    ResizePopup { w: i32, h: i32, center: bool },
    ClosePopup,
    ShowProofreadHud,
    ShowLookupHud,
    ToggleTranslateHud,
    CloseHud(String),
    AcceptProofreadFix,
    Quit,
}

static UI_PROXY: OnceLock<EventLoopProxy<LinuxUiEvent>> = OnceLock::new();

fn send_ui(ev: LinuxUiEvent) {
    if let Some(p) = UI_PROXY.get() {
        let _ = p.send_event(ev);
    }
}

#[derive(Default)]
struct PopupSessionState {
    cards: Vec<VocabCard>,
    practice_cycle: bool,
    preview_mode: bool,
    expanded: bool,
}

#[derive(Clone, Default)]
struct ProofreadHudState {
    engine: String,
    original: String,
    fixed: String,
    changes: Vec<GrammarChange>,
    elapsed_ms: f64,
}

#[derive(Clone, Default)]
struct LookupHudState {
    loading: bool,
    text: String,
    kind: String,
    phonetic: String,
    translation: String,
    pos_def: String,
    source: String,
    elapsed_ms: f64,
    error: String,
}

fn popup_session() -> &'static Mutex<PopupSessionState> {
    static S: OnceLock<Mutex<PopupSessionState>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(PopupSessionState::default()))
}

fn proofread_hud_state() -> &'static Mutex<ProofreadHudState> {
    static S: OnceLock<Mutex<ProofreadHudState>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(ProofreadHudState::default()))
}

fn lookup_hud_state() -> &'static Mutex<LookupHudState> {
    static S: OnceLock<Mutex<LookupHudState>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(LookupHudState::default()))
}

fn translator_inst() -> &'static Translator {
    static T: OnceLock<Translator> = OnceLock::new();
    T.get_or_init(Translator::new)
}

fn grammar_engine() -> &'static Mutex<GrammarEngine> {
    static G: OnceLock<Mutex<GrammarEngine>> = OnceLock::new();
    G.get_or_init(|| {
        let cfg = load_config();
        let eng = GrammarEngine::new(&cfg.dialect, crate::config::load_user_words());
        Mutex::new(eng)
    })
}

fn is_wayland() -> bool {
    std::env::var("WAYLAND_DISPLAY")
        .map(|s| !s.is_empty())
        .unwrap_or(false)
        || std::env::var("XDG_SESSION_TYPE")
            .map(|s| s.eq_ignore_ascii_case("wayland"))
            .unwrap_or(false)
}

fn cmd_stdout(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program)
        .args(args)
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

/// Read highlighted text from Wayland/X11 primary selection, falling back to clipboard.
fn read_selected_text() -> String {
    if is_wayland() {
        if let Some(s) = cmd_stdout("wl-paste", &["--primary", "--no-newline"]) {
            return s;
        }
        if let Some(s) = cmd_stdout("wl-paste", &["--no-newline"]) {
            return s;
        }
    }
    if let Some(s) = cmd_stdout("xclip", &["-o", "-selection", "primary"]) {
        return s;
    }
    if let Some(s) = cmd_stdout("xsel", &["-o", "-p"]) {
        return s;
    }
    if let Some(s) = cmd_stdout("xclip", &["-o", "-selection", "clipboard"]) {
        return s;
    }
    if let Some(s) = cmd_stdout("xsel", &["-o", "-b"]) {
        return s;
    }
    if let Some(s) = cmd_stdout("wl-paste", &["--primary", "--no-newline"]) {
        return s;
    }
    String::new()
}

fn set_clipboard_text(text: &str) {
    let try_pipe = |prog: &str, args: &[&str]| -> bool {
        if let Ok(mut child) = Command::new(prog)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
            return child.wait().map(|s| s.success()).unwrap_or(false);
        }
        false
    };
    if is_wayland() && try_pipe("wl-copy", &[]) {
        return;
    }
    if try_pipe("xclip", &["-selection", "clipboard"]) {
        return;
    }
    if try_pipe("xsel", &["-i", "-b"]) {
        return;
    }
    let _ = try_pipe("wl-copy", &[]);
}

fn paste_text_into_active_app(text: &str) {
    set_clipboard_text(text);
    thread::sleep(Duration::from_millis(60));
    if is_wayland() {
        // If `wtype` is installed on Wayland, synthesize Ctrl+V; otherwise text is already on clipboard.
        let _ = Command::new("wtype")
            .args(["-M", "ctrl", "v", "-m", "ctrl"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    } else {
        let _ = Command::new("xdotool")
            .args(["key", "--clearmodifiers", "ctrl+v"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

fn show_desktop_notification(title: &str, body: &str) {
    let _ = Command::new("notify-send")
        .args(["-a", "StudyPop", title, body])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

/// Configure Ubuntu GNOME custom global shortcuts via `gsettings` (works on BOTH Wayland & X11!).
fn install_gnome_shortcuts() -> Result<(), String> {
    let exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "StudyPop".to_string());

    let schema = "org.gnome.settings-daemon.plugins.media-keys";
    let base = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings";
    let entries = [
        ("studypop-lookup", "StudyPop Lookup", format!("{} --lookup", exe), "<Primary>q"),
        ("studypop-translate", "StudyPop Live Translate", format!("{} --translate", exe), "<Primary><Alt>t"),
        ("studypop-proofread", "StudyPop Proofread", format!("{} --proofread", exe), "<Primary><Alt>g"),
        ("studypop-settings", "StudyPop Settings", format!("{} --settings", exe), "<Primary><Alt>h"),
    ];

    let existing_raw = cmd_stdout("gsettings", &["get", schema, "custom-keybindings"])
        .unwrap_or_else(|| "[]".to_string());

    let mut paths: Vec<String> = existing_raw
        .trim()
        .trim_start_matches("@as")
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .map(|s| s.trim().trim_matches('\'').trim_matches('"').to_string())
        .filter(|s| !s.is_empty())
        .collect();

    for (slug, name, cmd, binding) in &entries {
        let p = format!("{}/{}/", base, slug);
        if !paths.contains(&p) {
            paths.push(p.clone());
        }
        let rel = format!("{}.custom-keybinding:{}", schema, p);
        let _ = Command::new("gsettings").args(["set", &rel, "name", name]).status();
        let _ = Command::new("gsettings").args(["set", &rel, "command", cmd]).status();
        let _ = Command::new("gsettings").args(["set", &rel, "binding", binding]).status();
    }

    let list_val = format!(
        "[{}]",
        paths
            .iter()
            .map(|p| format!("'{}'", p))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let st = Command::new("gsettings")
        .args(["set", schema, "custom-keybindings", &list_val])
        .status()
        .map_err(|e| format!("gsettings failed: {}", e))?;
    if !st.success() {
        return Err("gsettings returned non-zero exit code".to_string());
    }
    show_desktop_notification(
        "StudyPop Shortcuts Ready",
        "Ctrl+Q Lookup · Ctrl+Alt+T Live Translate · Ctrl+Alt+G Proofread · Ctrl+Alt+H Settings",
    );
    Ok(())
}

fn build_tray_icon() -> Option<Icon> {
    let img = image::load_from_memory(APP_ICON_PNG).ok()?;
    let resized = img
        .resize_exact(32, 32, image::imageops::FilterType::Lanczos3)
        .into_rgba8();
    let (w, h) = resized.dimensions();
    Icon::from_rgba(resized.into_raw(), w, h).ok()
}

fn launch_study_vocab_app() {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let vocab_bin = dir.join("StudyPopVocab");
            if vocab_bin.exists() && Command::new(&vocab_bin).spawn().is_ok() {
                return;
            }
        }
    }
    let _ = Command::new("StudyPopVocab").spawn();
}

fn resolve_lookup_target(text: &str, pref: &str) -> String {
    let p = pref.trim();
    if !p.is_empty() && p != "auto" {
        return p.to_string();
    }
    let has_cjk = text
        .chars()
        .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c));
    if has_cjk {
        "en".to_string()
    } else {
        "zh-Hans".to_string()
    }
}

fn trigger_selection_lookup() {
    thread::spawn(|| {
        let selected = read_selected_text().trim().to_string();
        if selected.is_empty() {
            show_desktop_notification(
                "StudyPop Lookup",
                "Highlight a word or sentence first, then press Ctrl+Q.",
            );
            return;
        }
        let kind = guess_card_kind(&selected).to_string();
        let started = Instant::now();

        if let Ok(mut st) = lookup_hud_state().lock() {
            *st = LookupHudState {
                loading: true,
                text: selected.clone(),
                kind: kind.clone(),
                phonetic: String::new(),
                translation: String::new(),
                pos_def: String::new(),
                source: "Ubuntu".to_string(),
                elapsed_ms: 0.0,
                error: String::new(),
            };
        }
        send_ui(LinuxUiEvent::ShowLookupHud);

        let cfg = load_config();
        let tr = translator_inst();
        let (phonetic, pos_def) = if kind == "word" {
            tr.lookup_english_dict(&selected)
        } else {
            (String::new(), String::new())
        };
        let target_lang = resolve_lookup_target(&selected, &cfg.lookup_target_lang);
        let res = tr.lookup_translate(&selected, &target_lang, &cfg);
        let elapsed = started.elapsed().as_secs_f64() * 1000.0;

        if let Ok(mut st) = lookup_hud_state().lock() {
            if st.text == selected {
                st.loading = false;
                st.phonetic = phonetic;
                st.pos_def = pos_def;
                st.elapsed_ms = elapsed;
                if res.ok {
                    st.translation = res.translated;
                    st.error.clear();
                } else {
                    st.error = res.error;
                }
            }
        }
    });
}

fn trigger_manual_proofread() {
    thread::spawn(|| {
        let selected = read_selected_text();
        let trimmed = selected.trim();
        if trimmed.is_empty() {
            show_desktop_notification(
                "StudyPop Proofread",
                "Select text first, then press Ctrl+Alt+G.",
            );
            return;
        }
        let cfg = load_config();
        let tr = translator_inst();
        let multi = if let Ok(mut eng) = grammar_engine().lock() {
            tr.check_grammar_multi(trimmed, &cfg.grammar_lang, &cfg, &mut eng)
        } else {
            return;
        };
        if !multi.fix.changed {
            show_desktop_notification("StudyPop Proofread", "No grammar or spelling issues found.");
            return;
        }
        if let Ok(mut st) = proofread_hud_state().lock() {
            *st = ProofreadHudState {
                engine: multi.engine,
                original: multi.fix.original,
                fixed: multi.fix.fixed,
                changes: multi.fix.changes,
                elapsed_ms: multi.fix.elapsed_ms,
            };
        }
        send_ui(LinuxUiEvent::ShowProofreadHud);
    });
}

// ---------------------------------------------------------------------------
// Scheduled Flashcard Popups
// ---------------------------------------------------------------------------
fn trigger_flashcard_popup(preview_mode: bool) -> bool {
    let cfg = load_config();
    let selected_decks = cfg.effective_popup_decks();
    if selected_decks.len() == 1 && selected_decks[0] == "__NONE__" && !preview_mode {
        return false;
    }

    let store = load_store();
    let now = now_unix();
    let batch = cfg.popup_batch_size.max(1);

    let mut matching: Vec<VocabCard> =
        if selected_decks.len() == 1 && selected_decks[0] == "__NONE__" {
            store.cards.clone()
        } else {
            store
                .cards
                .iter()
                .filter(|c| deck_matches_any(&c.deck, &selected_decks))
                .cloned()
                .collect()
        };

    if matching.is_empty() {
        return false;
    }

    let mut due: Vec<VocabCard> = matching
        .iter()
        .filter(|c| c.due_at <= now)
        .cloned()
        .collect();
    due.sort_by_key(|c| c.due_at);

    let (chosen, practice_cycle) = if !due.is_empty() {
        (due.into_iter().take(batch).collect::<Vec<_>>(), false)
    } else if cfg.popup_mode == "due_only" && !preview_mode {
        return false;
    } else {
        matching.sort_by_key(|c| c.due_at);
        (matching.into_iter().take(batch).collect::<Vec<_>>(), true)
    };

    if chosen.is_empty() {
        return false;
    }

    let (w, h) = cfg.resolve_popup_size(&chosen[0]);
    let center = cfg.popup_position == "center";

    if let Ok(mut s) = popup_session().lock() {
        s.cards = chosen;
        s.practice_cycle = practice_cycle;
        s.preview_mode = preview_mode;
        s.expanded = false;
    }

    LAST_POPUP_UNIX.store(now as u64, Ordering::Relaxed);
    send_ui(LinuxUiEvent::OpenPopup { w, h, center });
    true
}

fn start_popup_scheduler() {
    LAST_POPUP_UNIX.store(now_unix() as u64, Ordering::Relaxed);
    thread::spawn(|| loop {
        thread::sleep(Duration::from_secs(5));
        if SHUTTING_DOWN.load(Ordering::Relaxed) {
            break;
        }
        let cfg = load_config();
        if !cfg.popup_enabled {
            continue;
        }
        let interval_secs = (cfg.popup_interval_minutes.max(1.0) * 60.0) as u64;
        let now = now_unix() as u64;
        let last = LAST_POPUP_UNIX.load(Ordering::Relaxed);
        if now.saturating_sub(last) >= interval_secs {
            let _ = trigger_flashcard_popup(false);
        }
    });
}

// ---------------------------------------------------------------------------
// Embedded Control Center + Popup + Floating HUD HTTP Server
// ---------------------------------------------------------------------------
fn start_control_server() -> u16 {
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

fn build_state_json() -> Value {
    if SHUTTING_DOWN.load(Ordering::SeqCst) {
        return json!({ "ok": false, "shutdown": true });
    }
    let cfg = load_config();
    let store = load_store();
    let now = now_unix();
    let total = store.cards.len();
    let due = store.cards.iter().filter(|c| c.due_at <= now).count();
    let decks = list_all_decks(&store);
    let mut deck_counts = serde_json::Map::new();
    for d in &decks {
        let dt = store.cards.iter().filter(|c| deck_matches(&c.deck, d)).count();
        let dd = store
            .cards
            .iter()
            .filter(|c| c.due_at <= now && deck_matches(&c.deck, d))
            .count();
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

    let installed_tags = linux_spell::list_supported_languages();
    let mut ready_map = serde_json::Map::new();
    ready_map.insert("en".to_string(), Value::Bool(true));
    for &code in linux_spell::COMMON_LANG_CODES {
        if code == "en" {
            continue;
        }
        ready_map.insert(
            code.to_string(),
            Value::Bool(linux_spell::resolve_installed_tag(code).is_some()),
        );
    }

    let eff_ui_lang = effective_ui_lang(&cfg.ui_lang);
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
        "memory_mb": 0.0,
        "installed_spell_langs": installed_tags,
        "lang_pack_ready": Value::Object(ready_map),
        "lang_install_status": {},
        "remote_status": crate::remote_mgr::get_status_json(),
    })
}

fn build_popup_session_json() -> Value {
    let cfg = load_config();
    let eff_lang = effective_ui_lang(&cfg.ui_lang);
    let Ok(s) = popup_session().lock() else {
        return json!({ "ok": false, "cards": [] });
    };
    let mut previews = serde_json::Map::new();
    for c in &s.cards {
        let mut arr = Vec::with_capacity(4);
        for rating in 1u8..=4u8 {
            let (secs, _, _, _, _, _) = compute_next_schedule(c, rating);
            arr.push(Value::String(format_duration_lang(secs, eff_lang)));
        }
        previews.insert(c.id.clone(), Value::Array(arr));
    }
    json!({
        "ok": true,
        "effective_ui_lang": eff_lang,
        "cards": s.cards,
        "previews": Value::Object(previews),
        "practice_cycle": s.practice_cycle,
        "preview_mode": s.preview_mode,
        "expanded": s.expanded,
        "tts_voices": cfg.tts_voices,
        "tts_rate": cfg.tts_rate,
        "popup_auto_speak": cfg.popup_auto_speak,
    })
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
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

fn send_json(stream: &mut TcpStream, v: &Value) {
    let body = v.to_string();
    send_response(stream, "200 OK", "application/json; charset=utf-8", body.as_bytes());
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
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse().unwrap_or(0);
            }
        }
    }

    let target_len = (header_end + content_len).min(16_000_000);
    while buf.len() < target_len {
        match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => buf.extend_from_slice(&tmp[..n]),
            Err(_) => break,
        }
    }
    let body_bytes = &buf[header_end..(header_end + content_len).min(buf.len())];
    let body_str = String::from_utf8_lossy(body_bytes);

    if method == "GET" && path.starts_with("/media/") {
        let name = &path["/media/".len()..];
        if let Some((ct, data)) = read_media_file(name) {
            send_response(&mut stream, "200 OK", ct, &data);
        } else {
            send_response(&mut stream, "404 Not Found", "text/plain", b"not found");
        }
        return;
    }

    match (method.as_str(), path.as_str()) {
        ("GET", "/") | ("GET", "/index.html") => {
            send_response(&mut stream, "200 OK", "text/html; charset=utf-8", CONTROL_HTML.as_bytes());
        }
        ("GET", "/popup") | ("GET", "/popup.html") => {
            send_response(&mut stream, "200 OK", "text/html; charset=utf-8", POPUP_HTML.as_bytes());
        }
        ("GET", "/hud/proofread") => {
            send_response(&mut stream, "200 OK", "text/html; charset=utf-8", HUD_PROOFREAD_HTML.as_bytes());
        }
        ("GET", "/hud/lookup") => {
            send_response(&mut stream, "200 OK", "text/html; charset=utf-8", HUD_LOOKUP_HTML.as_bytes());
        }
        ("GET", "/hud/translate") => {
            send_response(&mut stream, "200 OK", "text/html; charset=utf-8", HUD_TRANSLATE_HTML.as_bytes());
        }
        ("GET", "/shared/card_renderer.js") => {
            send_response(
                &mut stream,
                "200 OK",
                "application/javascript; charset=utf-8",
                CARD_RENDERER_JS.as_bytes(),
            );
        }
        ("GET", "/icon-256.png") | ("GET", "/icon-64.png") | ("GET", "/favicon.ico") => {
            send_response(&mut stream, "200 OK", "image/png", APP_ICON_PNG);
        }
        ("GET", "/api/state") => {
            send_json(&mut stream, &build_state_json());
        }
        ("POST", "/api/focus") => {
            send_ui(LinuxUiEvent::OpenSettings);
            send_json(&mut stream, &json!({ "ok": true }));
        }
        ("POST", "/api/ipc/lookup") => {
            trigger_selection_lookup();
            send_json(&mut stream, &json!({ "ok": true }));
        }
        ("POST", "/api/ipc/proofread") => {
            trigger_manual_proofread();
            send_json(&mut stream, &json!({ "ok": true }));
        }
        ("POST", "/api/ipc/translate") | ("POST", "/api/open-translate") => {
            send_ui(LinuxUiEvent::ToggleTranslateHud);
            send_json(&mut stream, &json!({ "ok": true }));
        }
        ("POST", "/api/hotkey") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let hk = v.get("hotkey").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
            if hk.is_empty() {
                send_json(&mut stream, &json!({ "ok": false, "error": "Hotkey cannot be empty" }));
                return;
            }
            let mut cfg = load_config();
            cfg.lookup_hotkey = hk;
            save_config(&cfg);
            send_json(&mut stream, &build_state_json());
        }
        ("POST", "/api/config") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let mut cfg = load_config();
            let mut clear_tr = false;
            if let Some(lang) = v.get("ui_lang").and_then(|x| x.as_str()) {
                cfg.ui_lang = lang.to_string();
            }
            if let Some(d) = v.get("dialect").and_then(|x| x.as_str()) {
                cfg.dialect = d.to_string();
                if let Ok(mut eng) = grammar_engine().lock() {
                    eng.set_dialect(d);
                }
            }
            if let Some(gl) = v.get("grammar_lang").and_then(|x| x.as_str()) {
                cfg.grammar_lang = gl.to_string();
            }
            if let Some(m) = v.get("auto_mode").and_then(|x| x.as_str()) {
                cfg.auto_mode = m.to_string();
            }
            if let Some(ms) = v.get("auto_check_delay_ms").and_then(|x| x.as_u64()) {
                cfg.auto_check_delay_ms = (ms as u32).clamp(300, 10000);
            }
            if let Some(tl) = v.get("lookup_target_lang").and_then(|x| x.as_str()) {
                cfg.lookup_target_lang = tl.trim().to_string();
            }
            if let Some(tt) = v.get("translate_target").and_then(|x| x.as_str()) {
                cfg.translate_target = tt.trim().to_string();
            }
            if let Some(ko) = v.get("translate_keep_open").and_then(|x| x.as_bool()) {
                cfg.translate_keep_open = ko;
            }
            if let Some(b) = v.get("analytics_consent").and_then(|x| x.as_bool()) {
                cfg.analytics_consent = b;
            }
            if let Some(en) = v.get("popup_enabled").and_then(|x| x.as_bool()) {
                cfg.popup_enabled = en;
            }
            if let Some(mins) = v.get("popup_interval_minutes").and_then(|x| x.as_f64()) {
                if mins.is_finite() && mins >= 1.0 {
                    cfg.popup_interval_minutes = mins;
                }
            }
            if let Some(cnt) = v.get("popup_batch_size").and_then(|x| x.as_u64()) {
                if cnt >= 1 {
                    cfg.popup_batch_size = cnt as usize;
                }
            }
            if let Some(pm) = v.get("popup_mode").and_then(|x| x.as_str()) {
                cfg.popup_mode = if pm == "due_only" { "due_only" } else { "smart" }.to_string();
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
                let parse_dim = |obj: &serde_json::Map<String, Value>, key: &str| -> Option<PopupDim> {
                    let d = obj.get(key)?.as_object()?;
                    let w = d.get("w")?.as_u64()? as u32;
                    let h = d.get("h")?.as_u64()? as u32;
                    Some(PopupDim {
                        w: w.clamp(360, 1200),
                        h: h.clamp(340, 960),
                    })
                };
                if let Some(d) = parse_dim(ps, "text") { cfg.popup_sizes.text = d; }
                if let Some(d) = parse_dim(ps, "visual") { cfg.popup_sizes.visual = d; }
                if let Some(d) = parse_dim(ps, "interactive") { cfg.popup_sizes.interactive = d; }
                if let Some(d) = parse_dim(ps, "code") { cfg.popup_sizes.code = d; }
                if let Some(ov) = ps.get("deck_overrides").and_then(|x| x.as_object()) {
                    let mut clean_ov = BTreeMap::new();
                    for (dk, dv) in ov {
                        let norm = normalize_deck(dk);
                        if let Some(do_obj) = dv.as_object() {
                            if let (Some(w), Some(h)) = (
                                do_obj.get("w").and_then(|x| x.as_u64()),
                                do_obj.get("h").and_then(|x| x.as_u64()),
                            ) {
                                clean_ov.insert(
                                    norm,
                                    PopupDim {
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
                        .map(|s| matches!(s.trim(), "__NONE__" | "NONE"))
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
                    cfg.popup_deck = clean.first().cloned().unwrap_or_else(|| "ALL".to_string());
                }
            }
            if let Some(sd) = v.get("default_save_deck").and_then(|x| x.as_str()) {
                cfg.default_save_deck = normalize_deck(sd);
            }
            if let Some(p) = v.get("translate_provider").and_then(|x| x.as_str()) {
                cfg.translate_provider = if p == "openai" { "openai" } else { "auto" }.to_string();
                clear_tr = true;
            }
            if let Some(u) = v.get("llm_base_url").and_then(|x| x.as_str()) {
                cfg.llm_base_url = u.trim().to_string();
                clear_tr = true;
            }
            if let Some(k) = v.get("llm_api_key").and_then(|x| x.as_str()) {
                cfg.llm_api_key = k.trim().to_string();
                clear_tr = true;
            }
            if let Some(m) = v.get("llm_model").and_then(|x| x.as_str()) {
                if !m.trim().is_empty() {
                    cfg.llm_model = m.trim().to_string();
                    clear_tr = true;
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
            if clear_tr {
                translator_inst().clear_cache();
            }

            if let Some(en) = v.get("auto_start").and_then(|x| x.as_bool()) {
                if let Err(e) = crate::config::set_auto_start(en) {
                    send_json(&mut stream, &json!({ "ok": false, "error": e }));
                    return;
                }
            }
            send_json(&mut stream, &build_state_json());
        }
        // --- Floating HUD APIs ---
        ("GET", "/api/hud/proofread") => {
            let cfg = load_config();
            let st = proofread_hud_state().lock().map(|s| s.clone()).unwrap_or_default();
            let changes: Vec<Value> = st
                .changes
                .iter()
                .map(|c| {
                    json!({
                        "from": c.from,
                        "to": c.to,
                        "kind": c.kind,
                        "message": c.message,
                    })
                })
                .collect();
            send_json(
                &mut stream,
                &json!({
                    "ok": true,
                    "effective_ui_lang": effective_ui_lang(&cfg.ui_lang),
                    "engine": st.engine,
                    "original": st.original,
                    "fixed": st.fixed,
                    "changes": changes,
                    "elapsed_ms": st.elapsed_ms,
                    "tts_rate": cfg.tts_rate,
                }),
            );
        }
        ("POST", "/api/hud/proofread/accept") => {
            send_ui(LinuxUiEvent::AcceptProofreadFix);
            send_json(&mut stream, &json!({ "ok": true }));
        }
        ("GET", "/api/hud/lookup") => {
            let cfg = load_config();
            let store = load_store();
            let decks = list_all_decks(&store);
            let st = lookup_hud_state().lock().map(|s| s.clone()).unwrap_or_default();
            send_json(
                &mut stream,
                &json!({
                    "ok": true,
                    "effective_ui_lang": effective_ui_lang(&cfg.ui_lang),
                    "loading": st.loading,
                    "text": st.text,
                    "kind": st.kind,
                    "phonetic": st.phonetic,
                    "translation": st.translation,
                    "pos_def": st.pos_def,
                    "source": st.source,
                    "elapsed_ms": st.elapsed_ms,
                    "error": st.error,
                    "decks": decks,
                    "default_deck": cfg.default_save_deck,
                    "tts_rate": cfg.tts_rate,
                }),
            );
        }
        ("GET", "/api/hud/translate/init") => {
            let cfg = load_config();
            let langs: Vec<Value> = LANGUAGES.iter().map(|(c, l)| json!([c, l])).collect();
            send_json(
                &mut stream,
                &json!({
                    "ok": true,
                    "effective_ui_lang": effective_ui_lang(&cfg.ui_lang),
                    "target_lang": cfg.translate_target,
                    "keep_open": cfg.translate_keep_open,
                    "languages": langs,
                }),
            );
        }
        ("POST", "/api/hud/translate") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let cfg = load_config();
            let target = v
                .get("target_lang")
                .and_then(|x| x.as_str())
                .unwrap_or(&cfg.translate_target);
            let res = translator_inst().translate(text, target, &cfg);
            send_json(
                &mut stream,
                &json!({
                    "ok": res.ok,
                    "translated": res.translated,
                    "provider": res.provider,
                    "error": res.error,
                    "elapsed_ms": res.elapsed_ms,
                }),
            );
        }
        ("POST", "/api/hud/translate/commit") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let keep = v.get("keep_open").and_then(|x| x.as_bool()).unwrap_or(false);
            if !keep {
                send_ui(LinuxUiEvent::CloseHud("translate".to_string()));
            }
            thread::spawn(move || {
                paste_text_into_active_app(&text);
            });
            send_json(&mut stream, &json!({ "ok": true }));
        }
        ("POST", "/api/hud/vocab-save") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let cfg = load_config();
            let kind = v.get("kind").and_then(|x| x.as_str()).unwrap_or("word");
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let trans = v.get("translation").and_then(|x| x.as_str()).unwrap_or("");
            let ph = v.get("phonetic").and_then(|x| x.as_str()).unwrap_or("");
            let pos = v.get("pos_def").and_then(|x| x.as_str()).unwrap_or("");
            let note = v.get("note").and_then(|x| x.as_str()).unwrap_or("");
            let src = v.get("source").and_then(|x| x.as_str()).unwrap_or("");
            let deck = v
                .get("deck")
                .and_then(|x| x.as_str())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(if cfg.default_save_deck.is_empty() {
                    DEFAULT_DECK
                } else {
                    cfg.default_save_deck.as_str()
                });
            match upsert_card_in_deck(kind, text, trans, ph, pos, note, src, deck) {
                Ok(_) => send_json(&mut stream, &json!({ "ok": true })),
                Err(e) => send_json(&mut stream, &json!({ "ok": false, "error": e })),
            }
        }
        ("POST", "/api/hud/copy") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            set_clipboard_text(text);
            send_json(&mut stream, &json!({ "ok": true }));
        }
        ("POST", "/api/hud/close") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let kind = v.get("kind").and_then(|x| x.as_str()).unwrap_or("all").to_string();
            send_ui(LinuxUiEvent::CloseHud(kind));
            send_json(&mut stream, &json!({ "ok": true }));
        }
        // --- Popup & Control Center APIs ---
        ("POST", "/api/popup/now") => {
            let launched = trigger_flashcard_popup(true);
            send_json(&mut stream, &json!({ "ok": launched }));
        }
        ("GET", "/api/popup/session") => {
            send_json(&mut stream, &build_popup_session_json());
        }
        ("POST", "/api/popup/grade") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let rating = v.get("rating").and_then(|x| x.as_u64()).unwrap_or(3) as u8;
            let practice = v.get("practice_cycle").and_then(|x| x.as_bool()).unwrap_or(false);
            if !id.is_empty() {
                if practice {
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
            let idx = v.get("index").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
            let cfg = load_config();
            let center = cfg.popup_position == "center";
            let (w, h) = if mode == "expand" {
                if let Ok(mut s) = popup_session().lock() {
                    s.expanded = !s.expanded;
                    if s.expanded {
                        (880, 740)
                    } else if let Some(c) = s.cards.get(idx) {
                        cfg.resolve_popup_size(c)
                    } else {
                        (460, 520)
                    }
                } else {
                    (880, 740)
                }
            } else if let Ok(s) = popup_session().lock() {
                s.cards
                    .get(idx)
                    .map(|c| cfg.resolve_popup_size(c))
                    .unwrap_or((460, 520))
            } else {
                (460, 520)
            };
            send_ui(LinuxUiEvent::ResizePopup { w, h, center });
            send_json(&mut stream, &json!({ "ok": true, "w": w, "h": h }));
        }
        ("POST", "/api/popup/close") => {
            send_ui(LinuxUiEvent::ClosePopup);
            send_json(&mut stream, &json!({ "ok": true }));
        }
        ("POST", "/api/open-study") => {
            launch_study_vocab_app();
            send_json(&mut stream, &json!({ "ok": true }));
        }
        ("POST", "/api/decks/create") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let name = v.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let _ = create_deck(name);
            send_json(&mut stream, &build_state_json());
        }
        ("POST", "/api/words/add") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let raw = v.get("words").and_then(|x| x.as_str()).unwrap_or("");
            let list: Vec<String> = raw
                .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            if !list.is_empty() {
                save_user_words(&list);
                if let Ok(mut eng) = grammar_engine().lock() {
                    eng.add_words(&list);
                }
            }
            send_json(&mut stream, &json!({ "ok": true, "added": list.len() }));
        }
        ("POST", "/api/check") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            let cfg = load_config();
            let lang = v
                .get("lang")
                .and_then(|x| x.as_str())
                .unwrap_or(&cfg.grammar_lang);
            if let Ok(mut eng) = grammar_engine().lock() {
                let multi = translator_inst().check_grammar_multi(text, lang, &cfg, &mut eng);
                let changes: Vec<Value> = multi
                    .fix
                    .changes
                    .iter()
                    .map(|c| {
                        json!({
                            "from": c.from,
                            "to": c.to,
                            "kind": c.kind,
                            "message": c.message,
                        })
                    })
                    .collect();
                send_json(
                    &mut stream,
                    &json!({
                        "ok": true,
                        "fixed": multi.fix.fixed,
                        "changed": multi.fix.changed,
                        "changes": changes,
                        "engine": multi.engine,
                        "note": multi.note,
                        "elapsed_ms": multi.fix.elapsed_ms,
                    }),
                );
            } else {
                send_json(&mut stream, &json!({ "ok": false, "error": "engine busy" }));
            }
        }
        ("POST", "/api/media/upload") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let data_url = v.get("data_url").and_then(|x| x.as_str()).unwrap_or("");
            match save_media_data_url(data_url) {
                Ok(fname) => send_json(&mut stream, &json!({ "ok": true, "filename": fname })),
                Err(e) => send_json(&mut stream, &json!({ "ok": false, "error": e })),
            }
        }
        ("POST", "/api/remote/check") => {
            let res = crate::remote_mgr::sync_remote_config(true);
            crate::remote_mgr::maybe_send_daily_heartbeat();
            let mut st = crate::remote_mgr::get_status_json();
            if let Some(obj) = st.as_object_mut() {
                obj.insert("ok".to_string(), Value::Bool(res.is_ok()));
                if let Err(e) = res {
                    obj.insert("error".to_string(), Value::String(e));
                }
            }
            send_json(&mut stream, &st);
        }
        ("POST", "/api/remote/skip") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let ver = v.get("version").and_then(|x| x.as_str()).unwrap_or("");
            if !ver.is_empty() {
                crate::remote_mgr::skip_version(ver);
            }
            send_json(&mut stream, &crate::remote_mgr::get_status_json());
        }
        ("POST", "/api/remote/dismiss-announcement") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("");
            if !id.is_empty() {
                crate::remote_mgr::dismiss_announcement(id);
            }
            send_json(&mut stream, &crate::remote_mgr::get_status_json());
        }
        _ => {
            send_json(&mut stream, &json!({ "ok": false, "error": "not found" }));
        }
    }
}

// ---------------------------------------------------------------------------
// Native GTK3 + WebKitGTK Window Builders
// ---------------------------------------------------------------------------
fn position_popup_window(win: &Window, w: i32, h: i32, center: bool) {
    win.set_inner_size(LogicalSize::new(w as f64, h as f64));
    if let Some(mon) = win.primary_monitor().or_else(|| win.current_monitor()) {
        let sf = mon.scale_factor().max(1.0);
        let sw = (mon.size().width as f64) / sf;
        let sh = (mon.size().height as f64) / sf;
        let mx = (mon.position().x as f64) / sf;
        let my = (mon.position().y as f64) / sf;
        let (x, y) = if center {
            (
                mx + ((sw - w as f64) / 2.0).max(16.0),
                my + ((sh - h as f64) / 2.0).max(40.0),
            )
        } else {
            (
                mx + (sw - w as f64 - 22.0).max(16.0),
                my + (sh - h as f64 - 58.0).max(40.0),
            )
        };
        win.set_outer_position(LogicalPosition::new(x, y));
    }
}

fn build_gtk_webview(win: &Window, url: &str, transparent: bool) -> Option<WebView> {
    let vbox = win.default_vbox()?;
    let mut b = WebViewBuilder::new().with_url(url);
    if transparent {
        b = b.with_transparent(true);
    }
    b.build_gtk(vbox).ok()
}

fn create_settings_window(
    target: &EventLoopWindowTarget<LinuxUiEvent>,
    port: u16,
) -> Option<(Window, WebView)> {
    let url = format!("http://127.0.0.1:{}/", port);
    let win = WindowBuilder::new()
        .with_title("StudyPop Settings")
        .with_inner_size(LogicalSize::new(980.0, 680.0))
        .with_min_inner_size(LogicalSize::new(820.0, 560.0))
        .build(target)
        .ok()?;
    let wv = build_gtk_webview(&win, &url, false)?;
    Some((win, wv))
}

fn create_popup_window(
    target: &EventLoopWindowTarget<LinuxUiEvent>,
    port: u16,
    w: i32,
    h: i32,
    center: bool,
) -> Option<(Window, WebView)> {
    let url = format!("http://127.0.0.1:{}/popup?t={}", port, now_unix());
    let win = WindowBuilder::new()
        .with_title("StudyPop Flashcards")
        .with_inner_size(LogicalSize::new(w as f64, h as f64))
        .with_always_on_top(true)
        .with_resizable(true)
        .build(target)
        .ok()?;
    position_popup_window(&win, w, h, center);
    let wv = build_gtk_webview(&win, &url, false)?;
    Some((win, wv))
}

fn create_floating_hud_window(
    target: &EventLoopWindowTarget<LinuxUiEvent>,
    url: &str,
    w: f64,
    h: f64,
) -> Option<(Window, WebView)> {
    let win = WindowBuilder::new()
        .with_title("StudyPop")
        .with_inner_size(LogicalSize::new(w, h))
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top(true)
        .with_resizable(false)
        .build(target)
        .ok()?;

    if let Some(mon) = win.primary_monitor().or_else(|| win.current_monitor()) {
        let sf = mon.scale_factor().max(1.0);
        let sw = (mon.size().width as f64) / sf;
        let sh = (mon.size().height as f64) / sf;
        let mx = (mon.position().x as f64) / sf;
        let my = (mon.position().y as f64) / sf;
        let x = mx + ((sw - w) / 2.0).max(16.0);
        let y = my + (sh * 0.22).max(60.0);
        win.set_outer_position(LogicalPosition::new(x, y));
    }

    let wv = build_gtk_webview(&win, url, true)?;
    Some((win, wv))
}

fn send_local_ipc(endpoint: &str) -> bool {
    if let Ok(mut s) = TcpStream::connect(("127.0.0.1", DEFAULT_CONTROL_PORT)) {
        let _ = s.set_write_timeout(Some(Duration::from_secs(2)));
        let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
        let req = format!(
            "POST {} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            endpoint, DEFAULT_CONTROL_PORT
        );
        if s.write_all(req.as_bytes()).is_ok() {
            let mut resp = [0u8; 64];
            let _ = s.read(&mut resp);
            return true;
        }
    }
    false
}

pub fn run() {
    let args: Vec<String> = std::env::args().collect();

    if args.iter().any(|a| a == "--install-shortcuts") {
        match install_gnome_shortcuts() {
            Ok(()) => println!("Ubuntu GNOME global shortcuts configured successfully."),
            Err(e) => eprintln!("Failed to configure shortcuts: {}", e),
        }
        return;
    }

    // Fast IPC triggers for Wayland/X11 GNOME global shortcuts
    if args.iter().any(|a| a == "--lookup") && send_local_ipc("/api/ipc/lookup") {
        return;
    }
    if args.iter().any(|a| a == "--translate") && send_local_ipc("/api/ipc/translate") {
        return;
    }
    if args.iter().any(|a| a == "--proofread") && send_local_ipc("/api/ipc/proofread") {
        return;
    }
    if args.iter().any(|a| a == "--settings") && send_local_ipc("/api/focus") {
        return;
    }

    // Single-instance check
    if send_local_ipc("/api/focus") {
        return;
    }

    let port = start_control_server();
    crate::remote_mgr::start_background_sync();
    start_popup_scheduler();

    let event_loop = EventLoopBuilder::<LinuxUiEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let _ = UI_PROXY.set(proxy.clone());

    let menu_proxy = event_loop.create_proxy();
    MenuEvent::set_event_handler(Some(move |ev| {
        let _ = menu_proxy.send_event(LinuxUiEvent::Menu(ev));
    }));

    let tray_menu = Menu::new();
    let item_settings = MenuItem::new("StudyPop Settings (Ctrl+Alt+H)", true, None);
    let item_vocab = MenuItem::new("StudyPop Vocabulary", true, None);
    let item_lookup = MenuItem::new("Lookup Selected Text (Ctrl+Q)", true, None);
    let item_translate = MenuItem::new("Live Translate HUD (Ctrl+Alt+T)", true, None);
    let item_proofread = MenuItem::new("Proofread Selected Text (Ctrl+Alt+G)", true, None);
    let item_popup = MenuItem::new("Preview Flashcards Now", true, None);
    let item_shortcuts = MenuItem::new("Setup Ubuntu Global Shortcuts", true, None);
    let item_quit = MenuItem::new("Quit StudyPop", true, None);

    let id_settings = item_settings.id().clone();
    let id_vocab = item_vocab.id().clone();
    let id_lookup = item_lookup.id().clone();
    let id_translate = item_translate.id().clone();
    let id_proofread = item_proofread.id().clone();
    let id_popup = item_popup.id().clone();
    let id_shortcuts = item_shortcuts.id().clone();
    let id_quit = item_quit.id().clone();

    let _ = tray_menu.append(&item_settings);
    let _ = tray_menu.append(&item_vocab);
    let _ = tray_menu.append(&PredefinedMenuItem::separator());
    let _ = tray_menu.append(&item_lookup);
    let _ = tray_menu.append(&item_translate);
    let _ = tray_menu.append(&item_proofread);
    let _ = tray_menu.append(&item_popup);
    let _ = tray_menu.append(&PredefinedMenuItem::separator());
    let _ = tray_menu.append(&item_shortcuts);
    let _ = tray_menu.append(&item_quit);

    let mut tray_builder = TrayIconBuilder::new()
        .with_menu(Box::new(tray_menu))
        .with_tooltip("StudyPop");
    if let Some(icon) = build_tray_icon() {
        tray_builder = tray_builder.with_icon(icon);
    }
    let _tray_icon = tray_builder.build().ok();

    let mut settings_pair: Option<(Window, WebView)> = if !args.iter().any(|a| a == "--silent") {
        create_settings_window(&event_loop, port)
    } else {
        None
    };
    let mut popup_pair: Option<(Window, WebView)> = None;
    let mut proofread_pair: Option<(Window, WebView)> = None;
    let mut lookup_pair: Option<(Window, WebView)> = None;
    let mut translate_pair: Option<(Window, WebView)> = None;

    // Handle initial launch flags if daemon wasn't running yet
    if args.iter().any(|a| a == "--lookup") {
        trigger_selection_lookup();
    } else if args.iter().any(|a| a == "--proofread") {
        trigger_manual_proofread();
    } else if args.iter().any(|a| a == "--translate") {
        send_ui(LinuxUiEvent::ToggleTranslateHud);
    }

    event_loop.run(move |event, target, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(LinuxUiEvent::Menu(m)) => {
                if m.id == id_settings {
                    send_ui(LinuxUiEvent::OpenSettings);
                } else if m.id == id_vocab {
                    launch_study_vocab_app();
                } else if m.id == id_lookup {
                    trigger_selection_lookup();
                } else if m.id == id_translate {
                    send_ui(LinuxUiEvent::ToggleTranslateHud);
                } else if m.id == id_proofread {
                    trigger_manual_proofread();
                } else if m.id == id_popup {
                    let _ = trigger_flashcard_popup(true);
                } else if m.id == id_shortcuts {
                    thread::spawn(|| {
                        let _ = install_gnome_shortcuts();
                    });
                } else if m.id == id_quit {
                    send_ui(LinuxUiEvent::Quit);
                }
            }
            Event::UserEvent(LinuxUiEvent::OpenSettings) => {
                if let Some((ref win, _)) = settings_pair {
                    win.set_minimized(false);
                    win.set_visible(true);
                    win.set_focus();
                } else {
                    settings_pair = create_settings_window(target, port);
                }
            }
            Event::UserEvent(LinuxUiEvent::OpenPopup { w, h, center }) => {
                popup_pair = None;
                popup_pair = create_popup_window(target, port, w, h, center);
            }
            Event::UserEvent(LinuxUiEvent::ResizePopup { w, h, center }) => {
                if let Some((ref win, _)) = popup_pair {
                    position_popup_window(win, w, h, center);
                }
            }
            Event::UserEvent(LinuxUiEvent::ClosePopup) => {
                popup_pair = None;
            }
            Event::UserEvent(LinuxUiEvent::ShowProofreadHud) => {
                proofread_pair = None;
                let url = format!("http://127.0.0.1:{}/hud/proofread?t={}", port, now_unix());
                proofread_pair = create_floating_hud_window(target, &url, 560.0, 250.0);
            }
            Event::UserEvent(LinuxUiEvent::ShowLookupHud) => {
                lookup_pair = None;
                let url = format!("http://127.0.0.1:{}/hud/lookup?t={}", port, now_unix());
                lookup_pair = create_floating_hud_window(target, &url, 580.0, 340.0);
            }
            Event::UserEvent(LinuxUiEvent::ToggleTranslateHud) => {
                if translate_pair.is_some() {
                    translate_pair = None;
                } else {
                    let url = format!("http://127.0.0.1:{}/hud/translate?t={}", port, now_unix());
                    translate_pair = create_floating_hud_window(target, &url, 620.0, 275.0);
                    if let Some((ref win, _)) = translate_pair {
                        win.set_focus();
                    }
                }
            }
            Event::UserEvent(LinuxUiEvent::AcceptProofreadFix) => {
                proofread_pair = None;
                let st = proofread_hud_state().lock().map(|s| s.clone()).unwrap_or_default();
                if !st.fixed.is_empty() {
                    thread::spawn(move || {
                        paste_text_into_active_app(&st.fixed);
                    });
                }
            }
            Event::UserEvent(LinuxUiEvent::CloseHud(kind)) => match kind.as_str() {
                "proofread" => proofread_pair = None,
                "lookup" => lookup_pair = None,
                "translate" => translate_pair = None,
                _ => {
                    proofread_pair = None;
                    lookup_pair = None;
                    translate_pair = None;
                }
            },
            Event::UserEvent(LinuxUiEvent::Quit) => {
                SHUTTING_DOWN.store(true, Ordering::SeqCst);
                settings_pair = None;
                popup_pair = None;
                proofread_pair = None;
                lookup_pair = None;
                translate_pair = None;
                *control_flow = ControlFlow::Exit;
            }
            Event::WindowEvent {
                window_id,
                event: WindowEvent::CloseRequested,
                ..
            } => {
                let s_id: Option<WindowId> = settings_pair.as_ref().map(|(w, _)| w.id());
                let p_id: Option<WindowId> = popup_pair.as_ref().map(|(w, _)| w.id());
                let pr_id: Option<WindowId> = proofread_pair.as_ref().map(|(w, _)| w.id());
                let lk_id: Option<WindowId> = lookup_pair.as_ref().map(|(w, _)| w.id());
                let tr_id: Option<WindowId> = translate_pair.as_ref().map(|(w, _)| w.id());
                if s_id == Some(window_id) {
                    settings_pair = None;
                } else if p_id == Some(window_id) {
                    popup_pair = None;
                } else if pr_id == Some(window_id) {
                    proofread_pair = None;
                } else if lk_id == Some(window_id) {
                    lookup_pair = None;
                } else if tr_id == Some(window_id) {
                    translate_pair = None;
                }
            }
            _ => {}
        }
    });
}
