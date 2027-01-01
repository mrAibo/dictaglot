//! Small helpers over WinAPI. `unix.rs` has the same functions for the other systems.
use eframe::egui;
use dictaglot::{
    store::Hotkey,
    text,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GlobalFree, HANDLE, HWND},
    Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
    System::{DataExchange::*, Memory::*, Registry::*, Threading::*},
    UI::{
        Input::KeyboardAndMouse::*,
        WindowsAndMessaging::*,
    },
};

pub type Window = HWND;

pub const PASTE: [&str; 3] = ["Paste the text with Ctrl+V", "Text mit Strg+V einfügen", "Вставьте текст: Ctrl+V"];
/// Segoe UI, as the rest of Windows: regular and bold.
pub const FONTS: [&str; 2] = ["segoeui.ttf", "seguisb.ttf"];

/// From the settings window: 1 while the user chooses a hotkey, which must not start a recording; then 0.
pub const WM_CHOOSING: u32 = WM_APP + 2;
pub const CLASS: &str = "DictaglotAgent";

pub fn font_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or_default()).join("Fonts")
}

/// The East Asian fonts.
pub fn extra_fonts(langs: &[String]) -> &'static [&'static str] {
    let asian = langs.iter().any(|l| l.starts_with("zh") || matches!(l.as_str(), "yue" | "ja" | "ko"));
    if asian { &["msyh.ttc", "malgun.ttf"] } else { &[] }
}

/// While the user chooses a hotkey the agent must not act on the old one.
pub fn tell_agent(choosing: bool) {
    unsafe {
        let agent = FindWindowW(wide(CLASS).as_ptr(), std::ptr::null());
        if !agent.is_null() {
            PostMessageW(agent, WM_CHOOSING, choosing as usize, 0);
        }
    }
}

/// Brings the window with one of these titles to the front, if it is open.
pub fn raise(titles: &[&str]) -> bool {
    titles.iter().any(|title| unsafe {
        let open = FindWindowW(std::ptr::null(), wide(title).as_ptr());
        if !open.is_null() {
            ShowWindow(open, SW_RESTORE);
            SetForegroundWindow(open);
        }
        !open.is_null()
    })
}

/// Windows finds the window by itself.
pub fn listen_raise(_: &[&str], _: &egui::Context) {}

/// What the user must know or do on this system.
pub fn system_note() -> Option<String> {
    None
}

pub fn refusal() -> &'static str {
    text::t(["The window refuses input", "Das Fenster nimmt keine Eingaben an", "Окно не принимает ввод"])
}

/// The key that is down, modifiers and mouse buttons aside.
pub fn pressed_key(_: &egui::Context) -> Option<u16> {
    let modifier = |key: &u16| matches!(key, 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5);
    (0x08..=0xFE).filter(|key| !modifier(key)).find(|&key| down(key))
}

/// The modifiers that are down, as in `Hotkey`.
pub fn modifiers(_: &egui::Context) -> u32 {
    [(VK_MENU, 1), (VK_CONTROL, 2), (VK_SHIFT, 4), (VK_LWIN, 8), (VK_RWIN, 8)]
        .into_iter()
        .filter(|(key, _)| down(*key))
        .fold(0, |sum, (_, bit)| sum | bit)
}

pub fn hotkey_name(h: Hotkey) -> String {
    let mods = [(2, "Ctrl + "), (1, "Alt + "), (4, "Shift + "), (8, "Win + ")];
    let mut name: String = mods.iter().filter(|m| h.mods & m.0 != 0).map(|m| m.1).collect();
    match h.key {
        VK_SPACE => name.push_str("Space"),
        VK_F1..=VK_F24 => name.push_str(&format!("F{}", h.key - VK_F1 + 1)),
        VK_0..=VK_9 | VK_A..=VK_Z => name.push(h.key as u8 as char),
        VK_PAUSE => name.push_str("Pause"),
        _ => {
            let mut buf = [0u16; 32];
            let n = unsafe {
                let scan = MapVirtualKeyW(h.key as u32, MAPVK_VK_TO_VSC_EX);
                let extended = (scan >> 8 != 0) as u32;
                GetKeyNameTextW(((scan & 0xFF) << 16 | extended << 24) as i32, buf.as_mut_ptr(), buf.len() as i32)
            };
            match n {
                1.. => name.push_str(&String::from_utf16_lossy(&buf[..n as usize])),
                _ => name.push_str(&format!("#{}", h.key)),
            }
        }
    }
    name
}

