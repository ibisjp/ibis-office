// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0426 (design: tasks/doc/test-design/K0426.md; T01... are its numbers): while a long file is read, and until it is laid out, the window's thread goes on answering. No test here has a time in it: the
//! thread is run a turn at a time (`Scenario::turns`; between two turns the system can give the application a tap, in the middle of one it cannot), and the longest turn of a file is compared
//! with that of the same file 16 times as long.
use crate::shell::scenario::Scenario;
use crate::xlsx::scenarios::SheetSteps;
use ibis_formats::Kind;
use ibis_formats::ibis_ooxml::Package;
use std::path::PathBuf;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0426_t01_no_turn_grows_with_the_paragraphs_of_a_document", t01 as fn()),
        ("shell::k0426_t02_no_turn_grows_with_the_rows_of_a_table", t02),
        ("shell::k0426_t03_no_turn_grows_with_the_rows_of_a_workbook", t03),
        ("shell::k0426_t04_no_turn_grows_with_the_slides_of_a_presentation", t04),
        ("shell::k0426_t05_a_file_closed_while_it_opens_is_closed_at_once", t05),
        ("shell::k0426_t06_taps_while_a_file_opens_change_nothing_of_it", t06),
        ("shell::k0426_t07_what_is_typed_as_soon_as_it_shows_is_kept", t07),
        ("shell::k0426_t08_an_empty_file_and_a_file_of_one", t08),
        ("shell::k0426_t09_a_typeface_is_not_looked_for_again_for_every_character", t09),
        ("shell::k0426_t10_a_typeface_that_comes_late_is_used", t10),
        ("shell::k0426_t11_a_typeface_replaced_and_put_back", t11),
        ("shell::k0426_t12_a_name_replaced_in_one_presentation_is_itself_in_the_next", t12),
        ("shell::k0426_t13_the_least_a_turn_can_do_comes_to_an_end", t13),
        ("shell::k0426_t14_laid_out_in_pieces_the_pages_are_those_of_one_go", t14),
        ("shell::k0426_t15_the_document_comes_with_all_its_pages", t15),
        ("shell::k0426_t16_a_typeface_that_comes_between_two_pieces", t16),
        ("shell::k0426_t17_another_file_and_another_tab_between_two_pieces", t17),
        ("shell::k0426_t18_closed_between_two_pieces_the_next_file_is_itself", t18),
        ("shell::k0426_t19_what_is_typed_between_two_pieces_is_not_in_the_document", t19),
        ("shell::k0426_t20_no_number_of_pages_is_shown_before_all_are_laid_out", t20),
        ("shell::k0426_t21_what_needs_all_the_pages_gets_them_in_one_go", t21),
        ("shell::k0426_t22_the_kept_lines_emptied_on_the_way_come_to_an_end", t22),
        ("shell::k0426_t23_paragraphs_beside_shapes_come_to_an_end", t23),
        ("shell::k0426_t24_read_again_in_its_window_between_two_pieces", t24),
        ("shell::k0426_t25_saved_while_it_loads_the_file_is_not_written_over", t25),
        ("shell::k0426_t26_what_is_typed_while_the_file_is_read_again_is_kept", t26),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Of {
    Paragraphs,
    TableRows,
    SheetRows,
    Slides,
}

const ALL: [Of; 4] = [Of::Paragraphs, Of::TableRows, Of::SheetRows, Of::Slides];

/// Some words, not the same in two places (a layout kept for a text seen before must not make a long file look short).
fn words(n: usize) -> String {
    format!("Item {n}: the quarter's figure is {} and the next one's {}, as the {n}th note of the report says in its own words.", n * 37 % 9973, n * 61 % 9967)
}

fn between<'a>(xml: &'a str, from: &str, to: &str) -> (&'a str, &'a str, &'a str) {
    let a = xml.find(from).unwrap_or_else(|| panic!("no {from}"));
    let b = xml.rfind(to).unwrap_or_else(|| panic!("no {to}")) + to.len();
    (&xml[..a], &xml[a..b], &xml[b..])
}

/// Where these tests' files are: made once (`private_dir` empties it each time, and a test has several files at once).
fn folder() -> &'static std::path::Path {
    static FOLDER: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    FOLDER.get_or_init(|| crate::test_support::private_dir("k0426"))
}

/// A file with `n` of what `of` says.
fn file(of: Of, n: usize) -> PathBuf {
    file_in(of, n, None)
}

/// `file`, its text in `typeface` (`None`: the blank file's own).
fn file_in(of: Of, n: usize, typeface: Option<&str>) -> PathBuf {
    let kind = match of {
        Of::Paragraphs | Of::TableRows => Kind::Document,
        Of::SheetRows => Kind::Workbook,
        Of::Slides => Kind::Presentation,
    };
    let mut package = Package::open(ibis_formats::blank_file(kind).expect("a blank file")).expect("a package");
    let read = |p: &Package, part: &str| String::from_utf8(p.read(part).unwrap_or_else(|_| panic!("{part}"))).expect("UTF-8");
    match of {
        Of::Paragraphs | Of::TableRows => {
            let part = "word/document.xml";
            let xml = read(&package, part);
            let at = xml.find("<w:body>").expect("the body") + "<w:body>".len();
            let mut body = String::new();
            if of == Of::TableRows {
                body.push_str("<w:tbl><w:tblPr><w:tblW w:w=\"9000\" w:type=\"dxa\"/></w:tblPr><w:tblGrid><w:gridCol w:w=\"3000\"/><w:gridCol w:w=\"6000\"/></w:tblGrid>");
            }
            for i in 0..n {
                let paragraph = format!("<w:p><w:r>{}<w:t>{}</w:t></w:r></w:p>", typeface.map_or(String::new(), |f| format!("<w:rPr><w:rFonts w:ascii=\"{f}\" w:hAnsi=\"{f}\"/></w:rPr>")), words(i));
                if of == Of::TableRows {
                    body.push_str(&format!("<w:tr><w:tc><w:tcPr><w:tcW w:w=\"3000\" w:type=\"dxa\"/></w:tcPr><w:p><w:r><w:t>{i}</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:tcW w:w=\"6000\" w:type=\"dxa\"/></w:tcPr>{paragraph}</w:tc></w:tr>"));
                } else {
                    body.push_str(&paragraph);
                }
            }
            if of == Of::TableRows {
                body.push_str("</w:tbl>");
            }
            package.set_bytes(part, format!("{}{body}{}", &xml[..at], &xml[at..]).into_bytes());
        }
        Of::SheetRows => {
            let part = "xl/worksheets/sheet1.xml";
            let xml = read(&package, part);
            let mut rows = String::from("<sheetData>");
            for i in 1..=n {
                rows.push_str(&format!("<row r=\"{i}\"><c r=\"A{i}\"><v>{i}</v></c><c r=\"B{i}\" t=\"inlineStr\"><is><r>{}<t>{}</t></r></is></c><c r=\"C{i}\"><f>A{i}*2</f><v>{}</v></c></row>", typeface.map_or(String::new(), |f| format!("<rPr><sz val=\"11\"/><rFont val=\"{f}\"/></rPr>")), words(i), i * 2));
            }
            rows.push_str("</sheetData>");
            let xml = if xml.contains("<sheetData/>") {
                xml.replace("<sheetData/>", &rows)
            } else {
                let (before, _, after) = between(&xml, "<sheetData>", "</sheetData>");
                format!("{before}{rows}{after}")
            };
            package.set_bytes(part, xml.into_bytes());
        }
        Of::Slides => {
            let slide = read(&package, "ppt/slides/slide1.xml");
            let slide_rels = package.read("ppt/slides/_rels/slide1.xml.rels").expect("the slide's relationships");
            let (before, _, after) = between(&slide, "<p:sp>", "</p:sp>");
            let (mut types, mut rels, mut list) = (String::new(), String::new(), String::new());
            for i in 1..=n {
                let shapes: String = (0..6)
                    .map(|k| {
                        format!(
                            "<p:sp><p:nvSpPr><p:cNvPr id=\"{}\" name=\"t{k}\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"600000\" y=\"{}\"/><a:ext cx=\"9000000\" cy=\"800000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang=\"en-US\" sz=\"1400\">{}</a:rPr><a:t>{}</a:t></a:r></a:p></p:txBody></p:sp>",
                            k + 10,
                            300_000 + k * 1_000_000,
                            typeface.map_or(String::new(), |f| format!("<a:latin typeface=\"{f}\"/>")),
                            words(i * 10 + k)
                        )
                    })
                    .collect();
                package.set_bytes(&format!("ppt/slides/slide{i}.xml"), format!("{before}{shapes}{after}").into_bytes());
                package.set_bytes(&format!("ppt/slides/_rels/slide{i}.xml.rels"), slide_rels.clone());
                if i > 1 {
                    types.push_str(&format!("<Override PartName=\"/ppt/slides/slide{i}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>"));
                    rels.push_str(&format!("<Relationship Id=\"rIdK{i}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide{i}.xml\"/>"));
                    list.push_str(&format!("<p:sldId id=\"{}\" r:id=\"rIdK{i}\"/>", 1000 + i));
                }
            }
            for (part, end, more) in [("[Content_Types].xml", "</Types>", types), ("ppt/_rels/presentation.xml.rels", "</Relationships>", rels), ("ppt/presentation.xml", "</p:sldIdLst>", list)] {
                let xml = read(&package, part);
                assert_eq!(xml.matches(end).count(), 1, "{part}");
                package.set_bytes(part, xml.replace(end, &format!("{more}{end}")).into_bytes());
            }
        }
    }
    let ending = match kind {
        Kind::Document => "docx",
        Kind::Workbook => "xlsx",
        _ => "pptx",
    };
    let path = folder().join(format!("{of:?}-{n}-{}.{ending}", typeface.unwrap_or("own").replace(' ', "_")));
    std::fs::write(&path, package.save(ibis_formats::SaveOptions::default()).expect("saved")).expect("the file");
    path
}

