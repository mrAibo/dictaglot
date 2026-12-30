//! The resident process: one hidden-until-needed window that owns the tray icon, the hotkey and
//! the indicator.
use crate::{
    win::wide,
    worker::{self, Msg, Shared, Status},
};
use std::{cell::RefCell, sync::mpsc, time::Instant, time::SystemTime};
use voice_auto::store;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
    UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};

const WM_TRAY: u32 = WM_APP + 1;
const W: i32 = 560;
const H: i32 = 86;

struct Agent {
    tx: mpsc::Sender<Msg>,
    shared: Shared,
    shown: Status,
    settings: store::Settings,
    stamp: Option<SystemTime>,
    ticks: u32,
}

thread_local!(static AGENT: RefCell<Option<Agent>> = const { RefCell::new(None) });

fn open_settings() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).arg("--settings").spawn();
    }
}

fn hotkey(i: usize) -> (HOT_KEY_MODIFIERS, u16) {
    match i {
        0 => (MOD_CONTROL | MOD_ALT, VK_SPACE),
        1 => (MOD_CONTROL | MOD_SHIFT, VK_SPACE),
        2 => (0, VK_F8),
        _ => (0, VK_F9),
    }
}

fn stamp() -> Option<SystemTime> {
    let dir = store::dir();
    ["settings.txt", "dictionary.txt", "models"]
        .iter()
        .filter_map(|n| std::fs::metadata(dir.join(n)).and_then(|m| m.modified()).ok())
        .max()
}

impl Agent {
    fn read_settings(&mut self, hwnd: HWND) {
        self.stamp = stamp();
        self.settings = store::Settings::parse(
            &std::fs::read_to_string(store::dir().join("settings.txt")).unwrap_or_default(),
        );
        let (mods, key) = hotkey(self.settings.hotkey);
        unsafe {
            UnregisterHotKey(hwnd, 1);
            if RegisterHotKey(hwnd, 1, mods | MOD_NOREPEAT, key as u32) == 0 {
                let mut s = self.shared.lock().unwrap();
                s.note = "Горячая клавиша занята — выберите другую в настройках".into();
                s.note_until = Some(Instant::now() + std::time::Duration::from_secs(8));
            }
        }
        let _ = self.tx.send(Msg::Reload);
    }

    fn tick(&mut self, hwnd: HWND) {
        self.ticks += 1;
        if self.ticks % 20 == 0 && stamp() != self.stamp {
            self.read_settings(hwnd);
        }
        let mut status = self.shared.lock().unwrap().clone();
        if status.note_until.is_some_and(|t| t < Instant::now()) {
            status.note.clear();
        }
        let visible = status.recording || !status.note.is_empty();
        unsafe {
            if visible && status != self.shown {
                if IsWindowVisible(hwnd) == 0 {
                    place(hwnd);
                    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                }
                InvalidateRect(hwnd, std::ptr::null(), 0);
            } else if !visible && IsWindowVisible(hwnd) != 0 {
                ShowWindow(hwnd, SW_HIDE);
            }
        }
        self.shown = status;
    }
}

unsafe fn scale(hwnd: HWND) -> f32 {
    unsafe {
        let dc = GetDC(hwnd);
        let dpi = GetDeviceCaps(dc, LOGPIXELSX as i32);
        ReleaseDC(hwnd, dc);
        dpi.max(96) as f32 / 96.0
    }
}

/// Bottom centre of the work area.
unsafe fn place(hwnd: HWND) {
    unsafe {
        let mut area: RECT = std::mem::zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut area).cast(), 0);
        let k = scale(hwnd);
        let (w, h) = ((W as f32 * k) as i32, (H as f32 * k) as i32);
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            (area.left + area.right - w) / 2,
            area.bottom - h - (24.0 * k) as i32,
            w,
            h,
            SWP_NOACTIVATE,
        );
        SetWindowRgn(hwnd, CreateRoundRectRgn(0, 0, w, h, (24.0 * k) as i32, (24.0 * k) as i32), 1);
    }
}

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    r as u32 | (g as u32) << 8 | (b as u32) << 16
}

