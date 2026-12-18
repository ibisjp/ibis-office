// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #421 T11 (`tasks/doc/test-design/issue-421.md`):
//! Open the combined extended Markdown showcase in the document window and verify that
//! Alert Callouts, `<kbd>` keytops, BibTeX citations & References, and Quarto cross-references
//! lay out and render in both light and dark modes without raw tags or Undo corruption.

use crate::docx::ext::*;
use crate::docx::flow_layout::{Item, pages};
use crate::docx::scenarios::DocSteps;
use crate::shell::palette;
use crate::shell::scenario::{Scenario, forget_drawn_texts};
use ibis_doc_model::{Block, FlowPos, FlowRunKind};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![(
        "docx::issue421_t10_extended_markdown_screen_render",
        t10_extended_markdown_screen_render as fn(),
    )]
}

fn t10_extended_markdown_screen_render() {
    forget_drawn_texts();
    let mut s = Scenario::open("test/editing/issue421/showcase.md");

    // Verify model carries Alert frames, `<kbd>` bordered/shaded runs, References, and xrefs.
    let doc = s.document().clone();
    let alert_count = doc
        .body
        .iter()
        .filter(|b| match b {
            Block::Paragraph(p) => {
                p.direct.borders[3].is_some_and(|x| x.is_some())
                    && p.direct.borders[0].is_none()
                    && p.direct.shading.is_some_and(|x| x.is_some())
            }
            _ => false,
        })
        .count();
    assert_eq!(alert_count, 2, "expected 2 Alert Callout blocks in showcase.md");

    let kbd_count = doc
        .body
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some(p),
            _ => None,
        })
        .flat_map(|p| p.runs.iter())
        .filter(|r| {
            matches!(r.kind, FlowRunKind::Text(_))
                && r.format.border.is_some_and(|x| x.is_some())
                && r.format.highlight.is_some_and(|x| x.is_some())
        })
        .count();
    assert_eq!(kbd_count, 5, "expected 5 <kbd> keytop runs (Ctrl, S, Ctrl, Shift, P)");

    // Verify layout items in light mode and dark mode.
    let verify_layout = |s: &mut Scenario, label: &str| {
        let laid = s.with(|e, _| pages(e.flow().expect("flow document"), &e.resources));
        assert!(!laid.pages.is_empty(), "{label}: must lay out at least one page");
        let texts: String = laid
            .pages
            .iter()
            .flat_map(|p| p.items.iter())
            .filter_map(|item| match item {
                Item::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            // A run of two typefaces (K0273: 「第1節」, the digit in the Latin one) is laid out as several items: put together with nothing between.
            .concat();
        for expected in [
            "注意事項",
            "Ctrl",
            "第1節",
            "表1",
            "式(1)",
            "[1]",
            "参考文献",
            "Hanako Sato",
            "dev@fig.example.com",
            "<kbd>Esc</kbd>",
        ] {
            assert!(texts.contains(expected), "{label}: missing {expected:?} in laid out texts:\n{texts}");
        }
        assert!(!texts.contains(":::warning"), "{label}: raw :::warning leaked");
        assert!(!texts.contains("@article{demo2026"), "{label}: raw bibtex leaked");
        assert!(!texts.contains("<kbd>Ctrl"), "{label}: raw <kbd>Ctrl leaked");
    };

    verify_layout(&mut s, "light");

    // Dark mode toggle & verify layout remains intact, then restore light mode.
    s.with_app(|app| palette::follow(gpui_kit::WindowAppearance::Dark, None, app));
    assert!(palette::is_dark());
    s.render_frame();
    verify_layout(&mut s, "dark");
    s.with_app(|app| palette::follow(gpui_kit::WindowAppearance::Light, None, app));

    // Edit + Undo must not corrupt Alert/kbd/xref/BibTeX content.
    let first_para_id = doc
        .body
        .iter()
        .find_map(|b| match b {
            Block::Paragraph(p) => Some(p.id),
            _ => None,
        })
        .unwrap();
    let before_texts: Vec<String> = doc
        .body
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some(p.text()),
            _ => None,
        })
        .collect();
    s.update(|e, _, cx| {
        e.set_caret(FlowPos::new(first_para_id, 0), false, cx);
    });
    s.type_text("X");
    s.update(|e, w, cx| e.undo(&crate::Undo, w, cx));
    let after_texts: Vec<String> = s
        .document()
        .body
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some(p.text()),
            _ => None,
        })
        .collect();
    assert_eq!(before_texts, after_texts, "Undo after edit must restore document exactly");
}
