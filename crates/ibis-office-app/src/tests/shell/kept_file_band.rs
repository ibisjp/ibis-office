// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The information bar about the files of the user's settings (`kept_file_notice`; the test design `tasks/doc/test-design/kept-files.md`, T46): it is drawn in the three screens and in the start window when a
//! file cannot be written, the app goes on, and it goes when it is closed or when the file is written.
use crate::shell::infobar::InfoBarKind;
use crate::shell::scenario::{Scenario, button_probe};
use ibis_formats::Kind;
use ibis_office_base::kept_file::{Step, fault};
use std::io::ErrorKind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("shell::kept_file_band_is_shown_in_every_window_until_it_is_closed_or_saved", band)]
}

const KEY: &str = "test.kept-file-band";
const CLOSE: &str = "infobar-btn-kept-file-close";

/// Whether the bar is in the window as it is drawn now.
fn is_drawn(s: &mut Scenario) -> bool {
    button_probe::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    button_probe::bounds(CLOSE).is_some()
}

fn band() {
    let _probe = button_probe::Probe::new();
    let file = ibis_office_base::settings::directory().unwrap().join("settings.txt");
    let written = |value: &str| std::fs::read_to_string(&file).unwrap_or_default().lines().any(|l| l == format!("{KEY}={value}"));
    for kind in [None, Some(Kind::Document), Some(Kind::Workbook), Some(Kind::Presentation)] {
        let mut s = kind.map_or_else(Scenario::start_view, Scenario::new_document);
        s.settle();
        assert!(!is_drawn(&mut s), "{kind:?}: nothing to tell yet");
        // Full: the change holds, the bar says why, once however many changes there are.
        fault::set(Some((Step::Half, fault::Fault::Fails(ErrorKind::StorageFull))));
        for value in ["1", "2"] {
            crate::shell::settings::set(KEY, value);
        }
        s.settle();
        assert_eq!(crate::shell::settings::get(KEY).as_deref(), Some("2"), "{kind:?}");
        assert!(!written("2"), "{kind:?}");
        assert!(is_drawn(&mut s), "{kind:?}: the bar is drawn");
        let name = kind.map_or("start".to_string(), |k| format!("{k:?}"));
        s.screenshot(&format!("kept_file_band_{name}"));
        if kind.is_some() {
            assert_eq!(s.with(|e, _| e.infobar_kind()), Some(InfoBarKind::KeptFile));
        }
        button_probe::click(&mut s, CLOSE);
        s.settle();
        assert!(!is_drawn(&mut s), "{kind:?}: closed, and nothing is told twice");
        // Written with the next change: told again when it fails again, and gone by itself when it is in the file.
        fault::set(None);
        crate::shell::settings::set(KEY, "3");
        assert!(written("3"), "{kind:?}");
        fault::set(Some((Step::Made, fault::Fault::Fails(ErrorKind::PermissionDenied))));
        crate::shell::settings::set(KEY, "4");
        s.settle();
        assert!(is_drawn(&mut s), "{kind:?}: told again");
        fault::set(None);
        crate::shell::settings::remove(KEY);
        s.settle();
        assert!(!is_drawn(&mut s), "{kind:?}: saved");
    }
}
