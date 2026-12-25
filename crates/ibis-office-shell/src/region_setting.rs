// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! 設定 > 一般 > 地域の設定: how text is read as a number or a date (GitHub issue K0039; design `tasks/doc/design/K0039-region-measure.md`, 6). The setting `app.region.name` is
//!
//! * `system` (the default): the settings of the computer, read from the system (Windows: `GetLocaleInfoEx` of the user's locale, with the user's own overrides, as Excel reads
//!   them; macOS and Linux: the `locale -k` of glibc and the BSD libc). Where the system cannot say (the web version), the table of what Windows had in the regions Excel was measured in
//!   (`ibis_calc::region::Region::named`) by the language of the environment, else the plain reading (`Region::legacy`, kept inside only);
//! * a name of the table (`de-DE`, `en-US`…). An old value `legacy` (the reading ibisOffice had before regions, which the dropdown no longer offers; user decision 2026-11-28) is
//!   the system's, as any name the table does not have.
//!
//! [`apply`] makes the choice the reading of the app (`ibis_calc::region::set_current`); the app does it at its start and when the setting changes.

use ibis_calc::input::DateOrder;
use ibis_calc::region::Region;

/// The setting's key (`commandNamingRule.md`, D).
pub const KEY: &str = "app.region.name";
/// Read by the settings of the system.
pub const SYSTEM: &str = "system";

/// What the setting says (not set: `system`).
pub fn chosen() -> String {
    crate::settings::get(KEY).map(|v| v.trim().to_string()).filter(|v| !v.is_empty()).unwrap_or_else(|| SYSTEM.to_string())
}

/// The region the setting asks for.
pub fn from_setting() -> Region {
    region_for(&chosen())
}

/// The region a value of the setting stands for (an unknown name is the system's).
pub fn region_for(value: &str) -> Region {
    match value {
        SYSTEM => system(),
        name => Region::named(name).unwrap_or_else(system),
    }
}

/// The picture of a date in numbers in the order of the region setting (month first, day first, else year first).
pub fn numeric_date_picture() -> &'static str {
    match from_setting().date_order {
        DateOrder::Mdy => "MM/dd/yyyy",
        DateOrder::Dmy => "dd/MM/yyyy",
        _ => "yyyy/MM/dd",
    }
}

/// Make the setting the reading of the app.
pub fn apply() {
    ibis_calc::region::set_current(from_setting());
}

/// The values of the dropdown: `system`, then the names of the table.
pub fn choices() -> Vec<String> {
    let mut v = vec![SYSTEM.to_string()];
    v.extend(Region::names());
    v
}

/// The settings of the computer (the legacy reading where the system cannot say).
pub fn system() -> Region {
    os::read().unwrap_or_else(|| language_of_environment().and_then(|n| Region::named(&n)).unwrap_or_else(Region::legacy))
}

/// `ja_JP.UTF-8` → `ja-JP` (the language of `LC_ALL`, `LC_NUMERIC` or `LANG`; a table name when there is one for it, else the language alone).
fn language_of_environment() -> Option<String> {
    let value = ["LC_ALL", "LC_NUMERIC", "LANG"].iter().filter_map(|k| std::env::var(k).ok()).find(|v| !v.is_empty() && v != "C" && v != "POSIX")?;
    let base = value.split(['.', '@']).next()?.replace('_', "-");
    if Region::named(&base).is_some() {
        return Some(base);
    }
    let language = base.split('-').next()?.to_ascii_lowercase();
    Region::names().into_iter().find(|n| n.to_ascii_lowercase().starts_with(&format!("{language}-")))
}

/// The date order and separator of a date format of the C library (`%m/%d/%Y`, `%d.%m.%Y`, `%Y-%m-%d`).
pub fn order_of_c_date_format(format: &str) -> Option<(DateOrder, char)> {
    let mut order = String::new();
    let mut separator = None;
    let mut chars = format.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '%' {
            if chars.peek() == Some(&'-') || chars.peek() == Some(&'_') {
                chars.next();
            }
            match chars.next()? {
                'Y' | 'y' | 'G' | 'C' => order.push('Y'),
                'm' | 'b' | 'B' | 'h' => order.push('M'),
                'd' | 'e' => order.push('D'),
                _ => {}
            }
        } else if separator.is_none() && !c.is_alphanumeric() && !c.is_whitespace() {
            separator = Some(c);
        }
    }
    let order = match order.as_str() {
        "MDY" => DateOrder::Mdy,
        "DMY" => DateOrder::Dmy,
        "YMD" => DateOrder::Ymd,
        _ => return None,
    };
    Some((order, separator.unwrap_or('/')))
}

