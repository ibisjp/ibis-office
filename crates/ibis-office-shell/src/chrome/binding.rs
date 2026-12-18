// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The place a field's value goes (K0148 item 17, `tasks/doc/test-design/mobile-touch-batch3.md`, `mobile-touch-batch3-item17-survey.md`): a field takes a [`Binding`], and does not know whether the
//! value is saved, is a dialog's draft or is the document's. There are three kinds of binding, and each screen's rows take its own kind only, so that a value changed in the wrong place is a compile error:
//!
//! * [`Saved`] — the settings window ([`SettingKey`], or [`SealedSettingKey`] for a value kept sealed, the AI's key): a change is **always saved, and applies at once**.
//! * [`Draft`] — an OK / Cancel dialog ([`DialogDraft`]): a change is the draft's; OK writes it once, Cancel (and Esc, the close button) drops it. A dialog that applies at once (the cell format pane with live
//!   update) is the same type in the mode [`DraftMode::Live`], not a second mechanism.
//! * [`Document`] — a sidebar pane: a change edits the document (one step of the history).
//!
//! What does not store a value but does something (the OS's default apps, the update check, a file chosen) is not a binding; each is in the rule test's list of exceptions with its reason.
//!
//! The functions that write (`SettingKey::store`, `SealedSettingKey::store`) are `pub(crate)`: only a [`Binding`] calls them, so a change cannot be made without going through one.
//!
//! # Doing it wrong does not compile
//!
//! A row of the settings window takes a `Binding<_, Saved>`: a closure, a raw key and a binding of another kind are refused.
//!
//! ```compile_fail,E0277
//! use ibis_office_shell::chrome::binding::settings_checkbox;
//! use ibis_office_shell::editor::BaseEditor;
//! fn page(cx: &gpui_kit::Context<BaseEditor>) {
//!     // A value and a function that stores it, given apart: refused (B3-17-14).
//!     let _ = settings_checkbox("id", "label".into(), || true, cx);
//! }
//! ```
//!
//! ```compile_fail,E0308
//! use ibis_office_shell::chrome::binding::{Binding, Saved};
//! // A key given as text, not as a `SettingKey` (B3-17-15).
//! let _ = Binding::<bool, Saved>::setting("xlsx.grid.limited");
//! ```
//!
//! ```compile_fail,E0308
//! use ibis_office_shell::chrome::binding::{Binding, DialogDraft, Draft, settings_checkbox};
//! use ibis_office_shell::editor::BaseEditor;
//! fn page(cx: &gpui_kit::Context<BaseEditor>, draft: &DialogDraft<bool>) {
//!     // A dialog's draft in the settings window (B3-17-16).
//!     let draft_binding: Binding<bool, Draft> = draft.binding();
//!     let _ = settings_checkbox("id", "label".into(), draft_binding, cx);
//! }
//! ```
//!
//! ```compile_fail,E0308
//! use ibis_office_shell::chrome::binding::{Binding, Saved, SettingKey, dialog_checkbox};
//! use ibis_office_shell::editor::BaseEditor;
//! static KEY: SettingKey<bool> = SettingKey::new("app.example", || false);
//! fn dialog(cx: &gpui_kit::Context<BaseEditor>) {
//!     // The settings' binding in an OK / Cancel dialog (B3-17-16).
//!     let saved: Binding<bool, Saved> = Binding::setting(&KEY);
//!     let _ = dialog_checkbox("id", "label".into(), saved, cx);
//! }
//! ```
//!
//! ```compile_fail,E0308
//! use ibis_office_shell::chrome::binding::{Binding, Saved, SettingKey, panel_checkbox};
//! use ibis_office_shell::editor::BaseEditor;
//! static KEY: SettingKey<bool> = SettingKey::new("app.example", || false);
//! fn pane(cx: &gpui_kit::Context<BaseEditor>) {
//!     // The settings' binding in a sidebar pane (B3-17-16).
//!     let saved: Binding<bool, Saved> = Binding::setting(&KEY);
//!     let _ = panel_checkbox("id", "label".into(), saved, cx);
//! }
//! ```
//!
//! ```compile_fail,E0308
//! use ibis_office_shell::chrome::binding::{Binding, Saved, SettingKey, settings_checkbox};
//! use ibis_office_shell::editor::BaseEditor;
//! static SIZE: SettingKey<f32> = SettingKey::new("app.example-size", || 1.0);
//! fn page(cx: &gpui_kit::Context<BaseEditor>) {
//!     // A number's binding in a check box (B3-17-17).
//!     let size: Binding<f32, Saved> = Binding::setting(&SIZE);
//!     let _ = settings_checkbox("id", "label".into(), size, cx);
//! }
//! ```
//!
//! ```compile_fail,E0624
//! use ibis_office_shell::chrome::binding::SettingKey;
//! static KEY: SettingKey<bool> = SettingKey::new("app.example", || false);
//! // Storing without a binding (B3-17-18): `store` is not callable outside the crate.
//! KEY.store(&true);
//! ```

