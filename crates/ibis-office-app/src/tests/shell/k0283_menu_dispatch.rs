// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0283 (`tasks/doc/test-design/K0283-menu-layout.md`, T50〜T56): what a press of each line of the menus reaches is the same before and after the
//! menus' layout moves to the TSV files. Not read from the source (the user, 2026-12-19: the lines and what they run were taken wrong by reading it
//! more than once): every line is pressed, as a person presses it, and what the press reached is written down.
//!
//! * The press: the menu is opened (its name in the bar clicked, or Alt + its letter), the submenus opened with ↓ and →, and the line
//!   clicked where it is drawn (`menu-item-<id>`), wheeled into its menu first when the menu is cut and the line is outside it; and again with the
//!   keys only (↓ to the line, → to a tile in a row of tiles, Enter). The ↓ are counted over the rows the menu draws (`prune_entries`, and the items
//!   with a picture in rows of tiles: `menu_tiles::group_tiles`). The coloured tabs' menus are opened by their button (`open_menu_at` for the
//!   keys), the Draw button's menu by Alt+D (the button itself opens the Ink panel), the document's right-click menu by a right click in the text.
//! * What it did: the press runs the command, and what ran is written down where it ends, not where the handler is written (the closures move
//!   with K0283, and one closure serves many lines): the document's edits with their commands (`ibis_doc_model::effect_trace`: `execute`,
//!   `amend`, `undo`, `redo`), what was asked of the system (a link or an app started: `external::may_launch`; a file asked for; where to save;
//!   quitting), and what then differs from the document as opened: the dialog (its key and title), the right pane (its panel's key), the
//!   windows, a menu still open, the probed parts drawn, the bytes a save would write (their hash), the clipboard, the status bar (the time put
//!   into documents is fixed: `clock::fix_wall_clock`). A press after which no edit ran and nothing was opened is followed by one drag over the page (the same for every line), and what the drag ran is written down (a
//!   tool the line chose, a shape to draw, the format painter, is used only by the next gesture). After a press that changed
//!   anything the document is opened again, so that every line starts from the same document.
//! * Grey lines are written down as `disabled` (not pressed); a line with no handler as `no handler`. A palette's squares (each one), its
//!   "none" and "more colours" are pressed by the mouse only (the keys go over a palette's rows, not its squares).
//!
//! The record is compared, line for line, with the golden of the main before K0283 (`k0283-dispatch-golden-<screen>.tsv`, written with
//! `IBIS_K0283_WRITE_DISPATCH_GOLDEN=1`). One line that differs fails, with the count of the lines, the presses and the differences.
use std::collections::BTreeMap;

use ibis_formats::Kind;

use crate::shell::chrome::{MenuEntry, MenuItem, Submenu};
use crate::shell::color_palette::Palette;
use crate::shell::menu_bar::BarMenu;
use crate::shell::menu_layout::TitleMenu;
use crate::shell::scenario::{button_probe as probe, repo_root, Scenario};

/// `menu_bar::DRAW_IX` (the Draw button's menu for `open_menu_at`; not public to the app's crate).
const DRAW_IX: usize = usize::MAX - 1;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    // The three editors in parts, each well under the 900 s of a scenario with others running beside it (a line that does nothing is pressed
    // again after its preparation, from the document opened again: the workbook's sparkline lines cost most): the lines are dealt to the parts in turn.
    vec![
        ("shell::k0283_t50_menu_presses_reach_the_golden_docx_1of12", || run("docx", 0, 12)),
        ("shell::k0283_t50_menu_presses_reach_the_golden_docx_2of12", || run("docx", 1, 12)),
        ("shell::k0283_t50_menu_presses_reach_the_golden_docx_3of12", || run("docx", 2, 12)),
        ("shell::k0283_t50_menu_presses_reach_the_golden_docx_4of12", || run("docx", 3, 12)),
        ("shell::k0283_t50_menu_presses_reach_the_golden_docx_5of12", || run("docx", 4, 12)),
        ("shell::k0283_t50_menu_presses_reach_the_golden_docx_6of12", || run("docx", 5, 12)),
        ("shell::k0283_t50_menu_presses_reach_the_golden_docx_7of12", || run("docx", 6, 12)),
        ("shell::k0283_t50_menu_presses_reach_the_golden_docx_8of12", || run("docx", 7, 12)),
        ("shell::k0283_t50_menu_presses_reach_the_golden_docx_9of12", || run("docx", 8, 12)),
        ("shell::k0283_t50_menu_presses_reach_the_golden_docx_10of12", || run("docx", 9, 12)),
        ("shell::k0283_t50_menu_presses_reach_the_golden_docx_11of12", || run("docx", 10, 12)),
        ("shell::k0283_t50_menu_presses_reach_the_golden_docx_12of12", || run("docx", 11, 12)),
        ("shell::k0283_t51_menu_presses_reach_the_golden_xlsx_1of24", || run("xlsx", 0, 24)),
        ("shell::k0283_t51_menu_presses_reach_the_golden_xlsx_2of24", || run("xlsx", 1, 24)),
        ("shell::k0283_t51_menu_presses_reach_the_golden_xlsx_3of24", || run("xlsx", 2, 24)),
        ("shell::k0283_t51_menu_presses_reach_the_golden_xlsx_4of24", || run("xlsx", 3, 24)),
        ("shell::k0283_t51_menu_presses_reach_the_golden_xlsx_5of24", || run("xlsx", 4, 24)),
        ("shell::k0283_t51_menu_presses_reach_the_golden_xlsx_6of24", || run("xlsx", 5, 24)),
        ("shell::k0283_t51_menu_presses_reach_the_golden_xlsx_7of24", || run("xlsx", 6, 24)),
        ("shell::k0283_t51_menu_presses_reach_the_golden_xlsx_8of24", || run("xlsx", 7, 24)),
        ("shell::k0283_t51_menu_presses_reach_the_golden_xlsx_9of24", || run("xlsx", 8, 24)),
        ("shell::k0283_t51_menu_presses_reach_the_golden_xlsx_10of24", || run("xlsx", 9, 24)),
        ("shell::k0283_t51_menu_presses_reach_the_golden_xlsx_11of24", || run("xlsx", 10, 24)),
        ("shell::k0283_t51_menu_presses_reach_the_golden_xlsx_12of24", || run("xlsx", 11, 24)),
        ("shell::k0283_t51_menu_presses_reach_the_golden_xlsx_13of24", || run("xlsx", 12, 24)),
        ("shell::k0283_t51_menu_presses_reach_the_golden_xlsx_14of24", || run("xlsx", 13, 24)),
        ("shell::k0283_t51_menu_presses_reach_the_golden_xlsx_15of24", || run("xlsx", 14, 24)),
        ("shell::k0283_t51_menu_presses_reach_the_golden_xlsx_16of24", || run("xlsx", 15, 24)),
        ("shell::k0283_t51_menu_presses_reach_the_golden_xlsx_17of24", || run("xlsx", 16, 24)),
        ("shell::k0283_t51_menu_presses_reach_the_golden_xlsx_18of24", || run("xlsx", 17, 24)),
        ("shell::k0283_t51_menu_presses_reach_the_golden_xlsx_19of24", || run("xlsx", 18, 24)),
        ("shell::k0283_t51_menu_presses_reach_the_golden_xlsx_20of24", || run("xlsx", 19, 24)),
        ("shell::k0283_t51_menu_presses_reach_the_golden_xlsx_21of24", || run("xlsx", 20, 24)),
        ("shell::k0283_t51_menu_presses_reach_the_golden_xlsx_22of24", || run("xlsx", 21, 24)),
        ("shell::k0283_t51_menu_presses_reach_the_golden_xlsx_23of24", || run("xlsx", 22, 24)),
        ("shell::k0283_t51_menu_presses_reach_the_golden_xlsx_24of24", || run("xlsx", 23, 24)),
        ("shell::k0283_t52_menu_presses_reach_the_golden_pptx_1of12", || run("pptx", 0, 12)),
        ("shell::k0283_t52_menu_presses_reach_the_golden_pptx_2of12", || run("pptx", 1, 12)),
        ("shell::k0283_t52_menu_presses_reach_the_golden_pptx_3of12", || run("pptx", 2, 12)),
        ("shell::k0283_t52_menu_presses_reach_the_golden_pptx_4of12", || run("pptx", 3, 12)),
        ("shell::k0283_t52_menu_presses_reach_the_golden_pptx_5of12", || run("pptx", 4, 12)),
        ("shell::k0283_t52_menu_presses_reach_the_golden_pptx_6of12", || run("pptx", 5, 12)),
        ("shell::k0283_t52_menu_presses_reach_the_golden_pptx_7of12", || run("pptx", 6, 12)),
        ("shell::k0283_t52_menu_presses_reach_the_golden_pptx_8of12", || run("pptx", 7, 12)),
        ("shell::k0283_t52_menu_presses_reach_the_golden_pptx_9of12", || run("pptx", 8, 12)),
        ("shell::k0283_t52_menu_presses_reach_the_golden_pptx_10of12", || run("pptx", 9, 12)),
        ("shell::k0283_t52_menu_presses_reach_the_golden_pptx_11of12", || run("pptx", 10, 12)),
        ("shell::k0283_t52_menu_presses_reach_the_golden_pptx_12of12", || run("pptx", 11, 12)),
        ("shell::k0283_t53_menu_presses_reach_the_golden_pdf", || run("pdf", 0, 1)),
        ("shell::k0283_t54_menu_presses_reach_the_golden_visio", || run("visio", 0, 1)),
        ("shell::k0283_t55_menu_presses_reach_the_golden_drawing", || run("drawing", 0, 1)),
    ]
}