/// A `Region` from the answer of `locale -k decimal_point thousands_sep grouping d_fmt currency_symbol` and the order of a currency amount
/// ([`CURRENCY_ORDER_KEYWORDS`]) (glibc and the BSD libc print `key="value"` lines; `grouping` is `3;3`).
/// The list separator is the one a language with a decimal comma uses (`;`), else the comma: the C library has none.
pub fn region_from_locale_keywords(name: &str, output: &str) -> Option<Region> {
    let value = |key: &str| -> Option<String> {
        output.lines().find_map(|l| {
            let (k, v) = l.split_once('=')?;
            (k.trim() == key).then(|| v.trim().trim_matches('"').to_string())
        })
    };
    let decimal = value("decimal_point")?.chars().next()?;
    // An empty thousands separator (a locale with none) is a space that nothing typed matches: use the usual one of the decimal.
    let thousands = value("thousands_sep").and_then(|s| s.chars().next()).unwrap_or(if decimal == ',' { '.' } else { ',' });
    let grouping = value("grouping").unwrap_or_else(|| "3;3".into());
    let first_group = grouping.split(';').next().and_then(|g| g.parse::<usize>().ok()).unwrap_or(3);
    let second_group = grouping.split(';').nth(1).and_then(|g| g.parse::<usize>().ok()).unwrap_or(first_group);
    let grouping = if second_group == first_group { format!("{first_group};0") } else { format!("{first_group};{second_group};0") };
    let (order, separator) = order_of_c_date_format(&value("d_fmt")?)?;
    let currency = value("currency_symbol").filter(|c| !c.is_empty() && !c.starts_with(['-', '+', '.'])).unwrap_or_else(|| "$".into());
    let list = if decimal == ',' { ';' } else { ',' };
    let region = Region::from_settings(name, decimal, thousands, &grouping, list, order, separator, &currency);
    let number = |key: &str| value(key).and_then(|v| v.parse::<i32>().ok());
    let order = currency_order_of_c(
        number("p_cs_precedes"),
        number("p_sep_by_space"),
        number("n_cs_precedes"),
        number("n_sep_by_space"),
        number("n_sign_posn"),
    );
    Some(match order {
        Some((positive, negative)) => region.with_currency_order(positive, negative),
        None => region,
    })
}

/// The keywords of `locale -k` that say the order of a currency amount (the C library's `localeconv`).
pub const CURRENCY_ORDER_KEYWORDS: [&str; 5] = ["p_cs_precedes", "p_sep_by_space", "n_cs_precedes", "n_sep_by_space", "n_sign_posn"];

/// The C library's order of a currency amount (POSIX `localeconv`: whether the sign precedes the number, whether a space is between, where the
/// minus goes) as Windows' LOCALE_ICURRENCY and LOCALE_INEGCURR (#477). None where the library does not say (CHAR_MAX, 127).
pub fn currency_order_of_c(p_precedes: Option<i32>, p_space: Option<i32>, n_precedes: Option<i32>, n_space: Option<i32>, n_sign: Option<i32>) -> Option<(u8, u8)> {
    let (p_precedes, p_space, n_precedes, n_space, n_sign) = (p_precedes?, p_space?, n_precedes?, n_space?, n_sign?);
    if ![p_precedes, n_precedes].iter().all(|v| (0..=1).contains(v)) || ![p_space, n_space].iter().all(|v| (0..=2).contains(v)) || !(0..=4).contains(&n_sign) {
        return None;
    }
    let positive = match (p_precedes == 1, p_space > 0) {
        (true, false) => 0,
        (false, false) => 1,
        (true, true) => 2,
        (false, true) => 3,
    };
    // Windows' patterns: 0 ($n) 1 -$n 2 $-n 3 $n- 4 (n$) 5 -n$ 6 n-$ 7 n$- 8 -n $ 9 -$ n 10 n $- 11 $ n- 12 $ -n 13 n- $ 14 ($ n) 15 (n $).
    let negative = match (n_sign, n_precedes == 1, n_space > 0) {
        (0, true, false) => 0,
        (0, true, true) => 14,
        (0, false, false) => 4,
        (0, false, true) => 15,
        (1 | 3, true, false) => 1,
        (1 | 3, true, true) => 9,
        (1, false, false) => 5,
        (1, false, true) => 8,
        (2, true, false) => 3,
        (2, true, true) => 11,
        (2 | 4, false, false) => 7,
        (2 | 4, false, true) => 10,
        (3, false, false) => 6,
        (3, false, true) => 13,
        (4, true, false) => 2,
        (4, true, true) => 12,
        _ => return None,
    };
    Some((positive, negative))
}

