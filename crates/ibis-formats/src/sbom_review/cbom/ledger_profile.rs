// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Primitive 2 (#428): External YAML-driven CBOM migration plan ledger (`ibis.cbom.ledger.v1`,
//! compat alias `sorane.cbom.ledger.v1`) with `bom-ref` carryover across workbook revisions.

use super::{
    CryptoAsset, LEDGER_SCHEMA_CANONICAL, LEDGER_SCHEMA_COMPAT, classify_algorithm_default,
    extract_crypto_assets, parse_json_bounded, parse_yaml_bounded, read_xlsx_tables, scalar_str,
    strip_secret_material,
};
use crate::sbom_review::write_dynamic_workbook;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const MAX_PROFILE_COLUMNS: usize = 256;
const MAX_CBOM_ASSETS: usize = 200_000;

/// Statistics returned when generating a migration plan ledger.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlanLedgerResult {
    pub schema: String,
    pub sheet_name: String,
    pub total_assets: usize,
    pub carried_over: usize,
    pub added: usize,
    pub removed: usize,
    pub xlsx: Vec<u8>,
}

#[derive(Clone, Debug)]
struct ColumnDef {
    id: String,
    header: String,
    source: String,
    default: String,
    carryover: bool,
}

#[derive(Clone, Debug)]
struct AlgorithmRule {
    match_name: Option<String>,
    match_primitive: Option<String>,
    match_curve: Option<String>,
    match_parameter_set: Option<String>,
    quantum_status: Option<String>,
    hndl_risk: Option<String>,
    recommended_pqc: Option<String>,
    category: Option<String>,
}

#[derive(Clone, Debug)]
struct DeadlineRule {
    quantum_status: Option<String>,
    hndl_risk: Option<String>,
    asset_type: Option<String>,
    primitive: Option<String>,
    property_name: Option<String>,
    property_value: Option<String>,
    target_date: String,
    priority: String,
    action: String,
}

#[derive(Clone, Debug)]
struct LedgerProfile {
    schema: String,
    locale: String,
    sheet_name: String,
    system_name: String,
    columns: Vec<ColumnDef>,
    algorithms: Vec<AlgorithmRule>,
    deadline_rules: Vec<DeadlineRule>,
}

fn opt_nonempty(val: &Value, key: &str) -> Option<String> {
    let s = scalar_str(&val[key]);
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_string())
}

