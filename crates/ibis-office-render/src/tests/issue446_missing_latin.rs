// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #446: the typeface that stands in for a missing one has to be on the PC itself (tasks/doc/test-design/issue-446.md). A name the text system
//! does not have falls to its own fallback, a regular sans-serif: the bold of the text is lost.

use super::*;
use core::prelude::v1::test;

const LIBERATION: [&str; 4] = ["Liberation Serif", "Liberation Sans", "Liberation Mono", "DejaVu Sans"];
const CHROME_OS: [&str; 5] = ["Tinos", "Arimo", "Cousine", "Caladea", "Carlito"];

fn fonts(installed: &[&str], kind: DocKind, table: &[(&str, &str)]) -> Fonts {
    let entry = |family: &str| ibis_doc_model::FontTableEntry { family: family.into(), ..Default::default() };
    Fonts {
        installed: installed.iter().map(|s| s.to_string()).collect(),
        embedded_index: OpenTypeIndex::default(),
        east_asian_fallback: None,
        substitutions: HashMap::new(),
        calibri_for_missing: kind == DocKind::Presentation,
        docx_font_table: (kind == DocKind::Document).then(|| table.iter().map(|(name, family)| (name.to_string(), entry(family))).collect()),
        traits: Default::default(),
    }
}

/// T01: on a PC with none of Office's typefaces, what a document's missing typeface is drawn with is one of the PC's: the serif for a name the font
/// table does not have or calls `roman`, the sans-serif for the others.
#[test]
fn issue446_t01_a_documents_stand_in_is_on_the_pc() {
    let mut wrong = Vec::new();
    for (pc, serifs, sans) in [(&LIBERATION[..], &["Liberation Serif"][..], &["Liberation Sans"][..]), (&CHROME_OS[..], &["Caladea", "Tinos"][..], &["Carlito"][..])] {
        for (table, wanted) in [(&[][..], serifs), (&[("Zzqx Foo", "roman")][..], serifs), (&[("Zzqx Foo", "swiss")][..], sans), (&[("Zzqx Foo", "")][..], sans)] {
            let (family, weight) = fonts(pc, DocKind::Document, table).family("Zzqx Foo");
            if !wanted.contains(&family.as_ref()) || weight != FontWeight::NORMAL {
                wrong.push(format!("{pc:?}, font table {table:?}: {family} {weight:?}, wanted one of {wanted:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// T02: in the three kinds of file, whatever is installed, the name is one the PC has or the system's own font.
#[test]
fn issue446_t02_no_name_the_pc_does_not_have() {
    let mut wrong = Vec::new();
    for pc in [&LIBERATION[..], &CHROME_OS[..], &["DejaVu Sans"][..], &["Noto Sans", "Noto Serif"][..], &["Liberation Serif"][..], &["Liberation Sans"][..]] {
        for kind in [DocKind::Document, DocKind::Presentation, DocKind::Workbook] {
            for name in ["Zzqx Foo", "Bookman Old Style", "Garamond", "Franklin Gothic Book", "Cambria", "Calibri", "Times New Roman", "Arial"] {
                for table in [&[][..], &[(name, "roman")][..], &[(name, "swiss")][..]] {
                    let f = fonts(pc, kind, table);
                    let family = f.family(name).0;
                    if !family.starts_with('.') && !f.installed.contains(family.as_ref()) {
                        let line = format!("{pc:?}: {name} is drawn with {family}");
                        if !wrong.contains(&line) {
                            wrong.push(line);
                        }
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// T03: the typefaces of the same widths that Linux has (fontconfig's `30-metric-aliases.conf`) come before the stand-in, and the installed typeface
/// itself before them.
#[test]
fn issue446_t03_the_typefaces_of_the_same_widths() {
    let pairs: [(&str, &[&str]); 6] = [
        ("Bookman Old Style", &["URW Bookman", "TeX Gyre Bonum"]),
        ("Palatino Linotype", &["P052", "TeX Gyre Pagella"]),
        ("Palatino", &["P052", "TeX Gyre Pagella"]),
        ("Century Schoolbook", &["C059", "TeX Gyre Schola"]),
        ("New Century Schoolbook", &["C059", "TeX Gyre Schola"]),
        ("Georgia", &["Gelasio"]),
    ];
    let mut wrong = Vec::new();
    for (name, same) in pairs {
        for kind in [DocKind::Document, DocKind::Presentation, DocKind::Workbook] {
            for other in same {
                let mut pc = LIBERATION.to_vec();
                pc.push(other);
                let family = fonts(&pc, kind, &[]).family(name).0;
                if family.as_ref() != *other {
                    wrong.push(format!("{name} with {other} installed: {family}"));
                }
                pc.push(name);
                assert_eq!(fonts(&pc, kind, &[]).family(name).0.as_ref(), name, "the installed one first");
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// T04: a PC with Office's typefaces draws as before (Word: Cambria or Calibri, PowerPoint: Calibri, Excel: Arial).
#[test]
fn issue446_t04_a_pc_with_offices_typefaces_as_before() {
    let pc = ["Cambria", "Calibri", "Arial", "Times New Roman", "Liberation Serif", "Liberation Sans"];
    assert_eq!(fonts(&pc, DocKind::Document, &[]).family("Zzqx Foo").0.as_ref(), "Cambria");
    assert_eq!(fonts(&pc, DocKind::Document, &[("Zzqx Foo", "swiss")]).family("Zzqx Foo").0.as_ref(), "Calibri");
    assert_eq!(fonts(&pc, DocKind::Presentation, &[]).family("Zzqx Foo").0.as_ref(), "Calibri");
    assert_eq!(fonts(&pc, DocKind::Workbook, &[]).family("Zzqx Foo").0.as_ref(), "Arial");
}

/// K0273 T11 (tasks/doc/test-design/K0273-metrics.md): a Markdown text stays in a sans-serif on a PC or in a browser that lacks the typeface it names (Noto Sans on Linux, Roboto on Android): with the font
/// table the reader writes for it, in the 20 languages' fonts of each system, whatever sans-serifs the PC has
/// (a name with a dot at its beginning is the system's own font, a sans-serif).
#[test]
fn k0273m_t11_markdown_stays_sans_serif() {
    use ibis_formats::{TargetOs, blank_markdown_file_for_locale_and_os, markdown_default_fonts};
    const SANS: [&str; 5] = ["Liberation Sans", "DejaVu Sans", "Arimo", "Carlito", "IBM Plex Sans"];
    let pcs: [&[&str]; 5] = [
        &["Liberation Serif", "Liberation Sans", "Liberation Mono", "DejaVu Sans"],
        &["Liberation Serif", "Liberation Sans", "IBM Plex Sans", "Carlito"],
        &["Tinos", "Arimo", "Cousine", "Caladea", "Carlito"],
        &["Liberation Serif", "DejaVu Serif", "DejaVu Sans"],
        &["IBM Plex Sans", "Carlito", "Caladea"],
    ];
    let mut wrong = std::collections::BTreeSet::new();
    for os in [TargetOs::Linux, TargetOs::Android, TargetOs::Wasm, TargetOs::MacOs, TargetOs::Windows] {
        for locale in ["ja", "en", "zh-Hans", "zh-Hant", "ko", "ar", "pl"] {
            let file = ibis_formats::read(&blank_markdown_file_for_locale_and_os(locale, os).expect("a Markdown file")).expect("a document");
            let table = file.flow.as_ref().expect("a flowing document").font_table.clone();
            let name = markdown_default_fonts(locale, os).latin;
            for pc in pcs.iter().filter(|pc| !pc.contains(&name)) {
                let mut f = fonts(pc, DocKind::Document, &[]);
                f.docx_font_table = Some(table.clone());
                let family = f.family(name).0;
                if !SANS.contains(&family.as_ref()) && !family.starts_with('.') {
                    wrong.insert(format!("{os:?}: {name} with {pc:?}: {family}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} not a sans-serif of the PC:\n{}", wrong.len(), wrong.into_iter().collect::<Vec<_>>().join("\n"));
}