unsafe fn fill(dc: HDC, r: RECT, color: COLORREF) {
    unsafe {
        let brush = CreateSolidBrush(color);
        FillRect(dc, &r, brush);
        DeleteObject(brush);
    }
}

unsafe fn text(dc: HDC, s: &str, mut r: RECT, size: i32, color: COLORREF, flags: u32) {
    unsafe {
        let font = CreateFontW(
            -size,
            0,
            0,
            0,
            500,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            0,
            0,
            CLEARTYPE_QUALITY as u32,
            0,
            wide("Segoe UI").as_ptr(),
        );
        let old = SelectObject(dc, font);
        SetTextColor(dc, color);
        SetBkMode(dc, TRANSPARENT as i32);
        let w = wide(s);
        DrawTextW(dc, w.as_ptr(), -1, &mut r, flags | DT_SINGLELINE | DT_NOPREFIX);
        SelectObject(dc, old);
        DeleteObject(font);
    }
}

/// The end of the text, which is what the speaker wants to see.
fn tail(s: &str) -> String {
    let s = s.trim();
    let n = s.chars().count();
    if n <= 62 {
        return s.to_string();
    }
    format!("…{}", s.chars().skip(n - 62).collect::<String>())
}

unsafe fn paint(hwnd: HWND, s: &Status) {
    unsafe {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let screen = BeginPaint(hwnd, &mut ps);
        let k = scale(hwnd);
        let px = |v: i32| (v as f32 * k) as i32;
        let rect = |l: i32, t: i32, r: i32, b: i32| RECT {
            left: px(l),
            top: px(t),
            right: px(r),
            bottom: px(b),
        };
        // draw off screen, then copy: no flicker
        let dc = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, px(W), px(H));
        let old = SelectObject(dc, bmp);
        fill(dc, rect(0, 0, W, H), rgb(24, 24, 32));
        if s.recording {
            fill(dc, rect(18, 18, 30, 30), rgb(255, 82, 99));
            let lang = if s.lang.is_empty() {
                "…".to_string()
            } else {
                s.lang.to_uppercase()
            };
            fill(dc, rect(42, 13, 112, 36), rgb(62, 58, 140));
            text(dc, &lang, rect(42, 13, 112, 36), px(14), rgb(255, 255, 255), DT_CENTER | DT_VCENTER);
            let level = ((s.level * 14.0).sqrt().min(1.0) * 300.0) as i32;
            fill(dc, rect(128, 22, 428, 26), rgb(48, 48, 62));
            fill(dc, rect(128, 22, 128 + level, 26), rgb(112, 255, 214));
            let time = format!("{}:{:02}", s.seconds / 60, s.seconds % 60);
            text(dc, &time, rect(440, 13, W - 18, 36), px(15), rgb(150, 150, 170), DT_RIGHT | DT_VCENTER);
            let words = tail(&s.preview);
            let (line, color) = if words.is_empty() {
                ("Говорите… Esc — отмена".to_string(), rgb(120, 120, 140))
            } else {
                (words, rgb(235, 235, 245))
            };
            text(dc, &line, rect(18, 46, W - 18, 74), px(17), color, DT_RIGHT | DT_VCENTER);
        } else {
            text(dc, &s.note, rect(18, 0, W - 18, H), px(17), rgb(235, 235, 245), DT_CENTER | DT_VCENTER);
        }
        BitBlt(screen, 0, 0, px(W), px(H), dc, 0, 0, SRCCOPY);
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
        EndPaint(hwnd, &ps);
    }
}

unsafe fn tray(hwnd: HWND, action: NOTIFY_ICON_MESSAGE) {
    unsafe {
        let mut data: NOTIFYICONDATAW = std::mem::zeroed();
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = hwnd;
        data.uID = 1;
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        data.uCallbackMessage = WM_TRAY;
        data.hIcon = LoadIconW(GetModuleHandleW(std::ptr::null()), 1 as *const u16);
        for (d, s) in data.szTip.iter_mut().zip(wide("Voice Auto")) {
            *d = s;
        }
        Shell_NotifyIconW(action, &data);
    }
}

