// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0121 D01 (`tasks/doc/test-design/K0121.md`): the text functions of a cell holding an IVS, an emoji family, a skin tone, a flag, a keycap or a combining mark give what this PC's Excel gave
//! (`data/k0121_excel_text.tsv`, made by `scripts/corpus/excel_cluster_truth_win.ps1`: the sample, the formula with the sample in A1, the result; text results as hex code points).
//! Every row that differs is reported.
use ibis_calc::eval::Book;
use ibis_calc::recalc::recalculate;
use ibis_calc::CellValue;

fn sample(name: &str) -> String {
    let cps: &[u32] = match name {
        "ivs-e0100" => &[0x845B, 0xE0100],
        "ivs-then-kanji" => &[0x8FBB, 0xE0101, 0x8FBB],
        "vs16" => &[0x2764, 0xFE0F],
        "skin-tone" => &[0x1F44D, 0x1F3FD],
        "zwj-family" => &[0x1F468, 0x200D, 0x1F469, 0x200D, 0x1F467, 0x200D, 0x1F466],
        "flag-jp" => &[0x1F1EF, 0x1F1F5],
        "two-flags" => &[0x1F1EF, 0x1F1F5, 0x1F1FA, 0x1F1F8],
        "keycap" => &[0x31, 0xFE0F, 0x20E3],
        "e-acute" => &[0x65, 0x301],
        "ka-voiced" => &[0x304B, 0x3099],
        "plane16" => &[0x100000],
        "abc" => &['a' as u32, 'b' as u32, 'c' as u32],
        other => panic!("sample {other}"),
    };
    cps.iter().map(|&c| char::from_u32(c).unwrap()).collect()
}

struct One(String, String);

impl Book for One {
    fn sheet_count(&self) -> usize {
        1
    }
    fn sheet_name(&self, _sheet: usize) -> &str {
        "Sheet1"
    }
    fn value(&self, _sheet: usize, row: u32, column: u32) -> CellValue {
        if row == 0 && column == 0 { CellValue::Text(self.0.clone()) } else { CellValue::Empty }
    }
    fn formula(&self, _sheet: usize, row: u32, column: u32) -> Option<&str> {
        if row == 0 && column == 1 { Some(self.1.as_str()) } else { None }
    }
    fn for_each_cell(&self, _sheet: usize, _area: (u32, u32, u32, u32), f: &mut dyn FnMut(u32, u32, &CellValue)) {
        f(0, 0, &CellValue::Text(self.0.clone()));
    }
    fn extent(&self, _sheet: usize) -> (u32, u32) {
        (10, 10)
    }
    fn defined_name(&self, _name: &str, _sheet: Option<usize>) -> Option<String> {
        None
    }
    fn dynamic(&self, _sheet: usize, _row: u32, _column: u32) -> bool {
        true
    }
    /// A workbook made by this Excel (365) is of the version that counts a character outside the BMP as one.
    fn compatibility_version(&self) -> u32 {
        2
    }
}

fn hex(s: &str) -> String {
    s.chars().map(|c| format!("{:X}", c as u32)).collect::<Vec<_>>().join(" ")
}

fn show(v: &CellValue) -> String {
    match v {
        CellValue::Number(n) => format!("n:{n}"),
        CellValue::Text(t) => format!("s:{}", hex(t)),
        CellValue::Bool(b) => format!("b:{}", if *b { "True" } else { "False" }),
        CellValue::Error(e) => format!("e:{e:?}"),
        CellValue::Empty => "empty".to_string(),
    }
}

#[test]
fn d01_text_functions_of_clusters_are_excels() {
    let text = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/k0121_excel_text.tsv")).unwrap();
    let mut diffs = Vec::new();
    let mut total = 0;
    for line in text.lines().skip(1) {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 3 {
            continue;
        }
        total += 1;
        let formula = f[1].trim_start_matches('=');
        let book = One(sample(f[0]), formula.to_string());
        let cell = (0usize, 0u32, 1u32);
        let res = recalculate(&book, &[cell], &[cell]);
        let got = show(&res.iter().find(|r| r.cell == cell).expect("a result").value);
        let want = f[2].trim_end_matches('\r');
        // An error is only compared as an error.
        let same = got == want || (want.starts_with("e:") && got.starts_with("e:"));
        if !same {
            diffs.push(format!("{} {}: Excel {want}, ours {got}", f[0], f[1]));
        }
    }
    assert!(diffs.is_empty(), "{} of {total} rows differ from Excel:\n{}", diffs.len(), diffs.join("\n"));
}
