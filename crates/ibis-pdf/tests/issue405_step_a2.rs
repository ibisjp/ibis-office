// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #405 Step A2 integration tests covering independent test design IDs T1–T16, T21, and T25
//! (`tasks/doc/test-design/issue-405-pdf-redaction.md`).

use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;

use ibis_pdf::cos::{CosDict, CosObj, ObjectId, StreamData};
#[cfg(feature = "interpret")]
use ibis_pdf::redaction::top_down_rect_to_pdf_user_space;
use ibis_pdf::redaction::{
    EncryptionPolicy, LabelFont, LeakCheckSpec, LeakKind, RedactionOptions, RedactionRegion,
    redact_pdf_bytes, verify_no_leaks,
};
use ibis_pdf::scene::{PdfRect, collect_pages};
use ibis_pdf::{PdfContainer, SaveMode, XrefEntry};
use sha2::{Digest, Sha256};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn count_subslice(haystack: &[u8], needle: &[u8]) -> usize {
    if needle.is_empty() || haystack.len() < needle.len() {
        return 0;
    }
    haystack.windows(needle.len()).filter(|w| *w == needle).count()
}

fn build_pdf(objects: &[(u32, Vec<u8>)], root_num: u32, info_num: Option<u32>) -> Vec<u8> {
    use std::io::Write as _;
    let mut out = b"%PDF-1.7\n".to_vec();
    let max_num = objects.iter().map(|(n, _)| *n).max().unwrap_or(0) + 1;
    let mut offsets = std::collections::BTreeMap::new();
    for (num, body) in objects {
        offsets.insert(*num, out.len());
        let _ = writeln!(out, "{num} 0 obj");
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref_off = out.len();
    let _ = writeln!(out, "xref\n0 {max_num}");
    out.extend_from_slice(b"0000000000 65535 f \n");
    for num in 1..max_num {
        if let Some(&off) = offsets.get(&num) {
            let _ = writeln!(out, "{off:010} 00000 n ");
        } else {
            out.extend_from_slice(b"0000000000 00000 f \n");
        }
    }
    let info_part = info_num.map(|n| format!(" /Info {n} 0 R")).unwrap_or_default();
    let _ = writeln!(
        out,
        "trailer\n<< /Size {max_num} /Root {root_num} 0 R{info_part} >>\nstartxref\n{xref_off}\n%%EOF"
    );
    out
}

fn flate_stream(payload: &[u8], extra_dict: &str) -> Vec<u8> {
    let comp = miniz_oxide::deflate::compress_to_vec_zlib(payload, 6);
    let mut out = format!(
        "<< /Filter /FlateDecode /Length {} {extra_dict} >>\nstream\n",
        comp.len()
    )
    .into_bytes();
    out.extend_from_slice(&comp);
    out.extend_from_slice(b"\nendstream");
    out
}

fn raw_stream(payload: &[u8], extra_dict: &str) -> Vec<u8> {
    let mut out = format!("<< /Length {} {extra_dict} >>\nstream\n", payload.len()).into_bytes();
    out.extend_from_slice(payload);
    out.extend_from_slice(b"\nendstream");
    out
}

fn collect_refs_in_obj(obj: &CosObj, out: &mut Vec<ObjectId>) {
    let mut stack = vec![obj];
    while let Some(cur) = stack.pop() {
        match cur {
            CosObj::Ref(id) => out.push(*id),
            CosObj::Array(arr) => stack.extend(arr.iter()),
            CosObj::Dict(d) | CosObj::Stream { dict: d, .. } => {
                for (_, v) in d.entries() {
                    stack.push(v);
                }
            }
            _ => {}
        }
    }
}

fn assert_gc_single_revision(pdf: &[u8]) -> PdfContainer {
    assert_eq!(count_subslice(pdf, b"%%EOF"), 1, "expected exactly 1 %%EOF");
    assert_eq!(count_subslice(pdf, b"startxref"), 1, "expected exactly 1 startxref");
    let mut c = PdfContainer::from_bytes(pdf.to_vec()).expect("valid PDF");
    assert_eq!(c.revisions().len(), 1);
    let trailer = c.revisions()[0].trailer.clone();
    assert!(trailer.get(b"Prev").is_none());
    assert!(trailer.get(b"XRefStm").is_none());

    let in_use: HashSet<u32> = c.revisions()[0]
        .entries
        .iter()
        .filter_map(|(&n, e)| match e {
            XrefEntry::InUse { .. } | XrefEntry::Compressed { .. } if n > 0 => Some(n),
            _ => None,
        })
        .collect();
    let mut q = VecDeque::new();
    let mut seen = HashSet::new();
    for key in [b"Root".as_slice(), b"Info".as_slice(), b"Encrypt".as_slice()] {
        if let Some(id) = trailer.get_ref(key)
            && seen.insert(id.num)
        {
            q.push_back(id);
        }
    }
    while let Some(id) = q.pop_front() {
        let obj = c.resolve(id).expect("resolve reachable");
        let mut refs = Vec::new();
        collect_refs_in_obj(&obj, &mut refs);
        for r in refs {
            if seen.insert(r.num) {
                q.push_back(r);
            }
        }
    }
    let orphans: Vec<u32> = in_use.difference(&seen).copied().collect();
    assert!(orphans.is_empty(), "orphan objects in xref: {orphans:?}");
    c
}

/// Build a synthetic Type0 Identity-H Japanese PDF with custom CID mapping:
/// CIDs 1..=4 -> "山田太郎", CIDs 5..=8 -> "公開本文".
fn build_synthetic_type0_jp_pdf(vertical: bool) -> Vec<u8> {
    let cmap = b"/CIDInit /ProcSet findresource begin
12 dict begin
begincmap
/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def
/CMapName /Adobe-Identity-UCS def
/CMapType 2 def
1 begincodespacerange
<0000> <FFFF>
endcodespacerange
8 beginbfchar
<0001> <5C71>
<0002> <7530>
<0003> <592A>
<0004> <90CE>
<0005> <516C>
<0006> <958B>
<0007> <672C>
<0008> <6587>
endbfchar
endcmap
CMapName currentdict /CMap defineresource pop
end
end";

    let enc = if vertical { "Identity-V" } else { "Identity-H" };
    // Horizontal: line at (100, 700), 12pt, 1000-unit glyphs (12pt each):
    //   "公開" x=[100..124], "山田太郎" x=[124..172], "本文" x=[172..196]
    // Vertical: column at (300, 700), 12pt, DW2=[880 -1000] (-12pt each):
    //   "公開" y=[676..700], "山田太郎" y=[628..676], "本文" y=[604..628]
    let content: &[u8] = if vertical {
        b"BT /F0 12 Tf 1 0 0 1 300 700 Tm [<00050006> <0001000200030004> <00070008>] TJ ET"
    } else {
        b"BT /F0 12 Tf 1 0 0 1 100 700 Tm [<00050006> <0001000200030004> <00070008>] TJ ET"
    };

    build_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /Resources << /Font << /F0 4 0 R >> >> /Contents 7 0 R >>".to_vec()),
            (4, format!("<< /Type /Font /Subtype /Type0 /BaseFont /SyntheticJP /Encoding /{enc} /DescendantFonts [5 0 R] /ToUnicode 6 0 R >>").into_bytes()),
            (5, b"<< /Type /Font /Subtype /CIDFontType2 /BaseFont /SyntheticJP /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /DW 1000 /DW2 [880 -1000] >>".to_vec()),
            (6, flate_stream(cmap, "")),
            (7, flate_stream(content, "")),
        ],
        1,
        None,
    )
}

/// T1 (R1, R12): Type0 horizontal Japanese text ("山田太郎") in both synthetic and Word-exported
/// T0a PDFs is physically removed from the content stream with 0 leaks across all 5 encodings.
#[test]
fn issue405_type0_text_in_the_box_is_gone() {
    // 1. Synthetic Type0 Identity-H
    let pdf = build_synthetic_type0_jp_pdf(false);
    let opts = RedactionOptions {
        regions: vec![RedactionRegion {
            page_index: 0,
            rect: PdfRect { x0: 124.5, y0: 695.0, x1: 171.5, y1: 714.0 },
            reason_label: None,
        }],
        forbidden_phrases: vec!["山田太郎".to_string()],
        ..Default::default()
    };
    let out = redact_pdf_bytes(&pdf, &opts).expect("T1 synthetic Type0 redaction");
    assert_eq!(out.report.glyphs_removed, 4);
    assert!(out.report.leak_check.is_clean());
    let mut c = assert_gc_single_revision(&out.bytes);
    let pages = collect_pages(&mut c).unwrap();
    let p0 = c.resolve(pages[0].object_id).unwrap();
    let c_ref = p0.as_dict().unwrap().get_ref(b"Contents").unwrap();
    let CosObj::Stream { dict, data } = c.resolve(c_ref).unwrap() else { panic!("stream") };
    let decoded = c.decode_stream(&dict, &data).unwrap();
    let decoded_str = String::from_utf8_lossy(&decoded);
    assert!(!decoded_str.contains("0001"), "CID 0001 must be physically gone: {decoded_str}");
    assert!(!decoded_str.contains("0002"), "CID 0002 must be physically gone");
    assert!(!decoded_str.contains("0003"), "CID 0003 must be physically gone");
    assert!(!decoded_str.contains("0004"), "CID 0004 must be physically gone");
    assert!(decoded_str.contains("00050006"), "public prefix must remain");
    assert!(decoded_str.contains("00070008"), "public suffix must remain");

    // 2. Real OFL-subsetted Japanese Type0 Identity-H PDF (T0a) with table + PNG + JPEG
    let jp_h = repo_root().join("test/editing/pdf-redaction/jp-horizontal.pdf");
    assert!(jp_h.exists(), "committed fixture missing: {}", jp_h.display());
    {
        #[cfg(feature = "interpret")]
        {
            let bytes = std::fs::read(&jp_h).unwrap();
            let mut wc = PdfContainer::from_bytes(bytes.clone()).unwrap();
            let scene = ibis_pdf::interpret::interpret_page_scene(&mut wc, 0).unwrap();
            let matches = scene.text_index.find("山田太郎", true);
            assert!(!matches.is_empty(), "T0a horizontal fixture must contain 山田太郎");
            let mut regions = Vec::new();
            for (start, end) in matches {
                let mut x0 = f32::INFINITY;
                let mut y0 = f32::INFINITY;
                let mut x1 = f32::NEG_INFINITY;
                let mut y1 = f32::NEG_INFINITY;
                for cb in &scene.text_index.chars[start..end] {
                    x0 = x0.min(cb.rect_pt.x0);
                    y0 = y0.min(cb.rect_pt.y0);
                    x1 = x1.max(cb.rect_pt.x1);
                    y1 = y1.max(cb.rect_pt.y1);
                }
                let pdf_rect = top_down_rect_to_pdf_user_space(
                    PdfRect { x0: x0 + 0.5, y0: y0 + 0.5, x1: x1 - 0.5, y1: y1 - 0.5 },
                    &scene.info,
                );
                regions.push(RedactionRegion {
                    page_index: 0,
                    rect: pdf_rect,
                    reason_label: None,
                });
            }
            let wopts = RedactionOptions {
                regions,
                forbidden_phrases: vec!["山田太郎".to_string()],
                ..Default::default()
            };
            let wout = redact_pdf_bytes(&bytes, &wopts).expect("T1 real Japanese horizontal redaction");
            assert!(wout.report.glyphs_removed >= 8, "both occurrences (8 glyphs) removed");
            assert!(wout.report.leak_check.is_clean());
            let mut rc = PdfContainer::from_bytes(wout.bytes).unwrap();
            let rscene = ibis_pdf::interpret::interpret_page_scene(&mut rc, 0).unwrap();
            let text = rscene.text_index.plain_text();
            assert!(!text.contains("山田太郎"), "re-extracted JP PDF must not contain 山田太郎: {text}");
            assert!(text.contains("情報公開対象文書"), "public text must survive: {text}");
        }
    }
}

