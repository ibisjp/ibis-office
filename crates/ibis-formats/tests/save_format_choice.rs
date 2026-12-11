// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! T1 of tasks/doc/test-design/web-save-format-by-name.md: the one choice of what is written under a name (`save_format::choose`), every extension of the
//! cases C01 to C61, one of each kind in capitals too.

use ibis_formats::save_format::{SaveFacts, SaveFormat as F, Refusal, choose, writable_extensions};
use ibis_formats::Kind;

const DOC: SaveFacts = SaveFacts { kind: Kind::Document, marp: false, law: false };
const LAW: SaveFacts = SaveFacts { kind: Kind::Document, marp: false, law: true };
const BOOK: SaveFacts = SaveFacts { kind: Kind::Workbook, marp: false, law: false };
const DECK: SaveFacts = SaveFacts { kind: Kind::Presentation, marp: false, law: false };
const MARP: SaveFacts = SaveFacts { kind: Kind::Presentation, marp: true, law: false };
const DRAWING: SaveFacts = SaveFacts { kind: Kind::Diagram, marp: false, law: false };
const PDF: SaveFacts = SaveFacts { kind: Kind::Pdf, marp: false, law: false };

fn no(ext: &str) -> Result<F, Refusal> {
    Err(Refusal::NotWritten(ext.to_string()))
}

