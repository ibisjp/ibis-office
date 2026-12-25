// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #499: an OOXML package (docx, xlsx, pptx) whose XML is written another way that XML allows, the meaning unchanged, is read as the same
//! document: every part in UTF-16 (LE or BE, with a byte order mark; OPC, ECMA-376 Part 2, allows UTF-8 and UTF-16), attributes in `'` quotes, spaces around
//! `=`, the main namespaces under other prefixes (`ns0:`, and the default namespace of an xlsx part or a relationships part under a prefix). Word, Excel and
//! PowerPoint read all of them the same (tasks/doc/test-design/issue-499.md). The packages are rewritten here, from committed fixtures, by a small XML tag
//! rewriter, and read with `ibis_formats::read`: the document read must equal the one read from the original (its `Debug`, the file's size left out). Each part is also
//! rewritten alone, so that every part a reader takes (the reading paths, listed by the parts of the fixtures) is checked on its own: a part that goes round the
//! shared entrance fails there even when the others do not. The tests: `tasks/doc/test-design/issue-499.md`.

use std::collections::HashMap;
use std::sync::Arc;

use crate::export::{Format, Options, export};

/// The forms of XML the issue names (and a UTF-8 byte order mark, which reads now: kept so).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Form {
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    Single,
    Spaced,
    Prefix,
}

const FORMS: [Form; 5] = [Form::Utf16Le, Form::Utf16Be, Form::Single, Form::Spaced, Form::Prefix];

/// The committed packages rewritten: their parts are the reading paths checked (docx: document, styles, settings, numbering, fonts, theme, web settings, custom
/// XML, comments and notes; xlsx: workbook, sheets, shared strings, styles, theme, drawing, chart, rich values, metadata, calc chain; pptx: presentation,
/// slides, layouts, master, themes, notes master, properties, table styles).
const FIXTURES: [&str; 9] = [
    "test/fixtures/office-truth/499-xml-forms/punctuation.docx",
    "test/fixtures/docx-form/full-school-record/template.docx",
    "test/fixtures/docx-form/k0086-word-made-styles.docx",
    "test/fixtures/office-truth/k0278/notes.docx",
    "test/fixtures/office-truth/189-drawings-printed/drawings-0.xlsx",
    "test/fixtures/office-truth/issue395-excel.xlsx",
    "test/fixtures/office-truth/498-rotated-short-row/short-row.xlsx",
    "test/fixtures/pptx-truth/k0119/t74.pptx",
    "test/fixtures/issue464/pptx/p04_view_grid_and_guides.pptx",
];

/// The namespaces whose prefixes `Form::Prefix` renames (to `ns<index>`).
const MAIN: [&str; 10] = [
    "http://schemas.openxmlformats.org/wordprocessingml/2006/main",
    "http://schemas.openxmlformats.org/drawingml/2006/main",
    "http://schemas.openxmlformats.org/presentationml/2006/main",
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships",
    "http://schemas.openxmlformats.org/drawingml/2006/chart",
    "http://schemas.openxmlformats.org/spreadsheetml/2006/main",
    "http://schemas.openxmlformats.org/package/2006/relationships",
    "http://schemas.openxmlformats.org/package/2006/content-types",
    "http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing",
    "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing",
];

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture(path: &str) -> Vec<u8> {
    std::fs::read(root().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn is_xml_part(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".xml") || lower.ends_with(".rels")
}

/// The index after the `>` that ends the tag starting at `start` (a `>` inside a quoted value does not end it).
fn tag_end(xml: &str, start: usize) -> usize {
    let mut quote = None;
    for (i, c) in xml[start + 1..].char_indices() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), c) if c == q => quote = None,
            (None, '>') => return start + 1 + i + 1,
            _ => {}
        }
    }
    panic!("a tag not closed at {start}")
}

