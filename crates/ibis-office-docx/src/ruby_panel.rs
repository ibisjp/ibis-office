// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! ルビ (Word's ルビ, Phonetic Guide; GitHub issue #380): the dialog that puts ruby over the selection (in one paragraph). The selection is cut into pairs
//! of a base and its ruby (`ruby_pairs.rs`: the readings of the system for the kanji, the rubies the text already has); the dialog shows, from the top,
//! 「オフセット・サイズ等は書類全体で統一する」, オフセット, フォント, サイズ (the main toolbar's size control with 4 and 5 pt first), 配置, the ruby of
//! the current pair and a preview drawn as the page draws a ruby (`flow_layout::ruby_preview_items`). OK writes one `w:ruby` per pair that has a ruby
//! (one step of the history), and with the check on, the オフセット, the font and the size go to every ruby of the document.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::v_flex;
use gpui_kit::*;
use ibis_doc_model::{Block, FlowCommand, FlowDocument, FlowParagraph, FlowPos, FlowRun, FlowRunKind, FlowRunStyle, RubyAlign, RubyFonts};

use crate::ext::*;
use crate::ruby_pairs::RubyPair;
use crate::shell::chrome::{FontSizeEdit, FontSizeTarget, SidebarPanel};
use crate::shell::editor::BaseEditor;
use crate::shell::i18n::text;
use crate::shell::palette;

/// The red of the chrome's warnings (its close button, a destructive action), for the split mark of the preview (R17).
const RED: u32 = 0xd93025;

/// The settings key of 「オフセット・サイズ等は書類全体で統一する」 (`1` / `0`; on when it is not set: R5, D5).
pub const UNIFY_KEY: &str = "docx.ruby.apply-to-whole-document";

/// Whether 「オフセット・サイズ等は書類全体で統一する」 is on in the settings.
pub fn unify_setting() -> bool {
    crate::shell::settings::get(UNIFY_KEY).is_none_or(|v| v != "0")
}

/// The preview's base characters are this tall (R13: "48 px or so"); the ruby, its offset and everything else are scaled as the base is.
pub const PREVIEW_BASE_PX: f32 = 48.0;

/// The オフセット Word's dialog takes: whole points from 0 to 100 (it refuses -1, 0.5 and 200: 「数値は 0 から 100 までです」「数値が正しくありません」,
/// T71, `scripts/corpus/issue380_word_ruby_dialog_win.ps1`). A ruby read with another raise shows its own offset, and OK puts it in this range.
pub const OFFSET_LIMIT: f32 = 100.0;

/// The オフセット the dialog opens at over a selection with no ruby, when the file holds none (K0211 (5), the user's: 2 pt). It is the offset of the field
/// (Word's: the raise above a new ruby's, `ibis_doc_model::ruby_offset`), so 2 pt over 10.5 pt is w:hpsRaise 22, as Word's dialog writes for 2. Only the
/// dialog's first value: a ruby read, drawn or made without the dialog keeps `new_ruby_defaults` (R35).
pub const DEFAULT_OFFSET_PT: i32 = 2;

/// The document variable (`w:docVars/w:docVar`, ECMA-376 Part 1 §17.15.1.30: a name and a value an application keeps in the document) that holds the
/// オフセット (whole points) the user last gave in the dialog of this document (K0211 (6), D19).
pub const OFFSET_VARIABLE: &str = "IbisOffice.RubyOffset";

/// The オフセット the file holds (R39): read in `ruby_pairs.rs` (a document variable is not a field of this dialog).
pub use crate::ruby_pairs::file_offset;

/// The オフセット field's spinner: a point a step, whole points from 0 to 100.
const OFFSET_SPEC: crate::shell::chrome::SpinnerSpec = crate::shell::chrome::SpinnerSpec::new(1.0, 3).integer_only().range(0.0, OFFSET_LIMIT);

/// The five alignments of the dialog in its order (R11), and their labels. 均等割り付け 1 is `distributeLetter`, 均等割り付け 2 `distributeSpace` (Word's dialog,
/// T67: `scripts/corpus/issue380_word_ruby_dialog_win.ps1`).
pub const ALIGNMENTS: [(RubyAlign, &str); 5] = [
    (RubyAlign::Center, "docx.ruby-panel.align-center"),
    (RubyAlign::DistributeLetter, "docx.ruby-panel.align-distribute-1"),
    (RubyAlign::DistributeSpace, "docx.ruby-panel.align-distribute-2"),
    (RubyAlign::Left, "docx.ruby-panel.align-left"),
    (RubyAlign::Right, "docx.ruby-panel.align-right"),
];

/// The label of an alignment (a ruby read with 右側, `rightVertical`, shows it: D8 A).
pub fn align_label(align: RubyAlign) -> SharedString {
    ALIGNMENTS.iter().find(|(a, _)| *a == align).map_or_else(|| text("docx.ruby-panel.align-right-vertical"), |(_, id)| text(id))
}

/// Where a pair is drawn in the preview (window pixels), for the pointer: its base's box with each character's left edge and the end, and its ruby's box.
#[derive(Clone, Debug, Default)]
pub struct PairHit {
    pub base: Bounds<Pixels>,
    pub edges: Vec<Pixels>,
    pub ruby: Bounds<Pixels>,
    /// Each character of the ruby's left edge and the ruby's end (K0211 R5, R6: a click and a drag on the ruby); empty for a pair without ruby.
    pub ruby_edges: Vec<Pixels>,
}

/// The dialog's state.
pub struct RubyState {
    /// The current pair's ruby.
    pub text: Entity<InputState>,
    /// The paragraph range the pairs replace.
    target: (FlowPos, FlowPos),
    /// Where in the paragraph each base character of the pairs, one after the other, was (its run's formatting is its pair's).
    origins: Vec<usize>,
    pub pairs: Vec<RubyPair>,
    pub current: usize,
    pub offset: Entity<InputState>,
    /// The オフセット the field was given (hundredths of a point), exact while the field is not changed.
    offset_shown: crate::shell::chrome::ShownNumber,
    pub font: Entity<InputState>,
    pub size: FontSizeEdit,
    pub size_pt: f32,
    pub align: RubyAlign,
    pub unify: bool,
    /// The base's run style (its size and typefaces), for the preview and the defaults.
    pub base_style: FlowRunStyle,
    /// Character range selected over the preview's bases (K0211 R57, D15 B): character offsets across all pairs concatenated (`start < end`).
    pub base_selected: Option<std::ops::Range<usize>>,
    /// The red line of the preview's context menu (R17): the pair and the base character it is before.
    pub split_mark: Option<(usize, usize)>,
    /// Starting character gap (across all pairs' bases) of an active drag over the preview's bases.
    drag_from: Option<usize>,
    /// The translucent red line under the pointer over the bases (K0211 R4): the pair and the base character it is before, where 分割 would split.
    pub hover_mark: Option<(usize, usize)>,
    /// A drag over the current pair's ruby (K0211 R6): the character gap it started at. The selection itself is the ruby field's (R8).
    ruby_drag_from: Option<usize>,
    pub scroll: ScrollHandle,
    /// The preview scrolled to show the current pair's ruby when it changes (K0211 R17-R19: the shell's shared part; asked in `choose_ruby_pair`).
    pub reveal: Rc<RefCell<crate::shell::chrome::scroll_reveal::Reveal>>,
    /// Where the pairs were drawn last.
    pub hits: Rc<RefCell<Vec<PairHit>>>,
    /// Selection rectangles drawn over the bases on the last paint (K0211 T114).
    pub base_sel_drawn: Rc<RefCell<Vec<Bounds<Pixels>>>>,
    /// How many times this dialog's copy ran (K0211 T27: every way to copy in the dialog goes through [`BaseEditor::copy_in_ruby_dialog`]); the
    /// dialog's own, not shared by the windows.
    pub copies: usize,
    /// 適用 has written the dialog's values at least once (K0219 D1, the user 12-10: キャンセル becomes 閉じる, which ends with what the last 適用 wrote).
    pub applied: bool,
    /// Where the preview's caret was drawn last (window pixels), `None` while it blinked off.
    pub caret_drawn: Rc<std::cell::Cell<Option<Pixels>>>,
    _subscriptions: Vec<Subscription>,
}

impl RubyState {
    /// Starting character offset of each pair's base in the concatenated bases, plus the total length at the end.
    pub fn base_char_offsets(&self) -> Vec<usize> {
        // limit-ok: sized by the dialog's own pairs already in memory, not by a number read from a file
        let mut out = Vec::with_capacity(self.pairs.len() + 1);
        let mut at = 0;
        for p in &self.pairs {
            out.push(at);
            at += p.base.chars().count();
        }
        out.push(at);
        out
    }

