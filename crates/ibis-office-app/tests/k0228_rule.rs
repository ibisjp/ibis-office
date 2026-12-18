// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0228 (tasks/doc/test-design/k0228-panel-keyboard.md) T06 and T07, looked for in the source: how a part of a pane or a dialog takes the keyboard is decided in ONE place
//! (`ibis-office-shell`'s `chrome/`, `chrome/keyboard.rs`); a screen does not keep a focus of its own for a part.

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "tests") {
                continue;
            }
            walk(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The code of a file without its tests and its comment lines.
fn code_of(path: &Path) -> String {
    let all = std::fs::read_to_string(path).unwrap_or_default();
    let code = all.split("#[cfg(test)]").next().unwrap_or_default();
    code.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n")
}

/// The parts of `chrome/` that do NOT take the keyboard themselves, each with the reason. Every other file of `chrome/` has a mark of taking it (below).
const NO_FOCUS: &[(&str, &str)] = &[
    ("action_bar.rs", "its buttons are the shared Button (a focus handle of its own); the ring is drawn from `focused(bool)` for the keyboard of a dialog (message_box.rs)"),
    ("binding.rs", "wires a field to a value; the parts it makes are the ones that take the keyboard"),
    ("button_group.rs", "makes shared Buttons (a focus handle each)"),
    ("length_field.rs", "a number field with a unit: the input is the shared field, which has a focus handle of its own"),
    ("control_row.rs", "lays a label and a part out; the part is another file's"),
    ("data_table.rs", "a table of cells; its inputs are the shared fields"),
    ("dropdown.rs", "its button is the shared Button (a focus handle); the list is a popup that has its own keys"),
    ("dropdown_list.rs", "the popup's list: the popup has the keys (shell/popup keys)"),
    ("form.rs", "the dialog and pane layout"),
    ("gradient_slider.rs", "a drawn gradient bar with its stops edited by the shared fields"),
    ("label_form.rs", "layout of labels"),
    ("lead_marks.rs", "drawing only"),
    ("live_update.rs", "makes the shared check box and the action bar"),
    ("motion.rs", "animation only"),
    ("panel.rs", "layout of the pane; the pane's focus trap is made in chrome.rs"),
    ("preview_dropdown.rs", "its button is the shared Button (a focus handle)"),
    ("row_dnd.rs", "dragging rows; no keyboard by itself"),
    ("scroll_reveal.rs", "scrolling only"),
    ("scrollbar.rs", "a scroll bar is not a tab stop"),
    ("sheet_preview.rs", "a picture of a sheet"),
    ("shown.rs", "a value type"),
    ("shown_number.rs", "a value type"),
    ("synced_field.rs", "wires panel InputState fields to document state; each InputState owns its own focus handle"),
    ("tab_bar.rs", "document tab strip in the title bar: switched by clicks and window-level shortcuts (Ctrl+Tab / Ctrl+W / Ctrl+1..9), not a pane/dialog Tab stop"),
    ("tab_control.rs", "its tabs are the shared Button (a focus handle each)"),
    ("tab_strip_drag.rs", "pure pointer drag-reorder state machine shared by sheet tabs and document tabs; no keyboard by itself"),
    ("toast.rs", "non-modal floating transient notification banner (K0264); never steals focus and is not a tab stop"),
    ("virtual_table.rs", "a list of rows: the rows are not tab stops (a list is walked by its own arrows: not decided here)"),
];

/// A mark that the file makes a part that takes the keyboard.
fn takes_keyboard(code: &str) -> bool {
    ["focus_handle", "track_focus", "keyboard_part", ".focusable()", "focus_trap"].iter().any(|m| code.contains(m))
}

/// T06: every file of `chrome/` is one of two kinds: it makes a part that takes the keyboard, or it is in the list above with its reason. A new part that is neither fails.
#[test]
fn t06_every_chrome_part_takes_the_keyboard_or_says_why_not() {
    let dir = root().join("crates/ibis-office-shell/src/chrome");
    let mut bad = Vec::new();
    let mut seen = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap().flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        seen.push(name.clone());
        let focus = takes_keyboard(&code_of(&path));
        let listed = NO_FOCUS.iter().any(|(n, _)| *n == name);
        if !focus && !listed {
            bad.push(format!("{name}: neither takes the keyboard nor is in NO_FOCUS with a reason"));
        }
        if focus && listed {
            bad.push(format!("{name}: is in NO_FOCUS but takes the keyboard (take it out of the list)"));
        }
    }
    for (name, _) in NO_FOCUS {
        if !seen.iter().any(|s| s == name) {
            bad.push(format!("{name}: in NO_FOCUS but not in chrome/"));
        }
    }
    // The pane (chrome.rs) is one trap for Tab; the check box and the radio button are made with the shared function.
    let chrome = code_of(&root().join("crates/ibis-office-shell/src/chrome.rs"));
    for (what, mark, times) in [("the right pane is a focus trap", "focus_trap(\"sidebar-pane\"", 1), ("the check box and the radio button take the keyboard", "keyboard::keyboard_part(control, part_id, disabled)", 2)] {
        if chrome.matches(mark).count() != times {
            bad.push(format!("chrome.rs: {what} (`{mark}` {times} times)"));
        }
    }
    let dialog = code_of(&root().join("crates/ibis-office-shell/src/dialog.rs"));
    if !dialog.contains("focus_trap(\"settings-dialog-trap\"") {
        bad.push("dialog.rs: a dialog is a focus trap (Tab goes round its parts)".to_string());
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// The lines of a screen that keep a focus of their own for a part: `focus_handle`, `track_focus`, `on_key_down`.
fn own_focus_lines(code: &str) -> usize {
    code.lines().filter(|l| l.contains("focus_handle") || l.contains("track_focus") || l.contains("on_key_down")).count()
}

/// The code of the screens: the format crates and the app, without their tests, as (path from the root, number of lines of own focus).
fn screens() -> Vec<(String, usize)> {
    let mut files = Vec::new();
    for krate in ["ibis-office-docx", "ibis-office-xlsx", "ibis-office-pptx", "ibis-office-app"] {
        walk(&root().join("crates").join(krate).join("src"), &mut files);
    }
    let mut out: Vec<(String, usize)> = files
        .into_iter()
        .map(|p| {
            let n = own_focus_lines(&code_of(&p));
            let rel = p.strip_prefix(root().join("crates")).unwrap_or(&p).to_string_lossy().replace('\\', "/");
            (rel, n)
        })
        .filter(|(_, n)| *n > 0)
        .collect();
    out.sort();
    out
}

/// T07: the screens keep no more of their own focus than they did when K0228 was made (the list is `k0228_screen_focus.tsv`: file, lines). A part's focus is the shared part's (T06), so a
/// screen that wants the keyboard for a pane's or a dialog's part makes the part with the shared function; a new line here fails. A line that goes is good: write the list again with `K0228_WRITE=1`.
#[test]
fn t07_a_screen_does_not_keep_a_focus_of_its_own_for_a_part() {
    let list = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/k0228_screen_focus.tsv");
    let now = screens();
    if std::env::var_os("K0228_WRITE").is_some() {
        let text: String = now.iter().map(|(f, n)| format!("{f}\t{n}\n")).collect();
        std::fs::write(&list, text).unwrap();
        return;
    }
    let base: std::collections::BTreeMap<String, usize> = std::fs::read_to_string(&list)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('\t').map(|(f, n)| (f.to_string(), n.parse().unwrap_or(0))))
        .collect();
    let more: Vec<String> = now.iter().filter(|(f, n)| *n > base.get(f).copied().unwrap_or(0)).map(|(f, n)| format!("{f}: {n} lines (was {})", base.get(f).copied().unwrap_or(0))).collect();
    assert!(more.is_empty(), "a screen keeps a focus of its own (make the part with the shared function of chrome/keyboard.rs): {more:#?}");
}

// ============================================================================
// K0228 section 9: T22, T23, T28(i)
// ============================================================================

/// Forbidden `gpui_kit` input element types (9.4): `(TypeName, module_name, replacement)`.
/// Screens must use the shared chrome controls instead of instantiating or importing these element types.
const INPUT_FORBIDDEN: &[(&str, &str, &str)] = &[
    ("Checkbox", "checkbox", "chrome::checkbox_button / chrome::checkbox_button_shown / chrome::checkbox_row / binding::checkbox_of"),
    ("Radio", "radio", "chrome::radio_button / chrome::radio_button_shown / chrome::radio_group / chrome::radio_group_row"),
    ("Switch", "switch", "chrome::checkbox_button / chrome::segment_control"),
    ("Toggle", "toggle", "chrome::checkbox_button / chrome::segment_control"),
    ("Slider", "slider", "chrome::slider / chrome::slider_row"),
    ("Select", "select", "chrome::Dropdown / chrome::dropdown_row"),
    ("ColorPicker", "color_picker", "chrome::color_palette / chrome::color_editor"),
    ("Combobox", "combobox", "chrome::Dropdown / chrome::dropdown_row"),
    ("Stepper", "stepper", "chrome::number_field / chrome::number_stepper"),
    ("Rating", "rating", "chrome shared controls"),
];

/// Every other top-level module in `forks/gpui-component/src/` that is NOT in `INPUT_FORBIDDEN`, each with its reason (9.4).
/// If a new module is added to `gpui-component`, T22 fails until it is classified here or in `INPUT_FORBIDDEN`.
const NOT_INPUT: &[(&str, &str)] = &[
    ("accordion", "layout container; not an input widget used by screens"),
    ("alert", "display banner only"),
    ("attachment", "display attachment chip"),
    ("avatar", "display avatar only"),
    ("badge", "display badge only"),
    ("breadcrumb", "display/navigation breadcrumb"),
    ("bubble", "display chat bubble"),
    ("button", "wrapped by chrome::action_button / primary_button / action_bar / button_group (uses gpui_base disabled focus exclusion)"),
    ("carousel", "display carousel"),
    ("chart", "chart drawing only"),
    ("clipboard", "clipboard utility, not an input element"),
    ("collapsible", "collapsible section container"),
    ("command", "command palette container"),
    ("component_traits", "shared traits (Disableable, Sizable, Selectable)"),
    ("description_list", "display key-value list"),
    ("dialog", "modal host container; ibisOffice uses shell/dialog.rs"),
    ("dock", "layout dock"),
    ("element_ext", "GPUI element helper trait"),
    ("empty", "empty-state display"),
    ("form", "form layout helper"),
    ("form_controls", "focus/control probe metadata"),
    ("global_state", "internal gpui-component global state"),
    ("group_box", "display group container"),
    ("highlighter", "syntax highlighting utility"),
    ("history", "undo/redo history utility"),
    ("hover_card", "display hover popup"),
    ("icon", "icon display only"),
    ("index_path", "index data type"),
    ("input", "text input state (InputState) is held by screens and wrapped by chrome::text_field / number_field / synced_field (9.4 note; row bypass is checked by lint-ui-rows.py)"),
    ("inspector", "debug inspector"),
    ("kbd", "display keyboard shortcut badge"),
    ("label", "display label only"),
    ("link", "hyperlink display"),
    ("list", "list container"),
    ("marker", "display marker"),
    ("menu", "menu container; ibisOffice uses chrome menu"),
    ("message", "display message"),
    ("message_scroller", "scroll container for messages"),
    ("native_menu", "OS native menu bridge"),
    ("notification", "display toast/notification"),
    ("pagination", "pagination bar"),
    ("plot", "plot drawing"),
    ("popover", "popup container"),
    ("popup_guard", "popup dismissal guard"),
    ("progress", "display progress bar"),
    ("root", "window root wrapper"),
    ("scroll", "scroll container"),
    ("searchable_list", "searchable list popup helper"),
    ("separator", "display separator"),
    ("setting", "settings layout helper"),
    ("sheet", "sheet overlay container"),
    ("shimmer", "loading animation display"),
    ("sidebar", "sidebar layout container"),
    ("sizing", "size enum/helpers"),
    ("skeleton", "loading skeleton display"),
    ("spinner", "loading spinner display"),
    ("status_bar", "status bar layout"),
    ("styled", "style helper traits (h_flex, v_flex)"),
    ("tab", "tab layout; ibisOffice uses chrome/tab_control.rs"),
    ("table", "table layout; ibisOffice uses chrome/data_table.rs"),
    ("tag", "display tag"),
    ("text", "rich text display"),
    ("theme", "theme/colour tokens"),
    ("time", "time/calendar helper not used by screens"),
    ("title_bar", "window title bar layout"),
    ("tooltip", "display tooltip"),
    ("touch_selection", "touch selection handles"),
    ("tree", "tree container"),
    ("virtual_list", "virtualized list container"),
    ("window_border", "window border chrome"),
    ("window_ext", "window extension helpers"),
];

/// Strip comments and `#[cfg(test)]` items accurately while keeping line numbers (1-based).
/// If `#[cfg(test)]` precedes a `mod`, `fn`, `use`, `struct`, etc., only that item is skipped;
/// production code appearing after an inline `#[cfg(test)]` item is still scanned (T23).
fn production_lines(src: &str) -> Vec<(usize, String)> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    // First pass: mask comments (`//...`, `/*...*/`) and string literals with spaces while preserving `\n` and quotes for layout.
    let mut clean = vec![b' '; len];
    let mut i = 0;
    while i < len {
        if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            if i < len {
                clean[i] = b'\n';
                i += 1;
            }
        } else if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            let mut depth = 1usize;
            i += 2;
            while i < len && depth > 0 {
                if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    if bytes[i] == b'\n' {
                        clean[i] = b'\n';
                    }
                    i += 1;
                }
            }
        } else if bytes[i] == b'"' {
            clean[i] = b'"';
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    if bytes[i + 1] == b'\n' {
                        clean[i + 1] = b'\n';
                    }
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    clean[i] = b'"';
                    i += 1;
                    break;
                }
                if bytes[i] == b'\n' {
                    clean[i] = b'\n';
                }
                i += 1;
            }
        } else if bytes[i] == b'r' && i + 1 < len && (bytes[i + 1] == b'#' || bytes[i + 1] == b'"') {
            // Raw string literal r#"..."#
            let start = i;
            let mut j = i + 1;
            let mut hashes = 0usize;
            while j < len && bytes[j] == b'#' {
                hashes += 1;
                j += 1;
            }
            if j < len && bytes[j] == b'"' {
                j += 1;
                while j < len {
                    if bytes[j] == b'"' {
                        let mut h = 0usize;
                        while j + 1 + h < len && h < hashes && bytes[j + 1 + h] == b'#' {
                            h += 1;
                        }
                        if h == hashes {
                            j = j + 1 + h;
                            break;
                        }
                    }
                    if bytes[j] == b'\n' {
                        clean[j] = b'\n';
                    }
                    j += 1;
                }
                i = j;
            } else {
                clean[start] = bytes[start];
                i += 1;
            }
        } else {
            clean[i] = bytes[i];
            i += 1;
        }
    }

    // Second pass: blank out any item annotated with `#[cfg(test)]` (preserving `\n`).
    let text = String::from_utf8(clean).unwrap_or_default();
    let mut out = text.clone().into_bytes();
    let tb = text.as_bytes();
    let mut pos = 0;
    while pos < tb.len() {
        let Some(rel) = text[pos..].find("#[") else { break };
        let attr_start = pos + rel;
        let Some(end_rel) = text[attr_start..].find(']') else { break };
        let attr_end = attr_start + end_rel + 1;
        let inner: String = text[attr_start + 2..attr_end - 1].chars().filter(|c| !c.is_whitespace()).collect();
        if inner == "cfg(test)" {
            // Skip any subsequent attributes (`#[...]`) attached to the same item, then skip the item itself
            // (either up to matching `{ ... }` or terminating `;`).
            let mut k = attr_end;
            loop {
                while k < tb.len() && tb[k].is_ascii_whitespace() {
                    k += 1;
                }
                if k + 1 < tb.len() && tb[k] == b'#' && tb[k + 1] == b'[' {
                    if let Some(next_end) = text[k..].find(']') {
                        k = k + next_end + 1;
                        continue;
                    }
                }
                break;
            }
            let mut brace_depth = 0usize;
            let mut saw_brace = false;
            while k < tb.len() {
                match tb[k] {
                    b'{' => {
                        brace_depth += 1;
                        saw_brace = true;
                        k += 1;
                    }
                    b'}' => {
                        brace_depth = brace_depth.saturating_sub(1);
                        k += 1;
                        if saw_brace && brace_depth == 0 {
                            break;
                        }
                    }
                    b';' if !saw_brace => {
                        k += 1;
                        break;
                    }
                    _ => k += 1,
                }
            }
            for b in &mut out[attr_start..k] {
                if *b != b'\n' {
                    *b = b' ';
                }
            }
            pos = k;
        } else {
            pos = attr_end;
        }
    }

    String::from_utf8(out)
        .unwrap_or_default()
        .lines()
        .enumerate()
        .map(|(idx, line)| (idx + 1, line.to_string()))
        .collect()
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn contains_word(haystack: &str, word: &str) -> bool {
    let hb = haystack.as_bytes();
    let wb = word.as_bytes();
    let mut from = 0;
    while let Some(rel) = haystack[from..].find(word) {
        let start = from + rel;
        let end = start + wb.len();
        let left_ok = start == 0 || !is_ident_byte(hb[start - 1]);
        let right_ok = end == hb.len() || !is_ident_byte(hb[end]);
        if left_ok && right_ok {
            return true;
        }
        from = start + 1;
    }
    false
}

