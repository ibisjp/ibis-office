// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0435 / K0454: a typeface changed in the open file is drawn in the changed typeface at once, wherever the file is drawn. What is drawn is held to the same file saved and opened again, to the
//! pixel. Design: tasks/doc/test-design/K0435.md.
use std::sync::Arc;

use crate::pptx::ext::*;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{CellEdit, CellInput, CellRange, CellValue, Command, EmbeddedFont, SheetCommand, SlideId, StyleChange};
use ibis_doc_service::{Limits, LiveHost, LivePolicy};
use serde_json::{Value, json};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0435_t01_a_stand_in_is_drawn_at_once", t01_a_stand_in_is_drawn_at_once),
        ("shell::k0435_t02_a_replaced_typeface_is_drawn_at_once", t02_a_replaced_typeface_is_drawn_at_once),
        ("shell::k0435_t04_the_ai", t04_the_ai),
        ("shell::k0435_t05_the_slide_show", t05_the_slide_show),
        ("shell::k0435_t06_the_pdf", t06_the_pdf),
        ("shell::k0435_t07_a_document", t07_a_document),
        ("shell::k0435_t08_a_workbook", t08_a_workbook),
    ]
}

/// K0454 (a typeface embedded in the open file) is not mended yet. T03 waits for the windows of a presentation to share the file: `FormatInfo::several_windows` is of a document and a workbook alone, and a
/// second window of a presentation is a copy with a history of its own.
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![("shell::k0435_t03_the_other_window_of_the_file", t03_the_other_window_of_the_file), ("shell::k0454_t09_an_embedded_typeface_is_drawn_at_once", k0454_t09_an_embedded_typeface_is_drawn_at_once)]
}

/// A typeface no PC has, and the one put in its place (its letters are all of one width: no stand-in the app chooses by itself looks like it).
const MISSING: &str = "K0435 Not Here";
const OTHER: &str = "Courier New";

/// The slide and the slide list, as pixels.
#[derive(PartialEq)]
struct Look {
    slide: Vec<u8>,
    list: Vec<u8>,
}

fn crop((width, raw): &(u32, Vec<u8>), [x0, y0, x1, y1]: [f32; 4]) -> Vec<u8> {
    let height = raw.len() / 4 / *width as usize;
    let (x0, x1) = (x0.max(0.) as usize, (x1.max(0.) as usize).min(*width as usize));
    let (y0, y1) = (y0.max(0.) as usize, (y1.max(0.) as usize).min(height));
    assert!(x1 > x0 + 20 && y1 > y0 + 20, "a part of the picture: {x0} {y0} {x1} {y1} of {width} x {height}");
    (y0..y1).flat_map(|y| raw[(y * *width as usize + x0) * 4..(y * *width as usize + x1) * 4].iter().copied()).collect()
}

fn look(s: &mut Scenario) -> Look {
    s.settle();
    let (view, [x0, y0, x1, y1]) = s.update(|e, window, _| {
        let at = e.slide_layout().expect("the slide is laid out");
        let size = e.presentation().size_of(e.slide());
        let (x, y) = (f32::from(at.origin.x), f32::from(at.origin.y));
        (window.viewport_size(), [x, y, x + f32::from(at.to_px(size.width)), y + f32::from(at.to_px(size.height))])
    });
    let picture = s.picture();
    let scale = picture.0 as f32 / f32::from(view.width);
    let height = f32::from(view.height);
    // The cards of the list fill it less its margins of 24 points: this part of them is there at any width the list has.
    let list = [40., height * 0.25, 100., height * 0.8];
    Look { slide: crop(&picture, [x0, y0, x1, y1].map(|v| v * scale)), list: crop(&picture, list.map(|v| v * scale)) }
}

#[derive(Default)]
struct Wrong(Vec<String>);

impl Wrong {
    fn same(&mut self, what: &str, now: &Look, want: &Look) {
        for (part, a, b) in [("the slide", &now.slide, &want.slide), ("the slide list", &now.list, &want.list)] {
            if a != b {
                self.0.push(format!("{what}: {part}"));
            }
        }
    }

    fn check(self) {
        assert!(self.0.is_empty(), "{} are not drawn as they are in the file opened again:\n{}", self.0.len(), self.0.join("\n"));
    }
}

