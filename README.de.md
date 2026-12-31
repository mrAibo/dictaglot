# Dictaglot

[English](README.md) · **Deutsch** · [Русский](README.ru.md)

Diktieren in jedes Fenster unter Windows, Linux und macOS. Tastenkürzel drücken, sprechen, und der Text erscheint dort, wo der Cursor steht.

![Diktat auf Englisch, Russisch und Deutsch, ohne etwas umzuschalten](docs/demo.gif)

- **Offline.** Die Sprache wird auf Ihrem Computer erkannt. Weder Ton noch Text verlassen ihn; das Internet wird nur einmal gebraucht, um die Modelle zu laden.
- **Mehrere Sprachen zugleich.** Wählen Sie die Sprachen, die Sie sprechen; nach einer Pause erkennt das Programm, zu welcher Sie gewechselt haben.
- **Über 70 Sprachen**, etwa 30–40 MB pro Modell. Manche Sprachen teilen sich ein Modell: Russisch, Englisch und Deutsch brauchen zusammen etwa 72 MB.
- **Eigene Wörter.** Ein Wörterbuch korrigiert Namen und Fachbegriffe.
- Oberfläche auf Deutsch, Englisch und Russisch.

![Hauptfenster und Einstellungen](docs/de.png)

## Installation

Laden Sie die Datei für Ihr System unter [Releases](../../releases) herunter.

### Windows
Starten Sie `dictaglot.exe`, eine Installation ist nicht nötig. Die Datei ist noch nicht signiert, deshalb kann SmartScreen warnen: „Weitere Informationen“ → „Trotzdem ausführen“.

### Linux
Für 64-Bit-PCs (x86-64), glibc 2.35 oder neuer.

Ubuntu 22.04+, Debian 12+ und verwandte Systeme:
```bash
sudo apt install ./dictaglot-linux.deb
```
Öffnen Sie danach „Dictaglot“ im Anwendungsmenü.

Auf anderen Systemen entpacken Sie `dictaglot-linux.tar.gz` und starten `dictaglot`. Gebraucht werden die Bibliotheken ALSA, OpenGL und `libxkbcommon-x11`.

### macOS
macOS 11 oder neuer, Intel und Apple Silicon.

1. Entpacken Sie `dictaglot-macos.zip` und ziehen Sie „Dictaglot“ in den Ordner „Programme“.
2. Öffnen Sie das Programm. Es ist nicht von Apple beglaubigt, deshalb lehnt macOS den ersten Start ab. Klicken Sie unter „Systemeinstellungen → Datenschutz & Sicherheit“ auf „Dennoch öffnen“.
3. Erlauben Sie dort auch „Bedienungshilfen“, damit das Programm tippen kann, und „Mikrofon“.

Nach einem Update müssen die Bedienungshilfen erneut erlaubt werden: alten Eintrag entfernen, neuen hinzufügen.

## Bedienung

1. Fügen Sie im Hauptfenster Ihre Sprachen hinzu und klicken Sie auf „Herunterladen“.
2. Setzen Sie den Cursor dorthin, wo der Text stehen soll.
3. Drücken Sie `Strg+Alt+Leertaste` (auf dem Mac `Control+Option+Leertaste`) und sprechen Sie. Eine Anzeige am unteren Bildschirmrand zeigt die Sprache, den Pegel und die letzten Wörter.
4. Drücken Sie dieselben Tasten noch einmal, um zu beenden.

`Esc` bricht die Aufnahme ab; bereits eingefügter Text bleibt stehen. Kann der Text nicht getippt werden, kommt er in die Zwischenablage, und das Programm weist darauf hin.

Das Programm sitzt im Infobereich (auf dem Mac in der Menüleiste). Über sein Menü starten Sie das Diktat, kopieren den letzten Text und öffnen die Einstellungen. Ein erneuter Start öffnet das Fenster.

## Einstellungen

| Einstellung | Wirkung |
|---|---|
| Tastenkürzel | Auf das Feld klicken und die neuen Tasten drücken. |
| Modus | „Drücken und sprechen“: einmal drücken startet, noch einmal beendet. „Halten zum Sprechen“: Aufnahme, solange die Tasten gehalten werden. |
| Mikrofon | Das des Systems oder ein bestimmtes. „Testen“ zeigt den Pegel. |
| Autostart | Das Programm beim Anmelden starten. |
| Wörterbuch | Eigene Namen und Begriffe, siehe unten. |
| Sprache der Oberfläche | Englisch, Deutsch oder Russisch. |

