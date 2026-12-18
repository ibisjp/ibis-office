// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #320 (test design `tasks/doc/test-design/issue-320.md`): Access files as an input of the SQL query. The samples are `test/access320/` (made by this PC's Access:
//! `scripts/corpus/access_samples_win.ps1`); where the folder is not there the tests say so and end.
use super::access_source::{access_tables, access_tables_with_password, read_access_table, read_access_table_with_password};
use super::sql_def::SqlInputKind;
use super::sql_source::{run_sql_data, SqlData};
use crate::CellValue;
use std::path::PathBuf;

fn sample(name: &str) -> Option<PathBuf> {
    crate::test_fixture::path(&format!("access320/{name}"))
}

fn text(value: &CellValue) -> &str {
    match value {
        CellValue::Text(t) => t,
        other => panic!("not text: {other:?}"),
    }
}

/// T1: a file of Jet 4 (Access 2000 to 2003) and of ACE (2007 and later) opens, the table is there with its columns in order.
#[test]
fn issue320_opens_each_access_version() {
    for name in ["jet4-types.mdb", "ace-types.accdb"] {
        let Some(path) = sample(name) else { return };
        assert_eq!(access_tables(&path).unwrap(), ["Types"], "{name}");
        let table = read_access_table(&path, "Types").unwrap();
        assert_eq!(&table.names()[..4], ["Id", "YesNoCol", "ByteCol", "IntCol"], "{name}");
        assert_eq!(table.rows.len(), 3, "{name}");
    }
}

/// T2: the system tables (MSys*) are not in the list; the user's tables are, by name.
#[test]
fn issue320_lists_user_tables_and_columns() {
    let Some(path) = sample("ace-japanese.accdb") else { return };
    let tables = access_tables(&path).unwrap();
    assert_eq!(tables, ["Memos", "Order Details", "select", "売上 2026"]);
    let details = read_access_table(&path, "Order Details").unwrap();
    assert_eq!(details.names(), ["OrderId", "Item Name", "Quantity"]);
}

/// T3, T4: each column type of the samples, a row of limits, a row of NULLs; NULL is not an empty text.
#[test]
fn issue320_maps_every_column_type() {
    for name in ["jet4-types.mdb", "ace-types.accdb"] {
        let Some(path) = sample(name) else { return };
        let table = read_access_table(&path, "Types").unwrap();
        let names = table.names();
        let at = |row: usize, column: &str| &table.rows[row][names.iter().position(|n| n == column).unwrap()];
        assert_eq!(at(0, "YesNoCol"), &CellValue::Bool(true), "{name}");
        assert_eq!(at(0, "ByteCol"), &CellValue::Number(255.0));
        assert_eq!(at(0, "IntCol"), &CellValue::Number(-32768.0));
        assert_eq!(at(0, "LongCol"), &CellValue::Number(-2147483648.0));
        assert_eq!(at(0, "SingleCol"), &CellValue::Number(1.5));
        assert_eq!(at(0, "DoubleCol"), &CellValue::Number(3.14159265358979));
        assert_eq!(text(at(0, "CurrencyCol")), "12345.6789", "Currency keeps its four decimals as text");
        assert_eq!(text(at(0, "DateCol")), "1899-12-30", "a date is ISO 8601");
        assert_eq!(text(at(0, "TextCol")), "abc");
        assert_eq!(at(1, "YesNoCol"), &CellValue::Bool(false));
        assert_eq!(at(1, "IntCol"), &CellValue::Number(32767.0));
        assert_eq!(at(1, "LongCol"), &CellValue::Number(2147483647.0));
        assert_eq!(text(at(1, "DateCol")), "9999-12-31");
        assert_eq!(text(at(1, "CurrencyCol")), "-922337203685477.5808");
        // T4: an empty text and a NULL are two things.
        assert_eq!(text(at(1, "TextCol")), "");
        assert_eq!(at(2, "TextCol"), &CellValue::Empty);
        assert_eq!(at(2, "LongCol"), &CellValue::Empty);
        assert_eq!(at(2, "CurrencyCol"), &CellValue::Empty);
        if name.ends_with("accdb") {
            assert_eq!(text(at(0, "DecimalCol")), "123456789012.123456", "Decimal keeps its scale as text");
        }
    }
}

