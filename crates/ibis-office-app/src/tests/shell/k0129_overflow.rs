// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0129 T37-T41 (`tasks/doc/test-design/K0129-ui-languages.md`): the UI's words in a long language do not overflow their boxes. Every one of the 19 languages on every one of the
//! three editing screens, and on the start view, is drawn and what each window painted is read back (`ui_text_probe`: each line of text with the clip it was painted in); a line
//! reaching past its clip is `cut`, one wholly outside it `hidden`, two crossing lines `overlap`. The findings are written as a table (language, screen, state, kind, text, px)
//! to `target/k0129-overflow/<scenario>.tsv`, and the scenario fails while there is a `cut` or an `overlap`.
//!
//! * T37: the start view, the three editing screens, and 設定 (every page), in a window of 1280 x 800 and in the smallest window.
//! * T38: every dialog, panel and window that an item of the menu bar (and its context menus and the Draw menu) opens, in a new empty document of each screen.
//! * T39: every menu of the menu bar, opened.
//! * T41: a narrow window (719 px) on a touch device: the bars at the bottom, scrolling.
//!
//! Run by hand (`IBIS_K0129_LANGS=de,ru` narrows to some languages; all 19 take hours): `--ignored shell::k0129_t37`.
use std::fmt::Write as _;
use gpui_kit::{Bounds, SharedString, point, px};
use ibis_doc_model::{Command, SheetCommand};

use crate::shell::i18n::{Language, LanguageSetting};
use crate::shell::scenario::Scenario;
use ibis_formats::Kind;

use super::issue447_448_452_menus::is_false_ellipsis;
use super::k0129_languages::{end_settings, settings_folder};
use super::menu_every_item_scenarios::{bar_rows, handler_of};

/// T37, T39, T40, T41: no cut and no overlap in any of the 19 languages (a few minutes each; `IBIS_K0129_LANGS` narrows them).
pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0129_t37_no_ui_text_overflows_in_19_languages", t37 as fn()),
        ("shell::k0129_only_the_column_at_the_sheets_edge_may_be_cut", only_the_last_column_heading),
        ("shell::k0129_t39_menus_fit_in_19_languages", t39),
        ("shell::k0129_t39_menus_and_submenus_fit_in_20_languages", t39_all_20_and_submenus),
        ("shell::k0129_t40_infobars_and_questions_fit_in_19_languages", t40),
        ("shell::k0129_t41_narrow_window_long_languages", t41),
    ]
}

/// T38 (every dialog of the bar in 19 languages: it takes hours, run it in the morning slot) and the picture of a page for looking at a finding.
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![("shell::k0129_t38_dialogs_fit_in_19_languages", t38 as fn()), ("shell::k0129_look_at_a_page_of_the_settings", look), ("shell::k0129_ink_beyond_the_advance_of_each_text", ink_beyond_advance)]
}