#[cfg(windows)]
mod os {
    use super::*;

    // The system's own calls (kernel32), without the `windows` crate's feature for globalization.
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultLocaleName(name: *mut u16, len: i32) -> i32;
        fn GetLocaleInfoEx(name: *const u16, kind: u32, data: *mut u16, len: i32) -> i32;
    }

    const LOCALE_SLIST: u32 = 0x0C;
    const LOCALE_SDECIMAL: u32 = 0x0E;
    const LOCALE_STHOUSAND: u32 = 0x0F;
    const LOCALE_SGROUPING: u32 = 0x10;
    const LOCALE_SCURRENCY: u32 = 0x14;
    const LOCALE_ICURRENCY: u32 = 0x1B;
    const LOCALE_INEGCURR: u32 = 0x1C;
    const LOCALE_SSHORTDATE: u32 = 0x1F;
    const LOCALE_IDATE: u32 = 0x21;

    fn info(name: &[u16], kind: u32) -> Option<String> {
        let mut buffer = [0u16; 128];
        // SAFETY: `name` ends with a 0; `buffer` is as long as it says.
        let n = unsafe { GetLocaleInfoEx(name.as_ptr(), kind, buffer.as_mut_ptr(), buffer.len() as i32) };
        (n > 1).then(|| String::from_utf16_lossy(&buffer[..n as usize - 1]))
    }

    pub fn read() -> Option<Region> {
        let mut name = [0u16; 86];
        // SAFETY: the buffer is as long as it says.
        let n = unsafe { GetUserDefaultLocaleName(name.as_mut_ptr(), name.len() as i32) };
        if n <= 1 {
            return None;
        }
        let locale = &name[..n as usize];
        let text = String::from_utf16_lossy(&name[..n as usize - 1]);
        let ch = |kind: u32| info(locale, kind).and_then(|s| s.chars().next());
        let order = match info(locale, LOCALE_IDATE)?.as_str() {
            "0" => DateOrder::Mdy,
            "1" => DateOrder::Dmy,
            _ => DateOrder::Ymd,
        };
        let short = info(locale, LOCALE_SSHORTDATE)?;
        let separator = short.chars().find(|c| !c.is_ascii_alphabetic() && *c != '\'').unwrap_or('/');
        let region = Region::from_settings(&text, ch(LOCALE_SDECIMAL)?, ch(LOCALE_STHOUSAND).unwrap_or(','), &info(locale, LOCALE_SGROUPING).unwrap_or_else(|| "3;0".into()), ch(LOCALE_SLIST).unwrap_or(','), order, separator, &info(locale, LOCALE_SCURRENCY).unwrap_or_else(|| "$".into()));
        // The order of a currency amount (#477: the currency formats are built from it, as Excel builds its own).
        let number = |kind: u32| info(locale, kind).and_then(|v| v.trim().parse::<u8>().ok());
        Some(match (number(LOCALE_ICURRENCY), number(LOCALE_INEGCURR)) {
            (Some(positive), Some(negative)) => region.with_currency_order(positive, negative),
            _ => region,
        })
    }
}

