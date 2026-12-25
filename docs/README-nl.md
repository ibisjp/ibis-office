<p align="center"><a href="README-id.md">Indonesia</a> | <a href="README-de.md">Deutsch</a> | <a href="../README.md">English</a> | <a href="README-es.md">Español</a> | <a href="README-fr.md">Français</a> | <a href="README-it.md">Italiano</a> | <b>Nederlands</b> | <a href="README-pl.md">Polski</a> | <a href="README-pt.md">Português</a> | <a href="README-ru.md">Pусский</a> | <a href="README-vi.md">Tiếng Việt</a> | <a href="README-tr.md">Türkçe</a> | <a href="README-he.md">עברית</a> | <a href="README-ar.md">العربية</a> | <a href="README-hi.md">हिन्दी</a> | <a href="README-th.md">ภาษาไทย</a> | <a href="README-ja.md">日本語</a> | <a href="README-zh-CN.md">简体中文</a> | <a href="README-zh-Hant.md">繁體中文</a> | <a href="README-ko.md">한국어</a></p>

<p align="center">
  <img src="../asset/ibisOffice_svg_logo_for_light.svg" alt="ibisOffice" width="480">
</p>

<p align="center">
  <b>De kantoorsuite van de volgende generatie, gebouwd met Rust en de GPU, die uw documenten precies opent zoals Microsoft Office ze toont.</b><br>
  Word (.docx), Excel (.xlsx) en PowerPoint (.pptx) — snel, nauwkeurig, overal.
</p>

---

<p align="center">
  <img src="../asset/screenshots.png" alt="Word-, Excel- en PowerPoint-documenten geopend in ibisOffice" width="100%">
</p>

## Wat is ibisOffice?

ibisOffice is een kantoorsuite voor het bekijken, bewerken en opslaan van Word-, Excel- en PowerPoint-documenten. De suite is volledig in Rust geschreven en tekent alles op de GPU. Dezelfde codebase draait als desktopapp op macOS, Windows en Linux, en in de webbrowser.

Ons doel is eenvoudig: een document dat in Microsoft Office is gemaakt, moet er in ibisOffice hetzelfde uitzien wanneer u het opent. Regeleinden, paginawisselingen, tabelranden, zelfs de schaalstreepjes van grafieken — we bouwen elk onderdeel zo dat het hetzelfde resultaat geeft als Office.

## Aan de slag

### De desktopapp downloaden

<table>
  <tr>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip">
        <img src="../asset/download-windows.svg" alt="Downloaden voor Windows" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip"><code>ibisOffice-0.8.14-Windows.zip</code></a><br>
      <small>Windows 10 / 11 (64-bit)</small><br>
      <small>ARM64: zie de link hieronder</small>
    </td>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip">
        <img src="../asset/download-mac.svg" alt="Downloaden voor Mac" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip"><code>ibisOffice-0.8.14-macOS.zip</code></a><br>
      <small>macOS 11 of later (Apple-chip)</small>
    </td>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage">
        <img src="../asset/download-linux.svg" alt="Downloaden voor Linux" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage"><code>ibisOffice-0.8.14-Linux.AppImage</code></a><br>
      <small>Linux x86_64</small>
    </td>
  </tr>
</table>

