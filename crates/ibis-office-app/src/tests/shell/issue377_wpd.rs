// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #377 WordPerfect 6.x (`.wpd` / `.wp6`) desktop & CLI entry scenario tests
//! (`tasks/doc/test-design/issue-377-wordperfect.md`: T12, T13, T20–T22, T30, T31, T33, T40).

use std::path::{Path, PathBuf};

use ibis_doc_model::{Block, FlowPos, FlowRunKind};
use ibis_formats::{Kind, zip::Archive};

use crate::docx::scenarios::DocSteps;
use crate::shell::actions::{Save, SaveAs};
use crate::shell::scenario::{Scenario, button_probe, repo_root};
use crate::shell::settings::{MULTIPLE_FILES_KEY, MultipleFilesMode, set_multiple_files_mode};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        (
            "shell::issue377_t20_t21_t22_t30_desktop_wpd_wp6_import_notice_and_k0173_save",
            t20_t21_t22_t30_desktop_wpd_wp6_import_notice_and_k0173_save,
        ),
        (
            "shell::issue377_t12_t31_t40_multitab_readonly_and_errors",
            t12_t31_t40_multitab_readonly_and_errors,
        ),
        (
            "shell::issue377_t33_export_pdf_from_wpd",
            t33_export_pdf_from_wpd,
        ),
    ]
}

/// Not run with the others: writes the samples of `test/editing/issue377/` (`sample.wpd` = `rich_sample_wpd`, `note.wp6` = `simple_wp6`), so that
/// a person can open the same files the scenarios open. Run with `--ignored shell::issue377_write_sample_files` after changing a builder; it writes
/// them to `target/issue377-samples/` (a scenario that changes a file under `test/` fails), and they are copied from there by hand.
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![("shell::issue377_write_sample_files", write_sample_files)]
}

fn write_sample_files() {
    let dir = repo_root().join("target/issue377-samples");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, bytes) in [("sample.wpd", rich_sample_wpd()), ("note.wp6", simple_wp6())] {
        assert!(bytes.len() < 10 * 1024 * 1024, "{name}: a sample in the repository stays under 10 MB");
        std::fs::write(dir.join(name), &bytes).unwrap();
    }
}

// ---------------------------------------------------------------------------
// Clean-room synthetic WordPerfect 6.x & WPG 2.0 builders
// ---------------------------------------------------------------------------

struct WpdBuilder {
    major_version: u8,
    minor_version: u8,
    encryption: u16,
    packets: Vec<(u8, Vec<u8>)>,
    body: Vec<u8>,
}

impl WpdBuilder {
    fn new() -> Self {
        Self {
            major_version: 2,
            minor_version: 0,
            encryption: 0,
            packets: Vec::new(),
            body: Vec::new(),
        }
    }

    fn add_packet(&mut self, packet_type: u8, bytes: Vec<u8>) -> u16 {
        self.packets.push((packet_type, bytes));
        self.packets.len() as u16
    }

    fn text(&mut self, ascii: &str) {
        self.body.extend_from_slice(ascii.as_bytes());
    }

    fn hard_return(&mut self) {
        self.body.push(0xCC);
    }

    fn attr_on(&mut self, id: u8) {
        self.body.extend_from_slice(&[0xF2, id, 0xF2]);
    }

    fn attr_off(&mut self, id: u8) {
        self.body.extend_from_slice(&[0xF3, id, 0xF3]);
    }

    fn var_fn(&mut self, group: u8, subgroup: u8, pids: &[u16], payload: &[u8]) {
        let mut inner = Vec::new();
        if pids.is_empty() {
            inner.push(0x00);
        } else {
            inner.push(0x80);
            inner.push(pids.len() as u8);
            for &pid in pids {
                inner.extend_from_slice(&pid.to_le_bytes());
            }
        }
        inner.extend_from_slice(payload);
        let total = (4 + inner.len() + 3) as u16;
        self.body.push(group);
        self.body.push(subgroup);
        self.body.extend_from_slice(&total.to_le_bytes());
        self.body.extend_from_slice(&inner);
        self.body.extend_from_slice(&total.to_le_bytes());
        self.body.push(group);
    }