/// The locale the process runs in, for `locale -k`: `LC_ALL`, `LC_NUMERIC` or `LANG` of the environment (`de_DE.UTF-8`); none when there is none, or it is the C locale
/// (`C`, `POSIX`: the C library has no region to say). A macOS app started from the Finder or the Dock has no such variable at all: `apple_locale` (the system's own setting,
/// `AppleLocale`) says it then, as a locale of the C library (`ja_JP` → `ja_JP.UTF-8`; a region of its own over the language, `en_US@rg=gbzzzz`, is `en_GB.UTF-8`).
/// The second value is whether it came from `apple_locale` (and so has to be handed to `locale`, which cannot know it).
#[cfg_attr(any(not(unix), target_os = "ios", target_os = "android"), allow(dead_code))]
fn locale_in_effect(var: impl Fn(&str) -> Option<String>, apple_locale: impl FnOnce() -> Option<String>) -> Option<(String, bool)> {
    let set = ["LC_ALL", "LC_NUMERIC", "LANG"].iter().filter_map(|k| var(k)).find(|v| !v.is_empty());
    if let Some(value) = set {
        return (value != "C" && value != "POSIX" && !value.starts_with("C.")).then_some((value, false));
    }
    let apple = apple_locale()?;
    let apple = apple.trim();
    let (base, rest) = apple.split_once('@').unwrap_or((apple, ""));
    let region_override = rest.split(';').find_map(|part| part.strip_prefix("rg=")).and_then(|rg| rg.get(..2)).map(|r| r.to_ascii_uppercase());
    let base = base.split('.').next().unwrap_or("");
    let language = base.split(['_', '-']).next().filter(|l| !l.is_empty())?;
    let region = region_override.or_else(|| base.split(['_', '-']).nth(1).map(str::to_string))?;
    Some((format!("{language}_{region}.UTF-8"), true))
}

/// Whether the answer of `locale -k` is the locale's own: when the locale is not installed (`LANG=de_DE.UTF-8` on a machine that has not generated it) `locale` still succeeds, says
/// "Cannot set LC_…" on its error output and prints the values of the C locale, which are not the region's.
#[cfg_attr(any(not(unix), target_os = "ios", target_os = "android"), allow(dead_code))]
fn locale_answer_is_the_locales_own(success: bool, stderr: &str) -> bool {
    success && stderr.trim().is_empty()
}

/// iOS and Android (#454 T26): the app cannot start `locale`, and the host (`apps/ios/main.m`, `IbisActivity.java`) says what `NSLocale.currentLocale` (Android:
/// `Locale.getDefault(Locale.Category.FORMAT)`) has instead: `LC_NUMERIC` (`de_DE.UTF-8`, the
/// region apart from the language), and the decimal and grouping separators. The region of the table when it has the name, else one of the system's own separators
/// (a region the table does not have, as pl-PL); none when the host said nothing.
#[cfg_attr(not(any(target_os = "ios", target_os = "android")), allow(dead_code))]
fn region_from_system_numbers(locale: Option<&str>, decimal: Option<&str>, grouping: Option<&str>) -> Option<Region> {
    let locale = locale.filter(|l| !l.is_empty() && *l != "C" && *l != "POSIX" && !l.starts_with("C."))?;
    let name = locale.split(['.', '@']).next()?.replace('_', "-");
    if let Some(region) = Region::named(&name) {
        return Some(region);
    }
    let decimal = decimal.and_then(|d| d.chars().next())?;
    let thousands = grouping.and_then(|g| g.chars().next()).unwrap_or(if decimal == ',' { '.' } else { ',' });
    // What the language uses where the system does not say: the list separator of a decimal comma (`;`), the day first, the currency of the C library.
    let list = if decimal == ',' { ';' } else { ',' };
    Some(Region::from_settings(&name, decimal, thousands, "3;0", list, DateOrder::Dmy, '.', ""))
}

#[cfg(any(target_os = "ios", target_os = "android"))]
mod os {
    use super::*;

    pub fn read() -> Option<Region> {
        let var = |k: &str| std::env::var(k).ok();
        region_from_system_numbers(var("LC_NUMERIC").as_deref(), var("IBIS_LOCALE_DECIMAL").as_deref(), var("IBIS_LOCALE_GROUPING").as_deref())
    }
}

#[cfg(all(unix, not(target_family = "wasm"), not(target_os = "ios"), not(target_os = "android")))]
mod os {
    use super::*;

    pub fn read() -> Option<Region> {
        // No locale in effect (the C locale): the system has no region to say, the caller falls back to the language of the environment, then the legacy reading.
        let (locale, from_system_setting) = locale_in_effect(|k| std::env::var(k).ok(), apple_locale)?;
        let name = locale.split(['.', '@']).next().unwrap_or("").replace('_', "-");
        let mut command = std::process::Command::new("locale");
        command.args(["-k", "decimal_point", "thousands_sep", "grouping", "d_fmt", "currency_symbol"]).args(CURRENCY_ORDER_KEYWORDS);
        if from_system_setting {
            command.env("LC_ALL", &locale);
        }
        let output = command.output().ok()?;
        if !locale_answer_is_the_locales_own(output.status.success(), &String::from_utf8_lossy(&output.stderr)) {
            return None;
        }
        region_from_locale_keywords(&name, &String::from_utf8_lossy(&output.stdout))
    }

