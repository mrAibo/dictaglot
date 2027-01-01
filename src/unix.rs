//! What `win.rs` does, for Linux (X11, and XWayland as far as it goes) and macOS.
use eframe::{CreationContext, egui};
use global_hotkey::{
    GlobalHotKeyManager,
    hotkey::{Code, HotKey, Modifiers},
};
use std::{
    fs,
    io::{Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};
use dictaglot::{
    store::{self, Hotkey},
    text,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// The active window (Linux) or application (macOS); 0 if there is none we can type into.
pub type Window = isize;

const MAC: bool = cfg!(target_os = "macos");
pub const PASTE: [&str; 3] = if MAC {
    ["Paste the text with Cmd+V", "Text mit Cmd+V einfügen", "Вставьте текст: Cmd+V"]
} else {
    ["Paste the text with Ctrl+V", "Text mit Strg+V einfügen", "Вставьте текст: Ctrl+V"]
};
/// Fonts of the interface; "": the one that is built in.
pub const FONTS: [&str; 2] = ["", ""];

pub fn font_dir() -> PathBuf {
    PathBuf::from("/")
}

/// Fonts for scripts that the built-in one lacks.
pub fn extra_fonts(langs: &[String]) -> &'static [&'static str] {
    let special = |l: &String| {
        l.starts_with("zh")
            || matches!(
                l.as_str(),
                "am" | "ar" | "hy" | "as" | "bn" | "my" | "yue" | "ka" | "gu" | "he" | "hi" | "ja" | "kn" | "km" | "ko"
                    | "ku-Sorani" | "lo" | "ml" | "mr" | "or" | "fa" | "pa" | "si" | "ta" | "te" | "th" | "ur"
            )
    };
    match langs.iter().any(special) {
        false => &[],
        true if MAC => &["/System/Library/Fonts/Supplemental/Arial Unicode.ttf"],
        true => &[
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/google-noto-sans-cjk-fonts/NotoSansCJK-Regular.ttc",
        ],
    }
}

/// The key pressed in our window; 0xFF for one that cannot be a hotkey.
pub fn pressed_key(ctx: &egui::Context) -> Option<u16> {
    let code = |key: egui::Key| match key.name() {
        "Space" => Some(0x20),
        "Escape" => Some(0x1B),
        n if n.len() == 1 && n.as_bytes()[0].is_ascii_alphanumeric() => Some(n.as_bytes()[0] as u16),
        n => n.strip_prefix('F')?.parse::<u16>().ok().filter(|n| (1..=24).contains(n)).map(|n| 0x6F + n),
    };
    ctx.input(|i| {
        i.events.iter().find_map(|e| match e {
            // the physical key: with Shift or Option the other one can be "!" or nothing
            egui::Event::Key { key, physical_key, pressed: true, .. } => {
                Some(code(*key).or(physical_key.and_then(code)).unwrap_or(0xFF))
            }
            _ => None,
        })
    })
}

/// The modifiers that are down, as in `Hotkey`.
pub fn modifiers(ctx: &egui::Context) -> u32 {
    let m = ctx.input(|i| i.modifiers);
    m.alt as u32 | (m.ctrl as u32) << 1 | (m.shift as u32) << 2 | (m.mac_cmd as u32) << 3
}

/// The same key for Letter, Digit, Space and F keys; the others exist only on Windows.
fn code(key: u16) -> Option<String> {
    Some(match key {
        0x20 => "Space".into(),
        0x30..=0x39 => format!("Digit{}", key as u8 as char),
        0x41..=0x5A => format!("Key{}", key as u8 as char),
        0x70..=0x87 => format!("F{}", key - 0x6F),
        _ => return None,
    })
}

pub fn hotkey(h: Hotkey) -> Option<HotKey> {
    let mods = [(1, Modifiers::ALT), (2, Modifiers::CONTROL), (4, Modifiers::SHIFT), (8, Modifiers::SUPER)];
    let mods = mods.into_iter().filter(|m| h.mods & m.0 != 0).fold(Modifiers::empty(), |sum, m| sum | m.1);
    Some(HotKey::new(Some(mods), code(h.key)?.parse::<Code>().ok()?))
}

pub fn hotkey_name(h: Hotkey) -> String {
    let names = if MAC { ["Control + ", "Option + ", "Shift + ", "Cmd + "] } else { ["Ctrl + ", "Alt + ", "Shift + ", "Super + "] };
    let mods: String = [2, 1, 4, 8].iter().zip(names).filter(|m| h.mods & m.0 != 0).map(|m| m.1).collect();
    let key = code(h.key).unwrap_or(format!("#{}", h.key));
    mods + key.trim_start_matches("Digit").trim_start_matches("Key")
}

/// Whether no other program has taken the hotkey.
pub fn hotkey_free(h: Hotkey) -> bool {
    let Some(key) = hotkey(h) else { return false };
    GlobalHotKeyManager::new().is_ok_and(|m| {
        let free = m.register(key).is_ok();
        release(&m, key);
        free
    })
}

/// Twice, because on X11 the first request leaves the program only along with the next one, and
/// until then the key works in no other program.
pub fn release(keys: &GlobalHotKeyManager, key: HotKey) {
    let _ = keys.unregister(key);
    let _ = keys.unregister(key);
}

/// Whether the hotkey is held; the agent hears it from the system.
pub static HELD: AtomicBool = AtomicBool::new(false);

/// Only the hotkey is ever asked for; Esc reaches the agent as a hotkey of its own.
pub fn down(key: u16) -> bool {
    key != 0x1B && HELD.load(Relaxed)
}

pub use os::{Float, foreground, modifiers_down, refusal, refuses_input, system_note, type_text};

/// On Linux the text is there only while its owner lives.
static CLIPBOARD: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);

