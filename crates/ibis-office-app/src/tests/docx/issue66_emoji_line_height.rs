// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #66 (reopened, 0.8.10): a line that holds some emoji is higher than Word's (in a Japanese document the lines are on a grid of 18 pt, and in ibisOffice some lines take
//! one and a half or two lines of it). Test design `tasks/doc/test-design/issue-66-reopen.md` (T2, T3).
//!
//! The documents are Word's own (`scripts/corpus/word_emoji_line_truth_win.ps1`: Word's default new document, 游明朝 10.5 pt, a grid of 18 pt; the text of the reporter's comment
//! `issues/comments/6463243246`, and the same text a cluster to a paragraph) and the baselines are the ones of Word's PDFs of them (`test/editing/issue66/*-word-baselines.tsv`:
//! one line to a paragraph, pt from the top of the page). The line of a paragraph here is `Item::Line` (its top `y`, `base` the baseline's distance from it).

use crate::docx::flow_layout::Item;

/// The first line of every paragraph, in order: (the page, the paragraph's id, the baseline in pt from the page's top, the line's height).
fn ibis_lines(docx: &str) -> Vec<(usize, u32, f32, f32)> {
    let path = ibis_doc_model::test_fixture::require("editing/issue66").join(docx);
    let mut presentation = ibis_formats::read(&std::fs::read(path).expect("the file")).expect("a document");
    let (_platform, mut cx) = crate::export::headless_app();
    cx.allow_parking();
    let resources = cx.update(|app| {
        let mut resources = crate::render::shape_view::Resources::new(&presentation, app);
        resources.print = true;
        resources.exact = true;
        resources.preload.wait_all();
        resources
    });
    crate::docx::flow_layout::update_fields_on_open(&mut presentation, &resources);
    let pages = crate::docx::flow_layout::pages(presentation.flow.as_ref().expect("a flowing document"), &resources);
    let mut out: Vec<(usize, u32, f32, f32)> = Vec::new();
    for (number, page) in pages.pages.iter().enumerate() {
        for item in &page.items {
            if let Item::Line { para, y, h, base, vertical: false, .. } = item {
                if !out.iter().any(|l| l.1 == *para) {
                    out.push((number, *para, *y + *base, *h));
                }
            }
        }
    }
    out
}

/// Word's baselines (page, pt from the top of the page), one to a paragraph.
fn word_baselines(tsv: &str) -> Vec<(u32, f32)> {
    let path = ibis_doc_model::test_fixture::require("editing/issue66").join(tsv);
    std::fs::read_to_string(path).expect("the table").lines().filter(|l| !l.starts_with('#') && !l.starts_with("paragraph")).map(|l| {
        let f: Vec<&str> = l.split('\t').collect();
        (f[1].parse().unwrap(), f[2].parse().unwrap())
    }).collect()
}

/// The distance from each paragraph's baseline to the next one's, where both are on the same page, in ibisOffice and in Word: the paragraphs where they differ by more than 0.15 pt.
fn pitch_differences(docx: &str, tsv: &str, tolerance: f32, text_of: &dyn Fn(usize) -> String) -> (usize, Vec<String>) {
    let (ours, word) = (ibis_lines(docx), word_baselines(tsv));
    assert_eq!(ours.len(), word.len(), "a line to a paragraph, in ibisOffice and in Word");
    let mut bad = Vec::new();
    let mut compared = 0;
    for k in 0..ours.len() - 1 {
        if ours[k].0 != ours[k + 1].0 || word[k].0 != word[k + 1].0 {
            continue;
        }
        compared += 1;
        let (a, b) = (ours[k + 1].2 - ours[k].2, word[k + 1].1 - word[k].1);
        if (a - b).abs() > tolerance {
            bad.push(format!("paragraph {} -> {}: ibisOffice {a:.2} pt, Word {b:.2} pt (line heights {:.2} and {:.2}) {}", k + 1, k + 2, ours[k].3, ours[k + 1].3, text_of(k)));
        }
    }
    (compared, bad)
}

fn code_points(s: &str) -> String {
    s.chars().map(|c| format!("U+{:04X}", c as u32)).collect::<Vec<_>>().join(" ")
}

