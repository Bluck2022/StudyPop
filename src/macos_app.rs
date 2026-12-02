//! Phase 1 macOS Native App for StudyPop:
//! - Menu Bar tray icon (`tray-icon`) with Settings, Vocabulary, Preview Flashcards, and Quit
//! - Native `WKWebView` (`tao` + `wry`) Settings Control Center (`web/control_center.html`)
//! - Native always-on-top Bottom-Right / Centered Scheduled Flashcard Popup (`web/popup.html`)
//! - Shared `vocab.json` / `config.json` in `~/Library/Application Support/StudyPop`
//! - Background Cloudflare RMC remote version check + optional anonymous daily UTC heartbeat

use crate::config::{effective_ui_lang, load_config, save_config, save_user_words, PopupDim};
use crate::grammar::GrammarEngine;
use crate::vocab::{
    apply_review, compute_next_schedule, create_deck, deck_matches, deck_matches_any,
    format_duration_lang, list_all_decks, load_store, normalize_deck, now_unix, read_media_file,
    record_practice_review, save_media_data_url, VocabCard,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;
use tao::dpi::{LogicalPosition, LogicalSize};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget};
use tao::window::{Window, WindowBuilder, WindowId};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIconBuilder};
use wry::{WebView, WebViewBuilder};

const CONTROL_HTML: &str = include_str!("../web/control_center.html");
const POPUP_HTML: &str = include_str!("../web/popup.html");
const CARD_RENDERER_JS: &str = include_str!("../web/card_renderer.js");
const APP_ICON_PNG: &[u8] = include_bytes!("../docs/assets/harper_win_icon.png");

const DEFAULT_CONTROL_PORT: u16 = 18766;
static BOUND_PORT: AtomicU16 = AtomicU16::new(DEFAULT_CONTROL_PORT);
static SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);
static LAST_POPUP_UNIX: AtomicU64 = AtomicU64::new(0);

#[derive(Debug)]
enum MacUiEvent {
    Menu(MenuEvent),
    OpenSettings,
    OpenPopup { w: i32, h: i32, center: bool },
    ResizePopup { w: i32, h: i32, center: bool },
    ClosePopup,
    Quit,
}

static UI_PROXY: OnceLock<EventLoopProxy<MacUiEvent>> = OnceLock::new();

fn send_ui(ev: MacUiEvent) {
    if let Some(p) = UI_PROXY.get() {
        let _ = p.send_event(ev);
    }
}

struct PopupSessionState {
    cards: Vec<VocabCard>,
    practice_cycle: bool,
    preview_mode: bool,
    expanded: bool,
}

impl Default for PopupSessionState {
    fn default() -> Self {
        Self {
            cards: Vec::new(),
            practice_cycle: false,
            preview_mode: false,
            expanded: false,
        }
    }
}

fn popup_session() -> &'static Mutex<PopupSessionState> {
    static S: OnceLock<Mutex<PopupSessionState>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(PopupSessionState::default()))
}

fn grammar_engine() -> &'static Mutex<GrammarEngine> {
    static G: OnceLock<Mutex<GrammarEngine>> = OnceLock::new();
    G.get_or_init(|| {
        let cfg = load_config();
        let mut eng = GrammarEngine::new(&cfg.dialect);
        eng.load_user_words(&crate::config::load_user_words());
        Mutex::new(eng)
    })
}

fn build_tray_icon() -> Option<Icon> {
    let img = image::load_from_memory(APP_ICON_PNG).ok()?;
    let resized = img
        .resize_exact(44, 44, image::imageops::FilterType::Lanczos3)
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
    let _ = Command::new("open").args(["-a", "StudyPopVocab"]).spawn();
}