pub fn copy(text: &str) -> bool {
    let mut clipboard = CLIPBOARD.lock().unwrap();
    if clipboard.is_none() {
        *clipboard = arboard::Clipboard::new().ok();
    }
    clipboard.as_mut().is_some_and(|c| c.set_text(text).is_ok())
}

/// Hands the copied text over to the system before the program ends.
pub fn leave_clipboard() {
    CLIPBOARD.lock().unwrap().take();
}

pub fn autostart() -> bool {
    os::autostart_file().is_some_and(|(file, _)| file.exists())
}

pub fn set_autostart(on: bool) -> bool {
    let Some((file, content)) = os::autostart_file() else { return false };
    if !on {
        return fs::remove_file(file).is_ok();
    }
    file.parent().is_some_and(|dir| fs::create_dir_all(dir).is_ok()) && fs::write(file, content).is_ok()
}

// The processes talk through sockets: one for the agent and one for each window. A socket that
// answers also says that its owner runs.

pub const AGENT: &str = "agent";
pub const OPEN: u8 = b'o';
pub const TOGGLE: u8 = b't';
/// The user is choosing a hotkey: the agent must not act on the old one.
pub const CHOOSING: u8 = b'c';
pub const CHOSEN: u8 = b'd';

/// Not beside the program: that path may be too long for a socket, or its drive may have none.
fn socket(name: &str) -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(store::dir, PathBuf::from);
    dir.join(format!("dictaglot-{name}.sock"))
}

pub fn send(to: &str, message: u8) -> bool {
    UnixStream::connect(socket(to)).is_ok_and(|mut s| s.write_all(&[message]).is_ok())
}

pub fn listen(name: &str, heard: impl Fn(u8) + Send + 'static) {
    let file = socket(name);
    let _ = file.parent().map(fs::create_dir_all);
    let _ = fs::remove_file(&file); // left by a process that is gone
    let Ok(listener) = UnixListener::bind(file) else { return };
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut message = [0];
            if stream.read_exact(&mut message).is_ok() {
                heard(message[0]);
            }
        }
    });
}

pub fn tell_agent(choosing: bool) {
    send(AGENT, if choosing { CHOOSING } else { CHOSEN });
}

/// Brings the window with one of these titles to the front, if it is open.
pub fn raise(titles: &[&str]) -> bool {
    send(titles[0], OPEN)
}

pub fn listen_raise(titles: &[&str], ctx: &egui::Context) {
    let ctx = ctx.clone();
    listen(titles[0], move |_| {
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        ctx.request_repaint();
    });
}

fn exe() -> Option<String> {
    Some(std::env::current_exe().ok()?.to_str()?.to_string())
}

#[cfg(target_os = "linux")]
mod os {
    use super::*;
    use std::{
        cell::RefCell,
        time::{Duration, Instant},
    };
    use text::t;
    use x11rb::{
        connection::Connection,
        protocol::xproto::{
            AtomEnum, ChangeWindowAttributesAux, ConfigureWindowAux, ConnectionExt as _, KEY_PRESS_EVENT,
            KEY_RELEASE_EVENT, KeyButMask, StackMode,
        },
        protocol::xtest::ConnectionExt as _,
        rust_connection::RustConnection,
    };

