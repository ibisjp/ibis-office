// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #417 Stage 2 (P1 / T27 / T29): Pure-Rust PDF/UA-1 (ISO 14289-1) inspection tests.
//!
//! - T27: All 8 items present -> 8/8 pass; removing each of the 8 items one-by-one fails ONLY that item;
//!   Flate-compressed XMP, UTF-16BE Japanese `/Info /Title`, and real tagged Office PDFs.
//! - T29: 0-byte, truncated, corrupted, missing-Root, and password-encrypted PDFs never panic and return clear reasons.

use std::path::PathBuf;

use ibis_pdf::{
    CosDict, CosObj, CosString, ErrorKind, PDF_UA_CHECK_COUNT, PdfContainer, PdfUaCheckId,
    SaveMode, inspect_pdf_ua, inspect_pdf_ua_structure,
};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[derive(Clone)]
struct SyntheticSpec {
    lang: Option<&'static str>,
    marked: Option<bool>,
    struct_tree_root: bool,
    display_doc_title: Option<bool>,
    outlines: bool,
    info_title_utf16be: Option<&'static str>,
    xmp_pdfuaid_part: Option<&'static str>,
    xmp_dc_title: Option<&'static str>,
    compress_xmp: bool,
}

impl Default for SyntheticSpec {
    fn default() -> Self {
        Self {
            lang: Some("ja-JP"),
            marked: Some(true),
            struct_tree_root: true,
            display_doc_title: Some(true),
            outlines: true,
            info_title_utf16be: Some("令和8年度 業務報告書"),
            xmp_pdfuaid_part: Some("1"),
            xmp_dc_title: Some("令和8年度 業務報告書"),
            compress_xmp: false,
        }
    }
}

fn encode_utf16be_hex(text: &str) -> String {
    let mut out = String::from("<FEFF");
    for unit in text.encode_utf16() {
        out.push_str(&format!("{unit:04X}"));
    }
    out.push('>');
    out
}

