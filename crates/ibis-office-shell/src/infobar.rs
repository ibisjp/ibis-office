// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The information bar under the ribbon (Office's yellow bar: protection, marked as final, read-only
//! recommended, viewing mode, ...). Which bar a screen shows is decided in one place, `infobar_kind`, for the
//! document (DOCX), spreadsheet (XLSX) and presentation (PPTX) screens alike; the bar is drawn by one component,
//! `render_infobar`. A bar that only one screen has (Office shows it only there) is a kind that only that screen's
//! branch returns.

use gpui_kit::*;
use gpui_kit::prelude::FluentBuilder as _;
use crate::format::with_format;

use crate::editor::BaseEditor;
use crate::palette::rgb;

/// The bars the screens can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InfoBarKind {
    /// DOCX: restrict editing, no changes allowed.
    ProtectReadOnly,
    /// DOCX: restrict editing, comments only.
    ProtectComments,
    /// DOCX: restrict editing, forms only.
    ProtectForms,
    /// DOCX: formatting restrictions.
    ProtectFormatting,
    /// DOCX / PPTX / XLSX: marked as final.
    MarkAsFinal,
    /// DOCX / PPTX / XLSX: a password to modify, not yet given.
    ModifyPassword,
    /// DOCX / PPTX / XLSX: the file is set to 「常に読み取り専用で開く」 and opened so (#460: as PowerPoint opens it, on the three screens).
    ReadOnlyRecommended,
    /// DOCX: Read Mode.
    ReadMode,
    /// DOCX: Viewing mode chosen in the document (the user can switch to editing).
    Viewing,
    /// DOCX: an older compatibility mode.
    Compatibility,
    /// XLSX / PPTX: the file was read from an old binary format (.xls, .ppt): Compatibility Mode, until it is saved in a current format.
    LegacyFormat,
    /// Every screen: the CMYK mode is on and no ICC profile is chosen yet (the colours are shown by the simple conversion).
    CmykProfileHint,
    /// Every screen: the file was made with an ICC profile this PC does not have.
    CmykProfileMissing,
    /// Every screen: the file has digital signatures (editing and saving removes them). The button shows what they are.
    DigitalSignature,
    /// Every screen: the host that embeds the editor says the document is read-only (the file is open for somebody else, no permission, ...).
    /// The words are the host's (`host.read_only`); the button is 名前を付けて保存, which opens the host's file window.
    HostReadOnly,
    /// PDF: the file draws Japanese, Chinese or Korean in fonts it does not embed and the PC has none of them (#362): the button opens the fonts' download (Help > Setup).
    MissingCjkFont,
    /// Every screen: a notice of the host (`notify`: no connection to the server, the lock was lost, ...); the words are the host's.
    HostNotice,
    /// PPTX (a Marp deck kept by a host, K0284): the automatic save was not written, for its Markdown would lose edits. The button saves it as a .pptx.
    MarpAutoSaveHeld,
    /// DOCX (from `.eml`, K0260): the message references external HTTP(S) resources that are blocked by default until the user clicks the load button.
    ExternalResources,
    /// XLSX (GitHub issue #252): the workbook contains VBA macros that are disabled by default until the user clicks Enable Macros.
    VbaMacrosDisabled,
    /// XLSX (GitHub issue #252 D2): a VBA macro tried to open an external ADODB connection outside the workbook folder.
    VbaExternalAdodb,
    /// Every screen and the start window: a file of the user's settings could not be written or read (`kept_file_notice`). It comes before the others: what it tells is about the app, and it goes when it is closed.
    KeptFile,
}

/// What one button of a bar does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InfoBarAction {
    /// The bar's own action (`run_infobar_action`).
    Main,
    /// Choose an ICC profile (shell/cmyk_profile.rs).
    ChooseProfile,
    /// Open the page where profiles are given out, in the browser.
    OpenProfileSource,
    /// Close the bar (it is not shown again for this).
    Dismiss,
    /// Go on with the simple conversion.
    UseSimpleConversion,
}