/// The one cut text the probe lets pass in a sheet's column headings is the letters of the column the sheet's edge cuts (since 100% is 96 px an inch, #431, a 1280 px window ends inside the O): every other cut
/// text there is a finding, and so is any cut text elsewhere.
fn only_the_last_column_heading() {
    use crate::shell::scenario::ui_text_probe::is_last_column_heading as passes;
    let rect = |l: f32, r: f32, t: f32, b: f32| Bounds::from_corners(point(px(l), px(t)), point(px(r), px(b)));
    let strip = rect(40., 1280., 140., 160.);
    for (what, text, x, clip, want) in [
        ("the column at the right edge", "O", (1274., 1285.), rect(1248., 1280., 140., 160.), true),
        ("the column at the left edge (scrolled, or right to left)", "AB", (35., 50.), rect(40., 80., 140., 160.), true),
        ("a column too narrow for its letters", "AAA", (100., 130.), rect(99., 110., 140., 160.), false),
        ("a word at the edge", "Total", (1270., 1300.), rect(1248., 1280., 140., 160.), false),
        ("a word that is not of the headings, at the same edge", "O", (1274., 1285.), rect(1248., 1280., 60., 80.), false),
        ("letters that are not cut by the edge", "OK", (1200., 1230.), rect(1200., 1220., 140., 160.), false),
        ("cut on both sides at the edge", "O", (1240., 1285.), rect(1248., 1280., 140., 160.), false),
    ] {
        assert_eq!(passes(text, x, clip, strip), want, "{what}: {text:?}");
    }
    // The real screen: the last column's letters are cut by the sheet's edge and pass; column C made narrower than its letter is a cut text.
    let mut s = Scenario::new_document(Kind::Workbook);
    s.size(1280., 800.);
    s.settle();
    let words = candidates(Language::English);
    let of = |s: &mut Scenario, kind: &str| s.ui_text_findings_in(&words, false).into_iter().filter(|f| f.kind == kind).map(|f| f.text).collect::<Vec<_>>();
    assert_eq!(of(&mut s, "cut"), Vec::<String>::new());
    assert!(of(&mut s, "scrolled").iter().any(|t| t == "O"), "the letters at the edge are seen, as a view's edge");
    s.update(|e, _, cx| {
        let sheet = e.presentation().slides[0].id;
        e.execute(vec![Command::Sheet(SheetCommand::SetColumnWidthFitted { sheet, first: 2, last: 2, size: 4 * 9525 })], cx);
    });
    s.settle();
    assert_eq!(of(&mut s, "cut"), ["C"], "a heading its own column cuts is a fault still");
}

fn languages() -> Vec<Language> {
    let only: Vec<String> = std::env::var("IBIS_K0129_LANGS").map(|v| v.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()).unwrap_or_default();
    Language::ALL.into_iter().filter(|l| only.is_empty() || only.iter().any(|o| o == l.code())).collect()
}

/// The characters the words of `language` (and the English ones, which it falls back to) are made of: what a glyph is read back as.
pub(super) fn candidates(language: Language) -> String {
    let base = crate::shell::scenario::repo_root().join("crates/ibis-office-base/i18n");
    let mut out = String::new();
    for code in [language.code(), "en"] {
        if let Ok(dir) = std::fs::read_dir(base.join(code)) {
            for f in dir.flatten() {
                out.push_str(&std::fs::read_to_string(f.path()).unwrap_or_default());
            }
        }
    }
    out
}

/// The table of findings of a scenario.
struct Table {
    text: String,
    cut: usize,
    overlap: usize,
    hidden: usize,
    ellipsis: usize,
    /// The probe of the buttons is on while the table is: the probe of the text asks it where the settings window's strip of tabs is (a strip that scrolls sideways clips its tabs at its edges).
    _buttons: crate::shell::scenario::button_probe::Probe,
    per_language: std::collections::BTreeMap<&'static str, (usize, usize)>,
    scans: usize,
}

impl Table {
    fn new() -> Self {
        Self { text: String::from("language\tscreen\tstate\tkind\twindow\tx\ty\tpx\ttext\n"), cut: 0, overlap: 0, hidden: 0, ellipsis: 0, _buttons: crate::shell::scenario::button_probe::Probe::new(), per_language: Default::default(), scans: 0 }
    }

    /// Scans the screen now and adds what it finds.
    fn scan(&mut self, s: &mut Scenario, language: Language, candidates: &str, screen: &str, state: &str) {
        self.scan_in(s, language, candidates, screen, state, false);
    }

    /// As `scan`; `bars_scroll`: the bars scroll sideways (a narrow touch window).
    fn scan_in(&mut self, s: &mut Scenario, language: Language, candidates: &str, screen: &str, state: &str, bars_scroll: bool) {
        self.scans += 1;
        // (What an earlier screen drew is forgotten: the strip is there only where this screen draws it.)
        crate::shell::scenario::button_probe::clear();
        for f in s.ui_text_findings_in(candidates, bars_scroll) {
            let _ = writeln!(self.text, "{}\t{screen}\t{state}\t{}\t{}\t{:.0}\t{:.0}\t{:.1}\t{}", language.code(), f.kind, f.window, f.at.0, f.at.1, f.px, f.text.replace('\t', " ").replace('\n', " "));
            let entry = self.per_language.entry(language.code()).or_default();
            match f.kind {
                "cut" => {
                    self.cut += 1;
                    entry.0 += 1;
                }
                "overlap" => {
                    self.overlap += 1;
                    entry.1 += 1;
                }
                "hidden" | "scrolled" => self.hidden += 1,
                _ => self.ellipsis += 1,
            }
        }
    }

