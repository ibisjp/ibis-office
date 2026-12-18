// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/226)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Format-level reading and path resolution for Open Knowledge Format 0.3.

use serde_json::{Map, Value};

/// Structured frontmatter for a concept. The original source belongs to the caller.
pub fn concept(path: &str, text: &str) -> Result<Option<Value>, crate::Error> {
    if !ibis_doc_model::document_types::name_has_ext(path, ibis_doc_model::document_types::EXT_MD)
        || path.split('/').any(|name| name.starts_with('.'))
        || matches!(path.rsplit('/').next(), Some("index.md" | "log.md"))
    {
        return Ok(None);
    }
    let Some(after_open) = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))
    else {
        return Ok(None);
    };
    let mut end = 0;
    for line in after_open.split_inclusive('\n') {
        if line.trim_end_matches(['\r', '\n']) == "---" {
            let metadata: Map<String, Value> = serde_saphyr::from_str(&after_open[..end])
                .map_err(|error| crate::Error::new(error.to_string()))?;
            return Ok(metadata
                .get("type")
                .and_then(Value::as_str)
                .is_some_and(|value| !value.trim().is_empty())
                .then_some(Value::Object(metadata)));
        }
        end += line.len();
    }
    Ok(None)
}

/// Resolve an OKF 0.3 URI reference against the containing file or bundle root.
/// Returns a bundle-relative path and optional fragment. Callers must still enforce
/// the bundle boundary when opening the file.
pub fn resolve<'a>(from: &str, reference: &'a str) -> Option<(String, Option<&'a str>)> {
    let (target, fragment) = reference
        .split_once('#')
        .map_or((reference, None), |(path, fragment)| (path, Some(fragment)));
    let path = target.split_once('?').map_or(target, |(path, _)| path);
    if path.starts_with("//") || path.split('/').next()?.contains(':') {
        return None;
    }
    if path.is_empty() {
        return Some((from.to_owned(), fragment));
    }
    let mut parts = Vec::new();
    if !path.starts_with('/') {
        parts.extend(from.split('/').map(str::to_owned));
        parts.pop();
    }
    for segment in path.trim_start_matches('/').split('/') {
        let name = percent_encoding::percent_decode_str(segment)
            .decode_utf8()
            .ok()?;
        match name.as_ref() {
            "." => {}
            ".." => {
                parts.pop()?;
            }
            name if !name.is_empty()
                && !name.starts_with('.')
                && !name.contains(['/', '\\', '\0', ':']) =>
            {
                parts.push(name.to_owned());
            }
            _ => return None,
        }
    }
    (!parts.is_empty()).then(|| (parts.join("/"), fragment))
}

/// The file of the folder a link in `from` points to. `files` are the folder's files (paths from its root, `/`-separated); `complete` is false when that list is cut short
/// (so a name that is alone in it may not be alone in the folder). `reference` is an OKF URI reference, or a Wiki link (`[[name]]`, `[[folder/name]]`, `[[name|text]]`, `[[name#heading]]`).
/// A Wiki link with only a name needs the name to be that of exactly one file; with several, or an incomplete list, the root-relative path is asked for.
///
/// Adapted from `folder_context.rs` of masanork's fork (`Folder::reference_path`), kept apart from the folder so the Assistant's folder tools can use it.
pub fn reference_path(files: &[String], complete: bool, from: &str, reference: &str) -> Result<String, String> {
    if let Some(wiki) = reference.strip_prefix("[[").and_then(|text| text.strip_suffix("]]")) {
        let target = wiki.split(['|', '#']).next().unwrap_or("").trim();
        if target.is_empty() {
            return Ok(from.to_owned());
        }
        let md_suffix = format!(".{}", ibis_doc_model::document_types::EXT_MD);
        let matches_path = |path: &str| path == target || path.strip_suffix(&md_suffix) == Some(target);
        if target.contains('/') {
            return files.iter().find(|path| matches_path(path)).cloned().ok_or_else(|| "Wiki link target was not found in the open folder.".into());
        }
        let mut candidates = files.iter().filter(|path| path.rsplit('/').next().is_some_and(matches_path));
        let first = candidates.next().ok_or("Wiki link target was not found in the open folder.")?;
        if candidates.next().is_some() || !complete {
            return Err("Wiki link is ambiguous or the folder listing is incomplete. Use a root-relative path.".into());
        }
        return Ok(first.clone());
    }
    resolve(from, reference).map(|(path, _)| path).ok_or_else(|| "The link does not identify a file inside the open folder.".into())
}

