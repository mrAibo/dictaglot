//! The recognition thread. Audio is queued without limit, so a slow moment delays the text
//! instead of breaking the recording.
use crate::system::{self, Window};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::{
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};
use dictaglot::{
    audio::Resampler,
    engine::{self, Engine, Take, Transcriber},
    store::{self, Hotkey, Settings},
    text::t,
    words::Dictionary,
};

const VK_ESCAPE: u16 = 0x1B;

pub enum Msg {
    Toggle,
    /// The hotkey went down in "hold to talk" mode; the key to watch for its release.
    Hold(u16),
    Reload,
    CopyLast,
    /// The last phrase was in another language.
    Correct,
    Audio(Vec<f32>),
    AudioLost,
}

#[derive(Default, Clone, Copy, PartialEq)]
pub enum Stage {
    #[default]
    Idle,
    /// The hotkey was heard, but the microphone is not open yet.
    Starting,
    Recording,
    /// The last words are being recognized.
    Finishing,
}

#[derive(Default, Clone, PartialEq)]
pub struct Status {
    pub stage: Stage,
    /// Set by the agent: drop the current recording.
    pub cancel: bool,
    pub lang: String,
    pub preview: String,
    pub seconds: u64,
    pub level: f32,
    /// A note shown after or instead of a recording.
    pub note: String,
    /// The note tells of a problem.
    pub problem: bool,
    pub note_until: Option<Instant>,
    /// The key that sends `Msg::Correct`, if there are several languages.
    pub correction: Option<Hotkey>,
    /// It also works for a while after the recording.
    pub correct_until: Option<Instant>,
}

pub type Shared = Arc<Mutex<Status>>;

/// A recording ends by itself after this long, in case it was forgotten.
const LIMIT: u64 = 30 * 60;
/// Unused for so long, the models leave the memory; loading them again takes well under a second.
const IDLE: Duration = Duration::from_secs(10 * 60);
/// Correcting presses Backspace, so it must come before the user goes on typing or moves the cursor.
const CORRECT: Duration = Duration::from_secs(10);

impl Status {
    /// The correction key, while it is ours.
    pub fn correction_key(&self) -> Option<Hotkey> {
        self.correction.filter(|_| self.stage != Stage::Idle || self.correct_until.is_some_and(|t| t > Instant::now()))
    }

    /// Shows a message for a moment; `Err` is a problem and stays longer.
    pub fn say(&mut self, text: Result<&str, &str>) {
        self.problem = text.is_err();
        self.note = text.unwrap_or_else(|e| e).into();
        self.note_until = Some(Instant::now() + Duration::from_millis(if self.problem { 6000 } else { 1500 }));
    }
}

/// Starts or stops a recording. `held`: the key to watch in "hold to talk" mode.
pub fn toggle(shared: &Shared, tx: &mpsc::Sender<Msg>, held: Option<u16>) {
    let mut status = shared.lock().unwrap();
    let msg = match status.stage {
        Stage::Finishing => return,
        Stage::Starting | Stage::Recording => Msg::Toggle,
        Stage::Idle => {
            // shown at once, even if the models are still loading
            *status = Status { stage: Stage::Starting, ..Default::default() };
            held.map_or(Msg::Toggle, Msg::Hold)
        }
    };
    let _ = tx.send(msg);
}

/// Shown until the first words come.
pub fn hint(s: &Status) -> String {
    let speak = t(["Speak. Esc cancels", "Sprechen Sie. Esc bricht ab", "Говорите. Esc — отменить"]);
    let other = t(["another language", "andere Sprache", "другой язык"]);
    s.correction.map_or(speak.into(), |key| format!("{speak}, {} — {other}", system::hotkey_name(key)))
}

/// Ends the recording, if any, and tells how it went. `correct`: its last phrase can be corrected.
fn note(shared: &Shared, text: Result<&str, &str>, correct: bool) {
    let mut s = shared.lock().unwrap();
    s.stage = Stage::Idle;
    s.say(text);
    s.correct_until = correct.then(|| Instant::now() + CORRECT);
    if let (Some(key), false, true) = (s.correction, s.problem, correct) {
        let other = t(["Another language:", "Andere Sprache:", "Другой язык:"]);
        s.note = format!("{}. {other} {}", s.note, system::hotkey_name(key));
        s.note_until = Some(Instant::now() + Duration::from_secs(3));
    }
}