    fn finish(self, name: &str) {
        let dir = crate::shell::scenario::repo_root().join("target/k0129-overflow");
        std::fs::create_dir_all(&dir).ok();
        let _ = std::fs::write(dir.join(format!("{name}.tsv")), &self.text);
        let summary: Vec<String> = self.per_language.iter().map(|(l, (c, o))| format!("{l}: cut {c}, overlap {o}")).collect();
        eprintln!("[{name}] {} screens scanned: cut {}, overlap {}, hidden {}, ellipsis {} (table: target/k0129-overflow/{name}.tsv)\n{}", self.scans, self.cut, self.overlap, self.hidden, self.ellipsis, summary.join("\n"));
        end_settings();
        assert!(self.cut == 0 && self.overlap == 0, "{name}: {} cut and {} overlapping lines of text:\n{}", self.cut, self.overlap, summary.join("\n"));
    }
}

/// A window with a new empty document of `kind` showing `language`, `size` big.
fn screen(kind: Kind, language: Language, size: (f32, f32)) -> Scenario {
    let mut s = Scenario::new_document(kind);
    s.update(move |_, _, cx| crate::shell::settings_dialog::choose_language(LanguageSetting::Fixed(language), cx));
    s.size(size.0, size.1);
    s.settle();
    s
}

const KINDS: [(Kind, &str); 3] = [(Kind::Document, "docx"), (Kind::Workbook, "xlsx"), (Kind::Presentation, "pptx")];
const SIZES: [(&str, (f32, f32)); 2] = [("1280x800", (1280., 800.)), ("480x320", (480., 320.))];

/// 設定's pages: the ones listed on this OS.
const SETTINGS_PAGES: std::ops::Range<usize> = 0..10;

/// T37: the start view, each editing screen and each page of 設定, at two sizes.
fn t37() {
    let _ = settings_folder("k0129-t37");
    let mut table = Table::new();
    let langs: Vec<(Language, String)> = languages().into_iter().map(|l| (l, candidates(l))).collect();
    // Reuse one window per screen kind across all languages and sizes (4 windows instead of 152),
    // and let `table.scan` (`ui_text_findings_in`) drive frame convergence instead of settling 3 extra frames before every scan.
    {
        let mut s = Scenario::start_view();
        for (language, words) in &langs {
            let lang = *language;
            s.update_without_settle(move |_, _, cx| crate::shell::settings_dialog::choose_language(LanguageSetting::Fixed(lang), cx));
            for (size_name, size) in SIZES {
                s.size_without_settle(size.0, size.1);
                table.scan(&mut s, lang, words, &format!("S1 start {size_name}"), "start");
            }
        }
    }
    for (kind, kind_name) in KINDS {
        let screen_num = match kind { Kind::Document => 2, Kind::Workbook => 3, _ => 4 };
        let mut s = Scenario::new_document(kind);
        for (language, words) in &langs {
            let lang = *language;
            s.update_without_settle(move |_, _, cx| crate::shell::settings_dialog::choose_language(LanguageSetting::Fixed(lang), cx));
            for (size_name, size) in SIZES {
                s.size_without_settle(size.0, size.1);
                table.scan(&mut s, lang, words, &format!("S{screen_num} {kind_name} {size_name}"), "base");
                for page in SETTINGS_PAGES {
                    s.update_without_settle(move |e, w, cx| e.open_settings(page, w, cx));
                    table.scan(&mut s, lang, words, &format!("S5 settings {kind_name} {size_name}"), &format!("page {page}"));
                }
                s.update_without_settle(|e, w, cx| e.close_dialog(w, cx));
            }
        }
    }
    table.finish("t37");
}

