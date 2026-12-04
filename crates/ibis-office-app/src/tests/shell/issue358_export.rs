// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #358 (`tasks/doc/test-design/issue-358.md`): the resolution typed in the settings window is saved and the file menu's picture exports
//! (PNG of all slides, of the current slide, GIF) are the slide's inches times it. T7, T8, T9, T10, T19.
use crate::shell::scenario::button_probe as buttons;
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue358_settings_dialog_resolution_persists", resolution_persists),
        ("shell::issue358_menu_png_size", menu_png_size),
        ("shell::issue358_menu_current_slide_png_size", menu_current_slide_png_size),
        ("shell::issue358_menu_all_slides_png_size", menu_all_slides_png_size),
        ("shell::issue358_menu_gif_uses_the_setting", menu_gif_size),
    ]
}

/// The settings of the scenario in a folder of its own, taken away at the end (the export's child process reads the same folder through the variable).
struct Settings(std::path::PathBuf);

impl Settings {
    fn new(name: &str) -> Self {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/scenario/issue358").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // SAFETY: scenarios run one after another.
        unsafe { std::env::set_var("IBIS_SETTINGS_DIR", &dir) };
        Self(dir)
    }
}

impl Drop for Settings {
    fn drop(&mut self) {
        // SAFETY: as above.
        unsafe { std::env::remove_var("IBIS_SETTINGS_DIR") };
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Types `dpi` into the resolution field of 設定 > 保存 (a click into the field, all selected, the digits, Enter).
fn type_resolution(s: &mut Scenario, dpi: u32) {
    s.update(|e, w, cx| e.open_settings(1, w, cx));
    s.settle();
    let input = crate::shell::chrome::number_field::input_of("settings-export-resolution").expect("the resolution field is drawn");
    s.update(|_, w, cx| {
        input.update(cx, |i, cx| {
            i.focus(w, cx);
            i.select_all(w, cx);
        });
    });
    s.settle();
    s.type_text(&dpi.to_string());
    let shown = s.update(|_, _, cx| input.read(cx).value().to_string());
    assert_eq!(shown, dpi.to_string(), "the digits are in the field");
    s.key("enter");
    s.update(|e, w, cx| e.close_dialog(w, cx));
    s.settle();
}

fn resolution_persists() {
    let settings = Settings::new("persist");
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/k0129-pptx-rtl-table-0.pptx");
    s.size(1200., 900.);
    assert_eq!(crate::shell::settings_dialog::export_dpi(), 400, "not set: 400");
    type_resolution(&mut s, 150);
    assert_eq!(crate::shell::settings_dialog::export_dpi(), 150, "the typed value is the setting: {:?} dir {:?} {:?}", crate::shell::settings::get("app.export.resolution"), std::env::var("IBIS_SETTINGS_DIR"), std::fs::read_dir(&settings.0).map(|d| d.count()));
    // Kept in the settings file: read again from the folder, not from a copy in the app.
    let written: String = std::fs::read_dir(&settings.0).unwrap().filter_map(|e| e.ok()).filter_map(|e| std::fs::read_to_string(e.path()).ok()).collect();
    assert!(written.contains("app.export.resolution") && written.contains("150"), "in the file: {written}");
    // Opened again: the window shows it.
    s.update(|e, w, cx| e.open_settings(1, w, cx));
    s.settle();
    let input = crate::shell::chrome::number_field::input_of("settings-export-resolution").expect("the resolution field is drawn");
    assert_eq!(s.update(|_, _, cx| input.read(cx).value().to_string()), "150");
}

fn png_header(path: &std::path::Path) -> (u32, u32) {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let at = |i: usize| u32::from_be_bytes(bytes[i..i + 4].try_into().unwrap());
    (at(16), at(20))
}

fn out(name: &str) -> std::path::PathBuf {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/scenario/issue358-out").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

type Job = Result<Box<dyn FnOnce() -> Result<std::path::PathBuf, String> + Send + 'static>, String>;

fn run(job: Job) {
    job.expect("the export starts")().expect("the export is written");
}

/// T8: the menu's PNG of a presentation (16:9, the setting typed as 96 dpi in the window): 1280 x 720.
fn menu_png_size() {
    let _settings = Settings::new("png");
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/k0129-pptx-rtl-table-0.pptx");
    s.size(1200., 900.);
    type_resolution(&mut s, 96);
    let dir = out("t8");
    s.with(|e, _| run(e.write_png(dir.join("new.png"), None)));
    let slides = s.with(|e, _| e.presentation().slides.len());
    assert!(slides > 1, "the file has several slides: one file each");
    for n in 1..=slides {
        assert_eq!(png_header(&dir.join(format!("new-{n:02}.png"))), (1280, 720), "slide {n}");
    }
}

/// T9: a slide of the reporter's size (31.25 x 46.25 cm), the current slide's PNG: 1181 x 1748 at 96 dpi.
fn menu_current_slide_png_size() {
    let _settings = Settings::new("current");
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/k0129-pptx-rtl-table-0.pptx");
    s.size(1200., 900.);
    s.update(|e, w, cx| e.set_slide_size(ibis_doc_model::EmuSize { width: 11_250_000, height: 16_650_000 }, w, cx));
    type_resolution(&mut s, 96);
    let dir = out("t9");
    s.with(|e, _| run(e.write_png(dir.join("slide.png"), Some(1))));
    assert_eq!(png_header(&dir.join("slide.png")), (1181, 1748));
}

/// T10: three slides: every file is the same size, one per slide (-01, -02, -03).
fn menu_all_slides_png_size() {
    let _settings = Settings::new("all");
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/k0129-pptx-rtl-table-0.pptx");
    s.size(1200., 900.);
    s.update(|e, w, cx| e.set_slide_size(ibis_doc_model::EmuSize { width: 11_250_000, height: 16_650_000 }, w, cx));
    for _ in 0..2 {
        s.update(|e, w, cx| e.add_slide(w, cx));
    }
    let slides = s.with(|e, _| e.presentation().slides.len());
    assert!(slides >= 3, "{slides} slides");
    type_resolution(&mut s, 96);
    let dir = out("t10");
    s.with(|e, _| run(e.write_png(dir.join("all.png"), None)));
    for n in 1..=slides {
        assert_eq!(png_header(&dir.join(format!("all-{n:02}.png"))), (1181, 1748), "slide {n}");
    }
}

/// T19: the menu's GIF is the setting's resolution too (96 dpi, a 16:9 slide: 1280 x 720; the GIF's header holds the width and height little-endian).
fn menu_gif_size() {
    let _settings = Settings::new("gif");
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/k0129-pptx-rtl-table-0.pptx");
    s.size(1200., 900.);
    type_resolution(&mut s, 96);
    let dir = out("t19");
    s.with(|e, _| run(e.write_gif(dir.join("a.gif"), None)));
    let bytes = std::fs::read(dir.join("a.gif")).unwrap();
    let le = |i: usize| u16::from_le_bytes([bytes[i], bytes[i + 1]]) as u32;
    assert_eq!((le(6), le(8)), (1280, 720));
}
