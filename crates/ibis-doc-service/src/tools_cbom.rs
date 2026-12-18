// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! MCP tools for generic, YAML-driven PQC / CBOM primitives (#428).
//! All 6 tools follow `commandNamingRule.md` (`app_export_*`) and enforce `service.allow_dirs` + `service.limits`.

use serde_json::{Value, json};

use crate::catalog::{Access, Tool, boolean, object, string};
use crate::error::ToolError;
use crate::paths;
use crate::service::{Args, Service};
use crate::tools_app::read_bounded_file;

use ibis_formats::document_types::{self, PickerSubset};

const SCAN_EXTS: &[&str] = &[document_types::EXT_JSON, document_types::EXT_XML];
const JSON_EXTS: &[&str] = &[document_types::EXT_JSON];
const YAML_EXTS: &[&str] = &["yaml", "yml"];
const CSV_EXTS: &[&str] = &[document_types::EXT_CSV];
const XLSX_EXTS: &[&str] = &[document_types::EXT_XLSX];
const MAX_PATH_ARGS: usize = 256;

fn str_array(args: &Value, key: &str) -> Result<Vec<String>, ToolError> {
    let Some(arr) = args.get(key).and_then(Value::as_array) else {
        return Err(ToolError::invalid(format!("{key} must be an array of file paths")));
    };
    if arr.len() > MAX_PATH_ARGS {
        return Err(ToolError::invalid(format!("{key} exceeds maximum of {MAX_PATH_ARGS} paths")));
    }
    let mut out = Vec::with_capacity(arr.len().min(MAX_PATH_ARGS));
    for item in arr {
        let Some(s) = item.as_str() else {
            return Err(ToolError::invalid(format!("{key} entries must be strings")));
        };
        out.push(s.to_string());
    }
    Ok(out)
}

fn opt_str_array(args: &Value, key: &str) -> Result<Option<Vec<String>>, ToolError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(_) => str_array(args, key).map(Some),
    }
}

fn check_overwrite(path: &std::path::Path, overwrite: bool) -> Result<(), ToolError> {
    if path.exists() && !overwrite {
        return Err(ToolError::new(
            "file_exists",
            format!("{} already exists (give overwrite: true)", path.display()),
        ));
    }
    Ok(())
}

fn file_label(path: &std::path::Path) -> String {
    path.file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("input")
        .to_string()
}

