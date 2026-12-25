// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The UI's language: Japanese or English (#8). The words are kept in
//! tables, one per language, in `crates/ibis-office-base/i18n/` (`ja.tsv`,
//! `en.tsv`: a key, a tab and the text, per line), not in the source: the
//! code asks for a key (a menu item's id, such as `file.save`) and gets the
//! text of the language shown, the Japanese one if the language's table has
//! none, the key itself if neither has.
//!
//! The language is the user's choice (ツール > 設定… > 一般 > 言語), saved with
//! the app's settings (`settings.rs`), or by default the system's: Japanese
//! if the user's first preferred language is Japanese, else English.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

use gpui_kit::SharedString;

/// The 20 languages of the UI, in the order of `i18n/languages.tsv` (the README's language line). K0129, #437.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Language {
    English,
    Japanese,
    Indonesian,
    German,
    Spanish,
    French,
    Italian,
    Dutch,
    Polish,
    Portuguese,
    Russian,
    Vietnamese,
    Turkish,
    Hebrew,
    Arabic,
    Hindi,
    Thai,
    SimplifiedChinese,
    TraditionalChinese,
    Korean,
}

impl Language {
    /// Every language, in the order of `languages.tsv`.
    pub const ALL: [Language; 20] = [
        Language::English,
        Language::Japanese,
        Language::Indonesian,
        Language::German,
        Language::Spanish,
        Language::French,
        Language::Italian,
        Language::Dutch,
        Language::Polish,
        Language::Portuguese,
        Language::Russian,
        Language::Vietnamese,
        Language::Turkish,
        Language::Hebrew,
        Language::Arabic,
        Language::Hindi,
        Language::Thai,
        Language::SimplifiedChinese,
        Language::TraditionalChinese,
        Language::Korean,
    ];

    /// The Windows language ID (LCID) of the language, as the OpenType `name` table tags its records: the font's names in it are the ones
    /// a list in this language shows (`font_label`).
    pub fn windows_language_id(self) -> u16 {
        match self {
            Language::English => 0x0409,
            Language::Japanese => 0x0411,
            Language::Indonesian => 0x0421,
            Language::German => 0x0407,
            Language::Spanish => 0x0C0A,
            Language::French => 0x040C,
            Language::Italian => 0x0410,
            Language::Dutch => 0x0413,
            Language::Polish => 0x0415,
            Language::Portuguese => 0x0416,
            Language::Russian => 0x0419,
            Language::Vietnamese => 0x042A,
            Language::Turkish => 0x041F,
            Language::Hebrew => 0x040D,
            Language::Arabic => 0x0401,
            Language::Hindi => 0x0439,
            Language::Thai => 0x041E,
            Language::SimplifiedChinese => 0x0804,
            Language::TraditionalChinese => 0x0404,
            Language::Korean => 0x0412,
        }
    }

    /// The language's BCP 47 tag with the region of its Windows language ID (`windows_language_id`): what a file says its text is in, as Office writes it (a caption track's
    /// `srclang`: #437, where the captions of every screen language were `ja-JP`).
    pub fn tag(self) -> &'static str {
        match self {
            Language::English => "en-US",
            Language::Japanese => "ja-JP",
            Language::Indonesian => "id-ID",
            Language::German => "de-DE",
            Language::Spanish => "es-ES",
            Language::French => "fr-FR",
            Language::Italian => "it-IT",
            Language::Dutch => "nl-NL",
            Language::Polish => "pl-PL",
            Language::Portuguese => "pt-BR",
            Language::Russian => "ru-RU",
            Language::Vietnamese => "vi-VN",
            Language::Turkish => "tr-TR",
            Language::Hebrew => "he-IL",
            Language::Arabic => "ar-SA",
            Language::Hindi => "hi-IN",
            Language::Thai => "th-TH",
            Language::SimplifiedChinese => "zh-CN",
            Language::TraditionalChinese => "zh-TW",
            Language::Korean => "ko-KR",
        }
    }

    /// The code of the language: the folder of its tables and the value of the setting (`languages.tsv`).
    pub fn code(self) -> &'static str {
        match self {
            Language::English => "en",
            Language::Japanese => "ja",
            Language::Indonesian => "id",
            Language::German => "de",
            Language::Spanish => "es",
            Language::French => "fr",
            Language::Italian => "it",
            Language::Dutch => "nl",
            Language::Polish => "pl",
            Language::Portuguese => "pt",
            Language::Russian => "ru",
            Language::Vietnamese => "vi",
            Language::Turkish => "tr",
            Language::Hebrew => "he",
            Language::Arabic => "ar",
            Language::Hindi => "hi",
            Language::Thai => "th",
            Language::SimplifiedChinese => "zh-Hans",
            Language::TraditionalChinese => "zh-Hant",
            Language::Korean => "ko",
        }
    }

    /// The language of a code of `languages.tsv` (exactly as written there).
    pub fn from_code(code: &str) -> Option<Language> {
        Language::ALL.into_iter().find(|l| l.code() == code)
    }

    /// The language a BCP 47 tag (or a POSIX locale such as `pt_BR.UTF-8@euro`) of the system's preferences names: the language subtag, and for Chinese the script (Hant, or a
    /// traditional region: TW, HK, MO). `None` for a language ibisOffice has no tables for.
    pub fn from_tag(tag: &str) -> Option<Language> {
        let tag = tag.trim();
        let tag = tag.split(['.', '@']).next().unwrap_or(tag);
        let mut parts = tag.split(['-', '_']);
        let language = parts.next()?.to_ascii_lowercase();
        let rest: Vec<String> = parts.map(|p| p.to_ascii_lowercase()).collect();
        Some(match language.as_str() {
            "ja" => Language::Japanese,
            "en" => Language::English,
            "id" | "in" => Language::Indonesian,
            "de" => Language::German,
            "es" => Language::Spanish,
            "fr" => Language::French,
            "it" => Language::Italian,
            "nl" => Language::Dutch,
            "pl" => Language::Polish,
            "pt" => Language::Portuguese,
            "ru" => Language::Russian,
            "vi" => Language::Vietnamese,
            "tr" => Language::Turkish,
            "he" | "iw" => Language::Hebrew,
            "ar" => Language::Arabic,
            "hi" => Language::Hindi,
            "th" => Language::Thai,
            "ko" => Language::Korean,
            "zh" => {
                let traditional = rest.iter().any(|p| matches!(p.as_str(), "hant" | "tw" | "hk" | "mo"));
                if traditional { Language::TraditionalChinese } else { Language::SimplifiedChinese }
            }
            _ => return None,
        })
    }

    /// Whether the language is written from right to left (Hebrew, Arabic).
    pub fn is_rtl(self) -> bool {
        matches!(self, Language::Hebrew | Language::Arabic)
    }
}

/// The language's own name, as `languages.tsv` has it (the same in every UI language).
pub fn own_name(language: Language) -> &'static str {
    static NAMES: OnceLock<Vec<(&'static str, &'static str)>> = OnceLock::new();
    let names = NAMES.get_or_init(|| include_str!("../i18n/languages.tsv").lines().filter(|l| !l.starts_with('#') && !l.is_empty()).filter_map(|l| l.split_once('\t')).collect());
    names.iter().find(|(code, _)| *code == language.code()).map_or("", |(_, name)| name)
}

/// The language a host page of the web version asks for (`IbisOfficeOptions.locale`): a code of the 20, or `auto` (the browser's languages); `None` for any other value (the setting is
/// left as it is).
pub fn host_locale(value: &str) -> Option<LanguageSetting> {
    match value.trim() {
        "auto" => Some(LanguageSetting::System),
        code => Language::from_code(code).map(LanguageSetting::Fixed),
    }
}

/// What the user chose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LanguageSetting {
    /// The system's language.
    System,
    Fixed(Language),
}

impl LanguageSetting {
    /// As saved in the settings: `system` or the code of the language.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Fixed(language) => language.code(),
        }
    }

    /// A saved value read back: a code of `languages.tsv`, else `system` (a value that is none of them, `xx`, `zh`, an empty one, is the system's).
    pub fn parse(text: &str) -> Self {
        Language::from_code(text.trim()).map_or(Self::System, Self::Fixed)
    }
}

