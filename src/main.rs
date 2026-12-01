#![windows_subsystem = "windows"]

mod config;
mod control_server;
mod grammar;
mod remote_mgr;
mod review_popup;
mod translator;
mod vocab;
mod win_spell;
mod win_util;

use crate::config::{
    app_dir, format_hotkey, load_config, load_user_words, mode_label, parse_lookup_hotkey,
    save_config, save_user_words, AppConfig,
};
use crate::grammar::{FixResult, GrammarChange, GrammarEngine};
use crate::translator::{TranslateResult, Translator, LANGUAGES};
use crate::vocab::{
    count_due_cards_in_decks, guess_card_kind, list_all_decks, load_store, normalize_deck,
    upsert_card_in_deck, DEFAULT_DECK,
};
use crate::win_util::*;

use std::collections::VecDeque;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows_sys::Win32::System::Threading::{CreateMutexW, GetCurrentProcess};
use windows_sys::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const BST_UNCHECKED: usize = 0;
const BST_CHECKED: usize = 1;
const SS_LEFT: u32 = 0x0000;

// ---------------------------------------------------------------------------
// Constants & Control IDs
// ---------------------------------------------------------------------------
const WM_TRAYICON: u32 = WM_USER + 20;
const WM_APP_UI: u32 = WM_USER + 21;

const HOTKEY_FIX_ID: i32 = 1;
const HOTKEY_OPEN_ID: i32 = 2;
const HOTKEY_TRANSLATE_ID: i32 = 3;
const HOTKEY_LOOKUP_ID: i32 = 4;

const TIMER_TOAST_HIDE: usize = 101;
const TIMER_BUBBLE_HIDE: usize = 102;
const TIMER_TRANSLATE_DEBOUNCE: usize = 103;
const TIMER_TYPING_DEBOUNCE: usize = 104;
const TIMER_REVIEW_REMINDER: usize = 105;

// Tray Menu IDs
const MENU_TRANSLATE_BAR: u32 = 1001;
const MENU_OPEN_STUDY: u32 = 1004;
const MENU_POPUP_NOW: u32 = 1005;
const MENU_OPEN_MAIN: u32 = 1002;
const MENU_FIX_NOW: u32 = 1003;
const MENU_MODE_BUBBLE: u32 = 1010;
const MENU_MODE_AUTO: u32 = 1011;
const MENU_MODE_OFF: u32 = 1012;
const MENU_TOGGLE_DIALECT: u32 = 1020;
const MENU_TOGGLE_AUTOSELECT: u32 = 1021;
const MENU_EXIT: u32 = 1099;

// Main Window Control IDs
const ID_BTN_OPEN_TR: i32 = 2001;
const ID_BTN_TR_SETTINGS: i32 = 2002;
const ID_BTN_OPEN_STUDY: i32 = 2003;
const ID_EDIT_LOOKUP_HK: i32 = 2004;
const ID_BTN_RECORD_HK: i32 = 2005;
const ID_BTN_RESET_HK: i32 = 2006;
const ID_CHK_POPUP_EN: i32 = 2040;
const ID_EDIT_POPUP_MIN: i32 = 2041;
const ID_EDIT_POPUP_CNT: i32 = 2042;
const ID_BTN_POPUP_APPLY: i32 = 2044;
const ID_BTN_POPUP_NOW: i32 = 2043;
const ID_RADIO_BUBBLE: i32 = 2010;
const ID_RADIO_AUTO: i32 = 2011;
const ID_RADIO_OFF: i32 = 2012;
const ID_COMBO_DIALECT: i32 = 2020;
const ID_CHK_AUTOSELECT: i32 = 2021;
const ID_EDIT_TEST_IN: i32 = 2030;
const ID_BTN_RUN_CHECK: i32 = 2031;
const ID_BTN_ADD_WORDS: i32 = 2032;
const ID_BTN_MINIMIZE: i32 = 2033;
const ID_EDIT_TEST_OUT: i32 = 2034;

// Lookup Popup Control IDs
const ID_LK_HEADER: i32 = 6001;
const ID_LK_ORIG: i32 = 6002;
const ID_LK_TRANS: i32 = 6003;
const ID_LK_ADD_WORD: i32 = 6004;
const ID_LK_ADD_SENT: i32 = 6005;
const ID_LK_COPY: i32 = 6006;
const ID_LK_OPEN_STUDY: i32 = 6007;
const ID_LK_CLOSE: i32 = 6008;
const ID_LK_DECK: i32 = 6009;

// Translate Bar Control IDs
const ID_TR_LANG_COMBO: i32 = 3001;
const ID_TR_STATUS: i32 = 3002;
const ID_TR_CHK_KEEP: i32 = 3003;
const ID_TR_BTN_CLOSE: i32 = 3004;
const ID_TR_EDIT_INPUT: i32 = 3005;
const ID_TR_PREVIEW: i32 = 3006;
const ID_TR_BTN_COMMIT: i32 = 3007;

// Suggestion Bubble Control IDs
const ID_BUBBLE_TITLE: i32 = 4001;
const ID_BUBBLE_BODY: i32 = 4002;
const ID_BUBBLE_ACCEPT: i32 = 4003;
const ID_BUBBLE_DISMISS: i32 = 4004;

// Settings Dialog Control IDs
const ID_SET_RADIO_AUTO: i32 = 5001;
const ID_SET_RADIO_LLM: i32 = 5002;
const ID_SET_EDIT_URL: i32 = 5003;
const ID_SET_EDIT_KEY: i32 = 5004;
const ID_SET_EDIT_MODEL: i32 = 5005;
const ID_SET_BTN_SAVE: i32 = 5006;
const ID_SET_BTN_CANCEL: i32 = 5007;

// Add Words Dialog Control IDs
const ID_WORD_EDIT: i32 = 5101;
const ID_WORD_SAVE: i32 = 5102;
const ID_WORD_CANCEL: i32 = 5103;

const DIALECTS: &[&str] = &["American", "British", "Canadian", "Australian"];

fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

// ---------------------------------------------------------------------------
// Shared Application State
// ---------------------------------------------------------------------------
#[derive(Debug, Clone)]
struct PendingSuggestion {
    original: String,
    fixed: String,
    changes: Vec<GrammarChange>,
    target_hwnd: usize,
    use_clipboard_replace: bool,
    engine_label: String,
    lang_code: String,
    elapsed_ms: f64,
    anchor: (i32, i32, i32),
}

#[derive(Debug, Clone, Default)]
struct LookupData {
    text: String,
    translation: String,
    phonetic: String,
    pos_def: String,
    source: String,
}

pub(crate) enum UiEvent {
    ShowToast {
        title: String,
        body: String,
        #[allow(dead_code)]
        accent: u32,
        duration_ms: u32,
    },
    ShowBubble,
    HideBubble,
    ShowLookupLoading {
        text: String,
        source: String,
        x: i32,
        y: i32,
    },
    UpdateLookupResult {
        data: LookupData,
        elapsed_ms: f64,
        ok: bool,
        error: String,
    },
    TranslateResult {
        seq: u64,
        source: String,
        target_lang: String,
        res: TranslateResult,
        commit_after: bool,
    },
    ScheduleTypingCheck(u32),
    SyncMainControls,
    ResetPopupTimer,
    UpdateLookupHotkey {
        hotkey: String,
        reply: std::sync::mpsc::Sender<bool>,
    },
    OpenTranslateBar,
    TriggerPopupNow,
}

pub(crate) struct AppState {
    pub(crate) config: Mutex<AppConfig>,
    pub(crate) grammar: Mutex<GrammarEngine>,
    pub(crate) translator: Translator,
    events: Mutex<VecDeque<UiEvent>>,

    // Win32 handles stored as usize for Send+Sync
    tray_hwnd: AtomicU64,
    main_hwnd: AtomicU64,
    tr_hwnd: AtomicU64,
    lookup_hwnd: AtomicU64,
    toast_hwnd: AtomicU64,
    bubble_hwnd: AtomicU64,
    kb_hook: AtomicU64,
    mouse_hook: AtomicU64,
    icon: AtomicU64,

    // Real-time typing monitor state
    typing_buf: Mutex<String>,
    typing_target_hwnd: AtomicU64,
    pending_sug: Mutex<Option<PendingSuggestion>>,
    busy: AtomicBool,

    // Selection lookup popup state
    lookup_data: Mutex<LookupData>,
    hk_recording: AtomicBool,
    hk_orig_edit_proc: AtomicU64,

    // Translate bar state
    tr_target_hwnd: AtomicU64,
    tr_req_seq: AtomicU64,
    tr_last_cache: Mutex<(String, String, String)>, // (source, lang, translated)
    tr_committing: AtomicBool,
    tr_orig_edit_proc: AtomicU64,

    // Shared GDI resources (Lumina Lexis tokens)
    font_title: AtomicU64,
    font_bold: AtomicU64,
    font_ui: AtomicU64,
    font_small: AtomicU64,
    font_mono: AtomicU64,
    font_tr_in: AtomicU64,
    font_tr_out: AtomicU64,
    brush_light_bg: AtomicU64,
    brush_white: AtomicU64,
    brush_soft_pill: AtomicU64,
    brush_dark_card: AtomicU64,
    brush_dark_input: AtomicU64,
    brush_emerald: AtomicU64,
}

static APP: OnceLock<Arc<AppState>> = OnceLock::new();

pub(crate) fn app() -> &'static Arc<AppState> {
    APP.get().expect("APP not initialized")
}

pub(crate) fn post_ui(ev: UiEvent) {
    let a = app();
    if let Ok(mut q) = a.events.lock() {
        q.push_back(ev);
    }
    let hwnd = a.tray_hwnd.load(Ordering::Relaxed) as HWND;
    if !hwnd.is_null() {
        unsafe {
            PostMessageW(hwnd, WM_APP_UI, 0, 0);
        }
    }
}

fn create_font(height_px: i32, bold: bool, face: &str) -> HFONT {
    let face_w = to_wide(face);
    let mut lf: LOGFONTW = unsafe { std::mem::zeroed() };
    lf.lfHeight = -height_px;
    lf.lfWeight = if bold { FW_BOLD as i32 } else { FW_NORMAL as i32 };
    lf.lfCharSet = DEFAULT_CHARSET as u8;
    lf.lfQuality = CLEARTYPE_QUALITY as u8;
    let copy_len = face_w.len().min(lf.lfFaceName.len());
    lf.lfFaceName[..copy_len].copy_from_slice(&face_w[..copy_len]);
    unsafe { CreateFontIndirectW(&lf) }
}

unsafe fn set_font(hwnd: HWND, font: HFONT) {
    SendMessageW(hwnd, WM_SETFONT, font as usize, 1);
}

/// Apply both Windows 11 DWM rounded corners AND an explicit rounded window region
/// so floating popup windows always have crisp visible rounded corners.
unsafe fn apply_round_window(hwnd: HWND, w: i32, h: i32, radius_px: i32) {
    review_popup::enable_win11_rounded_corners(hwnd);
    let rgn = CreateRoundRectRgn(0, 0, w + 1, h + 1, radius_px, radius_px);
    if !rgn.is_null() {
        SetWindowRgn(hwnd, rgn, 1);
    }
}

unsafe fn draw_gdi_round_box(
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

unsafe fn draw_gdi_text(hdc: HDC, text: &str, rc: &RECT, font: HFONT, color: u32, flags: u32) {
    let w = to_wide(text);
    let old_f = SelectObject(hdc, font as HGDIOBJ);
    SetTextColor(hdc, color);
    SetBkMode(hdc, TRANSPARENT as i32);
    let mut r = *rc;
    DrawTextW(hdc, w.as_ptr(), (w.len().saturating_sub(1)) as i32, &mut r, flags);
    SelectObject(hdc, old_f);
}

#[repr(C)]
struct DrawItemStruct {
    ctl_type: u32,
    ctl_id: u32,
    item_id: u32,
    item_action: u32,
    item_state: u32,
    hwnd_item: HWND,
    hdc: HDC,
    rc_item: RECT,
    item_data: usize,
}

/// Custom owner-draw rounded dark/emerald button (eliminates all gray 1995 Win32 buttons in popups).
unsafe fn draw_dark_owner_btn(dis: &DrawItemStruct, primary: bool, mint_tint: bool) {
    let s = dpi_scale();
    let pressed = (dis.item_state & 0x0001) != 0; // ODS_SELECTED
    let hdc = dis.hdc;
    let rc = dis.rc_item;

    // Paint parent dark background behind rounded corners
    FillRect(hdc, &rc, app().brush_dark_card.load(Ordering::Relaxed) as HBRUSH);

    let (fill, border, fg) = if primary {
        if pressed {
            (rgb(0x05, 0x96, 0x69), rgb(0x05, 0x96, 0x69), rgb(0x00, 0x21, 0x13))
        } else {
            (rgb(0x10, 0xb9, 0x81), rgb(0x10, 0xb9, 0x81), rgb(0x00, 0x21, 0x13))
        }
    } else if mint_tint {
        if pressed {
            (rgb(0x1e, 0x4b, 0x40), rgb(0x2d, 0x6a, 0x5b), rgb(0x6f, 0xfb, 0xbe))
        } else {
            (rgb(0x17, 0x35, 0x2e), rgb(0x24, 0x59, 0x4c), rgb(0x6f, 0xfb, 0xbe))
        }
    } else if pressed {
        (rgb(0x3a, 0x44, 0x52), rgb(0x4b, 0x58, 0x69), rgb(0xf8, 0xfa, 0xfc))
    } else {
        (rgb(0x2c, 0x34, 0x40), rgb(0x3e, 0x49, 0x57), rgb(0xe2, 0xe8, 0xf0))
    };

    let inner = RECT {
        left: rc.left + 1,
        top: rc.top + 1,
        right: rc.right - 1,
        bottom: rc.bottom - 1,
    };
    draw_gdi_round_box(hdc, &inner, sc(10, s), fill, border, sc(1, s));
    let txt = get_window_text(dis.hwnd_item);
    let font = if primary {
        app().font_bold.load(Ordering::Relaxed) as HFONT
    } else {
        app().font_small.load(Ordering::Relaxed) as HFONT
    };
    draw_gdi_text(hdc, &txt, &inner, font, fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
}

/// Paint Stitch's Lumina Lexis Dark Acrylic HUD background:
/// #1f242b surface + 3px emerald top accent stripe (#10b981) + crisp 1px rounded border (#333c48).
unsafe fn paint_dark_acrylic_hud(hdc: HDC, rc: &RECT) {
    let a = app();
    let s = dpi_scale();
    FillRect(hdc, rc, a.brush_dark_card.load(Ordering::Relaxed) as HBRUSH);

    // 3px top emerald accent bar
    let stripe = RECT {
        left: rc.left,
        top: rc.top,
        right: rc.right,
        bottom: rc.top + sc(3, s),
    };
    FillRect(hdc, &stripe, a.brush_emerald.load(Ordering::Relaxed) as HBRUSH);

    // Crisp rounded outer border matching SetWindowRgn
    let border_pen = CreatePen(PS_SOLID as i32, sc(1, s), rgb(0x33, 0x3c, 0x48));
    let old_p = SelectObject(hdc, border_pen as HGDIOBJ);
    let null_b = GetStockObject(NULL_BRUSH as i32);
    let old_b = SelectObject(hdc, null_b);
    RoundRect(hdc, rc.left, rc.top, rc.right, rc.bottom, sc(18, s), sc(18, s));
    SelectObject(hdc, old_p);
    SelectObject(hdc, old_b);
    DeleteObject(border_pen as HGDIOBJ);
}

/// Paint an elevated Lumina Lexis white card (#ffffff) with 1px #e2e8f0 hairline border and left emerald accent bar.
unsafe fn paint_white_card(hdc: HDC, left: i32, top: i32, right: i32, bottom: i32, s: f32) {
    let r = sc(14, s);
    let fill = CreateSolidBrush(rgb(0xff, 0xff, 0xff));
    let pen = CreatePen(PS_SOLID as i32, sc(1, s), rgb(0xe2, 0xe8, 0xf0));
    let old_b = SelectObject(hdc, fill as HGDIOBJ);
    let old_p = SelectObject(hdc, pen as HGDIOBJ);
    RoundRect(hdc, sc(left, s), sc(top, s), sc(right, s), sc(bottom, s), r, r);
    SelectObject(hdc, old_b);
    SelectObject(hdc, old_p);
    DeleteObject(fill as HGDIOBJ);
    DeleteObject(pen as HGDIOBJ);

    // Subtle 3px x 14px emerald indicator pill beside card header
    let pill = RECT {
        left: sc(left + 12, s),
        top: sc(top + 11, s),
        right: sc(left + 15, s),
        bottom: sc(top + 25, s),
    };
    FillRect(hdc, &pill, app().brush_emerald.load(Ordering::Relaxed) as HBRUSH);
}

// ---------------------------------------------------------------------------
// Low-Level Keyboard & Mouse Hooks (Grammarly-style Real-Time Monitor)
// ---------------------------------------------------------------------------
fn reset_typing_buffer(hide_bubble: bool) {
    let a = app();
    if let Ok(mut b) = a.typing_buf.lock() {
        b.clear();
    }
    if let Ok(mut p) = a.pending_sug.lock() {
        *p = None;
    }
    if hide_bubble {
        post_ui(UiEvent::HideBubble);
    }
}

unsafe extern "system" fn kb_hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let a = app();
    let hook = a.kb_hook.load(Ordering::Relaxed) as HHOOK;
    if code >= 0 && (wparam == WM_KEYDOWN as usize || wparam == WM_SYSKEYDOWN as usize) {
        let kb = &*(lparam as *const KBDLLHOOKSTRUCT);
        if (kb.flags & LLKHF_INJECTED) != 0 || kb.dwExtraInfo == HARPER_INJECTED_TAG {
            return CallNextHookEx(hook, code, wparam, lparam);
        }

        let fg = GetForegroundWindow();
        let tr_hwnd = a.tr_hwnd.load(Ordering::Relaxed) as HWND;
        if !tr_hwnd.is_null() && (fg == tr_hwnd || IsChild(tr_hwnd, fg) != 0) {
            return CallNextHookEx(hook, code, wparam, lparam);
        }

        let (mode, base_delay) = a
            .config
            .lock()
            .map(|c| (c.auto_mode.clone(), c.auto_check_delay_ms.clamp(300, 10000)))
            .unwrap_or_else(|_| ("bubble".to_string(), 1500));

        if mode != "off" {
            let vk = kb.vkCode as u16;
            if vk == VK_F2 {
                let has_pending = a.pending_sug.lock().map(|p| p.is_some()).unwrap_or(false);
                if has_pending {
                    thread::spawn(accept_pending_suggestion);
                    return 1;
                }
            }

            let ctrl = (GetAsyncKeyState(VK_CONTROL as i32) as u16 & 0x8000) != 0;
            let alt = (GetAsyncKeyState(VK_MENU as i32) as u16 & 0x8000) != 0;
            let win = ((GetAsyncKeyState(VK_LWIN as i32) as u16 & 0x8000) != 0)
                || ((GetAsyncKeyState(VK_RWIN as i32) as u16 & 0x8000) != 0);

            if ctrl || alt || win {
                if !matches!(vk, VK_CONTROL | VK_MENU | VK_SHIFT | VK_LWIN | VK_RWIN) {
                    reset_typing_buffer(true);
                }
            } else if matches!(
                vk,
                VK_RETURN
                    | VK_TAB
                    | VK_ESCAPE
                    | VK_LEFT
                    | VK_RIGHT
                    | VK_UP
                    | VK_DOWN
                    | VK_HOME
                    | VK_END
                    | VK_PRIOR
                    | VK_NEXT
                    | VK_DELETE
            ) {
                reset_typing_buffer(true);
            } else if vk == VK_BACK {
                if let Ok(mut buf) = a.typing_buf.lock() {
                    buf.pop();
                }
                if let Ok(mut p) = a.pending_sug.lock() {
                    *p = None;
                }
                post_ui(UiEvent::ScheduleTypingCheck(base_delay.saturating_add(200).min(10000)));
            } else if !matches!(vk, VK_SHIFT | VK_CAPITAL) {
                if is_chinese_ime_active(fg) {
                    reset_typing_buffer(true);
                } else if let Some(ch) = vk_to_ascii_char(kb.vkCode, kb.scanCode, fg) {
                    let fg_u64 = fg as usize as u64;
                    let prev_fg = a.typing_target_hwnd.swap(fg_u64, Ordering::Relaxed);
                    if let Ok(mut buf) = a.typing_buf.lock() {
                        if prev_fg != fg_u64 {
                            buf.clear();
                        }
                        buf.push(ch);
                        if buf.len() > 300 {
                            let start = buf.len() - 300;
                            buf.drain(..start);
                        }
                    }
                    if let Ok(mut p) = a.pending_sug.lock() {
                        *p = None;
                    }
                    let delay = if matches!(ch, '.' | '!' | '?') {
                        (base_delay / 2).clamp(400, 1200)
                    } else {
                        base_delay
                    };
                    post_ui(UiEvent::ScheduleTypingCheck(delay));
                }
            }
        }
    }
    CallNextHookEx(hook, code, wparam, lparam)
}

unsafe extern "system" fn mouse_hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let a = app();
    let hook = a.mouse_hook.load(Ordering::Relaxed) as HHOOK;
    if code >= 0 && (wparam == WM_LBUTTONDOWN as usize || wparam == WM_RBUTTONDOWN as usize) {
        let has_pending = a.pending_sug.lock().map(|p| p.is_some()).unwrap_or(false);
        if !has_pending {
            reset_typing_buffer(false);
        }
    }
    CallNextHookEx(hook, code, wparam, lparam)
}

fn run_auto_typing_check() {
    let a = app();
    let cfg = a.config.lock().map(|c| c.clone()).unwrap_or_default();
    let mode = cfg.auto_mode.clone();
    if mode == "off" {
        return;
    }

    let snapshot = a
        .typing_buf
        .lock()
        .map(|b| b.clone())
        .unwrap_or_default();
    let target_u64 = a.typing_target_hwnd.load(Ordering::Relaxed);

    if snapshot.trim().chars().count() < 3 || !snapshot.chars().any(|c| c.is_alphabetic()) {
        return;
    }
    if mode == "auto" {
        let ends_delim = snapshot
            .chars()
            .last()
            .map(|c| " .,!?;:".contains(c))
            .unwrap_or(false);
        let has_space = snapshot.trim().contains(' ');
        if !ends_delim && !has_space {
            return;
        }
    }

    let multi = {
        let Ok(mut eng) = a.grammar.lock() else {
            return;
        };
        a.translator
            .check_grammar_multi(&snapshot, &cfg.grammar_lang, &cfg, &mut eng)
    };
    let res = multi.fix;
    if !res.changed {
        return;
    }

    // Ensure user didn't type more while checking
    let still_same = a
        .typing_buf
        .lock()
        .map(|b| *b == snapshot)
        .unwrap_or(false)
        && a.typing_target_hwnd.load(Ordering::Relaxed) == target_u64;
    if !still_same {
        return;
    }

    if mode == "auto" {
        if a.busy
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }
        let fg = unsafe { GetForegroundWindow() } as usize as u64;
        if fg == target_u64 {
            send_text_diff(&snapshot, &res.fixed);
            if let Ok(mut b) = a.typing_buf.lock() {
                if *b == snapshot {
                    *b = res.fixed.clone();
                }
            }
            let preview = res
                .changes
                .iter()
                .take(3)
                .map(|c| format!("{} → {}", c.from, c.to))
                .collect::<Vec<_>>()
                .join("  |  ");
            post_ui(UiEvent::ShowToast {
                title: format!("✓ 已自动更正 ({:.1} ms)", res.elapsed_ms),
                body: preview,
                accent: rgb(16, 185, 129),
                duration_ms: 2500,
            });
        }
        a.busy.store(false, Ordering::SeqCst);
    } else {
        let anchor = get_caret_or_anchor_rect(target_u64 as HWND);
        if let Ok(mut p) = a.pending_sug.lock() {
            *p = Some(PendingSuggestion {
                original: snapshot,
                fixed: res.fixed,
                changes: res.changes,
                target_hwnd: target_u64 as usize,
                use_clipboard_replace: false,
                engine_label: multi.engine,
                lang_code: cfg.grammar_lang.clone(),
                elapsed_ms: res.elapsed_ms,
                anchor,
            });
        }
        post_ui(UiEvent::ShowBubble);
    }
}

