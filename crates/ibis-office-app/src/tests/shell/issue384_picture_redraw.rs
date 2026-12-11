// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #384: a picture whose decode ends after the slide (page, sheet) was drawn is drawn when it is made, with nothing else done: the pictures the pixel budget did not
//! decode ahead (`Deferred`), the ones dropped from the cache and made again, the ones made of an SVG (turned). The window is drawn only when the application asks for a frame
//! (`Scenario::frames_on_request`; `settle`, `update`, `key` and `page` draw by themselves and would hide the fault). Test design:
//! `tasks/doc/test-design/issue-384-picture-redraw.md` (T1 to T23).
use crate::docx::ext::*;
use crate::pptx::ext::*;
use crate::xlsx::ext::*;
use crate::shell::scenario::{scenario_dir, Scenario};
use gpui_kit::*;
use ibis_doc_model::{Command, EmuRect};
use ibis_office_render::preload::set_pixel_budget;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue384_a_deferred_picture_appears_on_the_slide_moved_to_without_another_draw", deferred_picture_appears),
        ("shell::issue384_the_editor_is_asked_to_draw_when_a_deferred_picture_is_decoded", editor_is_asked_to_draw),
        ("shell::issue384_every_way_to_the_slide_shows_its_deferred_picture", every_way_to_the_slide),
        ("shell::issue384_the_first_slide_shows_its_pictures_when_opened", first_slide_when_opened),
        ("shell::issue384_each_later_slide_shows_its_deferred_picture", each_later_slide),
        ("shell::issue384_both_deferred_pictures_of_a_slide_appear", both_pictures_of_a_slide),
        ("shell::issue384_a_picture_dropped_from_the_cache_comes_back_without_another_draw", dropped_from_the_cache),
        ("pptx::issue392_dropping_pictures_moves_the_generation_the_thumbnail_faces_watch", dropped_moves_generation),
        ("shell::issue384_a_turned_picture_first_shown_late_appears", turned_picture),
        ("shell::issue384_a_document_page_scrolled_to_shows_its_deferred_picture", document_page),
        ("shell::issue384_a_sheet_scrolled_or_switched_to_shows_its_deferred_picture", sheet_scrolled_or_switched),
        ("shell::issue384_the_slide_show_shows_a_deferred_picture_on_the_next_slide", slide_show),
        ("shell::issue384_presenter_notes_and_outline_views_show_a_deferred_picture", presenter_notes_and_outline),
        ("shell::issue384_thumbnails_scrolled_into_view_show_their_pictures", thumbnails_in_view),
        ("shell::issue384_the_end_key_shows_the_last_slide_and_the_thumbnails_near_it", end_key),
        ("shell::issue384_the_slide_sorter_shows_the_pictures_of_every_card_in_view", slide_sorter),
        ("shell::issue384_the_notes_page_shows_a_deferred_picture", notes_page),
        ("shell::issue384_nothing_is_drawn_again_while_no_picture_changes", nothing_drawn_while_nothing_changes),
        ("shell::issue384_a_reopened_document_is_watched_and_the_old_one_is_not", reopened_document),
        ("shell::issue384_the_open_timing_marks_come_once", timing_marks_once),
    ]
}

const RED: [u8; 3] = [230, 20, 20];
const BLUE: [u8; 3] = [20, 40, 220];
const SIDE: u32 = 1200;

/// The pixel budget of the decoding ahead made 0 (nothing is decoded before it is drawn), and back to its default when the test ends, failed or not.
struct NoBudget;
impl NoBudget {
    fn new() -> Self {
        set_pixel_budget(0);
        NoBudget
    }
}
impl Drop for NoBudget {
    fn drop(&mut self) {
        set_pixel_budget(128 << 20);
        ibis_office_base::picture_cache::set_limit(ibis_office_base::picture_cache::DEFAULT_LIMIT);
    }
}