/// The screens and their files (T02's, but for the presentation: a smaller one, `menu_every_item`'s; with T02's every part took over 10 minutes).
const SCREENS: [(&str, &str); 6] = [
    ("docx", "test/editing/docx-report.docx"),
    ("xlsx", "test/editing/xlsx-compatibility-v1.xlsx"),
    ("pptx", "test/editing/pptx-plan.pptx"),
    ("pdf", "test/editing/mac-office-shape.pdf"),
    ("visio", "test/editing/k0230/visio-authored-picture.vsdx"),
    ("drawing", "new-drawing"),
];

/// The golden of `screen` (`docx-1of3`: of a part).
fn golden_path(screen: &str) -> std::path::PathBuf {
    repo_root().join(format!("crates/ibis-office-app/src/tests/shell/k0283-dispatch-golden-{screen}.tsv"))
}

fn open(file: &str) -> Scenario {
    if file == "new-drawing" {
        let mut s = Scenario::start_unsettled();
        s.size_without_settle(1900., 1000.);
        s.update(|e, window, cx| e.new_file(Kind::Diagram, window, cx));
        s.settle();
        s
    } else {
        // Wide enough that no menu of the bar is folded into the ▾. Open directly at width 1900 so we avoid a 1200->1900 reflow.
        let mut s = Scenario::open_sized(file, 1900.);
        s.size_without_settle(1900., 1000.);
        s.draw_once();
        s
    }
}

/// Which menu a line is in, and how it is opened.
#[derive(Clone, Copy)]
enum Root {
    /// A menu of the bar (`open_menu_at`'s index) and what it is.
    Bar(usize, BarMenu),
    /// The title row's Draw button.
    Draw,
    /// The document's right-click menu, opened at this point.
    BodyPopup((f32, f32)),
}

impl Root {
    fn name(self) -> String {
        match self {
            Root::Bar(_, menu) => match menu {
                BarMenu::Static(id) => format!("{id:?}"),
                BarMenu::Context(ctx) => format!("ctx:{ctx:?}"),
            },
            Root::Draw => "title:Draw".into(),
            Root::BodyPopup(_) => "popup:doc-body".into(),
        }
    }
}

/// A line to press.
struct Line {
    root: Root,
    /// The submenus' words above it, `/` between.
    path: String,
    /// The item's id (a palette's square: the id its squares share, then `#` and where it is: `color.swatch#theme-2-5`).
    id: String,
    /// The probe the mouse clicks: `menu-item-<id>`, or a palette's square (`palette-theme-2-5`).
    target: String,
    /// For the keys: the ↓ presses in each level (the submenus' then the line's), as the menu counts its rows (the enabled lines, the submenus,
    /// each row of tiles).
    nav: Vec<usize>,
    /// For each submenu on the way: a line drawn in the menu it is in, and one drawn in it (their probes), to see which side it opened to.
    opens: Vec<(Option<String>, Option<String>)>,
    /// A tile: its column in its row (→ presses after the ↓).
    col: usize,
    /// What it is: `""` (a line to press), `disabled`, `no handler`, `tile`, `palette`.
    kind: &'static str,
    /// A palette's (its squares are not rows the keys go through): pressed by the mouse only.
    mouse_only: bool,
}

/// A row of a drawn menu: what `fill_menu` makes of the entries (`prune_entries`: a submenu with nothing in it goes; `menu_tiles::group_tiles`:
/// the items with a picture in rows of their columns, 2 unless the item says).
enum Row<'a> {
    Item(&'a MenuItem),
    Sub(&'a Submenu),
    Tiles(Vec<&'a MenuItem>),
    Palette(&'a Palette),
    Separator,
}

/// Whether `prune_entries` keeps a submenu with `items` (it has something other than separators, a submenu kept counting).
fn kept(items: &[MenuEntry]) -> bool {
    items.iter().any(|e| match e {
        MenuEntry::Separator => false,
        MenuEntry::Submenu(sub) => kept(&sub.items),
        _ => true,
    })
}

fn rows(entries: &[MenuEntry]) -> Vec<Row<'_>> {
    let mut out = Vec::new();
    let mut run: Vec<&MenuItem> = Vec::new();
    fn columns(item: &MenuItem) -> usize {
        if item.tile_columns == 0 { 2 } else { item.tile_columns }
    }
    fn flush<'a>(run: &mut Vec<&'a MenuItem>, out: &mut Vec<Row<'a>>) {
        if let Some(first) = run.first() {
            for row in run.chunks(columns(first)) {
                out.push(Row::Tiles(row.to_vec()));
            }
        }
        run.clear();
    }
    for entry in entries {
        match entry {
            MenuEntry::Item(item) if item.thumb.is_some() => {
                if run.first().is_some_and(|first| columns(first) != columns(item)) {
                    flush(&mut run, &mut out);
                }
                run.push(item);
            }
            // A separator between tiles is dropped (the grid is one block); not a row the keys stop at either way.
            MenuEntry::Separator if !run.is_empty() => {}
            other => {
                flush(&mut run, &mut out);
                match other {
                    MenuEntry::Item(item) => out.push(Row::Item(item)),
                    MenuEntry::Submenu(sub) if kept(&sub.items) => out.push(Row::Sub(sub)),
                    MenuEntry::Submenu(_) => {}
                    MenuEntry::Tiles(items) => out.push(Row::Tiles(items.iter().collect())),
                    MenuEntry::Palette(p) => out.push(Row::Palette(p)),
                    MenuEntry::Separator => out.push(Row::Separator),
                }
            }
        }
    }
    flush(&mut run, &mut out);
    out
}

// limit-ok: walks the menu tree the program builds in its own code (a few levels), not data of a file
/// The probe of a line drawn in a menu of `entries` (its first line or tile), to see where the menu is.
fn a_line_of(entries: &[MenuEntry]) -> Option<String> {
    rows(entries).iter().find_map(|r| match r {
        Row::Item(item) => Some(format!("menu-item-{}", item.id)),
        Row::Tiles(items) => items.first().map(|item| format!("menu-item-{}", item.id)),
        _ => None,
    })
}

fn lines(root: Root, entries: &[MenuEntry], path: &str, nav: &[usize], opens: &[(Option<String>, Option<String>)], out: &mut Vec<Line>) {
    let rows = rows(entries);
    // The rows the ↓ stop at (the popup's `is_clickable`: an enabled line, a submenu, a row of elements such as the tiles').
    let focusable = |r: &Row| match r {
        Row::Item(item) => item.enabled(),
        Row::Sub(_) | Row::Tiles(_) => true,
        _ => false,
    };
    for (i, row) in rows.iter().enumerate() {
        // The bar's menu opens with no row chosen: the first ↓ chooses the first row that can be chosen. A submenu opened by → has its first row
        // chosen, even a grey one (Review ▸ Comments starts with a grey line): the ↓ go from there over the rows that can be chosen.
        let downs = if nav.is_empty() { rows[..=i].iter().filter(|r| focusable(r)).count() } else { rows[1..=i].iter().filter(|r| focusable(r)).count() };
        let here = |extra: usize| -> Vec<usize> {
            let mut v = nav.to_vec();
            v.push(extra);
            v
        };
        let item_kind = |item: &MenuItem, tile: bool| if item.disabled { "disabled" } else if item.handler.is_none() { "no handler" } else if tile { "tile" } else { "" };
        let push = |out: &mut Vec<Line>, id: String, target: String, nav: Vec<usize>, col: usize, kind: &'static str, mouse_only: bool| {
            out.push(Line { root, path: path.to_string(), id, target, nav, opens: opens.to_vec(), col, kind, mouse_only })
        };
        match row {
            Row::Item(item) => push(out, item.id.to_string(), format!("menu-item-{}", item.id), here(downs), 0, item_kind(item, false), false),
            Row::Sub(sub) => {
                let p = if path.is_empty() { sub.label.to_string() } else { format!("{path}/{}", sub.label) };
                let mut opens = opens.to_vec();
                opens.push((a_line_of(entries), a_line_of(&sub.items)));
                lines(root, &sub.items, &p, &here(downs), &opens, out);
            }
            Row::Tiles(items) => {
                for (col, item) in items.iter().enumerate() {
                    push(out, item.id.to_string(), format!("menu-item-{}", item.id), here(downs), col, item_kind(item, true), false);
                }
            }
            // A palette: "none", the theme's squares row by row, the standard ones, "more colours" (`color_palette::fill_palette`). The squares
            // used lately are not written down (they are there only after a colour was picked).
            Row::Palette(p) => {
                if let Some(none) = &p.none {
                    push(out, none.id.to_string(), format!("menu-item-{}", none.id), here(0), 0, item_kind(none, false), true);
                }
                for (r, swatches) in p.theme.iter().enumerate() {
                    for (c, s) in swatches.iter().enumerate() {
                        push(out, format!("{}#theme-{r}-{c}", s.item.id), format!("palette-theme-{}-{c}", r.min(6)), here(0), 0, item_kind(&s.item, false), true);
                    }
                }
                for (c, s) in p.standard.iter().enumerate() {
                    push(out, format!("{}#standard-{c}", s.item.id), format!("palette-standard-{c}"), here(0), 0, item_kind(&s.item, false), true);
                }
                let more = if p.pick.is_some() { Some("color.palette.more") } else { p.more.as_ref().map(|m| m.id) };
                if let Some(more) = more {
                    push(out, more.to_string(), format!("menu-item-{more}"), here(0), 0, "", true);
                }
            }
            Row::Separator => {}
        }
    }
}

