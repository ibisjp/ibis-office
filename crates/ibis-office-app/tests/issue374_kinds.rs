// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! (In the app's tests: `read_file` needs the app's hooks, `ibis_office_app::register_hooks`.)
//! GitHub issue #374 T05 (design: `tasks/doc/test-design/issue-374.md`) for the kinds ibis-formats does not read by itself: a small good file of each (OpenDocument text, sheet and
//! presentation, HWPX, a drawing, XPS and OpenXPS, OFD, a presentation with macros) broken as V01, V02, V04, V05, V09 and V13, read as the window reads a file (`read_file`, or for
//! the fixed pages the viewer's container and its pages) and, when it opens, saved in its own format: refused with a reason, or opened and saved; never a panic.
//! (.odg is not a kind ibisOffice opens; .dotx, .xltx, .potx and .ppsx are the docx, xlsx and pptx reader, which `ibis-formats/tests/zip_bounds_formats.rs` tries.)

use std::path::Path;

use ibis_formats::{Kind, SaveOptions};
use ibis_ooxml::zip::{EntryMeta, Writer};

#[path = "../../ibis-ooxml/tests/zip_cases/mod.rs"]
mod zip_cases;
use zip_cases::broken;

fn zip(parts: &[(&str, &[u8])]) -> Vec<u8> {
    let mut w = Writer::new();
    for (name, data) in parts {
        w.add(name, EntryMeta::new(), data).unwrap();
    }
    w.finish().unwrap()
}

fn odt() -> Vec<u8> {
    let manifest = br#"<?xml version="1.0" encoding="UTF-8"?><manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.2"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.text"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>"#;
    let content = br#"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.2"><office:body><office:text><text:p>text</text:p></office:text></office:body></office:document-content>"#;
    zip(&[("mimetype", b"application/vnd.oasis.opendocument.text"), ("META-INF/manifest.xml", manifest), ("content.xml", content)])
}

fn hwpx() -> Vec<u8> {
    let package = br#"<package xmlns="http://www.idpf.org/2007/opf/"><manifest><item id="a" href="section0.xml"/></manifest><spine><itemref idref="a"/></spine></package>"#;
    let section = r#"<hs:sec xmlns:hs="http://www.hancom.co.kr/hwpml/2011/section" xmlns:hp="http://www.hancom.co.kr/hwpml/2011/paragraph"><hp:p><hp:run><hp:t>신청서</hp:t></hp:run></hp:p></hs:sec>"#;
    zip(&[("mimetype", b"application/hwp+zip"), ("Contents/content.hpf", package), ("Contents/section0.xml", section.as_bytes())])
}