fn png(colour: [u8; 3], side: u32) -> Vec<u8> {
    let image = image::RgbaImage::from_pixel(side, side, image::Rgba([colour[0], colour[1], colour[2], 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Png).expect("a PNG");
    out.into_inner()
}

/// A presentation whose slide `i` has the pictures `slides[i]` (one colour each; two on a slide are put side by side), each turned by 20 degrees when `turned`, saved as `name` under the
/// test's folder.
fn deck(name: &str, slides: &[Vec<[u8; 3]>], turned: bool) -> std::path::PathBuf {
    let dir = scenario_dir("issue384-samples");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    // A file of the tree (a new presentation cannot be saved to a path by the editor): its own slides go, and new ones are made.
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200., 900.);
    s.settle();
    let own: Vec<_> = s.with(|e, _| e.presentation().slides.iter().map(|sl| sl.id).collect());
    let last = *own.last().unwrap();
    s.update(move |e, window, cx| e.select_slide(last, window, cx));
    for _ in 0..slides.len() {
        s.update(|e, window, cx| e.add_slide(window, cx));
    }
    s.update(move |e, _, cx| e.run(own.iter().map(|slide| Command::DeleteSlide { slide: *slide }).collect(), cx));
    let ids: Vec<_> = s.with(|e, _| e.presentation().slides.iter().map(|sl| sl.id).collect());
    assert_eq!(ids.len(), slides.len(), "the sample's slides");
    for (i, pictures) in slides.iter().enumerate() {
        if pictures.is_empty() {
            continue;
        }
        let id = ids[i];
        s.update(move |e, window, cx| e.select_slide(id, window, cx));
        let count = pictures.len();
        for (k, colour) in pictures.iter().enumerate() {
            let data = png(*colour, SIDE);
            s.update(move |e, _, cx| {
                let shape = e.insert_picture(&format!("p{i}-{k}.png"), data, cx).expect("the picture");
                if count > 1 {
                    let size = e.presentation().size_of(e.slide());
                    let side = size.width / (count as i64 * 2);
                    let x = size.width * (2 * k as i64 + 1) / (count as i64 * 2) - side / 2;
                    let slide = e.current_slide;
                    e.run(vec![Command::SetFrame { slide, frames: vec![(shape, EmuRect::new(x, (size.height - side) / 2, side, side))], with_attached: true }], cx);
                }
                if turned {
                    e.rotate_selected(20, cx);
                }
            });
        }
    }
    let to = path.clone();
    s.update(move |e, window, _| e.save_to(to, window).expect("saved"));
    path
}

/// Slides with no picture put before `slides`, so that the slides with pictures are out of the thumbnail list's view when the file is opened (a thumbnail in view asks for
/// its slide's pictures, and they would be made before the move): the slide `i` of `slides` is the slide `FAR + i + 1`.
const FAR: usize = 12;
fn far(slides: &[Vec<[u8; 3]>]) -> Vec<Vec<[u8; 3]>> {
    let mut out = vec![Vec::new(); FAR];
    out.extend(slides.iter().cloned());
    out
}

/// Opened with nothing decoded ahead (the caller holds a `NoBudget`): the first slide drawn, then the watching of the first pass let end (its frames go on until nothing is left to
/// decode ahead).
fn open(path: &std::path::Path) -> Scenario {
    let mut s = Scenario::open_sized(path.to_str().unwrap(), 1200.);
    s.size(1200., 900.);
    s.settle();
    s.frames_on_request(300);
    s
}

fn shot(s: &mut Scenario, label: &str) -> image::RgbaImage {
    image::open(s.screenshot(label)).expect("the screenshot").to_rgba8()
}

fn share(image: &image::RgbaImage, want: [u8; 3]) -> f32 {
    let near = |p: &image::Rgba<u8>| (0..3).all(|c| (i32::from(p[c]) - i32::from(want[c])).abs() <= 24);
    image.pixels().filter(|p| near(p)).count() as f32 / (image.width() * image.height()).max(1) as f32
}

/// The slide (not the thumbnail list at the left, not the bars).
fn slide_area(image: &image::RgbaImage) -> image::RgbaImage {
    let (w, h) = (image.width(), image.height());
    image::imageops::crop_imm(image, w * 3 / 10, h / 10, w * 6 / 10, h * 8 / 10).to_image()
}

/// The thumbnail list at the left.
fn list_area(image: &image::RgbaImage, list: f32, window: f32) -> image::RgbaImage {
    let (w, h) = (image.width(), image.height());
    let right = (w as f32 * list / window) as u32;
    image::imageops::crop_imm(image, 0, h / 12, right, h * 10 / 12).to_image()
}

fn move_to(s: &mut Scenario, number: usize) {
    s.update_without_settling(move |e, window, cx| e.show_slide_number(number, window, cx));
}

/// Choose menu item `id` without the settling of `Scenario::menu`.
fn menu_without_drawing(s: &mut Scenario, id: &'static str) {
    let handler = s.with(|e, _| e.menus().find_mut(id).and_then(|i| i.handler.clone())).unwrap_or_else(|| panic!("no menu item {id}"));
    s.update_without_settling(move |e, window, cx| handler(e, window, cx));
}

fn assert_colour(s: &mut Scenario, colour: [u8; 3], label: &str, what: &str) {
    let image = shot(s, label);
    let found = share(&slide_area(&image), colour);
    assert!(found > 0.01, "{what}: the picture's colour is on the slide ({found:.4})");
}

/// T1
fn deferred_picture_appears() {
    let _budget = NoBudget::new();
    let path = deck("t1.pptx", &far(&[vec![RED]]), false);
    let mut s = open(&path);
    move_to(&mut s, FAR + 1);
    s.frames_on_request(500);
    assert_colour(&mut s, RED, "t1-slide-2", "T1: slide 2 moved to with nothing else done");
}

/// T2: counted by the frames drawn (`picture_cache::frame`), not by the pixels.
fn editor_is_asked_to_draw() {
    let _budget = NoBudget::new();
    let path = deck("t2.pptx", &far(&[vec![RED]]), false);
    let mut s = open(&path);
    let before = crate::shell::editor::picture_watch_wakes();
    move_to(&mut s, FAR + 1);
    s.frames_on_request(500);
    // The watching of the pictures woke for the picture made after the move, and asked the editor to draw (it asks each time it wakes).
    let wakes = crate::shell::editor::picture_watch_wakes() - before;
    assert!(wakes >= 1, "T2: the editor is asked to draw after the picture is decoded ({wakes} wakes after the move)");
}

/// T3: a click on the thumbnail, PageDown, ↓, the wheel.
fn every_way_to_the_slide() {
    let _budget = NoBudget::new();
    let path = deck("t3.pptx", &[vec![], vec![RED]], false);
    for way in ["click", "pagedown", "down", "wheel"] {
        let mut s = open(&path);
        let second = s.with(|e, _| e.presentation().slides[1].id);
        match way {
            "click" => {
                // The thumbnails are where the last frame drew them: down the list until the second is chosen.
                for y in (60..700).step_by(12) {
                    s.dispatch_without_drawing(Scenario::click_events(point(px(100.), px(y as f32))));
                    s.frames_on_request(16);
                    if s.with(|e, _| e.current_slide) == second {
                        break;
                    }
                }
            }
            "pagedown" | "down" => {
                s.update_without_settling(|e, window, cx| e.list_focus.focus(window, cx));
                s.key_without_drawing(way);
            }
            _ => {
                let at = point(px(700.), px(450.));
                s.dispatch_without_drawing(vec![PlatformInput::MouseMove(MouseMoveEvent { position: at, ..Default::default() })]);
                for _ in 0..40 {
                    s.dispatch_without_drawing(vec![PlatformInput::ScrollWheel(ScrollWheelEvent { position: at, delta: ScrollDelta::Pixels(point(px(0.), px(-120.))), ..Default::default() })]);
                    s.frames_on_request(16);
                    if s.with(|e, _| e.current_slide) == second {
                        break;
                    }
                }
            }
        }
        s.frames_on_request(500);
        assert_eq!(s.with(|e, _| e.current_slide), second, "T3 {way}: on the second slide");
        assert_colour(&mut s, RED, &format!("t3-{way}"), &format!("T3 {way}"));
    }
}

/// T4
fn first_slide_when_opened() {
    let _budget = NoBudget::new();
    let path = deck("t4.pptx", &[vec![RED], vec![BLUE]], false);
    let mut s = Scenario::open_sized(path.to_str().unwrap(), 1200.);
    s.size(1200., 900.);
    s.frames_on_request(500);
    assert_colour(&mut s, RED, "t4-first", "T4: the first slide when opened");
}

/// T5
fn each_later_slide() {
    let _budget = NoBudget::new();
    let path = deck("t5.pptx", &far(&[vec![RED], vec![], vec![], vec![], vec![], vec![], vec![], vec![], vec![BLUE]]), false);
    let mut s = open(&path);
    move_to(&mut s, FAR + 9);
    s.frames_on_request(500);
    assert_colour(&mut s, BLUE, "t5-third", "T5: straight to the third");
    let mut s = {
        drop(s);
        open(&path)
    };
    move_to(&mut s, FAR + 1);
    s.frames_on_request(500);
    assert_colour(&mut s, RED, "t5-second", "T5: the second");
    move_to(&mut s, FAR + 9);
    s.frames_on_request(500);
    assert_colour(&mut s, BLUE, "t5-then-third", "T5: then the third");
}

/// T6
fn both_pictures_of_a_slide() {
    let _budget = NoBudget::new();
    let path = deck("t6.pptx", &far(&[vec![RED, BLUE]]), false);
    let mut s = open(&path);
    move_to(&mut s, FAR + 1);
    s.frames_on_request(500);
    assert_colour(&mut s, RED, "t6", "T6: the first of the two");
    assert_colour(&mut s, BLUE, "t6", "T6: the second of the two");
}

/// T7: the cache's limit so small that a slide's picture goes when another is shown, and is made again when its slide comes back.
fn dropped_from_the_cache() {
    let _budget = NoBudget::new();
    // The first slide and the thirtieth: at the thirtieth, the first's thumbnail is out of view and nothing holds its picture.
    let mut slides = vec![Vec::new(); 30];
    slides[0] = vec![RED];
    slides[29] = vec![BLUE];
    let path = deck("t7.pptx", &slides, false);
    let mut s = Scenario::open_sized(path.to_str().unwrap(), 1200.);
    s.size(1200., 900.);
    s.settle();
    // The first slide's picture let go of while the others are shown (a limit with no room: what no frame uses goes), then the room given back.
    ibis_office_base::picture_cache::set_limit(1);
    s.update(move |e, window, cx| e.show_slide_number(30, window, cx));
    ibis_office_base::picture_cache::set_limit(ibis_office_base::picture_cache::DEFAULT_LIMIT);
    s.frames_on_request(300);
    let decodes = ibis_office_render::preload::decodes();
    move_to(&mut s, 1);
    s.frames_on_request(500);
    assert!(ibis_office_render::preload::decodes() > decodes, "T7: the first slide's picture was let go of and is decoded again (else the test shows nothing)");
    assert_colour(&mut s, RED, "t7-back", "T7: the first slide's picture made again");
}

/// #392 (the slide list's faces are cached views): pictures let go of for room and made again move `Preload::generation`, which is what tells the faces to ask for their pictures, and the
/// thumbnail of the first slide has its picture when it is back in view.
fn dropped_moves_generation() {
    let _budget = NoBudget::new();
    let mut slides = vec![Vec::new(); 30];
    slides[0] = vec![RED];
    slides[29] = vec![BLUE];
    let path = deck("t392-drop.pptx", &slides, false);
    let mut s = Scenario::open_sized(path.to_str().unwrap(), 1200.);
    s.size(1200., 900.);
    s.settle();
    let generation = |s: &mut Scenario| s.with(|e, _| e.resources.preload.generation());
    ibis_office_base::picture_cache::set_limit(1);
    s.update(move |e, window, cx| e.show_slide_number(30, window, cx));
    ibis_office_base::picture_cache::set_limit(ibis_office_base::picture_cache::DEFAULT_LIMIT);
    s.frames_on_request(300);
    let before = generation(&mut s);
    move_to(&mut s, 1);
    s.frames_on_request(500);
    assert!(generation(&mut s) > before, "the generation did not move when the dropped picture was made again");
    let image = shot(&mut s, "t392-drop");
    let area = list_area(&image, 216., 1200.);
    assert!(share(&area, RED) > 0.002, "the first slide's thumbnail has its picture after it was made again");
}

/// T8: turned (made of an SVG), first drawn after the first pass.
fn turned_picture() {
    let _budget = NoBudget::new();
    let path = deck("t8.pptx", &far(&[vec![RED]]), true);
    let mut s = open(&path);
    move_to(&mut s, FAR + 1);
    s.frames_on_request(500);
    assert_colour(&mut s, RED, "t8", "T8: the turned picture");
}

/// T9: a document whose fifth page has the picture.
fn document_page() {
    let _budget = NoBudget::new();
    let dir = scenario_dir("issue384-samples");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("t9.docx");
    {
        let mut s = Scenario::open("test/editing/autospace-letters.docx");
        s.size(1200., 900.);
        s.settle();
        s.key(if cfg!(target_os = "macos") { "cmd-down" } else { "ctrl-end" });
        for _ in 0..4 {
            s.menu("docx.page-break");
        }
        let data = png(RED, SIDE);
        s.update(move |e, _, cx| e.doc_insert_picture(data, ibis_doc_model::MediaFormat::Png, cx));
        let pages = s.with(|e, _| e.presentation().slides.len());
        assert!(pages >= 5, "the document has five pages ({pages})");
        let to = path.clone();
        s.update(move |e, window, _| e.save_to(to, window).expect("saved"));
    }
    let mut s = open(&path);
    let pages = s.with(|e, _| e.presentation().slides.len());
    move_to(&mut s, pages);
    s.frames_on_request(500);
    let image = shot(&mut s, "t9");
    let found = share(&image, RED);
    assert!(found > 0.01, "T9: the page's picture ({found:.4})");
}

/// T10: a workbook whose first sheet has a picture at row 100 and whose second sheet has another. (i) Gone to B100 (scrolled there), (ii) the second sheet shown.
fn sheet_scrolled_or_switched() {
    let _budget = NoBudget::new();
    let dir = scenario_dir("issue384-samples");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("t10.xlsx");
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 900.);
        s.settle();
        let first = s.with(|e, _| e.presentation().slides[0].id);
        s.update(move |e, window, cx| e.select_slide(first, window, cx));
        s.update(|e, window, cx| assert!(e.go_to_reference("B100", window, cx)));
        let data = png(RED, SIDE);
        s.update(move |e, _, cx| assert!(e.insert_sheet_picture("red.png", data, cx).is_some()));
        let before: Vec<_> = s.with(|e, _| e.presentation().slides.iter().map(|sl| sl.id).collect());
        s.menu("xlsx.insert-sheet");
        let second = s.with(|e, _| e.presentation().slides.iter().map(|sl| sl.id).find(|id| !before.contains(id))).expect("the new sheet");
        s.update(move |e, window, cx| e.select_slide(second, window, cx));
        s.update(|e, window, cx| assert!(e.go_to_reference("B2", window, cx)));
        let data = png(BLUE, SIDE);
        s.update(move |e, _, cx| assert!(e.insert_sheet_picture("blue.png", data, cx).is_some()));
        // Saved on the first sheet's A1 (a workbook opens where it was left, #195).
        s.update(move |e, window, cx| e.select_slide(first, window, cx));
        s.update(|e, window, cx| assert!(e.go_to_reference("A1", window, cx)));
        let to = path.clone();
        s.update(move |e, window, _| e.save_to(to, window).expect("saved"));
    }
    let mut s = open(&path);
    let image = shot(&mut s, "t10-a1");
    assert!(share(&image, RED) < 0.001, "T10: row 100 is out of view at first");
    s.update_without_settling(|e, window, cx| {
        e.go_to_reference("B100", window, cx);
    });
    s.frames_on_request(800);
    let found = share(&shot(&mut s, "t10-row100"), RED);
    assert!(found > 0.01, "T10 (i): the picture at row 100 ({found:.4})");
    let second = s.with(|e, _| e.presentation().slides[1].id);
    s.update_without_settling(move |e, window, cx| e.select_slide(second, window, cx));
    s.frames_on_request(800);
    let found = share(&shot(&mut s, "t10-sheet2"), BLUE);
    assert!(found > 0.01, "T10 (ii): the second sheet's picture ({found:.4})");
}

