// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #417 Stage 1 GUI scenarios (T18, T19, T20, T22, T24):
//! - T18: Jumping to issues across body, table cells, header/footer (entering edit mode), collapsed headings,
//!   other sheets (XLSX), and other slides (PPTX).
//! - T19: Opening the exact same Accessibility Checker panel from every UI entry point across all 3 screens.
//! - T20: Fixing issues (alt text) + Undo/Redo roundtrip.
//! - T22 / T24: Light/dark theme readability, Japanese/English UI, and 0-issue clean state.

use ibis_doc_model::{Block, Command, FlowCommand, FlowPos, FlowRunKind, Link, ParaChange};
use ibis_formats::accessibility::{AccessibilityRuleId, IssueLocation, check_docx_accessibility};

use crate::docx::ext::*;
use crate::pptx::ext::*;
use crate::xlsx::ext::*;

use super::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue417_t18_jump_to_place_three_screens", t18_jump_to_place_three_screens),
        ("shell::issue417_t19_every_ui_entry_point", t19_every_ui_entry_point),
        ("shell::issue417_t20_fix_and_undo_three_screens", t20_fix_and_undo_three_screens),
        ("shell::issue417_t22_t24_keyboard_and_panel_look", t22_t24_keyboard_and_panel_look),
        ("shell::issue417_t36_pdf_standard_setting_field", t36_pdf_standard_setting_field),
        ("shell::issue417_t39_fix_contrast_three_screens", t39_fix_contrast_three_screens),
        ("shell::issue417_t40_new_table_default", t40_new_table_default),
        ("shell::issue417_t41_rows_do_not_split", t41_rows_do_not_split),
    ]
}

fn save_temp_docx_bytes(name: &str, bytes: &[u8]) -> String {
    let dir = crate::shell::scenario::scenario_dir("shell::issue417_fixtures");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path.to_string_lossy().into_owned()
}

fn save_temp_docx_t18(name: &str) -> String {
    let base = ibis_formats::markdown::import_markdown_to_docx_bytes(
        b"---\ntitle: T18 Jump Test\nlang: ja-JP\n---\n\n# \xe7\xac\xac1\xe7\xab\xa0 \xe6\xa6\x82\xe8\xa6\x81\n\n[click here](https://example.com/body)\n",
    )
    .expect("base docx");
    let mut opened = ibis_formats::save::open(base).expect("open base docx");
    {
        let doc = std::sync::Arc::make_mut(opened.presentation.flow.as_mut().expect("flow"));
        // Collapse Heading 1 so T18 can verify jumping to its hidden child expands it
        for b in &mut doc.body {
            if let Block::Paragraph(p) = b
                && ibis_doc_model::flow_command::heading_level(&doc.styles, p) == Some(1)
            {
                p.collapsed = true;
            }
        }
    }
    let bytes = opened
        .source
        .save(&opened.presentation, ibis_formats::save::SaveOptions::default())
        .expect("save temp docx");
    save_temp_docx_bytes(name, &bytes)
}

/// T18 (L2): Clicking/jumping to issues in DOCX (header entering header/footer mode, collapsed heading expanding), XLSX, PPTX.
fn t18_jump_to_place_three_screens() {
    // 1. DOCX: open a real .docx with a collapsed heading + child ambiguous link, then add a header ambiguous link
    let path = save_temp_docx_t18("t18_jump.docx");
    let mut s = Scenario::open(&path);
    s.size(1200., 800.);

    // Enter header editing, add an ambiguous link in the header, then exit header editing
    s.menu("docx.section.edit-header");
    s.settle();
    assert!(s.with(|e, _| e.is_header_footer_editing()), "entered header editing");
    s.update(|e, _, cx| {
        let h_para_id = e
            .flow()
            .and_then(|f| {
                f.header.iter().find_map(|b| match b {
                    Block::Paragraph(p) => Some(p.id),
                    _ => None,
                })
            })
            .expect("header paragraph created by edit-header");
        e.execute(
            vec![
                Command::Flow(FlowCommand::InsertText {
                    at: FlowPos::new(h_para_id, 0),
                    text: "こちら".into(),
                    format: None,
                }),
                Command::Flow(FlowCommand::SetLink {
                    from: FlowPos::new(h_para_id, 0),
                    to: FlowPos::new(h_para_id, 3),
                    link: Some(Link::Url("https://example.com/header".into())),
                }),
            ],
            cx,
        );
    });
    s.key("escape");
    s.settle();
    assert!(!s.with(|e, _| e.is_header_footer_editing()), "left header editing before jump");

    // Locate the loaded paragraph IDs (header + heading + child)
    let (header_para_id, heading_id, child_para_id) = s.with(|e, _| {
        let f = e.flow().expect("flow loaded");
        let report = check_docx_accessibility(f);
        let h_pos = report
            .issues
            .iter()
            .find_map(|i| match i.location {
                IssueLocation::Docx { part: ibis_formats::accessibility::DocxPart::Header, pos } => Some(pos.para),
                _ => None,
            })
            .expect("header issue detected");
        let b_pos = report
            .issues
            .iter()
            .find_map(|i| match i.location {
                IssueLocation::Docx { part: ibis_formats::accessibility::DocxPart::Body, pos } => Some(pos.para),
                _ => None,
            })
            .expect("body child issue detected");
        let h1_id = f
            .body
            .iter()
            .find_map(|b| match b {
                Block::Paragraph(p) if ibis_doc_model::flow_command::heading_level(&f.styles, p) == Some(1) => Some(p.id),
                _ => None,
            })
            .expect("heading 1 present");
        (h_pos, h1_id, b_pos)
    });

    // Collapse Heading 1 via FlowCommand so T18 verifies jumping to its hidden child expands it
    s.update(|e, _, cx| {
        e.execute(
            vec![Command::Flow(FlowCommand::SetParagraphFormat {
                first: heading_id,
                last: heading_id,
                change: ParaChange::Collapsed(true),
            })],
            cx,
        );
    });
    s.settle();

    let is_heading_collapsed = |s: &mut Scenario| {
        s.with(|e, _| {
            e.flow()
                .and_then(|f| {
                    f.body.iter().find_map(|b| match b {
                        Block::Paragraph(p) if p.id == heading_id => Some(p.collapsed),
                        _ => None,
                    })
                })
                .unwrap_or(false)
        })
    };
    assert!(is_heading_collapsed(&mut s), "heading collapsed before jump");

    s.menu("review.accessibility-check");
    s.settle();

    // Jump to header issue -> enters header/footer editing mode
    s.update(|e, _, cx| {
        e.jump_to_accessibility_issue(FlowPos::new(header_para_id, 0), cx);
    });
    s.settle();
    assert!(
        s.with(|e, _| e.is_header_footer_editing()),
        "T18 DOCX: jumping to header issue must enter header/footer editing mode"
    );

    // Jump to paragraph under collapsed heading -> expands collapsed heading
    s.update(|e, _, cx| {
        e.jump_to_accessibility_issue(FlowPos::new(child_para_id, 0), cx);
    });
    s.settle();
    assert!(
        !is_heading_collapsed(&mut s),
        "T18 DOCX: jumping to hidden paragraph under collapsed heading must expand it"
    );
    drop(s);

    // 2. XLSX: jump switches sheet & selects target
    let mut sx = Scenario::open("test/editing/xlsx-sales.xlsx");
    sx.size(1200., 800.);
    sx.menu("review.accessibility-check");
    sx.settle();
    assert!(sx.with(|e, _| e.xlsx_accessibility_issue_count()) > 0, "T18 XLSX: expected issues on sales workbook");
    sx.update(|e, _, cx| e.jump_to_xlsx_accessibility_issue(0, cx));
    sx.settle();
    assert_eq!(sx.with(|e, _| e.xlsx_accessibility_selected()), Some(0));
    drop(sx);

    // 3. PPTX: jump switches slide & selects shape
    let mut sp = Scenario::open("test/editing/pptx-plan.pptx");
    sp.size(1200., 800.);
    sp.menu("review.accessibility-check");
    sp.settle();
    assert!(sp.with(|e, _| e.pptx_accessibility_issue_count()) > 0, "T18 PPTX: expected issues on plan presentation");
    sp.update(|e, _, cx| e.jump_to_pptx_accessibility_issue(0, cx));
    sp.settle();
    assert_eq!(sp.with(|e, _| e.pptx_accessibility_selected()), Some(0));
}

