// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0245 / K0246 (`tasks/doc/test-design/K0245-K0246.md`, T1–T4): static source & 19-language i18n rules for the XLSX and DOCX print dialogs.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().to_path_buf()
}

fn slice_between<'a>(src: &'a str, start_marker: &str, end_marker: &str) -> &'a str {
    let start = src.find(start_marker).unwrap_or_else(|| panic!("marker `{start_marker}` not found"));
    let rest = &src[start..];
    let end = rest.find(end_marker).unwrap_or_else(|| panic!("end marker `{end_marker}` not found after `{start_marker}`"));
    &rest[..end]
}

fn load_tsv(path: &Path) -> BTreeMap<String, String> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut map = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('\t') {
            map.insert(k.to_string(), v.to_string());
        }
    }
    map
}

fn all_lang_dirs() -> Vec<PathBuf> {
    let i18n = repo_root().join("crates/ibis-office-base/i18n");
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(&i18n)
        .unwrap_or_else(|e| panic!("{}: {e}", i18n.display()))
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    assert_eq!(dirs.len(), ibis_office_base::i18n::Language::ALL.len(), "expected all i18n language directories, found {}", dirs.len());
    dirs
}

/// T1 (K0245 R1): XLSX print dialog margin labels must not append `(…cm)` / `values_text(…)`,
/// while the Page Layout menu helper `MarginPreset::menu_text` (#406) stays untouched and all 19 languages keep clean preset names.
#[test]
fn k0245_t1_xlsx_print_margins_no_cm_and_19_langs_clean() {
    let src = std::fs::read_to_string(repo_root().join("crates/ibis-office-xlsx/src/print.rs")).unwrap();
    let print_panel = slice_between(&src, "pub fn xlsx_print_panel(", "pub fn page_setup_panel(");

    assert!(
        !print_panel.contains("values_text("),
        "xlsx_print_panel must not append `values_text(...)` (cm/dimension parentheses) to margin preset labels"
    );
    assert!(
        !print_panel.contains("menu_text("),
        "xlsx_print_panel must not use `menu_text(...)` (which includes parenthesized margin dimensions)"
    );

    // Untouched guard (R6): Page Layout menu (#406) still keeps values_text in MarginPreset::menu_text.
    let menu_text_fn = slice_between(&src, "pub(crate) fn menu_text(", "pub(crate) const MARGIN_SIDES");
    assert!(menu_text_fn.contains("values_text("), "MarginPreset::menu_text (#406) must remain untouched");

    // All 19 languages keep clean short labels without parentheses, units, or digits.
    for dir in all_lang_dirs() {
        let lang = dir.file_name().unwrap().to_string_lossy();
        let tsv = load_tsv(&dir.join("xlsx.tsv"));
        for key in ["_xlsx.normal", "_xlsx.wide", "_xlsx.narrow"] {
            let val = tsv.get(key).unwrap_or_else(|| panic!("{lang}/xlsx.tsv missing `{key}`"));
            assert!(!val.trim().is_empty(), "{lang}/xlsx.tsv `{key}` must not be empty");
            for forbidden in ["(", ")", "（", "）", "cm", "mm"] {
                assert!(!val.contains(forbidden), "{lang}/xlsx.tsv `{key}` = {val:?} must not contain `{forbidden}`");
            }
            assert!(!val.chars().any(|c| c.is_ascii_digit()), "{lang}/xlsx.tsv `{key}` = {val:?} must not contain numeric dimensions");
        }
    }
}

/// T2 (K0245 R2, R6): XLSX print dialog uses shared Segment Controls for paper, margins, and scale (not radio buttons),
/// while keeping print-what, orientation, and page-setup untouched.
#[test]
fn k0245_t2_xlsx_print_panel_uses_segment_controls() {
    let src = std::fs::read_to_string(repo_root().join("crates/ibis-office-xlsx/src/print.rs")).unwrap();
    let print_panel = slice_between(&src, "pub fn xlsx_print_panel(", "pub fn page_setup_panel(");

    assert!(print_panel.contains("SegmentItem"), "xlsx_print_panel must construct SegmentItem items for paper, margins, and scale");
    let has_shared_segment_row = print_panel.contains("segment_control_row(")
        || print_panel.contains("SegmentControlRow::new")
        || print_panel.contains("LabeledSegments");
    assert!(has_shared_segment_row, "xlsx_print_panel must use shared SegmentControlRow / segment_control_row / LabeledSegments");

    let converted_ids = [
        "xlsx-print-paper-",
        "xlsx-print-margins-",
        "xlsx-print-scale-100",
        "xlsx-print-fit-one",
        "xlsx-print-fit-width",
    ];
    for id in converted_ids {
        assert!(print_panel.contains(id), "xlsx_print_panel must preserve control id `{id}`");
        for (idx, line) in print_panel.lines().enumerate() {
            if line.contains(id) {
                assert!(
                    !line.contains("radio(") && !line.contains("radio_button("),
                    "xlsx_print_panel line {} still builds `{id}` as a radio button: {line}",
                    idx + 1
                );
            }
        }
    }

    // Untouched controls (R6) remain present.
    for untouched in [
        "xlsx-print-what-sheet",
        "xlsx-print-what-book",
        "xlsx-print-what-selection",
        "xlsx-print-portrait",
        "xlsx-print-landscape",
        "xlsx-print-page-setup",
    ] {
        assert!(print_panel.contains(untouched), "xlsx_print_panel must keep untouched control `{untouched}`");
    }
}

