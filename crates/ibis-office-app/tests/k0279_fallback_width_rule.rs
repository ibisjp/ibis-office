// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0279 U6: the typeface a character the run's typeface lacks is measured in is the one it is drawn in. `Resources::text_width`
//! (`ibis-office-render/src/shape_view.rs`, shared by the document, the sheet and the slide) measures such a character with
//! `fallback_width`, which shapes it with the text system's `shape_line`, the shaping that draws it: it names no typeface and picks
//! none of its own, so the measuring and the drawing cannot choose two fallbacks.

use std::path::Path;

fn body<'a>(text: &'a str, signature: &str) -> &'a str {
    let start = text.find(signature).unwrap_or_else(|| panic!("{signature} in shape_view.rs"));
    let rest = &text[start..];
    // The function ends at the first line that closes it at its own indent (four spaces: a method of `impl Resources`).
    let end = rest.find("\n    }\n").expect("the end of the function");
    &rest[..end]
}

#[test]
fn u6_a_lacking_characters_fallback_is_chosen_where_it_is_drawn() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ibis-office-render/src/shape_view.rs");
    let text = std::fs::read_to_string(&path).expect("shape_view.rs");
    let width = body(&text, "pub fn text_width(&self, text: &str, font: &Font, size: f32) -> f32 {");
    assert!(width.contains("Err(_) => self.fallback_width(id, font, size, c)"), "text_width measures a character the font lacks by fallback_width");
    let fallback = body(&text, "fn fallback_width(&self,");
    assert!(fallback.contains(".shape_line("), "fallback_width shapes the character as it is drawn");
    for picked in ["family", "\"", "has_typeface", "resolve_font"] {
        assert!(!fallback.contains(picked), "fallback_width picks no typeface of its own ({picked:?})");
    }
    assert_eq!(text.matches("fn fallback_width(").count(), 1, "one fallback_width");
}