fn parse_ledger_profile(name: &str, yaml_bytes: &[u8]) -> Result<LedgerProfile, String> {
    let doc = parse_yaml_bounded(name, yaml_bytes)?;
    let schema = opt_nonempty(&doc, "schema")
        .ok_or_else(|| format!("{name}: missing required 'schema' field"))?;
    if schema != LEDGER_SCHEMA_CANONICAL && schema != LEDGER_SCHEMA_COMPAT {
        return Err(format!(
            "{name}: unsupported ledger schema '{schema}' (expected '{LEDGER_SCHEMA_CANONICAL}' or '{LEDGER_SCHEMA_COMPAT}')"
        ));
    }
    let locale = opt_nonempty(&doc, "locale").unwrap_or_else(|| "en".into());
    let sheet_name = if locale.eq_ignore_ascii_case("ja") {
        opt_nonempty(&doc, "sheet_name_ja")
            .or_else(|| opt_nonempty(&doc, "sheet_name"))
            .unwrap_or_else(|| "Migration Plan".into())
    } else {
        opt_nonempty(&doc, "sheet_name_en")
            .or_else(|| opt_nonempty(&doc, "sheet_name"))
            .unwrap_or_else(|| "Migration Plan".into())
    };
    let system_name = opt_nonempty(&doc, "system_name").unwrap_or_default();

    let mut columns = Vec::new();
    if let Some(arr) = doc.get("columns").and_then(Value::as_array) {
        for col in arr {
            let id = opt_nonempty(col, "id")
                .ok_or_else(|| format!("{name}: column definition missing 'id'"))?;
            let header = if locale.eq_ignore_ascii_case("ja") {
                opt_nonempty(col, "header_ja")
                    .or_else(|| opt_nonempty(col, "header"))
                    .or_else(|| opt_nonempty(col, "header_en"))
                    .unwrap_or_else(|| id.clone())
            } else {
                opt_nonempty(col, "header_en")
                    .or_else(|| opt_nonempty(col, "header"))
                    .or_else(|| opt_nonempty(col, "header_ja"))
                    .unwrap_or_else(|| id.clone())
            };
            let source = opt_nonempty(col, "source").unwrap_or_else(|| id.clone());
            let default = scalar_str(&col["default"]);
            let carryover = col["carryover"].as_bool().unwrap_or(source == "manual");
            columns.push(ColumnDef {
                id,
                header,
                source,
                default,
                carryover,
            });
        }
    }
    if columns.is_empty() {
        return Err(format!("{name}: ledger profile must define at least one column in 'columns'"));
    }

    let mut algorithms = Vec::new();
    if let Some(arr) = doc.get("algorithms").and_then(Value::as_array) {
        for item in arr {
            algorithms.push(AlgorithmRule {
                match_name: opt_nonempty(item, "match_name").or_else(|| opt_nonempty(item, "match")),
                match_primitive: opt_nonempty(item, "match_primitive"),
                match_curve: opt_nonempty(item, "match_curve"),
                match_parameter_set: opt_nonempty(item, "match_parameter_set"),
                quantum_status: opt_nonempty(item, "quantum_status"),
                hndl_risk: opt_nonempty(item, "hndl_risk"),
                recommended_pqc: opt_nonempty(item, "recommended_pqc"),
                category: opt_nonempty(item, "category"),
            });
        }
    }

    let mut deadline_rules = Vec::new();
    if let Some(arr) = doc.get("deadline_rules").and_then(Value::as_array) {
        for item in arr {
            let cond = item.get("when").unwrap_or(item);
            deadline_rules.push(DeadlineRule {
                quantum_status: opt_nonempty(cond, "quantum_status"),
                hndl_risk: opt_nonempty(cond, "hndl_risk"),
                asset_type: opt_nonempty(cond, "asset_type"),
                primitive: opt_nonempty(cond, "primitive"),
                property_name: opt_nonempty(cond, "property_name"),
                property_value: opt_nonempty(cond, "property_value"),
                target_date: scalar_str(&item["target_date"]),
                priority: scalar_str(&item["priority"]),
                action: scalar_str(&item["action"]),
            });
        }
    }

    Ok(LedgerProfile {
        schema,
        locale,
        sheet_name,
        system_name,
        columns,
        algorithms,
        deadline_rules,
    })
}

fn contains_ci(haystack: &str, needle: &str) -> bool {
    haystack
        .to_ascii_lowercase()
        .contains(&needle.to_ascii_lowercase())
}

struct EvaluatedAsset {
    quantum_status: String,
    hndl_risk: String,
    recommended_pqc: String,
    category: String,
    target_date: String,
    priority: String,
    action: String,
}

