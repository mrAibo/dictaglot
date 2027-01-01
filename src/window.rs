//! The main window and the settings window, each a process of its own. Every change is saved at
//! once; the agent and the other window pick it up.
use crate::{
    system,
    worker::{self, Msg},
};
use cpal::traits::{DeviceTrait, HostTrait};
use eframe::egui::{self, Button, Color32, FontFamily, FontId, Frame, Margin, RichText, Stroke, TextStyle};
use std::{
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};
use dictaglot::{
    catalog, engine,
    store::{self, Hotkey},
    text::{self, INTERFACE, t},
};

const SETTINGS: [&str; 3] = ["Dictaglot settings", "Dictaglot Einstellungen", "Настройки Dictaglot"];
const ACCENT: Color32 = Color32::from_rgb(99, 91, 255);
const LABELS: f32 = 130.0;
const NOT_SAVED: [&str; 3] = ["Could not save", "Speichern fehlgeschlagen", "Не удалось сохранить"];

#[derive(Default)]
struct Download {
    running: bool,
    done: u64,
    total: u64,
    error: String,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Main,
    Settings,
}

impl Page {
    fn titles(self) -> &'static [&'static str] {
        if self == Page::Main { &["Dictaglot"] } else { &SETTINGS }
    }

    fn title(self) -> &'static str {
        if self == Page::Main { "Dictaglot" } else { t(SETTINGS) }
    }
}

/// The text of an audio file, in the making or done.
#[derive(Default)]
struct Reading {
    name: String,
    running: bool,
    stop: bool,
    seconds: f32,
    length: Option<f32>,
    text: String,
    error: String,
}

/// The user has marked a wrong word in a dictation.
struct Mistake {
    dictation: String,
    wrong: String,
    right: String,
    /// Its text field needs the focus.
    fresh: bool,
}

/// The user is trying the microphone.
struct Trial {
    /// Listens while it lives.
    _stream: cpal::Stream,
    audio: mpsc::Receiver<Msg>,
    level: f32,
    heard: Instant,
}

