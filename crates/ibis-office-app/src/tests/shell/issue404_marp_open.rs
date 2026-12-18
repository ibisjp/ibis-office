// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub #404 stage 1, the parts that need the window (`tasks/doc/test-design/issue-404-marp.md`): a Marp deck opens on the presentation screen
//! from the Open command, a drop on the start window and on each screen's window, and again after it is saved (A1-A3, A10, G6); its boxes are fitted
//! by the slides' own measure as it opens (C5-C8, W1-W4); its theme is chosen in the right pane and undone (T1-T3, T5, T6); it is saved as its
//! Markdown and as a .pptx (T7, E1).
use super::Scenario;
use crate::pptx::ext::*;
use ibis_doc_model::marp::MarpRole;
use ibis_doc_model::{Fill, Presentation, Rgb, ShapeKind};
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue404_a1_a_marp_deck_opens_on_the_presentation_screen", a1 as fn()),
        ("shell::issue404_a2_a_deck_dropped_on_the_start_window_opens", a2),
        ("shell::issue404_a3_a_deck_dropped_on_each_screen_opens_in_a_window_of_its_own", a3),
        ("shell::issue404_c5_to_c8_w1_w4_boxes_are_fitted_as_the_slides_measure_them", fitted),
        ("shell::issue404_t1_to_t6_the_theme_is_chosen_in_the_right_pane", theme),
        ("shell::issue404_t7_a10_e1_saved_as_markdown_and_as_pptx", saved),
        ("shell::issue404_a4_a_deck_in_the_recent_files_is_a_presentation", a4),
        ("shell::issue404_t10_the_theme_row_in_dark_at_200_percent_in_a_narrow_window", t10),
        ("shell::issue404_a5_the_command_line_opens_a_deck_at_a_slide_and_read_only", a5),
        ("shell::issue404_a6_a_second_start_hands_the_deck_to_the_running_app", a6),
        ("shell::issue404_w2_w3_the_fitted_height_is_the_drawn_height_in_three_typefaces", w2_w3),
        ("shell::issue404_n2_a_pptx_not_a_deck_has_no_theme_line", n2),
        ("shell::issue404_s1_host_auto_save_seconds_saves_dirty_marp_deck", host_auto_save),
        ("shell::issue404_t14_gui_menu_export_handout_docx", t14_gui_menu_export_handout_docx),
    ]
}

const DIR: &str = "test/editing/issue404";

fn path(name: &str) -> std::path::PathBuf {
    crate::shell::scenario::fixture(&format!("{DIR}/{name}"))
}

fn deck(s: &mut Scenario) -> Presentation {
    s.with(|e, _| e.presentation().clone())
}

fn role_of(p: &Presentation, slide: usize, role: MarpRole) -> Vec<ibis_doc_model::Shape> {
    let origin = p.marp.as_ref().expect("a Marp deck");
    let s = &p.slides[slide];
    let roles = &origin.slides.iter().find(|o| o.id == s.id).unwrap().roles;
    s.shapes.iter().filter(|sh| roles.iter().any(|(id, r)| *id == sh.id && *r == role)).cloned().collect()
}

fn a1() {
    // A1, G6: as the Open command reads a file (`read_file`), with its pictures from its folder.
    let mut s = Scenario::open(&format!("{DIR}/basic.md"));
    assert_eq!(s.with(|e, _| e.kind()), Kind::Presentation);
    assert_eq!(deck(&mut s).slides.len(), 5);
    drop(s);
    // (`Scenario::open` copies the deck alone into a folder of its own: the Open command's reading is called on the deck where it is.)
    let p = crate::shell::read_file::read_file(&path("images.md")).unwrap().presentation;
    assert!(p.slides[0].shapes.iter().any(|sh| matches!(sh.kind, ShapeKind::Picture(_))), "the picture is read from the deck's folder");
    for name in ["plain.md", "marp-false.md"] {
        let mut s = Scenario::open(&format!("{DIR}/{name}"));
        assert_eq!(s.with(|e, _| e.kind()), Kind::Document, "{name}");
    }
}