fn build_synthetic_pdf(spec: &SyntheticSpec) -> Vec<u8> {
    let mut objs: Vec<(u32, Vec<u8>)> = Vec::new();
    let mut next_id = 3u32;

    // 1: Catalog (filled after allocating sub-objects)
    // 2: Pages
    objs.push((2, b"<< /Type /Pages /Kids [] /Count 0 >>".to_vec()));

    let mut catalog = String::from("<< /Type /Catalog /Pages 2 0 R");

    if let Some(lang) = spec.lang {
        catalog.push_str(&format!(" /Lang ({lang})"));
    }
    if let Some(marked) = spec.marked {
        catalog.push_str(&format!(" /MarkInfo << /Marked {marked} >>"));
    }
    if spec.struct_tree_root {
        let id = next_id;
        next_id += 1;
        objs.push((id, b"<< /Type /StructTreeRoot /K [] >>".to_vec()));
        catalog.push_str(&format!(" /StructTreeRoot {id} 0 R"));
    }
    if let Some(ddt) = spec.display_doc_title {
        catalog.push_str(&format!(" /ViewerPreferences << /DisplayDocTitle {ddt} >>"));
    }
    if spec.outlines {
        let id = next_id;
        next_id += 1;
        objs.push((id, b"<< /Type /Outlines /Count 0 >>".to_vec()));
        catalog.push_str(&format!(" /Outlines {id} 0 R"));
    }
    if spec.xmp_pdfuaid_part.is_some() || spec.xmp_dc_title.is_some() {
        let id = next_id;
        next_id += 1;
        let mut xmp = String::from(
            r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/">
  <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
    <rdf:Description rdf:about=""
        xmlns:dc="http://purl.org/dc/elements/1.1/"
        xmlns:pdfuaid="http://www.aiim.org/pdfua/ns/id/">"#,
        );
        if let Some(part) = spec.xmp_pdfuaid_part {
            xmp.push_str(&format!("\n      <pdfuaid:part>{part}</pdfuaid:part>"));
        }
        if let Some(title) = spec.xmp_dc_title {
            xmp.push_str(&format!(
                "\n      <dc:title><rdf:Alt><rdf:li xml:lang=\"x-default\">{title}</rdf:li></rdf:Alt></dc:title>"
            ));
        }
        xmp.push_str("\n    </rdf:Description>\n  </rdf:RDF>\n</x:xmpmeta>\n<?xpacket end=\"w\"?>");

        let (filter, payload) = if spec.compress_xmp {
            (
                " /Filter /FlateDecode",
                miniz_oxide::deflate::compress_to_vec_zlib(xmp.as_bytes(), 6),
            )
        } else {
            ("", xmp.into_bytes())
        };
        let mut stream = format!(
            "<< /Type /Metadata /Subtype /XML /Length {}{filter} >>\nstream\n",
            payload.len()
        )
        .into_bytes();
        stream.extend_from_slice(&payload);
        stream.extend_from_slice(b"\nendstream");
        objs.push((id, stream));
        catalog.push_str(&format!(" /Metadata {id} 0 R"));
    }
    catalog.push_str(" >>");
    objs.insert(0, (1, catalog.into_bytes()));

    let info_id = if let Some(title) = spec.info_title_utf16be {
        let id = next_id;
        next_id += 1;
        let hex = encode_utf16be_hex(title);
        objs.push((id, format!("<< /Title {hex} >>").into_bytes()));
        Some(id)
    } else {
        None
    };

    objs.sort_by_key(|(id, _)| *id);

    let mut pdf = Vec::new();
    pdf.extend_from_slice(b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n");
    let mut offsets = vec![0usize; next_id as usize];
    for (id, body) in &objs {
        offsets[*id as usize] = pdf.len();
        pdf.extend_from_slice(format!("{id} 0 obj\n").as_bytes());
        pdf.extend_from_slice(body);
        pdf.extend_from_slice(b"\nendobj\n");
    }
    let xref_pos = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {next_id}\n0000000000 65535 f \n").as_bytes());
    for id in 1..next_id {
        pdf.extend_from_slice(format!("{:010} 00000 n \n", offsets[id as usize]).as_bytes());
    }
    let info_entry = info_id.map_or(String::new(), |id| format!(" /Info {id} 0 R"));
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {next_id} /Root 1 0 R{info_entry} >>\nstartxref\n{xref_pos}\n%%EOF\n"
        )
        .as_bytes(),
    );
    pdf
}

