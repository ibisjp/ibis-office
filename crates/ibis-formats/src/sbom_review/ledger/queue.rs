// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/279)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use super::*;

/// A calendar day (year, month, day). Compared field by field, so the earlier day is the smaller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Day(i64, u32, u32);

impl Day {
    /// The day, if the month and the day exist in that year (a real calendar day: 2026-02-30 is none).
    fn new(year: i64, month: u32, day: u32) -> Option<Self> {
        use ibis_calc::eval::convert::{civil_from_days, days_from_civil};
        if !(0..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
            return None;
        }
        let normalised = civil_from_days(days_from_civil(year, i64::from(month), i64::from(day)));
        (normalised == (year, month, day)).then_some(Self(year, month, day))
    }
}

impl std::fmt::Display for Day {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.0, self.1, self.2)
    }
}

/// A due date written as `YYYY-MM-DD`, `YYYY/MM/DD` or `YYYY年M月D日`.
fn parse_due(text: &str) -> Option<Day> {
    let text = text.trim();
    let number = |part: &str| (!part.is_empty() && part.len() <= 4 && part.bytes().all(|b| b.is_ascii_digit())).then(|| part.parse::<u32>().ok()).flatten();
    let parts: Vec<&str> = if let Some(rest) = text.strip_suffix('日') {
        let (year, rest) = rest.split_once('年')?;
        let (month, day) = rest.split_once('月')?;
        vec![year, month, day]
    } else {
        let separator = if text.contains('-') { '-' } else { '/' };
        text.split(separator).collect()
    };
    let [year, month, day] = parts.as_slice() else { return None };
    Day::new(i64::from(number(year)?), number(month)?, number(day)?)
}

/// Today, from the clock the calculation engine uses (not the system clock directly: it is the same on the web).
fn today() -> Option<Day> {
    let serial = ibis_calc::eval::convert::today_serial(false)?;
    let (year, month, day) = ibis_calc::eval::convert::date_from_serial(serial, false);
    Day::new(year, month, day)
}

pub(super) fn due_text(sheet: &Sheet, row: u32, column: u32, date1904: bool) -> Option<String> {
    let cell = sheet.cell(row, column)?;
    let CellValue::Number(serial) = cell.value else {
        return None;
    };
    let code = &sheet.styles.get(cell.style as usize)?.number_format;
    // Pasting an ISO date can leave its serial in a General-formatted deadline cell.
    let pasted_date = code.eq_ignore_ascii_case("General") && serial.fract() == 0.0;
    if !(ibis_calc::numfmt::is_date_format(code) || pasted_date)
        || !(0.0..2_958_466.0).contains(&serial)
    {
        return None;
    }
    let (year, month, day) =
        ibis_calc::eval::convert::date_from_serial(serial.floor() as i64, date1904);
    Some(Day::new(year, month, day)?.to_string())
}

fn reasons(item: &Previous, today: Day) -> Vec<&'static str> {
    let [owner, due, decision, _, _, flag] = &item.tracking;
    let decision = decision.trim().to_ascii_lowercase();
    let deferred = matches!(
        decision.as_str(),
        "deferred" | "risk accepted" | "accepted risk" | "延期" | "リスク受容"
    );
    let closed = matches!(
        decision.as_str(),
        "fixed"
            | "not affected"
            | "not_affected"
            | "closed"
            | "修正済み"
            | "影響なし"
            | "対応済み"
            | "完了"
    );
    let active = !item.version.is_empty() && !closed;
    let mut reasons = Vec::new();
    if flag.ends_with(" · review required") {
        reasons.push("Scan change requires review");
    }
    if active && owner.trim().is_empty() {
        reasons.push("Owner missing");
    }
    if active || deferred {
        match parse_due(due) {
            Some(date) if date < today => reasons.push(if deferred {
                "Exception expired · review required"
            } else {
                "Response overdue"
            }),
            None if !due.trim().is_empty() => reasons.push("Due date could not be read"),
            None if deferred => reasons.push("Exception deadline missing"),
            _ => {}
        }
    }
    reasons
}

/// Build a snapshot for a specific date without changing the source review.
fn action_queue_xlsx(book: &Presentation, today: Day) -> Result<Vec<u8>, String> {
    let rows = previous(book)?
        .into_iter()
        .filter_map(|(((ecosystem, package), id), item)| {
            let reasons = reasons(&item, today);
            if reasons.is_empty() {
                return None;
            }
            let mut row = vec![
                reasons.join(" / "),
                ecosystem,
                package,
                id.clone(),
                item.version,
            ];
            row.extend(item.tracking);
            row.push(item.last_reported);
            row.push(advisory_url(&id).unwrap_or_default());
            Some(row)
        })
        .collect::<Vec<_>>();
    let summary = format!("{} finding(s) require attention as of {today}.", rows.len());
    workbook([
        ("Action required", &[
            "Reasons", "Ecosystem", "Package", "OSV ID", "Latest version",
            "Owner", "Due date", "Decision", "Rationale", "Evidence", "Review flag",
            "Last reported versions", "Advisory URL",
        ], rows),
        ("Notes", &["Scope"], vec![
            vec![summary],
            vec!["A snapshot of the source review. Record decisions in the original workbook and reopen this view to refresh it.".into()],
        ]),
    ])
}

