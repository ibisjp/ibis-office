// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The depth, attribute count and element count of an XML part (GitHub issue #351, K0192), shared by every reader of XML parts (OOXML, OpenDocument, XPS, OFD, SVG ...).

/// The deepest element nesting of an XML part (OOXML) that is read (GitHub issue #351). The readers follow the nest of a document with calls inside calls (groups in groups, content controls in
/// content controls, runs in links in runs ...), and each level takes a frame of the stack: a part nested thousands deep overflowed it (the whole program is gone then, not the file alone). A part
/// deeper than this is refused with a reason. The value: tables nested to `ibis_doc_model::MAX_TABLE_NESTING` (64) make 3 elements a level (tbl, tr, tc) = 192, and the rest of a real document adds some tens;
/// and the readers that follow a nest by calls fit it in the 2 MiB a thread has by default in Rust (`limits_nesting` reads parts nested to the limit in such a thread; the paragraph's own
/// wrappers, which take far larger frames, have their own limit below).
pub const MAX_ELEMENT_NESTING: usize = 256;

/// The most attributes allowed on a single XML element (K0192 / B3).
/// `roxmltree` checks duplicate attribute names linearly per element (O(A^2)), so hundreds of thousands of attributes on one start tag stall parsing for minutes; real OOXML elements carry at most tens of attributes.
pub const MAX_ATTRIBUTES_PER_ELEMENT: usize = 1_024;

/// The most XML elements allowed in a single part (K0192 / E3).
/// Large real worksheets (~1M cells = ~2M-3M `<row>`/`<c>`/`<v>` elements) fit below this ceiling, whereas 10M empty-paragraph bombs (`<w:p/>` in <64 MiB) are rejected in O(N) before `roxmltree` builds a multi-gigabyte DOM.
pub const MAX_XML_ELEMENTS: usize = 5_000_000;

/// The most XML elements allowed in a single Word (`.docx`) part (K0192 / E2, E3, E5, E6, S9).
/// Checked before `roxmltree::Document::parse` so multi-million-element Word parts fail without allocating a gigabyte-scale XML DOM.
pub const MAX_DOCX_XML_ELEMENTS: usize = 1_200_000;

/// Which structural limit an XML part exceeded during the single-pass pre-scan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitExceeded {
    Nesting(usize),
    Attributes(usize),
    Elements(usize),
}

impl LimitExceeded {
    pub fn describe(self, name: &str) -> String {
        match self {
            Self::Nesting(limit) => format!("{name} の要素の入れ子が深すぎます（{limit} 重まで）"), // i18n-ok
            Self::Attributes(limit) => format!("{name} の 1 要素あたりの属性が多すぎます（{limit} 個まで）"), // i18n-ok
            Self::Elements(limit) => format!("{name} の要素数が多すぎます（{limit} 個まで）"), // i18n-ok
        }
    }
}

/// Single-pass O(N) scan of XML `bytes` checking element nesting depth, per-element attribute count, and total element count (comments, processing instructions, CDATA, declarations and quoted attribute values are skipped).
pub fn scan_limits(bytes: &[u8], max_depth: usize, max_attrs: usize, max_elements: usize) -> Result<(), LimitExceeded> {
    let mut depth = 0usize;
    let mut elements = 0usize;
    let mut i = 0usize;
    let find = |from: usize, pattern: &[u8]| bytes[from..].windows(pattern.len()).position(|w| w == pattern).map(|p| from + p + pattern.len());
    while let Some(lt) = bytes[i..].iter().position(|b| *b == b'<') {
        i += lt;
        let rest = &bytes[i..];
        if rest.starts_with(b"<!--") {
            let Some(end) = find(i + 4, b"-->") else { return Ok(()) };
            i = end;
        } else if rest.starts_with(b"<![CDATA[") {
            let Some(end) = find(i + 9, b"]]>") else { return Ok(()) };
            i = end;
        } else if rest.starts_with(b"<?") {
            let Some(end) = find(i + 2, b"?>") else { return Ok(()) };
            i = end;
        } else if rest.starts_with(b"<!") {
            let Some(end) = find(i + 2, b">") else { return Ok(()) };
            i = end;
        } else if rest.starts_with(b"</") {
            depth = depth.saturating_sub(1);
            let Some(end) = find(i + 2, b">") else { return Ok(()) };
            i = end;
        } else {
            elements += 1;
            if elements > max_elements {
                return Err(LimitExceeded::Elements(max_elements));
            }
            let mut j = i + 1;
            let mut quote = 0u8;
            let mut attrs = 0usize;
            while j < bytes.len() {
                let b = bytes[j];
                if quote != 0 {
                    if b == quote {
                        quote = 0;
                    }
                } else if b == b'"' || b == b'\'' {
                    quote = b;
                } else if b == b'=' {
                    attrs += 1;
                    if attrs > max_attrs {
                        return Err(LimitExceeded::Attributes(max_attrs));
                    }
                } else if b == b'>' {
                    break;
                }
                j += 1;
            }
            if j >= bytes.len() {
                return Ok(());
            }
            if bytes[j - 1] != b'/' {
                depth += 1;
                if depth > max_depth {
                    return Err(LimitExceeded::Nesting(max_depth));
                }
            }
            i = j + 1;
        }
    }
    Ok(())
}

