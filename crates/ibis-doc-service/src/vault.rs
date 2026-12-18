// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Pure-Rust Vault folder -> Marp Markdown deck generator (GitHub #404 stage 3b / 2-F).
//!
//! Reads exclusively through [`crate::folder::FolderSource`] (`DiskFolder` on desktop/MCP,
//! `MemoryFolder` in Web/browser hosts), reusing `folder.rs`'s hidden-file exclusion,
//! symlink non-traversal, canonical path confinement, and size/depth/file-count caps,
//! `ibis_formats::okf` for OKF 0.3 frontmatter/type filtering and Wiki-link resolution,
//! and `ibis_formats::pii_preflight` for pre-export PII inspection.
//!
//! Output is strictly deterministic (independent of OS directory iteration order, host
//! path names, or wall-clock time) and strictly read-only with respect to the Vault.

use std::collections::{BTreeMap, BTreeSet};

use ibis_formats::document_types::{EXT_MD, name_has_ext};
use ibis_formats::pii_preflight::{PiiFindingKind, inspect_presentation_pii};
use serde_json::{Map, Value, json};

use crate::folder::{self, Entry, FILES_MAX, FolderSource, READ_BYTES_MAX, Refused};

/// Default maximum slides in a generated deck when `max_slides` is omitted.
pub const DEFAULT_MAX_SLIDES: usize = 20;
/// Hard upper bound on `max_slides` to keep decks focused and bounded.
pub const MAX_SLIDES_LIMIT: usize = 100;

/// Maximum bullets emitted on a single note slide (keeps Marp `title-body` overlap-free).
const MAX_BULLETS_PER_SLIDE: usize = 5;
/// Maximum agenda entries emitted on the overview slide.
const MAX_AGENDA_ITEMS: usize = 6;
/// Maximum characters for a slide heading.
const MAX_TITLE_CHARS: usize = 72;
/// Maximum characters for a single bullet item.
const MAX_BULLET_CHARS: usize = 105;
/// Maximum Wiki links collected from a single note.
const MAX_WIKI_LINKS_PER_NOTE: usize = 8;
/// Maximum lines scanned per Markdown note to bound work on huge text files.
const MAX_LINES_PER_NOTE: usize = 4096;
/// Maximum frontmatter byte span inspected for YAML keys.
const MAX_FRONTMATTER_BYTES: usize = 64 * 1024;
/// Maximum byte span inspected per inline Markdown line before truncation (bounds allocations).
const MAX_INLINE_BYTES: usize = 4 * 1024;

/// Deterministic sorting mode for notes included in the deck.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VaultSort {
    /// Relative UTF-8 path ascending (default).
    #[default]
    Path,
    /// Note title (case-insensitive) ascending, tie-broken by relative path.
    Title,
    /// Frontmatter date ascending (missing dates last), tie-broken by relative path.
    Date,
}

impl VaultSort {
    pub fn parse(raw: &str) -> Result<Self, Refused> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "path" => Ok(Self::Path),
            "title" => Ok(Self::Title),
            "date" => Ok(Self::Date),
            other => Err((
                "invalid_argument",
                format!("unknown sort {other:?}: use path, title or date"),
            )),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Path => "path",
            Self::Title => "title",
            Self::Date => "date",
        }
    }
}

/// Supported built-in Marp themes for Vault-generated decks.
pub fn validate_theme(raw: &str) -> Result<&'static str, Refused> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "" | "default" => Ok("default"),
        "gaia" => Ok("gaia"),
        "uncover" => Ok("uncover"),
        other => Err((
            "invalid_argument",
            format!("unknown theme {other:?}: use default, gaia or uncover"),
        )),
    }
}

/// Options controlling Vault-to-Marp deck generation.
#[derive(Clone, Debug)]
pub struct VaultOptions {
    /// Path substring or `type:<kind>` OKF filter (same syntax as `app_list_folder_files`).
    pub query: String,
    /// Maximum total slides in the generated Marp deck (`1..=MAX_SLIDES_LIMIT`).
    pub max_slides: usize,
    /// Built-in Marp theme (`default`, `gaia`, `uncover`), or `None` to inherit from `index.md` / `default`.
    pub theme: Option<String>,
    /// Deterministic ordering for included notes.
    pub sort: VaultSort,
    /// Optional explicit cover title (overrides `index.md` metadata and fallback).
    pub title: Option<String>,
}

