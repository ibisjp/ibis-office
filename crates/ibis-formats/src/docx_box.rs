// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The bullets and the numbers of the paragraphs of a Word text box (K0473): a level of a list of the document (`w:lvl`) as the mark a shape's text has (`Bullet`), which is how a box's text is edited, and
//! that mark as a level again. The reader and the save both go by it.
use std::collections::HashMap;

use ibis_doc_model::flow::{ListLevel, ListNumber, ListSuffix, list_numbers};
use ibis_doc_model::text::{AutoNumber, Bullet};
use ibis_doc_model::{Block, FlowAlign, FlowDocument, FlowRunKind, ListRef, Numbering, ParaFormat, RunFormat, SymbolBullet, TextBody};

/// The numbers a shape's text has (`ST_TextAutonumberScheme`) that Word has too: the scheme, `w:numFmt`, and `w:lvlText` of the first level.
const SCHEMES: [(&str, &str, &str); 23] = [
    ("arabicPeriod", "decimal", "%1."),
    ("arabicParenR", "decimal", "%1)"),
    ("arabicParenBoth", "decimal", "(%1)"),
    ("arabicPlain", "decimal", "%1"),
    ("alphaLcPeriod", "lowerLetter", "%1."),
    ("alphaLcParenR", "lowerLetter", "%1)"),
    ("alphaLcParenBoth", "lowerLetter", "(%1)"),
    ("alphaLcPlain", "lowerLetter", "%1"),
    ("alphaUcPeriod", "upperLetter", "%1."),
    ("alphaUcParenR", "upperLetter", "%1)"),
    ("alphaUcParenBoth", "upperLetter", "(%1)"),
    ("alphaUcPlain", "upperLetter", "%1"),
    ("romanLcPeriod", "lowerRoman", "%1."),
    ("romanLcParenR", "lowerRoman", "%1)"),
    ("romanLcParenBoth", "lowerRoman", "(%1)"),
    ("romanLcPlain", "lowerRoman", "%1"),
    ("romanUcPeriod", "upperRoman", "%1."),
    ("romanUcParenR", "upperRoman", "%1)"),
    ("romanUcParenBoth", "upperRoman", "(%1)"),
    ("romanUcPlain", "upperRoman", "%1"),
    ("circleNumDbPlain", "decimalEnclosedCircle", "%1"),
    ("arabicDbPeriod", "decimalFullWidth", "%1．"),
    ("arabicDbPlain", "decimalFullWidth", "%1"),
];

/// The mark of a paragraph at `at`, whose level is `level`: of a number, the one its list begins with ([`number_the_boxes`] counts). `None`: the level shows nothing. (A picture is not read here.)
pub(crate) fn mark(numbering: &Numbering, at: ListRef, level: &ListLevel) -> Option<Bullet> {
    let bullet = |text: String| Bullet { text, picture: None, size: 100_000, color: None, color_theme: None, auto: None, symbol: None, font: None };
    if level.format == "bullet" {
        let scale = crate::style::bullet_scale(level.symbol.as_ref().map(|(f, _)| f.as_str()));
        return Some(Bullet {
            size: (scale * 100_000.0) as u32,
            symbol: level.symbol.as_ref().map(|(f, c)| SymbolBullet { font: f.clone(), code: c.to_string(), stand_in_percent: (scale * 100.0).round() as u32 }),
            ..bullet(level.text.clone())
        });
    }
    let (start_at, text) = numbering.first_number(at)?;
    // One that a shape's text has no scheme for (the numbers of two levels, an East Asian count…) is the mark it shows, no number.
    let own = level.text.replace(&format!("%{}", at.level + 1), "%1");
    let scheme = SCHEMES.iter().find(|(_, format, shown)| *format == level.format && *shown == own && (at.level == 0 || !level.text.contains("%1")));
    let auto = scheme.map(|(scheme, ..)| AutoNumber { scheme: scheme.to_string(), start_at });
    (!text.is_empty()).then(|| Bullet { auto, ..bullet(text) })
}

/// The level of a list whose paragraphs have the mark `bullet`, `left` and `first` being the paragraph's indents. A number that Word has no such format for counts 1., 2.…
pub(crate) fn level(bullet: &Bullet, left: i64, first: i64) -> ListLevel {
    let (format, text, start) = match &bullet.auto {
        Some(auto) => {
            let (_, format, text) = SCHEMES.iter().find(|(scheme, ..)| *scheme == auto.scheme).unwrap_or(&SCHEMES[0]);
            (*format, text.to_string(), number(bullet).unwrap_or(auto.start_at))
        }
        None => ("bullet", bullet.text.clone(), 1),
    };
    // Word has the characters of a symbol typeface in the private use range.
    let symbol = bullet.symbol.as_ref().filter(|_| bullet.auto.is_none()).and_then(|s| {
        let code = s.code.chars().next()?;
        let code = if (0x20..=0xff).contains(&(code as u32)) { char::from_u32(0xf000 + code as u32)? } else { code };
        Some((s.font.clone(), code))
    });
    ListLevel {
        start,
        format: format.to_string(),
        text,
        suffix: ListSuffix::Tab,
        align: FlowAlign::Left,
        para: ParaFormat { left: Some(left), first_line: Some(first), ..ParaFormat::default() },
        run: RunFormat { font: bullet.font.clone().filter(|_| symbol.is_none()), ..RunFormat::default() },
        pic_bullet: None,
        symbol,
        lvl_restart: None,
        is_lgl: false,
    }
}

