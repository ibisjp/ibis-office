// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0275: a typeface is found by any of its names, whatever language the system lists its typefaces in, and the candidates of a table are taken in their order
//! (tasks/doc/test-design/K0275.md). The names are those of real systems (`data/typefaces/*.tsv`, made by scripts/corpus/typeface_names.py: names only).
use super::{
    EAST_ASIAN_FALLBACKS, KOREAN_SANS_STAND_INS, KOREAN_SERIF_STAND_INS, MS_GOTHIC_STAND_INS, MS_MINCHO_STAND_INS, OpenTypeFaceInfo, OpenTypeIndex, WORD_CALIBRI_STAND_INS,
    WORD_CAMBRIA_STAND_INS, WORD_MALGUN_GOTHIC_STAND_INS, WORD_MICROSOFT_YAHEI_STAND_INS, first_installed_family, resolve_font_with_index, workbook_charset128_stand_in, workbook_latin_stand_in,
};
use std::collections::{BTreeMap, HashSet};

const ENGLISH: u16 = 0x0409;
const JAPANESE: u16 = 0x0411;
const WINDOWS: &str = include_str!("data/typefaces/windows.tsv");

/// A face: its names as (id, language, name).
struct Face {
    weight: u16,
    italic: bool,
    width: u16,
    axis: Option<(u16, u16)>,
    names: Vec<(u16, u16, String)>,
}

impl Face {
    fn made_up(english: &str, local: &str) -> Face {
        Face { weight: 400, italic: false, width: 5, axis: None, names: vec![(1, ENGLISH, english.into()), (1, JAPANESE, local.into())] }
    }

    fn read(line: &str) -> Face {
        let f: Vec<&str> = line.split('\t').collect();
        let axis = f[5].split_once(':').map(|(least, rest)| (least.parse().unwrap(), rest.rsplit(':').next().unwrap().parse().unwrap()));
        let names = f[6..]
            .iter()
            .map(|n| {
                let (key, name) = n.split_once('=').expect("id/language=name");
                let (id, language) = key.split_once('/').expect("id/language");
                (id.parse().unwrap(), u16::from_str_radix(language, 16).unwrap_or(0), name.to_string())
            })
            .collect();
        Face { weight: f[2].parse().unwrap(), italic: f[3] == "1", width: f[4].parse().unwrap(), axis, names }
    }

    /// The name a system of `language` lists the family under: the typographic family's, in that language, or else in English.
    fn listed(&self, language: u16) -> String {
        let of = |id: u16, l: u16| self.names.iter().find(|(i, lang, _)| *i == id && *lang == l).map(|(_, _, n)| n.clone());
        [16, 1].iter().find_map(|id| of(*id, language).or_else(|| of(*id, ENGLISH))).unwrap_or_else(|| self.names[0].2.clone())
    }

    fn info(&self) -> OpenTypeFaceInfo {
        let of = |id: u16| {
            let mut out: Vec<String> = Vec::new();
            for (_, _, n) in self.names.iter().filter(|(i, _, _)| *i == id) {
                if !out.contains(n) {
                    out.push(n.clone());
                }
            }
            out
        };
        OpenTypeFaceInfo {
            id16_names: of(16),
            id1_names: of(1),
            id4_names: of(4),
            weight: self.weight,
            italic: self.italic,
            family_weight: self.axis.map(|(least, most)| 400.clamp(least, most)),
            width_class: self.width,
            family_by_language: self.names.iter().filter(|(i, _, _)| *i != 4).cloned().collect(),
        }
    }
}

/// How a system lists its typefaces.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Lists {
    /// In its own language, in English where the file has no name in it (Windows, macOS).
    In(u16),
    /// Under every name of the file.
    Every,
}

struct System {
    installed: HashSet<String>,
    index: OpenTypeIndex,
    /// Every name of every family, in small letters, and what the system lists it as.
    families: BTreeMap<String, Vec<String>>,
}

impl System {
    fn new(faces: &[Face], lists: Lists) -> System {
        let mut s = System { installed: HashSet::new(), index: OpenTypeIndex::default(), families: BTreeMap::new() };
        for face in faces {
            let listed: Vec<String> = match lists {
                Lists::In(language) => vec![face.listed(language)],
                Lists::Every => face.names.iter().filter(|(i, _, _)| *i != 4).map(|(_, _, n)| n.clone()).collect(),
            };
            s.index.insert_face(&face.info());
            for (_, _, name) in &face.names {
                let known = s.families.entry(name.to_lowercase()).or_default();
                known.extend(listed.iter().cloned());
            }
            s.installed.extend(listed);
        }
        s
    }