    /// The first and last pair indices overlapped by `base_selected` (K0211 R57: 結合 joins every pair touched by at least one selected character).
    pub fn chosen_pairs(&self) -> Option<(usize, usize)> {
        let range = self.base_selected.as_ref().filter(|r| r.start < r.end)?;
        let mut first = None;
        let mut last = None;
        let mut at = 0;
        for (i, p) in self.pairs.iter().enumerate() {
            let len = p.base.chars().count();
            if range.start < at + len && range.end > at {
                first.get_or_insert(i);
                last = Some(i);
            }
            at += len;
        }
        Some((first?, last?))
    }

    /// The selected base characters concatenated (K0211 R57).
    pub fn selected_base_text(&self) -> String {
        let Some(range) = self.base_selected.as_ref().filter(|r| r.start < r.end) else { return String::new() };
        self.pairs.iter().flat_map(|p| p.base.chars()).skip(range.start).take(range.end - range.start).collect()
    }
}

/// The size control of the dialog: the toolbar's control, its candidates with 4 and 5 pt first (R10).
pub const RUBY_SIZE: FontSizeTarget = FontSizeTarget { id: "ruby-size", small: true, edit: ruby_size_edit, set: set_ruby_size, in_dialog: true };

fn ruby_size_edit(e: &BaseEditor) -> Option<&FontSizeEdit> {
    e.doc_state()?.ruby.as_ref().map(|r| &r.size)
}

fn set_ruby_size(e: &mut BaseEditor, pt: f32, window: &mut Window, cx: &mut Context<BaseEditor>) {
    let Some(r) = e.doc_state_mut().and_then(|s| s.ruby.as_mut()) else { return };
    r.size_pt = pt;
    let input = r.size.input.clone();
    input.update(cx, |i, cx| i.set_value(crate::shell::chrome::number_text(format!("{}", pt)), window, cx));
    cx.notify();
}

/// What the selection holds, in order: text, or a ruby the document has.
#[derive(Clone, Debug)]
enum Piece {
    Text(String),
    Ruby { base: String, text: String, size: u32, raise: u32, align: RubyAlign, font: Option<RubyFonts> },
}

/// The ruby of `text` from the system's readings (`ruby_reading`).
fn reading(text: &str) -> Option<String> {
    crate::ruby_reading::reading(text)
}

#[ibis_office_macros::editor_ext(RubyPanel)]
impl BaseEditor {
    /// The selection in one paragraph: its paragraph, offsets and text, and
    /// the ruby run it is (if it is exactly one).
    fn ruby_selection(&self) -> Option<(u32, usize, usize, String, Option<FlowRunKind>)> {
        let (start, end) = self.ordered_selection()?;
        if start.para != end.para || start == end {
            return None;
        }
        let p = ibis_doc_model::flow_command::paragraph(self.flow()?, start.para)?;
        let mut at = 0;
        let mut text = String::new();
        let mut ruby = None;
        for run in &p.runs {
            let len = run.len();
            let (a, b) = (at.max(start.offset), (at + len).min(end.offset));
            if a < b {
                match &run.kind {
                    FlowRunKind::Text(t) => text.extend(t.chars().skip(a - at).take(b - a)),
                    kind @ FlowRunKind::Ruby { base, .. } if start.offset == at && end.offset == at + len => {
                        text.push_str(base);
                        ruby = Some(kind.clone());
                    }
                    kind @ FlowRunKind::Field { instruction, .. } if start.offset == at && end.offset == at + len => {
                        if let Some((_, inner)) = ibis_doc_model::field_format::enclosed(instruction) {
                            text.push_str(&inner);
                            ruby = Some(kind.clone());
                        } else {
                            return None;
                        }
                    }
                    // Only text (or one ruby / enclosed field) takes ruby.
                    _ => return None,
                }
            }
            at += len;
        }
        Some((start.para, start.offset, end.offset, text, ruby))
    }

    /// The selection for the ルビ dialog: its paragraph range (widened to whole rubies) and its pieces; `None` when it holds something other than text and
    /// rubies. As Word's dialog (T70): with only a caret it is the word at the caret (D3 A), and a selection over paragraphs is its first paragraph's part
    /// (D17: Word puts rubies on that paragraph only).
    fn ruby_pieces(&self) -> Option<((FlowPos, FlowPos), Vec<Piece>, FlowRunStyle, Vec<usize>)> {
        let (start, end) = self.ordered_selection().or_else(|| self.doc_state()?.caret.map(|c| (c, c)))?;
        let p = ibis_doc_model::flow_command::paragraph(self.flow()?, start.para)?;
        let (start, end) = if start == end {
            self.word_at(start)
        } else if end.para != start.para {
            (start, FlowPos::new(start.para, p.len()))
        } else {
            (start, end)
        };
        if start == end {
            return None;
        }
        let (mut from, mut to) = (start.offset, end.offset);
        let mut pieces: Vec<Piece> = Vec::new();
        let mut origins = Vec::new();
        let mut style = None;
        let mut at = 0;
        for run in &p.runs {
            let len = run.len();
            let (a, b) = (at.max(start.offset), (at + len).min(end.offset));
            if a < b {
                style.get_or_insert_with(|| run.style.clone());
                match &run.kind {
                    FlowRunKind::Text(t) => {
                        let part: String = t.chars().skip(a - at).take(b - a).collect();
                        origins.extend(a..b);
                        match pieces.last_mut() {
                            Some(Piece::Text(s)) => s.push_str(&part),
                            _ => pieces.push(Piece::Text(part)),
                        }
                    }
                    FlowRunKind::Ruby { base, text, size, raise, align, font } => {
                        from = from.min(at);
                        to = to.max(at + len);
                        // A selection from inside a ruby takes the whole pair (K0211 D26 (d)); each base character is a position of its own (D24 A).
                        origins.extend(at..at + base.chars().count());
                        pieces.push(Piece::Ruby { base: base.clone(), text: text.clone(), size: *size, raise: *raise, align: *align, font: font.clone() });
                    }
                    _ => return None,
                }
            }
            at += len;
        }
        Some(((FlowPos::new(start.para, from), FlowPos::new(start.para, to)), pieces, style?, origins))
    }

    /// Put `ruby` over the selection (as Word sets a new one, `ibis_doc_model::new_ruby_defaults`), or take the ruby away (an empty `ruby`).
    pub(crate) fn set_ruby(&mut self, ruby: &str, cx: &mut Context<Self>) {
        let Some((para, from, to, base, _)) = self.ruby_selection() else { return };
        let size = self.flow().and_then(|d| ibis_doc_model::flow_command::paragraph(d, para)).map_or(1050, |p| p.format_at(from + 1).2.size);
        let ruby = ruby.trim();
        let mut commands = vec![FlowCommand::Delete { from: FlowPos::new(para, from), to: FlowPos::new(para, to) }];
        // The pair is as many positions as its base, as the text is (K0211 D24 A).
        let len = base.chars().count();
        if ruby.is_empty() {
            commands.push(FlowCommand::InsertText { at: FlowPos::new(para, from), text: base.clone(), format: None });
        } else {
            let (size, raise, align) = ibis_doc_model::new_ruby_defaults(size);
            let kind = FlowRunKind::Ruby { base, text: ruby.to_string(), size, raise, align, font: None };
            commands.push(FlowCommand::InsertField { at: FlowPos::new(para, from), kind });
        }
        if crate::document_values::INSERT_RUBY.run(self, commands, cx)
            && let Some(state) = self.doc_state_mut()
        {
            state.anchor = Some(FlowPos::new(para, from));
            state.caret = Some(FlowPos::new(para, from + len));
        }
        cx.notify();
    }

    /// 囲い文字: the 1–2 characters selected in `enclosure` (○ □ △ ◇), as
    /// Word writes it (an `EQ \o\ac` field).
    pub(crate) fn enclose_character(&mut self, enclosure: char, cx: &mut Context<Self>) {
        let Some((para, from, to, text, _)) = self.ruby_selection() else { return };
        let count = text.chars().count();
        if count == 0 || count > 2 {
            self.status = Some(crate::shell::i18n::text("docx.ruby-panel.select-1-2-characters-enclose"));
            cx.notify();
            return;
        }
        let kind = FlowRunKind::Field { instruction: format!("EQ \\o\\ac({enclosure},{text})"), shown: String::new() };
        let commands = vec![FlowCommand::Delete { from: FlowPos::new(para, from), to: FlowPos::new(para, to) }, FlowCommand::InsertField { at: FlowPos::new(para, from), kind }];
        if crate::document_values::ENCLOSE_CHARACTERS.run(self, commands, cx)
            && let Some(state) = self.doc_state_mut()
        {
            state.anchor = Some(FlowPos::new(para, from));
            state.caret = Some(FlowPos::new(para, from + 1));
        }
        cx.notify();
    }

