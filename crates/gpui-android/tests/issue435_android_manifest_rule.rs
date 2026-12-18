// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Static rule tests for GitHub issue #435 Stage 1a (T01: AndroidManifest.xml tablet/Chromebook
//! declarations, permission minimality, and Rust <-> IbisActivity.java JNI method parity).

use std::path::PathBuf;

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
    let manifest_path = repo_root().join("apps/android/AndroidManifest.xml");
    let xml = std::fs::read_to_string(&manifest_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", manifest_path.display()));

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
    let java = std::fs::read_to_string(
        root.join("apps/android/src/jp/ne/ibis/ibisOffice/IbisActivity.java"),
    )
    .expect("read IbisActivity.java");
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
