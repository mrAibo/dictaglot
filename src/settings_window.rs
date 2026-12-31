//! The settings window. Every change is saved at once; the agent picks it up.
use crate::win;
use cpal::traits::{DeviceTrait, HostTrait};
use eframe::egui::{self, Button, Color32, FontFamily, FontId, Frame, Margin, RichText, Stroke, TextStyle};
use std::sync::{Arc, Mutex};
use voice_auto::{catalog, engine, store};

const TITLE: &str = "Voice Auto — настройки";
const ACCENT: Color32 = Color32::from_rgb(99, 91, 255);
const LABELS: f32 = 140.0;

#[derive(Default)]
struct Download {
    running: bool,
    done: u64,
    total: u64,
    error: String,
}

struct App {
    settings: store::Settings,
    dictionary: String,
    /// The dictionary file exists but is not UTF-8: saving would destroy it.
    unreadable: bool,
    autostart: bool,
    /// None until the system has listed them.
    microphones: Arc<Mutex<Option<Vec<String>>>>,
    adding: bool,
    search: String,
    download: Arc<Mutex<Download>>,
    error: String,
}

fn mb(files: &[&catalog::File]) -> u64 {
    files.iter().map(|f| f.size).sum::<u64>().div_ceil(1_000_000)
}

impl App {
    fn missing(&self) -> Vec<&'static catalog::File> {
        let dir = store::dir().join("models");
        if self.settings.langs.is_empty() {
            return Vec::new();
        }
        engine::files(&self.settings.langs)
            .into_iter()
            .filter(|f| !store::present(&dir, f))
            .collect()
    }

    fn save(&mut self, file: &str, text: &str) {
        self.error = store::write(file, text)
            .err()
            .map(|e| format!("Не удалось сохранить: {e}"))
            .unwrap_or_default();
    }

    fn start_download(&self, ctx: &egui::Context, files: Vec<&'static catalog::File>) {
        let state = self.download.clone();
        *state.lock().unwrap() = Download {
            running: true,
            total: files.iter().map(|f| f.size).sum(),
            ..Default::default()
        };
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let dir = store::dir().join("models");
            for f in files {
                let result = store::download(&dir, f, |n| {
                    state.lock().unwrap().done += n;
                    ctx.request_repaint();
                });
                if let Err(e) = result {
                    state.lock().unwrap().error = e;
                    break;
                }
            }
            // the agent watches the folder and loads the new models by itself
            state.lock().unwrap().running = false;
            ctx.request_repaint();
        });
    }

    /// The first thing to see: whether dictation works, and if not, what to do.
    fn status(&mut self, ui: &mut egui::Ui) {
        let missing = self.missing();
        let d = self.download.lock().unwrap();
        let (running, done, total, error) = (d.running, d.done, d.total, d.error.clone());
        drop(d);
        let (good, warn) = (good(ui), ui.visuals().warn_fg_color);
        if running {
            headline(ui, warn, "Скачиваю модели");
            ui.add(egui::ProgressBar::new(done as f32 / total.max(1) as f32).desired_height(8.0).fill(ACCENT));
            ui.weak(format!("{} из {} МБ. Не закрывайте это окно.", done / 1_000_000, total.div_ceil(1_000_000)));
        } else if self.settings.langs.is_empty() {
            headline(ui, warn, "Выберите хотя бы один язык");
        } else if missing.is_empty() {
            headline(ui, good, "Готово к работе");
            let key = store::HOTKEYS[self.settings.hotkey];
            ui.label(if self.settings.hold {
                format!("Держите {key} и говорите, потом отпустите.")
            } else {
                format!("{key} — начать и закончить, Esc — отменить.")
            });
        } else {
            headline(ui, warn, "Нужно скачать модели");
            ui.label("Один раз. Потом распознавание работает без интернета.");
            ui.add_space(4.0);
            let label = RichText::new(format!("Скачать {} МБ", mb(&missing))).color(Color32::WHITE).strong();
            if ui.add(Button::new(label).fill(ACCENT)).clicked() {
                self.start_download(ui.ctx(), missing);
            }
        }
        if !error.is_empty() && !running {
            ui.colored_label(ui.visuals().error_fg_color, format!("Не скачалось. {error}"));
        }
    }

    fn languages(&mut self, ui: &mut egui::Ui) -> bool {
        let before = self.settings.langs.clone();
        ui.horizontal_wrapped(|ui| {
            for code in &before {
                let Some((_, name, _)) = catalog::LANGUAGES.iter().find(|l| l.0 == code) else { continue };
                let chip = Button::new(RichText::new(format!("{name}  ×")).color(Color32::WHITE)).fill(ACCENT);
                if ui.add(chip).on_hover_text("Убрать").clicked() {
                    self.settings.langs.retain(|l| l != code);
                }
            }
            if ui.button(if self.adding { "Свернуть" } else { "+ Добавить" }).clicked() {
                self.adding = !self.adding;
                self.search.clear();
            }
        });
        if self.adding {
            let field = egui::TextEdit::singleline(&mut self.search).hint_text("Найти язык").margin(Margin::symmetric(12, 7)).desired_width(f32::INFINITY);
            ui.add(field);
            let query = self.search.trim().to_lowercase();
            egui::ScrollArea::vertical().id_salt("languages").max_height(150.0).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let mut found = false;
                    for (code, name, other) in catalog::LANGUAGES {
                        let fits = [*code, *name, *other].iter().any(|s| s.to_lowercase().contains(&query));
                        if !fits || before.iter().any(|l| l == code) {
                            continue;
                        }
                        found = true;
                        if ui.button(*name).clicked() {
                            self.settings.langs.push(code.to_string());
                            self.search.clear();
                        }
                    }
                    if !found {
                        ui.weak("Такого языка нет среди доступных");
                    }
                });
            });
        }
        ui.weak(match self.settings.langs.len() {
            0 | 1 => "Если добавить ещё один, язык будет определяться сам после каждой паузы.",
            2 | 3 => "Язык определяется сам после каждой паузы.",
            _ => "Чем больше языков, тем чаще ошибки определения и тем больше нужно памяти.",
        });
        self.settings.langs != before
    }

    fn control(&mut self, ui: &mut egui::Ui) -> bool {
        let before = self.settings.clone();
        let s = &mut self.settings;
        row(ui, "Горячая клавиша", |ui| {
            egui::ComboBox::from_id_salt("hotkey").width(ui.available_width()).selected_text(store::HOTKEYS[s.hotkey]).show_ui(ui, |ui| {
                for (i, k) in store::HOTKEYS.iter().enumerate() {
                    ui.selectable_value(&mut s.hotkey, i, *k);
                }
            });
        });
        row(ui, "Режим", |ui| {
            let half = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
            for (hold, name) in [(false, "Нажать и говорить"), (true, "Говорить, пока держу")] {
                let on = s.hold == hold;
                let text = if on { RichText::new(name).color(Color32::WHITE) } else { RichText::new(name) };
                let button = Button::new(text).min_size([half, 0.0].into());
                if ui.add(if on { button.fill(ACCENT) } else { button }).clicked() {
                    s.hold = hold;
                }
            }
        });
        let list = self.microphones.lock().unwrap().clone();
        row(ui, "Микрофон", |ui| {
            let gone = list.as_ref().is_some_and(|l| !s.microphone.is_empty() && !l.contains(&s.microphone));
            let shown = match (s.microphone.as_str(), gone) {
                ("", _) => "Как в Windows".to_string(),
                (m, true) => format!("{m} (не подключён)"),
                (m, false) => m.to_string(),
            };
            egui::ComboBox::from_id_salt("microphone").width(ui.available_width()).truncate().selected_text(shown).show_ui(ui, |ui| {
                ui.selectable_value(&mut s.microphone, String::new(), "Как в Windows");
                for m in list.iter().flatten() {
                    ui.selectable_value(&mut s.microphone, m.clone(), m);
                }
            });
        });
        row(ui, "Автозапуск", |ui| {
            if ui.checkbox(&mut self.autostart, "Запускать вместе с Windows").changed() && !win::set_autostart(self.autostart) {
                self.autostart = win::autostart();
            }
        });
        self.settings != before
    }
}

