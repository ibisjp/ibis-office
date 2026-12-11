// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #292 F16-22, F16-23 (the design `tasks/doc/test-design/issue-292-stencil-preview.md`): a stencil's preview has no drawing of its own. The form of each kind of shape is made in one
//! place (`editor::outline_of`, the page's shapes and the previews), the tile draws no coloured box or icon of its own, the table has no icon, and the tests of the previews go
//! through the whole table (a stencil added to it is tested with nothing more).
use std::path::PathBuf;

fn source(path: &str) -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join(path);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// The text of `fn <name>` in `src` (to its closing brace at the start of a line).
fn function<'a>(src: &'a str, name: &str) -> &'a str {
    let start = src.find(&format!("fn {name}(")).unwrap_or_else(|| panic!("fn {name}"));
    let end = src[start..].find("\n}\n").map_or(src.len(), |e| start + e + 3);
    &src[start..end]
}

const KINDS: [&str; 5] = ["Rectangle", "RoundedRectangle", "Ellipse", "Diamond", "Parallelogram"];

#[test]
fn stencil_previews_have_no_drawing_of_their_own() {
    let files = ["ibis-office-vsdx/src/editor.rs", "ibis-office-vsdx/src/stencil.rs", "ibis-office-vsdx/src/lib.rs"];
    let editor = source(files[0]);
    let outline = function(&editor, "outline_of");
    for kind in KINDS {
        let arm = format!("DiagramShapeKind::{kind} =>");
        let total: usize = files.iter().map(|f| source(f).matches(&arm).count()).sum();
        assert_eq!(total, 1, "the form of {kind} is made in one place");
        assert!(outline.contains(&arm), "and that place is outline_of");
    }
    let tile = function(&editor, "stencil_tile");
    for drawn in ["rounded_sm().bg(", "rounded_full().bg(", ".icon", "Icon", "svg("] {
        assert!(!tile.contains(drawn), "the tile draws its preview with `{drawn}`");
    }
    assert!(tile.contains("preview("), "the tile draws the preview of the stencil");
    assert!(!source(files[1]).contains("pub icon:"), "D5: the stencil table has no icon");
}

#[test]
fn the_preview_tests_go_through_the_whole_table() {
    for path in ["ibis-office-app/src/tests/shell/issue292_stencil_preview.rs", "ibis-office-vsdx/tests/stencil_preview.rs"] {
        let src = source(path);
        assert!(src.contains("STENCILS.iter()"), "{path} goes through the table");
        for fixed in ["; 6]", "== 6", "0..6", "[5]"] {
            assert!(!src.contains(fixed), "{path} counts the stencils itself: `{fixed}`");
        }
    }
}
