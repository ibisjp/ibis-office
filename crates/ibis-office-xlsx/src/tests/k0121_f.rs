// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0121 F01 and F06 (tasks/doc/test-design/K0121.md) for a sheet: text of character clusters typed into cells is saved as the same code points (UTF-8 in the shared strings, not
//! normalized: か + U+3099 stays two characters) and read back as they were.

use super::SheetSteps;
use crate::ext::*;
use crate::shell::scenario::Scenario;

const SAMPLES: [&str; 8] = [
    "\u{845B}\u{E0100}",
    "\u{8FBB}\u{E0101}\u{8FBB}",
    "\u{2764}\u{FE0F}",
    "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}\u{200D}\u{1F466}",
    "\u{1F1EF}\u{1F1F5}\u{1F1FA}",
    "1\u{FE0F}\u{20E3}",
    "e\u{301}",
    "\u{304B}\u{3099}",
];

pub(super) fn round_trip() {
    let mut s = super::new_sheet();
    s.size(1200., 800.);
    for (i, sample) in SAMPLES.iter().enumerate() {
        s.click_cell(&format!("A{}", i + 1));
        s.enter(sample, "enter");
    }
    let folder = crate::shell::scenario::repo_root().join("target/k0121");
    std::fs::create_dir_all(&folder).unwrap();
    let path = s.save_as(folder.join("clusters.xlsx").to_str().unwrap());
    let strings = ibis_formats::test_files::part_text(&std::fs::read(&path).unwrap(), "xl/sharedStrings.xml").expect("shared strings");
    for sample in SAMPLES {
        assert!(strings.contains(sample), "the saved shared strings hold {sample:?} as it is: {strings}");
    }
    s.reload_saved();
    for (i, sample) in SAMPLES.iter().enumerate() {
        assert_eq!(s.shown(&format!("A{}", i + 1)), *sample, "cell A{} after reading the file back", i + 1);
    }
}

/// A CSV of clusters read, and written by Ctrl+S, has the same code points (UTF-8, not normalized).
pub(super) fn csv_round_trip() {
    let dir = crate::shell::scenario::repo_root().join("target/scenario-input");
    std::fs::create_dir_all(&dir).unwrap();
    let lines: Vec<String> = SAMPLES.iter().map(|t| format!("{t},x")).collect();
    crate::shell::scenario::write_input(dir.join("k0121-clusters.csv"), format!("\u{feff}{}\r\n", lines.join("\r\n"))).unwrap();
    let mut s = Scenario::open("target/scenario-input/k0121-clusters.csv");
    for (i, sample) in SAMPLES.iter().enumerate() {
        assert_eq!(s.shown(&format!("A{}", i + 1)), *sample, "cell A{} as read", i + 1);
    }
    s.click_cell("B1");
    s.enter("y", "enter");
    s.key("cmd-s");
    let path = s.with(|e, _| e.path.clone()).unwrap();
    let text = String::from_utf8(std::fs::read(&path).unwrap()).unwrap();
    for sample in SAMPLES {
        assert!(text.contains(&format!("{sample},")), "the written CSV has {sample:?} as it is: {text}");
    }
}

/// K0121 F04: the text of a cell's note (a place of its own: a box beside the cell, typed into as the cell is): an IVS typed between two letters is one character for the left arrow, so a letter
/// typed after two of them is before the kanji; Backspace after it takes the pair.
pub(super) fn note_text() {
    let mut s = super::new_sheet();
    s.size(1200., 800.);
    s.click_cell("C3");
    s.menu("xlsx.new-note");
    let name = crate::shell::user_name::user_name();
    s.type_text("A\u{845B}\u{E0100}B");
    let text = |s: &mut Scenario| s.with(|e, _| e.cell_edit().unwrap().text.clone());
    assert_eq!(text(&mut s), format!("{name}:\nA\u{845B}\u{E0100}B"));
    s.key("left");
    s.key("left");
    s.type_text("X");
    assert_eq!(text(&mut s), format!("{name}:\nAX\u{845B}\u{E0100}B"), "the left arrow went over the kanji and its selector as one");
    s.key("right");
    s.key("backspace");
    assert_eq!(text(&mut s), format!("{name}:\nAXB"), "Backspace took the pair");
}