/// T27 (P1): All 8 items pass on a compliant PDF (both uncompressed and FlateDecode XMP),
/// and removing each of the 8 items one-by-one causes ONLY that single item to fail.
#[test]
fn issue417_t27_inspect_pdf_ua_items() {
    // 1. Complete 8/8 compliant PDF (uncompressed & Flate-compressed XMP)
    for compress_xmp in [false, true] {
        let mut spec = SyntheticSpec::default();
        spec.compress_xmp = compress_xmp;
        let bytes = build_synthetic_pdf(&spec);
        let report = inspect_pdf_ua(&bytes).expect("inspect full PDF/UA");
        assert_eq!(report.checks.len(), PDF_UA_CHECK_COUNT);
        assert!(report.all_passed(), "compress_xmp={compress_xmp}: expected 8/8 pass, got {report:?}");
        assert_eq!(report.passed_count(), 8);
        assert_eq!(report.failed_count(), 0);
        assert!(report.missing_codes().is_empty());
        assert_eq!(report.lang.as_deref(), Some("ja-JP"));
        assert!(report.marked);
        assert!(report.has_struct_tree_root);
        assert!(report.display_doc_title);
        assert!(report.has_outlines);
        assert_eq!(report.info_title.as_deref(), Some("令和8年度 業務報告書"));
        assert_eq!(report.xmp_pdfuaid_part.as_deref(), Some("1"));
        assert_eq!(report.xmp_dc_title.as_deref(), Some("令和8年度 業務報告書"));
    }

    // 2. Remove each of the 8 items one-by-one -> ONLY that exact item fails (7 pass, 1 fail)
    let drop_cases: Vec<(PdfUaCheckId, Box<dyn Fn(&mut SyntheticSpec)>)> = vec![
        (PdfUaCheckId::Lang, Box::new(|s| s.lang = None)),
        (PdfUaCheckId::MarkInfoMarked, Box::new(|s| s.marked = None)),
        (PdfUaCheckId::StructTreeRoot, Box::new(|s| s.struct_tree_root = false)),
        (PdfUaCheckId::DisplayDocTitle, Box::new(|s| s.display_doc_title = None)),
        (PdfUaCheckId::Outlines, Box::new(|s| s.outlines = false)),
        (PdfUaCheckId::InfoTitle, Box::new(|s| s.info_title_utf16be = None)),
        (PdfUaCheckId::XmpPdfUaIdPart, Box::new(|s| s.xmp_pdfuaid_part = None)),
        (PdfUaCheckId::XmpDcTitle, Box::new(|s| s.xmp_dc_title = None)),
    ];
    for (missing_id, mutate) in drop_cases {
        let mut spec = SyntheticSpec::default();
        mutate(&mut spec);
        let bytes = build_synthetic_pdf(&spec);
        let report = inspect_pdf_ua(&bytes).expect("inspect single-missing PDF");
        assert!(!report.all_passed(), "{missing_id:?}: must not be all_passed");
        assert_eq!(report.passed_count(), 7, "{missing_id:?}: expected 7 passed");
        assert_eq!(report.failed_count(), 1, "{missing_id:?}: expected 1 failed");
        assert_eq!(
            report.missing_codes(),
            vec![missing_id.code()],
            "{missing_id:?}: ONLY this item must fail"
        );
        for item in &report.checks {
            assert_eq!(
                item.passed,
                item.id != missing_id,
                "check {:?} expected passed={} when {:?} dropped",
                item.id,
                item.id != missing_id,
                missing_id
            );
        }
    }

    // 3. Explicit false / empty values must ALSO fail (not just omitted keys)
    {
        let mut spec = SyntheticSpec::default();
        spec.marked = Some(false);
        spec.display_doc_title = Some(false);
        spec.lang = Some("   ");
        spec.info_title_utf16be = Some("");
        spec.xmp_dc_title = Some("   ");
        let bytes = build_synthetic_pdf(&spec);
        let report = inspect_pdf_ua(&bytes).expect("inspect false/empty PDF");
        assert_eq!(report.passed_count(), 3);
        assert_eq!(report.failed_count(), 5);
        assert!(!report.marked);
        assert!(!report.display_doc_title);
        assert!(report.lang.is_none());
        assert!(report.info_title.is_none());
        assert!(report.xmp_dc_title.is_none());
    }

    // 4. Incremental / PdfContainer-rewritten mutation stripping a single key also works cleanly
    {
        let full = build_synthetic_pdf(&SyntheticSpec::default());
        let mut container = PdfContainer::from_bytes(full).expect("open full");
        let (cat_id, mut cat) = container.catalog().expect("catalog");
        cat.remove(b"Outlines");
        container.set_object(cat_id, CosObj::Dict(cat));
        let updated = container.save(SaveMode::FullRewrite).expect("rewrite without Outlines");
        let report = inspect_pdf_ua(&updated).expect("inspect rewritten");
        assert_eq!(report.missing_codes(), vec![PdfUaCheckId::Outlines.code()]);
    }

    // 5. Real Office-exported PDFs in repository (PowerPoint & Word tagged PDFs)
    let pptx_pdf_path = repo_root().join("crates/ibis-pdf/tests/fixtures/office-powerpoint-gradient-transparency.pdf");
    let pptx_pdf = std::fs::read(&pptx_pdf_path).expect("read office-powerpoint fixture pdf");
    let pptx_report = inspect_pdf_ua(&pptx_pdf).expect("inspect office powerpoint pdf");
    assert_eq!(pptx_report.checks.len(), PDF_UA_CHECK_COUNT);
    assert!(pptx_report.marked, "PowerPoint tagged PDF has /MarkInfo /Marked true");
    assert!(pptx_report.has_struct_tree_root, "PowerPoint tagged PDF has /StructTreeRoot");

    let word_pdf_path = repo_root().join("test/editing/docx-smartart-word-inline.pdf");
    if word_pdf_path.exists() {
        let word_pdf = std::fs::read(&word_pdf_path).expect("read word fixture pdf");
        let word_report = inspect_pdf_ua(&word_pdf).expect("inspect word pdf");
        assert_eq!(word_report.checks.len(), PDF_UA_CHECK_COUNT);
        assert!(word_report.marked, "Word tagged PDF has /MarkInfo /Marked true");
        assert!(word_report.has_struct_tree_root, "Word tagged PDF has /StructTreeRoot");
        assert!(word_report.xmp_pdfuaid_part.is_none(), "Standard Word PDF lacks pdfuaid:part");
    }

    // 6. Verify indirect /Metadata stream & indirect /Lang & indirect /MarkInfo work cleanly
    {
        let base = build_synthetic_pdf(&SyntheticSpec::default());
        let mut c = PdfContainer::from_bytes(base).expect("open base");
        let lang_ref = c.alloc_object(CosObj::Str(CosString::Literal(b"en-US".to_vec())));
        let mut mark_dict = CosDict::new();
        mark_dict.set(b"Marked".to_vec(), CosObj::Bool(true));
        let mark_ref = c.alloc_object(CosObj::Dict(mark_dict));
        let (cat_id, mut cat) = c.catalog().expect("catalog");
        cat.set(b"Lang".to_vec(), CosObj::Ref(lang_ref));
        cat.set(b"MarkInfo".to_vec(), CosObj::Ref(mark_ref));
        c.set_object(cat_id, CosObj::Dict(cat));
        let bytes = c.save(SaveMode::FullRewrite).expect("rewrite indirect");
        let report = inspect_pdf_ua(&bytes).expect("inspect indirect");
        assert!(report.all_passed());
        assert_eq!(report.lang.as_deref(), Some("en-US"));
    }
}

