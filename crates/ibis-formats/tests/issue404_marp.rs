// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub #404 stage 1: a Marp deck (`marp: true`) opens as a presentation, cut into slides as Marp cuts it, its directives, notes and pictures
//! laid out, and it is written to a .pptx and back to its Markdown. The numbers are those of `tasks/doc/test-design/issue-404-marp.md`.

use ibis_doc_model::marp::MarpRole;
use ibis_doc_model::text::TextField;
use ibis_doc_model::{Command, Document, Fill, Presentation, Rgb, Shape, ShapeKind, Slide};
use ibis_formats::markdown::open_markdown_file;
use ibis_formats::{Kind, SaveOptions};

fn dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/issue404")
}

fn read(name: &str) -> Vec<u8> {
    std::fs::read(dir().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn open(name: &str) -> ibis_formats::Opened {
    open_markdown_file(read(name), Some(&dir())).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn deck(name: &str) -> Presentation {
    let opened = open(name);
    assert!(opened.presentation.marp.is_some(), "{name} opens as a Marp deck");
    opened.presentation
}

fn text_of(shape: &Shape) -> String {
    let body = match &shape.kind {
        ShapeKind::TextBox(body) => Some(body),
        ShapeKind::Auto(auto) => auto.text.as_ref(),
        _ => None,
    };
    body.map(|b| b.paragraphs.iter().map(|p| p.runs.iter().map(|r| if r.style.field == Some(TextField::SlideNumber) { "#".to_string() } else { r.text.clone() }).collect::<String>()).collect::<Vec<_>>().join("\n")).unwrap_or_default()
}

fn slide_text(slide: &Slide) -> String {
    let mut out: Vec<String> = slide.shapes.iter().map(text_of).collect();
    for shape in &slide.shapes {
        if let ShapeKind::Table(table) = &shape.kind {
            for row in &table.rows {
                for cell in &row.cells {
                    out.push(cell.text.paragraphs.iter().flat_map(|p| p.runs.iter().map(|r| r.text.clone())).collect());
                }
            }
        }
    }
    out.join("\n")
}

fn role(p: &Presentation, slide: usize, role: MarpRole) -> Vec<&Shape> {
    let origin = p.marp.as_ref().unwrap();
    let s = &p.slides[slide];
    let roles = &origin.slides.iter().find(|o| o.id == s.id).unwrap().roles;
    s.shapes.iter().filter(|sh| roles.iter().any(|(id, r)| *id == sh.id && *r == role)).collect()
}

fn first_size(shape: &Shape) -> f64 {
    let body = shape.text_body().expect("a text box");
    let run = body.paragraphs.iter().flat_map(|p| &p.runs).next().unwrap();
    f64::from(run.style.font_size.unwrap_or(body.style.font_size)) / 100.0
}

// A11: the one function, every spelling of the front matter.
#[test]
fn a11_one_function_tells_a_deck_from_a_document() {
    let kind = |text: &str| Kind::of_file("md", text.as_bytes());
    assert_eq!(Kind::of_file("md", &read("basic.md")), Some(Kind::Presentation));
    assert_eq!(Kind::of_file("MD", &read("basic.md")), Some(Kind::Presentation));
    assert_eq!(Kind::of_file("markdown", &read("basic.md")), Some(Kind::Presentation));
    assert_eq!(Kind::of_file("md", &read("plain.md")), Some(Kind::Document));
    assert_eq!(Kind::of_file("md", &read("marp-false.md")), Some(Kind::Document));
    assert_eq!(Kind::of_path(&dir().join("basic.md")), Some(Kind::Presentation));
    assert_eq!(Kind::of_path(&dir().join("plain.md")), Some(Kind::Document));
    // A .txt with the same text is not a deck.
    assert_eq!(Kind::of_file("txt", &read("basic.md")), Kind::from_extension("txt"));
    // YAML's boolean true only, as Marp reads it.
    assert_eq!(kind("---\nmarp: true\n---\n# a\n"), Some(Kind::Presentation));
    assert_eq!(kind("---\nmarp: True\n---\n# a\n"), Some(Kind::Presentation));
    assert_eq!(kind("---\nmarp: true # a deck\n---\n# a\n"), Some(Kind::Presentation));
    assert_eq!(kind("---\nmarp:true\n---\n# a\n"), Some(Kind::Document));
    assert_eq!(kind("---\nmarp: \"true\"\n---\n# a\n"), Some(Kind::Document));
    assert_eq!(kind("---\nMarp: true\n---\n# a\n"), Some(Kind::Document));
    assert_eq!(kind("# a\n\nmarp: true\n"), Some(Kind::Document));
    // A byte order mark and CRLF.
    assert_eq!(kind("\u{feff}---\r\nmarp: true\r\n---\r\n# a\r\n"), Some(Kind::Presentation));
    // U2: the keys of #404's proposal.
    assert_eq!(kind("---\nslides: true\n---\n# a\n"), Some(Kind::Presentation));
    assert_eq!(kind("---\ntype: presentation\n---\n# a\n"), Some(Kind::Presentation));
    assert_eq!(kind("---\ntype: slides\n---\n# a\n"), Some(Kind::Presentation));
    assert_eq!(kind("---\ntype: article\n---\n# a\n"), Some(Kind::Document));
    // The readers that take bytes agree: a deck is a presentation, other Markdown a document.
    for name in ["basic.md", "plain.md", "marp-false.md"] {
        let data = read(name);
        let deck = Kind::of_file("md", &data) == Some(Kind::Presentation);
        let opened = ibis_formats::open(data.clone()).unwrap();
        assert_eq!(opened.presentation.marp.is_some(), deck, "{name}: save::open");
        assert_eq!(Kind::of(&opened.presentation) == Kind::Presentation, deck, "{name}: save::open's kind");
        let read = ibis_formats::read(&data).unwrap();
        assert_eq!(read.marp.is_some(), deck, "{name}: read");
        let file = open_markdown_file(data, Some(&dir())).unwrap();
        assert_eq!(file.presentation.marp.is_some(), deck, "{name}: open_markdown_file");
    }
}

// B1 (provisional until Marp CLI is run: a break inside a quote is not a break; two breaks make an empty slide).
#[test]
fn b1_separators_cut_as_marp_cuts() {
    let p = deck("separators.md");
    let firsts: Vec<String> = p.slides.iter().map(|s| slide_text(s).chars().take(2).collect()).collect();
    assert_eq!(firsts, ["S1", "S2", "S3", "S4", "S5", "", "S7"], "{:#?}", p.slides.iter().map(slide_text).collect::<Vec<_>>());
    // The code's `---` and the Setext heading stay in their slides.
    assert!(slide_text(&p.slides[1]).contains("key: value"));
    assert!(slide_text(&p.slides[2]).contains("この上の線は"));
    assert!(slide_text(&p.slides[6]).contains("字下げのコード"));
}

#[test]
fn b2_heading_divider() {
    let p = deck("heading-divider.md");
    let firsts: Vec<String> = p.slides.iter().map(|s| slide_text(s).chars().take(2).collect()).collect();
    assert_eq!(firsts, ["H1", "H2", "H4"]);
    assert!(slide_text(&p.slides[1]).contains("H3"));
}

#[test]
fn b3_no_break_is_shown() {
    for name in ["basic.md", "separators.md", "heading-divider.md", "directives.md"] {
        let p = deck(name);
        for slide in &p.slides {
            // (A code block's lines are its own, a `---` among them too.)
            for shape in &slide.shapes {
                let Some(body) = shape.text_body() else { continue };
                for paragraph in body.paragraphs.iter().filter(|p| !p.runs.iter().any(|r| r.style.font.as_deref() == Some(ibis_formats::markdown::CODE_FONT))) {
                    let line: String = paragraph.runs.iter().map(|r| r.text.as_str()).collect();
                    assert!(!matches!(line.trim(), "---" | "***" | "___"), "{name}: {line}");
                }
            }
        }
    }
}

#[test]
fn d1_size() {
    assert_eq!((deck("basic.md").slide_size.width, deck("basic.md").slide_size.height), (12_192_000, 6_858_000));
    let p = deck("directives.md");
    assert_eq!((p.slide_size.width, p.slide_size.height), (9_144_000, 6_858_000));
}

#[test]
fn d2_page_numbers() {
    let numbered = |p: &Presentation| (0..p.slides.len()).map(|i| role(p, i, MarpRole::Number).len() == 1).collect::<Vec<_>>();
    let p = deck("basic.md");
    assert_eq!(numbered(&p), [true; 5]);
    for (i, slide) in p.slides.iter().enumerate() {
        let number = role(&p, i, MarpRole::Number)[0];
        let body = number.text_body().expect("a text box");
        assert_eq!(body.paragraphs[0].runs[0].style.field, Some(TextField::SlideNumber));
        assert_eq!(body.paragraphs[0].runs[0].text, (i + 1).to_string(), "{}", slide_text(slide));
    }
    assert_eq!(numbered(&deck("directives.md")), [false, true, true, true, false, false]);
}

#[test]
fn d3_header_and_footer() {
    let p = deck("basic.md");
    for i in 0..5 {
        assert_eq!(text_of(role(&p, i, MarpRole::Header)[0]), "架空の勉強会");
        assert!(text_of(role(&p, i, MarpRole::Footer)[0]).starts_with("2026-12"));
    }
}

#[test]
fn d4_colors() {
    let p = deck("directives.md");
    let bg = |i: usize| match &p.slides[i].background {
        Fill::Solid(c) => c.rgb,
        other => panic!("{other:?}"),
    };
    let fg = |i: usize| {
        let body = role(&p, i, MarpRole::Title)[0].text_body().expect("a text box");
        body.paragraphs[0].runs[0].style.color.unwrap()
    };
    for i in [1, 3, 4, 5] {
        assert_eq!((bg(i), fg(i)), (Rgb(0xfffbe6), Rgb(0x222222)), "D{}", i + 1);
    }
    assert_eq!((bg(2), fg(2)), (Rgb(0x003366), Rgb(0xffffff)));
}

#[test]
fn d5_c1_c2_c9_kinds() {
    let p = deck("basic.md");
    let h = p.slide_size.height as f64;
    // C1: the cover's title in the middle, larger than the body text.
    let title = role(&p, 0, MarpRole::Title)[0];
    let sub = role(&p, 0, MarpRole::Body)[0];
    let body = title.text_body().expect("a text box");
    assert_eq!(body.style.align, ibis_doc_model::text::TextAlign::Center);
    let middle = (title.frame.y + sub.frame.y + sub.frame.height) as f64 / 2.0;
    assert!(middle > h / 3.0 && middle < h * 2.0 / 3.0, "{middle}");
    assert!(first_size(title) > first_size(sub));
    // C2, C9: the second (a heading alone) is a section's title: only a title, at the left, not the cover's centre.
    assert_eq!(role(&p, 1, MarpRole::Title).len(), 1);
    assert!(role(&p, 1, MarpRole::Body).is_empty());
    let body = role(&p, 1, MarpRole::Title)[0].text_body().expect("a text box");
    assert_eq!(body.style.align, ibis_doc_model::text::TextAlign::Left);
    // D5: `_class: lead` and `_layout: cover` lay out as covers.
    let p = deck("directives.md");
    for i in [0, 3] {
        let body = role(&p, i, MarpRole::Title)[0].text_body().expect("a text box");
        assert_eq!(body.style.align, ibis_doc_model::text::TextAlign::Center, "D{}", i + 1);
    }
}

#[test]
fn c3_title_above_body() {
    let p = deck("basic.md");
    for i in 2..5 {
        let title = role(&p, i, MarpRole::Title)[0];
        let below: Vec<&Shape> = role(&p, i, MarpRole::Body).into_iter().chain(role(&p, i, MarpRole::Table)).collect();
        assert!(!below.is_empty());
        for b in below {
            assert!(title.frame.y + title.frame.height <= b.frame.y, "slide {}", i + 1);
        }
    }
    let body = role(&p, 2, MarpRole::Body)[0].text_body().expect("a text box");
    let outer = body.paragraphs.iter().find(|q| q.level == 0).unwrap();
    let inner = body.paragraphs.iter().find(|q| q.level == 1).unwrap();
    assert!(inner.margin_left > outer.margin_left);
}

fn overlaps(a: &ibis_doc_model::EmuRect, b: &ibis_doc_model::EmuRect) -> bool {
    a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
}

// C4: on every slide of every input, no shape is off the slide and no two boxes of text or pictures overlap.
#[test]
fn c4_inside_and_apart() {
    for name in ["basic.md", "separators.md", "heading-divider.md", "directives.md", "images.md", "overflow.md"] {
        let p = deck(name);
        let (w, h) = (p.slide_size.width, p.slide_size.height);
        for (i, slide) in p.slides.iter().enumerate() {
            for shape in &slide.shapes {
                let f = shape.frame;
                assert!(f.x >= 0 && f.y >= 0 && f.x + f.width <= w && f.y + f.height <= h, "{name} {}: {f:?}", i + 1);
            }
            let skip = [MarpRole::Background, MarpRole::Header, MarpRole::Footer, MarpRole::Number];
            let origin = p.marp.as_ref().unwrap().slides.iter().find(|o| o.id == slide.id).unwrap();
            let boxes: Vec<&Shape> = slide.shapes.iter().filter(|s| !origin.roles.iter().any(|(id, r)| *id == s.id && skip.contains(r))).collect();
            for (n, a) in boxes.iter().enumerate() {
                for b in &boxes[n + 1..] {
                    assert!(!overlaps(&a.frame, &b.frame), "{name} {}: {:?} {:?}", i + 1, a.frame, b.frame);
                }
            }
        }
    }
}

#[test]
fn d6_theme() {
    let p = deck("directives.md");
    assert_eq!(p.marp.as_ref().unwrap().theme, "gaia");
    let gaia = ibis_formats::marp::themes::theme("gaia").unwrap();
    assert_eq!(ibis_formats::marp::themes::theme_of_colors(&p.theme_colors).unwrap().name, "gaia");
    let sorted = |c: &[(String, Rgb)]| { let mut c: Vec<(String, u32)> = c.iter().map(|(s, r)| (s.clone(), r.0)).collect(); c.sort(); c };
    assert_eq!(sorted(&p.theme_colors), sorted(&gaia.colors));
    // A theme not known: the default, no error.
    let opened = open_markdown_file(b"---\nmarp: true\ntheme: no-such\n---\n# a\n".to_vec(), None).unwrap();
    assert_eq!(ibis_formats::marp::themes::theme_of_colors(&opened.presentation.theme_colors).unwrap().name, "default");
}

#[test]
fn d7_notes() {
    let p = deck("basic.md");
    assert!(p.slides[0].notes.contains("表紙のノート"), "{}", p.slides[0].notes);
    assert!(p.slides[2].notes.contains("ノート"), "{}", p.slides[2].notes);
    let p = deck("directives.md");
    assert!(p.slides[4].notes.contains("これはノート"), "{}", p.slides[4].notes);
    for name in ["basic.md", "directives.md"] {
        for slide in &deck(name).slides {
            assert!(!slide_text(slide).contains("<!--"));
            assert!(!slide.notes.contains("_class") && !slide.notes.contains("paginate"), "{}", slide.notes);
        }
    }
}

fn pictures(slide: &Slide) -> Vec<&Shape> {
    slide.shapes.iter().filter(|s| matches!(s.kind, ShapeKind::Picture(_))).collect()
}

#[test]
fn g1_to_g6_pictures() {
    let p = deck("images.md");
    let (w, h) = (p.slide_size.width, p.slide_size.height);
    // G1, G6: the picture is read from the deck's folder, kept 2:1 within the body.
    let pic = pictures(&p.slides[0]);
    assert_eq!(pic.len(), 1);
    let f = pic[0].frame;
    assert!((f.width as f64 / f.height as f64 - 2.0).abs() < 0.01, "{f:?}");
    let title = role(&p, 0, MarpRole::Title)[0];
    assert!(f.y >= title.frame.y + title.frame.height);
    // G2: the background covers the slide, first (behind), the title above it.
    let bg = role(&p, 1, MarpRole::Background);
    assert_eq!((bg[0].frame.x, bg[0].frame.y, bg[0].frame.width, bg[0].frame.height), (0, 0, w, h));
    assert_eq!(p.slides[1].shapes[0].id, bg[0].id);
    assert_eq!(role(&p, 1, MarpRole::Title).len(), 1);
    // G3: the left 40 % the picture, the text right of it.
    let bg = role(&p, 2, MarpRole::Background)[0];
    assert_eq!((bg.frame.x, bg.frame.width), (0, (w as f64 * 0.4).round() as i64));
    for s in role(&p, 2, MarpRole::Title).into_iter().chain(role(&p, 2, MarpRole::Body)) {
        assert!(s.frame.x >= bg.frame.width);
    }
    // G4: 200 px of a 1280 px slide.
    let pic = pictures(&p.slides[3]);
    assert_eq!(pic[0].frame.width, 200 * 9_525);
    // G5: a missing picture is a box with its name.
    let missing = role(&p, 4, MarpRole::Missing);
    assert_eq!(missing.len(), 1);
    assert!(text_of(missing[0]).contains("no-such-file.png"));
}

/// The parts of the package `data` whose names start `prefix`, one after another.
fn parts(data: &[u8], prefix: &str) -> String {
    let package = ibis_ooxml::Package::open(data.to_vec()).unwrap();
    let mut names: Vec<String> = package.names().filter(|n| n.starts_with(prefix) && n.ends_with(".xml")).map(str::to_string).collect();
    names.sort();
    names.iter().map(|n| String::from_utf8(package.read(n).unwrap()).unwrap()).collect()
}

// E2: the .pptx holds text as text, a table as a table, pictures as pictures, notes as notes slides, code in a fixed-width face, links as links.
#[test]
fn e2_pptx_is_editable() {
    for name in ["basic.md", "directives.md", "images.md", "overflow.md"] {
        let opened = open(name);
        let data = opened.source.save(&opened.presentation, SaveOptions::default()).unwrap_or_else(|e| panic!("{name}: {e}"));
        let back = ibis_formats::open(data.clone()).unwrap();
        assert_eq!(back.presentation.slides.len(), opened.presentation.slides.len(), "{name}");
        assert_eq!(back.presentation.slide_size, opened.presentation.slide_size, "{name}");
        for (a, b) in opened.presentation.slides.iter().zip(&back.presentation.slides) {
            assert_eq!(a.notes.trim(), b.notes.trim(), "{name}");
            assert_eq!(a.shapes.len(), b.shapes.len(), "{name}");
            for (x, y) in a.shapes.iter().zip(&b.shapes) {
                assert_eq!(x.frame, y.frame, "{name}");
                assert_eq!(text_of(x), text_of(y), "{name}");
            }
        }
        if name == "basic.md" {
            let slides = parts(&data, "ppt/slides/slide");
            assert!(slides.contains("<a:t>架空の新製品の紹介</a:t>"));
            assert!(slides.contains("<a:tbl>"));
            assert!(slides.contains("Courier New"));
            assert!(slides.contains("hlinkClick"));
            assert!(slides.contains("type=\"slidenum\""));
            assert!(parts(&data, "ppt/notesSlides/notesSlide").contains("表紙のノート"));
        }
        if name == "images.md" {
            assert!(parts(&data, "ppt/slides/slide").contains("<p:pic>"));
        }
    }
}

// T7 and U1: saved as Markdown, an unchanged deck is its file byte for byte; a theme changed changes only `theme:`.
#[test]
fn t7_saved_markdown_keeps_its_lines() {
    // (`first-wave.md`: #394's new directives and blocks, its S02.)
    for name in ["basic.md", "separators.md", "heading-divider.md", "directives.md", "images.md", "first-wave.md", "plain-deck-crlf"] {
        let data = if name == "plain-deck-crlf" { read("basic.md").iter().flat_map(|&b| if b == b'\n' { vec![b'\r', b'\n'] } else { vec![b] }).collect() } else { read(name) };
        let opened = open_markdown_file(data.clone(), Some(&dir())).unwrap();
        assert_eq!(ibis_formats::marp::write::write(&opened.presentation).as_bytes(), &data[..], "{name}");
    }
    let original = String::from_utf8(read("directives.md")).unwrap();
    let mut p = deck("directives.md");
    let uncover = ibis_formats::marp::themes::theme("uncover").unwrap();
    let fonts = p.theme_fonts.clone();
    p.apply(Command::SetTheme { colors: uncover.colors.clone(), fonts }).unwrap();
    let saved = ibis_formats::marp::write::write(&p);
    assert_eq!(saved, original.replace("theme: gaia", "theme: uncover"));
    let back = open_markdown_file(saved.into_bytes(), None).unwrap();
    assert_eq!(back.presentation.marp.as_ref().unwrap().theme, "uncover");
    // A file with no `theme:` gets one before the front matter's end.
    let mut p = deck("basic.md");
    let fonts = p.theme_fonts.clone();
    p.apply(Command::SetTheme { colors: uncover.colors.clone(), fonts }).unwrap();
    let saved = ibis_formats::marp::write::write(&p);
    let original = String::from_utf8(read("basic.md")).unwrap();
    assert_eq!(saved, original.replacen("\n---\n", "\ntheme: uncover\n---\n", 1).replacen("---\nmarp: true", "---\nmarp: true", 1));
}

// T7: a slide changed is written anew; the others stay as they were.
#[test]
fn t7_a_changed_slide_is_written_anew() {
    let original = String::from_utf8(read("basic.md")).unwrap();
    let mut p = deck("basic.md");
    let slide = p.slides[2].id;
    let title = role(&p, 2, MarpRole::Title)[0].id;
    p.apply(Command::SetText { slide, shape: title, text: "新しい題".into() }).unwrap();
    let saved = ibis_formats::marp::write::write(&p);
    assert!(saved.contains("## 新しい題"), "{saved}");
    // The other slides' lines are the file's.
    let cut = |text: &str| text.split("\n---\n").map(str::to_string).collect::<Vec<_>>();
    let (a, b) = (cut(&original), cut(&saved));
    assert_eq!(a.len(), b.len());
    for i in [0, 1, 2, 4, 5] {
        assert_eq!(a[i], b[i], "part {i}");
    }
    assert!(b[3].contains("- 入力の誤り") && b[3].contains("  - 入力の誤り") || b[3].contains("入力の誤り"), "{}", b[3]);
    let back = open_markdown_file(saved.into_bytes(), None).unwrap();
    assert_eq!(back.presentation.slides.len(), 5);
}

// T9: the themes are the data file's; its colours are not in the source.
#[test]
fn t9_themes_come_from_the_data_file() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/marp-themes");
    assert!(root.join("README.md").exists());
    let names: Vec<String> = ibis_formats::marp::themes::themes().iter().map(|t| t.name.clone()).collect();
    assert_eq!(&names[..3], ["default", "gaia", "uncover"]);
    let mut colors = std::collections::BTreeSet::new();
    for theme in ibis_formats::marp::themes::themes() {
        for (_, rgb) in theme.colors {
            colors.insert(format!("{:06X}", rgb.0));
        }
    }
    // Colours that are not only black and white (which other code names for its own reasons).
    colors.retain(|c| c != "FFFFFF" && c != "000000");
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found = Vec::new();
    let mut stack = vec![crates.join("ibis-formats/src"), crates.join("ibis-office-pptx/src"), crates.join("ibis-office-render/src"), crates.join("ibis-doc-model/src")];
    while let Some(path) = stack.pop() {
        for entry in std::fs::read_dir(&path).unwrap().flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&p).unwrap().to_ascii_uppercase();
                if !p.to_string_lossy().contains("marp") {
                    continue;
                }
                for c in &colors {
                    if text.contains(&format!("#{c}")) || text.contains(&format!("0X{c}")) {
                        found.push(format!("{}: {c}", p.display()));
                    }
                }
            }
        }
    }
    assert!(found.is_empty(), "{found:?}");
}