use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::Rc;

use gpui_kit::*;

use crate::editor::BaseEditor;

/// What a binding is for. Sealed: only the kinds below exist.
mod sealed {
    pub trait Kind {}
}

/// The settings window's kind: always saved, applies at once.
pub struct Saved;
/// The OK / Cancel dialog's kind: a draft, written by OK.
pub struct Draft;
/// The sidebar pane's kind: the document's value.
pub struct Document;

impl sealed::Kind for Saved {}
impl sealed::Kind for Draft {}
impl sealed::Kind for Document {}

/// A value of the settings file: how it is read from and written as text.
pub trait SettingValue: Clone + 'static {
    /// The value the text means, `None` when it is not one.
    fn parse(text: &str) -> Option<Self>;
    /// The text the settings file keeps.
    fn to_text(&self) -> String;
}

impl SettingValue for bool {
    fn parse(text: &str) -> Option<Self> {
        match text {
            "1" | "true" => Some(true),
            "0" | "false" => Some(false),
            _ => None,
        }
    }
    fn to_text(&self) -> String {
        if *self { "1" } else { "0" }.to_string()
    }
}

macro_rules! number_setting {
    ($($t:ty),*) => {$(
        impl SettingValue for $t {
            fn parse(text: &str) -> Option<Self> {
                text.trim().parse().ok()
            }
            fn to_text(&self) -> String {
                self.to_string()
            }
        }
    )*};
}
number_setting!(f32, f64, u32, i32, usize, u64);

/// A number a number field shows and gives back.
pub trait NumberSetting: SettingValue {
    fn to_f32(&self) -> f32;
    fn from_f32(value: f32) -> Self;
}
impl NumberSetting for f32 {
    fn to_f32(&self) -> f32 {
        *self
    }
    fn from_f32(value: f32) -> Self {
        value
    }
}
macro_rules! whole_number_setting {
    ($($t:ty),*) => {$(
        impl NumberSetting for $t {
            fn to_f32(&self) -> f32 {
                *self as f32
            }
            fn from_f32(value: f32) -> Self {
                value.round().max(0.) as $t
            }
        }
    )*};
}
whole_number_setting!(u32, usize);

impl SettingValue for String {
    fn parse(text: &str) -> Option<Self> {
        Some(text.to_string())
    }
    fn to_text(&self) -> String {
        self.clone()
    }
}

/// A key of the settings file, with what the value is and what it is when none is kept (or what is kept is not valid). The key is named as `docs/rule/commandNamingRule.md` says.
pub struct SettingKey<T: SettingValue> {
    key: &'static str,
    default: fn() -> T,
    valid: fn(&T) -> bool,
    normalize: fn(T) -> T,
    after_store: fn(),
}

impl<T: SettingValue> SettingKey<T> {
    /// A key, any value valid.
    pub const fn new(key: &'static str, default: fn() -> T) -> Self {
        Self { key, default, valid: |_| true, normalize: |v| v, after_store: || {} }
    }

    /// The values that are valid (a range): what is kept and is not valid reads as the default, and a value that is not valid is not stored.
    pub const fn valid(mut self, valid: fn(&T) -> bool) -> Self {
        self.valid = valid;
        self
    }

    /// What a valid value is made before it is read or kept (a number within its range).
    pub const fn normalized(mut self, normalize: fn(T) -> T) -> Self {
        self.normalize = normalize;
        self
    }

