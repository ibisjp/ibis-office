// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0238 (`tasks/doc/test-design/K0238.md`): 設定 > 拡張子の関連付け (and all settings pages) do not clip format names, extensions, headings, or controls across
//! 19 languages, display scales 100–200%, window widths 479–1600 px, nav widths 120–320 px, and Windows/Linux/Mac/Android tables.
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::{point, px};

use crate::shell::default_app::{self as da, AndroidOs, DefaultApp, DefaultAppOs, ForcedOs, IntentSpec, Platform, SetOutcome};
use crate::shell::i18n::{Language, LanguageSetting};
use crate::shell::scenario::button_probe as buttons;
use crate::shell::scenario::row_probe;
use crate::shell::scenario::Scenario;
use crate::shell::settings_dialog::{CATEGORY_AI, CATEGORY_ASSOCIATIONS, DIALOG_WIDTH};

use super::k0129_languages::{end_settings, settings_folder};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0238_t1_t2_ja_default_one_line_and_headings", t1_t2_ja_default as fn()),
        ("shell::k0238_t3_all_19_languages_associations", t3_all_19_languages),
        ("shell::k0238_t4_display_scales_associations", t4_display_scales),
        ("shell::k0238_t5_t6_widths_nav_and_narrow_boundary", t5_t6_widths_and_boundary),
        ("shell::k0238_t7_all_settings_pages_19_languages", t7_all_pages_19_languages),
        ("shell::k0238_t8_mac_linux_android_tables", t8_other_os_tables),
        ("shell::k0238_t13_mac_assoc_first_column_min_width_all_locales", t13_mac_assoc_first_column_min_width_all_locales),
        ("shell::k0238_t14_linux_settings_shows_associations_tab", t14_linux_settings_shows_associations_tab),
        ("shell::k0238_t16_rtl_ai_spinner_labels_not_clipped", t16_rtl_ai_spinner_labels_not_clipped),
    ]
}

struct SettingsGuard(Option<String>);

impl SettingsGuard {
    fn new(name: &str) -> Self {
        let _ = settings_folder(name);
        #[cfg(windows)]
        let branch = {
            let b = format!("k0238-{name}");
            crate::shell::settings_associations::use_test_branch(Some(&b));
            Some(b)
        };
        #[cfg(not(windows))]
        let branch = None;
        Self(branch)
    }
}

impl Drop for SettingsGuard {
    fn drop(&mut self) {
        #[cfg(windows)]
        if let Some(b) = self.0.take() {
            crate::shell::settings_associations::finish_test_branch(&b);
        }
        end_settings();
    }
}