#[test]
fn t1_every_name_of_the_cases_is_chosen_as_the_design_says() {
    let rows: Vec<(&str, SaveFacts, &str, Result<F, Refusal>)> = vec![
        // The document screen.
        ("C01", DOC, "plain.md", Ok(F::Markdown)),
        ("C02", DOC, "saved.markdown", Ok(F::Markdown)),
        ("C03", DOC, "saved.docx", Ok(F::DocumentPackage)),
        ("C04", DOC, "saved.docm", Ok(F::DocumentPackage)),
        ("C05", DOC, "saved.dotx", Ok(F::Template)),
        ("C06", DOC, "saved.dotm", Ok(F::Template)),
        ("C07", DOC, "saved.odt", Ok(F::Odt)),
        ("C08", DOC, "saved.md", Ok(F::Markdown)),
        ("C09", LAW, "saved.lawtext", Ok(F::Lawtext)),
        ("C09", LAW, "saved.xml", Ok(F::LawXml)),
        ("C09", LAW, "statute.law.txt", Ok(F::Lawtext)),
        ("C09/D4", DOC, "saved.xml", no("xml")),
        ("C09/D4", DOC, "saved.lawtext", no("lawtext")),
        ("C10", DOC, "saved.doc", no("doc")),
        ("C10", DOC, "saved.dot", no("dot")),
        ("C11", DOC, "saved.pptx", no("pptx")),
        ("C11", DOC, "saved.xlsx", no("xlsx")),
        ("C11", DOC, "saved.txt", no("txt")),
        ("C12", DOC, "saved", Ok(F::Package)),
        ("C13", DOC, "saved.odt", Ok(F::Odt)),
        ("C14", DOC, "saved.dotx", Ok(F::Template)),
        ("D2b", DOC, "saved.foo", Ok(F::Package)),
        ("D2b", DOC, "report.v2", Ok(F::Package)),
        ("caps", DOC, "SAVED.MD", Ok(F::Markdown)),
        ("caps", DOC, "saved.Docx", Ok(F::DocumentPackage)),
        // The sheet screen.
        ("C20", BOOK, "saved.xlsx", Ok(F::Package)),
        ("C21", BOOK, "saved.xlsm", Ok(F::Package)),
        ("C22", BOOK, "saved.xltx", Ok(F::Template)),
        ("C22", BOOK, "saved.xltm", Ok(F::Template)),
        ("C23", BOOK, "saved.xls", Ok(F::Xls)),
        ("C24", BOOK, "saved.ods", Ok(F::Ods)),
        ("C25", BOOK, "saved.csv", Ok(F::Csv)),
        ("C26", BOOK, "saved.tsv", Ok(F::Tsv)),
        ("C26", BOOK, "saved.tab", Ok(F::Tsv)),
        ("C26", BOOK, "saved.txt", Ok(F::Tsv)),
        ("C27", BOOK, "issue388-word-lines.tsv", Ok(F::Tsv)),
        ("C28", BOOK, "saved.csv", Ok(F::Csv)),
        ("C29", BOOK, "saved.xlt", no("xlt")),
        ("C30", BOOK, "saved.md", no("md")),
        ("C30", BOOK, "saved.docx", no("docx")),
        ("C31", BOOK, "saved", Ok(F::Package)),
        ("caps", BOOK, "SAVED.CSV", Ok(F::Csv)),
        // The presentation screen.
        ("C40", DECK, "saved.pptx", Ok(F::PresentationPackage)),
        ("C41", DECK, "saved.pptm", Ok(F::PresentationPackage)),
        ("C42", DECK, "saved.ppsx", Ok(F::Slideshow)),
        ("C42", DECK, "saved.ppsm", Ok(F::Slideshow)),
        ("C43", DECK, "saved.potx", Ok(F::Template)),
        ("C43", DECK, "saved.potm", Ok(F::Template)),
        ("C44", DECK, "saved.odp", Ok(F::Odp)),
        ("C45", MARP, "basic.md", Ok(F::MarpMarkdown)),
        ("C46", MARP, "saved.md", Ok(F::MarpMarkdown)),
        ("C46", MARP, "saved.markdown", Ok(F::MarpMarkdown)),
        ("C47", MARP, "saved.pptx", Ok(F::PresentationPackage)),
        ("C48", DECK, "saved.md", no("md")),
        ("C49", DECK, "saved.ppt", no("ppt")),
        ("C49", DECK, "saved.pps", no("pps")),
        ("C49", DECK, "saved.pot", no("pot")),
        ("C50", DECK, "pptx-plan.odp", Ok(F::Odp)),
        ("C51", DECK, "saved", Ok(F::Package)),
        ("caps", DECK, "SAVED.PPTX", Ok(F::PresentationPackage)),
        ("caps", MARP, "Saved.MD", Ok(F::MarpMarkdown)),
        // A drawing and a PDF.
        ("C60", DRAWING, "saved.vsdx", Ok(F::Vsdx)),
        ("C60", DRAWING, "saved.pdf", Err(Refusal::DrawingAsVsdxOnly)),
        ("C60", DRAWING, "saved", Ok(F::Vsdx)),
        ("caps", DRAWING, "SAVED.VSDX", Ok(F::Vsdx)),
        ("C61", PDF, "saved.pdf", Ok(F::PdfOriginal)),
        ("caps", PDF, "SAVED.PDF", Ok(F::PdfOriginal)),
    ];
    let mut wrong = Vec::new();
    for (case, facts, name, expected) in &rows {
        let got = choose(*facts, name);
        if &got != expected {
            wrong.push(format!("{case} {facts:?} {name}: {got:?}, expected {expected:?}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {} rows differ:\n{}", wrong.len(), rows.len(), wrong.join("\n"));
    assert!(rows.len() >= 60, "the table has {} rows", rows.len());
}

/// D6: what the MCP server takes is what the choice writes, per kind.
#[test]
fn t1_the_writable_extensions_are_the_choice_s() {
    assert_eq!(writable_extensions(DOC), ["docx", "docm", "dotx", "dotm", "odt", "md", "markdown"]);
    assert_eq!(writable_extensions(LAW), ["docx", "docm", "dotx", "dotm", "odt", "md", "markdown", "xml", "lawtext"]);
    assert_eq!(writable_extensions(BOOK), ["xlsx", "xlsm", "xltx", "xltm", "xls", "ods", "csv", "tsv", "tab", "txt"]);
    assert_eq!(writable_extensions(DECK), ["pptx", "pptm", "potx", "potm", "ppsx", "ppsm", "odp"]);
    assert_eq!(writable_extensions(MARP), ["md", "markdown", "pptx", "pptm", "potx", "potm", "ppsx", "ppsm", "odp"]);
    assert_eq!(writable_extensions(DRAWING), ["vsdx"]);
}
