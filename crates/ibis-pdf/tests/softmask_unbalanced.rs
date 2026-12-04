// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #323 E01 / E02: a soft mask whose group has more `Q` than `q` (or an empty one, or a very deep `q`) is built without a panic, with the default clip (the
//! page) and opacity (1), and what it covers is drawn.

#![cfg(feature = "interpret")]

use ibis_pdf::PdfContainer;
use ibis_pdf::interpret::interpret_page_scene;
use ibis_pdf::scene::DisplayCmd;

fn pdf_with(group: &str, content: &str) -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 400 300] >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /Resources << /ExtGState << /GS1 << /SMask << /Type /Mask /S /Luminosity /G 5 0 R >> >> >> >> /Contents 4 0 R >>".to_string(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        format!("<< /Type /XObject /Subtype /Form /BBox [0 0 400 300] /Group << /S /Transparency /CS /DeviceGray >> /Length {} >>\nstream\n{group}\nendstream", group.len()),
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for off in offsets {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF", objects.len() + 1).as_bytes());
    out
}

fn picture_alpha_at_middle(group: &str) -> u8 {
    let mut container = PdfContainer::from_bytes(pdf_with(group, "/GS1 gs 1 0 0 rg 0 100 400 100 re f")).unwrap();
    let scene = interpret_page_scene(&mut container, 0).expect("the page is interpreted");
    let (w, h, rgba) = scene
        .display_list
        .iter()
        .find_map(|c| match c {
            DisplayCmd::DrawImage { width, height, rgba, .. } => Some((*width, *height, rgba.clone())),
            _ => None,
        })
        .expect("the masked rectangle is a picture");
    rgba[(((h / 2) * w + w / 2) * 4 + 3) as usize]
}

#[test]
fn more_restores_than_saves_in_the_mask_group_do_not_panic() {
    let white = "1 g 0 0 400 300 re f";
    for group in [
        format!("Q {white}"),
        format!("Q Q Q Q Q {white}"),
        format!("q q Q Q Q Q Q Q {white}"),
        format!("q Q Q q {white} Q Q"),
        format!("{white} Q Q Q"),
    ] {
        assert!(picture_alpha_at_middle(&group) >= 250, "white shows through the mask: {group}");
    }
}

#[test]
fn an_empty_group_and_a_very_deep_stack_do_not_panic() {
    // An empty group: the mask is the backdrop (black for a luminosity mask), so the rectangle is hidden: the page is still interpreted.
    let mut container = PdfContainer::from_bytes(pdf_with("", "/GS1 gs 1 0 0 rg 0 100 400 100 re f")).unwrap();
    assert!(interpret_page_scene(&mut container, 0).is_ok());
    let deep = format!("{} 1 g 0 0 400 300 re f", "q ".repeat(10_000));
    assert!(picture_alpha_at_middle(&deep) >= 250);
    let after = format!("{}{} 1 g 0 0 400 300 re f", "q ".repeat(10), "Q ".repeat(10_000));
    assert!(picture_alpha_at_middle(&after) >= 250);
}

/// #323 E04: 400 mutations of the soft mask's group and of the content stream (the operators `q`, `Q`, `gs`, `cm`, `W n`, `re`, `f`, `Do`, `BT` ... put in, taken out and
/// doubled at random places, from a fixed seed) are interpreted without a panic or a hang (an error is a result too).
#[test]
fn mutated_content_streams_do_not_panic() {
    let tokens = ["q", "Q", "/GS1 gs", "1 0 0 1 5 5 cm", "0 0 100 100 re W n", "0 0 400 300 re", "f", "S", "n", "1 g", "0.5 g", "BT", "ET", "/Im0 Do", "Q Q", "q q", "h", "W"];
    let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for _ in 0..400 {
        let mut group: Vec<&str> = vec!["1 g", "0 0 400 300 re", "f"];
        let mut content: Vec<&str> = vec!["/GS1 gs", "1 0 0 rg", "0 100 400 100 re", "f"];
        for list in [&mut group, &mut content] {
            for _ in 0..(next() % 12) {
                let at = (next() % (list.len() as u64 + 1)) as usize;
                match next() % 3 {
                    0 => list.insert(at, tokens[(next() % tokens.len() as u64) as usize]),
                    1 if !list.is_empty() => {
                        list.remove(at.min(list.len() - 1));
                    }
                    _ if !list.is_empty() => {
                        let t = list[at.min(list.len() - 1)];
                        list.insert(at.min(list.len() - 1), t);
                    }
                    _ => {}
                }
            }
        }
        let bytes = pdf_with(&group.join(" "), &content.join(" "));
        if let Ok(mut container) = PdfContainer::from_bytes(bytes) {
            let _ = interpret_page_scene(&mut container, 0);
        }
    }
}
