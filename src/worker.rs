//! The recognition thread. Audio is queued without limit, so a slow moment delays the text
//! instead of breaking the recording.
use crate::win;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::{
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};
use voice_auto::{audio::Resampler, engine, engine::Engine, store, words::Dictionary};
use windows_sys::Win32::{Foundation::HWND, UI::Input::KeyboardAndMouse::VK_ESCAPE};

pub enum Msg {
    Toggle,
    /// The hotkey went down in "hold to talk" mode; the key to watch for its release.
    Hold(u16),
    Reload,
    CopyLast,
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
}

pub type Shared = Arc<Mutex<Status>>;

/// A recording ends by itself after this long, in case it was forgotten.
const LIMIT: u64 = 30 * 60;

impl Status {
    /// Shows a message for a moment; `Err` is a problem and stays longer.
    pub fn say(&mut self, text: Result<&str, &str>) {
        self.problem = text.is_err();
        self.note = text.unwrap_or_else(|e| e).into();
        self.note_until = Some(Instant::now() + Duration::from_millis(if self.problem { 6000 } else { 1500 }));
    }
}

/// Ends the recording, if any, and tells how it went.
fn note(shared: &Shared, text: Result<&str, &str>) {
    let mut s = shared.lock().unwrap();
    s.stage = Stage::Idle;
    s.say(text);
}

fn load(engine: &mut Engine, s: &store::Settings) -> Result<(), String> {
    let dir = store::dir().join("models");
    if engine::files(&s.langs)
        .iter()
        .any(|f| !store::present(&dir, f))
    {
        return Err("Модели не скачаны — откройте настройки".into());
    }
    engine.load(&dir, &s.langs)
}

pub fn run(rx: mpsc::Receiver<Msg>, tx: mpsc::Sender<Msg>, shared: Shared) {
    let mut engine = Engine::default();
    let mut last = String::new();
    let _ = load(&mut engine, &store::Settings::load());
    while let Ok(msg) = rx.recv() {
        let held = match msg {
            Msg::Toggle => None,
            Msg::Hold(key) => Some(key),
            Msg::Reload => {
                let _ = load(&mut engine, &store::Settings::load());
                continue;
            }
            Msg::CopyLast => {
                if !last.is_empty() && win::copy(&last) {
                    note(&shared, Ok("Скопировано"));
                }
                continue;
            }
            Msg::Audio(_) | Msg::AudioLost => continue,
        };
        // taken now: the user may switch windows while the models load
        let target = win::foreground();
        // answer the key at once; the models and the microphone take a moment
        *shared.lock().unwrap() = Status { stage: Stage::Starting, ..Default::default() };
        let s = store::Settings::load();
        let result = load(&mut engine, &s)
            .and_then(|_| record(&engine, &s, target, held, &rx, &tx, &shared, &mut last));
        note(&shared, result.as_deref().map_err(String::as_str));
    }
}

fn microphone(name: &str, tx: mpsc::Sender<Msg>) -> Result<(cpal::Stream, u32), String> {
    let host = cpal::default_host();
    let device = host
        .input_devices()
        .ok()
        .and_then(|mut d| d.find(|d| d.name().is_ok_and(|n| n == name)))
        .or_else(|| host.default_input_device())
        .ok_or("Микрофон не найден")?;
    let config = device
        .default_input_config()
        .map_err(|e| format!("Микрофон: {e}"))?;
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
        f => return Err(format!("Формат микрофона не поддерживается: {f}")),
    }
    .map_err(|e| format!("Микрофон: {e}"))?;
    stream.play().map_err(|e| format!("Микрофон: {e}"))?;
    Ok((stream, rate))
}

/// Where the words go. Typing stops for good once it is impossible: `lost` says why.
struct Output {
    target: HWND,
    typed: usize,
    lost: Option<&'static str>,
}

impl Output {
    fn send(&mut self, text: &str) {
        // Held Ctrl/Alt would turn typed letters into shortcuts.
        if self.lost.is_some() || text.len() == self.typed || win::modifiers_down() {
            return;
        }
        if win::foreground() != self.target {
            self.lost = Some("Окно сменилось");
        } else if win::refuses_input(self.target) || !win::type_text(&text[self.typed..]) {
            self.lost = Some("Окно не принимает ввод");
        } else {
            self.typed = text.len();
        }
    }
}

/// `last` gets everything recognized, also when the recording is cancelled or fails.
#[allow(clippy::too_many_arguments)]
fn record(
    engine: &Engine,
    s: &store::Settings,
    target: HWND,
    held: Option<u16>,
    rx: &mpsc::Receiver<Msg>,
    tx: &mpsc::Sender<Msg>,
    shared: &Shared,
    last: &mut String,
) -> Result<&'static str, String> {
    let mut out = Output { target, typed: 0, lost: None };
    let dictionary = Dictionary::parse(
        &std::fs::read_to_string(store::dir().join(store::DICTIONARY)).unwrap_or_default(),
    );
    let (stream, rate) = microphone(&s.microphone, tx.clone())?;
    let mut resampler = Resampler::new(rate);
    let mut tr = engine.start(&s.langs, dictionary);
    let start = Instant::now();
    let mut reload = false;
    let mut unplugged = false;
    shared.lock().unwrap().stage = Stage::Recording;
    loop {
        // The agent hears Esc as a hotkey, but not while the keys of "hold to talk" are down.
        if shared.lock().unwrap().cancel || win::down(VK_ESCAPE) {
            let text = format!("{} {}", tr.text(), tr.preview()).trim().to_string();
            if !text.is_empty() {
                *last = text;
            }
            return Ok("Отменено");
        }
        if held.is_some_and(|key| !win::down(key)) || start.elapsed().as_secs() >= LIMIT {
            break;
        }
        match rx.recv_timeout(Duration::from_millis(30)) {
            Ok(Msg::Audio(x)) => {
                let level = (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt();
                tr.push(&resampler.push(&x));
                shared.lock().unwrap().level = level;
            }
            Ok(Msg::Toggle) => break,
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
        st.preview = format!("{} {}", tr.text(), tr.preview());
        st.seconds = start.elapsed().as_secs();
    }
    drop(stream);
    shared.lock().unwrap().stage = Stage::Finishing;
    // audio captured before the stop is still in the queue
    while let Ok(msg) = rx.try_recv() {
        match msg {
            Msg::Audio(x) => tr.push(&resampler.push(&x)),
            Msg::Reload => reload = true,
            _ => {}
        }
    }
    let text = tr.finish();
    let wait = Instant::now();
    while win::modifiers_down() && wait.elapsed() < Duration::from_secs(2) {
        std::thread::sleep(Duration::from_millis(20));
    }
    out.send(&text);
    if reload {
        let _ = tx.send(Msg::Reload);
    }
    let rest = text[out.typed..].to_string();
    let silent = text.is_empty();
    if !silent {
        *last = text;
    }
    if !rest.is_empty() {
        let why = out.lost.unwrap_or("Клавиши Ctrl, Alt или Shift были зажаты");
        return Err(if win::copy(&rest) {
            format!("{why}. Текст в буфере обмена: Ctrl+V")
        } else {
            format!("{why}. Текст можно скопировать из меню в трее")
        });
    }
    if unplugged {
        return Err("Микрофон отключился, запись остановлена".into());
    }
    if silent {
        return Err("Речь не распознана".into());
    }
    Ok("Готово")
}
