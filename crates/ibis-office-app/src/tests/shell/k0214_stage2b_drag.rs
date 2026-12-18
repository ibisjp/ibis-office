// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0214 Stage 2B scenarios (`tasks/doc/test-design/K0214-desktop-tabs.md`):
//! Q26–Q37, Q39–Q42 (D34, D44–D47: same-window drag reorder, cross-window tab transfer,
//! window-outside detach & 1-tab window move, AI proposal / streaming / D45 confirmation,
//! drag visuals in light/dark themes, drag cancellation, right-click move-to-window,
//! and file_watch / autorecover non-duplication).

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui_kit::component::Root;
use gpui_kit::{AnyWindowHandle, Entity, EntityId, Point, point, px};
use ibis_formats::Kind;
use serde_json::{Value, json};

use crate::shell::ai::client::fake::{FakeAi, Recorded};
use crate::shell::chrome::{TabDragDestination, TabDragFinish, TransferOutcome};
use crate::shell::editor::BaseEditor;
use crate::shell::open_documents::OpenDocuments;
use crate::shell::scenario::Scenario;
use crate::shell::settings::{MultipleFilesMode, set_multiple_files_mode};
use crate::xlsx::scenarios::SheetSteps;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0214_q26_same_window_drag_reorder", q26_same_window_drag_reorder),
        (
            "shell::k0214_q27_q30_q31_cross_window_transfer_and_auto_close",
            q27_q30_q31_cross_window_transfer_and_auto_close,
        ),
        (
            "shell::k0214_q28_q32_detach_and_single_tab_window_move",
            q28_q32_detach_and_single_tab_window_move,
        ),
        (
            "shell::k0214_q33_q34_q35_ai_proposal_streaming_and_d45_confirm",
            q33_q34_q35_ai_proposal_streaming_and_d45_confirm,
        ),
        (
            "shell::k0214_q36_q37_drag_visuals_light_dark_and_cancel",
            q36_q37_drag_visuals_light_dark_and_cancel,
        ),
        (
            "shell::k0214_q40_q42_context_menu_transfer_and_watch_autorecover",
            q40_q42_context_menu_transfer_and_watch_autorecover,
        ),
        (
            "shell::k0214_stage2b_outside_window_pointer_capture_finishes_drag",
            stage2b_outside_window_pointer_capture_finishes_drag,
        ),
    ]
}

