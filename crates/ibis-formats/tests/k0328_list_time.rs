// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0328: the marks of 10,000 cells whose lists hold 5,000 items (of another sheet, of a name, of `OFFSET`) are worked out in a short
//! time, and are those that one cell at a time gives.
use ibis_doc_model::error_check::{ErrorKind, errors_at, flagged_among};
use ibis_doc_model::sheet_calc::sheet_of_slide;
use ibis_ooxml::{Package, SaveOptions};

const BOOK: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../test/fixtures/k0318-hidden-sheets/hidden.xlsx");
const LISTS: [&str; 5] = ["Two!$A$1:$A$5000", "Items", "OFFSET(Two!$A$1,0,0,COUNTA(Two!$A:$A),1)", "Beside", "Two!$A1:$A3"];

/// Sheet "Last": columns A to E of `rows` rows, each column with its list; "Two" with the 5,000 items.
fn book(rows: usize) -> Vec<u8> {
    let mut package = Package::open(std::fs::read(BOOK).unwrap()).unwrap();
    let sheet = |body: String| format!(r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">{body}</worksheet>"#).into_bytes();
    let text = |cell: String, t: String| format!(r#"<c r="{cell}" t="inlineStr"><is><t>{t}</t></is></c>"#);
    let items: String = (1..=5000).map(|r| format!(r#"<row r="{r}">{}</row>"#, text(format!("A{r}"), format!("Item {r}")))).collect();
    package.set_bytes("xl/worksheets/sheet4.xml", sheet(format!("<sheetData>{items}</sheetData>")));
    let cells: String = (1..=rows)
        .map(|r| {
            // Every 10th is not in the list; the case is no matter.
            let value = if r % 10 == 0 { "none".to_string() } else { format!("ITEM {}", 5001 - r % 5000) };
            format!(r#"<row r="{r}">{}{}</row>"#, ["A", "B", "C", "D", "E"].map(|c| text(format!("{c}{r}"), if c == "E" { format!("Item {}", r + r % 5) } else { value.clone() })).concat(), text(format!("F{r}"), value))
        })
        .collect();
    let rules: String = LISTS.iter().zip(["A", "B", "C", "D", "E"]).map(|(f, c)| format!(r#"<dataValidation type="list" sqref="{c}1:{c}{rows}"><formula1>{f}</formula1></dataValidation>"#)).collect();
    package.set_bytes("xl/worksheets/sheet5.xml", sheet(format!(r#"<sheetData>{cells}</sheetData><dataValidations count="5">{rules}</dataValidations>"#)));
    let book = String::from_utf8(package.read("xl/workbook.xml").unwrap()).unwrap();
    // `Beside`: the cell two columns on, whichever the cell is (the name is written for A1).
    let names = "<definedNames><definedName name=\"Items\">Two!$A$1:$A$5000</definedName><definedName name=\"Beside\">Last!C1</definedName></definedNames>";
    let (head, tail) = (book.find("<definedNames>").unwrap(), book.find("</definedNames>").unwrap() + "</definedNames>".len());
    package.set_bytes("xl/workbook.xml", format!("{}{names}{}", &book[..head], &book[tail..]).into_bytes());
    package.save(SaveOptions::default()).unwrap()
}

#[test]
fn the_marks_of_long_lists_are_those_of_each_cell_and_take_a_short_time() {
    let start = std::time::Instant::now();
    let p = ibis_formats::read(&book(10_000)).unwrap();
    println!("opened in {:?}", start.elapsed());
    let sheet = p.slides.iter().find(|s| s.name.as_deref() == Some("Last")).and_then(sheet_of_slide).unwrap();
    let marked = |cells: &[ibis_doc_model::SheetCell]| flagged_among(sheet, cells).into_iter().filter(|f| f.2 == ErrorKind::ListDataValidation).map(|f| (f.0, f.1)).collect::<Vec<_>>();
    for column in 0..5u32 {
        let cells: Vec<_> = sheet.cells.iter().filter(|c| c.column == column).cloned().collect();
        let start = std::time::Instant::now();
        let all = marked(&cells);
        let took = start.elapsed();
        println!("{}: {} marked in {took:?}", LISTS[column as usize], all.len());
        assert!(took.as_secs() < 5, "{}: {took:?}", LISTS[column as usize]);
        // The first 60, each alone.
        let alone: Vec<_> = cells.iter().take(60).filter(|c| errors_at(sheet, c.row, c.column).contains(&ErrorKind::ListDataValidation)).map(|c| (c.row, c.column)).collect();
        assert_eq!(all.iter().copied().filter(|c| c.0 < 60).collect::<Vec<_>>(), alone, "{}", LISTS[column as usize]);
        match column {
            0..=2 => assert_eq!(all, (0..1000).map(|i| (i * 10 + 9, column)).collect::<Vec<_>>()),
            // A name with a relative reference: the cells marked together are those marked alone (above). (Where such a name points
            // from another cell than A1 is not worked out by the engine yet.)
            3 => {}
            // The three items from the cell's own row.
            _ => assert_eq!(all.len(), (1..=10_000).filter(|r| r % 5 > 2 || r + r % 5 > 5000).count()),
        }
    }
}
