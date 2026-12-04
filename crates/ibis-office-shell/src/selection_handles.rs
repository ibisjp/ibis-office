// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Shared selection frame/handle appearance for all document formats.
use gpui_kit::*;
use ibis_doc_model::ResizeHandle;
pub const OUTLINE_WIDTH: f32 = 1.;
pub(crate) const HANDLE_SIZE: f32 = 6.;
pub(crate) const ROTATION_SIZE: f32 = (HANDLE_SIZE + 2.) * 1.3;
#[derive(Clone, Copy, Default)]
pub struct Options {
    pub rotation: bool,
    pub angle: i32,
}
pub fn additive(m: Modifiers) -> bool {
    m.shift || m.control || m.platform
}
pub(crate) fn square(
    id: impl Into<ElementId>,
    at: Point<Pixels>,
    handle: ResizeHandle,
    blue: Hsla,
    fill: Hsla,
) -> Stateful<Div> {
    let id = id.into();
    let cursor = match handle {
        ResizeHandle::TopLeft | ResizeHandle::BottomRight => CursorStyle::ResizeUpLeftDownRight,
        ResizeHandle::TopRight | ResizeHandle::BottomLeft => CursorStyle::ResizeUpRightDownLeft,
        ResizeHandle::Top | ResizeHandle::Bottom => CursorStyle::ResizeUpDown,
        _ => CursorStyle::ResizeLeftRight,
    };
    let control = div()
        .id(id.clone())
        .absolute()
        .left(at.x - px(HANDLE_SIZE / 2.))
        .top(at.y - px(HANDLE_SIZE / 2.))
        .size(px(HANDLE_SIZE))
        .border(px(OUTLINE_WIDTH))
        .border_color(blue)
        .bg(fill)
        .cursor(cursor);
    measured(control, id)
}
/// The blue of a shape's frame and handle edges, the same on the three screens (GitHub K0132).
pub const FRAME_BLUE: u32 = 0x1a73e8;
/// The fill of the eight handles of a shape whose text is being edited (K0132: light blue = editing the text).
pub const EDIT_FILL: u32 = 0x80d4ff;

/// The frame's colour and the handles' fill of a shape by its state: light blue handles while its text is edited, white ones while it is only selected (K0132). Every screen draws its shape handles
/// through `shape_handles` and its frame with `frame_blue`, so that no screen decides the colours itself; the fill does not follow the theme (white stays white in the dark).
pub fn frame_blue() -> Hsla {
    rgb(FRAME_BLUE).into()
}

pub fn handle_fill(editing: bool) -> Hsla {
    if editing { rgb(EDIT_FILL).into() } else { gpui_kit::white() }
}

/// The eight handles (and the rotation handle with `options`) of a shape: light blue while `editing` its text, white while selected.
pub fn shape_handles(
    id: SharedString,
    points: impl IntoIterator<Item = (ResizeHandle, Point<Pixels>)>,
    rotation: Option<Point<Pixels>>,
    options: Options,
    editing: bool,
) -> Vec<(Option<ResizeHandle>, Stateful<Div>)> {
    group(id, points, rotation, options, frame_blue(), handle_fill(editing))
}

pub fn group(
    id: SharedString,
    points: impl IntoIterator<Item = (ResizeHandle, Point<Pixels>)>,
    rotation: Option<Point<Pixels>>,
    options: Options,
    blue: Hsla,
    fill: Hsla,
) -> Vec<(Option<ResizeHandle>, Stateful<Div>)> {
    let points = points.into_iter().collect::<Vec<_>>();
    let top = points
        .iter()
        .find(|(h, _)| *h == ResizeHandle::Top)
        .map(|(_, p)| *p);
    let mut out = points
        .into_iter()
        .map(|(handle, p)| {
            (
                Some(handle),
                rotated_square(
                    (id.clone(), handle as usize),
                    p,
                    handle,
                    blue,
                    fill,
                    options.angle,
                ),
            )
        })
        .collect::<Vec<_>>();
    if options.rotation
        && let Some(p) = rotation
    {
        if let Some(top) = top {
            out.insert(
                0,
                (
                    None,
                    div().id((id.clone(), 9_usize)).absolute().inset_0().child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, w, _| {
                                let mut path = PathBuilder::stroke(px(OUTLINE_WIDTH));
                                path.move_to(bounds.origin + top);
                                path.line_to(bounds.origin + p);
                                if let Ok(path) = path.build() {
                                    w.paint_path(path, blue);
                                }
                            },
                        )
                        .absolute()
                        .inset_0(),
                    ),
                ),
            );
        }
        out.push((
            None,
            div()
                .id((id, 8_usize))
                .absolute()
                .left(p.x - px(ROTATION_SIZE / 2.))
                .top(p.y - px(ROTATION_SIZE / 2.))
                .size(px(ROTATION_SIZE))
                .rounded_full()
                .bg(gpui_kit::white())
                .border(px(OUTLINE_WIDTH))
                .border_color(blue)
                .cursor(CursorStyle::OpenHand),
        ));
    }
    out
}

