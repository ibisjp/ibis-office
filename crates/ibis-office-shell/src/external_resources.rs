// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Loading of external HTTP(S) image resources via the shared `eml_fetch` safety pipeline.
//!
//! Policy is strictly separated per resource (`ExternalResourceRef::auto_load`):
//! - `.eml` email files (`K0260`, `auto_load = false`): NEVER fetched automatically on open,
//!   preview, or export; only loaded when the user explicitly clicks the InfoBar "リソースを読み込む" button.
//! - Markdown `<img>` (`K0188 R5-6`, `auto_load = true`): automatically fetched via the exact same
//!   SSRF/size/redirect/MIME/pixel-limit guards without showing the email InfoBar, preserving explicit
//!   HTML `width`/`height` dimensions and falling back to `alt` text on error without dirtying the document
//!   or pushing an Undo entry.

use std::sync::Arc;

use gpui_kit::*;
use ibis_doc_model::{Block, Emu, EmuSize, FlowRunKind, Media, MediaId};
use ibis_formats::eml::image_emu_size;
use ibis_formats::eml_fetch::{FetchLimits, FetchedImage};
use ibis_formats::markdown::IMG_FALLBACK_COLOR;

use crate::editor::BaseEditor;

const MAX_BLOCK_DEPTH: usize = 64;

/// Result of attempting to fetch one external resource entry.
pub(crate) struct ExternalFetchOutcome {
    pub index: usize,
    pub placeholder_media: Option<MediaId>,
    pub result: Result<FetchedImage, String>,
}

/// Resolve final display size in EMU for a fetched external image, honoring explicit HTML `width` / `height`
/// attributes (with aspect-ratio preservation when only one side is specified; K0188 R5-6 / T11) and falling
/// back to the decoded image's natural 96 dpi EMU size when neither attribute was specified (K0260 `.eml`).
fn resolved_external_image_size(
    explicit_width: Option<Emu>,
    explicit_height: Option<Emu>,
    natural: EmuSize,
) -> EmuSize {
    match (explicit_width, explicit_height) {
        (Some(w), Some(h)) => EmuSize::new(w.max(1), h.max(1)),
        (Some(w), None) => {
            let h = ((w as f64) * (natural.height.max(1) as f64) / (natural.width.max(1) as f64))
                .round()
                .max(1.0) as i64;
            EmuSize::new(w.max(1), h)
        }
        (None, Some(h)) => {
            let w = ((h as f64) * (natural.width.max(1) as f64) / (natural.height.max(1) as f64))
                .round()
                .max(1.0) as i64;
            EmuSize::new(w, h.max(1))
        }
        (None, None) => natural,
    }
}

impl BaseEditor {
    /// Load all pending external resources referenced by the active document (triggered by the InfoBar button for `.eml`, K0260).
    pub fn load_external_resources(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.load_external_resources_filtered(false, window, cx);
    }

    /// Automatically load pending `auto_load` external resources (Markdown `<img src="https://...">`, K0188 R5-6).
    /// Manual-consent entries (`.eml`, `auto_load == false`) are NEVER touched by this method.
    pub fn load_auto_external_resources(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.load_external_resources_filtered(true, window, cx);
    }

