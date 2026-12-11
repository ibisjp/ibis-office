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
    run_pages(file, out, data_dir, read_fonts, 0)
}

/// `run` with the first `pages` pages drawn (0 is every page, as the preview; 1 is the thumbnail's first page).
fn run_pages(file: &Path, out: &Path, data_dir: &Path, read_fonts: bool, pages: u32) -> Run {
    run_with(file, out, data_dir, read_fonts, pages, &[]).0
}

/// `run_pages` with more arguments for `ql_render` (`--footprint`, `--again <file> <out>`), and what the process printed on stderr.
fn run_with(file: &Path, out: &Path, data_dir: &Path, read_fonts: bool, pages: u32, extra: &[&str]) -> (Run, String) {
    let mut cmd = Command::new("/usr/bin/time");
    cmd.arg("-l").arg(env!("CARGO_BIN_EXE_ql_render")).arg(file).arg(out);
    cmd.args(extra);
    if pages > 0 {
        cmd.arg("--pages").arg(pages.to_string());
    }
    if read_fonts {
        cmd.arg("--read-fonts");
    }
    let output = cmd.env("HOME", data_dir).env("IBIS_DATA_DIR", data_dir).output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    let footprint = stderr.lines().find(|l| l.contains("peak memory footprint")).and_then(|l| l.split_whitespace().next()).and_then(|n| n.parse::<f64>().ok()).unwrap_or_else(|| panic!("no footprint in: {stderr}"));
    let rss = stderr.lines().find(|l| l.contains("maximum resident set size")).and_then(|l| l.split_whitespace().next()).and_then(|n| n.parse::<f64>().ok()).unwrap_or(0.0);
    // The first number printed is the first file's status (`--again` adds one for each file after it; the export prints the PDF's path too).
    let status = String::from_utf8_lossy(&output.stdout).lines().find_map(|l| l.trim().parse::<i32>().ok()).unwrap_or_else(|| panic!("no status: {} / {stderr}", String::from_utf8_lossy(&output.stdout)));
    (Run { status, footprint_mb: footprint / (1024.0 * 1024.0), rss_mb: rss / (1024.0 * 1024.0) }, stderr.into_owned())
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
    // The first page is what the thumbnail asks for (`max_pages` 1): the preview draws every page since ql-all-pages.
    let r = run_pages(file, &out, out_dir, false, 1);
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

/// One process draws several files, as an extension that serves several requests does (found 2026-12-06 in the Mac extension: the second file panicked in `font_metrics`, because the
/// shaped lines of the first file's text system were taken for the second's, the new text system having the address of the dropped one). Markdown and a tab-separated table twice
/// each, in one process: every status is 0 and every PDF has a page.
#[test]
fn ql9_several_files_in_one_process_all_draw() {
    let dir = tmp("ql9");
    let files = ["README.md", "test/coverage/auto-keys/docx-DBDY.p01.tsv", "README.md", "test/coverage/auto-keys/docx-DBDY.p01.tsv"];
    let outs: Vec<PathBuf> = (0..files.len()).map(|i| dir.join(format!("out{i}.pdf"))).collect();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ql_render"));
    cmd.arg(root().join(files[0])).arg(&outs[0]);
    for i in 1..files.len() {
        cmd.arg("--again").arg(root().join(files[i])).arg(&outs[i]);
    }
    cmd.env("IBIS_DATA_DIR", dir.join("data"));
    let output = cmd.output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let statuses: Vec<&str> = stdout.lines().filter(|l| l.trim().parse::<i32>().is_ok()).collect();
    assert_eq!(statuses, vec!["0"; files.len()], "every file draws: {stdout}\n{}", String::from_utf8_lossy(&output.stderr));
    for out in &outs {
        let bytes = std::fs::read(out).unwrap();
        assert!(pdf_pages(&bytes) >= 1, "{}", out.display());
    }
}

/// The parse of `ql_render --probe`'s line: (status, the main queue's longest answer in ms, the number of answers).
fn probe_line(text: &str) -> (i32, f64, usize) {
    let line = text.lines().rev().find(|l| l.starts_with("status ")).unwrap_or_else(|| panic!("no probe line in {text}"));
    let status = line.trim_start_matches("status ").split(';').next().unwrap().trim().parse().unwrap();
    let answers: usize = line.split("main queue answers ").nth(1).unwrap().split(':').next().unwrap().trim().parse().unwrap();
    let max: f64 = line.split("max ").nth(1).unwrap().trim_end_matches(" ms").trim().parse().unwrap();
    (status, max, answers)
}

/// ql-main-queue Q07: the drawing of a long file (152 pages) does not hold the main queue: the platform is made on the main thread once (a short step) and the drawing runs on the caller's thread,
/// so a `dispatch_async(main)` posted every 20 ms during the drawing is answered within 200 ms. (Before: the whole drawing was handed to the main queue, 2 s for 152 pages.) The pages and the text
/// are the export's (the all-pages tests, Q02).
#[test]
fn ql_q07_the_main_queue_is_not_held_by_a_long_drawing() {
    let file = root().join("test/benchmark/securities-registration-statement.docx");
    let dir = tmp("ql-q07");
    let output = Command::new(env!("CARGO_BIN_EXE_ql_render")).arg("--probe").arg(&file).arg(dir.join("a.pdf")).env("IBIS_DATA_DIR", &dir).env("HOME", &dir).output().unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let (status, max, answers) = probe_line(&text);
    assert_eq!(status, 0, "{text}");
    // The drawing lasts seconds: the pings (every 20 ms) were answered all along.
    assert!(answers >= 20, "only {answers} answers: {text}");
    assert!(max <= 200.0, "the main queue waited {max} ms: {text}");
    let pdf = std::fs::read(dir.join("a.pdf")).unwrap();
    assert!(pdf.starts_with(b"%PDF"));
}

/// Q6 (a cap above the page count): the iPhone's preview asks for the first 5 pages; a file of fewer is drawn whole (it was an error: "Slide 5 does not exist (4 slides in total)").
#[test]
fn ql6_a_cap_above_the_page_count_draws_the_whole_file() {
    let work = tmp("ql6cap");
    let file = root().join("test/editing/pptx-legacy-rich.odp");
    let count = |pages: u32| {
        let out = work.join(format!("cap{pages}.pdf"));
        let r = run_pages(&file, &out, &work, false, pages);
        assert_eq!(r.status, 0, "cap {pages}");
        pdf_pages(&std::fs::read(&out).unwrap())
    };
    let all = count(0);
    assert!(all >= 2 && all < 5, "the sample has fewer than 5 slides ({all}) and more than 1");
    assert_eq!(count(5), all, "a cap of 5 draws all {all}");
    assert_eq!(count(2), 2, "a cap below the count is the cap");
}

/// The number the process told after a drawing (`footprint-after N`, in MB), by the order of the drawings.
fn footprints_after(stderr: &str) -> Vec<f64> {
    stderr.lines().filter_map(|l| l.strip_prefix("footprint-after ")).filter_map(|n| n.trim().parse().ok()).collect()
}

/// Q6 (what a drawing leaves behind): the extension's process lives on for the next request, under its limit; after a 160-page docx the layout's caches were still held (189 MB on the
/// iOS simulator: the next file drew on top of it). Drawn again, and then a small file, the process does not grow by what a drawing held: each next request adds only its own part.
#[test]
fn ql6_a_drawing_gives_back_what_it_held() {
    let work = tmp("ql6held");
    let docx = root().join("test/benchmark/securities-registration-statement.docx");
    let readme = root().join("README.md");
    let (a, b, c) = (work.join("a.pdf"), work.join("b.pdf"), work.join("c.pdf"));
    let extra = ["--footprint", "--again", docx.to_str().unwrap(), b.to_str().unwrap(), "--again", readme.to_str().unwrap(), c.to_str().unwrap()];
    let (r, err) = run_with(&docx, &a, &work, false, 5, &extra);
    assert_eq!(r.status, 0);
    let after = footprints_after(&err);
    assert_eq!(after.len(), 3, "{err}");
    println!("peak {:.0} MB, after the docx {:.0} MB, after the same docx again {:.0} MB, after the README {:.0} MB", r.footprint_mb, after[0], after[1], after[2]);
    assert!(after[0] < r.footprint_mb, "the drawing's transient memory is given back ({:.0} MB left of the peak {:.0} MB)", after[0], r.footprint_mb);
    assert!(after[1] < after[0] + 15.0, "the same file again does not pile onto the first ({:.0} MB after {:.0} MB)", after[1], after[0]);
    assert!(after[2] < after[1] + 15.0, "a small file adds its own small part ({:.0} MB after {:.0} MB)", after[2], after[1]);
}
/// Q6 (the memory the extension may use): a process bounded to a budget (`--budget-mb`, as an extension on iOS is bounded to about 120 MB) does not go beyond it: the parts that do not fit
/// are refused (a card: status 4) and the layout stops when the room is gone (the pages so far); a small file is drawn as it is. 
#[test]
fn ql6_a_bounded_process_stays_in_its_budget_or_says_it_has_no_room() {
    let work = tmp("ql6bound");
    let docx = root().join("test/benchmark/securities-registration-statement.docx");
    let free = run_pages(&docx, &work.join("free.pdf"), &work, false, 5);
    assert_eq!(free.status, 0);
    println!("unbounded: {:.0} MB", free.footprint_mb);
    for fraction in [0.8, 0.6] {
        let budget = (free.footprint_mb * fraction) as u64;
        let out = work.join(format!("b{budget}.pdf"));
        let r = run_with(&docx, &out, &work, false, 5, &["--budget-mb", &budget.to_string()]).0;
        println!("budget {budget} MB: status {}, peak {:.0} MB", r.status, r.footprint_mb);
        assert!(r.status == 0 || r.status == 4, "budget {budget}: the status is a drawing or the card of low memory, not {}", r.status);
        assert!(r.footprint_mb < free.footprint_mb, "budget {budget}: the bound took memory off the peak");
        if r.status == 0 {
            assert!(r.footprint_mb <= budget as f64, "budget {budget}: peak {:.0} MB", r.footprint_mb);
            assert!(std::fs::read(&out).unwrap().starts_with(b"%PDF"));
        }
    }
    // A small file draws within a budget that is not small.
    let readme = root().join("README.md");
    let out = work.join("readme.pdf");
    let r = run_with(&readme, &out, &work, false, 0, &["--budget-mb", "150"]).0;
    assert_eq!(r.status, 0, "the README in 150 MB");
    assert!(pdf_pages(&std::fs::read(&out).unwrap()) >= 1);
}

/// What an extension's process holds before it reads a file, measured on the iOS simulator (`tasks/scratch/k0068/ios-measure8.txt`, `base=`): the 120 MB limit less this is the room a file has.
const IOS_BASE_MB: f64 = 16.0;

/// Q6 (the limit of the design, 120 MB): the two files of `test/benchmark` that take the most (the 160-page docx, the 13.7 MB workbook) are drawn within the room an extension has, or end
/// as the card of low memory; never beyond (the system would kill the extension). The process here holds more before it reads a file than the extension does (the window system), so the
/// bound is the limit moved by that difference: the same room over the process's own base, which a small file's drawing shows.
#[test]
fn ql6_the_files_that_take_the_most_stay_within_the_room_of_120mb_or_say_it_has_no_room() {
    let work = tmp("ql6worst");
    let readme = root().join("README.md");
    let base = run_pages(&readme, &work.join("base.pdf"), &work, false, 5).footprint_mb;
    let budget = (120.0 - IOS_BASE_MB + base).ceil();
    println!("the process's base {base:.0} MB: bound {budget:.0} MB");
    for name in ["securities-registration-statement.docx", "coffee-chain-sales-report.xlsx"] {
        let file = root().join("test/benchmark").join(name);
        let out = work.join(format!("{name}.pdf"));
        let r = run_with(&file, &out, &work, false, 5, &["--budget-mb", &budget.to_string()]).0;
        println!("{name}: status {}, peak {:.0} MB", r.status, r.footprint_mb);
        assert!(r.status == 0 || r.status == 4, "{name}: status {}", r.status);
        assert!(r.footprint_mb <= budget, "{name}: peak {:.0} MB is beyond the bound {budget:.0} MB", r.footprint_mb);
        if r.status == 0 {
            assert!(std::fs::read(&out).unwrap().starts_with(b"%PDF"));
        }
    }
}