fn evaluate_asset(asset: &CryptoAsset, profile: &LedgerProfile) -> EvaluatedAsset {
    let default_class = classify_algorithm_default(
        &asset.name,
        &asset.primitive,
        &asset.curve,
        &asset.parameter_set,
        asset.nist_quantum_security_level,
    );
    let mut quantum_status = default_class.as_str().to_string();
    let mut hndl_risk = asset
        .properties
        .get("cbom:hndl_risk")
        .or_else(|| asset.properties.get("hndl_risk"))
        .cloned()
        .unwrap_or_else(|| match default_class {
            super::QuantumClass::QuantumVulnerable | super::QuantumClass::Deprecated => {
                if asset.primitive.eq_ignore_ascii_case("key-agree")
                    || asset.primitive.eq_ignore_ascii_case("pke")
                    || asset.asset_type.eq_ignore_ascii_case("protocol")
                {
                    "High".into()
                } else {
                    "Medium".into()
                }
            }
            _ => "Low".into(),
        });
    let mut recommended_pqc = String::new();
    let mut category = asset.asset_type.clone();

    for rule in &profile.algorithms {
        let name_ok = rule
            .match_name
            .as_deref()
            .is_none_or(|pat| contains_ci(&asset.name, pat));
        let prim_ok = rule
            .match_primitive
            .as_deref()
            .is_none_or(|pat| asset.primitive.eq_ignore_ascii_case(pat));
        let curve_ok = rule
            .match_curve
            .as_deref()
            .is_none_or(|pat| contains_ci(&asset.curve, pat));
        let param_ok = rule
            .match_parameter_set
            .as_deref()
            .is_none_or(|pat| contains_ci(&asset.parameter_set, pat));
        if name_ok && prim_ok && curve_ok && param_ok {
            if let Some(v) = &rule.quantum_status {
                quantum_status = v.clone();
            }
            if let Some(v) = &rule.hndl_risk {
                hndl_risk = v.clone();
            }
            if let Some(v) = &rule.recommended_pqc {
                recommended_pqc = v.clone();
            }
            if let Some(v) = &rule.category {
                category = v.clone();
            }
            break;
        }
    }

    let mut target_date = String::new();
    let mut priority = String::new();
    let mut action = String::new();
    for rule in &profile.deadline_rules {
        let qs_ok = rule
            .quantum_status
            .as_deref()
            .is_none_or(|v| quantum_status.eq_ignore_ascii_case(v));
        let hndl_ok = rule
            .hndl_risk
            .as_deref()
            .is_none_or(|v| hndl_risk.eq_ignore_ascii_case(v));
        let at_ok = rule
            .asset_type
            .as_deref()
            .is_none_or(|v| asset.asset_type.eq_ignore_ascii_case(v));
        let pr_ok = rule
            .primitive
            .as_deref()
            .is_none_or(|v| asset.primitive.eq_ignore_ascii_case(v));
        let prop_ok = match (&rule.property_name, &rule.property_value) {
            (Some(k), Some(v)) => asset
                .properties
                .get(k)
                .is_some_and(|pv| pv.eq_ignore_ascii_case(v)),
            (Some(k), None) => asset.properties.contains_key(k),
            _ => true,
        };
        if qs_ok && hndl_ok && at_ok && pr_ok && prop_ok {
            target_date = rule.target_date.clone();
            priority = rule.priority.clone();
            action = rule.action.clone();
            break;
        }
    }

    EvaluatedAsset {
        quantum_status,
        hndl_risk,
        recommended_pqc,
        category,
        target_date,
        priority,
        action,
    }
}

fn asset_field(asset: &CryptoAsset, eval: &EvaluatedAsset, source: &str) -> String {
    if let Some(prop_key) = source.strip_prefix("property:") {
        return asset.properties.get(prop_key).cloned().unwrap_or_default();
    }
    match source {
        "bom_ref" | "bom-ref" => asset.bom_ref.clone(),
        "name" => asset.name.clone(),
        "parent" => asset.parent.clone(),
        "asset_type" => asset.asset_type.clone(),
        "oid" => asset.oid.clone(),
        "primitive" => asset.primitive.clone(),
        "parameter_set" => asset.parameter_set.clone(),
        "curve" => asset.curve.clone(),
        "classical_security_level" => asset
            .classical_security_level
            .map(|n| n.to_string())
            .unwrap_or_default(),
        "nist_quantum_security_level" => asset
            .nist_quantum_security_level
            .map(|n| n.to_string())
            .unwrap_or_default(),
        "protocol_type" => asset.protocol_type.clone(),
        "protocol_version" => asset.protocol_version.clone(),
        "cert_subject" => asset.cert_subject.clone(),
        "cert_issuer" => asset.cert_issuer.clone(),
        "cert_not_valid_after" => asset.cert_not_valid_after.clone(),
        "quantum_status" => eval.quantum_status.clone(),
        "hndl_risk" => eval.hndl_risk.clone(),
        "recommended_pqc" => eval.recommended_pqc.clone(),
        "category" => eval.category.clone(),
        "target_date" => eval.target_date.clone(),
        "priority" => eval.priority.clone(),
        "action" => eval.action.clone(),
        "manual" => String::new(),
        _ => String::new(),
    }
}

