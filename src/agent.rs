//! The resident process: one hidden-until-needed window that owns the tray icon, the hotkeys and
//! the indicator.
use crate::{
    win::{self, foreground, wide},
    worker::{self, Msg, Shared, Stage, Status},
};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    sync::mpsc,
    time::{Duration, Instant, SystemTime},
};
use voice_auto::{
    store::{self, Hotkey},
    text::t,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
    UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};

const WM_TRAY: u32 = WM_APP + 1;
/// From the settings window: 1 while the user chooses a hotkey, which must not start a recording; then 0.
pub const WM_CHOOSING: u32 = WM_APP + 2;
pub const CLASS: &str = "VoiceAutoAgent";
const HOTKEY: i32 = 1;
const ESCAPE: i32 = 2;
const W: i32 = 520;
const H: i32 = 84;
/// Bars of the level history, one per redraw.
const BARS: usize = 54;

// 0xRRGGBB
const BACK: u32 = 0x16161F;
const EDGE: u32 = 0x353547;
const TEXT: u32 = 0xF0F0F8;
const DIM: u32 = 0x9A9AB2;
const ACCENT: u32 = 0x635BFF;
const MINT: u32 = 0x70FFD6;
const RED: u32 = 0xFF5263;
const AMBER: u32 = 0xFFB84D;

struct Agent {
    tx: mpsc::Sender<Msg>,
    shared: Shared,
    shown: Status,
    settings: store::Settings,
    stamp: Option<SystemTime>,
    checked: Instant,
    levels: VecDeque<f32>,
    /// Esc is ours while a recording can be cancelled.
    escape: bool,
    /// The window the user worked in before the tray took the focus.
    window: HWND,
}

thread_local! {
    static AGENT: RefCell<Option<Agent>> = const { RefCell::new(None) };
    /// The message Explorer sends when it (re)starts and has lost our icon.
    static TASKBAR: Cell<u32> = const { Cell::new(0) };
}

/// Opens "--window" or "--settings".
pub fn open(window: &str) {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).arg(window).spawn();
    }
}

fn stamp() -> Option<SystemTime> {
    let dir = store::dir();
    [store::SETTINGS, store::DICTIONARY, "models"]
        .iter()
        .filter_map(|n| std::fs::metadata(dir.join(n)).and_then(|m| m.modified()).ok())
        .max()
}

/// The tray and its popups take the focus on a click; nobody dictates into them.
fn is_shell(window: HWND) -> bool {
    let mut name = [0u16; 64];
    let n = unsafe { GetClassNameW(window, name.as_mut_ptr(), name.len() as i32) };
    matches!(
        String::from_utf16_lossy(&name[..n.max(0) as usize]).as_str(),
        "" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "NotifyIconOverflowWindow" | "TopLevelWindowForOverflowXamlIsland"
    )
}

impl Agent {
    fn read_settings(&mut self, hwnd: HWND) {
        self.stamp = stamp();
        self.settings = store::Settings::load();
        win::apply_language(&self.settings);
        let Hotkey { mods, key } = self.settings.hotkey;
        unsafe {
            UnregisterHotKey(hwnd, HOTKEY);
            if RegisterHotKey(hwnd, HOTKEY, mods | MOD_NOREPEAT, key as u32) == 0 {
                self.shared.lock().unwrap().say(Err(t([
                    "The hotkey is taken, choose another in the settings",
                    "Das Tastenkürzel ist belegt, wählen Sie ein anderes",
                    "Горячая клавиша занята, выберите другую",
                ])));
            }
        }
        let _ = self.tx.send(Msg::Reload);
    }

    /// Starts or stops a recording.
    fn toggle(&mut self, hwnd: HWND, held: Option<u16>) {
        let mut status = self.shared.lock().unwrap();
        let msg = match status.stage {
            Stage::Finishing => return,
            Stage::Starting | Stage::Recording => Msg::Toggle,
            Stage::Idle => {
                // shown at once, even if the models are still loading
                *status = Status { stage: Stage::Starting, ..Default::default() };
                held.map_or(Msg::Toggle, Msg::Hold)
            }
        };
        drop(status);
        let _ = self.tx.send(msg);
        self.tick(hwnd);
    }