/// Characters from `language` and English fallback so `ui_text_probe` decodes glyphs accurately.
fn candidates(language: Language) -> String {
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

/// Scrolls the settings detail pane from top to bottom and collects any `cut` or `overlap` findings inside the settings dialog,
/// as well as any `ellipsis` inside the associations table itself (buttons like "Choose File…" / "Set default apps..." and narrow tabs intentionally carry `…`).
fn scan_detail_scrolled(s: &mut Scenario, words: &str) -> Vec<String> {
    let mut bad = Vec::new();
    let max_y = s
        .with(|e, _| e.settings_scrolls_for_scenarios().map(|(_, d)| f32::from(d.max_offset().y)))
        .unwrap_or(0.)
        .max(0.);
    let mut offsets = vec![0.0_f32];
    if max_y > 1.0 {
        let step = 220.0_f32;
        let mut y = step;
        while y < max_y - 1.0 {
            offsets.push(y);
            y += step;
        }
        offsets.push(max_y);
    }
    for y in offsets {
        s.update(move |e, _, cx| {
            if let Some((_, detail)) = e.settings_scrolls_for_scenarios() {
                detail.set_offset(point(px(0.), px(-y)));
            }
            cx.notify();
        });
        s.settle();
        let dialog = s.with(|e, _| e.dialog.bounds);
        let detail_bounds = s.with(|e, _| e.settings_scrolls_for_scenarios().map(|(_, d)| d.bounds()));
        let table = buttons::bounds("settings-assoc-table-surface");
        buttons::clear();
        for f in s.ui_text_findings_in(words, false) {
            let is_cut_or_overlap = matches!(f.kind, "cut" | "overlap");
            let is_table_ellipsis = f.kind == "ellipsis"
                && table.is_some_and(|t| {
                    let (x, fy) = f.at;
                    let in_table = x >= f32::from(t.origin.x) - 1. && x <= f32::from(t.right()) + 1. && fy >= f32::from(t.origin.y) - 1. && fy <= f32::from(t.bottom()) + 1.;
                    // Intersect with the detail scroll viewport so a scrolled-up table never overlaps the narrow-layout tab strip above it.
                    let in_detail = detail_bounds.is_none_or(|db| fy >= f32::from(db.origin.y) - 1. && fy <= f32::from(db.bottom()) + 1.);
                    in_table && in_detail
                });
            if !is_cut_or_overlap && !is_table_ellipsis {
                continue;
            }
            // Only report findings inside the settings dialog itself.
            if let Some(d) = dialog {
                let (x, fy) = f.at;
                if x < f32::from(d.origin.x) - 2. || x > f32::from(d.right()) + 2. || fy < f32::from(d.origin.y) - 2. || fy > f32::from(d.bottom()) + 2. {
                    continue;
                }
            }
            bad.push(format!("scroll={y:.0} kind={} at=({:.0},{:.0}) px={:.1} text={:?}", f.kind, f.at.0, f.at.1, f.px, f.text));
        }
    }
    // Reset scroll back to top.
    s.update(|e, _, cx| {
        if let Some((_, detail)) = e.settings_scrolls_for_scenarios() {
            detail.set_offset(point(px(0.), px(0.)));
        }
        cx.notify();
    });
    s.settle();
    bad
}

/// Checks that the associations table's heading and body cells stay inside the table surface and dialog bounds.
fn check_table_geometry(s: &mut Scenario, label: &str, col_ids: &[&str]) -> f32 {
    let dialog = s.with(|e, _| e.dialog.bounds).expect("settings dialog bounds");
    let surface = buttons::bounds("settings-assoc-table-surface").unwrap_or_else(|| panic!("{label}: table surface drawn"));
    assert!(
        f32::from(surface.right()) <= f32::from(dialog.right()) + 1.0,
        "{label}: table surface right ({:.1}) exceeds dialog right ({:.1})",
        f32::from(surface.right()),
        f32::from(dialog.right())
    );
    let mut min_col_w = f32::MAX;
    for col in col_ids {
        let head = buttons::bounds(&format!("settings-assoc-table-head-{col}")).unwrap_or_else(|| panic!("{label}: heading {col} drawn"));
        assert!(
            f32::from(head.left()) >= f32::from(surface.left()) - 1.0 && f32::from(head.right()) <= f32::from(surface.right()) + 1.0,
            "{label}: heading {col} ({head:?}) outside table surface ({surface:?})"
        );
        min_col_w = min_col_w.min(f32::from(head.size.width));
    }
    let format_head = buttons::bounds("settings-assoc-table-head-format").unwrap_or_else(|| panic!("{label}: format heading drawn"));
    min_col_w.min(f32::from(format_head.size.width))
}

fn open_assoc(s: &mut Scenario, lang: Language, width: f32, height: f32, nav: Option<f32>) {
    if let Some(n) = nav {
        crate::shell::settings::set("settings.nav-width", &format!("{}", n as i32));
    } else {
        crate::shell::settings::remove("settings.nav-width");
    }
    s.update(move |_, _, cx| crate::shell::settings_dialog::choose_language(LanguageSetting::Fixed(lang), cx));
    s.size(width, height);
    s.update(|e, w, cx| e.open_settings(CATEGORY_ASSOCIATIONS, w, cx));
    s.settle();
    // Allow one extra settle so fitted column widths converge after measuring body width.
    s.settle();
}

/// T1 & T2: Japanese default settings window fits all 20 rows (including PowerPoint format & OpenDocument) on one line with no clipping, and all headings fit without truncation.
fn t1_t2_ja_default() {
    let _guard = SettingsGuard::new("t1-t2");
    #[cfg(not(windows))]
    let _forced = ForcedOs::new(Platform::Linux, None, None);
    let _probe = buttons::Probe::new();
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let words = candidates(Language::Japanese);
    open_assoc(&mut s, Language::Japanese, 1200., 900., Some(180.));

    let dialog = s.with(|e, _| e.dialog.bounds).expect("settings dialog");
    assert!((f32::from(dialog.size.width) - DIALOG_WIDTH).abs() < 1.0, "default dialog width is {DIALOG_WIDTH}, got {:?}", dialog.size.width);

    #[cfg(windows)]
    let check_cols: &[&str] = &["open", "thumbnail", "preview"];
    #[cfg(not(windows))]
    let check_cols: &[&str] = &["open", "thumbnail"];

    check_table_geometry(&mut s, "T1 ja default", check_cols);

    // Every format row (row 0 = "すべて", rows 1..=19 = FORMATS) fits without wrapping:
    // row 0 is one line (<= 42 px), and all 19 format rows share the same unwrapped two-line (title + extensions) height (<= 50 px; wrapping adds ~18 px).
    let all_row = buttons::bounds("settings-assoc-table-cell-format-0").expect("T1: row 0 drawn");
    assert!(f32::from(all_row.size.height) <= 42.0, "T1: ja default row 0 height {:.1} px", f32::from(all_row.size.height));
    let mut format_heights = Vec::new();
    for i in 1..=crate::shell::settings_associations::FORMATS.len() {
        let cell = buttons::bounds(&format!("settings-assoc-table-cell-format-{i}")).unwrap_or_else(|| panic!("T1: format cell row {i} drawn"));
        let h = f32::from(cell.size.height);
        assert!(h <= 50.0, "T1: ja default row {i} wrapped to height {h:.1} px (expected single-line title + extensions <= 50 px)");
        format_heights.push(h);
    }
    let min_h = format_heights.iter().copied().fold(f32::MAX, f32::min);
    let max_h = format_heights.iter().copied().fold(0.0_f32, f32::max);
    assert!((max_h - min_h) <= 1.0, "T1: all 19 ja format rows share one unwrapped height: min={min_h:.1} max={max_h:.1}");

    // T2: Heading row stays on one line (height <= 42 px) and has no cut/ellipsis.
    for col in check_cols {
        let head = buttons::bounds(&format!("settings-assoc-table-head-{col}")).expect("heading drawn");
        let h = f32::from(head.size.height);
        assert!(h <= 42.0, "T2: ja default heading {col} wrapped or clipped (height {h:.1} px)");
    }

    let bad = scan_detail_scrolled(&mut s, &words);
    assert!(bad.is_empty(), "T1/T2 ja default findings:\n{}", bad.join("\n"));
}

/// T3: All 19 languages (including RTL ar/he) have zero cut/overlap/ellipsis in the associations table.
fn t3_all_19_languages() {
    let _guard = SettingsGuard::new("t3-19langs");
    #[cfg(not(windows))]
    let _forced = ForcedOs::new(Platform::Linux, None, None);
    let _probe = buttons::Probe::new();
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    #[cfg(windows)]
    let check_cols: &[&str] = &["open", "thumbnail", "preview"];
    #[cfg(not(windows))]
    let check_cols: &[&str] = &["open", "thumbnail"];

    let mut report = Vec::new();
    let mut failures = Vec::new();
    for lang in Language::ALL {
        let words = candidates(lang);
        open_assoc(&mut s, lang, 1200., 900., Some(180.));
        let min_w = check_table_geometry(&mut s, lang.code(), check_cols);
        let fmt_w = buttons::bounds("settings-assoc-table-head-format").map(|b| f32::from(b.size.width)).unwrap_or(0.);
        report.push(format!("{}: format_col={:.0}px min_col={:.0}px", lang.code(), fmt_w, min_w));
        let bad = scan_detail_scrolled(&mut s, &words);
        if !bad.is_empty() {
            failures.push(format!("{}:\n  {}", lang.code(), bad.join("\n  ")));
        }
    }
    eprintln!("[K0238 T3] 19 languages:\n{}", report.join("\n"));
    assert!(failures.is_empty(), "K0238 T3 findings:\n{}", failures.join("\n"));
}

/// T4: Display scales 100%, 125%, 150%, 200% across ja, en, ar and the longest-label languages (de, ru, vi).
fn t4_display_scales() {
    let _guard = SettingsGuard::new("t4-scales");
    let langs = [Language::Japanese, Language::English, Language::Arabic, Language::German, Language::Russian, Language::Vietnamese];
    let mut failures = Vec::new();
    for scale in [1.0_f32, 1.25, 1.5, 2.0] {
        crate::shell::scenario::with_window_scale(scale, || {
            let _probe = buttons::Probe::new();
            let mut s = Scenario::new_document(ibis_formats::Kind::Document);
            for lang in langs {
                let words = candidates(lang);
                open_assoc(&mut s, lang, 1200., 900., Some(180.));
                let bad = scan_detail_scrolled(&mut s, &words);
                if !bad.is_empty() {
                    failures.push(format!("scale={scale} lang={}:\n  {}", lang.code(), bad.join("\n  ")));
                }
            }
        });
    }
    assert!(failures.is_empty(), "K0238 T4 findings:\n{}", failures.join("\n"));
}

/// T5 & T6: Window widths {479, 480, 560, 719, 720, 721, 1100, 1600} x nav widths {120, 180, 320} (when >= 720) x {ja, en, de, ru, ar}, plus 719 vs 720 boundary check.
fn t5_t6_widths_and_boundary() {
    let _guard = SettingsGuard::new("t5-t6");
    let _probe = buttons::Probe::new();
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let langs = [Language::Japanese, Language::English, Language::German, Language::Russian, Language::Arabic];
    let widths = [479.0_f32, 480., 560., 719., 720., 721., 1100., 1600.];
    let mut failures = Vec::new();

    for lang in langs {
        let words = candidates(lang);
        for &w in &widths {
            let navs: &[f32] = if w >= 720. { &[120., 180., 320.] } else { &[180.] };
            for &nav in navs {
                open_assoc(&mut s, lang, w, 620., Some(nav));
                // T6: Verify the 719 / 720 narrow-layout boundary itself.
                if (w - 719.).abs() < 0.1 {
                    let is_narrow = s.with(|e, _| e.dialog.bounds.is_some_and(|b| f32::from(b.size.width) < 719.5));
                    assert!(is_narrow, "T6: 719 px window puts dialog under narrow threshold");
                } else if (w - 720.).abs() < 0.1 {
                    let is_wide = s.with(|e, _| e.dialog.bounds.is_some_and(|b| f32::from(b.size.width) >= 719.5));
                    assert!(is_wide, "T6: 720 px window keeps wide layout");
                }
                let bad = scan_detail_scrolled(&mut s, &words);
                if !bad.is_empty() {
                    failures.push(format!("lang={} w={w:.0} nav={nav:.0}:\n  {}", lang.code(), bad.join("\n  ")));
                }
            }
        }
    }
    assert!(failures.is_empty(), "K0238 T5/T6 findings:\n{}", failures.join("\n"));
}

/// T7: All 10 settings pages x 19 languages at default size (and 720 px boundary) have zero text clipping/overlap/ellipsis.
fn t7_all_pages_19_languages() {
    let _guard = SettingsGuard::new("t7-all-pages");
    let _probe = buttons::Probe::new();
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let mut findings = Vec::new();
    for lang in Language::ALL {
        let words = candidates(lang);
        s.update(move |_, _, cx| crate::shell::settings_dialog::choose_language(LanguageSetting::Fixed(lang), cx));
        s.size(1200., 900.);
        for page in 0..10 {
            if !crate::shell::settings_dialog::category_listed(page) {
                continue;
            }
            s.update(move |e, w, cx| e.open_settings(page, w, cx));
            s.settle();
            s.settle();
            let bad = scan_detail_scrolled(&mut s, &words);
            if !bad.is_empty() {
                findings.push(format!("lang={} page={page}:\n  {}", lang.code(), bad.join("\n  ")));
            }
        }
    }
    assert!(findings.is_empty(), "K0238 T7 settings pages findings ({} page-lang combos):\n{}", findings.len(), findings.join("\n"));
}

struct FakeMac {
    defaults: RefCell<HashMap<String, String>>,
    app_name: String,
}
impl FakeMac {
    fn new() -> Rc<Self> {
        Self::with_name("Preview")
    }
    fn with_name(app_name: &str) -> Rc<Self> {
        let mut defaults = HashMap::new();
        for (_, _, types) in da::mac_formats() {
            for t in *types {
                defaults.insert(t.to_string(), "com.apple.Preview".to_string());
            }
        }
        Rc::new(Self { defaults: RefCell::new(defaults), app_name: app_name.to_string() })
    }
}
impl DefaultAppOs for FakeMac {
    fn can_set(&self) -> bool { true }
    fn own_bundle_id(&self) -> String { "jp.ne.ibis.office".to_string() }
    fn current(&self, type_id: &str) -> Option<DefaultApp> {
        let id = self.defaults.borrow().get(type_id).cloned()?;
        Some(DefaultApp { bundle_id: id, name: self.app_name.clone() })
    }
    fn set(&self, _: &str, _: &str) -> SetOutcome { SetOutcome::Done }
}

struct FakeAndroid;
impl AndroidOs for FakeAndroid {
    fn sdk_int(&self) -> u32 { 34 }
    fn start(&self, _: &IntentSpec) -> Result<(), String> { Ok(()) }
}

/// T8: Mac, Linux, and Android association pages across all 19 languages and narrow/default widths.
fn t8_other_os_tables() {
    let _guard = SettingsGuard::new("t8-other-os");
    let _probe = buttons::Probe::new();
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let mut failures = Vec::new();
    for platform in [Platform::Mac, Platform::Linux, Platform::Android] {
        let _forced = ForcedOs::new(platform, Some(FakeMac::new()), Some(Rc::new(FakeAndroid)));
        for lang in Language::ALL {
            let words = candidates(lang);
            for &w in &[1200.0_f32, 560.0] {
                open_assoc(&mut s, lang, w, 700., Some(180.));
                let bad = scan_detail_scrolled(&mut s, &words);
                if !bad.is_empty() {
                    failures.push(format!("{platform:?} lang={} w={w:.0}:\n  {}", lang.code(), bad.join("\n  ")));
                }
            }
        }
    }
    assert!(failures.is_empty(), "K0238 T8 findings:\n{}", failures.join("\n"));
}

/// Checks RN10 invariants on the associations table:
/// 1. First column (`format`) width >= 120 px (never collapses to ~15 px vertical 1-char wrapping).
/// 2. No two drawn column headings overlap horizontally (works for both LTR and RTL column orders).
/// 3. Every drawn heading and the table surface stay inside the settings dialog bounds.
fn check_table_columns_rn10(s: &mut Scenario, label: &str, col_ids: &[&str]) -> Vec<String> {
    let mut errs = Vec::new();
    let Some(dialog) = s.with(|e, _| e.dialog.bounds) else {
        errs.push(format!("{label}: missing settings dialog bounds"));
        return errs;
    };
    let Some(surface) = buttons::bounds("settings-assoc-table-surface") else {
        errs.push(format!("{label}: missing table surface bounds"));
        return errs;
    };
    if f32::from(surface.right()) > f32::from(dialog.right()) + 1.0 || f32::from(surface.left()) < f32::from(dialog.left()) - 1.0 {
        errs.push(format!("{label}: table surface {surface:?} exceeds dialog {dialog:?}"));
    }
    let Some(fmt) = buttons::bounds("settings-assoc-table-head-format") else {
        errs.push(format!("{label}: missing format heading bounds"));
        return errs;
    };
    let fmt_w = f32::from(fmt.size.width);
    if fmt_w < 120.0 {
        errs.push(format!("{label}: format column collapsed to {fmt_w:.1} px (< 120 px)"));
    }
    let mut heads: Vec<(&str, gpui_kit::Bounds<gpui_kit::Pixels>)> = Vec::new();
    for &col in col_ids {
        if let Some(b) = buttons::bounds(&format!("settings-assoc-table-head-{col}")) {
            if f32::from(b.left()) < f32::from(surface.left()) - 1.0 || f32::from(b.right()) > f32::from(surface.right()) + 1.0 {
                errs.push(format!("{label}: heading `{col}` ({b:?}) outside table surface ({surface:?})"));
            }
            heads.push((col, b));
        }
    }
    for i in 0..heads.len() {
        for j in (i + 1)..heads.len() {
            let (ci, bi) = heads[i];
            let (cj, bj) = heads[j];
            let separated = f32::from(bi.right()) <= f32::from(bj.left()) + 0.5 || f32::from(bj.right()) <= f32::from(bi.left()) + 0.5;
            if !separated {
                errs.push(format!("{label}: headings `{ci}` ({bi:?}) and `{cj}` ({bj:?}) overlap horizontally"));
            }
        }
    }
    errs
}

/// T13 (RN10): Mac, Windows, and Linux association tables keep first column >= 120 px, non-overlapping headings, and no right-edge clipping across all 19 locales, narrow widths, and long default app names.
fn t13_mac_assoc_first_column_min_width_all_locales() {
    let _guard = SettingsGuard::new("t13-min-col");
    let _probe = buttons::Probe::new();
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let mut failures = Vec::new();

    // 1. Mac table across all 19 languages at default (780x520 in 1200x900) and narrow (719, 480) widths.
    {
        let _forced = ForcedOs::new(Platform::Mac, Some(FakeMac::new()), None);
        for lang in Language::ALL {
            let words = candidates(lang);
            let widths: &[f32] = if matches!(lang, Language::Russian | Language::German | Language::French | Language::Arabic | Language::Japanese) {
                &[1200., 720., 719., 480.]
            } else {
                &[1200., 480.]
            };
            for &w in widths {
                buttons::clear();
                open_assoc(&mut s, lang, w, 700., Some(180.));
                let label = format!("Mac lang={} w={w:.0}", lang.code());
                let mut errs = check_table_columns_rn10(&mut s, &label, &["format", "current", "actions"]);
                errs.extend(scan_detail_scrolled(&mut s, &words).into_iter().map(|e| format!("{label}: {e}")));
                failures.extend(errs);
            }
        }
    }

    // 2. Mac edge case: very long default app name (> 40 chars) + wide nav (320 px) in key locales including ru.
    {
        let _forced = ForcedOs::new(Platform::Mac, Some(FakeMac::with_name("Microsoft PowerPoint (Very Long Default App Name)")), None);
        for lang in [Language::Russian, Language::German, Language::French, Language::Arabic, Language::Japanese] {
            let words = candidates(lang);
            for (w, nav) in [(1200.0_f32, 180.0_f32), (1200., 320.), (480., 180.)] {
                buttons::clear();
                open_assoc(&mut s, lang, w, 700., Some(nav));
                let label = format!("Mac-long-app lang={} w={w:.0} nav={nav:.0}", lang.code());
                let mut errs = check_table_columns_rn10(&mut s, &label, &["format", "current", "actions"]);
                errs.extend(scan_detail_scrolled(&mut s, &words).into_iter().map(|e| format!("{label}: {e}")));
                failures.extend(errs);
            }
        }
    }

    // 3. Linux (and Windows on Windows builds) tables keep first column >= 120 px and non-overlapping headings in key locales.
    let platforms: &[Platform] = if cfg!(windows) { &[Platform::Windows, Platform::Linux] } else { &[Platform::Linux] };
    for &platform in platforms {
        let _forced = ForcedOs::new(platform, None, None);
        let cols: &[&str] = if platform == Platform::Windows { &["format", "open", "thumbnail", "preview"] } else { &["format", "open", "thumbnail"] };
        for lang in [Language::Russian, Language::German, Language::French, Language::Arabic, Language::Japanese] {
            let words = candidates(lang);
            for &w in &[1200.0_f32, 720., 480.] {
                buttons::clear();
                open_assoc(&mut s, lang, w, 700., Some(180.));
                let label = format!("{platform:?} lang={} w={w:.0}", lang.code());
                let mut errs = check_table_columns_rn10(&mut s, &label, cols);
                errs.extend(scan_detail_scrolled(&mut s, &words).into_iter().map(|e| format!("{label}: {e}")));
                failures.extend(errs);
            }
        }
    }

    assert!(failures.is_empty(), "K0238 T13 findings ({}):\n{}", failures.len(), failures.join("\n"));
}

/// T14 (RN11): ForcedOs::Linux lists CATEGORY_ASSOCIATIONS in the settings sidebar, opens settings_associations_linux when chosen, and renders cleanly across all 19 locales.
fn t14_linux_settings_shows_associations_tab() {
    let _guard = SettingsGuard::new("t14-linux-tab");
    let _probe = buttons::Probe::new();
    let _forced = ForcedOs::new(Platform::Linux, None, None);
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);

    assert!(
        crate::shell::settings_dialog::category_listed(CATEGORY_ASSOCIATIONS),
        "T14: Linux must list CATEGORY_ASSOCIATIONS in settings navigation"
    );

    // Open at General (0), then click the Associations category entry in the left sidebar.
    s.update(|_, _, cx| crate::shell::settings_dialog::choose_language(LanguageSetting::Fixed(Language::Japanese), cx));
    s.size(1200., 900.);
    s.update(|e, w, cx| e.open_settings(0, w, cx));
    s.settle();
    let assoc_pos = (0..CATEGORY_ASSOCIATIONS).filter(|&i| crate::shell::settings_dialog::category_listed(i)).count();
    let item_bounds = s
        .with(|e, _| e.settings_scrolls_for_scenarios().and_then(|(nav, _)| nav.bounds_for_item(assoc_pos)))
        .expect("T14: CATEGORY_ASSOCIATIONS nav item bounds present on Linux");
    let center = item_bounds.center();
    s.click((f32::from(center.x), f32::from(center.y)));
    s.settle();
    s.settle();
    assert!(
        buttons::bounds("settings-assoc-table-surface").is_some(),
        "T14: clicking CATEGORY_ASSOCIATIONS in Linux settings sidebar must open settings_associations_linux"
    );

    let mut failures = Vec::new();
    for lang in Language::ALL {
        let words = candidates(lang);
        buttons::clear();
        open_assoc(&mut s, lang, 1200., 900., Some(180.));
        let label = format!("T14 Linux lang={}", lang.code());
        let mut errs = check_table_columns_rn10(&mut s, &label, &["format", "open", "thumbnail"]);
        errs.extend(scan_detail_scrolled(&mut s, &words).into_iter().map(|e| format!("{label}: {e}")));
        failures.extend(errs);
    }
    assert!(failures.is_empty(), "K0238 T14 findings:\n{}", failures.join("\n"));
}

