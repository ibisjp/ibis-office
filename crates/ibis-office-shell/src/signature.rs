// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Digital signatures of the open file (GitHub issue #232): the information bar that says the file is signed, the question before a
//! save or an export that makes the signatures invalid, and the report of what the signatures are (`ibis_ooxml::signature`, for the
//! document, spreadsheet and presentation screens alike).
//!
//! What is looked at is only the file as it was opened: whether the signature value and the digests of the parts the signature
//! covers agree with the file, whether the signing certificate is trusted (judged by the operating system via `signature_trust`),
//! and any RFC 3161 XAdES signature time-stamps (imprint, TSA signature, time, and TSA certificate trust). A file changed here is
//! checked by saving it and opening the saved file again.

use std::rc::Rc;

use gpui_kit::*;
use crate::signature_trust::{self, Trust};
use ibis_formats::ibis_ooxml::signature::{Check, Inspection, Malformed, Reason, SignatureReport, Status, TimestampReport};

use crate::editor::BaseEditor;
use crate::format::with_format;
use crate::i18n::{format, text};

/// What the screen knows of the open file's signatures.
#[derive(Clone, Debug, Default)]
pub struct SignatureState {
    /// The file as opened has digital signatures.
    pub present: bool,
    /// The user answered OK to "saving makes the signatures invalid": not asked again for this file.
    pub save_acknowledged: bool,
    /// The same for an export (a PDF, an image, a copy in another format), which never carries the signatures.
    pub export_acknowledged: bool,
}

/// What is about to be written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignatureWay {
    /// 保存, 名前を付けて保存, コピーを作成: the file with the edits made; invalid only if something was edited.
    Save,
    /// A format that does not carry signatures (PDF, images, OpenDocument, a slide show or template, without macros).
    Export,
}

/// How many lines of what does not agree one signature lists.
const DETAIL_LINES: usize = 5;

impl BaseEditor {
    /// Whether the file as opened has digital signatures.
    pub fn has_digital_signature(&self) -> bool {
        self.signature.present
    }

    /// The file just opened: remember whether it is signed (a cheap look at the two relationship parts; the check is made when asked).
    pub(crate) fn note_loaded_signatures(&mut self, source: &ibis_formats::Source) {
        self.signature = SignatureState { present: source.has_signature(), ..SignatureState::default() };
    }

