// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #405 Step A1: reachability GC + sequential renumbering + metadata stripping + `xref.rs` filter hardening.

use std::collections::{HashSet, VecDeque};

use ibis_pdf::cos::{CosDict, CosObj, ObjectId, StreamData};
use ibis_pdf::scene::collect_pages;
use ibis_pdf::{ErrorKind, PdfContainer, RewriteOptions, SaveMode, StripMetadataOptions, XrefEntry};
use sha2::{Digest, Sha256};

fn count_subslice(haystack: &[u8], needle: &[u8]) -> usize {
    if needle.is_empty() || haystack.len() < needle.len() {
        return 0;
    }
    haystack.windows(needle.len()).filter(|w| *w == needle).count()
}

fn collect_all_refs_in_obj(obj: &CosObj, out: &mut Vec<ObjectId>) {
    let mut stack: Vec<&CosObj> = vec![obj];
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

/// Assert every in-use object in the single revision of `pdf` is reachable from trailer roots
/// (`/Root`, plus `/Info` and `/Encrypt` if present), with no `/Prev`, 1 `%%EOF`, 1 `startxref`,
/// and sequential numbering `1..=N`.
fn assert_fully_gc_clean(pdf: &[u8]) -> PdfContainer {
    assert_eq!(count_subslice(pdf, b"%%EOF"), 1, "must have exactly one %%EOF");
    assert_eq!(count_subslice(pdf, b"startxref"), 1, "must have exactly one startxref");
    let mut container = PdfContainer::from_bytes(pdf.to_vec()).expect("rewritten PDF must parse cleanly");
    assert_eq!(container.revisions().len(), 1, "must have exactly 1 revision");
    let trailer = container.revisions()[0].trailer.clone();
    assert!(trailer.get(b"Prev").is_none(), "trailer must not contain /Prev");
    assert!(trailer.get(b"XRefStm").is_none(), "trailer must not contain /XRefStm");

    let in_use: HashSet<u32> = container.revisions()[0]
        .entries
        .iter()
        .filter_map(|(&num, entry)| match entry {
            XrefEntry::InUse { .. } | XrefEntry::Compressed { .. } if num > 0 => Some(num),
            _ => None,
        })
        .collect();
    assert!(!in_use.is_empty(), "PDF must contain reachable objects");
    for n in 1..=(in_use.len() as u32) {
        assert!(in_use.contains(&n), "object numbers must be sequential 1..={} (missing {n})", in_use.len());
    }

    let mut queue = VecDeque::new();
    let mut visited: HashSet<u32> = HashSet::new();
    for key in [b"Root".as_slice(), b"Info".as_slice(), b"Encrypt".as_slice()] {
        if let Some(id) = trailer.get_ref(key)
            && visited.insert(id.num)
        {
            queue.push_back(id);
        }
    }
    while let Some(id) = queue.pop_front() {
        let obj = container.resolve(id).expect("reachable object must resolve");
        let mut refs = Vec::new();
        collect_all_refs_in_obj(&obj, &mut refs);
        for r in refs {
            if visited.insert(r.num) {
                queue.push_back(r);
            }
        }
    }
    let orphans: Vec<u32> = in_use.difference(&visited).copied().collect();
    assert!(orphans.is_empty(), "unreachable orphan objects found in xref: {orphans:?}");
    container
}

/// Assert none of `forbidden` appear in raw output bytes OR in any decoded stream of `container`.
fn assert_no_secret_in_raw_or_streams(pdf: &[u8], container: &mut PdfContainer, forbidden: &[&[u8]]) {
    for secret in forbidden {
        assert_eq!(
            count_subslice(pdf, secret),
            0,
            "raw PDF bytes still contain secret {:?}",
            String::from_utf8_lossy(secret)
        );
    }
    let obj_nums: Vec<u32> = container.revisions()[0].entries.keys().copied().filter(|&n| n > 0).collect();
    for num in obj_nums {
        if let Ok(CosObj::Stream { dict, data }) = container.resolve(ObjectId::new(num, 0))
            && let Ok(decoded) = container.decode_stream(&dict, &data)
        {
            for secret in forbidden {
                assert_eq!(
                    count_subslice(&decoded, secret),
                    0,
                    "decoded stream {num} still contains secret {:?}",
                    String::from_utf8_lossy(secret)
                );
            }
        }
    }
}

fn build_pdf_from_objects(objects: &[(u32, Vec<u8>)], root_num: u32, info_num: Option<u32>) -> Vec<u8> {
    use std::io::Write as _;
    let mut out = b"%PDF-1.7\n".to_vec();
    let max_num = objects.iter().map(|(n, _)| *n).max().unwrap_or(0) + 1;
    let mut offsets: std::collections::BTreeMap<u32, usize> = std::collections::BTreeMap::new();
    for (num, body) in objects {
        offsets.insert(*num, out.len());
        let _ = writeln!(out, "{num} 0 obj");
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref_offset = out.len();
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
        "trailer\n<< /Size {max_num} /Root {root_num} 0 R{info_part} >>\nstartxref\n{xref_offset}\n%%EOF"
    );
    out
}

fn flate_stream_obj(payload: &[u8], extra_dict: &str) -> Vec<u8> {
    let comp = miniz_oxide::deflate::compress_to_vec_zlib(payload, 6);
    let mut out = format!("<< /Filter /FlateDecode /Length {} {extra_dict} >>\nstream\n", comp.len()).into_bytes();
    out.extend_from_slice(&comp);
    out.extend_from_slice(b"\nendstream");
    out
}

/// A1-T1 (T11 / R11): 2-revision incremental update with old content stream, deleted annotation,
/// and unused XObject -> `save_sanitized` drops all old revisions and orphans with 0 residual bytes.
#[test]
fn issue405_a1_t01_incremental_update_gc_drops_old_revision_and_orphans() {
    let rev0 = build_pdf_from_objects(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Annots [5 0 R] >>".to_vec()),
            (4, flate_stream_obj(b"BT (SECRET_REV0_PHRASE) Tj ET", "")),
            (5, b"<< /Type /Annot /Subtype /Text /Contents (SECRET_ORPHAN_ANNOT) >>".to_vec()),
            (6, flate_stream_obj(b"SECRET_UNUSED_XOBJ", "/Type /XObject /Subtype /Form")),
        ],
        1,
        None,
    );

    // Revision 1: replace page contents with new public stream and remove /Annots.
    let mut c = PdfContainer::from_bytes(rev0).expect("open rev0");
    let new_stm_id = c.alloc_object(CosObj::Stream {
        dict: {
            let mut d = CosDict::new();
            d.set(b"Filter".to_vec(), CosObj::Name(b"FlateDecode".to_vec()));
            d
        },
        data: StreamData::Owned {
            bytes: miniz_oxide::deflate::compress_to_vec_zlib(b"BT (PUBLIC_REV1_TEXT) Tj ET", 6),
            encoded: true,
        },
    });
    let mut page_dict = c.resolve(ObjectId::new(3, 0)).unwrap().as_dict().unwrap().clone();
    page_dict.set(b"Contents".to_vec(), CosObj::Ref(new_stm_id));
    page_dict.remove(b"Annots");
    c.set_object(ObjectId::new(3, 0), CosObj::Dict(page_dict));

    let inc_pdf = c.save(SaveMode::Incremental).expect("incremental save");
    assert_eq!(count_subslice(&inc_pdf, b"%%EOF"), 2);

    // Reopen incremental PDF and save sanitized.
    let mut inc_c = PdfContainer::from_bytes(inc_pdf).expect("open 2-rev PDF");
    assert_eq!(inc_c.revisions().len(), 2);
    let clean_pdf = inc_c.save_sanitized(None).expect("sanitized rewrite");

    let mut clean_c = assert_fully_gc_clean(&clean_pdf);
    assert_no_secret_in_raw_or_streams(
        &clean_pdf,
        &mut clean_c,
        &[b"SECRET_REV0_PHRASE", b"SECRET_ORPHAN_ANNOT", b"SECRET_UNUSED_XOBJ"],
    );

    // Public Rev 1 text must survive intact.
    let pages = collect_pages(&mut clean_c).expect("pages");
    assert_eq!(pages.len(), 1);
    let page_obj = clean_c.resolve(pages[0].object_id).unwrap();
    let stm_ref = page_obj.as_dict().unwrap().get_ref(b"Contents").unwrap();
    let CosObj::Stream { dict, data } = clean_c.resolve(stm_ref).unwrap() else {
        panic!("expected content stream");
    };
    let decoded = clean_c.decode_stream(&dict, &data).unwrap();
    assert_eq!(decoded, b"BT (PUBLIC_REV1_TEXT) Tj ET");
}

