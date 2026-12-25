// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/246)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Pure-Rust Japanese DPC E/F file (tab-delimited) parser, leading-zero-safe
//! workbook builder, and Harunobu medical data quality audit profile.

use std::collections::BTreeMap;
use std::sync::Arc;

use ibis_doc_model::{CellKind, CellStyle, CellValue, Presentation, ShapeKind, Sheet, SheetCell};

use crate::{Error, Opened};

/// The header columns every DPC E/F file has (all of them are needed to take a tab-separated file for one).
const DPC_EF_HEADER_HINTS: &[&str] = &["施設コード", "データ識別番号", "退院年月日", "入院年月日"];

/// Returns `true` if `data` looks like a tab-delimited DPC E/F file.
pub fn is_dpc_ef(data: &[u8]) -> bool {
    if !crate::csv::is_csv(data) || data.is_empty() {
        return false;
    }
    let Ok(text) = crate::csv::decode(data) else {
        return false;
    };
    let Some(first) = text.lines().map(str::trim).find(|l| !l.is_empty()) else {
        return false;
    };
    if !first.contains('\t') {
        return false;
    }
    // Every one of the four columns, as a cell of the header line.
    let cells: Vec<&str> = first.split('\t').map(|c| c.trim().trim_matches('"')).collect();
    DPC_EF_HEADER_HINTS.iter().all(|h| cells.contains(h))
}

/// One parsed DPC E/F detail record.
#[derive(Debug, Clone, PartialEq)]
pub struct DpcEfRecord {
    pub facility_code: String,
    pub patient_id: String,
    pub discharge_date: String,
    pub admission_date: String,
    pub data_kubun: String,
    pub item_code: String,
    pub item_name: String,
    pub points_or_amount: Option<f64>,
    pub count: Option<f64>,
    pub act_date: String,
    pub raw_fields: Vec<String>,
}

/// Parsed DPC E/F document.
#[derive(Debug, Clone)]
pub struct DpcEfDocument {
    pub headers: Vec<String>,
    pub records: Vec<DpcEfRecord>,
}

/// Parse DPC E/F tab-delimited bytes while preserving all IDs and codes as strings.
pub fn parse_dpc_ef(data: &[u8]) -> Result<DpcEfDocument, Error> {
    let text = crate::csv::decode(data)?;
    let rows = crate::csv::parse_with_delimiter(&text, '\t');
    if rows.len() < 2 {
        return Err(Error::new("DPC E/F ファイルに明細行がありません"));
    }
    let headers: Vec<String> = rows[0].iter().map(|s| s.trim().to_string()).collect();
    let idx_of = |name: &str| headers.iter().position(|h| h == name);

    let c_fac = idx_of("施設コード").unwrap_or(0);
    let c_pid = idx_of("データ識別番号").unwrap_or(1);
    let c_dis = idx_of("退院年月日").unwrap_or(2);
    let c_adm = idx_of("入院年月日").unwrap_or(3);
    let c_kubun = idx_of("データ区分").unwrap_or(4);
    let c_code = idx_of("レセプト電算処理システム用コード")
        .or_else(|| idx_of("診療行為コード"))
        .unwrap_or(6);
    let c_name = idx_of("診療明細名称")
        .or_else(|| idx_of("行為明細名称"))
        .unwrap_or(7);
    let c_pts = idx_of("行為点数").or_else(|| idx_of("点数"));
    let c_cnt = idx_of("行為回数").or_else(|| idx_of("回数"));
    let c_date = idx_of("実施年月日").unwrap_or(12);

    // limit-ok: sized by what is already in memory (a length of something read, not a number the file declares)
    let mut records = Vec::with_capacity(rows.len() - 1);
    for row in rows.iter().skip(1) {
        if row.iter().all(|s| s.trim().is_empty()) {
            continue;
        }
        let get = |i: usize| row.get(i).map(|s| s.trim().to_string()).unwrap_or_default();
        let parse_num = |opt: Option<usize>| {
            opt.and_then(|i| row.get(i))
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .and_then(|s| s.parse::<f64>().ok())
        };
        records.push(DpcEfRecord {
            facility_code: get(c_fac),
            patient_id: get(c_pid),
            discharge_date: get(c_dis),
            admission_date: get(c_adm),
            data_kubun: get(c_kubun),
            item_code: get(c_code),
            item_name: get(c_name),
            points_or_amount: parse_num(c_pts),
            count: parse_num(c_cnt),
            act_date: get(c_date),
            raw_fields: row.clone(),
        });
    }

    Ok(DpcEfDocument { headers, records })
}