/// T29 (P1): 0-byte, corrupted, truncated, missing-Root, and password-encrypted PDFs never panic
/// and always return a descriptive error reason.
#[test]
fn issue417_t29_inspect_bad_input() {
    // 1. 0-byte input
    let err_empty = inspect_pdf_ua(&[]).expect_err("0-byte PDF must fail");
    assert!(
        err_empty.message().to_lowercase().contains("empty"),
        "0-byte error must explain emptiness: {err_empty}"
    );

    // 2. Garbage / non-PDF bytes
    let err_garbage = inspect_pdf_ua(b"this is not a pdf file").expect_err("garbage must fail");
    assert!(!err_garbage.message().is_empty());

    // 3. Truncated PDF header
    let err_trunc = inspect_pdf_ua(b"%PDF-1.7\n").expect_err("truncated PDF must fail");
    assert!(!err_trunc.message().is_empty());

    // 4. Corrupted xref / broken startxref
    let corrupt = b"%PDF-1.7\n1 0 obj\n<< /Type /Catalog >>\nendobj\nstartxref\n999999\n%%EOF\n";
    let err_corrupt = inspect_pdf_ua(corrupt).expect_err("corrupted xref must fail");
    assert!(!err_corrupt.message().is_empty());

    // 5. Missing /Root in trailer
    let no_root = b"%PDF-1.7\n1 0 obj\n<< >>\nendobj\nxref\n0 2\n0000000000 65535 f \n0000000009 00000 n \ntrailer\n<< /Size 2 >>\nstartxref\n32\n%%EOF\n";
    let err_no_root = inspect_pdf_ua(no_root).expect_err("missing /Root must fail");
    assert!(!err_no_root.message().is_empty());

    // 6. Real password-encrypted PDFs (AES-256, AES-128, RC4-128, RC4-40)
    let pw_dir = repo_root().join("crates/ibis-pdf/tests/fixtures/password");
    for name in ["aes-256.pdf", "aes-128.pdf", "rc4-128.pdf", "rc4-40.pdf"] {
        let bytes = std::fs::read(pw_dir.join(name)).unwrap_or_else(|e| panic!("read {name}: {e}"));
        let err = inspect_pdf_ua(&bytes).expect_err(&format!("expected err for {name}"));
        assert_eq!(err.kind(), ErrorKind::NeedsPassword, "{name}: expected NeedsPassword");
        assert!(
            err.message().to_lowercase().contains("encrypted")
                && err.message().to_lowercase().contains("password"),
            "{name}: error must explain encryption/password: {err}"
        );
    }

    // 7. Owner-only encrypted PDF (empty user password) must NOT panic
    let owner_only = std::fs::read(pw_dir.join("aes-256-owner-only.pdf")).expect("read owner-only");
    let report = inspect_pdf_ua(&owner_only).expect("owner-only PDF opens with empty user password");
    assert_eq!(report.checks.len(), PDF_UA_CHECK_COUNT);
}