/// The prefixes declared for the main namespaces in `xml` (`xmlns:p="…"`), each with its new name; and the new prefix of the default namespace, if the part has
/// one default namespace declaration only and it is a main namespace.
fn prefixes(xml: &str) -> (HashMap<String, String>, Option<String>) {
    let mut map = HashMap::new();
    let mut defaults = Vec::new();
    let mut i = 0;
    while let Some(at) = xml[i..].find("xmlns") {
        let s = i + at + 5;
        i = s;
        let rest = &xml[s..];
        let (prefix, after) = if let Some(r) = rest.strip_prefix(':') {
            let n = r.find(|c: char| c == '=' || c.is_whitespace()).unwrap_or(0);
            (Some(&r[..n]), &r[n..])
        } else {
            (None, rest)
        };
        let after = after.trim_start();
        let Some(after) = after.strip_prefix('=') else { continue };
        let after = after.trim_start();
        let Some(q) = after.chars().next().filter(|c| *c == '"' || *c == '\'') else { continue };
        let Some(end) = after[1..].find(q) else { continue };
        let uri = &after[1..1 + end];
        let index = MAIN.iter().position(|m| *m == uri);
        match prefix {
            Some(p) => {
                if let Some(index) = index {
                    map.insert(p.to_string(), format!("ns{index}"));
                }
            }
            None => defaults.push(index),
        }
    }
    // A prefix named in markup compatibility's lists (`mc:Ignorable="x"`, `Requires`, `ProcessContent`, `MustUnderstand`) keeps its name: the list names it
    // by its prefix (renamed, Excel refuses the part: `xl/richData/rdRichValueTypes.xml` of issue395-excel.xlsx, 2026-12-23).
    for list in ["Ignorable", "Requires", "ProcessContent", "MustUnderstand"] {
        let mut at = 0;
        while let Some(i) = xml[at..].find(list) {
            at += i + list.len();
            let rest = xml[at..].trim_start();
            let Some(rest) = rest.strip_prefix('=') else { continue };
            let rest = rest.trim_start();
            let Some(q) = rest.chars().next().filter(|c| *c == '"' || *c == '\'') else { continue };
            let Some(end) = rest[1..].find(q) else { continue };
            for name in rest[1..1 + end].split_whitespace() {
                map.remove(name.split(':').next().unwrap_or(name));
            }
        }
    }
    let default = match defaults.as_slice() {
        [Some(index)] => Some(format!("ns{index}")),
        _ => None,
    };
    (map, default)
}

/// One tag (`<…>`, not a comment, a processing instruction or CDATA) written in `form`.
fn rewrite_tag(tag: &str, form: Form, map: &HashMap<String, String>, default: Option<&str>) -> String {
    let inner = &tag[1..tag.len() - 1];
    let (closing, inner) = match inner.strip_prefix('/') {
        Some(r) => (true, r),
        None => (false, inner),
    };
    let (inner, empty) = match inner.trim_end().strip_suffix('/') {
        Some(r) => (r, true),
        None => (inner, false),
    };
    let name_end = inner.find(|c: char| c.is_whitespace()).unwrap_or(inner.len());
    let rename = |name: &str, element: bool| -> String {
        if form != Form::Prefix {
            return name.to_string();
        }
        if name == "xmlns" {
            return default.map_or(name.to_string(), |d| format!("xmlns:{d}"));
        }
        if let Some(p) = name.strip_prefix("xmlns:") {
            return format!("xmlns:{}", map.get(p).map_or(p, |s| s.as_str()));
        }
        match name.split_once(':') {
            Some((p, local)) => format!("{}:{local}", map.get(p).map_or(p, |s| s.as_str())),
            None if element => default.map_or(name.to_string(), |d| format!("{d}:{name}")),
            None => name.to_string(),
        }
    };
    let mut out = String::with_capacity(tag.len() + 16);
    out.push('<');
    if closing {
        out.push('/');
    }
    out.push_str(&rename(&inner[..name_end], true));
    let mut rest = &inner[name_end..];
    loop {
        rest = rest.trim_start();
        if rest.is_empty() {
            break;
        }
        let n = rest.find(|c: char| c == '=' || c.is_whitespace()).expect("an attribute's name");
        let name = &rest[..n];
        let after = rest[n..].trim_start().strip_prefix('=').expect("an attribute's =").trim_start();
        let q = after.chars().next().expect("a quote");
        let end = after[1..].find(q).expect("the closing quote");
        let value = &after[1..1 + end];
        rest = &after[end + 2..];
        let quote = match form {
            Form::Single if !value.contains('\'') => '\'',
            Form::Single => '"',
            _ => q,
        };
        let eq = if form == Form::Spaced { " = " } else { "=" };
        out.push(' ');
        out.push_str(&rename(name, false));
        out.push_str(eq);
        out.push(quote);
        out.push_str(value);
        out.push(quote);
    }
    if empty {
        out.push('/');
    }
    out.push('>');
    out
}