fn good(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode { Color32::from_rgb(112, 255, 214) } else { Color32::from_rgb(0, 140, 100) }
}

fn headline(ui: &mut egui::Ui, color: Color32, text: &str) {
    ui.horizontal(|ui| {
        let (spot, _) = ui.allocate_exact_size([12.0, 12.0].into(), egui::Sense::hover());
        ui.painter().circle_filled(spot.center(), 5.0, color);
        ui.heading(text);
    });
}

fn row(ui: &mut egui::Ui, label: &str, content: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout([LABELS, 28.0].into(), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_width(LABELS);
            ui.label(label);
        });
        content(ui);
    });
}

fn card<R>(ui: &mut egui::Ui, title: &str, content: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let result = Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .stroke(ui.visuals().window_stroke)
        .corner_radius(12)
        .inner_margin(Margin::symmetric(18, 16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if !title.is_empty() {
                ui.heading(title);
                ui.add_space(2.0);
            }
            content(ui)
        })
        .inner;
    ui.add_space(4.0);
    result
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let page = Frame::new().fill(ctx.style().visuals.panel_fill).inner_margin(Margin { left: 18, right: 6, top: 16, bottom: 8 });
        egui::CentralPanel::default().frame(page).show(ctx, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.set_max_width(ui.available_width() - 12.0);
                card(ui, "", |ui| self.status(ui));
                let languages = card(ui, "Языки", |ui| self.languages(ui));
                let control = card(ui, "Запись", |ui| self.control(ui));
                if languages || control {
                    self.save(store::SETTINGS, &self.settings.format());
                }
                card(ui, "Словарь", |ui| {
                    ui.weak("По одному в строке. «дата гард = Data Guard» заменяет слова, «Kubernetes» помогает расслышать термин.");
                    if self.unreadable {
                        ui.colored_label(ui.visuals().error_fg_color, "Файл dictionary.txt не в кодировке UTF-8. Пересохраните его в UTF-8 и откройте это окно снова.");
                        return;
                    }
                    let field = egui::TextEdit::multiline(&mut self.dictionary).desired_rows(4).margin(Margin::symmetric(12, 8)).desired_width(f32::INFINITY);
                    if ui.add(field).changed() {
                        self.save(store::DICTIONARY, &self.dictionary.clone());
                    }
                });
                if !self.error.is_empty() {
                    ui.colored_label(ui.visuals().error_fg_color, &self.error);
                }
                ui.weak("Окно можно закрыть: Voice Auto остаётся в трее. Звук не покидает компьютер.");
            });
        });
    }
}

