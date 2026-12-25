// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0343: conditional formats, validations and sparklines about another sheet, which Excel writes in the sheet's `extLst` (`xm:f` inside `x14:formula1`, `xm:sqref`): after rows or columns put in or
//! taken out and sheets renamed or deleted, the file has each formula in its place, moved once, and its cells where they went. (Without the `xm:f` Excel does not open the file.)
//! The workbook is Excel's (`scripts/corpus/k0343_fixture_win.ps1 -Make`); what is written stays in `target/xlsx-edit/k0343/` for Excel to open (`-Check`).

use ibis_doc_model::sheet_calc::sheet_of_slide;
use ibis_doc_model::sheet_command::Axis;
use ibis_doc_model::{Command, Document, Presentation, SheetCommand};
use ibis_formats::SaveOptions;

/// The text of every `xm:f` and the `xm:sqref` after it.
fn written(saved: &[u8]) -> Vec<String> {
    let xml = String::from_utf8(ibis_ooxml::Package::open(saved.to_vec()).unwrap().read("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    assert_eq!(xml.matches("<x14:formula1>").count(), xml.matches("<x14:formula1><xm:f>").count(), "{xml}");
    let mut out = Vec::new();
    for part in xml.split("<xm:f>").skip(1) {
        let formula = part.split('<').next().unwrap();
        let cells = part.split("<xm:sqref>").nth(1).unwrap().split('<').next().unwrap();
        out.push(format!("{cells} {}", formula.replace("&gt;", ">")));
    }
    out.sort();
    out
}

/// What the model has of the first sheet, by the same writing.
fn model(p: &Presentation) -> String {
    let s = sheet_of_slide(&p.slides[0]).unwrap();
    let marks: Vec<_> = s.sparklines.iter().flat_map(|g| g.sparklines.iter().map(|x| (x.row, x.column, x.sheet.clone(), x.data))).collect();
    let formats: Vec<_> = s.conditional.iter().map(|c| (c.ranges.clone(), format!("{:?}", c.rules.iter().map(|r| &r.kind).collect::<Vec<_>>()))).collect();
    let lists: Vec<_> = s.validations.iter().map(|v| (v.ranges.clone(), v.formula1.clone())).collect();
    format!("{marks:?}\n{formats:?}\n{lists:?}")
}

#[test]
fn k0343_rules_and_sparklines_about_another_sheet_stay_in_the_file() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/k0343/other-sheet.xlsx");
    let opened = ibis_formats::open(std::fs::read(path).unwrap()).unwrap();
    let (own, data, other) = (opened.presentation.slides[0].id, opened.presentation.slides[1].id, opened.presentation.slides[2].id);
    let insert = |sheet, axis, at, count| SheetCommand::Insert { sheet, axis, at, count };
    let delete = |sheet, axis, at, count| SheetCommand::Delete { sheet, axis, at, count };
    // The cells of the two formats, of the two lists and of the two sparklines, and the ranges they read.
    let all = |cells: [&str; 6], sheet: &str, a: &str, b: &str, row: &str| {
        let sum = |a: &str| format!("SUM({sheet}!{a})>5");
        let line = a.replace('$', "");
        let mut v = vec![format!("{} {}", cells[0], sum(a)), format!("{} {}", cells[1], sum(a)), format!("{} {sheet}!{a}", cells[2]), format!("{} {sheet}!{b}", cells[3]), format!("{} {sheet}!{line}", cells[4]), format!("{} Calc!{row}", cells[5])];
        v.sort();
        v
    };
    let same = ["D6", "D5:D6", "E5", "E7", "F5", "F7"];
    let steps: Vec<(&str, SheetCommand, Vec<String>)> = vec![
        ("row in the data", insert(data, Axis::Rows, 0, 1), all(same, "'My Data'", "$A$3:$A$7", "$B$3:$B$7", "A7:C7")),
        ("column in the data", insert(data, Axis::Columns, 0, 1), all(same, "'My Data'", "$B$2:$B$6", "$C$2:$C$6", "A7:C7")),
        ("rows of the data deleted", delete(data, Axis::Rows, 2, 2), all(same, "'My Data'", "$A$2:$A$4", "$B$2:$B$4", "A7:C7")),
        ("row in the own sheet", insert(own, Axis::Rows, 1, 2), all(["D8", "D7:D8", "E7", "E9", "F7", "F9"], "'My Data'", "$A$2:$A$6", "$B$2:$B$6", "A9:C9")),
        ("column in the own sheet", insert(own, Axis::Columns, 3, 1), all(["E6", "E5:E6", "F5", "F7", "G5", "G7"], "'My Data'", "$A$2:$A$6", "$B$2:$B$6", "A7:C7")),
        ("rules of the own sheet deleted", delete(own, Axis::Rows, 4, 2), vec!["E5 'My Data'!$B$2:$B$6".into(), "F5 Calc!A5:C5".into()]),
        ("all of them deleted", delete(own, Axis::Rows, 4, 3), Vec::new()),
        ("data renamed", SheetCommand::RenameSheet { sheet: data, name: "売上 2026".into() }, all(same, "'売上 2026'", "$A$2:$A$6", "$B$2:$B$6", "A7:C7")),
        ("own sheet renamed", SheetCommand::RenameSheet { sheet: own, name: "Sum".into() }, all(same, "'My Data'", "$A$2:$A$6", "$B$2:$B$6", "A7:C7").into_iter().map(|x| x.replace("Calc!", "Sum!")).collect()),
        ("data deleted", SheetCommand::DeleteSheet { sheet: data }, {
            let mut v: Vec<String> = ["D5:D6 SUM(#REF!)>5", "D6 SUM(#REF!)>5", "E5 #REF!", "E7 #REF!", "F5 #REF!", "F7 Calc!A7:C7"].map(str::to_string).to_vec();
            v.sort();
            v
        }),
        ("another sheet deleted", SheetCommand::DeleteSheet { sheet: other }, all(same, "'My Data'", "$A$2:$A$6", "$B$2:$B$6", "A7:C7")),
    ];
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/xlsx-edit/k0343");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let first = model(&opened.presentation);
    let mut wrong = Vec::new();
    for (i, (name, command, expected)) in steps.into_iter().enumerate() {
        let mut d = Document::new(opened.presentation.clone());
        d.execute(vec![Command::Sheet(command)]).unwrap();
        let saved = opened.source.save(d.presentation(), SaveOptions::default()).unwrap();
        std::fs::write(dir.join(format!("{i}-{}.xlsx", name.replace(' ', "-"))), &saved).unwrap();
        let file = written(&saved);
        if file != expected {
            wrong.push(format!("{name}: {file:#?}, not {expected:#?}"));
        }
        let (now, again) = (model(d.presentation()), model(&ibis_formats::read(&saved).unwrap()));
        if now != again {
            wrong.push(format!("{name}: shown\n{now}\nopened again\n{again}"));
        }
        assert!(d.undo());
        assert_eq!(model(d.presentation()), first, "{name}, undone");
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}
