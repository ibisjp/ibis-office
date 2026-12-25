// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/235)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GPUI PDF viewer state and rendering bridge over [`ibis_pdf`].

use std::sync::{Arc, Mutex};

use gpui_kit::{App, Bounds, Pixels, Point, Window, px, size};
use ibis_ofd::OfdContainer;
use ibis_xps::XpsContainer;
use ibis_pdf::scene::{PageInfo, PageScene, collect_pages};
use ibis_pdf::signature::{SignatureRecord, inspect_signatures};
use ibis_pdf::{PdfContainer, Result};

pub mod cache;
pub mod cjk_fallback;
mod entry;
pub mod editor;
pub mod redaction_dialog;
pub mod render;
pub mod markdown;
pub mod svg;
pub mod text;
pub use editor::PdfDocument;
/// How a page's text is laid out by the Markdown and text exports (`--text-layout`).
pub use ibis_pdf;
pub use ibis_pdf::text_layout::TextLayout;

/// The message (an i18n key) of an interpreter that panicked on a page.
const PAGE_PANIC: &str = "pdf.error.page-panic";

/// `f`, with a panic in it turned into an error (the page is not shown; the viewer goes on). Not in the browser: there a panic ends the program (no unwinding).
fn isolated<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    #[cfg(not(target_family = "wasm"))]
    {
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
            Ok(result) => result,
            Err(_) => Err(ibis_pdf::Error::new(PAGE_PANIC)),
        }
    }
    #[cfg(target_family = "wasm")]
    {
        f()
    }
}

enum ViewerSource {
    Empty,
    Pdf(Arc<Mutex<PdfContainer>>),
    Ofd(Arc<OfdContainer>),
    Xps(Arc<XpsContainer>),
    Xdw(Arc<ibis_xdw::XdwContainer>),
    Vsdx(Arc<ibis_vsdx::VsdxContainer>),
}

/// A character of the document: the page and its place in the page's text (the order the text is in the file).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pos {
    pub page: usize,
    pub index: usize,
}

/// The text picked with the pointer: from where the press was to where the pointer is (either may come first).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub anchor: Pos,
    pub focus: Pos,
}

impl Selection {
    pub fn ordered(self) -> (Pos, Pos) {
        (self.anchor.min(self.focus), self.anchor.max(self.focus))
    }
}

/// A place the search found: the page and the characters `[start, end)` of its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FindMatch {
    pub page: usize,
    pub start: usize,
    pub end: usize,
}

/// Viewer state for an open PDF or OFD document (lazy page scene & GPU image cache).
pub struct PdfViewerState {
    source: ViewerSource,
    pub pages: Vec<PageInfo>,
    pub signatures: Vec<SignatureRecord>,
    ofd_signature_status: Option<String>,
    /// The scenes of the pages and the pictures of their images, under one limit of bytes (`cache`).
    cache: cache::FixedLayoutCache,
    pub zoom: f32,
    pub current_page: usize,
    /// The text picked, if any (it is looked at and copied; the file is not changed).
    pub selection: Option<Selection>,
    /// The places the last search found, and the one shown.
    pub find_matches: Vec<FindMatch>,
    pub find_current: Option<usize>,
    /// The text the places were looked for by.
    pub find_query: String,
    /// Whether some page has text (a picked, copied, searched document): found by reading the pages once, and remembered (`has_text`).
    text_found: Option<bool>,
}

impl PdfViewerState {
    /// Empty viewer state used as a non-panicking placeholder while loading.
    pub fn empty() -> Self {
        Self {
            source: ViewerSource::Empty,
            pages: Vec::new(),
            signatures: Vec::new(),
            ofd_signature_status: None,
            cache: cache::FixedLayoutCache::new(cache::default_limit()),
            zoom: 1.0,
            current_page: 0,
            selection: None,
            find_matches: Vec::new(),
            find_current: None,
            find_query: String::new(),
            text_found: None,
        }
    }

