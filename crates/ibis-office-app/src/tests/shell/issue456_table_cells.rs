// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #456: a heading or a cell of the shared table (`DataTable::virtualized`) is one line; what does not fit is cut, and a tooltip shows all of it (tasks/doc/test-design/issue-456.md).
//! Read from what the window painted: the glyphs whose clip is the box of the cell.
use gpui_kit::*;
use ibis_doc_model::solver::Rel;
use ibis_formats::Kind;

use super::menu_every_item_scenarios::{bar_rows, handler_of};
use crate::shell::chrome::{FORCED_SIDEBAR, SidebarPanel};
use crate::shell::dialog::DialogMode;
use crate::shell::editor::BaseEditor;
use crate::shell::i18n::{Language, text};
use crate::shell::scenario::{Scenario, button_probe as buttons, row_probe};
use crate::xlsx::ext::*;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue456_t01_headings_and_cells_are_one_line", one_line as fn()),
        ("shell::issue456_t02_the_solvers_headings_in_every_language", solver_headings),
        ("shell::issue456_t03_the_relation_is_not_headed_by_the_title", relation_words),
        ("shell::issue456_t04_every_table_of_the_menus_docx", every_table_docx),
        ("shell::issue456_t04_every_table_of_the_menus_xlsx", every_table_xlsx),
        ("shell::issue456_t04_every_table_of_the_menus_pptx", every_table_pptx),
        ("shell::issue456_t04_every_table_of_the_menus_shell", every_table_shell),
        ("shell::issue456_t05_a_wider_column_shows_all_and_has_no_tooltip", wider_column),
        ("shell::issue456_t06_a_table_that_grows_still_wraps", grows),
        ("shell::issue456_t08_a_table_with_room_widens_its_columns_to_the_headings", room_for_headings),
        ("shell::issue456_t09_a_table_with_a_new_state_each_frame_stops_drawing", new_state_each_frame),
        ("shell::issue456_t10_two_tables_of_one_state_stop_drawing", two_of_one_state),
        ("shell::issue456_t11_the_pivot_fields_stop_drawing", pivot_fields),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

type Glyph = (FontId, GlyphId);

#[derive(Clone)]
struct Painted {
    glyph: Glyph,
    at: (f32, f32),
    size: f32,
    clip: Bounds<Pixels>,
}

fn painted(s: &mut Scenario) -> Vec<Painted> {
    s.update(|_, window, _| {
        window.record_paints();
        window.refresh();
    });
    let records = s.update_without_settle(|_, window, _| window.take_recorded_paints().unwrap_or_default());
    records
        .into_iter()
        .filter_map(|r| match r {
            PaintRecord::Glyph { origin, font_id, glyph_id, font_size, clip, .. } => Some(Painted { glyph: (font_id, glyph_id), at: (f32::from(origin.x), f32::from(origin.y)), size: f32::from(font_size), clip }),
            _ => None,
        })
        .collect()
}

/// The glyphs painted inside the box of one cell (its clip is the box, or a part of it).
fn of_cell(all: &[Painted], cell: Bounds<Pixels>) -> Vec<Painted> {
    let near = px(1.);
    let inside = |b: &Bounds<Pixels>| b.left() >= cell.left() - near && b.right() <= cell.right() + near && b.top() >= cell.top() - near && b.bottom() <= cell.bottom() + near;
    all.iter().filter(|p| inside(&p.clip) && p.at.0 >= f32::from(cell.left()) - 2. && p.at.0 <= f32::from(cell.right()) + 400.).cloned().collect()
}