/// The tables, one file per owner (`i18n/<language>/<owner>.tsv`: the
/// shell's and each format's, the fix担当's), each owner adding to its own
/// so that additions do not meet. Every file of the folders is listed here
/// (a test checks it), and a key is in one file only (checked too).
#[cfg(test)]
const FILES: [&str; 7] = ["shell", "docx", "xlsx", "pptx", "fix", "menu_planned", "medical"];
macro_rules! language_files {
    ($code:literal) => {
        [
            include_str!(concat!("../i18n/", $code, "/shell.tsv")),
            include_str!(concat!("../i18n/", $code, "/docx.tsv")),
            include_str!(concat!("../i18n/", $code, "/xlsx.tsv")),
            include_str!(concat!("../i18n/", $code, "/pptx.tsv")),
            include_str!(concat!("../i18n/", $code, "/fix.tsv")),
            include_str!(concat!("../i18n/", $code, "/menu_planned.tsv")),
            include_str!(concat!("../i18n/", $code, "/medical.tsv")),
        ]
    };
}

// The browser's program holds the tables of English and Japanese only; the others are fetched when the language is chosen (www/i18n/<code>.tsv, `provide_table`).
#[cfg(not(target_family = "wasm"))]
macro_rules! other_files {
    ($code:literal) => {
        language_files!($code)
    };
}

#[cfg(target_family = "wasm")]
macro_rules! other_files {
    ($code:literal) => {
        [""; 7]
    };
}

const JA: [&str; 7] = language_files!("ja");
const EN: [&str; 7] = language_files!("en");

/// The files of the tables of `language`.
fn files_of(language: Language) -> [&'static str; 7] {
    match language {
        Language::English => EN,
        Language::Japanese => JA,
        Language::Indonesian => other_files!("id"),
        Language::German => other_files!("de"),
        Language::Spanish => other_files!("es"),
        Language::French => other_files!("fr"),
        Language::Italian => other_files!("it"),
        Language::Dutch => other_files!("nl"),
        Language::Polish => other_files!("pl"),
        Language::Portuguese => other_files!("pt"),
        Language::Russian => other_files!("ru"),
        Language::Vietnamese => other_files!("vi"),
        Language::Turkish => other_files!("tr"),
        Language::Hebrew => other_files!("he"),
        Language::Arabic => other_files!("ar"),
        Language::Hindi => other_files!("hi"),
        Language::Thai => other_files!("th"),
        Language::SimplifiedChinese => other_files!("zh-Hans"),
        Language::TraditionalChinese => other_files!("zh-Hant"),
        Language::Korean => other_files!("ko"),
    }
}

fn rows(text: &'static str) -> impl Iterator<Item = (&'static str, &'static str)> {
    text.lines().filter(|line| !line.is_empty() && !line.starts_with('#')).filter_map(|line| line.split_once('\t'))
}

fn table(files: &[&'static str]) -> HashMap<&'static str, &'static str> {
    files.iter().flat_map(|text| rows(text)).collect()
}

type Table = HashMap<&'static str, &'static str>;

/// Whether the program holds the tables of `language` (the browser's holds English's and Japanese's only; the others come by `provide_table`).
fn embedded(language: Language) -> bool {
    #[cfg(test)]
    if LAZY_FOR_TEST.get() {
        return matches!(language, Language::English | Language::Japanese);
    }
    !cfg!(target_family = "wasm") || matches!(language, Language::English | Language::Japanese)
}

// A test makes the languages besides English and Japanese come by `provide_table`, as in the browser: on its own thread, so the tests that run beside it keep their tables.
#[cfg(test)]
ibis_tls::thread_local! {
    static LAZY_FOR_TEST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The table of `language`, read the first time it is asked for (the files are in the program; only the languages used are parsed). A language the program does not hold is an
/// empty table until `provide_table` gives it (what it lacks is English's).
fn table_of(language: Language) -> &'static Table {
    static EMPTY: OnceLock<Table> = OnceLock::new();
    let index = Language::ALL.iter().position(|l| *l == language).unwrap_or(0);
    if embedded(language) {
        TABLES[index].get_or_init(|| table(&files_of(language)))
    } else {
        PROVIDED[index].get().unwrap_or_else(|| EMPTY.get_or_init(Table::new))
    }
}

static TABLES: [OnceLock<Table>; Language::ALL.len()] = [const { OnceLock::new() }; Language::ALL.len()];
static PROVIDED: [OnceLock<Table>; Language::ALL.len()] = [const { OnceLock::new() }; Language::ALL.len()];

fn provided_slot(language: Language) -> &'static OnceLock<Table> {
    &PROVIDED[Language::ALL.iter().position(|l| *l == language).unwrap_or(0)]
}

/// Gives the program the table of `language` (the text of its files, one after the other: `key<TAB>text` per line), when the program does not hold it (the browser's): the text stays
/// for good. `false` when the language is one the program holds, or already has its table.
pub fn provide_table(language: Language, text: String) -> bool {
    if embedded(language) {
        return false;
    }
    let text: &'static str = Box::leak(text.into_boxed_str());
    provided_slot(language).set(rows(text).collect()).is_ok()
}

/// The page's way to fetch a language's table in the browser (`loader(code)` fetches `i18n/<code>.tsv` and gives it by `provide_table`).
#[cfg(target_family = "wasm")]
pub fn set_table_loader(loader: js_sys::Function) {
    web::set_table_loader(loader);
}

/// Whether the tables of `language` are there (held by the program or given).
pub fn table_is_there(language: Language) -> bool {
    embedded(language) || provided_slot(language).get().is_some()
}

fn ja_table() -> &'static Table {
    table_of(Language::Japanese)
}

fn en_table() -> &'static Table {
    table_of(Language::English)
}

/// The words of `key` in `language`: its own table, else English (never Japanese: a language whose table lacks a key shows English, K0129).
pub fn lookup_in(language: Language, key: &str) -> Option<&'static str> {
    table_of(language).get(key).or_else(|| if language == Language::English { None } else { en_table().get(key) }).copied()
}

/// 0: not set yet (the setting is read at the first use), else 1 + the place of the language in `Language::ALL`.
static CURRENT: AtomicU8 = AtomicU8::new(0);

/// The language shown.
pub fn language() -> Language {
    match CURRENT.load(Ordering::Relaxed) {
        0 => {
            let language = resolve(crate::settings::get("app.language").map_or(LanguageSetting::System, |s| LanguageSetting::parse(&s)));
            set_language(language);
            language
        }
        n => Language::ALL.get(n as usize - 1).copied().unwrap_or(Language::English),
    }
}

/// The names of what is made in a document (a picture, a chart, a chart's series, a sheet) in `language`: its own table's patterns, else English's (K0129 Q1).
pub fn doc_names_of(language: Language) -> ibis_formats::DocNames {
    let pattern = |key: &str| lookup_in(language, key).unwrap_or_default().to_string();
    ibis_formats::DocNames { picture: pattern("_docx.picture-n"), chart: pattern("_xlsx.chart-n"), series: pattern("docname.series"), sheet: pattern("docname.sheet") }
}

fn set_language(language: Language) {
    CURRENT.store(Language::ALL.iter().position(|l| *l == language).map_or(1, |i| i as u8 + 1), Ordering::Relaxed);
    // The browser's program does not hold every language's table: the page is asked for the one now shown (it gives it by `provide_table` when it has it; until then English's words show).
    #[cfg(target_family = "wasm")]
    if !table_is_there(language) {
        web::request_table(language.code());
    }
    // The names saved in documents follow the UI too (ibis-formats has no tables): English ones for every language but Japanese.
    ibis_formats::set_english_names(language != Language::Japanese);
    // ... and the theme's East Asian face of a workbook (and of a document that names no language) follows the UI's language, as Office's does (#491).
    ibis_formats::set_ui_language(language.tag());
    // ... and are named as the language names them (Excel's `Tabelle1`, `Diagramm 1`): English's and the other tables' patterns, else those of English.
    ibis_formats::set_doc_names(Some(doc_names_of(language)));
}

/// The language a setting shows.
pub fn resolve(setting: LanguageSetting) -> Language {
    match setting {
        LanguageSetting::Fixed(language) => language,
        LanguageSetting::System => system_language(),
    }
}

/// The saved setting.
pub fn setting() -> LanguageSetting {
    crate::settings::get("app.language").map_or(LanguageSetting::System, |s| LanguageSetting::parse(&s))
}

/// Choose the language (saved; the windows are to be drawn again).
pub fn set_setting(setting: LanguageSetting) {
    crate::settings::set("app.language", setting.as_str());
    set_language(resolve(setting));
}

