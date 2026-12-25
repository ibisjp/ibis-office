// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #246, the rest (`tasks/doc/test-design/issue-246-rest.md`, T01-T33): the four parts of the proposal the screens did not reach yet.
//! - F1: the document screen writes the document back to an HL7 FHIR R4 Bundle (JSON): ファイル > 書き出し > `docx.export-fhir-json`.
//! - F2: the spreadsheet screen names the codes of an opened receipt (RECEIPTC.UKE) from a master CSV the user chooses: データ > `xlsx.apply-medical-master`.
//! - F3: the spreadsheet screen checks medical data for dates written in the Japanese era and names written with variant characters: 校閲 > `xlsx.medical-data-check`.
//! - F4: the medical image (DICOM) dialog reads a declarative anonymization profile (JSON): the dialog's button `dicom-load-profile`.
//!
//! The test designer wrote these before the implementation, from the requirements only.

use std::path::{Path, PathBuf};

use ibis_doc_model::{Block, CellEdit, CellInput, CellValue, Command, FlowRunKind, ShapeKind, SheetCommand};
use serde_json::Value;

use super::Scenario;
use super::dicom_dialog::GRAY;
use crate::shell::chrome::{MenuEntry, MenuId};
use crate::shell::i18n::{self, Language};
use crate::shell::scenario::button_probe as buttons;
use crate::shell::scenario::{repo_root, write_input};
use crate::docx::ext::*;
use crate::xlsx::ext::*;
use crate::xlsx::scenarios::SheetSteps;

/// The ids the design fixes (`issue-246-rest.md` 3 節): the menu lines and the dialog's button.
const EXPORT_FHIR: &str = "docx.export-fhir-json";
const APPLY_MASTER: &str = "xlsx.apply-medical-master";
const MEDICAL_CHECK: &str = "xlsx.medical-data-check";
const LOAD_PROFILE: &str = "dicom-load-profile";

const FHIR_FIXTURE: &str = "crates/ibis-formats/tests/fixtures/synthetic_fhir_3doc6info.json";
const UKE_FIXTURE: &str = "crates/ibis-formats/tests/fixtures/synthetic_receiptc.uke";
const DOCX: &str = "test/editing/docx-report.docx";
const XLSX: &str = "test/editing/xlsx-sales.xlsx";
const PPTX: &str = "test/editing/pptx-plan.pptx";

/// The DPC E/F file of `ibis_formats::dpc`'s own test (synthetic).
const DPC_EF: &str = "\
施設コード\tデータ識別番号\t退院年月日\t入院年月日\tデータ区分\t順序番号\tレセプト電算処理システム用コード\t診療明細名称\t行為点数\t行為回数\t実施年月日
0123456\t0000123456\t20261110\t20261101\t11\t001\t111000110\t初診料\t291\t1\t20261101
0123456\t0000123456\t20261110\t20261101\t21\t002\t620000001\tテスト錠１０ｍｇ\t33\t3\t20261102
";

/// Every scenario of the design.
pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue246_t01_fhir_export_is_a_line_of_the_document_screens_export_only", t01_fhir_export_entry),
        ("shell::issue246_t02_fhir_export_writes_every_resource_of_the_opened_bundle", t02_fhir_export_every_resource),
        ("shell::issue246_t03_fhir_export_writes_the_edits_of_the_document_back", t03_fhir_export_edits),
        ("shell::issue246_t04_the_exported_bundle_opens_as_the_same_document", t04_fhir_export_round_trip),
        ("shell::issue246_t05_fhir_export_does_not_change_the_document", t05_fhir_export_no_change),
        ("shell::issue246_t06_fhir_export_of_an_ordinary_and_an_empty_document", t06_fhir_export_edges),
        ("shell::issue246_t07_fhir_export_on_the_english_screen", t07_fhir_export_english),
        ("shell::issue246_t08_a_fhir_export_that_cannot_write_is_told", t08_fhir_export_failure),
        ("shell::issue246_t09_master_is_a_data_line_of_the_spreadsheet_screen_only", t09_master_entry),
        ("shell::issue246_t10_master_names_every_kind_of_code_and_touches_nothing_else", t10_master_names),
        ("shell::issue246_t11_master_in_shift_jis_with_bom_and_tab_separated", t11_master_encodings),
        ("shell::issue246_t12_a_second_master_adds_names_and_the_later_one_wins", t12_master_two),
        ("shell::issue246_t13_master_undo_redo_save_and_reopen", t13_master_undo_save),
        ("shell::issue246_t14_master_edges_empty_one_column_exact_code_and_cancel", t14_master_edges),
        ("shell::issue246_t15_master_on_a_workbook_that_is_no_receipt", t15_master_not_receipt),
        ("shell::issue246_t16_medical_check_is_a_review_line_of_the_spreadsheet_screen_only", t16_check_entry),
        ("shell::issue246_t17_medical_check_finds_every_era_date_and_no_look_alike", t17_check_era_dates),
        ("shell::issue246_t18_medical_check_finds_names_written_with_variant_characters", t18_check_variants),
        ("shell::issue246_t19_medical_check_looks_at_every_sheet", t19_check_every_sheet),
        ("shell::issue246_t19b_medical_check_looks_at_hidden_sheets_and_says_so", t19b_check_hidden_sheet),
        ("shell::issue246_t20_medical_check_changes_nothing", t20_check_no_change),
        ("shell::issue246_t21_medical_check_of_an_empty_a_receipt_and_a_dpc_workbook", t21_check_edges),
        ("shell::issue246_t22_medical_check_takes_the_cell_being_typed", t22_check_editing),
        ("shell::issue246_t23_medical_check_pairwise", t23_check_pairwise),
        ("shell::issue246_t24_profile_button_on_the_three_screens_asks_for_json", t24_profile_entry),
        ("shell::issue246_t25_a_full_profile_sets_dates_tags_and_areas", t25_profile_full),
        ("shell::issue246_t26_a_profile_leaves_what_it_does_not_name", t26_profile_keeps),
        ("shell::issue246_t27_loading_a_profile_is_one_step_of_the_dialogs_undo", t27_profile_undo),
        ("shell::issue246_t28_insert_after_a_profile_blacks_out_its_areas", t28_profile_insert),
        ("shell::issue246_t29_a_wrong_profile_is_told_and_changes_nothing", t29_profile_errors),
        ("shell::issue246_t30_profile_areas_outside_the_picture", t30_profile_outside),
        ("shell::issue246_t31_cancelling_the_profile_choice_changes_nothing", t31_profile_cancel),
        ("shell::issue246_t32_profile_pairwise_screens_profiles_and_areas", t32_profile_pairwise),
        ("shell::issue246_t33_profile_on_the_real_dicom_of_the_issue", t33_profile_real_file),
    ]
}

// ───────────────────────────── common helpers ─────────────────────────────

/// Where the menu item `id` is: its top menu and the ids of the submenus on the way.
fn place_of(s: &mut Scenario, id: &str) -> Option<(MenuId, Vec<String>)> {
    fn find(entries: &[MenuEntry], id: &str, path: &mut Vec<String>) -> bool {
        for e in entries {
            match e {
                MenuEntry::Item(i) if i.id == id => return true,
                MenuEntry::Submenu(sub) => {
                    path.push(sub.id.to_string());
                    if find(&sub.items, id, path) {
                        return true;
                    }
                    path.pop();
                }
                _ => {}
            }
        }
        false
    }
    s.with(|e, _| {
        for (menu, entries) in &e.menu_bar_menus().menus {
            let mut path = Vec::new();
            if find(entries, id, &mut path) {
                return Some((*menu, path));
            }
        }
        None
    })
}

/// The menu line's words (in the screen's language) end with "…": it asks for a file or shows more before it acts.
fn check_label(id: &str, must_hold: &str) {
    let label = i18n::text(id).to_string();
    assert_ne!(label, id, "{id}: the line has words in the tables");
    assert!(label.ends_with('…'), "{id}: the line asks for more, so it ends with …: {label}");
    if !must_hold.is_empty() {
        assert!(label.contains(must_hold), "{id}: {label} says {must_hold}");
    }
}

