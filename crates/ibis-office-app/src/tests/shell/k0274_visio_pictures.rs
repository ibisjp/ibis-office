// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0274 (`tasks/doc/test-design/K0274.md`): the pictures in a drawing Visio made can be moved, resized, deleted, and the
//! changes undone. The drawings are `test/editing/k0274/*.vsdx` (`scripts/gen-k0274-fixtures.py`), written as Visio writes them.
//!
//! The tests do what a person does (click, drag, keys on the window) and judge by what is drawn and by the saved file, not by
//! how it is made: where a picture is on the screen is found by its colour (each picture is one colour), and the scale of the
//! page on the screen from the picture's size in the file.
//!
//! All wait for the implementation (`ignored`). The user's answers (2026-12-17): Visio's own shapes can be moved too (Q1 b), pictures can be added
//! (Q2 b), a picture inside a group can be moved alone (Q3 b), and a glued line's end follows (Q4 a). The work is in two parts: part A the pictures
//! (T01–T12, T14–T17, T20–T24), then part B Visio's own shapes (B01–B08). T14 guards part A (a drawing without pictures as before); part B replaces
//! it with B08.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ibis_formats::Kind;
use ibis_office_pdf::ibis_pdf;

use crate::shell::scenario::{Scenario, repo_root};

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0274_t01_drag_moves_a_visio_picture", t01_drag_moves),
        ("shell::k0274_t02_arrow_keys_move_a_visio_picture", t02_arrow_keys),
        ("shell::k0274_t03_corner_resizes_a_visio_picture_keeping_its_shape", t03_corner_resize),
        ("shell::k0274_t04_delete_removes_a_visio_picture_and_keeps_a_shared_image", t04_delete),
        ("shell::k0274_t05_undo_and_redo_each_step", t05_undo_redo),
        ("shell::k0274_t06_what_was_not_touched_stays_as_it_was", t06_untouched),
        ("shell::k0274_t07_a_connector_glued_to_a_picture_follows_it", t07_glued_connector),
        ("shell::k0274_t08_a_turned_and_cut_picture_keeps_its_turn_and_cut", t08_turned_cut),
        ("shell::k0274_t09_a_picture_on_the_second_page", t09_second_page),
        ("shell::k0274_t10_saved_then_opened_again", t10_reopen),
        ("shell::k0274_t11_pdf_has_the_picture_where_it_was_moved", t11_pdf),
        ("shell::k0274_t12_opening_and_selecting_change_nothing", t12_no_change),
        ("shell::k0274_t14_a_drawing_without_pictures_is_as_before", t14_no_pictures),
        ("shell::k0274_t15_zoomed_the_move_is_in_the_page", t15_zoomed),
        ("shell::k0274_t16_a_finger_moves_a_picture", t16_touch),
        ("shell::k0274_t17_a_read_only_file_is_not_changed", t17_read_only),
        ("shell::k0274_t20_a_picture_in_a_group_moves_alone", t20_group_picture),
        ("shell::k0274_t21_insert_picture_adds_one_to_a_visio_drawing", t21_insert_picture),
        ("shell::k0274_t22_a_dropped_picture_is_added_where_it_was_dropped", t22_drop_picture),
        ("shell::k0274_t23_an_added_picture_is_undone_and_leaves_the_rest", t23_added_undo_untouched),
        ("shell::k0274_t24_the_insert_menu_closes_and_runs_by_keys", t24_insert_menu_contract),
        ("shell::k0274_b01_a_drag_moves_a_visio_rectangle", b01_rectangle_moves),
        ("shell::k0274_b02_a_corner_resizes_a_visio_rectangle", b02_rectangle_resize),
        ("shell::k0274_b03_delete_removes_a_shape_and_the_line_stays", b03_rectangle_delete),
        ("shell::k0274_b04_a_line_glued_to_a_moved_shape_follows", b04_glued_line_follows_shape),
        ("shell::k0274_b05_a_group_moves_as_one", b05_group_moves),
        ("shell::k0274_b06_undo_and_redo_of_shapes", b06_shapes_undo_redo),
        ("shell::k0274_b07_moving_a_shape_leaves_the_rest", b07_shapes_untouched),
        ("shell::k0274_b08_a_drawing_without_pictures_is_editable", b08_no_pictures_editable),
    ]
}

const RED: [u8; 3] = [255, 0, 0];
const BLUE: [u8; 3] = [0, 0, 255];
const GREEN: [u8; 3] = [0, 160, 0];
const MAGENTA: [u8; 3] = [255, 0, 255];
/// The fill of the rectangle (shape 4) and of the one in the group (shape 10).
const YELLOW: [u8; 3] = [255, 255, 204];
const CYAN: [u8; 3] = [0, 255, 255];
/// The picture the tests add (T21–T24): one colour no shape of the drawings has.
const ORANGE: [u8; 3] = [255, 128, 0];
const WIDTH: f32 = 1200.;
const HEIGHT: f32 = 800.;

fn fixture(name: &str) -> PathBuf {
    repo_root().join("test/editing/k0274").join(name)
}

fn open(name: &str) -> Scenario {
    let mut s = Scenario::open(&format!("test/editing/k0274/{name}"));
    s.size(WIDTH, HEIGHT);
    s.settle();
    s
}

