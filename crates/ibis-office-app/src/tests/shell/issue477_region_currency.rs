// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #477 (`tasks/doc/test-design/issue-477.md`): the currency of the number formats the app offers is the one of the region setting
//! (設定 → 全般 → 地域の設定, or the computer's), not always the yen. T01 to T07 and T09 here; T08 in `ibis-calc/tests/issue477_dollar_region.rs`,
//! T10 in `tests/issue477_currency_rule.rs`, T11 and T12 by hand (`tasks/doc/requests/issue-477-os-check.md`).

use super::Scenario;
use crate::shell::chrome::{MenuEntry, ToolItem};
use crate::xlsx::ext::*;
use crate::xlsx::scenarios::SheetSteps;
use ibis_calc::region::{Region, with_region};

/// What a test opens: a workbook of the repository with numbers in B4 and below.
const BOOK: &str = "test/editing/xlsx-sales.xlsx";
/// Numbers in built-in formats 5 to 8, 42 and 44 that the file does not spell out (`scripts/corpus/issue477_fixtures.py`).
const BUILTIN: &str = "test/fixtures/issue477/builtin_currency_ids.xlsx";
/// The Japanese codes the app has had (they stay for ja-JP: R9).
const JA_CURRENCY: &str = "\"¥\"#,##0;\"¥\"\\-#,##0";
const JA_ACCOUNTING: &str = "_ \"¥\"* #,##0_ ;_ \"¥\"* \\-#,##0_ ;_ \"¥\"* \"-\"_ ;_ @_ ";

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue477_ja_jp_keeps_the_yen_formats", t09_ja_jp_unchanged),
        ("shell::issue477_t01_currency_button_shows_the_regions_sign", t01_button_label),
        ("shell::issue477_t02_currency_button_applies_the_regions_accounting_format", t02_button_applies),
        ("shell::issue477_t03_currency_menu_puts_the_regions_currency_first", t03_menu_first),
        ("shell::issue477_t04_number_format_menu_currency_and_accounting_in_the_regions_sign", t04_number_menu),
        ("shell::issue477_t05_format_pane_currency_in_the_regions_sign", t05_format_pane),
        ("shell::issue477_t06_builtin_currency_ids_shown_in_the_regions_currency", t06_builtin_ids),
        ("shell::issue477_t07_region_setting_takes_effect_without_reopening", t07_setting_live),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

/// Every region of the table (`crates/ibis-calc/data/regions.tsv`, 14), not a few chosen.
fn regions() -> Vec<Region> {
    let all: Vec<Region> = Region::names().iter().map(|n| Region::named(n).unwrap()).collect();
    assert!(all.len() >= 14, "the table of regions: {}", all.len());
    all
}

fn open(file: &str) -> Scenario {
    let mut s = Scenario::open(file);
    s.size(1300., 900.);
    s.click_cell("B4");
    s.settle();
    s
}