impl Default for VaultOptions {
    fn default() -> Self {
        Self {
            query: String::new(),
            max_slides: DEFAULT_MAX_SLIDES,
            theme: None,
            sort: VaultSort::Path,
            title: None,
        }
    }
}

/// Counts of skipped files by exclusion reason.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VaultExclusions {
    pub draft: usize,
    pub private: usize,
    pub sensitive: usize,
    pub binary: usize,
    pub oversized: usize,
}

/// Sanitized PII preflight summary item (never embeds raw sensitive values).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VaultPiiFinding {
    pub kind: &'static str,
    pub location: String,
}

/// Full output of [`generate_deck`].
pub struct VaultDeckResult {
    /// Generated deterministic Marp Markdown source.
    pub markdown: String,
    /// Opened presentation built from `markdown` via `ibis_formats::marp::open`.
    pub opened: ibis_formats::Opened,
    /// Total slides in the generated deck (`<= options.max_slides`).
    pub slide_count: usize,
    /// Relative paths of notes included in slide order.
    pub sources: Vec<String>,
    /// Total eligible notes matching `query` before `max_slides` capping.
    pub total_matching: usize,
    /// Number of matching notes omitted due to `max_slides`.
    pub truncated: usize,
    /// `false` if `FolderSource::scan` was cut (`FILES_MAX`/`DEPTH_MAX`) or a file exceeded `READ_BYTES_MAX`.
    pub complete: bool,
    /// Resolved theme written to the frontmatter.
    pub theme: &'static str,
    /// Resolved sort order used.
    pub sort: VaultSort,
    /// Counts of excluded files.
    pub excluded: VaultExclusions,
    /// Total PII preflight findings reported by `inspect_presentation_pii`.
    pub pii_warnings: usize,
    /// Count of sensitive numeric pattern hits reported by `inspect_presentation_pii`.
    pub pii_sensitive_hits: usize,
    /// Sanitized finding locations/kinds (no raw sensitive text).
    pub pii_findings: Vec<VaultPiiFinding>,
}

/// Whether `path` matches a sensitive filename pattern that must never be included in a deck.
pub fn is_sensitive_path(path: &str) -> bool {
    const SENSITIVE_SUBSTRINGS: [&str; 8] = [
        "secret",
        "credential",
        "password",
        "passwd",
        "token",
        "apikey",
        "api_key",
        "private_key",
    ];
    const SENSITIVE_EXTS: [&str; 5] = [".key", ".pem", ".p12", ".pfx", ".kdbx"];

    for part in path.split('/') {
        let lower = part.to_ascii_lowercase();
        if lower.starts_with(".env") || lower.starts_with('.') {
            return true;
        }
        if SENSITIVE_EXTS.iter().any(|ext| lower.ends_with(ext)) {
            return true;
        }
        if SENSITIVE_SUBSTRINGS.iter().any(|word| lower.contains(word)) {
            return true;
        }
    }
    false
}

/// Whether `path` is a Markdown note candidate eligible to be read for Vault generation
/// (non-hidden `.md`, non-sensitive; `index.md` is read only for cover metadata, `log.md` is skipped).
pub fn is_eligible_markdown_candidate(path: &str) -> bool {
    if !name_has_ext(path, EXT_MD) || is_sensitive_path(path) {
        return false;
    }
    let file_name = path.rsplit('/').next().unwrap_or(path);
    !file_name.eq_ignore_ascii_case("log.md")
}

#[derive(Clone, Debug, Default)]
struct CoverMeta {
    title: Option<String>,
    subtitle: Option<String>,
    author: Option<String>,
    theme: Option<String>,
}

#[derive(Clone, Debug)]
struct ParsedNote {
    path: String,
    title: String,
    okf_type: Option<String>,
    date: Option<String>,
    bullets: Vec<String>,
    related_paths: Vec<String>,
}

