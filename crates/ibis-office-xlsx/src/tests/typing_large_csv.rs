// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A CSV of 10,000 rows opened in the sheet screen: typing "aiueo" into a cell answered far too late. Measures what one key costs there and on a CSV of 100 rows
//! (the time from the key to the frame drawn, and the counters of `IBIS_FRAME_STATS`).
use super::SheetSteps;
use crate::ext::*;
use crate::shell::scenario::Scenario;

/// A CSV of `rows` rows and ten columns, the first row the header, numbers and words mixed (the same text for the same `rows`).
pub(crate) fn csv_of(rows: usize) -> String {
    let words = ["りんご", "みかん", "ぶどう", "apple", "banana", "cherry"];
    let mut csv = String::from("id,name,qty,price,note,date,flag,score,city,memo\n");
    for i in 0..rows {
        csv.push_str(&format!("{},{},{},{}.{:02},{} {},2026/1/{},{},{},{},m{}\n", i + 1, words[i % 6], i % 97, i % 1000, i % 100, words[(i + 1) % 6], i, i % 28 + 1, i % 2 == 0, i * 7 % 101, ["東京", "大阪", "京都"][i % 3], i));
    }
    csv
}

/// Opens `rows` rows, types `text` into the first empty cell below the table a key at a time; the time of each key and the counters.
fn measure(rows: usize, cell: &str, text: &str) -> (Vec<f64>, Vec<(u64, u64)>) {
    let dir = crate::shell::scenario::repo_root().join("target/scenario-input");
    std::fs::create_dir_all(&dir).unwrap();
    let name = format!("typing{rows}.csv");
    crate::shell::scenario::write_input(dir.join(&name), csv_of(rows)).unwrap();
    let mut s = Scenario::open(&format!("target/scenario-input/{name}"));
    s.size(1200., 720.);
    s.click_cell(cell);
    crate::shell::frame_stats::enable();
    let mut times = Vec::new();
    let mut regions = Vec::new();
    for c in text.chars() {
        let _ = crate::shell::frame_stats::take();
        let t = crate::clock::Instant::now();
        s.type_text(&c.to_string());
        let took = t.elapsed().as_secs_f64() * 1000.0;
        regions.push((crate::shell::frame_stats::get("current_region"), crate::shell::frame_stats::get("current_region_step")));
        eprintln!("typing{rows} {cell}: key {c:?} {took:.1} ms  [{}]", crate::shell::frame_stats::take());
        times.push(took);
    }
    let t = crate::clock::Instant::now();
    s.key("enter");
    eprintln!("typing{rows} {cell}: enter {:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
    assert_eq!(s.value(cell), ibis_doc_model::CellValue::Text(text.into()));
    (times, regions)
}

pub(crate) fn typing_cost() {
    for cell in ["B2", "K2"] {
        let (small, small_regions) = measure(100, cell, "aiueo");
        let (large, large_regions) = measure(10_000, cell, "aiueo");
        eprintln!("typing: {cell}: 100 rows {small:?} regions {small_regions:?}\ntyping: {cell}: 10000 rows {large:?} regions {large_regions:?}");
        // What a key walks does not follow the rows: the region of the cell typed into is worked out for the first character (once) and no more, and what it walks is bounded by the
        // height a region may have for the suggestion (`MAX_REGION_ROWS`), not by the table's.
        for (rows, regions) in [(100usize, &small_regions), (10_000, &large_regions)] {
            assert!(regions.iter().skip(1).all(|&(calls, steps)| calls == 0 && steps == 0), "{cell} {rows} rows: the region was worked out again after the first character: {regions:?}");
            assert!(regions[0].0 <= 1, "{cell} {rows} rows: {:?}", regions[0]);
            assert!(regions[0].1 <= u64::from(crate::flash_fill::MAX_REGION_ROWS) + 2, "{cell} {rows} rows: the first character walked {} steps", regions[0].1);
        }
    }
}

/// Typing into a cell of a 10,000-row CSV: what is typed shows, Enter puts it in as one step and Undo takes it out (the table is as it was).
pub(crate) fn typing_commits_and_undoes() {
    let dir = crate::shell::scenario::repo_root().join("target/scenario-input");
    std::fs::create_dir_all(&dir).unwrap();
    crate::shell::scenario::write_input(dir.join("typing10000.csv"), csv_of(10_000)).unwrap();
    let mut s = Scenario::open("target/scenario-input/typing10000.csv");
    s.size(1200., 720.);
    for cell in ["K2", "B2"] {
        let before = s.value(cell);
        s.click_cell(cell);
        s.type_text("aiueo");
        assert_eq!(s.with(|e, _| e.cell_edit().map(|c| c.text.clone())), Some("aiueo".to_string()), "{cell}: what is typed");
        s.key("enter");
        assert_eq!(s.value(cell), ibis_doc_model::CellValue::Text("aiueo".into()), "{cell}: committed");
        s.key("cmd-z");
        assert_eq!(s.value(cell), before, "{cell}: undone");
    }
}