    fn x11<T>(ask: impl FnOnce(&RustConnection, u32) -> Option<T>) -> Option<T> {
        thread_local! {
            static X11: Option<(RustConnection, u32)> = x11rb::connect(None).ok().map(|(c, screen)| {
                let root = c.setup().roots[screen].root;
                (c, root)
            });
        }
        X11.with(|x| x.as_ref().and_then(|(c, root)| ask(c, *root)))
    }

    /// Keeps the indicator above the others and away from the window manager, which would give it
    /// the focus and a place of its own.
    pub struct Float(Option<u32>);

    impl Float {
        pub fn new(cc: &CreationContext) -> Self {
            let id = match cc.window_handle().map(|h| h.as_raw()) {
                Ok(RawWindowHandle::Xlib(h)) => h.window as u32,
                Ok(RawWindowHandle::Xcb(h)) => h.window.get(),
                _ => return Self(None),
            };
            let free = ChangeWindowAttributesAux::new().override_redirect(1);
            Self(x11(|c, _| c.change_window_attributes(id, &free).ok()?.check().ok()).map(|_| id))
        }

        pub fn raise(&self) {
            let above = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
            self.0.and_then(|id| x11(|c, _| c.configure_window(id, &above).ok()?.check().ok()));
        }
    }

    pub fn foreground() -> Window {
        x11(|c, root| {
            let name = c.intern_atom(false, b"_NET_ACTIVE_WINDOW").ok()?.reply().ok()?.atom;
            let window = c.get_property(false, root, name, AtomEnum::WINDOW, 0, 1).ok()?.reply().ok()?;
            window.value32()?.next()
        })
        .unwrap_or(0) as Window
    }

    pub fn modifiers_down() -> bool {
        let mask = KeyButMask::CONTROL | KeyButMask::SHIFT | KeyButMask::MOD1 | KeyButMask::MOD4;
        x11(|c, root| Some(c.query_pointer(root).ok()?.reply().ok()?.mask & mask))
            .is_some_and(|m| m != KeyButMask::default())
    }

    /// A program looks up what a key means when it gets to the event, so a key keeps its meaning
    /// for this long after its last use.
    const SETTLED: Duration = Duration::from_millis(200);

    /// Chromium reads new meanings of keys with a delay: a key pressed at once types its old one.
    const LEARNED: Duration = Duration::from_millis(20);

    /// Types `text` into the focused window. X11 can only press keys, and what the real ones mean
    /// depends on the layout in use, so the characters go on keys that have no meaning. "\u{8}" is
    /// Backspace; a new line is Shift+Enter, because Enter alone would send the message in a chat.
    pub fn type_text(text: &str) -> bool {
        thread_local! {
            static USED: RefCell<[Option<Instant>; 256]> = const { RefCell::new([None; 256]) };
        }
        USED.with_borrow_mut(|used| {
            x11(|c, root| {
                let (min, max) = (c.setup().min_keycode, c.setup().max_keycode);
                // asked every time: a change of the layout takes our characters away
                let map = c.get_keyboard_mapping(min, max - min + 1).ok()?.reply().ok()?;
                let mut keys: Vec<(u8, u32)> = map
                    .keysyms
                    .chunks(map.keysyms_per_keycode as usize)
                    .zip(min..=max)
                    .filter_map(|(syms, key)| {
                        let sym = syms.iter().copied().find(|&s| s != 0).unwrap_or(0);
                        // key 8 is 0 for the kernel and does nothing
                        (key > 8 && syms.iter().all(|&s| s == sym || s == 0)).then_some((key, sym))
                    })
                    .collect();
                let shift = keys.iter().find(|k| k.1 == 0xFFE1).map(|k| k.0);
                let mut text = text.chars().peekable();
                while text.peek().is_some() {
                    // first the keys for as many characters as there is room for, then the typing
                    let (mut batch, mut changed) = (Vec::new(), false);
                    while let Some(&ch) = text.peek() {
                        let sym = match ch as u32 {
                            0x8 => 0xFF08,
                            0xA => 0xFF0D,
                            latin @ (0x20..=0x7E | 0xA0..=0xFF) => latin,
                            other => 0x0100_0000 | other,
                        };
                        let key = match keys.iter().find(|k| k.1 == sym) {
                            Some(k) => k.0,
                            None => {
                                // free, or ours, also from an earlier start; the one unused for longest
                                let ours = |k: &&mut (u8, u32)| {
                                    !batch.iter().any(|b: &(u8, Option<u8>)| b.0 == k.0)
                                        && (k.1 == 0
                                            || (0x0100_0000..0x0111_0000).contains(&k.1)
                                            || used[k.0 as usize].is_some())
                                };
                                let free = keys.iter_mut().filter(ours).min_by_key(|k| (used[k.0 as usize], k.1));
                                let Some(k) = free else { break };
                                if let Some(last) = used[k.0 as usize] {
                                    std::thread::sleep(SETTLED.saturating_sub(last.elapsed()));
                                }
                                c.change_keyboard_mapping(1, k.0, 2, &[sym, sym]).ok()?.check().ok()?;
                                used[k.0 as usize] = Some(Instant::now());
                                changed = true;
                                k.1 = sym;
                                k.0
                            }
                        };
                        batch.push((key, shift.filter(|_| ch == '\n')));
                        text.next();
                    }
                    if batch.is_empty() {
                        return None;
                    }
                    if changed {
                        std::thread::sleep(LEARNED);
                    }
                    for (key, shift) in batch {
                        let presses = [(KEY_PRESS_EVENT, shift), (KEY_PRESS_EVENT, Some(key)), (KEY_RELEASE_EVENT, Some(key)), (KEY_RELEASE_EVENT, shift)];
                        for (event, key) in presses.into_iter().filter_map(|(event, key)| Some((event, key?))) {
                            c.xtest_fake_input(event, key, 0, root, 0, 0, 0).ok()?.check().ok()?;
                        }
                        // not the real keys, such as Space: those must never get another meaning
                        if let Some(last) = &mut used[key as usize] {
                            *last = Instant::now();
                        }
                        // some programs lose keys that come all at once
                        std::thread::sleep(Duration::from_millis(3));
                    }
                }
                Some(())
            })
        })
        .is_some()
    }

