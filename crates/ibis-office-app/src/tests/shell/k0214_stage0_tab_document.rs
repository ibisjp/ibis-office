// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0214 / K0213 Stage 0 (`tasks/doc/test-design/K0213-K0214-shared-foundation-notes.md` §1 & §4):
//! Verifies the two-layer separation between window-level state on `BaseEditor` (AI conversation D39,
//! chrome/geometry, entity_id) and document-owned state on `TabDocument` (`tabs: Vec<TabDocument>`
//! with initial length 1, transparent active-tab switching, immutable non-reused `document_id` `w<n>`
//! D38/Q17, and D35 right-neighbour-first tab removal).

use crate::shell::host_editor::HostBinding;
use crate::shell::scenario::Scenario;
use crate::shell::tab_document::{TabDocument, format_document_id, parse_document_id};
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0214_stage0_tab_document_two_layer_and_immutable_ids", stage0_two_layer_and_ids),
    ]
}

fn make_tab(
    kind: Kind,
    name: &str,
    zoom: f32,
    read_only: bool,
    soft_proof: bool,
    panel_message: Option<&str>,
    host_version: Option<&str>,
    window: &mut gpui_kit::Window,
    cx: &mut gpui_kit::Context<crate::shell::editor::BaseEditor>,
) -> TabDocument {
    let mut tab = TabDocument::new_for_kind(kind, window, cx).expect("TabDocument::new_for_kind");
    tab.file_name = Some(name.to_string().into());
    tab.zoom = Some(zoom);
    tab.read_only = read_only;
    tab.set_soft_proof(soft_proof);
    tab.panel_message = panel_message.map(|s| s.to_string().into());
    tab.host.binding = host_version.map(|v| HostBinding::primary(Some("folder-1".into()), v.to_string()));
    tab
}