/// Open DPC E/F bytes as a two-sheet [`Opened`] workbook (`DPC明細` / `DPCサマリー`).
pub fn open_dpc_ef(data: &[u8]) -> Result<Opened, Error> {
    let doc = parse_dpc_ef(data)?;
    let blank = crate::csv::workbook_for_import()?;
    let mut opened = crate::save::open_blank_for_import(blank)?;

    let detail_cells = build_detail_cells(&doc);
    let summary_cells = build_summary_cells(&doc);

    let detail_name = crate::words::text("medical.dpc.sheet-detail");
    let summary_name = crate::words::text("medical.dpc.sheet-summary");
    let template_styles = opened
        .presentation
        .slides
        .first()
        .and_then(|s| {
            s.shapes.iter().find_map(|sh| match &sh.kind {
                ShapeKind::Sheet(sheet) => Some(sheet.styles.clone()),
                _ => None,
            })
        })
        .unwrap_or_default();

    if let Some(slide) = opened.presentation.slides.first_mut() {
        for sh in &mut slide.shapes {
            if let ShapeKind::Sheet(sheet_arc) = &mut sh.kind {
                let mut sheet = (**sheet_arc).clone();
                ensure_bold_style(&mut sheet);
                sheet.cells = detail_cells.into();
                *sheet_arc = Arc::new(sheet);
                break;
            }
        }
    }
    let rename = ibis_doc_model::sheet_ops::StructureEdit::RenameSheet { sheet: 0, name: detail_name };
    ibis_doc_model::sheet_ops::apply_structure(&mut opened.presentation, &rename);
    if let Some(wb_arc) = opened.presentation.workbook.as_mut() {
        Arc::make_mut(wb_arc).structure.push(rename);
    }

    let mut summary_sheet = Sheet {
        cells: summary_cells.into(),
        styles: template_styles,
        ..Default::default()
    };
    ensure_bold_style(&mut summary_sheet);
    let add = ibis_doc_model::sheet_ops::StructureEdit::AddSheet {
        sheet: 1,
        name: summary_name,
        slide: opened.presentation.new_slide_id(),
        shape: opened.presentation.new_shape_id(),
        content: Arc::new(summary_sheet),
    };
    ibis_doc_model::sheet_ops::apply_structure(&mut opened.presentation, &add);
    if let Some(wb_arc) = opened.presentation.workbook.as_mut() {
        Arc::make_mut(wb_arc).structure.push(add);
    }

    Ok(opened)
}

/// A cell the medical data quality check names: its sheet (index in the workbook, name, whether it is hidden), its row and column
/// (0-based) and its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditCell {
    pub sheet: usize,
    pub sheet_name: String,
    pub hidden: bool,
    pub row: u32,
    pub column: u32,
    pub text: String,
}

impl AuditCell {
    /// The cell as Excel writes a reference to it: `シート名!A2`, the sheet's name in quotes when it has to be (`'Sheet 1'!A2`).
    pub fn reference(&self) -> String {
        let mut column = String::new();
        let mut c = self.column + 1;
        while c > 0 {
            column.insert(0, (b'A' + ((c - 1) % 26) as u8) as char);
            c = (c - 1) / 26;
        }
        let plain = !self.sheet_name.is_empty()
            && !self.sheet_name.starts_with(|c: char| c.is_ascii_digit())
            && self.sheet_name.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.');
        let sheet = if plain { self.sheet_name.clone() } else { format!("'{}'", self.sheet_name.replace('\'', "''")) };
        format!("{sheet}!{column}{}", self.row + 1)
    }
}

/// What the medical data quality check of a workbook found (GitHub issue #246, 校閲 > 医療データの品質チェック…), on every sheet, the hidden ones too:
/// - `era_dates`: cells whose date is written in a Japanese era (`令和6年4月1日`, `令和元年5月1日`, `R6.4.1`, `H31.4.30`, `S55/4/1`), which a system that
///   takes ISO dates does not read. What only looks like one (`H2O`, `S100`, `R2D2`, `令和の診療報酬改定`, `平成`) and dates in the Western calendar are not.
/// - `variant_groups`: names written in two or more ways with variant characters (髙橋/高橋, 山﨑/山崎, 渡邊/渡邉/渡辺: the clusters of GJS,
///   `ibis_doc_model::variant_clusters`), the cells of each group; the same spelling twice is no group.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MedicalQualityAudit {
    pub era_dates: Vec<AuditCell>,
    pub variant_groups: Vec<Vec<AuditCell>>,
}