fn lines_of(txt: &str) -> Vec<String> {
    let path = ibis_doc_model::test_fixture::require("editing/issue66").join(txt);
    std::fs::read_to_string(path).expect("the text").lines().filter(|l| !l.is_empty()).map(str::to_string).collect()
}

/// T2: the reporter's 61 paragraphs (six emoji each): every line is where Word puts it.
#[test]

fn issue66_t2_reporter_rows_match_word() {
    if !["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some()) { return; }
    let text = lines_of("reporter-lines.txt");
    let (compared, bad) = pitch_differences("reporter.docx", "reporter-word-baselines.tsv", 0.15, &|k| code_points(&text[k]));
    assert!(compared >= 55, "{compared} pairs of lines compared");
    assert!(bad.is_empty(), "{} of {compared} line distances differ from Word:\n{}", bad.len(), bad.join("\n"));
}

/// T3: the same text a cluster (an emoji with its VS16, ZWJ, skin tone) to a paragraph: the clusters that widen their line.
#[test]

fn issue66_t3_reporter_rows_one_cluster_each() {
    if !["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some()) { return; }
    let text = lines_of("clusters.txt");
    let (compared, bad) = pitch_differences("clusters.docx", "clusters-word-baselines.tsv", 0.15, &|k| code_points(&text[k]));
    assert!(compared >= 300, "{compared} pairs of lines compared");
    // Which clusters make their own line taller than the grid's 18 pt (a line of 36 pt takes two lines of it), for the report of which characters widen.
    let tall: Vec<String> = ibis_lines("clusters.docx").iter().enumerate().filter(|(_, l)| (l.3 - 18.0).abs() > 0.01).map(|(k, l)| format!("{} ({:.2} pt)", code_points(&text[k]), l.3)).collect();
    assert!(bad.is_empty(), "{} of {compared} line distances differ from Word; {} clusters have a line that is not 18 pt high:\n{}\n{}", bad.len(), tall.len(), tall.join("\n"), bad.join("\n"));
}

/// The documents of `test/editing/issue66/variants/` (`scripts/corpus/gen_emoji_line_variants.py`: the reporter's text in other body typefaces, sizes, grids and line spacings, each with Word's
/// baselines): the names, or none where the directory is not there.
fn variants() -> Vec<String> {
    let dir = ibis_doc_model::test_fixture::require("editing/issue66/variants");
    let Ok(read) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut names: Vec<String> = read.flatten().filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".docx")).map(str::to_string)).collect();
    names.sort();
    names
}