    /// The names the system lists the typeface `name` under (empty: it is not there).
    fn has(&self, name: &str) -> &[String] {
        self.families.get(&name.to_lowercase()).map_or(&[], Vec::as_slice)
    }

    fn find(&self, name: &str) -> Option<String> {
        resolve_font_with_index(name, &self.installed, Some(&self.index), false).map(|(family, _, _)| family.to_string())
    }

    fn first(&self, names: &[&str]) -> Option<String> {
        first_installed_family(names, &self.installed, Some(&self.index), false).map(|f| f.to_string())
    }
}

/// The rows of `typeface_aliases()` by the name asked for, the candidates in their order.
fn aliases() -> Vec<(&'static str, Vec<&'static str>)> {
    let mut out: Vec<(&str, Vec<&str>)> = Vec::new();
    for (asked, other) in super::typeface_aliases() {
        match out.iter_mut().find(|(a, _)| a == asked) {
            Some((_, others)) => others.push(other),
            None => out.push((asked, vec![other])),
        }
    }
    out
}

/// The tables of candidates, first to last.
fn tables() -> Vec<(&'static str, Vec<&'static str>)> {
    vec![
        ("EAST_ASIAN_FALLBACKS", EAST_ASIAN_FALLBACKS.to_vec()),
        ("MS_GOTHIC_STAND_INS", MS_GOTHIC_STAND_INS.to_vec()),
        ("MS_MINCHO_STAND_INS", MS_MINCHO_STAND_INS.to_vec()),
        ("KOREAN_SANS_STAND_INS", KOREAN_SANS_STAND_INS.to_vec()),
        ("KOREAN_SERIF_STAND_INS", KOREAN_SERIF_STAND_INS.to_vec()),
        // The Chinese, Korean and Latin tables go through the same lookup (K0275).
        ("WORD_CAMBRIA_STAND_INS", WORD_CAMBRIA_STAND_INS.to_vec()),
        ("WORD_CALIBRI_STAND_INS", WORD_CALIBRI_STAND_INS.to_vec()),
        ("WORD_MALGUN_GOTHIC_STAND_INS", WORD_MALGUN_GOTHIC_STAND_INS.to_vec()),
        ("WORD_MICROSOFT_YAHEI_STAND_INS", WORD_MICROSOFT_YAHEI_STAND_INS.to_vec()),
        ("workbook_charset128_stand_in(1)", workbook_charset128_stand_in(Some(1)).unwrap_or_default().to_vec()),
        ("workbook_latin_stand_in(1)", workbook_latin_stand_in(Some(1)).to_vec()),
        ("workbook_latin_stand_in(3)", workbook_latin_stand_in(Some(3)).to_vec()),
        ("workbook_latin_stand_in(None)", workbook_latin_stand_in(None).to_vec()),
    ]
}

/// The real systems.
fn systems() -> Vec<(&'static str, System)> {
    let faces = |tsv: &str| tsv.lines().map(Face::read).collect::<Vec<_>>();
    let windows = faces(WINDOWS);
    vec![
        ("Windows in Japanese", System::new(&windows, Lists::In(JAPANESE))),
        ("Windows in English", System::new(&windows, Lists::In(ENGLISH))),
        ("Windows, every name", System::new(&windows, Lists::Every)),
    ]
}

fn check(wrong: Vec<String>) {
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.iter().take(60).cloned().collect::<Vec<_>>().join("\n"));
}

const LISTS: [Lists; 3] = [Lists::In(ENGLISH), Lists::In(JAPANESE), Lists::Every];

/// A name of its own for each typeface, as 游ゴシック is Yu Gothic's.
fn local(name: &str) -> String {
    format!("\u{4eee}{name}")
}

/// T01: every row of the aliases × every pair of its candidates × the three ways a system lists them: the one named first is taken.
#[test]
fn k0275_t01_the_first_alias_installed_is_taken() {
    let mut wrong = Vec::new();
    for (asked, others) in aliases() {
        for (i, first) in others.iter().enumerate() {
            for later in std::iter::once(None).chain(others[i + 1..].iter().map(Some)) {
                for lists in LISTS {
                    // The later one is listed by its English name: what a Japanese PC does with Noto Sans JP.
                    let mut faces = vec![Face::made_up(first, &local(first))];
                    faces.extend(later.map(|l| Face::made_up(l, l)));
                    let s = System::new(&faces, lists);
                    let got = s.find(asked);
                    if !got.as_ref().is_some_and(|g| s.has(first).contains(g)) {
                        wrong.push(format!("{asked}, {lists:?}: {first} and {later:?} are installed: {got:?}"));
                    }
                }
            }
        }
    }
    check(wrong);
}