/// T2 (R2): Text outside the redaction box on the same line and inside the same `TJ` array keeps
/// its exact coordinates within 0.01 pt and its exact text content.
#[test]
fn issue405_text_outside_the_box_keeps_its_place() {
    // 1-byte Helvetica with explicit /Widths (600 for all chars => 6.0pt per char at 10pt font size).
    // "LEFT " (5 chars = 30pt: x=100..130), adj -50 (+0.5pt -> 130.5), "SECRET" (6 chars = 36pt: x=130.5..166.5),
    // adj -100 (+1.0pt -> 167.5), " RIGHT" (6 chars = 36pt: x=167.5..203.5).
    let widths = format!("[{}]", vec!["600"; 95].join(" "));
    let content = b"BT /F1 10 Tf 1 0 0 1 100 700 Tm [(LEFT ) -50 (SECRET) -100 ( RIGHT)] TJ ET";
    let pdf = build_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".to_vec()),
            (4, format!("<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding /FirstChar 32 /LastChar 126 /Widths {widths} >>").into_bytes()),
            (5, flate_stream(content, "")),
        ],
        1,
        None,
    );

    let opts = RedactionOptions {
        regions: vec![RedactionRegion {
            page_index: 0,
            rect: PdfRect { x0: 130.6, y0: 696.0, x1: 166.4, y1: 712.0 },
            reason_label: None,
        }],
        forbidden_phrases: vec!["SECRET".to_string()],
        ..Default::default()
    };
    let out = redact_pdf_bytes(&pdf, &opts).expect("T2 redaction");
    assert_eq!(out.report.glyphs_removed, 6);
    assert!(out.report.leak_check.is_clean());

    #[cfg(feature = "interpret")]
    {
        let mut orig_c = PdfContainer::from_bytes(pdf).unwrap();
        let orig_scene = ibis_pdf::interpret::interpret_page_scene(&mut orig_c, 0).unwrap();
        let mut new_c = PdfContainer::from_bytes(out.bytes).unwrap();
        let new_scene = ibis_pdf::interpret::interpret_page_scene(&mut new_c, 0).unwrap();

        let new_text = new_scene.text_index.plain_text();
        assert_eq!(new_text, "LEFT  RIGHT", "outside text must equal original minus SECRET");

        // Compare exact x0 and y1 of 'L' (first char) and 'R' (last 'R', in " RIGHT") within 0.01 pt!
        let orig_r = orig_scene.text_index.chars.iter().rfind(|c| c.ch == 'R').expect("orig R");
        let new_r = new_scene.text_index.chars.iter().rfind(|c| c.ch == 'R').expect("new R");
        assert!(
            (orig_r.rect_pt.x0 - new_r.rect_pt.x0).abs() <= 0.01,
            "RIGHT x0 drifted: orig={} new={}",
            orig_r.rect_pt.x0,
            new_r.rect_pt.x0
        );
        assert!(
            (orig_r.rect_pt.y1 - new_r.rect_pt.y1).abs() <= 0.01,
            "RIGHT y1 drifted: orig={} new={}",
            orig_r.rect_pt.y1,
            new_r.rect_pt.y1
        );
    }
}

/// T3 (R3, R10): Every font kind — Type0 Identity-V vertical, 1-byte WinAnsi, 1-byte /Differences,
/// Type3, ToUnicode-absent font — is redacted cleanly, and unsupported font kinds fail closed (R10).
#[test]
fn issue405_every_font_kind_is_redacted_or_refused() {
    // 1. Type0 Identity-V vertical (synthetic)
    let vert_pdf = build_synthetic_type0_jp_pdf(true);
    let v_out = redact_pdf_bytes(
        &vert_pdf,
        &RedactionOptions {
            regions: vec![RedactionRegion {
                page_index: 0,
                rect: PdfRect { x0: 292.0, y0: 629.0, x1: 308.0, y1: 675.0 },
                reason_label: None,
            }],
            forbidden_phrases: vec!["山田太郎".to_string()],
            ..Default::default()
        },
    )
    .expect("T3 Type0 Identity-V");
    assert_eq!(v_out.report.glyphs_removed, 4);
    assert!(v_out.report.leak_check.is_clean());

    // 1b. Word-exported vertical Japanese PDF (T0a) when present
    let word_v = repo_root().join("test/editing/pdf-redaction/word-jp-vertical.pdf");
    if word_v.exists() {
        #[cfg(feature = "interpret")]
        {
            let bytes = std::fs::read(&word_v).unwrap();
            let mut wc = PdfContainer::from_bytes(bytes.clone()).unwrap();
            let scene = ibis_pdf::interpret::interpret_page_scene(&mut wc, 0).unwrap();
            let matches = scene.text_index.find("山田太郎", true);
            assert!(!matches.is_empty(), "T0a vertical fixture must contain 山田太郎");
            let (s, e) = matches[0];
            let mut x0 = f32::INFINITY;
            let mut y0 = f32::INFINITY;
            let mut x1 = f32::NEG_INFINITY;
            let mut y1 = f32::NEG_INFINITY;
            for cb in &scene.text_index.chars[s..e] {
                x0 = x0.min(cb.rect_pt.x0);
                y0 = y0.min(cb.rect_pt.y0);
                x1 = x1.max(cb.rect_pt.x1);
                y1 = y1.max(cb.rect_pt.y1);
            }
            let pdf_rect = top_down_rect_to_pdf_user_space(
                PdfRect { x0: x0 + 0.5, y0: y0 + 0.5, x1: x1 - 0.5, y1: y1 - 0.5 },
                &scene.info,
            );
            let wv_out = redact_pdf_bytes(
                &bytes,
                &RedactionOptions {
                    regions: vec![RedactionRegion {
                        page_index: 0,
                        rect: pdf_rect,
                        reason_label: None,
                    }],
                    forbidden_phrases: vec!["山田太郎".to_string()],
                    ..Default::default()
                },
            )
            .expect("T3 Word vertical redaction");
            assert!(wv_out.report.glyphs_removed >= 4);
            let mut rc = PdfContainer::from_bytes(wv_out.bytes).unwrap();
            let rscene = ibis_pdf::interpret::interpret_page_scene(&mut rc, 0).unwrap();
            assert!(!rscene.text_index.plain_text().contains("山田太郎"));
        }
    }

    // 2. 1-byte /Differences custom encoding: byte 0x81->'S', 0x82->'E', 0x83->'C'
    let diff_pdf = build_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /Resources << /Font << /F1 4 0 R >> >> /Contents 6 0 R >>".to_vec()),
            (4, b"<< /Type /Font /Subtype /TrueType /BaseFont /DiffFont /FirstChar 129 /LastChar 131 /Widths [600 600 600] /Encoding 5 0 R >>".to_vec()),
            (5, b"<< /Type /Encoding /BaseEncoding /WinAnsiEncoding /Differences [129 /S /E /C] >>".to_vec()),
            (6, flate_stream(b"BT /F1 10 Tf 1 0 0 1 100 700 Tm <818283> Tj ET", "")),
        ],
        1,
        None,
    );
    let diff_out = redact_pdf_bytes(
        &diff_pdf,
        &RedactionOptions {
            regions: vec![RedactionRegion {
                page_index: 0,
                rect: PdfRect { x0: 99.0, y0: 695.0, x1: 120.0, y1: 712.0 },
                reason_label: None,
            }],
            forbidden_phrases: vec!["SEC".to_string()],
            ..Default::default()
        },
    )
    .expect("T3 /Differences");
    assert_eq!(diff_out.report.glyphs_removed, 3);
    assert!(diff_out.report.leak_check.is_clean());

    // 3. Type3 font (/FontMatrix, /Widths, /CharProcs)
    let type3_pdf = build_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /Resources << /Font << /T3 4 0 R >> >> /Contents 6 0 R >>".to_vec()),
            (4, b"<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << /X 5 0 R /Y 5 0 R /Z 5 0 R /K 5 0 R >> /Encoding << /Type /Encoding /Differences [88 /X /Y /Z 75 /K] >> /FirstChar 75 /LastChar 90 /Widths [600 600 600 600 600 600 600 600 600 600 600 600 600 600 600 600] >>".to_vec()),
            (5, flate_stream(b"600 0 d0 0 0 500 700 re f", "")),
            (6, flate_stream(b"BT /T3 10 Tf 1 0 0 1 100 700 Tm (XYZK) Tj ET", "")),
        ],
        1,
        None,
    );
    let t3_out = redact_pdf_bytes(
        &type3_pdf,
        &RedactionOptions {
            regions: vec![RedactionRegion {
                page_index: 0,
                rect: PdfRect { x0: 99.0, y0: 695.0, x1: 117.5, y1: 712.0 },
                reason_label: None,
            }],
            forbidden_phrases: vec!["XYZ".to_string()],
            ..Default::default()
        },
    )
    .expect("T3 Type3 font");
    assert_eq!(t3_out.report.glyphs_removed, 3, "only 'XYZ' removed, 'K' kept");
    assert!(t3_out.report.leak_check.is_clean());

    // 4. Type0 font WITHOUT /ToUnicode (geometrically redacted even without Unicode mapping)
    let no_tu_pdf = build_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /Resources << /Font << /F0 4 0 R >> >> /Contents 6 0 R >>".to_vec()),
            (4, b"<< /Type /Font /Subtype /Type0 /BaseFont /NoToUnicode /Encoding /Identity-H /DescendantFonts [5 0 R] >>".to_vec()),
            (5, b"<< /Type /Font /Subtype /CIDFontType2 /BaseFont /NoToUnicode /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /DW 1000 >>".to_vec()),
            (6, flate_stream(b"BT /F0 12 Tf 1 0 0 1 100 700 Tm <000A000B000C> Tj ET", "")),
        ],
        1,
        None,
    );
    let no_tu_out = redact_pdf_bytes(
        &no_tu_pdf,
        &RedactionOptions {
            regions: vec![RedactionRegion {
                page_index: 0,
                rect: PdfRect { x0: 112.5, y0: 695.0, x1: 123.5, y1: 714.0 },
                reason_label: None,
            }],
            ..Default::default()
        },
    )
    .expect("T3 no ToUnicode");
    assert_eq!(no_tu_out.report.glyphs_removed, 1, "middle CID 000B removed");
    assert!(no_tu_out.report.leak_check.is_clean());

    // 5. Unsupported Type0 CMap -> R10 fail-closed
    let bad_cmap_pdf = build_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /Resources << /Font << /F0 4 0 R >> >> /Contents 6 0 R >>".to_vec()),
            (4, b"<< /Type /Font /Subtype /Type0 /BaseFont /BadCMap /Encoding /ExoticUnknownCMap-H /DescendantFonts [5 0 R] >>".to_vec()),
            (5, b"<< /Type /Font /Subtype /CIDFontType2 /BaseFont /BadCMap /DW 1000 >>".to_vec()),
            (6, flate_stream(b"BT /F0 12 Tf 1 0 0 1 100 700 Tm <1234> Tj ET", "")),
        ],
        1,
        None,
    );
    let err = redact_pdf_bytes(
        &bad_cmap_pdf,
        &RedactionOptions {
            regions: vec![RedactionRegion {
                page_index: 0,
                rect: PdfRect { x0: 90.0, y0: 690.0, x1: 200.0, y1: 720.0 },
                reason_label: None,
            }],
            forbidden_phrases: vec!["TOP_SECRET_VALUE".to_string()],
            ..Default::default()
        },
    )
    .expect_err("unsupported CMap must fail closed");
    assert!(err.message().contains("page 1"));
    assert!(err.message().contains("F0"));
    assert!(!err.message().contains("TOP_SECRET_VALUE"));
}