    /// What runs after a value is kept (a cache of the value is read again).
    pub const fn after_store(mut self, after_store: fn()) -> Self {
        self.after_store = after_store;
        self
    }

    /// The key as the settings file spells it.
    pub fn key(&self) -> &'static str {
        self.key
    }

    /// The value kept; the default when there is none or it is not a value.
    pub fn get(&self) -> T {
        crate::settings::get(self.key).and_then(|text| T::parse(&text)).filter(|v| (self.valid)(v)).map_or_else(self.default, self.normalize)
    }

    /// Keeps `value` (a value that is not valid is not kept). Only a [`Binding`] calls it.
    pub(crate) fn store(&self, value: &T) {
        if (self.valid)(value) {
            crate::settings::set(self.key, &(self.normalize)(value.clone()).to_text());
            (self.after_store)();
        }
    }
}

/// A value the settings keep sealed (the AI's key: in the OS's keychain, or sealed in the settings file; K0146): it is read and written by the functions of the place that seals it, never as text in the file.
pub struct SealedSettingKey<T: 'static> {
    id: &'static str,
    load: fn(&str) -> Option<T>,
    save: fn(&str, &T),
}

impl<T: 'static> SealedSettingKey<T> {
    /// A sealed value named `id`, read by `load` and written by `save`.
    pub const fn new(id: &'static str, load: fn(&str) -> Option<T>, save: fn(&str, &T)) -> Self {
        Self { id, load, save }
    }

    /// The value, `None` while there is none.
    pub fn get(&self) -> Option<T> {
        (self.load)(self.id)
    }

    /// Seals `value`. Only a [`Binding`] calls it.
    pub(crate) fn store(&self, value: &T) {
        (self.save)(self.id, value);
    }
}

/// Where a field's value is, and where a change of it goes. The field calls [`Binding::get`] and [`Binding::set`] only.
pub struct Binding<T, K: sealed::Kind> {
    get: Rc<dyn Fn(&App) -> T>,
    set: Rc<dyn Fn(T, &mut App)>,
    kind: PhantomData<K>,
}

impl<T, K: sealed::Kind> Clone for Binding<T, K> {
    fn clone(&self) -> Self {
        Self { get: self.get.clone(), set: self.set.clone(), kind: PhantomData }
    }
}

impl<T, K: sealed::Kind> Binding<T, K> {
    /// The value now.
    pub fn get(&self, cx: &App) -> T {
        (self.get)(cx)
    }

    /// A change of the value: where it goes is the binding's (a saved setting, a draft, the document).
    pub fn set(&self, value: T, cx: &mut App) {
        (self.set)(value, cx);
    }
}

impl<T: SettingValue> Binding<T, Saved> {
    /// A key of the settings file: every change is saved, and applies at once.
    pub fn setting(key: &'static SettingKey<T>) -> Self {
        Self {
            get: Rc::new(move |_| key.get()),
            set: Rc::new(move |value, cx| {
                key.store(&value);
                cx.refresh_windows();
            }),
            kind: PhantomData,
        }
    }
}

impl<T: 'static> Binding<T, Saved> {
    /// A setting whose keeping has a place of its own (the language, the region, the touch mode, the auto-recovery's file: the function that keeps the value also applies it): `get`
    /// reads it and `set` keeps it and applies it. Every change is saved at once, as with [`Binding::setting`].
    pub(crate) fn saved_by(get: impl Fn(&App) -> T + 'static, set: impl Fn(T, &mut App) + 'static) -> Self {
        Self {
            get: Rc::new(get),
            set: Rc::new(move |value, cx| {
                set(value, cx);
                cx.refresh_windows();
            }),
            kind: PhantomData,
        }
    }
}

impl<T: Clone + 'static> Binding<Option<T>, Saved> {
    /// A sealed value: every change is sealed at once.
    pub fn sealed(key: &'static SealedSettingKey<T>) -> Self {
        Self {
            get: Rc::new(move |_| key.get()),
            set: Rc::new(move |value, cx| {
                if let Some(value) = value {
                    key.store(&value);
                }
                cx.refresh_windows();
            }),
            kind: PhantomData,
        }
    }
}

