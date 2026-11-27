use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::ptr::{copy_nonoverlapping, null, null_mut};
use std::thread;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::Input::Ime::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const HARPER_INJECTED_TAG: usize = 0x48415250; // "HARP"
const CF_UNICODETEXT_U32: u32 = 13;
const WM_IME_CONTROL_U32: u32 = 0x0283;
const IMC_GETCONVERSIONMODE_U: usize = 0x0001;
const IMC_GETOPENSTATUS_U: usize = 0x0005;
const IME_CMODE_NATIVE_U: isize = 0x0001;

pub fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

pub fn get_window_text(hwnd: HWND) -> String {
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

pub fn set_window_text(hwnd: HWND, text: &str) {
    let w = to_wide(text);
    unsafe {
        SetWindowTextW(hwnd, w.as_ptr());
    }
}

pub fn dpi_scale() -> f32 {
    let dpi = unsafe { GetDpiForSystem() };
    if dpi >= 96 {
        (dpi as f32) / 96.0
    } else {
        1.0
    }
}

pub fn sc(px: i32, scale: f32) -> i32 {
    ((px as f32) * scale).round() as i32
}

/// Load the embedded multi-DPI app icon resource (ID 1) for tray & windows, with fallback.
pub fn create_embedded_icon() -> HICON {
    unsafe {
        let hinst = GetModuleHandleW(null());
        let hicon = LoadImageW(
            hinst,
            1 as *const u16,
            IMAGE_ICON,
            0,
            0,
            LR_DEFAULTSIZE | LR_SHARED,
        ) as HICON;
        if !hicon.is_null() {
            return hicon;
        }
    }
    const W: usize = 32;
    const H: usize = 32;
    let mut pixels = vec![0u8; W * H * 4];

    let mut set_px = |x: usize, y: usize, r: u8, g: u8, b: u8, a: u8| {
        if x < W && y < H {
            let row = (H - 1 - y) * W * 4;
            let idx = row + x * 4;
            pixels[idx] = b;
            pixels[idx + 1] = g;
            pixels[idx + 2] = r;
            pixels[idx + 3] = a;
        }
    };

    for y in 0..H {
        for x in 0..W {
            let dx = (6isize - x as isize)
                .max(x as isize - (W as isize - 7))
                .max(0);
            let dy = (6isize - y as isize)
                .max(y as isize - (H as isize - 7))
                .max(0);
            let dist2 = dx * dx + dy * dy;
            if dist2 <= 36 {
                if dist2 >= 25 || x == 0 || x == W - 1 || y == 0 || y == H - 1 {
                    set_px(x, y, 5, 150, 105, 255);
                } else {
                    set_px(x, y, 16, 185, 129, 255);
                }
            }
        }
    }

    for y in 7..25 {
        for x in 8..12 {
            set_px(x, y, 255, 255, 255, 255);
        }
        for x in 20..24 {
            set_px(x, y, 255, 255, 255, 255);
        }
    }
    for y in 14..18 {
        for x in 12..20 {
            set_px(x, y, 255, 255, 255, 255);
        }
    }

    let and_mask = vec![0u8; (W / 8) * H];
    let mut dib = Vec::with_capacity(40 + pixels.len() + and_mask.len());
    dib.extend_from_slice(&40u32.to_le_bytes()); // biSize
    dib.extend_from_slice(&(W as i32).to_le_bytes());
    dib.extend_from_slice(&((H * 2) as i32).to_le_bytes());
    dib.extend_from_slice(&1u16.to_le_bytes()); // planes
    dib.extend_from_slice(&32u16.to_le_bytes()); // bpp
    dib.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    dib.extend_from_slice(&((pixels.len() + and_mask.len()) as u32).to_le_bytes());
    dib.extend_from_slice(&[0u8; 16]);
    dib.extend_from_slice(&pixels);
    dib.extend_from_slice(&and_mask);

    unsafe {
        CreateIconFromResourceEx(
            dib.as_ptr(),
            dib.len() as u32,
            1,
            0x00030000,
            W as i32,
            H as i32,
            0,
        )
    }
}

pub fn is_chinese_ime_active(hwnd: HWND) -> bool {
    if hwnd.is_null() {
        return false;
    }
    unsafe {
        let ime_hwnd = ImmGetDefaultIMEWnd(hwnd);
        if ime_hwnd.is_null() {
            return false;
        }
        let is_open = SendMessageW(ime_hwnd, WM_IME_CONTROL_U32, IMC_GETOPENSTATUS_U, 0);
        if is_open == 0 {
            return false;
        }
        let conv = SendMessageW(ime_hwnd, WM_IME_CONTROL_U32, IMC_GETCONVERSIONMODE_U, 0);
        (conv & IME_CMODE_NATIVE_U) != 0
    }
}

pub fn vk_to_ascii_char(vk_code: u32, scan_code: u32, fg_hwnd: HWND) -> Option<char> {
    unsafe {
        let mut kb_state = [0u8; 256];
        if (GetKeyState(VK_SHIFT as i32) as u16 & 0x8000) != 0 {
            kb_state[VK_SHIFT as usize] = 0x80;
        }
        if (GetKeyState(VK_CAPITAL as i32) as u16 & 0x0001) != 0 {
            kb_state[VK_CAPITAL as usize] = 0x01;
        }
        let mut buf = [0u16; 8];
        let tid = if !fg_hwnd.is_null() {
            GetWindowThreadProcessId(fg_hwnd, null_mut())
        } else {
            0
        };
        let hkl = GetKeyboardLayout(tid);
        let ret = ToUnicodeEx(
            vk_code,
            scan_code,
            kb_state.as_ptr(),
            buf.as_mut_ptr(),
            buf.len() as i32,
            0,
            hkl,
        );
        if ret == 1 {
            let code = buf[0];
            if code >= 32 && code != 127 {
                if let Some(ch) = char::from_u32(code as u32) {
                    if !ch.is_control() {
                        return Some(ch);
                    }
                }
            }
        }
        None
    }
}

pub fn get_caret_or_anchor_rect(fg_hwnd: HWND) -> (i32, i32, i32) {
    unsafe {
        if !fg_hwnd.is_null() {
            let tid = GetWindowThreadProcessId(fg_hwnd, null_mut());
            let mut gui: GUITHREADINFO = std::mem::zeroed();
            gui.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
            if tid != 0 && GetGUIThreadInfo(tid, &mut gui) != 0 {
                if !gui.hwndCaret.is_null()
                    && (gui.rcCaret.right > gui.rcCaret.left
                        || gui.rcCaret.bottom > gui.rcCaret.top)
                {
                    let mut pt_top = POINT {
                        x: gui.rcCaret.left,
                        y: gui.rcCaret.top,
                    };
                    let mut pt_bot = POINT {
                        x: gui.rcCaret.left,
                        y: gui.rcCaret.bottom,
                    };
                    windows_sys::Win32::Graphics::Gdi::ClientToScreen(gui.hwndCaret, &mut pt_top);
                    windows_sys::Win32::Graphics::Gdi::ClientToScreen(gui.hwndCaret, &mut pt_bot);
                    if pt_top.x > 0 || pt_top.y > 0 {
                        return (pt_top.x, pt_top.y, pt_bot.y.max(pt_top.y + 24));
                    }
                }
            }

            let mut rect: RECT = std::mem::zeroed();
            if GetWindowRect(fg_hwnd, &mut rect) != 0 {
                if rect.right - rect.left >= 200 && rect.bottom - rect.top >= 120 {
                    let cx = (rect.left + rect.right) / 2 - 260;
                    let yb = rect.bottom - 150;
                    return (cx, yb - 24, yb);
                }
            }
        }

        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        (pt.x - 100, pt.y - 20, pt.y + 20)
    }
}

pub fn wait_keys_released(timeout_ms: u64) {
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    let keys = [
        VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN, VK_G, VK_H, VK_T, VK_F2, VK_Q, VK_D,
        VK_S, VK_F4,
    ];
    while Instant::now() < deadline {
        let all_up = keys
            .iter()
            .all(|&vk| unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) == 0 });
        if all_up {
            break;
        }
        thread::sleep(Duration::from_millis(15));
    }
    thread::sleep(Duration::from_millis(20));
}

