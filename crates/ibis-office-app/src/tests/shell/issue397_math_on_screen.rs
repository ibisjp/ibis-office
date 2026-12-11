// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #397 (`tasks/doc/test-design/issue-397-md-math-dollar-spaces.md`, T22): a `.md` whose line is `$\alpha$, $ \alpha$, $\alpha $, $ \alpha $` opens in the document
//! screen with four formulas, and no `$` is drawn.
use crate::docx::scenarios::DocSteps;
use crate::shell::scenario::{Scenario, drawn_texts, forget_drawn_texts};
use ibis_doc_model::{Block, FlowRunKind};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("docx::issue397_four_alphas_on_screen", four_alphas as fn())]
}

fn four_alphas() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/issue397");
    std::fs::create_dir_all(&dir).expect("a folder under target");
    let path = dir.join("four-alphas.md");
    std::fs::write(&path, "$\\alpha$, $ \\alpha$, $\\alpha $, $ \\alpha $\n").expect("the test file");
    forget_drawn_texts();
    let mut s = Scenario::open(path.to_str().expect("a path"));
    s.settle();
    s.screenshot("issue397-four-alphas");
    let formulas: usize = s
        .document()
        .body
        .iter()
        .map(|b| match b {
            Block::Paragraph(p) => p.runs.iter().filter(|r| matches!(r.kind, FlowRunKind::Math { display: false, .. })).count(),
            Block::Table(_) => 0,
        })
        .sum();
    assert_eq!(formulas, 4, "four inline formulas in the document");
    let texts = drawn_texts();
    assert!(!texts.iter().any(|t| t.contains('$')), "no `$` is drawn: {texts:?}");
}
