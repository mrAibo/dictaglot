# Dictaglot

[English](README.md) · **Deutsch** · [Русский](README.ru.md)

Diktieren in jedes Fenster unter Windows, Linux und macOS. Tastenkürzel drücken, sprechen, und der Text erscheint dort, wo der Cursor steht.

![Diktat auf Englisch, Russisch und Deutsch, ohne etwas umzuschalten](docs/demo.gif)

- **Offline.** Die Sprache wird auf Ihrem Computer erkannt. Weder Ton noch Text verlassen ihn; das Internet wird nur einmal gebraucht, um die Modelle zu laden.
- **Mehrere Sprachen.** Wählen Sie mit einem Klick, welche Sie gerade sprechen, oder lassen Sie das Programm sie nach jeder Pause erkennen.
- **Über 70 Sprachen**, etwa 30–40 MB pro Modell. Manche Sprachen teilen sich ein Modell: Russisch, Englisch und Deutsch brauchen zusammen etwa 72 MB.
- **Eigene Wörter.** Ein Wörterbuch korrigiert Namen und Fachbegriffe.
- **Gesprochene Befehle** für neue Zeilen, Satzzeichen und Korrekturen auf Deutsch und Russisch, und eine Taste bei falscher Sprache.
- **Audiodateien.** Ziehen Sie eine Aufnahme oder Sprachnachricht auf das Fenster, und Sie bekommen den Text.
- Oberfläche auf Deutsch, Englisch und Russisch.

![Hauptfenster und Einstellungen](docs/de.png)

## Warum Dictaglot?

Es ist für Menschen gemacht, die **zwischen Sprachen wechseln** und ihre Stimme nirgendwohin schicken wollen. Sie sagen einen Satz auf Deutsch, machen eine Pause, sprechen auf Englisch weiter, und der Text erscheint weiter am Cursor, ohne einen Klick dazwischen.