/// How many of what `of` says the window has (0 while an empty document stands for the file).
fn shown(s: &mut Scenario, of: Of) -> usize {
    s.with(|e, _| {
        let p = e.presentation();
        match of {
            Of::Paragraphs => p.flow.as_ref().map_or(0, |f| f.body.len().saturating_sub(1)),
            Of::TableRows => p.flow.as_ref().map_or(0, |f| f.body.iter().map(|b| if let ibis_doc_model::Block::Table(t) = b { t.rows.len() } else { 0 }).sum()),
            Of::SheetRows => p.slides.first().and_then(|s| s.shapes.iter().find_map(|sh| if let ibis_doc_model::ShapeKind::Sheet(sheet) = &sh.kind { Some(sheet.cells.len() / 3) } else { None })).unwrap_or(0),
            Of::Slides => p.slides.len(),
        }
    })
}

/// Where the page is: a tap there meets no button.
const PAGE: (f32, f32) = (600.0, 420.0);

fn tap(s: &mut Scenario) {
    s.dispatch_without_drawing(Scenario::tap_events(gpui_kit::point(gpui_kit::px(PAGE.0), gpui_kit::px(PAGE.1))));
}

/// More turns than a file that is there needs until the window has nothing more to do (more than ten for each of the slides of the longest presentation here).
const TOO_MANY_AFTER: usize = 2_000;

/// The taps after the file is there, where the page answers them (`open`).
const TAPS_AFTER: Option<usize> = Some(3);

/// Opens `path` as ファイル > 開く does, a turn at a time, until nothing more is asked for: the work of the longest turn (a tap's own turn too), and the turns.
/// `taps`: a tap after each turn while the file is read and laid out, and after so many turns once it is there (a slide answers each tap with another drawing: a tap after each of those would go
/// on for ever); `None`: no tap at all. A window that goes on asking for turns once the file is there fails, whatever was tapped.
fn open(s: &mut Scenario, of: Of, n: usize, taps: Option<usize>) -> (u64, usize) {
    let path = file(of, n);
    let (_, mut longest) = s.one_turn(|s| s.update_without_settle(|e, w, cx| e.open_path(path, None, w, cx)));
    let (mut count, mut after) = (1, 0);
    s.turns(200, |s, work| {
        longest = longest.max(work);
        count += 1;
        assert!(count < TOO_MANY, "{of:?}, {n}: the file does not come to be there: {count} turns");
        let there = !s.with(|e, _| e.loading) && shown(s, of) == n;
        after += usize::from(there);
        assert!(
            after < TOO_MANY_AFTER,
            "{of:?}, {n}: the file is there, and the window has gone on asking for a turn {after} times (taps: {taps:?}; its page changed its place {} times)",
            crate::shell::frame_stats::get("bounds_changed")
        );
        if taps.is_some_and(|most| !there || after <= most) {
            let (_, work) = s.one_turn(tap);
            longest = longest.max(work);
        }
        true
    });
    assert_eq!(shown(s, of), n, "{of:?}: all of the file is there");
    (longest, count)
}

/// The longest turn of a file `TIMES` as long is not longer in proportion: one that is of a limited size takes the same (1 time), one that does all of the file `TIMES` as much; the line is between
/// the two, as far from the one as from the other (the square root). The least of three openings of each: another program can only add to the work (caches, the first use of a typeface).
fn no_turn_grows(of: Of, few: usize) {
    const TIMES: usize = 16;
    let least = |n: usize| (0..3).map(|_| open(&mut Scenario::start_view(), of, n, TAPS_AFTER)).min().expect("three");
    let (small, big) = (least(few), least(few * TIMES));
    let ratio = big.0 as f64 / small.0 as f64;
    println!("k0426 {of:?}: {few}: longest turn {} of {}; {}: {} of {}; ratio {ratio:.2}", small.0, small.1, few * TIMES, big.0, big.1);
    assert!(ratio < (TIMES as f64).sqrt(), "{of:?}: the longest turn is {ratio:.1} times as long in a file {TIMES} times as long: the window does not answer while it runs");
}

/// T01. (8,000 paragraphs are about 250 pages.)
fn t01() {
    no_turn_grows(Of::Paragraphs, 500);
}

/// T02: one table over all the pages, which is one block of the document.
fn t02() {
    no_turn_grows(Of::TableRows, 200);
}

fn t03() {
    no_turn_grows(Of::SheetRows, 1000);
}

/// T04. First with no tap at all: a presentation nobody touches comes to rest (where it does not, it is the application that goes on asking for frames, and not what these tests press).
fn t04() {
    crate::shell::frame_stats::enable();
    crate::shell::frame_stats::take();
    let (_, turns) = open(&mut Scenario::start_view(), Of::Slides, 10, None);
    println!("k0426 Slides: 10, not touched: {turns} turns");
    no_turn_grows(Of::Slides, 10);
}

/// Closes the window's file: with its window (ファイル > 閉じる on a computer), or back to the start view in the same window (a phone, a tablet, the browser). It is gone in the same turn.
fn close(s: &mut Scenario, with_its_window: bool, what: &str) {
    assert!(s.with(|e, _| e.has_document), "{what}: there is a file to close");
    s.update_without_settle(|e, w, cx| {
        if with_its_window {
            e.close_file(&crate::shell::actions::CloseFile, w, cx);
        } else {
            e.back_to_start_on(true, w, cx);
        }
    });
    assert!(!s.with(|e, _| e.has_document), "{what}: closed at once");
    assert_eq!(s.window_open(), !with_its_window, "{what}: the window");
}

/// T05: the file is closed after each of the first turns in turn, in the two ways (`close`): it is gone in the same turn (the start view is there, or the window is not), and it does not come back when
/// its reading ends.
fn t05() {
    for (of, n) in [(Of::Paragraphs, 2000), (Of::SheetRows, 4000), (Of::Slides, 40)] {
        for after in [1usize, 2, 4] {
            for with_its_window in [false, true] {
                let what = format!("{of:?}, after {after} turns, with its window: {with_its_window}");
                let mut s = Scenario::start_view();
                let path = file(of, n);
                s.update_without_settle(|e, w, cx| e.open_path(path, None, w, cx));
                let mut count = 0;
                s.turns(200, |s, _| {
                    count += 1;
                    assert!(count < TOO_MANY, "{what}: it does not come to an end");
                    if count == after {
                        close(s, with_its_window, &what);
                    }
                    // (After each turn: a file that comes back and goes again is seen too.)
                    assert!(count < after || !s.with(|e, _| e.has_document), "{what}: it came back at turn {count}");
                    true
                });
                assert!(count >= after, "{what}: there were {count} turns");
                assert!(!s.with(|e, _| e.has_document || e.loading), "{what}: it does not come back");
                assert_eq!(s.window_open(), !with_its_window, "{what}: the window, in the end");
            }
        }
    }
}

/// The window drawn now (`Scenario::picture` alone is what was drawn last).
fn drawn_now(s: &mut Scenario) -> (u32, Vec<u8>) {
    s.draw_once();
    s.picture()
}

/// The window drawn when nothing on it moves any more: the menus of a table fade in by the wall clock, which no turn of the scenario's brings on. Two pictures further apart than any motion lasts, and
/// the same.
fn resting_picture(s: &mut Scenario) -> (u32, Vec<u8>) {
    const LONGER_THAN_A_MOTION: Duration = Duration::from_millis(500);
    let mut before = drawn_now(s);
    for _ in 0..20 {
        std::thread::sleep(LONGER_THAN_A_MOTION);
        let now = drawn_now(s);
        if now == before {
            return now;
        }
        before = now;
    }
    panic!("something on the window goes on moving");
}

/// T06: opened with a tap after each turn until it is there, the file is the same as opened with none: its content, what is on the screen at its start and at its end, and it is not changed. (Both
/// are tapped once when they are there: a tap then is one the page answers, by the caret in a table for one, and is no part of what is compared.)
fn t06() {
    for (of, n) in [(Of::Paragraphs, 1500), (Of::TableRows, 600), (Of::SheetRows, 3000), (Of::Slides, 30)] {
        let mut pictures = Vec::new();
        for taps in [false, true] {
            let mut s = Scenario::start_view();
            open(&mut s, of, n, if taps { Some(0) } else { None });
            crate::shell::caret::hold(Some(false));
            tap(&mut s);
            s.settle();
            assert!(!s.with(|e, _| e.is_dirty()), "{of:?}: opening is no change");
            let whole = s.with(|e, _| std::sync::Arc::new(e.presentation().clone()));
            let mut views = Vec::new();
            for key in ["cmd-home", "cmd-end"] {
                s.key(key);
                views.push(resting_picture(&mut s));
            }
            pictures.push((whole, views));
        }
        assert!(pictures[0].0 == pictures[1].0, "{of:?}: the content");
        for (i, at) in ["start", "end"].iter().enumerate() {
            assert!(pictures[0].1[i] == pictures[1].1[i], "{of:?}: the screen at the {at}");
        }
    }
}

/// T07: a letter typed in the first turn that has the document, which can be before it is all laid out: it is in the document in the end, once, at the start, and all the rest is as it was.
fn t07() {
    let n = 2000;
    let mut s = Scenario::start_view();
    let path = file(Of::Paragraphs, n);
    s.update_without_settle(|e, w, cx| e.open_path(path, None, w, cx));
    let mut typed = false;
    s.turns(200, |s, _| {
        if !typed && shown(s, Of::Paragraphs) == n {
            s.key_without_drawing("cmd-home");
            s.key_without_drawing("q");
            typed = true;
        }
        true
    });
    assert!(typed, "the document came");
    let texts = s.with(|e, _| e.presentation().flow.as_ref().expect("the document").body.iter().filter_map(|b| if let ibis_doc_model::Block::Paragraph(p) = b { Some(p.runs.iter().map(|r| if let ibis_doc_model::FlowRunKind::Text(t) = &r.kind { t.as_str() } else { "" }).collect::<String>()) } else { None }).collect::<Vec<_>>());
    assert_eq!(texts[0], format!("q{}", words(0)));
    for i in 1..n {
        assert_eq!(texts[i], words(i), "paragraph {i}");
    }
    s.key("cmd-z");
    assert!(!s.with(|e, _| e.is_dirty()), "undone, the document is as opened");
}