/// T02: every table of candidates × every pair × the three ways: the one named first is taken, not an alias of one that is not installed.
#[test]
fn k0275_t02_the_first_candidate_installed_is_taken() {
    let mut wrong = Vec::new();
    for (table, names) in tables() {
        for (i, first) in names.iter().enumerate() {
            for later in std::iter::once(None).chain(names[i + 1..].iter().map(Some)) {
                for lists in LISTS {
                    let mut faces = vec![Face::made_up(first, &local(first))];
                    faces.extend(later.map(|l| Face::made_up(l, l)));
                    let s = System::new(&faces, lists);
                    let got = s.first(&names);
                    if !got.as_ref().is_some_and(|g| s.has(first).contains(g)) {
                        wrong.push(format!("{table}, {lists:?}: {first} and {later:?} are installed: {got:?}"));
                    }
                }
            }
        }
    }
    check(wrong);
}

/// T03: the same on the real systems: each alias and each table give the first of their names that is there, by any of its names.
#[test]
fn k0275_t03_the_first_one_on_real_systems() {
    let mut wrong = Vec::new();
    for (system, s) in systems() {
        for (asked, others) in aliases() {
            let Some(first) = std::iter::once(&asked).chain(&others).find(|n| !s.has(n).is_empty()) else { continue };
            let got = s.find(asked);
            if !got.as_ref().is_some_and(|g| s.has(first).contains(g)) {
                wrong.push(format!("{system}: {asked} is {got:?}, not {first}, listed as {:?}", s.has(first)));
            }
        }
        for (table, names) in tables() {
            let Some(first) = names.iter().find(|n| !s.has(n).is_empty()) else { continue };
            let got = s.first(&names);
            if !got.as_ref().is_some_and(|g| s.has(first).contains(g)) {
                wrong.push(format!("{system}: {table} is {got:?}, not {first}, listed as {:?}", s.has(first)));
            }
        }
    }
    check(wrong);
}

/// T04: what went wrong with K0273: on Windows in Japanese, with Yu Gothic and Noto Sans JP, a typeface of macOS is drawn with Yu Gothic.
#[test]
fn k0275_t04_hiragino_is_yu_gothic_on_windows_in_japanese() {
    let yu_gothic = "\u{6e38}\u{30b4}\u{30b7}\u{30c3}\u{30af}";
    let mut wrong = Vec::new();
    for (system, s) in systems() {
        let want = if system == "Windows in English" { "Yu Gothic" } else { yu_gothic };
        for got in [s.find("Hiragino Sans"), s.find("Hiragino Sans W3"), s.first(&EAST_ASIAN_FALLBACKS)] {
            if got.as_deref() != Some(want) && !(system == "Windows, every name" && got.as_deref() == Some("Yu Gothic")) {
                wrong.push(format!("{system}: {got:?}, not {want}"));
            }
        }
    }
    check(wrong);
}

/// T05: every typeface of a system is found by each of its names, in each language, as itself.
#[test]
fn k0275_t05_every_name_finds_its_own_typeface() {
    let mut wrong = Vec::new();
    for (system, s) in systems() {
        for (name, listed) in &s.families {
            let got = s.find(name);
            if !got.as_ref().is_some_and(|g| listed.contains(g)) {
                wrong.push(format!("{system}: {name} is {got:?}, not {listed:?}"));
            }
        }
    }
    check(wrong);
}

/// T06: the language of the system does not change which typeface (which file) is found.
#[test]
fn k0275_t06_the_same_typeface_in_every_language() {
    let faces: Vec<Face> = WINDOWS.lines().map(Face::read).collect();
    let (japanese, english) = (System::new(&faces, Lists::In(JAPANESE)), System::new(&faces, Lists::In(ENGLISH)));
    // What Windows in Japanese lists -> what Windows in English does.
    let pairs: HashSet<(String, String)> = faces.iter().map(|f| (f.listed(JAPANESE), f.listed(ENGLISH))).collect();
    let mut asked: Vec<String> = aliases().iter().flat_map(|(a, others)| std::iter::once(a).chain(others).map(|n| n.to_string()).collect::<Vec<_>>()).collect();
    asked.extend(japanese.families.keys().cloned());
    let mut wrong = Vec::new();
    for name in asked {
        match (japanese.find(&name), english.find(&name)) {
            (None, None) => {}
            (Some(j), Some(e)) if pairs.contains(&(j.clone(), e.clone())) => {}
            (j, e) => wrong.push(format!("{name}: {j:?} in Japanese, {e:?} in English")),
        }
    }
    check(wrong);
}