fn xps(open_xps: bool) -> Vec<u8> {
    let ns = if open_xps { "http://schemas.openxps.org/oxps/v1.0" } else { "http://schemas.microsoft.com/xps/2005/06" };
    let seq = format!(r#"<FixedDocumentSequence xmlns="{ns}"><DocumentReference Source="Documents/1/FixedDoc.fdoc"/></FixedDocumentSequence>"#);
    let doc = format!(r#"<FixedDocument xmlns="{ns}"><PageContent Source="Pages/1.fpage"/></FixedDocument>"#);
    let page = format!(r##"<FixedPage Width="793.7" Height="1122.5" xmlns="{ns}" xml:lang="ja-JP"><Path Data="M 40,40 L 200,40 L 200,100 Z" Fill="#FFEFEFEF"/><Glyphs OriginX="50" OriginY="80" FontRenderingEmSize="16" Fill="#FF112233" UnicodeString="XPS"/></FixedPage>"##);
    zip(&[("FixedDocSeq.fdseq", seq.as_bytes()), ("Documents/1/FixedDoc.fdoc", doc.as_bytes()), ("Documents/1/Pages/1.fpage", page.as_bytes())])
}

fn ofd() -> Vec<u8> {
    let root = br#"<?xml version="1.0" encoding="UTF-8"?><ofd:OFD xmlns:ofd="http://www.ofdspec.org/2016" Version="1.1"><ofd:DocBody><ofd:DocRoot>Doc_0/Document.xml</ofd:DocRoot></ofd:DocBody></ofd:OFD>"#;
    let doc = br#"<?xml version="1.0" encoding="UTF-8"?><ofd:Document xmlns:ofd="http://www.ofdspec.org/2016"><ofd:CommonData><ofd:PageArea><ofd:PhysicalBox>0 0 210 297</ofd:PhysicalBox></ofd:PageArea></ofd:CommonData><ofd:Pages><ofd:Page ID="1" BaseLoc="Pages/Page_0/Content.xml"/></ofd:Pages></ofd:Document>"#;
    let page = br#"<?xml version="1.0" encoding="UTF-8"?><ofd:Page xmlns:ofd="http://www.ofdspec.org/2016"><ofd:Content><ofd:Layer ID="1"><ofd:PathObject ID="2" Boundary="10 10 50 20" Fill="true"><ofd:AbbreviatedData>M 0 0 L 50 0 L 50 20 C</ofd:AbbreviatedData></ofd:PathObject></ofd:Layer></ofd:Content></ofd:Page>"#;
    zip(&[("OFD.xml", root), ("Doc_0/Document.xml", doc), ("Doc_0/Pages/Page_0/Content.xml", page)])
}

fn repo(path: &str) -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The good file read as the window reads it: the editable kinds by `read_file` and the save in their own format; the fixed pages by the viewer's container and every page drawn.
fn open_and_save(ext: &str, bytes: &[u8], dir: &Path, name: &str) -> Result<(), String> {
    match ext {
        "xps" | "oxps" => {
            let x = ibis_xps::XpsContainer::from_bytes(bytes.to_vec()).map_err(|e| e.to_string())?;
            (0..x.page_count()).for_each(|i| drop(x.interpret_page_scene(i)));
            Ok(())
        }
        "vsdx" => {
            // The viewer's container (a drawing Visio made), then the editable drawing (one ibisOffice wrote, #292) and its save.
            // (The viewer does not take an empty drawing of no page: its refusal is allowed, a panic is not.)
            if let Ok(v) = ibis_vsdx::VsdxContainer::from_bytes(bytes.to_vec().into()) {
                (0..v.page_infos().len()).for_each(|i| drop(v.interpret_page_scene(i)));
            }
            let opened = ibis_formats::open(bytes.to_vec()).map_err(|e| e.to_string())?;
            let _ = opened.source.save(&opened.presentation, SaveOptions::default());
            Ok(())
        }
        "ofd" => {
            let o = ibis_ofd::OfdContainer::from_bytes(bytes.to_vec()).map_err(|e| e.to_string())?;
            (0..o.page_infos().len()).for_each(|i| drop(o.interpret_page_scene(i)));
            Ok(())
        }
        _ => {
            let path = dir.join(format!("{name}.{ext}"));
            std::fs::write(&path, bytes).unwrap();
            let loaded = ibis_office_shell::read_file::read_file(&path);
            let _ = std::fs::remove_file(&path);
            let loaded = loaded?;
            let _ = loaded.source.save(&loaded.presentation, SaveOptions::default());
            Ok(())
        }
    }
}

#[test]
fn issue374_t05_every_other_kind_refuses_or_saves_a_broken_zip() {
    ibis_office_app::register_hooks();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/issue374-kinds");
    std::fs::create_dir_all(&dir).unwrap();
    let kinds: Vec<(&str, Vec<u8>)> = vec![
        ("odt", odt()),
        ("ods", repo("crates/ibis-formats/tests/fixtures/libreoffice_small.ods")),
        ("odp", repo("test/editing/pptx-plan.odp")),
        ("hwpx", hwpx()),
        ("vsdx", ibis_formats::blank_file(Kind::Diagram).unwrap()),
        ("xps", xps(false)),
        ("oxps", xps(true)),
        ("ofd", ofd()),
        ("pptm", repo("test/editing/pptx-macro.pptm")),
    ];
    // A panic inside a reader is caught by `read_file` and becomes this message (the window stays): it is a panic all the same here.
    let crashed = ibis_office_shell::i18n::text("file.read-crashed").to_string();
    let wanted = ["V01", "V02", "V04", "V05", "V09", "V13"];
    let mut wrong = Vec::new();
    for (ext, good) in &kinds {
        // The good file itself opens (else the broken ones would prove nothing).
        if let Err(e) = open_and_save(ext, good, &dir, &format!("{ext}-good")) {
            wrong.push(format!("{ext}: the good file does not open ({e})"));
            continue;
        }
        let cases: Vec<(String, Vec<u8>)> = broken(good).into_iter().filter(|(n, _)| wanted.iter().any(|w| n.starts_with(w))).collect();
        assert!(cases.len() >= 15, "{ext}: {} cases", cases.len());
        for (i, (case, z)) in cases.into_iter().enumerate() {
            let r = std::panic::catch_unwind(|| open_and_save(ext, &z, &dir, &format!("{ext}-{i}")));
            match r {
                Err(_) => wrong.push(format!("{ext} {case}: a panic")),
                Ok(Err(e)) if e == crashed => wrong.push(format!("{ext} {case}: a panic (caught by read_file)")),
                Ok(Err(e)) if e.trim().is_empty() => wrong.push(format!("{ext} {case}: refused without a reason")),
                _ => {}
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
