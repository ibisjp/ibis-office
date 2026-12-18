// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! UI scenarios for GitHub issue #405 Step C (R22 / D1 Option B / T22 / T22a):
//! - `shell::issue405_menu_entry_is_only_under_pdf_tools` (T22a):
//!   (1) PDF File menu has NO redaction entry;
//!   (2) PDF Tools menu has enabled `tools.redact-pdf`;
//!   (3) DOCX / XLSX / PPTX / VSDX File & Tools menus have NO PDF redaction entry.
//! - `shell::issue405_redaction_dialog_saves_a_redacted_copy` (T22):
//!   Open PDF -> open via `tools.redact-pdf` -> add phrase -> toggle one candidate OFF ->
//!   change reason label -> add manual rect -> save redacted copy (+ audit JSON) ->
//!   verify leak-0 on redacted targets, OFF candidate survives, original SHA-256 unchanged,
//!   and Escape closes the dialog cleanly.

use ibis_office_pdf::ibis_pdf::redaction::{
    CandidateSearchOptions, LeakCheckSpec, find_pdf_redaction_candidates, verify_no_leaks,
};
use ibis_office_pdf::ibis_pdf::scene::PdfRect;

use crate::shell::chrome::{MenuEntry, MenuId};
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        (
            "shell::issue405_menu_entry_is_only_under_pdf_tools",
            menu_entry_is_only_under_pdf_tools,
        ),
        (
            "shell::issue405_redaction_dialog_saves_a_redacted_copy",
            redaction_dialog_saves_a_redacted_copy,
        ),
    ]
}

fn collect_items(entries: &[MenuEntry], out: &mut Vec<(&'static str, bool, bool)>) {
    for entry in entries {
        match entry {
            MenuEntry::Item(item) => {
                out.push((item.id, !item.disabled && item.handler.is_some(), item.label.contains("墨塗り") || item.label.to_ascii_lowercase().contains("redact")));
            }
            MenuEntry::Submenu(sub) => collect_items(&sub.items, out),
            _ => {}
        }
    }
}

fn build_sample_pdf() -> Vec<u8> {
    let stream = "BT /F1 12 Tf 72 720 Td (Tel: 090-1234-5678) Tj ET\n\
                  BT /F1 12 Tf 72 695 Td (Mail: alice@example.jp) Tj ET\n\
                  BT /F1 12 Tf 72 670 Td (SecretCode: TOP-SECRET-777) Tj ET\n\
                  BT /F1 12 Tf 72 645 Td (PublicHeader: KeepVisible) Tj ET";
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_string(),
        format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ];
    let mut out = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n");
    let mut offsets = Vec::new();
    for (i, body) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes());
    for o in &offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            offsets.len() + 1
        )
        .as_bytes(),
    );
    out
}

/// The sample PDF on the screen, for the tests of the dialog's controls (`k0134_controls_press.rs`).
pub(super) fn open_sample() -> Scenario {
    let dir = crate::shell::scenario::repo_root().join("target/scenario/issue405-controls");
    std::fs::create_dir_all(&dir).expect("the folder of the sample");
    std::fs::write(dir.join("sample.pdf"), build_sample_pdf()).expect("write sample pdf");
    Scenario::open("target/scenario/issue405-controls/sample.pdf")
}

