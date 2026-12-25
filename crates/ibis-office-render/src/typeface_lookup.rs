// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The single unified lookup of a typeface by name against the installed fonts
//! and the OpenType `name` table across all locales (K0275).
//!
//! Every check of "is this typeface installed?" and "which candidate of a table
//! is installed first?" goes through this module so English-only, localized-only,
//! and mixed OS font lists resolve identically without letting an alias shadow an
//! actually-installed candidate.

use std::collections::{HashSet, VecDeque};

use gpui_kit::{FontWeight, SharedString};

use crate::shape_view::{OpenTypeIndex, strip_weight_suffix, system_opentype_index};

/// The other names of the same typeface (the same file's design, as other systems and languages name it: macOS calls 游ゴシック "YuGothic", the files of BIZ UD for
/// other systems have the English names only). A typeface found by one of these is the typeface itself: its file gives its measures (`resolve_same_typeface`).
pub(crate) const SAME_TYPEFACE_NAMES: &[(&str, &str)] = &[
    // Windows' 游ゴシック first: it is what Office draws with (Office for
    // Mac brings it), before macOS' own (heavier) one.
    ("游ゴシック", "Yu Gothic"), // i18n-ok（フォント名の対応表（ファイルに保存されるフォント名）。font_label の対）
    ("游ゴシック", "YuGothic"), // i18n-ok（フォント名の対応表（ファイルに保存されるフォント名）。font_label の対）
    ("Yu Gothic", "YuGothic"),
    ("游明朝", "Yu Mincho"), // i18n-ok（フォント名の対応表（ファイルに保存されるフォント名）。font_label の対）
    ("游明朝", "YuMincho"), // i18n-ok（フォント名の対応表（ファイルに保存されるフォント名）。font_label の対）
    ("ヒラギノ角ゴ Pro", "Hiragino Kaku Gothic Pro"), // i18n-ok（フォント名の対応表（ファイルに保存されるフォント名）。font_label の対）
    ("ヒラギノ角ゴ ProN", "Hiragino Kaku Gothic ProN"), // i18n-ok（フォント名の対応表（ファイルに保存されるフォント名）。font_label の対）
    ("ヒラギノ角ゴ Std", "Hiragino Kaku Gothic Std"), // i18n-ok（フォント名の対応表（ファイルに保存されるフォント名）。font_label の対）
    ("ヒラギノ角ゴ StdN", "Hiragino Kaku Gothic StdN"), // i18n-ok（フォント名の対応表（ファイルに保存されるフォント名）。font_label の対）
    ("ヒラギノ角ゴシック", "Hiragino Sans"), // i18n-ok（フォント名の対応表（ファイルに保存されるフォント名）。font_label の対）
    ("ヒラギノ丸ゴ Pro", "Hiragino Maru Gothic Pro"), // i18n-ok（フォント名の対応表（ファイルに保存されるフォント名）。font_label の対）
    ("ヒラギノ丸ゴ ProN", "Hiragino Maru Gothic ProN"), // i18n-ok（フォント名の対応表（ファイルに保存されるフォント名）。font_label の対）
    ("ヒラギノ明朝 Pro", "Hiragino Mincho Pro"), // i18n-ok（フォント名の対応表（ファイルに保存されるフォント名）。font_label の対）
    ("ヒラギノ明朝 ProN", "Hiragino Mincho ProN"), // i18n-ok（フォント名の対応表（ファイルに保存されるフォント名）。font_label の対）
    ("Yu Mincho", "YuMincho"),
    // BIZ UD (Morisawa): Windows 11's files carry the Japanese names as well (what Excel, Word and PowerPoint save), but the files for other
    // systems (Google Fonts, the macOS download) have the English names only in their `name` tables, so the `OpenTypeIndex` has no
    // Japanese name to read there (GitHub issue #213: the cells came out in the fallback Mincho on macOS).
    ("BIZ UDゴシック", "BIZ UDGothic"), // i18n-ok（フォント名の対応表（ファイルに保存されるフォント名）。font_label の対）
    ("BIZ UDPゴシック", "BIZ UDPGothic"), // i18n-ok（フォント名の対応表（ファイルに保存されるフォント名）。font_label の対）
    ("BIZ UD明朝", "BIZ UDMincho"), // i18n-ok（フォント名の対応表（ファイルに保存されるフォント名）。font_label の対）
    ("BIZ UDP明朝", "BIZ UDPMincho"), // i18n-ok（フォント名の対応表（ファイルに保存されるフォント名）。font_label の対）
    ("BIZ UD明朝 Medium", "BIZ UDMincho Medium"), // i18n-ok（フォント名の対応表（ファイルに保存されるフォント名）。font_label の対）
    ("BIZ UDP明朝 Medium", "BIZ UDPMincho Medium"), // i18n-ok（フォント名の対応表（ファイルに保存されるフォント名）。font_label の対）
    ("メイリオ", "Meiryo"), // i18n-ok（フォント名の対応表（ファイルに保存されるフォント名）。font_label の対）
    ("ＭＳ Ｐゴシック", "MS PGothic"), // i18n-ok（フォント名の対応表（ファイルに保存されるフォント名）。font_label の対）
    ("ＭＳ ゴシック", "MS Gothic"), // i18n-ok（フォント名の対応表（ファイルに保存されるフォント名）。font_label の対）
    ("ＭＳ Ｐ明朝", "MS PMincho"), // i18n-ok（フォント名の対応表（ファイルに保存されるフォント名）。font_label の対）
    ("ＭＳ 明朝", "MS Mincho"), // i18n-ok（フォント名の対応表（ファイルに保存されるフォント名）。font_label の対）
];