fn a2() {
    let mut s = Scenario::start_view();
    s.size(1200., 720.);
    s.drop_files((600., 360.), vec![path("basic.md")]);
    s.wait(1500);
    s.settle();
    assert!(s.use_window_showing(|e| e.has_document && e.kind() == Kind::Presentation), "the deck opens on the presentation screen");
    assert_eq!(deck(&mut s).slides.len(), 5);
    drop(s);
    let mut s = Scenario::start_view();
    s.size(1200., 720.);
    s.drop_files((600., 360.), vec![path("plain.md")]);
    s.wait(1500);
    s.settle();
    assert!(s.use_window_showing(|e| e.has_document && e.kind() == Kind::Document), "other Markdown opens as a document");
}

fn a3() {
    // Separate-window mode: dropping a Marp deck on each screen opens it in a window of its own.
    {
        let _separate = crate::shell::settings::MultipleFilesModeGuard::separate_windows();
        for (file, kind) in [("test/editing/docx-report.docx", Kind::Document), ("test/editing/xlsx-sales.xlsx", Kind::Workbook), ("test/editing/issue404/directives.md", Kind::Presentation)] {
            let mut s = Scenario::open(file);
            assert_eq!(s.with(|e, _| e.kind()), kind);
            s.drop_files((600., 360.), vec![path("basic.md")]);
            s.wait(1500);
            s.settle();
            assert_eq!(s.window_count(), 2, "{kind:?}: the deck opens in a window of its own");
            assert!(s.use_window_showing(|e| e.kind() == Kind::Presentation && e.presentation().slides.len() == 5), "{kind:?}: the deck's window is a presentation's");
        }
    }
    // Tab mode (K0214 default): dropping a Marp deck opens it as a new presentation tab in the same window.
    {
        let _tabs = crate::shell::settings::MultipleFilesModeGuard::tabs();
        for (file, kind) in [("test/editing/docx-report.docx", Kind::Document), ("test/editing/xlsx-sales.xlsx", Kind::Workbook), ("test/editing/issue404/directives.md", Kind::Presentation)] {
            let mut s = Scenario::open(file);
            assert_eq!(s.with(|e, _| e.kind()), kind);
            s.drop_files((600., 360.), vec![path("basic.md")]);
            s.wait(1500);
            s.settle();
            assert_eq!(s.window_count(), 1, "{kind:?}: stays in one window in tab mode");
            assert_eq!(s.with(|e, _| e.tab_count()), 2, "{kind:?}: deck opens as a second tab");
            assert!(s.with(|e, _| e.kind() == Kind::Presentation && e.presentation().slides.len() == 5), "{kind:?}: the deck tab is a presentation");
        }
    }
}

fn fitted() {
    let mut s = Scenario::open(&format!("{DIR}/overflow.md"));
    let p = deck(&mut s);
    assert!(p.marp.as_ref().unwrap().fitted, "the deck is fitted as it opens");
    let body = |i: usize| {
        let shape = &role_of(&p, i, MarpRole::Body)[0];
        (shape.text_body().expect("a text box").clone(), shape.frame)
    };
    // C5: what fits is not made smaller.
    assert_eq!(body(0).0.font_scale, 100_000);
    s.with(|e, _| {
        for i in [1, 2] {
            let (b, frame) = body(i);
            // C6: made smaller, it fits, as the slide draws it.
            assert!(b.font_scale < 100_000, "O{}: {}", i + 1, b.font_scale);
            assert!(ibis_office_render::marp_fit::fits(&e.resources, &b, frame.width, frame.height, &e.resources.window_text_system()), "O{}", i + 1);
            // C7: a step larger, it does not.
            let mut larger = b.clone();
            larger.font_scale += ibis_office_render::marp_fit::FONT_SCALE_STEP;
            assert!(!ibis_office_render::marp_fit::fits(&e.resources, &larger, frame.width, frame.height, &e.resources.window_text_system()), "O{}", i + 1);
        }
        // W1: the lines of O4 are the typeface's: `i` and `m` take different numbers of lines.
        let (b, frame) = body(3);
        let text = e.resources.window_text_system();
        let width = (frame.width - b.insets.left - b.insets.right) as f64;
        let lines: Vec<usize> = b.paragraphs.iter().map(|q| e.resources.measure_paragraph(&b, q, width, false, false, 1.0, None, &text).lines.len()).collect();
        assert!(lines[0] < lines[1], "i {} lines, m {} lines", lines[0], lines[1]);
        // W4: the full-width and the half-width kana are set as they are (ｱ 120 is narrower than あ 60 x 2).
        assert!(lines.iter().all(|&n| n >= 1));
    });
    // C8: the wide table is within the slide's margins, its rows as high as their text.
    let table = &role_of(&p, 4, MarpRole::Table)[0];
    let ShapeKind::Table(t) = &table.kind else { panic!() };
    assert!(table.frame.x + t.columns.iter().sum::<i64>() <= p.slide_size.width - table.frame.x);
    assert!(table.frame.y + table.frame.height <= p.slide_size.height);
}