pub fn run() {
    // one settings window is enough
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        let open = FindWindowW(std::ptr::null(), win::wide(TITLE).as_ptr());
        if !open.is_null() {
            ShowWindow(open, SW_RESTORE);
            SetForegroundWindow(open);
            return;
        }
    }
    let dir = store::dir();
    let dictionary = std::fs::read_to_string(dir.join(store::DICTIONARY));
    let mut app = App {
        settings: store::Settings::load(),
        unreadable: dictionary.as_ref().is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound),
        dictionary: dictionary.unwrap_or_default(),
        autostart: win::autostart(),
        microphones: Default::default(),
        adding: false,
        search: String::new(),
        download: Default::default(),
        error: String::new(),
    };
    if !dir.join(store::SETTINGS).exists() {
        app.save(store::SETTINGS, &app.settings.format());
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITLE)
            .with_inner_size([600.0, 760.0])
            .with_min_inner_size([480.0, 400.0])
            .with_icon(egui::IconData {
                rgba: include_bytes!("../assets/icon64.rgba").to_vec(),
                width: 64,
                height: 64,
            }),
        ..Default::default()
    };
    let _ = eframe::run_native(
        TITLE,
        options,
        Box::new(|cc| {
            look(&cc.egui_ctx);
            add_fonts(&cc.egui_ctx, &app.settings.langs);
            // Windows can take a second to list the microphones; the window doesn't wait for it
            let (list, ctx) = (app.microphones.clone(), cc.egui_ctx.clone());
            std::thread::spawn(move || {
                let found = cpal::default_host()
                    .input_devices()
                    .map(|d| d.filter_map(|d| d.name().ok()).collect())
                    .unwrap_or_default();
                *list.lock().unwrap() = Some(found);
                ctx.request_repaint();
            });
            Ok(Box::new(app))
        }),
    );
}

