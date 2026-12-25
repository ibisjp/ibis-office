// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub #491 (`tasks/doc/test-design/issue-491.md`): the theme fonts' East Asian typeface follows the language (Chinese text in a Chinese font after
//! a preset of Design / Page Layout → Theme Fonts is chosen, as Office picks the theme's font for the script: `<a:font script="Hans">`), and
//! Theme Fonts → Customize Fonts… opens the fonts (heading and body), not the colours. The answers are the per-script fonts of Office's own theme font
//! files (`Document Themes 16\Theme Fonts\*.xml` and Word's Office theme, read 2026-12-22 on a Windows PC; `test/fixtures/issue491/office-theme-fonts.tsv`).
//! T05 to T09 (the comment of 2026-12-22): which face of the theme a file's East Asian text is drawn in, against Word, Excel and PowerPoint's PDFs of
//! the files of `test/fixtures/issue491/` (`office-faces.windows.tsv`), the defaults that name a Japanese face, and Theme Fonts on the slides.

use super::Scenario;
use crate::shell::chrome::{MenuEntry, ToolItem};
use crate::shell::i18n::{Language, language, show};
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue491_t04_japanese_keeps_its_theme_fonts", t04_japanese_kept),
        ("shell::issue491_t09_japanese_files_keep_their_faces", t09_japanese_files),
        ("shell::issue491_t03_customize_fonts_opens_the_fonts_not_the_colours", t03_customize_opens_fonts),
        ("shell::issue491_t06_a_workbook_in_the_ui_language_s_theme_face", t06_workbook_ui_language),
        ("shell::issue491_t07_no_japanese_face_by_default_in_chinese", t07_defaults),
        ("shell::issue491_t01_presets_put_chinese_text_in_office_s_chinese_font", t01_presets_chinese),
        ("shell::issue491_t02_presets_follow_traditional_chinese_and_korean", t02_other_languages),
        ("shell::issue491_t08_slides_have_theme_fonts_and_customize_fonts", t08_slides_theme_fonts),
        ("shell::issue491_t05_the_theme_face_of_the_language_as_word_and_powerpoint", t05_files_as_office),
        // T05b: a Chinese document's missing SimHei or MingLiU stands in with a face of its script (`chinese_stand_ins`), not MS Mincho.
        ("shell::issue491_t05b_a_missing_face_stands_in_with_one_of_its_language", t05b_a_missing_face_stands_in_with_one_of_its_language),
    ]
}

struct LangGuard(Language);
impl LangGuard {
    fn set(lang: Language) -> Self {
        let prev = language();
        show(lang);
        Self(prev)
    }
}
impl Drop for LangGuard {
    fn drop(&mut self) {
        show(self.0);
    }
}

fn new_file_in(lang: Language, kind: Kind) -> Scenario {
    let mut s = Scenario::start_view();
    show(lang);
    s.update(|e, w, cx| e.new_file(kind, w, cx));
    s.settle();
    s
}

/// Office's names in the files and the English names ibisOffice may write for the same faces: either is the face.
const SAME_FACE: [(&str, &str); 12] = [
    ("等线", "DengXian"),
    ("等线 Light", "DengXian Light"),
    ("黑体", "SimHei"),
    ("宋体", "SimSun"),
    ("新細明體", "PMingLiU"),
    ("微軟正黑體", "Microsoft JhengHei"),
    ("맑은 고딕", "Malgun Gothic"),
    ("굴림", "Gulim"),
    ("바탕", "Batang"),
    ("돋움", "Dotum"),
    ("游ゴシック", "Yu Gothic"),
    ("游ゴシック Light", "Yu Gothic Light"),
];

fn same_face(a: &str, b: &str) -> bool {
    a == b || SAME_FACE.iter().any(|(x, y)| (a == *x && b == *y) || (a == *y && b == *x))
}

