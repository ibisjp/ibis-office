// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #208 (b): a chart whose value axis follows the cells (`sourceLinked="1"`) draws its tick labels in the format of the cells. `chart_element` is the one route the screen and the
//! HTML / PNG export draw a chart through, so the labels it lays out are what both show.

use crate::render::chart_view::{LAID_OUT, LaidOut};
use crate::shell::scenario::Scenario;
use ibis_doc_model::{EMU_PER_POINT, ShapeKind};
use ibis_ooxml::{Package, SaveOptions};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("xlsx::issue208_linked_axis_draws_its_ticks_in_the_cells_format", linked_axis_draws_its_ticks_in_the_cells_format)]
}

/// xlsx-sales with the value cells (style 12, `#,##0`) set to `0.0`, written under `target/` for the scenario to open.
fn sales_in_one_decimal() -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut package = Package::open(std::fs::read(root.join("test/editing/xlsx-sales.xlsx")).expect("the file")).expect("a package");
    let styles = String::from_utf8(package.read("xl/styles.xml").unwrap()).unwrap();
    let styles = styles.replacen("<numFmts count=\"3\">", "<numFmts count=\"4\"><numFmt numFmtId=\"190\" formatCode=\"0.0\"/>", 1);
    let start = styles.find("<cellXfs").unwrap();
    let xf12 = styles[start..].match_indices("<xf ").nth(12).unwrap().0 + start;
    let end = xf12 + styles[xf12..].find('>').unwrap();
    let tag = styles[xf12..end].replacen("numFmtId=\"3\"", "numFmtId=\"190\"", 1);
    package.set_bytes("xl/styles.xml", format!("{}{}{}", &styles[..xf12], tag, &styles[end..]).into_bytes());
    let dir = root.join("target/test-fixtures-208");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("xlsx-sales-0.0.xlsx");
    std::fs::write(&path, package.save(SaveOptions::default()).unwrap()).unwrap();
    path.to_string_lossy().into_owned()
}

fn charts(s: &mut Scenario) -> Vec<LaidOut> {
    s.with(|e, _| {
        LAID_OUT.with(|l| *l.borrow_mut() = Some(Vec::new()));
        for shape in &e.slide().shapes {
            if let ShapeKind::Chart(chart) = &shape.kind {
                let _ = crate::render::chart_view::chart_element(chart, shape.frame, 1.0 / EMU_PER_POINT as f32, &e.resources);
            }
        }
        LAID_OUT.with(|l| l.borrow_mut().take().unwrap_or_default())
    })
}

fn linked_axis_draws_its_ticks_in_the_cells_format() {
    if ibis_doc_model::test_fixture::folder("editing").is_none() {
        return;
    }
    let original = charts(&mut Scenario::open("test/editing/xlsx-sales.xlsx"));
    let first = original.first().expect("a chart");
    assert!(first.texts.iter().any(|t| t.0.contains("500,000") || t.0.contains(',')), "the file's own format: {:?}", first.texts.iter().map(|t| &t.0).collect::<Vec<_>>());

    let path = sales_in_one_decimal();
    let changed = charts(&mut Scenario::open(&path));
    let texts: Vec<&str> = changed.first().expect("a chart").texts.iter().map(|t| t.0.as_str()).collect();
    assert!(texts.contains(&"0.0"), "the first tick in the cells' format 0.0: {texts:?}");
    assert!(texts.iter().any(|t| t.ends_with(".0") && t.len() > 3 && !t.contains(',')), "the ticks in 0.0, not #,##0: {texts:?}");
    assert!(!texts.iter().any(|t| t.contains(',')), "no tick in the old #,##0: {texts:?}");
}
