// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #485 (design: `tasks/doc/test-design/issue-485.md`; the numbers are that document's): the unit of the indents in the paragraph dialog of the document screen
//! is chosen with a segment control (characters, pt, mm, cm, inch). The fields are typed into and the parts pressed on the screen; what is read is the document.
//! The ids of the segments (`indent-chars`, `indent-pt`, `indent-mm`, `indent-cm`, `indent-inch`) are what the design asks for; nothing else of the implementation is named.

use super::Scenario;
use super::k0142_gestures::screen;
use crate::docx::ext::*;
use crate::docx::scenarios::DocSteps as _;
use crate::shell::i18n::{Language, LanguageSetting};
use crate::shell::scenario::button_probe as buttons;
use crate::shell::text_field_registry::painted_fields;
use gpui_kit::Entity;
use gpui_kit::component::input::InputState;
use ibis_formats::ibis_ooxml::Package;
use ibis_calc::region::{Region, with_region};
use ibis_doc_model::{Block, FlowParagraph, FlowPos};
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue485_g01_points_typed_change_only_their_own_field", g01_points),
        ("docx::issue485_g02_ok_without_an_edit_changes_nothing", g02_untouched),
        ("docx::issue485_g03_mm_typed_after_the_number_is_read_as_mm", g03_mm_suffix),
        ("docx::issue485_g04_a_paragraph_in_characters_opens_in_characters", g04_characters),
        ("docx::issue485_g05_in_points_one_field_the_limits_and_a_mixed_selection", g05_points_as_the_others),
    ]
}

/// 実装待ち (`tasks/doc/test-design/issue-485.md`).
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue485_t01_the_units_are_one_segment_control", t01_segments),
        ("docx::issue485_t02_indents_typed_in_each_unit", t02_each_unit),
        ("docx::issue485_t03_changing_the_unit_shows_the_same_length", t03_same_length),
        ("docx::issue485_t04_going_through_the_units_changes_nothing", t04_round_trip),
        ("docx::issue485_t05_only_the_field_typed_in_changes", t05_only_the_typed_one),
        ("docx::issue485_t06_the_limits_in_each_unit", t06_limits),
        ("docx::issue485_t07_mixed_indents_stay_blank", t07_mixed),
        ("docx::issue485_t08_decimal_comma", t08_comma),
        ("docx::issue485_t09_a_unit_typed_after_the_number", t09_suffix),
        ("docx::issue485_t10_saved_as_word_writes_it_and_opened_again", t10_saved),
        ("docx::issue485_t11_the_units_with_the_keyboard", t11_keyboard),
        ("docx::issue485_t12_the_units_fit_in_every_language", t12_languages),
    ]
}

const CHARS: &str = "indent-chars";
const PT: &str = "indent-pt";
const MM: &str = "indent-mm";
const CM: &str = "indent-cm";
const INCH: &str = "indent-inch";
const UNITS: [&str; 5] = [CHARS, PT, MM, CM, INCH];
/// The fields of the dialog from the top.
const LEFT: usize = 2;
const RIGHT: usize = 3;
const FIRST: usize = 4;
/// A twip (1/20 pt), what the file counts indents in.
const TWIP: i64 = 635;

/// A new document of `n` paragraphs, the caret in the first.
fn document(n: usize) -> Scenario {
    let mut s = screen(Kind::Document);
    s.simulate_window_active(true);
    for i in 0..n {
        if i > 0 {
            s.key("enter");
        }
        s.type_text("Referencias");
    }
    s.settle();
    let first = paragraphs(&mut s)[0].id;
    s.click_text(FlowPos::new(first, 0));
    s
}

fn paragraphs(s: &mut Scenario) -> Vec<FlowParagraph> {
    s.document().body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.clone()) } else { None }).collect()
}

fn indents(s: &mut Scenario, at: usize) -> [i64; 3] {
    let p = &paragraphs(s)[at];
    [p.left, p.right, p.first_line]
}

