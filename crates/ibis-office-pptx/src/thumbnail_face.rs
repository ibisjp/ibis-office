// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #392: the picture of a slide in the slide list (its backdrop and its shapes) is a view of its own that GPUI draws again only when it is told to (`cached`), not an element tree built
//! again for every draw of the window (every key, every blink of the caret). A face is told when what it shows may have changed, which is worked out **when the editor is notified, before the
//! draw** (a view notified while the window is being drawn is only drawn again at the draw after it):
//! 1. the document changed (`Document::change_serial`) and the slide is not what the face last drew (`Slide` is compared with the copy the face kept);
//! 2. the thumbnails' scale changed (the list was widened or narrowed);
//! 3. a picture was made or let go of (`Preload::generation`: the face asks for its pictures again, and draws them when they are there),
//! 4. the fonts changed (`fonts_generation`: every line is measured again), or the typefaces drawn for others (`layout_generation`, K0435).
//!
//! A face that is not in the list as it was last drawn (scrolled out, its slide gone) is let go of, and made again when its card is in view.

use std::collections::HashMap;

use gpui_kit::*;
use ibis_doc_model::{Slide, SlideId};

use crate::ext::*;
use crate::render::shape_view::{shape_element, slide_backdrop};
use crate::shell::editor::BaseEditor;

/// The view of one thumbnail's picture.
pub(crate) struct ThumbnailFace {
    editor: WeakEntity<BaseEditor>,
    slide: SlideId,
    /// The scale the thumbnail was drawn at (thumbnail pixels for a slide's EMU).
    scale: f32,
    /// What the face drew last (compared with the slide as it is, to tell whether the face is to be drawn again).
    drawn: Option<Slide>,
    /// The decoded pictures the face drew: held for as long as the face shows them (a cached view keeps no element tree, so without this the picture cache drops them as not in use and the
    /// face would replay a picture that is gone).
    held: Vec<std::sync::Arc<RenderImage>>,
}

/// The faces of a presentation's slide list, and what they were last worked out against.
#[derive(Default)]
pub(crate) struct Faces {
    by_slide: HashMap<SlideId, Entity<ThumbnailFace>>,
    /// The slides whose cards were built in the last draw of the list.
    shown: Vec<SlideId>,
    serial: u64,
    generation: u64,
    /// `shape_view::fonts_generation()` the faces were drawn with: a text system that was replaced or fonts that were added change every line.
    /// And the `Resources::layout_generation`, which another typeface drawn for one of the document's moves (K0435).
    fonts: (u64, usize),
    watching: bool,
    /// The cards (by slide) of the last draw of the list, each with what it shows (`CardLook`).
    cards: HashMap<SlideId, (Entity<ThumbnailCard>, crate::thumbnails::CardLook)>,
}

/// The view of one card of the slide list (#392 T13): built when it is new, when its look changed (a new card: `thumbnail_card`) or when its face is told to draw again (a view's notification
/// makes the views it is in be drawn again), not for a draw that changed nothing of it (the caret's blink, twice a second).
pub(crate) struct ThumbnailCard {
    editor: WeakEntity<BaseEditor>,
    slide: SlideId,
    look: crate::thumbnails::CardLook,
    scale: f32,
}

impl Render for ThumbnailCard {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::shell::frame_stats::count("thumbnail_card");
        // As the face's: drawn in the layout of the draw, after the editor's frame guard was let go of; its pictures are the thumbnails' (#323).
        let _frame = crate::render::picture_cache::continue_draw();
        let Some(editor) = self.editor.upgrade() else { return div().into_any_element() };
        let (id, look, scale) = (self.slide, self.look, self.scale);
        ibis_office_base::body_picture::thumbnails(|| editor.update(cx, |editor, cx| editor.thumbnail_card_body(id, look, scale, cx)))
    }
}

impl Render for ThumbnailFace {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::shell::frame_stats::count("thumbnail_face");
        if self.drawn.is_none() {
            crate::shell::frame_stats::count("face_first_render");
        }
        // GPUI draws this view in the layout of the draw, after the editor's frame guard was let go of: its pictures are the draw's frame's, not a frame of their own.
        let _frame = crate::render::picture_cache::continue_draw();
        let Some(editor) = self.editor.upgrade() else { return div().into_any_element() };
        let editor = editor.read(cx);
        let Some(slide) = editor.presentation().slide(self.slide) else { return div().into_any_element() };
        self.drawn = Some(slide.clone());
        let scale = self.scale;
        // The card is the window's thumbnail whenever its pictures are asked for, built or painted (#323: the body's pictures come first).
        let ready = editor.resources.preload.slide_ready_asking(slide);
        if !ready {
            crate::shell::frame_stats::count("face_not_ready");
            return div().relative().size_full().into_any_element();
        }
        editor.resources.set_wrap(slide);
        let ((backdrop, shapes), held) = editor.resources.holding_pictures(|| {
            let shapes: Vec<AnyElement> = slide.shown_shapes().map(|shape| shape_element(shape, shape.frame, scale, &editor.resources, None)).collect();
            (slide_backdrop(slide, scale, &editor.resources), shapes)
        });
        self.held = held;
        div().relative().size_full().child(backdrop).children(shapes).into_any_element()
    }
}

#[ibis_office_macros::editor_ext(ThumbnailFaces)]
impl BaseEditor {
    /// The scale the thumbnail of `slide` is drawn at in a list of the width it has now.
    pub(crate) fn thumbnail_scale(&self, slide: &Slide) -> f32 {
        let size = self.presentation().size_of(slide);
        let thumb_w = self.thumbnail_width();
        (thumb_w / size.width.max(1) as f32).min(thumb_w / size.height.max(1) as f32)
    }