    /// 囲い文字の解除: clear the enclosed character back to plain text.
    pub(crate) fn clear_enclosed_character(&mut self, cx: &mut Context<Self>) {
        let Some((para, from, to, text, Some(FlowRunKind::Field { instruction, .. }))) = self.ruby_selection() else { return };
        if ibis_doc_model::field_format::enclosed(&instruction).is_none() {
            return;
        }
        let len = text.chars().count();
        let commands = vec![
            FlowCommand::Delete { from: FlowPos::new(para, from), to: FlowPos::new(para, to) },
            FlowCommand::InsertText { at: FlowPos::new(para, from), text, format: None },
        ];
        if crate::document_values::REPLACE_RANGE_TEXT.run(self, commands, cx)
            && let Some(state) = self.doc_state_mut()
        {
            state.anchor = Some(FlowPos::new(para, from));
            state.caret = Some(FlowPos::new(para, from + len));
        }
        cx.notify();
    }

    /// 編集 ▸ 拡張書式 ▸ ルビ… (and the body's context menu, the command search…, all `docx.text.ruby`): the dialog over the selection.
    pub fn open_ruby(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(s) = self.doc_state_mut() {
            s.tab_edit = None;
        }
        let Some((target, pieces, base_style, origins)) = self.ruby_pieces() else {
            self.status = Some(text("docx.ruby-panel.select-text-add-phonetic-guide"));
            cx.notify();
            return;
        };
        // The pairs (R14): the system's readings for the kanji of the text, the rubies the text has as they are.
        let mut pairs = Vec::new();
        let mut first_ruby = None;
        for piece in &pieces {
            match piece {
                Piece::Text(t) => pairs.extend(crate::ruby_pairs::pairs_of(t, &reading)),
                Piece::Ruby { base, text, size, raise, align, font } => {
                    first_ruby.get_or_insert((*size, *raise, *align, font.clone()));
                    pairs.push(RubyPair::new(base.clone(), text.clone()));
                }
            }
        }
        let base_size = base_style.size;
        let new_rubies = first_ruby.is_none();
        let (size, raise, align, font) = first_ruby.unwrap_or_else(|| {
            let (size, raise, align) = ibis_doc_model::new_ruby_defaults(base_size);
            (size, raise, align, None)
        });
        // The font shown: the ruby's own, else the base's typeface for its first character as the toolbar's font box shows it (R9; a base that names no
        // font shows the default the box shows: T74 found the field empty).
        let first = pairs.first().and_then(|p| p.base.chars().next()).unwrap_or('あ');
        let font_name = font
            .as_ref()
            .and_then(|f| if first.is_ascii() { f.latin.clone() } else { f.east_asian.clone().or_else(|| f.latin.clone()) })
            .unwrap_or_else(|| crate::editing::field_typeface(&base_style, Some(first)));
        // The first pair with a ruby is the current one (R15).
        let current = pairs.iter().position(|p| !p.ruby.is_empty()).or_else(|| pairs.iter().position(|p| p.base.chars().any(crate::ruby_pairs::is_kanji))).unwrap_or(0);
        let ruby_text = pairs.get(current).map(|p| p.ruby.clone()).unwrap_or_default();
        let text_input = crate::shell::chrome::ShownText::name_input(ruby_text, window, cx);
        // A ruby raised less than a new one (COM's PhoneticGuide writes such: its Raise 3 is w:hpsRaise 6 over 10.5 pt, 18 being the new one's) is shown
        // as 0, and an OK as it opened writes the new one's raise: Word 16.0.20625's dialog does both (T59, `issue380_word_ruby_dialog_win.ps1 -Doc -Ok`).
        // Over a selection with no ruby: the file's オフセット, else 2 pt (K0211 R34, R39).
        let shown = if new_rubies {
            self.flow().and_then(|d| file_offset(d)).unwrap_or(DEFAULT_OFFSET_PT) * 100
        } else {
            ibis_doc_model::ruby_offset(raise, base_size).max(0)
        };
        let offset_shown = crate::shell::chrome::ShownNumber::one(shown as i64, 100.0, OFFSET_SPEC);
        let offset = offset_shown.input(window, cx);
        let font_input = crate::shell::chrome::ShownText::name_input(font_name, window, cx);
        let size_edit = FontSizeEdit::new(RUBY_SIZE, window, cx);
        let mut subscriptions = Vec::new();
        // The ruby field and the preview follow each other (R12): every change of the field is the current pair's ruby; Shift+Enter splits the pair at the caret (R16).
        subscriptions.push(cx.subscribe_in(&text_input, window, |this, input, event: &InputEvent, window, cx| match event {
            InputEvent::Change => {
                let value = input.read(cx).value().to_string();
                if let Some(r) = this.doc_state_mut().and_then(|s| s.ruby.as_mut())
                    && let Some(pair) = r.pairs.get_mut(r.current)
                    && pair.ruby != value
                {
                    pair.ruby = value;
                    cx.notify();
                }
            }
            InputEvent::PressEnter { shift: true, .. } => {
                // T42 (R26): not while the input method composes: the shared field takes Enter then and only settles what is composed (`TextField`).
                let (value, cursor) = {
                    let i = input.read(cx);
                    (i.value().to_string(), i.cursor())
                };
                let at = value[..cursor.min(value.len())].chars().count();
                this.split_ruby_at_caret(at, window, cx);
            }
            _ => {}
        }));
        let state = RubyState {
            text: text_input.clone(),
            target,
            origins,
            pairs,
            current,
            offset,
            offset_shown,
            font: font_input,
            size: size_edit,
            size_pt: size as f32 / 100.0,
            align,
            unify: unify_setting(),
            base_style,
            base_selected: None,
            split_mark: None,
            drag_from: None,
            hover_mark: None,
            ruby_drag_from: None,
            applied: false,
            scroll: ScrollHandle::new(),
            // The current pair shown when the dialog opens (R19).
            reveal: Rc::new(RefCell::new({
                let mut reveal = crate::shell::chrome::scroll_reveal::Reveal::default();
                reveal.request();
                reveal
            })),
            hits: Default::default(),
            base_sel_drawn: Default::default(),
            copies: 0,
            caret_drawn: Default::default(),
            _subscriptions: subscriptions,
        };
        let size_input = state.size.input.clone();
        if let Some(s) = self.doc_state_mut() {
            s.ruby = Some(state);
            s.find = None;
            s.link = None;
            s.style_edit = None;
            s.font_edit = None;
            s.color_edit = None;
            s.paragraph_edit = None;
            s.picture_edit = None;
            s.text_box = None;
            s.merge = None;
            s.table_size = None;
            s.comments = None;
        }
        size_input.update(cx, |i, cx| i.set_value(crate::shell::chrome::number_text(format!("{}", size as f32 / 100.0)), window, cx));
        // K0211 R3: the caret at the end of the ruby, nothing selected.
        text_input.update(cx, |i, cx| {
            i.focus(window, cx);
            let end = i.value().len();
            i.set_selected_range(end..end, cx);
        });
        self.sidebar_open = true;
        cx.notify();
    }

    /// Make pair `index` the current one (a click on it in the preview: R15, D11 A): the ruby field shows its ruby, the caret at its end.
    pub fn choose_ruby_pair(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = self.doc_state_mut().and_then(|s| s.ruby.as_mut()) else { return };
        if index >= r.pairs.len() {
            return;
        }
        r.current = index;
        // Every change of the current pair comes here (a click, 分割, 結合): the preview shows it (K0211 R17-R19).
        r.reveal.borrow_mut().request();
        r.split_mark = None;
        let (input, value) = (r.text.clone(), r.pairs[index].ruby.clone());
        input.update(cx, |i, cx| {
            i.set_value(value, window, cx);
            i.focus(window, cx);
        });
        cx.notify();
    }

    /// Shift+Enter in the ruby field (R16): the current pair split where the caret is in its ruby (`at` characters), the base where its readings say (D1).
    pub fn split_ruby_at_caret(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = self.doc_state_mut().and_then(|s| s.ruby.as_mut()) else { return };
        let index = r.current;
        if crate::ruby_pairs::split_at_ruby(&mut r.pairs, index, at, &reading).is_some() {
            r.base_selected = None;
            self.choose_ruby_pair(index + 1, window, cx);
        }
    }

    /// 分割 of the preview's context menu (R17): pair `index` split before its base character `at`.
    pub fn split_ruby_at_base(&mut self, index: usize, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = self.doc_state_mut().and_then(|s| s.ruby.as_mut()) else { return };
        r.split_mark = None;
        if crate::ruby_pairs::split_at_base(&mut r.pairs, index, at, &reading).is_some() {
            r.base_selected = None;
            self.choose_ruby_pair(index, window, cx);
        } else {
            cx.notify();
        }
    }

