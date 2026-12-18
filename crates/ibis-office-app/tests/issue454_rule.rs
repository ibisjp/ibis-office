// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A number of the UI is written and read in one place, `ibis_calc::ui_number` (`chrome::number_text`, `TypedNumber::parse_typed`), with the decimal
//! separator of the region setting (GitHub issue #454, T08 of `tasks/doc/test-design/issue-454-number-field-decimal-separator.md`).
//!
//! The sources of the screens are searched for what goes around it: `.parse::<f32>()` / `.parse::<f64>()` (with the type on the line too) and a fraction written
//! with fixed digits (`{:.2}`) on a line without `number_text`. Each file that has some is listed with how many and why they are not a number of a field; a new
//! one (or one that went away) fails.
//!
//! A number written out in the source (`"13.5 pt"`, `"1.15"`) and a number with a unit made by a `format!` (`"{pt} pt"`) are looked for too: a label of a menu
//! or of a button goes through `number_text`, or is a text of the tables (`i18n::text` gives the numbers of every text the region's separator).

use std::path::{Path, PathBuf};

/// (file under `crates/`, plain reads of a fraction, plain texts of a fraction, why).
const ALLOWED: &[(&str, usize, usize, &str)] = &[
    ("ibis-office-shell/src/app.rs", 1, 0, "the window's place in the settings"),
    ("ibis-office-shell/src/ai/send_log.rs", 0, 2, "the size of a file (KB, MB)"),
    ("ibis-office-shell/src/autorecover.rs", 0, 2, "the size of a file (KB, MB)"),
    ("ibis-office-shell/src/chrome.rs", 0, 3, "SpinnerSpec::plain_value, whose text format_value gives to number_text"),
    ("ibis-office-shell/src/chrome/lead_marks.rs", 1, 0, "DrawingML"),
    ("ibis-office-shell/src/chrome/length_field.rs", 0, 1, "length_text: number_text after the zeros are cut"),
    ("ibis-office-shell/src/chrome/number_field.rs", 0, 1, "the digits counted for the spec of the field"),
    ("ibis-office-shell/src/chrome/number_stepper.rs", 1, 0, "parse_stepper_text: after half_width_number, the number before the unit"),
    ("ibis-office-shell/src/color_editor.rs", 0, 1, "number_text after the zeros are cut"),
    ("ibis-office-shell/src/crop_units.rs", 0, 1, "number_text after the zeros are cut"),
    ("ibis-office-shell/src/editor.rs", 1, 0, "the zoom in the settings"),
    ("ibis-office-shell/src/font_setup.rs", 1, 2, "a downloaded list; the size of a file"),
    ("ibis-office-shell/src/frame_bench.rs", 0, 10, "a log for the developers"),
    ("ibis-office-shell/src/frame_panel.rs", 0, 2, "number_text after the zeros are cut"),
    ("ibis-office-shell/src/host_file_dialog.rs", 1, 0, "the settings"),
    ("ibis-office-shell/src/ink.rs", 2, 0, "the path of a stroke"),
    ("ibis-office-shell/src/momentum_settings.rs", 1, 0, "the settings"),
    ("ibis-office-shell/src/paragraph_panel.rs", 0, 4, "an array that goes through number_text"),
    ("ibis-office-shell/src/settings.rs", 1, 1, "what the settings hold"),
    ("ibis-office-shell/src/settings_dialog.rs", 2, 0, "the settings"),
    ("ibis-office-shell/src/shape_items.rs", 2, 0, "the size in an SVG"),
    ("ibis-office-shell/src/status_bar.rs", 0, 2, "a whole number of percents"),
    ("ibis-office-docx/src/doc_ui.rs", 0, 1, "number_text after the zeros are cut"),
    ("ibis-office-docx/src/editing.rs", 2, 0, "the size in an SVG"),
    ("ibis-office-docx/src/flow_layout.rs", 0, 4, "the balloon of a tracked change (the page, not a field)"),
    ("ibis-office-docx/src/merge_panel.rs", 2, 0, "the order of the records of a data file"),
    ("ibis-office-docx/src/merge_panel/workflow.rs", 2, 0, "the order of the records of a data file"),
    ("ibis-office-docx/src/page_setup.rs", 0, 3, "pt_str: the branches of number_text"),
    ("ibis-office-docx/src/style_new.rs", 0, 1, "number_text after the zeros are cut"),
    ("ibis-office-docx/src/style_panel.rs", 0, 1, "number_text after the zeros are cut"),
    ("ibis-office-xlsx/src/cell_edit.rs", 1, 0, "a time typed in a cell"),
    ("ibis-office-xlsx/src/clipboard_html.rs", 4, 0, "CSS"),
    ("ibis-office-xlsx/src/conditional.rs", 1, 0, "a formula of a rule"),
    ("ibis-office-xlsx/src/copy_picture.rs", 0, 31, "an SVG"),
    ("ibis-office-xlsx/src/fill.rs", 0, 1, "the 15 digits of a cell's number"),
    ("ibis-office-xlsx/src/filter.rs", 2, 0, "a criterion of the file"),
    ("ibis-office-xlsx/src/import_delimited.rs", 1, 0, "a text file"),
    ("ibis-office-xlsx/src/machine_readability.rs", 1, 0, "the text of a cell"),
    ("ibis-office-xlsx/src/names_list.rs", 1, 0, "a formula of a name"),
    ("ibis-office-xlsx/src/series.rs", 0, 1, "the 15 digits of a cell's number"),
    ("ibis-office-xlsx/src/sheet_view.rs", 1, 0, "the axis of a sparkline of the file"),
    ("ibis-office-xlsx/src/solver_panel.rs", 3, 0, "a constraint as the model has it (the field goes through half_width_number)"),
    ("ibis-office-xlsx/src/validation.rs", 2, 0, "a formula of a rule"),
    ("ibis-office-pptx/src/ink.rs", 0, 1, "a whole number of degrees"),
    ("ibis-office-pptx/src/properties_panel.rs", 0, 1, "the size of a file (MB)"),
    ("ibis-office-pptx/src/threed_and_nav.rs", 0, 2, "a status text for the developers"),
    ("ibis-office-pptx/src/turn3d_curl.rs", 1, 0, "a table of the program"),
    ("ibis-office-pptx/src/turn3d_drape.rs", 1, 0, "a table of the program"),
    ("ibis-office-pptx/src/turn3d_wind.rs", 1, 0, "a table of the program"),
    ("ibis-office-pdf/src/markdown.rs", 0, 2, "Markdown"),
];

