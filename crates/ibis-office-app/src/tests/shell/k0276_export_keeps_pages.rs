// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0276 T16 (`tasks/doc/test-design/K0276.md`, R8): only Quick Look's preview shows a table on one page. The app's own export (`--export pdf`) of the same
//! CSV keeps the printed pages and every line, as before.

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("shell::k0276_t16_the_export_of_a_table_keeps_its_printed_pages", t16)]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

/// A CSV of 1500 lines (the heading too) and 40 columns: longer and wider than a printed page. The first cell of line `n` is `L{n:07}`.
fn table() -> String {
    (1..=1500)
        .map(|n| {
            let mut cells = vec![format!("L{n:07}")];
            cells.extend((1..40).map(|c| if n == 1 { format!("Heading{c}") } else { format!("{}", n * 10 + c) }));
            cells.join(",") + "\n"
        })
        .collect()
}

fn t16() {
    let dir = crate::shell::scenario::scenario_dir("k0276-export");
    std::fs::create_dir_all(&dir).unwrap();
    let name = "long-wide.csv";
    let path = dir.join(name);
    let text = table();
    std::fs::write(&path, &text).unwrap();
    let presentation = crate::read_file_for_export(&path).unwrap_or_else(|e| panic!("{name}: {e}")).presentation;
    let options = crate::export_options(&crate::Args::default(), crate::export::Format::Pdf, dir.clone(), "long-wide".into(), Some(name.into()), text.as_bytes()).unwrap();
    crate::export::export(presentation, &options).unwrap_or_else(|e| panic!("{name}: {e}"));
    let pdf = std::fs::read(dir.join("long-wide.pdf")).unwrap();
    let mut state = ibis_office_pdf::PdfViewerState::open(pdf).expect("the export is a PDF");
    let pages = state.pages.len();
    assert!(pages > 1, "the export keeps the printed pages: {pages}");
    let mut all = String::new();
    for page in 0..pages {
        let scene = state.page_scene(page).expect("the page is read");
        all.extend(scene.text_index.chars.iter().map(|c| c.ch));
    }
    for n in [1, 2, 1001, 1002, 1500] {
        assert!(all.contains(&format!("L{n:07}")), "line {n} is exported (the export does not stop at 1000 lines)");
    }
    let notice = crate::shell::i18n::plural("quicklook.table-preview-head", Some(1001), &[]);
    assert!(!all.contains(notice.as_str()), "no notice of Quick Look's limit in the export");
    let _ = std::fs::remove_dir_all(&dir);
}