/// Every line of the screen: the bar's menus (the static ones and the coloured tabs shown when it opens), the Draw button's, and on the document
/// screen the right-click menu of the text.
fn all_lines(name: &str, s: &mut Scenario) -> Vec<Line> {
    let mut out = Vec::new();
    let bar = s.with(|e, _| e.bar_items());
    for (ix, (menu, entries)) in bar.iter().enumerate() {
        lines(Root::Bar(ix, *menu), entries, "", &[], &[], &mut out);
    }
    let draw = s.with(|e, _| e.title_menu_entries(TitleMenu::Draw));
    lines(Root::Draw, &draw, "", &[], &[], &mut out);
    if name == "docx" {
        // 300 px left of the middle (on the page): every level opens to the right. From the middle, the third level (貼り付けの既定動作) opens to
        // the left, and the keys cannot go into it: gpui-component's `select_left` opens it and then focuses the menu above
        // (`tasks/doc/reports/2026-12-19-menu-no-handler.md`).
        let at = s.with(|e, _| e.workspace_bounds.map(|b| (f32::from(b.origin.x + b.size.width / 2.) - 300., f32::from(b.origin.y + b.size.height / 3.)))).expect("the document's workspace is drawn");
        let entries = s.with(|e, _| e.doc_body_popup_entries());
        lines(Root::BodyPopup(at), &entries, "", &[], &[], &mut out);
    }
    out
}

fn menu_open(s: &mut Scenario) -> bool {
    s.with(|e, _| e.open_menu.is_some())
}

/// No menu, no pop-up left open: Esc while a menu of the bar (or its submenus) is open, one more for a right-click menu, and the mouse moved away.
/// Leaves `probe` freshly populated from the final draw so `open_root` does not need an extra frame.
fn close_all(s: &mut Scenario) {
    for _ in 0..4 {
        if !menu_open(s) {
            break;
        }
        s.key_without_settle("escape");
        s.draw_once();
    }
    s.key_without_settle("escape");
    if menu_open(s) {
        s.update(|e, _, cx| e.close_menu(cx));
    }
    s.dispatch_without_drawing(vec![gpui_kit::PlatformInput::MouseMove(gpui_kit::MouseMoveEvent {
        position: gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(0.)),
        ..Default::default()
    })]);
    probe::clear();
    s.draw_once();
}

/// Open the line's menu: by the mouse (its button clicked) or by the keys. Returns how it was opened.
/// Leaves `probe` freshly populated from the frame that drew the opened menu.
fn open_root(s: &mut Scenario, root: Root, mouse: bool) -> &'static str {
    match root {
        Root::Bar(ix, menu) => {
            if mouse && let Some(b) = probe::bounds(&format!("menu-button-{}", menu.key())) {
                let pos = gpui_kit::point(b.origin.x + b.size.width / 2., b.origin.y + b.size.height / 2.);
                probe::clear();
                s.dispatch_without_drawing(Scenario::click_events(pos));
                s.draw_once();
                return "click";
            }
            if !mouse && let BarMenu::Static(id) = menu && let Some(letter) = id.access_letter() {
                probe::clear();
                s.key_without_settle(&format!("alt-{letter}"));
                s.draw_once();
                if menu_open(s) {
                    return "alt";
                }
            }
            probe::clear();
            s.update(move |e, w, cx| e.open_menu_at(ix, w, cx));
            s.draw_once();
            "code"
        }
        // The Draw button opens the Ink panel (K0004); its menu is opened by Alt+D (`bar_keys::open_menu_by_letter`), for the mouse too.
        Root::Draw => {
            probe::clear();
            s.key_without_settle("alt-d");
            s.draw_once();
            if menu_open(s) {
                return "alt";
            }
            probe::clear();
            s.update(move |e, w, cx| e.open_menu_at(DRAW_IX, w, cx));
            s.draw_once();
            "code"
        }
        Root::BodyPopup(at) => {
            let position = gpui_kit::point(gpui_kit::px(at.0), gpui_kit::px(at.1));
            probe::clear();
            s.dispatch_without_drawing(vec![
                gpui_kit::PlatformInput::MouseMove(gpui_kit::MouseMoveEvent { position, ..Default::default() }),
                gpui_kit::PlatformInput::MouseDown(gpui_kit::MouseDownEvent { button: gpui_kit::MouseButton::Right, position, click_count: 1, ..Default::default() }),
                gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent { button: gpui_kit::MouseButton::Right, position, click_count: 1, ..Default::default() }),
            ]);
            s.draw_once();
            "right-click"
        }
    }
}

/// A hash that is the same in every run (FNV-1a).
fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

/// `text` as it is, or its start and a hash of it when it is long (a command with a whole slide or theme in it). The user's name (a revision's or
/// a comment's author) is written `<user>`, the same on every computer. The hash is of the characters sorted: a command holding a table whose
/// order is not fixed (a `HashMap` prints its entries in another order in each run) gives the same hash, and any character more, less or
/// changed still another.
fn short(text: &str) -> String {
    let name = crate::shell::user_name::user_name();
    let text = if name.is_empty() { text.to_string() } else { text.replace(&name, "<user>") };
    if text.chars().count() <= 200 {
        return text;
    }
    let mut chars: Vec<char> = text.chars().collect();
    chars.sort_unstable();
    let hash = hash(chars.into_iter().collect::<String>().as_bytes());
    // What a changed hash stands for: `IBIS_K0283_FULL_TEXTS=<file>` gets each hash and its text, and each file saved is put beside it.
    if let Some(file) = std::env::var_os("IBIS_K0283_FULL_TEXTS") {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(file).expect("the file of the full texts");
        writeln!(file, "{hash:016x}\t{}", text.escape_debug()).expect("written");
    }
    format!("{}…#{hash:016x}", text.chars().take(140).collect::<String>())
}

/// A launch as the same text on every computer and in every run: the program by its file name (not where Office is installed), this tree as
/// `<tree>`, the user's folder as `<home>`, the print's temporary folder (a new name each time) as `print-*`.
fn portable(launch: &str) -> String {
    let mut text = launch.replace('\\', "/");
    for (path, name) in [(repo_root(), "<tree>"), (std::path::PathBuf::from(std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).unwrap_or_default()), "<home>")] {
        let path = path.to_string_lossy().replace('\\', "/");
        if !path.is_empty() {
            text = text.replace(&path, name);
        }
    }
    // The program: its file name only (`C:/Program Files/.../WINWORD.EXE` → `WINWORD.EXE`).
    if text.get(1..3) == Some(":/") && let Some(at) = text.to_ascii_lowercase().find(".exe ") && let Some(slash) = text[..at].rfind('/') {
        text = text[slash + 1..].to_string();
    }
    // print-<16 hex digits>: a new folder for each print.
    while let Some(at) = text.find("print-").filter(|&at| text[at + 6..].chars().take(16).filter(|c| c.is_ascii_hexdigit()).count() == 16) {
        text = format!("{}print-*{}", &text[..at], &text[at + 6 + 16..]);
    }
    text
}