/// T08: the ends of the range: an empty document, one paragraph, one row, one slide open too, with a tap after each turn.
fn t08() {
    for of in ALL {
        open(&mut Scenario::start_view(), of, 1, TAPS_AFTER);
    }
    open(&mut Scenario::start_view(), Of::Paragraphs, 0, TAPS_AFTER);
    open(&mut Scenario::start_view(), Of::SheetRows, 0, TAPS_AFTER);
}

/// The lookups of a typeface's name (`typeface_lookup`) while a file is opened, laid out and drawn.
fn lookups(of: Of, n: usize) -> u64 {
    use ibis_office_base::frame_stats;
    frame_stats::enable();
    frame_stats::take();
    open(&mut Scenario::start_view(), of, n, None);
    frame_stats::get("typeface_lookup")
}

/// T09: every paragraph, row and slide has the same typefaces: 16 times as many of them do not make the lookups grow in proportion (the line as in `no_turn_grows`; it counts, so once is enough, after
/// an opening that finds what is found once for the application).
fn t09() {
    for (of, few) in [(Of::Paragraphs, 200), (Of::TableRows, 100), (Of::SheetRows, 200), (Of::Slides, 5)] {
        lookups(of, few);
        let (small, big) = (lookups(of, few), lookups(of, few * 16));
        println!("k0426 {of:?}: {few}: {small} lookups; {}: {big}", few * 16);
        assert!(big < small.max(1) * 4, "{of:?}: {small} lookups, and {big} in a file 16 times as long");
    }
}

/// A typeface no computer has: IBM Plex Sans under another name, of as many letters (no typeface here is drawn in IBM Plex Sans because it is missing).
const NEW_FACE: &str = "Kqv Zxyt Wjkq";

fn new_face() -> Vec<u8> {
    face_named(NEW_FACE)
}

/// `NEW_FACE`'s font under `name`, of 13 letters with two spaces (as long as the font's own name, so nothing in the file moves). The font's name table has each name twice, and both are changed: in
/// UTF-16 for Windows, and a byte a letter for the Mac, which is the one macOS goes by.
fn face_named(name: &str) -> Vec<u8> {
    let mut font = std::fs::read(crate::shell::scenario::repo_root().join("crates/ibis-office-app/fonts/IBMPlexSans-Regular.ttf")).expect("a font file");
    let number = |at: usize| u32::from_be_bytes(font[at..at + 4].try_into().expect("four bytes")) as usize;
    let entry = (12..).step_by(16).take(usize::from(font[5])).find(|at| &font[*at..at + 4] == b"name").expect("the name table");
    let table = number(entry + 8)..number(entry + 8) + number(entry + 12);
    let wide = |s: &str| s.encode_utf16().flat_map(u16::to_be_bytes).collect::<Vec<u8>>();
    let bytes = |s: &str| s.as_bytes().to_vec();
    for (from, to) in [("IBM Plex Sans", name.to_string()), ("IBMPlexSans", name.replace(' ', ""))] {
        for (from, to) in [(wide(from), wide(&to)), (bytes(from), bytes(&to))] {
            assert_eq!(from.len(), to.len(), "{name}: as long as the font's own name");
            let mut renamed = 0;
            for at in table.start..=table.end - from.len() {
                if font[at..].starts_with(&from) {
                    font[at..at + to.len()].copy_from_slice(&to);
                    renamed += 1;
                }
            }
            assert!(renamed > 0, "the font's names for Windows and for the Mac");
        }
    }
    font
}

fn show(path: &std::path::Path) -> Scenario {
    let s = Scenario::open(path.to_str().expect("a path"));
    crate::shell::caret::hold(Some(false));
    s
}

/// T10: a file in a typeface that is not there is drawn in another; the typeface comes while the file is open (セットアップ's download): the window is as one that opens the file after that, in all the
/// formats. (The typeface stays in the process: the pictures without it are taken first.)
fn t10() {
    let files: Vec<PathBuf> = [(Of::Paragraphs, 5), (Of::SheetRows, 5), (Of::Slides, 1)].iter().map(|(of, n)| file_in(*of, *n, Some(NEW_FACE))).collect();
    let without: Vec<_> = files.iter().map(|f| show(f).picture()).collect();
    // The document is the window that is open when it comes; the others open after it.
    let mut s = show(&files[0]);
    let font = new_face();
    assert!(s.update(move |_, _, cx| ibis_office_render::shape_view::add_fonts_now(cx, vec![font])));
    s.settle();
    let while_open = s.picture();
    drop(s);
    let after: Vec<_> = files.iter().map(|f| show(f).picture()).collect();
    for (i, f) in files.iter().enumerate() {
        assert!(after[i] != without[i], "{}: drawn in the typeface that came", f.display());
    }
    assert!(while_open == after[0], "the window that was open: as one opened now");
}

/// The slide's part of the window (its workspace), drawn now. (The rest says what was done: 元に戻す and やり直す can be pressed or not.)
fn slide_picture(s: &mut Scenario) -> (usize, Vec<u8>) {
    let scale = s.update(|_, w, _| w.scale_factor());
    let at = s.with(|e, _| e.workspace_bounds).expect("the workspace is laid out");
    let (width, pixels) = s.picture();
    let width = width as usize;
    let px = |v: gpui_kit::Pixels| (f32::from(v) * scale).round().max(0.0) as usize;
    let (left, right) = (px(at.left()), px(at.right()).min(width));
    let (top, bottom) = (px(at.top()), px(at.bottom()).min(pixels.len() / (width * 4)));
    assert!(left < right && top < bottom, "the slide is on the screen: {at:?}");
    (right - left, (top..bottom).flat_map(|y| pixels[(y * width + left) * 4..(y * width + right) * 4].iter().copied()).collect())
}

fn replace(s: &mut Scenario, from: &str, to: Option<&str>) {
    s.update(|e, _, cx| e.set_font_substitution(from, to, cx));
}

/// The slide of `path` with Arial replaced by Courier New, saved and opened again: what is to be drawn when it is replaced in an open window. (Not that of a file written in Courier New: the lines of a
/// name replaced are as far apart as that name's own.)
fn replaced_and_opened(path: &std::path::Path, name: &str) -> (usize, Vec<u8>) {
    let mut s = show(path);
    replace(&mut s, "Arial", Some("Courier New"));
    s.save_as(name);
    s.reload_saved();
    slide_picture(&mut s)
}

/// T11: 書体の置換: the slide after the change is as the file saved with it and opened again, undone as before, done again as after it.
pub(crate) fn t11() {
    let own = file_in(Of::Slides, 1, Some("Arial"));
    let slide = |s: &mut Scenario| s.with(|e, _| e.presentation().slides[0].shapes.iter().filter_map(|sh| sh.text_body().map(|t| format!("{t:?}"))).collect::<Vec<_>>());
    let wanted = replaced_and_opened(&own, "t11.pptx");
    let mut s = show(&own);
    let (before, text) = (slide_picture(&mut s), slide(&mut s));
    assert!(before != wanted, "the two typefaces look different here");
    replace(&mut s, "Arial", Some("Courier New"));
    assert_eq!(s.with(|e, _| e.font_substitutions().get("Arial").cloned()).as_deref(), Some("Courier New"), "the document has the replacement");
    let changed = slide_picture(&mut s);
    assert_drawn(&changed, &wanted, "T11 the replacement is drawn");
    assert_eq!(slide(&mut s), text, "the text and its format are as they were");
    s.key("cmd-z");
    assert!(s.with(|e, _| e.font_substitutions().is_empty()), "undone: no replacement");
    assert!(slide_picture(&mut s) == before, "undone");
    s.key("cmd-shift-z");
    assert_eq!(s.with(|e, _| e.font_substitutions().len()), 1, "done again: the replacement");
    assert!(slide_picture(&mut s) == changed, "done again");
}

/// `drawn` is `wanted`. When not, both are left in `target/k0426-t12/` as PNGs, and the message says where they differ: the run on Windows of 2026-12-25 failed only after 45 other scenarios, and nothing was
/// left of it to look at.
fn assert_drawn(drawn: &(usize, Vec<u8>), wanted: &(usize, Vec<u8>), what: &str) {
    if drawn == wanted {
        return;
    }
    let folder = crate::shell::scenario::repo_root().join("target/k0426-t12");
    std::fs::create_dir_all(&folder).expect("the folder of the pictures");
    let name: String = what.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let picture = |(width, pixels): &(usize, Vec<u8>)| image::RgbaImage::from_raw(*width as u32, (pixels.len() / 4 / width) as u32, pixels.clone()).expect("a picture");
    let (a, b) = (picture(drawn), picture(wanted));
    a.save(folder.join(format!("{name}-drawn.png"))).expect("saved");
    b.save(folder.join(format!("{name}-wanted.png"))).expect("saved");
    let differ: Vec<(u32, u32)> = a.enumerate_pixels().filter(|(x, y, p)| b.get_pixel_checked(*x, *y) != Some(*p)).map(|(x, y, _)| (x, y)).collect();
    let (xs, ys) = (differ.iter().map(|p| p.0), differ.iter().map(|p| p.1));
    let place = (xs.clone().min(), ys.clone().min(), xs.max(), ys.max());
    panic!("{what}: {} pixels differ in {place:?} of {:?} and {:?}; the pictures are in {}", differ.len(), a.dimensions(), b.dimensions(), folder.display());
}

