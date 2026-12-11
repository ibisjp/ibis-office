// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0145 R5 (`tasks/doc/test-design/xlsx-vertical-row-height.md`): the rows of turned and stacked text the screen shows are the rows the
//! export prints from. The export (`export::row_heights`, the heights the PDF's pages are laid out from before the printer's own scale,
//! `windows_print_geometry`) and the editor opening the same file give every row the same height: one function fits them
//! (`row_fit::fit_measured_rows`), not one for the screen and another for the print.

use super::{Scenario, repo_root};

pub(super) fn all() -> Vec<(&'static str, fn())> {
    vec![("shell::k0145_r5_the_screen_and_the_export_have_the_same_rows", the_screen_and_the_export_have_the_same_rows)]
}

fn the_screen_and_the_export_have_the_same_rows() {
    let dir = repo_root().join("target/scenario/k0145_r5");
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["vrow-cases", "vrow-states", "vrow-states-ht"] {
        let file = format!("test/fixtures/xlsx-truth/vertical-rows/{name}.xlsx");
        let presentation = ibis_formats::read(&std::fs::read(repo_root().join(&file)).unwrap()).unwrap();
        let out = dir.join(format!("{name}.tsv"));
        crate::export::row_heights(presentation, Some(&out)).unwrap();
        let exported: Vec<(u32, f32)> = std::fs::read_to_string(&out)
            .unwrap()
            .lines()
            .skip(1)
            .filter_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                (f[0] == "1" && f[4] != "default").then(|| (f[2].parse::<u32>().unwrap() - 1, f[3].parse::<f32>().unwrap()))
            })
            .collect();
        assert!(exported.len() >= 10, "{name}: {} rows exported", exported.len());
        let mut s = Scenario::open(&file);
        let shown: Vec<f32> = s.with(|e, _| {
            let sheet = ibis_doc_model::sheet_calc::sheet_of_slide(&e.presentation().slides[0]).unwrap();
            sheet.rows.iter().map(|&h| h as f32 / ibis_doc_model::EMU_PER_POINT as f32).collect()
        });
        drop(s);
        let differ: Vec<String> = exported
            .iter()
            .filter(|(row, h)| shown.get(*row as usize).is_none_or(|s| (s - h).abs() > 0.001))
            .map(|(row, h)| format!("row {}: exported {h}, shown {:?}", row + 1, shown.get(*row as usize)))
            .collect();
        eprintln!("K0145 R5 {name}: {} rows, {} differ", exported.len(), differ.len());
        assert!(differ.is_empty(), "{name}: {differ:#?}");
    }
}