    /// 結合 of the preview's context menu (R18, K0211 R57): every pair touched by the base selection made one.
    pub fn join_ruby_pairs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = self.doc_state_mut().and_then(|s| s.ruby.as_mut()) else { return };
        let Some((first, last)) = r.chosen_pairs().filter(|(a, b)| a < b) else { return };
        r.base_selected = None;
        r.split_mark = None;
        if crate::ruby_pairs::join(&mut r.pairs, first, last).is_some() {
            self.choose_ruby_pair(first, window, cx);
        } else {
            cx.notify();
        }
    }

    /// Select base characters `from..to` across all preview pairs (K0211 R57, D15 B, D27 A).
    pub fn select_in_bases(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        let Some(r) = self.doc_state_mut().and_then(|s| s.ruby.as_mut()) else { return };
        let total = r.pairs.iter().map(|p| p.base.chars().count()).sum::<usize>();
        let (a, b) = (from.min(to).min(total), from.max(to).min(total));
        r.base_selected = (a < b).then_some(a..b);
        if r.base_selected.is_some() {
            // The newer selection only (K0211 D4 A / D27 A): the ruby's goes, its caret staying.
            let input = r.text.clone();
            input.update(cx, |i, cx| {
                let at = i.cursor();
                i.set_selected_range(at..at, cx);
            });
        }
        cx.notify();
    }

    /// Select all base characters of pairs `first..=last` (whole-pair helper over `select_in_bases`).
    pub fn choose_ruby_pairs(&mut self, first: usize, last: usize, cx: &mut Context<Self>) {
        let Some(r) = self.doc_state().and_then(|s| s.ruby.as_ref()) else { return };
        let offsets = r.base_char_offsets();
        let (a, b) = (first.min(last), first.max(last));
        let (Some(&start), Some(&end)) = (offsets.get(a), offsets.get(b + 1)) else { return };
        self.select_in_bases(start, end, cx);
    }

    /// The ruby field's selection in characters (K0211 R8: the one selection of the ruby, the preview draws it).
    pub fn ruby_selection_chars(&self, cx: &App) -> std::ops::Range<usize> {
        let Some(r) = self.doc_state().and_then(|s| s.ruby.as_ref()) else { return 0..0 };
        let i = r.text.read(cx);
        let v = i.value();
        let range = i.selected_range();
        let chars = |b: usize| v[..b.min(v.len())].chars().count();
        chars(range.start)..chars(range.end)
    }

    /// A click or a drag on pair `index`'s ruby (K0211 R5, R6): the pair the current one, the ruby field's selection from the character gap `from` to `to`
    /// (the caret alone when they are the same). The base's pairs chosen go (D4 A).
    pub fn select_in_ruby(&mut self, index: usize, from: usize, to: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = self.doc_state().and_then(|s| s.ruby.as_ref()) else { return };
        if r.current != index {
            self.choose_ruby_pair(index, window, cx);
        }
        let Some(r) = self.doc_state_mut().and_then(|s| s.ruby.as_mut()) else { return };
        r.base_selected = None;
        let input = r.text.clone();
        input.update(cx, |i, cx| {
            let v = i.value().to_string();
            let byte = |c: usize| v.char_indices().nth(c).map_or(v.len(), |(b, _)| b);
            let (a, b) = (byte(from.min(to)), byte(from.max(to)));
            i.set_selected_range(a..b, cx);
            i.focus(window, cx);
        });
        cx.notify();
    }

    /// Whether the ruby dialog is open (`edit.cut`, `edit.copy` and `edit.paste` are then its).
    pub fn ruby_dialog_open(&self) -> bool {
        self.doc_state().is_some_and(|s| s.ruby.is_some())
    }

    /// The dialog's cut (K0211 R13): the ruby field's selection copied, then taken out of the field (the field's own undo takes it back).
    pub fn cut_in_ruby_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = self.doc_state().and_then(|s| s.ruby.as_ref()) else { return };
        if r.base_selected.is_some() || r.text.read(cx).selected_range().is_empty() {
            return;
        }
        let input = r.text.clone();
        if self.copy_in_ruby_dialog(cx) {
            input.update(cx, |i, cx| i.replace("", window, cx));
            self.ruby_field_to_pair(cx);
        }
    }

    /// The dialog's paste (K0211 R13): the clipboard's text into the ruby field at its caret (over its selection), a line break or a tab taken out (D6 A).
    pub fn paste_in_ruby_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = self.doc_state().and_then(|s| s.ruby.as_ref()) else { return };
        let input = r.text.clone();
        let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) else { return };
        let text: String = text.chars().filter(|c| !matches!(c, '\r' | '\n' | '\t')).collect();
        if text.is_empty() {
            return;
        }
        input.update(cx, |i, cx| {
            i.replace(text, window, cx);
            i.focus(window, cx);
        });
        self.ruby_field_to_pair(cx);
    }

    /// The current pair's ruby from the ruby field (what its change event does: a cut or a paste of the dialog changes the field without it).
    fn ruby_field_to_pair(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.doc_state_mut().and_then(|s| s.ruby.as_mut()) else { return };
        let value = r.text.read(cx).value().to_string();
        if let Some(pair) = r.pairs.get_mut(r.current) {
            pair.ruby = value;
        }
        cx.notify();
    }

    /// The dialog's copy (K0211 R9-R11, R57): the selected base characters over the preview's bases, else the ruby field's selection; nothing selected,
    /// the clipboard stays (D3 A). Every way to copy in the dialog comes here: the keys (the ruby field's own copy is taken before it), the menus.
    pub fn copy_in_ruby_dialog(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(r) = self.doc_state_mut().and_then(|s| s.ruby.as_mut()) else { return false };
        r.copies += 1;
        let r = &*r;
        let text = if r.base_selected.is_some() {
            r.selected_base_text()
        } else {
            let i = r.text.read(cx);
            let range = i.selected_range();
            i.value().get(range).unwrap_or_default().to_string()
        };
        if text.is_empty() {
            return false;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        true
    }

    /// The 配置 chosen (R11).
    pub fn set_ruby_align(&mut self, align: RubyAlign, cx: &mut Context<Self>) {
        if let Some(r) = self.doc_state_mut().and_then(|s| s.ruby.as_mut()) {
            r.align = align;
        }
        cx.notify();
    }

    /// 「オフセット・サイズ等は書類全体で統一する」 turned on or off: kept in the settings (R5).
    pub fn set_ruby_unify(&mut self, on: bool, cx: &mut Context<Self>) {
        crate::shell::settings::set(UNIFY_KEY, if on { "1" } else { "0" });
        if let Some(r) = self.doc_state_mut().and_then(|s| s.ruby.as_mut()) {
            r.unify = on;
        }
        cx.notify();
    }

    /// The ruby's raise (hundredths of a point) that the オフセット field says over a base of `base_size` (R8): the offset it was given while it is not
    /// changed, a typed one in whole points from 0 to 100 as Word's dialog takes it (T71); `None` when it is not a number.
    pub fn ruby_dialog_raise(&self, base_size: u32, cx: &App) -> Option<u32> {
        let r = self.doc_state()?.ruby.as_ref()?;
        let typed = r.offset.read(cx).value().to_string();
        let crate::shell::chrome::Typed::Value(hundredths) = r.offset_shown.resolve(&typed) else { return None };
        let hundredths = hundredths as i64;
        let offset = if !self.ruby_offset_changed(cx) { hundredths } else { ((hundredths + 50).div_euclid(100) * 100).clamp(0, OFFSET_LIMIT as i64 * 100) };
        Some(ibis_doc_model::ruby_raise_for_offset(offset as i32, base_size))
    }

    /// Whether the user changed the オフセット field (typed, its spinner, the wheel): only then does OK give the offset to the other rubies (統一, D16 A) and
    /// to the file (R38, D20). One answer for both (T87).
    pub fn ruby_offset_changed(&self, cx: &App) -> bool {
        let Some(r) = self.doc_state().and_then(|s| s.ruby.as_ref()) else { return false };
        r.offset.read(cx).value().trim() != r.offset_shown.text()
    }

    /// The ruby's typefaces from the フォント field: as Word's dialog writes them (`RubyFonts::chosen`, the Japanese code page of the typeface).
    pub fn ruby_dialog_fonts(&self, cx: &App) -> Option<RubyFonts> {
        let r = self.doc_state()?.ruby.as_ref()?;
        let name = r.font.read(cx).value().trim().to_string();
        if name.is_empty() {
            return None;
        }
        let japanese = self.resources.is_japanese_typeface(&name).unwrap_or(true);
        Some(RubyFonts::chosen(&name, japanese))
    }

    /// OK (R19): the pairs written over the selection in one step of the history — a pair with a ruby a `w:ruby`, one without plain text — with the
    /// dialog's size, offset, font and alignment; with 「書類全体で統一」 on, the size, the offset and the font go to every ruby of the document too (R6), the
    /// rubies' text and alignment staying.
    pub fn apply_ruby_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.write_ruby_dialog(window, cx);
        self.close_dialog(window, cx);
        cx.notify();
    }

    /// The hint under the preview (K0218): the touch device's words (long press) or the mouse's (right click); the application's one test, read at each drawing.
    pub fn ruby_help_key(&self) -> &'static str {
        if self.is_touch_device() { "docx.ruby-panel.help-touch" } else { "docx.ruby-panel.help-mouse" }
    }

    /// 適用 (K0219): what OK writes, the dialog staying open; its target follows the text written, so a second 適用 writes over the same range.
    pub fn apply_ruby_dialog_keep(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((para, from, at)) = self.write_ruby_dialog(window, cx)
            && let Some(r) = self.doc_state_mut().and_then(|s| s.ruby.as_mut())
        {
            r.target = (FlowPos::new(para, from), FlowPos::new(para, at));
            r.origins = (from..at).collect();
            r.applied = true;
        }
        cx.notify();
    }

    /// The writing OK and 適用 share: the range written (paragraph, from, to) when the history took it.
    fn write_ruby_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<(u32, usize, usize)> {
        crate::shell::chrome::font_size::commit_font_size(self, RUBY_SIZE, window, cx);
        let r = self.doc_state().and_then(|s| s.ruby.as_ref())?;
        let (target, pairs, origins, align, unify, size_pt, base_size) = (r.target, r.pairs.clone(), r.origins.clone(), r.align, r.unify, r.size_pt, r.base_style.size);
        let size = ((size_pt * 2.0).round() as u32) * 50;
        let raise = self.ruby_dialog_raise(base_size, cx).unwrap_or_else(|| ibis_doc_model::new_ruby_defaults(base_size).1);
        let font = self.ruby_dialog_fonts(cx);
        let changed = self.ruby_offset_changed(cx);
        let (para, from) = (target.0.para, target.0.offset);
        // After the pairs: a ruby is as many positions as its base, as text is (K0211 D24 A).
        let at = from + pairs.iter().map(|p| p.base.chars().count()).sum::<usize>();
        let Some(mut commands) = self.flow().and_then(|doc| {
            paired_paragraph(doc, target, &pairs, &origins, |pair| {
                let ruby = pair.ruby.trim();
                (!ruby.is_empty()).then(|| FlowRunKind::Ruby { base: pair.base.clone(), text: ruby.to_string(), size, raise, align, font: font.clone() })
            })
        }) else {
            return None;
        };
        if unify && let Some(doc) = self.flow() {
            let more = unify_commands(doc, &commands, size, changed.then(|| ibis_doc_model::ruby_offset(raise, base_size)), font.clone());
            commands.extend(more);
        }
        // The offset the user gave is the file's, in the same step as the rubies (R38, R40).
        if changed && let Some(doc) = self.flow() {
            let mut vars = doc.doc_variables.clone();
            vars.insert(OFFSET_VARIABLE.to_string(), (ibis_doc_model::ruby_offset(raise, base_size) / 100).to_string());
            if vars != doc.doc_variables {
                commands.push(FlowCommand::SetDocumentVariables(vars));
            }
        }
        let written = crate::document_values::INSERT_RUBY.run(self, commands, cx);
        if written && let Some(state) = self.doc_state_mut() {
            state.anchor = Some(FlowPos::new(para, from));
            state.caret = Some(FlowPos::new(para, at));
        }
        written.then_some((para, from, at))
    }

    /// ルビの削除: the selection's rubies taken away, their bases staying (T53).
    pub fn remove_ruby_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = self.doc_state().and_then(|s| s.ruby.as_ref()) else { return };
        let (target, pairs, origins) = (r.target, r.pairs.clone(), r.origins.clone());
        let len = pairs.iter().map(|p| p.base.chars().count()).sum::<usize>();
        let Some(commands) = self.flow().and_then(|doc| paired_paragraph(doc, target, &pairs, &origins, |_| None)) else { return };
        if crate::document_values::INSERT_RUBY.run(self, commands, cx)
            && let Some(state) = self.doc_state_mut()
        {
            state.anchor = Some(target.0);
            state.caret = Some(FlowPos::new(target.0.para, target.0.offset + len));
        }
        self.close_dialog(window, cx);
        cx.notify();
    }

    /// The lines of the menu table `items` (`edit.cut`, `edit.copy`, `edit.paste`: the common commands' words, icons and shortcuts), cut and copy
    /// disabled when nothing is selected (`selected`), paste when the clipboard has no text (K0211 R13, D5 B).
    fn ruby_menu_lines(&self, items: &[crate::shell::menu_layout::LayoutItem], selected: bool, cx: &App) -> Vec<crate::shell::chrome::MenuEntry> {
        let has_text = cx.read_from_clipboard().and_then(|i| i.text()).is_some_and(|t| !t.is_empty());
        let mut lines = self.layout_popup_entries(items);
        for line in &mut lines {
            if let crate::shell::chrome::MenuEntry::Item(item) = line {
                item.disabled = match item.id {
                    "edit.cut" | "edit.copy" => !selected,
                    "edit.paste" => !has_text,
                    _ => item.disabled,
                };
            }
        }
        lines
    }

    /// The preview's menu over pair `index`'s ruby at `position` (K0211 R13): the pair the current one (its selection kept when it already was), then
    /// 切り取り・コピー・貼り付け.
    pub fn open_ruby_text_menu(&mut self, index: usize, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = self.doc_state().and_then(|s| s.ruby.as_ref()) else { return };
        if r.current != index {
            self.choose_ruby_pair(index, window, cx);
        }
        let entries = self.ruby_text_menu(cx);
        self.open_hyperlink_context(position, entries, window, cx);
    }

    /// The lines of the menu over the current pair's ruby (K0211 R13).
    pub fn ruby_text_menu(&self, cx: &App) -> Vec<crate::shell::chrome::MenuEntry> {
        let selected = !self.ruby_selection_chars(cx).is_empty();
        self.ruby_menu_lines(crate::shell::menu_layout::RUBY_PREVIEW_RUBY_POPUP, selected, cx)
    }

    /// The preview's context menu at `position` over pair `index`, before its base character `at` (R17 分割, R18 結合).
    pub fn open_ruby_preview_menu(&mut self, index: usize, at: usize, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let entries = self.ruby_base_menu(index, at, cx);
        // The document screen's context menu, which the dialog draws over itself (`open_popup_entries`' is the slide screen's: T72 found it not drawn here).
        self.open_hyperlink_context(position, entries, window, cx);
    }

    /// The lines of the menu over pair `index`'s bases before its character `at` (its red line set): 分割, 結合, then the common copy (K0211 R12).
    pub fn ruby_base_menu(&mut self, index: usize, at: usize, cx: &App) -> Vec<crate::shell::chrome::MenuEntry> {
        let Some(r) = self.doc_state_mut().and_then(|s| s.ruby.as_mut()) else { return Vec::new() };
        let len = r.pairs.get(index).map_or(0, |p| p.base.chars().count());
        let chosen = r.chosen_pairs().filter(|(a, b)| a < b);
        let can_split = at > 0 && at < len;
        r.split_mark = can_split.then_some((index, at));
        let mut entries = vec![
            crate::shell::chrome::MenuEntry::Item(
                crate::shell::chrome::MenuItem::new("ruby-preview-split", text("docx.ruby-panel.split")).disabled(!can_split).on(move |e, w, cx| e.split_ruby_at_base(index, at, w, cx)),
            ),
            crate::shell::chrome::MenuEntry::Item(
                crate::shell::chrome::MenuItem::new("ruby-preview-join", text("docx.ruby-panel.join")).disabled(chosen.is_none()).on(|e, w, cx| e.join_ruby_pairs(w, cx)),
            ),
        ];
        let any_chosen = r.base_selected.is_some();
        entries.push(crate::shell::chrome::MenuEntry::Separator);
        entries.extend(self.ruby_menu_lines(crate::shell::menu_layout::RUBY_PREVIEW_BASE_POPUP, any_chosen, cx));
        entries
    }

    pub fn ruby_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let r = self.doc_state()?.ruby.as_ref()?;
        let (input, offset, font, unify, align, size_pt, applied) = (r.text.clone(), r.offset.clone(), r.font.clone(), r.unify, r.align, r.size_pt, r.applied);
        let weak = cx.weak_entity();
        let align_items = ALIGNMENTS
            .iter()
            .map(|(a, id)| {
                let a = *a;
                crate::shell::chrome::DropdownItem::new(text(id)).checked(a == align).on_select(Rc::new(move |e: &mut BaseEditor, _: &mut Window, cx: &mut Context<BaseEditor>| e.set_ruby_align(a, cx)))
            })
            .collect::<Vec<_>>();
        let preview = self.ruby_preview(cx);
        // K0218: the hint under the preview, its operation word the touch device's (the application's one test).
        let help = text(self.ruby_help_key());
        let ruby_field = input.clone();
        let body = v_flex()
            .gap_2()
            .p_0()
            // Ctrl+C (⌘C) in the ruby field is the dialog's copy (K0211 R11): it copies the bases chosen in the preview too. The other fields keep their own.
            .capture_action(cx.listener(move |e, _: &gpui_kit::component::input::Copy, window, cx| {
                if ruby_field.read(cx).focus_handle(cx).is_focused(window) {
                    e.copy_in_ruby_dialog(cx);
                    cx.stop_propagation();
                }
            }))
            .child(crate::shell::chrome::checkbox_row(
                "",
                [crate::shell::chrome::checkbox_button("ruby-unify", text("docx.ruby-panel.unify"), unify, false, cx.listener(move |e, _, _, cx| e.set_ruby_unify(!unify, cx)))],
            ))
            .child(crate::shell::chrome::text_field_row(
                text("docx.ruby-panel.offset"),
                crate::shell::chrome::text_field(&offset).unit("pt", px(20.)).spinner("ruby-offset", OFFSET_SPEC, cx, |_, _, _, cx| cx.notify()),
            ))
            .child(crate::shell::chrome::font_dropdown_row(text("docx.ruby-panel.font"), "ruby-font", &font, cx, |_, _, _, cx| cx.notify()))
            .child(crate::shell::chrome::font_size_row(
                text("docx.ruby-panel.size"),
                crate::shell::chrome::font_size_control(RUBY_SIZE, Some(format!("{}", size_pt).into()), weak.clone()),
            ))
            .child(crate::shell::chrome::font_width_dropdown_row(text("docx.ruby-panel.alignment"), crate::shell::chrome::Dropdown::new("ruby-align", align_label(align), align_items, &weak)))
            .child(crate::shell::chrome::text_field_row(text("docx.ruby-panel.ruby-text"), crate::shell::chrome::text_field(&input).full_width().no_select_on_focus().probe("ruby-text")))
            .child(preview) // ui-row-ok: the preview is a drawing, not an input of a row (R13)
            .child(crate::shell::chrome::panel_note(help));
        // K0221 / K0219: typed OkCloseApply (OK primary, Cancel/Close switching on `applied`, Apply normal) + Destructive remove last (D4).
        let panel_actions = crate::shell::chrome::ActionBar::ok_close_apply(
            "ruby",
            applied,
            cx.listener(|this, _, window, cx| this.apply_ruby_dialog(window, cx)),
            cx.listener(|this, _, window, cx| this.close_dialog(window, cx)),
            cx.listener(|this, _, window, cx| this.apply_ruby_dialog_keep(window, cx)),
        )
        .ok_id("ruby-apply")
        .cancel_id(if applied { "dialog-close" } else { "dialog-cancel" })
        .apply_id("ruby-apply-keep")
        .with_destructive("ruby-remove", text("docx.ruby-panel.remove-ruby"), cx.listener(|this, _, window, cx| this.remove_ruby_dialog(window, cx)));
        Some(SidebarPanel::with_footer(text("docx.ruby-panel.phonetic-guide"), body.into_any_element(), panel_actions))
    }

    /// The pairs as `FlowRunKind::Ruby` runs with the dialog's values (a pair without ruby too, its ruby empty: drawn as its base alone), for the preview.
    pub fn ruby_dialog_runs(&self, cx: &App) -> Vec<FlowRunKind> {
        let Some(r) = self.doc_state().and_then(|s| s.ruby.as_ref()) else { return Vec::new() };
        let size = ((r.size_pt * 2.0).round() as u32) * 50;
        let raise = self.ruby_dialog_raise(r.base_style.size, cx).unwrap_or_else(|| ibis_doc_model::new_ruby_defaults(r.base_style.size).1);
        let font = self.ruby_dialog_fonts(cx);
        r.pairs.iter().map(|p| FlowRunKind::Ruby { base: p.base.clone(), text: p.ruby.clone(), size, raise, align: r.align, font: font.clone() }).collect()
    }

    /// The preview's pairs laid out in points (`flow_layout::ruby_preview_items`, the page's own layout of a ruby): each pair's left, items and width, the
    /// baseline, and the scale (pixels to the point) that makes the base 48 px tall.
    pub fn ruby_preview_layout(&self, cx: &App) -> Option<RubyPreviewLayout> {
        let r = self.doc_state()?.ruby.as_ref()?;
        let style = r.base_style.clone();
        let base_pt = style.size as f32 / 100.0;
        let runs = self.ruby_dialog_runs(cx);
        let lift = runs
            .iter()
            .filter_map(|k| match k {
                FlowRunKind::Ruby { size, raise, .. } => Some(ibis_doc_model::ruby_drawn_raise(*raise) as f32 / 100.0 + *size as f32 / 100.0),
                _ => None,
            })
            .fold(0.0f32, f32::max);
        let y = lift.max(base_pt) + base_pt * 0.25;
        let color = gpui_kit::hsla(0.0, 0.0, 0.1, 1.0);
        let mut pairs = Vec::new();
        let mut x = base_pt * 0.25;
        for kind in &runs {
            let (items, width) = crate::flow_layout::ruby_preview_items(&self.resources, &style, kind, y, color);
            pairs.push((x, items, width));
            x += width;
        }
        Some(RubyPreviewLayout { pairs, baseline: y, base_pt, width: x + base_pt * 0.25, height: y + base_pt * 0.35, scale: PREVIEW_BASE_PX / base_pt })
    }

    /// The preview (R13): the pairs drawn as the page draws them, the base 48 px tall; the current pair's ruby in a thin dashed blue box with the field's
    /// caret (R15); pairs chosen by a drag over a selection's background (R18); the red line of the context menu (R17). Wider than the dialog, it scrolls
    /// across, with the wheel too.
    fn ruby_preview(&self, cx: &mut Context<Self>) -> AnyElement {
        let (Some(r), Some(layout)) = (self.doc_state().and_then(|s| s.ruby.as_ref()), self.ruby_preview_layout(cx)) else { return div().into_any_element() };
        let k = layout.scale;
        let (current, base_selected, base_offsets, split_mark, hits, scroll) = (r.current, r.base_selected.clone(), r.base_char_offsets(), r.split_mark, r.hits.clone(), r.scroll.clone());
        let base_sel_drawn = r.base_sel_drawn.clone();
        // The red line is the place the open menu's 分割 splits at: gone with the menu, chosen or not (T72: Esc left it drawn).
        let split_mark = split_mark.filter(|_| self.link_popup.is_some());
        // The translucent line under the pointer (K0211 R4), not while the menu's line is drawn.
        let hover_mark = r.hover_mark.filter(|_| split_mark.is_none());
        let selected = self.ruby_selection_chars(cx);
        let caret_chars = {
            let i = r.text.read(cx);
            let v = i.value().to_string();
            v[..i.cursor().min(v.len())].chars().count()
        };
        let caret_key = format!("ruby-preview-{current}-{caret_chars}");
        // The chrome's colours (darker in the dark appearance, T19): its primary blue for the current pair, its red for the split mark, the document's selection for the chosen pairs (they are on the paper, as the page's selection).
        let (accent, chosen_bg, mark): (Hsla, Hsla, Hsla) = (palette::rgb(crate::shell::chrome::PRIMARY_BUTTON_BG).into(), palette::doc(crate::shell::chrome::SELECTED_ROW_BG).into(), palette::rgb(RED).into());
        let (content_w, content_h) = (layout.width * k, layout.height * k);
        let base_pt = layout.base_pt;
        let laid = Rc::new(layout.pairs);
        let hits_paint = hits.clone();
        let caret_drawn = r.caret_drawn.clone();
        let (reveal, scroll_paint) = (r.reveal.clone(), scroll.clone());
        let canvas = canvas(
            move |_, _, _| {},
            move |bounds, _, window, cx| {
                let o = bounds.origin;
                let mut new_hits = Vec::new();
                let mut new_base_sel = Vec::new();
                for (i, (x0, items, width)) in laid.iter().enumerate() {
                    let left = o.x + px(x0 * k);
                    let y_base = y_base_of(items);
                    let base_box = Bounds::new(point(left, o.y + px((y_base - base_pt) * k)), size(px(width * k), px(base_pt * 1.2 * k)));
                    // Where the base's and the ruby's characters are (the base first, then its ruby), before anything is painted: the backgrounds go under the text.
                    let mut edges = Vec::new();
                    let mut ruby_edges = Vec::new();
                    let mut ruby_box = None;
                    for (n, item) in items.iter().enumerate() {
                        let crate::flow_layout::Item::Text { x, y, text, offsets, size: pt, .. } = item else { continue };
                        if n == 0 {
                            edges = offsets.iter().map(|dx| left + px((x + dx) * k)).chain(std::iter::once(left + px(width * k))).collect();
                        } else if !text.is_empty() {
                            let first = offsets.first().copied().unwrap_or(0.0);
                            let end = offsets.last().copied().unwrap_or(0.0) + pt;
                            ruby_edges = offsets.iter().map(|dx| left + px((x + dx) * k)).chain(std::iter::once(left + px((x + end) * k))).collect();
                            ruby_box = Some(Bounds::new(point(left + px((x + first) * k) - px(2.0), o.y + px((y - pt) * k) - px(2.0)), size(px((end - first) * k) + px(4.0), px(pt * 1.25 * k) + px(4.0))));
                        }
                    }
                    // A pair without ruby has the room over its base for the click (D11 A).
                    let ruby_box = ruby_box.unwrap_or_else(|| Bounds::new(point(left, o.y), size(px(width * k), base_box.origin.y - o.y)));
                    // Character-level base selection (K0211 R57, D15 B): paint only the selected characters' span in this pair.
                    if let Some(ref range) = base_selected
                        && let (Some(&p_start), Some(&p_end)) = (base_offsets.get(i), base_offsets.get(i + 1))
                    {
                        let lo = range.start.max(p_start);
                        let hi = range.end.min(p_end);
                        if lo < hi
                            && let (Some(&a), Some(&b)) = (edges.get(lo - p_start), edges.get(hi - p_start))
                        {
                            let rect = Bounds::new(point(a, base_box.origin.y), size(b - a, base_box.size.height));
                            window.paint_quad(fill(rect, chosen_bg));
                            new_base_sel.push(rect);
                        }
                    }
                    // The ruby field's selection over the current pair's ruby (K0211 R6, R7), in the colour of the chosen bases.
                    if i == current
                        && selected.start < selected.end
                        && let (Some(&a), Some(&b)) = (ruby_edges.get(selected.start), ruby_edges.get(selected.end.min(ruby_edges.len().saturating_sub(1))))
                    {
                        window.paint_quad(fill(Bounds::new(point(a, ruby_box.origin.y + px(2.0)), size(b - a, ruby_box.size.height - px(4.0))), chosen_bg));
                    }
                    for item in items {
                        let crate::flow_layout::Item::Text { x, y, text, offsets, font, size: pt, color } = item else { continue };
                        for (c, dx) in text.chars().zip(offsets.iter()) {
                            let s: SharedString = c.to_string().into();
                            let run = TextRun { len: s.len(), font: font.clone(), color: *color, background_color: None, underline: None, strikethrough: None };
                            let line = window.text_system().shape_line(s, px(pt * k), &[run], None);
                            let at = point(left + px((x + dx) * k), o.y + px(y * k) - line.ascent);
                            let _ = line.paint(at, line.ascent + line.descent, TextAlign::Left, None, window, cx);
                        }
                    }
                    if i == current {
                        dashed_box(window, ruby_box, accent);
                        caret_drawn.set(None);
                        if let Some(cx_pt) = caret_x_of(items, caret_chars)
                            && crate::shell::caret::visible(caret_key.clone(), window, cx)
                        {
                            window.paint_quad(fill(Bounds::new(point(left + px(cx_pt * k), ruby_box.origin.y + px(2.0)), size(px(1.5), ruby_box.size.height - px(4.0))), accent));
                            caret_drawn.set(Some(left + px(cx_pt * k)));
                        }
                    }
                    for (line, alpha) in [(split_mark, 1.0), (hover_mark, HOVER_MARK_ALPHA)] {
                        if let Some((p, at)) = line
                            && p == i
                            && let Some(&edge) = edges.get(at)
                        {
                            window.paint_quad(fill(Bounds::new(point(edge - px(1.0), base_box.origin.y), size(px(2.0), base_box.size.height)), mark.opacity(alpha)));
                        }
                    }
                    new_hits.push(PairHit { base: base_box, edges, ruby: ruby_box, ruby_edges });
                }
                // The current pair's ruby (its dashed frame) brought into view when it changed (R17).
                let part = new_hits.get(current).map(|h| (f32::from(h.ruby.origin.x - o.x), f32::from(h.ruby.origin.x + h.ruby.size.width - o.x)));
                reveal.borrow_mut().paint(&scroll_paint, part, window);
                *hits_paint.borrow_mut() = new_hits;
                *base_sel_drawn.borrow_mut() = new_base_sel;
            },
        )
        .w(px(content_w))
        .h(px(content_h))
        .flex_shrink_0();
        let weak = cx.weak_entity();
        let (hits_down, hits_move, hits_right) = (hits.clone(), hits.clone(), hits);
        let (w_down, w_move, w_up, w_right, w_hover) = (weak.clone(), weak.clone(), weak.clone(), weak.clone(), weak);
        let scrolled = div()
            .id("ruby-preview")
            .w_full()
            .h(px(content_h))
            .overflow_x_scroll()
            .track_scroll(&scroll)
            // A wheel turned up or down scrolls it across too (R13): the scrolling GPUI gives a box that scrolls only across.
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                let hits = hits_down.borrow().clone();
                let hit = hit_pair(&hits, event.position);
                let base_at = base_gap(&hits, event.position);
                let _ = w_down.update(cx, |e, cx| {
                    if let Some(r) = e.doc_state_mut().and_then(|s| s.ruby.as_mut()) {
                        let offsets = r.base_char_offsets();
                        r.split_mark = None;
                        r.base_selected = None;
                        r.drag_from = base_at.and_then(|(i, gap)| offsets.get(i).map(|&start| start + gap));
                        r.ruby_drag_from = None;
                    }
                    match hit {
                        // On a ruby: its pair the current one, the caret at the gap nearest the click (K0211 R5), a drag from there (R6).
                        Some((i, false)) => {
                            let gap = nearest_gap(&hits[i].ruby_edges, event.position.x);
                            if let Some(r) = e.doc_state_mut().and_then(|s| s.ruby.as_mut()) {
                                r.ruby_drag_from = Some(gap);
                            }
                            e.select_in_ruby(i, gap, gap, window, cx);
                        }
                        Some((i, true)) => e.choose_ruby_pair(i, window, cx),
                        None => {}
                    }
                    cx.notify();
                });
            })
            .on_mouse_move(move |event, window, cx| {
                let hits = hits_move.borrow().clone();
                let _ = w_move.update(cx, |e, cx| {
                    let Some(r) = e.doc_state_mut().and_then(|s| s.ruby.as_mut()) else { return };
                    if event.pressed_button != Some(MouseButton::Left) {
                        // The translucent line where 分割 would split (K0211 R4: `base_gap`, as the menu's line), only between two characters of a pair.
                        let mark = base_gap(&hits, event.position).filter(|(i, at)| *at > 0 && hits.get(*i).is_some_and(|h| *at + 1 < h.edges.len()));
                        if r.hover_mark != mark {
                            r.hover_mark = mark;
                            cx.notify();
                        }
                        return;
                    }
                    // A drag over the ruby stays in its pair (D2 A): the gap of the current pair's ruby nearest the pointer across.
                    if let Some(from) = r.ruby_drag_from {
                        let current = r.current;
                        if let Some(h) = hits.get(current) {
                            let to = nearest_gap(&h.ruby_edges, event.position.x);
                            e.select_in_ruby(current, from, to, window, cx);
                        }
                        return;
                    }
                    if let Some(from) = r.drag_from {
                        let offsets = r.base_char_offsets();
                        if let Some(to) = nearest_base_gap(&hits, &offsets, event.position.x) {
                            e.select_in_bases(from, to, cx);
                        }
                    }
                });
            })
            .on_mouse_up(MouseButton::Left, move |_, _, cx| {
                let _ = w_up.update(cx, |e, _| {
                    if let Some(r) = e.doc_state_mut().and_then(|s| s.ruby.as_mut()) {
                        r.drag_from = None;
                        r.ruby_drag_from = None;
                    }
                });
            })
            .on_hover(move |hovered, _, cx| {
                if !*hovered {
                    let _ = w_hover.update(cx, |e, cx| {
                        if let Some(r) = e.doc_state_mut().and_then(|s| s.ruby.as_mut())
                            && r.hover_mark.take().is_some()
                        {
                            cx.notify();
                        }
                    });
                }
            })
            .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                let hits = hits_right.borrow().clone();
                if let Some((i, gap)) = base_gap(&hits, event.position) {
                    let _ = w_right.update(cx, |e, cx| e.open_ruby_preview_menu(i, gap, event.position, window, cx));
                    cx.stop_propagation();
                } else if let Some((i, false)) = hit_pair(&hits, event.position) {
                    let _ = w_right.update(cx, |e, cx| e.open_ruby_text_menu(i, event.position, window, cx));
                    cx.stop_propagation();
                }
            })
            .child(canvas);
        // The scroll bar under the pairs (K0211 R16: the shared bar, drawn while the pairs are wider than the box, in the room under them, not over them).
        div()
            .relative()
            .w_full()
            .h(px(content_h + 2.0 + PREVIEW_BAR_ROOM))
            .border_1()
            .border_color(palette::rgb(crate::shell::chrome::BORDER))
            .bg(palette::doc(0xffffff)) // the paper, as the page
            .child(scrolled)
            .child(crate::shell::chrome::horizontal_scrollbar_overlay("ruby-preview-scrollbar", scroll))
            .into_any_element()
    }
}