/// Generate a deterministic Marp Markdown presentation from any [`FolderSource`].
pub fn generate_deck(source: &dyn FolderSource, options: &VaultOptions) -> Result<VaultDeckResult, Refused> {
    if options.max_slides == 0 || options.max_slides > MAX_SLIDES_LIMIT {
        return Err((
            "invalid_argument",
            format!("max_slides must be between 1 and {MAX_SLIDES_LIMIT}"),
        ));
    }
    let explicit_theme = match options.theme.as_deref() {
        Some(t) if !t.trim().is_empty() => Some(validate_theme(t)?),
        _ => None,
    };

    let (all_files, scan_complete) = source.scan();
    let mut complete = scan_complete;
    let mut excluded = VaultExclusions::default();
    let mut cover = CoverMeta::default();
    let mut notes: Vec<ParsedNote> = Vec::new();
    let mut okf_types: BTreeMap<String, String> = BTreeMap::new();

    for raw_path in all_files.iter().take(FILES_MAX) {
        // Sensitive names/extensions (`.key`, `.pem`, `*secret*`, `*credential*`, etc.) are rejected and counted before any read.
        if is_sensitive_path(raw_path) {
            excluded.sensitive += 1;
            continue;
        }
        // Only inspect `.md` files; non-Markdown files (images, PDFs, sqlite, etc.) are never read.
        if !name_has_ext(raw_path, EXT_MD) {
            continue;
        }
        let file_name = raw_path.rsplit('/').next().unwrap_or(raw_path);
        if file_name.eq_ignore_ascii_case("log.md") {
            continue;
        }

        let relative = match folder::resolve(source, raw_path, None) {
            Ok(rel) => rel,
            Err(_) => continue,
        };
        match source.entry(&relative) {
            Ok(Entry::File(size)) if size > READ_BYTES_MAX => {
                complete = false;
                excluded.oversized += 1;
                continue;
            }
            Ok(Entry::File(_)) => {}
            _ => continue,
        }
        let bytes = match source.bytes(&relative) {
            Ok(b) => b,
            Err(_) => continue,
        };
        if bytes.len() as u64 > READ_BYTES_MAX {
            complete = false;
            excluded.oversized += 1;
            continue;
        }
        if bytes.contains(&0) {
            excluded.binary += 1;
            continue;
        }

        let text = normalize_text(&bytes);
        let okf_map = ibis_formats::okf::concept(&relative, &text)
            .ok()
            .flatten()
            .and_then(|v| match v {
                Value::Object(m) => Some(m),
                _ => None,
            });
        let (fm, body) = parse_frontmatter_tolerant(&text, okf_map);

        let is_draft = fm_bool(&fm, "draft") == Some(true) || fm_bool(&fm, "publish") == Some(false);
        let is_private = fm_bool(&fm, "private") == Some(true);

        // Root `index.md` contributes optional cover metadata only (never becomes a note slide).
        if file_name.eq_ignore_ascii_case("index.md") {
            if relative.eq_ignore_ascii_case("index.md") && !is_draft && !is_private {
                cover = extract_cover_meta(&fm, body);
            }
            continue;
        }

        if is_private {
            excluded.private += 1;
            continue;
        }
        if is_draft {
            excluded.draft += 1;
            continue;
        }
        // Skip existing Marp presentation decks via the single canonical detector (`marp::is_marp`)
        // so regenerating `output_path` inside the Vault is idempotent.
        if ibis_formats::marp::is_marp(&bytes) {
            continue;
        }

        let okf_type = fm_str(&fm, "type");
        if let Some(ref kind) = okf_type {
            okf_types.insert(relative.clone(), kind.clone());
        }

        let title = fm_str(&fm, "title")
            .or_else(|| first_h1_heading(body))
            .unwrap_or_else(|| humanize_stem(&relative));
        let date = fm_str(&fm, "date")
            .or_else(|| fm_str(&fm, "updated"))
            .or_else(|| fm_str(&fm, "created"));
        let summary = fm_str(&fm, "summary").or_else(|| fm_str(&fm, "description"));

        let related_paths = extract_resolved_wikilinks(&all_files, scan_complete, &relative, body);
        let bullets = extract_slide_bullets(body, summary.as_deref());

        notes.push(ParsedNote {
            path: relative,
            title: truncate_chars(&sanitize_inline(&title), MAX_TITLE_CHARS),
            okf_type,
            date,
            bullets,
            related_paths,
        });
    }

    // Apply `query` using `ibis_formats::okf::query_matches` (identical semantics to `app_list_folder_files`).
    let query = options.query.trim();
    if !query.is_empty() {
        notes.retain(|n| ibis_formats::okf::query_matches(&okf_types, &n.path, query));
    }

    if notes.is_empty() {
        return Err((
            "no_markdown_files",
            "no eligible Markdown notes were found in the folder".to_string(),
        ));
    }

    // Build path -> title lookup from matched eligible notes so `Related:` links stay inside the filtered set
    // and never leak draft/private/sensitive filenames.
    let title_by_path: BTreeMap<String, String> =
        notes.iter().map(|n| (n.path.clone(), n.title.clone())).collect();

    // Deterministic sort (always tie-broken by relative UTF-8 path).
    match options.sort {
        VaultSort::Path => notes.sort_by(|a, b| a.path.cmp(&b.path)),
        VaultSort::Title => notes.sort_by(|a, b| {
            a.title
                .to_lowercase()
                .cmp(&b.title.to_lowercase())
                .then_with(|| a.path.cmp(&b.path))
        }),
        VaultSort::Date => notes.sort_by(|a, b| {
            a.date
                .is_none()
                .cmp(&b.date.is_none())
                .then_with(|| a.date.cmp(&b.date))
                .then_with(|| a.path.cmp(&b.path))
        }),
    }

    let total_matching = notes.len();
    let cover_slides = usize::from(options.max_slides >= 2);
    // Include an overview/agenda slide only when it does not displace any note slide.
    let agenda_slides = usize::from(
        options.max_slides >= 4
            && total_matching >= 2
            && total_matching + 2 <= options.max_slides,
    );
    let note_budget = options.max_slides.saturating_sub(cover_slides + agenda_slides);
    let included_count = total_matching.min(note_budget);
    let truncated = total_matching.saturating_sub(included_count);
    let included_notes = &notes[..included_count];

    let theme = explicit_theme.unwrap_or_else(|| {
        cover
            .theme
            .as_deref()
            .and_then(|t| validate_theme(t).ok())
            .unwrap_or("default")
    });

    let deck_title = options
        .title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| cover.title.clone())
        .unwrap_or_else(|| "Vault Presentation".to_string());
    let deck_title = truncate_chars(&sanitize_inline(&deck_title), MAX_TITLE_CHARS);

    let markdown = render_marp_markdown(
        &deck_title,
        &cover,
        theme,
        query,
        cover_slides > 0,
        agenda_slides > 0,
        included_notes,
        total_matching,
        &title_by_path,
    );

    let opened = ibis_formats::marp::open(markdown.as_bytes(), None)
        .map_err(|e| ("internal", format!("generated Marp deck failed to open: {e}")))?;

    let pii_report = inspect_presentation_pii(&opened.presentation);
    let pii_findings: Vec<VaultPiiFinding> = pii_report
        .findings
        .iter()
        .map(|f| VaultPiiFinding {
            kind: match f.kind {
                PiiFindingKind::HiddenSlide => "hidden_slide",
                PiiFindingKind::SpeakerNotes => "speaker_notes",
                PiiFindingKind::SlideComment => "slide_comment",
                PiiFindingKind::HiddenWorksheet => "hidden_worksheet",
                PiiFindingKind::SensitiveNumericPattern => "sensitive_numeric_pattern",
                PiiFindingKind::DocumentComment => "document_comment",
            },
            location: f.location.clone(),
        })
        .collect();

    let slide_count = opened.presentation.slides.len();
    let sources = included_notes.iter().map(|n| n.path.clone()).collect();

    Ok(VaultDeckResult {
        markdown,
        opened,
        slide_count,
        sources,
        total_matching,
        truncated,
        complete,
        theme,
        sort: options.sort,
        excluded,
        pii_warnings: pii_report.findings.len(),
        pii_sensitive_hits: pii_report.sensitive_pattern_hits,
        pii_findings,
    })
}