/// Typefaces of another design that stand in for a typeface the PC lacks (Carlito for Calibri, the Liberation fonts for Arial and Times New Roman, Windows'
/// FontSubstitutes): the rows 0.8.12 had. Drawn in, and measured by as 0.8.12 did (`resolve_font_for_measures`: Carlito has Calibri's widths and heights, and a
/// workbook's box of Calibri is Excel's by Carlito's file, `shell::k0142_t02`), but an embedded font is used rather than one of these (`resolve_same_typeface`).
pub(crate) const STAND_IN_TYPEFACES: &[(&str, &str)] = &[
    // Century is not on macOS; Times New Roman is the nearest serif.
    ("Century", "Times New Roman"),
    // Calibri is not on macOS; Carlito, bundled (`BUNDLED_FONTS`), has its
    // widths.
    ("Calibri", "Carlito"),
    // Cambria Math is Office's (and not on macOS); STIX Two Math and STIXGeneral, which macOS has, are serifs with the maths glyphs.
    ("Cambria Math", "STIX Two Math"),
    ("Cambria Math", "STIXGeneral"),
    // BIZ UD明朝 Medium in the regular face where the PC lacks the Medium one (another weight: a stand-in).
    ("BIZ UD明朝 Medium", "BIZ UDMincho"), // i18n-ok（フォント名の対応表（ファイルに保存されるフォント名）。font_label の対）
    ("BIZ UDP明朝 Medium", "BIZ UDPMincho"), // i18n-ok（フォント名の対応表（ファイルに保存されるフォント名）。font_label の対）
    // Windows' FontSubstitutes (HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\FontSubstitutes): the names it maps to
    // installed typefaces, which Office follows.
    ("Helvetica", "Arial"),
    ("Times", "Times New Roman"),
    // Linux has none of Office's typefaces; the Liberation fonts (Liberation
    // Serif, Sans and Mono: Tinos, Arimo and Cousine under ChromeOS' names)
    // and Caladea have the widths of Times New Roman, Arial, Courier New
    // and Cambria, and DejaVu Math TeX Gyre and Latin Modern Math are maths
    // fonts.
    ("Times New Roman", "Liberation Serif"),
    ("Times New Roman", "Tinos"),
    ("Century", "Liberation Serif"),
    ("Arial", "Liberation Sans"),
    ("Arial", "Arimo"),
    ("Helvetica", "Liberation Sans"),
    ("Arial Narrow", "Liberation Sans Narrow"),
    ("Courier New", "Liberation Mono"),
    ("Courier New", "Cousine"),
    ("Cambria", "Caladea"),
    ("Cambria Math", "DejaVu Math TeX Gyre"),
    ("Cambria Math", "Latin Modern Math"),
];

/// fontconfig's metric aliases (#446, after 0.8.12): drawn in, not measured by (K0273's metrics: the measures as 0.8.12).
pub(crate) const METRIC_ALIAS_TYPEFACES: &[(&str, &str)] = &[
    // fontconfig's 30-metric-aliases.conf: the typefaces Linux has with the widths of these (URW's base 35 and TeX Gyre, Gelasio), the names only (#446:
    // a document in Bookman Old Style kept its bold in URW Bookman, where a name Linux lacks lost it).
    ("Bookman Old Style", "URW Bookman"),
    ("Bookman Old Style", "TeX Gyre Bonum"),
    ("Palatino Linotype", "P052"),
    ("Palatino Linotype", "TeX Gyre Pagella"),
    ("Palatino", "P052"),
    ("Palatino", "TeX Gyre Pagella"),
    ("Century Schoolbook", "C059"),
    ("Century Schoolbook", "TeX Gyre Schola"),
    ("New Century Schoolbook", "C059"),
    ("New Century Schoolbook", "TeX Gyre Schola"),
    ("Georgia", "Gelasio"),
];