/// Forget the language shown: the next use reads the setting again (as a
/// new start of the app does; the scenario tests).
#[allow(dead_code)]
pub fn forget() {
    CURRENT.store(0, Ordering::Relaxed);
}

/// Show `language` without saving it (the scenario tests).
#[allow(dead_code)]
pub fn show(language: Language) {
    set_language(language);
}

/// Texts whose `1.1`, `3.0` and `5.0` are no amounts (the numbers of headings, the version of a license and of a file format): shown as the tables have them.
const NOT_AMOUNTS: [&str; 4] = ["docx.heading-numbers", "_shell.number-headings-1-1-1-1-1-1", "about.license", "_shell.hwp-protected-unsupported"];

/// The words `text` of `key` as they are shown: the numbers in them with the decimal separator of the region, whatever the language writes (GitHub issue #454:
/// `0,5 pt` in the menus of the English UI in Poland, as in the fields), and the keys of the system.
fn as_shown(key: &str, text: &'static str) -> std::borrow::Cow<'static, str> {
    use std::borrow::Cow;
    let words = if NOT_AMOUNTS.contains(&key) { Cow::Borrowed(text) } else { ibis_calc::ui_number::message(text) };
    match words {
        Cow::Borrowed(words) => localize_keys(words, cfg!(target_os = "macos")),
        Cow::Owned(words) => Cow::Owned(localize_keys(&words, cfg!(target_os = "macos")).into_owned()),
    }
}

/// The text of `key` in the language shown.
pub fn text(key: &str) -> SharedString {
    let found = lookup_in(language(), key);
    #[cfg(feature = "scenarios")]
    log::record(language() != Language::Japanese, key, found);
    match found {
        Some(text) => match as_shown(key, text) {
            std::borrow::Cow::Borrowed(words) => SharedString::new_static(words),
            std::borrow::Cow::Owned(own) => SharedString::from(own),
        },
        None => SharedString::from(key.to_string()),
    }
}

/// The words of `key` if the tables have them (nothing otherwise: no record of a miss, no key given back as the words). For a
/// screen that tries more than one key for a command's name.
pub fn lookup_words(key: &str) -> Option<SharedString> {
    let found = lookup_in(language(), key)?;
    Some(SharedString::from(as_shown(key, found).into_owned()))
}

/// The id whose Japanese words are `words` exactly (the first by id), for a table that must keep ids and not words (`toolbar_defaults.rs`).
pub fn key_of_japanese(words: &str) -> Option<String> {
    let ja = ja_table();
    let mut found: Vec<&str> = ja.iter().filter(|(_, v)| **v == words || localize_keys(v, false) == words).map(|(k, _)| *k).collect();
    found.sort();
    found.first().map(|k| k.to_string())
}

const MODIFIER_KEYS: [char; 4] = ['\u{2318}', '\u{2303}', '\u{2325}', '\u{21e7}'];

/// A key of a shortcut for the system it is shown on (GitHub issue #150). The tables write the keys as the Mac does (the command key,
/// control, option and shift marks, then the key), and every text of the tables goes through here: on a Mac they stay; elsewhere a run
/// of marks and the key after it become `Ctrl+Alt+Shift+Key` (the command and control keys are both Ctrl, option is Alt), so
/// 太字（⌘B）is 太字（Ctrl+B）, ⇧⌘J is Ctrl+Shift+J and ⌘↩ is Ctrl+Enter. Text with no marks is returned as it is.
// limit-ok: sized by data already in memory (the presentation's own lengths), not by a number read from a file
pub fn localize_keys(text: &str, mac: bool) -> std::borrow::Cow<'_, str> {
    if mac || !text.contains(MODIFIER_KEYS) {
        return std::borrow::Cow::Borrowed(text);
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 8);
    let mut i = 0;
    while i < chars.len() {
        if !MODIFIER_KEYS.contains(&chars[i]) {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let (mut ctrl, mut alt, mut shift) = (false, false, false);
        while i < chars.len() && MODIFIER_KEYS.contains(&chars[i]) {
            match chars[i] {
                '\u{2318}' | '\u{2303}' => ctrl = true,
                '\u{2325}' => alt = true,
                _ => shift = true,
            }
            i += 1;
        }
        let mut key = String::new();
        match chars.get(i) {
            Some('\u{232b}') => key.push_str("Backspace"),
            Some('\u{2326}') => key.push_str("Del"),
            Some('\u{21a9}') => key.push_str("Enter"),
            Some('\u{238b}') => key.push_str("Esc"),
            Some('\u{21e5}') => key.push_str("Tab"),
            Some(c) if c.is_ascii_alphanumeric() => {
                while let Some(c) = chars.get(i).filter(|c| c.is_ascii_alphanumeric()) {
                    key.push(*c);
                    i += 1;
                }
                i -= 1;
            }
            Some(c) if c.is_ascii_punctuation() => key.push(*c),
            _ => {
                // Marks with no key after them: shown as the words.
                i -= 1;
            }
        }
        i += 1;
        if ctrl {
            out.push_str("Ctrl+");
        }
        if alt {
            out.push_str("Alt+");
        }
        if shift {
            out.push_str("Shift+");
        }
        out.push_str(&key);
    }
    std::borrow::Cow::Owned(out)
}

/// What the scenarios asked the tables for: every (language, key, text or
/// none) once, for the check that no id is asked for that the tables lack
/// (an id shown as it is on the screen) and, by `IBIS_I18N_LOG`, for
/// comparing the texts before and after the keys were changed.
#[cfg(feature = "scenarios")]
pub mod log {
    use std::collections::BTreeSet;
    use std::sync::Mutex;

    static LOG: Mutex<BTreeSet<(bool, String, Option<String>)>> = Mutex::new(BTreeSet::new());

    pub(super) fn record(english: bool, key: &str, found: Option<&str>) {
        if let Ok(mut log) = LOG.lock() {
            log.insert((english, key.to_string(), found.map(str::to_string)));
        }
    }

    /// Whether `key` looks like an id (`pptx.text.wrap`, or a provisional
    /// one made from the English text, `_xlsx.insert-row-above`), not a text.
    pub(crate) fn is_id(key: &str) -> bool {
        let key = key.strip_prefix('_').unwrap_or(key);
        key.contains('.')
            && key.starts_with(|c: char| c.is_ascii_lowercase())
            && key.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-')
    }

    /// The ids asked for that the tables lack.
    pub fn missing_ids() -> Vec<String> {
        LOG.lock().map(|log| log.iter().filter(|(_, key, found)| found.is_none() && is_id(key)).map(|(_, key, _)| key.clone()).collect()).unwrap_or_default()
    }

    /// The log, one line per entry: `ja|en`, key, hit or miss, text.
    pub fn lines() -> Vec<String> {
        LOG.lock()
            .map(|log| log.iter().map(|(en, key, found)| format!("{}\t{key}\t{}\t{}", if *en { "en" } else { "ja" }, if found.is_some() { "hit" } else { "miss" }, found.as_deref().unwrap_or(key))).collect())
            .unwrap_or_default()
    }
}

/// The fonts whose names the lists show in English in the English UI (the
/// name of a font in a document is never changed: only what the lists show).
const FONT_IDS: [(&str, &str); 6] = [
    ("游明朝", "fix.font-name.yu-mincho"), // i18n-ok（文書の中のフォント名（照合）。FONT_IDS。表示の訳は font_label）
    ("游ゴシック", "fix.font-name.yu-gothic"), // i18n-ok（文書の中のフォント名（照合）。FONT_IDS）
    ("ＭＳ 明朝", "fix.font-name.ms-mincho"), // i18n-ok（文書の中のフォント名（照合）。FONT_IDS）
    ("ＭＳ ゴシック", "fix.font-name.ms-gothic"), // i18n-ok（文書の中のフォント名（照合）。FONT_IDS）
    ("BIZ UDP明朝", "fix.font-name.biz-udp-mincho"), // i18n-ok（文書の中のフォント名（照合）。FONT_IDS）
    ("BIZ UDPゴシック", "fix.font-name.biz-udp-gothic"), // i18n-ok（文書の中のフォント名（照合）。FONT_IDS）
];

/// How the window finds the English name of a font saved under `name` (`shell::font_list::english_name`, which enumerates the
/// system's fonts and so is not here); set once by the app's `init`. Unset, no font has an English name.
static ENGLISH_FONT_NAME: OnceLock<fn(&str) -> Option<&'static str>> = OnceLock::new();

/// Tells `font_label` where the English names of the system's fonts are (see `ENGLISH_FONT_NAME`).
pub fn set_english_font_name(find: fn(&str) -> Option<&'static str>) {
    let _ = ENGLISH_FONT_NAME.set(find);
}

fn english_font_name(name: &str) -> Option<&'static str> {
    ENGLISH_FONT_NAME.get().and_then(|find| find(name))
}

