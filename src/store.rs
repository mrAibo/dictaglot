//! Settings file and model downloads.
use crate::{
    catalog,
    text::{INTERFACE, t},
};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::OnceLock,
    time::{Duration, SystemTime},
};

/// A key with the modifiers of RegisterHotKey: 1 Alt, 2 Ctrl, 4 Shift, 8 Win.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Hotkey {
    pub mods: u32,
    /// Virtual key code.
    pub key: u16,
}

impl Hotkey {
    const DEFAULT: Self = Self { mods: 3, key: 0x20 };
    const F8: Self = Self { mods: 0, key: 0x77 };
    const F9: Self = Self { mods: 0, key: 0x78 };

    /// "modifiers:key", or the number that version 0.1 stored.
    fn parse(text: &str) -> Option<Self> {
        let (mods, key) = match text {
            "0" => (3, 0x20),
            "1" => (6, 0x20),
            "2" => (0, 0x77),
            "3" => (0, 0x78),
            _ => {
                let (mods, key) = text.split_once(':')?;
                (mods.parse().ok()?, key.parse().ok()?)
            }
        };
        Some(Self { mods, key }).filter(|h| h.usable())
    }

    /// Keys that type or move something need Ctrl, Alt or Win; taking them alone would disable them everywhere.
    pub fn usable(self) -> bool {
        let modifier = matches!(self.key, 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5);
        // mouse buttons, Caps Lock, input method keys, Esc (cancels), Num Lock, what is not a key
        let never = modifier || matches!(self.key, 0..=7 | 0x14..=0x1B | 0x90 | 0xE5 | 0xE7 | 0xFF..);
        // F1-F24, Pause, Scroll Lock, browser and media keys
        let alone = matches!(self.key, 0x70..=0x87 | 0x13 | 0x91 | 0xA6..=0xB7);
        !never && self.mods < 16 && (alone || self.mods & 0b1011 != 0)
    }

}

#[derive(Clone, PartialEq, Debug)]
pub struct Settings {
    /// The place in `INTERFACE`.
    pub interface: usize,
    pub langs: Vec<String>,
    /// The one of `langs` that is spoken; "": detect it.
    pub language: String,
    pub hotkey: Hotkey,
    /// Recognizes the last phrase in another language.
    pub correction: Hotkey,
    pub hold: bool,
    /// Empty: the system default.
    pub microphone: String,
    /// Keep the last dictations.
    pub history: bool,
    /// Keep "äh" and the like.
    pub fillers: bool,
}

pub const SETTINGS: &str = "settings.txt";
pub const DICTIONARY: &str = "dictionary.txt";
/// The last dictations, one per line, the newest last.
pub const HISTORY: &str = "history.txt";
pub const KEPT: usize = 50;
/// Stands for the end of a line inside a dictation.
const LINE: &str = "\u{2028}";

impl Default for Settings {
    fn default() -> Self {
        Self {
            interface: 0,
            langs: vec!["en".into()],
            language: "en".into(),
            hotkey: Hotkey::DEFAULT,
            correction: Hotkey::F8,
            hold: false,
            microphone: String::new(),
            history: true,
            fillers: false,
        }
    }
}

impl Settings {
    pub fn parse(text: &str) -> Self {
        let mut s = Self::default();
        if !text.is_empty() {
            s.language.clear(); // versions up to 0.4 always detected it
        }
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            match k {
                "interface" => s.interface = INTERFACE.iter().position(|l| l.0 == v).unwrap_or(0),
                "langs" => {
                    s.langs = v
                        .split(',')
                        .filter(|c| catalog::LANGUAGES.iter().any(|l| l.0 == *c))
                        .map(String::from)
                        .collect()
                }
                "language" => s.language = v.to_string(),
                "correction" => s.correction = Hotkey::parse(v).unwrap_or(Hotkey::F8),
                "fillers" => s.fillers = v == "1",
                "hotkey" => s.hotkey = Hotkey::parse(v).unwrap_or(Hotkey::DEFAULT),
                "hold" => s.hold = v == "1",
                "microphone" => s.microphone = v.to_string(),
                "history" => s.history = v == "1",
                _ => {}
            }
        }
        if !s.langs.contains(&s.language) {
            s.language.clear();
        }
        if s.correction == s.hotkey {
            s.correction = if s.hotkey == Hotkey::F8 { Hotkey::F9 } else { Hotkey::F8 };
        }
        s
    }

    pub fn load() -> Self {
        Self::parse(&fs::read_to_string(dir().join(SETTINGS)).unwrap_or_default())
    }

    pub fn format(&self) -> String {
        format!(
            "interface={}\nlangs={}\nlanguage={}\nhotkey={}:{}\ncorrection={}:{}\nhold={}\nmicrophone={}\nhistory={}\nfillers={}\n",
            INTERFACE[self.interface].0,
            self.langs.join(","),
            self.language,
            self.hotkey.mods,
            self.hotkey.key,
            self.correction.mods,
            self.correction.key,
            self.hold as u8,
            self.microphone.replace(['\r', '\n'], ""),
            self.history as u8,
            self.fillers as u8
        )
    }
}