/// Whether no other program has taken the hotkey.
pub fn hotkey_free(h: Hotkey) -> bool {
    unsafe {
        let free = RegisterHotKey(std::ptr::null_mut(), 1, h.mods, h.key as u32) != 0;
        if free {
            UnregisterHotKey(std::ptr::null_mut(), 1);
        }
        free
    }
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub fn foreground() -> HWND {
    unsafe { GetForegroundWindow() }
}

pub fn down(key: u16) -> bool {
    unsafe { GetAsyncKeyState(key as i32) < 0 }
}

pub fn modifiers_down() -> bool {
    [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN]
        .into_iter()
        .any(down)
}

/// Whether a process runs as administrator; None if we may not even ask.
fn elevated(process: HANDLE) -> Option<bool> {
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let mut info = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let size = size_of::<TOKEN_ELEVATION>() as u32;
        let ok = GetTokenInformation(token, TokenElevation, (&raw mut info).cast(), size, &mut 0);
        CloseHandle(token);
        (ok != 0).then_some(info.TokenIsElevated != 0)
    }
}

/// Windows drops input sent to an administrator's window, and SendInput does not report it.
pub fn refuses_input(window: HWND) -> bool {
    unsafe {
        if elevated(GetCurrentProcess()) == Some(true) {
            return false;
        }
        let mut id = 0;
        GetWindowThreadProcessId(window, &mut id);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
        if process.is_null() {
            return true;
        }
        let refuses = elevated(process) != Some(false);
        CloseHandle(process);
        refuses
    }
}

/// Types `text` into the focused window. "\u{8}" is Backspace; a new line is Shift+Enter, because
/// Enter alone would send the message in a chat.
pub fn type_text(text: &str) -> bool {
    let event = |key: u16, unit: u16, flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: key, wScan: unit, dwFlags: flags, time: 0, dwExtraInfo: 0 },
        },
    };
    let press = |key: u16, flags| event(key, unsafe { MapVirtualKeyW(key as u32, MAPVK_VK_TO_VSC) } as u16, flags);
    let inputs: Vec<INPUT> = text
        .encode_utf16()
        .flat_map(|unit| match unit {
            0x8 => vec![press(VK_BACK, 0), press(VK_BACK, KEYEVENTF_KEYUP)],
            0xA => vec![
                press(VK_SHIFT, 0),
                press(VK_RETURN, 0),
                press(VK_RETURN, KEYEVENTF_KEYUP),
                press(VK_SHIFT, KEYEVENTF_KEYUP),
            ],
            _ => vec![event(0, unit, KEYEVENTF_UNICODE), event(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)],
        })
        .collect();
    let sent = unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            size_of::<INPUT>() as i32,
        )
    };
    sent as usize == inputs.len()
}

pub fn copy(text: &str) -> bool {
    const CF_UNICODETEXT: u32 = 13;
    let data = wide(text);
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return false;
        }
        EmptyClipboard();
        let mem = GlobalAlloc(GMEM_MOVEABLE, data.len() * 2);
        let mut ok = false;
        if !mem.is_null() {
            let dst = GlobalLock(mem) as *mut u16;
            if !dst.is_null() {
                dst.copy_from_nonoverlapping(data.as_ptr(), data.len());
                GlobalUnlock(mem);
                ok = !SetClipboardData(CF_UNICODETEXT, mem).is_null();
            }
            // on success the clipboard owns the memory
            if !ok {
                GlobalFree(mem);
            }
        }
        CloseClipboard();
        ok
    }
}

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

pub fn autostart() -> bool {
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(RUN).as_ptr(),
            wide("Dictaglot").as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        ) == 0
    }
}

pub fn set_autostart(on: bool) -> bool {
    unsafe {
        if !on {
            return RegDeleteKeyValueW(
                HKEY_CURRENT_USER,
                wide(RUN).as_ptr(),
                wide("Dictaglot").as_ptr(),
            ) == 0;
        }
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        let value = wide(&format!("\"{}\"", exe.display()));
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            wide(RUN).as_ptr(),
            wide("Dictaglot").as_ptr(),
            REG_SZ,
            value.as_ptr().cast(),
            (value.len() * 2) as u32,
        ) == 0
    }
}
