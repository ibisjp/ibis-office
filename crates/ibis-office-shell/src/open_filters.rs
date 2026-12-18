// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Open-dialog file filter lists built from [`ibis_formats::document_types`] (K0189 D2-A, D3-A, R2, R9, R10).
//!
//! Every file picker in the desktop and web UI builds its [`gpui_kit::PathFilter`] list through this module so
//! labels follow the current UI language (R9), extensions never appear hardcoded outside `document_types.rs` (R7),
//! and "All files" (`extensions: Vec::new()`) is consistently appended as the last item (R2, R10).

use gpui_kit::PathFilter;
use ibis_formats::document_types::{self, Group, PickerSubset};

use crate::i18n;

/// Build the Open-dialog filter list from `groups`:
/// 1. "All supported files" (every extension in `groups`, selected by default),
/// 2. One filter per group in `groups` using `group.i18n_key`,
/// 3. "All files" (`extensions: Vec::new()` -> `*.*`).
pub fn open_document_filters_in(groups: &[Group]) -> Vec<PathFilter> {
    // limit-ok: bounded by static document_types::GROUPS table (15 groups)
    let mut filters = Vec::with_capacity(groups.len() + 2);
    filters.push(PathFilter {
        label: i18n::text("file.open-filter.all-supported"),
        extensions: document_types::openable_extensions_in(groups).into_iter().map(str::to_string).collect(),
    });
    for (i18n_key, extensions) in document_types::open_dialog_filters_in(groups) {
        filters.push(PathFilter {
            label: i18n::text(i18n_key),
            extensions: extensions.into_iter().map(str::to_string).collect(),
        });
    }
    filters.push(all_files_filter());
    filters
}

/// Open-dialog filter list for [`document_types::GROUPS`].
pub fn open_document_filters() -> Vec<PathFilter> {
    open_document_filters_in(document_types::GROUPS)
}

/// Filter list for a named [`PickerSubset`] followed by "All files" (R10, T15).
pub fn subset_filters(label_key: &'static str, subset: PickerSubset) -> Vec<PathFilter> {
    extensions_filters(label_key, document_types::subset_extensions(subset))
}

/// Filter list for a non-document extension slice (e.g. ICC profiles, SQL data sources, executables)
/// followed by "All files".
pub fn extensions_filters(label_key: &'static str, extensions: &[&str]) -> Vec<PathFilter> {
    if extensions.is_empty() {
        return Vec::new();
    }
    vec![
        PathFilter {
            label: i18n::text(label_key),
            extensions: extensions.iter().map(|ext| ext.trim_start_matches('.').to_string()).collect(),
        },
        all_files_filter(),
    ]
}

/// The trailing "All files" (`*.*`) filter entry.
pub fn all_files_filter() -> PathFilter {
    PathFilter { label: i18n::text("file.open-filter.all-files"), extensions: Vec::new() }
}

/// JSON payload for the Web `showOpenFilePicker({ types, excludeAcceptAllOption: false })` call (K0189 D3-A, T13).
/// Each entry has `{"description": "<translated label>", "extensions": [".ext", ...]}`.
pub fn web_open_filters_json_in(groups: &[Group]) -> String {
    // limit-ok: bounded by static document_types::GROUPS table (15 groups)
    let mut entries = Vec::with_capacity(groups.len() + 1);
    let all_exts: Vec<String> = document_types::openable_extensions_in(groups)
        .into_iter()
        .map(|ext| format!(".{ext}"))
        .collect();
    entries.push(serde_json::json!({
        "description": i18n::text("file.open-filter.all-supported").as_ref(),
        "extensions": all_exts,
    }));
    for (i18n_key, exts) in document_types::open_dialog_filters_in(groups) {
        let dotted: Vec<String> = exts.into_iter().map(|ext| format!(".{ext}")).collect();
        entries.push(serde_json::json!({
            "description": i18n::text(i18n_key).as_ref(),
            "extensions": dotted,
        }));
    }
    serde_json::Value::Array(entries).to_string()
}

/// JSON payload for the Web `showOpenFilePicker` call using [`document_types::GROUPS`].
pub fn web_open_filters_json() -> String {
    web_open_filters_json_in(document_types::GROUPS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibis_formats::document_types::{self, DocKind, Entry, Group, Role, flags};

    #[test]
    fn open_document_filters_cover_every_group_and_all_files() {
        let filters = open_document_filters();
        assert_eq!(filters.len(), document_types::GROUPS.len() + 2);
        assert_eq!(filters[0].extensions.len(), document_types::OPENABLE_EXTENSIONS.len());
        for (i, group) in document_types::GROUPS.iter().enumerate() {
            let expected: Vec<String> = group.entries.iter().map(|e| e.extension.to_string()).collect();
            assert_eq!(filters[i + 1].extensions, expected, "group {}", group.name);
        }
        assert!(filters.last().unwrap().extensions.is_empty(), "last filter must be All files (*.*)");
    }

    #[test]
    fn web_open_filters_json_has_all_supported_and_every_group() {
        let json = web_open_filters_json();
        let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");
        let arr = parsed.as_array().expect("JSON array");
        assert_eq!(arr.len(), document_types::GROUPS.len() + 1);
        let first_exts = arr[0]["extensions"].as_array().expect("extensions array");
        assert_eq!(first_exts.len(), document_types::OPENABLE_EXTENSIONS.len());
        for ext in document_types::OPENABLE_EXTENSIONS {
            let dotted = format!(".{ext}");
            assert!(first_exts.iter().any(|v| v.as_str() == Some(dotted.as_str())), "missing {dotted}");
        }
        // T22: synthetic group reaches open_document_filters_in and web_open_filters_json_in.
        static SYNTH_ENTRIES: [Entry; 1] = [Entry {
            extension: "zzz",
            kind: DocKind::Document,
            uti: None,
            mimes: &["application/x-ibis-test-zzz"],
            props: flags::NONE,
            macro_free: None,
        }];
        let mut extended = document_types::GROUPS.to_vec();
        extended.push(Group {
            name: "Synthetic",
            i18n_key: "file.open-filter.document",
            icon: None,
            role: Role::Viewer,
            entries: &SYNTH_ENTRIES,
        });
        let synth_filters = open_document_filters_in(&extended);
        assert!(synth_filters[0].extensions.iter().any(|e| e == "zzz"));
        let synth_json = web_open_filters_json_in(&extended);
        assert!(synth_json.contains("\".zzz\""));
    }
}