/// A message box (alert or question) is shown now.
fn told(s: &mut Scenario) -> bool {
    s.with(|e, _| e.alert.is_some() || e.ask.is_some())
}

/// The message box's words, if one is shown.
fn told_text(s: &mut Scenario) -> String {
    s.with(|e, _| {
        if let Some((title, message)) = &e.alert {
            return format!("{title}\n{message}");
        }
        e.ask.as_ref().map(|a| format!("{}\n{}", a.title, a.message)).unwrap_or_default()
    })
}

fn close_told(s: &mut Scenario) {
    s.update(|e, _, cx| {
        if e.alert.is_some() {
            e.dismiss_alert(cx);
        }
        if e.ask.is_some() {
            e.answer_ask(false, cx);
        }
    });
    s.settle();
}

/// The characters the painted words of these tests may be made of.
fn candidates(extra: &str) -> String {
    let mut c: String = ('A'..='Z').chain('a'..='z').chain('0'..='9').collect();
    c.push_str("!:,.()/-_ 　");
    c.push_str(extra);
    c
}

/// Every text the windows show now (runs that are not wholly outside their clip), one per line: what the user can read, whether a message box or a pane shows it.
fn shown_text(s: &mut Scenario, extra: &str) -> String {
    s.settle();
    s.ui_painted_runs(&candidates(extra)).into_iter().filter(|r| !r.hidden).map(|r| r.text).collect::<Vec<_>>().join("\n")
}

/// Every text the user can read now, the message box's words and the painted ones together.
fn readable(s: &mut Scenario, extra: &str) -> String {
    format!("{}\n{}", told_text(s), shown_text(s, extra))
}

/// Answer the file dialogs that ask where to write with `path` while it lives; the next scenario gets the real dialog again.
struct AnswerPaths;
impl AnswerPaths {
    fn with(path: PathBuf) -> Self {
        buttons::answer_paths_with(Some(path));
        Self
    }
}
impl Drop for AnswerPaths {
    fn drop(&mut self) {
        buttons::answer_paths_with(None);
    }
}

/// The screen's language is Japanese again at the end (a test that switched it).
struct JapaneseAgain;
impl Drop for JapaneseAgain {
    fn drop(&mut self) {
        i18n::show(Language::Japanese);
    }
}

/// `path` (under the repository's root) as the relative path `Scenario::open` takes.
fn relative(path: &Path) -> String {
    path.strip_prefix(repo_root()).expect("under the repository").to_string_lossy().replace('\\', "/")
}

/// A file of the test's own under `target/scenario-input/issue246/`, as a path `Scenario::open` takes.
fn input_file(name: &str, bytes: &[u8]) -> String {
    let path = repo_root().join("target/scenario-input/issue246").join(name);
    write_input(&path, bytes).expect("the test's input file");
    relative(&path)
}

/// Write `bytes` in the scenario's folder and answer the open-file dialog that is waiting with it, keeping the dialog's options.
fn answer_open(s: &mut Scenario, name: &str, bytes: &[u8]) -> Option<gpui_kit::PathPromptOptions> {
    let path = s.dir().join(name);
    std::fs::write(&path, bytes).expect("the file to choose");
    assert!(s.did_prompt_for_paths(), "a file dialog asks for {name}");
    let mut seen = None;
    s.respond_path_prompt(|options| {
        seen = Some(options.clone());
        Some(vec![path])
    });
    s.settle();
    seen
}

fn filters_name(options: &gpui_kit::PathPromptOptions, extension: &str) -> bool {
    options.filters.iter().any(|f| f.extensions.iter().any(|e| e.eq_ignore_ascii_case(extension)))
}

// ───────────────────────────── F1: DOCX → FHIR ─────────────────────────────

fn original_bundle() -> Value {
    let text = std::fs::read_to_string(repo_root().join(FHIR_FIXTURE)).expect("the FHIR fixture");
    serde_json::from_str(&text).expect("the fixture is JSON")
}

fn resources(bundle: &Value) -> Vec<Value> {
    bundle.get("entry").and_then(Value::as_array).map(|a| a.iter().filter_map(|e| e.get("resource").cloned()).collect()).unwrap_or_default()
}

fn of_type(bundle: &Value, kind: &str) -> Vec<Value> {
    resources(bundle).into_iter().filter(|r| r.get("resourceType").and_then(Value::as_str) == Some(kind)).collect()
}