/// T5, T6: Japanese text and an emoji (a surrogate pair) are as they were; a memo of 1, 4,000 and 100,000 characters comes whole.
#[test]
fn issue320_japanese_emoji_and_memo_chains() {
    let Some(path) = sample("ace-japanese.accdb") else { return };
    let sales = read_access_table(&path, "売上 2026").unwrap();
    assert_eq!(sales.names(), ["Id", "品名", "金額", "備考"]);
    assert_eq!(text(&sales.rows[0][1]), "りんご");
    assert_eq!(text(&sales.rows[0][2]), "120.0000");
    assert_eq!(text(&sales.rows[0][3]), "あいうえお 🍎");
    assert_eq!(sales.rows[1][3], CellValue::Empty);
    // The memos go through the temporary database (a memo of 100,000 characters is no spreadsheet cell).
    let inputs = vec![("m".to_string(), stream(&path, "Memos"))];
    let run = run_sql_data(&inputs, "SELECT length(Body) FROM m ORDER BY Id", &[], None).unwrap();
    let lengths: Vec<CellValue> = run.table.rows.iter().map(|r| r[0].clone()).collect();
    assert_eq!(lengths, [1.0, 4_000.0, 100_000.0].map(CellValue::Number));
}

/// T8: a table linked to another file is in the list and is not read (the link is not followed), with words; the file's own table is read.
#[test]
fn issue320_linked_table_is_skipped_with_a_message() {
    let Some(path) = sample("jet4-linked.mdb") else { return };
    assert_eq!(access_tables(&path).unwrap(), ["Own", "Remote"]);
    let own = read_access_table(&path, "Own").unwrap();
    assert_eq!(text(&own.rows[0][1]), "own");
    let error = read_access_table(&path, "Remote").unwrap_err();
    assert!(error.contains("linked") && !error.contains('\u{1}'), "{error}");
}

/// T9, T10: a file with a password: no password and a wrong one give words (no internal mark), the right one opens it.
#[test]
fn issue320_password_none_wrong_right() {
    let Some(path) = sample("ace-password.accdb") else { return };
    let none = access_tables(&path).unwrap_err();
    assert!(none.contains("password") && !none.contains('\u{1}'), "{none}");
    let wrong = access_tables_with_password(&path, Some("not-it")).unwrap_err();
    assert!(wrong.contains("password") && !wrong.contains('\u{1}'), "{wrong}");
    assert_eq!(access_tables_with_password(&path, Some("ibis-test")).unwrap(), ["Secret"]);
    let table = read_access_table_with_password(&path, Some("ibis-test"), "Secret").unwrap();
    assert_eq!(text(&table.rows[0][1]), "hidden");
}

/// A pseudo-random sequence (fixed seed: the same bytes every run).
fn next(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

fn read_everything(path: &std::path::Path) {
    if let Ok(tables) = access_tables(path) {
        for table in tables.iter().take(8) {
            let _ = read_access_table(path, table);
        }
    }
}

/// T11: files that are not Access databases or are damaged end with an error (or an empty result), each in a few seconds, never a hang.
#[test]
fn issue320_corrupt_files_end_with_an_error() {
    let Some(good) = sample("jet4-types.mdb") else { return };
    let bytes = std::fs::read(&good).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("empty", Vec::new()),
        ("one byte", vec![0]),
        ("header only", bytes[..4096.min(bytes.len())].to_vec()),
        ("cut in half", bytes[..bytes.len() / 2].to_vec()),
        ("sqlite", b"SQLite format 3\0".iter().copied().chain(std::iter::repeat_n(0u8, 8192)).collect()),
        ("zeros", vec![0; 65_536]),
        ("text", b"this is not a database\n".repeat(500)),
    ];
    for (name, data) in cases {
        let path = dir.path().join(format!("{}.mdb", name.replace(' ', "-")));
        std::fs::write(&path, data).unwrap();
        let started = ibis_calc::clock::monotonic_nanos().unwrap_or(0);
        let result = access_tables(&path);
        assert!(since(started) < std::time::Duration::from_secs(5), "{name}: took {:?}", since(started));
        assert!(result.is_err(), "{name}: {result:?}");
    }
}

