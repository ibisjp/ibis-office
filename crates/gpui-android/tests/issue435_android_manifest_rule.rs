// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Static rule tests for GitHub issue #435 Stage 1a (T01: AndroidManifest.xml tablet/Chromebook
//! declarations, permission minimality, and Rust <-> IbisActivity.java JNI method parity).

use std::path::PathBuf;

// The app projects (`apps/`) are not in the public tree: the shared helper skips there (this crate does not depend on ibis-doc-model).
#[allow(dead_code)]
#[path = "../../ibis-doc-model/src/test_fixture.rs"]
mod test_fixture;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates/")
        .parent()
        .expect("repo root")
        .to_path_buf()
}

/// T01 (R01, R02, R03): `apps/android/AndroidManifest.xml` declares `smallestScreenSize`,
/// `resizeableActivity="true"`, optional touchscreen feature, and only `INTERNET` permission.
#[test]
fn t01_android_manifest_tablet_and_chromebook_declarations() {
    let Some(xml) = test_fixture::app_text("apps/android/AndroidManifest.xml") else {
        return;
    };

    // R01: `configChanges` must include `smallestScreenSize` (as a distinct pipe-delimited token).
    let cfg_attr = xml
        .split("android:configChanges=\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .expect("AndroidManifest.xml must declare android:configChanges");
    let tokens: Vec<&str> = cfg_attr.split('|').collect();
    for required in [
        "orientation",
        "screenSize",
        "smallestScreenSize",
        "screenLayout",
        "keyboardHidden",
        "density",
        "keyboard",
        "navigation",
        "uiMode",
    ] {
        assert!(
            tokens.contains(&required),
            "android:configChanges must include `{required}`, got `{cfg_attr}`"
        );
    }

    // R02 / D7: resizeableActivity="true", extractNativeLibs="false" (16 KB mmap), and optional touchscreen.
    assert!(
        xml.contains("android:resizeableActivity=\"true\""),
        "AndroidManifest.xml must declare android:resizeableActivity=\"true\""
    );
    assert!(
        xml.contains("android:extractNativeLibs=\"false\""),
        "AndroidManifest.xml must declare android:extractNativeLibs=\"false\" for 16 KB page alignment"
    );
    assert!(
        xml.contains("<uses-feature")
            && xml.contains("android:name=\"android.hardware.touchscreen\"")
            && xml.contains("android:required=\"false\""),
        "AndroidManifest.xml must declare android.hardware.touchscreen with android:required=\"false\""
    );

    // R03: `<uses-permission>` stays minimal (`INTERNET` only — no storage/media permissions).
    let permissions: Vec<&str> = xml
        .split("<uses-permission")
        .skip(1)
        .map(|chunk| {
            chunk
                .split("android:name=\"")
                .nth(1)
                .and_then(|r| r.split('"').next())
                .expect("<uses-permission> missing android:name")
        })
        .collect();
    assert_eq!(
        permissions,
        vec!["android.permission.INTERNET"],
        "AndroidManifest.xml must request only INTERNET permission"
    );

    // Generated MIME block markers remain intact for both ACTION_VIEW and ACTION_SEND (D5 / R03).
    assert!(xml.contains("begin generated: ibis-document-types android ("));
    assert!(xml.contains("end generated -->"));
    let send_block = xml
        .split("begin generated: ibis-document-types android-send")
        .nth(1)
        .and_then(|rest| rest.split("end generated android-send").next())
        .expect("AndroidManifest.xml must have generated ACTION_SEND MIME block");
    for mime in [
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "application/pdf",
        "application/vnd.fujixerox.docuworks",
    ] {
        assert!(
            send_block.contains(&format!("android:mimeType=\"{mime}\"")),
            "ACTION_SEND generated block missing `{mime}`"
        );
    }
    assert!(
        !send_block.contains("application/octet-stream"),
        "ACTION_SEND must not advertise generic application/octet-stream"
    );
}

/// Parity guard between `jni_bridge.rs` and `IbisActivity.java` for Stage 1a JNI methods.
#[test]
fn t01_jni_bridge_and_ibis_activity_stage1a_parity() {
    let root = repo_root();
    let Some(java) =
        test_fixture::app_text("apps/android/src/jp/ne/ibis/ibisOffice/IbisActivity.java")
    else {
        return;
    };
    let rust = std::fs::read_to_string(root.join("crates/gpui-android/src/jni_bridge.rs"))
        .expect("read jni_bridge.rs");

    for symbol in [
        "nativeOnMultiWindowChanged",
        "nativeOnDensityChanged",
        "setPointerIcon",
        "setWindowTitle",
    ] {
        assert!(java.contains(symbol), "IbisActivity.java missing `{symbol}`");
        assert!(rust.contains(symbol), "jni_bridge.rs missing `{symbol}`");
    }
    assert!(
        java.contains("hasHardwareKeyboard"),
        "IbisActivity.java must detect physical keyboards"
    );
    assert!(
        java.contains("onMultiWindowModeChanged"),
        "IbisActivity.java must track multi-window transitions"
    );
    assert!(
        !java.contains("\"application/vnd.fujixerox.docuworks\".equals(intent.getType())"),
        "IbisActivity.java must not restrict ACTION_SEND to DocuWorks only (D5)"
    );
}

/// The file that opens the sealed API keys stays on the device: both kinds of backup rules (Android 12 and later, and before) leave it out, under the
/// folder the activity gives as the settings' (`files/config`) and the name `key_seal.rs` writes. The rest of the settings is backed up as the system does.
#[test]
fn android_backup_leaves_out_the_file_of_the_key_seal() {
    let Some(manifest) = test_fixture::app_text("apps/android/AndroidManifest.xml") else {
        return;
    };
    assert!(manifest.contains("android:fullBackupContent=\"@xml/backup_rules\""), "Android 11 and before");
    assert!(manifest.contains("android:dataExtractionRules=\"@xml/data_extraction_rules\""), "Android 12 and later");
    assert!(!manifest.contains("android:allowBackup=\"false\""), "the settings are still backed up");

    let seal = std::fs::read_to_string(repo_root().join("crates/ibis-office-shell/src/ai/key_seal.rs")).expect("key_seal.rs");
    let name = seal.split("const FILE: &str = \"").nth(1).and_then(|r| r.split('"').next()).expect("the seal file's name");
    let java = test_fixture::app_text("apps/android/src/jp/ne/ibis/ibisOffice/IbisActivity.java").expect("IbisActivity.java");
    let folder = java.split("File configDir = new File(filesDir, \"").nth(1).and_then(|r| r.split('"').next()).expect("the settings' folder");
    let exclude = format!("<exclude domain=\"file\" path=\"{folder}/{name}\" />");

    for (file, sections) in [("backup_rules", vec!["full-backup-content"]), ("data_extraction_rules", vec!["cloud-backup", "device-transfer"])] {
        let xml = test_fixture::app_text(&format!("apps/android/res/xml/{file}.xml")).unwrap_or_else(|| panic!("{file}.xml"));
        for section in &sections {
            let body = xml.split(&format!("<{section}>")).nth(1).and_then(|r| r.split(&format!("</{section}>")).next()).unwrap_or_else(|| panic!("{file}: <{section}>"));
            assert!(body.contains(&exclude), "{file} <{section}>: {exclude}");
        }
        assert_eq!(xml.matches("<exclude ").count(), sections.len(), "{file}: nothing else is left out");
        assert!(!xml.contains("<include "), "{file}: an include would leave out all the rest");
    }
}