impl MedicalQualityAudit {
    /// Nothing was found.
    pub fn is_clean(&self) -> bool {
        self.era_dates.is_empty() && self.variant_groups.is_empty()
    }
}

/// Whether `text` is a date written in a Japanese era: what `ibis_calc`'s date review reads as a whole date (or a date the era does not
/// have, as 平成31年5月1日) and does not start with a figure (a Western year).
fn is_era_date(text: &str) -> bool {
    let text = text.trim();
    let Some(first) = text.chars().next() else { return false };
    if first.is_ascii_digit() || ('０'..='９').contains(&first) {
        return false;
    }
    !matches!(ibis_calc::japanese_date::review_date(text), ibis_calc::japanese_date::DateReview::Unrecognized)
}

/// The text cells of every worksheet of the workbook `presentation` (the hidden ones from the workbook), with where they are.
fn text_cells(presentation: &Presentation) -> Vec<AuditCell> {
    let mut out = Vec::new();
    let mut push = |sheet_index: usize, name: &str, hidden: bool, sheet: &Sheet| {
        for cell in sheet.cells.iter() {
            if matches!(cell.value, CellValue::Text(_)) && !cell.text.trim().is_empty() {
                out.push(AuditCell { sheet: sheet_index, sheet_name: name.to_string(), hidden, row: cell.row, column: cell.column, text: cell.text.clone() });
            }
        }
    };
    let sheet_of = |slide: &ibis_doc_model::Slide| {
        slide.shapes.iter().find_map(|sh| match &sh.kind {
            ShapeKind::Sheet(sheet) => Some(sheet.clone()),
            _ => None,
        })
    };
    match presentation.workbook.as_ref() {
        Some(workbook) => {
            for (index, ws) in workbook.sheets.iter().enumerate().filter(|(_, ws)| !ws.other) {
                let hidden = ws.state != ibis_doc_model::SheetState::Visible || ws.slide.is_none();
                let sheet = match ws.slide {
                    Some(id) => presentation.slide(id).and_then(sheet_of),
                    None => ws.hidden.clone(),
                };
                if let Some(sheet) = sheet {
                    push(index, &ws.name, hidden, &sheet);
                }
            }
        }
        None => {
            for (index, slide) in presentation.slides.iter().enumerate() {
                if let Some(sheet) = sheet_of(slide) {
                    push(index, slide.name.as_deref().unwrap_or_default(), false, &sheet);
                }
            }
        }
    }
    out
}

/// The audit of the cells of every sheet of the workbook `presentation`, the hidden ones too (in the order of the sheets, then of the rows and columns).
pub fn audit_medical_workbook(presentation: &Presentation) -> MedicalQualityAudit {
    let mut cells = text_cells(presentation);
    cells.sort_by_key(|c| (c.sheet, c.row, c.column));
    let era_dates = cells.iter().filter(|c| is_era_date(&c.text)).cloned().collect();
    // The name with every variant character put as its cluster: two texts with the same key and different characters are one name written two ways.
    let mut groups: BTreeMap<Vec<u32>, Vec<AuditCell>> = BTreeMap::new();
    for cell in &cells {
        let mut clustered = false;
        let key: Vec<u32> = cell
            .text
            .trim()
            .chars()
            .map(|c| match ibis_doc_model::variant_clusters::cluster_of(c) {
                Some(group) => {
                    clustered = true;
                    0x11_0000 + group
                }
                None => c as u32,
            })
            .collect();
        if clustered {
            groups.entry(key).or_default().push(cell.clone());
        }
    }
    let mut variant_groups: Vec<Vec<AuditCell>> = groups
        .into_values()
        .filter(|group| group.iter().any(|c| c.text.trim() != group[0].text.trim()))
        .collect();
    variant_groups.sort_by_key(|g| (g[0].sheet, g[0].row, g[0].column));
    MedicalQualityAudit { era_dates, variant_groups }
}