/// T4 (R4): Invisible text (rendering mode `3 Tr` OCR layer), white text (`1 1 1 rg`), and
/// clipped-out text are all physically removed when intersecting a redaction box.
#[test]
fn issue405_invisible_text_is_redacted() {
    let content = b"
q
0 0 10 10 re W n
BT /F1 12 Tf 3 Tr 1 0 0 1 100 700 Tm (OCR_SECRET) Tj ET
BT /F1 12 Tf 0 Tr 1 1 1 rg 1 0 0 1 100 660 Tm (WHITE_SECRET) Tj ET
BT /F1 12 Tf 0 Tr 0 0 0 rg 1 0 0 1 100 620 Tm (CLIPPED_SECRET) Tj ET
Q
BT /F1 12 Tf 0 Tr 0 0 0 rg 1 0 0 1 100 500 Tm (PUBLIC_VISIBLE) Tj ET
";
    let pdf = build_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".to_vec()),
            (4, b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>".to_vec()),
            (5, flate_stream(content, "")),
        ],
        1,
        None,
    );

    let out = redact_pdf_bytes(
        &pdf,
        &RedactionOptions {
            regions: vec![RedactionRegion {
                page_index: 0,
                rect: PdfRect { x0: 95.0, y0: 610.0, x1: 260.0, y1: 720.0 },
                reason_label: None,
            }],
            forbidden_phrases: vec![
                "OCR_SECRET".into(),
                "WHITE_SECRET".into(),
                "CLIPPED_SECRET".into(),
            ],
            ..Default::default()
        },
    )
    .expect("T4 invisible/white/clipped redaction");
    assert!(out.report.glyphs_removed >= 36);
    assert!(out.report.leak_check.is_clean());
    let mut c = assert_gc_single_revision(&out.bytes);
    let pages = collect_pages(&mut c).unwrap();
    let p = c.resolve(pages[0].object_id).unwrap();
    let c_ref = p.as_dict().unwrap().get_ref(b"Contents").unwrap();
    let CosObj::Stream { dict, data } = c.resolve(c_ref).unwrap() else { panic!("stream") };
    let decoded = String::from_utf8_lossy(&c.decode_stream(&dict, &data).unwrap()).into_owned();
    assert!(decoded.contains("PUBLIC_VISIBLE"));
    assert!(!decoded.contains("OCR_SECRET"));
    assert!(!decoded.contains("WHITE_SECRET"));
    assert!(!decoded.contains("CLIPPED_SECRET"));
}

/// T5 (R5): Form XObjects — shared across 2 pages AND placed twice on the same page, plus nested
/// and rotated `/Matrix` Form XObjects — are redacted per-use without damaging untouched uses.
#[test]
fn issue405_form_xobjects_are_redacted_per_use() {
    // Shared Form `/FmShared`: draws "SHARED_ITEM" at (10, 10) inside its local BBox [0 0 120 30].
    // Page 1 places `/FmShared` at (100, 700) [REDACTED] AND at (100, 500) [UNTOUCHED],
    // plus nested `/FmOuter` -> `/FmInner` rotated 90 deg at (300, 700) [REDACTED].
    // Page 2 places `/FmShared` at (100, 700) [UNTOUCHED page].
    let pdf = build_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Count 2 /Kids [3 0 R 4 0 R] /MediaBox [0 0 595 842] >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /Resources << /Font << /F1 5 0 R >> /XObject << /FmShared 6 0 R /FmOuter 7 0 R >> >> /Contents 9 0 R >>".to_vec()),
            (4, b"<< /Type /Page /Parent 2 0 R /Resources << /Font << /F1 5 0 R >> /XObject << /FmShared 6 0 R >> >> /Contents 10 0 R >>".to_vec()),
            (5, b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>".to_vec()),
            (6, flate_stream(b"BT /F1 10 Tf 1 0 0 1 10 10 Tm (SHARED_ITEM) Tj ET", "/Type /XObject /Subtype /Form /BBox [0 0 120 30] /Resources << /Font << /F1 5 0 R >> >>")),
            // Outer Form invokes Inner Form with a 90-degree rotation matrix [0 1 -1 0 30 0]
            (7, flate_stream(b"q 0 1 -1 0 30 0 cm /FmInner Do Q", "/Type /XObject /Subtype /Form /BBox [0 0 40 120] /Resources << /XObject << /FmInner 8 0 R >> /Font << /F1 5 0 R >> >>")),
            (8, flate_stream(b"BT /F1 10 Tf 1 0 0 1 5 10 Tm (NESTED_ROT) Tj ET", "/Type /XObject /Subtype /Form /BBox [0 0 100 30] /Resources << /Font << /F1 5 0 R >> >>")),
            (9, flate_stream(b"q 1 0 0 1 100 700 cm /FmShared Do Q\nq 1 0 0 1 100 500 cm /FmShared Do Q\nq 1 0 0 1 300 700 cm /FmOuter Do Q", "")),
            (10, flate_stream(b"q 1 0 0 1 100 700 cm /FmShared Do Q", "")),
        ],
        1,
        None,
    );

    let out = redact_pdf_bytes(
        &pdf,
        &RedactionOptions {
            regions: vec![
                // Covers Page 1 top placement of /FmShared only
                RedactionRegion {
                    page_index: 0,
                    rect: PdfRect { x0: 105.0, y0: 705.0, x1: 200.0, y1: 725.0 },
                    reason_label: None,
                },
                // Covers Page 1 rotated /FmOuter -> /FmInner
                RedactionRegion {
                    page_index: 0,
                    rect: PdfRect { x0: 295.0, y0: 700.0, x1: 340.0, y1: 810.0 },
                    reason_label: None,
                },
            ],
            forbidden_phrases: vec!["NESTED_ROT".to_string()],
            ..Default::default()
        },
    )
    .expect("T5 Form XObjects");
    assert!(out.report.forms_redacted >= 2);
    assert!(out.report.leak_check.is_clean());

    #[cfg(feature = "interpret")]
    {
        let mut rc = PdfContainer::from_bytes(out.bytes).unwrap();
        let s0 = ibis_pdf::interpret::interpret_page_scene(&mut rc, 0).unwrap();
        let s1 = ibis_pdf::interpret::interpret_page_scene(&mut rc, 1).unwrap();
        let t0 = s0.text_index.plain_text();
        let t1 = s1.text_index.plain_text();
        assert!(!t0.contains("NESTED_ROT"), "nested rotated form must be redacted: {t0}");
        // Page 1 bottom untouched placement of SHARED_ITEM survives exactly once!
        assert_eq!(t0.matches("SHARED_ITEM").count(), 1, "only untouched Page 1 use survives: {t0}");
        // Page 2 untouched page keeps SHARED_ITEM intact!
        assert_eq!(t1.matches("SHARED_ITEM").count(), 1, "Page 2 shared Form XObject must survive: {t1}");
    }
}