/// T12: a short fuzz: a few bytes of the sample broken, many times (fixed seed); every read ends (an error or rows), no hang, no huge allocation (the run stays in memory and time).
#[test]
fn issue320_fuzz_does_not_panic() {
    let Some(good) = sample("jet4-types.mdb") else { return };
    let bytes = std::fs::read(&good).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fuzz.mdb");
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let started = ibis_calc::clock::monotonic_nanos().unwrap_or(0);
    for _ in 0..300 {
        let mut data = bytes.clone();
        for _ in 0..1 + next(&mut state) % 8 {
            let at = (next(&mut state) as usize) % data.len();
            data[at] = next(&mut state) as u8;
        }
        std::fs::write(&path, &data).unwrap();
        read_everything(&path);
    }
    assert!(since(started) < std::time::Duration::from_secs(120), "{:?}", since(started));
}

/// T15: the file is not changed by reading it (the bytes and the time are the same), and no lock file (.ldb, .laccdb) appears.
#[test]
fn issue320_never_modifies_the_file() {
    let Some(source) = sample("ace-types.accdb") else { return };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("copy.accdb");
    std::fs::copy(&source, &path).unwrap();
    let before = (std::fs::read(&path).unwrap(), std::fs::metadata(&path).unwrap().modified().unwrap());
    read_everything(&path);
    let after = (std::fs::read(&path).unwrap(), std::fs::metadata(&path).unwrap().modified().unwrap());
    assert!(before == after, "the file changed");
    let names: Vec<String> = std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(names, ["copy.accdb"], "no lock file");
    // Read only on the disk too.
    let mut permissions = std::fs::metadata(&path).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&path, permissions.clone()).unwrap();
    assert_eq!(access_tables(&path).unwrap(), ["Types"]);
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    std::fs::set_permissions(&path, permissions).unwrap();
}

fn stream(path: &std::path::Path, table: &str) -> SqlData {
    SqlData::Stream { kind: SqlInputKind::Access, path: path.to_path_buf(), table: Some(table.to_string()) }
}

/// T16, T17, T19: a SELECT over Access tables through the temporary database: with a table whose name has a space or is a keyword, a column named like a keyword, a join of two tables of the
/// file; INSERT and the like are refused.
#[test]
fn issue320_query_join_and_awkward_names() {
    let Some(path) = sample("ace-japanese.accdb") else { return };
    let inputs = vec![("orders".to_string(), stream(&path, "Order Details")), ("kw".to_string(), stream(&path, "select")), ("売上".to_string(), stream(&path, "売上 2026"))];
    let run = run_sql_data(&inputs, "SELECT \"Item Name\", Quantity FROM orders ORDER BY Quantity DESC", &[], None).unwrap();
    assert_eq!(run.table.rows.len(), 2);
    assert_eq!(text(&run.table.rows[0][0]), "nut");
    let run = run_sql_data(&inputs, "SELECT \"from\", \"Name\", name2, \"Say \"\"hi\"\"\" FROM kw", &[], None).unwrap();
    assert_eq!(run.table.rows.len(), 1);
    assert_eq!(text(&run.table.rows[0][3]), "d");
    let run = run_sql_data(&inputs, "SELECT o.\"Item Name\", s.\"品名\" FROM orders o JOIN \"売上\" s ON o.OrderId = s.Id WHERE o.\"Item Name\" = 'bolt'", &[], None).unwrap();
    assert_eq!(run.table.rows.len(), 1);
    assert_eq!(text(&run.table.rows[0][1]), "りんご");
    for sql in ["INSERT INTO orders VALUES (1, 'x', 1)", "ATTACH 'x' AS y", "PRAGMA table_info(orders)"] {
        assert!(run_sql_data(&inputs, sql, &[], None).is_err(), "{sql}");
    }
}

