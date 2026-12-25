// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0417: an area of one cell whose corners are fixed differently (`$A$1:$A1`) comes back from a file of each format as it was, in a cell and in a defined name.
use ibis_calc::eval::Book;
use ibis_doc_model::{BookView, DefinedName, Presentation, ShapeKind};


fn written(presentation: &Presentation) -> Vec<String> {
    let view = BookView::new(presentation);
    view.formula_cells().into_iter().filter_map(|(s, r, c)| view.formula(s, r, c).map(str::to_string)).filter(|f| f.starts_with("SUM(")).collect()
}

fn named(presentation: &Presentation) -> Vec<String> {
    presentation.workbook.iter().flat_map(|w| &w.names).filter(|n| n.name == "K0417").map(|n| n.formula.clone()).collect()
}

/// The four ways of `$` at each corner.
#[test]
fn k0417_saved_and_opened_again() {
    let corners = ["A1", "$A1", "A$1", "$A$1"];
    let all: Vec<String> = corners.iter().flat_map(|a| corners.iter().map(move |b| format!("SUM({a}:{b})"))).collect();
    for formulas in all.chunks(5) {
        saved(formulas);
    }
}

fn saved(formulas: &[String]) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/k0129-rtl-order.xlsx");
    let opened = ibis_formats::open(std::fs::read(path).expect("the sample")).expect("opens");
    let mut book = opened.presentation;
    let sheet = book.workbook.as_ref().expect("a workbook").sheets[0].name.clone();
    for shape in &mut book.slides[0].shapes {
        if let ShapeKind::Sheet(sheet) = &mut shape.kind {
            for (cell, formula) in std::sync::Arc::make_mut(sheet).cells.iter_mut().zip(formulas) {
                cell.formula = Some(formula.to_string());
            }
        }
    }
    assert_eq!(written(&book), formulas, "setup: the cells have the formulas");
    let name = format!("{}!$A$1:$A1", ibis_calc::formula::quote_sheet(&sheet));
    std::sync::Arc::make_mut(book.workbook.as_mut().expect("a workbook")).names.push(DefinedName { name: "K0417".into(), sheet: None, formula: name.clone(), hidden: false });
    // (Both corners fixed the same way are one cell in an .xls: the calculation's tree has no difference between the two.)
    let whole = |saved: Vec<String>| saved.into_iter().map(|f| match f.trim_start_matches("SUM(").trim_end_matches(')').split_once(':') {
        Some((a, b)) if a == b => format!("SUM({a})"),
        _ => f,
    }).collect::<Vec<_>>();
    let xlsx = opened.source.save(&book, ibis_formats::SaveOptions::default()).expect("saves");
    let xls = ibis_formats::write_xls(&book).expect("an .xls");
    let ods = ibis_odf::write_ods(&book).expect("an .ods");
    for (what, again) in [
        ("xlsx", ibis_formats::open(xlsx).expect("opens the .xlsx").presentation),
        ("xls", ibis_formats::open(xls).expect("opens the .xls").presentation),
        ("ods", ibis_odf::open(ods).expect("opens the .ods").presentation),
    ] {
        assert_eq!(whole(written(&again)), whole(formulas.to_vec()), "{what}");
        assert_eq!(named(&again), [name.as_str()], "{what}: the name");
    }
}