/// Office's table: preset, script (Hans, Hant, Hang, Jpan), major, minor.
fn office() -> Vec<(String, String, String, String)> {
    let path = crate::shell::scenario::repo_root().join("test/fixtures/issue491/office-theme-fonts.tsv");
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("preset\t"))
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f[0].into(), f[1].into(), f[2].into(), f[3].into())
        })
        .collect()
}

/// The theme part of a saved file, and the face its major and minor fonts give the script `script`: the `<a:font script=…>` of that script, or the
/// `<a:ea>` when there is none or it is empty (as Office reads it: ECMA-376 §20.1.4.1.16).
fn faces_for(saved: &[u8], script: &str) -> (String, String) {
    let package = ibis_ooxml::Package::open(saved.to_vec()).expect("a package");
    let name = package.names().find(|n| n.contains("theme/theme") && n.ends_with(".xml")).expect("a theme part").to_string();
    let xml = String::from_utf8(package.read(&name).unwrap().to_vec()).unwrap();
    let face = |part: &str| {
        let open = xml.find(&format!("<a:{part}>")).expect("the font of the part");
        let close = xml[open..].find(&format!("</a:{part}>")).unwrap() + open;
        let block = &xml[open..close];
        let attr = |tag: &str| {
            block.find(tag).and_then(|i| {
                let rest = &block[i..];
                let t = rest.find("typeface=\"")? + "typeface=\"".len();
                Some(rest[t..t + rest[t..].find('"')?].to_string())
            })
        };
        attr(&format!("<a:font script=\"{script}\"")).filter(|f| !f.is_empty()).or_else(|| attr("<a:ea ").filter(|f| !f.is_empty())).unwrap_or_default()
    };
    (face("majorFont"), face("minorFont"))
}

/// The handler of the menu item `id` among the toolbar's menus and the bar's.
fn item(s: &mut Scenario, id: &'static str) -> crate::shell::chrome::Handler {
    s.with(move |e, _| {
        fn find(entries: &[MenuEntry], id: &str) -> Option<crate::shell::chrome::Handler> {
            entries.iter().find_map(|m| match m {
                MenuEntry::Item(i) if i.id == id => i.handler.clone(),
                MenuEntry::Submenu(sub) => find(&sub.items, id),
                _ => None,
            })
        }
        let bar = e.menu_bar_all();
        bar.statics
            .menus
            .iter()
            .find_map(|(_, entries)| find(entries, id))
            .or_else(|| bar.contexts.iter().find_map(|(_, entries)| find(entries, id)))
            .or_else(|| {
                e.toolbar_items().into_iter().find_map(|t| match t {
                    ToolItem::Button(b) => find(&b.menu.unwrap_or_default(), id),
                    _ => None,
                })
            })
    })
    .unwrap_or_else(|| panic!("no menu item {id}"))
}

fn run(s: &mut Scenario, h: crate::shell::chrome::Handler) {
    s.update(move |e, w, cx| h(e, w, cx));
    s.settle();
}

/// The presets of a screen and the id of each one's item.
fn presets(kind: Kind) -> Vec<(&'static str, String)> {
    let ids = ["office", "calibri", "arial", "times", "century-gothic", "meiryo"];
    match kind {
        Kind::Document => ids.iter().map(|p| (*p, format!("docx.design.theme-fonts.{p}"))).collect(),
        _ => ids.iter().map(|p| (*p, format!("xlsx.theme-fonts.{p}"))).collect(),
    }
}

/// Each preset of the document and the workbook, chosen in a new file under `lang`: the saved theme gives `script` the face Office's file of that
/// preset gives it (presets Office has no file for are in the table by the design's decision D1).
fn presets_in(lang: Language, script: &str, tag: &str) -> Vec<String> {
    let table = office();
    let _guard = LangGuard::set(lang);
    let mut wrong = Vec::new();
    for (kind, ext) in [(Kind::Document, "docx"), (Kind::Workbook, "xlsx")] {
        for (preset, id) in presets(kind) {
            let Some((_, _, major, minor)) = table.iter().find(|(p, sc, _, _)| p == preset && sc == script) else { continue };
            let mut s = new_file_in(lang, kind);
            let id: &'static str = Box::leak(id.into_boxed_str());
            let h = item(&mut s, id);
            run(&mut s, h);
            let saved = s.save_as(&format!("issue491-{tag}-{preset}.{ext}"));
            let (got_major, got_minor) = faces_for(&std::fs::read(&saved).unwrap(), script);
            if !same_face(&got_major, major) || !same_face(&got_minor, minor) {
                wrong.push(format!("{ext} {preset} ({script}): ({got_major}, {got_minor}), Office ({major}, {minor})"));
            }
        }
    }
    wrong
}