pub(crate) fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "app_export_tls_cbom",
            description: "Normalize offline TLS scanner output (sslyze JSON, testssl.sh JSON, or sslscan XML) into a CycloneDX 1.6 observed CBOM JSON and/or a host-attribute CSV joined summary XLSX workbook.",
            access: Access::File,
            returns_content: false,
            schema: &|| {
                object(
                    &[
                        ("scan_path", string("Path to an sslyze JSON, testssl.sh JSON, or sslscan XML file inside an allowed folder.")),
                        ("hosts_csv_path", string("Optional host attribute CSV (host,system_name,owner,group) inside an allowed folder.")),
                        ("output_cbom_path", string("Optional output path for the CycloneDX 1.6 observed CBOM JSON (.json).")),
                        ("output_xlsx_path", string("Optional output path for the TLS summary workbook (.xlsx).")),
                        ("overwrite", boolean("Replace existing output files (default false).")),
                    ],
                    &["scan_path"],
                )
            },
            run: export_tls_cbom,
        },
        Tool {
            name: "app_export_cbom_plan",
            description: "Generate an external YAML-driven (ibis.cbom.ledger.v1) PQC migration plan XLSX workbook from a CycloneDX CBOM JSON, optionally carrying over human-edited columns from a previous plan XLSX keyed by bom-ref.",
            access: Access::File,
            returns_content: false,
            schema: &|| {
                object(
                    &[
                        ("cbom_path", string("Path to a CycloneDX CBOM JSON file inside an allowed folder.")),
                        ("profile_path", string("Path to a ledger profile YAML (ibis.cbom.ledger.v1) inside an allowed folder.")),
                        ("previous_xlsx_path", string("Optional path to a previous plan XLSX to carry over manual columns by bom-ref.")),
                        ("output_path", string("Where to write the migration plan workbook (.xlsx) inside an allowed folder.")),
                        ("overwrite", boolean("Replace an existing file at output_path (default false).")),
                    ],
                    &["cbom_path", "profile_path", "output_path"],
                )
            },
            run: export_cbom_plan,
        },
        Tool {
            name: "app_export_cbom_check",
            description: "Check a CycloneDX CBOM JSON against an external YAML compliance profile (ibis.cbom.compliance.v1) and optionally write a JSON or XLSX report.",
            access: Access::File,
            returns_content: false,
            schema: &|| {
                object(
                    &[
                        ("cbom_path", string("Path to a CycloneDX CBOM JSON file inside an allowed folder.")),
                        ("profile_path", string("Path to a compliance profile YAML (ibis.cbom.compliance.v1) inside an allowed folder.")),
                        ("output_path", string("Optional output report path (.json or .xlsx) inside an allowed folder.")),
                        ("overwrite", boolean("Replace an existing file at output_path (default false).")),
                    ],
                    &["cbom_path", "profile_path"],
                )
            },
            run: export_cbom_check,
        },
        Tool {
            name: "app_export_cbom_rollup",
            description: "Roll up KPIs (quantum-vulnerable remaining, HNDL High, overdue, exception candidates, and snapshot deltas) across multiple CBOM plan XLSX workbooks into an XLSX and/or CSV output.",
            access: Access::File,
            returns_content: false,
            schema: &|| {
                object(
                    &[
                        ("ledger_paths", json!({ "type": "array", "items": { "type": "string" }, "description": "Paths to plan XLSX workbooks inside allowed folders." })),
                        ("as_of_date", string("ISO date YYYY-MM-DD used to evaluate overdue items (default 2026-01-01).")),
                        ("previous_snapshot_csv_path", string("Optional previous rollup CSV inside an allowed folder for delta comparison.")),
                        ("output_xlsx_path", string("Optional path to write the KPI rollup workbook (.xlsx).")),
                        ("output_csv_path", string("Optional path to write the KPI rollup CSV (.csv).")),
                        ("overwrite", boolean("Replace existing output files (default false).")),
                    ],
                    &["ledger_paths"],
                )
            },
            run: export_cbom_rollup,
        },
        Tool {
            name: "app_export_cbom_dependency_paths",
            description: "Analyze CycloneDX SBOM and CBOM dependency graphs to find cycle-safe dependency paths from roots to quantum-vulnerable cryptographic assets, exporting an XLSX workbook and Mermaid diagram.",
            access: Access::File,
            returns_content: false,
            schema: &|| {
                object(
                    &[
                        ("bom_paths", json!({ "type": "array", "items": { "type": "string" }, "description": "One or more CycloneDX SBOM/CBOM JSON paths inside allowed folders." })),
                        ("output_xlsx_path", string("Path to write the dependency path workbook (.xlsx) inside an allowed folder.")),
                        ("output_mermaid_path", string("Optional path to write the Mermaid diagram (.mmd or .md) inside an allowed folder.")),
                        ("overwrite", boolean("Replace existing output files (default false).")),
                    ],
                    &["bom_paths", "output_xlsx_path"],
                )
            },
            run: export_cbom_dependency_paths,
        },
        Tool {
            name: "app_export_signed_document_audit",
            description: "Audit signed and unsigned documents (PDF, OOXML, detached CMS) for signature algorithms, certificates, and PQC re-signing requirements, exporting an XLSX audit ledger.",
            access: Access::File,
            returns_content: false,
            schema: &|| {
                object(
                    &[
                        ("document_paths", json!({ "type": "array", "items": { "type": "string" }, "description": "Paths to PDF, OOXML, or CMS files inside allowed folders." })),
                        ("output_xlsx_path", string("Path to write the re-signing audit workbook (.xlsx) inside an allowed folder.")),
                        ("overwrite", boolean("Replace an existing file at output_xlsx_path (default false).")),
                    ],
                    &["document_paths", "output_xlsx_path"],
                )
            },
            run: export_signed_document_audit,
        },
    ]
}