/// The boxes (window points: left, top, right, bottom) of the places drawn in `rgb`, top first; places apart by a gap of rows are
/// separate boxes (picture A is above picture C, both red).
fn boxes(s: &mut Scenario, rgb: [u8; 3], tag: &str) -> Vec<(f32, f32, f32, f32)> {
    let path = s.screenshot(tag);
    let img = image::open(&path).expect("screenshot opens").to_rgba8();
    let k = img.width() as f32 / WIDTH;
    let near = |p: &image::Rgba<u8>| (0..3).all(|c| (i32::from(p[c]) - i32::from(rgb[c])).abs() <= 24);
    let mut rows: BTreeMap<u32, (u32, u32)> = BTreeMap::new();
    for (x, y, p) in img.enumerate_pixels() {
        if near(p) {
            let r = rows.entry(y).or_insert((x, x));
            r.0 = r.0.min(x);
            r.1 = r.1.max(x);
        }
    }
    let mut out: Vec<(f32, f32, f32, f32)> = Vec::new();
    let mut last: Option<u32> = None;
    for (&y, &(x0, x1)) in &rows {
        // Fewer than 3 pixels in a row is an edge's smoothing, not a picture.
        if x1 - x0 < 3 {
            continue;
        }
        match (last, out.last_mut()) {
            (Some(l), Some(b)) if y <= l + 2 => {
                b.0 = b.0.min(x0 as f32 / k);
                b.2 = b.2.max(x1 as f32 / k);
                b.3 = y as f32 / k;
            }
            _ => out.push((x0 as f32 / k, y as f32 / k, x1 as f32 / k, y as f32 / k)),
        }
        last = Some(y);
    }
    out
}

fn the_box(s: &mut Scenario, rgb: [u8; 3], index: usize, tag: &str) -> (f32, f32, f32, f32) {
    let found = boxes(s, rgb, tag);
    *found.get(index).unwrap_or_else(|| panic!("{tag}: picture {index} of colour {rgb:?} is not drawn: {found:?}"))
}

fn center(b: (f32, f32, f32, f32)) -> (f32, f32) {
    ((b.0 + b.2) / 2., (b.1 + b.3) / 2.)
}

/// Window points to the inch on the page, from picture A (2 in wide in the file).
fn points_per_inch(s: &mut Scenario, tag: &str) -> f32 {
    let a = the_box(s, RED, 0, tag);
    (a.2 - a.0) / 2.0
}

fn parts(path: &Path) -> BTreeMap<String, Vec<u8>> {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let zip = ibis_formats::ibis_ooxml::zip::Archive::new(Arc::from(bytes)).expect("the saved file is a zip");
    zip.entries().iter().filter(|e| !e.name.ends_with('/')).map(|e| (e.name.clone(), zip.read(e).expect("part reads"))).collect()
}

/// The cells (N → V) of the shape `id` on `page` of a saved file, with the shape's kind; `None` if the shape is gone.
fn shape_cells(parts: &BTreeMap<String, Vec<u8>>, page: usize, id: u32) -> Option<BTreeMap<String, f64>> {
    let xml = String::from_utf8(parts.get(&format!("visio/pages/page{page}.xml"))?.clone()).ok()?;
    let doc = roxmltree::Document::parse(&xml).expect("page xml parses");
    let shape = doc.descendants().find(|n| n.has_tag_name("Shape") && n.attribute("ID") == Some(&id.to_string()))?;
    Some(
        shape
            .children()
            .filter(|c| c.has_tag_name("Cell"))
            .filter_map(|c| Some((c.attribute("N")?.to_string(), c.attribute("V")?.parse::<f64>().ok()?)))
            .collect(),
    )
}

/// The XML of the shape `id` on `page`, as written.
fn shape_xml(parts: &BTreeMap<String, Vec<u8>>, page: usize, id: u32) -> Option<String> {
    let xml = String::from_utf8(parts.get(&format!("visio/pages/page{page}.xml"))?.clone()).ok()?;
    let doc = roxmltree::Document::parse(&xml).ok()?;
    let shape = doc.descendants().find(|n| n.has_tag_name("Shape") && n.attribute("ID") == Some(&id.to_string()))?;
    Some(xml[shape.range()].to_string())
}

fn connects(parts: &BTreeMap<String, Vec<u8>>, page: usize) -> Vec<(String, String, String)> {
    let xml = String::from_utf8(parts[&format!("visio/pages/page{page}.xml")].clone()).unwrap();
    let doc = roxmltree::Document::parse(&xml).unwrap();
    doc.descendants()
        .filter(|n| n.has_tag_name("Connect"))
        .map(|n| (n.attribute("FromSheet").unwrap_or("").into(), n.attribute("FromCell").unwrap_or("").into(), n.attribute("ToSheet").unwrap_or("").into()))
        .collect()
}

fn original() -> BTreeMap<String, Vec<u8>> {
    parts(&fixture("visio-pictures.vsdx"))
}

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

/// Drags picture A by `(dx, dy)` window points from its centre.
fn drag_a(s: &mut Scenario, dx: f32, dy: f32, tag: &str) {
    let (x, y) = center(the_box(s, RED, 0, tag));
    s.drag((x, y), (x + dx, y + dy));
    s.settle();
}

fn assert_editable(s: &mut Scenario, what: &str) {
    assert!(s.with(|e, _| e.is_dirty()), "{what}: the drawing is changed (dirty)");
}

/// T01 (R1, R2): dragging picture A moves it by the distance dragged, in the page's inches; its size does not change.
fn t01_drag_moves() {
    let mut s = open("visio-pictures.vsdx");
    let ppi = points_per_inch(&mut s, "k0274-t01-before") as f64;
    let before = the_box(&mut s, RED, 0, "k0274-t01-before");
    drag_a(&mut s, 60., 40., "k0274-t01-before");
    assert_editable(&mut s, "T01");
    let after = the_box(&mut s, RED, 0, "k0274-t01-after");
    assert!(close((after.0 - before.0) as f64, 60., 3.) && close((after.1 - before.1) as f64, 40., 3.), "T01: drawn moved by the drag: {before:?} -> {after:?}");
    let saved = parts(&s.save_as("k0274-t01.vsdx"));
    let a = shape_cells(&saved, 1, 3).expect("T01: picture A is kept");
    assert!(close(a["PinX"], 2.0 + 60. / ppi, 0.03) && close(a["PinY"], 8.0 - 40. / ppi, 0.03), "T01: PinX/PinY {:?}/{:?}, {ppi} points to the inch", a["PinX"], a["PinY"]);
    assert!(close(a["Width"], 2.0, 1e-6) && close(a["Height"], 1.5, 1e-6), "T01: the size is the same: {a:?}");
}