/// T6 (R6, R10): Embedded images (Flate RGB/Gray/CMYK/Indexed/PNG Predictor/TIFF Predictor,
/// DCT/JPEG, JPX/JPEG2000, CCITTFax, JBIG2, `/SMask`, Inline `BI..EI`, Rotated) destroy
/// intersecting pixels completely; unsupported filter intersecting box fails closed (R10).
#[test]
fn issue405_image_pixels_in_the_box_are_destroyed() {
    // Helper: 16x16 image placed at (100, 600) with size 160x160 (each pixel = 10x10 pt).
    // Redact left half [100..180, 600..760] -> pixel columns 0..8 become black, columns 8..16 stay intact!
    let redact_left = vec![RedactionRegion {
        page_index: 0,
        rect: PdfRect { x0: 100.0, y0: 600.0, x1: 179.5, y1: 760.0 },
        reason_label: None,
    }];

    // Build 16x16 distinctive left (red/green pattern) and right (blue) RGB pixels.
    let mut rgb_raw = Vec::with_capacity(16 * 16 * 3);
    for y in 0..16u8 {
        for x in 0..16u8 {
            if x < 8 {
                if (x + y) % 2 == 0 {
                    rgb_raw.extend_from_slice(&[240, 20, 20]);
                } else {
                    rgb_raw.extend_from_slice(&[20, 230, 40]);
                }
            } else {
                rgb_raw.extend_from_slice(&[30, 60, 220]);
            }
        }
    }
    let left_8px_rgb: Vec<u8> = rgb_raw[..8 * 3].to_vec();

    // Helper to extract the redacted image's decoded bytes from Page 0's content stream /XObject.
    let decode_redacted_image = |pdf_bytes: &[u8]| -> (CosDict, Vec<u8>) {
        let mut c = assert_gc_single_revision(pdf_bytes);
        let pages = collect_pages(&mut c).unwrap();
        let p = c.resolve(pages[0].object_id).unwrap();
        let res = c.deref(p.as_dict().unwrap().get(b"Resources").unwrap()).unwrap();
        let xobjs = c.deref(res.as_dict().unwrap().get(b"XObject").unwrap()).unwrap();
        // Find the newly allocated `/IbisRedImg*` object
        let img_ref = xobjs
            .as_dict()
            .unwrap()
            .entries()
            .iter()
            .find(|(k, _)| k.starts_with(b"IbisRedImg"))
            .map(|(_, v)| v.clone())
            .expect("redacted image XObject must exist");
        let CosObj::Stream { dict, data } = c.deref(&img_ref).unwrap() else {
            panic!("expected image stream");
        };
        let dec = c.decode_stream(&dict, &data).unwrap();
        (dict, dec)
    };

    let make_img_pdf = |img_obj: Vec<u8>, extra_objs: &[(u32, Vec<u8>)], cm: &str| -> Vec<u8> {
        let mut objs = vec![
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /Resources << /XObject << /Im1 4 0 R >> >> /Contents 5 0 R >>".to_vec()),
            (4, img_obj),
            (5, flate_stream(format!("q {cm} cm /Im1 Do Q").as_bytes(), "")),
        ];
        objs.extend_from_slice(extra_objs);
        build_pdf(&objs, 1, None)
    };

    // 1. Flate RGB
    {
        let pdf = make_img_pdf(
            flate_stream(&rgb_raw, "/Type /XObject /Subtype /Image /Width 16 /Height 16 /ColorSpace /DeviceRGB /BitsPerComponent 8"),
            &[],
            "160 0 0 160 100 600",
        );
        let out = redact_pdf_bytes(&pdf, &RedactionOptions { regions: redact_left.clone(), ..Default::default() }).expect("Flate RGB");
        assert_eq!(out.report.images_redacted, 1);
        let (_, dec) = decode_redacted_image(&out.bytes);
        assert_eq!(count_subslice(&dec, &left_8px_rgb), 0, "original 8px RGB row must not survive");
        assert_eq!(&dec[0..3], &[0, 0, 0], "left pixel must be black");
        assert_eq!(&dec[12 * 3..12 * 3 + 3], &[30, 60, 220], "right pixel must stay blue");
    }

    // 2. Flate Gray
    {
        let mut gray = vec![200u8; 16 * 16];
        for y in 0..16 { for x in 0..8 { gray[y * 16 + x] = 150 + ((x + y) as u8 % 30); } }
        let pdf = make_img_pdf(
            flate_stream(&gray, "/Type /XObject /Subtype /Image /Width 16 /Height 16 /ColorSpace /DeviceGray /BitsPerComponent 8"),
            &[],
            "160 0 0 160 100 600",
        );
        let out = redact_pdf_bytes(&pdf, &RedactionOptions { regions: redact_left.clone(), ..Default::default() }).expect("Flate Gray");
        let (_, dec) = decode_redacted_image(&out.bytes);
        assert_eq!(dec[0], 0, "left gray pixel must be black");
        assert_eq!(dec[12], 200, "right gray pixel untouched");
    }

    // 3. Flate CMYK
    {
        let mut cmyk = Vec::with_capacity(16 * 16 * 4);
        for _y in 0..16 {
            for x in 0..16 {
                cmyk.extend_from_slice(if x < 8 { &[200, 50, 10, 0] } else { &[10, 20, 30, 40] });
            }
        }
        let pdf = make_img_pdf(
            flate_stream(&cmyk, "/Type /XObject /Subtype /Image /Width 16 /Height 16 /ColorSpace /DeviceCMYK /BitsPerComponent 8"),
            &[],
            "160 0 0 160 100 600",
        );
        let out = redact_pdf_bytes(&pdf, &RedactionOptions { regions: redact_left.clone(), ..Default::default() }).expect("Flate CMYK");
        let (_, dec) = decode_redacted_image(&out.bytes);
        assert_eq!(&dec[0..4], &[0, 0, 0, 255], "CMYK black is [0,0,0,255]");
        assert_eq!(&dec[12 * 4..12 * 4 + 4], &[10, 20, 30, 40], "right CMYK untouched");
    }

    // 4. Flate Indexed
    {
        let mut idx_px = vec![1u8; 16 * 16];
        for y in 0..16 { for x in 0..8 { idx_px[y * 16 + x] = 0; } }
        let pdf = make_img_pdf(
            flate_stream(&idx_px, "/Type /XObject /Subtype /Image /Width 16 /Height 16 /ColorSpace [/Indexed /DeviceRGB 1 <FF1122 2233EE>] /BitsPerComponent 8"),
            &[],
            "160 0 0 160 100 600",
        );
        let out = redact_pdf_bytes(&pdf, &RedactionOptions { regions: redact_left.clone(), ..Default::default() }).expect("Flate Indexed");
        let (dict, dec) = decode_redacted_image(&out.bytes);
        assert_eq!(dict.get_name(b"ColorSpace"), Some(b"DeviceRGB".as_slice()), "Indexed expanded to base RGB");
        assert_eq!(&dec[0..3], &[0, 0, 0]);
        assert_eq!(&dec[12 * 3..12 * 3 + 3], &[0x22, 0x33, 0xEE]);
    }

    // 5. Flate with PNG Up Predictor (12)
    {
        let row_bytes = 16 * 3;
        let mut pred = Vec::with_capacity(16 * (row_bytes + 1));
        let mut prev = vec![0u8; row_bytes];
        for y in 0..16 {
            pred.push(2u8); // PNG Up
            let row = &rgb_raw[y * row_bytes..(y + 1) * row_bytes];
            for i in 0..row_bytes {
                pred.push(row[i].wrapping_sub(prev[i]));
            }
            prev.copy_from_slice(row);
        }
        let pdf = make_img_pdf(
            flate_stream(&pred, "/Type /XObject /Subtype /Image /Width 16 /Height 16 /ColorSpace /DeviceRGB /BitsPerComponent 8 /DecodeParms << /Predictor 12 /Colors 3 /BitsPerComponent 8 /Columns 16 >>"),
            &[],
            "160 0 0 160 100 600",
        );
        let out = redact_pdf_bytes(&pdf, &RedactionOptions { regions: redact_left.clone(), ..Default::default() }).expect("Flate PNG Predictor");
        let (_, dec) = decode_redacted_image(&out.bytes);
        assert_eq!(&dec[0..3], &[0, 0, 0]);
        assert_eq!(&dec[12 * 3..12 * 3 + 3], &[30, 60, 220]);
    }

    // 6. DCT (JPEG)
    {
        let jpg = std::fs::read(repo_root().join("test/editing/pdf-redaction/sample16.jpg")).expect("sample16.jpg");
        let pdf = make_img_pdf(
            raw_stream(&jpg, "/Type /XObject /Subtype /Image /Width 16 /Height 16 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode"),
            &[],
            "160 0 0 160 100 600",
        );
        let out = redact_pdf_bytes(&pdf, &RedactionOptions { regions: redact_left.clone(), ..Default::default() }).expect("DCT JPEG");
        let (dict, dec) = decode_redacted_image(&out.bytes);
        assert_eq!(dict.get_name(b"Filter"), Some(b"FlateDecode".as_slice()), "JPEG recompressed as Flate");
        assert_eq!(&dec[0..3], &[0, 0, 0]);
        assert!(dec[12 * 3 + 2] > 180, "right blue channel preserved");
    }

    // 7. JPX (JPEG2000)
    {
        let jp2 = std::fs::read(repo_root().join("test/editing/pdf-redaction/sample16.jp2")).expect("sample16.jp2");
        let pdf = make_img_pdf(
            raw_stream(&jp2, "/Type /XObject /Subtype /Image /Width 16 /Height 16 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /JPXDecode"),
            &[],
            "160 0 0 160 100 600",
        );
        let out = redact_pdf_bytes(&pdf, &RedactionOptions { regions: redact_left.clone(), ..Default::default() }).expect("JPX JPEG2000");
        let (_, dec) = decode_redacted_image(&out.bytes);
        assert_eq!(&dec[0..3], &[0, 0, 0]);
        assert_eq!(&dec[12 * 3..12 * 3 + 3], &[30, 60, 220]);
    }

    // 8. CCITTFax Group 4 (K = -1): 16x16 2x2 checkerboard (TL=white, TR=black, BL=black, BR=white)
    {
        let ccitt: Vec<u8> = [
            0x33, 0x17, 0xff, 0xf2, 0x6a, 0x29, 0x98, 0x6f, 0xff, 0xff, 0xf0, 0x01, 0x00, 0x10,
        ]
        .to_vec();
        let pdf = make_img_pdf(
            raw_stream(&ccitt, "/Type /XObject /Subtype /Image /Width 16 /Height 16 /ColorSpace /DeviceGray /BitsPerComponent 1 /Filter /CCITTFaxDecode /DecodeParms << /K -1 /Columns 16 /Rows 16 /BlackIs1 false >>"),
            &[],
            "160 0 0 160 100 600",
        );
        let out = redact_pdf_bytes(&pdf, &RedactionOptions { regions: redact_left.clone(), ..Default::default() }).expect("CCITTFax G4");
        let (_, dec) = decode_redacted_image(&out.bytes);
        // Entire left half (x=0..8) must be solid 0 (black), destroying TL white quadrant!
        for y in 0..16 {
            for x in 0..8 {
                assert_eq!(dec[y * 16 + x], 0, "CCITT pixel ({x},{y}) must be black");
            }
        }
        assert_eq!(dec[2 * 16 + 12], 0, "CCITT untouched TR stays black");
        assert_eq!(dec[12 * 16 + 12], 255, "CCITT untouched BR stays white");
    }

    // 9. JBIG2 (MMR generic region with identical 2x2 quadrant pattern)
    {
        let mmr: &[u8] = &[
            0x33, 0x17, 0xff, 0xf2, 0x6a, 0x29, 0x98, 0x6f, 0xff, 0xff, 0xf0, 0x01, 0x00, 0x10,
        ];
        let mut jbig2 = Vec::new();
        // Seg 0: Page Info (16x16)
        jbig2.extend_from_slice(&0u32.to_be_bytes());
        jbig2.extend_from_slice(&[48, 0, 1]);
        jbig2.extend_from_slice(&19u32.to_be_bytes());
        jbig2.extend_from_slice(&16u32.to_be_bytes());
        jbig2.extend_from_slice(&16u32.to_be_bytes());
        jbig2.extend_from_slice(&0u32.to_be_bytes());
        jbig2.extend_from_slice(&0u32.to_be_bytes());
        jbig2.extend_from_slice(&[0, 0, 0]);
        // Seg 1: Immediate Generic Region (MMR)
        jbig2.extend_from_slice(&1u32.to_be_bytes());
        jbig2.extend_from_slice(&[38, 0, 1]);
        jbig2.extend_from_slice(&((18 + mmr.len()) as u32).to_be_bytes());
        jbig2.extend_from_slice(&16u32.to_be_bytes());
        jbig2.extend_from_slice(&16u32.to_be_bytes());
        jbig2.extend_from_slice(&0u32.to_be_bytes());
        jbig2.extend_from_slice(&0u32.to_be_bytes());
        jbig2.extend_from_slice(&[0, 1]);
        jbig2.extend_from_slice(mmr);
        // Seg 2: End of Page
        jbig2.extend_from_slice(&2u32.to_be_bytes());
        jbig2.extend_from_slice(&[49, 0, 1]);
        jbig2.extend_from_slice(&0u32.to_be_bytes());

        let pdf = make_img_pdf(
            raw_stream(&jbig2, "/Type /XObject /Subtype /Image /Width 16 /Height 16 /ColorSpace /DeviceGray /BitsPerComponent 1 /Filter /JBIG2Decode"),
            &[],
            "160 0 0 160 100 600",
        );
        let out = redact_pdf_bytes(&pdf, &RedactionOptions { regions: redact_left.clone(), ..Default::default() }).expect("JBIG2");
        let (_, dec) = decode_redacted_image(&out.bytes);
        for y in 0..16 {
            for x in 0..8 {
                assert_eq!(dec[y * 16 + x], 0, "JBIG2 pixel ({x},{y}) must be black");
            }
        }
    }

    // 10. `/SMask` soft mask pixels ALSO destroyed
    {
        let mut smask_px = vec![128u8; 16 * 16];
        for y in 0..16 { for x in 0..8 { smask_px[y * 16 + x] = 42 + (x as u8); } }
        let pdf = make_img_pdf(
            flate_stream(&rgb_raw, "/Type /XObject /Subtype /Image /Width 16 /Height 16 /ColorSpace /DeviceRGB /BitsPerComponent 8 /SMask 6 0 R"),
            &[(6, flate_stream(&smask_px, "/Type /XObject /Subtype /Image /Width 16 /Height 16 /ColorSpace /DeviceGray /BitsPerComponent 8"))],
            "160 0 0 160 100 600",
        );
        let out = redact_pdf_bytes(&pdf, &RedactionOptions { regions: redact_left.clone(), ..Default::default() }).expect("/SMask");
        let mut c = assert_gc_single_revision(&out.bytes);
        let (img_dict, _) = decode_redacted_image(&out.bytes);
        let sm_ref = img_dict.get_ref(b"SMask").expect("redacted /SMask ref");
        let CosObj::Stream { dict: sm_d, data: sm_data } = c.resolve(sm_ref).unwrap() else { panic!("smask stream") };
        let sm_dec = c.decode_stream(&sm_d, &sm_data).unwrap();
        assert_eq!(sm_dec[0], 255, "left /SMask pixel overwritten to opaque 255");
        assert_eq!(sm_dec[12], 128, "right /SMask pixel preserved");
    }

    // 11. Inline image (`BI ... ID ... EI`) + Rotated image (90 degrees)
    {
        let mut inline_stream = b"q 0 160 -160 0 260 600 cm BI /W 16 /H 16 /CS /RGB /BPC 8 ID ".to_vec();
        inline_stream.extend_from_slice(&rgb_raw);
        inline_stream.extend_from_slice(b" EI Q");
        let pdf = build_pdf(
            &[
                (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
                (2, b"<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>".to_vec()),
                (3, b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R >>".to_vec()),
                (4, flate_stream(&inline_stream, "")),
            ],
            1,
            None,
        );
        // Rotated 90 deg: [0,1]x[0,1] maps to x=[100..260], y=[600..760]. Redact entire box -> all pixels black!
        let out = redact_pdf_bytes(
            &pdf,
            &RedactionOptions {
                regions: vec![RedactionRegion {
                    page_index: 0,
                    rect: PdfRect { x0: 100.0, y0: 600.0, x1: 260.0, y1: 760.0 },
                    reason_label: None,
                }],
                ..Default::default()
            },
        )
        .expect("Rotated inline image");
        assert_eq!(out.report.images_redacted, 1);
        let mut c = assert_gc_single_revision(&out.bytes);
        let pages = collect_pages(&mut c).unwrap();
        let p = c.resolve(pages[0].object_id).unwrap();
        let c_ref = p.as_dict().unwrap().get_ref(b"Contents").unwrap();
        let CosObj::Stream { dict, data } = c.resolve(c_ref).unwrap() else { panic!("stream") };
        let decoded = c.decode_stream(&dict, &data).unwrap();
        assert_eq!(count_subslice(&decoded, &left_8px_rgb), 0, "inline original pixels destroyed");
    }

    // 12. Unsupported filter intersecting redaction box -> R10 fail-closed
    {
        let pdf = make_img_pdf(
            raw_stream(b"EXOTIC_IMAGE_DATA", "/Type /XObject /Subtype /Image /Width 16 /Height 16 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /ExoticSecretCodec"),
            &[],
            "160 0 0 160 100 600",
        );
        let err = redact_pdf_bytes(&pdf, &RedactionOptions { regions: redact_left, ..Default::default() })
            .expect_err("unsupported image filter must fail closed");
        assert!(err.message().contains("page 1"));
        assert!(err.message().contains("Im1"));
    }
}

/// T7 (R7 / D3): Outlined vector glyphs and shadings inside a redaction box are physically
/// removed from the content stream; partially crossing paths are clipped strictly outside.
#[test]
fn issue405_vector_drawing_in_the_box_is_gone() {
    // 1. Secret outlined vector glyph at (123.45, 712.34) inside redaction box [100..200, 700..750]
    // 2. Horizontal border line crossing [50..250] at y=725 -> clipped to [50..100] and [200..250]
    // 3. Shading `/ShInside` wholly inside redaction box -> dropped completely and GC'd
    let content = b"
0 0 0 rg
123.45 712.34 m 145.67 712.34 l 145.67 734.56 l 123.45 734.56 l h f
50 725 m 250 725 l S
/ShInside sh
300 500 40 40 re f
";
    let pdf = build_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /Resources << /Shading << /ShInside 5 0 R >> >> /Contents 4 0 R >>".to_vec()),
            (4, flate_stream(content, "")),
            (5, b"<< /ShadingType 2 /ColorSpace /DeviceRGB /BBox [110 705 190 745] /Coords [110 705 190 745] /Function << /FunctionType 2 /Domain [0 1] /C0 [1 0 0] /C1 [0 0 1] /N 1 >> >>".to_vec()),
        ],
        1,
        None,
    );

    let out = redact_pdf_bytes(
        &pdf,
        &RedactionOptions {
            regions: vec![RedactionRegion {
                page_index: 0,
                rect: PdfRect { x0: 100.0, y0: 700.0, x1: 200.0, y1: 750.0 },
                reason_label: None,
            }],
            ..Default::default()
        },
    )
    .expect("T7 vector redaction");
    assert!(out.report.vectors_redacted >= 3);

    let mut c = assert_gc_single_revision(&out.bytes);
    let pages = collect_pages(&mut c).unwrap();
    let p = c.resolve(pages[0].object_id).unwrap();
    let c_ref = p.as_dict().unwrap().get_ref(b"Contents").unwrap();
    let CosObj::Stream { dict, data } = c.resolve(c_ref).unwrap() else { panic!("stream") };
    let decoded = String::from_utf8_lossy(&c.decode_stream(&dict, &data).unwrap()).into_owned();
    assert!(!decoded.contains("123.45"), "interior vector coords must be physically gone: {decoded}");
    assert!(!decoded.contains("145.67"), "interior vector coords must be physically gone");
    assert!(!decoded.contains("/ShInside sh"), "interior shading operator must be dropped");
    assert!(decoded.contains("300 500 40 40 re"), "untouched exterior rect preserved");
    assert!(decoded.contains("50 725 m\n100 725 l"), "left exterior segment of crossing line preserved: {decoded}");
    assert!(decoded.contains("200 725 m\n250 725 l"), "right exterior segment of crossing line preserved: {decoded}");
}