struct App {
    page: Page,
    settings: store::Settings,
    dictionary: String,
    /// The dictionary file exists but is not UTF-8: saving would destroy it.
    unreadable: bool,
    autostart: bool,
    /// None until the system has listed them.
    microphones: Arc<Mutex<Option<Vec<String>>>>,
    trial: Option<Trial>,
    /// The user is choosing a hotkey: true once all keys have been up.
    choosing: Option<bool>,
    /// It is the correction key that the user is choosing.
    choosing_correction: bool,
    hotkey_error: &'static str,
    reading: Arc<Mutex<Reading>>,
    mistake: Option<Mistake>,
    adding: bool,
    search: String,
    /// The dictation that was copied last.
    copied: String,
    download: Arc<Mutex<Download>>,
    error: String,
    /// Of the content; the window follows it.
    height: f32,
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
            .map(|e| format!("{}: {e}", t(NOT_SAVED)))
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
            let mut before = 0;
            for f in files {
                let result = store::download(&dir, f, |n| {
                    state.lock().unwrap().done = before + n;
                    ctx.request_repaint();
                });
                before += f.size;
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
        let (color, text) = if running {
            (warn, t(["Downloading the models", "Modelle werden geladen", "Скачиваю модели"]))
        } else if self.settings.langs.is_empty() {
            (warn, t(["Choose a language", "Wählen Sie eine Sprache", "Выберите язык"]))
        } else if missing.is_empty() {
            (good, t(["Ready", "Bereit", "Готово к работе"]))
        } else {
            (warn, t(["Models are needed", "Modelle fehlen", "Нужно скачать модели"]))
        };
        ui.horizontal(|ui| {
            let (spot, _) = ui.allocate_exact_size([12.0, 12.0].into(), egui::Sense::hover());
            ui.painter().circle_filled(spot.center(), 5.0, color);
            ui.heading(text);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(t(["Settings", "Einstellungen", "Настройки"])).clicked() {
                    open("--settings");
                }
            });
        });
        ui.add_space(6.0);
        if running {
            ui.add(egui::ProgressBar::new(done as f32 / total.max(1) as f32).desired_height(8.0).fill(ACCENT));
            let of = t(["of", "von", "из"]);
            let keep = t(["Keep this window open.", "Lassen Sie dieses Fenster offen.", "Не закрывайте это окно."]);
            ui.weak(format!("{} {of} {} MB. {keep}", done / 1_000_000, total.div_ceil(1_000_000)));
        } else if missing.is_empty() && !self.settings.langs.is_empty() {
            let key = system::hotkey_name(self.settings.hotkey);
            ui.label(RichText::new(key).size(22.0).family(FontFamily::Name("bold".into())));
            ui.label(if self.settings.hold {
                t(["Hold while you speak. Esc cancels.", "Beim Sprechen halten. Esc bricht ab.", "Держите, пока говорите. Esc — отменить."])
            } else {
                t(["Press to start and to finish. Esc cancels.", "Drücken zum Starten und Beenden. Esc bricht ab.", "Нажмите, чтобы начать и закончить. Esc — отменить."])
            });
            if let Some(note) = system::system_note() {
                ui.add(egui::Label::new(RichText::new(note).color(warn)).wrap());
            }
        } else if !missing.is_empty() {
            ui.label(t(["Only once. After that it works without the internet.", "Nur einmal. Danach geht es ohne Internet.", "Один раз. Потом всё работает без интернета."]));
            ui.add_space(4.0);
            let label = format!("{} ({} MB)", t(["Download", "Herunterladen", "Скачать"]), mb(&missing));
            if ui.add(Button::new(RichText::new(label).color(Color32::WHITE)).fill(ACCENT)).clicked() {
                self.start_download(ui.ctx(), missing);
            }
        }
        if !error.is_empty() && !running {
            problem(ui, &format!("{}. {error}", t(["Download failed", "Laden fehlgeschlagen", "Не скачалось"])));
        }
    }

    fn languages(&mut self, ui: &mut egui::Ui) {
        let before = self.settings.langs.clone();
        let name = |code: &str| catalog::LANGUAGES.iter().find(|l| l.0 == code).map_or("", |l| t(l.1));
        ui.label(t(["I speak", "Ich spreche", "Я говорю"]));
        ui.horizontal_wrapped(|ui| {
            let automatic = (before.len() > 1).then(|| (String::new(), t(["Detect", "Erkennen", "Определять"])));
            for (code, name) in before.iter().map(|c| (c.clone(), name(c))).chain(automatic) {
                let on = self.settings.language == code || before.len() == 1;
                let text = if on { RichText::new(name).color(Color32::WHITE) } else { RichText::new(name) };
                let button = Button::new(text);
                if ui.add(if on { button.fill(ACCENT) } else { button }).clicked() {
                    self.settings.language = code;
                }
            }
            let label = if self.adding { t(["Close", "Schließen", "Свернуть"]) } else { t(["Languages…", "Sprachen…", "Языки…"]) };
            if ui.button(label).clicked() {
                self.adding = !self.adding;
                self.search.clear();
            }
        });
        if before.len() > 1 && self.settings.language.is_empty() {
            let text = t([
                "Detection takes some phrases for another language. Choosing the language is more accurate.",
                "Die Erkennung hält manche Sätze für eine andere Sprache. Genauer ist es, die Sprache zu wählen.",
                "Программа иногда путает языки. Точнее выбрать язык самому.",
            ]);
            ui.add(egui::Label::new(RichText::new(text).color(ui.visuals().warn_fg_color)).wrap());
        }
        if self.adding && !before.is_empty() {
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                for code in &before {
                    if ui.button(format!("{}  ×", name(code))).on_hover_text(t(["Remove", "Entfernen", "Убрать"])).clicked() {
                        self.settings.langs.retain(|l| l != code);
                        if self.settings.language == *code {
                            self.settings.language = self.settings.langs.first().cloned().unwrap_or_default();
                        }
                    }
                }
            });
        }
        if self.adding {
            let hint = t(["Find a language", "Sprache suchen", "Найти язык"]);
            ui.add(egui::TextEdit::singleline(&mut self.search).hint_text(hint).margin(Margin::symmetric(12, 7)).desired_width(f32::INFINITY));
            let query = self.search.trim().to_lowercase();
            let mut found: Vec<_> = catalog::LANGUAGES
                .iter()
                .filter(|(code, names, own)| {
                    !before.iter().any(|l| l == code)
                        && names.iter().chain([code, own]).any(|s| s.to_lowercase().contains(&query))
                })
                .collect();
            found.sort_by_key(|l| t(l.1));
            egui::ScrollArea::vertical().id_salt("languages").max_height(150.0).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (code, names, _) in &found {
                        if ui.button(t(*names)).clicked() {
                            self.settings.langs.push(code.to_string());
                            // the one and only language stays the chosen one
                            if before.len() < 2 && self.settings.language.is_empty() {
                                self.settings.language = self.settings.langs[0].clone();
                            }
                            self.search.clear();
                        }
                    }
                });
                if found.is_empty() {
                    ui.weak(t(["No such language here", "Diese Sprache gibt es hier nicht", "Такого языка здесь нет"]));
                }
            });
        }
        if self.settings.langs.len() > 3 {
            ui.weak(t([
                "The more languages, the more often they are confused and the more memory is used.",
                "Je mehr Sprachen, desto häufiger werden sie verwechselt und desto mehr Speicher wird belegt.",
                "Чем больше языков, тем чаще они путаются и тем больше нужно памяти.",
            ]));
        }
    }

    fn history(&mut self, ui: &mut egui::Ui) {
        let all = store::history();
        if !self.settings.history || all.is_empty() {
            return;
        }
        ui.add_space(14.0);
        let title = RichText::new(t(["Last dictations", "Letzte Diktate", "Последние диктовки"]));
        egui::CollapsingHeader::new(title).id_salt("history").show_unindented(ui, |ui| {
            ui.weak(t([
                "Mark a wrong word to put it in the dictionary.",
                "Markieren Sie ein falsches Wort, um es ins Wörterbuch aufzunehmen.",
                "Выделите неверное слово, чтобы добавить его в словарь.",
            ]));
            egui::ScrollArea::vertical().id_salt("dictations").max_height(260.0).min_scrolled_height(260.0).show(ui, |ui| {
                for text in all.iter().rev() {
                    ui.horizontal_top(|ui| {
                        let done = self.copied == *text;
                        let label = if done { t(["Copied", "Kopiert", "Скопировано"]) } else { t(["Copy", "Kopieren", "Копировать"]) };
                        if ui.add(Button::new(label).min_size([110.0, 0.0].into())).clicked() && system::copy(text) {
                            self.copied = text.clone();
                        }
                        let mut shown = text.as_str();
                        let field = egui::TextEdit::multiline(&mut shown).frame(false).desired_rows(1).desired_width(ui.available_width());
                        let field = field.show(ui);
                        let marked = field.cursor_range.filter(|r| !r.is_empty() && ui.input(|i| i.pointer.any_released()));
                        if let Some(wrong) = marked.and_then(|r| whole_words(text, r.as_sorted_char_range())) {
                            self.mistake = Some(Mistake { dictation: text.clone(), right: wrong.clone(), wrong, fresh: true });
                        }
                    });
                    if self.mistake.as_ref().is_some_and(|m| m.dictation == *text) {
                        self.mistake(ui);
                    }
                }
            });
        });
    }

    /// The right spelling of a marked word goes to the dictionary and into the dictation.
    fn mistake(&mut self, ui: &mut egui::Ui) {
        let Some(m) = &mut self.mistake else { return };
        let (mut save, mut close) = (false, false);
        ui.horizontal(|ui| {
            ui.label(format!("{} =", m.wrong));
            let field = ui.add(egui::TextEdit::singleline(&mut m.right).margin(Margin::symmetric(12, 7)).desired_width(150.0));
            // the click that marked the word would take the focus away again
            if m.fresh && !ui.input(|i| i.pointer.any_released()) {
                m.fresh = false;
                field.request_focus();
            }
            save = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            save |= ui.button(t(["To the dictionary", "Ins Wörterbuch", "В словарь"])).clicked();
            close = ui.button("×").on_hover_text(t(["Close", "Schließen", "Закрыть"])).clicked();
        });
        ui.weak(t(["From now on always written like this.", "Wird künftig immer so geschrieben.", "Теперь всегда будет писаться так."]));
        if save && !m.right.trim().is_empty() && m.right != m.wrong {
            let right = m.right.trim();
            let result = store::teach(&m.wrong, right).and_then(|_| store::amend(&m.dictation, &m.dictation.replace(&m.wrong, right)));
            self.error = result.err().map(|e| format!("{}: {e}", t(NOT_SAVED))).unwrap_or_default();
            close = true;
        }
        if close {
            self.mistake = None;
        }
    }

    /// The text of an audio file that is dropped on the window.
    fn reading(&mut self, ui: &mut egui::Ui) {
        ui.add_space(14.0);
        let dropped = ui.input(|i| i.raw.dropped_files.iter().find_map(|f| f.path.clone()));
        let mut r = self.reading.lock().unwrap();
        if let Some(path) = dropped.filter(|_| !r.running) {
            *r = Reading { name: path.file_name().unwrap_or_default().to_string_lossy().into(), running: true, ..Default::default() };
            let (state, settings, ctx) = (self.reading.clone(), self.settings.clone(), ui.ctx().clone());
            let job = std::thread::Builder::new().stack_size(12 * 1024 * 1024);
            let job = job.spawn(move || {
                let result = read_file(&path, &settings, &state, &ctx);
                let mut r = state.lock().unwrap();
                r.running = false;
                r.error = result.err().unwrap_or_default();
                ctx.request_repaint();
            });
            r.running = job.is_ok();
        }
        if r.name.is_empty() {
            ui.weak(t([
                "Drop an audio file here to get its text.",
                "Ziehen Sie eine Audiodatei hierher, um ihren Text zu bekommen.",
                "Перетащите сюда аудиофайл, чтобы получить его текст.",
            ]));
            return;
        }
        ui.horizontal(|ui| {
            if r.running {
                r.stop |= ui.button(t(["Stop", "Stopp", "Стоп"])).clicked();
            } else if !r.text.is_empty() {
                let done = self.copied == r.text;
                let label = if done { t(["Copied", "Kopiert", "Скопировано"]) } else { t(["Copy", "Kopieren", "Копировать"]) };
                if ui.button(label).clicked() && system::copy(&r.text) {
                    self.copied = r.text.clone();
                }
            }
            ui.add(egui::Label::new(&r.name).truncate());
        });
        if r.running {
            let time = |s: f32| format!("{}:{:02}", s as u32 / 60, s as u32 % 60);
            if let Some(length) = r.length.filter(|l| *l > 0.0) {
                ui.add(egui::ProgressBar::new(r.seconds / length).desired_height(8.0).fill(ACCENT));
            }
            ui.weak(format!("{}{}", time(r.seconds), r.length.map(|l| format!(" / {}", time(l))).unwrap_or_default()));
        } else if !r.error.is_empty() {
            problem(ui, &r.error);
        } else if r.text.is_empty() {
            ui.weak(t(["No speech recognized", "Keine Sprache erkannt", "Речь не распознана"]));
        }
        if !r.text.is_empty() {
            egui::ScrollArea::vertical().id_salt("file").max_height(260.0).min_scrolled_height(260.0).stick_to_bottom(r.running).show(ui, |ui| {
                ui.add(egui::Label::new(&r.text).wrap());
            });
        }
    }

    /// Takes the next key pressed as the hotkey.
    fn choose_hotkey(&mut self, ctx: &egui::Context) {
        let Some(ready) = self.choosing else { return };
        let key = system::pressed_key(ctx);
        if !ctx.input(|i| i.focused) || key == Some(0x1B) {
            self.stop_choosing();
        } else if !ready {
            // the click or key that pressed the button is not the answer
            self.choosing = Some(key.is_none() && system::modifiers(ctx) == 0);
        } else if let Some(key) = key {
            let hotkey = Hotkey { mods: system::modifiers(ctx), key };
            let other = if self.choosing_correction { self.settings.hotkey } else { self.settings.correction };
            self.hotkey_error = if !hotkey.usable() {
                self.choosing = Some(false);
                t(["Add Ctrl, Alt or Win, or take F1 to F24", "Mit Strg, Alt oder Win, oder F1 bis F24", "Добавьте Ctrl, Alt или Win либо возьмите F1–F24"])
            } else if hotkey == other {
                self.choosing = Some(false);
                t(["Dictaglot already uses these keys", "Dictaglot nutzt diese Tasten schon", "Dictaglot уже использует эти клавиши"])
            } else if !system::hotkey_free(hotkey) {
                self.choosing = Some(false);
                t(["Another program uses these keys", "Ein anderes Programm nutzt diese Tasten", "Это сочетание занято другой программой"])
            } else {
                *(if self.choosing_correction { &mut self.settings.correction } else { &mut self.settings.hotkey }) = hotkey;
                self.save(store::SETTINGS, &self.settings.format());
                self.stop_choosing();
                ""
            };
        }
        ctx.request_repaint_after(Duration::from_millis(15));
    }

    fn stop_choosing(&mut self) {
        if self.choosing.take().is_some() {
            self.hotkey_error = "";
            system::tell_agent(false);
        }
    }

    fn microphone(&mut self, ui: &mut egui::Ui) {
        let list = self.microphones.lock().unwrap().clone();
        let system = t(["As in the system", "Wie im System", "Как в системе"]);
        let before = self.settings.microphone.clone();
        row(ui, t(["Microphone", "Mikrofon", "Микрофон"]), |ui| {
            let test = if self.trial.is_some() { t(["Stop", "Stopp", "Стоп"]) } else { t(["Test", "Testen", "Проверить"]) };
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(test).clicked() {
                    self.trial = if self.trial.is_some() { None } else { self.listen() };
                }
                let chosen = &mut self.settings.microphone;
                let gone = list.as_ref().is_some_and(|l| !chosen.is_empty() && !l.contains(chosen));
                let shown = match (chosen.as_str(), gone) {
                    ("", _) => system.to_string(),
                    (m, true) => format!("{m} ({})", t(["not connected", "nicht verbunden", "не подключён"])),
                    (m, false) => m.to_string(),
                };
                egui::ComboBox::from_id_salt("microphone").width(ui.available_width()).truncate().selected_text(shown).show_ui(ui, |ui| {
                    ui.selectable_value(chosen, String::new(), system);
                    for m in list.iter().flatten() {
                        ui.selectable_value(chosen, m.clone(), m);
                    }
                });
            });
        });
        if self.trial.is_some() && self.settings.microphone != before {
            self.trial = self.listen();
        }
        let Some(trial) = &mut self.trial else { return };
        let mut lost = false;
        for msg in trial.audio.try_iter() {
            match msg {
                Msg::Audio(x) => trial.level = worker::loudness(&x).max(trial.level * 0.9),
                Msg::AudioLost => lost = true,
                _ => {}
            }
        }
        if trial.level > 0.15 {
            trial.heard = Instant::now();
        }
        row(ui, "", |ui| {
            ui.vertical(|ui| {
                ui.add(egui::ProgressBar::new(trial.level).desired_height(8.0).fill(good(ui)));
                ui.weak(if trial.heard.elapsed() < Duration::from_secs(3) {
                    t(["Speak: the bar should move", "Sprechen Sie: Der Balken soll sich bewegen", "Говорите: полоска должна двигаться"])
                } else {
                    t([
                        "Silence. Check the microphone and its privacy settings of the system",
                        "Stille. Prüfen Sie das Mikrofon und seine Freigabe im System",
                        "Тишина. Проверьте микрофон и доступ к нему в настройках системы",
                    ])
                });
            });
        });
        if lost {
            self.trial = None;
            self.error = t(["The microphone was disconnected", "Das Mikrofon wurde getrennt", "Микрофон отключился"]).into();
        }
        ui.ctx().request_repaint_after(Duration::from_millis(33));
    }

    fn listen(&mut self) -> Option<Trial> {
        let (tx, audio) = mpsc::channel();
        match worker::microphone(&self.settings.microphone, tx) {
            Ok((stream, _)) => {
                self.error.clear();
                Some(Trial { _stream: stream, audio, level: 0.0, heard: Instant::now() })
            }
            Err(e) => {
                self.error = e;
                None
            }
        }
    }

    fn key(&mut self, ui: &mut egui::Ui, name: &str, correction: bool) {
        let chosen = self.choosing.is_some() && self.choosing_correction == correction;
        row(ui, name, |ui| {
            let label = if chosen {
                t(["Press the new keys, Esc keeps the old", "Neue Tasten drücken, Esc behält die alten", "Нажмите новые клавиши, Esc — оставить"]).to_string()
            } else {
                system::hotkey_name(if correction { self.settings.correction } else { self.settings.hotkey })
            };
            let button = Button::new(label).min_size([ui.available_width(), 0.0].into());
            let hint = if correction {
                t([
                    "Recognizes the last phrase in your next language. Click to change",
                    "Erkennt den letzten Satz in Ihrer nächsten Sprache. Zum Ändern klicken",
                    "Распознаёт последнюю фразу на следующем из ваших языков. Нажмите, чтобы изменить",
                ])
            } else {
                t(["Click to change", "Zum Ändern klicken", "Нажмите, чтобы изменить"])
            };
            let response = ui.add(button).on_hover_text(hint);
            if response.clicked() && self.choosing.is_none() {
                // Space or Enter would press the button again
                response.surrender_focus();
                self.choosing = Some(false);
                self.choosing_correction = correction;
                self.hotkey_error = "";
                system::tell_agent(true);
            }
        });
        if !self.hotkey_error.is_empty() && self.choosing_correction == correction {
            row(ui, "", |ui| problem(ui, self.hotkey_error));
        }
    }

    fn control(&mut self, ui: &mut egui::Ui) {
        self.key(ui, t(["Hotkey", "Tastenkürzel", "Горячая клавиша"]), false);
        self.key(ui, t(["Wrong language", "Falsche Sprache", "Другой язык"]), true);
        row(ui, t(["Mode", "Modus", "Режим"]), |ui| {
            let names = [
                (false, t(["Press and speak", "Drücken und sprechen", "Нажать и говорить"])),
                (true, t(["Hold to speak", "Halten zum Sprechen", "Говорить, пока держу"])),
            ];
            choice(ui, &mut self.settings.hold, &names);
        });
        self.microphone(ui);
        row(ui, t(["Startup", "Autostart", "Автозапуск"]), |ui| {
            let label = t(["Start when I sign in", "Beim Anmelden starten", "Запускать при входе в систему"]);
            if ui.checkbox(&mut self.autostart, label).changed() && !system::set_autostart(self.autostart) {
                self.autostart = system::autostart();
            }
        });
        row(ui, t(["History", "Verlauf", "История"]), |ui| {
            let label = t(["Keep the last 50 dictations", "Die letzten 50 Diktate behalten", "Хранить последние 50 диктовок"]);
            let hint = t([
                "In the file history.txt on this computer. Switching it off deletes them.",
                "In der Datei history.txt auf diesem Computer. Ausschalten löscht sie.",
                "В файле history.txt на этом компьютере. Если выключить, они сотрутся.",
            ]);
            ui.checkbox(&mut self.settings.history, label).on_hover_text(hint);
        });
        row(ui, t(["Fillers", "Fülllaute", "Заминки"]), |ui| {
            let mut leave_out = !self.settings.fillers;
            ui.checkbox(&mut leave_out, t(["Leave out “uh” and “um”", "„äh“ und „ähm“ weglassen", "Убирать «э-э» и «эм»"]));
            self.settings.fillers = !leave_out;
        });
    }

    fn words(&mut self, ui: &mut egui::Ui) {
        ui.weak(t([
            "One per line. “data gard = Data Guard” replaces words, “Kubernetes” helps to hear a term.",
            "Eins pro Zeile. „data gard = Data Guard“ ersetzt Wörter, „Kubernetes“ hilft, einen Begriff zu erkennen.",
            "По одному в строке. «дата гард = Data Guard» заменяет слова, «Kubernetes» помогает расслышать термин.",
        ]));
        if self.unreadable {
            problem(ui, t([
                "dictionary.txt is not in UTF-8. Save it as UTF-8 and open this window again.",
                "dictionary.txt ist nicht in UTF-8. Speichern Sie die Datei als UTF-8 und öffnen Sie dieses Fenster erneut.",
                "Файл dictionary.txt не в UTF-8. Пересохраните его в UTF-8 и откройте это окно снова.",
            ]));
            return;
        }
        let id = egui::Id::new("dictionary");
        // the main window adds words as well
        if !ui.memory(|m| m.has_focus(id)) {
            self.dictionary = std::fs::read_to_string(store::dir().join(store::DICTIONARY)).unwrap_or_default();
        }
        let field = egui::TextEdit::multiline(&mut self.dictionary).id(id).desired_rows(4).margin(Margin::symmetric(12, 8)).desired_width(f32::INFINITY);
        if ui.add(field).changed() {
            self.save(store::DICTIONARY, &self.dictionary.clone());
        }
    }

    fn settings(&mut self, ui: &mut egui::Ui) {
        card(ui, t(["Dictation", "Diktat", "Диктовка"]), |ui| self.control(ui));
        card(ui, t(["Dictionary", "Wörterbuch", "Словарь"]), |ui| self.words(ui));
        card(ui, t(["Interface language", "Sprache der Oberfläche", "Язык интерфейса"]), |ui| {
            choice(ui, &mut self.settings.interface, &[0, 1, 2].map(|i| (i, INTERFACE[i].1)));
        });
    }
}