/// K0275 extra CJK matrix: all 4 CJK scripts (JP / ZH-Hans / ZH-Hant / KO) × 3 installed-table modes
/// (localized only / English only / both) with `Noto Sans JP` (and script Noto Sans) installed,
/// plus weighted localized alias and 2-pass candidate-table priority checks.
#[test]
fn k0275_cjk_four_scripts_three_tables_with_noto_sans_jp() {
    let check_three = |label: &str, requests: &[&str], en_target: &str, local_target: &str, extras: &[&str]| {
        let mut faces = vec![Face::made_up(en_target, local_target)];
        for &ex in extras {
            faces.push(Face::made_up(ex, ex));
        }
        for lists in LISTS {
            let s = System::new(&faces, lists);
            let want = s.has(en_target);
            assert!(!want.is_empty(), "{label}/{lists:?}: {en_target} missing");
            for &req in requests {
                let got = s.find(req);
                assert!(
                    got.as_ref().is_some_and(|g| want.contains(g)),
                    "K0275 {label}/{lists:?}: {req} -> {got:?}, want one of {want:?}"
                );
            }
        }
    };

    // Japanese (Windows & macOS)
    check_three(
        "ja-win",
        &["Hiragino Sans", "\u{30d2}\u{30e9}\u{30ae}\u{30ce}\u{89d2}\u{30b4}\u{30b7}\u{30c3}\u{30af}", "Hiragino Sans W3", "Noto Sans CJK JP"],
        "Yu Gothic",
        "\u{6e38}\u{30b4}\u{30b7}\u{30c3}\u{30af}",
        &["Noto Sans JP"],
    );
    check_three(
        "ja-mac",
        &["Noto Sans CJK JP"],
        "Hiragino Sans",
        "\u{30d2}\u{30e9}\u{30ae}\u{30ce}\u{89d2}\u{30b4}\u{30b7}\u{30c3}\u{30af}",
        &["Noto Sans JP"],
    );
    // Simplified Chinese (Windows & macOS)
    check_three(
        "zh-hans-win",
        &["PingFang SC", "Noto Sans CJK SC"],
        "Microsoft YaHei",
        "\u{5fae}\u{8f6f}\u{96c5}\u{9ed1}",
        &["Noto Sans JP", "Noto Sans SC"],
    );
    check_three(
        "zh-hans-mac",
        &["Microsoft YaHei", "Noto Sans CJK SC"],
        "PingFang SC",
        "\u{82f9}\u{65b9}-\u{7b80}",
        &["Noto Sans JP", "Noto Sans SC"],
    );
    // Traditional Chinese (Windows & macOS)
    check_three(
        "zh-hant-win",
        &["PingFang TC", "Noto Sans CJK TC"],
        "Microsoft JhengHei",
        "\u{5fae}\u{8edf}\u{6b63}\u{9ed1}\u{9ad4}",
        &["Noto Sans JP", "Noto Sans TC"],
    );
    check_three(
        "zh-hant-mac",
        &["Microsoft JhengHei", "Noto Sans CJK TC"],
        "PingFang TC",
        "\u{82f9}\u{65b9}-\u{7e41}",
        &["Noto Sans JP", "Noto Sans TC"],
    );
    // Korean (Windows & macOS)
    check_three(
        "ko-win",
        &["Apple SD Gothic Neo", "Noto Sans CJK KR"],
        "Malgun Gothic",
        "\u{b9d1}\u{c740} \u{ace0}\u{b515}",
        &["Noto Sans JP", "Noto Sans KR"],
    );
    check_three(
        "ko-mac",
        &["Noto Sans CJK KR"],
        "Apple SD Gothic Neo",
        "Apple SD \u{c0b0}\u{b3cc}\u{ace0}\u{b515} Neo",
        &["Noto Sans JP", "Noto Sans KR"],
    );

    // 2-pass candidate table: actually-installed IPAexGothic / Times New Roman must win over an earlier candidate's alias.
    let ipa = System::new(&[Face::made_up("IPAexGothic", "IPAexGothic"), Face::made_up("Noto Sans JP", "Noto Sans JP")], Lists::In(JAPANESE));
    assert_eq!(ipa.first(&MS_GOTHIC_STAND_INS).as_deref(), Some("IPAexGothic"));
    let tnr = System::new(&[Face::made_up("Times New Roman", "Times New Roman"), Face::made_up("Caladea", "Caladea")], Lists::In(JAPANESE));
    assert_eq!(tnr.first(&["Cambria", "Times New Roman"]).as_deref(), Some("Times New Roman"));
    let caladea = System::new(&[Face::made_up("Caladea", "Caladea")], Lists::In(JAPANESE));
    assert_eq!(caladea.first(&["Cambria", "Times New Roman"]).as_deref(), Some("Caladea"));
}

