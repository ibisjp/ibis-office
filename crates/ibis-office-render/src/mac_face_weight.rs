// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The weight macOS's text system gives each face of a font file (#400 item 4, D).
//!
//! GPUI's Mac platform picks the face of a family nearest the weight asked for by the weight CoreText gives the face
//! (`face_properties` of `forks/gpui-pre-macos`: `kCTFontWeightTrait` mapped onto the CSS weights by AppKit's weight constants), not by the face's
//! `OS/2` `usWeightClass`. A face found by its own name must be asked for at that weight, or a family whose files and CoreText disagree gives another face:
//! Hiragino Sans W3's `usWeightClass` is 300, its trait 0 (400), and W2's trait -0.4 (300), so "Hiragino Sans W3" at 300 drew W2.

use core_foundation::array::{CFArray, CFArrayRef};
use core_foundation::base::{CFType, CFTypeRef, TCFType};
use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
use core_foundation::number::CFNumber;
use core_foundation::string::{CFString, CFStringRef};
use core_foundation::url::{CFURL, CFURLRef};

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    static kCTFontNameAttribute: CFStringRef;
    static kCTFontTraitsAttribute: CFStringRef;
    static kCTFontWeightTrait: CFStringRef;
    fn CTFontManagerCreateFontDescriptorsFromURL(url: CFURLRef) -> CFArrayRef;
    fn CTFontDescriptorCopyAttribute(descriptor: CFTypeRef, attribute: CFStringRef) -> CFTypeRef;
}

/// AppKit's weight constants (`NSFontWeightUltraLight` .. `NSFontWeightBlack`), the CSS weights 100 .. 900: the same table as GPUI's `face_properties`.
const APPKIT_WEIGHTS: [f64; 9] = [-0.8, -0.6, -0.4, 0.0, 0.23, 0.3, 0.4, 0.56, 0.62];

/// The CSS weight of CoreText's weight trait `trait_weight`, as GPUI's `face_properties` makes it (between two constants, in proportion).
pub(crate) fn css_weight(trait_weight: f64) -> f64 {
    let i = APPKIT_WEIGHTS.iter().position(|&w| trait_weight < w).unwrap_or(APPKIT_WEIGHTS.len());
    match i {
        0 => 100.0,
        9 => 900.0,
        i => {
            let (low, high) = (APPKIT_WEIGHTS[i - 1], APPKIT_WEIGHTS[i]);
            100.0 * i as f64 + 100.0 * (trait_weight - low) / (high - low)
        }
    }
}

/// The PostScript name and the CSS weight (`css_weight`, rounded) of each face CoreText lists for the font file `path`. A variable font is listed as its named
/// instances, which no face's PostScript name of the file matches but the default's.
pub(crate) fn face_weights(path: &std::path::Path) -> Vec<(String, u16)> {
    let Some(url) = CFURL::from_path(path, false) else { return Vec::new() };
    // SAFETY: a Create function: the array is ours, released by `CFArray`'s drop.
    let raw = unsafe { CTFontManagerCreateFontDescriptorsFromURL(url.as_concrete_TypeRef()) };
    if raw.is_null() {
        return Vec::new();
    }
    let descriptors: CFArray<CFType> = unsafe { CFArray::wrap_under_create_rule(raw) };
    // limit-ok: sized by the CoreText CFArray of faces already built in memory for one local system font file
    let mut out = Vec::with_capacity(descriptors.len() as usize);
    for descriptor in descriptors.iter() {
        // SAFETY: Copy functions: each value is ours, released by its wrapper's drop; the keys are CoreText's constants.
        let name = unsafe { CTFontDescriptorCopyAttribute(descriptor.as_CFTypeRef(), kCTFontNameAttribute) };
        let traits = unsafe { CTFontDescriptorCopyAttribute(descriptor.as_CFTypeRef(), kCTFontTraitsAttribute) };
        if name.is_null() || traits.is_null() {
            unsafe {
                if !name.is_null() {
                    drop(CFType::wrap_under_create_rule(name));
                }
                if !traits.is_null() {
                    drop(CFType::wrap_under_create_rule(traits));
                }
            }
            continue;
        }
        let name = unsafe { CFType::wrap_under_create_rule(name) };
        let traits = unsafe { CFType::wrap_under_create_rule(traits) };
        let (Some(name), Some(traits)) = (name.downcast::<CFString>(), traits.downcast::<CFDictionary>()) else { continue };
        let traits: CFDictionary<CFString, CFType> = unsafe { CFDictionary::wrap_under_get_rule(traits.as_concrete_TypeRef() as CFDictionaryRef) };
        let key = unsafe { CFString::wrap_under_get_rule(kCTFontWeightTrait) };
        let Some(weight) = traits.find(&key).and_then(|w| w.downcast::<CFNumber>()).and_then(|w| w.to_f64()) else { continue };
        out.push((name.to_string(), css_weight(weight).round() as u16));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::css_weight;

    #[test]
    fn the_weight_trait_is_the_css_weight_gpui_matches() {
        // Hiragino Sans W2, W3, W4 and W6 (CoreText's traits -0.4, 0, 0.23, 0.4).
        assert_eq!(css_weight(-0.4), 300.0);
        assert_eq!(css_weight(0.0), 400.0);
        assert_eq!(css_weight(0.23), 500.0);
        assert_eq!(css_weight(0.4), 700.0);
        assert_eq!(css_weight(-1.0), 100.0);
        assert_eq!(css_weight(0.7), 900.0);
    }
}