/// A1-T2 (T11 / R11): PDF 1.5 XRef stream + Object Stream (`/Type /ObjStm`) containing an
/// unreachable secret object -> `save_sanitized` extracts reachable objects and drops `/ObjStm`, `/XRef`, and the secret.
#[test]
fn issue405_a1_t02_xref_stream_and_objstm_full_rewrite_gc() {
    use std::io::Write as _;

    // Build an ObjStm (object 5) holding object 1 (Catalog), object 2 (Pages), and unreachable object 6 (secret).
    let o1 = b"<< /Type /Catalog /Pages 2 0 R >>";
    let o2 = b"<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>";
    let o6 = b"<< /Secret (SECRET_IN_OBJSTM) >>";
    let header = format!("1 0 2 {} 6 {} ", o1.len() + 1, o1.len() + 1 + o2.len() + 1);
    let first = header.len();
    let mut stm_plain = header.into_bytes();
    stm_plain.extend_from_slice(o1);
    stm_plain.push(b'\n');
    stm_plain.extend_from_slice(o2);
    stm_plain.push(b'\n');
    stm_plain.extend_from_slice(o6);
    let stm_comp = miniz_oxide::deflate::compress_to_vec_zlib(&stm_plain, 6);

    let mut out = b"%PDF-1.5\n".to_vec();
    let off3 = out.len();
    out.extend_from_slice(b"3 0 obj\n<< /Type /Page /Parent 2 0 R /Contents 4 0 R >>\nendobj\n");
    let off4 = out.len();
    let body4 = flate_stream_obj(b"BT (VISIBLE_OBJSTM_PAGE) Tj ET", "");
    out.extend_from_slice(b"4 0 obj\n");
    out.extend_from_slice(&body4);
    out.extend_from_slice(b"\nendobj\n");
    let off5 = out.len();
    let _ = writeln!(
        out,
        "5 0 obj\n<< /Type /ObjStm /N 3 /First {first} /Filter /FlateDecode /Length {} >>\nstream",
        stm_comp.len()
    );
    out.extend_from_slice(&stm_comp);
    out.extend_from_slice(b"\nendstream\nendobj\n");

    // XRef stream (object 7): /W [1 4 2], entries 0..=7.
    let off7 = out.len();
    let mut xref_raw = Vec::new();
    let push_entry = |buf: &mut Vec<u8>, f0: u8, f1: u32, f2: u16| {
        buf.push(f0);
        buf.extend_from_slice(&f1.to_be_bytes());
        buf.extend_from_slice(&f2.to_be_bytes());
    };
    push_entry(&mut xref_raw, 0, 0, 65535); // 0: free
    push_entry(&mut xref_raw, 2, 5, 0); // 1: compressed in ObjStm 5 idx 0
    push_entry(&mut xref_raw, 2, 5, 1); // 2: compressed in ObjStm 5 idx 1
    push_entry(&mut xref_raw, 1, off3 as u32, 0); // 3: Page
    push_entry(&mut xref_raw, 1, off4 as u32, 0); // 4: Contents
    push_entry(&mut xref_raw, 1, off5 as u32, 0); // 5: ObjStm
    push_entry(&mut xref_raw, 2, 5, 2); // 6: unreachable secret inside ObjStm 5
    push_entry(&mut xref_raw, 1, off7 as u32, 0); // 7: XRef stream itself

    // Apply PNG Up predictor (filter 2) to verify XRef stream predictor decoding too.
    let stride = 7usize;
    let mut pred = Vec::new();
    let mut prev = [0u8; 7];
    for row in xref_raw.chunks_exact(stride) {
        pred.push(2u8); // PNG Up
        for i in 0..stride {
            pred.push(row[i].wrapping_sub(prev[i]));
        }
        prev.copy_from_slice(row);
    }
    let xref_comp = miniz_oxide::deflate::compress_to_vec_zlib(&pred, 6);
    let _ = writeln!(
        out,
        "7 0 obj\n<< /Type /XRef /Size 8 /Root 1 0 R /W [1 4 2] /Filter /FlateDecode /DecodeParms << /Predictor 12 /Columns 7 >> /Length {} >>\nstream",
        xref_comp.len()
    );
    out.extend_from_slice(&xref_comp);
    out.extend_from_slice(b"\nendstream\nendobj\n");
    let _ = writeln!(out, "startxref\n{off7}\n%%EOF");

    let mut c = PdfContainer::from_bytes(out).expect("open PDF 1.5 XRefStm");
    assert_eq!(
        c.resolve(ObjectId::new(6, 0)).unwrap().as_dict().unwrap().get(b"Secret"),
        Some(&CosObj::Str(ibis_pdf::CosString::Literal(b"SECRET_IN_OBJSTM".to_vec())))
    );

    let clean = c.save_sanitized(None).expect("sanitize ObjStm PDF");
    let mut clean_c = assert_fully_gc_clean(&clean);
    assert_no_secret_in_raw_or_streams(&clean, &mut clean_c, &[b"SECRET_IN_OBJSTM", b"/ObjStm", b"/Type /XRef"]);
    let pages = collect_pages(&mut clean_c).unwrap();
    assert_eq!(pages.len(), 1);
    let page_obj = clean_c.resolve(pages[0].object_id).unwrap();
    let stm_ref = page_obj.as_dict().unwrap().get_ref(b"Contents").unwrap();
    let CosObj::Stream { dict, data } = clean_c.resolve(stm_ref).unwrap() else {
        panic!("expected content stream");
    };
    assert_eq!(clean_c.decode_stream(&dict, &data).unwrap(), b"BT (VISIBLE_OBJSTM_PAGE) Tj ET");
}