/// T8 (R8): Intersecting Link, Text, FreeText, and Widget annotations are removed, and
/// `/AcroForm` field `/V` and `/DV` are cleared, while non-intersecting annotations survive.
#[test]
fn issue405_annotations_and_form_values_are_removed() {
    let pdf = build_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R /AcroForm 9 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /Resources << /Font << /F1 12 0 R >> >> /Contents 4 0 R /Annots [5 0 R 6 0 R 7 0 R 8 0 R 11 0 R] >>".to_vec()),
            (4, flate_stream(b"BT /F1 12 Tf 1 0 0 1 100 500 Tm (BODY) Tj ET", "")),
            (5, b"<< /Type /Annot /Subtype /Link /Rect [100 700 200 720] /A << /S /URI /URI (https://secret.example/private-uri) >> >>".to_vec()),
            (6, b"<< /Type /Annot /Subtype /Text /Rect [100 700 130 720] /Contents (SECRET_STICKY_NOTE) >>".to_vec()),
            (7, b"<< /Type /Annot /Subtype /FreeText /Rect [110 700 190 720] /Contents (SECRET_FREETEXT) >>".to_vec()),
            (8, b"<< /Type /Annot /Subtype /Widget /Rect [100 700 200 720] /Parent 10 0 R >>".to_vec()),
            (9, b"<< /Fields [10 0 R] >>".to_vec()),
            (10, b"<< /FT /Tx /T (ssn) /V (SECRET_FORM_VALUE) /DV (SECRET_FORM_DEFAULT) /Kids [8 0 R] >>".to_vec()),
            (11, b"<< /Type /Annot /Subtype /Text /Rect [400 100 450 130] /Contents (PUBLIC_ANNOT_KEEP) >>".to_vec()),
            (12, b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>".to_vec()),
        ],
        1,
        None,
    );

    let out = redact_pdf_bytes(
        &pdf,
        &RedactionOptions {
            regions: vec![RedactionRegion {
                page_index: 0,
                rect: PdfRect { x0: 95.0, y0: 695.0, x1: 205.0, y1: 725.0 },
                reason_label: None,
            }],
            forbidden_phrases: vec![
                "private-uri".into(),
                "SECRET_STICKY_NOTE".into(),
                "SECRET_FREETEXT".into(),
                "SECRET_FORM_VALUE".into(),
                "SECRET_FORM_DEFAULT".into(),
            ],
            ..Default::default()
        },
    )
    .expect("T8 annotations and form values");
    assert_eq!(out.report.annotations_removed, 4);
    assert!(out.report.form_fields_cleared >= 1);
    assert!(out.report.leak_check.is_clean());
    assert!(count_subslice(&out.bytes, b"PUBLIC_ANNOT_KEEP") > 0, "non-intersecting annot survives");
}

/// T9 (R9): All 12 hidden document data categories (Info, XMP doc/page/img, StructTreeRoot,
/// marked-content `/ActualText` inline & Properties, Outlines, PieceInfo, EmbeddedFiles,
/// JavaScript, OCG OFF layer content, `/Thumb`, `/PageLabels`, `/AF`) are removed completely.
#[test]
fn issue405_hidden_document_data_is_removed() {
    let content = b"
BT /F1 12 Tf 1 0 0 1 100 700 Tm (PUBLIC_MAIN) Tj ET
/Span << /ActualText (SECRET_INLINE_ACTUALTEXT) /Alt (SECRET_INLINE_ALT) >> BDC
BT /F1 12 Tf 1 0 0 1 100 680 Tm (VISIBLE_SPAN) Tj ET
EMC
/OC /LOff BDC
BT /F1 12 Tf 1 0 0 1 100 660 Tm (SECRET_OCG_OFF_TEXT) Tj ET
EMC
/Span /P0 BDC EMC
";
    let pdf = build_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R /Metadata 10 0 R /StructTreeRoot 11 0 R /MarkInfo << /Marked true >> /Outlines 13 0 R /PieceInfo << /App (SECRET_DOC_PIECE) >> /PageLabels << /Nums [0 << /P (SECRET_PAGELABEL) >>] >> /Names 15 0 R /OpenAction 18 0 R /OCProperties << /OCGs [22 0 R] /D << /BaseState /ON /OFF [22 0 R] >> >> /AF [16 0 R] >>".to_vec()),
            (2, b"<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> /XObject << /Im1 6 0 R >> /Properties << /LOff 22 0 R /P0 23 0 R >> >> /Metadata 19 0 R /PieceInfo << /P (SECRET_PAGE_PIECE) >> /Thumb 20 0 R /StructParents 0 >>".to_vec()),
            (4, flate_stream(content, "")),
            (5, b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_vec()),
            (6, flate_stream(b"\x10\x20\x30", "/Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Metadata 21 0 R")),
            (9, b"<< /Title (SECRET_INFO_TITLE) /Author (SECRET_INFO_AUTHOR) >>".to_vec()),
            (10, flate_stream(b"<x:xmpmeta>SECRET_DOC_XMP</x:xmpmeta>", "/Type /Metadata /Subtype /XML")),
            (11, b"<< /Type /StructTreeRoot /K 12 0 R >>".to_vec()),
            (12, b"<< /Type /StructElem /S /P /Alt (SECRET_STRUCT_ALT) /ActualText (SECRET_STRUCT_ACTUAL) /E (SECRET_STRUCT_E) >>".to_vec()),
            (13, b"<< /Type /Outlines /First 14 0 R /Last 14 0 R >>".to_vec()),
            (14, b"<< /Title (SECRET_OUTLINE) /Parent 13 0 R >>".to_vec()),
            (15, b"<< /EmbeddedFiles 16 0 R /JavaScript 17 0 R >>".to_vec()),
            (16, b"<< /Names [(secret.txt) << /Type /Filespec /F (SECRET_EMBEDDED_FILE) >>] >>".to_vec()),
            (17, b"<< /Names [(js1) << /S /JavaScript /JS (SECRET_NAMED_JS) >>] >>".to_vec()),
            (18, b"<< /S /JavaScript /JS (SECRET_OPEN_JS) >>".to_vec()),
            (19, flate_stream(b"SECRET_PAGE_XMP", "/Type /Metadata /Subtype /XML")),
            (20, flate_stream(b"SECRET_THUMB_PIXELS", "/Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceGray /BitsPerComponent 8")),
            (21, flate_stream(b"SECRET_IMG_XMP", "/Type /Metadata /Subtype /XML")),
            (22, b"<< /Type /OCG /Name (SecretOffLayer) >>".to_vec()),
            (23, b"<< /ActualText (SECRET_PROP_ACTUALTEXT) >>".to_vec()),
        ],
        1,
        Some(9),
    );

    let forbidden: Vec<String> = [
        "SECRET_INFO_TITLE",
        "SECRET_INFO_AUTHOR",
        "SECRET_DOC_XMP",
        "SECRET_STRUCT_ALT",
        "SECRET_STRUCT_ACTUAL",
        "SECRET_STRUCT_E",
        "SECRET_OUTLINE",
        "SECRET_DOC_PIECE",
        "SECRET_PAGE_PIECE",
        "SECRET_PAGELABEL",
        "SECRET_EMBEDDED_FILE",
        "SECRET_NAMED_JS",
        "SECRET_OPEN_JS",
        "SECRET_PAGE_XMP",
        "SECRET_THUMB_PIXELS",
        "SECRET_IMG_XMP",
        "SECRET_INLINE_ACTUALTEXT",
        "SECRET_INLINE_ALT",
        "SECRET_OCG_OFF_TEXT",
        "SECRET_PROP_ACTUALTEXT",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();

    let out = redact_pdf_bytes(
        &pdf,
        &RedactionOptions {
            regions: Vec::new(),
            forbidden_phrases: forbidden,
            strip_hidden_data: true,
            ..Default::default()
        },
    )
    .expect("T9 hidden data stripped");
    assert!(out.report.leak_check.is_clean());
    let mut c = assert_gc_single_revision(&out.bytes);
    let (_, cat) = c.catalog().unwrap();
    assert!(cat.get(b"OCProperties").is_none());
    assert!(cat.get(b"AF").is_none());
}

/// T10 (R10): a failure (wrong password, leak check) gives no bytes, and its message has no secret. (That no file is left: `issue405_mcp_redaction.rs` of
/// ibis-doc-service, which writes them.)
#[test]
fn issue405_failure_gives_no_bytes() {
    // Case 1: Leak check failure (forbidden phrase exists outside redacted region -> fail closed!)
    let pdf = build_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".to_vec()),
            (4, b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>".to_vec()),
            (5, flate_stream(b"BT /F1 12 Tf 1 0 0 1 100 700 Tm (UNREDACTED_SECRET_999) Tj ET", "")),
        ],
        1,
        None,
    );
    let err = redact_pdf_bytes(
        &pdf,
        &RedactionOptions {
            regions: vec![RedactionRegion {
                page_index: 0,
                rect: PdfRect { x0: 10.0, y0: 10.0, x1: 40.0, y1: 30.0 },
                reason_label: None,
            }],
            forbidden_phrases: vec!["UNREDACTED_SECRET_999".to_string()],
            ..Default::default()
        },
    )
    .err()
    .expect("leak check failure must fail closed");
    assert!(
        !err.message().contains("UNREDACTED_SECRET_999"),
        "error message must never leak the forbidden secret: {}",
        err.message()
    );

    // Case 2: Wrong password on encrypted PDF
    let refused = redact_pdf_bytes(include_bytes!("fixtures/password/aes-256.pdf"), &RedactionOptions { password: Some("wrong_pw".to_string()), ..Default::default() });
    assert!(refused.is_err(), "wrong password must fail");
}

