// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Opt-in measurement of actual rendered command buttons, never a direct handler shortcut.
use super::Scenario;
use gpui_kit::component::button::Button;
use gpui_kit::*;
use std::cell::Cell;
use std::collections::BTreeMap;
thread_local! {
    static ENABLED:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};
    static COLLECT_INPUTS:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};
    static INPUTS:std::cell::RefCell<Vec<WeakEntity<gpui_kit::component::input::InputState>>>=const{std::cell::RefCell::new(Vec::new())};
    static SAVE_AS:std::cell::Cell<Option<u32>>=const{std::cell::Cell::new(None)};
    static ANSWER_PATH:std::cell::RefCell<Option<std::path::PathBuf>>=const{std::cell::RefCell::new(None)};
    static FOCUS:std::cell::RefCell<BTreeMap<String,FocusHandle>>=const{std::cell::RefCell::new(BTreeMap::new())};
    static BOUNDS:std::cell::RefCell<BTreeMap<String,Bounds<Pixels>>>=const{std::cell::RefCell::new(BTreeMap::new())};
    /// The last `click`: the id asked for, the point pressed, and the ids whose last drawn bounds held that point (`last_click`).
    static LAST_CLICK:std::cell::RefCell<Option<(String,(f32,f32),Vec<String>)>>=const{std::cell::RefCell::new(None)};
    /// Whether a probed button was hovered when it was last drawn (the window's own answer: `Hitbox::is_hovered`).
    static HOVERED:std::cell::RefCell<BTreeMap<String,bool>>=const{std::cell::RefCell::new(BTreeMap::new())};
    /// The radios and check boxes drawn: key -> (on, disabled), as of the last frame (K0134: every converted control is pressed by one scenario and must change).
    static TOGGLES:std::cell::RefCell<BTreeMap<String,(bool,bool,bool)>>=const{std::cell::RefCell::new(BTreeMap::new())};
    /// What each drawn part is, by the call that recorded it: `button` (`observe`), `control` (`observe_control`), `bounds` (`record_bounds`, `probe_child`: a place, a pane, a handle).
    static PART_KINDS:std::cell::RefCell<BTreeMap<String,&'static str>>=const{std::cell::RefCell::new(BTreeMap::new())};
    /// Disabled controls drawn in the last frame (K0228 T28/T29).
    static DISABLED_IDS:std::cell::RefCell<std::collections::BTreeSet<String>>=const{std::cell::RefCell::new(std::collections::BTreeSet::new())};
    /// Checked menu items drawn in the last frame (K0269 T05).
    static CHECKED_IDS:std::cell::RefCell<std::collections::BTreeSet<String>>=const{std::cell::RefCell::new(std::collections::BTreeSet::new())};
    static DISABLED_INPUTS:std::cell::RefCell<Vec<WeakEntity<gpui_kit::component::input::InputState>>>=const{std::cell::RefCell::new(Vec::new())};
    /// Rendered labels of action-bar buttons in the last frame (K0229 P01/P04).
    static LABELS:std::cell::RefCell<BTreeMap<String,String>>=const{std::cell::RefCell::new(BTreeMap::new())};
}
/// What kind of part `id` is, as the call that recorded its bounds says: `button`, `control`, `bounds`, or `toggle` (a radio or check box). `None`: not drawn in the last frame.
pub fn kind_of(id:&str)->Option<&'static str>{
    if TOGGLES.with(|m|m.borrow().contains_key(id)){return Some("toggle");}
    PART_KINDS.with(|m|m.borrow().get(id).copied())
}
/// A radio button or a check box was drawn (`chrome::radio_button`, `chrome::checkbox_button`).
pub fn record_toggle(id:&ElementId,on:bool,disabled:bool,radio:bool){
    if !ENABLED.with(|x|x.get()){return;}
    let key=match id{ElementId::Name(n)=>n.to_string(),other=>format!("{other:?}")};
    TOGGLES.with(|m|{m.borrow_mut().insert(key,(on,disabled,radio));});
}
/// The radios and check boxes drawn in the last frame: (key, on, disabled, radio).
pub fn toggles()->Vec<(String,bool,bool,bool)>{
    TOGGLES.with(|m|m.borrow().iter().map(|(k,v)|(k.clone(),v.0,v.1,v.2)).collect())
}
pub fn toggle_of(id:&str)->Option<(bool,bool,bool)>{TOGGLES.with(|m|m.borrow().get(id).copied())}
pub struct Probe { previous: bool, previous_dry: bool }
impl Probe {
    pub fn new() -> Self {
        let previous=ENABLED.with(|x| x.replace(true));
        // A probe starts with its presses run (not a dry run): the dry run of an earlier probe must not reach this one (it did: `toolbar_overflow_every_button_works` set it and the
        // menu grid scenarios after it pressed Enter and inserted nothing).
        let previous_dry=DRY.with(|d|d.replace(false));
        clear();
        DISPATCHED.with(|d|d.set(0));
        Self { previous, previous_dry }
    }
}
impl Drop for Probe {
    fn drop(&mut self) {
        trace_only(false);
        ENABLED.with(|x| x.set(self.previous));
        DRY.with(|d|d.set(self.previous_dry));
        clear();
    }
}
thread_local! {
    static DISPATCHED:std::cell::Cell<usize>=const{std::cell::Cell::new(0)};
    static DRY:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};
}
/// A press reached `chrome::dispatch`: counted. `true`: the command is not to be run (a dry run).
pub(crate) fn dispatched()->bool{
    if !ENABLED.with(|x|x.get()){return false;}
    DISPATCHED.with(|d|d.set(d.get()+1));
    DRY.with(Cell::get)
}
thread_local! {
    static TRACE:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};
    static TRACED:std::cell::RefCell<Vec<String>>=const{std::cell::RefCell::new(Vec::new())};
}
/// K0283: presses are traced instead of run. A handler made by `chrome::traced` (`MenuItem::on`, `Menus::connect` and the formats' `handler`)
/// says what it is (the id it was registered under and its closure's type: the crate, the module and the function that made it) and does nothing;
/// what a press reached is read with [`take_traced`]. A handler made otherwise runs as it is and says nothing.
pub fn trace_only(on:bool){TRACE.with(|t|t.set(on));TRACED.with(|t|t.borrow_mut().clear());}
/// Whether a traced handler is to say what it is and not run.
pub fn tracing()->bool{ENABLED.with(|x|x.get())&&TRACE.with(Cell::get)}
/// A traced handler was reached.
pub fn trace(origin:&str){TRACED.with(|t|t.borrow_mut().push(origin.to_string()));}
/// How many traced handlers have been reached since the last `take_traced`.
pub fn traced_len()->usize{TRACED.with(|t|t.borrow().len())}
/// The handlers reached since the last call, in order.
pub fn take_traced()->Vec<String>{TRACED.with(|t|std::mem::take(&mut *t.borrow_mut()))}
/// How many presses have reached `chrome::dispatch` since the probe began.
pub fn dispatch_count()->usize{DISPATCHED.with(Cell::get)}
/// Presses are counted and their commands left undone (so a scenario can press every button, even those that open the system's dialogs).
pub fn dry_run(on:bool){DRY.with(|d|d.set(on));}
pub fn clear() {
    FOCUS.with(|m| m.borrow_mut().clear());
    BOUNDS.with(|m| m.borrow_mut().clear());
    TOGGLES.with(|m| m.borrow_mut().clear());
    PART_KINDS.with(|m| m.borrow_mut().clear());
    DISABLED_IDS.with(|m| m.borrow_mut().clear());
    DISABLED_INPUTS.with(|m| m.borrow_mut().clear());
    LABELS.with(|m| m.borrow_mut().clear());
    CHECKED_IDS.with(|s| s.borrow_mut().clear());
}
pub fn record_label(id: &ElementId, label: &str) {
    if !ENABLED.with(|x| x.get()) { return; }
    let key = match id { ElementId::Name(n) => n.to_string(), other => format!("{other:?}") };
    LABELS.with(|m| { m.borrow_mut().insert(key, label.to_string()); });
}
pub fn labels() -> Vec<(String, String)> {
    LABELS.with(|m| m.borrow().iter().map(|(k, v)| (k.clone(), v.clone())).collect())
}
pub fn record_disabled(id: &ElementId) {
    if !ENABLED.with(|x| x.get()) { return; }
    let key = match id { ElementId::Name(n) => n.to_string(), other => format!("{other:?}") };
    DISABLED_IDS.with(|s| { s.borrow_mut().insert(key); });
}
pub fn disabled_ids() -> Vec<String> {
    DISABLED_IDS.with(|s| s.borrow().iter().cloned().collect())
}
pub fn record_checked(id: &ElementId) {
    if !ENABLED.with(|x| x.get()) { return; }
    let key = match id { ElementId::Name(n) => n.to_string(), other => format!("{other:?}") };
    CHECKED_IDS.with(|s| { s.borrow_mut().insert(key); });
}
pub fn checked_ids() -> Vec<String> {
    CHECKED_IDS.with(|s| s.borrow().iter().cloned().collect())
}
pub(crate) fn record_disabled_input(input: &Entity<gpui_kit::component::input::InputState>) {
    if !ENABLED.with(|x| x.get()) { return; }
    DISABLED_INPUTS.with(|v| {
        let mut v = v.borrow_mut();
        if !v.iter().any(|i| i.entity_id() == input.entity_id()) {
            v.push(input.downgrade());
        }
    });
}
pub fn disabled_inputs() -> Vec<Entity<gpui_kit::component::input::InputState>> {
    DISABLED_INPUTS.with(|v| v.borrow().iter().filter_map(|i| i.upgrade()).collect())
}
/// The last `click`, for a test's failure message: `"<id> pressed at (x, y), the probes there: [...]"` (the ids whose drawn bounds held the point when it
/// was pressed: another control or a part over it shows what took the press).
pub fn last_click() -> String {
    LAST_CLICK.with(|c| match c.borrow().as_ref() {
        Some((id, (x, y), there)) => format!("{id} pressed at ({x:.1}, {y:.1}), the probes there: {there:?}"),
        None => "no click".to_string(),
    })
}