    /// Under Wayland only the windows of X11 programs can be typed into; the others show as none.
    pub fn refuses_input(window: Window) -> bool {
        window == 0
    }

    pub fn refusal() -> &'static str {
        t(["This window takes no typed text", "Dieses Fenster nimmt keinen Text an", "Окно не принимает ввод"])
    }

    pub fn system_note() -> Option<String> {
        std::env::var_os("WAYLAND_DISPLAY")?;
        let text = t([
            "Wayland: in the system settings, assign a shortcut to this command. The text goes to the clipboard.",
            "Wayland: Weisen Sie in den Systemeinstellungen diesem Befehl ein Kürzel zu. Der Text kommt in die Zwischenablage.",
            "Wayland: в настройках системы назначьте сочетание клавиш этой команде. Текст попадёт в буфер обмена.",
        ]);
        Some(format!("{text}\n{} --toggle", exe()?))
    }

    pub fn autostart_file() -> Option<(PathBuf, String)> {
        let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or(std::env::home_dir().map(|h| h.join(".config")))?;
        // quoted as the desktop entry specification wants it
        let exe = exe()?.chars().fold(String::new(), |s, c| match c {
            '"' | '`' | '$' | '\\' => s + "\\\\" + c.encode_utf8(&mut [0; 4]),
            '%' => s + "%%",
            c => s + c.encode_utf8(&mut [0; 4]),
        });
        Some((
            config.join("autostart/dictaglot.desktop"),
            format!("[Desktop Entry]\nType=Application\nName=Dictaglot\nExec=\"{exe}\"\n"),
        ))
    }
}