fn read_file(path: &std::path::Path, settings: &store::Settings, state: &Mutex<Reading>, ctx: &egui::Context) -> Result<(), String> {
    let mut engine = engine::Engine::default();
    worker::load(&mut engine, settings)?;
    let mut tr = worker::transcriber(&engine, settings, Default::default());
    // whoever speaks there does not speak to us
    tr.commands = false;
    let mut samples = 0;
    dictaglot::file::read(path, |sound, length| {
        tr.push(sound);
        samples += sound.len();
        let mut r = state.lock().unwrap();
        r.seconds = samples as f32 / 16000.0;
        r.length = length;
        if r.text.len() != tr.text().len() {
            r.text = tr.text().into();
        }
        ctx.request_repaint_after(Duration::from_millis(100));
        !r.stop && tr.error().is_none()
    })?;
    if let Some(e) = tr.error() {
        return Err(e.into());
    }
    let text = tr.finish().text;
    state.lock().unwrap().text = text;
    Ok(())
}

/// The words that a selection (in characters) touches, without the punctuation around them.
fn whole_words(text: &str, selection: std::ops::Range<usize>) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut range = selection.start.min(chars.len())..selection.end.min(chars.len());
    while range.start < range.end && !chars[range.start].is_alphanumeric() {
        range.start += 1;
    }
    while range.start < range.end && !chars[range.end - 1].is_alphanumeric() {
        range.end -= 1;
    }
    if range.is_empty() {
        return None;
    }
    while range.start > 0 && !chars[range.start - 1].is_whitespace() {
        range.start -= 1;
    }
    while range.end < chars.len() && !chars[range.end].is_whitespace() {
        range.end += 1;
    }
    let words: String = chars[range].iter().collect();
    Some(words.trim_matches(|c: char| !c.is_alphanumeric()).into())
}