/// T12: what one window found for a name is not the answer of another: a presentation where Arial is replaced, then one where it is not. Twice over: what the first round left is there for the second.
pub(crate) fn t12() {
    let path = file_in(Of::Slides, 1, Some("Arial"));
    let alone = slide_picture(&mut show(&path));
    let wanted = replaced_and_opened(&path, "t12.pptx");
    assert!(alone != wanted, "the two typefaces look different here");
    assert_drawn(&slide_picture(&mut show(&path)), &alone, "opened again, nothing replaced");
    for round in 1..=2 {
        let mut s = show(&path);
        assert_drawn(&slide_picture(&mut s), &alone, &format!("round {round} Arial before it is replaced"));
        replace(&mut s, "Arial", Some("Courier New"));
        assert_eq!(s.with(|e, _| e.font_substitutions().get("Arial").cloned()).as_deref(), Some("Courier New"), "round {round}: the document has the replacement");
        assert_drawn(&slide_picture(&mut s), &wanted, &format!("round {round} the replacement is drawn"));
        drop(s);
        assert_drawn(&slide_picture(&mut show(&path)), &alone, &format!("round {round} Arial is Arial in the next one"));
    }
}

// ---- The layout a piece at a time (T13 to T25) ---------------------------------------------------

use crate::docx::flow_layout::{self, Pagination};
use std::sync::Arc;
use std::time::Duration;

/// How much one turn of these tests lays out (`flow_layout::set_slice_for_tests`), as the application has it again at the end.
struct Slice;

impl Slice {
    fn set(slice: Option<Duration>) -> Self {
        flow_layout::set_slice_for_tests(slice);
        Self
    }
}

impl Drop for Slice {
    fn drop(&mut self) {
        flow_layout::set_slice_for_tests(None);
    }
}

fn saved(package: Package, name: &str) -> PathBuf {
    let path = folder().join(name);
    std::fs::write(&path, package.save(ibis_formats::SaveOptions::default()).expect("saved")).expect("the file");
    path
}

/// A document of `n` paragraphs in which a place depends on places after it: a table of contents (its lines have the page of their heading, `PAGEREF`, and there is one for each 20 paragraphs), the
/// number of pages in the first paragraph, a footnote in every seventh paragraph, a table here and there, and an index at the end.
fn mixed(n: usize) -> PathBuf {
    let mut package = Package::open(ibis_formats::blank_file(Kind::Document).expect("a blank file")).expect("a package");
    let read = |p: &Package, part: &str| String::from_utf8(p.read(part).unwrap_or_else(|_| panic!("{part}"))).expect("UTF-8");
    let field = |code: &str, shown: &str| format!("<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> {code} </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>{shown}</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>");
    let mut body = format!("<w:p><w:r><w:t xml:space=\"preserve\">Pages: </w:t></w:r>{}</w:p>", field("NUMPAGES", "1"));
    let headings: Vec<usize> = (0..n).step_by(20).collect();
    for (k, h) in headings.iter().enumerate() {
        let begin = if k == 0 { "<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> TOC \\o &quot;1-1&quot; \\h </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r>" } else { "" };
        let end = if k + 1 == headings.len() { "<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>" } else { "" };
        body.push_str(&format!("<w:p>{begin}<w:r><w:t>Heading {h}</w:t></w:r><w:r><w:tab/></w:r>{}{end}</w:p>", field(&format!("PAGEREF _Toc{h} \\h"), "1")));
    }
    let mut notes = String::new();
    for i in 0..n {
        if i % 20 == 0 {
            body.push_str(&format!("<w:p><w:pPr><w:keepNext/><w:outlineLvl w:val=\"0\"/></w:pPr><w:bookmarkStart w:id=\"{i}\" w:name=\"_Toc{i}\"/><w:r><w:rPr><w:b/></w:rPr><w:t>Heading {i}</w:t></w:r><w:bookmarkEnd w:id=\"{i}\"/></w:p>"));
        }
        let note = if i % 7 == 0 {
            notes.push_str(&format!("<w:footnote w:id=\"{}\"><w:p><w:r><w:footnoteRef/></w:r><w:r><w:t xml:space=\"preserve\"> {}</w:t></w:r></w:p></w:footnote>", i + 1, words(i + 3)));
            format!("<w:r><w:rPr><w:vertAlign w:val=\"superscript\"/></w:rPr><w:footnoteReference w:id=\"{}\"/></w:r>", i + 1)
        } else {
            String::new()
        };
        body.push_str(&format!("<w:p><w:r><w:t>{}</w:t></w:r>{note}</w:p>", words(i)));
        if i % 50 == 49 {
            let row: String = (0..3).map(|c| format!("<w:tc><w:tcPr><w:tcW w:w=\"3000\" w:type=\"dxa\"/></w:tcPr><w:p><w:r><w:t>{}</w:t></w:r></w:p></w:tc>", words(i + c))).collect();
            body.push_str(&format!("<w:tbl><w:tblPr><w:tblW w:w=\"9000\" w:type=\"dxa\"/></w:tblPr><w:tblGrid><w:gridCol w:w=\"3000\"/><w:gridCol w:w=\"3000\"/><w:gridCol w:w=\"3000\"/></w:tblGrid>{}</w:tbl>", format!("<w:tr>{row}</w:tr>").repeat(4)));
        }
    }
    // (Marked for making again: an index is made again as the file opens only then, K0453.)
    body.push_str(&format!("<w:p>{}</w:p>", field("INDEX \\c &quot;2&quot;", "words, 1").replacen("\"begin\"", "\"begin\" w:dirty=\"true\"", 1)));
    let part = "word/document.xml";
    let xml = read(&package, part);
    let at = xml.find("<w:body>").expect("the body") + "<w:body>".len();
    package.set_bytes(part, format!("{}{body}{}", &xml[..at], &xml[at..]).into_bytes());
    let main = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    package.set_bytes("word/footnotes.xml", format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><w:footnotes xmlns:w=\"{main}\">{notes}</w:footnotes>").into_bytes());
    for (part, end, more) in [
        ("[Content_Types].xml", "</Types>", "<Override PartName=\"/word/footnotes.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml\"/>"),
        ("word/_rels/document.xml.rels", "</Relationships>", "<Relationship Id=\"rIdK0426\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes\" Target=\"footnotes.xml\"/>"),
    ] {
        let xml = read(&package, part);
        if !xml.contains("footnotes") {
            package.set_bytes(part, xml.replace(end, &format!("{more}{end}")).into_bytes());
        }
    }
    saved(package, &format!("mixed-{n}.docx"))
}

/// One paragraph of `n` times the words: a step of the layout that is long whatever the slice.
fn one_long_paragraph(n: usize) -> PathBuf {
    let mut package = Package::open(ibis_formats::blank_file(Kind::Document).expect("a blank file")).expect("a package");
    let xml = String::from_utf8(package.read("word/document.xml").expect("the document")).expect("UTF-8");
    let at = xml.find("<w:body>").expect("the body") + "<w:body>".len();
    let text: String = (0..n).map(|i| words(i) + " ").collect();
    package.set_bytes("word/document.xml", format!("{}<w:p><w:r><w:t xml:space=\"preserve\">{text}</w:t></w:r></w:p>{}", &xml[..at], &xml[at..]).into_bytes());
    saved(package, &format!("one-paragraph-{n}.docx"))
}

/// More turns than any of these files needs, one for each step of the layout and the drawings between: a layout that starts again from its beginning for ever is found by it.
const TOO_MANY: usize = 50_000;

/// Opens `path` in the window a turn at a time, calling `between` after each turn; the turns there were.
fn open_in_turns(s: &mut Scenario, path: &std::path::Path, mut between: impl FnMut(&mut Scenario, usize)) -> usize {
    let path = path.to_path_buf();
    s.update_without_settle(|e, w, cx| e.open_path(path, None, w, cx));
    let mut count = 0;
    s.turns(200, |s, _| {
        count += 1;
        assert!(count < TOO_MANY, "the layout does not come to an end");
        between(s, count);
        true
    });
    count
}

/// The pages of the window's document, in words that hold every place of every item.
fn pages_of(s: &mut Scenario) -> Vec<String> {
    s.with(|e, _| flow_layout::pages(e.presentation().flow.as_ref().expect("a document"), &e.resources)).pages.iter().map(|p| format!("{p:?}")).collect()
}

fn kept(s: &mut Scenario) -> Vec<Arc<Pagination>> {
    s.with(|e, _| e.presentation().flow.as_ref().map_or(Vec::new(), flow_layout::kept_pages))
}

/// The pages of `path` laid out in one go, with nothing kept from before.
fn in_one_go(path: &std::path::Path) -> Vec<String> {
    let _slice = Slice::set(Some(Duration::MAX));
    flow_layout::clear_layout_caches();
    pages_of(&mut show(path))
}

#[track_caller]
fn same_pages(now: &[String], wanted: &[String], what: &str) {
    let first = now.iter().zip(wanted).position(|(a, b)| a != b);
    assert!(first.is_none() && now.len() == wanted.len(), "{what}: {} pages, {} in one go; the first that differs: {first:?}", now.len(), wanted.len());
}

/// T13: with the least a turn can do, each file is laid out to its end: many small blocks, one table, places that depend on later ones, and one paragraph and one cell longer than a page.
fn t13() {
    let _slice = Slice::set(Some(Duration::ZERO));
    for path in [file(Of::Paragraphs, 150), file(Of::TableRows, 80), mixed(150), one_long_paragraph(400)] {
        flow_layout::clear_layout_caches();
        let mut s = Scenario::start_view();
        let turns = open_in_turns(&mut s, &path, |_, _| {});
        let kept = kept(&mut s);
        println!("k0426 {}: {turns} turns", path.display());
        assert!(!kept.is_empty(), "{}: laid out when nothing more is asked for", path.display());
        assert!(!s.with(|e, _| e.is_dirty()));
    }
}