/// Extract previous ledger rows indexed by `bom-ref` -> map of `column header -> cell text`.
fn read_previous_ledger(
    prev_bytes: &[u8],
    bom_ref_header: &str,
) -> Result<BTreeMap<String, BTreeMap<String, String>>, String> {
    let tables = read_xlsx_tables(prev_bytes)?;
    for (_sheet_name, headers, rows) in tables {
        let bom_col = headers.iter().position(|h| {
            h == bom_ref_header
                || h.eq_ignore_ascii_case("bom-ref")
                || h.eq_ignore_ascii_case("bom reference")
                || h.eq_ignore_ascii_case("bom_ref")
        });
        let Some(bom_idx) = bom_col else {
            continue;
        };
        let mut by_ref = BTreeMap::new();
        for row in rows {
            let key = row.get(bom_idx).map(|s| s.trim()).unwrap_or_default();
            if key.is_empty() {
                continue;
            }
            let mut cols = BTreeMap::new();
            for (i, h) in headers.iter().enumerate() {
                if let Some(v) = row.get(i) {
                    cols.insert(h.clone(), v.clone());
                }
            }
            by_ref.insert(key.to_string(), cols);
        }
        return Ok(by_ref);
    }
    Ok(BTreeMap::new())
}

/// Generate a YAML-profile-driven CBOM migration plan XLSX workbook, optionally carrying over
/// human-edited columns from a previous plan XLSX keyed by `bom-ref`.
pub fn export_cbom_plan_xlsx(
    cbom_input: (&str, &[u8]),
    profile_input: (&str, &[u8]),
    previous_xlsx: Option<(&str, &[u8])>,
) -> Result<PlanLedgerResult, String> {
    let mut doc = parse_json_bounded(cbom_input.0, cbom_input.1)?;
    if doc["bomFormat"].as_str() != Some("CycloneDX") {
        return Err(format!("{}: expected CycloneDX JSON", cbom_input.0));
    }
    strip_secret_material(&mut doc);
    let profile = parse_ledger_profile(profile_input.0, profile_input.1)?;
    if profile.columns.len() > MAX_PROFILE_COLUMNS {
        return Err(format!("ledger profile exceeds maximum of {MAX_PROFILE_COLUMNS} columns"));
    }
    let assets = extract_crypto_assets(&doc)?;
    if assets.len() > MAX_CBOM_ASSETS {
        return Err(format!("CBOM exceeds maximum of {MAX_CBOM_ASSETS} cryptographic assets"));
    }

    let bom_ref_header = profile
        .columns
        .iter()
        .find(|c| c.source == "bom_ref" || c.source == "bom-ref" || c.id == "bom_ref")
        .map(|c| c.header.clone())
        .unwrap_or_else(|| "BOM reference".into());

    let prev_map = match previous_xlsx {
        Some((_, bytes)) => read_previous_ledger(bytes, &bom_ref_header)?,
        None => BTreeMap::new(),
    };

    let mut seen_refs = BTreeSet::new();
    let mut carried_over = 0usize;
    let mut added = 0usize;
    let mut plan_rows = Vec::with_capacity(assets.len().min(MAX_CBOM_ASSETS));

    for asset in &assets {
        let eval = evaluate_asset(asset, &profile);
        let prev_row = (!asset.bom_ref.is_empty())
            .then(|| prev_map.get(&asset.bom_ref))
            .flatten();
        if !asset.bom_ref.is_empty() {
            seen_refs.insert(asset.bom_ref.clone());
            if prev_row.is_some() {
                carried_over += 1;
            } else {
                added += 1;
            }
        } else {
            added += 1;
        }

        let mut row = Vec::with_capacity(profile.columns.len().min(MAX_PROFILE_COLUMNS));
        for col in &profile.columns {
            let mut val = if col.carryover {
                prev_row
                    .and_then(|m| m.get(&col.header).or_else(|| m.get(&col.id)))
                    .filter(|v| !v.is_empty())
                    .cloned()
                    .unwrap_or_else(|| {
                        let computed = asset_field(asset, &eval, &col.source);
                        if computed.is_empty() {
                            col.default.clone()
                        } else {
                            computed
                        }
                    })
            } else {
                let computed = asset_field(asset, &eval, &col.source);
                if computed.is_empty() {
                    col.default.clone()
                } else {
                    computed
                }
            };
            if val.is_empty() && !col.default.is_empty() && !col.carryover {
                val = col.default.clone();
            }
            row.push(val);
        }
        plan_rows.push(row);
    }

    let mut removed_rows = Vec::new();
    for (bom_ref, cols) in &prev_map {
        if !seen_refs.contains(bom_ref) {
            let row: Vec<String> = profile
                .columns
                .iter()
                .map(|c| {
                    cols.get(&c.header)
                        .or_else(|| cols.get(&c.id))
                        .cloned()
                        .unwrap_or_default()
                })
                .collect();
            removed_rows.push(row);
        }
    }
    let removed = removed_rows.len();

    let headers: Vec<String> = profile.columns.iter().map(|c| c.header.clone()).collect();
    let column_meta_rows: Vec<Vec<String>> = profile
        .columns
        .iter()
        .map(|c| {
            vec![
                c.id.clone(),
                c.header.clone(),
                c.source.clone(),
                if c.carryover { "true" } else { "false" }.into(),
            ]
        })
        .collect();

    let mut summary_rows = vec![
        vec!["Profile schema".into(), profile.schema.clone()],
        vec!["Locale".into(), profile.locale.clone()],
        vec!["System name".into(), profile.system_name.clone()],
        vec!["Total assets".into(), assets.len().to_string()],
        vec!["Carried over (bom-ref)".into(), carried_over.to_string()],
        vec!["Added".into(), added.to_string()],
        vec!["Removed".into(), removed.to_string()],
        vec![
            "CBOM SHA-256".into(),
            format!("{:x}", Sha256::digest(cbom_input.1)),
        ],
        vec![
            "Profile SHA-256".into(),
            format!("{:x}", Sha256::digest(profile_input.1)),
        ],
    ];
    if let Some((prev_name, prev_bytes)) = previous_xlsx {
        summary_rows.push(vec!["Previous ledger".into(), prev_name.into()]);
        summary_rows.push(vec![
            "Previous SHA-256".into(),
            format!("{:x}", Sha256::digest(prev_bytes)),
        ]);
    }

    let mut sheets = vec![
        (profile.sheet_name.clone(), headers.clone(), plan_rows),
        (
            "Summary".into(),
            vec!["Key".into(), "Value".into()],
            summary_rows,
        ),
        (
            "Profile columns".into(),
            vec![
                "Column ID".into(),
                "Header".into(),
                "Source".into(),
                "Carryover".into(),
            ],
            column_meta_rows,
        ),
    ];
    if !removed_rows.is_empty() {
        sheets.push(("Removed assets".into(), headers, removed_rows));
    }

    let xlsx = write_dynamic_workbook(sheets)?;
    Ok(PlanLedgerResult {
        schema: profile.schema,
        sheet_name: profile.sheet_name,
        total_assets: assets.len(),
        carried_over,
        added,
        removed,
        xlsx,
    })
}