/// The toolbar's button `id` (the menu made, as the toolbar opens it).
fn button(s: &mut Scenario, id: &'static str) -> (Option<String>, Vec<MenuEntry>, Option<crate::shell::chrome::Handler>) {
    s.with(move |e, _| {
        e.toolbar_items()
            .into_iter()
            .find_map(|item| match item {
                ToolItem::Button(b) if b.id == id => Some((b.text.as_ref().map(|t| t.to_string()), b.menu.clone().unwrap_or_default(), b.quick.clone().or(b.handler.clone()))),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no toolbar button {id}"))
    })
}

fn items(entries: &[MenuEntry]) -> Vec<(String, String, Option<crate::shell::chrome::Handler>)> {
    entries.iter().filter_map(|m| if let MenuEntry::Item(i) = m { Some((i.id.to_string(), i.label.to_string(), i.handler.clone())) } else { None }).collect()
}

fn run(s: &mut Scenario, handler: crate::shell::chrome::Handler) {
    s.update(move |e, w, cx| handler(e, w, cx));
    s.settle();
}

fn code(s: &mut Scenario) -> String {
    s.with(|e, _| e.current_style().number_format)
}

/// The sign is in the code as a literal (`"£"`, `£`, `[$£-809]`); another region's sign is not (the yen only where it is the region's).
fn has_only_sign(code: &str, region: &Region) -> bool {
    let other = ["¥", "$", "£", "€", "₩", "₽", "₹", "฿", "R$", "CHF", "kr"].iter().filter(|s| !region.currency.contains(**s) && !s.contains(region.currency.as_str()));
    code.contains(region.currency.as_str()) && other.into_iter().all(|o| !code.contains(o))
}

/// T01 (R1): the text of the toolbar's currency button is the region's sign, in every region of the table.
fn t01_button_label() {
    let mut wrong = Vec::new();
    for region in regions() {
        let name = region.name.clone();
        let sign = region.currency.clone();
        with_region(region, || {
            let mut s = open(BOOK);
            let (text, _, _) = button(&mut s, "currency");
            if text.as_deref() != Some(sign.as_str()) {
                wrong.push(format!("{name}: {text:?}, not {sign}"));
            }
        });
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T02 (R1): the left half of the button, before anything is chosen, puts the accounting format of the region's currency on the cell.
fn t02_button_applies() {
    let mut wrong = Vec::new();
    for region in regions() {
        let name = region.name.clone();
        let r = region.clone();
        with_region(region, || {
            let mut s = open(BOOK);
            let (_, _, quick) = button(&mut s, "currency");
            run(&mut s, quick.expect("the currency button does something"));
            let c = code(&mut s);
            if !has_only_sign(&c, &r) {
                wrong.push(format!("{name}: {c}"));
            }
        });
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T03 (R1): the ▼ list has the region's currency first, and choosing it is the same format as the left half.
fn t03_menu_first() {
    let mut wrong = Vec::new();
    for region in regions() {
        let name = region.name.clone();
        let r = region.clone();
        with_region(region, || {
            let mut s = open(BOOK);
            let (_, menu, quick) = button(&mut s, "currency");
            let list = items(&menu);
            let Some((_, label, Some(first))) = list.first().cloned() else {
                wrong.push(format!("{name}: no first item"));
                return;
            };
            if !label.contains(r.currency.as_str()) {
                wrong.push(format!("{name}: first item {label}"));
            }
            run(&mut s, first);
            let chosen = code(&mut s);
            s.click_cell("B5");
            run(&mut s, quick.unwrap());
            if code(&mut s) != chosen {
                wrong.push(format!("{name}: the left half and the first item differ"));
            }
        });
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T04 (R2): 表示形式の詳細 (123 ▼): 通貨 and 会計 put the region's sign; their checked state follows the cell.
fn t04_number_menu() {
    let names = [crate::shell::i18n::text("_xlsx.currency"), crate::shell::i18n::text("_xlsx.accounting")];
    let mut wrong = Vec::new();
    for region in regions() {
        let name = region.name.clone();
        let r = region.clone();
        let names = names.clone();
        with_region(region, || {
            let mut s = open(BOOK);
            for label in &names {
                let (_, menu, _) = button(&mut s, "number-format");
                let Some((_, _, Some(h))) = items(&menu).into_iter().find(|(_, l, _)| l == label) else {
                    wrong.push(format!("{name}: no {label}"));
                    continue;
                };
                run(&mut s, h);
                let c = code(&mut s);
                if !has_only_sign(&c, &r) {
                    wrong.push(format!("{name} {label}: {c}"));
                }
                let (_, menu, _) = button(&mut s, "number-format");
                let checked = menu.iter().any(|m| matches!(m, MenuEntry::Item(i) if i.label.as_ref() == label.as_ref() && i.checked));
                if !checked {
                    wrong.push(format!("{name} {label}: not checked after it was chosen"));
                }
            }
        });
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T05 (R2): セルの書式設定 (the sidebar pane): its 表示形式 drop-down's 通貨 (the 4th item, as in the 123 menu) puts the region's sign on the cell and
/// in the user-defined field. The drop-down is pressed and the item chosen with the keys, as a person does (its list opens on the cell's own format).
fn t05_format_pane() {
    use crate::shell::scenario::button_probe as buttons;
    let mut wrong = Vec::new();
    for name in ["en-GB", "de-DE", "en-US", "ja-JP"] {
        let r = Region::named(name).unwrap();
        let r2 = r.clone();
        with_region(r, || {
            let _probe = buttons::Probe::new();
            let mut s = open(BOOK);
            s.update(|e, w, cx| e.open_custom_format(w, cx));
            s.settle();
            // The list opens on the cell's own format: 通貨 is the 4th (General, 数値, 数値 2 桁, 通貨…), counted from where it opens.
            let before = code(&mut s);
            let from = ["General", "#,##0", "#,##0.00"].iter().position(|f| *f == before).unwrap_or_else(|| panic!("B4's format {before:?} is not one of the first three"));
            buttons::click(&mut s, "cell-format-number");
            for _ in from..3 {
                s.key("down");
            }
            s.key("enter");
            s.settle();
            let field = s.with(|e, cx| e.custom_format_fields().and_then(|f| f.input("code")).map(|i| i.read(cx).value().to_string()).unwrap_or_default());
            let c = code(&mut s);
            if !has_only_sign(&c, &r2) || field != c {
                wrong.push(format!("{name}: cell {c}, field {field}"));
            }
        });
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T06 (R4): numbers in the built-in formats 5 to 8, 42 and 44 that the file does not spell out are shown in the region's currency. The texts are
/// Excel's under each region (`test/fixtures/issue477/builtin.windows.tsv`: en-US measured in Excel; 12 other regions from Windows' own currency formatting, the design's §2).
fn t06_builtin_ids() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let golden = std::fs::read_to_string(root.join("test/fixtures/issue477/builtin.windows.tsv")).unwrap();
    // The rows by region, the workbook opened once a region.
    let mut regions: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for line in golden.lines().filter(|l| !l.starts_with('#') && !l.starts_with("region\t")) {
        let f: Vec<&str> = line.split('\t').collect();
        match regions.last_mut() {
            Some((name, rows)) if name == f[0] => rows.push((f[1].into(), f[2].into())),
            _ => regions.push((f[0].into(), vec![(f[1].into(), f[2].into())])),
        }
    }
    assert!(regions.len() >= 13, "the table has the regions ({})", regions.len());
    let mut wrong = Vec::new();
    for (name, rows) in regions {
        with_region(Region::named(&name).unwrap(), || {
            let mut s = open(BUILTIN);
            for (cell, excel) in &rows {
                let shown = s.shown(cell);
                if one_space(&shown) != one_space(excel) {
                    wrong.push(format!("{name} {cell}: {shown:?}, Excel {excel:?}"));
                }
            }
        });
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Runs of white space as one space (the accounting formats fill the cell with spaces).
fn one_space(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// T07 (R6): choosing another region in the settings changes the button of the open workbook without opening it again, and back.
fn t07_setting_live() {
    /// The settings folder of the test, and the region and folder put back however the test ends (a panic too: the next scenarios run in the same process).
    struct Settings(std::path::PathBuf);
    impl Drop for Settings {
        fn drop(&mut self) {
            ibis_calc::region::set_current(Region::legacy());
            // SAFETY: scenarios run one after another.
            unsafe { std::env::remove_var("IBIS_SETTINGS_DIR") };
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/scenario/issue477/settings");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // SAFETY: as above.
    unsafe { std::env::set_var("IBIS_SETTINGS_DIR", &dir) };
    let _settings = Settings(dir);
    let mut s = open(BOOK);
    let mut seen = Vec::new();
    for name in ["en-GB", "ja-JP", "de-DE"] {
        crate::shell::settings::set(crate::shell::region_setting::KEY, name);
        crate::shell::region_setting::apply();
        s.settle();
        seen.push((name, button(&mut s, "currency").0));
    }
    assert_eq!(seen, vec![("en-GB", Some("£".to_string())), ("ja-JP", Some("¥".to_string())), ("de-DE", Some("€".to_string()))]);
}

/// T09 (R9, a guard): in ja-JP the button, its first item and 123 ▼'s 通貨・会計 are the codes they have been.
fn t09_ja_jp_unchanged() {
    with_region(Region::named("ja-JP").unwrap(), || {
        let mut s = open(BOOK);
        let (text, menu, quick) = button(&mut s, "currency");
        assert_eq!(text.as_deref(), Some("¥"));
        run(&mut s, quick.unwrap());
        assert_eq!(code(&mut s), JA_ACCOUNTING, "the left half");
        assert!(items(&menu).first().is_some_and(|(id, _, _)| id == "xlsx.currency.jpy"), "the yen first");
        let label = crate::shell::i18n::text("_xlsx.currency");
        let (_, menu, _) = button(&mut s, "number-format");
        let (_, _, h) = items(&menu).into_iter().find(|(_, l, _)| *l == label.as_ref()).expect("通貨 in 123 ▼");
        run(&mut s, h.unwrap());
        assert_eq!(code(&mut s), JA_CURRENCY, "123 ▼ 通貨");
    });
}