/// The room under the preview's pairs for its scroll bar (the shared bar's 10 px, `chrome::scrollbar::BAR_ACROSS`, and a little air).
const PREVIEW_BAR_ROOM: f32 = 12.0;

/// The preview laid out in points (see `ruby_preview_layout`).
pub struct RubyPreviewLayout {
    /// Each pair's left, its items (the base first, then its ruby) and its base's width.
    pub pairs: Vec<(f32, Vec<crate::flow_layout::Item>, f32)>,
    pub baseline: f32,
    pub base_pt: f32,
    pub width: f32,
    pub height: f32,
    /// Pixels to the point.
    pub scale: f32,
}

/// The baseline of a pair's base (its first item).
fn y_base_of(items: &[crate::flow_layout::Item]) -> f32 {
    match items.first() {
        Some(crate::flow_layout::Item::Text { y, .. }) => *y,
        _ => 0.0,
    }
}

/// Where the caret `at` characters into the ruby is (points from the pair's left), from the ruby's item; the base's left for an empty ruby.
fn caret_x_of(items: &[crate::flow_layout::Item], at: usize) -> Option<f32> {
    match items.get(1) {
        Some(crate::flow_layout::Item::Text { x, offsets, size, text, .. }) => {
            let n = text.chars().count();
            if at < n { offsets.get(at).map(|dx| x + dx) } else { offsets.last().map(|dx| x + dx + size) }
        }
        _ => items.first().map(|_| 0.0),
    }
}

