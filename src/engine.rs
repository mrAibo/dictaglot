//! Audio in, text out: chooses the language of each phrase and runs the recognizer that has it.
use crate::{catalog, text::t, words::Dictionary};
use std::{
    collections::{BTreeSet, HashMap},
    io::Read,
    path::Path,
    thread,
    time::Instant,
};
use tinyasr::{Event, Files, Models, Options, Session, Word, lid};

const RATE: usize = 16000;

fn read(dir: &Path, name: &str) -> Result<Vec<u8>, String> {
    let file = std::fs::File::open(dir.join(name)).map_err(|e| format!("{name}: {e}"))?;
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(file)
        .read_to_end(&mut out)
        .map_err(|e| format!("{name}: {e}"))?;
    Ok(out)
}

fn having(lang: &str) -> Vec<usize> {
    (0..catalog::MODELS.len())
        .filter(|&i| catalog::MODELS[i].1.contains(&lang))
        .collect()
}

/// The recognizer for each chosen language: (language, index in `catalog::MODELS`). A model
/// that another choice needs anyway is preferred.
pub fn plan(langs: &[String]) -> Vec<(String, usize)> {
    let needed: Vec<usize> = langs
        .iter()
        .map(|l| having(l))
        .filter(|m| m.len() == 1)
        .map(|m| m[0])
        .collect();
    langs
        .iter()
        .filter_map(|l| {
            let m = having(l);
            let i = *m.iter().find(|&i| needed.contains(i)).or(m.first())?;
            Some((l.clone(), i))
        })
        .collect()
}

/// The files the chosen languages need.
pub fn files(langs: &[String]) -> Vec<&'static catalog::File> {
    let mut out = vec![&catalog::VAD];
    if langs.len() > 1 {
        out.push(&catalog::LID);
    }
    for (_, i) in plan(langs) {
        let file = &catalog::MODELS[i].0;
        if !out.iter().any(|f| f.name == file.name) {
            out.push(file);
        }
    }
    out
}

/// Loaded models, kept between recordings.
#[derive(Default)]
pub struct Engine {
    models: HashMap<usize, Models>,
    lid: Option<lid::Model>,
}

impl Engine {
    /// Loads what `langs` need and drops what they don't.
    pub fn load(&mut self, dir: &Path, langs: &[String]) -> Result<(), String> {
        let threads = thread::available_parallelism().map_or(1, |n| n.get().min(4));
        let needed: BTreeSet<usize> = plan(langs).into_iter().map(|(_, i)| i).collect();
        if needed.is_empty() {
            return Err(t(["No language is chosen", "Keine Sprache gewählt", "Не выбран ни один язык"]).into());
        }
        self.models.retain(|i, _| needed.contains(i));
        if langs.len() < 2 {
            self.lid = None;
        }
        let missing: Vec<usize> = needed.into_iter().filter(|i| !self.models.contains_key(i)).collect();
        let need_lid = langs.len() > 1 && self.lid.is_none();
        if missing.is_empty() && !need_lid {
            return Ok(());
        }
        let vad = &read(dir, catalog::VAD.name)?;
        // most of the time goes to unpacking, one thread per file
        thread::scope(|scope| {
            let lid = need_lid.then(|| {
                scope.spawn(move || -> Result<lid::Model, String> {
                    let mut m = lid::Model::from_bytes(&read(dir, catalog::LID.name)?)?;
                    m.set_vad(vad)?;
                    m.set_threads(threads);
                    Ok(m)
                })
            });
            let models: Vec<_> = missing
                .into_iter()
                .map(|i| {
                    let job = scope.spawn(move || -> Result<Models, String> {
                        let mut m = Models::load(Files {
                            asr: &read(dir, catalog::MODELS[i].0.name)?,
                            vad,
                        })?;
                        m.set_threads(threads);
                        Ok(m)
                    });
                    (i, job)
                })
                .collect();
            let broken = t(["A model file is damaged", "Eine Modelldatei ist beschädigt", "Файл модели повреждён"]);
            for (i, job) in models {
                self.models.insert(i, job.join().map_err(|_| broken)??);
            }
            if let Some(job) = lid {
                self.lid = Some(job.join().map_err(|_| broken)??);
            }
            Ok(())
        })
    }

    /// Starts a recording; call `load` with the same languages first.
    pub fn start(&self, langs: &[String], dictionary: Dictionary) -> Transcriber<'_> {
        Transcriber {
            engine: self,
            plan: plan(langs),
            dictionary,
            session: None,
            lang: String::new(),
            waiting: true,
            held: Vec::new(),
            checked: 0,
            tail: Vec::new(),
            pending: Vec::new(),
            words: Vec::new(),
            used: 0,
            open: String::new(),
            text: String::new(),
            error: None,
        }
    }
}