/// Select cards for a scheduled or manual flashcard popup and emit `OpenPopup`.
fn trigger_flashcard_popup(preview_mode: bool) -> bool {
    let cfg = load_config();
    let selected_decks = cfg.effective_popup_decks();
    if selected_decks.len() == 1 && selected_decks[0] == "__NONE__" && !preview_mode {
        return false;
    }

    let store = load_store();
    let now = now_unix();
    let batch = cfg.popup_batch_size.max(1);

    let mut matching: Vec<VocabCard> = if selected_decks.len() == 1 && selected_decks[0] == "__NONE__" {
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
    send_ui(MacUiEvent::OpenPopup { w, h, center });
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

    let mut ready_map = serde_json::Map::new();
    ready_map.insert("en".to_string(), Value::Bool(true));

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
        "installed_spell_langs": ["en-US"],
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
            let (days, _) = compute_next_schedule(c, rating);
            arr.push(Value::String(format_duration_lang(days, eff_lang)));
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
            send_ui(MacUiEvent::OpenSettings);
            send_json(&mut stream, &json!({ "ok": true }));
        }
        ("POST", "/api/config") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let mut cfg = load_config();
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
            }
            if let Some(u) = v.get("llm_base_url").and_then(|x| x.as_str()) {
                cfg.llm_base_url = u.trim().to_string();
            }
            if let Some(k) = v.get("llm_api_key").and_then(|x| x.as_str()) {
                cfg.llm_api_key = k.trim().to_string();
            }
            if let Some(m) = v.get("llm_model").and_then(|x| x.as_str()) {
                if !m.trim().is_empty() {
                    cfg.llm_model = m.trim().to_string();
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

            if let Some(en) = v.get("auto_start").and_then(|x| x.as_bool()) {
                if let Err(e) = crate::config::set_auto_start(en) {
                    send_json(&mut stream, &json!({ "ok": false, "error": e }));
                    return;
                }
            }
            send_json(&mut stream, &build_state_json());
        }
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
                    let _ = record_practice_review();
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
            send_ui(MacUiEvent::ResizePopup { w, h, center });
            send_json(&mut stream, &json!({ "ok": true, "w": w, "h": h }));
        }
        ("POST", "/api/popup/close") => {
            send_ui(MacUiEvent::ClosePopup);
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
                    eng.load_user_words(&list);
                }
            }
            send_json(&mut stream, &json!({ "ok": true, "added": list.len() }));
        }
        ("POST", "/api/check") => {
            let v: Value = serde_json::from_str(&body_str).unwrap_or(json!({}));
            let text = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
            if let Ok(mut eng) = grammar_engine().lock() {
                let res = eng.fix(text);
                let changes: Vec<Value> = res
                    .changes
                    .iter()
                    .map(|c| {
                        json!({
                            "original": c.original,
                            "replacement": c.replacement,
                            "kind": c.kind,
                            "message": c.message,
                        })
                    })
                    .collect();
                send_json(
                    &mut stream,
                    &json!({
                        "ok": true,
                        "fixed": res.fixed,
                        "changed": res.changed,
                        "changes": changes,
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

fn position_popup_window(win: &Window, w: i32, h: i32, center: bool) {
    win.set_inner_size(LogicalSize::new(w as f64, h as f64));
    if let Some(mon) = win.primary_monitor().or_else(|| win.current_monitor()) {
        let sf = mon.scale_factor().max(1.0);
        let sw = (mon.size().width as f64) / sf;
        let sh = (mon.size().height as f64) / sf;
        let mx = (mon.position().x as f64) / sf;
        let my = (mon.position().y as f64) / sf;
        let (x, y) = if center {
            (mx + ((sw - w as f64) / 2.0).max(16.0), my + ((sh - h as f64) / 2.0).max(40.0))
        } else {
            let margin_r = 22.0;
            let margin_b = 58.0;
            (
                mx + (sw - w as f64 - margin_r).max(16.0),
                my + (sh - h as f64 - margin_b).max(40.0),
            )
        };
        win.set_outer_position(LogicalPosition::new(x, y));
    }
}

fn create_settings_window(
    target: &EventLoopWindowTarget<MacUiEvent>,
    port: u16,
) -> Option<(Window, WebView)> {
    let url = format!("http://127.0.0.1:{}/", port);
    let win = WindowBuilder::new()
        .with_title("StudyPop Settings")
        .with_inner_size(LogicalSize::new(980.0, 680.0))
        .with_min_inner_size(LogicalSize::new(820.0, 560.0))
        .build(target)
        .ok()?;
    let wv = WebViewBuilder::new().with_url(&url).build(&win).ok()?;
    Some((win, wv))
}

fn create_popup_window(
    target: &EventLoopWindowTarget<MacUiEvent>,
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
    let wv = WebViewBuilder::new().with_url(&url).build(&win).ok()?;
    Some((win, wv))
}

pub fn run() {
    let args: Vec<String> = std::env::args().collect();

    // Single-instance check: if StudyPop Control Server is already listening, focus it and exit
    if let Ok(mut s) = TcpStream::connect(("127.0.0.1", DEFAULT_CONTROL_PORT)) {
        let _ = s.set_write_timeout(Some(Duration::from_secs(2)));
        let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
        let req = format!(
            "POST /api/focus HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            DEFAULT_CONTROL_PORT
        );
        if s.write_all(req.as_bytes()).is_ok() {
            let mut resp = [0u8; 64];
            let _ = s.read(&mut resp);
            return;
        }
    }

    let port = start_control_server();
    crate::remote_mgr::start_background_sync();
    start_popup_scheduler();

    let event_loop = EventLoopBuilder::<MacUiEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let _ = UI_PROXY.set(proxy.clone());

    let menu_proxy = event_loop.create_proxy();
    MenuEvent::set_event_handler(Some(move |ev| {
        let _ = menu_proxy.send_event(MacUiEvent::Menu(ev));
    }));

    let tray_menu = Menu::new();
    let item_settings = MenuItem::new("StudyPop Settings", true, None);
    let item_vocab = MenuItem::new("StudyPop Vocabulary", true, None);
    let item_popup = MenuItem::new("Preview Flashcards Now", true, None);
    let item_quit = MenuItem::new("Quit StudyPop", true, None);
    let id_settings = item_settings.id().clone();
    let id_vocab = item_vocab.id().clone();
    let id_popup = item_popup.id().clone();
    let id_quit = item_quit.id().clone();

    let _ = tray_menu.append(&item_settings);
    let _ = tray_menu.append(&item_vocab);
    let _ = tray_menu.append(&item_popup);
    let _ = tray_menu.append(&PredefinedMenuItem::separator());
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

    event_loop.run(move |event, target, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(MacUiEvent::Menu(m)) => {
                if m.id == id_settings {
                    send_ui(MacUiEvent::OpenSettings);
                } else if m.id == id_vocab {
                    launch_study_vocab_app();
                } else if m.id == id_popup {
                    let _ = trigger_flashcard_popup(true);
                } else if m.id == id_quit {
                    send_ui(MacUiEvent::Quit);
                }
            }
            Event::UserEvent(MacUiEvent::OpenSettings) => {
                if let Some((ref win, _)) = settings_pair {
                    win.set_minimized(false);
                    win.set_visible(true);
                    win.set_focus();
                } else {
                    settings_pair = create_settings_window(target, port);
                }
            }
            Event::UserEvent(MacUiEvent::OpenPopup { w, h, center }) => {
                popup_pair = None;
                popup_pair = create_popup_window(target, port, w, h, center);
            }
            Event::UserEvent(MacUiEvent::ResizePopup { w, h, center }) => {
                if let Some((ref win, _)) = popup_pair {
                    position_popup_window(win, w, h, center);
                }
            }
            Event::UserEvent(MacUiEvent::ClosePopup) => {
                popup_pair = None;
            }
            Event::UserEvent(MacUiEvent::Quit) => {
                SHUTTING_DOWN.store(true, Ordering::SeqCst);
                settings_pair = None;
                popup_pair = None;
                *control_flow = ControlFlow::Exit;
            }
            Event::WindowEvent {
                window_id,
                event: WindowEvent::CloseRequested,
                ..
            } => {
                let s_id: Option<WindowId> = settings_pair.as_ref().map(|(w, _)| w.id());
                let p_id: Option<WindowId> = popup_pair.as_ref().map(|(w, _)| w.id());
                if s_id == Some(window_id) {
                    settings_pair = None;
                } else if p_id == Some(window_id) {
                    popup_pair = None;
                }
            }
            _ => {}
        }
    });
}
