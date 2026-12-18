// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Primitives 3 & 4 (#428):
//! - External YAML-driven CBOM compliance checker (`ibis.cbom.compliance.v1`, compat `sorane.cbom.compliance.v1`)
//! - Multi-ledger PQC KPI rollup across multiple plan XLSX workbooks with previous-snapshot diff (XLSX + CSV)

use super::{
    COMPLIANCE_SCHEMA_CANONICAL, COMPLIANCE_SCHEMA_COMPAT, QuantumClass,
    classify_algorithm_default, extract_crypto_assets, format_csv, parse_csv, parse_json_bounded,
    parse_yaml_bounded, read_xlsx_tables, scalar_str, strip_secret_material,
};
use crate::sbom_review::write_dynamic_workbook;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// A single compliance violation emitted by [`check_cbom`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComplianceViolation {
    pub rule: String,
    pub severity: String,
    pub bom_ref: String,
    pub asset_name: String,
    pub message: String,
}

/// Structured result of an external YAML-driven CBOM compliance check.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComplianceReport {
    pub schema: String,
    pub passed: bool,
    pub spec_version: String,
    pub total_assets: usize,
    pub violation_count: usize,
    pub violations: Vec<ComplianceViolation>,
}

#[derive(Clone, Debug, Default)]
struct ComplianceProfile {
    schema: String,
    require_spec_version: Option<String>,
    require_bom_ref: bool,
    require_algorithm_parameters: bool,
    required_property_namespaces: Vec<String>,
    forbid_quantum_vulnerable: bool,
    forbid_deprecated: bool,
    disallowed_algorithms: Vec<String>,
}

fn parse_compliance_profile(name: &str, yaml_bytes: &[u8]) -> Result<ComplianceProfile, String> {
    let doc = parse_yaml_bounded(name, yaml_bytes)?;
    let schema = scalar_str(&doc["schema"]).trim().to_string();
    if schema.is_empty() {
        return Err(format!("{name}: missing required 'schema' field"));
    }
    if schema != COMPLIANCE_SCHEMA_CANONICAL && schema != COMPLIANCE_SCHEMA_COMPAT {
        return Err(format!(
            "{name}: unsupported compliance schema '{schema}' (expected '{COMPLIANCE_SCHEMA_CANONICAL}' or '{COMPLIANCE_SCHEMA_COMPAT}')"
        ));
    }
    let rules = doc.get("rules").unwrap_or(&doc);
    let require_spec_version = {
        let v = scalar_str(&rules["require_spec_version"]);
        let t = v.trim();
        (!t.is_empty()).then(|| t.to_string())
    };
    let require_bom_ref = rules["require_bom_ref"].as_bool().unwrap_or(false);
    let require_algorithm_parameters = rules["require_algorithm_parameters"]
        .as_bool()
        .unwrap_or(false);
    let forbid_quantum_vulnerable = rules["forbid_quantum_vulnerable"].as_bool().unwrap_or(false);
    let forbid_deprecated = rules["forbid_deprecated"].as_bool().unwrap_or(false);

    let read_str_list = |key: &str| -> Vec<String> {
        rules
            .get(key)
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .map(scalar_str)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    };

    Ok(ComplianceProfile {
        schema,
        require_spec_version,
        require_bom_ref,
        require_algorithm_parameters,
        required_property_namespaces: read_str_list("required_property_namespaces"),
        forbid_quantum_vulnerable,
        forbid_deprecated,
        disallowed_algorithms: read_str_list("disallowed_algorithms"),
    })
}