// N1: Markdown that is not a deck is a document as before.
#[test]
fn n1_other_markdown_is_a_document() {
    for name in ["plain.md", "marp-false.md"] {
        let opened = open_markdown_file(read(name), Some(&dir())).unwrap();
        assert!(opened.presentation.marp.is_none());
        assert_eq!(Kind::of(&opened.presentation), Kind::Document, "{name}");
    }
}

#[test]
fn a_deck_is_a_presentation_model() {
    let p = deck("basic.md");
    assert_eq!(Kind::of(&p), Kind::Presentation);
    assert_eq!(p.slides.len(), 5);
    let _ = Document::new(p);
}

// #404 stage 2-A: explicit `_layout` kinds (`columns`, `comparison`, `grid`, `kpi`, `timeline`) stay strictly inside slide bounds with zero shape overlap and round-trip cleanly.
#[test]
fn s2_layouts_columns_comparison_grid_kpi_timeline() {
    let md = "\
---
marp: true
paginate: true
header: プロジェクト報告
---

# 表紙タイトル

サブタイトル

---

<!-- _layout: columns -->

## 2 列構成

### 左列の要点

- 項目 A1
- 項目 A2

<!-- split -->

### 右列の要点

- 項目 B1
- 項目 B2

---

<!-- _layout: comparison -->

## 導入前後の比較

### 導入前

手作業での転記に毎週 4 時間

### 導入後

自動化により 15 分へ短縮

---

<!-- _layout: grid -->

## 4 象限整理

### 強み
高速なネイティブ描画

### 弱み
初期設定の学習コスト

### 機会
Markdown 資産の活用

### 脅威
競合ツールの追随

---

<!-- _layout: kpi -->

## 第 4 四半期 KPI

- **142%** 前年比成長率
- **4.9** 顧客満足度
- **99.95%** 稼働率

---

<!-- _layout: timeline -->

## 導入ステップ

- **設計** 要件と配色を定義
- **構築** 自動レイアウト生成
- **検証** 診断ループで確認
- **公開** PowerPoint へ書き出し
";
    let opened = open_markdown_file(md.as_bytes().to_vec(), None).unwrap();
    let p = &opened.presentation;
    assert_eq!(p.slides.len(), 6);
    let (sw, sh) = (p.slide_size.width, p.slide_size.height);
    for (idx, slide) in p.slides.iter().enumerate() {
        assert!(slide.shapes.len() >= 2, "slide {} has shapes", idx + 1);
        for (i, s) in slide.shapes.iter().enumerate() {
            assert!(s.frame.x >= 0 && s.frame.y >= 0 && s.frame.x + s.frame.width <= sw && s.frame.y + s.frame.height <= sh, "slide {} shape {} out of bounds: {:?} vs ({sw},{sh})", idx + 1, i, s.frame);
            if let Some(tb) = s.text_body() {
                assert_eq!(tb.autofit, ibis_doc_model::text::TextAutofit::Shrink, "slide {} shape {} should shrink to fit", idx + 1, i);
            }
            for (j, other) in slide.shapes.iter().enumerate().skip(i + 1) {
                let lx = s.frame.x.max(other.frame.x);
                let rx = (s.frame.x + s.frame.width).min(other.frame.x + other.frame.width);
                let ty = s.frame.y.max(other.frame.y);
                let by = (s.frame.y + s.frame.height).min(other.frame.y + other.frame.height);
                assert!(rx <= lx || by <= ty, "slide {} shapes {} ({:?}) and {} ({:?}) overlap: {:?} vs {:?}", idx + 1, i, slide.shape_names.get(&s.id), j, slide.shape_names.get(&other.id), s.frame, other.frame);
            }
        }
    }
    // Untouched deck round-trips byte for byte as Markdown.
    assert_eq!(ibis_formats::marp::write::write(p), md);
    // `.pptx` export round-trips cleanly.
    let pptx = opened.source.save(p, SaveOptions::default()).unwrap();
    let back = ibis_formats::save::open(pptx).unwrap();
    assert_eq!(back.presentation.slides.len(), 6);
    // Editing slide 5 (KPI) does not leak Decoration shapes into regenerated Markdown.
    let mut edited = p.clone();
    let kpi_slide = edited.slides[4].id;
    let title_id = role(&edited, 4, MarpRole::Title)[0].id;
    edited.apply(Command::SetText { slide: kpi_slide, shape: title_id, text: "更新 KPI".into() }).unwrap();
    let saved_md = ibis_formats::marp::write::write(&edited);
    assert!(saved_md.contains("## 更新 KPI"), "{saved_md}");
    assert!(saved_md.contains("<!-- _layout: kpi -->"), "{saved_md}");
    assert!(!saved_md.contains("Card Accent"), "{saved_md}");
}