/// T38: everything that the lines of the bar open (a dialog, a panel, another window).
fn t38() {
    let _ = settings_folder("k0129-t38");
    let mut table = Table::new();
    for language in languages() {
        let words = candidates(language);
        for (kind, kind_name) in KINDS {
            let mut s = screen(kind, language, (1280., 800.));
            let rows = bar_rows(&mut s);
            let mut seen = std::collections::HashSet::new();
            let ids: Vec<_> = rows.iter().filter(|r| r.enabled && r.has_handler && r.id != "help.update-log" && seen.insert(r.id)).cloned().collect();
            for row in ids {
                let Some(handler) = handler_of(&mut s, row.id) else { continue };
                crate::shell::external::take_launched();
                eprintln!("[t38 {} {kind_name}] {}", language.code(), row.id);
                s.update(|e, w, cx| handler(e, w, cx));
                // An item that closes the window (the file's close, quit) leaves nothing to look at.
                if s.window_count() == 0 {
                    drop(s);
                    s = screen(kind, language, (1280., 800.));
                    continue;
                }
                // Only what opened something is a screen of its own: an item that changed the document alone is the base screen again.
                let opened = s.with(|e, _| e.open_dialog_primary().is_some()) || s.window_count() != 1;
                if opened {
                    table.scan(&mut s, language, &words, &format!("S6 {kind_name}"), row.id);
                }
                for _ in 0..3 {
                    s.key("escape");
                }
                s.update(|e, _, cx| e.close_menu(cx));
                s.settle();
                // (An item that changed the document leaves it to a fresh one: the next items are looked at in the state the screen starts in.)
                if s.window_count() != 1 || s.with(|e, _| e.open_dialog_primary().is_some() || e.is_dirty()) {
                    drop(s);
                    s = screen(kind, language, (1280., 800.));
                }
            }
        }
    }
    table.finish("t38");
}

/// T39: each menu of the bar opened (the static menus, then the context menus of this state).
fn t39() {
    let _ = settings_folder("k0129-t39");
    let mut table = Table::new();
    for language in languages() {
        let words = candidates(language);
        for (kind, kind_name) in KINDS {
            let mut s = screen(kind, language, (1280., 800.));
            let count = s.with(|e, _| {
                let bar = e.menu_bar_all();
                bar.statics.menus.len() + bar.contexts.len()
            });
            for ix in 0..count {
                s.update(move |e, w, cx| e.open_menu_at(ix, w, cx));
                table.scan(&mut s, language, &words, &format!("S{} {kind_name} menu", match kind { Kind::Document => 2, Kind::Workbook => 3, _ => 4 }), &format!("menu {ix}"));
                s.update(|e, _, cx| e.close_menu(cx));
            }
        }
    }
    table.finish("t39");
}

/// Collect all i18n text values of `language` (plus `en` fallback) to distinguish designed trailing `…` from false truncation (#448 T13).
pub(super) fn language_labels(language: Language) -> std::collections::HashSet<String> {
    let base = crate::shell::scenario::repo_root().join("crates/ibis-office-base/i18n");
    let mut set = std::collections::HashSet::new();
    for code in [language.code(), "en"] {
        if let Ok(dir) = std::fs::read_dir(base.join(code)) {
            for f in dir.flatten() {
                for line in std::fs::read_to_string(f.path()).unwrap_or_default().lines() {
                    if let Some((_, v)) = line.split_once('\t') {
                        let clean = crate::shell::access_key::plain(v);
                        set.insert(clean);
                    }
                }
            }
        }
    }
    set
}