/// T02 (R2): the arrow keys move the selected picture by the drawing's step (1 pt, Shift 10 pt, as the drawing's own shapes).
fn t02_arrow_keys() {
    let mut s = open("visio-pictures.vsdx");
    let (x, y) = center(the_box(&mut s, RED, 0, "k0274-t02"));
    s.click((x, y));
    s.key("right");
    s.key("shift-down");
    assert_editable(&mut s, "T02");
    let saved = parts(&s.save_as("k0274-t02.vsdx"));
    let a = shape_cells(&saved, 1, 3).unwrap();
    assert!(close(a["PinX"], 2.0 + 1. / 72., 1e-3) && close(a["PinY"], 8.0 - 10. / 72., 1e-3), "T02: {a:?}");
}

/// T03 (R3): a corner handle resizes the picture; a picture keeps its proportions by default (as in the other three screens, K0230 V6), and
/// the image fills the new frame (ImgWidth/ImgHeight follow Width/Height).
fn t03_corner_resize() {
    let mut s = open("visio-pictures.vsdx");
    let b = the_box(&mut s, RED, 0, "k0274-t03-before");
    s.click(center(b));
    s.settle();
    // The south-east corner, dragged unevenly.
    s.drag((b.2, b.3), (b.2 + 50., b.3 + 5.));
    s.settle();
    assert_editable(&mut s, "T03");
    let after = the_box(&mut s, RED, 0, "k0274-t03-after");
    assert!(after.2 - after.0 > b.2 - b.0 + 30., "T03: drawn wider: {b:?} -> {after:?}");
    let saved = parts(&s.save_as("k0274-t03.vsdx"));
    let a = shape_cells(&saved, 1, 3).unwrap();
    assert!(a["Width"] > 2.3, "T03: wider: {a:?}");
    assert!(close(a["Width"] / a["Height"], 2.0 / 1.5, 0.02), "T03: proportions kept: {a:?}");
    assert!(close(a["ImgWidth"], a["Width"], 1e-3) && close(a["ImgHeight"], a["Height"], 1e-3), "T03: the image fills the frame: {a:?}");
    // The north-west corner stays where it was (the drag was of the south-east one).
    let left = a["PinX"] - a["Width"] / 2.;
    let top = a["PinY"] + a["Height"] / 2.;
    assert!(close(left, 1.0, 0.02) && close(top, 8.75, 0.02), "T03: the opposite corner stays: left {left}, top {top}");
}

/// T04 (R4): Delete removes the selected picture. Picture C shows the same image, which stays in the file; the glue of the connector to A
/// goes (Q4); nothing else changes.
fn t04_delete() {
    let mut s = open("visio-pictures.vsdx");
    let at = center(the_box(&mut s, RED, 0, "k0274-t04"));
    s.click(at);
    s.key("delete");
    assert_editable(&mut s, "T04");
    assert_eq!(boxes(&mut s, RED, "k0274-t04-after").len(), 1, "T04: only picture C is drawn in red");
    let saved = parts(&s.save_as("k0274-t04.vsdx"));
    assert!(shape_cells(&saved, 1, 3).is_none(), "T04: picture A is gone");
    assert!(shape_cells(&saved, 1, 6).is_some(), "T04: picture C stays");
    assert_eq!(saved.get("visio/media/image1.png"), original().get("visio/media/image1.png"), "T04: the image C shows stays");
    assert!(!connects(&saved, 1).iter().any(|(_, _, to)| to == "3"), "T04: no glue to the deleted picture");
}

/// T05 (R5): undo takes back one operation per step (move, resize, delete), redo does it again, and undoing all gives the drawing as it was.
fn t05_undo_redo() {
    let mut s = open("visio-pictures.vsdx");
    drag_a(&mut s, 60., 0., "k0274-t05-a");
    let moved = the_box(&mut s, RED, 0, "k0274-t05-moved");
    s.click(center(moved));
    s.drag((moved.2, moved.3), (moved.2 + 40., moved.3 + 30.));
    s.settle();
    let resized = the_box(&mut s, RED, 0, "k0274-t05-resized");
    s.click(center(resized));
    s.key("delete");
    assert_eq!(boxes(&mut s, RED, "k0274-t05-deleted").len(), 1, "T05: deleted");
    s.key("cmd-z");
    assert!(close(the_box(&mut s, RED, 0, "k0274-t05-undo1").2 as f64, resized.2 as f64, 2.), "T05: undo 1 brings back the resized picture");
    s.key("cmd-z");
    assert!(close(the_box(&mut s, RED, 0, "k0274-t05-undo2").2 as f64, moved.2 as f64, 2.), "T05: undo 2 takes back the resize");
    s.key("cmd-shift-z");
    assert!(close(the_box(&mut s, RED, 0, "k0274-t05-redo").2 as f64, resized.2 as f64, 2.), "T05: redo resizes again");
    s.key("cmd-z");
    s.key("cmd-z");
    let saved = parts(&s.save_as("k0274-t05.vsdx"));
    let was = original();
    for id in [3, 4, 5, 6, 7, 8] {
        assert_eq!(shape_cells(&saved, 1, id), shape_cells(&was, 1, id), "T05: shape {id} is as it was after undoing all");
    }
}

