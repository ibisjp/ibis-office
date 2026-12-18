// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0114: 設定 > 拡張子の関連付け is a table: for each format (a row of `settings_associations::FORMATS`) three columns, whether ibisOffice is
//! among the programs the format opens with (プログラムから開く), and whether Explorer shows its thumbnail and its preview. This is the part
//! that does not touch the registry: the settings' keys, the defaults and the migration. (The registry is written by `settings_associations`.)
//!
//! - The state of a cell is the setting `app.file-association.<format>.<column>` (`true` / `false`); a cell with no setting is on, except the
//!   thumbnail and the preview of the Office formats (Word, Excel, PowerPoint) while another program has its handler there (Office's own): those
//!   are off, and the page says so (※).
//! - The first start of the version that has the table (`app.file-association.migrated-version` is not set) puts every cell back to that default,
//!   the ones the user had turned off by hand too (the old page's keys `app.file-association.extensions`, `app.explorer.thumbnail` and
//!   `app.explorer.preview` go). The thumbnail or the preview of an Office format that the user had put in place of Office's stays on. It is done
//!   once: what the user sets afterwards stays through later starts and updates.

use crate::settings::{get, remove, set};

/// The setting that records the migration (the version that did it).
pub const MIGRATED_KEY: &str = "app.file-association.migrated-version";

/// The old page's keys (K0106): read once by the migration, then taken away.
pub const OLD_KEYS: [&str; 3] = ["app.file-association.extensions", "app.explorer.thumbnail", "app.explorer.preview"];

/// The columns of the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    /// ibisOffice is among the programs the format opens with.
    Open,
    /// Explorer shows ibisOffice's thumbnail.
    Thumbnail,
    /// Explorer's preview pane shows ibisOffice's preview.
    Preview,
}

impl Column {
    pub const ALL: [Column; 3] = [Column::Open, Column::Thumbnail, Column::Preview];

    pub fn name(self) -> &'static str {
        match self {
            Column::Open => "open",
            Column::Thumbnail => "thumbnail",
            Column::Preview => "preview",
        }
    }
}

/// A format's id (`docx`, `markdown`, `csv`...): the end of its name's key in `FORMATS`.
pub fn id_of(name_key: &str) -> &str {
    name_key.rsplit('.').next().unwrap_or(name_key)
}

/// The setting of a cell.
pub fn key(id: &str, column: Column) -> String {
    format!("app.file-association.{id}.{}", column.name())
}

/// The formats of Office (Word, Excel, PowerPoint): another program, Office itself, has the thumbnail and the preview of these.
pub fn is_office(id: &str) -> bool {
    ibis_formats::document_types::is_editable_core_extension(id)
}

/// The extensions of a format.
pub fn extensions_of(id: &str) -> Vec<&'static str> {
    crate::settings_associations::FORMATS.iter().find(|(name, _)| id_of(name) == id).map(|(_, e)| e.to_vec()).unwrap_or_default()
}

/// Whether the format's row has a cell in `column` (K0185): "プログラムから開く" always; the thumbnail and the preview only where the app draws the first page of
/// each of its extensions (`ibis_formats::document_types::draws_first_page`, the rule the thumbnail handler itself goes by), so nothing is registered for a format
/// Explorer would then ask ibisOffice for in vain.
pub fn has_column(id: &str, column: Column) -> bool {
    column == Column::Open || extensions_of(id).iter().all(|e| ibis_formats::document_types::draws_first_page(e))
}

/// What a cell with no setting is: on, but for the thumbnail and the preview of an Office format that another program has (`other_has`).
pub fn default_of(id: &str, column: Column, other_has: &dyn Fn(&str, Column) -> bool) -> bool {
    !(column != Column::Open && is_office(id) && other_has(id, column))
}

/// The state of a cell: its setting, else the default.
pub fn value(id: &str, column: Column, other_has: &dyn Fn(&str, Column) -> bool) -> bool {
    match get(&key(id, column)).as_deref().map(str::trim) {
        Some("true") => true,
        Some("false") => false,
        _ => default_of(id, column, other_has),
    }
}

/// Whether the cell was set (by the user or by the migration), not left to the default.
pub fn is_set(id: &str, column: Column) -> bool {
    matches!(get(&key(id, column)).as_deref().map(str::trim), Some("true" | "false"))
}

pub fn set_value(id: &str, column: Column, on: bool) {
    set(&key(id, column), if on { "true" } else { "false" });
}

/// The ids of the table's rows, in order.
pub fn ids() -> Vec<&'static str> {
    crate::settings_associations::FORMATS.iter().map(|(name, _)| id_of(name)).collect()
}