/// T13 (#448 R07/R08/R09): all 5 screens (DOCX, XLSX, PPTX, PDF, VSDX) x all 20 languages,
/// scanning every bar menu plus key submenus for 0 cuts, 0 overlaps, and 0 unintended `…` truncations.
fn t39_all_20_and_submenus() {
    let _ = settings_folder("k0129-t39-20");
    let mut table = Table::new();
    let mut false_ellipses: Vec<String> = Vec::new();
    let langs: Vec<(Language, String, std::collections::HashSet<String>)> = languages().into_iter().map(|l| (l, candidates(l), language_labels(l))).collect();

    let five_screens: [(&str, Option<Kind>, Option<&str>); 5] = [
        ("docx", Some(Kind::Document), None),
        ("xlsx", Some(Kind::Workbook), None),
        ("pptx", Some(Kind::Presentation), None),
        ("pdf", None, Some("test/editing/pdf-redaction/jp-horizontal.pdf")),
        ("vsdx", None, Some("test/editing/k0230/visio-authored-picture.vsdx")),
    ];

    for (screen_name, kind_opt, file_opt) in five_screens {
        let mut s = match (kind_opt, file_opt) {
            (Some(k), _) => Scenario::new_document(k),
            (_, Some(f)) => Scenario::open(f),
            _ => unreachable!(),
        };
        s.size(1280., 800.);
        for (language, words, labels) in &langs {
            let lang = *language;
            s.update_without_settle(move |_, _, cx| crate::shell::settings_dialog::choose_language(LanguageSetting::Fixed(lang), cx));
            s.settle();
            // Record ellipsis strings already shown on the base screen (e.g. narrow toolbar style dropdown)
            // so we only flag ellipsis runs introduced by the opened menu/submenu.
            let base_ellipses: std::collections::HashSet<String> = s
                .ui_text_findings_in(words, false)
                .into_iter()
                .filter(|f| f.kind == "ellipsis")
                .map(|f| f.text.replace('\t', " ").replace('\n', " "))
                .collect();
            let count = s.with(|e, _| {
                let bar = e.menu_bar_all();
                bar.statics.menus.len() + bar.contexts.len()
            });
            for ix in 0..count {
                s.update(move |e, w, cx| e.open_menu_at(ix, w, cx));
                let findings = s.ui_text_findings_in(words, false);
                table.scans += 1;
                for f in &findings {
                    let clean_text = f.text.replace('\t', " ").replace('\n', " ");
                    let _ = writeln!(table.text, "{}\t{screen_name}\tmenu {ix}\t{}\t{}\t{:.0}\t{:.0}\t{:.1}\t{clean_text}", lang.code(), f.kind, f.window, f.at.0, f.at.1, f.px);
                    let entry = table.per_language.entry(lang.code()).or_default();
                    match f.kind {
                        "cut" => { table.cut += 1; entry.0 += 1; }
                        "overlap" => { table.overlap += 1; entry.1 += 1; }
                        "hidden" | "scrolled" => table.hidden += 1,
                        "ellipsis" => {
                            table.ellipsis += 1;
                            if !base_ellipses.contains(&clean_text) && is_false_ellipsis(&clean_text, labels) {
                                false_ellipses.push(format!("{} {screen_name} menu {ix}: {clean_text:?}", lang.code()));
                            }
                        }
                        _ => {}
                    }
                }
                s.update(|e, _, cx| e.close_menu(cx));
            }
            // Key submenus (Design > Paragraph Spacing on DOCX, Insert > Page/Break or Layout submenus)
            if screen_name == "docx" {
                let sub_path = s.with(|e, _| {
                    let menus = e.menu_bar_menus();
                    let ix = menus.menus.iter().position(|(m, _)| *m == crate::shell::chrome::MenuId::Design)?;
                    let focusable = |en: &crate::shell::chrome::MenuEntry| match en {
                        crate::shell::chrome::MenuEntry::Item(i) => i.enabled(),
                        crate::shell::chrome::MenuEntry::Submenu(_) => true,
                        _ => false,
                    };
                    let entries = &menus.menus[ix].1;
                    let pos = entries.iter().position(|en| matches!(en, crate::shell::chrome::MenuEntry::Submenu(sub) if sub.id == "docx.design.paragraph-spacing"))?;
                    let downs = entries[..=pos].iter().filter(|en| focusable(en)).count();
                    Some((ix, downs))
                });
                if let Some((ix, downs)) = sub_path {
                    s.hover((0., 0.));
                    s.update(move |e, w, cx| e.open_menu_at(ix, w, cx));
                    for _ in 0..downs {
                        s.key("down");
                    }
                    s.key("right");
                    s.settle();
                    let findings = s.ui_text_findings_in(words, false);
                    table.scans += 1;
                    for f in &findings {
                        let clean_text = f.text.replace('\t', " ").replace('\n', " ");
                        let entry = table.per_language.entry(lang.code()).or_default();
                        match f.kind {
                            "cut" => { table.cut += 1; entry.0 += 1; }
                            "overlap" => { table.overlap += 1; entry.1 += 1; }
                            "ellipsis" if !base_ellipses.contains(&clean_text) && is_false_ellipsis(&clean_text, labels) => {
                                false_ellipses.push(format!("{} docx Design>ParagraphSpacing: {clean_text:?}", lang.code()));
                            }
                            _ => {}
                        }
                    }
                    s.key("escape");
                    s.update(|e, _, cx| e.close_menu(cx));
                }
            }
        }
    }
    assert!(false_ellipses.is_empty(), "T13: unintended menu ellipsis truncations ({}):\n{}", false_ellipses.len(), false_ellipses.join("\n"));
    table.finish("t39-20");
}