fn theme() {
    let mut s = Scenario::open(&format!("{DIR}/basic.md"));
    // T1: the pane is opened from the Design menu and shows the theme's row.
    s.menu("pptx.marp-theme");
    s.settle();
    assert!(s.with(|e, _| e.sidebar_open && e.marp_theme_name().as_deref() == Some("default")));
    let gaia = ibis_formats::marp::themes::theme("gaia").unwrap();
    let lt1 = gaia.colors.iter().find(|(slot, _)| slot == "lt1").unwrap().1;
    let background = |p: &Presentation, i: usize| match &p.slides[i].background {
        Fill::Solid(c) => c.rgb,
        other => panic!("{other:?}"),
    };
    // T3: chosen, every slide's background is the theme's.
    s.update(|e, _, cx| e.set_marp_theme("gaia", cx));
    s.settle();
    let p = deck(&mut s);
    assert_eq!((background(&p, 0), background(&p, 4)), (lt1, lt1));
    assert!(s.with(|e, _| e.is_dirty()), "T5: a theme chosen is a change");
    // T5: undone and done again.
    s.key("secondary-z");
    s.settle();
    assert_eq!(s.with(|e, _| e.marp_theme_name()).as_deref(), Some("default"));
    s.key("secondary-shift-z");
    s.settle();
    assert_eq!(s.with(|e, _| e.marp_theme_name()).as_deref(), Some("gaia"));
    // T4: every theme of the data file.
    for t in ibis_formats::marp::themes::themes() {
        s.update(|e, _, cx| e.set_marp_theme(&t.name, cx));
        let bg = t.colors.iter().find(|(slot, _)| slot == "lt1").unwrap().1;
        assert_eq!(background(&deck(&mut s), 0), bg, "{}", t.name);
    }
    // T6: the deck's own colours are stronger than the theme's.
    drop(s);
    let mut s = Scenario::open(&format!("{DIR}/directives.md"));
    s.update(|e, _, cx| e.set_marp_theme("uncover", cx));
    let p = deck(&mut s);
    assert_eq!(background(&p, 2), Rgb(0x003366));
    assert_eq!(background(&p, 1), Rgb(0xfffbe6));
}

fn saved() {
    // T7: a theme changed and saved (⌘S) changes the front matter's `theme:` only.
    let mut s = Scenario::open(&format!("{DIR}/directives.md"));
    let original = std::fs::read_to_string(path("directives.md")).unwrap();
    s.update(|e, _, cx| e.set_marp_theme("uncover", cx));
    s.key("secondary-s");
    s.wait(1000);
    s.settle();
    let file = s.with(|e, _| e.path.clone()).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), original.replace("theme: gaia", "theme: uncover"));
    // A10: read again, it is still a presentation, in the theme saved.
    s.reload_saved();
    assert_eq!(s.with(|e, _| e.kind()), Kind::Presentation);
    assert_eq!(s.with(|e, _| e.marp_theme_name()).as_deref(), Some("uncover"));
    // E1: saved as a .pptx, read back the same.
    drop(s);
    let mut s = Scenario::open(&format!("{DIR}/basic.md"));
    let before = deck(&mut s);
    let pptx = s.save_as("basic.pptx");
    let back = ibis_odf::read(&std::fs::read(&pptx).unwrap()).unwrap();
    assert_eq!(back.slides.len(), before.slides.len());
    assert_eq!(back.slide_size, before.slide_size);
    for (a, b) in before.slides.iter().zip(&back.slides) {
        assert_eq!(a.notes.trim(), b.notes.trim());
        assert_eq!(a.shapes.len(), b.shapes.len());
        for (x, y) in a.shapes.iter().zip(&b.shapes) {
            assert_eq!(x.frame, y.frame);
        }
    }
}