pub fn bounds(id: &str) -> Option<Bounds<Pixels>> {
    BOUNDS.with(|m| m.borrow().get(id).copied())
}
/// Measurement for canvas-based controls which do not contain a Div.
pub fn record_bounds(id: &str, bounds: Bounds<Pixels>) {
    if ENABLED.with(|enabled| enabled.get()) {
        BOUNDS.with(|all| { all.borrow_mut().insert(id.to_owned(), bounds); });
        PART_KINDS.with(|all| { all.borrow_mut().entry(id.to_owned()).or_insert("bounds"); });
    }
}
/// Whether the probed button `id` was hovered in the last frame it was drawn in.
pub fn hovered(id: &str) -> Option<bool> {
    HOVERED.with(|m| m.borrow().get(id).copied())
}
pub fn all() -> Vec<String> {
    BOUNDS.with(|m| m.borrow().keys().cloned().collect())
}
pub fn observe(button: Button, id: ElementId) -> Button {
    if !ENABLED.with(|x| x.get()) {
        return button;
    }
    let key = match id {
        ElementId::Name(n) => n.to_string(),
        other => format!("{other:?}"),
    };
    button.relative().child(
        canvas(
            |b, window, _| window.insert_hitbox(b, HitboxBehavior::Normal),
            move |b, hitbox, window, _| {
                BOUNDS.with(|m| {
                    m.borrow_mut().insert(key.clone(), b);
                });
                PART_KINDS.with(|m| {
                    m.borrow_mut().insert(key.clone(), "button");
                });
                HOVERED.with(|m| {
                    m.borrow_mut().insert(key.clone(), hitbox.is_hovered(window));
                });
            },
        )
        .absolute()
        .inset_0(),
    )
}
pub fn observe_control(control:Stateful<Div>,id:ElementId)->Stateful<Div>{
 if !ENABLED.with(|x|x.get()){return control;}
 let key=match id{ElementId::Name(n)=>n.to_string(),other=>format!("{other:?}")};
 control.relative().child(canvas(|b,window,_|window.insert_hitbox(b,HitboxBehavior::Normal),move|b,hitbox,window,_|{BOUNDS.with(|m|{m.borrow_mut().insert(key.clone(),b);});PART_KINDS.with(|m|{m.borrow_mut().insert(key.clone(),"control");});HOVERED.with(|m|{m.borrow_mut().insert(key.clone(),hitbox.is_hovered(window));});}).absolute().inset_0())
}
/// A child that records the bounds of its (relative) parent under `id` (K0133: rows and parts that are not buttons).
pub fn probe_child(id: &'static str) -> impl IntoElement {
    canvas(|_, _, _| (), move |b, _, _, _| record_bounds(id, b)).absolute().inset_0()
}
pub fn click(s: &mut Scenario, id: &str) {
    // Where the button was when the dialog was last scrolled to bring it up: a button that does not move with the scroll is the footer's own (an action bar's), which is pressed where it is.
    let mut scrolled_at: Option<f32> = None;
    for _ in 0..8 {
        let b = bounds(id).unwrap_or_else(|| panic!("button {id} not rendered: {:?}", all()));
        let dialog = s.with(|e, _| e.dialog.bounds);
        // A button outside the dialog (a confirmation box over it) is not scrolled with the dialog.
        let dialog = dialog.filter(|d| b.origin.x < d.origin.x + d.size.width && b.origin.x + b.size.width > d.origin.x);
        // An item of a dropdown's list (`searchable-item-…`) lies over the dialog in a popup of its own: the dialog's scrolling does not move it, and it is
        // in reach where it is drawn (a dropdown opened low in a dialog lists its items below the dialog's bottom edge).
        let dialog = dialog.filter(|_| !id.contains("searchable-item-") && !id.starts_with("panel-close"));
        if let Some(d) = dialog {
            // The dialog's footer (its action bar: 閉じる and the like) is over the bottom of its body: a control under it is not reached by a click.
            let footer = s.with(|e, _| e.dialog.footer_height);
            if b.origin.y + b.size.height > d.origin.y + d.size.height - footer - px(5.) && scrolled_at != Some(f32::from(b.origin.y)) {
                scrolled_at = Some(f32::from(b.origin.y));
                s.wheel(
                    (
                        f32::from(d.origin.x + d.size.width - px(18.)),
                        f32::from(d.origin.y + px(70.)),
                    ),
                    -180.,
                );
                s.settle(); // Paint the scrolled dialog, so the next bounds are where the button is now.
                continue;
            }
            if b.origin.y < d.origin.y + px(44.) {
                s.wheel(
                    (
                        f32::from(d.origin.x + d.size.width - px(18.)),
                        f32::from(d.origin.y + px(70.)),
                    ),
                    180.,
                );
                s.settle();
                continue;
            }
        }
        // A right pane (no dialog over it) that scrolls: the control is brought into the workspace the same way.
        // (The keyboard toolbar's buttons `kbd-…` are at the window's bottom over the pane, not in it: a wheel there is a mouse, which ends the touch mode and takes the toolbar away.) (The pane's own close button is in its header, which does not scroll: a workspace that starts below the header, the document screen's, would take it for scrolled out.)
        if dialog.is_none() && !id.contains("searchable-item-") && !id.starts_with("panel-close") && !id.starts_with("kbd-") {
            let (open, workspace) = s.with(|e, _| (e.sidebar_open && !e.dialog.active, e.workspace_bounds));
            if let (true, Some(w)) = (open, workspace) {
                let x = f32::from(b.origin.x + b.size.width / 2.);
                // Only a control of the pane that scrolls is brought in by scrolling it: one of the title row, above the workspace by design, is not (the AI's button there was scrolled for ever: "could not be brought
                // into view", 2026-12-01). A control is the pane's when the place it has with the scroll taken off is inside the pane's own length (the title row's is above it).
                let (in_pane, pane_top) = s.with(|e, _| {
                    let (pane, offset, max) = (e.sidebar_scroll.bounds(), e.sidebar_scroll.offset(), e.sidebar_scroll.max_offset());
                    let layout_y = f32::from(b.origin.y) - f32::from(offset.y);
                    let (top, bottom) = (f32::from(pane.top()), f32::from(pane.bottom()) + f32::from(max.y));
                    // The pane's scroll starts under its header strip (the tabs the panel pins, K0139): a control scrolled up under the strip is covered by it, so it is brought down to the scroll's own top, not the workspace's.
                    (b.origin.x >= pane.origin.x - px(2.) && b.origin.x + b.size.width <= pane.right() + px(2.) && layout_y >= top - 1.0 && layout_y <= bottom + 1.0, pane.top())
                });
                if in_pane && b.origin.x > w.origin.x + w.size.width / 2. {
                    if b.origin.y + b.size.height > w.origin.y + w.size.height - px(5.) {
                        s.wheel((x, f32::from(w.origin.y + px(120.))), -180.);
                        s.settle();
                        continue;
                    }
                    if b.origin.y < w.origin.y.max(pane_top) {
                        s.wheel((x, f32::from(w.origin.y + px(120.))), 180.);
                        s.settle();
                        continue;
                    }
                }
            }
        }
        let point = (f32::from(b.origin.x + b.size.width / 2.), f32::from(b.origin.y + b.size.height / 2.));
        let there = BOUNDS.with(|m| {
            m.borrow().iter().filter(|(_, r)| r.contains(&gpui_kit::point(px(point.0), px(point.1)))).map(|(k, _)| k.clone()).collect()
        });
        LAST_CLICK.with(|c| *c.borrow_mut() = Some((id.to_string(), point, there)));
        s.click(point);
        return;
    }
    let (b, d, footer) = (bounds(id), s.with(|e, _| e.dialog.bounds), s.with(|e, _| e.dialog.footer_height));
    panic!("button {id} could not be brought into view: its bounds {b:?}, the dialog {d:?}, the dialog's footer {footer:?}");
}