/// Put the cells back to the default once (see the module's text). `ours(id, column)`: whether ibisOffice's handler is registered now for the
/// format (a thumbnail or preview of an Office format the user put in place of Office's stays on). Returns whether it ran.
pub fn migrate(ours: &dyn Fn(&str, Column) -> bool, current: &str) -> bool {
    if get(MIGRATED_KEY).is_some() {
        return false;
    }
    for key in OLD_KEYS {
        remove(key);
    }
    for id in ids() {
        for column in Column::ALL {
            remove(&key(id, column));
            if column != Column::Open && is_office(id) && ours(id, column) {
                set_value(id, column, true);
            }
        }
    }
    set(MIGRATED_KEY, current);
    true
}

/// The state of a column's "すべて" check: every row on, none, or some.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum All {
    On,
    Off,
    Some,
}

pub fn all_of(column: Column, other_has: &dyn Fn(&str, Column) -> bool) -> All {
    let values: Vec<bool> = ids().into_iter().filter(|id| has_column(id, column)).map(|id| value(id, column, other_has)).collect();
    if values.iter().all(|v| *v) {
        All::On
    } else if values.iter().all(|v| !*v) {
        All::Off
    } else {
        All::Some
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tests share one settings file and the same keys: one at a time (the one lock of `crate::test_env`).
    fn settings_dir() -> crate::test_env::Folder {
        crate::test_env::settings_folder()
    }

    fn clear() {
        remove(MIGRATED_KEY);
        for key in OLD_KEYS {
            remove(key);
        }
        for id in ids() {
            for column in Column::ALL {
                remove(&key(id, column));
            }
        }
    }

    const NONE: &dyn Fn(&str, Column) -> bool = &|_, _| false;
    const OFFICE: &dyn Fn(&str, Column) -> bool = &|_, _| true;

    /// E01 (K0114): the CSV row has both extensions, TSV with it (and .tab, K0185); a row for each format of the table.
    #[test]
    fn the_csv_row_has_csv_and_tsv() {
        assert_eq!(extensions_of("csv"), vec!["csv", "tsv", "tab"]);
        assert_eq!(ids().len(), crate::settings_associations::FORMATS.len());
    }

    /// K0185: a row has a thumbnail and a preview cell where the app draws the first page of each of its extensions (every format of the table does now), "プログラムから開く" always.
    #[test]
    fn the_thumbnail_and_preview_cells_follow_what_the_app_draws() {
        for id in ids() {
            let drawn = extensions_of(id).iter().all(|e| ibis_formats::document_types::draws_first_page(e));
            assert!(has_column(id, Column::Open));
            assert_eq!(has_column(id, Column::Thumbnail), drawn, "{id}");
            assert_eq!(has_column(id, Column::Preview), drawn, "{id}");
            assert!(drawn, "{id}: the app draws its first page");
        }
    }

    /// Y2 (K0114): everything is on; the thumbnail and the preview of Word, Excel and PowerPoint are off where another program has them.
    #[test]
    fn the_default_is_on_but_the_thumbnail_and_preview_of_office_formats_with_another_maker() {
        let _guard = settings_dir();
        clear();
        for id in ids() {
            for column in Column::ALL {
                assert!(value(id, column, NONE), "{id} {column:?} with no other maker");
            }
        }
        for id in ids() {
            for column in Column::ALL {
                let expected = !(column != Column::Open && is_office(id));
                assert_eq!(value(id, column, OFFICE), expected, "{id} {column:?} with another maker everywhere");
            }
        }
        // Only where another maker is: Word's thumbnail, not Excel's.
        let only_word_thumbnail: &dyn Fn(&str, Column) -> bool = &|id, c| id == "docx" && c == Column::Thumbnail;
        assert!(!value("docx", Column::Thumbnail, only_word_thumbnail));
        assert!(value("docx", Column::Preview, only_word_thumbnail));
        assert!(value("xlsx", Column::Thumbnail, only_word_thumbnail));
        // A setting wins over the default.
        set_value("docx", Column::Thumbnail, true);
        assert!(value("docx", Column::Thumbnail, OFFICE));
        clear();
    }

    /// C01 (K0114): the old page's settings in any combination, the keys missing, are all put to the default: what the user had turned off
    /// by hand is on again. C02: it is done once.
    #[test]
    fn the_migration_puts_every_cell_to_the_default_once_the_hand_made_offs_too() {
        let _guard = settings_dir();
        let old_states: [(&str, &str, &str); 7] = [
            ("", "", ""),                         // no key (before the page)
            ("", "false", "false"),               // both switches off
            ("docx,xlsx", "true", "false"),       // some extensions, preview off
            ("docx,odt,rtf,md,txt,xlsx,ods,csv,pptx,odp,pdf,xps,ofd,xdw", "true", "true"),
            ("pdf", "false", "true"),
            ("pdf", "true", "false"),
            ("", "true", "true"),                 // an empty list
        ];
        for (extensions, thumbnail, preview) in old_states {
            clear();
            if !extensions.is_empty() || !thumbnail.is_empty() {
                set(OLD_KEYS[0], extensions);
            }
            if !thumbnail.is_empty() {
                set(OLD_KEYS[1], thumbnail);
                set(OLD_KEYS[2], preview);
            }
            set_value("pdf", Column::Open, false); // a cell the new page had set off by hand
            assert!(migrate(NONE, "0.9.0"), "it runs when the version has not migrated");
            for id in ids() {
                for column in Column::ALL {
                    assert!(!is_set(id, column), "{id} {column:?} is back to the default");
                    assert!(value(id, column, NONE));
                }
            }
            for key in OLD_KEYS {
                assert!(get(key).is_none(), "the old key {key} is gone");
            }
            assert_eq!(get(MIGRATED_KEY).as_deref(), Some("0.9.0"));
            // Once: what the user sets after it stays, at the next start and at an update.
            set_value("pdf", Column::Thumbnail, false);
            assert!(!migrate(NONE, "0.9.0"), "the same version does not run it again");
            assert!(!migrate(NONE, "0.10.0"), "an update does not run it again");
            assert!(!value("pdf", Column::Thumbnail, NONE), "the user's change stays");
        }
        clear();
    }

    /// C04 (K0114): the thumbnail or preview of an Office format that the user had put in place of Office's (ibisOffice's handler is there
    /// now) stays on; one that was never replaced goes to the default.
    #[test]
    fn a_handler_the_user_put_in_place_of_offices_is_kept() {
        let _guard = settings_dir();
        clear();
        let replaced: &dyn Fn(&str, Column) -> bool = &|id, c| id == "xlsx" && c == Column::Thumbnail;
        assert!(migrate(replaced, "0.9.0"));
        assert!(is_set("xlsx", Column::Thumbnail) && value("xlsx", Column::Thumbnail, OFFICE), "Excel's thumbnail the user replaced stays on");
        assert!(!value("xlsx", Column::Preview, OFFICE), "Excel's preview was never replaced: the default (off beside Office)");
        assert!(!value("docx", Column::Thumbnail, OFFICE));
        clear();
    }

    /// Y4 (K0114): the "すべて" state of a column.
    #[test]
    fn the_all_row_is_on_off_or_some() {
        let _guard = settings_dir();
        clear();
        assert_eq!(all_of(Column::Thumbnail, NONE), All::On);
        assert_eq!(all_of(Column::Thumbnail, OFFICE), All::Some, "Word, Excel and PowerPoint are off, the others on");
        for id in ids() {
            set_value(id, Column::Preview, false);
        }
        assert_eq!(all_of(Column::Preview, NONE), All::Off);
        set_value("pdf", Column::Preview, true);
        assert_eq!(all_of(Column::Preview, NONE), All::Some);
        clear();
    }

    /// K0114 (Linux, the page's side): the table has the two columns the file manager can give (no preview), and a press off Linux changes the setting only.
    #[test]
    fn the_linux_table_has_two_columns_and_a_press_changes_the_setting() {
        let _guard = settings_dir();
        clear();
        assert_eq!(crate::settings_associations::LINUX_COLUMNS, [Column::Open, Column::Thumbnail]);
        #[cfg(not(target_os = "linux"))]
        {
            assert!(value("pdf", Column::Thumbnail, NONE));
            assert!(crate::settings_associations::linux_press("pdf", Column::Thumbnail, false).is_ok());
            assert!(!value("pdf", Column::Thumbnail, NONE), "the setting follows the press");
        }
        clear();
    }

    /// C05 (K0114): the settings' keys follow the naming rule (lower-case, dotted, hyphens).
    #[test]
    fn the_keys_follow_the_naming_rule() {
        for id in ids() {
            for column in Column::ALL {
                let k = key(id, column);
                assert!(k.starts_with("app.file-association."), "{k}");
                assert!(k.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-'), "{k}");
            }
        }
        assert_eq!(key("markdown", Column::Open), "app.file-association.markdown.open");
    }
}
