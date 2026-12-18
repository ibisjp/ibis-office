// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Numeric size controls for the inline picture at the caret.
use crate::shell::chrome::TypedNumber as _;
use gpui_kit::component::input::{InputEvent,InputState};
use gpui_kit::component::{Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::*;
use crate::shell::palette::rgb;
use ibis_doc_model::{FlowPos,FlowRunKind,FlowCommand,EmuSize,MediaId,PictureLook,Crop,Stroke,Color,Rgb,LineDash};
use crate::shell::crop_units::{CropUnit,cropped_size};
use crate::shell::{chrome::{ShownNumber,SidebarPanel,SpinnerSpec,Typed},editor::BaseEditor,icons::Material};
use crate::ext::*;

/// The widths (EMU) of the menu of a picture's border.
pub(crate) const PICTURE_BORDER_WIDTHS: [i64; 7] = [6_350, 12_700, 19_050, 28_575, 38_100, 57_150, 76_200];

pub(crate) const PICTURE_BORDER_COLORS: [(&str, u32); 6] = [
    ("_docx.black", 0x000000),
    ("_docx.gray-2", 0x757575),
    ("_docx.red", 0xD32F2F),
    ("_docx.blue", 0x1B65D4),
    ("_docx.green", 0x2E7D32),
    ("_docx.orange", 0xF57C00),
];

pub(crate) const PICTURE_BORDER_DASHES: [(&str, LineDash); 5] = [
    ("pptx.chrome.solid", LineDash::Solid),
    ("_docx.round-dot", LineDash::Dot),
    ("_docx.dash", LineDash::Dash),
    ("pptx.chrome.long-dash", LineDash::LgDash),
    ("_docx.dash-dot", LineDash::DashDot),
];

pub(crate) const PICTURE_CROP_SHAPES: [(&str, Option<&str>); 15] = [
    ("docx.picture.crop-to-shape.rect", None),
    ("docx.picture.crop-to-shape.round-rect", Some("roundRect")),
    ("docx.picture.crop-to-shape.ellipse", Some("ellipse")),
    ("docx.picture.crop-to-shape.triangle", Some("triangle")),
    ("docx.picture.crop-to-shape.diamond", Some("diamond")),
    ("docx.picture.crop-to-shape.parallelogram", Some("parallelogram")),
    ("docx.picture.crop-to-shape.trapezoid", Some("trapezoid")),
    ("docx.picture.crop-to-shape.hexagon", Some("hexagon")),
    ("docx.picture.crop-to-shape.octagon", Some("octagon")),
    ("docx.picture.crop-to-shape.heart", Some("heart")),
    ("docx.picture.crop-to-shape.star5", Some("star5")),
    ("docx.picture.crop-to-shape.cloud", Some("cloud")),
    ("docx.picture.crop-to-shape.arrow", Some("rightArrow")),
    ("docx.picture.crop-to-shape.teardrop", Some("teardrop")),
    ("docx.picture.crop-to-shape.callout", Some("wedgeRoundRectCallout")),
];

/// A recolouring of a picture (Word's 色).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PictureRecolor {
    Grayscale,
    Sepia,
    Washout,
    BlackAndWhite50,
    Blue,
    Green,
    Red,
    Orange,
    Purple,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ZOrderAction {
    BringToFront,
    BringForward,
    SendBackward,
    SendToBack,
}

#[derive(Clone, Debug)]
pub(crate) struct FloatingPictureInfo {
    pub(crate) at: FlowPos,
    pub(crate) size: EmuSize,
    pub(crate) anchor: ibis_doc_model::FloatingAnchor,
}

pub(crate) struct PictureEditState {
    /// The picture's transparency in percent (the shared row of `shape_format_pane`; GitHub issue #365).
    pub(crate) transparency: Entity<InputState>,
    /// The transparency of the picture's outline in percent (the shared row; shown only when the picture has an outline, as the other two screens' panes).
    pub(crate) line_transparency: Entity<InputState>,
    pub(crate) name_field: Entity<InputState>,
    pub(crate) initial_name: String,
    pub(crate) fields:[Entity<InputState>;2],
    /// The cut at the top, bottom, left and right, in `crop_unit`.
    pub(crate) crop:[Entity<InputState>;4],
    /// The unit the crop fields are typed and shown in (the same as the other screens' crop panel).
    pub(crate) crop_unit:CropUnit,
    /// The natural size of the picture in pixels (width, height): what an amount in a length unit is a fraction of.
    pub(crate) crop_source:(f64,f64),
    pub(crate) keep_ratio:bool,
    pub(crate) alt_title: Entity<InputState>,
    pub(crate) alt_desc: Entity<InputState>,
    pub(crate) initial_alt: ibis_doc_model::AltText,
    pub(crate) decorative: bool,
    pub(crate) initial_decorative: bool,
    target:(FlowPos,MediaId,EmuSize),
    ratio_size:EmuSize,
    initial:[String;2],
    /// What the picture had at the last sync of the fields (size, opacity, outline alpha, crop): a change since then (Undo, Redo, the link) wins over a draft in a
    /// field with the focus (`picture_pane_sync`).
    synced:Option<(EmuSize,Option<i32>,Option<ibis_doc_model::Alpha>,Crop)>,
    /// The 図形 tab's size when shapes are selected with the picture (K0180 T9): what the selection shares, blank where it differs; a size put there goes to them all.
    pub(crate) frame:Option<FrameFields>,
    pub(crate) error:Option<String>,
    _subscriptions:Vec<Subscription>,
}
/// The 図形 tab's width and height of a selection of the picture and shapes (K0180 T9).
pub(crate) struct FrameFields {
    pub(crate) fields:[Entity<InputState>;2],
    /// The width and the height the objects share (blank when they differ), as shown when the pane opened or after the last change: a field typed
    /// differently is applied (`ShownNumber::resolve`).
    numbers:[ShownNumber;2],
    /// Every selected object (the picture first).
    targets:Vec<FlowPos>,
}
/// A size in EMU as the size fields show it: points with two decimals.
fn size_text(emu: i64) -> String {
    crate::shell::chrome::number_text(format!("{:.2}", emu as f64 / 12_700.))
}
/// A size field's text (points) as the picture's size in EMU: what 適用 writes and what the pane compares with the picture (K0180 R8), read in one place.
/// `None` for a text that is not a size Word accepts (0.01 to 1584 pt).
fn picture_size_of_text(text: &str) -> Option<i64> {
    text.parse_typed::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.01 && *v <= 1584.).map(|v| (v * 12700.).round() as i64)
}

/// A size of a picture in EMU, if Word takes it (0.01 to 1584 pt).
fn picture_size_in_range(emu: i64) -> Option<i64> {
    (127..=1584 * 12_700).contains(&emu).then_some(emu)
}

/// The width (`side` 0) or the height of `size`, for the 図形 tab's fields of a selection (K0180 T9).
fn frame_side(side: usize, size: &EmuSize) -> i64 {
    if side == 0 { size.width } else { size.height }
}

/// The 図形 tab's size of a selection: the objects' width or height in points (`side` 0 the width), blank when they differ.
fn frame_number(side: usize, sizes: &[EmuSize]) -> ShownNumber {
    ShownNumber::of(sizes, |s| frame_side(side, s), 12_700., SpinnerSpec::new(1.0, 6).decimals(2))
}