    fn build(self) -> Vec<u8> {
        let mut out = Vec::new();
        let index_offset: u16 = if self.packets.is_empty() { 0 } else { 16 };
        let index_table_size = if self.packets.is_empty() { 0 } else { (1 + self.packets.len()) * 14 };
        let mut packet_offsets = Vec::new();
        let mut cur_off = 16 + index_table_size;
        for (_, bytes) in &self.packets {
            packet_offsets.push(cur_off as u32);
            cur_off += bytes.len();
        }
        let doc_offset = cur_off as u32;

        out.extend_from_slice(b"\xFFWPC");
        out.extend_from_slice(&doc_offset.to_le_bytes());
        out.push(1); // product_type
        out.push(0x0A); // file_type = WP document
        out.push(self.major_version);
        out.push(self.minor_version);
        out.extend_from_slice(&self.encryption.to_le_bytes());
        out.extend_from_slice(&index_offset.to_le_bytes());

        if !self.packets.is_empty() {
            let count = (1 + self.packets.len()) as u16;
            out.push(0);
            out.push(0);
            out.extend_from_slice(&count.to_le_bytes());
            out.extend_from_slice(&[0u8; 10]);

            for ((ptype, bytes), offset) in self.packets.iter().zip(&packet_offsets) {
                out.push(0);
                out.push(*ptype);
                out.extend_from_slice(&1u16.to_le_bytes());
                out.extend_from_slice(&0u16.to_le_bytes());
                out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
                out.extend_from_slice(&offset.to_le_bytes());
            }
            for (_, bytes) in &self.packets {
                out.extend_from_slice(bytes);
            }
        }
        out.extend_from_slice(&self.body);
        out
    }
}

fn build_synthetic_wpg2(w_wpu: i16, h_wpu: i16) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"\xFFWPC");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.push(1);
    out.push(0x16); // WPG
    out.push(2); // WPG 2.0
    out.push(0);
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());

    let push_rec = |buf: &mut Vec<u8>, rtype: u8, payload: &[u8]| {
        buf.push(0);
        buf.push(rtype);
        if payload.len() < 0xFF {
            buf.push(payload.len() as u8);
        } else {
            buf.push(0xFF);
            buf.extend_from_slice(&(payload.len() as u16).to_le_bytes());
        }
        buf.extend_from_slice(payload);
    };

    let mut start = vec![0u8];
    start.extend_from_slice(&0i16.to_le_bytes());
    start.extend_from_slice(&0i16.to_le_bytes());
    start.extend_from_slice(&w_wpu.to_le_bytes());
    start.extend_from_slice(&h_wpu.to_le_bytes());
    push_rec(&mut out, 0x01, &start);

    push_rec(&mut out, 0x0D, &[1, 24, 0, 10, 20, 40, 255]);
    push_rec(&mut out, 0x0E, &[1, 40, 120, 220, 255]);
    let mut rect = Vec::new();
    for v in [100i16, 100, w_wpu / 2, h_wpu / 2] {
        rect.extend_from_slice(&v.to_le_bytes());
    }
    push_rec(&mut out, 0x17, &rect);

    push_rec(&mut out, 0x0E, &[1, 60, 180, 90, 255]);
    let mut ell = Vec::new();
    for v in [w_wpu / 4, h_wpu * 3 / 4, w_wpu / 8, h_wpu / 8] {
        ell.extend_from_slice(&v.to_le_bytes());
    }
    push_rec(&mut out, 0x18, &ell);
    push_rec(&mut out, 0x02, &[]);
    out
}

