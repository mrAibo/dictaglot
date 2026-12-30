//! The settings window. Every change is saved at once; the agent picks it up.
use crate::win;
use cpal::traits::{DeviceTrait, HostTrait};
use eframe::egui::{self, Color32, RichText};
use std::sync::{Arc, Mutex};
use voice_auto::{catalog, engine, store};

const TITLE: &str = "Voice Auto — настройки";
const ACCENT: Color32 = Color32::from_rgb(99, 91, 255);
const OK: Color32 = Color32::from_rgb(70, 200, 150);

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
    autostart: bool,
    microphones: Vec<String>,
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

    fn save(&mut self) {
        let dir = store::dir();
        self.error = std::fs::create_dir_all(&dir)
            .and_then(|_| std::fs::write(dir.join("settings.txt"), self.settings.format()))
            .and_then(|_| std::fs::write(dir.join("dictionary.txt"), &self.dictionary))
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
            state.lock().unwrap().running = false;
            // the agent watches this file
            let settings = store::dir().join("settings.txt");
            if let Ok(text) = std::fs::read(&settings) {
                let _ = std::fs::write(&settings, text);
            }
            ctx.request_repaint();
        });
    }

    fn languages(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        ui.heading("Языки");
        ui.label("Отметьте те, на которых говорите. Если их несколько, язык определяется сам после каждой паузы.");
        ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Поиск языка…"));
        let query = self.search.to_lowercase();
        egui::ScrollArea::vertical()
            .id_salt("languages")
            .max_height(170.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Grid::new("grid").num_columns(3).min_col_width(150.0).show(ui, |ui| {
                    let mut column = 0;
                    for (code, name) in catalog::LANGUAGES {
                        let chosen = self.settings.langs.iter().any(|l| l == code);
                        if !query.is_empty() && !name.to_lowercase().contains(&query) && !code.contains(&query) {
                            continue;
                        }
                        let mut on = chosen;
                        if ui.checkbox(&mut on, *name).changed() {
                            if on {
                                self.settings.langs.push(code.to_string());
                            } else {
                                self.settings.langs.retain(|l| l != code);
                            }
                            changed = true;
                        }
                        column += 1;
                        if column % 3 == 0 {
                            ui.end_row();
                        }
                    }
                });
            });
        let missing = self.missing();
        let d = self.download.lock().unwrap();
        let (running, progress, error) = (d.running, d.done as f32 / d.total.max(1) as f32, d.error.clone());
        drop(d);
        if running {
            ui.add(egui::ProgressBar::new(progress).show_percentage().fill(ACCENT));
        } else if self.settings.langs.is_empty() {
            ui.colored_label(Color32::LIGHT_RED, "Выберите хотя бы один язык");
        } else if missing.is_empty() {
            let all = engine::files(&self.settings.langs);
            ui.colored_label(OK, format!("✔ Всё скачано ({} МБ на диске). Работает без интернета.", mb(&all)));
        } else {
            let label = format!("⬇ Скачать модели: {} МБ", mb(&missing));
            if ui.add(egui::Button::new(RichText::new(label).color(Color32::WHITE)).fill(ACCENT)).clicked() {
                self.start_download(ui.ctx(), missing);
            }
        }
        if !error.is_empty() {
            ui.colored_label(Color32::LIGHT_RED, error);
        }
        if self.settings.langs.len() > 3 {
            ui.weak("Чем больше языков, тем чаще ошибки определения и тем больше нужно памяти.");
        }
        changed
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                let mut changed = self.languages(ui);
                ui.separator();
                ui.heading("Управление");
                egui::Grid::new("control").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
                    ui.label("Горячая клавиша");
                    egui::ComboBox::from_id_salt("hotkey")
                        .width(260.0)
                        .selected_text(store::HOTKEYS[self.settings.hotkey])
                        .show_ui(ui, |ui| {
                            for (i, k) in store::HOTKEYS.iter().enumerate() {
                                changed |= ui.selectable_value(&mut self.settings.hotkey, i, *k).changed();
                            }
                        });
                    ui.end_row();
                    ui.label("Как записывать");
                    ui.horizontal(|ui| {
                        changed |= ui.selectable_value(&mut self.settings.hold, false, "Нажал — начал, нажал — стоп").changed();
                        changed |= ui.selectable_value(&mut self.settings.hold, true, "Пока держу (рация)").changed();
                    });
                    ui.end_row();
                    ui.label("Распознавание");
                    ui.horizontal(|ui| {
                        changed |= ui.selectable_value(&mut self.settings.fast, false, "Точнее").changed();
                        changed |= ui.selectable_value(&mut self.settings.fast, true, "Быстрее").changed();
                    });
                    ui.end_row();
                    ui.label("Микрофон");
                    let shown = if self.settings.microphone.is_empty() { "Системный" } else { &self.settings.microphone };
                    egui::ComboBox::from_id_salt("mic")
                        .width(260.0)
                        .selected_text(shown.to_string())
                        .show_ui(ui, |ui| {
                            changed |= ui.selectable_value(&mut self.settings.microphone, String::new(), "Системный").changed();
                            for m in &self.microphones {
                                changed |= ui.selectable_value(&mut self.settings.microphone, m.clone(), m).changed();
                            }
                        });
                    ui.end_row();
                });
                if ui.checkbox(&mut self.autostart, "Запускать вместе с Windows").changed()
                    && !win::set_autostart(self.autostart)
                {
                    self.autostart = win::autostart();
                }
                ui.separator();
                ui.heading("Словарь");
                ui.label("«дата гард = Data Guard» — замена. Строка без «=» — термин, который стоит слышать внимательнее.");
                changed |= ui
                    .add(egui::TextEdit::multiline(&mut self.dictionary).desired_rows(4).desired_width(f32::INFINITY))
                    .changed();
                if changed {
                    self.save();
                }
                if !self.error.is_empty() {
                    ui.colored_label(Color32::LIGHT_RED, &self.error);
                }
                ui.add_space(6.0);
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
    let read = |n: &str| std::fs::read_to_string(dir.join(n)).unwrap_or_default();
    let mut app = App {
        settings: store::Settings::parse(&read("settings.txt")),
        dictionary: read("dictionary.txt"),
        autostart: win::autostart(),
        microphones: cpal::default_host()
            .input_devices()
            .map(|d| d.filter_map(|d| d.name().ok()).collect())
            .unwrap_or_default(),
        search: String::new(),
        download: Default::default(),
        error: String::new(),
    };
    if !dir.join("settings.txt").exists() {
        app.save();
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITLE)
            .with_inner_size([560.0, 680.0])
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
            cc.egui_ctx.set_theme(egui::Theme::Dark);
            add_system_fonts(&cc.egui_ctx);
            cc.egui_ctx.set_pixels_per_point(cc.egui_ctx.pixels_per_point() * 1.05);
            Ok(Box::new(app))
        }),
    );
}

// egui's built-in font lacks "ə" and CJK, which some language names use.
fn add_system_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let dir = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or_default()).join("Fonts");
    for name in ["segoeui.ttf", "msyh.ttc", "malgun.ttf"] {
        let Ok(bytes) = std::fs::read(dir.join(name)) else { continue };
        fonts.font_data.insert(name.into(), egui::FontData::from_owned(bytes).into());
        for family in fonts.families.values_mut() {
            family.push(name.into());
        }
    }
    ctx.set_fonts(fonts);
}