/// Export the open document through the menu line to `name` in the scenario's folder and read the JSON written.
fn export_fhir(s: &mut Scenario, name: &str) -> Value {
    let out = s.dir().join(name);
    let _ = std::fs::remove_file(&out);
    {
        let _answer = AnswerPaths::with(out.clone());
        s.menu(EXPORT_FHIR);
        s.settle();
    }
    assert!(!told(s), "the export says nothing went wrong: {}", told_text(s));
    let text = std::fs::read_to_string(&out).unwrap_or_else(|e| panic!("the export wrote {}: {e}", out.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("the export is JSON: {e}\n{text}"))
}

fn assert_is_document_bundle(bundle: &Value, what: &str) {
    assert_eq!(bundle.get("resourceType").and_then(Value::as_str), Some("Bundle"), "{what}: a Bundle");
    assert_eq!(bundle.get("type").and_then(Value::as_str), Some("document"), "{what}: of type document");
    let first = resources(bundle).into_iter().next().expect("a document Bundle has entries");
    assert_eq!(first.get("resourceType").and_then(Value::as_str), Some("Composition"), "{what}: a document Bundle starts with its Composition (FHIR R4 Bundle.type=document)");
}

/// The 7 kinds of resource the fixture has, each as many times as the fixture has it.
const KINDS: [&str; 7] = ["Composition", "Patient", "Organization", "Condition", "AllergyIntolerance", "Observation", "MedicationRequest"];

fn assert_every_kind(written: &Value, what: &str) {
    let original = original_bundle();
    for kind in KINDS {
        assert_eq!(of_type(written, kind).len(), of_type(&original, kind).len(), "{what}: every {kind} of the opened Bundle is written back");
    }
}

/// Every string in `v` (all depths), for "the value is somewhere in the resource".
fn strings(v: &Value) -> Vec<String> {
    let mut out = Vec::new();
    fn walk(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::String(s) => out.push(s.clone()),
            Value::Number(n) => out.push(n.to_string()),
            Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            Value::Object(o) => o.values().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    walk(v, &mut out);
    out
}

fn holds(resource: &Value, text: &str) -> bool {
    strings(resource).iter().any(|s| s.contains(text))
}

/// The texts of the document's paragraphs and table cells, in order.
fn flow_texts(s: &mut Scenario) -> Vec<String> {
    fn collect(blocks: &[Block], out: &mut Vec<String>) {
        for b in blocks {
            match b {
                Block::Paragraph(p) => {
                    let t: String = p.runs.iter().filter_map(|r| if let FlowRunKind::Text(t) = &r.kind { Some(t.as_str()) } else { None }).collect();
                    if !t.trim().is_empty() {
                        out.push(t.trim().to_string());
                    }
                }
                Block::Table(t) => {
                    for row in &t.rows {
                        for cell in &row.cells {
                            collect(&cell.blocks, out);
                        }
                    }
                }
            }
        }
    }
    s.with(|e, _| {
        let mut out = Vec::new();
        if let Some(flow) = e.presentation().flow.as_ref() {
            collect(&flow.body, &mut out);
        }
        out
    })
}

/// T01 (R1): 書き出し of the document screen has the line; the spreadsheet and presentation screens have none.
fn t01_fhir_export_entry() {
    let mut s = Scenario::open(DOCX);
    let place = place_of(&mut s, EXPORT_FHIR);
    assert_eq!(place.as_ref().map(|(m, p)| (*m, p.clone())), Some((MenuId::File, vec!["file.export".to_string()])), "T01: ファイル > 書き出し has {EXPORT_FHIR}: {place:?}");
    check_label(EXPORT_FHIR, "FHIR");
    // One scenario at a time: the first is dropped before the other screens are opened.
    drop(s);
    for file in [XLSX, PPTX] {
        let mut s = Scenario::open(file);
        assert!(place_of(&mut s, EXPORT_FHIR).is_none(), "T01: {file}: only the document screen writes a FHIR Bundle");
    }
}

/// T02 (R2, data): the Bundle opened as a document is written back with every resource and its values.
fn t02_fhir_export_every_resource() {
    let mut s = Scenario::open(FHIR_FIXTURE);
    assert!(s.with(|e, _| e.presentation().flow.is_some()), "the FHIR Bundle opens on the document screen");
    let written = export_fhir(&mut s, "t02.json");
    assert_is_document_bundle(&written, "T02");
    assert_every_kind(&written, "T02");
    let composition = &of_type(&written, "Composition")[0];
    assert_eq!(composition.get("title").and_then(Value::as_str), Some("診療情報提供書（テストサンプル）"), "T02: the title");
    let patient = &of_type(&written, "Patient")[0];
    for value in ["山田 太郎", "00012345", "male", "1970-05-12"] {
        assert!(holds(patient, value), "T02: the Patient has {value} (the identifier keeps its leading zeros): {patient}");
    }
    assert!(of_type(&written, "Organization").iter().any(|o| holds(o, "テスト地域医療連携クリニック")), "T02: the Organization's name");
    let condition = &of_type(&written, "Condition")[0];
    assert!(holds(condition, "8830001") && holds(condition, "2型糖尿病"), "T02: the Condition's code and words: {condition}");
    assert!(of_type(&written, "AllergyIntolerance").iter().any(|a| holds(a, "ペニシリン")), "T02: the allergy");
    let observation = &of_type(&written, "Observation")[0];
    assert!(holds(observation, "3D045000001906202") && holds(observation, "HbA1c(NGSP)"), "T02: the Observation's code: {observation}");
    assert!(holds(observation, "6.8"), "T02: the Observation's value: {observation}");
    let medication = &of_type(&written, "MedicationRequest")[0];
    assert!(holds(medication, "620000001") && holds(medication, "メトホルミン塩酸塩錠"), "T02: the medication: {medication}");
}

/// T03 (R3): what was changed in the document (not saved) is what is written.
fn t03_fhir_export_edits() {
    let mut s = Scenario::open(FHIR_FIXTURE);
    for (from, to) in [("山田 太郎", "佐藤 花子"), ("2型糖尿病", "高血圧症"), ("診療情報提供書（テストサンプル）", "退院時サマリー（テスト）")] {
        let n = s.update(|e, _, cx| e.replace_all(from, to, cx));
        assert!(n >= 1, "{from} is in the document");
    }
    let written = export_fhir(&mut s, "t03.json");
    assert!(holds(&of_type(&written, "Patient")[0], "佐藤 花子"), "T03: the changed name");
    assert!(of_type(&written, "Condition").iter().any(|c| holds(c, "高血圧症")), "T03: the changed condition");
    assert_eq!(of_type(&written, "Composition")[0].get("title").and_then(Value::as_str), Some("退院時サマリー（テスト）"), "T03: the changed title");
    assert!(!strings(&written).iter().any(|t| t.contains("山田 太郎")), "T03: the old name is nowhere");
}

/// T04 (R4): the Bundle written opens again as the same document.
fn t04_fhir_export_round_trip() {
    let mut s = Scenario::open(FHIR_FIXTURE);
    let before = flow_texts(&mut s);
    export_fhir(&mut s, "t04.json");
    let path = s.dir().join("t04.json");
    drop(s);
    let mut again = Scenario::open(&relative(&path));
    assert!(again.with(|e, _| e.presentation().flow.is_some()), "T04: the written Bundle opens on the document screen");
    assert_eq!(flow_texts(&mut again), before, "T04: open → export → open shows the same words");
}

/// T05 (R5): the export leaves the document as it was.
fn t05_fhir_export_no_change() {
    let mut s = Scenario::open(FHIR_FIXTURE);
    let state = |s: &mut Scenario| s.with(|e, _| (e.document.undo_len(), e.document.is_dirty(), e.path.clone(), e.file_name.clone()));
    let before = state(&mut s);
    let texts = flow_texts(&mut s);
    export_fhir(&mut s, "t05.json");
    assert_eq!(state(&mut s), before, "T05: no undo step, no change mark, the window's file and name stay");
    assert_eq!(flow_texts(&mut s), texts, "T05: the words stay");
}

/// T06 (R6): a document that was no FHIR Bundle, and an empty one, still give a valid document Bundle (its Composition only).
fn t06_fhir_export_edges() {
    let mut s = Scenario::open(DOCX);
    let written = export_fhir(&mut s, "t06-ordinary.json");
    assert_is_document_bundle(&written, "T06 ordinary");
    assert!(of_type(&written, "Patient").is_empty() && of_type(&written, "Condition").is_empty(), "T06: an ordinary document has no patient or condition");
    drop(s);
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let written = export_fhir(&mut s, "t06-empty.json");
    assert_is_document_bundle(&written, "T06 empty");
    assert_eq!(resources(&written).len(), 1, "T06: an empty document is its Composition alone: {written}");
}

/// T07 (R7): opened and exported with the screen in English (the headings are English).
fn t07_fhir_export_english() {
    let _again = JapaneseAgain;
    i18n::show(Language::English);
    let mut s = Scenario::open(FHIR_FIXTURE);
    let written = export_fhir(&mut s, "t07.json");
    assert_is_document_bundle(&written, "T07");
    assert_every_kind(&written, "T07");
    assert!(holds(&of_type(&written, "Patient")[0], "山田 太郎"), "T07: the name");
}

/// T08 (R8): a place that cannot be written is told in a message box; the document is as it was.
fn t08_fhir_export_failure() {
    let mut s = Scenario::open(FHIR_FIXTURE);
    let dirty = s.with(|e, _| (e.document.undo_len(), e.document.is_dirty()));
    let folder = s.dir().join("t08-a-folder.json");
    std::fs::create_dir_all(&folder).unwrap();
    {
        let _answer = AnswerPaths::with(folder);
        s.menu(EXPORT_FHIR);
        s.settle();
    }
    assert!(told(&mut s), "T08: the failure is told");
    assert_eq!(s.with(|e, _| (e.document.undo_len(), e.document.is_dirty())), dirty, "T08: the document is as it was");
}

// ───────────────────────────── F2: receipt master ─────────────────────────────

/// The cells (row, column, text) of sheet `index`.
fn sheet_cells(s: &mut Scenario, index: usize) -> Vec<(u32, u32, String)> {
    s.with(|e, _| {
        e.presentation()
            .slides
            .get(index)
            .and_then(|slide| {
                slide.shapes.iter().find_map(|sh| match &sh.kind {
                    ShapeKind::Sheet(sheet) => Some(sheet.cells.iter().map(|c| (c.row, c.column, c.text.clone())).collect()),
                    _ => None,
                })
            })
            .unwrap_or_default()
    })
}

fn cell(cells: &[(u32, u32, String)], row: u32, column: u32) -> Option<String> {
    cells.iter().find(|(r, c, _)| *r == row && *c == column).map(|(_, _, t)| t.clone()).filter(|t| !t.is_empty())
}

fn sheet_name(s: &mut Scenario, index: usize) -> String {
    s.with(|e, _| e.presentation().workbook.as_ref().and_then(|w| w.sheets.get(index)).map(|x| x.name.clone()).unwrap_or_default())
}

/// The receipt's detail sheet: column E (4) the code, F (5) the master's name, G (6) the points. Rows (0 is the header): 1 IR, 2 RE, 3 HO, 4 SY, 5 SI, 6 IY, 7 CO, 8 GO.
const CODE: u32 = 4;
const NAME: u32 = 5;
const POINTS: u32 = 6;
/// The rows with a code and the code (the fixture's), one of each kind of record that has one.
const CODED: [(u32, &str); 6] = [(1, "0123456"), (3, "06130012"), (4, "8830001"), (5, "111000110"), (6, "620000001"), (7, "810000001")];

const MASTER: &str = "コード,名称,点数\n0123456,テスト診療所（マスター）,\n06130012,テスト保険者,\n8830001,急性上気道炎（マスター）,\n111000110,初診料,999\n620000001,テスト錠１０ｍｇ,1\n810000001,経過観察コメント,\n";
const MASTER_NAMES: [&str; 6] = ["テスト診療所（マスター）", "テスト保険者", "急性上気道炎（マスター）", "初診料", "テスト錠１０ｍｇ", "経過観察コメント"];

/// Choose 診療報酬マスター… and answer its file dialog with `bytes`; the dialog's options.
fn apply_master(s: &mut Scenario, name: &str, bytes: &[u8]) -> Option<gpui_kit::PathPromptOptions> {
    s.menu(APPLY_MASTER);
    s.settle();
    answer_open(s, name, bytes)
}

/// T09 (R9): データ of the spreadsheet screen has the line; it asks for a CSV or TSV file; the other screens have none.
fn t09_master_entry() {
    let mut s = Scenario::open(UKE_FIXTURE);
    let place = place_of(&mut s, APPLY_MASTER);
    assert_eq!(place.as_ref().map(|(m, _)| *m), Some(MenuId::Data), "T09: データ has {APPLY_MASTER}: {place:?}");
    check_label(APPLY_MASTER, "");
    let options = apply_master(&mut s, "t09.csv", MASTER.as_bytes()).expect("the dialog's options");
    assert!(filters_name(&options, "csv") && filters_name(&options, "tsv"), "T09: the dialog shows CSV and TSV files: {:?}", options.filters);
    // One scenario at a time: the first is dropped before the other screens are opened.
    drop(s);
    for file in [DOCX, PPTX] {
        let mut s = Scenario::open(file);
        assert!(place_of(&mut s, APPLY_MASTER).is_none(), "T09: {file}: no receipt master on this screen");
    }
}

/// T10 (R10, data): every kind of code is named; the codes, the points and the summary sheet stay; one undo step.
fn t10_master_names() {
    let mut s = Scenario::open(UKE_FIXTURE);
    let detail = sheet_cells(&mut s, 0);
    let summary = sheet_cells(&mut s, 1);
    let undo = s.with(|e, _| e.document.undo_len());
    apply_master(&mut s, "t10.csv", MASTER.as_bytes());
    let after = sheet_cells(&mut s, 0);
    for ((row, code), name) in CODED.iter().zip(MASTER_NAMES) {
        assert_eq!(cell(&after, *row, NAME).as_deref(), Some(name), "T10: row {row} ({code}) is named from the master");
        assert_eq!(cell(&after, *row, CODE).as_deref(), Some(*code), "T10: row {row}: the code keeps its leading zeros");
    }
    for row in 0..=8 {
        assert_eq!(cell(&after, row, POINTS), cell(&detail, row, POINTS), "T10: row {row}: the points are the receipt's, not the master's");
    }
    let untouched: Vec<_> = detail.iter().filter(|(_, c, _)| *c != NAME).cloned().collect();
    let still: Vec<_> = after.iter().filter(|(_, c, _)| *c != NAME).cloned().collect();
    assert_eq!(still, untouched, "T10: only the name column changes");
    assert_eq!(sheet_cells(&mut s, 1), summary, "T10: the summary sheet stays");
    assert_eq!(s.with(|e, _| e.document.undo_len()), undo + 1, "T10: one undo step");
}

/// T11 (R11): the master in Shift_JIS, in UTF-8 with a BOM, and separated by tabs.
fn t11_master_encodings() {
    let tsv = MASTER.replace(',', "\t");
    let cases: [(&str, Vec<u8>); 3] = [
        ("t11-sjis.csv", ibis_formats::csv::encode_sjis(MASTER)),
        ("t11-bom.csv", [b"\xEF\xBB\xBF".as_slice(), MASTER.as_bytes()].concat()),
        ("t11.tsv", tsv.into_bytes()),
    ];
    for (name, bytes) in cases {
        let mut s = Scenario::open(UKE_FIXTURE);
        apply_master(&mut s, name, &bytes);
        let after = sheet_cells(&mut s, 0);
        for ((row, _), want) in CODED.iter().zip(MASTER_NAMES) {
            assert_eq!(cell(&after, *row, NAME).as_deref(), Some(want), "T11 {name}: row {row}");
        }
    }
}

/// T12 (R12): masters come in several files (procedures, drugs, ...): a second one adds its names, a code in both takes the later one's, a third without those codes leaves them.
fn t12_master_two() {
    let mut s = Scenario::open(UKE_FIXTURE);
    apply_master(&mut s, "t12-a.csv", "111000110,初診料\n8830001,急性上気道炎\n".as_bytes());
    apply_master(&mut s, "t12-b.csv", "620000001,薬B\n111000110,初診料（改）\n".as_bytes());
    let after = sheet_cells(&mut s, 0);
    assert_eq!(cell(&after, 5, NAME).as_deref(), Some("初診料（改）"), "T12: the later master wins for a code in both");
    assert_eq!(cell(&after, 4, NAME).as_deref(), Some("急性上気道炎"), "T12: the earlier master's name of a code the later one lacks stays");
    assert_eq!(cell(&after, 6, NAME).as_deref(), Some("薬B"), "T12: the later master adds its names");
    apply_master(&mut s, "t12-c.csv", "999999999,ほか\n".as_bytes());
    let third = sheet_cells(&mut s, 0);
    assert_eq!((cell(&third, 4, NAME), cell(&third, 5, NAME), cell(&third, 6, NAME)), (cell(&after, 4, NAME), cell(&after, 5, NAME), cell(&after, 6, NAME)), "T12: a master without these codes leaves their names");
}

/// T13 (R13, R14): undo takes the names back, redo brings them, and they are saved and read again.
fn t13_master_undo_save() {
    let mut s = Scenario::open(UKE_FIXTURE);
    let before = sheet_cells(&mut s, 0);
    apply_master(&mut s, "t13.csv", MASTER.as_bytes());
    let applied = sheet_cells(&mut s, 0);
    s.update(|e, _, _| {
        e.document.undo();
    });
    s.settle();
    assert_eq!(sheet_cells(&mut s, 0), before, "T13: undo");
    s.update(|e, _, _| {
        e.document.redo();
    });
    s.settle();
    assert_eq!(sheet_cells(&mut s, 0), applied, "T13: redo");
    s.save_as("t13.xlsx");
    s.reload_saved();
    let reopened = sheet_cells(&mut s, 0);
    assert_eq!(cell(&reopened, 5, NAME).as_deref(), Some("初診料"), "T13: the names are saved");
    assert_eq!(cell(&reopened, 1, CODE).as_deref(), Some("0123456"), "T13: the code keeps its leading zero after saving");
}

/// T14 (R15): an empty master and one without names are told and change nothing; a code matches only as the same text; a code not in the master stays unnamed; cancel does nothing.
fn t14_master_edges() {
    for (name, bytes) in [("t14-empty.csv", Vec::new()), ("t14-one-column.csv", b"111000110\n620000001\n".to_vec())] {
        let mut s = Scenario::open(UKE_FIXTURE);
        let (before, undo) = (sheet_cells(&mut s, 0), s.with(|e, _| e.document.undo_len()));
        apply_master(&mut s, name, &bytes);
        assert!(told(&mut s), "T14 {name}: the user is told that no code could be named");
        assert_eq!((sheet_cells(&mut s, 0), s.with(|e, _| e.document.undo_len())), (before, undo), "T14 {name}: nothing changes, no undo step");
    }
    let mut s = Scenario::open(UKE_FIXTURE);
    apply_master(&mut s, "t14-exact.csv", "123456,短いコード\n111000110,初診料\n".as_bytes());
    let after = sheet_cells(&mut s, 0);
    assert_eq!(cell(&after, 1, NAME), None, "T14: 123456 is not 0123456 (codes are texts, not numbers)");
    assert_eq!(cell(&after, 6, NAME), None, "T14: a code not in the master stays unnamed");
    assert_eq!(cell(&after, 5, NAME).as_deref(), Some("初診料"));
    drop(s);
    let mut s = Scenario::open(UKE_FIXTURE);
    let before = sheet_cells(&mut s, 0);
    s.menu(APPLY_MASTER);
    s.settle();
    assert!(s.did_prompt_for_paths(), "T14: the file dialog");
    s.respond_path_prompt(|_| None);
    s.settle();
    assert!(!told(&mut s), "T14: cancel says nothing");
    assert_eq!(sheet_cells(&mut s, 0), before, "T14: cancel changes nothing");
}

/// T15 (R15): a workbook that is no receipt (an ordinary one, a DPC E/F one, whose names come from the file) is not changed: the line is disabled, or it says so before asking for a file.
fn t15_master_not_receipt() {
    let dpc = input_file("dpc-ef.txt", DPC_EF.as_bytes());
    for file in [XLSX.to_string(), dpc] {
        let mut s = Scenario::open(&file);
        let before: Vec<_> = (0..2).map(|i| sheet_cells(&mut s, i)).collect();
        let (enabled, _) = s.menu_state(APPLY_MASTER).unwrap_or_else(|| panic!("T15 {file}: the line is there (not hidden when it cannot be used)"));
        if enabled {
            s.menu(APPLY_MASTER);
            s.settle();
            let asked = s.did_prompt_for_paths();
            if asked {
                s.respond_path_prompt(|_| None);
                s.settle();
            }
            assert!(!asked, "T15 {file}: no file is asked for a workbook that is no receipt");
            assert!(told(&mut s), "T15 {file}: the user is told there is no receipt");
        }
        let after: Vec<_> = (0..2).map(|i| sheet_cells(&mut s, i)).collect();
        assert_eq!(after, before, "T15 {file}: nothing changes");
    }
}

// ───────────────────────────── F3: medical data check ─────────────────────────────

fn text_edit(row: u32, column: u32, text: &str) -> CellEdit {
    CellEdit { row, column, input: CellInput::Value(CellValue::Text(text.to_string())) }
}

fn set_texts(s: &mut Scenario, sheet: usize, edits: Vec<CellEdit>) {
    s.update(move |e, _, cx| {
        let sheet = e.presentation().slides[sheet].id;
        e.run_sheet(vec![Command::Sheet(SheetCommand::SetCells { sheet, edits })], cx)
    });
    s.settle();
}

/// The Excel reference of row/column (0-based): `A2`.
fn reference(row: u32, column: u32) -> String {
    let mut name = String::new();
    let mut c = column + 1;
    while c > 0 {
        name.insert(0, (b'A' + ((c - 1) % 26) as u8) as char);
        c = (c - 1) / 26;
    }
    format!("{name}{}", row + 1)
}

/// Run the check and read what it shows: the message box's words or the pane's, as painted.
fn run_check(s: &mut Scenario, extra: &str) -> String {
    s.menu(MEDICAL_CHECK);
    s.settle();
    readable(s, extra)
}

/// A finding names its cell as Excel does: `シート名!A2`.
fn names_cell(shown: &str, sheet: &str, row: u32, column: u32) -> bool {
    shown.contains(&format!("{sheet}!{}", reference(row, column))) || shown.contains(&format!("'{sheet}'!{}", reference(row, column)))
}

const ERA_DATES: [&str; 7] = ["令和6年4月1日", "平成31年4月30日", "令和元年5月1日", "昭和55年4月1日", "R6.4.1", "H31.4.30", "S55/4/1"];
const NOT_ERA_DATES: [&str; 8] = ["H2O", "S100", "R2D2", "2024-04-01", "20240401", "令和の診療報酬改定", "平成", "昭和の日"];
/// Groups of one name written with variant characters (`ibis_doc_model::variant_clusters`, GJS basic edition), and names that are no such group.
const VARIANTS: [&str; 7] = ["髙橋 一郎", "高橋 一郎", "山﨑 花子", "山崎 花子", "渡邊 次郎", "渡邉 次郎", "渡辺 次郎"];
const NOT_VARIANTS: [&str; 3] = ["佐藤 三郎", "佐藤 三郎", "高田 四郎"];

fn words_of(list: &[&str]) -> String {
    list.concat()
}

/// T16 (R17): 校閲 of the spreadsheet screen has the line; the other screens have none.
fn t16_check_entry() {
    let mut s = Scenario::open(XLSX);
    let place = place_of(&mut s, MEDICAL_CHECK);
    assert_eq!(place.as_ref().map(|(m, _)| *m), Some(MenuId::Review), "T16: 校閲 has {MEDICAL_CHECK}: {place:?}");
    check_label(MEDICAL_CHECK, "");
    // One scenario at a time: the first is dropped before the other screens are opened.
    drop(s);
    for file in [DOCX, PPTX] {
        let mut s = Scenario::open(file);
        assert!(place_of(&mut s, MEDICAL_CHECK).is_none(), "T16: {file}: the check is the spreadsheet's");
    }
}

/// T17 (R18, data): every way of writing a date in the Japanese era is found and named by its cell; look-alikes are not.
fn t17_check_era_dates() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    let mut edits: Vec<CellEdit> = ERA_DATES.iter().enumerate().map(|(i, t)| text_edit(i as u32 + 1, 0, t)).collect();
    edits.extend(NOT_ERA_DATES.iter().enumerate().map(|(i, t)| text_edit(i as u32 + 1, 1, t)));
    set_texts(&mut s, 0, edits);
    let sheet = sheet_name(&mut s, 0);
    let shown = run_check(&mut s, &format!("{sheet}{}{}", words_of(&ERA_DATES), words_of(&NOT_ERA_DATES)));
    for (i, t) in ERA_DATES.iter().enumerate() {
        assert!(names_cell(&shown, &sheet, i as u32 + 1, 0), "T17: {t} (A{}) is found:\n{shown}", i + 2);
    }
    for (i, t) in NOT_ERA_DATES.iter().enumerate() {
        assert!(!names_cell(&shown, &sheet, i as u32 + 1, 1), "T17: {t} (B{}) is no date in the era:\n{shown}", i + 2);
    }
}

/// T18 (R19, data): the names written with variant characters are found as groups; the same spelling twice and different names are not.
fn t18_check_variants() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    let mut edits: Vec<CellEdit> = VARIANTS.iter().enumerate().map(|(i, t)| text_edit(i as u32 + 1, 2, t)).collect();
    edits.extend(NOT_VARIANTS.iter().enumerate().map(|(i, t)| text_edit(i as u32 + 1 + VARIANTS.len() as u32, 2, t)));
    set_texts(&mut s, 0, edits);
    let sheet = sheet_name(&mut s, 0);
    let shown = run_check(&mut s, &format!("{sheet}{}{}", words_of(&VARIANTS), words_of(&NOT_VARIANTS)));
    for (i, t) in VARIANTS.iter().enumerate() {
        assert!(names_cell(&shown, &sheet, i as u32 + 1, 2), "T18: {t} (C{}) is in a group:\n{shown}", i + 2);
    }
    for (i, t) in NOT_VARIANTS.iter().enumerate() {
        let row = i as u32 + 1 + VARIANTS.len() as u32;
        assert!(!names_cell(&shown, &sheet, row, 2), "T18: {t} (C{}) is in no group:\n{shown}", row + 1);
    }
}