/// K0273's cross-system stand-ins (a Markdown saved as .docx on one system stays sans-serif or gothic on another): for drawing only, and only in a Word document,
/// and only the rows of a typeface Office's PC has (`OFFICE_PC_CROSS_OS`); the others are drawn as Word draws a typeface it lacks (its font table), and
/// workbooks and presentations draw as 0.8.12 did.
pub(crate) const CROSS_OS_STAND_IN_TYPEFACES: &[(&str, &str)] = &[
    ("Helvetica Neue", "Helvetica"),
    ("Helvetica Neue", "Arial"),
    ("Helvetica Neue", "Liberation Sans"),
    ("Helvetica Neue", "IBM Plex Sans"),
    ("Segoe UI", "Arial"),
    ("Segoe UI", "Liberation Sans"),
    ("Segoe UI", "IBM Plex Sans"),
    // Lucida Sans Unicode (Windows', Word for Mac's own) in macOS's Lucida Grande: the same design (Bigelow & Holmes) with the same advances of the 95
    // printable ASCII characters (`hmtx` of Windows' l_10646.ttf, `data/fallback-widths/lucida_sans_unicode_advance.tsv`, and of macOS 26's LucidaGrande.ttc), where
    // Carlito drew the table's wider advances with gaps between the letters (#400). Measured by the table, as Segoe UI.
    ("Lucida Sans Unicode", "Lucida Grande"),
    ("Noto Sans", "IBM Plex Sans"),
    ("Noto Sans", "Liberation Sans"),
    ("Noto Sans", "DejaVu Sans"),
    ("Roboto", "Noto Sans"),
    ("Roboto", "IBM Plex Sans"),
    ("Roboto", "Liberation Sans"),
    ("Hiragino Sans", "Yu Gothic"),
    ("Hiragino Sans", "YuGothic"),
    ("Hiragino Sans", "Noto Sans CJK JP"),
    ("Hiragino Sans", "Noto Sans JP"),
    ("PingFang SC", "Microsoft YaHei"),
    ("PingFang SC", "Noto Sans CJK SC"),
    ("PingFang SC", "Noto Sans SC"),
    ("PingFang TC", "Microsoft JhengHei"),
    ("PingFang TC", "Noto Sans CJK TC"),
    ("PingFang TC", "Noto Sans TC"),
    ("Apple SD Gothic Neo", "Malgun Gothic"),
    ("Apple SD Gothic Neo", "Noto Sans CJK KR"),
    ("Apple SD Gothic Neo", "Noto Sans KR"),
    ("Microsoft YaHei", "PingFang SC"),
    ("Microsoft YaHei", "Noto Sans CJK SC"),
    ("Microsoft YaHei", "Noto Sans SC"),
    ("Microsoft JhengHei", "PingFang TC"),
    ("Microsoft JhengHei", "Noto Sans CJK TC"),
    ("Microsoft JhengHei", "Noto Sans TC"),
    ("Noto Sans CJK JP", "Hiragino Sans"),
    ("Noto Sans CJK JP", "Yu Gothic"),
    ("Noto Sans CJK JP", "YuGothic"),
    ("Noto Sans CJK JP", "Noto Sans JP"),
    ("Noto Sans CJK SC", "PingFang SC"),
    ("Noto Sans CJK SC", "Microsoft YaHei"),
    ("Noto Sans CJK SC", "Noto Sans SC"),
    ("Noto Sans CJK TC", "PingFang TC"),
    ("Noto Sans CJK TC", "Microsoft JhengHei"),
    ("Noto Sans CJK TC", "Noto Sans TC"),
    ("Noto Sans CJK KR", "Apple SD Gothic Neo"),
    ("Noto Sans CJK KR", "Malgun Gothic"),
    ("Noto Sans CJK KR", "Noto Sans KR"),
    ("Noto Sans JP", "Noto Sans CJK JP"),
    ("Noto Sans JP", "Hiragino Sans"),
    ("Noto Sans JP", "Yu Gothic"),
    ("Noto Sans JP", "YuGothic"),
    ("Noto Sans SC", "Noto Sans CJK SC"),
    ("Noto Sans SC", "PingFang SC"),
    ("Noto Sans SC", "Microsoft YaHei"),
    ("Noto Sans TC", "Noto Sans CJK TC"),
    ("Noto Sans TC", "PingFang TC"),
    ("Noto Sans TC", "Microsoft JhengHei"),
    ("Noto Sans KR", "Noto Sans CJK KR"),
    ("Noto Sans KR", "Apple SD Gothic Neo"),
    ("Noto Sans KR", "Malgun Gothic"),
];

/// The typefaces of `CROSS_OS_STAND_IN_TYPEFACES` that Office's PC (Windows with Office) has: a Word document names them on Windows, and a Word document read on
/// another system draws them in the cross-system stand-in (`AliasRows::WordDocument`).
pub(crate) const OFFICE_PC_CROSS_OS: &[&str] = &["Segoe UI", "Microsoft YaHei", "Microsoft JhengHei", "Lucida Sans Unicode"];

