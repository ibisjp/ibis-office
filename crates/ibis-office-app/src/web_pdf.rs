// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The browser version's vector PDF (K0037): the same export as the desktop's `--export pdf` (`export::render`), on the browser's text
//! system, in a headless window that only records what is painted (no renderer, no GPU), and the record written by `pdf_vector`
//! (krilla) as on the desktop.
//!
//! Android makes its PDF in the app the same way (`make_in_app`, K0305 A13): every font it draws with is one its text system has.
//!
//! Fonts: text in a font the text system holds (IBM Plex, Carlito, what セットアップ downloaded) is embedded from the file it has.
//! Text the browser drew itself (its Canvas, for a family the text system does not hold: 游ゴシック, メイリオ, ヒラギノ…) has no file, so the
//! PDF gets one before it is written (`web_pdf_fonts`): the viewer's own font file, which Chrome's `queryLocalFonts` gives (the user
//! allows it once), else a font the text system holds that has the character.

use ibis_office_shell::format::PdfJob;
#[cfg(target_family = "wasm")]
use ibis_office_shell::web_pdf::{PdfFuture, WebPdf};

use crate::export::{Format, finish_pdf, render};

/// The PDF of `job` (the file's bytes, the slides and the arguments the desktop's `--export` run takes) for the file called
/// `file_name`, made in the page. `extra_args` are the arguments of the file's format.
#[cfg(target_family = "wasm")]
pub(crate) fn make(job: PdfJob, file_name: String, extra_args: Vec<String>) -> PdfFuture {
    Box::pin(async move { make_now(job, file_name, extra_args).await })
}

/// The document of `job` and how its pages are to be drawn.
fn prepared(job: PdfJob, file_name: String, extra_args: Vec<String>) -> Result<(ibis_doc_model::Presentation, crate::export::Options), String> {
    let presentation = ibis_odf::read_for_locale(&job.bytes, crate::shell::i18n::language().code()).map_err(|e| e.to_string())?;
    let export_format = if crate::pdf_vector::PdfAPart::of_format(job.format).is_some() {
        job.format
    } else {
        "pdf"
    };
    let mut arguments: Vec<String> = vec!["--export".into(), export_format.into()];
    arguments.extend(job.cli_args(&extra_args));
    let args = crate::parse_args_from(arguments)?;
    let name = std::path::Path::new(&file_name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "document".into());
    let mut options = crate::export_options(&args, Format::Pdf, ".".into(), name, Some(file_name.clone()), &job.bytes)?;
    if let Some(part) = crate::pdf_vector::PdfAPart::of_format(export_format) {
        let source = (part == crate::pdf_vector::PdfAPart::A3b).then(|| (file_name, job.bytes.clone()));
        options.pdfa = Some(crate::pdf_vector::PdfA { part, source });
    }
    Ok((presentation, options))
}

#[cfg(target_family = "wasm")]
async fn make_now(job: PdfJob, file_name: String, extra_args: Vec<String>) -> Result<WebPdf, String> {
    let pictures_skipped = job.format == "pdf-image";
    let (presentation, options) = prepared(job, file_name, extra_args)?;
    let (made, missing_pictures) = render_with_its_pictures(presentation, &options).await?;
    let mut writer = made.writer.ok_or_else(|| crate::shell::i18n::text("_shell.could-not-create-the-pdf").to_string())?;
    crate::web_pdf_fonts::give_fonts(&mut writer).await;
    let finished = finish_pdf(writer)?;
    for warning in &finished.warnings {
        log::warn!("PDF: {warning}");
    }
    Ok(WebPdf {
        bytes: finished.bytes,
        missing_glyphs: finished.missing_glyphs,
        missing_pictures,
        // Pictures of the pages (colour, frame, handouts, notes, outline) need a renderer, which the browser has not: the pages as they are.
        pictures_skipped,
    })
}

/// How long a PDF waits for the pictures on their way, in all.
#[cfg(target_family = "wasm")]
const WAIT_MS: u64 = 30_000;

/// `render`, drawn again until every picture it asked for is there (an address fetched, a page border's picture, a character the browser sets in vertical text: K0304), and how many it
/// lacks at the end. The page's one thread draws, so what comes comes only between two drawings.
#[cfg(target_family = "wasm")]
async fn render_with_its_pictures(presentation: ibis_doc_model::Presentation, options: &crate::export::Options) -> Result<(crate::export::Rendered, usize), String> {
    let since = crate::clock::Instant::now();
    loop {
        let made = render(presentation.clone(), options)?;
        let (waiting, late) = (made.pictures.waiting, since.elapsed().as_millis() as u64 >= WAIT_MS);
        if waiting == 0 || late {
            let missing = waiting + made.pictures.lost;
            if let Some(warning) = crate::export::lost_pictures(missing) {
                log::warn!("PDF: {warning}");
            }
            return Ok((made, missing));
        }
        drop(made);
        loop {
            pause(20).await;
            let on_the_way = crate::render::web_image::pending() > 0 || crate::render::browser_raster::pending() || crate::docx::art_border::pending();
            if !on_the_way || since.elapsed().as_millis() as u64 >= WAIT_MS {
                break;
            }
        }
    }
}

/// Lets the page's other work run for `ms` milliseconds.
#[cfg(target_family = "wasm")]
async fn pause(ms: i32) {
    use wasm_bindgen::{JsCast as _, JsValue};
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        let timer = js_sys::Reflect::get(&js_sys::global(), &JsValue::from_str("setTimeout")).ok().and_then(|f| f.dyn_into::<js_sys::Function>().ok());
        match timer {
            Some(timer) => {
                let _ = timer.call2(&JsValue::NULL, &resolve, &JsValue::from_f64(f64::from(ms)));
            }
            None => {
                let _ = resolve.call0(&JsValue::NULL);
            }
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

/// As the browser's PDF, on a thread of its own: the caches of a drawing belong to its thread and go with it, and the layout needs the stack of a main thread. One at a time.
#[cfg(in_app_export)]
pub(crate) fn make_in_app(job: PdfJob, file_name: String, extra_args: Vec<String>) -> Result<Vec<u8>, String> {
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let started = crate::clock::Instant::now();
    let made = std::thread::Builder::new()
        .name("pdf-export".into())
        .stack_size(8 << 20)
        .spawn(move || {
            let (presentation, options) = prepared(job, file_name, extra_args)?;
            let made = render(presentation, &options)?;
            if let Some(warning) = crate::export::lost_pictures(made.pictures.waiting + made.pictures.lost) {
                log::warn!("PDF: {warning}");
            }
            finish_pdf(made.writer.ok_or_else(|| crate::shell::i18n::text("_shell.could-not-create-the-pdf").to_string())?)
        })
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| crate::shell::i18n::text("_shell.could-not-create-the-pdf").to_string())??;
    for warning in &made.warnings {
        log::warn!("PDF: {warning}");
    }
    log::info!("PDF made in the app: {} bytes in {} ms", made.bytes.len(), started.elapsed().as_millis());
    Ok(made.bytes)
}
