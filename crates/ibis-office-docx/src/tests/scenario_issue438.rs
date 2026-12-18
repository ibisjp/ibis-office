// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #438: default visibility of formatting marks (`docx.marks.paragraph` and `docx.marks.anchors`)
//! depends on UI language (Japanese keeps `true` per #262; all other 18 UI languages default to `false` so that
//! the Show/Hide ¶ toggle controls marks cleanly without permanently stuck paragraph marks).
//! Test design: `tasks/doc/test-design/issue-438-docx-paragraph-marks.md` (T03, T04, T06 reopen, T07, T08, T09, T10;
//! T01, T02, T05, T06 settings roundtrip live in `ibis_office_shell::settings_dialog::tests_262`).

use gpui_kit::WindowAppearance;
use ibis_ooxml::zip::{EntryMeta, Writer as ZipWriter};

use crate::ext::*;
use crate::prefs::{FormattingMarksOptions, MARK_COLOR};
use crate::shell::i18n::{self, Language};
use crate::shell::scenario::Scenario;
use crate::shell::settings;
use crate::shell::settings_dialog::{self, DOCX_MARKS};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue438_t03_dutch_toolbar_toggle_controls_paragraph_marks", t03_dutch_toolbar_toggle),
        ("docx::issue438_t04_dutch_menu_toggle_syncs_with_toolbar", t04_dutch_menu_toggle),
        ("docx::issue438_t06_explicit_settings_persist_across_reopen", t06_explicit_settings_reopen),
        ("docx::issue438_t07_language_switch_updates_unset_defaults_and_keeps_explicit", t07_language_switch),
        ("docx::issue438_t08_untouched_marks_view_only_and_not_dirty", t08_untouched_and_view_only),
        ("docx::issue438_t09_edge_empty_and_complex_documents", t09_edge_empty_and_complex),
        ("docx::issue438_t10_normal_operations_do_not_enable_marks", t10_normal_operations),
    ]
}

fn set_all_marks(value: Option<&str>) {
    for (key, _, _) in DOCX_MARKS {
        match value {
            Some(v) => settings::set(key, v),
            None => settings::remove(key),
        }
    }
    settings_dialog::note_docx_marks_changed();
}

struct Restore {
    language: Language,
}

impl Restore {
    fn with_language(lang: Language) -> Self {
        let prev = i18n::language();
        i18n::show(lang);
        set_all_marks(None);
        crate::shell::embed::set_embed_options(false, false, false, true, true);
        Self { language: prev }
    }
}

impl Drop for Restore {
    fn drop(&mut self) {
        set_all_marks(None);
        i18n::show(self.language);
        settings_dialog::note_docx_marks_changed();
        crate::shell::embed::set_embed_options(false, false, false, true, true);
    }
}

fn mark_pixels(path: &std::path::Path) -> usize {
    let want = [(MARK_COLOR >> 16) as i32 & 0xff, (MARK_COLOR >> 8) as i32 & 0xff, MARK_COLOR as i32 & 0xff];
    let image = image::open(path).expect("screenshot").to_rgba8();
    let (w, h) = image.dimensions();
    let (top, bottom) = (h * 7 / 40, h - h / 16);
    (top..bottom)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let p = image.get_pixel(x, y);
            (0..3).all(|i| (p.0[i] as i32 - want[i]).abs() <= 24)
        })
        .count()
}

fn pixels(s: &mut Scenario, label: &str) -> usize {
    s.settle();
    mark_pixels(&s.screenshot(label))
}