/// T19 (R20): a finding on a sheet that is not shown is found, named with its sheet.
fn t19_check_every_sheet() {
    let mut s = Scenario::open(UKE_FIXTURE);
    set_texts(&mut s, 1, vec![text_edit(20, 0, "令和6年4月1日")]);
    s.page(1);
    let other = sheet_name(&mut s, 1);
    let shown = run_check(&mut s, &format!("{other}令和6年4月1日"));
    assert!(names_cell(&shown, &other, 20, 0), "T19: {other}!A21 is found while the first sheet is shown:\n{shown}");
}

/// T19b (R20, the commander's decision Q3 of 2026-12-20): a sheet that is hidden is checked too, and its finding says the sheet is hidden.
fn t19b_check_hidden_sheet() {
    let mut s = Scenario::open(UKE_FIXTURE);
    set_texts(&mut s, 1, vec![text_edit(20, 0, "令和6年4月1日")]);
    let other = sheet_name(&mut s, 1);
    s.update(|e, _, cx| {
        let slide = &e.presentation().slides[1];
        let (sheet, shape) = (slide.id, slide.shapes[0].id);
        e.run_sheet(vec![Command::Sheet(SheetCommand::HideSheet { sheet, index: 1, hidden: true, shape })], cx)
    });
    s.settle();
    assert!(s.with(|e, _| e.presentation().workbook.as_ref().is_some_and(|w| w.sheets[1].slide.is_none())), "T19b: {other} is hidden");
    let hidden = i18n::text("xlsx.medical-check.hidden").to_string();
    let shown = run_check(&mut s, &format!("{other}令和6年4月1日{hidden}"));
    assert!(names_cell(&shown, &other, 20, 0), "T19b: {other}!A21 of the hidden sheet is found:\n{shown}");
    assert!(told_text(&mut s).contains(&format!("{}{hidden}", reference(20, 0))), "T19b: the finding says its sheet is hidden ({hidden}):\n{shown}");
}