/// T19 (L3): Every UI entry point (`review.accessibility-check`, `tools.accessibility`) opens the same single panel on all 3 screens.
fn t19_every_ui_entry_point() {
    for (file, kind) in [
        ("test/editing/docx-report.docx", "docx"),
        ("test/editing/xlsx-sales.xlsx", "xlsx"),
        ("test/editing/pptx-plan.pptx", "pptx"),
    ] {
        let mut s = Scenario::open(file);
        s.size(1200., 800.);
        for cmd in ["review.accessibility-check", "tools.accessibility"] {
            s.update(|e, w, cx| e.close_right_pane(w, cx));
            s.settle();
            s.menu(cmd);
            s.settle();
            assert!(s.with(|e, _| e.sidebar_open), "{kind} via {cmd}: sidebar must open");
            let open = match kind {
                "docx" => s.with(|e, _| e.is_accessibility_panel_open()),
                "xlsx" => s.with(|e, _| e.is_xlsx_accessibility_panel_open()),
                "pptx" => s.with(|e, _| e.is_pptx_accessibility_panel_open()),
                _ => unreachable!(),
            };
            assert!(open, "{kind} via {cmd}: accessibility panel must be active");
        }
    }
}

/// T20 (L5): Fixing an issue clears it; Undo restores it; Redo clears it again.
fn t20_fix_and_undo_three_screens() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.menu("review.accessibility-check");
    s.settle();

    let alt_pos = s
        .with(|e, _| {
            check_docx_accessibility(e.flow().unwrap())
                .issues
                .into_iter()
                .find_map(|i| match (i.rule, i.location) {
                    (AccessibilityRuleId::MissingAltText, IssueLocation::Docx { pos, .. }) => Some(pos),
                    _ => None,
                })
        })
        .expect("report has at least one picture missing alt text");

    // Jump to missing-alt picture & fix alt text via FlowCommand::SetPictureLook (Undo/Redo 1-step)
    s.update(|e, _, cx| {
        e.jump_to_accessibility_issue(alt_pos, cx);
        let flow = e.flow().unwrap();
        let mut look = ibis_doc_model::flow_command::paragraph(flow, alt_pos.para)
            .and_then(|p| {
                let mut off = 0usize;
                for r in &p.runs {
                    if off == alt_pos.offset
                        && let FlowRunKind::Picture { look, .. } = &r.kind
                    {
                        return Some(look.clone());
                    }
                    off += r.len();
                }
                None
            })
            .expect("picture run at alt_pos");
        look.alt_text.title = "四半期売上グラフ".into();
        e.execute(vec![Command::Flow(FlowCommand::SetPictureLook { at: alt_pos, look })], cx);
    });
    s.settle();
    s.menu("review.accessibility-check");
    s.settle();

    let has_missing_at = |s: &mut Scenario| {
        s.with(|e, _| {
            check_docx_accessibility(e.flow().unwrap())
                .issues
                .iter()
                .any(|i| {
                    i.rule == AccessibilityRuleId::MissingAltText
                        && matches!(i.location, IssueLocation::Docx { pos, .. } if pos == alt_pos)
                })
        })
    };

    assert!(!has_missing_at(&mut s), "T20: fixed alt text issue must disappear");

    // Undo -> issue returns
    s.key("cmd-z");
    s.settle();
    assert!(has_missing_at(&mut s), "T20: Undo must restore the missing alt text issue");

    // Redo -> issue disappears again
    s.key("cmd-shift-z");
    s.settle();
    assert!(!has_missing_at(&mut s), "T20: Redo must clear the issue again");
}

