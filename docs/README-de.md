<p align="center"><a href="README-id.md">Indonesia</a> | <b>Deutsch</b> | <a href="../README.md">English</a> | <a href="README-es.md">Español</a> | <a href="README-fr.md">Français</a> | <a href="README-it.md">Italiano</a> | <a href="README-nl.md">Nederlands</a> | <a href="README-pl.md">Polski</a> | <a href="README-pt.md">Português</a> | <a href="README-ru.md">Pусский</a> | <a href="README-vi.md">Tiếng Việt</a> | <a href="README-tr.md">Türkçe</a> | <a href="README-he.md">עברית</a> | <a href="README-ar.md">العربية</a> | <a href="README-hi.md">हिन्दी</a> | <a href="README-th.md">ภาษาไทย</a> | <a href="README-ja.md">日本語</a> | <a href="README-zh-CN.md">简体中文</a> | <a href="README-zh-Hant.md">繁體中文</a> | <a href="README-ko.md">한국어</a></p>

<p align="center">
  <img src="../asset/ibisOffice_svg_logo_for_light.svg" alt="ibisOffice" width="480">
</p>

<p align="center">
  <b>Die Büro-Suite der nächsten Generation, mit Rust und der GPU entwickelt, die Ihre Dokumente genau so öffnet, wie Microsoft Office sie anzeigt.</b><br>
  Word (.docx), Excel (.xlsx) und PowerPoint (.pptx) — schnell, genau, überall.
</p>

---

<p align="center">
  <img src="../asset/screenshots.png" alt="Word-, Excel- und PowerPoint-Dokumente, in ibisOffice geöffnet" width="100%">
</p>

## Was ist ibisOffice?

ibisOffice ist eine Büro-Suite zum Anzeigen, Bearbeiten und Speichern von Word-, Excel- und PowerPoint-Dokumenten. Sie ist vollständig in Rust geschrieben und zeichnet alles auf der GPU. Dieselbe Codebasis läuft als Desktop-App unter macOS, Windows und Linux sowie im Webbrowser.

Unser Ziel ist einfach: Ein Dokument, das in Microsoft Office erstellt wurde, soll in ibisOffice genauso aussehen. Zeilenumbrüche, Seitenumbrüche, Tabellenrahmen, sogar Teilstriche in Diagrammen — wir bauen jeden Teil so, dass er dasselbe Ergebnis wie Office liefert.

## Erste Schritte

### Desktop-App herunterladen

<table>
  <tr>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip">
        <img src="../asset/download-windows.svg" alt="Für Windows herunterladen" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip"><code>ibisOffice-0.8.14-Windows.zip</code></a><br>
      <small>Windows 10 / 11 (64-Bit)</small><br>
      <small>ARM64: siehe Link unten</small>
    </td>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip">
        <img src="../asset/download-mac.svg" alt="Für Mac herunterladen" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip"><code>ibisOffice-0.8.14-macOS.zip</code></a><br>
      <small>macOS 11 oder neuer (Apple-Silicon)</small>
    </td>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage">
        <img src="../asset/download-linux.svg" alt="Für Linux herunterladen" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage"><code>ibisOffice-0.8.14-Linux.AppImage</code></a><br>
      <small>Linux x86_64</small>
    </td>
  </tr>
</table>