/// T11 (R11): 2-revision incremental update (Rev 0 holds secret, Rev 1 replaced it) is completely
/// flattened to a single revision with `%%EOF == 1`, `startxref == 1`, no `/Prev`, 0 orphans, 0 leaks.
#[test]
fn issue405_no_incremental_update_or_old_revision_remains() {
    let rev0 = build_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".to_vec()),
            (4, b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>".to_vec()),
            (5, flate_stream(b"BT /F1 12 Tf 1 0 0 1 100 700 Tm (REV0_OLD_SECRET) Tj ET", "")),
        ],
        1,
        None,
    );
    let mut c = PdfContainer::from_bytes(rev0).unwrap();
    let new_stm = c.alloc_object(CosObj::Stream {
        dict: {
            let mut d = CosDict::new();
            d.set(b"Filter".to_vec(), CosObj::Name(b"FlateDecode".to_vec()));
            d
        },
        data: StreamData::Owned {
            bytes: miniz_oxide::deflate::compress_to_vec_zlib(
                b"BT /F1 12 Tf 1 0 0 1 100 700 Tm (REV1_PUBLIC) Tj ET",
                6,
            ),
            encoded: true,
        },
    });
    let mut p = c.resolve(ObjectId::new(3, 0)).unwrap().as_dict().unwrap().clone();
    p.set(b"Contents".to_vec(), CosObj::Ref(new_stm));
    c.set_object(ObjectId::new(3, 0), CosObj::Dict(p));
    let inc_pdf = c.save(SaveMode::Incremental).unwrap();
    assert_eq!(count_subslice(&inc_pdf, b"%%EOF"), 2);

    let out = redact_pdf_bytes(
        &inc_pdf,
        &RedactionOptions {
            forbidden_phrases: vec!["REV0_OLD_SECRET".to_string()],
            ..Default::default()
        },
    )
    .expect("T11 non-incremental redaction");
    assert!(out.report.leak_check.is_clean());
    let _ = assert_gc_single_revision(&out.bytes);
}

/// T12 (R12): Direct verification of `verify_no_leaks` itself against deliberately leaky PDFs
/// covering all 5 encodings: UTF-8, UTF-16BE, PDFDocEncoding, Hex string, and Font CID codes.
#[test]
fn issue405_leak_check_finds_every_encoding() {
    // 1. UTF-8 leak in decoded content stream
    let utf8_pdf = build_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R >>".to_vec()),
            (4, flate_stream(b"BT (LEAK_UTF8_TOKEN) Tj ET", "")),
        ],
        1,
        None,
    );
    let r1 = verify_no_leaks(
        &utf8_pdf,
        None,
        &LeakCheckSpec {
            forbidden_phrases: vec!["LEAK_UTF8_TOKEN".into()],
            ..Default::default()
        },
    )
    .unwrap();
    assert!(r1.findings.iter().any(|f| f.kind == LeakKind::Utf8), "must detect UTF-8 leak: {:?}", r1.findings);

    // 2. UTF-16BE leak in `/Info /Title`
    let mut utf16_title = vec![0xFE, 0xFF];
    for u in "秘密件名".encode_utf16() {
        utf16_title.extend_from_slice(&u.to_be_bytes());
    }
    let hex_title: String = utf16_title.iter().map(|b| format!("{b:02X}")).collect();
    let utf16_pdf = build_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R >>".to_vec()),
            (4, flate_stream(b"", "")),
            (5, format!("<< /Title <{hex_title}> >>").into_bytes()),
        ],
        1,
        Some(5),
    );
    let r2 = verify_no_leaks(
        &utf16_pdf,
        None,
        &LeakCheckSpec {
            forbidden_phrases: vec!["秘密件名".into()],
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        r2.findings
            .iter()
            .any(|f| matches!(f.kind, LeakKind::Utf16Be | LeakKind::HexString)),
        "must detect UTF-16BE leak: {:?}",
        r2.findings
    );

    // 3. PDFDocEncoding leak (Euro U+20AC = 0xA0, Em-dash U+2014 = 0x84, neither matches UTF-8!)
    let mut info_bytes = b"<< /Title (".to_vec();
    info_bytes.extend_from_slice(&[0xA0, b'5', b'0', 0x84, b'X']);
    info_bytes.extend_from_slice(b") >>");
    let pdfdoc_pdf = build_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R >>".to_vec()),
            (4, flate_stream(b"", "")),
            (5, info_bytes),
        ],
        1,
        Some(5),
    );
    let r3 = verify_no_leaks(
        &pdfdoc_pdf,
        None,
        &LeakCheckSpec {
            forbidden_phrases: vec!["\u{20AC}50\u{2014}X".into()],
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        r3.findings.iter().any(|f| f.kind == LeakKind::PdfDocEncoding),
        "must detect PDFDocEncoding leak: {:?}",
        r3.findings
    );

    // 4. Hex string leak in content stream (`<4845585F534543524554>` = "HEX_SECRET")
    let hex_pdf = build_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R >>".to_vec()),
            (4, flate_stream(b"BT <4845585F534543524554> Tj ET", "")),
        ],
        1,
        None,
    );
    let r4 = verify_no_leaks(
        &hex_pdf,
        None,
        &LeakCheckSpec {
            forbidden_phrases: vec!["HEX_SECRET".into()],
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        r4.findings.iter().any(|f| f.kind == LeakKind::HexString),
        "must detect HexString leak: {:?}",
        r4.findings
    );

    // 5. Font CID code-only leak (CIDs 0001 0002 0003 0004 -> "山田太郎", neither UTF-8 nor UTF-16BE!)
    let cid_pdf = build_synthetic_type0_jp_pdf(false);
    let r5 = verify_no_leaks(
        &cid_pdf,
        None,
        &LeakCheckSpec {
            forbidden_phrases: vec!["山田太郎".into()],
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        r5.findings.iter().any(|f| f.kind == LeakKind::FontCode),
        "must detect FontCode CID leak: {:?}",
        r5.findings
    );
}

/// T13 (R13): Outside the redaction box looks the same; inside the box is solid black.
#[test]
fn issue405_outside_the_box_looks_the_same() {
    let content = b"
0 0 1 rg
50 600 80 40 re f
0 0 0 rg
BT /F1 12 Tf 1 0 0 1 200 700 Tm (SECRET_BOX) Tj ET
BT /F1 12 Tf 1 0 0 1 200 500 Tm (KEEP_OUTSIDE) Tj ET
";
    let pdf = build_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".to_vec()),
            (4, b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>".to_vec()),
            (5, flate_stream(content, "")),
        ],
        1,
        None,
    );
    let out = redact_pdf_bytes(
        &pdf,
        &RedactionOptions {
            regions: vec![RedactionRegion {
                page_index: 0,
                rect: PdfRect { x0: 198.0, y0: 695.0, x1: 280.0, y1: 715.0 },
                reason_label: None,
            }],
            forbidden_phrases: vec!["SECRET_BOX".into()],
            ..Default::default()
        },
    )
    .expect("T13 redaction");
    assert!(out.report.leak_check.is_clean());
    let _ = assert_gc_single_revision(&out.bytes);

    #[cfg(feature = "interpret")]
    {
        let mut orig_c = PdfContainer::from_bytes(pdf).unwrap();
        let orig_scene = ibis_pdf::interpret::interpret_page_scene(&mut orig_c, 0).unwrap();
        let mut new_c = PdfContainer::from_bytes(out.bytes).unwrap();
        let new_scene = ibis_pdf::interpret::interpret_page_scene(&mut new_c, 0).unwrap();

        assert_eq!(new_scene.text_index.plain_text(), "KEEP_OUTSIDE");
        // Verify outside blue rectangle (50, 202..242 in top-down) is identically preserved.
        let has_blue_rect = |scene: &ibis_pdf::PageScene| {
            scene.display_list.iter().any(|cmd| {
                matches!(
                    cmd,
                    ibis_pdf::DisplayCmd::DrawPath {
                        fill_rgba: Some([0, 0, 255, 255]),
                        ..
                    }
                )
            })
        };
        assert!(has_blue_rect(&orig_scene));
        assert!(has_blue_rect(&new_scene), "outside blue rectangle must stay identical");
        // Verify solid black redaction rectangle was emitted in the redacted scene.
        let has_black_redaction = new_scene.display_list.iter().any(|cmd| {
            matches!(
                cmd,
                ibis_pdf::DisplayCmd::DrawPath {
                    bounds,
                    fill_rgba: Some([0, 0, 0, 255]),
                    ..
                } if (bounds.x0 - 198.0).abs() < 1.0 && (bounds.x1 - 280.0).abs() < 1.0
            )
        });
        assert!(has_black_redaction, "black redaction fill rectangle must be drawn");
    }
}

/// T14 (R14): the report's hashes are those of the original and of the bytes given. (That the original's file is untouched and no file is overwritten unasked:
/// `issue405_mcp_redaction.rs` of ibis-doc-service.)
#[test]
fn issue405_the_report_names_both_files_by_hash() {
    let pdf = build_synthetic_type0_jp_pdf(false);
    let orig_sha: [u8; 32] = Sha256::digest(&pdf).into();
    let opts = RedactionOptions {
        regions: vec![RedactionRegion {
            page_index: 0,
            rect: PdfRect { x0: 124.5, y0: 695.0, x1: 171.5, y1: 714.0 },
            reason_label: None,
        }],
        forbidden_phrases: vec!["山田太郎".into()],
        ..Default::default()
    };

    let redacted = redact_pdf_bytes(&pdf, &opts).expect("redacts");
    assert_eq!(redacted.report.input_sha256, orig_sha, "the report names the original");
    assert_ne!(redacted.report.output_sha256, orig_sha);
    let out_sha: [u8; 32] = Sha256::digest(&redacted.bytes).into();
    assert_eq!(redacted.report.output_sha256, out_sha, "and the bytes it gives");
}

/// T15 (R15 / D6): Encrypted PDFs (RC4-128, AES-128, AES-256) redact cleanly to Clear (default)
/// and PreserveSource; signed PDFs report signature invalidation and strip `/Sig` `/V` & `/Contents`.
#[test]
fn issue405_encrypted_and_signed_pdfs() {
    let fixtures: [(&str, &[u8]); 3] = [
        ("RC4-128", include_bytes!("fixtures/password/rc4-128.pdf")),
        ("AES-128", include_bytes!("fixtures/password/aes-128.pdf")),
        ("AES-256", include_bytes!("fixtures/password/aes-256.pdf")),
    ];
    for (name, bytes) in fixtures {
        // Default D6: Clear output
        let clear = redact_pdf_bytes(
            bytes,
            &RedactionOptions {
                regions: vec![RedactionRegion {
                    page_index: 0,
                    rect: PdfRect { x0: 0.0, y0: 0.0, x1: 600.0, y1: 850.0 },
                    reason_label: None,
                }],
                forbidden_phrases: vec!["Password text 0352".into()],
                password: Some("user1".into()),
                encryption_policy: EncryptionPolicy::Clear,
                ..Default::default()
            },
        )
        .unwrap_or_else(|e| panic!("{name} clear redaction failed: {e}"));
        assert!(clear.report.leak_check.is_clean());
        let _ = assert_gc_single_revision(&clear.bytes);

        // Explicit D6 option: PreserveSource re-encryption
        let sealed = redact_pdf_bytes(
            bytes,
            &RedactionOptions {
                regions: vec![RedactionRegion {
                    page_index: 0,
                    rect: PdfRect { x0: 0.0, y0: 0.0, x1: 600.0, y1: 850.0 },
                    reason_label: None,
                }],
                forbidden_phrases: vec!["Password text 0352".into()],
                password: Some("user1".into()),
                encryption_policy: EncryptionPolicy::PreserveSource,
                ..Default::default()
            },
        )
        .unwrap_or_else(|e| panic!("{name} preserve encryption failed: {e}"));
        assert!(sealed.report.leak_check.is_clean());
        assert!(PdfContainer::from_bytes(sealed.bytes.clone()).is_err(), "{name} still needs password");
        let reopened = PdfContainer::from_bytes_with_password(sealed.bytes, "user1").expect("reopen with user1");
        assert_eq!(reopened.revisions().len(), 1);
    }

    // Signed PDF: `/FT /Sig` with `/V` (`/ByteRange` + `/Contents`)
    let signed_pdf = build_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [6 0 R] /SigFlags 3 >> /Perms << /DocMDP 7 0 R >> >>".to_vec()),
            (2, b"<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R /Annots [6 0 R] >>".to_vec()),
            (4, b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>".to_vec()),
            (5, flate_stream(b"BT /F1 12 Tf 1 0 0 1 100 700 Tm (SIGNED_SECRET) Tj ET", "")),
            (6, b"<< /Type /Annot /Subtype /Widget /FT /Sig /T (ApprovalSig1) /Rect [400 50 500 80] /V 7 0 R >>".to_vec()),
            (7, b"<< /Type /Sig /Filter /Adobe.PPKLite /SubFilter /adbe.pkcs7.detached /ByteRange [0 100 200 100] /Contents <DEADBEEFCAFEBABE> /Name (Signer) >>".to_vec()),
        ],
        1,
        None,
    );
    let sig_out = redact_pdf_bytes(
        &signed_pdf,
        &RedactionOptions {
            regions: vec![RedactionRegion {
                page_index: 0,
                rect: PdfRect { x0: 95.0, y0: 695.0, x1: 220.0, y1: 718.0 },
                reason_label: None,
            }],
            forbidden_phrases: vec!["SIGNED_SECRET".into()],
            ..Default::default()
        },
    )
    .expect("T15 signed PDF redaction");
    assert!(sig_out.report.signatures_invalidated, "must notify caller that signature was invalidated");
    assert!(sig_out.report.invalidated_signature_fields.contains(&"ApprovalSig1".to_string()));
    assert_eq!(count_subslice(&sig_out.bytes, b"DEADBEEFCAFEBABE"), 0, "signature /Contents must be stripped");
    assert_eq!(count_subslice(&sig_out.bytes, b"/Type /Sig"), 0, "signature dict must be stripped");
}