/// T22 / T24 (L7 / L8): Light & dark theme rendering across 3 screens + 0-issue clean DOCX state.
fn t22_t24_keyboard_and_panel_look() {
    for file in [
        "test/editing/docx-report.docx",
        "test/editing/xlsx-sales.xlsx",
        "test/editing/pptx-plan.pptx",
    ] {
        let mut s = Scenario::open(file);
        s.size(1200., 800.);
        s.menu("review.accessibility-check");
        s.settle();

        for dark in [false, true] {
            s.with_app(move |cx| crate::shell::palette::force(dark, cx));
            s.settle();
            assert!(s.with(|e, _| e.sidebar_open), "{file} dark={dark}: panel stays open");
        }
        s.with_app(|cx| crate::shell::palette::force(false, cx));
        s.settle();
    }

    // Verify 0-issue passed state on a clean Markdown-derived DOCX
    let md = "---\ntitle: Clean Document\nlang: en-US\n---\n\n# Overview\n\nAccessible body paragraph.\n";
    let clean_bytes = ibis_formats::markdown::import_markdown_to_docx_bytes(md.as_bytes()).expect("md to docx");
    let clean_path = save_temp_docx_bytes("t24_clean.docx", &clean_bytes);
    let mut clean = Scenario::open(&clean_path);
    clean.size(1200., 800.);
    clean.menu("review.accessibility-check");
    clean.settle();
    assert!(
        clean.with(|e, _| check_docx_accessibility(e.flow().unwrap()).issues.is_empty()),
        "T24: clean document must have 0 accessibility issues"
    );
}

