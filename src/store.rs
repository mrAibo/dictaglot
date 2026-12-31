//! Settings file and model downloads.
use crate::catalog;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Clone, PartialEq, Debug)]
pub struct Settings {
    pub langs: Vec<String>,
    /// 0..HOTKEYS
    pub hotkey: usize,
    pub hold: bool,
    /// Empty: the system default.
    pub microphone: String,
}

pub const SETTINGS: &str = "settings.txt";
pub const DICTIONARY: &str = "dictionary.txt";
pub const HOTKEYS: [&str; 4] = ["Ctrl + Alt + Space", "Ctrl + Shift + Space", "F8", "F9"];

impl Default for Settings {
    fn default() -> Self {
        Self {
            langs: ["ru", "en", "de"].map(String::from).to_vec(),
            hotkey: 0,
            hold: false,
            microphone: String::new(),
        }
    }
}

impl Settings {
    pub fn parse(text: &str) -> Self {
        let mut s = Self::default();
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            match k {
                "langs" => {
                    s.langs = v
                        .split(',')
                        .filter(|c| catalog::LANGUAGES.iter().any(|l| l.0 == *c))
                        .map(String::from)
                        .collect()
                }
                "hotkey" => s.hotkey = v.parse().ok().filter(|&n| n < HOTKEYS.len()).unwrap_or(0),
                "hold" => s.hold = v == "1",
                "microphone" => s.microphone = v.to_string(),
                _ => {}
            }
        }
        s
    }

    pub fn load() -> Self {
        Self::parse(&fs::read_to_string(dir().join(SETTINGS)).unwrap_or_default())
    }

    pub fn format(&self) -> String {
        format!(
            "langs={}\nhotkey={}\nhold={}\nmicrophone={}\n",
            self.langs.join(","),
            self.hotkey,
            self.hold as u8,
            self.microphone.replace(['\r', '\n'], "")
        )
    }
}

/// %APPDATA%\VoiceAuto
pub fn dir() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("VoiceAuto")
}

/// Replaces a file of `dir()` in one step: the other process never reads half of it.
pub fn write(name: &str, text: &str) -> std::io::Result<()> {
    let dir = dir();
    fs::create_dir_all(&dir)?;
    let part = dir.join(format!("{name}.part"));
    fs::write(&part, text)?;
    fs::rename(&part, dir.join(name))
}

pub fn present(dir: &Path, f: &catalog::File) -> bool {
    fs::metadata(dir.join(f.name)).is_ok_and(|m| m.len() == f.size)
}

/// Downloads one model and keeps it only if it is exactly the file we expect.
pub fn download(dir: &Path, f: &catalog::File, mut progress: impl FnMut(u64)) -> Result<(), String> {
    let fail = |e: &dyn std::fmt::Display| format!("{}: {e}", f.name);
    fs::create_dir_all(dir).map_err(|e| fail(&e))?;
    let part = dir.join(format!("{}.part", f.name));
    // a dead connection must end in an error, not in an endless progress bar
    let agent = ureq::AgentBuilder::new().timeout_read(Duration::from_secs(30)).build();
    let response = agent.get(&format!("{}{}", catalog::BASE, f.name))
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(code, _) => fail(&format!("сервер ответил {code}")),
            ureq::Error::Transport(t) => fail(&format!("нет связи с huggingface.co ({})", t.kind())),
        })?;
    let mut body = response.into_reader().take(f.size + 1);
    let mut file = fs::File::create(&part).map_err(|e| fail(&e))?;
    let mut hash = Sha256::new();
    let mut buf = [0; 65536];
    loop {
        let n = body.read(&mut buf).map_err(|e| fail(&e))?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(|e| fail(&e))?;
        progress(n as u64);
    }
    drop(file);
    let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got != f.sha256 {
        let _ = fs::remove_file(&part);
        return Err(fail(&"контрольная сумма не совпала"));
    }
    fs::rename(&part, dir.join(f.name)).map_err(|e| fail(&e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip_and_bad_input() {
        let mut s = Settings::default();
        s.hold = true;
        s.langs = vec!["de".into()];
        assert_eq!(Settings::parse(&s.format()), s);
        let bad = Settings::parse("langs=xx,ru\nhotkey=99\n???");
        assert_eq!((bad.langs.as_slice(), bad.hotkey), (&["ru".to_string()][..], 0));
    }

    #[test]
    #[ignore = "needs the network"]
    fn downloads_and_verifies() {
        let dir = std::env::temp_dir().join("voice-auto-dl");
        download(&dir, &catalog::VAD, |_| {}).unwrap();
        assert!(present(&dir, &catalog::VAD));
    }
}
