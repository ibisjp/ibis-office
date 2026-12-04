// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0068・K0069 (Mac): Q1 (the first page is a PDF), Q2 (the peak memory of the extension's work is under 100 MB without the downloaded fonts) and Q4 (the downloaded
//! fonts are not read). Each file is drawn by `ql_render` in a process of its own, measured with `/usr/bin/time -l` (`peak memory footprint`), as the design says.
#![cfg(target_os = "macos")]
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn tmp(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The formats the Mac has samples of (tsv, Markdown, xlsb, ODF presentation; the fixed layout ones wait for samples from Windows).
const FILES: [&str; 4] = ["test/coverage/auto-keys/docx-DBDY.p01.tsv", "README.md", "test/editing/xlsb-features.xlsb", "test/editing/pptx-legacy-rich.odp"];

/// A small XPS: one page with a filled rectangle (the viewer's scenarios, issue235_viewer.rs, use a line of Glyphs with no font in the package: nothing is drawn of it, so a path is drawn here); `blank`: the same page with nothing on it.
fn xps_bytes(blank: bool) -> Vec<u8> {
    use ibis_ooxml::zip::{EntryMeta, Writer};
    let mut w = Writer::new();
    let meta = EntryMeta::default();
    w.add("FixedDocSeq.fdseq", meta, br#"<?xml version="1.0" encoding="utf-8"?><FixedDocumentSequence xmlns="http://schemas.microsoft.com/xps/2005/06"><DocumentReference Source="Documents/1/FixedDoc.fdoc"/></FixedDocumentSequence>"#).unwrap();
    w.add("Documents/1/FixedDoc.fdoc", meta, br#"<?xml version="1.0" encoding="utf-8"?><FixedDocument xmlns="http://schemas.microsoft.com/xps/2005/06"><PageContent Source="Pages/1.fpage"/></FixedDocument>"#).unwrap();
    w.add("Documents/1/Pages/1.fpage", meta, r##"<?xml version="1.0" encoding="utf-8"?><FixedPage Width="793.7" Height="1122.5" xmlns="http://schemas.microsoft.com/xps/2005/06" xml:lang="ja-JP">{}</FixedPage>"##.replace("{}", if blank { "" } else { r##"<Path Data="M 50,50 L 300,50 L 300,200 L 50,200 Z" Fill="#FF112233"/>"## }).as_bytes()).unwrap();
    w.finish().unwrap()
}

/// A small OFD: one page with a filled rectangle; `blank`: the same page with nothing on it.
fn ofd_bytes(blank: bool) -> Vec<u8> {
    use ibis_ooxml::zip::{EntryMeta, Writer};
    let mut w = Writer::new();
    let meta = EntryMeta::default();
    w.add("OFD.xml", meta, br#"<?xml version="1.0" encoding="UTF-8"?><ofd:OFD xmlns:ofd="http://www.ofdspec.org/2016" Version="1.1"><ofd:DocBody><ofd:DocRoot>Doc_0/Document.xml</ofd:DocRoot></ofd:DocBody></ofd:OFD>"#).unwrap();
    w.add("Doc_0/Document.xml", meta, br#"<?xml version="1.0" encoding="UTF-8"?><ofd:Document xmlns:ofd="http://www.ofdspec.org/2016"><ofd:CommonData><ofd:PageArea><ofd:PhysicalBox>0 0 210 297</ofd:PhysicalBox></ofd:PageArea></ofd:CommonData><ofd:Pages><ofd:Page ID="1" BaseLoc="Pages/Page_0/Content.xml"/></ofd:Pages></ofd:Document>"#).unwrap();
    let object = if blank { "" } else { r#"<ofd:PathObject ID="4" Boundary="20 40 100 60" Fill="true"><ofd:FillColor Value="30 60 90"/><ofd:AbbreviatedData>M 0 0 L 100 0 L 100 60 L 0 60 C</ofd:AbbreviatedData></ofd:PathObject>"# };
    let page = format!(r#"<?xml version="1.0" encoding="UTF-8"?><ofd:Page xmlns:ofd="http://www.ofdspec.org/2016"><ofd:Content><ofd:Layer ID="1">{object}</ofd:Layer></ofd:Content></ofd:Page>"#);
    let page = page.as_bytes();
    w.add("Doc_0/Pages/Page_0/Content.xml", meta, page).unwrap();
    w.finish().unwrap()
}

struct Run {
    status: i32,
    /// `peak memory footprint` (phys_footprint: the dirty and compressed memory; the limit of an extension is on this kind).
    footprint_mb: f64,
    /// `maximum resident set size` (RSS: it also counts the pages of mapped files), told beside it.
    rss_mb: f64,
}

/// `ql_render file out` under `/usr/bin/time -l`, with `data_dir` as the user's data folder (`IBIS_DATA_DIR`).
fn run(file: &Path, out: &Path, data_dir: &Path, read_fonts: bool) -> Run {
    let mut cmd = Command::new("/usr/bin/time");
    cmd.arg("-l").arg(env!("CARGO_BIN_EXE_ql_render")).arg(file).arg(out);
    if read_fonts {
        cmd.arg("--read-fonts");
    }
    let output = cmd.env("HOME", data_dir).env("IBIS_DATA_DIR", data_dir).output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    let footprint = stderr.lines().find(|l| l.contains("peak memory footprint")).and_then(|l| l.split_whitespace().next()).and_then(|n| n.parse::<f64>().ok()).unwrap_or_else(|| panic!("no footprint in: {stderr}"));
    let rss = stderr.lines().find(|l| l.contains("maximum resident set size")).and_then(|l| l.split_whitespace().next()).and_then(|n| n.parse::<f64>().ok()).unwrap_or(0.0);
    let status = String::from_utf8_lossy(&output.stdout).lines().last().unwrap_or("").trim().parse().unwrap_or_else(|_| panic!("no status: {} / {stderr}", String::from_utf8_lossy(&output.stdout)));
    Run { status, footprint_mb: footprint / (1024.0 * 1024.0), rss_mb: rss / (1024.0 * 1024.0) }
}

/// The number of pages of a PDF (its `/Type /Page` objects, not `/Pages`).
fn pdf_pages(bytes: &[u8]) -> usize {
    let text = String::from_utf8_lossy(bytes);
    let mut n = 0;
    for (i, _) in text.match_indices("/Type") {
        let rest = text[i + 5..].trim_start();
        if rest.starts_with("/Page") && !rest.starts_with("/Pages") {
            n += 1;
        }
    }
    n
}

/// The first page's PDF of a file: one page (`%PDF`, status 0).
fn first_page(file: &Path, out_dir: &Path) -> (String, Vec<u8>) {
    let sample = file.file_name().unwrap().to_string_lossy().into_owned();
    let out = out_dir.join(format!("{sample}.pdf"));
    let r = run(file, &out, out_dir, false);
    assert_eq!(r.status, 0, "{sample}");
    let bytes = std::fs::read(&out).unwrap_or_else(|e| panic!("{sample}: {e}"));
    assert!(bytes.starts_with(b"%PDF"), "{sample}");
    assert_eq!(pdf_pages(&bytes), 1, "{sample}: one page");
    (sample, bytes)
}

/// Q1: each sample's first page is a PDF with one page and some content (the formats the export draws: tsv, Markdown, xlsb, ODF).
#[test]
fn ql1_each_format_gives_a_first_page() {
    let work = tmp("ql1");
    for file in FILES.iter().map(|f| root().join(f)) {
        let (sample, bytes) = first_page(&file, &work);
        assert!(bytes.len() > 1500, "{sample}: a page with something on it ({} bytes)", bytes.len());
    }
}

/// The number of fill-colour operations (`rg`) in the page's content streams: the white paper's, and one for each thing painted over it.
fn fills(pdf: &[u8]) -> usize {
    let (mut count, mut at) = (0, 0);
    while let Some(i) = pdf[at..].windows(6).position(|w| w == b"stream") {
        let start = at + i + 6;
        let Some(end) = pdf[start..].windows(9).position(|w| w == b"endstream") else { break };
        if let Ok(inflated) = miniz_oxide::inflate::decompress_to_vec_zlib(pdf[start..start + end].trim_ascii()) {
            count += inflated.windows(3).filter(|w| w == b" rg").count();
        }
        at = start + end + 9;
    }
    count
}

/// Q1 (xps, oxps, ofd; the samples are written here): the first page is drawn, that is, it is more than the same page left blank. (It failed until the export painted the pages of a fixed layout file: it opens as
/// blank slides carrying the file's bytes (`shell::fixed_layout::open_fixed_layout`), and its pages are painted when a window shows them (`ibis_office_pdf::render::paint_page_scene`), which
/// the export's loop did not do: the PDF had the white paper only (the same 1469 bytes with a rectangle in the file and without). The export now paints the page into the window whose paints it records, as the window does.)
#[test]
fn ql1_fixed_layout_formats_give_a_drawn_first_page() {
    let work = tmp("ql1-fixed");
    for (name, bytes, blank) in [("sample.xps", xps_bytes(false), xps_bytes(true)), ("sample.oxps", xps_bytes(false), xps_bytes(true)), ("sample.ofd", ofd_bytes(false), ofd_bytes(true))] {
        let file = work.join(name);
        std::fs::write(&file, bytes).unwrap();
        let blank_file = work.join(format!("blank-{name}"));
        std::fs::write(&blank_file, blank).unwrap();
        let (_, drawn) = first_page(&file, &work);
        let (_, empty) = first_page(&blank_file, &work);
        assert!(fills(&drawn) > fills(&empty), "{name}: the page with a rectangle paints more than the blank page ({} fills against {})", fills(&drawn), fills(&empty));
    }
}

/// Q2: the peak footprint stays under 100 MB (the extension's limit is about 120 MB) with no downloaded fonts.
#[test]
fn ql2_peak_memory_stays_under_100mb() {
    let work = tmp("ql2");
    let mut over = Vec::new();
    for file in FILES.iter().map(|f| root().join(f)) {
        let sample = file.file_name().unwrap().to_string_lossy().into_owned();
        let out = work.join(format!("{sample}.pdf"));
        let r = run(&file, &out, &work, false);
        println!("{sample}: footprint {:.0} MB, rss {:.0} MB", r.footprint_mb, r.rss_mb);
        assert_eq!(r.status, 0, "{sample}");
        if r.footprint_mb >= 100.0 {
            over.push(format!("{sample}: {:.0} MB", r.footprint_mb));
        }
    }
    assert!(over.is_empty(), "over 100 MB: {over:?}");
}

/// Which of the process's views show the font file: (vmmap lists a mapped region of it, lsof lists it as open). The process is kept alive after the drawing
/// (`QL_HOLD_SECONDS`, the bin's way of being looked at) and looked at once its status line is out.
fn font_seen(file: &Path, out: &Path, data_dir: &Path, read_fonts: bool, needle: &str) -> (bool, bool) {
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ql_render"));
    cmd.arg(file).arg(out);
    if read_fonts {
        cmd.arg("--read-fonts");
    }
    let mut child = cmd.env("HOME", data_dir).env("IBIS_DATA_DIR", data_dir).env("QL_HOLD_SECONDS", "20").stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    // The export prints the PDF's path; the status is the last line, a number.
    while let Some(Ok(line)) = lines.next() {
        if line.trim().parse::<i32>().is_ok() {
            break;
        }
    }
    let pid = child.id().to_string();
    let seen = |tool: &str, args: &[&str]| {
        let output = Command::new(tool).args(args).output().unwrap();
        String::from_utf8_lossy(&output.stdout).contains(needle)
    };
    let result = (seen("/usr/bin/vmmap", &[&pid]), seen("/usr/sbin/lsof", &["-p", &pid]));
    let _ = child.kill();
    let _ = child.wait();
    result
}

/// Q4: the downloaded fonts are not read. A font in the user's data folder is, in the run that reads fonts, mapped into the process or opened (vmmap or lsof names its file);
/// in the run that does not (the extension's), neither names it and the memory is what it is without it (+10 MB). The growth (told, it is no longer a test: the fonts are mapped now) is printed.
#[test]
fn ql4_downloaded_fonts_are_not_read() {
    let font = Path::new("/System/Library/Fonts/Supplemental/Arial Unicode.ttf");
    if !font.exists() {
        eprintln!("no large font on this Mac: skipped");
        return;
    }
    let bare = tmp("ql4-bare");
    let with_font = tmp("ql4-font");
    let dir = with_font.join("ibisOffice/fonts/big");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(font, dir.join("QlBigFont.ttf")).unwrap();
    let file = root().join("test/editing/xlsb-features.xlsb");
    let base = run(&file, &bare.join("a.pdf"), &bare, false);
    let ignored = run(&file, &with_font.join("b.pdf"), &with_font, false);
    let read = run(&file, &with_font.join("c.pdf"), &with_font, true);
    println!("no font {:.0} MB, font ignored {:.0} MB, font read {:.0} MB", base.footprint_mb, ignored.footprint_mb, read.footprint_mb);
    assert!(ignored.footprint_mb <= base.footprint_mb + 10.0, "the font is not read: the memory is the same");
    let (map_read, open_read) = font_seen(&file, &with_font.join("d.pdf"), &with_font, true, "QlBigFont.ttf");
    assert!(map_read || open_read, "the control: the run that reads fonts has the font file mapped (vmmap: {map_read}) or open (lsof: {open_read})");
    let (map_ignored, open_ignored) = font_seen(&file, &with_font.join("e.pdf"), &with_font, false, "QlBigFont.ttf");
    assert!(!map_ignored && !open_ignored, "the run that does not read fonts has no view of the font file (vmmap: {map_ignored}, lsof: {open_ignored})");
}
