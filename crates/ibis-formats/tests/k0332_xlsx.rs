// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0332: a workbook of Excel's with ranges that have a sheet on both sides (scripts/corpus/k0332_fixture_win.ps1; the file has `Data!A2:'Data'!A6`), changed, saved and read back.
//! The files stay in `target/xlsx-edit/k0332/` for Excel to open (`k0332_fixture_win.ps1 -Check`).

use ibis_doc_model::sheet_calc::sheet_of_slide;
use ibis_doc_model::sheet_command::Axis;
use ibis_doc_model::{CellEdit, CellInput, Command, Document, Presentation, SheetCommand};
use ibis_formats::SaveOptions;

/// Column B of the first sheet and the names: each formula, with its value.
fn formulas(p: &Presentation) -> Vec<String> {
    let cells = &sheet_of_slide(&p.slides[0]).unwrap().cells;
    let mut all: Vec<String> = cells.iter().filter_map(|c| c.formula.as_ref().map(|f| format!("{},{} {f} = {}", c.row, c.column, c.text))).collect();
    all.extend(p.workbook.as_ref().unwrap().names.iter().map(|n| format!("{} {}", n.name, n.formula)));
    all
}

fn part(saved: &[u8], name: &str) -> String {
    String::from_utf8(ibis_ooxml::Package::open(saved.to_vec()).unwrap().read(name).unwrap()).unwrap()
}

#[test]
fn changed_and_saved_the_ranges_are_as_excel_writes_them() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/k0332/range-operator.xlsx");
    let data = std::fs::read(path).unwrap();
    let opened = ibis_formats::open(data).unwrap();
    let first = formulas(&opened.presentation);
    assert!(first.iter().any(|f| f == "1,1 SUM(データ!$A$2:データ!A2) = 1021"), "{first:?}");
    assert!(first.iter().any(|f| f == "Block データ!$A$3:データ!$B$8"), "{first:?}");
    let (main, data) = (opened.presentation.slides[0].id, opened.presentation.slides[1].id);
    let sheet = |c: SheetCommand| Command::Sheet(c);
    let copy = |f: &str| sheet(SheetCommand::SetCells { sheet: main, edits: vec![CellEdit { row: 1, column: 5, input: CellInput::Formula(ibis_calc::formula::shift(f, 1, 1)) }] });
    let steps: Vec<(&str, Command, &str, &str)> = vec![
        ("copied", copy("SUM(データ!$A$2:データ!A2)"), "SUM(データ!$A$2:データ!B3)", "データ!$A$2:'データ'!B3"),
        ("row", sheet(SheetCommand::Insert { sheet: data, axis: Axis::Rows, at: 0, count: 1 }), "SUM(データ!$A$3:データ!A3)", "データ!$A$3:'データ'!A3"),
        ("rows-deleted", sheet(SheetCommand::Delete { sheet: data, axis: Axis::Rows, at: 3, count: 2 }), "SUM(データ!A3:データ!A4:B6)", "データ!$A$2:'データ'!A2"),
        ("renamed", sheet(SheetCommand::RenameSheet { sheet: data, name: "売上 2026".into() }), "SUM(Top:'売上 2026'!A9)", "'売上 2026'!$A$2:'売上 2026'!A2"),
        ("deleted", sheet(SheetCommand::DeleteSheet { sheet: data }), "SUM(#REF!:#REF!)", "#REF!:#REF!"),
    ];
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/xlsx-edit/k0332");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, command, shown, written) in steps {
        let mut d = Document::new(opened.presentation.clone());
        d.execute(vec![command]).unwrap();
        let now = formulas(d.presentation());
        let saved = opened.source.save(d.presentation(), SaveOptions::default()).unwrap();
        std::fs::write(dir.join(format!("k0332-{name}.xlsx")), &saved).unwrap();
        assert!(now.iter().any(|f| f.contains(shown)), "{name}: {now:#?}");
        let xml = part(&saved, "xl/worksheets/sheet1.xml");
        assert!(xml.contains(written), "{name}: {xml}");
        // The list on another sheet: the formula stays in the `xm:f` of its `x14:formula1` (without it Excel does not open the file), moved once.
        let list = match name { "row" => "データ!$A$3:$A$7", "rows-deleted" => "データ!$A$2:$A$4", "renamed" => "'売上 2026'!$A$2:$A$6", "deleted" => "#REF!", _ => "データ!$A$2:$A$6" };
        assert!(xml.contains(&format!("<x14:formula1><xm:f>{list}</xm:f></x14:formula1>")), "{name}: {xml}");
        assert_eq!(formulas(&ibis_formats::read(&saved).unwrap()), now, "{name}");
        assert!(d.undo());
        assert_eq!(formulas(d.presentation()), first, "{name}");
    }
}