    /// Open a PDF or OFD container, resolving page metadata and signature counts
    /// without eagerly interpreting page content streams.
    pub fn open(bytes: impl Into<Arc<[u8]>>) -> Result<Self> {
        let raw: Arc<[u8]> = bytes.into();
        if ibis_xdw::is_xdw(&raw) {
            let xdw = ibis_xdw::XdwContainer::from_bytes(raw.clone()).map_err(|e| ibis_pdf::Error::new(ibis_office_shell::i18n::text(e.message()).to_string()))?;
            return Ok(Self {
                pages: xdw.page_infos(),
                source: ViewerSource::Xdw(Arc::new(xdw)),
                ..Self::empty()
            });
        }
        if ibis_vsdx::is_vsdx(&raw) {
            let visio = ibis_vsdx::VsdxContainer::from_bytes(raw)?;
            return Ok(Self {
                pages: visio.page_infos(),
                source: ViewerSource::Vsdx(Arc::new(visio)),
                ..Self::empty()
            });
        }
        if ibis_ofd::is_ofd(&raw) {
            let ofd = OfdContainer::from_bytes(raw).map_err(|e| ibis_pdf::Error::new(e.to_string()))?;
            let pages = ofd.page_infos();
            let ofd_signature_status = ofd.signature_summary().map(|(n, outcome)| signature_text(n, Some(outcome)));
            return Ok(Self {
                source: ViewerSource::Ofd(Arc::new(ofd)),
                pages,
                signatures: Vec::new(),
                ofd_signature_status,
                cache: cache::FixedLayoutCache::new(cache::default_limit()),
                zoom: 1.0,
                current_page: 0,
                selection: None,
                find_matches: Vec::new(),
                find_current: None,
            find_query: String::new(),
            text_found: None,
            });
        }
        if ibis_xps::is_xps(&raw) {
            let xps = XpsContainer::from_bytes(raw).map_err(|e| ibis_pdf::Error::new(e.to_string()))?;
            let pages = xps.page_infos();
            let sigs = xps.signature_count();
            let ofd_signature_status = (sigs > 0).then(|| signature_text(sigs, None));
            return Ok(Self {
                source: ViewerSource::Xps(Arc::new(xps)),
                pages,
                signatures: Vec::new(),
                ofd_signature_status,
                cache: cache::FixedLayoutCache::new(cache::default_limit()),
                zoom: 1.0,
                current_page: 0,
                selection: None,
                find_matches: Vec::new(),
                find_current: None,
            find_query: String::new(),
            text_found: None,
            });
        }
        let mut container = PdfContainer::from_bytes(raw)?;
        let pages = collect_pages(&mut container)?;
        let signatures = inspect_signatures(&mut container)?;
        Ok(Self {
            source: ViewerSource::Pdf(Arc::new(Mutex::new(container))),
            pages,
            signatures,
            ofd_signature_status: None,
            cache: cache::FixedLayoutCache::new(cache::default_limit()),
            zoom: 1.0,
            current_page: 0,
            selection: None,
            find_matches: Vec::new(),
            find_current: None,
            find_query: String::new(),
            text_found: None,
        })
    }

    pub fn is_xdw(&self) -> bool {
        matches!(self.source, ViewerSource::Xdw(_))
    }

    pub fn is_vsdx(&self) -> bool {
        matches!(self.source, ViewerSource::Vsdx(_))
    }

    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// Whether any page has a character that can be picked: the pages are read in order until one is found, and the answer is remembered (a
    /// scanned document of images has none: its Select all and Find stay grey).
    pub fn has_text(&mut self) -> bool {
        if let Some(found) = self.text_found {
            return found;
        }
        let found = (0..self.pages.len()).any(|page| !self.text_index(page).text_index.chars.is_empty());
        self.text_found = Some(found);
        found
    }