/// T14: every place on every page is the same in one go, with the application's own pieces and with the least pieces, and the last is really in more turns.
fn t14() {
    for path in [mixed(500), file(Of::Paragraphs, 1000), file(Of::TableRows, 300), one_long_paragraph(600)] {
        let wanted = in_one_go(&path);
        assert!(wanted.len() > 3, "{}: {} pages", path.display(), wanted.len());
        let mut turns = Vec::new();
        for slice in [Some(Duration::MAX), None, Some(Duration::ZERO)] {
            let _slice = Slice::set(slice);
            flow_layout::clear_layout_caches();
            let mut s = Scenario::start_view();
            turns.push(open_in_turns(&mut s, &path, |s, _| tap(s)));
            let ended = kept(&mut s);
            assert!(!ended.is_empty(), "{}, {slice:?}: laid out", path.display());
            same_pages(&ended.last().expect("kept").pages.iter().map(|p| format!("{p:?}")).collect::<Vec<_>>(), &wanted, &format!("{}, {slice:?}", path.display()));
        }
        println!("k0426 {}: {} pages; turns in one go, as the application does and with the least pieces: {turns:?}", path.display(), wanted.len());
        // (One paragraph is one step, however long: the design stops only between two.)
        let one = path.file_name().is_some_and(|n| n.to_string_lossy().starts_with("one-paragraph"));
        if one {
            // For the record only: how long the window does not answer.
            flow_layout::clear_layout_caches();
            let _slice = Slice::set(Some(Duration::MAX));
            let mut s = show(&path);
            flow_layout::clear_layout_caches();
            let from = ibis_office_base::clock::Instant::now();
            pages_of(&mut s);
            println!("k0426 {}: {} pages, one step of {:?}", path.display(), wanted.len(), from.elapsed());
        }
        assert!(one || turns[2] > turns[0] + wanted.len(), "{}: {turns:?}: the least pieces are not one piece", path.display());
    }
}

/// The laid-out blocks that are kept of files the window does not have yet.
fn laid_out_ahead(s: &mut Scenario) -> usize {
    s.with(|e, _| flow_layout::cached_blocks_of_others(e.presentation().flow.as_ref()))
}

/// T15: the document comes with all its pages: until it does the window says that it is loading (and has nothing of the file), and from its first turn on its pages are there, each as in the end.
fn t15() {
    let path = mixed(300);
    let wanted = in_one_go(&path);
    let _slice = Slice::set(Some(Duration::ZERO));
    flow_layout::clear_layout_caches();
    let mut s = Scenario::start_view();
    let (mut before, mut seen) = (0, 0);
    open_in_turns(&mut s, &path, |s, turn| {
        if shown(s, Of::Paragraphs) < 300 {
            assert!(s.with(|e, _| e.loading), "after turn {turn}: no document, and the window does not say that it is loading");
            assert_eq!(shown(s, Of::Paragraphs), 0, "after turn {turn}: a part of the document");
            before += usize::from(laid_out_ahead(s) > 0);
            return;
        }
        let kept = kept(s);
        assert!(!s.with(|e, _| e.loading) && !kept.is_empty(), "after turn {turn}: the document without its pages");
        for p in kept.iter().take(5usize.saturating_sub(seen)) {
            same_pages(&p.pages.iter().map(|p| format!("{p:?}")).collect::<Vec<_>>(), &wanted, &format!("kept after turn {turn}"));
            seen += 1;
        }
    });
    assert!(before > 3 && seen > 0, "{before} turns between two pieces, {seen} with pages");
}

/// The turns after which something happens in T16 to T19, T21 and T24: the first that has laid something out, and some later, each while the file is still loading.
const MIDDLES: [usize; 3] = [1, 5, 40];

/// Goes on until nothing more is asked for, and calls `act` once: after the `after`th turn from when a file the window does not have yet began to be laid out (more is kept than `kept_before`).
/// `then` is called after each turn from there on.
fn in_the_middle(s: &mut Scenario, kept_before: usize, after: usize, mut act: impl FnMut(&mut Scenario), mut then: impl FnMut(&mut Scenario)) {
    let (mut count, mut there, mut done) = (0, 0, false);
    s.turns(200, |s, _| {
        count += 1;
        assert!(count < TOO_MANY, "the layout does not come to an end");
        if done {
            then(s);
        } else if laid_out_ahead(s) > kept_before {
            there += 1;
            if there == after {
                act(s);
                done = true;
            }
        }
        true
    });
    assert!(done, "there were {there} turns between two pieces, {after} are needed");
}

/// Opens `path` in a window with no document, with `act` as `in_the_middle` has it.
fn open_and(s: &mut Scenario, path: &std::path::Path, after: usize, mut act: impl FnMut(&mut Scenario)) {
    let path = path.to_path_buf();
    s.update_without_settle(|e, w, cx| e.open_path(path, None, w, cx));
    let kept_before = laid_out_ahead(s);
    in_the_middle(s, kept_before, after, |s| {
        assert!(s.with(|e, _| e.loading) && shown(s, Of::Paragraphs) == 0, "between two pieces the file is loading");
        act(s);
    }, |_| {});
}

/// T16: a typeface of the document comes between two pieces: the pages are as those of a window that opens the file after that, none of them with the widths of before.
fn t16() {
    for (i, after) in MIDDLES.into_iter().enumerate() {
        let name = ["Wjq Kvxz Ytqa", "Wjq Kvxz Ytqb", "Wjq Kvxz Ytqc"][i];
        let path = file_in(Of::Paragraphs, 400, Some(name));
        let without = in_one_go(&path);
        let _slice = Slice::set(Some(Duration::ZERO));
        flow_layout::clear_layout_caches();
        let mut s = Scenario::start_view();
        open_and(&mut s, &path, after, |s| {
            let font = face_named(name);
            assert!(s.update_without_settle(move |_, _, cx| ibis_office_render::shape_view::add_fonts_now(cx, vec![font])));
        });
        assert_eq!(shown(&mut s, Of::Paragraphs), 400, "all of the file is there");
        let now = kept(&mut s).last().expect("its pages").pages.iter().map(|p| format!("{p:?}")).collect::<Vec<_>>();
        drop(s);
        let wanted = in_one_go(&path);
        assert!(wanted != without, "the typeface changes the pages");
        same_pages(&now, &wanted, &format!("the typeface came after {after} turns"));
    }
}

/// T17: another document is opened between two pieces of the first. In a tab of its own: then each tab has its own document and pages, whichever is in front. In the same tab: the one asked for last
/// is there in the end, and the first does not come over it.
fn t17() {
    let (a, b) = (mixed(300), file(Of::Paragraphs, 200));
    let (pages_a, pages_b) = (in_one_go(&a), in_one_go(&b));
    let _slice = Slice::set(Some(Duration::ZERO));
    for after in MIDDLES {
        for own_tab in [true, false] {
            flow_layout::clear_layout_caches();
            let mut s = Scenario::start_view();
            open_and(&mut s, &a, after, |s| {
                let other = b.clone();
                s.update_without_settle(|e, w, cx| {
                    if own_tab {
                        e.open_path_in_new_tab(other, None, w, cx);
                    } else {
                        e.open_path(other, None, w, cx);
                    }
                });
            });
            let what = format!("opened after {after} turns, in a tab of its own: {own_tab}");
            assert_eq!(s.with(|e, _| e.tab_count()), if own_tab { 2 } else { 1 }, "{what}");
            assert_eq!(shown(&mut s, Of::Paragraphs), 200, "{what}: the second is in front");
            same_pages(&pages_of(&mut s), &pages_b, &format!("the second, {what}"));
            if own_tab {
                s.update_without_settle(|e, w, cx| e.select_tab(0, w, cx));
                s.turns(200, |_, _| true);
                assert!(!s.with(|e, _| e.loading), "{what}: the first is loaded too");
                same_pages(&pages_of(&mut s), &pages_a, &format!("the first, {what}"));
            }
        }
    }
}

/// T18: closed between two pieces: gone at once, what was left of its layout is not done, nothing comes back, and the next file has its own pages. The two ways a file is closed: back to the start view in
/// the same window (a phone, a tablet, the browser), and with its window (a computer), where what still waits for the window's thread finds no window.
fn t18() {
    let (a, b) = (mixed(300), file(Of::Paragraphs, 200));
    let wanted = in_one_go(&b);
    let _slice = Slice::set(Some(Duration::ZERO));
    for after in MIDDLES {
        for with_its_window in [false, true] {
            let what = format!("closed after {after} turns, with its window: {with_its_window}");
            flow_layout::clear_layout_caches();
            let mut s = Scenario::start_view();
            let first = a.clone();
            s.update_without_settle(|e, w, cx| e.open_path(first, None, w, cx));
            let kept_before = laid_out_ahead(&mut s);
            let left = std::cell::Cell::new(usize::MAX);
            in_the_middle(
                &mut s,
                kept_before,
                after,
                |s| {
                    assert!(s.with(|e, _| e.loading) && shown(s, Of::Paragraphs) == 0, "{what}: between two pieces the file is loading");
                    close(s, with_its_window, &what);
                    left.set(laid_out_ahead(s));
                },
                |s| assert!(laid_out_ahead(s) <= left.get(), "{what}: the closed file is still being laid out"),
            );
            assert!(!s.with(|e, _| e.has_document || e.loading), "{what}: it does not come back");
            // (Also what the turns after the last one the test saw could have done.)
            assert!(laid_out_ahead(&mut s) <= left.get(), "{what}: the closed file was laid out further");
            // The next file, in this window or in one of its own, with what the first left behind.
            if with_its_window {
                drop(s);
                s = Scenario::start_view();
            }
            open_in_turns(&mut s, &b, |_, _| {});
            assert_eq!(shown(&mut s, Of::Paragraphs), 200, "{what}: the next file is there");
            same_pages(&pages_of(&mut s), &wanted, &format!("the next file, {what}"));
        }
    }
}