/// Parse `pptx_add_slides_from_folder` tool arguments into [`VaultOptions`] (single parser shared by MCP and browser host).
pub fn parse_options(args: &Value) -> Result<VaultOptions, Refused> {
    let Some(map) = args.as_object() else {
        return Err(("invalid_argument", "the arguments are not an object".to_string()));
    };
    const ALLOWED: [&str; 9] = [
        "folder",
        "output_path",
        "overwrite",
        "query",
        "max_slides",
        "theme",
        "sort",
        "title",
        "expected_revision",
    ];
    for key in map.keys() {
        if !ALLOWED.contains(&key.as_str()) {
            return Err(("invalid_argument", format!("unknown argument: {key}")));
        }
    }
    let opt_str = |key: &str| -> Result<Option<&str>, Refused> {
        match map.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) => Ok(Some(s.as_str())),
            Some(_) => Err(("invalid_argument", format!("{key} must be a string"))),
        }
    };
    let query = opt_str("query")?.unwrap_or("").to_string();
    let max_slides = match map.get("max_slides") {
        None | Some(Value::Null) => DEFAULT_MAX_SLIDES,
        Some(v) => {
            let n = v
                .as_u64()
                .ok_or_else(|| ("invalid_argument", format!("max_slides must be an integer between 1 and {MAX_SLIDES_LIMIT}")))?;
            if n == 0 || n > MAX_SLIDES_LIMIT as u64 {
                return Err((
                    "invalid_argument",
                    format!("max_slides must be between 1 and {MAX_SLIDES_LIMIT}"),
                ));
            }
            n as usize
        }
    };
    let theme = match opt_str("theme")? {
        Some(raw) if !raw.trim().is_empty() => Some(validate_theme(raw)?.to_string()),
        _ => None,
    };
    let sort = match opt_str("sort")? {
        Some(raw) => VaultSort::parse(raw)?,
        None => VaultSort::Path,
    };
    let title = opt_str("title")?.map(str::to_string);
    Ok(VaultOptions {
        query,
        max_slides,
        theme,
        sort,
        title,
    })
}