fn export_tls_cbom(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    let scan_path = paths::resolve(&service.allow_dirs, args.str_arg("scan_path")?, SCAN_EXTS, true)?;
    let out_cbom = match args.opt_str("output_cbom_path")? {
        Some(p) => Some(paths::resolve(&service.allow_dirs, p, JSON_EXTS, false)?),
        None => None,
    };
    let out_xlsx = match args.opt_str("output_xlsx_path")? {
        Some(p) => Some(paths::resolve(&service.allow_dirs, p, XLSX_EXTS, false)?),
        None => None,
    };
    if out_cbom.is_none() && out_xlsx.is_none() {
        return Err(ToolError::invalid("give at least one of output_cbom_path or output_xlsx_path"));
    }
    let overwrite = args.opt_bool("overwrite")?.unwrap_or(false);
    if let Some(p) = &out_cbom {
        check_overwrite(p, overwrite)?;
    }
    if let Some(p) = &out_xlsx {
        check_overwrite(p, overwrite)?;
    }

    let scan_bytes = read_bounded_file(&scan_path, &service.limits, false)?;
    let scan_name = file_label(&scan_path);
    let hosts_data = match args.opt_str("hosts_csv_path")? {
        Some(p) => {
            let hp = paths::resolve(&service.allow_dirs, p, CSV_EXTS, true)?;
            let bytes = read_bounded_file(&hp, &service.limits, false)?;
            Some((file_label(&hp), bytes))
        }
        None => None,
    };

    let mut result = serde_json::Map::new();
    if let Some(p) = out_cbom {
        let json_bytes = ibis_formats::sbom_review::cbom::tls_scan_to_cdx16_json((&scan_name, &scan_bytes))
            .map_err(|e| ToolError::invalid(e))?;
        std::fs::write(&p, &json_bytes)
            .map_err(|e| ToolError::new("internal", format!("{}: {e}", p.display())))?;
        result.insert("cbom_path".into(), json!(paths::shown(&p)));
        result.insert("cbom_bytes".into(), json!(json_bytes.len()));
    }
    if let Some(p) = out_xlsx {
        let hosts_ref = hosts_data.as_ref().map(|(n, b)| (n.as_str(), b.as_slice()));
        let (xlsx, stats) = ibis_formats::sbom_review::cbom::tls_scan_to_summary_xlsx(
            &[(&scan_name, &scan_bytes)],
            hosts_ref,
        )
        .map_err(|e| ToolError::invalid(e))?;
        std::fs::write(&p, &xlsx)
            .map_err(|e| ToolError::new("internal", format!("{}: {e}", p.display())))?;
        result.insert("xlsx_path".into(), json!(paths::shown(&p)));
        result.insert("xlsx_bytes".into(), json!(xlsx.len()));
        result.insert("total_hosts".into(), json!(stats.total_hosts));
        result.insert("legacy_tls_hosts".into(), json!(stats.legacy_tls_hosts));
        result.insert("no_tls13_hosts".into(), json!(stats.no_tls13_hosts));
        result.insert("hybrid_pqc_hosts".into(), json!(stats.hybrid_pqc_hosts));
    }
    Ok(Value::Object(result))
}

fn export_cbom_plan(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    let cbom_path = paths::resolve(&service.allow_dirs, args.str_arg("cbom_path")?, JSON_EXTS, true)?;
    let profile_path = paths::resolve(&service.allow_dirs, args.str_arg("profile_path")?, YAML_EXTS, true)?;
    let output_path = paths::resolve(&service.allow_dirs, args.str_arg("output_path")?, XLSX_EXTS, false)?;
    let overwrite = args.opt_bool("overwrite")?.unwrap_or(false);
    check_overwrite(&output_path, overwrite)?;

    let cbom_bytes = read_bounded_file(&cbom_path, &service.limits, false)?;
    let profile_bytes = read_bounded_file(&profile_path, &service.limits, false)?;
    let prev_data = match args.opt_str("previous_xlsx_path")? {
        Some(p) => {
            let pp = paths::resolve(&service.allow_dirs, p, XLSX_EXTS, true)?;
            let bytes = read_bounded_file(&pp, &service.limits, true)?;
            Some((file_label(&pp), bytes))
        }
        None => None,
    };

    let cbom_name = file_label(&cbom_path);
    let prof_name = file_label(&profile_path);
    let prev_ref = prev_data.as_ref().map(|(n, b)| (n.as_str(), b.as_slice()));
    let plan = ibis_formats::sbom_review::cbom::export_cbom_plan_xlsx(
        (&cbom_name, &cbom_bytes),
        (&prof_name, &profile_bytes),
        prev_ref,
    )
    .map_err(ToolError::invalid)?;

    std::fs::write(&output_path, &plan.xlsx)
        .map_err(|e| ToolError::new("internal", format!("{}: {e}", output_path.display())))?;
    Ok(json!({
        "path": paths::shown(&output_path),
        "bytes": plan.xlsx.len(),
        "schema": plan.schema,
        "sheet_name": plan.sheet_name,
        "total_assets": plan.total_assets,
        "carried_over": plan.carried_over,
        "added": plan.added,
        "removed": plan.removed,
    }))
}

