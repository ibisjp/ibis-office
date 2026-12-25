// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Interactive PDF redaction dialog (`ツール > 墨塗り…`, #405 Step C: R22 / D1 Option B / D7).
//!
//! Built strictly on `uiDesignRule.md` common components (`checkbox_row`, `control_action_row`,
//! `ActionBar::ok_cancel`, `SidebarPanel::with_footer`, `dialog::on_field_enter`).
//! All per-window state lives inside `editor::State::redaction` (zero global/thread_local UI state).

use gpui_kit::component::input::InputState;
use gpui_kit::component::v_flex;
use gpui_kit::component::Sizable as _;
use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled, Subscription, Window,
    div, px,
};
use ibis_office_shell::chrome::{
    ActionBar, SidebarPanel, action_button, checkbox_button, checkbox_row, control_action_row,
    inline_row, text_field,
};
use ibis_office_shell::dialog;
use ibis_office_shell::editor::BaseEditor;
use ibis_office_shell::i18n::{format as i18n_format, text};
use ibis_pdf::redaction::{
    AuditCertificate, CandidateKind, CandidateSearchOptions, LabelFont, PiiPreset,
    RedactionCandidate, RedactionOptions, default_reason_label, find_pdf_redaction_candidates,
    redact_pdf_bytes, top_down_rect_to_pdf_user_space,
};
use ibis_pdf::scene::PdfRect;

use crate::editor::State;

/// Dialog key registered with `SidebarPanel::modal_named` / `modeless_named`.
pub const DIALOG_KEY: &str = "pdf_redaction_dialog";

/// Ordered presets shown as checkboxes in the dialog.
const PRESET_LIST: [(PiiPreset, &str, &str); 7] = [
    (PiiPreset::MyNumber, "my-number", "pdf.redact.preset.my-number"),
    (PiiPreset::CorporateNumber, "corp-number", "pdf.redact.preset.corporate-number"),
    (PiiPreset::Phone, "phone", "pdf.redact.preset.phone"),
    (PiiPreset::Email, "email", "pdf.redact.preset.email"),
    (PiiPreset::PostalCode, "postal", "pdf.redact.preset.postal-code"),
    (PiiPreset::BankAccount, "bank", "pdf.redact.preset.bank-account"),
    (PiiPreset::NameAddressField, "name-address", "pdf.redact.preset.name-address"),
];

/// In-progress manual rectangle drag on a PDF page (coordinates in top-down page points).
#[derive(Clone, Copy, Debug)]
pub(crate) struct DragBox {
    pub page: usize,
    pub start_x: f32,
    pub start_y: f32,
    pub cur_x: f32,
    pub cur_y: f32,
}

impl DragBox {
    pub fn top_down_rect(self) -> PdfRect {
        PdfRect {
            x0: self.start_x.min(self.cur_x),
            y0: self.start_y.min(self.cur_y),
            x1: self.start_x.max(self.cur_x),
            y1: self.start_y.max(self.cur_y),
        }
    }
}

/// Per-window state of the PDF redaction dialog.
pub(crate) struct RedactionDialog {
    pub presets: [bool; 7],
    pub custom_phrases: Vec<String>,
    pub phrase_input: Entity<InputState>,
    pub reason_input: Entity<InputState>,
    pub candidates: Vec<RedactionCandidate>,
    pub selected: Option<usize>,
    pub write_audit_json: bool,
    pub drag_mode: bool,
    pub drag: Option<DragBox>,
    pub error_message: Option<String>,
    next_manual_id: usize,
    _subscriptions: Vec<Subscription>,
}

fn current_locale() -> String {
    ibis_office_shell::i18n::language().code().to_string()
}

fn active_presets(flags: &[bool; 7]) -> Vec<PiiPreset> {
    PRESET_LIST
        .iter()
        .enumerate()
        .filter_map(|(i, (preset, _, _))| flags[i].then_some(*preset))
        .collect()
}

