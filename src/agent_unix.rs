//! The resident process on Linux and macOS: tray icon, hotkeys and the indicator, a window that
//! shows only while there is something to tell. `agent.rs` is the same for Windows.
use crate::{
    system,
    window::{self, open},
    worker::{self, Msg, Shared, Stage, Status},
};
use eframe::egui::{self, Align2, Color32, FontId, Rect, ViewportCommand, pos2, vec2};
use global_hotkey::{
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
    hotkey::{Code, HotKey},
};
use std::{
    collections::VecDeque,
    sync::{atomic::Ordering::Relaxed, mpsc},
    time::{Duration, Instant, SystemTime},
};
use tray_icon::{
    TrayIcon, TrayIconBuilder,
    menu::{Menu, MenuEvent, MenuItem},
};
use dictaglot::{
    store,
    text::{self, t},
};

const W: f32 = 520.0;
const H: f32 = 84.0;
/// Distance from the lower edge of the screen; the Dock is there on macOS.
const BELOW: f32 = if cfg!(target_os = "macos") { 100.0 } else { 64.0 };
/// Bars of the level history, one per redraw.
const BARS: usize = 54;

const BACK: Color32 = Color32::from_rgb(0x16, 0x16, 0x1F);
const EDGE: Color32 = Color32::from_rgb(0x35, 0x35, 0x47);
const TEXT: Color32 = Color32::from_rgb(0xF0, 0xF0, 0xF8);
const DIM: Color32 = Color32::from_rgb(0x9A, 0x9A, 0xB2);
const ACCENT: Color32 = Color32::from_rgb(0x63, 0x5B, 0xFF);
const MINT: Color32 = Color32::from_rgb(0x70, 0xFF, 0xD6);
const RED: Color32 = Color32::from_rgb(0xFF, 0x52, 0x63);
const AMBER: Color32 = Color32::from_rgb(0xFF, 0xB8, 0x4D);

enum Event {
    Key(GlobalHotKeyEvent),
    Menu(String),
    Socket(u8),
}

struct Agent {
    tx: mpsc::Sender<Msg>,
    shared: Shared,
    events: mpsc::Receiver<Event>,
    keys: Option<GlobalHotKeyManager>,
    hotkey: Option<HotKey>,
    /// Esc is ours while a recording can be cancelled.
    escape: Vec<HotKey>,
    correction: Option<HotKey>,
    tray: Option<TrayIcon>,
    settings: store::Settings,
    stamp: Option<SystemTime>,
    checked: Instant,
    levels: VecDeque<f32>,
    /// None until the window has got its first order.
    visible: Option<bool>,
    float: system::Float,
    frames: u32,
}

impl Agent {
    fn read_settings(&mut self, ctx: &egui::Context) {
        self.stamp = store::stamp();
        self.settings = store::Settings::load();
        text::set(self.settings.interface);
        window::add_fonts(ctx, &self.settings.langs);
        self.release_hotkey();
        self.hotkey = system::hotkey(self.settings.hotkey)
            .filter(|k| self.keys.as_ref().is_some_and(|keys| keys.register(*k).is_ok()));
        if self.hotkey.is_none() {
            self.shared.lock().unwrap().say(Err(t([
                "The hotkey is taken, choose another in the settings",
                "Das Tastenkürzel ist belegt, wählen Sie ein anderes",
                "Горячая клавиша занята, выберите другую",
            ])));
        }
        self.show_menu(self.shared.lock().unwrap().stage);
        let _ = self.tx.send(Msg::Reload);
    }

    fn release_hotkey(&mut self) {
        if let (Some(keys), Some(key)) = (&self.keys, self.hotkey.take()) {
            system::release(keys, key);
        }
        system::HELD.store(false, Relaxed);
    }

    fn show_menu(&self, stage: Stage) {
        let Some(tray) = &self.tray else { return };
        let start = if stage == Stage::Idle {
            t(["Start dictation", "Diktat starten", "Начать диктовку"])
        } else {
            t(["Finish dictation", "Diktat beenden", "Закончить диктовку"])
        };
        let menu = Menu::new();
        for (id, label) in [
            ("start", format!("{start} ({})", system::hotkey_name(self.settings.hotkey)).as_str()),
            ("copy", t(["Copy the last text", "Letzten Text kopieren", "Скопировать последний текст"])),
            ("open", t(["Open Dictaglot", "Dictaglot öffnen", "Открыть Dictaglot"])),
            ("settings", t(["Settings…", "Einstellungen…", "Настройки…"])),
            ("quit", t(["Quit", "Beenden", "Выход"])),
        ] {
            let _ = menu.append(&MenuItem::with_id(id, label, true, None));
        }
        tray.set_menu(Some(Box::new(menu)));
    }