/// The glyphs `words` is drawn with in the font of `like`.
fn glyphs_of(s: &mut Scenario, like: FontId, size: f32, words: &str) -> Vec<Glyph> {
    let words = words.to_string();
    s.update_without_settle(move |_, window, cx| {
        let shape = |font: Font| {
            let run = TextRun { len: words.len(), font, color: Hsla::default(), background_color: None, underline: None, strikethrough: None };
            let line = window.text_system().layout_line(&words, px(size), &[run], None);
            line.runs.iter().flat_map(|r| r.glyphs.iter().map(move |g| (r.font_id, g.id))).collect::<Vec<Glyph>>()
        };
        if let Some(font) = cx.text_system().get_font_for_id(like) {
            return shape(font);
        }
        // A font the app's text system has lost the name of (it forgets them when fonts are added, as an earlier scenario's language does) while the
        // platform keeps its number: the chrome's fonts, in the weights the tables use, until one is drawn in `like`.
        use gpui_kit::component::ActiveTheme as _;
        let window_font = window.text_style().font();
        let theme_font = Font { family: cx.theme().font_family.clone(), ..window_font.clone() };
        [window_font, theme_font]
            .into_iter()
            .flat_map(|base| [FontWeight::NORMAL, FontWeight::MEDIUM, FontWeight::SEMIBOLD, FontWeight::BOLD].map(|weight| Font { weight, ..base.clone() }))
            .map(shape)
            .find(|glyphs| glyphs.first().is_some_and(|g| g.0 == like))
            .unwrap_or_default()
    })
}

fn has(all: &[Painted], wanted: &[Glyph]) -> bool {
    !wanted.is_empty() && all.windows(wanted.len()).any(|w| w.iter().map(|p| p.glyph).eq(wanted.iter().copied()))
}

/// The same glyphs in another face of the font: a heading drawn in its medium weight, its tooltip in the regular one. Where the weights are separate faces
/// (Windows) their font ids differ, and the glyphs are the same numbers of the one family.
fn has_in_any_face(all: &[Painted], wanted: &[Glyph]) -> bool {
    !wanted.is_empty() && all.windows(wanted.len()).any(|w| w.iter().map(|p| p.glyph.1).eq(wanted.iter().map(|g| g.1)))
}

/// What is wrong with a cell's lines: more than one, or one that the box cuts above or below.
fn lines_wrong(name: &str, glyphs: &[Painted], cell: Bounds<Pixels>) -> Option<String> {
    let mut lines: Vec<f32> = Vec::new();
    for g in glyphs {
        if !lines.iter().any(|y| (y - g.at.1).abs() < g.size * 0.5) {
            lines.push(g.at.1);
        }
    }
    if lines.len() > 1 {
        return Some(format!("{name}: {} lines in a cell {:.0} high", lines.len(), f32::from(cell.size.height)));
    }
    let (y, size) = (lines.first()?, glyphs[0].size);
    (y - size * 0.6 < f32::from(cell.top()) || *y > f32::from(cell.bottom())).then(|| format!("{name}: the line is cut above or below"))
}

fn centre(b: Bounds<Pixels>) -> (f32, f32) {
    (f32::from(b.center().x), f32::from(b.center().y))
}

/// Away from the table, and long enough for a tooltip to go.
fn leave(s: &mut Scenario) {
    s.hover((2., 2.));
    s.wait(1000);
}

/// The tables' boxes of the last frame: the headings and the cells of the first two rows.
fn cells() -> Vec<(String, Bounds<Pixels>)> {
    let wanted = |id: &String| id.contains("-head-") || (id.contains("-cell-") && (id.ends_with("-0") || id.ends_with("-1")));
    buttons::all().into_iter().filter(wanted).filter_map(|id| buttons::bounds(&id).map(|b| (id, b))).filter(|(_, b)| b.size.width > px(12.) && b.size.height > px(0.)).collect()
}

/// The glyphs of the line when not all of it is shown: it ends in an ellipsis, or runs past the box.
fn cut_line(s: &mut Scenario, glyphs: &[Painted], cell: Bounds<Pixels>) -> Option<Vec<Glyph>> {
    let last = glyphs.last()?;
    let dots = glyphs_of(s, last.glyph.0, last.size, "…");
    if dots.last() == Some(&last.glyph) {
        return Some(glyphs[..glyphs.len() - 1].iter().map(|g| g.glyph).collect());
    }
    let right = f32::from(cell.right());
    (last.at.0 > right).then(|| glyphs.iter().filter(|g| g.at.0 + g.size * 0.5 < right).map(|g| g.glyph).collect())
}

