// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! MS-OVBA `vbaProject.bin` reader and auto-macro (`Workbook_Open` / `Auto_Open`) eligibility
//! resolver hosted inside `ibis-vba-runtime` (GitHub issue #252).

use std::collections::HashSet;
use std::io::{Cursor, Read};

use crate::protocol::{ModuleSpec, ProjectSummary};

const MAX_PROJECT_BYTES: usize = 32 * 1024 * 1024;
const MAX_MODULES: usize = 256;
const MAX_SOURCE_BYTES: usize = 16 * 1024 * 1024;

/// Parsed VBA module ready for execution in `ibis-vba`.
#[derive(Clone, Debug)]
pub(crate) struct ParsedProjectModule {
    pub(crate) name: String,
    pub(crate) kind: String,
    pub(crate) source: String,
    pub(crate) compiled: ibis_vba::Module,
}

/// Read an MS-OVBA `vbaProject.bin` CFB container safely (bounded size, validates CFB first).
pub(crate) fn read_vba_project(bytes: &[u8]) -> Result<Vec<ModuleSpec>, String> {
    if bytes.is_empty() || bytes.len() > MAX_PROJECT_BYTES {
        return Err("VBA project is empty or exceeds the import size limit".to_owned());
    }
    // Validate the outer CFB container first so malformed blobs never panic inside `ovba`.
    let mut cfb = cfb::CompoundFile::open(Cursor::new(bytes))
        .map_err(|e| format!("invalid vbaProject.bin compound file: {e}"))?;

    // Check `/PROJECT` stream metadata (if present) for Document/Class/Module classification.
    let project_meta = read_optional_stream(&mut cfb, "/PROJECT", 2 * 1024 * 1024)?;

    let owned = bytes.to_vec();
    let project = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        ovba::open_project(owned)
    }))
    .map_err(|_| "malformed VBA project directory".to_owned())?
    .map_err(|e| format!("failed to parse VBA project: {e}"))?;

    if project.modules.len() > MAX_MODULES {
        return Err("VBA project exceeds module count limit".to_owned());
    }

    let kind_map = decode_project_kinds(&project_meta, project.information.code_page);
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(project.modules.len());
    let mut total_source = 0usize;

    for module in &project.modules {
        let lower = module.name.to_ascii_lowercase();
        if !seen.insert(lower.clone()) {
            return Err(format!("duplicate VBA module name '{}'", module.name));
        }
        let source = project
            .module_source(&module.name)
            .map_err(|e| format!("failed to extract module '{}': {e}", module.name))?;
        total_source = total_source.saturating_add(source.len());
        if total_source > MAX_SOURCE_BYTES {
            return Err("VBA project total source exceeds safety limit".to_owned());
        }
        let kind = if matches!(module.module_type, ovba::ModuleType::Procedural) {
            "standard".to_owned()
        } else if lower == "thisworkbook" {
            "workbook".to_owned()
        } else if let Some(k) = kind_map.get(&lower) {
            k.clone()
        } else {
            "class".to_owned()
        };
        out.push(ModuleSpec {
            name: module.name.clone(),
            kind,
            source,
        });
    }
    Ok(out)
}

fn read_optional_stream(
    cfb: &mut cfb::CompoundFile<Cursor<&[u8]>>,
    path: &str,
    limit: usize,
) -> Result<Vec<u8>, String> {
    if !cfb.exists(path) {
        return Ok(Vec::new());
    }
    let stream = cfb
        .open_stream(path)
        .map_err(|e| format!("failed to open {path}: {e}"))?;
    let mut buf = Vec::new();
    stream
        .take((limit + 1) as u64)
        .read_to_end(&mut buf)
        .map_err(|e| format!("failed to read {path}: {e}"))?;
    if buf.len() > limit {
        return Err(format!("VBA stream {path} exceeds size limit"));
    }
    Ok(buf)
}