fn variant_differences() -> (usize, Vec<String>) {
    let names = variants();
    assert!(names.len() >= 20, "{} variants", names.len());
    let text = lines_of("reporter-lines.txt");
    let mut report = Vec::new();
    let mut checked = 0;
    for name in names.iter() {
        checked += 1;
        // The `probe-` documents have a line of あ between their lines (あ, あ, 💋, あ, ⌛, あ, ⌛⏳⌚⏰⏱️⏲️, あ, ✂️, あ, 📏📐✂️🗃️🗄️🗑️, あ, 💋⚽, あ, Aあ, あ, A💋, あ).
        let label = |k: usize| if name.starts_with("probe-") { format!("line {} of the probe", k + 1) } else { code_points(&text[k.min(text.len() - 1)]) };
        // ＭＳ 明朝's lines are placed in Word's 600 dpi pixels (`line_pixels`: 0.12 pt, so within 0.07 pt of Word's PDF); the others in points, within 0.15 pt.
        let tolerance = if name.starts_with("msmincho") || name.starts_with("probe-msmincho") { 0.07 } else { 0.15 };
        let (compared, bad) = pitch_differences(&format!("variants/{name}.docx"), &format!("variants/{name}-word-baselines.tsv"), tolerance, &label);
        if !bad.is_empty() {
            report.push(format!("{name}: {} of {compared} line distances differ:
  {}", bad.len(), bad.iter().take(6).cloned().collect::<Vec<_>>().join("
  ")));
        }
    }
    (checked, report)
}

/// T4 and T5: the reporter's text in the body typefaces 游明朝, 游ゴシック, ＭＳ 明朝, Calibri and Century at 10.5, 12 and 24 pt on the grid, and in 游明朝 and Calibri at 10.5 pt without the grid and with
/// a multiple of 1.15, an exact and an at-least line of 18 pt (29 documents, Word's baselines of each), and the three `probe-` documents (lines of あ between lines of emoji in 游明朝 and ＭＳ 明朝,
/// at least 18 pt with and without the grid): every line is where Word puts it. An at-least line puts the baseline `below` over its bottom
/// (`text_metrics`), on a grid that the text's own grids reach it is the single line's (`placed_by`), the emoji of a run of ＭＳ 明朝 are not given ＭＳ 明朝's room (`drawn_as_emoji`), and a line of both has the room below its baseline of the larger of the two (`ms_mixed_ascent`: the ＭＳ 明朝 characters' 0.289 em, not the emoji's 0.251 em).
#[test]
fn issue66_t4_t5_reporter_rows_in_other_typefaces_sizes_grids_and_spacings() {
    if !["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some()) { return; }
    let (checked, report) = variant_differences();
    assert!(checked >= 32, "{checked} variants");
    assert!(report.is_empty(), "{} of {checked} variants differ from Word:
{}", report.len(), report.join("
"));
}

/// The data lines of a file of `test/unicode-emoji-16.0/` (Unicode 16.0, Unicode-3.0 licence; not in the repository: `None` where the folder is not there): the fields before the `#`, split at `;`.
fn unicode_lines(file: &str) -> Option<Vec<Vec<String>>> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/unicode-emoji-16.0").join(file);
    let text = std::fs::read_to_string(path).ok()?;
    Some(text.lines().map(|l| l.split('#').next().unwrap_or("").trim()).filter(|l| !l.is_empty()).map(|l| l.split(';').map(|f| f.trim().to_string()).collect()).collect())
}

/// T6: the list of every emoji (`scripts/corpus/gen_emoji_line_probes.py list`) has the four kinds of the four files and as many entries as they have lines: every character of
/// Emoji_Presentation, every text-default emoji with U+FE0F, the keycaps, flags, tag flags and modifier sequences, every ZWJ sequence. Where the Unicode data is not there, nothing is checked.
#[test]
fn issue66_t6_the_emoji_list_is_complete() {
    if !["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some()) { return; }
    let (Some(data), Some(variation), Some(sequences), Some(zwj)) = (unicode_lines("emoji-data.txt"), unicode_lines("emoji-variation-sequences.txt"), unicode_lines("emoji-sequences.txt"), unicode_lines("emoji-zwj-sequences.txt")) else {
        eprintln!("test/unicode-emoji-16.0 is not there: the list of emoji is not checked");
        return;
    };
    let presentation: usize = data.iter().filter(|f| f.get(1).is_some_and(|p| p == "Emoji_Presentation")).map(|f| {
        let (lo, hi) = f[0].split_once("..").unwrap_or((&f[0], &f[0]));
        usize::from_str_radix(hi, 16).unwrap() - usize::from_str_radix(lo, 16).unwrap() + 1
    }).sum();
    let text_default = variation.iter().filter(|f| f.get(1).is_some_and(|s| s == "emoji style") && f[0].split(' ').count() == 2 && f[0].ends_with("FE0F")).count();
    let of_kind = |kind: &str| sequences.iter().filter(|f| f.get(1).is_some_and(|k| k == kind) && !f[0].contains("..")).count();
    // The numbers the files have in Unicode 16.0 (the table counts what the lines say, these guard against a file cut short).
    assert!(presentation >= 1_200, "{presentation} characters of Emoji_Presentation");
    assert!(text_default >= 350, "{text_default} text-default emoji with U+FE0F");
    assert_eq!(of_kind("Emoji_Keycap_Sequence"), 12);
    assert!(of_kind("RGI_Emoji_Flag_Sequence") >= 250);
    assert_eq!(of_kind("RGI_Emoji_Tag_Sequence"), 3);
    assert!(of_kind("RGI_Emoji_Modifier_Sequence") >= 600);
    assert!(zwj.len() >= 1_300, "{} ZWJ sequences", zwj.len());
}