/// Scan production Rust source for direct use/instantiation/typing of forbidden input components (T22 & T23).
fn scan_forbidden_inputs(src: &str) -> Vec<(usize, String, &'static str)> {
    let lines = production_lines(src);
    let mut violations = Vec::new();

    // Collect multi-line `use ...;` statements so brace imports across lines are caught too.
    let mut i = 0;
    while i < lines.len() {
        let (line_no, ref line) = lines[i];
        let trimmed = line.trim();
        if trimmed.starts_with("use ") || trimmed.starts_with("pub use ") || trimmed.starts_with("pub(crate) use ") || trimmed.contains(" use ") {
            let mut stmt = line.clone();
            let mut j = i;
            while !stmt.contains(';') && j + 1 < lines.len() {
                j += 1;
                stmt.push(' ');
                stmt.push_str(lines[j].1.trim());
            }
            for &(ty, module, replacement) in INPUT_FORBIDDEN {
                let comp_mod = format!("gpui_kit::component::{module}");
                let imports_mod = stmt.contains(&comp_mod);
                let imports_gpui_root = stmt.contains("gpui_kit::") && contains_word(&stmt, ty);
                let imports_chrome_forbidden = stmt.contains("chrome::") && contains_word(&stmt, ty);
                // Importing `SliderState`/`SliderEvent`/`SliderScale` from `gpui_kit::component::slider` is allowed (state types for `chrome::slider`);
                // importing the element type `Slider` itself or `*` is forbidden.
                let slider_state_only = module == "slider"
                    && imports_mod
                    && !contains_word(&stmt, "Slider")
                    && !stmt.contains("::*");
                let hit = (imports_mod && !slider_state_only) || imports_gpui_root || imports_chrome_forbidden;
                if hit {
                    violations.push((line_no, format!("forbidden input import `{ty}`: {}", stmt.trim()), replacement));
                }
            }
            i = j + 1;
            continue;
        }
        i += 1;
    }

    // Track types locally defined as `struct <Type>` or `enum <Type>` in this file (e.g. `ai/select.rs`'s `pub struct Select`).
    let mut local_defined = std::collections::BTreeSet::new();
    for (_, line) in &lines {
        for &(ty, _, _) in INPUT_FORBIDDEN {
            if line.contains(&format!("struct {ty}")) || line.contains(&format!("enum {ty}")) {
                // Ensure whole-word match after `struct ` / `enum `.
                for kw in ["struct ", "enum "] {
                    let needle = format!("{kw}{ty}");
                    if let Some(idx) = line.find(&needle) {
                        let end = idx + needle.len();
                        if end == line.len() || !is_ident_byte(line.as_bytes()[end]) {
                            local_defined.insert(ty);
                        }
                    }
                }
            }
        }
    }

    // Track whether the current line is inside an `enum ... { ... }` definition so enum variant declarations like `Toggle { ... }` are not mistaken for struct literals.
    let mut enum_depth: usize = 0;
    let mut pending_enum = false;
    for (line_no, line) in &lines {
        let trimmed = line.trim();
        let in_enum_before = enum_depth > 0;
        if enum_depth == 0 && (trimmed.starts_with("enum ") || trimmed.contains(" enum ")) {
            pending_enum = true;
        }
        for b in line.bytes() {
            if b == b'{' {
                if pending_enum {
                    pending_enum = false;
                    enum_depth = 1;
                } else if enum_depth > 0 {
                    enum_depth += 1;
                }
            } else if b == b'}' && enum_depth > 0 {
                enum_depth -= 1;
            }
        }
        if trimmed.is_empty() {
            continue;
        }
        let is_use_line = trimmed.starts_with("use ") || trimmed.starts_with("pub use ") || trimmed.starts_with("pub(crate) use ");
        let is_cond_line = trimmed.starts_with("if ")
            || trimmed.starts_with("else if ")
            || trimmed.starts_with("} else if ")
            || trimmed.starts_with("while ");
        for &(ty, module, replacement) in INPUT_FORBIDDEN {
            // 1. Type entry: `Type::new`, `Type::default`, `Type {`
            let mut entry_hit = false;
            let mut from = 0;
            while let Some(rel) = line[from..].find(ty) {
                let start = from + rel;
                let end = start + ty.len();
                let left_ok = start == 0 || !is_ident_byte(line.as_bytes()[start - 1]);
                let right_ok = end == line.len() || !is_ident_byte(line.as_bytes()[end]);
                if left_ok && right_ok {
                    let before = line[..start].trim_end();
                    let rest = line[end..].trim_start();
                    let prev_is_enum = before
                        .strip_suffix("::")
                        .and_then(|s| s.rsplit(|c: char| !c.is_ascii_alphanumeric() && c != '_').next())
                        .is_some_and(|seg| seg.bytes().next().is_some_and(|b| b.is_ascii_uppercase()));
                    let qualified_non_gpui = prev_is_enum
                        || (before.ends_with("::")
                            && !before.contains("gpui_kit")
                            && !before.contains("chrome"));
                    let is_local = local_defined.contains(ty) && !before.contains("gpui_kit") && !before.contains("chrome");
                    if !qualified_non_gpui && !is_local {
                        let is_decl = before.ends_with("struct") || before.ends_with("enum") || before.ends_with("impl");
                        if rest.starts_with("::new")
                            || rest.starts_with("::default")
                            || (rest.starts_with('{') && !is_cond_line && !is_decl && !in_enum_before)
                        {
                            entry_hit = true;
                            break;
                        }
                        // 4. Type-only annotation: struct field `: ... Type` or return type `-> ... Type`
                        let type_pos = before.ends_with(':')
                            || before.ends_with("->")
                            || before.ends_with('<')
                            || before.ends_with("Option<")
                            || before.ends_with("Vec<")
                            || before.ends_with("&")
                            || before.ends_with("::");
                        if type_pos && !is_use_line && !before.ends_with("RadioGroup::") && !before.ends_with("crate::") && !before.ends_with("super::") {
                            entry_hit = true;
                            break;
                        }
                    }
                }
                from = start + 1;
            }
            if entry_hit {
                violations.push((*line_no, format!("forbidden input type `{ty}`: {trimmed}"), replacement));
                continue;
            }
            // 3. Fully-qualified path `gpui_kit::component::<module>::` or `gpui_kit::<Type>`
            let fq_mod = format!("gpui_kit::component::{module}::");
            let fq_root = format!("gpui_kit::{ty}");
            let fq_slider_state_only = module == "slider"
                && line.contains(&fq_mod)
                && !contains_word(line, "Slider");
            if (line.contains(&fq_mod) && !fq_slider_state_only) || contains_word(line, &fq_root) {
                violations.push((*line_no, format!("forbidden qualified input `{ty}`: {trimmed}"), replacement));
            }
        }
    }
    violations
}