/// The frame of a shape: a solid line while it is only selected (white handles), a dashed one while its text is edited (light blue handles), the same on the three screens (K0132: the user's answer).
pub fn outline(bounds: Bounds<Pixels>, blue: Hsla, editing: bool) -> Div {
    let frame = div().absolute().left(bounds.origin.x).top(bounds.origin.y).w(bounds.size.width).h(bounds.size.height).border(px(OUTLINE_WIDTH)).border_color(blue);
    if editing { frame.border_dashed() } else { frame }
}

/// The length of a dash and of the gap after it of the dashed frame, in pixels.
pub const DASH: f32 = 4.;
pub const DASH_GAP: f32 = 3.;

/// Stroke the closed polygon `corners` (in the window's pixels): solid, or dashed (`DASH` on, `DASH_GAP` off along each side).
pub fn stroke_polygon(window: &mut Window, corners: &[Point<Pixels>], blue: Hsla, dashed: bool) {
    let n = corners.len();
    for i in 0..n {
        let (a, b) = (corners[i], corners[(i + 1) % n]);
        let (dx, dy) = (f32::from(b.x - a.x), f32::from(b.y - a.y));
        let len = (dx * dx + dy * dy).sqrt();
        if len <= 0.0 {
            continue;
        }
        let (ux, uy) = (dx / len, dy / len);
        let mut at = 0.0;
        while at < len {
            let end = if dashed { (at + DASH).min(len) } else { len };
            let mut path = PathBuilder::stroke(px(OUTLINE_WIDTH));
            path.move_to(point(a.x + px(ux * at), a.y + px(uy * at)));
            path.line_to(point(a.x + px(ux * end), a.y + px(uy * end)));
            if let Ok(path) = path.build() {
                window.paint_path(path, blue);
            }
            at = if dashed { end + DASH_GAP } else { len };
        }
    }
}

/// The frame of a turned shape: its four corners (in the parent's pixels), closed; dashed while its text is edited.
pub fn outline_polygon(corners: [Point<Pixels>; 4], blue: Hsla, editing: bool) -> Div {
    div().absolute().inset_0().child(
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let pts: Vec<Point<Pixels>> = corners.iter().map(|c| bounds.origin + *c).collect();
                stroke_polygon(window, &pts, blue, editing);
            },
        )
        .absolute()
        .inset_0(),
    )
}

/// Cursor axes repeat every 180 degrees; quantize to the nearest 45-degree axis.
pub fn rotated_cursor(handle: ResizeHandle, angle: i32) -> CursorStyle {
    let base = match handle {
        ResizeHandle::Left | ResizeHandle::Right => 0.,
        ResizeHandle::Top | ResizeHandle::Bottom => 90.,
        ResizeHandle::TopLeft | ResizeHandle::BottomRight => 45.,
        _ => 135.,
    };
    match ((base + angle as f64 / 60000.) / 45.).round() as i32 % 4 {
        0 => CursorStyle::ResizeLeftRight,
        1 | -3 => CursorStyle::ResizeUpLeftDownRight,
        2 | -2 => CursorStyle::ResizeUpDown,
        _ => CursorStyle::ResizeUpRightDownLeft,
    }
}

fn rotated_square(
    id: impl Into<ElementId>,
    at: Point<Pixels>,
    handle: ResizeHandle,
    blue: Hsla,
    fill: Hsla,
    angle: i32,
) -> Stateful<Div> {
    let id = id.into();
    if angle.rem_euclid(21600000) == 0 {
        return square(id, at, handle, blue, fill);
    }
    let radians = (angle as f32 / 60000.).to_radians();
    let (sin, cos) = radians.sin_cos();
    let extent = HANDLE_SIZE * (sin.abs() + cos.abs());
    let control = div()
        .id(id.clone())
        .absolute()
        .left(at.x - px(extent / 2.))
        .top(at.y - px(extent / 2.))
        .size(px(extent))
        .cursor(rotated_cursor(handle, angle))
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, w, _| {
                    let center = bounds.center();
                    let half = HANDLE_SIZE / 2.;
                    let points = [(-half, -half), (half, -half), (half, half), (-half, half)]
                        .map(|(x, y)| center + point(px(x * cos - y * sin), px(x * sin + y * cos)));
                    let mut surface = PathBuilder::fill();
                    surface.move_to(points[0]);
                    for p in &points[1..] {
                        surface.line_to(*p);
                    }
                    surface.close();
                    if let Ok(p) = surface.build() {
                        w.paint_path(p, fill);
                    }
                    let mut stroke = PathBuilder::stroke(px(OUTLINE_WIDTH));
                    stroke.move_to(points[0]);
                    for p in &points[1..] {
                        stroke.line_to(*p);
                    }
                    stroke.close();
                    if let Ok(p) = stroke.build() {
                        w.paint_path(p, blue);
                    }
                },
            )
            .absolute()
            .inset_0(),
        );
    measured(control, id)
}

fn measured(control: Stateful<Div>, id: ElementId) -> Stateful<Div> {
    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
    let control = crate::scenario::button_probe::observe_control(control, id).absolute();
    #[cfg(not(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm"))))]
    let _ = id;
    control
}

