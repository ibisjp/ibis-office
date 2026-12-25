// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0378: the last sheet deleted on the screen (シートの削除, yes) and the workbook saved: its window is on the sheet that is left, and nothing of the deleted sheet is in the file (K0374).

use crate::shell::scenario::Scenario;

pub(crate) fn the_last_sheet_deleted_and_saved() {
    let mut s = Scenario::open("test/editing/k0378/last-sheet.xlsx");
    s.size(1200., 800.);
    let sheets = |s: &mut Scenario| s.with(|e, _| e.presentation().workbook.as_ref().unwrap().sheets.len());
    assert_eq!((sheets(&mut s), s.with(|e, _| e.presentation().workbook.as_ref().unwrap().active_tab)), (2, 1), "the file is left on its last sheet");
    s.menu("xlsx.delete-sheet");
    s.update(|e, _, cx| e.answer_ask(true, cx));
    assert_eq!(sheets(&mut s), 1);
    let folder = crate::shell::scenario::repo_root().join("target/k0378");
    std::fs::create_dir_all(&folder).unwrap();
    let saved = |s: &mut Scenario, name: &str| std::fs::read(s.save_as(folder.join(name).to_str().unwrap())).unwrap();
    let bytes = saved(&mut s, "deleted.xlsx");
    let book = ibis_formats::test_files::part_text(&bytes, "xl/workbook.xml").unwrap();
    assert!(!book.contains("firstSheet") && !book.contains("activeTab"), "{book}");
    let gone = ["xl/charts/chart1.xml", "xl/drawings/drawing1.xml", "xl/comments1.xml"];
    for part in gone {
        assert!(ibis_formats::test_files::part_text(&bytes, part).is_none(), "{part}");
    }
    s.key("cmd-z");
    assert_eq!(sheets(&mut s), 2);
    let bytes = saved(&mut s, "undone.xlsx");
    assert!(ibis_formats::test_files::part_text(&bytes, "xl/charts/chart1.xml").is_some(), "Undo brings the sheet's chart back into the file");
}