/// (file under `crates/`, numbers written out or made with a unit, why they are not a label of the UI).
const LITERALS: &[(&str, usize, &str)] = &[
    ("ibis-office-docx/src/borders_shading.rs", 3, "halves and quarters of a point, as Word's list writes them"),
    ("ibis-office-docx/src/cell_borders.rs", 2, "a list whose labels go through number_text"),
    ("ibis-office-docx/src/flow_layout.rs", 4, "the balloon of a tracked change (the page, not a field)"),
    ("ibis-office-docx/src/paragraph_decorations.rs", 2, "a list whose labels go through number_text"),
    ("ibis-office-docx/src/table_formula_panel.rs", 2, "the code of a number format"),
    ("ibis-office-docx/src/tab_panel.rs", 1, "format_pt is number_text"),
    ("ibis-office-docx/src/toolbar.rs", 2, "spacing() gives its label to number_text"),
    ("ibis-office-xlsx/src/analysis_panel.rs", 7, "the first values of the fields, set with number_text"),
    ("ibis-office-xlsx/src/cell_styles.rs", 1, "the size goes through number_text"),
    ("ibis-office-xlsx/src/clipboard_html.rs", 6, "CSS"),
    ("ibis-office-xlsx/src/context_menu.rs", 4, "a list whose labels go through number_text"),
    ("ibis-office-xlsx/src/pivot_fields.rs", 2, "the code of a number format"),
    ("ibis-office-xlsx/src/query_editor.rs", 1, "the mark of a type of a column"),
    ("ibis-office-xlsx/src/sparkline_dialog.rs", 4, "a list whose labels go through number_text"),
    ("ibis-office-xlsx/src/toolbar.rs", 2, "the code of a number format; a whole size of a text"),
    ("ibis-office-pptx/src/chrome.rs", 4, "a list whose labels go through number_text"),
    ("ibis-office-pptx/src/ink.rs", 1, "the length goes through number_text"),
    ("ibis-office-pptx/src/slideshow.rs", 1, "a whole size of the notes"),
];

