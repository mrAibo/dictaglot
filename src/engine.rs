//! Audio in, text out: chooses the language of each phrase and runs the recognizer that has it.
use crate::{
    catalog,
    text::t,
    words::{self, Command, Dictionary},
};
use std::{
    collections::{BTreeSet, HashMap},
    io::Read,
    path::Path,
    thread,
    time::Instant,
};
use tinyasr::{Event, Files, Models, Options, Session, Word, lid};

const RATE: usize = 16000;
/// Seconds without words that separate a spoken command from the text around it.
const PAUSE: f32 = 0.5;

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

    /// Starts a recording; call `load` with the same languages first. `language` is the one spoken,
    /// "" to detect it phrase by phrase.
    pub fn start(&self, langs: &[String], language: &str, dictionary: Dictionary) -> Transcriber<'_> {
        self.resume(langs, language, dictionary, Take::default())
    }

    /// Goes on after `finish`.
    pub fn resume(&self, langs: &[String], language: &str, dictionary: Dictionary, take: Take) -> Transcriber<'_> {
        Transcriber {
            commands: true,
            fillers: false,
            engine: self,
            plan: plan(langs),
            language: language.into(),
            dictionary,
            session: None,
            fed: 0,
            hears_ends: false,
            take,
            waiting: true,
            held: Vec::new(),
            checked: 0,
            tail: Vec::new(),
            pending: Vec::new(),
            words: Vec::new(),
            used: 0,
            capital: false,
            mark: None,
            open: String::new(),
            error: None,
        }
    }
}

/// What a recording has given: enough to recognize its last phrase again.
#[derive(Default)]
pub struct Take {
    pub text: String,
    /// What was said after each pause: where in `text` it begins, and the punctuation it replaced there.
    parts: Vec<(usize, String)>,
    /// The part that a command has just deleted, and its words.
    deleted: Option<(usize, String, String)>,
    /// The last phrase: its language, its place in `text` and, if there are several languages, its audio.
    lang: String,
    from: usize,
    audio: Vec<f32>,
}

pub struct Transcriber<'e> {
    /// Obey spoken commands.
    pub commands: bool,
    /// Keep "äh" and the like.
    pub fillers: bool,
    engine: &'e Engine,
    plan: Vec<(String, usize)>,
    language: String,
    dictionary: Dictionary,
    session: Option<Session<'e>>,
    /// Samples the session has got.
    fed: usize,
    /// The recognizer can tell whether a sentence is over; otherwise it waits for 1.6 s of silence.
    hears_ends: bool,
    take: Take,
    /// A phrase is starting and its language is not chosen yet: its audio waits in `held`.
    waiting: bool,
    held: Vec<f32>,
    checked: usize,
    tail: Vec<f32>,
    pending: Vec<f32>,
    /// Final words of the current recognizer, and how many of them are already in `text`.
    words: Vec<Word>,
    used: usize,
    /// A filler stood at the beginning of the sentence; the next word takes its capital letter.
    capital: bool,
    /// The time in the session at which the last phrase begins, until words before it are in `text`.
    mark: Option<f32>,
    open: String,
    error: Option<String>,
}

fn add(dst: &mut Vec<Word>, words: &[Word]) {
    for w in words {
        match dst.last_mut() {
            Some(last) if w.join => {
                last.text.push_str(&w.text);
                last.end = w.end;
            }
            _ => dst.push(w.clone()),
        }
    }
}

fn texts(words: &[Word]) -> Vec<String> {
    words.iter().map(|w| w.text.clone()).collect()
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
        if !dst.is_empty() && !dst.ends_with('\n') {
            dst.push(' ');
        }
        dst.extend(s.chars().filter(|c| !c.is_control()));
    }
}

