// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #263 stage 1: データ > 複数のファイルを SQL で集計…. Design: `tasks/doc/test-design/263-sql-reports.md` (U1... are the panel's numbers; the
//! engine's T1... are tested in `ibis-doc-model`). The inputs are CSV files made under `target/`; the run goes through the panel (files added, SQL typed,
//! 実行) and ends in the クエリ エディター with the result.
use crate::ext::*;
use ibis_doc_model::query::Source;
use ibis_doc_model::CellValue;
use std::path::PathBuf;

pub(super) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::issue263_u1_files_added_get_table_names", u1_aliases),
        ("xlsx::issue263_u2_a_join_runs_and_opens_in_the_query_editor", u2_join),
        ("xlsx::issue263_u3_a_bad_sql_or_an_over_limit_check_stays_in_the_panel", u3_refused),
        ("xlsx::issue263_u4_the_saved_query_keeps_names_not_folders", u4_saved),
    ]
}

fn folder(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target").join(format!("issue263-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("orders.csv"), "id,store_id,amount\n1,1,100\n2,1,50.5\n3,2,10\n4,9,5\n").unwrap();
    std::fs::write(dir.join("stores.csv"), "id,region\n1,East\n2,West\n").unwrap();
    dir
}

/// A sheet with the panel open and the two files added.
fn with_inputs(name: &str) -> (crate::shell::scenario::Scenario, PathBuf) {
    let dir = folder(name);
    let mut s = super::new_sheet();
    s.size(1200., 800.);
    s.update(|e, w, cx| e.open_sql_query_panel(None, w, cx));
    let files = vec![dir.join("orders.csv"), dir.join("stores.csv")];
    s.update(|e, w, cx| e.add_sql_input_files(files, w, cx));
    (s, dir)
}

fn type_sql(s: &mut crate::shell::scenario::Scenario, sql: &str, check: Option<(&str, &str)>) {
    let (sql, check) = (sql.to_string(), check.map(|(a, b)| (a.to_string(), b.to_string())));
    s.update(move |e, w, cx| {
        let p = e.wb().panels.sql_query.as_ref().expect("the panel");
        p.sql.update(cx, |t, cx| t.set_value(sql, w, cx));
        if let Some((check_sql, max)) = check {
            p.check_sql.update(cx, |t, cx| t.set_value(check_sql, w, cx));
            p.check_max.update(cx, |t, cx| t.set_value(max, w, cx));
        }
    });
}

fn message(s: &mut crate::shell::scenario::Scenario) -> String {
    s.with(|e, _| e.wb().panels.sql_query.as_ref().map(|p| p.message.clone()).unwrap_or_default())
}

/// Waits (a few times) for the background run to give its result to the editor.
fn wait_run(s: &mut crate::shell::scenario::Scenario) {
    for _ in 0..200 {
        s.wait(50);
        if s.with(|e, _| e.wb().panels.query_editor.is_some() || e.wb().panels.sql_query.as_ref().is_some_and(|p| !p.message.is_empty())) {
            return;
        }
    }
}

fn u1_aliases() {
    let (mut s, dir) = with_inputs("u1");
    let aliases = s.with(|e, cx| e.wb().panels.sql_query.as_ref().unwrap().inputs.iter().map(|i| i.alias.read(cx).value().to_string()).collect::<Vec<_>>());
    assert_eq!(aliases, ["orders", "stores"]);
    // The same file again gets another name, one that cannot be a table name is turned into one.
    s.update(|e, w, cx| e.add_sql_input_files(vec![PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target").join("issue263-u1").join("orders.csv")], w, cx));
    let aliases = s.with(|e, cx| e.wb().panels.sql_query.as_ref().unwrap().inputs.iter().map(|i| i.alias.read(cx).value().to_string()).collect::<Vec<_>>());
    assert_eq!(aliases, ["orders", "stores", "orders_2"]);
    let _ = std::fs::remove_dir_all(dir);
}

fn u2_join() {
    let (mut s, dir) = with_inputs("u2");
    type_sql(&mut s, "SELECT s.region AS region, SUM(o.amount) AS total FROM orders o JOIN stores s ON o.store_id = s.id GROUP BY s.region ORDER BY s.region", None);
    s.update(|e, w, cx| e.run_sql_panel(w, cx));
    wait_run(&mut s);
    let (rows, names) = s.with(|e, _| {
        let ed = e.wb().panels.query_editor.as_ref().expect("the query editor opened with the result");
        (ed.source.rows.clone(), ed.source.names())
    });
    assert_eq!(names, ["region", "total"]);
    assert_eq!(rows, vec![vec![CellValue::Text("East".into()), CellValue::Number(150.5)], vec![CellValue::Text("West".into()), CellValue::Number(10.0)]]);
    assert!(s.with(|e, _| e.wb().panels.sql_query.is_none()), "the panel is closed");
    let _ = std::fs::remove_dir_all(dir);
}

fn u3_refused() {
    let (mut s, dir) = with_inputs("u3");
    type_sql(&mut s, "DROP TABLE orders", None);
    s.update(|e, w, cx| e.run_sql_panel(w, cx));
    assert!(!message(&mut s).is_empty(), "a DROP is refused in the panel");
    assert!(s.with(|e, _| e.wb().panels.query_editor.is_none()));
    // A check over its limit: the 4th order has no store.
    let check = "SELECT COUNT(*) FROM orders o LEFT JOIN stores s ON o.store_id = s.id WHERE s.id IS NULL";
    type_sql(&mut s, "SELECT COUNT(*) AS n FROM orders", Some((check, "0")));
    s.update(|e, w, cx| e.run_sql_panel(w, cx));
    wait_run(&mut s);
    assert!(s.with(|e, _| e.wb().panels.query_editor.is_none()), "nothing is loaded when the check is over");
    assert!(message(&mut s).contains('1'), "the message names the value: {}", message(&mut s));
    // With room for it, it loads.
    type_sql(&mut s, "SELECT COUNT(*) AS n FROM orders", Some((check, "1")));
    s.update(|e, w, cx| e.run_sql_panel(w, cx));
    wait_run(&mut s);
    assert!(s.with(|e, _| e.wb().panels.query_editor.is_some()));
    let _ = std::fs::remove_dir_all(dir);
}

fn u4_saved() {
    let (mut s, dir) = with_inputs("u4");
    type_sql(&mut s, "SELECT COUNT(*) AS n FROM orders", None);
    s.update(|e, w, cx| e.run_sql_panel(w, cx));
    wait_run(&mut s);
    let source = s.with(|e, _| e.wb().panels.query_editor.as_ref().unwrap().query.source.clone());
    let Source::Sql { sql, inputs, .. } = &source else { panic!("a SQL source: {source:?}") };
    assert_eq!(sql, "SELECT COUNT(*) AS n FROM orders");
    assert_eq!(inputs.iter().map(|i| (i.alias.as_str(), i.name.as_str())).collect::<Vec<_>>(), [("orders", "orders.csv"), ("stores", "stores.csv")]);
    let text = ibis_doc_model::query::encode_queries(&[ibis_doc_model::query::Query::new("Q", source.clone())], &[]);
    assert!(!text.contains("issue263") && !text.contains("target"), "no folder in the saved text: {text:?}");
    let _ = std::fs::remove_dir_all(dir);
}