const CRATES: [&str; 6] = ["ibis-office-shell", "ibis-office-docx", "ibis-office-xlsx", "ibis-office-pptx", "ibis-office-pdf", "ibis-office-vsdx"];

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())).flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if name != "tests" {
                sources(&path, out);
            }
        } else if name.ends_with(".rs") && name != "tests.rs" && name != "scenario.rs" {
            out.push(path);
        }
    }
}

/// How many texts with fixed digits (`{:.2}`, `{v:.1}`, `{:.*}`, `{value:.decimals$}`) `line` makes.
fn fixed_digits(line: &str) -> usize {
    line.split('{')
        .skip(1)
        .filter_map(|rest| rest.split_once('}'))
        .filter(|(inside, _)| {
            inside.split_once(":.").is_some_and(|(value, digits)| {
                value.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.')) && !digits.is_empty() && digits.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '*' | '$'))
            })
        })
        .count()
}

/// Whether a string of the source is a number with a fraction, alone or with a unit (`13.5 pt`, `1.15`, `0.5x`), or a value with a unit (`{pt} pt`).
fn is_number(text: &str) -> bool {
    let text = text.trim_start_matches(['+', '-']);
    let units = ["pt", "cm", "mm", "in", "x", "%", "s"];
    if let Some((before, unit)) = text.rsplit_once('}') {
        return before.contains('{') && units[..5].contains(&unit.trim_start()) && !before.contains(['<', '=']);
    }
    let number = text.trim_end_matches(|c: char| c.is_ascii_alphabetic() || matches!(c, '%' | ' '));
    let unit = text[number.len()..].trim_start();
    (unit.is_empty() || units.contains(&unit)) && number.split_once('.').is_some_and(|(a, b)| !a.is_empty() && !b.is_empty() && (a.to_owned() + b).bytes().all(|c| c.is_ascii_digit()))
}

/// How many numbers a source writes out in a string, or makes with a unit, without `number_text` (its unit tests left out).
fn literals(source: &str) -> usize {
    code(source)
        .lines()
        .map(str::trim)
        .filter(|line| !line.starts_with("//") && !line.contains("println!") && !line.contains("assert"))
        .map(|line| {
            // What is before each string says whether number_text takes it (`number_text("1.5 pt")`, `number_text(format!("{pt} pt"))`).
            let parts: Vec<&str> = line.split('"').collect();
            (1..parts.len()).step_by(2).filter(|&i| is_number(parts[i]) && !parts[i - 1].trim_end_matches("format!(").ends_with("number_text(")).count()
        })
        .sum()
}

/// (plain reads of a fraction, plain texts of a fraction) of a source, its unit tests left out.
fn around(source: &str) -> (usize, usize) {
    let code = code(source);
    let (mut reads, mut texts) = (0, 0);
    for line in code.lines().map(str::trim) {
        if line.starts_with("//") || line.contains("println!") || line.contains("assert") {
            continue;
        }
        reads += line.matches(".parse::<f32>").count() + line.matches(".parse::<f64>").count();
        if line.contains("f32") || line.contains("f64") {
            reads += line.matches(".parse()").count();
        }
        if !line.contains("number_text(") {
            texts += fixed_digits(line);
        }
    }
    (reads, texts)
}