/// What the window shows and the document holds, to see what a press changed: the dialog (its key and title), the right pane (the key of
/// its panel), the windows, whether a menu is still open, the probed parts drawn (the menus' left out: a panel, a bar, the ruler, a page
/// scrolled to), the bytes a save would write (their hash), the clipboard's text.
#[derive(Clone, PartialEq)]
struct Look {
    dialog: Option<String>,
    pane: Option<String>,
    windows: usize,
    menu: bool,
    drawn: std::collections::BTreeSet<String>,
    saved: String,
    clipboard: Option<String>,
    status: Vec<String>,
    /// The selection (UTF-16 offsets, as the input method sees it).
    selection: Option<std::ops::Range<usize>>,
    /// The lines of every menu shown ticked (`✓id`) or grey (`-id`): a setting or a mode a line turns on shows here.
    marks: std::collections::BTreeSet<String>,
    /// The user's settings (`settings.txt`).
    settings: BTreeMap<String, String>,
    /// The windows' places and sizes (and full screen), and which is active: a line that arranges or switches windows.
    layout: (Vec<(i32, i32, i32, i32, bool)>, Option<usize>),
    /// The window list's pop-up open (⌃Tab).
    switcher: bool,
    /// How many times the updates were checked (in the tests, counted and not asked of the network).
    updates: u32,
    /// A worksheet's trace arrows (how many), invalid data's circles (shown), a tab's name being edited: in no edit and no probe.
    sheet_marks: Option<(usize, bool, bool)>,
}

/// The ticked and grey lines of `entries`, into `out`.
fn marks_of(entries: &[MenuEntry], out: &mut std::collections::BTreeSet<String>) {
    for entry in entries {
        match entry {
            MenuEntry::Item(item) => {
                if item.checked {
                    out.insert(format!("✓{}", item.id));
                }
                if item.disabled {
                    out.insert(format!("-{}", item.id));
                }
            }
            MenuEntry::Tiles(items) => marks_of(&items.iter().cloned().map(MenuEntry::Item).collect::<Vec<_>>(), out),
            MenuEntry::Submenu(sub) => marks_of(&sub.items, out),
            _ => {}
        }
    }
}

/// The marks of the bar's menus, the Draw button's and the document's right-click menu.
fn marks(s: &mut Scenario) -> std::collections::BTreeSet<String> {
    let mut out = std::collections::BTreeSet::new();
    let (bar, draw, popup) = s.with(|e, _| (e.bar_items(), e.title_menu_entries(TitleMenu::Draw), e.workspace_bounds.is_some().then(|| e.doc_body_popup_entries())));
    for (_, entries) in &bar {
        marks_of(entries, &mut out);
    }
    marks_of(&draw, &mut out);
    if let Some(popup) = popup {
        marks_of(&popup, &mut out);
    }
    out
}

/// The user's settings as the file holds them (`key=value` lines).
/// Without the version that last read the list of fonts: it is written when the list has come from the network, at any time after
/// ヘルプ > セットアップ was pressed, and its value is the version of the program.
fn settings_now() -> BTreeMap<String, String> {
    let Some(dir) = ibis_office_base::settings::directory() else { return BTreeMap::new() };
    std::fs::read_to_string(dir.join("settings.txt")).unwrap_or_default().lines().filter_map(|l| l.split_once('=')).filter(|(k, _)| *k != crate::shell::font_setup::CHECKED_KEY).map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

/// The settings put back as they were (`was`): a line that changed one does not change the next line's.
fn restore_settings(was: &BTreeMap<String, String>) {
    let now = settings_now();
    for (k, v) in &now {
        match was.get(k) {
            Some(old) if old == v => {}
            Some(old) => crate::shell::settings::set(k, old),
            None => crate::shell::settings::remove(k),
        }
    }
    for (k, old) in was {
        if !now.contains_key(k) {
            crate::shell::settings::set(k, old);
        }
    }
}

fn look(s: &mut Scenario) -> Look {
    probe::clear();
    s.draw_once();
    let drawn = probe::all().into_iter().filter(|id| !id.starts_with("menu-") && !id.starts_with("submenu") && !id.starts_with("palette-")).collect();
    let pane = crate::shell::chrome::current_panel_key().map(str::to_string);
    let (dialog, sidebar, saved, clipboard, switcher, sheet_marks) = s.update(|e, _, cx| {
        use crate::xlsx::ext::*;
        let dialog = e.dialog.active.then(|| format!("{:?} {}", e.dialog.key, e.dialog.title));
        let name = e.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "new.svg".into());
        let saved = match e.bytes_named(&name) {
            Ok(b) => {
                let hash = hash(&b.bytes);
                if let Some(mut file) = std::env::var_os("IBIS_K0283_FULL_TEXTS") {
                    file.push(format!(".{hash:016x}"));
                    std::fs::write(file, &b.bytes).expect("the saved file");
                }
                format!("{hash:016x}")
            }
            Err(err) => format!("not saved ({err})"),
        };
        (dialog, e.sidebar_open, saved, cx.read_from_clipboard().and_then(|c| c.text()), e.window_switcher.is_some(), e.sheet_marks_for_test())
    });
    let windows = s.window_count();
    let menu = menu_open(s);
    let status = s.status_texts();
    let selection = s.selected_range();
    let marks = marks(s);
    let layout = s.window_layout();
    let updates = crate::shell::update::checked_now_for_test();
    Look { sheet_marks, layout, switcher, updates, selection, marks, settings: settings_now(), status, dialog, pane: if sidebar { Some(pane.unwrap_or_else(|| "open".into())) } else { None }, windows, menu, drawn, saved, clipboard }
}

/// A point in the document's page (where the right-click menu is opened), if the window has a workspace.
fn page_point(s: &mut Scenario) -> Option<(f32, f32)> {
    s.with(|e, _| e.workspace_bounds.map(|b| (f32::from(b.origin.x + b.size.width / 2.) - 300., f32::from(b.origin.y + b.size.height / 3.))))
}

/// What changed from `base` to `now`, in words.
fn changes(base: &Look, now: &Look) -> Vec<String> {
    let mut out = Vec::new();
    if now.dialog != base.dialog {
        out.push(format!("dialog {:?}", now.dialog));
    }
    if now.pane != base.pane {
        out.push(format!("pane {:?}", now.pane));
    }
    if now.windows != base.windows {
        out.push(format!("windows {}->{}", base.windows, now.windows));
    }
    if now.menu {
        out.push("a menu still open".into());
    }
    if now.drawn != base.drawn {
        let added: Vec<_> = now.drawn.difference(&base.drawn).cloned().collect();
        let gone: Vec<_> = base.drawn.difference(&now.drawn).cloned().collect();
        out.push(short(&format!("drawn +{added:?} -{gone:?}")));
    }
    if now.saved != base.saved {
        out.push(format!("saved bytes {}", now.saved));
    }
    if now.status != base.status {
        out.push(short(&format!("status {:?}", now.status)));
    }
    if now.selection != base.selection {
        out.push(format!("selection {:?}", now.selection));
    }
    if now.marks != base.marks {
        let added: Vec<_> = now.marks.difference(&base.marks).cloned().collect();
        let gone: Vec<_> = base.marks.difference(&now.marks).cloned().collect();
        out.push(short(&format!("marks +{added:?} -{gone:?}")));
    }
    if now.settings != base.settings {
        let changed: Vec<_> = now.settings.iter().filter(|(k, v)| base.settings.get(*k) != Some(*v)).map(|(k, v)| format!("{k}={v}")).collect();
        let gone: Vec<_> = base.settings.keys().filter(|k| !now.settings.contains_key(*k)).cloned().collect();
        out.push(short(&format!("settings {changed:?} -{gone:?}")));
    }
    if now.clipboard != base.clipboard {
        out.push(short(&format!("clipboard {:?}", now.clipboard)));
    }
    if now.layout != base.layout {
        out.push(format!("windows placed {:?}", now.layout));
    }
    if now.switcher != base.switcher {
        out.push(format!("window list open {}", now.switcher));
    }
    if now.sheet_marks != base.sheet_marks {
        out.push(format!("sheet marks (trace arrows, invalid circles, a tab renamed) {:?}", now.sheet_marks));
    }
    if now.updates != base.updates {
        out.push("checked for updates".into());
    }
    out
}

/// Open the chosen row's submenu as a person on the keys does: → opens a submenu that opens to the right; one that opens to the left (a menu near
/// the window's right edge, the Draw button's) is opened by ← (gpui-component's `select_right` and `select_left`). After →, a line of the submenu
/// not drawn, or drawn to the left of the menu it is in, means it opens to the left.
fn open_submenu(s: &mut Scenario, (parent, child): &(Option<String>, Option<String>)) {
    probe::clear();
    s.key_without_settle("right");
    s.draw_once();
    let Some(child) = child else { return };
    let left = match (probe::bounds(child), parent.as_ref().and_then(|p| probe::bounds(p))) {
        (None, _) => true,
        (Some(c), Some(p)) => c.origin.x < p.origin.x,
        (Some(_), None) => false,
    };
    if left {
        probe::clear();
        s.key_without_settle("left");
        s.draw_once();
    }
}

