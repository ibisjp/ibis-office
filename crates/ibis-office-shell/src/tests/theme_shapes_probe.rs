// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #389: the colours Office gives the shapes of `test/editing/issue389-shapes.{docx,xlsx,pptx}` under a colour scheme, and the same colours read from the
//! model's shapes, for the three formats' scenarios (test design `tasks/doc/test-design/issue-389.md`, T1 to T5). The truth is
//! `test/editing/issue389-office-colours.tsv`, written by `scripts/corpus/issue389_office_colours_win.ps1` (Word, Excel and PowerPoint 16 on Windows, COM: each file opened,
//! `ThemeColorScheme.Load` of the scheme's XML, each shape's `Fill.ForeColor`, `Line.ForeColor`, text colour, shadow colour and gradient stops).
use ibis_doc_model::{Fill, Rgb, Shape, ShapeKind};

/// What a shape draws in each of the colours the test file gives it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    pub fill: Option<Rgb>,
    pub line: Option<Rgb>,
    pub text: Option<Rgb>,
    pub shadow: Option<Rgb>,
    pub stops: Vec<Rgb>,
}

/// The name the test file writes in a shape (its text, `S1` … `S8`).
pub fn name(shape: &Shape) -> Option<String> {
    let body = match &shape.kind {
        ShapeKind::Auto(a) => a.text.as_ref()?,
        ShapeKind::TextBox(b) => b,
        _ => return None,
    };
    let t = body.text();
    let t = t.trim();
    (t.len() == 2 && t.starts_with('S')).then(|| t.to_string())
}

pub fn seen(shape: &Shape) -> Seen {
    let mut out = Seen::default();
    let ShapeKind::Auto(a) = &shape.kind else { return out };
    match &a.fill {
        Fill::Solid(c) => out.fill = Some(c.rgb),
        Fill::Linear { stops, .. } | Fill::TileLinear { stops, .. } => out.stops = stops.iter().map(|s| s.color.rgb).collect(),
        _ => {}
    }
    out.line = a.stroke.as_ref().map(|s| s.color.rgb);
    out.shadow = a.shadow.as_ref().map(|s| s.color.rgb);
    out.text = a.text.as_ref().and_then(|b| b.paragraphs.iter().flat_map(|p| &p.runs).find(|r| !r.text.trim().is_empty()).map(|r| r.style.color.unwrap_or(b.style.color)));
    out
}

/// Office's colours of the shapes of `format` (`docx`, `xlsx`, `pptx`) under `scheme` (`original`, `Grayscale`, `Blue Warm`, `Office 2013 - 2022`): the colour each shape is
/// about (S1, S7 and S8 the fill, S2 the line, S3 the gradient's stops, S4 the fill and the line its style gives it, S5 the text, S6 the shadow). Word's COM gives no text colour of a
/// shape (`TextFrame2` fails), so the document's S5 is PowerPoint's: the same `accent5` without a transform.
pub fn office(format: &str, scheme: &str) -> Vec<(String, Seen)> {
    let tsv = std::fs::read_to_string(crate::scenario::repo_root().join("test/editing/issue389-office-colours.tsv")).expect("the Office colours");
    let rgb = |v: &str| u32::from_str_radix(v.split(' ').next().unwrap_or(""), 16).ok().map(Rgb);
    let rows: Vec<Vec<&str>> = tsv.lines().map(|l| l.split('\t').collect()).collect();
    let row = |f: &str, shape: &str| rows.iter().find(|r| r.len() >= 8 && r[0] == f && r[1] == scheme && r[2] == shape).cloned();
    let mut out = Vec::new();
    for n in 1..=8 {
        let shape = format!("S{n}");
        let Some(r) = row(format, &shape) else { continue };
        let mut want = Seen::default();
        match n {
            1 | 7 | 8 => want.fill = rgb(r[3]),
            2 => want.line = rgb(r[4]),
            3 => want.stops = r[7].split(',').filter_map(rgb).collect(),
            4 => {
                want.fill = rgb(r[3]);
                want.line = rgb(r[4]);
            }
            5 => want.text = rgb(row(if format == "docx" { "pptx" } else { format }, &shape).map_or("", |r| r[5])),
            _ => want.shadow = rgb(r[6]),
        }
        out.push((shape, want));
    }
    out
}

/// Office's inserted rectangle (`Shapes.AddShape`) of `format`: its fill and line under the file's theme, and under Grayscale.
pub fn office_inserted(format: &str) -> [(Rgb, Rgb); 2] {
    let tsv = std::fs::read_to_string(crate::scenario::repo_root().join("test/editing/issue389-office-colours.tsv")).expect("the Office colours");
    let rgb = |v: &str| Rgb(u32::from_str_radix(v.split(' ').next().unwrap_or(""), 16).expect("a colour"));
    let find = |f: String| {
        let r: Vec<&str> = tsv.lines().map(|l| l.split('\t').collect::<Vec<_>>()).find(|r| r.len() >= 5 && r[0] == f && r[1] == "inserted").expect("the inserted shape");
        (rgb(r[3]), rgb(r[4]))
    };
    [find(format.to_string()), find(format!("{format}-Grayscale"))]
}

/// The differences between what `shapes` draw and Office's colours for `format` under `scheme`, one line each (empty when they agree). Only the colours a shape is about are
/// compared (see [`office`]).
pub fn differences(format: &str, scheme: &str, shapes: &[Shape]) -> Vec<String> {
    let want = office(format, scheme);
    assert!(want.len() >= 8, "Office's colours of {format} under {scheme}");
    let mut out = Vec::new();
    for (name, w) in want {
        let Some(shape) = shapes.iter().find(|s| self::name(s).as_deref() == Some(name.as_str())) else {
            out.push(format!("{name}: not found"));
            continue;
        };
        let got = seen(shape);
        let mut check = |what: &str, w: &Option<Rgb>, g: &Option<Rgb>| {
            if w.is_some() && w != g {
                out.push(format!("{name} {what}: Office {:06X}, ours {}", w.unwrap().0, g.map_or("none".into(), |g| format!("{:06X}", g.0))));
            }
        };
        check("fill", &w.fill, &got.fill);
        check("line", &w.line, &got.line);
        check("text", &w.text, &got.text);
        check("shadow", &w.shadow, &got.shadow);
        if !w.stops.is_empty() && w.stops != got.stops {
            out.push(format!("{name} stops: Office {:06X?}, ours {:06X?}", w.stops.iter().map(|c| c.0).collect::<Vec<_>>(), got.stops.iter().map(|c| c.0).collect::<Vec<_>>()));
        }
    }
    out
}

/// The schemes the tests switch to, as (the id of the list, the name in the Office colours).
pub const SCHEMES: [(&str, &str); 3] = [("grayscale", "Grayscale"), ("blue_warm", "Blue Warm"), ("office_2013_2022", "Office 2013 - 2022")];

/// The text of part `name` of the saved file at `path`.
pub fn saved_part(path: &std::path::Path, name: &str) -> String {
    let data = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let zip = ibis_formats::ibis_ooxml::zip::Archive::new(data.into()).expect("a zip");
    let entry = zip.entries().iter().find(|e| e.name == name).unwrap_or_else(|| panic!("no {name}")).clone();
    String::from_utf8(zip.read(&entry).expect("the part reads")).expect("UTF-8")
}