fn steps(s: &mut Scenario) -> usize {
    s.with(|e, _| e.document.undo_len())
}

fn open(s: &mut Scenario) {
    s.update(|e, w, cx| e.open_paragraph_edit(None, w, cx));
    s.settle();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    assert!(is_open(s), "the paragraph dialog opens");
}

fn is_open(s: &mut Scenario) -> bool {
    s.with(|e, _| e.dialog_is_modal())
}

fn fields(s: &mut Scenario) -> Vec<Entity<InputState>> {
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let all = s.update(|_, w, cx| painted_fields(w, cx));
    assert!(all.len() >= 6, "the six fields of the dialog: {}", all.len());
    all[all.len() - 6..].to_vec()
}

fn shown(s: &mut Scenario) -> Vec<String> {
    let all = fields(s);
    s.with(move |_, cx| all.iter().map(|f| f.read(cx).value().to_string()).collect())
}

fn number(text: &str) -> f64 {
    text.replace(',', ".").parse().unwrap_or_else(|_| panic!("{text:?} is not a number"))
}

fn type_in(s: &mut Scenario, field: usize, text: &str) {
    let input = fields(s)[field].clone();
    s.update(move |_, w, cx| input.update(cx, |i, cx| { i.focus(w, cx); i.select_all(w, cx); }));
    s.settle();
    s.type_text(text);
    s.key("tab");
    s.settle();
}

fn choose(s: &mut Scenario, unit: &str) {
    s.update(|_, _, cx| cx.notify());
    s.settle();
    assert!(buttons::bounds(unit).is_some(), "the unit {unit} is not offered");
    buttons::click(s, unit);
    s.settle();
}

fn ok(s: &mut Scenario) {
    buttons::click(s, "para-apply");
    s.settle();
}

fn near(got: i64, wanted: f64, what: &str) {
    assert!((got as f64 - wanted).abs() <= TWIP as f64, "{what}: {got} EMU, wanted {wanted}");
}

/// Everything of the paragraphs but the three indents.
fn others(s: &mut Scenario) -> String {
    let mut all = paragraphs(s);
    for p in &mut all {
        (p.left, p.right, p.first_line) = (0, 0, 0);
        (p.left_chars, p.right_chars, p.first_line_chars) = (None, None, None);
        (p.direct.left, p.direct.right, p.direct.first_line) = (None, None, None);
        (p.direct.left_chars, p.direct.right_chars, p.direct.first_line_chars) = (None, None, None);
    }
    format!("{all:?}")
}

/// The dialog in pt sets up the first paragraph: what every test starts from.
fn set_points(s: &mut Scenario, values: [&str; 3]) {
    open(s);
    for (field, v) in [LEFT, RIGHT, FIRST].into_iter().zip(values) {
        type_in(s, field, v);
    }
    ok(s);
    assert!(!is_open(s), "the values in pt are taken");
}

fn g01_points() {
    let _probe = buttons::Probe::new();
    let mut s = document(2);
    let rest = others(&mut s);
    let before = steps(&mut s);
    set_points(&mut s, ["36", "18", "-21"]);
    assert_eq!(indents(&mut s, 0), [457_200, 228_600, -266_700]);
    assert_eq!(indents(&mut s, 1), [0, 0, 0], "the other paragraph");
    assert_eq!(others(&mut s), rest, "spacing, line and the rest");
    assert_eq!(steps(&mut s), before + 1, "one step");
    s.key("cmd-z");
    assert_eq!(indents(&mut s, 0), [0, 0, 0], "undone at once");
}

fn g02_untouched() {
    let _probe = buttons::Probe::new();
    let mut s = document(1);
    // 37.35 pt is a whole number of twips and of no other unit.
    set_points(&mut s, ["37.35", "11.05", "-7.15"]);
    let (was, count) = (s.document(), steps(&mut s));
    open(&mut s);
    ok(&mut s);
    assert!(!is_open(&mut s));
    assert!(s.document() == was && steps(&mut s) == count, "OK without an edit");
}

