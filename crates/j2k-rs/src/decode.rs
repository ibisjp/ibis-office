// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/246)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Pure-Rust JPEG 2000 decoder wrapper over [`hayro_jpeg2000`].

use hayro_jpeg2000::{ColorSpace as HayroColorSpace, DecodeSettings, DecoderContext, Image};

use crate::{Error, Result};

/// Decoded color space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorSpace {
    Gray,
    Rgb,
    Cmyk,
    Other(u8),
}

/// Decoded 8-bit image buffer.
#[derive(Clone, Debug)]
pub struct DecodedImage {
    pub width: u32,
    pub height: u32,
    pub channels: u8,
    pub color_space: ColorSpace,
    pub has_alpha: bool,
    pub data: Vec<u8>,
}

/// Decode a JPEG 2000 codestream (`.j2k`/`.j2c`) or container (`.jp2`) into 8-bit interleaved pixels.
pub fn decode(bytes: &[u8]) -> Result<DecodedImage> {
    decode_to_fit(bytes, None)
}

/// Decode a JPEG 2000 codestream or JP2 container into 8-bit interleaved pixels, optionally hinting a
/// `target_resolution` so `hayro-jpeg2000` skips higher DWT decomposition levels before IDWT (#369).
/// The returned `width` and `height` reflect the actual decoded resolution.
pub fn decode_to_fit(bytes: &[u8], target_resolution: Option<(u32, u32)>) -> Result<DecodedImage> {
    let settings = DecodeSettings {
        target_resolution,
        ..DecodeSettings::default()
    };
    let image = Image::new(bytes, &settings)
        .map_err(|e| Error::new(format!("JPEG 2000 header decode failed: {e:?}")))?;
    let width = image.width();
    let height = image.height();
    let has_alpha = image.has_alpha();
    let color_space = match image.color_space() {
        HayroColorSpace::Gray => ColorSpace::Gray,
        HayroColorSpace::RGB => ColorSpace::Rgb,
        HayroColorSpace::CMYK => ColorSpace::Cmyk,
        HayroColorSpace::Unknown { num_channels } => ColorSpace::Other(*num_channels),
        _ => ColorSpace::Other(image.color_space().num_channels()),
    };
    let channels = image.color_space().num_channels() + u8::from(has_alpha);
    let mut ctx = DecoderContext::default();
    let decoded = image
        .decode(&mut ctx)
        .map_err(|e| Error::new(format!("JPEG 2000 decode failed: {e:?}")))?;
    let data = decoded
        .data_u8()
        .map_err(|e| Error::new(format!("JPEG 2000 bitmap conversion failed: {e:?}")))?;

    Ok(DecodedImage {
        width,
        height,
        channels,
        color_space,
        has_alpha,
        data,
    })
}
