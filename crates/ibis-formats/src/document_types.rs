// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Re-exports the single authoritative document-types & extension table from
//! `ibis_doc_model::document_types` (K0185, K0189 D1-A) and verifies cross-platform
//! consistency across macOS, iOS, Linux, Windows, Android, Web, and MCP.

pub use ibis_doc_model::document_types::*;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Kind;

    fn root() -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    /// Every extension the app opens is declared, once; nothing is declared that the app does not open.
    #[test]
    fn dt1_every_openable_extension_is_in_exactly_one_group() {
        for ext in Kind::OPENABLE_EXTENSIONS {
            let n = GROUPS.iter().flat_map(|g| g.entries).filter(|entry| entry.extension == *ext).count();
            assert_eq!(n, 1, "{ext} is in {n} groups");
        }
        for group in GROUPS {
            for entry in group.entries {
                assert!(Kind::OPENABLE_EXTENSIONS.contains(&entry.extension), "{} is declared but not openable", entry.extension);
                assert!(Kind::from_extension(entry.extension).is_some(), "{}: Kind::from_extension does not know it", entry.extension);
            }
        }
    }

    /// What `from_extension` reads is what the file dialog offers (the one list).
    #[test]
    fn dt2_the_list_is_what_from_extension_knows() {
        for ext in Kind::OPENABLE_EXTENSIONS {
            assert!(Kind::from_extension(ext).is_some(), "{ext}");
        }
        for ext in ["odt", "ott", "md", "markdown", "xbd", "hwp", "hwpx", "epub", "wpd", "wp6", "jtd", "oas", "oa2", "vsdx", "ofd"] {
            assert!(Kind::OPENABLE_EXTENSIONS.contains(&ext), "{ext}");
        }
    }

    /// K0189 T1 (R1): `from_extension` matches the table's Kind for every entry, nothing outside the table resolves, and every openable Kind has >= 1 entry.
    #[test]
    fn k0189_t1_from_extension_is_the_list() {
        let mut kinds = std::collections::HashSet::new();
        for group in GROUPS {
            for entry in group.entries {
                let expected: Kind = entry.kind.into();
                assert_eq!(Kind::from_extension(entry.extension), Some(expected), "{}", entry.extension);
                kinds.insert(entry.kind);
            }
        }
        for required in [DocKind::Presentation, DocKind::Workbook, DocKind::Document, DocKind::Pdf] {
            assert!(kinds.contains(&required), "missing kind {required:?}");
        }
        for unknown in ["zip", "png", "odg", "exe", "mp4", ""] {
            assert_eq!(Kind::from_extension(unknown), None, "unexpectedly known: {unknown:?}");
        }
    }

    /// K0189 T2 (R1, R6): extension lookup and every predicate ignore ASCII case.
    #[test]
    fn k0189_t2_case_does_not_matter() {
        for ext in Kind::OPENABLE_EXTENSIONS {
            let upper = ext.to_ascii_uppercase();
            let mixed: String = ext.chars().enumerate().map(|(i, c)| if i % 2 == 0 { c.to_ascii_uppercase() } else { c }).collect();
            for variant in [upper.as_str(), mixed.as_str()] {
                assert_eq!(Kind::from_extension(variant), Kind::from_extension(ext), "from_extension({variant})");
                assert_eq!(Kind::has_macros(variant), Kind::has_macros(ext), "has_macros({variant})");
                assert_eq!(crate::is_slideshow(variant), crate::is_slideshow(ext), "is_slideshow({variant})");
                assert_eq!(crate::is_template(variant), crate::is_template(ext), "is_template({variant})");
                assert_eq!(Kind::is_text_table_extension(variant), Kind::is_text_table_extension(ext), "is_text_table({variant})");
                assert_eq!(is_save_as_new_extension(variant), is_save_as_new_extension(ext), "save_as_new({variant})");
                assert_eq!(macro_free_extension(variant), macro_free_extension(ext), "macro_free({variant})");
            }
        }
    }

    /// K0189 T3 (R1, R4): every save-as format extension is in the openable list and opens as the same screen kind (or Pdf for vsdx viewer).
    #[test]
    fn k0189_t3_every_save_format_opens() {
        let cases: &[(DocKind, &[(&str, &str)], Kind)] = &[
            (DocKind::Document, SAVE_FORMATS_DOCUMENT, Kind::Document),
            (DocKind::Workbook, SAVE_FORMATS_WORKBOOK, Kind::Workbook),
            (DocKind::Presentation, SAVE_FORMATS_PRESENTATION, Kind::Presentation),
            (DocKind::Diagram, SAVE_FORMATS_VSDX, Kind::Pdf),
        ];
        for (doc_kind, list, expected_open_kind) in cases {
            for (_, ext) in *list {
                assert!(Kind::OPENABLE_EXTENSIONS.contains(ext), "{doc_kind:?}: save format {ext} missing from OPENABLE_EXTENSIONS");
                assert_eq!(Kind::from_extension(ext), Some(*expected_open_kind), "{doc_kind:?}: {ext} open kind");
            }
        }
    }

    /// K0189 T13 (R2, R11): web_accept() includes every openable extension and its MIME types.
    #[test]
    fn k0189_t13_web_accept_is_the_list() {
        let accept = web_accept();
        let tokens: Vec<&str> = accept.split(',').collect();
        for ext in Kind::OPENABLE_EXTENSIONS {
            let dot = format!(".{ext}");
            assert!(tokens.contains(&dot.as_str()), "web_accept missing {dot}");
            for mime in linux_mimes(ext) {
                assert!(tokens.contains(mime), "web_accept missing MIME {mime} for {ext}");
            }
        }
    }

    /// K0189 T22 (R8): adding a single synthetic row (`zzz` -> Document) to a group slice reaches
    /// openable list, dialog filters, web accept, Windows kinds, Linux/Android MIME lists, and MCP allowed extensions.
    #[test]
    fn k0189_t22_one_row_reaches_every_entrance() {
        static SYNTH_ENTRIES: [Entry; 1] = [Entry {
            extension: "zzz",
            kind: DocKind::Document,
            uti: None,
            mimes: &["application/x-ibisoffice-zzz"],
            props: flags::NONE,
            macro_free: None,
        }];
        let mut groups: Vec<Group> = GROUPS.to_vec();
        groups.push(Group {
            name: "Synthetic test format",
            i18n_key: "file.open-filter.synthetic",
            icon: Some("DocIcon"),
            role: Role::Editor,
            entries: &SYNTH_ENTRIES,
        });

        assert!(openable_extensions_in(&groups).contains(&"zzz"), "T22: openable_extensions_in missing zzz");
        assert!(open_dialog_filters_in(&groups).iter().any(|(_, exts)| exts.contains(&"zzz")), "T22: open_dialog_filters_in missing zzz");
        assert!(web_accept_in(&groups).split(',').any(|t| t == ".zzz"), "T22: web_accept_in missing .zzz");
        assert!(web_accept_in(&groups).split(',').any(|t| t == "application/x-ibisoffice-zzz"), "T22: web_accept_in missing MIME");
        assert!(windows_kinds_in(&groups).iter().any(|(_, exts)| exts.iter().any(|e| e == ".zzz")), "T22: windows_kinds_in missing .zzz");
        assert!(linux_mime_list_in(&groups).contains(&"application/x-ibisoffice-zzz"), "T22: linux_mime_list_in missing MIME");
        assert!(android_manifest_mimes_in(&groups).contains("application/x-ibisoffice-zzz"), "T22: android_manifest_mimes_in missing MIME");
        assert!(android_send_manifest_mimes_in(&groups).contains("application/x-ibisoffice-zzz"), "T22: android_send_manifest_mimes_in missing MIME");
        assert!(mcp_openable_extensions_in(&groups).contains(&"zzz"), "T22: mcp_openable_extensions_in missing zzz");
    }

    /// The editable kinds are Editors, the fixed layout ones are Viewers, and nobody asks for more than `Alternate` (the default of a type is never taken).
    #[test]
    fn dt3_roles_and_the_rank() {
        for group in GROUPS {
            for entry in group.entries {
                let viewer = matches!(Kind::from_extension(entry.extension), Some(Kind::Pdf)) || matches!(entry.extension, "hwp" | "hwpx" | "epub" | "wpd" | "wp6" | "eml" | "jtd" | "jtt" | "jttc" | "oas" | "oa2");
                assert_eq!(group.role == Role::Viewer, viewer, "{}", entry.extension);
            }
        }
        let ios = ios_fragment();
        assert_eq!(ios.matches("<key>LSHandlerRank</key><string>Alternate</string>").count(), GROUPS.len());
        assert!(!ios.contains("Owner") && !ios.contains("<string>Default</string>"));
        let mac = macos_fragment();
        let mac_dicts = mac.split("<key>UTExportedTypeDeclarations</key>").next().unwrap().matches("<key>CFBundleTypeName</key>").count();
        assert!(mac_dicts >= GROUPS.len());
        assert_eq!(mac.matches("<key>LSHandlerRank</key><string>Alternate</string>").count(), mac_dicts);
        assert!(!mac.contains("Owner") && !mac.contains("<string>Default</string>"));
    }

    /// The macOS fragment names every extension; the iOS one names every extension through a type that is declared.
    #[test]
    fn dt4_the_fragments_declare_every_extension() {
        let mac = macos_fragment();
        let ios = ios_fragment();
        for ext in Kind::OPENABLE_EXTENSIONS {
            assert!(mac.contains(&format!("<string>{ext}</string>")), "macOS: {ext}");
            let entry = GROUPS.iter().flat_map(|g| g.entries).find(|entry| entry.extension == *ext).unwrap();
            let uti = entry.uti.map(str::to_string).unwrap_or_else(|| own_uti(ext));
            assert!(ios.contains(&format!("<string>{uti}</string>")), "iOS: {ext} ({uti}) is not in a document type");
            if uti.starts_with("jp.ne.ibis.ibisOffice.") {
                assert!(ios.contains(&format!("<key>UTTypeIdentifier</key><string>{uti}</string>")), "iOS: {uti} is not declared");
            }
        }
        for t in OWN_TYPES {
            assert!(mac.contains(&format!("<key>UTTypeIdentifier</key><string>{}</string>", own_uti(t.extension))), "macOS exports {}", t.extension);
        }
    }

    /// `apps/ios/Info.plist` holds exactly what the generator prints, between its marks.
    #[test]
    fn dt5_the_ios_plist_is_the_generated_one() {
        let Some(plist) = ibis_doc_model::test_fixture::app_text("apps/ios/Info.plist") else { return };
        let begin = plist.find(IOS_BEGIN).expect("begin mark");
        let end = plist.find(IOS_END).expect("end mark");
        let held = &plist[begin + IOS_BEGIN.len()..end];
        assert_eq!(held.trim(), ios_fragment().trim(), "regenerate: cargo run -p ibis-formats --bin ibis-document-types -- ios");
        assert_eq!(plist.matches("CFBundleDocumentTypes").count(), 1, "no hand-written document types beside the generated ones");
    }

    /// The bundle script takes the macOS plist's types from the generator, not from a hand-written list.
    #[test]
    fn dt6_the_macos_bundle_uses_the_generator() {
        let script = std::fs::read_to_string(root().join("scripts/bundle-macos.sh")).unwrap();
        assert!(script.contains("ibis-document-types") && script.contains("macos"));
        assert!(!script.contains("<key>CFBundleDocumentTypes</key>") && !script.contains("<key>UTExportedTypeDeclarations</key>"), "types typed by hand in the bundle script");
    }

    /// The types the Quick Look extensions list under `jp.ne.ibis.ibisOffice.` are the app's own, declared here.
    #[test]
    fn dt7_the_quick_look_types_are_declared() {
        for plist in ["apps/macos/quicklook/Info.plist", "apps/macos/quicklook/Info-thumbnail.plist", "apps/ios/quicklook/Info.plist", "apps/ios/quicklook/Info-thumbnail.plist"] {
            let Some(text) = ibis_doc_model::test_fixture::app_text(plist) else { return };
            for part in text.split("<string>").skip(1) {
                let value = part.split("</string>").next().unwrap();
                if let Some(ext) = value.strip_prefix("jp.ne.ibis.ibisOffice.").filter(|e| !e.starts_with("quicklook")) {
                    assert!(OWN_TYPES.iter().any(|t| t.extension == ext), "{plist}: {value} is not declared by the app");
                }
            }
        }
    }

    /// The text of a declaration reads as the plists of the repository do (a well formed dictionary).
    #[test]
    fn dt8_the_fragments_are_balanced() {
        for fragment in [macos_fragment(), ios_fragment()] {
            for tag in ["dict", "array"] {
                assert_eq!(fragment.matches(&format!("<{tag}>")).count(), fragment.matches(&format!("</{tag}>")).count(), "{tag}");
            }
        }
    }

    /// K0185 + K0189 T20: one list for every OS: Linux desktop & shared-MIME, Windows "Open with",
    /// settings associations table (`ASSOC_FORMATS`), and Android manifest (`ANDROID_BEGIN`..`ANDROID_END`).
    #[test]
    fn dt9_every_os_gets_the_same_list() {
        let read = |p: &str| std::fs::read_to_string(root().join(p)).unwrap_or_else(|e| panic!("{p}: {e}"));
        for ext in Kind::OPENABLE_EXTENSIONS {
            assert!(!linux_mimes(ext).is_empty(), "{ext}: no MIME type");
        }
        // Linux.
        let desktop = read("crates/ibis-office-app/linux/ibisoffice.desktop");
        assert_eq!(desktop.lines().find(|l| l.starts_with("MimeType=")).unwrap(), linux_desktop_mime_line(), "regenerate: ibis-document-types linux-desktop-mime");
        assert_eq!(read("crates/ibis-office-app/linux/jp.ne.ibis.ibisOffice.mime.xml"), linux_mime_xml(), "regenerate: ibis-document-types linux-mime-xml");
        assert!(read("scripts/bundle-linux.sh").contains("jp.ne.ibis.ibisOffice.mime.xml"), "the AppImage ships the MIME file");
        assert!(read("scripts/bundle-flatpak.sh").contains("jp.ne.ibis.ibisOffice.mime.xml"), "the Flatpak stages the MIME file");
        assert!(read("crates/ibis-office-app/linux/jp.ne.ibis.ibisOffice.yml").contains("share/mime/packages"), "the Flatpak installs the MIME file");
        // Android (K0189 T20 + #435 D5 ACTION_SEND). apps/ is not in the public tree: this part is skipped there, the rest is checked.
        if let Some(android) = ibis_doc_model::test_fixture::app_text("apps/android/AndroidManifest.xml") {
            let begin = android.find(ANDROID_BEGIN).expect("AndroidManifest.xml missing ANDROID_BEGIN mark");
            let end = android.find(ANDROID_END).expect("AndroidManifest.xml missing ANDROID_END mark");
            let held = &android[begin + ANDROID_BEGIN.len()..end];
            assert_eq!(held.trim(), android_manifest_mimes().trim(), "regenerate: cargo run -p ibis-formats --bin ibis-document-types -- android");
            let send_begin = android.find(ANDROID_SEND_BEGIN).expect("AndroidManifest.xml missing ANDROID_SEND_BEGIN mark");
            let send_end = android.find(ANDROID_SEND_END).expect("AndroidManifest.xml missing ANDROID_SEND_END mark");
            let send_held = &android[send_begin + ANDROID_SEND_BEGIN.len()..send_end];
            assert_eq!(send_held.trim(), android_send_manifest_mimes().trim(), "regenerate: cargo run -p ibis-formats --bin ibis-document-types -- android-send");
        }
        // Windows.
        let seen: Vec<String> = windows_kinds().into_iter().flat_map(|(_, e)| e).collect();
        for ext in Kind::OPENABLE_EXTENSIONS {
            assert_eq!(seen.iter().filter(|e| **e == format!(".{ext}")).count(), 1, "{ext} is in one Windows kind");
            assert!(windows_kind(ext).is_some(), "{ext}");
        }
        // Settings associations table (`ASSOC_FORMATS`, re-exported by `settings_associations.rs`).
        let in_page: Vec<&str> = ASSOC_FORMATS.iter().flat_map(|(_, exts)| exts.iter().copied()).collect();
        for ext in Kind::OPENABLE_EXTENSIONS {
            assert!(in_page.contains(ext), "{ext} is not in ASSOC_FORMATS");
        }
        for ext in &in_page {
            assert!(Kind::OPENABLE_EXTENSIONS.contains(ext) || ALSO_CONVERTED.contains(ext), "{ext} is in ASSOC_FORMATS but not openable");
        }
        let page_src = read("crates/ibis-office-shell/src/settings_associations.rs");
        assert!(page_src.contains("ASSOC_FORMATS"), "settings_associations.rs must reuse ASSOC_FORMATS");
    }

    /// K0185 / K0189 T21: Windows' program IDs and the formats the thumbnail handler / Quick Look draw come from this module only.
    #[test]
    fn dt10_windows_keeps_no_list_of_its_own() {
        let read = |p: &str| std::fs::read_to_string(root().join(p)).unwrap_or_else(|e| panic!("{p}: {e}"));
        for (file, own) in [
            ("crates/ibis-office-shellext/src/register.rs", ["\"xlsx\" |", "\"pptx\" |", "\"docx\" |"]),
            ("crates/ibis-office-shellext/src/render.rs", ["pub const KNOWN", "\"hwp\", ", "\"xlsb\", "]),
            ("crates/ibis-office-shellext/src/com.rs", ["KNOWN", "\"docx\", \"", "\"xlsx\", \""]),
            ("crates/ibis-office-app/src/open_with.rs", ["const KINDS", "\".docx\"", "\".xlsx\""]),
        ] {
            let text = read(file);
            let text = text.split("#[cfg(test)]").next().unwrap();
            for needle in own {
                assert!(!text.contains(needle), "{file} keeps a list of its own ({needle})");
            }
        }
        for ext in ["hwp", "hwpx", "wpd", "wp6", "jtd", "jtt", "jttc", "oas", "oa2", "vsdx", "xlsb", "xlk", "doc", "xls", "ppt", "pdf", "xps", "ofd", "xdw", "xbd", "rtf", "txt"] {
            assert!(drawn_extensions().contains(&ext), "{ext} is drawn");
        }
        for (ext, progid) in [("xlsb", "ibisOffice.Spreadsheet"), ("xlk", "ibisOffice.Spreadsheet"), ("tab", "ibisOffice.Spreadsheet"), ("hwp", "ibisOffice.Viewer"), ("pdf", "ibisOffice.Viewer"), ("vsdx", "ibisOffice.Viewer"), ("md", "ibisOffice.Document"), ("rtf", "ibisOffice.Document")] {
            assert_eq!(windows_kind(ext).map(|k| k.progid), Some(progid), "{ext}");
        }
    }

    /// Parse each `<dict>` inside `CFBundleDocumentTypes` into `(name, content_types, extensions)`.
    fn parse_doc_type_dicts(fragment: &str) -> Vec<(String, Vec<String>, Vec<String>)> {
        let doc_types = fragment
            .split("<key>UTExportedTypeDeclarations</key>")
            .next()
            .unwrap()
            .split("<key>UTImportedTypeDeclarations</key>")
            .next()
            .unwrap();
        let extract_array = |block: &str, key: &str| -> Vec<String> {
            let Some(after) = block.split(&format!("<key>{key}</key>")).nth(1) else { return Vec::new() };
            let Some(arr_start) = after.find("<array>") else { return Vec::new() };
            let rest = &after[arr_start + "<array>".len()..];
            let arr_end = rest.find("</array>").expect("closing </array>");
            rest[..arr_end]
                .split("<string>")
                .skip(1)
                .map(|s| s.split("</string>").next().unwrap().to_string())
                .collect()
        };
        doc_types
            .split("<dict>")
            .skip(1)
            .map(|raw| {
                let block = raw.split("</dict>").next().unwrap();
                let name = block
                    .split("<key>CFBundleTypeName</key><string>")
                    .nth(1)
                    .and_then(|s| s.split("</string>").next())
                    .unwrap_or("")
                    .to_string();
                let utis = extract_array(block, "LSItemContentTypes");
                let exts = extract_array(block, "CFBundleTypeExtensions");
                (name, utis, exts)
            })
            .collect()
    }

    /// K0185 T1 (R1, R2, R6): In macOS `CFBundleDocumentTypes`, whenever a `<dict>` emits `LSItemContentTypes`,
    /// LaunchServices ignores `CFBundleTypeExtensions` in that `<dict>`. Therefore no `uti: None` extension
    /// (such as `.xlk`) may share a `<dict>` with `LSItemContentTypes`.
    #[test]
    fn dt11_macos_no_untyped_extension_hidden_by_content_types() {
        let dicts = parse_doc_type_dicts(&macos_fragment());
        for (name, utis, exts) in &dicts {
            if !utis.is_empty() {
                for ext in exts {
                    let entry = GROUPS.iter().flat_map(|g| g.entries).find(|e| e.extension == ext).unwrap_or_else(|| panic!("unknown ext {ext}"));
                    assert!(
                        entry.uti.is_some(),
                        "K0185 T1: untyped extension `.{ext}` is inside `<dict>` {name:?} that has LSItemContentTypes={utis:?} and will be ignored by macOS LaunchServices"
                    );
                }
            }
        }
        for entry in GROUPS.iter().flat_map(|g| g.entries).filter(|e| e.uti.is_none()) {
            let in_ext_only = dicts.iter().any(|(_, utis, exts)| utis.is_empty() && exts.iter().any(|e| e == entry.extension));
            assert!(
                in_ext_only,
                "K0185 T1: untyped extension `.{}` must be declared in an extension-only `<dict>` (no LSItemContentTypes)",
                entry.extension
            );
        }
    }

    /// K0185 T2 (R1, R2, R6): `.markdown` must not be trapped in a macOS `<dict>` whose `LSItemContentTypes`
    /// only lists `net.daringfireball.markdown` (macOS resolves `.markdown` to `com.unknown.md` / `public.markdown`,
    /// not `net.daringfireball.markdown`).
    #[test]
    fn dt12_macos_markdown_extension_matches_launch_services() {
        let dicts = parse_doc_type_dicts(&macos_fragment());
        let md_dict = dicts
            .iter()
            .find(|(_, _, exts)| exts.iter().any(|e| e == "markdown"))
            .expect("K0185 T2: `.markdown` must be declared in macOS CFBundleDocumentTypes");
        let (name, utis, _) = md_dict;
        assert!(
            utis.is_empty(),
            "K0185 T2: `.markdown` in {name:?} has LSItemContentTypes={utis:?}, which hides `.markdown` on macOS when LaunchServices resolves it to a third-party UTI such as com.unknown.md"
        );
        assert!(
            dicts.iter().any(|(_, _, exts)| exts.iter().any(|e| e == "md")),
            "K0185 T2: `.md` must remain declared in macOS CFBundleDocumentTypes"
        );
    }

    /// K0185 T5 (R3, R4, R6): Edge cases — no empty `<array>` tags, single-extension groups preserved,
    /// case-insensitive `group_of` lookup for `MARKDOWN` and `XLK`, and no duplicate extensions or UTIs.
    #[test]
    fn dt13_macos_plist_edge_cases_and_no_empty_arrays() {
        for (label, fragment) in [("macos", macos_fragment()), ("ios", ios_fragment())] {
            for chunk in fragment.split("<array>").skip(1) {
                let inner = chunk.split("</array>").next().expect("closing </array>");
                assert!(!inner.trim().is_empty(), "K0185 T5: empty <array> in {label} fragment");
            }
        }
        let dicts = parse_doc_type_dicts(&macos_fragment());
        for ext in ["epub", "pdf", "ofd", "xdw", "xbd", "vsdx"] {
            assert!(
                dicts.iter().any(|(_, _, exts)| exts.iter().any(|e| e == ext)),
                "K0185 T5: single-extension group `.{ext}` missing from macOS CFBundleDocumentTypes"
            );
        }
        assert_eq!(group_of("MARKDOWN").map(|g| g.name), Some("Markdown document"));
        assert_eq!(group_of("XLK").map(|g| g.name), Some("Spreadsheet (Excel, OpenDocument spreadsheet)"));

        let mut seen_exts = std::collections::HashSet::new();
        for (name, utis, exts) in &dicts {
            assert!(!exts.is_empty(), "K0185 T5: dict {name:?} has empty CFBundleTypeExtensions");
            let mut seen_utis = std::collections::HashSet::new();
            for u in utis {
                assert!(seen_utis.insert(u.as_str()), "K0185 T5: duplicate UTI {u} in {name:?}");
            }
            for e in exts {
                assert!(seen_exts.insert(e.as_str()), "K0185 T5: duplicate extension `.{e}` across CFBundleDocumentTypes");
            }
        }
        assert_eq!(seen_exts.len(), Kind::OPENABLE_EXTENSIONS.len(), "K0185 T5: exact {} extensions declared", Kind::OPENABLE_EXTENSIONS.len());
    }
}
