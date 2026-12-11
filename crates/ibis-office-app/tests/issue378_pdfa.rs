// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #378 (design: `tasks/doc/test-design/issue-378-pdfa.md`): `--export pdfa-2b` and `--export pdfa-3b` write a PDF/A of a document, spreadsheet or presentation.
//! What is read here from the PDF itself (without veraPDF): the XMP's `pdfaid` and the document's properties (T02), the text and pages against the plain `pdf` (T03),
//! the OutputIntent (T20), the source file embedded in a 3b and none in a 2b (T40, T41), a document that cannot be a PDF/A fails and leaves no file (T14, T50),
//! and the MCP's `app_export_document` (T61). Whether the files pass veraPDF (T01 and the others marked V) is checked where veraPDF is installed.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use ibis_office_pdf::ibis_pdf::PdfContainer;
use ibis_office_pdf::ibis_pdf::cos::{CosDict, CosObj};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fresh_dir(name: &str) -> PathBuf {
    let dir = root().join("target/issue378").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `ibisOffice --export <format> --out-dir <out> <file>`: the exit code's success, and the standard error.
fn export(format: &str, file: &Path, out: &Path) -> (bool, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice")).args(["--export", format, "--out-dir"]).arg(out).arg(file).output().expect("the app runs");
    (done.status.success(), String::from_utf8_lossy(&done.stderr).into_owned())
}

fn pdfs_in(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir).map(|d| d.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "pdf")).collect()).unwrap_or_default();
    found.sort();
    found
}

/// Export `file` as `format` into a folder of its own and give the one PDF written.
fn exported(format: &str, file: &Path, out: &Path) -> PathBuf {
    std::fs::create_dir_all(out).unwrap();
    let (ok, said) = export(format, file, out);
    assert!(ok, "{format} of {}: {said}", file.display());
    let found = pdfs_in(out);
    assert_eq!(found.len(), 1, "{format}: one PDF: {found:?}");
    found[0].clone()
}

/// A blank document, spreadsheet or presentation whose properties are `title` and `author` (made with the library, saved in its own format).
fn with_properties(kind: ibis_formats::Kind, title: &str, author: &str) -> Vec<u8> {
    let blank = ibis_formats::blank_file(kind).unwrap();
    let opened = ibis_formats::save::open(blank).unwrap();
    let mut doc = opened.presentation.clone();
    let set = |p: &mut ibis_doc_model::DocProperties| {
        p.title = Some(title.to_string());
        p.creator = Some(author.to_string());
        p.created = Some("2026-12-01T09:30:00Z".to_string());
    };
    if let Some(flow) = doc.flow.as_mut() {
        set(&mut Arc::make_mut(flow).properties);
    } else if let Some(workbook) = doc.workbook.as_mut() {
        set(&mut Arc::make_mut(workbook).properties);
    } else {
        set(&mut doc.properties);
    }
    opened.source.save(&doc, Default::default()).unwrap()
}

struct Pdf {
    container: PdfContainer,
    catalog: CosDict,
}

impl Pdf {
    fn read(path: &Path) -> Self {
        let mut container = PdfContainer::from_bytes(std::fs::read(path).unwrap()).unwrap();
        let (_, catalog) = container.catalog().unwrap();
        Self { container, catalog }
    }

    fn get(&mut self, obj: &CosObj) -> CosObj {
        self.container.deref(obj).unwrap()
    }

    fn dict_of(&mut self, dict: &CosDict, key: &[u8]) -> Option<CosDict> {
        let obj = self.get(dict.get(key)?);
        match obj {
            CosObj::Dict(d) | CosObj::Stream { dict: d, .. } => Some(d),
            _ => None,
        }
    }

    fn stream_of(&mut self, dict: &CosDict, key: &[u8]) -> Option<(CosDict, Vec<u8>)> {
        match self.get(dict.get(key)?) {
            CosObj::Stream { dict, data } => {
                let bytes = self.container.decode_stream(&dict, &data).unwrap();
                Some((dict, bytes))
            }
            _ => None,
        }
    }

