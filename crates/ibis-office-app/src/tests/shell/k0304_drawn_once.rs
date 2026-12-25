// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0304: an export draws each page once, so a picture that comes late is waited for, and one that cannot be had is counted in the result (`drawn_once`). The files are
//! `test/fixtures/drawn-once/` (its `make.py`). What only the browser makes or fetches meanwhile: `scripts/test-web-k0295.mjs --only T44`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::render::drawn_once::Outcome;
use crate::render::web_image;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0304_an_export_waits_for_the_pictures_of_addresses", addresses),
        ("shell::k0304_an_export_counts_the_pictures_it_lacks", lost),
        ("shell::k0304_an_export_with_every_picture_lacks_none", whole),
    ]
}

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/drawn-once")
}

fn file(name: &str) -> Vec<u8> {
    std::fs::read(folder().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The PDF of `bytes`, and what its pictures came to.
fn pdf(name: &str, bytes: &[u8]) -> (Vec<u8>, Outcome) {
    let args = crate::parse_args_from(["--export".to_string(), "pdf".to_string(), name.to_string()]).expect("the arguments");
    let options = crate::export_options(&args, crate::export::Format::Pdf, ".".into(), "made".into(), Some(name.to_string()), bytes).expect("the options");
    let made = crate::export::render(ibis_formats::read(bytes).expect("it opens"), &options).expect("drawn");
    (crate::export::finish_pdf(made.writer.expect("a vector PDF")).expect("written").bytes, made.pictures)
}

fn pictures_in(pdf: &[u8]) -> usize {
    let text: String = pdf.iter().map(|b| char::from(*b)).collect();
    text.split("/Subtype").skip(1).filter(|t| t.trim_start().starts_with("/Image")).count()
}

fn addresses() {
    web_image::set_fetcher(Some(Arc::new(|url: &str| {
        std::thread::sleep(std::time::Duration::from_millis(300));
        Ok(file(url.rsplit('/').next().unwrap_or_default()))
    })));
    let (made, pictures) = pdf("image-function.xlsx", &file("image-function.xlsx"));
    assert_eq!(pictures, Outcome::default());
    assert_eq!(pictures_in(&made), 2, "both pictures of IMAGE are in the PDF");
    // One address that does not answer: the other is there, and the lack is counted.
    web_image::set_fetcher(Some(Arc::new(|url: &str| if url.ends_with("small.png") { Ok(file("small.png")) } else { Err(web_image::Failure::Connect) })));
    let (made, pictures) = pdf("image-function.xlsx", &file("image-function.xlsx"));
    assert_eq!(pictures, Outcome { waiting: 0, lost: 1 });
    assert_eq!(pictures_in(&made), 1);
    web_image::set_fetcher(None);
}

/// K0329: a GIF cut in its frame is read for ever by GPUI (in 0.8.12 too).
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![("shell::k0329_an_export_ends_with_a_gif_cut_in_its_frame", cut_gif as fn())]
}

fn cut_gif() {
    for name in ["pictures.docx", "pictures.pptx", "pictures.xlsx"] {
        let (_, pictures) = pdf(name, &broken(name, "media/gif.gif", |len| len / 3));
        assert_eq!(pictures, Outcome { waiting: 0, lost: 1 }, "{name}");
    }
}

/// `name` with the bytes of the picture `part` cut to `kept` of its length.
fn broken(name: &str, part: &str, kept: fn(usize) -> usize) -> Vec<u8> {
    use ibis_formats::ibis_ooxml::{package::Package, zip::{EntryMeta, Writer}};
    let from = Package::open(file(name)).expect("a package");
    let names: Vec<String> = from.names().map(str::to_string).collect();
    assert!(names.iter().any(|n| n.ends_with(part)), "{name} has {part}");
    let mut to = Writer::new();
    for name in names {
        let mut data = from.read(&name).expect("read");
        if name.ends_with(part) {
            data.truncate(kept(data.len()));
        }
        to.add(&name, EntryMeta::new(), &data).expect("written");
    }
    to.finish().expect("a package")
}

fn lost() {
    for name in ["pictures.docx", "pictures.pptx", "pictures.xlsx"] {
        // The GIF is cut to its header: one cut in its frame is `cut_gif` (K0329).
        for (part, kept) in [("media/large.png", (|len| len / 3) as fn(usize) -> usize), ("media/turned.png", |len| len / 3), ("media/gif.gif", |_| 10)] {
            let (_, pictures) = pdf(name, &broken(name, part, kept));
            assert_eq!(pictures, Outcome { waiting: 0, lost: 1 }, "{name} without {part}");
        }
    }
}

fn whole() {
    for name in ["pictures.docx", "pictures.pptx", "pictures.xlsx", "art-border.docx", "vertical.docx", "pictures.md", "pictures.odt", "pictures.vsdx"] {
        let bytes = file(name);
        let args = crate::parse_args_from(["--export".to_string(), "pdf".to_string(), name.to_string()]).expect("the arguments");
        let options = crate::export_options(&args, crate::export::Format::Pdf, ".".into(), "made".into(), Some(name.to_string()), &bytes).expect("the options");
        let presentation = crate::read_file_for_export(&folder().join(name)).unwrap_or_else(|e| panic!("{e}")).presentation;
        let made = crate::export::render(presentation, &options).expect("drawn");
        assert_eq!(made.pictures, Outcome::default(), "{name}");
    }
}