/// How the window finds an installed typeface's name in the first of some Windows languages its font file's `name` table has
/// (`render::shape_view::typeface_name_in`); set once by the app's `init`. GitHub issue #387: one typeface has a name in each language
/// (SimSun's second face: 新宋体 in Chinese, NSimSun in English), and a document saves one while the system's list gives another.
static TYPEFACE_NAME: OnceLock<fn(&str, &[u16]) -> Option<String>> = OnceLock::new();

/// Tells `font_label` where the names of the installed typefaces by language are (see `TYPEFACE_NAME`).
pub fn set_typeface_name(find: fn(&str, &[u16]) -> Option<String>) {
    let _ = TYPEFACE_NAME.set(find);
}

/// Whether two font names are of one typeface as a list shows them (`font_label`): 新宋体 and NSimSun.
pub fn same_typeface(a: &str, b: &str) -> bool {
    a == b || font_label(a) == font_label(b)
}

/// A font's name as a list shows it: English in the English UI for the
/// fonts that have an English name here, else as it is.
pub fn font_label(name: &str) -> SharedString {
    match FONT_IDS.iter().find(|(n, _)| *n == name) {
        Some((_, id)) => text(id),
        // An installed typeface: its name in the UI's language where its font file has one, else its English name, whatever name the
        // document or the system's list gives it (on every system).
        None => match TYPEFACE_NAME.get().and_then(|find| find(name, &[language().windows_language_id(), Language::English.windows_language_id()])) {
            Some(shown) => SharedString::from(shown),
            // A font of the system's list under a name in the system's language (macOS): its English name in the English UI.
            None => match english_font_name(name) {
                Some(english) if language() != Language::Japanese => SharedString::from(english.to_string()),
                _ => SharedString::from(name.to_string()),
            },
        },
    }
}

/// Whether `label` is the name of a font `font_label` knows.
pub fn is_font_name(label: &str) -> bool {
    FONT_IDS.iter().any(|(n, _)| *n == label)
}

/// The text of `key` with its `{name}`s filled in from `args` (a message
/// with numbers or names in it: the tables give each language its own
/// order of words).
pub fn format(key: &str, args: &[(&str, &dyn std::fmt::Display)]) -> String {
    let mut out = text(key).to_string();
    for (name, value) in args {
        out = out.replace(&format!("{{{name}}}"), &value.to_string());
    }
    out
}

/// The CLDR plural category (cardinal) of the whole number `n` in `language`: `zero`, `one`, `two`, `few`, `many` or `other` (the rules of the Unicode CLDR's plurals.xml for
/// whole numbers; K0215 T34: "1 Spalten"). Spanish, French, Italian and Portuguese name the millions `many`: the tables give those no text of their own, so they take `other`.
pub fn plural_category(language: Language, n: u64) -> &'static str {
    let (n10, n100) = (n % 10, n % 100);
    match language {
        Language::Japanese | Language::SimplifiedChinese | Language::TraditionalChinese | Language::Korean | Language::Vietnamese | Language::Thai | Language::Indonesian => "other",
        Language::English | Language::German | Language::Dutch | Language::Italian | Language::Spanish | Language::Turkish => if n == 1 { "one" } else { "other" },
        Language::French | Language::Portuguese | Language::Hindi => if n <= 1 { "one" } else { "other" },
        Language::Hebrew => match n {
            1 => "one",
            2 => "two",
            _ => "other",
        },
        Language::Polish => {
            if n == 1 {
                "one"
            } else if (2..=4).contains(&n10) && !(12..=14).contains(&n100) {
                "few"
            } else {
                "many"
            }
        }
        Language::Russian => {
            if n10 == 1 && n100 != 11 {
                "one"
            } else if (2..=4).contains(&n10) && !(12..=14).contains(&n100) {
                "few"
            } else {
                "many"
            }
        }
        Language::Arabic => match n {
            0 => "zero",
            1 => "one",
            2 => "two",
            _ if (3..=10).contains(&n100) => "few",
            _ if (11..=99).contains(&n100) => "many",
            _ => "other",
        },
    }
}

/// The categories the whole numbers take in `language`: the forms a counted text has in its table (`key#one`, `key#other`, ...).
pub fn plural_categories(language: Language) -> &'static [&'static str] {
    match language {
        Language::Japanese | Language::SimplifiedChinese | Language::TraditionalChinese | Language::Korean | Language::Vietnamese | Language::Thai | Language::Indonesian => &["other"],
        Language::Hebrew => &["one", "two", "other"],
        Language::Polish | Language::Russian => &["one", "few", "many"],
        Language::Arabic => &["zero", "one", "two", "few", "many", "other"],
        _ => &["one", "other"],
    }
}

/// The text of the counted `key` for `n` things in the language shown: the table's `key#<category>` (`plural_category`; `key#other` when the table has no form of its own for
/// the category), with `args` and `{n}` filled in (an `n` in `args` is shown in place of the number). `n` none (no number yet, a field being typed): the form `other`. A text with a number of things in it is a counted key, not
/// `format` with a `{n}` (a language says "1 Spalte" and "2 Spalten").
pub fn plural(key: &str, n: Option<u64>, args: &[(&str, &dyn std::fmt::Display)]) -> String {
    plural_in(language(), key, n, args)
}

fn plural_in(language: Language, key: &str, n: Option<u64>, args: &[(&str, &dyn std::fmt::Display)]) -> String {
    let category = n.map_or("other", |n| plural_category(language, n));
    let form = |language: Language, category: &str| lookup_in(language, &format!("{key}#{category}"));
    let found = form(language, category).or_else(|| form(language, "other")).or_else(|| plural_categories(language).iter().find_map(|c| form(language, c)));
    #[cfg(feature = "scenarios")]
    log::record(language != Language::Japanese, key, found);
    let mut out = found.map_or_else(|| key.to_string(), |t| localize_keys(t, cfg!(target_os = "macos")).into_owned());
    // `args` first: an `n` of theirs (the number written with the thousands' separators) is the one shown.
    for (name, value) in args {
        out = out.replace(&format!("{{{name}}}"), &value.to_string());
    }
    if let Some(n) = n {
        out = out.replace("{n}", &n.to_string());
    }
    out
}

/// Localize canonical English accessibility target labels produced by `ibis_formats::accessibility`
/// (`"Document properties"`, `"{n} empty paragraphs"`, `"Table (RxC)"`, `"Slide N"`, `"Picture"`,
/// `"Shape"`, `"Chart"`, etc.) for the active UI language while keeping user-defined names intact (#417 M3).
pub fn localize_accessibility_target(target_name: &str) -> String {
    localize_accessibility_target_in(language(), target_name)
}

fn localize_accessibility_leaf(language: Language, target_name: &str) -> String {
    let tr = |key: &str| -> String {
        lookup_in(language, key)
            .or_else(|| lookup_in(Language::English, key))
            .unwrap_or(key)
            .to_string()
    };
    match target_name {
        "Document properties" => return tr("a11y.target.document-properties"),
        "Picture" => return tr("a11y.target.picture"),
        "Shape" => return tr("a11y.target.shape"),
        "Chart" => return tr("a11y.target.chart"),
        _ => {}
    }
    if let Some(num) = target_name.strip_suffix(" empty paragraphs")
        && let Ok(n) = num.parse::<u64>()
    {
        return plural_in(language, "a11y.target.empty-paragraphs", Some(n), &[]);
    }
    if let Some(inner) = target_name.strip_prefix("Table (").and_then(|s| s.strip_suffix(')'))
        && let Some((rows, cols)) = inner.split_once('x')
        && !rows.is_empty()
        && !cols.is_empty()
        && rows.bytes().all(|b| b.is_ascii_digit())
        && cols.bytes().all(|b| b.is_ascii_digit())
    {
        return tr("a11y.target.table-size")
            .replace("{rows}", rows)
            .replace("{cols}", cols);
    }
    target_name.to_string()
}