/// Build an action queue using the local date.
pub fn open_action_queue(book: &Presentation) -> Result<crate::Opened, String> {
    let bytes = action_queue_xlsx(book, today().ok_or("The date of today is not known")?)?;
    crate::open(bytes).map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(owner: &str, due: &str, decision: &str) -> Previous {
        Previous {
            version: "1.0".into(),
            tracking: [
                owner.into(),
                due.into(),
                decision.into(),
                "Keep this rationale".into(),
                String::new(),
                String::new(),
            ],
            ..Previous::default()
        }
    }

    #[test]
    fn obligations_change_with_the_calendar_without_a_new_scan() {
        let today = parse_due("2026-11-23").unwrap();
        assert_eq!(
            reasons(&item("", "2026-11-22", ""), today),
            ["Owner missing", "Response overdue"]
        );
        assert!(reasons(&item("Alice", "2026-11-23", "延期"), today).is_empty());
        assert_eq!(
            reasons(&item("Alice", "2026年11月22日", "延期"), today),
            ["Exception expired · review required"]
        );
        assert_eq!(
            reasons(&item("Alice", "", "Risk accepted"), today),
            ["Exception deadline missing"]
        );
        assert_eq!(
            reasons(&item("Alice", "2026-02-30", ""), today),
            ["Due date could not be read"]
        );

        let mut fixed = item("", "2026/11/22", "Fixed");
        assert!(reasons(&fixed, today).is_empty());
        fixed.tracking[5] = "Re-detected · review required".into();
        assert_eq!(reasons(&fixed, today), ["Scan change requires review"]);
        fixed.tracking[5] = "Not reported in latest scan".into();
        fixed.version.clear();
        assert!(reasons(&fixed, today).is_empty());
    }

    #[test]
    fn dates_and_pasted_serials_use_the_workbook_epoch() {
        use ibis_doc_model::{
            CellStyle,
            sheet::{CellKind, SheetCell},
        };
        for date1904 in [false, true] {
            let value = CellValue::Number(ibis_calc::eval::convert::serial_from_date(
                2026, 11, 22, date1904,
            ) as f64);
            let mut sheet = Sheet::default();
            sheet.styles = vec![CellStyle {
                number_format: "m/d/yy".into(),
                ..CellStyle::default()
            }];
            sheet.cells = vec![SheetCell {
                row: 1,
                column: 0,
                text: "11/22/26".into(),
                kind: CellKind::of(&value),
                value,
                formula: None,
                style: 0,
                phonetic: None,
                runs: None,
            }]
            .into();
            assert_eq!(
                due_text(&sheet, 1, 0, date1904).as_deref(),
                Some("2026-11-22")
            );
            sheet.styles[0].number_format = "General".into();
            assert_eq!(
                due_text(&sheet, 1, 0, date1904).as_deref(),
                Some("2026-11-22")
            );
            sheet.cells[0].value = CellValue::Number(7.5);
            assert!(due_text(&sheet, 1, 0, date1904).is_none());
        }
    }

    #[test]
    fn dated_snapshot_keeps_original_decision_and_rationale() {
        let mut row = vec![
            "npm",
            "demo",
            "1.0",
            "TEST-1",
            "",
            "https://osv.dev/vulnerability/TEST-1",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
        row.extend(item("Alice", "2026-11-22", "Deferred").tracking);
        row.push(String::new());
        let source = crate::open(workbook([("Findings", HEADERS, vec![row])]).unwrap()).unwrap();
        let report = crate::open(
            action_queue_xlsx(&source.presentation, parse_due("2026-11-23").unwrap()).unwrap(),
        )
        .unwrap();
        let sheet = sheet_of_slide(&report.presentation.slides[0]).unwrap();
        assert_eq!(
            sheet.cell(1, 0).unwrap().text,
            "Exception expired · review required"
        );
        assert_eq!(sheet.cell(1, 7).unwrap().text, "Deferred");
        assert_eq!(sheet.cell(1, 8).unwrap().text, "Keep this rationale");
        assert_eq!(
            findings_sheet(&source.presentation)
                .unwrap()
                .cell(1, 8)
                .unwrap()
                .text,
            "Deferred"
        );
    }
}