fn ensure_bold_style(sheet: &mut Sheet) {
    if sheet.styles.len() < 2 {
        let base = sheet.styles.first().cloned().unwrap_or_default();
        if sheet.styles.is_empty() {
            sheet.styles.push(base.clone());
        }
        sheet.styles.push(CellStyle { bold: true, ..base });
    }
}

fn build_detail_cells(doc: &DpcEfDocument) -> Vec<SheetCell> {
    let mut cells = Vec::new();
    for (c, h) in doc.headers.iter().enumerate() {
        cells.push(text_cell(0, c as u32, h, 1));
    }
    for (ri, rec) in doc.records.iter().enumerate() {
        let r = (ri + 1) as u32;
        for (ci, raw) in rec.raw_fields.iter().enumerate() {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                cells.push(text_cell(r, ci as u32, trimmed, 0));
            }
        }
    }
    cells
}

fn build_summary_cells(doc: &DpcEfDocument) -> Vec<SheetCell> {
    let mut cells = Vec::new();
    for (c, h) in ["patient-id", "facility-code", "item-count", "points"].iter().enumerate() {
        cells.push(text_cell(0, c as u32, &crate::words::text(&format!("medical.dpc.summary.{h}")), 1));
    }

    let mut by_patient: BTreeMap<String, (String, usize, f64)> = BTreeMap::new();
    for rec in &doc.records {
        let entry = by_patient
            .entry(rec.patient_id.clone())
            .or_insert_with(|| (rec.facility_code.clone(), 0, 0.0));
        entry.1 += 1;
        let pts = rec.points_or_amount.unwrap_or(0.0);
        let cnt = rec.count.unwrap_or(1.0);
        entry.2 += pts * cnt;
    }

    for (i, (pid, (fac, count, pts))) in by_patient.iter().enumerate() {
        let r = (i + 1) as u32;
        cells.push(text_cell(r, 0, pid, 0));
        cells.push(text_cell(r, 1, fac, 0));
        cells.push(num_cell(r, 2, *count as f64, 0));
        cells.push(num_cell(r, 3, *pts, 0));
    }
    cells
}

fn text_cell(row: u32, column: u32, s: &str, style: u32) -> SheetCell {
    let val = CellValue::Text(s.to_string());
    SheetCell {
        row,
        column,
        kind: CellKind::of(&val),
        value: val,
        text: s.to_string(),
        style,
        formula: None,
        phonetic: None,
        runs: None,
    }
}