/// `xml` written in `form`, as bytes.
fn rewrite(xml: &str, form: Form) -> Vec<u8> {
    let xml = xml.strip_prefix('\u{feff}').unwrap_or(xml);
    let tags = matches!(form, Form::Single | Form::Spaced | Form::Prefix);
    let (map, default) = if form == Form::Prefix { prefixes(xml) } else { Default::default() };
    let mut out = String::with_capacity(xml.len() * 5 / 4);
    let mut i = 0;
    while let Some(at) = xml[i..].find('<') {
        let s = i + at;
        out.push_str(&xml[i..s]);
        let rest = &xml[s..];
        let special = [("<!--", "-->"), ("<![CDATA[", "]]>"), ("<?", "?>"), ("<!", ">")].into_iter().find(|(open, _)| rest.starts_with(open));
        let e = match special {
            Some((_, close)) => s + rest.find(close).expect("closed") + close.len(),
            None => tag_end(xml, s),
        };
        let chunk = &xml[s..e];
        if chunk.starts_with("<?xml ") && matches!(form, Form::Utf16Le | Form::Utf16Be) {
            out.push_str(&chunk.replace("encoding=\"UTF-8\"", "encoding=\"UTF-16\"").replace("encoding=\"utf-8\"", "encoding=\"UTF-16\"").replace("encoding='UTF-8'", "encoding='UTF-16'"));
        } else if special.is_none() && tags {
            out.push_str(&rewrite_tag(chunk, form, &map, default.as_deref()));
        } else {
            out.push_str(chunk);
        }
        i = e;
    }
    out.push_str(&xml[i..]);
    match form {
        Form::Utf8Bom => [b"\xef\xbb\xbf".as_slice(), out.as_bytes()].concat(),
        Form::Utf16Le => [0xff, 0xfe].into_iter().chain(out.encode_utf16().flat_map(u16::to_le_bytes)).collect(),
        Form::Utf16Be => [0xfe, 0xff].into_iter().chain(out.encode_utf16().flat_map(u16::to_be_bytes)).collect(),
        _ => out.into_bytes(),
    }
}

/// The names of the XML parts of `package`.
fn xml_parts(package: &[u8]) -> Vec<String> {
    let archive = ibis_ooxml::zip::Archive::new(Arc::from(package)).expect("a zip");
    archive.entries().iter().map(|e| e.name.clone()).filter(|n| is_xml_part(n)).collect()
}

/// `package` with the XML parts `pick` chooses written in `form`.
fn repackaged(package: &[u8], form: Form, pick: impl Fn(&str) -> bool) -> Vec<u8> {
    let archive = ibis_ooxml::zip::Archive::new(Arc::from(package)).expect("a zip");
    let mut writer = ibis_ooxml::zip::Writer::new();
    for entry in archive.entries() {
        let data = archive.read(entry).expect("an entry");
        let data = match std::str::from_utf8(&data) {
            Ok(xml) if is_xml_part(&entry.name) && pick(&entry.name) => rewrite(xml, form),
            _ => data,
        };
        writer.add(&entry.name, entry.meta, &data).expect("written");
    }
    writer.finish().expect("a zip")
}

/// The document read from `package`, without what depends on the file's bytes and not on its XML: the file's size (for `FILESIZE` fields), in the flow and
/// in each page's copy of it. Two are compared with `PartialEq` (which leaves out what depends on the reads before, such as the number a sheet's cells are told
/// by) and, where they differ, shown by their `Debug`.
fn read(package: &[u8]) -> Result<ibis_doc_model::model::Presentation, String> {
    let mut presentation = ibis_formats::read(package).map_err(|e| format!("{e:?}"))?;
    if let Some(flow) = presentation.flow.as_mut() {
        Arc::make_mut(flow).file_size = None;
    }
    for slide in &mut presentation.slides {
        for shape in &mut slide.shapes {
            if let ibis_doc_model::model::ShapeKind::Page { document, .. } = &mut shape.kind {
                Arc::make_mut(document).file_size = None;
            }
        }
    }
    Ok(presentation)
}