    fn tick(&mut self, hwnd: HWND) {
        if self.checked.elapsed() > Duration::from_secs(1) {
            self.checked = Instant::now();
            if stamp() != self.stamp {
                self.read_settings(hwnd);
                unsafe { tray(hwnd, NIM_MODIFY, self.settings.hotkey) };
            }
        }
        let front = foreground();
        if front != hwnd && !is_shell(front) {
            self.window = front;
        }
        let mut status = self.shared.lock().unwrap().clone();
        if status.note_until.is_some_and(|t| t < Instant::now()) {
            status.note.clear();
        }
        let escape = matches!(status.stage, Stage::Starting | Stage::Recording);
        if status.stage == Stage::Recording {
            self.levels.pop_front();
            self.levels.push_back(status.level);
        } else if status.stage == Stage::Starting {
            self.levels = vec![0.0; BARS].into();
        }
        let visible = status.stage != Stage::Idle || !status.note.is_empty();
        unsafe {
            if escape != self.escape {
                self.escape = escape;
                if escape {
                    RegisterHotKey(hwnd, ESCAPE, MOD_NOREPEAT, VK_ESCAPE as u32);
                } else {
                    UnregisterHotKey(hwnd, ESCAPE);
                }
            }
            let shown = IsWindowVisible(hwnd) != 0;
            if visible && (!shown || status != self.shown || status.stage == Stage::Recording) {
                if !shown {
                    place(hwnd, self.window);
                }
                draw(hwnd, &status, &self.levels);
            }
            if visible != shown {
                ShowWindow(hwnd, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });
                // nothing moves while the indicator is hidden, so let the processor sleep
                SetTimer(hwnd, 1, if visible { 33 } else { 200 }, None);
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

/// Bottom centre of the screen the user works on.
unsafe fn place(hwnd: HWND, near: HWND) {
    unsafe {
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(MonitorFromWindow(near, MONITOR_DEFAULTTOPRIMARY), &mut info);
        let area = info.rcWork;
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
    }
}

/// How much of the pixel (x, y) a rounded box covers, 0..1: this is what makes the edges smooth.
fn cover(x: usize, y: usize, [l, t, r, b]: [f32; 4], radius: f32) -> f32 {
    let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
    let dx = (l + radius - x).max(x - r + radius);
    let dy = (t + radius - y).max(y - b + radius);
    let outside = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius;
    (0.5 - outside).clamp(0.0, 1.0)
}

fn mix(under: u32, over: u32, part: f32) -> u32 {
    [16, 8, 0].into_iter().fold(0, |c, shift| {
        let (a, b) = ((under >> shift & 255) as f32, (over >> shift & 255) as f32);
        c | ((a + (b - a) * part) as u32) << shift
    })
}

/// The picture of the indicator: `k` screen pixels per unit.
struct Canvas<'a> {
    dc: HDC,
    pixels: &'a mut [u32],
    width: usize,
    k: f32,
}

impl Canvas<'_> {
    fn shape(&mut self, area: [f32; 4], radius: f32, color: u32) {
        let area = area.map(|v| v * self.k);
        let [l, t, r, b] = area;
        for y in t.max(0.0) as usize..(b.ceil() as usize).min(self.pixels.len() / self.width) {
            for x in l.max(0.0) as usize..(r.ceil() as usize).min(self.width) {
                let p = &mut self.pixels[y * self.width + x];
                *p = mix(*p, color, cover(x, y, area, radius * self.k));
            }
        }
    }

    /// Text that does not fit loses its beginning: the speaker wants to see the end.
    fn text(&mut self, s: &str, [l, t, r, b]: [i32; 4], size: i32, color: u32, align: u32) {
        let px = |v: i32| (v as f32 * self.k) as i32;
        let mut area = RECT { left: px(l), top: px(t), right: px(r), bottom: px(b) };
        let s = wide(s);
        unsafe {
            let face = wide("Segoe UI");
            let quality = CLEARTYPE_QUALITY as u32;
            let font = CreateFontW(-px(size), 0, 0, 0, 500, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, quality, 0, face.as_ptr());
            let old = SelectObject(self.dc, font);
            SetTextColor(self.dc, color >> 16 & 0xFF | color & 0xFF00 | (color & 0xFF) << 16);
            SetBkMode(self.dc, TRANSPARENT as i32);
            let flags = DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER;
            let mut size = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            DrawTextW(self.dc, s.as_ptr(), -1, &mut size, flags | DT_CALCRECT);
            let align = if size.right > area.right - area.left { DT_RIGHT } else { align };
            DrawTextW(self.dc, s.as_ptr(), -1, &mut area, flags | align);
            SelectObject(self.dc, old);
            DeleteObject(font);
            GdiFlush();
        }
    }
}

/// The end of the text, a little more than fits.
fn tail(s: &str) -> &str {
    let s = s.trim();
    s.char_indices().rev().nth(80).map_or(s, |(i, _)| &s[i..])
}

fn picture(c: &mut Canvas, s: &Status, levels: &VecDeque<f32>) {
    let (w, h) = (W as f32, H as f32);
    c.shape([0.0, 0.0, w, h], 0.0, EDGE);
    c.shape([1.0, 1.0, w - 1.0, h - 1.0], 19.0, BACK);
    let dot = |c: &mut Canvas, y: f32, color| c.shape([20.0, y - 5.0, 30.0, y + 5.0], 5.0, color);
    if s.stage != Stage::Recording {
        let (color, line) = match s.stage {
            Stage::Starting => (AMBER, t(["Getting ready…", "Einen Moment…", "Готовлюсь слушать…"])),
            Stage::Finishing => (ACCENT, t(["Writing the last words…", "Die letzten Wörter…", "Дописываю последние слова…"])),
            _ => (if s.problem { RED } else { MINT }, s.note.as_str()),
        };
        dot(c, h / 2.0, color);
        c.text(line, [42, 0, W - 20, H], 16, TEXT, DT_LEFT);
        return;
    }
    dot(c, 27.0, RED);
    c.shape([42.0, 16.0, 92.0, 38.0], 11.0, ACCENT);
    let lang = if s.lang.is_empty() { "…".into() } else { s.lang[..s.lang.find(['-', '_']).unwrap_or(s.lang.len())].to_uppercase() };
    c.text(&lang, [42, 16, 92, 38], 13, 0xFFFFFF, DT_CENTER);
    for (i, level) in levels.iter().enumerate() {
        let (x, tall) = (108.0 + i as f32 * 6.0, 1.5 + level * 10.5);
        let fresh = i as f32 / BARS as f32;
        c.shape([x, 27.0 - tall, x + 3.0, 27.0 + tall], 1.5, mix(EDGE, MINT, 0.25 + 0.75 * fresh));
    }
    let time = format!("{}:{:02}", s.seconds / 60, s.seconds % 60);
    c.text(&time, [440, 16, W - 20, 38], 14, DIM, DT_RIGHT);
    match tail(&s.preview) {
        "" => c.text(t(["Speak. Esc cancels", "Sprechen Sie. Esc bricht ab", "Говорите. Esc — отменить"]), [20, 46, W - 20, 74], 16, DIM, DT_LEFT),
        words => c.text(words, [20, 46, W - 20, 74], 16, TEXT, DT_LEFT),
    }
}

unsafe fn draw(hwnd: HWND, s: &Status, levels: &VecDeque<f32>) {
    unsafe {
        let k = scale(hwnd);
        let (w, h) = ((W as f32 * k) as i32, (H as f32 * k) as i32);
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h; // top row first
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut bits = std::ptr::null_mut();
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        if !bmp.is_null() {
            let old = SelectObject(dc, bmp);
            let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (w * h) as usize);
            picture(&mut Canvas { dc, pixels: &mut *pixels, width: w as usize, k }, s, levels);
            // GDI knows no transparency, so the round corners are cut out last
            let area = [0.0, 0.0, w as f32, h as f32];
            for (i, p) in pixels.iter_mut().enumerate() {
                let a = cover(i % w as usize, i / w as usize, area, 20.0 * k);
                *p = mix(0, *p, a) | ((a * 255.0) as u32) << 24;
            }
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 245,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let (size, from) = (SIZE { cx: w, cy: h }, POINT { x: 0, y: 0 });
            UpdateLayeredWindow(hwnd, std::ptr::null_mut(), std::ptr::null(), &size, dc, &from, 0, &blend, ULW_ALPHA);
            SelectObject(dc, old);
            DeleteObject(bmp);
        }
        DeleteDC(dc);
    }
}