/// How far from a selected shape's frame, in pixels, a press still takes the frame (the hand cursor shows there too).
pub const BORDER_SLOP_PX: f32 = 3.;
/// A frame hit, tested in the shape's unrotated coordinates.
pub fn on_border(frame:(f32,f32,f32,f32),angle:i32,p:(f32,f32),slop:f32)->bool {
    let (x,y,w,h)=frame;let (s,c)=(-(angle as f32/60000.).to_radians()).sin_cos();let (cx,cy)=(x+w/2.,y+h/2.);let (dx,dy)=(p.0-cx,p.1-cy);let (px,py)=(dx*c-dy*s+cx,dx*s+dy*c+cy);
    px>=x-slop&&px<=x+w+slop&&py>=y-slop&&py<=y+h+slop&&!(px>x+slop&&px<x+w-slop&&py>y+slop&&py<y+h-slop)
}
/// Transparent frame-only interaction, leaving text and resize handles reachable.
pub fn border_region(id:impl Into<ElementId>,frame:Bounds<Pixels>,angle:i32,down:impl Fn(&MouseDownEvent,&mut Window,&mut App)+'static)->Stateful<Div>{
    border_region_with_menu(id,frame,angle,down,None::<fn(&MouseDownEvent,&mut Window,&mut App)>)
}
/// `border_region` whose band also takes a right press (`right`, the shape's context menu), on the same test as the hand cursor (K0015).
pub fn border_region_with_menu(id:impl Into<ElementId>,frame:Bounds<Pixels>,angle:i32,down:impl Fn(&MouseDownEvent,&mut Window,&mut App)+'static,right:Option<impl Fn(&MouseDownEvent,&mut Window,&mut App)+'static>)->Stateful<Div>{
    let right=right.map(|r|std::rc::Rc::new(r) as std::rc::Rc<dyn Fn(&MouseDownEvent,&mut Window,&mut App)>);
    let f=(f32::from(frame.left()),f32::from(frame.top()),f32::from(frame.size.width),f32::from(frame.size.height));
    let (s,c)=(angle as f32/60000.).to_radians().sin_cos();let (cx,cy)=(f.0+f.2/2.,f.1+f.3/2.);
    let rotate=|x:f32,y:f32|{let (dx,dy)=(x-cx,y-cy);point(px(cx+dx*c-dy*s),px(cy+dx*s+dy*c))};
    let points=ResizeHandle::ALL.map(|h|{let(a,b)=h.anchor();rotate(f.0+f.2*a as f32/2.,f.1+f.3*b as f32/2.)});
    let min_x=points.iter().map(|p|f32::from(p.x)).fold(f32::INFINITY,f32::min)-4.;let min_y=points.iter().map(|p|f32::from(p.y)).fold(f32::INFINITY,f32::min)-4.;
    let max_x=points.iter().map(|p|f32::from(p.x)).fold(f32::NEG_INFINITY,f32::max)+4.;let max_y=points.iter().map(|p|f32::from(p.y)).fold(f32::NEG_INFINITY,f32::max)+4.;
    let down=std::rc::Rc::new(down);
    div().id(id).absolute().left(px(min_x)).top(px(min_y)).w(px(max_x-min_x)).h(px(max_y-min_y)).child(canvas(|b,w,_|w.insert_hitbox(b,HitboxBehavior::Normal),move|bounds,hit,w,_|{
        let delta=bounds.origin-point(px(min_x),px(min_y));
        let test=std::rc::Rc::new(move|p:Point<Pixels>|{let p=p-delta;on_border(f,angle,(f32::from(p.x),f32::from(p.y)),BORDER_SLOP_PX)&&!points.iter().any(|h|(p.x-h.x).abs()<=px(5.)&&(p.y-h.y).abs()<=px(5.))});
        // The cursor is requested only at paint time, from the same test the press uses. A window-level request made from a
        // mouse move would stay until the next paint, leaving a hand where a press does nothing; so a move that changes the
        // answer repaints instead.
        let painted=std::rc::Rc::new(std::cell::Cell::new(test(w.mouse_position())));
        if painted.get(){w.set_cursor_style(CursorStyle::OpenHand,&hit);}
        let hover_hit=hit.clone();
        let (move_test,move_painted)=(test.clone(),painted.clone());
        w.on_mouse_event(move|ev:&MouseMoveEvent,phase,w,_|{if phase==DispatchPhase::Bubble&&hover_hit.is_hovered(w){let now=move_test(ev.position);if now!=move_painted.get(){move_painted.set(now);w.refresh();}}});
        let down=down.clone();
        w.on_mouse_event(move|ev:&MouseDownEvent,phase,w,cx|{if phase==DispatchPhase::Capture&&hit.is_hovered(w)&&test(ev.position){match ev.button{MouseButton::Left=>{down(ev,w,cx);cx.stop_propagation();}MouseButton::Right=>if let Some(right)=&right{right(ev,w,cx);cx.stop_propagation();},_=>{}}}});
    }).absolute().inset_0())
}