/// Where two documents read differ: the first line of their `Debug` that differs, after the twelve before it (a map's order can differ too: then the first
/// line shown may be one of those).
fn first_difference(a: &ibis_doc_model::model::Presentation, b: &ibis_doc_model::model::Presentation) -> String {
    let (a, b) = (format!("{a:#?}"), format!("{b:#?}"));
    let lines: Vec<&str> = a.lines().collect();
    for (i, (x, y)) in a.lines().zip(b.lines()).enumerate() {
        if x != y {
            let context: Vec<&str> = lines[i.saturating_sub(12)..i].iter().map(|l| l.trim()).collect();
            return format!("line {i} (after {}): {} | {}", context.join(" "), x.trim(), y.trim());
        }
    }
    "the lengths".into()
}

/// The fixtures that read differently in `form` from the original, rewritten whole (`alone` false) or part by part (`alone` true): (cases checked, failures).
fn differences(form: Form, alone: bool) -> (usize, Vec<String>) {
    let mut count = 0;
    let mut bad = Vec::new();
    let out = crate::test_support::private_dir("issue499_forms");
    std::fs::create_dir_all(&out).unwrap();
    for path in FIXTURES {
        let original = fixture(path);
        let expected = read(&original).unwrap_or_else(|e| panic!("{path}: the original does not read: {e}"));
        let cases: Vec<Option<String>> = if alone { xml_parts(&original).into_iter().map(Some).collect() } else { vec![None] };
        for part in cases {
            count += 1;
            let bytes = repackaged(&original, form, |name| part.as_deref().is_none_or(|p| p == name));
            if part.is_none() {
                let name = std::path::Path::new(path).file_name().unwrap().to_string_lossy();
                std::fs::write(out.join(format!("{form:?}-{name}")), &bytes).unwrap();
            }
            let what = format!("{path} {}", part.as_deref().unwrap_or("(every part)"));
            match read(&bytes) {
                Err(e) => bad.push(format!("{what}: does not open: {e}")),
                Ok(got) if got != expected => bad.push(format!("{what}: reads differently: {}", first_difference(&expected, &got))),
                Ok(_) => {}
            }
        }
    }
    (count, bad)
}

fn check(form: Form, alone: bool) {
    let (count, bad) = differences(form, alone);
    assert!(count >= FIXTURES.len());
    assert!(bad.is_empty(), "{form:?}: {} of {count} read differently from the original:\n{}", bad.len(), bad.join("\n"));
}

/// T1–T5: every part of each fixture written in one form at once reads as the original.
#[test]
fn issue499_a_package_all_in_utf16_le_reads_as_the_utf8_one() {
    check(Form::Utf16Le, false);
}

#[test]
fn issue499_a_package_all_in_utf16_be_reads_as_the_utf8_one() {
    check(Form::Utf16Be, false);
}

#[test]
fn issue499_attributes_in_single_quotes_read_as_in_double_quotes() {
    check(Form::Single, false);
}

#[test]
fn issue499_spaces_around_the_equals_sign_read_as_without() {
    check(Form::Spaced, false);
}

#[test]
fn issue499_other_namespace_prefixes_read_as_the_usual_ones() {
    check(Form::Prefix, false);
}

/// T6: a UTF-8 byte order mark reads now; it stays so.
#[test]
fn issue499_a_utf8_byte_order_mark_reads_as_without() {
    check(Form::Utf8Bom, false);
}

/// T7 (the rule that every reading path goes through the one entrance): each XML part of each fixture written alone in each form reads as the original, so a
/// reader that takes a part round the entrance (its own UTF-8 conversion or a search for `w:val="` in the text) fails on that part, even an optional part read
/// as missing when it does not decode (the issue's `sharedStrings.xml` in UTF-16: the strings vanished without an error).
#[test]
fn issue499_every_part_alone_in_every_form_reads_as_the_original() {
    let mut all = Vec::new();
    let mut count = 0;
    for form in FORMS {
        let (n, bad) = differences(form, true);
        count += n;
        all.extend(bad.into_iter().map(|b| format!("{form:?} {b}")));
    }
    assert!(count > 200, "the parts of the fixtures: {count}");
    assert!(all.is_empty(), "{} of {count} cases read differently from the original:\n{}", all.len(), all.join("\n"));
}