/// Opens "--window" or "--settings".
pub fn open(window: &str) {
    if let Ok(mut child) = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).arg(window).spawn()) {
        // on Unix a process nobody waits for stays in the list after its end
        std::thread::spawn(move || child.wait());
    }
}

fn problem(ui: &mut egui::Ui, text: &str) {
    ui.colored_label(ui.visuals().error_fg_color, text);
}

/// Buttons side by side, one of them chosen.
fn choice<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, options: &[(T, &str)]) {
    let n = options.len() as f32;
    let width = (ui.available_width() - ui.spacing().item_spacing.x * (n - 1.0)) / n;
    ui.horizontal(|ui| {
        for &(option, name) in options {
            let on = *value == option;
            let text = if on { RichText::new(name).color(Color32::WHITE) } else { RichText::new(name) };
            let button = Button::new(text).min_size([width, 0.0].into());
            if ui.add(if on { button.fill(ACCENT) } else { button }).clicked() {
                *value = option;
            }
        }
    });
}

fn good(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode { Color32::from_rgb(112, 255, 214) } else { Color32::from_rgb(0, 140, 100) }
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

fn card(ui: &mut egui::Ui, title: &str, content: impl FnOnce(&mut egui::Ui)) {
    Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .stroke(ui.visuals().window_stroke)
        .corner_radius(12)
        .inner_margin(Margin::symmetric(18, 16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.heading(title);
            ui.add_space(2.0);
            content(ui)
        });
    ui.add_space(4.0);
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        // the other window may have changed them
        self.settings = store::Settings::load();
        ctx.request_repaint_after(Duration::from_secs(1));
        text::set(self.settings.interface);
        if ctx.input(|i| i.viewport().title.as_deref() != Some(self.page.title())) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.page.title().into()));
        }
        self.choose_hotkey(ctx);
        let before = self.settings.clone();
        let page = Frame::new().fill(ctx.style().visuals.panel_fill).inner_margin(Margin { left: 18, right: 6, top: 16, bottom: 14 });
        let height = egui::CentralPanel::default().frame(page).show(ctx, |ui| {
            let area = egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.set_max_width(ui.available_width() - 12.0);
                match self.page {
                    Page::Main => {
                        self.status(ui);
                        ui.add_space(14.0);
                        self.languages(ui);
                        self.history(ui);
                        self.reading(ui);
                    }
                    Page::Settings => self.settings(ui),
                }
                if !self.error.is_empty() {
                    problem(ui, &self.error);
                }
            });
            area.content_size.y + 30.0
        });
        // only when the content changes: the user may want another size
        if (height.inner - self.height).abs() > 1.0 {
            self.height = height.inner;
            let size = [ctx.screen_rect().width(), self.height.min(720.0)];
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size.into()));
        }
        if self.settings != before {
            self.save(store::SETTINGS, &self.settings.format());
            if !self.settings.history {
                // after the setting, so that the agent writes nothing more
                let _ = std::fs::remove_file(store::dir().join(store::HISTORY));
            }
        }
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.stop_choosing();
        #[cfg(unix)]
        system::leave_clipboard();
    }
}

