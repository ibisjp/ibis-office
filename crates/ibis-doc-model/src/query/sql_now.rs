// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The time in a SQL query of the in-memory database (the browser version's, GitHub issue #263). Turso reads the time of `'now'`, `CURRENT_TIMESTAMP`, `CURRENT_DATE` and
//! `CURRENT_TIME` from `std::time::SystemTime`, which panics on wasm32-unknown-unknown (the page fails with `unreachable`), and not from its IO's clock. So the words are
//! replaced by the time as text before the query runs, from the clock the app gave the calculator (the browser's `Date.now()`): `datetime('now')` becomes
//! `datetime('2026-12-03 01:23:45')`, which gives the same text, `CURRENT_DATE` becomes `'2026-12-03'`.
//!
//! The text is read as a SQL lexer reads it: what is inside a string (`'now'` in a longer text), a quoted name (`"now"`, `` `now` ``, `[now]`) or a comment is not touched.

/// The text of `seconds` after 1970-01-01 00:00:00 UTC as `(date, time)`: `("2026-12-03", "01:23:45")`.
// limit-ok: not a recursion (`civil` does not call itself; the lint takes `civil(` in the next function's text for a call): a fixed number of steps of integer arithmetic
fn civil(seconds: i64) -> (String, String) {
    let days = seconds.div_euclid(86_400);
    let rest = seconds.rem_euclid(86_400);
    // Howard Hinnant's days-to-civil (a day count to a year, a month and a day of the proleptic Gregorian calendar).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (format!("{year:04}-{month:02}-{day:02}"), format!("{:02}:{:02}:{:02}", rest / 3_600, rest % 3_600 / 60, rest % 60))
}

