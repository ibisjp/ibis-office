// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #323 (d): a big Office package is opened by position and saved by position (the saved file is made as a stream, never held in memory). The size the start is from is turned down to 1 byte here
//! (`IBIS_POSITIONED_READ_FROM`), so that a small file takes that way; the setting is put back when the scenario ends.
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("shell::k0323_d_a_package_opened_by_position_is_saved_by_position", positioned_open_and_save)]
}

/// Puts `IBIS_POSITIONED_READ_FROM` back as it was.
struct Setting(Option<std::ffi::OsString>);

impl Setting {
    fn set(value: &str) -> Self {
        let old = std::env::var_os("IBIS_POSITIONED_READ_FROM");
        // SAFETY: the scenarios of a process run one after the other, on this thread.
        unsafe { std::env::set_var("IBIS_POSITIONED_READ_FROM", value) };
        Self(old)
    }
}

impl Drop for Setting {
    fn drop(&mut self) {
        // SAFETY: as above.
        unsafe {
            match &self.0 {
                Some(old) => std::env::set_var("IBIS_POSITIONED_READ_FROM", old),
                None => std::env::remove_var("IBIS_POSITIONED_READ_FROM"),
            }
        }
    }
}

/// What a window makes of `test/editing/pptx-plan.pptx` with no edit, saved to `name`: the whole file read (the setting off) or opened by position (on), and whether it was by position.
fn saved_with_no_edit(positioned: bool, name: &str) -> (Vec<u8>, bool) {
    let _setting = Setting::set(if positioned { "1" } else { "99999999999" });
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    let by_position = s.with(|e, _| e.source.as_ref().is_some_and(|source| source.is_file_backed()));
    let path = s.save_as(name);
    let left_over = std::fs::read_dir(path.parent().unwrap()).unwrap().flatten().any(|f| f.file_name().to_string_lossy().ends_with(".ibis-saving"));
    assert!(!left_over, "no temporary file is left");
    (std::fs::read(&path).unwrap(), by_position)
}

fn positioned_open_and_save() {
    // The same window, the same no edit: the file saved is the same whether the file was read whole or by position (saved as a stream).
    let (whole, by_position) = saved_with_no_edit(false, "whole-copy.pptx");
    assert!(!by_position);
    let (positioned, by_position) = saved_with_no_edit(true, "positioned-copy.pptx");
    assert!(by_position, "opened by position");
    assert!(positioned == whole, "saved by position it is the file saved from the whole read ({} against {} bytes)", positioned.len(), whole.len());
    let original = std::fs::read(crate::shell::scenario::fixture("test/editing/pptx-plan.pptx")).unwrap();
    // Edited and saved by position: the text is in the saved file, which opens, and the parts that were not changed are the original's.
    let _setting = Setting::set("1");
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    let before = s.with(|e, _| e.slide().shapes[1].text_body().unwrap().text());
    s.double_click_shape(1);
    s.key("end");
    s.type_text("!");
    s.key("escape");
    let path = s.save_as("positioned-edited.pptx");
    let saved = s.reopen();
    assert_eq!(saved.slides[0].shapes[1].text_body().unwrap().text(), format!("{before}!"));
    let (a, b) = (ibis_formats::zip::Archive::new(&original).unwrap(), std::fs::read(&path).unwrap());
    let edited = ibis_formats::zip::Archive::new(&b).unwrap();
    // (The picture of the first page as it was is not saved after an edit, nor its relationship: PowerPoint does not keep it either, K0374.)
    let kept: Vec<_> = a.names().into_iter().filter(|n| !n.starts_with("docProps/thumbnail") && n != "_rels/.rels").collect();
    let same = kept.iter().filter(|n| a.read(n).unwrap() == edited.read(n).unwrap()).count();
    assert!(same + 2 >= kept.len(), "only the part of the slide (and the like) changed: {same} of {} parts are the same", kept.len());
}