    fn xmp(&mut self) -> String {
        let catalog = self.catalog.clone();
        let (_, bytes) = self.stream_of(&catalog, b"Metadata").expect("the catalog has /Metadata");
        String::from_utf8_lossy(&bytes).into_owned()
    }

    fn info_text(&mut self, key: &[u8]) -> Option<String> {
        let trailer = self.container.revisions().last()?.trailer.clone();
        let info = self.dict_of(&trailer, b"Info")?;
        match self.get(info.get(key)?) {
            CosObj::Str(s) => Some(s.to_text_lossy()),
            _ => None,
        }
    }

    fn array_of(&mut self, dict: &CosDict, key: &[u8]) -> Vec<CosObj> {
        match dict.get(key).map(|o| self.get(o)) {
            Some(CosObj::Array(items)) => items,
            _ => Vec::new(),
        }
    }

    /// The embedded files' specifications (the name tree `/Names /EmbeddedFiles`, one level of `/Kids` or the root's `/Names`).
    fn embedded_files(&mut self) -> Vec<CosDict> {
        let catalog = self.catalog.clone();
        let Some(names) = self.dict_of(&catalog, b"Names") else { return Vec::new() };
        let Some(tree) = self.dict_of(&names, b"EmbeddedFiles") else { return Vec::new() };
        let mut leaves = vec![tree.clone()];
        for kid in self.array_of(&tree, b"Kids") {
            if let CosObj::Dict(d) = self.get(&kid) {
                leaves.push(d);
            }
        }
        let mut specs = Vec::new();
        for leaf in leaves {
            let pairs = self.array_of(&leaf, b"Names");
            for pair in pairs.chunks(2) {
                if let [_, spec] = pair
                    && let CosObj::Dict(d) = self.get(spec)
                {
                    specs.push(d);
                }
            }
        }
        specs
    }

    fn page_count(&mut self) -> i64 {
        let catalog = self.catalog.clone();
        self.dict_of(&catalog, b"Pages").and_then(|p| p.get_int(b"Count")).unwrap_or(0)
    }
}

fn tag<'a>(xmp: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}>");
    let at = xmp.find(&open)? + open.len();
    let end = xmp[at..].find(&format!("</{name}>"))?;
    Some(&xmp[at..at + end])
}

fn fixtures() -> bool {
    ibis_doc_model::test_fixture::folder("editing").is_some()
}

const KINDS: [(ibis_formats::Kind, &str); 3] = [(ibis_formats::Kind::Document, "docx"), (ibis_formats::Kind::Workbook, "xlsx"), (ibis_formats::Kind::Presentation, "pptx")];
const PARTS: [(&str, &str); 2] = [("pdfa-2b", "2"), ("pdfa-3b", "3")];

/// T02 (R3): the XMP says the part and the conformance B; its title, author and date of making are the document's properties, and the information dictionary says the same.
#[test]
fn issue378_t02_the_xmp_says_the_part_and_the_documents_properties() {
    let dir = fresh_dir("t02");
    for (kind, extension) in KINDS {
        let file = dir.join(format!("props.{extension}"));
        std::fs::write(&file, with_properties(kind, "決算の報告 Q3", "山田 花子")).unwrap();
        for (format, part) in PARTS {
            let pdf = exported(format, &file, &dir.join(format!("{extension}-{format}")));
            let mut pdf = Pdf::read(&pdf);
            let xmp = pdf.xmp();
            let case = format!("{extension} {format}");
            assert_eq!(tag(&xmp, "pdfaid:part"), Some(part), "{case}: {xmp}");
            assert_eq!(tag(&xmp, "pdfaid:conformance"), Some("B"), "{case}");
            assert!(tag(&xmp, "dc:title").is_some_and(|t| t.contains("決算の報告 Q3")), "{case}: the title: {xmp}");
            assert!(tag(&xmp, "dc:creator").is_some_and(|t| t.contains("山田 花子")), "{case}: the author: {xmp}");
            assert!(tag(&xmp, "xmp:CreateDate").is_some_and(|t| t.starts_with("2026-12-01T09:30:00")), "{case}: the date of making: {xmp}");
            assert!(tag(&xmp, "pdf:Producer").is_some_and(|t| t.starts_with("ibisOffice")), "{case}: the producer");
            assert_eq!(pdf.info_text(b"Title").as_deref(), Some("決算の報告 Q3"), "{case}: /Info /Title is the XMP's");
            assert_eq!(pdf.info_text(b"Author").as_deref(), Some("山田 花子"), "{case}: /Info /Author is the XMP's");
        }
    }
}

