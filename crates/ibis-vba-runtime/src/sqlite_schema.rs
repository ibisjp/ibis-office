// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Read-only SQLite schema catalog inspector for VBE SQL code completion (GitHub issue #252 D4).
//!
//! Runs exclusively inside `ibis_vba.dll` (`ibis-vba-runtime`) using the workspace's pure-Rust
//! `turso_core` engine so `ibisOffice.exe` has zero added dependencies or size increase.
//! Every database path is strictly constrained by [`crate::sandbox::resolve_sandbox_file`]
//! (saved workbook's immediate folder only; no `..`, symlinks, ADS, or external paths).

use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use turso_core::{Database, OpenFlags, OpenOptions, PlatformIO, SqliteDialect, Value};

use crate::protocol::SandboxConfig;
use crate::sandbox::resolve_sandbox_file;

const MAX_SQLITE_TABLES: usize = 256;
const MAX_SQLITE_COLUMNS_PER_TABLE: usize = 256;
const SQLITE_MAGIC: &[u8; 16] = b"SQLite format 3\0";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct SqliteTableSchema {
    pub(crate) name: String,
    pub(crate) kind: String,
    pub(crate) columns: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct SqliteCatalog {
    pub(crate) tables: Vec<SqliteTableSchema>,
}

/// Inspect tables, views, and column names of a SQLite 3 database inside the workbook's folder.
pub(crate) fn inspect_sandboxed_sqlite(
    config: &SandboxConfig,
    db_path: &str,
) -> Result<SqliteCatalog, String> {
    let resolved = resolve_sandbox_file(config, db_path, false).map_err(|e| e.message)?;
    inspect_sqlite_file(&resolved)
}

fn inspect_sqlite_file(path: &Path) -> Result<SqliteCatalog, String> {
    let mut magic = [0u8; 16];
    File::open(path)
        .and_then(|mut f| f.read_exact(&mut magic))
        .map_err(|e| format!("failed to open SQLite file: {e}"))?;
    if &magic != SQLITE_MAGIC {
        return Err("file is not a SQLite 3 database".to_owned());
    }

    let path_str = normalize_turso_path(path)?;
    let io = Arc::new(PlatformIO::new().map_err(|e| format!("turso IO error: {e}"))?);
    let options = OpenOptions::new(Arc::new(SqliteDialect)).flags(OpenFlags::ReadOnly);
    let db = Database::open(io, &path_str, options).map_err(|e| format!("SQLite open failed: {e}"))?;
    let conn = db.connect().map_err(|e| format!("SQLite connect failed: {e}"))?;
    conn.set_query_only(true);

    let list_sql = format!(
        "SELECT name, type FROM main.sqlite_schema \
         WHERE type IN ('table', 'view') AND lower(substr(name, 1, 7)) <> 'sqlite_' \
         ORDER BY name LIMIT {MAX_SQLITE_TABLES}"
    );
    let mut stmt = conn.prepare(list_sql).map_err(|e| format!("schema query failed: {e}"))?;
    let rows = stmt.run_collect_rows().map_err(|e| format!("schema rows failed: {e}"))?;

    let mut tables = Vec::with_capacity(rows.len().min(MAX_SQLITE_TABLES));
    for row in rows.into_iter().take(MAX_SQLITE_TABLES) {
        let (name, kind) = match row.as_slice() {
            [Value::Text(n), Value::Text(k)] => (n.as_str().to_owned(), k.as_str().to_owned()),
            _ => continue,
        };
        let escaped = name.replace('"', "\"\"");
        let col_sql = format!("SELECT * FROM main.\"{escaped}\" LIMIT 0");
        let columns = match conn.prepare(col_sql) {
            Ok(col_stmt) => {
                let width = col_stmt.num_columns().min(MAX_SQLITE_COLUMNS_PER_TABLE);
                (0..width)
                    .map(|i| col_stmt.get_column_name(i).into_owned())
                    .collect()
            }
            Err(_) => Vec::new(),
        };
        tables.push(SqliteTableSchema { name, kind, columns });
    }
    Ok(SqliteCatalog { tables })
}

fn normalize_turso_path(path: &Path) -> Result<String, String> {
    let raw = path
        .to_str()
        .ok_or_else(|| "SQLite path is not valid UTF-8".to_owned())?;
    #[cfg(windows)]
    {
        if let Some(stripped) = raw.strip_prefix(r"\\?\") {
            return Ok(stripped.to_owned());
        }
    }
    Ok(raw.to_owned())
}