impl<T: 'static> Binding<T, Document> {
    /// The document's value in `editor`: `read` gives it, `write` makes the change (one step of the history, as the editor's commands do).
    pub fn document(editor: &WeakEntity<BaseEditor>, read: fn(&BaseEditor) -> T, write: fn(&mut BaseEditor, T, &mut Context<BaseEditor>)) -> Self {
        let (reader, writer) = (editor.clone(), editor.clone());
        Self {
            get: Rc::new(move |cx| read(reader.upgrade().expect("the editor of a document binding is alive").read(cx))),
            set: Rc::new(move |value, cx| {
                if let Some(editor) = writer.upgrade() {
                    editor.update(cx, |editor, cx| write(editor, value, cx));
                }
            }),
            kind: PhantomData,
        }
    }
}

/// A value of the document that a sidebar pane shows and changes, declared once where the format keeps its values (K0148 item 17): how the editor reads it, and how a change is written (one step of the
/// history). A pane does not edit the document by itself (`.run(vec![..])` in the pane): it reads and writes through the value, and a field is given its [`Binding`] ([`DocumentValue::binding`]).
pub struct DocumentValue<T: 'static> {
    read: fn(&BaseEditor) -> T,
    write: fn(&mut BaseEditor, T, &mut Context<BaseEditor>),
}

impl<T: 'static> DocumentValue<T> {
    /// A value that is read by `read` and changed by `write` (which makes the change as the editor's commands do: one step to undo).
    pub const fn new(read: fn(&BaseEditor) -> T, write: fn(&mut BaseEditor, T, &mut Context<BaseEditor>)) -> Self {
        Self { read, write }
    }

    /// The document's value now.
    pub fn get(&self, editor: &BaseEditor) -> T {
        (self.read)(editor)
    }

    /// Changes the value: one step of the history.
    pub fn set(&self, editor: &mut BaseEditor, value: T, cx: &mut Context<BaseEditor>) {
        (self.write)(editor, value, cx);
    }

    /// The binding a field of a pane in `editor`'s window is given.
    pub fn binding(&'static self, editor: &WeakEntity<BaseEditor>) -> Binding<T, Document> {
        Binding::document(editor, self.read, self.write)
    }
}

/// A value of the document that belongs to one thing (`key`: a shape on a slide, a slide…): as [`DocumentValue`], with the key given to the read and the write.
pub struct DocumentValueAt<K: 'static, T: 'static> {
    read: fn(&BaseEditor, &K) -> T,
    write: fn(&mut BaseEditor, &K, T, &mut Context<BaseEditor>),
}

impl<K: 'static, T: 'static> DocumentValueAt<K, T> {
    /// A value read by `read` and changed by `write` (one step of the history).
    pub const fn new(read: fn(&BaseEditor, &K) -> T, write: fn(&mut BaseEditor, &K, T, &mut Context<BaseEditor>)) -> Self {
        Self { read, write }
    }

    /// The value of `key` now.
    pub fn get(&self, editor: &BaseEditor, key: &K) -> T {
        (self.read)(editor, key)
    }

    /// Changes the value of `key`: one step of the history.
    pub fn set(&self, editor: &mut BaseEditor, key: &K, value: T, cx: &mut Context<BaseEditor>) {
        (self.write)(editor, key, value, cx);
    }
}

/// What a pane does to the document that is not the value of a field (remove all the personal information, mend what the compatibility check found): declared once, run with its argument, one step of
/// the history. A pane does not edit the document by itself.
pub struct DocumentAction<A: 'static> {
    run: fn(&mut BaseEditor, A, &mut Context<BaseEditor>),
}

impl<A: 'static> DocumentAction<A> {
    /// An action that `run` does.
    pub const fn new(run: fn(&mut BaseEditor, A, &mut Context<BaseEditor>)) -> Self {
        Self { run }
    }

    /// Does the action.
    pub fn run(&self, editor: &mut BaseEditor, argument: A, cx: &mut Context<BaseEditor>) {
        (self.run)(editor, argument, cx);
    }
}

/// How a dialog's draft reaches the real value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DraftMode {
    /// A change is the draft's; OK writes it (once), Cancel drops it.
    OnOk,
    /// A change is written at once (a pane with live update); the draft is what has not been applied yet when live update is off.
    Live,
}