fn g03_mm_suffix() {
    let _probe = buttons::Probe::new();
    let mut s = document(1);
    set_points(&mut s, ["10mm", "5 mm", "0"]);
    let got = indents(&mut s, 0);
    near(got[0], 360_000.0, "10mm");
    near(got[1], 180_000.0, "5 mm");
}

fn g04_characters() {
    let _probe = buttons::Probe::new();
    let mut s = document(1);
    open(&mut s);
    choose(&mut s, CHARS);
    type_in(&mut s, LEFT, "2");
    ok(&mut s);
    let was = paragraphs(&mut s)[0].clone();
    assert_eq!(was.left_chars, Some(200));
    open(&mut s);
    assert_eq!(shown(&mut s)[LEFT], "2", "in characters again");
    ok(&mut s);
    assert_eq!(paragraphs(&mut s)[0], was);
}

/// What T05, T06, T07 and T08 ask of the new units, asked of pt.
fn g05_points_as_the_others() {
    let _probe = buttons::Probe::new();
    check_only_the_typed_one(&[(PT, 12_700.0)]);
    check_limits(&[(PT, 12_700.0, "1584", "1585")]);
    check_mixed(&[PT], PT, "85.05");
    check_comma(PT, "35,45", 450_000.0);
}

fn t01_segments() {
    let _probe = buttons::Probe::new();
    let mut s = document(1);
    open(&mut s);
    let mut right = 0.0;
    let missing: Vec<&str> = UNITS.into_iter().filter(|u| buttons::bounds(u).is_none()).collect();
    assert!(missing.is_empty(), "units not offered: {missing:?}");
    let row = f32::from(buttons::bounds(CHARS).unwrap().center().y);
    for unit in UNITS {
        let b = buttons::bounds(unit).unwrap();
        assert!(buttons::toggle_of(unit).is_none(), "{unit} is a radio button");
        assert!((f32::from(b.center().y) - row).abs() < 1.0, "{unit} is on the same row");
        assert!(f32::from(b.origin.x) >= right, "{unit} comes after the one before");
        right = f32::from(b.origin.x + b.size.width);
    }
    for unit in UNITS.into_iter().rev() {
        choose(&mut s, unit);
        assert_eq!(chosen(&mut s), Some(unit), "the mark is on the unit pressed");
    }
}

