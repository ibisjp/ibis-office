// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The values of the header, footer and table-of-contents styles that an English template of Word has and the Japanese one (the measured data, `data/builtin_styles.xml`) does not (K0144 Q5).
//!
//! NOT MEASURED. These are the numbers the code had before the data existed (header and footer tabs at the middle and the end of A4 with 1 inch margins, 4513 and 9026 twips; a table of contents entry 11 pt
//! (220 twips) more indented per level with 5 pt after it; a caption italic 9 pt in 44546A with 10 pt after it; a table of figures with no indent); where they came from is not recorded. This PC's Word has a Japanese UI (its Normal.dotm is the data's), and the UI language is not to be changed,
//! so an English Word has to measure them (`tasks/doc/requests/K0144-english-word-styles.md`); then they become data and this file goes. They are used only for a document whose Normal style is not the Japanese
//! template's `a` (what `builtin_styles` asks `is_japanese_template`).
use ibis_doc_model::{FlowStyle, ParaFormat, RunFormat, Rgb, TabAlign, TabChange, TabLeader, TabStop};

const TWIP: i64 = 635;

/// The English template's values over the measured definition of the style whose Word name is `name`.
pub(crate) fn over(name: &str, style: &mut FlowStyle) {
    let stop = |twips: i64, align| TabChange { position: twips * TWIP, stop: Some(TabStop { position: twips * TWIP, align, leader: TabLeader::None }) };
    match name {
        "caption" => {
            style.run = RunFormat { italic: Some(true), size: Some(900), color: Some(Rgb(0x44546A)), ..RunFormat::default() };
            style.para.after = Some(200 * TWIP);
        }
        "table of figures" => style.para = ParaFormat::default(),
        "header" | "footer" => style.para.tabs = vec![stop(4513, TabAlign::Center), stop(9026, TabAlign::Right)],
        _ => {
            if let Some(level) = name.strip_prefix("toc ").and_then(|n| n.parse::<i64>().ok()) {
                let para: &mut ParaFormat = &mut style.para;
                para.left = (level > 1).then(|| (level - 1) * 220 * TWIP);
                para.after = Some(100 * TWIP);
            }
        }
    }
}