/// Rich synthetic `.wpd` with heading/body, 2x2 table, embedded WPG 2 image, 1 unsupported WPG 1 image, and header/footnote notices.
fn rich_sample_wpd() -> Vec<u8> {
    let mut b = WpdBuilder::new();
    let wpg2_pid = b.add_packet(0x01, build_synthetic_wpg2(1200, 600));
    let mut wpg1 = build_synthetic_wpg2(600, 600);
    wpg1[10] = 1; // WPG 1 -> unsupported -> skipped_images += 1
    let wpg1_pid = b.add_packet(0x01, wpg1);

    b.attr_on(12); // Bold
    b.text("WordPerfect Desktop E2E");
    b.attr_off(12);
    b.hard_return();
    b.text("Body paragraph with embedded vector figure.");
    b.hard_return();

    // Embedded WPG 2 image + unsupported WPG 1 image
    let mut dims = Vec::new();
    dims.extend_from_slice(&2400u16.to_le_bytes());
    dims.extend_from_slice(&1200u16.to_le_bytes());
    b.var_fn(0xDA, 0x00, &[wpg2_pid], &dims);
    b.var_fn(0xDA, 0x00, &[wpg1_pid], &[]);
    b.hard_return();

    // 2x2 table
    let mut tdef = Vec::new();
    tdef.extend_from_slice(&2u16.to_le_bytes());
    tdef.extend_from_slice(&1800u16.to_le_bytes());
    tdef.extend_from_slice(&2400u16.to_le_bytes());
    b.var_fn(0xD8, 0x00, &[], &tdef);
    b.var_fn(0xD0, 0x17, &[], &[]);
    b.var_fn(0xD0, 0x18, &[], &[1, 1, 0x00]);
    b.text("Item");
    b.var_fn(0xD0, 0x18, &[], &[1, 1, 0x00]);
    b.text("Status");
    b.var_fn(0xD0, 0x17, &[], &[]);
    b.var_fn(0xD0, 0x18, &[], &[1, 1, 0x00]);
    b.text("WP6");
    b.var_fn(0xD0, 0x18, &[], &[1, 1, 0x00]);
    b.text("Verified");
    b.var_fn(0xD0, 0x16, &[], &[]);

    // Out-of-scope features recorded into ImportNotice
    b.var_fn(0xD1, 0x06, &[], &[]); // header
    b.var_fn(0xD5, 0x00, &[], &[]); // footnote
    b.build()
}

fn simple_wp6() -> Vec<u8> {
    let mut b = WpdBuilder::new();
    b.attr_on(12);
    b.text("WP6 Extension Sample");
    b.attr_off(12);
    b.hard_return();
    b.text("Editable in ibisOffice.");
    b.build()
}

fn encrypted_wpd() -> Vec<u8> {
    let mut b = WpdBuilder::new();
    b.encryption = 0x1234;
    b.text("Secret");
    b.build()
}

fn wp5_legacy_wpd() -> Vec<u8> {
    let mut b = WpdBuilder::new();
    b.major_version = 0; // WP 5.x
    b.text("Legacy WP5");
    b.build()
}

fn corrupt_wpd() -> Vec<u8> {
    // WP header prefix with truncated/invalid document offset.
    b"\xFFWPC\xFF\xFF\x00\x00\x01\x0A\x02\x00\x00\x00\x00\x00BROKEN".to_vec()
}

fn collect_flow_text(blocks: &[Block]) -> String {
    let mut out = String::new();
    for b in blocks {
        match b {
            Block::Paragraph(p) => {
                for r in &p.runs {
                    if let FlowRunKind::Text(t) = &r.kind {
                        out.push_str(t);
                    }
                }
                out.push('\n');
            }
            Block::Table(t) => {
                for row in &t.rows {
                    for cell in &row.cells {
                        out.push_str(&collect_flow_text(&cell.blocks));
                    }
                }
            }
        }
    }
    out
}

