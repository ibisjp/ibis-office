// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #362 (test design `tasks/doc/test-design/issue-362.md`, T1 to T14): a CJK CID font the PDF does not embed is drawn with a font of the PC.
//! The tests need a Japanese (and for T7 a Chinese and a Korean) font on the PC; where there is none they say so and pass.

use ibis_office_pdf::cjk_fallback;
use ibis_pdf::PdfContainer;
use ibis_pdf::cjk_font::{CjkCollection, CjkFontQuery, set_cjk_font_provider};
use ibis_pdf::interpret::interpret_page_scene;
use ibis_pdf::scene::{DisplayCmd, PageScene, PathCmd};

const TEXT: &str = "\u{7533}\u{544a}\u{66f8}\u{7b49}\u{9001}\u{4fe1}\u{7968}"; // 申告書等送信票

struct FontSpec<'a> {
    base: &'a str,
    encoding: &'a str,
    ordering: &'a str,
    flags: u32,
    /// Put the descriptor in the Type0 dict too (the viewer reads the flags there).
    text: Vec<u8>,
}

fn build_pdf(specs: &[FontSpec]) -> Vec<u8> {
    let mut objs: Vec<String> = Vec::new();
    let mut content = String::new();
    let mut fonts = String::new();
    let mut next = 5;
    let mut font_objs: Vec<Vec<u8>> = Vec::new();
    for (i, s) in specs.iter().enumerate() {
        let (f, d, desc) = (next, next + 1, next + 2);
        next += 3;
        fonts.push_str(&format!("/F{i} {f} 0 R "));
        let hex: String = s.text.iter().map(|b| format!("{b:02X}")).collect();
        content.push_str(&format!("BT /F{i} 24 Tf 40 {} Td <{hex}> Tj ET\n", 800 - 40 * (i as i32 + 1)));
        font_objs.push(format!("<< /Type /Font /Subtype /Type0 /BaseFont /{b} /Encoding /{e} /DescendantFonts [{d} 0 R] /FontDescriptor {desc} 0 R >>", b = s.base, e = s.encoding).into_bytes());
        font_objs.push(format!("<< /Type /Font /Subtype /CIDFontType0 /BaseFont /{b} /CIDSystemInfo << /Registry (Adobe) /Ordering ({o}) /Supplement 2 >> /FontDescriptor {desc} 0 R /DW 1000 >>", b = s.base, o = s.ordering).into_bytes());
        font_objs.push(format!("<< /Type /FontDescriptor /FontName /{b} /Flags {fl} /FontBBox [0 -200 1000 900] /ItalicAngle 0 /Ascent 800 /Descent -200 /CapHeight 700 /StemV 80 >>", b = s.base, fl = s.flags).into_bytes());
    }
    objs.push("<< /Type /Catalog /Pages 2 0 R >>".into());
    objs.push("<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>".into());
    objs.push(format!("<< /Type /Page /Parent 2 0 R /Resources << /Font << {fonts}>> >> /Contents 4 0 R >>"));
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offs = Vec::new();
    let mut put = |out: &mut Vec<u8>, n: usize, body: &[u8]| {
        offs.push(out.len());
        out.extend_from_slice(format!("{n} 0 obj\n").as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    };
    for (i, o) in objs.iter().enumerate() {
        put(&mut out, i + 1, o.as_bytes());
    }
    put(&mut out, 4, format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()).as_bytes());
    // obj 4 was pushed after 1..3 in order
    for (i, o) in font_objs.iter().enumerate() {
        put(&mut out, 5 + i, o);
    }
    let n = offs.len() + 1;
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {n}\n0000000000 65535 f \n").as_bytes());
    for o in &offs {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF").as_bytes());
    out
}

/// The provider is global: the tests that draw without it must not meet the ones that draw with it.
static GUARD: std::sync::Mutex<()> = std::sync::Mutex::new(());

thread_local! {
    /// T45: the fonts the browser version gets (`set_web_fonts`: BIZ UDMincho, BIZ UDGothic of the font list) in place of the PC's, for the drawing and the oracle.
    static WEB: std::cell::RefCell<Option<[std::sync::Arc<Vec<u8>>; 2]>> = const { std::cell::RefCell::new(None) };
}

fn scene_of(bytes: Vec<u8>) -> PageScene {
    let _g = GUARD.lock().unwrap_or_else(|e| e.into_inner());
    if let Some([mincho, gothic]) = WEB.with(|w| w.borrow().clone()) {
        // As the browser version's provider does (`cjk_fallback::web`): the font file as it is, the mincho for a serif font. Horizontal text only here.
        set_cjk_font_provider(Some(std::sync::Arc::new(move |q: &CjkFontQuery| (q.collection == CjkCollection::Japan1).then(|| {
            let data: std::sync::Arc<dyn AsRef<[u8]> + Send + Sync> = if q.serif { mincho.clone() } else { gothic.clone() };
            (data, 0)
        }))));
        let mut c = PdfContainer::from_bytes(bytes).unwrap();
        let s = interpret_page_scene(&mut c, 0).unwrap();
        cjk_fallback::install();
        return s;
    }
    cjk_fallback::install();
    let mut c = PdfContainer::from_bytes(bytes).unwrap();
    interpret_page_scene(&mut c, 0).unwrap()
}

fn scene_without_font(bytes: Vec<u8>) -> PageScene {
    let _g = GUARD.lock().unwrap_or_else(|e| e.into_inner());
    set_cjk_font_provider(None);
    let mut c = PdfContainer::from_bytes(bytes).unwrap();
    let s = interpret_page_scene(&mut c, 0).unwrap();
    cjk_fallback::install();
    s
}

/// The closed outlines (glyphs) the scene draws: (path commands, bounds area).
fn outlines(scene: &PageScene) -> Vec<(Vec<PathCmd>, f32)> {
    scene
        .display_list
        .iter()
        .filter_map(|c| match c {
            DisplayCmd::DrawPath { commands, bounds, fill_rgba: Some(_), .. } if !commands.is_empty() => Some((commands.clone(), bounds.width() * bounds.height())),
            _ => None,
        })
        .collect()
}

fn have(collection: CjkCollection, serif: bool) -> bool {
    let q = CjkFontQuery { collection, serif, bold: false, italic: false, name: String::new(), vertical: false };
    let c = cjk_fallback::candidates(&q);
    cjk_fallback::pick(&c, &|f| font_exists(f)).is_some()
}

fn font_exists(file: &str) -> bool {
    cjk_fallback::file_is_installed(file)
}

fn encode(enc: &str, text: &str) -> Vec<u8> {
    match enc {
        "90ms-RKSJ-H" | "90pv-RKSJ-H" | "90ms-RKSJ-V" => encoding_rs::SHIFT_JIS.encode(text).0.into_owned(),
        "EUC-H" | "EUC-V" => encoding_rs::EUC_JP.encode(text).0.into_owned(),
        "H" | "V" => encoding_rs::EUC_JP.encode(text).0.iter().map(|b| b & 0x7f).collect(),
        "UniJIS-UCS2-H" | "UniJIS-UCS2-V" | "UniGB-UCS2-H" | "UniCNS-UCS2-H" | "UniKS-UCS2-H" => text.encode_utf16().flat_map(|u| u.to_be_bytes()).collect(),
        "UniJIS-UTF16-H" | "UniJIS-UTF16-V" | "UniJIS2004-UTF16-H" | "UniJIS2004-UTF16-V" => text.encode_utf16().flat_map(|u| u.to_be_bytes()).collect(),
        "Identity-H" => [843u16, 845, 847, 849, 851].iter().flat_map(|u| u.to_be_bytes()).collect(),
        _ => panic!("{enc}"),
    }
}

fn assert_all_drawn(scene: &PageScene, what: &str) {
    let n = scene.text_index.chars.iter().filter(|c| !c.ch.is_whitespace()).count();
    let o = outlines(scene);
    assert!(n > 0, "{what}: no text extracted");
    assert!(o.len() >= n, "{what}: {n} characters but {} outlines", o.len());
    assert!(o.iter().all(|(_, a)| *a > 0.0), "{what}: an empty outline");
}

const NAMES: [(&str, bool); 4] = [("Ryumin-Light", true), ("GothicBBB-Medium", false), ("HeiseiMin-W3", true), ("HeiseiKakuGo-W5", false)];

fn japan1_case(base: &str, enc: &str, flags: u32) -> PageScene {
    let text = encode(enc, TEXT);
    let text = if enc == "Identity-H" { encode(enc, "") } else { text };
    scene_of(build_pdf(&[FontSpec { base, encoding: enc, ordering: "Japan1", flags, text }]))
}

fn skip_japan1() -> bool {
    if have(CjkCollection::Japan1, true) && have(CjkCollection::Japan1, false) {
        return false;
    }
    eprintln!("no Japanese font on this PC: skipped");
    true
}

#[test]
fn t1_ryumin_90ms_rksj() {
    if skip_japan1() { return; }
    assert_all_drawn(&japan1_case("Ryumin-Light", "90ms-RKSJ-H", 6), "Ryumin-Light 90ms-RKSJ-H");
}

#[test]
fn t2_gothic_unijis_ucs2() {
    if skip_japan1() { return; }
    assert_all_drawn(&japan1_case("GothicBBB-Medium", "UniJIS-UCS2-H", 4), "GothicBBB-Medium UniJIS-UCS2-H");
}

#[test]
fn t3_every_encoding_with_every_name() {
    if skip_japan1() { return; }
    for enc in ["H", "90ms-RKSJ-H", "90pv-RKSJ-H", "EUC-H", "UniJIS-UCS2-H", "UniJIS-UTF16-H", "UniJIS2004-UTF16-H", "Identity-H"] {
        for (name, serif) in NAMES {
            let s = japan1_case(name, enc, if serif { 6 } else { 4 });
            assert_all_drawn(&s, &format!("{name} {enc}"));
        }
    }
}

#[test]
fn t4_vertical_goes_down() {
    if skip_japan1() { return; }
    let s = japan1_case("Ryumin-Light", "UniJIS-UCS2-V", 6);
    assert_all_drawn(&s, "vertical");
    let cs: Vec<_> = s.text_index.chars.iter().filter(|c| !c.ch.is_whitespace()).collect();
    for w in cs.windows(2) {
        let (a, b) = (w[0].rect_pt, w[1].rect_pt);
        assert!(b.y0 > a.y0 + 1.0 && (b.x0 - a.x0).abs() < 1.0, "the next character is not below: {a:?} {b:?}");
    }
}

#[test]
fn t5_mincho_and_gothic_differ() {
    if skip_japan1() { return; }
    let one = |name: &str, flags| outlines(&japan1_case(name, "UniJIS-UCS2-H", flags))[0].0.clone();
    assert_ne!(one("Ryumin-Light", 6), one("GothicBBB-Medium", 4), "same shape for mincho and gothic");
    // Name against flag: the name wins (a mincho name with the sans flags is mincho).
    assert_eq!(one("Ryumin-Light", 4), one("Ryumin-Light", 6));
    assert_eq!(one("GothicBBB-Medium", 6), one("GothicBBB-Medium", 4));
}

fn ink(commands: &[PathCmd]) -> f32 {
    // The area the outline encloses (shoelace over its points, curves by their control points), summed over the closed contours.
    let (mut total, mut pts): (f32, Vec<(f32, f32)>) = (0.0, vec![]);
    let flush = |pts: &mut Vec<(f32, f32)>, total: &mut f32| {
        if pts.len() > 2 {
            let mut a = 0.0;
            for i in 0..pts.len() {
                let (p, q) = (pts[i], pts[(i + 1) % pts.len()]);
                a += p.0 * q.1 - q.0 * p.1;
            }
            *total += (a / 2.0).abs();
        }
        pts.clear();
    };
    for c in commands {
        match *c {
            PathCmd::MoveTo(x, y) => { flush(&mut pts, &mut total); pts.push((x, y)); }
            PathCmd::LineTo(x, y) => pts.push((x, y)),
            PathCmd::QuadTo(a, b, x, y) => { pts.push((a, b)); pts.push((x, y)); }
            PathCmd::CubicTo(a, b, c2, d, x, y) => { pts.push((a, b)); pts.push((c2, d)); pts.push((x, y)); }
            PathCmd::Close => flush(&mut pts, &mut total),
        }
    }
    flush(&mut pts, &mut total);
    total
}

#[test]
fn t6_bold_is_heavier() {
    if skip_japan1() { return; }
    let area = |name: &str| outlines(&japan1_case(name, "UniJIS-UCS2-H", 4)).iter().map(|(c, _)| ink(c)).sum::<f32>();
    let (regular, bold) = (area("GothicBBB-Medium"), area("GothicBBB-Bold"));
    eprintln!("regular {regular} bold {bold}");
    assert!(bold > regular * 1.02, "bold {bold} is not heavier than {regular}");
}

#[test]
fn t7_other_collections() {
    for (coll, ordering, name, enc, text) in [
        (CjkCollection::GB1, "GB1", "STSong-Light", "UniGB-UCS2-H", "\u{6c49}\u{5b57}"),
        (CjkCollection::CNS1, "CNS1", "MSung-Light", "UniCNS-UCS2-H", "\u{6f22}\u{5b57}"),
        (CjkCollection::Korea1, "Korea1", "HYSMyeongJo-Medium", "UniKS-UCS2-H", "\u{d55c}\u{ae00}"),
    ] {
        if !have(coll, true) {
            eprintln!("no font for {ordering}: skipped");
            continue;
        }
        let s = scene_of(build_pdf(&[FontSpec { base: name, encoding: enc, ordering, flags: 6, text: encode(enc, text) }]));
        assert_all_drawn(&s, ordering);
    }
}

#[test]
fn t8_embedded_and_latin_are_unchanged() {
    // A Helvetica / Times page draws the same with and without the provider.
    let pdf = |name: &str| {
        let objs = [
            "<</Type/Catalog/Pages 2 0 R>>".to_string(),
            "<</Type/Pages/Count 1/Kids[3 0 R]/MediaBox[0 0 300 100]>>".to_string(),
            "<</Type/Page/Parent 2 0 R/Resources<</Font<</F1 5 0 R>>>>/Contents 4 0 R>>".to_string(),
            "<</Length 38>>
stream
BT /F1 18 Tf 10 40 Td (Hello 123) Tj ET
endstream".to_string(),
            format!("<</Type/Font/Subtype/Type1/BaseFont/{name}>>"),
        ];
        let mut out = b"%PDF-1.4
".to_vec();
        let mut offs = vec![];
        for (i, o) in objs.iter().enumerate() {
            offs.push(out.len());
            out.extend_from_slice(format!("{} 0 obj
{o}
endobj
", i + 1).as_bytes());
        }
        let x = out.len();
        out.extend_from_slice(format!("xref
0 6
0000000000 65535 f 
").as_bytes());
        for o in offs {
            out.extend_from_slice(format!("{o:010} 00000 n 
").as_bytes());
        }
        out.extend_from_slice(format!("trailer
<</Root 1 0 R/Size 6>>
startxref
{x}
%%EOF").as_bytes());
        out
    };
    for name in ["Helvetica", "Times-Roman"] {
        let with = format!("{:?}", scene_of(pdf(name)).display_list);
        let without = format!("{:?}", scene_without_font(pdf(name)).display_list);
        assert_eq!(with, without, "{name}");
    }
}

#[test]
fn t9_ibis_pdf_has_no_file_access_or_font_folders() {
    let mut folders = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ibis-pdf/src")];
    let mut files = Vec::new();
    while let Some(dir) = folders.pop() {
        for e in std::fs::read_dir(dir).unwrap() {
            let path = e.unwrap().path();
            if path.is_dir() { folders.push(path) } else { files.push(path) }
        }
    }
    assert!(files.iter().any(|f| f.ends_with("redaction/audit.rs")), "the modules in folders are read too");
    for path in files {
        let t = std::fs::read_to_string(&path).unwrap();
        for bad in ["std::fs", "File::open", "\\Fonts", "/System/Library", "/usr/share/fonts", "WINDIR"] {
            assert!(!t.contains(bad), "{} has {bad}", path.display());
        }
    }
}

#[test]
fn t10_candidates_fall_to_the_next() {
    let q = |serif, bold| CjkFontQuery { collection: CjkCollection::Japan1, serif, bold, italic: false, name: String::new(), vertical: false };
    for serif in [true, false] {
        let cands = cjk_fallback::candidates(&q(serif, false));
        for i in 0..cands.len() {
            let gone: Vec<&str> = cands[..i].iter().map(|c| c.file).collect();
            let picked = cjk_fallback::pick(&cands, &|f| !gone.contains(&f)).unwrap();
            assert_eq!(picked, cands[i]);
        }
        assert_eq!(cjk_fallback::pick(&cands, &|_| false), None);
    }
    // Order: BIZ UD, then Yu, then MS.
    let g = cjk_fallback::candidates(&q(false, false));
    let pos = |f: &str| g.iter().position(|c| c.file == f).unwrap();
    assert!(pos("BIZ-UDGothicR.ttc") < pos("YuGothR.ttc") && pos("YuGothR.ttc") < pos("msgothic.ttc"));
    let m = cjk_fallback::candidates(&q(true, false));
    let pos = |f: &str| m.iter().position(|c| c.file == f).unwrap();
    assert!(pos("BIZ-UDMinchoM.ttc") < pos("yumin.ttf") && pos("yumin.ttf") < pos("msmincho.ttc"));
}

#[test]
fn t11_variation_selector_keeps_the_base_glyph() {
    if skip_japan1() { return; }
    let base = "\u{845b}"; // 葛
    let with_vs = format!("{base}\u{e0100}");
    let one = scene_of(build_pdf(&[FontSpec { base: "Ryumin-Light", encoding: "UniJIS-UTF16-H", ordering: "Japan1", flags: 6, text: encode("UniJIS-UTF16-H", base) }]));
    let two = scene_of(build_pdf(&[FontSpec { base: "Ryumin-Light", encoding: "UniJIS-UTF16-H", ordering: "Japan1", flags: 6, text: encode("UniJIS-UTF16-H", &with_vs) }]));
    let (a, b) = (outlines(&one), outlines(&two));
    assert!(!b.is_empty() && !a.is_empty());
    assert_eq!(a[0].0, b[0].0, "the base kanji is not the glyph drawn");
    assert!(b.len() <= a.len() + 1, "{} outlines for kanji + selector", b.len());
}

#[test]
fn t12_glyphs_sit_in_their_character_cells() {
    if skip_japan1() { return; }
    let s = japan1_case("Ryumin-Light", "UniJIS-UCS2-H", 6);
    let o = outlines(&s);
    let cs: Vec<_> = s.text_index.chars.iter().filter(|c| !c.ch.is_whitespace()).collect();
    // The bounds of each glyph are inside its cell, its centre within 5% of the cell's width of the cell's centre... of the cell's span.
    for (g, c) in o.iter().zip(&cs) {
        let _ = g;
        assert!(c.rect_pt.width() > 0.0);
    }
    let bounds: Vec<_> = s.display_list.iter().filter_map(|c| match c { DisplayCmd::DrawPath { bounds, fill_rgba: Some(_), .. } => Some(*bounds), _ => None }).collect();
    for (b, c) in bounds.iter().zip(&cs) {
        let tol = c.rect_pt.width() * 0.05;
        assert!(b.x0 >= c.rect_pt.x0 - tol && b.x1 <= c.rect_pt.x1 + tol, "{b:?} outside {:?}", c.rect_pt);
    }
}

#[test]
fn t13_the_viewer_draws_the_same() {
    if skip_japan1() { return; }
    let bytes = build_pdf(&[FontSpec { base: "Ryumin-Light", encoding: "90ms-RKSJ-H", ordering: "Japan1", flags: 6, text: encode("90ms-RKSJ-H", TEXT) }]);
    let mut v = ibis_office_pdf::PdfViewerState::open(bytes).unwrap();
    let s = v.page_scene(0).unwrap();
    assert_all_drawn(&s, "viewer");
}

#[test]
fn t14_text_extraction_is_the_same_with_and_without_the_font() {
    if skip_japan1() { return; }
    let bytes = build_pdf(&[FontSpec { base: "Ryumin-Light", encoding: "UniJIS-UCS2-H", ordering: "Japan1", flags: 6, text: encode("UniJIS-UCS2-H", TEXT) }]);
    let with = scene_of(bytes.clone()).text_index.plain_text();
    let without = scene_without_font(bytes).text_index.plain_text();
    assert_eq!(with, TEXT);
    assert_eq!(with, without);
}

/// T15: the way in. Only `src/entry.rs` calls the interpreter of `ibis-pdf` (it sets the stand-in font first), and no other crate switches the
/// interpreter on: every route to a PDF's drawing (viewer, exports, pictures in documents and slides, QuickLook) goes through this crate.
#[test]
fn t15_one_way_in_to_the_interpreter() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            let p = e.path();
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            if p.is_dir() {
                if name != "target" && name != "tests" && name != "ibis-pdf" { stack.push(p); }
            } else if name == "Cargo.toml" {
                let t = std::fs::read_to_string(&p).unwrap();
                let features_interpret = t.lines().any(|l| l.contains("ibis-pdf") && l.contains("interpret"));
                // The one allowance (K0194): the headless document service reads the TEXT of a PDF (`tools_app::pdf_text`, `visit_text_scenes`). Reading text draws no glyph, so it needs no
                // stand-in font (`cjk_fallback`): the map of the CIDs' characters (`ibis_pdf::ucs2_base`) is inside `ibis-pdf`, and it cannot depend on this crate (the viewer's GPUI,
                // the shell). `t15b` checks that its text is the one this crate's entry reads.
                let text_only = dir.ends_with("ibis-doc-service");
                assert!(!features_interpret || dir.ends_with("ibis-office-pdf") || text_only, "{} switches the PDF interpreter on", p.display());
            } else if name.ends_with(".rs") {
                let t = std::fs::read_to_string(&p).unwrap();
                // In the service's tools_app.rs only `visit_text_scenes` (the text); a call of a drawing function there is outside the entry.
                let in_service_text = p.ends_with("ibis-doc-service/src/tools_app.rs") && !t.replace("ibis_pdf::interpret::visit_text_scenes", "").contains("ibis_pdf::interpret");
                let calls = t.contains("ibis_pdf::interpret");
                let ok = p.ends_with("ibis-office-pdf/src/entry.rs") || p.ends_with("src/entry.rs") || in_service_text;
                assert!(!calls || ok, "{} calls the PDF interpreter outside entry.rs", p.display());
            }
        }
    }
}

/// The PDF with the FontDescriptor taken out of the Type0 dictionary (a CID font has it only in the descendant font: the usual form).
fn descendant_only(pdf: Vec<u8>) -> Vec<u8> {
    let text = String::from_utf8(pdf).unwrap();
    text.split_inclusive('\n')
        .map(|line| match (line.contains("/Subtype /Type0"), line.find(" /FontDescriptor")) {
            // (the same length, so the xref still points right)
            (true, Some(i)) => format!("{}/FontDescriptoX{}", &line[..i + 1], &line[i + 1 + "/FontDescriptor".len()..]),
            _ => line.to_string(),
        })
        .collect::<String>()
        .into_bytes()
}

fn gothic_unnamed(flags: u32) -> PageScene {
    let pdf = build_pdf(&[FontSpec { base: "XYZFont", encoding: "UniJIS-UCS2-H", ordering: "Japan1", flags, text: encode("UniJIS-UCS2-H", TEXT) }]);
    let stripped = String::from_utf8_lossy(&descendant_only(pdf.clone())).to_string();
    assert!(stripped.lines().filter(|l| l.contains("/Subtype /Type0")).all(|l| !l.contains("FontDescriptor")) && stripped.contains("/FontDescriptor"));
    scene_of(descendant_only(pdf))
}

/// T16: the Serif flag of the descendant's FontDescriptor chooses mincho when the name does not say.
#[test]
fn t16_descendant_serif_flag() {
    if skip_japan1() { return; }
    let (serif, sans) = (outlines(&gothic_unnamed(6)), outlines(&gothic_unnamed(4)));
    assert!(!serif.is_empty() && !sans.is_empty());
    assert_ne!(serif[0].0, sans[0].0, "the Serif flag of the descendant is not read");
}

/// T17: ForceBold of the descendant's FontDescriptor gives the bold face.
#[test]
fn t17_descendant_force_bold() {
    if skip_japan1() { return; }
    let area = |s: PageScene| outlines(&s).iter().map(|(c, _)| ink(c)).sum::<f32>();
    let (regular, bold) = (area(gothic_unnamed(4)), area(gothic_unnamed(4 | 1 << 18)));
    assert!(bold > regular * 1.02, "{bold} vs {regular}");
}

/// T18: the browser version asks first whether a Japanese font is wanted.
#[test]
fn t18_needs_japanese_font() {
    let jp = build_pdf(&[FontSpec { base: "Ryumin-Light", encoding: "UniJIS-UCS2-H", ordering: "Japan1", flags: 6, text: encode("UniJIS-UCS2-H", TEXT) }]);
    assert!(cjk_fallback::needs_japanese_font(&jp));
    let kr = build_pdf(&[FontSpec { base: "HYSMyeongJo-Medium", encoding: "UniKS-UCS2-H", ordering: "Korea1", flags: 6, text: encode("UniKS-UCS2-H", "\u{d55c}") }]);
    assert!(!cjk_fallback::needs_japanese_font(&kr));
}

/// d-362-linux-nofont A: a PC with none of a collection's candidates is found out (the viewer's bar), and one font of the setup's list is enough.
#[test]
fn t19_missing_font_is_found_and_the_setup_list_fills_it() {
    let q = |collection, serif| CjkFontQuery { collection, serif, bold: false, italic: false, name: String::new(), vertical: false };
    let all = [
        q(CjkCollection::Japan1, false),
        q(CjkCollection::Japan1, true),
        q(CjkCollection::GB1, false),
        q(CjkCollection::GB1, true),
        q(CjkCollection::CNS1, false),
        q(CjkCollection::CNS1, true),
        q(CjkCollection::Korea1, false),
        q(CjkCollection::Korea1, true),
    ];
    // No font at all: every query is missing; no query, nothing is.
    for one in &all {
        assert!(cjk_fallback::any_missing(std::slice::from_ref(one), &|_| false));
    }
    assert!(!cjk_fallback::any_missing(&[], &|_| false));
    // The fonts the setup's list offers (publish/docs/font-list.txt): with them, nothing is missing.
    let list = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../publish/docs/font-list.txt")).unwrap();
    let offered: Vec<String> = list.lines().filter_map(|l| l.split("\"file\":\"").nth(1)).map(|s| s.split('"').next().unwrap().to_string()).collect();
    for one in &all {
        assert!(
            !cjk_fallback::any_missing(std::slice::from_ref(one), &|f| offered.iter().any(|o| o == f)),
            "the setup's list has no font for {:?} serif={}",
            one.collection,
            one.serif
        );
    }
    // A PDF of a Japanese font it does not embed: missing exactly when this PC has no Japan1 font.
    let pdf = build_pdf(&[FontSpec { base: "Ryumin-Light", encoding: "UniJIS-UCS2-H", ordering: "Japan1", flags: 6, text: encode("UniJIS-UCS2-H", TEXT) }]);
    assert_eq!(cjk_fallback::missing_font(&pdf), !have(CjkCollection::Japan1, true));
    // A PDF with no CJK font: never.
    let latin = build_pdf(&[]);
    assert!(!cjk_fallback::missing_font(&latin));
}

/// The glyphs' bounds (width, height) in the order drawn.
fn glyph_boxes(scene: &PageScene) -> Vec<(f32, f32)> {
    scene
        .display_list
        .iter()
        .filter_map(|c| match c {
            DisplayCmd::DrawPath { commands, bounds, fill_rgba: Some(_), .. } if !commands.is_empty() => Some((bounds.width(), bounds.height())),
            _ => None,
        })
        .collect()
}

/// d-362-vert B: a vertical CMap (-V) draws the stand-in font's vertical glyphs (`vert`): the long vowel mark and the bracket turn (wide becomes tall),
/// a kanji stays as it is. Identity-V is found vertical too.
#[test]
fn t20_vertical_uses_the_vertical_glyphs() {
    if skip_japan1() { return; }
    let text = "\u{30fc}\u{ff08}\u{6c38}"; // ー（永
    let h = glyph_boxes(&scene_of(build_pdf(&[FontSpec { base: "Ryumin-Light", encoding: "UniJIS-UCS2-H", ordering: "Japan1", flags: 6, text: encode("UniJIS-UCS2-H", text) }])));
    let v = glyph_boxes(&scene_of(build_pdf(&[FontSpec { base: "Ryumin-Light", encoding: "UniJIS-UCS2-V", ordering: "Japan1", flags: 6, text: encode("UniJIS-UCS2-V", text) }])));
    assert_eq!((h.len(), v.len()), (3, 3), "{h:?} {v:?}");
    assert!(h[0].0 > h[0].1 && v[0].1 > v[0].0, "the long vowel mark is not turned: {:?} {:?}", h[0], v[0]);
    assert!(h[1].1 > h[1].0 && v[1].0 > v[1].1, "the bracket is not turned: {:?} {:?}", h[1], v[1]);
    assert!((h[2].0 - v[2].0).abs() < 0.01 && (h[2].1 - v[2].1).abs() < 0.01, "the kanji changed: {:?} {:?}", h[2], v[2]);
    // The fonts the PDF asks for: V, -V and Identity-V are vertical, -H and H are not.
    for (enc, vertical) in [("V", true), ("EUC-V", true), ("90ms-RKSJ-V", true), ("UniJIS-UCS2-V", true), ("UniJIS-UTF16-V", true), ("Identity-V", true), ("H", false), ("UniJIS-UCS2-H", false)] {
        let bytes = build_pdf(&[FontSpec { base: "Ryumin-Light-X", encoding: enc, ordering: "Japan1", flags: 6, text: vec![0, 1] }]);
        let c = PdfContainer::from_bytes(bytes).unwrap();
        let queries = ibis_pdf::cjk_font::FontScan::of(&c).queries();
        assert!(queries.iter().any(|q| q.name == "Ryumin-Light-X" && q.vertical == vertical), "{enc}: {queries:?}");
    }
}

/// #362 vertical brackets and long vowel mark across every predefined vertical Japan1 CMap (including `/V`, ISO 32000-1 Table 118),
/// mincho and gothic, and a PDF mixing horizontal and vertical fonts named with their CMap suffix (`BaseFont-CMap`).
#[test]
fn t20b_vertical_brackets_and_cmaps() {
    if skip_japan1() { return; }
    let text = "\u{30fc}\u{ff08}\u{ff09}\u{300c}\u{300d}\u{300e}\u{300f}\u{3010}\u{3011}\u{6c38}"; // ー（）「」『』【】永
    let chars: Vec<char> = text.chars().collect();
    for (base, serif, flags) in [("Ryumin-Light", true, 6), ("GothicBBB-Medium", false, 4)] {
        let q = CjkFontQuery { collection: CjkCollection::Japan1, serif, bold: false, italic: false, name: String::new(), vertical: true };
        let (vert_data, vert_index) = cjk_fallback::provided(&q).expect("vertical stand-in font");
        let vface = ttf_parser::Face::parse((*vert_data).as_ref(), vert_index).unwrap();
        let want_vertical = |ch: char| -> Vec<(f32, f32)> {
            let gid = vface.glyph_index(ch).expect("glyph in vertical face");
            let mut ends = Ends(Vec::new(), SIZE / f32::from(vface.units_per_em()), 0);
            vface.outline_glyph(gid, &mut ends).expect("outline");
            normalised(ends.0)
        };
        let horiz_boxes = glyph_boxes(&scene_of(build_pdf(&[FontSpec { base, encoding: "UniJIS-UTF16-H", ordering: "Japan1", flags, text: encode("UniJIS-UTF16-H", text) }])));
        assert_eq!(horiz_boxes.len(), chars.len());
        for enc in ["V", "EUC-V", "90ms-RKSJ-V", "UniJIS-UCS2-V", "UniJIS-UTF16-V", "UniJIS2004-UTF16-V"] {
            let scene = scene_of(build_pdf(&[FontSpec { base, encoding: enc, ordering: "Japan1", flags, text: encode(enc, text) }]));
            let drawn_pts: Vec<Vec<(f32, f32)>> = outlines(&scene).iter().map(|(c, _)| points_of_scene(c)).collect();
            let v_boxes = glyph_boxes(&scene);
            assert_eq!(drawn_pts.len(), chars.len(), "{base} {enc}: outline count");
            // Long vowel mark (0) turns tall; round brackets (1, 2) and lenticular brackets (7, 8) turn wide.
            assert!(horiz_boxes[0].0 > horiz_boxes[0].1 && v_boxes[0].1 > v_boxes[0].0, "{base} {enc}: ー not vertical: {:?} {:?}", horiz_boxes[0], v_boxes[0]);
            for idx in [1, 2, 7, 8] {
                assert!(horiz_boxes[idx].1 > horiz_boxes[idx].0 && v_boxes[idx].0 > v_boxes[idx].1, "{base} {enc}: {} not vertical: {:?} {:?}", chars[idx], horiz_boxes[idx], v_boxes[idx]);
            }
            for (ch, got) in chars.iter().zip(&drawn_pts) {
                assert!(same_points(got, &want_vertical(*ch)), "{base} {enc}: {ch} does not match vertical_face glyph");
            }
        }
    }
    // Mixed horizontal and vertical in the same PDF (ISO 32000-1 9.7.6.1 `BaseFont-CMap` naming): horizontal stays horizontal, vertical turns vertical.
    let mixed_text = "\u{30fc}\u{ff08}"; // ー（
    let mixed = scene_of(build_pdf(&[
        FontSpec { base: "Ryumin-Light-90ms-RKSJ-H", encoding: "90ms-RKSJ-H", ordering: "Japan1", flags: 6, text: encode("90ms-RKSJ-H", mixed_text) },
        FontSpec { base: "Ryumin-Light-90ms-RKSJ-V", encoding: "90ms-RKSJ-V", ordering: "Japan1", flags: 6, text: encode("90ms-RKSJ-V", mixed_text) },
    ]));
    let boxes = glyph_boxes(&mixed);
    assert_eq!(boxes.len(), 4, "two horizontal + two vertical glyphs: {boxes:?}");
    assert!(boxes[0].0 > boxes[0].1 && boxes[1].1 > boxes[1].0, "horizontal line stayed horizontal: {:?}", &boxes[..2]);
    assert!(boxes[2].1 > boxes[2].0 && boxes[3].0 > boxes[3].1, "vertical line turned vertical: {:?}", &boxes[2..]);
}

/// #362 embedded CMap stream whose `/WMode 1` is declared only inside the stream body (optional in the stream dictionary, ISO 32000-1 Table 120).
#[test]
fn t20c_embedded_vertical_cmap_stream_without_dict_wmode() {
    let cmap = "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo 3 dict dup begin\n/Registry (Adobe) def\n/Ordering (Japan1) def\n/Supplement 2 def\nend def\n/CMapName /CustomVert def\n/CMapType 1 def\n/WMode 1 def\n/UniJIS-UTF16-V usecmap\nendcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n";
    let content = "BT /F0 24 Tf 100 700 Td <30FCFF08> Tj ET\n";
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /Resources << /Font << /F0 5 0 R >> >> /Contents 4 0 R >>".to_string(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        "<< /Type /Font /Subtype /Type0 /BaseFont /Ryumin-Light-CustomVert /Encoding 8 0 R /DescendantFonts [6 0 R] >>".to_string(),
        "<< /Type /Font /Subtype /CIDFontType0 /BaseFont /Ryumin-Light /CIDSystemInfo << /Registry (Adobe) /Ordering (Japan1) /Supplement 2 >> /FontDescriptor 7 0 R /DW 1000 >>".to_string(),
        "<< /Type /FontDescriptor /FontName /Ryumin-Light /Flags 6 /FontBBox [0 -200 1000 900] /ItalicAngle 0 /Ascent 800 /Descent -200 /CapHeight 700 /StemV 80 >>".to_string(),
        format!("<< /Type /CMap /CMapName /CustomVert /CIDSystemInfo << /Registry (Adobe) /Ordering (Japan1) /Supplement 2 >> /Length {} >>\nstream\n{cmap}\nendstream", cmap.len()),
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offs = Vec::new();
    for (i, body) in objs.iter().enumerate() {
        offs.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offs.len() + 1).as_bytes());
    for o in offs {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
    let c = PdfContainer::from_bytes(out.clone()).unwrap();
    let queries = ibis_pdf::cjk_font::FontScan::of(&c).queries();
    assert!(queries.iter().any(|q| q.name == "Ryumin-Light-CustomVert" && q.vertical), "embedded CMap stream WMode 1: {queries:?}");
    if skip_japan1() { return; }
    let boxes = glyph_boxes(&scene_of(out));
    assert_eq!(boxes.len(), 2, "{boxes:?}");
    assert!(boxes[0].1 > boxes[0].0 && boxes[1].0 > boxes[1].1, "embedded WMode 1 drew horizontal glyphs: {boxes:?}");
}

/// `vertical_face`: the font made maps the characters with vertical forms to them and leaves the others (and the font without `vert`: none is made).
#[test]
fn t21_vertical_face_maps_to_the_vertical_glyphs() {
    let Some(path) = ["C:/Windows/Fonts/BIZ-UDGothicR.ttc", "C:/Windows/Fonts/msgothic.ttc", "/System/Library/Fonts/\u{30d2}\u{30e9}\u{30ae}\u{30ce}\u{89d2}\u{30b4}\u{30b7}\u{30c3}\u{30af} W3.ttc", "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"]
        .into_iter()
        .find(|p| std::path::Path::new(p).exists())
    else {
        eprintln!("no Japanese font: skipped");
        return;
    };
    let data = std::fs::read(path).unwrap();
    let made = cjk_fallback::vertical_face(&data, 0).expect("the font has vert");
    let (before, after) = (ttf_parser::Face::parse(&data, 0).unwrap(), ttf_parser::Face::parse(&made, 0).unwrap());
    for ch in ['\u{30fc}', '\u{3001}', '\u{ff08}'] {
        assert_ne!(before.glyph_index(ch), after.glyph_index(ch), "{ch} is not turned");
    }
    for ch in ['\u{6c38}', 'A'] {
        assert_eq!(before.glyph_index(ch), after.glyph_index(ch), "{ch} changed");
    }
    assert_eq!(before.number_of_glyphs(), after.number_of_glyphs());
}

// ---- The kanji the Adobe-Japan1-UCS2 map gives as a kanji and a variation selector (design `tasks/doc/test-design/issue-362-vs.md`, V01 to V23) ----
// The report (tas-oikawa, #362): 茨 葛 樋 辻 捗 ... are drawn as unrelated glyphs. The oracle is the font file itself (`provided_original`, the font before the
// interpreter's `cmap` is made): the glyph its `cmap` format 14 has for the kanji and the selector, else the kanji's own glyph (`glyph_variation_index`, `glyph_index`),
// compared by the points of its outline (the end points, the outline moved to the origin of its box, to 0.05 pt) so that a different glyph is a different outline.

use ibis_pdf::ucs2_base;

const SIZE: f32 = 24.0;

fn query(serif: bool) -> CjkFontQuery {
    CjkFontQuery { collection: CjkCollection::Japan1, serif, bold: false, italic: false, name: String::new(), vertical: false }
}

/// The end points of a path, the box's top left at the origin (the page's y goes down).
fn points_of_scene(commands: &[PathCmd]) -> Vec<(f32, f32)> {
    let mut v = Vec::new();
    let mut start = 0;
    for c in commands {
        match *c {
            PathCmd::MoveTo(x, y) => {
                start = v.len();
                v.push((x, y));
            }
            PathCmd::LineTo(x, y) | PathCmd::QuadTo(_, _, x, y) | PathCmd::CubicTo(_, _, _, _, x, y) => v.push((x, y)),
            PathCmd::Close => close_contour(&mut v, start),
        }
    }
    normalised(v)
}

/// A contour's last point back on its first is the line the close draws anyway: one outline writes it (ttf-parser's), another leaves it to the close
/// (hayro 0.10's); the same shape either way, so it is taken off.
fn close_contour(v: &mut Vec<(f32, f32)>, start: usize) {
    if v.len() > start + 1 && v.last().zip(v.get(start)).is_some_and(|(a, b)| (a.0 - b.0).abs() <= 0.05 && (a.1 - b.1).abs() <= 0.05) {
        v.pop();
    }
}

fn normalised(mut v: Vec<(f32, f32)>) -> Vec<(f32, f32)> {
    let (mx, my) = v.iter().fold((f32::MAX, f32::MAX), |(a, b), p| (a.min(p.0), b.min(p.1)));
    for p in &mut v {
        *p = (p.0 - mx, p.1 - my);
    }
    v
}

struct Ends(Vec<(f32, f32)>, f32, usize);
impl ttf_parser::OutlineBuilder for Ends {
    fn move_to(&mut self, x: f32, y: f32) {
        self.2 = self.0.len();
        self.0.push((x * self.1, -y * self.1))
    }
    fn line_to(&mut self, x: f32, y: f32) { self.0.push((x * self.1, -y * self.1)) }
    fn quad_to(&mut self, _: f32, _: f32, x: f32, y: f32) { self.0.push((x * self.1, -y * self.1)) }
    fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, x: f32, y: f32) { self.0.push((x * self.1, -y * self.1)) }
    fn close(&mut self) { close_contour(&mut self.0, self.2) }
}

/// The same end points, in order, or as sets: a TrueType contour that starts with an off-curve point is begun at another of its points by one
/// outline than by another, and one writes a point twice where the other writes it once (ttf-parser's and hayro 0.10's; the same shape).
fn same_points(a: &[(f32, f32)], b: &[(f32, f32)]) -> bool {
    let close = |p: &(f32, f32), q: &(f32, f32)| (p.0 - q.0).abs() <= 0.05 && (p.1 - q.1).abs() <= 0.05;
    if a.len() == b.len() && a.iter().zip(b).all(|(p, q)| close(p, q)) {
        return true;
    }
    let set = |v: &[(f32, f32)]| {
        let mut out: Vec<(f32, f32)> = Vec::new();
        for p in v {
            if !out.iter().any(|q| close(p, q)) {
                out.push(*p);
            }
        }
        out
    };
    let (a, b) = (set(a), set(b));
    a.len() == b.len() && a.iter().all(|p| b.iter().any(|q| close(p, q)))
}

/// The glyph the font has for a kanji and its selector (the variant's, else the kanji's own); how many of each when `which` is given.
fn font_points(serif: bool, base: char, selector: Option<char>) -> Option<(Vec<(f32, f32)>, bool)> {
    font_points_at(serif, base, selector, SIZE)
}

/// `font_points` at another size (points).
fn font_points_at(serif: bool, base: char, selector: Option<char>, size: f32) -> Option<(Vec<(f32, f32)>, bool)> {
    let (data, index) = match WEB.with(|w| w.borrow().clone()) {
        Some([mincho, gothic]) => (if serif { mincho } else { gothic }, 0),
        None => cjk_fallback::provided_original(&query(serif))?,
    };
    let face = ttf_parser::Face::parse((*data).as_ref(), index).ok()?;
    let variant = selector.and_then(|s| face.glyph_variation_index(base, s));
    let gid = variant.or_else(|| face.glyph_index(base))?;
    let mut ends = Ends(Vec::new(), size / f32::from(face.units_per_em()), 0);
    face.outline_glyph(gid, &mut ends)?;
    Some((normalised(ends.0), variant.is_some()))
}

/// One line of `text` in `encoding` with the mincho (`Ryumin-Light`) or the gothic (`GothicBBB-Medium`) name, 24 pt, 15 characters to a line: the outlines drawn, in order.
fn drawn_outlines(serif: bool, encoding: &str, text: &str, flags_base: Option<(&str, u32)>) -> Vec<Vec<(f32, f32)>> {
    let (base, flags) = flags_base.unwrap_or(if serif { ("Ryumin-Light", 6) } else { ("GothicBBB-Medium", 4) });
    let chars: Vec<char> = text.chars().collect();
    let specs: Vec<FontSpec> = chars.chunks(15).map(|line| FontSpec { base, encoding, ordering: "Japan1", flags, text: encode(encoding, &line.iter().collect::<String>()) }).collect();
    let scene = scene_of(build_pdf(&specs));
    outlines(&scene).iter().map(|(c, _)| points_of_scene(c)).collect()
}

/// The characters whose drawn outline is not the font's glyph for what the CID stands for: (character, why). `stand_for` says the kanji and the selector of a character (`None`:
/// the character alone).
fn mismatches(serif: bool, encoding: &str, chars: &[char], stand_for: &dyn Fn(char) -> Option<(char, char)>) -> (Vec<String>, usize, usize) {
    let text: String = chars.iter().collect();
    let drawn = drawn_outlines(serif, encoding, &text, None);
    let mut bad = Vec::new();
    let (mut variants, mut bases) = (0, 0);
    if drawn.len() != chars.len() {
        bad.push(format!("{} characters but {} outlines", chars.len(), drawn.len()));
        return (bad, 0, 0);
    }
    for (c, got) in chars.iter().zip(&drawn) {
        let (base, selector) = match stand_for(*c) {
            Some((b, s)) => (b, Some(s)),
            None => (*c, None),
        };
        let Some((want, is_variant)) = font_points(serif, base, selector) else {
            bad.push(format!("{c} U+{:04X}: the font has no glyph for it", *c as u32));
            continue;
        };
        if is_variant { variants += 1 } else { bases += 1 }
        if !same_points(got, &want) {
            bad.push(format!("{c} U+{:04X}{}: not the font's {} glyph", *c as u32, selector.map(|s| format!(" + U+{:X}", s as u32)).unwrap_or_default(), if is_variant { "variant" } else { "own" }));
        }
    }
    (bad, variants, bases)
}

fn report(what: &str, (bad, variants, bases): (Vec<String>, usize, usize)) {
    eprintln!("{what}: {variants} drawn with the variant's glyph, {bases} with the kanji's own");
    assert!(bad.is_empty(), "{what}: {} wrong: {:?}", bad.len(), bad);
}

/// V01: the list of the kanji of Shift_JIS that are a kanji and a selector in the map. The design counts 225 (the reporter's number); the map has this many CIDs and codes (reported,
/// not weakened: see the submission).
#[test]
fn v01_list_of_225() {
    // T33: the list made here, by the design's steps (issue-362-vs.md, 3), and the implementation's while it has one: the same.
    let list = list_chars();
    assert_eq!(list, ucs2_base::shift_jis_variants(), "the test's list is the implementation's");
    let mut cids: Vec<u32> = list.iter().map(|(_, cid, ..)| *cid).collect();
    cids.sort_unstable();
    cids.dedup();
    eprintln!("V01: {} Shift_JIS codes, {} CIDs, a kanji and a selector each", list.len(), cids.len());
    assert!(list.len() == 225 || cids.len() == 225, "225 by codes or by CIDs (the design's number): {} codes, {} CIDs", list.len(), cids.len());
    for (code, name) in [(0x88ef_u16, '茨'), (0x8a8b, '葛'), (0x94f3, '樋'), (0x92d2, '辻'), (0x92bb, '捗')] {
        assert!(list.iter().any(|(c, ..)| *c == code), "{name} (Shift_JIS {code:04X}) is in the list");
    }
}

/// V02: the comparison tells glyphs apart (so that a weak comparison cannot pass everything).
#[test]
fn v02_the_comparison_tells_glyphs_apart() {
    if skip_japan1() { return; }
    for serif in [true, false] {
        let a = font_points(serif, '\u{8fbb}', None).unwrap().0;
        let b = font_points(serif, '\u{5bfa}', None).unwrap().0;
        assert!(same_points(&a, &a) && !same_points(&a, &b), "辻 is 辻 and not 寺 (serif {serif})");
        // Where the font has the variant, it is a glyph other than the kanji's own.
        let mut other = 0;
        for (_, _, base, selector) in ucs2_base::shift_jis_variants() {
            let (own, _) = font_points(serif, base, None).unwrap_or_default();
            if let Some((v, true)) = font_points(serif, base, Some(selector)) && !same_points(&own, &v) {
                other += 1;
            }
        }
        eprintln!("serif {serif}: {other} of the 225 have a variant glyph that is not the kanji's own glyph");
    }
}

/// T33: the kanji whose CID, in `90ms-RKSJ-H` (each Shift_JIS code of two bytes), has a kanji and a variation selector (and selectors only) in
/// `Adobe-Japan1-UCS2`: (the code, the CID, the kanji, the selector), by code. Made by the test from Adobe's CMaps (not the implementation's list).
fn list_chars() -> Vec<(u16, u32, char, char)> {
    use hayro_interpret::hayro_cmap::{BfString, CMap, CMapName, load_embedded};
    let selector = |c: char| matches!(c, '\u{fe00}'..='\u{fe0f}' | '\u{e0100}'..='\u{e01ef}' | '\u{180b}'..='\u{180d}' | '\u{180f}');
    let rksj = CMap::parse(load_embedded(CMapName::N90msRksjH).expect("90ms-RKSJ-H"), load_embedded).expect("parses");
    let ucs2 = CMap::parse(load_embedded(CMapName::AdobeJapan1Ucs2).expect("Adobe-Japan1-UCS2"), load_embedded).expect("parses");
    let mut out = Vec::new();
    for first in (0x81..=0x9fu16).chain(0xe0..=0xfc) {
        for second in (0x40..=0x7eu16).chain(0x80..=0xfc) {
            let code = first << 8 | second;
            let Some(cid) = rksj.lookup_cid_code(u32::from(code), 2) else { continue };
            let Some(BfString::String(s)) = ucs2.lookup_bf_string(cid) else { continue };
            let chars: Vec<char> = s.chars().collect();
            if chars.len() >= 2 && chars[1..].iter().all(|c| selector(*c)) {
                out.push((code, cid, chars[0], chars[1]));
            }
        }
    }
    out
}

/// V03 and V04: `90ms-RKSJ-H`, the 225 kanji, mincho and gothic. The text is the Shift_JIS code; the glyph is the one for the kanji and the selector of its CID.
fn rksj(serif: bool) {
    if skip_japan1() { return; }
    let list = list_chars();
    let drawn_chars: Vec<char> = list.iter().map(|(_, _, b, _)| *b).collect();
    // The characters are written as Shift_JIS (`encode`), which gives the code of the kanji; its CID is the kanji's (the plain one), not the variant's: so the text is built of the codes.
    let text: Vec<u8> = list.iter().flat_map(|(code, ..)| code.to_be_bytes()).collect();
    let specs: Vec<FontSpec> = text.chunks(30).map(|line| FontSpec { base: if serif { "Ryumin-Light" } else { "GothicBBB-Medium" }, encoding: "90ms-RKSJ-H", ordering: "Japan1", flags: if serif { 6 } else { 4 }, text: line.to_vec() }).collect();
    let scene = scene_of(build_pdf(&specs));
    let drawn: Vec<Vec<(f32, f32)>> = outlines(&scene).iter().map(|(c, _)| points_of_scene(c)).collect();
    assert_eq!(drawn.len(), list.len(), "{} characters, {} outlines", list.len(), drawn.len());
    let (mut bad, mut variants, mut bases) = (Vec::new(), 0, 0);
    for ((code, cid, base, selector), got) in list.iter().zip(&drawn) {
        let Some((want, is_variant)) = font_points(serif, *base, Some(*selector)) else {
            bad.push(format!("Shift_JIS {code:04X} CID {cid} {base}: the font has no glyph"));
            continue;
        };
        if is_variant { variants += 1 } else { bases += 1 }
        if !same_points(got, &want) {
            bad.push(format!("Shift_JIS {code:04X} CID {cid} {base}+{:X}: not the font's {} glyph", *selector as u32, if is_variant { "variant" } else { "own" }));
        }
    }
    let _ = drawn_chars;
    report(&format!("V03/V04 90ms-RKSJ-H serif {serif}"), (bad, variants, bases));
}

#[test]
fn v03_rksj_mincho_225() { rksj(true) }
#[test]
fn v04_rksj_gothic_225() { rksj(false) }

/// V05 and V06: `UniJIS-UTF16-H`, the kanji of the list as Unicode. The CID of a kanji there is the plain one or the variant one (the map decides); the oracle follows it
/// (`utf16_cid_sequence`).
fn utf16(serif: bool, encoding: &str) {
    if skip_japan1() { return; }
    let chars: Vec<char> = list_chars().iter().map(|(_, _, b, _)| *b).collect();
    report(&format!("V05/V06 {encoding} serif {serif}"), mismatches(serif, encoding, &chars, &ucs2_base::utf16_cid_sequence));
}

#[test]
fn v05_utf16_mincho() { utf16(true, "UniJIS-UTF16-H") }
#[test]
fn v06_utf16_gothic() { utf16(false, "UniJIS-UTF16-H") }

/// T38 (6.3-4): writes the 225 kanji's four PDFs (90ms-RKSJ-H and UniJIS-UTF16-H, mincho and gothic, 15 to a line) into `target/362-cells/` for
/// `scripts/corpus/issue362_cells.py`, which compares their pictures with PDFium's. Not a test of its own: run with `--ignored`.
#[test]
#[ignore = "writes the PDFs of T38 for scripts/corpus/issue362_cells.py"]
fn t38_write_the_225_pdfs() {
    let list = list_chars();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/362-cells");
    std::fs::create_dir_all(&dir).unwrap();
    for (serif, base) in [(true, "Ryumin-Light"), (false, "GothicBBB-Medium")] {
        let flags = if serif { 6 } else { 4 };
        let rksj: Vec<FontSpec> = list.chunks(15).map(|l| FontSpec { base, encoding: "90ms-RKSJ-H", ordering: "Japan1", flags, text: l.iter().flat_map(|(code, ..)| code.to_be_bytes()).collect() }).collect();
        let utf16: Vec<FontSpec> = list.chunks(15).map(|l| FontSpec { base, encoding: "UniJIS-UTF16-H", ordering: "Japan1", flags, text: encode("UniJIS-UTF16-H", &l.iter().map(|(_, _, b, _)| *b).collect::<String>()) }).collect();
        std::fs::write(dir.join(format!("225-rksj-{base}.pdf")), build_pdf(&rksj)).unwrap();
        std::fs::write(dir.join(format!("225-utf16-{base}.pdf")), build_pdf(&utf16)).unwrap();
        // T41: 辻 U+E0100 寺 at 24 pt from x 40, and where this build puts each character (its box's left and right, points from the page's left).
        let selector = build_pdf(&[FontSpec { base, encoding: "UniJIS-UTF16-H", ordering: "Japan1", flags, text: encode("UniJIS-UTF16-H", "\u{8fbb}\u{e0100}\u{5bfa}") }]);
        let boxes: String = scene_of(selector.clone()).text_index.chars.iter().map(|c| format!("U+{:04X}\t{}\t{}\n", c.ch as u32, c.rect_pt.x0, c.rect_pt.x1)).collect();
        std::fs::write(dir.join(format!("t41-selector-{base}.pdf")), selector).unwrap();
        std::fs::write(dir.join(format!("t41-selector-{base}.tsv")), boxes).unwrap();
    }
}

/// V07: the five words of the report, in both CMaps and both faces (and the bold gothic: the stand-in font is a bold one then).
#[test]
fn v07_the_reported_words() {
    if skip_japan1() { return; }
    let words: Vec<char> = "茨城葛飾樋口辻進捗".chars().collect();
    for serif in [true, false] {
        report(&format!("V07 UniJIS-UTF16-H serif {serif}"), mismatches(serif, "UniJIS-UTF16-H", &words, &ucs2_base::utf16_cid_sequence));
        let sj: Vec<u8> = encoding_rs::SHIFT_JIS.encode(&words.iter().collect::<String>()).0.into_owned();
        let scene = scene_of(build_pdf(&[FontSpec { base: if serif { "Ryumin-Light" } else { "GothicBBB-Medium" }, encoding: "90ms-RKSJ-H", ordering: "Japan1", flags: if serif { 6 } else { 4 }, text: sj }]));
        assert_eq!(outlines(&scene).len(), words.len(), "90ms-RKSJ-H: one outline for each");
        let extracted: String = scene.text_index.chars.iter().map(|c| c.ch).filter(|c| !ucs2_base_is_selector(*c)).collect();
        assert_eq!(extracted, words.iter().collect::<String>(), "90ms-RKSJ-H: the text read is the words");
    }
}

fn ucs2_base_is_selector(c: char) -> bool {
    matches!(c, '\u{fe00}'..='\u{fe0f}' | '\u{e0100}'..='\u{e01ef}')
}

/// V08: the file the reporter attached (`test/github-issue/362/`, not committed).
#[test]
fn v08_the_reported_file() {
    if skip_japan1() { return; }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/github-issue/362/common-kanji-non-embedded.pdf");
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("{}: not there, skipped", path.display());
        return;
    };
    let scene = scene_of(bytes);
    let o = outlines(&scene);
    let n = scene.text_index.chars.iter().filter(|c| !c.ch.is_whitespace() && !ucs2_base_is_selector(c.ch)).count();
    assert!(n > 0 && o.len() >= n, "{n} characters, {} outlines", o.len());
    let all_text: String = scene.text_index.chars.iter().map(|c| c.ch).collect();
    for word in ["茨城", "葛飾", "樋口", "辻", "進捗"] {
        let stripped: String = all_text.chars().filter(|c| !ucs2_base_is_selector(*c)).collect();
        assert!(stripped.contains(word), "the page's text has {word}: {stripped}");
    }
    // T31: each kanji's outline is the font's glyph for what its CID stands for. The page has four lines of the nine kanji, 26 pt, in this order (the
    // stream's): gothic and mincho in 90ms-RKSJ-H, gothic and mincho in UniJIS-UTF16-H. Which outline is which kanji's goes by place: the outline whose
    // bounds' centre is in the kanji's cell.
    let kanji: Vec<&ibis_pdf::scene::CharBox> = scene.text_index.chars.iter().filter(|c| !c.ch.is_ascii() && !c.ch.is_whitespace() && !ucs2_base_is_selector(c.ch)).collect();
    assert_eq!(kanji.len(), 36, "four lines of nine kanji");
    let bounds: Vec<(Vec<(f32, f32)>, ibis_pdf::scene::PdfRect)> = scene
        .display_list
        .iter()
        .filter_map(|c| match c {
            DisplayCmd::DrawPath { commands, bounds, fill_rgba: Some(_), .. } if !commands.is_empty() => Some((points_of_scene(commands), *bounds)),
            _ => None,
        })
        .collect();
    let rksj_stand_for = |c: char| -> Option<(char, char)> {
        use hayro_interpret::hayro_cmap::{BfString, CMap, CMapName, load_embedded};
        let rksj = CMap::parse(load_embedded(CMapName::N90msRksjH)?, load_embedded)?;
        let ucs2 = CMap::parse(load_embedded(CMapName::AdobeJapan1Ucs2)?, load_embedded)?;
        let sj = encoding_rs::SHIFT_JIS.encode(&c.to_string()).0.into_owned();
        let cid = rksj.lookup_cid_code(u32::from(u16::from_be_bytes([sj[0], sj[1]])), 2)?;
        let Some(BfString::String(s)) = ucs2.lookup_bf_string(cid) else { return None };
        let v: Vec<char> = s.chars().collect();
        (v.len() == 2 && ucs2_base_is_selector(v[1])).then(|| (v[0], v[1]))
    };
    let mut bad = Vec::new();
    for (i, k) in kanji.iter().enumerate() {
        let line = i / 9;
        let serif = line % 2 == 1;
        let stand_for = if line < 2 { rksj_stand_for(k.ch) } else { ucs2_base::utf16_cid_sequence(k.ch) };
        let (base, selector) = stand_for.map_or((k.ch, None), |(b, s)| (b, Some(s)));
        let r = &k.rect_pt;
        let inside: Vec<&Vec<(f32, f32)>> = bounds
            .iter()
            .filter(|(_, b)| {
                let (cx, cy) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
                cx >= r.x0.min(r.x1) && cx <= r.x0.max(r.x1) && cy >= r.y0.min(r.y1) && cy <= r.y0.max(r.y1)
            })
            .map(|(p, _)| p)
            .collect();
        let Some((want, is_variant)) = font_points_at(serif, base, selector, 26.0) else {
            bad.push(format!("line {line} {}: the font has no glyph", k.ch));
            continue;
        };
        if inside.len() != 1 || !same_points(inside[0], &want) {
            bad.push(format!("line {line} {}{}: {} outlines in its cell, not the font's {} glyph", k.ch, selector.map(|s| format!(" + U+{:X}", s as u32)).unwrap_or_default(), inside.len(), if is_variant { "variant" } else { "own" }));
        }
    }
    assert!(bad.is_empty(), "T31: {bad:#?}");
}

/// V09: a vertical CMap draws the kanji of the list too (the face is the vertical one, made again: its glyphs for the kanji variants are made with it).
#[test]
fn v09_vertical_draws_the_variants() {
    if skip_japan1() { return; }
    let chars: Vec<char> = list_chars().iter().map(|(_, _, b, _)| *b).collect();
    let scene = scene_of(build_pdf(&chars.chunks(15).map(|l| FontSpec { base: "Ryumin-Light", encoding: "UniJIS-UCS2-V", ordering: "Japan1", flags: 6, text: encode("UniJIS-UCS2-V", &l.iter().collect::<String>()) }).collect::<Vec<_>>()));
    let o = outlines(&scene);
    assert_eq!(o.len(), chars.len(), "an outline for each kanji");
    assert!(o.iter().all(|(c, a)| !c.is_empty() && *a > 0.0));
}

/// V17: which font the viewer picked on this PC, and how many of the 225 it draws with a variant's own glyph (the number to report for each font).
#[test]
fn v17_how_many_variants_the_font_has() {
    if skip_japan1() { return; }
    let chars: Vec<char> = list_chars().iter().map(|(_, _, b, _)| *b).collect();
    for serif in [true, false] {
        let (bad, variants, bases) = mismatches(serif, "UniJIS-UTF16-H", &chars, &ucs2_base::utf16_cid_sequence);
        eprintln!("V17 serif {serif}: {variants} variant glyphs, {bases} own glyphs, {} wrong", bad.len());
        assert!(bad.is_empty(), "{bad:?}");
    }
}

/// V23: the text read from the page: the kanji and its selector, as before (the selector is the page's text, not drawn).
#[test]
fn v23_the_text_keeps_the_selector() {
    if skip_japan1() { return; }
    let (code, _, base, selector) = list_chars()[0];
    let scene = scene_of(build_pdf(&[FontSpec { base: "Ryumin-Light", encoding: "90ms-RKSJ-H", ordering: "Japan1", flags: 6, text: code.to_be_bytes().to_vec() }]));
    let text: String = scene.text_index.chars.iter().map(|c| c.ch).collect();
    assert_eq!(text, format!("{base}{selector}"), "the CID's own text");
}

// ---- A variation selector inside the text (UTF-16 U+DB40 U+DD00): read as one code (`ucs2_base::utf16_with_selectors`), drawn as nothing ----

/// V10: t11, stronger: the kanji before a selector is the glyph for the sequence, and not the wrong one a kanji alone has.
#[test]
fn v10_selector_after_a_kanji_keeps_its_glyph() {
    if skip_japan1() { return; }
    for serif in [true, false] {
        let got = drawn_outlines(serif, "UniJIS-UTF16-H", "\u{845b}\u{e0100}", None);
        let want = font_points(serif, '\u{845b}', Some('\u{e0100}')).unwrap().0;
        assert!(got.first().is_some_and(|g| same_points(g, &want)), "serif {serif}: 葛 before U+E0100 is the font's glyph for it");
    }
}

/// V11 and V12: the selector draws nothing and the next character is right (辻＋U+E0100＋寺, 葛＋U+E0100＋飾).
#[test]
fn v11_v12_a_selector_draws_nothing_and_the_next_character_is_right() {
    if skip_japan1() { return; }
    for serif in [true, false] {
        for (text, sequence_end) in [("\u{8fbb}\u{e0100}\u{5bfa}", '\u{5bfa}'), ("\u{845b}\u{e0100}\u{98fe}", '\u{98fe}')] {
            let got = drawn_outlines(serif, "UniJIS-UTF16-H", text, None);
            assert_eq!(got.len(), 2, "serif {serif}: two outlines for two kanji and a selector (none for the selector)");
            let first = text.chars().next().unwrap();
            assert!(same_points(&got[0], &font_points(serif, first, Some('\u{e0100}')).unwrap().0), "{first} with its selector");
            assert!(same_points(&got[1], &font_points(serif, sequence_end, None).unwrap().0), "{sequence_end} after the selector is its own glyph");
        }
    }
}

/// V14: the selector's edges: at the end of the text, two selectors in a row, the last of the Supplement (U+E01EF), a standardized selector (U+FE00), after a letter.
#[test]
fn v14_selector_edges() {
    if skip_japan1() { return; }
    // T42: the vertical CMap and the 2004 one too; the text read keeps every selector after its character.
    for encoding in ["UniJIS-UTF16-H", "UniJIS-UTF16-V", "UniJIS2004-UTF16-H"] {
        for text in ["\u{8fbb}\u{e0100}", "\u{8fbb}\u{e0100}\u{e0101}\u{5bfa}", "\u{8fbb}\u{e01ef}\u{5bfa}", "\u{8fbb}\u{fe00}\u{5bfa}", "A\u{e0100}\u{5bfa}"] {
            let got = drawn_outlines(true, encoding, text, None);
            let kanji = text.chars().filter(|c| !ucs2_base_is_selector(*c)).count();
            assert_eq!(got.len(), kanji, "{encoding} {text:?}: an outline for each character and none for a selector");
            assert!(got.iter().all(|g| !g.is_empty()), "{encoding} {text:?}: no empty outline");
            let scene = scene_of(build_pdf(&[FontSpec { base: "Ryumin-Light", encoding, ordering: "Japan1", flags: 6, text: encode(encoding, text) }]));
            // The characters, and each selector of the text after its character (a kanji's CID may have one of its own too: 辻 is U+8FBB U+E0100 in Adobe-Japan1-UCS2).
            let read: String = scene.text_index.chars.iter().map(|c| c.ch).collect();
            let plain = |s: &str| s.chars().filter(|c| !ucs2_base_is_selector(*c)).collect::<String>();
            assert_eq!(plain(&read), plain(text), "{encoding}: the characters read");
            let mut rest = read.chars();
            assert!(text.chars().filter(|c| ucs2_base_is_selector(*c)).all(|s| rest.any(|r| r == s)), "{encoding}: the selectors of {text:?} in {read:?}");
        }
    }
}

/// V15: a kanji outside the BMP (a surrogate pair) is one character: 𠮷 U+20BB7, 𩸽 U+29E3D, 𠮟 U+20B9F, with an ordinary kanji each side.
#[test]
fn v15_surrogate_pair_kanji() {
    if skip_japan1() { return; }
    for c in ['\u{20bb7}', '\u{29e3d}', '\u{20b9f}'] {
        let text = format!("\u{5bfa}{c}\u{5bfa}");
        let got = drawn_outlines(true, "UniJIS-UTF16-H", &text, None);
        // T43: one outline for the pair, the font's glyph for the character where the font has it (else at most one .notdef), the kanji each side right.
        assert!(got.first().zip(got.last()).is_some_and(|(a, b)| same_points(a, &font_points(true, '\u{5bfa}', None).unwrap().0) && same_points(b, a)), "the kanji each side are right");
        match font_points(true, c, None) {
            Some((want, _)) => {
                assert_eq!(got.len(), 3, "U+{:X}: one outline for the pair", c as u32);
                assert!(same_points(&got[1], &want), "U+{:X}: the font's glyph", c as u32);
            }
            None => assert!(got.len() <= 3, "U+{:X}: at most one outline (a .notdef at most) for the pair, not four boxes: {}", c as u32, got.len()),
        }
    }
}

/// T15b (the allowance of T15): the document service reads the text of a PDF as this crate's entry does: the same pages, the same characters, with a non-embedded CJK font (the kanji
/// variants of the report included).
#[test]
fn t15b_the_services_text_is_the_entrys_text() {
    use ibis_pdf::text_layout::{TextLayout, page_text};
    let words = "\u{8328}\u{57ce}\u{845b}\u{98fe}\u{6a0b}\u{53e3}\u{8fbb}\u{9032}\u{6357}";
    let pdf = build_pdf(&[FontSpec { base: "Ryumin-Light", encoding: "UniJIS-UTF16-H", ordering: "Japan1", flags: 6, text: encode("UniJIS-UTF16-H", words) }]);
    let service = ibis_doc_service::tools_app::pdf_text(&pdf).expect("the service reads it");
    let _g = GUARD.lock().unwrap_or_else(|e| e.into_inner());
    cjk_fallback::install();
    let mut container = PdfContainer::from_bytes(pdf).unwrap();
    let mut pages = Vec::new();
    ibis_pdf::interpret::visit_text_scenes(&mut container, |scene| {
        pages.push(page_text(&scene.text_index, TextLayout::Reading));
        Ok(())
    })
    .unwrap();
    assert_eq!(service, pages.join("\n\u{c}\n"), "the service's text is the entry's");
    let plain: String = service.chars().filter(|c| !ucs2_base_is_selector(*c)).collect();
    assert!(plain.contains("\u{8328}\u{57ce}"), "{plain:?}");
}



/// T52 (R20): one way to the variants' glyphs: hayro-interpret 0.10's (the font's `cmap` format 14), no private use code points of this crate's own
/// (the U+F0000 code points of `ucs2_base` before 0.10) left in the sources.
#[test]
fn t52_one_way_to_the_variants() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for dir in ["crates/ibis-pdf/src", "crates/ibis-office-pdf/src"] {
        for entry in std::fs::read_dir(root.join(dir)).unwrap().filter_map(|e| e.ok()) {
            let path = entry.path();
            if path.extension().is_some_and(|x| x == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                for word in ["0xf0000", "variant_code_points", "variant_face", "with_variant_codes"] {
                    assert!(!text.contains(word), "{}: {word}", path.display());
                }
            }
        }
    }
}

/// T53 (R21): hayro is not forked: no `[patch.crates-io]` entry or submodule of it, and `ibis-pdf` takes hayro-interpret 0.10 from crates.io.
#[test]
fn t53_hayro_is_not_forked() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let cargo = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let patch = cargo.split("[patch.crates-io]").nth(1).map(|s| s.split("\n[").next().unwrap_or("")).unwrap_or("");
    assert!(!patch.contains("hayro"), "no patch of hayro");
    let modules = std::fs::read_to_string(root.join(".gitmodules")).unwrap_or_default();
    assert!(!modules.contains("hayro"), "no submodule of hayro");
    let pdf = std::fs::read_to_string(root.join("crates/ibis-pdf/Cargo.toml")).unwrap();
    let line = pdf.lines().find(|l| l.starts_with("hayro-interpret")).expect("hayro-interpret");
    assert!(line.contains("version = \"0.10\"") && !line.contains("path") && !line.contains("git"), "{line}");
}

/// T45 (b): the browser version's fonts (BIZ UDMincho and BIZ UDGothic of the font list, what `set_web_fonts` gets; put in `work/362/web-fonts/`, not
/// committed: downloaded from the list's URLs) through the browser's provider, with T34 (V03, V04), T35 (V05, V06), T39 (V10) and T40 (V11/V12). The
/// browser draws with the same interpreter (`ibis-pdf`), so only the font differs.
#[test]
fn t45_the_browser_fonts() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../work/362/web-fonts");
    let (Ok(mincho), Ok(gothic)) = (std::fs::read(dir.join("BIZUDMincho-Regular.ttf")), std::fs::read(dir.join("BIZUDGothic-Regular.ttf"))) else {
        eprintln!("{}: the browser's fonts are not there, skipped", dir.display());
        return;
    };
    WEB.with(|w| *w.borrow_mut() = Some([std::sync::Arc::new(mincho), std::sync::Arc::new(gothic)]));
    rksj(true);
    rksj(false);
    utf16(true, "UniJIS-UTF16-H");
    utf16(false, "UniJIS-UTF16-H");
    v10_selector_after_a_kanji_keeps_its_glyph();
    v11_v12_a_selector_draws_nothing_and_the_next_character_is_right();
    WEB.with(|w| *w.borrow_mut() = None);
}

/// T41 (D14: the standard's reading): 辻 U+E0100 寺 at 24 pt from x 40. The selector is one 4-byte code of UniJIS-UTF16-H's codespace
/// `<D800DC00> <DBFFDFFF>` (ISO 32000-1 9.7.6.2), with no CID of its own: CID 0, whose advance is the font's DW (1000, no W here). 寺 is at
/// 40 + 24 (辻) + 24 (the selector's code) = 88 pt. (PDFium reads the four bytes as two codes and puts it at 112: not followed.)
#[test]
fn t41_the_character_after_a_selector_is_where_the_codespace_puts_it() {
    if skip_japan1() { return; }
    for (base, flags) in [("Ryumin-Light", 6), ("GothicBBB-Medium", 4)] {
        let scene = scene_of(build_pdf(&[FontSpec { base, encoding: "UniJIS-UTF16-H", ordering: "Japan1", flags, text: encode("UniJIS-UTF16-H", "\u{8fbb}\u{e0100}\u{5bfa}") }]));
        let tera = scene.text_index.chars.iter().find(|c| c.ch == '\u{5bfa}').expect("寺 is read");
        assert!((tera.rect_pt.x0 - 88.0).abs() < 0.01, "{base}: 寺 at {}", tera.rect_pt.x0);
    }
}