pub fn input_scope(on: bool) {
    if ENABLED.with(|e| e.get()) {
        COLLECT_INPUTS.with(|v| v.set(on));
        if on {
            INPUTS.with(|v| v.borrow_mut().clear());
            clear();
        }
    }
}
pub(crate) fn record_input(input: &Entity<gpui_kit::component::input::InputState>) {
    if ENABLED.with(|v| v.get()) && COLLECT_INPUTS.with(|v| v.get()) {
        INPUTS.with(|v| {
            let mut v = v.borrow_mut();
            if !v.iter().any(|i| i.entity_id() == input.entity_id()) {
                v.push(input.downgrade());
            }
        });
    }
}
pub fn inputs(_cx: &App) -> Vec<Entity<gpui_kit::component::input::InputState>> {
    INPUTS.with(|v| v.borrow().iter().filter_map(|input| input.upgrade()).collect())
}

/// Start (`true`) or stop (`false`) catching 名前を付けて保存: while catching, the dialog is not opened and the asks are counted.
pub fn catch_save_as(on: bool) {
    SAVE_AS.with(|c| c.set(on.then_some(0)));
}
/// Called where the save-as dialog would open: true (and counted) while catching, so the dialog is left out of a scenario.
pub(crate) fn save_as_caught() -> bool {
    SAVE_AS.with(|c| match c.get() {
        Some(n) => {
            c.set(Some(n + 1));
            true
        }
        None => false,
    })
}
/// Answer every dialog that asks where to write a file (`save::prompt_new_path`) with `path` (`None`: the dialog opens again), so that a scenario can save, copy and export to a place of its own.
pub fn answer_paths_with(path: Option<std::path::PathBuf>) {
    ANSWER_PATH.with(|c| *c.borrow_mut() = path);
}
thread_local! {
    static SUGGESTED_NAME: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}
