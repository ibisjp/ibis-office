// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #368: a file named `.csv`, `.tsv` or `.tab` opens as a table (the spreadsheet screen) whatever its text looks like, and every list of the extensions that open as a table agrees.

use ibis_formats::Kind;

/// CSV texts that look like Markdown (a cell with `**`, `](`, `==`, a line that starts `# `, `- ` or `1. `, a pipe table).
const MARKDOWN_LOOKING: &[&str] = &[
    "name,note\nAlice,\"see **this**, please\"\nBob,x\n",
    "title,link\nA,[x](http://example.com)\nB,y\n",
    "# memo,count\nfoo,1\nbar,2\n",
    "item,qty\n- apples,\"1, 2\"\n- pears,3\n",
    "a,b\n1. first,\"x, y\"\n2. second,z\n",
    "|a|\n|b|\n",
    "formula,result\nA1==B1,TRUE\nx,\"y, z\"\n",
    "```,x\ncode,y\n",
];

#[test]
fn a_file_named_as_a_table_opens_as_a_workbook() {
    for text in MARKDOWN_LOOKING {
        let (opened, _) = ibis_formats::open_progressive_table_with(text.as_bytes().to_vec(), usize::MAX, None).unwrap();
        assert_eq!(Kind::of(&opened.presentation), Kind::Workbook, "{text:?}");
    }
}

#[test]
fn tables_are_the_text_table_extensions() {
    for extension in ibis_formats::TEXT_TABLE_EXTENSIONS {
        assert!(Kind::is_text_table_extension(extension));
        assert!(Kind::is_text_table_extension(&extension.to_ascii_uppercase()));
        assert_eq!(Kind::from_extension(extension), Some(Kind::Workbook), "{extension}");
        assert!(Kind::OPENABLE_EXTENSIONS.contains(extension), "{extension}");
    }
    assert!(!Kind::is_text_table_extension("txt"));
    assert!(!Kind::is_text_table_extension("md"));
}

fn read(path: &str) -> String {
    std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The lists outside the code that opens files (the macOS Info.plist, the Linux `.desktop`, the Windows "Open with" and Explorer registrations) name the text tables of the one list above.
#[test]
fn the_registrations_of_the_os_name_the_same_tables() {
    // The macOS Info.plist's document types are made from `document_types` at each bundle (K0185), not typed in the script.
    let mac = ibis_formats::document_types::macos_fragment();
    for extension in ibis_formats::TEXT_TABLE_EXTENSIONS {
        assert!(mac.contains(&format!("<string>{extension}</string>")), "Info.plist: {extension}");
    }
    assert!(mac.contains("public.comma-separated-values-text") && mac.contains("public.tab-separated-values-text"));
    let linux = read("scripts/bundle-linux.sh");
    assert!(linux.contains("text/csv") && linux.contains("text/tab-separated-values"));
    // Windows' "Open with" (the app's start, `open_with.rs`) and the settings page's table (`ibis_office_shellext::register`) both write the kinds of `document_types` (K0185).
    let windows: Vec<String> = ibis_formats::document_types::windows_kinds().into_iter().flat_map(|(_, extensions)| extensions).collect();
    for extension in ibis_formats::TEXT_TABLE_EXTENSIONS {
        assert!(windows.contains(&format!(".{extension}")), "Windows: {extension}");
        assert_eq!(ibis_formats::document_types::windows_kind(extension).map(|k| k.progid), Some("ibisOffice.Spreadsheet"), "Windows kind: {extension}");
    }
}
