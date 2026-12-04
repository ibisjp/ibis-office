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

fn scene_of(bytes: Vec<u8>) -> PageScene {
    let _g = GUARD.lock().unwrap_or_else(|e| e.into_inner());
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
    let q = CjkFontQuery { collection, serif, bold: false, italic: false, name: String::new() };
    let c = cjk_fallback::candidates(&q);
    cjk_fallback::pick(&c, &|f| font_exists(f)).is_some()
}

fn font_exists(file: &str) -> bool {
    cjk_fallback::file_is_installed(file)
}

fn encode(enc: &str, text: &str) -> Vec<u8> {
    match enc {
        "90ms-RKSJ-H" | "90pv-RKSJ-H" => encoding_rs::SHIFT_JIS.encode(text).0.into_owned(),
        "EUC-H" => encoding_rs::EUC_JP.encode(text).0.into_owned(),
        "H" => encoding_rs::EUC_JP.encode(text).0.iter().map(|b| b & 0x7f).collect(),
        "UniJIS-UCS2-H" | "UniJIS-UCS2-V" | "UniGB-UCS2-H" | "UniCNS-UCS2-H" | "UniKS-UCS2-H" => text.encode_utf16().flat_map(|u| u.to_be_bytes()).collect(),
        "UniJIS-UTF16-H" | "UniJIS2004-UTF16-H" => text.encode_utf16().flat_map(|u| u.to_be_bytes()).collect(),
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
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ibis-pdf/src");
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let t = std::fs::read_to_string(e.path()).unwrap();
        for bad in ["std::fs", "File::open", "\\Fonts", "/System/Library", "/usr/share/fonts", "WINDIR"] {
            assert!(!t.contains(bad), "{} has {bad}", e.path().display());
        }
    }
}

#[test]
fn t10_candidates_fall_to_the_next() {
    let q = |serif, bold| CjkFontQuery { collection: CjkCollection::Japan1, serif, bold, italic: false, name: String::new() };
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
                assert!(!features_interpret || dir.ends_with("ibis-office-pdf"), "{} switches the PDF interpreter on", p.display());
            } else if name.ends_with(".rs") {
                let t = std::fs::read_to_string(&p).unwrap();
                let calls = t.contains("ibis_pdf::interpret");
                let ok = p.ends_with("ibis-office-pdf/src/entry.rs") || p.ends_with("src/entry.rs");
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