/// Every row of the three tables, in their order: the other names of the same typeface, then the stand-ins, then K0273's.
/// The typeface Word draws a run of a Word document in for the typeface's name (`data/word-name-stand-ins.tsv`, Word's PDFs; `data/word-name-stand-ins.md`):
/// Courier is Courier New, Myriad Pro Segoe UI, Geneva Arial on Windows. Not by the font table's panose, family or pitch, and after the font table's `w:altName`.
/// The column of this system's Word: Word for Mac draws a typeface macOS has (Geneva, Lucida Grande, Helvetica Neue) itself, but Courier and New York, which
/// macOS has, in Courier New and Times New Roman (`word_name_stand_in_over_installed`). `None` for a name the table does not have (Word's rule for those is
/// `shape_view::word_missing_stand_ins`) or that this system's Word draws itself. The one place that reads the table.
pub fn word_name_stand_in(name: &str) -> Option<&'static str> {
    word_name_stand_in_on(name, cfg!(target_os = "macos"))
}

/// Whether this system's Word draws `word_name_stand_in`'s typeface where the PC has the name's own too: Word for Mac does (Courier, New York); Windows Word was
/// measured on names Windows lacks only.
pub const fn word_name_stand_in_over_installed() -> bool {
    cfg!(target_os = "macos")
}

/// `word_name_stand_in` by the Windows (`mac` false) or the Mac column.
fn word_name_stand_in_on(name: &str, mac: bool) -> Option<&'static str> {
    static TABLE: std::sync::OnceLock<Vec<(&'static str, &'static str, &'static str)>> = std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        include_str!("../data/word-name-stand-ins.tsv")
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .filter_map(|l| {
                let mut cells = l.split('\t').map(str::trim);
                Some((cells.next()?, cells.next()?, cells.next()?))
            })
            .collect()
    });
    let name = name.trim();
    let &(_, windows, on_mac) = table.iter().find(|(asked, _, _)| asked.eq_ignore_ascii_case(name))?;
    let drawn = if mac { on_mac } else { windows };
    (drawn != "itself").then_some(drawn)
}

pub(crate) fn typeface_aliases() -> impl Iterator<Item = &'static (&'static str, &'static str)> {
    ALIAS_TABLES.into_iter().flat_map(|(_, rows)| rows.iter())
}

/// Which rows of the tables a lookup follows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum AliasRows {
    /// `SAME_TYPEFACE_NAMES` only: the typeface itself (whether an embedded font is already here).
    SameTypeface,
    /// And `STAND_IN_TYPEFACES`: what the typeface measures, as 0.8.12 (its rows, rises, underline, GDI's metrics), and a presentation's list of missing fonts.
    Measures,
    /// And `STAND_IN_TYPEFACES` and `METRIC_ALIAS_TYPEFACES`: drawing in a workbook, a presentation, an EMF (not K0273's rows, as 0.8.12).
    StandIns,
    /// And the rows of `CROSS_OS_STAND_IN_TYPEFACES` of `OFFICE_PC_CROSS_OS`: drawing in a Word document.
    WordDocument,
    /// Every row (the places no document speaks for).
    All,
}

/// The three tables, in the order a lookup reads them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum AliasTable {
    SameTypeface,
    StandIn,
    MetricAlias,
    CrossOs,
}

const ALIAS_TABLES: [(AliasTable, &[(&str, &str)]); 4] = [
    (AliasTable::SameTypeface, SAME_TYPEFACE_NAMES),
    (AliasTable::StandIn, STAND_IN_TYPEFACES),
    (AliasTable::MetricAlias, METRIC_ALIAS_TYPEFACES),
    (AliasTable::CrossOs, CROSS_OS_STAND_IN_TYPEFACES),
];

impl AliasRows {
    /// Whether a row of `table` asking for `asked` is followed.
    fn follows(self, asked: &str, table: AliasTable) -> bool {
        match self {
            AliasRows::SameTypeface => table == AliasTable::SameTypeface,
            AliasRows::Measures => matches!(table, AliasTable::SameTypeface | AliasTable::StandIn),
            AliasRows::StandIns => table != AliasTable::CrossOs,
            AliasRows::WordDocument => table != AliasTable::CrossOs || OFFICE_PC_CROSS_OS.iter().any(|n| n.eq_ignore_ascii_case(asked)),
            AliasRows::All => true,
        }
    }
}

/// Direct match of an OpenType face's family names (all locales) against `installed`,
/// without expanding `typeface_aliases()`.
fn resolve_direct_in(candidates: &[String], installed: &HashSet<String>) -> Option<SharedString> {
    for cand in candidates {
        if let Some(exact) = installed.get(cand.as_str()) {
            return Some(SharedString::from(exact.clone()));
        }
    }
    for cand in candidates {
        if let Some(found) = installed.iter().find(|f| f.eq_ignore_ascii_case(cand)) {
            return Some(SharedString::from(found.clone()));
        }
    }
    None
}

