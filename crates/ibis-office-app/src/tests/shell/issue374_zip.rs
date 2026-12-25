// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #374 (design: `tasks/doc/test-design/issue-374.md`) in the window: a docx, xlsx and pptx whose zip is broken (V01, V09, V13) opened as 開く… opens a file (T08),
//! and a file that opens with a broken part saved, saved in another format and copied by AutoRecover (T09). The window goes on in each.

use super::Scenario;

const CENTRAL: [u8; 4] = [0x50, 0x4b, 0x01, 0x02];

fn u16_at(z: &[u8], at: usize) -> usize {
    u16::from_le_bytes(z[at..at + 2].try_into().unwrap()) as usize
}

fn u32_at(z: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(z[at..at + 4].try_into().unwrap())
}

/// The places of the central records of `z` and their names (the end record's place of the directory, then record after record).
fn centrals(z: &[u8]) -> Vec<(usize, String)> {
    let end = z.windows(4).rposition(|w| w == [0x50, 0x4b, 0x05, 0x06]).unwrap();
    let mut p = u32_at(z, end + 16) as usize;
    let mut out = Vec::new();
    while p + 46 <= end && z[p..p + 4] == CENTRAL {
        let n = u16_at(z, p + 28);
        out.push((p, String::from_utf8_lossy(&z[p + 46..p + 46 + n]).into_owned()));
        p += 46 + n + u16_at(z, p + 30) + u16_at(z, p + 32);
    }
    out
}

/// V01 (the extra length of the last record 0xfff0, the issue), V09 (the last record's local header at 0xffffffff), V13 (the last record names the first one's local header).
fn broken(good: &[u8]) -> Vec<(&'static str, Vec<u8>)> {
    let cs = centrals(good);
    let (first, last) = (cs[0].0, cs.last().unwrap().0);
    let mut v01 = good.to_vec();
    v01[last + 30..last + 32].copy_from_slice(&0xfff0u16.to_le_bytes());
    let mut v09 = good.to_vec();
    v09[last + 42..last + 46].copy_from_slice(&u32::MAX.to_le_bytes());
    let mut v13 = good.to_vec();
    let local = u32_at(good, first + 42);
    v13[last + 42..last + 46].copy_from_slice(&local.to_le_bytes());
    vec![("V01", v01), ("V09", v09), ("V13", v13)]
}

/// The CRC of a `docProps/` part changed (V15): the file opens, and the part is broken.
fn with_a_broken_part(good: &[u8]) -> Vec<u8> {
    let (at, _) = centrals(good).into_iter().find(|(_, n)| n.starts_with("docProps/")).expect("a docProps part");
    let mut z = good.to_vec();
    z[at + 16..at + 20].copy_from_slice(&0xdead_beefu32.to_le_bytes());
    z
}

fn kinds() -> [(&'static str, ibis_formats::Kind, &'static str); 3] {
    [("docx", ibis_formats::Kind::Document, "odt"), ("xlsx", ibis_formats::Kind::Workbook, "ods"), ("pptx", ibis_formats::Kind::Presentation, "odp")]
}

/// Opens `path` as 開く… does (in the start window) and gives back whether a document is shown, and the message box's text.
fn open(s: &mut Scenario, path: std::path::PathBuf) -> (bool, Option<String>) {
    s.update(move |e, window, cx| e.open_path(path, None, window, cx));
    s.wait(500);
    s.with(|e, _| (e.has_document, e.alert.as_ref().map(|(t, m)| format!("{t} {m}"))))
}

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue374_t08_a_broken_zip_is_refused_with_a_reason_and_the_window_goes_on", t08_refused_with_a_reason),
        ("shell::issue374_t09_a_file_with_a_broken_part_saves_and_autorecovers", t09_saves_and_autorecovers),
    ]
}

/// T08 (I1, I2): V01, V09 and V13 of a docx, xlsx and pptx (nine): refused with the box that says why, or opened and saved (as itself and in another format); the window goes on.
fn t08_refused_with_a_reason() {
    for (ext, kind, other) in kinds() {
        let good = ibis_formats::blank_file(kind).unwrap();
        for (case, z) in broken(&good) {
            let mut s = Scenario::start_view();
            let path = s.dir().join(format!("{case}.{ext}"));
            std::fs::write(&path, &z).unwrap();
            let (shown, alert) = open(&mut s, path.clone());
            if shown {
                let p = path.clone();
                let _ = s.update(move |e, window, _| e.save_to(p, window));
                let q = s.dir().join(format!("{case}-other.{other}"));
                let _ = s.update(move |e, window, _| e.save_to(q, window));
            } else {
                let alert = alert.unwrap_or_else(|| panic!("{ext} {case}: not opened, and no box says why"));
                assert!(alert.trim().len() > 1, "{ext} {case}: the box says why ({alert})");
                assert!(!alert.contains(&crate::shell::i18n::text("file.read-crashed").to_string()), "{ext} {case}: the reader panicked ({alert})");
            }
            // The window goes on: a menu still opens.
            s.key("escape");
            s.settle();
            if !shown {
                // The app remembers the last damaged file for the File menu's 「修復」, until it opens: the scenarios after this one have the line grey again.
                std::fs::write(&path, &good).unwrap();
                let mut shown = open(&mut s, path).0;
                for _ in 0..100 {
                    if shown {
                        break;
                    }
                    s.wait(100);
                    shown = s.with(|e, _| e.has_document);
                }
                assert!(shown, "{ext} {case}: the whole file opens in its place");
            }
            drop(s);
        }
    }
}

/// T09 (I2, AutoRecover): a docx, xlsx and pptx (Office's files of test/editing) whose `docProps/` part has a wrong CRC (V15: it opens) is edited by one letter, copied by AutoRecover (the snapshot the
/// timer writes), saved as itself and in another format: each a success or an error, never a panic.
fn t09_saves_and_autorecovers() {
    for ((ext, _, other), file) in kinds().into_iter().zip(["editing/docx-report.docx", "editing/xlsx-cell-images-excel.xlsx", "editing/pptx-plan.pptx"]) {
        let good = std::fs::read(ibis_doc_model::test_fixture::require(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
        let mut s = Scenario::start_view();
        let path = s.dir().join(format!("broken-part.{ext}"));
        std::fs::write(&path, with_a_broken_part(&good)).unwrap();
        let (shown, alert) = open(&mut s, path.clone());
        assert!(shown, "{ext}: a file with one broken part that is not needed opens ({alert:?})");
        s.type_text("a");
        s.settle();
        let snapshot = s.update(|e, _, _| e.write_autorecover_snapshot());
        if let Ok(p) = &snapshot {
            let _ = std::fs::remove_file(p);
        }
        let p = path.clone();
        let _ = s.update(move |e, window, _| e.save_to(p, window));
        let q = s.dir().join(format!("broken-part-other.{other}"));
        let _ = s.update(move |e, window, _| e.save_to(q, window));
        s.key("escape");
        s.settle();
        drop(s);
    }
}