/// T20 (R21): the check changes nothing.
fn t20_check_no_change() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    set_texts(&mut s, 0, vec![text_edit(1, 0, "令和6年4月1日"), text_edit(1, 2, "髙橋 一郎"), text_edit(2, 2, "高橋 一郎")]);
    let before = (sheet_cells(&mut s, 0), s.with(|e, _| (e.document.undo_len(), e.document.is_dirty())));
    run_check(&mut s, "令和6年4月1日髙橋高一郎");
    assert_eq!((sheet_cells(&mut s, 0), s.with(|e, _| (e.document.undo_len(), e.document.is_dirty()))), before, "T20: no cell, no undo step, no change mark");
}

/// No finding: the user is told, and no cell is named.
fn assert_clean(s: &mut Scenario, what: &str) {
    let sheets: Vec<String> = (0..2).map(|i| sheet_name(s, i)).filter(|n| !n.is_empty()).collect();
    let quiet = shown_text(s, &sheets.concat());
    let shown = run_check(s, &sheets.concat());
    assert!(told(s) || shown_text(s, &sheets.concat()) != quiet, "{what}: the check answers (a message box, or a pane that was not shown before)");
    for sheet in &sheets {
        assert!(!shown.contains(&format!("{sheet}!")), "{what}: no cell of {sheet} is named:\n{shown}");
    }
}