/// Open the PDF redaction dialog and scan the open PDF for initial candidates.
pub fn open(editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) {
    let Some(bytes) = editor.presentation().pdf_bytes.clone() else {
        return;
    };
    let presets = [true; 7];
    let locale = current_locale();
    let (scanned, scan_error) = match find_pdf_redaction_candidates(
        &bytes,
        &CandidateSearchOptions {
            presets: active_presets(&presets),
            custom_phrases: Vec::new(),
            password: None,
            locale: locale.clone(),
        },
    ) {
        Ok(list) => (list, None),
        Err(err) => (Vec::new(), Some(err.to_string())),
    };
    let initial_reason = scanned
        .first()
        .map(|c| c.reason_label.clone())
        .unwrap_or_else(|| default_reason_label(CandidateKind::CustomPhrase, &locale).to_string());
    let selected = (!scanned.is_empty()).then_some(0);

    let phrase_input =
        cx.new(|cx| InputState::new(window, cx).placeholder(text("pdf.redact.phrase-placeholder")));
    let reason_input = cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(text("pdf.redact.reason-placeholder"))
            .default_value(initial_reason)
    });
    let subscriptions = vec![
        dialog::on_field_enter(&phrase_input, window, cx, |editor, input, window, cx| {
            let phrase = input.read(cx).value().trim().to_string();
            if !phrase.is_empty() {
                add_phrase_impl(editor, phrase, window, cx);
                input.update(cx, |field, cx| field.set_value("", window, cx));
            }
        }),
        dialog::on_field_enter(&reason_input, window, cx, |editor, input, _window, cx| {
            let reason = input.read(cx).value().trim().to_string();
            apply_reason_to_selected(editor, reason, cx);
        }),
    ];

    if let Some(state) = editor.format_state_mut::<State>() {
        state.find_open = false;
        state.page_open = false;
        state.redaction = Some(RedactionDialog {
            presets,
            custom_phrases: Vec::new(),
            phrase_input,
            reason_input,
            candidates: scanned,
            selected,
            write_audit_json: false,
            drag_mode: false,
            drag: None,
            error_message: scan_error,
            next_manual_id: 100_000,
            _subscriptions: subscriptions,
        });
    }
    cx.notify();
}

/// Close the PDF redaction dialog and restore focus to the PDF editor.
pub fn close(editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) -> bool {
    let closed = editor
        .format_state_mut::<State>()
        .and_then(|s| s.redaction.take())
        .is_some();
    if closed {
        window.focus(&editor.focus_handle, cx);
        cx.notify();
    }
    closed
}

/// Whether the PDF redaction dialog is currently open.
pub fn is_open(editor: &BaseEditor) -> bool {
    editor
        .format_state::<State>()
        .is_some_and(|s| s.redaction.is_some())
}

/// Number of total candidates in the open dialog.
pub fn candidate_count(editor: &BaseEditor) -> usize {
    editor
        .format_state::<State>()
        .and_then(|s| s.redaction.as_ref())
        .map_or(0, |d| d.candidates.len())
}

/// Number of enabled candidates in the open dialog.
pub fn enabled_candidate_count(editor: &BaseEditor) -> usize {
    editor
        .format_state::<State>()
        .and_then(|s| s.redaction.as_ref())
        .map_or(0, |d| d.candidates.iter().filter(|c| c.enabled).count())
}

/// Add a custom phrase to the open dialog and re-scan the PDF (used by UI and scenarios).
pub fn add_phrase(
    editor: &mut BaseEditor,
    phrase: impl Into<String>,
    window: &mut Window,
    cx: &mut Context<BaseEditor>,
) {
    add_phrase_impl(editor, phrase.into(), window, cx);
}

/// Toggle candidate `index` enabled/disabled (used by UI and scenarios).
pub fn toggle_candidate(editor: &mut BaseEditor, index: usize, cx: &mut Context<BaseEditor>) {
    if let Some(d) = editor
        .format_state_mut::<State>()
        .and_then(|s| s.redaction.as_mut())
        && let Some(c) = d.candidates.get_mut(index)
    {
        c.enabled = !c.enabled;
        d.error_message = None;
        cx.notify();
    }
}