    fn handle(&mut self, event: Event, ctx: &egui::Context) {
        match event {
            Event::Key(e) if self.escape.iter().any(|k| k.id() == e.id) => {
                self.shared.lock().unwrap().cancel = true;
            }
            Event::Key(e) if self.hotkey.is_some_and(|k| k.id() == e.id) => {
                let pressed = e.state == HotKeyState::Pressed;
                system::HELD.store(pressed, Relaxed);
                if pressed {
                    let held = self.settings.hold.then_some(self.settings.hotkey.key);
                    worker::toggle(&self.shared, &self.tx, held);
                }
            }
            Event::Key(e) if self.correction.is_some_and(|k| k.id() == e.id) => {
                if e.state == HotKeyState::Pressed {
                    let _ = self.tx.send(Msg::Correct);
                }
            }
            Event::Key(_) => {}
            Event::Menu(id) => match id.as_str() {
                "start" => worker::toggle(&self.shared, &self.tx, None),
                "copy" => _ = self.tx.send(Msg::CopyLast),
                "open" => open("--window"),
                "settings" => open("--settings"),
                "quit" => ctx.send_viewport_cmd(ViewportCommand::Close),
                _ => {}
            },
            Event::Socket(system::TOGGLE) => worker::toggle(&self.shared, &self.tx, None),
            Event::Socket(system::CHOOSING) => self.release_hotkey(),
            Event::Socket(system::CHOSEN) => self.read_settings(ctx),
            Event::Socket(_) => open("--window"),
        }
    }

    fn grab_correction(&mut self, wanted: Option<HotKey>) {
        let Some(keys) = self.keys.as_ref().filter(|_| wanted != self.correction) else { return };
        if let Some(key) = self.correction.take() {
            system::release(keys, key);
        }
        self.correction = wanted.filter(|k| keys.register(*k).is_ok());
    }

    fn grab_escape(&mut self, wanted: bool) {
        if wanted != self.escape.is_empty() {
            return;
        }
        let Some(keys) = &self.keys else { return };
        if wanted {
            self.escape.push(HotKey::new(None, Code::Escape));
            // in "hold to talk" the modifiers of the hotkey are down as well
            if let Some(key) = self.hotkey.filter(|k| self.settings.hold && !k.mods.is_empty()) {
                self.escape.push(HotKey::new(Some(key.mods), Code::Escape));
            }
            for key in &self.escape {
                let _ = keys.register(*key);
            }
        } else {
            for key in self.escape.drain(..) {
                system::release(keys, key);
            }
        }
    }
}

impl eframe::App for Agent {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        while let Ok(event) = self.events.try_recv() {
            self.handle(event, ctx);
        }
        if self.checked.elapsed() > Duration::from_secs(1) {
            self.checked = Instant::now();
            if store::stamp() != self.stamp {
                self.read_settings(ctx);
            }
        }
        let mut status = self.shared.lock().unwrap().clone();
        if status.note_until.is_some_and(|t| t < Instant::now()) {
            status.note.clear();
        }
        self.grab_escape(matches!(status.stage, Stage::Starting | Stage::Recording));
        self.grab_correction(status.correction_key().and_then(system::hotkey));
        if status.stage == Stage::Recording {
            self.levels.pop_front();
            self.levels.push_back(status.level);
        } else if status.stage == Stage::Starting || self.levels.is_empty() {
            self.levels = vec![0.0; BARS].into();
        }
        let visible = status.stage != Stage::Idle || !status.note.is_empty();
        // eframe shows every window after its first frame, so that one is hidden again
        self.frames = self.frames.saturating_add(1);
        if self.visible != Some(visible) || self.frames < 4 {
            self.visible = Some(visible);
            // shortcut: always the main screen, when someone dictates on a second one
            if let Some(screen) = ctx.input(|i| i.viewport().monitor_size).filter(|_| visible) {
                let place = pos2((screen.x - W) / 2.0, screen.y - H - BELOW);
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(place));
            }
            ctx.send_viewport_cmd(ViewportCommand::Visible(visible));
            self.float.raise();
            self.show_menu(status.stage);
        }
        if visible {
            picture(&ctx.layer_painter(egui::LayerId::background()), &status, &self.levels);
        }
        let busy = visible || self.frames < 4;
        ctx.request_repaint_after(if busy { Duration::from_millis(33) } else { Duration::from_millis(1100) });
    }
}