pub struct Transcriber<'e> {
    engine: &'e Engine,
    plan: Vec<(String, usize)>,
    dictionary: Dictionary,
    session: Option<Session<'e>>,
    lang: String,
    /// A phrase is starting and its language is not chosen yet: its audio waits in `held`.
    waiting: bool,
    held: Vec<f32>,
    checked: usize,
    tail: Vec<f32>,
    pending: Vec<f32>,
    /// Final words of the current recognizer, and how many of them are already in `text`.
    words: Vec<String>,
    used: usize,
    open: String,
    text: String,
    error: Option<String>,
}

fn add(dst: &mut Vec<String>, words: &[Word]) {
    for w in words {
        match dst.last_mut() {
            Some(last) if w.join => last.push_str(&w.text),
            _ => dst.push(w.text.clone()),
        }
    }
}

/// The detector underrates German: of 218 German phrases (FLEURS) it took 34 for English or Russian,
/// and hardly ever the reverse. Counted three times, and with up to 4 s to decide, it is 7.
fn unbias((code, p): (String, f32), german: f32) -> (String, f32) {
    let g = german * 3.0;
    let sum = 1.0 + g - german;
    if g > p { ("de".into(), g / sum) } else { (code, p / sum) }
}

fn append(dst: &mut String, s: &str) {
    if !s.is_empty() {
        if !dst.is_empty() {
            dst.push(' ');
        }
        dst.extend(s.chars().filter(|c| !c.is_control()));
    }
}