/// The lines of `pdf`'s text, each as one string without spaces (`pdftotext -bbox-layout`: a `<line>` of words): equal lines are equal line breaks.
fn words(pdf: &std::path::Path) -> Vec<String> {
    let output = crate::test_support::pdftotext().args(["-bbox-layout", "-enc", "UTF-8"]).arg(pdf).arg("-").output().expect("pdftotext（poppler）が要る");
    assert!(output.status.success(), "pdftotext {}", pdf.display());
    let text = String::from_utf8_lossy(&output.stdout);
    let mut lines = Vec::new();
    for line in text.split("<line").skip(1) {
        let line = &line[..line.find("</line>").unwrap_or(line.len())];
        let mut joined = String::new();
        for word in line.split("<word").skip(1) {
            let (Some(a), Some(b)) = (word.find('>'), word.find("</word>")) else { continue };
            joined.push_str(&word[a + 1..b]);
        }
        lines.push(joined.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">"));
    }
    lines
}

fn printed(data: &[u8], name: &str, ext: &str) -> std::path::PathBuf {
    let presentation = ibis_formats::read(data).expect("a document");
    let out_dir = crate::test_support::private_dir(&format!("issue499_{name}"));
    std::fs::create_dir_all(&out_dir).unwrap();
    let options = Options {
        format: Format::Pdf,
        out_dir: out_dir.clone(),
        name: name.into(),
        width: 1920,
        slides: Vec::new(),
        layout: false,
        file_name: Some(format!("{name}.{ext}")),
        print_backgrounds: false,
        print_hidden_text: false,
        print_markup: true,
        color: Default::default(),
        handout: None,
        frame: false,
        handout_landscape: false,
        dpi: 0,
        paper: None,
        fit_paper: true,
        notes_pages: false,
        outline_pages: false,
        notes_source: None,
        pdfa: None,
        handout_marks: Default::default(),
        markup_view: Default::default(),
    };
    export(presentation, &options).expect("the PDF");
    out_dir.join(format!("{name}.pdf"))
}

/// T8: the document whose settings squeeze punctuation (compressPunctuation, compatibility mode 15) breaks its lines in every form where it breaks them in the
/// usual form (`"` quotes, prefix `w`, UTF-8): the settings are read in each. (Word printed all five forms the same, `word.pdf`, 2026-12-22. Where this program's
/// lines stand against Word's in the usual form is not #499: that is the line layout's own tests.)
#[test]
fn issue499_word_settings_in_every_form_break_the_lines_as_in_the_usual_form() {
    let original = fixture(FIXTURES[0]);
    let usual = words(&printed(&original, "punctuation-usual", "docx"));
    assert!(usual.len() >= 8, "the usual form's lines: {usual:?}");
    let mut bad = Vec::new();
    for form in [Form::Single, Form::Spaced, Form::Prefix, Form::Utf16Le, Form::Utf16Be] {
        let data = repackaged(&original, form, |_| true);
        let name = format!("punctuation-{form:?}");
        let ours = std::panic::catch_unwind(|| words(&printed(&data, &name, "docx")));
        match ours {
            Err(_) => bad.push(format!("{form:?}: not printed")),
            Ok(ours) if ours != usual => {
                let at = ours.iter().zip(&usual).position(|(a, b)| a != b).unwrap_or(ours.len().min(usual.len()));
                bad.push(format!("{form:?}: line {at}: {:?}, in the usual form {:?}", ours.get(at), usual.get(at)));
            }
            Ok(_) => {}
        }
    }
    assert!(bad.is_empty(), "lines broken elsewhere than in the usual form:\n{}", bad.join("\n"));
}

/// T8b: the reporter's two documents (`test/github-issue/499/settings-double-quote.docx` and `settings-single-quote.docx`, only `word/settings.xml`'s quotes
/// differ; kept in ibisWorks: `scripts/test-data.py pull`) break their lines in the same places, as in Word (41 characters in each of lines 1 to 4, Word 365 for
/// Windows, `word/*.pdf` beside them, 2026-12-22; ibisOffice 0.8.13 broke the single-quoted one at 40, 41, 40, 39).
#[test]
fn issue499_the_reporters_single_quoted_settings_break_the_lines_as_the_double_quoted() {
    let dir = root().join("test/github-issue/499");
    let read = |name: &str| std::fs::read(dir.join(name)).unwrap_or_else(|_| panic!("test/github-issue/499/{name}（python3 -X utf8 -I scripts/test-data.py pull）"));
    let double = words(&printed(&read("settings-double-quote.docx"), "reporter-double", "docx"));
    let single = words(&printed(&read("settings-single-quote.docx"), "reporter-single", "docx"));
    let word = words(&dir.join("word/settings-single-quote.pdf"));
    assert_eq!(word, words(&dir.join("word/settings-double-quote.pdf")), "Word breaks the two the same");
    assert_eq!(single, double, "the single-quoted settings break the lines elsewhere than the double-quoted ones");
}