/// The unit the mark of the segment control is on (it glides there: some frames are waited for).
fn chosen(s: &mut Scenario) -> Option<&'static str> {
    for _ in 0..60 {
        s.update(|_, _, cx| cx.notify());
        s.settle();
        for key in buttons::all().into_iter().filter(|k| k.starts_with("segment-highlight-")) {
            let Some(mark) = buttons::bounds(&key) else { continue };
            for unit in UNITS {
                let Some(b) = buttons::bounds(unit) else { continue };
                if (f32::from(b.center().x - mark.center().x)).abs() < 1.0 && (f32::from(b.center().y - mark.center().y)).abs() < 3.0 {
                    return Some(unit);
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    None
}

/// EMU in one of the unit.
const LENGTHS: [(&str, f64); 4] = [(PT, 12_700.0), (MM, 36_000.0), (CM, 360_000.0), (INCH, 914_400.0)];

fn t02_each_unit() {
    let _probe = buttons::Probe::new();
    for (unit, emu, typed) in [(MM, 36_000.0, ["12.5", "7", "-5.5"]), (CM, 360_000.0, ["4", "2.25", "1.25"]), (INCH, 914_400.0, ["1.5", "0.25", "-0.5"])] {
        let mut s = document(2);
        let rest = others(&mut s);
        let before = steps(&mut s);
        open(&mut s);
        choose(&mut s, unit);
        for (field, v) in [LEFT, RIGHT, FIRST].into_iter().zip(typed) {
            type_in(&mut s, field, v);
        }
        ok(&mut s);
        assert!(!is_open(&mut s), "{unit}: taken");
        for (got, v) in indents(&mut s, 0).into_iter().zip(typed) {
            near(got, number(v) * emu, &format!("{v} {unit}"));
        }
        let p = &paragraphs(&mut s)[0];
        assert_eq!((p.left_chars, p.right_chars, p.first_line_chars), (None, None, None), "{unit}: a length, not characters");
        assert_eq!(indents(&mut s, 1), [0, 0, 0], "{unit}: the other paragraph");
        assert_eq!(others(&mut s), rest, "{unit}: spacing, line and the rest");
        assert_eq!(steps(&mut s), before + 1, "{unit}: one step");
        s.key("cmd-z");
        assert_eq!(indents(&mut s, 0), [0, 0, 0], "{unit}: undone at once");
    }
}

fn t03_same_length() {
    let _probe = buttons::Probe::new();
    let mut s = document(1);
    set_points(&mut s, ["72", "36", "-18"]);
    open(&mut s);
    let spacing = [shown(&mut s)[0].clone(), shown(&mut s)[1].clone(), shown(&mut s)[5].clone()];
    // From every unit to every other one (the pairs of a length and a length).
    for (from, _) in LENGTHS {
        for (to, emu) in LENGTHS {
            choose(&mut s, from);
            choose(&mut s, to);
            let now = shown(&mut s);
            for (field, points) in [(LEFT, 72.0), (RIGHT, 36.0), (FIRST, -18.0)] {
                let wanted = points * 12_700.0 / emu;
                assert!((number(&now[field]) - wanted).abs() <= 0.0051, "{from} to {to}: {} is shown, wanted {wanted}", now[field]);
            }
            assert_eq!([now[0].clone(), now[1].clone(), now[5].clone()], spacing, "{from} to {to}: the spacing and the line spacing stay");
        }
    }
    // Typed, not yet applied: goes along too.
    choose(&mut s, CM);
    type_in(&mut s, LEFT, "5.08");
    choose(&mut s, INCH);
    assert!((number(&shown(&mut s)[LEFT]) - 2.0).abs() < 0.0051);
}

fn t04_round_trip() {
    let _probe = buttons::Probe::new();
    let mut s = document(1);
    set_points(&mut s, ["37.35", "11.05", "-7.15"]);
    let (was, count) = (s.document(), steps(&mut s));
    // OK in each unit, and after all of them.
    for path in [vec![MM], vec![CM], vec![INCH], vec![MM, CM, INCH, PT], vec![INCH, CM, INCH, MM, CM]] {
        open(&mut s);
        for unit in &path {
            choose(&mut s, unit);
        }
        ok(&mut s);
        assert!(!is_open(&mut s), "{path:?}: closed");
        assert!(s.document() == was, "{path:?}: {:?} became {:?}", [37.35 * 12_700.0, 11.05 * 12_700.0, -7.15 * 12_700.0], indents(&mut s, 0));
        assert_eq!(steps(&mut s), count, "{path:?}: no step");
    }
}

fn t05_only_the_typed_one() {
    let _probe = buttons::Probe::new();
    check_only_the_typed_one(&LENGTHS[1..]);
}

fn check_only_the_typed_one(units: &[(&str, f64)]) {
    for &(unit, emu) in units {
        for (at, field) in [LEFT, RIGHT, FIRST].into_iter().enumerate() {
            let mut s = document(1);
            set_points(&mut s, ["37.35", "11.05", "-7.15"]);
            let was = indents(&mut s, 0);
            open(&mut s);
            choose(&mut s, unit);
            type_in(&mut s, field, "2");
            ok(&mut s);
            let now = indents(&mut s, 0);
            for i in 0..3 {
                if i == at {
                    near(now[i], 2.0 * emu, unit);
                } else {
                    assert_eq!(now[i], was[i], "{unit}: field {i} was not typed in");
                }
            }
        }
    }
}

fn t06_limits() {
    let _probe = buttons::Probe::new();
    // Today's limit, ±1584 pt = 22 in = 55.88 cm.
    check_limits(&[(MM, 36_000.0, "558.7", "559"), (CM, 360_000.0, "55.87", "55.9"), (INCH, 914_400.0, "22", "22.1")]);
}

fn check_limits(units: &[(&str, f64, &str, &str)]) {
    for &(unit, emu, inside, outside) in units {
        for sign in ["", "-"] {
            let mut s = document(1);
            let was = s.document();
            open(&mut s);
            choose(&mut s, unit);
            type_in(&mut s, LEFT, &format!("{sign}{outside}"));
            ok(&mut s);
            assert!(is_open(&mut s), "{sign}{outside} {unit} is refused");
            assert!(s.document() == was, "{sign}{outside} {unit} changes nothing");
            type_in(&mut s, LEFT, &format!("{sign}{inside}"));
            ok(&mut s);
            assert!(!is_open(&mut s), "{sign}{inside} {unit} is taken");
            near(indents(&mut s, 0)[0], number(&format!("{sign}{inside}")) * emu, unit);
        }
    }
}

fn t07_mixed() {
    let _probe = buttons::Probe::new();
    check_mixed(&[CM, INCH, MM], CM, "3");
}

/// `typed` in `unit` is 3 cm.
fn check_mixed(units: &[&str], unit: &str, typed: &str) {
    let mut s = document(2);
    set_points(&mut s, ["36", "18", "0"]);
    s.key("cmd-a");
    s.settle();
    let was = s.document();
    open(&mut s);
    assert_eq!((shown(&mut s)[LEFT].as_str(), shown(&mut s)[RIGHT].as_str()), ("", ""), "mixed");
    for unit in units {
        choose(&mut s, unit);
        assert_eq!((shown(&mut s)[LEFT].as_str(), shown(&mut s)[RIGHT].as_str()), ("", ""), "{unit}: still mixed");
    }
    ok(&mut s);
    assert!(!is_open(&mut s), "nothing was typed: OK closes");
    assert!(s.document() == was, "and changes nothing");
    open(&mut s);
    choose(&mut s, unit);
    type_in(&mut s, LEFT, typed);
    ok(&mut s);
    for at in 0..2 {
        near(indents(&mut s, at)[0], 1_080_000.0, "both paragraphs");
    }
    assert_eq!((indents(&mut s, 0)[1], indents(&mut s, 1)[1]), (228_600, 0), "the right indents stay different");
}

fn t08_comma() {
    let _probe = buttons::Probe::new();
    check_comma(CM, "1,25", 450_000.0);
}

fn check_comma(unit: &str, typed: &str, emu: f64) {
    with_region(Region::named("pt-BR").expect("the region of the issue"), || {
        let mut s = document(1);
        open(&mut s);
        choose(&mut s, unit);
        type_in(&mut s, FIRST, typed);
        ok(&mut s);
        near(indents(&mut s, 0)[2], emu, typed);
        open(&mut s);
        choose(&mut s, unit);
        assert_eq!(shown(&mut s)[FIRST], typed);
    });
}

fn t09_suffix() {
    let _probe = buttons::Probe::new();
    // The unit written after the number wins over the one chosen, and the one chosen stays.
    for (typed, emu) in [("1.25cm", 450_000.0), ("1.25 cm", 450_000.0), ("0.5in", 457_200.0), ("0.5 inch", 457_200.0), ("10mm", 360_000.0), ("36pt", 457_200.0)] {
        for unit in [PT, MM, CM] {
            let mut s = document(1);
            open(&mut s);
            choose(&mut s, unit);
            type_in(&mut s, LEFT, typed);
            ok(&mut s);
            assert!(!is_open(&mut s), "{typed:?} with {unit} is taken");
            near(indents(&mut s, 0)[0], emu, &format!("{typed:?} with {unit}"));
        }
    }
}

fn read_part(path: &std::path::Path, part: &str) -> String {
    let package = Package::open(std::fs::read(path).unwrap()).unwrap();
    String::from_utf8(package.read(part).unwrap().to_vec()).unwrap()
}

fn t10_saved() {
    let _probe = buttons::Probe::new();
    let mut s = document(1);
    open(&mut s);
    choose(&mut s, CM);
    type_in(&mut s, LEFT, "4");
    type_in(&mut s, FIRST, "1.25");
    ok(&mut s);
    let was = indents(&mut s, 0);
    let path = s.save_as("issue485-t10.docx");
    let xml = read_part(&path, "word/document.xml");
    // 1.25 cm = 708.66 twips, 4 cm = 2267.7 twips.
    assert!(xml.contains("w:firstLine=\"709\""), "{xml}");
    assert!(xml.contains("w:left=\"2268\"") || xml.contains("w:start=\"2268\""), "{xml}");
    assert!(!xml.contains("firstLineChars") && !xml.contains("leftChars"), "{xml}");
    drop(s);
    let mut s = Scenario::open(&path.to_string_lossy());
    s.size(1200.0, 1000.0);
    s.settle();
    assert_eq!(indents(&mut s, 0), was);
    let id = paragraphs(&mut s)[0].id;
    s.click_text(FlowPos::new(id, 0));
    open(&mut s);
    choose(&mut s, CM);
    let now = shown(&mut s);
    assert_eq!((number(&now[LEFT]), number(&now[FIRST])), (4.0, 1.25));
}

fn t11_keyboard() {
    let _probe = buttons::Probe::new();
    let mut s = document(1);
    set_points(&mut s, ["72", "0", "0"]);
    let was = s.document();
    open(&mut s);
    choose(&mut s, CHARS);
    buttons::focus(&mut s, CHARS);
    for unit in &UNITS[1..] {
        s.key("right");
        s.settle();
        assert_eq!(chosen(&mut s), Some(*unit), "→");
    }
    assert!((number(&shown(&mut s)[LEFT]) - 1.0).abs() < 0.0051, "72 pt is 1 inch");
    s.key("home");
    s.settle();
    assert_eq!(chosen(&mut s), Some(CHARS), "Home");
    s.key("tab");
    s.settle();
    let at = buttons::focused(&mut s);
    assert!(!UNITS.iter().any(|u| at.as_deref() == Some(*u)), "Tab leaves the control: {at:?}");
    s.key("escape");
    s.settle();
    assert!(!is_open(&mut s), "Esc closes the dialog");
    assert!(s.document() == was, "and changes nothing");
}

fn t12_languages() {
    let _probe = buttons::Probe::new();
    let mut wrong = Vec::new();
    for language in Language::ALL {
        let mut s = document(1);
        s.update(move |_, _, cx| crate::shell::settings_dialog::choose_language(LanguageSetting::Fixed(language), cx));
        s.settle();
        open(&mut s);
        let dialog = s.with(|e, _| e.dialog.bounds).expect("the dialog");
        let all: Vec<_> = UNITS.iter().map(|u| (*u, buttons::bounds(u))).collect();
        for (i, (unit, b)) in all.iter().enumerate() {
            let Some(b) = b else {
                wrong.push(format!("{}: {unit} is not offered", language.code()));
                continue;
            };
            if b.origin.x < dialog.origin.x || b.origin.x + b.size.width > dialog.origin.x + dialog.size.width {
                wrong.push(format!("{}: {unit} is out of the dialog", language.code()));
            }
            for (other, o) in &all[i + 1..] {
                if o.is_some_and(|o| o.intersects(b)) {
                    wrong.push(format!("{}: {unit} is over {other}", language.code()));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