/// T41: a narrow window on a touch device (K0061: 719 px, the bars at the bottom, scrolling).
fn t41() {
    let _ = settings_folder("k0129-t41");
    let mut table = Table::new();
    for language in languages() {
        let words = candidates(language);
        for (kind, kind_name) in KINDS {
            let mut s = screen(kind, language, (719., 700.));
            s.update(|e, _, cx| {
                e.set_touch_seen(true);
                cx.notify();
            });
            s.settle();
            table.scan_in(&mut s, language, &words, &format!("narrow {kind_name} 719 touch"), "base", true);
            let count = s.with(|e, _| {
                let bar = e.menu_bar_all();
                bar.statics.menus.len() + bar.contexts.len()
            });
            for ix in 0..count {
                s.update(move |e, w, cx| e.open_menu_at(ix, w, cx));
                table.scan_in(&mut s, language, &words, &format!("narrow {kind_name} 719 touch menu"), &format!("menu {ix}"), true);
                s.update(|e, _, cx| e.close_menu(cx));
            }
        }
    }
    table.finish("t41");
}

/// T40: every kind of information bar (shown whatever the file is, `infobar_forced`) and the question of saving, in the three screens.
fn t40() {
    use crate::shell::infobar::InfoBarKind::*;
    let _ = settings_folder("k0129-t40");
    let mut table = Table::new();
    let kinds = [
        ProtectReadOnly, ProtectComments, ProtectForms, ProtectFormatting, MarkAsFinal, ModifyPassword, ReadOnlyRecommended, ReadMode, Viewing, Compatibility, LegacyFormat, CmykProfileHint,
        CmykProfileMissing, DigitalSignature, HostReadOnly, HostNotice, KeptFile,
    ];
    for language in languages() {
        let words = candidates(language);
        for (kind, kind_name) in KINDS {
            for size in [(1280., 800.), (480., 320.)] {
                let mut s = screen(kind, language, size);
                for bar in kinds {
                    s.update(move |e, _, cx| {
                        e.infobar_forced = Some(bar);
                        cx.notify();
                    });
                    table.scan(&mut s, language, &words, &format!("infobar {kind_name} {}x{}", size.0, size.1), &format!("{bar:?}"));
                }
                s.update(|e, _, cx| {
                    e.infobar_forced = None;
                    cx.notify();
                });
                // The question of saving, with something to save.
                s.update(|e, _, cx| {
                    e.save_confirm_dialog_open = true;
                    cx.notify();
                });
                table.scan(&mut s, language, &words, &format!("save question {kind_name} {}x{}", size.0, size.1), "save-confirm");
            }
        }
    }
    table.finish("t40");
}