/// The two looks are not the same in either part (the test's own footing: else the comparisons say nothing).
fn apart(a: &Look, b: &Look) {
    assert!(a.slide != b.slide, "setup: the two typefaces look different on the slide");
    assert!(a.list != b.list, "setup: and in the slide list");
}

/// A deck of three slides or more with all its text in `font`, saved and opened (no history, nothing selected), on slide 1.
fn deck(name: &str, font: &str) -> Scenario {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    assert!(ibis_office_render::shape_view::is_presentation_font_available(OTHER, &s.with(|e, _| e.presentation().clone())), "setup: this PC draws {OTHER}");
    let commands: Vec<Command> = s.with(|e, _| {
        let text = |slide: SlideId, shape: &ibis_doc_model::Shape| {
            let mut body = shape.text_body().filter(|b| !b.is_empty())?.clone();
            for run in body.paragraphs.iter_mut().flat_map(|p| &mut p.runs) {
                run.text = "Willing AVA 0123".into();
                run.style.font = Some(font.to_string());
                run.style.fallback_font = None;
            }
            Some(Command::SetTextBody { slide, shape: shape.id, body })
        };
        e.presentation().slides.iter().flat_map(|slide| slide.shapes.iter().filter_map(move |shape| text(slide.id, shape))).collect()
    });
    assert!(commands.len() >= 3, "setup: the slides have text");
    s.update(|e, _, cx| e.run(commands, cx));
    s.save_as(&format!("{name}.pptx"));
    s.reload_saved();
    s.page(1);
    s
}

/// The file as it is now, saved and opened again in this window: what is to be drawn.
fn opened_again(s: &mut Scenario, page: usize) -> Look {
    s.save_as("opened-again.pptx");
    s.reload_saved();
    s.page(page);
    look(s)
}

fn stand_in(s: &mut Scenario, font: Option<&str>) {
    s.update(|e, _, cx| e.set_font_substitution(MISSING, font, cx));
}

/// 代替フォントに設定, taken off with ×, undone and made again.
pub(crate) fn t01_a_stand_in_is_drawn_at_once() {
    let mut s = deck("t01", MISSING);
    let before = look(&mut s);
    let mut looks = Vec::new();
    stand_in(&mut s, Some(OTHER));
    looks.push(("set", look(&mut s), true));
    s.key("cmd-z");
    looks.push(("undone", look(&mut s), false));
    s.key("cmd-shift-z");
    looks.push(("made again", look(&mut s), true));
    stand_in(&mut s, None);
    looks.push(("taken off", look(&mut s), false));
    s.key("cmd-z");
    looks.push(("the taking off undone", look(&mut s), true));
    let after = opened_again(&mut s, 1);
    apart(&before, &after);
    let mut wrong = Wrong::default();
    for (what, now, set) in &looks {
        wrong.same(what, now, if *set { &after } else { &before });
    }
    wrong.check();
}

/// The panel, with `from` and `to` in its fields.
fn panel(s: &mut Scenario, item: &str, from: &str, to: &str) {
    if s.with(|e, _| e.replace_fonts.is_none()) {
        s.menu(item);
    }
    s.update(|e, w, cx| {
        let r = e.replace_fonts.as_ref().expect("the panel");
        let (target, replacement) = (r.target.clone(), r.replacement.clone());
        target.update(cx, |f, cx| f.set_value(from.to_string(), w, cx));
        replacement.update(cx, |f, cx| f.set_value(to.to_string(), w, cx));
    });
}

/// 置換 of `from` by `OTHER` with the panel, which is closed after it: while it is open the rest of the window does nothing (it is modal), 元に戻す neither.
fn replace(s: &mut Scenario, item: &str, from: &str) {
    panel(s, item, from, OTHER);
    s.update(|e, w, cx| e.replace_presentation_fonts(w, cx));
    s.key("escape");
    assert!(s.with(|e, _| e.replace_fonts.is_none()), "setup: the panel is closed");
}

/// 置換, which writes the other typeface in the text.
fn t02_a_replaced_typeface_is_drawn_at_once() {
    let mut s = deck("t02", "Arial");
    let before = look(&mut s);
    replace(&mut s, "pptx.replace-fonts", "Arial");
    assert!(!s.with(|e, _| e.used_fonts()).iter().any(|f| f == "Arial"), "setup: replaced");
    let mut looks = vec![("replaced", look(&mut s), true)];
    s.key("cmd-z");
    looks.push(("undone", look(&mut s), false));
    s.key("cmd-shift-z");
    looks.push(("made again", look(&mut s), true));
    s.save_as("t02-after.pptx");
    s.reload_saved();
    s.page(1);
    let after = look(&mut s);
    apart(&before, &after);
    let mut wrong = Wrong::default();
    for (what, now, replaced) in &looks {
        wrong.same(what, now, if *replaced { &after } else { &before });
    }
    wrong.check();
}