    /// The face of the card of slide `id`, as an element (made when there is none), drawn again only when told (`sync_thumbnail_faces`).
    pub(crate) fn thumbnail_face(&self, id: SlideId, scale: f32, cx: &mut Context<Self>) -> AnyElement {
        let Some(state) = self.pptx() else { return div().into_any_element() };
        let mut faces = state.thumb_faces.borrow_mut();
        if !faces.watching {
            faces.watching = true;
            faces.serial = self.document.change_serial();
            faces.generation = self.resources.preload.generation();
            faces.fonts = (ibis_office_render::shape_view::fonts_generation(), self.resources.layout_generation);
            // Every notification of the editor: what changed for the faces is worked out before the draw it asks for.
            let me = cx.entity();
            cx.observe(&me, |this, _, cx| this.sync_thumbnail_faces(cx)).detach();
        }
        let editor = cx.entity().downgrade();
        let face = faces.by_slide.entry(id).or_insert_with(|| {
            crate::shell::frame_stats::count("face_created");
            cx.new(|_| ThumbnailFace { editor, slide: id, scale, drawn: None, held: Vec::new() })
        }).clone();
        faces.shown.push(id);
        face.cached(StyleRefinement::default().size_full()).into_any_element()
    }

    /// The card of slide `id` with `look`, as a view: the one of the last draw when it shows the same, else a new one (built in this draw). Its face is kept with it.
    pub(crate) fn thumbnail_card(&self, id: SlideId, look: crate::thumbnails::CardLook, scale: f32, cx: &mut Context<Self>) -> Entity<ThumbnailCard> {
        let Some(state) = self.pptx() else { unreachable!("a card of the slide list is a presentation's") };
        let mut faces = state.thumb_faces.borrow_mut();
        // The face is in the list whether the card is built or not (a card that is not built does not ask for it).
        faces.shown.push(id);
        if let Some((card, was)) = faces.cards.get(&id)
            && *was == look
            && (card.read(cx).scale - scale).abs() <= f32::EPSILON
        {
            return card.clone();
        }
        let editor = cx.entity().downgrade();
        let card = cx.new(|_| ThumbnailCard { editor, slide: id, look, scale });
        faces.cards.insert(id, (card.clone(), look));
        card
    }

    /// Before the list is built: the faces of the last draw that are not in this one are let go of.
    pub(crate) fn begin_thumbnail_faces(&self) {
        if let Some(state) = self.pptx() {
            state.thumb_faces.borrow_mut().shown.clear();
        }
    }

    /// After the list is built: the faces of cards that were not in it are let go of.
    pub(crate) fn end_thumbnail_faces(&self) {
        if let Some(state) = self.pptx() {
            let mut faces = state.thumb_faces.borrow_mut();
            let shown = std::mem::take(&mut faces.shown);
            faces.by_slide.retain(|id, _| shown.contains(id));
            faces.cards.retain(|id, _| shown.contains(id));
            faces.shown = shown;
        }
    }

    /// The editor was notified: the faces that show something other than what they drew are notified, so that they are drawn again in the draw that follows.
    pub(crate) fn sync_thumbnail_faces(&mut self, cx: &mut Context<Self>) {
        let (serial, generation, fonts) = (self.document.change_serial(), self.resources.preload.generation(), (ibis_office_render::shape_view::fonts_generation(), self.resources.layout_generation));
        let Some(state) = self.pptx() else { return };
        let (to_notify, scale_now): (Vec<Entity<ThumbnailFace>>, Vec<(SlideId, f32)>) = {
            let mut faces = state.thumb_faces.borrow_mut();
            let (document_changed, pictures_changed) = (serial != faces.serial, generation != faces.generation || fonts != faces.fonts);
            faces.serial = serial;
            faces.generation = generation;
            faces.fonts = fonts;
            let mut tell = Vec::new();
            for id in faces.shown.clone() {
                let Some(face) = faces.by_slide.get(&id) else { continue };
                let slide = self.presentation().slide(id);
                let face_state = face.read(cx);
                let differs = slide.is_none_or(|slide| {
                    pictures_changed
                        || (document_changed && face_state.drawn.as_ref() != Some(slide))
                        || face_state.drawn.is_none()
                        || (face_state.scale - self.thumbnail_scale(slide)).abs() > f32::EPSILON
                });
                if differs {
                    if pictures_changed {
                        crate::shell::frame_stats::count("face_told_pictures");
                    } else if face_state.drawn.is_none() {
                        crate::shell::frame_stats::count("face_told_new");
                    } else if document_changed && slide.is_some_and(|s| face_state.drawn.as_ref() != Some(s)) {
                        crate::shell::frame_stats::count("face_told_slide");
                    } else {
                        crate::shell::frame_stats::count("face_told_scale");
                    }
                    tell.push((face.clone(), slide.map(|s| self.thumbnail_scale(s))));
                }
            }
            (tell.iter().map(|(f, _)| f.clone()).collect(), tell.iter().filter_map(|(f, s)| s.map(|s| (f.read(cx).slide, s))).collect())
        };
        for face in to_notify {
            let scale = scale_now.iter().find(|(id, _)| *id == face.read(cx).slide).map(|(_, s)| *s);
            face.update(cx, |face, cx| {
                if let Some(scale) = scale {
                    face.scale = scale;
                }
                cx.notify();
            });
        }
    }
}
