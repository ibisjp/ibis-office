// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #321 T1, T12: the browser version builds no code from a string (`new Function`, `eval`, `Function::new_*`: the embedding page's Content-Security-Policy
//! gives `'wasm-unsafe-eval'` only), and the notice of a document that could not be opened is in the host types and in the embedding document.

use std::path::Path;

fn read(path: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::fs::read_to_string(root.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn code_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter(|l| !l.trim_start().starts_with("//") && !l.trim_start().starts_with('*') && !l.trim_start().starts_with("/*"))
}

#[test]
fn web_embed_t1_no_string_evaluation() {
    for path in ["crates/ibis-office-shell/src/web.rs", "crates/ibis-office-shell/js/web_scripts.js", "www/main.ts", "www/host-loader.ts", "www/ibisoffice-host.ts"] {
        for line in code_lines(&read(path)) {
            assert!(
                !line.contains("new Function") && !line.contains("eval(") && !line.contains("Function::new"),
                "{path} builds code from a string: {line}"
            );
        }
    }
}

#[test]
fn host_t12_open_error_is_in_the_types_and_the_documents() {
    assert!(read("www/ibisoffice-host.ts").contains("type: 'openFailed'"));
    for path in ["publish/docs/web-embedding.md", "publish/docs/web-embedding-ja.md"] {
        let text = read(path);
        assert!(text.contains("ibisoffice:open-failed") && text.contains("'open-failed'"), "{path}");
    }
    assert!(read("www/main.ts").contains("ibisoffice:open-failed"));
}