/// Convert [`VaultDeckResult`] metadata to the MCP tool JSON payload (`returns_content: false`).
pub fn result_metadata_json(
    result: &VaultDeckResult,
    document_id: Option<&str>,
    output_path: Option<&str>,
) -> Value {
    let findings: Vec<Value> = result
        .pii_findings
        .iter()
        .map(|f| json!({ "kind": f.kind, "location": f.location }))
        .collect();
    let mut map = serde_json::Map::new();
    if let Some(id) = document_id {
        map.insert("document_id".into(), Value::String(id.to_string()));
    }
    map.insert("kind".into(), Value::String("pptx".to_string()));
    if let Some(path) = output_path {
        map.insert("path".into(), Value::String(path.to_string()));
    }
    map.insert("slide_count".into(), json!(result.slide_count));
    map.insert("notes_included".into(), json!(result.sources.len()));
    map.insert("total_matching".into(), json!(result.total_matching));
    map.insert("truncated".into(), json!(result.truncated));
    map.insert("complete".into(), json!(result.complete));
    map.insert("theme".into(), json!(result.theme));
    map.insert("sort".into(), json!(result.sort.as_str()));
    map.insert("sources".into(), json!(result.sources));
    map.insert(
        "excluded".into(),
        json!({
            "draft": result.excluded.draft,
            "private": result.excluded.private,
            "sensitive": result.excluded.sensitive,
            "binary": result.excluded.binary,
            "oversized": result.excluded.oversized,
        }),
    );
    map.insert("pii_warnings".into(), json!(result.pii_warnings));
    map.insert("pii_sensitive_hits".into(), json!(result.pii_sensitive_hits));
    map.insert("pii_findings".into(), Value::Array(findings));
    map.insert("bytes".into(), json!(result.markdown.len()));
    Value::Object(map)
}