/// A cell whose line is cut has a tooltip with the line and more.
fn tooltip_wrong(s: &mut Scenario, name: &str, cell: Bounds<Pixels>, shown: &[Glyph]) -> Option<String> {
    leave(s);
    let before = painted(s).len();
    s.hover(centre(cell));
    s.wait(1000);
    let after = painted(s);
    let outside: Vec<Painted> = after.iter().filter(|p| p.clip.size.width > cell.size.width + px(2.)).cloned().collect();
    let told = if shown.len() < 2 { after.len() > before } else { has(&outside, shown) || has_in_any_face(&outside, shown) };
    leave(s);
    // What was drawn, to tell a tooltip that is not there from one in another font.
    let fonts: std::collections::BTreeSet<String> = outside.iter().map(|p| format!("{:?}", p.glyph.0)).collect();
    (!told).then(|| format!("{name}: cut, and no tooltip with all of it ({} glyphs before the hover, {} after, {} outside the cell in {fonts:?}; the cell's in {:?})", before, after.len(), outside.len(), shown.first().map(|g| g.0)))
}

const LONG: &str = "Referencia de la celda con una etiqueta larga";

fn test_panel(_: &mut BaseEditor, _: &mut Window, cx: &mut Context<BaseEditor>) -> Option<SidebarPanel> {
    use crate::shell::chrome::data_table::DataTable;
    use crate::shell::chrome::virtual_table::{TableColumn, TableRow, TableState};
    thread_local!(static STATE: TableState = TableState::default());
    let columns = || vec![TableColumn::fixed("fixed", 70.), TableColumn::resizable("drag", 40., 80., 160.), TableColumn::flex("flex"), TableColumn::fixed("short", 50.)];
    // As the screens give them: the words alone, in a div, small.
    let row = || {
        vec![
            SharedString::from(LONG).into_any_element(),
            div().child(LONG).into_any_element(),
            div().text_xs().child(LONG).into_any_element(),
            div().child("ok").into_any_element(),
        ]
    };
    let table = DataTable::virtualized("issue456", columns(), row(), STATE.with(Clone::clone), 2, move |range, _, _| range.map(|_| TableRow::new(row())).collect(), cx);
    let body = div().size_full().flex().flex_col().child(div().flex_1().min_h_0().child(table)).into_any_element();
    Some(SidebarPanel { title: "Table".into(), body }.fill())
}

struct Forced;
impl Drop for Forced {
    fn drop(&mut self) {
        FORCED_SIDEBAR.with(|slot| slot.set(None));
    }
}