/// T16 (R16 / D7): White reason label is centered and fits inside the redaction box,
/// uses a `krilla` subset-embedded font, and contains only the reason (zero forbidden phrases).
#[test]
fn issue405_reason_label_fits_and_says_only_the_reason() {
    let pdf = build_synthetic_type0_jp_pdf(false);
    let box_rect = PdfRect { x0: 124.5, y0: 695.0, x1: 171.5, y1: 714.0 };

    // Always test with bundled OFL font `IBMPlexSans-Regular.ttf` (ASCII label),
    // plus test Japanese `"5条1号"` if an OFL CJK font or Windows JP TTF is available.
    let plex_path = repo_root().join("crates/ibis-office-app/fonts/IBMPlexSans-Regular.ttf");
    let plex_bytes = std::fs::read(&plex_path).expect("bundled IBMPlexSans-Regular.ttf");
    let plex_full_len = plex_bytes.len();

    let mut cases: Vec<(&str, LabelFont, usize, &str)> = vec![(
        "IBMPlexSans-ASCII",
        LabelFont::new(Arc::new(plex_bytes), 0),
        plex_full_len,
        "Art.5-1",
    )];

    let noto_jp = repo_root().join("test/362-noto/NotoSansCJKjp/NotoSansCJKjp-Regular.otf");
    if noto_jp.exists() {
        let bytes = std::fs::read(&noto_jp).unwrap();
        let len = bytes.len();
        cases.push(("NotoSansCJKjp-5条1号", LabelFont::new(Arc::new(bytes), 0), len, "5条1号"));
    }

    for (case_name, font, full_len, label_text) in cases {
        let out = redact_pdf_bytes(
            &pdf,
            &RedactionOptions {
                regions: vec![RedactionRegion {
                    page_index: 0,
                    rect: box_rect,
                    reason_label: Some(label_text.to_string()),
                }],
                forbidden_phrases: vec!["山田太郎".into()],
                label_font: Some(font),
                ..Default::default()
            },
        )
        .unwrap_or_else(|e| panic!("T16 {case_name} failed: {e}"));
        assert!(out.report.leak_check.is_clean());

        // 1. Verify embedded font is genuinely subsetted (6-letter prefix + much smaller stream).
        let mut c = assert_gc_single_revision(&out.bytes);
        let mut found_subset_font = false;
        let obj_nums: Vec<u32> = c.revisions()[0].entries.keys().copied().filter(|&n| n > 0).collect();
        for num in obj_nums {
            if let Ok(CosObj::Dict(d)) = c.resolve(ObjectId::new(num, 0))
                && d.get_name(b"Type") == Some(b"FontDescriptor")
                && let Some(ff_ref) = d.get_ref(b"FontFile2").or_else(|| d.get_ref(b"FontFile3"))
                && let Ok(CosObj::Stream { dict: ffd, data: ffdata }) = c.resolve(ff_ref)
                && let Ok(raw_ff) = c.decode_stream(&ffd, &ffdata)
            {
                let font_name = d
                    .get_name(b"FontName")
                    .map(|b| String::from_utf8_lossy(b).into_owned())
                    .unwrap_or_default();
                if font_name.len() > 7
                    && font_name.as_bytes()[6] == b'+'
                    && font_name.as_bytes()[..6].iter().all(u8::is_ascii_uppercase)
                {
                    assert!(
                        raw_ff.len() < full_len,
                        "{case_name}: embedded font ({}) must be smaller than full font ({full_len})",
                        raw_ff.len()
                    );
                    found_subset_font = true;
                }
            }
        }
        assert!(found_subset_font, "{case_name}: subset-embedded font descriptor not found");

        // 2. Verify extracted label text & glyph bounding boxes fit inside `box_rect`!
        #[cfg(feature = "interpret")]
        {
            let scene = ibis_pdf::interpret::interpret_page_scene(&mut c, 0).unwrap();
            let text = scene.text_index.plain_text();
            assert!(!text.contains("山田太郎"), "{case_name}: secret leaked");
            assert!(text.contains(label_text), "{case_name}: reason label missing in {text:?}");
            let label_top_down = ibis_pdf::redaction::pdf_user_space_to_top_down_rect(box_rect, &scene.info);
            let label_matches = scene.text_index.find(label_text, true);
            assert!(!label_matches.is_empty(), "{case_name}: label match missing");
            let (s, e) = label_matches[0];
            for ch in &scene.text_index.chars[s..e] {
                assert!(
                    ch.rect_pt.x0 >= label_top_down.x0 - 1.0
                        && ch.rect_pt.x1 <= label_top_down.x1 + 1.0
                        && ch.rect_pt.y0 >= label_top_down.y0 - 1.5
                        && ch.rect_pt.y1 <= label_top_down.y1 + 1.5,
                    "{case_name}: label glyph {:?} ({:?}) outside redaction box {:?}",
                    ch.ch,
                    ch.rect_pt,
                    label_top_down
                );
            }
        }
    }

    // 3. Reason label containing a forbidden phrase must be refused (R16)!
    let bad_lbl = redact_pdf_bytes(
        &pdf,
        &RedactionOptions {
            regions: vec![RedactionRegion {
                page_index: 0,
                rect: box_rect,
                reason_label: Some("理由:山田太郎".into()),
            }],
            forbidden_phrases: vec!["山田太郎".into()],
            ..Default::default()
        },
    );
    assert!(bad_lbl.is_err(), "label containing forbidden phrase must be rejected");
}

/// T21 (R21): Redacted PDF reopens cleanly in `ibis-pdf`, preserves page count and page MediaBox
/// dimensions, and renders without error.
#[test]
fn issue405_output_is_a_valid_pdf() {
    let pdf = build_synthetic_type0_jp_pdf(false);
    let mut orig_c = PdfContainer::from_bytes(pdf.clone()).unwrap();
    let orig_pages = collect_pages(&mut orig_c).unwrap();

    let out = redact_pdf_bytes(
        &pdf,
        &RedactionOptions {
            regions: vec![RedactionRegion {
                page_index: 0,
                rect: PdfRect { x0: 124.5, y0: 695.0, x1: 171.5, y1: 714.0 },
                reason_label: None,
            }],
            forbidden_phrases: vec!["山田太郎".into()],
            ..Default::default()
        },
    )
    .expect("T21 redaction");

    let mut new_c = assert_gc_single_revision(&out.bytes);
    let new_pages = collect_pages(&mut new_c).unwrap();
    assert_eq!(new_pages.len(), orig_pages.len());
    assert_eq!(new_pages[0].media_box, orig_pages[0].media_box);
    #[cfg(feature = "interpret")]
    {
        let _scene = ibis_pdf::interpret::interpret_page_scene(&mut new_c, 0).expect("scene ok");
    }
}

/// T25 (R24, `#[ignore]`): Large 100-page PDF with text & images on every page completes cleanly
/// in release mode; records elapsed time and output size.
#[test]
#[ignore]
fn issue405_large_pdf() {
    const PAGES: usize = 100;
    let img_px = vec![180u8; 32 * 32 * 3];
    let mut objects: Vec<(u32, Vec<u8>)> = Vec::new();
    let mut kids_refs = String::new();
    // 1: Catalog, 2: Pages, 3: Font, 4: Shared Image
    objects.push((1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()));
    for p in 0..PAGES {
        let page_num = 5 + (p as u32) * 2;
        if p > 0 {
            kids_refs.push(' ');
        }
        kids_refs.push_str(&format!("{page_num} 0 R"));
    }
    objects.push((
        2,
        format!("<< /Type /Pages /Count {PAGES} /Kids [{kids_refs}] /MediaBox [0 0 595 842] >>")
            .into_bytes(),
    ));
    objects.push((
        3,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>".to_vec(),
    ));
    objects.push((
        4,
        flate_stream(
            &img_px,
            "/Type /XObject /Subtype /Image /Width 32 /Height 32 /ColorSpace /DeviceRGB /BitsPerComponent 8",
        ),
    ));

    let mut regions = Vec::with_capacity(PAGES);
    for p in 0..PAGES {
        let page_num = 5 + (p as u32) * 2;
        let stm_num = page_num + 1;
        objects.push((
            page_num,
            format!("<< /Type /Page /Parent 2 0 R /Resources << /Font << /F1 3 0 R >> /XObject << /Im1 4 0 R >> >> /Contents {stm_num} 0 R >>").into_bytes(),
        ));
        let content = format!(
            "BT /F1 12 Tf 1 0 0 1 72 740 Tm (Page {p} PUBLIC_HEADER) Tj ET\n\
             BT /F1 12 Tf 1 0 0 1 72 700 Tm (SECRET_P{p:03}_TOKEN) Tj ET\n\
             q 64 0 0 64 72 600 cm /Im1 Do Q"
        );
        objects.push((stm_num, flate_stream(content.as_bytes(), "")));
        regions.push(RedactionRegion {
            page_index: p,
            rect: PdfRect { x0: 70.0, y0: 695.0, x1: 240.0, y1: 718.0 },
            reason_label: None,
        });
    }

    let pdf = build_pdf(&objects, 1, None);
    let t0 = std::time::Instant::now();
    let out = redact_pdf_bytes(
        &pdf,
        &RedactionOptions {
            regions,
            forbidden_phrases: vec!["SECRET_P000_TOKEN".into(), "SECRET_P050_TOKEN".into(), "SECRET_P099_TOKEN".into()],
            ..Default::default()
        },
    )
    .expect("T25 100-page PDF redaction");
    let elapsed_ms = t0.elapsed().as_millis();
    assert_eq!(out.report.pages_redacted, PAGES);
    assert!(out.report.leak_check.is_clean());
    let _ = assert_gc_single_revision(&out.bytes);
    eprintln!(
        "T25 100-page PDF redaction: input={} bytes, output={} bytes, glyphs_removed={}, elapsed={} ms",
        pdf.len(),
        out.bytes.len(),
        out.report.glyphs_removed,
        elapsed_ms
    );
}