/// ウィンドウ > 新しいウィンドウ: the change made in one is drawn in the other, and so is its undoing there in the first.
fn t03_the_other_window_of_the_file() {
    let mut s = deck("t03", MISSING);
    let (first, second) = s.with(|e, _| (e.presentation().slides[0].id, e.presentation().slides[1].id));
    s.update(|e, _, cx| e.new_window(cx));
    assert_eq!(s.window_count(), 2, "setup: the second window");
    // The first window goes on to slide 2, which tells the two apart.
    s.page(2);
    let before_one = look(&mut s);
    assert!(s.use_window_showing(|e| e.current_slide == first), "setup: the second window shows slide 1");
    let before_two = look(&mut s);
    assert!(s.use_window_showing(|e| e.current_slide == second));
    stand_in(&mut s, Some(OTHER));
    assert!(s.use_window_showing(|e| e.current_slide == first));
    let set_two = look(&mut s);
    s.key("cmd-z");
    assert!(s.with(|e, _| e.font_substitutions().is_empty()), "setup: the windows have one history");
    let undone_two = look(&mut s);
    assert!(s.use_window_showing(|e| e.current_slide == second));
    let undone_one = look(&mut s);
    s.key("cmd-shift-z");
    let again_one = look(&mut s);
    let after_one = opened_again(&mut s, 2);
    assert!(s.use_window_showing(|e| e.current_slide == first));
    let after_two = opened_again(&mut s, 1);
    apart(&before_one, &after_one);
    apart(&before_two, &after_two);
    let mut wrong = Wrong::default();
    wrong.same("set in the first window, the second", &set_two, &after_two);
    wrong.same("undone in the second window, the second", &undone_two, &before_two);
    wrong.same("undone in the second window, the first", &undone_one, &before_one);
    wrong.same("made again in the first window, the first", &again_one, &after_one);
    wrong.check();
}

fn tool(s: &mut Scenario, name: &str, mut args: Value) -> Value {
    let id = s.with_app(|cx| ibis_office_shell::live_access::list(cx).first().map(|w| w.id.clone())).expect("the window is listed");
    args["document_id"] = json!(id);
    let policy = LivePolicy { allow_dirs: Vec::new(), read_only: false, limits: Limits::default() };
    let mut host = LiveHost::new("test", None);
    let answer = s.with_app(|cx| host.call(&mut crate::live_windows::AppWindows(cx), policy, name, &args)).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    s.settle();
    answer
}

/// The AI's tools have none for a stand-in: what they can do is undo and redo one, and write another typeface in the text.
fn t04_the_ai() {
    let mut s = deck("t04", MISSING);
    let before = look(&mut s);
    stand_in(&mut s, Some(OTHER));
    tool(&mut s, "app_undo_document", json!({}));
    let undone = look(&mut s);
    tool(&mut s, "app_redo_document", json!({}));
    let again = look(&mut s);
    let after = opened_again(&mut s, 1);
    apart(&before, &after);
    let mut wrong = Wrong::default();
    wrong.same("the AI undid the stand-in", &undone, &before);
    wrong.same("the AI made it again", &again, &after);
    // The text written in another typeface.
    drop(s);
    let mut s = deck("t04-text", "Arial");
    let before = look(&mut s);
    let shapes: Vec<(usize, u64)> = s.with(|e, _| {
        let slides = e.presentation().slides.iter().enumerate();
        slides.flat_map(|(i, slide)| slide.shapes.iter().filter(|s| s.text_body().is_some_and(|b| !b.is_empty())).map(move |s| (i + 1, s.id.0))).collect()
    });
    for (slide, shape) in shapes {
        tool(&mut s, "pptx_set_run_format", json!({ "slide": slide, "shape": shape, "font": OTHER }));
    }
    let written = look(&mut s);
    let after = opened_again(&mut s, 1);
    apart(&before, &after);
    wrong.same("the AI wrote the other typeface", &written, &after);
    wrong.check();
}