pub fn load(engine: &mut Engine, s: &Settings) -> Result<(), String> {
    let dir = store::dir().join("models");
    if engine::files(&s.langs).iter().any(|f| !store::present(&dir, f)) {
        let text = ["Open Dictaglot and download the models", "Öffnen Sie Dictaglot und laden Sie die Modelle", "Откройте Dictaglot и скачайте модели"];
        return Err(t(text).into());
    }
    engine.load(&dir, &s.langs)
}

pub fn run(rx: mpsc::Receiver<Msg>, tx: mpsc::Sender<Msg>, shared: Shared) {
    let mut engine = Engine::default();
    let mut last = String::new();
    let mut done: Option<Done> = None;
    let _ = load(&mut engine, &Settings::load());
    loop {
        let msg = match rx.recv_timeout(IDLE) {
            Ok(msg) => msg,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                engine = Engine::default();
                done = None;
                continue;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        };
        let held = match msg {
            Msg::Toggle => None,
            Msg::Hold(key) => Some(key),
            Msg::Reload => {
                let _ = load(&mut engine, &Settings::load());
                continue;
            }
            Msg::CopyLast => {
                if !last.is_empty() && system::copy(&last) {
                    note(&shared, Ok(t(["Copied", "Kopiert", "Скопировано"])), false);
                }
                continue;
            }
            Msg::Correct => {
                // the time is checked here too: the key may have waited in the queue
                let in_time = shared.lock().unwrap().correction_key().is_some();
                if let Some(d) = done.as_mut().filter(|_| in_time) {
                    shared.lock().unwrap().stage = Stage::Finishing;
                    let noted = !d.take.text.trim().is_empty();
                    let result = load(&mut engine, &d.settings).and_then(|_| {
                        let before = d.take.text.clone();
                        d.correct(&engine);
                        let same = d.take.text == before;
                        let result = d.deliver(&mut last, noted)?;
                        Ok(if same { t(["Nothing recognized in that language", "In dieser Sprache nichts erkannt", "На этом языке ничего не распознано"]).into() } else { result })
                    });
                    note(&shared, result.as_deref().map_err(String::as_str), true);
                }
                continue;
            }
            Msg::Audio(_) | Msg::AudioLost => continue,
        };
        // taken now: the user may switch windows while the microphone opens
        let target = system::foreground();
        // answer the key at once; the microphone takes a moment
        *shared.lock().unwrap() = Status { stage: Stage::Starting, ..Default::default() };
        let s = Settings::load();
        shared.lock().unwrap().correction = (s.langs.len() > 1).then_some(s.correction);
        done = None;
        // the microphone first: what is said while the models load waits in the queue
        let result = microphone(&s.microphone, tx.clone()).and_then(|mic| {
            shared.lock().unwrap().stage = Stage::Recording;
            load(&mut engine, &s)?;
            record(&engine, &s, mic, target, held, &rx, &tx, &shared, &mut last, &mut done)
        });
        note(&shared, result.as_deref().map_err(String::as_str), done.is_some());
    }
}

