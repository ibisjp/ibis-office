// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! 送信ログ (#229): a record of what was sent to an AI service: when, where to (the host), how many characters, which range. **Never the
//! text, the key or a file name.** Off by default (`app.ai.send-log`); a log that exists can be opened, shown in the file manager and
//! deleted whether the switch is on or not.
//!
//! One file, `ai-send-log.tsv` in the app's data folder (`ibisOffice/`), a line for each send: `time<TAB>host<TAB>characters<TAB>range`.
//! The sending (a later stage) calls [`record`]; this stage has the page's buttons and the file.

#![cfg_attr(target_family = "wasm", allow(dead_code))]

use std::path::{Path, PathBuf};

/// The log's file name.
pub const FILE_NAME: &str = ibis_office_base::app_data::SEND_LOG_FILE;

/// The folder the log is in (the app's data folder), when there is one.
#[cfg(not(target_family = "wasm"))]
pub fn folder() -> Option<PathBuf> {
    Some(ibis_office_base::app_data::local_base()?.join("ibisOffice"))
}

#[cfg(target_family = "wasm")]
pub fn folder() -> Option<PathBuf> {
    None
}

/// What a line says. The range is a word (`instruction`, `selection`, `document`) and the place it was read from (`Sheet1!A1:D20`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub host: String,
    pub characters: usize,
    pub range: String,
}

/// A line without the characters that would break the format (a tab or a line break in a range name).
fn clean(field: &str) -> String {
    field.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

/// Add a line to the log in `folder` (made when it is not there). `time` is the local time as text.
pub fn record_in(folder: &Path, time: &str, entry: &Entry) -> std::io::Result<()> {
    use std::io::Write as _;
    std::fs::create_dir_all(folder)?;
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(folder.join(FILE_NAME))?;
    writeln!(file, "{}\t{}\t{}\t{}", clean(time), clean(&entry.host), entry.characters, clean(&entry.range))
}

/// Add a line to the log when the switch is on. A log that cannot be written is told in the app's own log, not to the user (the send is
/// what they asked for).
pub fn record(entry: &Entry) {
    if !super::connection::send_log_enabled() {
        return;
    }
    let Some(folder) = folder() else { return };
    let now = crate::clock::local_now();
    let time = format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", now.year, now.month, now.day, now.hour, now.minute, now.second);
    if let Err(error) = record_in(&folder, &time, entry) {
        log::warn!("the AI send log was not written: {error}");
    }
}

/// How many log files there are in `folder` and their size together (the delete asks with them).
pub fn summary_in(folder: &Path) -> Option<(usize, u64)> {
    let meta = std::fs::metadata(folder.join(FILE_NAME)).ok()?;
    meta.is_file().then_some((1, meta.len()))
}

/// The log's files and size, when there is a log.
pub fn summary() -> Option<(usize, u64)> {
    summary_in(&folder()?)
}

/// Delete the log in `folder`.
pub fn delete_in(folder: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(folder.join(FILE_NAME)) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

pub fn delete() -> std::io::Result<()> {
    match folder() {
        Some(folder) => delete_in(&folder),
        None => Ok(()),
    }
}

/// The log's path (for 開く).
pub fn path() -> Option<PathBuf> {
    Some(folder()?.join(FILE_NAME))
}

/// A size as the confirmation says it: bytes under 1 KB, else KB with one decimal under 10 KB, then whole KB, then MB.
pub fn size_text(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 10 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.)
    } else if bytes < 1024 * 1024 {
        format!("{} KB", (bytes as f64 / 1024.).round() as u64)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024. * 1024.))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let dir = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/test-ai-send-log")).join(name);
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// L1: a line has the time, the host, the characters and the range, and nothing else; the text and the key are not in the file.
    #[test]
    fn ai229_send_log_has_only_when_where_how_much_which() {
        let folder = dir("lines");
        assert_eq!(summary_in(&folder), None, "no log yet");
        record_in(&folder, "2026-11-27 10:00:00", &Entry { host: "api.openai.com".into(), characters: 320, range: "selection:Sheet1!A1:D20".into() }).unwrap();
        record_in(&folder, "2026-11-27 10:00:05", &Entry { host: "localhost:11434".into(), characters: 12, range: "instruction\twith\nbreaks".into() }).unwrap();
        let text = std::fs::read_to_string(folder.join(FILE_NAME)).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], "2026-11-27 10:00:00\tapi.openai.com\t320\tselection:Sheet1!A1:D20");
        assert_eq!(lines[1].split('\t').count(), 4, "a tab or a line break in a field cannot make a fifth column: {}", lines[1]);
        let (count, size) = summary_in(&folder).unwrap();
        assert_eq!((count, size), (1, text.len() as u64));
    }

    /// L4: the delete takes the log away and is not an error when there is none.
    #[test]
    fn deleting_the_log_removes_it() {
        let folder = dir("delete");
        record_in(&folder, "t", &Entry { host: "h".into(), characters: 1, range: "r".into() }).unwrap();
        delete_in(&folder).unwrap();
        assert_eq!(summary_in(&folder), None);
        delete_in(&folder).unwrap();
    }

    #[test]
    fn sizes_are_told_in_the_unit_the_confirmation_needs() {
        assert_eq!(size_text(900), "900 B");
        assert_eq!(size_text(2048), "2.0 KB");
        assert_eq!(size_text(48 * 1024), "48 KB");
        assert_eq!(size_text(3 * 1024 * 1024), "3.0 MB");
    }
}
