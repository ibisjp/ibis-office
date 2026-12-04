// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0121 F01 and F06 (tasks/doc/test-design/K0121.md) for a slide: text of character clusters typed into a shape is saved as the same code points (UTF-8 in the slide's XML, not
//! normalized) and read back as it was; Backspace after a typed IVS takes the pair.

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

pub(crate) fn round_trip() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    let before = s.with(|e, _| e.slide().shapes[1].text_body().unwrap().text());
    s.double_click_shape(1);
    s.key("end");
    let typed = SAMPLES.join(" ");
    s.type_text(&typed);
    s.key("escape");
    let want = format!("{before}{typed}");
    assert_eq!(s.with(|e, _| e.slide().shapes[1].text_body().unwrap().text()), want);
    let path = s.save_as("k0121-clusters.pptx");
    let xml = ibis_formats::test_files::part_text(&std::fs::read(&path).unwrap(), "ppt/slides/slide1.xml").expect("slide1.xml");
    for sample in SAMPLES {
        assert!(xml.contains(sample), "the saved slide holds {sample:?} as it is");
    }
    let saved = s.reopen();
    assert_eq!(saved.slides[0].shapes[1].text_body().unwrap().text(), want, "read back as typed");
}
