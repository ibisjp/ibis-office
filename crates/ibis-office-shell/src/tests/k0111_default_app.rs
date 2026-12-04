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
    let manifest = std::fs::read_to_string(root().join("apps/android/AndroidManifest.xml")).unwrap();
    let package = manifest.split("package=\"").nth(1).unwrap().split('"').next().unwrap();
    assert_eq!(ANDROID_PACKAGE, package);
}

/// T6 (R2, R3): the Mac page's rows are the document types `bundle-macos.sh` declares, and no more.
#[test]
fn k0111_mac_formats_are_the_declared_document_types() {
    let plist = std::fs::read_to_string(root().join("scripts/bundle-macos.sh")).unwrap();
    for (key, _, utis) in mac_formats() {
        assert!(!utis.is_empty(), "{key}");
        for uti in *utis {
            assert!(plist.contains(&format!("<string>{uti}</string>")), "{key}: {uti} is not declared");
        }
    }
    let keys: Vec<_> = mac_formats().iter().map(|(k, _, _)| *k).collect();
    for left_out in ["settings.assoc.pdf", "settings.assoc.rtf", "settings.assoc.markdown", "settings.assoc.text"] {
        assert!(!keys.contains(&left_out));
    }
}

/// T7 (R1): the category is offered on Windows, Mac and Android, not on Linux, iOS and the web.
#[test]
fn k0111_category_is_offered_on_windows_mac_and_android_only() {
    use Platform::*;
    for (p, offered) in [(Windows, true), (Mac, true), (Android, true), (Linux, false), (Ios, false), (Web, false)] {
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