/// T19: words typed between two pieces, while the window says that the file is loading: the document comes as it is in the file, not changed, and what is typed then is in it once, laid out as in
/// one go.
fn t19() {
    let path = mixed(300);
    // (Opened by the same way as below: `Scenario::open` leaves out the zoom of the file.)
    let as_opened = {
        let _slice = Slice::set(Some(Duration::MAX));
        flow_layout::clear_layout_caches();
        let mut s = Scenario::start_view();
        open_in_turns(&mut s, &path, |_, _| {});
        s.with(|e, _| Arc::new(e.presentation().clone()))
    };
    let _slice = Slice::set(Some(Duration::ZERO));
    let first = |s: &mut Scenario| s.with(|e, _| format!("{:?}", e.presentation().flow.as_ref().expect("the document").body[0]));
    for after in MIDDLES {
        flow_layout::clear_layout_caches();
        let mut s = Scenario::start_view();
        open_and(&mut s, &path, after, |s| {
            s.key_without_drawing("cmd-home");
            "qqqq".chars().for_each(|_| s.key_without_drawing("q"));
            s.key_without_drawing("enter");
            s.key_without_drawing("backspace");
        });
        assert!(s.with(|e, _| *e.presentation() == *as_opened), "typed after {after} turns: the document is as in the file");
        assert!(!s.with(|e, _| e.is_dirty()), "typed after {after} turns: not changed");
        s.key("cmd-home");
        "qqqq".chars().for_each(|_| s.key("q"));
        assert_eq!(first(&mut s).matches("qqqq").count(), 1, "after {after} turns: {}", first(&mut s));
        let now = pages_of(&mut s);
        flow_layout::clear_layout_caches();
        flow_layout::set_slice_for_tests(Some(Duration::MAX));
        let wanted = pages_of(&mut s);
        flow_layout::set_slice_for_tests(Some(Duration::ZERO));
        same_pages(&now, &wanted, &format!("typed after {after} turns"));
    }
}

/// T20: no number of pages that is not the last one is on the screen: while the file is loading the status bar says none, or the one page of the empty document that stands for it, and there is no more
/// than that to scroll over; from the first turn with the document both are those at the end, so the scrollbar and the place in the text do not jump about.
fn t20() {
    let path = mixed(300);
    let wanted = in_one_go(&path).len();
    assert!(wanted > 3, "{wanted} pages");
    let _slice = Slice::set(Some(Duration::ZERO));
    flow_layout::clear_layout_caches();
    let mut s = Scenario::start_view();
    let mut seen = std::collections::BTreeMap::new();
    let mut before = 0;
    open_in_turns(&mut s, &path, |s, turn| {
        let loaded = shown(s, Of::Paragraphs) >= 300;
        before += usize::from(!loaded && laid_out_ahead(s) > 0);
        let said = s.status_texts().iter().find_map(|t| t.rsplit_once(" / ").and_then(|(_, n)| n.trim().parse::<usize>().ok()));
        let scrolled = s.with(|e, _| e.presentation().slides.len());
        seen.entry((loaded, said, scrolled)).or_insert(turn);
    });
    let wrong: Vec<_> = seen.iter().filter(|((loaded, said, scrolled), _)| if *loaded { *said != Some(wanted) || *scrolled != wanted } else { said.is_some_and(|n| n > 1) || *scrolled > 1 }).collect();
    assert!(wrong.is_empty(), "{wanted} pages; (the document is there, the status bar's number, the pages to scroll over) and the turn it was first seen after: {wrong:?}");
    assert!(before > 3, "{before} turns between two pieces");
    assert!(seen.keys().any(|k| *k == (true, Some(wanted), wanted)), "at the end: {seen:?}");
}

/// T21: an export (which printing goes by) and `pages` (which `--check` and the tools of the MCP server go by) do not come back with a part: with the least pieces, and asked while a window is
/// between two pieces of the same file, they give what they give in one go; and the file the window then has is saved whole.
/// (The window, an export and the tools bring the fields up to date first, the index among them: `opened` is that way outside a window, always in one go. A file only read, `as_read`, has the index as
/// it is written in the file. Each is compared with itself in one go, and the window's document in pieces with the window's in one go: a field written otherwise in pieces is found.)
fn t21() {
    let path = mixed(300);
    let (wanted, document) = {
        let _slice = Slice::set(Some(Duration::MAX));
        flow_layout::clear_layout_caches();
        let mut s = show(&path);
        (pages_of(&mut s), s.with(|e, _| e.presentation().flow.clone()).expect("the document"))
    };
    let laid_out = |s: &mut Scenario, fields: bool| {
        let mut read = ibis_formats::read(&std::fs::read(&path).expect("the file")).expect("read");
        let pages = s.with(|_, cx| {
            let resources = crate::render::shape_view::Resources::new(&read, cx);
            if fields {
                flow_layout::update_fields_on_open(&mut read, &resources);
            }
            flow_layout::pages(read.flow.as_ref().expect("a document"), &resources)
        });
        pages.pages.iter().map(|p| format!("{p:?}")).collect::<Vec<_>>()
    };
    let (as_read, opened) = {
        let _slice = Slice::set(Some(Duration::MAX));
        flow_layout::clear_layout_caches();
        let mut s = Scenario::start_view();
        (laid_out(&mut s, false), laid_out(&mut s, true))
    };
    same_pages(&opened, &wanted, "in one go, the tools' pages and the window's");
    let dir = crate::test_support::private_dir("k0426-export");
    ibis_office_base::clock::fix_wall_clock(Some(1_767_323_045_000));
    let pdf = || {
        let options = crate::export::Options {
            format: crate::export::Format::Pdf,
            out_dir: dir.clone(),
            name: "mixed".into(),
            width: 0,
            dpi: 0,
            slides: Vec::new(),
            layout: false,
            file_name: None,
            print_backgrounds: false,
            print_hidden_text: false,
            print_markup: false,
            markup_view: Default::default(),
            color: Default::default(),
            handout: None,
            frame: false,
            handout_landscape: false,
            paper: None,
            fit_paper: true,
            notes_pages: false,
            outline_pages: false,
            notes_source: None,
            pdfa: None,
            handout_marks: Default::default(),
        };
        crate::export::export(ibis_formats::read(&std::fs::read(&path).expect("the file")).expect("read"), &options).expect("exported");
        std::fs::read(dir.join("mixed.pdf")).expect("the PDF")
    };
    let cleared = |slice: Duration| {
        let _slice = Slice::set(Some(slice));
        flow_layout::clear_layout_caches();
        pdf()
    };
    let whole = cleared(Duration::MAX);
    assert!(cleared(Duration::MAX) == whole, "the same export twice is the same file here");
    assert!(cleared(Duration::ZERO) == whole, "exported with the least pieces");

    let saved = |s: &mut Scenario, name: &str| {
        let to = dir.join(name);
        let path = to.clone();
        s.update_without_settle(|e, w, _| e.save_to(path, w)).expect("saved");
        let package = Package::open(std::fs::read(to).expect("the saved file")).expect("a package");
        package.read("word/document.xml").expect("the document").to_vec()
    };
    let in_the_end = {
        let _slice = Slice::set(Some(Duration::MAX));
        flow_layout::clear_layout_caches();
        saved(&mut show(&path), "end.docx")
    };
    let _slice = Slice::set(Some(Duration::ZERO));
    for after in MIDDLES {
        flow_layout::clear_layout_caches();
        let mut s = Scenario::start_view();
        open_and(&mut s, &path, after, |s| {
            assert!(pdf() == whole, "exported after {after} turns");
            same_pages(&laid_out(s, false), &as_read, &format!("the file as read, asked for all after {after} turns"));
            same_pages(&laid_out(s, true), &opened, &format!("its fields brought up to date, asked for all after {after} turns"));
        });
        assert!(s.with(|e, _| e.presentation().flow.as_ref() == Some(&document)), "the window's document, its fields too, is as opened in one go (an export after {after} turns)");
        same_pages(&pages_of(&mut s), &wanted, &format!("the window's, after an export after {after} turns"));
        assert!(saved(&mut s, "loaded.docx") == in_the_end, "saved, loaded in pieces with an export after {after} turns");
    }
    ibis_office_base::clock::fix_wall_clock(None);
}

/// How many laid-out blocks are kept before all are thrown away, as the application has it again at the end.
struct MostPieces;

impl MostPieces {
    fn set(most: usize) -> Self {
        flow_layout::set_most_pieces_for_tests(Some(most));
        Self
    }
}

impl Drop for MostPieces {
    fn drop(&mut self) {
        flow_layout::set_most_pieces_for_tests(None);
    }
}

/// T22: a document of more blocks than are kept: what was laid out is thrown away on the way, again and again, and the layout comes to its end all the same, with the pages of one go.
fn t22() {
    let path = mixed(300);
    let wanted = in_one_go(&path);
    let blocks = flow_layout::cached_blocks();
    for most in [0, 40, blocks / 2] {
        assert!(most + 1 < blocks, "{blocks} blocks are more than {most}");
        let _most = MostPieces::set(most);
        for slice in [Some(Duration::ZERO), None] {
            let _slice = Slice::set(slice);
            flow_layout::clear_layout_caches();
            let mut s = Scenario::start_view();
            let turns = open_in_turns(&mut s, &path, |_, _| {});
            println!("k0426 {most} of {blocks} blocks kept, {slice:?}: {turns} turns");
            let ended = kept(&mut s);
            assert!(!ended.is_empty() && shown(&mut s, Of::Paragraphs) >= 300, "{most} kept, {slice:?}: the document is there with its pages");
            same_pages(&ended.last().expect("kept").pages.iter().map(|p| format!("{p:?}")).collect::<Vec<_>>(), &wanted, &format!("{most} kept, {slice:?}"));
        }
    }
}