fn stage0_two_layer_and_ids() {
    let mut s = Scenario::start_view();
    s.update(|e, w, cx| e.new_file(Kind::Document, w, cx));
    s.size(1200., 800.);
    s.settle();

    // 1. Initial single-tab invariant & backwards-compatible `w<entity_id>` handle (Stage 0).
    let (entity_u64, id0) = s.with(|e, _| {
        assert_eq!(e.tab_count(), 1, "Stage 0 starts with exactly 1 tab");
        assert_eq!(e.active_tab_index(), 0, "Stage 0 active_tab starts at 0");
        assert_eq!(e.active_document_id(), e.entity_id.as_u64(), "initial tab preserves w<entity_id>");
        assert_eq!(e.active_document_id_string(), format!("w{}", e.entity_id.as_u64()));
        assert_eq!(parse_document_id(&e.active_document_id_string()), Some(e.active_document_id()));
        (e.entity_id.as_u64(), e.active_document_id())
    });
    assert!(s.update(|e, _, _| e.take_tab(0).is_none()), "cannot take the last remaining tab");
    assert_eq!(s.with(|e, _| e.tab_count()), 1);

    // Set distinct per-document and per-window values on tab 0.
    s.update(|e, _, _| {
        e.file_name = Some("doc-a.docx".into());
        e.zoom = Some(1.25);
        e.read_only = false;
        e.set_soft_proof(true);
        e.panel_message = Some("notice-a".into());
        e.host.binding = Some(HostBinding::primary(Some("f0".into()), "v1".into()));
        // Window-level fields (must stay invariant across tab switches).
        e.sidebar_width = 412.0;
        e.show_menu_bar = true;
        e.show_toolbar = true;
    });

    // 2. Push tab 1 (XLSX) and tab 2 (PPTX); verify monotonic distinct immutable IDs.
    let (id1, id2) = s.update(|e, w, cx| {
        let t1 = make_tab(Kind::Workbook, "sheet-b.xlsx", 1.75, true, false, Some("notice-b"), Some("v2"), w, cx);
        let id1 = t1.document_id;
        assert_eq!(e.push_tab(t1), 1);

        let t2 = make_tab(Kind::Presentation, "deck-c.pptx", 0.8, false, true, None, None, w, cx);
        let id2 = t2.document_id;
        assert_eq!(e.push_tab(t2), 2);
        (id1, id2)
    });
    assert_ne!(id0, id1);
    assert_ne!(id1, id2);
    assert_ne!(id0, id2);
    assert!(id2 > id1, "newly allocated document_ids strictly increase: {id1} -> {id2}");

    // 3. Switch tabs 0 -> 1 -> 2 -> 0: document-owned state switches via Deref while window state persists.
    s.update(|e, _, _| {
        assert_eq!(e.tab_count(), 3);
        assert!(e.switch_tab(1));
        assert_eq!(e.active_tab_index(), 1);
        assert_eq!(e.active_document_id(), id1);
        assert_eq!(e.active_document_id_string(), format_document_id(id1));
        assert_eq!(e.file_name.as_deref(), Some("sheet-b.xlsx"));
        assert_eq!(e.zoom, Some(1.75));
        assert!(e.read_only);
        assert!(!e.soft_proof());
        assert_eq!(e.panel_message.as_deref(), Some("notice-b"));
        assert_eq!(e.host.binding.as_ref().map(|b| b.version.as_str()), Some("v2"));
        assert_eq!(e.format.kind(), Kind::Workbook);
        // Window state unchanged.
        assert_eq!(e.sidebar_width, 412.0);
        assert_eq!(e.entity_id.as_u64(), entity_u64);

        assert!(e.switch_tab(2));
        assert_eq!(e.active_document_id(), id2);
        assert_eq!(e.file_name.as_deref(), Some("deck-c.pptx"));
        assert_eq!(e.zoom, Some(0.8));
        assert!(!e.read_only);
        assert!(e.host.binding.is_none());
        assert_eq!(e.format.kind(), Kind::Presentation);
        assert_eq!(e.sidebar_width, 412.0);

        assert!(!e.switch_tab(99), "out-of-bounds switch_tab returns false");
        assert_eq!(e.active_tab_index(), 2);

        // Lookup by immutable document_id works regardless of active tab.
        assert_eq!(e.tab_index_by_document_id(id0), Some(0));
        assert_eq!(e.tab_by_document_id(id0).and_then(|t| t.file_name.as_deref()), Some("doc-a.docx"));
        assert_eq!(e.tab_index_by_document_id(id1), Some(1));
        assert_eq!(e.tab_by_document_id(id1).and_then(|t| t.file_name.as_deref()), Some("sheet-b.xlsx"));
    });

    // 4. D35 tab removal (right neighbour first, else left) & D38/Q17 closed IDs never reused.
    let id3 = s.update(|e, w, cx| {
        assert!(e.switch_tab(1));
        let removed1 = e.take_tab(1).expect("remove middle tab 1");
        assert_eq!(removed1.document_id, id1);
        assert_eq!(e.tab_count(), 2);
        // Right neighbour (old tab 2 -> index 1) becomes active with its immutable id2.
        assert_eq!(e.active_tab_index(), 1);
        assert_eq!(e.active_document_id(), id2);
        assert!(e.tab_by_document_id(id1).is_none());

        // Remove trailing active tab 1 -> left neighbour (index 0, id0) becomes active.
        let removed2 = e.take_tab(1).expect("remove trailing tab");
        assert_eq!(removed2.document_id, id2);
        assert_eq!(e.tab_count(), 1);
        assert_eq!(e.active_tab_index(), 0);
        assert_eq!(e.active_document_id(), id0);
        assert_eq!(e.file_name.as_deref(), Some("doc-a.docx"));

        // Re-creating a tab after closing never reuses closed IDs id1 or id2.
        let t3 = make_tab(Kind::Diagram, "draw-d.vsdx", 1.0, false, true, None, None, w, cx);
        let id3 = t3.document_id;
        assert!(id3 > id2 && id3 != id1 && id3 != id2, "closed IDs must never be reused: {id1}, {id2}, {id3}");
        id3
    });
    assert!(id3 > id2);
}