/// T03 (R13): a PDF/A has the pages and the text of the plain `pdf` of the same file (the text read back by `--export txt` of each PDF).
#[test]
fn issue378_t03_the_text_and_the_pages_are_the_plain_pdfs() {
    if !fixtures() {
        return;
    }
    let dir = fresh_dir("t03");
    for name in ["docx-report.docx", "active-tab-excel-style.xlsx", "88-review-order.pptx"] {
        let file = root().join("test/editing").join(name);
        let plain = exported("pdf", &file, &dir.join(format!("{name}-pdf")));
        let text_of = |pdf: &Path, out: &Path| {
            std::fs::create_dir_all(out).unwrap();
            let (ok, said) = export("txt", pdf, out);
            assert!(ok, "{said}");
            let txt = std::fs::read_dir(out).unwrap().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "txt")).expect("a text file");
            std::fs::read_to_string(txt).unwrap()
        };
        let plain_text = text_of(&plain, &dir.join(format!("{name}-pdf-txt")));
        let plain_pages = Pdf::read(&plain).page_count();
        assert!(plain_pages > 0 && !plain_text.trim().is_empty(), "{name}: the plain PDF has pages and text");
        for (format, _) in PARTS {
            let archived = exported(format, &file, &dir.join(format!("{name}-{format}")));
            assert_eq!(Pdf::read(&archived).page_count(), plain_pages, "{name} {format}: the pages");
            assert_eq!(text_of(&archived, &dir.join(format!("{name}-{format}-txt"))), plain_text, "{name} {format}: the text");
        }
    }
}

/// T20 (R6): one OutputIntent `/GTS_PDFA1` whose profile is an RGB ICC profile (sRGB, the one krilla carries: CC0, D5 B) in every PDF/A; none in a plain `pdf` is not required.
/// T41 (R12): a 2b embeds no file.
#[test]
fn issue378_t20_t41_an_output_intent_and_no_file_in_a_2b() {
    let dir = fresh_dir("t20");
    for (kind, extension) in KINDS {
        let file = dir.join(format!("blank.{extension}"));
        std::fs::write(&file, ibis_formats::blank_file(kind).unwrap()).unwrap();
        for (format, _) in PARTS {
            let pdf = exported(format, &file, &dir.join(format!("{extension}-{format}")));
            let mut pdf = Pdf::read(&pdf);
            let case = format!("{extension} {format}");
            let catalog = pdf.catalog.clone();
            let intents = pdf.array_of(&catalog, b"OutputIntents");
            assert_eq!(intents.len(), 1, "{case}: one OutputIntent");
            let CosObj::Dict(intent) = pdf.get(&intents[0]) else { panic!("{case}: the intent is a dictionary") };
            assert_eq!(intent.get_name(b"S"), Some(&b"GTS_PDFA1"[..]), "{case}");
            let (profile_dict, profile) = pdf.stream_of(&intent, b"DestOutputProfile").expect("the profile is embedded");
            assert_eq!(profile_dict.get_int(b"N"), Some(3), "{case}: an RGB profile");
            assert!(profile.len() > 128 && &profile[36..40] == b"acsp" && &profile[16..20] == b"RGB ", "{case}: an ICC profile of RGB");
            if format == "pdfa-2b" {
                assert!(pdf.embedded_files().is_empty(), "{case}: a 2b embeds no file");
                assert!(pdf.array_of(&catalog, b"AF").is_empty(), "{case}: a 2b has no /AF");
            }
        }
    }
}