/// `n` paragraphs, each with a rectangle at its right that its text goes round (`wrap`), or that lies over it.
fn beside_shapes(n: usize, wrap: bool) -> PathBuf {
    let mut package = Package::open(ibis_formats::blank_file(Kind::Document).expect("a blank file")).expect("a package");
    let xml = String::from_utf8(package.read("word/document.xml").expect("the document")).expect("UTF-8");
    let at = xml.find("<w:body>").expect("the body") + "<w:body>".len();
    let wrap_xml = if wrap { "<wp:wrapSquare wrapText=\"bothSides\"/>" } else { "<wp:wrapNone/>" };
    let body: String = (1..=n)
        .map(|i| {
            format!(
                "<w:p><w:r><w:drawing><wp:anchor xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" distT=\"0\" distB=\"0\" distL=\"114300\" distR=\"114300\" simplePos=\"0\" relativeHeight=\"{i}\" behindDoc=\"0\" locked=\"0\" layoutInCell=\"1\" allowOverlap=\"1\"><wp:simplePos x=\"0\" y=\"0\"/><wp:positionH relativeFrom=\"column\"><wp:posOffset>3000000</wp:posOffset></wp:positionH><wp:positionV relativeFrom=\"paragraph\"><wp:posOffset>0</wp:posOffset></wp:positionV><wp:extent cx=\"1500000\" cy=\"300000\"/><wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/>{wrap_xml}<wp:docPr id=\"{i}\" name=\"s{i}\"/><wp:cNvGraphicFramePr/><a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:graphicData uri=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\"><wps:wsp xmlns:wps=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\"><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1500000\" cy=\"300000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val=\"4472C4\"/></a:solidFill></wps:spPr><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r><w:r><w:t>{} {}</w:t></w:r></w:p>",
                words(i),
                words(i + n)
            )
        })
        .collect();
    package.set_bytes("word/document.xml", format!("{}{body}{}", &xml[..at], &xml[at..]).into_bytes());
    saved(package, &format!("beside-shapes-{n}-{wrap}.docx"))
}

/// T23: paragraphs beside shapes, whose lines are not kept: the layout does not go round the same ones for ever, and the pages are those of one go.
fn t23() {
    let path = beside_shapes(120, true);
    let wanted = in_one_go(&path);
    assert!(wanted != in_one_go(&beside_shapes(120, false)), "the text goes round the shapes");
    for slice in [Some(Duration::ZERO), None] {
        let _slice = Slice::set(slice);
        flow_layout::clear_layout_caches();
        let mut s = Scenario::start_view();
        let turns = open_in_turns(&mut s, &path, |s, _| tap(s));
        println!("k0426 120 paragraphs beside shapes, {slice:?}: {turns} turns");
        assert_eq!(shown(&mut s, Of::Paragraphs), 120, "{slice:?}: the document is there");
        let ended = kept(&mut s);
        same_pages(&ended.last().expect("its pages").pages.iter().map(|p| format!("{p:?}")).collect::<Vec<_>>(), &wanted, &format!("{slice:?}"));
    }
}

/// The file the window shows (`show` opens a copy of the file it is given: what is written over that one is not read again, and a save does not go there).
fn windows_file(s: &mut Scenario) -> PathBuf {
    s.with(|e, _| e.file_path()).expect("the window's file")
}

/// T24: a file another program changed is read again in its window, and between two pieces of that it is changed and read again: the text of the first reading never comes, and in the end the
/// window has the file as it is, in the same tab, not changed, with its own pages.
fn t24() {
    let [old, first, last] = [150, 300, 220].map(|n| std::fs::read(file(Of::Paragraphs, n)).expect("the file"));
    let wanted = in_one_go(&file(Of::Paragraphs, 220));
    let path = folder().join("read-again.docx");
    for after in MIDDLES {
        std::fs::write(&path, &old).expect("the file");
        flow_layout::clear_layout_caches();
        let mut s = show(&path);
        let _slice = Slice::set(Some(Duration::ZERO));
        assert_eq!(shown(&mut s, Of::Paragraphs), 150);
        let file = windows_file(&mut s);
        std::fs::write(&file, &first).expect("the file");
        s.update_without_settle(|e, w, cx| e.reload_external_update(w, cx));
        let kept_before = laid_out_ahead(&mut s);
        in_the_middle(&mut s, kept_before, after, |s| {
            assert_ne!(shown(s, Of::Paragraphs), 300, "between two pieces the window does not have the file");
            std::fs::write(&file, &last).expect("the file");
            s.update_without_settle(|e, w, cx| e.reload_external_update(w, cx));
        }, |s| assert_ne!(shown(s, Of::Paragraphs), 300, "after {after} turns: the first reading came"));
        assert_eq!(shown(&mut s, Of::Paragraphs), 220, "read again after {after} turns: the file as it is now");
        assert!(!s.with(|e, _| e.is_dirty() || e.loading), "read again after {after} turns");
        assert_eq!(s.with(|e, _| e.tab_count()), 1);
        same_pages(&pages_of(&mut s), &wanted, &format!("read again after {after} turns"));
    }
}

/// T25: 保存 is asked for between two pieces: nothing is written over the file (not the empty document that stands for it, not a part, and, of a file that is read again, not what the window had
/// before), and then the window has the file, not changed. Of a file that is read again, whose old content the window still shows, the user is told something each time it is refused.
/// That the file looked at is the one a save writes, and that the key saves, is seen at the end of each: a letter typed and the same key, and that file is another. So a save let through while the
/// file loads is one that fails `is_as_it_was`.
fn t25() {
    let [old, new] = [150, 300].map(|n| std::fs::read(file(Of::Paragraphs, n)).expect("the file"));
    let path = folder().join("save-while-loading.docx");
    let _slice = Slice::set(Some(Duration::ZERO));
    for again in [false, true] {
        for after in MIDDLES {
            let what = format!("read again: {again}, saved after {after} turns");
            std::fs::write(&path, if again { &old } else { &new }).expect("the file");
            flow_layout::clear_layout_caches();
            let mut s = if again { show(&path) } else { Scenario::start_view() };
            // The file that is there while it loads: the window's own (a copy of `path`, `windows_file`) or the one asked for.
            let file = if again { windows_file(&mut s) } else { path.clone() };
            let is_as_it_was = |when: &str| assert!(std::fs::read(&file).expect("the file") == new, "{what}: the file is written over ({when})");
            let save = |s: &mut Scenario| s.key_without_drawing("cmd-s");
            // (What the status bar says already is taken away first, so that what is there after the key is the key's.)
            let refused = |s: &mut Scenario| {
                s.update_without_settle(|e, _, _| e.status = None);
                save(s);
                assert!(s.with(|e, _| e.status.is_some() || e.alert.is_some()), "{what}: the save is refused, and nobody is told");
                // The link's save (`app_save_document` begins with this) is refused as the user's is.
                assert_eq!(link_save(s), Err("app_busy"), "{what}: the link's save");
            };
            if again {
                std::fs::write(&file, &new).expect("the file");
                s.update_without_settle(|e, w, cx| e.reload_external_update(w, cx));
                let kept_before = laid_out_ahead(&mut s);
                in_the_middle(&mut s, kept_before, after, refused, |_| is_as_it_was("after a turn"));
            } else {
                open_and(&mut s, &path, after, save);
            }
            is_as_it_was("in the end");
            assert_eq!(shown(&mut s, Of::Paragraphs), 300, "{what}: the window has the file");
            assert!(!s.with(|e, _| e.is_dirty() || e.loading), "{what}");
            // The same key, now that the file is there (and what was told is read): it writes this very file. So can the link.
            s.update(|e, _, cx| e.dismiss_alert(cx));
            assert_eq!(link_save(&mut s), Ok(()), "{what}: the link's save, once the file is there");
            is_as_it_was("the link only began a save, and ended it");
            let real = |p: &std::path::Path| std::fs::canonicalize(p).expect("the file");
            assert_eq!(real(&windows_file(&mut s)), real(&file), "{what}: the file looked at is the window's");
            s.key("cmd-home");
            s.key("q");
            s.key("cmd-s");
            assert!(std::fs::read(&file).expect("the file") != new, "{what}: the key saves to the file looked at (or this test proves nothing)");
            assert!(!s.with(|e, _| e.is_dirty()), "{what}: saved");
        }
    }
    saves_after_a_reading_that_failed();
}

/// Whether the window lets the link's save begin (it is ended again at once, nothing written), or the code it refuses with.
fn link_save(s: &mut Scenario) -> Result<(), &'static str> {
    use ibis_office_shell::live_access;
    let id = s.with_app(|cx| live_access::list(cx).first().map(|w| w.id.clone())).expect("the window is listed");
    let begun = s.with_app(|cx| live_access::begin_save(cx, &id, "by-link.docx").map(|_| ()).map_err(|(code, _)| code));
    if begun.is_ok() {
        s.with_app(|cx| live_access::end_save(cx, &id));
    }
    begun
}