- **Windows**: download `ibisOffice-0.8.14-Windows.zip`, pak het uit en start vervolgens `ibisOffice.exe` in de map `ibisOffice`. Op een Windows on ARM-pc (Snapdragon en andere) gebruikt u op dezelfde manier [`ibisOffice-0.8.14-Windows-arm64.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows-arm64.zip).
- **macOS**: download `ibisOffice-0.8.14-macOS.zip`, pak het uit en verplaats `ibisOffice.app` naar uw map Programma's.
- **Linux**: download `ibisOffice-0.8.14-Linux.AppImage`, sta toe dat het als programma wordt uitgevoerd (`chmod +x`) en dubbelklik erop. Werkt op de belangrijkste Linux-desktopdistributies (glibc 2.31 of later: Ubuntu, Debian, Fedora, Arch Linux, enz.). Er is geen installatie en geen FUSE nodig.
  Op NixOS: zie [ibisOffice on NixOS](nixos.md) (alleen Engels).
- **Probeer de webversie**: open de [playground](https://ibisjp.github.io/ibis-office/) in uw browser — zonder installatie (een browser met WebGPU). Open de voorbeelddocumenten van Word, Excel en PowerPoint en probeer ze meteen uit.
- **Wijzigingslogboek**: zie [CHANGELOG.md](../CHANGELOG.md) voor releaseopmerkingen en recente updates.
- **Bekijk de video**: een introductie van ibisOffice (YouTube).

  [![Introductievideo van ibisOffice](../asset/video-en.jpg)](https://www.youtube.com/watch?v=nk2BRzMC2vw)

- **Opdrachtregelinterface**: voor batchconversie naar PDF/PNG zonder venster, afdrukinstellingen en prestatiemetingen, zie [Opties van de opdrachtregel](cli-options.md) (alleen Engels).
- **MCP**: bedien ibisOffice vanuit AI-tools zoals ChatGPT, Claude Code, Codex, Antigravity en Visual Studio Code. Voor de installatie, zie [MCP](mcp.md) (alleen Engels).
- **De webversie insluiten**: plaats die op uw eigen webserver en open documenten uit uw systeem, met optionele knoppen Sluiten en Downloaden die een gebeurtenis naar uw pagina sturen; zie [De webversie insluiten](web-embedding.md) (alleen Engels).

## Doelen

ibisOffice wil een kantoorsuite van wereldklasse op open-sourcebasis worden.

- **Snelheid en robuustheid**: geheugenveilige Rust-code die grote documenten snel opent en niet vastloopt.
- **Ziet er hetzelfde uit als Microsoft Office**: tekstposities, regeleinden, paginawisselingen, tabellen, grafieken en vormen worden getekend zoals Office ze tekent.
- **Bestanden blijven Microsoft Office-bestanden**: open en sla op, en open daarna opnieuw in Office — er gaat niets verloren in de inhoud of de opmaak.
- **Elk besturingssysteem**: de desktopapp werkt op macOS, Windows en Linux en ziet er overal hetzelfde uit.
- **Native snelheid in de browser**: met WebAssembly en WebGPU, zonder installatie.
- **Samenwerken in realtime**: met de serverversie bewerken meerdere personen tegelijk hetzelfde document.

## Functies

### Drie formaten, één app

- **Documenten (.docx)**: alinea's en stijlen, opsommingstekens en nummering, tabellen, kolommen, verticale tekst, ruby en Oost-Aziatische typografie, voetnoten en eindnoten, koptekst en voettekst, velden (paginanummers, inhoudsopgaven, registers, kruisverwijzingen), vergelijkingen (OMML, LaTeX, UnicodeMath), vormen, afbeeldingen, grafieken, SmartArt, inktannotaties, wijzigingen bijhouden en opmerkingen, afdrukvoegen, inhoudsbesturingselementen, documentbeveiliging en formaatconversie (.doc, .rtf, .odt, .html, .txt, .pdf).
- **Spreadsheets (.xlsx)**: meer dan 500 werkbladfuncties, dynamische matrices en overloop, `LET` en `LAMBDA`, gestructureerde en 3D-verwijzingen, voorwaardelijke opmaak (databalken, kleurschalen, pictogramsets), getalnotaties (inclusief Japanse tijdperken en eigen notaties), opgemaakte tekst en fonetische aanduidingen (furigana) in cellen, AutoFilter, sorteren op meerdere kolommen, tabellen, draaitabellen en draaigrafieken, slicers en tijdlijnen, 2D- en 3D-grafieken en grafieken uit Office 2016 en later (Waterfall, Treemap, Sunburst, Histogram, Pareto, Box & Whisker, Funnel), sparklines, formulierbesturingselementen, inktannotaties, gegevensvalidatie, Snel invullen, consolideren, subtotalen, Wat-als-analyse (Doelzoeken, Gegevenstabellen, Scenariobeheer, Prognoseblad, Solver), gegevenstabellen van Power Query, draadsgewijze opmerkingen en notities, beveiliging van werkblad en werkmap, en formaatconversie (.xls, .ods, .csv, .tsv, .txt, .html, .dif, .slk, .pdf).
- **Presentaties (.pptx)**: diamasters, indelingen, thema's en varianten, aangepaste diagrootten, secties, koptekst en voettekst, sprekersnotities en handouts; vormen (alle 187 vooraf gedefinieerde ECMA-376-geometrieën, samenvoegbewerkingen, bewerken van hoekpunten, 3D-rotatie, facetten en extrusie), WordArt en teksteffecten, vergelijkingen, tabellen, grafieken, SmartArt, afbeeldingen (bijsnijden tot vorm, artistieke effecten, achtergrond verwijderen), 3D-modellen, video en audio (bijknippen, in- en uitfaden, bladwijzers, ondertitels), inktannotaties, actieknoppen en zoomlinks; animaties (invliegen, nadruk, uitvliegen, bewegingspaden, triggers, opbouwstappen voor grafieken en SmartArt), diaovergangen (inclusief Morph en geluidseffecten), diavoorstellingen en Presentatieweergave (dubbel scherm, autocue, laser- en pennenannotaties), aangepaste voorstellingen, oefenen en een opnamevoorbeeld, opmerkingen, vergelijking van presentaties, controle op toegankelijkheid, wachtwoordversleuteling en formaatconversie/export (.ppt, .odp, .ppsx, .potx, .pdf, .png, geanimeerde .gif).
- **Bestanden met macro's** (.docm, .xlsm, .pptm) worden ook geopend en opgeslagen. In Windows, macOS en Linux kunt u de VBA-macro's van een werkmap uitvoeren, bewerken en debuggen nadat u op **Macro's inschakelen** hebt geklikt; daarvoor wordt er geen uitgevoerd. Deze functie is experimenteel. Macro's in documenten en presentaties, en alle macro's in de browser en op telefoons, blijven zoals ze zijn en worden niet uitgevoerd.

### Compatibiliteit, gemeten — niet op het oog beoordeeld

We controleren de visuele compatibiliteit door te meten. Voor elke functie maken we testdocumenten en vergelijken we pixel voor pixel de PDF die echt Word, Excel en PowerPoint maken met wat ibisOffice tekent. Bestanden die ibisOffice opslaat, worden gecontroleerd op openen in Office zonder reparatie.

### Een snel scherm, getekend op de GPU

Het scherm wordt getekend op de GPU (Metal op macOS, DirectX op Windows, Vulkan op Linux, WebGPU in de browser), zodat scrollen, zoomen en wisselen tussen werkbladen soepel verloopt. De gebruikersinterface is gebouwd met GPUI, het UI-framework dat is gemaakt voor de hoogwaardige Zed-editor.

### Desktop en browser

Dezelfde Rust-code draait als native app en, als WebAssembly, in de browser.

## Sterke punten

- **Een nieuwe implementatie, helemaal opnieuw in Rust geschreven**: geen legacy-code van oudere kantoorsuites. Geheugenveilig, parallel en snel.
- **Renderingcompatibiliteit, door het proces gegarandeerd**: meer dan 70.000 tests vergelijken voortdurend de uitvoer van ibisOffice met die van Office, pixel voor pixel.
- **Elke bewerking is een "opdracht"**: elke wijziging gaat via een opdracht die alleen ID's en eindwaarden bevat. Dat is de eenheid voor ongedaan maken en opnieuw doen, en ook de eenheid die bij samen bewerken met de server wordt uitgewisseld.
- **Trouw aan de standaard**: bestanden worden gelezen en geschreven volgens de internationale standaard voor Office Open XML (ECMA-376 / ISO/IEC 29500 / JIS X 4191). Ingebouwde definities, zoals vormomtrekken, gebruiken de officiële ECMA-376-gegevens die Ecma verspreidt, ongewijzigd.
- **AI-native, met MCP**: `ibisOffice --mcp` (op Windows `ibisOffice-mcp.exe`) start ibisOffice als MCP-server (Model Context Protocol) (zie [ibisOffice gebruiken vanuit een AI-assistent](mcp.md), alleen Engels). Een AI-assistent zoals Claude kan Word-, Excel- en PowerPoint-bestanden openen, de tekst, cellen, tabellen en dia's lezen en bewerken, bewerkingen ongedaan maken en ze opslaan of exporteren. Alleen de mappen die u toestaat, zijn bereikbaar.
- **Alleen componenten die veilig commercieel zijn te gebruiken**: alle bibliotheken waarvan we afhankelijk zijn, vallen onder een licentie die commercieel gebruik toestaat, zoals Apache-2.0, MIT of BSD. Er worden geen copyleft-bibliotheken gebruikt (bij elke wijziging gecontroleerd met `cargo deny`).

## Motivatie

We bieden ibisStorage, een dienst voor bestandsopslag en delen zoals Google Drive. Die moet Office-bestanden online kunnen voorvertonen en bewerken — snel, nauwkeurig en zonder de server te belasten. Daarom bouwen we ibisOffice.

## Snelheid

Kleiner is sneller. De cijfers tussen haakjes geven aan hoe vaak langer elk product over de taak deed dan ibisOffice.

### Van het openen van een bestand tot het eerste scherm

Met de app al actief: de tijd vanaf het moment dat u opdracht geeft het bestand te openen tot de eerste pagina (de eerste dia voor pptx, het eerste scherm van het eerste werkblad voor xlsx) volledig is getoond.

<p align="center">
  <img src="../asset/benchmark-open-en.svg" alt="Opening Speed Benchmark: ibisOffice vs Microsoft Office, LibreOffice, ONLYOFFICE" width="100%">
</p>

| Bestand | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| Presentatie (.pptx)<br>31 dia's, 35.9 MB | **0.59 s** | 2.16 s (3.7×) | 4.40 s (7.5×) | 4.75 s (8.1×) |
| Document (.docx)<br>140–154 pagina's in het Engels, 0.12 MB | **0.45 s** | 1.11 s (2.5×) | 1.70 s (3.8×) | 3.15 s (7.0×) |
| Spreadsheet (.xlsx)<br>22 werkbladen, 29 grafieken, 589.000 formules, 13.7 MB | **0.52 s** | 14.07 s (27.0×) | 6.82 s (13.1×) | 9.36 s (17.9×) |

We hebben het venster van de app opgenomen (tot 60 beelden per seconde) en uit de video gemeten hoelang het duurde vanaf het openingsverzoek tot het scherm niet meer veranderde. Het laatste beeld is met het oog gecontroleerd.

### CSV met 1.000.000 rijen: tijd tot de eerste weergave

Met de app al actief: de tijd vanaf het moment dat u opdracht geeft een CSV-bestand met 1.000.000 rijen te openen tot het eerste scherm is getoond en u kunt bekijken, scrollen en zoomen.

<p align="center">
  <img src="../asset/benchmark-csv-en.svg" alt="1,000,000-Row CSV First View Speed Benchmark: ibisOffice vs Microsoft Excel, LibreOffice, ONLYOFFICE" width="100%">
</p>

| Bestand | ibisOffice | LibreOffice | Microsoft Excel | ONLYOFFICE |
|---|---:|---:|---:|---:|
| Groot CSV-bestand (.csv)<br>1.048.576 rijen, 20 kolommen, 116 MB<br>*(Tijd tot de eerste weergave)* | **0.78 s** | 11.30 s (14.5×) | 19.04 s (24.4×) | 137.3 s* (176.0×) |

\* ONLYOFFICE kon het bestand met 1.000.000 rijen niet openen (na 5 minuten time-out); geschat op 3,3 keer de laadtijd van 300.000 rijen (41.60 s).

### Converteren naar PDF

De tijd vanaf het starten van een conversie op de opdrachtregel tot de PDF volledig is geschreven.

<p align="center">
  <img src="../asset/benchmark-pdf-en.svg" alt="PDF Export Speed Benchmark: ibisOffice vs Microsoft Office, LibreOffice, ONLYOFFICE" width="100%">
</p>

| Bestand | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| Presentatie (.pptx)<br>31 dia's, 35.9 MB | **1.42 s** | 8.40 s (5.9×) | 32.26 s (22.8×) | 5.87 s (4.1×) |
| Document (.docx)<br>140–154 pagina's in het Engels, 0.12 MB | **0.69 s** | 12.49 s (18.1×) | 3.45 s (5.0×) | 4.19 s (6.1×) |
| Spreadsheet (.xlsx)<br>22 werkbladen, 29 grafieken, 589.000 formules, 13.7 MB | **7.26 s** | 42.94 s (5.9×) | 19.46 s (2.7×) | 24.89 s (3.4×) |

Conversiemethoden: ibisOffice `ibisOffice --export pdf`; Microsoft Office: geopend en als PDF opgeslagen via AppleScript; LibreOffice `soffice --headless --convert-to pdf`; ONLYOFFICE: de x2t-converter die bij de app is meegeleverd.

### Testomstandigheden

- Omgeving: Apple M2 Pro, 16 GB geheugen, macOS 26.5.1. Versies: ibisOffice 0.1.0 (ontwikkelbuild), Microsoft Office 16.113.2, LibreOffice 26.8.0.3, ONLYOFFICE 9.4.0. Gemeten op 29 en 30 september 2026.
- Elk cijfer is een enkele run. Elke run begon met alle processen van de app afgesloten.
- De bestanden zijn gemaakt van fictieve gegevens en van een openbaar document waarvan de metadata is verwijderd, en worden gepubliceerd in `test/benchmark/`.

## Gebruiksscenario's

### Desktopapp (macOS, Windows, Linux)

- **Uw dagelijkse kantoorsoftware**: maak en bewerk Word-, Excel- en PowerPoint-documenten en sla ze op in dezelfde formaten als Office.
- **Ontvangen documenten direct controleren**: open bestanden uit e-mail of chat zonder te wachten en lees ze precies zoals ze in Office zijn gemaakt. Grote werkmappen en lange presentaties openen ook snel.
- **Exporteren naar PDF en afbeeldingen**: exporteer vanaf de opdrachtregel naar PDF of PNG zonder een venster te openen — geschikt voor batchconversie en geautomatiseerde verwerking op servers.

### Webeditie (WebAssembly + WebGPU)

- **Gebruik zonder iets te installeren**: open het gewoon in de browser om documenten te bekijken en te bewerken, met hetzelfde scherm en dezelfde weergave als de desktopapp. Werkt op pc's waarop u geen software kunt installeren en op gedeelde computers.
- **Documentweergave en -bewerking in webssystemen bouwen**: binnen bedrijfssystemen, SaaS-producten en portalen kunt u bijgevoegde Word-, Excel- en PowerPoint-documenten ter plekke bekijken en bewerken, precies zoals ze er in Office uitzien.
- **Documenten verwerken zonder ze naar een server te sturen**: weergave en bewerking gebeuren in de browser, dus wanneer u een lokaal bestand opent, wordt de inhoud niet naar een externe server gestuurd.

## ibisOffice toevoegen aan uw webomgeving

De snelste manier is via npm. Met één commando zet u de browserversie in uw project:

```sh
npm install @ibisjp/ibis-office
```

Het pakket [`@ibisjp/ibis-office`](https://www.npmjs.com/package/@ibisjp/ibis-office) bevat de editor en de loader die uw pagina importeert. Met `npx ibis-office-copy public/ibisoffice` kopieert u de editor naar de map die uw server serveert, en met `npm update` haalt u de volgende release binnen. Zonder npm gebruikt u het archief hieronder.

De browserversie is een set statische bestanden. Download [`ibisOffice-0.8.14-Web.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip) (de browserversie van [v0.8.14](https://github.com/ibisjp/ibis-office/releases/tag/v0.8.14)), controleer het met [de SHA-256](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip.sha256) en zet het op uw eigen webserver. Uw pagina laadt het in een `iframe` en geeft ibisOffice een paar functies (bestanden weergeven, openen en opslaan); uw systeem beheert de bestanden, de aanmelding en de rechten, en de editor draait in de browser van de bezoeker.

[De webversie insluiten](web-embedding.md) (alleen Engels) bevat het downloaden en controleren, de minimale opzet (waar de bestanden komen, de serverinstellingen, de kleinste pagina die een document opent) en alle opties, functies en gebeurtenissen.

## Bouwen

```bash
git clone --recurse-submodules https://github.com/ibisjp/ibis-office.git
cd ibis-office
cargo build --release
```

- Bouw op Windows met `cargo build --release -p ibis-office-app` (de hele werkruimte bevat een crate die alleen voor Linux is); de app is `target\release\ibisOffice.exe`.
- Op macOS bouwt `scripts/bundle-macos.sh --release` de app in `target/release/ibisOffice.app`.
- Op Linux bouwt `scripts/bundle-linux.sh --release` een AppImage in `target/dist/ibisOffice-<version>-Linux.AppImage`, en `scripts/bundle-flatpak.sh --release` een Flatpak-pakket in `target/dist/ibisOffice-<version>-Linux-<arch>.flatpak` (vereist `flatpak-builder`).
- Voor de webeditie bouwt u met `scripts/build-web.sh --release` en serveert u `www/` (browsers met WebGPU: Chrome, Edge, Safari 26 of later).

## Geïmplementeerde functies

ibisOffice implementeert een uitgebreide set functies voor Word- (.docx), Excel- (.xlsx) en PowerPoint- (.pptx) documenten, strikt conform de ECMA-376-specificatie.

Voor de volledige lijst van geïmplementeerde functies voor alle drie de formaten (meer dan 1.800 onderdelen), zie:

<p align="center">
  <b><a href="implemented-feature.md">Implemented Features</a></b>
</p>

## Licentie

ibisOffice is **dubbel gelicentieerd onder AGPL-3.0-only en een commerciële licentie**.

- **AGPL-3.0**: gratis te gebruiken, aan te passen en te verspreiden als open source. Als u een gewijzigde versie als dienst over een netwerk aanbiedt, moet u de broncode ook onder AGPL-3.0 publiceren. Zie [LICENSE](../LICENSE).
- **Commerciële licentie**: als u ibisOffice in een product of dienst inbouwt die niet aan de voorwaarden van AGPL-3.0 kan voldoen (het publiceren van de broncode), gebruik dan de commerciële licentie. Zie [COMMERCIAL-LICENSE.md](../COMMERCIAL-LICENSE.md).

Alle auteursrechten op ibisOffice berusten bij ibis inc., waardoor het onder beide licenties kan worden aangeboden.

De componenten die we gebruiken en de vermeldingen die hun licenties vereisen, staan in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) (voor elke build: [www/license.md](../www/license.md), [crates/ibis-office-app/macos/license.md](../crates/ibis-office-app/macos/license.md), [crates/ibis-office-app/linux/license.md](../crates/ibis-office-app/linux/license.md)). Onze gewijzigde forks van GPUI (Apache-2.0) zijn gepubliceerd als [gpui-pre](https://github.com/ibisjp/gpui-pre), [gpui-pre-macos](https://github.com/ibisjp/gpui-pre-macos), [gpui-pre-windows](https://github.com/ibisjp/gpui-pre-windows), [gpui-pre-linux](https://github.com/ibisjp/gpui-pre-linux), [gpui-pre-wgpu](https://github.com/ibisjp/gpui-pre-wgpu) en [gpui-pre-web](https://github.com/ibisjp/gpui-pre-web).

## Bijdragen

Foutrapporten, verzoeken en voorgestelde oplossingen zijn welkom in Issues (we accepteren op dit moment geen pull requests). Voor een issue met code laat een korte reactie op onze [CLA](CLA.md) ons het gebruiken; zie [CONTRIBUTING.md](CONTRIBUTING.md) (alleen Engels). Meld beveiligingsproblemen via de kanalen in [SECURITY.md](SECURITY.md), niet in Issues.

## Handelsmerken

Microsoft, Microsoft Office, Microsoft 365, Word, Excel en PowerPoint zijn gedeponeerde merken of handelsmerken van Microsoft Corporation in de Verenigde Staten en andere landen. LibreOffice is een gedeponeerd merk of handelsmerk van The Document Foundation, en ONLYOFFICE van Ascensio System SIA. Alle andere bedrijfs- en productnamen zijn gedeponeerde merken of handelsmerken van hun respectieve eigenaars. ibisOffice is niet gelieerd aan, goedgekeurd door of gesponsord door een van deze bedrijven.

De naam en het logo van ibisOffice zijn handelsmerken van ibis inc. Zie [TRADEMARK.md](TRADEMARK.md) (alleen Engels) voor hoe u ze gebruikt. Alles wat op ibisOffice is gebaseerd, moet "Powered by ibisOffice" tonen.

---

© ibis inc.
