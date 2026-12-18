// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0215 T34 ("1 Spalten" in German): a text with a number of things is a counted key (`key#one`, `key#other`, ...), its form chosen by the CLDR plural rule of the language
//! (`i18n::plural_category`). The rules for whole numbers, and every counted key of every table having the forms its language uses (no more, no less).
use ibis_office_base::i18n::{Language, plural_categories, plural_category};
use std::collections::{BTreeMap, BTreeSet};

#[test]
fn the_cldr_categories_of_whole_numbers() {
    use Language::*;
    let cases: &[(Language, &[(u64, &str)])] = &[
        (English, &[(0, "other"), (1, "one"), (2, "other"), (21, "other")]),
        (German, &[(1, "one"), (2, "other"), (20, "other")]),
        (French, &[(0, "one"), (1, "one"), (2, "other")]),
        (Portuguese, &[(0, "one"), (1, "one"), (2, "other")]),
        (Hindi, &[(0, "one"), (1, "one"), (2, "other")]),
        (Hebrew, &[(1, "one"), (2, "two"), (3, "other"), (20, "other")]),
        (
            Polish,
            &[
                (0, "many"), (1, "one"), (2, "few"), (3, "few"), (4, "few"), (5, "many"),
                (11, "many"), (12, "many"), (13, "many"), (14, "many"), (15, "many"),
                (20, "many"), (21, "many"), (22, "few"), (23, "few"), (24, "few"), (25, "many"),
                (100, "many"), (101, "many"), (102, "few"), (111, "many"), (112, "many"),
                (121, "many"), (122, "few"), (1001, "many"),
            ],
        ),
        (Russian, &[(1, "one"), (2, "few"), (4, "few"), (5, "many"), (11, "many"), (12, "many"), (14, "many"), (21, "one"), (22, "few"), (25, "many"), (111, "many"), (101, "one")]),
        (Arabic, &[(0, "zero"), (1, "one"), (2, "two"), (3, "few"), (10, "few"), (11, "many"), (99, "many"), (100, "other"), (102, "other"), (103, "few"), (111, "many")]),
        (Japanese, &[(0, "other"), (1, "other"), (2, "other")]),
        (Korean, &[(1, "other")]),
        (Turkish, &[(1, "one"), (2, "other")]),
    ];
    for (language, numbers) in cases {
        for (n, want) in *numbers {
            assert_eq!(plural_category(*language, *n), *want, "{} {n}", language.code());
        }
    }
    // Each language's categories are those its whole numbers take.
    for language in Language::ALL {
        let taken: BTreeSet<&str> = (0..1000).map(|n| plural_category(language, n)).collect();
        let listed: BTreeSet<&str> = plural_categories(language).iter().copied().collect();
        assert_eq!(taken, listed, "{}", language.code());
    }
}

#[test]
fn every_counted_key_has_the_forms_of_its_language() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("i18n");
    let mut errors = Vec::new();
    let mut keys_seen = BTreeSet::new();
    for language in Language::ALL {
        let mut forms: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for entry in std::fs::read_dir(dir.join(language.code())).unwrap() {
            let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
            for line in text.lines().filter(|l| !l.starts_with('#')) {
                if let Some((key, _)) = line.split_once('\t')
                    && let Some((base, category)) = key.rsplit_once('#')
                    && ["zero", "one", "two", "few", "many", "other"].contains(&category)
                {
                    forms.entry(base.to_string()).or_default().insert(category.to_string());
                }
            }
        }
        let want: BTreeSet<String> = plural_categories(language).iter().map(|c| c.to_string()).collect();
        for (key, have) in &forms {
            keys_seen.insert(key.clone());
            if *have != want {
                errors.push(format!("{} {key}: {have:?}, the language's {want:?}", language.code()));
            }
        }
    }
    assert!(keys_seen.contains("docx.page-setup.columns-n"), "the columns are counted");
    for key in &keys_seen {
        for language in Language::ALL {
            let dir_has = std::fs::read_dir(dir.join(language.code())).unwrap().any(|e| std::fs::read_to_string(e.unwrap().path()).unwrap().lines().any(|l| l.starts_with(&format!("{key}#"))));
            if !dir_has {
                errors.push(format!("{} lacks {key}", language.code()));
            }
        }
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

/// The counted texts the number of things picks the form of (the follow-up of K0215 T34: the texts with a number and a noun after it moved to `plural`; the lint's
/// `counted-text` finds a new one that has not): one row, 2 rows, and in Russian 2 строки, 5 строк; a text of several counts is a container of counted pieces.
#[test]
fn the_counted_texts_take_the_form_of_their_number() {
    use ibis_office_base::i18n::lookup_in;
    use Language::*;
    let form = |language: Language, key: &str, n: u64| lookup_in(language, &format!("{key}#{}", plural_category(language, n))).unwrap_or_else(|| panic!("{} {key}", language.code())).replace("{n}", &n.to_string());
    assert_eq!(form(English, "count.rows", 1), "1 row");
    assert_eq!(form(English, "count.rows", 2), "2 rows");
    assert_eq!(form(Russian, "count.rows", 2), "2 строки");
    assert_eq!(form(Russian, "count.rows", 5), "5 строк");
    assert_eq!(form(Russian, "count.rows", 21), "21 строка");
    // #437 T05: Polish CLDR cardinal plural forms (`21` is `many`, NOT `one` like Russian).
    assert_eq!(form(Polish, "count.rows", 1), "1 wiersz");
    assert_eq!(form(Polish, "count.rows", 2), "2 wiersze");
    assert_eq!(form(Polish, "count.rows", 5), "5 wierszy");
    assert_eq!(form(Polish, "count.rows", 12), "12 wierszy");
    assert_eq!(form(Polish, "count.rows", 21), "21 wierszy");
    assert_eq!(form(Polish, "count.rows", 22), "22 wiersze");
    struct RestoreLang(Language);
    impl Drop for RestoreLang {
        fn drop(&mut self) {
            ibis_office_base::i18n::show(self.0);
        }
    }
    let _restore = RestoreLang(ibis_office_base::i18n::language());
    ibis_office_base::i18n::show(Polish);
    let none_rows = ibis_office_base::i18n::plural("count.rows", None, &[]);
    assert!(!none_rows.trim().is_empty() && none_rows != "count.rows", "Polish plural(None) falls back safely: {none_rows:?}");
    drop(_restore);
    assert_eq!(form(English, "xlsx.names.toast.copied", 1), "Copied 1 name");
    assert_eq!(form(English, "_xlsx.find-matches-count", 1), "1 cell found");
    assert_eq!(form(English, "_xlsx.find-matches-count", 3), "3 cells found");
    assert_eq!(form(German, "pptx.grid-view.n-slides", 1), "1 Folie");
    assert_eq!(form(Japanese, "count.rows", 1), "1 行");
    // A container keeps no noun of its counts: they are the pieces'.
    assert_eq!(lookup_in(English, "query.status"), Some("{columns}, {rows}"));
}
