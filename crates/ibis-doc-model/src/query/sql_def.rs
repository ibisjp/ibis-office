// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/263)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The definition of a SQL query's inputs and checks (what the book stores; GitHub issue #263). It is in every build; running it is
//! `sql_source` (desktop only).

/// The most inputs of one SQL query.
pub const MAX_INPUTS: usize = 8;
/// The longest SQL text, in bytes (only the SQL source reads it).
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux", target_family = "wasm"))]
pub const MAX_SQL_BYTES: usize = 16 * 1024;

/// The kind of file an input is read from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SqlInputKind {
    Csv,
    Parquet,
    Sqlite,
    ArrowIpc,
    JsonLines,
    Avro,
    /// A Microsoft Access file (.mdb, .accdb), read only (GitHub issue #320; the desktop's only: the browser build reads no such file).
    Access,
}

impl SqlInputKind {
    /// The word kept in the saved definition.
    pub fn word(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Parquet => "parquet",
            Self::Sqlite => "sqlite",
            Self::ArrowIpc => "arrow",
            Self::JsonLines => "json-lines",
            Self::Avro => "avro",
            Self::Access => "access",
        }
    }

    pub fn from_word(word: &str) -> Option<Self> {
        Some(match word {
            "csv" => Self::Csv,
            "parquet" => Self::Parquet,
            "sqlite" => Self::Sqlite,
            "arrow" => Self::ArrowIpc,
            "json-lines" => Self::JsonLines,
            "avro" => Self::Avro,
            "access" => Self::Access,
            _ => return None,
        })
    }

    /// The extensions of the files of this kind.
    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Csv => &["csv", "tsv", "txt"],
            Self::Parquet => &["parquet"],
            Self::Sqlite => &["sqlite", "sqlite3", "db"],
            Self::ArrowIpc => &["arrow", "ipc", "feather"],
            Self::JsonLines => &["jsonl", "ndjson"],
            Self::Avro => &["avro"],
            Self::Access => &["mdb", "accdb"],
        }
    }

    /// The kind of a file by its extension.
    pub fn of_file(name: &str) -> Option<Self> {
        let extension = name.rsplit_once('.')?.1.to_ascii_lowercase();
        [Self::Csv, Self::Parquet, Self::Sqlite, Self::ArrowIpc, Self::JsonLines, Self::Avro, Self::Access].into_iter().find(|kind| kind.extensions().contains(&extension.as_str()))
    }
}

/// An input of a SQL query: what is stored in the book (the file's name, never its folder).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SqlInput {
    /// The table name in the SQL.
    pub alias: String,
    /// The file's name.
    pub name: String,
    pub kind: SqlInputKind,
    /// The table of a SQLite file.
    pub table: Option<String>,
}

/// A saved check: a `SELECT` whose first value must not exceed `max` (e.g. the number of rows that did not join).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SqlCheck {
    pub name: String,
    pub sql: String,
    pub max: i64,
}

/// A table name written as an identifier of the SQL (letters, digits and `_`; the first not a digit).
pub fn valid_alias(alias: &str) -> bool {
    let mut chars = alias.chars();
    matches!(chars.next(), Some(c) if c.is_alphabetic() || c == '_') && alias.chars().all(|c| c.is_alphanumeric() || c == '_') && alias.len() <= 64
}


/// A table name for a file: its name without the extension, with anything that cannot be in a table name turned into `_`, and a number added
/// if another input already has it.
pub fn alias_for_file(file_name: &str, taken: &[String]) -> String {
    let stem = file_name.rsplit_once('.').map_or(file_name, |(stem, _)| stem);
    let mut base: String = stem.chars().map(|c| if c.is_alphanumeric() || c == '_' { c } else { '_' }).take(60).collect();
    if base.is_empty() || base.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        base.insert(0, '_');
    }
    let used = |name: &str| taken.iter().any(|t| t.eq_ignore_ascii_case(name));
    if !used(&base) {
        return base;
    }
    (2..).map(|n| format!("{base}_{n}")).find(|name| !used(name)).unwrap_or(base)
}

/// For each input, the picked file (by its name, ignoring case) that is its file; `None` where none of the files has that name.
pub fn match_files<P: Clone>(inputs: &[SqlInput], picked: &[(String, P)]) -> Vec<Option<P>> {
    inputs.iter().map(|input| picked.iter().find(|(name, _)| name.eq_ignore_ascii_case(&input.name)).map(|(_, path)| path.clone())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aliases_are_table_names_and_unique() {
        assert_eq!(alias_for_file("orders.csv", &[]), "orders");
        assert_eq!(alias_for_file("2026 sales-final.parquet", &[]), "_2026_sales_final");
        assert_eq!(alias_for_file("取引.csv", &[]), "取引");
        assert_eq!(alias_for_file("orders.tsv", &["Orders".into()]), "orders_2");
        assert_eq!(alias_for_file(".csv", &[]), "_");
        assert!(valid_alias(&alias_for_file("a b.c.csv", &[])));
    }

    #[test]
    fn files_are_matched_by_name() {
        let input = |name: &str| SqlInput { alias: "a".into(), name: name.into(), kind: SqlInputKind::Csv, table: None };
        let picked = vec![("Stores.CSV".to_string(), 1), ("orders.csv".to_string(), 2)];
        assert_eq!(match_files(&[input("orders.csv"), input("stores.csv"), input("none.csv")], &picked), vec![Some(2), Some(1), None]);
    }
}