fn open_desktop_file(s: &mut Scenario, path: &Path) {
    let before = s.with(|e, _| (e.has_document, e.file_name.clone()));
    let p = path.to_path_buf();
    s.update(|e, w, cx| e.open_path(p, None, w, cx));
    for _ in 0..80 {
        s.settle();
        let ready = s.with(|e, _| {
            !e.loading
                && e.has_document
                && (!before.0 || e.file_name != before.1 || e.path.as_deref() == Some(path))
        });
        if ready {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    s.settle();
}

fn open_desktop_expect_error(s: &mut Scenario, path: &Path) -> (Option<String>, Option<String>) {
    let p = path.to_path_buf();
    s.update(|e, w, cx| e.open_path(p, None, w, cx));
    for _ in 0..80 {
        s.settle();
        let done = s.with(|e, _| !e.loading && (e.alert.is_some() || e.status.is_some()));
        if done {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    s.settle();
    s.with(|e, _| {
        (
            e.alert.as_ref().map(|(_, m)| m.to_string()),
            e.status.as_ref().map(|m| m.to_string()),
        )
    })
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = repo_root()
        .join("target")
        .join("issue377-scenarios")
        .join(format!("{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

// ---------------------------------------------------------------------------
// T20, T21, T22, T30: Desktop open (.wpd/.wp6), ImportNotice banner, K0173 save
// ---------------------------------------------------------------------------

fn t20_t21_t22_t30_desktop_wpd_wp6_import_notice_and_k0173_save() {
    let dir = temp_dir("desktop-k0173");
    let wpd_path = dir.join("sample.wpd");
    let target_docx = dir.join("sample.docx");
    let wp6_path = dir.join("note.wp6");
    let orig_bytes = rich_sample_wpd();
    std::fs::write(&wpd_path, &orig_bytes).unwrap();
    std::fs::write(&wp6_path, simple_wp6()).unwrap();

    // 1. Open `.wpd` through real desktop `open_path` -> `open_read`.
    let mut s = Scenario::start_view();
    open_desktop_file(&mut s, &wpd_path);

    let (kind, read_only, file_name, path, dialog_name, dialog_folder, status, table_count, png_count, body_text) =
        s.with(|e, _| {
            let flow = e.presentation().flow.as_ref().expect("WPD opens as flow document");
            let tables = flow.body.iter().filter(|b| matches!(b, Block::Table(_))).count();
            let pngs = e
                .presentation()
                .media
                .iter()
                .filter(|m| m.data.starts_with(b"\x89PNG"))
                .count();
            (
                e.kind(),
                e.is_read_only(),
                e.file_name.as_ref().map(|n| n.to_string()),
                e.path.clone(),
                e.save_dialog_name().to_string(),
                e.save_dialog_folder(),
                e.status.as_ref().map(|m| m.to_string()),
                tables,
                pngs,
                collect_flow_text(&flow.body),
            )
        });

    assert_eq!(kind, Kind::Document, "T30: .wpd must open in document editor");
    assert!(!read_only, "T30: .wpd must open editable");
    assert_eq!(file_name.as_deref(), Some("sample.wpd"), "T20: original file name kept");
    assert!(path.is_none(), "T20: AskSaveAs clears writable path so original .wpd is never overwritten");
    assert_eq!(dialog_name, "sample.docx", "T21: proposed Save As name is sample.docx");
    assert_eq!(dialog_folder, dir, "T21: proposed Save As folder is original folder");
    assert!(body_text.contains("WordPerfect Desktop E2E"), "T30: heading text loaded");
    assert!(body_text.contains("Verified"), "T30: table cell text loaded");
    assert_eq!(table_count, 1, "T30: 2x2 table loaded");
    assert!(png_count >= 1, "T30: WPG 2 graphic rasterized to PNG media");

    // Regression check for `editor.rs` AskSaveAs ImportNotice fix:
    let status_msg = status.expect("T30: ImportNotice status message must be shown on desktop AskSaveAs open");
    assert!(
        status_msg.contains("header (1)") && status_msg.contains("footnote (1)"),
        "T30: status must list skipped features (header/footnote), got: {status_msg}"
    );
    assert!(
        status_msg.contains('1'),
        "T30: status must include skipped image count, got: {status_msg}"
    );

    // 2. Edit -> ⌘S triggers K0173 R4 notice; Cancel keeps dirty and leaves `.wpd` untouched.
    let (p0, _) = s.paragraph(0);
    s.click_text(FlowPos::new(p0, 0));
    s.type_text("[EDITED] ");
    s.settle();
    assert!(s.with(|e, _| e.is_dirty()), "T20: document becomes dirty after edit");

    s.update(|e, w, cx| e.save(&Save, w, cx));
    s.settle();
    let ask_msg = s
        .with(|e, _| e.ask.as_ref().map(|a| a.message.to_string()))
        .expect("T21: ⌘S on .wpd must open K0173 R4 notice dialog");
    assert!(ask_msg.contains("sample.wpd"), "T21: notice names sample.wpd: {ask_msg}");
    assert!(ask_msg.contains(".docx"), "T21: notice names .docx target: {ask_msg}");

    // Cancel -> no file written, still dirty, original `.wpd` byte-identical.
    s.update(|e, _, cx| e.answer_ask(false, cx));
    s.settle();
    assert!(!target_docx.exists(), "T21: cancel must not write sample.docx");
    assert!(s.with(|e, _| e.is_dirty()), "T21: cancel keeps dirty state");
    assert_eq!(std::fs::read(&wpd_path).unwrap(), orig_bytes, "T20: original .wpd byte-identical after cancel");

    // 3. ⌘S -> OK -> save to `sample.docx`; original `.wpd` stays untouched.
    button_probe::answer_paths_with(Some(target_docx.clone()));
    s.update(|e, w, cx| e.save(&Save, w, cx));
    s.settle();
    assert!(s.with(|e, _| e.ask.is_some()), "T21: R4 notice shown on second ⌘S");
    s.update(|e, _, cx| e.answer_ask(true, cx));
    for _ in 0..40 {
        s.settle();
        if target_docx.exists() && s.with(|e, _| !e.is_dirty()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    button_probe::answer_paths_with(None);

    assert!(target_docx.exists(), "T21: sample.docx must be written");
    let docx_bytes = std::fs::read(&target_docx).unwrap();
    assert!(docx_bytes.starts_with(b"PK"), "T21: sample.docx must be an OOXML ZIP");
    assert_eq!(std::fs::read(&wpd_path).unwrap(), orig_bytes, "T20: original .wpd must remain byte-identical");
    assert_eq!(
        s.with(|e, _| e.file_name.as_ref().map(|n| n.to_string())).as_deref(),
        Some("sample.docx"),
        "T22: window adopts saved sample.docx name"
    );
    assert_eq!(
        s.with(|e, _| e.path.clone()).as_deref(),
        Some(target_docx.as_path()),
        "T22: window adopts saved sample.docx path"
    );

    // Saved DOCX contains PNG media from WPG 2.
    let zip = Archive::new(&docx_bytes).expect("open saved sample.docx");
    let has_png_media = zip
        .names()
        .into_iter()
        .any(|n| n.starts_with("word/media/") && n.ends_with(".png"));
    assert!(has_png_media, "T21: saved sample.docx must embed WPG 2 PNG under word/media/");
    drop(zip);

    // Subsequent ⌘S overwrites `sample.docx` directly without R4 notice or Save As dialog.
    let (p0_after, _) = s.paragraph(0);
    s.click_text(FlowPos::new(p0_after, 0));
    s.type_text("+");
    s.settle();
    button_probe::catch_save_as(true);
    s.update(|e, w, cx| e.save(&Save, w, cx));
    for _ in 0..30 {
        s.settle();
        if s.with(|e, _| !e.is_dirty()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    let save_as_count = button_probe::save_as_asks();
    button_probe::catch_save_as(false);
    assert_eq!(save_as_count, 0, "T22: second ⌘S must overwrite sample.docx without Save As");
    assert!(s.with(|e, _| e.ask.is_none()), "T22: second ⌘S must not show R4 notice");
    assert_eq!(std::fs::read(&wpd_path).unwrap(), orig_bytes, "T22: original .wpd still byte-identical");
    drop(s);

    // 4. Reopen saved `sample.docx` and verify edits, table, and image survived.
    let mut s_reopen = Scenario::start_view();
    open_desktop_file(&mut s_reopen, &target_docx);
    let (reopen_text, reopen_tables, reopen_pngs) = s_reopen.with(|e, _| {
        let flow = e.presentation().flow.as_ref().expect("reopened docx has flow");
        let tables = flow.body.iter().filter(|b| matches!(b, Block::Table(_))).count();
        let pngs = e.presentation().media.iter().filter(|m| m.data.starts_with(b"\x89PNG")).count();
        (collect_flow_text(&flow.body), tables, pngs)
    });
    assert!(reopen_text.contains("[EDITED]"), "T21: edit persisted in reopened sample.docx");
    assert!(reopen_text.contains("Verified"), "T21: table cell persisted in reopened sample.docx");
    assert_eq!(reopen_tables, 1, "T21: table count preserved on reopen");
    assert!(reopen_pngs >= 1, "T21: embedded PNG preserved on reopen");
    drop(s_reopen);

    // 5. `.wp6` extension opens as editable document; ⌘⇧S (SaveAs) shows no R4 notice (D6) and proposes `note.docx`.
    let mut s_wp6 = Scenario::start_view();
    open_desktop_file(&mut s_wp6, &wp6_path);
    assert_eq!(s_wp6.with(|e, _| e.kind()), Kind::Document, "T30: .wp6 opens in document editor");
    assert_eq!(
        s_wp6.with(|e, _| e.file_name.as_ref().map(|n| n.to_string())).as_deref(),
        Some("note.wp6")
    );
    button_probe::catch_save_as(true);
    s_wp6.update(|e, w, cx| e.save_as(&SaveAs, w, cx));
    s_wp6.settle();
    let wp6_asks = button_probe::save_as_asks();
    button_probe::catch_save_as(false);
    assert_eq!(wp6_asks, 1, "T21: ⌘⇧S on .wp6 opens Save As directly");
    assert!(s_wp6.with(|e, _| e.ask.is_none()), "T21: ⌘⇧S on .wp6 skips R4 notice");
    assert_eq!(s_wp6.with(|e, _| e.save_dialog_name().to_string()), "note.docx");
    drop(s_wp6);

    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// T12, T13, T31, T40 & K0214 multi-tab: read-only, multi-tab with .xlsx, error UI
// ---------------------------------------------------------------------------

fn t12_t31_t40_multitab_readonly_and_errors() {
    let dir = temp_dir("multitab-errors");
    let wpd_path = dir.join("doc.wpd");
    let xlsx_path = dir.join("sheet.xlsx");
    let enc_path = dir.join("encrypted.wpd");
    let wp5_path = dir.join("legacy5.wpd");
    let bad_path = dir.join("corrupt.wpd");

    std::fs::write(&wpd_path, rich_sample_wpd()).unwrap();
    std::fs::copy(repo_root().join("test/editing/xlsx-sales.xlsx"), &xlsx_path).unwrap();
    std::fs::write(&enc_path, encrypted_wpd()).unwrap();
    std::fs::write(&wp5_path, wp5_legacy_wpd()).unwrap();
    std::fs::write(&bad_path, corrupt_wpd()).unwrap();

    // 1. K0214 multi-tab coexistence: `.wpd` + `.xlsx` in one window, switch back and forth cleanly.
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s_tabs = Scenario::start_view();
    s_tabs.size(1200., 800.);
    open_desktop_file(&mut s_tabs, &wpd_path);
    assert_eq!(s_tabs.with(|e, _| (e.tab_count(), e.kind())), (1, Kind::Document));

    // Edit .wpd tab slightly so tab 0 is not replaced in-place, then open .xlsx in tab 1.
    let (p0, _) = s_tabs.paragraph(0);
    s_tabs.click_text(FlowPos::new(p0, 0));
    s_tabs.type_text("A");
    s_tabs.settle();

    s_tabs.update({
        let p = xlsx_path.clone();
        move |e, w, cx| e.open_path_or_raise(p, w, cx)
    });
    for _ in 0..80 {
        s_tabs.settle();
        if s_tabs.with(|e, _| e.tab_count() == 2 && !e.loading && e.kind() == Kind::Workbook) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    assert_eq!(s_tabs.with(|e, _| (e.tab_count(), e.active_tab_index(), e.kind())), (2, 1, Kind::Workbook));
    s_tabs.update(|e, w, cx| e.select_tab(0, w, cx));
    s_tabs.settle();
    assert_eq!(s_tabs.with(|e, _| (e.active_tab_index(), e.kind())), (0, Kind::Document));
    assert_eq!(s_tabs.with(|e, _| e.file_name.as_ref().map(|n| n.to_string())).as_deref(), Some("doc.wpd"));
    s_tabs.update(|e, w, cx| e.select_tab(1, w, cx));
    s_tabs.settle();
    assert_eq!(s_tabs.with(|e, _| (e.active_tab_index(), e.kind())), (1, Kind::Workbook));
    drop(s_tabs);
    crate::shell::settings::remove(MULTIPLE_FILES_KEY);

    // 2. T31: Read-only mode (`--read-only` equivalent on opened `.wpd`) blocks edits while keeping content readable.
    let mut s_ro = Scenario::start_view();
    open_desktop_file(&mut s_ro, &wpd_path);
    let before_text = s_ro.with(|e, _| collect_flow_text(&e.presentation().flow.as_ref().unwrap().body));
    s_ro.update(|e, _, cx| {
        e.read_only = true;
        e.document.set_read_only(true);
        cx.notify();
    });
    s_ro.settle();
    assert!(s_ro.with(|e, _| e.is_read_only()), "T31: read-only flag active");
    s_ro.type_text("SHOULD-NOT-INSERT");
    s_ro.settle();
    let after_text = s_ro.with(|e, _| collect_flow_text(&e.presentation().flow.as_ref().unwrap().body));
    assert_eq!(before_text, after_text, "T31: read-only .wpd rejects edits");
    assert!(!s_ro.with(|e, _| e.is_dirty()), "T31: read-only .wpd remains clean");
    drop(s_ro);

    // 3. T12 / T13 / T40: Encrypted, WP 5.x, and corrupt `.wpd` show factual error UI without panic.
    let expected_enc = crate::shell::i18n::text("_shell.wpd-encrypted").to_string();
    let expected_wp5 = crate::shell::i18n::text("_shell.wpd-unsupported-version").to_string();

    for (label, path, must_contain) in [
        ("T12 encrypted", &enc_path, expected_enc.as_str()),
        ("T13 WP 5.x", &wp5_path, expected_wp5.as_str()),
        ("T40 corrupt", &bad_path, "corrupt.wpd"),
    ] {
        let mut s_err = Scenario::start_view();
        let (ask_msg, status_msg) = open_desktop_expect_error(&mut s_err, path);
        let combined = format!("{} | {}", ask_msg.as_deref().unwrap_or(""), status_msg.as_deref().unwrap_or(""));
        assert!(
            ask_msg.is_some() && status_msg.is_some(),
            "{label}: open failure must show both alert dialog and status message, got: {combined}"
        );
        assert!(
            combined.contains(must_contain),
            "{label}: expected error message containing {:?}, got: {combined}",
            must_contain
        );
        drop(s_err);
    }

    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// T33: Headless PDF export from `.wpd` via `read_file_staged` + `export::export`
// ---------------------------------------------------------------------------

fn t33_export_pdf_from_wpd() {
    #[cfg(headless_export)]
    {
        let dir = temp_dir("export-pdf");
        let wpd_path = dir.join("export-sample.wpd");
        std::fs::write(&wpd_path, rich_sample_wpd()).unwrap();

        let loaded =
            crate::shell::read_file::read_file_staged(&wpd_path).expect("T33: read_file_staged(.wpd)");
        assert!(loaded.presentation.flow.is_some(), "T33: .wpd opens as flow document");

        let options = crate::export::Options {
            format: crate::export::Format::Pdf,
            out_dir: dir.clone(),
            name: "export-sample".into(),
            width: 1920,
            slides: Vec::new(),
            layout: false,
            file_name: Some("export-sample.wpd".into()),
            print_backgrounds: true,
            print_hidden_text: false,
            print_markup: true,
            color: Default::default(),
            handout: None,
            frame: false,
            handout_landscape: false,
            dpi: 0,
            paper: None,
            fit_paper: true,
            notes_pages: false,
            outline_pages: false,
            notes_source: None,
            pdfa: None,
            handout_marks: Default::default(), markup_view: Default::default(),
        };

        let presentation = loaded.presentation;
        let handle = std::thread::Builder::new()
            .name("issue377-t33-pdf".into())
            .spawn(move || crate::export::export(presentation, &options))
            .expect("spawn export thread");
        handle
            .join()
            .expect("export thread panicked")
            .expect("T33: export::export(Pdf) from .wpd failed");

        let pdf_path = dir.join("export-sample.pdf");
        let pdf_bytes = std::fs::read(&pdf_path).expect("T33: exported PDF must exist");
        assert!(pdf_bytes.starts_with(b"%PDF-"), "T33: valid PDF header");
        assert!(pdf_bytes.len() > 1024, "T33: non-trivial PDF size ({} bytes)", pdf_bytes.len());
        let has_page = pdf_bytes.windows(10).any(|w| w == b"/Type/Page") || pdf_bytes.windows(11).any(|w| w == b"/Type /Page");
        let has_font = pdf_bytes.windows(5).any(|w| w == b"/Font");
        let has_image = pdf_bytes.windows(14).any(|w| w == b"/Subtype/Image") || pdf_bytes.windows(15).any(|w| w == b"/Subtype /Image");
        assert!(has_page, "T33: PDF contains /Type/Page");
        assert!(has_font, "T33: PDF contains /Font (vector text)");
        assert!(has_image, "T33: PDF contains /Subtype/Image (WPG 2 graphic)");
        let reopened_pdf = crate::shell::fixed_layout::open_any("export-sample.pdf", pdf_bytes)
            .expect("T33: exported PDF opens cleanly via fixed_layout::open_any");
        assert!(!reopened_pdf.presentation.slides.is_empty(), "T33: exported PDF has at least 1 page");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