fn decode_project_kinds(
    raw: &[u8],
    code_page: u16,
) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    if raw.is_empty() {
        return map;
    }
    let text = codepage::to_encoding(code_page)
        .map(|enc| enc.decode_without_bom_handling(raw).0.into_owned())
        .unwrap_or_else(|| String::from_utf8_lossy(raw).into_owned());
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("Document=") {
            let name = rest.split('/').next().unwrap_or(rest).trim();
            let lower = name.to_ascii_lowercase();
            let kind = if lower == "thisworkbook" {
                "workbook"
            } else {
                "worksheet"
            };
            map.insert(lower, kind.to_owned());
        } else if let Some(rest) = line.strip_prefix("Class=") {
            map.insert(rest.trim().to_ascii_lowercase(), "class".to_owned());
        } else if let Some(rest) = line.strip_prefix("Module=") {
            map.insert(rest.trim().to_ascii_lowercase(), "standard".to_owned());
        }
    }
    map
}

/// Compile a list of [`ModuleSpec`] entries and resolve eligible auto-macros (`Workbook_Open`,
/// `Auto_Open`).
pub(crate) fn compile_modules(
    specs: &[ModuleSpec],
) -> Result<(Vec<ParsedProjectModule>, ProjectSummary), String> {
    // limit-ok: specs count bounded by MAX_MODULES (256)
    let mut parsed = Vec::with_capacity(specs.len());
    let mut summary = ProjectSummary::default();
    let mut auto_open_hits: Vec<String> = Vec::new();

    for spec in specs {
        let cleaned = strip_vba_attributes(&spec.source);
        let compiled = ibis_vba::parse_module(&cleaned)
            .map_err(|e| format!("{}: {e}", spec.name))?;
        summary.modules.push(spec.name.clone());

        let is_workbook = spec.kind.eq_ignore_ascii_case("workbook")
            || spec.name.eq_ignore_ascii_case("thisworkbook");
        let is_standard = spec.kind.eq_ignore_ascii_case("standard");

        if is_workbook && has_eligible_zero_arg_sub(&cleaned, "workbook_open", true) {
            summary.has_workbook_open = true;
        }
        if is_standard && has_eligible_zero_arg_sub(&cleaned, "auto_open", false) {
            auto_open_hits.push(spec.name.clone());
        }

        parsed.push(ParsedProjectModule {
            name: spec.name.clone(),
            kind: spec.kind.clone(),
            source: cleaned,
            compiled,
        });
    }

    match auto_open_hits.len() {
        0 => {}
        1 => summary.auto_open_module = Some(auto_open_hits[0].clone()),
        _ => summary.auto_open_ambiguous = true,
    }

    Ok((parsed, summary))
}

/// Strip MS-OVBA file-header `Attribute VB_*` lines that are not part of runnable module body.
pub(crate) fn strip_vba_attributes(source: &str) -> String {
    // limit-ok: source already validated against MAX_SOURCE_BYTES
    let mut out = String::with_capacity(source.len());
    for line in source.lines() {
        let trimmed = line.trim();
        if trimmed.len() >= 10 && trimmed[..10].eq_ignore_ascii_case("attribute ") {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// Check whether `source` declares a zero-argument `Sub <target>()` (for `Auto_Open`, must NOT be
/// `Private`; for `Workbook_Open`, Excel allows both `Private Sub Workbook_Open()` and `Sub`).
fn has_eligible_zero_arg_sub(source: &str, target_lower: &str, allow_private: bool) -> bool {
    for raw in source.lines() {
        let line = raw.split('\'').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        let rest = if let Some(r) = lower.strip_prefix("public sub ") {
            r
        } else if let Some(r) = lower.strip_prefix("sub ") {
            r
        } else if allow_private {
            if let Some(r) = lower.strip_prefix("private sub ") {
                r
            } else {
                continue;
            }
        } else {
            continue;
        };
        let rest = rest.trim_start();
        let Some(after_name) = rest.strip_prefix(target_lower) else {
            continue;
        };
        let after_name = after_name.trim_start();
        if after_name.starts_with("()") || after_name.is_empty() {
            return true;
        }
        if let Some(inside) = after_name.strip_prefix('(').and_then(|s| s.split(')').next())
            && inside.trim().is_empty() {
                return true;
            }
    }
    false
}
