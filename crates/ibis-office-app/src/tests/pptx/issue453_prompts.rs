// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #453 (design: `tasks/doc/test-design/issue-453.md`): the prompt an empty placeholder shows on a slide is in the UI's language, in all 20 languages and
//! for every type of placeholder; a prompt the file itself has (`p:ph/@hasCustomPrompt`) is the document's text and stays as it is; no prompt gets into the file or the PDF.
//!
//! The deck is made here: a layout and a slide for each type, each prompt in a size of its own. The lines laid out once are kept, and
//! `drawn_texts` sees only new ones: `draw` has them all laid out again.
use ibis_formats::Kind;
use ibis_ooxml::{Package, SaveOptions};

use super::Scenario;
use crate::shell::i18n::{self, Language, LanguageSetting};
use crate::shell::scenario::{drawn_texts, forget_drawn_texts};

const TITLE: &str = "pptx.misc.click-add-title";
const SUBTITLE: &str = "pptx.misc.click-add-subtitle";
const TEXT: &str = "pptx.misc.click-add-text";

/// Every type of `ST_PlaceholderType` a slide can have, and no type at all; the id of the words it shows (none: those PowerPoint gives an icon or nothing).
const TYPES: [(Option<&str>, Option<&str>); 16] = [
    (Some("title"), Some(TITLE)),
    (Some("ctrTitle"), Some(TITLE)),
    (Some("subTitle"), Some(SUBTITLE)),
    (Some("body"), Some(TEXT)),
    (Some("obj"), Some(TEXT)),
    (None, Some(TEXT)),
    (Some("pic"), None),
    (Some("chart"), None),
    (Some("tbl"), None),
    (Some("dgm"), None),
    (Some("media"), None),
    (Some("clipArt"), None),
    (Some("dt"), None),
    (Some("ftr"), None),
    (Some("sldNum"), None),
    (Some("hdr"), None),
];

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("pptx::issue453_t01_every_type_in_every_language", t01_every_type as fn()),
        ("pptx::issue453_t02_a_new_presentation_and_a_change_of_language", t02_new_and_change as fn()),
        ("pptx::issue453_t03_the_files_own_prompt_stays_as_it_is", t03_own_prompt as fn()),
        ("pptx::issue453_t04_no_prompt_in_the_file_or_the_pdf", t04_not_saved as fn()),
        ("pptx::issue453_t05_typing_hides_the_prompt_and_undo_brings_it_back", t05_typing as fn()),
    ]
}