/// T36 (P2 / D11): `app.export.pdf-standard` dropdown_row setting in Settings > Save,
/// persistence across writes & reload, canonical validation, and light/dark theme rendering.
fn t36_pdf_standard_setting_field() {
    use crate::shell::settings_dialog::{
        CATEGORY_SAVE, EXPORT_PDF_STANDARD_KEY, export_pdf_standard, set_export_pdf_standard,
    };

    struct IsolatedSettings(std::path::PathBuf);
    impl IsolatedSettings {
        fn new() -> Self {
            let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/test-issue417-t36-settings");
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("create isolated settings dir");
            // SAFETY: scenarios execute sequentially on the main thread.
            unsafe { std::env::set_var("IBIS_SETTINGS_DIR", &dir) };
            crate::shell::qat::reload();
            Self(dir)
        }
    }
    impl Drop for IsolatedSettings {
        fn drop(&mut self) {
            // SAFETY: scenarios execute sequentially on the main thread.
            unsafe { std::env::remove_var("IBIS_SETTINGS_DIR") };
            crate::shell::qat::reload();
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    let _iso = IsolatedSettings::new();
    assert_eq!(export_pdf_standard(), "pdf", "default on fresh settings must be pdf");

    set_export_pdf_standard("pdf-ua-1");
    assert_eq!(export_pdf_standard(), "pdf-ua-1");
    assert_eq!(
        crate::shell::settings::get(EXPORT_PDF_STANDARD_KEY).as_deref(),
        Some("pdf-ua-1")
    );

    // Reload from disk to confirm persistence across restarts
    crate::shell::qat::reload();
    assert_eq!(export_pdf_standard(), "pdf-ua-1", "persisted pdf-ua-1 must survive reload");

    set_export_pdf_standard("pdfa-2a");
    assert_eq!(export_pdf_standard(), "pdfa-2a");

    // Bogus values fall back cleanly to "pdf"
    set_export_pdf_standard("invalid-standard");
    assert_eq!(export_pdf_standard(), "pdf");

    // Open Settings > Save in both light and dark modes and confirm dropdown_row renders cleanly
    let _probe = crate::shell::scenario::button_probe::Probe::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.update(|e, window, cx| e.open_settings(CATEGORY_SAVE, window, cx));
    s.settle();
    for dark in [false, true] {
        s.with_app(move |cx| crate::shell::palette::force(dark, cx));
        s.settle();
        assert!(
            crate::shell::scenario::button_probe::bounds("settings-export-pdf-standard").is_some(),
            "T36 dark={dark}: settings-export-pdf-standard dropdown_row must be drawn"
        );
    }
    s.with_app(|cx| crate::shell::palette::force(false, cx));
    s.settle();
}

/// T39 (A8 / D8): Fix contrast across all 3 screens (DOCX, XLSX, PPTX) for text color, colored fills,
/// table borders, and shape strokes — preserving theme color references and supporting Undo/Redo.
fn t39_fix_contrast_three_screens() {
    use ibis_doc_model::flow::FlowThemeColor;
    use ibis_doc_model::flow_command::RunChange;
    use ibis_doc_model::sheet::{Border, BorderLine, CellRange, ThemeColor as SheetThemeColor};
    use ibis_doc_model::theme_color::{ThemeRef, ThemeSlot};
    use ibis_doc_model::{
        AutoShape, CellBorders, Color, Edge, EmuRect, Fill, Geometry, Rgb, Shape, ShapeId,
        ShapeKind, SheetCommand, Stroke, StyleChange, Table, TableCell, TableRow,
        TableStyleOptions, TextBody, TextStyle,
    };
    use ibis_formats::accessibility::{
        check_pptx_accessibility, check_xlsx_accessibility, contrast_ratio,
    };

    // --- 1. DOCX: raw RGB text + theme-colored text + cell fill + low-contrast table border ---
    {
        let md = "---\ntitle: T39 DOCX Contrast\nlang: en-US\n---\n\n\
                  # Heading\n\n\
                  Muted RGB paragraph.\n\n\
                  Muted Theme paragraph.\n\n\
                  | Col A | Col B |\n\
                  | --- | --- |\n\
                  | Dark cell | Value |\n";
        let bytes = ibis_formats::markdown::import_markdown_to_docx_bytes(md.as_bytes()).unwrap();
        let path = save_temp_docx_bytes("t39_contrast.docx", &bytes);
        let mut s = Scenario::open(&path);
        s.size(1200., 800.);

        // Apply low-contrast raw RGB, low-contrast FlowThemeColor, dark cell fill with dark text, and faint table border
        let (p_rgb, p_theme, table_id) = s.with(|e, _| {
            let flow = e.flow().unwrap();
            let mut p_rgb = 0;
            let mut p_theme = 0;
            let mut tid = 0;
            for b in &flow.body {
                match b {
                    Block::Paragraph(p) if p.text().contains("Muted RGB") => p_rgb = p.id,
                    Block::Paragraph(p) if p.text().contains("Muted Theme") => p_theme = p.id,
                    Block::Table(t) => tid = t.id,
                    _ => {}
                }
            }
            (p_rgb, p_theme, tid)
        });
        assert!(p_rgb > 0 && p_theme > 0 && table_id > 0);

        s.update(|e, _, cx| {
            let flow = e.flow().unwrap().clone();
            let len_rgb = ibis_doc_model::flow_command::paragraph(&flow, p_rgb).unwrap().len();
            let len_th = ibis_doc_model::flow_command::paragraph(&flow, p_theme).unwrap().len();
            let theme = e.presentation().theme_colors.clone();
            let ftc = FlowThemeColor::new("accent4", Some("60"), None::<String>);
            let ftc_rgb = ftc.resolve(&theme).unwrap_or(Rgb(0xFFE080));
            let (container, tbl_idx) = ibis_doc_model::flow_command::locate(&flow, table_id).unwrap();
            let Block::Table(orig_tbl) = ibis_doc_model::flow_command::blocks(&flow, container).unwrap()[tbl_idx].clone() else {
                unreachable!()
            };
            let mut tbl = orig_tbl;
            for slot in &mut tbl.borders {
                if let Some(Some(b)) = slot {
                    b.color = Rgb(0xE0E0E0);
                }
            }
            tbl.resolve_borders();
            e.execute(
                vec![
                    Command::Flow(FlowCommand::SetRunFormat {
                        from: FlowPos::new(p_rgb, 0),
                        to: FlowPos::new(p_rgb, len_rgb),
                        change: RunChange::Color(Rgb(0xAAAAAA)),
                    }),
                    Command::Flow(FlowCommand::SetRunFormat {
                        from: FlowPos::new(p_theme, 0),
                        to: FlowPos::new(p_theme, len_th),
                        change: RunChange::ThemeColor { color: ftc_rgb, theme_color: ftc },
                    }),
                    Command::Flow(FlowCommand::ReplaceBlockRange {
                        container,
                        index: tbl_idx,
                        remove: 1,
                        blocks: vec![Block::Table(tbl)],
                    }),
                ],
                cx,
            );
        });
        s.settle();
        s.menu("review.accessibility-check");
        s.settle();

        let initial_issues = s.with(|e, _| check_docx_accessibility(e.flow().unwrap()).issues);
        let contrast_issues: Vec<_> = initial_issues
            .iter()
            .filter(|i| {
                matches!(
                    i.rule,
                    AccessibilityRuleId::InsufficientContrast
                        | AccessibilityRuleId::InsufficientNonTextContrast
                )
            })
            .cloned()
            .collect();
        assert!(
            contrast_issues.len() >= 3,
            "T39 DOCX: expected >= 3 contrast issues (rgb text, theme text, table border), got {}",
            contrast_issues.len()
        );

        // Fix each contrast issue via the panel action
        for issue in &contrast_issues {
            if let IssueLocation::Docx { pos, .. } = issue.location {
                let fixed = s.update(|e, _, cx| e.fix_docx_accessibility_contrast(pos, issue.rule, cx));
                assert!(fixed, "T39 DOCX: fix_docx_accessibility_contrast must succeed for {:?}", issue.rule);
                s.settle();
            }
        }

        // Verify all DOCX contrast issues are resolved AND theme color stayed a FlowThemeColor!
        let remaining = s.with(|e, _| {
            let flow = e.flow().unwrap();
            let p_th = ibis_doc_model::flow_command::paragraph(flow, p_theme).unwrap();
            let first_run = p_th.runs.first().unwrap();
            assert!(
                first_run.format.theme_color.is_some(),
                "T39 DOCX: theme-colored run must keep FlowThemeColor after contrast fix"
            );
            assert!(
                contrast_ratio(first_run.style.color, Rgb::WHITE) >= 4.5,
                "T39 DOCX: fixed theme run must meet >= 4.5:1"
            );
            check_docx_accessibility(flow)
                .issues
                .into_iter()
                .filter(|i| {
                    matches!(
                        i.rule,
                        AccessibilityRuleId::InsufficientContrast
                            | AccessibilityRuleId::InsufficientNonTextContrast
                    )
                })
                .count()
        });
        assert_eq!(remaining, 0, "T39 DOCX: 0 contrast issues must remain after fix");

        // Undo last contrast fix -> issue reappears; Redo -> clears again
        s.key("cmd-z");
        s.settle();
        let after_undo = s.with(|e, _| {
            check_docx_accessibility(e.flow().unwrap())
                .issues
                .into_iter()
                .filter(|i| {
                    matches!(
                        i.rule,
                        AccessibilityRuleId::InsufficientContrast
                            | AccessibilityRuleId::InsufficientNonTextContrast
                    )
                })
                .count()
        });
        assert!(after_undo >= 1, "T39 DOCX: Undo must restore the contrast issue");
        s.key("cmd-shift-z");
        s.settle();
        let after_redo = s.with(|e, _| {
            check_docx_accessibility(e.flow().unwrap())
                .issues
                .into_iter()
                .filter(|i| {
                    matches!(
                        i.rule,
                        AccessibilityRuleId::InsufficientContrast
                            | AccessibilityRuleId::InsufficientNonTextContrast
                    )
                })
                .count()
        });
        assert_eq!(after_redo, 0, "T39 DOCX: Redo must re-apply the contrast fix");
    }

    // --- 2. XLSX: cell RGB text + dark fill text + SheetThemeColor cell + faint cell border ---
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 800.);
        let sheet_id = s.with(|e, _| e.presentation().slides[0].id);
        let r_a1 = CellRange { first_row: 0, last_row: 0, first_column: 0, last_column: 0 };
        let r_b1 = CellRange { first_row: 0, last_row: 0, first_column: 1, last_column: 1 };
        let r_c1 = CellRange { first_row: 0, last_row: 0, first_column: 2, last_column: 2 };

        s.update(|e, _, cx| {
            let theme = e
                .presentation()
                .workbook
                .as_ref()
                .filter(|w| !w.theme_colors.is_empty())
                .map(|w| w.theme_colors.clone())
                .unwrap_or_else(|| e.presentation().theme_colors.clone());
            let tc = SheetThemeColor { index: 7, tint: 400_000 };
            let tc_rgb = tc.resolve(&theme).unwrap_or(Rgb(0xFFE080));
            e.execute(
                vec![Command::Batch(vec![
                    // Ensure A1, B1, C1 all have non-empty text
                    Command::Sheet(SheetCommand::SetCells {
                        sheet: sheet_id,
                        edits: vec![
                            ibis_doc_model::CellEdit { row: 0, column: 0, input: ibis_doc_model::CellInput::Value(ibis_doc_model::CellValue::Text("DarkFillCell".into())) },
                            ibis_doc_model::CellEdit { row: 0, column: 1, input: ibis_doc_model::CellInput::Value(ibis_doc_model::CellValue::Text("ThemeCell".into())) },
                            ibis_doc_model::CellEdit { row: 0, column: 2, input: ibis_doc_model::CellInput::Value(ibis_doc_model::CellValue::Text("BorderCell".into())) },
                        ],
                    }),
                    // A1: normal 11pt text on dark fill + low-contrast dark text
                    Command::Sheet(SheetCommand::SetFormat {
                        sheet: sheet_id,
                        ranges: vec![r_a1],
                        change: StyleChange::FontSize(1100),
                    }),
                    Command::Sheet(SheetCommand::SetFormat {
                        sheet: sheet_id,
                        ranges: vec![r_a1],
                        change: StyleChange::Bold(false),
                    }),
                    Command::Sheet(SheetCommand::SetFormat {
                        sheet: sheet_id,
                        ranges: vec![r_a1],
                        change: StyleChange::Fill(Some(Rgb(0x1E3A5F))),
                    }),
                    Command::Sheet(SheetCommand::SetFormat {
                        sheet: sheet_id,
                        ranges: vec![r_a1],
                        change: StyleChange::Color(Rgb(0x284B70)),
                    }),
                    // B1: light SheetThemeColor on white
                    Command::Sheet(SheetCommand::SetFormat {
                        sheet: sheet_id,
                        ranges: vec![r_b1],
                        change: StyleChange::Fill(Some(Rgb::WHITE)),
                    }),
                    Command::Sheet(SheetCommand::SetFormat {
                        sheet: sheet_id,
                        ranges: vec![r_b1],
                        change: StyleChange::ColorTheme(tc_rgb, tc),
                    }),
                    // C1: faint explicit cell border on white
                    Command::Sheet(SheetCommand::SetFormat {
                        sheet: sheet_id,
                        ranges: vec![r_c1],
                        change: StyleChange::Fill(Some(Rgb::WHITE)),
                    }),
                    Command::Sheet(SheetCommand::SetFormat {
                        sheet: sheet_id,
                        ranges: vec![r_c1],
                        change: StyleChange::Border(
                            Edge::Bottom,
                            Some(Border { line: BorderLine::Thin, color: Rgb(0xE0E0E0) }),
                        ),
                    }),
                ])],
                cx,
            );
        });
        s.settle();
        s.menu("review.accessibility-check");
        s.settle();

        // Fix A1 text, B1 theme text, and C1 border through the XLSX Accessibility panel
        for (target_cell, target_rule) in [
            ((0u32, 0u32), AccessibilityRuleId::InsufficientContrast),
            ((0u32, 1u32), AccessibilityRuleId::InsufficientContrast),
            ((0u32, 2u32), AccessibilityRuleId::InsufficientNonTextContrast),
        ] {
            let idx = s.with(|e, _| e.find_xlsx_accessibility_issue(sheet_id, Some(target_cell), None, target_rule));
            let idx = idx.unwrap_or_else(|| {
                panic!("T39 XLSX: expected {target_rule:?} issue at cell {target_cell:?}")
            });
            let ok = s.update(|e, _, cx| e.fix_xlsx_accessibility_contrast(idx, cx));
            assert!(ok, "T39 XLSX: fix_xlsx_accessibility_contrast failed for {target_cell:?}");
            s.settle();
        }

        // Verify all 3 cells meet contrast AND B1 kept its SheetThemeColor!
        s.with(|e, _| {
            let slide = e.presentation().slides.iter().find(|sl| sl.id == sheet_id).unwrap();
            let sheet = ibis_doc_model::sheet_calc::sheet_of_slide(slide).unwrap();
            let style_b1 = &sheet.styles[sheet.cell(0, 1).unwrap().style as usize];
            assert!(
                style_b1.color_theme.is_some(),
                "T39 XLSX: theme-colored cell B1 must preserve SheetThemeColor"
            );
            assert!(
                contrast_ratio(style_b1.color, Rgb::WHITE) >= 4.5,
                "T39 XLSX: B1 fixed contrast >= 4.5:1"
            );
            let style_a1 = &sheet.styles[sheet.cell(0, 0).unwrap().style as usize];
            assert!(
                contrast_ratio(style_a1.color, style_a1.fill.unwrap_or(Rgb::WHITE)) >= 4.5,
                "T39 XLSX: A1 on dark fill fixed contrast >= 4.5:1"
            );
            let style_c1 = &sheet.styles[sheet.cell(0, 2).unwrap().style as usize];
            let b_c1 = style_c1.bottom.as_ref().unwrap();
            assert!(
                contrast_ratio(b_c1.color, Rgb::WHITE) >= 3.0,
                "T39 XLSX: C1 border fixed contrast >= 3.0:1"
            );
            let report = check_xlsx_accessibility(e.presentation());
            assert!(
                !report.issues.iter().any(|i| matches!(
                    (&i.location, i.rule),
                    (IssueLocation::Xlsx { cell: Some((0, 0 | 1)), .. }, AccessibilityRuleId::InsufficientContrast)
                    | (IssueLocation::Xlsx { cell: Some((0, 2)), .. }, AccessibilityRuleId::InsufficientNonTextContrast)
                )),
                "T39 XLSX: fixed cells must have 0 remaining contrast issues"
            );
        });

        // Undo C1 border fix -> issue returns; Redo -> clears again
        s.key("cmd-z");
        s.settle();
        assert!(
            s.with(|e, _| {
                check_xlsx_accessibility(e.presentation()).issues.iter().any(|i| matches!(
                    (&i.location, i.rule),
                    (IssueLocation::Xlsx { cell: Some((0, 2)), .. }, AccessibilityRuleId::InsufficientNonTextContrast)
                ))
            }),
            "T39 XLSX: Undo must restore the C1 border contrast issue"
        );
        s.key("cmd-shift-z");
        s.settle();
        assert!(
            !s.with(|e, _| {
                check_xlsx_accessibility(e.presentation()).issues.iter().any(|i| matches!(
                    (&i.location, i.rule),
                    (IssueLocation::Xlsx { cell: Some((0, 2)), .. }, AccessibilityRuleId::InsufficientNonTextContrast)
                ))
            }),
            "T39 XLSX: Redo must re-apply the C1 border contrast fix"
        );
    }

    // --- 3. PPTX: theme-colored shape text + faint shape stroke + faint table cell text & border ---
    {
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        s.size(1200., 800.);
        let slide_id = s.with(|e, _| e.presentation().slides[0].id);
        let sh_theme = ShapeId(94171);
        let sh_table = ShapeId(94172);

        s.update(|e, _, cx| {
            let theme = e.presentation().theme_colors.clone();
            let tr = ThemeRef::with_brightness(ThemeSlot::Accent4, 0.45).unwrap();
            let tr_col = tr.resolve(&theme).unwrap_or_else(|| Color::opaque(Rgb(0xFFE8A0)));
            let mut text_style = TextStyle::default();
            text_style.font_size = 1200; // 12pt normal text -> 4.5:1 threshold
            text_style.color = tr_col.rgb;
            text_style.color_theme = tr_col.theme.or(Some(tr));
            let mut auto = AutoShape::new(
                Geometry::Rect,
                Fill::Solid(Color::opaque(Rgb::WHITE)),
                Some(Stroke::solid(Color::opaque(Rgb(0xE0E0E0)), 12_700)),
            );
            auto.text = Some(TextBody::plain("Low contrast theme label", text_style));
            let shape1 = Shape::new(
                sh_theme,
                EmuRect::new(500_000, 500_000, 3_000_000, 600_000),
                ShapeKind::Auto(auto),
            );

            let mut tbl_text_style = TextStyle::default();
            tbl_text_style.color = Rgb(0xCCCCCC);
            let mut borders = CellBorders::default();
            borders.bottom = Some(Stroke::solid(Color::opaque(Rgb(0xE0E0E0)), 12_700));
            let tbl = Table {
                columns: vec![2_000_000],
                rows: vec![TableRow {
                    height: 400_000,
                    cells: vec![TableCell {
                        text: TextBody::plain("Muted table text", tbl_text_style),
                        fill: Fill::Solid(Color::opaque(Rgb::WHITE)),
                        borders,
                        column_span: 1,
                        row_span: 1,
                        merged: false,
                    }],
                    source: None,
                }],
                column_sources: Vec::new(),
                style_options: TableStyleOptions { first_row: true, ..Default::default() },
                style_id: None,
                right_to_left: false,
            };
            let shape2 = Shape::new(
                sh_table,
                EmuRect::new(500_000, 1_400_000, 2_000_000, 400_000),
                ShapeKind::Table(Box::new(tbl)),
            );

            let insert_idx = e.presentation().slides[0].shapes.len();
            e.execute(
                vec![Command::InsertShape {
                    slide: slide_id,
                    shapes: vec![(insert_idx, shape1), (insert_idx + 1, shape2)],
                }],
                cx,
            );
        });
        s.settle();
        s.menu("review.accessibility-check");
        s.settle();

        for (sid, rule) in [
            (sh_theme, AccessibilityRuleId::InsufficientContrast),
            (sh_theme, AccessibilityRuleId::InsufficientNonTextContrast),
            (sh_table, AccessibilityRuleId::InsufficientContrast),
            (sh_table, AccessibilityRuleId::InsufficientNonTextContrast),
        ] {
            let idx = s.with(|e, _| e.find_pptx_accessibility_issue(slide_id, Some(sid), rule));
            let idx = idx.unwrap_or_else(|| panic!("T39 PPTX: expected {rule:?} on {sid:?}"));
            let ok = s.update(|e, _, cx| e.fix_pptx_accessibility_contrast(idx, cx));
            assert!(ok, "T39 PPTX: fix_pptx_accessibility_contrast failed for {sid:?} {rule:?}");
            s.settle();
        }

        // Verify all 4 resolved AND theme shape preserved its ThemeRef!
        s.with(|e, _| {
            let slide = e.presentation().slides.iter().find(|sl| sl.id == slide_id).unwrap();
            let s1 = slide.shapes.iter().find(|sh| sh.id == sh_theme).unwrap();
            let tb1 = s1.text_body().unwrap();
            let run1 = &tb1.paragraphs[0].runs[0];
            assert!(
                run1.style.color_theme.is_some(),
                "T39 PPTX: theme-colored shape run must preserve ThemeRef"
            );
            let col1 = run1.style.color.unwrap_or(tb1.style.color);
            assert!(contrast_ratio(col1, Rgb::WHITE) >= 4.5, "T39 PPTX: shape text >= 4.5:1");
            let report = check_pptx_accessibility(e.presentation());
            assert!(
                !report.issues.iter().any(|i| matches!(
                    (&i.location, i.rule),
                    (
                        IssueLocation::Pptx { shape_id: Some(id), .. },
                        AccessibilityRuleId::InsufficientContrast | AccessibilityRuleId::InsufficientNonTextContrast
                    ) if *id == sh_theme || *id == sh_table
                )),
                "T39 PPTX: 0 contrast issues must remain on fixed shapes"
            );
        });

        // Undo last fix -> issue returns; Redo -> clears again
        s.key("cmd-z");
        s.settle();
        assert!(
            s.with(|e, _| {
                check_pptx_accessibility(e.presentation()).issues.iter().any(|i| matches!(
                    (&i.location, i.rule),
                    (IssueLocation::Pptx { shape_id: Some(id), .. }, AccessibilityRuleId::InsufficientNonTextContrast) if *id == sh_table
                ))
            }),
            "T39 PPTX: Undo must restore table border contrast issue"
        );
        s.key("cmd-shift-z");
        s.settle();
        assert!(
            !s.with(|e, _| {
                check_pptx_accessibility(e.presentation()).issues.iter().any(|i| matches!(
                    (&i.location, i.rule),
                    (IssueLocation::Pptx { shape_id: Some(id), .. }, AccessibilityRuleId::InsufficientNonTextContrast) if *id == sh_table
                ))
            }),
            "T39 PPTX: Redo must re-apply table border contrast fix"
        );
    }
}

