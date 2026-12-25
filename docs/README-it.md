<p align="center"><a href="README-id.md">Indonesia</a> | <a href="README-de.md">Deutsch</a> | <a href="../README.md">English</a> | <a href="README-es.md">Español</a> | <a href="README-fr.md">Français</a> | <b>Italiano</b> | <a href="README-nl.md">Nederlands</a> | <a href="README-pl.md">Polski</a> | <a href="README-pt.md">Português</a> | <a href="README-ru.md">Pусский</a> | <a href="README-vi.md">Tiếng Việt</a> | <a href="README-tr.md">Türkçe</a> | <a href="README-he.md">עברית</a> | <a href="README-ar.md">العربية</a> | <a href="README-hi.md">हिन्दी</a> | <a href="README-th.md">ภาษาไทย</a> | <a href="README-ja.md">日本語</a> | <a href="README-zh-CN.md">简体中文</a> | <a href="README-zh-Hant.md">繁體中文</a> | <a href="README-ko.md">한국어</a></p>

<p align="center">
  <img src="../asset/ibisOffice_svg_logo_for_light.svg" alt="ibisOffice" width="480">
</p>

<p align="center">
  <b>La suite per ufficio di nuova generazione, costruita con Rust e la GPU, che apre i tuoi documenti esattamente come li mostra Microsoft Office.</b><br>
  Word (.docx), Excel (.xlsx) e PowerPoint (.pptx) — veloce, accurata, ovunque.
</p>

---

<p align="center">
  <img src="../asset/screenshots.png" alt="Documenti Word, Excel e PowerPoint aperti in ibisOffice" width="100%">
</p>

## Che cos'è ibisOffice?

ibisOffice è una suite per ufficio per visualizzare, modificare e salvare documenti Word, Excel e PowerPoint. È scritta interamente in Rust e disegna tutto sulla GPU. La stessa base di codice funziona come applicazione desktop su macOS, Windows e Linux e nel browser web.

Il nostro obiettivo è semplice: un documento creato in Microsoft Office deve avere lo stesso aspetto quando lo apri in ibisOffice. Interruzioni di riga, interruzioni di pagina, bordi delle tabelle, perfino le tacche degli assi dei grafici: ogni parte è costruita per produrre lo stesso risultato di Office.

## Per iniziare

### Scarica l'applicazione desktop

<table>
  <tr>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip">
        <img src="../asset/download-windows.svg" alt="Scarica per Windows" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip"><code>ibisOffice-0.8.14-Windows.zip</code></a><br>
      <small>Windows 10 / 11 (64 bit)</small><br>
      <small>ARM64: vedi il link qui sotto</small>
    </td>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip">
        <img src="../asset/download-mac.svg" alt="Scarica per Mac" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip"><code>ibisOffice-0.8.14-macOS.zip</code></a><br>
      <small>macOS 11 o successivo (Apple silicon)</small>
    </td>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage">
        <img src="../asset/download-linux.svg" alt="Scarica per Linux" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage"><code>ibisOffice-0.8.14-Linux.AppImage</code></a><br>
      <small>Linux x86_64</small>
    </td>
  </tr>
</table>