pub fn run(page: Page) {
    // one window of each kind is enough; it may have been opened in another language
    if system::raise(page.titles()) {
        return;
    }
    let dir = store::dir();
    let dictionary = std::fs::read_to_string(dir.join(store::DICTIONARY));
    let mut app = App {
        page,
        settings: store::Settings::load(),
        unreadable: dictionary.as_ref().is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound),
        dictionary: dictionary.unwrap_or_default(),
        autostart: system::autostart(),
        microphones: Default::default(),
        trial: None,
        choosing: None,
        choosing_correction: false,
        hotkey_error: "",
        reading: Default::default(),
        mistake: None,
        adding: false,
        search: String::new(),
        copied: String::new(),
        download: Default::default(),
        error: String::new(),
        height: 0.0,
    };
    text::set(app.settings.interface);
    if !dir.join(store::SETTINGS).exists() {
        app.save(store::SETTINGS, &app.settings.format());
    }
    let size = if page == Page::Main { [500.0, 200.0] } else { [600.0, 610.0] };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(page.title())
            .with_inner_size(size)
            .with_min_inner_size([420.0, 160.0])
            .with_icon(egui::IconData {
                rgba: include_bytes!("../assets/icon64.rgba").to_vec(),
                width: 64,
                height: 64,
            }),
        ..Default::default()
    };
    let _ = eframe::run_native(
        page.title(),
        options,
        Box::new(|cc| {
            system::listen_raise(page.titles(), &cc.egui_ctx);
            look(&cc.egui_ctx);
            add_fonts(&cc.egui_ctx, &app.settings.langs);
            // the system can take a second to list the microphones; the window doesn't wait for it
            let (list, ctx) = (app.microphones.clone(), cc.egui_ctx.clone());
            if page == Page::Settings {
                std::thread::spawn(move || {
                    let found = cpal::default_host()
                        .input_devices()
                        .map(|d| d.filter_map(|d| d.name().ok()).collect())
                        .unwrap_or_default();
                    *list.lock().unwrap() = Some(found);
                    ctx.request_repaint();
                });
            }
            Ok(Box::new(app))
        }),
    );
}

