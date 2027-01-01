# Dictaglot

**English** · [Deutsch](README.de.md) · [Русский](README.ru.md)

Dictation into any window on Windows, Linux and macOS. Press a hotkey, speak, and the text appears where the cursor is.

![Dictation in English, Russian and German without switching anything](docs/demo.gif)

- **Offline.** Speech is recognized on your computer. Neither sound nor text leaves it; the internet is needed only once, to download the models.
- **Several languages.** Choose the one you are speaking with a click, or let the program detect it after each pause.
- **More than 70 languages**, about 30–40 MB per model. Some languages share a model: Russian, English and German together take about 72 MB.
- **Your own words.** A dictionary corrects names and terms.
- **Spoken commands** for new lines, punctuation and corrections in German and Russian, and one key for a wrong language.
- **Audio files.** Drop a recording or a voice message on the window and get its text.
- Interface in English, German and Russian.

![The main window and the settings](docs/en.png)

## Why Dictaglot?

It is made for people who **switch between languages** and do not want to send their voice anywhere. You say a sentence in English, pause, go on in German, and the text keeps appearing where the cursor is, without a click in between.

| | Dictaglot | [Handy](https://github.com/cjpais/Handy) | [Wispr Flow](https://wisprflow.ai) |
|---|---|---|---|
| Recognition | on your computer | on your computer | in the cloud, needs the internet |
| Price | free | free | 2,000 words a week free on a computer, then $15 a month ($12 if paid yearly) |
| Source code | open, MIT | open, MIT | closed |
| Account | no | no | yes |
| Text in your window | while you speak, after each pause | when you finish; some models show a preview | when you finish |
| Download for recognition | 30–40 MB per model | about 480 MB for the recommended model; others from 31 MB to 1.8 GB | none |
| Languages | 70+ | depends on the model: 1 to 99+ | 100+ |
| Cleaning up the text with AI | no | optional | yes |
| History of dictations | the last 50, can be switched off | yes | yes |
| Systems | Windows, Linux, macOS | Windows, Linux, macOS | also iPhone, iPad and Android |

**Advantages of Dictaglot**
- It can change languages within one dictation, by itself.
- The text comes while you speak: you see mistakes at once and do not wait for it at the end.
- Small: a program of about 10 MB and small models. It needs no graphics card.
- On Windows, and on Linux from the archive, everything is in one folder. Delete it, and the program is gone.

**Disadvantages**
- It hardly polishes the text: it leaves out “uh” and “um”, but not other filler words, and rephrases nothing. Wispr Flow does that best.
- The models are small and make more mistakes, above all in German and with several languages chosen: [numbers](#accuracy). For difficult recordings try Handy with one of its large models.
- No choice of models, no phone app.
- On Linux with Wayland it cannot type into other windows; you paste the text yourself.
- A young project with few testers, above all on the Mac. The files are not signed yet.

**In short:** Wispr Flow if you want polished text and the cloud is fine; Handy if you want to choose the model and need more functions; Dictaglot if you mix languages and want something small and offline.

<sub>From the official pages of both programs, January 2027. If something has changed, please open an issue.</sub>

## Installation

Download the file for your system from [Releases](../../releases).

### Windows
Unpack `dictaglot-windows.zip` where the program should stay and run `dictaglot.exe` from the folder `Dictaglot`; there is nothing to install. The file is not signed yet, so SmartScreen may warn you: choose "More info" → "Run anyway".

### Linux
For 64-bit PCs (x86-64), glibc 2.35 or newer.

Ubuntu 22.04+, Debian 12+ and related systems:
```bash
sudo apt install ./dictaglot-linux.deb
```
Then open "Dictaglot" from the applications menu.

On other systems unpack `dictaglot-linux.tar.gz` and run `dictaglot` from the folder `Dictaglot`. It needs the ALSA, OpenGL and `libxkbcommon-x11` libraries.

### macOS
macOS 11 or newer, Intel and Apple Silicon.

1. Unpack `dictaglot-macos.zip` and move "Dictaglot" to Applications.
2. Open it. The app is not notarized by Apple, so macOS refuses the first time. Go to System Settings → Privacy & Security and click "Open Anyway".
3. In the same place allow "Accessibility", so that the program can type, and "Microphone".

After an update, Accessibility has to be granted again: remove the old entry and add the new one.

### Updating from 0.2
Quit the old version first. The new one moves your settings, dictionary and models into its own folder when it starts for the first time.

## How to use it

1. In the main window open "Languages…", add yours and click "Download". Then choose the one you are going to speak.
2. Put the cursor where the text should go.
3. Press `Ctrl+Alt+Space` (on a Mac `Control+Option+Space`) and speak. An indicator at the bottom of the screen shows the language, the sound level and the last words.
4. Press the same keys again to finish.

`Esc` cancels the recording; text that has already been typed stays. If the text cannot be typed, it goes to the clipboard and the program says so.

### Which language?
With several languages, choose the one you are speaking in the main window, under "I speak". "Detect" lets the program decide after every pause. That is handy when you mix languages, but it takes some phrases for another language.

If a phrase came out in the wrong one, press `F8`. The program takes back the last phrase and recognizes it in the next of your languages. Press it again for the one after that.

Press it as soon as you see the mistake: it corrects only the last phrase, the words since the last pause that was long enough to change the language. It works while you dictate and for 10 seconds afterwards, as long as you have not typed anything or moved the cursor. At other times `F8` belongs to your other programs. You can choose another key in the settings. On a Mac you may need `Fn+F8`.

### Spoken commands
Say the command on its own, with a short pause before and after it. Inside a sentence the same words stay text.

| German | Russian | What it does |
|---|---|---|
| neue Zeile | новая строка | new line |
| neuer Absatz | новый абзац | new paragraph |
| Punkt | точка | ends the sentence with a full stop |
| Fragezeichen | вопросительный знак | makes the sentence a question |
| lösche das | удали последнее | deletes what you said since the pause before; say it again to delete more |
| widerrufen | отмени | brings back what was just deleted; otherwise takes back the last phrase or command |

A new line is typed as `Shift+Enter`, so that it does not send your message in a chat.

### Last dictations
The main window keeps the last 50 dictations, each with a "Copy" button. Is a word wrong? Mark it, type the right one and press Enter: it goes into the dictionary, and the program will write it that way from now on.

### Audio files
Drop a file on the main window. The program reads MP3, M4A, WAV, FLAC, Ogg and Opus, and the sound of MP4, MKV and WebM videos. It uses the language chosen under "I speak" and keeps the text only until you close the window, so copy it.

The program lives in the tray (the menu bar on a Mac). Its menu starts dictation, copies the last text and opens the settings. Starting the program again opens its window.

## Settings

| Setting | What it does |
|---|---|
| Hotkey | Click the field and press the new keys. |
| Wrong language | The key that recognizes the last phrase in another language, `F8` at first. |
| Mode | "Press and speak": one press starts, another one finishes. "Hold to speak": recording lasts while the keys are held. |
| Microphone | The system's or a particular one. "Test" shows the sound level. |
| Startup | Start the program when you sign in. |
| History | Keep the last 50 dictations. Switching it off deletes them. |
| Fillers | Leave out “uh” and “um”, in German „äh“ and „ähm“, in Russian «э-э» and «эм». |
| Dictionary | Your names and terms, see below. |
| Interface language | English, German or Russian. |

### Dictionary
One entry per line:
```
data gard = Data Guard
Kubernetes
```
A line with `=` replaces what was heard with what you want to see. A line without it helps to recognize a term. Lines that begin with `#` are ignored.

It is worth filling in. In 60 German sentences we took the names and rare terms the program tends to get wrong: 4 of 30 were right without the dictionary, 19 with it.

## Accuracy
Wrong words in 100 sentences per language, read aloud by different people (FLEURS). Less is better.

| | Russian | English | German |
|---|---|---|---|
| Dictaglot, one language chosen | 5.0 % | 7.6 % | 8.0 % |
| Parakeet V3, the model Handy recommends | 4.6 % | 5.4 % | 5.9 % |

When the program had to detect whether it was Russian or German, German had about 15 % on 60 other sentences, because some of them were taken for Russian; Russian stayed at 5 %. So choose the language yourself if you can. We ran Parakeet by itself, not inside Handy.

## Good to know

- The language changes only after a pause. When the program detects the language, the first words of a phrase appear later.
- A phrase shorter than 1.5 s ends after 1.5 s of silence. If you go on sooner, it is recognized together with what follows, in that language.
- The more languages you add, the more memory is used and the more often detection confuses them.
- After 10 minutes without dictation the models are unloaded from memory. They load again by themselves, and your first words are not lost.

**Windows.** Text cannot be typed into windows that run as administrator; it goes to the clipboard.

**Linux.** Everything works in an X11 session. Wayland does not let programs type into other windows or listen for keys. There, assign a shortcut to the command `dictaglot --toggle` in the system settings and paste the text with `Ctrl+V`; `Esc` does not cancel the recording. In GNOME the tray icon needs the AppIndicator extension, which Ubuntu already has.

**Linux and macOS.** The hotkey can use Space, A–Z, the digits and F1–F24.

## Your data

Models, settings, the dictionary and the last dictations (`history.txt`, plain text) are beside the program, in the folder you unpacked. The exceptions:

| Installation | Folder |
|---|---|
| Linux, `.deb` package | `~/.local/share/Dictaglot` |
| macOS | `~/Library/Application Support/Dictaglot` |
| Windows, if the program's folder is write-protected | `%APPDATA%\Dictaglot` |

The models come from [Hugging Face](https://huggingface.co/TelegramMessenger/TinyASR), and every file is checked against a known checksum.

## Uninstalling

1. In the settings turn off "Start when I sign in".
2. Quit the program from the tray menu.
3. Delete the folder `Dictaglot`. That is all.

With the `.deb` package (`sudo apt remove dictaglot`) and on a Mac ("Dictaglot" in Applications), also delete the data folder from the table above.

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

Dictaglot: [MIT](LICENSE). Recognition: [tinyasr](https://github.com/dkaraush/tinyasr), Apache-2.0. Audio files: [Symphonia](https://github.com/pdeljanov/Symphonia), MPL-2.0. The TinyASR models (Telegram) were trained on YODAS (CC BY 3.0), among other data.