- **Windows**: scarica e decomprimi `ibisOffice-0.8.14-Windows.zip`, poi avvia `ibisOffice.exe` nella cartella `ibisOffice`. Su un PC con Windows on ARM (Snapdragon e altri), usa allo stesso modo [`ibisOffice-0.8.14-Windows-arm64.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows-arm64.zip).
- **macOS**: scarica e decomprimi `ibisOffice-0.8.14-macOS.zip`, poi sposta `ibisOffice.app` nella cartella Applicazioni.
- **Linux**: scarica `ibisOffice-0.8.14-Linux.AppImage`, consenti l'esecuzione come programma (`chmod +x`) e fai doppio clic. Funziona nelle principali distribuzioni Linux desktop (glibc 2.31 o successiva: Ubuntu, Debian, Fedora, Arch Linux e altre). Non serve alcuna installazione né FUSE.
  Su NixOS, vedi [ibisOffice on NixOS](nixos.md) (in inglese).
- **Prova la versione web**: apri il [playground](https://ibisjp.github.io/ibis-office/) nel tuo browser, senza installare nulla (serve un browser con WebGPU). Apri i documenti di esempio di Word, Excel e PowerPoint e provali subito.
- **Note di rilascio**: consulta [CHANGELOG.md](../CHANGELOG.md) per le note di rilascio e gli aggiornamenti recenti.
- **Guarda il video**: un'introduzione a ibisOffice (YouTube).

  [![Video di presentazione di ibisOffice](../asset/video-en.jpg)](https://www.youtube.com/watch?v=nk2BRzMC2vw)

- **Interfaccia a riga di comando**: per la conversione in batch senza interfaccia in PDF/PNG, le impostazioni di stampa e il test delle prestazioni, vedi [Opzioni della riga di comando](cli-options.md) (in inglese).
- **MCP**: controlla ibisOffice da strumenti di IA come ChatGPT, Claude Code, Codex, Antigravity e Visual Studio Code. Per la configurazione, vedi [MCP](mcp.md) (in inglese).
- **Incorporare la versione web**: collocala sul tuo server web e apri documenti dal tuo sistema, con pulsanti Chiudi e Scarica opzionali che inviano un evento alla tua pagina; vedi [Incorporare la versione web](web-embedding.md) (in inglese).

## Obiettivi

ibisOffice punta a diventare una suite per ufficio open source di livello mondiale.

- **Velocità e robustezza**: codice Rust sicuro per la memoria, che apre rapidamente documenti grandi e non si blocca.
- **Lo stesso aspetto di Microsoft Office**: posizioni del testo, interruzioni di riga e di pagina, tabelle, grafici e forme disegnati esattamente come li disegna Office.
- **File che restano file di Microsoft Office**: apri e salva, poi riapri in Office — nulla del contenuto o dell'impaginazione va perso.
- **Qualsiasi sistema operativo**: l'applicazione desktop funziona e appare allo stesso modo su macOS, Windows e Linux.
- **Velocità nativa nel browser**: con WebAssembly e WebGPU, senza bisogno di installazione.
- **Collaborazione in tempo reale**: con l'edizione server, più persone possono modificare lo stesso documento contemporaneamente.

## Funzionalità

### Tre formati, una sola applicazione

- **Documenti (.docx)**: paragrafi e stili, elenchi puntati e numerazione, tabelle, colonne, testo verticale, ruby e tipografia dell'Asia orientale, note a piè di pagina e note di chiusura, intestazioni e piè di pagina, campi (numeri di pagina, sommari, indici, riferimenti incrociati), equazioni (OMML, LaTeX, UnicodeMath), forme, immagini, grafici, SmartArt, annotazioni a penna, revisioni e commenti, stampa unione, controlli del contenuto, protezione del documento, e conversione di formato (.doc, .rtf, .odt, .html, .txt, .pdf).
- **Fogli di calcolo (.xlsx)**: oltre 500 funzioni del foglio di lavoro, matrici dinamiche e spill, `LET` e `LAMBDA`, riferimenti strutturati e 3D, formattazione condizionale (barre dei dati, scale di colore, set di icone), formati numerici (incluse le ere giapponesi e i formati personalizzati), testo formattato e guide fonetiche (furigana) nelle celle, filtro automatico, ordinamento su più colonne, tabelle, tabelle pivot e grafici pivot, segmentazioni e timeline, grafici 2D/3D e grafici di Office 2016 e successivi (a cascata, treemap, sunburst, istogramma, Pareto, box & whisker, imbuto), sparkline, controlli modulo, annotazioni a penna, convalida dei dati, Riempimento rapido, consolidamento, subtotali, Analisi di simulazione (Ricerca obiettivo, Tabelle dati, Gestione scenari, Foglio di previsione, Risolutore), tabelle dati di Power Query, commenti in thread e note, protezione di fogli e cartelle di lavoro, e conversione di formato (.xls, .ods, .csv, .tsv, .txt, .html, .dif, .slk, .pdf).
- **Presentazioni (.pptx)**: master delle diapositive, layout, temi e varianti, dimensioni personalizzate delle diapositive, sezioni, intestazioni e piè di pagina, note del relatore e dispense; forme (tutte le 187 geometrie predefinite ECMA-376, operazioni booleane di unione, modifica dei vertici, rotazione 3D, smussatura ed estrusione), WordArt ed effetti di testo, equazioni, tabelle, grafici, SmartArt, immagini (ritaglio nella forma, effetti artistici, rimozione dello sfondo), modelli 3D, video e audio (ritaglio, dissolvenza, segnalibri, sottotitoli), annotazioni a penna, pulsanti di azione e collegamenti di zoom; animazioni (entrata, enfasi, uscita, percorsi di movimento, trigger, passaggi di costruzione di grafici e SmartArt), transizioni tra diapositive (incluse Morph ed effetti sonori), presentazioni e Visualizzazione presentatore (doppio schermo, gobbo elettronico, puntatore laser e annotazioni a penna), presentazioni personalizzate, anteprima di prove e registrazione, commenti, confronto di presentazioni, verifica dell'accessibilità, cifratura con password, e conversione ed esportazione di formato (.ppt, .odp, .ppsx, .potx, .pdf, .png, .gif animata).
- **File con macro** (.docm, .xlsm, .pptm) si aprono e si salvano anch'essi. Su Windows, macOS e Linux le macro VBA di una cartella di lavoro si possono eseguire, modificare e sottoporre a debug dopo aver premuto **Attiva macro**; prima non ne viene eseguita nessuna. Questa funzione è sperimentale. Le macro di documenti e presentazioni, e tutte le macro nel browser e sui telefoni, vengono conservate così come sono e non vengono eseguite.

### Compatibilità misurata, non valutata a occhio

Verifichiamo la compatibilità visiva con misurazioni. Per ogni funzionalità creiamo documenti di prova e confrontiamo, pixel per pixel, il PDF prodotto dai veri Word, Excel e PowerPoint con quello che disegna ibisOffice. I file salvati da ibisOffice vengono controllati perché si aprano in Office senza riparazioni.

### Una schermata veloce, disegnata sulla GPU

La schermata è disegnata sulla GPU (Metal su macOS, DirectX su Windows, Vulkan su Linux, WebGPU nel browser), quindi scorrimento, zoom e cambio di foglio sono fluidi. L'interfaccia è costruita con GPUI, il framework di interfaccia creato per l'editor ad alte prestazioni Zed.

### Desktop e browser

Lo stesso codice Rust viene eseguito come applicazione nativa e, come WebAssembly, all'interno del browser.

## Punti di forza

- **Un'implementazione nuova, scritta da zero in Rust**: nessun codice ereditato da vecchie suite per ufficio. Sicura per la memoria, parallela e veloce.
- **Compatibilità di rendering garantita dal processo**: oltre 70.000 test confrontano continuamente l'output di ibisOffice con quello di Office, pixel per pixel.
- **Ogni modifica è un "comando"**: ogni cambiamento passa per un comando che contiene solo ID e valori finali. È l'unità di annullamento e ripristino, ed è anche l'unità scambiata con il server nella modifica collaborativa.
- **Fedele allo standard**: i file vengono letti e scritti secondo lo standard internazionale Office Open XML (ECMA-376 / ISO/IEC 29500 / JIS X 4191). Le definizioni integrate, come i contorni delle forme, usano i dati ufficiali ECMA-376 distribuiti da Ecma, senza modifiche.
- **Nativo per l'IA, con MCP**: `ibisOffice --mcp` (su Windows `ibisOffice-mcp.exe`) avvia ibisOffice come server MCP (Model Context Protocol) (vedi [Usare ibisOffice da un assistente IA](mcp.md), in inglese). Un assistente IA come Claude può aprire file Word, Excel e PowerPoint, leggere e modificare il loro testo, le celle, le tabelle e le diapositive, annullare le modifiche, e salvarli o esportarli. Sono accessibili solo le cartelle che autorizzi.
- **Solo componenti adatti all'uso commerciale**: ogni libreria da cui dipendiamo è distribuita con una licenza che consente l'uso commerciale, come Apache-2.0, MIT o BSD. Non vengono usate librerie copyleft (verificato a ogni modifica con `cargo deny`).

## Motivazione

Gestiamo ibisStorage, un servizio di archiviazione e condivisione di file come Google Drive. Deve visualizzare e modificare online i file Office — in modo veloce, accurato e senza sovraccaricare il server. Per questo sviluppiamo ibisOffice.

## Velocità

Più piccolo è, più è veloce. Le cifre tra parentesi indicano quante volte più tempo ha impiegato ogni prodotto rispetto a ibisOffice.

### Dall'apertura di un file alla prima schermata

Con l'applicazione già in esecuzione, il tempo che passa dalla richiesta di apertura del file fino alla visualizzazione completa della prima pagina (la prima diapositiva per pptx, la prima schermata del primo foglio per xlsx).

<p align="center">
  <img src="../asset/benchmark-open-en.svg" alt="Opening Speed Benchmark: ibisOffice vs Microsoft Office, LibreOffice, ONLYOFFICE" width="100%">
</p>

| File | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| Presentazione (.pptx)<br>31 diapositive, 35,9 MB | **0,59 s** | 2,16 s (3,7×) | 4,40 s (7,5×) | 4,75 s (8,1×) |
| Documento (.docx)<br>140–154 pagine in inglese, 0,12 MB | **0,45 s** | 1,11 s (2,5×) | 1,70 s (3,8×) | 3,15 s (7,0×) |
| Foglio di calcolo (.xlsx)<br>22 fogli, 29 grafici, 589.000 formule, 13,7 MB | **0,52 s** | 14,07 s (27,0×) | 6,82 s (13,1×) | 9,36 s (17,9×) |

Abbiamo registrato la finestra dell'applicazione (fino a 60 fotogrammi al secondo) e misurato dal video il tempo che va dalla richiesta di apertura al momento in cui la schermata smette di cambiare. L'ultimo fotogramma è stato controllato a occhio.

### CSV da 1.000.000 di righe: tempo alla prima visualizzazione

Con l'applicazione già in esecuzione, il tempo che passa dalla richiesta di apertura di un CSV da 1.000.000 di righe fino alla visualizzazione della prima schermata, utilizzabile per vedere, scorrere e ingrandire.

<p align="center">
  <img src="../asset/benchmark-csv-en.svg" alt="1,000,000-Row CSV First View Speed Benchmark: ibisOffice vs Microsoft Excel, LibreOffice, ONLYOFFICE" width="100%">
</p>

| File | ibisOffice | LibreOffice | Microsoft Excel | ONLYOFFICE |
|---|---:|---:|---:|---:|
| CSV grande (.csv)<br>1.048.576 righe, 20 colonne, 116 MB<br>*(Tempo alla prima visualizzazione)* | **0,78 s** | 11,30 s (14,5×) | 19,04 s (24,4×) | 137,3 s* (176,0×) |

\* ONLYOFFICE non è riuscito ad aprire il file da 1.000.000 di righe (timeout dopo 5 minuti); il valore è stimato come 3,3 volte il suo tempo di caricamento di 300.000 righe (41,60 s).

### Conversione in PDF

Il tempo che passa dall'avvio di una conversione da riga di comando fino al completamento della scrittura del PDF.

<p align="center">
  <img src="../asset/benchmark-pdf-en.svg" alt="PDF Export Speed Benchmark: ibisOffice vs Microsoft Office, LibreOffice, ONLYOFFICE" width="100%">
</p>

| File | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| Presentazione (.pptx)<br>31 diapositive, 35,9 MB | **1,42 s** | 8,40 s (5,9×) | 32,26 s (22,8×) | 5,87 s (4,1×) |
| Documento (.docx)<br>140–154 pagine in inglese, 0,12 MB | **0,69 s** | 12,49 s (18,1×) | 3,45 s (5,0×) | 4,19 s (6,1×) |
| Foglio di calcolo (.xlsx)<br>22 fogli, 29 grafici, 589.000 formule, 13,7 MB | **7,26 s** | 42,94 s (5,9×) | 19,46 s (2,7×) | 24,89 s (3,4×) |

Metodi di conversione: ibisOffice con `ibisOffice --export pdf`; Microsoft Office: aperto e salvato come PDF tramite AppleScript; LibreOffice con `soffice --headless --convert-to pdf`; ONLYOFFICE: il convertitore x2t incluso nell'applicazione.

### Condizioni di prova

- Ambiente: Apple M2 Pro, 16 GB di memoria, macOS 26.5.1. Versioni: ibisOffice 0.1.0 (build di sviluppo), Microsoft Office 16.113.2, LibreOffice 26.8.0.3, ONLYOFFICE 9.4.0. Misurato il 29 e 30 settembre 2026.
- Ogni cifra è il risultato di una singola esecuzione. Ogni esecuzione è iniziata con tutti i processi dell'applicazione chiusi.
- I file sono creati con dati fittizi e con un documento pubblico privato dei metadati, e sono pubblicati in `test/benchmark/`.

## Casi d'uso

### Applicazione desktop (macOS, Windows, Linux)

- **Il tuo software per ufficio di tutti i giorni**: crea e modifica documenti Word, Excel e PowerPoint e salvali negli stessi formati di Office.
- **Controlla subito i documenti ricevuti**: apri i file ricevuti via email o chat senza attese, e leggili esattamente come sono stati creati in Office. Anche le cartelle di lavoro grandi e le presentazioni lunghe si aprono rapidamente.
- **Esportazione in PDF e immagini**: esporta in PDF o PNG dalla riga di comando senza aprire una finestra, pronto per la conversione in batch e l'elaborazione automatica sui server.

### Edizione web (WebAssembly + WebGPU)

- **Usalo senza installare nulla**: basta aprirlo nel browser per visualizzare e modificare i documenti con la stessa schermata e lo stesso rendering dell'applicazione desktop. Funziona su PC su cui non è possibile installare software e su computer condivisi.
- **Integra la visualizzazione e la modifica di documenti nei sistemi web**: all'interno di sistemi aziendali, prodotti SaaS e portali, visualizza e modifica sul posto i documenti Word, Excel e PowerPoint allegati, con lo stesso aspetto che hanno in Office.
- **Gestisci i documenti senza inviarli a un server**: il rendering e la modifica avvengono nel browser, quindi quando apri un file locale il suo contenuto non viene inviato ad alcun server esterno.

## Aggiungi ibisOffice al tuo sistema web

Il modo più rapido è npm. Un solo comando inserisce la versione per browser nel tuo progetto:

```sh
npm install @ibisjp/ibis-office
```

Il pacchetto [`@ibisjp/ibis-office`](https://www.npmjs.com/package/@ibisjp/ibis-office) contiene l'editor e il loader che la tua pagina importa. `npx ibis-office-copy public/ibisoffice` copia l'editor nella cartella servita dal tuo server, e `npm update` installa la release successiva. Senza npm, usa l'archivio qui sotto.

La versione per browser è un insieme di file statici. Scarica [`ibisOffice-0.8.14-Web.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip) (la versione per browser di [v0.8.14](https://github.com/ibisjp/ibis-office/releases/tag/v0.8.14)), verificalo con [il suo SHA-256](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip.sha256) e collocalo sul tuo server web. La tua pagina lo carica in un `iframe` e fornisce a ibisOffice alcune funzioni (elencare, aprire e salvare i file); il tuo sistema conserva i file, l'accesso e i permessi, mentre l'editor viene eseguito nel browser del visitatore.

[Incorporare la versione web](web-embedding.md) (in inglese) riporta il download e la verifica, la configurazione minima (dove collocare i file, le impostazioni del server, la pagina più semplice che apre un documento) e tutte le opzioni, funzioni ed eventi.

## Compilazione

```bash
git clone --recurse-submodules https://github.com/ibisjp/ibis-office.git
cd ibis-office
cargo build --release
```

- Su Windows, compila con `cargo build --release -p ibis-office-app` (l'intero workspace include un crate valido solo per Linux); l'applicazione è `target\release\ibisOffice.exe`.
- Su macOS, `scripts/bundle-macos.sh --release` compila l'applicazione in `target/release/ibisOffice.app`.
- Su Linux, `scripts/bundle-linux.sh --release` compila un AppImage in `target/dist/ibisOffice-<version>-Linux.AppImage`, e `scripts/bundle-flatpak.sh --release` un pacchetto Flatpak in `target/dist/ibisOffice-<version>-Linux-<arch>.flatpak` (richiede `flatpak-builder`).
- Per l'edizione web, compila con `scripts/build-web.sh --release` e servi `www/` (browser con WebGPU: Chrome, Edge, Safari 26 o successivo).

## Funzionalità implementate

ibisOffice implementa un insieme completo di funzionalità per i documenti Word (.docx), Excel (.xlsx) e PowerPoint (.pptx), in piena conformità con la specifica ECMA-376.

Per l'elenco completo delle funzionalità implementate nei tre formati (oltre 1.800 voci), consulta:

<p align="center">
  <b><a href="implemented-feature.md">Implemented Features</a></b>
</p>

## Licenza

ibisOffice è **distribuito con doppia licenza: AGPL-3.0-only e licenza commerciale**.

- **AGPL-3.0**: uso, modifica e distribuzione gratuiti come software open source. Se offri una versione modificata come servizio attraverso una rete, devi anche pubblicarne il codice sorgente sotto AGPL-3.0. Vedi [LICENSE](../LICENSE).
- **Licenza commerciale**: se integri ibisOffice in un prodotto o servizio che non può rispettare le condizioni dell'AGPL-3.0 (pubblicazione del codice sorgente), usa la licenza commerciale. Vedi [COMMERCIAL-LICENSE.md](../COMMERCIAL-LICENSE.md).

Tutti i diritti d'autore su ibisOffice appartengono a ibis inc., ed è ciò che consente di offrirlo con entrambe le licenze.

I componenti che usiamo e gli avvisi richiesti dalle loro licenze sono elencati in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) (per ogni build: [www/license.md](../www/license.md), [crates/ibis-office-app/macos/license.md](../crates/ibis-office-app/macos/license.md), [crates/ibis-office-app/linux/license.md](../crates/ibis-office-app/linux/license.md)). I nostri fork modificati di GPUI (Apache-2.0) sono pubblicati come [gpui-pre](https://github.com/ibisjp/gpui-pre), [gpui-pre-macos](https://github.com/ibisjp/gpui-pre-macos), [gpui-pre-windows](https://github.com/ibisjp/gpui-pre-windows), [gpui-pre-linux](https://github.com/ibisjp/gpui-pre-linux), [gpui-pre-wgpu](https://github.com/ibisjp/gpui-pre-wgpu) e [gpui-pre-web](https://github.com/ibisjp/gpui-pre-web).

## Contribuire

Segnalazioni di bug, richieste e proposte di correzione sono benvenute nelle Issue (al momento non accettiamo pull request). Per una issue che contiene codice, una risposta di una riga al nostro [CLA](CLA.md) ci permette di usarla; vedi [CONTRIBUTING.md](CONTRIBUTING.md) (in inglese). Segnala i problemi di sicurezza attraverso i canali indicati in [SECURITY.md](SECURITY.md), non nelle Issue.

## Marchi

Microsoft, Microsoft Office, Microsoft 365, Word, Excel e PowerPoint sono marchi registrati o marchi di Microsoft Corporation negli Stati Uniti e in altri paesi. LibreOffice è un marchio registrato o un marchio di The Document Foundation, e ONLYOFFICE di Ascensio System SIA. Tutti gli altri nomi di aziende e prodotti sono marchi registrati o marchi dei rispettivi proprietari. ibisOffice non è affiliato, approvato o sponsorizzato da nessuna di queste aziende.

Il nome e il logo ibisOffice sono marchi di ibis inc. Vedi [TRADEMARK.md](TRADEMARK.md) (in inglese) per sapere come usarli. Qualsiasi prodotto basato su ibisOffice deve mostrare "Powered by ibisOffice".

---

© ibis inc.