/// T06 (R6): moving picture A changes A (and the connector glued to it, T07) only: every other part of the file is the same bytes, and every
/// other shape on the page is the same XML.
fn t06_untouched() {
    let mut s = open("visio-pictures.vsdx");
    drag_a(&mut s, 60., 40., "k0274-t06");
    let saved = parts(&s.save_as("k0274-t06.vsdx"));
    let was = original();
    let names = |p: &BTreeMap<String, Vec<u8>>| p.keys().cloned().collect::<Vec<_>>();
    assert_eq!(names(&saved), names(&was), "T06: the same parts");
    for (name, bytes) in &was {
        if name != "visio/pages/page1.xml" && name != "docProps/app.xml" && name != "docProps/core.xml" {
            assert_eq!(saved.get(name), Some(bytes), "T06: {name} is the same bytes");
        }
    }
    for id in [4, 5, 6, 8] {
        assert_eq!(shape_xml(&saved, 1, id), shape_xml(&was, 1, id), "T06: shape {id} is the same XML");
    }
    assert_eq!(connects(&saved, 1), connects(&was, 1), "T06: the glue is the same");
    assert_eq!(shape_cells(&saved, 1, 3).unwrap().keys().collect::<Vec<_>>(), shape_cells(&was, 1, 3).unwrap().keys().collect::<Vec<_>>(), "T06: picture A has the same cells");
}

/// T07 (R6, Q4): the end of the connector glued to picture A follows A, as Visio draws it; its other end stays on the rectangle.
fn t07_glued_connector() {
    let mut s = open("visio-pictures.vsdx");
    let ppi = points_per_inch(&mut s, "k0274-t07") as f64;
    drag_a(&mut s, 0., 60., "k0274-t07");
    let saved = parts(&s.save_as("k0274-t07.vsdx"));
    let c = shape_cells(&saved, 1, 7).expect("T07: the connector stays");
    assert!(close(c["BeginY"], 8.0 - 60. / ppi, 0.05), "T07: the end at A moved with A: {c:?}");
    assert!(close(c["EndX"], 5.0, 1e-3) && close(c["EndY"], 8.0, 1e-3), "T07: the end at the rectangle stays: {c:?}");
}

/// T08 (R7): picture B is turned (Angle) and cut (ImgOffsetX, ImgWidth): moving and resizing it keeps the turn and the cut, in proportion.
fn t08_turned_cut() {
    let mut s = open("visio-pictures.vsdx");
    let before = the_box(&mut s, BLUE, 0, "k0274-t08-before");
    let (x, y) = center(before);
    s.drag((x, y), (x + 80., y));
    s.settle();
    assert_editable(&mut s, "T08");
    let after = the_box(&mut s, BLUE, 0, "k0274-t08-after");
    assert!(close((after.0 - before.0) as f64, 80., 3.) && close((after.2 - after.0) as f64, (before.2 - before.0) as f64, 2.), "T08: drawn moved, same size: {before:?} -> {after:?}");
    let saved = parts(&s.save_as("k0274-t08.vsdx"));
    let b = shape_cells(&saved, 1, 5).unwrap();
    assert!(close(b["Angle"], 0.5, 1e-6), "T08: the turn stays: {b:?}");
    assert!(close(b["ImgOffsetX"], -0.2, 1e-6) && close(b["ImgWidth"], 2.4, 1e-6), "T08: the cut stays: {b:?}");
}

/// T09 (R1, R6): a picture on the second page moves; the first page is untouched.
fn t09_second_page() {
    let mut s = open("visio-pictures.vsdx");
    // (A drawing's pages are its slides: PageDown shows the next one.)
    s.key("pagedown");
    s.settle();
    let before = the_box(&mut s, GREEN, 0, "k0274-t09-before");
    let (x, y) = center(before);
    s.drag((x, y), (x + 50., y + 50.));
    s.settle();
    assert_editable(&mut s, "T09");
    let saved = parts(&s.save_as("k0274-t09.vsdx"));
    let was = original();
    assert_eq!(saved.get("visio/pages/page1.xml"), was.get("visio/pages/page1.xml"), "T09: page 1 is the same bytes");
    let d = shape_cells(&saved, 2, 3).unwrap();
    assert!(d["PinX"] > 4.0 && d["PinY"] < 5.0, "T09: picture D moved right and down: {d:?}");
}

/// T10 (R8): the saved drawing opens again with the picture where it was moved, and its pictures can be moved again.
fn t10_reopen() {
    let mut s = open("visio-pictures.vsdx");
    drag_a(&mut s, 60., 40., "k0274-t10");
    let moved = the_box(&mut s, RED, 0, "k0274-t10-moved");
    let path = s.save_as("k0274-t10.vsdx");
    let mut again = Scenario::open(path.to_str().unwrap());
    again.size(WIDTH, HEIGHT);
    again.settle();
    let reopened = the_box(&mut again, RED, 0, "k0274-t10-reopened");
    assert!(close(reopened.0 as f64, moved.0 as f64, 2.) && close(reopened.1 as f64, moved.1 as f64, 2.), "T10: {moved:?} -> {reopened:?}");
    drag_a(&mut again, -30., 0., "k0274-t10-reopened");
    assert_editable(&mut again, "T10: moved again");
}

/// T11 (R9): the PDF of the edited drawing has picture A where it was moved.
fn t11_pdf() {
    let mut s = open("visio-pictures.vsdx");
    let ppi = points_per_inch(&mut s, "k0274-t11") as f64;
    drag_a(&mut s, 72., 0., "k0274-t11");
    let dir = repo_root().join("target/scenario/k0274-t11");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("moved.pdf");
    let job = s.with(|e, _| e.write_pdf(out.clone())).expect("T11: a PDF job");
    job().expect("T11: PDF written");
    let mut pdf = ibis_pdf::PdfContainer::from_bytes(std::fs::read(&out).unwrap()).expect("T11: the PDF opens");
    let scene = ibis_pdf::interpret::interpret_page_scene(&mut pdf, 0).expect("T11: page 1");
    let mut reds = Vec::new();
    for cmd in &scene.display_list {
        if let ibis_pdf::DisplayCmd::DrawImage { bounds, rgba, .. } = cmd
            && rgba.len() >= 4
            && rgba[0] > 200
            && rgba[1] < 40
            && rgba[2] < 40
        {
            reds.push(*bounds);
        }
    }
    // Picture A (the upper red one; the PDF's y is from the bottom): its left edge at (2 - 1 + 72 / ppi) in.
    let top = reds.iter().max_by(|a, b| a.y0.max(a.y1).total_cmp(&b.y0.max(b.y1))).expect("T11: red pictures in the PDF");
    let want = (1.0 + 72. / ppi) * 72.;
    assert!(close(f64::from(top.x0.min(top.x1)), want, 3.), "T11: picture A's left edge at {want} pt: {top:?}");
}