/// Evaluate a CycloneDX CBOM JSON against an external YAML compliance profile (`ibis.cbom.compliance.v1`).
pub fn check_cbom(
    cbom_input: (&str, &[u8]),
    profile_input: (&str, &[u8]),
) -> Result<ComplianceReport, String> {
    let mut doc = parse_json_bounded(cbom_input.0, cbom_input.1)?;
    strip_secret_material(&mut doc);
    let profile = parse_compliance_profile(profile_input.0, profile_input.1)?;

    let bom_format = scalar_str(&doc["bomFormat"]);
    let spec_version = scalar_str(&doc["specVersion"]);
    let mut violations = Vec::new();

    if bom_format != "CycloneDX" {
        violations.push(ComplianceViolation {
            rule: "require_cyclonedx".into(),
            severity: "error".into(),
            bom_ref: String::new(),
            asset_name: cbom_input.0.into(),
            message: format!("bomFormat is '{bom_format}' (expected 'CycloneDX')"),
        });
    }
    if let Some(req_ver) = &profile.require_spec_version
        && spec_version != *req_ver
    {
        violations.push(ComplianceViolation {
            rule: "require_spec_version".into(),
            severity: "error".into(),
            bom_ref: String::new(),
            asset_name: cbom_input.0.into(),
            message: format!("specVersion is '{spec_version}' (required '{req_ver}')"),
        });
    }

    let assets = extract_crypto_assets(&doc)?;
    for asset in &assets {
        if profile.require_bom_ref && asset.bom_ref.is_empty() {
            violations.push(ComplianceViolation {
                rule: "require_bom_ref".into(),
                severity: "error".into(),
                bom_ref: String::new(),
                asset_name: asset.name.clone(),
                message: "cryptographic-asset is missing 'bom-ref'".into(),
            });
        }
        if profile.require_algorithm_parameters
            && asset.asset_type.eq_ignore_ascii_case("algorithm")
            && asset.parameter_set.is_empty()
            && asset.curve.is_empty()
            && asset.classical_security_level.is_none()
            && asset.nist_quantum_security_level.is_none()
        {
            violations.push(ComplianceViolation {
                rule: "require_algorithm_parameters".into(),
                severity: "error".into(),
                bom_ref: asset.bom_ref.clone(),
                asset_name: asset.name.clone(),
                message: "algorithm asset is missing parameterSetIdentifier, curve, or security level".into(),
            });
        }
        for ns in &profile.required_property_namespaces {
            let has_ns = asset.properties.keys().any(|k| k.starts_with(ns));
            if !has_ns {
                violations.push(ComplianceViolation {
                    rule: "required_property_namespaces".into(),
                    severity: "error".into(),
                    bom_ref: asset.bom_ref.clone(),
                    asset_name: asset.name.clone(),
                    message: format!("missing required property namespace '{ns}'"),
                });
            }
        }
        let class = classify_algorithm_default(
            &asset.name,
            &asset.primitive,
            &asset.curve,
            &asset.parameter_set,
            asset.nist_quantum_security_level,
        );
        if profile.forbid_deprecated && class == QuantumClass::Deprecated {
            violations.push(ComplianceViolation {
                rule: "forbid_deprecated".into(),
                severity: "error".into(),
                bom_ref: asset.bom_ref.clone(),
                asset_name: asset.name.clone(),
                message: format!("deprecated cryptographic algorithm/protocol '{}'", asset.name),
            });
        }
        if profile.forbid_quantum_vulnerable && class == QuantumClass::QuantumVulnerable {
            violations.push(ComplianceViolation {
                rule: "forbid_quantum_vulnerable".into(),
                severity: "error".into(),
                bom_ref: asset.bom_ref.clone(),
                asset_name: asset.name.clone(),
                message: format!("quantum-vulnerable cryptographic asset '{}'", asset.name),
            });
        }
        let hay = format!(
            "{} {} {} {}",
            asset.name.to_ascii_lowercase(),
            asset.primitive.to_ascii_lowercase(),
            asset.curve.to_ascii_lowercase(),
            asset.parameter_set.to_ascii_lowercase()
        );
        for pat in &profile.disallowed_algorithms {
            if hay.contains(&pat.to_ascii_lowercase()) {
                violations.push(ComplianceViolation {
                    rule: "disallowed_algorithms".into(),
                    severity: "error".into(),
                    bom_ref: asset.bom_ref.clone(),
                    asset_name: asset.name.clone(),
                    message: format!("matches disallowed algorithm pattern '{pat}'"),
                });
            }
        }
    }

    let violation_count = violations.len();
    Ok(ComplianceReport {
        schema: profile.schema,
        passed: violation_count == 0,
        spec_version,
        total_assets: assets.len(),
        violation_count,
        violations,
    })
}