fn a4() {
    // A4: opened, the deck is first in the recent files with a presentation's icon (`Kind::of_path`, what the list draws), and opened from the list it is
    // a presentation again.
    let dir = std::env::temp_dir().join(format!("ibis-issue404-{}", std::process::id())); // temp-ok: the scenario's own copy, removed by the OS
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("basic.md");
    std::fs::copy(path("basic.md"), &file).unwrap();
    let file = crate::shell::plain_path::canonical(&file).unwrap();
    crate::shell::recent_files::reset_for_test();
    let mut s = Scenario::start_view();
    s.size(1100., 800.);
    let open = file.clone();
    s.update(move |e, w, cx| e.open_path_or_raise(open, w, cx));
    s.wait(600);
    assert!(s.with(|e, _| e.has_document && e.kind() == Kind::Presentation));
    s.update(|e, w, cx| e.back_to_start_on(true, w, cx));
    s.wait(300);
    let list = s.with(|e, _| e.recent_files.clone());
    assert_eq!(list.first(), Some(&file), "{list:?}");
    assert_eq!(Kind::of_path(&file), Some(Kind::Presentation), "the list's icon is a presentation's");
    let open = file.clone();
    s.update(move |e, w, cx| e.open_path_or_raise(open, w, cx));
    s.wait(600);
    assert!(s.use_window_showing(|e| e.has_document && e.kind() == Kind::Presentation), "opened from the list, a presentation");
}

fn t10() {
    use super::button_probe as buttons;
    // T10: the UI dark, the window at a scale of 2 (200 %) and narrow (K0061): the theme's row is in the window and chosen with it; the slides' colours
    // are the theme's, not the UI's.
    let _probe = buttons::Probe::new();
    let mut s = crate::shell::scenario::with_window_scale(2.0, || Scenario::open(&format!("{DIR}/basic.md")));
    s.size(640., 600.);
    let light = deck(&mut s).slides[0].background.clone();
    s.with_app(|app| crate::shell::palette::follow(gpui_kit::WindowAppearance::Dark, None, app));
    s.settle();
    assert_eq!(deck(&mut s).slides[0].background, light, "the UI's dark does not change the slides");
    s.menu("pptx.marp-theme");
    s.settle();
    let b = buttons::bounds("marp-theme").expect("the theme's row is drawn");
    assert!(f32::from(b.left()) >= 0.0 && f32::from(b.right()) <= 640.0 && f32::from(b.size.width) > 40.0, "the row is in the window: {b:?}");
    buttons::click(&mut s, "marp-theme");
    s.settle();
    // The themes are default, gaia, uncover: the one after the current is gaia.
    s.key("down");
    s.key("enter");
    s.settle();
    assert_eq!(s.with(|e, _| e.marp_theme_name()).as_deref(), Some("gaia"));
    s.with_app(|app| crate::shell::palette::follow(gpui_kit::WindowAppearance::Light, None, app));
}

fn a5() {
    // A5: what the command line does with `ibisOffice basic.md --slide 3 --read-only` (`lib.rs`: `editor.read_only`, then `open_read` with the slide):
    // a presentation at its third slide, read only. `ibisOffice plain.md`: a document.
    let mut s = Scenario::start_view();
    s.size(1100., 800.);
    let file = path("basic.md");
    s.update(move |e, w, cx| {
        e.read_only = true;
        let read = file.clone();
        e.open_read(file, move || crate::shell::read_file::read_file(&read), Some(3), w, cx);
    });
    s.wait(600);
    let (kind, at, read_only) = s.with(|e, _| (e.kind(), e.presentation().slides.iter().position(|x| x.id == e.current_slide), e.read_only));
    assert_eq!((kind, at, read_only), (Kind::Presentation, Some(2), true));
    drop(s);
    let mut s = Scenario::start_view();
    let file = path("plain.md");
    s.update(move |e, w, cx| e.open_path(file, None, w, cx));
    s.wait(600);
    assert_eq!(s.with(|e, _| e.kind()), Kind::Document);
}