    /// The report of the signatures, in the words and the shape of the document screens' (`shell/signature.rs`): one block to a signature, then what was and was not looked at.
    /// A PDF's are compared by structure (the byte range against the revisions), an OFD's by SM3 digests and the SM2 value, an XPS's only counted.
    pub fn signature_report_text(&self) -> Option<String> {
        use ibis_office_shell::i18n::{format, text};
        let mut lines: Vec<String> = Vec::new();
        match &self.source {
            ViewerSource::Pdf(_) if !self.signatures.is_empty() => {
                for (i, record) in self.signatures.iter().enumerate() {
                    let result = match &record.status {
                        ibis_pdf::signature::ByteRangeStatus::CoversWholeFile => text("shell.signature.result.pdf-whole").to_string(),
                        ibis_pdf::signature::ByteRangeStatus::CoversRevisionWithSubsequentUpdates { revision, changed_objects } => {
                            ibis_office_shell::i18n::plural("shell.signature.result.pdf-later", Some(changed_objects.len() as u64), &[("revision", revision), ("count", &changed_objects.len())])
                        }
                        ibis_pdf::signature::ByteRangeStatus::InvalidOrUnaligned => text("shell.signature.result.pdf-invalid").to_string(),
                    };
                    lines.push(format("shell.signature.report.head", &[("n", &(i + 1)), ("part", &record.field_name), ("result", &result)]));
                    if let Some(name) = &record.signer_name {
                        lines.push(format("shell.signature.report.pdf-signer", &[("name", name)]));
                    }
                    if let Some(reason) = &record.reason {
                        lines.push(format("shell.signature.report.pdf-reason", &[("reason", reason)]));
                    }
                    if let Some(filter) = &record.sub_filter {
                        let name = match filter {
                            ibis_pdf::signature::SubFilter::AdbePkcs7Detached => "adbe.pkcs7.detached".to_string(),
                            ibis_pdf::signature::SubFilter::AdbePkcs7Sha1 => "adbe.pkcs7.sha1".to_string(),
                            ibis_pdf::signature::SubFilter::EtsiCadesDetached => "ETSI.CAdES.detached".to_string(),
                            ibis_pdf::signature::SubFilter::EtsiRfc3161 => "ETSI.RFC3161".to_string(),
                            ibis_pdf::signature::SubFilter::Other(other) => other.clone(),
                        };
                        lines.push(format("shell.signature.report.pdf-format", &[("name", &name)]));
                    }
                }
                lines.push(String::new());
                lines.push(text("shell.signature.report.pdf-notice").to_string());
            }
            ViewerSource::Ofd(ofd) if !ofd.signature_verifications().is_empty() => {
                use ibis_ofd::OfdSignatureCryptoResult as Crypto;
                for (i, v) in ofd.signature_verifications().iter().enumerate() {
                    let result = if !v.all_references_ok() || v.crypto == Crypto::Invalid {
                        text("shell.signature.result.mismatch")
                    } else if v.crypto == Crypto::Valid {
                        text("shell.signature.result.consistent")
                    } else {
                        text("shell.signature.result.uninspectable")
                    };
                    lines.push(format("shell.signature.report.head", &[("n", &(i + 1)), ("part", &v.id), ("result", &result)]));
                    if let Some(signer) = &v.subject_cn {
                        lines.push(format("shell.signature.report.signer", &[("name", signer)]));
                    }
                    let value = match &v.crypto {
                        Crypto::Valid => text("shell.signature.check.match").to_string(),
                        Crypto::Invalid => text("shell.signature.check.mismatch").to_string(),
                        Crypto::NoPublicKey => format("shell.signature.check.uninspectable", &[("reason", &text("shell.signature.reason.no-key"))]),
                        Crypto::Malformed(_) => format("shell.signature.check.uninspectable", &[("reason", &text("shell.signature.reason.bad-key"))]),
                        Crypto::Unsupported(what) => format("shell.signature.check.unsupported", &[("what", what)]),
                    };
                    lines.push(format("shell.signature.report.value", &[("state", &value)]));
                    lines.push(format("shell.signature.report.digests", &[("matched", &v.references_ok), ("total", &v.references_total)]));
                    lines.push(format("shell.signature.report.ofd-algorithms", &[("sig", &v.sig_algorithm), ("check", &v.check_algorithm)]));
                }
                lines.push(String::new());
                lines.push(text("shell.signature.report.notice").to_string());
            }
            ViewerSource::Xps(xps) if xps.signature_count() > 0 => {
                lines.push(ibis_office_shell::i18n::plural("shell.signature.report.xps-count", Some(xps.signature_count() as u64), &[("count", &xps.signature_count())]));
                lines.push(String::new());
                lines.push(text("shell.signature.report.notice").to_string());
            }
            _ => return None,
        }
        Some(lines.join("\n"))
    }

    pub fn signature_status_text(&self) -> Option<String> {
        if let Some(status) = &self.ofd_signature_status {
            return Some(status.clone());
        }
        if self.signatures.is_empty() {
            None
        } else {
            Some(signature_text(self.signatures.len(), None))
        }
    }