/// Render a [`ComplianceReport`] as an XLSX workbook (`Summary`, `Violations`).
pub fn check_cbom_xlsx(report: &ComplianceReport) -> Result<Vec<u8>, String> {
    let summary = vec![
        vec!["Profile schema".into(), report.schema.clone()],
        vec![
            "Result".into(),
            if report.passed { "PASS" } else { "FAIL" }.into(),
        ],
        vec!["Spec version".into(), report.spec_version.clone()],
        vec!["Total assets".into(), report.total_assets.to_string()],
        vec!["Violations".into(), report.violation_count.to_string()],
    ];
    let vrows: Vec<Vec<String>> = report
        .violations
        .iter()
        .map(|v| {
            vec![
                v.rule.clone(),
                v.severity.clone(),
                v.bom_ref.clone(),
                v.asset_name.clone(),
                v.message.clone(),
            ]
        })
        .collect();
    write_dynamic_workbook(vec![
        (
            "Summary".into(),
            vec!["Metric".into(), "Value".into()],
            summary,
        ),
        (
            "Violations".into(),
            vec![
                "Rule".into(),
                "Severity".into(),
                "BOM reference".into(),
                "Asset name".into(),
                "Message".into(),
            ],
            vrows,
        ),
    ])
}

/// Per-system (or overall) KPI row produced by [`rollup_ledgers`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RollupRow {
    pub system: String,
    pub total_assets: usize,
    pub quantum_vulnerable: usize,
    pub hndl_high: usize,
    pub overdue: usize,
    pub exception_candidates: usize,
    pub delta_quantum_vulnerable: i64,
    pub delta_hndl_high: i64,
    pub delta_overdue: i64,
    pub delta_exception_candidates: i64,
}

/// Combined output of [`rollup_ledgers`].
#[derive(Clone, Debug)]
pub struct RollupOutput {
    pub as_of_date: String,
    pub has_previous_snapshot: bool,
    pub systems: Vec<RollupRow>,
    pub overall: RollupRow,
    pub csv: String,
    pub xlsx: Vec<u8>,
}

fn is_completed_status(status: &str) -> bool {
    let s = status.trim().to_ascii_lowercase();
    matches!(
        s.as_str(),
        "done" | "completed" | "migrated" | "closed" | "mitigated" | "完了" | "移行済" | "対応済"
    )
}

fn is_exception_status(status: &str, exception_text: &str) -> bool {
    if !exception_text.trim().is_empty() {
        return true;
    }
    let s = status.trim().to_ascii_lowercase();
    s.contains("exception") || s.contains("waiver") || s.contains("例外")
}

fn is_quantum_vulnerable_cell(val: &str) -> bool {
    let s = val.trim().to_ascii_lowercase();
    s.contains("vulnerable") || s.contains("deprecated") || s.contains("脆弱") || s.contains("非推奨")
}

fn is_hndl_high_cell(val: &str) -> bool {
    let s = val.trim().to_ascii_lowercase();
    s == "high" || s == "critical" || s == "高"
}

fn is_date_overdue(due: &str, as_of: &str) -> bool {
    let d = due.trim().as_bytes();
    let a = as_of.trim().as_bytes();
    let is_iso_date = |b: &[u8]| {
        b.len() >= 10
            && b[..10].iter().enumerate().all(|(i, &ch)| {
                if i == 4 || i == 7 {
                    ch == b'-'
                } else {
                    ch.is_ascii_digit()
                }
            })
    };
    is_iso_date(d) && is_iso_date(a) && d[..10] < a[..10]
}