/// Colours and sizes; dark or light as Windows is set.
fn look(ctx: &egui::Context) {
    ctx.set_theme(egui::ThemePreference::System);
    ctx.all_styles_mut(|style| {
        let c = |dark: u32, light: u32| {
            let v = if style.visuals.dark_mode { dark } else { light };
            Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
        };
        let (page, card, edge) = (c(0x101018, 0xF3F3F8), c(0x1A1A25, 0xFFFFFF), c(0x2E2E3E, 0xDCDCE6));
        let (text, weak) = (c(0xECECF4, 0x1B1B28), c(0x9A9AB2, 0x5F5F75));
        let (button, hover) = (c(0x2A2A3A, 0xEBEBF3), c(0x38384C, 0xDEDEEA));
        let (warn, error) = (c(0xFFB84D, 0xB25E00), c(0xFF7A88, 0xC02638));
        let v = &mut style.visuals;
        v.panel_fill = page;
        v.faint_bg_color = card;
        v.extreme_bg_color = page;
        v.window_fill = card;
        v.window_stroke = Stroke::new(1.0_f32, edge);
        v.weak_text_color = Some(weak);
        v.warn_fg_color = warn;
        v.error_fg_color = error;
        v.selection.bg_fill = ACCENT;
        v.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
        let w = &mut v.widgets;
        w.noninteractive.fg_stroke.color = text;
        for (state, fill) in [(&mut w.inactive, button), (&mut w.hovered, hover), (&mut w.active, hover), (&mut w.open, hover)] {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.fg_stroke.color = text;
            state.corner_radius = 6.into();
            state.expansion = 0.0;
        }
        // keyboard focus and the edges of fields must be visible
        w.inactive.bg_stroke = Stroke::new(1.0_f32, edge);
        w.hovered.bg_stroke = Stroke::new(1.0_f32, edge);
        w.active.bg_stroke = Stroke::new(2.0_f32, ACCENT);
        style.spacing.item_spacing = [8.0, 8.0].into();
        style.spacing.button_padding = [12.0, 6.0].into();
        style.spacing.interact_size.y = 30.0;
        style.spacing.icon_width = 18.0;
        style.text_styles.insert(TextStyle::Body, FontId::proportional(14.5));
        style.text_styles.insert(TextStyle::Button, FontId::proportional(14.5));
        style.text_styles.insert(TextStyle::Heading, FontId::new(18.0, FontFamily::Name("bold".into())));
    });
}

/// Segoe UI, as the rest of Windows. The East Asian fonts are tens of megabytes, so they are read
/// only if the user writes in these languages.
fn add_fonts(ctx: &egui::Context, langs: &[String]) {
    let mut fonts = egui::FontDefinitions::default();
    let dir = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or_default()).join("Fonts");
    let mut read = |name: &str| {
        let bytes = std::fs::read(dir.join(name)).ok()?;
        fonts.font_data.insert(name.into(), egui::FontData::from_owned(bytes).into());
        Some(name.to_string())
    };
    let asian = langs.iter().any(|l| l.starts_with("zh") || matches!(l.as_str(), "yue" | "ja" | "ko"));
    let (regular, bold) = (read("segoeui.ttf"), read("seguisb.ttf"));
    let more: Vec<String> = ["msyh.ttc", "malgun.ttf"].into_iter().filter(|_| asian).filter_map(read).collect();
    let builtin = fonts.families[&FontFamily::Proportional].clone();
    let family = |first: &[Option<String>]| first.iter().flatten().chain(&builtin).chain(&more).cloned().collect();
    fonts.families.insert(FontFamily::Name("bold".into()), family(&[bold, regular.clone()]));
    fonts.families.insert(FontFamily::Proportional, family(&[regular]));
    ctx.set_fonts(fonts);
}