#[cfg(target_os = "macos")]
mod os {
    use super::*;
    use objc2_app_kit::{NSView, NSWindowCollectionBehavior as Behavior, NSWorkspace};
    use text::t;

    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn AXIsProcessTrusted() -> u8;
        fn CGEventSourceFlagsState(state: i32) -> u64;
    }

    /// Shows the indicator on every desktop and over full-screen programs.
    pub struct Float;

    impl Float {
        pub fn new(cc: &CreationContext) -> Self {
            if let Ok(RawWindowHandle::AppKit(handle)) = cc.window_handle().map(|h| h.as_raw()) {
                let view: &NSView = unsafe { handle.ns_view.cast().as_ref() };
                if let Some(window) = view.window() {
                    window.setCollectionBehavior(
                        Behavior::CanJoinAllSpaces | Behavior::FullScreenAuxiliary | Behavior::Stationary,
                    );
                }
            }
            Self
        }

        pub fn raise(&self) {}
    }

    pub fn foreground() -> Window {
        let app = NSWorkspace::sharedWorkspace().frontmostApplication();
        app.map_or(0, |a| a.processIdentifier() as Window)
    }

    pub fn modifiers_down() -> bool {
        // Shift, Control, Option, Command of the keyboard and everything that types
        unsafe { CGEventSourceFlagsState(0) & 0x1E_0000 != 0 }
    }

    /// Types `text` into the focused window. "\u{8}" is Backspace; a new line is Shift+Enter, because
    /// Enter alone would send the message in a chat.
    pub fn type_text(text: &str) -> bool {
        use enigo::{Direction::*, Enigo, Key, Keyboard, Settings};
        let settings = Settings { open_prompt_to_get_permissions: false, ..Default::default() };
        let Ok(mut e) = Enigo::new(&settings) else { return false };
        text.split_inclusive(['\u{8}', '\n']).all(|part| {
            let words = part.trim_end_matches(['\u{8}', '\n']);
            let typed = words.is_empty() || e.text(words).is_ok();
            typed
                && match part.chars().last() {
                    Some('\u{8}') => e.key(Key::Backspace, Click).is_ok(),
                    Some('\n') => {
                        let enter = e.key(Key::Shift, Press).and_then(|_| e.key(Key::Return, Click));
                        e.key(Key::Shift, Release).is_ok() && enter.is_ok()
                    }
                    _ => true,
                }
        })
    }

    /// Without the permission macOS drops typed text silently.
    pub fn refuses_input(_: Window) -> bool {
        unsafe { AXIsProcessTrusted() == 0 }
    }

    pub fn refusal() -> &'static str {
        t([
            "Allow Dictaglot under Accessibility",
            "Erlauben Sie Dictaglot unter Bedienungshilfen",
            "Разрешите Dictaglot в «Универсальном доступе»",
        ])
    }

    pub fn system_note() -> Option<String> {
        refuses_input(0).then(|| {
            t([
                "To type text, allow Dictaglot in System Settings → Privacy & Security → Accessibility.",
                "Zum Schreiben erlauben Sie Dictaglot unter Systemeinstellungen → Datenschutz & Sicherheit → Bedienungshilfen.",
                "Чтобы вводить текст, разрешите Dictaglot: Системные настройки → Конфиденциальность и безопасность → Универсальный доступ.",
            ])
            .into()
        })
    }

    pub fn autostart_file() -> Option<(PathBuf, String)> {
        let exe = exe()?.replace('&', "&amp;").replace('<', "&lt;");
        Some((
            std::env::home_dir()?.join("Library/LaunchAgents/io.github.mraibo.dictaglot.plist"),
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict>\n\
                 <key>Label</key><string>io.github.mraibo.dictaglot</string>\n\
                 <key>ProgramArguments</key><array><string>{exe}</string></array>\n\
                 <key>RunAtLoad</key><true/>\n</dict></plist>\n"
            ),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkeys_have_a_name_and_a_code() {
        for (key, name) in [(0x20, "Space"), (0x41, "A"), (0x35, "5"), (0x77, "F8"), (0x87, "F24")] {
            let h = Hotkey { mods: 4, key };
            assert!(hotkey(h).is_some(), "{name}");
            assert_eq!(hotkey_name(h), format!("Shift + {name}"));
        }
        assert!(hotkey(Hotkey { mods: 2, key: 0x25 }).is_none());
    }

    /// More different characters than there are free keys, twice, into a real window.
    #[test]
    #[cfg(target_os = "linux")]
    #[ignore = "needs an X server without a window manager, and xterm"]
    fn types_every_character() {
        let line = "Съешь ещё этих мягких французских булок, да выпей чаю. Größe: ÄÖÜß, 100 % — «да»! \
                    The quick brown fox JUMPS over (a) lazy-dog; ЭХ, ЖЧУЪ? Zażółć gęślą jaźń, 你好 €5 @ #1"
            .repeat(2);
        let file = std::env::temp_dir().join("dictaglot-typed");
        let save = format!("stty -icanon; head -n 1 > {}", file.display());
        let mut xterm = std::process::Command::new("xterm").args(["-u8", "-e", "sh", "-c", &save]).env("LC_ALL", "C.UTF-8").spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_secs(2));
        // keys go to the window under the pointer; X forgets its place if no window is open
        std::process::Command::new("xdotool").args(["mousemove", "100", "100"]).status().unwrap();
        assert!(type_text(&line[..100]) && type_text(&line[100..]));
        std::process::Command::new("xdotool").args(["key", "Return"]).status().unwrap();
        xterm.wait().unwrap();
        assert_eq!(fs::read_to_string(file).unwrap().trim_end(), line);
    }
}
