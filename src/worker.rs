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

#[derive(Default, Clone, PartialEq)]
pub struct Status {
    pub recording: bool,
    pub lang: String,
    pub preview: String,
    pub seconds: u64,
    pub level: f32,
    /// A note shown after or instead of a recording.
    pub note: String,
    pub note_until: Option<Instant>,
}

pub type Shared = Arc<Mutex<Status>>;

/// A recording ends by itself after this long, in case it was forgotten.
const LIMIT: u64 = 30 * 60;

fn note(shared: &Shared, text: impl Into<String>) {
    let mut s = shared.lock().unwrap();
    s.recording = false;
    s.note = text.into();
    s.note_until = Some(Instant::now() + Duration::from_secs(5));
}

fn settings() -> store::Settings {
    store::Settings::parse(
        &std::fs::read_to_string(store::dir().join("settings.txt")).unwrap_or_default(),
    )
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
    let _ = load(&mut engine, &settings());
    while let Ok(msg) = rx.recv() {
        let held = match msg {
            Msg::Toggle => None,
            Msg::Hold(key) => Some(key),
            Msg::Reload => {
                let _ = load(&mut engine, &settings());
                continue;
            }
            Msg::CopyLast => {
                if !last.is_empty() && win::copy(&last) {
                    note(&shared, "Скопировано");
                }
                continue;
            }
            Msg::Audio(_) | Msg::AudioLost => continue,
        };
        let s = settings();
        if let Err(e) = load(&mut engine, &s) {
            note(&shared, e);
            continue;
        }
        match record(&engine, &s, held, &rx, &tx, &shared) {
            Ok((text, message)) => {
                if !text.is_empty() {
                    last = text;
                }
                note(&shared, message);
            }
            Err(e) => note(&shared, e),
        }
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

/// Where the words go. Typing stops for good once the user moves to another window.
struct Output {
    target: HWND,
    typed: usize,
    lost: bool,
}

impl Output {
    fn send(&mut self, text: &str) {
        // Held Ctrl/Alt would turn typed letters into shortcuts.
        if self.lost || text.len() == self.typed || win::modifiers_down() {
            return;
        }
        if win::foreground() != self.target || !win::type_text(&text[self.typed..]) {
            self.lost = true;
            return;
        }
        self.typed = text.len();
    }
}

fn record(
    engine: &Engine,
    s: &store::Settings,
    held: Option<u16>,
    rx: &mpsc::Receiver<Msg>,
    tx: &mpsc::Sender<Msg>,
    shared: &Shared,
) -> Result<(String, String), String> {
    let mut out = Output {
        target: win::foreground(),
        typed: 0,
        lost: false,
    };
    let dictionary = Dictionary::parse(
        &std::fs::read_to_string(store::dir().join("dictionary.txt")).unwrap_or_default(),
    );
    let (stream, rate) = microphone(&s.microphone, tx.clone())?;
    let mut resampler = Resampler::new(rate);
    let mut tr = engine.start(&s.langs, s.fast, dictionary);
    let start = Instant::now();
    let mut reload = false;
    *shared.lock().unwrap() = Status {
        recording: true,
        ..Default::default()
    };
    loop {
        if win::down(VK_ESCAPE) {
            return Ok((String::new(), "Отменено".into()));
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
            Ok(Msg::AudioLost) => break,
            Ok(Msg::Hold(_) | Msg::CopyLast) | Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        if let Some(e) = tr.error() {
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
    let message = if text.len() > out.typed {
        if win::copy(&text[out.typed..]) {
            "Окно сменилось — остаток в буфере обмена (Ctrl+V)"
        } else {
            "Не удалось вставить текст — возьмите его из меню в трее"
        }
    } else if text.is_empty() {
        "Речь не распознана"
    } else {
        "Готово"
    };
    Ok((text, message.into()))
}