/// T12 (R6): opening the drawing and clicking a picture (selection only) changes nothing: not dirty, and saving gives every part as it was.
fn t12_no_change() {
    let mut s = open("visio-pictures.vsdx");
    let at = center(the_box(&mut s, RED, 0, "k0274-t12"));
    s.click(at);
    s.settle();
    assert!(!s.with(|e, _| e.is_dirty()), "T12: selecting is no change");
    let saved = parts(&s.save_as("k0274-t12.vsdx"));
    let was = original();
    for (name, bytes) in &was {
        if !name.starts_with("docProps/") {
            assert_eq!(saved.get(name), Some(bytes), "T12: {name} is as it was");
        }
    }
}

/// T14 (R10; part A's guard): a drawing Visio made without pictures opens as it did before K0274 (as a preview), and nothing in it moves. Part B
/// (Q1 b) replaces it with B08.
fn t14_no_pictures() {
    let mut s = open("visio-no-pictures.vsdx");
    assert_eq!(s.with(|e, _| e.format.kind()), Kind::Pdf, "T14: as before (preview)");
    s.drag((600., 300.), (650., 350.));
    s.settle();
    assert!(!s.with(|e, _| e.is_dirty()), "T14: nothing changed");
}

/// T15 (R1, R2): zoomed to 200 %, a drag moves the picture by the dragged distance at that zoom.
fn t15_zoomed() {
    let mut s = open("visio-pictures.vsdx");
    let ppi1 = points_per_inch(&mut s, "k0274-t15-100");
    s.key("cmd-=");
    s.key("cmd-=");
    s.settle();
    let ppi = points_per_inch(&mut s, "k0274-t15-zoomed") as f64;
    assert!(ppi > ppi1 as f64 * 1.2, "T15: zoomed in: {ppi1} -> {ppi}");
    drag_a(&mut s, 50., 0., "k0274-t15-zoomed");
    let saved = parts(&s.save_as("k0274-t15.vsdx"));
    let a = shape_cells(&saved, 1, 3).unwrap();
    assert!(close(a["PinX"], 2.0 + 50. / ppi, 0.03), "T15: {a:?} at {ppi} points to the inch");
}

/// T16 (R1, R2): a finger drag (iPad, Android) moves the picture as the mouse does.
fn t16_touch() {
    let mut s = open("visio-pictures.vsdx");
    let (x, y) = center(the_box(&mut s, RED, 0, "k0274-t16"));
    s.finger_tap((x, y));
    s.finger_drag((x, y), (x + 60., y + 40.), 400);
    s.settle();
    assert_editable(&mut s, "T16");
    let saved = parts(&s.save_as("k0274-t16.vsdx"));
    let a = shape_cells(&saved, 1, 3).unwrap();
    assert!(a["PinX"] > 2.2 && a["PinY"] < 7.8, "T16: moved right and down: {a:?}");
}

/// T17 (R11): a read-only file is not changed by a drag or Delete.
fn t17_read_only() {
    let mut s = open("visio-pictures.vsdx");
    s.update(|e, _, cx| {
        e.read_only = true;
        cx.notify();
    });
    s.settle();
    let before = the_box(&mut s, RED, 0, "k0274-t17-before");
    drag_a(&mut s, 60., 40., "k0274-t17-before");
    let at = center(the_box(&mut s, RED, 0, "k0274-t17-dragged"));
    s.click(at);
    s.key("delete");
    assert!(!s.with(|e, _| e.is_dirty()), "T17: not changed");
    assert_eq!(the_box(&mut s, RED, 0, "k0274-t17-after"), before, "T17: drawn where it was");
}

/// An orange picture of `w` x `h` pixels, written under target/ (the picture the tests add).
fn orange_png(w: u32, h: u32) -> PathBuf {
    let dir = repo_root().join("target/k0274");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("orange-{w}x{h}.png"));
    image::RgbImage::from_pixel(w, h, image::Rgb(ORANGE)).save(&path).expect("the picture is written");
    path
}

/// The ids of the shapes of `page` in `saved` that `was` does not have, with their `Type`.
fn new_shapes(saved: &BTreeMap<String, Vec<u8>>, was: &BTreeMap<String, Vec<u8>>, page: usize) -> Vec<(u32, String)> {
    let ids = |p: &BTreeMap<String, Vec<u8>>| -> Vec<(u32, String)> {
        let Some(bytes) = p.get(&format!("visio/pages/page{page}.xml")) else { return Vec::new() };
        let xml = String::from_utf8(bytes.clone()).unwrap();
        let doc = roxmltree::Document::parse(&xml).unwrap();
        doc.descendants().filter(|n| n.has_tag_name("Shape")).filter_map(|n| Some((n.attribute("ID")?.parse().ok()?, n.attribute("Type").unwrap_or("").to_string()))).collect()
    };
    let old: Vec<u32> = ids(was).into_iter().map(|(i, _)| i).collect();
    ids(saved).into_iter().filter(|(i, _)| !old.contains(i)).collect()
}