/// T08 (K0275): `Fonts::family` across docx, xlsx, and pptx on Japanese Windows + bundled `Noto Sans JP`
/// matches pre-K0273 stand-ins for Hiragino Sans, unknown Japanese font, Microsoft YaHei, Malgun Gothic,
/// PowerPoint charset 128/-128, PingFang SC, Apple SD Gothic Neo, and unknown Latin font (as 0.8.12 drew them: K0273's metrics, 2026-12-17).
#[test]
fn k0275_t08_fonts_family_ja_windows_with_noto_sans_jp_across_formats() {
    use std::collections::HashMap;
    let mut faces: Vec<Face> = WINDOWS.lines().map(Face::read).collect();
    // Ensure bundled Noto Sans JP is present alongside Japanese Windows' real font list.
    faces.push(Face::made_up("Noto Sans JP", "Noto Sans JP"));
    let ja_sys = System::new(&faces, Lists::In(JAPANESE));
    let yu_gothic = "\u{6e38}\u{30b4}\u{30b7}\u{30c3}\u{30af}";
    let ms_gothic = "\u{ff2d}\u{ff33} \u{30b4}\u{30b7}\u{30c3}\u{30af}";
    let ea_fallback = ja_sys.first(&EAST_ASIAN_FALLBACKS);
    assert_eq!(ea_fallback.as_deref(), Some(yu_gothic), "east_asian_fallback on ja-JP Windows");

    let make_fonts = |doc: bool, ppt: bool, traits: BTreeMap<String, ibis_doc_model::TypefaceTraits>| super::Fonts {
        installed: ja_sys.installed.clone(),
        embedded_index: ja_sys.index.clone(),
        east_asian_fallback: ea_fallback.clone().map(Into::into),
        substitutions: HashMap::new(),
        calibri_for_missing: ppt,
        docx_font_table: doc.then(Default::default),
        traits,
    };

    let docx = make_fonts(true, false, BTreeMap::new());
    let xlsx = make_fonts(false, false, BTreeMap::new());
    let mut ppt_traits = BTreeMap::new();
    ppt_traits.insert("\u{67b6}\u{7a7a}ShiftJIS\u{66f8}\u{4f53}".to_string(), ibis_doc_model::TypefaceTraits { family: None, charset: Some(128) });
    ppt_traits.insert("\u{67b6}\u{7a7a}PPT128\u{66f8}\u{4f53}".to_string(), ibis_doc_model::TypefaceTraits { family: None, charset: Some(-128) });
    let pptx = make_fonts(false, true, ppt_traits);

    for (label, fonts) in [("docx", &docx), ("xlsx", &xlsx), ("pptx", &pptx)] {
        assert!(ja_sys.has("Microsoft YaHei").contains(&fonts.family("Microsoft YaHei").0.to_string()), "{label}: Microsoft YaHei");
        assert!(ja_sys.has("Malgun Gothic").contains(&fonts.family("Malgun Gothic").0.to_string()), "{label}: Malgun Gothic");
        // Typefaces of other systems that Office's PC lacks (Hiragino Sans, PingFang SC, Apple SD Gothic Neo) are not drawn in K0273's cross-system stand-ins
        // (K0273's metrics, 2026-12-17: K0273's rows only in a Word document and only for Segoe UI, Microsoft YaHei and JhengHei). A Word document draws them as Word
        // draws a typeface it lacks (by its font table: Cambria where it does not list them, T14 below), a workbook and a presentation as 0.8.12 did: as a Japanese
        // typeface the PC lacks, by the names 0.8.12 took for East Asian (Hiragino: ＭＳ ゴシック here, as the made-up Japanese name below) and as a Latin one by the
        // others (PingFang SC, Apple SD Gothic Neo: Arial in a workbook, Calibri in a presentation, as the made-up Latin name below).
        // ヒラギノ角ゴシック, Hiragino Sans by its Japanese name, likewise: a Japanese name Word lacks is 游ゴシック in a Word document (T15).
        let (east_asian, latin) = match label {
            "docx" => ("Cambria", "Cambria"),
            "xlsx" => (ms_gothic, "Arial"),
            _ => (ms_gothic, "Calibri"),
        };
        for (name, want) in [("Hiragino Sans", east_asian), ("Hiragino Sans W3", east_asian), ("PingFang SC", latin), ("Apple SD Gothic Neo", latin)] {
            assert_eq!(fonts.family(name).0.as_ref(), want, "{label}: {name}");
        }
        let japanese_name = if label == "docx" { yu_gothic } else { ms_gothic };
        assert_eq!(fonts.family("\u{30d2}\u{30e9}\u{30ae}\u{30ce}\u{89d2}\u{30b4}\u{30b7}\u{30c3}\u{30af}").0.as_ref(), japanese_name, "{label}: ヒラギノ角ゴシック");
    }

    // Unknown Japanese typeface per format: Word -> 游ゴシック, Excel/PowerPoint -> ＭＳ ゴシック
    assert_eq!(docx.family("\u{67b6}\u{7a7a}\u{65e5}\u{672c}\u{8a9e}\u{66f8}\u{4f53}").0.as_ref(), yu_gothic);
    assert_eq!(xlsx.family("\u{67b6}\u{7a7a}\u{65e5}\u{672c}\u{8a9e}\u{66f8}\u{4f53}").0.as_ref(), ms_gothic);
    assert_eq!(pptx.family("\u{67b6}\u{7a7a}\u{65e5}\u{672c}\u{8a9e}\u{66f8}\u{4f53}").0.as_ref(), ms_gothic);
    // PowerPoint charset 128 (MS Gothic) & -128 (Yu Gothic)
    assert_eq!(pptx.family("\u{67b6}\u{7a7a}ShiftJIS\u{66f8}\u{4f53}").0.as_ref(), ms_gothic);
    assert_eq!(pptx.family("\u{67b6}\u{7a7a}PPT128\u{66f8}\u{4f53}").0.as_ref(), yu_gothic);
    // Unknown Latin typeface per format: Word -> Cambria, Excel -> Arial, PowerPoint -> Calibri
    assert_eq!(docx.family("Zzqx Missing Latin").0.as_ref(), "Cambria");
    assert_eq!(xlsx.family("Zzqx Missing Latin").0.as_ref(), "Arial");
    assert_eq!(pptx.family("Zzqx Missing Latin").0.as_ref(), "Calibri");
}