/// T40 (A6 / D7): Insert > Table defaults remain unchanged (DOCX: `row.header == false`, flagged by Lint
/// and fixed via one-click Header Row action with Undo/Redo; PPTX: keeps `first_row == true` default and
/// fixes `first_row == false` via panel action with Undo/Redo).
fn t40_new_table_default() {
    use ibis_formats::accessibility::check_pptx_accessibility;

    // 1. DOCX: insert_table keeps `row.header == false` (D7), Lint flags it, panel fix enables `w:tblHeader`, Undo/Redo works
    {
        let md = "---\ntitle: T40 Table Default\nlang: en-US\n---\n\n# Overview\n\nInsert below.\n";
        let bytes = ibis_formats::markdown::import_markdown_to_docx_bytes(md.as_bytes()).unwrap();
        let path = save_temp_docx_bytes("t40_docx.docx", &bytes);
        let mut s = Scenario::open(&path);
        s.size(1200., 800.);
        s.update(|e, _, cx| e.insert_table(3, 2, cx));
        s.settle();

        let (table_header_before, table_issue_pos) = s.with(|e, _| {
            let flow = e.flow().unwrap();
            let tbl = flow
                .body
                .iter()
                .find_map(|b| match b {
                    Block::Table(t) => Some(t),
                    _ => None,
                })
                .expect("inserted table");
            let issue_pos = check_docx_accessibility(flow)
                .issues
                .into_iter()
                .find_map(|i| match (i.rule, i.location) {
                    (AccessibilityRuleId::MissingTableHeader, IssueLocation::Docx { pos, .. }) => Some(pos),
                    _ => None,
                });
            (tbl.rows[0].header, issue_pos)
        });
        assert!(!table_header_before, "T40 (D7): newly inserted DOCX table must keep row[0].header == false");
        let pos = table_issue_pos.expect("T40 (D7): Lint must flag MissingTableHeader on newly inserted DOCX table");

        // Fix via Accessibility panel action
        let fixed = s.update(|e, _, cx| e.fix_docx_accessibility_table_header(pos, cx));
        assert!(fixed, "T40 DOCX: fix_docx_accessibility_table_header must succeed");
        s.settle();
        assert!(
            s.with(|e, _| {
                let flow = e.flow().unwrap();
                let tbl = flow.body.iter().find_map(|b| match b { Block::Table(t) => Some(t), _ => None }).unwrap();
                tbl.rows[0].header
                    && !check_docx_accessibility(flow)
                        .issues
                        .iter()
                        .any(|i| i.rule == AccessibilityRuleId::MissingTableHeader)
            }),
            "T40 DOCX: header row enabled and MissingTableHeader cleared"
        );

        // Undo restores header == false & issue returns; Redo re-enables header
        s.key("cmd-z");
        s.settle();
        assert!(
            s.with(|e, _| {
                check_docx_accessibility(e.flow().unwrap())
                    .issues
                    .iter()
                    .any(|i| i.rule == AccessibilityRuleId::MissingTableHeader)
            }),
            "T40 DOCX: Undo must restore MissingTableHeader"
        );
        s.key("cmd-shift-z");
        s.settle();
        assert!(
            !s.with(|e, _| {
                check_docx_accessibility(e.flow().unwrap())
                    .issues
                    .iter()
                    .any(|i| i.rule == AccessibilityRuleId::MissingTableHeader)
            }),
            "T40 DOCX: Redo must clear MissingTableHeader again"
        );
    }

    // 2. PPTX: TableStyleOptions::default() keeps first_row == true (PowerPoint default), and when disabled
    // Lint flags MissingTableHeader and enable_accessibility_issue_table_header fixes it with Undo/Redo
    let mut ps = Scenario::open("test/editing/pptx-plan.pptx");
    ps.size(1200., 800.);
    let slide_id = ps.with(|e, _| e.presentation().slides[0].id);
    let tbl_id = ibis_doc_model::ShapeId(94179);
    assert!(
        ibis_doc_model::TableStyleOptions::default().first_row,
        "T40 PPTX: default TableStyleOptions keeps first_row == true"
    );
    ps.update(|e, _, cx| {
        use ibis_doc_model::{CellBorders, EmuRect, Fill, Shape, ShapeKind, Table, TableCell, TableRow, TableStyleOptions, TextBody, TextStyle};
        let tbl = Table {
            columns: vec![1_500_000, 1_500_000],
            rows: vec![TableRow {
                height: 400_000,
                cells: vec![
                    TableCell { text: TextBody::plain("A", TextStyle::default()), fill: Fill::None, borders: CellBorders::default(), column_span: 1, row_span: 1, merged: false },
                    TableCell { text: TextBody::plain("B", TextStyle::default()), fill: Fill::None, borders: CellBorders::default(), column_span: 1, row_span: 1, merged: false },
                ],
                source: None,
            }],
            column_sources: Vec::new(),
            style_options: TableStyleOptions { first_row: false, ..Default::default() },
            style_id: None,
            right_to_left: false,
        };
        let insert_idx = e.presentation().slides[0].shapes.len();
        e.execute(
            vec![Command::InsertShape {
                slide: slide_id,
                shapes: vec![(insert_idx, Shape::new(tbl_id, EmuRect::new(400_000, 400_000, 3_000_000, 400_000), ShapeKind::Table(Box::new(tbl))))],
            }],
            cx,
        );
    });
    ps.settle();
    ps.menu("review.accessibility-check");
    ps.settle();
    let idx = ps.with(|e, _| {
        e.find_pptx_accessibility_issue(slide_id, Some(tbl_id), AccessibilityRuleId::MissingTableHeader)
    });
    let idx = idx.expect("T40 PPTX: MissingTableHeader must be reported when first_row == false");
    ps.update(|e, _, cx| e.enable_accessibility_issue_table_header(idx, cx));
    ps.settle();
    assert!(
        !ps.with(|e, _| {
            check_pptx_accessibility(e.presentation()).issues.iter().any(|i| matches!(
                (&i.location, i.rule),
                (IssueLocation::Pptx { shape_id: Some(id), .. }, AccessibilityRuleId::MissingTableHeader) if *id == tbl_id
            ))
        }),
        "T40 PPTX: MissingTableHeader must disappear after enable_accessibility_issue_table_header"
    );
    ps.key("cmd-z");
    ps.settle();
    assert!(
        ps.with(|e, _| {
            check_pptx_accessibility(e.presentation()).issues.iter().any(|i| matches!(
                (&i.location, i.rule),
                (IssueLocation::Pptx { shape_id: Some(id), .. }, AccessibilityRuleId::MissingTableHeader) if *id == tbl_id
            ))
        }),
        "T40 PPTX: Undo must restore MissingTableHeader"
    );
}