/// Colours and sizes; dark or light as the system is set.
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

/// The extra fonts are tens of megabytes, so they are read only for the languages that need them.
pub fn add_fonts(ctx: &egui::Context, langs: &[String]) {
    let mut fonts = egui::FontDefinitions::default();
    let dir = system::font_dir();
    let mut read = |name: &str| {
        let bytes = std::fs::read(dir.join(name)).ok()?;
        fonts.font_data.insert(name.into(), egui::FontData::from_owned(bytes).into());
        Some(name.to_string())
    };
    let [regular, bold] = system::FONTS.map(&mut read);
    let more: Vec<String> = system::extra_fonts(langs).iter().copied().filter_map(read).collect();
    let builtin = fonts.families[&FontFamily::Proportional].clone();
    let family = |first: &[Option<String>]| first.iter().flatten().chain(&builtin).chain(&more).cloned().collect();
    fonts.families.insert(FontFamily::Name("bold".into()), family(&[bold, regular.clone()]));
    fonts.families.insert(FontFamily::Proportional, family(&[regular]));
    ctx.set_fonts(fonts);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_whole_words() {
        let text = "Das ist „Herr Paschin“, ja.";
        assert_eq!(whole_words(text, 11..16).as_deref(), Some("Herr Paschin"));
        assert_eq!(whole_words(text, 7..8), None);
        assert_eq!(whole_words(text, 1..2).as_deref(), Some("Das"));
    }
}