/// A Word document's fonts on Japanese Windows (`windows.tsv`, listed in Japanese, with the bundled Noto Sans JP), with the font table `table`.
fn word_on_japanese_windows(table: BTreeMap<String, ibis_doc_model::FontTableEntry>) -> (System, super::Fonts) {
    let mut faces: Vec<Face> = WINDOWS.lines().map(Face::read).collect();
    faces.push(Face::made_up("Noto Sans JP", "Noto Sans JP"));
    let s = System::new(&faces, Lists::In(JAPANESE));
    let fonts = super::Fonts {
        installed: s.installed.clone(),
        embedded_index: s.index.clone(),
        east_asian_fallback: s.first(&EAST_ASIAN_FALLBACKS).map(Into::into),
        substitutions: Default::default(),
        calibri_for_missing: false,
        docx_font_table: Some(table),
        traits: BTreeMap::new(),
    };
    (s, fonts)
}

/// The typefaces the text of typeface `name` is drawn with: (East Asian, Latin). The Latin one is the font's family; the East Asian one is the first of the
/// fonts a character the family lacks is taken from, where there is one, else the family.
fn drawn_with(fonts: &super::Fonts, name: &str) -> (String, String) {
    let font = fonts.font(&ibis_doc_model::TextStyle { font: Some(name.into()), ..Default::default() });
    let latin = font.family.to_string();
    let east_asian = font.fallbacks.as_ref().and_then(|f| f.fallback_list().first().cloned()).unwrap_or_else(|| latin.clone());
    (east_asian, latin)
}

const MEASURED_MISSING: [&str; 7] = ["Hiragino Sans", "Hiragino Sans W3", "Hiragino Mincho ProN", "YuGothic", "YuMincho", "Foo Gothic X", "Foo Mincho X"];