/// Single primitive lookup for a typeface name `q` against `installed` and the
/// OpenType `name` table (`extra_index` and, when `use_system_index` is true,
/// `system_opentype_index()`, covering every locale name of every installed font file).
/// Does NOT expand `typeface_aliases()`.
fn find_installed_face(
    q: &str,
    installed: &HashSet<String>,
    extra_index: Option<&OpenTypeIndex>,
    use_system_index: bool,
) -> Option<(SharedString, Option<(FontWeight, bool)>)> {
    if let Some(idx) = extra_index
        && let Some((cands, weight, italic)) = idx.lookup_candidates(q)
        && let Some(family) = resolve_direct_in(cands, installed)
    {
        return Some((family, Some((FontWeight(f32::from(weight)), italic))));
    }
    if use_system_index
        && let Some((cands, weight, italic)) = system_opentype_index().lookup_candidates(q)
        && let Some(family) = resolve_direct_in(cands, installed)
    {
        return Some((family, Some((FontWeight(f32::from(weight)), italic))));
    }
    if let Some(exact) = installed.get(q) {
        return Some((SharedString::from(exact.clone()), None));
    }
    if let Some(found) = installed.iter().find(|f| f.eq_ignore_ascii_case(q)) {
        return Some((SharedString::from(found.clone()), None));
    }
    None
}

/// Direct lookup of `name` against `installed` and the all-locale OpenType index
/// (including weight-suffix stripping), WITHOUT expanding `typeface_aliases()`.
/// Used as pass 1 of [`first_installed_family`] so an actually-installed later candidate
/// in a fallback table is never shadowed by an earlier candidate's alias.
fn resolve_installed_face_without_alias(
    name: &str,
    installed: &HashSet<String>,
    extra_index: Option<&OpenTypeIndex>,
    use_system_index: bool,
) -> Option<SharedString> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    if let Some((family, _)) = find_installed_face(name, installed, extra_index, use_system_index) {
        return Some(family);
    }
    if let Some((base, _)) = strip_weight_suffix(name)
        && let Some((family, _)) = find_installed_face(base, installed, extra_index, use_system_index)
    {
        return Some(family);
    }
    None
}

/// Breadth-first traversal of `typeface_aliases()` starting from `seeds`, resolving
/// every alias candidate through [`find_installed_face`] (so localized OS font tables
/// such as `游ゴシック` / `微软雅黑` / `微軟正黑體` / `맑은 고딕` match English alias
/// targets via OpenType `name` tables in the exact same priority order as English OSes).
/// A target's own rows are followed after all the seeds' rows: many rows only give another
/// name of the same typeface ("ヒラギノ角ゴシック" is "Hiragino Sans"), and a typeface asked
/// for by any of its names is drawn as it is by its other names (K0275 R1: on Windows,
/// ヒラギノ角ゴシック is 游ゴシック as Hiragino Sans is). Breadth first, so a nearer row always wins.
/// `rows`: which of the tables' rows are followed (`AliasRows`).
fn find_installed_alias(
    seeds: &[&str],
    installed: &HashSet<String>,
    extra_index: Option<&OpenTypeIndex>,
    use_system_index: bool,
    rows: AliasRows,
) -> Option<SharedString> {
    let mut visited: HashSet<String> = HashSet::new();
    let mut queue: VecDeque<&str> = VecDeque::new();
    for &seed in seeds {
        let key = seed.trim().to_lowercase();
        if !key.is_empty() && visited.insert(key) {
            queue.push_back(seed);
        }
    }
    while let Some(cur) = queue.pop_front() {
        for (table, table_rows) in ALIAS_TABLES {
            for &(office, other) in table_rows {
                if office != cur && !office.eq_ignore_ascii_case(cur) {
                    continue;
                }
                if !rows.follows(office, table) {
                    continue;
                }
                if !visited.insert(other.to_lowercase()) {
                    continue;
                }
                if let Some((family, _)) = find_installed_face(other, installed, extra_index, use_system_index) {
                    return Some(family);
                }
                queue.push_back(other);
            }
        }
    }
    None
}

/// Single unified typeface lookup against `installed`, consulting `extra_index` (e.g.
/// embedded fonts), the system OpenType `name` + `OS/2` index (when `use_system_index`
/// is true), `typeface_aliases()` (resolved through the same all-locale OpenType lookup),
/// and `WEIGHT_SUFFIXES`.
pub(crate) fn resolve_font_with_index(
    name: &str,
    installed: &HashSet<String>,
    extra_index: Option<&OpenTypeIndex>,
    use_system_index: bool,
) -> Option<(SharedString, FontWeight, bool)> {
    resolve_font_with(name, installed, extra_index, use_system_index, AliasRows::All)
}

/// [`resolve_font_with_index`] by the typeface itself: its names in every language and on every system (`SAME_TYPEFACE_NAMES`), not a typeface of another design
/// that stands in for it. For whether an embedded font is already here (an embedded Segoe UI is used on a PC with only Arial).
pub(crate) fn resolve_same_typeface(
    name: &str,
    installed: &HashSet<String>,
    extra_index: Option<&OpenTypeIndex>,
    use_system_index: bool,
) -> Option<(SharedString, FontWeight, bool)> {
    resolve_font_with(name, installed, extra_index, use_system_index, AliasRows::SameTypeface)
}