unsafe fn tray(hwnd: HWND, action: NOTIFY_ICON_MESSAGE, hotkey: Hotkey) {
    unsafe {
        let mut data: NOTIFYICONDATAW = std::mem::zeroed();
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = hwnd;
        data.uID = 1;
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        data.uCallbackMessage = WM_TRAY;
        data.hIcon = LoadIconW(GetModuleHandleW(std::ptr::null()), 1 as *const u16);
        for (d, s) in data.szTip.iter_mut().zip(wide(&format!("Voice Auto: {}", win::hotkey_name(hotkey)))) {
            *d = s;
        }
        Shell_NotifyIconW(action, &data);
    }
}

unsafe fn menu(hwnd: HWND, stage: Stage, hotkey: Hotkey) {
    unsafe {
        let start = if stage == Stage::Idle {
            t(["Start dictation", "Diktat starten", "Начать диктовку"])
        } else {
            t(["Finish dictation", "Diktat beenden", "Закончить диктовку"])
        };
        let menu = CreatePopupMenu();
        for (id, label) in [
            // after the tab: the key, at the right edge
            (1, format!("{start}\t{}", win::hotkey_name(hotkey)).as_str()),
            (2, t(["Copy the last text", "Letzten Text kopieren", "Скопировать последний текст"])),
            (5, t(["Open Voice Auto", "Voice Auto öffnen", "Открыть Voice Auto"])),
            (3, t(["Settings…", "Einstellungen…", "Настройки…"])),
            (4, t(["Quit", "Beenden", "Выход"])),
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
            WM_HOTKEY if wp as i32 == ESCAPE => with(&mut |a| a.shared.lock().unwrap().cancel = true),
            WM_HOTKEY => with(&mut |a| {
                let held = a.settings.hold.then_some(a.settings.hotkey.key);
                a.toggle(hwnd, held);
            }),
            WM_TIMER => with(&mut |a| a.tick(hwnd)),
            WM_TRAY if lp as u32 == WM_LBUTTONUP => open("--window"),
            WM_TRAY if lp as u32 == WM_RBUTTONUP => {
                let mut state = None;
                with(&mut |a| state = Some((a.shared.lock().unwrap().stage, a.settings.hotkey)));
                if let Some((stage, hotkey)) = state {
                    menu(hwnd, stage, hotkey);
                }
            }
            WM_COMMAND => match wp & 0xffff {
                // from the menu the focus is on us, so give it back before typing
                1 => with(&mut |a| {
                    SetForegroundWindow(a.window);
                    a.toggle(hwnd, None);
                }),
                2 => with(&mut |a| {
                    let _ = a.tx.send(Msg::CopyLast);
                }),
                3 => open("--settings"),
                5 => open("--window"),
                4 => {
                    tray(hwnd, NIM_DELETE, store::Settings::default().hotkey);
                    PostQuitMessage(0);
                }
                _ => {}
            },
            WM_CHOOSING if wp == 1 => {
                UnregisterHotKey(hwnd, HOTKEY);
            }
            WM_CHOOSING => with(&mut |a| {
                a.read_settings(hwnd);
                tray(hwnd, NIM_MODIFY, a.settings.hotkey);
            }),
            _ if msg == TASKBAR.get() => with(&mut |a| tray(hwnd, NIM_ADD, a.settings.hotkey)),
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
            open("--window");
            return;
        }
        let instance = GetModuleHandleW(std::ptr::null());
        let class = wide(CLASS);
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
            wide("Voice Auto Agent").as_ptr(),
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
        TASKBAR.set(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));

        let (tx, rx) = mpsc::channel();
        let shared = Shared::default();
        let first = !store::dir().join(store::SETTINGS).exists();
        let mut agent = Agent {
            tx: tx.clone(),
            shared: shared.clone(),
            shown: Status::default(),
            settings: Default::default(),
            stamp: None,
            checked: Instant::now(),
            levels: VecDeque::new(),
            escape: false,
            window: foreground(),
        };
        std::thread::Builder::new()
            .name("recognition".into())
            .stack_size(12 * 1024 * 1024)
            .spawn(move || worker::run(rx, tx, shared))
            .expect("thread");
        agent.read_settings(hwnd);
        tray(hwnd, NIM_ADD, agent.settings.hotkey);
        AGENT.with(|a| *a.borrow_mut() = Some(agent));
        SetTimer(hwnd, 1, 200, None);
        if first {
            open("--window");
        }
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
