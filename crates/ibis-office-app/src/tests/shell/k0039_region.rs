// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0039 (design `tasks/doc/design/K0039-region-measure.md`): 設定 > 一般 > 地域の設定 (`app.region.name`): the choices, the system's own values, the keywords of `locale -k`, and the setting
//! changing how typed text is read. The scenario's settings are in a folder of its own and the app's region goes back to the legacy reading at the end.

use super::Scenario;
use ibis_calc::CellValue;
use ibis_calc::input::{DateOrder, Typed, parse_input};
use ibis_calc::region::Region;
use ibis_office_shell::region_setting as setting;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0039_the_setting_stands_for_the_system_or_a_named_region", choices),
        ("shell::k0039_the_systems_own_regional_values_are_read", system_values),
        ("shell::k0039_locale_keywords_and_c_date_formats_make_a_region", locale_keywords),
        ("shell::k0039_the_setting_changes_how_typed_text_is_read", typed_text),
        ("shell::k0039_settings_general_has_the_region_dropdown", dropdown),
    ]
}

/// Puts the app's reading back to the legacy one, and the scenario's settings back, whatever happens.
struct Reset(std::path::PathBuf);

impl Reset {
    fn new(name: &str) -> Self {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/scenario/k0039").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // SAFETY: scenarios run one after another.
        unsafe { std::env::set_var("IBIS_SETTINGS_DIR", &dir) };
        Self(dir)
    }
}