#[allow(clippy::too_many_arguments)]
fn render_marp_markdown(
    deck_title: &str,
    cover: &CoverMeta,
    theme: &str,
    query: &str,
    include_cover: bool,
    include_agenda: bool,
    notes: &[ParsedNote],
    total_matching: usize,
    title_by_path: &BTreeMap<String, String>,
) -> String {
    let mut out = String::new();
    out.push_str("---\n");
    out.push_str("marp: true\n");
    out.push_str(&format!("theme: {theme}\n"));
    out.push_str("paginate: true\n");
    out.push_str("---\n\n");

    let mut need_sep = false;

    if include_cover {
        out.push_str("<!-- _layout: cover -->\n");
        out.push_str(&format!("# {deck_title}\n\n"));
        let subtitle = if let Some(sub) = cover.subtitle.as_deref().filter(|s| !s.is_empty()) {
            truncate_chars(&sanitize_inline(sub), MAX_BULLET_CHARS)
        } else if !query.is_empty() {
            format!("Notes: {} (filter: {})", total_matching, sanitize_inline(query))
        } else {
            format!("Notes: {total_matching}")
        };
        out.push_str(&subtitle);
        if let Some(author) = cover.author.as_deref().filter(|s| !s.is_empty()) {
            out.push_str(" — ");
            out.push_str(&truncate_chars(&sanitize_inline(author), 48));
        }
        out.push('\n');
        need_sep = true;
    }

    if include_agenda {
        if need_sep {
            out.push_str("\n---\n\n");
        }
        out.push_str("# Overview\n\n");
        for note in notes.iter().take(MAX_AGENDA_ITEMS) {
            if let Some(ref kind) = note.okf_type {
                out.push_str(&format!("- {} ({})\n", note.title, sanitize_inline(kind)));
            } else {
                out.push_str(&format!("- {}\n", note.title));
            }
        }
        if notes.len() > MAX_AGENDA_ITEMS {
            out.push_str(&format!("- ... (+{} more)\n", notes.len() - MAX_AGENDA_ITEMS));
        }
        need_sep = true;
    }

    for note in notes {
        if need_sep {
            out.push_str("\n---\n\n");
        }
        out.push_str(&format!("# {}\n\n", note.title));

        let mut emitted = 0usize;
        if let Some(ref kind) = note.okf_type {
            let tag = sanitize_inline(kind);
            if !tag.is_empty() {
                out.push_str(&format!("- Type: {tag}\n"));
                emitted += 1;
            }
        }

        let related_line = format_related_line(&note.related_paths, title_by_path);
        let body_budget = MAX_BULLETS_PER_SLIDE
            .saturating_sub(emitted)
            .saturating_sub(usize::from(related_line.is_some()));

        for bullet in note.bullets.iter().take(body_budget) {
            out.push_str(&format!("- {bullet}\n"));
            emitted += 1;
        }

        if let Some(related) = related_line {
            out.push_str(&format!("- {related}\n"));
            emitted += 1;
        }

        if emitted == 0 {
            out.push_str(&format!("- Source: {}\n", sanitize_inline(&note.path)));
        }

        need_sep = true;
    }

    out
}

fn format_related_line(
    related_paths: &[String],
    title_by_path: &BTreeMap<String, String>,
) -> Option<String> {
    if related_paths.is_empty() {
        return None;
    }
    let mut labels: Vec<String> = Vec::new();
    for path in related_paths.iter().take(MAX_WIKI_LINKS_PER_NOTE) {
        // Only surface links whose target is an eligible (non-draft, non-private, non-sensitive) note.
        let Some(label) = title_by_path.get(path) else { continue };
        if !labels.contains(label) {
            labels.push(label.clone());
            if labels.len() >= 3 {
                break;
            }
        }
    }
    if labels.is_empty() {
        return None;
    }
    Some(truncate_chars(
        &format!("Related: {}", labels.join(", ")),
        MAX_BULLET_CHARS,
    ))
}

fn normalize_text(bytes: &[u8]) -> String {
    let raw = String::from_utf8_lossy(bytes);
    let no_bom = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    if no_bom.contains('\r') {
        no_bom.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        no_bom.to_string()
    }
}

/// Parse optional YAML frontmatter without ever failing on broken or unclosed YAML (T27).
/// Reuses `okf::concept`'s parsed YAML map when available, with a tolerant scalar parser for
/// non-OKF notes and partially malformed frontmatter.
fn parse_frontmatter_tolerant<'a>(
    text: &'a str,
    okf_map: Option<Map<String, Value>>,
) -> (Map<String, Value>, &'a str) {
    let Some(after_open) = text.strip_prefix("---\n") else {
        return (Map::new(), text);
    };
    let mut offset = 0usize;
    for line in after_open.split_inclusive('\n') {
        if offset > MAX_FRONTMATTER_BYTES {
            // Unbounded/unclosed frontmatter: treat whole document as body.
            return (Map::new(), text);
        }
        let trimmed = line.trim_end_matches('\n').trim();
        if trimmed == "---" || trimmed == "..." {
            let yaml_block = &after_open[..offset];
            let body = &after_open[offset + line.len()..];
            let map = okf_map.unwrap_or_else(|| parse_loose_frontmatter(yaml_block));
            return (map, body);
        }
        offset += line.len();
    }
    // Unclosed `---`: keep full text (minus leading `---` line) as body so content is not lost.
    (Map::new(), after_open)
}