/// Set the reason label on candidate `index` (used by UI and scenarios).
pub fn set_candidate_reason(
    editor: &mut BaseEditor,
    index: usize,
    reason: impl Into<String>,
    window: &mut Window,
    cx: &mut Context<BaseEditor>,
) {
    let reason = reason.into();
    let input = {
        let Some(d) = editor
            .format_state_mut::<State>()
            .and_then(|s| s.redaction.as_mut())
        else {
            return;
        };
        if let Some(c) = d.candidates.get_mut(index) {
            c.reason_label = reason.clone();
            d.selected = Some(index);
            d.error_message = None;
            Some(d.reason_input.clone())
        } else {
            None
        }
    };
    if let Some(input) = input {
        input.update(cx, |field, cx| field.set_value(reason, window, cx));
    }
    cx.notify();
}

/// Toggle writing `*.audit.json` alongside the redacted PDF copy.
pub fn set_write_audit_json(editor: &mut BaseEditor, on: bool, cx: &mut Context<BaseEditor>) {
    if let Some(d) = editor
        .format_state_mut::<State>()
        .and_then(|s| s.redaction.as_mut())
    {
        d.write_audit_json = on;
        cx.notify();
    }
}

/// Add a manual rectangle (in PDF user-space points) as a redaction candidate.
pub fn add_manual_rect(
    editor: &mut BaseEditor,
    page_index: usize,
    rect: PdfRect,
    reason: Option<String>,
    cx: &mut Context<BaseEditor>,
) {
    let locale = current_locale();
    if let Some(d) = editor
        .format_state_mut::<State>()
        .and_then(|s| s.redaction.as_mut())
    {
        let id = d.next_manual_id;
        d.next_manual_id += 1;
        let label = i18n_format("pdf.redact.manual-box", &[("page", &(page_index + 1))]);
        let reason_label = reason.unwrap_or_else(|| {
            default_reason_label(CandidateKind::ManualRect, &locale).to_string()
        });
        d.candidates.push(RedactionCandidate {
            id,
            page_index,
            rects: vec![rect],
            matched_text: label,
            kind: CandidateKind::ManualRect,
            reason_label,
            enabled: true,
        });
        d.selected = Some(d.candidates.len() - 1);
        d.error_message = None;
        cx.notify();
    }
}

fn add_phrase_impl(
    editor: &mut BaseEditor,
    phrase: String,
    window: &mut Window,
    cx: &mut Context<BaseEditor>,
) {
    let trimmed = phrase.trim().to_string();
    if trimmed.is_empty() {
        return;
    }
    if let Some(d) = editor
        .format_state_mut::<State>()
        .and_then(|s| s.redaction.as_mut())
        && !d.custom_phrases.contains(&trimmed)
    {
        d.custom_phrases.push(trimmed);
    }
    rescan(editor, window, cx);
}

fn toggle_preset(
    editor: &mut BaseEditor,
    preset_idx: usize,
    window: &mut Window,
    cx: &mut Context<BaseEditor>,
) {
    if let Some(d) = editor
        .format_state_mut::<State>()
        .and_then(|s| s.redaction.as_mut())
        && preset_idx < d.presets.len()
    {
        d.presets[preset_idx] = !d.presets[preset_idx];
    }
    rescan(editor, window, cx);
}

fn rescan(editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) {
    let Some(bytes) = editor.presentation().pdf_bytes.clone() else {
        return;
    };
    let locale = current_locale();
    let (presets, phrases, manual_kept, prev_states) = {
        let Some(d) = editor
            .format_state::<State>()
            .and_then(|s| s.redaction.as_ref())
        else {
            return;
        };
        let manual: Vec<RedactionCandidate> = d
            .candidates
            .iter()
            .filter(|c| c.kind == CandidateKind::ManualRect)
            .cloned()
            .collect();
        let prev: Vec<(usize, String, bool, String)> = d
            .candidates
            .iter()
            .filter(|c| c.kind != CandidateKind::ManualRect)
            .map(|c| (c.page_index, c.matched_text.clone(), c.enabled, c.reason_label.clone()))
            .collect();
        (active_presets(&d.presets), d.custom_phrases.clone(), manual, prev)
    };

    let (mut scanned, scan_error) = match find_pdf_redaction_candidates(
        &bytes,
        &CandidateSearchOptions {
            presets,
            custom_phrases: phrases,
            password: None,
            locale,
        },
    ) {
        Ok(list) => (list, None),
        Err(err) => (Vec::new(), Some(err.to_string())),
    };

    // Preserve user toggles and edited reasons across re-scans.
    for cand in &mut scanned {
        if let Some((_, _, enabled, reason)) = prev_states
            .iter()
            .find(|(p, t, _, _)| *p == cand.page_index && *t == cand.matched_text)
        {
            cand.enabled = *enabled;
            cand.reason_label = reason.clone();
        }
    }
    scanned.extend(manual_kept);

    let sync_reason = {
        let Some(d) = editor
            .format_state_mut::<State>()
            .and_then(|s| s.redaction.as_mut())
        else {
            return;
        };
        d.candidates = scanned;
        d.selected = if d.candidates.is_empty() {
            None
        } else {
            Some(d.selected.unwrap_or(0).min(d.candidates.len() - 1))
        };
        d.error_message = scan_error;
        d.selected
            .and_then(|idx| d.candidates.get(idx))
            .map(|c| (d.reason_input.clone(), c.reason_label.clone()))
    };
    if let Some((input, val)) = sync_reason {
        input.update(cx, |field, cx| field.set_value(val, window, cx));
    }
    cx.notify();
}