    /// A frame begins: what it asks of the cache (pages, pictures) is not given up before `end_frame` (`cache`).
    pub fn begin_frame(&mut self) {
        self.cache.begin_frame();
    }

    /// The frame is painted: what the cache holds over its limit and the frame did not use is dropped.
    pub fn end_frame(&mut self, window: &mut Window, cx: &mut App) {
        self.cache.end_frame();
        render::release_dropped(&mut self.cache, window, cx);
    }

    /// Takes every picture of this document out of the window's sprite atlas (the document is closed or another is opened in the window).
    pub fn release_pictures(&mut self, window: &mut Window, cx: &mut App) {
        self.cache.clear();
        render::release_dropped(&mut self.cache, window, cx);
    }

    /// What the cache holds and has done (the tests and the benchmarks read it).
    pub fn cache_stats(&self) -> cache::CacheStats {
        self.cache.stats()
    }

    /// Lets the limit of the cache be another (a setting, a warning of the system about the memory); it takes effect at once.
    pub fn set_cache_limit(&mut self, bytes: usize) {
        self.cache.set_limit(bytes);
    }

    /// The limit exactly as given, with no floor (the benchmark of the limit tries one a page does not fit).
    pub fn set_cache_limit_exact(&mut self, bytes: usize) {
        self.cache.set_limit_exact(bytes);
    }

    /// A writing out (print, PDF, picture: `--export`) uses every picture of the page at its own quality and leaves none grey: the limit of the cache is taken off for
    /// it (#323 E07). The pictures are still dropped and handed back between pages.
    pub fn unlimit_cache(&mut self) {
        self.cache.set_limit_exact(usize::MAX / 4);
        self.cache.set_release_pixels(true);
    }

    /// How many pages' scenes are kept (the others are made again when they are asked for).
    pub fn set_scene_limit(&mut self, pages: usize) {
        self.cache.set_scene_limit(pages);
    }

    /// Lazily interpret and cache `page_index`.
    pub fn page_scene(&mut self, page_index: usize) -> Result<Arc<PageScene>> {
        if let Some(scene) = self.cache.scene(page_index) {
            return Ok(scene);
        }
        let scene = match &self.source {
            ViewerSource::Empty => return Err(ibis_pdf::Error::new("empty pdf viewer")),
            ViewerSource::Pdf(container) => {
                // A page that makes the interpreter panic is the one page that cannot be shown; a lock a panic poisoned is still the container (the pages
                // after it are read as before).
                let mut guard = container.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                self.isolated_scene(isolated(|| entry::page_scene(&mut guard, page_index)), page_index)?
            }
            ViewerSource::Ofd(ofd) => self.isolated_scene(isolated(|| ofd.interpret_page_scene(page_index).map_err(|e| ibis_pdf::Error::new(e.to_string()))), page_index)?,
            ViewerSource::Vsdx(visio) => {
                self.scene_or_error(visio.interpret_page_scene(page_index), page_index, "vsdx.page-error")?
            }
            ViewerSource::Xdw(xdw) => {
                self.scene_or_error(xdw.interpret_page_scene(page_index), page_index, "xdw.page-error")?
            }
            ViewerSource::Xps(xps) => self.isolated_scene(isolated(|| xps.interpret_page_scene(page_index).map_err(|e| ibis_pdf::Error::new(e.to_string()))), page_index)?,
        };
        // Every format keeps its scenes under the one limit of bytes (what no frame uses and is over it is dropped, the least recently used first).
        Ok(self.cache.insert_scene(page_index, scene))
    }

    /// The scene a page gave, an error as it was, and a panic of the interpreter as a page that says it cannot be shown (the other pages are as they were).
    fn isolated_scene(&self, scene: Result<PageScene>, page_index: usize) -> Result<Arc<PageScene>> {
        match scene {
            Err(error) if error.message() == PAGE_PANIC => self.scene_or_error(Err(error), page_index, "pdf.page-error"),
            other => other.map(Arc::new),
        }
    }