/// Sends what the microphone hears as `Msg::Audio` while the stream lives.
pub fn microphone(name: &str, tx: mpsc::Sender<Msg>) -> Result<(cpal::Stream, u32), String> {
    let failed = |e: &dyn std::fmt::Display| format!("{}: {e}", t(["Microphone", "Mikrofon", "Микрофон"]));
    let host = cpal::default_host();
    // listing the devices can take seconds on Linux, so not without need
    let named = if name.is_empty() { None } else { host.input_devices().ok() };
    let device = named
        .and_then(|mut d| d.find(|d| d.name().is_ok_and(|n| n == name)))
        .or_else(|| host.default_input_device())
        .ok_or(t(["No microphone found", "Kein Mikrofon gefunden", "Микрофон не найден"]))?;
    let config = device
        .default_input_config()
        .map_err(|e| failed(&e))?;
    let channels = config.channels() as usize;
    let rate = config.sample_rate().0;
    let lost = tx.clone();
    let on_error = move |_| {
        let _ = lost.send(Msg::AudioLost);
    };
    macro_rules! stream {
        ($t:ty) => {
            device.build_input_stream(
                &config.clone().into(),
                move |data: &[$t], _| {
                    let mono = data
                        .chunks_exact(channels)
                        .map(|f| {
                            f.iter()
                                .map(|&v| <f32 as cpal::FromSample<$t>>::from_sample_(v))
                                .sum::<f32>()
                                / channels as f32
                        })
                        .collect();
                    let _ = tx.send(Msg::Audio(mono));
                },
                on_error,
                None,
            )
        };
    }
    let stream = match config.sample_format() {
        cpal::SampleFormat::F32 => stream!(f32),
        cpal::SampleFormat::I16 => stream!(i16),
        cpal::SampleFormat::I32 => stream!(i32),
        cpal::SampleFormat::U16 => stream!(u16),
        f => return Err(failed(&f)),
    }
    .map_err(|e| failed(&e))?;
    stream.play().map_err(|e| failed(&e))?;
    Ok((stream, rate))
}

/// 0..1, about as the ear hears it.
pub fn loudness(x: &[f32]) -> f32 {
    let mean = x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32;
    (mean.sqrt() * 14.0).sqrt().min(1.0)
}

/// Where the words go. Typing stops for good once it is impossible: `lost` says why.
struct Output {
    target: Window,
    typed: String,
    lost: Option<&'static str>,
}

/// The length of what `a` and `b` begin with alike.
fn common(a: &str, b: &str) -> usize {
    a.chars().zip(b.chars()).take_while(|(x, y)| x == y).map(|(x, _)| x.len_utf8()).sum()
}

impl Output {
    /// Types what is new in `text` and erases what is no longer in it.
    fn send(&mut self, text: &str) {
        // Held Ctrl/Alt would turn typed letters into shortcuts.
        if self.lost.is_some() || text == self.typed || system::modifiers_down() {
            return;
        }
        let same = common(&self.typed, text);
        let keys = "\u{8}".repeat(self.typed[same..].chars().count()) + &text[same..];
        if system::foreground() != self.target {
            self.lost = Some(t(["The window changed", "Das Fenster hat gewechselt", "Окно сменилось"]));
        } else if system::refuses_input(self.target) || !system::type_text(&keys) {
            self.lost = Some(system::refusal());
        } else {
            self.typed = text.into();
        }
    }
}

/// A finished recording.
struct Done {
    take: Take,
    out: Output,
    settings: Settings,
}

pub fn transcriber<'e>(engine: &'e Engine, s: &Settings, take: Take) -> Transcriber<'e> {
    let dictionary = std::fs::read_to_string(store::dir().join(store::DICTIONARY)).unwrap_or_default();
    let mut tr = engine.resume(&s.langs, &s.language, Dictionary::parse(&dictionary), take);
    tr.fillers = s.fillers;
    tr
}

impl Done {
    fn correct(&mut self, engine: &Engine) {
        let mut tr = transcriber(engine, &self.settings, std::mem::take(&mut self.take));
        tr.next_language();
        self.take = tr.finish();
    }

