// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Shapes copied and pasted in Office's own clipboard format (DrawingML; the OS side is `native_shape_clipboard`),
//! the same on every screen. Where the pasted shapes go is the screen's to say: into the text of a flowing document
//! (`FormatEditor::paste_shapes_in_text`), or on the page at the place `FormatEditor::place_pasted_shapes` gives.
#[cfg(headless_export)]
use crate::native_shape_clipboard::image_fallback;
use crate::native_shape_clipboard::{read, write};
use crate::editor::BaseEditor;
use gpui_kit::*;
use ibis_doc_model::{Command, Fill, MediaId, ShapeKind, TextBody};

thread_local! {
    /// The shapes of the last copy in a document, with the native bytes that went to the clipboard: 縦中横 (Word's, `w:eastAsianLayout`)
    /// is not in those bytes, so a paste into a document that finds the same bytes takes it back from here. Pasted anywhere else
    /// (a presentation, a workbook, another program) the text has none.
    static TATE_SIDE: std::cell::RefCell<Option<(Vec<u8>, Vec<ibis_doc_model::Shape>)>> = const { std::cell::RefCell::new(None) };
    /// Shapes Office's clipboard format cannot carry (a chart: its part and its references to the cells are not in GVML), kept with
    /// the stamp of what the copy put on the system clipboard (the picture, the text): pasted, in any document and on any screen,
    /// while the clipboard still holds that; anything copied since (here or in another program) ends it.
    /// The editor copied in, too: a chart pasted in the same file is noted as a copy of its chart, for saving (`Source::note_chart_copy`).
    /// A chart pasted in another file is saved from the part of the file it was copied from (`ForeignChart`, the file as saved at the copy).
    static KEPT: std::cell::RefCell<Option<(u64, EntityId, Vec<ibis_doc_model::Shape>, Vec<(ibis_doc_model::ShapeId, ibis_formats::ForeignChart)>)>> = const { std::cell::RefCell::new(None) };
}

/// The groups all of whose shapes are among `shapes` (outermost first; a group only partly copied gives its inner groups that are wholly).
// limit-ok: a group's nest is kept within MAX_PARSE_DEPTH by every reader and by `Slide::valid_groups`
fn copied_groups(groups: &[ibis_doc_model::ShapeGroup], shapes: &[ibis_doc_model::Shape]) -> Vec<ibis_doc_model::ShapeGroup> {
    use ibis_doc_model::GroupMember;
    // limit-ok: as above (a group's nest)
    fn whole(group: &ibis_doc_model::ShapeGroup, shapes: &[ibis_doc_model::Shape]) -> bool {
        group.children.iter().all(|c| match c {
            GroupMember::Shape(id) => shapes.iter().any(|s| s.id == *id),
            GroupMember::Group(inner) => whole(inner, shapes),
        })
    }
    let mut out = Vec::new();
    for g in groups {
        if whole(g, shapes) {
            out.push(g.clone());
        } else {
            let inner: Vec<_> = g.children.iter().filter_map(|c| match c {
                GroupMember::Group(inner) => Some((**inner).clone()),
                GroupMember::Shape(_) => None,
            }).collect();
            out.extend(copied_groups(&inner, shapes));
        }
    }
    out
}