/// T14 (K0275 §7): a typeface a Word document names that Japanese Windows lacks is drawn as Word draws it, by what the font table says of it, whatever words its
/// name has: every row of Word's measured table × the 7 names. (ibisOffice resolves a typeface by its name for whichever slot names it, so the three ways of
/// naming it, East Asian and Latin, East Asian only, Latin only, are one case here.)
#[test]
fn k0275_t14_a_typeface_word_lacks_is_drawn_as_word_draws_it() {
    use ibis_doc_model::FontTableEntry;
    let entry = |f: &dyn Fn(&mut FontTableEntry)| {
        let mut e = FontTableEntry::default();
        f(&mut e);
        Some(e)
    };
    let gothic_panose = "020B0400000000000000";
    let mincho_panose = "02020400000000000000";
    // (the row, the entry of each name, East Asian, Latin)
    let rows: Vec<(&str, Option<FontTableEntry>, &str, &str)> = vec![
        ("no entry", None, "MS Mincho", "Cambria"),
        ("altName Meiryo", entry(&|e| e.alt_names = vec!["Meiryo".into()]), "Meiryo", "Meiryo"),
        ("charset 80", entry(&|e| e.charset = Some(0x80)), "Yu Gothic", "Yu Gothic"),
        ("charset 80, swiss", entry(&|e| { e.charset = Some(0x80); e.family = "swiss".into(); }), "Yu Gothic", "Yu Gothic"),
        ("charset 80, roman", entry(&|e| { e.charset = Some(0x80); e.family = "roman".into(); }), "Yu Gothic", "Yu Gothic"),
        ("charset 80, modern fixed", entry(&|e| { e.charset = Some(0x80); e.family = "modern".into(); e.pitch = "fixed".into(); }), "Yu Gothic", "Yu Gothic"),
        ("charset 80, gothic panose, swiss", entry(&|e| { e.charset = Some(0x80); e.family = "swiss".into(); e.panose = gothic_panose.into(); }), "Yu Gothic", "Yu Gothic"),
        ("charset 80, mincho panose, roman", entry(&|e| { e.charset = Some(0x80); e.family = "roman".into(); e.panose = mincho_panose.into(); }), "Yu Gothic", "Yu Gothic"),
        ("panose 020B04 only", entry(&|e| e.panose = gothic_panose.into()), "MS Mincho", "Calibri"),
        ("panose 020B04, charset 00, swiss", entry(&|e| { e.panose = gothic_panose.into(); e.charset = Some(0); e.family = "swiss".into(); }), "MS Mincho", "Calibri"),
    ];
    let mut wrong = Vec::new();
    for (row, e, want_east_asian, want_latin) in &rows {
        let table: BTreeMap<String, FontTableEntry> = e.iter().flat_map(|e| MEASURED_MISSING.iter().map(move |n| (n.to_string(), e.clone()))).collect();
        let (s, fonts) = word_on_japanese_windows(table);
        for name in MEASURED_MISSING {
            let (east_asian, latin) = drawn_with(&fonts, name);
            if !s.has(want_east_asian).contains(&east_asian) || !s.has(want_latin).contains(&latin) {
                wrong.push(format!("{row}, {name}: {east_asian} and {latin}, not {want_east_asian} and {want_latin}"));
            }
        }
    }
    check(wrong);
}

/// T15 (K0275 §7): a typeface whose name has Japanese letters and that the font table does not list is drawn with Yu Gothic, its East Asian and Latin text.
#[test]
fn k0275_t15_a_japanese_name_word_lacks_is_yu_gothic() {
    let (s, fonts) = word_on_japanese_windows(BTreeMap::new());
    let mut wrong = Vec::new();
    for name in ["\u{30d2}\u{30e9}\u{30ae}\u{30ce}\u{89d2}\u{30b4}\u{30b7}\u{30c3}\u{30af}", "\u{30d2}\u{30e9}\u{30ae}\u{30ce}\u{89d2}\u{30b4} ProN", "\u{30d2}\u{30e9}\u{30ae}\u{30ce}\u{660e}\u{671d} ProN"] {
        let (east_asian, latin) = drawn_with(&fonts, name);
        if !s.has("Yu Gothic").contains(&east_asian) || !s.has("Yu Gothic").contains(&latin) {
            wrong.push(format!("{name}: {east_asian} and {latin}"));
        }
    }
    check(wrong);
}

