// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0399 (design: tasks/doc/test-design/K0399-K0409.md): a text of a SmartArt graphic changed and saved: every letter of the graphic, of the shapes not touched too, has in the file the typeface it
//! had: the Latin letters the Latin one, the Japanese ones the East Asian one, whether the graphic names them, names the theme's or names none.
//! K0409: a text put in a shape that has none has the colour Word gives it (measured 2026-12-24, `tasks/doc/requests/K0409-word-text-colour-in-an-empty-shape.md`).
use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service};
use ibis_formats::ibis_ooxml::zip::{Archive, EntryMeta, Writer};
use ibis_formats::ibis_ooxml::{NodeId, Package, XmlDocument};
use serde_json::{Value, json};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

struct T {
    s: Service,
    dir: PathBuf,
}

impl T {
    fn new(test: &str) -> Self {
        let dir = root().join("target/doc-service-tests").join(test);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        Self { s: Service::new(&[dir.clone()], false, Limits::default()), dir }
    }

    /// `bytes` with the text of the shape that `pick` picks (by its index among the shapes, and its text) made `text`: the file, and that file opened and saved once more after another change.
    fn with_text(&mut self, bytes: &[u8], pick: impl Fn(usize, Option<&str>) -> bool, text: &str) -> Vec<u8> {
        let (from, to) = (self.dir.join("in.docx"), self.dir.join("out.docx"));
        std::fs::write(&from, bytes).unwrap();
        let _ = std::fs::remove_file(&to);
        let d = self.s.call("app_open_document", &json!({ "path": from.to_string_lossy() })).unwrap()["document_id"].clone();
        let shapes = self.s.call("docx_list_shapes", &json!({ "document_id": d })).unwrap()["shapes"].as_array().unwrap().clone();
        let shape = shapes.iter().enumerate().find(|(i, s)| s["kind"] != "other" && pick(*i, s["text"].as_str())).unwrap_or_else(|| panic!("no such shape in {shapes:?}")).1.clone();
        let at = json!({ "paragraph": shape["paragraph"], "offset": shape["offset"] });
        let run = |s: &mut Service, tool: &str, args: Value| s.call(tool, &args).unwrap_or_else(|e| panic!("{tool}: {e}"));
        run(&mut self.s, "docx_set_shape_properties", json!({ "document_id": d, "at": at, "text": text }));
        run(&mut self.s, "app_save_document", json!({ "document_id": d, "path": to.to_string_lossy() }));
        run(&mut self.s, "app_close_document", json!({ "document_id": d, "discard": true }));
        std::fs::read(&to).unwrap()
    }
}

/// `bytes` with some parts rewritten.
fn rewritten(bytes: &[u8], change: impl Fn(&str, String) -> String) -> Vec<u8> {
    let archive = Archive::new(bytes.to_vec().into()).unwrap();
    let mut zip = Writer::new();
    for entry in archive.entries() {
        let data = archive.read(entry).unwrap();
        let data = if entry.name.ends_with(".xml") { change(&entry.name, String::from_utf8(data.to_vec()).unwrap()).into_bytes() } else { data.to_vec() };
        zip.add(&entry.name, EntryMeta::new(), &data).unwrap();
    }
    zip.finish().unwrap()
}

fn is_japanese(c: char) -> bool {
    c as u32 >= 0x3040
}