fn accept_pending_suggestion() {
    let a = app();
    if a.busy
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    let sug = a.pending_sug.lock().ok().and_then(|mut p| p.take());
    if let Some(sug) = sug {
        post_ui(UiEvent::HideBubble);
        wait_keys_released(300);
        let target = sug.target_hwnd as HWND;
        unsafe {
            if !target.is_null() && GetForegroundWindow() != target {
                SetForegroundWindow(target);
                thread::sleep(Duration::from_millis(55));
            }
        }
        if sug.use_clipboard_replace {
            let old_clip = get_clipboard_text();
            set_clipboard_text(&sug.fixed);
            thread::sleep(Duration::from_millis(25));
            send_ctrl_combo(VK_V);
            if let Some(old) = old_clip {
                thread::sleep(Duration::from_millis(260));
                set_clipboard_text(&old);
            }
        } else {
            send_text_diff(&sug.original, &sug.fixed);
            if let Ok(mut b) = a.typing_buf.lock() {
                if *b == sug.original {
                    *b = sug.fixed.clone();
                }
            }
        }
    }
    a.busy.store(false, Ordering::SeqCst);
}

fn save_bubble_word_to_vocab() {
    let a = app();
    let sug = a.pending_sug.lock().ok().and_then(|p| p.clone());
    let Some(sug) = sug else {
        return;
    };
    let word = sug
        .changes
        .first()
        .map(|c| c.to.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| sug.fixed.trim().to_string());
    if word.is_empty() {
        return;
    }
    let cfg = a.config.lock().map(|c| c.clone()).unwrap_or_default();
    let deck = normalize_deck(&cfg.default_save_deck);
    let kind = guess_card_kind(&word);
    let note = if let Some(first) = sug.changes.first() {
        if !first.from.is_empty() && first.from != first.to {
            format!("易错纠错：{} → {}", first.from, first.to)
        } else {
            String::new()
        }
    } else {
        String::new()
    };
    thread::spawn(move || {
        let a = app();
        let cfg = a.config.lock().map(|c| c.clone()).unwrap_or_default();
        let tr = a.translator.translate(&word, "zh-CN", &cfg);
        let translation = if tr.ok && !tr.translated.is_empty() {
            tr.translated
        } else {
            String::new()
        };
        let (phonetic, pos_def) = if kind == "word" {
            a.translator.lookup_english_dict(&word)
        } else {
            (String::new(), String::new())
        };
        match upsert_card_in_deck(
            kind,
            &word,
            &translation,
            &phonetic,
            &pos_def,
            &note,
            "智能纠错",
            &deck,
        ) {
            Ok((_, is_new)) => {
                post_ui(UiEvent::ShowToast {
                    title: if is_new {
                        format!("✓ 已加入「{}」", deck)
                    } else {
                        format!("✓ 已更新「{}」中的词条", deck)
                    },
                    body: if translation.is_empty() {
                        word
                    } else {
                        format!("{} — {}", word, translation)
                    },
                    accent: rgb(16, 185, 129),
                    duration_ms: 2600,
                });
            }
            Err(e) => {
                post_ui(UiEvent::ShowToast {
                    title: "收藏失败".to_string(),
                    body: e,
                    accent: rgb(239, 68, 68),
                    duration_ms: 2600,
                });
            }
        }
    });
}

// ---------------------------------------------------------------------------
// Selection Lookup Popup (Alt+Q / Custom Hotkey) & HarperStudy Launcher
// ---------------------------------------------------------------------------
pub(crate) fn launch_study_app() {
    let exe = app_dir().join("StudyPopVocab.exe");
    if exe.exists() {
        let _ = std::process::Command::new(&exe).spawn();
    } else {
        post_ui(UiEvent::ShowToast {
            title: "未找到 StudyPopVocab.exe".to_string(),
            body: format!("请确保 StudyPopVocab.exe 位于同一目录：{}", app_dir().display()),
            accent: rgb(245, 158, 11),
            duration_ms: 4000,
        });
    }
}

unsafe fn reregister_lookup_hotkey(tray_hwnd: HWND, hotkey_name: &str) -> bool {
    UnregisterHotKey(tray_hwnd, HOTKEY_LOOKUP_ID);
    let (mods, vk) = parse_lookup_hotkey(hotkey_name);
    RegisterHotKey(tray_hwnd, HOTKEY_LOOKUP_ID, mods, vk) != 0
}

unsafe fn reset_popup_timer(tray_hwnd: HWND, cfg: &AppConfig) {
    if tray_hwnd.is_null() {
        return;
    }
    KillTimer(tray_hwnd, TIMER_REVIEW_REMINDER);
    if cfg.popup_enabled {
        let mins = cfg.popup_interval_minutes.max(1.0);
        let ms = (mins * 60_000.0).round().clamp(60_000.0, 2_147_483_647.0) as u32;
        SetTimer(tray_hwnd, TIMER_REVIEW_REMINDER, ms, None);
    }
}

fn format_minutes_display(m: f64) -> String {
    if (m.fract()).abs() < 1e-6 {
        format!("{}", m.round() as u32)
    } else {
        format!("{:.1}", m)
    }
}

unsafe fn update_header_hotkey_hint(main_hwnd: HWND, hk: &str) {
    set_window_text(
        GetDlgItem(main_hwnd, 101),
        &format!(
            "划词收藏: {}  |  输入翻译: Ctrl+Alt+T  |  手动纠错: Ctrl+Alt+G  |  采纳气泡: F2",
            hk
        ),
    );
}

unsafe fn stop_hk_recording(main_hwnd: HWND, restore_hotkey: bool) {
    let a = app();
    a.hk_recording.store(false, Ordering::SeqCst);
    let cur_hk = a
        .config
        .lock()
        .map(|c| c.lookup_hotkey.clone())
        .unwrap_or_else(|_| "Ctrl+Q".to_string());
    set_window_text(GetDlgItem(main_hwnd, ID_EDIT_LOOKUP_HK), &cur_hk);
    set_window_text(GetDlgItem(main_hwnd, ID_BTN_RECORD_HK), "点击录制");
    if restore_hotkey {
        let tray_h = a.tray_hwnd.load(Ordering::Relaxed) as HWND;
        reregister_lookup_hotkey(tray_h, &cur_hk);
    }
}

unsafe extern "system" fn hk_edit_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let a = app();
    let orig = a.hk_orig_edit_proc.load(Ordering::Relaxed);
    if a.hk_recording.load(Ordering::SeqCst) {
        if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
            let vk = wparam as u32;
            let main_hwnd = GetParent(hwnd);
            if vk == VK_ESCAPE as u32 {
                stop_hk_recording(main_hwnd, true);
                show_toast("已取消录制", "保持原有划词快捷键不变", 1800);
                return 0;
            }
            // Ignore standalone modifier key presses
            if matches!(
                vk as u16,
                VK_CONTROL | VK_LCONTROL | VK_RCONTROL | VK_MENU | VK_LMENU | VK_RMENU | VK_SHIFT | VK_LSHIFT | VK_RSHIFT | VK_LWIN | VK_RWIN
            ) {
                return 0;
            }
            let ctrl = (GetKeyState(VK_CONTROL as i32) as u16 & 0x8000) != 0;
            let alt = (GetKeyState(VK_MENU as i32) as u16 & 0x8000) != 0;
            let shift = (GetKeyState(VK_SHIFT as i32) as u16 & 0x8000) != 0;

            if let Some(new_hk) = format_hotkey(ctrl, alt, shift, vk) {
                let tray_h = a.tray_hwnd.load(Ordering::Relaxed) as HWND;
                if reregister_lookup_hotkey(tray_h, &new_hk) {
                    if let Ok(mut cfg) = a.config.lock() {
                        cfg.lookup_hotkey = new_hk.clone();
                        save_config(&cfg);
                    }
                    stop_hk_recording(main_hwnd, false);
                    update_header_hotkey_hint(main_hwnd, &new_hk);
                    show_toast("划词快捷键已自定义", &format!("选中英文后按 {} 即可划词收藏", new_hk), 2600);
                } else {
                    stop_hk_recording(main_hwnd, true);
                    show_toast("快捷键已被占用", &format!("{} 可能与其他软件冲突，请换一组按键", new_hk), 3000);
                }
            } else {
                set_window_text(hwnd, "请带 Ctrl/Alt/Shift 或用 F1-F12");
            }
            return 0;
        } else if msg == WM_CHAR || msg == WM_SYSCHAR {
            return 0; // Prevent beep on Alt+key
        } else if msg == WM_KILLFOCUS {
            let main_hwnd = GetParent(hwnd);
            stop_hk_recording(main_hwnd, true);
        }
    }
    let orig_fn: WNDPROC = std::mem::transmute(orig);
    CallWindowProcW(orig_fn, hwnd, msg, wparam, lparam)
}

fn perform_selection_lookup() {
    let a = app();
    if a.busy
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }

    let fg = unsafe { GetForegroundWindow() };
    let source = clean_source_title(&get_window_text(fg));
    let mut pt = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut pt) };

    wait_keys_released(400);

    let old_clip = get_clipboard_text();
    let seq_before = unsafe { GetClipboardSequenceNumber() };
    send_ctrl_combo(VK_C);
    let copied = wait_clipboard_change(seq_before, 200);

    if !copied {
        post_ui(UiEvent::ShowToast {
            title: "未选中任何文字".to_string(),
            body: "请先在网页、Word 或 Obsidian 中用鼠标选中英文单词或句子，再按划词快捷键。".to_string(),
            accent: rgb(245, 158, 11),
            duration_ms: 3000,
        });
        a.busy.store(false, Ordering::SeqCst);
        return;
    }

    let selected = get_clipboard_text().unwrap_or_default().trim().to_string();
    if let Some(old) = old_clip {
        set_clipboard_text(&old);
    }
    a.busy.store(false, Ordering::SeqCst);

    if selected.is_empty() {
        return;
    }

    post_ui(UiEvent::ShowLookupLoading {
        text: selected.clone(),
        source: source.clone(),
        x: pt.x,
        y: pt.y,
    });

    let cfg = a.config.lock().map(|c| c.clone()).unwrap_or_default();
    let has_cjk = selected
        .chars()
        .any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c));
    let target_lang = match cfg.lookup_target_lang.trim() {
        "" | "auto" => {
            if has_cjk {
                "en"
            } else {
                "zh-Hans"
            }
        }
        other => other,
    };

    let tr_res = a.translator.lookup_translate(&selected, target_lang, &cfg);
    let (phonetic, pos_def) = if !has_cjk && guess_card_kind(&selected) == "word" {
        a.translator.lookup_english_dict(&selected)
    } else {
        (String::new(), String::new())
    };

    post_ui(UiEvent::UpdateLookupResult {
        data: LookupData {
            text: selected,
            translation: tr_res.translated,
            phonetic,
            pos_def,
            source,
        },
        elapsed_ms: tr_res.elapsed_ms,
        ok: tr_res.ok,
        error: tr_res.error,
    });
}

struct LookupI18n {
    title_prefix: &'static str,
    word_phrase: &'static str,
    sent_para: &'static str,
    word: &'static str,
    sentence: &'static str,
    source: &'static str,
    querying: &'static str,
    translating: &'static str,
    fail_prefix: &'static str,
    def_deck: &'static str,
    add_word: &'static str,
    add_sent: &'static str,
    copy: &'static str,
    copied: &'static str,
    open_study: &'static str,
    added_word: &'static str,
    updated_word: &'static str,
    added_sent: &'static str,
    updated_sent: &'static str,
    toast_deck_title: &'static str,
    toast_deck_body: &'static str,
    toast_saved: &'static str,
    toast_save_err: &'static str,
}

fn current_lookup_i18n() -> &'static LookupI18n {
    let ui_lang = app()
        .config
        .lock()
        .map(|c| c.ui_lang.clone())
        .unwrap_or_else(|_| "auto".to_string());
    match crate::config::effective_ui_lang(&ui_lang) {
        "zh" => &LookupI18n {
            title_prefix: "StudyPop 划词",
            word_phrase: "单词 / 短语",
            sent_para: "句子 / 段落",
            word: "单词",
            sentence: "句子",
            source: "来源: ",
            querying: "查询中…",
            translating: "正在翻译与查词…",
            fail_prefix: "翻译失败：",
            def_deck: "默认卡片组",
            add_word: "+ 加入单词本",
            add_sent: "+ 加入句子本",
            copy: "复制译文",
            copied: "✓ 已复制",
            open_study: "打开单词本 ↗",
            added_word: "✓ 已加单词",
            updated_word: "✓ 已更新单词",
            added_sent: "✓ 已加句子",
            updated_sent: "✓ 已更新句子",
            toast_deck_title: "默认收藏卡片组已更新",
            toast_deck_body: "后续划词将默认存入",
            toast_saved: "已收藏到",
            toast_save_err: "保存失败",
        },
        "fi" => &LookupI18n {
            title_prefix: "StudyPop Haku",
            word_phrase: "Sana / Lauseke",
            sent_para: "Lause",
            word: "Sana",
            sentence: "Lause",
            source: "Lähde: ",
            querying: "Haetaan…",
            translating: "Käännetään ja haetaan…",
            fail_prefix: "Käännös epäonnistui: ",
            def_deck: "Oletuspakka",
            add_word: "+ Tallenna sana",
            add_sent: "+ Tallenna lause",
            copy: "Kopioi",
            copied: "✓ Kopioitu",
            open_study: "Avaa sanasto ↗",
            added_word: "✓ Tallennettu",
            updated_word: "✓ Päivitetty",
            added_sent: "✓ Tallennettu",
            updated_sent: "✓ Päivitetty",
            toast_deck_title: "Oletuspakka päivitetty",
            toast_deck_body: "Tulevat haut tallennetaan pakkaan",
            toast_saved: "Tallennettu pakkaan",
            toast_save_err: "Tallennus epäonnistui",
        },
        "sv" => &LookupI18n {
            title_prefix: "StudyPop Slå upp",
            word_phrase: "Ord / Fras",
            sent_para: "Mening",
            word: "Ord",
            sentence: "Mening",
            source: "Källa: ",
            querying: "Söker…",
            translating: "Översätter…",
            fail_prefix: "Översättning misslyckades: ",
            def_deck: "Standardlek",
            add_word: "+ Spara ord",
            add_sent: "+ Spara mening",
            copy: "Kopiera",
            copied: "✓ Kopierad",
            open_study: "Öppna ordlista ↗",
            added_word: "✓ Sparat",
            updated_word: "✓ Uppdaterat",
            added_sent: "✓ Sparad",
            updated_sent: "✓ Uppdaterad",
            toast_deck_title: "Standardlek uppdaterad",
            toast_deck_body: "Kommande uppslag sparas i",
            toast_saved: "Sparat i",
            toast_save_err: "Kunde inte spara",
        },
        "de" => &LookupI18n {
            title_prefix: "StudyPop Nachschlagen",
            word_phrase: "Wort / Phrase",
            sent_para: "Satz",
            word: "Wort",
            sentence: "Satz",
            source: "Quelle: ",
            querying: "Suche…",
            translating: "Übersetze…",
            fail_prefix: "Übersetzung fehlgeschlagen: ",
            def_deck: "Standardstapel",
            add_word: "+ Wort sichern",
            add_sent: "+ Satz sichern",
            copy: "Kopieren",
            copied: "✓ Kopiert",
            open_study: "Vokabeln ↗",
            added_word: "✓ Gespeichert",
            updated_word: "✓ Aktualisiert",
            added_sent: "✓ Gespeichert",
            updated_sent: "✓ Aktualisiert",
            toast_deck_title: "Standardstapel aktualisiert",
            toast_deck_body: "Künftige Einträge werden gespeichert in",
            toast_saved: "Gespeichert in",
            toast_save_err: "Speichern fehlgeschlagen",
        },
        "fr" => &LookupI18n {
            title_prefix: "StudyPop Recherche",
            word_phrase: "Mot / Expression",
            sent_para: "Phrase",
            word: "Mot",
            sentence: "Phrase",
            source: "Source : ",
            querying: "Recherche…",
            translating: "Traduction en cours…",
            fail_prefix: "Échec de la traduction : ",
            def_deck: "Paquet par défaut",
            add_word: "+ Ajouter mot",
            add_sent: "+ Ajouter phrase",
            copy: "Copier",
            copied: "✓ Copié",
            open_study: "Vocabulaire ↗",
            added_word: "✓ Ajouté",
            updated_word: "✓ Mis à jour",
            added_sent: "✓ Ajoutée",
            updated_sent: "✓ Mise à jour",
            toast_deck_title: "Paquet par défaut mis à jour",
            toast_deck_body: "Les prochains mots iront dans",
            toast_saved: "Enregistré dans",
            toast_save_err: "Échec de l'enregistrement",
        },
        "es" => &LookupI18n {
            title_prefix: "StudyPop Búsqueda",
            word_phrase: "Palabra / Frase",
            sent_para: "Oración",
            word: "Palabra",
            sentence: "Oración",
            source: "Fuente: ",
            querying: "Buscando…",
            translating: "Traduciendo…",
            fail_prefix: "Error de traducción: ",
            def_deck: "Mazo por defecto",
            add_word: "+ Guardar",
            add_sent: "+ Guardar frase",
            copy: "Copiar",
            copied: "✓ Copiado",
            open_study: "Vocabulario ↗",
            added_word: "✓ Guardado",
            updated_word: "✓ Actualizado",
            added_sent: "✓ Guardada",
            updated_sent: "✓ Actualizada",
            toast_deck_title: "Mazo predeterminado actualizado",
            toast_deck_body: "Las próximas capturas se guardarán en",
            toast_saved: "Guardado en",
            toast_save_err: "Error al guardar",
        },
        "ja" => &LookupI18n {
            title_prefix: "StudyPop 検索",
            word_phrase: "単語・フレーズ",
            sent_para: "例文・段落",
            word: "単語",
            sentence: "例文",
            source: "出典: ",
            querying: "検索中…",
            translating: "翻訳・検索中…",
            fail_prefix: "翻訳失敗：",
            def_deck: "デフォルトデッキ",
            add_word: "+ 単語に追加",
            add_sent: "+ 例文に追加",
            copy: "コピー",
            copied: "✓ コピー済",
            open_study: "単語帳を開く ↗",
            added_word: "✓ 単語追加済",
            updated_word: "✓ 更新済",
            added_sent: "✓ 例文追加済",
            updated_sent: "✓ 更新済",
            toast_deck_title: "既定デッキを更新しました",
            toast_deck_body: "今後の保存先：",
            toast_saved: "保存しました：",
            toast_save_err: "保存失敗",
        },
        _ => &LookupI18n {
            title_prefix: "StudyPop Lookup",
            word_phrase: "Word / Phrase",
            sent_para: "Sentence",
            word: "Word",
            sentence: "Sentence",
            source: "Source: ",
            querying: "Looking up…",
            translating: "Translating & looking up…",
            fail_prefix: "Translation failed: ",
            def_deck: "Default Deck",
            add_word: "+ Save Word",
            add_sent: "+ Save Sentence",
            copy: "Copy",
            copied: "✓ Copied",
            open_study: "Open Vocab ↗",
            added_word: "✓ Word Saved",
            updated_word: "✓ Updated",
            added_sent: "✓ Saved",
            updated_sent: "✓ Updated",
            toast_deck_title: "Default Deck Updated",
            toast_deck_body: "Future lookups will save to",
            toast_saved: "Saved to",
            toast_save_err: "Save failed",
        },
    }
}

fn display_deck_localized(deck: &str, l: &LookupI18n) -> String {
    if deck == DEFAULT_DECK {
        l.def_deck.to_string()
    } else if let Some(rest) = deck.strip_prefix("默认卡片组::") {
        format!("{}::{}", l.def_deck, rest)
    } else {
        deck.to_string()
    }
}

