// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issues #350, #351: a PDF whose structure nests or loops without end (arrays in arrays, a page tree whose `/Kids` names itself or goes on for ever) is read in the 2 MiB of a thread
//! and ends with a result or a reason; it does not overflow the stack (the whole program is gone then).
use ibis_pdf::{PdfContainer, scene::collect_pages};
use std::sync::mpsc;
use std::time::Duration;

/// A PDF of the objects `bodies` (object 1 first), the catalog being object 1 and its `/Pages` object 2.
fn pdf(bodies: &[String]) -> Vec<u8> {
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", bodies.len() + 1).as_bytes());
    for offset in offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF", bodies.len() + 1).as_bytes());
    out
}

fn within(what: &'static str, work: impl FnOnce() + Send + 'static) {
    let (send, receive) = mpsc::channel();
    std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(move || {
            work();
            let _ = send.send(());
        })
        .unwrap();
    if receive.recv_timeout(Duration::from_secs(60)).is_err() {
        panic!("{what}: not done in 60 s");
    }
}

#[test]
fn arrays_nested_without_end() {
    let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
    let data = pdf(&["<< /Type /Catalog /Pages 2 0 R >>".into(), "<< /Type /Pages /Kids [] /Count 0 >>".into(), deep]);
    within("arrays nested", move || {
        if let Ok(mut container) = PdfContainer::from_bytes(data) {
            let _ = container.resolve(ibis_pdf::cos::ObjectId::new(3, 0));
            let _ = collect_pages(&mut container);
        }
    });
}

#[test]
fn dictionaries_nested_without_end() {
    let deep = format!("{}{}", "<< /A ".repeat(100_000), ">>".repeat(100_000));
    let data = pdf(&["<< /Type /Catalog /Pages 2 0 R >>".into(), "<< /Type /Pages /Kids [] /Count 0 >>".into(), deep]);
    within("dictionaries nested", move || {
        if let Ok(mut container) = PdfContainer::from_bytes(data) {
            let _ = container.resolve(ibis_pdf::cos::ObjectId::new(3, 0));
            let _ = collect_pages(&mut container);
        }
    });
}

#[test]
fn a_page_tree_that_names_itself() {
    let data = pdf(&["<< /Type /Catalog /Pages 2 0 R >>".into(), "<< /Type /Pages /Kids [2 0 R] /Count 1 >>".into()]);
    within("a page tree that names itself", move || {
        let mut container = PdfContainer::from_bytes(data).expect("opens");
        let _ = collect_pages(&mut container);
    });
}

#[test]
fn a_page_tree_that_goes_on_for_ever() {
    // 5,000 Pages nodes, each with the next as its only kid, the last a page.
    const NODES: usize = 5_000;
    let mut bodies = vec!["<< /Type /Catalog /Pages 2 0 R >>".to_string()];
    for i in 0..NODES {
        let next = i + 3;
        bodies.push(if i + 1 == NODES { "<< /Type /Page /MediaBox [0 0 100 100] >>".to_string() } else { format!("<< /Type /Pages /Kids [{next} 0 R] /Count 1 >>") });
    }
    let data = pdf(&bodies);
    within("a page tree that goes on for ever", move || {
        let mut container = PdfContainer::from_bytes(data).expect("opens");
        // Past the limit of levels the tree is not followed (the page at its end is not found), and it ends.
        let pages = collect_pages(&mut container).unwrap_or_default();
        assert!(pages.is_empty());
    });
}

/// `/Columns` of a hostile predictor (so large that a row is longer than the data) allocates nothing for the row and ends.
#[test]
fn a_predictor_with_huge_columns_ends() {
    use ibis_pdf::cos::ObjectId;
    // A page-less PDF with a Flate stream that names `/Columns 4000000000000` in its DecodeParms.
    let compressed = {
        miniz_oxide::deflate::compress_to_vec_zlib(&[2u8; 64], 6)
    };
    let mut body = format!("<< /Filter /FlateDecode /DecodeParms << /Predictor 15 /Columns 4000000000000 /Colors 4 /BitsPerComponent 16 >> /Length {} >>\nstream\n", compressed.len()).into_bytes();
    body.extend_from_slice(&compressed);
    body.extend_from_slice(b"\nendstream");
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, b) in [b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(), b"<< /Type /Pages /Kids [] /Count 0 >>".to_vec(), body].iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(b);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(b"xref\n0 4\n0000000000 65535 f \n");
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size 4 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF").as_bytes());
    within("predictor", move || {
        let mut container = PdfContainer::from_bytes(out).expect("opens");
        if let Ok(object) = container.resolve(ObjectId::new(3, 0)) {
            if let ibis_pdf::CosObj::Stream { dict, data } = &object {
                let _ = container.decode_stream(dict, data);
            }
        }
    });
}