    /// The page's scene, or a page that says why it cannot be shown.
    fn scene_or_error(&self, scene: Result<PageScene>, page_index: usize, error_key: &str) -> Result<Arc<PageScene>> {
        let error = match scene {
            Ok(scene) => return Ok(Arc::new(scene)),
            Err(error) => error,
        };
        let Some(info) = self.pages.get(page_index).cloned() else {
            return Err(error);
        };
        let title = ibis_office_shell::i18n::text(error_key).to_string();
        // A DocuWorks error is the key of its message (`ibis_xdw`); any other message is not a key and stays as it is.
        let display_list = [(title, 40.0), (ibis_office_shell::i18n::text(error.message()).to_string(), 60.0)]
            .into_iter()
            .map(|(text, y)| ibis_pdf::DisplayCmd::DrawGlyphRun { text, origin: (24.0, y), font_size: 12.0, rgba: [80, 80, 80, 255] })
            .collect();
        Ok(Arc::new(PageScene { info, display_list, text_index: Default::default() }))
    }

    /// The page's text with the place of each character (empty when a page cannot be read).
    fn text_index(&mut self, page: usize) -> Arc<PageScene> {
        self.page_scene(page).unwrap_or_else(|_| {
            let info = self.pages.get(page).cloned().expect("a page of the document");
            Arc::new(PageScene { info, display_list: Vec::new(), text_index: Default::default() })
        })
    }

    /// The character at the point of a page (in page points), the nearest when none is under it.
    pub fn hit(&mut self, page: usize, x: f32, y: f32) -> Option<Pos> {
        if page >= self.pages.len() {
            return None;
        }
        let scene = self.text_index(page);
        scene.text_index.hit(x, y).map(|index| Pos { page, index })
    }

    /// The characters of the selection on `page`: the first and the last (both picked).
    pub fn selected_range(&mut self, page: usize) -> Option<(usize, usize)> {
        let (a, b) = self.selection?.ordered();
        if page < a.page || page > b.page {
            return None;
        }
        let len = self.text_index(page).text_index.chars.len();
        if len == 0 {
            return None;
        }
        let first = if page == a.page { a.index } else { 0 };
        let last = if page == b.page { b.index } else { len - 1 };
        Some((first.min(len - 1), last.min(len - 1)))
    }

    /// The text of the selection, a line break between lines and a blank line between pages.
    pub fn selected_text(&mut self) -> String {
        let Some(sel) = self.selection else { return String::new() };
        let (a, b) = sel.ordered();
        let mut parts = Vec::new();
        for page in a.page..=b.page.min(self.pages.len().saturating_sub(1)) {
            if let Some((first, last)) = self.selected_range(page) {
                parts.push(self.text_index(page).text_index.text_between(first, last));
            }
        }
        parts.join("\n\n")
    }

    /// Everything on the pages is picked.
    pub fn select_all(&mut self) {
        let (mut first, mut last) = (None, None);
        for page in 0..self.pages.len() {
            let n = self.text_index(page).text_index.chars.len();
            if n > 0 {
                first.get_or_insert(Pos { page, index: 0 });
                last = Some(Pos { page, index: n - 1 });
            }
        }
        self.selection = first.zip(last).map(|(anchor, focus)| Selection { anchor, focus });
    }

    /// Look for `query` on every page (without regard to case): the places are kept in the order of the pages. No place is the current one.
    pub fn run_find(&mut self, query: &str) {
        self.find_matches.clear();
        self.find_current = None;
        if query.is_empty() {
            return;
        }
        let vsdx = self.is_vsdx();
        for page in 0..self.pages.len() {
            let scene = self.text_index(page);
            let text = &scene.text_index;
            // Visio text wrapped over several lines is one label: a match may run across them.
            let found = if vsdx {
                text.find_with_continuation(query, false, |i| {
                    let previous = text.chars[i - 1].stream_op_index;
                    let current = text.chars[i].stream_op_index;
                    previous == current
                        || (previous + 1 == current
                            && matches!(
                                scene.display_list.get(current),
                                Some(ibis_pdf::DisplayCmd::DrawStyledGlyphRun { continues_text: true, .. })
                            ))
                })
            } else {
                text.find(query, false)
            };
            self.find_matches.extend(found.into_iter().map(|(start, end)| FindMatch { page, start, end }));
        }
    }