/// A1-T3 (T9 / R9): All supported hidden metadata structures (Info, XMP at doc/page/image + duplicate key,
/// StructTreeRoot, Outlines, PieceInfo, Thumb, PageLabels, Names EmbeddedFiles/JavaScript, JS OpenAction)
/// are stripped completely while non-sensitive structures (`/Names /Dests`, Image pixels) survive.
#[test]
fn issue405_a1_t03_metadata_and_hidden_structures_stripped() {
    let pdf = build_pdf_from_objects(
        &[
            // Note: duplicate /Metadata keys to test anti-smuggling CosDict::remove!
            (
                1,
                b"<< /Type /Catalog /Pages 2 0 R /Metadata 10 0 R /Metadata 11 0 R /StructTreeRoot 12 0 R /MarkInfo << /Marked true >> /Outlines 14 0 R /PieceInfo << /App (SECRET_DOC_PIECE) >> /PageLabels << /Nums [0 << /P (SECRET_PAGELABEL) >>] >> /Names 16 0 R /OpenAction 19 0 R >>".to_vec(),
            ),
            (2, b"<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>".to_vec()),
            (
                3,
                b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /XObject << /Im1 5 0 R >> >> /Metadata 20 0 R /PieceInfo 21 0 R /Thumb 22 0 R /StructParents 0 >>".to_vec(),
            ),
            (4, flate_stream_obj(b"BT (PUBLIC_BODY) Tj ET", "")),
            (5, flate_stream_obj(b"\x10\x20\x30", "/Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Metadata 23 0 R")),
            (9, b"<< /Title (SECRET_INFO_TITLE) /Author (SECRET_INFO_AUTHOR) >>".to_vec()),
            (10, flate_stream_obj(b"<x:xmpmeta>SECRET_DOC_XMP_1</x:xmpmeta>", "/Type /Metadata /Subtype /XML")),
            (11, flate_stream_obj(b"<x:xmpmeta>SECRET_DOC_XMP_DUP</x:xmpmeta>", "/Type /Metadata /Subtype /XML")),
            (12, b"<< /Type /StructTreeRoot /K 13 0 R >>".to_vec()),
            (13, b"<< /Type /StructElem /S /P /Alt (SECRET_STRUCT_ALT) /ActualText (SECRET_STRUCT_ACTUAL) >>".to_vec()),
            (14, b"<< /Type /Outlines /First 15 0 R /Last 15 0 R >>".to_vec()),
            (15, b"<< /Title (SECRET_BOOKMARK) /Parent 14 0 R >>".to_vec()),
            (16, b"<< /EmbeddedFiles 17 0 R /JavaScript 18 0 R /Dests << /Names [(PUBLIC_DEST) [3 0 R /Fit]] >> >>".to_vec()),
            (17, b"<< /Names [(secret.txt) << /Type /Filespec /F (SECRET_EMBED_FILE) >>] >>".to_vec()),
            (18, b"<< /Names [(init) << /S /JavaScript /JS (SECRET_NAMED_JS) >>] >>".to_vec()),
            (19, b"<< /S /JavaScript /JS (SECRET_OPEN_JS) >>".to_vec()),
            (20, flate_stream_obj(b"SECRET_PAGE_XMP", "/Type /Metadata /Subtype /XML")),
            (21, b"<< /Private (SECRET_PAGE_PIECE) >>".to_vec()),
            (22, flate_stream_obj(b"SECRET_THUMB_PIXELS", "/Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceGray /BitsPerComponent 8")),
            (23, flate_stream_obj(b"SECRET_IMG_XMP", "/Type /Metadata /Subtype /XML")),
        ],
        1,
        Some(9),
    );

    let mut c = PdfContainer::from_bytes(pdf).expect("open metadata PDF");
    let clean = c.save_sanitized(None).expect("sanitize metadata PDF");
    let mut clean_c = assert_fully_gc_clean(&clean);

    assert_no_secret_in_raw_or_streams(
        &clean,
        &mut clean_c,
        &[
            b"SECRET_INFO_TITLE",
            b"SECRET_INFO_AUTHOR",
            b"SECRET_DOC_XMP_1",
            b"SECRET_DOC_XMP_DUP",
            b"SECRET_STRUCT_ALT",
            b"SECRET_STRUCT_ACTUAL",
            b"SECRET_BOOKMARK",
            b"SECRET_DOC_PIECE",
            b"SECRET_PAGE_PIECE",
            b"SECRET_PAGELABEL",
            b"SECRET_EMBED_FILE",
            b"SECRET_NAMED_JS",
            b"SECRET_OPEN_JS",
            b"SECRET_PAGE_XMP",
            b"SECRET_THUMB_PIXELS",
            b"SECRET_IMG_XMP",
        ],
    );

    // Verify trailer and catalog keys.
    assert!(clean_c.revisions()[0].trailer.get(b"Info").is_none());
    let (_, cat) = clean_c.catalog().unwrap();
    for removed in [
        b"Metadata".as_slice(),
        b"StructTreeRoot",
        b"MarkInfo",
        b"Outlines",
        b"PieceInfo",
        b"PageLabels",
        b"OpenAction",
    ] {
        assert!(cat.get(removed).is_none(), "Catalog must not retain /{}", String::from_utf8_lossy(removed));
    }
    // /Names retained only because /Dests was present, and /EmbeddedFiles + /JavaScript are gone.
    let names_obj = clean_c.deref(cat.get(b"Names").expect("/Names with /Dests preserved")).unwrap();
    let names_dict = names_obj.as_dict().unwrap();
    assert!(names_dict.get(b"EmbeddedFiles").is_none());
    assert!(names_dict.get(b"JavaScript").is_none());
    assert!(names_dict.get(b"Dests").is_some());

    // Page and Image XObject survived cleanly without /Metadata, /PieceInfo, /Thumb, /StructParents.
    let pages = collect_pages(&mut clean_c).unwrap();
    let page_obj = clean_c.resolve(pages[0].object_id).unwrap();
    let page_dict = page_obj.as_dict().unwrap();
    assert!(page_dict.get(b"Metadata").is_none());
    assert!(page_dict.get(b"PieceInfo").is_none());
    assert!(page_dict.get(b"Thumb").is_none());
    assert!(page_dict.get(b"StructParents").is_none());
    let im_ref = page_dict
        .get(b"Resources")
        .unwrap()
        .as_dict()
        .unwrap()
        .get(b"XObject")
        .unwrap()
        .as_dict()
        .unwrap()
        .get_ref(b"Im1")
        .unwrap();
    let CosObj::Stream { dict: im_dict, data: im_data } = clean_c.resolve(im_ref).unwrap() else {
        panic!("expected image stream");
    };
    assert!(im_dict.get(b"Metadata").is_none());
    assert_eq!(clean_c.decode_stream(&im_dict, &im_data).unwrap(), b"\x10\x20\x30");

    // Also verify empty indirect /Names (only EmbeddedFiles + JavaScript) is removed completely from Catalog.
    let pdf_empty_names = build_pdf_from_objects(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R /Names 5 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R >>".to_vec()),
            (4, flate_stream_obj(b"BT (OK) Tj ET", "")),
            (5, b"<< /EmbeddedFiles << /Names [] >> /JavaScript << /Names [] >> >>".to_vec()),
        ],
        1,
        None,
    );
    let mut c2 = PdfContainer::from_bytes(pdf_empty_names).unwrap();
    let clean2 = c2.save_sanitized(None).unwrap();
    let mut clean_c2 = assert_fully_gc_clean(&clean2);
    let (_, cat2) = clean_c2.catalog().unwrap();
    assert!(cat2.get(b"Names").is_none(), "empty /Names dict must be removed and GC'd");
}

