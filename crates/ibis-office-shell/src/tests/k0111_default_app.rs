// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0111 (拡張子の関連付けを Mac と Android の設定に出す): the unit tests of the design `tasks/doc/test-design/K0111.md` (T1 to T7, T18). The functions are in
//! `default_app.rs` (re-exported by `settings_associations`).

use crate::default_app::{default_settings_intent, mac_formats, available_on, Platform, ANDROID_PACKAGE};

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn tsv(lang: &str) -> String {
    std::fs::read_to_string(root().join(format!("crates/ibis-office-base/i18n/{lang}/shell.tsv"))).unwrap()
}

fn i18n_text(lang: &str, key: &str) -> String {
    tsv(lang).lines().find_map(|l| l.strip_prefix(key).and_then(|r| r.strip_prefix('\t'))).unwrap_or("").to_string()
}

/// T1 (R8, R9): API 31 and up (31, 32, 34, 36) with the real package: the "open by default" screen of the app.
#[test]
fn k0111_android_intent_api31_and_up_opens_the_open_by_default_screen() {
    for sdk in [31, 32, 34, 36] {
        let i = default_settings_intent(sdk, "jp.ne.ibis.ibisOffice").expect("an intent");
        assert_eq!(i.action, "android.settings.APP_OPEN_BY_DEFAULT_SETTINGS", "sdk {sdk}");
        assert_eq!(i.data_uri, "package:jp.ne.ibis.ibisOffice", "sdk {sdk}");
    }
}

/// T2 (R8): API 30 and below (21, 26, 29, 30): the app's details screen, the same `package:` URI.
#[test]
fn k0111_android_intent_api30_and_below_opens_the_app_details_screen() {
    for sdk in [21, 26, 29, 30] {
        let i = default_settings_intent(sdk, "jp.ne.ibis.ibisOffice").unwrap();
        assert_eq!(i.action, "android.settings.APPLICATION_DETAILS_SETTINGS", "sdk {sdk}");
        assert_eq!(i.data_uri, "package:jp.ne.ibis.ibisOffice", "sdk {sdk}");
    }
}

/// T3 (R8): the action changes exactly between 30 and 31, nowhere else.
#[test]
fn k0111_android_intent_switches_exactly_at_api31() {
    let a = |sdk| default_settings_intent(sdk, "jp.ne.ibis.ibisOffice").unwrap().action;
    assert_ne!(a(30), a(31));
    assert_eq!(a(31), a(32));
    assert_eq!(a(29), a(30));
}

/// T4 (R9): a package name that is none gives no intent; a good one with an underscore and a digit does.
#[test]
fn k0111_android_intent_refuses_a_bad_package_name() {
    for bad in ["", " ", "../x", "a b", "a;b", "a\nb"] {
        assert!(default_settings_intent(34, bad).is_none(), "{bad:?}");
    }
    assert!(default_settings_intent(34, "a.b_c1").is_some());
}

/// T5 (R9): the package the intent names is the manifest's `package`.
#[test]
fn k0111_android_package_constant_matches_the_manifest() {
    let Some(manifest) = ibis_doc_model::test_fixture::app_text("apps/android/AndroidManifest.xml") else { return };
    let package = manifest.split("package=\"").nth(1).unwrap().split('"').next().unwrap();
    assert_eq!(ANDROID_PACKAGE, package);
}

/// T6 (R2, R3): the Mac page's types are declared by the app (`ibis_formats::document_types::macos_fragment`, which `bundle-macos.sh` writes into Info.plist): an identifier is a
/// declared `<string>`, an extension (no dot) is one of a declared entry.
#[test]
fn k0111_mac_formats_are_the_declared_document_types() {
    let plist = ibis_formats::document_types::macos_fragment();
    for (key, _, utis) in mac_formats() {
        assert!(!utis.is_empty(), "{key}");
        for uti in *utis {
            assert!(plist.contains(&format!("<string>{uti}</string>")), "{key}: {uti} is not declared");
        }
    }
    let keys: Vec<_> = mac_formats().iter().map(|(k, _, _)| *k).collect();
    for left_out in ["settings.assoc.rtf", "settings.assoc.text"] {
        assert!(!keys.contains(&left_out), "{left_out}: converted, not declared");
    }
}