/// T40 (R11): a 3b embeds the file it was made from: one file, `/AFRelationship /Source`, `/F` and `/UF` its name (a Japanese name too), the format's MIME type as `/Subtype`,
/// in the catalog's `/AF`, and the very bytes of the file.
#[test]
fn issue378_t40_a_3b_embeds_the_source_file() {
    let dir = fresh_dir("t40");
    let mimes = [
        ("docx", "application/vnd.openxmlformats-officedocument.wordprocessingml.document"),
        ("xlsx", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"),
        ("pptx", "application/vnd.openxmlformats-officedocument.presentationml.presentation"),
    ];
    for ((kind, extension), (_, mime)) in KINDS.into_iter().zip(mimes) {
        let name = format!("報告書.{extension}");
        let file = dir.join(&name);
        let bytes = with_properties(kind, "報告書", "山田");
        std::fs::write(&file, &bytes).unwrap();
        let pdf = exported("pdfa-3b", &file, &dir.join(extension));
        let mut pdf = Pdf::read(&pdf);
        let specs = pdf.embedded_files();
        assert_eq!(specs.len(), 1, "{extension}: one file");
        let spec = &specs[0];
        assert_eq!(spec.get_name(b"AFRelationship"), Some(&b"Source"[..]), "{extension}");
        let text = |key: &[u8]| match spec.get(key) {
            Some(CosObj::Str(s)) => s.to_text_lossy(),
            _ => String::new(),
        };
        assert_eq!(text(b"UF"), name, "{extension}: /UF is the name");
        assert!(!text(b"F").is_empty(), "{extension}: /F is there");
        let ef = pdf.dict_of(spec, b"EF").expect("/EF");
        let (stream, embedded) = pdf.stream_of(&ef, b"F").expect("the embedded stream");
        assert_eq!(stream.get_name(b"Subtype").map(|s| String::from_utf8_lossy(s).replace("#2F", "/").replace("#2f", "/")), Some(mime.to_string()), "{extension}: the MIME type");
        assert!(embedded == bytes, "{extension}: the bytes of the file");
        let catalog = pdf.catalog.clone();
        let af = pdf.array_of(&catalog, b"AF");
        assert_eq!(af.len(), 1, "{extension}: the catalog's /AF has the file");
    }
}

/// T14, T50 (R4, R14): a letter no font has (U+10FFFD, of the private use plane) cannot be embedded: the plain `pdf` is written, a PDF/A is not; the exit code is not 0,
/// the standard error says PDF/A and why, and no PDF is left in the folder.
#[test]
fn issue378_t14_t50_a_letter_no_font_has_fails_and_leaves_no_file() {
    let dir = fresh_dir("t50");
    let file = dir.join("no-font.csv");
    std::fs::write(&file, "name,letter\nabc,\u{10FFFD}\n").unwrap();
    let plain = dir.join("pdf");
    std::fs::create_dir_all(&plain).unwrap();
    assert!(export("pdf", &file, &plain).0, "the plain PDF is written");
    for (format, _) in PARTS {
        let out = dir.join(format);
        std::fs::create_dir_all(&out).unwrap();
        let (ok, said) = export(format, &file, &out);
        assert!(!ok, "{format}: fails");
        assert!(said.contains("PDF/A") && !said.contains("panicked"), "{format}: says why: {said}");
        assert!(std::fs::read_dir(&out).unwrap().next().is_none(), "{format}: leaves nothing in the folder");
    }
}

/// T61 (R16): the MCP's `app_export_document` writes a PDF/A with the program: a 3b embeds the document under the name it was opened by (not the work's `export.docx`).
#[test]
fn issue378_t61_the_mcp_writes_a_pdfa_and_embeds_the_documents_name() {
    use ibis_doc_service::{Limits, Service};
    use serde_json::json;
    let dir = fresh_dir("t61");
    let file = dir.join("議事録.docx");
    std::fs::write(&file, with_properties(ibis_formats::Kind::Document, "議事録", "山田")).unwrap();
    let dir = dir.canonicalize().unwrap();
    let mut s = Service::new(std::slice::from_ref(&dir), false, Limits::default());
    s.set_exporter(Some(PathBuf::from(env!("CARGO_BIN_EXE_ibisOffice"))));
    let id = s.call("app_open_document", &json!({ "path": dir.join("議事録.docx").to_string_lossy() })).unwrap()["document_id"].as_str().unwrap().to_string();
    for (format, part) in PARTS {
        let out = dir.join(format!("{format}.pdf"));
        s.call("app_export_document", &json!({ "document_id": id, "format": format, "path": out.to_string_lossy(), "overwrite": true })).unwrap_or_else(|e| panic!("{format}: {}", e.code));
        let mut pdf = Pdf::read(&out);
        assert_eq!(tag(&pdf.xmp(), "pdfaid:part"), Some(part), "{format}");
        let names: Vec<String> = pdf.embedded_files().iter().map(|spec| match spec.get(b"UF") {
            Some(CosObj::Str(s)) => s.to_text_lossy(),
            _ => String::new(),
        }).collect();
        if format == "pdfa-3b" {
            assert_eq!(names, ["議事録.docx"], "{format}: the document's own name");
        } else {
            assert!(names.is_empty(), "{format}: no file");
        }
    }
    let wrong = s.call("app_export_document", &json!({ "document_id": id, "format": "pdfa-1b", "path": dir.join("x.pdf").to_string_lossy() }));
    assert!(wrong.is_err(), "a format not in the list is refused");
}

/// The font file `data` with the OS/2 table's `fsType` set to `fs_type` (2: "Restricted License embedding", the font may not be embedded). The tables' checksums are not
/// written again: neither the text system nor krilla reads them.
fn with_fs_type(mut data: Vec<u8>, fs_type: u16) -> Vec<u8> {
    let tables = u16::from_be_bytes([data[4], data[5]]) as usize;
    for i in 0..tables {
        let record = 12 + 16 * i;
        if &data[record..record + 4] == b"OS/2" {
            let offset = u32::from_be_bytes(data[record + 8..record + 12].try_into().unwrap()) as usize;
            data[offset + 8..offset + 10].copy_from_slice(&fs_type.to_be_bytes());
            return data;
        }
    }
    panic!("the font has no OS/2 table")
}

/// T12 (R5, D4 A): a document in a font that does not allow embedding (IBM Plex Sans, OFL, made "Restricted License" for the test under target/; not in the repository)
/// is written as a plain `pdf`, and is not written as a PDF/A: the exit code is not 0, the standard error names the font, and no PDF is left.
#[test]
fn issue378_t12_a_font_that_does_not_allow_embedding_fails_and_names_it() {
    use ibis_doc_service::{Limits, Service};
    use serde_json::json;
    let dir = fresh_dir("t12");
    let fonts = dir.join("fonts");
    std::fs::create_dir_all(&fonts).unwrap();
    let plex = std::fs::read(root().join("crates/ibis-office-app/fonts/IBMPlexSans-Regular.ttf")).unwrap();
    std::fs::write(fonts.join("IBMPlexSans-Restricted.ttf"), with_fs_type(plex, 2)).unwrap();
    // The document: one paragraph in IBM Plex Sans, made with the MCP's tools.
    let dir = dir.canonicalize().unwrap();
    std::fs::write(dir.join("blank.docx"), ibis_formats::blank_file(ibis_formats::Kind::Document).unwrap()).unwrap();
    let mut s = Service::new(std::slice::from_ref(&dir), false, Limits::default());
    let id = s.call("app_open_document", &json!({ "path": dir.join("blank.docx").to_string_lossy() })).unwrap()["document_id"].as_str().unwrap().to_string();
    let text = "Restricted embedding";
    s.call("docx_insert_paragraph", &json!({ "document_id": id, "paragraph": 0, "position": "before", "text": text })).unwrap();
    let range = json!({ "from": { "paragraph": 0, "offset": 0 }, "to": { "paragraph": 0, "offset": text.len() } });
    s.call("docx_set_run_format", &json!({ "document_id": id, "range": range, "font": "IBM Plex Sans" })).unwrap();
    let file = dir.join("restricted.docx");
    s.call("app_save_document", &json!({ "document_id": id, "path": file.to_string_lossy() })).unwrap();
    let run = |format: &str| {
        let out = dir.join(format);
        std::fs::create_dir_all(&out).unwrap();
        let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice")).env("IBIS_EXTRA_FONT_DIRS", &fonts).args(["--export", format, "--out-dir"]).arg(&out).arg(&file).output().expect("the app runs");
        (done.status.success(), String::from_utf8_lossy(&done.stderr).into_owned(), pdfs_in(&out))
    };
    let (ok, said, made) = run("pdf");
    assert!(ok && made.len() == 1, "the plain PDF is written: {said}");
    for (format, _) in PARTS {
        let (ok, said, made) = run(format);
        assert!(!ok, "{format}: fails");
        assert!(said.contains("PDF/A") && said.contains("IBMPlexSans") && said.contains("does not allow embedding"), "{format}: names the font: {said}");
        assert!(made.is_empty(), "{format}: no PDF is left");
    }
}

/// T51 (R14): a PDF that cannot be written (here its name in the folder is taken by a folder) fails as the plain `pdf` does: the exit code is not 0, the standard error says
/// where, and nothing else is left in the folder (no half-written file beside it).
#[test]
fn issue378_t51_a_pdf_that_cannot_be_written_fails_as_a_plain_pdf_does() {
    let dir = fresh_dir("t51");
    let file = dir.join("blank.docx");
    std::fs::write(&file, ibis_formats::blank_file(ibis_formats::Kind::Document).unwrap()).unwrap();
    for format in ["pdf", "pdfa-2b", "pdfa-3b"] {
        let out = dir.join(format);
        std::fs::create_dir_all(out.join("blank.pdf")).unwrap();
        let (ok, said) = export(format, &file, &out);
        assert!(!ok, "{format}: fails");
        assert!(said.contains("blank.pdf") && !said.contains("panicked"), "{format}: says where: {said}");
        let left: Vec<String> = std::fs::read_dir(&out).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(left, ["blank.pdf"], "{format}: nothing but the folder in the way is left");
    }
}

/// T52 (R14): an export stopped at any time (the process killed after 0.1 s to 3 s) leaves either no PDF or a whole one (it reads, with its pages), never a half-written one.
#[test]
fn issue378_t52_an_export_stopped_midway_leaves_no_broken_pdf() {
    if !fixtures() {
        return;
    }
    let dir = fresh_dir("t52");
    let file = root().join("test/editing/88-review-order.pptx");
    for (format, _) in PARTS {
        for wait in [100u64, 400, 800, 1500, 3000] {
            let out = dir.join(format!("{format}-{wait}"));
            std::fs::create_dir_all(&out).unwrap();
            let mut child = Command::new(env!("CARGO_BIN_EXE_ibisOffice")).args(["--export", format, "--out-dir"]).arg(&out).arg(&file).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().expect("the app runs");
            std::thread::sleep(std::time::Duration::from_millis(wait));
            let _ = child.kill();
            let _ = child.wait();
            for pdf in pdfs_in(&out) {
                let mut container = PdfContainer::from_bytes(std::fs::read(&pdf).unwrap()).unwrap_or_else(|e| panic!("{format} after {wait} ms: a broken PDF: {e:?}"));
                let (_, catalog) = container.catalog().unwrap();
                assert!(catalog.get(b"Pages").is_some(), "{format} after {wait} ms: a whole PDF");
            }
        }
    }
}