/// T01: the shared part itself, the words given as the screens give them, in each kind of column.
fn one_line() {
    let _probe = buttons::Probe::new();
    let mut s = Scenario::new_document(Kind::Workbook);
    s.size(1200., 700.);
    let _forced = Forced;
    FORCED_SIDEBAR.with(|slot| slot.set(Some((test_panel, "issue456-sidebar", DialogMode::Sidebar))));
    s.update(|e, _, cx| {
        e.sidebar_open = true;
        cx.notify();
    });
    let paint = painted(&mut s);
    s.screenshot("issue456-t01");
    let (mut wrong, mut seen) = (Vec::new(), 0);
    for (name, cell) in cells().into_iter().filter(|(n, _)| n.starts_with("issue456-")) {
        let glyphs = of_cell(&paint, cell);
        seen += usize::from(!glyphs.is_empty());
        wrong.extend(lines_wrong(&name, &glyphs, cell));
    }
    assert_eq!(seen, 12, "the cells with words: 4 columns, the heading and 2 rows");
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// The solver's dialog with one constraint, whose two sides are longer than their columns.
fn solver(language: Language) -> Scenario {
    let mut s = Scenario::new_document(Kind::Workbook);
    s.size(1200., 900.);
    crate::shell::i18n::show(language);
    s.update(|e, w, cx| {
        e.open_solver_panel(w, cx);
        let p = e.wb_mut().panels.solver.as_mut().expect("the solver's dialog");
        p.constraints = vec![("$AAA$100000:$AAB$100009".into(), Rel::Le, "$AAC$100000:$AAD$100009".into())];
        cx.notify();
    });
    s
}

struct Japanese;
impl Drop for Japanese {
    fn drop(&mut self) {
        crate::shell::i18n::show(Language::Japanese);
    }
}

/// T02: the dialog of the issue: one line in each heading, all of it in a tooltip when it is cut.
fn solver_headings() {
    let _probe = buttons::Probe::new();
    let _language = Japanese;
    let mut wrong = Vec::new();
    for language in Language::ALL {
        let mut s = solver(language);
        let paint = painted(&mut s);
        for (name, cell) in cells().into_iter().filter(|(n, _)| n.starts_with("solver-constraints-")) {
            let name = format!("{} {name}", language.code());
            let glyphs = of_cell(&paint, cell);
            if let Some(w) = lines_wrong(&name, &glyphs, cell) {
                wrong.push(w);
            } else if let Some(shown) = cut_line(&mut s, &glyphs, cell) {
                wrong.extend(tooltip_wrong(&mut s, &name, cell, &shown));
            }
        }
    }
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
}

/// T03: the column and the field of the relation (`<=`, `=`, `int`...) do not have the words of the title above the table.
fn relation_words() {
    let _probe = buttons::Probe::new();
    let _language = Japanese;
    let mut wrong = Vec::new();
    for language in [Language::English, Language::German, Language::Spanish, Language::Polish] {
        let mut s = solver(language);
        let title = text("xlsx.solver.constraints");
        let paint = painted(&mut s);
        let cell = buttons::bounds("solver-constraints-head-rel").expect("the heading of the relation");
        let glyphs = of_cell(&paint, cell);
        if let Some(first) = glyphs.first() {
            let whole = glyphs_of(&mut s, first.glyph.0, first.size, &title);
            let same = glyphs.iter().zip(&whole).take_while(|(a, b)| a.glyph == **b).count();
            if same >= 3 {
                wrong.push(format!("{}: the heading is the title's words", language.code()));
            }
        }
        row_probe::start();
        buttons::click(&mut s, "solver-add");
        s.settle();
        let labels: Vec<String> = row_probe::rows().into_iter().map(|r| r.label).collect();
        row_probe::stop();
        assert!(labels.len() >= 3, "the rows of the editor: {labels:?}");
        if labels.iter().any(|l| *l == *title) {
            wrong.push(format!("{}: the label of the relation's field is the title's words", language.code()));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// T04: every table that an item of the menus opens, in German (long words): one line, and a tooltip where it is cut.
const DOCX: &str = "test/editing/docx-report.docx";
const XLSX: &str = "test/editing/xlsx-sales.xlsx";
const PPTX: &str = "test/editing/pptx-plan.pptx";

/// Whether a menu item belongs to one of the three screens (its id begins with its name) or to all of them (the shared items).
fn screen_of(id: &str) -> Option<&'static str> {
    ["docx.", "xlsx.", "pptx."].into_iter().find(|p| id.starts_with(p))
}

/// T04, in four parts of under five minutes each (it took 290 s as one on a Mac, more than 900 s on Windows): the items of each screen in its file,
/// and the shared items (the side panes, help, …) in all three files. Together they look at every item of the three files' menus, as the one test did,
/// and each part names the tables it must see: the 13 tables of the one test (2026-12-16) between them.
fn every_table_docx() {
    every_table(&[DOCX], |id| screen_of(id) == Some("docx."), &["theme-palette-table"]);
}
fn every_table_xlsx() {
    every_table(&[XLSX], |id| screen_of(id) == Some("xlsx."), &["dedupe-columns", "names-table", "solver-constraints", "sort-levels-table", "subtotal-columns-table", "theme-palette-table"]);
}
fn every_table_pptx() {
    every_table(&[PPTX], |id| screen_of(id) == Some("pptx."), &["theme-palette-table"]);
}
fn every_table_shell() {
    every_table(&[DOCX, XLSX, PPTX], |id| screen_of(id).is_none(), &["docx-selection-floating", "docx-selection-inline", "docx-tabs-table", "font-setup-table", "names-table", "pptx-selection-table", "sheet-selection-table", "watch-cells"]);
}

fn every_table(files: &[&str], pick: fn(&str) -> bool, must: &[&str]) {
    let _probe = buttons::Probe::new();
    let _language = Japanese;
    let (mut wrong, mut tables) = (Vec::new(), std::collections::BTreeSet::new());
    for &file in files {
        let open = || {
            let mut s = Scenario::open(file);
            crate::shell::i18n::show(Language::German);
            s.size(1280., 800.);
            s
        };
        let mut s = open();
        let mut seen = std::collections::HashSet::new();
        let ids: Vec<&'static str> = bar_rows(&mut s).iter().filter(|r| r.enabled && r.has_handler && r.id != "help.update-log" && pick(r.id) && seen.insert(r.id)).map(|r| r.id).collect();
        for id in ids {
            let Some(handler) = handler_of(&mut s, id) else { continue };
            crate::shell::external::take_launched();
            buttons::clear();
            s.update(|e, w, cx| handler(e, w, cx));
            if s.window_count() == 1 && cells().iter().any(|(n, _)| n.contains("-head-")) {
                buttons::clear();
                let paint = painted(&mut s);
                for (name, cell) in cells() {
                    let table = name.split("-head-").next().and_then(|n| n.split("-cell-").next()).unwrap_or_default().to_string();
                    if tables.insert(table.clone()) {
                        eprintln!("{file}: {id} shows {table}");
                    }
                    let name = format!("{id}: {name}");
                    let glyphs = of_cell(&paint, cell);
                    if let Some(w) = lines_wrong(&name, &glyphs, cell) {
                        wrong.push(w);
                    } else if let Some(shown) = cut_line(&mut s, &glyphs, cell) {
                        wrong.extend(tooltip_wrong(&mut s, &name, cell, &shown));
                    }
                }
            }
            if s.window_count() == 1 {
                for _ in 0..3 {
                    s.key("escape");
                }
            }
            // The next item is looked at from the file as it was.
            if s.window_count() != 1 || s.with(|e, _| e.open_dialog_primary().is_some() || e.is_dirty() || e.sidebar_open) {
                drop(s);
                s = open();
            }
        }
    }
    eprintln!("the tables looked at ({}): {tables:?}", tables.len());
    let missing: Vec<&&str> = must.iter().filter(|t| !tables.contains(**t)).collect();
    assert!(missing.is_empty(), "tables not looked at: {missing:?} (looked at {tables:?})");
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
}

/// T05: the column dragged wide enough shows all of the heading and has no tooltip; the row does not change its height.
fn wider_column() {
    let _probe = buttons::Probe::new();
    let _language = Japanese;
    let mut s = solver(Language::Spanish);
    let head = |_: &mut Scenario| buttons::bounds("solver-constraints-head-lhs").expect("the first heading");
    let words = text("xlsx.solver.cell-reference");
    let before = head(&mut s);
    let y = f32::from(before.center().y);
    s.drag((f32::from(before.right()) - 3., y), (f32::from(before.right()) + 147., y));
    let after = head(&mut s);
    assert!(after.size.width > before.size.width + px(100.), "dragged wider: {before:?} {after:?}");
    assert_eq!(after.size.height, before.size.height);
    let paint = painted(&mut s);
    let glyphs = of_cell(&paint, after);
    assert_eq!(lines_wrong("the first heading", &glyphs, after), None);
    let first = glyphs.first().expect("words");
    let whole = glyphs_of(&mut s, first.glyph.0, first.size, &words);
    assert!(has(&glyphs, &whole), "all the words are shown");
    leave(&mut s);
    let still = painted(&mut s).len();
    s.hover(centre(after));
    s.wait(1000);
    assert_eq!(painted(&mut s).len(), still, "no tooltip over a heading shown whole");
}

/// T06: a table that says its rows grow (`auto_height`) goes on wrapping: the words of the file types in the settings.
fn grows() {
    use crate::shell::chrome::data_table::DataTable;
    use crate::shell::chrome::virtual_table::{TableColumn, TableRow, TableState};
    fn panel(_: &mut BaseEditor, _: &mut Window, cx: &mut Context<BaseEditor>) -> Option<SidebarPanel> {
        let row = || vec![div().child(LONG).into_any_element()];
        let table = DataTable::virtualized("issue456-grows", vec![TableColumn::fixed("a", 90.)], row(), TableState::default(), 1, move |range, _, _| range.map(|_| TableRow::new(row())).collect(), cx).auto_height();
        Some(SidebarPanel { title: "Table".into(), body: div().size_full().child(table).into_any_element() })
    }
    let _probe = buttons::Probe::new();
    let mut s = Scenario::new_document(Kind::Workbook);
    s.size(1200., 700.);
    let _forced = Forced;
    FORCED_SIDEBAR.with(|slot| slot.set(Some((panel, "issue456-sidebar", DialogMode::Sidebar))));
    s.update(|e, _, cx| {
        e.sidebar_open = true;
        cx.notify();
    });
    for part in ["issue456-grows-head-a", "issue456-grows-cell-a-0"] {
        let b = buttons::bounds(part).unwrap_or_else(|| panic!("{part}"));
        assert!(b.size.height > px(50.), "{part} is as high as its lines: {b:?}");
    }
}

/// T08 (Windows 2026-12-17: the solver's "cell reference" ended in "…" in Spanish and Polish with room to the right of the table): a table with room
/// to spare widens a column to its heading, from the heading's shaped text (no width per language), in every language; the table keeps its width.
fn room_for_headings() {
    let _probe = buttons::Probe::new();
    let _language = Japanese;
    let mut wrong = Vec::new();
    for language in Language::ALL {
        let mut s = solver(language);
        let paint = painted(&mut s);
        let heads: Vec<_> = cells().into_iter().filter(|(n, _)| n.starts_with("solver-constraints-head-")).collect();
        let (first, last) = (heads.iter().map(|(_, b)| f32::from(b.left())).fold(f32::MAX, f32::min), heads.iter().map(|(_, b)| f32::from(b.right())).fold(0., f32::max));
        for (name, cell) in &heads {
            let glyphs = of_cell(&paint, *cell);
            if cut_line(&mut s, &glyphs, *cell).is_some() {
                wrong.push(format!("{} {name}: cut in a {:.0} px column of a table {:.0} px wide", language.code(), f32::from(cell.size.width), last - first));
            }
        }
        drop(s);
    }
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
}

// ----- T09 to T11: a table asks for another frame only while its columns change (2026-12-17: the app drew without end) -----

std::thread_local! {
    /// How often the panel of T09 and T10 was made since the last `settled`.
    static MADE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The kept state of T10, and how wide its two tables are.
    static KEPT: std::cell::RefCell<Option<crate::shell::chrome::virtual_table::TableState>> = const { std::cell::RefCell::new(None) };
}

/// The most frames one change may take: the first, the one after the width is measured, the one after the texts are known to be cut, and as many again for what moves with them.
const MOST_FRAMES: usize = 8;

fn one_more_frame() {
    let made = MADE.get() + 1;
    MADE.set(made);
    assert!(made <= 60, "the table is drawn without end");
}

/// A table whose last heading is wider than its column, `width` px wide.
fn headed_table(state: crate::shell::chrome::virtual_table::TableState, width: f32, cx: &mut Context<BaseEditor>) -> AnyElement {
    use crate::shell::chrome::data_table::DataTable;
    use crate::shell::chrome::virtual_table::{TableCell, TableColumn, TableRow};
    let held = state.clone(); // as a screen does that scrolls or reads the state in what it gives the table
    let columns = vec![TableColumn::flex("name"), TableColumn::fixed("area", 40.)];
    let header = vec![TableCell::text("Name"), TableCell::text("Placed in the area")];
    let table = DataTable::virtualized("issue456-frames", columns, header, state, 3, move |range, _, _| {
        let _ = held.scrolled();
        range.map(|n| TableRow::new(vec![TableCell::text(format!("{LONG} {n}")), TableCell::text("Values of it")])).collect()
    }, cx);
    div().w(px(width)).h(px(200.)).flex_none().child(table).into_any_element()
}

/// The window with `panel` in its right pane; how many frames it took until nothing asked for another.
fn frames_of(s: &mut Scenario, panel: fn(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>) -> Option<SidebarPanel>) -> usize {
    MADE.set(0);
    FORCED_SIDEBAR.with(|slot| slot.set(Some((panel, "issue456-frames-pane", DialogMode::Sidebar))));
    s.update(|e, _, cx| {
        e.sidebar_open = true;
        cx.notify();
    });
    MADE.get()
}

/// T09: a screen that makes its `TableState` anew for each frame, and holds a clone of it.
fn new_state_each_frame() {
    fn panel(_: &mut BaseEditor, _: &mut Window, cx: &mut Context<BaseEditor>) -> Option<SidebarPanel> {
        one_more_frame();
        Some(SidebarPanel { title: "Table".into(), body: headed_table(Default::default(), 260., cx) })
    }
    let _probe = buttons::Probe::new();
    let mut s = Scenario::new_document(Kind::Workbook);
    s.size(1200., 700.);
    let _forced = Forced;
    let frames = frames_of(&mut s, panel);
    assert!((2..=MOST_FRAMES).contains(&frames), "{frames} frames");
    let area = buttons::bounds("issue456-frames-head-area").expect("the heading");
    assert!(area.size.width > px(60.), "the column grew to its heading in the width that was measured: {area:?}");
    // A frame that something else asked for measures nothing new: as many frames as for a pane with no table.
    fn plain(_: &mut BaseEditor, _: &mut Window, _: &mut Context<BaseEditor>) -> Option<SidebarPanel> {
        one_more_frame();
        Some(SidebarPanel { title: "Table".into(), body: div().into_any_element() })
    }
    let frames_of_a_notice = |s: &mut Scenario| {
        MADE.set(0);
        s.update(|_, _, cx| cx.notify());
        MADE.get()
    };
    let with_table = frames_of_a_notice(&mut s);
    frames_of(&mut s, plain);
    assert_eq!(with_table, frames_of_a_notice(&mut s), "the frames of one notice, with the table and without");
}

/// T10: two tables of one id and one state, of two widths, in one window (a pane and a dialog over it), in one parent and in two.
fn two_of_one_state() {
    fn kept() -> crate::shell::chrome::virtual_table::TableState {
        KEPT.with(|k| k.borrow_mut().get_or_insert_with(Default::default).clone())
    }
    fn one_parent(_: &mut BaseEditor, _: &mut Window, cx: &mut Context<BaseEditor>) -> Option<SidebarPanel> {
        one_more_frame();
        let (a, b) = (headed_table(kept(), 120., cx), headed_table(kept(), 260., cx));
        Some(SidebarPanel { title: "Table".into(), body: div().child(a).child(b).into_any_element() })
    }
    fn two_parents(_: &mut BaseEditor, _: &mut Window, cx: &mut Context<BaseEditor>) -> Option<SidebarPanel> {
        one_more_frame();
        let (a, b) = (headed_table(kept(), 120., cx), headed_table(kept(), 260., cx));
        Some(SidebarPanel { title: "Table".into(), body: div().child(div().id("narrow").child(a)).child(div().id("wide").child(b)).into_any_element() })
    }
    let mut s = Scenario::new_document(Kind::Workbook);
    s.size(1200., 700.);
    let _forced = Forced;
    for (what, panel) in [("two parents", two_parents as fn(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>) -> Option<SidebarPanel>), ("one parent", one_parent)] {
        KEPT.with(|k| *k.borrow_mut() = None);
        let frames = frames_of(&mut s, panel);
        assert!(frames <= MOST_FRAMES, "{what}: {frames} frames");
    }
    KEPT.with(|k| *k.borrow_mut() = None);
}

/// T11: the pane of the pivot table's fields as the app opens it, and the same pane drawn a second time beside itself (how it was found: `all_dialog_apply_buttons`).
fn pivot_fields() {
    fn again(e: &mut BaseEditor, _: &mut Window, cx: &mut Context<BaseEditor>) -> Option<SidebarPanel> {
        one_more_frame();
        e.pivot_panel(cx)
    }
    let mut s = Scenario::open("test/editing/xlsx-slicers-excel.xlsx");
    s.size(1200., 720.);
    let cell = s.with(|e, _| {
        let (_, sh) = e.current_sheet().unwrap();
        (sh.pivots[0].location.first_column, sh.pivots[0].location.first_row + 1)
    });
    let at = s.with(move |e, _| e.cell_center(cell.0, cell.1)).unwrap();
    s.click((f32::from(at.x), f32::from(at.y)));
    s.update(|e, w, cx| e.open_pivot_fields(w, cx));
    let _forced = Forced;
    for mode in [DialogMode::Sidebar, DialogMode::Modal] {
        MADE.set(0);
        FORCED_SIDEBAR.with(|slot| slot.set(Some((again, "pivot_panel", mode))));
        s.update(|e, _, cx| {
            e.sidebar_open = true;
            cx.notify();
        });
        assert!(MADE.get() <= MOST_FRAMES, "{mode:?}: {} frames", MADE.get());
    }
}