/// T9: the reporter's workbook (all its XML UTF-16, as MetaTrader 5 writes; `test/github-issue/499/utf16-xml.xlsx`, kept in ibisWorks: `scripts/test-data.py pull`)
/// opens, and its page has the text of Excel's (`excel/utf16-xml.pdf` beside it, Excel 365 for Windows by COM, 2026-12-22).
#[test]
fn issue499_the_reporters_utf16_workbook_opens_with_excels_text() {
    let dir = root().join("test/github-issue/499");
    let data = std::fs::read(dir.join("utf16-xml.xlsx")).expect("test/github-issue/499/utf16-xml.xlsx（python3 -X utf8 -I scripts/test-data.py pull）");
    let excel = words(&dir.join("excel/utf16-xml.pdf"));
    assert!(!excel.is_empty());
    let ours = words(&printed(&data, "utf16-xml", "xlsx"));
    assert_eq!(ours, excel, "the text of ibisOffice's page and of Excel's");
}

/// The encoding an XML part's declaration names (lowercase), if any.
fn declared(text: &str) -> Option<String> {
    let decl = text.strip_prefix('\u{feff}').unwrap_or(text);
    let decl = &decl[..decl.find("?>")?];
    let at = decl.find("encoding")?;
    let v = decl[at + 8..].trim_start().strip_prefix('=')?.trim_start();
    let q = v.chars().next()?;
    Some(v[1..1 + v[1..].find(q)?].to_ascii_lowercase())
}

/// `package` opened and saved as it is (no change).
fn saved(package: Vec<u8>) -> Result<Vec<u8>, String> {
    let opened = ibis_formats::save::open(package).map_err(|e| format!("does not open: {e:?}"))?;
    opened.source.save(&opened.presentation, ibis_formats::save::SaveOptions::default()).map_err(|e| format!("does not save: {e:?}"))
}

/// T10: a package read in UTF-16 and saved as it is (no change) makes a package each of whose XML parts is in the encoding its declaration names (the parts kept
/// as they were and those written anew), and which reads as the UTF-8 original saved the same way.
#[test]
fn issue499_a_utf16_package_saved_declares_the_encoding_of_its_bytes_and_reads_back() {
    let mut bad = Vec::new();
    let out = crate::test_support::private_dir("issue499_saved");
    std::fs::create_dir_all(&out).unwrap();
    for path in FIXTURES {
        let original = fixture(path);
        let expected = read(&saved(original.clone()).unwrap_or_else(|e| panic!("{path}: {e}"))).unwrap();
        let saved = match saved(repackaged(&original, Form::Utf16Le, |_| true)) {
            Err(e) => {
                bad.push(format!("{path}: {e}"));
                continue;
            }
            Ok(bytes) => bytes,
        };
        // Kept for T13 (the saved packages opened in Office, `office_truth_win.ps1`).
        std::fs::write(out.join(std::path::Path::new(path).file_name().unwrap()), &saved).unwrap();
        let archive = ibis_ooxml::zip::Archive::new(Arc::from(saved.as_slice())).expect("a zip");
        for entry in archive.entries().iter().filter(|e| is_xml_part(&e.name)) {
            let data = archive.read(entry).unwrap();
            let (bytes_are, text) = if data.starts_with(&[0xff, 0xfe]) {
                let units: Vec<u16> = data[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                ("utf-16", String::from_utf16_lossy(&units))
            } else if data.starts_with(&[0xfe, 0xff]) {
                let units: Vec<u16> = data[2..].chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
                ("utf-16", String::from_utf16_lossy(&units))
            } else {
                ("utf-8", String::from_utf8_lossy(&data).into_owned())
            };
            let named = declared(&text).unwrap_or_else(|| "utf-8".into());
            if named != bytes_are {
                bad.push(format!("{path} {}: the declaration says {named}, the bytes are {bytes_are}", entry.name));
            }
        }
        match read(&saved) {
            Err(e) => bad.push(format!("{path}: the saved package does not open: {e}")),
            Ok(got) if got != expected => bad.push(format!("{path}: the saved package reads differently: {}", first_difference(&expected, &got))),
            Ok(_) => {}
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