/// The texts of the boxes of the file: each letter with the typeface it has there, by the script (`rFonts`; the theme's names and what is not said are the theme's minor ones, as the document's
/// defaults are).
fn typefaces(bytes: &[u8], theme: (&str, &str)) -> Vec<(char, String)> {
    let doc = XmlDocument::parse(&Package::open(bytes.to_vec()).unwrap().read("word/document.xml").unwrap()).unwrap();
    let mut out = Vec::new();
    let named = |n: NodeId, name: &str| doc.is_element(n) && doc.local_name(n) == name;
    // (What an older reader is given, `mc:Fallback`, is not looked at.)
    fn walk(doc: &XmlDocument, n: NodeId, found: &mut Vec<NodeId>) {
        for c in doc.elements(n) {
            match doc.local_name(c) {
                "Fallback" => {}
                "txbxContent" => found.push(c),
                _ => walk(doc, c, found),
            }
        }
    }
    let mut boxes = Vec::new();
    walk(&doc, XmlDocument::ROOT, &mut boxes);
    for b in boxes {
        for run in doc.descendants(b).into_iter().filter(|&n| named(n, "r")) {
            let fonts = doc.child(run, "rPr").and_then(|p| doc.child(p, "rFonts"));
            for text in doc.children_named(run, "t") {
                for c in doc.text(text).chars().filter(|c| !c.is_whitespace()) {
                    let (own, themed, theme) = if is_japanese(c) { ("eastAsia", "eastAsiaTheme", theme.1) } else { ("ascii", "asciiTheme", theme.0) };
                    let at = |name: &str| fonts.and_then(|f| doc.attr_local(f, name));
                    let face = if at(themed).is_some() { theme } else { at(own).unwrap_or(theme) };
                    out.push((c, face.to_string()));
                }
            }
        }
    }
    out
}