unsafe extern "system" fn lookup_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let a = app();
    match msg {
        WM_NCHITTEST => {
            let hit = DefWindowProcW(hwnd, msg, wparam, lparam);
            if hit == HTCLIENT as isize {
                return HTCAPTION as isize;
            }
            return hit;
        }
        WM_KEYDOWN => {
            if wparam == VK_ESCAPE as usize {
                ShowWindow(hwnd, SW_HIDE);
                return 0;
            }
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            paint_dark_acrylic_hud(hdc, &rc);
            EndPaint(hwnd, &ps);
            return 0;
        }
        WM_CTLCOLORSTATIC => {
            let hdc = wparam as HDC;
            let id = GetDlgCtrlID(lparam as HWND);
            SetBkMode(hdc, TRANSPARENT as i32);
            if id == ID_LK_TRANS {
                SetTextColor(hdc, rgb(111, 251, 190));
            } else if id == ID_LK_ORIG {
                SetTextColor(hdc, rgb(239, 241, 245));
            } else {
                SetTextColor(hdc, rgb(148, 163, 184));
            }
            return a.brush_dark_card.load(Ordering::Relaxed) as isize;
        }
        WM_DRAWITEM => {
            let dis = &*(lparam as *const DrawItemStruct);
            let id = dis.ctl_id as i32;
            let primary = id == ID_LK_ADD_WORD;
            let mint = id == ID_LK_ADD_SENT || id == ID_LK_DECK;
            draw_dark_owner_btn(dis, primary, mint);
            return 1;
        }
        WM_COMMAND => {
            let id = (wparam & 0xFFFF) as i32;
            match id {
                ID_LK_DECK => {
                    // Show nested deck menu; picking a deck remembers it as the new default_save_deck!
                    let l = current_lookup_i18n();
                    let store = load_store();
                    let decks = list_all_decks(&store);
                    let cur = a
                        .config
                        .lock()
                        .map(|c| normalize_deck(&c.default_save_deck))
                        .unwrap_or_else(|_| DEFAULT_DECK.to_string());
                    let menu = CreatePopupMenu();
                    for (i, d) in decks.iter().enumerate() {
                        let loc = display_deck_localized(d, l);
                        let depth = loc.matches("::").count();
                        let display = if depth > 0 {
                            let leaf = loc.rsplit("::").next().unwrap_or(&loc);
                            format!("{}└ {}", "   ".repeat(depth), leaf)
                        } else {
                            loc
                        };
                        let w = to_wide(&display);
                        let flags = MF_STRING | if *d == cur { MF_CHECKED } else { 0 };
                        AppendMenuW(menu, flags, i + 1, w.as_ptr());
                    }
                    let mut rc_btn: RECT = std::mem::zeroed();
                    GetWindowRect(GetDlgItem(hwnd, ID_LK_DECK), &mut rc_btn);
                    let cmd = TrackPopupMenu(
                        menu,
                        TPM_LEFTALIGN | TPM_NONOTIFY | TPM_RETURNCMD,
                        rc_btn.left,
                        rc_btn.bottom + 2,
                        0,
                        hwnd,
                        null(),
                    ) as usize;
                    DestroyMenu(menu);
                    if cmd >= 1 {
                        if let Some(chosen) = decks.get(cmd - 1) {
                            if let Ok(mut cfg) = a.config.lock() {
                                cfg.default_save_deck = chosen.clone();
                                save_config(&cfg);
                            }
                            let loc = display_deck_localized(chosen, l);
                            let short = loc.rsplit("::").next().unwrap_or(&loc);
                            set_window_text(GetDlgItem(hwnd, ID_LK_DECK), &format!("📂 {} ▾", short));
                            InvalidateRect(GetDlgItem(hwnd, ID_LK_DECK), null(), 1);
                            show_toast(l.toast_deck_title, &format!("{} {}", l.toast_deck_body, loc), 2200);
                        }
                    }
                }
                ID_LK_ADD_WORD | ID_LK_ADD_SENT => {
                    let l = current_lookup_i18n();
                    let kind = if id == ID_LK_ADD_SENT { "sentence" } else { "word" };
                    let data = a.lookup_data.lock().map(|d| d.clone()).unwrap_or_default();
                    let target_deck = a
                        .config
                        .lock()
                        .map(|c| normalize_deck(&c.default_save_deck))
                        .unwrap_or_else(|_| DEFAULT_DECK.to_string());
                    let loc_deck = display_deck_localized(&target_deck, l);
                    match upsert_card_in_deck(
                        kind,
                        &data.text,
                        &data.translation,
                        &data.phonetic,
                        &data.pos_def,
                        "",
                        &data.source,
                        &target_deck,
                    ) {
                        Ok((_, is_new)) => {
                            let label = if kind == "sentence" {
                                if is_new { l.added_sent } else { l.updated_sent }
                            } else if is_new {
                                l.added_word
                            } else {
                                l.updated_word
                            };
                            set_window_text(GetDlgItem(hwnd, id), label);
                            show_toast(
                                &format!("{} {}", l.toast_saved, loc_deck),
                                &format!("{} → {}", data.text, data.translation),
                                2400,
                            );
                        }
                        Err(e) => {
                            show_toast(l.toast_save_err, &e, 2600);
                        }
                    }
                }
                ID_LK_COPY => {
                    let l = current_lookup_i18n();
                    let trans = a
                        .lookup_data
                        .lock()
                        .map(|d| d.translation.clone())
                        .unwrap_or_default();
                    if !trans.is_empty() {
                        set_clipboard_text(&trans);
                        set_window_text(GetDlgItem(hwnd, ID_LK_COPY), l.copied);
                    }
                }
                ID_LK_OPEN_STUDY => {
                    ShowWindow(hwnd, SW_HIDE);
                    launch_study_app();
                }
                ID_LK_CLOSE => {
                    ShowWindow(hwnd, SW_HIDE);
                }
                _ => {}
            }
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe fn create_lookup_popup(hinst: HINSTANCE) -> HWND {
    let cls = to_wide("HarperWinLookupPopup");
    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(lookup_wndproc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: null_mut(),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hbrBackground: null_mut(),
        lpszMenuName: null(),
        lpszClassName: cls.as_ptr(),
    };
    RegisterClassW(&wc);

    let s = dpi_scale();
    let w = sc(520, s);
    let h = sc(296, s);
    let hwnd = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        cls.as_ptr(),
        to_wide("StudyPop 划词翻译与收藏").as_ptr(),
        WS_POPUP,
        100,
        100,
        w,
        h,
        null_mut(),
        null_mut(),
        hinst,
        null(),
    );
    apply_round_window(hwnd, w, h, sc(18, s));

    let a = app();
    let f_bold = a.font_bold.load(Ordering::Relaxed) as HFONT;
    let f_ui = a.font_ui.load(Ordering::Relaxed) as HFONT;
    let f_out = a.font_tr_out.load(Ordering::Relaxed) as HFONT;

    let hdr = CreateWindowExW(
        0, to_wide("STATIC").as_ptr(), to_wide("StudyPop 划词查词").as_ptr(),
        WS_CHILD | WS_VISIBLE | SS_LEFT,
        sc(16, s), sc(12, s), sc(298, s), sc(20, s),
        hwnd, ID_LK_HEADER as HMENU, hinst, null(),
    );
    set_font(hdr, a.font_small.load(Ordering::Relaxed) as HFONT);

    let btn_deck = CreateWindowExW(
        0, to_wide("BUTTON").as_ptr(), to_wide("📂 默认卡片组 ▾").as_ptr(),
        WS_CHILD | WS_VISIBLE | BS_OWNERDRAW as u32,
        sc(322, s), sc(10, s), sc(150, s), sc(24, s),
        hwnd, ID_LK_DECK as HMENU, hinst, null(),
    );
    set_font(btn_deck, a.font_small.load(Ordering::Relaxed) as HFONT);

    let btn_close = CreateWindowExW(
        0, to_wide("BUTTON").as_ptr(), to_wide("×").as_ptr(),
        WS_CHILD | WS_VISIBLE | BS_OWNERDRAW as u32,
        sc(478, s), sc(10, s), sc(28, s), sc(24, s),
        hwnd, ID_LK_CLOSE as HMENU, hinst, null(),
    );
    set_font(btn_close, f_bold);

    let orig = CreateWindowExW(
        0, to_wide("STATIC").as_ptr(), to_wide("").as_ptr(),
        WS_CHILD | WS_VISIBLE | SS_LEFT,
        sc(16, s), sc(38, s), sc(488, s), sc(42, s),
        hwnd, ID_LK_ORIG as HMENU, hinst, null(),
    );
    set_font(orig, f_bold);

    let trans = CreateWindowExW(
        0, to_wide("STATIC").as_ptr(), to_wide("翻译中…").as_ptr(),
        WS_CHILD | WS_VISIBLE | SS_LEFT,
        sc(16, s), sc(84, s), sc(488, s), sc(154, s),
        hwnd, ID_LK_TRANS as HMENU, hinst, null(),
    );
    set_font(trans, f_out);

    let make_btn = |x: i32, bw: i32, text: &str, id: i32, bold: bool| {
        let b = CreateWindowExW(
            0, to_wide("BUTTON").as_ptr(), to_wide(text).as_ptr(),
            WS_CHILD | WS_VISIBLE | BS_OWNERDRAW as u32,
            sc(x, s), sc(248, s), sc(bw, s), sc(32, s),
            hwnd, id as HMENU, hinst, null(),
        );
        set_font(b, if bold { f_bold } else { f_ui });
    };

    make_btn(14, 118, "+ 加入单词本", ID_LK_ADD_WORD, true);
    make_btn(140, 118, "+ 加入句子本", ID_LK_ADD_SENT, true);
    make_btn(266, 94, "复制译文", ID_LK_COPY, false);
    make_btn(368, 138, "打开单词本 ↗", ID_LK_OPEN_STUDY, false);

    hwnd
}

// ---------------------------------------------------------------------------
// Global Manual Fix (Ctrl + Alt + G)
// ---------------------------------------------------------------------------
fn perform_global_fix() {
    let a = app();
    if a.busy
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }

    reset_typing_buffer(true);
    wait_keys_released(450);

    let auto_select = a
        .config
        .lock()
        .map(|c| c.auto_select_all)
        .unwrap_or(true);

    let old_clip = get_clipboard_text();
    let seq_before = unsafe { GetClipboardSequenceNumber() };

    send_ctrl_combo(VK_C);
    let mut copied = wait_clipboard_change(seq_before, 180);

    if !copied && auto_select {
        send_ctrl_combo(VK_A);
        thread::sleep(Duration::from_millis(40));
        let seq2 = unsafe { GetClipboardSequenceNumber() };
        send_ctrl_combo(VK_C);
        copied = wait_clipboard_change(seq2, 200);
    }

    if !copied {
        post_ui(UiEvent::ShowToast {
            title: "未获取到文本".to_string(),
            body: "请先选中英文句子，或将光标放在输入框中再按 Ctrl+Alt+G。".to_string(),
            accent: rgb(245, 158, 11),
            duration_ms: 3000,
        });
        a.busy.store(false, Ordering::SeqCst);
        return;
    }

    let Some(text) = get_clipboard_text() else {
        a.busy.store(false, Ordering::SeqCst);
        return;
    };
    if text.trim().is_empty() {
        if let Some(old) = old_clip {
            set_clipboard_text(&old);
        }
        a.busy.store(false, Ordering::SeqCst);
        return;
    }

    let cfg = a.config.lock().map(|c| c.clone()).unwrap_or_default();
    let multi = {
        let Ok(mut eng) = a.grammar.lock() else {
            a.busy.store(false, Ordering::SeqCst);
            return;
        };
        a.translator
            .check_grammar_multi(&text, &cfg.grammar_lang, &cfg, &mut eng)
    };
    let res: FixResult = multi.fix;

    if !multi.note.is_empty() {
        let title = if !multi.missing_lang_code.is_empty() {
            format!("未安装「{}」语言包", multi.missing_lang_name)
        } else {
            format!("多语种纠错提示 ({})", multi.engine)
        };
        post_ui(UiEvent::ShowToast {
            title,
            body: multi.note,
            accent: rgb(245, 158, 11),
            duration_ms: 4500,
        });
        if let Some(old) = old_clip {
            set_clipboard_text(&old);
        }
        a.busy.store(false, Ordering::SeqCst);
        return;
    }

    if !res.changed {
        post_ui(UiEvent::ShowToast {
            title: format!("✓ 拼写与语法完全正确 ({:.1} ms)", res.elapsed_ms),
            body: format!("引擎：{} · 未发现需要纠正的错误。", multi.engine),
            accent: rgb(16, 185, 129),
            duration_ms: 2400,
        });
        if let Some(old) = old_clip {
            set_clipboard_text(&old);
        }
        a.busy.store(false, Ordering::SeqCst);
        return;
    }

    if let Some(old) = old_clip {
        set_clipboard_text(&old);
    }
    let fg = unsafe { GetForegroundWindow() };
    let anchor = get_caret_or_anchor_rect(fg);
    if let Ok(mut p) = a.pending_sug.lock() {
        *p = Some(PendingSuggestion {
            original: text,
            fixed: res.fixed,
            changes: res.changes,
            target_hwnd: fg as usize,
            use_clipboard_replace: true,
            engine_label: multi.engine,
            lang_code: cfg.grammar_lang.clone(),
            elapsed_ms: res.elapsed_ms,
            anchor,
        });
    }
    post_ui(UiEvent::ShowBubble);
    a.busy.store(false, Ordering::SeqCst);
}

// ---------------------------------------------------------------------------
// Floating Translate Bar (WeChat-IME style, Scheme C)
// ---------------------------------------------------------------------------
unsafe extern "system" fn tr_edit_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let a = app();
    let orig = a.tr_orig_edit_proc.load(Ordering::Relaxed);
    if msg == WM_KEYDOWN {
        if wparam == VK_RETURN as usize {
            let shift = (GetKeyState(VK_SHIFT as i32) as u16 & 0x8000) != 0;
            if !shift {
                commit_translate_bar();
                return 0;
            }
        } else if wparam == VK_ESCAPE as usize {
            hide_translate_bar(true);
            return 0;
        }
    } else if msg == WM_CHAR && (wparam == 13 || wparam == 27) {
        let shift = (GetKeyState(VK_SHIFT as i32) as u16 & 0x8000) != 0;
        if wparam == 27 || !shift {
            return 0; // Suppress beep
        }
    }
    let orig_fn: WNDPROC = std::mem::transmute(orig);
    CallWindowProcW(orig_fn, hwnd, msg, wparam, lparam)
}

// ---------------------------------------------------------------------------
// Stitch Dark Acrylic Floating Translate HUD (100% Custom Rounded GDI)
// ---------------------------------------------------------------------------
struct TrHudState {
    preview: String,
    is_placeholder: bool,
    status: String,
    latency: String,
    hover_zone: i32, // 0=none, 1=lang, 2=keep, 3=close, 4=commit, 5=copy, 6=save
    copy_label: String,
    save_label: String,
    rc_lang: RECT,
    rc_keep: RECT,
    rc_close: RECT,
    rc_commit: RECT,
    rc_copy: RECT,
    rc_save: RECT,
}

impl Default for TrHudState {
    fn default() -> Self {
        let z = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        Self {
            preview: "输入中文，停顿 0.4s 自动实时翻译…".to_string(),
            is_placeholder: true,
            status: "极速双向".to_string(),
            latency: String::new(),
            hover_zone: 0,
            copy_label: "复制".to_string(),
            save_label: "+ 存单词本".to_string(),
            rc_lang: z,
            rc_keep: z,
            rc_close: z,
            rc_commit: z,
            rc_copy: z,
            rc_save: z,
        }
    }
}

static TR_HUD: OnceLock<Mutex<TrHudState>> = OnceLock::new();

fn tr_hud() -> &'static Mutex<TrHudState> {
    TR_HUD.get_or_init(|| Mutex::new(TrHudState::default()))
}

fn tr_pt_in(rc: &RECT, x: i32, y: i32) -> bool {
    x >= rc.left && x < rc.right && y >= rc.top && y < rc.bottom
}

struct TrHudI18n {
    placeholder: &'static str,
    ready: &'static str,
    translating: &'static str,
    committing: &'static str,
    keep: &'static str,
    live_lbl: &'static str,
    commit_btn: &'static str,
    copy_btn: &'static str,
    copied_btn: &'static str,
    save_btn: &'static str,
    saved_btn: &'static str,
    to_prefix: &'static str,
}

fn current_ui_lang_code() -> &'static str {
    let raw = app()
        .config
        .lock()
        .map(|c| c.ui_lang.clone())
        .unwrap_or_else(|_| "auto".to_string());
    crate::config::effective_ui_lang(&raw)
}

fn tr_hud_i18n(lang: &str) -> TrHudI18n {
    match lang {
        "zh" => TrHudI18n {
            placeholder: "输入文字，停顿 0.4s 自动实时翻译…",
            ready: "极速双向",
            translating: "翻译中…",
            committing: "正在上屏…",
            keep: "连续",
            live_lbl: "实时译文",
            commit_btn: "上屏并替换  ↵",
            copy_btn: "复制",
            copied_btn: "✓ 已复制",
            save_btn: "+ 存单词本",
            saved_btn: "✓ 已收藏",
            to_prefix: "译为",
        },
        "fi" => TrHudI18n {
            placeholder: "Kirjoita teksti, käännös 0.4s kuluttua…",
            ready: "Pikakäännös",
            translating: "Käännetään…",
            committing: "Syötetään…",
            keep: "Pidä",
            live_lbl: "Käännös",
            commit_btn: "Korvaa & syötä  ↵",
            copy_btn: "Kopioi",
            copied_btn: "✓ Kopioitu",
            save_btn: "+ Sanastoon",
            saved_btn: "✓ Tallennettu",
            to_prefix: "Kieli",
        },
        "sv" => TrHudI18n {
            placeholder: "Skriv text, översätts automatiskt på 0.4s…",
            ready: "Snabb",
            translating: "Översätter…",
            committing: "Infogar…",
            keep: "Fäst",
            live_lbl: "Översättning",
            commit_btn: "Infoga & ersätt  ↵",
            copy_btn: "Kopiera",
            copied_btn: "✓ Kopierad",
            save_btn: "+ Ordlista",
            saved_btn: "✓ Sparad",
            to_prefix: "Till",
        },
        "de" => TrHudI18n {
            placeholder: "Text eingeben, automatische Übersetzung…",
            ready: "Echtzeit",
            translating: "Übersetzt…",
            committing: "Einfügen…",
            keep: "Fix",
            live_lbl: "Übersetzung",
            commit_btn: "Einfügen  ↵",
            copy_btn: "Kopie",
            copied_btn: "✓ Kopiert",
            save_btn: "+ Vokabeln",
            saved_btn: "✓ Gespeichert",
            to_prefix: "Ziel",
        },
        "fr" => TrHudI18n {
            placeholder: "Saisissez du texte, traduction auto (0.4s)…",
            ready: "Rapide",
            translating: "Traduction…",
            committing: "Insertion…",
            keep: "Fixer",
            live_lbl: "Traduction",
            commit_btn: "Insérer  ↵",
            copy_btn: "Copier",
            copied_btn: "✓ Copié",
            save_btn: "+ Vocab",
            saved_btn: "✓ Ajouté",
            to_prefix: "Vers",
        },
        "es" => TrHudI18n {
            placeholder: "Escribe texto, traducción automática (0.4s)…",
            ready: "Rápido",
            translating: "Traduciendo…",
            committing: "Insertando…",
            keep: "Fijar",
            live_lbl: "Traducción",
            commit_btn: "Insertar  ↵",
            copy_btn: "Copiar",
            copied_btn: "✓ Copiado",
            save_btn: "+ Vocab",
            saved_btn: "✓ Guardado",
            to_prefix: "A",
        },
        "ja" => TrHudI18n {
            placeholder: "テキストを入力すると 0.4 秒後に自動翻訳…",
            ready: "高速双方向",
            translating: "翻訳中…",
            committing: "入力中…",
            keep: "連続",
            live_lbl: "リアルタイム訳文",
            commit_btn: "入力して置換  ↵",
            copy_btn: "コピー",
            copied_btn: "✓ コピー済",
            save_btn: "+ 単語帳へ",
            saved_btn: "✓ 保存済",
            to_prefix: "翻訳先",
        },
        _ => TrHudI18n {
            placeholder: "Type text, auto-translates after 0.4s…",
            ready: "Instant",
            translating: "Translating…",
            committing: "Inserting…",
            keep: "Pin",
            live_lbl: "Live Translation",
            commit_btn: "Insert & Replace  ↵",
            copy_btn: "Copy",
            copied_btn: "✓ Copied",
            save_btn: "+ Save Card",
            saved_btn: "✓ Saved",
            to_prefix: "To",
        },
    }
}

fn lang_name_for_ui(code: &str, ui_lang: &str) -> &'static str {
    if ui_lang == "zh" {
        match code {
            "en" => "英语",
            "zh-Hans" => "中文",
            "de" => "德语",
            "fr" => "法语",
            "es" => "西班牙语",
            "it" => "意大利语",
            "pt" => "葡萄牙语",
            "nl" => "荷兰语",
            "sv" => "瑞典语",
            "fi" => "芬兰语",
            "no" => "挪威语",
            "da" => "丹麦语",
            "pl" => "波兰语",
            "ru" => "俄语",
            "uk" => "乌克兰语",
            "cs" => "捷克语",
            "tr" => "土耳其语",
            "ar" => "阿拉伯语",
            "ja" => "日语",
            "ko" => "韩语",
            "vi" => "越南语",
            "th" => "泰语",
            _ => "英语",
        }
    } else {
        match code {
            "en" => "English",
            "zh-Hans" => "中文",
            "de" => "Deutsch",
            "fr" => "Français",
            "es" => "Español",
            "it" => "Italiano",
            "pt" => "Português",
            "nl" => "Nederlands",
            "sv" => "Svenska",
            "fi" => "Suomi",
            "no" => "Norsk",
            "da" => "Dansk",
            "pl" => "Polski",
            "ru" => "Русский",
            "uk" => "Українська",
            "cs" => "Čeština",
            "tr" => "Türkçe",
            "ar" => "العربية",
            "ja" => "日本語",
            "ko" => "한국어",
            "vi" => "Tiếng Việt",
            "th" => "ไทย",
            _ => "English",
        }
    }
}

fn short_lang_pill(code: &str, ui_lang: &str) -> String {
    let tr = tr_hud_i18n(ui_lang);
    format!("{} · {} ▾", tr.to_prefix, lang_name_for_ui(code, ui_lang))
}

unsafe fn set_tr_hud_text(tr_hwnd: HWND, preview: Option<(&str, bool)>, status: Option<&str>, latency: Option<&str>) {
    let tr = tr_hud_i18n(current_ui_lang_code());
    if let Ok(mut st) = tr_hud().lock() {
        if let Some((p, is_ph)) = preview {
            st.preview = p.to_string();
            st.is_placeholder = is_ph;
            st.copy_label = tr.copy_btn.to_string();
            st.save_label = tr.save_btn.to_string();
        }
        if let Some(s) = status {
            st.status = s.to_string();
        }
        if let Some(l) = latency {
            st.latency = l.to_string();
        }
    }
    if !tr_hwnd.is_null() {
        InvalidateRect(tr_hwnd, null(), 0);
    }
}

unsafe fn get_tr_target_lang(_tr_hwnd: HWND) -> String {
    app()
        .config
        .lock()
        .map(|c| c.translate_target.clone())
        .unwrap_or_else(|_| "en".to_string())
}

unsafe fn show_translate_bar(fg_hwnd: HWND, anchor: (i32, i32, i32)) {
    let a = app();
    let tr_hwnd = a.tr_hwnd.load(Ordering::Relaxed) as HWND;
    if tr_hwnd.is_null() {
        return;
    }
    if !fg_hwnd.is_null() && fg_hwnd != tr_hwnd && IsChild(tr_hwnd, fg_hwnd) == 0 {
        a.tr_target_hwnd.store(fg_hwnd as usize as u64, Ordering::Relaxed);
    }

    let s = dpi_scale();
    let w = sc(540, s);
    let h = sc(218, s);
    let sw = GetSystemMetrics(SM_CXSCREEN);
    let sh = GetSystemMetrics(SM_CYSCREEN);
    let (ax, atop, abot) = anchor;
    let x = ax.clamp(16, (sw - w - 16).max(16));
    let y = if abot + sc(12, s) + h <= sh - sc(48, s) {
        abot + sc(12, s)
    } else {
        (atop - h - sc(12, s)).max(16)
    };

    // Refresh localized labels whenever Translate HUD opens
    let tr_i18n = tr_hud_i18n(current_ui_lang_code());
    if let Ok(mut st) = tr_hud().lock() {
        if st.is_placeholder {
            st.preview = tr_i18n.placeholder.to_string();
            st.status = tr_i18n.ready.to_string();
        }
        st.copy_label = tr_i18n.copy_btn.to_string();
        st.save_label = tr_i18n.save_btn.to_string();
    }

    SetWindowPos(tr_hwnd, HWND_TOPMOST, x, y, w, h, SWP_SHOWWINDOW);
    apply_round_window(tr_hwnd, w, h, sc(20, s));
    SetForegroundWindow(tr_hwnd);
    InvalidateRect(tr_hwnd, null(), 0);
    let edit = GetDlgItem(tr_hwnd, ID_TR_EDIT_INPUT);
    SetFocus(edit);
}