fn export_cbom_check(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    let cbom_path = paths::resolve(&service.allow_dirs, args.str_arg("cbom_path")?, JSON_EXTS, true)?;
    let profile_path = paths::resolve(&service.allow_dirs, args.str_arg("profile_path")?, YAML_EXTS, true)?;
    let output_path = match args.opt_str("output_path")? {
        Some(p) => Some(paths::resolve(&service.allow_dirs, p, &[document_types::EXT_JSON, document_types::EXT_XLSX], false)?),
        None => None,
    };
    let overwrite = args.opt_bool("overwrite")?.unwrap_or(false);
    if let Some(p) = &output_path {
        check_overwrite(p, overwrite)?;
    }

    let cbom_bytes = read_bounded_file(&cbom_path, &service.limits, false)?;
    let profile_bytes = read_bounded_file(&profile_path, &service.limits, false)?;
    let cbom_name = file_label(&cbom_path);
    let prof_name = file_label(&profile_path);

    let report = ibis_formats::sbom_review::cbom::check_cbom(
        (&cbom_name, &cbom_bytes),
        (&prof_name, &profile_bytes),
    )
    .map_err(ToolError::invalid)?;

    let mut out = serde_json::to_value(&report)
        .map_err(|e| ToolError::new("internal", e.to_string()))?;
    if let Some(p) = output_path {
        let is_xlsx = document_types::path_has_ext(&p, document_types::EXT_XLSX);
        let bytes = if is_xlsx {
            ibis_formats::sbom_review::cbom::check_cbom_xlsx(&report)
                .map_err(|e| ToolError::new("internal", e))?
        } else {
            serde_json::to_vec_pretty(&report)
                .map_err(|e| ToolError::new("internal", e.to_string()))?
        };
        std::fs::write(&p, &bytes)
            .map_err(|e| ToolError::new("internal", format!("{}: {e}", p.display())))?;
        if let Some(obj) = out.as_object_mut() {
            obj.insert("path".into(), json!(paths::shown(&p)));
            obj.insert("bytes".into(), json!(bytes.len()));
        }
    }
    Ok(out)
}

fn export_cbom_rollup(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    let raw_paths = opt_str_array(args, "ledger_paths")?.unwrap_or_default();
    let as_of = args.opt_str("as_of_date")?.unwrap_or("2026-01-01");
    let out_xlsx = match args.opt_str("output_xlsx_path")? {
        Some(p) => Some(paths::resolve(&service.allow_dirs, p, XLSX_EXTS, false)?),
        None => None,
    };
    let out_csv = match args.opt_str("output_csv_path")? {
        Some(p) => Some(paths::resolve(&service.allow_dirs, p, CSV_EXTS, false)?),
        None => None,
    };
    let overwrite = args.opt_bool("overwrite")?.unwrap_or(false);
    if let Some(p) = &out_xlsx {
        check_overwrite(p, overwrite)?;
    }
    if let Some(p) = &out_csv {
        check_overwrite(p, overwrite)?;
    }

    let mut loaded = Vec::with_capacity(raw_paths.len().min(MAX_PATH_ARGS));
    for raw in &raw_paths {
        let p = paths::resolve(&service.allow_dirs, raw, XLSX_EXTS, true)?;
        let bytes = read_bounded_file(&p, &service.limits, true)?;
        loaded.push((file_label(&p), bytes));
    }
    let prev_csv = match args.opt_str("previous_snapshot_csv_path")? {
        Some(p) => {
            let pp = paths::resolve(&service.allow_dirs, p, CSV_EXTS, true)?;
            Some(read_bounded_file(&pp, &service.limits, false)?)
        }
        None => None,
    };

    let refs: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let rollup = ibis_formats::sbom_review::cbom::rollup_ledgers(&refs, as_of, prev_csv.as_deref())
        .map_err(ToolError::invalid)?;

    let mut out = json!({
        "as_of_date": rollup.as_of_date,
        "has_previous_snapshot": rollup.has_previous_snapshot,
        "systems": rollup.systems,
        "overall": rollup.overall,
    });
    if let Some(p) = out_xlsx {
        std::fs::write(&p, &rollup.xlsx)
            .map_err(|e| ToolError::new("internal", format!("{}: {e}", p.display())))?;
        if let Some(obj) = out.as_object_mut() {
            obj.insert("xlsx_path".into(), json!(paths::shown(&p)));
            obj.insert("xlsx_bytes".into(), json!(rollup.xlsx.len()));
        }
    }
    if let Some(p) = out_csv {
        std::fs::write(&p, rollup.csv.as_bytes())
            .map_err(|e| ToolError::new("internal", format!("{}: {e}", p.display())))?;
        if let Some(obj) = out.as_object_mut() {
            obj.insert("csv_path".into(), json!(paths::shown(&p)));
            obj.insert("csv_bytes".into(), json!(rollup.csv.len()));
        }
    }
    Ok(out)
}