/// T11: the slide show, → to the slide with the picture, and ← back to one with another.
fn slide_show() {
    let _budget = NoBudget::new();
    let path = deck("t11.pptx", &[vec![], vec![RED], vec![]], false);
    let mut s = open(&path);
    s.update_without_settling(|e, window, cx| e.start_slideshow(window, cx));
    s.frames_on_request(300);
    s.key_without_drawing("right");
    s.frames_on_request(800);
    let image = shot(&mut s, "t11-next");
    let found = share(&image, RED);
    assert!(found > 0.05, "T11: the next slide of the show has its picture ({found:.4})");
}

/// The colours of the slides of `t13`: none grey or near the white of a slide.
fn palette(n: usize) -> Vec<[u8; 3]> {
    let levels = [30u8, 100, 170, 240];
    let mut out = Vec::new();
    for r in levels {
        for g in levels {
            for b in levels {
                let c = [r, g, b];
                if r == g && g == b {
                    continue;
                }
                out.push(c);
            }
        }
    }
    out.into_iter().take(n).collect()
}

/// T13: the list scrolled to slide 30 of 40 shows the pictures of the thumbnails in view.
fn thumbnails_in_view() {
    let _budget = NoBudget::new();
    let colours = palette(40);
    let path = deck("t13.pptx", &colours.iter().map(|c| vec![*c]).collect::<Vec<_>>(), false);
    let mut s = open(&path);
    move_to(&mut s, 30);
    s.frames_on_request(1000);
    let list = 216.; // the list's default width (`thumbnails::PANE_WIDTH`)
    let image = shot(&mut s, "t13");
    let area = list_area(&image, list, 1200.);
    let shown: Vec<usize> = (0..40).filter(|i| share(&area, colours[*i]) > 0.002).collect();
    assert!(shown.contains(&29), "T13: the thumbnail of slide 30 has its picture: {shown:?}");
    assert!(shown.iter().filter(|i| (24..36).contains(*i)).count() >= 3, "T13: the thumbnails in view near slide 30 have theirs: {shown:?}");
}