/// T20: rows deleted in Access (not compacted away, so the pages still hold them) do not come out, the same every time.
#[test]
fn issue320_deleted_rows_do_not_appear() {
    let Some(path) = sample("ace-deleted.accdb") else { return };
    let ids = |table: &super::QTable| table.rows.iter().map(|r| r[0].clone()).collect::<Vec<_>>();
    let first = read_access_table(&path, "T").unwrap();
    assert_eq!(ids(&first), [1.0, 3.0, 5.0, 6.0].map(CellValue::Number));
    assert_eq!(ids(&read_access_table(&path, "T").unwrap()), ids(&first));
}

/// Binary values keep their bytes: the text the stream gives is a blob literal for the temporary database.
#[test]
fn issue320_blob_literal_of_a_binary_value() {
    let mut out = String::new();
    super::sql_source::literal_for_tests(&CellValue::Text(format!("{}00ff10", super::access_source::BLOB_PREFIX)), super::QType::Any, &mut out);
    assert_eq!(out, "X'00ff10'");
}

/// T21 (R13): the Access reader is the desktop's only: `jetdb` is in the desktop block of this crate's manifest and in no other, and the module is not built for the browser.
#[test]
fn issue320_access_is_desktop_only() {
    let manifest = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).unwrap();
    let mut block = String::new();
    let mut holders = Vec::new();
    for line in manifest.lines() {
        if line.starts_with('[') {
            block = line.to_string();
        } else if line.trim_start().starts_with("jetdb") {
            holders.push(block.clone());
        }
    }
    assert_eq!(holders.len(), 1, "{holders:?}");
    assert!(holders[0].contains("macos") && holders[0].contains("windows") && holders[0].contains("linux") && !holders[0].contains("wasm"), "{}", holders[0]);
    let query = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/query.rs")).unwrap();
    // The reader is built on the desktop OSes only (the same set as the jetdb dependency above), never on the web.
    let cfg = "#[cfg(any(target_os = \"macos\", target_os = \"windows\", target_os = \"linux\"))]";
    assert!(query.contains(&format!("{cfg}\nmod access_source;")) || query.contains(&format!("{cfg}\r\nmod access_source;")));
}

/// T15 on a file Access has open: the path is given by `IBIS_ACCESS_OPEN_FILE` (the Windows check `scripts/corpus/access_open_check_win.ps1` holds the file with DAO and runs this); it reads, or says why not.
#[test]
#[ignore = "needs a file held open by Access (scripts/corpus/access_open_check_win.ps1)"]
fn issue320_file_open_in_access() {
    let Some(path) = std::env::var_os("IBIS_ACCESS_OPEN_FILE").map(PathBuf::from) else { return };
    match access_tables(&path) {
        Ok(tables) => {
            eprintln!("read while Access has it open: {tables:?}");
            assert!(!tables.is_empty());
        }
        Err(error) => {
            eprintln!("not read while Access has it open: {error}");
            assert!(error.contains("Access"), "{error}");
        }
    }
}