/// The slide show of slide 1, one second in.
fn show(s: &mut Scenario) {
    s.key(if cfg!(target_os = "macos") { "cmd-shift-enter" } else { "f5" });
    assert!(s.update(|e, _, _| e.slideshow_mut().is_some()), "setup: the show");
    s.wait(1000);
}

fn end_show(s: &mut Scenario) {
    s.key("escape");
    assert!(s.update(|e, _, _| e.slideshow_mut().is_none()), "setup: the show is over");
    s.page(1);
}

pub(crate) fn t05_the_slide_show() {
    let mut s = deck("t05", MISSING);
    show(&mut s);
    let before = s.picture();
    end_show(&mut s);
    stand_in(&mut s, Some(OTHER));
    show(&mut s);
    let set = s.picture();
    // Nothing can undo it while the show goes on: the window's 元に戻す does nothing then, the AI's tools are refused (`app_busy`), and the windows of a presentation do not share it (T03).
    end_show(&mut s);
    s.key("cmd-z");
    show(&mut s);
    let undone = s.picture();
    end_show(&mut s);
    s.key("cmd-shift-z");
    s.save_as("t05-after.pptx");
    s.reload_saved();
    s.page(1);
    show(&mut s);
    let after = s.picture();
    assert!(before != after, "setup: the two typefaces look different in the show");
    let wrong: Vec<&str> = [("the show after the stand-in was set", set == after), ("the show after it was undone", undone == before)].into_iter().filter(|w| !w.1).map(|w| w.0).collect();
    assert!(wrong.is_empty(), "not drawn as in the file opened again: {wrong:?}");
}

/// What the PDF of the file as it is in the window draws, page by page.
fn pdf(s: &mut Scenario, name: &str) -> Vec<Vec<ibis_office_pdf::ibis_pdf::DisplayCmd>> {
    use ibis_office_pdf::ibis_pdf::{PdfContainer, interpret, scene};
    let out_dir = s.dir();
    let options = crate::export::Options {
        format: crate::export::Format::Pdf,
        out_dir: out_dir.clone(),
        name: name.to_string(),
        width: 1920,
        dpi: 0,
        slides: Vec::new(),
        layout: false,
        file_name: Some(format!("{name}.pptx")),
        print_backgrounds: true,
        print_hidden_text: false,
        print_markup: true,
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
    crate::export::export(s.with(|e, _| e.presentation().clone()), &options).expect("the PDF");
    let mut file = PdfContainer::from_bytes(std::fs::read(out_dir.join(format!("{name}.pdf"))).unwrap()).expect("a PDF");
    let pages = scene::collect_pages(&mut file).expect("its pages").len();
    (0..pages).map(|i| interpret::interpret_page_scene(&mut file, i).expect("a page").display_list).collect()
}

fn t06_the_pdf() {
    let mut s = deck("t06", MISSING);
    let before = pdf(&mut s, "before");
    stand_in(&mut s, Some(OTHER));
    let set = pdf(&mut s, "set");
    s.key("cmd-z");
    let undone = pdf(&mut s, "undone");
    s.key("cmd-shift-z");
    s.save_as("t06-after.pptx");
    s.reload_saved();
    let after = pdf(&mut s, "after");
    assert!(before != after, "setup: the two typefaces look different in the PDF");
    assert!(set == after, "set: the PDF is that of the file opened again");
    assert!(undone == before, "undone: the PDF is that of before");
}

/// How many points of the middle of the window differ (the sides have the panel, the top the title and the undo buttons).
fn differ(a: &(u32, Vec<u8>), b: &(u32, Vec<u8>)) -> usize {
    assert_eq!((a.0, a.1.len()), (b.0, b.1.len()), "setup: the window keeps its size");
    let (w, h) = (a.0 as f32, (a.1.len() / 4 / a.0 as usize) as f32);
    let part = [w * 0.05, h * 0.3, w * 0.65, h * 0.9];
    crop(a, part).chunks(4).zip(crop(b, part).chunks(4)).filter(|(a, b)| a != b).count()
}

/// The fonts of the file replaced by `OTHER` with the panel, undone and made again; held to the file opened again. The caret (200 points at most) may blink between two pictures.
fn replaced_undone_and_made_again(s: &mut Scenario, file: &str) {
    const CARET: usize = 200;
    // A document is not opened again at the zoom it had here.
    s.update(|e, w, cx| e.set_zoom(Some(1.), w, cx));
    let fonts: Vec<String> = s.with(|e, _| e.used_fonts()).into_iter().filter(|f| f != OTHER).collect();
    assert!(!fonts.is_empty(), "setup: the file has fonts to replace");
    let before = s.picture();
    for font in &fonts {
        replace(s, "edit.replace-fonts", font);
    }
    let replaced = s.picture();
    let mut undone = 0;
    while s.with(|e, _| e.document.can_undo()) {
        s.menu("edit.undo");
        undone += 1;
    }
    let back = s.picture();
    for _ in 0..undone {
        s.menu("edit.redo");
    }
    let again = s.picture();
    s.save_as(file);
    s.reload_saved();
    s.update(|e, w, cx| e.set_zoom(Some(1.), w, cx));
    let after = s.picture();
    assert!(differ(&before, &after) > 10 * CARET, "setup: the two typefaces look different: {}", differ(&before, &after));
    let wrong: Vec<(&str, usize)> = [("replaced", differ(&replaced, &after)), ("undone", differ(&back, &before)), ("made again", differ(&again, &after))].into_iter().filter(|w| w.1 > CARET).collect();
    assert!(wrong.is_empty(), "not drawn as in the file opened again (points): {wrong:?}");
}

fn t07_a_document() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    replaced_undone_and_made_again(&mut s, "t07-after.docx");
}

