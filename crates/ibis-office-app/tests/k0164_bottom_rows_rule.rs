// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0164 T3: the rows at the bottom of a narrow touch window have one order, decided in the shell's window layout (`render_window`): the toolbar is the last row of every
//! screen. No screen has a way of its own to put a row under the toolbar (`render_bottom_row`, K0089's mouth for the formula bar, is gone); a row at the body's lower edge (the
//! sheet's formula bar and tabs) is placed in the screen's own body.

use std::path::Path;

fn source(relative: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(relative)).unwrap_or_else(|e| panic!("{relative}: {e}"))
}

#[test]
fn no_screen_puts_a_row_under_the_toolbar() {
    for file in ["ibis-office-shell/src/format.rs", "ibis-office-shell/src/editor.rs", "ibis-office-xlsx/src/lib.rs", "ibis-office-docx/src/lib.rs", "ibis-office-pptx/src/lib.rs"] {
        assert!(!source(file).contains("render_bottom_row"), "{file}: no screen-specific row under the toolbar");
    }
    let editor = source("ibis-office-shell/src/editor.rs");
    assert!(!editor.contains(".children(bottom_row)"), "the window layout draws nothing after the toolbar but the keyboard's own");
    let xlsx = source("ibis-office-xlsx/src/lib.rs");
    let body = xlsx.split("fn render_body(editor").nth(1).expect("render_body").split("\n    }\n").next().unwrap();
    let formula = body.find("render_formula_bar").expect("the formula bar is in the sheet's body");
    let tabs = body.find("render_sheet_tabs").expect("the sheet tabs are in the sheet's body");
    assert!(formula < tabs || body.matches("render_formula_bar").count() == 2, "the formula bar is placed before the sheet tabs");
}