fn repo_root() -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = repo_root()
        .join("target")
        .join("k0214-stage2b")
        .join(format!("{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn copy_fixture(dir: &PathBuf, src: &str, dst_name: &str) -> PathBuf {
    let dst = dir.join(dst_name);
    let src_path = repo_root().join(src);
    std::fs::copy(&src_path, &dst).unwrap_or_else(|e| panic!("copy fixture {}: {e}", src_path.display()));
    dst
}

fn wait_for_loaded(s: &mut Scenario) {
    for _ in 0..80 {
        s.wait(25);
        s.settle();
        if s.with(|e, _| e.has_document && !e.loading) {
            return;
        }
    }
    panic!("document did not finish loading");
}

fn refresh_all_windows(s: &mut Scenario) {
    let windows = s.with_app(|cx| cx.windows());
    for w in windows {
        s.update_window(w, |w, _| w.refresh());
    }
    s.settle();
}

fn other_editor_windows(s: &mut Scenario, exclude_entity: EntityId) -> Vec<(AnyWindowHandle, Entity<BaseEditor>)> {
    s.with_app(|cx| {
        let mut out = Vec::new();
        for handle in cx.windows() {
            let Some(root) = handle.downcast::<Root>() else { continue };
            let editor = root
                .update(cx, |root, _, _| root.view().clone().downcast::<BaseEditor>().ok())
                .ok()
                .flatten();
            if let Some(editor) = editor
                && editor.entity_id() != exclude_entity
            {
                out.push((handle, editor));
            }
        }
        out
    })
}

fn tab_center(s: &mut Scenario, index: usize) -> Point<gpui_kit::Pixels> {
    let bounds = s.with(|e, _| e.tab_bounds_snapshot());
    let b = bounds.get(index).copied().expect("tab bounds recorded");
    point(
        b.origin.x + px(f32::from(b.size.width) * 0.5),
        b.origin.y + px(f32::from(b.size.height) * 0.5),
    )
}

/// Q26 (T18): Same-window drag reorder across 3 tabs:
/// - Below threshold (< 5 px): selection only, order unchanged.
/// - Tab 0 -> Tab 2, Tab 2 -> Tab 0, Tab 1 -> Tab 1: tab bar order matches `Ctrl+Tab` and Window menu order,
///   and reordering itself never dirties documents or adds Undo steps.
fn q26_same_window_drag_reorder() {
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.update(|e, w, cx| {
        e.new_tab_of_kind(Kind::Workbook, w, cx);
        e.new_tab_of_kind(Kind::Presentation, w, cx);
        e.select_tab(0, w, cx);
    });
    s.settle();

    let (id0, id1, id2) = s.with(|e, _| {
        (
            e.tab(0).unwrap().document_id,
            e.tab(1).unwrap().document_id,
            e.tab(2).unwrap().document_id,
        )
    });

    // (a) Below threshold (3 px < 5 px): must NOT start dragging or reorder.
    let c0 = tab_center(&mut s, 0);
    let below = point(c0.x + px(3.0), c0.y);
    let fin = s.update(|e, w, cx| {
        e.begin_tab_drag_at(0, c0, w);
        e.update_tab_drag_at(below, w.bounds().origin + below, w, cx);
        assert!(e.tab_drag_destination().is_none(), "Q26: <5px move must not activate drag");
        e.finish_tab_drag_now(w, cx)
    });
    assert_eq!(fin, TabDragFinish::Reverted, "Q26: sub-threshold release reverts without reorder");
    assert_eq!(
        s.with(|e, _| e.tabs().iter().map(|t| t.document_id).collect::<Vec<_>>()),
        vec![id0, id1, id2]
    );

    // (b) Drag tab 0 right of tab 2 -> order becomes [id1, id2, id0].
    let c0 = tab_center(&mut s, 0);
    let b2 = s.with(|e, _| e.tab_bounds_snapshot()[2]);
    let right_of_2 = point(b2.origin.x + px(f32::from(b2.size.width) * 0.8), c0.y);
    let fin = s.update(|e, w, cx| {
        e.begin_tab_drag_at(0, c0, w);
        e.update_tab_drag_at(right_of_2, w.bounds().origin + right_of_2, w, cx);
        assert_eq!(e.tab_drag_destination(), Some(TabDragDestination::SameWindow { target: 2 }));
        e.finish_tab_drag_now(w, cx)
    });
    s.settle();
    assert_eq!(fin, TabDragFinish::Reordered, "Q26: 1->3 drag reorders");
    assert_eq!(
        s.with(|e, _| e.tabs().iter().map(|t| t.document_id).collect::<Vec<_>>()),
        vec![id1, id2, id0]
    );
    let menu_ids: Vec<u64> = s
        .with_app(|cx| OpenDocuments::by_window_and_tab(cx))
        .into_iter()
        .map(|d| d.document_id)
        .collect();
    assert_eq!(menu_ids, vec![id1, id2, id0], "Q26: Window menu order matches dragged order");

    // Q26 + K0258 D4: direct tab shortcuts follow the reordered strip [id1, id2, id0],
    // while Ctrl+Tab opens Window List without directly switching tabs.
    let primary = if cfg!(target_os = "macos") { "cmd" } else { "ctrl" };
    s.key(&format!("{primary}-1"));
    assert_eq!(s.with(|e, _| e.active_document_id()), id1, "Q26: primary-1 follows reordered strip");
    s.key(&format!("{primary}-2"));
    assert_eq!(s.with(|e, _| e.active_document_id()), id2, "Q26: primary-2 follows reordered strip");
    s.key("ctrl-tab");
    assert!(s.with(|e, _| e.window_switcher_open()), "Q26/K0258: Ctrl+Tab opens Window List");
    assert_eq!(s.with(|e, _| e.active_document_id()), id2, "Q26/K0258: Ctrl+Tab does not directly switch tab");
    s.key("escape");
    assert!(!s.with(|e, _| e.window_switcher_open()), "Q26/K0258: Escape closes Window List");

    // (c) Drag tab 2 (id0) back to left of tab 0 -> restores [id0, id1, id2].
    let c2 = tab_center(&mut s, 2);
    let b0 = s.with(|e, _| e.tab_bounds_snapshot()[0]);
    let left_of_0 = point(b0.origin.x + px(4.0), c2.y);
    let fin = s.update(|e, w, cx| {
        e.begin_tab_drag_at(2, c2, w);
        e.update_tab_drag_at(left_of_0, w.bounds().origin + left_of_0, w, cx);
        e.finish_tab_drag_now(w, cx)
    });
    s.settle();
    assert_eq!(fin, TabDragFinish::Reordered, "Q26: 3->1 drag restores original order");
    assert_eq!(
        s.with(|e, _| e.tabs().iter().map(|t| t.document_id).collect::<Vec<_>>()),
        vec![id0, id1, id2]
    );

    // (d) Drag tab 1 back onto tab 1 -> no-op, no dirty flag or undo step added.
    let c1 = tab_center(&mut s, 1);
    let moved_inside_1 = point(c1.x + px(8.0), c1.y);
    let fin = s.update(|e, w, cx| {
        e.begin_tab_drag_at(1, c1, w);
        e.update_tab_drag_at(moved_inside_1, w.bounds().origin + moved_inside_1, w, cx);
        e.finish_tab_drag_now(w, cx)
    });
    s.settle();
    assert_eq!(fin, TabDragFinish::Reverted, "Q26: 2->2 drop is a no-op");
    assert!(!s.with(|e, _| e.has_any_dirty_tab()), "Q26: reordering never marks documents dirty");
}

/// Q27, Q30 & Q31 (T19 / T22):
/// - Q27: Drag dirty xlsx tab (3 undo steps, sheet switched, zoom 150%, immutable document_id) from Window A
///   to slot 1 of Window B's tab bar -> lands at index 1 with all state intact; Undo works in Window B.
/// - Q30/Q31: Dragging the last remaining tab of a 1-tab window into another window's tab bar closes the
///   now-empty source window automatically without confirmation and preserves all state.
fn q27_q30_q31_cross_window_transfer_and_auto_close() {
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let dir = temp_dir("q27-q31");
    let f_xlsx = copy_fixture(&dir, "test/editing/xlsx-sales.xlsx", "sales.xlsx");

    // Window A: tab 0 = docx, tab 1 = dirty xlsx (3 edits / undo steps, zoom 150%).
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(900., 700.);
    s.update(|_, w, _| w.move_to(point(px(20.), px(40.))));
    s.update({
        let p = f_xlsx.clone();
        move |e, w, cx| e.open_path_in_new_tab(p, None, w, cx)
    });
    wait_for_loaded(&mut s);

    // Perform 3 edits so Undo has 3 steps, switch sheet if available, and set zoom 150%.
    for (cell, text) in [("A1", "STEP-1"), ("A2", "STEP-2"), ("A3", "STEP-3")] {
        s.click_cell(cell);
        s.type_text(text);
        s.key("enter");
    }
    let sheet_count = s.with(|e, _| e.presentation().workbook.as_ref().map(|w| w.sheets.len()).unwrap_or(0));
    if sheet_count >= 2 {
        s.key("ctrl-pagedown");
    }
    s.update(|e, _, _| e.zoom = Some(1.5));
    s.settle();

    let win_a_entity = s.with(|e, _| e.entity_id);
    let xlsx_doc_id = s.with(|e, _| e.tab(1).unwrap().document_id);
    let xlsx_slide = s.with(|e, _| e.current_slide);
    let docx_doc_id = s.with(|e, _| e.tab(0).unwrap().document_id);
    assert!(s.with(|e, _| e.is_dirty() && e.document.can_undo()), "Q27 setup: xlsx dirty with undo");

    // Open Window B with 2 tabs positioned to the right of Window A so their tab bars do not overlap.
    s.with_app(|cx| {
        crate::shell::app::open_window_with(cx, |e, w, cx| {
            e.new_file(Kind::Presentation, w, cx);
            e.new_tab_of_kind(Kind::Document, w, cx);
            w.move_to(point(px(960.), px(40.)));
        });
    });
    refresh_all_windows(&mut s);
    assert_eq!(s.window_count(), 2);

    let (win_b, editor_b) = other_editor_windows(&mut s, win_a_entity)
        .into_iter()
        .next()
        .expect("Window B exists");
    let win_b_entity = editor_b.entity_id();

    // Compute exact global screen coordinates for Window B's slot 1 (between tab 0 and tab 1).
    let target_screen_pos = s.with_app(|cx| {
        win_b
            .update(cx, |_, ow, cx| {
                let b_tabs = editor_b.read(cx).tab_bounds_snapshot();
                let t0 = b_tabs[0];
                let t1 = b_tabs[1];
                let local_x = f32::from(t0.origin.x) + f32::from(t0.size.width) * 0.85;
                let local_y = f32::from(t1.origin.y) + f32::from(t1.size.height) * 0.5;
                ow.bounds().origin + point(px(local_x), px(local_y))
            })
            .expect("read Window B bounds")
    });

    // Drag xlsx tab (index 1) from Window A onto Window B's tab bar slot 1.
    let c1 = tab_center(&mut s, 1);
    let fin = s.update(|e, w, cx| {
        e.begin_tab_drag_at(1, c1, w);
        let local_equiv = target_screen_pos - w.bounds().origin;
        e.update_tab_drag_at(local_equiv, target_screen_pos, w, cx);
        assert_eq!(
            e.tab_drag_destination(),
            Some(TabDragDestination::OtherWindow {
                target_window: win_b,
                target_entity: win_b_entity,
                insert_index: 1,
            }),
            "Q27: hover over Window B slot 1 classified as OtherWindow insert_index=1"
        );
        e.finish_tab_drag_now(w, cx)
    });
    refresh_all_windows(&mut s);

    assert_eq!(fin, TabDragFinish::Transferred, "Q27: tab transferred to Window B");
    assert_eq!(s.window_count(), 2, "Q27: Window A still open with its remaining tab");
    assert_eq!(s.with(|e, _| e.tab_count()), 1, "Q27: Window A now has 1 tab");

    // Verify Window B received xlsx at index 1 with full state and immutable document_id.
    s.with_app(|cx| {
        win_b
            .update(cx, |_, ow, cx| {
                editor_b.update(cx, |eb, cx| {
                    assert_eq!(eb.tab_count(), 3, "Q27: Window B now has 3 tabs");
                    assert_eq!(eb.active_tab_index(), 1, "Q27: transferred tab activated at slot 1");
                    assert_eq!(eb.active_document_id(), xlsx_doc_id, "Q27: immutable document_id preserved");
                    assert_eq!(eb.zoom, Some(1.5), "Q27: zoom 150% preserved");
                    assert_eq!(eb.current_slide, xlsx_slide, "Q27: active sheet preserved");
                    assert!(eb.is_dirty(), "Q27: dirty flag preserved");
                    assert!(eb.document.can_undo(), "Q27: undo history preserved");
                    // Undo works immediately in Window B (3 steps undo cleanly, then redo is available).
                    for step in 1..=3 {
                        assert!(eb.document.can_undo(), "Q27: Undo step {step} available in Window B");
                        eb.undo(&crate::shell::actions::Undo, ow, cx);
                    }
                    assert!(eb.document.can_redo(), "Q27: Redo available after 3 Undos in Window B");
                });
            })
            .expect("verify Window B");
    });

    // Q30 / Q31: Window A now has only 1 tab (`docx_doc_id`). Dragging it into Window B's tab bar
    // must transfer it and automatically close the now-empty Window A without any confirmation dialog!
    let c0 = tab_center(&mut s, 0);
    let fin = s.update(|e, w, cx| {
        e.begin_tab_drag_at(0, c0, w);
        let local_equiv = target_screen_pos - w.bounds().origin;
        e.update_tab_drag_at(local_equiv, target_screen_pos, w, cx);
        e.finish_tab_drag_now(w, cx)
    });
    s.settle();
    assert_eq!(fin, TabDragFinish::Transferred, "Q30/Q31: sole tab transferred out of Window A");
    assert_eq!(s.window_count(), 1, "Q30/Q31: empty Window A closed automatically without confirmation");

    s.with_app(|cx| {
        win_b
            .update(cx, |_, _, cx| {
                let eb = editor_b.read(cx);
                assert_eq!(eb.tab_count(), 4, "Q30/Q31: Window B now holds all 4 tabs");
                assert!(
                    eb.tab_index_by_document_id(docx_doc_id).is_some(),
                    "Q30/Q31: moved sole tab preserved its document_id"
                );
            })
            .expect("verify Window B after Q31");
    });

    let _ = std::fs::remove_dir_all(&dir);
}

/// Q28, Q30 & Q32 (T20 / T23 / D44):
/// - Q28: Dragging a tab out of a 2-tab window spawns a new window preserving source size, document_id,
///   dirty state, and undo history, clamped to the display work area.
/// - Q32 (D44): Dragging the sole tab of a 1-tab window outside moves that window instead of spawning
///   a new window (window count stays constant, no empty window).
fn q28_q32_detach_and_single_tab_window_move() {
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(920., 680.);
    s.update(|e, w, cx| e.new_tab_of_kind(Kind::Workbook, w, cx));
    s.settle();
    s.click_cell("A1");
    s.type_text("DETACH-DIRTY");
    s.key("enter");
    assert!(s.with(|e, _| e.is_dirty()));

    let win_a_entity = s.with(|e, _| e.entity_id);
    let tab1_id = s.with(|e, _| e.tab(1).unwrap().document_id);

    // Q28: Drag tab 1 well below the tab bar -> Detach into new window.
    let c1 = tab_center(&mut s, 1);
    let drop_local = point(c1.x + px(140.), px(260.));
    let fin = s.update(|e, w, cx| {
        e.begin_tab_drag_at(1, c1, w);
        e.update_tab_drag_at(drop_local, w.bounds().origin + drop_local, w, cx);
        assert_eq!(e.tab_drag_destination(), Some(TabDragDestination::Detach));
        e.finish_tab_drag_now(w, cx)
    });
    refresh_all_windows(&mut s);

    assert_eq!(fin, TabDragFinish::Detached, "Q28: tab detached to new window");
    assert_eq!(s.window_count(), 2, "Q28: 2 windows exist after detach");
    assert_eq!(s.with(|e, _| e.tab_count()), 1, "Q28: source window has 1 tab left");

    let (detached_win, detached_editor) = other_editor_windows(&mut s, win_a_entity)
        .into_iter()
        .next()
        .expect("detached window exists");
    s.with_app(|cx| {
        detached_win
            .update(cx, |_, _, cx| {
                let de = detached_editor.read(cx);
                assert_eq!(de.tab_count(), 1);
                assert_eq!(de.active_document_id(), tab1_id, "Q28: immutable document_id kept");
                assert!(de.is_dirty(), "Q28: dirty state kept across detach");
                assert!(de.document.can_undo(), "Q28: undo stack kept across detach");
            })
            .expect("check detached window");
    });

    // Q32 (D44): Dragging the sole tab of the 1-tab detached window outside must NOT spawn a 3rd window;
    // it moves that window instead (`TabDragFinish::MovedWindow`).
    let move_result = s.with_app(|cx| {
        detached_win
            .update(cx, |_, ow, cx| {
                detached_editor.update(cx, |de, cx| {
                    let b = de.tab_bounds_snapshot()[0];
                    let start = point(
                        b.origin.x + px(f32::from(b.size.width) * 0.5),
                        b.origin.y + px(f32::from(b.size.height) * 0.5),
                    );
                    let outside = point(start.x + px(120.), px(280.));
                    de.begin_tab_drag_at(0, start, ow);
                    de.update_tab_drag_at(outside, ow.bounds().origin + outside, ow, cx);
                    assert_eq!(de.tab_drag_destination(), Some(TabDragDestination::Detach));
                    de.finish_tab_drag_now(ow, cx)
                })
            })
            .expect("drag sole tab outside")
    });
    s.settle();
    assert_eq!(move_result, TabDragFinish::MovedWindow, "Q32 D44: 1-tab outside drop moves the window");
    assert_eq!(s.window_count(), 2, "Q32 D44: window count stays 2 (no empty/3rd window spawned)");
}

/// Q33, Q34 & Q35 (T24 / T25 / D39 / D45):
/// - Q33: Moving Tab X with a pending AI proposal from Window A to Window B keeps Window A's conversation;
///   clicking Apply in Window A modifies Tab X in Window B without touching other tabs.
/// - Q34: Moving a tab while AI is actively streaming does not interrupt or drop the in-flight response.
/// - Q35 (D45): Moving the sole tab of a 1-tab window with a pending AI proposal asks first;
///   Cancel keeps everything intact, Confirm discards proposal, transfers tab, and closes source window.
fn q33_q34_q35_ai_proposal_streaming_and_d45_confirm() {
    use crate::shell::ai::connection::{self, ApplyMode, Connection, Service, Status};

    set_multiple_files_mode(MultipleFilesMode::Tab);
    let slow_stream = Arc::new(AtomicBool::new(false));
    let slow_flag = slow_stream.clone();

    let fake = FakeAi::start(Arc::new(move |r: &Recorded| {
        if r.method != "POST" {
            return (200, json!({ "data": [{ "id": "m-1" }] }).to_string(), vec![]);
        }
        if slow_flag.load(Ordering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(180));
            let c = json!({"choices":[{"delta":{"content":"ストリーム完了"}}]}).to_string();
            return (200, format!("data: {c}\n\ndata: [DONE]\n\n"), vec![]);
        }
        let body: Value = serde_json::from_str(&r.body).unwrap_or_default();
        let messages = body["messages"].as_array().cloned().unwrap_or_default();
        let last_user = messages.iter().rposition(|m| m["role"] == "user").unwrap_or(0);
        let tool_results: Vec<&Value> = messages[last_user..].iter().filter(|m| m["role"] == "tool").collect();
        let chunk = match tool_results.len() {
            0 => json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c0","function":{"name":"xlsx_list_sheets","arguments":"{}"}}]}}]}),
            1 => {
                let first_sheet = serde_json::from_str::<Value>(tool_results[0]["content"].as_str().unwrap_or("{}"))
                    .ok()
                    .and_then(|v| v["sheets"][0]["name"].as_str().map(str::to_string))
                    .unwrap_or_else(|| "Sheet1".to_string());
                json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c1","function":{"name":"xlsx_set_cells","arguments": json!({"sheet": first_sheet, "range": "A1", "values": [["K0214-Q33-MOVED"]]}).to_string()}}]}}]})
            }
            _ => json!({"choices":[{"delta":{"content":"別窓タブへ適用完了"}}]}),
        };
        (200, format!("data: {chunk}\n\ndata: [DONE]\n\n"), vec![])
    }));

    connection::replace_vault_for_scenarios();
    connection::save(&Connection {
        id: "k214-2b".into(),
        name: "k214-2b".into(),
        service: Service::Compat,
        base_url: format!("{}/v1", fake.url()),
        env: None,
        status: Status::Untested,
        region: String::new(),
        api_format: Default::default(),
        reasoning: String::new(),
    });
    connection::select("k214-2b");
    connection::set_apply_mode(ApplyMode::Ask);

    // Window A: Tab 0 = xlsx (target X), Tab 1 = docx (stays in A).
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1100., 760.);
    s.update(|e, w, cx| {
        e.new_tab_of_kind(Kind::Document, w, cx);
        e.select_tab(0, w, cx);
        e.toggle_ai_panel(w, cx);
    });
    s.settle();
    let win_a_entity = s.with(|e, _| e.entity_id);
    let tab_x_doc_id = s.with(|e, _| e.tab(0).unwrap().document_id);
    let tab_x_handle = format!("w{tab_x_doc_id}");

    // Open Window B (1 docx tab).
    s.with_app(|cx| {
        crate::shell::app::open_window_with(cx, |e, w, cx| e.new_file(Kind::Document, w, cx));
    });
    refresh_all_windows(&mut s);
    let (win_b, editor_b) = other_editor_windows(&mut s, win_a_entity)
        .into_iter()
        .next()
        .expect("Window B");
    let win_b_entity = editor_b.entity_id();

    // Generate pending AI proposal for Tab X inside Window A.
    s.update(|e, w, cx| {
        if let Some(panel) = e.ai_panel.as_ref() {
            panel.input().update(cx, |st, cx| st.set_value("A1 を更新して", w, cx));
        }
        e.ai_send(w, cx);
    });
    for _ in 0..200 {
        if s.with(|e, _| e.ai_chat.proposal().is_some()) {
            break;
        }
        s.wait(30);
        s.settle();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(s.with(|e, _| e.ai_chat.has_proposal_for(&tab_x_handle)), "Q33: proposal targets Tab X");

    // Q33: Move Tab X from Window A to Window B via the single transfer core.
    let outcome = s.update(|e, w, cx| {
        e.transfer_tab_to_other_window(0, win_b, win_b_entity, None, w, cx)
    });
    refresh_all_windows(&mut s);
    assert_eq!(outcome, TransferOutcome::Moved, "Q33: Tab X transferred to Window B");
    assert!(s.with(|e, _| e.ai_chat.proposal().is_some()), "Q33 D39: proposal stays on Window A");
    assert!(!s.with(|e, _| e.tab_is_dirty_at(0)), "Q33: remaining Tab Y in Window A is clean");

    // Click Apply in Window A -> must apply directly to Tab X now living in Window B!
    s.update(|e, _, cx| e.ai_apply_proposal(cx));
    for _ in 0..200 {
        if !s.with(|e, _| e.ai_chat.is_busy())
            && s.with(|e, _| e.ai_chat.proposal().is_none())
            && s.with(|e, _| e.ai_chat.messages.iter().any(|m| m.text.contains("別窓タブへ適用完了")))
        {
            break;
        }
        s.wait(30);
        s.settle();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(
        s.with(|e, _| e.ai_chat.messages.iter().any(|m| m.text.contains("別窓タブへ適用完了"))),
        "Q33: apply round completed"
    );
    assert!(!s.with(|e, _| e.tab_is_dirty_at(0)), "Q33: Tab Y in Window A stayed clean");
    s.with_app(|cx| {
        win_b
            .update(cx, |_, _, cx| {
                let eb = editor_b.read(cx);
                let x_idx = eb.tab_index_by_document_id(tab_x_doc_id).expect("Tab X in Window B");
                assert!(eb.tab_is_dirty_at(x_idx), "Q33: Tab X in Window B received the applied proposal");
                assert!(!eb.tab_is_dirty_at(0), "Q33: Window B's original tab stayed clean");
            })
            .expect("verify Window B after Q33 apply");
    });

    // Q34: While Window A is actively streaming a response, move a new tab out to Window B ->
    // the stream in Window A completes cleanly without being aborted.
    s.update(|e, w, cx| e.new_tab_of_kind(Kind::Presentation, w, cx));
    s.settle();
    let msg_before = s.with(|e, _| e.ai_chat.messages.len());
    slow_stream.store(true, Ordering::Relaxed);
    s.update(|e, w, cx| {
        if let Some(panel) = e.ai_panel.as_ref() {
            panel.input().update(cx, |st, cx| st.set_value("要約して", w, cx));
        }
        e.ai_send(w, cx);
    });
    assert!(s.with(|e, _| e.ai_chat.is_busy()), "Q34: streaming actively in flight before tab move");
    let moved_during_stream = s.update(|e, w, cx| {
        e.transfer_tab_to_other_window(1, win_b, win_b_entity, None, w, cx)
    });
    assert_eq!(moved_during_stream, TransferOutcome::Moved, "Q34: tab moved mid-stream");
    for _ in 0..200 {
        if !s.with(|e, _| e.ai_chat.is_busy()) && s.with(|e, _| e.ai_chat.messages.len() > msg_before + 1) {
            break;
        }
        s.wait(30);
        s.settle();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(!s.with(|e, _| e.ai_chat.is_busy()), "Q34: streaming completed cleanly");
    assert!(
        s.with(|e, _| e.ai_chat.messages.iter().any(|m| m.text.contains("ストリーム完了"))),
        "Q34: streamed assistant reply preserved after tab move"
    );
    slow_stream.store(false, Ordering::Relaxed);
    drop(editor_b);
    drop(s);

    // Q35 (D45): 1-tab Window C with a pending AI proposal -> transferring its sole tab to Window D
    // opens D45 confirmation dialog; Cancel aborts cleanly; Confirm discards proposal, transfers tab, closes C.
    let mut s2 = Scenario::open("test/editing/xlsx-sales.xlsx");
    s2.size(1100., 760.);
    s2.update(|e, w, cx| e.toggle_ai_panel(w, cx));
    s2.settle();
    let win_c_entity = s2.with(|e, _| e.entity_id);
    let tab_z_id = s2.with(|e, _| e.active_document_id());

    s2.with_app(|cx| {
        crate::shell::app::open_window_with(cx, |e, w, cx| e.new_file(Kind::Document, w, cx));
    });
    refresh_all_windows(&mut s2);
    let (win_d, editor_d) = other_editor_windows(&mut s2, win_c_entity)
        .into_iter()
        .next()
        .expect("Window D");
    let win_d_entity = editor_d.entity_id();

    s2.update(|e, w, cx| {
        if let Some(panel) = e.ai_panel.as_ref() {
            panel.input().update(cx, |st, cx| st.set_value("A1 を更新して", w, cx));
        }
        e.ai_send(w, cx);
    });
    for _ in 0..200 {
        if s2.with(|e, _| e.ai_chat.proposal().is_some()) {
            break;
        }
        s2.wait(30);
        s2.settle();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(s2.with(|e, _| e.ai_chat.proposal().is_some() && e.tab_count() == 1));

    // Attempt transfer -> blocked by D45 confirmation dialog!
    let outcome = s2.update(|e, w, cx| {
        e.transfer_tab_to_other_window(0, win_d, win_d_entity, None, w, cx)
    });
    s2.settle();
    assert_eq!(outcome, TransferOutcome::NeedsConfirm, "Q35 D45: 1-tab window with proposal asks first");
    assert!(s2.with(|e, _| e.pending_tab_transfer_open()), "Q35 D45: confirmation dialog open");
    assert_eq!(s2.window_count(), 2, "Q35 D45: source window not closed yet");
    s2.screenshot("q35-d45-transfer-proposal-confirm");

    // Cancel -> everything remains untouched.
    s2.update(|e, _, cx| e.cancel_pending_tab_transfer(cx));
    s2.settle();
    assert!(!s2.with(|e, _| e.pending_tab_transfer_open()));
    assert!(s2.with(|e, _| e.ai_chat.proposal().is_some() && e.tab_count() == 1), "Q35 cancel: proposal & tab kept");
    assert_eq!(s2.window_count(), 2);

    // Retry and Confirm -> transfers tab Z into Window D and closes Window C.
    let outcome = s2.update(|e, w, cx| {
        e.transfer_tab_to_other_window(0, win_d, win_d_entity, None, w, cx)
    });
    assert_eq!(outcome, TransferOutcome::NeedsConfirm);
    let confirmed = s2.update(|e, w, cx| e.confirm_pending_tab_transfer(w, cx));
    s2.settle();
    assert!(confirmed, "Q35 D45: confirmed transfer succeeds");
    assert_eq!(s2.window_count(), 1, "Q35 D45: Window C closed after confirmed transfer");
    s2.with_app(|cx| {
        win_d
            .update(cx, |_, _, cx| {
                let ed = editor_d.read(cx);
                assert_eq!(ed.tab_count(), 2, "Q35: Window D now has 2 tabs");
                assert!(ed.tab_index_by_document_id(tab_z_id).is_some(), "Q35: Tab Z arrived with immutable id");
            })
            .expect("verify Window D");
    });
}

/// Q36 & Q37 (T26 / D46):
/// - Q36: Visual feedback in both light and dark themes for same-window drag, cross-window tab-bar hover,
///   and window-outside detach preview.
/// - Q37: Cancelling drag via Escape, window deactivation, or closing the dragged tab reverts cleanly
///   with zero ghost overlays or empty windows.
fn q36_q37_drag_visuals_light_dark_and_cancel() {
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    // Wide enough (1100 px) that all 3 tabs (3 * 92 px + new-tab controls) fit without horizontal clipping in every locale.
    s.size(1100., 700.);
    s.update(|e, w, cx| {
        w.move_to(point(px(20.), px(40.)));
        e.new_tab_of_kind(Kind::Workbook, w, cx);
        e.new_tab_of_kind(Kind::Presentation, w, cx);
    });
    s.settle();
    let win_a_entity = s.with(|e, _| e.entity_id);
    let orig_ids: Vec<u64> = s.with(|e, _| e.tabs().iter().map(|t| t.document_id).collect());

    // Open Window B to the right for cross-window hover visual check.
    s.with_app(|cx| {
        crate::shell::app::open_window_with(cx, |e, w, cx| {
            e.new_file(Kind::Diagram, w, cx);
            w.move_to(point(px(1160.), px(40.)));
        });
    });
    refresh_all_windows(&mut s);
    let (win_b, editor_b) = other_editor_windows(&mut s, win_a_entity)
        .into_iter()
        .next()
        .expect("Window B");
    let win_b_screen = s.with_app(|cx| {
        win_b
            .update(cx, |_, ow, cx| {
                let b = editor_b.read(cx).tab_bounds_snapshot()[0];
                ow.bounds().origin + point(b.origin.x + px(20.), b.origin.y + px(12.))
            })
            .unwrap()
    });

    // Q36: Capture light and dark screenshots for same-bar drag and outside-detach preview.
    for (dark, tag) in [(false, "light"), (true, "dark")] {
        s.with_app(move |cx| crate::shell::palette::force(dark, cx));
        s.settle();
        let c0 = tab_center(&mut s, 0);
        let c2 = tab_center(&mut s, 2);
        // State 1: same-window drag.
        s.update(|e, w, cx| {
            e.begin_tab_drag_at(0, c0, w);
            e.update_tab_drag_at(c2, w.bounds().origin + c2, w, cx);
        });
        s.settle();
        assert_eq!(s.with(|e, _| e.tab_drag_destination()), Some(TabDragDestination::SameWindow { target: 2 }));
        s.screenshot(&format!("q36-same-bar-{tag}"));

        // State 2: hovering another window's tab bar.
        s.update(|e, w, cx| {
            let local = win_b_screen - w.bounds().origin;
            e.update_tab_drag_at(local, win_b_screen, w, cx);
        });
        refresh_all_windows(&mut s);
        assert!(matches!(
            s.with(|e, _| e.tab_drag_destination()),
            Some(TabDragDestination::OtherWindow { .. })
        ));

        // State 3: outside window (detach preview badge).
        let outside = point(c0.x + px(140.), px(220.));
        s.update(|e, w, cx| {
            e.update_tab_drag_at(outside, w.bounds().origin + outside, w, cx);
        });
        s.settle();
        assert_eq!(s.with(|e, _| e.tab_drag_destination()), Some(TabDragDestination::Detach));
        s.screenshot(&format!("q36-detach-preview-{tag}"));

        // Q37(a): Escape cancels drag cleanly.
        s.key("escape");
        s.settle();
        assert!(s.with(|e, _| e.tab_drag_destination().is_none()), "Q37 Escape: drag cancelled");
        assert_eq!(
            s.with(|e, _| e.tabs().iter().map(|t| t.document_id).collect::<Vec<_>>()),
            orig_ids,
            "Q37 Escape: order unchanged"
        );
        assert_eq!(s.window_count(), 2, "Q37 Escape: no stray window created");
    }
    s.with_app(|cx| crate::shell::palette::release(cx));

    // Q37(b): Cancel on deactivation / external cancel path.
    let c0 = tab_center(&mut s, 0);
    let outside = point(c0.x + px(140.), px(240.));
    s.update(|e, w, cx| {
        e.begin_tab_drag_at(0, c0, w);
        e.update_tab_drag_at(outside, w.bounds().origin + outside, w, cx);
        assert!(e.cancel_tab_drag_now(cx), "Q37 deactivate: cancel_tab_drag_now clears active drag");
    });
    s.settle();
    assert!(s.with(|e, _| e.tab_drag_destination().is_none()));
    assert_eq!(s.window_count(), 2);

    // Q37(c): Closing the dragged tab mid-drag cancels drag without panic or leftover state.
    let c1 = tab_center(&mut s, 1);
    s.update(|e, w, cx| {
        e.begin_tab_drag_at(1, c1, w);
        e.update_tab_drag_at(outside, w.bounds().origin + outside, w, cx);
        assert!(e.tab_drag_destination().is_some());
        e.close_tab(1, w, cx);
    });
    s.settle();
    assert!(s.with(|e, _| e.tab_drag_destination().is_none()), "Q37 close mid-drag: drag cancelled");
    assert_eq!(s.with(|e, _| e.tab_count()), 2, "Q37 close mid-drag: closed cleanly");
    assert_eq!(s.window_count(), 2);
}

/// Q40 & Q42 (T28 / D47):
/// - Q40: Context-menu / menu-equivalent operations (move left, move right, detach to new window,
///   move to other window) produce the exact same state as drag operations via the single transfer core.
/// - Q42: After moving a disk-backed tab across windows, external disk modification notifies ONLY the
///   moved tab once (never duplicated and never on the old window), and autorecover ticks once per interval
///   without duplicate timers.
fn q40_q42_context_menu_transfer_and_watch_autorecover() {
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let dir = temp_dir("q40-q42");
    let f_docx = copy_fixture(&dir, "test/editing/docx-report.docx", "watched.docx");
    let f_xlsx = copy_fixture(&dir, "test/editing/xlsx-sales.xlsx", "sheet.xlsx");

    let mut s = Scenario::open(&f_docx.to_string_lossy());
    s.size(1100., 760.);
    s.update({
        let p = f_xlsx.clone();
        move |e, w, cx| e.open_path_in_new_tab(p, None, w, cx)
    });
    wait_for_loaded(&mut s);
    // Edit xlsx tab so Q42(b) verifies autorecover snapshot writes once after cross-window move.
    s.click_cell("A1");
    s.type_text("Q42-AUTORECOVER");
    s.key("enter");
    s.update(|e, w, cx| e.new_tab_of_kind(Kind::Presentation, w, cx));
    s.settle();

    let win_a_entity = s.with(|e, _| e.entity_id);
    let (id0, id1, id2) = s.with(|e, _| {
        (
            e.tab(0).unwrap().document_id,
            e.tab(1).unwrap().document_id,
            e.tab(2).unwrap().document_id,
        )
    });
    let watched_path = s.with(|e, _| e.tab(0).unwrap().file_path().expect("tab 0 disk path"));

    // Q40: Move right (0 -> 1) then move left (1 -> 0).
    assert!(s.update(|e, w, cx| e.move_tab(0, 1, w, cx)));
    assert_eq!(s.with(|e, _| e.tabs().iter().map(|t| t.document_id).collect::<Vec<_>>()), vec![id1, id0, id2]);
    assert!(s.update(|e, w, cx| e.move_tab(1, 0, w, cx)));
    assert_eq!(s.with(|e, _| e.tabs().iter().map(|t| t.document_id).collect::<Vec<_>>()), vec![id0, id1, id2]);

    // Q40: Detach tab 0 (`watched.docx`) to a new window (Wayland-safe path D47).
    assert!(s.update(|e, w, cx| e.detach_tab_to_new_window(0, w, cx)));
    refresh_all_windows(&mut s);
    assert_eq!(s.window_count(), 2);
    let (win_b, editor_b) = other_editor_windows(&mut s, win_a_entity)
        .into_iter()
        .next()
        .expect("detached Window B");
    let win_b_entity = editor_b.entity_id();

    // Q40: Transfer tab 0 (`id1`, xlsx) from Window A to Window B via menu transfer core.
    let res = s.update(|e, w, cx| e.transfer_tab_to_other_window(0, win_b, win_b_entity, None, w, cx));
    refresh_all_windows(&mut s);
    assert_eq!(res, TransferOutcome::Moved);

    // Q42(a): Modify `watched.docx` externally on disk and trigger external update check on BOTH windows.
    let mut bytes = std::fs::read(&watched_path).expect("read watched.docx");
    bytes.push(0);
    std::fs::write(&watched_path, &bytes).expect("modify watched.docx");

    s.update(|e, _, cx| e.check_external_update(cx));
    s.with_app(|cx| {
        win_b
            .update(cx, |_, _, cx| {
                editor_b.update(cx, |eb, cx| eb.check_external_update(cx));
            })
            .unwrap();
    });

    // Source Window A must NOT have a watch dialog; Window B's moved `watched.docx` tab has exactly 1 dialog.
    assert!(!s.with(|e, _| e.tabs().iter().any(|t| t.watch.dialog)), "Q42: old window does not fire watch");
    s.with_app(|cx| {
        win_b
            .update(cx, |_, ow, cx| {
                editor_b.update(cx, |eb, cx| {
                    let w_idx = eb.tab_index_by_document_id(id0).expect("watched tab in Window B");
                    let x_idx = eb.tab_index_by_document_id(id1).expect("xlsx tab in Window B");
                    assert!(eb.tab(w_idx).unwrap().watch.dialog, "Q42: moved tab receives external update notice");
                    assert!(!eb.tab(x_idx).unwrap().watch.dialog, "Q42: sibling tab unaffected");
                    // Dismissing and checking again for the same disk stamp must NOT re-trigger (no duplicate fire).
                    eb.select_tab(w_idx, ow, cx);
                    eb.dismiss_external_update(cx);
                    assert!(!eb.tab(w_idx).unwrap().watch.dialog, "Q42: dismissed watch dialog clears");
                    eb.check_external_update(cx);
                    assert!(!eb.tab(w_idx).unwrap().watch.dialog, "Q42: same disk change does not fire twice");

                    // Q42(b): Autorecover ticks each tab at most once per interval, even after cross-window move.
                    eb.select_tab(x_idx, ow, cx);
                    eb.tab_mut(x_idx).unwrap().last_autorecover_ms = 0;
                    let now_ms = ibis_office_base::clock::unix_millis();
                    eb.autorecover_tick_told(now_ms, cx);
                    let after_first = eb.tab(x_idx).unwrap().last_autorecover_ms;
                    assert!(after_first > 0, "Q42: moved dirty tab wrote autorecover snapshot once");
                    // Second immediate tick at the same timestamp must be a no-op (no duplicate write).
                    assert!(!eb.autorecover_tick(now_ms), "Q42: immediate second tick does not double-fire");
                    assert_eq!(eb.tab(x_idx).unwrap().last_autorecover_ms, after_first);
                    eb.cleanup_active_autorecover_file();
                });
            })
            .expect("verify Q42 in Window B");
    });
    let _ = std::fs::remove_dir_all(&dir);
}

/// Regression for K0214 Stage 2B real-device outside-window drag (`Q27`/`Q28`/`Q30`/`Q31`/`Q32`):
/// dispatching real GPUI `MouseDown` -> `MouseMove(Left)` -> `MouseUp(Left)` at coordinates outside
/// the source window's viewport (`x > viewport.width`) must still track `update_tab_drag` and invoke
/// `finish_tab_drag` via `window.on_mouse_event` capture (detaching a 2-tab window's tab into a new
/// window, moving a 1-tab window without sticking, and transferring a sole tab onto a non-overlapping
/// target window's tab bar with empty-window auto-close).
fn stage2b_outside_window_pointer_capture_finishes_drag() {
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(920., 680.);
    s.update(|e, w, cx| e.new_tab_of_kind(Kind::Workbook, w, cx));
    s.settle();

    let tab0_id = s.with(|e, _| e.tab(0).unwrap().document_id);
    let tab1_id = s.with(|e, _| e.tab(1).unwrap().document_id);
    let win_a_entity = s.with(|e, _| e.entity_id);
    let c1 = tab_center(&mut s, 1);

    // 1) Q28: Drag tab 1 strictly outside the 920x680 viewport (x = 1080 > 920) via real mouse events.
    s.drag((f32::from(c1.x), f32::from(c1.y)), (1080., 260.));
    refresh_all_windows(&mut s);

    assert_eq!(s.window_count(), 2, "outside-window drag must detach tab into a 2nd window");
    assert_eq!(s.with(|e, _| e.tab_count()), 1, "source window must have 1 tab left after detach");
    assert!(
        s.with(|e, _| e.tab_drag_destination().is_none()),
        "tab_drag_destination must be cleared after outside-window release"
    );
    assert!(
        !s.update(|e, _, cx| e.cancel_tab_drag_now(cx)),
        "tab_drag must already be cleared after outside-window release"
    );
    let (win_b, detached_editor) = other_editor_windows(&mut s, win_a_entity)
        .into_iter()
        .next()
        .expect("detached window must exist");
    assert_eq!(
        s.with_app(|cx| detached_editor.read(cx).active_document_id()),
        tab1_id,
        "detached window must hold the dragged tab's immutable document_id"
    );

    // 2) Q32 (D44): Drag the sole remaining tab of source window strictly outside the viewport:
    // must finish cleanly without spawning a 3rd window or leaving drag stuck.
    let c0 = tab_center(&mut s, 0);
    s.drag((f32::from(c0.x), f32::from(c0.y)), (1080., 320.));
    refresh_all_windows(&mut s);

    assert_eq!(s.window_count(), 2, "D44 outside-window drop of 1-tab window must not spawn a 3rd window");
    assert_eq!(s.with(|e, _| e.tab_count()), 1, "sole tab remains in source window");
    assert!(
        s.with(|e, _| e.tab_drag_destination().is_none()),
        "1-tab outside-window drop must clear tab_drag_destination"
    );
    assert!(
        !s.update(|e, _, cx| e.cancel_tab_drag_now(cx)),
        "1-tab outside-window drop must already clear tab_drag"
    );

    // 3) Q27/Q30/Q31: Place Window B strictly to the right of Window A (non-overlapping) and drag
    // Window A's sole tab onto Window B's tab bar using real GPUI mouse events.
    s.update(|_, w, _| w.move_to(point(px(0.), px(0.))));
    s.update_window(win_b, |w, _| w.move_to(point(px(1000.), px(0.))));
    refresh_all_windows(&mut s);
    let target_screen_pos = s.with_app(|cx| {
        win_b
            .update(cx, |_, ow, cx| {
                let b_tabs = detached_editor.read(cx).tab_bounds_snapshot();
                let t0 = b_tabs[0];
                ow.bounds().origin
                    + point(
                        t0.origin.x + px(f32::from(t0.size.width) * 0.5),
                        t0.origin.y + px(f32::from(t0.size.height) * 0.5),
                    )
            })
            .expect("read Window B tab bounds")
    });
    let wa_origin = s.update(|_, w, _| w.bounds().origin);
    let target_in_wa_local = target_screen_pos - wa_origin;
    assert!(
        f32::from(target_in_wa_local.x) > 920.,
        "Window B tab bar must be strictly outside Window A's 920px viewport"
    );
    let c0_again = tab_center(&mut s, 0);
    s.drag(
        (f32::from(c0_again.x), f32::from(c0_again.y)),
        (f32::from(target_in_wa_local.x), f32::from(target_in_wa_local.y)),
    );
    refresh_all_windows(&mut s);

    assert_eq!(
        s.window_count(),
        1,
        "Q27/Q30/Q31: real outside-window drag onto non-overlapping Window B must transfer and auto-close Window A"
    );
    let b_ids: Vec<_> = s.with_app(|cx| {
        let e = detached_editor.read(cx);
        (0..e.tab_count()).map(|i| e.tab(i).unwrap().document_id).collect()
    });
    assert_eq!(b_ids.len(), 2, "Window B must hold both tabs after real-event cross-window drop");
    assert!(b_ids.contains(&tab0_id) && b_ids.contains(&tab1_id), "both document_ids preserved");
}