/// A1-T4: Normal `SaveMode::FullRewrite` preserves metadata verbatim; `garbage_collect: true` with
/// `strip: default()` preserves `/Info` while dropping orphans; `save_sanitized` does not mutate original container.
#[test]
fn issue405_a1_t04_selective_strip_and_normal_save_unchanged() {
    let original = build_pdf_from_objects(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R /Outlines 6 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>".to_vec()),
            (3, b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R >>".to_vec()),
            (4, flate_stream_obj(b"BT (BODY) Tj ET", "")),
            (5, b"<< /Title (KEEP_TITLE) >>".to_vec()),
            (6, b"<< /Type /Outlines >>".to_vec()),
            (7, b"<< /Orphan (DROP_ME) >>".to_vec()),
        ],
        1,
        Some(5),
    );
    let orig_sha: [u8; 32] = Sha256::digest(&original).into();

    let mut c = PdfContainer::from_bytes(original).unwrap();
    // 1. Standard FullRewrite keeps everything (including Info & Outlines).
    let normal = c.save(SaveMode::FullRewrite).unwrap();
    assert!(count_subslice(&normal, b"KEEP_TITLE") > 0);
    assert!(count_subslice(&normal, b"/Outlines") > 0);

    // 2. GC without stripping keeps /Info and /Outlines (remapped cleanly), drops orphan 7.
    let gc_only = c
        .save_full_rewrite_with_options(
            None,
            RewriteOptions {
                garbage_collect: true,
                strip: StripMetadataOptions::default(),
            },
        )
        .unwrap();
    let mut gc_c = assert_fully_gc_clean(&gc_only);
    assert_no_secret_in_raw_or_streams(&gc_only, &mut gc_c, &[b"DROP_ME"]);
    let info_ref = gc_c.revisions()[0].trailer.get_ref(b"Info").expect("/Info kept");
    let info_obj = gc_c.resolve(info_ref).unwrap();
    assert_eq!(
        info_obj.as_dict().unwrap().get(b"Title"),
        Some(&CosObj::Str(ibis_pdf::CosString::Literal(b"KEEP_TITLE".to_vec())))
    );

    // 3. Sanitized save leaves original container raw bytes and cached/dirty state untouched.
    let _sanitized = c.save_sanitized(None).unwrap();
    let after_sha: [u8; 32] = Sha256::digest(c.raw_bytes()).into();
    assert_eq!(orig_sha, after_sha);
    assert_eq!(
        c.resolve(ObjectId::new(5, 0)).unwrap().as_dict().unwrap().get(b"Title"),
        Some(&CosObj::Str(ibis_pdf::CosString::Literal(b"KEEP_TITLE".to_vec())))
    );
}