fn select_candidate(
    editor: &mut BaseEditor,
    index: usize,
    window: &mut Window,
    cx: &mut Context<BaseEditor>,
) {
    let sync = {
        let Some(d) = editor
            .format_state_mut::<State>()
            .and_then(|s| s.redaction.as_mut())
        else {
            return;
        };
        if let Some(c) = d.candidates.get(index) {
            d.selected = Some(index);
            Some((d.reason_input.clone(), c.reason_label.clone()))
        } else {
            None
        }
    };
    if let Some((input, val)) = sync {
        input.update(cx, |field, cx| field.set_value(val, window, cx));
    }
    cx.notify();
}

fn apply_reason_to_selected(
    editor: &mut BaseEditor,
    reason: String,
    cx: &mut Context<BaseEditor>,
) {
    if let Some(d) = editor
        .format_state_mut::<State>()
        .and_then(|s| s.redaction.as_mut())
        && let Some(idx) = d.selected
        && let Some(c) = d.candidates.get_mut(idx)
    {
        c.reason_label = reason;
        d.error_message = None;
        cx.notify();
    }
}

/// Build the redaction options from the open dialog state.
fn build_redaction_options(editor: &BaseEditor) -> Result<(Vec<u8>, RedactionOptions, bool), String> {
    let pdf_bytes = editor
        .presentation()
        .pdf_bytes
        .as_deref()
        .ok_or_else(|| text("pdf.redact.no-selection").to_string())?;
    let d = editor
        .format_state::<State>()
        .and_then(|s| s.redaction.as_ref())
        .ok_or_else(|| text("pdf.redact.no-selection").to_string())?;

    let mut regions = Vec::new();
    let mut forbidden_phrases = Vec::new();
    for cand in &d.candidates {
        if !cand.enabled {
            continue;
        }
        regions.extend(cand.to_regions());
        if cand.kind != CandidateKind::ManualRect
            && !cand.matched_text.is_empty()
            && !forbidden_phrases.contains(&cand.matched_text)
        {
            forbidden_phrases.push(cand.matched_text.clone());
        }
    }
    if regions.is_empty() {
        return Err(text("pdf.redact.no-selection").to_string());
    }

    let label_font = resolve_label_font();
    let opts = RedactionOptions {
        regions,
        forbidden_phrases,
        label_font,
        ..RedactionOptions::default()
    };
    Ok((pdf_bytes.to_vec(), opts, d.write_audit_json))
}

fn resolve_label_font() -> Option<LabelFont> {
    #[cfg(not(target_family = "wasm"))]
    {
        use ibis_pdf::cjk_font::{CjkCollection, CjkFontQuery};
        let q = CjkFontQuery {
            collection: CjkCollection::Japan1,
            serif: false,
            bold: false,
            italic: false,
            name: String::new(),
            vertical: false,
        };
        if let Some((data, index)) = crate::cjk_fallback::provided_original(&q) {
            return Some(LabelFont::new(data, index));
        }
    }
    None
}

