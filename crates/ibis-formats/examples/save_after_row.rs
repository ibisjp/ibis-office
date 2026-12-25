// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! How long a row put into the first sheet, and the save after it, take (K0396).
//!
//!   cargo run --release -p ibis-formats --example save_after_row -- BOOK.xlsx [SAVED.xlsx]
use ibis_doc_model::sheet_command::{Axis, SheetCommand};
use ibis_doc_model::{Command, Document};

fn main() {
    let mut args = std::env::args().skip(1);
    let data = std::fs::read(args.next().expect("BOOK.xlsx")).expect("the book");
    // The clock module is of the crates; an example measures with the system's.
    #[allow(clippy::disallowed_methods)]
    let now = std::time::Instant::now;
    let started = now();
    let opened = ibis_formats::open(data).expect("a workbook");
    println!("open {:?}", started.elapsed());
    let mut d = Document::new(opened.presentation.clone());
    let sheet = d.presentation().slides[0].id;
    let started = now();
    d.execute(vec![Command::Sheet(SheetCommand::Insert { sheet, axis: Axis::Rows, at: 2, count: 1 })]).expect("a row");
    println!("row {:?}", started.elapsed());
    let started = now();
    let saved = opened.source.save(d.presentation(), ibis_ooxml::SaveOptions::default());
    println!("save {:?} {}", started.elapsed(), saved.as_ref().map_or_else(|e| e.to_string(), |s| format!("{} bytes", s.len())));
    if let (Some(out), Ok(saved)) = (args.next(), saved) {
        std::fs::write(out, saved).expect("written");
    }
}
