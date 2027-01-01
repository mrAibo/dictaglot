//! The user's dictionary: `wrong = right` replaces words, a line without `=` is a term that
//! recognition should favour.

#[derive(Default, Clone)]
pub struct Dictionary {
    replace: Vec<(Vec<String>, String)>,
    pub terms: Vec<String>,
}

/// A word without the punctuation around it, lower-cased.
fn key(word: &str) -> String {
    word.trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase()
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Command {
    /// New lines, or the end of a sentence in place of the one that is there.
    Type(&'static str),
    /// Takes back what was said last.
    Delete,
    /// Brings back what `Delete` took; otherwise like `Delete`.
    Undo,
}

/// What to say between two pauses. The recognizer seldom understands "rückgängig".
const COMMANDS: [(&[&str], Command); 6] = [
    (&["новая строка", "neue zeile"], Command::Type("\n")),
    (&["новый абзац", "neuer absatz"], Command::Type("\n\n")),
    (&["точка", "punkt"], Command::Type(".")),
    (&["вопросительный знак", "fragezeichen"], Command::Type("?")),
    (&["удали последнее", "удали последние", "удалить последнее", "lösche das", "lösch das"], Command::Delete),
    (&["отмени", "отменить", "widerrufen", "rückgängig"], Command::Undo),
];

/// The command these words are; `Err(true)`: not yet, but more words may make it one.
pub fn command(words: &[String]) -> Result<Command, bool> {
    let said = words.iter().map(|w| key(w)).collect::<Vec<_>>().join(" ");
    let found = COMMANDS.iter().find(|c| c.0.contains(&said.as_str())).map(|c| c.1);
    let begun = format!("{said} ");
    found.ok_or_else(|| COMMANDS.iter().any(|c| c.0.iter().any(|c| c.starts_with(&begun))))
}

/// "э-э", "äh", "ähm" and the like. `first`: the word begins a sentence.
pub fn filler(word: &str, lang: &str, first: bool) -> bool {
    // the German recognizer's "äh"; "eh egal" and "Vitamin E, …" are words
    if lang == "de" && (word.eq_ignore_ascii_case("eh,") || first && word == "E,") {
        return true;
    }
    let word = key(word);
    let mut sound: Vec<char> = word.chars().filter(|c| *c != '-').collect();
    sound.dedup();
    match sound.iter().collect::<String>().as_str() {
        "э" | "эм" | "äh" | "ähm" | "öh" | "öhm" => true,
        // one letter can be metres
        "м" => word != "м",
        // "um" is a word in German
        "uh" | "um" | "uhm" => lang == "en",
        _ => false,
    }
}

impl Dictionary {
    pub fn parse(text: &str) -> Self {
        let mut d = Self::default();
        // Notepad may put a BOM first
        for line in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            match line.split_once('=') {
                Some((from, to)) => {
                    let from: Vec<String> = from.split_whitespace().map(key).collect();
                    if !from.is_empty() {
                        d.replace.push((from, to.trim().to_string()));
                    }
                }
                None => d.terms.push(line.to_string()),
            }
        }
        // the longest match wins
        d.replace.sort_by_key(|r| std::cmp::Reverse(r.0.len()));
        d
    }

    /// Replaces in `words` from `done` on and returns the finished text and how many words it
    /// used. Unless `last`, words that may begin a longer match are left for later.
    pub fn apply(&self, words: &[String], mut done: usize, last: bool) -> (String, usize) {
        let mut out: Vec<String> = Vec::new();
        'words: while done < words.len() {
            let rest = &words[done..];
            for (from, to) in &self.replace {
                let n = from.len().min(rest.len());
                if !rest[..n].iter().map(|w| key(w)).eq(from[..n].iter().cloned()) {
                    continue;
                }
                if n < from.len() {
                    if last {
                        continue;
                    }
                    break 'words;
                }
                // keep the punctuation around the replaced words
                let lead: String = rest[0].chars().take_while(|c| !c.is_alphanumeric()).collect();
                let tail = rest[n - 1]
                    .trim_end_matches(|c: char| !c.is_alphanumeric())
                    .len();
                out.push(format!("{lead}{to}{}", &rest[n - 1][tail..]));
                done += n;
                continue 'words;
            }
            out.push(rest[0].clone());
            done += 1;
        }
        (out.join(" "), done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<String> {
        s.split(' ').map(String::from).collect()
    }

    #[test]
    fn commands() {
        assert_eq!(command(&w("Новая строка.")), Ok(Command::Type("\n")));
        assert_eq!(command(&w("Fragezeichen:")), Ok(Command::Type("?")));
        assert_eq!(command(&w("Lösche")), Err(true));
        assert_eq!(command(&w("Lösche das nicht.")), Err(false));
    }

    #[test]
    fn fillers() {
        for word in ["Э-э,", "ээ", "эм", "м-м", "Äh,", "ähhm", "Öhm"] {
            assert!(filler(word, "de", false), "{word}");
        }
        for word in ["это", "м", "um", "eh", "E,", "мама", "10"] {
            assert!(!filler(word, "de", false), "{word}");
        }
        assert!(filler("Um,", "en", true) && filler("E,", "de", true) && filler("eh,", "de", false));
    }

    #[test]
    fn replaces_and_waits_for_the_rest_of_a_phrase() {
        let d = Dictionary::parse("\u{feff}дата гард = Data Guard\nOracle\n# x = y");
        assert_eq!(d.terms, ["Oracle"]);
        assert_eq!(d.apply(&w("наш Дата"), 0, false), ("наш".into(), 1));
        assert_eq!(
            d.apply(&w("наш Дата гард, да"), 1, false),
            ("Data Guard, да".into(), 4)
        );
        assert_eq!(d.apply(&w("это дата"), 0, true), ("это дата".into(), 2));
    }
}