/// As [`localize_accessibility_target`], for an explicit `language` (used by unit tests across all 20 locales).
pub fn localize_accessibility_target_in(language: Language, target_name: &str) -> String {
    if let Some(after) = target_name.strip_prefix("Slide ") {
        let digits_len = after.bytes().take_while(|b| b.is_ascii_digit()).count();
        if digits_len > 0 {
            let num = &after[..digits_len];
            let tail = &after[digits_len..];
            let slide_label = lookup_in(language, "a11y.target.slide")
                .or_else(|| lookup_in(Language::English, "a11y.target.slide"))
                .unwrap_or("Slide {n}")
                .replace("{n}", num);
            if tail.is_empty() {
                return slide_label;
            }
            if let Some(rest) = tail.strip_prefix(" / ") {
                let localized_rest = localize_accessibility_leaf(language, rest);
                return format!("{slide_label} / {localized_rest}");
            }
            if let Some(rest) = tail.strip_prefix(": ") {
                return format!("{slide_label}: {rest}");
            }
        }
    }
    localize_accessibility_leaf(language, target_name)
}

/// Whether `text` is an id of the tables (a key of the id's shape that either
/// language has), not a text.
#[allow(dead_code)]
pub fn is_known_id(text: &str) -> bool {
    let (ja, en) = (ja_table(), en_table());
    let bare = text.strip_prefix('_').unwrap_or(text);
    bare.contains('.') && bare.starts_with(|c: char| c.is_ascii_lowercase()) && !text.contains(char::is_whitespace) && (ja.contains_key(text) || en.contains_key(text))
}

/// The text of `key` in the language shown, if the tables have it (nothing is logged for a miss: the access letters are looked up for
/// every menu line, most of which have none).
pub fn lookup(key: &str) -> Option<&'static str> {
    lookup_in(language(), key)
}

/// Whether the tables have `key` (the code's own labels are used for
/// those they have not).
#[allow(dead_code)]
pub fn has(key: &str) -> bool {
    ja_table().contains_key(key)
}

/// The system's language: the first of the user's preferred languages that is one of the 19, else English.
pub fn system_language() -> Language {
    language_of_preferences(&preferred_languages())
}

/// The first of `tags` (BCP 47 tags or POSIX locales, most preferred first) that names one of the 19 languages; English if none does.
pub fn language_of_preferences<S: AsRef<str>>(tags: &[S]) -> Language {
    tags.iter().find_map(|tag| Language::from_tag(tag.as_ref())).unwrap_or(Language::English)
}

/// The preferred languages of a POSIX system from its environment (`get` reads a variable): `LANGUAGE` (a colon separated list of the user's preferences) first, then the first of
/// `LC_ALL`, `LC_MESSAGES` and `LANG` that is set. `C`, `POSIX` and `C.UTF-8` name no language.
pub fn posix_preferred_languages(get: impl Fn(&str) -> Option<String>) -> Vec<String> {
    let set = |name: &str| get(name).filter(|v| !v.is_empty());
    let mut out: Vec<String> = set("LANGUAGE").map(|v| v.split(':').filter(|p| !p.is_empty()).map(str::to_string).collect()).unwrap_or_default();
    out.extend(["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|name| set(name)));
    out.retain(|tag| !matches!(tag.split('.').next(), Some("C" | "POSIX")));
    out
}

/// The user's preferred languages, most preferred first (BCP 47 tags).
// limit-ok: the size is what the system call itself asked for
fn preferred_languages() -> Vec<String> {
    #[cfg(target_os = "macos")]
    {
        macos::preferred_languages()
    }
    #[cfg(target_os = "windows")]
    {
        windows::preferred_languages()
    }
    #[cfg(target_family = "wasm")]
    {
        web::preferred_languages()
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_family = "wasm")))]
    {
        posix_preferred_languages(|name| std::env::var(name).ok())
    }
}

/// macOS: NSLocale's preferredLanguages (CFLocaleCopyPreferredLanguages).
#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::{c_char, c_void};

    type CFIndex = isize;
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFLocaleCopyPreferredLanguages() -> *const c_void;
        fn CFArrayGetCount(array: *const c_void) -> CFIndex;
        fn CFArrayGetValueAtIndex(array: *const c_void, index: CFIndex) -> *const c_void;
        fn CFStringGetCString(string: *const c_void, buffer: *mut c_char, size: CFIndex, encoding: u32) -> bool;
        fn CFRelease(object: *const c_void);
    }
    const UTF8: u32 = 0x0800_0100;

    // limit-ok: the size is what the system call itself asked for
    pub(super) fn preferred_languages() -> Vec<String> {
        let mut out = Vec::new();
        // SAFETY: the array is a CFArray of CFStrings, owned here (released
        // at the end); its values are read while it is alive.
        unsafe {
            let array = CFLocaleCopyPreferredLanguages();
            if array.is_null() {
                return out;
            }
            for i in 0..CFArrayGetCount(array) {
                let string = CFArrayGetValueAtIndex(array, i);
                let mut buffer = [0 as c_char; 64];
                if CFStringGetCString(string, buffer.as_mut_ptr(), buffer.len() as CFIndex, UTF8) {
                    out.push(std::ffi::CStr::from_ptr(buffer.as_ptr()).to_string_lossy().into_owned());
                }
            }
            CFRelease(array);
        }
        out
    }
}

/// Windows: GetUserPreferredUILanguages.
#[cfg(target_os = "windows")]
mod windows {
    const MUI_LANGUAGE_NAME: u32 = 0x8;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserPreferredUILanguages(flags: u32, count: *mut u32, buffer: *mut u16, size: *mut u32) -> i32;
    }

    // limit-ok: the size is what the system call itself asked for
    pub(super) fn preferred_languages() -> Vec<String> {
        let (mut count, mut size) = (0u32, 0u32);
        // SAFETY: the first call asks for the size; the second fills a
        // buffer of that size (a list of NUL-terminated names, NUL at the end).
        unsafe {
            if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, std::ptr::null_mut(), &mut size) == 0 || size == 0 {
                return Vec::new();
            }
            let mut buffer = vec![0u16; size as usize];
            if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, buffer.as_mut_ptr(), &mut size) == 0 {
                return Vec::new();
            }
            buffer.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
        }
    }
}

/// The browser: navigator.languages.
#[cfg(target_family = "wasm")]
mod web {
    use wasm_bindgen::JsValue;

    ibis_tls::thread_local! {
        /// The page's way to fetch the table of a language (`set_table_loader`): called with the code; the page gives the table back by `provide_table`.
        static LOADER: std::cell::RefCell<Option<js_sys::Function>> = const { std::cell::RefCell::new(None) };
    }

    pub(super) fn set_table_loader(loader: js_sys::Function) {
        LOADER.with(|l| *l.borrow_mut() = Some(loader));
    }

    /// Asks the page for the table of the language with `code` (nothing if it gave no way: the words are English's).
    pub(super) fn request_table(code: &str) {
        LOADER.with(|l| {
            if let Some(loader) = l.borrow().as_ref() {
                let _ = loader.call1(&JsValue::NULL, &JsValue::from_str(code));
            }
        });
    }