fn picture(p: &egui::Painter, s: &Status, levels: &VecDeque<f32>) {
    let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(W, H));
    p.rect(area, 20.0, BACK, egui::Stroke::new(1.0_f32, EDGE), egui::StrokeKind::Inside);
    // text that does not fit loses its beginning: the speaker wants to see the end
    let line = |text: &str, left: f32, y: f32, color: Color32| {
        let galley = p.layout_no_wrap(text.into(), FontId::proportional(16.0), color);
        let room = W - 20.0 - left;
        let clip = Rect::from_min_size(pos2(left, 0.0), vec2(room, H));
        let x = if galley.size().x > room { W - 20.0 - galley.size().x } else { left };
        p.with_clip_rect(clip).galley(pos2(x, y - galley.size().y / 2.0), galley, color);
    };
    if s.stage != Stage::Recording {
        let (color, text) = match s.stage {
            Stage::Starting => (AMBER, t(["Getting ready…", "Einen Moment…", "Готовлюсь слушать…"])),
            Stage::Finishing => (ACCENT, t(["Writing the last words…", "Die letzten Wörter…", "Дописываю последние слова…"])),
            _ => (if s.problem { RED } else { MINT }, s.note.as_str()),
        };
        p.circle_filled(pos2(25.0, H / 2.0), 5.0, color);
        return line(text, 42.0, H / 2.0, TEXT);
    }
    p.circle_filled(pos2(25.0, 27.0), 5.0, RED);
    let badge = Rect::from_min_size(pos2(42.0, 16.0), vec2(50.0, 22.0));
    p.rect_filled(badge, 11.0, ACCENT);
    let lang = if s.lang.is_empty() { "…".into() } else { s.lang.split(['-', '_']).next().unwrap_or("").to_uppercase() };
    p.text(badge.center(), Align2::CENTER_CENTER, lang, FontId::proportional(13.0), Color32::WHITE);
    for (i, level) in levels.iter().enumerate() {
        let bar = Rect::from_center_size(pos2(109.5 + i as f32 * 6.0, 27.0), vec2(3.0, 3.0 + level * 21.0));
        p.rect_filled(bar, 1.5, EDGE.lerp_to_gamma(MINT, 0.25 + 0.75 * i as f32 / BARS as f32));
    }
    let time = format!("{}:{:02}", s.seconds / 60, s.seconds % 60);
    p.text(pos2(W - 20.0, 27.0), Align2::RIGHT_CENTER, time, FontId::proportional(14.0), DIM);
    match s.preview.trim() {
        "" => line(&worker::hint(s), 20.0, 60.0, DIM),
        words => {
            let from = words.char_indices().rev().nth(80).map_or(0, |(i, _)| i);
            line(&words[from..], 20.0, 60.0, TEXT)
        }
    }
}

pub fn run() {
    let toggle = std::env::args().nth(1).as_deref() == Some("--toggle");
    if system::send(system::AGENT, if toggle { system::TOGGLE } else { system::OPEN }) {
        return;
    }
    store::adopt_old_folders();
    if system::autostart() {
        system::set_autostart(true); // the folder may have been moved
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Dictaglot Agent")
            .with_inner_size([W, H])
            .with_decorations(false)
            .with_resizable(false)
            .with_transparent(true)
            .with_has_shadow(false)
            .with_always_on_top()
            .with_taskbar(false)
            .with_active(false)
            .with_mouse_passthrough(true)
            .with_visible(false),
        vsync: false,
        #[cfg(target_os = "macos")]
        event_loop_builder: Some(Box::new(|builder| {
            use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
            builder.with_activation_policy(ActivationPolicy::Accessory).with_activate_ignoring_other_apps(false);
        })),
        ..Default::default()
    };
    let result = eframe::run_native(
        "Dictaglot Agent",
        options,
        Box::new(move |cc| {
            #[cfg(target_os = "macos")]
            // asks the user for the permission to type
            let _ = enigo::Enigo::new(&enigo::Settings::default());
            let (heard, events) = mpsc::channel();
            let ctx = cc.egui_ctx.clone();
            let hear = move |event| {
                let _ = heard.send(event);
                ctx.request_repaint();
            };
            let on = hear.clone();
            GlobalHotKeyEvent::set_event_handler(Some(move |e| on(Event::Key(e))));
            let on = hear.clone();
            MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| on(Event::Menu(e.id.0)))));
            system::listen(system::AGENT, move |message| hear(Event::Socket(message)));

            let icon = tray_icon::Icon::from_rgba(include_bytes!("../assets/icon64.rgba").to_vec(), 64, 64)?;
            let tray = TrayIconBuilder::new().with_icon(icon).with_tooltip("Dictaglot").with_id("dictaglot").build();
            let (tx, rx) = mpsc::channel();
            let shared = Shared::default();
            let first = !store::dir().join(store::SETTINGS).exists();
            let mut agent = Agent {
                tx: tx.clone(),
                shared: shared.clone(),
                events,
                keys: GlobalHotKeyManager::new().ok(),
                hotkey: None,
                escape: Vec::new(),
                correction: None,
                tray: tray.ok(),
                settings: Default::default(),
                stamp: None,
                checked: Instant::now(),
                levels: VecDeque::new(),
                visible: None,
                float: system::Float::new(cc),
                frames: 0,
            };
            std::thread::Builder::new()
                .name("recognition".into())
                .stack_size(12 * 1024 * 1024)
                .spawn(move || worker::run(rx, tx, shared))?;
            agent.read_settings(&cc.egui_ctx);
            if toggle {
                worker::toggle(&agent.shared, &agent.tx, None);
            }
            if first {
                open("--window");
            }
            Ok(Box::new(agent))
        }),
    );
    if let Err(e) = result {
        eprintln!("Dictaglot: {e}");
        std::process::exit(1);
    }
}