/// Whether the XML in `bytes` has elements nested deeper than `limit` (a scan of the tags: comments, processing instructions, CDATA and quoted attribute values are skipped).
pub fn element_nesting_exceeds(bytes: &[u8], limit: usize) -> bool {
    matches!(scan_limits(bytes, limit, usize::MAX, usize::MAX), Err(LimitExceeded::Nesting(_)))
}

/// `Err` with a reason when the XML `bytes` of the part `name` exceed `max_depth`, `max_attrs`, or `max_elements`.
pub fn check_bytes_with_limits(name: &str, bytes: &[u8], max_depth: usize, max_attrs: usize, max_elements: usize) -> Result<(), String> {
    scan_limits(bytes, max_depth, max_attrs, max_elements).map_err(|e| e.describe(name))
}

/// `Err` with a reason when the XML `bytes` of the part `name` exceed the shared limits (`MAX_ELEMENT_NESTING`, `MAX_ATTRIBUTES_PER_ELEMENT`, `MAX_XML_ELEMENTS`).
pub fn check_bytes(name: &str, bytes: &[u8]) -> Result<(), String> {
    check_bytes_with_limits(name, bytes, MAX_ELEMENT_NESTING, MAX_ATTRIBUTES_PER_ELEMENT, MAX_XML_ELEMENTS)
}

/// `Err` with a reason when the XML `text` of the part `name` exceed the shared limits (`MAX_ELEMENT_NESTING`, `MAX_ATTRIBUTES_PER_ELEMENT`, `MAX_XML_ELEMENTS`).
pub fn check(name: &str, text: &str) -> Result<(), String> {
    check_bytes(name, text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attributes_limit_rejects_excessive_and_allows_quoted_equals() {
        let mut xml = String::from("<w:p");
        for i in 0..=MAX_ATTRIBUTES_PER_ELEMENT {
            xml.push_str(&format!(" a{i}=\"0\""));
        }
        xml.push_str("/>");
        assert_eq!(
            scan_limits(xml.as_bytes(), MAX_ELEMENT_NESTING, MAX_ATTRIBUTES_PER_ELEMENT, MAX_XML_ELEMENTS),
            Err(LimitExceeded::Attributes(MAX_ATTRIBUTES_PER_ELEMENT))
        );
        assert!(check("word/document.xml", &xml).is_err());

        // Quoted '=' and '>' inside attribute values, comments, and CDATA must not trigger false positives.
        let ok = format!(
            "<!-- <x a=\"1\" b=\"2\"/> --><root a=\"{}\" b='>'><![CDATA[<p {}/>]]></root>",
            "=".repeat(MAX_ATTRIBUTES_PER_ELEMENT + 50),
            "x=\"1\" ".repeat(MAX_ATTRIBUTES_PER_ELEMENT + 50),
        );
        assert_eq!(check("ok.xml", &ok), Ok(()));
    }

    #[test]
    fn elements_limit_rejects_excessive() {
        let xml = format!("<r>{}</r>", "<p/>".repeat(10));
        assert_eq!(scan_limits(xml.as_bytes(), MAX_ELEMENT_NESTING, MAX_ATTRIBUTES_PER_ELEMENT, 11), Ok(()));
        assert_eq!(
            scan_limits(xml.as_bytes(), MAX_ELEMENT_NESTING, MAX_ATTRIBUTES_PER_ELEMENT, 10),
            Err(LimitExceeded::Elements(10))
        );
    }
}