/// [`resolve_font_with_index`] for what the typeface measures (its file's rows, rises of scripts, underline and strike, GDI's metrics, EMF's text): the typeface
/// itself and the stand-ins of `STAND_IN_TYPEFACES` that 0.8.12 measured by, not #446's metric aliases or K0273's cross-system rows (K0273's metrics: Segoe UI on a
/// Mac is measured by the table of the typefaces Office ships, not by Arial's file).
pub(crate) fn resolve_font_for_measures(
    name: &str,
    installed: &HashSet<String>,
    extra_index: Option<&OpenTypeIndex>,
    use_system_index: bool,
) -> Option<(SharedString, FontWeight, bool)> {
    resolve_font_with(name, installed, extra_index, use_system_index, AliasRows::Measures)
}

/// [`resolve_font_with_index`] for a presentation's list of missing fonts (Replace Fonts, `is_presentation_font_available`): a typeface is there by its own names
/// and by the stand-ins 0.8.12 had (Helvetica's Arial), not by #446's metric aliases or K0273's cross-system rows (a PC with only Arial lacks Segoe UI). The same
/// rows as the measures.
pub(crate) fn resolve_font_for_missing_fonts(
    name: &str,
    installed: &HashSet<String>,
    extra_index: Option<&OpenTypeIndex>,
    use_system_index: bool,
) -> Option<(SharedString, FontWeight, bool)> {
    resolve_font_with(name, installed, extra_index, use_system_index, AliasRows::Measures)
}

/// [`resolve_font_with_index`] for drawing as 0.8.12 did: the typeface itself or a stand-in of `STAND_IN_TYPEFACES`, not K0273's cross-system rows. Workbooks,
/// presentations and EMF.
pub(crate) fn resolve_font_with_stand_ins(
    name: &str,
    installed: &HashSet<String>,
    extra_index: Option<&OpenTypeIndex>,
    use_system_index: bool,
) -> Option<(SharedString, FontWeight, bool)> {
    resolve_font_with(name, installed, extra_index, use_system_index, AliasRows::StandIns)
}

/// [`resolve_font_with_stand_ins`] for drawing a Word document: and K0273's cross-system stand-ins of a typeface Office's PC has (`OFFICE_PC_CROSS_OS`).
pub(crate) fn resolve_font_for_word(
    name: &str,
    installed: &HashSet<String>,
    extra_index: Option<&OpenTypeIndex>,
    use_system_index: bool,
) -> Option<(SharedString, FontWeight, bool)> {
    resolve_font_with(name, installed, extra_index, use_system_index, AliasRows::WordDocument)
}

fn resolve_font_with(
    name: &str,
    installed: &HashSet<String>,
    extra_index: Option<&OpenTypeIndex>,
    use_system_index: bool,
    rows: AliasRows,
) -> Option<(SharedString, FontWeight, bool)> {
    ibis_office_base::frame_stats::count("typeface_lookup");
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let lookup_entry = |q: &str| -> Option<(&[String], u16, bool)> {
        extra_index
            .and_then(|idx| idx.lookup_candidates(q))
            .or_else(|| use_system_index.then(|| system_opentype_index().lookup_candidates(q)).flatten())
    };
    let resolve_entry_alias = |q: &str| -> Option<(SharedString, FontWeight, bool)> {
        let (cands, weight, italic) = lookup_entry(q)?;
        let seeds: Vec<&str> = cands.iter().map(String::as_str).collect();
        let family = find_installed_alias(&seeds, installed, extra_index, use_system_index, rows)?;
        Some((family, FontWeight(f32::from(weight)), italic))
    };

    // 1. Direct match in OpenType `name` table (all locales) or `installed`.
    if let Some((family, meta)) = find_installed_face(name, installed, extra_index, use_system_index) {
        let (weight, italic) = meta.unwrap_or_else(|| (strip_weight_suffix(name).map_or(FontWeight::NORMAL, |(_, w)| w), false));
        return Some((family, weight, italic));
    }

    // 2. OpenType entry's family names resolved through `typeface_aliases()` (preserves OS/2 weight/italic,
    // e.g. `游ゴシック Medium` -> `YuGothic` at weight 500 on macOS).
    if let Some(resolved) = resolve_entry_alias(name) {
        return Some(resolved);
    }

    // 3. `typeface_aliases()` (each alias candidate checked against all-locale OpenType index + `installed`).
    if let Some(family) = find_installed_alias(&[name], installed, extra_index, use_system_index, rows) {
        let weight = strip_weight_suffix(name).map_or(FontWeight::NORMAL, |(_, w)| w);
        return Some((family, weight, false));
    }

    // 4. Weight suffix stripping ("Segoe UI Semilight" -> "Segoe UI" at weight 350,
    //    "Hiragino Sans W3" / "ヒラギノ角ゴシック Bold" -> "游ゴシック").
    if let Some((base, weight)) = strip_weight_suffix(name) {
        if let Some((family, meta)) = find_installed_face(base, installed, extra_index, use_system_index) {
            return Some((family, weight, meta.is_some_and(|(_, it)| it)));
        }
        if let Some((family, _, italic)) = resolve_entry_alias(base) {
            return Some((family, weight, italic));
        }
        if let Some(family) = find_installed_alias(&[base], installed, extra_index, use_system_index, rows) {
            return Some((family, weight, false));
        }
    }

    None
}