#[derive(Clone, Copy, Default)]
struct PrevCounts {
    quantum_vulnerable: usize,
    hndl_high: usize,
    overdue: usize,
    exception_candidates: usize,
}

fn parse_previous_snapshot(bytes: &[u8]) -> Result<BTreeMap<String, PrevCounts>, String> {
    let rows = parse_csv(bytes)?;
    let mut out = BTreeMap::new();
    let Some(header) = rows.first() else {
        return Ok(out);
    };
    let find = |names: &[&str]| -> Option<usize> {
        header.iter().position(|h| {
            let k = h.trim().to_ascii_lowercase();
            names.iter().any(|n| k == *n)
        })
    };
    let sys_i = find(&["system", "system_name", "system name"])
        .ok_or_else(|| "previous snapshot CSV missing 'system' column".to_string())?;
    let qv_i = find(&["quantum_vulnerable", "quantum vulnerable"]);
    let hndl_i = find(&["hndl_high", "hndl high"]);
    let over_i = find(&["overdue"]);
    let exc_i = find(&["exception_candidates", "exception candidates"]);

    let parse_u = |row: &[String], idx: Option<usize>| -> usize {
        idx.and_then(|i| row.get(i))
            .and_then(|s| s.trim().parse::<usize>().ok())
            .unwrap_or(0)
    };
    for row in rows.iter().skip(1) {
        let sys = row.get(sys_i).map(|s| s.trim()).unwrap_or_default();
        if sys.is_empty() {
            continue;
        }
        out.insert(
            sys.to_string(),
            PrevCounts {
                quantum_vulnerable: parse_u(row, qv_i),
                hndl_high: parse_u(row, hndl_i),
                overdue: parse_u(row, over_i),
                exception_candidates: parse_u(row, exc_i),
            },
        );
    }
    Ok(out)
}

fn find_header_by_id_or_alias(
    headers: &[String],
    id_to_header: &BTreeMap<String, String>,
    canonical_id: &str,
    aliases: &[&str],
) -> Option<usize> {
    if let Some(mapped) = id_to_header.get(canonical_id)
        && let Some(pos) = headers.iter().position(|h| h == mapped)
    {
        return Some(pos);
    }
    headers.iter().position(|h| {
        let lower = h.trim().to_ascii_lowercase();
        aliases.iter().any(|a| lower == *a || lower.contains(a))
    })
}

const MAX_ROLLUP_LEDGERS: usize = 256;