    /// macOS: the user's language and region setting (`defaults read -g AppleLocale`), for an app that was not started from a shell.
    #[cfg(target_os = "macos")]
    fn apple_locale() -> Option<String> {
        let output = std::process::Command::new("defaults").args(["read", "-g", "AppleLocale"]).output().ok()?;
        output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_string()).filter(|v| !v.is_empty())
    }

    #[cfg(not(target_os = "macos"))]
    fn apple_locale() -> Option<String> {
        None
    }
}

#[cfg(target_family = "wasm")]
mod os {
    use super::*;

    pub fn read() -> Option<Region> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T07 (#454): the separator of each region of the table, and of a region the table does not have (pl-PL: from the system's keywords).
    #[test]
    fn issue454_region_decimal_separators_matrix() {
        for name in ["de-DE", "fr-FR", "es-ES", "pt-BR", "ru-RU", "sv-SE"] {
            assert_eq!(Region::named(name).unwrap().decimal, ',', "{name}");
            assert_eq!(region_for(name).decimal, ',', "{name}");
        }
        for name in ["ja-JP", "en-US", "en-GB", "de-CH", "zh-CN", "ko-KR", "en-IN", "th-TH"] {
            assert_eq!(Region::named(name).unwrap().decimal, '.', "{name}");
            assert_eq!(region_for(name).decimal, '.', "{name}");
        }
        assert!(Region::named("pl-PL").is_none(), "not measured: the system's own values are used");
        let keywords = "decimal_point=\",\"\nthousands_sep=\"\u{a0}\"\ngrouping=3;3\nd_fmt=\"%d.%m.%Y\"\ncurrency_symbol=\"z\u{142}\"\n";
        assert_eq!(region_from_locale_keywords("pl-PL", keywords).unwrap().decimal, ',');
        assert_eq!(Region::from_settings("pl-PL", ',', '\u{a0}', "3;0", ';', DateOrder::Dmy, '.', "zl").decimal, ',');
    }

    fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |k| pairs.iter().find(|(name, _)| *name == k).map(|(_, v)| v.to_string())
    }

    /// K0039 on Linux and macOS: the locale `locale -k` is asked about is the environment's (`LC_ALL`, then `LC_NUMERIC`, then `LANG`); the C locale has no region.
    #[test]
    fn k0039_the_locale_in_effect_is_the_environments_not_the_c_locale() {
        let none = || None;
        assert_eq!(locale_in_effect(env(&[("LANG", "de_DE.UTF-8")]), none), Some(("de_DE.UTF-8".into(), false)));
        assert_eq!(locale_in_effect(env(&[("LANG", "de_DE.UTF-8"), ("LC_NUMERIC", "fr_FR.UTF-8")]), none), Some(("fr_FR.UTF-8".into(), false)));
        assert_eq!(locale_in_effect(env(&[("LC_ALL", "ja_JP.UTF-8"), ("LANG", "de_DE.UTF-8")]), none), Some(("ja_JP.UTF-8".into(), false)));
        assert_eq!(locale_in_effect(env(&[("LANG", "")]), none), None, "empty is not set");
        for c in ["C", "POSIX", "C.UTF-8"] {
            assert_eq!(locale_in_effect(env(&[("LANG", c)]), || Some("de_DE".into())), None, "{c}: no region to say, and the system setting is not asked for");
        }
    }

    /// K0039 on macOS: an app started from the Finder or the Dock has no `LANG`; the system's language and region setting says the locale then.
    #[test]
    fn k0039_without_environment_the_system_setting_says_the_locale() {
        let apple = |v: &'static str| move || Some(v.to_string());
        assert_eq!(locale_in_effect(env(&[]), apple("ja_JP")), Some(("ja_JP.UTF-8".into(), true)));
        assert_eq!(locale_in_effect(env(&[]), apple("de_DE\n")), Some(("de_DE.UTF-8".into(), true)));
        assert_eq!(locale_in_effect(env(&[]), apple("en_US@rg=gbzzzz")), Some(("en_GB.UTF-8".into(), true)), "the region of its own over the language");
        assert_eq!(locale_in_effect(env(&[]), apple("fr-FR")), Some(("fr_FR.UTF-8".into(), true)));
        assert_eq!(locale_in_effect(env(&[]), apple("en")), None, "no region in it");
        assert_eq!(locale_in_effect(env(&[]), || None), None);
    }