/// T14: a query that ends in an error while its input is being loaded (a table that is not there; a table that cannot be read half way) leaves no temporary database behind: the folder
/// it was given is empty again.
#[test]
fn issue320_a_failed_load_cleans_up() {
    let Some(path) = sample("ace-types.accdb") else { return };
    let parent = tempfile::tempdir().unwrap();
    let missing = vec![("t".to_string(), stream(&path, "No such table"))];
    assert!(super::sql_source::run_sql_in(parent.path(), &missing, "SELECT * FROM t", &[], None).is_err());
    assert_eq!(std::fs::read_dir(parent.path()).unwrap().count(), 0, "after a table that is not there");
    // A file that breaks half way: the columns come, then a damaged page.
    let good = std::fs::read(&path).unwrap();
    let mut state = 0xDEAD_BEEF_u64;
    for round in 0..20 {
        let mut data = good.clone();
        for _ in 0..4 {
            let at = 4096 + (next(&mut state) as usize) % (data.len() - 4096);
            data[at] = next(&mut state) as u8;
        }
        let damaged = parent.path().join(format!("damaged{round}.accdb"));
        std::fs::write(&damaged, &data).unwrap();
        let inputs = vec![("t".to_string(), stream(&damaged, "Types"))];
        let _ = super::sql_source::run_sql_in(parent.path(), &inputs, "SELECT * FROM t", &[], None);
        std::fs::remove_file(&damaged).unwrap();
        assert_eq!(std::fs::read_dir(parent.path()).unwrap().count(), 0, "after round {round}");
    }
}

/// T13: a table of a million rows is streamed into the temporary database and queried (the file is made by `scripts/corpus/access_big_check_win.ps1`, whose path is in
/// `IBIS_ACCESS_BIG_FILE`): the count and the sum are right and it ends in time; the script measures the process's peak memory.
#[test]
#[ignore = "needs the big file of scripts/corpus/access_big_check_win.ps1"]
fn issue320_large_table_streams_within_limits() {
    let Some(path) = std::env::var_os("IBIS_ACCESS_BIG_FILE").map(PathBuf::from) else { return };
    let started = ibis_calc::clock::monotonic_nanos().unwrap_or(0);
    let inputs = vec![("t".to_string(), stream(&path, "Big"))];
    let run = run_sql_data(&inputs, "SELECT count(*), sum(Id) FROM t", &[], None).unwrap();
    eprintln!("1,000,000 rows: {:?} in {:?}", run.table.rows[0], since(started));
    assert_eq!(run.table.rows[0][0], CellValue::Number(1_000_000.0));
    assert_eq!(run.table.rows[0][1], CellValue::Number(499_999_500_000.0));
}

/// The time since `started` (from `ibis_calc::clock`, not `Instant`, which the clock rule forbids).
fn since(started: u64) -> std::time::Duration {
    std::time::Duration::from_nanos(ibis_calc::clock::monotonic_nanos().unwrap_or(0).saturating_sub(started))
}