fn t08_a_workbook() {
    // (A new workbook has no file, and the scenarios' `save_as` needs one.)
    let folder = crate::shell::scenario::repo_root().join("target/k0435");
    std::fs::create_dir_all(&folder).unwrap();
    let blank = folder.join("t08-blank.xlsx");
    std::fs::write(&blank, ibis_formats::blank_file(ibis_formats::Kind::Workbook).unwrap()).unwrap();
    let mut s = Scenario::open(blank.to_str().unwrap());
    s.update(|e, _, cx| {
        let sheet = e.current_slide;
        let edits = (5..25).map(|row| CellEdit { row, column: 1, input: CellInput::Value(CellValue::Text("Willing AVA 0123 Willing AVA".into())) }).collect();
        let ranges = vec![CellRange { first_row: 5, first_column: 1, last_row: 24, last_column: 1 }];
        e.run(vec![Command::Sheet(SheetCommand::SetCells { sheet, edits }), Command::Sheet(SheetCommand::SetFormat { sheet, ranges, change: StyleChange::Font(Some("Arial".into())) })], cx);
    });
    s.save_as("t08.xlsx");
    s.reload_saved();
    replaced_undone_and_made_again(&mut s, "t08-after.xlsx");
}

/// K0454: the typeface is one of our own (`test/fixtures/k0435/font.py`: every letter is a box), which no PC has.
fn k0454_t09_an_embedded_typeface_is_drawn_at_once() {
    const BOXES: &str = "K0454 Boxes";
    let mut s = deck("t09", BOXES);
    let without = look(&mut s);
    let data: Arc<[u8]> = std::fs::read(crate::shell::scenario::repo_root().join("test/fixtures/k0435/K0454Boxes.ttf")).unwrap().into();
    let mut looks = Vec::new();
    s.update(|e, _, cx| e.run(vec![Command::SetEmbeddedFonts { fonts: vec![EmbeddedFont { typeface: BOXES.into(), bold: false, italic: false, data }] }], cx));
    looks.push(("embedded", look(&mut s), true));
    s.key("cmd-z");
    looks.push(("undone", look(&mut s), false));
    s.key("cmd-shift-z");
    looks.push(("made again", look(&mut s), true));
    s.update(|e, _, cx| assert!(e.remove_embedded_font(BOXES, cx)));
    looks.push(("taken out", look(&mut s), false));
    s.key("cmd-z");
    looks.push(("the taking out undone", look(&mut s), true));
    let with = opened_again(&mut s, 1);
    apart(&without, &with);
    // The file without it, opened after the app has read the typeface once, is as it was before.
    s.update(|e, _, cx| assert!(e.remove_embedded_font(BOXES, cx)));
    let removed = opened_again(&mut s, 1);
    let mut wrong = Wrong::default();
    for (what, now, embedded) in &looks {
        wrong.same(what, now, if *embedded { &with } else { &without });
    }
    wrong.same("opened without it", &removed, &without);
    wrong.check();
}