/// T22 (R7): screens (including shell files outside `chrome.rs` and `chrome/`) must never construct,
/// import, or name forbidden `gpui_kit` input element types directly. Zero allowed (no baseline file).
/// Also checks that every module in `forks/gpui-component/src/` is classified in `INPUT_FORBIDDEN` or `NOT_INPUT`.
#[test]
fn t22_screens_do_not_make_gpui_kit_input_parts_directly() {
    let mut files = Vec::new();
    for krate in ["ibis-office-docx", "ibis-office-xlsx", "ibis-office-pptx", "ibis-office-app", "ibis-office-shell"] {
        walk(&root().join("crates").join(krate).join("src"), &mut files);
    }
    files.sort();
    let chrome_rs = root().join("crates/ibis-office-shell/src/chrome.rs");
    let chrome_dir = root().join("crates/ibis-office-shell/src/chrome");

    let mut bad = Vec::new();
    for path in files {
        if path == chrome_rs || path.starts_with(&chrome_dir) {
            continue;
        }
        let src = std::fs::read_to_string(&path).unwrap_or_default();
        let rel = path.strip_prefix(root()).unwrap_or(&path).to_string_lossy().replace('\\', "/");
        for (line_no, detail, replacement) in scan_forbidden_inputs(&src) {
            bad.push(format!("{rel}:{line_no}: {detail} -> use {replacement}"));
        }
    }

    // Coverage of `forks/gpui-component/src/` modules: every module is either in INPUT_FORBIDDEN or NOT_INPUT.
    let gpui_src = root().join("forks/gpui-component/src");
    let mut mods = std::collections::BTreeSet::new();
    for entry in std::fs::read_dir(&gpui_src).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name == "lib.rs" || name.starts_with('.') {
            continue;
        }
        let stem = name.strip_suffix(".rs").unwrap_or(&name).to_string();
        mods.insert(stem);
    }
    for m in &mods {
        let in_forbid = INPUT_FORBIDDEN.iter().any(|(_, fm, _)| fm == m);
        let in_not = NOT_INPUT.iter().any(|(nm, _)| nm == m);
        if !in_forbid && !in_not {
            bad.push(format!("forks/gpui-component/src/{m}: unclassified module (add to INPUT_FORBIDDEN or NOT_INPUT with a reason)"));
        }
        if in_forbid && in_not {
            bad.push(format!("forks/gpui-component/src/{m}: listed in both INPUT_FORBIDDEN and NOT_INPUT"));
        }
    }
    for &(nm, _) in NOT_INPUT {
        if !mods.contains(nm) {
            bad.push(format!("NOT_INPUT lists `{nm}`, which does not exist in forks/gpui-component/src/"));
        }
    }

    assert!(bad.is_empty(), "T22 violations ({}):\n{}", bad.len(), bad.join("\n"));
}