/// T20 (Q3 b): picture E inside the group is clicked and dragged alone: E moves (its PinX/PinY, in the group's own inches), the group and the
/// other shape in it (the cyan rectangle) stay.
fn t20_group_picture() {
    let mut s = open("visio-pictures.vsdx");
    let ppi = points_per_inch(&mut s, "k0274-t20") as f64;
    let e = the_box(&mut s, MAGENTA, 0, "k0274-t20");
    let cyan = the_box(&mut s, CYAN, 0, "k0274-t20");
    let (x, y) = center(e);
    s.drag((x, y), (x + 30., y - 20.));
    s.settle();
    assert_editable(&mut s, "T20");
    let after = the_box(&mut s, MAGENTA, 0, "k0274-t20-after");
    assert!(close((after.0 - e.0) as f64, 30., 3.) && close((after.1 - e.1) as f64, -20., 3.), "T20: E is drawn moved: {e:?} -> {after:?}");
    assert_eq!(the_box(&mut s, CYAN, 0, "k0274-t20-after"), cyan, "T20: the other shape of the group is drawn where it was");
    let saved = parts(&s.save_as("k0274-t20.vsdx"));
    let was = original();
    let pic = shape_cells(&saved, 1, 9).expect("T20: E is kept");
    assert!(close(pic["PinX"], 0.25 + 30. / ppi, 0.03) && close(pic["PinY"], 0.25 + 20. / ppi, 0.03), "T20: E's place in the group: {pic:?}");
    assert_eq!(shape_cells(&saved, 1, 8), shape_cells(&was, 1, 8), "T20: the group's own cells are the same");
    assert_eq!(shape_xml(&saved, 1, 10), shape_xml(&was, 1, 10), "T20: the cyan rectangle is the same XML");
}

/// T21 (Q2 b): 挿入 > 画像 > ファイルから… adds the chosen picture to the Visio drawing's page as a picture shape (Visio's `Foreign`), its image
/// in the file; it is drawn, selected, and can be moved at once.
fn t21_insert_picture() {
    let png = orange_png(80, 40);
    let mut s = open("visio-pictures.vsdx");
    s.menu("vsdx.picture.file");
    assert!(s.did_prompt_for_paths(), "T21: the menu asks for a file");
    s.respond_path_prompt(move |_| Some(vec![png]));
    for _ in 0..20 {
        s.wait(20);
        s.settle();
        if !boxes(&mut s, ORANGE, "k0274-t21-wait").is_empty() {
            break;
        }
    }
    let added = the_box(&mut s, ORANGE, 0, "k0274-t21");
    assert_editable(&mut s, "T21");
    // Selected: the arrow key moves it.
    s.key("right");
    s.settle();
    let saved = parts(&s.save_as("k0274-t21.vsdx"));
    let new = new_shapes(&saved, &original(), 1);
    assert_eq!(new.len(), 1, "T21: one shape is added: {new:?} (drawn at {added:?})");
    assert_eq!(new[0].1, "Foreign", "T21: a picture shape, as Visio writes one");
    let media: Vec<_> = saved.keys().filter(|k| k.starts_with("visio/media/") && !original().contains_key(*k)).collect();
    assert_eq!(media.len(), 1, "T21: its image is in the file: {media:?}");
    let ct = String::from_utf8_lossy(&saved["[Content_Types].xml"]).to_string();
    assert!(ct.contains("Extension=\"png\""), "T21: the png type is declared");
}

/// T22 (Q2 b): a picture file dropped on the page is added where it was dropped (its centre at the drop point, ±3 pt).
fn t22_drop_picture() {
    let png = orange_png(40, 40);
    let mut s = open("visio-pictures.vsdx");
    let a = the_box(&mut s, RED, 0, "k0274-t22");
    // Right of picture A, on the page, away from every shape.
    let at = (a.2 + 60., a.3 + 60.);
    s.drop_files(at, vec![png]);
    s.settle();
    let b = the_box(&mut s, ORANGE, 0, "k0274-t22-after");
    let c = center(b);
    assert!(close(c.0 as f64, at.0 as f64, 3.) && close(c.1 as f64, at.1 as f64, 3.), "T22: centred at the drop point: {b:?} vs {at:?}");
    assert_editable(&mut s, "T22");
    let saved = parts(&s.save_as("k0274-t22.vsdx"));
    assert_eq!(new_shapes(&saved, &original(), 1).len(), 1, "T22: one shape is added");
}

/// T23 (Q2 b, R5, R6): adding a picture is one step of undo; after the undo nothing is added; with the picture kept, the rest of the file is as
/// it was (the other parts the same bytes but the page, its relationships, the content types and docProps; every old shape the same XML).
fn t23_added_undo_untouched() {
    let png = orange_png(40, 40);
    let mut s = open("visio-pictures.vsdx");
    let a = the_box(&mut s, RED, 0, "k0274-t23");
    s.drop_files((a.2 + 60., a.3 + 60.), vec![png.clone()]);
    s.settle();
    s.key("cmd-z");
    s.settle();
    assert!(boxes(&mut s, ORANGE, "k0274-t23-undone").is_empty(), "T23: the undo takes it away");
    s.key("cmd-shift-z");
    s.settle();
    assert_eq!(boxes(&mut s, ORANGE, "k0274-t23-redone").len(), 1, "T23: the redo adds it again");
    let saved = parts(&s.save_as("k0274-t23.vsdx"));
    let was = original();
    for (name, bytes) in &was {
        if !["visio/pages/page1.xml", "visio/pages/_rels/page1.xml.rels", "[Content_Types].xml", "docProps/app.xml", "docProps/core.xml"].contains(&name.as_str()) {
            assert_eq!(saved.get(name), Some(bytes), "T23: {name} is the same bytes");
        }
    }
    for id in [3, 4, 5, 6, 7, 8, 9, 10] {
        assert_eq!(shape_xml(&saved, 1, id), shape_xml(&was, 1, id), "T23: shape {id} is the same XML");
    }
    assert_eq!(connects(&saved, 1), connects(&was, 1), "T23: the glue is the same");
}

