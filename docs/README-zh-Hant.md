<p align="center"><a href="README-id.md">Indonesia</a> | <a href="README-de.md">Deutsch</a> | <a href="../README.md">English</a> | <a href="README-es.md">Español</a> | <a href="README-fr.md">Français</a> | <a href="README-it.md">Italiano</a> | <a href="README-nl.md">Nederlands</a> | <a href="README-pl.md">Polski</a> | <a href="README-pt.md">Português</a> | <a href="README-ru.md">Pусский</a> | <a href="README-vi.md">Tiếng Việt</a> | <a href="README-tr.md">Türkçe</a> | <a href="README-he.md">עברית</a> | <a href="README-ar.md">العربية</a> | <a href="README-hi.md">हिन्दी</a> | <a href="README-th.md">ภาษาไทย</a> | <a href="README-ja.md">日本語</a> | <a href="README-zh-CN.md">简体中文</a> | <b>繁體中文</b> | <a href="README-ko.md">한국어</a></p>

<p align="center">
  <img src="../asset/ibisOffice_svg_logo_for_light.svg" alt="ibisOffice" width="480">
</p>

<p align="center">
  <b>以 Rust 與 GPU 打造的新一代辦公套件，開啟文件時的呈現方式與 Microsoft Office 完全一致。</b><br>
  Word (.docx)、Excel (.xlsx) 與 PowerPoint (.pptx)——快速、精準、隨處可用。
</p>

---

<p align="center">
  <img src="../asset/screenshots.png" alt="在 ibisOffice 中開啟的 Word、Excel 與 PowerPoint 文件" width="100%">
</p>

## 什麼是 ibisOffice？

ibisOffice 是用來檢視、編輯與儲存 Word、Excel 與 PowerPoint 文件的辦公套件。全部以 Rust 撰寫，所有內容都在 GPU 上繪製。同一套程式碼可以在 macOS、Windows 與 Linux 上以桌面應用程式執行，也能在網頁瀏覽器中執行。

我們的目標很單純：在 Microsoft Office 中製作的文件，用 ibisOffice 開啟時應該看起來完全一樣。換行、分頁、表格框線，甚至圖表的刻度線——我們打造的每個部分，都力求產生與 Office 相同的結果。

## 開始使用

### 下載桌面應用程式

<table>
  <tr>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip">
        <img src="../asset/download-windows.svg" alt="下載 Windows 版" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip"><code>ibisOffice-0.8.14-Windows.zip</code></a><br>
      <small>Windows 10 / 11（64 位元）</small><br>
      <small>ARM64：見下方連結</small>
    </td>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip">
        <img src="../asset/download-mac.svg" alt="下載 Mac 版" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip"><code>ibisOffice-0.8.14-macOS.zip</code></a><br>
      <small>macOS 11 或更新版本（Apple 晶片）</small>
    </td>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage">
        <img src="../asset/download-linux.svg" alt="下載 Linux 版" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage"><code>ibisOffice-0.8.14-Linux.AppImage</code></a><br>
      <small>Linux x86_64</small>
    </td>
  </tr>
</table>