/// [`resolve_font_with_index`] without `typeface_aliases()`: the typeface itself, by any of its names (all-locale OpenType `name` table) or without its weight word, and
/// nothing that only stands in for it. For a Word document's typeface that Word's PC does not have (`Fonts::word_lacks`): Word draws it by its font table, not by
/// a typeface of another system (K0275 §7).
pub(crate) fn resolve_font_without_aliases(
    name: &str,
    installed: &HashSet<String>,
    extra_index: Option<&OpenTypeIndex>,
    use_system_index: bool,
) -> Option<(SharedString, FontWeight, bool)> {
    ibis_office_base::frame_stats::count("typeface_lookup");
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    if let Some((family, meta)) = find_installed_face(name, installed, extra_index, use_system_index) {
        let (weight, italic) = meta.unwrap_or_else(|| (strip_weight_suffix(name).map_or(FontWeight::NORMAL, |(_, w)| w), false));
        return Some((family, weight, italic));
    }
    let (base, weight) = strip_weight_suffix(name)?;
    let (family, meta) = find_installed_face(base, installed, extra_index, use_system_index)?;
    Some((family, weight, meta.is_some_and(|(_, it)| it)))
}

/// The first of `names` that is installed, in two passes (K0275):
/// 1. Pass 1: check every candidate in `names` for an actual installed match (direct name,
///    all-locale OpenType `name` table, or weight-stripped base — NO `typeface_aliases()`).
/// 2. Pass 2: only when none of `names` is actually installed, resolve `names` in the same
///    order with `typeface_aliases()` enabled via [`resolve_font_with_index`].
pub(crate) fn first_installed_family(names: &[&str], installed: &HashSet<String>, extra_index: Option<&OpenTypeIndex>, use_system_index: bool) -> Option<SharedString> {
    names
        .iter()
        .find_map(|n| resolve_installed_face_without_alias(n, installed, extra_index, use_system_index))
        .or_else(|| names.iter().find_map(|n| resolve_font_with_index(n, installed, extra_index, use_system_index).map(|(family, _, _)| family)))
}

#[cfg(test)]
mod measures_tests {
    use super::{
        CROSS_OS_STAND_IN_TYPEFACES, METRIC_ALIAS_TYPEFACES, OFFICE_PC_CROSS_OS, SAME_TYPEFACE_NAMES, STAND_IN_TYPEFACES, resolve_font_for_measures, resolve_font_for_word,
        resolve_font_with_index, resolve_font_with_stand_ins, resolve_same_typeface,
    };
    use std::collections::HashSet;

    fn installed(names: &[&str]) -> HashSet<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    type Lookup = fn(&str, &HashSet<String>, Option<&crate::shape_view::OpenTypeIndex>, bool) -> Option<(gpui_kit::SharedString, gpui_kit::FontWeight, bool)>;

    fn by(lookup: Lookup, name: &str, have: &HashSet<String>) -> Option<String> {
        lookup(name, have, None, false).map(|(f, _, _)| f.to_string())
    }

    /// The measures follow the rows 0.8.12 measured by (the other names of the typeface and `STAND_IN_TYPEFACES`), not #446's metric aliases or K0273's rows:
    /// a PC with only stand-ins measures Segoe UI, Helvetica Neue, Noto Sans, Roboto, Hiragino Sans and Palatino by nothing of theirs (the table of the typefaces
    /// Office ships, or the measures of a typeface the PC lacks), though they are drawn; Calibri by Carlito and Century by Times New Roman, as 0.8.12.
    #[test]
    fn stand_ins_draw_but_do_not_measure() {
        let have = installed(&["Arial", "IBM Plex Sans", "Liberation Sans", "YuGothic", "Helvetica", "Carlito", "Times New Roman", "P052"]);
        for name in ["Segoe UI", "Helvetica Neue", "Noto Sans", "Roboto", "Hiragino Sans", "Palatino"] {
            assert!(by(resolve_font_with_index, name, &have).is_some(), "{name} is drawn in a stand-in somewhere");
            assert_eq!(by(resolve_font_for_measures, name, &have), None, "{name} is not measured by its stand-in's file");
        }
        for (name, family) in [("Calibri", "Carlito"), ("Century", "Times New Roman"), ("游ゴシック", "YuGothic")] { // i18n-ok（試験のフォント名）
            assert_eq!(by(resolve_font_for_measures, name, &have).as_deref(), Some(family), "{name}, as 0.8.12");
        }
        // Whether an embedded font is already here: the typeface itself only (an embedded Calibri is used on a PC with Carlito).
        assert_eq!(by(resolve_same_typeface, "Calibri", &have), None);
        // The typeface itself is measured by its own file, by any of its names.
        let have = installed(&["Segoe UI", "Hiragino Sans", "YuGothic", "MS Gothic", "BIZ UDMincho Medium"]);
        for (name, family) in [
            ("Segoe UI", "Segoe UI"),
            ("ヒラギノ角ゴシック", "Hiragino Sans"), // i18n-ok（試験のフォント名）
            ("游ゴシック", "YuGothic"), // i18n-ok（試験のフォント名）
            ("ＭＳ ゴシック", "MS Gothic"), // i18n-ok（試験のフォント名）
            ("BIZ UD明朝 Medium", "BIZ UDMincho Medium"), // i18n-ok（試験のフォント名）
        ] {
            assert_eq!(by(resolve_same_typeface, name, &have).as_deref(), Some(family), "{name}");
            assert_eq!(by(resolve_font_for_measures, name, &have).as_deref(), Some(family), "{name}");
        }
    }