pub fn clean_source_title(raw_title: &str) -> String {
    let t = raw_title.trim();
    if t.is_empty() {
        return String::new();
    }
    // Keep concise source name (e.g. "Obsidian", "Chrome", "Word", or last segment after " - ")
    if let Some(last) = t.rsplit(" - ").next() {
        let s = last.trim();
        if !s.is_empty() && s.chars().count() <= 36 {
            return s.to_string();
        }
    }
    t.chars().take(36).collect()
}

fn make_kb_input(vk: u16, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: HARPER_INJECTED_TAG,
            },
        },
    }
}

pub fn send_ctrl_combo(vk: u16) {
    let inputs = [
        make_kb_input(VK_CONTROL, 0, 0),
        make_kb_input(vk, 0, 0),
        make_kb_input(vk, 0, KEYEVENTF_KEYUP),
        make_kb_input(VK_CONTROL, 0, KEYEVENTF_KEYUP),
    ];
    unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
    }
}

pub fn send_unicode_text(text: &str) {
    if text.is_empty() {
        return;
    }
    let mut inputs = Vec::with_capacity(text.len() * 2);
    for u in text.encode_utf16() {
        inputs.push(make_kb_input(0, u, KEYEVENTF_UNICODE));
        inputs.push(make_kb_input(0, u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
    }
    unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
    }
}

pub fn send_text_diff(original: &str, fixed: &str) {
    let orig_chars: Vec<char> = original.chars().collect();
    let fixed_chars: Vec<char> = fixed.chars().collect();
    let mut prefix = 0;
    let limit = orig_chars.len().min(fixed_chars.len());
    while prefix < limit && orig_chars[prefix] == fixed_chars[prefix] {
        prefix += 1;
    }
    let backspaces = orig_chars.len() - prefix;
    let suffix: String = fixed_chars[prefix..].iter().collect();

    let mut inputs = Vec::with_capacity(backspaces * 2 + suffix.len() * 2);
    for _ in 0..backspaces {
        inputs.push(make_kb_input(VK_BACK, 0, 0));
        inputs.push(make_kb_input(VK_BACK, 0, KEYEVENTF_KEYUP));
    }
    for u in suffix.encode_utf16() {
        inputs.push(make_kb_input(0, u, KEYEVENTF_UNICODE));
        inputs.push(make_kb_input(0, u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
    }
    if !inputs.is_empty() {
        unsafe {
            SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                std::mem::size_of::<INPUT>() as i32,
            );
        }
    }
}

pub fn get_clipboard_text() -> Option<String> {
    for _ in 0..10 {
        unsafe {
            if OpenClipboard(null_mut()) != 0 {
                let res = if IsClipboardFormatAvailable(CF_UNICODETEXT_U32) != 0 {
                    let hdata = GetClipboardData(CF_UNICODETEXT_U32);
                    if !hdata.is_null() {
                        let ptr = GlobalLock(hdata) as *const u16;
                        if !ptr.is_null() {
                            let mut len = 0usize;
                            while *ptr.add(len) != 0 {
                                len += 1;
                            }
                            let slice = std::slice::from_raw_parts(ptr, len);
                            let s = String::from_utf16_lossy(slice);
                            GlobalUnlock(hdata);
                            Some(s)
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                } else {
                    None
                };
                CloseClipboard();
                return res;
            }
        }
        thread::sleep(Duration::from_millis(15));
    }
    None
}

pub fn set_clipboard_text(text: &str) -> bool {
    let wide = to_wide(text);
    let byte_len = wide.len() * 2;
    for _ in 0..10 {
        unsafe {
            if OpenClipboard(null_mut()) != 0 {
                EmptyClipboard();
                let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
                let ok = if !hmem.is_null() {
                    let ptr = GlobalLock(hmem) as *mut u16;
                    if !ptr.is_null() {
                        copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
                        GlobalUnlock(hmem);
                        if SetClipboardData(CF_UNICODETEXT_U32, hmem).is_null() {
                            GlobalFree(hmem);
                            false
                        } else {
                            true
                        }
                    } else {
                        GlobalFree(hmem);
                        false
                    }
                } else {
                    false
                };
                CloseClipboard();
                return ok;
            }
        }
        thread::sleep(Duration::from_millis(15));
    }
    false
}

pub fn wait_clipboard_change(prev_seq: u32, timeout_ms: u64) -> bool {
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    while Instant::now() < deadline {
        if unsafe { GetClipboardSequenceNumber() } != prev_seq {
            thread::sleep(Duration::from_millis(20));
            return true;
        }
        thread::sleep(Duration::from_millis(10));
    }
    false
}