/// Whether the two are marks of one list, whatever their numbers are.
pub(crate) fn same_kind(a: &Bullet, b: &Bullet) -> bool {
    match (&a.auto, &b.auto) {
        (Some(a), Some(b)) => a.scheme == b.scheme,
        (None, None) => (&a.text, a.picture, &a.symbol) == (&b.text, b.picture, &b.symbol),
        _ => false,
    }
}

/// Whether the number `next` goes on in the list of `last`, a number before it: it is the one after it, or the same where the two may be one paragraph `divided` (each half shows the number it had until
/// the file is read again; elsewhere the same number is a list begun again).
pub(crate) fn goes_on(last: &Bullet, next: &Bullet, divided: bool) -> bool {
    same_kind(last, next) && number(last).zip(number(next)).is_some_and(|(a, b)| b == a + 1 || (divided && b == a))
}

/// The number a numbered mark shows.
fn number(bullet: &Bullet) -> Option<u32> {
    let auto = bullet.auto.as_ref()?;
    // limit-ok: a list's numbers end at 32767 (`ST_TextBulletStartAtNum`)
    (auto.start_at..=32_767).chain(1..auto.start_at.min(32_768)).find(|&n| crate::style::auto_number(&auto.scheme, n) == bullet.text)
}

/// Gives each numbered paragraph of the text boxes its number, by the one count of the document's lists. A box that is not read as blocks of the body (a turned one) is not in that count: its numbers are
/// counted in it alone.
pub(crate) fn number_the_boxes(doc: &mut FlowDocument) {
    if doc.styles.numbering.nums.is_empty() {
        return;
    }
    let mut any = false;
    each_box(doc, &mut |body| any |= body.paragraphs.iter().any(|p| p.bullet.as_ref().is_some_and(|b| b.symbol.is_none())));
    if !any {
        return;
    }
    let numbers: HashMap<u32, ListNumber> = list_numbers(doc).into_iter().filter_map(|(id, at)| Some((id, at?))).collect();
    let styles = doc.styles.clone();
    each_box(doc, &mut |body| number_the_box(body, &numbers, &styles.numbering));
}

fn each_box(doc: &mut FlowDocument, change: &mut dyn FnMut(&mut TextBody)) {
    ibis_doc_model::bound_controls::change_paragraphs(doc, &mut |p| {
        for run in &mut p.runs {
            if let FlowRunKind::Shape(shape) = &mut run.kind
                && let Some(body) = shape.text_body_mut()
            {
                change(body);
            }
        }
    });
}

fn number_the_box(body: &mut TextBody, numbers: &HashMap<u32, ListNumber>, numbering: &Numbering) {
    // limit-ok: the nest of tables of a file read is kept (`MAX_TABLE_NESTING`)
    fn first(blocks: &[Block]) -> Option<u32> {
        match blocks.first()? {
            Block::Paragraph(p) => Some(p.id),
            Block::Table(t) => first(&t.rows.first()?.cells.first()?.blocks),
        }
    }
    let lines = body.paragraphs.iter().filter(|p| !p.line_break).count();
    // The place of each line in its list: a table is a line for each row, which has the mark of its first paragraph.
    let places: Option<Vec<Option<&ListNumber>>> = body.flow.as_deref().map(|flow| {
        flow.blocks
            .iter()
            .flat_map(|b| match b {
                Block::Paragraph(p) => vec![Some(p.id)],
                Block::Table(t) => t.rows.iter().map(|r| r.cells.first().and_then(|c| first(&c.blocks))).collect(),
            })
            .map(|id| id.and_then(|id| numbers.get(&id)))
            .collect()
    });
    let places = places.filter(|p| p.len() == lines);
    let mut changed = false;
    // The number before, its list and level there, and what the list began with.
    let mut last: Option<(u32, Option<((u32, bool), usize)>, AutoNumber)> = None;
    for (i, p) in body.paragraphs.iter_mut().filter(|p| !p.line_break).enumerate() {
        let Some(bullet) = &mut p.bullet else { continue };
        let was = bullet.clone();
        let (n, at) = match (&places, &bullet.auto) {
            (Some(places), _) => {
                let Some(at) = places[i].filter(|at| !at.is_bullet(numbering)) else { continue };
                let mut text = String::new();
                at.level_text(numbering, at.level, &mut |piece, _| text.push_str(piece));
                bullet.text = text;
                (at.counters[at.level], Some((at.list, at.level)))
            }
            (None, Some(auto)) => {
                let n = last.as_ref().filter(|(_, _, of)| of.scheme == auto.scheme).map_or(auto.start_at, |(n, ..)| n + 1);
                bullet.text = crate::style::auto_number(&auto.scheme, n);
                (n, None)
            }
            (None, None) => continue,
        };
        if let Some(auto) = &mut bullet.auto {
            auto.start_at = last.as_ref().filter(|(before, place, of)| *place == at && *before + 1 == n && of.scheme == auto.scheme).map_or(n, |(.., of)| of.start_at);
            last = Some((n, at, auto.clone()));
        }
        changed |= *bullet != was;
    }
    if changed && let Some(flow) = &mut body.flow {
        std::sync::Arc::make_mut(flow).read_as = body.paragraphs.clone();
    }
}