impl Transcriber<'_> {
    /// Finished text; only a command or `next_language` takes back a part of it.
    pub fn text(&self) -> &str {
        &self.take.text
    }

    /// Words still being revised.
    pub fn preview(&self) -> String {
        let mut s = texts(&self.words[self.used..]).join(" ");
        append(&mut s, &self.open);
        s
    }

    /// The language of the current phrase, "" until it is known.
    pub fn lang(&self) -> &str {
        if self.take.lang.is_empty() { &self.language } else { &self.take.lang }
    }

    /// Takes back the last phrase and recognizes it in the next of the chosen languages.
    pub fn next_language(&mut self) {
        let Some(i) = self.plan.iter().position(|(l, _)| *l == self.take.lang).filter(|_| self.plan.len() > 1) else {
            return;
        };
        let lang = self.plan[(i + 1) % self.plan.len()].0.clone();
        // also finishes the old session, so all of the phrase is in the text now
        self.switch(&lang);
        if self.error.is_some() {
            return;
        }
        let from = self.take.from;
        let old = self.take.text.split_off(from);
        self.take.parts.retain(|p| p.0 < from);
        self.take.deleted = None;
        let audio = std::mem::take(&mut self.take.audio);
        // the new session hears the first sound badly if nothing comes before it
        self.feed(&[0.0; RATE / 2]);
        // in small blocks, as when it was spoken: from one big one the recognizer may make nothing
        audio.chunks(RATE / 10).for_each(|block| self.feed(block));
        self.take.audio = audio;
        // the phrase is over: no need to wait for more of it
        if self.waiting {
            self.close();
            // nothing in this language: rather the old words than none
            if self.take.text.len() == from {
                self.take.text.push_str(&old);
            }
        }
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
                self.take.audio.extend_from_slice(audio);
                self.watch_pause(audio);
            }
        }
    }

    pub fn finish(mut self) -> Take {
        let rest = std::mem::take(&mut self.pending);
        self.block(&rest);
        if self.waiting {
            self.choose(true);
        }
        self.close();
        self.take
    }

    /// Switches the recognizer to `lang` if needed.
    fn switch(&mut self, lang: &str) {
        if lang == self.take.lang && self.session.is_some() {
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
                self.fed = 0;
                self.hears_ends = false;
                self.take.lang = lang.to_string();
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
        let checked = std::mem::replace(&mut self.checked, self.held.len());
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
            // 1.2 s of silence with the 0.7 s before `held`. Sooner it would cut sentences at a breath.
            if checked < RATE / 2 && self.held.len() >= RATE / 2 && !self.hears_ends {
                self.feed(&[0.0; RATE]);
            }
            // silence doesn't pile up, and it tells the recognizer that the sentence is over
            if !last && self.held.len() > RATE {
                let silence: Vec<f32> = self.held.drain(..self.held.len() - RATE).collect();
                self.checked = self.held.len();
                self.feed(&silence);
            }
            return;
        }
        let decide = last || ended || speech >= RATE * 4 || !self.language.is_empty();
        // Too little to judge by: keep the language we had.
        let short = speech < RATE * 3 / 2 && !self.take.lang.is_empty();
        if !decide && speech < RATE {
            return;
        }
        let code = if !self.language.is_empty() {
            // `next_language` may have chosen another one
            self.lang().to_string()
        } else if decide && short {
            self.take.lang.clone()
        } else {
            let Some((code, p)) = self.detect(lid) else { return };
            // Early answers only when the detector is sure.
            let sure = p >= if speech >= RATE * 5 / 2 { 0.5 } else if code == self.take.lang { 0.6 } else { 0.9 };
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
        self.mark = Some(self.fed as f32 / RATE as f32);
        self.take.audio = std::mem::take(&mut self.held);
        let audio = self.take.audio.clone();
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
            self.fed += audio.len();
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
                    // a filler may come in pieces ("Э", "-э")
                    let mut whole = Vec::new();
                    add(&mut whole, &words);
                    for mut word in whole {
                        let first = self.words.last().is_none_or(|w| w.text.ends_with(['.', '?', '!']));
                        if !self.fillers && words::filler(&word.text, &self.take.lang, first) {
                            self.capital |= first;
                            self.skip(&word.text);
                            continue;
                        }
                        if std::mem::take(&mut self.capital) {
                            let mut rest = word.text.chars();
                            word.text = rest.next().into_iter().flat_map(char::to_uppercase).chain(rest).collect();
                        }
                        add(&mut self.words, &[word]);
                    }
                    self.open.clear();
                }
                Event::Partial { open, tail } => {
                    let mut v = Vec::new();
                    add(&mut v, &open);
                    add(&mut v, &tail);
                    self.open = texts(&v).join(" ");
                }
                // Replace only comes with a paragraph model, which we don't load.
                Event::Replace(_) => {}
                Event::Eou { .. } => self.hears_ends = true,
            }
        }
        let all = self.words.len();
        if let Some(mark) = self.mark {
            let phrase = self.words.iter().position(|w| w.start >= mark);
            self.write(phrase.unwrap_or(all), last || phrase.is_some());
            if last || phrase.is_some() {
                self.take.from = self.take.text.len();
                self.mark = None;
            }
        }
        self.write(all, last);
        if last {
            self.words.clear();
            self.used = 0;
            self.open.clear();
        }
    }

    /// Leaves out a filler, but not the end of the sentence that it carried.
    fn skip(&mut self, filler: &str) {
        let end = filler.trim_start_matches(|c| !matches!(c, '.' | '?' | '!'));
        if let Some(word) = self.words[self.used..].last_mut().filter(|_| !end.is_empty()) {
            word.text = word.text.trim_end_matches([',', ':', '.', '?', '!']).to_string() + end;
        }
    }

    /// Moves the words before `to` into the text and obeys the commands among them. Unless `last`,
    /// what may become a command or a replacement is left for later.
    fn write(&mut self, to: usize, last: bool) {
        let now = self.fed as f32 / RATE as f32;
        while self.used < to {
            let from = self.used;
            let paused = |i: usize| i == 0 || self.words[i].start - self.words[i - 1].end >= PAUSE;
            let end = (from + 1..to).find(|&i| paused(i)).unwrap_or(to);
            let over = last || end < to || now - self.words[end - 1].end >= PAUSE;
            let part = texts(&self.words[from..end]);
            let Take { text, parts, deleted, from: phrase, .. } = &mut self.take;
            if paused(from) {
                let command = if self.commands { words::command(&part) } else { Err(false) };
                match command {
                    Ok(_) | Err(true) if !over => return,
                    Ok(command) => {
                        match (command, deleted.take()) {
                            (Command::Type(mark), _) => {
                                let at = if mark.starts_with('\n') { text.len() } else { text.trim_end_matches(['.', ',', ':', ';', '?', '!', '…']).len() };
                                parts.push((at, text.split_off(at)));
                                text.push_str(mark);
                                *phrase = at.min(*phrase);
                            }
                            (Command::Undo, Some((at, old, words))) => {
                                text.truncate(at);
                                text.push_str(&words);
                                parts.push((at, old));
                            }
                            (Command::Delete | Command::Undo, _) => {
                                if let Some((at, old)) = parts.pop() {
                                    let words = text.split_off(at);
                                    text.push_str(&old);
                                    *deleted = (command == Command::Delete).then_some((at, old, words));
                                }
                            }
                        }
                        *phrase = text.len().min(*phrase);
                        self.used = end;
                        continue;
                    }
                    Err(_) if parts.last().is_none_or(|p| p.0 != text.len()) => parts.push((text.len(), String::new())),
                    Err(_) => {}
                }
            }
            *deleted = None;
            let (done, n) = self.dictionary.apply(&part, 0, over);
            append(text, &done);
            self.used += n;
            if self.used < end {
                return;
            }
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

    #[test]
    fn obeys_commands_between_pauses() {
        let engine = Engine::default();
        let mut tr = engine.start(&langs(&["ru", "de"]), "", Dictionary::default());
        let mut say = |last: bool, words: &[(&str, f32)]| {
            let word = |&(text, start): &(&str, f32)| Word { text: text.into(), start, end: start + 0.3, join: false };
            tr.events(vec![Event::Commit(words.iter().map(word).collect())], last);
            tr.text().to_string()
        };
        assert_eq!(say(false, &[("Эта", 0.0), ("новая", 0.4), ("строка.", 0.8)]), "Эта новая строка.");
        // not before the pause after it, or the end
        assert_eq!(say(false, &[("Новая", 2.0), ("строка.", 2.4)]), "Эта новая строка.");
        assert_eq!(say(false, &[("Zwei", 4.0)]), "Эта новая строка.\nZwei");
        assert_eq!(say(false, &[("drei.", 4.4), ("Удали", 6.0), ("последнее.", 6.4), ("Vier.", 8.0)]), "Эта новая строка.\nVier.");
        assert_eq!(say(false, &[("Lösche", 10.0), ("das.", 10.4), ("Отмени.", 12.0), ("Э-э,", 14.0), ("пять.", 14.4)]), "Эта новая строка.\nVier. Пять.");
        assert_eq!(say(false, &[("Вопросительный", 16.0), ("знак.", 16.4), ("Шесть,", 18.0), ("эм.", 18.4)]), "Эта новая строка.\nVier. Пять? Шесть.");
        assert_eq!(say(true, &[("Отмени", 20.0), ("Отмени", 22.0)]), "Эта новая строка.\nVier. Пять.");
    }

    #[test]
    fn knows_where_the_last_phrase_begins() {
        let engine = Engine::default();
        let mut tr = engine.start(&langs(&["ru", "de"]), "", Dictionary::default());
        let word = |text: &str, start| Word { text: text.into(), start, end: start + 0.3, join: false };
        tr.mark = Some(1.0);
        tr.events(vec![Event::Commit(vec![word("Eins.", 0.0)])], false);
        assert!(tr.mark.is_some());
        tr.events(vec![Event::Commit(vec![word("zwei.", 0.4), word("Три.", 2.0)])], true);
        assert_eq!(tr.take.text.split_at(tr.take.from), ("Eins. zwei.", " Три."));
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