unsafe fn hide_translate_bar(restore_focus: bool) {
    let a = app();
    let tr_hwnd = a.tr_hwnd.load(Ordering::Relaxed) as HWND;
    if !tr_hwnd.is_null() {
        KillTimer(tr_hwnd, TIMER_TRANSLATE_DEBOUNCE);
        ShowWindow(tr_hwnd, SW_HIDE);
    }
    if restore_focus {
        let target = a.tr_target_hwnd.load(Ordering::Relaxed) as HWND;
        if !target.is_null() {
            SetForegroundWindow(target);
        }
    }
}

unsafe fn schedule_tr_debounce(tr_hwnd: HWND, delay_ms: u32) {
    let a = app();
    a.tr_req_seq.fetch_add(1, Ordering::SeqCst);
    SetTimer(tr_hwnd, TIMER_TRANSLATE_DEBOUNCE, delay_ms, None);
}

unsafe fn dispatch_translate(tr_hwnd: HWND, commit_after: bool) {
    let a = app();
    let edit = GetDlgItem(tr_hwnd, ID_TR_EDIT_INPUT);
    let text = get_window_text(edit).trim().to_string();

    let tr_i18n = tr_hud_i18n(current_ui_lang_code());
    if text.is_empty() {
        set_tr_hud_text(
            tr_hwnd,
            Some((tr_i18n.placeholder, true)),
            Some(tr_i18n.ready),
            Some(""),
        );
        return;
    }

    let lang = get_tr_target_lang(tr_hwnd);
    if !commit_after {
        if let Ok(cache) = a.tr_last_cache.lock() {
            if cache.0 == text && cache.1 == lang && !cache.2.is_empty() {
                return;
            }
        }
    }

    let seq = a.tr_req_seq.load(Ordering::SeqCst);
    let cfg = a.config.lock().map(|c| c.clone()).unwrap_or_default();
    set_tr_hud_text(
        tr_hwnd,
        None,
        Some(if commit_after { tr_i18n.committing } else { tr_i18n.translating }),
        None,
    );

    thread::spawn(move || {
        let res = app().translator.translate(&text, &lang, &cfg);
        post_ui(UiEvent::TranslateResult {
            seq,
            source: text,
            target_lang: lang,
            res,
            commit_after,
        });
    });
}

unsafe fn commit_translate_bar() {
    let a = app();
    if a.tr_committing.load(Ordering::SeqCst) {
        return;
    }
    let tr_hwnd = a.tr_hwnd.load(Ordering::Relaxed) as HWND;
    let edit = GetDlgItem(tr_hwnd, ID_TR_EDIT_INPUT);
    let text = get_window_text(edit).trim().to_string();
    if text.is_empty() {
        hide_translate_bar(true);
        return;
    }
    let lang = get_tr_target_lang(tr_hwnd);

    let cached = a.tr_last_cache.lock().ok().and_then(|c| {
        if c.0 == text && c.1 == lang && !c.2.is_empty() {
            Some(c.2.clone())
        } else {
            None
        }
    });

    if let Some(translated) = cached {
        a.tr_committing.store(true, Ordering::SeqCst);
        finish_translate_commit(translated);
    } else {
        a.tr_committing.store(true, Ordering::SeqCst);
        KillTimer(tr_hwnd, TIMER_TRANSLATE_DEBOUNCE);
        a.tr_req_seq.fetch_add(1, Ordering::SeqCst);
        dispatch_translate(tr_hwnd, true);
    }
}

unsafe fn finish_translate_commit(translated: String) {
    let a = app();
    let tr_hwnd = a.tr_hwnd.load(Ordering::Relaxed) as HWND;
    let keep_open = a
        .config
        .lock()
        .map(|c| c.translate_keep_open)
        .unwrap_or(false);
    let target = a.tr_target_hwnd.load(Ordering::Relaxed) as HWND;

    let tr_i18n = tr_hud_i18n(current_ui_lang_code());
    set_window_text(GetDlgItem(tr_hwnd, ID_TR_EDIT_INPUT), "");
    set_tr_hud_text(
        tr_hwnd,
        Some((tr_i18n.placeholder, true)),
        Some(tr_i18n.ready),
        Some(""),
    );
    if let Ok(mut c) = a.tr_last_cache.lock() {
        *c = (String::new(), String::new(), String::new());
    }

    if !keep_open {
        hide_translate_bar(false);
    }

    let target_u = target as usize;
    let tr_u = tr_hwnd as usize;
    thread::spawn(move || {
        let tgt = target_u as HWND;
        if !tgt.is_null() {
            unsafe {
                SetForegroundWindow(tgt);
            }
            thread::sleep(Duration::from_millis(60));
        }

        if translated.chars().count() <= 120 && !translated.contains('\n') {
            send_unicode_text(&translated);
        } else {
            let old = get_clipboard_text();
            set_clipboard_text(&translated);
            thread::sleep(Duration::from_millis(25));
            send_ctrl_combo(VK_V);
            if let Some(o) = old {
                thread::sleep(Duration::from_millis(260));
                set_clipboard_text(&o);
            }
        }

        if keep_open {
            thread::sleep(Duration::from_millis(120));
            unsafe {
                let h = tr_u as HWND;
                SetForegroundWindow(h);
                SetFocus(GetDlgItem(h, ID_TR_EDIT_INPUT));
            }
        }
        app().tr_committing.store(false, Ordering::SeqCst);
    });
}

unsafe fn paint_translate_bar(hwnd: HWND) {
    let a = app();
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc_win = BeginPaint(hwnd, &mut ps);
    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut rc);
    let cw = (rc.right - rc.left).max(1);
    let ch = (rc.bottom - rc.top).max(1);

    let mem_dc = CreateCompatibleDC(hdc_win);
    let bmp = CreateCompatibleBitmap(hdc_win, cw, ch);
    let old_bmp = SelectObject(mem_dc, bmp as HGDIOBJ);

    let s = dpi_scale();
    let pad = sc(14, s);

    // 1. Dark Acrylic rounded surface + 3px emerald top accent stripe + subtle border
    paint_dark_acrylic_hud(mem_dc, &rc);

    let f_small = a.font_small.load(Ordering::Relaxed) as HFONT;
    let f_ui = a.font_ui.load(Ordering::Relaxed) as HFONT;
    let f_bold = a.font_bold.load(Ordering::Relaxed) as HFONT;
    let f_out = a.font_tr_out.load(Ordering::Relaxed) as HFONT;

    let (cur_lang, keep_open) = a
        .config
        .lock()
        .map(|c| (c.translate_target.clone(), c.translate_keep_open))
        .unwrap_or_else(|_| ("en".to_string(), false));

    let ui_lang = current_ui_lang_code();
    let tr_i18n = tr_hud_i18n(ui_lang);

    if let Ok(mut st) = tr_hud().lock() {
        let hover = st.hover_zone;

        // 2. Row 1: Header Pills (Language Selector + Live Status + Keep Toggle + Esc Close)
        let rc_lang = RECT { left: pad, top: sc(12, s), right: pad + sc(142, s), bottom: sc(38, s) };
        let lang_bg = if hover == 1 { rgb(0x38, 0x41, 0x4e) } else { rgb(0x2c, 0x33, 0x3d) };
        draw_gdi_round_box(mem_dc, &rc_lang, sc(13, s), lang_bg, rgb(0x3e, 0x49, 0x57), sc(1, s));
        draw_gdi_text(
            mem_dc,
            &short_lang_pill(&cur_lang, ui_lang),
            &rc_lang,
            f_small,
            rgb(0xef, 0xf1, 0xf5),
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );

        let rc_stat = RECT { left: rc_lang.right + sc(8, s), top: sc(13, s), right: rc_lang.right + sc(144, s), bottom: sc(37, s) };
        draw_gdi_round_box(mem_dc, &rc_stat, sc(12, s), rgb(0x17, 0x35, 0x2e), rgb(0x20, 0x4d, 0x42), sc(1, s));
        draw_gdi_text(
            mem_dc,
            &format!("● {}", st.status),
            &rc_stat,
            f_small,
            rgb(0x6f, 0xfb, 0xbe),
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );

        let rc_close = RECT { left: cw - pad - sc(50, s), top: sc(13, s), right: cw - pad, bottom: sc(37, s) };
        let close_bg = if hover == 3 { rgb(0x3d, 0x46, 0x54) } else { rgb(0x28, 0x2f, 0x39) };
        draw_gdi_round_box(mem_dc, &rc_close, sc(12, s), close_bg, rgb(0x3a, 0x43, 0x50), sc(1, s));
        draw_gdi_text(
            mem_dc,
            "Esc ×",
            &rc_close,
            f_small,
            if hover == 3 { rgb(0xff, 0xff, 0xff) } else { rgb(0x94, 0xa3, 0xb8) },
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );

        let rc_keep = RECT { left: rc_close.left - sc(58, s), top: sc(13, s), right: rc_close.left - sc(8, s), bottom: sc(37, s) };
        let (k_fill, k_bd, k_fg) = if keep_open {
            (rgb(0x10, 0xb9, 0x81), rgb(0x10, 0xb9, 0x81), rgb(0x00, 0x21, 0x13))
        } else if hover == 2 {
            (rgb(0x38, 0x41, 0x4e), rgb(0x4b, 0x57, 0x67), rgb(0xef, 0xf1, 0xf5))
        } else {
            (rgb(0x28, 0x2f, 0x39), rgb(0x3a, 0x43, 0x50), rgb(0x94, 0xa3, 0xb8))
        };
        draw_gdi_round_box(mem_dc, &rc_keep, sc(12, s), k_fill, k_bd, sc(1, s));
        draw_gdi_text(
            mem_dc,
            tr_i18n.keep,
            &rc_keep,
            if keep_open { f_bold } else { f_small },
            k_fg,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );

        // 3. Row 2: Rounded dark frame around borderless EDIT input (y = 46..98)
        let rc_in_box = RECT { left: pad, top: sc(46, s), right: cw - pad, bottom: sc(98, s) };
        draw_gdi_round_box(mem_dc, &rc_in_box, sc(12, s), rgb(0x14, 0x18, 0x1e), rgb(0x33, 0x40, 0x50), sc(1, s));

        // 4. Row 3: Stitch Inner Result Card (y = 106..168)
        let rc_res = RECT { left: pad, top: sc(106, s), right: cw - pad, bottom: sc(168, s) };
        draw_gdi_round_box(mem_dc, &rc_res, sc(12, s), rgb(0x26, 0x2d, 0x36), rgb(0x33, 0x3c, 0x48), sc(1, s));

        let rc_res_lbl = RECT { left: rc_res.left + sc(12, s), top: rc_res.top + sc(5, s), right: rc_res.left + sc(160, s), bottom: rc_res.top + sc(21, s) };
        draw_gdi_text(
            mem_dc,
            tr_i18n.live_lbl,
            &rc_res_lbl,
            f_small,
            if st.is_placeholder { rgb(0x64, 0x74, 0x8b) } else { rgb(0x6f, 0xfb, 0xbe) },
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );
        if !st.latency.is_empty() {
            let rc_lat = RECT { left: rc_res.right - sc(130, s), top: rc_res.top + sc(5, s), right: rc_res.right - sc(12, s), bottom: rc_res.top + sc(21, s) };
            draw_gdi_text(mem_dc, &st.latency, &rc_lat, f_small, rgb(0x8b, 0x98, 0xa8), DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
        }

        let rc_res_txt = RECT {
            left: rc_res.left + sc(12, s),
            top: rc_res.top + sc(22, s),
            right: rc_res.right - sc(12, s),
            bottom: rc_res.bottom - sc(6, s),
        };
        draw_gdi_text(
            mem_dc,
            &st.preview,
            &rc_res_txt,
            if st.is_placeholder { f_ui } else { f_out },
            if st.is_placeholder { rgb(0x7c, 0x89, 0x99) } else { rgb(0x6f, 0xfb, 0xbe) },
            DT_LEFT | DT_WORDBREAK | DT_END_ELLIPSIS | DT_NOPREFIX,
        );

        // 5. Row 4: Stitch Bottom Action Pills (Primary Emerald Commit + Copy + Save to Vocab)
        let bot_top = sc(177, s);
        let bot_bot = sc(206, s);

        let rc_commit = RECT { left: pad, top: bot_top, right: pad + sc(152, s), bottom: bot_bot };
        let c_fill = if hover == 4 { rgb(0x34, 0xd3, 0x99) } else { rgb(0x10, 0xb9, 0x81) };
        draw_gdi_round_box(mem_dc, &rc_commit, sc(10, s), c_fill, c_fill, sc(1, s));
        draw_gdi_text(mem_dc, tr_i18n.commit_btn, &rc_commit, f_bold, rgb(0x00, 0x21, 0x13), DT_CENTER | DT_VCENTER | DT_SINGLELINE);

        let rc_save = RECT { left: cw - pad - sc(108, s), top: bot_top, right: cw - pad, bottom: bot_bot };
        let s_fill = if hover == 6 { rgb(0x1e, 0x4b, 0x40) } else { rgb(0x17, 0x35, 0x2e) };
        draw_gdi_round_box(mem_dc, &rc_save, sc(10, s), s_fill, rgb(0x24, 0x59, 0x4c), sc(1, s));
        draw_gdi_text(mem_dc, &st.save_label, &rc_save, f_small, rgb(0x6f, 0xfb, 0xbe), DT_CENTER | DT_VCENTER | DT_SINGLELINE);

        let rc_copy = RECT { left: rc_save.left - sc(78, s), top: bot_top, right: rc_save.left - sc(8, s), bottom: bot_bot };
        let cp_fill = if hover == 5 { rgb(0x3a, 0x44, 0x52) } else { rgb(0x2c, 0x34, 0x40) };
        draw_gdi_round_box(mem_dc, &rc_copy, sc(10, s), cp_fill, rgb(0x3e, 0x49, 0x57), sc(1, s));
        draw_gdi_text(mem_dc, &st.copy_label, &rc_copy, f_small, rgb(0xe2, 0xe8, 0xf0), DT_CENTER | DT_VCENTER | DT_SINGLELINE);

        st.rc_lang = rc_lang;
        st.rc_keep = rc_keep;
        st.rc_close = rc_close;
        st.rc_commit = rc_commit;
        st.rc_copy = rc_copy;
        st.rc_save = rc_save;
    }

    BitBlt(hdc_win, 0, 0, cw, ch, mem_dc, 0, 0, SRCCOPY);
    SelectObject(mem_dc, old_bmp);
    DeleteObject(bmp as HGDIOBJ);
    DeleteDC(mem_dc);
    EndPaint(hwnd, &ps);
}

unsafe fn show_tr_lang_popup(hwnd: HWND) {
    let a = app();
    let cur = get_tr_target_lang(hwnd);
    let ui_lang = current_ui_lang_code();
    let menu = CreatePopupMenu();
    for (i, (code, label)) in LANGUAGES.iter().enumerate() {
        let display = if ui_lang == "zh" {
            label.strip_prefix("译为 · ").unwrap_or(label)
        } else {
            lang_name_for_ui(code, ui_lang)
        };
        let w = to_wide(display);
        let flags = MF_STRING | if *code == cur { MF_CHECKED } else { 0 };
        AppendMenuW(menu, flags, i + 1, w.as_ptr());
    }
    let mut pt = POINT { x: 0, y: 0 };
    if let Ok(st) = tr_hud().lock() {
        pt.x = st.rc_lang.left;
        pt.y = st.rc_lang.bottom + 4;
    }
    ClientToScreen(hwnd, &mut pt);
    let cmd = TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_NONOTIFY | TPM_RETURNCMD, pt.x, pt.y, 0, hwnd, null()) as usize;
    DestroyMenu(menu);
    if cmd >= 1 {
        if let Some((code, _)) = LANGUAGES.get(cmd - 1) {
            if let Ok(mut cfg) = a.config.lock() {
                cfg.translate_target = (*code).to_string();
                save_config(&cfg);
            }
            if let Ok(mut c) = a.tr_last_cache.lock() {
                c.2.clear();
            }
            InvalidateRect(hwnd, null(), 0);
            schedule_tr_debounce(hwnd, 50);
        }
    }
    SetFocus(GetDlgItem(hwnd, ID_TR_EDIT_INPUT));
}

unsafe extern "system" fn translate_bar_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let a = app();
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            paint_translate_bar(hwnd);
            return 0;
        }
        WM_MOUSEMOVE => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let mut changed = false;
            if let Ok(mut st) = tr_hud().lock() {
                let z = if tr_pt_in(&st.rc_lang, x, y) {
                    1
                } else if tr_pt_in(&st.rc_keep, x, y) {
                    2
                } else if tr_pt_in(&st.rc_close, x, y) {
                    3
                } else if tr_pt_in(&st.rc_commit, x, y) {
                    4
                } else if tr_pt_in(&st.rc_copy, x, y) {
                    5
                } else if tr_pt_in(&st.rc_save, x, y) {
                    6
                } else {
                    0
                };
                if z != st.hover_zone {
                    st.hover_zone = z;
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
            let zone = tr_hud()
                .lock()
                .map(|st| {
                    if tr_pt_in(&st.rc_lang, x, y) { 1 }
                    else if tr_pt_in(&st.rc_keep, x, y) { 2 }
                    else if tr_pt_in(&st.rc_close, x, y) { 3 }
                    else if tr_pt_in(&st.rc_commit, x, y) { 4 }
                    else if tr_pt_in(&st.rc_copy, x, y) { 5 }
                    else if tr_pt_in(&st.rc_save, x, y) { 6 }
                    else { 0 }
                })
                .unwrap_or(0);
            match zone {
                1 => show_tr_lang_popup(hwnd),
                2 => {
                    if let Ok(mut cfg) = a.config.lock() {
                        cfg.translate_keep_open = !cfg.translate_keep_open;
                        save_config(&cfg);
                    }
                    InvalidateRect(hwnd, null(), 0);
                    SetFocus(GetDlgItem(hwnd, ID_TR_EDIT_INPUT));
                }
                3 => hide_translate_bar(true),
                4 => commit_translate_bar(),
                5 => {
                    let text_to_copy = a.tr_last_cache.lock().map(|c| c.2.clone()).unwrap_or_default();
                    if !text_to_copy.is_empty() {
                        set_clipboard_text(&text_to_copy);
                        let tr_i18n = tr_hud_i18n(current_ui_lang_code());
                        if let Ok(mut st) = tr_hud().lock() {
                            st.copy_label = tr_i18n.copied_btn.to_string();
                        }
                        InvalidateRect(hwnd, null(), 0);
                    }
                    SetFocus(GetDlgItem(hwnd, ID_TR_EDIT_INPUT));
                }
                6 => {
                    let (src, trans) = a
                        .tr_last_cache
                        .lock()
                        .map(|c| (c.0.clone(), c.2.clone()))
                        .unwrap_or_default();
                    if !trans.is_empty() {
                        let kind = guess_card_kind(&trans);
                        let target_deck = a
                            .config
                            .lock()
                            .map(|c| normalize_deck(&c.default_save_deck))
                            .unwrap_or_else(|_| DEFAULT_DECK.to_string());
                        let _ = upsert_card_in_deck(kind, &trans, &src, "", "", "", "Translate HUD", &target_deck);
                        let tr_i18n = tr_hud_i18n(current_ui_lang_code());
                        if let Ok(mut st) = tr_hud().lock() {
                            st.save_label = tr_i18n.saved_btn.to_string();
                        }
                        InvalidateRect(hwnd, null(), 0);
                    }
                    SetFocus(GetDlgItem(hwnd, ID_TR_EDIT_INPUT));
                }
                _ => {
                    ReleaseCapture();
                    SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
                }
            }
            return 0;
        }
        WM_CTLCOLOREDIT => {
            let hdc = wparam as HDC;
            SetTextColor(hdc, rgb(239, 241, 245));
            SetBkColor(hdc, rgb(20, 24, 30));
            return a.brush_dark_input.load(Ordering::Relaxed) as isize;
        }
        WM_TIMER => {
            if wparam == TIMER_TRANSLATE_DEBOUNCE {
                KillTimer(hwnd, TIMER_TRANSLATE_DEBOUNCE);
                dispatch_translate(hwnd, false);
            }
            return 0;
        }
        WM_COMMAND => {
            let id = (wparam & 0xFFFF) as i32;
            let code = ((wparam >> 16) & 0xFFFF) as u32;
            if id == ID_TR_EDIT_INPUT && code == EN_CHANGE {
                let text = get_window_text(GetDlgItem(hwnd, ID_TR_EDIT_INPUT));
                let trimmed = text.trim();
                if trimmed.is_empty() {
                    KillTimer(hwnd, TIMER_TRANSLATE_DEBOUNCE);
                    a.tr_req_seq.fetch_add(1, Ordering::SeqCst);
                    let tr_i18n = tr_hud_i18n(current_ui_lang_code());
                    set_tr_hud_text(
                        hwnd,
                        Some((tr_i18n.placeholder, true)),
                        Some(tr_i18n.ready),
                        Some(""),
                    );
                } else {
                    let delay = trimmed
                        .chars()
                        .last()
                        .map(|c| if "。？！.!?，".contains(c) { 200 } else { 400 })
                        .unwrap_or(400);
                    schedule_tr_debounce(hwnd, delay);
                }
            }
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe fn create_translate_bar(hinst: HINSTANCE) -> HWND {
    let cls = to_wide("HarperWinTranslateBar");
    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW | CS_DROPSHADOW,
        lpfnWndProc: Some(translate_bar_wndproc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: null_mut(),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hbrBackground: null_mut(),
        lpszMenuName: null(),
        lpszClassName: cls.as_ptr(),
    };
    RegisterClassW(&wc);

    let s = dpi_scale();
    let w = sc(540, s);
    let h = sc(218, s);
    let hwnd = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        cls.as_ptr(),
        to_wide("StudyPop 输入翻译").as_ptr(),
        WS_POPUP,
        100,
        100,
        w,
        h,
        null_mut(),
        null_mut(),
        hinst,
        null(),
    );
    apply_round_window(hwnd, w, h, sc(20, s));

    let a = app();
    let f_in = a.font_tr_in.load(Ordering::Relaxed) as HFONT;

    // Single borderless EDIT box nestled inside our painted rounded dark input box (y = 46..98)
    let edit = CreateWindowExW(
        0,
        to_wide("EDIT").as_ptr(),
        to_wide("").as_ptr(),
        WS_CHILD | WS_VISIBLE | ES_MULTILINE as u32 | ES_AUTOVSCROLL as u32 | ES_WANTRETURN as u32,
        sc(24, s),
        sc(54, s),
        sc(492, s),
        sc(38, s),
        hwnd,
        ID_TR_EDIT_INPUT as HMENU,
        hinst,
        null(),
    );
    set_font(edit, f_in);
    let orig_proc = SetWindowLongPtrW(edit, GWLP_WNDPROC, tr_edit_subclass_proc as *const () as usize as isize);
    a.tr_orig_edit_proc.store(orig_proc as u64, Ordering::Relaxed);

    hwnd
}

// ---------------------------------------------------------------------------
// Toast Notification & Grammarly Suggestion Bubble (Non-Focus-Stealing)
// ---------------------------------------------------------------------------
unsafe extern "system" fn toast_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let a = app();
    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            paint_dark_acrylic_hud(hdc, &rc);
            EndPaint(hwnd, &ps);
            return 0;
        }
        WM_CTLCOLORSTATIC => {
            let hdc = wparam as HDC;
            SetBkMode(hdc, TRANSPARENT as i32);
            let id = GetDlgCtrlID(lparam as HWND);
            if id == 1 {
                SetTextColor(hdc, rgb(111, 251, 190));
            } else {
                SetTextColor(hdc, rgb(226, 232, 240));
            }
            return a.brush_dark_card.load(Ordering::Relaxed) as isize;
        }
        WM_LBUTTONDOWN => {
            KillTimer(hwnd, TIMER_TOAST_HIDE);
            ShowWindow(hwnd, SW_HIDE);
            return 0;
        }
        WM_TIMER => {
            if wparam == TIMER_TOAST_HIDE {
                KillTimer(hwnd, TIMER_TOAST_HIDE);
                ShowWindow(hwnd, SW_HIDE);
            }
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe fn create_toast_window(hinst: HINSTANCE) -> HWND {
    let cls = to_wide("HarperWinToast");
    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(toast_wndproc),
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
    let w = sc(380, s);
    let h = sc(108, s);
    let hwnd = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        cls.as_ptr(),
        null(),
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
    apply_round_window(hwnd, w, h, sc(16, s));

    let a = app();
    let title = CreateWindowExW(
        0,
        to_wide("STATIC").as_ptr(),
        to_wide("").as_ptr(),
        WS_CHILD | WS_VISIBLE | SS_LEFT,
        sc(14, s),
        sc(10, s),
        sc(352, s),
        sc(22, s),
        hwnd,
        1 as HMENU,
        hinst,
        null(),
    );
    set_font(title, a.font_bold.load(Ordering::Relaxed) as HFONT);

    let body = CreateWindowExW(
        0,
        to_wide("STATIC").as_ptr(),
        to_wide("").as_ptr(),
        WS_CHILD | WS_VISIBLE | SS_LEFT,
        sc(14, s),
        sc(36, s),
        sc(352, s),
        sc(64, s),
        hwnd,
        2 as HMENU,
        hinst,
        null(),
    );
    set_font(body, a.font_ui.load(Ordering::Relaxed) as HFONT);

    hwnd
}

unsafe fn show_toast(title: &str, body: &str, duration_ms: u32) {
    let a = app();
    if !a.config.lock().map(|c| c.show_toast).unwrap_or(true) {
        return;
    }
    let hwnd = a.toast_hwnd.load(Ordering::Relaxed) as HWND;
    if hwnd.is_null() {
        return;
    }
    set_window_text(GetDlgItem(hwnd, 1), title);
    set_window_text(GetDlgItem(hwnd, 2), body);

    let s = dpi_scale();
    let w = sc(380, s);
    let h = sc(108, s);
    let sw = GetSystemMetrics(SM_CXSCREEN);
    let sh = GetSystemMetrics(SM_CYSCREEN);
    SetWindowPos(
        hwnd,
        HWND_TOPMOST,
        sw - w - sc(20, s),
        sh - h - sc(64, s),
        w,
        h,
        SWP_NOACTIVATE | SWP_SHOWWINDOW,
    );
    InvalidateRect(hwnd, null(), 1);
    SetTimer(hwnd, TIMER_TOAST_HIDE, duration_ms, None);
}

// ---------------------------------------------------------------------------
// Stitch-Style Dark Rounded Proofreading Card (Custom Double-Buffered GDI)
// ---------------------------------------------------------------------------
struct BubbleUiRects {
    hover: i32, // 0=none, 1=close, 2=accept, 3=add_word, 4=speak
    rc_close: RECT,
    rc_accept: RECT,
    rc_add_word: RECT,
    rc_speak: RECT,
}

fn bubble_ui_state() -> &'static Mutex<BubbleUiRects> {
    static ST: OnceLock<Mutex<BubbleUiRects>> = OnceLock::new();
    ST.get_or_init(|| {
        let z = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        Mutex::new(BubbleUiRects {
            hover: 0,
            rc_close: z,
            rc_accept: z,
            rc_add_word: z,
            rc_speak: z,
        })
    })
}