/// A thin dashed rectangle (R15: the current pair's ruby).
fn dashed_box(window: &mut Window, b: Bounds<Pixels>, color: Hsla) {
    let (dash, gap, t) = (px(3.0), px(2.0), px(1.0));
    let (right, bottom) = (b.origin.x + b.size.width, b.origin.y + b.size.height);
    let mut x = b.origin.x;
    while x < right {
        let w = dash.min(right - x);
        window.paint_quad(fill(Bounds::new(point(x, b.origin.y), size(w, t)), color));
        window.paint_quad(fill(Bounds::new(point(x, bottom - t), size(w, t)), color));
        x += dash + gap;
    }
    let mut y = b.origin.y;
    while y < bottom {
        let h = dash.min(bottom - y);
        window.paint_quad(fill(Bounds::new(point(b.origin.x, y), size(t, h)), color));
        window.paint_quad(fill(Bounds::new(point(right - t, y), size(t, h)), color));
        y += dash + gap;
    }
}

/// The pair under `p` and whether it is over its base (else over its ruby).
pub fn hit_pair(hits: &[PairHit], p: Point<Pixels>) -> Option<(usize, bool)> {
    hits.iter().enumerate().find_map(|(i, h)| {
        if h.base.contains(&p) {
            Some((i, true))
        } else if h.ruby.contains(&p) {
            Some((i, false))
        } else {
            None
        }
    })
}