/// T24 (Q2 b; the common contract of menus): the 挿入 menu of a Visio drawing is the menu bar's (the shared menus); a click outside it and Esc
/// close it; the keys (↓, →, Enter) reach 画像 > ファイルから… and run it.
fn t24_insert_menu_contract() {
    use crate::shell::chrome::{MenuEntry, MenuId};
    let mut s = open("visio-pictures.vsdx");
    let menus = s.with(|e, _| e.menu_bar_menus().menus);
    let (ix, entries) = menus.iter().enumerate().find_map(|(i, (id, v))| (*id == MenuId::Insert).then_some((i, v.clone()))).expect("T24: a Visio drawing has the 挿入 menu");
    let image = entries.iter().find_map(|x| if let MenuEntry::Submenu(sub) = x { (sub.id == "insert.image").then_some(sub.clone()) } else { None }).expect("T24: 挿入 has 画像");
    assert!(image.items.iter().any(|x| matches!(x, MenuEntry::Item(i) if i.id == "vsdx.picture.file")), "T24: 画像 has ファイルから…");
    // A click on the page closes it.
    s.update(move |e, w, cx| e.open_menu_at(ix, w, cx));
    s.settle();
    assert!(s.with(|e, _| e.open_menu.is_some()), "T24: open");
    s.click((WIDTH - 100., HEIGHT - 100.));
    s.settle();
    assert!(s.with(|e, _| e.open_menu.is_none()), "T24: a click outside closes it");
    // Esc closes it.
    s.update(move |e, w, cx| e.open_menu_at(ix, w, cx));
    s.settle();
    s.key("escape");
    s.settle();
    assert!(s.with(|e, _| e.open_menu.is_none()), "T24: Esc closes it");
    assert!(!s.with(|e, _| e.is_dirty()), "T24: closing changes nothing");
    // The keys: down to 画像, right into it, Enter on its first line (ファイルから…).
    let downs = entries.iter().take_while(|x| !matches!(x, MenuEntry::Submenu(sub) if sub.id == "insert.image")).filter(|x| matches!(x, MenuEntry::Item(i) if i.enabled()) || matches!(x, MenuEntry::Submenu(_))).count() + 1;
    s.update(move |e, w, cx| e.open_menu_at(ix, w, cx));
    s.settle();
    for _ in 0..downs {
        s.key("down");
    }
    s.key("right");
    s.key("enter");
    s.settle();
    assert!(s.did_prompt_for_paths(), "T24: ↓ → Enter runs ファイルから…");
    s.respond_path_prompt(|_| None);
}

/// The rectangle (shape 4), found by its fill: the first yellow place from the top.
fn rectangle_box(s: &mut Scenario, tag: &str) -> (f32, f32, f32, f32) {
    the_box(s, YELLOW, 0, tag)
}

/// B01 (Q1 b): a drag moves Visio's rectangle by the distance dragged (PinX/PinY in the page's inches); its size and its text stay.
fn b01_rectangle_moves() {
    let mut s = open("visio-pictures.vsdx");
    let ppi = points_per_inch(&mut s, "k0274-b01") as f64;
    let r = rectangle_box(&mut s, "k0274-b01");
    let (x, y) = center(r);
    s.drag((x, y), (x + 40., y + 40.));
    s.settle();
    assert_editable(&mut s, "B01");
    let after = rectangle_box(&mut s, "k0274-b01-after");
    assert!(close((after.0 - r.0) as f64, 40., 3.) && close((after.1 - r.1) as f64, 40., 3.), "B01: drawn moved: {r:?} -> {after:?}");
    let saved = parts(&s.save_as("k0274-b01.vsdx"));
    let c = shape_cells(&saved, 1, 4).unwrap();
    assert!(close(c["PinX"], 6.0 + 40. / ppi, 0.03) && close(c["PinY"], 8.0 - 40. / ppi, 0.03), "B01: {c:?}");
    assert!(close(c["Width"], 2.0, 1e-6) && close(c["Height"], 1.0, 1e-6), "B01: the size is the same: {c:?}");
    assert!(shape_xml(&saved, 1, 4).unwrap().contains("<Text>Box</Text>"), "B01: the text stays");
}

/// B02 (Q1 b): the south-east corner resizes the rectangle (a shape, so its proportions are free); the north-west corner stays; it is drawn
/// at the new size after saving and opening again (its outline follows the frame).
fn b02_rectangle_resize() {
    let mut s = open("visio-pictures.vsdx");
    let r = rectangle_box(&mut s, "k0274-b02");
    s.click(center(r));
    s.settle();
    s.drag((r.2, r.3), (r.2 + 40., r.3 + 20.));
    s.settle();
    assert_editable(&mut s, "B02");
    let path = s.save_as("k0274-b02.vsdx");
    let c = shape_cells(&parts(&path), 1, 4).unwrap();
    assert!(c["Width"] > 2.3 && c["Height"] > 1.15, "B02: bigger: {c:?}");
    let (left, top) = (c["PinX"] - c["Width"] / 2., c["PinY"] + c["Height"] / 2.);
    assert!(close(left, 5.0, 0.02) && close(top, 8.5, 0.02), "B02: the opposite corner stays: {left} {top}");
    drop(s);
    let mut s = Scenario::open(path.to_str().unwrap());
    s.size(WIDTH, HEIGHT);
    s.settle();
    let again = rectangle_box(&mut s, "k0274-b02-reopened");
    assert!(again.2 - again.0 > r.2 - r.0 + 30. && again.3 - again.1 > r.3 - r.1 + 10., "B02: drawn at the new size when opened again: {r:?} -> {again:?}");
}