fn num_cell(row: u32, column: u32, n: f64, style: u32) -> SheetCell {
    let val = CellValue::Number(n);
    let text = if n.fract() == 0.0 {
        format!("{}", n as i64)
    } else {
        n.to_string()
    };
    SheetCell {
        row,
        column,
        kind: CellKind::of(&val),
        value: val,
        text,
        style,
        formula: None,
        phonetic: None,
        runs: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SYNTHETIC_DPC_EF: &str = "\
施設コード\tデータ識別番号\t退院年月日\t入院年月日\tデータ区分\t順序番号\tレセプト電算処理システム用コード\t診療明細名称\t行為点数\t行為回数\t実施年月日
0123456\t0000123456\t20261110\t20261101\t11\t001\t111000110\t初診料\t291\t1\t20261101
0123456\t0000123456\t20261110\t20261101\t21\t002\t620000001\tテスト錠１０ｍｇ\t33\t3\t20261102
";

    #[test]
    fn opens_dpc_ef_preserving_leading_zeros_and_summarizing() {
        assert!(is_dpc_ef(SYNTHETIC_DPC_EF.as_bytes()));
        assert!(!is_dpc_ef(b"col1\tcol2\n1\t2\n"));

        let opened = open_dpc_ef(SYNTHETIC_DPC_EF.as_bytes()).expect("open_dpc_ef");
        let wb = opened.presentation.workbook.as_ref().unwrap();
        assert_eq!(wb.sheets.len(), 2);
        assert_eq!(wb.sheets[0].name, "DPC明細");
        assert_eq!(wb.sheets[1].name, "DPCサマリー");
        // The tabs show the slides' names.
        assert_eq!(opened.presentation.slides[0].name.as_deref(), Some("DPC明細"));
        assert_eq!(opened.presentation.slides[1].name.as_deref(), Some("DPCサマリー"));

        let ShapeKind::Sheet(summary) = &opened.presentation.slides[1].shapes[0].kind else {
            panic!("expected sheet");
        };
        let pid_cell = summary.cells.iter().find(|c| c.row == 1 && c.column == 0).unwrap();
        assert_eq!(pid_cell.text, "0000123456");
        let pts_cell = summary.cells.iter().find(|c| c.row == 1 && c.column == 3).unwrap();
        assert_eq!(pts_cell.text, "390"); // 291*1 + 33*3

        let audit = audit_medical_workbook(&opened.presentation);
        assert!(audit.is_clean(), "{audit:?}");
    }

    fn put_texts(presentation: &mut Presentation, slide: usize, texts: &[(u32, u32, &str)]) {
        let shape = presentation.slides[slide].shapes.iter_mut().find(|sh| matches!(sh.kind, ShapeKind::Sheet(_))).expect("a sheet");
        let ShapeKind::Sheet(sheet) = &mut shape.kind else { unreachable!() };
        let sheet = Arc::make_mut(sheet);
        let mut cells: Vec<SheetCell> = sheet.cells.iter().cloned().collect();
        cells.extend(texts.iter().map(|(r, c, t)| text_cell(*r, *c, t, 0)));
        sheet.cells = cells.into();
    }

    /// GitHub issue #246, 校閲 > 医療データの品質チェック…: every way of writing an era date and no look-alike; names written with variant characters
    /// as groups, not the same spelling twice nor another name; the hidden sheets too, named as hidden.
    #[test]
    fn the_audit_finds_era_dates_and_variant_names_with_their_cells() {
        let mut opened = open_dpc_ef(SYNTHETIC_DPC_EF.as_bytes()).expect("open_dpc_ef");
        let era = ["令和6年4月1日", "平成31年4月30日", "令和元年5月1日", "昭和55年4月1日", "R6.4.1", "H31.4.30", "S55/4/1"];
        let not = ["H2O", "S100", "R2D2", "2024-04-01", "20240401", "令和の診療報酬改定", "平成", "昭和の日"];
        let names = ["髙橋 一郎", "高橋 一郎", "山﨑 花子", "山崎 花子", "渡邊 次郎", "渡邉 次郎", "渡辺 次郎", "佐藤 三郎", "佐藤 三郎", "高田 四郎"];
        let mut texts: Vec<(u32, u32, &str)> = era.iter().enumerate().map(|(i, t)| (20 + i as u32, 0, *t)).collect();
        texts.extend(not.iter().enumerate().map(|(i, t)| (20 + i as u32, 1, *t)));
        texts.extend(names.iter().enumerate().map(|(i, t)| (20 + i as u32, 2, *t)));
        put_texts(&mut opened.presentation, 0, &texts);
        put_texts(&mut opened.presentation, 1, &[(9, 0, "H31.4.30")]);
        let (slide, shape) = (opened.presentation.slides[1].id, opened.presentation.slides[1].shapes[0].id);
        ibis_doc_model::sheet_ops::apply_structure(&mut opened.presentation, &ibis_doc_model::sheet_ops::StructureEdit::HideSheet { sheet: 1, hidden: true, slide, shape });
        assert!(opened.presentation.workbook.as_ref().unwrap().sheets[1].slide.is_none(), "the summary sheet is hidden");

        let audit = audit_medical_workbook(&opened.presentation);
        let refs: Vec<String> = audit.era_dates.iter().map(AuditCell::reference).collect();
        let mut want: Vec<String> = (0..era.len()).map(|i| format!("DPC明細!A{}", 21 + i)).collect();
        want.push("DPCサマリー!A10".to_string());
        assert_eq!(refs, want);
        assert_eq!(audit.era_dates.iter().map(|c| c.hidden).collect::<Vec<_>>(), [vec![false; era.len()], vec![true]].concat());
        let groups: Vec<Vec<String>> = audit.variant_groups.iter().map(|g| g.iter().map(|c| c.text.clone()).collect()).collect();
        assert_eq!(groups, vec![vec!["髙橋 一郎", "高橋 一郎"], vec!["山﨑 花子", "山崎 花子"], vec!["渡邊 次郎", "渡邉 次郎", "渡辺 次郎"]]);
        assert_eq!(AuditCell { sheet: 0, sheet_name: "Sheet 1".into(), hidden: false, row: 1, column: 27, text: String::new() }.reference(), "'Sheet 1'!AB2");
    }
}