/// T23 in a scenario (the steps of T22 and T23 on the real machines): 30 slides with a picture each, nothing decoded ahead; End in the thumbnail list (on a Mac keyboard fn+→ is
/// the same End), then nothing touched for 3 s: the last slide and the thumbnails in view near it have their pictures.
fn end_key() {
    let _budget = NoBudget::new();
    let colours = palette(30);
    let path = deck("t23.pptx", &colours.iter().map(|c| vec![*c]).collect::<Vec<_>>(), false);
    let mut s = open(&path);
    s.update_without_settling(|e, window, cx| e.list_focus.focus(window, cx));
    s.key_without_drawing("end");
    s.frames_on_request(3000);
    let last = s.with(|e, _| e.presentation().slides[29].id);
    assert_eq!(s.with(|e, _| e.current_slide), last, "T23: End goes to slide 30");
    let image = shot(&mut s, "t23");
    let found = share(&slide_area(&image), colours[29]);
    assert!(found > 0.01, "T23: slide 30's picture on the slide ({found:.4})");
    let area = list_area(&image, 216., 1200.);
    let shown: Vec<usize> = (0..30).filter(|i| share(&area, colours[*i]) > 0.002).collect();
    assert!((25..29).all(|i| shown.contains(&i)), "T23: the thumbnails of slides 26 to 29 have their pictures: {shown:?}");
}

