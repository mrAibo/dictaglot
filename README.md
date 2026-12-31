# Dictaglot

**English** · [Deutsch](README.de.md) · [Русский](README.ru.md)

Dictation into any window on Windows, Linux and macOS. Press a hotkey, speak, and the text appears where the cursor is.

![Dictation in English, Russian and German without switching anything](docs/demo.gif)

- **Offline.** Speech is recognized on your computer. Neither sound nor text leaves it; the internet is needed only once, to download the models.
- **Several languages at once.** Choose the languages you speak; after a pause the program detects which one you have switched to.
- **More than 70 languages**, about 30–40 MB per model. Some languages share a model: Russian, English and German together take about 72 MB.
- **Your own words.** A dictionary corrects names and terms.
- Interface in English, German and Russian.

![The main window and the settings](docs/en.png)

## Installation

Download the file for your system from [Releases](../../releases).

### Windows
Run `dictaglot.exe`; there is nothing to install. The file is not signed yet, so SmartScreen may warn you: choose "More info" → "Run anyway".

### Linux
For 64-bit PCs (x86-64), glibc 2.35 or newer.

Ubuntu 22.04+, Debian 12+ and related systems:
```bash
sudo apt install ./dictaglot-linux.deb
```
Then open "Dictaglot" from the applications menu.

On other systems unpack `dictaglot-linux.tar.gz` and run `dictaglot`. It needs the ALSA, OpenGL and `libxkbcommon-x11` libraries.

### macOS
macOS 11 or newer, Intel and Apple Silicon.

1. Unpack `dictaglot-macos.zip` and move "Dictaglot" to Applications.
2. Open it. The app is not notarized by Apple, so macOS refuses the first time. Go to System Settings → Privacy & Security and click "Open Anyway".
3. In the same place allow "Accessibility", so that the program can type, and "Microphone".

After an update, Accessibility has to be granted again: remove the old entry and add the new one.

## How to use it

1. In the main window add your languages and click "Download".
2. Put the cursor where the text should go.
3. Press `Ctrl+Alt+Space` (on a Mac `Control+Option+Space`) and speak. An indicator at the bottom of the screen shows the language, the sound level and the last words.
4. Press the same keys again to finish.

`Esc` cancels the recording; text that has already been typed stays. If the text cannot be typed, it goes to the clipboard and the program says so.

The program lives in the tray (the menu bar on a Mac). Its menu starts dictation, copies the last text and opens the settings. Starting the program again opens its window.

## Settings

| Setting | What it does |
|---|---|
| Hotkey | Click the field and press the new keys. |
| Mode | "Press and speak": one press starts, another one finishes. "Hold to speak": recording lasts while the keys are held. |
| Microphone | The system's or a particular one. "Test" shows the sound level. |
| Startup | Start the program when you sign in. |
| Dictionary | Your names and terms, see below. |
| Interface language | English, German or Russian. |

### Dictionary
One entry per line:
```
data gard = Data Guard
Kubernetes
```
A line with `=` replaces what was heard with what you want to see. A line without it helps to recognize a term. Lines that begin with `#` are ignored.

## Good to know

- The language changes only after a pause. With several languages the first words of a phrase appear later than with one.
- A phrase shorter than 1.5 s ends after 1.5 s of silence. If you go on sooner, it is recognized together with what follows, in that language.
- The more languages you choose, the more often they are confused and the more memory is used.
- After 10 minutes without dictation the models are unloaded from memory. They load again by themselves, and your first words are not lost.

**Windows.** Text cannot be typed into windows that run as administrator; it goes to the clipboard.

**Linux.** Everything works in an X11 session. Wayland does not let programs type into other windows or listen for keys. There, assign a shortcut to the command `dictaglot --toggle` in the system settings and paste the text with `Ctrl+V`; `Esc` does not cancel the recording. In GNOME the tray icon needs the AppIndicator extension, which Ubuntu already has.

**Linux and macOS.** The hotkey can use Space, A–Z, the digits and F1–F24.

## Your data

Models, settings and the dictionary are in one folder:

| System | Folder |
|---|---|
| Windows | `%APPDATA%\Dictaglot` |
| Linux | `~/.local/share/Dictaglot` |
| macOS | `~/Library/Application Support/Dictaglot` |

The models come from [Hugging Face](https://huggingface.co/TelegramMessenger/TinyASR), and every file is checked against a known checksum.

## Uninstalling

1. In the settings turn off "Start when I sign in".
2. Quit the program from the tray menu.
3. Delete it: the file `dictaglot.exe`, `sudo apt remove dictaglot`, or "Dictaglot" in Applications.
4. Delete the data folder from the table above.

## Building from source

You need [Rust](https://rustup.rs); on Linux also `libasound2-dev`.
```bash
cargo build --release
```
```bash
cargo test --release
```
`packaging/linux.sh` makes the Linux packages, `packaging/macos.sh` the Mac app. To recognize a WAV file:
```bash
cargo run --release --example wav -- MODEL_FOLDER ru,en,de file.wav
```
GitHub builds and tests all three versions for every pull request and for `main`. A tag such as `v0.2.0` creates a release.

## Code signing policy

The Windows file is **not signed yet**; an application to SignPath Foundation is being prepared. Once accepted: free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

- Committer, reviewer and approver: [mrAibo](https://github.com/mrAibo).
- Only files that GitHub Actions built from this repository are signed, and every release is approved by hand.
- Privacy: this program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it. The only connection it makes is to download the models from Hugging Face ([privacy policy](https://huggingface.co/privacy)) after you click "Download".

## License

Dictaglot: [MIT](LICENSE). Recognition: [tinyasr](https://github.com/dkaraush/tinyasr), Apache-2.0. The TinyASR models (Telegram) were trained on YODAS (CC BY 3.0), among other data.
