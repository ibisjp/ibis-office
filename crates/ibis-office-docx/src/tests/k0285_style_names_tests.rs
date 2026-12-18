// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0285 (the user, 12-18): the style list of the main toolbar showed Word's built-in character styles (Strong, Emphasis, Book Title...) by their English names in Japanese.
//! The rule: every built-in style of Word's gallery (`w:qFormat`, in both catalogs: the Japanese template's, the English one's) is shown by a word of the screen's language
//! in all 20 languages (`style_display_name` never gives the English name back, but where the language's own table has that very word).

use ibis_doc_model::{FlowStyles, StyleKind};

use crate::shell::i18n::{self, Language};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("docx::k0285_builtin_gallery_styles_have_names_in_every_language", k0285_builtin_gallery_styles_have_names_in_every_language)]
}

/// The gallery's built-in styles (paragraph and character) of an empty document of each template: the English one (Normal `Normal`) and the Japanese one (Normal `a`).
fn gallery_names() -> Vec<String> {
    let japanese = FlowStyles { default_paragraph: Some("a".into()), ..FlowStyles::default() };
    let english = FlowStyles { default_paragraph: Some("Normal".into()), ..FlowStyles::default() };
    let mut names: Vec<String> = [&japanese, &english]
        .into_iter()
        .flat_map(|styles| [StyleKind::Paragraph, StyleKind::Character].into_iter().flat_map(move |kind| ibis_formats::builtin_styles::gallery_missing(styles, kind, &[])))
        .map(|b| b.style.name.clone())
        .collect();
    names.sort();
    names.dedup();
    names
}

fn k0285_builtin_gallery_styles_have_names_in_every_language() {
    let names = gallery_names();
    for wanted in ["Strong", "Emphasis", "Subtle Emphasis", "Intense Emphasis", "Subtle Reference", "Intense Reference", "Book Title"] {
        assert!(names.iter().any(|n| n == wanted), "K0285: the gallery has {wanted} ({names:?})");
    }
    // A name is shown by a word of the language's table when the case it is written in does not matter (Word's names are matched in any case); a name without a word comes back as it was
    // written. So a style whose word happens to be its English name (Normal in French) is told apart from one given back untranslated. (Every key is in all 20 tables: lint-i18n.)
    let mut left: Vec<String> = Vec::new();
    for language in Language::ALL {
        i18n::show(language);
        for name in &names {
            let shown = super::toolbar::style_display_name(name);
            if shown != super::toolbar::style_display_name(&name.to_uppercase()) || (language == Language::Japanese && shown == *name) {
                left.push(format!("{}: {name} -> {shown}", language.code()));
            }
        }
    }
    i18n::show(Language::Japanese);
    assert!(left.is_empty(), "K0285: built-in gallery styles shown by their English names: {left:?}");
    // The Japanese words are those of Word's own Japanese UI (this PC's Word 16.0.20625, Styles(wdStyle...).NameLocal).
    for (name, japanese) in [("Strong", "強調太字"), ("Emphasis", "強調斜体"), ("Subtle Emphasis", "斜体"), ("Intense Emphasis", "強調斜体 2"), ("Subtle Reference", "参照"), ("Intense Reference", "参照 2"), ("Book Title", "書名")] {
        assert_eq!(super::toolbar::style_display_name(name), japanese, "K0285: {name} in Japanese");
    }
}