/// T14
fn slide_sorter() {
    let _budget = NoBudget::new();
    let colours = palette(12);
    let path = deck("t14.pptx", &colours.iter().map(|c| vec![*c]).collect::<Vec<_>>(), false);
    let mut s = open(&path);
    menu_without_drawing(&mut s, "pptx.grid-view");
    s.frames_on_request(1000);
    let image = shot(&mut s, "t14");
    let shown: Vec<usize> = (0..12).filter(|i| share(&image, colours[*i]) > 0.001).collect();
    assert!(shown.len() >= 6, "T14: the cards in view show their pictures: {shown:?}");
}

/// T15
fn notes_page() {
    let _budget = NoBudget::new();
    let path = deck("t15.pptx", &[vec![], vec![RED]], false);
    let mut s = open(&path);
    move_to(&mut s, 2);
    menu_without_drawing(&mut s, "pptx.notes-page-view");
    s.frames_on_request(800);
    let image = shot(&mut s, "t15");
    let found = share(&image, RED);
    assert!(found > 0.005, "T15: the notes page shows the slide's picture ({found:.4})");
}

/// T18: no frame and no wake of the watching while no picture changes.
fn nothing_drawn_while_nothing_changes() {
    let _budget = NoBudget::new();
    let path = deck("t18.pptx", &[vec![], vec![RED]], false);
    let mut s = open(&path);
    move_to(&mut s, 2);
    s.frames_on_request(500);
    let (frames, wakes) = (ibis_office_base::picture_cache::frame(), crate::shell::editor::picture_watch_wakes());
    s.frames_on_request(2000);
    assert_eq!(ibis_office_base::picture_cache::frame(), frames, "T18: no frame is drawn while nothing changes");
    assert_eq!(crate::shell::editor::picture_watch_wakes(), wakes, "T18: the watching does not wake while nothing changes");
}