    /// Brings the text to the window, or to the clipboard if that is impossible.
    fn deliver(&mut self, last: &mut String, corrects: bool) -> Result<String, String> {
        let wait = Instant::now();
        while system::modifiers_down() && wait.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(20));
        }
        let text = &self.take.text;
        self.out.send(text);
        if !text.trim().is_empty() {
            *last = text.clone();
            store::remember(text, corrects);
        }
        if self.out.typed != *text {
            let why = self.out.lost.unwrap_or(t(["Ctrl, Alt or Shift was held down", "Strg, Alt oder Umschalt war gedrückt", "Были зажаты Ctrl, Alt или Shift"]));
            let rest = text[common(&self.out.typed, text)..].trim_start_matches(' ');
            let how = if rest.is_empty() {
                t(["The last words were not erased", "Die letzten Wörter wurden nicht gelöscht", "Последние слова не стёрты"])
            } else if system::copy(rest) {
                t(system::PASTE)
            } else {
                t(["Copy the text from the tray menu", "Text im Infobereich-Menü kopieren", "Скопируйте текст из меню в трее"])
            };
            return Err(format!("{why}. {how}"));
        }
        Ok(t(["Done", "Fertig", "Готово"]).into())
    }
}

/// `last` gets everything recognized, also when the recording is cancelled or fails.
#[allow(clippy::too_many_arguments)]
fn record(
    engine: &Engine,
    s: &Settings,
    (stream, rate): (cpal::Stream, u32),
    target: Window,
    held: Option<u16>,
    rx: &mpsc::Receiver<Msg>,
    tx: &mpsc::Sender<Msg>,
    shared: &Shared,
    last: &mut String,
    done: &mut Option<Done>,
) -> Result<String, String> {
    let mut out = Output { target, typed: String::new(), lost: None };
    let mut resampler = Resampler::new(rate);
    let mut tr = transcriber(engine, s, Take::default());
    let start = Instant::now();
    let mut reload = false;
    let mut unplugged = false;
    loop {
        // The agent hears Esc as a hotkey, but not while the keys of "hold to talk" are down.
        if shared.lock().unwrap().cancel || system::down(VK_ESCAPE) {
            let text = format!("{} {}", tr.text(), tr.preview()).trim().to_string();
            if !text.is_empty() {
                *last = text;
            }
            return Ok(t(["Cancelled", "Abgebrochen", "Отменено"]).into());
        }
        if held.is_some_and(|key| !system::down(key)) || start.elapsed().as_secs() >= LIMIT {
            break;
        }
        match rx.recv_timeout(Duration::from_millis(30)) {
            Ok(Msg::Audio(x)) => {
                tr.push(&resampler.push(&x));
                shared.lock().unwrap().level = loudness(&x);
            }
            Ok(Msg::Toggle) => break,
            Ok(Msg::Correct) => tr.next_language(),
            Ok(Msg::Reload) => reload = true,
            Ok(Msg::AudioLost) => {
                unplugged = true;
                break;
            }
            Ok(Msg::Hold(_) | Msg::CopyLast) | Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        if let Some(e) = tr.error() {
            if !tr.text().is_empty() {
                *last = tr.text().to_string();
            }
            return Err(e.to_string());
        }
        if held.is_none() {
            out.send(tr.text());
        }
        let mut st = shared.lock().unwrap();
        st.lang = tr.lang().to_string();
        st.preview = format!("{} {}", tr.text(), tr.preview()).replace('\n', " ");
        st.seconds = start.elapsed().as_secs();
    }
    drop(stream);
    shared.lock().unwrap().stage = Stage::Finishing;
    // audio captured before the stop is still in the queue
    while let Ok(msg) = rx.try_recv() {
        match msg {
            Msg::Audio(x) => tr.push(&resampler.push(&x)),
            Msg::Correct => tr.next_language(),
            Msg::Reload => reload = true,
            _ => {}
        }
    }
    let done = done.insert(Done { take: tr.finish(), out, settings: s.clone() });
    if reload {
        let _ = tx.send(Msg::Reload);
    }
    let result = done.deliver(last, false)?;
    if unplugged {
        return Err(t(["The microphone was disconnected", "Das Mikrofon wurde getrennt", "Микрофон отключился"]).into());
    }
    if done.take.text.is_empty() {
        return Err(t(["No speech recognized", "Keine Sprache erkannt", "Речь не распознана"]).into());
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn erases_only_what_changed() {
        assert_eq!(common("Да. Привет", "Да. Пока"), "Да. П".len());
        assert_eq!(common("Да", "Да. Пока"), "Да".len());
        assert_eq!(common("ä", "ö"), 0);
    }
}