/// How the graphic names its typefaces: the XML in each run's properties, and the (Latin, East Asian) typefaces the letters have then with the theme's (Calibri, ＭＳ 明朝).
const NAMED: [(&str, &str, (&str, &str)); 5] = [
    ("nothing named", "", ("Calibri", "ＭＳ 明朝")),
    ("both named", r#"<a:latin typeface="Arial"/><a:ea typeface="ＭＳ ゴシック"/>"#, ("Arial", "ＭＳ ゴシック")),
    ("the Latin one named", r#"<a:latin typeface="Arial"/>"#, ("Arial", "ＭＳ 明朝")),
    ("the East Asian one named", r#"<a:ea typeface="ＭＳ ゴシック"/>"#, ("Calibri", "ＭＳ ゴシック")),
    ("the theme's named", r#"<a:latin typeface="+mn-lt"/><a:ea typeface="+mn-ea"/>"#, ("Calibri", "ＭＳ 明朝")),
];
const TEXTS: [&str; 5] = ["Plan", "計画", "計画 Plan", "Plan 計画", "2026"];

/// `test/editing/docx-smartart.docx` (計画, 設計, 実装) with the theme's two typefaces apart, `fonts` in every run of the graphic, and `first` for 計画.
fn graphic(fonts: &str, first: &str) -> Vec<u8> {
    let bytes = std::fs::read(root().join("test/editing/docx-smartart.docx")).unwrap();
    rewritten(&bytes, |name, xml| match name {
        "word/theme/theme1.xml" => {
            let at = xml.find("<a:minorFont>").expect("the minor typefaces");
            let (head, tail) = xml.split_at(at);
            head.to_string() + &tail.replacen(r#"<a:latin typeface="Yu Mincho""#, r#"<a:latin typeface="Calibri""#, 1).replacen(r#"script="Jpan" typeface="Yu Mincho""#, r#"script="Jpan" typeface="ＭＳ 明朝""#, 1)
        }
        "word/diagrams/drawing1.xml" => {
            let made = xml.replace(r#"<a:rPr lang="ja-JP" sz="1400" kern="1200"/>"#, &format!(r#"<a:rPr lang="ja-JP" sz="1400" kern="1200">{fonts}</a:rPr>"#));
            assert_ne!(made, xml, "the runs of the graphic");
            made.replacen("計画", first, 1)
        }
        _ => xml,
    })
}

/// T01: 計画 or a text of another script made each text, for each way of naming: every letter of the three texts has its typeface.
#[test]
fn k0399_t01_each_letter_has_the_typeface_of_its_script() {
    let mut t = T::new("k0399_t01");
    let (mut wrong, mut n) = (Vec::new(), 0);
    for (how, xml, (latin, asian)) in NAMED {
        for first in ["計画", "Goal", "計 Goal"] {
            for text in TEXTS {
                n += 1;
                let given = graphic(xml, first);
                let saved = t.with_text(&given, |_, s| s == Some(first), text);
                if text == first {
                    // Nothing is changed: the graphic stays one, its drawing as it was.
                    let drawing = |b: &[u8]| Package::open(b.to_vec()).unwrap().read("word/diagrams/drawing1.xml").unwrap().to_vec();
                    if drawing(&given) != drawing(&saved) {
                        wrong.push(format!("{how}, {first} to {text}: the graphic is another"));
                    }
                    continue;
                }
                let all = typefaces(&saved, ("Calibri", "ＭＳ 明朝"));
                let line: String = all.iter().map(|l| l.0).collect();
                for want in [text, "設計", "実装"] {
                    if !line.contains(&want.replace(' ', "")) {
                        wrong.push(format!("{how}, {first} to {text}: 「{want}」 is not in 「{line}」"));
                    }
                }
                // (The note under the graphic is of the document itself.)
                let bad: Vec<_> = all.iter().filter(|(c, face)| (text.contains(*c) || "設計実装".contains(*c)) && face != if is_japanese(*c) { asian } else { latin }).collect();
                if !bad.is_empty() {
                    wrong.push(format!("{how}, {first} to {text}: {bad:?}, not {latin} and {asian}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} of {n} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// T02: Word's own graphics: a text made another, the shapes not touched have the theme's typefaces (the two are one in these files, 游明朝) and all their letters.
#[test]
fn k0399_t02_words_own_graphics() {
    let mut t = T::new("k0399_t02");
    for (file, first, others) in [("inline", "計画", "設計実装"), ("square", "春", "夏秋冬"), ("align", "春", "夏秋冬")] {
        let bytes = std::fs::read(root().join(format!("test/editing/docx-smartart-word-{file}.docx"))).unwrap();
        let saved = t.with_text(&bytes, |_, s| s == Some(first), "Plan 案");
        let all = typefaces(&saved, ("游明朝", "游明朝"));
        let line: String = all.iter().map(|l| l.0).collect();
        assert!(line.contains("Plan案") && others.chars().all(|c| line.contains(c)), "{file}: {line}");
        assert!(all.iter().all(|(_, face)| face == "游明朝"), "{file}: {all:?}");
    }
}

/// The colour Word shows a text in when it is typed in the shape of `test/fixtures/k0409/<name>.docx`, and whether the shape has a style that says it.
const COLOURS: [(&str, &str); 16] = [
    ("vml-white", "000000"),
    ("vml-dark", "FFFFFF"),
    ("vml-black", "FFFFFF"),
    ("vml-mid", "000000"),
    ("vml-none", "000000"),
    ("vml-default", "000000"),
    ("lt1-dark", "FFFFFF"),
    ("lt1-white", "FFFFFF"),
    ("dk1-white", "000000"),
    ("dk1-dark", "000000"),
    ("accent2-white", "E97132"),
    ("rgb-white", "C00000"),
    ("nocolor-white", "000000"),
    ("nostyle-white", "000000"),
    ("nostyle-dark", "FFFFFF"),
    ("nostyle-none", "000000"),
];

/// T03 (K0409): the colour in the file: none (Word's own way: the style's, or the automatic one, which is white on a dark fill), or the very colour Word shows.
#[test]
fn k0409_t03_the_colour_of_a_text_put_in_an_empty_shape() {
    let mut t = T::new("k0409_t03");
    let mut wrong = Vec::new();
    for (name, colour) in COLOURS {
        let bytes = std::fs::read(root().join(format!("test/fixtures/k0409/{name}.docx"))).unwrap();
        let saved = t.with_text(&bytes, |_, _| true, "WWWW");
        let doc = XmlDocument::parse(&Package::open(saved).unwrap().read("word/document.xml").unwrap()).unwrap();
        let runs: Vec<NodeId> = doc.descendants(XmlDocument::ROOT).into_iter().filter(|&n| doc.is_element(n) && doc.local_name(n) == "r" && doc.children_named(n, "t").any(|t| doc.text(t) == "WWWW")).collect();
        if runs.is_empty() {
            wrong.push(format!("{name}: the text is not in the file"));
        }
        for run in runs {
            let said = doc.child(run, "rPr").and_then(|p| doc.child(p, "color")).and_then(|c| doc.attr_local(c, "val")).unwrap_or("auto").to_uppercase();
            if said != "AUTO" && said != colour {
                wrong.push(format!("{name}: {said}, Word: {colour}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}