/// Helper to build a minimal tagged single-page PDF exercising Figure `/BBox` + `/Placement /Block`,
/// decorative `/Artifact` image `Do`, `/Link` nesting, and 1:1 MCID text/image binding (#417 W4).
fn build_w4_tagged_pdf(
    include_bbox: bool,
    block_placement: bool,
    link_inside_p: bool,
    swap_heading_and_image: bool,
    empty_figure_mcid: bool,
) -> Vec<u8> {
    let mut objs: Vec<(u32, Vec<u8>)> = Vec::new();
    // 1: Catalog, 2: Pages, 3: Page, 4: Content, 5: Font, 6: FontDescriptor, 7: FontFile2,
    // 8: ToUnicode, 9: Image XObject, 10: StructTreeRoot, 11: Document, 12: H1, 13: P, 14: Link,
    // 15: Figure, 16: Annot, 17: Outlines, 18: Metadata, 19: Info
    objs.push((
        1,
        b"<< /Type /Catalog /Pages 2 0 R /Lang (en-US) /MarkInfo << /Marked true >> \
          /ViewerPreferences << /DisplayDocTitle true >> /StructTreeRoot 10 0 R \
          /Outlines 17 0 R /Metadata 18 0 R >>"
            .to_vec(),
    ));
    objs.push((2, b"<< /Type /Pages /Kids [ 3 0 R ] /Count 1 >>".to_vec()));
    objs.push((
        3,
        b"<< /Type /Page /Parent 2 0 R /MediaBox [ 0 0 612 792 ] \
          /Resources << /Font << /F1 5 0 R >> /XObject << /Im1 9 0 R >> >> \
          /Contents 4 0 R /Annots [ 16 0 R ] >>"
            .to_vec(),
    ));

    let content = if empty_figure_mcid {
        "/H1 << /MCID 0 >> BDC BT /F1 12 Tf (Hello) Tj ET EMC\n\
         /P << /MCID 1 >> BDC BT /F1 12 Tf (Link) Tj ET EMC\n\
         /Figure << /MCID 2 >> BDC EMC\n\
         /Artifact << /Type /Layout >> BDC /Im1 Do EMC\n"
    } else {
        "/H1 << /MCID 0 >> BDC BT /F1 12 Tf (Hello) Tj ET EMC\n\
         /P << /MCID 1 >> BDC BT /F1 12 Tf (Link) Tj ET EMC\n\
         /Figure << /MCID 2 >> BDC /Im1 Do EMC\n\
         /Artifact << /Type /Layout >> BDC /Im1 Do EMC\n"
    };
    objs.push((
        4,
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        )
        .into_bytes(),
    ));

    objs.push((
        5,
        b"<< /Type /Font /Subtype /TrueType /BaseFont /TestFont /Encoding /WinAnsiEncoding \
          /FontDescriptor 6 0 R /ToUnicode 8 0 R >>"
            .to_vec(),
    ));
    objs.push((
        6,
        b"<< /Type /FontDescriptor /FontName /TestFont /FontFile2 7 0 R >>".to_vec(),
    ));
    objs.push((7, b"<< /Length 4 >>\nstream\n0000\nendstream".to_vec()));
    let cmap = "/CIDInit /ProcSet findresource begin\n12 dict begin begincmap\n\
                1 begincodespacerange <00> <FF> endcodespacerange\n\
                endcmap CMapName currentdict /CMap defineresource pop end end";
    objs.push((
        8,
        format!("<< /Length {} >>\nstream\n{cmap}\nendstream", cmap.len()).into_bytes(),
    ));
    objs.push((
        9,
        b"<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceRGB \
          /BitsPerComponent 8 /Length 3 >>\nstream\n\xFF\x00\x00\nendstream"
            .to_vec(),
    ));
    objs.push((10, b"<< /Type /StructTreeRoot /K [ 11 0 R ] >>".to_vec()));

    let doc_kids = if link_inside_p {
        "[ 12 0 R 13 0 R 15 0 R ]"
    } else {
        "[ 12 0 R 13 0 R 14 0 R 15 0 R ]"
    };
    objs.push((
        11,
        format!("<< /Type /StructElem /S /Document /P 10 0 R /K {doc_kids} >>").into_bytes(),
    ));

    let h1_mcid = if swap_heading_and_image { 2 } else { 0 };
    objs.push((
        12,
        format!(
            "<< /Type /StructElem /S /H1 /P 11 0 R /T (Hello) /Pg 3 0 R /K [ {h1_mcid} ] >>"
        )
        .into_bytes(),
    ));

    let p_kids = if link_inside_p { "[ 14 0 R ]" } else { "[ 1 ]" };
    objs.push((
        13,
        format!("<< /Type /StructElem /S /P /P 11 0 R /Pg 3 0 R /K {p_kids} >>").into_bytes(),
    ));

    let link_parent = if link_inside_p { 13 } else { 11 };
    let link_kids = if link_inside_p {
        "[ 1 << /Type /OBJR /Pg 3 0 R /Obj 16 0 R >> ]"
    } else {
        "[ << /Type /OBJR /Pg 3 0 R /Obj 16 0 R >> ]"
    };
    objs.push((
        14,
        format!(
            "<< /Type /StructElem /S /Link /P {link_parent} 0 R /Pg 3 0 R /K {link_kids} >>"
        )
        .into_bytes(),
    ));

    let mut layout_entries = Vec::new();
    if block_placement {
        layout_entries.push("/Placement /Block");
    }
    if include_bbox {
        layout_entries.push("/BBox [ 10 10 110 60 ]");
    }
    let attr_str = if layout_entries.is_empty() {
        String::new()
    } else {
        format!(" /A << /O /Layout {} >>", layout_entries.join(" "))
    };
    let fig_mcid = if swap_heading_and_image { 0 } else { 2 };
    objs.push((
        15,
        format!(
            "<< /Type /StructElem /S /Figure /P 11 0 R /Alt (Sample chart){attr_str} \
             /Pg 3 0 R /K [ {fig_mcid} ] >>"
        )
        .into_bytes(),
    ));
    objs.push((
        16,
        b"<< /Type /Annot /Subtype /Link /Rect [ 10 10 50 25 ] /Contents (Example link) >>"
            .to_vec(),
    ));
    objs.push((17, b"<< /Type /Outlines /Count 0 >>".to_vec()));
    let xmp = r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?><x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:pdfuaid="http://www.aiim.org/pdfua/ns/id/"><pdfuaid:part>1</pdfuaid:part><dc:title><rdf:Alt><rdf:li xml:lang="x-default">W4 Test</rdf:li></rdf:Alt></dc:title></rdf:Description></rdf:RDF></x:xmpmeta><?xpacket end="w"?>"#;
    objs.push((
        18,
        format!(
            "<< /Type /Metadata /Subtype /XML /Length {} >>\nstream\n{xmp}\nendstream",
            xmp.len()
        )
        .into_bytes(),
    ));
    objs.push((19, b"<< /Title (W4 Test) >>".to_vec()));

    let next_id = 20u32;
    let mut pdf = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = vec![0usize; next_id as usize];
    for (id, body) in &objs {
        offsets[*id as usize] = pdf.len();
        pdf.extend_from_slice(format!("{id} 0 obj\n").as_bytes());
        pdf.extend_from_slice(body);
        pdf.extend_from_slice(b"\nendobj\n");
    }
    let xref_pos = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {next_id}\n0000000000 65535 f \n").as_bytes());
    for id in 1..next_id {
        pdf.extend_from_slice(format!("{:010} 00000 n \n", offsets[id as usize]).as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {next_id} /Root 1 0 R /Info 19 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n"
        )
        .as_bytes(),
    );
    pdf
}