fn pt_in_r(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

fn friendly_error_kind(kind: &str) -> &'static str {
    let kl = kind.to_lowercase();
    if kl.contains("spell") || kl.contains("typo") || kl.contains("拼写") {
        "拼写错误"
    } else if kl.contains("agree") || kl.contains("主谓") {
        "主谓一致"
    } else if kl.contains("punct") || kl.contains("标点") {
        "标点错误"
    } else if kl.contains("cap") || kl.contains("大小写") {
        "大小写"
    } else if kl.contains("style") || kl.contains("enhance") || kl.contains("润色") {
        "表达优化"
    } else if kl.contains("word") || kl.contains("choice") {
        "用词建议"
    } else {
        "语法建议"
    }
}

unsafe fn b_round_rect(hdc: HDC, r: &RECT, rad: i32, fill: u32, border: u32, bw: i32) {
    let br = CreateSolidBrush(fill);
    let pen = CreatePen(PS_SOLID as i32, bw, border);
    let ob = SelectObject(hdc, br as HGDIOBJ);
    let op = SelectObject(hdc, pen as HGDIOBJ);
    RoundRect(hdc, r.left, r.top, r.right, r.bottom, rad, rad);
    SelectObject(hdc, ob);
    SelectObject(hdc, op);
    DeleteObject(br as HGDIOBJ);
    DeleteObject(pen as HGDIOBJ);
}

unsafe fn b_draw_text(hdc: HDC, text: &str, r: &RECT, font: HFONT, color: u32, flags: u32) {
    let mut rc = *r;
    let w = to_wide(text);
    let of = SelectObject(hdc, font as HGDIOBJ);
    SetBkMode(hdc, TRANSPARENT as i32);
    SetTextColor(hdc, color);
    DrawTextW(hdc, w.as_ptr(), (w.len().saturating_sub(1)) as i32, &mut rc, flags);
    SelectObject(hdc, of);
}

unsafe fn b_measure_w(hdc: HDC, text: &str, font: HFONT) -> i32 {
    if text.is_empty() {
        return 0;
    }
    let w = to_wide(text);
    let of = SelectObject(hdc, font as HGDIOBJ);
    let mut sz: SIZE = std::mem::zeroed();
    GetTextExtentPoint32W(hdc, w.as_ptr(), (w.len().saturating_sub(1)) as i32, &mut sz);
    SelectObject(hdc, of);
    sz.cx
}

unsafe fn b_draw_wavy_underline(hdc: HDC, x1: i32, x2: i32, y: i32, color: u32, s: f32) {
    let pen = CreatePen(PS_SOLID as i32, sc(1, s).max(1), color);
    let op = SelectObject(hdc, pen as HGDIOBJ);
    let step = sc(3, s).max(2);
    let amp = sc(2, s).max(1);
    let mut x = x1;
    let mut up = false;
    MoveToEx(hdc, x, y, null_mut());
    while x < x2 {
        x = (x + step).min(x2);
        let yy = if up { y - amp } else { y + amp };
        LineTo(hdc, x, yy);
        up = !up;
    }
    SelectObject(hdc, op);
    DeleteObject(pen as HGDIOBJ);
}