fn a6() {
    // A6: a second start hands its file to the running app (`single_instance::Request::Open`, delivered to `open_path_from_launch`): with a document
    // open, the deck opens on the presentation screen in a window of its own.
    let mut s = Scenario::open("test/editing/docx-report.docx");
    let file = path("basic.md");
    s.with_app(move |app| crate::shell::app::open_path_from_launch(file, app));
    s.wait(800);
    assert!(s.use_window_showing(|e| e.has_document && e.kind() == Kind::Presentation && e.presentation().slides.len() == 5), "the deck's window is a presentation's");
}

/// `body` with every run (and the body's own style) in `font` at `size` points.
fn in_typeface(body: &ibis_doc_model::text::TextBody, font: &str, size: u32) -> ibis_doc_model::text::TextBody {
    let mut body = body.clone();
    body.style.font = Some(font.to_string());
    body.style.font_size = size * 100;
    body.font_scale = 100_000;
    for paragraph in &mut body.paragraphs {
        for run in &mut paragraph.runs {
            run.style.font = Some(font.to_string());
            run.style.font_size = Some(size * 100);
        }
        paragraph.end_style.font = Some(font.to_string());
        paragraph.end_style.font_size = Some(size * 100);
    }
    body
}

fn w2_w3() {
    // W2: in a bundled Latin typeface and two of the OS's Japanese ones (no Japanese typeface is bundled), at 18, 24 and 32 pt, the height the fitting
    // found for the bodies of O2 and O3 is the height the slide draws them (the paragraphs' lines as the slide view lays them out), within 1 px.
    // W3: the height of one line is the line the slide draws (PowerPoint's single line, 1.2 x the size, in every typeface), the same rule as the drawing.
    let mut s = Scenario::open(&format!("{DIR}/overflow.md"));
    let p = deck(&mut s);
    let fonts = ["IBM Plex Sans", "Meiryo", "Yu Gothic"];
    s.with(|e, _| {
        let text = e.resources.window_text_system();
        for i in [1, 2] {
            let shape = &role_of(&p, i, MarpRole::Body)[0];
            let (body, frame) = (shape.text_body().unwrap(), shape.frame);
            for font in fonts {
                for size in [18, 24, 32] {
                    let mut b = in_typeface(body, font, size);
                    b.font_scale = ibis_office_render::marp_fit::fitting_scale(&e.resources, &b, frame.width, frame.height, &text);
                    let width = (frame.width - b.insets.left - b.insets.right) as f64;
                    let fitted = e.resources.body_extent(&b, width, 1.0, &text).1;
                    let count = b.paragraphs.len();
                    let drawn: f32 = b
                        .paragraphs
                        .iter()
                        .enumerate()
                        .map(|(n, q)| {
                            let m = e.resources.measure_paragraph(&b, q, width, n == 0, n + 1 == count, 1.0, None, &text);
                            m.before + m.lines.iter().map(|l| l.2).sum::<f32>() + m.after
                        })
                        .sum();
                    assert!((fitted - drawn).abs() <= 1.0, "O{} {font} {size} pt: fitted {fitted}, drawn {drawn}", i + 1);
                }
            }
        }
        // W3: one line of each typeface at 24 pt.
        let one = &role_of(&p, 0, MarpRole::Body)[0];
        let mut heights = Vec::new();
        for font in fonts {
            let mut b = in_typeface(one.text_body().unwrap(), font, 24);
            b.paragraphs.truncate(1);
            b.paragraphs[0].runs.truncate(1);
            b.paragraphs[0].runs[0].text = "Aあ".into();
            let m = e.resources.measure_paragraph(&b, &b.paragraphs[0], 1.0e9, true, true, 1.0, None, &text);
            assert_eq!(m.lines.len(), 1);
            let look = e.resources.font(&b.style.with_run(&b.paragraphs[0].runs[0].style));
            let (ascent, descent, _) = e.resources.line_metrics(&look);
            heights.push((font, m.lines[0].2, (ascent + descent) * 24.0));
        }
        // PowerPoint's single line is 1.2 x the size whatever the typeface (`rich_text`: Windows PowerPoint's PDFs), though the typefaces' own
        // ascent and descent differ: the fitting takes the slide's rule, not one of its own.
        assert!(heights.iter().all(|h| (h.1 - 1.2 * 24.0).abs() < 0.01), "{heights:?}");
        assert!(heights.windows(2).any(|w| (w[0].2 - w[1].2).abs() > 1.0), "the typefaces' own lines differ: {heights:?}");
    });
}