/// T23: unit tests of T22's scanner itself — catches aliased imports, fully-qualified paths,
/// local `use` inside a function, type-only fields/returns, and production code after an inline `#[cfg(test)]` item.
#[test]
fn t23_t22_scanner_catches_all_bypass_forms_and_handles_cfg_test() {
    // (i) aliased import
    let aliased = "use gpui_kit::component::checkbox::Checkbox as Cb;\nfn f() { let _ = Cb::new(\"a\"); }\n";
    assert!(!scan_forbidden_inputs(aliased).is_empty(), "(i) aliased import must be caught");

    // (ii) fully-qualified path
    let fq = "fn f() { let _ = gpui_kit::component::checkbox::Checkbox::new(\"a\"); }\n";
    assert!(!scan_forbidden_inputs(fq).is_empty(), "(ii) fully-qualified path must be caught");

    // (iii) function-local `use` (like query_editor.rs:222)
    let local_use = "fn f() {\n    use gpui_kit::component::checkbox::Checkbox;\n    let _ = Checkbox::new(\"a\");\n}\n";
    assert!(!scan_forbidden_inputs(local_use).is_empty(), "(iii) function-local use must be caught");

    // (iv) type-only struct field and return type
    let field_type = "struct S { c: Checkbox }\n";
    assert!(!scan_forbidden_inputs(field_type).is_empty(), "(iv-a) struct field type must be caught");
    let ret_type = "fn g() -> Checkbox { todo!() }\n";
    assert!(!scan_forbidden_inputs(ret_type).is_empty(), "(iv-b) return type must be caught");

    // (v) production code after an inline `#[cfg(test)]` function MUST still be scanned
    let inline_cfg_test = "#[cfg(test)]\nfn test_helper() { let _ = Checkbox::new(\"ok_in_test\"); }\n\nfn real_ui() { let _ = Checkbox::new(\"bad_in_prod\"); }\n";
    let hits = scan_forbidden_inputs(inline_cfg_test);
    assert_eq!(hits.len(), 1, "(v) only the production call after inline #[cfg(test)] fn must be caught: {hits:?}");
    assert_eq!(hits[0].0, 4, "(v) line number of production call must be preserved");

    // (vi) trailing `#[cfg(test)] mod tests` is excluded
    let trailing_mod = "fn ok() { let _ = chrome::checkbox_button(\"a\", \"L\", true, false, |_,_,_| {}); }\n#[cfg(test)]\nmod tests { fn t() { let _ = Checkbox::new(\"t\"); } }\n";
    assert!(scan_forbidden_inputs(trailing_mod).is_empty(), "(vi) trailing #[cfg(test)] mod must be excluded");

    // (vii) allowed SliderState import and comments are not flagged
    let ok_slider = "use gpui_kit::component::slider::{SliderEvent, SliderState};\n// Checkbox::new(\"comment\")\nfn ok(s: &Entity<SliderState>) { let _ = chrome::slider(\"s\", s); }\n";
    assert!(scan_forbidden_inputs(ok_slider).is_empty(), "(vii) SliderState and comments must be allowed");
}