    // limit-ok: the size is what the system call itself asked for
    pub(super) fn preferred_languages() -> Vec<String> {
        let navigator = js_sys::Reflect::get(&js_sys::global(), &JsValue::from_str("navigator")).ok();
        let Some(languages) = navigator.and_then(|n| js_sys::Reflect::get(&n, &JsValue::from_str("languages")).ok()) else { return Vec::new() };
        js_sys::Array::from(&languages).iter().filter_map(|v| v.as_string()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{as_shown, EN, FILES, JA, Language, LanguageSetting, files_of, language_of_preferences, localize_keys, lookup_in, posix_preferred_languages, rows};

    /// #437: each language's tag is its own (a caption track says what language it is in), with the region of its Windows language ID.
    #[test]
    fn each_language_has_its_tag() {
        let tags: Vec<&str> = Language::ALL.iter().map(|l| l.tag()).collect();
        for (l, t) in Language::ALL.iter().zip(&tags) {
            let lang = t.split('-').next().unwrap();
            assert!(l.code().starts_with(lang) || (lang == "zh" && l.code().starts_with("zh")), "{l:?}: {t}");
        }
        assert_eq!(tags.iter().collect::<std::collections::HashSet<_>>().len(), tags.len(), "no two alike");
        assert_eq!(Language::Polish.tag(), "pl-PL");
    }

    /// GitHub issue #150: the Mac's marks become Ctrl, Alt and Shift off the Mac, in a shortcut alone and in a sentence.
    #[test]
    fn keys_are_shown_for_the_system() {
        let (cmd, shift, opt, ctrl, enter) = ('\u{2318}', '\u{21e7}', '\u{2325}', '\u{2303}', '\u{21a9}');
        assert_eq!(localize_keys(&format!("Bold ({cmd}B)"), false), "Bold (Ctrl+B)");
        assert_eq!(localize_keys(&format!("{shift}{cmd}J"), false), "Ctrl+Shift+J");
        assert_eq!(localize_keys(&format!("{opt}{cmd}M"), false), "Ctrl+Alt+M");
        assert_eq!(localize_keys(&format!("{ctrl}{cmd}F"), false), "Ctrl+F");
        assert_eq!(localize_keys(&format!("{cmd}{enter}"), false), "Ctrl+Enter");
        assert_eq!(localize_keys(&format!("{cmd}Enter to post"), false), "Ctrl+Enter to post");
        assert_eq!(localize_keys(&format!("{cmd}\\ and {cmd},"), false), "Ctrl+\\ and Ctrl+,");
        // The Mac keeps its marks, and text with none is as it is.
        assert_eq!(localize_keys(&format!("{cmd}B"), true), format!("{cmd}B"));
        assert_eq!(localize_keys("Bold", false), "Bold");
    }

    /// Every id the source asks the tables for (`i18n::text("pptx.text.wrap")`,
    /// `i18n::format(…)`, `MenuItem::tr(…)`, `text(…)`, `tr(…)` with a string
    /// of an id's shape) has a row in both languages: an id without one is
    /// shown as it is on the screen (the scenarios check what they reach).
    #[test]
    fn the_ids_the_source_asks_for_are_in_both_tables() {
        fn files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    files(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    out.push(path);
                }
            }
        }
        let is_id = |s: &str| {
            s.contains('.') && s.starts_with(|c: char| c.is_ascii_lowercase()) && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-')
        };
        let ja: std::collections::HashSet<&str> = JA.iter().flat_map(|t| rows(t)).map(|(k, _)| k).collect();
        let en: std::collections::HashSet<&str> = EN.iter().flat_map(|t| rows(t)).map(|(k, _)| k).collect();
        let mut sources = Vec::new();
        // The source of every crate (the words are asked for by the window, the formats and the drawing alike).
        for krate in std::fs::read_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..")).unwrap().flatten() {
            if krate.path().join("src").is_dir() {
                files(&krate.path().join("src"), &mut sources);
            }
        }
        let mut missing = Vec::new();
        for path in sources {
            let text = std::fs::read_to_string(&path).unwrap();
            for call in ["i18n::text(\"", "i18n::format(\"", "::tr(\"", " text(\"", "(text(\"", ".tr(\""] {
                for (at, _) in text.match_indices(call) {
                    let rest = &text[at + call.len()..];
                    let Some(end) = rest.find('"') else { continue };
                    let id = &rest[..end];
                    if is_id(id) && !(ja.contains(id) && en.contains(id)) {
                        missing.push(format!("{}: {id} (ja {}, en {})", path.file_name().unwrap().to_string_lossy(), ja.contains(id), en.contains(id)));
                    }
                }
            }
        }
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "ids asked for but not in both tables:\n{}", missing.join("\n"));
    }

    /// Each folder holds the files listed, and no key is in two of them.
    #[test]
    fn tables_are_split_by_owner_without_repeats() {
        for language in Language::ALL {
            let files = files_of(language);
            let language = language.code();
            let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("i18n").join(language);
            let mut found: Vec<String> = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()?.file_name().to_str()?.strip_suffix(".tsv").map(str::to_string)).collect();
            found.sort();
            let mut listed: Vec<String> = FILES.iter().map(|f| f.to_string()).collect();
            listed.sort();
            assert_eq!(found, listed, "the files of i18n/{language} and FILES in i18n.rs");
            let mut seen: std::collections::HashMap<&str, &str> = std::collections::HashMap::new();
            for (name, text) in FILES.iter().zip(files.iter()) {
                for (key, _) in rows(text) {
                    if let Some(other) = seen.insert(key, name) {
                        panic!("{language}: the key {key:?} is in both {other}.tsv and {name}.tsv");
                    }
                }
            }
        }
    }

    /// K0129 T1: the setting is the code of `languages.tsv` or `system`: every code is written and read back as it was, the old `ja` and `en` are read, and a value that is none of
    /// them (`xx`, an empty one, `JA `, `zh`) is the system's.
    #[test]
    fn language_setting_round_trips_every_code_of_languages_tsv() {
        let list = include_str!("../i18n/languages.tsv");
        let codes: Vec<&str> = list.lines().filter(|l| !l.starts_with('#') && !l.is_empty()).filter_map(|l| l.split('\t').next()).collect();
        assert_eq!(codes.len(), 20);
        assert_eq!(Language::ALL.map(|l| l.code()).to_vec(), codes, "the languages and languages.tsv are the same list in the same order");
        for code in codes {
            let language = Language::from_code(code).unwrap_or_else(|| panic!("{code} is a language"));
            assert_eq!(LanguageSetting::parse(code), LanguageSetting::Fixed(language));
            assert_eq!(LanguageSetting::Fixed(language).as_str(), code);
        }
        assert_eq!(LanguageSetting::parse("system"), LanguageSetting::System);
        assert_eq!(LanguageSetting::System.as_str(), "system");
        for odd in ["xx", "", "JA ", "zh", "english", "ja-JP", "pl-PL", "PL"] {
            assert_eq!(LanguageSetting::parse(odd), LanguageSetting::System, "{odd:?}");
        }
        // (A value with spaces round it is read as the code it holds: the file is edited by hand.)
        assert_eq!(LanguageSetting::parse(" de "), LanguageSetting::Fixed(Language::German));
        assert_eq!(LanguageSetting::parse(" pl "), LanguageSetting::Fixed(Language::Polish));
        assert_eq!(Language::Polish.windows_language_id(), 0x0415);
    }

    /// K0129 T2 (table 4-1 of the test design): the first of the preferred languages that is one of the 19, else English.
    #[test]
    fn system_language_from_the_preferred_list() {
        let of = |tags: &[&str]| language_of_preferences(tags);
        for (tag, want) in [
            ("ja-JP", Language::Japanese), ("JA", Language::Japanese), ("en-US", Language::English), ("en-GB", Language::English),
            ("de-DE", Language::German), ("de-AT", Language::German), ("de-CH", Language::German),
            ("es-ES", Language::Spanish), ("es-MX", Language::Spanish), ("es-419", Language::Spanish),
            ("fr-FR", Language::French), ("fr-CA", Language::French), ("pt-BR", Language::Portuguese), ("pt-PT", Language::Portuguese),
            ("it-IT", Language::Italian), ("nl-NL", Language::Dutch), ("nl-BE", Language::Dutch),
            ("pl", Language::Polish), ("PL", Language::Polish), ("pl-PL", Language::Polish), ("pl_PL", Language::Polish), ("pl_PL.UTF-8", Language::Polish), ("pl_PL.UTF-8@euro", Language::Polish),
            ("ru-RU", Language::Russian), ("tr-TR", Language::Turkish),
            ("vi-VN", Language::Vietnamese), ("ko-KR", Language::Korean), ("th-TH", Language::Thai), ("hi-IN", Language::Hindi), ("ar-SA", Language::Arabic), ("ar-EG", Language::Arabic),
            ("id-ID", Language::Indonesian), ("in", Language::Indonesian), ("he-IL", Language::Hebrew), ("iw", Language::Hebrew),
            ("zh-CN", Language::SimplifiedChinese), ("zh-SG", Language::SimplifiedChinese), ("zh-Hans", Language::SimplifiedChinese), ("zh-Hans-CN", Language::SimplifiedChinese),
            ("zh-Hans-JP", Language::SimplifiedChinese), ("zh", Language::SimplifiedChinese),
            ("zh-TW", Language::TraditionalChinese), ("zh-HK", Language::TraditionalChinese), ("zh-MO", Language::TraditionalChinese), ("zh-Hant", Language::TraditionalChinese),
            ("zh-Hant-TW", Language::TraditionalChinese),
        ] {
            assert_eq!(of(&[tag]), want, "{tag}");
        }
        assert_eq!(of(&["sv-SE", "de-DE"]), Language::German, "the first of the list that is one of the 20");
        assert_eq!(of(&["sv-SE", "pl-PL"]), Language::Polish, "Polish resolved after unsupported tag");
        assert_eq!(of(&["cs-CZ"]), Language::English);
        assert_eq!(of(&["sv-SE"]), Language::English);
        assert_eq!(of(&["nb-NO"]), Language::English);
        assert_eq!(of(&[] as &[&str]), Language::English);
        assert_eq!(of(&["", "xx"]), Language::English);
    }

    /// K0129 T3: a POSIX system's preferences: `LANGUAGE`, then `LC_ALL`, `LC_MESSAGES`, `LANG`; `C`, `POSIX` and `C.UTF-8` name nothing.
    #[test]
    fn linux_locale_variables() {
        let from = |vars: &[(&str, &str)]| {
            let vars: Vec<(String, String)> = vars.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            language_of_preferences(&posix_preferred_languages(|name| vars.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone())))
        };
        assert_eq!(from(&[("LANG", "de_DE.UTF-8")]), Language::German);
        assert_eq!(from(&[("LANG", "pl_PL.UTF-8")]), Language::Polish);
        assert_eq!(from(&[("LANG", "pl_PL.UTF-8@euro")]), Language::Polish);
        assert_eq!(from(&[("LANGUAGE", "sv:pl:de"), ("LANG", "ko_KR.UTF-8")]), Language::Polish);
        assert_eq!(from(&[("LANG", "zh_TW.UTF-8")]), Language::TraditionalChinese);
        assert_eq!(from(&[("LANG", "pt_BR.UTF-8@euro")]), Language::Portuguese);
        assert_eq!(from(&[("LANG", "zh_CN.UTF-8")]), Language::SimplifiedChinese);
        // The order: LANGUAGE, LC_ALL, LC_MESSAGES, LANG.
        assert_eq!(from(&[("LANGUAGE", "fr:de"), ("LC_ALL", "ja_JP.UTF-8"), ("LANG", "ko_KR.UTF-8")]), Language::French);
        assert_eq!(from(&[("LANGUAGE", "sv:nl:de"), ("LANG", "ko_KR.UTF-8")]), Language::Dutch);
        assert_eq!(from(&[("LC_ALL", "ja_JP.UTF-8"), ("LC_MESSAGES", "it_IT.UTF-8"), ("LANG", "ko_KR.UTF-8")]), Language::Japanese);
        assert_eq!(from(&[("LC_MESSAGES", "it_IT.UTF-8"), ("LANG", "ko_KR.UTF-8")]), Language::Italian);
        for plain in ["C", "POSIX", "C.UTF-8", ""] {
            assert_eq!(from(&[("LANG", plain)]), Language::English, "{plain:?}");
        }
        // (C in LC_ALL names no language, and the next variable is not read: the first that is set is the one.)
        assert_eq!(from(&[("LC_ALL", "C"), ("LANG", "de_DE.UTF-8")]), Language::English);
        assert_eq!(from(&[]), Language::English);
    }

    /// GitHub issue #454 (T28): the amounts of every text of every language are shown with the region's decimal separator. A text with digits around a separator that
    /// is not changed is of a key listed here: groups of three digits, a list, a date, a tag, a version, the numbers of headings, the text of a caption file.
    #[test]
    fn issue454_the_amounts_of_the_texts_have_the_regions_separator() {
        use ibis_calc::region::{Region, with_region};
        let keeps = [
            "_pptx.caption-template", "_shell.hwp-protected-unsupported", "_shell.number-headings-1-1-1-1-1-1", "docx.heading-numbers", "about.license", "a11y.rule.",
            "_xlsx.enter-a-date-such-as-10-7-2026", "_xlsx.please-enter-a-date-such-as-2026-10-7", "_xlsx.sheet-name-cell-range-exceeds-the-older-version-",
            "_xlsx.this-sheet-has-count-cells-beyond-the-excel-97-2#", "docx.print-panel.collate", "editor.csv.loading-first", "medical.dicom.warning.burned-in", "pptx.chart.axis.max-1000",
            "pptx.print-panel.", "xlsx.analysis.message.random-size", "xlsx.xls-unkept.cells-out-of-range",
        ];
        let has = |text: &str, separator: char| text.as_bytes().windows(3).any(|w| w[0].is_ascii_digit() && w[1] == separator as u8 && w[2].is_ascii_digit());
        for (name, wrong) in [("de-DE", '.'), ("en-US", ',')] {
            with_region(Region::named(name).unwrap(), || {
                let mut amounts = 0;
                for language in Language::ALL {
                    for (key, text) in files_of(language).into_iter().flat_map(rows) {
                        let shown = as_shown(key, text);
                        assert!(!has(&shown, wrong) || keeps.iter().any(|k| key.starts_with(k)), "{language:?} {key} in {name}: {shown}");
                        amounts += usize::from(has(text, '.') || has(text, ','));
                    }
                }
                assert!(amounts > 1000, "the texts with a fraction: {amounts}");
            });
        }
        // The contrast of a rule of WCAG is an amount, the number of the rule is not.
        with_region(Region::named("de-DE").unwrap(), || {
            let shown = as_shown("a11y.rule.insufficient-contrast.desc", lookup_in(Language::English, "a11y.rule.insufficient-contrast.desc").unwrap());
            assert!(shown.contains("4,5:1") && shown.contains("3,0:1") && shown.contains("WCAG 1.4.3"), "{shown}");
        });
    }

    /// K0129 T7: a key a language's table lacks is shown in English, never in Japanese; the Japanese table's lacks are English too. Every language has the keys of English.
    #[test]
    fn a_missing_key_falls_back_to_english() {
        // `OK` is in English and not in Japanese's table.
        assert_eq!(lookup_in(Language::Japanese, "OK"), lookup_in(Language::English, "OK"));
        assert!(lookup_in(Language::Japanese, "OK").is_some());
        assert_eq!(lookup_in(Language::German, "a.key.that.is.nowhere"), None);
        assert_eq!(lookup_in(Language::Polish, "a.key.that.is.nowhere"), None);
        let en: std::collections::HashSet<&str> = EN.iter().flat_map(|t| rows(t)).map(|(k, _)| k).collect();
        for language in Language::ALL {
            let keys: std::collections::HashSet<&str> = files_of(language).iter().flat_map(|t| rows(t)).map(|(k, _)| k).collect();
            // A counted key (`key#<category>`) is held in the forms of the language's own categories (`plural_categories`: Indonesian has `#other` only, Russian no `#other`); the
            // others of English's are not its keys, but a counted text has to have at least one form in every language.
            let categories = super::plural_categories(language);
            let forms_of = |base: &str| keys.iter().any(|k| k.strip_prefix(base).is_some_and(|rest| rest.starts_with('#')));
            let lacking: Vec<&&str> = en
                .iter()
                .filter(|k| match k.rsplit_once('#') {
                    Some((base, category)) => (categories.contains(&category) && !keys.contains(**k)) || !forms_of(base),
                    None => !keys.contains(**k),
                })
                .take(5)
                .collect();
            assert!(lacking.is_empty() || language == Language::Japanese, "{}: lacks keys of English, such as {lacking:?}", language.code());
        }
    }

    /// K0129 T11: the host's `locale` is a code of the 20 or `auto`; another value changes nothing. The names of the languages are the ones of `languages.tsv`.
    #[test]
    fn host_locale_takes_the_20_codes_and_auto() {
        use super::{host_locale, own_name};
        for language in Language::ALL {
            assert_eq!(host_locale(language.code()), Some(LanguageSetting::Fixed(language)));
            assert!(!own_name(language).is_empty(), "{}", language.code());
        }
        assert_eq!(host_locale("auto"), Some(LanguageSetting::System));
        for odd in ["xx", "", "JA", "PL", "pl-PL", "zh"] {
            assert_eq!(host_locale(odd), None, "{odd:?}");
        }
        assert_eq!(own_name(Language::German), "Deutsch");
        assert_eq!(own_name(Language::Polish), "Polski");
        assert_eq!(own_name(Language::Hebrew), "עברית");
    }

    /// K0129 (the browser): a language whose table the program does not hold shows English's words until the page gives the table, then its own, and what its table lacks stays English's.
    /// Where the page cannot give it (a fetch that failed), the words are English's for good.
    #[test]
    fn a_language_the_program_lacks_is_english_until_its_table_comes() {
        use super::{LAZY_FOR_TEST, provide_table, table_is_there};
        LAZY_FOR_TEST.set(true);
        let key = "settings.language.system";
        let english = lookup_in(Language::English, key);
        assert!(english.is_some());
        assert!(!table_is_there(Language::Italian));
        assert_eq!(lookup_in(Language::Italian, key), english, "no table yet: English's words");
        // The page gives the table (the files one after the other) with one key changed; the rest of English's keys it lacks stay English's.
        let given = format!("{key}\tdi sistema\n");
        assert!(provide_table(Language::Italian, given));
        assert!(table_is_there(Language::Italian));
        assert_eq!(lookup_in(Language::Italian, key), Some("di sistema"));
        let other = EN.iter().flat_map(|t| rows(t)).map(|(k, _)| k).find(|k| *k != key).expect("another key");
        assert_eq!(lookup_in(Language::Italian, other), lookup_in(Language::English, other), "a key its table lacks is English's");
        assert!(!provide_table(Language::Italian, "x.y\tz\n".into()), "a table is given once");
        assert!(!provide_table(Language::English, "x.y\tz\n".into()), "English's is in the program");
        // #437 T06: Polish lazy table fallback to English before `provide_table`, then Polish, keeping English for unprovided keys.
        assert!(!table_is_there(Language::Polish));
        assert_eq!(lookup_in(Language::Polish, key), english, "Polish no table yet: English's words");
        assert!(provide_table(Language::Polish, format!("{key}\tSystemowy\n")));
        assert!(table_is_there(Language::Polish));
        assert_eq!(lookup_in(Language::Polish, key), Some("Systemowy"));
        assert_eq!(lookup_in(Language::Polish, other), lookup_in(Language::English, other), "Polish missing key stays English");
        // The tests that run beside this one have the program's tables (`a11y_target_labels_localize_across_all_languages` read English's words of German now and then).
        let beside = std::thread::spawn(move || (table_is_there(Language::German), lookup_in(Language::German, key))).join().expect("the other thread");
        assert!(beside.0 && beside.1.is_some() && beside.1 != english, "another thread: {beside:?}");
        assert!(!table_is_there(Language::German), "this thread");
    }

    /// K0129 (the browser): the page's decision of the language (`www/language.ts`) and the program's are the same for the tags of www/test/language-tags.tsv (the same file is read by
    /// the page's test): each line is the browser's preferred languages, comma separated, and the code of the language it shows.
    #[test]
    fn the_languages_of_tags_are_those_of_the_pages_table() {
        let table = include_str!("../../../www/test/language-tags.tsv");
        let mut checked = 0;
        for line in table.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
            let (tags, code) = line.split_once('\t').expect("a tab");
            let tags: Vec<&str> = tags.split(',').map(str::trim).filter(|t| !t.is_empty()).collect();
            assert_eq!(language_of_preferences(&tags).code(), code.trim(), "{tags:?}");
            checked += 1;
        }
        assert!(checked >= 60, "the table covers the 19 languages with several tags each ({checked})");
        for language in Language::ALL {
            assert!(table.lines().any(|l| l.ends_with(&format!("\t{}", language.code()))), "{} has a line", language.code());
        }
    }

    /// K0129 Q1: what is made in a document is named in the UI's language, as Excel names it (a sheet `Tabelle2` in German, `Feuil2` in French, a chart `Diagramm 1`, a series
    /// `Reihe1`; Japanese and English as before). The names Excel gives in the other languages are in the tables (to be confirmed in each language's Excel: `docname.*` in xlsx.tsv).
    #[test]
    fn what_is_made_in_a_document_is_named_in_the_ui_language() {
        for (language, picture, chart, series, sheet) in [
            (Language::English, "Picture 3", "Chart 3", "Series3", "Sheet3"),
            (Language::Japanese, "図 3", "グラフ 3", "系列3", "Sheet3"),
            (Language::German, "Grafik 3", "Diagramm 3", "Reihe3", "Tabelle3"),
            (Language::French, "Image 3", "Graphique 3", "Série3", "Feuil3"),
            (Language::Spanish, "Imagen 3", "Gráfico 3", "Serie3", "Hoja3"),
            (Language::Polish, "Obraz 3", "Wykres 3", "Seria3", "Arkusz3"),
            (Language::Russian, "Рисунок 3", "Диаграмма 3", "Ряд3", "Лист3"),
        ] {
            let names = super::doc_names_of(language);
            let made = |pattern: &str| pattern.replace("{n}", "3");
            let got = (made(&names.picture), made(&names.chart), made(&names.series), made(&names.sheet));
            assert_eq!(got, (picture.to_string(), chart.to_string(), series.to_string(), sheet.to_string()), "{}", language.code());
        }
        for language in Language::ALL {
            let names = super::doc_names_of(language);
            assert!([&names.picture, &names.chart, &names.series, &names.sheet].iter().all(|p| p.contains("{n}")), "{} has a number in each", language.code());
        }
        ibis_formats::set_doc_names(Some(super::doc_names_of(Language::German)));
        assert_eq!(ibis_formats::sheet_name(2), "Tabelle2");
        assert_eq!(ibis_formats::series_name(1), "Reihe1");
        ibis_formats::set_doc_names(Some(super::doc_names_of(Language::Polish)));
        assert_eq!(ibis_formats::sheet_name(2), "Arkusz2");
        assert_eq!(ibis_formats::series_name(1), "Seria1");
        ibis_formats::set_doc_names(None);
        assert_eq!(ibis_formats::sheet_name(2), "Sheet2");
    }

    /// K0129 T15 (the part of the language): Hebrew and Arabic are right to left, the others left to right.
    #[test]
    fn direction_of_each_language() {
        for language in Language::ALL {
            assert_eq!(language.is_rtl(), matches!(language, Language::Hebrew | Language::Arabic), "{}", language.code());
        }
    }

    /// #417 M3: canonical English accessibility target labels localize across all 20 languages
    /// while preserving user-defined names, headings, and cell references unchanged.
    #[test]
    fn a11y_target_labels_localize_across_all_languages() {
        assert_eq!(super::localize_accessibility_target_in(Language::Japanese, "Document properties"), "文書のプロパティ");
        assert_eq!(super::localize_accessibility_target_in(Language::Japanese, "3 empty paragraphs"), "空の段落 3 個");
        assert_eq!(super::localize_accessibility_target_in(Language::Japanese, "Table (3x2)"), "表 (3×2)");
        assert_eq!(super::localize_accessibility_target_in(Language::Japanese, "Slide 2"), "スライド 2");
        assert_eq!(super::localize_accessibility_target_in(Language::Japanese, "Slide 2 / Picture"), "スライド 2 / 画像");
        assert_eq!(super::localize_accessibility_target_in(Language::Japanese, "Slide 3: Intro"), "スライド 3: Intro");
        assert_eq!(super::localize_accessibility_target_in(Language::Japanese, "Shape"), "図形");
        assert_eq!(super::localize_accessibility_target_in(Language::Japanese, "Chart"), "グラフ");

        assert_eq!(super::localize_accessibility_target_in(Language::English, "Document properties"), "Document properties");
        assert_eq!(super::localize_accessibility_target_in(Language::English, "1 empty paragraphs"), "1 empty paragraph");
        assert_eq!(super::localize_accessibility_target_in(Language::English, "3 empty paragraphs"), "3 empty paragraphs");
        assert_eq!(super::localize_accessibility_target_in(Language::German, "Document properties"), "Dokumenteigenschaften");
        assert_eq!(super::localize_accessibility_target_in(Language::Polish, "3 empty paragraphs"), "3 puste akapity");

        for language in Language::ALL {
            let props = super::localize_accessibility_target_in(language, "Document properties");
            assert!(!props.is_empty() && !props.starts_with("a11y."), "{}: {props}", language.code());
            let empty = super::localize_accessibility_target_in(language, "3 empty paragraphs");
            assert!(empty.contains('3') && !empty.starts_with("a11y."), "{}: {empty}", language.code());
            let tbl = super::localize_accessibility_target_in(language, "Table (4x5)");
            assert!(tbl.contains('4') && tbl.contains('5') && !tbl.starts_with("a11y."), "{}: {tbl}", language.code());
            let slide = super::localize_accessibility_target_in(language, "Slide 7 / Shape");
            assert!(slide.contains('7') && slide.contains(" / ") && !slide.starts_with("a11y."), "{}: {slide}", language.code());
            if language != Language::English {
                assert_ne!(props, "Document properties", "{}: must not stay English", language.code());
            }
            // User-defined names, heading jumps, cell references, and empty strings pass through untouched.
            for passthrough in ["", "H1 -> H3", "Sheet1 A1", "CustomLogo"] {
                assert_eq!(super::localize_accessibility_target_in(language, passthrough), passthrough);
            }
        }
    }
}