/// T1 (the vsdx report): every extension the app opens is in a row of the Mac table, by the type of its entry (the identifier, or the extension where there is none).
#[test]
fn mac_formats_cover_every_openable_extension() {
    let types: Vec<&str> = mac_formats().iter().flat_map(|(_, _, t)| t.iter().copied()).collect();
    for extension in ibis_formats::Kind::OPENABLE_EXTENSIONS {
        let group = ibis_formats::document_types::group_of(extension).unwrap_or_else(|| panic!("{extension} is in no group"));
        let entry = group.entries.iter().find(|e| e.extension == *extension).unwrap();
        let want = entry.uti.unwrap_or(entry.extension);
        assert!(types.contains(&want), "{extension}: no row has {want}");
    }
}

/// T2/T3 (table): vsdx has a row (by its extension), and the rows of docx, xlsx, csv, pptx, ofd, xps and xdw are there, first type as before.
#[test]
fn mac_formats_keep_the_old_rows_and_add_vsdx() {
    let find = |id: &str| mac_formats().iter().find(|(_, i, _)| *i == id).map(|(_, _, t)| *t).unwrap_or_else(|| panic!("{id}: no row"));
    assert_eq!(find("visio"), &["vsdx"]);
    assert_eq!(find("docx")[0], "org.openxmlformats.wordprocessingml.document");
    assert_eq!(find("xlsx")[0], "org.openxmlformats.spreadsheetml.sheet");
    assert_eq!(find("csv")[0], "public.comma-separated-values-text");
    assert_eq!(find("pptx")[0], "org.openxmlformats.presentationml.presentation");
    assert_eq!(find("ofd"), &["ofd"]);
    assert!(find("xps").contains(&"jp.ne.ibis.ibisOffice.xps"));
    assert!(find("xdw").contains(&"jp.ne.ibis.ibisOffice.xdw"));
    for p in ["docx", "xlsx", "csv", "pptx", "ofd", "xps", "xdw", "pdf", "markdown", "hangul", "ichitaro", "epub", "wordperfect", "oasys"] {
        assert!(mac_formats().iter().any(|(_, i, _)| *i == p), "{p}");
    }
}

/// T7 (R1) + K0114 / K0238 (RN11): the category is offered on Windows, Mac, Android, and Linux, not on iOS and the web.
#[test]
fn k0111_category_is_offered_on_windows_mac_and_android_only() {
    use Platform::*;
    for (p, offered) in [(Windows, true), (Mac, true), (Android, true), (Linux, true), (Ios, false), (Web, false)] {
        assert_eq!(available_on(p), offered, "{p:?}");
    }
}

/// T18 (R12): the new keys of the page are in both languages and not empty.
#[test]
fn k0111_i18n_keys_exist_in_both_languages() {
    for key in ["settings.assoc.mac-note", "settings.assoc.mac-set-default", "settings.assoc.mac-restore", "settings.assoc.mac-current", "settings.assoc.android-note", "settings.assoc.android-open"] {
        for lang in ["ja", "en"] {
            assert!(!i18n_text(lang, key).trim().is_empty(), "{lang}: {key}");
        }
    }
    assert!(i18n_text("ja", "settings.assoc.android-note").contains("既定になっている形式の解除はこの画面で"));
}

/// K0203: the table of 設定 > 拡張子の関連付け is the shared `DataTable`, one way of building it for the Windows, Linux and Mac pages (`associations_table`): no row of it is a
/// hand-built `h_flex` any more (the Mac's rows were, and their columns did not line up when a row had one button and another two).
#[test]
fn k0203_the_associations_table_is_the_shared_data_table() {
    let source = std::fs::read_to_string(root().join("crates/ibis-office-shell/src/settings_associations.rs")).unwrap();
    let code = &source[..source.find("#[cfg(test)]").unwrap_or(source.len())];
    assert_eq!(code.matches("DataTable::virtualized(").count(), 1, "one place builds the table, for every OS");
    assert!(code.matches("associations_table(").count() >= 3, "the Windows/Linux check table and the Mac page use it");
    // The old hand-built table: a heading row and the rows as `h_flex` with the columns' widths written in each.
    for old in ["let mut head = h_flex()", "let mut row = h_flex()", "all_row = h_flex()", "border_color(rgb(0xdddddd))", "border_color(rgb(0xeeeeee))", "w(px(190.))", "flex_wrap()"] {
        assert!(!code.contains(old), "a hand-built table is left: {old}");
    }
    // The headings come from the table's own heading row (`TABLE_HEADER_BG`), with the columns the design names: the format, who is the default now, the buttons.
    for key in ["settings.assoc.col-format", "settings.assoc.col-current", "settings.assoc.col-actions"] {
        assert!(code.contains(key), "{key}");
        for lang in ["ja", "en"] {
            assert!(!i18n_text(lang, key).trim().is_empty(), "{lang}: {key}");
        }
    }
}