/// T21 (R22): an empty workbook, and the receipt and the DPC file as they open, have no finding.
fn t21_check_edges() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    assert_clean(&mut s, "T21 empty");
    drop(s);
    let mut s = Scenario::open(UKE_FIXTURE);
    assert_clean(&mut s, "T21 receipt");
    drop(s);
    let mut s = Scenario::open(&input_file("dpc-ef.txt", DPC_EF.as_bytes()));
    assert_clean(&mut s, "T21 DPC");
}

/// T22 (R23): the text being typed into a cell (not yet entered) is entered first and checked.
fn t22_check_editing() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    set_texts(&mut s, 0, vec![text_edit(2, 2, "高橋 一郎")]);
    s.click_cell("C2");
    s.ime("たかはし", "髙橋 一郎");
    assert_eq!(cell(&sheet_cells(&mut s, 0), 1, 2), None, "T22: the text is still being typed");
    let sheet = sheet_name(&mut s, 0);
    let shown = run_check(&mut s, &format!("{sheet}髙橋高一郎"));
    assert!(names_cell(&shown, &sheet, 1, 2) && names_cell(&shown, &sheet, 2, 2), "T22: the typed 髙橋 is found with 高橋:\n{shown}");
}

/// T23 (pairwise): workbook (receipt, DPC, new) × finding (none, era date, variant) × where (the shown sheet, another sheet): every pair of two axes once.
fn t23_check_pairwise() {
    #[derive(Clone, Copy, Debug)]
    enum Book {
        Receipt,
        Dpc,
        New,
    }
    #[derive(Clone, Copy, Debug)]
    enum Finding {
        None,
        Era,
        Variant,
    }
    let rows = [
        (Book::Receipt, Finding::None, 0usize),
        (Book::Receipt, Finding::Era, 1),
        (Book::Receipt, Finding::Variant, 0),
        (Book::Dpc, Finding::None, 1),
        (Book::Dpc, Finding::Era, 0),
        (Book::Dpc, Finding::Variant, 1),
        (Book::New, Finding::None, 0),
        (Book::New, Finding::Era, 0),
        (Book::New, Finding::Variant, 0),
    ];
    let dpc = input_file("dpc-ef.txt", DPC_EF.as_bytes());
    for (book, finding, sheet) in rows {
        let mut s = match book {
            Book::Receipt => Scenario::open(UKE_FIXTURE),
            Book::Dpc => Scenario::open(&dpc),
            Book::New => Scenario::new_document(ibis_formats::Kind::Workbook),
        };
        let edits = match finding {
            Finding::None => vec![],
            Finding::Era => vec![text_edit(30, 3, "H31.4.30")],
            Finding::Variant => vec![text_edit(30, 3, "渡邊 次郎"), text_edit(31, 3, "渡辺 次郎")],
        };
        if !edits.is_empty() {
            set_texts(&mut s, sheet, edits);
        }
        let name = sheet_name(&mut s, sheet);
        let first = sheet_name(&mut s, 0);
        let shown = run_check(&mut s, &format!("{name}{first}渡邊辺次郎"));
        let found = names_cell(&shown, &name, 30, 3);
        match finding {
            Finding::None => assert!(!shown.contains(&format!("{name}!")), "T23 {book:?} {finding:?} sheet {sheet}: nothing named:\n{shown}"),
            _ => assert!(found, "T23 {book:?} {finding:?} sheet {sheet}: {name}!D31 is found:\n{shown}"),
        }
    }
}

// ───────────────────────────── F4: DICOM anonymization profile ─────────────────────────────

const W: u32 = 64;
const H: u32 = 48;

fn element(out: &mut Vec<u8>, group: u16, element: u16, vr: &[u8; 2], value: &[u8]) {
    let mut value = value.to_vec();
    if value.len() % 2 == 1 {
        value.push(if vr == b"UI" { 0 } else { b' ' });
    }
    out.extend_from_slice(&group.to_le_bytes());
    out.extend_from_slice(&element.to_le_bytes());
    out.extend_from_slice(vr);
    if matches!(vr, b"OB" | b"OW") {
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(&(value.len() as u32).to_le_bytes());
    } else {
        out.extend_from_slice(&(value.len() as u16).to_le_bytes());
    }
    out.extend_from_slice(&value);
}