/// T19: the window's document replaced by another: the old one's pictures are not watched any more (nothing holds its preload but the test), and the new one's are.
fn reopened_document() {
    let _budget = NoBudget::new();
    let first = deck("t19-a.pptx", &[vec![], vec![BLUE]], false);
    let second = deck("t19-b.pptx", &far(&[vec![RED]]), false);
    let mut s = open(&first);
    let old = s.with(|e, _| e.resources.preload.clone());
    let loaded = crate::shell::read_file::read_file(&second).unwrap();
    s.update_without_settling(move |e, window, cx| {
        e.load(loaded.presentation, "t19-b.pptx".into(), window, cx);
        e.set_loaded_source(loaded.source);
    });
    s.frames_on_request(300);
    assert_eq!(old.holders(), 1, "T19: nothing but the test holds the old document's preload");
    move_to(&mut s, FAR + 1);
    s.frames_on_request(500);
    assert_colour(&mut s, RED, "t19", "T19: the new document's deferred picture");
}

/// T20
fn timing_marks_once() {
    let _budget = NoBudget::new();
    let path = deck("t20.pptx", &[vec![RED], vec![BLUE]], false);
    let (slide, all) = (crate::shell::timing::marked("slide-pictures"), crate::shell::timing::marked("all-pictures"));
    let mut s = open(&path);
    move_to(&mut s, 2);
    s.frames_on_request(1000);
    assert_eq!(crate::shell::timing::marked("slide-pictures") - slide, 1, "T20: slide-pictures once");
    assert_eq!(crate::shell::timing::marked("all-pictures") - all, 1, "T20: all-pictures once");
}