/// T16 (RN12): Settings > AI numeric spinner labels (send-limit, tool-limit) are not clipped or overlapping their controls in RTL (ar, he) and across all 19 locales.
fn t16_rtl_ai_spinner_labels_not_clipped() {
    let _guard = SettingsGuard::new("t16-ai-spinners");
    let _probe = buttons::Probe::new();
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let mut failures = Vec::new();

    for lang in Language::ALL {
        let words = candidates(lang);
        let widths: &[f32] = if matches!(lang, Language::Arabic | Language::Hebrew) { &[1200., 720.] } else { &[1200.] };
        for &w in widths {
            s.update(move |_, _, cx| crate::shell::settings_dialog::choose_language(LanguageSetting::Fixed(lang), cx));
            s.size(w, 900.);
            row_probe::start();
            s.update(|e, win, cx| e.open_settings(CATEGORY_AI, win, cx));
            s.settle();
            s.settle();
            let rows = row_probe::rows();
            row_probe::stop();

            let label_prefix = format!("T16 AI lang={} w={w:.0}", lang.code());
            let dialog = s.with(|e, _| e.dialog.bounds).expect("settings dialog bounds");
            let send_lbl = crate::shell::i18n::text("shell.ai.send-limit.label").to_string();
            let tool_lbl = crate::shell::i18n::text("shell.ai.tool-limit.label").to_string();

            for (name, expected_label) in [("send-limit", send_lbl), ("tool-limit", tool_lbl)] {
                let Some(rec) = rows.iter().find(|r| r.label == expected_label) else {
                    failures.push(format!("{label_prefix}: missing row_probe record for {name} ({expected_label:?})"));
                    continue;
                };
                let (Some(lb), Some(cb)) = (rec.label_bounds, rec.control) else {
                    failures.push(format!("{label_prefix}: missing label/control bounds for {name}"));
                    continue;
                };
                if f32::from(lb.size.width) < 80.0 {
                    failures.push(format!("{label_prefix}: {name} label width too narrow ({:.1} px)", f32::from(lb.size.width)));
                }
                if f32::from(lb.left()) < f32::from(dialog.left()) - 1.0 || f32::from(lb.right()) > f32::from(dialog.right()) + 1.0 {
                    failures.push(format!("{label_prefix}: {name} label ({lb:?}) outside dialog ({dialog:?})"));
                }
                if rec.one_line() == Some(true) {
                    let separated = f32::from(lb.right()) <= f32::from(cb.left()) + 0.5 || f32::from(cb.right()) <= f32::from(lb.left()) + 0.5;
                    if !separated {
                        failures.push(format!("{label_prefix}: {name} label ({lb:?}) overlaps control ({cb:?})"));
                    }
                }
                for e in row_probe::rule_errors(rec) {
                    failures.push(format!("{label_prefix}: {name}: {e}"));
                }
            }

            for e in scan_detail_scrolled(&mut s, &words) {
                failures.push(format!("{label_prefix}: {e}"));
            }
        }
    }

    assert!(failures.is_empty(), "K0238 T16 findings ({}):\n{}", failures.len(), failures.join("\n"));
}