    /// Before writing the file: if it is signed and what is written would not carry valid signatures, ask (OK or キャンセル) and
    /// return true; the caller stops, and `again` runs the same action once OK is answered (the question is not asked twice for the
    /// file). Returns false when there is nothing to ask. Every way of writing the document starts here.
    pub fn confirm_signature_loss(
        &mut self,
        way: SignatureWay,
        window: &mut Window,
        cx: &mut Context<Self>,
        again: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> bool {
        let needed = self.signature.present
            && match way {
                SignatureWay::Save => !self.signature.save_acknowledged && self.is_dirty(),
                SignatureWay::Export => !self.signature.export_acknowledged,
            };
        if !needed {
            return false;
        }
        let handle = window.window_handle();
        let again = Rc::new(again);
        let message = match way {
            SignatureWay::Save => text("shell.signature.confirm.save"),
            SignatureWay::Export => text("shell.signature.confirm.export"),
        };
        self.ask(
            text("shell.signature.confirm.title"),
            message,
            Rc::new(move |this: &mut Self, cx: &mut Context<Self>| {
                match way {
                    SignatureWay::Save => this.signature.save_acknowledged = true,
                    SignatureWay::Export => this.signature.export_acknowledged = true,
                }
                let again = again.clone();
                // The answer has no window; the action goes on in the window it was asked in.
                cx.spawn(async move |this, cx| {
                    cx.update_window(handle, |_, window, cx| {
                        this.update(cx, |this, cx| again(this, window, cx)).ok();
                    })
                    .ok();
                })
                .detach();
            }),
            cx,
        );
        true
    }

    /// What is about to be written, without the digital signatures when the file as written would not carry valid ones (Office
    /// takes them out too): the file was edited, or `always` (an export, or a save into another kind of file). Returns the bytes and
    /// whether the signatures were taken out. An unedited save keeps them (the file is the original, so they still agree).
    pub(crate) fn without_signatures(&self, bytes: Vec<u8>, always: bool) -> (Vec<u8>, bool) {
        if !self.signature.present || !(always || self.is_dirty()) {
            return (bytes, false);
        }
        match ibis_formats::ibis_ooxml::signature::strip_bytes(&bytes) {
            Ok(Some(stripped)) => (stripped, true),
            // Not a package, or none inside: as it is. A package that cannot be rewritten is written as it is, not lost.
            Ok(None) | Err(_) => (bytes, false),
        }
    }

    /// The signatures were written out of the file: the bar goes, and nothing more is asked.
    pub(crate) fn signatures_removed(&mut self) {
        self.signature = SignatureState::default();
    }

    /// The information bar's button: look at the signatures of the file as opened, and show the result.
    // limit-ok: sized by data already in memory (the input's own length), not by a number read from a file
    pub fn show_signature_report(&mut self, cx: &mut Context<Self>) {
        // A viewer of a PDF, XPS or OFD words its own report (its signatures are not an Open Packaging package).
        if let Some(report) = with_format!(self, signature_report(self)) {
            self.show_alert(text("shell.signature.report.title"), report.into(), cx);
            return;
        }
        let Some(source) = self.source.clone() else { return };
        let inspection = source.inspect_signatures();
        // The report is shown at once with the certificates "being checked"; the system's judgment (it may fetch revocation lists,
        // a few seconds) is made off the screen's thread and fills the lines in.
        let targets: Vec<(Vec<Vec<u8>>, Vec<Vec<Vec<u8>>>)> = match &inspection {
            Inspection::Signed(reports) => reports
                .iter()
                .map(|r| (r.certificates.clone(), r.timestamps.iter().map(|ts| if ts.status == Status::Malformed { Vec::new() } else { ts.certificates.clone() }).collect()))
                .collect(),
            _ => Vec::new(),
        };
        let title = text("shell.signature.report.title");
        let pending: Vec<SignatureTrust> = targets.iter().map(|(_, tss)| SignatureTrust { signer: None, timestamps: vec![None; tss.len()] }).collect();
        self.show_alert(title.clone(), report_text(&inspection, &pending).into(), cx);
        if targets.is_empty() {
            return;
        }
        cx.spawn(async move |this, cx| {
            let trusts = cx
                .background_executor()
                .spawn(async move {
                    targets
                        .iter()
                        .map(|(signer, tss)| SignatureTrust {
                            signer: Some(signature_trust::evaluate(signer)),
                            timestamps: tss.iter().map(|c| (!c.is_empty()).then(|| signature_trust::evaluate_tsa(c))).collect(),
                        })
                        .collect::<Vec<_>>()
                })
                .await;
            this.update(cx, |this, cx| {
                // Only if this report is still the one on the screen.
                if this.alert.as_ref().is_some_and(|(t, _)| *t == title) {
                    this.show_alert(title, report_text(&inspection, &trusts).into(), cx);
                }
            })
            .ok();
        })
        .detach();
    }
}

/// Trust judgments for one signature and each of its RFC 3161 time-stamps (`None` while being checked).
#[derive(Clone, Debug, Default)]
pub(crate) struct SignatureTrust {
    pub(crate) signer: Option<Trust>,
    pub(crate) timestamps: Vec<Option<Trust>>,
}

/// The words of the report for what `ibis_ooxml::signature::inspect` found.
/// `trusts[i]` holds the system's judgment of signature `i`'s signer and TSA certificates.
pub(crate) fn report_text(inspection: &Inspection, trusts: &[SignatureTrust]) -> String {
    let mut lines: Vec<String> = Vec::new();
    match inspection {
        Inspection::Unsigned => lines.push(text("shell.signature.report.none").to_string()),
        Inspection::Malformed(why) => lines.push(format("shell.signature.report.broken", &[("reason", &malformed_word(why))])),
        Inspection::Signed(reports) => {
            let empty = SignatureTrust::default();
            for (i, report) in reports.iter().enumerate() {
                lines.extend(signature_lines(i + 1, report, trusts.get(i).unwrap_or(&empty)));
            }
            // With several signatures: the parts none of them lists, as a line of its own (GitHub issue #232, R9).
            let by_none = ibis_formats::ibis_ooxml::signature::uncovered_by_every_signature(reports);
            if reports.len() > 1 && !by_none.is_empty() {
                lines.push(format("shell.signature.report.uncovered-by-all", &[("count", &by_none.len())]));
            }
        }
    }
    lines.push(String::new());
    lines.push(text("shell.signature.report.notice").to_string());
    lines.join("\n")
}

fn signature_lines(n: usize, report: &SignatureReport, trust: &SignatureTrust) -> Vec<String> {
    let mut lines = Vec::new();
    let result = match (report.status, &report.malformed) {
        (Status::Consistent, _) => text("shell.signature.result.consistent").to_string(),
        (Status::Mismatch, _) => text("shell.signature.result.mismatch").to_string(),
        (Status::Unsupported, _) => text("shell.signature.result.unsupported").to_string(),
        (Status::Uninspectable, _) => text("shell.signature.result.uninspectable").to_string(),
        (Status::Malformed, why) => format("shell.signature.result.malformed", &[("reason", &why.as_ref().map(malformed_word).unwrap_or_default())]),
    };
    lines.push(format("shell.signature.report.head", &[("n", &n), ("part", &report.part), ("result", &result)]));
    if let Some(signer) = &report.signer {
        lines.push(format("shell.signature.report.signer", &[("name", signer)]));
    }
    if let Some(value) = &report.signature_value {
        lines.push(format("shell.signature.report.value", &[("state", &check_word(value))]));
    }
    if report.malformed.is_none() {
        lines.push(format("shell.signature.report.trust", &[("state", &trust_word(trust.signer))]));
        if report.timestamps.is_empty() {
            lines.push(text("shell.signature.report.timestamp-none").to_string());
        } else {
            for (ti, ts) in report.timestamps.iter().enumerate() {
                let state = timestamp_state_word(ts);
                if let Some(gen_time) = &ts.gen_time {
                    let display_time = format_utc_display(gen_time);
                    lines.push(format("shell.signature.report.timestamp", &[("time", &display_time), ("state", &state)]));
                } else {
                    lines.push(format("shell.signature.report.timestamp-no-time", &[("state", &state)]));
                }
                if ts.status != Status::Malformed && !ts.certificates.is_empty() {
                    let tsa_trust = trust.timestamps.get(ti).copied().flatten();
                    lines.push(format("shell.signature.report.timestamp-tsa-trust", &[("state", &trust_word(tsa_trust))]));
                }
            }
        }
    }
    if !report.references.is_empty() {
        let matched = report.references.iter().filter(|r| r.check == Check::Match).count();
        lines.push(format("shell.signature.report.digests", &[("matched", &matched), ("total", &report.references.len())]));
        let others: Vec<_> = report.references.iter().filter(|r| r.check != Check::Match).collect();
        for r in others.iter().take(DETAIL_LINES) {
            lines.push(format("shell.signature.report.detail", &[("what", &reference_name(&r.uri)), ("state", &check_word(&r.check))]));
        }
        if others.len() > DETAIL_LINES {
            lines.push(format("shell.signature.report.more", &[("count", &(others.len() - DETAIL_LINES))]));
        }
    }
    if let Some(scope) = &report.scope {
        if scope.unchecked {
            lines.push(text("shell.signature.report.duplicate-names").to_string());
        }
        if !scope.uncovered_parts.is_empty() {
            lines.push(format("shell.signature.report.uncovered", &[("count", &scope.uncovered_parts.len())]));
            for name in scope.uncovered_parts.iter().take(DETAIL_LINES) {
                lines.push(format("shell.signature.report.uncovered-item", &[("what", name)]));
            }
            if scope.uncovered_parts.len() > DETAIL_LINES {
                lines.push(format("shell.signature.report.more", &[("count", &(scope.uncovered_parts.len() - DETAIL_LINES))]));
            }
        }
        if !scope.content_type_changes.is_empty() {
            lines.push(format("shell.signature.report.content-type-changed", &[("count", &scope.content_type_changes.len())]));
        }
        if !scope.unlisted_relationships.is_empty() {
            lines.push(format("shell.signature.report.unlisted-relationships", &[("count", &scope.unlisted_relationships.len())]));
        }
    }
    lines
}

/// A reference's URI as the part it names (`/word/document.xml?ContentType=…` is `word/document.xml`).
fn reference_name(uri: &str) -> String {
    match uri.split('?').next() {
        Some(path) if !path.is_empty() => path.trim_start_matches('/').to_string(),
        _ => uri.to_string(),
    }
}

fn trust_word(trust: Option<Trust>) -> String {
    let Some(trust) = trust else { return text("shell.signature.trust.checking").to_string() };
    text(match trust {
        Trust::Trusted => "shell.signature.trust.trusted",
        Trust::RevocationUnknown => "shell.signature.trust.revocation-unknown",
        Trust::Expired => "shell.signature.trust.expired",
        Trust::PartialChain => "shell.signature.trust.partial-chain",
        Trust::UntrustedRoot => "shell.signature.trust.untrusted-root",
        Trust::Revoked => "shell.signature.trust.revoked",
        Trust::NotChecked => "shell.signature.trust.not-checked",
        Trust::Failed => "shell.signature.trust.failed",
    })
    .to_string()
}

fn check_word(check: &Check) -> String {
    match check {
        Check::Match => text("shell.signature.check.match").to_string(),
        Check::Mismatch => text("shell.signature.check.mismatch").to_string(),
        Check::PartMissing => text("shell.signature.check.part-missing").to_string(),
        Check::Unsupported(what) => format("shell.signature.check.unsupported", &[("what", what)]),
        Check::Uninspectable(reason) => format(
            "shell.signature.check.uninspectable",
            &[(
                "reason",
                &match reason {
                    Reason::External => text("shell.signature.reason.external"),
                    Reason::NoKey => text("shell.signature.reason.no-key"),
                    Reason::BadKey => text("shell.signature.reason.bad-key"),
                    Reason::TargetMissing => text("shell.signature.reason.target-missing"),
                    Reason::NotXml => text("shell.signature.reason.not-xml"),
                    Reason::BadToken => text("shell.signature.reason.bad-token"),
                },
            )],
        ),
    }
}

/// Format an RFC 3339 UTC string (`"2026-12-18T09:37:13Z"`) for display (`"2026-12-18 09:37:13 UTC"`).
fn format_utc_display(rfc3339: &str) -> String {
    if let Some(stripped) = rfc3339.strip_suffix('Z') {
        format!("{} UTC", stripped.replacen('T', " ", 1))
    } else {
        rfc3339.to_string()
    }
}

fn timestamp_state_word(ts: &TimestampReport) -> String {
    match ts.status {
        Status::Consistent => text("shell.signature.check.match").to_string(),
        Status::Mismatch => text("shell.signature.check.mismatch").to_string(),
        Status::Malformed => text("shell.signature.timestamp.malformed").to_string(),
        Status::Unsupported => {
            let which = if matches!(ts.imprint, Check::Unsupported(_)) { &ts.imprint } else { &ts.tsa_signature };
            check_word(which)
        }
        Status::Uninspectable => {
            let which = if matches!(ts.imprint, Check::Uninspectable(_)) { &ts.imprint } else { &ts.tsa_signature };
            check_word(which)
        }
    }
}

fn malformed_word(why: &Malformed) -> String {
    text(match why {
        Malformed::Relationships => "shell.signature.malformed.relationships",
        Malformed::OriginMissing => "shell.signature.malformed.origin-missing",
        Malformed::OriginPartMissing => "shell.signature.malformed.origin-part-missing",
        Malformed::SignaturePartMissing => "shell.signature.malformed.signature-part-missing",
        Malformed::Unreadable => "shell.signature.malformed.unreadable",
        Malformed::Xml => "shell.signature.malformed.xml",
        Malformed::NotSignature => "shell.signature.malformed.not-signature",
        Malformed::NoSignedInfo => "shell.signature.malformed.no-signed-info",
        Malformed::NoSignatureValue => "shell.signature.malformed.no-signature-value",
        Malformed::NoReference => "shell.signature.malformed.no-reference",
        Malformed::BadReference => "shell.signature.malformed.bad-reference",
        Malformed::BadBase64 => "shell.signature.malformed.bad-base64",
    })
    .to_string()
}