struct DraftState<T> {
    value: T,
    original: T,
    changed: bool,
}

/// A dialog's draft of one value: the dialog's fields change it, OK ([`DialogDraft::ok`]) writes it once, Cancel, Esc and the close button ([`DialogDraft::cancel`]) drop it.
pub struct DialogDraft<T: Clone + 'static> {
    state: Rc<RefCell<DraftState<T>>>,
    apply: Rc<dyn Fn(T, &mut App)>,
    mode: DraftMode,
}

impl<T: Clone + 'static> DialogDraft<T> {
    /// A draft that starts as `value`; `apply` writes the value (OK, or at once in `DraftMode::Live`).
    pub fn new(value: T, mode: DraftMode, apply: impl Fn(T, &mut App) + 'static) -> Self {
        Self { state: Rc::new(RefCell::new(DraftState { value: value.clone(), original: value, changed: false })), apply: Rc::new(apply), mode }
    }

    /// The binding the dialog's field is given.
    pub fn binding(&self) -> Binding<T, Draft> {
        let (read, write) = (self.state.clone(), self.state.clone());
        let (apply, mode) = (self.apply.clone(), self.mode);
        Binding {
            get: Rc::new(move |_| read.borrow().value.clone()),
            set: Rc::new(move |value, cx| {
                {
                    let mut state = write.borrow_mut();
                    state.value = value.clone();
                    state.changed = true;
                }
                if mode == DraftMode::Live {
                    apply(value, cx);
                }
            }),
            kind: PhantomData,
        }
    }

    /// Whether the draft has been changed since it was made.
    pub fn is_changed(&self) -> bool {
        self.state.borrow().changed
    }

    /// OK: the draft is written, once (and not at all when nothing was changed, or in `Live` mode where each change was written already).
    pub fn ok(&self, cx: &mut App) {
        let value = {
            let mut state = self.state.borrow_mut();
            if !state.changed || self.mode == DraftMode::Live {
                return;
            }
            state.changed = false;
            state.original = state.value.clone();
            state.value.clone()
        };
        (self.apply)(value, cx);
    }

    /// Cancel (also Esc and the close button): the draft goes back to what it was, and nothing is written.
    pub fn cancel(&self) {
        let mut state = self.state.borrow_mut();
        state.value = state.original.clone();
        state.changed = false;
    }
}

/// One check box row of the settings window.
pub fn settings_checkbox(id: impl Into<SharedString>, label: SharedString, binding: Binding<bool, Saved>, cx: &Context<BaseEditor>) -> impl IntoElement {
    checkbox_of(id, label, binding, cx)
}

/// One number field of the settings window: it shows the key's number and keeps what is typed or stepped (rounded to the spinner's decimals), at once. The caller adds the unit and
/// whether it is disabled.
pub fn settings_number<T: NumberSetting>(id: impl Into<SharedString>, spec: crate::chrome::SpinnerSpec, binding: Binding<T, Saved>, cx: &Context<BaseEditor>) -> crate::chrome::NumberField {
    let decimals = spec.decimals.map_or(2, usize::from) as i32;
    crate::chrome::number_field(id, binding.get(cx).to_f32(), spec, cx, move |_, value, _, cx| {
        let scale = 10f32.powi(decimals);
        binding.set(T::from_f32((value * scale).round() / scale), cx);
        cx.notify();
    })
}

/// One dropdown row of the settings window: the label, what is shown on the closed dropdown, and the choices; a choice is given back to the binding.
pub fn settings_choice<T: Clone + PartialEq + 'static>(
    id: &'static str,
    label: SharedString,
    shown: SharedString,
    choices: Vec<(T, SharedString)>,
    binding: Binding<T, Saved>,
    editor: &WeakEntity<BaseEditor>,
    cx: &App,
) -> impl IntoElement {
    let now = binding.get(cx);
    let items = choices
        .into_iter()
        .map(|(value, text)| {
            let binding = binding.clone();
            let checked = value == now;
            crate::chrome::DropdownItem::new(text).checked(checked).on_select(Rc::new(move |_, _, cx| binding.set(value.clone(), cx)))
        })
        .collect();
    crate::chrome::dropdown_row(label, crate::chrome::Dropdown::new(id, shown, items, editor).fill_width())
}