impl Drop for Reset {
    fn drop(&mut self) {
        ibis_calc::region::set_current(Region::legacy());
        // SAFETY: as above.
        unsafe { std::env::remove_var("IBIS_SETTINGS_DIR") };
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn choices() {
    let _reset = Reset::new("choices");
    assert_eq!(setting::chosen(), "system", "not set: the system's");
    let choices = setting::choices();
    assert_eq!(choices[0], "system");
    assert!(!choices.iter().any(|c| c == "legacy"), "the dropdown has no \"legacy\" reading any more: {choices:?}");
    assert!(choices.len() == 15 && choices.iter().any(|c| c == "de-DE") && choices.iter().any(|c| c == "ja-JP"), "{choices:?}");
    // An old stored value `legacy` is the system's.
    assert_eq!(setting::region_for("legacy"), setting::system());
    let de = setting::region_for("de-DE");
    assert_eq!((de.decimal, de.thousands, de.date_order), (',', '.', DateOrder::Dmy));
    // A name the table does not have is the system's (no panic, a region that reads). Not "is not the legacy reading": where the system has no region to say (LANG=C, a
    // container; the web version) the system's own is the legacy reading.
    assert_eq!(setting::region_for("xx-XX"), setting::system());
    ibis_office_shell::settings::set(setting::KEY, "fr-FR");
    assert_eq!(setting::chosen(), "fr-FR");
    assert_eq!(setting::from_setting().name, "fr-FR");
}

fn system_values() {
    let _reset = Reset::new("system");
    let region = setting::system();
    // Whatever computer this is, its values make sense: a decimal separator that is not the thousands separator, an order and a separator.
    assert_ne!(region.decimal, region.thousands, "{region:?}");
    assert!(region.grouping.iter().all(|g| *g > 0), "{region:?}");
    assert!(!region.currency.is_empty(), "{region:?}");
    // The number the computer's own settings spell is read, and the same number in the other style is not.
    let spelled = format!("1{}234{}5", region.thousands, region.decimal);
    let typed = if region.thousands.is_whitespace() { "1 234".to_string() + &region.decimal.to_string() + "5" } else { spelled };
    assert_eq!(ibis_calc::region::read_number(&typed, &region).map(|n| n.value), Some(1234.5), "{typed:?} by {region:?}");
}

fn locale_keywords() {
    let german = "decimal_point=\",\"\nthousands_sep=\".\"\ngrouping=3;3\nd_fmt=\"%d.%m.%Y\"\ncurrency_symbol=\"\u{20ac}\"\n";
    let de = setting::region_from_locale_keywords("de-DE", german).unwrap();
    assert_eq!((de.decimal, de.thousands, de.list_separator, de.date_order, de.date_separator), (',', '.', ';', DateOrder::Dmy, '.'));
    assert_eq!(de.grouping, vec![3]);
    assert_eq!(de.currency, "\u{20ac}");
    let american = "decimal_point=\".\"\nthousands_sep=\",\"\ngrouping=3;3\nd_fmt=\"%m/%d/%Y\"\ncurrency_symbol=\"$\"\n";
    let us = setting::region_from_locale_keywords("en-US", american).unwrap();
    assert_eq!((us.decimal, us.thousands, us.list_separator, us.date_order, us.date_separator), ('.', ',', ',', DateOrder::Mdy, '/'));
    let indian = "decimal_point=\".\"\nthousands_sep=\",\"\ngrouping=3;2\nd_fmt=\"%d-%m-%Y\"\ncurrency_symbol=\"\u{20b9}\"\n";
    assert_eq!(setting::region_from_locale_keywords("en-IN", indian).unwrap().grouping, vec![3, 2]);
    assert!(setting::region_from_locale_keywords("x", "decimal_point=\".\"\n").is_none(), "no date format: no region");
    assert_eq!(setting::order_of_c_date_format("%Y-%m-%d"), Some((DateOrder::Ymd, '-')));
    assert_eq!(setting::order_of_c_date_format("%d/%m/%y"), Some((DateOrder::Dmy, '/')));
    assert_eq!(setting::order_of_c_date_format("%e %B %Y"), Some((DateOrder::Dmy, '/')), "no separator: the slash");
    assert_eq!(setting::order_of_c_date_format("%x"), None);
    // The region made from the keywords reads like the table's.
    assert_eq!(ibis_calc::region::read_number("1.234,5", &de).map(|n| n.value), Some(1234.5));
    assert_eq!(ibis_calc::region::read_number("1.234,5", &us), None);
}

fn typed_text() {
    let _reset = Reset::new("typed");
    let number = |t: &str| match parse_input(t, false) {
        Typed::Value(CellValue::Number(n), _) => Some(n),
        _ => None,
    };
    // Not set up (the legacy reading): as before.
    assert_eq!(number("1,5"), None);
    assert_eq!(number("1,234.5"), Some(1234.5));
    ibis_office_shell::settings::set(setting::KEY, "de-DE");
    setting::apply();
    assert_eq!(number("1,5"), Some(1.5), "the German decimal comma");
    assert_eq!(number("1.234,5"), Some(1234.5));
    assert_eq!(number("1,234.5"), None);
    let date = |t: &str| match parse_input(t, false) {
        Typed::Value(CellValue::Number(n), Some(f)) if f.contains(['y', 'd']) => Some(n),
        _ => None,
    };
    assert_eq!(date("3.4.2026"), Some(ibis_calc::eval::convert::serial_from_date(2026, 4, 3, false) as f64), "day first, the point as the separator");
    ibis_office_shell::settings::set(setting::KEY, "en-US");
    setting::apply();
    assert_eq!(date("3/4/2026"), Some(ibis_calc::eval::convert::serial_from_date(2026, 3, 4, false) as f64), "month first");
    assert_eq!(number("1,5"), None);
    // A stored `legacy` (the old reading) reads as the system's.
    ibis_office_shell::settings::set(setting::KEY, "legacy");
    setting::apply();
    assert_eq!(ibis_calc::region::current().name, setting::system().name);
}

fn dropdown() {
    use crate::shell::scenario::button_probe as buttons;
    let _reset = Reset::new("dropdown");
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    s.update(|e, w, cx| e.open_settings(0, w, cx));
    s.settle();
    s.screenshot("settings-general-region");
    assert!(buttons::bounds("settings-region").is_some(), "the dropdown of the regional setting: {:?}", buttons::all());
}