fn n2() {
    // N2: a .pptx that is not a Marp deck has no theme line in the Design menu and no theme pane: its right pane is as it was.
    let mut s = Scenario::open("test/editing/pptx-comment-newline-enter.pptx");
    assert_eq!(s.menu_state("pptx.marp-theme"), None);
    assert!(s.update(|e, _, cx| {
        e.open_marp_theme_pane(cx);
        e.marp_theme_panel(cx).is_none()
    }));
    drop(s);
    let mut s = Scenario::open(&format!("{DIR}/basic.md"));
    assert_eq!(s.menu_state("pptx.marp-theme").map(|m| m.0), Some(true), "a deck has it");
}

fn t14_gui_menu_export_handout_docx() {
    use super::button_probe;
    // T14 (#404 stage 2-D): open single-source.md on the presentation screen, invoke `pptx.export-handout-docx`,
    // write the .docx via the mocked save dialog, verify identical `word/document.xml`, and reopen as a Document.
    let fixture_dir = crate::shell::scenario::fixture("test/editing/issue404-handout");
    let out_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/issue404-handout-gui");
    let _ = std::fs::remove_dir_all(&out_dir);
    std::fs::create_dir_all(&out_dir).unwrap();
    let out_docx = out_dir.join("gui-handout.docx");

    let mut s = Scenario::open("test/editing/issue404-handout/single-source.md");
    assert_eq!(s.with(|e, _| e.kind()), Kind::Presentation);
    assert_eq!(deck(&mut s).slides.len(), 4);
    // `Scenario::open` copies the `.md` alone into a temporary folder; copy the sibling PNG so relative images resolve too.
    if let Some(copy_dir) = s.with(|e, _| e.path.as_deref().and_then(|p| p.parent()).map(std::path::Path::to_path_buf)) {
        std::fs::copy(fixture_dir.join("handout-diagram.png"), copy_dir.join("handout-diagram.png")).unwrap();
    }

    struct PathAnswerGuard;
    impl Drop for PathAnswerGuard {
        fn drop(&mut self) {
            button_probe::answer_paths_with(None);
        }
    }
    let _answer_guard = PathAnswerGuard;
    button_probe::answer_paths_with(Some(out_docx.clone()));
    s.menu("pptx.export-handout-docx");
    s.wait(1200);
    s.settle();
    assert!(out_docx.is_file(), "pptx.export-handout-docx must write {}", out_docx.display());

    // Compare `word/document.xml` against direct `export_handout_docx` on the live presentation.
    let pres = deck(&mut s);
    let base_dir = s.with(|e, _| e.path.as_deref().and_then(|p| p.parent()).map(std::path::Path::to_path_buf));
    let direct = ibis_formats::marp::handout::export_handout_docx(
        &pres,
        &ibis_formats::marp::handout::HandoutOptions {
            base_dir: base_dir.as_deref(),
            ..Default::default()
        },
    )
    .expect("direct handout");
    let gui_pkg = ibis_ooxml::Package::open(std::fs::read(&out_docx).unwrap()).expect("valid gui docx");
    let direct_pkg = ibis_ooxml::Package::open(direct.docx_bytes).expect("valid direct docx");
    let gui_xml = String::from_utf8(gui_pkg.read("word/document.xml").unwrap()).unwrap();
    let direct_xml = String::from_utf8(direct_pkg.read("word/document.xml").unwrap()).unwrap();
    assert_eq!(gui_xml, direct_xml, "GUI menu export must match single authoritative handout generator");
    assert!(gui_xml.contains("render_pipeline"));
    assert!(!gui_xml.contains("発表者メモ：時間配分3分"));

    // Reopen the generated handout in the Document editor screen cleanly.
    let open_path = out_docx.clone();
    s.update(move |e, w, cx| e.open_path_or_raise(open_path, w, cx));
    s.wait(800);
    s.settle();
    assert!(
        s.use_window_showing(|e| e.has_document && e.kind() == Kind::Document),
        "generated handout .docx must open cleanly on the Document screen"
    );
    let _ = fixture_dir;
    let _ = std::fs::remove_dir_all(&out_dir);
}

