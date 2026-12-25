// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Tells the user what became of the files the app keeps for them (`ibis_office_base::kept_file`): one information bar at a time, in every window and in the start window, until it is closed. The one who sets a
//! value is anywhere in the app, so the part calls here and the bar is shown when the app is next idle.

use futures::StreamExt as _;
use gpui_kit::{App, AsyncApp};
use ibis_office_base::kept_file::{self, Notice, Reason, What};
use std::sync::{Mutex, PoisonError};

/// The notices that are not closed yet, the first one shown. (The files are the app's: the same for every window.)
static NOTICES: Mutex<Vec<Notice>> = Mutex::new(Vec::new());

fn notices() -> std::sync::MutexGuard<'static, Vec<Notice>> {
    NOTICES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Called once, when the app starts: shows what the files have to say from now on, also of the last quit; and at the quit writes what waits.
pub fn start(cx: &mut App) {
    let (tell, mut told) = futures::channel::mpsc::unbounded::<Notice>();
    kept_file::on_notice(move |notice| {
        let _ = tell.unbounded_send(notice);
    });
    kept_file::begin();
    cx.spawn(async move |cx: &mut AsyncApp| {
        while let Some(notice) = told.next().await {
            add(&mut notices(), notice);
            cx.update(|cx| cx.refresh_windows());
        }
    })
    .detach();
    cx.on_app_quit(|_| {
        kept_file::finish();
        async {}
    })
    .detach();
}

fn add(all: &mut Vec<Notice>, notice: Notice) {
    // (A file that could not be written: the last reason, or nothing any more.)
    if matches!(notice.what, What::NotSaved(_) | What::Saved) {
        all.retain(|n| n.path != notice.path || !matches!(n.what, What::NotSaved(_)));
    }
    if notice.what != What::Saved {
        all.push(notice);
    }
}

/// The bar is closed: the next notice, if there is one, is shown.
pub(crate) fn close(cx: &mut App) {
    {
        let mut all = notices();
        if !all.is_empty() {
            all.remove(0);
        }
    }
    cx.refresh_windows();
}

/// The scenarios start each with nothing to tell.
#[cfg(feature = "scenarios")]
pub(crate) fn reset() {
    notices().clear();
}

/// The bar's title (which file, by the name its settings have in the app) and message, or `None` when there is nothing to tell.
pub(crate) fn shown() -> Option<(String, String)> {
    notices().first().map(words)
}

fn words(notice: &Notice) -> (String, String) {
    let text = |id: &str| crate::i18n::text(id).to_string();
    let recent = crate::app_data::recent_files_path();
    let title = text(match notice.path.file_name().and_then(|n| n.to_str()).unwrap_or_default() {
        name if recent.as_ref().and_then(|p| p.file_name()).is_some_and(|n| n == name) => "file.recent",
        "autocorrect.tsv" => "xlsx.autocorrect.title",
        "autorecover-config.tsv" => "xlsx.autorecover.settings-title",
        "docx-backup.tsv" | "backup-save-config.tsv" => "xlsx.backupsave.panel-title",
        "error-check.tsv" => "xlsx.error-options.title",
        "ai-key-seal.bin" => "shell.ai.dialog.key",
        "mimeapps.list" => "settings.associations",
        _ => "settings.title",
    });
    let message = match notice.what {
        What::NotSaved(reason) => {
            let first = text("shell.kept-file.not-saved");
            let reason = match reason {
                Reason::InUse => text("shell.kept-file.in-use"),
                Reason::ReadOnly => text("shell.kept-file.read-only"),
                Reason::DiskFull => text("shell.kept-file.disk-full"),
                Reason::Other => String::new(),
            };
            let between = if first.ends_with('\u{3002}') || reason.is_empty() { "" } else { " " };
            format!("{first}{between}{reason}")
        }
        What::Broken => text("shell.kept-file.broken"),
        What::Emptied => text("shell.kept-file.emptied"),
        What::KeysLost => text("shell.kept-file.keys-lost"),
        What::LostAtQuit => text("shell.kept-file.lost-at-quit"),
        What::Saved => String::new(),
    };
    (title, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each kept file has a title of its own in the bar (also when only its name is known: the next start), and one that is not known is of the settings.
    #[test]
    fn the_bar_says_which_file() {
        let title = |file: &str| words(&notice(file, What::LostAtQuit)).0;
        let recent = crate::app_data::recent_files_path().unwrap();
        assert_eq!(title(recent.to_str().unwrap()), crate::i18n::text("file.recent"));
        assert_eq!(title(recent.file_name().unwrap().to_str().unwrap()), crate::i18n::text("file.recent"));
        assert_eq!(title("autocorrect.tsv"), crate::i18n::text("xlsx.autocorrect.title"));
        assert_eq!(title("settings.txt"), crate::i18n::text("settings.title"));
        assert_eq!(title(""), crate::i18n::text("settings.title"));
    }

    fn notice(file: &str, what: What) -> Notice {
        Notice { path: file.into(), what }
    }

    /// One file has one line about its saving: the last reason takes the place of the one before, and what is saved in the end is not shown any more.
    #[test]
    fn a_file_is_told_once_and_goes_when_it_is_saved() {
        let mut all = Vec::new();
        add(&mut all, notice("a/settings.txt", What::NotSaved(Reason::InUse)));
        add(&mut all, notice("a/settings.txt", What::NotSaved(Reason::DiskFull)));
        add(&mut all, notice("a/autocorrect.tsv", What::Broken));
        assert_eq!(all, [notice("a/settings.txt", What::NotSaved(Reason::DiskFull)), notice("a/autocorrect.tsv", What::Broken)]);
        add(&mut all, notice("a/settings.txt", What::Saved));
        assert_eq!(all, [notice("a/autocorrect.tsv", What::Broken)]);
    }
}