    /// The next (or the previous) place the search found, round the end; the index of it.
    pub fn step_find(&mut self, forward: bool) -> Option<usize> {
        let n = self.find_matches.len();
        if n == 0 {
            return None;
        }
        let next = match (self.find_current, forward) {
            (None, true) => 0,
            (None, false) => n - 1,
            (Some(i), true) => (i + 1) % n,
            (Some(i), false) => (i + n - 1) % n,
        };
        self.find_current = Some(next);
        Some(next)
    }

    /// The box of a character of a page, in page points.
    pub fn char_rect(&mut self, page: usize, index: usize) -> Option<ibis_pdf::PdfRect> {
        self.text_index(page).text_index.chars.get(index).map(|c| c.rect_pt)
    }

    /// Paint a single page at `origin` using `scale` (pixels per PDF point).
    pub fn paint_page(
        &mut self,
        page_index: usize,
        origin: Point<Pixels>,
        scale: f32,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<()> {
        let scene = self.page_scene(page_index)?;
        let bounds = Bounds::new(
            origin,
            size(
                px(scene.info.crop_box.width() * scale),
                px(scene.info.crop_box.height() * scale),
            ),
        );
        render::paint_page_scene(
            page_index,
            &scene,
            bounds,
            scale,
            &mut self.cache,
            window,
            cx,
        );
        Ok(())
    }
}

/// The status bar's words for `n` signatures (and for an OFD's, what they were found to be).
fn signature_text(n: usize, outcome: Option<ibis_ofd::SignatureOutcome>) -> String {
    use ibis_ofd::SignatureOutcome;
    use ibis_office_shell::i18n::format;
    let id = match outcome {
        None => "shell.pdf.signatures",
        Some(SignatureOutcome::Mismatch) => "shell.pdf.signatures-mismatch",
        Some(SignatureOutcome::Verified) => "shell.pdf.signatures-verified",
        Some(SignatureOutcome::DigestsMatch) => "shell.pdf.signatures-digests",
    };
    format(id, &[("count", &n)])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #254 J07: the messages of a DocuWorks error (the keys `ibis_xdw::ERROR_KEYS`) are in both languages, and the text of each is not the key.
    #[test]
    fn every_docuworks_error_is_in_both_languages() {
        for table in [include_str!("../../ibis-office-base/i18n/ja/shell.tsv"), include_str!("../../ibis-office-base/i18n/en/shell.tsv")] {
            for key in ibis_xdw::ERROR_KEYS {
                let line = table.lines().find(|l| l.split(char::from(9u8)).next() == Some(key));
                let text = line.and_then(|l| l.split(char::from(9u8)).nth(1)).unwrap_or_else(|| panic!("{key} is missing"));
                assert!(!text.trim().is_empty() && text != key, "{key} has no text");
            }
        }
    }

    /// A DocuWorks error shows in the language of the app: the message of the error is a key, `text` turns it into the text.
    #[test]
    fn a_docuworks_error_is_shown_as_text_not_as_a_key() {
        let bytes = vec![0x60, 0x0e, 0x82, 0x01, 10, 0, 0, 0, 0, 0, 0x83, 0x04, 0x01, 0x0d, 0x0a, 0x01];
        let error = PdfViewerState::open(bytes).err().expect("a header and nothing more is not a document");
        assert!(!error.message().starts_with("xdw.error."), "{}", error.message());
    }
    /// #254: a DocuWorks binder (.xbd) opens in the viewer with the pages of its documents one after the other, and every page draws (the samples are not in the repository: skipped where they are not).
    #[test]
    fn k254_a_binder_opens_with_the_pages_of_its_documents() {
        let root = std::env::var_os("IBIS_DOCUWORKS_DIR").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/docuworks"));
        for name in ["test_xbd_ver8.xbd", "test_xbd_ver9.xbd", "test_xbd_ver10.xbd"] {
            let Ok(bytes) = std::fs::read(root.join(name)) else { continue };
            let viewer = PdfViewerState::open(bytes).unwrap_or_else(|e| panic!("{name}: {}", e.message()));
            assert!(viewer.is_xdw(), "{name}");
            assert_eq!(viewer.pages.len(), 2, "{name}");
        }
    }

    use ibis_formats::ibis_ooxml::zip::{EntryMeta, Writer};

    /// #323 E05: a panic of the interpreter on a page is the one page that cannot be shown (a page that says so, in the language of the app), not the end of the
    /// program; an error stays an error; the container's lock a panic poisoned is still usable.
    #[test]
    fn a_page_that_makes_the_interpreter_panic_is_the_page_that_cannot_be_shown() {
        let panicked: Result<PageScene> = isolated(|| panic!("the interpreter fell over"));
        assert_eq!(panicked.as_ref().err().map(|e| e.message()), Some(PAGE_PANIC));
        let viewer = PdfViewerState::open(pdf_with_images(2, 4)).unwrap();
        let scene = viewer.isolated_scene(panicked, 1).expect("a page that says it cannot be shown");
        assert_eq!(scene.info.index, 1);
        assert!(scene.display_list.iter().any(|c| matches!(c, ibis_pdf::scene::DisplayCmd::DrawGlyphRun { text, .. } if !text.is_empty())));
        // An error that is not a panic stays an error.
        assert!(viewer.isolated_scene(Err(ibis_pdf::Error::new("not a page")), 0).is_err());
        // The pages go on after one: the next scene is made as usual.
        let mut viewer = PdfViewerState::open(pdf_with_images(2, 4)).unwrap();
        assert!(viewer.page_scene(0).is_ok() && viewer.page_scene(1).is_ok());
        for table in [include_str!("../../ibis-office-base/i18n/ja/shell.tsv"), include_str!("../../ibis-office-base/i18n/en/shell.tsv")] {
            for key in ["pdf.page-error", PAGE_PANIC] {
                assert!(table.lines().any(|l| l.split(char::from(9u8)).next() == Some(key)), "{key} is missing");
            }
        }
    }

    /// A PDF of `pages` pages, each with one grey image of `side` x `side` pixels (raw, 1 byte a pixel).
    fn pdf_with_images(pages: usize, side: usize) -> Vec<u8> {
        let mut objects: Vec<Vec<u8>> = vec![b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()];
        let kids: String = (0..pages).map(|i| format!("{} 0 R ", 3 + 3 * i)).collect();
        objects.push(format!("<< /Type /Pages /Count {pages} /Kids [{kids}] /MediaBox [0 0 200 200] >>").into_bytes());
        for i in 0..pages {
            let (content, image) = (4 + 3 * i, 5 + 3 * i);
            objects.push(format!("<< /Type /Page /Parent 2 0 R /Resources << /XObject << /Im0 {image} 0 R >> >> /Contents {content} 0 R >>").into_bytes());
            let body = "q 180 0 0 180 10 10 cm /Im0 Do Q";
            objects.push(format!("<< /Length {} >>
stream
{body}
endstream", body.len()).into_bytes());
            let mut img = format!("<< /Type /XObject /Subtype /Image /Width {side} /Height {side} /ColorSpace /DeviceGray /BitsPerComponent 8 /Length {} >>
stream
", side * side).into_bytes();
            img.extend(std::iter::repeat_n(128u8, side * side));
            img.extend(b"
endstream");
            objects.push(img);
        }
        let mut out = b"%PDF-1.7
".to_vec();
        let mut offsets = Vec::new();
        for (i, body) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend(format!("{} 0 obj
", i + 1).as_bytes());
            out.extend(body);
            out.extend(b"
endobj
");
        }
        let xref = out.len();
        out.extend(format!("xref
0 {}
0000000000 65535 f 
", objects.len() + 1).as_bytes());
        for off in offsets {
            out.extend(format!("{off:010} 00000 n 
").as_bytes());
        }
        out.extend(format!("trailer
<< /Size {} /Root 1 0 R >>
startxref
{xref}
%%EOF", objects.len() + 1).as_bytes());
        out
    }

    /// #323 B01: a PDF scrolled through page after page keeps no more than the limit (it kept every page's scene and pictures: 40 pages of 2 MB of pixels was
    /// 80 MB, and 200 pages of a scan, gigabytes).
    #[test]
    fn scrolling_through_a_pdf_of_big_images_stays_within_the_limit() {
        let mut viewer = PdfViewerState::open(pdf_with_images(40, 700)).unwrap();
        // A page's scene holds 700 x 700 x 4 = 1.96 MB of pixels; the pages kept are bounded by their number (the scenes are not counted in bytes).
        viewer.set_scene_limit(3);
        for page in 0..viewer.pages.len() {
            viewer.begin_frame();
            viewer.page_scene(page).unwrap();
            viewer.cache.end_frame();
            let stats = viewer.cache_stats();
            assert!(stats.scenes <= 4, "page {page}: {} scenes kept", stats.scenes);
        }
        let stats = viewer.cache_stats();
        assert!(stats.scenes <= 3 && stats.evictions >= 30, "{stats:?}");
        // The page shown stays while it is shown, and a page far back is made again (the same).
        viewer.begin_frame();
        let again = viewer.page_scene(0).unwrap();
        viewer.cache.end_frame();
        assert_eq!(again.info.index, 0);
    }

    /// #323 B02: the same for an XPS (it had no bound either): its pages are dropped under a small limit.
    #[test]
    fn scrolling_through_an_xps_drops_the_pages_under_the_limit() {
        let mut w = Writer::new();
        let meta = EntryMeta::default();
        let pages = 30;
        let refs: String = (1..=pages).map(|i| format!(r#"<PageContent Source="Pages/{i}.fpage"/>"#)).collect();
        w.add("FixedDocSeq.fdseq", meta, br#"<?xml version="1.0" encoding="utf-8"?><FixedDocumentSequence xmlns="http://schemas.microsoft.com/xps/2005/06"><DocumentReference Source="Documents/1/FixedDoc.fdoc"/></FixedDocumentSequence>"#).unwrap();
        w.add("Documents/1/FixedDoc.fdoc", meta, format!(r#"<?xml version="1.0" encoding="utf-8"?><FixedDocument xmlns="http://schemas.microsoft.com/xps/2005/06">{refs}</FixedDocument>"#).as_bytes()).unwrap();
        for i in 1..=pages {
            w.add(&format!("Documents/1/Pages/{i}.fpage"), meta, r##"<?xml version="1.0" encoding="utf-8"?><FixedPage Width="793.7" Height="1122.5" xmlns="http://schemas.microsoft.com/xps/2005/06"><Glyphs OriginX="50" OriginY="80" FontRenderingEmSize="16" Fill="#FF112233" UnicodeString="XPS test"/></FixedPage>"##.as_bytes()).unwrap();
        }
        let mut viewer = PdfViewerState::open(w.finish().unwrap()).unwrap();
        assert_eq!(viewer.pages.len(), pages);
        viewer.set_scene_limit(4);
        for page in 0..pages {
            viewer.begin_frame();
            viewer.page_scene(page).unwrap();
            viewer.cache.end_frame();
        }
        let stats = viewer.cache_stats();
        assert!(stats.scenes <= 4 && stats.evictions >= pages - 4, "{stats:?}");
    }

    /// The characters of a run of an XPS each have a box of their own along it (a drag picks the ones it passes).
    #[test]
    fn the_characters_of_an_xps_run_are_apart() {
        let mut w = Writer::new();
        let meta = EntryMeta::default();
        w.add("FixedDocSeq.fdseq", meta, br#"<?xml version="1.0" encoding="utf-8"?><FixedDocumentSequence xmlns="http://schemas.microsoft.com/xps/2005/06"><DocumentReference Source="Documents/1/FixedDoc.fdoc"/></FixedDocumentSequence>"#).unwrap();
        w.add("Documents/1/FixedDoc.fdoc", meta, br#"<?xml version="1.0" encoding="utf-8"?><FixedDocument xmlns="http://schemas.microsoft.com/xps/2005/06"><PageContent Source="Pages/1.fpage"/></FixedDocument>"#).unwrap();
        w.add("Documents/1/Pages/1.fpage", meta, r##"<?xml version="1.0" encoding="utf-8"?><FixedPage Width="793.7" Height="1122.5" xmlns="http://schemas.microsoft.com/xps/2005/06"><Glyphs OriginX="50" OriginY="80" FontRenderingEmSize="16" Fill="#FF112233" UnicodeString="XPSテスト"/></FixedPage>"##.as_bytes()).unwrap();
        let mut viewer = PdfViewerState::open(w.finish().unwrap()).unwrap();
        let xs: Vec<f32> = (0..6).filter_map(|i| viewer.char_rect(0, i)).map(|r| r.x0).collect();
        assert_eq!(xs.len(), 6);
        assert!(xs.windows(2).all(|p| p[1] > p[0]), "{xs:?}");
    }
}
