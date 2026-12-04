// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The depth of the elements of an XML part (GitHub issue #351), shared by every reader of XML parts (OOXML, OpenDocument, XPS, OFD, SVG ...).

/// The deepest element nesting of an XML part (OOXML) that is read (GitHub issue #351). The readers follow the nest of a document with calls inside calls (groups in groups, content controls in
/// content controls, runs in links in runs ...), and each level takes a frame of the stack: a part nested thousands deep overflowed it (the whole program is gone then, not the file alone). A part
/// deeper than this is refused with a reason. The value: tables nested to `ibis_doc_model::MAX_TABLE_NESTING` (64) make 3 elements a level (tbl, tr, tc) = 192, and the rest of a real document adds some tens;
/// and the readers that follow a nest by calls fit it in the 2 MiB a thread has by default in Rust (`limits_nesting` reads parts nested to the limit in such a thread; the paragraph's own
/// wrappers, which take far larger frames, have their own limit below).
pub const MAX_ELEMENT_NESTING: usize = 256;

/// Whether the XML in `bytes` has elements nested deeper than `limit` (a scan of the tags: comments, processing instructions, CDATA and quoted attribute values are skipped).
pub fn element_nesting_exceeds(bytes: &[u8], limit: usize) -> bool {
    let mut depth = 0usize;
    let mut i = 0usize;
    let find = |from: usize, pattern: &[u8]| bytes[from..].windows(pattern.len()).position(|w| w == pattern).map(|p| from + p + pattern.len());
    while let Some(lt) = bytes[i..].iter().position(|b| *b == b'<') {
        i += lt;
        let rest = &bytes[i..];
        if rest.starts_with(b"<!--") {
            let Some(end) = find(i + 4, b"-->") else { return false };
            i = end;
        } else if rest.starts_with(b"<![CDATA[") {
            let Some(end) = find(i + 9, b"]]>") else { return false };
            i = end;
        } else if rest.starts_with(b"<?") {
            let Some(end) = find(i + 2, b"?>") else { return false };
            i = end;
        } else if rest.starts_with(b"<!") {
            let Some(end) = find(i + 2, b">") else { return false };
            i = end;
        } else if rest.starts_with(b"</") {
            depth = depth.saturating_sub(1);
            let Some(end) = find(i + 2, b">") else { return false };
            i = end;
        } else {
            let mut j = i + 1;
            let mut quote = 0u8;
            while j < bytes.len() {
                let b = bytes[j];
                if quote != 0 {
                    if b == quote {
                        quote = 0;
                    }
                } else if b == b'"' || b == b'\'' {
                    quote = b;
                } else if b == b'>' {
                    break;
                }
                j += 1;
            }
            if j >= bytes.len() {
                return false;
            }
            if bytes[j - 1] != b'/' {
                depth += 1;
                if depth > limit {
                    return true;
                }
            }
            i = j + 1;
        }
    }
    false
}

/// `Err` with a reason when the XML `text` of the part `name` nests deeper than `MAX_ELEMENT_NESTING`.
pub fn check(name: &str, text: &str) -> Result<(), String> {
    if element_nesting_exceeds(text.as_bytes(), MAX_ELEMENT_NESTING) {
        return Err(format!("{name}: 要素の入れ子が深すぎます（{MAX_ELEMENT_NESTING} 重まで）")); // i18n-ok
    }
    Ok(())
}
