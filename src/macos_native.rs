//! Safe Rust FFI wrappers around `src/macos_bridge.m` (AppKit / CoreGraphics / Accessibility).

#![allow(dead_code)]

use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int, c_void};

pub type SpKeyCallback =
    extern "C" fn(event_kind: c_int, keycode: u16, flags: u64, utf8_chars: *const c_char) -> c_int;

pub const FLAG_SHIFT: u64 = 0x0002_0000;
pub const FLAG_CTRL: u64 = 0x0004_0000;
pub const FLAG_ALT: u64 = 0x0008_0000;
pub const FLAG_CMD: u64 = 0x0010_0000;

extern "C" {
    fn sp_macos_free_str(p: *mut c_char);
    fn sp_macos_check_accessibility(prompt: c_int) -> c_int;
    fn sp_macos_remember_frontmost_app();
    fn sp_macos_activate_last_external_app();
    fn sp_macos_frontmost_app_name() -> *mut c_char;
    fn sp_macos_mouse_location(out_x: *mut f64, out_y: *mut f64);
    fn sp_macos_configure_floating_panel(ns_window_ptr: *mut c_void);
    fn sp_macos_copy_selection() -> *mut c_char;
    fn sp_macos_paste_text(utf8_text: *const c_char, backspace_count: c_int, activate_prev: c_int);
    fn sp_macos_set_clipboard(utf8_text: *const c_char);
    fn sp_macos_available_spell_langs() -> *mut c_char;
    fn sp_macos_check_spelling_json(
        utf8_text: *const c_char,
        utf8_lang: *const c_char,
    ) -> *mut c_char;
    fn sp_macos_start_event_tap(cb: SpKeyCallback) -> c_int;
}

unsafe fn take_c_string(ptr: *mut c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let s = CStr::from_ptr(ptr).to_string_lossy().into_owned();
    sp_macos_free_str(ptr);
    s
}

pub fn check_accessibility(prompt: bool) -> bool {
    unsafe { sp_macos_check_accessibility(if prompt { 1 } else { 0 }) != 0 }
}

pub fn remember_frontmost_app() {
    unsafe { sp_macos_remember_frontmost_app() }
}

pub fn activate_last_external_app() {
    unsafe { sp_macos_activate_last_external_app() }
}

pub fn frontmost_app_name() -> String {
    unsafe { take_c_string(sp_macos_frontmost_app_name()) }
}

pub fn mouse_location() -> (f64, f64) {
    let mut x = 400.0f64;
    let mut y = 260.0f64;
    unsafe {
        sp_macos_mouse_location(&mut x, &mut y);
    }
    (x, y)
}

pub fn configure_floating_panel(ns_window_ptr: *mut c_void) {
    if !ns_window_ptr.is_null() {
        unsafe { sp_macos_configure_floating_panel(ns_window_ptr) }
    }
}

pub fn copy_selection() -> String {
    unsafe { take_c_string(sp_macos_copy_selection()) }
}

pub fn paste_text(text: &str, backspace_count: i32, activate_prev: bool) {
    if let Ok(c) = CString::new(text) {
        unsafe {
            sp_macos_paste_text(c.as_ptr(), backspace_count, if activate_prev { 1 } else { 0 });
        }
    }
}

pub fn set_clipboard(text: &str) {
    if let Ok(c) = CString::new(text) {
        unsafe {
            sp_macos_set_clipboard(c.as_ptr());
        }
    }
}

pub fn available_spell_langs() -> Vec<String> {
    let raw = unsafe { take_c_string(sp_macos_available_spell_langs()) };
    raw.split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

pub fn check_spelling_json(text: &str, lang: &str) -> String {
    let Ok(ct) = CString::new(text) else {
        return "[]".to_string();
    };
    let Ok(cl) = CString::new(lang) else {
        return "[]".to_string();
    };
    unsafe { take_c_string(sp_macos_check_spelling_json(ct.as_ptr(), cl.as_ptr())) }
}

pub fn start_event_tap(cb: SpKeyCallback) -> bool {
    unsafe { sp_macos_start_event_tap(cb) != 0 }
}

/// Convert a StudyPop hotkey string (e.g. "Ctrl+Q", "Alt+Q", "Ctrl+Shift+D", "F3")
/// into `(ctrl, alt, shift, cmd, mac_vk_code)`.
pub fn parse_macos_hotkey(name: &str) -> (bool, bool, bool, bool, u16) {
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut cmd = false;
    let mut key: Option<u16> = None;

    for raw in name.split('+') {
        let up = raw.trim().to_ascii_uppercase();
        match up.as_str() {
            "CTRL" | "CONTROL" => ctrl = true,
            "ALT" | "OPT" | "OPTION" => alt = true,
            "SHIFT" => shift = true,
            "CMD" | "COMMAND" | "WIN" | "META" => cmd = true,
            "A" => key = Some(0),
            "S" => key = Some(1),
            "D" => key = Some(2),
            "F" => key = Some(3),
            "H" => key = Some(4),
            "G" => key = Some(5),
            "Z" => key = Some(6),
            "X" => key = Some(7),
            "C" => key = Some(8),
            "V" => key = Some(9),
            "B" => key = Some(11),
            "Q" => key = Some(12),
            "W" => key = Some(13),
            "E" => key = Some(14),
            "R" => key = Some(15),
            "Y" => key = Some(16),
            "T" => key = Some(17),
            "1" => key = Some(18),
            "2" => key = Some(19),
            "3" => key = Some(20),
            "4" => key = Some(21),
            "6" => key = Some(22),
            "5" => key = Some(23),
            "9" => key = Some(25),
            "7" => key = Some(26),
            "8" => key = Some(28),
            "0" => key = Some(29),
            "O" => key = Some(31),
            "U" => key = Some(32),
            "I" => key = Some(34),
            "P" => key = Some(35),
            "L" => key = Some(37),
            "J" => key = Some(38),
            "K" => key = Some(40),
            "N" => key = Some(45),
            "M" => key = Some(46),
            "SPACE" => key = Some(49),
            "`" => key = Some(50),
            "F1" => key = Some(122),
            "F2" => key = Some(120),
            "F3" => key = Some(99),
            "F4" => key = Some(118),
            "F5" => key = Some(96),
            "F6" => key = Some(97),
            "F7" => key = Some(98),
            "F8" => key = Some(100),
            "F9" => key = Some(101),
            "F10" => key = Some(109),
            "F11" => key = Some(103),
            "F12" => key = Some(111),
            _ => {}
        }
    }

    match key {
        Some(vk) => (ctrl, alt, shift, cmd, vk),
        None => (true, false, false, false, 12), // Default Ctrl+Q
    }
}