/// Aggregate KPIs across 0..N CBOM migration plan XLSX workbooks and compute deltas against an
/// optional previous snapshot CSV.
pub fn rollup_ledgers(
    ledgers: &[(&str, &[u8])],
    as_of_date: &str,
    previous_snapshot_csv: Option<&[u8]>,
) -> Result<RollupOutput, String> {
    if ledgers.len() > MAX_ROLLUP_LEDGERS {
        return Err(format!("ledger count exceeds maximum of {MAX_ROLLUP_LEDGERS}"));
    }
    let prev = match previous_snapshot_csv {
        Some(bytes) => parse_previous_snapshot(bytes)?,
        None => BTreeMap::new(),
    };
    let has_prev = previous_snapshot_csv.is_some();

    let mut systems = Vec::with_capacity(ledgers.len().min(MAX_ROLLUP_LEDGERS));
    let mut overall = RollupRow {
        system: "ALL".into(),
        ..Default::default()
    };

    for &(file_name, bytes) in ledgers {
        let tables = read_xlsx_tables(bytes)?;
        let mut id_to_header = BTreeMap::new();
        let mut system_name = std::path::Path::new(file_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(file_name)
            .to_string();

        for (sname, _h, rows) in &tables {
            if sname == "Profile columns" {
                for r in rows {
                    if let (Some(id), Some(hdr)) = (r.first(), r.get(1))
                        && !id.is_empty()
                        && !hdr.is_empty()
                    {
                        id_to_header.insert(id.clone(), hdr.clone());
                    }
                }
            } else if sname == "Summary" {
                for r in rows {
                    if r.first().map(|s| s.as_str()) == Some("System name")
                        && let Some(v) = r.get(1)
                        && !v.trim().is_empty()
                    {
                        system_name = v.trim().to_string();
                    }
                }
            }
        }

        let main_sheet = tables
            .iter()
            .find(|(n, _, _)| n != "Summary" && n != "Profile columns" && n != "Removed assets");

        let mut row_kpi = RollupRow {
            system: system_name.clone(),
            ..Default::default()
        };
        if let Some((_, headers, rows)) = main_sheet {
            let qs_i = find_header_by_id_or_alias(
                headers,
                &id_to_header,
                "quantum_status",
                &["quantum status", "quantum_status", "量子耐性", "分類"],
            );
            let hndl_i = find_header_by_id_or_alias(
                headers,
                &id_to_header,
                "hndl_risk",
                &["hndl", "hndl_risk", "hndlリスク"],
            );
            let due_i = find_header_by_id_or_alias(
                headers,
                &id_to_header,
                "target_date",
                &["target date", "target_date", "due date", "目標期限", "期限"],
            );
            let status_i = find_header_by_id_or_alias(
                headers,
                &id_to_header,
                "status",
                &["status", "ステータス", "状態"],
            );
            let exc_i = find_header_by_id_or_alias(
                headers,
                &id_to_header,
                "exception_reason",
                &["exception", "waiver", "例外"],
            );

            for r in rows {
                row_kpi.total_assets += 1;
                let status = status_i
                    .and_then(|i| r.get(i))
                    .map(String::as_str)
                    .unwrap_or("");
                let done = is_completed_status(status);
                let qs = qs_i.and_then(|i| r.get(i)).map(String::as_str).unwrap_or("");
                let hndl = hndl_i
                    .and_then(|i| r.get(i))
                    .map(String::as_str)
                    .unwrap_or("");
                let due = due_i
                    .and_then(|i| r.get(i))
                    .map(String::as_str)
                    .unwrap_or("");
                let exc = exc_i
                    .and_then(|i| r.get(i))
                    .map(String::as_str)
                    .unwrap_or("");

                if !done && is_quantum_vulnerable_cell(qs) {
                    row_kpi.quantum_vulnerable += 1;
                }
                if !done && is_hndl_high_cell(hndl) {
                    row_kpi.hndl_high += 1;
                }
                if !done && is_date_overdue(due, as_of_date) {
                    row_kpi.overdue += 1;
                }
                if is_exception_status(status, exc) {
                    row_kpi.exception_candidates += 1;
                }
            }
        }

        if let Some(p) = prev.get(&row_kpi.system) {
            row_kpi.delta_quantum_vulnerable =
                row_kpi.quantum_vulnerable as i64 - p.quantum_vulnerable as i64;
            row_kpi.delta_hndl_high = row_kpi.hndl_high as i64 - p.hndl_high as i64;
            row_kpi.delta_overdue = row_kpi.overdue as i64 - p.overdue as i64;
            row_kpi.delta_exception_candidates =
                row_kpi.exception_candidates as i64 - p.exception_candidates as i64;
        }

        overall.total_assets += row_kpi.total_assets;
        overall.quantum_vulnerable += row_kpi.quantum_vulnerable;
        overall.hndl_high += row_kpi.hndl_high;
        overall.overdue += row_kpi.overdue;
        overall.exception_candidates += row_kpi.exception_candidates;
        systems.push(row_kpi);
    }

    if let Some(p) = prev.get("ALL") {
        overall.delta_quantum_vulnerable =
            overall.quantum_vulnerable as i64 - p.quantum_vulnerable as i64;
        overall.delta_hndl_high = overall.hndl_high as i64 - p.hndl_high as i64;
        overall.delta_overdue = overall.overdue as i64 - p.overdue as i64;
        overall.delta_exception_candidates =
            overall.exception_candidates as i64 - p.exception_candidates as i64;
    } else if has_prev {
        overall.delta_quantum_vulnerable = systems.iter().map(|s| s.delta_quantum_vulnerable).sum();
        overall.delta_hndl_high = systems.iter().map(|s| s.delta_hndl_high).sum();
        overall.delta_overdue = systems.iter().map(|s| s.delta_overdue).sum();
        overall.delta_exception_candidates =
            systems.iter().map(|s| s.delta_exception_candidates).sum();
    }

    let csv_headers = vec![
        "system".into(),
        "total_assets".into(),
        "quantum_vulnerable".into(),
        "hndl_high".into(),
        "overdue".into(),
        "exception_candidates".into(),
        "delta_quantum_vulnerable".into(),
        "delta_hndl_high".into(),
        "delta_overdue".into(),
        "delta_exception_candidates".into(),
    ];
    let to_cells = |r: &RollupRow| -> Vec<String> {
        vec![
            r.system.clone(),
            r.total_assets.to_string(),
            r.quantum_vulnerable.to_string(),
            r.hndl_high.to_string(),
            r.overdue.to_string(),
            r.exception_candidates.to_string(),
            r.delta_quantum_vulnerable.to_string(),
            r.delta_hndl_high.to_string(),
            r.delta_overdue.to_string(),
            r.delta_exception_candidates.to_string(),
        ]
    };
    let mut csv_rows: Vec<Vec<String>> = systems.iter().map(to_cells).collect();
    csv_rows.push(to_cells(&overall));
    let csv = format_csv(&csv_headers, &csv_rows);

    let overall_table = vec![
        vec!["As-of date".into(), as_of_date.to_string()],
        vec!["Systems rolled up".into(), systems.len().to_string()],
        vec!["Total assets".into(), overall.total_assets.to_string()],
        vec![
            "Quantum vulnerable remaining".into(),
            overall.quantum_vulnerable.to_string(),
        ],
        vec!["HNDL High".into(), overall.hndl_high.to_string()],
        vec!["Overdue".into(), overall.overdue.to_string()],
        vec![
            "Exception candidates".into(),
            overall.exception_candidates.to_string(),
        ],
        vec![
            "Delta quantum vulnerable".into(),
            if has_prev {
                overall.delta_quantum_vulnerable.to_string()
            } else {
                "N/A".into()
            },
        ],
        vec![
            "Delta HNDL High".into(),
            if has_prev {
                overall.delta_hndl_high.to_string()
            } else {
                "N/A".into()
            },
        ],
        vec![
            "Delta overdue".into(),
            if has_prev {
                overall.delta_overdue.to_string()
            } else {
                "N/A".into()
            },
        ],
        vec![
            "Delta exception candidates".into(),
            if has_prev {
                overall.delta_exception_candidates.to_string()
            } else {
                "N/A".into()
            },
        ],
    ];

    let xlsx = write_dynamic_workbook(vec![
        (
            "Overall KPI".into(),
            vec!["Metric".into(), "Value".into()],
            overall_table,
        ),
        (
            "By system".into(),
            vec![
                "System".into(),
                "Total assets".into(),
                "Quantum vulnerable".into(),
                "HNDL High".into(),
                "Overdue".into(),
                "Exception candidates".into(),
                "Delta quantum vulnerable".into(),
                "Delta HNDL High".into(),
                "Delta overdue".into(),
                "Delta exception candidates".into(),
            ],
            csv_rows,
        ),
    ])?;

    Ok(RollupOutput {
        as_of_date: as_of_date.to_string(),
        has_previous_snapshot: has_prev,
        systems,
        overall,
        csv,
        xlsx,
    })
}