    /// Drawing: workbooks, presentations and EMF follow the rows 0.8.12 had, not K0273's; a Word document K0273's of the typefaces Office's PC has only.
    #[test]
    fn k0273s_rows_draw_in_a_word_document_only_for_office_s_typefaces() {
        let have = installed(&["Arial", "Helvetica", "IBM Plex Sans", "PingFang SC", "PingFang TC", "Carlito"]);
        // The rows 0.8.12 had, everywhere.
        for lookup in [resolve_font_with_stand_ins as Lookup, resolve_font_for_word] {
            assert_eq!(by(lookup, "Calibri", &have).as_deref(), Some("Carlito"));
        }
        for (name, family) in [("Segoe UI", "Arial"), ("Microsoft YaHei", "PingFang SC"), ("Microsoft JhengHei", "PingFang TC")] {
            assert_eq!(by(resolve_font_for_word, name, &have).as_deref(), Some(family), "{name} in a Word document");
            assert_eq!(by(resolve_font_with_stand_ins, name, &have), None, "{name} elsewhere, as 0.8.12");
        }
        for name in ["Helvetica Neue", "Noto Sans", "Roboto"] {
            assert_eq!(by(resolve_font_for_word, name, &have), None, "{name} in a Word document: Word's font table");
            assert_eq!(by(resolve_font_with_stand_ins, name, &have), None, "{name} elsewhere, as 0.8.12");
        }
    }

    /// The three tables: K0273's rows are only in the third, every typeface of `OFFICE_PC_CROSS_OS` has rows there, and no name is both another name of a typeface
    /// and a stand-in's (except BIZ UD明朝 Medium's two weights).
    #[test]
    fn the_tables_are_apart() {
        for name in OFFICE_PC_CROSS_OS {
            assert!(CROSS_OS_STAND_IN_TYPEFACES.iter().any(|(asked, _)| asked == name), "{name} has K0273's rows");
        }
        for (asked, other) in SAME_TYPEFACE_NAMES {
            assert!(!STAND_IN_TYPEFACES.iter().chain(METRIC_ALIAS_TYPEFACES).chain(CROSS_OS_STAND_IN_TYPEFACES).any(|row| row == &(*asked, *other)), "{asked} -> {other} in two tables");
        }
        for (asked, _) in CROSS_OS_STAND_IN_TYPEFACES.iter().chain(METRIC_ALIAS_TYPEFACES) {
            assert!(!SAME_TYPEFACE_NAMES.iter().chain(STAND_IN_TYPEFACES).any(|(a, _)| a == asked), "{asked}: the rows after 0.8.12 apart");
        }
    }
}

#[cfg(test)]
mod word_name_stand_in_tests {
    use super::word_name_stand_in_on;

    #[test]
    fn the_table_gives_words_typeface_by_name() {
        for mac in [false, true] {
            assert_eq!(word_name_stand_in_on("Myriad Pro", mac), Some("Segoe UI"));
            assert_eq!(word_name_stand_in_on("Courier", mac), Some("Courier New"));
            assert_eq!(word_name_stand_in_on("New York", mac), Some("Times New Roman"));
            assert_eq!(word_name_stand_in_on("Zzq Sans", mac), None);
            assert_eq!(word_name_stand_in_on("Minion Pro", mac), None);
        }
        // Word for Mac draws a typeface macOS has itself.
        assert_eq!(word_name_stand_in_on(" geneva ", false), Some("Arial"));
        assert_eq!(word_name_stand_in_on(" geneva ", true), None);
        assert_eq!(word_name_stand_in_on("Lucida Grande", false), Some("Segoe UI"));
        assert_eq!(word_name_stand_in_on("Lucida Grande", true), None);
        // Word for Mac substitutes macOS-installed Copperplate for Windows Copperplate Gothic Light (#400).
        assert_eq!(word_name_stand_in_on("Copperplate Gothic Light", true), Some("Copperplate"));
        assert_eq!(word_name_stand_in_on("Copperplate Gothic Light", false), None);
    }
}