### Wörterbuch
Ein Eintrag pro Zeile:
```
data gard = Data Guard
Kubernetes
```
Eine Zeile mit `=` ersetzt das Gehörte durch die gewünschte Schreibweise. Eine Zeile ohne `=` hilft, einen Begriff zu erkennen. Zeilen, die mit `#` beginnen, werden übergangen.

## Gut zu wissen

- Die Sprache wechselt nur nach einer Pause. Bei mehreren Sprachen erscheinen die ersten Wörter eines Satzes später als bei einer.
- Eine Äußerung unter 1,5 s endet nach 1,5 s Stille. Sprechen Sie früher weiter, wird sie zusammen mit der Fortsetzung in deren Sprache erkannt.
- Je mehr Sprachen Sie wählen, desto häufiger werden sie verwechselt und desto mehr Speicher wird belegt.
- Nach 10 Minuten ohne Diktat werden die Modelle aus dem Speicher entfernt. Sie laden von selbst wieder, die ersten Wörter gehen dabei nicht verloren.

**Windows.** In Fenster, die als Administrator laufen, kann nicht getippt werden; der Text kommt in die Zwischenablage.

**Linux.** In einer X11-Sitzung funktioniert alles. Wayland lässt Programme weder in fremde Fenster tippen noch auf Tasten hören. Legen Sie dort in den Systemeinstellungen ein Kürzel für den Befehl `dictaglot --toggle` an und fügen Sie den Text mit `Strg+V` ein; `Esc` bricht die Aufnahme dort nicht ab. Unter GNOME braucht das Symbol im Infobereich die Erweiterung AppIndicator, Ubuntu bringt sie mit.

**Linux und macOS.** Als Tastenkürzel gehen Leertaste, A–Z, Ziffern und F1–F24.

## Ihre Daten

Modelle, Einstellungen und Wörterbuch liegen in einem Ordner:

| System | Ordner |
|---|---|
| Windows | `%APPDATA%\Dictaglot` |
| Linux | `~/.local/share/Dictaglot` |
| macOS | `~/Library/Application Support/Dictaglot` |

Die Modelle kommen von [Hugging Face](https://huggingface.co/TelegramMessenger/TinyASR), jede Datei wird mit einer bekannten Prüfsumme verglichen.

## Deinstallation

1. Schalten Sie in den Einstellungen „Beim Anmelden starten“ aus.
2. Beenden Sie das Programm über das Menü im Infobereich.
3. Löschen Sie es: die Datei `dictaglot.exe`, `sudo apt remove dictaglot` oder „Dictaglot“ im Ordner „Programme“.
4. Löschen Sie den Datenordner aus der Tabelle oben.

## Aus dem Quellcode bauen

Sie brauchen [Rust](https://rustup.rs), unter Linux auch `libasound2-dev`.
```bash
cargo build --release
```
```bash
cargo test --release
```
`packaging/linux.sh` baut die Linux-Pakete, `packaging/macos.sh` die Mac-App. Eine WAV-Datei erkennen:
```bash
cargo run --release --example wav -- MODELLORDNER ru,en,de datei.wav
```
GitHub baut und testet alle drei Versionen für jeden Pull Request und für `main`. Ein Tag wie `v0.2.0` erzeugt ein Release.

## Richtlinie zur Codesignatur (Code signing policy)

Die Windows-Datei ist **noch nicht signiert**; ein Antrag bei SignPath Foundation ist in Vorbereitung. Nach der Zusage: kostenlose Codesignatur durch [SignPath.io](https://about.signpath.io/), Zertifikat von [SignPath Foundation](https://signpath.org/).

- Entwicklung, Prüfung und Freigabe: [mrAibo](https://github.com/mrAibo).
- Signiert werden nur Dateien, die GitHub Actions aus diesem Repository gebaut hat, und jedes Release wird von Hand freigegeben.
- Datenschutz: Das Programm überträgt keine Daten an andere Systeme, außer wenn Sie es ausdrücklich verlangen. Die einzige Verbindung ist das Laden der Modelle von Hugging Face ([Datenschutzerklärung](https://huggingface.co/privacy)), nachdem Sie auf „Herunterladen“ geklickt haben.

## Lizenz

Dictaglot: [MIT](LICENSE). Erkennung: [tinyasr](https://github.com/dkaraush/tinyasr), Apache-2.0. Die TinyASR-Modelle (Telegram) wurden unter anderem mit YODAS (CC BY 3.0) trainiert.