/// `sql` with the time words replaced by the time of `seconds` (UTC, as SQLite's `'now'` is).
// limit-ok: the output is the input's length plus 16 bytes for each time word, and the SQL is at most MAX_SQL_BYTES (`validate_select`, sql_def.rs: 16 KiB) before it is run
pub(super) fn with_time(sql: &str, seconds: i64) -> String {
    let (date, time) = civil(seconds);
    let bytes = sql.as_bytes();
    let mut out = String::with_capacity(sql.len() + 16);
    let mut i = 0;
    // `from` is the start of the part not copied yet.
    let mut from = 0;
    while i < bytes.len() {
        match bytes[i] {
            // A string: `''` is a quote inside it. `'now'` alone is the time.
            b'\'' => {
                let start = i;
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\'' {
                        if bytes.get(i + 1) == Some(&b'\'') {
                            i += 2;
                            continue;
                        }
                        break;
                    }
                    i += 1;
                }
                let end = (i + 1).min(bytes.len());
                if end - start == 5 && sql[start + 1..start + 4].eq_ignore_ascii_case("now") && bytes[start + 4] == b'\'' {
                    out.push_str(&sql[from..start]);
                    out.push_str(&format!("'{date} {time}'"));
                    from = end;
                }
                i = end;
            }
            // A quoted name: `"..."` and `` `...` `` double their quote inside; `[...]` has no escape.
            q @ (b'"' | b'`') => {
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == q {
                        if bytes.get(i + 1) == Some(&q) {
                            i += 2;
                            continue;
                        }
                        break;
                    }
                    i += 1;
                }
                i = (i + 1).min(bytes.len());
            }
            b'[' => {
                while i < bytes.len() && bytes[i] != b']' {
                    i += 1;
                }
                i = (i + 1).min(bytes.len());
            }
            b'-' if bytes.get(i + 1) == Some(&b'-') => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                i += 2;
                while i < bytes.len() && !(bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/')) {
                    i += 1;
                }
                i = (i + 2).min(bytes.len());
            }
            c if c.is_ascii_alphabetic() || c == b'_' => {
                let start = i;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] >= 0x80) {
                    i += 1;
                }
                let word = &sql[start..i];
                let text = if word.eq_ignore_ascii_case("current_timestamp") {
                    Some(format!("'{date} {time}'"))
                } else if word.eq_ignore_ascii_case("current_date") {
                    Some(format!("'{date}'"))
                } else if word.eq_ignore_ascii_case("current_time") {
                    Some(format!("'{time}'"))
                } else {
                    None
                };
                if let Some(text) = text {
                    out.push_str(&sql[from..start]);
                    out.push_str(&text);
                    from = i;
                }
            }
            // Other bytes (a digit, an operator, the bytes of a multi-byte character) are copied as they are.
            _ => i += 1,
        }
    }
    out.push_str(&sql[from..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // 2023-11-14 22:13:20 UTC.
    const AT: i64 = 1_700_000_000;

    #[test]
    fn the_calendar_is_right_over_the_years() {
        assert_eq!(civil(0), ("1970-01-01".to_string(), "00:00:00".to_string()));
        assert_eq!(civil(AT), ("2023-11-14".to_string(), "22:13:20".to_string()));
        // 2024-02-29 12:00:00 (a leap day), 2000-03-01 00:00:00 (after the 400-year leap day), 1969-12-31 23:59:59 (before 1970).
        assert_eq!(civil(1_709_208_000), ("2024-02-29".to_string(), "12:00:00".to_string()));
        assert_eq!(civil(951_868_800), ("2000-03-01".to_string(), "00:00:00".to_string()));
        assert_eq!(civil(-1), ("1969-12-31".to_string(), "23:59:59".to_string()));
        assert_eq!(civil(4_102_444_799), ("2099-12-31".to_string(), "23:59:59".to_string()));
    }

    #[test]
    fn every_time_word_is_replaced() {
        assert_eq!(with_time("SELECT datetime('now')", AT), "SELECT datetime('2023-11-14 22:13:20')");
        assert_eq!(with_time("SELECT date('NOW'), time('Now')", AT), "SELECT date('2023-11-14 22:13:20'), time('2023-11-14 22:13:20')");
        assert_eq!(with_time("SELECT julianday('now', '-1 day'), strftime('%s', 'now')", AT), "SELECT julianday('2023-11-14 22:13:20', '-1 day'), strftime('%s', '2023-11-14 22:13:20')");
        assert_eq!(with_time("SELECT CURRENT_TIMESTAMP, current_date, Current_Time", AT), "SELECT '2023-11-14 22:13:20', '2023-11-14', '22:13:20'");
        assert_eq!(with_time("SELECT x FROM t WHERE d > current_date AND e < CURRENT_TIMESTAMP", AT), "SELECT x FROM t WHERE d > '2023-11-14' AND e < '2023-11-14 22:13:20'");
    }

    #[test]
    fn what_is_in_a_string_a_name_or_a_comment_is_left_alone() {
        for sql in [
            "SELECT 'it is now' FROM t",
            "SELECT 'now and then' FROM t",
            "SELECT 'current_timestamp' FROM t",
            "SELECT 'it''s now', 'nowx' FROM t WHERE a = 'current_date'",
            "SELECT \"now\", \"current_date\" FROM t",
            "SELECT `now`, `current_time` FROM t",
            "SELECT [current_timestamp] FROM t",
            "SELECT 1 -- now, current_date\n",
            "SELECT 1 /* current_timestamp 'now' */",
            "SELECT current_timestamp_x, my_current_date, current_dates, now FROM t",
            "SELECT 'a' AS \"it's current_date\" FROM t",
            "SELECT '日本語 now' FROM t",
        ] {
            assert_eq!(with_time(sql, AT), sql, "{sql}");
        }
    }

    #[test]
    fn a_string_that_is_only_now_is_replaced_even_after_an_escaped_quote_before_it() {
        assert_eq!(with_time("SELECT 'it''s', datetime('now')", AT), "SELECT 'it''s', datetime('2023-11-14 22:13:20')");
        assert_eq!(with_time("SELECT '日本', datetime('now') -- now\n, date('now')", AT), "SELECT '日本', datetime('2023-11-14 22:13:20') -- now\n, date('2023-11-14 22:13:20')");
    }

    #[test]
    fn text_that_ends_early_is_given_back_as_it_is() {
        for sql in ["SELECT 'now", "SELECT \"now", "SELECT [now", "SELECT 1 /* now", "SELECT 1 -- now", "'", "\"", "", "SELECT current_"] {
            assert_eq!(with_time(sql, AT), sql, "{sql}");
        }
        // A word at the very end is replaced.
        assert_eq!(with_time("SELECT CURRENT_DATE", AT), "SELECT '2023-11-14'");
    }
}