fn export_cbom_dependency_paths(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    let raw_paths = str_array(args, "bom_paths")?;
    let out_xlsx = paths::resolve(&service.allow_dirs, args.str_arg("output_xlsx_path")?, XLSX_EXTS, false)?;
    let out_mmd = match args.opt_str("output_mermaid_path")? {
        Some(p) => Some(paths::resolve(&service.allow_dirs, p, &["mmd", document_types::EXT_MD], false)?),
        None => None,
    };
    let overwrite = args.opt_bool("overwrite")?.unwrap_or(false);
    check_overwrite(&out_xlsx, overwrite)?;
    if let Some(p) = &out_mmd {
        check_overwrite(p, overwrite)?;
    }

    let mut loaded = Vec::with_capacity(raw_paths.len().min(MAX_PATH_ARGS));
    for raw in &raw_paths {
        let p = paths::resolve(&service.allow_dirs, raw, JSON_EXTS, true)?;
        let bytes = read_bounded_file(&p, &service.limits, false)?;
        loaded.push((file_label(&p), bytes));
    }
    let refs: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let (xlsx, res) = ibis_formats::sbom_review::cbom::crypto_agility_xlsx(&refs)
        .map_err(ToolError::invalid)?;

    std::fs::write(&out_xlsx, &xlsx)
        .map_err(|e| ToolError::new("internal", format!("{}: {e}", out_xlsx.display())))?;
    let mut out = json!({
        "xlsx_path": paths::shown(&out_xlsx),
        "xlsx_bytes": xlsx.len(),
        "vulnerable_assets": res.vulnerable_assets,
        "path_count": res.paths.len(),
        "cycles_detected": res.cycles_detected,
        "mermaid": res.mermaid,
    });
    if let Some(p) = out_mmd {
        std::fs::write(&p, res.mermaid.as_bytes())
            .map_err(|e| ToolError::new("internal", format!("{}: {e}", p.display())))?;
        if let Some(obj) = out.as_object_mut() {
            obj.insert("mermaid_path".into(), json!(paths::shown(&p)));
        }
    }
    Ok(out)
}

fn export_signed_document_audit(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    let raw_paths = str_array(args, "document_paths")?;
    let out_xlsx = paths::resolve(&service.allow_dirs, args.str_arg("output_xlsx_path")?, XLSX_EXTS, false)?;
    let overwrite = args.opt_bool("overwrite")?.unwrap_or(false);
    check_overwrite(&out_xlsx, overwrite)?;

    let mut loaded = Vec::with_capacity(raw_paths.len().min(MAX_PATH_ARGS));
    for raw in &raw_paths {
        let p = paths::resolve(&service.allow_dirs, raw, document_types::subset_extensions(PickerSubset::AuditDocuments), true)?;
        let is_ooxml = p
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(document_types::is_audit_office_extension);
        let bytes = read_bounded_file(&p, &service.limits, is_ooxml)?;
        loaded.push((file_label(&p), bytes));
    }
    let refs: Vec<(&str, &[u8])> = loaded
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    let (xlsx, rows) = ibis_formats::sbom_review::cbom::audit_signed_documents_xlsx(&refs)
        .map_err(ToolError::invalid)?;

    std::fs::write(&out_xlsx, &xlsx)
        .map_err(|e| ToolError::new("internal", format!("{}: {e}", out_xlsx.display())))?;
    Ok(json!({
        "xlsx_path": paths::shown(&out_xlsx),
        "xlsx_bytes": xlsx.len(),
        "audited_count": rows.len(),
        "rows": rows,
    }))
}