#[ibis_office_macros::editor_ext(PicturePanel)]
impl BaseEditor {
    pub fn picture_at_caret(&self)->Option<(FlowPos,MediaId,EmuSize)> {
        let (start,_) = self.ordered_selection()?;
        let p=self.paragraph_of(start.para)?;
        let mut offset=0;
        let mut previous=None;
        for run in &p.runs {
            match &run.kind {
                FlowRunKind::Picture {media,size,..} | FlowRunKind::PictureControl {media,size,..} => {
                    let found=Some((FlowPos::new(p.id,offset),*media,*size));
                    if offset==start.offset {return found;}
                    if offset+1==start.offset {previous=found;}
                }
                FlowRunKind::Shape(shape) => {
                    if let ibis_doc_model::ShapeKind::Picture(pic) = &shape.kind {
                        let size = EmuSize::new(shape.frame.width, shape.frame.height);
                        let found = Some((FlowPos::new(p.id, offset), pic.media, size));
                        if offset == start.offset { return found; }
                        if offset + 1 == start.offset { previous = found; }
                    }
                }
                _ => {}
            }
            offset+=run.len();
        }
        previous
    }
    pub fn open_picture_edit(&mut self,window:&mut Window,cx:&mut Context<Self>) {
        if let Some(s)=self.doc_state_mut(){s.tab_edit=None;}
        let Some(target)=self.picture_at_caret() else{return};
        let initial=[size_text(target.2.width),size_text(target.2.height)];
        let fields=initial.clone().map(|value|cx.new(|cx|{
            let mut field=InputState::new(window,cx);field.set_value(value,window,cx);field
        }));
        let editor_weak = cx.weak_entity();
        for (side, field) in fields.iter().enumerate() {
            let ed = editor_weak.clone();
            crate::shell::text_field_registry::register_commit(
                field.entity_id(),
                std::rc::Rc::new(move |w, cx| {
                    let _ = ed.update(cx, |this, cx| {
                        let at = this.picture_at_caret().map(|(at, ..)| at);
                        this.typed_step(&format!("picture-size-{side}|{at:?}"), |e| e.apply_picture_edit_live(Some(side), w, cx));
                        this.end_typed();
                    });
                }),
                cx,
            );
        }
        let mut subscriptions: Vec<Subscription> = fields.iter().enumerate().map(|(side, field)| cx.subscribe_in(field, window, move |this, input, event: &InputEvent, window, cx| {
            match event {
                InputEvent::Change => {
                    let at = this.picture_at_caret().map(|(at, ..)| at);
                    this.typed_step(&format!("picture-size-{side}|{at:?}"), |e| e.apply_picture_edit_live(Some(side), window, cx));
                }
                InputEvent::PressEnter { .. } => {
                    let at = this.picture_at_caret().map(|(at, ..)| at);
                    this.typed_step(&format!("picture-size-{side}|{at:?}"), |e| e.apply_picture_edit_live(Some(side), window, cx));
                    this.end_typed();
                }
                InputEvent::Blur => {
                    if !crate::shell::text_field_registry::was_just_blurred(input.entity_id(), cx) {
                        let at = this.picture_at_caret().map(|(at, ..)| at);
                        this.typed_step(&format!("picture-size-{side}|{at:?}"), |e| e.apply_picture_edit_live(Some(side), window, cx));
                        this.end_typed();
                    }
                }
                _ => {}
            }
        })).collect();
        let look_now = self.picture_look_at_caret().unwrap_or_default();
        let crop_now = look_now.crop;
        let initial_alt = look_now.alt_text.clone();
        let decorative = look_now.decorative;
        let initial_name = look_now.name.clone();
        let name_field = cx.new(|cx| {
            let mut field = InputState::new(window, cx);
            field.set_value(initial_name.clone(), window, cx);
            field
        });
        subscriptions.push(cx.subscribe_in(&name_field, window, |this, _, event: &InputEvent, _window, cx| {
            if matches!(event, InputEvent::Change | InputEvent::PressEnter { .. }) {
                let at = this.picture_at_caret().map(|(at, ..)| at);
                this.typed_step(&format!("picture-name|{at:?}"), |e| e.apply_picture_name(cx));
            }
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.end_typed();
            }
        }));
        let transparency = crate::shell::chrome::ShownText::name_input(ibis_doc_model::transparency::percent_of_opacity(look_now.effects.opacity).to_string(), window, cx);
        subscriptions.push(cx.subscribe_in(&transparency, window, |this, _, event: &InputEvent, _window, cx| {
            if matches!(event,InputEvent::Change|InputEvent::PressEnter{..}) { this.apply_picture_transparency(cx); }
            if matches!(event,InputEvent::PressEnter{..}|InputEvent::Blur) { this.end_typed(); }
        }));
        let line_transparency = crate::shell::chrome::ShownText::name_input(look_now.stroke.as_ref().map(|s| ibis_doc_model::transparency::text_of_alpha(s.color.alpha)).unwrap_or_else(|| "0".into()), window, cx);
        subscriptions.push(cx.subscribe_in(&line_transparency, window, |this, _, event: &InputEvent, _window, cx| {
            if matches!(event,InputEvent::Change|InputEvent::PressEnter{..}) { this.apply_picture_line_transparency(cx); }
            if matches!(event,InputEvent::PressEnter{..}|InputEvent::Blur) { this.end_typed(); }
        }));
        let crop_unit=CropUnit::default();
        let crop_source=self.picture_source_pixels(target.1,target.2);
        let crop_texts=Self::crop_field_texts(crop_unit,crop_source,crop_now);
        let crop=crop_texts.map(|text|cx.new(|cx|{
            let mut field=InputState::new(window,cx);field.set_value(text,window,cx);field
        }));
        for (side, f) in crop.iter().enumerate() {
            let ed = editor_weak.clone();
            crate::shell::text_field_registry::register_commit(
                f.entity_id(),
                std::rc::Rc::new(move |_w, cx| {
                    let _ = ed.update(cx, |e, cx| {
                        let at = e.picture_at_caret().map(|(at, ..)| at);
                        e.typed_step(&format!("picture-crop-{side}|{at:?}"), |e| e.apply_picture_crop(cx));
                        e.end_typed();
                    });
                }),
                cx,
            );
        }
        subscriptions.extend(crop.iter().enumerate().map(|(side, f)| cx.subscribe_in(f, window, move |e, input, event: &InputEvent, _, cx| {
            let blur = matches!(event, InputEvent::Blur) && !crate::shell::text_field_registry::was_just_blurred(input.entity_id(), cx);
            if matches!(event, InputEvent::Change | InputEvent::PressEnter { .. }) || blur {
                let at = e.picture_at_caret().map(|(at, ..)| at);
                e.typed_step(&format!("picture-crop-{side}|{at:?}"), |e| e.apply_picture_crop(cx));
            }
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                e.end_typed();
            }
        })));
        let alt_title = cx.new(|cx| {
            let mut field = InputState::new(window, cx);
            field.set_value(initial_alt.title.clone(), window, cx);
            field
        });
        let alt_desc = cx.new(|cx| {
            let mut field = InputState::new(window, cx);
            field.set_value(initial_alt.description.clone(), window, cx);
            field
        });
        subscriptions.push(cx.subscribe_in(&alt_title, window, |this, _, event: &InputEvent, _window, cx| {
            if matches!(event, InputEvent::Change | InputEvent::PressEnter { .. }) {
                let at = this.picture_at_caret().map(|(at, ..)| at);
                this.typed_step(&format!("picture-alt-title|{at:?}"), |e| e.apply_picture_alt_text(cx));
            }
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.end_typed();
            }
        }));
        subscriptions.push(cx.subscribe_in(&alt_desc, window, |this, _, event: &InputEvent, _window, cx| {
            if matches!(event, InputEvent::Change | InputEvent::PressEnter { .. }) {
                let at = this.picture_at_caret().map(|(at, ..)| at);
                this.typed_step(&format!("picture-alt-desc|{at:?}"), |e| e.apply_picture_alt_text(cx));
            }
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.end_typed();
            }
        }));
        let frame=self.picture_frame_fields(target.0,window,cx,&mut subscriptions);
        if let Some(state)=self.doc_state_mut() {
            state.picture_edit=Some(PictureEditState {transparency,line_transparency,name_field,initial_name,fields,crop,crop_unit,crop_source,keep_ratio:true,alt_title,alt_desc,initial_alt,decorative,initial_decorative:decorative,target,ratio_size:target.2,initial,synced:None,frame,error:None,_subscriptions:subscriptions});
            state.table_size=None;state.font_edit=None; state.color_edit=None; state.paragraph_edit=None;state.style_edit=None;state.link=None;state.find=None;state.comments=None;
        }
        self.promote_right_pane("picture_panel");
        cx.notify();
    }
    /// The 図形 tab's size fields when other shapes are selected with the picture at `picture` (K0180 T9; `None` for the picture alone): each shows the value
    /// the selected objects share, or blank.
    fn picture_frame_fields(&mut self,picture:FlowPos,window:&mut Window,cx:&mut Context<Self>,subscriptions:&mut Vec<Subscription>)->Option<FrameFields> {
        let mut targets=vec![picture];
        targets.extend(self.selected_flow_shapes().into_iter().filter(|&at|at!=picture));
        if targets.len()<2 {return None;}
        let sizes:Vec<EmuSize>=targets.iter().filter_map(|&at|self.object_size_at(at)).collect();
        let numbers=[0,1].map(|side|frame_number(side,&sizes));
        let fields=numbers.each_ref().map(|number|number.input(window,cx));
        let editor_weak = cx.weak_entity();
        for (side, field) in fields.iter().enumerate() {
            let ed = editor_weak.clone();
            crate::shell::text_field_registry::register_commit(
                field.entity_id(),
                std::rc::Rc::new(move |w, cx| {
                    let _ = ed.update(cx, |this, cx| {
                        this.typed_step(&format!("picture-frame-size-{side}"), |e| e.apply_picture_frame_edit(w, cx));
                        this.end_typed();
                    });
                }),
                cx,
            );
        }
        subscriptions.extend(fields.iter().enumerate().map(|(side, field)| cx.subscribe_in(field, window, move |this, input, event: &InputEvent, window, cx| {
            let blur = matches!(event, InputEvent::Blur) && !crate::shell::text_field_registry::was_just_blurred(input.entity_id(), cx);
            if matches!(event, InputEvent::Change | InputEvent::PressEnter { .. }) || blur {
                this.typed_step(&format!("picture-frame-size-{side}"), |e| e.apply_picture_frame_edit(window, cx));
            }
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.end_typed();
            }
        })));
        Some(FrameFields {fields,numbers,targets})
    }
    /// The size of the picture or shape at `at`.
    pub fn object_size_at(&self,at:FlowPos)->Option<EmuSize> {
        let p=self.paragraph_of(at.para)?;
        let mut offset=0;
        for run in &p.runs {
            if offset==at.offset {
                return match &run.kind {
                    FlowRunKind::Picture {size,..} | FlowRunKind::PictureControl {size,..} => Some(*size),
                    FlowRunKind::Shape(shape) => Some(EmuSize::new(shape.frame.width,shape.frame.height)),
                    _ => None,
                };
            }
            offset+=run.len();
        }
        None
    }
    /// The 図形 tab's size of a selection of the picture and shapes (K0180 T9): a width or height typed there goes to every selected object, in one step.
    pub(crate) fn apply_picture_frame_edit(&mut self,window:&mut Window,cx:&mut Context<Self>) {
        let Some(frame)=self.doc_state().and_then(|s|s.picture_edit.as_ref()).and_then(|e|e.frame.as_ref()) else{return};
        let values=frame.fields.clone().map(|f|f.read(cx).value().trim().to_string());
        let typed:[Option<i64>;2]=std::array::from_fn(|i|match frame.numbers[i].resolve(&values[i]) {
            Typed::Value(emu) if values[i]!=frame.numbers[i].text() => picture_size_in_range(emu as i64),
            _ => None,
        });
        if typed.iter().all(Option::is_none) {return;}
        let targets=frame.targets.clone();
        let commands:Vec<FlowCommand>=targets.iter().filter_map(|&at|{
            let now=self.object_size_at(at)?;
            Some(FlowCommand::SetPictureSize {at,size:EmuSize::new(typed[0].unwrap_or(now.width),typed[1].unwrap_or(now.height))})
        }).collect();
        let keep=self.text_selection();
        let keep_multi=self.selected_flow_shapes();
        if crate::document_values::RESIZE_PICTURE.run(self,commands,cx) {
            if let (Some((a,c)),Some(state))=(keep,self.doc_state_mut()) {state.anchor=Some(a);state.caret=Some(c);}
            self.select_flow_shapes(&keep_multi);
            if let Some(frame)=self.doc_state_mut().and_then(|s|s.picture_edit.as_mut()).and_then(|e|e.frame.as_mut()) {
                for (i,v) in typed.iter().enumerate() {
                    if let Some(v)=v {frame.numbers[i]=frame_number(i,&[EmuSize::new(*v,*v)]);}
                }
            }
            self.picture_pane_sync(window,cx);
        }
        cx.notify();
    }
    /// How the picture at the caret is turned, flipped and cut.
    pub fn picture_look_at_caret(&self)->Option<PictureLook> {
        let (at,..)=self.picture_at_caret()?;
        self.picture_look_of(at)
    }
    /// How the picture at `at` is turned, flipped and cut.
    pub(crate) fn picture_look_of(&self,at:FlowPos)->Option<PictureLook> {
        let p=self.paragraph_of(at.para)?;
        let mut offset=0;
        for run in &p.runs {
            match &run.kind {
                FlowRunKind::Picture {look,..} | FlowRunKind::PictureControl {look,..} => {
                    if offset==at.offset {return Some(look.clone());}
                }
                FlowRunKind::Shape(shape) => {
                    if offset==at.offset && let ibis_doc_model::ShapeKind::Picture(pic) = &shape.kind {
                        return Some(PictureLook {
                            rotation: shape.rotation,
                            flip_h: shape.flip_h,
                            flip_v: shape.flip_v,
                            crop: pic.crop,
                            stroke: pic.stroke.clone(),
                            luminance: pic.luminance,
                            duotone: pic.duotone,
                            alt_text: pic.alt_text.clone(),
                            decorative: pic.decorative,
                            name: pic.name.clone(),
                            linked_file: None,
                            soft_edge: pic.soft_edge,
                            shadow: pic.shadow,
                            reflection: pic.reflection.clone(),
                            clear: pic.clear,
                            effects: pic.effects,
                            geometry: pic.geometry.clone(),
                            effect_extent: [0; 4],
                        });
                    }
                }
                _ => {}
            }
            offset+=run.len();
        }
        None
    }

    /// The text wrapping style of the picture at the caret.
    pub(crate) fn picture_wrap_at_caret(&self) -> Option<ibis_doc_model::PictureWrapType> {
        let (at, ..) = self.picture_at_caret()?;
        let p = self.paragraph_of(at.para)?;
        let mut offset = 0;
        for run in &p.runs {
            if offset == at.offset {
                return match &run.kind {
                    FlowRunKind::Picture { .. } | FlowRunKind::PictureControl { .. } => Some(ibis_doc_model::PictureWrapType::Inline),
                    FlowRunKind::Shape(shape) => {
                        let anchor = shape.floating.as_ref();
                        match anchor {
                            None => Some(ibis_doc_model::PictureWrapType::Inline),
                            Some(f) => Some(ibis_doc_model::PictureWrapType::from_anchor(f)),
                        }
                    }
                    _ => None,
                };
            }
            offset += run.len();
        }
        None
    }

    /// The floating anchor of the picture at the caret, if floating.
    pub(crate) fn picture_floating_at_caret(&self) -> Option<ibis_doc_model::FloatingAnchor> {
        let (at, ..) = self.picture_at_caret()?;
        let p = self.paragraph_of(at.para)?;
        let mut offset = 0;
        for run in &p.runs {
            if offset == at.offset {
                if let FlowRunKind::Shape(shape) = &run.kind {
                    return shape.floating.clone();
                }
            }
            offset += run.len();
        }
        None
    }

    /// Set the text wrapping style of the picture at the caret.
    pub(crate) fn set_picture_wrap(&mut self, wrap: ibis_doc_model::PictureWrapType, cx: &mut Context<Self>) {
        if self.picture_at_caret().is_none() { return; }
        crate::document_values::PICTURE_WRAP.set(self, wrap, cx);
    }

    /// Set the floating distance from text of the picture at the caret.
    pub(crate) fn set_picture_floating_distance(&mut self, distance: [ibis_doc_model::Emu; 4], cx: &mut Context<Self>) {
        if self.picture_at_caret().is_none() { return; }
        let mut anchor = self.picture_floating_at_caret().unwrap_or_default();
        anchor.dist_l = distance[0];
        anchor.dist_r = distance[1];
        anchor.dist_t = distance[2];
        anchor.dist_b = distance[3];
        crate::document_values::PICTURE_FLOATING.set(self, Some(anchor), cx);
    }

    /// 折返し点の編集モードかどうか (DOCX-FLOAT-006).
    pub(crate) fn is_editing_wrap_points(&self) -> bool {
        self.doc_state().is_some_and(|s| s.editing_wrap_points)
    }

    /// 折返し点の編集モードの切り替え (DOCX-FLOAT-006).
    pub(crate) fn toggle_edit_wrap_points(&mut self, cx: &mut Context<Self>) {
        let now = !self.is_editing_wrap_points();
        if let Some(state) = self.doc_state_mut() {
            state.editing_wrap_points = now;
        }
        if now && self.picture_at_caret().is_some() {
            let wrap = self.picture_wrap_at_caret().unwrap_or(ibis_doc_model::PictureWrapType::Inline);
            if !matches!(wrap, ibis_doc_model::PictureWrapType::Tight | ibis_doc_model::PictureWrapType::Through) {
                crate::document_values::PICTURE_WRAP.set(self, ibis_doc_model::PictureWrapType::Tight, cx);
            } else if let Some(mut anchor) = self.picture_floating_at_caret()
                && anchor.wrap_polygon.is_none()
            {
                anchor.wrap_polygon = Some(ibis_doc_model::WrapPolygon::default_rect_21600());
                crate::document_values::PICTURE_FLOATING.set(self, Some(anchor), cx);
            }
        }
        cx.notify();
    }

    /// キャレット位置の画像の折返しポリゴンを取得 (DOCX-FLOAT-006).
    pub(crate) fn picture_wrap_polygon_at_caret(&self) -> Option<ibis_doc_model::WrapPolygon> {
        self.picture_floating_at_caret().and_then(|a| a.wrap_polygon)
    }

    /// キャレット位置の画像の折返しポリゴンを設定（1ステップ Undo/Redo 対応、DOCX-FLOAT-006）.
    pub(crate) fn set_picture_wrap_polygon(&mut self, polygon: Option<ibis_doc_model::WrapPolygon>, cx: &mut Context<Self>) -> bool {
        let Some((at, ..)) = self.picture_at_caret() else { return false };
        let mut cmds = Vec::new();
        if self.picture_floating_at_caret().is_none() {
            cmds.push(FlowCommand::SetPictureWrap { at, wrap: ibis_doc_model::PictureWrapType::Tight });
        }
        let mut anchor = self.picture_floating_at_caret().unwrap_or_else(|| {
            let mut a = ibis_doc_model::FloatingAnchor::default();
            a.wrap = "tight".to_string();
            a
        });
        if polygon.is_some() && !matches!(anchor.wrap.as_str(), "tight" | "through") {
            anchor.wrap = "tight".to_string();
        }
        anchor.wrap_polygon = polygon;
        cmds.push(FlowCommand::SetPictureFloating { at, anchor: Some(anchor) });
        let ok = crate::document_values::SET_WRAP_POLYGON.run(self, cmds, cx);
        cx.notify();
        ok
    }

    /// 折返し点を既定の矩形（0..21600）にリセット (DOCX-FLOAT-006).
    pub(crate) fn reset_picture_wrap_points(&mut self, cx: &mut Context<Self>) -> bool {
        self.set_picture_wrap_polygon(Some(ibis_doc_model::WrapPolygon::default_rect_21600()), cx)
    }

    /// 折返しポリゴンのプリセット適用 (DOCX-FLOAT-006: "rect", "diamond", "octagon", "inset").
    pub(crate) fn apply_picture_wrap_polygon_preset(&mut self, preset: &str, cx: &mut Context<Self>) -> bool {
        let poly = match preset {
            "diamond" => ibis_doc_model::WrapPolygon::diamond_21600(),
            "octagon" => ibis_doc_model::WrapPolygon::octagon_21600(),
            "inset" => ibis_doc_model::WrapPolygon::inset_rect_21600(2700),
            _ => ibis_doc_model::WrapPolygon::default_rect_21600(),
        };
        self.set_picture_wrap_polygon(Some(poly), cx)
    }

    /// 折返しポリゴンの頂点 `index`（0 = start、1.. = line_to）を更新 (DOCX-FLOAT-006).
    pub(crate) fn set_picture_wrap_point(&mut self, index: usize, point: ibis_doc_model::WrapPoint, cx: &mut Context<Self>) -> bool {
        let mut poly = self
            .picture_wrap_polygon_at_caret()
            .unwrap_or_else(ibis_doc_model::WrapPolygon::default_rect_21600);
        if index == 0 {
            let old_start = poly.start;
            poly.start = point;
            if let Some(last) = poly.line_to.last_mut()
                && *last == old_start
            {
                *last = point;
            }
        } else if let Some(slot) = poly.line_to.get_mut(index - 1) {
            *slot = point;
        } else {
            return false;
        }
        poly.edited = true;
        self.set_picture_wrap_polygon(Some(poly), cx)
    }

    /// 折返しポリゴンの頂点 `index` を `(dx, dy)` だけ移動 (DOCX-FLOAT-006).
    pub(crate) fn nudge_picture_wrap_point(&mut self, index: usize, dx: i64, dy: i64, cx: &mut Context<Self>) -> bool {
        let poly = self
            .picture_wrap_polygon_at_caret()
            .unwrap_or_else(ibis_doc_model::WrapPolygon::default_rect_21600);
        let cur = if index == 0 {
            poly.start
        } else if let Some(&pt) = poly.line_to.get(index - 1) {
            pt
        } else {
            return false;
        };
        let next = ibis_doc_model::WrapPoint::new(
            (cur.x + dx).clamp(-10_800, 32_400),
            (cur.y + dy).clamp(-10_800, 32_400),
        );
        self.set_picture_wrap_point(index, next, cx)
    }

    /// 折返しポリゴンに新しい頂点を挿入 (DOCX-FLOAT-006).
    pub(crate) fn insert_picture_wrap_point(&mut self, after_index: usize, point: ibis_doc_model::WrapPoint, cx: &mut Context<Self>) -> bool {
        let mut poly = self
            .picture_wrap_polygon_at_caret()
            .unwrap_or_else(ibis_doc_model::WrapPolygon::default_rect_21600);
        let pos = after_index.min(poly.line_to.len());
        poly.line_to.insert(pos, point);
        poly.edited = true;
        self.set_picture_wrap_polygon(Some(poly), cx)
    }

    /// 折返しポリゴンから頂点 `index`（1..）を削除 (DOCX-FLOAT-006).
    pub(crate) fn remove_picture_wrap_point(&mut self, index: usize, cx: &mut Context<Self>) -> bool {
        let mut poly = self
            .picture_wrap_polygon_at_caret()
            .unwrap_or_else(ibis_doc_model::WrapPolygon::default_rect_21600);
        if poly.line_to.len() <= 3 || index == 0 || index > poly.line_to.len() {
            return false;
        }
        poly.line_to.remove(index - 1);
        poly.edited = true;
        self.set_picture_wrap_polygon(Some(poly), cx)
    }

    /// ページ上の折返し点オーバーレイ（赤い破線枠と黒い頂点ハンドル）を描画 (DOCX-FLOAT-006).
    // limit-ok: sized by data already in memory (the document's own lengths), not by a number read from a file
    pub(crate) fn wrap_points_overlay(&self, page_index: usize, k: f32) -> Vec<AnyElement> {
        let mut out = Vec::new();
        if !self.is_editing_wrap_points() {
            return out;
        }
        let Some((at, ..)) = self.picture_at_caret() else { return out };
        let Some(doc) = self.flow() else { return out };
        let Some(paragraph) = self.paragraph_of(at.para) else { return out };
        let mut offset = 0;
        let mut found_shape = None;
        for run in &paragraph.runs {
            if offset == at.offset
                && let FlowRunKind::Shape(shape) = &run.kind
                && let Some(anchor) = shape.floating.as_ref()
            {
                let poly = anchor
                    .wrap_polygon
                    .clone()
                    .unwrap_or_else(ibis_doc_model::WrapPolygon::default_rect_21600);
                found_shape = Some((shape.id, poly));
            }
            offset += run.len();
        }
        let Some((shape_id, poly)) = found_shape else { return out };
        let laid = super::flow_layout::pages(doc, &self.resources);
        let Some(pg) = laid.pages.get(page_index) else { return out };
        for item in &pg.items {
            if let super::flow_layout::Item::Shape { shape, x, y, w, h } = item
                && shape.id == shape_id
            {
                let mut pts = Vec::with_capacity(1 + poly.line_to.len());
                pts.push(poly.start);
                pts.extend(poly.line_to.iter().copied());
                let red = rgb(0xd93025);
                for (&p0, &p1) in pts.iter().zip(pts.iter().skip(1)) {
                    let x0 = *x + (p0.x as f32 / 21_600.0) * *w;
                    let y0 = *y + (p0.y as f32 / 21_600.0) * *h;
                    let x1 = *x + (p1.x as f32 / 21_600.0) * *w;
                    let y1 = *y + (p1.y as f32 / 21_600.0) * *h;
                    let min_x = x0.min(x1);
                    let min_y = y0.min(y1);
                    let seg_w = (x1 - x0).abs().max(1.5 / k);
                    let seg_h = (y1 - y0).abs().max(1.5 / k);
                    out.push(
                        div()
                            .absolute()
                            .left(px(min_x * k))
                            .top(px(min_y * k))
                            .w(px(seg_w * k))
                            .h(px(seg_h * k))
                            .border_1()
                            .border_color(red)
                            .into_any_element(),
                    );
                }
                for (vi, pt) in pts.iter().enumerate() {
                    let vx = *x + (pt.x as f32 / 21_600.0) * *w;
                    let vy = *y + (pt.y as f32 / 21_600.0) * *h;
                    out.push(
                        div()
                            .id(("wrap-point-handle", vi))
                            .absolute()
                            .left(px(vx * k - 3.0))
                            .top(px(vy * k - 3.0))
                            .w(px(6.0))
                            .h(px(6.0))
                            .bg(rgb(0x000000))
                            .border_1()
                            .border_color(red)
                            .into_any_element(),
                    );
                }
                break;
            }
        }
        out
    }

    /// Set the horizontal alignment of the floating picture at the caret.
    pub(crate) fn set_picture_floating_align_h(&mut self, align: Option<&str>, cx: &mut Context<Self>) {
        if self.picture_at_caret().is_none() { return; }
        let mut anchor = self.picture_floating_at_caret().unwrap_or_default();
        anchor.align_h = align.map(str::to_string);
        crate::document_values::PICTURE_FLOATING.set(self, Some(anchor), cx);
    }

    /// Set the vertical alignment of the floating picture at the caret.
    pub(crate) fn set_picture_floating_align_v(&mut self, align: Option<&str>, cx: &mut Context<Self>) {
        if self.picture_at_caret().is_none() { return; }
        let mut anchor = self.picture_floating_at_caret().unwrap_or_default();
        anchor.align_v = align.map(str::to_string);
        crate::document_values::PICTURE_FLOATING.set(self, Some(anchor), cx);
    }

    /// Toggle allow overlap for the floating picture at the caret.
    pub(crate) fn toggle_picture_allow_overlap(&mut self, cx: &mut Context<Self>) {
        if self.picture_at_caret().is_none() { return; }
        let mut anchor = self.picture_floating_at_caret().unwrap_or_default();
        anchor.allow_overlap = !anchor.allow_overlap;
        crate::document_values::PICTURE_FLOATING.set(self, Some(anchor), cx);
    }

    /// Toggle locked anchor for the floating picture at the caret.
    pub(crate) fn toggle_picture_locked(&mut self, cx: &mut Context<Self>) {
        if self.picture_at_caret().is_none() { return; }
        let mut anchor = self.picture_floating_at_caret().unwrap_or_default();
        anchor.locked = !anchor.locked;
        crate::document_values::PICTURE_FLOATING.set(self, Some(anchor), cx);
    }

    /// Toggle layout in cell for the floating picture at the caret.
    pub(crate) fn toggle_picture_layout_in_cell(&mut self, cx: &mut Context<Self>) {
        if self.picture_at_caret().is_none() { return; }
        let mut anchor = self.picture_floating_at_caret().unwrap_or_default();
        anchor.layout_in_cell = !anchor.layout_in_cell;
        crate::document_values::PICTURE_FLOATING.set(self, Some(anchor), cx);
    }
    /// Set whether the floating picture moves with text (relativeFrom="paragraph") or has a fixed position on page (relativeFrom="page").
    pub(crate) fn set_picture_move_with_text(&mut self, move_with_text: bool, cx: &mut Context<Self>) {
        let rel = if move_with_text { "paragraph" } else { "page" };
        self.set_picture_floating_relative_v(rel, cx);
    }

    /// Set vertical positioning reference for the floating picture at the caret.
    pub(crate) fn set_picture_floating_relative_v(&mut self, relative_v: &str, cx: &mut Context<Self>) {
        if self.picture_at_caret().is_none() { return; }
        let mut anchor = self.picture_floating_at_caret().unwrap_or_default();
        anchor.relative_v = relative_v.to_string();
        crate::document_values::PICTURE_FLOATING.set(self, Some(anchor), cx);
    }

    /// The floating shapes of the document's body (its paragraphs and its tables' cells), back to front: their place and their anchor.
    pub(crate) fn floating_stack(&self) -> Vec<(FlowPos, ibis_doc_model::FloatingAnchor)> {
        let mut out = Vec::new();
        let Some(flow) = self.flow() else { return out };
        let mut scan_paragraph = |p: &ibis_doc_model::FlowParagraph| {
            let mut offset = 0;
            for r in &p.runs {
                if let FlowRunKind::Shape(ref s) = r.kind
                    && let Some(ref fl) = s.floating
                {
                    out.push((FlowPos::new(p.id, offset), fl.clone()));
                }
                offset += r.len();
            }
        };
        for b in &flow.body {
            match b {
                ibis_doc_model::Block::Paragraph(p) => scan_paragraph(p),
                ibis_doc_model::Block::Table(t) => {
                    for row in &t.rows {
                        for cell in &row.cells {
                            for cb in &cell.blocks {
                                if let ibis_doc_model::Block::Paragraph(p) = cb {
                                    scan_paragraph(p);
                                }
                            }
                        }
                    }
                }
            }
        }
        // (A stable sort: shapes of one height keep the document's order, which is Word's.)
        out.sort_by_key(|(_, a)| a.relative_height);
        out
    }

    /// The floating shapes selected (white handles): what 前面へ and the other three act on (K0142).
    pub(crate) fn selected_floating_shapes(&self) -> Vec<FlowPos> {
        if self.doc_state().is_some_and(|s| s.box_edit.is_some()) {
            return Vec::new();
        }
        self.selected_flow_shapes().into_iter().filter(|&at| self.shape_at(at).is_some_and(|s| s.floating.is_some())).collect()
    }

    /// 前面へ・背面へ・1 つ前へ・1 つ後ろへ of the shapes selected (any kind, as on the sheet and the slide; it was the floating picture at the caret only: K0142). The stack is the
    /// shapes' `relativeHeight`s, reordered by the shell's one rule (`shape_items::reorder`); a shape keeps its height when its place in the stack is the same.
    pub(crate) fn reorder_picture_zorder(&mut self, action: ZOrderAction, cx: &mut Context<Self>) {
        let selected = self.selected_floating_shapes();
        if selected.is_empty() {
            return;
        }
        let order = match action {
            ZOrderAction::BringToFront => crate::shell::shape_items::Order::Front,
            ZOrderAction::BringForward => crate::shell::shape_items::Order::Forward,
            ZOrderAction::SendBackward => crate::shell::shape_items::Order::Backward,
            ZOrderAction::SendToBack => crate::shell::shape_items::Order::Back,
        };
        let stack = self.floating_stack();
        let reordered = crate::shell::shape_items::reorder(stack, |(at, _)| selected.contains(at), order);
        let picked: Vec<bool> = reordered.iter().map(|(at, _)| selected.contains(at)).collect();
        let old: Vec<u32> = reordered.iter().map(|(_, a)| a.relative_height).collect();
        let heights = restacked_heights(&old, &picked);
        let commands: Vec<FlowCommand> = reordered
            .into_iter()
            .zip(heights)
            .filter(|((_, anchor), h)| anchor.relative_height != *h)
            .map(|((at, mut anchor), h)| {
                anchor.relative_height = h;
                FlowCommand::SetPictureFloating { at, anchor: Some(anchor) }
            })
            .collect();
        if !commands.is_empty() {
            crate::document_values::FLOAT_PICTURES.run(self, commands, cx);
        }
    }

    /// Collect all floating pictures in the document with their position, size and anchor.
    pub(crate) fn document_floating_pictures(&self) -> Vec<FloatingPictureInfo> {
        let mut pictures = Vec::new();
        let Some(flow) = self.flow() else { return pictures };
        let mut scan_paragraph = |p: &ibis_doc_model::FlowParagraph| {
            let mut offset = 0;
            for r in &p.runs {
                if let FlowRunKind::Shape(ref s) = r.kind {
                    if let ibis_doc_model::ShapeKind::Picture(_) = &s.kind {
                        if let Some(ref fl) = s.floating {
                            let size = EmuSize::new(s.frame.width, s.frame.height);
                            pictures.push(FloatingPictureInfo {
                                at: FlowPos::new(p.id, offset),
                                size,
                                anchor: fl.clone(),
                            });
                        }
                    }
                }
                offset += r.len();
            }
        };
        for b in &flow.body {
            match b {
                ibis_doc_model::Block::Paragraph(p) => scan_paragraph(p),
                ibis_doc_model::Block::Table(t) => {
                    for row in &t.rows {
                        for cell in &row.cells {
                            for cb in &cell.blocks {
                                if let ibis_doc_model::Block::Paragraph(p) = cb {
                                    scan_paragraph(p);
                                }
                            }
                        }
                    }
                }
            }
        }
        pictures
    }

    /// Distribute floating pictures horizontally.
    /// If 3 or more pictures exist, places intermediate pictures at equal intervals between
    /// the leftmost and rightmost pictures. If 1 or 2 pictures exist, centres or balances them.
    pub(crate) fn distribute_pictures_horizontally(&mut self, cx: &mut Context<Self>) {
        let mut pics = self.document_floating_pictures();
        if pics.is_empty() { return; }
        if pics.len() == 1 {
            let mut anchor = pics[0].anchor.clone();
            anchor.align_h = Some("center".to_string());
            crate::document_values::FLOAT_PICTURES.run(self, vec![FlowCommand::SetPictureFloating { at: pics[0].at, anchor: Some(anchor) }], cx);
            return;
        }
        pics.sort_by_key(|p| p.anchor.offset_x);
        let n = pics.len();
        let min_x = pics[0].anchor.offset_x;
        let max_x = pics[n - 1].anchor.offset_x;
        let total_intermediate_w: i64 = pics[1..n - 1].iter().map(|p| p.size.width).sum();
        let available_gap = (max_x - min_x - pics[0].size.width - total_intermediate_w).max(0);
        let gap = if n > 1 { available_gap / ((n - 1) as i64) } else { 0 };
        let mut commands = Vec::new();
        if available_gap > 0 {
            let mut cur_x = min_x;
            for p in &mut pics {
                p.anchor.offset_x = cur_x;
                p.anchor.align_h = None;
                cur_x += p.size.width + gap;
                commands.push(FlowCommand::SetPictureFloating { at: p.at, anchor: Some(p.anchor.clone()) });
            }
        } else {
            let step = if max_x > min_x { (max_x - min_x) / ((n - 1) as i64) } else { 100_000 };
            for (i, p) in pics.iter_mut().enumerate() {
                let new_x = min_x + step * (i as i64);
                p.anchor.offset_x = new_x;
                p.anchor.align_h = None;
                commands.push(FlowCommand::SetPictureFloating { at: p.at, anchor: Some(p.anchor.clone()) });
            }
        }
        crate::document_values::FLOAT_PICTURES.run(self, commands, cx);
    }

    /// Distribute floating pictures vertically.
    /// If 3 or more pictures exist, places intermediate pictures at equal intervals between
    /// the topmost and bottommost pictures. If 1 or 2 pictures exist, centres or balances them.
    pub(crate) fn distribute_pictures_vertically(&mut self, cx: &mut Context<Self>) {
        let mut pics = self.document_floating_pictures();
        if pics.is_empty() { return; }
        if pics.len() == 1 {
            let mut anchor = pics[0].anchor.clone();
            anchor.align_v = Some("center".to_string());
            crate::document_values::FLOAT_PICTURES.run(self, vec![FlowCommand::SetPictureFloating { at: pics[0].at, anchor: Some(anchor) }], cx);
            return;
        }
        pics.sort_by_key(|p| p.anchor.offset_y);
        let n = pics.len();
        let min_y = pics[0].anchor.offset_y;
        let max_y = pics[n - 1].anchor.offset_y;
        let total_intermediate_h: i64 = pics[1..n - 1].iter().map(|p| p.size.height).sum();
        let available_gap = (max_y - min_y - pics[0].size.height - total_intermediate_h).max(0);
        let gap = if n > 1 { available_gap / ((n - 1) as i64) } else { 0 };
        let mut commands = Vec::new();
        if available_gap > 0 {
            let mut cur_y = min_y;
            for p in &mut pics {
                p.anchor.offset_y = cur_y;
                p.anchor.align_v = None;
                cur_y += p.size.height + gap;
                commands.push(FlowCommand::SetPictureFloating { at: p.at, anchor: Some(p.anchor.clone()) });
            }
        } else {
            let step = if max_y > min_y { (max_y - min_y) / ((n - 1) as i64) } else { 100_000 };
            for (i, p) in pics.iter_mut().enumerate() {
                let new_y = min_y + step * (i as i64);
                p.anchor.offset_y = new_y;
                p.anchor.align_v = None;
                commands.push(FlowCommand::SetPictureFloating { at: p.at, anchor: Some(p.anchor.clone()) });
            }
        }
        crate::document_values::FLOAT_PICTURES.run(self, commands, cx);
    }

    /// Set alignment reference ("margin" or "page") for floating picture at caret.
    pub(crate) fn set_picture_align_relative(&mut self, relative: &str, cx: &mut Context<Self>) {
        if self.picture_at_caret().is_none() { return; }
        let mut anchor = self.picture_floating_at_caret().unwrap_or_default();
        anchor.relative_h = relative.to_string();
        anchor.relative_v = relative.to_string();
        crate::document_values::PICTURE_FLOATING.set(self, Some(anchor), cx);
    }

    /// Change the look of the picture at the caret by `f` (one step to undo).
    pub fn change_picture_look(&mut self,f:impl FnOnce(&mut PictureLook),cx:&mut Context<Self>) {
        let Some(mut look)=self.picture_look_at_caret() else{return};
        f(&mut look);
        crate::document_values::PICTURE_LOOK.set(self,Some(look),cx);
        cx.notify();
    }
    /// Outline geometry of the picture at caret, if any preset was applied.
    pub(crate) fn picture_geometry_at_caret(&self) -> Option<ibis_doc_model::Geometry> {
        self.picture_look_at_caret().and_then(|l| l.geometry)
    }

    /// Preset name of the picture crop shape at caret (e.g. "roundRect", "ellipse", "heart"),
    /// or None if rect/default.
    pub(crate) fn picture_geometry_preset_at_caret(&self) -> Option<&'static str> {
        let geom = self.picture_geometry_at_caret()?;
        match &geom {
            ibis_doc_model::Geometry::Rect => None,
            ibis_doc_model::Geometry::RoundRect { .. } => Some("roundRect"),
            ibis_doc_model::Geometry::Ellipse => Some("ellipse"),
            ibis_doc_model::Geometry::Formula(f) => match f.preset.as_deref() {
                Some("triangle") => Some("triangle"),
                Some("diamond") => Some("diamond"),
                Some("parallelogram") => Some("parallelogram"),
                Some("trapezoid") => Some("trapezoid"),
                Some("hexagon") => Some("hexagon"),
                Some("octagon") => Some("octagon"),
                Some("heart") => Some("heart"),
                Some("star5") => Some("star5"),
                Some("cloud") => Some("cloud"),
                Some("rightArrow") => Some("rightArrow"),
                Some("teardrop") => Some("teardrop"),
                Some("wedgeRoundRectCallout") => Some("wedgeRoundRectCallout"),
                _ => None,
            },
        }
    }

    /// 図形に合わせてトリミング (DOCX-IMAGE-005): crop picture to preset shape (None or "rect" resets to rect).
    pub(crate) fn crop_picture_to_shape(&mut self, preset: Option<&str>, cx: &mut Context<Self>) {
        self.change_picture_look(|l| {
            l.geometry = match preset {
                None | Some("rect") => None,
                Some(name) => ibis_formats::geometry::preset(name),
            };
        }, cx);
    }

    /// 図のリセット (DOCX-IMAGE-023): the picture's turn, flips, crop, border, brightness and contrast and recolouring are taken
    /// back; its size, name and alternative text stay. One step of undo.
    pub(crate) fn reset_picture(&mut self, cx: &mut Context<Self>) {
        self.change_picture_look(|l| {
            *l = PictureLook { alt_text: std::mem::take(&mut l.alt_text), decorative: l.decorative, name: std::mem::take(&mut l.name), linked_file: l.linked_file.take(), ..Default::default() };
        }, cx);
    }
    /// Outline (border) of the picture at the caret, if any.
    pub fn picture_stroke_at_caret(&self)->Option<Stroke> {
        self.picture_look_at_caret().and_then(|l| l.stroke)
    }
    /// 明るさ・コントラスト: the picture's brightness (`bright`) or contrast changed by `delta` percent (±100).
    pub fn adjust_picture_luminance(&mut self, bright: bool, delta: i32, cx: &mut Context<Self>) {
        self.change_picture_look(|l| {
            let (b, c) = l.luminance.unwrap_or((0, 0));
            let step = delta * 1000;
            let (b, c) = if bright { ((b + step).clamp(-100_000, 100_000), c) } else { (b, (c + step).clamp(-100_000, 100_000)) };
            l.luminance = (b != 0 || c != 0).then_some((b, c));
        }, cx);
    }
    /// 色: the picture recoloured or as it was (`None`).
    pub(crate) fn recolor_picture(&mut self, kind: Option<PictureRecolor>, cx: &mut Context<Self>) {
        self.change_picture_look(|l| {
            match kind {
                None => {
                    l.duotone = None;
                    l.effects.bilevel = None;
                    l.effects.grayscale = false;
                }
                Some(PictureRecolor::Grayscale) => {
                    l.duotone = Some((Rgb(0x000000), Rgb(0xFFFFFF)));
                    l.effects.bilevel = None;
                    l.effects.grayscale = true;
                }
                Some(PictureRecolor::Sepia) => {
                    l.duotone = Some((Rgb(0x3F2300), Rgb(0xFFF3D6)));
                    l.effects.bilevel = None;
                    l.effects.grayscale = false;
                }
                Some(PictureRecolor::Washout) => {
                    l.duotone = None;
                    l.effects.bilevel = None;
                    l.effects.grayscale = false;
                    l.luminance = Some((70_000, -70_000));
                }
                Some(PictureRecolor::BlackAndWhite50) => {
                    l.duotone = None;
                    l.effects.bilevel = Some(50_000);
                    l.effects.grayscale = false;
                }
                Some(PictureRecolor::Blue) => {
                    l.duotone = Some((Rgb(0x002060), Rgb(0xD9E1F2)));
                    l.effects.bilevel = None;
                    l.effects.grayscale = false;
                }
                Some(PictureRecolor::Green) => {
                    l.duotone = Some((Rgb(0x004010), Rgb(0xE2EFDA)));
                    l.effects.bilevel = None;
                    l.effects.grayscale = false;
                }
                Some(PictureRecolor::Red) => {
                    l.duotone = Some((Rgb(0x600000), Rgb(0xFCE4D6)));
                    l.effects.bilevel = None;
                    l.effects.grayscale = false;
                }
                Some(PictureRecolor::Orange) => {
                    l.duotone = Some((Rgb(0x803000), Rgb(0xFFE6CC)));
                    l.effects.bilevel = None;
                    l.effects.grayscale = false;
                }
                Some(PictureRecolor::Purple) => {
                    l.duotone = Some((Rgb(0x400060), Rgb(0xF2E6FF)));
                    l.effects.bilevel = None;
                    l.effects.grayscale = false;
                }
            }
        }, cx);
    }
    /// 透明度: the picture's opacity (0 to 100 000, 100 000 = 100% opaque, None = opaque).
    /// The transparency typed in the shared row (percent): the picture's opacity from `ibis_doc_model::transparency`, the same arithmetic as the other two screens' and the presets' below.
    pub(crate) fn apply_picture_transparency(&mut self, cx: &mut Context<Self>) {
        let Some(text) = self.doc_state().and_then(|s| s.picture_edit.as_ref()).map(|e| e.transparency.read(cx).value().to_string()) else { return };
        let Some(opacity) = ibis_doc_model::transparency::percent_of_text(&text).and_then(ibis_doc_model::transparency::opacity_of_percent) else { return };
        let normalized = opacity.filter(|&a| a < 100_000);
        if self.picture_opacity_at_caret() == normalized {
            return;
        }
        let at = self.picture_at_caret().map(|(at, ..)| at);
        self.typed_step(&format!("picture-transparency|{at:?}"), |e| e.set_picture_opacity(normalized, cx));
    }
    /// `set_picture_opacity` from a preset (the Format menu's 6 steps): the picture panel's transparency field shows the new value (the panel is not left with the old one).
    pub fn set_picture_opacity_shown(&mut self, opacity: Option<i32>, window: &mut Window, cx: &mut Context<Self>) {
        self.set_picture_opacity(opacity, cx);
        self.show_picture_transparency(window, cx);
    }
    /// The transparency typed in the outline's row (percent): the outline colour's alpha from `ibis_doc_model::transparency`, as the other two screens' (GitHub issue #365 T5).
    pub(crate) fn apply_picture_line_transparency(&mut self, cx: &mut Context<Self>) {
        let Some(text) = self.doc_state().and_then(|s| s.picture_edit.as_ref()).map(|e| e.line_transparency.read(cx).value().to_string()) else { return };
        let Some(alpha) = ibis_doc_model::transparency::alpha_of_text(&text) else { return };
        if self.picture_stroke_at_caret().is_none_or(|s| s.color.alpha == alpha) {
            return;
        }
        let at = self.picture_at_caret().map(|(at, ..)| at);
        self.typed_step(&format!("picture-line-transparency|{at:?}"), |e| e.change_picture_look(|l| {
            if let Some(s) = l.stroke.as_mut() {
                s.color = s.color.with_alpha(alpha);
            }
        }, cx));
    }
    /// The picture panel's outline transparency input, when the picture has an outline (for the scenarios).
    pub fn picture_line_transparency_input(&self) -> Option<Entity<InputState>> {
        self.picture_stroke_at_caret()?;
        self.doc_state().and_then(|s| s.picture_edit.as_ref()).map(|e| e.line_transparency.clone())
    }
    /// The picture panel's transparency input (for the scenarios).
    pub fn picture_transparency_input(&self) -> Option<Entity<InputState>> {
        self.doc_state().and_then(|s| s.picture_edit.as_ref()).map(|e| e.transparency.clone())
    }
    /// The picture panel's transparency field as the picture at the caret has it now.
    pub(crate) fn show_picture_transparency(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(input) = self.doc_state().and_then(|s| s.picture_edit.as_ref()).map(|e| e.transparency.clone()) else { return };
        let shown = ibis_doc_model::transparency::percent_of_opacity(self.picture_opacity_at_caret()).to_string();
        if input.read(cx).value().as_str() != shown {
            input.update(cx, |i, cx| i.set_value(shown, window, cx));
        }
    }
    pub(crate) fn set_picture_opacity(&mut self, opacity: Option<i32>, cx: &mut Context<Self>) {
        self.change_picture_look(|l| {
            l.effects.opacity = opacity.filter(|&a| a < 100_000);
        }, cx);
    }
    /// 透明度 of the picture at caret.
    pub fn picture_opacity_at_caret(&self) -> Option<i32> {
        self.picture_look_at_caret().and_then(|l| l.effects.opacity)
    }
    /// 色の彩度: the picture's saturation (0 to 400 000, 100 000 = 100% normal, None = normal).
    pub(crate) fn set_picture_saturation(&mut self, saturation: Option<i32>, cx: &mut Context<Self>) {
        self.change_picture_look(|l| {
            l.effects.saturation = saturation.filter(|&s| s != 100_000);
        }, cx);
    }
    /// 色の彩度 of the picture at caret.
    pub(crate) fn picture_saturation_at_caret(&self) -> Option<i32> {
        self.picture_look_at_caret().and_then(|l| l.effects.saturation)
    }
    /// ぼかし・ソフトエッジ: the soft edge blur radius in EMU.
    pub(crate) fn set_picture_soft_edge(&mut self, rad: Option<i64>, cx: &mut Context<Self>) {
        self.change_picture_look(|l| {
            l.soft_edge = rad.filter(|&r| r > 0);
        }, cx);
    }
    /// ぼかし・ソフトエッジ of the picture at caret.
    pub(crate) fn picture_soft_edge_at_caret(&self) -> Option<i64> {
        self.picture_look_at_caret().and_then(|l| l.soft_edge)
    }
    /// Set or change the border width (EMU) of the picture at the caret.
    pub fn set_picture_border_width(&mut self, width: i64, cx: &mut Context<Self>) {
        self.change_picture_look(|l| {
            if let Some(s) = l.stroke.as_mut() {
                s.width = width;
            } else {
                l.stroke = Some(Stroke::solid(Color::BLACK, width));
            }
        }, cx);
    }
    /// Set or change the border color of the picture at the caret.
    pub fn set_picture_border_color(&mut self, color: Color, cx: &mut Context<Self>) {
        self.change_picture_look(|l| {
            if let Some(s) = l.stroke.as_mut() {
                // The colour is chosen, the transparency kept (as the other two screens' colour fields).
                s.color = color.with_alpha(s.color.alpha);
            } else {
                l.stroke = Some(Stroke::solid(color, Stroke::DEFAULT_WIDTH));
            }
        }, cx);
    }
    /// Set or change the border dash style of the picture at the caret.
    pub(crate) fn set_picture_border_dash(&mut self, dash: LineDash, cx: &mut Context<Self>) {
        self.change_picture_look(|l| {
            if let Some(s) = l.stroke.as_mut() {
                s.dash = dash;
                s.dashed = dash != LineDash::Solid;
            } else {
                l.stroke = Some(Stroke::solid(Color::BLACK, Stroke::DEFAULT_WIDTH).with_dash(dash));
            }
        }, cx);
    }
    /// Remove the border around the picture at the caret.
    pub fn clear_picture_border(&mut self, cx: &mut Context<Self>) {
        self.change_picture_look(|l| l.stroke = None, cx);
    }
    /// Turn the picture a quarter (`turns` 1 clockwise, -1 anticlockwise).
    pub fn turn_picture(&mut self,turns:i32,cx:&mut Context<Self>) {
        self.change_picture_look(|l|l.rotation=(l.rotation+turns*5_400_000).rem_euclid(21_600_000),cx);
    }
    pub fn flip_picture(&mut self,horizontal:bool,cx:&mut Context<Self>) {
        self.change_picture_look(|l|if horizontal {l.flip_h=!l.flip_h} else {l.flip_v=!l.flip_v},cx);
    }
    /// The picture's size in pixels: its file's (the media), else its frame's at 96 dpi.
    fn picture_source_pixels(&self,media:MediaId,frame:EmuSize)->(f64,f64) {
        self.presentation().media(media).and_then(|m|super::editing::picture_pixels(&m.data))
            .map(|(w,h)|(f64::from(w),f64::from(h)))
            .unwrap_or((frame.width as f64/9525.,frame.height as f64/9525.))
    }
    /// The texts of the crop fields (top, bottom, left, right) for `crop`, in `unit`.
    fn crop_field_texts(unit:CropUnit,source:(f64,f64),crop:Crop)->[String;4] {
        let text=|v:i32,side:f64|unit.format(unit.amount(f64::from(v)/100_000.,side));
        [text(crop.top,source.1),text(crop.bottom,source.1),text(crop.left,source.0),text(crop.right,source.0)]
    }
    /// 単位: the crop fields written in `unit` (what is typed is kept as the same lengths; a field that is not a number stays).
    pub(crate) fn set_picture_crop_unit(&mut self,unit:CropUnit,window:&mut Window,cx:&mut Context<Self>) {
        let Some(edit)=self.doc_state().and_then(|s|s.picture_edit.as_ref()) else{return};
        if edit.crop_unit==unit {return;}
        let (old,source,fields)=(edit.crop_unit,edit.crop_source,edit.crop.clone());
        for (i,field) in fields.iter().enumerate() {
            let side=if i<2 {source.1} else {source.0};
            let Ok(amount)=field.read(cx).value().parse_typed::<f64>() else {continue};
            let text=unit.format(unit.amount(old.fraction(amount,side),side));
            field.update(cx,|f,cx|f.set_value(text,window,cx));
        }
        if let Some(edit)=self.doc_state_mut().and_then(|s|s.picture_edit.as_mut()) {edit.crop_unit=unit;edit.error=None;}
        cx.notify();
    }
    /// The panel's size and crop fields written again from the picture (after the crop on the page changed them).
    pub(crate) fn sync_picture_crop_fields(&mut self,window:&mut Window,cx:&mut Context<Self>) {
        if !self.doc_state().is_some_and(|s|s.picture_edit.is_some()) {return;}
        let Some((at,media,size))=self.picture_at_caret() else{return};
        let Some(look)=self.picture_look_of(at) else{return};
        let source=self.picture_source_pixels(media,size);
        let Some(edit)=self.doc_state_mut().and_then(|s|s.picture_edit.as_mut()) else{return};
        let initial=[size_text(size.width),size_text(size.height)];
        let sizes=edit.fields.clone();
        let texts=Self::crop_field_texts(edit.crop_unit,source,look.crop);
        let crops=edit.crop.clone();
        edit.target.2=size;edit.ratio_size=size;edit.initial=initial.clone();edit.crop_source=source;edit.error=None;
        for (field,text) in sizes.iter().zip(initial).chain(crops.iter().zip(texts)) {
            field.update(cx,|f,cx|f.set_value(text,window,cx));
        }
        cx.notify();
    }
    /// Cut the picture as the four fields say (in the unit chosen; each from 0 up to less than the whole, together under the
    /// whole a side).
    pub(crate) fn apply_picture_crop(&mut self,cx:&mut Context<Self>) {
        let Some((fields,unit,source))=self.doc_state().and_then(|s|s.picture_edit.as_ref()).map(|e|(e.crop.clone(),e.crop_unit,e.crop_source)) else{return};
        let value=|f:&Entity<InputState>,side:f64|f.read(cx).value().parse_typed::<f64>().ok().map(|v|unit.fraction(v,side)).filter(|v|v.is_finite()&&*v>=0.&&*v<1.).map(|v|(v*100_000.).round() as i32);
        let values=[value(&fields[0],source.1),value(&fields[1],source.1),value(&fields[2],source.0),value(&fields[3],source.0)];
        let [Some(top),Some(bottom),Some(left),Some(right)]=values else {
            if let Some(edit)=self.doc_state_mut().and_then(|s|s.picture_edit.as_mut()) {edit.error=Some(crate::shell::i18n::text("fix.picture-panel.enter-crop-number-0-up").into());}
            cx.notify();return;
        };
        if top+bottom>=100_000||left+right>=100_000 {
            if let Some(edit)=self.doc_state_mut().and_then(|s|s.picture_edit.as_mut()) {edit.error=Some(crate::shell::i18n::text("fix.picture-panel.top-plus-bottom-left-plus").into());}
            cx.notify();return;
        }
        if let Some(edit)=self.doc_state_mut().and_then(|s|s.picture_edit.as_mut()) {edit.error=None;}
        let next_crop = Crop {left,top,right,bottom};
        if self.picture_look_at_caret().is_some_and(|l| l.crop == next_crop) {
            return;
        }
        self.change_picture_look(|l|l.crop=next_crop,cx);
    }
    pub fn toggle_picture_ratio(&mut self,cx:&mut Context<Self>) {
        if let Some(edit)=self.doc_state_mut().and_then(|s|s.picture_edit.as_mut()) {edit.keep_ratio=!edit.keep_ratio;if edit.keep_ratio{edit.ratio_size=edit.target.2;}}
        cx.notify();
    }
    pub(crate) fn apply_picture_edit(&mut self,window:&mut Window,cx:&mut Context<Self>) {
        self.apply_picture_edit_live(None, window, cx);
    }
    fn apply_picture_edit_live(&mut self, edited: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit)=self.doc_state().and_then(|s|s.picture_edit.as_ref()) else{return};
        let values=edit.fields.clone().map(|f|f.read(cx).value().trim().to_string());
        let target=edit.target;
        let ratio=edit.ratio_size;
        let changed=[values[0]!=edit.initial[0],values[1]!=edit.initial[1]];
        let mut size=match values.clone().map(|v|picture_size_of_text(&v)) { [Some(w),Some(h)]=>Some(EmuSize::new(w,h)),_=>None };
        if edit.keep_ratio && changed.iter().any(|v|*v) {
            size=size.and_then(|mut size|{
                if ratio.width<=0 || ratio.height<=0 {return None;}
                match edited {
                    Some(0) => size.height=(size.width as f64*ratio.height as f64/ratio.width as f64).round() as i64,
                    Some(1) => size.width=(size.height as f64*ratio.width as f64/ratio.height as f64).round() as i64,
                    _ => match changed {
                        [true,false]=>size.height=(size.width as f64*ratio.height as f64/ratio.width as f64).round() as i64,
                        [false,true]=>size.width=(size.height as f64*ratio.width as f64/ratio.height as f64).round() as i64,
                        [true,true]=>if (size.width as f64/size.height as f64-ratio.width as f64/ratio.height as f64).abs()>0.0001 {return None;},
                        _=>{}
                    },
                }
                Some(size)
            });
        }
        let size=size.filter(|s|s.width>=127 && s.height>=127 && s.width<=20116800 && s.height<=20116800);
        if self.picture_at_caret()!=Some(target) || size.is_none() {
            if let Some(edit)=self.doc_state_mut().and_then(|s|s.picture_edit.as_mut()) {edit.error=Some(crate::shell::i18n::text("docx.picture-panel.check-picture-selection-value").into());}
            cx.notify();return;
        }
        let size=size.unwrap();
        if !changed.iter().any(|v|*v) || size == target.2 {
            if edited.is_none() {
                self.apply_picture_alt_text(cx);
                self.focus_handle.focus(window,cx);
            }
            return;
        }
        if crate::document_values::RESIZE_PICTURE.run(self, vec![FlowCommand::SetPictureSize {at:target.0,size}],cx) {
            let formatted=[size_text(size.width),size_text(size.height)];
            if let Some(edit)=self.doc_state_mut().and_then(|s|s.picture_edit.as_mut()) {
                edit.target=(target.0,target.1,size);edit.initial=formatted.clone();edit.error=None;
                let fields=edit.fields.clone();
                for (i,(field,value)) in fields.into_iter().zip(formatted).enumerate() {
                    if edited != Some(i) {
                        field.update(cx,|f,cx|f.set_value(value,window,cx));
                    }
                }
            }
            if edited.is_none() {
                self.apply_picture_alt_text(cx);
                self.apply_picture_name(cx);
                self.focus_handle.focus(window,cx);
            }
        }
        cx.notify();
    }
    pub(crate) fn picture_name_at_caret(&self) -> Option<String> {
        self.picture_look_at_caret().map(|l| l.name)
    }
    pub(crate) fn set_picture_name(&mut self, name: String, cx: &mut Context<Self>) {
        self.change_picture_look(|l| l.name = name, cx);
    }
    pub(crate) fn apply_picture_name(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.doc_state().and_then(|s| s.picture_edit.as_ref()) else { return };
        let new_name = edit.name_field.read(cx).value().trim().to_string();
        if new_name != edit.initial_name {
            self.set_picture_name(new_name.clone(), cx);
            if let Some(edit) = self.doc_state_mut().and_then(|s| s.picture_edit.as_mut()) {
                edit.initial_name = new_name;
            }
        }
    }
    /// The picture's pane follows the document (implimentationRule, the panel's fields and the document): after Undo, Redo or a change made
    /// elsewhere (the link's MCP tools), a field that does not have the focus shows the picture's value again (K0180 R8). Run at every
    /// drawing of the sidebar.
    pub(crate) fn picture_pane_sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.doc_state().and_then(|s| s.picture_edit.as_ref()) else { return };
        let Some((at, _, size)) = self.picture_at_caret() else { return };
        if at != edit.target.0 {
            return;
        }
        self.picture_frame_sync(at, window, cx);
        let Some(edit) = self.doc_state().and_then(|s| s.picture_edit.as_ref()) else { return };
        let look = self.picture_look_at_caret().unwrap_or_default();
        let now = (size, look.effects.opacity, look.stroke.as_ref().map(|s| s.color.alpha), look.crop);
        let moved = edit.synced != Some(now);
        let (fields, crop, crop_unit, crop_source, transparency, line_transparency) = (edit.fields.clone(), edit.crop.clone(), edit.crop_unit, edit.crop_source, edit.transparency.clone(), edit.line_transparency.clone());
        let mut changes: Vec<(Entity<InputState>, String)> = Vec::new();
        let percent = ibis_doc_model::transparency::percent_of_opacity(look.effects.opacity);
        if ibis_doc_model::transparency::percent_of_text(transparency.read(cx).value().trim()).map(|p| p.round() as i64) != Some(percent as i64) {
            changes.push((transparency.clone(), percent.to_string()));
        }
        if let Some(stroke) = &look.stroke {
            let text = ibis_doc_model::transparency::text_of_alpha(stroke.color.alpha);
            if ibis_doc_model::transparency::alpha_of_text(line_transparency.read(cx).value().trim()) != Some(stroke.color.alpha) {
                changes.push((line_transparency.clone(), text));
            }
        }
        let mut sizes = [None, None];
        for (i, emu) in [size.width, size.height].into_iter().enumerate() {
            let typed = picture_size_of_text(fields[i].read(cx).value().trim());
            if typed != Some(emu) {
                let text = size_text(emu);
                changes.push((fields[i].clone(), text.clone()));
                sizes[i] = Some(text);
            }
        }
        let crop_texts = Self::crop_field_texts(crop_unit, crop_source, look.crop);
        for (i, field) in crop.iter().enumerate() {
            let cur = field.read(cx).value().to_string();
            if cur != crop_texts[i] && !crate::shell::chrome::same_numeric_text(&cur, &crop_texts[i]) {
                changes.push((field.clone(), crop_texts[i].clone()));
            }
        }
        if let Some(edit) = self.doc_state_mut().and_then(|s| s.picture_edit.as_mut()) {
            edit.synced = Some(now);
        }
        let mut any_synced = false;
        for (input, text) in &changes {
            if crate::shell::text_field_registry::sync_input_value(input, text.clone(), moved, window, cx) {
                any_synced = true;
            }
        }
        if !any_synced {
            return;
        }
        if let Some(edit) = self.doc_state_mut().and_then(|s| s.picture_edit.as_mut()) {
            for (i, text) in sizes.into_iter().enumerate() {
                if let Some(text) = text {
                    edit.initial[i] = text;
                }
            }
            edit.target.2 = size;
        }
    }
    /// The 図形 tab's size of a selection of the picture and shapes follows the selection and the document (K0180 T9, T10): shapes added to or taken
    /// from the selection make the fields again; after Undo or a change elsewhere a field without the focus shows the shared value again.
    fn picture_frame_sync(&mut self, picture: FlowPos, window: &mut Window, cx: &mut Context<Self>) {
        let mut targets = vec![picture];
        targets.extend(self.selected_flow_shapes().into_iter().filter(|&at| at != picture));
        let Some(edit) = self.doc_state().and_then(|s| s.picture_edit.as_ref()) else { return };
        let current = edit.frame.as_ref().map(|f| f.targets.clone());
        if targets.len() < 2 || current.as_ref() != Some(&targets) {
            let mut subscriptions = Vec::new();
            let frame = if targets.len() < 2 { None } else { self.picture_frame_fields(picture, window, cx, &mut subscriptions) };
            if let Some(edit) = self.doc_state_mut().and_then(|s| s.picture_edit.as_mut()) {
                if edit.frame.is_some() || frame.is_some() {
                    edit.frame = frame;
                    edit._subscriptions.extend(subscriptions);
                }
            }
            return;
        }
        let Some(frame) = edit.frame.as_ref() else { return };
        let sizes: Vec<EmuSize> = targets.iter().filter_map(|&at| self.object_size_at(at)).collect();
        let mut pending = Vec::new();
        for (i, field) in frame.fields.iter().enumerate() {
            let now = frame_number(i, &sizes);
            let typed = field.read(cx).value().trim().to_string();
            // The field still means what the objects have (its own text, or the same number typed): nothing to show again.
            let same = match (frame.numbers[i].resolve(&typed), now.resolve(now.text())) {
                (Typed::Value(a), Typed::Value(b)) => a == b,
                (Typed::Untouched, Typed::Untouched) => true,
                _ => false,
            };
            if !same {
                pending.push((i, field.clone(), now));
            }
        }
        for (i, field, now) in pending {
            if crate::shell::text_field_registry::sync_input_value(&field, now.text().to_string(), false, window, cx)
                && let Some(frame) = self.doc_state_mut().and_then(|s| s.picture_edit.as_mut()).and_then(|e| e.frame.as_mut())
            {
                frame.numbers[i] = now;
            }
        }
    }
    /// The picture's pane is open (its inputs are kept).
    pub fn picture_pane_open(&self) -> bool {
        self.doc_state().is_some_and(|d| d.picture_edit.is_some())
    }
    /// An input of the picture's pane by name (`width`, `height`, `transparency`, `line-transparency`, and the 図形 tab's `frame-width`, `frame-height` of a selection of the picture and shapes), for the scenarios and the sync with changes made elsewhere.
    pub fn picture_pane_input(&self, name: &str) -> Option<Entity<InputState>> {
        let edit = self.doc_state()?.picture_edit.as_ref()?;
        Some(match name {
            "width" => edit.fields[0].clone(),
            "height" => edit.fields[1].clone(),
            "transparency" => edit.transparency.clone(),
            "line-transparency" => edit.line_transparency.clone(),
            "crop-top" => edit.crop[0].clone(),
            "crop-bottom" => edit.crop[1].clone(),
            "crop-left" => edit.crop[2].clone(),
            "crop-right" => edit.crop[3].clone(),
            "frame-width" => edit.frame.as_ref()?.fields[0].clone(),
            "frame-height" => edit.frame.as_ref()?.fields[1].clone(),
            _ => return None,
        })
    }
    /// 画像のサイズ… (the Format menu and the toolbar's button): the shared pane on its 画像 tab (K0180).
    pub fn open_picture_size(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shape_pane_picture_tab = true;
        self.open_picture_edit(window, cx);
    }
    pub fn open_picture_alt_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(s)=self.doc_state_mut(){s.tab_edit=None;}
        self.open_picture_size(window, cx);
        if let Some(state) = self.doc_state().and_then(|s| s.picture_edit.as_ref()) {
            state.alt_desc.update(cx, |f, cx| f.focus(window, cx));
        }
    }
    pub(crate) fn picture_alt_text_at_caret(&self) -> Option<ibis_doc_model::AltText> {
        self.picture_look_at_caret().map(|l| l.alt_text)
    }
    pub(crate) fn set_picture_alt_text(&mut self, alt_text: ibis_doc_model::AltText, cx: &mut Context<Self>) {
        self.change_picture_look(|l| l.alt_text = alt_text, cx);
    }
    pub(crate) fn picture_decorative_at_caret(&self) -> Option<bool> {
        self.picture_look_at_caret().map(|l| l.decorative)
    }
    pub(crate) fn set_picture_decorative(&mut self, decorative: bool, cx: &mut Context<Self>) {
        self.change_picture_look(|l| l.decorative = decorative, cx);
    }
    pub(crate) fn toggle_picture_decorative(&mut self, cx: &mut Context<Self>) {
        let (current_dec, has_panel) = if let Some(edit) = self.doc_state().and_then(|s| s.picture_edit.as_ref()) {
            (edit.decorative, true)
        } else {
            (self.picture_decorative_at_caret().unwrap_or(false), false)
        };
        let new_dec = !current_dec;
        self.set_picture_decorative(new_dec, cx);
        if has_panel {
            if let Some(edit) = self.doc_state_mut().and_then(|s| s.picture_edit.as_mut()) {
                edit.decorative = new_dec;
                edit.initial_decorative = new_dec;
            }
        }
        cx.notify();
    }
    pub(crate) fn apply_picture_alt_text(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.doc_state().and_then(|s| s.picture_edit.as_ref()) else { return };
        if edit.decorative {
            return;
        }
        let title = edit.alt_title.read(cx).value().trim().to_string();
        let description = edit.alt_desc.read(cx).value().trim().to_string();
        let new_alt = ibis_doc_model::AltText { title, description };
        if new_alt != edit.initial_alt {
            self.set_picture_alt_text(new_alt.clone(), cx);
            if let Some(edit) = self.doc_state_mut().and_then(|s| s.picture_edit.as_mut()) {
                edit.initial_alt = new_alt;
            }
        }
    }
    pub fn picture_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        self.doc_state()?.picture_edit.as_ref()?;
        self.render_picture_panel(cx)
    }

    #[inline(never)]
    fn render_picture_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        use crate::shell::shape_format_pane as pane;
        // K0180: the shared 図形の書式 pane with the 図形／画像 tabs. 画像 has every input of the picture; 図形 the frame (size, outline).
        let mut body = v_flex().gap_2();
        body = self.picture_panel_size_section(body, cx)?;
        body = self.picture_panel_color_section(body, cx);
        body = self.picture_panel_effects_section(body, cx)?;
        let frame = self.picture_panel_frame_rows(cx)?;
        let edit = self.doc_state()?.picture_edit.as_ref()?;
        // K0180 T9: with shapes selected too, 図形 has the size they share (`FrameFields`); 画像 keeps the picture's own.
        let size = edit.frame.as_ref().map_or_else(|| edit.fields.clone(), |f| f.fields.clone());
        let multi = edit.frame.is_some();
        let fields = pane::ShapeFormatFields {
            unit: pane::SizeUnit::Point,
            width: size[0].clone(),
            height: size[1].clone(),
            rotation: None,
            rotation_enabled: true,
            left: None,
            top: None,
            fill: None,
            line: None,
            line_width: None,
            font_size: None,
            text_color: None,
            fill_transparency: None,
            line_transparency: None,
            picture_transparency: None,
        };
        let hooks = if multi {
            pane::ShapeFormatHooks { set_tab: |_, _| {}, dash_ui: |_| None, apply: |e, w, cx| e.apply_picture_frame_edit(w, cx) }
        } else {
            pane::ShapeFormatHooks { set_tab: |_, _| {}, dash_ui: |_| None, apply: |e, w, cx| e.apply_picture_edit(w, cx) }
        };
        let spec = pane::ShapeFormatSpec {
            id: "docx",
            plain_title_key: "shape.effects.panel-title",
            tab: 0,
            fields,
            hooks,
            dash: None,
            effects: None,
            lead: Vec::new(),
            after_place: Vec::new(),
            after_line: Vec::new(),
            tail: frame,
            picture: Some(pane::PictureTab { shown: self.shape_pane_picture_tab, body: body.into_any_element() }),
        };
        Some(pane::shape_format_panel(spec, cx))
    }

    /// The picture's frame on the 図形 tab (K0180): its outline (none or a width) and the outline's transparency.
    #[inline(never)]
    fn picture_panel_frame_rows(&mut self, cx: &mut Context<Self>) -> Option<Vec<AnyElement>> {
        let line_transparency_input = self.doc_state()?.picture_edit.as_ref()?.line_transparency.clone();
        let stroke_now = self.picture_stroke_at_caret();
        let mut rows = vec![
            crate::shell::chrome::SegmentControlRow::new(crate::shell::chrome::segment_control::Mode::Intrinsic).label(crate::shell::i18n::text("docx.picture.border.label"))
                .child(crate::shell::chrome::segment_control::SegmentItem::label("pic-border-none",crate::shell::i18n::text("pptx.chrome.no-border"),stroke_now.is_none()).on_click(cx.listener(|this, _, _, cx| this.clear_picture_border(cx))))
                .child(crate::shell::chrome::segment_control::SegmentItem::label("pic-border-w1","1 pt",stroke_now.as_ref().is_some_and(|s| s.width == 12_700)).on_click(cx.listener(|this, _, _, cx| this.set_picture_border_width(12_700, cx))))
                .child(crate::shell::chrome::segment_control::SegmentItem::label("pic-border-w2",crate::shell::chrome::number_text("1.5 pt"),stroke_now.as_ref().is_some_and(|s| s.width == 19_050)).on_click(cx.listener(|this, _, _, cx| this.set_picture_border_width(19_050, cx))))
                .child(crate::shell::chrome::segment_control::SegmentItem::label("pic-border-w3","3 pt",stroke_now.as_ref().is_some_and(|s| s.width == 38_100)).on_click(cx.listener(|this, _, _, cx| this.set_picture_border_width(38_100, cx))))
                .child(crate::shell::chrome::segment_control::SegmentItem::label("pic-border-w6","6 pt",stroke_now.as_ref().is_some_and(|s| s.width == 76_200)).on_click(cx.listener(|this, _, _, cx| this.set_picture_border_width(76_200, cx))))
                .into_any_element(),
        ];
        if stroke_now.is_some() {
            rows.push(crate::shell::shape_format_pane::transparency_row("shape.line-transparency", &line_transparency_input, "docx-picture-line-transparency".into(), |e, _, cx| e.apply_picture_line_transparency(cx), cx).into_any_element());
        }
        Some(rows)
    }

    #[inline(never)]
    fn picture_panel_size_section(&mut self, body: Div, cx: &mut Context<Self>) -> Option<Div> {
        let edit = self.doc_state()?.picture_edit.as_ref()?;
        let name_field = edit.name_field.clone();
        let fields = edit.fields.clone();
        let crop = edit.crop.clone();
        let (crop_unit, crop_source) = (edit.crop_unit, edit.crop_source);
        let ratio = edit.keep_ratio;
        let error = edit.error.clone();
        let geom_preset = self.picture_geometry_preset_at_caret();
        let field_cx = &*cx;
        type Step = fn(&mut BaseEditor, f32, &mut Window, &mut Context<BaseEditor>);
        let spin_row = |label: &'static str, field: &Entity<InputState>, id: &'static str, spec: crate::shell::chrome::SpinnerSpec, on_step: Step| crate::shell::chrome::text_field_row(crate::shell::i18n::text(label), crate::shell::chrome::text_field(field).full_width().unit(if id.starts_with("picture-crop"){crop_unit.abbreviation()}else{"pt"},px(if id.starts_with("picture-crop"){32.}else{22.})).spinner(id, spec, field_cx, on_step));
        // Size (pt): Enter applies it, so does ▲▼. Crop (%): applied by its button only, ▲▼ only change the number.
        let size_spec = crate::shell::chrome::SpinnerSpec::new(1.0, 6).range(1.0, 1584.0);
        let crop_spec = crate::shell::chrome::SpinnerSpec::new(crop_unit.step() as f32, 6).min(0.0);
        let crop_spec = if crop_unit == CropUnit::Percent { crop_spec.max(99.0) } else { crop_spec };
        // The size left after the crop follows what is typed, in the unit.
        let amounts: Vec<f64> = crop.iter().map(|f| f.read(field_cx).value().parse_typed::<f64>().unwrap_or(0.)).collect();
        let fractions = [crop_unit.fraction(amounts[2], crop_source.0), crop_unit.fraction(amounts[0], crop_source.1), crop_unit.fraction(amounts[3], crop_source.0), crop_unit.fraction(amounts[1], crop_source.1)];
        let (kept_w, kept_h) = cropped_size(crop_unit, crop_source, fractions);
        let crop_size_text = crate::shell::i18n::format("pptx.crop-panel.size", &[("width", &format!("{} {}", crop_unit.format(kept_w), crop_unit.abbreviation())), ("height", &format!("{} {}", crop_unit.format(kept_h), crop_unit.abbreviation()))]);
        let apply_size: Step = |this, _, window, cx| this.apply_picture_edit(window, cx);
        let no_apply: Step = |e, _, _, cx| e.apply_picture_crop(cx);
        Some(
            body.child(crate::shell::chrome::text_field_row(crate::shell::i18n::text("docx.picture.name"),crate::shell::chrome::text_field(&name_field).full_width()).stacked())
                .child(spin_row("docx.picture-panel.width-pt", &fields[0], "picture-width", size_spec, apply_size))
                .child(spin_row("docx.picture-panel.height-pt", &fields[1], "picture-height", size_spec, apply_size))
                .child(crate::shell::chrome::checkbox_row("", [crate::shell::chrome::checkbox_button("picture-ratio",crate::shell::i18n::text("docx.picture-panel.lock-aspect-ratio"),ratio,false,cx.listener(|this,_,_,cx|this.toggle_picture_ratio(cx)))]))
                .children(error.map(|e| div().text_sm().child(e)))
                .child(h_flex().gap_2()

                    .child(crate::shell::chrome::action_button("picture-replace").small().label(crate::shell::i18n::text("_docx.change-picture")).on_click(cx.listener(|this, _, window, cx| this.doc_pick_replacement_picture(window, cx))))
                    .child(crate::shell::chrome::action_button("picture-compress").small().label(crate::shell::i18n::text("docx.picture.compress")).on_click(cx.listener(|this, _, window, cx| this.open_docx_compress_panel(window, cx)))))
                .child(div().pt_2().text_sm().child(crate::shell::i18n::text("fix.picture-panel.rotate-flip")))
                .child(h_flex().gap_1().flex_wrap()
                    .child(crate::shell::chrome::action_button("picture-turn-left").small().icon(crate::shell::icons::Material("rotate_90_degrees_ccw")).tooltip(crate::shell::i18n::text("fix.picture-panel.rotate-left-90")).on_click(cx.listener(|this, _, _, cx| this.turn_picture(-1, cx))))
                    .child(crate::shell::chrome::action_button("picture-turn-right").small().icon(crate::shell::icons::Material("rotate_90_degrees_cw")).tooltip(crate::shell::i18n::text("fix.picture-panel.rotate-right-90")).on_click(cx.listener(|this, _, _, cx| this.turn_picture(1, cx))))
                    .child(crate::shell::chrome::action_button("picture-flip-h").small().icon(crate::shell::icons::Material("flip")).tooltip(crate::shell::i18n::text("fix.picture-panel.flip-horizontal")).on_click(cx.listener(|this, _, _, cx| this.flip_picture(true, cx))))
                    .child(crate::shell::chrome::action_button("picture-flip-v").small().icon(Icon::new(crate::shell::icons::Material("flip")).transform(gpui::Transformation::rotate(gpui::radians(std::f32::consts::FRAC_PI_2)))).tooltip(crate::shell::i18n::text("fix.picture-panel.flip-vertical")).on_click(cx.listener(|this, _, _, cx| this.flip_picture(false, cx)))))
                .child(crate::shell::chrome::action_button("picture-reset").small().label(crate::shell::i18n::text("docx.picture.reset")).on_click(cx.listener(|this, _, _, cx| this.reset_picture(cx))))
                .child(div().pt_2().text_sm().child(crate::shell::i18n::text("fix.picture-panel.crop")))
                .child(crate::shell::chrome::action_button("picture-crop-mode").small().icon(crate::shell::icons::Material("crop")).label(crate::shell::i18n::text("_shell.crop-mode")).on_click(cx.listener(|this, _, window, cx| this.begin_crop_mode(window, cx))))
                .child(crate::shell::chrome::segment_control_row(crate::shell::i18n::text("pptx.crop-panel.unit"), CropUnit::ALL.map(|u| {
                    crate::shell::chrome::segment_control::SegmentItem::label(format!("picture-crop-unit-{}", u.abbreviation()), u.abbreviation(), u == crop_unit)
                        .on_click(cx.listener(move |e, _, w, cx| e.set_picture_crop_unit(u, w, cx)))
                })))
                .child(spin_row("_shell.top", &crop[0], "picture-crop-top", crop_spec, no_apply))
                .child(spin_row("_shell.bottom", &crop[1], "picture-crop-bottom", crop_spec, no_apply))
                .child(spin_row("_shell.left", &crop[2], "picture-crop-left", crop_spec, no_apply))
                .child(spin_row("_shell.right", &crop[3], "picture-crop-right", crop_spec, no_apply))
                .child(div().id("picture-crop-size").text_sm().child(crop_size_text))
                .child(div().pt_2().text_sm().child(crate::shell::i18n::text("docx.picture.crop-to-shape.label")))
                .child(crate::shell::chrome::radio_group_row("", vec![(crate::shell::chrome::radio_button("pic-crop-rect",geom_preset.is_none(),false,crate::shell::i18n::text("docx.picture.crop-to-shape.rect"),cx.listener(|this, _, _, cx| this.crop_picture_to_shape(None, cx)))).into_any_element(), (crate::shell::chrome::radio_button("pic-crop-round-rect",geom_preset == Some("roundRect"),false,crate::shell::i18n::text("docx.picture.crop-to-shape.round-rect"),cx.listener(|this, _, _, cx| this.crop_picture_to_shape(Some("roundRect"), cx)))).into_any_element(), (crate::shell::chrome::radio_button("pic-crop-ellipse",geom_preset == Some("ellipse"),false,crate::shell::i18n::text("docx.picture.crop-to-shape.ellipse"),cx.listener(|this, _, _, cx| this.crop_picture_to_shape(Some("ellipse"), cx)))).into_any_element(), (crate::shell::chrome::radio_button("pic-crop-triangle",geom_preset == Some("triangle"),false,crate::shell::i18n::text("docx.picture.crop-to-shape.triangle"),cx.listener(|this, _, _, cx| this.crop_picture_to_shape(Some("triangle"), cx)))).into_any_element(), (crate::shell::chrome::radio_button("pic-crop-diamond",geom_preset == Some("diamond"),false,crate::shell::i18n::text("docx.picture.crop-to-shape.diamond"),cx.listener(|this, _, _, cx| this.crop_picture_to_shape(Some("diamond"), cx)))).into_any_element(), (crate::shell::chrome::radio_button("pic-crop-heart",geom_preset == Some("heart"),false,crate::shell::i18n::text("docx.picture.crop-to-shape.heart"),cx.listener(|this, _, _, cx| this.crop_picture_to_shape(Some("heart"), cx)))).into_any_element(), (crate::shell::chrome::radio_button("pic-crop-star5",geom_preset == Some("star5"),false,crate::shell::i18n::text("docx.picture.crop-to-shape.star5"),cx.listener(|this, _, _, cx| this.crop_picture_to_shape(Some("star5"), cx)))).into_any_element(), (crate::shell::chrome::radio_button("pic-crop-cloud",geom_preset == Some("cloud"),false,crate::shell::i18n::text("docx.picture.crop-to-shape.cloud"),cx.listener(|this, _, _, cx| this.crop_picture_to_shape(Some("cloud"), cx)))).into_any_element()])),
        )
    }

    #[inline(never)]
    fn picture_panel_color_section(&mut self, body: Div, cx: &mut Context<Self>) -> Div {
        let duotone_now = self.picture_look_at_caret().and_then(|l| l.duotone);
        let saturation_now = self.picture_saturation_at_caret();
        let bilevel_now = self.picture_look_at_caret().and_then(|l| l.effects.bilevel);
        let lum_now = self.picture_look_at_caret().and_then(|l| l.luminance);
        body.child(div().pt_2().text_sm().child(crate::shell::i18n::text("docx.picture-panel.picture-corrections")))
            .child(h_flex().gap_1().flex_wrap()
                .child(crate::shell::chrome::action_button("pic-bright-down").small().label(crate::shell::i18n::text("docx.picture-panel.brightness-10-percent")).on_click(cx.listener(|this, _, _, cx| this.adjust_picture_luminance(true, -10, cx))))
                .child(crate::shell::chrome::action_button("pic-bright-up").small().label(crate::shell::i18n::text("docx.picture-panel.brightness-plus-10-percent")).on_click(cx.listener(|this, _, _, cx| this.adjust_picture_luminance(true, 10, cx))))
                .child(crate::shell::chrome::action_button("pic-contrast-down").small().label(crate::shell::i18n::text("docx.picture-panel.contrast-10-percent")).on_click(cx.listener(|this, _, _, cx| this.adjust_picture_luminance(false, -10, cx))))
                .child(crate::shell::chrome::action_button("pic-contrast-up").small().label(crate::shell::i18n::text("docx.picture-panel.contrast-plus-10-percent")).on_click(cx.listener(|this, _, _, cx| this.adjust_picture_luminance(false, 10, cx)))))
            .child(div().pt_2().text_sm().child(crate::shell::i18n::text("docx.picture-panel.color-recolor")))
            .child(crate::shell::chrome::radio_group_row("", vec![(crate::shell::chrome::radio_button("pic-recolor-none",duotone_now.is_none() && bilevel_now.is_none() && lum_now != Some((70_000, -70_000)),false,crate::shell::i18n::text("docx.picture-panel.no-recolor"),cx.listener(|this, _, _, cx| this.recolor_picture(None, cx)))).into_any_element(), (crate::shell::chrome::radio_button("pic-recolor-gray",duotone_now == Some((Rgb(0x000000), Rgb(0xFFFFFF))),false,crate::shell::i18n::text("pptx.print-panel.grayscale"),cx.listener(|this, _, _, cx| this.recolor_picture(Some(PictureRecolor::Grayscale), cx)))).into_any_element(), (crate::shell::chrome::radio_button("pic-recolor-sepia",duotone_now == Some((Rgb(0x3F2300), Rgb(0xFFF3D6))),false,crate::shell::i18n::text("docx.picture-panel.sepia"),cx.listener(|this, _, _, cx| this.recolor_picture(Some(PictureRecolor::Sepia), cx)))).into_any_element(), (crate::shell::chrome::radio_button("pic-recolor-washout",lum_now == Some((70_000, -70_000)),false,crate::shell::i18n::text("docx.picture-panel.washout"),cx.listener(|this, _, _, cx| this.recolor_picture(Some(PictureRecolor::Washout), cx)))).into_any_element(), (crate::shell::chrome::radio_button("pic-recolor-bw50",bilevel_now == Some(50_000),false,crate::shell::i18n::text("docx.picture-panel.black-and-white"),cx.listener(|this, _, _, cx| this.recolor_picture(Some(PictureRecolor::BlackAndWhite50), cx)))).into_any_element(), (crate::shell::chrome::radio_button("pic-recolor-blue",duotone_now == Some((Rgb(0x002060), Rgb(0xD9E1F2))),false,crate::shell::i18n::text("_docx.blue"),cx.listener(|this, _, _, cx| this.recolor_picture(Some(PictureRecolor::Blue), cx)))).into_any_element(), (crate::shell::chrome::radio_button("pic-recolor-green",duotone_now == Some((Rgb(0x004010), Rgb(0xE2EFDA))),false,crate::shell::i18n::text("_docx.green"),cx.listener(|this, _, _, cx| this.recolor_picture(Some(PictureRecolor::Green), cx)))).into_any_element(), (crate::shell::chrome::radio_button("pic-recolor-red",duotone_now == Some((Rgb(0x600000), Rgb(0xFCE4D6))),false,crate::shell::i18n::text("_docx.red"),cx.listener(|this, _, _, cx| this.recolor_picture(Some(PictureRecolor::Red), cx)))).into_any_element(), (crate::shell::chrome::radio_button("pic-recolor-orange",duotone_now == Some((Rgb(0x803000), Rgb(0xFFE6CC))),false,crate::shell::i18n::text("_docx.orange"),cx.listener(|this, _, _, cx| this.recolor_picture(Some(PictureRecolor::Orange), cx)))).into_any_element(), (crate::shell::chrome::radio_button("pic-recolor-purple",duotone_now == Some((Rgb(0x400060), Rgb(0xF2E6FF))),false,crate::shell::i18n::text("docx.picture-panel.purple"),cx.listener(|this, _, _, cx| this.recolor_picture(Some(PictureRecolor::Purple), cx)))).into_any_element()]))
            .child(crate::shell::chrome::SegmentControlRow::new(crate::shell::chrome::segment_control::Mode::Intrinsic).label(crate::shell::i18n::text("docx.picture-panel.saturation"))
                .child(crate::shell::chrome::segment_control::SegmentItem::label("pic-sat-0","0%",saturation_now == Some(0)).on_click(cx.listener(|this, _, _, cx| this.set_picture_saturation(Some(0), cx))))
                .child(crate::shell::chrome::segment_control::SegmentItem::label("pic-sat-50","50%",saturation_now == Some(50_000)).on_click(cx.listener(|this, _, _, cx| this.set_picture_saturation(Some(50_000), cx))))
                .child(crate::shell::chrome::segment_control::SegmentItem::label("pic-sat-100","100%",saturation_now.is_none() || saturation_now == Some(100_000)).on_click(cx.listener(|this, _, _, cx| this.set_picture_saturation(None, cx))))
                .child(crate::shell::chrome::segment_control::SegmentItem::label("pic-sat-200","200%",saturation_now == Some(200_000)).on_click(cx.listener(|this, _, _, cx| this.set_picture_saturation(Some(200_000), cx))))
                .child(crate::shell::chrome::segment_control::SegmentItem::label("pic-sat-300","300%",saturation_now == Some(300_000)).on_click(cx.listener(|this, _, _, cx| this.set_picture_saturation(Some(300_000), cx)))))
    }

    #[inline(never)]
    fn picture_panel_effects_section(&mut self, body: Div, cx: &mut Context<Self>) -> Option<Div> {
        let edit = self.doc_state()?.picture_edit.as_ref()?;
        let alt_title = edit.alt_title.clone();
        let alt_desc = edit.alt_desc.clone();
        let decorative = edit.decorative;
        let transparency_input = edit.transparency.clone();
        let soft_edge_now = self.picture_soft_edge_at_caret();
        let row = |label: &'static str, field: &Entity<InputState>| crate::shell::chrome::text_field_row(crate::shell::i18n::text(label), crate::shell::chrome::text_field(field).full_width());
        let mut body = body
            .child(crate::shell::shape_format_pane::transparency_row("shape.picture-transparency", &transparency_input, "docx-picture-transparency".into(), |e, _, cx| e.apply_picture_transparency(cx), cx))
            .child(crate::shell::chrome::SegmentControlRow::new(crate::shell::chrome::segment_control::Mode::Intrinsic).label(crate::shell::i18n::text("docx.picture-panel.soft-edge"))
                .child(crate::shell::chrome::segment_control::SegmentItem::label("pic-soft-0",crate::shell::i18n::text("pptx.chrome.no-border"),soft_edge_now.is_none()).on_click(cx.listener(|this, _, _, cx| this.set_picture_soft_edge(None, cx))))
                .child(crate::shell::chrome::segment_control::SegmentItem::label("pic-soft-1","1 pt",soft_edge_now == Some(12_700)).on_click(cx.listener(|this, _, _, cx| this.set_picture_soft_edge(Some(12_700), cx))))
                .child(crate::shell::chrome::segment_control::SegmentItem::label("pic-soft-2",crate::shell::chrome::number_text("2.5 pt"),soft_edge_now == Some(31_750)).on_click(cx.listener(|this, _, _, cx| this.set_picture_soft_edge(Some(31_750), cx))))
                .child(crate::shell::chrome::segment_control::SegmentItem::label("pic-soft-5","5 pt",soft_edge_now == Some(63_500)).on_click(cx.listener(|this, _, _, cx| this.set_picture_soft_edge(Some(63_500), cx))))
                .child(crate::shell::chrome::segment_control::SegmentItem::label("pic-soft-10","10 pt",soft_edge_now == Some(127_000)).on_click(cx.listener(|this, _, _, cx| this.set_picture_soft_edge(Some(127_000), cx)))))
            .child(div().pt_2().text_sm().child(crate::shell::i18n::text("docx.picture.alt-text")))
            .child(crate::shell::chrome::checkbox_row("", [crate::shell::chrome::checkbox_button("picture-decorative",crate::shell::i18n::text("docx.picture.decorative"),decorative,false,cx.listener(|this, _, _, cx| this.toggle_picture_decorative(cx)))]));
        if decorative {
            body = body.child(div().text_xs().text_color(rgb(0x5f6368)).child(crate::shell::i18n::text("docx.picture.decorative.hint")));
        } else {
            body = body
                .child(div().text_xs().text_color(rgb(0x5f6368)).child(crate::shell::i18n::text("docx.picture.alt-text.hint")))
                .child(row("docx.picture.alt-text.title", &alt_title))
                .child(row("docx.picture.alt-text.desc", &alt_desc))
;
        }
        let editing_wp = self.is_editing_wrap_points();
        let poly_opt = self.picture_wrap_polygon_at_caret();
        body = body
            .child(div().pt_2().text_sm().child(crate::shell::i18n::text("docx.picture.edit-wrap-points")))
            .child(h_flex().gap_1().flex_wrap()
                .child(crate::shell::chrome::checkbox_row("", [crate::shell::chrome::checkbox_button("pic-wrap-points-toggle",crate::shell::i18n::text("docx.picture.edit-wrap-points"),editing_wp,false,cx.listener(|this, _, _, cx| this.toggle_edit_wrap_points(cx)))]))
                .child(crate::shell::chrome::action_button("pic-wrap-points-rect").small().label(crate::shell::i18n::text("docx.picture.wrap-points.rect")).on_click(cx.listener(|this, _, _, cx| { this.apply_picture_wrap_polygon_preset("rect", cx); })))
                .child(crate::shell::chrome::action_button("pic-wrap-points-diamond").small().label(crate::shell::i18n::text("docx.picture.wrap-points.diamond")).on_click(cx.listener(|this, _, _, cx| { this.apply_picture_wrap_polygon_preset("diamond", cx); })))
                .child(crate::shell::chrome::action_button("pic-wrap-points-octagon").small().label(crate::shell::i18n::text("docx.picture.wrap-points.octagon")).on_click(cx.listener(|this, _, _, cx| { this.apply_picture_wrap_polygon_preset("octagon", cx); })))
                .child(crate::shell::chrome::action_button("pic-wrap-points-inset").small().label(crate::shell::i18n::text("docx.picture.wrap-points.inset")).on_click(cx.listener(|this, _, _, cx| { this.apply_picture_wrap_polygon_preset("inset", cx); })))
                .child(crate::shell::chrome::action_button("pic-wrap-points-reset").small().label(crate::shell::i18n::text("docx.picture.wrap-points.reset")).on_click(cx.listener(|this, _, _, cx| { this.reset_picture_wrap_points(cx); }))));
        if editing_wp || poly_opt.is_some() {
            let poly = poly_opt.unwrap_or_else(ibis_doc_model::WrapPolygon::default_rect_21600);
            let mut vertices = vec![poly.start];
            vertices.extend(poly.line_to.iter().copied());
            for (idx, pt) in vertices.iter().enumerate().take(8) {
                let pct_x = (pt.x as f64 / 216.0).round() as i32;
                let pct_y = (pt.y as f64 / 216.0).round() as i32;
                body = body.child(
                    h_flex().gap_1().items_center()
                        .child(div().w(px(88.)).text_xs().child(format!("#{idx} ({pct_x}%, {pct_y}%)")))
                        .child(crate::shell::chrome::action_button(("wp-left", idx)).small().label("←").on_click(cx.listener(move |this, _, _, cx| { this.nudge_picture_wrap_point(idx, -1080, 0, cx); })))
                        .child(crate::shell::chrome::action_button(("wp-right", idx)).small().label("→").on_click(cx.listener(move |this, _, _, cx| { this.nudge_picture_wrap_point(idx, 1080, 0, cx); })))
                        .child(crate::shell::chrome::action_button(("wp-up", idx)).small().label("↑").on_click(cx.listener(move |this, _, _, cx| { this.nudge_picture_wrap_point(idx, 0, -1080, cx); })))
                        .child(crate::shell::chrome::action_button(("wp-down", idx)).small().label("↓").on_click(cx.listener(move |this, _, _, cx| { this.nudge_picture_wrap_point(idx, 0, 1080, cx); })))
                        .child(crate::shell::chrome::action_button(("wp-del", idx)).small().label("-").disabled(idx == 0 || poly.line_to.len() <= 3).on_click(cx.listener(move |this, _, _, cx| { this.remove_picture_wrap_point(idx, cx); })))
                );
            }
            body = body.child(
                crate::shell::chrome::action_button("pic-wrap-points-add")
                    .small()
                    .label(crate::shell::i18n::text("docx.picture.wrap-points.add-vertex"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.insert_picture_wrap_point(1, ibis_doc_model::WrapPoint::new(10_800, 2_700), cx);
                    })),
            );
        }
        Some(body)
    }

    /// Collect all pictures/shapes in the document for the Selection Pane.
    pub(crate) fn document_picture_objects(&self) -> Vec<PictureObjectInfo> {
        let mut list = Vec::new();
        let Some(flow) = self.flow() else { return list };
        for b in &flow.body {
            if let ibis_doc_model::Block::Paragraph(p) = b {
                let mut offset = 0;
                for r in &p.runs {
                    match &r.kind {
                        FlowRunKind::Picture { size, look, .. } | FlowRunKind::PictureControl { size, look, .. } => {
                            let name = if look.name.is_empty() {
                                crate::shell::i18n::format("_docx.picture-n", &[("n", &(list.len() + 1))])
                            } else {
                                look.name.clone()
                            };
                            list.push(PictureObjectInfo {
                                at: FlowPos::new(p.id, offset),
                                name,
                                size: *size,
                            });
                        }
                        FlowRunKind::Shape(s) => {
                            if let ibis_doc_model::ShapeKind::Picture(pic) = &s.kind {
                                let name = if pic.name.is_empty() {
                                    crate::shell::i18n::format("_docx.picture-n", &[("n", &(list.len() + 1))])
                                } else {
                                    pic.name.clone()
                                };
                                let size = EmuSize::new(s.frame.width, s.frame.height);
                                list.push(PictureObjectInfo {
                                    at: FlowPos::new(p.id, offset),
                                    name,
                                    size,
                                });
                            }
                        }
                        _ => {}
                    }
                    offset += r.len();
                }
            }
        }
        list
    }

    /// Select and jump caret to picture at `at`.
    pub(crate) fn select_picture_at(&mut self, at: FlowPos, cx: &mut Context<Self>) {
        if let Some(state) = self.doc_state_mut() {
            state.anchor = Some(at);
            state.caret = Some(FlowPos::new(at.para, at.offset + 1));
        }
        cx.notify();
    }

    /// Open the Selection Pane (オブジェクトの選択と表示).
    pub fn open_selection_pane(&mut self, cx: &mut Context<Self>) {
        if let Some(s)=self.doc_state_mut(){s.tab_edit=None;}
        if let Some(state) = self.doc_state_mut() {
            state.selection_pane = true;
            state.selection_reorder = Default::default();
            state.picture_edit = None;
            state.table_size = None;
            state.font_edit = None;
            state.color_edit = None;
            state.paragraph_edit = None;
            state.style_edit = None;
            state.link = None;
            state.find = None;
            state.comments = None;
        }
        self.promote_right_pane("selection_pane_panel");
        cx.notify();
    }

    /// All selectable drawing objects, including shapes/text boxes and inline pictures.
    pub(crate) fn document_selection_objects(&self) -> Vec<SelectionObjectInfo> {
        // limit-ok: tables nest at most ibis_doc_model::MAX_TABLE_NESTING (64) levels in a document that is read or made, so this walk of cells inside cells is at most that deep
        fn collect(blocks: &[ibis_doc_model::Block], objects: &mut Vec<SelectionObjectInfo>) {
            for block in blocks {
                match block {
                    ibis_doc_model::Block::Paragraph(p) => {
                        let mut offset = 0;
                        for run in &p.runs {
                            let data = match &run.kind {
                                FlowRunKind::Shape(shape) => {
                                    let (name, icon) = match &shape.kind {
                                        ibis_doc_model::ShapeKind::Picture(picture) => (picture.name.clone(), "image"),
                                        ibis_doc_model::ShapeKind::TextBox(body) => (body.text(), "text_fields"),
                                        ibis_doc_model::ShapeKind::Auto(auto) => (auto.text.as_ref().map(|t| t.text()).unwrap_or_default(), "category"),
                                        ibis_doc_model::ShapeKind::Chart(_) => (String::new(), "bar_chart"),
                                        _ => (String::new(), "category"),
                                    };
                                    Some((name, icon, shape.floating.clone()))
                                }
                                FlowRunKind::Picture { look, .. } | FlowRunKind::PictureControl { look, .. } => Some((look.name.clone(), "image", None)),
                                _ => None,
                            };
                            if let Some((name, icon, anchor)) = data {
                                let name = if name.trim().is_empty() {
                                    crate::shell::i18n::format("docx.selection-pane.object-number", &[("number", &(objects.len() + 1))])
                                } else { name.lines().next().unwrap_or_default().chars().take(64).collect() };
                                objects.push(SelectionObjectInfo { at: FlowPos::new(p.id, offset), name, icon, anchor });
                            }
                            offset += run.len();
                        }
                    }
                    ibis_doc_model::Block::Table(table) => for row in &table.rows { for cell in &row.cells { collect(&cell.blocks, objects); } },
                }
            }
        }
        let mut objects = Vec::new();
        if let Some(doc) = self.flow() { collect(&doc.body, &mut objects); }
        // First row represents the foremost floating object; inline items keep document order.
        objects.sort_by(|a, b| match (&a.anchor, &b.anchor) {
            (Some(a), Some(b)) => b.relative_height.cmp(&a.relative_height),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        });
        objects
    }

    /// Commit all changed Z positions in one document transaction (one Undo).
    pub(crate) fn reorder_selection_objects(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        let mut objects = self.document_selection_objects().into_iter().filter(|o| o.anchor.is_some()).collect::<Vec<_>>();
        if from == to || from >= objects.len() || to >= objects.len() { return; }
        let moved = objects.remove(from);
        objects.insert(to, moved);
        let count = objects.len();
        let commands = objects.into_iter().enumerate().filter_map(|(index, object)| {
            let mut anchor = object.anchor?;
            // relativeHeight is an ordering key; consecutive ranks give a strict order even if the source used ties.
            let rank = u32::try_from(count - index).unwrap_or(u32::MAX);
            if anchor.relative_height == rank { return None; }
            anchor.relative_height = rank;
            Some(FlowCommand::SetPictureFloating { at: object.at, anchor: Some(anchor) })
        }).collect::<Vec<_>>();
        crate::document_values::FLOAT_PICTURES.run(self, commands, cx);
    }

    /// Selection uses the app-wide table and its animated, Escape-cancellable drag behavior.
    pub fn selection_pane_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let state = self.doc_state()?;
        if !state.selection_pane { return None; }
        let reorder = state.selection_reorder.clone();
        let objects = self.document_selection_objects();
        let current_at = self.ordered_selection().map(|(start, _)| start);
        let mut body = v_flex().gap_2().w_full().min_w_0();
        if objects.is_empty() {
            body = body.child(div().text_sm().text_color(crate::shell::chrome::text_secondary()).child(crate::shell::i18n::text("docx.selection-pane.empty")));
        } else {
            let (floating, inline): (Vec<_>, Vec<_>) = objects.into_iter().partition(|o| o.anchor.is_some());
            if !floating.is_empty() {
                use crate::shell::chrome::virtual_table::{TableCell, TableColumn, TableRow};
                let editor = cx.weak_entity();
                let count = floating.len();
                let items = std::rc::Rc::new(floating);
                let build = {
                    let (items, editor) = (items.clone(), editor.clone());
                    move |range: std::ops::Range<usize>, _: &mut Window, _: &mut App| -> Vec<TableRow> {
                        range.filter_map(|i| items.get(i).map(|o| (i, o.at, o.icon, o.name.clone()))).map(|(i, at, icon, name)| {
                            let select = editor.clone();
                            let cell = TableCell::text(name.clone()).text_sm().leading(Icon::new(Material(icon)).size(px(16.)), 20.);
                            TableRow::new(vec![cell])
                                .selected(current_at == Some(at))
                                .on_click(move |_, _, cx| { let _ = select.update(cx, |e, cx| { e.select_picture_at(at, cx); e.clear_shape_selection(); e.select_shape_at_caret(); }); })
                                .draggable(i as u64, SharedString::from(name))
                                .drop_between(i as u64)
                        }).collect()
                    }
                };
                body = body.child(crate::shell::chrome::data_table::DataTable::reorder_list("docx-selection-floating", vec![TableColumn::flex("name")], vec![TableCell::text(crate::shell::i18n::text("docx.selection-pane.object-name")).text_sm()], &reorder, count, build, |e, from, to, _, cx| e.reorder_selection_objects(from, to, cx), cx).fit_rows(10));
            }
            if !inline.is_empty() {
                // The shared table (#456), as the floating ones: one line, cut with a tooltip. In line with the text, so not reordered; as high as all its rows.
                use crate::shell::chrome::virtual_table::{TableCell, TableColumn, TableRow, TableState};
                let editor = cx.weak_entity();
                let count = inline.len();
                let build = move |range: std::ops::Range<usize>, _: &mut Window, _: &mut App| -> Vec<TableRow> {
                    range.filter_map(|i| inline.get(i).map(|o| (o.at, o.icon, o.name.clone()))).map(|(at, icon, name)| {
                        let select = editor.clone();
                        TableRow::new(vec![TableCell::text(name).text_sm().leading(Icon::new(Material(icon)).size(px(16.)), 20.)])
                            .selected(current_at == Some(at))
                            .on_click(move |_, _, cx| { let _ = select.update(cx, |e, cx| { e.select_picture_at(at, cx); e.clear_shape_selection(); }); })
                    }).collect()
                };
                body = body.child(div().text_sm().child(crate::shell::i18n::text("_docx.in-line-with-text")))
                    .child(crate::shell::chrome::data_table::DataTable::virtualized("docx-selection-inline", vec![TableColumn::flex("name")], vec![TableCell::text(crate::shell::i18n::text("docx.selection-pane.object-name")).text_sm()], TableState::default(), count, build, cx).fit_rows(count));
            }
        }
        Some(SidebarPanel { title: crate::shell::i18n::text("docx.selection-pane.title"), body: body.into_any_element() })
    }

}