/// The rest of T25: the file is gone when it is read again. That is told, the window keeps what it had, and it is not for ever a window whose file is being read: the same key saves, and the file is there
/// again with what is typed.
fn saves_after_a_reading_that_failed() {
    let path = folder().join("gone-while-loading.docx");
    std::fs::copy(file(Of::Paragraphs, 150), &path).expect("the file");
    let mut s = show(&path);
    let file = windows_file(&mut s);
    std::fs::remove_file(&file).expect("the file goes");
    s.update_without_settle(|e, w, cx| e.reload_external_update(w, cx));
    s.turns(200, |_, _| true);
    assert!(s.with(|e, _| e.alert.is_some()), "a file that cannot be read again is told");
    s.update(|e, _, cx| e.dismiss_alert(cx));
    assert_eq!(link_save(&mut s), Ok(()), "the link's save after a reading that failed");
    assert_eq!(shown(&mut s, Of::Paragraphs), 150, "the window keeps what it had");
    assert!(!file.exists(), "nothing is written by the reading");
    s.key("cmd-home");
    s.key("q");
    s.key("cmd-s");
    assert!(file.exists(), "the window still refuses to save after a reading that failed");
    let read = ibis_formats::read(&std::fs::read(&file).expect("the file")).expect("read");
    let first = read.flow.as_ref().expect("a document").body.iter().find_map(|b| if let ibis_doc_model::Block::Paragraph(p) = b { Some(p.text()) } else { None }).expect("a paragraph");
    assert_eq!(first, format!("q{}", words(0)), "what was typed is in the file");
    assert!(!s.with(|e, _| e.is_dirty()), "saved");
}

/// The text of the first paragraph, of A1 or of the first box of the first slide.
fn first_text(s: &mut Scenario, of: Of) -> String {
    s.with(|e, _| {
        let p = e.presentation();
        match of {
            Of::Paragraphs | Of::TableRows => match &p.flow.as_ref().expect("a document").body[0] {
                ibis_doc_model::Block::Paragraph(p) => p.text(),
                ibis_doc_model::Block::Table(_) => String::new(),
            },
            Of::SheetRows => p.slides[0].shapes.iter().find_map(|sh| if let ibis_doc_model::ShapeKind::Sheet(sheet) = &sh.kind { sheet.cells.iter().next().map(|c| format!("{:?}", c.value)) } else { None }).expect("a cell"),
            Of::Slides => p.slides[0].shapes[0].text_body().expect("a box").text(),
        }
    })
}

/// A letter none of the files has.
const TYPED: &str = "z";

/// Types `TYPED` as a hand does, in the window as it is, with no turn of its own: in the first paragraph, in A1, in the first box of the slide (a double click, and the frame that shows the caret).
/// `finished`: the cell or the box is left again; otherwise it is still being typed in.
fn type_one(s: &mut Scenario, of: Of, finished: bool) {
    match of {
        Of::Paragraphs | Of::TableRows => s.key_without_drawing("cmd-home"),
        Of::SheetRows => {}
        Of::Slides => {
            let (x, y) = s.shape_position(0);
            let at = gpui_kit::point(gpui_kit::px(x), gpui_kit::px(y));
            for click_count in [1, 2] {
                s.dispatch_without_drawing(vec![
                    gpui_kit::PlatformInput::MouseDown(gpui_kit::MouseDownEvent { button: gpui_kit::MouseButton::Left, position: at, click_count, ..Default::default() }),
                    gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent { button: gpui_kit::MouseButton::Left, position: at, click_count, ..Default::default() }),
                ]);
            }
            // (A frame, and no turn of the reading: `draw_once` would run what waits.)
            s.update_without_settle(|_, window, _| window.refresh());
        }
    }
    s.type_text_without_drawing(TYPED);
    if finished {
        finish(s, of);
    }
}

/// Leaves the cell or the box that is typed in.
fn finish(s: &mut Scenario, of: Of) {
    match of {
        Of::Paragraphs | Of::TableRows => {}
        Of::SheetRows => s.key_without_drawing("enter"),
        Of::Slides => s.key_without_drawing("escape"),
    }
}

/// Another program writes `new` over the file of a window that shows `few` of `of`, and the window reads it again; `act` is called after `after` turns of that (0: before the first), and what it
/// finds is still the old content. The window's file, and the turns until the new content showed (if it did).
fn read_again(s: &mut Scenario, (of, few): (Of, usize), new: &[u8], after: usize, mut act: impl FnMut(&mut Scenario)) -> (PathBuf, usize) {
    let file = windows_file(s);
    if of == Of::SheetRows {
        s.click_cell("A1");
    }
    std::fs::write(&file, new).expect("the file");
    s.update_without_settle(|e, w, cx| e.reload_external_update(w, cx));
    let (mut count, mut old_for) = (0, 0);
    if after == 0 {
        act(s);
    }
    s.turns(200, |s, _| {
        count += 1;
        assert!(count < TOO_MANY, "{of:?}: the reading does not come to an end");
        let old = shown(s, of) == few;
        old_for += usize::from(old);
        if count == after {
            assert!(old, "{of:?}: after {after} turns the window has the new content already");
            act(s);
        }
        true
    });
    assert!(count >= after, "{of:?}: there were {count} turns, {after} are needed");
    (file, old_for)
}

/// `cmd-s` does not write over what another program wrote (`new`), and the user is told or asked something.
#[track_caller]
fn save_does_not_write_over(s: &mut Scenario, file: &std::path::Path, new: &[u8], what: &str) {
    s.update_without_settle(|e, _, _| e.status = None);
    s.key("cmd-s");
    assert!(std::fs::read(file).expect("the file") == new, "{what}: a save writes over what another program wrote, and nobody was asked");
    assert!(s.with(|e, _| e.watch.dialog || e.alert.is_some() || e.status.is_some()), "{what}: nothing is saved, and nobody is told");
    // A message box is read and closed, so that the next key is the window's (the question of a changed file stays).
    s.update(|e, _, cx| e.dismiss_alert(cx));
}

/// T26: what is typed while a file another program changed is read again in its window is not lost. With nothing typed the new content comes. With a letter typed, before the first turn, after 1, 5 and 40
/// (where the reading takes as many) and half way, and in a cell or a box that is still being typed in: the window keeps what it had with the letter, which can be undone; a save writes nothing over the
/// new file unasked; the question of a changed file is there, as for any file with changes; and after it the new content can still be had. A letter typed and undone again: either is right as long as
/// nothing is lost, and which it is is printed.
fn t26() {
    for (of, few, many) in [(Of::Paragraphs, 150, 300), (Of::SheetRows, 150, 300), (Of::Slides, 4, 10)] {
        let path = folder().join(format!("typed-while-read-again.{}", file(of, few).extension().expect("an ending").to_string_lossy()));
        std::fs::copy(file(of, few), &path).expect("the file");
        let new = std::fs::read(file(of, many)).expect("the file");
        let _slice = Slice::set(Some(Duration::ZERO));
        let window = || {
            flow_layout::clear_layout_caches();
            let mut s = show(&path);
            assert_eq!(shown(&mut s, of), few);
            s
        };

        let mut s = window();
        let (_, turns) = read_again(&mut s, (of, few), &new, 0, |_| {});
        assert_eq!(shown(&mut s, of), many, "{of:?}: with nothing typed the new content comes");
        assert!(!s.with(|e, _| e.is_dirty() || e.watch.dialog || e.document.can_undo()), "{of:?}: not changed, and nothing is asked");
        println!("k0426 {of:?}: read again, the old content is there for {turns} turns");
        drop(s);

        let mut moments = vec![0, turns / 2];
        moments.extend(MIDDLES.into_iter().filter(|after| *after < turns));
        moments.sort_unstable();
        moments.dedup();
        assert!(of != Of::Paragraphs || moments.len() == 5, "{moments:?}: the document is not laid out in pieces");
        // (A document has no typing that is not finished.)
        let ways: &[bool] = if of == Of::Paragraphs { &[true] } else { &[true, false] };
        for &after in &moments {
            for &finished in ways {
                let what = format!("{of:?}, typed after {after} turns, finished: {finished}");
                let mut s = window();
                let before = first_text(&mut s, of);
                assert!(!before.contains(TYPED), "{before}");
                let (file, _) = read_again(&mut s, (of, few), &new, after, |s| type_one(s, of, finished));
                assert_eq!(shown(&mut s, of), few, "{what}: the window keeps what it had");
                // (Before the watching looks at the file: it does that a moment later.)
                save_does_not_write_over(&mut s, &file, &new, &what);
                s.update(|e, _, cx| e.check_external_update(cx));
                assert!(s.with(|e, _| e.watch.dialog), "{what}: the question of a file that was changed outside");
                s.key("escape");
                assert!(!s.with(|e, _| e.watch.dialog), "{what}: いいえ");
                if !finished {
                    finish(&mut s, of);
                    s.settle();
                }
                assert!(first_text(&mut s, of).contains(TYPED), "{what}: what was typed is lost: {}", first_text(&mut s, of));
                assert!(s.with(|e, _| e.is_dirty() && e.document.can_undo()), "{what}: a change that can be undone");
                s.key("cmd-z");
                assert_eq!(first_text(&mut s, of), before, "{what}: undone");
                s.key("cmd-shift-z");
                assert!(first_text(&mut s, of).contains(TYPED), "{what}: done again");
                assert!(std::fs::read(&file).expect("the file") == new, "{what}: the file is as the other program wrote it");
                s.update(|e, w, cx| e.reload_external_update(w, cx));
                s.turns(200, |_, _| true);
                assert_eq!(shown(&mut s, of), many, "{what}: the new content, asked for again");
                assert!(!first_text(&mut s, of).contains(TYPED) && !s.with(|e, _| e.is_dirty()), "{what}: the new content only");
            }
        }

        let mut s = window();
        let (file, _) = read_again(&mut s, (of, few), &new, turns / 2, |s| {
            type_one(s, of, true);
            s.key_without_drawing("cmd-z");
        });
        let now = shown(&mut s, of);
        println!("k0426 {of:?}: typed and undone while it was read again: {}", if now == many { "the new content" } else { "the old content" });
        assert!(now == many || now == few, "{of:?}: {now}");
        assert!(!first_text(&mut s, of).contains(TYPED), "{of:?}: undone");
        assert!(std::fs::read(&file).expect("the file") == new, "{of:?}, typed and undone: the file");
        if now == few {
            save_does_not_write_over(&mut s, &file, &new, &format!("{of:?}, typed and undone"));
        }
    }
}