/// T28(i): every `chrome/` part that takes `disabled` excludes focus and tab stop when disabled
/// (either directly via `keyboard_part`/`tab_stop`/`disabled_input_box`, via a shared widget that does,
/// or listed in `NO_FOCUS` with a reason).
#[test]
fn t28_i_disabled_chrome_parts_exclude_focus_and_tab_stop() {
    let dir = root().join("crates/ibis-office-shell/src/chrome");
    let mut bad = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap().flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let code = code_of(&path);
        let has_disabled = code.contains("fn disabled(") || code.contains("disabled: bool");
        if !has_disabled {
            continue;
        }
        let listed_no_focus = NO_FOCUS.iter().any(|(n, _)| *n == name);
        let handles_disabled_focus = [
            "keyboard_part",
            "tab_stop",
            "disabled_input",
            "transient_text_field",
            "bound_number_stepper",
            "if self.disabled",
            "if disabled",
            "!self.disabled",
            "!disabled",
        ]
        .iter()
        .any(|m| code.contains(m));
        if !handles_disabled_focus && !listed_no_focus {
            bad.push(format!("{name}: accepts `disabled` but neither excludes focus/tab_stop when disabled nor is in NO_FOCUS"));
        }
    }
    // Also verify chrome.rs TextField::render and number_stepper.rs route disabled inputs through the shared non-focusable box.
    let chrome = code_of(&root().join("crates/ibis-office-shell/src/chrome.rs"));
    if !chrome.contains("disabled_input_box(") {
        bad.push("chrome.rs: TextField::render must render disabled inputs through disabled_input_box (no focus/tab_stop)".to_string());
    }
    let stepper = code_of(&root().join("crates/ibis-office-shell/src/chrome/number_stepper.rs"));
    if !stepper.contains("disabled_input_box(") {
        bad.push("chrome/number_stepper.rs: disabled NumberStepper must render through disabled_input_box (no focus/tab_stop)".to_string());
    }
    assert!(bad.is_empty(), "T28(i) violations:\n{}", bad.join("\n"));
}
