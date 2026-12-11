// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The colour effects of a picture as the children of its `a:blip`: the ONE writer of them for the three formats (a new picture of the slide and of the sheet, a picture fill, a
//! document's picture and the pictures of a group in it, the `.odt`'s copy of a document picture's look). Each effect the model holds is written; the edits that change a
//! picture a file already has in place (the document's) take each element from here too (#365 T25c: a picture put in on the slide or the sheet lost its gray, its black and
//! white, its one colour for all, its changed colour and its saturation).

use ibis_doc_model::{BlipEffects, Color, Rgb};

use crate::save::pptx_new::{Prefixes, color_xml};

/// The colour effects of a picture: what `a:blip` says of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PictureColour {
    pub effects: BlipEffects,
    /// The colour made clear (`a:clrChange` to the same colour with no alpha); it is written instead of `effects.change` (one `a:clrChange` a picture).
    pub clear: Option<Rgb>,
    pub duotone: Option<(Rgb, Rgb)>,
    /// Brightness and contrast (`a:lum`, 100 000ths).
    pub luminance: Option<(i32, i32)>,
}

/// Each effect of `c` as its element (its local name and its XML, `x.a` the prefix of DrawingML), in the order alphaModFix, biLevel, clrChange, clrRepl, duotone, grayscl, lum, satMod: the transparency first (as Office and the writers
/// before had it), then the others.
pub(crate) fn elements(x: &Prefixes, c: &PictureColour) -> Vec<(&'static str, String)> {
    let a = &x.a;
    let opaque = |rgb: Rgb| color_xml(x, Color::opaque(rgb));
    let e = &c.effects;
    let mut out = Vec::new();
    if let Some(amt) = e.opacity {
        out.push(("alphaModFix", format!(r#"<{a}alphaModFix amt="{amt}"/>"#)));
    }
    if let Some(t) = e.bilevel {
        out.push(("biLevel", format!(r#"<{a}biLevel thresh="{t}"/>"#)));
    }
    let change = match (c.clear, e.change) {
        (Some(rgb), _) => Some((opaque(rgb), color_xml(x, Color { rgb, alpha: ibis_doc_model::Alpha::CLEAR, theme: None }))),
        (None, Some((from, to))) => Some((opaque(from), opaque(to))),
        (None, None) => None,
    };
    if let Some((from, to)) = change {
        out.push(("clrChange", format!("<{a}clrChange><{a}clrFrom>{from}</{a}clrFrom><{a}clrTo>{to}</{a}clrTo></{a}clrChange>")));
    }
    if let Some(rgb) = e.replace {
        out.push(("clrRepl", format!("<{a}clrRepl>{}</{a}clrRepl>", opaque(rgb))));
    }
    if let Some((dark, light)) = c.duotone {
        out.push(("duotone", format!("<{a}duotone>{}{}</{a}duotone>", opaque(dark), opaque(light))));
    }
    if e.grayscale {
        out.push(("grayscl", format!("<{a}grayscl/>")));
    }
    if let Some((bright, contrast)) = c.luminance.filter(|l| *l != (0, 0)) {
        let mut attrs = String::new();
        if bright != 0 {
            attrs.push_str(&format!(r#" bright="{bright}""#));
        }
        if contrast != 0 {
            attrs.push_str(&format!(r#" contrast="{contrast}""#));
        }
        out.push(("lum", format!("<{a}lum{attrs}/>")));
    }
    if let Some(amt) = e.saturation {
        out.push(("satMod", format!(r#"<{a}satMod amt="{amt}"/>"#)));
    }
    out
}

/// The effects of `c` as the children of `a:blip` (before its `a:extLst`).
pub(crate) fn xml(x: &Prefixes, c: &PictureColour) -> String {
    elements(x, c).into_iter().map(|(_, xml)| xml).collect()
}

/// The element of `c` named `name` (the local name of one of them), if `c` has that effect.
pub(crate) fn element(x: &Prefixes, c: &PictureColour, name: &str) -> Option<String> {
    elements(x, c).into_iter().find(|(n, _)| *n == name).map(|(_, xml)| xml)
}