- **Windows**：下載並解壓縮 `ibisOffice-0.8.14-Windows.zip`，然後執行 `ibisOffice` 資料夾中的 `ibisOffice.exe`。在 ARM 版 Windows 電腦（Snapdragon 等）上，請以相同方式使用 [`ibisOffice-0.8.14-Windows-arm64.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows-arm64.zip)。
- **macOS**：下載並解壓縮 `ibisOffice-0.8.14-macOS.zip`，然後將 `ibisOffice.app` 移到「應用程式」資料夾。
- **Linux**：下載 `ibisOffice-0.8.14-Linux.AppImage`，賦予它執行權限（`chmod +x`），然後連按兩下。可在主流的桌面 Linux 發行版上執行（glibc 2.31 或更新版本：Ubuntu、Debian、Fedora、Arch Linux 等）。不需要安裝，也不需要 FUSE。
  在 NixOS 上，請參閱 [ibisOffice on NixOS](nixos.md)（英文）。
- **試用網頁版**：在瀏覽器中開啟 [playground](https://ibisjp.github.io/ibis-office/)——免安裝（需要支援 WebGPU 的瀏覽器）。打開範例 Word、Excel 與 PowerPoint 文件即可立即試用。
- **更新紀錄**：版本說明與近期更新請見 [CHANGELOG.md](../CHANGELOG.md)。
- **觀看影片**：ibisOffice 的介紹影片（YouTube）。

  [![ibisOffice 介紹影片](../asset/video-en.jpg)](https://www.youtube.com/watch?v=nk2BRzMC2vw)

- **命令列介面**：用於批次無介面轉換為 PDF/PNG、列印設定與效能基準測試，請見[命令列選項](cli-options.md)（英文）。
- **MCP**：可從 ChatGPT、Claude Code、Codex、Antigravity、Visual Studio Code 等 AI 工具操作 ibisOffice。設定方式請見 [MCP](mcp.md)（英文）。
- **嵌入網頁版**：放到您自己的網頁伺服器上，開啟您系統中的文件，並可選擇顯示「關閉」與「下載」按鈕，向您的網頁傳送事件；請見[嵌入網頁版](web-embedding.md)（英文）。

## 目標

ibisOffice 的目標是成為世界一流的開源辦公套件。

- **速度與穩定**：記憶體安全的 Rust 程式碼，能快速開啟大型文件，且不會當機。
- **與 Microsoft Office 外觀一致**：文字位置、換行、分頁、表格、圖表與形狀的繪製方式，都與 Office 相同。
- **檔案仍是 Microsoft Office 檔案**：開啟並儲存後，再用 Office 重新開啟——內容與版面都不會遺失。
- **任何作業系統**：桌面應用程式在 macOS、Windows 與 Linux 上的運作與外觀完全相同。
- **瀏覽器中的原生速度**：借助 WebAssembly 與 WebGPU，無需安裝。
- **即時協作**：使用伺服器版時，多人可以同時編輯同一份文件。

## 特色

### 三種格式，一個應用程式

- **文件（.docx）**：段落與樣式、項目符號與編號、表格、分欄、直書文字、注音（ruby）與東亞排版、腳註與章節附註、頁首與頁尾、欄位（頁碼、目錄、索引、交叉參照）、公式（OMML、LaTeX、UnicodeMath）、形狀、圖片、圖表、SmartArt、墨跡註解、修訂與註解、郵件合併、內容控制項、文件保護，以及格式轉換（.doc、.rtf、.odt、.html、.txt、.pdf）。
- **試算表（.xlsx）**：超過 500 個工作表函數、動態陣列與溢位、`LET` 與 `LAMBDA`、結構化參照與三維參照、條件式格式設定（資料橫條、色階、圖示集）、數字格式（包括日本年號與自訂格式）、儲存格內的富文字與注音（furigana）、自動篩選、多欄排序、表格、樞紐分析表與樞紐分析圖、切片器與時間表、二維與三維圖表，以及 Office 2016 之後的圖表（瀑布圖、矩形樹狀圖、旭日圖、直方圖、柏拉圖、盒鬚圖、漏斗圖）、迷你圖、表單控制項、墨跡註解、資料驗證、快速填入、彙總、小計、模擬分析（目標搜尋、資料表、方案管理員、預測工作表、規劃求解）、Power Query 資料表、執行緒註解與附註、工作表與活頁簿保護，以及格式轉換（.xls、.ods、.csv、.tsv、.txt、.html、.dif、.slk、.pdf）。
- **簡報（.pptx）**：投影片母片、版面配置、佈景主題與變化版、自訂投影片大小、節、頁首與頁尾、講者備忘稿與講義；形狀（ECMA-376 全部 187 種預設幾何形狀、布林合併運算、頂點編輯、三維旋轉、斜角與擠出）、藝術字與文字效果、公式、表格、圖表、SmartArt、圖片（裁剪為形狀、藝術效果、移除背景）、三維模型、影片與音訊（修剪、淡入淡出、書籤、隱藏式字幕）、墨跡註解、動作按鈕與縮放連結；動畫（進入、強調、結束、動作路徑、觸發程序、圖表/SmartArt 逐步建構）、投影片切換（包括平滑與音效）、投影片放映與簡報者檢視（雙螢幕、提詞機、雷射筆與畫筆註解）、自訂放映、排練與錄製預覽、註解、簡報比較、協助工具檢查器、密碼加密，以及格式轉換與匯出（.ppt、.odp、.ppsx、.potx、.pdf、.png、動態 .gif）。
- **含巨集的檔案**（.docm、.xlsm、.pptm）也能開啟與儲存。在 Windows、macOS 和 Linux 上，按下 **啟用巨集** 後，可以執行、編輯和偵錯活頁簿的 VBA 巨集；在此之前不會執行任何巨集。此功能為實驗性功能。文件和簡報中的巨集，以及瀏覽器和手機上的所有巨集，都不會執行，只會原樣保留。

### 相容性以測量為準，而非憑目測

我們以測量來驗證視覺相容性。針對每項功能，我們製作測試文件，並將真正的 Word、Excel 與 PowerPoint 產生的 PDF，與 ibisOffice 繪製的結果逐像素比較。由 ibisOffice 儲存的檔案，也會檢查能否在 Office 中開啟而無需修復。

### 在 GPU 上繪製的快速畫面

畫面由 GPU 繪製（macOS 使用 Metal，Windows 使用 DirectX，Linux 使用 Vulkan，瀏覽器中使用 WebGPU），因此捲動、縮放與切換工作表都很順暢。使用者介面以 GPUI 建構，GPUI 是為高效能的 Zed 編輯器所開發的 UI 框架。

### 桌面與瀏覽器

同一套 Rust 程式碼既可作為原生應用程式執行，也能以 WebAssembly 在瀏覽器中執行。

## 優勢

- **以 Rust 從零開始的全新實作**：不承襲舊辦公套件的遺留程式碼。記憶體安全、可平行處理、快速。
- **以流程保證的轉譯相容性**：超過 70,000 項測試持續逐像素比較 ibisOffice 與 Office 的輸出。
- **每一次編輯都是一個「命令」**：所有修改都透過只包含 ID 與最終值的命令進行。它是復原與重做的單位，也是協同編輯時與伺服器交換的單位。
- **忠於標準**：依照 Office Open XML 國際標準（ECMA-376 / ISO/IEC 29500 / JIS X 4191）讀寫檔案。形狀外框等內建定義，直接使用 Ecma 發布的官方 ECMA-376 資料，未經修改。
- **原生支援 AI，並提供 MCP**：以 `ibisOffice --mcp` 啟動（Windows 上為 `ibisOffice-mcp.exe`），ibisOffice 即作為 MCP（Model Context Protocol）伺服器運作（詳見[透過 AI 助理使用 ibisOffice](mcp.md)，英文）。Claude 等 AI 助理可以開啟 Word、Excel 與 PowerPoint 檔案，讀取並編輯其中的文字、儲存格、表格與投影片，復原編輯，並儲存或匯出。只能存取您允許的資料夾。
- **僅使用可安全商用的元件**：我們所依賴的每個函式庫，都採用允許商業使用的授權，例如 Apache-2.0、MIT 或 BSD。不使用 copyleft 函式庫（每次變更都以 `cargo deny` 檢查）。

## 開發初衷

我們提供 ibisStorage，一項類似 Google Drive 的檔案儲存與分享服務。它需要在線上預覽與編輯 Office 檔案——速度快、準確，且不給伺服器增加負擔。這就是我們開發 ibisOffice 的原因。

## 速度

越小越快。括號中的數字表示每個產品所花的時間是 ibisOffice 的幾倍。

### 從開啟檔案到顯示第一個畫面

在應用程式已經執行的狀態下，從發出開啟檔案的指令，到第一頁（pptx 為第一張投影片，xlsx 為第一個工作表的第一個畫面）完全顯示所需的時間。

<p align="center">
  <img src="../asset/benchmark-open-en.svg" alt="Opening Speed Benchmark: ibisOffice vs Microsoft Office, LibreOffice, ONLYOFFICE" width="100%">
</p>

| 檔案 | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| 簡報（.pptx）<br>31 張投影片，35.9 MB | **0.59 秒** | 2.16 秒（3.7×） | 4.40 秒（7.5×） | 4.75 秒（8.1×） |
| 文件（.docx）<br>英文 140–154 頁，0.12 MB | **0.45 秒** | 1.11 秒（2.5×） | 1.70 秒（3.8×） | 3.15 秒（7.0×） |
| 試算表（.xlsx）<br>22 個工作表，29 個圖表，589,000 個公式，13.7 MB | **0.52 秒** | 14.07 秒（27.0×） | 6.82 秒（13.1×） | 9.36 秒（17.9×） |

我們錄製應用程式視窗（最高每秒 60 個畫格），並從影片量測從發出開啟要求，到畫面不再變化為止的時間。最後一個畫格由人工目視確認。

### 100 萬列 CSV：首次檢視時間

在應用程式已經執行的狀態下，從發出開啟 100 萬列 CSV 檔案的指令，到第一個畫面顯示完成、可以檢視、捲動與縮放為止所需的時間。

<p align="center">
  <img src="../asset/benchmark-csv-en.svg" alt="1,000,000-Row CSV First View Speed Benchmark: ibisOffice vs Microsoft Excel, LibreOffice, ONLYOFFICE" width="100%">
</p>

| 檔案 | ibisOffice | LibreOffice | Microsoft Excel | ONLYOFFICE |
|---|---:|---:|---:|---:|
| 大型 CSV（.csv）<br>1,048,576 列，20 欄，116 MB<br>*（首次檢視時間）* | **0.78 秒** | 11.30 秒（14.5×） | 19.04 秒（24.4×） | 137.3 秒*（176.0×） |

\* ONLYOFFICE 無法開啟 100 萬列的檔案（5 分鐘後逾時）；此數字依其 30 萬列的載入時間（41.60 秒）的 3.3 倍估算。

### 轉換為 PDF

從啟動命令列轉換，到 PDF 完整寫出所需的時間。

<p align="center">
  <img src="../asset/benchmark-pdf-en.svg" alt="PDF Export Speed Benchmark: ibisOffice vs Microsoft Office, LibreOffice, ONLYOFFICE" width="100%">
</p>

| 檔案 | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| 簡報（.pptx）<br>31 張投影片，35.9 MB | **1.42 秒** | 8.40 秒（5.9×） | 32.26 秒（22.8×） | 5.87 秒（4.1×） |
| 文件（.docx）<br>英文 140–154 頁，0.12 MB | **0.69 秒** | 12.49 秒（18.1×） | 3.45 秒（5.0×） | 4.19 秒（6.1×） |
| 試算表（.xlsx）<br>22 個工作表，29 個圖表，589,000 個公式，13.7 MB | **7.26 秒** | 42.94 秒（5.9×） | 19.46 秒（2.7×） | 24.89 秒（3.4×） |

轉換方法：ibisOffice 使用 `ibisOffice --export pdf`；Microsoft Office 透過 AppleScript 開啟並另存為 PDF；LibreOffice 使用 `soffice --headless --convert-to pdf`；ONLYOFFICE 使用應用程式內建的 x2t 轉換器。

### 測試條件

- 環境：Apple M2 Pro，16 GB 記憶體，macOS 26.5.1。版本：ibisOffice 0.1.0（開發版本），Microsoft Office 16.113.2，LibreOffice 26.8.0.3，ONLYOFFICE 9.4.0。量測日期為 2026 年 9 月 29 日至 30 日。
- 每個數字都是單次執行的結果。每次執行開始前，應用程式的所有處理程序都已結束。
- 所用檔案由虛構資料與已移除中繼資料的公開文件製作而成，發布於 `test/benchmark/`。

## 使用情境

### 桌面應用程式（macOS、Windows、Linux）

- **您日常使用的辦公軟體**：建立與編輯 Word、Excel 與 PowerPoint 文件，並以與 Office 相同的格式儲存。
- **立即檢視收到的文件**：從電子郵件或聊天中開啟檔案，無需等待，並可精確讀取在 Office 中製作的內容。大型活頁簿與長篇簡報也能快速開啟。
- **匯出為 PDF 與圖片**：無需開啟視窗，直接以命令列匯出為 PDF 或 PNG——適合伺服器上的批次轉換與自動化處理。

### 網頁版（WebAssembly + WebGPU）

- **無需安裝任何東西即可使用**：只要在瀏覽器中開啟，即可以與桌面應用程式相同的畫面與轉譯結果檢視與編輯文件。適用於無法安裝軟體的電腦與共用電腦。
- **將文件檢視與編輯嵌入網頁系統**：在企業系統、SaaS 產品與入口網站中，就地檢視與編輯附加的 Word、Excel 與 PowerPoint 文件，外觀與在 Office 中一致。
- **不必將文件傳送到伺服器即可處理**：轉譯與編輯都在瀏覽器內完成，因此開啟本機檔案時，其內容不會傳送到任何外部伺服器。

## 將 ibisOffice 加入您的網頁系統

最快的方式是使用 npm。一行命令即可將瀏覽器版本放入您的專案：

```sh
npm install @ibisjp/ibis-office
```

套件 [`@ibisjp/ibis-office`](https://www.npmjs.com/package/@ibisjp/ibis-office) 包含編輯器，以及您的頁面所匯入的載入器。`npx ibis-office-copy public/ibisoffice` 會將編輯器複製到伺服器提供服務的資料夾，`npm update` 則會取得下一個版本。若不使用 npm，請使用下方的壓縮檔。

瀏覽器版本是一組靜態檔案。請下載 [`ibisOffice-0.8.14-Web.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip)（[v0.8.14](https://github.com/ibisjp/ibis-office/releases/tag/v0.8.14) 的瀏覽器版本），以 [SHA-256](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip.sha256) 校驗後，放到您自己的網頁伺服器上。您的頁面以 `iframe` 載入它，並向 ibisOffice 提供幾個函式（列出、開啟與儲存檔案）；檔案、登入與權限仍由您的系統保管，編輯器在訪客的瀏覽器中執行。

[嵌入網頁版](web-embedding.md) 說明了下載與校驗、最精簡的設定（檔案放在哪裡、伺服器設定、開啟文件的最小頁面），以及所有選項、函式與事件（英文）。

## 建置

```bash
git clone --recurse-submodules https://github.com/ibisjp/ibis-office.git
cd ibis-office
cargo build --release
```

- 在 Windows 上，請以 `cargo build --release -p ibis-office-app` 建置（整個工作區包含一個僅適用於 Linux 的 crate）；應用程式位於 `target\release\ibisOffice.exe`。
- 在 macOS 上，`scripts/bundle-macos.sh --release` 會在 `target/release/ibisOffice.app` 建置應用程式。
- 在 Linux 上，`scripts/bundle-linux.sh --release` 會在 `target/dist/ibisOffice-<version>-Linux.AppImage` 建置 AppImage，`scripts/bundle-flatpak.sh --release` 會在 `target/dist/ibisOffice-<version>-Linux-<arch>.flatpak` 建置 Flatpak 套件（需要 `flatpak-builder`）。
- 網頁版請以 `scripts/build-web.sh --release` 建置，並提供 `www/` 服務（支援 WebGPU 的瀏覽器：Chrome、Edge、Safari 26 或更新版本）。

## 已實作的功能

ibisOffice 為 Word (.docx)、Excel (.xlsx) 與 PowerPoint (.pptx) 文件實作了完整的功能，並嚴格遵循 ECMA-376 規格。

三種格式已實作功能的完整清單（超過 1,800 項）請見（英文）：

<p align="center">
  <b><a href="implemented-feature.md">Implemented Features</a></b>
</p>

## 授權

ibisOffice 採用 **AGPL-3.0-only 與商業授權的雙重授權**。

- **AGPL-3.0**：可作為開源軟體免費使用、修改與散布。若您將修改後的版本以網路服務的形式提供，則也必須依 AGPL-3.0 公開其原始碼。請見 [LICENSE](../LICENSE)。
- **商業授權**：若您要將 ibisOffice 整合到無法符合 AGPL-3.0 條款（公開原始碼）的產品或服務中，請使用商業授權。請見 [COMMERCIAL-LICENSE.md](../COMMERCIAL-LICENSE.md)。

ibisOffice 的所有著作權均由 ibis inc. 持有，這也是它能以兩種授權提供的原因。

我們使用的元件，以及其授權所要求的聲明，列於 [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md)（各版本的聲明：[www/license.md](../www/license.md)、[crates/ibis-office-app/macos/license.md](../crates/ibis-office-app/macos/license.md)、[crates/ibis-office-app/linux/license.md](../crates/ibis-office-app/linux/license.md)）。我們修改過的 GPUI（Apache-2.0）分支發布為 [gpui-pre](https://github.com/ibisjp/gpui-pre)、[gpui-pre-macos](https://github.com/ibisjp/gpui-pre-macos)、[gpui-pre-windows](https://github.com/ibisjp/gpui-pre-windows)、[gpui-pre-linux](https://github.com/ibisjp/gpui-pre-linux)、[gpui-pre-wgpu](https://github.com/ibisjp/gpui-pre-wgpu) 與 [gpui-pre-web](https://github.com/ibisjp/gpui-pre-web)。

## 參與貢獻

歡迎在 Issues 中提出錯誤回報、需求與修正建議（目前不接受 Pull Request）。對於涉及程式碼的 Issue，只要用一句話回覆我們的 [CLA](CLA.md)，我們就能使用它；請見 [CONTRIBUTING.md](CONTRIBUTING.md)（英文）。安全性問題請透過 [SECURITY.md](SECURITY.md) 中的管道回報，不要發在 Issues 中。

## 商標

Microsoft、Microsoft Office、Microsoft 365、Word、Excel 與 PowerPoint 是 Microsoft Corporation 在美國及其他國家的註冊商標或商標。LibreOffice 是 The Document Foundation 的註冊商標或商標，ONLYOFFICE 則為 Ascensio System SIA 的註冊商標或商標。所有其他公司與產品名稱，均為其各自所有者的註冊商標或商標。ibisOffice 與上述任何公司均無關聯，亦未獲其認可或贊助。

ibisOffice 的名稱與標誌是 ibis inc. 的商標。使用方式請見 [TRADEMARK.md](TRADEMARK.md)（英文）。任何以 ibisOffice 為基礎的產品，都必須顯示「Powered by ibisOffice」。

---

© ibis inc.