/// Settings, dictionary and models: beside the program, so that deleting its folder deletes them too.
pub fn dir() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| beside_program().unwrap_or_else(user_dir)).clone()
}

fn beside_program() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    // a change inside a Mac app breaks its signature; /usr/bin and the like belong to all programs
    if cfg!(target_os = "macos") || dir.ends_with("bin") {
        return None;
    }
    let probe = dir.join(format!("dictaglot-{}.tmp", std::process::id()));
    fs::write(&probe, "").ok()?;
    let _ = fs::remove_file(probe);
    Some(dir.into())
}

/// %APPDATA%\Dictaglot; ~/Library/Application Support/Dictaglot; ~/.local/share/Dictaglot
fn user_dir() -> PathBuf {
    let home = |path: &str| std::env::home_dir().map(|h| h.join(path));
    if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        home("Library/Application Support")
    } else {
        std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or(home(".local/share"))
    }
    .unwrap_or_else(std::env::temp_dir)
    .join("Dictaglot")
}

/// Takes over what versions up to 0.2 kept in the user's folder, before that under the name Voice Auto.
pub fn adopt_old_folders() {
    let (new, old) = (dir(), user_dir());
    for old in [old.with_file_name("VoiceAuto"), old] {
        if old == new || !old.exists() {
            continue;
        }
        let _ = fs::create_dir_all(&new);
        for name in [SETTINGS, DICTIONARY, "models"] {
            let _ = take(&old.join(name), &new.join(name));
        }
        for name in ["agent", "Dictaglot", "Dictaglot settings"] {
            let _ = fs::remove_file(old.join(format!("{name}.sock")));
        }
        let _ = fs::remove_dir(old); // only if nothing is left in it
    }
}

/// Moves a file or a folder, also to another drive; what is already there stays.
fn take(from: &Path, to: &Path) -> std::io::Result<()> {
    if to.exists() || fs::rename(from, to).is_ok() {
        return Ok(());
    }
    if from.is_dir() {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            take(&entry.path(), &to.join(entry.file_name()))?;
        }
        return fs::remove_dir(from);
    }
    let part = to.with_extension("moving");
    fs::copy(from, &part)?;
    fs::rename(part, to)?;
    fs::remove_file(from)
}

/// Changes when the settings, the dictionary or the models do.
pub fn stamp() -> Option<SystemTime> {
    let dir = dir();
    [SETTINGS, DICTIONARY, "models"]
        .iter()
        .filter_map(|n| fs::metadata(dir.join(n)).and_then(|m| m.modified()).ok())
        .max()
}

pub fn history() -> Vec<String> {
    let text = fs::read_to_string(dir().join(HISTORY)).unwrap_or_default();
    text.lines().map(|l| l.replace(LINE, "\n")).collect()
}

/// Adds a dictation to the history, in place of the newest one if it `corrects` that.
pub fn remember(text: &str, corrects: bool) {
    // asked now: it may have been switched off during the dictation
    if Settings::load().history {
        let _ = write(HISTORY, &with(history(), text, corrects));
    }
}

/// Replaces a dictation of the history.
pub fn amend(old: &str, new: &str) -> std::io::Result<()> {
    let all = history().into_iter().map(|t| if t == old { new.into() } else { t }).collect();
    write(HISTORY, &lines(all))
}

fn with(mut all: Vec<String>, text: &str, corrects: bool) -> String {
    if corrects {
        all.pop();
    }
    all.push(text.into());
    lines(all)
}

fn lines(all: Vec<String>) -> String {
    let old = all.len().saturating_sub(KEPT);
    all[old..].iter().map(|t| t.replace('\n', LINE) + "\n").collect()
}

/// Writes `wrong` in the dictionary as a mishearing of `right`, and `right` as a term to listen for.
pub fn teach(wrong: &str, right: &str) -> std::io::Result<()> {
    let file = dir().join(DICTIONARY);
    let old = match fs::read_to_string(file) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        text => text.unwrap_or_default(),
    };
    write(DICTIONARY, &taught(&old, wrong, right))
}