/// T3 (K0246 R3, R4, R6): DOCX print dialog uses shared Segment Controls for page subset (3) and duplex (4),
/// and a shared Dropdown (`docx-print-nup`) for N-up (6), while keeping range radios, copies, and checkboxes untouched.
#[test]
fn k0246_t3_docx_print_panel_uses_segments_and_dropdown() {
    let src = std::fs::read_to_string(repo_root().join("crates/ibis-office-docx/src/print_panel.rs")).unwrap();
    let panel = slice_between(&src, "fn render_doc_print_panel(", "#[cfg(test)]");

    // Segment controls for subset & duplex
    assert!(panel.contains("SegmentItem"), "render_doc_print_panel must construct SegmentItem items for subset and duplex");
    let has_shared_segment_row = panel.contains("segment_control_row(")
        || panel.contains("SegmentControlRow::new")
        || panel.contains("LabeledSegments");
    assert!(has_shared_segment_row, "render_doc_print_panel must use shared SegmentControlRow / segment_control_row / LabeledSegments");

    for id in [
        "docx-print-subset-all",
        "docx-print-subset-odd",
        "docx-print-subset-even",
        "docx-print-duplex-one",
        "docx-print-duplex-long",
        "docx-print-duplex-short",
        "docx-print-duplex-manual",
    ] {
        assert!(panel.contains(id), "render_doc_print_panel must preserve segment id `{id}`");
        for (idx, line) in panel.lines().enumerate() {
            if line.contains(id) {
                assert!(
                    !line.contains("radio_button("),
                    "render_doc_print_panel line {} still builds `{id}` as a radio_button: {line}",
                    idx + 1
                );
            }
        }
    }

    // Dropdown for N-up
    let has_shared_dropdown = panel.contains("Dropdown::new(") || panel.contains("Dropdown::from_entries(");
    assert!(has_shared_dropdown, "render_doc_print_panel must use shared chrome::Dropdown for N-up");
    let has_shared_dropdown_row = panel.contains("dropdown_row(")
        || panel.contains("fit_dropdown_row(")
        || panel.contains("dropdown_row_scaled(")
        || panel.contains("control_row(");
    assert!(has_shared_dropdown_row, "render_doc_print_panel must wrap the N-up Dropdown in a shared *_row helper");
    assert!(panel.contains("\"docx-print-nup\""), "render_doc_print_panel must assign id `docx-print-nup` to the N-up Dropdown");
    for old_radio in [
        "docx-print-nup-1",
        "docx-print-nup-2",
        "docx-print-nup-4",
        "docx-print-nup-6",
        "docx-print-nup-8",
        "docx-print-nup-16",
    ] {
        assert!(
            !panel.contains(old_radio),
            "render_doc_print_panel must remove old N-up radio id `{old_radio}`"
        );
    }

    // Untouched controls (R6) remain present.
    for untouched in [
        "docx-print-range-all",
        "docx-print-range-current",
        "docx-print-range-selection",
        "docx-print-range-custom",
        "docx-print-copies",
        "docx-print-collate",
        "docx-print-page-border",
        "docx-print-opt-markup",
        "docx-print-opt-bg",
        "docx-print-opt-hidden",
    ] {
        assert!(panel.contains(untouched), "render_doc_print_panel must keep untouched control `{untouched}`");
    }
}

/// T4 (Baseline guard, active): All 19 languages define non-empty translations for every XLSX/DOCX print dialog
/// segment and dropdown label key, and XLSX margin preset names contain no parenthesized cm descriptions.
#[test]
fn k0245_k0246_t4_i18n_keys_complete_all_19_langs() {
    let xlsx_keys = [
        "_xlsx.normal",
        "_xlsx.wide",
        "_xlsx.narrow",
        "_xlsx.fit-to-1-page",
        "xlsx.scale-width-1",
        "xlsx.print-panel.scale-100",
    ];
    let docx_keys = [
        "docx.print-panel.subset.all",
        "docx.print-panel.subset.odd",
        "docx.print-panel.subset.even",
        "docx.print-panel.duplex.one-sided",
        "docx.print-panel.duplex.both-long",
        "docx.print-panel.duplex.both-short",
        "docx.print-panel.duplex.manual",
        "docx.print-panel.nup.1",
        "docx.print-panel.nup.2",
        "docx.print-panel.nup.4",
        "docx.print-panel.nup.6",
        "docx.print-panel.nup.8",
        "docx.print-panel.nup.16",
    ];

    for dir in all_lang_dirs() {
        let lang = dir.file_name().unwrap().to_string_lossy();
        let xlsx = load_tsv(&dir.join("xlsx.tsv"));
        for key in xlsx_keys {
            let val = xlsx.get(key).unwrap_or_else(|| panic!("{lang}/xlsx.tsv missing `{key}`"));
            assert!(!val.trim().is_empty(), "{lang}/xlsx.tsv `{key}` is empty");
        }
        for key in ["_xlsx.normal", "_xlsx.wide", "_xlsx.narrow"] {
            let val = &xlsx[key];
            for forbidden in ["(", ")", "（", "）", "cm", "mm"] {
                assert!(!val.contains(forbidden), "{lang}/xlsx.tsv `{key}` = {val:?} must not contain `{forbidden}`");
            }
        }
        let docx = load_tsv(&dir.join("docx.tsv"));
        for key in docx_keys {
            let val = docx.get(key).unwrap_or_else(|| panic!("{lang}/docx.tsv missing `{key}`"));
            assert!(!val.trim().is_empty(), "{lang}/docx.tsv `{key}` is empty");
        }
    }
}