unsafe fn paint_stitch_bubble(hwnd: HWND) {
    let a = app();
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc_win = BeginPaint(hwnd, &mut ps);
    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut rc);
    let cw = (rc.right - rc.left).max(1);
    let ch = (rc.bottom - rc.top).max(1);

    let mem = CreateCompatibleDC(hdc_win);
    let bmp = CreateCompatibleBitmap(hdc_win, cw, ch);
    let obmp = SelectObject(mem, bmp as HGDIOBJ);

    let s = dpi_scale();
    let pad = sc(16, s);

    // 1. Dark frosted card canvas (#0f1419) + crisp outer border (#2a3644)
    let bg = CreateSolidBrush(rgb(0x0f, 0x14, 0x19));
    FillRect(mem, &rc, bg);
    DeleteObject(bg as HGDIOBJ);
    let border_pen = CreatePen(PS_SOLID as i32, sc(1, s), rgb(0x2a, 0x36, 0x44));
    let op = SelectObject(mem, border_pen as HGDIOBJ);
    let ob = SelectObject(mem, GetStockObject(NULL_BRUSH as i32));
    Rectangle(mem, 0, 0, cw, ch);
    SelectObject(mem, op);
    SelectObject(mem, ob);
    DeleteObject(border_pen as HGDIOBJ);

    let f_bold = a.font_bold.load(Ordering::Relaxed) as HFONT;
    let f_ui = a.font_ui.load(Ordering::Relaxed) as HFONT;
    let f_mono = a.font_mono.load(Ordering::Relaxed) as HFONT;
    let f_small = a.font_small.load(Ordering::Relaxed) as HFONT;

    let sug = a.pending_sug.lock().ok().and_then(|p| p.clone());
    let hover = bubble_ui_state().lock().map(|u| u.hover).unwrap_or(0);

    // Header bar
    let dot_sz = sc(8, s);
    let dot_r = RECT {
        left: pad,
        top: sc(18, s),
        right: pad + dot_sz,
        bottom: sc(18, s) + dot_sz,
    };
    b_round_rect(mem, &dot_r, dot_sz, rgb(0x10, 0xb9, 0x81), rgb(0x10, 0xb9, 0x81), 1);

    let rc_close = RECT {
        left: cw - pad - sc(26, s),
        top: sc(10, s),
        right: cw - pad,
        bottom: sc(36, s),
    };
    if hover == 1 {
        b_round_rect(mem, &rc_close, sc(8, s), rgb(0x24, 0x2f, 0x3b), rgb(0x36, 0x45, 0x56), 1);
    }
    b_draw_text(
        mem,
        "×",
        &rc_close,
        f_bold,
        if hover == 1 { rgb(0xef, 0xf1, 0xf5) } else { rgb(0x8b, 0x98, 0xa8) },
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );

    let mut rc_accept = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let mut rc_add_word = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let mut rc_speak = RECT { left: 0, top: 0, right: 0, bottom: 0 };

    if let Some(sug) = sug {
        let rc_hdr = RECT {
            left: dot_r.right + sc(8, s),
            top: sc(10, s),
            right: cw - sc(180, s),
            bottom: sc(34, s),
        };
        b_draw_text(
            mem,
            "StudyPop 智能纠错",
            &rc_hdr,
            f_bold,
            rgb(0xef, 0xf1, 0xf5),
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );

        let meta_txt = format!("{} · {:.1} ms", sug.engine_label, sug.elapsed_ms);
        let rc_meta = RECT {
            left: cw - sc(220, s),
            top: sc(11, s),
            right: rc_close.left - sc(8, s),
            bottom: sc(34, s),
        };
        b_draw_text(
            mem,
            &meta_txt,
            &rc_meta,
            f_small,
            rgb(0x8b, 0x98, 0xa8),
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );

        let first_chg = sug.changes.first();
        let err_from = first_chg.map(|c| c.from.as_str()).unwrap_or("");
        let err_to = first_chg.map(|c| c.to.as_str()).unwrap_or("");
        let err_kind = first_chg.map(|c| friendly_error_kind(&c.kind)).unwrap_or("语法建议");

        // Box 1: Original sentence context with crimson pill + red wavy underline (Stitch style)
        let rc_orig_box = RECT {
            left: pad,
            top: sc(42, s),
            right: cw - pad,
            bottom: sc(90, s),
        };
        b_round_rect(mem, &rc_orig_box, sc(12, s), rgb(0x17, 0x1e, 0x26), rgb(0x2a, 0x36, 0x44), 1);

        let orig_one_line = sug.original.replace(['\r', '\n'], " ");
        let inner_l = rc_orig_box.left + sc(12, s);
        let inner_r = rc_orig_box.right - sc(12, s);
        let line_top = rc_orig_box.top + sc(10, s);
        let line_bot = rc_orig_box.bottom - sc(10, s);

        if !err_from.is_empty() {
            if let Some(byte_pos) = orig_one_line.find(err_from) {
                let raw_pre = &orig_one_line[..byte_pos];
                let raw_suf = &orig_one_line[byte_pos + err_from.len()..];
                // Keep a clean readable window around the error word
                let pre_chars: Vec<char> = raw_pre.chars().collect();
                let pre_display: String = if pre_chars.len() > 22 {
                    format!("…{}", pre_chars[pre_chars.len() - 20..].iter().collect::<String>())
                } else {
                    raw_pre.to_string()
                };
                let mut x = inner_l;
                if !pre_display.is_empty() {
                    let pw = b_measure_w(mem, &pre_display, f_ui).min((inner_r - x) / 2);
                    let rp = RECT { left: x, top: line_top, right: x + pw, bottom: line_bot };
                    b_draw_text(mem, &pre_display, &rp, f_ui, rgb(0xcb, 0xd5, 0xe1), DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
                    x += pw + sc(3, s);
                }
                let ew = b_measure_w(mem, err_from, f_mono).min((inner_r - x - sc(16, s)).max(sc(40, s)));
                let pill_pad = sc(6, s);
                let pill_r = RECT {
                    left: x,
                    top: rc_orig_box.top + sc(8, s),
                    right: (x + ew + pill_pad * 2).min(inner_r),
                    bottom: rc_orig_box.bottom - sc(8, s),
                };
                b_round_rect(mem, &pill_r, sc(7, s), rgb(0x3b, 0x1d, 0x24), rgb(0x7f, 0x1d, 0x1d), 1);
                let err_txt_r = RECT {
                    left: pill_r.left + pill_pad,
                    top: pill_r.top,
                    right: pill_r.right - pill_pad,
                    bottom: pill_r.bottom - sc(3, s),
                };
                b_draw_text(mem, err_from, &err_txt_r, f_mono, rgb(0xfc, 0xa5, 0xa5), DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
                b_draw_wavy_underline(
                    mem,
                    pill_r.left + sc(4, s),
                    pill_r.right - sc(4, s),
                    pill_r.bottom - sc(4, s),
                    rgb(0xf8, 0x71, 0x71),
                    s,
                );
                x = pill_r.right + sc(5, s);
                if x < inner_r && !raw_suf.is_empty() {
                    let rs = RECT { left: x, top: line_top, right: inner_r, bottom: line_bot };
                    b_draw_text(mem, raw_suf, &rs, f_ui, rgb(0xcb, 0xd5, 0xe1), DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
                }
            } else {
                let r_all = RECT { left: inner_l, top: line_top, right: inner_r, bottom: line_bot };
                b_draw_text(mem, &orig_one_line, &r_all, f_ui, rgb(0xcb, 0xd5, 0xe1), DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
            }
        }

        // Row 2: Error Category Pill + "from -> to" + count badge
        let row2_top = sc(100, s);
        let row2_bot = sc(126, s);
        let badge_w = b_measure_w(mem, err_kind, f_small) + sc(18, s);
        let rc_badge = RECT {
            left: pad,
            top: row2_top,
            right: pad + badge_w,
            bottom: row2_bot,
        };
        b_round_rect(mem, &rc_badge, sc(7, s), rgb(0x3b, 0x1d, 0x24), rgb(0x7f, 0x1d, 0x1d), 1);
        b_draw_text(mem, err_kind, &rc_badge, f_small, rgb(0xfc, 0xa5, 0xa5), DT_CENTER | DT_VCENTER | DT_SINGLELINE);

        let mut dx = rc_badge.right + sc(10, s);
        let cnt_reserve = if sug.changes.len() > 1 { sc(76, s) } else { 0 };
        let diff_max_r = cw - pad - cnt_reserve;
        if !err_from.is_empty() {
            let fw = b_measure_w(mem, err_from, f_mono).min((diff_max_r - dx) / 2);
            let rf = RECT { left: dx, top: row2_top, right: dx + fw, bottom: row2_bot };
            b_draw_text(mem, err_from, &rf, f_mono, rgb(0x94, 0xa3, 0xb8), DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
            dx += fw + sc(6, s);
            let arrow = "→";
            let aw = b_measure_w(mem, arrow, f_ui);
            let ra = RECT { left: dx, top: row2_top, right: dx + aw, bottom: row2_bot };
            b_draw_text(mem, arrow, &ra, f_ui, rgb(0x64, 0x74, 0x8b), DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            dx += aw + sc(6, s);
            let rt = RECT { left: dx, top: row2_top, right: diff_max_r, bottom: row2_bot };
            b_draw_text(mem, err_to, &rt, f_mono, rgb(0x34, 0xd3, 0x99), DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
        }
        if sug.changes.len() > 1 {
            let more_txt = format!("共 {} 处", sug.changes.len());
            let rc_more = RECT {
                left: cw - pad - sc(68, s),
                top: row2_top,
                right: cw - pad,
                bottom: row2_bot,
            };
            b_round_rect(mem, &rc_more, sc(8, s), rgb(0x0d, 0x33, 0x28), rgb(0x05, 0x96, 0x69), 1);
            b_draw_text(mem, &more_txt, &rc_more, f_small, rgb(0x6e, 0xe7, 0xb7), DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        }

        // Box 2: Embedded Corrected Sentence Preview Card (Stitch style)
        let rc_prev = RECT {
            left: pad,
            top: sc(134, s),
            right: cw - pad,
            bottom: sc(206, s),
        };
        b_round_rect(mem, &rc_prev, sc(12, s), rgb(0x1d, 0x26, 0x30), rgb(0x2a, 0x36, 0x44), 1);

        let rc_plbl = RECT {
            left: rc_prev.left + sc(12, s),
            top: rc_prev.top + sc(7, s),
            right: rc_prev.right - sc(12, s),
            bottom: rc_prev.top + sc(25, s),
        };
        b_draw_text(
            mem,
            "✦ 修正后建议预览：",
            &rc_plbl,
            f_small,
            rgb(0x34, 0xd3, 0x99),
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );

        let fixed_clean = sug.fixed.replace(['\r', '\n'], " ");
        let fixed_quoted = format!("“{}”", fixed_clean);
        let rc_pbody = RECT {
            left: rc_prev.left + sc(12, s),
            top: rc_prev.top + sc(27, s),
            right: rc_prev.right - sc(12, s),
            bottom: rc_prev.bottom - sc(8, s),
        };
        b_draw_text(
            mem,
            &fixed_quoted,
            &rc_pbody,
            f_ui,
            rgb(0xef, 0xf1, 0xf5),
            DT_LEFT | DT_TOP | DT_WORDBREAK | DT_END_ELLIPSIS | DT_NOPREFIX,
        );

        // Bottom Action Bar: [✓ 采纳纠错 (F2)]  [+ 加词 '...' 到单词本]      [🔊]
        let btn_top = sc(218, s);
        let btn_bot = sc(254, s);

        rc_accept = RECT {
            left: pad,
            top: btn_top,
            right: pad + sc(142, s),
            bottom: btn_bot,
        };
        let acc_fill = if hover == 2 { rgb(0x05, 0x96, 0x69) } else { rgb(0x10, 0xb9, 0x81) };
        b_round_rect(mem, &rc_accept, sc(10, s), acc_fill, acc_fill, 1);
        b_draw_text(
            mem,
            "✓ 采纳纠错 (F2)",
            &rc_accept,
            f_bold,
            rgb(0xff, 0xff, 0xff),
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );

        rc_speak = RECT {
            left: cw - pad - sc(38, s),
            top: btn_top,
            right: cw - pad,
            bottom: btn_bot,
        };
        let spk_fill = if hover == 4 { rgb(0x0d, 0x33, 0x28) } else { rgb(0x1d, 0x26, 0x30) };
        let spk_bdr = if hover == 4 { rgb(0x10, 0xb9, 0x81) } else { rgb(0x2a, 0x36, 0x44) };
        b_round_rect(mem, &rc_speak, sc(10, s), spk_fill, spk_bdr, 1);
        b_draw_text(
            mem,
            "🔊",
            &rc_speak,
            f_ui,
            rgb(0xef, 0xf1, 0xf5),
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );

        let add_word_short: String = if !err_to.is_empty() {
            let trimmed: String = err_to.chars().take(14).collect();
            if err_to.chars().count() > 14 {
                format!("+ 加词 '{}…' 到单词本", trimmed)
            } else {
                format!("+ 加词 '{}' 到单词本", trimmed)
            }
        } else {
            "+ 加入单词本".to_string()
        };
        rc_add_word = RECT {
            left: rc_accept.right + sc(10, s),
            top: btn_top,
            right: (rc_speak.left - sc(10, s)).min(rc_accept.right + sc(230, s)),
            bottom: btn_bot,
        };
        let add_fill = if hover == 3 { rgb(0x24, 0x2f, 0x3b) } else { rgb(0x1d, 0x26, 0x30) };
        let add_bdr = if hover == 3 { rgb(0x34, 0xd3, 0x99) } else { rgb(0x2a, 0x36, 0x44) };
        b_round_rect(mem, &rc_add_word, sc(10, s), add_fill, add_bdr, 1);
        b_draw_text(
            mem,
            &add_word_short,
            &rc_add_word,
            f_small,
            rgb(0xcb, 0xd5, 0xe1),
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
    }

    if let Ok(mut u) = bubble_ui_state().lock() {
        u.rc_close = rc_close;
        u.rc_accept = rc_accept;
        u.rc_add_word = rc_add_word;
        u.rc_speak = rc_speak;
    }

    BitBlt(hdc_win, 0, 0, cw, ch, mem, 0, 0, SRCCOPY);
    SelectObject(mem, obmp);
    DeleteObject(bmp as HGDIOBJ);
    DeleteDC(mem);
    EndPaint(hwnd, &ps);
}

unsafe extern "system" fn bubble_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let a = app();
    match msg {
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as isize,
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            paint_stitch_bubble(hwnd);
            return 0;
        }
        WM_MOUSEMOVE => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let mut changed = false;
            if let Ok(mut u) = bubble_ui_state().lock() {
                let z = if pt_in_r(&u.rc_close, x, y) {
                    1
                } else if pt_in_r(&u.rc_accept, x, y) {
                    2
                } else if pt_in_r(&u.rc_add_word, x, y) {
                    3
                } else if pt_in_r(&u.rc_speak, x, y) {
                    4
                } else {
                    0
                };
                if z != u.hover {
                    u.hover = z;
                    changed = true;
                }
            }
            // Keep card alive while user hovers over it
            SetTimer(hwnd, TIMER_BUBBLE_HIDE, 18000, None);
            if changed {
                InvalidateRect(hwnd, null(), 0);
            }
            return 0;
        }
        WM_LBUTTONUP => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let action = bubble_ui_state()
                .lock()
                .map(|u| {
                    if pt_in_r(&u.rc_close, x, y) {
                        1
                    } else if pt_in_r(&u.rc_accept, x, y) {
                        2
                    } else if pt_in_r(&u.rc_add_word, x, y) {
                        3
                    } else if pt_in_r(&u.rc_speak, x, y) {
                        4
                    } else {
                        0
                    }
                })
                .unwrap_or(0);
            match action {
                1 => {
                    KillTimer(hwnd, TIMER_BUBBLE_HIDE);
                    ShowWindow(hwnd, SW_HIDE);
                    if let Ok(mut p) = a.pending_sug.lock() {
                        *p = None;
                    }
                }
                2 => {
                    KillTimer(hwnd, TIMER_BUBBLE_HIDE);
                    ShowWindow(hwnd, SW_HIDE);
                    thread::spawn(accept_pending_suggestion);
                }
                3 => {
                    save_bubble_word_to_vocab();
                }
                4 => {
                    if let Some(sug) = a.pending_sug.lock().ok().and_then(|p| p.clone()) {
                        review_popup::speak_text_with_lang(sug.fixed, sug.lang_code);
                    }
                }
                _ => {}
            }
            return 0;
        }
        WM_TIMER => {
            if wparam == TIMER_BUBBLE_HIDE {
                KillTimer(hwnd, TIMER_BUBBLE_HIDE);
                ShowWindow(hwnd, SW_HIDE);
            }
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe fn create_bubble_window(hinst: HINSTANCE) -> HWND {
    let cls = to_wide("HarperWinStitchBubble");
    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW | CS_DROPSHADOW,
        lpfnWndProc: Some(bubble_wndproc),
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
    let w = sc(480, s);
    let h = sc(268, s);
    let hwnd = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        cls.as_ptr(),
        null(),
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
    review_popup::enable_win11_rounded_corners(hwnd);
    hwnd
}

unsafe fn show_bubble() {
    let a = app();
    let toast = a.toast_hwnd.load(Ordering::Relaxed) as HWND;
    if !toast.is_null() {
        ShowWindow(toast, SW_HIDE);
    }
    let hwnd = a.bubble_hwnd.load(Ordering::Relaxed) as HWND;
    if hwnd.is_null() {
        return;
    }
    let anchor = a
        .pending_sug
        .lock()
        .ok()
        .and_then(|p| p.as_ref().map(|s| s.anchor))
        .unwrap_or((0, 0, 0));
    if let Ok(mut u) = bubble_ui_state().lock() {
        u.hover = 0;
    }

    let s = dpi_scale();
    let w = sc(480, s);
    let h = sc(268, s);
    let mut work: RECT = std::mem::zeroed();
    if SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut RECT as *mut std::ffi::c_void, 0) == 0 {
        work = RECT {
            left: 0,
            top: 0,
            right: GetSystemMetrics(SM_CXSCREEN),
            bottom: GetSystemMetrics(SM_CYSCREEN) - sc(48, s),
        };
    }

    let (ax, ay_top, ay_bot) = anchor;
    let margin = sc(14, s);
    let (px, py) = if ax > 0 || ay_bot > 0 {
        let x = (ax - sc(24, s)).clamp(work.left + margin, (work.right - w - margin).max(work.left + margin));
        let y = if ay_bot + sc(10, s) + h <= work.bottom - margin {
            ay_bot + sc(10, s)
        } else if ay_top - sc(10, s) - h >= work.top + margin {
            ay_top - sc(10, s) - h
        } else {
            (work.bottom - h - margin).max(work.top + margin)
        };
        (x, y)
    } else {
        (
            (work.right - w - sc(20, s)).max(work.left + margin),
            (work.bottom - h - sc(20, s)).max(work.top + margin),
        )
    };

    SetWindowPos(
        hwnd,
        HWND_TOPMOST,
        px,
        py,
        w,
        h,
        SWP_NOACTIVATE | SWP_SHOWWINDOW,
    );
    InvalidateRect(hwnd, null(), 0);
    SetTimer(hwnd, TIMER_BUBBLE_HIDE, 18000, None);
}

// ---------------------------------------------------------------------------
// Settings Dialogs (Translate Engine + Add Custom Words)
// ---------------------------------------------------------------------------
unsafe extern "system" fn settings_dlg_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let a = app();
    match msg {
        WM_CTLCOLORSTATIC => {
            let hdc = wparam as HDC;
            SetBkMode(hdc, TRANSPARENT as i32);
            SetTextColor(hdc, rgb(15, 23, 42));
            return a.brush_light_bg.load(Ordering::Relaxed) as isize;
        }
        WM_COMMAND => {
            let id = (wparam & 0xFFFF) as i32;
            if id == ID_SET_BTN_SAVE {
                let use_llm = SendMessageW(GetDlgItem(hwnd, ID_SET_RADIO_LLM), BM_GETCHECK, 0, 0)
                    == BST_CHECKED as isize;
                let url = get_window_text(GetDlgItem(hwnd, ID_SET_EDIT_URL));
                let key = get_window_text(GetDlgItem(hwnd, ID_SET_EDIT_KEY));
                let model = get_window_text(GetDlgItem(hwnd, ID_SET_EDIT_MODEL));
                if let Ok(mut cfg) = a.config.lock() {
                    cfg.translate_provider = if use_llm {
                        "openai".to_string()
                    } else {
                        "auto".to_string()
                    };
                    cfg.llm_base_url = url.trim().to_string();
                    cfg.llm_api_key = key.trim().to_string();
                    cfg.llm_model = if model.trim().is_empty() {
                        "deepseek-chat".to_string()
                    } else {
                        model.trim().to_string()
                    };
                    save_config(&cfg);
                }
                a.translator.clear_cache();
                show_toast("翻译设置已保存", "配置已立即生效。", 2400);
                DestroyWindow(hwnd);
                return 0;
            } else if id == ID_SET_BTN_CANCEL {
                DestroyWindow(hwnd);
                return 0;
            }
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe fn open_translate_settings_dialog(parent: HWND) {
    let hinst = GetModuleHandleW(null());
    let cls = to_wide("HarperWinTrSettingsDlg");
    let a = app();
    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(settings_dlg_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: a.icon.load(Ordering::Relaxed) as HICON,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hbrBackground: a.brush_light_bg.load(Ordering::Relaxed) as HBRUSH,
        lpszMenuName: null(),
        lpszClassName: cls.as_ptr(),
    };
    RegisterClassW(&wc);

    let s = dpi_scale();
    let w = sc(480, s);
    let h = sc(350, s);
    let sw = GetSystemMetrics(SM_CXSCREEN);
    let sh = GetSystemMetrics(SM_CYSCREEN);
    let dlg = CreateWindowExW(
        WS_EX_DLGMODALFRAME,
        cls.as_ptr(),
        to_wide("输入翻译引擎设置").as_ptr(),
        WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
        (sw - w) / 2,
        (sh - h) / 2,
        w,
        h,
        parent,
        null_mut(),
        hinst,
        null(),
    );

    let f_ui = a.font_ui.load(Ordering::Relaxed) as HFONT;
    let f_bold = a.font_bold.load(Ordering::Relaxed) as HFONT;
    let f_mono = a.font_mono.load(Ordering::Relaxed) as HFONT;
    let cfg = a.config.lock().map(|c| c.clone()).unwrap_or_default();

    let lbl = CreateWindowExW(
        0, to_wide("STATIC").as_ptr(), to_wide("选择翻译引擎：").as_ptr(),
        WS_CHILD | WS_VISIBLE, sc(18, s), sc(14, s), sc(420, s), sc(22, s),
        dlg, null_mut(), hinst, null(),
    );
    set_font(lbl, f_bold);

    let r1 = CreateWindowExW(
        0, to_wide("BUTTON").as_ptr(), to_wide("免费极速翻译（Google Keep-Alive，免配置）").as_ptr(),
        WS_CHILD | WS_VISIBLE | BS_AUTORADIOBUTTON as u32 | WS_GROUP,
        sc(18, s), sc(40, s), sc(430, s), sc(24, s),
        dlg, ID_SET_RADIO_AUTO as HMENU, hinst, null(),
    );
    set_font(r1, f_ui);

    let r2 = CreateWindowExW(
        0, to_wide("BUTTON").as_ptr(), to_wide("自定义大模型 API（DeepSeek / OpenAI / 本地 Ollama）").as_ptr(),
        WS_CHILD | WS_VISIBLE | BS_AUTORADIOBUTTON as u32,
        sc(18, s), sc(68, s), sc(430, s), sc(24, s),
        dlg, ID_SET_RADIO_LLM as HMENU, hinst, null(),
    );
    set_font(r2, f_ui);
    if cfg.translate_provider == "openai" {
        SendMessageW(r2, BM_SETCHECK, BST_CHECKED as usize, 0);
    } else {
        SendMessageW(r1, BM_SETCHECK, BST_CHECKED as usize, 0);
    }

    let make_row = |y: i32, label: &str, val: &str, id: i32, password: bool| {
        let l = CreateWindowExW(
            0, to_wide("STATIC").as_ptr(), to_wide(label).as_ptr(),
            WS_CHILD | WS_VISIBLE, sc(18, s), sc(y, s), sc(430, s), sc(20, s),
            dlg, null_mut(), hinst, null(),
        );
        set_font(l, f_ui);
        let style = WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL as u32
            | if password { ES_PASSWORD as u32 } else { 0 };
        let e = CreateWindowExW(
            WS_EX_CLIENTEDGE, to_wide("EDIT").as_ptr(), to_wide(val).as_ptr(),
            style, sc(18, s), sc(y + 22, s), sc(430, s), sc(28, s),
            dlg, id as HMENU, hinst, null(),
        );
        set_font(e, f_mono);
    };

    make_row(104, "API Base URL（如 https://api.deepseek.com/v1）：", &cfg.llm_base_url, ID_SET_EDIT_URL, false);
    make_row(162, "API Key（本地 Ollama 可留空）：", &cfg.llm_api_key, ID_SET_EDIT_KEY, true);
    make_row(220, "模型名称（如 deepseek-chat / gpt-4o-mini）：", &cfg.llm_model, ID_SET_EDIT_MODEL, false);

    let btn_save = CreateWindowExW(
        0, to_wide("BUTTON").as_ptr(), to_wide("保存设置").as_ptr(),
        WS_CHILD | WS_VISIBLE | BS_DEFPUSHBUTTON as u32,
        sc(256, s), sc(280, s), sc(92, s), sc(32, s),
        dlg, ID_SET_BTN_SAVE as HMENU, hinst, null(),
    );
    set_font(btn_save, f_bold);

    let btn_cancel = CreateWindowExW(
        0, to_wide("BUTTON").as_ptr(), to_wide("取消").as_ptr(),
        WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32,
        sc(358, s), sc(280, s), sc(90, s), sc(32, s),
        dlg, ID_SET_BTN_CANCEL as HMENU, hinst, null(),
    );
    set_font(btn_cancel, f_ui);
}

unsafe extern "system" fn add_word_dlg_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let a = app();
    match msg {
        WM_CTLCOLORSTATIC => {
            let hdc = wparam as HDC;
            SetBkMode(hdc, TRANSPARENT as i32);
            SetTextColor(hdc, rgb(15, 23, 42));
            return a.brush_light_bg.load(Ordering::Relaxed) as isize;
        }
        WM_COMMAND => {
            let id = (wparam & 0xFFFF) as i32;
            if id == ID_WORD_SAVE {
                let raw = get_window_text(GetDlgItem(hwnd, ID_WORD_EDIT));
                let words: Vec<String> = raw
                    .split_whitespace()
                    .map(|w| w.to_string())
                    .collect();
                if !words.is_empty() {
                    if let Ok(mut eng) = a.grammar.lock() {
                        eng.add_words(&words);
                    }
                    save_user_words(&words);
                    show_toast("词典已更新", &format!("已添加 {} 个单词到自定义词典", words.len()), 2500);
                }
                DestroyWindow(hwnd);
                return 0;
            } else if id == ID_WORD_CANCEL {
                DestroyWindow(hwnd);
                return 0;
            }
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe fn open_add_words_dialog(parent: HWND) {
    let hinst = GetModuleHandleW(null());
    let cls = to_wide("HarperWinAddWordsDlg");
    let a = app();
    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(add_word_dlg_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: a.icon.load(Ordering::Relaxed) as HICON,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hbrBackground: a.brush_light_bg.load(Ordering::Relaxed) as HBRUSH,
        lpszMenuName: null(),
        lpszClassName: cls.as_ptr(),
    };
    RegisterClassW(&wc);

    let s = dpi_scale();
    let w = sc(400, s);
    let h = sc(165, s);
    let sw = GetSystemMetrics(SM_CXSCREEN);
    let sh = GetSystemMetrics(SM_CYSCREEN);
    let dlg = CreateWindowExW(
        WS_EX_DLGMODALFRAME,
        cls.as_ptr(),
        to_wide("添加自定义单词").as_ptr(),
        WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
        (sw - w) / 2,
        (sh - h) / 2,
        w,
        h,
        parent,
        null_mut(),
        hinst,
        null(),
    );

    let f_ui = a.font_ui.load(Ordering::Relaxed) as HFONT;
    let f_mono = a.font_mono.load(Ordering::Relaxed) as HFONT;
    let lbl = CreateWindowExW(
        0, to_wide("STATIC").as_ptr(), to_wide("输入白名单单词（多个用空格分隔）：").as_ptr(),
        WS_CHILD | WS_VISIBLE, sc(16, s), sc(14, s), sc(356, s), sc(22, s),
        dlg, null_mut(), hinst, null(),
    );
    set_font(lbl, f_ui);

    let edit = CreateWindowExW(
        WS_EX_CLIENTEDGE, to_wide("EDIT").as_ptr(), to_wide("").as_ptr(),
        WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL as u32,
        sc(16, s), sc(42, s), sc(356, s), sc(28, s),
        dlg, ID_WORD_EDIT as HMENU, hinst, null(),
    );
    set_font(edit, f_mono);
    SetFocus(edit);

    let b1 = CreateWindowExW(
        0, to_wide("BUTTON").as_ptr(), to_wide("保存").as_ptr(),
        WS_CHILD | WS_VISIBLE | BS_DEFPUSHBUTTON as u32,
        sc(196, s), sc(84, s), sc(82, s), sc(30, s),
        dlg, ID_WORD_SAVE as HMENU, hinst, null(),
    );
    set_font(b1, f_ui);

    let b2 = CreateWindowExW(
        0, to_wide("BUTTON").as_ptr(), to_wide("取消").as_ptr(),
        WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32,
        sc(290, s), sc(84, s), sc(82, s), sc(30, s),
        dlg, ID_WORD_CANCEL as HMENU, hinst, null(),
    );
    set_font(b2, f_ui);
}

// ---------------------------------------------------------------------------
// Main Window (Clean HiDPI Native Win32 Light Theme)
// ---------------------------------------------------------------------------
unsafe fn sync_main_window_controls(hwnd: HWND) {
    let a = app();
    let cfg = a.config.lock().map(|c| c.clone()).unwrap_or_default();
    SendMessageW(
        GetDlgItem(hwnd, ID_RADIO_BUBBLE),
        BM_SETCHECK,
        if cfg.auto_mode == "bubble" { BST_CHECKED } else { BST_UNCHECKED } as usize,
        0,
    );
    SendMessageW(
        GetDlgItem(hwnd, ID_RADIO_AUTO),
        BM_SETCHECK,
        if cfg.auto_mode == "auto" { BST_CHECKED } else { BST_UNCHECKED } as usize,
        0,
    );
    SendMessageW(
        GetDlgItem(hwnd, ID_RADIO_OFF),
        BM_SETCHECK,
        if cfg.auto_mode == "off" { BST_CHECKED } else { BST_UNCHECKED } as usize,
        0,
    );
    SendMessageW(
        GetDlgItem(hwnd, ID_CHK_AUTOSELECT),
        BM_SETCHECK,
        if cfg.auto_select_all { BST_CHECKED } else { BST_UNCHECKED } as usize,
        0,
    );
    let d_idx = DIALECTS
        .iter()
        .position(|&d| d == cfg.dialect)
        .unwrap_or(0);
    SendMessageW(GetDlgItem(hwnd, ID_COMBO_DIALECT), CB_SETCURSEL, d_idx, 0);

    set_window_text(GetDlgItem(hwnd, ID_EDIT_LOOKUP_HK), &cfg.lookup_hotkey);
    update_header_hotkey_hint(hwnd, &cfg.lookup_hotkey);

    SendMessageW(
        GetDlgItem(hwnd, ID_CHK_POPUP_EN),
        BM_SETCHECK,
        if cfg.popup_enabled { BST_CHECKED } else { BST_UNCHECKED },
        0,
    );
    set_window_text(
        GetDlgItem(hwnd, ID_EDIT_POPUP_MIN),
        &format_minutes_display(cfg.popup_interval_minutes),
    );
    set_window_text(
        GetDlgItem(hwnd, ID_EDIT_POPUP_CNT),
        &cfg.popup_batch_size.to_string(),
    );
}

unsafe extern "system" fn main_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let a = app();
    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            let s = dpi_scale();

            // 1. Lumina Lexis canvas #f7f9fd
            FillRect(hdc, &rc, a.brush_light_bg.load(Ordering::Relaxed) as HBRUSH);

            // 2. Top white frosted header strip (y = 0..66) + hairline divider
            let hdr_rc = RECT {
                left: 0,
                top: 0,
                right: rc.right,
                bottom: sc(66, s),
            };
            FillRect(hdc, &hdr_rc, a.brush_white.load(Ordering::Relaxed) as HBRUSH);
            let div_pen = CreatePen(PS_SOLID as i32, sc(1, s), rgb(0xe2, 0xe8, 0xf0));
            let old_p = SelectObject(hdc, div_pen as HGDIOBJ);
            MoveToEx(hdc, 0, sc(66, s), null_mut());
            LineTo(hdc, rc.right, sc(66, s));
            SelectObject(hdc, old_p);
            DeleteObject(div_pen as HGDIOBJ);

            // Emerald rounded brand badge ("H")
            let b_fill = CreateSolidBrush(rgb(0x10, 0xb9, 0x81));
            let b_pen = CreatePen(PS_SOLID as i32, sc(1, s), rgb(0x05, 0x96, 0x69));
            let ob = SelectObject(hdc, b_fill as HGDIOBJ);
            let op = SelectObject(hdc, b_pen as HGDIOBJ);
            RoundRect(hdc, sc(18, s), sc(15, s), sc(54, s), sc(51, s), sc(10, s), sc(10, s));
            SelectObject(hdc, ob);
            SelectObject(hdc, op);
            DeleteObject(b_fill as HGDIOBJ);
            DeleteObject(b_pen as HGDIOBJ);

            let old_f = SelectObject(hdc, a.font_title.load(Ordering::Relaxed) as HGDIOBJ);
            SetBkMode(hdc, TRANSPARENT as i32);
            SetTextColor(hdc, rgb(255, 255, 255));
            let mut h_rc = RECT {
                left: sc(18, s),
                top: sc(15, s),
                right: sc(54, s),
                bottom: sc(51, s),
            };
            let h_w = to_wide("H");
            DrawTextW(hdc, h_w.as_ptr(), 1, &mut h_rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            SelectObject(hdc, old_f);

            // 3. Four Lumina Lexis elevated white rounded cards
            paint_white_card(hdc, 18, 76, 706, 154, s);  // Card 1: Quick Launch & Linkage
            paint_white_card(hdc, 18, 164, 706, 240, s); // Card 2: Scheduled Review Engine
            paint_white_card(hdc, 18, 250, 706, 398, s); // Card 3: Smart Grammar & Hotkey
            paint_white_card(hdc, 18, 408, 706, 678, s); // Card 4: Live Grammar Sandbox

            EndPaint(hwnd, &ps);
            return 0;
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            let hdc = wparam as HDC;
            let id = GetDlgCtrlID(lparam as HWND);
            // Read-only EDIT controls send WM_CTLCOLORSTATIC; must use OPAQUE so scrolling never overlaps text!
            if id == ID_EDIT_TEST_OUT || id == ID_EDIT_LOOKUP_HK {
                SetBkMode(hdc, OPAQUE as i32);
                SetBkColor(hdc, rgb(247, 249, 253));
                SetTextColor(hdc, rgb(24, 28, 31));
                return a.brush_light_bg.load(Ordering::Relaxed) as isize;
            }
            SetBkMode(hdc, TRANSPARENT as i32);
            if id == 100 {
                SetTextColor(hdc, rgb(24, 28, 31));
            } else if id == 102 || id == 103 || id == 105 || id == 107 || id == 112 {
                SetTextColor(hdc, rgb(0, 108, 73));
            } else if id == 101 || id == 106 {
                SetTextColor(hdc, rgb(71, 85, 105));
            } else {
                SetTextColor(hdc, rgb(24, 28, 31));
            }
            return a.brush_white.load(Ordering::Relaxed) as isize;
        }
        WM_COMMAND => {
            let id = (wparam & 0xFFFF) as i32;
            let code = ((wparam >> 16) & 0xFFFF) as u32;
            match id {
                ID_BTN_OPEN_TR => {
                    let anchor = get_caret_or_anchor_rect(hwnd);
                    show_translate_bar(hwnd, anchor);
                }
                ID_BTN_OPEN_STUDY => {
                    launch_study_app();
                }
                ID_BTN_POPUP_NOW => {
                    // Apply any edited values in the boxes before launching preview
                    let min_raw = get_window_text(GetDlgItem(hwnd, ID_EDIT_POPUP_MIN));
                    let cnt_raw = get_window_text(GetDlgItem(hwnd, ID_EDIT_POPUP_CNT));
                    if let (Ok(mins), Ok(cnt)) = (min_raw.trim().parse::<f64>(), cnt_raw.trim().parse::<usize>()) {
                        if mins.is_finite() && mins >= 1.0 && cnt >= 1 {
                            if let Ok(mut cfg) = a.config.lock() {
                                cfg.popup_interval_minutes = mins;
                                cfg.popup_batch_size = cnt;
                                save_config(&cfg);
                                reset_popup_timer(a.tray_hwnd.load(Ordering::Relaxed) as HWND, &cfg);
                            }
                        }
                    }
                    let cfg_live = load_config();
                    let decks = cfg_live.effective_popup_decks();
                    review_popup::trigger_review_popup(cfg_live.popup_batch_size, &decks, &cfg_live.popup_mode, true);
                }
                ID_BTN_POPUP_APPLY => {
                    let min_raw = get_window_text(GetDlgItem(hwnd, ID_EDIT_POPUP_MIN));
                    let cnt_raw = get_window_text(GetDlgItem(hwnd, ID_EDIT_POPUP_CNT));
                    let mins = match min_raw.trim().parse::<f64>() {
                        Ok(v) if v.is_finite() && v >= 1.0 => v,
                        _ => {
                            show_toast("时间格式无效", "请输入大于等于 1 的分钟数", 3000);
                            return 0;
                        }
                    };
                    let cnt = match cnt_raw.trim().parse::<usize>() {
                        Ok(v) if v >= 1 => v,
                        _ => {
                            show_toast("卡片数无效", "请输入大于等于 1 的整数", 3000);
                            return 0;
                        }
                    };
                    let cfg_copy = if let Ok(mut cfg) = a.config.lock() {
                        cfg.popup_interval_minutes = mins;
                        cfg.popup_batch_size = cnt;
                        save_config(&cfg);
                        cfg.clone()
                    } else {
                        AppConfig::default()
                    };
                    reset_popup_timer(a.tray_hwnd.load(Ordering::Relaxed) as HWND, &cfg_copy);
                    show_toast(
                        "定时复习配置已应用",
                        &format!(
                            "每 {} 分钟在右下角弹出 {} 张待复习卡片",
                            format_minutes_display(mins),
                            cnt
                        ),
                        2600,
                    );
                }
                ID_CHK_POPUP_EN if code == BN_CLICKED => {
                    let checked =
                        SendMessageW(GetDlgItem(hwnd, ID_CHK_POPUP_EN), BM_GETCHECK, 0, 0)
                            == BST_CHECKED as isize;
                    let cfg_copy = if let Ok(mut cfg) = a.config.lock() {
                        cfg.popup_enabled = checked;
                        save_config(&cfg);
                        cfg.clone()
                    } else {
                        AppConfig::default()
                    };
                    reset_popup_timer(a.tray_hwnd.load(Ordering::Relaxed) as HWND, &cfg_copy);
                    let toast_msg = if checked {
                        format!(
                            "已开启：每 {} 分钟在右下角弹出 {} 张待复习卡片",
                            format_minutes_display(cfg_copy.popup_interval_minutes),
                            cfg_copy.popup_batch_size
                        )
                    } else {
                        "已暂停定时弹窗（仍可随时手动点击弹出复习）".to_string()
                    };
                    show_toast("定时复习弹窗设置已更新", &toast_msg, 2600);
                }
                ID_BTN_TR_SETTINGS => {
                    open_translate_settings_dialog(hwnd);
                }
                ID_BTN_RECORD_HK => {
                    if a.hk_recording.load(Ordering::SeqCst) {
                        stop_hk_recording(hwnd, true);
                    } else {
                        // Temporarily unregister current lookup hotkey while recording
                        let tray_h = a.tray_hwnd.load(Ordering::Relaxed) as HWND;
                        UnregisterHotKey(tray_h, HOTKEY_LOOKUP_ID);
                        a.hk_recording.store(true, Ordering::SeqCst);
                        set_window_text(GetDlgItem(hwnd, ID_BTN_RECORD_HK), "请按键…");
                        let ed = GetDlgItem(hwnd, ID_EDIT_LOOKUP_HK);
                        set_window_text(ed, "请按下组合键 (Esc取消)");
                        SetFocus(ed);
                    }
                }
                ID_BTN_RESET_HK => {
                    a.hk_recording.store(false, Ordering::SeqCst);
                    let def_hk = "Ctrl+Q";
                    let tray_h = a.tray_hwnd.load(Ordering::Relaxed) as HWND;
                    reregister_lookup_hotkey(tray_h, def_hk);
                    if let Ok(mut cfg) = a.config.lock() {
                        cfg.lookup_hotkey = def_hk.to_string();
                        save_config(&cfg);
                    }
                    set_window_text(GetDlgItem(hwnd, ID_EDIT_LOOKUP_HK), def_hk);
                    set_window_text(GetDlgItem(hwnd, ID_BTN_RECORD_HK), "点击录制");
                    update_header_hotkey_hint(hwnd, def_hk);
                    show_toast("已恢复默认快捷键", "划词快捷键已恢复为 Ctrl+Q", 2200);
                }
                ID_RADIO_BUBBLE | ID_RADIO_AUTO | ID_RADIO_OFF if code == BN_CLICKED => {
                    let mode = match id {
                        ID_RADIO_AUTO => "auto",
                        ID_RADIO_OFF => "off",
                        _ => "bubble",
                    };
                    if let Ok(mut cfg) = a.config.lock() {
                        cfg.auto_mode = mode.to_string();
                        save_config(&cfg);
                    }
                    reset_typing_buffer(true);
                    show_toast("检测模式已切换", mode_label(mode), 2200);
                }
                ID_COMBO_DIALECT if code == CBN_SELCHANGE => {
                    let idx =
                        SendMessageW(GetDlgItem(hwnd, ID_COMBO_DIALECT), CB_GETCURSEL, 0, 0) as usize;
                    if let Some(&d) = DIALECTS.get(idx) {
                        if let Ok(mut cfg) = a.config.lock() {
                            cfg.dialect = d.to_string();
                            save_config(&cfg);
                        }
                        if let Ok(mut eng) = a.grammar.lock() {
                            eng.set_dialect(d);
                        }
                        show_toast("已切换方言", &format!("当前英语方言：{}", d), 2200);
                    }
                }
                ID_CHK_AUTOSELECT if code == BN_CLICKED => {
                    let checked =
                        SendMessageW(GetDlgItem(hwnd, ID_CHK_AUTOSELECT), BM_GETCHECK, 0, 0)
                            == BST_CHECKED as isize;
                    if let Ok(mut cfg) = a.config.lock() {
                        cfg.auto_select_all = checked;
                        save_config(&cfg);
                    }
                }
                ID_BTN_RUN_CHECK => {
                    let raw = get_window_text(GetDlgItem(hwnd, ID_EDIT_TEST_IN));
                    if !raw.trim().is_empty() {
                        let res = a.grammar.lock().map(|mut eng| eng.fix(&raw));
                        if let Ok(res) = res {
                            let out = if !res.changed {
                                format!("✓ 未发现拼写或语法错误！({:.1} ms)", res.elapsed_ms)
                            } else {
                                let mut buf = format!(
                                    "✓ 共纠正 {} 处 ({:.1} ms)\r\n\r\n【纠正后文本】\r\n{}\r\n\r\n【修改明细】\r\n",
                                    res.changes.len(),
                                    res.elapsed_ms,
                                    res.fixed.replace('\n', "\r\n")
                                );
                                for (i, ch) in res.changes.iter().enumerate() {
                                    buf.push_str(&format!(
                                        "{}. [{}] \"{}\" -> \"{}\"  ({})\r\n",
                                        i + 1,
                                        ch.kind,
                                        ch.from,
                                        ch.to,
                                        ch.message
                                    ));
                                }
                                buf
                            };
                            set_window_text(GetDlgItem(hwnd, ID_EDIT_TEST_OUT), &out);
                        }
                    }
                }
                ID_BTN_ADD_WORDS => {
                    open_add_words_dialog(hwnd);
                }
                ID_BTN_MINIMIZE => {
                    ShowWindow(hwnd, SW_HIDE);
                }
                _ => {}
            }
            return 0;
        }
        WM_CLOSE => {
            ShowWindow(hwnd, SW_HIDE);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe fn create_main_window(hinst: HINSTANCE) -> HWND {
    let a = app();
    let cls = to_wide("HarperWinMainWindow");
    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(main_wndproc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: a.icon.load(Ordering::Relaxed) as HICON,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hbrBackground: a.brush_light_bg.load(Ordering::Relaxed) as HBRUSH,
        lpszMenuName: null(),
        lpszClassName: cls.as_ptr(),
    };
    RegisterClassW(&wc);

    let s = dpi_scale();
    let w = sc(740, s);
    let h = sc(730, s);
    let sw = GetSystemMetrics(SM_CXSCREEN);
    let sh = GetSystemMetrics(SM_CYSCREEN);
    let hwnd = CreateWindowExW(
        0,
        cls.as_ptr(),
        to_wide("HarperWin 设置").as_ptr(),
        WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
        ((sw - w) / 2).max(16),
        ((sh - h) / 2 - 12).max(8),
        w,
        h,
        null_mut(),
        null_mut(),
        hinst,
        null(),
    );
    review_popup::enable_win11_rounded_corners(hwnd);

    let f_title = a.font_title.load(Ordering::Relaxed) as HFONT;
    let f_bold = a.font_bold.load(Ordering::Relaxed) as HFONT;
    let f_ui = a.font_ui.load(Ordering::Relaxed) as HFONT;
    let f_mono = a.font_mono.load(Ordering::Relaxed) as HFONT;

    let add_label = |x: i32, y: i32, cw: i32, ch: i32, text: &str, font: HFONT, id: i32| {
        let h = CreateWindowExW(
            0, to_wide("STATIC").as_ptr(), to_wide(text).as_ptr(),
            WS_CHILD | WS_VISIBLE | SS_LEFT,
            sc(x, s), sc(y, s), sc(cw, s), sc(ch, s),
            hwnd, id as HMENU, hinst, null(),
        );
        set_font(h, font);
    };

    // Top White Frosted Header Strip (y = 0..66)
    let lk_hk = a
        .config
        .lock()
        .map(|c| c.lookup_hotkey.clone())
        .unwrap_or_else(|_| "Ctrl+Q".to_string());
    add_label(66, 11, 636, 26, "HarperWin · 英语纠错 · 11 语种翻译 · 划词单词本", f_title, 100);
    add_label(
        66,
        40,
        636,
        20,
        &format!("划词收藏: {}  |  输入翻译: Ctrl+Alt+T  |  手动纠错: Ctrl+Alt+G  |  采纳气泡: F2", lk_hk),
        f_ui,
        101,
    );

    // Card 1 (y = 76..154): Quick Launch & Multi-Language Linkage
    add_label(38, 84, 646, 20, "快捷启动与多语种联动（11 种语言 · 独立单词本）", f_bold, 102);

    let b_tr = CreateWindowExW(
        0, to_wide("BUTTON").as_ptr(), to_wide("输入翻译悬浮条 (Ctrl+Alt+T)").as_ptr(),
        WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32,
        sc(34, s), sc(110, s), sc(224, s), sc(32, s),
        hwnd, ID_BTN_OPEN_TR as HMENU, hinst, null(),
    );
    set_font(b_tr, f_bold);

    let b_study = CreateWindowExW(
        0, to_wide("BUTTON").as_ptr(), to_wide("打开单词本 / 复习 (HarperStudy)").as_ptr(),
        WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32,
        sc(268, s), sc(110, s), sc(232, s), sc(32, s),
        hwnd, ID_BTN_OPEN_STUDY as HMENU, hinst, null(),
    );
    set_font(b_study, f_bold);

    let b_set = CreateWindowExW(
        0, to_wide("BUTTON").as_ptr(), to_wide("配置翻译 / LLM API").as_ptr(),
        WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32,
        sc(510, s), sc(110, s), sc(180, s), sc(32, s),
        hwnd, ID_BTN_TR_SETTINGS as HMENU, hinst, null(),
    );
    set_font(b_set, f_ui);

    // Card 2 (y = 164..240): Scheduled Bottom-Right Flashcard Review Engine
    add_label(38, 172, 646, 20, "定时右下角闪卡复习引擎（自定义间隔与张数 · 独立本地记忆）", f_bold, 112);

    let chk_pop = CreateWindowExW(
        0, to_wide("BUTTON").as_ptr(), to_wide("定时右下角弹出").as_ptr(),
        WS_CHILD | WS_VISIBLE | BS_AUTOCHECKBOX as u32,
        sc(34, s), sc(201, s), sc(132, s), sc(24, s),
        hwnd, ID_CHK_POPUP_EN as HMENU, hinst, null(),
    );
    set_font(chk_pop, f_bold);

    add_label(170, 203, 34, 22, "每隔", f_ui, 108);
    let ed_min = CreateWindowExW(
        WS_EX_CLIENTEDGE, to_wide("EDIT").as_ptr(), to_wide("30").as_ptr(),
        WS_CHILD | WS_VISIBLE | ES_CENTER as u32 | ES_AUTOHSCROLL as u32,
        sc(206, s), sc(199, s), sc(50, s), sc(27, s),
        hwnd, ID_EDIT_POPUP_MIN as HMENU, hinst, null(),
    );
    set_font(ed_min, f_mono);
    add_label(260, 203, 36, 22, "分钟", f_ui, 109);

    add_label(300, 203, 34, 22, "每次", f_ui, 110);
    let ed_cnt = CreateWindowExW(
        WS_EX_CLIENTEDGE, to_wide("EDIT").as_ptr(), to_wide("5").as_ptr(),
        WS_CHILD | WS_VISIBLE | ES_CENTER as u32 | ES_NUMBER as u32,
        sc(336, s), sc(199, s), sc(44, s), sc(27, s),
        hwnd, ID_EDIT_POPUP_CNT as HMENU, hinst, null(),
    );
    set_font(ed_cnt, f_mono);
    add_label(384, 203, 20, 22, "张", f_ui, 111);

    let b_apply = CreateWindowExW(
        0, to_wide("BUTTON").as_ptr(), to_wide("应用").as_ptr(),
        WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32,
        sc(410, s), sc(198, s), sc(60, s), sc(29, s),
        hwnd, ID_BTN_POPUP_APPLY as HMENU, hinst, null(),
    );
    set_font(b_apply, f_ui);

    let b_pop = CreateWindowExW(
        0, to_wide("BUTTON").as_ptr(), to_wide("立即弹出一轮卡片").as_ptr(),
        WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32,
        sc(478, s), sc(198, s), sc(212, s), sc(29, s),
        hwnd, ID_BTN_POPUP_NOW as HMENU, hinst, null(),
    );
    set_font(b_pop, f_bold);

    // Card 3 (y = 250..398): Smart English Grammar + Custom Lookup Hotkey Recorder
    add_label(38, 258, 210, 20, "英语自动纠错模式：", f_bold, 103);
    add_label(316, 258, 96, 20, "划词快捷键：", f_bold, 107);

    let ed_hk = CreateWindowExW(
        WS_EX_CLIENTEDGE, to_wide("EDIT").as_ptr(), to_wide("Ctrl+Q").as_ptr(),
        WS_CHILD | WS_VISIBLE | ES_CENTER as u32 | ES_READONLY as u32,
        sc(414, s), sc(256, s), sc(134, s), sc(27, s),
        hwnd, ID_EDIT_LOOKUP_HK as HMENU, hinst, null(),
    );
    set_font(ed_hk, f_mono);
    let hk_orig = SetWindowLongPtrW(ed_hk, GWLP_WNDPROC, hk_edit_subclass_proc as *const () as usize as isize);
    a.hk_orig_edit_proc.store(hk_orig as u64, Ordering::Relaxed);

    let b_rec = CreateWindowExW(
        0, to_wide("BUTTON").as_ptr(), to_wide("点击录制").as_ptr(),
        WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32,
        sc(554, s), sc(255, s), sc(78, s), sc(29, s),
        hwnd, ID_BTN_RECORD_HK as HMENU, hinst, null(),
    );
    set_font(b_rec, f_ui);

    let b_rst = CreateWindowExW(
        0, to_wide("BUTTON").as_ptr(), to_wide("默认").as_ptr(),
        WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32,
        sc(638, s), sc(255, s), sc(52, s), sc(29, s),
        hwnd, ID_BTN_RESET_HK as HMENU, hinst, null(),
    );
    set_font(b_rst, f_ui);

    for (i, (id, key)) in [
        (ID_RADIO_BUBBLE, "bubble"),
        (ID_RADIO_AUTO, "auto"),
        (ID_RADIO_OFF, "off"),
    ]
    .iter()
    .enumerate()
    {
        let mut style = WS_CHILD | WS_VISIBLE | BS_AUTORADIOBUTTON as u32;
        if i == 0 {
            style |= WS_GROUP;
        }
        let r = CreateWindowExW(
            0, to_wide("BUTTON").as_ptr(), to_wide(mode_label(key)).as_ptr(),
            style,
            sc(38, s), sc(288 + (i as i32) * 24, s), sc(440, s), sc(22, s),
            hwnd, *id as HMENU, hinst, null(),
        );
        set_font(r, f_ui);
    }

    add_label(38, 366, 72, 22, "英语方言：", f_ui, 104);
    let combo = CreateWindowExW(
        0, to_wide("COMBOBOX").as_ptr(), null(),
        WS_CHILD | WS_VISIBLE | CBS_DROPDOWNLIST as u32,
        sc(112, s), sc(363, s), sc(128, s), sc(140, s),
        hwnd, ID_COMBO_DIALECT as HMENU, hinst, null(),
    );
    set_font(combo, f_ui);
    for d in DIALECTS {
        let dw = to_wide(d);
        SendMessageW(combo, CB_ADDSTRING, 0, dw.as_ptr() as isize);
    }

    let chk = CreateWindowExW(
        0, to_wide("BUTTON").as_ptr(), to_wide("按 Ctrl+Alt+G 未选中时自动全选当前输入框").as_ptr(),
        WS_CHILD | WS_VISIBLE | BS_AUTOCHECKBOX as u32,
        sc(256, s), sc(365, s), sc(430, s), sc(22, s),
        hwnd, ID_CHK_AUTOSELECT as HMENU, hinst, null(),
    );
    set_font(chk, f_ui);

    // Card 4 (y = 408..678): Live Grammar Sandbox
    add_label(38, 416, 650, 20, "实时英语语法检测沙盒（也可在任意软件直接打英文自动检测）", f_bold, 105);

    let ed_in = CreateWindowExW(
        WS_EX_CLIENTEDGE,
        to_wide("EDIT").as_ptr(),
        to_wide("This is an test sentence with teh speling mistake. He dont like apples.").as_ptr(),
        WS_CHILD | WS_VISIBLE | ES_MULTILINE as u32 | ES_AUTOVSCROLL as u32 | WS_VSCROLL,
        sc(34, s), sc(440, s), sc(656, s), sc(72, s),
        hwnd, ID_EDIT_TEST_IN as HMENU, hinst, null(),
    );
    set_font(ed_in, f_mono);

    let b_run = CreateWindowExW(
        0, to_wide("BUTTON").as_ptr(), to_wide("立即检查并纠正").as_ptr(),
        WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32,
        sc(34, s), sc(520, s), sc(150, s), sc(30, s),
        hwnd, ID_BTN_RUN_CHECK as HMENU, hinst, null(),
    );
    set_font(b_run, f_bold);

    let b_word = CreateWindowExW(
        0, to_wide("BUTTON").as_ptr(), to_wide("添加自定义词到词典").as_ptr(),
        WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32,
        sc(194, s), sc(520, s), sc(168, s), sc(30, s),
        hwnd, ID_BTN_ADD_WORDS as HMENU, hinst, null(),
    );
    set_font(b_word, f_ui);

    let b_min = CreateWindowExW(
        0, to_wide("BUTTON").as_ptr(), to_wide("最小化到托盘").as_ptr(),
        WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32,
        sc(560, s), sc(520, s), sc(130, s), sc(30, s),
        hwnd, ID_BTN_MINIMIZE as HMENU, hinst, null(),
    );
    set_font(b_min, f_ui);

    add_label(36, 556, 650, 18, "纠错结果与修改详情：", f_ui, 106);

    let ed_out = CreateWindowExW(
        WS_EX_CLIENTEDGE,
        to_wide("EDIT").as_ptr(),
        to_wide("").as_ptr(),
        WS_CHILD | WS_VISIBLE | ES_MULTILINE as u32 | ES_AUTOVSCROLL as u32 | ES_READONLY as u32 | WS_VSCROLL,
        sc(34, s), sc(578, s), sc(656, s), sc(88, s),
        hwnd, ID_EDIT_TEST_OUT as HMENU, hinst, null(),
    );
    set_font(ed_out, f_mono);

    sync_main_window_controls(hwnd);
    hwnd
}

// ---------------------------------------------------------------------------
// Tray Window & Event Dispatcher
// ---------------------------------------------------------------------------
unsafe fn process_ui_events(tray_hwnd: HWND) {
    let a = app();
    loop {
        let ev = a.events.lock().ok().and_then(|mut q| q.pop_front());
        let Some(ev) = ev else { break };
        match ev {
            UiEvent::ShowToast {
                title,
                body,
                accent: _,
                duration_ms,
            } => {
                show_toast(&title, &body, duration_ms);
            }
            UiEvent::ShowBubble => {
                show_bubble();
            }
            UiEvent::HideBubble => {
                let bh = a.bubble_hwnd.load(Ordering::Relaxed) as HWND;
                if !bh.is_null() {
                    KillTimer(bh, TIMER_BUBBLE_HIDE);
                    ShowWindow(bh, SW_HIDE);
                }
            }
            UiEvent::ShowLookupLoading { text, source, x, y } => {
                let lh = a.lookup_hwnd.load(Ordering::Relaxed) as HWND;
                if !lh.is_null() {
                    let l = current_lookup_i18n();
                    let kind_label = if guess_card_kind(&text) == "word" {
                        l.word_phrase
                    } else {
                        l.sent_para
                    };
                    let hdr = if source.is_empty() {
                        format!("{} · {} · {}", l.title_prefix, kind_label, l.querying)
                    } else {
                        format!(
                            "{} · {} · {}{} · {}",
                            l.title_prefix, kind_label, l.source, source, l.querying
                        )
                    };
                    set_window_text(GetDlgItem(lh, ID_LK_HEADER), &hdr);
                    let orig_preview: String = text.chars().take(120).collect();
                    set_window_text(GetDlgItem(lh, ID_LK_ORIG), &orig_preview);
                    set_window_text(GetDlgItem(lh, ID_LK_TRANS), l.translating);
                    set_window_text(GetDlgItem(lh, ID_LK_ADD_WORD), l.add_word);
                    set_window_text(GetDlgItem(lh, ID_LK_ADD_SENT), l.add_sent);
                    set_window_text(GetDlgItem(lh, ID_LK_COPY), l.copy);
                    set_window_text(GetDlgItem(lh, ID_LK_OPEN_STUDY), l.open_study);
                    let cur_deck = a
                        .config
                        .lock()
                        .map(|c| normalize_deck(&c.default_save_deck))
                        .unwrap_or_else(|_| DEFAULT_DECK.to_string());
                    let loc_deck = display_deck_localized(&cur_deck, l);
                    let short_deck = loc_deck.rsplit("::").next().unwrap_or(&loc_deck);
                    set_window_text(GetDlgItem(lh, ID_LK_DECK), &format!("📂 {} ▾", short_deck));

                    let s = dpi_scale();
                    let w = sc(520, s);
                    let h = sc(296, s);
                    let sw = GetSystemMetrics(SM_CXSCREEN);
                    let sh = GetSystemMetrics(SM_CYSCREEN);
                    let px = (x + sc(12, s)).clamp(16, (sw - w - 16).max(16));
                    let py = if y + sc(18, s) + h <= sh - sc(48, s) {
                        y + sc(18, s)
                    } else {
                        (y - h - sc(18, s)).max(16)
                    };
                    SetWindowPos(lh, HWND_TOPMOST, px, py, w, h, SWP_SHOWWINDOW);
                    SetForegroundWindow(lh);
                    InvalidateRect(lh, null(), 1);
                }
            }
            UiEvent::UpdateLookupResult {
                data,
                elapsed_ms,
                ok,
                error,
            } => {
                let lh = a.lookup_hwnd.load(Ordering::Relaxed) as HWND;
                if let Ok(mut d) = a.lookup_data.lock() {
                    *d = data.clone();
                }
                if !lh.is_null() {
                    let l = current_lookup_i18n();
                    let kind_label = if guess_card_kind(&data.text) == "word" {
                        l.word
                    } else {
                        l.sentence
                    };
                    let hdr = if data.source.is_empty() {
                        format!("{} · {} · {:.0}ms", l.title_prefix, kind_label, elapsed_ms)
                    } else {
                        format!(
                            "{} · {} · {}{} · {:.0}ms",
                            l.title_prefix, kind_label, l.source, data.source, elapsed_ms
                        )
                    };
                    set_window_text(GetDlgItem(lh, ID_LK_HEADER), &hdr);

                    let orig_line = if data.phonetic.is_empty() {
                        data.text.chars().take(120).collect::<String>()
                    } else {
                        format!("{}   {}", data.text, data.phonetic)
                    };
                    set_window_text(GetDlgItem(lh, ID_LK_ORIG), &orig_line);

                    if ok {
                        let tr_display = data.translation.replace('\n', "\r\n");
                        let body = if data.pos_def.is_empty() {
                            tr_display
                        } else {
                            format!("{}\r\n{}", tr_display, data.pos_def)
                        };
                        set_window_text(GetDlgItem(lh, ID_LK_TRANS), &body);
                    } else {
                        set_window_text(
                            GetDlgItem(lh, ID_LK_TRANS),
                            &format!("{}{}", l.fail_prefix, error.chars().take(90).collect::<String>()),
                        );
                    }
                    InvalidateRect(lh, null(), 1);
                }
            }
            UiEvent::ScheduleTypingCheck(delay_ms) => {
                SetTimer(tray_hwnd, TIMER_TYPING_DEBOUNCE, delay_ms, None);
            }
            UiEvent::SyncMainControls => {
                let mh = a.main_hwnd.load(Ordering::Relaxed) as HWND;
                if !mh.is_null() {
                    sync_main_window_controls(mh);
                }
            }
            UiEvent::ResetPopupTimer => {
                let cfg_copy = a.config.lock().map(|c| c.clone()).unwrap_or_default();
                reset_popup_timer(tray_hwnd, &cfg_copy);
            }
            UiEvent::UpdateLookupHotkey { hotkey, reply } => {
                let prev = a
                    .config
                    .lock()
                    .map(|c| c.lookup_hotkey.clone())
                    .unwrap_or_else(|_| "Ctrl+Q".to_string());
                if reregister_lookup_hotkey(tray_hwnd, &hotkey) {
                    if let Ok(mut cfg) = a.config.lock() {
                        cfg.lookup_hotkey = hotkey.clone();
                        save_config(&cfg);
                    }
                    let mh = a.main_hwnd.load(Ordering::Relaxed) as HWND;
                    if !mh.is_null() {
                        sync_main_window_controls(mh);
                    }
                    let _ = reply.send(true);
                } else {
                    reregister_lookup_hotkey(tray_hwnd, &prev);
                    let _ = reply.send(false);
                }
            }
            UiEvent::OpenTranslateBar => {
                let fg = GetForegroundWindow();
                let anchor = get_caret_or_anchor_rect(fg);
                show_translate_bar(fg, anchor);
            }
            UiEvent::TriggerPopupNow => {
                let cfg_live = load_config();
                let decks = cfg_live.effective_popup_decks();
                review_popup::trigger_review_popup(cfg_live.popup_batch_size, &decks, &cfg_live.popup_mode, true);
            }
            UiEvent::TranslateResult {
                seq,
                source,
                target_lang,
                res,
                commit_after,
            } => {
                let tr_hwnd = a.tr_hwnd.load(Ordering::Relaxed) as HWND;
                if tr_hwnd.is_null() {
                    continue;
                }
                if seq != a.tr_req_seq.load(Ordering::SeqCst) && !commit_after {
                    continue;
                }
                if !res.ok {
                    a.tr_committing.store(false, Ordering::SeqCst);
                    let err_short: String = res.error.chars().take(72).collect();
                    set_tr_hud_text(
                        tr_hwnd,
                        Some((&format!("翻译失败：{}", err_short), true)),
                        Some("网络异常"),
                        Some(""),
                    );
                    continue;
                }
                if let Ok(mut c) = a.tr_last_cache.lock() {
                    *c = (source, target_lang, res.translated.clone());
                }
                set_tr_hud_text(
                    tr_hwnd,
                    Some((&res.translated, false)),
                    Some(&res.provider),
                    Some(&format!("耗时 {:.0}ms", res.elapsed_ms)),
                );
                if commit_after {
                    finish_translate_commit(res.translated);
                }
            }
        }
    }
}

unsafe fn show_tray_menu(hwnd: HWND) {
    let a = app();
    let fg_before = GetForegroundWindow();
    let menu = CreatePopupMenu();

    let add_item = |id: u32, text: &str, checked: bool| {
        let w = to_wide(text);
        let flags = MF_STRING | if checked { MF_CHECKED } else { 0 };
        AppendMenuW(menu, flags, id as usize, w.as_ptr());
    };

    let cfg_live = load_config();
    let ui_code = crate::config::effective_ui_lang(&cfg_live.ui_lang);
    let due = count_due_cards_in_decks(&cfg_live.effective_popup_decks());
    let (m_rev, m_study, m_tr, m_ctrl, m_bub, m_auto, m_man, m_exit) = match ui_code {
        "zh" => ("闪卡复习", "单词本", "输入翻译\tCtrl+Alt+T", "设置\tCtrl+Alt+H", "气泡纠错", "自动替换", "仅手动", "退出"),
        "fi" => ("Kertauskortit", "Sanasto", "Käännöspalkki\tCtrl+Alt+T", "Asetukset\tCtrl+Alt+H", "Kuplavihje", "Automaattinen", "Manuaalinen", "Lopeta"),
        "sv" => ("Flashcards", "Ordlista", "Översättningsfält\tCtrl+Alt+T", "Inställningar\tCtrl+Alt+H", "Bubbeltips", "Autokorrigering", "Manuell", "Avsluta"),
        "de" => ("Lernkarten", "Vokabelheft", "Übersetzungsleiste\tCtrl+Alt+T", "Einstellungen\tCtrl+Alt+H", "Hinweisblase", "Auto-Ersetzen", "Nur Manuell", "Beenden"),
        "fr" => ("Cartes mémoire", "Vocabulaire", "Barre de traduction\tCtrl+Alt+T", "Paramètres\tCtrl+Alt+H", "Infobulle", "Auto-remplacer", "Manuel", "Quitter"),
        "es" => ("Tarjetas", "Vocabulario", "Barra de traducción\tCtrl+Alt+T", "Ajustes\tCtrl+Alt+H", "Burbuja", "Auto-reemplazar", "Solo manual", "Salir"),
        "ja" => ("フラッシュカード", "単語帳", "入力翻訳バー\tCtrl+Alt+T", "設定\tCtrl+Alt+H", "吹き出し提案", "自動置換", "手動のみ", "終了"),
        _ => ("Flashcard Review", "Vocabulary", "Translate Bar\tCtrl+Alt+T", "Settings\tCtrl+Alt+H", "Bubble Hints", "Auto Replace", "Manual Only", "Quit"),
    };
    let review_label = if due > 0 {
        format!("{} ({})", m_rev, due)
    } else {
        m_rev.to_string()
    };
    add_item(MENU_POPUP_NOW, &review_label, false);
    add_item(MENU_OPEN_STUDY, m_study, false);
    add_item(MENU_TRANSLATE_BAR, m_tr, false);
    add_item(MENU_OPEN_MAIN, m_ctrl, false);
    AppendMenuW(menu, MF_SEPARATOR, 0, null());

    let cfg = a.config.lock().map(|c| c.clone()).unwrap_or_default();
    add_item(MENU_MODE_BUBBLE, m_bub, cfg.auto_mode == "bubble");
    add_item(MENU_MODE_AUTO, m_auto, cfg.auto_mode == "auto");
    add_item(MENU_MODE_OFF, m_man, cfg.auto_mode == "off");
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    add_item(MENU_EXIT, m_exit, false);
    let next_d = if cfg.dialect == "American" { "British" } else { "American" };

    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenu(
        menu,
        TPM_RIGHTBUTTON | TPM_NONOTIFY | TPM_RETURNCMD,
        pt.x,
        pt.y,
        0,
        hwnd,
        null(),
    ) as u32;
    DestroyMenu(menu);

    match cmd {
        MENU_POPUP_NOW => {
            let cfg_live = load_config();
            let decks = cfg_live.effective_popup_decks();
            review_popup::trigger_review_popup(cfg_live.popup_batch_size, &decks, &cfg_live.popup_mode, true);
        }
        MENU_OPEN_STUDY => {
            launch_study_app();
        }
        MENU_TRANSLATE_BAR => {
            let anchor = get_caret_or_anchor_rect(fg_before);
            show_translate_bar(fg_before, anchor);
        }
        MENU_OPEN_MAIN => {
            control_server::open_control_center_window();
        }
        MENU_FIX_NOW => {
            thread::spawn(|| {
                thread::sleep(Duration::from_millis(150));
                perform_global_fix();
            });
        }
        MENU_MODE_BUBBLE | MENU_MODE_AUTO | MENU_MODE_OFF => {
            let m = match cmd {
                MENU_MODE_AUTO => "auto",
                MENU_MODE_OFF => "off",
                _ => "bubble",
            };
            if let Ok(mut c) = a.config.lock() {
                c.auto_mode = m.to_string();
                save_config(&c);
            }
            reset_typing_buffer(true);
            post_ui(UiEvent::SyncMainControls);
            show_toast("检测模式已切换", mode_label(m), 2200);
        }
        MENU_TOGGLE_DIALECT => {
            if let Ok(mut c) = a.config.lock() {
                c.dialect = next_d.to_string();
                save_config(&c);
            }
            if let Ok(mut eng) = a.grammar.lock() {
                eng.set_dialect(next_d);
            }
            post_ui(UiEvent::SyncMainControls);
            show_toast("已切换英语方言", &format!("当前：{}", next_d), 2200);
        }
        MENU_TOGGLE_AUTOSELECT => {
            let new_val = if let Ok(mut c) = a.config.lock() {
                c.auto_select_all = !c.auto_select_all;
                save_config(&c);
                c.auto_select_all
            } else {
                true
            };
            post_ui(UiEvent::SyncMainControls);
            show_toast(
                "设置已更新",
                &format!("手动纠错未选中时自动全选：{}", if new_val { "开启" } else { "关闭" }),
                2200,
            );
        }
        MENU_EXIT => {
            control_server::close_control_center_window();
            PostQuitMessage(0);
        }
        _ => {}
    }
}

unsafe extern "system" fn tray_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let a = app();
    match msg {
        WM_APP_UI => {
            process_ui_events(hwnd);
            return 0;
        }
        WM_TIMER => {
            if wparam == TIMER_TYPING_DEBOUNCE {
                KillTimer(hwnd, TIMER_TYPING_DEBOUNCE);
                thread::spawn(run_auto_typing_check);
            } else if wparam == TIMER_REVIEW_REMINDER {
                let cfg_live = load_config();
                if cfg_live.popup_enabled {
                    let decks = cfg_live.effective_popup_decks();
                    review_popup::trigger_review_popup(cfg_live.popup_batch_size, &decks, &cfg_live.popup_mode, false);
                }
            }
            return 0;
        }
        WM_HOTKEY => {
            match wparam as i32 {
                HOTKEY_FIX_ID => {
                    thread::spawn(perform_global_fix);
                }
                HOTKEY_LOOKUP_ID => {
                    thread::spawn(perform_selection_lookup);
                }
                HOTKEY_OPEN_ID => {
                    control_server::open_control_center_window();
                }
                HOTKEY_TRANSLATE_ID => {
                    let tr_hwnd = a.tr_hwnd.load(Ordering::Relaxed) as HWND;
                    if IsWindowVisible(tr_hwnd) != 0 {
                        hide_translate_bar(true);
                    } else {
                        let fg = GetForegroundWindow();
                        let anchor = get_caret_or_anchor_rect(fg);
                        show_translate_bar(fg, anchor);
                    }
                }
                _ => {}
            }
            return 0;
        }
        WM_TRAYICON => {
            let ev = lparam as u32;
            if ev == WM_LBUTTONDBLCLK {
                control_server::open_control_center_window();
            } else if ev == WM_RBUTTONUP {
                show_tray_menu(hwnd);
            }
            return 0;
        }
        WM_DESTROY => {
            control_server::close_control_center_window();
            PostQuitMessage(0);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

// ---------------------------------------------------------------------------
// Self-Test / RAM Benchmark Mode (--benchmark)
// ---------------------------------------------------------------------------
fn run_benchmark() {
    let out_path = config::app_dir().join("benchmark.txt");
    let log = |s: &str| {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&out_path) {
            let _ = writeln!(f, "{}", s);
        }
    };
    let _ = std::fs::remove_file(&out_path);
    log("step 1: load_config");
    let mut cfg = load_config();
    cfg.translate_provider = "auto".to_string();
    log("step 2: GrammarEngine::new");
    let mut eng = GrammarEngine::new(&cfg.dialect, load_user_words());
    log("step 3: grammar fix");

    for s in [
        "This is an test sentence with teh speling mistake.",
        "He dont like apples and she have two cat.",
    ] {
        let r = eng.fix(s);
        log(&format!(
            "[Grammar {:.1}ms] {} => {}",
            r.elapsed_ms, r.original, r.fixed
        ));
    }

    log("step 4: win_spell & translator");
    let win_langs = win_spell::list_supported_languages();
    log(&format!("[WinSpell installed] {:?}", win_langs));
    if let Some(en_tag) = win_spell::resolve_installed_tag("en") {
        match win_spell::check_with_windows_spellchecker("This is a speling mistke.", &en_tag) {
            Ok(r) => log(&format!(
                "[WinSpell({}) {:.1}ms changed={}] {} => {}",
                en_tag, r.elapsed_ms, r.changed, r.original, r.fixed
            )),
            Err(e) => log(&format!("[WinSpell({}) err] {}", en_tag, e)),
        }
    }
    let tr = Translator::new();
    for (txt, lang) in [("我需要你们帮忙", "en"), ("我需要你们帮忙", "fi")] {
        let r = tr.translate(txt, lang, &cfg);
        log(&format!(
            "[Translate({}) {:.1}ms ok={}] {} => {} {}",
            lang, r.elapsed_ms, r.ok, txt, r.translated, r.error
        ));
    }

    log("step 5: memory");
    unsafe {
        let mut pmc: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        pmc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb);
        let ws_mb = (pmc.WorkingSetSize as f64) / 1_048_576.0;
        let priv_mb = (pmc.PagefileUsage as f64) / 1_048_576.0;
        log(&format!(
            "[Memory] WorkingSet: {:.1} MB | Private: {:.1} MB",
            ws_mb, priv_mb
        ));
    }
    log("step 6: done");
}

// ---------------------------------------------------------------------------
// Entry Point
// ---------------------------------------------------------------------------
fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--benchmark") {
        run_benchmark();
        return;
    }

    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        // Single-instance check:
        // 1. If a v2 instance with active Control Center server is already running, just open it and exit.
        if std::net::TcpStream::connect(("127.0.0.1", control_server::DEFAULT_CONTROL_PORT)).is_ok() {
            control_server::open_control_center_port(control_server::DEFAULT_CONTROL_PORT);
            return;
        }

        // 2. If an older HarperWin (v1, without control server) is lingering in the tray, ask it to quit cleanly.
        let old_tray = FindWindowW(to_wide("HarperWinRustTrayClass").as_ptr(), null());
        if !old_tray.is_null() {
            PostMessageW(old_tray, WM_DESTROY, 0, 0);
            thread::sleep(Duration::from_millis(350));
        }

        let mname = to_wide("Global\\StudyPopMutex");
        let mutex = CreateMutexW(null(), 0, mname.as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            control_server::open_control_center_port(control_server::DEFAULT_CONTROL_PORT);
            return;
        }

        let cfg = load_config();
        let grammar = GrammarEngine::new(&cfg.dialect, load_user_words());
        let translator = Translator::new();
        let s = dpi_scale();

        let state = Arc::new(AppState {
            config: Mutex::new(cfg),
            grammar: Mutex::new(grammar),
            translator,
            events: Mutex::new(VecDeque::new()),
            tray_hwnd: AtomicU64::new(0),
            main_hwnd: AtomicU64::new(0),
            tr_hwnd: AtomicU64::new(0),
            lookup_hwnd: AtomicU64::new(0),
            toast_hwnd: AtomicU64::new(0),
            bubble_hwnd: AtomicU64::new(0),
            kb_hook: AtomicU64::new(0),
            mouse_hook: AtomicU64::new(0),
            icon: AtomicU64::new(create_embedded_icon() as usize as u64),
            typing_buf: Mutex::new(String::new()),
            typing_target_hwnd: AtomicU64::new(0),
            pending_sug: Mutex::new(None),
            busy: AtomicBool::new(false),
            lookup_data: Mutex::new(LookupData::default()),
            hk_recording: AtomicBool::new(false),
            hk_orig_edit_proc: AtomicU64::new(0),
            tr_target_hwnd: AtomicU64::new(0),
            tr_req_seq: AtomicU64::new(0),
            tr_last_cache: Mutex::new((String::new(), String::new(), String::new())),
            tr_committing: AtomicBool::new(false),
            tr_orig_edit_proc: AtomicU64::new(0),
            font_title: AtomicU64::new(create_font(sc(19, s), true, "Microsoft YaHei UI") as usize as u64),
            font_bold: AtomicU64::new(create_font(sc(13, s), true, "Microsoft YaHei UI") as usize as u64),
            font_ui: AtomicU64::new(create_font(sc(13, s), false, "Microsoft YaHei UI") as usize as u64),
            font_small: AtomicU64::new(create_font(sc(12, s), false, "Microsoft YaHei UI") as usize as u64),
            font_mono: AtomicU64::new(create_font(sc(14, s), false, "Consolas") as usize as u64),
            font_tr_in: AtomicU64::new(create_font(sc(15, s), false, "Microsoft YaHei UI") as usize as u64),
            font_tr_out: AtomicU64::new(create_font(sc(15, s), true, "Segoe UI") as usize as u64),
            brush_light_bg: AtomicU64::new(CreateSolidBrush(rgb(247, 249, 253)) as usize as u64),
            brush_white: AtomicU64::new(CreateSolidBrush(rgb(255, 255, 255)) as usize as u64),
            brush_soft_pill: AtomicU64::new(CreateSolidBrush(rgb(230, 232, 236)) as usize as u64),
            brush_dark_card: AtomicU64::new(CreateSolidBrush(rgb(31, 36, 43)) as usize as u64),
            brush_dark_input: AtomicU64::new(CreateSolidBrush(rgb(20, 24, 30)) as usize as u64),
            brush_emerald: AtomicU64::new(CreateSolidBrush(rgb(16, 185, 129)) as usize as u64),
        });
        let _ = APP.set(state.clone());

        let hinst = GetModuleHandleW(null());

        // Hidden Tray/Hotkey Window
        let tray_cls = to_wide("StudyPopTrayClass");
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(tray_wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: state.icon.load(Ordering::Relaxed) as HICON,
            hCursor: null_mut(),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: tray_cls.as_ptr(),
        };
        RegisterClassW(&wc);
        let tray_hwnd = CreateWindowExW(
            0,
            tray_cls.as_ptr(),
            to_wide("HarperWinHidden").as_ptr(),
            0,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            hinst,
            null(),
        );
        state.tray_hwnd.store(tray_hwnd as usize as u64, Ordering::Relaxed);

        // Create UI windows (modern Settings UI is served by control_server; legacy Win32 main window is not created)
        let tr_hwnd = create_translate_bar(hinst);
        let lookup_hwnd = create_lookup_popup(hinst);
        let toast_hwnd = create_toast_window(hinst);
        let bubble_hwnd = create_bubble_window(hinst);
        let _review_popup_hwnd = review_popup::init_review_popup(hinst);
        state.main_hwnd.store(0, Ordering::Relaxed);
        state.tr_hwnd.store(tr_hwnd as usize as u64, Ordering::Relaxed);
        state.lookup_hwnd.store(lookup_hwnd as usize as u64, Ordering::Relaxed);
        state.toast_hwnd.store(toast_hwnd as usize as u64, Ordering::Relaxed);
        state.bubble_hwnd.store(bubble_hwnd as usize as u64, Ordering::Relaxed);

        // Add System Tray Icon
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = tray_hwnd;
        nid.uID = 1;
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_TRAYICON;
        nid.hIcon = create_embedded_small_icon();
        let tip = to_wide("StudyPop (多语种纠错 · 实时翻译 · 定时闪卡)");
        let tip_len = tip.len().min(nid.szTip.len());
        nid.szTip[..tip_len].copy_from_slice(&tip[..tip_len]);
        Shell_NotifyIconW(NIM_ADD, &nid);

        // Register Global Hotkeys
        RegisterHotKey(tray_hwnd, HOTKEY_FIX_ID, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, VK_G as u32);
        RegisterHotKey(tray_hwnd, HOTKEY_OPEN_ID, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, VK_H as u32);
        RegisterHotKey(tray_hwnd, HOTKEY_TRANSLATE_ID, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, VK_T as u32);
        let cfg_init = state.config.lock().map(|c| c.clone()).unwrap_or_default();
        let lk_hk = cfg_init.lookup_hotkey.clone();
        reregister_lookup_hotkey(tray_hwnd, &lk_hk);

        // Scheduled bottom-right review card popup timer
        reset_popup_timer(tray_hwnd, &cfg_init);

        // Install Low-Level Keyboard & Mouse Hooks
        let kb_hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(kb_hook_proc), null_mut(), 0);
        let mouse_hook = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook_proc), null_mut(), 0);
        state.kb_hook.store(kb_hook as usize as u64, Ordering::Relaxed);
        state.mouse_hook.store(mouse_hook as usize as u64, Ordering::Relaxed);

        // Start lightweight embedded Control Center HTTP server (0 extra RAM when window is closed)
        let _ctrl_port = control_server::start_control_server();
        // Start decoupled background static remote version check + optional UTC daily heartbeat
        remote_mgr::start_background_sync();

        if !args.iter().any(|a| a == "--silent") {
            control_server::open_control_center_window();
        }

        show_toast(
            "StudyPop 已启动",
            &format!("• 选中英文按 {} 划词翻译并加入单词/句子本\n• 按 Ctrl+Alt+T 唤出 11 语种输入翻译悬浮条", lk_hk),
            4800,
        );

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if !kb_hook.is_null() {
            UnhookWindowsHookEx(kb_hook);
        }
        if !mouse_hook.is_null() {
            UnhookWindowsHookEx(mouse_hook);
        }
        UnregisterHotKey(tray_hwnd, HOTKEY_FIX_ID);
        UnregisterHotKey(tray_hwnd, HOTKEY_OPEN_ID);
        UnregisterHotKey(tray_hwnd, HOTKEY_TRANSLATE_ID);
        UnregisterHotKey(tray_hwnd, HOTKEY_LOOKUP_ID);
        Shell_NotifyIconW(NIM_DELETE, &nid);
        if !mutex.is_null() {
            CloseHandle(mutex);
        }
    }
}
