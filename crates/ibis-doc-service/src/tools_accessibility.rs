// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Unified MCP accessibility tools (#417 D15 / L3 / P1 / T19 / T28):
//! - `docx_list_accessibility_issues`
//! - `xlsx_list_accessibility_issues`
//! - `pptx_list_accessibility_issues`
//! - `app_get_pdf_ua_report`
//!
//! Document lint tools share the single rule engine in `ibis_formats::accessibility`;
//! PDF/UA inspection shares the single engine in `ibis_pdf::pdfua` and JSON formatter
//! [`pdf_ua_report_json`] with CLI `ibisOffice --check pdf-ua`.

use ibis_formats::accessibility::{
    AccessibilityIssue, AccessibilityReport, IssueLocation, check_docx_accessibility,
    check_pptx_accessibility, check_xlsx_accessibility,
};
use ibis_formats::{Kind, document_types};
use ibis_pdf::{ErrorKind as PdfErrorKind, PdfUaReport, inspect_pdf_ua};
use serde_json::{Value, json};

use crate::catalog::{Access, Tool, document_id, integer, object, string};
use crate::error::ToolError;
use crate::paths;
use crate::service::{Args, Service, page};
use crate::tools_app::read_bounded_file;
use crate::tools_docx::flow_of;
use crate::tools_pptx::presentation_of;

fn list_schema() -> Value {
    object(
        &[
            document_id(),
            ("offset", integer("The first issue index (0-based).")),
            ("limit", integer("Maximum number of issues to return.")),
        ],
        &["document_id"],
    )
}

fn pdf_ua_schema() -> Value {
    object(
        &[
            ("document_id", string("The window's PDF (w and a number, from app_list_window_documents).")),
            ("path", string("Path to a .pdf file under an allowed folder.")),
        ],
        &[],
    )
}

pub(crate) fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "docx_list_accessibility_issues",
            description: "List WCAG 2.1 AA accessibility issues of a DOCX document (missing or placeholder alt text, heading hierarchy, ambiguous/raw/color-only links, table headers/complexity, text/border contrast, consecutive empty paragraphs, missing title/language).",
            access: Access::Read,
            returns_content: true,
            schema: &list_schema,
            run: list_docx_accessibility_issues,
        },
        Tool {
            name: "xlsx_list_accessibility_issues",
            description: "List WCAG 2.1 AA accessibility issues of an XLSX workbook (missing or placeholder alt text, default sheet names, table headers, ambiguous/raw/color-only links, text/border contrast, missing title/language).",
            access: Access::Read,
            returns_content: true,
            schema: &list_schema,
            run: list_xlsx_accessibility_issues,
        },
        Tool {
            name: "pptx_list_accessibility_issues",
            description: "List WCAG 2.1 AA accessibility issues of a PPTX presentation (missing/duplicate slide titles, missing or placeholder alt text, table headers/complexity, ambiguous/raw/color-only links, text/stroke contrast, missing media captions, reading order, missing title/language).",
            access: Access::Read,
            returns_content: true,
            schema: &list_schema,
            run: list_pptx_accessibility_issues,
        },
        Tool {
            name: "app_get_pdf_ua_report",
            description: "Inspect a PDF for the 8 PDF/UA (ISO 14289-1) structural and metadata requirements (/Lang, /MarkInfo /Marked, /StructTreeRoot, /ViewerPreferences /DisplayDocTitle, /Outlines, /Info /Title, XMP pdfuaid:part, XMP dc:title). Give `document_id` for a PDF open in a running ibisOffice window, or `path` for a .pdf under an allowed folder.",
            access: Access::Read,
            returns_content: true,
            schema: &pdf_ua_schema,
            run: get_pdf_ua_report,
        },
    ]
}

fn location_json(loc: &IssueLocation) -> Value {
    match loc {
        IssueLocation::Docx { part, pos } => json!({
            "kind": "docx",
            "part": part.as_str(),
            "paragraph_id": pos.para,
            "offset": pos.offset,
        }),
        IssueLocation::Xlsx { sheet_index, sheet_name, shape_id, cell, .. } => json!({
            "kind": "xlsx",
            "sheet_index": sheet_index,
            "sheet": sheet_name,
            "row": cell.map(|(r, _)| r),
            "column": cell.map(|(_, c)| c),
            "shape_id": shape_id.map(|s| s.0),
        }),
        IssueLocation::Pptx { slide_index, shape_id, .. } => json!({
            "kind": "pptx",
            "slide": slide_index + 1,
            "shape_id": shape_id.map(|s| s.0),
        }),
        IssueLocation::DocumentMetadata => json!({
            "kind": "document_metadata",
        }),
    }
}