/// T01 (R1): Simplified Chinese, the 6 presets x the document and the workbook.
fn t01_presets_chinese() {
    let wrong = presets_in(Language::SimplifiedChinese, "Hans", "hans");
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T02 (R2): Traditional Chinese and Korean, the same.
fn t02_other_languages() {
    let mut wrong = presets_in(Language::TraditionalChinese, "Hant", "hant");
    wrong.extend(presets_in(Language::Korean, "Hang", "hang"));
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T03 (R3): the workbook's Theme Fonts → Customize Fonts… opens a panel of its own (not the one of Theme Colors), and the document has the same
/// item in its Theme Fonts (Word's Design → Fonts → Customize Fonts…).
fn t03_customize_opens_fonts() {
    let _guard = LangGuard::set(Language::SimplifiedChinese);
    let mut s = new_file_in(Language::SimplifiedChinese, Kind::Workbook);
    // (The two items are registered commands of the bar's menus: run as the menu runs them.)
    s.menu("xlsx.theme-colors");
    s.settle();
    let colours_title = crate::shell::chrome::LAST_SIDEBAR_TITLE.with(|t| t.borrow().clone());
    s.key("escape");
    s.settle();
    s.menu("xlsx.theme-fonts.customize");
    s.settle();
    let fonts_title = crate::shell::chrome::LAST_SIDEBAR_TITLE.with(|t| t.borrow().clone());
    assert!(!fonts_title.is_empty() && fonts_title != colours_title, "Customize Fonts opened {fonts_title:?}, Theme Colors {colours_title:?}");
    let shot = s.screenshot("issue491-customize-fonts");
    eprintln!("issue491 T03: {}", shot.display());
    drop(s);
    let mut d = new_file_in(Language::SimplifiedChinese, Kind::Document);
    let has = d.with(|e, _| {
        let bar = e.menu_bar_all();
        fn any(entries: &[MenuEntry]) -> bool {
            entries.iter().any(|m| match m {
                MenuEntry::Item(i) => i.id.starts_with("docx.design.theme-fonts.custom"),
                MenuEntry::Submenu(sub) => any(&sub.items),
                _ => false,
            })
        }
        bar.statics.menus.iter().any(|(_, entries)| any(entries))
            || e.toolbar_items().into_iter().any(|t| matches!(t, ToolItem::Button(b) if any(b.menu.as_deref().unwrap_or_default())))
    });
    assert!(has, "the document's Theme Fonts has Customize Fonts…");
}

/// T04 (R4, a guard): in Japanese, the presets give the Japanese faces they give now (`DOCX_THEME_FONTS_PRESETS`, `THEME_FONTS_PRESETS`).
fn t04_japanese_kept() {
    let _guard = LangGuard::set(Language::Japanese);
    let mut s = new_file_in(Language::Japanese, Kind::Workbook);
    let h = item(&mut s, "xlsx.theme-fonts.arial");
    run(&mut s, h);
    let saved = s.save_as("issue491-ja-arial.xlsx");
    let (major, minor) = faces_for(&std::fs::read(&saved).unwrap(), "Jpan");
    assert!(same_face(&major, "MS Gothic") || major == "ＭＳ ゴシック", "major {major}");
    assert!(same_face(&minor, "MS PGothic") || minor == "ＭＳ Ｐゴシック", "minor {minor}");
}

/// The fixtures of the reading (T05, T06, T09): `scripts/corpus/issue491_fixtures.py`.
const FIXTURES: &str = "test/fixtures/issue491";
/// The faces of the fixtures' themes and the faces Office put in for a language the theme has none for (`office-faces.windows.tsv`); the Latin faces
/// (Calibri, Cambria) are not counted.
const EAST_ASIAN: [&str; 14] =
    ["microsoftyahei", "simsun", "simhei", "microsoftjhenghei", "mingliu", "pmingliu", "malgungothic", "batang", "dotum", "yugothic", "msmincho", "msgothic", "meiryo", "dengxian"];

/// A font's name as the PDFs write it, compared without spaces, hyphens, case and a trailing "Regular" (`MicrosoftJhengHeiRegular`, `YuGothic-Regular`, `Yu Gothic`).
fn face_key(name: &str) -> String {
    let k: String = name.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    k.strip_suffix("regular").map(str::to_string).unwrap_or(k)
}

/// The East Asian faces of `names` (see EAST_ASIAN), sorted.
fn east_asian(names: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut v: Vec<String> = names.into_iter().map(|n| face_key(&n)).filter(|k| EAST_ASIAN.contains(&k.as_str())).collect();
    v.sort();
    v.dedup();
    v
}

/// Office's faces of each fixture (Word, Excel, PowerPoint in Japanese on Windows).
fn office_faces() -> Vec<(String, Vec<String>)> {
    let path = crate::shell::scenario::repo_root().join(FIXTURES).join("office-faces.windows.tsv");
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("file\t"))
        .map(|l| {
            let (file, faces) = l.split_once('\t').unwrap();
            (file.to_string(), east_asian(faces.split(' ').map(str::to_string)))
        })
        .collect()
}

/// The names of the fonts of ibisOffice's PDF of `file` (the subset tag taken off), exported as `--export pdf` does.
fn pdf_fonts(file: &str) -> Vec<String> {
    let root = crate::shell::scenario::repo_root();
    let bytes = std::fs::read(root.join(file)).expect("the file");
    let name = std::path::Path::new(file).file_stem().and_then(|n| n.to_str()).expect("a name").to_string();
    let dir = root.join("target/scenario-input/issue491-pdf");
    std::fs::create_dir_all(&dir).expect("the folder");
    let args = crate::parse_args_from(vec!["--export".into(), "pdf".into(), file.into()]).expect("arguments");
    let options = crate::export_options(&args, crate::export::Format::Pdf, dir.clone(), name.clone(), Some(file.into()), &bytes).expect("options");
    let presentation = ibis_formats::read(&bytes).expect("a file");
    std::thread::Builder::new().stack_size(32 << 20).spawn(move || crate::export::export(presentation, &options)).expect("a thread").join().expect("the export").expect("a PDF");
    let written = std::fs::read(dir.join(format!("{name}.pdf"))).expect("the PDF");
    String::from_utf8_lossy(&written)
        .split("/BaseFont")
        .skip(1)
        .filter_map(|rest| rest.trim_start().strip_prefix('/')?.split(|c: char| c.is_whitespace() || "/<>[]()".contains(c)).next().map(|n| n.split_once('+').map_or(n, |(_, n)| n).to_string()))
        .collect()
}

/// The faces are Windows' (Microsoft YaHei, SimSun, Microsoft JhengHei, Malgun Gothic, Yu Gothic, MS Mincho, Meiryo): elsewhere another face stands in and
/// the PDF cannot say which one the theme gave. The test says so and passes there (T10 is the Mac's and the web's).
fn faces_installed() -> bool {
    let ok = cfg!(windows);
    if !ok {
        eprintln!("issue491: the faces of the fixtures are Windows' (T10 checks the other systems by hand)");
    }
    ok
}

/// The files whose Japanese text ibisOffice draws as Office does before the fix (T09, a guard): the workbooks, and the documents and presentations in
/// Japanese (or no language) whose theme has an empty `<a:ea>` (forms "empty" and "jpan"). With a non-empty `<a:ea>` ibisOffice takes it before Jpan, Office
/// takes Jpan (T05).
fn japanese_guard(file: &str) -> bool {
    file.starts_with("xlsx-")
        || (["docx-ja-JP-", "docx-none-", "pptx-ja-JP-"].iter().any(|p| file.starts_with(p)) && (file.ends_with("-empty") || file.ends_with("-jpan")))
}

/// The fixtures `which` keeps whose ibisOffice PDF has other East Asian faces than Office's.
fn files_unlike_office(which: impl Fn(&str) -> bool, language: Language) -> Vec<String> {
    let _guard = LangGuard::set(language);
    let mut wrong = Vec::new();
    for (file, want) in office_faces().into_iter().filter(|(f, _)| which(f)) {
        let ext = &file[..4];
        let got = east_asian(pdf_fonts(&format!("{FIXTURES}/{file}.{ext}")));
        if got != want {
            wrong.push(format!("{file}: {got:?}, Office {want:?}"));
        }
    }
    wrong
}

/// The faces installed on this PC for every user or for this one (the names of `HKLM` and `HKCU`'s `...\Windows NT\CurrentVersion\Fonts`, as face_key gives
/// them). Office's cloud fonts (`%LOCALAPPDATA%\Microsoft\FontCache\4\CloudFonts`: Word downloads Batang, Dotum, SimHei, MingLiU and PMingLiU there when a
/// document asks for them) are not installed faces: no other program draws with them.
fn installed_faces() -> Vec<String> {
    let mut faces = Vec::new();
    for hive in ["HKLM", "HKCU"] {
        let Ok(out) = std::process::Command::new("reg").args(["query", &format!("{hive}\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Fonts")]).output() else { continue };
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let Some((name, _)) = line.trim().split_once("    REG_") else { continue };
            let name = name.split(" (").next().unwrap_or(name);
            faces.extend(name.split(" & ").map(face_key));
        }
    }
    faces
}

