// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/235)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Lossless PDF container, revision history, incremental update,
//! signature record inspection, and viewer scene model for ibisOffice.
//!
//! No UI or platform dependencies: shared by desktop and browser (wasm) builds.

#[cfg(feature = "interpret")]
pub mod cjk_font;
pub mod container;
pub mod cos;
pub mod crypt;
#[cfg(feature = "interpret")]
pub mod interpret;
#[cfg(feature = "interpret")]
pub mod ucs2_base;
#[cfg(feature = "interpret")]
pub mod gradient;
#[cfg(feature = "interpret")]
pub mod softmask;
pub mod pdfua;
pub mod redaction;
pub mod scene;
pub mod text_layout;
pub mod signature;
pub mod xref;

pub use container::{Encryption, PdfContainer, RewriteOptions, SaveMode, StripMetadataOptions};
pub use crypt::Permissions;
pub use cos::{CosDict, CosObj, CosString, ObjectId, StreamData};
pub use pdfua::{
    McidContent, PDF_UA_CHECK_COUNT, PDF_UA_CHECK_SPECS, PdfUaCheckId, PdfUaCheckItem,
    PdfUaCheckSpec, PdfUaReport, PdfUaStructureReport, StructNodeSummary, inspect_pdf_ua,
    inspect_pdf_ua_structure,
};
pub use redaction::{
    DecodedRaster, EncryptionPolicy, ImageDecoderFn, LabelFont, LeakCheckReport, LeakCheckSpec,
    LeakFinding, LeakKind, RasterColorSpace, RedactedPdf, RedactionOptions, RedactionRegion,
    RedactionReport, redact_pdf_bytes, verify_no_leaks,
};
pub use scene::{CharBox, DisplayCmd, PageInfo, PageScene, PageTextIndex, PdfRect};
pub use signature::{ByteRangeStatus, SignatureRecord, SubFilter};
pub use xref::{Revision, XrefEntry};

/// Errors returned when parsing or writing a PDF container.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error(String, ErrorKind);

/// What kind of failure an `Error` is: a password the file asks for (GitHub issue #352) is told from the rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    Other,
    /// The file is encrypted and needs a password to open (none was given).
    NeedsPassword,
    /// A password was given and it opens the file neither as the user's nor as the owner's.
    WrongPassword,
}

impl Error {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into(), ErrorKind::Other)
    }

    pub fn with_kind(message: impl Into<String>, kind: ErrorKind) -> Self {
        Self(message.into(), kind)
    }

    pub fn message(&self) -> &str {
        &self.0
    }

    pub fn kind(&self) -> ErrorKind {
        self.1
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;