unsafe fn menu(hwnd: HWND) {
    unsafe {
        let menu = CreatePopupMenu();
        for (id, label) in [
            (1, "Начать / остановить диктовку"),
            (2, "Скопировать последний текст"),
            (3, "Настройки…"),
            (4, "Выход"),
        ] {
            AppendMenuW(menu, MF_STRING, id, wide(label).as_ptr());
        }
        let mut p = POINT { x: 0, y: 0 };
        GetCursorPos(&mut p);
        // needed so that the menu closes on a click elsewhere
        SetForegroundWindow(hwnd);
        TrackPopupMenu(menu, TPM_RIGHTBUTTON, p.x, p.y, 0, hwnd, std::ptr::null());
        DestroyMenu(menu);
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // try_borrow: Windows may call back into this while a message is being handled
    let with = |f: &mut dyn FnMut(&mut Agent)| {
        AGENT.with(|a| {
            if let Ok(mut a) = a.try_borrow_mut() {
                if let Some(a) = a.as_mut() {
                    f(a);
                }
            }
        })
    };
    unsafe {
        match msg {
            WM_HOTKEY => with(&mut |a| {
                let recording = a.shared.lock().unwrap().recording;
                let msg = if a.settings.hold && !recording {
                    Msg::Hold(hotkey(a.settings.hotkey).1)
                } else {
                    Msg::Toggle
                };
                let _ = a.tx.send(msg);
            }),
            WM_TIMER => with(&mut |a| a.tick(hwnd)),
            WM_PAINT => {
                let status = AGENT.with(|a| {
                    a.try_borrow().ok().and_then(|a| a.as_ref().map(|a| a.shown.clone()))
                });
                paint(hwnd, &status.unwrap_or_default());
            }
            WM_TRAY if lp as u32 == WM_LBUTTONUP => open_settings(),
            WM_TRAY if lp as u32 == WM_RBUTTONUP => menu(hwnd),
            WM_COMMAND => match wp & 0xffff {
                // from the menu the focus is on us, so give it back before typing
                1 => with(&mut |a| {
                    ShowWindow(hwnd, SW_HIDE);
                    let _ = a.tx.send(Msg::Toggle);
                }),
                2 => with(&mut |a| {
                    let _ = a.tx.send(Msg::CopyLast);
                }),
                3 => open_settings(),
                4 => {
                    tray(hwnd, NIM_DELETE);
                    PostQuitMessage(0);
                }
                _ => {}
            },
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        0
    }
}

pub fn run() {
    unsafe {
        SetProcessDPIAware();
        CreateMutexW(std::ptr::null(), 0, wide("Local\\VoiceAutoAgent").as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            open_settings();
            return;
        }
        let instance = GetModuleHandleW(std::ptr::null());
        let class = wide("VoiceAutoAgent");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            ..std::mem::zeroed()
        };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED,
            class.as_ptr(),
            wide("Voice Auto").as_ptr(),
            WS_POPUP,
            0,
            0,
            W,
            H,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        SetLayeredWindowAttributes(hwnd, 0, 240, LWA_ALPHA);

        let (tx, rx) = mpsc::channel();
        let shared = Shared::default();
        let first = !store::dir().join("settings.txt").exists();
        let mut agent = Agent {
            tx: tx.clone(),
            shared: shared.clone(),
            shown: Status::default(),
            settings: Default::default(),
            stamp: None,
            ticks: 0,
        };
        std::thread::Builder::new()
            .name("recognition".into())
            .stack_size(12 * 1024 * 1024)
            .spawn(move || worker::run(rx, tx, shared))
            .expect("thread");
        agent.read_settings(hwnd);
        AGENT.with(|a| *a.borrow_mut() = Some(agent));
        tray(hwnd, NIM_ADD);
        SetTimer(hwnd, 1, 50, None);
        if first {
            open_settings();
        }
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