/// To look at what a finding is: `IBIS_K0129_LANGS` (the first language), `IBIS_K0129_PAGE` (the page of 設定, default 0; 999: none) and `IBIS_K0129_SIZE` (`WxH`, default 1280x800) say which screen; the picture is
/// saved among the scenario's screenshots.
fn look() {
    let _ = settings_folder("k0129-look");
    let language = languages().into_iter().next().expect("a language");
    let page: usize = std::env::var("IBIS_K0129_PAGE").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let size = std::env::var("IBIS_K0129_SIZE").ok().and_then(|v| v.split_once('x').map(|(w, h)| (w.parse().unwrap_or(1280.), h.parse().unwrap_or(800.)))).unwrap_or((1280., 800.));
    let kind = match std::env::var("IBIS_K0129_KIND").as_deref() {
        Ok("xlsx") => Kind::Workbook,
        Ok("pptx") => Kind::Presentation,
        _ => Kind::Document,
    };
    let mut s = screen(kind, language, size);
    if std::env::var("IBIS_K0129_TOUCH").is_ok() {
        s.update(|e, _, cx| {
            e.set_touch_seen(true);
            cx.notify();
        });
        s.settle();
    }
    if let Ok(name) = std::env::var("IBIS_K0129_INFOBAR") {
        use crate::shell::infobar::InfoBarKind::*;
        let bar = [ProtectReadOnly, ProtectComments, ProtectForms, ProtectFormatting, MarkAsFinal, ModifyPassword, ReadOnlyRecommended, ReadMode, Viewing, Compatibility, LegacyFormat, CmykProfileHint, CmykProfileMissing, DigitalSignature, HostReadOnly, HostNotice, KeptFile]
            .into_iter()
            .find(|b| format!("{b:?}") == name)
            .expect("an information bar's name");
        s.update(move |e, _, cx| {
            e.infobar_forced = Some(bar);
            cx.notify();
        });
        s.settle();
    }
    if page != 999 {
        s.update(move |e, w, cx| e.open_settings(page, w, cx));
        s.settle();
    }
    let path = s.screenshot(&format!("{}-page{page}", language.code()));
    eprintln!("K0129-LOOK {}", path.display());
    end_settings();
}

/// Where a line's ink reaches past the width the text system measured for it, for every text of `IBIS_K0129_LANGS` (the first language): the ink of the last glyph against the line's advance (the width the box of the text is given).
fn ink_beyond_advance() {
    let language = languages().into_iter().next().expect("a language");
    let mut s = screen(Kind::Document, language, (1280., 800.));
    let dir = crate::shell::scenario::repo_root().join("crates/ibis-office-base/i18n").join(language.code());
    let mut texts: Vec<String> = Vec::new();
    for f in std::fs::read_dir(&dir).unwrap().flatten() {
        for line in std::fs::read_to_string(f.path()).unwrap_or_default().lines() {
            if let Some((_, v)) = line.split_once('\t') {
                texts.push(v.to_string());
            }
        }
    }
    let report = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let out = report.clone();
    s.update(move |_, window, cx| {
        let system = cx.text_system().clone();
        let style = window.text_style();
        let mut found = Vec::new();
        for text in &texts {
            if text.is_empty() {
                continue;
            }
            let run = style.to_run(text.len());
            let line = window.text_system().shape_line(SharedString::from(text.clone()), px(14.), &[run], None);
            let width = f32::from(line.width);
            let mut worst = (f32::MIN, String::new());
            for r in &line.runs {
                for g in &r.glyphs {
                    if let Some((_, right)) = system.glyph_ink_extent(r.font_id, g.id, px(14.)) {
                        let over = f32::from(g.position.x) + f32::from(right) - width;
                        if over > worst.0 {
                            worst = (over, format!("glyph {} font {:?} x {:.2} ink right {:.2} width {:.2} of {} glyphs", g.id.0, system.get_font_for_id(r.font_id).map(|f| f.family.to_string()), f32::from(g.position.x), f32::from(right), width, r.glyphs.len()));
                        }
                    }
                }
            }
            if worst.0 > 1.0 {
                found.push((worst.0, text.clone(), worst.1));
            }
        }
        found.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
        let mut o = out.lock().unwrap();
        for (over, text, detail) in found.iter().take(60) {
            let _ = writeln!(o, "{over:.2}\t{text}\t{detail}");
        }
        let _ = writeln!(o, "{} of {} texts reach past their advance by more than 1 px", found.len(), texts.len());
    });
    let report = report.lock().unwrap().clone();
    let dir = crate::shell::scenario::repo_root().join("target/k0129-overflow");
    std::fs::create_dir_all(&dir).ok();
    let _ = std::fs::write(dir.join(format!("ink-{}.tsv", language.code())), &report);
    eprintln!("{report}");
}