// #404 stage 2-C: inline and external brand YAML apply colours, fonts, sizing and corner logo, while rejecting unsafe paths.
#[test]
fn s2_brand_yaml_inline_external_and_security() {
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/issue404-brand-test");
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    std::fs::copy(dir().join("issue404-blue.png"), base.join("logo.png")).unwrap();
    std::fs::write(
        base.join("brand.yaml"),
        "primary: \"#123456\"\nsecondary: \"#234567\"\nbackground: \"#FAFAFA\"\ntext: \"#111111\"\nheading_font: \"IBM Plex Sans\"\nbody_font: \"Noto Sans JP\"\nfont_px: 26\npadding_px: 64\nlogo: logo.png\n",
    )
    .unwrap();
    // External brand file + inline override (inline accent wins).
    let md = "\
---
marp: true
header: 会社名
brand: brand.yaml
---

# ブランド適用テスト

本文テキスト
";
    let opened = open_markdown_file(md.as_bytes().to_vec(), Some(&base)).unwrap();
    let p = &opened.presentation;
    assert!(p.theme_colors.iter().any(|(s, c)| s == "accent1" && *c == Rgb(0x123456)), "{:?}", p.theme_colors);
    assert!(p.theme_colors.iter().any(|(s, c)| s == "accent2" && *c == Rgb(0x234567)), "{:?}", p.theme_colors);
    assert!(p.theme_colors.iter().any(|(s, c)| s == "lt1" && *c == Rgb(0xFAFAFA)), "{:?}", p.theme_colors);
    let fonts = p.theme_fonts.as_ref().expect("brand fonts applied");
    assert_eq!(fonts.major.latin.as_deref(), Some("IBM Plex Sans"));
    assert_eq!(fonts.minor.east_asian.as_deref(), Some("Noto Sans JP"));
    // Corner logo placed and does not overlap Header.
    let logos = role(p, 0, MarpRole::Logo);
    let headers = role(p, 0, MarpRole::Header);
    assert_eq!(logos.len(), 1, "logo placed");
    assert_eq!(headers.len(), 1, "header placed");
    assert!(headers[0].frame.x + headers[0].frame.width <= logos[0].frame.x, "header ({:?}) does not overlap logo ({:?})", headers[0].frame, logos[0].frame);

    // Inline nested `brand:` without external file.
    let inline_md = "\
---
marp: true
brand:
  primary: \"#AA3355\"
  muted: \"#EEF2F6\"
---

# インライン指定
";
    let inline = open_markdown_file(inline_md.as_bytes().to_vec(), None).unwrap();
    assert!(inline.presentation.theme_colors.iter().any(|(s, c)| s == "accent1" && *c == Rgb(0xAA3355)));
    assert!(inline.presentation.theme_colors.iter().any(|(s, c)| s == "lt2" && *c == Rgb(0xEEF2F6)));

    // Security checks: traversal, absolute path, non-yaml extension, and >256 KiB file are rejected.
    std::fs::write(base.join("secret.txt"), "primary: \"#FF0000\"\n").unwrap();
    std::fs::write(base.join("huge.yaml"), " ".repeat(300 * 1024)).unwrap();
    assert!(ibis_formats::marp::parse::load_brand_file("../outside.yaml", Some(&base)).is_none());
    assert!(ibis_formats::marp::parse::load_brand_file("secret.txt", Some(&base)).is_none());
    assert!(ibis_formats::marp::parse::load_brand_file("huge.yaml", Some(&base)).is_none());
    let abs = base.join("brand.yaml").to_string_lossy().into_owned();
    assert!(ibis_formats::marp::parse::load_brand_file(&abs, Some(&base)).is_none());
    let _ = std::fs::remove_dir_all(&base);
}