    fn load_external_resources_filtered(&mut self, auto_only: bool, _window: &mut Window, cx: &mut Context<Self>) {
        let target_doc_id = self.document_id;
        if self.external_resource_loading.contains(&target_doc_id) {
            return;
        }
        let pending: Vec<(usize, String, Option<MediaId>)> = self
            .presentation()
            .external_resources
            .iter()
            .enumerate()
            .filter(|(_, r)| !r.loaded && (!auto_only || r.auto_load))
            .map(|(idx, r)| (idx, r.url.clone(), r.placeholder_media))
            .collect();
        if pending.is_empty() {
            return;
        }

        // Test/scenario override runs synchronously on the foreground thread so scenarios stay deterministic.
        if let Some(fetcher) = self.external_resource_fetcher.clone() {
            let mut outcomes = Vec::with_capacity(pending.len());
            let mut total_bytes = 0usize;
            let limits = FetchLimits::default();
            for (index, url, placeholder_media) in pending {
                if placeholder_media.is_none() {
                    continue;
                }
                let result = match ibis_formats::eml_fetch::validate_external_url(&url) {
                    Ok(_) => match fetcher(&url) {
                        Ok(img) => {
                            if total_bytes.saturating_add(img.bytes.len()) > limits.max_total_bytes {
                                Err("external resource total byte limit exceeded".into())
                            } else {
                                total_bytes = total_bytes.saturating_add(img.bytes.len());
                                Ok(img)
                            }
                        }
                        Err(e) => Err(e),
                    },
                    Err(e) => Err(e),
                };
                outcomes.push(ExternalFetchOutcome { index, placeholder_media, result });
            }
            self.apply_external_resource_outcomes(outcomes, auto_only, cx);
            return;
        }

        self.external_resource_loading.insert(target_doc_id);
        cx.notify();

        #[cfg(not(target_family = "wasm"))]
        {
            let image_entries: Vec<(usize, String, Option<MediaId>)> = pending.into_iter().filter(|(_, _, m)| m.is_some()).collect();
            let urls: Vec<String> = image_entries.iter().map(|(_, u, _)| u.clone()).collect();
            let bg = cx.background_executor().clone();
            cx.spawn(async move |this, cx| {
                let fetched = bg
                    .spawn(async move {
                        let transport = ibis_formats::eml_fetch::DesktopSafeTransport;
                        ibis_formats::eml_fetch::fetch_external_images_batch(&urls, FetchLimits::default(), &transport)
                    })
                    .await;
                let outcomes: Vec<ExternalFetchOutcome> = image_entries
                    .into_iter()
                    .zip(fetched)
                    .map(|((index, _, placeholder_media), result)| ExternalFetchOutcome { index, placeholder_media, result })
                    .collect();
                let _ = this.update(cx, |editor, cx| {
                    editor.external_resource_loading.remove(&target_doc_id);
                    editor.apply_external_resource_outcomes_for_doc(target_doc_id, outcomes, auto_only, cx);
                });
            })
            .detach();
        }

        #[cfg(target_family = "wasm")]
        {
            let image_entries: Vec<(usize, String, Option<MediaId>)> = pending.into_iter().filter(|(_, _, m)| m.is_some()).collect();
            cx.spawn(async move |this, cx| {
                let limits = FetchLimits::default();
                let mut total_bytes = 0usize;
                let mut outcomes = Vec::with_capacity(image_entries.len());
                for (index, url, placeholder_media) in image_entries {
                    let result = if total_bytes >= limits.max_total_bytes {
                        Err("external resource total byte limit exceeded".into())
                    } else {
                        match crate::web::fetch_external_image(&url, limits.max_single_bytes).await {
                            Ok(img) => {
                                if total_bytes.saturating_add(img.bytes.len()) > limits.max_total_bytes {
                                    Err("external resource total byte limit exceeded".into())
                                } else {
                                    total_bytes = total_bytes.saturating_add(img.bytes.len());
                                    Ok(img)
                                }
                            }
                            Err(e) => Err(e),
                        }
                    };
                    outcomes.push(ExternalFetchOutcome { index, placeholder_media, result });
                }
                let _ = this.update(cx, |editor, cx| {
                    editor.external_resource_loading.remove(&target_doc_id);
                    editor.apply_external_resource_outcomes_for_doc(target_doc_id, outcomes, auto_only, cx);
                });
            })
            .detach();
        }
    }

    fn apply_external_resource_outcomes_for_doc(&mut self, target_doc_id: u64, outcomes: Vec<ExternalFetchOutcome>, auto_only: bool, cx: &mut Context<Self>) {
        if let Some(tab_idx) = self.tabs.iter().position(|t| t.document_id == target_doc_id) {
            let prev = self.active_tab;
            self.active_tab = tab_idx;
            self.apply_external_resource_outcomes(outcomes, auto_only, cx);
            self.active_tab = prev;
            cx.notify();
        }
    }