| | Dictaglot | [Handy](https://github.com/cjpais/Handy) | [Wispr Flow](https://wisprflow.ai) |
|---|---|---|---|
| Erkennung | auf Ihrem Computer | auf Ihrem Computer | in der Cloud, braucht Internet |
| Preis | kostenlos | kostenlos | am Computer 2.000 Wörter pro Woche kostenlos, danach 15 $ im Monat (12 $ bei jährlicher Zahlung) |
| Quellcode | offen, MIT | offen, MIT | geschlossen |
| Konto | nein | nein | ja |
| Text in Ihrem Fenster | während Sie sprechen, nach jeder Pause | am Ende; manche Modelle zeigen eine Vorschau | am Ende |
| Download für die Erkennung | 30–40 MB pro Modell | etwa 480 MB beim empfohlenen Modell, andere 31 MB bis 1,8 GB | keiner |
| Sprachen | über 70 | je nach Modell 1 bis über 99 | über 100 |
| Text mit KI glätten | nein | auf Wunsch | ja |
| Verlauf der Diktate | die letzten 50, abschaltbar | ja | ja |
| Systeme | Windows, Linux, macOS | Windows, Linux, macOS | auch iPhone, iPad und Android |

**Vorteile von Dictaglot**
- Es kann die Sprache innerhalb eines Diktats von selbst wechseln.
- Der Text kommt, während Sie sprechen: Fehler sehen Sie sofort, und am Ende müssen Sie nicht warten.
- Klein: ein Programm von etwa 10 MB und kleine Modelle. Eine Grafikkarte ist nicht nötig.
- Unter Windows, und unter Linux aus dem Archiv, liegt alles in einem Ordner. Löschen Sie ihn, und das Programm ist weg.

**Nachteile**
- Es glättet den Text kaum: „äh“ und „ähm“ lässt es weg, andere Füllwörter bleiben, und nichts wird umformuliert. Das kann Wispr Flow am besten.
- Die Modelle sind klein und machen mehr Fehler, vor allem im Deutschen und bei mehreren gewählten Sprachen: [Zahlen](#genauigkeit). Für schwierige Aufnahmen probieren Sie Handy mit einem seiner großen Modelle.
- Keine Auswahl an Modellen, keine App fürs Telefon.
- Unter Linux mit Wayland kann es nicht in andere Fenster tippen; den Text fügen Sie selbst ein.
- Ein junges Projekt mit wenigen Testern, vor allem auf dem Mac. Die Dateien sind noch nicht signiert.

**Kurz:** Wispr Flow, wenn Sie geglätteten Text wollen und die Cloud Sie nicht stört; Handy, wenn Sie das Modell wählen wollen und mehr Funktionen brauchen; Dictaglot, wenn Sie Sprachen mischen und etwas Kleines ohne Internet suchen.

<sub>Nach den offiziellen Seiten beider Programme, Januar 2027. Hat sich etwas geändert, eröffnen Sie bitte ein Issue.</sub>

## Installation

Laden Sie die Datei für Ihr System unter [Releases](../../releases) herunter.

### Windows
Entpacken Sie `dictaglot-windows.zip` dort, wo das Programm bleiben soll, und starten Sie `dictaglot.exe` aus dem Ordner `Dictaglot`. Eine Installation ist nicht nötig. Die Datei ist noch nicht signiert, deshalb kann SmartScreen warnen: „Weitere Informationen“ → „Trotzdem ausführen“.

### Linux
Für 64-Bit-PCs (x86-64), glibc 2.35 oder neuer.

Ubuntu 22.04+, Debian 12+ und verwandte Systeme:
```bash
sudo apt install ./dictaglot-linux.deb
```
Öffnen Sie danach „Dictaglot“ im Anwendungsmenü.

Auf anderen Systemen entpacken Sie `dictaglot-linux.tar.gz` und starten `dictaglot` aus dem Ordner `Dictaglot`. Gebraucht werden die Bibliotheken ALSA, OpenGL und `libxkbcommon-x11`.

### macOS
macOS 11 oder neuer, Intel und Apple Silicon.

1. Entpacken Sie `dictaglot-macos.zip` und ziehen Sie „Dictaglot“ in den Ordner „Programme“.
2. Öffnen Sie das Programm. Es ist nicht von Apple beglaubigt, deshalb lehnt macOS den ersten Start ab. Klicken Sie unter „Systemeinstellungen → Datenschutz & Sicherheit“ auf „Dennoch öffnen“.
3. Erlauben Sie dort auch „Bedienungshilfen“, damit das Programm tippen kann, und „Mikrofon“.

Nach einem Update müssen die Bedienungshilfen erneut erlaubt werden: alten Eintrag entfernen, neuen hinzufügen.

### Umstieg von 0.2
Beenden Sie zuerst die alte Version. Die neue holt Einstellungen, Wörterbuch und Modelle beim ersten Start in ihren eigenen Ordner.

## Bedienung

1. Öffnen Sie im Hauptfenster „Sprachen…“, fügen Sie Ihre hinzu und klicken Sie auf „Herunterladen“. Wählen Sie dann die, die Sie sprechen werden.
2. Setzen Sie den Cursor dorthin, wo der Text stehen soll.
3. Drücken Sie `Strg+Alt+Leertaste` (auf dem Mac `Control+Option+Leertaste`) und sprechen Sie. Eine Anzeige am unteren Bildschirmrand zeigt die Sprache, den Pegel und die letzten Wörter.
4. Drücken Sie dieselben Tasten noch einmal, um zu beenden.

`Esc` bricht die Aufnahme ab; bereits eingefügter Text bleibt stehen. Kann der Text nicht getippt werden, kommt er in die Zwischenablage, und das Programm weist darauf hin.

### Welche Sprache?
Bei mehreren Sprachen wählen Sie im Hauptfenster unter „Ich spreche“, welche Sie gerade sprechen. Mit „Erkennen“ entscheidet das Programm nach jeder Pause selbst. Das ist praktisch, wenn Sie Sprachen mischen, aber manche Sätze hält es für eine andere Sprache.

Kam ein Satz in der falschen Sprache heraus, drücken Sie `F8`. Das Programm nimmt die letzte Äußerung zurück und erkennt sie in der nächsten Ihrer Sprachen. Noch einmal drücken: die übernächste.

Drücken Sie, sobald Sie den Fehler sehen: Korrigiert wird nur die letzte Äußerung, also die Wörter seit der letzten Pause, nach der die Sprache wechseln konnte. Das geht während des Diktats und 10 Sekunden danach, solange Sie nichts getippt und den Cursor nicht bewegt haben. Sonst gehört `F8` Ihren anderen Programmen. Eine andere Taste wählen Sie in den Einstellungen. Auf dem Mac brauchen Sie eventuell `Fn+F8`.

### Gesprochene Befehle
Sagen Sie den Befehl für sich, mit einer kurzen Pause davor und danach. Mitten im Satz bleiben dieselben Wörter Text.

| Deutsch | Russisch | Wirkung |
|---|---|---|
| neue Zeile | новая строка | neue Zeile |
| neuer Absatz | новый абзац | neuer Absatz |
| Punkt | точка | beendet den Satz mit einem Punkt |
| Fragezeichen | вопросительный знак | macht den Satz zur Frage |
| lösche das | удали последнее | löscht, was Sie seit der Pause davor gesagt haben; noch einmal löscht weiter |
| widerrufen | отмени | holt das gerade Gelöschte zurück; sonst nimmt es die letzte Äußerung oder den letzten Befehl zurück |

Eine neue Zeile wird als `Umschalt+Eingabe` getippt, damit sie im Chat die Nachricht nicht abschickt.

### Letzte Diktate
Das Hauptfenster behält die letzten 50 Diktate, jedes mit dem Knopf „Kopieren“. Ist ein Wort falsch? Markieren Sie es, tippen Sie das richtige und drücken Sie die Eingabetaste: Es kommt ins Wörterbuch, und das Programm schreibt es künftig so.

### Audiodateien
Ziehen Sie eine Datei auf das Hauptfenster. Das Programm liest MP3, M4A, WAV, FLAC, Ogg und Opus sowie den Ton von MP4-, MKV- und WebM-Videos. Es nimmt die Sprache, die unter „Ich spreche“ gewählt ist, und behält den Text nur, bis Sie das Fenster schließen; kopieren Sie ihn also.

Das Programm sitzt im Infobereich (auf dem Mac in der Menüleiste). Über sein Menü starten Sie das Diktat, kopieren den letzten Text und öffnen die Einstellungen. Ein erneuter Start öffnet das Fenster.

## Einstellungen

| Einstellung | Wirkung |
|---|---|
| Tastenkürzel | Auf das Feld klicken und die neuen Tasten drücken. |
| Falsche Sprache | Die Taste, die den letzten Satz in einer anderen Sprache erkennt, anfangs `F8`. |
| Modus | „Drücken und sprechen“: einmal drücken startet, noch einmal beendet. „Halten zum Sprechen“: Aufnahme, solange die Tasten gehalten werden. |
| Mikrofon | Das des Systems oder ein bestimmtes. „Testen“ zeigt den Pegel. |
| Autostart | Das Programm beim Anmelden starten. |
| Verlauf | Die letzten 50 Diktate behalten. Ausschalten löscht sie. |
| Fülllaute | „äh“ und „ähm“ weglassen, im Russischen «э-э» und «эм», im Englischen “uh” und “um”. |
| Wörterbuch | Eigene Namen und Begriffe, siehe unten. |
| Sprache der Oberfläche | Englisch, Deutsch oder Russisch. |

### Wörterbuch
Ein Eintrag pro Zeile:
```
data gard = Data Guard
Kubernetes
```
Eine Zeile mit `=` ersetzt das Gehörte durch die gewünschte Schreibweise. Eine Zeile ohne `=` hilft, einen Begriff zu erkennen. Zeilen, die mit `#` beginnen, werden übergangen.

Das Ausfüllen lohnt sich: In 60 deutschen Sätzen haben wir Namen und seltene Begriffe genommen, die das Programm oft falsch schreibt: Ohne Wörterbuch waren 4 von 30 richtig, mit Wörterbuch 19.

## Genauigkeit
Falsche Wörter in je 100 Sätzen, vorgelesen von verschiedenen Menschen (FLEURS). Weniger ist besser.

| | Russisch | Englisch | Deutsch |
|---|---|---|---|
| Dictaglot, eine Sprache gewählt | 5,0 % | 7,6 % | 8,0 % |
| Parakeet V3, das von Handy empfohlene Modell | 4,6 % | 5,4 % | 5,9 % |

Musste das Programm selbst erkennen, ob es Russisch oder Deutsch hört, waren es im Deutschen bei 60 anderen Sätzen etwa 15 %, weil einige für Russisch gehalten wurden; im Russischen blieb es bei 5 %. Wählen Sie die Sprache also lieber selbst. Parakeet haben wir allein laufen lassen, nicht in Handy.

## Gut zu wissen

- Die Sprache wechselt nur nach einer Pause. Erkennt das Programm die Sprache selbst, erscheinen die ersten Wörter eines Satzes später.
- Eine Äußerung unter 1,5 s endet nach 1,5 s Stille. Sprechen Sie früher weiter, wird sie zusammen mit der Fortsetzung in deren Sprache erkannt.
- Je mehr Sprachen Sie hinzufügen, desto mehr Speicher wird belegt und desto häufiger verwechselt sie die Erkennung.
- Nach 10 Minuten ohne Diktat werden die Modelle aus dem Speicher entfernt. Sie laden von selbst wieder, die ersten Wörter gehen dabei nicht verloren.

**Windows.** In Fenster, die als Administrator laufen, kann nicht getippt werden; der Text kommt in die Zwischenablage.

**Linux.** In einer X11-Sitzung funktioniert alles. Wayland lässt Programme weder in fremde Fenster tippen noch auf Tasten hören. Legen Sie dort in den Systemeinstellungen ein Kürzel für den Befehl `dictaglot --toggle` an und fügen Sie den Text mit `Strg+V` ein; `Esc` bricht die Aufnahme dort nicht ab. Unter GNOME braucht das Symbol im Infobereich die Erweiterung AppIndicator, Ubuntu bringt sie mit.

**Linux und macOS.** Als Tastenkürzel gehen Leertaste, A–Z, Ziffern und F1–F24.

## Ihre Daten

Modelle, Einstellungen, Wörterbuch und die letzten Diktate (`history.txt`, unverschlüsselter Text) liegen neben dem Programm, in dem Ordner, den Sie entpackt haben. Die Ausnahmen:

| Installation | Ordner |
|---|---|
| Linux, `.deb`-Paket | `~/.local/share/Dictaglot` |
| macOS | `~/Library/Application Support/Dictaglot` |
| Windows, wenn der Programmordner schreibgeschützt ist | `%APPDATA%\Dictaglot` |

Die Modelle kommen von [Hugging Face](https://huggingface.co/TelegramMessenger/TinyASR), jede Datei wird mit einer bekannten Prüfsumme verglichen.

## Deinstallation

1. Schalten Sie in den Einstellungen „Beim Anmelden starten“ aus.
2. Beenden Sie das Programm über das Menü im Infobereich.
3. Löschen Sie den Ordner `Dictaglot`. Das ist alles.

Beim `.deb`-Paket (`sudo apt remove dictaglot`) und auf dem Mac („Dictaglot“ im Ordner „Programme“) löschen Sie auch den Datenordner aus der Tabelle oben.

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

Dictaglot: [MIT](LICENSE). Erkennung: [tinyasr](https://github.com/dkaraush/tinyasr), Apache-2.0. Audiodateien: [Symphonia](https://github.com/pdeljanov/Symphonia), MPL-2.0. Die TinyASR-Modelle (Telegram) wurden unter anderem mit YODAS (CC BY 3.0) trainiert.