/// T1 (Jet 3, Access 97), T7 (calculated columns; attachment and multi-value columns), the emoticons: the public samples of the Jackcess project (Apache-2.0; `test/github-issue/320/`, kept by hand and not committed:
/// `V1997/testV1997.mdb`, `V1997/test2V1997.mdb`, `V2010/calcFieldTestV2010.accdb`, `V2010/complexDataTestV2010.accdb`, `V2007/complexDataTestV2007.accdb`, `V2010/testEmoticonsV2010.accdb`,
/// https://github.com/jahlborn/jackcess/tree/master/src/test/data). A file that is not there is left out. What the reader gives today is written down: a Jet 3 file opens; a calculated column has its value; an
/// attachment, a multi-value and a version-history column are the key of the hidden table that holds their items (a number), not the items (the gap is reported with this test); a binary that does not fit a cell makes
/// that table unreadable, in words.
#[test]
fn issue320_public_samples_open() {
    let open = |name: &str| crate::test_fixture::path(&format!("github-issue/320/{name}"));
    if let Some(path) = open("testV1997.mdb") {
        assert_eq!(access_tables(&path).unwrap(), ["Table1", "Table2", "Table3", "Table4"], "Jet 3 (Access 97)");
        let table = read_access_table(&path, "Table1").unwrap();
        assert_eq!((table.rows.len(), table.names().len()), (2, 9));
        assert_eq!(text(&table.rows[1][0]), "abcdefg");
    }
    if let Some(path) = open("test2V1997.mdb") {
        let error = read_access_table(&path, "MSP_PROJECTS").map(|t| t.rows.len()).unwrap_err().to_string();
        assert!(error.contains("RESERVED_BINARY_DATA"), "the table that cannot be read says which column: {error}");
    }
    if let Some(path) = open("calcFieldTestV2010.accdb") {
        let table = read_access_table(&path, "Table1").unwrap();
        let names = table.names();
        let at = |row: usize, column: &str| &table.rows[row][names.iter().position(|n| n == column).unwrap()];
        assert_eq!(text(at(0, "LastFirst")), "Wayne, Bruce", "a calculated column has its value");
        assert_eq!(text(at(0, "Salary")), "1000000.0000");
    }
    for name in ["complexDataTestV2010.accdb", "complexDataTestV2007.accdb"] {
        let Some(path) = open(name) else { continue };
        let table = read_access_table(&path, "Table1").unwrap();
        let names = table.names();
        for column in ["multi-value-data", "attach-data"] {
            let at = names.iter().position(|n| n == column).unwrap_or_else(|| panic!("{name}: {column}"));
            assert!(matches!(table.rows[1][at], CellValue::Number(_)), "{name}: {column} is the key of the items today");
        }
        assert_eq!(text(&table.rows[1][2]), "row2-memo");
    }
    if let Some(path) = open("testEmoticonsV2010.accdb") {
        let table = read_access_table(&path, "data").unwrap();
        assert_eq!((table.rows.len(), text(&table.rows[0][1])), (80, "a\u{1F600}a"));
    }
}

/// T7 (self-made ACE sample `test/access320/ace-complex.accdb`, made by this PC's Access DAO in `scripts/corpus/access_samples_win.ps1`):
/// calculated columns (numeric `Total = [UnitPrice] * [Qty]` and text `FullLabel = [ItemName] & " (" & [Qty] & ")"`) carry their values;
/// multi-value (`Tags`) and attachment (`Files`) columns keep their complex-table keys (numbers) without losing the rest of the row, and can be queried via Turso.
#[test]
fn issue320_self_made_attachment_multivalue_calculated() {
    let Some(path) = sample("ace-complex.accdb") else { return };
    assert_eq!(access_tables(&path).unwrap(), ["Complex"]);
    let table = read_access_table(&path, "Complex").unwrap();
    let names = table.names();
    assert_eq!(names, ["Id", "ItemName", "UnitPrice", "Qty", "Total", "FullLabel", "Tags", "Files"]);
    assert_eq!(table.rows.len(), 2);
    let at = |row: usize, col: &str| &table.rows[row][names.iter().position(|n| n == col).unwrap()];
    assert_eq!(text(at(0, "ItemName")), "Widget");
    assert_eq!(at(0, "Total"), &CellValue::Number(1000.0));
    assert_eq!(text(at(0, "FullLabel")), "Widget (4)");
    assert!(matches!(at(0, "Tags"), CellValue::Number(_)), "multi-value key: {:?}", at(0, "Tags"));
    assert!(matches!(at(0, "Files"), CellValue::Number(_)), "attachment key: {:?}", at(0, "Files"));
    assert_eq!(text(at(1, "ItemName")), "部品A");
    assert_eq!(at(1, "Total"), &CellValue::Number(3600.0));
    assert_eq!(text(at(1, "FullLabel")), "部品A (3)");
    assert!(matches!(at(1, "Tags"), CellValue::Number(_)), "multi-value key row 2: {:?}", at(1, "Tags"));
    let inputs = vec![("c".to_string(), stream(&path, "Complex"))];
    let run = run_sql_data(&inputs, "SELECT ItemName, Total, FullLabel FROM c ORDER BY Id", &[], None).unwrap();
    assert_eq!(run.table.rows.len(), 2);
    assert_eq!(run.table.rows[0][1], CellValue::Number(1000.0));
    assert_eq!(text(&run.table.rows[1][2]), "部品A (3)");
}