/// The East Asian faces ibisOffice's document of `file` asks for (`east_asian_font` of the runs and styles read), sorted.
fn model_faces(file: &str) -> Vec<String> {
    let bytes = std::fs::read(crate::shell::scenario::repo_root().join(file)).expect("the file");
    let text = format!("{:?}", ibis_formats::read(&bytes).expect("a file"));
    east_asian(text.split("east_asian_font: Some(\"").skip(1).filter_map(|rest| rest.split('"').next().map(str::to_string)))
}

/// The documents and presentations of T05 (all but the workbooks and T09's), with Office's faces.
fn t05_files() -> Vec<(String, Vec<String>)> {
    office_faces().into_iter().filter(|(f, _)| !f.starts_with("xlsx-") && !japanese_guard(f)).collect()
}

/// T05 (R5): documents and presentations (all but T09's). Word takes the face of the script of the document's language (`w:themeFontLang w:eastAsia` in settings.xml, not the
/// run's `w:lang`), PowerPoint the one of the run's `lang`; the `<a:font script>` of that script, else a non-empty `<a:ea>`, else the application's own face
/// for the language (Word: SimSun/SimHei, PMingLiU/MingLiU, Batang/Dotum; PowerPoint: MS Mincho/MS Gothic). Office's PDFs of the 36 files are the answers.
/// The faces of ibisOffice's PDF are compared with Office's; where Office's answer has a face this PC has not installed (Word's application faces of Korean and
/// Chinese, in Office's cloud fonts only: no PDF of this PC can name them), the faces ibisOffice's document asks for are compared instead (what stands in
/// for the missing face is T05b's).
fn t05_files_as_office() {
    if !faces_installed() {
        return;
    }
    let installed = installed_faces();
    assert!(installed.iter().any(|f| f == "malgungothic"), "the installed faces: {installed:?}");
    let _guard = LangGuard::set(Language::Japanese);
    let mut wrong = Vec::new();
    let mut by_model = Vec::new();
    for (file, want) in t05_files() {
        let path = format!("{FIXTURES}/{file}.{}", &file[..4]);
        if want.iter().all(|f| installed.contains(f)) {
            let got = east_asian(pdf_fonts(&path));
            if got != want {
                wrong.push(format!("{file}: PDF {got:?}, Office {want:?}"));
            }
        } else {
            by_model.push(file.clone());
            let asked = model_faces(&path);
            if asked != want {
                wrong.push(format!("{file}: asks for {asked:?}, Office {want:?} (not all installed here)"));
            }
        }
    }
    eprintln!("issue491 T05: checked by the faces asked for (Office's answer not installed): {by_model:?}");
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T05b (R5, R7): where a face Office's answer has is not installed (T05's files checked by the faces asked for), the face the PDF puts in its place is one of
/// the document's language, not a Japanese one (the issue: Chinese text drawn in a Japanese face). Before: zh-CN and zh-TW put in MS Mincho (2026-12-23); after `chinese_stand_ins`, faces of their scripts.
fn t05b_a_missing_face_stands_in_with_one_of_its_language() {
    if !faces_installed() {
        return;
    }
    let installed = installed_faces();
    let japanese = ["yugothic", "msmincho", "msgothic", "meiryo"];
    let _guard = LangGuard::set(Language::Japanese);
    let mut wrong = Vec::new();
    for (file, want) in t05_files().into_iter().filter(|(_, want)| !want.iter().all(|f| installed.contains(f))) {
        let got = east_asian(pdf_fonts(&format!("{FIXTURES}/{file}.{}", &file[..4])));
        let foreign: Vec<&String> = got.iter().filter(|f| !want.contains(f) && japanese.contains(&f.as_str())).collect();
        if !foreign.is_empty() {
            wrong.push(format!("{file}: the PDF puts in {foreign:?} for {want:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T06 (R6): a workbook has no language of its text: Excel takes the face of the script of its own language (Japanese Excel: Jpan, whatever `<a:ea>` says,
/// `xlsx-*` of office-faces.windows.tsv). ibisOffice takes the UI's language: Simplified Chinese gives the Hans faces (Microsoft YaHei, SimSun), Traditional
/// Chinese the Hant ones, Korean the Hang ones (the design's D3: Excel in those languages was not measured, its language is not changed on this PC).
fn t06_workbook_ui_language() {
    if !faces_installed() {
        return;
    }
    let mut wrong = Vec::new();
    for (language, want) in [
        (Language::SimplifiedChinese, vec!["microsoftyahei", "simsun"]),
        (Language::TraditionalChinese, vec!["microsoftjhenghei"]),
        (Language::Korean, vec!["malgungothic"]),
    ] {
        let _guard = LangGuard::set(language);
        for file in ["xlsx-empty", "xlsx-ea"] {
            let got = east_asian(pdf_fonts(&format!("{FIXTURES}/{file}.xlsx")));
            if got != want {
                wrong.push(format!("{language:?} {file}: {got:?}, wanted {want:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T09 (R4, a guard): in Japanese the workbooks are drawn in the Jpan faces as Japanese Excel draws them, and the documents and presentations whose language
/// is Japanese (or not given) and whose `<a:ea>` is empty as Word and PowerPoint draw them (japanese_guard).
fn t09_japanese_files() {
    if !faces_installed() {
        return;
    }
    let mut wrong = files_unlike_office(|f| japanese_guard(f), Language::Japanese);
    wrong.sort();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T07 (R7): in Simplified Chinese no default names a Japanese face: the CSV's display font's "default" (settings → spreadsheet), and the East Asian face
/// of a new document, workbook and presentation (their saved theme's `<a:ea>` or Hans font, and the document's `w:eastAsia` default).
fn t07_defaults() {
    let japanese = ["Yu Gothic", "游ゴシック", "Yu Mincho", "游明朝", "MS Gothic", "ＭＳ ゴシック", "MS Mincho", "ＭＳ 明朝", "Meiryo", "メイリオ"]; // i18n-ok（日本語の書体の名前）
    let _guard = LangGuard::set(Language::SimplifiedChinese);
    let mut wrong = Vec::new();
    let label = crate::shell::i18n::text("settings.spreadsheet.csv-font-default").to_string();
    if japanese.iter().any(|j| label.contains(j)) {
        wrong.push(format!("the CSV's default font: {label}"));
    }
    for (kind, ext) in [(Kind::Document, "docx"), (Kind::Workbook, "xlsx"), (Kind::Presentation, "pptx")] {
        let mut s = new_file_in(Language::SimplifiedChinese, kind);
        let saved = std::fs::read(s.save_as(&format!("issue491-default.{ext}"))).unwrap();
        drop(s);
        let (major, minor) = faces_for(&saved, "Hans");
        for face in [major, minor] {
            if face.is_empty() || japanese.contains(&face.as_str()) {
                wrong.push(format!("{ext}: the theme gives Hans {face:?}"));
            }
        }
        if ext == "docx" {
            let package = ibis_ooxml::Package::open(saved.clone()).unwrap();
            let styles = String::from_utf8(package.read("word/styles.xml").unwrap()).unwrap();
            if let Some(i) = styles.find("w:eastAsia=\"") {
                let rest = &styles[i + "w:eastAsia=\"".len()..];
                let face = &rest[..rest.find('"').unwrap()];
                if japanese.contains(&face) {
                    wrong.push(format!("docx: the default w:eastAsia {face}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T08 (R8): the presentation has Theme Fonts as the document and the workbook (PowerPoint's Design → Variants → Fonts): the presets and Customize Fonts…,
/// and a preset chosen in Simplified Chinese gives Hans the face Office's file of the preset gives it (office-theme-fonts.tsv, as T01).
fn t08_slides_theme_fonts() {
    let _guard = LangGuard::set(Language::SimplifiedChinese);
    let mut s = new_file_in(Language::SimplifiedChinese, Kind::Presentation);
    let ids: Vec<String> = s.with(|e, _| {
        fn collect(entries: &[MenuEntry], out: &mut Vec<String>) {
            for m in entries {
                match m {
                    MenuEntry::Item(i) if i.id.contains("theme-fonts") => out.push(i.id.to_string()),
                    MenuEntry::Submenu(sub) => collect(&sub.items, out),
                    _ => {}
                }
            }
        }
        let mut out = Vec::new();
        let bar = e.menu_bar_all();
        for (_, entries) in bar.statics.menus.iter() {
            collect(entries, &mut out);
        }
        for t in e.toolbar_items() {
            if let ToolItem::Button(b) = t {
                collect(&b.menu.unwrap_or_default(), &mut out);
            }
        }
        out.sort();
        out.dedup();
        out
    });
    let presets: Vec<&String> = ids.iter().filter(|i| !i.contains("custom")).collect();
    assert!(presets.len() >= 6 && ids.iter().any(|i| i.contains("custom")), "the slides' Theme Fonts: {ids:?}");
    let table = office();
    let mut wrong = Vec::new();
    for id in presets {
        let Some(preset) = ["office", "calibri", "arial", "times", "century-gothic", "meiryo"].into_iter().find(|p| id.ends_with(p)) else { continue };
        let Some((_, _, major, minor)) = table.iter().find(|(p, sc, _, _)| p == preset && sc == "Hans") else { continue };
        let id: &'static str = Box::leak(id.clone().into_boxed_str());
        let h = item(&mut s, id);
        run(&mut s, h);
        let saved = s.save_as(&format!("issue491-pptx-{preset}.pptx"));
        let (got_major, got_minor) = faces_for(&std::fs::read(&saved).unwrap(), "Hans");
        if !same_face(&got_major, major) || !same_face(&got_minor, minor) {
            wrong.push(format!("pptx {preset}: ({got_major}, {got_minor}), Office ({major}, {minor})"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