/// Produce verified redacted PDF bytes and optional audit certificate JSON string.
pub fn build_redacted_copy(editor: &BaseEditor) -> Result<(Vec<u8>, Option<String>), String> {
    let (input_bytes, mut opts, write_audit) = build_redaction_options(editor)?;
    // If no CJK font is available on this machine, strip non-ASCII reason labels cleanly only when no font exists.
    if opts.label_font.is_none() {
        for r in &mut opts.regions {
            if r.reason_label.as_ref().is_some_and(|s| !s.is_ascii()) {
                r.reason_label = Some("Redacted".to_string());
            }
        }
    }
    let redacted = redact_pdf_bytes(&input_bytes, &opts).map_err(|e| e.to_string())?;
    let audit = write_audit
        .then(|| AuditCertificate::from_redaction(&opts, &redacted.report).to_json_string());
    Ok((redacted.bytes, audit))
}

/// Write a verified redacted copy (and optional audit JSON) directly to `dest_pdf` (used by OS save handler and scenarios).
#[cfg(not(target_family = "wasm"))]
pub fn save_redacted_copy_to_path(
    editor: &mut BaseEditor,
    dest_pdf: &std::path::Path,
    dest_audit: Option<&std::path::Path>,
    window: &mut Window,
    cx: &mut Context<BaseEditor>,
) -> Result<(), String> {
    use ibis_office_shell::save;
    let original = editor.file_path();
    if original.as_deref().is_some_and(|orig| save::same_file(orig, dest_pdf)) {
        return Err(text("pdf.redact.keep-original").to_string());
    }
    if !ibis_formats::document_types::path_has_ext(dest_pdf, ibis_formats::document_types::EXT_PDF) {
        return Err(text("pdf.redact.extension").to_string());
    }
    let (bytes, audit_json) = build_redacted_copy(editor)?;
    save::write_replacing(dest_pdf, &bytes).map_err(|e| save::cannot_write(dest_pdf, &e))?;
    if let Some(json) = audit_json {
        let audit_path = match dest_audit {
            Some(p) => p.to_path_buf(),
            None => default_audit_path_for(dest_pdf),
        };
        save::write_beside(Some(dest_pdf), &audit_path, json.as_bytes())?;
    }
    close(editor, window, cx);
    editor.report_written(Ok(text("pdf.redact.saved").to_string()), cx);
    Ok(())
}

#[cfg(not(target_family = "wasm"))]
fn default_audit_path_for(pdf_path: &std::path::Path) -> std::path::PathBuf {
    let stem = pdf_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("redacted");
    pdf_path
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."))
        .join(format!("{stem}.audit.json"))
}