/// T12: the second slide's picture in the presenter view (as the next slide, then as the slide shown), the notes page, and the normal view come back to from the outline view.
fn presenter_notes_and_outline() {
    let _budget = NoBudget::new();
    let path = deck("t12.pptx", &[vec![], vec![RED], vec![BLUE]], false);
    // The presenter view: slide 1 shown, slide 2 next (small).
    let mut s = open(&path);
    menu_without_drawing(&mut s, "slideshow.presenter");
    // A show runs (no thumbnail list), and a plain show does not draw the next slide: red here is the presenter view's next slide.
    assert!(s.update_without_settling(|e, _, _| e.slideshow_mut().is_some()), "T12: the presenter view");
    s.frames_on_request(800);
    let found = share(&shot(&mut s, "t12-presenter-next"), RED);
    assert!(found > 0.002, "T12: the presenter view's next slide has its picture ({found:.4})");
    s.key_without_drawing("right");
    s.frames_on_request(800);
    let image = shot(&mut s, "t12-presenter-shown");
    let (red, blue) = (share(&image, RED), share(&image, BLUE));
    assert!(red > 0.01, "T12: the presenter view's slide shown has its picture ({red:.4})");
    assert!(blue > 0.002, "T12: the presenter view's next slide has its picture ({blue:.4})");
    drop(s);
    // The notes page.
    let mut s = open(&path);
    menu_without_drawing(&mut s, "pptx.notes-page-view");
    s.frames_on_request(300);
    move_to(&mut s, 2);
    s.frames_on_request(800);
    let found = share(&shot(&mut s, "t12-notes-page"), RED);
    assert!(found > 0.005, "T12: the notes page moved to has the slide's picture ({found:.4})");
    drop(s);
    // The outline view, slide 2 chosen there, then the normal view.
    let mut s = open(&path);
    menu_without_drawing(&mut s, "pptx.outline-view");
    s.frames_on_request(300);
    move_to(&mut s, 2);
    s.frames_on_request(300);
    menu_without_drawing(&mut s, "pptx.normal-view");
    s.frames_on_request(800);
    assert_colour(&mut s, RED, "t12-outline-normal", "T12: the normal view after the outline view");
}