impl Transcriber<'_> {
    /// Text that will not change any more; it only grows.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Words still being revised.
    pub fn preview(&self) -> String {
        let mut s = self.words[self.used..].join(" ");
        append(&mut s, &self.open);
        s
    }

    /// The language of the current phrase, "" until it is known.
    pub fn lang(&self) -> &str {
        &self.lang
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Audio is handled in 0.1 s blocks, so the result does not depend on the packet size.
    pub fn push(&mut self, audio: &[f32]) {
        self.pending.extend_from_slice(audio);
        while self.pending.len() >= RATE / 10 {
            let block: Vec<f32> = self.pending.drain(..RATE / 10).collect();
            self.block(&block);
        }
    }

    fn block(&mut self, audio: &[f32]) {
        if self.waiting {
            self.held.extend_from_slice(audio);
            self.choose(false);
        } else {
            self.feed(audio);
            if self.plan.len() > 1 {
                self.watch_pause(audio);
            }
        }
    }

    pub fn finish(mut self) -> String {
        let rest = std::mem::take(&mut self.pending);
        self.block(&rest);
        if self.waiting {
            self.choose(true);
        }
        self.close();
        self.text
    }

    /// Switches the recognizer to `lang` if needed.
    fn switch(&mut self, lang: &str) {
        if lang == self.lang && self.session.is_some() {
            return;
        }
        let Some(&(_, i)) = self.plan.iter().find(|(l, _)| l == lang) else {
            return;
        };
        let Some(models) = self.engine.models.get(&i) else {
            self.error = Some(format!("{}: {lang}", t(["The model is not loaded", "Das Modell ist nicht geladen", "Модель не загружена"])));
            return;
        };
        let start = Instant::now();
        let options = Options {
            clock: Some(Box::new(move || start.elapsed().as_secs_f64())),
            // the wide search only where a sentence ends: less than half the CPU, the same final text
            low_cpu: true,
            ..Default::default()
        };
        match Session::new(models, lang, options) {
            Ok(mut session) => {
                self.close();
                let terms: Vec<&str> = self.dictionary.terms.iter().map(String::as_str).collect();
                session.set_context_phrases(&terms, 0.0);
                self.session = Some(session);
                self.lang = lang.to_string();
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// Chooses the language of the phrase in `held`: at once when the detector is sure,
    /// otherwise after 4 s of speech, at a pause or at the end (`last`).
    fn choose(&mut self, last: bool) {
        if self.plan.len() == 1 {
            let lang = self.plan[0].0.clone();
            self.switch(&lang);
            self.waiting = false;
            let audio = std::mem::take(&mut self.held);
            self.feed(&audio);
            return;
        }
        if !last && self.held.len() < self.checked + RATE / 5 {
            return;
        }
        self.checked = self.held.len();
        let Some(lid) = &self.engine.lid else { return };
        let speech = lid.speech(&self.held).map_or(0, |s| s.len());
        // A few words before a comma-like pause ("The U.N., …") tell too little about the
        // language, so a short phrase ends only after a long silence.
        let silence = if speech < RATE * 3 / 2 { RATE * 3 / 2 } else { RATE * 7 / 10 };
        let ended = speech > 0
            && self.held.len() >= silence
            && lid
                .speech(&self.held[self.held.len() - silence..])
                .is_some_and(|s| s.is_empty());
        if speech == 0 {
            // don't let a long silence pile up
            if !last && self.held.len() > RATE * 2 {
                self.held.drain(..self.held.len() - RATE);
                self.checked = self.held.len();
            }
            return;
        }
        let decide = last || ended || speech >= RATE * 4;
        // Too little to judge by: keep the language we had.
        let short = speech < RATE * 3 / 2 && self.session.is_some();
        if !decide && speech < RATE {
            return;
        }
        let code = if decide && short {
            self.lang.clone()
        } else {
            let Some((code, p)) = self.detect(lid) else { return };
            // Early answers only when the detector is sure.
            let sure = p >= if speech >= RATE * 5 / 2 { 0.5 } else if code == self.lang { 0.6 } else { 0.9 };
            if !decide && !sure {
                return;
            }
            code
        };
        self.switch(&code);
        if self.session.is_none() {
            return;
        }
        self.waiting = ended;
        self.checked = 0;
        self.tail.clear();
        let audio = std::mem::take(&mut self.held);
        self.feed(&audio);
    }

    /// The chosen language that `held` is most likely in, and how likely.
    fn detect(&self, lid: &lid::Model) -> Option<(String, f32)> {
        let candidates: Vec<&str> = self.plan.iter().map(|(l, _)| l.as_str()).collect();
        let best = lid.detect(&self.held, &candidates)?;
        // German has at most 1 - p, and three times that would not win from 0.75 on
        if best.0 == "de" || best.1 >= 0.75 || !candidates.contains(&"de") {
            return Some(best);
        }
        let all = lid.predict_parallel(&lid.speech(&self.held)?, lid::Mode::Fast);
        let german = lid.restrict(&all, &candidates)[lid.languages().iter().position(|l| l == "de")?];
        Some(unbias(best, german))
    }

    /// After 0.7 s without speech the next words may be in another language.
    fn watch_pause(&mut self, audio: &[f32]) {
        self.tail.extend_from_slice(audio);
        if self.tail.len() < RATE {
            return;
        }
        self.tail.drain(..self.tail.len() - RATE);
        let Some(lid) = &self.engine.lid else { return };
        if lid
            .speech(&self.tail[RATE * 3 / 10..])
            .is_some_and(|s| s.is_empty())
        {
            self.waiting = true;
            self.tail.clear();
        }
    }

    fn feed(&mut self, audio: &[f32]) {
        if let Some(session) = &mut self.session {
            let events = session.push(audio);
            self.events(events, false);
        }
    }

    fn close(&mut self) {
        if let Some(mut session) = self.session.take() {
            let events = session.finish();
            self.events(events, true);
        }
    }

    fn events(&mut self, events: Vec<Event>, last: bool) {
        for event in events {
            match event {
                Event::Commit(words) => {
                    add(&mut self.words, &words);
                    self.open.clear();
                }
                Event::Partial { open, tail } => {
                    let mut v = Vec::new();
                    add(&mut v, &open);
                    add(&mut v, &tail);
                    self.open = v.join(" ");
                }
                // Replace only comes with a paragraph model, which we don't load.
                Event::Replace(_) | Event::Eou { .. } => {}
            }
        }
        let (text, used) = self.dictionary.apply(&self.words, self.used, last);
        self.used = used;
        append(&mut self.text, &text);
        if last {
            self.words.clear();
            self.used = 0;
            self.open.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn german_counts_more() {
        let (code, p) = unbias(("ru".into(), 0.4), 0.2);
        assert!(code == "de" && (p - 0.6 / 1.4).abs() < 1e-6);
        assert_eq!(unbias(("ru".into(), 0.9), 0.01).0, "ru");
    }

    fn langs(l: &[&str]) -> Vec<String> {
        l.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn plan_shares_models() {
        let names = |l: &[&str]| -> Vec<&str> { files(&langs(l)).iter().map(|f| f.name).collect() };
        assert_eq!(
            names(&["ru", "en", "de"]),
            ["silero_vad.onnx.gz", "tinylid.bin.gz", "en-ru-uk.tzf.gz", "fr-de.tzf.gz"]
        );
        // English comes with whatever else is chosen
        assert_eq!(names(&["en", "es"])[2..], ["en-es-it-pt.tzf.gz"]);
        assert_eq!(names(&["de"]), ["silero_vad.onnx.gz", "fr-de.tzf.gz"]);
    }

    #[test]
    fn every_language_has_a_model() {
        for (code, ..) in catalog::LANGUAGES {
            assert_eq!(plan(&langs(&[code])).len(), 1, "{code}");
        }
    }
}
