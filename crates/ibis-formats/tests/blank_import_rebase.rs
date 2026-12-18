// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Regression tests (K0188 A7/C5 follow-up): every non-OOXML loader that builds onto a blank package (Markdown, DPC E/F, RECEIPTC.UKE, OASYS, CSV) must keep its empty baseline across
//! `Source::rebased` and `Source::baseline_to_finish`, so saving to `.docx` / `.xlsx` without editing never writes an empty blank file.

use std::sync::Arc;

use ibis_doc_model::{Block, ShapeKind};
use ibis_formats::SaveOptions;

fn rebased_save_and_reopen(mut opened: ibis_formats::Opened) -> ibis_formats::Opened {
    assert!(opened.source.preserves_blank_baseline(), "non-OOXML blank-package source must preserve blank baseline");
    assert!(opened.source.baseline_to_finish().is_none(), "baseline_to_finish must return None for blank-baseline source");
    let rebased = Arc::new(opened.source).rebased(&opened.presentation);
    let bytes = rebased.save(&opened.presentation, SaveOptions::default()).expect("save rebased imported file");
    ibis_formats::open(bytes).expect("reopen saved OOXML")
}

fn doc_text(opened: &ibis_formats::Opened) -> String {
    opened
        .presentation
        .flow
        .as_ref()
        .expect("flow document")
        .body
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some(p.text()),
            Block::Table(_) => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn workbook_cell_texts(opened: &ibis_formats::Opened) -> Vec<String> {
    let mut out = Vec::new();
    for slide in &opened.presentation.slides {
        for shape in &slide.shapes {
            if let ShapeKind::Sheet(sheet) = &shape.kind {
                for cell in sheet.cells.iter() {
                    if !cell.text.is_empty() {
                        out.push(cell.text.clone());
                    }
                }
            }
        }
    }
    out
}

#[test]
fn markdown_rebased_save_keeps_body_and_links() {
    let md = b"# Title\n\nSee [Title](#title).\n".to_vec();
    for opened in [
        ibis_formats::markdown::open_markdown(md.clone()).unwrap(),
        ibis_formats::markdown::open_markdown_with_base_dir(md.clone(), None).unwrap(),
        ibis_formats::markdown::open_markdown_file(md, None).unwrap(),
    ] {
        let again = rebased_save_and_reopen(opened);
        let text = doc_text(&again);
        assert!(text.contains("Title") && text.contains("See Title."), "saved docx lost Markdown body: {text:?}");
    }
}

#[test]
fn dpc_ef_rebased_save_keeps_sheets_and_cells() {
    let dpc = "\
施設コード\tデータ識別番号\t退院年月日\t入院年月日\tデータ区分\t順序番号\tレセプト電算処理システム用コード\t診療明細名称\t行為点数\t行為回数\t実施年月日
0123456\t0000123456\t20261110\t20261101\t11\t001\t111000110\t初診料\t291\t1\t20261101
";
    let opened = ibis_formats::dpc::open_dpc_ef(dpc.as_bytes()).unwrap();
    let again = rebased_save_and_reopen(opened);
    let cells = workbook_cell_texts(&again);
    assert!(cells.iter().any(|c| c == "初診料"), "saved xlsx lost DPC detail cells: {cells:?}");
    assert!(cells.iter().any(|c| c == "0000123456"), "saved xlsx lost DPC patient id: {cells:?}");
}

#[test]
fn uke_rebased_save_keeps_sheets_and_cells() {
    let uke = "\
IR,1,13,1,0123456,,テスト病院,40804,00,03-1234-5678
RE,1,1112,40804,山田太郎,1,3500101,,,00001
HO,06130012,テスト,12345,1,392
SI,11,1,111000110,,291,1
";
    let opened = ibis_formats::uke::open_uke(uke.as_bytes()).unwrap();
    let again = rebased_save_and_reopen(opened);
    let cells = workbook_cell_texts(&again);
    assert!(cells.iter().any(|c| c == "0123456"), "saved xlsx lost UKE facility code: {cells:?}");
    assert!(cells.iter().any(|c| c == "06130012"), "saved xlsx lost UKE insurer no: {cells:?}");
}

#[test]
fn oasys_rebased_save_keeps_body() {
    let text = ibis_formats::oasys::OasysText {
        form: ibis_formats::oasys::OasysForm::Online,
        pages: vec![vec!["OASYS 本文 1 行目".into(), "OASYS 本文 2 行目".into()]],
        unsupported: 0,
    };
    let opened = ibis_formats::oasys::open(&text).unwrap();
    let again = rebased_save_and_reopen(opened);
    let body = doc_text(&again);
    assert!(body.contains("OASYS 本文 1 行目") && body.contains("OASYS 本文 2 行目"), "saved docx lost OASYS body: {body:?}");
}

#[test]
fn csv_rebased_save_keeps_cells() {
    let csv = b"Name,Value\nAlpha,42\n".to_vec();
    let (opened, _) = ibis_formats::open_progressive(csv, usize::MAX).unwrap();
    let again = rebased_save_and_reopen(opened);
    let cells = workbook_cell_texts(&again);
    assert!(cells.iter().any(|c| c == "Alpha") && cells.iter().any(|c| c == "42"), "saved xlsx lost CSV cells: {cells:?}");
}