/// A source without its unit tests.
fn code(source: &str) -> String {
    let source = source.replace("\r\n", "\n");
    // The unit tests (`#[cfg(test)]` and a module with a body, to the `}` at the start of a line) are left out, wherever they are in the file.
    let mut parts = source.split("#[cfg(test)]\nmod ");
    let mut code = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let body = part.lines().next().is_some_and(|l| l.contains('{') && !l.contains('}'));
        code.push_str(if body { part.split_once("\n}\n").map_or("", |(_, rest)| rest) } else { part });
        code.push('\n');
    }
    code
}

#[test]
fn issue454_ui_number_format_parse_rule() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    for name in CRATES {
        sources(&crates.join(name).join("src"), &mut files);
    }
    assert!(files.len() > 300, "the sources of the screens were not found: {}", files.len());
    let mut wrong = Vec::new();
    let mut seen = Vec::new();
    for path in files {
        let name = path.strip_prefix(&crates).unwrap().to_string_lossy().replace('\\', "/");
        let source = std::fs::read_to_string(&path).unwrap();
        let (written, listed) = (literals(&source), LITERALS.iter().find(|l| l.0 == name).map_or(0, |l| l.1));
        if written != listed {
            wrong.push(format!("{name}: {written} numbers written out (\"1.5 pt\", \"{{pt}} pt\") that do not go through chrome::number_text, {listed} are listed"));
        }
        let found = around(&source);
        let allowed = ALLOWED.iter().find(|a| a.0 == name).map_or((0, 0), |a| (a.1, a.2));
        if found != allowed {
            wrong.push(format!("{name}: {} reads and {} texts of a fraction that do not go through chrome::number_text / parse_typed, {} and {} are listed", found.0, found.1, allowed.0, allowed.1));
        }
        seen.push(name);
    }
    wrong.extend(ALLOWED.iter().map(|a| a.0).chain(LITERALS.iter().map(|l| l.0)).filter(|a| !seen.iter().any(|s| s == a)).map(|a| format!("{a}: listed and not there")));
    assert!(wrong.is_empty(), "a number of a field is shown with number_text and read with parse_typed (GitHub issue #454):\n{}", wrong.join("\n"));
    assert!(ALLOWED.iter().all(|a| !a.3.is_empty() && a.1 + a.2 > 0));
    assert!(LITERALS.iter().all(|l| !l.2.is_empty() && l.1 > 0));
}

/// The rule finds what it is for.
#[test]
fn issue454_the_rule_finds_a_number_that_goes_around() {
    assert_eq!(around("let v = text.trim().parse::<f32>().ok();\nlet w: f64 = t.parse().unwrap();"), (2, 0));
    assert_eq!(around("format!(\"{:.2} {v:.1} {:.*} {x} {:02X}\", a, b, c)\n// {:.1}"), (0, 3));
    assert_eq!(around("number_text(format!(\"{:.2}\", a))\n#[cfg(test)]\nmod tests {\n x.parse::<f32>()\n}\nlet v = t.parse::<f64>();"), (1, 0));
    // A number written out: alone, with a unit, or a value with a unit.
    assert_eq!(literals("vec![(\"13.5 pt\".to_string(), 13.5f32), (\"24 pt\".to_string(), 24.0)]\nMenuItem::new(\"spacing.1.15\", \"1.15\")\nformat!(\"{pt} pt\")\nformat!(\"{sp}x\")"), 4);
    assert_eq!(literals("number_text(\"13.5 pt\")\nnumber_text(format!(\"{pt} pt\"))\n// \"1.5 pt\"\nset(\"0.8.12\", \"3pt\", \"a.b\")\n#[cfg(test)]\nmod tests {\n (\"1.5 pt\")\n}\n"), 0);
}