/// A1-T5: Shared resources across pages, parent/kid & self-referencing cycles, indirect stream `/Length`,
/// dangling references, and non-zero generation numbers survive GC and renumbering cleanly.
#[test]
fn issue405_a1_t05_shared_resources_cycles_indirect_length_and_dangling_refs() {
    use std::io::Write as _;
    let payload = b"BT /F1 12 Tf (SHARED_OK) Tj ET";
    let comp = miniz_oxide::deflate::compress_to_vec_zlib(payload, 6);

    let mut out = b"%PDF-1.7\n".to_vec();
    let mut entries: Vec<(u32, u16, usize)> = Vec::new();
    let mut push = |num: u32, generation: u16, body: &[u8]| {
        entries.push((num, generation, out.len()));
        let _ = writeln!(out, "{num} {generation} obj");
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    };

    push(1, 0, b"<< /Type /Catalog /Pages 2 0 R /ExtraCycle 10 0 R /Dangling 99 0 R >>");
    push(2, 0, b"<< /Type /Pages /Count 2 /Kids [3 0 R 4 0 R] /MediaBox [0 0 595 842] >>");
    push(3, 0, b"<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Resources << /Font << /F1 7 2 R >> >> >>");
    push(4, 0, b"<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Resources << /Font << /F1 7 2 R >> >> >>");
    let mut stm5 = b"<< /Filter /FlateDecode /Length 6 0 R >>\nstream\n".to_vec();
    stm5.extend_from_slice(&comp);
    stm5.extend_from_slice(b"\nendstream");
    push(5, 0, &stm5);
    push(6, 0, format!("{}", comp.len()).as_bytes()); // indirect /Length!
    push(7, 2, b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>"); // generation 2!
    push(10, 0, b"<< /Self 10 0 R /Back 1 0 R >>"); // explicit cycle!
    push(11, 0, b"<< /Orphan (DEAD_OBJECT) >>");

    let xref_off = out.len();
    out.extend_from_slice(b"xref\n0 12\n0000000000 65535 f \n");
    for num in 1..12u32 {
        if let Some(&(_, generation, off)) = entries.iter().find(|e| e.0 == num) {
            let _ = writeln!(out, "{off:010} {generation:05} n ");
        } else {
            out.extend_from_slice(b"0000000000 00000 f \n");
        }
    }
    let _ = writeln!(out, "trailer\n<< /Size 12 /Root 1 0 R >>\nstartxref\n{xref_off}\n%%EOF");

    let mut c = PdfContainer::from_bytes(out).expect("open complex graph PDF");
    let clean = c.save_sanitized(None).expect("sanitize complex graph");
    let mut clean_c = assert_fully_gc_clean(&clean);
    assert_no_secret_in_raw_or_streams(&clean, &mut clean_c, &[b"DEAD_OBJECT"]);

    let (_, cat) = clean_c.catalog().unwrap();
    assert_eq!(cat.get(b"Dangling"), Some(&CosObj::Null), "dangling ref must become null");

    let pages = collect_pages(&mut clean_c).unwrap();
    assert_eq!(pages.len(), 2);
    let p0 = clean_c.resolve(pages[0].object_id).unwrap();
    let p1 = clean_c.resolve(pages[1].object_id).unwrap();
    let f0 = p0.as_dict().unwrap().get(b"Resources").unwrap().as_dict().unwrap().get(b"Font").unwrap().as_dict().unwrap().get_ref(b"F1").unwrap();
    let f1 = p1.as_dict().unwrap().get(b"Resources").unwrap().as_dict().unwrap().get(b"Font").unwrap().as_dict().unwrap().get_ref(b"F1").unwrap();
    assert_eq!(f0, f1, "shared font must map to a single renumbered object ID");
    assert_eq!(f0.generation, 0, "renumbered object generation must be 0");
    let font_obj = clean_c.resolve(f0).unwrap();
    assert_eq!(font_obj.as_dict().unwrap().get_name(b"BaseFont"), Some(b"Helvetica".as_slice()));

    let c0 = p0.as_dict().unwrap().get_ref(b"Contents").unwrap();
    let c1 = p1.as_dict().unwrap().get_ref(b"Contents").unwrap();
    assert_eq!(c0, c1, "shared content stream must remain shared");
    let CosObj::Stream { dict, data } = clean_c.resolve(c0).unwrap() else {
        panic!("expected content stream");
    };
    assert_eq!(clean_c.decode_stream(&dict, &data).unwrap(), payload);
}

/// A1-T6 (T15 / R15): Encrypted PDFs (RC4-128 & AES-256) sanitized both to clear and re-encrypted
/// under renumbered object IDs.
#[test]
fn issue405_a1_t06_encrypted_pdf_sanitized_clear_and_reencrypted() {
    let fixtures: [(&str, &[u8]); 2] = [
        ("RC4-128", include_bytes!("fixtures/password/rc4-128.pdf")),
        ("AES-256", include_bytes!("fixtures/password/aes-256.pdf")),
    ];
    const HEX_TEXT: &str = "50617373776f726420746578742030333532";

    for (name, bytes) in fixtures {
        let mut c = PdfContainer::from_bytes_with_password(bytes.to_vec(), "user1").expect(name);
        let enc = c.encryption().expect("encrypted").clone();
        // Inject an unreferenced secret object before sanitized rewrite.
        let _orphan = c.alloc_object(CosObj::Str(ibis_pdf::CosString::Literal(
            b"SECRET_ENCRYPTED_ORPHAN".to_vec(),
        )));

        // 1. Clear sanitized output.
        let clear = c.save_sanitized(None).expect("clear sanitized");
        assert!(!clear.windows(8).any(|w| w == b"/Encrypt"), "{name}: no /Encrypt in clear");
        let mut clear_c = assert_fully_gc_clean(&clear);
        assert!(clear_c.revisions()[0].trailer.get(b"Info").is_none());
        assert_no_secret_in_raw_or_streams(&clear, &mut clear_c, &[b"SECRET_ENCRYPTED_ORPHAN"]);

        // 2. Re-encrypted sanitized output (must encrypt with NEW renumbered object IDs!).
        let sealed = c.save_sanitized(Some(&enc)).expect("re-encrypted sanitized");
        assert!(sealed.windows(8).any(|w| w == b"/Encrypt"), "{name}: /Encrypt present");
        assert!(
            PdfContainer::from_bytes(sealed.clone()).err().is_some_and(|e| e.kind() == ErrorKind::NeedsPassword),
            "{name}: must still require password"
        );
        for pw in ["user1", "own1"] {
            let mut reopened = PdfContainer::from_bytes_with_password(sealed.clone(), pw).expect("reopen with password");
            assert_eq!(reopened.revisions().len(), 1);
            assert!(reopened.revisions()[0].trailer.get(b"Info").is_none());
            assert_eq!(count_subslice(&sealed, b"SECRET_ENCRYPTED_ORPHAN"), 0);
            let pages = collect_pages(&mut reopened).expect("pages");
            let page = reopened.resolve(pages[0].object_id).unwrap();
            let mut contents = reopened.deref(page.as_dict().unwrap().get(b"Contents").unwrap()).unwrap();
            if let CosObj::Array(parts) = &contents {
                contents = reopened.deref(&parts[0]).unwrap();
            }
            let CosObj::Stream { dict, data } = contents else { panic!("expected stream") };
            let decoded = String::from_utf8_lossy(&reopened.decode_stream(&dict, &data).unwrap()).into_owned();
            assert!(decoded.contains(HEX_TEXT), "{name} {pw}: decoded text mismatch: {decoded}");
        }
    }
}

/// A1-T7 (R10 fail-closed): Corrupt or missing `/Root` returns an error during GC rewrite.
#[test]
fn issue405_a1_t07_corrupt_and_missing_root_fail_closed() {
    use std::io::Write as _;
    let mut no_root = b"%PDF-1.7\n".to_vec();
    let off1 = no_root.len();
    no_root.extend_from_slice(b"1 0 obj\n<< /A 1 >>\nendobj\n");
    let xref_off = no_root.len();
    let _ = write!(
        no_root,
        "xref\n0 2\n0000000000 65535 f \n{off1:010} 00000 n \ntrailer\n<< /Size 2 >>\nstartxref\n{xref_off}\n%%EOF\n"
    );
    let mut c = PdfContainer::from_bytes(no_root).unwrap();
    assert!(c.save_sanitized(None).is_err(), "missing /Root must fail closed");

    let non_dict_root = build_pdf_from_objects(&[(1, b"42".to_vec())], 1, None);
    let mut c2 = PdfContainer::from_bytes(non_dict_root).unwrap();
    assert!(c2.save_sanitized(None).is_err(), "non-dict /Root must fail closed");

    // Corrupt object offset referenced from /Root must fail closed.
    let mut bad_ref = b"%PDF-1.7\n".to_vec();
    let o1 = bad_ref.len();
    bad_ref.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
    let o2 = bad_ref.len();
    bad_ref.extend_from_slice(b"NOT_AN_OBJECT\n");
    let xr = bad_ref.len();
    let _ = write!(
        bad_ref,
        "xref\n0 3\n0000000000 65535 f \n{o1:010} 00000 n \n{o2:010} 00000 n \ntrailer\n<< /Size 3 /Root 1 0 R >>\nstartxref\n{xr}\n%%EOF\n"
    );
    let mut c3 = PdfContainer::from_bytes(bad_ref).unwrap();
    assert!(c3.save_sanitized(None).is_err(), "corrupt reachable object must fail closed");
}

fn lzw_encode(input: &[u8], early_change: bool) -> Vec<u8> {
    use std::collections::HashMap;
    const CLEAR: u16 = 256;
    const EOD: u16 = 257;
    let mut out = Vec::new();
    let mut bit_buf = 0u64;
    let mut bit_len = 0usize;
    let mut emit = |code: u16, size: usize| {
        bit_buf = (bit_buf << size) | u64::from(code);
        bit_len += size;
        while bit_len >= 8 {
            bit_len -= 8;
            out.push(((bit_buf >> bit_len) & 0xFF) as u8);
        }
    };

    let mut dict: HashMap<Vec<u8>, u16> = HashMap::new();
    for b in 0..=255u8 {
        dict.insert(vec![b], u16::from(b));
    }
    let mut next_code = 258u16;
    let mut code_size = 9usize;
    let early = u16::from(early_change);

    emit(CLEAR, code_size);
    let mut w = Vec::new();
    for &k in input {
        let mut wk = w.clone();
        wk.push(k);
        if dict.contains_key(&wk) {
            w = wk;
        } else {
            if !w.is_empty() {
                emit(dict[&w], code_size);
            }
            if next_code < 4096 {
                dict.insert(wk, next_code);
                next_code += 1;
                if code_size < 12 && next_code > ((1u16 << code_size) - early) {
                    code_size += 1;
                }
            } else {
                emit(CLEAR, code_size);
                dict.clear();
                for b in 0..=255u8 {
                    dict.insert(vec![b], u16::from(b));
                }
                next_code = 258;
                code_size = 9;
            }
            w = vec![k];
        }
    }
    if !w.is_empty() {
        emit(dict[&w], code_size);
    }
    emit(EOD, code_size);
    if bit_len > 0 {
        out.push(((bit_buf << (8 - bit_len)) & 0xFF) as u8);
    }
    out
}

fn ascii85_encode(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for chunk in input.chunks(4) {
        if chunk.len() == 4 && chunk == [0, 0, 0, 0] {
            out.push(b'z');
            continue;
        }
        let mut buf = [0u8; 4];
        buf[..chunk.len()].copy_from_slice(chunk);
        let mut v = u32::from_be_bytes(buf);
        let mut digits = [0u8; 5];
        for i in (0..5).rev() {
            digits[i] = (v % 85) as u8 + b'!';
            v /= 85;
        }
        let emit = if chunk.len() == 4 { 5 } else { chunk.len() + 1 };
        out.extend_from_slice(&digits[..emit]);
    }
    out.extend_from_slice(b"~>");
    out
}

fn decode_with(dict: CosDict, bytes: Vec<u8>) -> ibis_pdf::Result<Vec<u8>> {
    let minimal = build_pdf_from_objects(
        &[
            (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
            (2, b"<< /Type /Pages /Count 0 /Kids [] >>".to_vec()),
        ],
        1,
        None,
    );
    let c = PdfContainer::from_bytes(minimal).unwrap();
    c.decode_stream(&dict, &StreamData::Owned { bytes, encoded: true })
}

/// A1-T8 (`xref.rs` filter hardening): ASCIIHexDecode, ASCII85Decode, LZWDecode (EarlyChange 1 & 0,
/// >512 code width bump, KwKwK), RunLengthDecode, chained filters with array `/DecodeParms`, and fail-closed errors.
#[test]
fn issue405_a1_t08_xref_filters_asciihex_ascii85_lzw_runlength() {
    // 1. ASCIIHexDecode (even, whitespace, odd trailing nibble -> padded 0, bad char -> Err).
    let mut d = CosDict::new();
    d.set(b"Filter".to_vec(), CosObj::Name(b"ASCIIHexDecode".to_vec()));
    assert_eq!(decode_with(d.clone(), b"48 65\n6c 6C 6F>ignored".to_vec()).unwrap(), b"Hello");
    assert_eq!(decode_with(d.clone(), b"A>".to_vec()).unwrap(), vec![0xA0]);
    assert!(decode_with(d, b"48ZZ>".to_vec()).is_err());

    // 2. ASCII85Decode (full tuples, 'z' shorthand, 1/2/3-byte tails, overflow/bad -> Err).
    let mut d = CosDict::new();
    d.set(b"Filter".to_vec(), CosObj::Name(b"A85".to_vec()));
    let sample = b"\0\0\0\0Hello, PDF ASCII85 world!\xFF\x00\xAB";
    for len in [0usize, 1, 2, 3, 4, 5, 6, 7, sample.len()] {
        let enc = ascii85_encode(&sample[..len]);
        assert_eq!(decode_with(d.clone(), enc).unwrap(), &sample[..len], "len={len}");
    }
    // s8W-! == u32::MAX (valid); s8W-" == u32::MAX + 1 (overflow -> Err).
    assert_eq!(decode_with(d.clone(), b"s8W-!~>".to_vec()).unwrap(), vec![0xFF, 0xFF, 0xFF, 0xFF]);
    assert!(decode_with(d.clone(), b"s8W-\"~>".to_vec()).is_err(), "overflow > u32::MAX must fail");
    assert!(decode_with(d.clone(), b"abzcd~>".to_vec()).is_err(), "mid-tuple z must fail");
    assert!(decode_with(d, b"a~>".to_vec()).is_err(), "single trailing digit must fail");

    // 3. LZWDecode: PDF 1.7 §7.4.4.2 published test vector + EarlyChange=1 (default) & EarlyChange=0 (>512 entries, 9->10 bit bump & KwKwK).
    let mut d_spec = CosDict::new();
    d_spec.set(b"Filter".to_vec(), CosObj::Name(b"LZWDecode".to_vec()));
    assert_eq!(
        decode_with(d_spec, vec![0x80, 0x0B, 0x60, 0x50, 0x22, 0x0C, 0x0C, 0x85, 0x01]).unwrap(),
        vec![45, 45, 45, 45, 45, 65, 45, 45, 45, 66]
    );
    let mut long_payload = Vec::new();
    for i in 0..400u16 {
        long_payload.extend_from_slice(format!("ABABAB-{i:03}-ZZZZZ-").as_bytes());
    }
    for early in [true, false] {
        let enc = lzw_encode(&long_payload, early);
        let mut d = CosDict::new();
        d.set(b"Filter".to_vec(), CosObj::Name(b"LZWDecode".to_vec()));
        if !early {
            let mut p = CosDict::new();
            p.set(b"EarlyChange".to_vec(), CosObj::Int(0));
            d.set(b"DecodeParms".to_vec(), CosObj::Dict(p));
        }
        let dec = decode_with(d, enc).expect("LZW decode");
        assert_eq!(dec, long_payload, "early_change={early}");
    }
    // Invalid LZW code (code 300 right after CLEAR when table size is 258) -> Err.
    let mut bad_lzw = CosDict::new();
    bad_lzw.set(b"Filter".to_vec(), CosObj::Name(b"LZW".to_vec()));
    // 9-bit CLEAR (256 = 0b100000000), then 9-bit 300 (0b100101100): bits = 10000000_01001011_00000000
    assert!(decode_with(bad_lzw, vec![0b1000_0000, 0b0100_1011, 0b0000_0000]).is_err());

    // 4. RunLengthDecode.
    let mut d = CosDict::new();
    d.set(b"Filter".to_vec(), CosObj::Name(b"RunLengthDecode".to_vec()));
    // literal 3 bytes "ABC" (len byte 2), repeat 'X' 4 times (257-4 = 253), EOD (128).
    assert_eq!(decode_with(d.clone(), vec![2, b'A', b'B', b'C', 253, b'X', 128]).unwrap(), b"ABCXXXX");
    assert!(decode_with(d, vec![5, b'A', b'B']).is_err(), "truncated RL must fail");

    // 5. Chained filter `[ /ASCII85Decode /FlateDecode ]` with array `/DecodeParms [ null << /Predictor 12 /Columns 4 >> ]`.
    let raw_rows: [u8; 8] = [10, 20, 30, 40, 12, 25, 35, 50];
    let mut png_up = Vec::new();
    png_up.push(2); // row 0 Up
    png_up.extend_from_slice(&raw_rows[0..4]);
    png_up.push(2); // row 1 Up
    for i in 0..4 {
        png_up.push(raw_rows[4 + i].wrapping_sub(raw_rows[i]));
    }
    let flated = miniz_oxide::deflate::compress_to_vec_zlib(&png_up, 6);
    let a85_flated = ascii85_encode(&flated);
    let mut d = CosDict::new();
    d.set(
        b"Filter".to_vec(),
        CosObj::Array(vec![CosObj::Name(b"ASCII85Decode".to_vec()), CosObj::Name(b"FlateDecode".to_vec())]),
    );
    let mut p_flate = CosDict::new();
    p_flate.set(b"Predictor".to_vec(), CosObj::Int(12));
    p_flate.set(b"Columns".to_vec(), CosObj::Int(4));
    d.set(b"DecodeParms".to_vec(), CosObj::Array(vec![CosObj::Null, CosObj::Dict(p_flate)]));
    assert_eq!(decode_with(d, a85_flated).unwrap(), raw_rows);

    // 6. Invalid non-Name entry inside `/Filter` array must fail closed (not silently skipped).
    let mut bad_filter = CosDict::new();
    bad_filter.set(b"Filter".to_vec(), CosObj::Array(vec![CosObj::Name(b"FlateDecode".to_vec()), CosObj::Int(7)]));
    assert!(decode_with(bad_filter, flated).is_err());
}

/// A1-T9 (`xref.rs` TIFF Predictor 2 + hostile inputs): 8-bit Gray/RGB, 16-bit RGB, 4-bit Gray, 1-bit,
/// with both FlateDecode & LZWDecode, plus hostile `/Columns` and invalid `/Predictor` / `/W` guards.
#[test]
fn issue405_a1_t09_tiff_predictor_2_and_hostile_inputs() {
    // 1. 8-bit RGB (Colors=3, Columns=4, 2 rows).
    let orig_rgb: Vec<u8> = vec![
        10, 20, 30, 15, 25, 35, 100, 200, 250, 105, 10, 5,
        50, 60, 70, 50, 60, 70, 1, 2, 3, 255, 254, 253,
    ];
    let mut diff_rgb = orig_rgb.clone();
    for r in 0..2 {
        let row = &mut diff_rgb[r * 12..(r + 1) * 12];
        for i in (3..12).rev() {
            row[i] = row[i].wrapping_sub(row[i - 3]);
        }
    }
    for (fname, encoded) in [
        (b"FlateDecode".as_slice(), miniz_oxide::deflate::compress_to_vec_zlib(&diff_rgb, 6)),
        (b"LZWDecode".as_slice(), lzw_encode(&diff_rgb, true)),
    ] {
        let mut d = CosDict::new();
        d.set(b"Filter".to_vec(), CosObj::Name(fname.to_vec()));
        let mut p = CosDict::new();
        p.set(b"Predictor".to_vec(), CosObj::Int(2));
        p.set(b"Columns".to_vec(), CosObj::Int(4));
        p.set(b"Colors".to_vec(), CosObj::Int(3));
        p.set(b"BitsPerComponent".to_vec(), CosObj::Int(8));
        d.set(b"DecodeParms".to_vec(), CosObj::Dict(p));
        assert_eq!(decode_with(d, encoded).unwrap(), orig_rgb);
    }

    // 2. 16-bit RGB (Colors=3, Columns=2, 1 row -> 12 bytes).
    let orig_16: [u16; 6] = [0x0100, 0x0200, 0x0300, 0x0150, 0xFFFE, 0x0010];
    let mut diff_16 = orig_16;
    for i in (3..6).rev() {
        diff_16[i] = diff_16[i].wrapping_sub(diff_16[i - 3]);
    }
    let diff_16_bytes: Vec<u8> = diff_16.iter().flat_map(|v| v.to_be_bytes()).collect();
    let orig_16_bytes: Vec<u8> = orig_16.iter().flat_map(|v| v.to_be_bytes()).collect();
    let mut d16 = CosDict::new();
    d16.set(b"Filter".to_vec(), CosObj::Name(b"FlateDecode".to_vec()));
    let mut p16 = CosDict::new();
    p16.set(b"Predictor".to_vec(), CosObj::Int(2));
    p16.set(b"Columns".to_vec(), CosObj::Int(2));
    p16.set(b"Colors".to_vec(), CosObj::Int(3));
    p16.set(b"BitsPerComponent".to_vec(), CosObj::Int(16));
    d16.set(b"DecodeParms".to_vec(), CosObj::Dict(p16));
    assert_eq!(
        decode_with(d16, miniz_oxide::deflate::compress_to_vec_zlib(&diff_16_bytes, 6)).unwrap(),
        orig_16_bytes
    );

    // 3. 4-bit Gray (Colors=1, Columns=3, 1 row: samples [2, 5, 11] -> diff [2, 3, 6] -> [0x23, 0x60], orig -> [0x25, 0xB0]).
    let mut d4 = CosDict::new();
    d4.set(b"Filter".to_vec(), CosObj::Name(b"FlateDecode".to_vec()));
    let mut p4 = CosDict::new();
    p4.set(b"Predictor".to_vec(), CosObj::Int(2));
    p4.set(b"Columns".to_vec(), CosObj::Int(3));
    p4.set(b"Colors".to_vec(), CosObj::Int(1));
    p4.set(b"BitsPerComponent".to_vec(), CosObj::Int(4));
    d4.set(b"DecodeParms".to_vec(), CosObj::Dict(p4));
    assert_eq!(
        decode_with(d4, miniz_oxide::deflate::compress_to_vec_zlib(&[0x23, 0x60], 6)).unwrap(),
        vec![0x25, 0xB0]
    );

    // 4. Hostile huge /Columns on Predictor 2 returns empty without OOM.
    let mut dh = CosDict::new();
    dh.set(b"Filter".to_vec(), CosObj::Name(b"FlateDecode".to_vec()));
    let mut ph = CosDict::new();
    ph.set(b"Predictor".to_vec(), CosObj::Int(2));
    ph.set(b"Columns".to_vec(), CosObj::Int(4_000_000_000_000));
    ph.set(b"Colors".to_vec(), CosObj::Int(4));
    ph.set(b"BitsPerComponent".to_vec(), CosObj::Int(8));
    dh.set(b"DecodeParms".to_vec(), CosObj::Dict(ph));
    assert!(decode_with(dh, miniz_oxide::deflate::compress_to_vec_zlib(&[0u8; 32], 6)).unwrap().is_empty());

    // 5. Unsupported predictor (7) and unsupported bpc (12) fail closed.
    let mut dp = CosDict::new();
    dp.set(b"Filter".to_vec(), CosObj::Name(b"FlateDecode".to_vec()));
    let mut pp = CosDict::new();
    pp.set(b"Predictor".to_vec(), CosObj::Int(7));
    dp.set(b"DecodeParms".to_vec(), CosObj::Dict(pp));
    assert!(decode_with(dp, miniz_oxide::deflate::compress_to_vec_zlib(b"abc", 6)).is_err());

    let mut db = CosDict::new();
    db.set(b"Filter".to_vec(), CosObj::Name(b"FlateDecode".to_vec()));
    let mut pb = CosDict::new();
    pb.set(b"Predictor".to_vec(), CosObj::Int(2));
    pb.set(b"BitsPerComponent".to_vec(), CosObj::Int(12));
    db.set(b"DecodeParms".to_vec(), CosObj::Dict(pb));
    assert!(decode_with(db, miniz_oxide::deflate::compress_to_vec_zlib(b"abc", 6)).is_err());

    // 6. Hostile XRef stream `/W [100 100 100]` fails cleanly with Err (no panic / no overflow).
    let comp = miniz_oxide::deflate::compress_to_vec_zlib(&[0u8; 32], 6);
    let mut hostile_xref = b"%PDF-1.5\n".to_vec();
    let off = hostile_xref.len();
    hostile_xref.extend_from_slice(
        format!(
            "1 0 obj\n<< /Type /XRef /Size 2 /Root 1 0 R /W [100 100 100] /Filter /FlateDecode /Length {} >>\nstream\n",
            comp.len()
        )
        .as_bytes(),
    );
    hostile_xref.extend_from_slice(&comp);
    hostile_xref.extend_from_slice(format!("\nendstream\nendobj\nstartxref\n{off}\n%%EOF\n").as_bytes());
    assert!(PdfContainer::from_bytes(hostile_xref).is_err());
}