/// An operation of the document that is done or not (the editor refuses it for a read-only file…): it gives back whether it was done, for the pane to go on or not. One step of the history.
pub struct DocumentOperation<A: 'static> {
    run: fn(&mut BaseEditor, A, &mut Context<BaseEditor>) -> bool,
}
impl<A: 'static> DocumentOperation<A> {
    /// An operation that `run` does.
    pub const fn new(run: fn(&mut BaseEditor, A, &mut Context<BaseEditor>) -> bool) -> Self {
        Self { run }
    }

    /// Does the operation; `false` when it was not done.
    pub fn run(&self, editor: &mut BaseEditor, argument: A, cx: &mut Context<BaseEditor>) -> bool {
        (self.run)(editor, argument, cx)
    }
}

/// An operation of the document that can be refused (a protected sheet, a name that is not valid): it gives back the reason, for the pane to show in its own way.
pub struct DocumentTry<A: 'static> {
    run: fn(&mut BaseEditor, A, &mut Context<BaseEditor>) -> Result<(), String>,
}
impl<A: 'static> DocumentTry<A> {
    /// An operation that `run` does.
    pub const fn new(run: fn(&mut BaseEditor, A, &mut Context<BaseEditor>) -> Result<(), String>) -> Self {
        Self { run }
    }

    /// Does the operation; `Err` says why the document refused it.
    pub fn run(&self, editor: &mut BaseEditor, argument: A, cx: &mut Context<BaseEditor>) -> Result<(), String> {
        (self.run)(editor, argument, cx)
    }
}

/// A group of radio buttons of the settings window (`choices`: the id, the value and the label of each); the one chosen is given back to the binding.
pub fn settings_radios<T: Clone + PartialEq + 'static>(choices: Vec<(&'static str, T, SharedString)>, binding: Binding<T, Saved>, cx: &Context<BaseEditor>) -> impl IntoElement {
    settings_radios_row("", choices, binding, cx)
}

/// A labelled row of radio buttons of the settings window (`radio_group_row` wrapper; uiDesignRule §1).
pub fn settings_radios_row<T: Clone + PartialEq + 'static>(
    label: impl Into<SharedString>,
    choices: Vec<(&'static str, T, SharedString)>,
    binding: Binding<T, Saved>,
    cx: &Context<BaseEditor>,
) -> impl IntoElement {
    let now = binding.get(cx);
    let radios: Vec<AnyElement> = choices
        .into_iter()
        .map(|(id, value, label)| {
            let binding = binding.clone();
            let checked = value == now;
            crate::chrome::radio_button(id, checked, false, label, cx.listener(move |_, _, _, cx| {
                binding.set(value.clone(), cx);
                cx.notify();
            }))
            .into_any_element()
        })
        .collect();
    crate::chrome::radio_group_row(label, radios)
}

/// One check box row of an OK / Cancel dialog.
pub fn dialog_checkbox(id: impl Into<SharedString>, label: SharedString, binding: Binding<bool, Draft>, cx: &Context<BaseEditor>) -> impl IntoElement {
    checkbox_of(id, label, binding, cx)
}

/// One check box row of a sidebar pane.
pub fn panel_checkbox(id: impl Into<SharedString>, label: SharedString, binding: Binding<bool, Document>, cx: &Context<BaseEditor>) -> impl IntoElement {
    checkbox_of(id, label, binding, cx)
}

/// The check box all three share: it reads the value and gives a change back, and knows nothing of what is behind them.
fn checkbox_of<K: sealed::Kind + 'static>(id: impl Into<SharedString>, label: SharedString, binding: Binding<bool, K>, cx: &Context<BaseEditor>) -> impl IntoElement {
    let id: SharedString = id.into();
    let checked = binding.get(cx);
    crate::chrome::checkbox_row(
        "",
        [crate::chrome::checkbox_button(
            id,
            label,
            checked,
            false,
            cx.listener(move |_, _, _, cx| {
                binding.set(!binding.get(cx), cx);
                cx.notify();
            }),
        )],
    )
}