/// B03 (Q1 b, Q4 a): Delete removes the rectangle; the line glued to it stays, unglued at that end.
fn b03_rectangle_delete() {
    let mut s = open("visio-pictures.vsdx");
    let at = center(rectangle_box(&mut s, "k0274-b03"));
    s.click(at);
    s.key("delete");
    assert_editable(&mut s, "B03");
    assert!(boxes(&mut s, YELLOW, "k0274-b03-after").is_empty(), "B03: the rectangle is not drawn");
    let saved = parts(&s.save_as("k0274-b03.vsdx"));
    assert!(shape_cells(&saved, 1, 4).is_none(), "B03: the rectangle is gone");
    assert!(shape_cells(&saved, 1, 7).is_some(), "B03: the line stays");
    assert!(!connects(&saved, 1).iter().any(|(_, _, to)| to == "4"), "B03: no glue to the deleted rectangle");
    assert!(connects(&saved, 1).iter().any(|(_, _, to)| to == "3"), "B03: the glue to picture A stays");
}

/// B04 (Q1 b, Q4 a): moving the rectangle moves the end of the line glued to it; the end at picture A stays.
fn b04_glued_line_follows_shape() {
    let mut s = open("visio-pictures.vsdx");
    let ppi = points_per_inch(&mut s, "k0274-b04") as f64;
    let (x, y) = center(rectangle_box(&mut s, "k0274-b04"));
    s.drag((x, y), (x, y + 60.));
    s.settle();
    let saved = parts(&s.save_as("k0274-b04.vsdx"));
    let c = shape_cells(&saved, 1, 7).unwrap();
    assert!(close(c["EndY"], 8.0 - 60. / ppi, 0.05), "B04: the end at the rectangle moved with it: {c:?}");
    assert!(close(c["BeginX"], 3.0, 1e-3) && close(c["BeginY"], 8.0, 1e-3), "B04: the end at A stays: {c:?}");
}

/// B05 (Q1 b): a drag on the group's own shape (the cyan rectangle in it; Visio selects the group first) moves the whole group: its PinX/PinY
/// change, the shapes in it keep their places in the group.
fn b05_group_moves() {
    let mut s = open("visio-pictures.vsdx");
    let ppi = points_per_inch(&mut s, "k0274-b05") as f64;
    let (x, y) = center(the_box(&mut s, CYAN, 0, "k0274-b05"));
    s.drag((x, y), (x + 50., y));
    s.settle();
    assert_editable(&mut s, "B05");
    let saved = parts(&s.save_as("k0274-b05.vsdx"));
    let was = original();
    let g = shape_cells(&saved, 1, 8).unwrap();
    assert!(close(g["PinX"], 6.0 + 50. / ppi, 0.03) && close(g["PinY"], 1.5, 0.03), "B05: the group moved: {g:?}");
    for id in [9, 10] {
        assert_eq!(shape_xml(&saved, 1, id), shape_xml(&was, 1, id), "B05: shape {id} keeps its place in the group");
    }
}

/// B06 (Q1 b, R5): a move and a resize of the rectangle are undone one step each, redone, and undoing all gives the drawing as it was.
fn b06_shapes_undo_redo() {
    let mut s = open("visio-pictures.vsdx");
    let r = rectangle_box(&mut s, "k0274-b06");
    let (x, y) = center(r);
    s.drag((x, y), (x + 40., y));
    s.settle();
    let moved = rectangle_box(&mut s, "k0274-b06-moved");
    s.click(center(moved));
    s.drag((moved.2, moved.3), (moved.2 + 30., moved.3 + 30.));
    s.settle();
    let resized = rectangle_box(&mut s, "k0274-b06-resized");
    s.key("cmd-z");
    assert_eq!(rectangle_box(&mut s, "k0274-b06-undo1"), moved, "B06: undo 1 takes back the resize");
    s.key("cmd-shift-z");
    assert_eq!(rectangle_box(&mut s, "k0274-b06-redo"), resized, "B06: redo resizes again");
    s.key("cmd-z");
    s.key("cmd-z");
    assert_eq!(rectangle_box(&mut s, "k0274-b06-undo-all"), r, "B06: all undone: where it was");
    let saved = parts(&s.save_as("k0274-b06.vsdx"));
    for id in [3, 4, 7] {
        assert_eq!(shape_cells(&saved, 1, id), shape_cells(&original(), 1, id), "B06: shape {id} as it was");
    }
}

/// B07 (Q1 b, R6): moving the rectangle changes the rectangle and the line glued to it only; the other parts are the same bytes, the other
/// shapes the same XML, the glue the same.
fn b07_shapes_untouched() {
    let mut s = open("visio-pictures.vsdx");
    let (x, y) = center(rectangle_box(&mut s, "k0274-b07"));
    s.drag((x, y), (x + 40., y + 40.));
    s.settle();
    let saved = parts(&s.save_as("k0274-b07.vsdx"));
    let was = original();
    for (name, bytes) in &was {
        if name != "visio/pages/page1.xml" && name != "docProps/app.xml" && name != "docProps/core.xml" {
            assert_eq!(saved.get(name), Some(bytes), "B07: {name} is the same bytes");
        }
    }
    for id in [3, 5, 6, 8, 9, 10] {
        assert_eq!(shape_xml(&saved, 1, id), shape_xml(&was, 1, id), "B07: shape {id} is the same XML");
    }
    assert_eq!(connects(&saved, 1), connects(&was, 1), "B07: the glue is the same");
}

/// B08 (Q1 b; replaces T14 in part B): a drawing Visio made without pictures opens as an editable drawing, and its rectangle moves.
fn b08_no_pictures_editable() {
    let mut s = open("visio-no-pictures.vsdx");
    assert_ne!(s.with(|e, _| e.format.kind()), Kind::Pdf, "B08: not a preview");
    let (x, y) = center(rectangle_box(&mut s, "k0274-b08"));
    s.drag((x, y), (x + 40., y));
    s.settle();
    assert_editable(&mut s, "B08");
    let saved = parts(&s.save_as("k0274-b08.vsdx"));
    assert!(shape_cells(&saved, 1, 4).unwrap()["PinX"] > 6.2, "B08: the rectangle moved");
}