fn taught(old: &str, wrong: &str, right: &str) -> String {
    let clean = |s: &str| s.replace('=', " ").split_whitespace().collect::<Vec<_>>().join(" ");
    let (wrong, right) = (clean(wrong), clean(right));
    let mut text = old.trim_end().to_string();
    for line in [format!("{wrong} = {right}"), right] {
        if !old.lines().any(|l| l.trim() == line) {
            text += if text.is_empty() { "" } else { "\n" };
            text += &line;
        }
    }
    text + "\n"
}

/// Replaces a file of `dir()` in one step: the other process never reads half of it.
pub fn write(name: &str, text: &str) -> std::io::Result<()> {
    let dir = dir();
    fs::create_dir_all(&dir)?;
    let part = dir.join(format!("{name}.part"));
    fs::write(&part, text)?;
    #[cfg(unix)] // what somebody dictated is nobody else's business
    fs::set_permissions(&part, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
    fs::rename(&part, dir.join(name))
}

pub fn present(dir: &Path, f: &catalog::File) -> bool {
    fs::metadata(dir.join(f.name)).is_ok_and(|m| m.len() == f.size)
}

/// Downloads one model and keeps it only if it is exactly the file we expect. `progress` gets
/// the bytes of this file that are on disk.
pub fn download(dir: &Path, f: &catalog::File, progress: impl FnMut(u64)) -> Result<(), String> {
    fetch(&format!("{}{}", catalog::BASE, f.name), dir, f, progress)
}

fn fetch(url: &str, dir: &Path, f: &catalog::File, mut progress: impl FnMut(u64)) -> Result<(), String> {
    let fail = |e: &dyn std::fmt::Display| format!("{}: {e}", f.name);
    fs::create_dir_all(dir).map_err(|e| fail(&e))?;
    let part = dir.join(format!("{}.part", f.name));
    for wait in [1, 3, 0] {
        match resume(url, &part, f, &mut progress) {
            Ok(()) => break,
            Err(e) if wait == 0 => return Err(fail(&e)),
            Err(_) => std::thread::sleep(Duration::from_secs(wait)),
        }
    }
    let data = fs::read(&part).map_err(|e| fail(&e))?;
    let got: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
    if got != f.sha256 {
        let _ = fs::remove_file(&part);
        return Err(fail(&t(["the checksum is wrong", "die Prüfsumme stimmt nicht", "контрольная сумма не совпала"])));
    }
    fs::rename(&part, dir.join(f.name)).map_err(|e| fail(&e))
}

/// Downloads what `part` still lacks.
fn resume(url: &str, part: &Path, f: &catalog::File, progress: &mut impl FnMut(u64)) -> Result<(), String> {
    let mut have = fs::metadata(part).map_or(0, |m| m.len());
    if have == f.size {
        return Ok(());
    }
    // a dead connection must end in an error, not in an endless progress bar
    let agent = ureq::AgentBuilder::new().timeout_read(Duration::from_secs(30)).build();
    let mut request = agent.get(url);
    if (1..f.size).contains(&have) {
        request = request.set("Range", &format!("bytes={have}-"));
    }
    let lost = t(["no connection to the server", "keine Verbindung zum Server", "нет связи с сервером"]);
    let response = request.call().map_err(|e| match e {
        ureq::Error::Status(code, _) => {
            format!("{} {code}", t(["the server answered", "der Server antwortete", "сервер ответил"]))
        }
        ureq::Error::Transport(e) => format!("{lost} ({})", e.kind()),
    })?;
    let mut options = fs::OpenOptions::new();
    let mut file = if response.status() == 206 {
        options.append(true)
    } else {
        have = 0;
        options.write(true).truncate(true)
    }
    .create(true)
    .open(part)
    .map_err(|e| e.to_string())?;
    let mut body = response.into_reader().take(f.size - have + 1);
    let mut buf = [0; 65536];
    loop {
        progress(have);
        let n = body.read(&mut buf).map_err(|e| format!("{lost} ({e})"))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        have += n as u64;
    }
    if have < f.size { Err(lost.into()) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip_and_bad_input() {
        let mut s = Settings::default();
        assert_eq!((s.interface, s.langs.as_slice()), (0, &["en".to_string()][..]));
        s.hold = true;
        s.interface = 2;
        s.langs = vec!["ru".into(), "de".into()];
        s.language = "de".into();
        s.correction = Hotkey { mods: 2, key: 75 };
        assert_eq!(Settings::parse(&s.format()), s);
        let old = Settings::parse("langs=ru,de\nhotkey=0:119\n");
        assert_eq!((old.language.as_str(), old.correction), ("", Hotkey::F9));
        let bad = Settings::parse("langs=xx,ru\nhotkey=99\ninterface=xx\n???");
        assert_eq!((bad.langs.as_slice(), bad.hotkey, bad.interface), (&["ru".to_string()][..], Hotkey::DEFAULT, 0));
    }

    #[test]
    fn teaches_the_dictionary() {
        let once = taught("Oracle\n", "Herr  Paschin", "Herpaschin");
        assert_eq!(once, "Oracle\nHerr Paschin = Herpaschin\nHerpaschin\n");
        assert_eq!(taught(&once, "Herr Paschin", "Herpaschin"), once);
    }

    #[test]
    fn history_keeps_the_newest() {
        let full: Vec<String> = (0..KEPT).map(|i| i.to_string()).collect();
        let text = with(full.clone(), "a\nb", false);
        assert!(text.starts_with("1\n") && text.ends_with("49\na\u{2028}b\n"));
        assert_eq!(text.lines().count(), KEPT);
        assert!(with(full, "b", true).ends_with("48\nb\n"));
    }

    #[test]
    fn hotkeys() {
        let key = |s| Hotkey::parse(s).map(|h| (h.mods, h.key));
        assert_eq!(key("2"), Some((0, 0x77))); // F8 of version 0.1
        assert_eq!(key("2:75"), Some((2, 75)));
        for bad in ["0:75", "4:75", "2:27", "2:17", "2:1", "16:75", "2:", "x"] {
            assert_eq!(key(bad), None, "{bad}");
        }
    }

    #[test]
    fn takes_over_old_data_but_overwrites_nothing() {
        let dir = std::env::temp_dir().join(format!("dictaglot-take-{}", std::process::id()));
        let (old, new) = (dir.join("old"), dir.join("new"));
        fs::create_dir_all(old.join("models")).unwrap();
        fs::create_dir_all(&new).unwrap();
        fs::write(old.join("models/a"), "model").unwrap();
        fs::write(old.join(SETTINGS), "old").unwrap();
        fs::write(new.join(SETTINGS), "new").unwrap();
        for name in [SETTINGS, DICTIONARY, "models"] {
            let _ = take(&old.join(name), &new.join(name));
        }
        assert_eq!(fs::read_to_string(new.join("models/a")).unwrap(), "model");
        assert_eq!(fs::read_to_string(new.join(SETTINGS)).unwrap(), "new");
        assert!(old.join(SETTINGS).exists() && !new.join(DICTIONARY).exists());
        fs::remove_dir_all(dir).unwrap();
    }

    /// The connection breaks in the middle; the second request asks only for the rest.
    #[test]
    fn resumes_a_broken_download() {
        const DATA: &[u8] = b"0123456789";
        let file = catalog::File {
            name: "resume-test",
            size: 10,
            sha256: "84d89877f0d4041efb6bf91a16f0248f2fd573e6af05c19f96bedb9f882f7882",
        };
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", server.local_addr().unwrap());
        let serve = std::thread::spawn(move || {
            let answer = |head: &str, body: &[u8]| {
                let (mut s, _) = server.accept().unwrap();
                let mut request = [0; 4096];
                let n = s.read(&mut request).unwrap();
                s.write_all(head.as_bytes()).unwrap();
                s.write_all(body).unwrap();
                String::from_utf8_lossy(&request[..n]).to_lowercase()
            };
            let first = answer("HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\n", &DATA[..4]);
            let second = answer("HTTP/1.1 206 Partial Content\r\nContent-Length: 6\r\n\r\n", &DATA[4..]);
            (first, second)
        });
        let dir = std::env::temp_dir().join(format!("dictaglot-{}", std::process::id()));
        let mut seen = 0;
        fetch(&url, &dir, &file, |n| seen = n).unwrap();
        let (first, second) = serve.join().unwrap();
        assert!(!first.contains("range:") && second.contains("range: bytes=4-"), "{second}");
        assert_eq!((fs::read(dir.join(file.name)).unwrap().as_slice(), seen), (DATA, 10));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    #[ignore = "needs the network"]
    fn downloads_and_verifies() {
        let dir = std::env::temp_dir().join("dictaglot-dl");
        download(&dir, &catalog::VAD, |_| {}).unwrap();
        assert!(present(&dir, &catalog::VAD));
    }
}
