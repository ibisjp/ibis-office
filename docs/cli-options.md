<p align="right"><b>English</b> | <a href="cli-options-ja.md">日本語</a></p>

# ibisOffice Command-Line Options

ibisOffice is not only a graphical desktop office suite, but also features a powerful command-line interface (CLI) suitable for terminals, automated shell scripts, batch processing, and CI/CD pipelines.

You can perform **headless exports** to convert DOCX, XLSX and PPTX documents into PDF or PNG images at high speed without opening a window, customize print/export settings, and benchmark launch and rendering performance.

---

## Table of Contents

1. [Basic Syntax](#basic-syntax)
2. [File Opening & Display Options](#file-opening--display-options)
3. [Headless Export (--export)](#headless-export---export)
4. [Print & Export Options](#print--export-options)
   - [Word (.docx) Options](#word-docx-options)
   - [PowerPoint (.pptx) Options](#powerpoint-pptx-options)
5. [UI Snapshot (--export ui)](#ui-snapshot---export-ui)
6. [Performance Benchmarking (--timing)](#performance-benchmarking---timing)
7. [Cookbook & Practical Examples](#cookbook--practical-examples)

---

## Basic Syntax

```bash
# Standard GUI launch (with a file or the start window)
ibisOffice [OPTIONS] [FILE]

# Headless export (render and save files without opening a window)
ibisOffice --export <format> [EXPORT_OPTIONS] <FILE>

# Headless inspection (no window; exit code 0 when all checks pass, 1 when checks fail, 2 on bad input)
ibisOffice --check pdf-ua [--out-file <report.json>] <FILE>

# Headless UI snapshot (capture editor UI states to PNG)
ibisOffice --export ui [--out-dir <dir>] [--steps <steps>] [<FILE>]

# MCP server for AI agents (no window; see MCP Server)
ibisOffice --mcp [OPTIONS]
ibisOffice --mcp --help

# Performance and startup benchmark
ibisOffice [--timing] [--quit-after-first-frame] [<FILE>]
# Usage and version (no window is opened; exit code 0)
ibisOffice -h
ibisOffice --help
ibisOffice -V
ibisOffice --version

# A file name that begins with - comes after --
ibisOffice -- -report.docx
```

An argument that begins with `-` and is not an option is an error (exit code 2), not a file name.

`ibisOffice --mcp` starts the MCP server that lets an AI agent read and edit documents (`--tool-categories` exposes only the two category-finder tools in `tools/list` for clients that cannot load all 222 tools at once); `ibisOffice --mcp --help` lists all MCP options. See [MCP Server](mcp.md).

### Supported File Formats
- **Documents**: `.docx`, `.doc`, `.odt`, `.rtf`, `.md` (Markdown), `.epub` (reflowable EPUB 3), `.hwp`, `.hwpx`, `.jtd`, `.oas` / `.oa2` (Fujitsu OASYS, read-only), Law XML / Lawtext
- **Spreadsheets**: `.xlsx`, `.xls`, `.ods`, `.csv`, `.tsv`
- **Presentations**: `.pptx`, `.ppt`, `.odp`, Marp Markdown decks (`marp: true`)
- **Fixed-layout & Drawings**: `.pdf`, `.xps`, `.ofd`, `.xdw`, `.vsdx` (Visio drawings)

*Note: If `FILE` is omitted, ibisOffice opens the Start Window with templates and blank document creation options.*

---

## File Opening & Display Options

| Option | Argument | Description |
|---|---|---|
| `FILE` | `<path>` | Path to the `.docx`, `.xlsx`, or `.pptx` document to open. |
| `--slide` | `<number>` | Open the presentation directly at the specified slide number (1-based index). |
| `--read-only` | (none) | Open the file for viewing only: editing is turned off and the side panel stays closed. |
| `--background` | (none) | Open the windows behind the other apps: ibisOffice does not come to the front and no window takes the keyboard focus. It stays so for the files handed to the running app afterwards, until you bring ibisOffice forward yourself (the Dock's icon, the window list, Cmd+Tab). On a Mac, start it with `open -g` as well (`open -g -n ibisOffice.app --args --background FILE`). Ignored with `--export` and `--mcp`. |
| `--no-font-prompt` | (none) | Do not open the automatic one-time font setup dialog at startup (also suppressed automatically with `--slide` or `--background`). The dialog remains available manually via **Help → Setup**. |
| `--check` | `pdf-ua` | Headless PDF/UA (ISO 14289-1) structural & metadata inspection of `<FILE>` without opening a window. Outputs the 8-item JSON report (`/Lang`, `/MarkInfo /Marked`, `/StructTreeRoot`, `/ViewerPreferences /DisplayDocTitle`, `/Outlines`, `/Info /Title`, XMP `pdfuaid:part`, XMP `dc:title`) to stdout (or `--out-file`) and exits with `0` if all 8 pass, `1` if any item is missing, or `2` if the PDF is empty, corrupted, or password-encrypted. |

**Example:**
```bash
# Open presentation directly jumping to slide 5
ibisOffice --slide 5 presentation.pptx

# Open a document for viewing only
ibisOffice --read-only report.docx
```

---

## Headless Export (--export)

Runs completely in the background without opening any GUI window. Documents are rendered via GPU/CPU acceleration and exported to the target directory, after which the application immediately terminates. Ideal for CI/CD environments and automated batch workflows.

| Option | Argument | Description |
|---|---|---|
| `--export` | `<format>` | Export format (required).<br>• `pdf`: High-quality vector PDF with embedded fonts and graphics.<br>• `pdf-ua-1`: Tagged accessible PDF/UA-1 (ISO 14289-1) with logical structure tree, document outline, `/Lang`, `/DisplayDocTitle`, figure `/Alt`, table `TH` `/Scope`, and link `/Contents`. Fails without writing a PDF if required document title, language, or alternative text is missing.<br>• `pdfa-2a`: Combined PDF/A-2a (ISO 19005-2 Level A) + PDF/UA-1 tagged archival PDF with embedded fonts, sRGB output intent, XMP, structure tree, and outline.<br>• `pdfa-2b`: The vector PDF as PDF/A-2b (ISO 19005-2, for long-term archiving): every font embedded, an sRGB output intent, the document's properties (title, author, dates) in its XMP. A document that cannot meet the conditions (a font that does not allow embedding, a character no font has) is not written: the export fails and says why.<br>• `pdfa-3b`: The same as PDF/A-3b (ISO 19005-3), with the file it was made from embedded as its source (`/AFRelationship /Source`, under its own name).<br>• `png`: Raster image sequence for each page or slide.<br>• `pdf-image`: PDF containing full-page rasterized images.<br>• `html`: The document as one HTML page (charts and SmartArt as pictures) written as `<name>.html` in `--out-dir`; for a spreadsheet, `--range` picks the sheet (its first number).<br>• `md` (or `markdown`): Markdown, written as `<name>.md`. Takes DOCX, XLSX, PPTX, PDF, XPS, OFD, Markdown, Law XML and Lawtext files (see [Export fixed-layout documents to Markdown](#export-fixed-layout-documents-to-markdown)).<br>• `pptx`: Presentation (`.pptx`, `.odp`, or Marp `.md`) written as `<name>.pptx` in `--out-dir` (or `--out-file`).<br>• `docx`: Handout `.docx` generated from a presentation (Marp `.md` with or without `:::handout` blocks, `.pptx`, `.odp`), or a document (plain `.md`, `.docx`, `.odt`, `.rtf`, `.txt`) saved as `<name>.docx` in `--out-dir` (or `--out-file`). Supports `--range`, `--include-notes`, `--include-thumbnails`, and `--no-slide-summary`.<br>• `txt` (or `text`): Plain text of a PDF, XPS or OFD document, written as `<name>.txt` (see the same section).<br>• `lawxml`: Law XML, written as `<name>.xml`. Takes the same inputs as `md`.<br>• `lawtext`: Lawtext, written as `<name>.lawtext`. Takes the same inputs as `md`.<br>• `sbom-review`: Markdown or workbook comparing two releases' CycloneDX SBOMs and OSV-Scanner results.<br>• `sbom-table`: A CycloneDX SBOM, CBOM or an OSV-Scanner JSON as a workbook.<br>• `tls-cbom`: Normalize an offline TLS scan (`sslyze` JSON, `testssl.sh` JSON, or `sslscan` XML) to CycloneDX 1.6 observed CBOM JSON (or a host-joined summary `.xlsx` with optional `--hosts`).<br>• `cbom-plan`: Generate a YAML-profile-driven (`ibis.cbom.ledger.v1`, `--profile`) PQC migration plan `.xlsx` from a CBOM JSON, with optional `--previous` `bom-ref` carryover.<br>• `cbom-check`: Validate a CBOM JSON against a YAML compliance profile (`ibis.cbom.compliance.v1`, `--profile`), writing an optional `.json` / `.xlsx` report and exiting non-zero on violations.<br>• `row-heights`: The height of each row of each sheet of a `.xlsx` or `.xls` file, in points, as ibisOffice lays it out when it opens the file (see [Row heights of a workbook](#row-heights-of-a-workbook-row-heights)).<br>• `ui`: Snapshot of the editor UI window. |
| `--out-dir` | `<dir>` | Target output directory (default: current directory `.`). Created automatically if it does not exist. |
| `--out-file` | `<file>` | The file `pptx`, `docx`, `sbom-review`, `sbom-table` and `row-heights` write. `pptx`: defaults to `<name>.pptx` in `--out-dir`. `docx`: defaults to `<name>.docx` in `--out-dir`. `sbom-review`: a `.xlsx` name makes a workbook, any other a Markdown report; stdout if omitted. `sbom-table`: required, and must be a `.xlsx` name. `row-heights`: stdout if omitted. `sbom-review` and `sbom-table` never overwrite an existing file. |
| `--old-sbom`, `--new-sbom`, `--old-scan`, `--new-scan` | `<file>` | The four JSON inputs of `--export sbom-review` (see [Compare SBOMs and vulnerability scans](#compare-sboms-and-vulnerability-scans-sbom-review)). |
| `--profile` | `<file>` | External YAML profile for `--export cbom-plan` (`ibis.cbom.ledger.v1`) or `--export cbom-check` (`ibis.cbom.compliance.v1`). Sample templates are in [templates/cbom/](templates/cbom/). |
| `--hosts` | `<file>` | Optional host attribute CSV (`host,system_name,owner,group`) joined by `--export tls-cbom` when writing a `.xlsx` summary workbook. |
| `--previous` | `<file>` | Optional previous plan `.xlsx` passed to `--export cbom-plan` to carry over manual columns keyed by `bom-ref`. |
| `--width` | `<px>` | Width of each picture of `png` and `pdf-image` in pixels. Aspect ratio is preserved. Without it, the width comes from the resolution (`--dpi`). |
| `--dpi` | `<N>` | Resolution of the pictures of `png` and `pdf-image`, in dots per inch: each picture is the page's size in inches times `N`. Without it, the value in **Settings → Save → Resolution of exported pictures** is used (default: `400`). `--width` takes precedence. A picture of more than 100,000,000 pixels is scaled down, keeping its shape. |
| `--range` | `<range>` | Slide or page range to export (e.g., `1`, `1,3-5`, `2-`). The old name `--slides` still works but prints a warning. Exports all pages/slides if omitted. |
| `--include-layout` | (none) | Include layout information when exporting slides. The old name `--layout` still works but prints a warning. |
| `--include-notes` | (none) | For `--export docx`: include presenter notes (`<!-- ... -->`) in the generated handout (excluded by default). |
| `--include-thumbnails` | (none) | For `--export docx`: embed rendered slide thumbnail PNGs in the generated handout. |
| `--no-slide-summary` | (none) | For `--export docx`: omit slide bullet/text/table summaries and output only headings and `:::handout` bodies. |

**Examples:**
```bash
# Convert entire presentation to PDF
ibisOffice --export pdf presentation.pptx

# Export pages 1 to 3 as 2560px wide PNG images into dist/
ibisOffice --export png --out-dir dist/ --width 2560 --range 1-3 document.docx

# Export the slides as PNG at 150 dpi
ibisOffice --export png --dpi 150 presentation.pptx
```

### Row heights of a workbook (`row-heights`)

```bash
ibisOffice --export row-heights book.xlsx heights.tsv
```

Writes the height of each row of each sheet, in points, as ibisOffice lays it out when it opens the file (before any scaling for printing). The output is tab-separated with the header `sheet`, `name`, `row`, `height_pt`, `kind`, one line per row: the sheet number (from 1), the sheet name, the row number (from 1), the height (`0` for a hidden row), and `custom` (the file sets the height) or `auto`. Each sheet ends with a line whose `kind` is `default`: the row number after the last row the sheet keeps, and the height of every row from there on. The output file is the second file name or `--out-file`; without either, the standard output.

### Compare SBOMs and vulnerability scans (`sbom-review`)

```bash
ibisOffice --export sbom-review \
  --old-sbom old.cdx.json --new-sbom new.cdx.json \
  --old-scan old.osv.json --new-scan new.osv.json \
  --out-file remediation.md
```

Supply CycloneDX JSON and OSV-Scanner `--format json` output for each release. The Markdown includes old and new package versions from each scan and SBOM, advisory links, and the SHA-256 of each input. Omit `--out-file` to write to stdout. Each input may be up to 32 MiB.

Findings are compared by package identity and exact OSV ID. SBOM matching uses Package URLs for crates.io, npm, PyPI and Go. When a detection disappears and the new SBOM lists a single package version matching a `fixed` event in the old scan's advisory, the report shows both observations. Use scans collected under comparable conditions and verify scan coverage and deployment separately.

Use `remediation.xlsx` as the output name to create a workbook with separate findings, old and new component inventories, input hashes, and scope notes. The inventory sheets show the components supplied in each SBOM.

Convert a single SBOM or scan without comparing releases as follows.

```bash
ibisOffice --export sbom-table bom.cdx.json --out-file components.xlsx
ibisOffice --export sbom-table scan.osv.json --out-file findings.xlsx
```

In the desktop app, use **File → Open** to open supported JSON as an editable unsaved workbook. Fill in the owner, due date, decision, rationale, and evidence URL in `Findings` and save it as XLSX.

Use **File → Refresh vulnerability review…** to select a new OSV-Scanner JSON file. The app opens a new workbook with the current review notes and flags newly detected, changed-version, and re-detected findings. Rows missing from the latest scan retain their last reported versions. Refer to the original workbook for comparison SBOMs and additional sheets.

**File → Show findings requiring action…** opens a dated workbook with missing owners, overdue responses, expired exceptions, and scan changes that require review. Enter the due date as a spreadsheet date or as `YYYY-MM-DD`. For decisions marked `Deferred` or `Risk accepted`, the due date is the exception review deadline. The deadline day is inclusive. Record decisions in the original workbook.

If a CycloneDX JSON file declares cryptographic assets, the workbook shows their inventory and relationships on separate sheets. The related cryptographic material value is excluded. [Synthetic CBOM example](../../test/fixtures/cbom/README.md)

---

## Print & Export Options

Provides fine-grained output control fully compatible with Microsoft Office print and export specifications.

### Word (.docx) Options

| Option | Description |
|---|---|
| `--print-backgrounds` | Include background colors and background images in the output (Word: "Print background colors and images"). |
| `--print-hidden-text` | Include hidden text in the output (Word: "Print hidden text"). |
| `--print-markup` | Include revision marks and comments in the output (Word: "Print Markup"). By default, `--export pdf` (including PDF/A, PDF/UA and `pdf-image`) leaves them out; PNG and HTML exports include them by default. |
| `--no-print-markup` | Exclude revision marks and comments from the output. If both `--print-markup` and `--no-print-markup` are given, the last one wins. |
| `--markup-mode <all\|simple\|none\|original>` | Markup display mode for DOCX export (default: `all`). For a PDF, give it with `--print-markup`. `all`: All Markup; `simple`: Simple Markup; `none`: No Markup; `original`: Original. |
| `--markup-reviewer <name>` | Restrict markup and comments in DOCX export to the named reviewer. May be specified multiple times. |
| `--markup-no-reviewers` | Show no reviewers' markup or comments in DOCX export (equivalent to unchecking all reviewers). |

**Example:**
```bash
# Generate a PDF with backgrounds (revision markup is left out by default)
ibisOffice --export pdf --print-backgrounds report.docx

# Generate a PDF with revision marks and comments
ibisOffice --export pdf --print-markup report.docx
```

### PowerPoint (.pptx) Options

#### Color Mode
| Option | Argument | Description |
|---|---|---|
| `--print-color` | `color` \| `gray` \| `bw` | Output color mode (default: `color`; also supported when exporting spreadsheets to PDF/PNG).<br>• `color`: Full color.<br>• `gray`: Grayscale.<br>• `bw`: High-contrast black and white. |

#### Handout Settings
| Option | Argument | Description |
|---|---|---|
| `--handout` | `<n>` | Export as a handout with multiple slides per page.<br>Supported values: `1`, `2`, `3`, `4`, `6`, `8`, `9`, `16`. |
| `--handout-landscape` | (none) | Render handout pages in landscape orientation. |
| `--handout-order` | `horizontal` \| `vertical` | The order of the slides on a handout page (default: `horizontal`, as PowerPoint). `horizontal` fills a row before the next; `vertical` fills a column before the next (4, 6, 9 to a page). |
| `--print-frame` | (none) | Draw a thin frame border around each slide. |
| `--print-paper <a3|a4|a5|b4|b5|letter|legal|tabloid|WxHmm>` | page size of the slide | Put each page on this paper (landscape for a slide as wide as high; notes and portrait handouts stay portrait), scaled to fit and centred, no margin. |
| `--no-print-fit-paper` | scaled to the paper | With `--print-paper`: keep 100 % instead of scaling to the paper (centred; what is larger is cut off). |
| `--notes-pages` | (none) | Export as Notes Pages (speaker notes placed beneath each slide). |
| `--outline-pages` | (none) | Export presentation text outline only. |

#### Handout Header & Footer
| Option | Argument | Description |
|---|---|---|
| `--handout-header` | `<text>` | Text for the handout header. |
| `--handout-date` | `<text>` | Text for the handout date (default: today's date, unless the handout master's header/footer settings turn the date off). |
| `--handout-footer` | `<text>` | Text for the handout footer. |
| `--handout-number` | (none) | Print page numbers on handout pages (on by default, unless the handout master's header/footer settings turn them off; this option prints them anyway). |
| `--no-handout-date` | (none) | Print no date on handout, notes and outline pages. |
| `--no-handout-number` | (none) | Print no page number on handout, notes and outline pages. |

**Examples:**
```bash
# 3-slides-per-page landscape handout PDF with frames, header, date, and page numbers
ibisOffice --export pdf --handout 3 --handout-landscape --print-frame \
  --handout-header "Quarterly Strategy Review" --handout-date "2026-10-16" --handout-number \
  presentation.pptx

# Export speaker notes pages to PDF
ibisOffice --export pdf --notes-pages presentation.pptx
```

---

## UI Snapshot (--export ui)

Takes headless snapshots of the ibisOffice editor window itself. Useful for UI regression testing, design verification, and documentation generation.

| Option | Argument | Description |
|---|---|---|
| `--steps` | `<steps>` | Comma-separated list of UI steps to execute (default: `start`).<br>Example: `start,pagedown,end` |

**Example:**
```bash
# Capture the editor start window into output/
ibisOffice --export ui --out-dir output/

# Capture editor state when document is loaded
ibisOffice --export ui --out-dir output/ presentation.pptx
```

---

## Performance Benchmarking (--timing)

Enables precise instrumentation for measuring launch latency, document parsing, layout calculation, and GPU rendering stages.

| Option | Description |
|---|---|
| `--timing` | Prints elapsed time in milliseconds for each startup stage to standard error (stderr) in `ibisOffice timing: <stage> <ms>` format. |
| `--quit-after-first-frame` | Automatically exits the application after the window and document have completed initial rendering (post second-frame stabilization). Ideal for repeated startup benchmarks. |

### Measured Stages
- `main`: Execution of the `main()` entrypoint.
- `app`: Application event loop and platform runtime initialized.
- `window`: Native window created.
- `first-frame`: Initial window frame rendered.
- `second-frame`: Second frame rendered.
- `read`: File loaded from disk (asynchronous worker thread).
- `parsed`: OOXML document structure parsed into memory model.
- `loaded`: Layout computed and document mounted in window.
- `document-frame`: Document content initially drawn.
- `document-second-frame`: Document content stable draw complete.
- `slide-pictures`: Pictures for active slide decoded.
- `all-pictures`: All document pictures decoded and thumbnails rendered.

**Example:**
```bash
# Benchmark document launch time and exit immediately after rendering
ibisOffice --timing --quit-after-first-frame presentation.pptx
```

Sample output:
```text
ibisOffice timing: main 0.12
ibisOffice timing: app 12.45
ibisOffice timing: window 28.30
ibisOffice timing: read 31.10
ibisOffice timing: parsed 38.50
ibisOffice timing: loaded 45.20
ibisOffice timing: first-frame 48.90
ibisOffice timing: document-frame 52.10
ibisOffice timing: document-second-frame 68.40
```

---

## Cookbook & Practical Examples

### 1. Batch Convert Documents to PDF (CI/CD / Shell)
```bash
for file in docs/*.docx slides/*.pptx; do
  ibisOffice --export pdf --out-dir dist/ "$file"
done
```

### 2. Generate High-Resolution Web Thumbnail
```bash
# Export slide 1 as 1920px PNG into thumbnails/
ibisOffice --export png --range 1 --width 1920 --out-dir thumbnails/ presentation.pptx
```

### 3. Generate 2-in-1 Grayscale Meeting Handouts
```bash
ibisOffice --export pdf --handout 2 --print-color bw --print-frame \
  --handout-header "Board of Directors Meeting" \
  --handout-footer "CONFIDENTIAL" \
  --handout-number --out-dir handouts/ agenda.pptx
```

## Export fixed-layout documents to Markdown

```sh
ibisOffice --export md --out-dir ./out input.pdf
```

PDF, XPS (including OXPS), and OFD export extractable text in page order. Encrypted PDFs that open without a password (the owner only restricted printing or copying: RC4, AES-128 or AES-256 with the Standard security handler) are decrypted; a PDF that needs a user password reports so. Reading order within a page is inferred from character positions. Graphics and images decoded by the viewer are included in a positioned SVG for each page. Image-only pages require separate OCR. Semantic tables, signatures, and reproduction of the original layout require separate processing. DOCX Markdown round trips preserve the original EMF/WMF media bytes. Display of those formats in a browser depends on the viewer.

To keep the columns of tables, add `--text-layout physical`: each page's text goes into a ```` ```text ```` block, with each character at the column its position on the page gives (a half-width character one column, a full-width character two, like `pdftotext -layout`), and without Markdown escapes. The default, `--text-layout reading`, writes each line as Markdown with single spaces between words.

```sh
ibisOffice --export md --text-layout physical --out-dir ./out input.pdf
```

For the text alone, use `--export txt`: each page's lines, each page ended by a form feed (as `pdftotext` ends it), with no Markdown escapes and no graphics. Nothing is drawn and no image is decoded, so it is faster than `--export md`. `--text-layout physical` works here too.

```sh
ibisOffice --export txt --text-layout physical --out-dir ./out input.pdf
```