/// Run the OK / Save action from the dialog footer.
fn save_redacted_copy(editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) {
    // Flush pending reason text from input field if edited without pressing Enter.
    let pending_reason = editor
        .format_state::<State>()
        .and_then(|s| s.redaction.as_ref())
        .map(|d| d.reason_input.read(cx).value().trim().to_string());
    if let Some(r) = pending_reason {
        apply_reason_to_selected(editor, r, cx);
    }

    let (bytes, audit_json) = match build_redacted_copy(editor) {
        Ok(res) => res,
        Err(err) => {
            if let Some(d) = editor
                .format_state_mut::<State>()
                .and_then(|s| s.redaction.as_mut())
            {
                d.error_message = Some(err.clone());
            }
            editor.report(Err(err), cx);
            cx.notify();
            return;
        }
    };

    #[cfg(target_family = "wasm")]
    {
        let (stem, _) = editor.name_parts();
        let suggested = format!("{stem}-redacted.pdf");
        let done = text("pdf.redact.saved").to_string();
        if !editor.browser_export_kind(
            suggested,
            "application/pdf",
            bytes,
            Some(done.clone()),
            ibis_office_shell::host::LocalSaveKind::Save,
            window,
            cx,
        ) {
            editor.report(Ok(done), cx);
        }
        if let Some(json) = audit_json {
            let audit_name = format!("{stem}-redacted.audit.json");
            let _ = editor.browser_export_kind(
                audit_name,
                "application/json",
                json.into_bytes(),
                None,
                ibis_office_shell::host::LocalSaveKind::Save,
                window,
                cx,
            );
        }
        close(editor, window, cx);
    }

    #[cfg(not(target_family = "wasm"))]
    {
        let original = editor.file_path();
        let (stem, _) = editor.name_parts();
        let suggested = format!("{stem}-redacted.pdf");
        let picked = ibis_office_shell::save::prompt_new_path(
            cx,
            &editor.save_dialog_folder(),
            Some(&suggested),
            &[],
        );
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = picked.await else {
                return;
            };
            this.update_in(cx, |editor, window, cx| {
                use ibis_office_shell::save;
                if original.as_deref().is_some_and(|orig| save::same_file(orig, &path)) {
                    let msg = text("pdf.redact.keep-original").to_string();
                    if let Some(d) = editor
                        .format_state_mut::<State>()
                        .and_then(|s| s.redaction.as_mut())
                    {
                        d.error_message = Some(msg.clone());
                    }
                    editor.report_written(Err(msg), cx);
                    return;
                }
                if !ibis_formats::document_types::path_has_ext(&path, ibis_formats::document_types::EXT_PDF) {
                    let msg = text("pdf.redact.extension").to_string();
                    if let Some(d) = editor
                        .format_state_mut::<State>()
                        .and_then(|s| s.redaction.as_mut())
                    {
                        d.error_message = Some(msg.clone());
                    }
                    editor.report_written(Err(msg), cx);
                    return;
                }
                if let Err(err) = save::write_replacing(&path, &bytes) {
                    editor.report_written(Err(save::cannot_write(&path, &err)), cx);
                    return;
                }
                if let Some(json) = audit_json {
                    let audit_path = default_audit_path_for(&path);
                    if let Err(err) = save::write_beside(Some(&path), &audit_path, json.as_bytes()) {
                        editor.report_written(Err(err), cx);
                        return;
                    }
                }
                close(editor, window, cx);
                editor.report_written(Ok(text("pdf.redact.saved").to_string()), cx);
            })
            .ok();
        })
        .detach();
    }
}

/// Handle mouse down on the PDF canvas while drag-rectangle mode is active.
pub(crate) fn on_canvas_press(
    editor: &mut BaseEditor,
    page: usize,
    x_pt: f32,
    y_pt: f32,
    cx: &mut Context<BaseEditor>,
) -> bool {
    let Some(d) = editor
        .format_state_mut::<State>()
        .and_then(|s| s.redaction.as_mut())
    else {
        return false;
    };
    if !d.drag_mode {
        return false;
    }
    d.drag = Some(DragBox {
        page,
        start_x: x_pt,
        start_y: y_pt,
        cur_x: x_pt,
        cur_y: y_pt,
    });
    cx.notify();
    true
}

/// Handle mouse drag on the PDF canvas while drag-rectangle mode is active.
pub(crate) fn on_canvas_drag(
    editor: &mut BaseEditor,
    page: usize,
    x_pt: f32,
    y_pt: f32,
    cx: &mut Context<BaseEditor>,
) -> bool {
    let Some(d) = editor
        .format_state_mut::<State>()
        .and_then(|s| s.redaction.as_mut())
    else {
        return false;
    };
    if let Some(drag) = d.drag.as_mut()
        && drag.page == page
    {
        drag.cur_x = x_pt;
        drag.cur_y = y_pt;
        cx.notify();
        return true;
    }
    d.drag_mode
}

/// Handle mouse release on the PDF canvas while drag-rectangle mode is active.
pub(crate) fn on_canvas_release(
    editor: &mut BaseEditor,
    cx: &mut Context<BaseEditor>,
) -> bool {
    let finished = {
        let Some(d) = editor
            .format_state_mut::<State>()
            .and_then(|s| s.redaction.as_mut())
        else {
            return false;
        };
        if !d.drag_mode {
            return false;
        }
        d.drag.take()
    };
    if let Some(drag) = finished {
        let td = drag.top_down_rect();
        if td.width() >= 4.0 && td.height() >= 4.0 {
            let page_info = editor.format_state::<State>().and_then(|s| {
                s.viewer
                    .lock()
                    .expect("pdf viewer lock")
                    .pages
                    .get(drag.page)
                    .cloned()
            });
            if let Some(info) = page_info {
                let pdf_rect = top_down_rect_to_pdf_user_space(td, &info);
                add_manual_rect(editor, drag.page, pdf_rect, None, cx);
            }
        }
    }
    true
}