/// T16 (K0275 §7): a typeface the PC has is drawn with itself, whatever `altName` and `charset` its entry says.
#[test]
fn k0275_t16_an_installed_typeface_is_itself() {
    use ibis_doc_model::FontTableEntry;
    let names = ["\u{6e38}\u{30b4}\u{30b7}\u{30c3}\u{30af}", "Yu Gothic", "\u{6e38}\u{660e}\u{671d}", "\u{30e1}\u{30a4}\u{30ea}\u{30aa}", "\u{ff2d}\u{ff33} \u{660e}\u{671d}"];
    let entries = [
        FontTableEntry { alt_names: vec!["Arial".into()], ..Default::default() },
        FontTableEntry { charset: Some(0), family: "roman".into(), ..Default::default() },
        FontTableEntry { charset: Some(0x80), family: "swiss".into(), ..Default::default() },
    ];
    let mut wrong = Vec::new();
    for e in &entries {
        let (s, fonts) = word_on_japanese_windows(names.iter().map(|n| (n.to_string(), e.clone())).collect());
        for name in names {
            let (east_asian, latin) = drawn_with(&fonts, name);
            if !s.has(name).contains(&east_asian) || !s.has(name).contains(&latin) {
                wrong.push(format!("{e:?}, {name}: {east_asian} and {latin}"));
            }
        }
    }
    check(wrong);
}

/// T17 (K0275 §7, `tasks/doc/requests/2026-12-16-K0275-line-height.md` 2.3): Word reads no weight from the name of a typeface it lacks: "Hiragino Sans W3" (and
/// "Hiragino Sans W6") are drawn at the regular weight, YuGothic-Regular and Calibri in Word's PDF (charset 0x80: Yu Gothic for both; a swiss entry: Calibri and ＭＳ 明朝).
#[test]
fn k0275_t17_no_weight_from_the_name_of_a_typeface_word_lacks() {
    use ibis_doc_model::FontTableEntry;
    let entries = [
        None,
        Some(FontTableEntry { charset: Some(0x80), family: "swiss".into(), ..Default::default() }),
        Some(FontTableEntry { charset: Some(0), family: "swiss".into(), ..Default::default() }),
    ];
    let mut wrong = Vec::new();
    for e in &entries {
        for name in ["Hiragino Sans W3", "Hiragino Sans W6"] {
            let table = e.iter().map(|e| (name.to_string(), e.clone())).collect();
            let (_, fonts) = word_on_japanese_windows(table);
            let font = fonts.font(&ibis_doc_model::TextStyle { font: Some(name.into()), ..Default::default() });
            if font.weight != gpui_kit::FontWeight::NORMAL {
                wrong.push(format!("{e:?}, {name}: {} at {:?}", font.family, font.weight));
            }
        }
    }
    check(wrong);
}

/// T18 (K0275 §7, the line-height request 2.1): the typeface whose line and advances a character of a typeface Word lacks has, the one Word draws it with, whatever this
/// PC has: no entry, ＭＳ 明朝 for East Asian and Cambria for Latin text; charset 0x80, 游ゴシック for both; a typeface Word has, none (its own).
#[test]
fn k0275_t18_the_typeface_of_the_room_is_the_one_word_draws() {
    use ibis_doc_model::FontTableEntry;
    let names = ["Hiragino Sans", "Hiragino Sans W3", "Hiragino Mincho ProN", "YuGothic", "YuMincho"];
    let mincho = "\u{ff2d}\u{ff33} \u{660e}\u{671d}";
    let yu = "\u{6e38}\u{30b4}\u{30b7}\u{30c3}\u{30af}";
    let mut wrong = Vec::new();
    for (entry, east, latin) in [(None, mincho, "Cambria"), (Some(FontTableEntry { charset: Some(0x80), ..Default::default() }), yu, yu), (Some(FontTableEntry { charset: Some(0), family: "swiss".into(), ..Default::default() }), mincho, "Calibri")] {
        for name in names {
            let table = entry.iter().map(|e| (name.to_string(), e.clone())).collect();
            let (_, fonts) = word_on_japanese_windows(table);
            let got = (fonts.word_drawn_typeface(name, true), fonts.word_drawn_typeface(name, false));
            if got != (Some(east), Some(latin)) {
                wrong.push(format!("{entry:?}, {name}: {got:?}"));
            }
        }
    }
    let (_, fonts) = word_on_japanese_windows(BTreeMap::new());
    for name in [yu, "Yu Gothic", mincho, "Calibri", "Noto Sans JP"] {
        if let Some(other) = fonts.word_drawn_typeface(name, true) {
            wrong.push(format!("{name}, a typeface Word has: {other}"));
        }
    }
    check(wrong);
}