/// The name the last 名前を付けて保存 suggested (K0284: a Marp deck's edits kept as `<stem>.pptx`).
pub fn suggested_name() -> Option<String> {
    SUGGESTED_NAME.with(|c| c.borrow().clone())
}
pub(crate) fn note_suggested_name(name: &str) {
    SUGGESTED_NAME.with(|c| *c.borrow_mut() = Some(name.to_string()));
}
/// The path a scenario answers the file dialogs with.
pub(crate) fn answered_path() -> Option<std::path::PathBuf> {
    ANSWER_PATH.with(|c| c.borrow().clone())
}
/// How many times save-as was asked while catching.
pub fn save_as_asks() -> u32 {
    SAVE_AS.with(|c| c.get().unwrap_or(0))
}

/// The focus handle of a control the production code registers (the segment buttons), so a scenario can put the keyboard focus there.
pub fn record_focus(id: &str, handle: FocusHandle) {
    if ENABLED.with(|enabled| enabled.get()) {
        FOCUS.with(|all| { all.borrow_mut().insert(id.to_owned(), handle); });
    }
}
/// Put the keyboard focus on the registered control `id` (what a Tab arriving there does).
pub fn focus(s: &mut Scenario, id: &str) {
    let handle = FOCUS.with(|m| m.borrow().get(id).cloned()).unwrap_or_else(|| panic!("no focus handle {id}"));
    s.update(|_, window, cx| handle.focus(window, cx));
    s.settle();
}
/// The registered control that has the keyboard focus now.
pub fn focused(s: &mut Scenario) -> Option<String> {
    let all: Vec<(String, FocusHandle)> = FOCUS.with(|m| m.borrow().iter().map(|(k, v)| (k.clone(), v.clone())).collect());
    s.update(|_, window, _| all.into_iter().find(|(_, h)| h.is_focused(window)).map(|(k, _)| k))
}