fn parse_loose_frontmatter(yaml: &str) -> Map<String, Value> {
    let mut map = Map::new();
    for line in yaml.lines().take(256) {
        if line.starts_with([' ', '\t', '#']) {
            continue;
        }
        let Some((k, v)) = line.split_once(':') else { continue };
        let key = k.trim();
        if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
            continue;
        }
        let raw = ibis_formats::marp::parse::scalar(v);
        let val = match raw.to_ascii_lowercase().as_str() {
            "true" => Value::Bool(true),
            "false" => Value::Bool(false),
            _ => Value::String(raw),
        };
        map.insert(key.to_string(), val);
    }
    map
}

fn fm_str(fm: &Map<String, Value>, key: &str) -> Option<String> {
    match fm.get(key)? {
        Value::String(s) => {
            let t = s.trim();
            (!t.is_empty()).then(|| t.to_string())
        }
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn fm_bool(fm: &Map<String, Value>, key: &str) -> Option<bool> {
    match fm.get(key)? {
        Value::Bool(b) => Some(*b),
        Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "true" | "yes" => Some(true),
            "false" | "no" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

fn extract_cover_meta(fm: &Map<String, Value>, body: &str) -> CoverMeta {
    CoverMeta {
        title: fm_str(fm, "title").or_else(|| first_h1_heading(body)),
        subtitle: fm_str(fm, "subtitle").or_else(|| fm_str(fm, "description")),
        author: fm_str(fm, "author"),
        theme: fm_str(fm, "theme"),
    }
}

fn first_h1_heading(body: &str) -> Option<String> {
    let mut in_fence = false;
    for line in body.lines().take(MAX_LINES_PER_NOTE) {
        let trimmed = line.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("# ") {
            let heading = clean_markdown_inline(rest);
            if !heading.is_empty() {
                return Some(heading);
            }
        }
    }
    None
}

fn humanize_stem(path: &str) -> String {
    let file = path.rsplit('/').next().unwrap_or(path);
    let stem = if name_has_ext(file, EXT_MD) {
        &file[..file.len() - EXT_MD.len() - 1]
    } else {
        file
    };
    stem.replace(['_', '-'], " ").trim().to_string()
}

fn extract_resolved_wikilinks(
    all_files: &[String],
    complete: bool,
    from: &str,
    body: &str,
) -> Vec<String> {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut in_fence = false;
    for line in body.lines().take(MAX_LINES_PER_NOTE) {
        let trimmed = line.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let mut rest = line;
        let mut hops = 0usize;
        while let Some(start) = rest.find("[[") {
            hops += 1;
            if hops > 64 || seen.len() >= MAX_WIKI_LINKS_PER_NOTE {
                break;
            }
            let after = &rest[start + 2..];
            let Some(end) = after.find("]]") else { break };
            let raw_link = format!("[[{}]]", &after[..end]);
            if let Ok(resolved) = ibis_formats::okf::reference_path(all_files, complete, from, &raw_link) {
                if resolved != from && is_eligible_markdown_candidate(&resolved) {
                    seen.insert(resolved);
                }
            }
            rest = &after[end + 2..];
        }
        if seen.len() >= MAX_WIKI_LINKS_PER_NOTE {
            break;
        }
    }
    seen.into_iter().collect()
}

fn extract_slide_bullets(body: &str, summary: Option<&str>) -> Vec<String> {
    let mut bullets: Vec<String> = Vec::new();
    if let Some(sum) = summary {
        let cleaned = truncate_chars(&clean_markdown_inline(sum), MAX_BULLET_CHARS);
        if !cleaned.is_empty() {
            bullets.push(cleaned);
        }
    }

    let mut in_fence = false;
    let mut first_h1_skipped = false;
    for line in body.lines().take(MAX_LINES_PER_NOTE) {
        if bullets.len() >= MAX_BULLETS_PER_SLIDE {
            break;
        }
        let trimmed = line.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence || trimmed.is_empty() {
            continue;
        }
        // Skip thematic breaks, HTML comments, and Markdown table rules.
        if is_thematic_break(trimmed) || trimmed.starts_with("<!--") || trimmed.starts_with('|') {
            continue;
        }
        if trimmed.starts_with("# ") && !first_h1_skipped {
            first_h1_skipped = true;
            continue;
        }
        let candidate = if let Some(rest) = strip_heading_prefix(trimmed) {
            clean_markdown_inline(rest)
        } else if let Some(rest) = strip_list_prefix(trimmed) {
            clean_markdown_inline(rest)
        } else if let Some(rest) = trimmed.strip_prefix("> ") {
            clean_markdown_inline(rest)
        } else {
            clean_markdown_inline(trimmed)
        };
        let candidate = truncate_chars(&candidate, MAX_BULLET_CHARS);
        if !candidate.is_empty() && !bullets.contains(&candidate) {
            bullets.push(candidate);
        }
    }
    bullets
}

fn is_thematic_break(trimmed: &str) -> bool {
    let chars: Vec<char> = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
    chars.len() >= 3 && (chars.iter().all(|&c| c == '-') || chars.iter().all(|&c| c == '*') || chars.iter().all(|&c| c == '_'))
}

fn strip_heading_prefix(line: &str) -> Option<&str> {
    let hashes = line.bytes().take_while(|&b| b == b'#').count();
    if (2..=6).contains(&hashes) && line.as_bytes().get(hashes) == Some(&b' ') {
        Some(&line[hashes + 1..])
    } else {
        None
    }
}

fn strip_list_prefix(line: &str) -> Option<&str> {
    if let Some(rest) = line
        .strip_prefix("- ")
        .or_else(|| line.strip_prefix("* "))
        .or_else(|| line.strip_prefix("+ "))
    {
        // Strip GFM task checkbox if present.
        let rest = rest
            .strip_prefix("[ ] ")
            .or_else(|| rest.strip_prefix("[x] "))
            .or_else(|| rest.strip_prefix("[X] "))
            .unwrap_or(rest);
        return Some(rest);
    }
    let digits = line.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits > 0 && digits <= 3 {
        let rest = &line[digits..];
        if let Some(after) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
            return Some(after);
        }
    }
    None
}

/// Convert inline Markdown & Wiki links into plain readable single-line text safe inside Marp bullets.
fn clean_markdown_inline(raw: &str) -> String {
    let bounded = bounded_utf8_prefix(raw, MAX_INLINE_BYTES);
    let mut s = String::with_capacity(bounded.len().min(MAX_INLINE_BYTES));
    let mut rest = bounded;
    let mut guard = 0usize;
    while let Some(start) = rest.find("[[") {
        guard += 1;
        if guard > 64 {
            break;
        }
        s.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("]]") else {
            s.push_str("[[");
            rest = after;
            break;
        };
        let inner = &after[..end];
        let display = match inner.split_once('|') {
            Some((_, alias)) if !alias.trim().is_empty() => alias.trim(),
            _ => inner.split('#').next().unwrap_or(inner).rsplit('/').next().unwrap_or(inner).trim(),
        };
        s.push_str(display);
        rest = &after[end + 2..];
    }
    s.push_str(rest);
    sanitize_inline(&s)
}

/// Sanitize text so it can never break Marp syntax (`---`, `<!--`, newlines, control chars).
fn sanitize_inline(raw: &str) -> String {
    let bounded = bounded_utf8_prefix(raw, MAX_INLINE_BYTES);
    let mut out = String::with_capacity(bounded.len().min(MAX_INLINE_BYTES));
    let mut prev_space = false;
    for ch in bounded.chars() {
        if ch == '\n' || ch == '\r' || ch == '\t' || ch.is_control() {
            if !prev_space && !out.is_empty() {
                out.push(' ');
                prev_space = true;
            }
            continue;
        }
        if ch == ' ' {
            if !prev_space && !out.is_empty() {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    let cleaned = out.trim().replace("<!--", "").replace("-->", "");
    if is_thematic_break(&cleaned) {
        String::new()
    } else {
        cleaned
    }
}

fn bounded_utf8_prefix(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