/// The opacity of the line under the pointer (K0211 R4: "半透明"), the menu's line being opaque.
const HOVER_MARK_ALPHA: f32 = 0.4;

/// The gap among `edges` (each character's left edge and the end) nearest to `x` across: 0 is before the first character; 0 with no edges.
pub fn nearest_gap(edges: &[Pixels], x: Pixels) -> usize {
    edges.iter().enumerate().min_by(|(_, a), (_, b)| f32::from((**a - x).abs()).total_cmp(&f32::from((**b - x).abs()))).map_or(0, |(n, _)| n)
}

/// The pair whose base is under `p` and the gap between its characters nearest to `p` (0 is before its first character).
pub fn base_gap(hits: &[PairHit], p: Point<Pixels>) -> Option<(usize, usize)> {
    let (i, h) = hits.iter().enumerate().find(|(_, h)| h.base.contains(&p))?;
    (!h.edges.is_empty()).then(|| (i, nearest_gap(&h.edges, p.x)))
}

/// The concatenated base character gap nearest to horizontal position `x` across all pairs (K0211 R57: drag over bases across pairs).
pub fn nearest_base_gap(hits: &[PairHit], offsets: &[usize], x: Pixels) -> Option<usize> {
    hits.iter()
        .enumerate()
        .flat_map(|(i, h)| {
            let start = offsets.get(i).copied().unwrap_or(0);
            h.edges.iter().enumerate().map(move |(gap, &edge)| (start + gap, f32::from((edge - x).abs())))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(pos, _)| pos)
}

/// With 「書類全体で統一」 on (R6, D4 A): the paragraphs of the whole document (the body, its tables, the headers, footers, notes and comments) that have a
/// ruby, written again with `size`, the オフセット `offset` (hundredths of a point; `None`: the field was not changed, each ruby keeps its own: K0211 D16 A) and
/// `font` on each ruby (its text and alignment kept), after `selection` (the dialog's own commands) is done. A ruby over a base of another size keeps the
/// same オフセット: its raise is the one the offset gives over its own base.
fn unify_commands(doc: &FlowDocument, selection: &[FlowCommand], size: u32, offset: Option<i32>, font: Option<RubyFonts>) -> Vec<FlowCommand> {
    let mut after = doc.clone();
    for c in selection {
        if ibis_doc_model::flow_command::apply_to(&mut after, c.clone()).is_err() {
            return Vec::new();
        }
    }
    let mut commands = Vec::new();
    for p in ibis_doc_model::flow_command::all_paragraphs_everywhere(&after) {
        if !p.runs.iter().any(|r| matches!(r.kind, FlowRunKind::Ruby { .. })) {
            continue;
        }
        let mut q = p.clone();
        let mut changed = false;
        for run in &mut q.runs {
            let own_base = run.style.size;
            if let FlowRunKind::Ruby { size: s, raise: r, font: f, .. } = &mut run.kind {
                let r_new = offset.map_or(*r, |offset| ibis_doc_model::ruby_raise_for_offset(offset, own_base));
                if *s != size || *r != r_new || *f != font {
                    *s = size;
                    *r = r_new;
                    *f = font.clone();
                    changed = true;
                }
            }
        }
        if changed && let Some((container, index)) = ibis_doc_model::flow_command::locate(&after, p.id) {
            commands.push(FlowCommand::ReplaceBlockRange { container, index, remove: 1, blocks: vec![Block::Paragraph(q)] });
        }
    }
    commands
}

/// The commands that write `pairs` over `target` of its paragraph: a pair is the ruby `kind` gives it, or its base as plain text (`None`), with the
/// formatting of the run its first base character was in (`origins`), the rest of the paragraph as it was.
fn paired_paragraph(doc: &FlowDocument, target: (FlowPos, FlowPos), pairs: &[RubyPair], origins: &[usize], kind: impl Fn(&RubyPair) -> Option<FlowRunKind>) -> Option<Vec<FlowCommand>> {
    let p = ibis_doc_model::flow_command::paragraph(doc, target.0.para)?;
    let (container, index) = ibis_doc_model::flow_command::locate(doc, p.id)?;
    let mut q = FlowParagraph { runs: p.runs_before(target.0.offset), ..p.clone() };
    let mut c = 0;
    for pair in pairs {
        let (format, char_style, style) = p.format_at(origins.get(c).copied().unwrap_or(target.0.offset) + 1);
        let kind = kind(pair).unwrap_or_else(|| FlowRunKind::Text(pair.base.clone()));
        q.runs.push(FlowRun { kind, style, format, char_style, link: None, revision: None, show_field_code: false, field_locked: false, control: None });
        c += pair.base.chars().count();
    }
    q.runs.extend(p.runs_after(target.1.offset));
    q.normalize();
    Some(vec![FlowCommand::ReplaceBlockRange { container, index, remove: 1, blocks: vec![Block::Paragraph(q)] }])
}
