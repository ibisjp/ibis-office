// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! 「常に読み取り専用で開く」 (GitHub issue #460; design `tasks/doc/test-design/issue-460.md`): a file set so (Excel's `fileSharing
//! readOnlyRecommended`, Word's `w:writeProtection w:recommended`, PowerPoint's `p1710:readonlyRecommended`: `ibis_formats` reads them) opens
//! read-only with an info bar (the user's words, 2026-12-20), on the three screens and the Web, as PowerPoint opens it (measured, Microsoft 365, 2026-12-19; the user's decision
//! D1, the C plan: no question): 読み取り専用 in the title, no edit, every Save asks for another name (as a file with the read-only attribute,
//! #331), until ［編集］ on the bar. The bar is the shell's (`infobar.rs`, `base_infobar_kind`), not a screen's; the edits stop by
//! `BaseEditor::is_read_only`, as with a password to modify. Every way a person opens a file comes to `BaseEditor::open_read`, or on the Web to
//! `open_web_bytes` (design D5): both put the bar up by `shows_bar`.
//!
//! No bar: a window opened read-only (`--read-only`: ［編集］ must not lift it), a file with a password to modify (its own window asks first
//! and settles it: Excel asks once), and what opens a file with no person (`--export`, MCP). Read again in its window, the file keeps the state
//! it had (design D4). Set in an open window, the setting takes effect the next time the file is opened (R16).

use gpui_kit::{Context, Window};

use crate::editor::BaseEditor;

/// Whether a file read as `presentation` opens with the bar: set so, in a window that is not read-only (`--read-only`) already, and with no
/// password to modify.
pub fn shows_bar(presentation: &ibis_doc_model::Presentation, read_only_window: bool) -> bool {
    recommended(presentation) && !read_only_window && presentation.modify_verifier.is_none()
}

/// Whether `presentation` is set to 「常に読み取り専用で開く」 (a document keeps it in its flow).
pub fn recommended(presentation: &ibis_doc_model::Presentation) -> bool {
    presentation.read_only_recommended || presentation.flow.as_ref().is_some_and(|f| f.read_only_recommended)
}

impl BaseEditor {
    /// Whether the file read (`loaded`) opens with the bar (`reloading`: the state it had, when it is read again in its window).
    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn bar_of(&self, loaded: &crate::read_file::Loaded, reloading: Option<bool>) -> bool {
        if let Some(bar) = reloading {
            return bar;
        }
        shows_bar(&loaded.presentation, self.read_only) && loaded.foreign_original.is_none() && !loaded.xml_view
    }

    /// The bar up (`on`) or down: up, the file is read-only as a file with the read-only attribute is (#331: 読み取り専用 in the title, saved
    /// under another name) and not edited (`is_read_only`); down, as its attribute says.
    pub fn set_read_only_bar(&mut self, on: bool, window: &mut Window) {
        self.read_only_bar = on;
        #[cfg(not(target_family = "wasm"))]
        let attribute = self.path.as_ref().is_some_and(|p| std::fs::metadata(p).is_ok_and(|m| m.permissions().readonly()));
        #[cfg(target_family = "wasm")]
        let attribute = false;
        self.file_read_only = on || attribute;
        self.refresh_window_title(window);
    }

    /// ［編集］ on the bar: the file is edited and saved as usual (the setting stays in it: Excel and PowerPoint keep it).
    pub fn lift_read_only_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_read_only_bar(false, window);
        // The keys go to the document again (the bar's button took the focus), as in Office.
        self.focus_handle.focus(window, cx);
        cx.notify();
    }
}

impl crate::editor::BaseEditor {
    /// Whether the open file is set to 「常に読み取り専用で開く」.
    pub fn is_read_only_recommended_set(&self) -> bool {
        recommended(self.presentation())
    }

    /// 読み取り専用を推奨 on or off (the workbook's: `Command::SetReadOnlyRecommended`, saved where Excel reads it; #460 D2).
    pub fn toggle_read_only_recommended_setting(&mut self, cx: &mut gpui_kit::Context<Self>) {
        let next = !self.is_read_only_recommended_set();
        self.execute(vec![ibis_doc_model::Command::SetReadOnlyRecommended { read_only_recommended: next }], cx);
    }
}

#[cfg(test)]
mod tests {
    /// #460 T25 (the C plan, design R6・R14): the bar of 「常に読み取り専用で開く」 is decided in one place, the shell's, for the three screens:
    /// ① no screen's crate names the bar in its product's code (neither when it shows nor what its button does: the shell's); ② the shell
    /// gives it (`Some(InfoBarKind::ReadOnlyRecommended)`) in one place; ③ there is no question any more (its words and `ask_read_only_recommended`
    /// are not used); ④ the bar's words are one set for the three screens (Office's 「このファイル」), not a screen's keys.
    #[test]
    fn issue460_t25_the_bar_is_decided_in_one_place() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut in_screens = Vec::new();
        let mut gives = Vec::new();
        let mut question = Vec::new();
        let mut words = Vec::new();
        for krate in ["ibis-office-shell", "ibis-office-docx", "ibis-office-xlsx", "ibis-office-pptx", "ibis-office-app", "ibis-office-base"] {
            let mut stack = vec![root.join(krate).join("src")];
            while let Some(dir) = stack.pop() {
                for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        if path.file_name().is_some_and(|n| n != "tests") {
                            stack.push(path);
                        }
                        continue;
                    }
                    if path.extension().is_none_or(|e| e != "rs") {
                        continue;
                    }
                    let text = std::fs::read_to_string(&path).unwrap_or_default();
                    let name = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
                    // (The product's code: this test names them too.)
                    let product = text.split("#[cfg(test)]").next().unwrap_or_default();
                    let screen = ["ibis-office-docx/", "ibis-office-xlsx/", "ibis-office-pptx/"].iter().any(|k| name.starts_with(k));
                    for (i, line) in product.lines().enumerate() {
                        let line = line.trim_start();
                        if line.starts_with("//") {
                            continue;
                        }
                        let at = format!("{name}:{}", i + 1);
                        if screen && line.contains("InfoBarKind::ReadOnlyRecommended") {
                            in_screens.push(at.clone());
                        }
                        if line.contains("Some(InfoBarKind::ReadOnlyRecommended)") || line.contains("Some(crate::infobar::InfoBarKind::ReadOnlyRecommended)") {
                            gives.push(at.clone());
                        }
                        if line.contains("\"shell.read-only-recommended.message\"") || line.contains("ask_read_only_recommended(") {
                            question.push(at.clone());
                        }
                        // (The bar's (bar id, button id, title key, message key, button key).)
                        if !screen && line.contains("InfoBarKind::ReadOnlyRecommended =>") && line.contains("(\"") {
                            words.push((at, line.to_string()));
                        }
                    }
                }
            }
        }
        assert!(in_screens.is_empty(), "① no screen decides the bar or runs its button: {in_screens:?}");
        assert_eq!(gives.len(), 1, "② the bar is given in one place: {gives:?}");
        assert!(gives[0].starts_with("ibis-office-shell/"), "② in the shell: {gives:?}");
        assert!(question.is_empty(), "③ no question: {question:?}");
        assert_eq!(words.len(), 1, "④ one set of the bar's words: {words:?}");
        for screen_key in ["\"docx.", "\"xlsx.", "\"pptx."] {
            assert!(!words[0].1.contains(screen_key), "④ the words are the three screens', not a screen's ({screen_key}): {words:?}");
        }
    }
}