/// A table as text: its cells' text a tab apart (a cell's paragraphs a space apart), its rows a line apart; a merged cell's place is empty.
fn table_text(table: &ibis_doc_model::Table) -> String {
    table
        .rows
        .iter()
        .map(|r| r.cells.iter().map(|c| if c.merged { String::new() } else { c.text.paragraphs.iter().map(|p| p.text()).collect::<Vec<_>>().join(" ") }).collect::<Vec<_>>().join("	"))
        .collect::<Vec<_>>()
        .join("
")
}

/// Gives the runs of `body` the 縦中横 the runs of `from` have (same paragraphs, same texts), or takes it away (`None`).
fn carry_tate_chu_yoko(body: &mut TextBody, from: Option<&TextBody>) {
    for (i, p) in body.paragraphs.iter_mut().enumerate() {
        let source = from.and_then(|b| b.paragraphs.get(i));
        for (k, r) in p.runs.iter_mut().enumerate() {
            r.style.tate_chu_yoko = source.and_then(|s| s.runs.get(k)).filter(|s| s.text == r.text).and_then(|s| s.style.tate_chu_yoko);
        }
    }
}

impl BaseEditor {
    pub fn paste_office_shapes(&mut self, cx: &mut Context<Self>) -> bool {
        let now = Self::system_clipboard_stamp(cx);
        let local = KEPT.with(|k| k.borrow().clone()).filter(|(stamp, _, _, _)| *stamp == now);
        let same_file = local.as_ref().is_some_and(|(_, editor, _, _)| *editor == cx.entity_id());
        let other_files: Vec<(ibis_doc_model::ShapeId, ibis_formats::ForeignChart)> = local.as_ref().filter(|_| !same_file).map(|l| l.3.clone()).unwrap_or_default();
        let mut own_kinds: Option<Vec<ShapeKind>> = None;
        let (bytes, foreign, mut shapes) = if let Some((stamp, _, kept, _)) = local {
            (stamp.to_le_bytes().to_vec(), ibis_doc_model::Presentation::default(), kept)
        } else {
            let Some(bytes) = read() else {
                return false;
            };
            let Ok(opened) = ibis_formats::shape_clipboard::read_gvml(bytes.clone()) else {
                return false;
            };
            let foreign = opened.presentation;
            let Some(slide) = foreign.slides.first() else {
                return false;
            };
            if slide.shapes.is_empty() {
                return false;
            }
            // Tables pasted in a sheet are cells (W4a: Excel takes a slide's or a document's table as cells), from the text that comes with them.
            if self.presentation().workbook.is_some() && slide.shapes.iter().all(|s| matches!(s.kind, ShapeKind::Table(_))) {
                return false;
            }
            let shapes = slide.shapes.clone();
            // Copied in this file: the shapes as they were here (their theme's colours, their text as it was), in the clipboard's order (that of `write`).
            own_kinds = self
                .own_copy
                .as_ref()
                .filter(|(b, own)| *b == bytes && own.len() == shapes.len())
                .map(|(_, own)| own.iter().map(|s| s.kind.clone()).collect());
            (bytes, foreign, shapes)
        };
        let paste_stamp=crate::paste_placement::stamp(&bytes);
        let mut map = std::collections::HashMap::new();
        // The file's own shapes refer to the file's own pictures.
        for media in foreign.media.iter().filter(|_| own_kinds.is_none()) {
            let id = self
                .document
                .ids()
                .add_media(media.format, media.data.clone());
            self.resources.add_picture(id, media.format, &media.data);
            map.insert(media.id, id);
        }
        let remap = |id: &mut MediaId| {
            if let Some(new) = map.get(id) {
                *id = *new;
            }
        };
        let fill = |fill: &mut Fill| match fill {
            Fill::Image(id) | Fill::TileImage { media: id, .. } => remap(id),
            Fill::Blip(b) => remap(&mut b.media),
            _ => {}
        };
        let text = |body: &mut TextBody| {
            for p in &mut body.paragraphs {
                if let Some(id) = p.bullet.as_mut().and_then(|b| b.picture.as_mut()) {
                    remap(id);
                }
            }
        };
        // 縦中横 stays in the document it was copied in; anywhere else the text has none.
        let side = TATE_SIDE.with(|t| t.borrow().clone()).filter(|(b, _)| self.presentation().flow.is_some() && *b == bytes);
        for (i, shape) in shapes.iter_mut().enumerate() {
            let from = side.as_ref().and_then(|(_, s)| s.get(i));
            match &mut shape.kind {
                ShapeKind::Auto(a) => {
                    if let Some(body) = &mut a.text {
                        carry_tate_chu_yoko(body, from.and_then(|f| f.text_body()));
                    }
                }
                ShapeKind::TextBox(body) => carry_tate_chu_yoko(body, from.and_then(|f| f.text_body())),
                _ => {}
            }
        }
        let mut flow_shape_id = self.presentation().flow.as_ref().map(|doc| doc.new_shape_id());
        let mut new_ids = std::collections::HashMap::new();
        for shape in &mut shapes {
            let original = shape.id;
            shape.id = if let Some(id) = flow_shape_id.as_mut() {
                let value = *id;
                *id += 1;
                ibis_doc_model::ShapeId(value)
            } else {
                self.document.ids().new_shape_id()
            };
            new_ids.insert(original, shape.id);
            if same_file
                && matches!(shape.kind, ShapeKind::Chart(_))
                && let Some(source) = &self.source
            {
                source.note_chart_copy(original, shape.id);
            }
            if let Some((_, chart)) = other_files.iter().find(|(id, _)| *id == original)
                && let Some(source) = &self.source
            {
                source.note_foreign_chart(shape.id, chart.clone());
            }
            match &mut shape.kind {
                ShapeKind::Picture(p) => remap(&mut p.media),
                ShapeKind::Auto(a) => {
                    fill(&mut a.fill);
                    if let Some(body) = &mut a.text {
                        text(body);
                    }
                }
                ShapeKind::TextBox(body) => text(body),
                ShapeKind::Table(t) => {
                    for cell in t.rows.iter_mut().flat_map(|r| &mut r.cells) {
                        fill(&mut cell.fill);
                        text(&mut cell.text);
                    }
                }
                _ => {}
            }
        }
        if let Some(kinds) = own_kinds {
            for (shape, kind) in shapes.iter_mut().zip(kinds) {
                shape.kind = kind;
            }
        } else if !same_file {
            // A colour that follows the theme (`a:schemeClr` on the clipboard) is the theme's of the file pasted in, as its letters' theme font is (`read_gvml`): Office's
            // paste keeps the reference (Use Destination Theme). Read, it was the clipboard's theme's (a blank presentation's accent 1, 156082).
            let colors = self.presentation().theme_colors.clone();
            if !colors.is_empty() {
                for shape in &mut shapes {
                    shape.retheme(&colors);
                }
            }
        }
        // The groups among them, of the new ids (W4a: Office pastes a slide's group as a group; Word too, #367).
        let pasted_groups = |existing: &[ibis_doc_model::ShapeGroup]| -> Vec<ibis_doc_model::ShapeGroup> {
            let Some(theirs) = foreign.slides.first().filter(|s| !s.groups.is_empty()) else { return Vec::new() };
            let mut used = ibis_doc_model::shape_group::native_ids(existing);
            theirs.groups.iter().map(|g| ibis_doc_model::shape_group::copy_group(g, &new_ids, &mut used)).collect()
        };
        if let Some(doc) = self.presentation().flow.as_ref() {
            let groups = pasted_groups(&doc.shape_groups);
            return crate::format::with_format!(self, paste_shapes_in_text(self, shapes, groups, cx));
        }
        crate::format::with_format!(self, place_pasted_shapes(self, &mut shapes, paste_stamp));
        let start = self.slide().shapes.len();
        let owner = self.current_slide;
        let ids = shapes.iter().map(|s| s.id).collect();
        let mut commands: Vec<Command> = shapes
            .into_iter()
            .enumerate()
            .map(|(i, shape)| Command::InsertShape { slide: owner, shapes: vec![(start + i, shape)] })
            .collect();
        let theirs = pasted_groups(&self.slide().groups);
        if !theirs.is_empty() {
            let mut groups = self.slide().groups.clone();
            groups.extend(theirs);
            commands.push(Command::SetShapeGroups { slide: owner, groups });
        }
        self.run(commands, cx);
        self.set_selection(ids);
        cx.notify();
        true
    }
}

impl BaseEditor {
    pub fn copy_office_shapes(
        &mut self,
        shapes: &[ibis_doc_model::Shape],
        cx: &mut Context<Self>,
    ) -> bool {
        if shapes.is_empty() {
            return false;
        }
        // A document's groups go with its shapes as the slide's and the sheet's do (#367).
        let groups = match self.presentation().flow.as_ref() {
            Some(doc) => copied_groups(&doc.shape_groups, shapes),
            None => copied_groups(&self.slide().groups, shapes),
        };
        let native = ibis_formats::shape_clipboard::write_gvml_grouped(self.presentation(), shapes, &groups).ok();
        // A chart: Office's format cannot carry it, so the shapes are kept here for a paste (`KEPT`); the picture and the text still go to the clipboard.
        let kept = native.is_none() && shapes.iter().any(|s| matches!(s.kind, ShapeKind::Chart(_)));
        if native.is_none() && !kept {
            return false;
        }
        if let Some(native) = &native
            && self.presentation().flow.is_some()
        {
            TATE_SIDE.with(|t| *t.borrow_mut() = Some((native.clone(), shapes.to_vec())));
        }
        // Without groups only: a group's shapes go to the clipboard in the group's order, not the selection's.
        let pictures = shapes.iter().any(|s| match &s.kind {
            ShapeKind::Picture(_) => true,
            ShapeKind::Auto(a) => a.fill.media().is_some() || a.text.as_ref().is_some_and(|b| b.paragraphs.iter().any(|p| p.bullet.as_ref().is_some_and(|b| b.picture.is_some()))),
            ShapeKind::TextBox(b) => b.paragraphs.iter().any(|p| p.bullet.as_ref().is_some_and(|b| b.picture.is_some())),
            ShapeKind::Table(_) => true,
            _ => false,
        });
        self.own_copy = native.as_ref().filter(|_| groups.is_empty() && !pictures).map(|n| (n.clone(), shapes.to_vec()));
        // A table's text is its cells, a tab apart, a row a line (as Office's): a sheet pastes it as cells (W4a).
        let text = shapes
            .iter()
            .filter_map(|s| match &s.kind {
                ShapeKind::Table(t) => Some(table_text(t)),
                _ => s.text_body().map(|b| b.text()),
            })
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        let mut entries = Vec::new();
        #[cfg(headless_export)]
        if let Some(image) = image_fallback(self.presentation(), shapes) {
            entries.push(ClipboardEntry::Image(image));
        }
        if !text.is_empty() {
            entries.extend(
                ClipboardItem::new_string(text.clone())
                    .entries()
                    .iter()
                    .cloned(),
            );
        }
        // GPUI's native macOS multi-entry writer keeps only strings. Write
        // the image first (DIB as well on Windows), then append text/native
        // formats without clearing that image representation.
        let simulated = crate::native_shape_clipboard::is_simulated();
        if !simulated
            && cfg!(any(target_os = "macos", windows))
            && let Some(ClipboardEntry::Image(image)) = entries
                .iter()
                .find(|e| matches!(e, ClipboardEntry::Image(_)))
        {
            cx.write_to_clipboard(ClipboardItem::new_image(image));
        } else {
            cx.write_to_clipboard(ClipboardItem { entries });
        }
        match &native {
            Some(native) => {
                let _ = write(native, (!text.is_empty()).then_some(text.as_str()));
                KEPT.with(|k| *k.borrow_mut() = None);
            }
            None => {
                let stamp = Self::system_clipboard_stamp(cx);
                let charts = self.source.as_ref().map_or_else(Vec::new, |source| {
                    {
                    // The file it is in on disk: a workbook it is pasted in links to it (GitHub issue #367, as Excel does).
                    let path = self.file_path();
                    let name = self.workbook_display_name();
                    shapes.iter().filter(|s| matches!(s.kind, ShapeKind::Chart(_))).filter_map(|s| Some((s.id, ibis_formats::ForeignChart { path: path.clone(), name: name.clone(), ..source.foreign_chart(self.presentation(), s.id)? }))).collect()
                }
                });
                KEPT.with(|k| *k.borrow_mut() = Some((stamp, cx.entity_id(), shapes.to_vec(), charts)));
            }
        }
        // The shapes are what was copied last, on every screen (⌘V over a text being edited pastes them as shapes: `paste_edited_text`).
        self.stamp_shape_clipboard(cx);
        true
    }
}