/// A 64 x 48 8-bit gray DICOM file (explicit VR little endian) with the patient's name and ID and four more elements a profile may name to be taken out:
/// StudyDate (0008,0020), Modality (0008,0060), StudyDescription (0008,1030), InstitutionalDepartmentName (0008,1040).
fn dicom_with_tags() -> Vec<u8> {
    let mut meta = Vec::new();
    element(&mut meta, 2, 2, b"UI", b"1.2.840.10008.5.1.4.1.1.7");
    element(&mut meta, 2, 3, b"UI", b"1.2.3.4.5.6.7.8.9");
    element(&mut meta, 2, 0x10, b"UI", b"1.2.840.10008.1.2.1");
    let mut out = vec![0u8; 128];
    out.extend_from_slice(b"DICM");
    element(&mut out, 2, 0, b"UL", &(meta.len() as u32).to_le_bytes());
    out.extend_from_slice(&meta);
    element(&mut out, 8, 0x20, b"DA", b"20261101");
    element(&mut out, 8, 0x60, b"CS", b"OT");
    element(&mut out, 8, 0x1030, b"LO", b"CHEST");
    element(&mut out, 8, 0x1040, b"LO", b"RADIOLOGY");
    element(&mut out, 0x10, 0x10, b"PN", b"YAMADA^TARO");
    element(&mut out, 0x10, 0x20, b"LO", b"PAT-999999");
    element(&mut out, 0x28, 2, b"US", &1u16.to_le_bytes());
    element(&mut out, 0x28, 4, b"CS", b"MONOCHROME2");
    element(&mut out, 0x28, 0x10, b"US", &(H as u16).to_le_bytes());
    element(&mut out, 0x28, 0x11, b"US", &(W as u16).to_le_bytes());
    element(&mut out, 0x28, 0x100, b"US", &8u16.to_le_bytes());
    element(&mut out, 0x7fe0, 0x10, b"OB", &vec![GRAY; (W * H) as usize]);
    out
}

use ibis_formats::dicom::Tag;
type Rect = ibis_formats::dicom::RedactionRect;

const FULL_PROFILE: &str = r#"{"strip_dates": false, "extra_strip_tags": ["0008,0060", "(0008,1030)", "00081040"], "roi_masks": [{"x": 0, "y": 0, "width": 64, "height": 8}]}"#;
const FULL_TAGS: [Tag; 3] = [Tag(0x0008, 0x0060), Tag(0x0008, 0x1030), Tag(0x0008, 0x1040)];
const FULL_RECT: Rect = Rect { x: 0, y: 0, width: 64, height: 8 };

/// Open the medical image dialog for the test's DICOM file on the screen of `file`.
fn open_dialog(file: &str) -> Scenario {
    let mut s = Scenario::open(file);
    crate::shell::dicom_dialog::scenario_file::set("case.dcm", dicom_with_tags());
    s.menu("insert.medical-image");
    s.settle();
    assert!(s.with(|e, _| e.dicom_dialog.is_some()), "the dialog is open");
    s.update(|_, _, cx| cx.notify());
    s.settle();
    s
}

/// The dialog's settings: the areas, whether the dates go, the extra tags (sorted).
fn dialog_state(s: &mut Scenario) -> (Vec<Rect>, bool, Vec<(u16, u16)>) {
    s.with(|e, _| {
        let d = e.dicom_dialog.as_ref().expect("the dialog is open");
        let mut tags: Vec<(u16, u16)> = e.dicom_chosen_tags().into_iter().map(|t| (t.0, t.1)).collect();
        tags.sort_unstable();
        (d.rects.clone(), d.strip_dates, tags)
    })
}

/// Press 読み込む… and choose a profile file with `bytes`.
fn load_profile(s: &mut Scenario, name: &str, bytes: &[u8]) -> Option<gpui_kit::PathPromptOptions> {
    buttons::click(s, LOAD_PROFILE);
    s.settle();
    answer_open(s, name, bytes)
}

/// A rectangle drawn by the pointer at (40, 30)-(56, 44), as the user drew it before loading a profile.
fn draw_rect(s: &mut Scenario) -> Rect {
    s.update(|e, w, cx| {
        e.dicom_press_px(40., 30., false, w, cx);
        e.dicom_drag_px(56., 44., w, cx);
        e.dicom_release(w, cx);
    });
    s.settle();
    *dialog_state(s).0.last().expect("the drawn area")
}

fn made_pixels(s: &mut Scenario) -> image::RgbaImage {
    let png = s.with(|e, cx| e.dicom_made_picture(cx)).expect("the dialog makes the picture");
    image::load_from_memory(&png).expect("a PNG").to_rgba8()
}

const BLACK: [u8; 4] = [0, 0, 0, 255];
const GRAY_PIXEL: [u8; 4] = [GRAY, GRAY, GRAY, 255];

/// T24 (R24): the dialog has the button on the three screens; it asks for a JSON file.
fn t24_profile_entry() {
    for file in [DOCX, XLSX, PPTX] {
        let _probe = buttons::Probe::new();
        let mut s = open_dialog(file);
        assert!(buttons::bounds(LOAD_PROFILE).is_some(), "T24 {file}: the dialog shows {LOAD_PROFILE}: {:?}", buttons::all());
        buttons::click(&mut s, LOAD_PROFILE);
        s.settle();
        let options = s.take_path_prompt_options().unwrap_or_else(|| panic!("T24 {file}: the button asks for a file"));
        assert!(filters_name(&options, "json"), "T24 {file}: the dialog shows JSON files: {:?}", options.filters);
    }
}

/// T25 (R25): a profile with every setting: the dates stay, the three tags (written three ways) are chosen, its area is added and blacked out.
fn t25_profile_full() {
    let _probe = buttons::Probe::new();
    let mut s = open_dialog(PPTX);
    assert!(dialog_state(&mut s).1, "the dates go by default");
    load_profile(&mut s, "t25.json", FULL_PROFILE.as_bytes());
    assert!(!told(&mut s), "T25: a good profile is read without a message: {}", told_text(&mut s));
    let (rects, strip_dates, tags) = dialog_state(&mut s);
    assert!(!strip_dates, "T25: strip_dates false");
    s.update(|_, _, cx| cx.notify());
    s.settle();
    assert_eq!(buttons::toggle_of("dicom-strip-dates").map(|t| t.0), Some(false), "T25: the check box shows it");
    for tag in FULL_TAGS {
        assert!(tags.contains(&(tag.0, tag.1)), "T25: {:04X},{:04X} is chosen: {tags:?}", tag.0, tag.1);
    }
    assert_eq!(rects, vec![FULL_RECT], "T25: the profile's area");
    let img = made_pixels(&mut s);
    assert_eq!(img.get_pixel(10, 2).0, BLACK, "T25: inside the area: black");
    assert_eq!(img.get_pixel(10, 20).0, GRAY_PIXEL, "T25: outside: the picture's own value");
}