    /// Swap fetched external images into the document in place without touching Undo or the dirty flag (K0260 D4-A / K0188 R5-6).
    pub(crate) fn apply_external_resource_outcomes(&mut self, outcomes: Vec<ExternalFetchOutcome>, auto_only: bool, cx: &mut Context<Self>) {
        let mut succeeded = 0usize;
        let mut failed = 0usize;
        let mut new_media_for_resources: Vec<(MediaId, ibis_doc_model::MediaFormat, Arc<[u8]>)> = Vec::new();
        let mut replacements: Vec<(MediaId, MediaId, EmuSize)> = Vec::new();
        let mut failed_fallbacks: Vec<(MediaId, String)> = Vec::new();

        {
            let pres = self.document.presentation_mut();
            let mut next_media_id = pres.media.iter().map(|m| m.id.0).max().unwrap_or(0);

            for outcome in outcomes {
                match outcome.result {
                    Ok(img) => {
                        succeeded += 1;
                        if let Some(old_id) = outcome.placeholder_media {
                            next_media_id = next_media_id.saturating_add(1);
                            let new_id = MediaId(next_media_id);
                            let natural = image_emu_size(&img.bytes);
                            let (explicit_w, explicit_h) = pres
                                .external_resources
                                .get(outcome.index)
                                .map(|e| (e.explicit_width, e.explicit_height))
                                .unwrap_or((None, None));
                            let new_size = resolved_external_image_size(explicit_w, explicit_h, natural);
                            let data: Arc<[u8]> = Arc::from(img.bytes);
                            pres.media.retain(|m| m.id != old_id);
                            pres.media.push(Media { id: new_id, format: img.format, data: data.clone() });
                            replacements.push((old_id, new_id, new_size));
                            new_media_for_resources.push((new_id, img.format, data));
                            if let Some(entry) = pres.external_resources.get_mut(outcome.index) {
                                entry.placeholder_media = Some(new_id);
                                entry.loaded = true;
                            }
                        } else if let Some(entry) = pres.external_resources.get_mut(outcome.index) {
                            entry.loaded = true;
                        }
                    }
                    Err(err) => {
                        failed += 1;
                        log::warn!("external resource fetch failed (index {}): {err}", outcome.index);
                        if let Some(entry) = pres.external_resources.get_mut(outcome.index) {
                            // Dismiss the pending state for this attempt so the bar / auto-loader does not loop forever
                            // on unreachable or CORS-blocked hosts.
                            entry.loaded = true;
                            if entry.auto_load
                                && let Some(old_id) = outcome.placeholder_media
                            {
                                let alt = entry.alt.clone();
                                entry.placeholder_media = None;
                                pres.media.retain(|m| m.id != old_id);
                                failed_fallbacks.push((old_id, alt));
                            }
                        }
                    }
                }
            }

            // Mark any remaining non-image external links (CSS/stylesheet) as acknowledged when triggered manually.
            if !auto_only {
                for entry in &mut pres.external_resources {
                    if entry.placeholder_media.is_none() {
                        entry.loaded = true;
                    }
                }
            }

            if !replacements.is_empty() || !failed_fallbacks.is_empty() {
                if let Some(flow) = pres.flow.as_mut() {
                    // `Arc::make_mut` changes the Arc pointer so DOCX pagination cache invalidates automatically.
                    let flow_doc = Arc::make_mut(flow);
                    replace_pictures_in_blocks(&mut flow_doc.body, &replacements, &failed_fallbacks, 0);
                }
            }
        }

        for (media_id, format, data) in new_media_for_resources {
            self.resources.add_shared_picture(media_id, format, &data);
        }

        if !auto_only {
            self.status = Some(if failed == 0 {
                crate::i18n::text("shell.infobar.external-resources.loaded")
            } else if succeeded > 0 {
                crate::i18n::text("shell.infobar.external-resources.partial-failed")
            } else {
                crate::i18n::text("shell.infobar.external-resources.failed")
            });
        }
        cx.notify();
    }
}

fn replace_pictures_in_blocks(
    blocks: &mut [Block],
    replacements: &[(MediaId, MediaId, EmuSize)],
    failed_fallbacks: &[(MediaId, String)],
    depth: usize,
) {
    if depth >= MAX_BLOCK_DEPTH {
        return;
    }
    for block in blocks {
        match block {
            Block::Paragraph(p) => {
                for run in &mut p.runs {
                    if let FlowRunKind::Picture { media, size, .. } = &mut run.kind {
                        if let Some(&(_, new_id, new_size)) = replacements.iter().find(|(old_id, _, _)| *old_id == *media) {
                            *media = new_id;
                            *size = new_size;
                        } else if let Some((_, alt)) = failed_fallbacks.iter().find(|(old_id, _)| *old_id == *media) {
                            run.kind = FlowRunKind::Text(alt.clone());
                            run.format.color = Some(IMG_FALLBACK_COLOR);
                            run.style.color = IMG_FALLBACK_COLOR;
                        }
                    }
                }
            }
            Block::Table(t) => {
                for row in &mut t.rows {
                    for cell in &mut row.cells {
                        replace_pictures_in_blocks(&mut cell.blocks, replacements, failed_fallbacks, depth + 1);
                    }
                }
            }
        }
    }
}