    /// #454 T26 on iOS: the region the host reads from `NSLocale.currentLocale`, apart from the language: the table's when it has the name, else the system's separators.
    #[test]
    fn issue454_t26_ios_the_region_of_the_system_not_of_the_language() {
        let de = region_from_system_numbers(Some("de_DE.UTF-8"), Some(","), Some(".")).expect("de-DE");
        assert_eq!((de.decimal, de.name.as_str()), (',', "de-DE"));
        assert_eq!(region_from_system_numbers(Some("de_CH.UTF-8"), Some("."), Some("’")).expect("de-CH").decimal, '.', "the table's de-CH");
        assert_eq!(region_from_system_numbers(Some("en_US.UTF-8"), Some("."), Some(",")).expect("en-US").decimal, '.');
        let pl = region_from_system_numbers(Some("pl_PL.UTF-8"), Some(","), Some("\u{a0}")).expect("pl-PL from the system's separators");
        assert_eq!((pl.decimal, pl.name.as_str()), (',', "pl-PL"));
        assert_eq!(region_from_system_numbers(Some("pl_PL.UTF-8"), None, None).map(|r| r.decimal), None, "not in the table and no separators said");
        assert!(region_from_system_numbers(None, Some(","), Some(".")).is_none(), "the host said nothing");
        assert!(region_from_system_numbers(Some("C"), Some(","), None).is_none());
    }

    /// K0039 on Linux: `LANG=de_DE.UTF-8` where that locale is not installed. `locale -k` succeeds with warnings and the values of the C locale (found on Ubuntu 24.04): they
    /// are not the region's, so the answer is not taken (the table region of the language is).
    #[test]
    fn k0039_the_answer_of_an_uninstalled_locale_is_not_taken() {
        assert!(locale_answer_is_the_locales_own(true, ""));
        assert!(!locale_answer_is_the_locales_own(true, "locale: Cannot set LC_CTYPE to default locale: No such file or directory\n"));
        assert!(!locale_answer_is_the_locales_own(false, ""));
    }

    /// #477: the C library's order of a currency amount is Windows' (glibc's en_GB, de_DE, de_CH, pt_BR and en_US against the table's, which
    /// is Windows'), and a library that does not say (CHAR_MAX) gives none.
    #[test]
    fn issue477_currency_order_of_the_c_library() {
        // p_cs_precedes, p_sep_by_space, n_cs_precedes, n_sep_by_space, n_sign_posn.
        assert_eq!(currency_order_of_c(Some(1), Some(0), Some(1), Some(0), Some(1)), Some((0, 1)), "en_GB: £1, -£1");
        assert_eq!(currency_order_of_c(Some(0), Some(1), Some(0), Some(1), Some(1)), Some((3, 8)), "de_DE: 1 €, -1 €");
        assert_eq!(currency_order_of_c(Some(1), Some(1), Some(1), Some(1), Some(1)), Some((2, 9)), "pt_BR: R$ 1, -R$ 1");
        assert_eq!(currency_order_of_c(Some(1), Some(0), Some(1), Some(0), Some(0)), Some((0, 0)), "en_US of Windows: ($1)");
        assert_eq!(currency_order_of_c(Some(1), Some(0), Some(1), Some(0), Some(4)), Some((0, 2)), "zh_CN: ¥-1");
        assert_eq!(currency_order_of_c(Some(127), Some(127), Some(127), Some(127), Some(127)), None, "the C locale");
        let gb = region_from_locale_keywords(
            "en-GB",
            "decimal_point=\".\"\nthousands_sep=\",\"\ngrouping=3;3\nd_fmt=\"%d/%m/%y\"\ncurrency_symbol=\"£\"\np_cs_precedes=1\np_sep_by_space=0\nn_cs_precedes=1\nn_sep_by_space=0\nn_sign_posn=1\n",
        )
        .unwrap();
        assert_eq!((gb.currency_positive, gb.currency_negative), (0, 1));
    }
}
