// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! ファイル > 書き出し > Web ページ（.html）: the shown slides as one HTML page (`ibis_formats::slides_html`, GitHub issue #208): a save
//! dialog on the desktop, a download of the browser in the Web version.

use gpui_kit::*;

use crate::shell::editor::BaseEditor;

/// The words the page writes itself, in the UI's language.
fn labels() -> ibis_formats::slides_html::Labels {
    use crate::shell::i18n::text;
    ibis_formats::slides_html::Labels {
        chart: text("pptx.html-label-chart").to_string(),
        diagram: text("pptx.html-label-diagram").to_string(),
        picture: text("pptx.html-label-picture").to_string(),
        object: text("pptx.html-label-object").to_string(),
        slide: text("pptx.html-label-slide").to_string(),
    }
}

/// The page for a presentation (the title is the file's name), or what to tell the user.
pub(crate) fn page_for(presentation: &ibis_doc_model::Presentation, title: &str, english: bool) -> Result<String, String> {
    use ibis_formats::slides_html::{SlidesHtmlError, slides_to_html};
    slides_to_html(presentation, title, if english { "en" } else { "ja" }, &labels()).map_err(|e| match e {
        SlidesHtmlError::NoSlides => crate::shell::i18n::text("pptx.html-no-slides").to_string(),
        SlidesHtmlError::TooLarge { .. } => crate::shell::i18n::text("pptx.html-too-large").to_string(),
    })
}

#[ibis_office_macros::editor_ext(ExportHtml)]
impl BaseEditor {
    /// ファイル > 書き出し > Web ページ（.html）.
    pub(crate) fn export_html(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_edit(window, cx);
        let (stem, _) = self.name_parts();
        let title = if stem.is_empty() { "Presentation".to_string() } else { stem.clone() };
        let english = crate::shell::i18n::language() != crate::shell::i18n::Language::Japanese;
        let page = page_for(self.presentation(), &title, english);
        // The browser makes the page itself, with the pictures (below): here it only asks whether there is a page.
        #[cfg(target_family = "wasm")]
        if let Err(message) = page {
            return self.report_written(Err(message), cx);
        }
        #[cfg(not(target_family = "wasm"))]
        let html = match page {
            Ok(html) => html,
            Err(message) => return self.report_written(Err(message), cx),
        };
        let name = format!("{title}.html");
        #[cfg(not(target_family = "wasm"))]
        {
            let directory = self.path.as_deref().and_then(|p| p.parent()).map(std::path::Path::to_path_buf).or_else(|| std::env::var_os("HOME").map(Into::into)).unwrap_or_else(|| ".".into());
            let picked = crate::shell::save::prompt_new_path(cx, &directory, Some(&name), &[]);
            cx.spawn_in(window, async move |this, cx| {
                let Ok(Ok(Some(path))) = picked.await else { return };
                // The page with its charts and SmartArt as pictures (`--export html`, #208); without the program, the page as it is made here (their places framed).
                let job = this.update(cx, |this, _| this.write_html_with_pictures(path.clone(), None)).ok().and_then(Result::ok);
                let result = match job {
                    Some(job) => cx.background_executor().spawn(async move { job() }).await.map(|written| crate::shell::i18n::format("pptx.html-exported", &[("path", &crate::shell::save::shown_path(&written))]).to_string()),
                    None => crate::shell::save::write_replacing(&path, html.as_bytes()).map(|()| crate::shell::i18n::format("pptx.html-exported", &[("path", &crate::shell::save::shown_path(&path))]).to_string()).map_err(|e| crate::shell::save::cannot_write(&path, &e)),
                }
                .map_err(|e| e.to_string());
                this.update(cx, |this, cx| this.report_written(result, cx)).ok();
            })
            .detach();
        }
        #[cfg(target_family = "wasm")]
        {
            // The charts and SmartArt come as pictures drawn in this window into textures (`shell::html_raster`, #208).
            let presentation = self.presentation().clone();
            let (title, lang) = (title.clone(), if english { "en" } else { "ja" });
            self.html_with_pictures(
                move |raster| ibis_formats::slides_html::slides_to_html_with(&presentation, &title, lang, &labels(), raster).unwrap_or_default(),
                move |this, html, window, cx| {
                    // A host that keeps the files takes the export in its file window; else it is downloaded.
                    if !this.browser_export(name.clone(), "text/html;charset=utf-8", html.into_bytes(), window, cx) {
                        this.report(Ok(crate::shell::i18n::format("pptx.html-exported", &[("path", &name)]).to_string()), cx);
                    }
                },
                window,
                cx,
            );
        }
    }

    /// ファイル > 書き出し > 配布資料（.docx）（GitHub #404 stage 2-D）.
    pub(crate) fn export_handout_docx(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_edit(window, cx);
        let (stem, _) = self.name_parts();
        let title = if stem.is_empty() { "Presentation".to_string() } else { stem };
        let name = format!("{title}.docx");
        #[cfg(not(target_family = "wasm"))]
        let base_dir = self.path.as_deref().and_then(|p| p.parent());
        #[cfg(target_family = "wasm")]
        let base_dir: Option<&std::path::Path> = None;
        let generated = ibis_formats::marp::handout::export_handout_docx(
            self.presentation(),
            &ibis_formats::marp::handout::HandoutOptions {
                base_dir,
                ..Default::default()
            },
        );
        let bytes = match generated {
            Ok(res) => res.docx_bytes,
            Err(err) => return self.report_written(Err(err.to_string()), cx),
        };
        #[cfg(not(target_family = "wasm"))]
        {
            let directory = self
                .path
                .as_deref()
                .and_then(|p| p.parent())
                .map(std::path::Path::to_path_buf)
                .or_else(|| std::env::var_os("HOME").map(Into::into))
                .unwrap_or_else(|| ".".into());
            let picked = crate::shell::save::prompt_new_path(cx, &directory, Some(&name), &[]);
            cx.spawn_in(window, async move |this, cx| {
                let Ok(Ok(Some(path))) = picked.await else { return };
                let result = crate::shell::save::write_replacing(&path, &bytes)
                    .map(|()| crate::shell::i18n::format("pptx.html-exported", &[("path", &crate::shell::save::shown_path(&path))]).to_string())
                    .map_err(|e| crate::shell::save::cannot_write(&path, &e));
                this.update(cx, |this, cx| this.report_written(result, cx)).ok();
            })
            .detach();
        }
        #[cfg(target_family = "wasm")]
        {
            const DOCX_MIME: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
            if !self.browser_export(name.clone(), DOCX_MIME, bytes, window, cx) {
                self.report(Ok(crate::shell::i18n::format("pptx.html-exported", &[("path", &name)]).to_string()), cx);
            }
        }
    }
}