fn issue_json(issue: &AccessibilityIssue) -> Value {
    let mut obj = json!({
        "rule_id": issue.rule.id(),
        "severity": issue.severity.as_str(),
        "wcag": issue.rule.wcag(),
        "title": issue.rule.en_title(),
        "message": issue.detail_en,
        "target_name": issue.target_name,
        "location": location_json(&issue.location),
    });
    if let Some((ratio_x100, required_x100)) = issue.contrast {
        obj["contrast_ratio"] = json!(ratio_x100 as f64 / 100.0);
        obj["required_contrast"] = json!(required_x100 as f64 / 100.0);
    }
    obj
}

fn report_json(report: &AccessibilityReport, args: &Value) -> Result<Value, ToolError> {
    let (errors, warnings, notices) = report.counts();
    let total = report.issues.len();
    let (sliced, next_offset) = page(args, &report.issues, 200)?;
    let issues: Vec<Value> = sliced.iter().map(issue_json).collect();
    let mut out = json!({
        "total": total,
        "truncated": report.truncated,
        "counts": {
            "error": errors,
            "warning": warnings,
            "notice": notices,
        },
        "issues": issues,
    });
    if let Some(next) = next_offset {
        out["next_offset"] = json!(next);
    }
    Ok(out)
}

fn list_docx_accessibility_issues(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    let open = service.open_document(args.str_arg("document_id")?)?;
    let flow = flow_of(open)?;
    let report = check_docx_accessibility(flow);
    report_json(&report, args)
}

fn list_xlsx_accessibility_issues(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    let open = service.open_document(args.str_arg("document_id")?)?;
    if open.kind != Kind::Workbook {
        return Err(ToolError::new("unsupported_operation", "this tool is for an xlsx workbook"));
    }
    let report = check_xlsx_accessibility(open.document.presentation());
    report_json(&report, args)
}

fn list_pptx_accessibility_issues(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    let open = service.open_document(args.str_arg("document_id")?)?;
    let pres = presentation_of(open)?;
    let report = check_pptx_accessibility(pres);
    report_json(&report, args)
}

/// Canonical JSON representation of a [`PdfUaReport`] shared by CLI `--check pdf-ua` and MCP `app_get_pdf_ua_report` (#417 T28).
pub fn pdf_ua_report_json(report: &PdfUaReport) -> Value {
    let checks: Vec<Value> = report
        .checks
        .iter()
        .map(|c| {
            json!({
                "id": c.id.code(),
                "item": c.id.item(),
                "matterhorn": c.id.matterhorn(),
                "passed": c.passed,
                "value": c.value,
                "description": c.id.description(),
            })
        })
        .collect();
    json!({
        "compliant": report.all_passed(),
        "passed": report.passed_count(),
        "failed": report.failed_count(),
        "total": report.checks.len(),
        "checks": checks,
        "missing": report.missing_codes(),
    })
}

/// Inspect PDF bytes under service limits and return the canonical PDF/UA JSON report.
pub(crate) fn pdf_ua_report_of_bytes(service: &Service, bytes: &[u8]) -> Result<Value, ToolError> {
    if bytes.len() as u64 > service.limits.max_file_size {
        return Err(ToolError::new(
            "file_too_large",
            format!(
                "{} bytes; the limit is {} (--max-file-size)",
                bytes.len(),
                service.limits.max_file_size
            ),
        ));
    }
    let report = inspect_pdf_ua(bytes).map_err(|err| match err.kind() {
        PdfErrorKind::NeedsPassword => ToolError::new("encrypted_pdf", err.message()),
        PdfErrorKind::WrongPassword => ToolError::new("encrypted_pdf", err.message()),
        PdfErrorKind::Other => ToolError::invalid(err.message()),
    })?;
    Ok(pdf_ua_report_json(&report))
}

fn get_pdf_ua_report(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    if args.get("document_id").is_some() {
        return Err(ToolError::new(
            "no_running_app",
            "a PDF of a window is read through the running ibisOffice (--running-app); give path for a file",
        ));
    }
    let path = args
        .opt_str("path")?
        .ok_or_else(|| ToolError::invalid("give a document_id or a path"))?;
    let real = paths::resolve(&service.allow_dirs, path, &[document_types::EXT_PDF], true)?;
    let bytes = read_bounded_file(&real, &service.limits, false)?;
    pdf_ua_report_of_bytes(service, &bytes)
}