/// Whether the file `path` answers the `app_list_folder_files` query: `type:<kind>` matches the knowledge items whose `type` contains `<kind>` (`types` maps a path to its item's `type`,
/// from [`concept`]; case does not matter); any other query is a part of the path. `query` is as the caller was given it (any case).
///
/// Adapted from `folder_context.rs` of masanork's fork (`Folder::matches`).
pub fn query_matches(types: &std::collections::BTreeMap<String, String>, path: &str, query: &str) -> bool {
    let query = query.to_lowercase();
    if let Some(kind) = query.strip_prefix("type:") {
        let kind = kind.trim();
        types.get(path).is_some_and(|actual| actual.to_lowercase().contains(kind))
    } else {
        path.to_lowercase().contains(&query)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_concepts_and_parses_nested_metadata() {
        let text = "---\ntype: Metric\nverified:\n  by: human:reviewer\n  at: '2026-11-23'\nx-extra: { nested: [one, two] }\n---\n";
        let metadata = concept("metrics/one.md", text).unwrap().unwrap();
        assert_eq!(metadata["verified"]["by"].as_str(), Some("human:reviewer"));
        assert_eq!(metadata["x-extra"]["nested"][1].as_str(), Some("two"));
        assert!(concept("metrics/index.md", text).unwrap().is_none());
        assert!(concept("README.md", "# Read me").unwrap().is_none());
    }

    #[test]
    fn resolves_relative_and_root_paths_without_escaping() {
        assert_eq!(
            resolve("nested/note.md", "../a%20b.md#heading"),
            Some(("a b.md".into(), Some("heading")))
        );
        assert_eq!(
            resolve("nested/note.md", "/a.md"),
            Some(("a.md".into(), None))
        );
        for invalid in [
            "https://example.com",
            "//example.com",
            "../../a.md",
            "/%2e%2e/a.md",
            "/a%2fb.md",
        ] {
            assert_eq!(resolve("nested/note.md", invalid), None);
        }
    }

    fn files(list: &[&str]) -> Vec<String> {
        list.iter().map(|f| f.to_string()).collect()
    }

    #[test]
    fn links_are_resolved_in_the_folder_and_wiki_names_must_be_alone() {
        let one = files(&["README.md", "index.md", "\u{8cc7}\u{6599}/metric.md"]);
        // Relative and root-based references.
        assert_eq!(reference_path(&one, true, "\u{8cc7}\u{6599}/metric.md", "../README.md").unwrap(), "README.md");
        assert_eq!(reference_path(&one, true, "index.md", "/README.md").unwrap(), "README.md");
        // Wiki links: by name, with an alias or a heading, by a path, and to the note itself.
        assert_eq!(reference_path(&one, true, "index.md", "[[metric]]").unwrap(), "\u{8cc7}\u{6599}/metric.md");
        assert_eq!(reference_path(&one, true, "index.md", "[[metric|the metric]]").unwrap(), "\u{8cc7}\u{6599}/metric.md");
        assert_eq!(reference_path(&one, true, "index.md", "[[metric#heading]]").unwrap(), "\u{8cc7}\u{6599}/metric.md");
        assert_eq!(reference_path(&one, true, "index.md", "[[\u{8cc7}\u{6599}/metric]]").unwrap(), "\u{8cc7}\u{6599}/metric.md");
        assert_eq!(reference_path(&one, true, "index.md", "[[#heading]]").unwrap(), "index.md");
        assert!(reference_path(&one, true, "index.md", "[[nothing]]").is_err());
        // A name that is not alone, or a list that is cut short, asks for the root-relative path.
        let two = files(&["README.md", "metric.md", "\u{8cc7}\u{6599}/metric.md"]);
        assert!(reference_path(&two, true, "index.md", "[[metric]]").unwrap_err().contains("ambiguous"));
        assert_eq!(reference_path(&two, true, "index.md", "[[\u{8cc7}\u{6599}/metric]]").unwrap(), "\u{8cc7}\u{6599}/metric.md");
        assert!(reference_path(&one, false, "index.md", "[[metric]]").is_err(), "an incomplete list cannot say the name is alone");
        // Nothing leaves the folder.
        for outside in ["../../README.md", "/%2e%2e/README.md", "https://example.com/a.md", "//example.com/a.md"] {
            assert!(reference_path(&one, true, "\u{8cc7}\u{6599}/metric.md", outside).is_err(), "{outside}");
        }
    }

    #[test]
    fn the_type_query_picks_knowledge_items_and_other_queries_the_path() {
        let mut types = std::collections::BTreeMap::new();
        types.insert("\u{8cc7}\u{6599}/metric.md".to_string(), "Metric".to_string());
        types.insert("notes/policy.md".to_string(), "Policy".to_string());
        assert!(query_matches(&types, "\u{8cc7}\u{6599}/metric.md", "type:metric"));
        assert!(query_matches(&types, "\u{8cc7}\u{6599}/metric.md", "TYPE:Met"));
        assert!(!query_matches(&types, "notes/policy.md", "type:metric"));
        assert!(!query_matches(&types, "README.md", "type:metric"), "a file with no type is no knowledge item");
        assert!(query_matches(&types, "notes/policy.md", "Policy"), "any other query is a part of the path");
        assert!(query_matches(&types, "README.md", ""), "an empty query lists everything");
        // `index.md` and `log.md` are not knowledge items, so they never get a type.
        let text = "---\ntype: Metric\n---\n";
        assert!(concept("index.md", text).unwrap().is_none() && concept("a/log.md", text).unwrap().is_none());
    }
}