/// Snapshot of redaction overlays to paint on the PDF canvas (top-down page points).
pub(crate) struct CanvasOverlays {
    pub candidate_boxes: Vec<(usize, PdfRect, bool)>,
    pub active_drag: Option<(usize, PdfRect)>,
}

pub(crate) fn canvas_overlays(editor: &BaseEditor) -> Option<CanvasOverlays> {
    let state = editor.format_state::<State>()?;
    let d = state.redaction.as_ref()?;
    let viewer = state.viewer.lock().expect("pdf viewer lock");
    let mut candidate_boxes = Vec::new();
    for cand in &d.candidates {
        let Some(info) = viewer.pages.get(cand.page_index) else {
            continue;
        };
        for &r in &cand.rects {
            let td = ibis_pdf::redaction::pdf_user_space_to_top_down_rect(r, info);
            candidate_boxes.push((cand.page_index, td, cand.enabled));
        }
    }
    let active_drag = d.drag.map(|b| (b.page, b.top_down_rect()));
    Some(CanvasOverlays {
        candidate_boxes,
        active_drag,
    })
}

/// Render the PDF redaction dialog panel (`FormatEditor::dialog`).
pub(crate) fn render(
    editor: &mut BaseEditor,
    _window: &mut Window,
    cx: &mut Context<BaseEditor>,
) -> Option<SidebarPanel> {
    let d = editor.format_state::<State>()?.redaction.as_ref()?;
    let presets = d.presets;
    let phrase_input = d.phrase_input.clone();
    let reason_input = d.reason_input.clone();
    let selected = d.selected;
    let write_audit = d.write_audit_json;
    let drag_mode = d.drag_mode;
    let error_msg = d.error_message.clone();
    let candidates: Vec<(usize, usize, String, String, bool)> = d
        .candidates
        .iter()
        .enumerate()
        .map(|(i, c)| {
            (
                i,
                c.page_index + 1,
                c.matched_text.clone(),
                c.reason_label.clone(),
                c.enabled,
            )
        })
        .collect();

    let heading = |key: &str| {
        div()
            .text_sm()
            .text_color(ibis_office_shell::palette::rgb(0x5f6368))
            .font_weight(FontWeight::SEMIBOLD)
            .mt_2()
            .child(text(key))
    };

    let preset_row_1 = checkbox_row(
        "",
        PRESET_LIST[..4].iter().enumerate().map(|(i, (_, id, key))| {
            let checked = presets[i];
            checkbox_button(
                SharedString::from(format!("pdf-redact-preset-{id}")),
                text(key),
                checked,
                false,
                cx.listener(move |e, _, w, cx| toggle_preset(e, i, w, cx)),
            )
        }),
    );
    let preset_row_2 = checkbox_row(
        "",
        PRESET_LIST[4..].iter().enumerate().map(|(offset, (_, id, key))| {
            let i = offset + 4;
            let checked = presets[i];
            checkbox_button(
                SharedString::from(format!("pdf-redact-preset-{id}")),
                text(key),
                checked,
                false,
                cx.listener(move |e, _, w, cx| toggle_preset(e, i, w, cx)),
            )
        }),
    );

    let add_phrase_btn = action_button("pdf-redact-add-phrase")
        .small()
        .label(text("pdf.redact.add"))
        .on_click(cx.listener(|e, _, w, cx| {
            let Some(input) = e
                .format_state::<State>()
                .and_then(|s| s.redaction.as_ref())
                .map(|d| d.phrase_input.clone())
            else {
                return;
            };
            let phrase = input.read(cx).value().trim().to_string();
            if !phrase.is_empty() {
                add_phrase_impl(e, phrase, w, cx);
                input.update(cx, |field, cx| field.set_value("", w, cx));
            }
        }));
    let phrase_row = control_action_row(
        text("pdf.redact.add-phrase"),
        text_field(&phrase_input).select_on_focus(),
        [add_phrase_btn],
    );

    let drag_btn_label = if drag_mode {
        text("pdf.redact.drag-rect-active")
    } else {
        text("pdf.redact.drag-rect")
    };
    let drag_row = inline_row(
        "",
        [action_button("pdf-redact-drag-mode")
            .small()
            .label(drag_btn_label)
            .on_click(cx.listener(|e, _, _, cx| {
                if let Some(d) = e
                    .format_state_mut::<State>()
                    .and_then(|s| s.redaction.as_mut())
                {
                    d.drag_mode = !d.drag_mode;
                    if !d.drag_mode {
                        d.drag = None;
                    }
                    cx.notify();
                }
            }))],
    );

    let mut candidate_list = v_flex()
        .id("pdf-redact-cand-list")
        .gap_1()
        .max_h(px(200.0))
        .overflow_y_scroll();
    if candidates.is_empty() {
        candidate_list = candidate_list.child(
            div()
                .text_xs()
                .text_color(ibis_office_shell::palette::rgb(0x6b7280))
                .child(text("pdf.redact.candidates-empty")),
        );
    } else {
        for (idx, page, matched, reason, enabled) in &candidates {
            let i = *idx;
            let label = format!("p.{page}  {matched}  [{reason}]");
            let is_sel = selected == Some(i);
            let sel_btn = action_button(SharedString::from(format!("pdf-redact-select-{i}")))
                .small()
                .label(if is_sel { "●" } else { "○" })
                .on_click(cx.listener(move |e, _, w, cx| select_candidate(e, i, w, cx)));
            let row = control_action_row(
                "",
                checkbox_button(
                    SharedString::from(format!("pdf-redact-cand-{i}")),
                    SharedString::from(label),
                    *enabled,
                    false,
                    cx.listener(move |e, _, _, cx| toggle_candidate(e, i, cx)),
                ),
                [sel_btn],
            );
            candidate_list = candidate_list.child(row);
        }
    }

    let apply_reason_btn = action_button("pdf-redact-apply-reason")
        .small()
        .label(text("pdf.redact.apply-reason"))
        .on_click(cx.listener(|e, _, _, cx| {
            let reason = e
                .format_state::<State>()
                .and_then(|s| s.redaction.as_ref())
                .map(|d| d.reason_input.read(cx).value().trim().to_string())
                .unwrap_or_default();
            apply_reason_to_selected(e, reason, cx);
        }));
    let reason_row = control_action_row(
        text("pdf.redact.reason"),
        text_field(&reason_input).select_on_focus(),
        [apply_reason_btn],
    );

    let audit_row = checkbox_row(
        "",
        [checkbox_button(
            "pdf-redact-write-audit",
            text("pdf.redact.write-audit"),
            write_audit,
            false,
            cx.listener(move |e, _, _, cx| set_write_audit_json(e, !write_audit, cx)),
        )],
    );

    let mut body = v_flex()
        .gap_2()
        .px(px(18.0))
        .py(px(8.0))
        .child(heading("pdf.redact.presets"))
        .child(preset_row_1)
        .child(preset_row_2)
        .child(phrase_row)
        .child(drag_row);

    if drag_mode {
        body = body.child(
            div()
                .text_xs()
                .text_color(ibis_office_shell::palette::rgb(0xb45309))
                .child(text("pdf.redact.drag-hint")),
        );
    }

    body = body
        .child(heading("pdf.redact.candidates"))
        .child(candidate_list)
        .child(reason_row)
        .child(audit_row);

    if let Some(err) = error_msg {
        body = body.child(
            div()
                .text_xs()
                .text_color(ibis_office_shell::palette::rgb(0xb91c1c))
                .child(SharedString::from(err)),
        );
    }

    let footer = ActionBar::ok_cancel(
        "pdf-redact",
        cx.listener(|e, _, w, cx| save_redacted_copy(e, w, cx)),
        cx.listener(|e, _, w, cx| {
            close(e, w, cx);
        }),
    );

    let panel: AnyElement = body.into_any_element();
    let built = SidebarPanel::with_footer(text("pdf.redact.title"), panel, footer);
    Some(if drag_mode {
        built.modeless_named(DIALOG_KEY)
    } else {
        built.modal_named(DIALOG_KEY)
    })
}
