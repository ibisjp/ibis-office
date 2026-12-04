// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #351: an OpenDocument file nested without end (groups in groups, lists in lists, sections, spans, tables) is read, and made into OOXML, in the 2 MiB stack a thread has by default,
//! and ends with a result or a reason; it does not overflow the stack (the whole program is gone then).
use ibis_ooxml::zip::{EntryMeta, Writer, STORED, crc32};
use std::sync::mpsc;
use std::time::Duration;

const DEPTH: usize = 20_000;

fn package(mime: &str, body: &str) -> Vec<u8> {
    let content = format!(
        r#"<office:document-content office:version="1.3" xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:presentation="urn:oasis:names:tc:opendocument:xmlns:presentation:1.0"><office:automatic-styles/><office:body>{body}</office:body></office:document-content>"#
    );
    let mut zip = Writer::new();
    let mime = mime.as_bytes();
    zip.add_raw("mimetype", EntryMeta::new(), STORED, crc32(mime), mime.len(), mime).unwrap();
    zip.add("content.xml", EntryMeta::new(), content.as_bytes()).unwrap();
    zip.finish().unwrap()
}

fn within(data: Vec<u8>, what: &'static str) {
    let (send, receive) = mpsc::channel();
    std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(move || {
            let _ = ibis_odf::read(&data);
            let _ = ibis_odf::to_ooxml(&data);
            let _ = send.send(());
        })
        .unwrap();
    if receive.recv_timeout(Duration::from_secs(60)).is_err() {
        panic!("{what}: not read in 60 s");
    }
}

fn nest(open: &str, close: &str, core: &str) -> String {
    format!("{}{core}{}", open.repeat(DEPTH), close.repeat(DEPTH))
}

const TEXT: &str = "application/vnd.oasis.opendocument.text";
const PRESENTATION: &str = "application/vnd.oasis.opendocument.presentation";
const SPREADSHEET: &str = "application/vnd.oasis.opendocument.spreadsheet";

#[test]
fn odt_lists_nested() {
    within(package(TEXT, &format!("<office:text>{}</office:text>", nest("<text:list><text:list-item>", "</text:list-item></text:list>", "<text:p>x</text:p>"))), "odt lists");
}
#[test]
fn odt_sections_nested() {
    within(package(TEXT, &format!("<office:text>{}</office:text>", nest("<text:section>", "</text:section>", "<text:p>x</text:p>"))), "odt sections");
}
#[test]
fn odt_spans_nested() {
    within(package(TEXT, &format!("<office:text><text:p>{}</text:p></office:text>", nest("<text:span>", "</text:span>", "x"))), "odt spans");
}
#[test]
fn odt_tables_nested() {
    within(package(TEXT, &format!("<office:text>{}</office:text>", nest("<table:table><table:table-row><table:table-cell>", "</table:table-cell></table:table-row></table:table>", "<text:p>x</text:p>"))), "odt tables");
}
#[test]
fn odp_groups_nested() {
    within(package(PRESENTATION, &format!("<office:presentation><draw:page draw:name=\"s\">{}</draw:page></office:presentation>", nest("<draw:g>", "</draw:g>", "<draw:rect svg:width=\"1cm\" svg:height=\"1cm\"/>"))), "odp groups");
}
#[test]
fn odp_frames_nested() {
    within(package(PRESENTATION, &format!("<office:presentation><draw:page draw:name=\"s\">{}</draw:page></office:presentation>", nest("<draw:frame><draw:text-box>", "</draw:text-box></draw:frame>", "<text:p>x</text:p>"))), "odp frames");
}
#[test]
fn ods_groups_nested() {
    within(package(SPREADSHEET, &format!("<office:spreadsheet><table:table table:name=\"t\"><table:shapes>{}</table:shapes></table:table></office:spreadsheet>", nest("<draw:g>", "</draw:g>", "<draw:rect svg:width=\"1cm\" svg:height=\"1cm\"/>"))), "ods groups");
}
#[test]
fn ods_row_groups_nested() {
    within(package(SPREADSHEET, &format!("<office:spreadsheet><table:table table:name=\"t\">{}</table:table></office:spreadsheet>", nest("<table:table-row-group>", "</table:table-row-group>", "<table:table-row><table:table-cell/></table:table-row>"))), "ods row groups");
}

/// Nested up to the limit (`MAX_ELEMENT_NESTING`) the file is read as the nest it is, in the stack of a thread (the deepest each reader follows).
fn nest_n(open: &str, close: &str, n: usize, core: &str) -> String {
    format!("{}{core}{}", open.repeat(n), close.repeat(n))
}
#[test]
fn odt_lists_at_the_limit() {
    let n = (ibis_ooxml::nesting::MAX_ELEMENT_NESTING - 12) / 2;
    within(package(TEXT, &format!("<office:text>{}</office:text>", nest_n("<text:list><text:list-item>", "</text:list-item></text:list>", n, "<text:p>x</text:p>"))), "odt lists at the limit");
}
#[test]
fn odt_sections_at_the_limit() {
    let n = ibis_ooxml::nesting::MAX_ELEMENT_NESTING - 12;
    within(package(TEXT, &format!("<office:text>{}</office:text>", nest_n("<text:section>", "</text:section>", n, "<text:p>x</text:p>"))), "odt sections at the limit");
}
#[test]
fn odp_groups_at_the_limit() {
    let n = ibis_ooxml::nesting::MAX_ELEMENT_NESTING - 12;
    within(package(PRESENTATION, &format!("<office:presentation><draw:page draw:name=\"s\">{}</draw:page></office:presentation>", nest_n("<draw:g>", "</draw:g>", n, "<draw:rect svg:width=\"1cm\" svg:height=\"1cm\"/>"))), "odp groups at the limit");
}

/// A package whose `content.xml` is small and whose other part (`styles.xml`, `meta.xml`, `settings.xml`) nests elements without end (GitHub issues #350, #351: every part is checked, not only the content).
fn package_with_deep_part(mime: &str, body: &str, part: &str) -> Vec<u8> {
    let small = package(mime, body);
    // Rebuild: the same entries and the deep one.
    let content = format!(
        r#"<office:document-content office:version="1.3" xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"><office:body>{body}</office:body></office:document-content>"#
    );
    drop(small);
    let deep = format!(
        r#"<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0">{}</office:document-styles>"#,
        nest("<style:style>", "</style:style>", "")
    );
    let mut zip = Writer::new();
    let mime = mime.as_bytes();
    zip.add_raw("mimetype", EntryMeta::new(), STORED, crc32(mime), mime.len(), mime).unwrap();
    zip.add("content.xml", EntryMeta::new(), content.as_bytes()).unwrap();
    zip.add(part, EntryMeta::new(), deep.as_bytes()).unwrap();
    zip.finish().unwrap()
}

#[test]
fn every_part_of_every_kind_nested_without_end() {
    for (mime, body) in [
        (TEXT, "<office:text><text:p>x</text:p></office:text>"),
        (PRESENTATION, "<office:presentation><draw:page draw:name=\"a\"/></office:presentation>"),
        (SPREADSHEET, "<office:spreadsheet><table:table table:name=\"a\"/></office:spreadsheet>"),
    ] {
        for part in ["styles.xml", "meta.xml", "settings.xml"] {
            within(package_with_deep_part(mime, body, part), "a part nested without end");
        }
    }
}