/// The cut menu `x` is in: the narrowest drawn one whose left and right hold it (`menu_bar` probes each cut menu as `menu-popup@<left>`).
fn popup_around(x: f32) -> Option<gpui_kit::Bounds<gpui_kit::Pixels>> {
    probe::all()
        .iter()
        .filter(|k| k.starts_with("menu-popup@"))
        .filter_map(|k| probe::bounds(k))
        .filter(|b| f32::from(b.origin.x) <= x && x <= f32::from(b.origin.x + b.size.width))
        .min_by(|a, b| f32::from(a.size.width).total_cmp(&f32::from(b.size.width)))
}

/// The probe `target` wheeled into the middle of the cut menu it is in, as a person scrolls a menu to a line below (or above) its end: until its
/// middle is clear of the ▲ and ▼ rows (40 px from the menu's edges), or the wheel moves it no more.
/// Assumes `probe` already holds the freshly drawn menu bounds on entry (only redraws after scrolling).
fn into_view(s: &mut Scenario, target: &str) {
    let mut last = None;
    // limit-ok: the wheel's turns for one line, at most the length of the longest menu
    for step in 0..120 {
        if step > 0 {
            probe::clear();
            s.draw_once();
        }
        let Some(b) = probe::bounds(target) else { return };
        if last == Some(b) {
            return;
        }
        let (x, y) = (f32::from(b.origin.x + b.size.width / 2.), f32::from(b.origin.y + b.size.height / 2.));
        let Some(p) = popup_around(x) else { return };
        let (top, bottom) = (f32::from(p.origin.y), f32::from(p.origin.y + p.size.height));
        let delta = if y < top + 40. { 120. } else if y > bottom - 40. { -120. } else { return };
        s.wheel((x, (top + bottom) / 2.), delta);
        last = Some(b);
    }
}

/// `key` pressed `times` times on the way to a line (a menu moves its highlight by the key at once).
fn press_keys(s: &mut Scenario, key: &str, times: usize) {
    for _ in 0..times {
        s.key_without_settle(key);
    }
}

/// Press `line` by the mouse or by the keys; what the press reached.
/// Open the line's menu and press the line (the mouse or the keys). `Err`: the line is not drawn.
fn act(s: &mut Scenario, line: &Line, mouse: bool) -> Result<String, String> {
    close_all(s);
    let opened = open_root(s, line.root, mouse);
    let (levels, last) = line.nav.split_at(line.nav.len() - 1);
    for (k, &downs) in levels.iter().enumerate() {
        if downs > 0 {
            press_keys(s, "down", downs);
            s.draw_once();
        }
        open_submenu(s, &line.opens[k]);
    }
    // What opening the menu did is not the line's.
    let _ = ibis_doc_model::effect_trace::take();
    let _ = crate::shell::external::take_launched();
    let _ = s.take_quit_requested();
    let how;
    if mouse {
        // The row brought into view by the keys where it can be (a long menu scrolls), then wheeled into its menu if it is still outside, and clicked
        // where it is drawn.
        if !line.mouse_only && last[0] > 0 {
            press_keys(s, "down", last[0]);
            probe::clear();
            s.draw_once();
        }
        into_view(s, &line.target);
        match probe::bounds(&line.target) {
            Some(b) => {
                s.click((f32::from(b.origin.x + b.size.width / 2.), f32::from(b.origin.y + b.size.height / 2.)));
                how = format!("{opened}+click");
            }
            None => {
                close_all(s);
                return Err(format!("{opened}+click"));
            }
        }
    } else {
        // ↓ to the row, → to the tile in a row of tiles, Enter.
        press_keys(s, "down", last[0]);
        press_keys(s, "right", line.col);
        s.key("enter");
        how = format!("{opened}+enter");
    }
    Ok(how)
}

fn press(s: &mut Scenario, base: &Look, line: &Line, mouse: bool) -> (String, String, bool) {
    let how = match timed(0, || act(s, line, mouse)) {
        Ok(how) => how,
        Err(how) => return (how, "not drawn".into(), false),
    };
    let read_start = ibis_office_base::clock::unix_millis();
    // What ran: the document's edits (with their commands), what was asked of the system, then what the window and the document are now.
    let mut did: Vec<String> = ibis_doc_model::effect_trace::take().iter().map(|l| short(l)).collect();
    did.extend(crate::shell::external::take_launched().into_iter().map(|l| short(&format!("launch {}", portable(&l)))));
    if s.did_prompt_for_paths() && let Some(o) = s.take_path_prompt_options() {
        did.push(short(&format!("asked for a path: files {} folders {} several {} {:?}", o.files, o.directories, o.multiple, o.filters)));
    }
    if s.take_quit_requested() {
        did.push("quit asked".into());
    }
    if !s.window_open() {
        did.push("the window closed".into());
    } else {
        let now = look(s);
        did.extend(changes(base, &now));
    }
    // No edit ran and nothing was opened: the press may have chosen a tool (a shape to draw, the format painter) that only the next gesture
    // uses, its kind shown nowhere but in what that gesture makes. One drag over the page, the same for every line, and what it ran (a drag
    // with no tool selects text: nothing).
    SPENT.with(|c| {
        let mut v = c.get();
        v[1] += ibis_office_base::clock::unix_millis().saturating_sub(read_start);
        c.set(v);
    });
    let acted = ["execute", "amend", "undo", "redo", "launch", "asked", "quit", "the window", "dialog", "windows", "pane", "window list", "checked for updates"];
    let mut dragged = false;
    if !did.iter().any(|d| acted.iter().any(|a| d.starts_with(a))) && let Some(at) = page_point(s) {
        dragged = true;
        let _ = ibis_doc_model::effect_trace::take();
        timed(2, || {
            s.drag(at, (at.0 + 160., at.1 + 90.));
        });
        let then: Vec<String> = ibis_doc_model::effect_trace::take().iter().map(|l| short(l)).collect();
        if !then.is_empty() {
            did.push(format!("then a drag: {}", then.join(" ; ")));
        }
    }
    // Anything changed: the next line starts from the document as it was opened (the window opened again, by the caller: one Scenario at a time).
    // (The drag selected text at least: always.)
    let reopen = dragged || did.iter().any(|d| d != "a menu still open");
    (how, if did.is_empty() { "nothing".into() } else { did.join(" | ") }, reopen)
}