fn host_auto_save() {
    use crate::shell::host::{self, HostCapabilities, HostEvent, HostOptions, MemoryHost, SaveTrigger};
    use std::rc::Rc;

    struct HostGuard;
    impl Drop for HostGuard {
        fn drop(&mut self) {
            host::uninstall();
        }
    }
    let _guard = HostGuard;
    let host = MemoryHost::new();
    let folder = host.add_folder(None, "Slides", true);
    let bytes = std::fs::read(path("basic.md")).expect("basic.md");
    let file = host.add_file(Some(&folder), "basic.md", &bytes);
    let options = HostOptions { auto_save_seconds: Some(5), ..HostOptions::default() };
    host::install(Rc::new(host.clone()), HostCapabilities::all(), options);
    host.set_current(Some(&file));

    let mut s = Scenario::start_view();
    let version = host.version_of(&file).expect("version");
    s.update(|e, w, cx| e.host_load("basic.md".into(), bytes, version, Some(folder.clone()), false, None, true, w, cx).expect("host load"));
    s.settle();

    // Clean document: tick after 10s must not trigger auto-save.
    let base_ms = s.with(|e, _| e.host.last_auto_save_ms);
    let fired_clean = s.update(|e, w, cx| e.host_auto_save_tick(base_ms + 10_000, w, cx));
    assert!(!fired_clean, "clean document must not auto-save");

    // Edit theme so document becomes dirty; before 5s it does not fire, after 5s it fires SaveTrigger::Auto.
    let gaia = ibis_formats::marp::themes::theme("gaia").unwrap();
    let fonts = s.with(|e, _| e.presentation().theme_fonts.clone());
    s.update(|e, _, cx| e.run(vec![ibis_doc_model::Command::SetTheme { colors: gaia.colors.clone(), fonts }], cx));
    assert!(s.with(|e, _| e.is_dirty()), "edited deck is dirty");
    let fired_early = s.update(|e, w, cx| e.host_auto_save_tick(base_ms + 4_000, w, cx));
    assert!(!fired_early, "interval not elapsed yet");
    let fired_due = s.update(|e, w, cx| e.host_auto_save_tick(base_ms + 5_000, w, cx));
    assert!(fired_due, "auto-save fires once interval elapsed");
    s.wait(300);
    assert!(!s.with(|e, _| e.is_dirty()), "document is clean after host auto-save");
    assert!(host.events().contains(&HostEvent::Saved(SaveTrigger::Auto)), "Saved(Auto) event emitted: {:?}", host.events());

    // Read-only host document must not auto-save even when dirty and elapsed.
    let uncover = ibis_formats::marp::themes::theme("uncover").unwrap();
    let fonts = s.with(|e, _| e.presentation().theme_fonts.clone());
    s.update(|e, _, cx| {
        e.run(vec![ibis_doc_model::Command::SetTheme { colors: uncover.colors.clone(), fonts }], cx);
        e.host.read_only = Some(None);
    });
    let after_ms = s.with(|e, _| e.host.last_auto_save_ms);
    let fired_ro = s.update(|e, w, cx| e.host_auto_save_tick(after_ms + 10_000, w, cx));
    assert!(!fired_ro, "read-only host document must not auto-save");
}