/// T22a (D1 Option B): `ツール > 墨塗り…` exists ONLY under PDF screen's Tools menu;
/// NEVER under File menu and NEVER on DOCX / XLSX / PPTX screens.
fn menu_entry_is_only_under_pdf_tools() {
    let dir = crate::shell::scenario::repo_root().join("target/scenario/issue405-t22a");
    let _ = std::fs::create_dir_all(&dir);
    let pdf_path = dir.join("sample.pdf");
    std::fs::write(&pdf_path, build_sample_pdf()).expect("write sample pdf");

    // 1 & 2. PDF screen: NOT in File menu, PRESENT & ENABLED in Tools menu.
    {
        let mut s = Scenario::open("target/scenario/issue405-t22a/sample.pdf");
        s.settle();
        let (file_items, tools_items) = s.with(|e, _| {
            let bar = e.menu_bar_menus().menus;
            let mut file_items = Vec::new();
            let mut tools_items = Vec::new();
            for (id, entries) in &bar {
                if *id == MenuId::File {
                    collect_items(entries, &mut file_items);
                } else if *id == MenuId::Tools {
                    collect_items(entries, &mut tools_items);
                }
            }
            (file_items, tools_items)
        });

        assert!(
            !file_items
                .iter()
                .any(|(id, _, has_word)| *id == "tools.redact-pdf" || id.contains("redact") || *has_word),
            "T22a (1): PDF File menu MUST NOT contain any redaction entry: {file_items:?}"
        );
        assert!(
            tools_items
                .iter()
                .any(|(id, enabled, _)| *id == "tools.redact-pdf" && *enabled),
            "T22a (2): PDF Tools menu MUST contain enabled tools.redact-pdf: {tools_items:?}"
        );
    }

    // 3. DOCX, XLSX, PPTX screens: NO PDF redaction entry in File, Tools, or anywhere on the bar.
    for (kind_name, fixture) in [
        ("DOCX", "test/editing/docx-report.docx"),
        ("XLSX", "test/editing/xlsx-sales.xlsx"),
        ("PPTX", "test/editing/pptx-plan.pptx"),
    ] {
        let mut s = Scenario::open(fixture);
        s.settle();
        let bar_items = s.with(|e, _| {
            let mut all = Vec::new();
            for (_, entries) in &e.menu_bar_menus().menus {
                collect_items(entries, &mut all);
            }
            all
        });
        assert!(
            !bar_items.iter().any(|(id, _, _)| *id == "tools.redact-pdf"),
            "T22a (3): {kind_name} screen MUST NOT show tools.redact-pdf"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

/// T22: Open PDF -> run `tools.redact-pdf` -> add custom phrase -> toggle one candidate OFF ->
/// change reason -> add manual rect -> save redacted copy + audit JSON -> verify leak-0,
/// OFF candidate survives, original untouched, and Escape closes dialog.
fn redaction_dialog_saves_a_redacted_copy() {
    let dir = crate::shell::scenario::repo_root().join("target/scenario/issue405-t22");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create scenario dir");
    let src_pdf = dir.join("input.pdf");
    let out_pdf = dir.join("input-redacted.pdf");
    let out_audit = dir.join("input-redacted.audit.json");
    let raw_pdf = build_sample_pdf();
    std::fs::write(&src_pdf, &raw_pdf).expect("write input pdf");

    let mut s = Scenario::open("target/scenario/issue405-t22/input.pdf");
    s.settle();

    // 1. Open dialog via Tools > Redact... menu handler (`tools.redact-pdf`).
    let opened = s.update(|e, window, cx| {
        let bar = e.menu_bar_menus().menus;
        let handler = bar
            .into_iter()
            .find(|(id, _)| *id == MenuId::Tools)
            .and_then(|(_, entries)| {
                entries.into_iter().find_map(|entry| match entry {
                    MenuEntry::Item(item) if item.id == "tools.redact-pdf" => item.handler,
                    _ => None,
                })
            });
        if let Some(h) = handler {
            h(e, window, cx);
            true
        } else {
            false
        }
    });
    assert!(opened, "tools.redact-pdf menu handler invoked");
    s.settle();
    assert!(
        s.with(|e, _| ibis_office_pdf::redaction_dialog::is_open(e)),
        "redaction dialog is open"
    );

    // Initially phone (090-1234-5678) and email (alice@example.jp) should be detected = 2 candidates.
    let initial_count = s.with(|e, _| ibis_office_pdf::redaction_dialog::candidate_count(e));
    assert_eq!(initial_count, 2, "phone + email detected initially");

    // 2. Test Escape closes the dialog (keyboard accessibility), then reopen.
    s.key("escape");
    s.settle();
    assert!(
        !s.with(|e, _| ibis_office_pdf::redaction_dialog::is_open(e)),
        "Escape closes redaction dialog"
    );
    s.update(|e, window, cx| ibis_office_pdf::redaction_dialog::open(e, window, cx));
    s.settle();
    assert!(s.with(|e, _| ibis_office_pdf::redaction_dialog::is_open(e)));

    // 3. Add custom phrase "TOP-SECRET-777" -> now 3 candidates (phone, email, custom phrase).
    s.update(|e, window, cx| {
        ibis_office_pdf::redaction_dialog::add_phrase(e, "TOP-SECRET-777", window, cx);
    });
    s.settle();
    assert_eq!(
        s.with(|e, _| ibis_office_pdf::redaction_dialog::candidate_count(e)),
        3,
        "custom phrase added as 3rd candidate"
    );

    // 4. Toggle candidate 1 (alice@example.jp) OFF -> 2 enabled candidates remain.
    s.update(|e, _, cx| {
        ibis_office_pdf::redaction_dialog::toggle_candidate(e, 1, cx);
    });
    s.settle();
    assert_eq!(
        s.with(|e, _| ibis_office_pdf::redaction_dialog::enabled_candidate_count(e)),
        2,
        "one candidate turned OFF"
    );

    // 5. Override reason label on candidate 0 and add a manual box, enable audit JSON.
    s.update(|e, window, cx| {
        ibis_office_pdf::redaction_dialog::set_candidate_reason(e, 0, "Art.5-1", window, cx);
        ibis_office_pdf::redaction_dialog::add_manual_rect(
            e,
            0,
            PdfRect {
                x0: 400.0,
                y0: 500.0,
                x1: 480.0,
                y1: 520.0,
            },
            Some("Art.5-2".to_string()),
            cx,
        );
        ibis_office_pdf::redaction_dialog::set_write_audit_json(e, true, cx);
    });
    s.settle();

    // 6. Refuses overwriting the opened original PDF (R14).
    if let Some(opened_path) = s.with(|e, _| e.file_path()) {
        let same_err = s.update(|e, window, cx| {
            ibis_office_pdf::redaction_dialog::save_redacted_copy_to_path(
                e,
                &opened_path,
                Some(&out_audit),
                window,
                cx,
            )
        });
        assert!(same_err.is_err(), "refuses overwriting original PDF");
    }

    // 7. Save redacted copy + audit JSON to new path.
    let save_res = s.update(|e, window, cx| {
        ibis_office_pdf::redaction_dialog::save_redacted_copy_to_path(
            e,
            &out_pdf,
            Some(&out_audit),
            window,
            cx,
        )
    });
    assert!(save_res.is_ok(), "save redacted copy succeeded: {save_res:?}");
    s.settle();
    assert!(
        !s.with(|e, _| ibis_office_pdf::redaction_dialog::is_open(e)),
        "dialog closed after saving"
    );

    // 8. Verify original bytes are completely unchanged (R14).
    let after_orig = std::fs::read(&src_pdf).expect("read original");
    assert_eq!(after_orig, raw_pdf, "original PDF must remain byte-for-byte identical");

    // 9. Verify redacted copy satisfies T1 (leak 0 on redacted items) and OFF candidate + public text survive!
    let out_bytes = std::fs::read(&out_pdf).expect("read redacted output");
    let leak = verify_no_leaks(
        &out_bytes,
        None,
        &LeakCheckSpec {
            forbidden_phrases: vec!["090-1234-5678".into(), "TOP-SECRET-777".into()],
            redacted_regions: Vec::new(),
            require_metadata_stripped: true,
            require_no_incremental_update: true,
        },
    )
    .expect("verify_no_leaks");
    assert!(leak.is_clean(), "redacted targets must have 0 leaks: {:?}", leak.findings);

    let surviving = find_pdf_redaction_candidates(
        &out_bytes,
        &CandidateSearchOptions {
            presets: vec![],
            custom_phrases: vec!["alice@example.jp".into(), "KeepVisible".into()],
            password: None,
            locale: "en".into(),
        },
    )
    .expect("scan surviving text");
    assert!(
        surviving.iter().any(|c| c.matched_text == "alice@example.jp"),
        "candidate toggled OFF must survive in redacted PDF: {surviving:?}"
    );
    assert!(
        surviving.iter().any(|c| c.matched_text == "KeepVisible"),
        "public text outside boxes must survive: {surviving:?}"
    );

    // 10. Audit JSON exists, contains hashes & reason, and contains ZERO secrets (T19).
    let audit_text = std::fs::read_to_string(&out_audit).expect("read audit json");
    assert!(audit_text.contains("\"input_sha256\": \""));
    assert!(audit_text.contains("\"output_sha256\": \""));
    assert!(audit_text.contains("\"passed\": true"));
    assert!(audit_text.contains("Art.5-1"));
    assert!(audit_text.contains("Art.5-2"));
    assert!(!audit_text.contains("TOP-SECRET-777"));
    assert!(!audit_text.contains("090-1234-5678"));

    let _ = std::fs::remove_dir_all(&dir);
}