fn placeholder(n: usize, kind: Option<&str>, custom: Option<&str>) -> String {
    let ty = kind.map(|k| format!(r#" type="{k}""#)).unwrap_or_default();
    let own = if custom.is_some() { r#" hasCustomPrompt="1""# } else { "" };
    let size = 1600 + 100 * n;
    let run = custom.map(|t| format!("<a:r><a:t>{t}</a:t></a:r>")).unwrap_or_default();
    format!(
        concat!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Box"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph{} idx="11"{}/></p:nvPr></p:nvSpPr>"#,
            r#"<p:spPr><a:xfrm><a:off x="600000" y="1000000"/><a:ext cx="10800000" cy="1500000"/></a:xfrm></p:spPr>"#,
            r#"<p:txBody><a:bodyPr/><a:lstStyle><a:lvl1pPr><a:defRPr sz="{}"/></a:lvl1pPr></a:lstStyle><a:p>{}<a:endParaRPr/></a:p></p:txBody></p:sp>"#
        ),
        ty, own, size, run
    )
}

/// The part with `shapes` as its only shapes.
fn with_shapes(xml: &str, shapes: &str) -> String {
    let from = xml.find("<p:sp>").expect("a shape");
    let to = xml.rfind("</p:sp>").expect("a shape") + "</p:sp>".len();
    format!("{}{}{}", &xml[..from], shapes, &xml[to..])
}

/// A presentation of one slide, its layout and itself with one empty placeholder of `kind` (`custom`: the layout's own prompt).
fn deck(n: usize, kind: Option<&str>, custom: Option<&str>) -> Vec<u8> {
    let mut package = Package::open(ibis_formats::blank_file(Kind::Presentation).expect("a blank file")).expect("a package");
    for (part, shapes) in [("ppt/slideLayouts/slideLayout1.xml", placeholder(n, kind, custom)), ("ppt/slides/slide1.xml", placeholder(n, kind, None))] {
        let xml = String::from_utf8(package.read(part).expect(part)).expect("UTF-8");
        package.set_bytes(part, with_shapes(&xml, &shapes).into_bytes());
    }
    package.save(SaveOptions::default()).expect("saved")
}

fn open(bytes: &[u8], name: &str) -> Scenario {
    let dir = crate::test_support::private_dir(&format!("issue453_{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a folder");
    let path = dir.join("deck.pptx");
    std::fs::write(&path, bytes).expect("the deck");
    Scenario::open(path.to_str().expect("a path"))
}

/// The languages shown in a settings folder of the test's own.
fn in_language(s: &mut Scenario, language: Language) {
    s.update(move |_, _, cx| crate::shell::settings_dialog::choose_language(LanguageSetting::Fixed(language), cx));
    assert_eq!(i18n::language(), language);
    s.settle();
}

/// What the window shows now: drawn with every line laid out again (the lines shaped once are kept for the whole process, `shape_line_cached`, and are not recorded again).
fn draw(s: &mut Scenario) -> Vec<String> {
    s.settle();
    ibis_office_render::shape_view::text_system_replaced();
    forget_drawn_texts();
    s.draw_once();
    s.picture();
    drawn_texts()
}

/// The prompts (of any language) among what the window shows.
fn prompts_drawn(s: &mut Scenario) -> Vec<String> {
    let drawn = draw(s);
    let now = i18n::language();
    let mut found = Vec::new();
    for language in Language::ALL {
        i18n::show(language);
        for id in [TITLE, SUBTITLE, TEXT] {
            let words = i18n::text(id).to_string();
            if drawn.iter().any(|t| *t == words) {
                found.push(words);
            }
        }
    }
    i18n::show(now);
    found.sort();
    found.dedup();
    found
}

/// T1: for every type and every language, an empty placeholder shows the prompt of its type in that language and no other language's.
fn t01_every_type() {
    let _dir = super::k0129_languages::settings_folder("issue453-t1");
    let mut wrong = Vec::new();
    for (n, (kind, id)) in TYPES.into_iter().enumerate() {
        let mut s = open(&deck(n, kind, None), "t1");
        for language in Language::ALL {
            in_language(&mut s, language);
            let want: Vec<String> = id.map(|id| i18n::text(id).to_string()).into_iter().collect();
            let got = prompts_drawn(&mut s);
            if got != want {
                wrong.push(format!("{} {}: {got:?}, not {want:?}", language.code(), kind.unwrap_or("(no type)")));
            }
        }
    }
    super::k0129_languages::end_settings();
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// T2: a new presentation made in a language, and the language changed while it is open (both ways).
fn t02_new_and_change() {
    let _dir = super::k0129_languages::settings_folder("issue453-t2");
    // The file 新規作成 opens (`ibis_formats::blank` has no placeholder).
    let mut s = open(&ibis_formats::blank_file_for_locale(Kind::Presentation, Language::Polish.code()).expect("a new file"), "t2");
    for language in [Language::Polish, Language::English, Language::Arabic, Language::Hebrew, Language::Japanese, Language::German] {
        in_language(&mut s, language);
        let mut want = vec![i18n::text(TITLE).to_string(), i18n::text(SUBTITLE).to_string()];
        want.sort();
        assert_eq!(prompts_drawn(&mut s), want, "{}", language.code());
        s.screenshot(&format!("new-{}", language.code()));
    }
    super::k0129_languages::end_settings();
}

/// T3: the prompt a layout has of its own is the document's text: the same in every language, also when its words are those of our own table.
fn t03_own_prompt() {
    let _dir = super::k0129_languages::settings_folder("issue453-t3");
    for (n, own) in ["Product name goes here", "クリックしてタイトルを入力"].into_iter().enumerate() {
        let mut s = open(&deck(n, Some("title"), Some(own)), "t3");
        for language in [Language::English, Language::Polish, Language::Japanese] {
            in_language(&mut s, language);
            let drawn = draw(&mut s);
            assert!(drawn.iter().any(|t| t == own), "{}: {own:?} is not shown", language.code());
            if language != Language::Japanese {
                assert!(!drawn.iter().any(|t| *t == i18n::text(TITLE).as_ref()), "{}: our own words in place of the file's", language.code());
            }
        }
    }
    super::k0129_languages::end_settings();
}

/// T4: no prompt, of any language, is in a part of the saved file nor on the page of the PDF.
fn t04_not_saved() {
    let _dir = super::k0129_languages::settings_folder("issue453-t4");
    for language in [Language::Japanese, Language::English, Language::Polish] {
        let mut s = open(&deck(0, Some("title"), None), "t4");
        in_language(&mut s, language);
        s.double_click_shape(0);
        s.key("escape");
        let path = s.save_as(&format!("issue453-{}.pptx", language.code()));
        let package = Package::open(std::fs::read(&path).expect("the saved file")).expect("a package");
        let parts: Vec<String> = package.names().map(str::to_string).collect();
        let words: Vec<String> = Language::ALL
            .into_iter()
            .flat_map(|l| {
                i18n::show(l);
                [TITLE, SUBTITLE, TEXT].map(|id| i18n::text(id).to_string())
            })
            .collect();
        i18n::show(language);
        for part in parts.iter().filter(|p| p.ends_with(".xml")) {
            let xml = String::from_utf8_lossy(&package.read(part).expect("a part")).into_owned();
            for w in &words {
                assert!(!xml.contains(w.as_str()), "{}: {w:?} in {part}", language.code());
            }
        }
        // The PDF draws no letter for the empty slide: it needs no font.
        let saved = s.reopen();
        let pdf = super::k0265_master_bg_alpha::export_slide1_pdf_bytes_pres(saved, &format!("issue453-{}", language.code()));
        let mut container = ibis_office_pdf::ibis_pdf::PdfContainer::from_bytes(pdf).expect("the PDF read");
        let page = ibis_office_pdf::ibis_pdf::interpret::interpret_page_scene(&mut container, 0).expect("the page");
        let letters: String = page.text_index.chars.iter().map(|c| c.ch).collect();
        assert_eq!(letters.trim(), "", "{}: the PDF shows {letters:?}", language.code());
    }
    super::k0129_languages::end_settings();
}

/// T5: the prompt is not there while the placeholder is typed into nor when it has text; undone, it is back, in the language of now.
fn t05_typing() {
    let _dir = super::k0129_languages::settings_folder("issue453-t5");
    let mut s = open(&deck(0, Some("title"), None), "t5");
    in_language(&mut s, Language::English);
    let title = i18n::text(TITLE).to_string();
    s.double_click_shape(0);
    s.type_text("Typed words");
    s.key("escape");
    assert_eq!(prompts_drawn(&mut s), Vec::<String>::new(), "no prompt beside the text typed");
    assert_eq!(s.with(|e, _| e.slide().shapes[0].text_body().map(|b| b.text())).as_deref(), Some("Typed words"));
    for _ in 0..12 {
        if s.with(|e, _| e.slide().shapes[0].text_body().is_none_or(|b| b.is_empty())) {
            break;
        }
        s.key("secondary-z");
    }
    s.key("escape");
    assert_eq!(prompts_drawn(&mut s), vec![title], "the prompt is back");
    super::k0129_languages::end_settings();
}
