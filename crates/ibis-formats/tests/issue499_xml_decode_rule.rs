// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #499 (the rule half; the behaviour is `crates/ibis-office-app/src/tests/shell/issue499_xml_forms.rs`): the bytes of an OOXML part become text
//! in one place, which knows UTF-8 and UTF-16 (OPC, ECMA-376 Part 2), and the settings a reader looks up are looked up in the parsed XML, not by searching the
//! text for how one writer spells them (`w:val="…"`: `'` quotes, spaces around `=` and other prefixes are the same XML). In the files that read the parts of a
//! docx, xlsx or pptx, a `from_utf8` (`String::from_utf8`, `from_utf8_lossy`, `str::from_utf8`) is allowed only with a note `#499:` on its line or the line
//! above saying why it is not a part's XML (or that it is the one decoder); and no string literal searched for (`contains`, `find`, `starts_with`, `split`)
//! spells an attribute with its quote (`=\"`, `='`) or a tag with its prefix (`<w:compat`) or a space after its name (`<sheetView `), unless a `#499:`
//! note says the text searched is not a part's XML as read (for example XML this program wrote itself). The tests: `tasks/doc/test-design/issue-499.md`.

use std::path::Path;

/// The files that read OOXML parts (ibis-formats/src and ibis-ooxml/src): every reader of a part, the save that writes kept parts back, and the repair.
const READERS: &[&str] = &[
    "ibis-formats/src/package.rs",
    "ibis-formats/src/reader.rs",
    "ibis-formats/src/docx.rs",
    "ibis-formats/src/docx_convert.rs",
    "ibis-formats/src/docx_repeats.rs",
    "ibis-formats/src/xlsx.rs",
    "ibis-formats/src/xlsx_external.rs",
    "ibis-formats/src/cell_style.rs",
    "ibis-formats/src/chart_ex.rs",
    "ibis-formats/src/chart_template.rs",
    "ibis-formats/src/repair.rs",
    "ibis-formats/src/save/xlsx.rs",
    "ibis-formats/src/save/pptx_chart.rs",
    "ibis-ooxml/src/xml.rs",
    "ibis-ooxml/src/nesting.rs",
];

/// The code of `text` before its unit tests (`#[cfg(test)]` and what follows), its lines numbered from 1.
fn code_lines(text: &str) -> Vec<(usize, &str)> {
    let end = text.find("#[cfg(test)]\nmod ").unwrap_or(text.len());
    text[..end].lines().enumerate().map(|(i, l)| (i + 1, l)).filter(|(_, l)| !l.trim_start().starts_with("//")).collect()
}

fn crates() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

/// A part's bytes become text only in the one decoder (or where a `#499:` note says the bytes are not a part's XML).
#[test]
fn issue499_part_bytes_become_text_in_one_place() {
    let mut found = Vec::new();
    for file in READERS {
        let text = std::fs::read_to_string(crates().join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
        let all: Vec<&str> = text.lines().collect();
        for (n, line) in code_lines(&text) {
            if !(line.contains("from_utf8(") || line.contains("from_utf8_lossy(")) {
                continue;
            }
            let noted = line.contains("#499:") || (n >= 2 && all[n - 2].contains("#499:"));
            if !noted {
                found.push(format!("{file}:{n}: {}", line.trim()));
            }
        }
    }
    assert!(found.is_empty(), "{} conversions of bytes to text without the one decoder (UTF-16 parts fail or vanish there):\n{}", found.len(), found.join("\n"));
}

/// No reader searches a part's text for one spelling of an attribute or of a tag.
#[test]
fn issue499_no_reader_searches_the_text_for_one_spelling_of_the_xml() {
    let searches = [".contains(\"", ".find(\"", ".starts_with(\"", ".split(\"", ".contains(r#\"", ".find(r#\""];
    let mut found = Vec::new();
    for file in READERS {
        let text = std::fs::read_to_string(crates().join(file)).unwrap();
        let all: Vec<&str> = text.lines().collect();
        for (n, line) in code_lines(&text) {
            if line.contains("#499:") || (n >= 2 && all[n - 2].contains("#499:")) {
                continue;
            }
            for s in searches {
                let mut rest = line;
                while let Some(at) = rest.find(s) {
                    let literal = &rest[at + s.len()..];
                    let end = if s.ends_with("r#\"") { literal.find("\"#") } else { literal.find("\")").or_else(|| literal.find("\",")) };
                    let literal = &literal[..end.unwrap_or(literal.len())];
                    // An attribute with its quote, or a tag with its prefix (`<w:compat`) or with the space after its name (`<sheetView `).
                    let spelled = literal.contains("=\\\"") || literal.contains("='") || (literal.starts_with('<') && (literal.contains(':') || literal.ends_with(' ')));
                    if spelled {
                        found.push(format!("{file}:{n}: {}", line.trim()));
                    }
                    rest = &rest[at + s.len()..];
                }
            }
        }
    }
    found.dedup();
    assert!(found.is_empty(), "{} searches of a part's text for one spelling of the XML (another quote, spacing or prefix is missed):\n{}", found.len(), found.join("\n"));
}