- **Windows**: `ibisOffice-0.8.14-Windows.zip` herunterladen und entpacken, anschließend `ibisOffice.exe` im Ordner `ibisOffice` starten. Auf einem PC mit Windows on ARM (Snapdragon und andere) verwenden Sie auf die gleiche Weise [`ibisOffice-0.8.14-Windows-arm64.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows-arm64.zip).
- **macOS**: `ibisOffice-0.8.14-macOS.zip` herunterladen und entpacken, anschließend `ibisOffice.app` in den Ordner Programme verschieben.
- **Linux**: `ibisOffice-0.8.14-Linux.AppImage` herunterladen, das Ausführen als Programm erlauben (`chmod +x`) und doppelklicken. Läuft auf gängigen Linux-Desktop-Distributionen (glibc 2.31 oder neuer: Ubuntu, Debian, Fedora, Arch Linux usw.). Es ist keine Installation und kein FUSE nötig.
  Auf NixOS siehe [ibisOffice on NixOS](nixos.md) (auf Englisch).
- **Webversion ausprobieren**: Öffnen Sie den [Playground](https://ibisjp.github.io/ibis-office/) in Ihrem Browser — ohne Installation (Browser mit WebGPU). Öffnen Sie die Beispieldokumente für Word, Excel und PowerPoint und probieren Sie sie sofort aus.
- **Changelog**: Die Versionshinweise und neuesten Änderungen finden Sie in [CHANGELOG.md](../CHANGELOG.md).
- **Video ansehen**: eine Einführung in ibisOffice (YouTube).

  [![Einführungsvideo zu ibisOffice](../asset/video-en.jpg)](https://www.youtube.com/watch?v=nk2BRzMC2vw)

- **Kommandozeilenschnittstelle**: für die Stapelkonvertierung ohne Oberfläche in PDF/PNG, Druckeinstellungen und Leistungsmessungen siehe [Kommandozeilenoptionen](cli-options.md) (auf Englisch).
- **MCP**: steuern Sie ibisOffice aus KI-Werkzeugen wie ChatGPT, Claude Code, Codex, Antigravity und Visual Studio Code. Zur Einrichtung siehe [MCP](mcp.md) (auf Englisch).
- **Webversion einbetten**: legen Sie sie auf Ihrem eigenen Webserver ab und öffnen Sie Dokumente aus Ihrem System, optional mit Schaltflächen „Schließen“ und „Herunterladen“, die Ereignisse an Ihre Seite senden; siehe [Webversion einbetten](web-embedding.md) (auf Englisch).

## Ziele

ibisOffice soll eine Open-Source-Büro-Suite von Weltklasse werden.

- **Geschwindigkeit und Robustheit**: speichersicherer Rust-Code, der große Dokumente schnell öffnet und nicht abstürzt.
- **Sieht aus wie Microsoft Office**: Textpositionen, Zeilenumbrüche, Seitenumbrüche, Tabellen, Diagramme und Formen werden genauso gezeichnet, wie Office sie zeichnet.
- **Dateien bleiben Microsoft-Office-Dateien**: öffnen und speichern, dann in Office wieder öffnen — beim Inhalt und beim Layout geht nichts verloren.
- **Jedes Betriebssystem**: Die Desktop-App funktioniert und sieht unter macOS, Windows und Linux gleich aus.
- **Native Geschwindigkeit im Browser**: mit WebAssembly und WebGPU, ohne Installation.
- **Echtzeit-Zusammenarbeit**: mit der Server-Edition bearbeiten mehrere Personen dasselbe Dokument gleichzeitig.

## Funktionen

### Drei Formate, eine App

- **Dokumente (.docx)**: Absätze und Formatvorlagen, Aufzählungen und Nummerierung, Tabellen, Spalten, vertikaler Text, Ruby und ostasiatische Typografie, Fußnoten und Endnoten, Kopf- und Fußzeilen, Felder (Seitenzahlen, Inhaltsverzeichnisse, Verzeichnisse, Querverweise), Gleichungen (OMML, LaTeX, UnicodeMath), Formen, Bilder, Diagramme, SmartArt, Freihand-Anmerkungen, Änderungsverfolgung und Kommentare, Seriendruck, Inhaltssteuerelemente, Dokumentschutz sowie Formatkonvertierung (.doc, .rtf, .odt, .html, .txt, .pdf).
- **Tabellenkalkulationen (.xlsx)**: über 500 Tabellenfunktionen, dynamische Arrays und Überlauf, `LET` und `LAMBDA`, strukturierte und 3D-Bezüge, bedingte Formatierung (Datenbalken, Farbskalen, Symbolsätze), Zahlenformate (einschließlich japanischer Ären und benutzerdefinierter Formate), Rich Text und Lautschrift (Furigana) in Zellen, AutoFilter, Sortierung nach mehreren Spalten, Tabellen, PivotTables und PivotCharts, Datenschnitte und Zeitachsen, 2D- und 3D-Diagramme sowie Diagramme ab Office 2016 (Wasserfall, Treemap, Sunburst, Histogramm, Pareto, Kastengrafik, Trichter), Sparklines, Formularsteuerelemente, Freihand-Anmerkungen, Datenüberprüfung, Blitzvorschau, Konsolidierung, Teilergebnisse, Was-wäre-wenn-Analyse (Zielwertsuche, Datentabellen, Szenario-Manager, Prognoseblatt, Solver), Power-Query-Datentabellen, Threadkommentare und Notizen, Schutz von Blättern und Arbeitsmappen sowie Formatkonvertierung (.xls, .ods, .csv, .tsv, .txt, .html, .dif, .slk, .pdf).
- **Präsentationen (.pptx)**: Folienmaster, Layouts, Designs und Varianten, benutzerdefinierte Foliengrößen, Abschnitte, Kopf- und Fußzeilen, Vortragsnotizen und Handzettel; Formen (alle 187 voreingestellten Geometrien nach ECMA-376, boolesche Zusammenführungsoperationen, Eckpunktbearbeitung, 3D-Drehung, Facette und Extrusion), WordArt und Texteffekte, Gleichungen, Tabellen, Diagramme, SmartArt, Bilder (auf Form zuschneiden, künstlerische Effekte, Hintergrund entfernen), 3D-Modelle, Video und Audio (kürzen, ein- und ausblenden, Lesezeichen, Untertitel), Freihand-Anmerkungen, Aktionsschaltflächen und Zoomverknüpfungen; Animationen (Eingang, Hervorhebung, Ausgang, Bewegungspfade, Auslöser, schrittweiser Aufbau von Diagrammen/SmartArt), Folienübergänge (einschließlich Morph und Soundeffekte), Bildschirmpräsentationen und Referentenansicht (Doppelbildschirm, Teleprompter, Laser- und Stiftanmerkungen), benutzerdefinierte Shows, Probendurchlauf und Aufnahmevorschau, Kommentare, Präsentationsvergleich, Barrierefreiheitsprüfung, Kennwortverschlüsselung sowie Formatkonvertierung und Export (.ppt, .odp, .ppsx, .potx, .pdf, .png, animiertes .gif).
- **Dateien mit Makros** (.docm, .xlsm, .pptm) lassen sich ebenfalls öffnen und speichern. Unter Windows, macOS und Linux lassen sich die VBA-Makros einer Arbeitsmappe ausführen, bearbeiten und debuggen, nachdem Sie auf **Makros aktivieren** geklickt haben; vorher wird keines ausgeführt. Diese Funktion ist experimentell. Makros in Dokumenten und Präsentationen sowie alle Makros im Browser und auf Smartphones bleiben unverändert erhalten und werden nicht ausgeführt.

### Kompatibilität, gemessen statt geschätzt

Wir prüfen die visuelle Kompatibilität durch Messung. Für jede Funktion erstellen wir Testdokumente und vergleichen Pixel für Pixel das PDF, das echtes Word, Excel und PowerPoint erzeugen, mit dem, was ibisOffice zeichnet. Von ibisOffice gespeicherte Dateien werden darauf geprüft, dass sie sich in Office ohne Reparatur öffnen lassen.

### Eine schnelle Oberfläche, auf der GPU gezeichnet

Die Oberfläche wird auf der GPU gezeichnet (Metal unter macOS, DirectX unter Windows, Vulkan unter Linux, WebGPU im Browser), daher laufen Scrollen, Zoomen und Blattwechsel flüssig. Die Benutzeroberfläche basiert auf GPUI, dem UI-Framework, das für den leistungsstarken Zed-Editor entwickelt wurde.

### Desktop und Browser

Derselbe Rust-Code läuft als native App und, als WebAssembly, im Browser.

## Stärken

- **Eine neue, von Grund auf in Rust geschriebene Implementierung**: kein Altcode aus älteren Büro-Suiten. Speichersicher, parallel und schnell.
- **Rendering-Kompatibilität durch Prozess gesichert**: mehr als 70.000 Tests vergleichen die Ausgabe von ibisOffice fortlaufend mit der von Office, Pixel für Pixel.
- **Jede Bearbeitung ist ein „Befehl“**: jede Änderung läuft über einen Befehl, der nur IDs und endgültige Werte enthält. Er ist die Einheit für Rückgängig und Wiederholen und zugleich die Einheit, die bei der gemeinsamen Bearbeitung mit dem Server ausgetauscht wird.
- **Dem Standard treu**: Dateien werden nach dem internationalen Standard für Office Open XML (ECMA-376 / ISO/IEC 29500 / JIS X 4191) gelesen und geschrieben. Eingebaute Definitionen wie Formkonturen verwenden die offiziellen ECMA-376-Daten, die Ecma veröffentlicht, unverändert.
- **KI-nativ mit MCP**: `ibisOffice --mcp` (unter Windows `ibisOffice-mcp.exe`) startet ibisOffice als MCP-Server (Model Context Protocol) (siehe [ibisOffice aus einem KI-Assistenten verwenden](mcp.md), auf Englisch). Ein KI-Assistent wie Claude kann Word-, Excel- und PowerPoint-Dateien öffnen, deren Text, Zellen, Tabellen und Folien lesen und bearbeiten, Bearbeitungen rückgängig machen sowie speichern oder exportieren. Nur die von Ihnen freigegebenen Ordner sind erreichbar.
- **Nur für die kommerzielle Nutzung unbedenkliche Komponenten**: Jede Bibliothek, die wir verwenden, steht unter einer Lizenz, die kommerzielle Nutzung erlaubt, etwa Apache-2.0, MIT oder BSD. Es werden keine Copyleft-Bibliotheken verwendet (wird bei jeder Änderung mit `cargo deny` geprüft).

## Motivation

Wir betreiben ibisStorage, einen Dateispeicher- und Freigabedienst wie Google Drive. Er muss Office-Dateien online anzeigen und bearbeiten können — schnell, genau und ohne den Server zu belasten. Deshalb entwickeln wir ibisOffice.

## Geschwindigkeit

Kleiner ist schneller. Die Werte in Klammern zeigen, wie oft länger jedes Produkt als ibisOffice gebraucht hat.

### Vom Öffnen einer Datei bis zur ersten Anzeige

Bei bereits laufender App die Zeit von der Öffnen-Anweisung, bis die erste Seite (bei pptx die erste Folie, bei xlsx der erste Bildschirm des ersten Blatts) vollständig angezeigt wird.

<p align="center">
  <img src="../asset/benchmark-open-en.svg" alt="Opening Speed Benchmark: ibisOffice vs Microsoft Office, LibreOffice, ONLYOFFICE" width="100%">
</p>

| Datei | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| Präsentation (.pptx)<br>31 Folien, 35,9 MB | **0,59 s** | 2,16 s (3,7×) | 4,40 s (7,5×) | 4,75 s (8,1×) |
| Dokument (.docx)<br>140–154 Seiten auf Englisch, 0,12 MB | **0,45 s** | 1,11 s (2,5×) | 1,70 s (3,8×) | 3,15 s (7,0×) |
| Tabellenkalkulation (.xlsx)<br>22 Blätter, 29 Diagramme, 589.000 Formeln, 13,7 MB | **0,52 s** | 14,07 s (27,0×) | 6,82 s (13,1×) | 9,36 s (17,9×) |

Wir haben das App-Fenster aufgezeichnet (bis zu 60 Bilder pro Sekunde) und aus dem Video die Zeit von der Öffnen-Anforderung bis zum Moment gemessen, in dem sich der Bildschirm nicht mehr ändert. Das letzte Bild wurde von Hand geprüft.

### CSV mit 1.000.000 Zeilen: Zeit bis zur ersten Anzeige

Bei bereits laufender App die Zeit von der Öffnen-Anweisung für eine CSV-Datei mit 1.000.000 Zeilen, bis der erste Bildschirm angezeigt wird und sich zum Betrachten, Scrollen und Zoomen nutzen lässt.

<p align="center">
  <img src="../asset/benchmark-csv-en.svg" alt="1,000,000-Row CSV First View Speed Benchmark: ibisOffice vs Microsoft Excel, LibreOffice, ONLYOFFICE" width="100%">
</p>

| Datei | ibisOffice | LibreOffice | Microsoft Excel | ONLYOFFICE |
|---|---:|---:|---:|---:|
| Große CSV (.csv)<br>1.048.576 Zeilen, 20 Spalten, 116 MB<br>*(Zeit bis zur ersten Anzeige)* | **0,78 s** | 11,30 s (14,5×) | 19,04 s (24,4×) | 137,3 s* (176,0×) |

\* ONLYOFFICE konnte die Datei mit 1.000.000 Zeilen nicht öffnen (nach 5 Minuten abgebrochen); der Wert ist geschätzt als das 3,3-Fache seiner Ladezeit für 300.000 Zeilen (41,60 s).

### Umwandlung in PDF

Die Zeit von Beginn einer Konvertierung über die Kommandozeile, bis das PDF vollständig geschrieben ist.

<p align="center">
  <img src="../asset/benchmark-pdf-en.svg" alt="PDF Export Speed Benchmark: ibisOffice vs Microsoft Office, LibreOffice, ONLYOFFICE" width="100%">
</p>

| Datei | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| Präsentation (.pptx)<br>31 Folien, 35,9 MB | **1,42 s** | 8,40 s (5,9×) | 32,26 s (22,8×) | 5,87 s (4,1×) |
| Dokument (.docx)<br>140–154 Seiten auf Englisch, 0,12 MB | **0,69 s** | 12,49 s (18,1×) | 3,45 s (5,0×) | 4,19 s (6,1×) |
| Tabellenkalkulation (.xlsx)<br>22 Blätter, 29 Diagramme, 589.000 Formeln, 13,7 MB | **7,26 s** | 42,94 s (5,9×) | 19,46 s (2,7×) | 24,89 s (3,4×) |

Konvertierungsmethoden: ibisOffice mit `ibisOffice --export pdf`; Microsoft Office: über AppleScript geöffnet und als PDF gespeichert; LibreOffice mit `soffice --headless --convert-to pdf`; ONLYOFFICE: mit dem in der App enthaltenen Konverter x2t.

### Testbedingungen

- Umgebung: Apple M2 Pro, 16 GB Arbeitsspeicher, macOS 26.5.1. Versionen: ibisOffice 0.1.0 (Entwicklungsversion), Microsoft Office 16.113.2, LibreOffice 26.8.0.3, ONLYOFFICE 9.4.0. Gemessen am 29. und 30. September 2026.
- Jeder Wert ist das Ergebnis eines einzelnen Durchlaufs. Jeder Durchlauf begann, nachdem alle Prozesse der App beendet waren.
- Die Dateien stammen aus fiktiven Daten und aus einem öffentlichen Dokument, dessen Metadaten entfernt wurden, und sind in `test/benchmark/` veröffentlicht.

## Anwendungsfälle

### Desktop-App (macOS, Windows, Linux)

- **Ihre tägliche Büro-Software**: Erstellen und bearbeiten Sie Word-, Excel- und PowerPoint-Dokumente und speichern Sie sie in denselben Formaten wie Office.
- **Erhaltene Dokumente sofort prüfen**: Öffnen Sie Dateien aus E-Mails oder Chats ohne Wartezeit und lesen Sie sie genau so, wie sie in Office erstellt wurden. Große Arbeitsmappen und lange Präsentationen öffnen sich ebenfalls schnell.
- **Export nach PDF und Bilder**: Exportieren Sie ohne geöffnetes Fenster über die Kommandozeile nach PDF oder PNG — bereit für Stapelkonvertierung und automatische Verarbeitung auf Servern.

### Webedition (WebAssembly + WebGPU)

- **Ohne Installation nutzen**: Öffnen Sie sie einfach im Browser, um Dokumente mit derselben Oberfläche und derselben Darstellung wie die Desktop-App anzuzeigen und zu bearbeiten. Funktioniert auf PCs, auf denen keine Software installiert werden darf, und auf gemeinsam genutzten Rechnern.
- **Dokumentanzeige und -bearbeitung in Websysteme einbauen**: In Geschäftssystemen, SaaS-Produkten und Portalen lassen sich angehängte Word-, Excel- und PowerPoint-Dokumente direkt anzeigen und bearbeiten, und sie sehen genauso aus wie in Office.
- **Dokumente verarbeiten, ohne sie an einen Server zu senden**: Darstellung und Bearbeitung finden im Browser statt. Beim Öffnen einer lokalen Datei wird ihr Inhalt daher an keinen externen Server übertragen.

## ibisOffice in Ihr Websystem einbinden

Der schnellste Weg führt über npm. Ein Befehl fügt die Browserversion zu Ihrem Projekt hinzu:

```sh
npm install @ibisjp/ibis-office
```

Das Paket [`@ibisjp/ibis-office`](https://www.npmjs.com/package/@ibisjp/ibis-office) enthält den Editor und den Loader, den Ihre Seite importiert. `npx ibis-office-copy public/ibisoffice` kopiert den Editor in den Ordner, den Ihr Server ausliefert, und `npm update` übernimmt die nächste Version. Ohne npm verwenden Sie das Archiv unten.

Die Browserversion besteht aus statischen Dateien. Laden Sie [`ibisOffice-0.8.14-Web.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip) (die Browserversion von [v0.8.14](https://github.com/ibisjp/ibis-office/releases/tag/v0.8.14)) herunter, prüfen Sie es mit [seiner SHA-256-Prüfsumme](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip.sha256) und legen Sie es auf Ihrem eigenen Webserver ab. Ihre Seite lädt es in einem `iframe` und übergibt ibisOffice einige Funktionen (Dateien auflisten, öffnen und speichern). Ihr System behält die Dateien, die Anmeldung und die Berechtigungen, und der Editor läuft im Browser des Besuchers.

[Webversion einbetten](web-embedding.md) (auf Englisch) beschreibt den Download und die Prüfung, die minimale Einrichtung (wohin die Dateien kommen, Servereinstellungen, die kleinste Seite, die ein Dokument öffnet) sowie alle Optionen, Funktionen und Ereignisse.

## Erstellen

```bash
git clone --recurse-submodules https://github.com/ibisjp/ibis-office.git
cd ibis-office
cargo build --release
```

- Unter Windows bauen Sie mit `cargo build --release -p ibis-office-app` (der gesamte Workspace enthält ein Crate, das nur unter Linux läuft); die App ist `target\release\ibisOffice.exe`.
- Unter macOS erstellt `scripts/bundle-macos.sh --release` die App unter `target/release/ibisOffice.app`.
- Unter Linux erstellt `scripts/bundle-linux.sh --release` ein AppImage unter `target/dist/ibisOffice-<version>-Linux.AppImage`, und `scripts/bundle-flatpak.sh --release` ein Flatpak-Paket unter `target/dist/ibisOffice-<version>-Linux-<arch>.flatpak` (benötigt `flatpak-builder`).
- Für die Browserversion bauen Sie mit `scripts/build-web.sh --release` und stellen `www/` bereit (Browser mit WebGPU: Chrome, Edge, Safari 26 oder neuer).

## Implementierte Funktionen

ibisOffice implementiert einen umfassenden Funktionsumfang für Word- (.docx), Excel- (.xlsx) und PowerPoint-Dokumente (.pptx), streng konform zur Spezifikation ECMA-376.

Die vollständige Liste der implementierten Funktionen für alle drei Formate (über 1.800 Einträge) finden Sie hier:

<p align="center">
  <b><a href="implemented-feature.md">Implemented Features</a></b>
</p>

## Lizenz

ibisOffice ist **unter AGPL-3.0-only und einer kommerziellen Lizenz doppelt lizenziert**.

- **AGPL-3.0**: kostenlos nutzbar, veränderbar und als Open Source weitergebbar. Wenn Sie eine veränderte Version als Dienst über ein Netzwerk anbieten, müssen Sie ihren Quelltext ebenfalls unter AGPL-3.0 veröffentlichen. Siehe [LICENSE](../LICENSE).
- **Kommerzielle Lizenz**: Wenn Sie ibisOffice in ein Produkt oder einen Dienst einbauen, der die Bedingungen der AGPL-3.0 (Veröffentlichung des Quelltexts) nicht erfüllen kann, verwenden Sie bitte die kommerzielle Lizenz. Siehe [COMMERCIAL-LICENSE.md](../COMMERCIAL-LICENSE.md).

Alle Urheberrechte an ibisOffice liegen bei der ibis inc., und nur dadurch kann es unter beiden Lizenzen angeboten werden.

Die von uns verwendeten Komponenten und die Hinweise, die ihre Lizenzen verlangen, sind in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) aufgeführt (für jeden Build: [www/license.md](../www/license.md), [crates/ibis-office-app/macos/license.md](../crates/ibis-office-app/macos/license.md), [crates/ibis-office-app/linux/license.md](../crates/ibis-office-app/linux/license.md)). Unsere geänderten Forks von GPUI (Apache-2.0) werden als [gpui-pre](https://github.com/ibisjp/gpui-pre), [gpui-pre-macos](https://github.com/ibisjp/gpui-pre-macos), [gpui-pre-windows](https://github.com/ibisjp/gpui-pre-windows), [gpui-pre-linux](https://github.com/ibisjp/gpui-pre-linux), [gpui-pre-wgpu](https://github.com/ibisjp/gpui-pre-wgpu) und [gpui-pre-web](https://github.com/ibisjp/gpui-pre-web) veröffentlicht.

## Mitwirken

Fehlerberichte, Wünsche und Verbesserungsvorschläge sind in den Issues willkommen (derzeit nehmen wir keine Pull Requests an). Bei einem Issue mit Code ermöglicht uns eine einzeilige Antwort auf unser [CLA](CLA.md), ihn zu verwenden; siehe [CONTRIBUTING.md](CONTRIBUTING.md) (auf Englisch). Bitte melden Sie Sicherheitsprobleme über die Wege in [SECURITY.md](SECURITY.md) und nicht in den Issues.

## Marken

Microsoft, Microsoft Office, Microsoft 365, Word, Excel und PowerPoint sind eingetragene Marken oder Marken der Microsoft Corporation in den Vereinigten Staaten und anderen Ländern. LibreOffice ist eine eingetragene Marke oder Marke der The Document Foundation, ONLYOFFICE eine solche der Ascensio System SIA. Alle anderen Firmen- und Produktnamen sind eingetragene Marken oder Marken ihrer jeweiligen Inhaber. ibisOffice ist mit keinem dieser Unternehmen verbunden und wird von keinem von ihnen unterstützt oder gesponsert.

Der Name und das Logo von ibisOffice sind Marken der ibis inc. Wie Sie sie verwenden dürfen, steht in [TRADEMARK.md](TRADEMARK.md) (auf Englisch). Alles, was auf ibisOffice basiert, muss „Powered by ibisOffice“ anzeigen.

---

© ibis inc.