/// Where a part's time went (milliseconds, for the summary on stderr; not in the record): the menu opened and the line pressed, what it did read
/// (the trace, the look and its comparison), the drag after, the window opened again, the preparations.
const PHASES: [&str; 5] = ["press", "read", "drag", "reopen", "prepare"];
thread_local! {
    static SPENT: std::cell::Cell<[u64; 5]> = const { std::cell::Cell::new([0; 5]) };
    /// The preparation's lines that could not be pressed (`prepare`), for the record.
    static MISSED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Time `f` into phase `i` of `PHASES`.
fn timed<T>(i: usize, f: impl FnOnce() -> T) -> T {
    let start = ibis_office_base::clock::unix_millis();
    let out = f();
    SPENT.with(|c| {
        let mut v = c.get();
        v[i] += ibis_office_base::clock::unix_millis().saturating_sub(start);
        c.set(v);
    });
    out
}

/// The recorder of what ran on, the time put into documents fixed (2026-01-02 03:04:05 UTC: the date a line inserts is the same in every run);
/// both back as they were when it goes, also when the part fails half way (the next scenarios of the same program get the real time).
struct Recording;

impl Recording {
    fn start() -> Self {
        ibis_doc_model::effect_trace::set_on(true);
        ibis_office_base::clock::fix_wall_clock(Some(1_767_323_045_000));
        Recording
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        ibis_doc_model::effect_trace::set_on(false);
        ibis_office_base::clock::fix_wall_clock(None);
    }
}

/// A step that puts the document in a state where a line that did nothing does something (`PREPS`).
#[derive(Clone, Copy, Debug)]
enum Step {
    /// Text selected: a drag over the page (where the right-click menu opens).
    Select,
    /// The selection copied (Ctrl+C): a paste has something to paste.
    Copy,
    /// Another line of the menus pressed (by its id; the keys, or the mouse for a palette's square).
    Line(&'static str),
    /// Text typed.
    Type(&'static str),
    /// A key pressed.
    Key(&'static str),
    /// Steps written out (a worksheet's cells clicked, a sparkline or a comment made): `CODE_STEPS`.
    Code(&'static str),
}

/// The state a line needs to do something (it did nothing in the document as opened): a line not listed gets the text selected and
/// copied (`DEFAULT_PREP`). Lines that do nothing even so are in the design (`tasks/doc/test-design/K0283-menu-layout.md` 7.4).
const PREPS: &[(&str, &str, &[Step])] = &[
    // Already as the line sets it: set otherwise first.
    ("docx", "docx.page.portrait", &[Step::Line("docx.page.landscape")]),
    ("docx", "docx.columns.1", &[Step::Line("docx.columns.2")]),
    ("docx", "docx.page.color.none", &[Step::Line("docx.page.color.blue#standard-8")]),
    ("docx", "docx.interaction.editing", &[Step::Line("docx.interaction.reviewing")]),
    ("docx", "docx.view.web-layout-width-standard", &[Step::Line("docx.view.web-layout-width-wide")]),
    ("docx", "docx.view.page-width", &[Step::Line("view.zoom-200")]),
    ("docx", "docx.track.display.none", &[Step::Line("docx.track.display.all")]),
    ("docx", "docx.track.display.all", &[Step::Line("docx.track.display.none")]),
    ("docx", "docx.page.margins-normal", &[Step::Line("docx.page.margins-narrow")]),
    ("docx", "docx.page.direction.horizontal", &[Step::Line("docx.page.direction.vertical")]),
    ("docx", "docx.line-numbers.none", &[Step::Line("docx.line-numbers.continuous")]),
    ("docx", "docx.page-movement.vertical", &[Step::Line("docx.page-movement.side-to-side")]),
    ("docx", "docx.page.borders.none", &[Step::Line("docx.page.borders.box-thin")]),
    ("docx", "docx.page.borders.from-page", &[Step::Line("docx.page.borders.box-thin"), Step::Line("docx.page.borders.from-text")]),
    ("docx", "docx.drop-cap.none", &[Step::Select, Step::Line("docx.drop-cap.drop")]),
    ("xlsx", "page.paper-a4", &[Step::Line("page.paper-a3")]),
    ("xlsx", "xlsx.margins-normal", &[Step::Line("xlsx.margins-wide")]),
    ("xlsx", "xlsx.orientation-portrait", &[Step::Line("xlsx.orientation-landscape")]),
    ("xlsx", "xlsx.print-scale-100", &[Step::Line("xlsx.print-scale-80")]),
    ("xlsx", "xlsx.scale-height-auto", &[Step::Line("xlsx.scale-height-1")]),
    ("xlsx", "xlsx.scale-width-auto", &[Step::Line("xlsx.scale-width-1")]),
    ("xlsx", "view.zoom-100", &[Step::Line("view.zoom-200")]),
    ("xlsx", "xlsx.normal-view", &[Step::Line("xlsx.page-break-preview")]),
    // What the line works on made first.
    ("docx", "docx.track.accept", &[Step::Line("docx.track.record"), Step::Select, Step::Type("x"), Step::Key("shift-left")]),
    ("docx", "docx.track.reject", &[Step::Line("docx.track.record"), Step::Select, Step::Type("x"), Step::Key("shift-left")]),
    ("docx", "docx.footnote.previous", &[Step::Line("docx.footnote"), Step::Key("escape"), Step::Line("docx.footnote")]),
    ("docx", "docx.notes.show", &[Step::Line("docx.footnote")]),
    ("docx", "docx.table-of-contents.update-entire-table", &[Step::Line("docx.table-of-contents")]),
    // A page break after the new table of contents: the headings move a page, its numbers are out of date.
    ("docx", "docx.table-of-contents.update-page-numbers-only", &[Step::Line("docx.table-of-contents"), Step::Key("ctrl-enter")]),
    ("docx", "docx.options.paste-default.keep-source", &[Step::Line("docx.options.paste-default.merge-format")]),
    ("docx", "docx.fields.toggle", &[Step::Line("docx.page-number.current"), Step::Key("shift-left")]),
    ("docx", "docx.fields.unlock", &[Step::Line("docx.page-number.current"), Step::Key("shift-left"), Step::Line("docx.fields.lock")]),
    ("docx", "docx.form.picture.reset", &[Step::Line("insert.picture-control")]),
    // The caret before the field (the insert leaves it after): the line works on the field at the caret.
    ("docx", "docx.form.legacy-dropdown.cycle", &[Step::Line("insert.form-dropdown"), Step::Key("home")]),
    ("docx", "docx.form.repeating.add", &[Step::Line("insert.repeating-section")]),
    ("docx", "docx.form.ungroup", &[Step::Select, Step::Line("docx.form.group")]),
    ("docx", "docx.form.date.step", &[Step::Line("insert.date-picker"), Step::Key("home")]),
    ("docx", "docx.form.dropdown.cycle", &[Step::Line("insert.dropdown-list"), Step::Key("home")]),
    ("docx", "docx.form.gallery.cycle", &[Step::Line("insert.building-block-gallery")]),
    ("docx", "docx.form.gallery.reset", &[Step::Line("insert.building-block-gallery"), Step::Key("home"), Step::Line("docx.form.gallery.cycle"), Step::Key("home")]),
    // A second item (a new section has one: nothing to go round), the caret back on the section.
    ("docx", "docx.form.repeating.cycle", &[Step::Line("insert.repeating-section"), Step::Line("docx.form.repeating.add"), Step::Key("ctrl-home")]),
    ("docx", "docx.form.repeating.delete", &[Step::Line("insert.repeating-section"), Step::Line("docx.form.repeating.add"), Step::Key("ctrl-home")]),
    ("docx", "docx.fields.lock", &[Step::Line("docx.page-number.current"), Step::Key("shift-left")]),
    ("docx", "docx.fields.unlink", &[Step::Line("docx.page-number.current"), Step::Key("shift-left")]),
    // A field just inserted is up to date (updating it makes no command): a table of contents pushed a page down by a page break, the caret in it.
    ("docx", "docx.fields.update", &[Step::Line("docx.table-of-contents"), Step::Key("ctrl-enter"), Step::Key("ctrl-home")]),
    ("docx", "docx.track.accept-all", &[Step::Line("docx.track.record"), Step::Select, Step::Type("x")]),
    ("docx", "docx.track.reject-all", &[Step::Line("docx.track.record"), Step::Select, Step::Type("x")]),
    ("docx", "docx.comments.next", &[Step::Code("docx-comment"), Step::Key("ctrl-home")]),
    ("docx", "docx.comments.previous", &[Step::Code("docx-comment"), Step::Key("ctrl-end")]),
    // The selection copied, then text elsewhere selected (pasted over itself, a format or a copy changes nothing).
    ("docx", "edit.copy", &[Step::Select]),
    // The format brush holding the title's format (書式のコピー), then the last paragraph selected by the keys (its format differs).
    ("docx", "edit.paste-format", &[Step::Key("ctrl-home"), Step::Key("shift-end"), Step::Line("edit.copy-format"), Step::Key("ctrl-end"), Step::Key("shift-home")]),
    ("docx", "docx.paste-special.format-only", &[Step::Key("ctrl-home"), Step::Key("shift-end"), Step::Line("edit.copy-format"), Step::Key("ctrl-end"), Step::Key("shift-home")]),
    ("docx", "docx.reference.bibliography.update", &[Step::Line("docx.reference.bibliography")]),
    ("docx", "docx.table-of-authorities.update", &[Step::Line("docx.table-of-authorities")]),
    ("docx", "docx.find.next", &[Step::Code("docx-find")]),
    ("docx", "docx.find.previous", &[Step::Code("docx-find")]),
    ("xlsx", "edit.paste-format", &[Step::Code("xlsx-a1-format-picked")]),
    ("xlsx", "xlsx.sparkline-group", &[Step::Code("xlsx-sparkline"), Step::Line("xlsx.sparkline-ungroup"), Step::Code("xlsx-f4-f5")]),
    ("xlsx", "xlsx.screenshot.clipboard", &[Step::Code("picture-copied")]),
    ("xlsx", "xlsx.autofit-row-height", &[Step::Code("xlsx-row-4-taller")]),
    ("xlsx", "xlsx.autosum", &[Step::Code("xlsx-b10")]),
    ("xlsx", "xlsx.autosum.average", &[Step::Code("xlsx-b10")]),
    ("xlsx", "xlsx.autosum.count", &[Step::Code("xlsx-b10")]),
    ("xlsx", "xlsx.autosum.max", &[Step::Code("xlsx-b10")]),
    ("xlsx", "xlsx.autosum.min", &[Step::Code("xlsx-b10")]),
    ("xlsx", "xlsx.trace-precedents", &[Step::Code("xlsx-e4")]),
    ("xlsx", "xlsx.trace-dependents", &[Step::Code("xlsx-b4")]),
    ("xlsx", "xlsx.remove-precedent-arrows", &[Step::Code("xlsx-e4"), Step::Line("xlsx.trace-precedents")]),
    ("xlsx", "xlsx.remove-all-arrows", &[Step::Code("xlsx-e4"), Step::Line("xlsx.trace-precedents")]),
    ("xlsx", "xlsx.remove-dependent-arrows", &[Step::Code("xlsx-b4"), Step::Line("xlsx.trace-dependents")]),
    ("xlsx", "xlsx.create-names-top-row", &[Step::Code("xlsx-a3-e8")]),
    ("xlsx", "xlsx.move-sheet-first", &[Step::Key("ctrl-pagedown")]),
    ("xlsx", "xlsx.move-sheet-left", &[Step::Key("ctrl-pagedown")]),
    ("xlsx", "xlsx.collapse", &[Step::Code("xlsx-rows-5-7-grouped")]),
    ("xlsx", "xlsx.expand", &[Step::Code("xlsx-rows-5-7-grouped"), Step::Line("xlsx.collapse")]),
    ("xlsx", "xlsx.validation.circle-invalid", &[Step::Code("xlsx-invalid")]),
    ("xlsx", "xlsx.validation.clear-circles", &[Step::Code("xlsx-invalid"), Step::Line("xlsx.validation.circle-invalid")]),
    ("xlsx", "xlsx.clear-comments", &[Step::Code("xlsx-comment")]),
    // A second window.
    ("docx", "window.tile-side-by-side", &[Step::Line("docx.new-window")]),
    ("docx", "docx.arrange-all", &[Step::Line("docx.new-window")]),
    ("docx", "view.side-by-side", &[Step::Line("docx.new-window")]),
];

const DEFAULT_PREP: &[Step] = &[Step::Select, Step::Copy];

/// A second window (the Window menu's lines that arrange, list or switch windows), on each screen.
const SECOND_WINDOW: &[(&str, &[Step])] = &[
    ("docx", &[Step::Line("docx.new-window")]),
    // The PDF's and the Visio's screens have no second window of a document (新しいウィンドウ is grey there): none.
    ("xlsx", &[Step::Line("window.new-window")]),
    ("pptx", &[Step::Line("window.new-window")]),
    // No new window on the drawing's screen: a second document, moved to a window of its own.
    ("drawing", &[Step::Line("file.new.diagram"), Step::Line("window.move-tab-to-new-window")]),
];

/// The steps for line `line` of screen `name`: the line's own (`PREPS`); a sparkline for the sparklines' submenu (every line of it works on the
/// selected sparkline); a second window for the Window menu's lines that work on windows; else the text selected and copied.
fn prep_for(name: &str, line: &Line) -> &'static [Step] {
    let id = line.id.as_str();
    if let Some((_, _, steps)) = PREPS.iter().find(|(n, i, _)| *n == name && *i == id) {
        return steps;
    }
    if name == "xlsx" && (id.starts_with("xlsx.sparkline-") || line.path.starts_with("スパークライン")) {
        return &[Step::Code("xlsx-sparkline")];
    }
    if matches!(id, "window.list" | "window.open.0" | "window.cascade" | "window.tile-stacked" | "window.tile-side-by-side" | "view.side-by-side")
        && let Some((_, steps)) = SECOND_WINDOW.iter().find(|(n, _)| *n == name)
    {
        return steps;
    }
    DEFAULT_PREP
}

/// The steps `Step::Code` names, as a person does them (a cell clicked, keys) or, where the menus have no line for it, the edit run as the
/// dialog that makes it would (a sparkline, a validation rule).
fn code(s: &mut Scenario, name: &str, every: &[Line]) {
    use crate::xlsx::ext::*;
    use crate::xlsx::scenarios::SheetSteps;
    use ibis_doc_model::{CellRange, Command, SheetCommand};
    let range = |first_row, first_column, last_row, last_column| CellRange { first_row, first_column, last_row, last_column };
    match name {
        "xlsx-b4" => s.click_cell("B4"),
        "xlsx-e4" => s.click_cell("E4"),
        // Under the totals of column B (row 9), in the empty row 10.
        "xlsx-b10" => s.click_cell("B10"),
        // The format painter holding A1's format, the selection moved by the keys to B4 (a click would paint at once).
        "xlsx-a1-format-picked" => {
            s.click_cell("A1");
            prepare(s, &[Step::Line("edit.copy-format")], every);
            for key in ["down", "down", "down", "right"] {
                s.key(key);
            }
        }
        "xlsx-f4-f5" => {
            s.click_cell("F4");
            s.key("shift-down");
        }
        // Row 4 made taller by its header's line dragged down, then a cell of it selected.
        "xlsx-row-4-taller" => {
            let (x, y) = s.header_line("4");
            s.drag((x, y), (x, y + 30.));
            s.click_cell("A4");
        }
        // A picture on the clipboard (a PNG of the repository's: a 48 px icon of crates/, which the public tree has too).
        "picture-copied" => {
            let bytes = std::fs::read(repo_root().join("crates/ibis-office-app/icons/doc/document/48.png")).expect("K0283: the PNG");
            s.update(|_, _, cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_image(&gpui_kit::Image::from_bytes(gpui_kit::ImageFormat::Png, bytes))));
            s.click_cell("B10");
        }
        "xlsx-a3-e8" => {
            s.click_cell("A3");
            for key in ["shift-down"; 5].into_iter().chain(["shift-right"; 4]) {
                s.key(key);
            }
        }
        "xlsx-rows-5-7-grouped" => {
            let at = s.header("5");
            s.click(at);
            s.key("shift-down");
            s.key("shift-down");
            prepare(s, &[Step::Line("xlsx.group")], every);
            s.click_cell("A6");
        }
        "xlsx-sparkline" => {
            s.click_cell("F4");
            s.update(|e, _, cx| {
                let sheet = e.current_slide;
                let group = ibis_doc_model::SparklineGroup {
                    kind: ibis_doc_model::SparklineKind::Line,
                    series: Some(ibis_doc_model::Rgb(0x376092)),
                    negative: Some(ibis_doc_model::Rgb(0xD00000)),
                    axis: Some(ibis_doc_model::Rgb(0x000000)),
                    markers_color: Some(ibis_doc_model::Rgb(0xD00000)),
                    first_color: Some(ibis_doc_model::Rgb(0xD00000)),
                    last_color: Some(ibis_doc_model::Rgb(0xD00000)),
                    high_color: Some(ibis_doc_model::Rgb(0xD00000)),
                    low_color: Some(ibis_doc_model::Rgb(0xD00000)),
                    line_weight: 75,
                    markers: false,
                    high: false,
                    low: false,
                    first: false,
                    last: false,
                    negative_points: false,
                    display_x_axis: false,
                    empty: ibis_doc_model::SparklineEmpty::Gap,
                    min_axis: ibis_doc_model::SparklineAxis::Individual,
                    max_axis: ibis_doc_model::SparklineAxis::Individual,
                    right_to_left: false,
                    display_hidden: false,
                    date_axis: false,
                    date_range: None,
                    // Two in the group (F4 and F5): ungrouping the selected one has something to split.
                    sparklines: vec![
                        ibis_doc_model::Sparkline { row: 3, column: 5, sheet: None, data: range(3, 1, 3, 3) },
                        ibis_doc_model::Sparkline { row: 4, column: 5, sheet: None, data: range(4, 1, 4, 3) },
                    ],
                };
                e.run_sheet(vec![Command::Sheet(SheetCommand::AddSparklineGroup { sheet, group })], cx);
            });
            s.click_cell("F4");
        }
        "xlsx-invalid" => {
            // Whole numbers 1 to 10 over the sales B4:D8 (all over a million): every cell invalid.
            s.update(|e, _, cx| {
                let sheet = e.current_slide;
                let ranges = vec![range(3, 1, 7, 3)];
                let rule = ibis_doc_model::Validation {
                    ranges: ranges.clone(),
                    kind: "whole".into(),
                    operator: "between".into(),
                    formula1: Some("1".into()),
                    formula2: Some("10".into()),
                    allow_blank: true,
                    dropdown: false,
                    prompt: None,
                    error: None,
                };
                e.run_sheet(vec![Command::Sheet(SheetCommand::SetValidation { sheet, ranges, rule: Some(rule) })], cx);
            });
            s.click_cell("B4");
        }
        "xlsx-comment" => {
            s.click_cell("B4");
            s.menu("insert.comment");
            s.settle();
            s.type_text("K0283");
            post::<crate::xlsx::threaded_comments::XlsxComments>(s);
            s.click_cell("B4");
        }
        "docx-comment" => {
            if let Some(at) = page_point(s) {
                s.drag(at, (at.0 + 160., at.1 + 90.));
            }
            s.menu("insert.comment");
            s.settle();
            s.type_text("K0283");
            post::<crate::docx::comments::DocxComments>(s);
            if let Some(at) = page_point(s) {
                s.click(at);
            }
        }
        "docx-find" => {
            // 検索と置換 with a word the document has more than once (the pane stays open: its matches are what the line steps through).
            prepare(s, &[Step::Line("edit.find-replace")], every);
            // The keys back in the find field (the menu gave them back to the page when it closed), as a click in it does.
            s.update(|e, window, cx| {
                use crate::docx::ext::*;
                if let Some(find) = e.doc_state().and_then(|st| st.find.as_ref()) {
                    find.fields.take_keys(window, cx);
                }
            });
            s.type_text("の");
            s.settle();
        }
        _ => panic!("K0283: no steps {name}"),
    }
}

/// The comments' panel's post button clicked (the new comment typed in it).
fn post<F: crate::shell::comments::CommentFormat>(s: &mut Scenario) {
    s.settle();
    let b = s.with(|e, _| F::state(e).and_then(|st| st.ui.borrow().get("send-new").copied()));
    let b = b.unwrap_or_else(|| panic!("K0283: the comment's post button was not drawn"));
    s.click((f32::from(b.center().x), f32::from(b.center().y)));
    s.settle();
}

/// Take the steps (what they ran is not recorded).
fn prepare(s: &mut Scenario, steps: &[Step], every: &[Line]) {
    for step in steps {
        match *step {
            Step::Select => {
                if let Some(at) = page_point(s) {
                    s.drag(at, (at.0 + 160., at.1 + 90.));
                }
            }
            Step::Copy => s.key("ctrl-c"),
            Step::Line(id) => {
                let line = every.iter().find(|l| l.id == id).unwrap_or_else(|| panic!("K0283: no line {id} for a preparation"));
                // A line of the preparation not reached (grey, not drawn): said in the record, so that `after [...]` never claims a step not taken.
                if act(s, line, line.mouse_only).is_err() {
                    MISSED.with(|m| m.borrow_mut().push(id.to_string()));
                }
                close_all(s);
            }
            Step::Type(text) => s.type_text(text),
            Step::Key(key) => s.key(key),
            Step::Code(name) => {
                code(s, name, every);
                s.settle();
            }
        }
    }
    // A step that opened a window leaves it in front: the line is pressed in this one, as the user clicks back on it.
    if s.window_count() > 1 {
        s.bring_to_front();
    }
}

/// Press the lines of the menus of part `part` of `parts` of screen `name` (the lines, in their order, dealt to the parts in turn).
fn run(name: &str, part: usize, parts: usize) {
    let file = SCREENS.iter().find(|(n, _)| *n == name).unwrap().1;
    // Alt + a letter opens the bar's menus on every system the scenarios run on (macOS has no access keys): the record is the same everywhere.
    let _alt = crate::shell::access_key::override_supported(true);
    let mut s = open(file);
    let _ = s.take_quit_requested();
    let _probe = probe::Probe::new();
    s.settle();
    let recording = Recording::start();
    let every = all_lines(name, &mut s);
    let all: Vec<&Line> = every.iter().enumerate().filter(|(i, _)| i % parts == part).map(|(_, l)| l).collect();
    // The settings as opened, put back at every reopening.
    let settings = settings_now();
    let part_name = &if parts == 1 { name.to_string() } else { format!("{name}-{}of{parts}", part + 1) };
    close_all(&mut s);
    let mut base = look(&mut s);
    let mut now = vec!["screen\tmenu\tpath\tid\tway\thow\treached".to_string()];
    let (mut pressed, mut grey, mut nothing, mut idle) = (0usize, 0usize, 0usize, Vec::new());
    for (line_idx, line) in all.iter().enumerate() {
        let head = format!("{name}\t{}\t{}\t{}", line.root.name(), line.path, line.id);
        match line.kind {
            "disabled" | "no handler" => {
                grey += 1;
                now.push(format!("{head}\t-\t-\t{}", line.kind));
                continue;
            }
            _ => {}
        }
        for mouse in [true, false] {
            if !mouse && line.mouse_only {
                now.push(format!("{head}\tkeys\t-\tmouse only (a palette)"));
                continue;
            }
            eprintln!("K0283 press {head}\t{}", if mouse { "mouse" } else { "keys" });
            let (how, mut reached, mut reopen) = press(&mut s, &base, line, mouse);
            // Nothing happened: once more in a state where the line has something to do (`PREPS`), from the document as opened.
            if reached == "nothing" {
                let steps = prep_for(name, line);
                drop(s);
                s = timed(3, || open(file));
                restore_settings(&settings);
                let prepared = timed(4, || {
                    prepare(&mut s, steps, &every);
                    close_all(&mut s);
                    let _ = ibis_doc_model::effect_trace::take();
                    let _ = crate::shell::external::take_launched();
                    look(&mut s)
                });
                // The steps may have greyed another line of the menu (the keys pass it by), so the way to this one is counted again.
                let counted = all_lines(name, &mut s);
                let line = counted.iter().find(|l| l.root.name() == line.root.name() && l.path == line.path && l.id == line.id).unwrap_or(line);
                let (_, again, _) = press(&mut s, &prepared, line, mouse);
                let missed = MISSED.with(|m| std::mem::take(&mut *m.borrow_mut()));
                let missed = if missed.is_empty() { String::new() } else { format!(" (not pressed: {})", missed.join(", ")) };
                reached = format!("nothing | after {steps:?}{missed}: {again}");
                reopen = true;
            }
            let has_more = (mouse && !line.mouse_only) || all[line_idx + 1..].iter().any(|l| !matches!(l.kind, "disabled" | "no handler"));
            if reopen && has_more {
                drop(s);
                s = timed(3, || open(file));
                restore_settings(&settings);
                // Reopening the same unmodified file restores `base` identically except process-wide counters (`updates`)
                // and cross-open menu marks (`recent-files.txt` changing `-file.recent.none`).
                base.marks = marks(&mut s);
                base.updates = crate::shell::update::checked_now_for_test();
            }
            pressed += 1;
            if reached.ends_with(": nothing") || reached == "not drawn" {
                nothing += 1;
            }
            // A press after which nothing ran and nothing changed: listed for a person to read (the comparison with the golden is what fails).
            if reached.ends_with(": nothing") || reached == "not drawn" {
                idle.push(format!("{head}\t{}\t{how}\t{reached}", if mouse { "mouse" } else { "keys" }));
            }
            now.push(format!("{head}\t{}\t{how}\t{reached}", if mouse { "mouse" } else { "keys" }));
        }
    }
    drop(recording);
    let text = now.join("\n") + "\n";
    let path = golden_path(part_name);
    let summary = format!("{part_name}: {} lines, {pressed} presses, {grey} not pressed (grey, no handler), {} presses did nothing (nothing ran, nothing changed) or were not drawn", all.len(), nothing);
    eprintln!("K0283 dispatch {summary}");
    let spent = SPENT.with(|c| c.replace([0; 5]));
    eprintln!("K0283 timing {part_name}: {} (ms; {pressed} presses)", PHASES.iter().zip(spent).map(|(p, ms)| format!("{p} {ms}")).collect::<Vec<_>>().join(", "));
    // The record of this run, for a person to read (the golden is not rewritten by a plain run).
    let record = repo_root().join(format!("target/k0283-dispatch/{part_name}.tsv"));
    let _ = std::fs::create_dir_all(record.parent().unwrap());
    let _ = std::fs::write(&record, &text);
    let _ = std::fs::write(record.with_extension("nothing.tsv"), idle.join("\n") + "\n");
    if std::env::var_os("IBIS_K0283_WRITE_DISPATCH_GOLDEN").is_some() {
        std::fs::write(&path, &text).unwrap();
        return;
    }
    let golden = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())).replace("\r\n", "\n");
    // Compared by the line's key (screen, menu, path, id, way), so that one line added or gone is one difference, not every line after it.
    let key = |l: &str| -> String { l.split('\t').take(5).collect::<Vec<_>>().join("\t") };
    let mut g: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for l in golden.lines().skip(1) {
        g.entry(key(l)).or_default().push(l.to_string());
    }
    let mut n: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for l in now.iter().skip(1) {
        n.entry(key(l)).or_default().push(l.clone());
    }
    let mut diffs = Vec::new();
    for k in g.keys().chain(n.keys()).collect::<std::collections::BTreeSet<_>>() {
        let (a, b) = (g.get(k).cloned().unwrap_or_default(), n.get(k).cloned().unwrap_or_default());
        if a != b {
            diffs.push(format!("{k}\n  golden: {a:?}\n  now:    {b:?}"));
        }
    }
    assert!(
        diffs.is_empty(),
        "K0283 dispatch {summary}; {} lines differ from {} ({} golden lines):\n{}",
        diffs.len(),
        path.display(),
        golden.lines().count() - 1,
        diffs.iter().take(20).cloned().collect::<Vec<_>>().join("\n")
    );
}