fn make_docx(body_xml: &str, header_xml: Option<&str>, footer_xml: Option<&str>) -> Vec<u8> {
    let mut extra_ct = String::new();
    let mut extra_rels = String::new();
    if header_xml.is_some() {
        extra_ct.push_str(r#"<Override PartName="/word/header1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/>"#);
        extra_rels.push_str(r#"<Relationship Id="rIdH1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/>"#);
    }
    if footer_xml.is_some() {
        extra_ct.push_str(r#"<Override PartName="/word/footer1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"/>"#);
        extra_rels.push_str(r#"<Relationship Id="rIdF1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/>"#);
    }
    let content_types = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  {extra_ct}
</Types>"#
    );
    let root_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;
    let doc_rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  {extra_rels}
</Relationships>"#
    );
    let sect_refs = format!(
        "{}{}",
        if header_xml.is_some() { r#"<w:headerReference w:type="default" r:id="rIdH1"/>"# } else { "" },
        if footer_xml.is_some() { r#"<w:footerReference w:type="default" r:id="rIdF1"/>"# } else { "" },
    );
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
            xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
            xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"
            xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
            xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"
            xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006">
  <w:body>
    {body_xml}
    <w:sectPr>
      {sect_refs}
      <w:pgSz w:w="11906" w:h="16838"/>
      <w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/>
    </w:sectPr>
  </w:body>
</w:document>"#
    );
    let mut zip = ZipWriter::new();
    zip.add("[Content_Types].xml", EntryMeta::default(), content_types.as_bytes()).unwrap();
    zip.add("_rels/.rels", EntryMeta::default(), root_rels.as_bytes()).unwrap();
    zip.add("word/_rels/document.xml.rels", EntryMeta::default(), doc_rels.as_bytes()).unwrap();
    zip.add("word/document.xml", EntryMeta::default(), document.as_bytes()).unwrap();
    if let Some(h) = header_xml {
        zip.add("word/header1.xml", EntryMeta::default(), h.as_bytes()).unwrap();
    }
    if let Some(f) = footer_xml {
        zip.add("word/footer1.xml", EntryMeta::default(), f.as_bytes()).unwrap();
    }
    zip.finish().unwrap()
}

fn open_synthetic_docx(name: &str, bytes: &[u8], lang: Language) -> Scenario {
    let dir = crate::shell::scenario::repo_root().join("target/scenario-fixtures/issue438");
    std::fs::create_dir_all(&dir).expect("fixture dir");
    let path = dir.join(format!("{name}.docx"));
    crate::shell::scenario::write_input(&path, bytes).expect("write fixture");
    let mut s = Scenario::open(path.to_str().expect("utf8 path"));
    // Scenario::open forces Language::Japanese when creating the test window; apply the tested UI language afterwards.
    i18n::show(lang);
    s.size(1200., 800.);
    s.settle();
    s
}

fn sample_body_header_table_docx() -> Vec<u8> {
    let body = r#"
    <w:p><w:r><w:t>First body paragraph in Dutch mode.</w:t></w:r></w:p>
    <w:p><w:r><w:t>Second body paragraph with space and text.</w:t></w:r></w:p>
    <w:tbl>
      <w:tblGrid><w:gridCol w:w="4000"/><w:gridCol w:w="4000"/></w:tblGrid>
      <w:tr>
        <w:tc><w:p><w:r><w:t>Cell A1</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>Cell B1</w:t></w:r></w:p></w:tc>
      </w:tr>
    </w:tbl>"#;
    let header = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:p><w:r><w:t>Header paragraph text</w:t></w:r></w:p>
</w:hdr>"#;
    let footer = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:p><w:r><w:t>Footer paragraph text</w:t></w:r></w:p>
</w:ftr>"#;
    make_docx(body, Some(header), Some(footer))
}

/// T03 (R1, R2): Dutch UI starts with 0 paragraph marks; toolbar ¶ toggle turns them ON and OFF cleanly.
fn t03_dutch_toolbar_toggle() {
    let _restore = Restore::with_language(Language::Dutch);
    let mut s = open_synthetic_docx("t03-dutch", &sample_body_header_table_docx(), Language::Dutch);

    assert_eq!(s.with(|e, _| e.doc_prefs().formatting_marks_options), FormattingMarksOptions::NONE);
    assert!(!s.with(|e, _| e.doc_prefs().formatting_marks_open));
    let btn = s.toolbar_state("formatting-marks").expect("toolbar ¶ button");
    assert!(btn.enabled && !btn.on, "toolbar ¶ button starts off in Dutch UI");
    let initial = pixels(&mut s, "438-t03-initial");
    assert!(initial < 3, "initial Dutch UI must paint no paragraph marks ({initial} pixels)");

    s.toolbar("formatting-marks");
    assert!(s.with(|e, _| e.doc_prefs().formatting_marks_open));
    assert!(s.toolbar_state("formatting-marks").is_some_and(|b| b.on));
    let shown = pixels(&mut s, "438-t03-on");
    assert!(shown >= 20, "toggling ¶ ON must paint formatting marks ({shown} pixels)");

    s.toolbar("formatting-marks");
    assert!(!s.with(|e, _| e.doc_prefs().formatting_marks_open));
    assert!(s.toolbar_state("formatting-marks").is_some_and(|b| !b.on));
    let hidden = pixels(&mut s, "438-t03-off");
    assert!(hidden < 3, "toggling ¶ OFF must hide every paragraph mark ({hidden} pixels)");
}

/// T04 (R1, R2): View > Formatting Marks menu toggle in Dutch UI stays synchronized with toolbar button.
fn t04_dutch_menu_toggle() {
    let _restore = Restore::with_language(Language::Dutch);
    let mut s = open_synthetic_docx("t04-dutch", &sample_body_header_table_docx(), Language::Dutch);

    assert_eq!(s.menu_state("docx.formatting-marks"), Some((true, false)));
    assert!(s.toolbar_state("formatting-marks").is_some_and(|b| !b.on));
    assert!(pixels(&mut s, "438-t04-initial") < 3);

    s.menu("docx.formatting-marks");
    assert_eq!(s.menu_state("docx.formatting-marks"), Some((true, true)));
    assert!(s.toolbar_state("formatting-marks").is_some_and(|b| b.on));
    assert!(pixels(&mut s, "438-t04-on") >= 20);

    s.menu("docx.formatting-marks");
    assert_eq!(s.menu_state("docx.formatting-marks"), Some((true, false)));
    assert!(s.toolbar_state("formatting-marks").is_some_and(|b| !b.on));
    assert!(pixels(&mut s, "438-t04-off") < 3);
}

/// T06 (R5): explicit user setting overrides language default and persists across new windows.
fn t06_explicit_settings_reopen() {
    let _restore = Restore::with_language(Language::Dutch);
    let docx = sample_body_header_table_docx();

    settings::set("docx.marks.paragraph", "1");
    settings_dialog::note_docx_marks_changed();
    {
        let mut s = open_synthetic_docx("t06-nl-on", &docx, Language::Dutch);
        assert!(s.with(|e, _| e.doc_prefs().formatting_marks_options.show_paragraph_marks));
        assert!(pixels(&mut s, "438-t06-nl-on") >= 10, "explicit ON in Dutch must paint ¶");
    }

    i18n::show(Language::Japanese);
    settings::set("docx.marks.paragraph", "0");
    settings_dialog::note_docx_marks_changed();
    {
        let mut s = open_synthetic_docx("t06-ja-off", &docx, Language::Japanese);
        assert!(!s.with(|e, _| e.doc_prefs().formatting_marks_options.show_paragraph_marks));
        assert!(pixels(&mut s, "438-t06-ja-off") < 3, "explicit OFF in Japanese must hide ¶");
    }
}

/// T07 (R6, R7): switching UI language updates unset defaults on open windows immediately,
/// while preserving any explicitly saved user choice.
fn t07_language_switch() {
    let _restore = Restore::with_language(Language::Japanese);
    let mut s = open_synthetic_docx("t07-switch", &sample_body_header_table_docx(), Language::Japanese);

    assert!(s.with(|e, _| e.doc_prefs().formatting_marks_options.show_paragraph_marks));
    assert!(s.with(|e, _| e.doc_prefs().formatting_marks_options.show_object_anchors));
    assert!(pixels(&mut s, "438-t07-ja-initial") >= 10);

    // Unset settings: ja -> nl hides paragraph marks and anchors immediately on the open window.
    i18n::show(Language::Dutch);
    settings_dialog::note_docx_marks_changed();
    s.settle();
    assert!(!s.with(|e, _| e.doc_prefs().formatting_marks_options.show_paragraph_marks));
    assert!(!s.with(|e, _| e.doc_prefs().formatting_marks_options.show_object_anchors));
    assert!(pixels(&mut s, "438-t07-nl-after-switch") < 3);

    // Switching back nl -> ja (even relying on marks_language check without note_docx_marks_changed) restores Japanese defaults.
    i18n::show(Language::Japanese);
    s.settle();
    assert!(s.with(|e, _| e.doc_prefs().formatting_marks_options.show_paragraph_marks));
    assert!(s.with(|e, _| e.doc_prefs().formatting_marks_options.show_object_anchors));
    assert!(pixels(&mut s, "438-t07-ja-restored") >= 10);

    // Explicitly saved paragraph mark = ON must survive ja -> nl language switch.
    settings::set("docx.marks.paragraph", "1");
    settings_dialog::note_docx_marks_changed();
    i18n::show(Language::Dutch);
    settings_dialog::note_docx_marks_changed();
    s.settle();
    assert!(s.with(|e, _| e.doc_prefs().formatting_marks_options.show_paragraph_marks));
    assert!(!s.with(|e, _| e.doc_prefs().formatting_marks_options.show_object_anchors));
    assert!(pixels(&mut s, "438-t07-explicit-kept") >= 10);
}

/// T08 (R8): other 5 marks remain false, view-only window stays independent (#331), and toggling ¶ does not dirty the document.
fn t08_untouched_and_view_only() {
    let _restore = Restore::with_language(Language::Dutch);
    let mut s = open_synthetic_docx("t08-dutch", &sample_body_header_table_docx(), Language::Dutch);

    let opts = s.with(|e, _| e.doc_prefs().formatting_marks_options);
    assert!(!opts.show_tabs);
    assert!(!opts.show_spaces);
    assert!(!opts.show_line_breaks);
    assert!(!opts.show_hidden_text);
    assert!(!opts.show_optional_hyphens);

    assert!(!s.with(|e, _| e.is_dirty()));
    s.toolbar("formatting-marks");
    assert!(!s.with(|e, _| e.is_dirty()), "toggling ¶ ON must not dirty the document");
    s.toolbar("formatting-marks");
    assert!(!s.with(|e, _| e.is_dirty()), "toggling ¶ OFF must not dirty the document");

    // View-only window stays independent and writes no settings.
    drop(s);
    crate::shell::embed::set_embed_options(false, false, true, true, true);
    let mut view = open_synthetic_docx("t08-view", &sample_body_header_table_docx(), Language::Dutch);
    assert!(view.with(|e, _| e.is_view_only_window()));
    assert!(!view.with(|e, _| e.marks_state().0));
    view.toolbar("formatting-marks");
    assert!(view.with(|e, _| e.marks_state().0));
    assert!(settings::get("docx.marks.paragraph").is_none(), "view-only toggle must not write settings");
}

/// T09 (edge cases): empty document (1 empty paragraph) and document with header/footer/table/text box.
fn t09_edge_empty_and_complex() {
    let _restore = Restore::with_language(Language::Dutch);

    // Empty document (single empty paragraph).
    let empty_docx = make_docx("<w:p/>", None, None);
    {
        let mut s = open_synthetic_docx("t09-empty", &empty_docx, Language::Dutch);
        assert!(pixels(&mut s, "438-t09-empty-off") < 3);
        s.toolbar("formatting-marks");
        let on = pixels(&mut s, "438-t09-empty-on");
        assert!(on >= 3, "empty document shows its paragraph mark when toggled ON ({on} pixels)");
        s.toolbar("formatting-marks");
        assert!(pixels(&mut s, "438-t09-empty-off2") < 3);
    }

    // Complex document with header, footer, table cell, and drawing text box.
    let complex_body = r#"
    <w:p><w:r><w:t>Body line 1</w:t></w:r></w:p>
    <w:tbl>
      <w:tblGrid><w:gridCol w:w="4500"/></w:tblGrid>
      <w:tr><w:tc><w:p><w:r><w:t>Table cell text</w:t></w:r></w:p></w:tc></w:tr>
    </w:tbl>
    <w:p>
      <w:r>
        <w:drawing>
          <wp:inline distT="0" distB="0" distL="0" distR="0">
            <wp:extent cx="1828800" cy="457200"/>
            <wp:docPr id="1" name="TextBox 1"/>
            <a:graphic>
              <a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape">
                <wps:wsp>
                  <wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1828800" cy="457200"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></wps:spPr>
                  <wps:txbx><w:txbxContent><w:p><w:r><w:t>TextBox line</w:t></w:r></w:p></w:txbxContent></wps:txbx>
                  <wps:bodyPr/>
                </wps:wsp>
              </a:graphicData>
            </a:graphic>
          </wp:inline>
        </w:drawing>
      </w:r>
    </w:p>"#;
    let header = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:p><w:r><w:t>Complex header</w:t></w:r></w:p></w:hdr>"#;
    let footer = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:p><w:r><w:t>Complex footer</w:t></w:r></w:p></w:ftr>"#;
    let complex_docx = make_docx(complex_body, Some(header), Some(footer));
    {
        let mut s = open_synthetic_docx("t09-complex", &complex_docx, Language::Dutch);
        assert!(pixels(&mut s, "438-t09-complex-off") < 3);
        s.toolbar("formatting-marks");
        let on = pixels(&mut s, "438-t09-complex-on");
        assert!(on >= 20, "complex document shows paragraph marks when toggled ON ({on} pixels)");
        s.toolbar("formatting-marks");
        assert!(pixels(&mut s, "438-t09-complex-off2") < 3);
    }
}

/// T10: editing, Enter, Undo/Redo, zoom 150%, and dark mode switch do not unexpectedly enable paragraph marks.
fn t10_normal_operations() {
    let _restore = Restore::with_language(Language::Dutch);
    let mut s = open_synthetic_docx("t10-ops", &sample_body_header_table_docx(), Language::Dutch);

    assert!(!s.with(|e, _| e.doc_prefs().formatting_marks_open));
    assert!(!s.with(|e, _| e.doc_prefs().formatting_marks_options.show_paragraph_marks));

    s.type_text("Typed in Dutch UI");
    s.key("enter");
    s.type_text("Second typed line");
    s.menu("edit.undo");
    s.menu("edit.redo");
    s.update(|e, w, cx| e.set_zoom(Some(1.5), w, cx));
    s.settle();

    assert!(!s.with(|e, _| e.doc_prefs().formatting_marks_open));
    assert!(!s.with(|e, _| e.doc_prefs().formatting_marks_options.show_paragraph_marks));
    assert!(pixels(&mut s, "438-t10-after-edit-zoom") < 3);

    crate::shell::palette::keep_appearance(|| {
        s.update(|_, w, cx| crate::shell::palette::follow(WindowAppearance::Dark, Some(w), cx));
        s.settle();
        assert!(!s.with(|e, _| e.doc_prefs().formatting_marks_open));
        assert!(!s.with(|e, _| e.doc_prefs().formatting_marks_options.show_paragraph_marks));
        assert!(pixels(&mut s, "438-t10-dark") < 3);
        s.update(|_, w, cx| crate::shell::palette::follow(WindowAppearance::Light, Some(w), cx));
        s.settle();
    });
}