/// T41 (A2 / D5): Markdown tables do NOT set `cant_split` (tall rows split cleanly across pages);
/// explicit `cant_split` on an oversize (> 1 page) row still lays out into finite pages without panic or loss.
fn t41_rows_do_not_split() {
    let tall_body: String = (1..=80)
        .map(|i| format!("RowSplitLine {i:02} — verifying multi-page table row layout"))
        .collect::<Vec<_>>()
        .join("<br>");
    let md = format!(
        "---\ntitle: T41 Tall Row Layout\nlang: en-US\n---\n\n\
         # Tall Table\n\n\
         | Key | Details |\n\
         | --- | --- |\n\
         | Oversize | {tall_body} |\n"
    );
    let bytes = ibis_formats::markdown::import_markdown_to_docx_bytes(md.as_bytes()).unwrap();
    let path = save_temp_docx_bytes("t41_tall_row.docx", &bytes);
    let mut s = Scenario::open(&path);
    s.size(1200., 800.);
    s.settle();

    // 1. Default Markdown table (D5: cant_split == false) splits cleanly across >= 2 pages
    let (pages_default, cant_split_default) = s.with(|e, _| {
        let flow = e.flow().unwrap();
        let tbl = flow.body.iter().find_map(|b| match b { Block::Table(t) => Some(t), _ => None }).unwrap();
        let laid = crate::docx::flow_layout::pages(flow, &e.resources);
        (laid.pages.len(), tbl.rows.iter().any(|r| r.cant_split))
    });
    assert!(!cant_split_default, "T41 (D5): Markdown table must not set cant_split");
    assert!(pages_default >= 2, "T41: tall row (> 1 page) must split cleanly across >= 2 pages (got {pages_default})");

    // 2. Explicit `cantSplit` on an oversize row (> 1 page) still splits gracefully in finite pages (matching Word)
    s.update(|e, _, cx| {
        let flow = e.flow().unwrap();
        let tid = flow.body.iter().find_map(|b| match b { Block::Table(t) => Some(t.id), _ => None }).unwrap();
        e.execute(
            vec![Command::Flow(FlowCommand::EditTable {
                table: tid,
                edit: ibis_doc_model::TableEdit::CantSplit { rows: vec![1], on: true },
            })],
            cx,
        );
    });
    s.settle();
    let pages_oversize_cant_split = s.with(|e, _| {
        let flow = e.flow().unwrap();
        let laid = crate::docx::flow_layout::pages(flow, &e.resources);
        laid.pages.len()
    });
    assert!(
        (2..=10).contains(&pages_oversize_cant_split),
        "T41: oversize explicit cantSplit row must split cleanly into finite pages (got {pages_oversize_cant_split})"
    );
}
