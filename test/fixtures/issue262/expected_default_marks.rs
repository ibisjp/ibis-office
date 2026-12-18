// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
// What the formatting marks' settings are with no setting file (GitHub issue #262, test design `tasks/doc/test-design/issue-262-reopen.md`), written apart from `DOCX_MARKS` so that the tests do
// not read the program's own table. `include!`d by the tests of ibis-office-shell and ibis-office-docx. Word's defaults: タブ・スペース・隠し文字・任意指定のハイフン are off (GitHub issue #262,
// the reporter). 段落記号 (P), 任意指定の改行 (L) and アンカー (A) are waiting for the user's check of a new Word profile: change them here (and the third value of `DOCX_MARKS`) when they are known.
pub(crate) const EXPECTED_DEFAULT: [(&str, bool); 7] = [
    ("docx.marks.tabs", false),
    ("docx.marks.spaces", false),
    ("docx.marks.paragraph", true),    // P: on in Word (same check, Japanese UI)
    ("docx.marks.line-breaks", false), // L: off in Word (Japanese 16.0.20625, オプション > 表示, 2026-12-02)
    ("docx.marks.hidden-text", false),
    ("docx.marks.optional-hyphens", false),
    ("docx.marks.anchors", true),      // A: on in Word (same check, Japanese UI)
];

// Non-Japanese Word editions (#438): all always-shown formatting marks default to off so Show/Hide ¶ toggles cleanly.
#[allow(dead_code)]
pub(crate) const EXPECTED_DEFAULT_NON_JAPANESE: [(&str, bool); 7] = [
    ("docx.marks.tabs", false),
    ("docx.marks.spaces", false),
    ("docx.marks.paragraph", false),
    ("docx.marks.line-breaks", false),
    ("docx.marks.hidden-text", false),
    ("docx.marks.optional-hyphens", false),
    ("docx.marks.anchors", false),
];
