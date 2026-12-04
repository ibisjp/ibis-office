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

/// A `Region` from the answer of `locale -k decimal_point thousands_sep grouping d_fmt currency_symbol` (glibc and the BSD libc print `key="value"` lines; `grouping` is `3;3`).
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
    Some(Region::from_settings(name, decimal, thousands, &grouping, list, order, separator, &currency))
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
        Some(Region::from_settings(&text, ch(LOCALE_SDECIMAL)?, ch(LOCALE_STHOUSAND).unwrap_or(','), &info(locale, LOCALE_SGROUPING).unwrap_or_else(|| "3;0".into()), ch(LOCALE_SLIST).unwrap_or(','), order, separator, &info(locale, LOCALE_SCURRENCY).unwrap_or_else(|| "$".into())))
    }
}

/// The locale the process runs in, for `locale -k`: `LC_ALL`, `LC_NUMERIC` or `LANG` of the environment (`de_DE.UTF-8`); none when there is none, or it is the C locale
/// (`C`, `POSIX`: the C library has no region to say). A macOS app started from the Finder or the Dock has no such variable at all: `apple_locale` (the system's own setting,
/// `AppleLocale`) says it then, as a locale of the C library (`ja_JP` → `ja_JP.UTF-8`; a region of its own over the language, `en_US@rg=gbzzzz`, is `en_GB.UTF-8`).
/// The second value is whether it came from `apple_locale` (and so has to be handed to `locale`, which cannot know it).
#[cfg_attr(not(unix), allow(dead_code))]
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
#[cfg_attr(not(unix), allow(dead_code))]
fn locale_answer_is_the_locales_own(success: bool, stderr: &str) -> bool {
    success && stderr.trim().is_empty()
}

#[cfg(all(unix, not(target_family = "wasm")))]
mod os {
    use super::*;

    pub fn read() -> Option<Region> {
        // No locale in effect (the C locale): the system has no region to say, the caller falls back to the language of the environment, then the legacy reading.
        let (locale, from_system_setting) = locale_in_effect(|k| std::env::var(k).ok(), apple_locale)?;
        let name = locale.split(['.', '@']).next().unwrap_or("").replace('_', "-");
        let mut command = std::process::Command::new("locale");
        command.args(["-k", "decimal_point", "thousands_sep", "grouping", "d_fmt", "currency_symbol"]);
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

    /// K0039 on Linux: `LANG=de_DE.UTF-8` where that locale is not installed. `locale -k` succeeds with warnings and the values of the C locale (found on Ubuntu 24.04): they
    /// are not the region's, so the answer is not taken (the table region of the language is).
    #[test]
    fn k0039_the_answer_of_an_uninstalled_locale_is_not_taken() {
        assert!(locale_answer_is_the_locales_own(true, ""));
        assert!(!locale_answer_is_the_locales_own(true, "locale: Cannot set LC_CTYPE to default locale: No such file or directory\n"));
        assert!(!locale_answer_is_the_locales_own(false, ""));
    }
}