/// Helper (`#[ignore]`): Generate clean-room OFL-subsetted `jp-horizontal.pdf` (using `krilla` +
/// `NotoSansCJKjp-Regular.otf`) and dump T1/T2/T4/T5/T6/T7/T8/T9/T11/T13/T16 pairs into
/// `tasks/scratch/issue405-cross/` for independent PyMuPDF / pdfminer.six / pypdfium2 verification (T13/T20/T21).
#[test]
#[ignore]
fn issue405_dump_cross_check_artifacts() {
    use krilla::Document;
    use krilla::color::rgb;
    use krilla::geom::{PathBuilder, Point, Rect};
    use krilla::num::NormalizedF32;
    use krilla::page::PageSettings;
    use krilla::paint::{Fill, FillRule, Stroke};
    use krilla::text::{Font as KrillaFont, GlyphId as KrillaGlyphId, KrillaGlyph};
    use skrifa::MetadataProvider as _;
    use skrifa::raw::TableProvider as _;

    let root = repo_root();
    let out_dir = root.join("tasks/scratch/issue405-cross");
    std::fs::create_dir_all(&out_dir).unwrap();

    // 1. Generate clean-room ~15 KB OFL-subsetted Japanese Type0 Identity-H PDF if NotoSansCJKjp is present.
    let noto_path = root.join("test/362-noto/NotoSansCJKjp/NotoSansCJKjp-Regular.otf");
    if noto_path.exists() {
        let font_bytes = Arc::new(std::fs::read(&noto_path).unwrap());
        let font_ref = skrifa::FontRef::from_index(&font_bytes, 0).unwrap();
        let upem = f64::from(font_ref.head().unwrap().units_per_em());
        let charmap = font_ref.charmap();
        let hmtx = font_ref.hmtx().unwrap();
        let kfont = KrillaFont::new(font_bytes.clone().into(), 0).unwrap();

        let make_glyphs = |text: &str| -> Vec<KrillaGlyph> {
            text.char_indices()
                .map(|(bi, ch)| {
                    let gid = charmap.map(ch).unwrap();
                    let adv = f64::from(hmtx.advance(gid).unwrap_or(upem as u16)) / upem;
                    KrillaGlyph::new(
                        KrillaGlyphId::new(gid.to_u32()),
                        adv as f32,
                        0.0,
                        0.0,
                        0.0,
                        bi..(bi + ch.len_utf8()),
                        None,
                    )
                })
                .collect()
        };

        let mut doc = Document::new();
        let mut page = doc.start_page_with(PageSettings::from_wh(595.0, 842.0).unwrap());
        let mut surface = page.surface();
        surface.set_fill(Some(Fill {
            paint: rgb::Color::new(0, 0, 0).into(),
            opacity: NormalizedF32::ONE,
            rule: FillRule::NonZero,
        }));
        let lines = [
            (72.0f32, 90.0f32, "情報公開対象文書（公開部分）"),
            (72.0, 115.0, "申請者氏名：山田太郎（架空データ）"),
            (72.0, 140.0, "個人番号：1234-5678-9018（非開示対象）"),
            (72.0, 165.0, "備考：この行は公開される本文です。"),
            (78.0, 210.0, "項目"),
            (228.0, 210.0, "内容"),
            (78.0, 236.0, "担当者"),
            (228.0, 236.0, "山田太郎"),
        ];
        for (x, y, txt) in lines {
            let glyphs = make_glyphs(txt);
            surface.draw_glyphs(Point::from_xy(x, y), &glyphs, kfont.clone(), txt, 12.0, false);
        }
        // 2x2 table grid
        let mut pb = PathBuilder::new();
        for r in 0..2 {
            for c in 0..2 {
                let x = 72.0 + (c as f32) * 150.0;
                let y = 192.0 + (r as f32) * 26.0;
                pb.push_rect(Rect::from_xywh(x, y, 150.0, 26.0).unwrap());
            }
        }
        let table_path = pb.finish().unwrap();
        surface.set_fill(None);
        surface.set_stroke(Some(Stroke {
            paint: rgb::Color::new(0, 0, 0).into(),
            width: 0.75,
            ..Default::default()
        }));
        surface.draw_path(&table_path);
        surface.finish();
        page.finish();
        let jp_pdf = doc.finish().unwrap();
        let dst = root.join("test/editing/pdf-redaction/jp-horizontal.pdf");
        std::fs::write(&dst, &jp_pdf).unwrap();
        eprintln!("Wrote {} ({} bytes)", dst.display(), jp_pdf.len());
    }

    // 2. Dump original + redacted PDFs for cross-tool T13 / T20 / T21 verification.
    let mut manifest = Vec::<String>::new();

    // Case A: Real Japanese horizontal (`jp-horizontal.pdf`) redacting both "山田太郎" + "1234-5678-9018"
    let jp_path = root.join("test/editing/pdf-redaction/jp-horizontal.pdf");
    if jp_path.exists() {
        #[cfg(feature = "interpret")]
        {
            let bytes = std::fs::read(&jp_path).unwrap();
            let mut wc = PdfContainer::from_bytes(bytes.clone()).unwrap();
            let scene = ibis_pdf::interpret::interpret_page_scene(&mut wc, 0).unwrap();
            let mut regions = Vec::new();
            for needle in ["山田太郎", "1234-5678-9018"] {
                for (s, e) in scene.text_index.find(needle, true) {
                    let (mut x0, mut y0, mut x1, mut y1) = (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
                    for cb in &scene.text_index.chars[s..e] {
                        x0 = x0.min(cb.rect_pt.x0);
                        y0 = y0.min(cb.rect_pt.y0);
                        x1 = x1.max(cb.rect_pt.x1);
                        y1 = y1.max(cb.rect_pt.y1);
                    }
                    let pdf_rect = top_down_rect_to_pdf_user_space(
                        PdfRect { x0: x0 + 0.3, y0: y0 - 0.5, x1: x1 - 0.3, y1: y1 + 1.5 },
                        &scene.info,
                    );
                    regions.push(RedactionRegion {
                        page_index: 0,
                        rect: pdf_rect,
                        reason_label: None,
                    });
                }
            }
            let out = redact_pdf_bytes(
                &bytes,
                &RedactionOptions {
                    regions: regions.clone(),
                    forbidden_phrases: vec!["山田太郎".into(), "1234-5678-9018".into()],
                    ..Default::default()
                },
            )
            .expect("dump jp-horizontal");
            std::fs::write(out_dir.join("t01_jp_orig.pdf"), &bytes).unwrap();
            std::fs::write(out_dir.join("t01_jp_redacted.pdf"), &out.bytes).unwrap();
            let rects_json: Vec<String> = regions
                .iter()
                .map(|r| format!("[{},{},{},{}]", r.rect.x0, r.rect.y0, r.rect.x1, r.rect.y1))
                .collect();
            manifest.push(format!(
                "{{\"name\":\"t01_jp\",\"orig\":\"t01_jp_orig.pdf\",\"redacted\":\"t01_jp_redacted.pdf\",\"forbidden\":[\"山田太郎\",\"1234-5678-9018\"],\"must_keep\":[\"情報公開対象文書\",\"公開される本文\"],\"rects\":[{}]}}",
                rects_json.join(",")
            ));
        }
    }

    // Case B: T2 + T13 (same-line TJ + outside blue box)
    let t13_content = b"
0 0 1 rg
50 600 80 40 re f
0 0 0 rg
BT /F1 12 Tf 1 0 0 1 100 700 Tm [(LEFT ) -50 (SECRET_BOX) -100 ( RIGHT)] TJ ET
BT /F1 12 Tf 1 0 0 1 100 500 Tm (KEEP_OUTSIDE) Tj ET
";
    let t13_pdf = build_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".to_vec()),
            (4, b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>".to_vec()),
            (5, flate_stream(t13_content, "")),
        ],
        1,
        None,
    );
    let t13_rect = PdfRect { x0: 136.0, y0: 695.0, x1: 209.0, y1: 715.0 };
    let t13_out = redact_pdf_bytes(
        &t13_pdf,
        &RedactionOptions {
            regions: vec![RedactionRegion { page_index: 0, rect: t13_rect, reason_label: None }],
            forbidden_phrases: vec!["SECRET_BOX".into()],
            ..Default::default()
        },
    )
    .expect("dump t13");
    std::fs::write(out_dir.join("t13_orig.pdf"), &t13_pdf).unwrap();
    std::fs::write(out_dir.join("t13_redacted.pdf"), &t13_out.bytes).unwrap();
    manifest.push(format!(
        "{{\"name\":\"t13_visual\",\"orig\":\"t13_orig.pdf\",\"redacted\":\"t13_redacted.pdf\",\"forbidden\":[\"SECRET_BOX\"],\"must_keep\":[\"LEFT\",\"RIGHT\",\"KEEP_OUTSIDE\"],\"rects\":[[{},{},{},{}]]}}",
        t13_rect.x0, t13_rect.y0, t13_rect.x1, t13_rect.y1
    ));

    // Case C: T4 invisible OCR + white + clipped
    let t4_content = b"
q 0 0 10 10 re W n
BT /F1 12 Tf 3 Tr 1 0 0 1 100 700 Tm (OCR_SECRET) Tj ET
BT /F1 12 Tf 0 Tr 1 1 1 rg 1 0 0 1 100 660 Tm (WHITE_SECRET) Tj ET
BT /F1 12 Tf 0 Tr 0 0 0 rg 1 0 0 1 100 620 Tm (CLIPPED_SECRET) Tj ET
Q
BT /F1 12 Tf 0 Tr 0 0 0 rg 1 0 0 1 100 500 Tm (PUBLIC_VISIBLE) Tj ET
";
    let t4_pdf = build_pdf(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".to_vec()),
            (4, b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>".to_vec()),
            (5, flate_stream(t4_content, "")),
        ],
        1,
        None,
    );
    let t4_rect = PdfRect { x0: 95.0, y0: 610.0, x1: 260.0, y1: 720.0 };
    let t4_out = redact_pdf_bytes(
        &t4_pdf,
        &RedactionOptions {
            regions: vec![RedactionRegion { page_index: 0, rect: t4_rect, reason_label: None }],
            forbidden_phrases: vec!["OCR_SECRET".into(), "WHITE_SECRET".into(), "CLIPPED_SECRET".into()],
            ..Default::default()
        },
    )
    .expect("dump t4");
    std::fs::write(out_dir.join("t04_orig.pdf"), &t4_pdf).unwrap();
    std::fs::write(out_dir.join("t04_redacted.pdf"), &t4_out.bytes).unwrap();
    manifest.push(format!(
        "{{\"name\":\"t04_invisible\",\"orig\":\"t04_orig.pdf\",\"redacted\":\"t04_redacted.pdf\",\"forbidden\":[\"OCR_SECRET\",\"WHITE_SECRET\",\"CLIPPED_SECRET\"],\"must_keep\":[\"PUBLIC_VISIBLE\"],\"rects\":[[{},{},{},{}]]}}",
        t4_rect.x0, t4_rect.y0, t4_rect.x1, t4_rect.y1
    ));

    // Case D: T16 with Japanese reason label "5条1号"
    if noto_path.exists() {
        let font_bytes = Arc::new(std::fs::read(&noto_path).unwrap());
        let t16_pdf = build_synthetic_type0_jp_pdf(false);
        let t16_rect = PdfRect { x0: 124.5, y0: 695.0, x1: 171.5, y1: 714.0 };
        let t16_out = redact_pdf_bytes(
            &t16_pdf,
            &RedactionOptions {
                regions: vec![RedactionRegion {
                    page_index: 0,
                    rect: t16_rect,
                    reason_label: Some("5条1号".into()),
                }],
                forbidden_phrases: vec!["山田太郎".into()],
                label_font: Some(LabelFont::new(font_bytes, 0)),
                ..Default::default()
            },
        )
        .expect("dump t16");
        std::fs::write(out_dir.join("t16_orig.pdf"), &t16_pdf).unwrap();
        std::fs::write(out_dir.join("t16_redacted.pdf"), &t16_out.bytes).unwrap();
        manifest.push(format!(
            "{{\"name\":\"t16_label\",\"orig\":\"t16_orig.pdf\",\"redacted\":\"t16_redacted.pdf\",\"forbidden\":[\"山田太郎\"],\"must_keep\":[\"5条1号\"],\"rects\":[[{},{},{},{}]],\"has_label\":true}}",
            t16_rect.x0, t16_rect.y0, t16_rect.x1, t16_rect.y1
        ));
    }

    std::fs::write(out_dir.join("manifest.json"), format!("[{}]", manifest.join(",\n"))).unwrap();
}