#[derive(Clone, Debug)]
pub(crate) struct PictureObjectInfo {
    pub(crate) at: FlowPos,
    pub(crate) name: String,
    #[allow(dead_code)]
    pub(crate) size: EmuSize,
}


#[derive(Clone, Debug)]
pub(crate) struct SelectionObjectInfo {
    pub(crate) at: FlowPos,
    pub(crate) name: String,
    pub(crate) icon: &'static str,
    pub(crate) anchor: Option<ibis_doc_model::FloatingAnchor>,
}

/// The `relativeHeight`s of a stack put in a new order (back to front), `old` each shape's height and `picked` whether it moved (the selected ones): the others keep theirs and the
/// moved ones take heights between their new neighbours, so only they change, as Word changes only the shape it restacks; when there is no room between two heights, the whole stack
/// is numbered again from its lowest height.
pub(crate) fn restacked_heights(old: &[u32], picked: &[bool]) -> Vec<u32> {
    let mut out: Vec<u32> = old.to_vec();
    let mut i = 0;
    let mut fits = true;
    while i < old.len() {
        if !picked[i] {
            i += 1;
            continue;
        }
        let start = i;
        while i < old.len() && picked[i] {
            i += 1;
        }
        let k = (i - start) as u64;
        let lo = (start > 0).then(|| old[start - 1] as u64);
        let hi = (i < old.len()).then(|| old[i] as u64);
        let first = match (lo, hi) {
            (None, None) => old[start] as u64,
            (Some(lo), None) => lo + 1,
            (None, Some(hi)) if hi >= k => hi - k,
            (Some(lo), Some(hi)) if hi > lo + k => lo + 1,
            _ => {
                fits = false;
                break;
            }
        };
        if first + k > u32::MAX as u64 {
            fits = false;
            break;
        }
        for (n, j) in (start..i).enumerate() {
            out[j] = (first + n as u64) as u32;
        }
    }
    if fits {
        return out;
    }
    let base = old.iter().copied().min().unwrap_or(0);
    (0..old.len()).map(|n| base.saturating_add(n as u32)).collect()
}

#[cfg(test)]
mod restack_tests {
    use super::restacked_heights;

    #[test]
    fn only_the_moved_shapes_change() {
        // Front: A (2) over B (5) and C (5).
        assert_eq!(restacked_heights(&[5, 5, 2], &[false, false, true]), vec![5, 5, 6]);
        // Back: C (9) under A (3) and B (4).
        assert_eq!(restacked_heights(&[9, 3, 4], &[true, false, false]), vec![2, 3, 4]);
        // Forward: A (1) between B (3) and C (8).
        assert_eq!(restacked_heights(&[3, 1, 8], &[false, true, false]), vec![3, 4, 8]);
        // No room between 3 and 4: the stack is numbered again.
        assert_eq!(restacked_heights(&[3, 1, 4], &[false, true, false]), vec![1, 2, 3]);
        // Back with 0 below: numbered again.
        assert_eq!(restacked_heights(&[7, 0, 1], &[true, false, false]), vec![0, 1, 2]);
    }
}