/// #417 W4 Pure-Rust regression guards: Figure `/Layout /BBox`, inline nesting under `/Document`,
/// decorative `/Artifact` image detection, empty Figure MCID, and 1:1 MCID content alignment.
#[test]
fn issue417_w4_structure_bbox_artifact_and_mcid_checks() {
    // 1. Fully compliant PDF passes every W4 check with 0 violations.
    let ok_pdf = build_w4_tagged_pdf(true, true, true, false, false);
    let ok = inspect_pdf_ua_structure(&ok_pdf).expect("inspect compliant W4 pdf");
    assert!(ok.is_compliant(), "expected 0 violations, got {:?}", ok.violations);
    assert_eq!(ok.figures_missing_bbox, 0);
    assert_eq!(ok.inline_elems_under_document, 0);
    assert_eq!(ok.empty_figure_tags, 0);
    assert_eq!(ok.text_roles_with_image_only, 0);
    assert_eq!(ok.heading_title_mismatches, 0);
    assert_eq!(ok.artifact_do_ops, 1, "decorative image Do inside /Artifact must be counted");
    let h1 = ok.struct_nodes.iter().find(|n| n.role == "H1").unwrap();
    assert_eq!(h1.text.trim(), "Hello");
    let fig = ok.struct_nodes.iter().find(|n| n.role == "Figure").unwrap();
    assert!(fig.has_bbox);
    assert_eq!(fig.do_ops, 1);

    // 2. Missing /BBox on Figure -> detected by figures_missing_bbox (Matterhorn 13-004).
    let no_bbox = inspect_pdf_ua_structure(&build_w4_tagged_pdf(false, true, true, false, false)).unwrap();
    assert_eq!(no_bbox.figures_missing_bbox, 1);
    assert!(!no_bbox.is_compliant());

    // 3. Inline Figure + Link directly under Document -> detected by inline_elems_under_document (Matterhorn 09-001).
    let bad_nest = inspect_pdf_ua_structure(&build_w4_tagged_pdf(true, false, false, false, false)).unwrap();
    assert_eq!(bad_nest.inline_elems_under_document, 2);
    assert!(!bad_nest.is_compliant());

    // 4. MCID desync (H1 pointing at image MCID) -> detected by text_roles_with_image_only + heading_title_mismatches.
    let swapped = inspect_pdf_ua_structure(&build_w4_tagged_pdf(true, true, true, true, false)).unwrap();
    assert_eq!(swapped.text_roles_with_image_only, 1);
    assert_eq!(swapped.heading_title_mismatches, 1);
    assert!(!swapped.is_compliant());

    // 5. Empty Figure MCID (fake BDC EMC) -> detected by empty_figure_tags.
    let empty_fig = inspect_pdf_ua_structure(&build_w4_tagged_pdf(true, true, true, false, true)).unwrap();
    assert_eq!(empty_fig.empty_figure_tags, 1);
    assert!(!empty_fig.is_compliant());
}