/// T26 (R26): `{}` changes nothing; a profile that names only the dates leaves the areas and the tags; the areas drawn before stay beside the profile's.
fn t26_profile_keeps() {
    let _probe = buttons::Probe::new();
    let mut s = open_dialog(DOCX);
    let drawn = draw_rect(&mut s);
    let before = dialog_state(&mut s);
    load_profile(&mut s, "t26-empty.json", b"{}");
    assert_eq!(dialog_state(&mut s), before, "T26: {{}} changes nothing");
    load_profile(&mut s, "t26-dates.json", br#"{"strip_dates": false}"#);
    let (rects, strip_dates, tags) = dialog_state(&mut s);
    assert!(!strip_dates, "T26: the dates setting is read");
    assert_eq!((rects, tags), (before.0.clone(), before.2.clone()), "T26: the areas and the tags it does not name stay");
    load_profile(&mut s, "t26-full.json", FULL_PROFILE.as_bytes());
    let rects = dialog_state(&mut s).0;
    assert!(rects.contains(&drawn) && rects.contains(&FULL_RECT), "T26: the drawn area stays beside the profile's: {rects:?}");
}

/// T27 (R27): loading is one step of the dialog's own undo (the areas), and redo brings it again.
fn t27_profile_undo() {
    let _probe = buttons::Probe::new();
    let mut s = open_dialog(XLSX);
    let drawn = draw_rect(&mut s);
    load_profile(&mut s, "t27.json", FULL_PROFILE.as_bytes());
    assert!(s.update(|e, _, cx| e.dicom_undo(true, cx)), "T27: there is a step to undo");
    assert_eq!(dialog_state(&mut s).0, vec![drawn], "T27: one undo takes the profile's areas away, the drawn one stays");
    assert!(s.update(|e, _, cx| e.dicom_undo(false, cx)), "T27: there is a step to redo");
    assert_eq!(dialog_state(&mut s).0, vec![drawn, FULL_RECT], "T27: redo brings them again");
}

/// T28 (R28): 挿入 after a profile puts the picture with the profile's area black, as one undo step.
fn t28_profile_insert() {
    let _probe = buttons::Probe::new();
    let mut s = open_dialog(PPTX);
    load_profile(&mut s, "t28.json", FULL_PROFILE.as_bytes());
    let shapes = s.with(|e, _| e.slide().shapes.len());
    let undo = s.with(|e, _| e.document.undo_len());
    s.update(|e, w, cx| e.apply_dicom_dialog(w, cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.document.undo_len()), undo + 1, "T28: one undo step");
    let png = s
        .with(|e, _| e.presentation().media.iter().rev().filter(|m| m.format == ibis_doc_model::MediaFormat::Png).map(|m| m.data.to_vec()).find(|d| ibis_formats::dicom::png_size(d) == Some((W, H))))
        .expect("T28: the made picture is in the file");
    let img = image::load_from_memory(&png).expect("a PNG").to_rgba8();
    assert_eq!((img.get_pixel(10, 2).0, img.get_pixel(10, 20).0), (BLACK, GRAY_PIXEL), "T28: the profile's area is black in the picture put in");
    s.update(|e, _, _| {
        e.document.undo();
    });
    assert_eq!(s.with(|e, _| e.slide().shapes.len()), shapes, "T28: one undo takes it back");
}

/// T29 (R29): broken JSON, JSON that is no profile and a file that is no text are told, and nothing changes; a tag that cannot be read is named, the others are taken.
fn t29_profile_errors() {
    let _probe = buttons::Probe::new();
    let mut s = open_dialog(DOCX);
    draw_rect(&mut s);
    let before = dialog_state(&mut s);
    for (name, bytes) in [("t29-broken.json", b"{\"strip_dates\": tru".to_vec()), ("t29-array.json", b"[1, 2]".to_vec()), ("t29-binary.json", vec![0x89, b'P', b'N', b'G', 0, 0xff, 0xfe, 1])] {
        load_profile(&mut s, name, &bytes);
        assert!(told(&mut s), "T29 {name}: the user is told the file is no profile");
        close_told(&mut s);
        assert!(s.with(|e, _| e.dicom_dialog.is_some()), "T29 {name}: the dialog stays open");
        assert_eq!(dialog_state(&mut s), before, "T29 {name}: nothing changes");
    }
    load_profile(&mut s, "t29-tag.json", br#"{"extra_strip_tags": ["zzzz", "0008,1030"]}"#);
    let shown = readable(&mut s, "zZ");
    assert!(shown.contains("zzzz"), "T29: the tag that cannot be read is named (it would not be taken out):\n{shown}");
    close_told(&mut s);
    assert!(dialog_state(&mut s).2.contains(&(0x0008, 0x1030)), "T29: the tag that can be read is chosen");
}

/// T30 (R30): an area that reaches past the picture is cut to it; one wholly outside it and one without size are not added.
fn t30_profile_outside() {
    let _probe = buttons::Probe::new();
    let mut s = open_dialog(PPTX);
    load_profile(
        &mut s,
        "t30.json",
        br#"{"roi_masks": [{"x": 60, "y": 40, "width": 20, "height": 20}, {"x": 100, "y": 100, "width": 5, "height": 5}, {"x": 0, "y": 0, "width": 0, "height": 5}]}"#,
    );
    close_told(&mut s);
    let rects = dialog_state(&mut s).0;
    assert_eq!(rects, vec![Rect { x: 60, y: 40, width: 4, height: 8 }], "T30: only the area cut to the picture: {rects:?}");
    assert!(rects.iter().all(|r| r.x + r.width <= W && r.y + r.height <= H), "T30: every area is inside the picture");
    let img = made_pixels(&mut s);
    assert_eq!((img.get_pixel(63, 47).0, img.get_pixel(59, 39).0), (BLACK, GRAY_PIXEL), "T30: the cut area is black, next to it is not");
}

/// T31 (R31): cancelling the file dialog changes nothing and says nothing.
fn t31_profile_cancel() {
    let _probe = buttons::Probe::new();
    let mut s = open_dialog(XLSX);
    draw_rect(&mut s);
    let before = dialog_state(&mut s);
    buttons::click(&mut s, LOAD_PROFILE);
    s.settle();
    assert!(s.did_prompt_for_paths(), "T31: the file dialog");
    s.respond_path_prompt(|_| None);
    s.settle();
    assert!(!told(&mut s), "T31: nothing is said");
    assert_eq!(dialog_state(&mut s), before, "T31: nothing changes");
}

/// T32 (pairwise): screen (document, spreadsheet, presentation) × profile (full, the dates only, broken) × areas before (none, one): every pair of two axes once.
fn t32_profile_pairwise() {
    #[derive(Clone, Copy, Debug)]
    enum Profile {
        Full,
        DatesOnly,
        Broken,
    }
    let rows = [
        (DOCX, Profile::Full, false),
        (DOCX, Profile::DatesOnly, true),
        (DOCX, Profile::Broken, false),
        (XLSX, Profile::Full, true),
        (XLSX, Profile::DatesOnly, false),
        (XLSX, Profile::Broken, true),
        (PPTX, Profile::Full, true),
        (PPTX, Profile::DatesOnly, false),
        (PPTX, Profile::Broken, true),
    ];
    for (file, profile, drawn) in rows {
        let _probe = buttons::Probe::new();
        let mut s = open_dialog(file);
        let drawn = drawn.then(|| draw_rect(&mut s));
        let before = dialog_state(&mut s);
        let bytes: &[u8] = match profile {
            Profile::Full => FULL_PROFILE.as_bytes(),
            Profile::DatesOnly => br#"{"strip_dates": false}"#,
            Profile::Broken => b"{\"roi_masks\": [",
        };
        load_profile(&mut s, "t32.json", bytes);
        let what = format!("T32 {file} {profile:?} drawn={}", drawn.is_some());
        let (rects, strip_dates, tags) = dialog_state(&mut s);
        match profile {
            Profile::Full => {
                assert!(!strip_dates && FULL_TAGS.iter().all(|t| tags.contains(&(t.0, t.1))), "{what}: dates and tags");
                let mut want = before.0.clone();
                want.push(FULL_RECT);
                assert_eq!(rects, want, "{what}: the areas before and the profile's");
            }
            Profile::DatesOnly => {
                assert!(!strip_dates, "{what}: dates");
                assert_eq!((rects, tags), (before.0.clone(), before.2.clone()), "{what}: the rest stays");
            }
            Profile::Broken => {
                assert!(told(&mut s), "{what}: told");
                close_told(&mut s);
                assert_eq!(dialog_state(&mut s), before, "{what}: nothing changes");
            }
        }
    }
}

/// T33 (R25, R28 on a real file): the DICOM file of the issue (`test/github-issue/246/sample.dcm`, not in git): a profile's area over its top is black in the picture put in.
fn t33_profile_real_file() {
    let bytes = std::fs::read(crate::shell::scenario::fixture("test/github-issue/246/sample.dcm")).expect("the issue's DICOM file");
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open(DOCX);
    crate::shell::dicom_dialog::scenario_file::set("sample.dcm", bytes);
    s.menu("insert.medical-image");
    s.settle();
    let (w, h) = s.with(|e, _| e.dicom_dialog.as_ref().expect("the dialog for the real file").size);
    let band = (h / 8).max(1);
    let profile = format!(r#"{{"roi_masks": [{{"x": 0, "y": 0, "width": {w}, "height": {band}}}]}}"#);
    load_profile(&mut s, "t33.json", profile.as_bytes());
    assert_eq!(dialog_state(&mut s).0, vec![Rect { x: 0, y: 0, width: w, height: band }], "T33: the profile's area on the real picture");
    let img = made_pixels(&mut s);
    for x in [0, w / 2, w - 1] {
        assert_eq!(img.get_pixel(x, 0).0, BLACK, "T33: ({x}, 0) is black");
    }
}