/// A bar's (bar id, button id, title key, message key, button key).
pub type InfoBarSpec = (&'static str, &'static str, &'static str, &'static str, &'static str);

impl InfoBarKind {
    /// The bar's buttons from the left: (button id, label key, what it does). A bar with one button has the one `spec` gives.
    fn buttons(self, first: (&'static str, &'static str)) -> Vec<(&'static str, &'static str, InfoBarAction)> {
        match self {
            // The words are the host's; there is nothing to press.
            InfoBarKind::HostNotice => Vec::new(),
            // 名前を付けて保存 only where the host gave the file window and the save-as.
            InfoBarKind::HostReadOnly if !(crate::host::capabilities().list_folder && crate::host::capabilities().save_file_as) => Vec::new(),
            InfoBarKind::CmykProfileHint => vec![
                (first.0, first.1, InfoBarAction::ChooseProfile),
                ("infobar-btn-cmyk-source", "shell.infobar.cmyk.source", InfoBarAction::OpenProfileSource),
                ("infobar-btn-cmyk-later", "shell.infobar.cmyk.later", InfoBarAction::Dismiss),
            ],
            InfoBarKind::CmykProfileMissing => vec![
                (first.0, first.1, InfoBarAction::ChooseProfile),
                ("infobar-btn-cmyk-simple", "shell.infobar.cmyk.simple", InfoBarAction::UseSimpleConversion),
            ],
            _ => vec![(first.0, first.1, InfoBarAction::Main)],
        }
    }

    /// (bar id, button id, title key, message key, button key) of the bars the formats share. The ids are written out so the i18n
    /// check sees them. A format that words a bar in its own way gives its own (`FormatEditor::infobar_spec`).
    fn spec(self) -> InfoBarSpec {
        match self {
            InfoBarKind::LegacyFormat => ("xlsx-infobar-legacy", "infobar-btn-convert-legacy", "xlsx.infobar.legacy.title", "xlsx.infobar.legacy.message", "xlsx.infobar.legacy.convert"),
            InfoBarKind::CmykProfileHint => ("infobar-cmyk-hint", "infobar-btn-cmyk-choose", "shell.infobar.cmyk.title", "shell.infobar.cmyk.hint.message", "shell.infobar.cmyk.choose"),
            InfoBarKind::CmykProfileMissing => ("infobar-cmyk-missing", "infobar-btn-cmyk-choose", "shell.infobar.cmyk.title", "shell.infobar.cmyk.missing.message", "shell.infobar.cmyk.choose-short"),
            InfoBarKind::DigitalSignature => ("infobar-signature", "infobar-btn-signature-inspect", "shell.infobar.signature.title", "shell.infobar.signature.message", "shell.infobar.signature.inspect"),
            InfoBarKind::HostReadOnly => ("host-infobar-readonly", "infobar-btn-host-save-as", "shell.infobar.host.readonly.title", "shell.infobar.host.readonly.message", "shell.infobar.host.save-as"),
            InfoBarKind::MissingCjkFont => ("pdf-infobar-cjk-font", "infobar-btn-cjk-font-download", "shell.infobar.cjk-font.title", "shell.infobar.cjk-font.message", "shell.infobar.cjk-font.download"),
            InfoBarKind::HostNotice => ("host-infobar-notice", "infobar-btn-host-notice", "shell.infobar.host.notice.title", "shell.infobar.host.notice.message", "shell.infobar.host.notice.title"),
            InfoBarKind::KeptFile => ("infobar-kept-file", "infobar-btn-kept-file-close", "settings.title", "shell.kept-file.not-saved", "_shell.close"),
            InfoBarKind::ProtectReadOnly => ("docx-infobar-protected-readonly", "infobar-btn-stop-protection", "docx.infobar.protect.readonly.title", "docx.infobar.protect.readonly.message", "docx.infobar.protect.stop"),
            InfoBarKind::ProtectComments => ("docx-infobar-protected-comments", "infobar-btn-stop-protection", "docx.infobar.protect.comments.title", "docx.infobar.protect.comments.message", "docx.infobar.protect.stop"),
            InfoBarKind::ProtectForms => ("docx-infobar-protected-forms", "infobar-btn-stop-protection", "docx.infobar.protect.forms.title", "docx.infobar.protect.forms.message", "docx.infobar.protect.stop"),
            InfoBarKind::ProtectFormatting => ("docx-infobar-protected-formatting", "infobar-btn-stop-protection", "docx.infobar.protect.formatting.title", "docx.infobar.protect.formatting.message", "docx.infobar.protect.stop"),
            InfoBarKind::MarkAsFinal => ("docx-infobar-final", "infobar-btn-edit-anyway", "docx.infobar.final.title", "docx.infobar.final.message", "docx.infobar.final.edit-anyway"),
            InfoBarKind::ModifyPassword => ("pptx-infobar-modify", "infobar-btn-modify-password", "pptx.infobar.modify.title", "pptx.infobar.modify.message", "pptx.infobar.modify.unlock"),
            InfoBarKind::ReadOnlyRecommended => ("infobar-read-only-recommended", "infobar-btn-enable-editing", "", "shell.infobar.read-only-recommended.message", "shell.infobar.read-only-recommended.edit"),
            InfoBarKind::ReadMode => ("docx-infobar-readmode", "infobar-btn-exit-readmode", "docx.infobar.readmode.title", "docx.infobar.readmode.message", "docx.infobar.readmode.exit"),
            InfoBarKind::Viewing => ("docx-infobar-viewing", "infobar-btn-switch-to-editing", "docx.infobar.viewing.title", "docx.infobar.viewing.message", "docx.infobar.viewing.edit"),
            InfoBarKind::Compatibility => ("docx-infobar-compat", "infobar-btn-convert-compat", "docx.infobar.compat.title", "docx.infobar.compat.message", "docx.infobar.compat.convert"),
            InfoBarKind::MarpAutoSaveHeld => ("infobar-marp-auto-save-held", "infobar-btn-marp-save-pptx", "shell.infobar.marp-held.title", "shell.infobar.marp-held.message", "shell.marp-loss.save-pptx"),
            InfoBarKind::ExternalResources => ("infobar-external-resources", "infobar-btn-load-external-resources", "shell.infobar.external-resources.title", "shell.infobar.external-resources.message", "shell.infobar.external-resources.load"),
            InfoBarKind::VbaMacrosDisabled => ("xlsx-infobar-vba-disabled", "infobar-btn-enable-macros", "xlsx.infobar.vba.title", "xlsx.infobar.vba.message", "xlsx.infobar.vba.enable"),
            InfoBarKind::VbaExternalAdodb => ("xlsx-infobar-vba-adodb", "infobar-btn-allow-adodb", "xlsx.infobar.vba-adodb.title", "xlsx.infobar.vba-adodb.message", "xlsx.infobar.vba-adodb.allow"),
        }
    }
}

impl BaseEditor {
    /// XLSX: the workbook is marked as final (`_MarkAsFinal` in docProps/custom.xml, Excel's 最終版にする).
    pub fn is_xlsx_mark_as_final(&self) -> bool {
        use ibis_doc_model::CustomPropertyValue;
        self.presentation().workbook.as_deref().is_some_and(|w| w.properties.custom.iter().any(|p| p.name == "_MarkAsFinal" && matches!(p.value, CustomPropertyValue::Bool(true))))
    }

    /// XLSX: the bar's button. Excel removes the mark and the sheet can be edited (undo puts the mark back).
    pub fn xlsx_edit_anyway(&mut self, cx: &mut Context<Self>) {
        let Some(wb) = self.presentation().workbook.as_deref() else { return };
        let mut properties = wb.properties.clone();
        properties.custom.retain(|p| p.name != "_MarkAsFinal");
        if let Err(err) = self.document.execute(vec![ibis_doc_model::Command::Sheet(ibis_doc_model::SheetCommand::SetDocumentProperties(properties))]) {
            log::warn!("edit anyway rejected: {err}");
        }
        cx.notify();
    }

    /// The one place that decides which information bar the open file's screen shows (None for none).
    pub fn infobar_kind(&self) -> Option<InfoBarKind> {
        self.infobar_forced.or_else(|| crate::kept_file_notice::shown().map(|_| InfoBarKind::KeptFile)).or_else(|| self.base_infobar_kind()).or_else(|| self.cmyk_notice.map(|n| match n {
            crate::cmyk_profile::CmykNotice::Hint => InfoBarKind::CmykProfileHint,
            crate::cmyk_profile::CmykNotice::Missing => InfoBarKind::CmykProfileMissing,
        }))
    }

    fn base_infobar_kind(&self) -> Option<InfoBarKind> {
        // A password to modify, not yet given: the same bar on every screen.
        if self.is_modify_locked() {
            return Some(InfoBarKind::ModifyPassword);
        }
        // 「常に読み取り専用で開く」, opened so (#460): the same bar on every screen, until ［編集］.
        if self.read_only_bar {
            return Some(InfoBarKind::ReadOnlyRecommended);
        }
        // The host's words come before the file's own bars: a notice of the host (it changes while the document is open), then read-only.
        if !self.host.notices.is_empty() {
            return Some(InfoBarKind::HostNotice);
        }
        if self.host.read_only.is_some() {
            return Some(InfoBarKind::HostReadOnly);
        }
        // The file's digital signatures come before the bars of the format: they are what an edit loses.
        if self.signature.present {
            return Some(InfoBarKind::DigitalSignature);
        }
        // Unloaded manual-consent external resources (e.g. remote images in `.eml`, K0260): blocked by default until user opt-in.
        // Auto-load entries (Markdown `<img>`, K0188 R5-6) fetch automatically without blocking behind an InfoBar.
        if self.presentation().external_resources.iter().any(|r| !r.loaded && !r.auto_load) {
            return Some(InfoBarKind::ExternalResources);
        }
        // A Marp deck the host's automatic save did not write (K0284): until it is saved.
        if self.marp_auto_save_held && self.is_dirty() {
            return Some(InfoBarKind::MarpAutoSaveHeld);
        }
        with_format!(self, infobar_kind(self))
    }

    /// The information bar to put under the ribbon, or None.
    pub fn render_infobar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        // (Over a phone's keyboard its height is the text's: it is there again when the keyboard goes.)
        if self.typing_room_is_low() {
            return None;
        }
        let kind = self.infobar_kind()?;
        Some(self.render_infobar_of(kind, cx))
    }

    /// The bar about the files of the user's settings alone, for the start window.
    pub(crate) fn render_kept_file_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        crate::kept_file_notice::shown().map(|_| self.render_infobar_of(InfoBarKind::KeptFile, cx))
    }

    fn render_infobar_of(&self, kind: InfoBarKind, cx: &mut Context<Self>) -> AnyElement {
        let (bar_id, btn_id, title_key, message_key, button_key) = with_format!(self, infobar_spec(kind)).unwrap_or_else(|| kind.spec());
        // (A bar of one sentence has no title: 「常に読み取り専用で開く」, #460, the user's words.)
        let mut title: SharedString = if title_key.is_empty() { SharedString::default() } else { crate::i18n::text(title_key) };
        if let Some(suffix) = with_format!(self, infobar_title_suffix(self, kind)) {
            title = format!("{} ({})", title, suffix).into();
        }
        // The host's bars: its own words (the notice of the highest level; the read-only reason, or the editor's own words).
        let host_notice = self.host_notice_shown();
        if let Some(notice) = host_notice.as_ref().filter(|_| kind == InfoBarKind::HostNotice) {
            title = crate::i18n::text(match notice.level {
                crate::host_editor::HostNoticeLevel::Error => "shell.infobar.host.notice.error",
                crate::host_editor::HostNoticeLevel::Warn => "shell.infobar.host.notice.warn",
                crate::host_editor::HostNoticeLevel::Info => "shell.infobar.host.notice.info",
            });
        }
        let kept_file = (kind == InfoBarKind::KeptFile).then(crate::kept_file_notice::shown).flatten();
        if let Some((file, _)) = &kept_file {
            title = file.clone().into();
        }
        let message: SharedString = if let Some((_, message)) = kept_file {
            message.into()
        } else if kind == InfoBarKind::HostNotice {
            host_notice.map(|n| SharedString::from(n.message)).unwrap_or_default()
        } else if kind == InfoBarKind::HostReadOnly {
            self.host.read_only.clone().flatten().filter(|m| !m.is_empty()).map(SharedString::from).unwrap_or_else(|| crate::i18n::text(message_key))
        } else if kind == InfoBarKind::CmykProfileMissing {
            crate::i18n::format(message_key, &[("name", &self.presentation().cmyk.profile.clone().unwrap_or_default())]).into()
        } else {
            crate::i18n::text(message_key)
        };
        let buttons = kind.buttons((btn_id, button_key));
            div()
                .id(bar_id)
                .w_full()
                .bg(rgb(0xfff4ce))
                .border_b_1()
                .border_color(rgb(0xedebe9))
                .px(px(16.))
                .py(px(6.))
                .flex()
                .flex_row()
                // The words and the buttons are in the room the window has: what does not fit goes on to the next line (the buttons under the words, the message under the title), as long as it takes,
                // rather than the words running behind the buttons or past the window's edge (a long language, a narrow window).
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_x_3()
                .gap_y_1()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_x_2()
                        .min_w_0()
                        .max_w_full()
                        .flex_1()
                        .when(!title.is_empty(), |d| d.child(div().flex_none().text_size(px(12.)).font_weight(FontWeight::BOLD).text_color(rgb(0x323130)).child(title)))
                        .child(div().min_w_0().max_w_full().text_size(px(12.)).text_color(rgb(0x605e5c)).child(message)),
                )
                .child(div().flex().flex_row().flex_wrap().items_center().gap_2().flex_none().max_w_full().children(buttons.into_iter().map(|(id, key, action)| {
                    div()
                        .id(id)
                        .relative()
                        .px(px(12.))
                        .py(px(4.))
                        .rounded_sm()
                        .border_1()
                        .border_color(rgb(0x8a8886))
                        .bg(rgb(0xffffff))
                        .text_size(px(12.))
                        .text_color(rgb(0x323130))
                        .cursor_pointer()
                        .hover(|h| h.bg(rgb(0xf3f2f1)))
                        .child(crate::i18n::text(key))
                        // (Where the button is drawn, for the scenarios' clicks.)
                        .child(canvas(|_, _, _| (), move |bounds, _, _, _| {
                            #[cfg(not(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm"))))]
                            let _ = bounds;
                            #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
                            crate::scenario::button_probe::record_bounds(id, bounds);
                        }).absolute().inset_0())
                        .on_click(cx.listener(move |this, _, window, cx| this.run_infobar_button(kind, action, window, cx)))
                })))
                .into_any_element()
    }

    /// What a button of the bar does.
    fn run_infobar_button(&mut self, kind: InfoBarKind, action: InfoBarAction, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            InfoBarAction::Main => self.run_infobar_action(kind, window, cx),
            InfoBarAction::ChooseProfile => self.open_cmyk_profile_chooser(window, cx),
            InfoBarAction::OpenProfileSource => crate::external::open_url(crate::cmyk_profile::PROFILE_SOURCE_URL, cx),
            InfoBarAction::Dismiss => self.dismiss_cmyk_notice(cx),
            InfoBarAction::UseSimpleConversion => self.use_simple_cmyk_conversion(cx),
        }
    }

    /// What the bar's button does: the shell's own bars here, the format's by its `infobar_action`.
    fn run_infobar_action(&mut self, kind: InfoBarKind, window: &mut Window, cx: &mut Context<Self>) {
        match kind {
            InfoBarKind::ModifyPassword => self.ask_modify_password_to_unlock(window, cx),
            InfoBarKind::ReadOnlyRecommended => self.lift_read_only_bar(window, cx),
            // The model is already the current format; saving it under a new name (.xlsx / .pptx) makes it so.
            InfoBarKind::LegacyFormat => self.save_as_then(window, cx, |this, _, cx| {
                this.opened_from_legacy = false;
                cx.notify();
            }),
            // 名前を付けて保存 of the host's read-only bar: the file window, to save a copy of its own.
            InfoBarKind::HostReadOnly => self.open_host_file_dialog(crate::host_file_dialog::Mode::SaveAs, None, window, cx),
            InfoBarKind::HostNotice => {}
            InfoBarKind::KeptFile => crate::kept_file_notice::close(cx),
            InfoBarKind::DigitalSignature => self.show_signature_report(cx),
            InfoBarKind::MissingCjkFont => self.open_font_setup(window, cx),
            InfoBarKind::ExternalResources => self.load_external_resources(window, cx),
            InfoBarKind::MarpAutoSaveHeld => self.save_marp_as_pptx(None, window, cx),
            InfoBarKind::CmykProfileHint | InfoBarKind::CmykProfileMissing => {}
            _ => with_format!(self, infobar_action(self, kind, window, cx)),
        }
    }
}
