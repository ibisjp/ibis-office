// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The panels the fix担当 adds to the document editor, kept in one field of
//! its state (`State::helper`): ページ設定 for now.
//!
//! 表示形式 > ページ設定 > ページ設定… (Word's ページ設定 dialog): the caret's
//! section's margins (top, bottom, left or inside, right or outside),
//! とじしろ and its place (left or top), 見開きページ, the header's and
//! footer's distance from the edges, the paper's width and height, and the
//! body's vertical alignment, in millimetres.
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::component::button::{ButtonVariants as _};
use crate::shell::chrome::checkbox_button;
use gpui_kit::component::input::InputState;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::*;

use crate::shell::chrome::{SidebarPanel, radio_button};
use crate::shell::editor::BaseEditor;
use crate::shell::i18n::text;
use crate::ext::*;

#[derive(Default)]
pub struct HelpPanels {
    pub page_setup: Option<super::page_setup::PageSetupPanel>,
    pub(crate) notes: Option<NotesPanel>,
    pub(crate) bookmarks: Option<BookmarkPanel>,
    pub(crate) watermark: Option<WatermarkPanel>,
    pub(crate) new_style: Option<super::style_new::NewStylePanel>,
    pub word_count: Option<WordCountPanel>,
    pub field: Option<FieldPanel>,
    pub caption: Option<CaptionPanel>,
    pub(crate) properties: Option<DocPropertiesPanel>,
    pub(crate) cross_reference: Option<CrossReferencePanel>,
    pub(crate) update_toc: Option<UpdateTocPanel>,
    pub(crate) user_info: Option<UserInfoPanel>,
    pub(crate) kinsoku: Option<super::kinsoku_panel::KinsokuPanel>,
    pub(crate) go_to: Option<super::goto::GoToPanel>,
    pub(crate) spelling: Option<super::spelling_panel::SpellPanel>,
    /// データの編集 of a chart inserted in the document: the panel and where the chart is.
    pub(crate) chart: Option<(crate::shell::chart_panel::ChartPanel, ibis_doc_model::FlowPos)>,
    /// The grid of that chart's data (the spreadsheet screen's editor, grid only).
    pub(crate) chart_data: Option<crate::shell::chart_data::DataWindow>,
}

/// 挿入 > 目次 > 目次の更新… (Word's 目次の更新 Update Table of Contents dialog):
/// ページ番号だけを更新するか、目次全体を更新するかを選択。
pub(crate) struct UpdateTocPanel {
    pub(crate) kind: UpdateTocKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum UpdateTocKind {
    /// ページ番号だけを更新する (Update page numbers only)
    #[default]
    PageNumbersOnly,
    /// 目次をすべて更新する (Update entire table)
    EntireTable,
}

/// 挿入 > 図表番号… (Word's 図表番号 dialog):
/// ラベル選択・新規ラベル、番号書式、ラベル除外、キャプション文字列の入力。
pub struct CaptionPanel {
    pub(crate) custom_label: bool,
    pub label: Entity<InputState>,
    pub text: Entity<InputState>,
    pub format: ibis_doc_model::CaptionNumberFormat,
    pub exclude_label: bool,
    /// 章番号を含める: the heading level and the separator (an index of [`CAPTION_SEPARATORS`]).
    pub(crate) chapter: Option<(u32, usize)>,
    pub presets: Vec<String>,
    pub(crate) message: String,
    pub(crate) ui: std::rc::Rc<std::cell::RefCell<std::collections::BTreeMap<String, Bounds<Pixels>>>>,
}

/// The separators after the chapter number: Word's ハイフン・ピリオド・コロン・長いダッシュ・短いダッシュ.
pub(crate) const CAPTION_SEPARATORS: [(&str, &str); 5] = [("_docx.hyphen", "-"), ("_docx.period", "."), ("_docx.colon", ":"), ("_docx.em-dash", "\u{2014}"), ("_docx.en-dash", "\u{2013}")];

pub(crate) const CAPTION_FORMATS: [(ibis_doc_model::CaptionNumberFormat, &str); 5] = [
    (ibis_doc_model::CaptionNumberFormat::Arabic, "1, 2, 3, …"),
    (ibis_doc_model::CaptionNumberFormat::UpperRoman, "I, II, III, …"),
    (ibis_doc_model::CaptionNumberFormat::LowerRoman, "i, ii, iii, …"),
    (ibis_doc_model::CaptionNumberFormat::UpperLetter, "A, B, C, …"),
    (ibis_doc_model::CaptionNumberFormat::LowerLetter, "a, b, c, …"),
];

/// 挿入 > フィールド… / フィールドの編集… (Word's フィールド dialog):
/// プリセットの選択、コード入力、挿入または更新。
pub struct FieldPanel {
    pub list_scroll: ScrollHandle,
    pub query: Entity<InputState>,
    _query_subscription: Subscription,
    pub code: Entity<InputState>,
    pub is_edit: bool,
    pub(crate) target_pos: ibis_doc_model::FlowPos,
    pub(crate) message: String,
    pub(crate) ui: std::rc::Rc<std::cell::RefCell<std::collections::BTreeMap<String, Bounds<Pixels>>>>,
}

pub(crate) const FIELD_PRESETS: [(&str, &str); 37] = [
    ("PAGE", "docx.field.page"),
    ("NUMPAGES", "docx.field.numpages"),
    ("DATE", "docx.field.date"),
    ("TIME", "docx.field.time"),
    ("CREATEDATE", "docx.field.createdate"),
    ("SAVEDATE", "docx.field.savedate"),
    ("FILENAME", "docx.field.filename"),
    ("FILESIZE \\k", "docx.field.filesize"),
    ("DOCVARIABLE \"VariableName\"", "docx.field.docvariable"),
    ("USERNAME", "docx.field.username"),
    ("USERINITIALS", "docx.field.userinitials"),
    ("QUOTE \"Text\"", "docx.field.quote"),
    ("SYMBOL 65", "docx.field.symbol"),
    ("SET Bookmark \"Text\"", "docx.field.set"),
    ("ASK Bookmark \"Prompt\" \\d \"Default\"", "docx.field.ask"),
    ("FILLIN \"Prompt\" \\d \"Default\"", "docx.field.fillin"),
    ("HYPERLINK \"https://www.example.com\"", "docx.field.hyperlink"),
    ("TEMPLATE", "docx.field.template"),
    ("ADVANCE \\d 5", "docx.field.advance"),
    ("INFO Author", "docx.field.info"),
    ("= { PAGE } + 1", "docx.field.nested-page-calc"),
    ("AUTHOR", "docx.field.author"),
    ("TITLE", "docx.field.title"),
    ("SUBJECT", "docx.field.subject"),
    ("DOCPROPERTY \"Author\"", "docx.field.docprop-author"),
    ("DOCPROPERTY \"Title\"", "docx.field.docprop-title"),
    ("_docx.caption-seq-figure", "docx.field.seq-figure"),
    ("LISTNUM Numbering_Default \\l 1", "docx.field.listnum"),
    ("AUTONUM", "docx.field.autonum"),
    ("AUTONUMOUT", "docx.field.autonumout"),
    ("PAGEREF", "docx.field.pageref"),
    ("NOTEREF", "docx.field.noteref"),
    ("STYLEREF \"Heading 1\"", "_docx.heading-reference-heading-1"),
    ("IF 1 = 1 \"True\" \"False\"", "docx.field.if"),
    ("COMPARE 1 = 1", "docx.field.compare"),
    ("TOC \\o \"1-3\" \\h \\z \\u", "docx.field.toc"),
    ("TOC \\o \"1-3\" \\t \"Custom,1\" \\h \\z", "docx.field.toc-custom"),
];

/// デザイン > 透かし… (Word's ユーザー設定の透かし, its テキスト): the text
/// (or one of Word's), the font, the colour, 半透明 and the layout.
pub(crate) struct WatermarkPanel {
    pub custom_text: bool,
    pub(crate) text: Entity<InputState>,
    pub(crate) font: Entity<InputState>,
    pub(crate) color: u32,
    pub(crate) semitransparent: bool,
    pub(crate) diagonal: bool,
    pub(crate) applied: bool,
    pub(crate) ui: std::rc::Rc<std::cell::RefCell<std::collections::BTreeMap<String, Bounds<Pixels>>>>,
}

/// Word's texts for a watermark.
const WATERMARK_TEXTS: [&str; 6] = ["fix.help-panels.confidential", "fix.help-panels.do-not-copy", "fix.help-panels.asap", "fix.help-panels.draft", "fix.help-panels.sample", "fix.help-panels.urgent"];
/// The colours offered: (name, RGB).
const WATERMARK_COLORS: [(&str, u32); 5] = [("fix.help-panels.silver", 0xC0C0C0), ("_shell.gray", 0x808080), ("_shell.black", 0x000000), ("_shell.red", 0xFF0000), ("_shell.blue", 0x0070C0)];

/// 挿入 > ブックマーク… (Word's dialog): a name to add at the caret's
/// paragraph, the document's bookmarks (the hidden ones, `_Toc…`, if
/// asked) to jump to or delete.
pub(crate) struct BookmarkPanel {
    pub(crate) name: Entity<InputState>,
    pub(crate) hidden: bool,
    /// The bookmark chosen in the list.
    pub(crate) chosen: Option<String>,
    pub(crate) message: String,
    pub(crate) ui: std::rc::Rc<std::cell::RefCell<std::collections::BTreeMap<String, Bounds<Pixels>>>>,
}

/// Whether `name` is a bookmark's name as Word takes one: a letter first,
/// then letters, digits and `_`, at most 40 characters.
pub(crate) fn bookmark_name_ok(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(char::is_alphabetic) && name.chars().count() <= 40 && name.chars().all(|c| c.is_alphanumeric() || c == '_')
}

/// The document's bookmarks: (name, paragraph), in the order of the body.
fn bookmarks(doc: &ibis_doc_model::FlowDocument) -> Vec<(String, u32)> {
    // limit-ok: tables nest at most ibis_doc_model::MAX_TABLE_NESTING (64) levels in a document that is read or made, so this walk of cells inside cells is at most that deep
    fn walk(blocks: &[ibis_doc_model::Block], out: &mut Vec<(String, u32)>) {
        for b in blocks {
            match b {
                ibis_doc_model::Block::Paragraph(p) => out.extend(p.bookmarks.iter().map(|n| (n.clone(), p.id))),
                ibis_doc_model::Block::Table(t) => t.rows.iter().flat_map(|r| &r.cells).for_each(|c| walk(&c.blocks, out)),
            }
        }
    }
    let mut out = Vec::new();
    walk(&doc.body, &mut out);
    out
}

/// 脚注と文末脚注 (Word's dialog): which kind, where, the numbers' format,
/// the first number and when they start again; for the whole document.
pub(crate) struct NotesPanel {
    pub(crate) endnotes: bool,
    pub(crate) footnotes: ibis_doc_model::NoteSettings,
    pub(crate) endnote_settings: ibis_doc_model::NoteSettings,
    pub(crate) start: Entity<InputState>,
    pub(crate) message: String,
    pub(crate) applied: bool,
    pub(crate) ui: std::rc::Rc<std::cell::RefCell<std::collections::BTreeMap<String, Bounds<Pixels>>>>,
}

const FORMAT_NAMES: [&str; 8] = ["1, 2, 3, …", "I, II, III, …", "i, ii, iii, …", "A, B, C, …", "a, b, c, …", "*, †, ‡, §, …", "①, ②, ③, …", "１, ２, ３, …"]; // i18n-ok（番号書式の見本（全角数字の見本）。迷った：英語の画面でも同じ見本のまま。訳さない）


#[ibis_office_macros::editor_ext(HelpPanelsExt2)]
impl BaseEditor {
    pub fn open_notes_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(s)=self.doc_state_mut(){s.tab_edit=None;}
        let Some(page) = self.caret_page() else { return };
        let start = cx.new(|cx| InputState::new(window, cx));
        let first = page.footnotes.start.to_string();
        start.update(cx, |i, cx| i.set_value(first, window, cx));
        let panel = NotesPanel { endnotes: false, footnotes: page.footnotes, endnote_settings: page.endnotes, start, message: String::new(), applied: false, ui: Default::default() };
        if let Some(s) = self.doc_state_mut() {
            s.find = None;
            s.link = None;
            s.style_edit = None;
            s.font_edit = None;
            s.color_edit = None;
            s.paragraph_edit = None;
            s.picture_edit = None;
            s.table_size = None;
            s.comments = None;
            s.ruby = None;
            s.text_box = None;
            s.merge = None;
            s.helper = HelpPanels::default();
            s.helper.notes = Some(panel);
        }
        self.sidebar_open = true;
        cx.notify();
    }

    /// The panel's settings for the kind shown, set by `edit`.
    pub(crate) fn edit_notes_panel(&mut self, edit: impl FnOnce(&mut ibis_doc_model::NoteSettings), window: &mut Window, cx: &mut Context<Self>) {
        if let Some(p) = self.doc_state_mut().and_then(|s| s.helper.notes.as_mut()) {
            let set = if p.endnotes { &mut p.endnote_settings } else { &mut p.footnotes };
            edit(set);
        }
        let _ = window;
        cx.notify();
    }

    /// Switch the panel between footnotes and endnotes (its first number
    /// shown for the kind).
    fn switch_notes_panel(&mut self, endnotes: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.doc_state_mut().and_then(|s| s.helper.notes.as_mut()) else { return };
        p.endnotes = endnotes;
        let start = (if endnotes { p.endnote_settings.start } else { p.footnotes.start }).to_string();
        let field = p.start.clone();
        field.update(cx, |i, cx| i.set_value(start, window, cx));
        cx.notify();
    }

    /// OK: apply if changed (D3) and close.
    pub(crate) fn apply_notes_panel_ok(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.apply_notes_panel_impl(cx) {
            self.close_dialog(window, cx);
        }
    }

    /// 適用: the settings for every section (Word's 文書全体), keeping the dialog open.
    pub(crate) fn apply_notes_panel(&mut self, cx: &mut Context<Self>) {
        self.apply_notes_panel_impl(cx);
    }

    fn apply_notes_panel_impl(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(p) = self.doc_state().and_then(|s| s.helper.notes.as_ref()) else { return false };
        let Ok(start) = p.start.read(cx).value().trim().parse::<u32>() else {
            self.notes_message(text("fix.help-panels.enter-whole-number-1-more"), cx);
            return false;
        };
        if start == 0 {
            self.notes_message(text("fix.help-panels.enter-whole-number-1-more"), cx);
            return false;
        }
        let (mut foot, mut end) = (p.footnotes, p.endnote_settings);
        if p.endnotes {
            end.start = start;
        } else {
            foot.start = start;
        }
        let Some(doc) = self.flow() else { return false };
        let orig = ibis_doc_model::flow_command::section_state(doc, &ibis_doc_model::flow_command::section_paragraphs(doc));
        let mut state = orig.clone();
        state.page.footnotes = foot;
        state.page.endnotes = end;
        for (_, _, setup) in state.breaks.iter_mut() {
            if let Some(setup) = setup {
                let setup = std::sync::Arc::make_mut(setup);
                setup.page.footnotes = foot;
                setup.page.endnotes = end;
            }
        }
        // D3: skip adding an undo step if section note settings already match the document.
        if state != orig {
            self.run_flow(vec![ibis_doc_model::FlowCommand::SetSections { state: Box::new(state) }], cx);
            if let Some(p) = self.doc_state_mut().and_then(|s| s.helper.notes.as_mut()) {
                p.applied = true;
            }
            self.notes_message(text("fix.help-panels.footnote-endnote-settings-changed"), cx);
        }
        true
    }

    fn notes_message(&mut self, message: SharedString, cx: &mut Context<Self>) {
        if let Some(p) = self.doc_state_mut().and_then(|s| s.helper.notes.as_mut()) {
            p.message = message.to_string();
        }
        cx.notify();
    }

    pub fn notes_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        use ibis_doc_model::{NoteFormat, NotePosition, NoteRestart};
        let p = self.doc_state()?.helper.notes.as_ref()?;
        let set = if p.endnotes { p.endnote_settings } else { p.footnotes };
        let mark = |id: &str, child: AnyElement| {
            let ui = p.ui.clone();
            let id = id.to_string();
            div()
                .relative()
                .child(child)
                .child(canvas(|_, _, _| {}, move |bounds, _, _, _| {
                    ui.borrow_mut().insert(id.clone(), bounds);
                }).absolute().top_0().left_0().size_full())
                .into_any_element()
        };
        let radio = |id: String, on: bool, label: &str, f: Box<dyn Fn(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>)>| {
            let f = std::rc::Rc::new(f);
            mark(
                &id,
                crate::shell::chrome::radio_button(SharedString::from(id.clone()), on, false, text(label),
                    cx.listener(move |this, _, window, cx| f(this, window, cx)))
                    .into_any_element(),
            )
        };
        let formats: Vec<AnyElement> = (NoteFormat::ALL.iter().enumerate()).into_iter().map(|(i,&format)| {
            (crate::shell::chrome::radio_button(("notes-format",i),set.format==format,false,FORMAT_NAMES[i],cx.listener(move|e,_,w,cx|e.edit_notes_panel(|s|s.format=format,w,cx)))).into_any_element()}).collect();
        let positions: Vec<(NotePosition, &str)> = if p.endnotes {
            vec![(NotePosition::SectionEnd, "fix.help-panels.end-section"), (NotePosition::DocumentEnd, "fix.help-panels.end-document")]
        } else {
            vec![(NotePosition::PageBottom, "fix.help-panels.bottom-page"), (NotePosition::BeneathText, "fix.help-panels.below-text")]
        };
        let mut body = v_flex()
            .gap_2()
            .px(px(18.))
            .py(px(8.))
            .p_0().children((!p.message.is_empty()).then(||div().text_sm().child(SharedString::from(p.message.clone()))))

            .child(
                crate::shell::chrome::radio_group_row("", vec![(radio("kind-foot".into(), !p.endnotes, "fix.goto.footnote", Box::new(|this, w, cx| this.switch_notes_panel(false, w, cx)))).into_any_element(), (radio("kind-end".into(), p.endnotes, "fix.goto.endnote", Box::new(|this, w, cx| this.switch_notes_panel(true, w, cx)))).into_any_element()]),
            )
            .child(div().text_sm().child(text("fix.help-panels.location")));
        let places: Vec<AnyElement> = (positions.into_iter().enumerate()).into_iter().map(|(i, (position, label))| {
            (radio(format!("pos-{i}"), set.position == position, label, Box::new(move |this, w, cx| this.edit_notes_panel(|s| s.position = position, w, cx)))).into_any_element()}).collect();
        body = body
            .child(crate::shell::chrome::radio_group_row("", places))
            .child(h_flex().items_center().gap_2().child(div().w(px(92.)).text_sm().child(text("fix.help-panels.number-format"))).child(div().flex_1().min_w_0().child(crate::shell::chrome::radio_group_row("", formats))))
            // The first note number: applied by the panel's button, so ▲▼ only change the number.
            // (In an h_flex the mark is as wide as the field and its ▲▼, not the row's whole control column: a press at the mark's middle is on the field.)
            .child(crate::shell::chrome::control_row(text("fix.help-panels.start"), h_flex().child(mark("start", crate::shell::chrome::text_field(&p.start).spinner("notes-start", crate::shell::chrome::SpinnerSpec::new(1.0, 5).range(1.0, 32767.0).integer_only(), cx, |_, _, _, _| {}).into_any_element()))))
            .child(div().text_sm().child(text("fix.help-panels.numbering")));
        let restarts: Vec<AnyElement> = ([(NoteRestart::Continuous, "fix.help-panels.continuous"), (NoteRestart::EachSection, "fix.help-panels.restart-each-section"), (NoteRestart::EachPage, "fix.help-panels.restart-each-page")].into_iter().enumerate()).into_iter().map(|(i, (restart, label))| {
            (radio(format!("restart-{i}"), set.restart == restart, label, Box::new(move |this, w, cx| this.edit_notes_panel(|s| s.restart = restart, w, cx)))).into_any_element()}).collect();
        body = body.child(crate::shell::chrome::radio_group_row("", restarts));
        let applied = p.applied;
        let ui_apply = p.ui.clone();
        let footer = crate::shell::chrome::ActionBar::ok_close_apply(
            "notes",
            applied,
            cx.listener(|this, _, window, cx| this.apply_notes_panel_ok(window, cx)),
            cx.listener(|this, _, window, cx| this.close_dialog(window, cx)),
            cx.listener(|this, _, _, cx| this.apply_notes_panel(cx)),
        )
        .ok_id("notes-apply")
        .cancel_id(if applied { "dialog-close" } else { "dialog-cancel" })
        .apply_id("notes-apply-keep")
        .on_bounds_for("notes-apply", move |b, _, _| {
            ui_apply.borrow_mut().insert("apply".to_string(), b);
        });
        Some(SidebarPanel::with_footer("fix.help-panels.footnote-endnote", body.into_any_element(), footer))
    }
}

#[ibis_office_macros::editor_ext(HelpPanelsExt3)]
impl BaseEditor {
    pub fn open_bookmark_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(s)=self.doc_state_mut(){s.tab_edit=None;}
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(text("fix.help-panels.bookmark-name")));
        name.update(cx, |i, cx| i.focus(window, cx));
        let panel = BookmarkPanel { name, hidden: false, chosen: None, message: String::new(), ui: Default::default() };
        if let Some(s) = self.doc_state_mut() {
            s.find = None;
            s.link = None;
            s.style_edit = None;
            s.font_edit = None;
            s.color_edit = None;
            s.paragraph_edit = None;
            s.picture_edit = None;
            s.table_size = None;
            s.comments = None;
            s.ruby = None;
            s.text_box = None;
            s.merge = None;
            s.helper = HelpPanels::default();
            s.helper.bookmarks = Some(panel);
        }
        self.sidebar_open = true;
        cx.notify();
    }

    fn bookmark_message(&mut self, message: SharedString, cx: &mut Context<Self>) {
        if let Some(p) = self.doc_state_mut().and_then(|s| s.helper.bookmarks.as_mut()) {
            p.message = message.to_string();
        }
        cx.notify();
    }

    /// 追加: the name at the caret's paragraph (moved there if another has it).
    pub(crate) fn add_bookmark(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.doc_state().and_then(|s| s.helper.bookmarks.as_ref()) else { return };
        let name = p.name.read(cx).value().trim().to_string();
        if !bookmark_name_ok(&name) {
            return self.bookmark_message(text("fix.help-panels.bookmark-name-must-begin-letter"), cx);
        }
        let (Some((start, _)), Some(doc)) = (self.ordered_selection(), self.flow()) else { return };
        let mut commands = Vec::new();
        for (n, para) in bookmarks(doc) {
            if n == name && para != start.para {
                commands.push(ibis_doc_model::FlowCommand::SetParagraphFormat { first: para, last: para, change: ibis_doc_model::ParaChange::DeleteBookmark(name.clone()) });
            }
        }
        commands.push(ibis_doc_model::FlowCommand::SetParagraphFormat { first: start.para, last: start.para, change: ibis_doc_model::ParaChange::AddBookmark(name.clone()) });
        self.run_flow(commands, cx);
        if let Some(p) = self.doc_state_mut().and_then(|s| s.helper.bookmarks.as_mut()) {
            p.chosen = Some(name);
        }
        self.bookmark_message(text("fix.help-panels.bookmark-added"), cx);
    }

    /// 削除: the chosen bookmark taken off.
    pub(crate) fn delete_bookmark(&mut self, cx: &mut Context<Self>) {
        let Some(name) = self.doc_state().and_then(|s| s.helper.bookmarks.as_ref()).and_then(|p| p.chosen.clone()) else { return };
        let Some(doc) = self.flow() else { return };
        let commands: Vec<_> = bookmarks(doc).into_iter().filter(|(n, _)| *n == name).map(|(_, para)| ibis_doc_model::FlowCommand::SetParagraphFormat { first: para, last: para, change: ibis_doc_model::ParaChange::DeleteBookmark(name.clone()) }).collect();
        if commands.is_empty() {
            return;
        }
        self.run_flow(commands, cx);
        if let Some(p) = self.doc_state_mut().and_then(|s| s.helper.bookmarks.as_mut()) {
            p.chosen = None;
        }
        self.bookmark_message(text("fix.help-panels.bookmark-deleted"), cx);
    }

    /// ジャンプ: the caret to the chosen bookmark's paragraph.
    pub(crate) fn jump_to_bookmark(&mut self, cx: &mut Context<Self>) {
        let Some(name) = self.doc_state().and_then(|s| s.helper.bookmarks.as_ref()).and_then(|p| p.chosen.clone()) else { return };
        let Some(para) = self.flow().and_then(|d| bookmarks(d).into_iter().find(|(n, _)| *n == name).map(|(_, p)| p)) else { return };
        self.set_caret(ibis_doc_model::FlowPos::new(para, 0), false, cx);
        self.scroll_to_caret(cx);
        cx.notify();
    }

    pub fn bookmark_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let p = self.doc_state()?.helper.bookmarks.as_ref()?;
        let all = self.flow().map(|d| bookmarks(d)).unwrap_or_default();
        let mark = |id: &str, child: AnyElement| {
            let ui = p.ui.clone();
            let id = id.to_string();
            div()
                .relative()
                .child(child)
                .child(canvas(|_, _, _| {}, move |bounds, _, _, _| {
                    ui.borrow_mut().insert(id.clone(), bounds);
                }).absolute().top_0().left_0().size_full())
                .into_any_element()
        };
        let mark_action = |id: &str, action: crate::shell::chrome::ActionDefinition| {
            let ui = p.ui.clone();
            let id = id.to_string();
            action.on_bounds(move |bounds, _, _| {
                    ui.borrow_mut().insert(id.clone(), bounds);
                })
        };
        let mut body = v_flex()
            .gap_2()
            .px(px(18.))
            .py(px(8.))
            .p_0().child(crate::shell::chrome::control_row(text("fix.help-panels.bookmark-name"), mark("name", crate::shell::chrome::text_field(&p.name).full_width().into_any_element())))
            .children((!p.message.is_empty()).then(||div().text_sm().child(SharedString::from(p.message.clone()))))

            .child(crate::shell::chrome::checkbox_row("", [mark(
                "hidden",
                checkbox_button("bookmark-hidden", text("fix.help-panels.hidden-bookmarks"), p.hidden, false,
                    cx.listener(|this, _, _, cx| {
                        if let Some(p) = this.doc_state_mut().and_then(|s| s.helper.bookmarks.as_mut()) {
                            p.hidden = !p.hidden;
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
            )]));
        for (name, _) in all.into_iter().filter(|(n, _)| p.hidden || !n.starts_with('_')) {
            let on = p.chosen.as_deref() == Some(name.as_str());
            let n2 = name.clone();
            body = body.child(mark(
                &format!("item-{name}"),
                crate::shell::chrome::action_button(SharedString::from(format!("bookmark-item-{name}")))
                    .small()

                    .label(format!("{} {name}", if on { "▸" } else { " " }))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(p) = this.doc_state_mut().and_then(|s| s.helper.bookmarks.as_mut()) {
                            p.chosen = Some(n2.clone());
                            let field = p.name.clone();
                            let n3 = n2.clone();
                            field.update(cx, |i, cx| i.set_value(n3, window, cx));
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
            ));
        }
        let footer = crate::shell::chrome::action_bar()
                    .action(mark_action("add", crate::shell::chrome::ActionDefinition::new("bookmark-add", text("fix.common.add"), crate::shell::chrome::ActionButtonKind::Primary).on_click(cx.listener(|this, _, _, cx| this.add_bookmark(cx)))))
                    .action(mark_action("jump", crate::shell::chrome::ActionDefinition::new("bookmark-jump", text("_xlsx.go-to"), crate::shell::chrome::ActionButtonKind::Normal).on_click(cx.listener(|this, _, _, cx| this.jump_to_bookmark(cx)))))
            .action(crate::shell::chrome::dialog_cancel_definition(cx))
                    .action(mark_action("delete", crate::shell::chrome::ActionDefinition::new("bookmark-delete", text("_shell.delete"), crate::shell::chrome::ActionButtonKind::Destructive).on_click(cx.listener(|this, _, _, cx| this.delete_bookmark(cx)))));
        Some(SidebarPanel::with_footer("fix.help-panels.bookmark", body.into_any_element(), footer))
    }
}

#[ibis_office_macros::editor_ext(HelpPanelsExt4)]
impl BaseEditor {
    pub fn open_watermark_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(s)=self.doc_state_mut(){s.tab_edit=None;}
        let current = self.flow().and_then(|d| d.watermark.clone());
        let english = crate::shell::i18n::language() != crate::shell::i18n::Language::Japanese;
        let first = current.as_ref().map_or_else(|| text(WATERMARK_TEXTS[0]).to_string(), |w| w.text.clone());
        let font_name = current.as_ref().map_or_else(|| if english { "Calibri".to_string() } else { "游ゴシック".to_string() }, |w| w.font.clone()); // i18n-ok（既定のフォント名（文書に保存される）。英語の画面でも Calibri の分岐のみ）
        let field = cx.new(|cx| InputState::new(window, cx));
        field.update(cx, |i, cx| i.set_value(first, window, cx));
        let font = cx.new(|cx| InputState::new(window, cx));
        font.update(cx, |i, cx| i.set_value(font_name, window, cx));
        let custom_text=!WATERMARK_TEXTS.iter().any(|k|text(k).as_ref()==field.read(cx).value().as_ref());
        let panel = WatermarkPanel {
            custom_text,
            text: field,
            font,
            color: current.as_ref().map_or(0xC0C0C0, |w| w.color.0),
            semitransparent: current.as_ref().is_none_or(|w| w.semitransparent),
            diagonal: current.as_ref().is_none_or(|w| w.diagonal()),
            applied: false,
            ui: Default::default(),
        };
        if let Some(s) = self.doc_state_mut() {
            s.find = None;
            s.link = None;
            s.style_edit = None;
            s.font_edit = None;
            s.color_edit = None;
            s.paragraph_edit = None;
            s.picture_edit = None;
            s.table_size = None;
            s.comments = None;
            s.ruby = None;
            s.text_box = None;
            s.merge = None;
            s.helper = HelpPanels::default();
            s.helper.watermark = Some(panel);
        }
        self.sidebar_open = true;
        cx.notify();
    }

    /// OK: apply watermark if changed (D3) and close.
    pub(crate) fn apply_watermark_ok(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.apply_watermark_impl(cx) {
            self.close_dialog(window, cx);
        }
    }

    /// 適用: the panel's watermark on the document (a header made for it if
    /// the document has none), keeping the dialog open.
    pub(crate) fn apply_watermark(&mut self, cx: &mut Context<Self>) {
        self.apply_watermark_impl(cx);
    }

    fn apply_watermark_impl(&mut self, cx: &mut Context<Self>) -> bool {
        if self.alert_edit_blocked("docx.watermark", cx) {
            return false;
        }
        let Some(p) = self.doc_state().and_then(|s| s.helper.watermark.as_ref()) else { return false };
        let words = p.text.read(cx).value().trim().to_string();
        if words.is_empty() {
            self.remove_watermark(cx);
            return true;
        }
        let watermark = ibis_doc_model::Watermark { text: words, font: p.font.read(cx).value().trim().to_string(), color: ibis_doc_model::Rgb(p.color), semitransparent: p.semitransparent, rotation: if p.diagonal { 315 } else { 0 }, size: None };
        let Some(doc) = self.flow() else { return false };
        // D3: skip adding an undo step if the watermark already matches the document.
        if doc.watermark.as_ref() == Some(&watermark) && doc.section_watermarks.is_empty() {
            return true;
        }
        let mut commands = Vec::new();
        if doc.header.is_empty() && ibis_doc_model::flow_command::resolved_part(doc, 0, ibis_doc_model::PartKind::Header).is_empty() {
            commands.extend(self.add_header_commands(false));
        }
        commands.push(ibis_doc_model::FlowCommand::SetWatermark { watermark: Some(watermark), sections: Vec::new() });
        if self.run_flow(commands, cx) {
            if let Some(p) = self.doc_state_mut().and_then(|s| s.helper.watermark.as_mut()) {
                p.applied = true;
            }
            cx.notify();
        }
        true
    }

    /// 透かしの削除 (Word's 透かしなし).
    pub(crate) fn remove_watermark(&mut self, cx: &mut Context<Self>) {
        if self.flow().is_some_and(|d| d.watermark.is_some() || d.section_watermarks.iter().any(|(_, w)| w.is_some())) {
            if self.run_flow(vec![ibis_doc_model::FlowCommand::SetWatermark { watermark: None, sections: Vec::new() }], cx) {
                if let Some(p) = self.doc_state_mut().and_then(|s| s.helper.watermark.as_mut()) {
                    p.applied = true;
                }
                cx.notify();
            }
        }
    }

    pub fn watermark_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let p = self.doc_state()?.helper.watermark.as_ref()?;
        let mark = |id: &str, child: AnyElement| {
            let ui = p.ui.clone();
            let id = id.to_string();
            div()
                .relative()
                .child(child)
                .child(canvas(|_, _, _| {}, move |bounds, _, _, _| {
                    ui.borrow_mut().insert(id.clone(), bounds);
                }).absolute().top_0().left_0().size_full())
                .into_any_element()
        };
        let presets: Vec<AnyElement> = vec![(mark("custom",radio_button("watermark-custom",p.custom_text,false,text("ui.custom"),cx.listener(|e,_,_,cx|{if let Some(p)=e.doc_state_mut().and_then(|s|s.helper.watermark.as_mut()){p.custom_text=true;}cx.notify();})).into_any_element())).into_any_element()].into_iter().chain((WATERMARK_TEXTS.iter().copied().enumerate()).into_iter().map(|(i,key)| {
            let on=!p.custom_text && p.text.read(cx).value().as_ref()==text(key).as_ref();
            (mark(&format!("text-{i}"),radio_button(("watermark-preset",i),on,false,text(key),cx.listener(move |e,_,w,cx|{if let Some(p)=e.doc_state_mut().and_then(|s|s.helper.watermark.as_mut()){p.custom_text=false;p.text.update(cx,|i,cx|i.set_value(text(key),w,cx));}cx.notify();})).into_any_element())).into_any_element()})).collect();
        let colors: Vec<AnyElement> = (WATERMARK_COLORS.iter().enumerate()).into_iter().map(|(i, (name, value))| {
            let value = *value;
            (mark(
                &format!("color-{i}"),
                crate::shell::chrome::color_radio_button(SharedString::from(format!("watermark-color-{i}")), p.color == value, value, text(name), cx.listener(move |this, _, _, cx| {
                        if let Some(p) = this.doc_state_mut().and_then(|s| s.helper.watermark.as_mut()) {
                            p.color = value;
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
            )).into_any_element()}).collect();
        let toggle = |id: &'static str, on: bool, label: &'static str, set: fn(&mut WatermarkPanel)| {
            radio_button(SharedString::from(format!("watermark-{id}")), on, false, text(label),
                cx.listener(move |this, _, _, cx| {
                    if let Some(p) = this.doc_state_mut().and_then(|s| s.helper.watermark.as_mut()) { set(p); }
                    cx.notify();
                })).into_any_element()
        };
        let semi = p.semitransparent;
        let body = v_flex()
            .gap_2()
            .px(px(18.))
            .py(px(8.))

            .p_0().child(div().text_sm().child(text("_shell.text")))
            .child(crate::shell::chrome::radio_group_row("", presets))
            // The radios above are its label (a preset text or 指定): a row with no label of its own.
            .child(crate::shell::chrome::control_row(SharedString::default(), mark("text", crate::shell::chrome::text_field(&p.text).full_width().disabled(!p.custom_text).into_any_element())))
            .child(h_flex().items_center().gap_2().child(div().w(px(64.)).text_sm().child(text("_shell.font"))).child(mark("font",crate::shell::chrome::panel_font_dropdown("panel-font-watermark",&p.font,cx))))
            .child(div().text_sm().child(text("docx.common.color")))
            .child(crate::shell::chrome::radio_group_row("", colors))
            .child(crate::shell::chrome::checkbox_row("", [mark("semi", checkbox_button("watermark-semi", text("fix.help-panels.semitransparent"), semi, false,
                cx.listener(move |this, _, _, cx| {
                    if let Some(p) = this.doc_state_mut().and_then(|s| s.helper.watermark.as_mut()) { p.semitransparent = !semi; }
                    cx.notify();
                })).into_any_element())]))
            .child(div().text_sm().child(text("_shell.layout")))
            .child(
                crate::shell::chrome::radio_group_row("", vec![(mark("diagonal", toggle("diagonal", p.diagonal, "fix.help-panels.diagonal", |p| p.diagonal = true))).into_any_element(), (mark("horizontal", toggle("horizontal", !p.diagonal, "fix.print.horizontal", |p| p.diagonal = false))).into_any_element()]),
            );
        let applied = p.applied;
        let ui_apply = p.ui.clone();
        let ui_remove = p.ui.clone();
        let footer = crate::shell::chrome::ActionBar::ok_close_apply(
            "watermark",
            applied,
            cx.listener(|this, _, window, cx| this.apply_watermark_ok(window, cx)),
            cx.listener(|this, _, window, cx| this.close_dialog(window, cx)),
            cx.listener(|this, _, _, cx| this.apply_watermark(cx)),
        )
        .ok_id("watermark-apply")
        .cancel_id(if applied { "dialog-close" } else { "dialog-cancel" })
        .apply_id("watermark-apply-keep")
        .with_destructive("watermark-remove", text("fix.help-panels.remove-watermark"), cx.listener(|this, _, _, cx| this.remove_watermark(cx)))
        .on_bounds_for("watermark-apply", move |b, _, _| {
            ui_apply.borrow_mut().insert("apply".to_string(), b);
        })
        .on_bounds_for("watermark-remove", move |b, _, _| {
            ui_remove.borrow_mut().insert("remove".to_string(), b);
        });
        Some(SidebarPanel::with_footer("fix.help-panels.watermark", body.into_any_element(), footer))
    }
}

/// Statistics of a document or selection (Word's 文字カウント dialog).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DocStatistics {
    pub is_selection: bool,
    pub pages: usize,
    pub words: usize,
    pub characters_no_spaces: usize,
    /// Negative when section breaks outnumber the characters (Word's dialog shows -1 for a document of two section breaks alone).
    pub characters_with_spaces: i64,
    pub paragraphs: usize,
    pub lines: usize,
    /// 半角英数の単語数 (Word's 文字カウント; not counted yet: always 0, GitHub issue 295).
    pub half_width_words: usize,
    /// 全角文字 + 半角カタカナの数 (Word's 文字カウント; not counted yet: always 0, GitHub issue 295).
    pub full_width_chars: usize,
}

// The counting is shared with the workbook (`shell/word_count.rs`).
pub use crate::shell::word_count::count_words_and_chars;
use crate::shell::word_count::{count_paragraph, ParagraphCounts};

/// 文字数 (スペースを含めない) of the whole document as the 文字カウント panel gives it with its box checked: the body, the text boxes, the footnotes and the endnotes
/// (Word's status bar counts them too: measured on Windows, `tasks/doc/requests/2026-11-25-295-word-count-w7w8-result.md`).
pub(crate) fn characters_no_spaces(doc: &ibis_doc_model::FlowDocument) -> usize {
    let mut total = ParagraphCounts::default();
    let mut add = |text: &str| total.add(count_paragraph(text));
    let mut walk = WordCountWalk { labels: crate::shell::word_count::list_label_prefixes(doc), ..Default::default() };
    walk_word_count_blocks(&doc.body, true, &mut add, &mut walk);
    for note in doc.footnotes.iter().chain(&doc.endnotes) {
        walk_word_count_blocks(&note.blocks, true, &mut add, &mut walk);
    }
    total.no_spaces
}

/// What `walk_word_count_blocks` gathers besides the counts.
#[derive(Default)]
struct WordCountWalk {
    /// How many paragraphs end a section (a section break).
    section_breaks: usize,
    /// The ids of the paragraphs walked, in order.
    para_ids: Vec<u32>,
    /// The text of the last paragraph walked.
    last_text: String,
    /// What Word counts before a list item's text (`word_count::list_label_prefixes`), by paragraph id.
    labels: std::collections::HashMap<u32, String>,
    /// The lines the text boxes' paragraphs take: one each and one for each line break in them.
    text_box_lines: usize,
    /// What Word's line count adds to the laid-out lines (`line_count_adjust`).
    line_adjust: i64,
}

/// What Word's line count (行数) adds to the lines this layout has in a paragraph of `text` (`\u{b}` a line break, `\u{c}` a page break; `section_break`: the paragraph ends a
/// section): a page break and a section break take one line each (a line of their own, not the end of the line before), and an empty line next to one (between two of them,
/// after one, a paragraph of nothing but the break) is none, where an empty line after a line break only is one. Word 365, `test/editing/wc295`: "a, break, b" is 3 lines,
/// "a, break, break" 3, "break, break" 2, "ab, line break, (section break), c" 3, a section break after "test" 3 with the next paragraph, alone 2
/// (`tasks/doc/requests/2026-11-26-295-mechanism-result.md`).
fn line_count_adjust(text: &str, section_break: bool) -> i64 {
    let mut seps: Vec<char> = text.chars().filter(|c| matches!(c, '\u{b}' | '\u{c}')).collect();
    if section_break {
        seps.push('\u{c}');
    }
    if !seps.contains(&'\u{c}') {
        return 0;
    }
    let mut segments: Vec<bool> = Vec::new(); // is the segment empty
    let mut empty = true;
    for c in text.chars() {
        if matches!(c, '\u{b}' | '\u{c}') {
            segments.push(empty);
            empty = true;
        } else {
            empty = false;
        }
    }
    segments.push(empty);
    // The segment i lies between the separators i - 1 and i (the paragraph's end is the section break's, when there is one).
    let page_breaks = seps.iter().filter(|c| **c == '\u{c}').count() as i64;
    // Word: a line for each segment with text, none for an empty one next to a page or section break, one for any other empty one (after a line break only), and one for each
    // page break and section break. This layout: a line for each segment but the empty one after the paragraph's last page break (a section break is not in it).
    let word: i64 = segments
        .iter()
        .enumerate()
        .map(|(i, empty)| i64::from(!*empty || !((i > 0 && seps[i - 1] == '\u{c}') || seps.get(i) == Some(&'\u{c}'))))
        .sum::<i64>()
        + page_breaks;
    let last_page_break_ends_it = text.chars().rev().find(|c| matches!(c, '\u{b}' | '\u{c}')) == Some('\u{c}') && segments.last() == Some(&true);
    let ours = segments.len() as i64 - i64::from(last_page_break_ends_it);
    word - ours
}

/// Hand each paragraph of `blocks` (the cells' too; the text boxes' when `include_text_boxes`) to `add` as Word counts its text, and gather the rest in `walk`.
/// A text box's paragraph that `line_break` marks is the line after a line break of the one before: it is that one's text after a line break (U+000B).
// limit-ok: tables nest at most ibis_doc_model::MAX_TABLE_NESTING (64) levels in a document that is read or made, so this walk of cells inside cells is at most that deep
fn walk_word_count_blocks(blocks: &[ibis_doc_model::Block], include_text_boxes: bool, add: &mut dyn FnMut(&str), walk: &mut WordCountWalk) {
    for b in blocks {
        match b {
            ibis_doc_model::Block::Paragraph(p) => {
                walk.para_ids.push(p.id);
                if p.section_break != ibis_doc_model::SectionBreak::None {
                    walk.section_breaks += 1;
                }
                walk.last_text = p.text();
                walk.line_adjust += line_count_adjust(&walk.last_text, p.section_break != ibis_doc_model::SectionBreak::None);
                let label = walk.labels.get(&p.id).map_or("", String::as_str);
                add(&format!("{label}{}", p.text_with_note_marks(true)));
                if include_text_boxes {
                    for run in &p.runs {
                        if let ibis_doc_model::FlowRunKind::Shape(shape) = &run.kind {
                            if let Some(body) = shape.text_body() {
                                let mut joined: Vec<String> = Vec::new();
                                for tp in &body.paragraphs {
                                    match joined.last_mut() {
                                        Some(prev) if tp.line_break => {
                                            prev.push('\u{b}');
                                            prev.push_str(&tp.text());
                                        }
                                        _ => joined.push(tp.text()),
                                    }
                                }
                                for t in &joined {
                                    walk.text_box_lines += 1 + t.matches('\u{b}').count();
                                    add(t);
                                }
                            }
                        }
                    }
                }
            }
            ibis_doc_model::Block::Table(t) => {
                for r in &t.rows {
                    for c in &r.cells {
                        walk_word_count_blocks(&c.blocks, include_text_boxes, add, walk);
                    }
                }
            }
        }
    }
}

/// サイドバーの「文字カウント」パネル (Word's 文字カウント dialog).
pub struct WordCountPanel {
    pub stats: DocStatistics,
    /// 「テキスト ボックス、脚注、文末脚注を含める」 (Word's box; checked at first, as Word's is).
    pub include_notes: bool,
    pub(crate) ui: std::rc::Rc<std::cell::RefCell<std::collections::BTreeMap<String, Bounds<Pixels>>>>,
}

#[ibis_office_macros::editor_ext(HelpPanelsExt5)]
impl BaseEditor {
    /// Word's numbers of the selection (校閲 > 文字カウント with text selected; Word for Mac's and Windows' values alike, `test/editing/wc295/word-mac-selection.tsv`), counted by the rule
    /// the whole document is (`count_paragraph`, `line_count_adjust`): a paragraph is counted when its paragraph mark is in the selection (the one before the position the selection ends at;
    /// a selection that does not reach a paragraph's end counts none, and an empty paragraph is none), the characters are those selected (a line break is a character with spaces), the lines
    /// those the selected characters, or the paragraph mark, are on, the text of a note whose mark is selected is counted (with `include_notes`) and the text boxes' never are.
    fn selection_statistics(&self, include_notes: bool) -> Option<DocStatistics> {
        let (start, end) = self.ordered_selection()?;
        let doc = self.flow()?;
        let order = super::editing::order(doc);
        let i = order.iter().position(|&p| p == start.para)?;
        let j = order.iter().position(|&p| p == end.para)?;
        let labels = crate::shell::word_count::list_label_prefixes(doc);
        let lines_geom = self.flow_lines_arc();
        let mut total = ParagraphCounts::default();
        let mut paras = 0usize;
        let mut lines = 0i64;
        let mut section_breaks = 0usize;
        let mut pages = std::collections::BTreeSet::new();
        let mut notes: Vec<&ibis_doc_model::Note> = Vec::new();
        for (k, id) in order[i..=j].iter().enumerate() {
            let Some(p) = self.paragraph_of(*id) else { continue };
            let chars: Vec<char> = p.text_with_note_marks(true).chars().collect();
            let len = chars.len();
            let a = if k == 0 { start.offset.min(len) } else { 0 };
            let mark_in = i + k < j;
            let b = if mark_in { len } else { end.offset.min(len) };
            if b < a {
                continue;
            }
            let mut text: String = chars[a..b].iter().collect();
            if a == 0 && (b > 0 || mark_in) {
                if let Some(label) = labels.get(&p.id) {
                    text.insert_str(0, label);
                }
            }
            let c = count_paragraph(&text);
            if mark_in && c.counts_as_paragraph() {
                paras += 1;
            }
            total.add(c);
            if mark_in && p.section_break != ibis_doc_model::SectionBreak::None {
                section_breaks += 1;
            }
            // The lines: those the selected characters (and the mark, at the paragraph's end) are on.
            let upto = if mark_in { len + 1 } else { b };
            let mine: Vec<&super::editing::LineGeom> = lines_geom.iter().filter(|l| l.para == p.id).collect();
            for (n, l) in mine.iter().enumerate() {
                let (Some(first), Some(last)) = (l.stops.first(), l.stops.last()) else { continue };
                let cover_end = if n + 1 == mine.len() { last.0 + 1 } else { last.0 };
                if first.0.max(a) < cover_end.min(upto) {
                    lines += 1;
                    pages.insert(l.page);
                }
            }
            // The pages run from the page the selection starts on to the one it ends on (a selection that ends at the start of a page's paragraph reaches that page).
            let line_at = |offset: usize| mine.iter().rev().find(|l| l.stops.first().is_some_and(|f| f.0 <= offset)).or(mine.first()).map(|l| l.page);
            if k == 0 {
                pages.extend(line_at(a));
            }
            if i + k == j {
                pages.extend(line_at(b));
            }
            if mark_in && a == 0 {
                lines += line_count_adjust(&p.text(), p.section_break != ibis_doc_model::SectionBreak::None);
            }
            if include_notes {
                for (off, run) in p.runs.iter().scan(0usize, |at, r| { let o = *at; *at += r.len(); Some((o, r)) }) {
                    if let ibis_doc_model::FlowRunKind::NoteRef { endnote, id } = &run.kind {
                        if off >= a && off < b {
                            let list = if *endnote { &doc.endnotes } else { &doc.footnotes };
                            if let Some(n) = list.iter().find(|n| n.id == *id) {
                                notes.push(n);
                            }
                        }
                    }
                }
            }
        }
        let mut body_notes = WordCountWalk::default();
        let mut add = |text: &str| {
            let c = count_paragraph(text);
            if c.counts_as_paragraph() {
                paras += 1;
            }
            total.add(c);
        };
        for n in &notes {
            walk_word_count_blocks(&n.blocks, false, &mut add, &mut body_notes);
        }
        let wanted: std::collections::HashSet<u32> = body_notes.para_ids.iter().copied().collect();
        lines += lines_geom.iter().filter(|l| wanted.contains(&l.para)).count() as i64 + body_notes.line_adjust;
        Some(DocStatistics {
            is_selection: true,
            pages: pages.last().zip(pages.first()).map_or(1, |(l, f)| l - f + 1),
            words: total.words,
            characters_no_spaces: total.no_spaces,
            characters_with_spaces: total.with_spaces as i64 - (section_breaks + body_notes.section_breaks) as i64,
            paragraphs: paras,
            lines: lines.max(0) as usize,
            half_width_words: total.words - total.far_east,
            full_width_chars: total.far_east,
        })
    }

    /// Calculate document or selection statistics (pages, words, characters, paragraphs, lines).
    pub fn document_statistics(&self) -> DocStatistics {
        self.document_statistics_with(true)
    }

    /// [`Self::document_statistics`]; `include_notes`: the text boxes', footnotes' and endnotes' text counts (Word's 「テキスト ボックス、脚注、文末脚注を含める」).
    pub fn document_statistics_with(&self, include_notes: bool) -> DocStatistics {
        if self.has_selection() {
            if let Some(stats) = self.selection_statistics(include_notes) {
                return stats;
            }
            // A selection outside the body (a header, a footer): its text.
            let text = self.selected_text();
            let counts = count_paragraph(&text);
            return DocStatistics {
                is_selection: true,
                pages: 1,
                words: counts.words,
                characters_no_spaces: counts.no_spaces,
                characters_with_spaces: counts.with_spaces as i64,
                paragraphs: usize::from(counts.counts_as_paragraph()),
                lines: text.lines().count().max(1),
                half_width_words: counts.words - counts.far_east,
                full_width_chars: counts.far_east,
            };
        } else {
            let Some(doc) = self.flow() else { return DocStatistics::default() };
            let mut total = ParagraphCounts::default();
            let mut paras: usize = 0;
            let mut add = |text: &str| {
                let c = count_paragraph(text);
                if c.counts_as_paragraph() {
                    paras += 1;
                }
                total.add(c);
            };
            let mut body = WordCountWalk { labels: crate::shell::word_count::list_label_prefixes(doc), ..Default::default() };
            walk_word_count_blocks(&doc.body, include_notes, &mut add, &mut body);
            let mut notes = WordCountWalk::default();
            if include_notes {
                for note in doc.footnotes.iter().chain(&doc.endnotes) {
                    walk_word_count_blocks(&note.blocks, include_notes, &mut add, &mut notes);
                }
            }
            let pages = self.presentation().slides.len().max(1);
            // The lines of the body (not the headers' and footers', which are on every page) and, with the notes, of the notes and the text boxes. The line a document
            // ends with is not counted when it is empty: the last paragraph's last line, after its last line break.
            // Word does not count the last paragraph of the document as a paragraph when it ends with a line break ("test", a line break: 0 paragraphs; the
            // same text followed by another paragraph: counted). Measured: `tasks/doc/requests/2026-11-26-295-mechanism-result.md`.
            if body.last_text.ends_with('\u{b}') && count_paragraph(&body.last_text).counts_as_paragraph() {
                paras = paras.saturating_sub(1);
            }
            let wanted = |para: u32| body.para_ids.contains(&para) || notes.para_ids.contains(&para);
            let laid_out = self.flow_lines_arc().iter().filter(|l| wanted(l.para)).count();
            let last_line_empty = body.last_text.rsplit('\u{b}').next().is_some_and(str::is_empty);
            let lines = (laid_out as i64 + body.text_box_lines as i64 + body.line_adjust + notes.line_adjust - i64::from(last_line_empty)).max(0) as usize;

            DocStatistics {
                is_selection: false,
                pages,
                words: total.words,
                characters_no_spaces: total.no_spaces,
                // Word takes one off the number with spaces for each section break (measured on 29 documents: a break after text, alone, continuous, with spaces,
                // with line breaks and page breaks; a page break takes none off).
                characters_with_spaces: total.with_spaces as i64 - (body.section_breaks + notes.section_breaks) as i64,
                paragraphs: paras,
                lines,
                half_width_words: total.words - total.far_east,
                full_width_chars: total.far_east,
            }
        }
    }

    /// Open the Word Count sidebar panel.
    pub fn open_word_count_panel(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(s)=self.doc_state_mut(){s.tab_edit=None;}
        let stats = self.document_statistics();
        let panel = WordCountPanel {
            stats,
            include_notes: true,
            ui: Default::default(),
        };
        if let Some(s) = self.doc_state_mut() {
            s.find = None;
            s.link = None;
            s.style_edit = None;
            s.font_edit = None;
            s.color_edit = None;
            s.paragraph_edit = None;
            s.picture_edit = None;
            s.table_size = None;
            s.comments = None;
            s.ruby = None;
            s.text_box = None;
            s.merge = None;
            s.helper = HelpPanels::default();
            s.helper.word_count = Some(panel);
        }
        self.sidebar_open = true;
        cx.notify();
    }

    /// Close the Word Count sidebar panel.
    pub fn close_word_count_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(s) = self.doc_state_mut() {
            s.helper.word_count = None;
        }
        self.close_dialog(window, cx);
    }

    /// Render the Word Count sidebar panel.
    pub fn word_count_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        self.doc_state()?.helper.word_count.as_ref()?;
        let include_notes = self.doc_state()?.helper.word_count.as_ref()?.include_notes;
        let live_stats=self.document_statistics_with(include_notes);
        let p = self.doc_state()?.helper.word_count.as_ref()?;
        let stats = &live_stats;
        let theme = cx.theme();

        let mark = |id: &str, child: AnyElement| {
            let ui = p.ui.clone();
            let id = id.to_string();
            div()
                .relative()
                .child(child)
                .child(canvas(|_, _, _| {}, move |bounds, _, _, _| {
                    ui.borrow_mut().insert(id.clone(), bounds);
                }).absolute().top_0().left_0().size_full())
                .into_any_element()
        };

        let stat_row = |id: &'static str, label: &'static str, value: i64| {
            mark(
                id,
                h_flex()
                    .justify_between()
                    .items_center()
                    .py(px(5.))
                    .border_b_1()
                    .border_color(theme.title_bar_border)
                    .child(div().text_sm().text_color(theme.foreground).child(text(label)))
                    .child(div().text_sm().font_weight(FontWeight::MEDIUM).text_color(theme.foreground).child(format!("{}{}", if value < 0 { "-" } else { "" }, crate::shell::ribbon::thousands(value.unsigned_abs() as usize))))
                    .into_any_element(),
            )
        };

        let target_desc = if stats.is_selection {
            text("docx.help-panels.selected-text")
        } else {
            text("docx.help-panels.entire-document")
        };

        let body = v_flex()
            .gap_1()
            .px(px(18.))
            .py(px(8.))
            .p_0().child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .pb(px(4.))
                    .child(div().text_sm().text_color(theme.muted_foreground).child(target_desc))
,
            )
            .child(div().h(px(4.)))
            .child(stat_row("stat-pages", "docx.help-panels.pages", stats.pages as i64))
            .child(stat_row("stat-words", "docx.help-panels.words", stats.words as i64))
            .child(stat_row("stat-chars-no-spaces", "docx.help-panels.characters-no-spaces", stats.characters_no_spaces as i64))
            .child(stat_row("stat-chars-with-spaces", "docx.help-panels.characters-spaces", stats.characters_with_spaces as i64))
            .child(stat_row("stat-paragraphs", "docx.help-panels.paragraphs", stats.paragraphs as i64))
            .child(stat_row("stat-lines", "docx.help-panels.lines", stats.lines as i64))
            .child(stat_row("stat-half-width-words", "docx.help-panels.half-width-words", stats.half_width_words as i64))
            .child(stat_row("stat-full-width-chars", "docx.help-panels.full-width-chars", stats.full_width_chars as i64))
            .child(div().h(px(4.)))
            .child(crate::shell::chrome::checkbox_row("", [mark(
                "include-notes",
                checkbox_button("word-count-include-notes", text("docx.help-panels.include-notes"), include_notes, false,
                    cx.listener(|this, _, _, cx| {
                        if let Some(p) = this.doc_state_mut().and_then(|s| s.helper.word_count.as_mut()) {
                            p.include_notes = !p.include_notes;
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
            )]));

        Some(SidebarPanel { title: text("docx.help-panels.word-count"), body: body.into_any_element() })
    }

    pub fn open_field_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(s)=self.doc_state_mut(){s.tab_edit=None;}
        let caret = self.doc_state().and_then(|s| s.caret).unwrap_or(ibis_doc_model::FlowPos::new(0, 0));
        let (existing_code, is_edit) = if let Some(doc) = self.flow() {
            if let Some(code) = ibis_doc_model::get_field_at(doc, caret) {
                (code, true)
            } else {
                let sel_text = self.selected_text();
                let init = if !sel_text.is_empty() { sel_text } else { "PAGE".to_string() };
                (init, false)
            }
        } else {
            ("PAGE".to_string(), false)
        };

        let code = cx.new(|cx| InputState::new(window, cx).default_value(&existing_code).placeholder(text("_docx.field-code")));
        code.update(cx, |i, cx| i.focus(window, cx));
        let query=cx.new(|cx|InputState::new(window,cx).placeholder(text("fix.menu.search-placeholder")));
        let query_subscription=cx.subscribe_in(&query,window,|_,_,_:&gpui_kit::component::input::InputEvent,_,cx|cx.notify());
        let panel = FieldPanel {
            list_scroll: ScrollHandle::new(),
            query, _query_subscription:query_subscription,
            code,
            is_edit,
            target_pos: caret,
            message: String::new(),
            ui: Default::default(),
        };
        if let Some(s) = self.doc_state_mut() {
            s.find = None;
            s.link = None;
            s.style_edit = None;
            s.font_edit = None;
            s.color_edit = None;
            s.paragraph_edit = None;
            s.picture_edit = None;
            s.table_size = None;
            s.comments = None;
            s.ruby = None;
            s.text_box = None;
            s.merge = None;
            s.helper = HelpPanels::default();
            s.helper.field = Some(panel);
        }
        self.sidebar_open = true;
        cx.notify();
    }

    pub fn apply_field_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.doc_state().and_then(|s| s.helper.field.as_ref()) else { return };
        let code_str = p.code.read(cx).value().trim().to_string();
        if code_str.is_empty() {
            if let Some(p) = self.doc_state_mut().and_then(|s| s.helper.field.as_mut()) {
                p.message = text("_docx.enter-a-field-code").to_string();
            }
            cx.notify();
            return;
        }

        let is_edit = p.is_edit;
        let pos = p.target_pos;

        if is_edit {
            if let Some(doc) = self.flow() {
                if let Some(cmds) = ibis_doc_model::edit_field_at(doc, pos, &code_str) {
                    self.run_flow(cmds, cx);
                }
            }
        } else {
            let range = self.ordered_selection();
            if let Some(doc) = self.flow() {
                if let Some((cmds, new_pos)) = ibis_doc_model::insert_field_at_range(doc, range, &code_str, false) {
                    if self.run_flow(cmds, cx) {
                        self.set_caret(new_pos, false, cx);
                    }
                }
            }
        }

        if let Some(s) = self.doc_state_mut() {
            s.helper.field = None;
        }
        self.close_dialog(window, cx);
    }

    pub fn field_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let p = self.doc_state()?.helper.field.as_ref()?;
        let is_edit = p.is_edit;
        let _theme = cx.theme();
        let mark = |id: &str, child: AnyElement| {
            let ui = p.ui.clone();
            let id = id.to_string();
            div()
                .relative()
                .child(child)
                .child(canvas(|_, _, _| {}, move |bounds, _, _, _| {
                    ui.borrow_mut().insert(id.clone(), bounds);
                }).absolute().top_0().left_0().size_full())
                .into_any_element()
        };
        let mark_action = |id: &str, action: crate::shell::chrome::ActionDefinition| {
            let ui = p.ui.clone();
            let id = id.to_string();
            action.on_bounds(move |bounds, _, _| {
                    ui.borrow_mut().insert(id.clone(), bounds);
                })
        };

        let mut body = crate::shell::chrome::panel_form().size_full().min_h_0().p_0();
        // ui-row-ok: the search box over the list of fields
        body = body.child(crate::shell::chrome::text_field(&p.query).full_width());
        let query=p.query.read(cx).value().to_lowercase();
        // プリセット一覧
        let mut presets = v_flex().gap_1();
        for &(instr, label) in &FIELD_PRESETS {
            if !query.is_empty() && !format!("{} {}",instr,text(label)).to_lowercase().contains(&query) {continue;}
            let instr_str = instr.to_string();
            let code_entity = p.code.clone();
            presets = presets.child(
                crate::shell::chrome::action_button(format!("preset_{instr}"))
                    .small()
                    .ghost()
                    .child(h_flex().w_full().child(format!("{instr}  ({})", text(label))))
                    .on_click(cx.listener(move |_, _, window, cx| {
                        code_entity.update(cx, |i, cx| {
                            i.set_value(&instr_str, window, cx);
                        });
                        cx.notify();
                    }))
            );
        }
        body = body.child(div().relative().flex_1().min_h_0().w_full()
            .child(div().id("field-preset-list").size_full().overflow_y_scroll().track_scroll(&p.list_scroll).child(presets))
            .child(crate::shell::chrome::always_visible_scrollbar_overlay("field-list-scrollbar",p.list_scroll.clone(),None)));

        // コード入力欄
        body = body.child(
            div().flex_none().child(crate::shell::chrome::control_row(text("_docx.field-codes"), mark("field-code",crate::shell::chrome::text_field(&p.code).full_width().into_any_element())))
        );

        if !p.message.is_empty() {
            body = body.children((!p.message.is_empty()).then(||div().text_sm().child(SharedString::from(p.message.clone()))));
        }

        // 実行ボタンと閉じるボタン
        let btn_label = if is_edit { "_xlsx.update" } else { "menu.insert" };
        let footer = crate::shell::chrome::action_bar()
                .action(
                    mark_action("apply_field", crate::shell::chrome::ActionDefinition::new("apply_field", text(btn_label), crate::shell::chrome::ActionButtonKind::Primary)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.apply_field_panel(window, cx);
                            })))
                )
                .action(
                    crate::shell::chrome::ActionDefinition::new("close_field", text("_shell.cancel"), crate::shell::chrome::ActionButtonKind::Normal)
                        .on_click(cx.listener(|this, _, window, cx| {
                            if let Some(s) = this.doc_state_mut() {
                                s.helper.field = None;
                            }
                            this.close_dialog(window, cx);
                        }))
                );

        let title = if is_edit { "_docx.edit-field" } else { "_xlsx.insert-field" };
        Some(SidebarPanel::with_footer(text(title), body.into_any_element(), footer))
    }

    pub fn open_caption_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(s)=self.doc_state_mut(){s.tab_edit=None;}
        let is_en = crate::shell::i18n::language() != crate::shell::i18n::Language::Japanese;
        let default_label: gpui::SharedString = if is_en { "Figure".into() } else { crate::shell::i18n::text("docx.common.figure") };
        let mut presets = if is_en {
            vec!["Figure".to_string(), "Table".to_string(), "Equation".to_string()]
        } else {
            vec![crate::shell::i18n::text("docx.common.figure").to_string(), crate::shell::i18n::text("insert.table").to_string(), crate::shell::i18n::text("insert.equation").to_string()]
        };
        if let Some(doc) = self.flow() {
            for l in ibis_doc_model::caption_labels(doc) {
                if !presets.contains(&l) {
                    presets.push(l);
                }
            }
        }

        let label = cx.new(|cx| InputState::new(window, cx).default_value(default_label).placeholder(text("_docx.label")));
        let text_in = cx.new(|cx| InputState::new(window, cx).placeholder(text("_docx.caption-text")));
        text_in.update(cx, |i, cx| i.focus(window, cx));

        let panel = CaptionPanel {
            custom_label:false,
            label,
            text: text_in,
            format: ibis_doc_model::CaptionNumberFormat::Arabic,
            exclude_label: false,
            chapter: None,
            presets,
            message: String::new(),
            ui: Default::default(),
        };

        if let Some(s) = self.doc_state_mut() {
            s.find = None;
            s.link = None;
            s.style_edit = None;
            s.font_edit = None;
            s.color_edit = None;
            s.paragraph_edit = None;
            s.picture_edit = None;
            s.table_size = None;
            s.comments = None;
            s.ruby = None;
            s.text_box = None;
            s.merge = None;
            s.helper = HelpPanels::default();
            s.helper.caption = Some(panel);
        }
        self.sidebar_open = true;
        cx.notify();
    }

    pub fn apply_caption_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.doc_state().and_then(|s| s.helper.caption.as_ref()) else { return };
        let label_str = p.label.read(cx).value().trim().to_string();
        let text_str = p.text.read(cx).value().trim().to_string();
        let format = p.format;
        let exclude = p.exclude_label;
        let chapter = p.chapter.map(|(level, sep)| (level, CAPTION_SEPARATORS[sep.min(CAPTION_SEPARATORS.len() - 1)].1));

        if label_str.is_empty() && !exclude {
            if let Some(p) = self.doc_state_mut().and_then(|s| s.helper.caption.as_mut()) {
                p.message = text("_docx.enter-a-label").to_string();
            }
            cx.notify();
            return;
        }

        self.insert_caption_detailed(&label_str, &text_str, format, exclude, chapter, cx);

        if let Some(s) = self.doc_state_mut() {
            s.helper.caption = None;
        }
        self.close_dialog(window, cx);
    }

    pub fn caption_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let p = self.doc_state()?.helper.caption.as_ref()?;
        let theme = cx.theme();
        let mark = |id: &str, child: AnyElement| {
            let ui = p.ui.clone();
            let id = id.to_string();
            div()
                .relative()
                .child(child)
                .child(canvas(|_, _, _| {}, move |bounds, _, _, _| {
                    ui.borrow_mut().insert(id.clone(), bounds);
                }).absolute().top_0().left_0().size_full())
                .into_any_element()
        };
        let mark_action = |id: &str, action: crate::shell::chrome::ActionDefinition| {
            let ui = p.ui.clone();
            let id = id.to_string();
            action.on_bounds(move |bounds, _, _| {
                    ui.borrow_mut().insert(id.clone(), bounds);
                })
        };

        let mut body = v_flex().gap_3().p_3().p_0();
        let presets: Vec<AnyElement> = vec![(radio_button("caption-custom",p.custom_label,false,text("ui.custom"),cx.listener(|e,_,_,cx|{if let Some(p)=e.doc_state_mut().and_then(|s|s.helper.caption.as_mut()){p.custom_label=true;}cx.notify();}))).into_any_element()].into_iter().chain((p.presets.iter().enumerate()).into_iter().map(|(i,preset)| {
            let value=preset.clone();let input=p.label.clone();let on=!p.custom_label && p.label.read(cx).value().as_ref()==preset;
            (radio_button(("caption-preset",i),on,false,preset.clone(),cx.listener(move |e,_,w,cx|{input.update(cx,|i,cx|i.set_value(value.clone(),w,cx));if let Some(p)=e.doc_state_mut().and_then(|s|s.helper.caption.as_mut()){p.custom_label=false;}cx.notify();}))).into_any_element()})).collect();
        body=body.child(crate::shell::chrome::radio_group_row("", presets)).child(crate::shell::chrome::text_field_row(text("ui.caption-label"), crate::shell::chrome::text_field(&p.label).disabled(!p.custom_label)));

        // 説明文入力
        body = body.child(
            v_flex()
                .gap_1()
                .child(crate::shell::chrome::text_field_row(text("_docx.caption-text-2"), crate::shell::chrome::text_field(&p.text).full_width()))
        );

        // 番号書式選択
        let current_format = p.format;
        let formats: Vec<AnyElement> = (&CAPTION_FORMATS).into_iter().map(|&(fmt, lbl)| {
            let is_sel = fmt == current_format;
            (
                mark(
                    &format!("fmt_{:?}", fmt),
                    radio_button(format!("btn_fmt_{:?}", fmt), is_sel, false, lbl, cx.listener(move |this, _, _, cx| {
                            if let Some(p) = this.doc_state_mut().and_then(|s| s.helper.caption.as_mut()) {
                                p.format = fmt;
                            }
                            cx.notify();
                        }))
                        .into_any_element(),
                )
            ).into_any_element()}).collect();
        body = body.child(
            v_flex()
                .gap_1()
                .child(div().text_sm().text_color(theme.muted_foreground).child(text("_docx.number-format")))
                .child(crate::shell::chrome::radio_group_row("", formats))
        );

        // ラベルを除外チェックボックス
        let exclude = p.exclude_label;
        body = body.child(crate::shell::chrome::checkbox_row("", [mark(
                "exclude_label",
                checkbox_button("btn_exclude_label", text("_docx.exclude-label-from-caption"), exclude, false,
                    cx.listener(|this, _, _, cx| {
                        if let Some(p) = this.doc_state_mut().and_then(|s| s.helper.caption.as_mut()) {
                            p.exclude_label = !p.exclude_label;
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
            )]));

        // 章番号を含める: the heading level, and the separator.
        let chapter = p.chapter;
        body = body.child(crate::shell::chrome::checkbox_row("", [mark(
                "chapter_toggle",
                checkbox_button("btn_chapter", text("_docx.include-chapter-number"), chapter.is_some(), false,
                    cx.listener(|this, _, _, cx| {
                        if let Some(p) = this.doc_state_mut().and_then(|s| s.helper.caption.as_mut()) {
                            p.chapter = if p.chapter.is_some() { None } else { Some((1, 0)) };
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
            )]));
        if let Some((level, sep)) = chapter {
            let levels: Vec<AnyElement> = (1..=3u32).into_iter().map(|l| {
                (radio_button(format!("btn_chapter_level_{l}"), l == level, false, crate::shell::i18n::format("docx.help-panels.heading-n", &[("n", &l)]), cx.listener(move |this, _, _, cx| {
                    if let Some(p) = this.doc_state_mut().and_then(|s| s.helper.caption.as_mut()) {
                        p.chapter = p.chapter.map(|(_, s)| (l, s));
                    }
                    cx.notify();
                }))).into_any_element()}).collect();
            let separators: Vec<AnyElement> = (CAPTION_SEPARATORS.iter().enumerate()).into_iter().map(|(i, (name, _))| {
                (radio_button(format!("btn_chapter_sep_{i}"), i == sep, false, text(name), cx.listener(move |this, _, _, cx| {
                    if let Some(p) = this.doc_state_mut().and_then(|s| s.helper.caption.as_mut()) {
                        p.chapter = p.chapter.map(|(l, _)| (l, i));
                    }
                    cx.notify();
                }))).into_any_element()}).collect();
            body = body.child(v_flex().gap_1().child(crate::shell::chrome::radio_group_row("", levels)).child(crate::shell::chrome::radio_group_row("", separators)));
        }

        if !p.message.is_empty() {
            body = body.children((!p.message.is_empty()).then(||div().text_sm().child(SharedString::from(p.message.clone()))));
        }

        // 実行ボタンとキャンセルボタン
        let footer = crate::shell::chrome::action_bar()
                .action(
                    mark_action("apply_caption", crate::shell::chrome::ActionDefinition::new("apply_caption", text("_shell.insert"), crate::shell::chrome::ActionButtonKind::Primary)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.apply_caption_panel(window, cx);
                            })))
                )
                .action(
                    crate::shell::chrome::ActionDefinition::new("close_caption", text("_shell.cancel"), crate::shell::chrome::ActionButtonKind::Normal)
                        .on_click(cx.listener(|this, _, window, cx| {
                            if let Some(s) = this.doc_state_mut() {
                                s.helper.caption = None;
                            }
                            this.close_dialog(window, cx);
                        }))
                );

        Some(SidebarPanel::with_footer(text("docx.help-panels.caption"), body.into_any_element(), footer))
    }
}

/// ファイル > 情報 / プロパティ… (Word's プロパティ dialog):
/// タイトル・作成者・件名・キーワード・コメント・管理者・会社名・カテゴリの編集とメタデータ・統計情報の閲覧。
#[derive(Clone)]
pub(crate) struct DocPropertiesPanel {
    pub(crate) title: Entity<InputState>,
    pub(crate) creator: Entity<InputState>,
    pub(crate) subject: Entity<InputState>,
    pub(crate) keywords: Entity<InputState>,
    pub(crate) description: Entity<InputState>,
    pub(crate) category: Entity<InputState>,
    pub(crate) manager: Entity<InputState>,
    pub(crate) company: Entity<InputState>,
    pub(crate) custom_properties: Vec<ibis_doc_model::CustomProperty>,
    pub(crate) new_custom_name: Entity<InputState>,
    pub(crate) new_custom_val: Entity<InputState>,
    pub(crate) embed_true_type_fonts: bool,
    pub(crate) save_subset_fonts: bool,
    pub(crate) embed_system_fonts: bool,
    pub(crate) created: String,
    pub(crate) modified: String,
    pub(crate) last_printed: String,
    pub(crate) revision: String,
    pub(crate) stats: DocStatistics,
    pub(crate) message: String,
    pub(crate) applied: bool,
    pub(crate) ui: std::rc::Rc<std::cell::RefCell<std::collections::BTreeMap<String, Bounds<Pixels>>>>,
}

#[ibis_office_macros::editor_ext(HelpPanelsExt6)]
impl BaseEditor {
    /// Open the Document Properties sidebar panel.
    pub fn open_doc_properties_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(s)=self.doc_state_mut(){s.tab_edit=None;}
        let Some(doc) = self.flow() else { return };
        let props = &doc.properties;
        let stats = self.document_statistics();
        let title = cx.new(|cx| InputState::new(window, cx).default_value(props.title.clone().unwrap_or_default()));
        let creator = cx.new(|cx| InputState::new(window, cx).default_value(props.creator.clone().unwrap_or_default()));
        let subject = cx.new(|cx| InputState::new(window, cx).default_value(props.subject.clone().unwrap_or_default()));
        let keywords = cx.new(|cx| InputState::new(window, cx).default_value(props.keywords.clone().unwrap_or_default()));
        let description = cx.new(|cx| InputState::new(window, cx).default_value(props.description.clone().unwrap_or_default()));
        let category = cx.new(|cx| InputState::new(window, cx).default_value(props.category.clone().unwrap_or_default()));
        let manager = cx.new(|cx| InputState::new(window, cx).default_value(props.manager.clone().unwrap_or_default()));
        let company = cx.new(|cx| InputState::new(window, cx).default_value(props.company.clone().unwrap_or_default()));
        let created = props.created.clone().unwrap_or_default();
        let modified = props.modified.clone().unwrap_or_default();
        let last_printed = props.last_printed.clone().unwrap_or_default();
        let revision = props.revision.clone().unwrap_or_default();

        let new_custom_name = cx.new(|cx| InputState::new(window, cx));
        let new_custom_val = cx.new(|cx| InputState::new(window, cx));
        let custom_properties = props.custom.clone();
        let embed_true_type_fonts = doc.embed_true_type_fonts;
        let save_subset_fonts = doc.save_subset_fonts;
        let embed_system_fonts = doc.embed_system_fonts;

        let panel = DocPropertiesPanel {
            title,
            creator,
            subject,
            keywords,
            description,
            category,
            manager,
            company,
            custom_properties,
            new_custom_name,
            new_custom_val,
            embed_true_type_fonts,
            save_subset_fonts,
            embed_system_fonts,
            created,
            modified,
            last_printed,
            revision,
            stats,
            message: String::new(),
            applied: false,
            ui: Default::default(),
        };

        if let Some(s) = self.doc_state_mut() {
            s.find = None;
            s.link = None;
            s.style_edit = None;
            s.font_edit = None;
            s.color_edit = None;
            s.paragraph_edit = None;
            s.picture_edit = None;
            s.table_size = None;
            s.comments = None;
            s.ruby = None;
            s.text_box = None;
            s.merge = None;
            s.helper = HelpPanels::default();
            s.helper.properties = Some(panel);
        }
        self.sidebar_open = true;
        cx.notify();
    }

    /// Toggle font embedding in the Document Properties panel.
    pub(crate) fn toggle_doc_properties_embed_fonts(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if let Some(p) = self.doc_state_mut().and_then(|s| s.helper.properties.as_mut()) {
            p.embed_true_type_fonts = enabled;
        }
        self.set_embed_true_type_fonts(enabled, cx);
        cx.notify();
    }

    /// Toggle save subset fonts in the Document Properties panel.
    pub(crate) fn toggle_doc_properties_save_subset_fonts(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if let Some(p) = self.doc_state_mut().and_then(|s| s.helper.properties.as_mut()) {
            if !p.embed_true_type_fonts {
                return;
            }
            p.save_subset_fonts = enabled;
        }
        self.set_save_subset_fonts(enabled, cx);
        cx.notify();
    }

    /// Toggle embed system fonts in the Document Properties panel.
    pub(crate) fn toggle_doc_properties_embed_system_fonts(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if let Some(p) = self.doc_state_mut().and_then(|s| s.helper.properties.as_mut()) {
            if !p.embed_true_type_fonts {
                return;
            }
            p.embed_system_fonts = enabled;
        }
        self.set_embed_system_fonts(enabled, cx);
        cx.notify();
    }

    /// Add or update a custom document property in the panel.
    pub(crate) fn add_doc_custom_property(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (name, val) = {
            let Some(p) = self.doc_state().and_then(|s| s.helper.properties.as_ref()) else { return };
            (
                p.new_custom_name.read(cx).text().to_string().trim().to_string(),
                p.new_custom_val.read(cx).text().to_string().trim().to_string(),
            )
        };
        if name.is_empty() {
            return;
        }
        let Some(p) = self.doc_state_mut().and_then(|s| s.helper.properties.as_mut()) else { return };
        if let Some(existing) = p.custom_properties.iter_mut().find(|cp| cp.name == name) {
            existing.value = ibis_doc_model::CustomPropertyValue::Text(val);
        } else {
            p.custom_properties.push(ibis_doc_model::CustomProperty {
                name,
                value: ibis_doc_model::CustomPropertyValue::Text(val),
            });
        }
        p.new_custom_name.update(cx, |input, cx| {
            input.set_value("", window, cx);
        });
        p.new_custom_val.update(cx, |input, cx| {
            input.set_value("", window, cx);
        });
        cx.notify();
    }

    /// Remove a custom property by index from the panel.
    pub(crate) fn remove_doc_custom_property(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(p) = self.doc_state_mut().and_then(|s| s.helper.properties.as_mut()) else { return };
        if index < p.custom_properties.len() {
            p.custom_properties.remove(index);
            cx.notify();
        }
    }

    /// Apply the entered document properties via `FlowCommand::SetDocumentProperties` and font embedding settings.
    pub(crate) fn apply_doc_properties(&mut self, cx: &mut Context<Self>) {
        if self.alert_edit_blocked("file.info", cx) {
            return;
        }
        let (title, creator, subject, keywords, description, category, manager, company, custom, embed_tt, save_sub, embed_sys) = {
            let Some(p) = self.doc_state().and_then(|s| s.helper.properties.as_ref()) else { return };
            (
                p.title.read(cx).text().to_string().trim().to_string(),
                p.creator.read(cx).text().to_string().trim().to_string(),
                p.subject.read(cx).text().to_string().trim().to_string(),
                p.keywords.read(cx).text().to_string().trim().to_string(),
                p.description.read(cx).text().to_string().trim().to_string(),
                p.category.read(cx).text().to_string().trim().to_string(),
                p.manager.read(cx).text().to_string().trim().to_string(),
                p.company.read(cx).text().to_string().trim().to_string(),
                p.custom_properties.clone(),
                p.embed_true_type_fonts,
                p.save_subset_fonts,
                p.embed_system_fonts,
            )
        };

        let opt = |s: String| if s.is_empty() { None } else { Some(s) };

        let mut new_props = self.flow().map(|d| d.properties.clone()).unwrap_or_default();
        new_props.title = opt(title);
        new_props.creator = opt(creator);
        new_props.subject = opt(subject);
        new_props.keywords = opt(keywords);
        new_props.description = opt(description);
        new_props.category = opt(category);
        new_props.manager = opt(manager);
        new_props.company = opt(company);
        new_props.custom = custom;

        let mut commands = Vec::new();
        if self.flow().map(|d| &d.properties) != Some(&new_props) {
            commands.push(ibis_doc_model::FlowCommand::SetDocumentProperties(new_props));
        }
        if let Some(doc) = self.flow() {
            if doc.embed_true_type_fonts != embed_tt || doc.embed_system_fonts != embed_sys || doc.save_subset_fonts != save_sub {
                commands.push(ibis_doc_model::FlowCommand::SetFontEmbedding {
                    embed_true_type_fonts: embed_tt,
                    embed_system_fonts: embed_sys,
                    save_subset_fonts: save_sub,
                });
            }
        }
        if !commands.is_empty() && self.run_flow(commands, cx) {
            // Also trigger fields update so document fields (AUTHOR, TITLE, etc.) reflect the change
            self.update_fields(true, cx);
            if let Some(p) = self.doc_state_mut().and_then(|s| s.helper.properties.as_mut()) {
                p.applied = true;
                p.message = text("docx.properties-panel.document-properties-updated").to_string();
            }
            cx.notify();
        }
    }

    pub(crate) fn apply_doc_properties_ok(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.apply_doc_properties(cx);
        self.close_dialog(window, cx);
    }

    /// Render the Document Properties sidebar panel.
    pub fn doc_properties_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let p = self.doc_state()?.helper.properties.as_ref()?;
        let theme = cx.theme();
        let ui = p.ui.clone();

        let mark = |id: &str, child: AnyElement| {
            let ui = ui.clone();
            let id = id.to_string();
            div()
                .relative()
                .child(child)
                .child(canvas(|_, _, _| {}, move |bounds, _, _, _| {
                    ui.borrow_mut().insert(id.clone(), bounds);
                }).absolute().top_0().left_0().size_full())
                .into_any_element()
        };
        let stat_item = |label: &'static str, value: i64| {
            h_flex()
                .justify_between()
                .items_center()
                .py(px(2.))
                .child(div().text_sm().text_color(theme.muted_foreground).child(text(label)))
                .child(div().text_sm().font_weight(FontWeight::MEDIUM).text_color(theme.foreground).child(format!("{}{}", if value < 0 { "-" } else { "" }, crate::shell::ribbon::thousands(value.unsigned_abs() as usize))))
        };

        let meta_item = |label: &'static str, val: &str| {
            let val_str: SharedString = if val.is_empty() { "-".into() } else { val.to_string().into() };
            h_flex()
                .justify_between()
                .items_center()
                .py(px(2.))
                .child(div().text_sm().text_color(theme.muted_foreground).child(text(label)))
                .child(div().text_sm().text_color(theme.foreground).child(val_str))
        };

        let field_input = |id: &'static str, label: &'static str, entity: &Entity<InputState>| {
            div().py(px(3.)).child(crate::shell::chrome::control_row(text(label), mark(id, crate::shell::chrome::text_field(entity).full_width().into_any_element())))
        };

        let mut body = v_flex()
            .gap_2()
            .px(px(16.))
            .py(px(8.)).p_0();

        // 統計・メタ情報セクション
        let stats_box = v_flex()
            .gap_1()
            .p(px(8.))
            .rounded(px(4.))
            .bg(theme.title_bar_border.opacity(0.15))
            .child(stat_item("docx.help-panels.pages", p.stats.pages as i64))
            .child(stat_item("docx.help-panels.words", p.stats.words as i64))
            .child(stat_item("docx.help-panels.characters", p.stats.characters_with_spaces as i64))
            .child(meta_item("pptx.properties-panel.created", &crate::clock::format_local_datetime(&p.created)))
            .child(meta_item("pptx.properties-panel.modified", &crate::clock::format_local_datetime(&p.modified)))
            .child(meta_item("docx.properties-panel.last-printed", &crate::clock::format_local_datetime(&p.last_printed)))
            .child(meta_item("docx.properties-panel.revision", &p.revision));

        body = body.child(stats_box);

        // プロパティ入力フィールド群
        body = body
            .child(field_input("title", "_shell.title", &p.title))
            .child(field_input("creator", "pptx.properties-panel.author", &p.creator))
            .child(field_input("subject", "pptx.properties-panel.subject", &p.subject))
            .child(field_input("keywords", "docx.properties-panel.keywords", &p.keywords))
            .child(field_input("description", "_shell.comment", &p.description))
            .child(field_input("company", "docx.properties-panel.company", &p.company))
            .child(field_input("manager", "docx.properties-panel.manager", &p.manager))
            .child(field_input("category", "docx.properties-panel.category", &p.category));

        // カスタムプロパティセクション
        let mut custom_section = v_flex().gap_1().py(px(4.));
        custom_section = custom_section.child(
            div().text_sm().font_weight(FontWeight::BOLD).text_color(theme.foreground).child(text("pptx.properties-panel.custom-properties"))
        );
        for (ix, prop) in p.custom_properties.iter().enumerate() {
            let val_str = match &prop.value {
                ibis_doc_model::CustomPropertyValue::Text(s) => s.clone(),
                ibis_doc_model::CustomPropertyValue::Number(s) => s.clone(),
                ibis_doc_model::CustomPropertyValue::Bool(b) => (if *b { "true" } else { "false" }).to_string(),
                ibis_doc_model::CustomPropertyValue::DateTime(s) => crate::clock::format_local_datetime(s),
            };
            let prop_name = prop.name.clone();
            let row = h_flex()
                .justify_between()
                .items_center()
                .py(px(2.))
                .px(px(4.))
                .rounded(px(3.))
                .bg(theme.title_bar_border.opacity(0.1))
                .child(
                    h_flex()
                        .gap_1()
                        .child(div().text_sm().font_weight(FontWeight::MEDIUM).text_color(theme.foreground).child(SharedString::from(prop_name)))
                        .child(div().text_sm().text_color(theme.muted_foreground).child(": "))
                        .child(div().text_sm().text_color(theme.foreground).child(SharedString::from(val_str)))
                )
                .child(
                    mark(
                        &format!("remove_custom_{ix}"),
                        crate::shell::chrome::destructive_button(("remove_custom", ix),cx)
                            .small()
                            .label(text("×"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.remove_doc_custom_property(ix, cx);
                            }))
                            .into_any_element(),
                    )
                );
            custom_section = custom_section.child(row);
        }

        // カスタムプロパティ追加フォーム
        let add_row = h_flex()
            .gap_1()
            .items_center()
            .pt(px(2.))
            // ui-row-ok: the name and the value of a new custom property, side by side as the columns of the list above them
            .child(div().flex_1().child(mark("new_custom_name", crate::shell::chrome::text_field(&p.new_custom_name).full_width().into_any_element())))
            // ui-row-ok: (the value column of the same new property)
            .child(div().flex_1().child(mark("new_custom_val", crate::shell::chrome::text_field(&p.new_custom_val).full_width().into_any_element())))
            .child(
                mark(
                    "add_custom",
                    crate::shell::chrome::action_button("add_custom")
                        .secondary()
                        .small()
                        .label(text("fix.common.add"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.add_doc_custom_property(window, cx);
                        }))
                        .into_any_element(),
                )
            );
        custom_section = custom_section.child(add_row);
        body = body.child(custom_section);

        // フォントの埋め込み (DOCX-OPTIONS-013 / DocProperties)
        let embed_fonts = p.embed_true_type_fonts;
        let save_subset = p.save_subset_fonts;
        let embed_system = p.embed_system_fonts;
        let font_embed_section = v_flex()
            .gap_1()
            .py(px(4.))
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme.foreground)
                    .child(text("docx.properties-panel.fonts-section"))
            )
            .child(crate::shell::chrome::checkbox_row("", [mark(
                    "embed_fonts",
                    checkbox_button("docx-doc-props-embed-fonts", text("docx.options.font.embed"), embed_fonts, false,
                        cx.listener(move |this, _, _, cx| {
                            this.toggle_doc_properties_embed_fonts(!embed_fonts, cx);
                        }))
                        .into_any_element(),
                )]))
            .child(crate::shell::chrome::checkbox_row("", [mark(
                    "save_subset_fonts",
                    checkbox_button("docx-doc-props-save-subset", text("docx.options.font.save-subset"), save_subset, !embed_fonts,
                        cx.listener(move |this, _, _, cx| {
                            this.toggle_doc_properties_save_subset_fonts(!save_subset, cx);
                        }))
                        .into_any_element(),
                )]))
            .child(crate::shell::chrome::checkbox_row("", [mark(
                    "embed_system_fonts",
                    checkbox_button("docx-doc-props-embed-system", text("docx.options.font.embed-system"), !embed_system, !embed_fonts,
                        cx.listener(move |this, _, _, cx| {
                            this.toggle_doc_properties_embed_system_fonts(!embed_system, cx);
                        }))
                        .into_any_element(),
                )]));
        body = body.child(font_embed_section);

        if !p.message.is_empty() {
            body = body.child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(SharedString::from(p.message.clone()))
            );
        }

        // アクションボタン
        let applied = p.applied;
        let ui_apply = ui.clone();
        let footer = crate::shell::chrome::ActionBar::ok_close_apply(
            "docx-properties",
            applied,
            cx.listener(|this, _, window, cx| this.apply_doc_properties_ok(window, cx)),
            cx.listener(|this, _, window, cx| this.close_dialog(window, cx)),
            cx.listener(|this, _, _, cx| this.apply_doc_properties(cx)),
        )
        .ok_id("apply_properties")
        .cancel_id(if applied { "dialog-close" } else { "dialog-cancel" })
        .apply_id("docx-properties-apply-keep")
        .on_bounds_for("apply_properties", move |b, _, _| {
            ui_apply.borrow_mut().insert("apply_properties".to_string(), b);
        });

        Some(SidebarPanel::with_footer(text("docx.help-panels.document-properties"), body.into_any_element(), footer))
    }
}

/// 挿入 > 相互参照… (Word's 相互参照 Cross-reference dialog):
/// 参照する項目（見出し、ブックマーク、脚注、文末脚注、図表番号）、
/// 挿入する参照内容（テキスト、ページ番号、段落番号、注番号、番号とラベルのみ）、
/// 対象項目一覧、ハイパーリンクとして挿入のチェックボックス、挿入ボタン。
pub(crate) struct CrossReferencePanel {
    pub(crate) ref_type: ibis_doc_model::CrossReferenceType,
    pub(crate) ref_kind: ibis_doc_model::CrossReferenceKind,
    pub(crate) chosen_index: Option<usize>,
    pub(crate) hyperlink: bool,
    pub(crate) targets: Vec<ibis_doc_model::CrossReferenceTarget>,
    pub(crate) message: String,
    pub(crate) ui: std::rc::Rc<std::cell::RefCell<std::collections::BTreeMap<String, Bounds<Pixels>>>>,
}

#[ibis_office_macros::editor_ext(HelpPanelsExt7)]
impl BaseEditor {
    pub fn open_cross_reference_panel(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(s)=self.doc_state_mut(){s.tab_edit=None;}
        let targets = self.flow().map(|d| ibis_doc_model::cross_reference_targets(d, ibis_doc_model::CrossReferenceType::Heading)).unwrap_or_default();
        let chosen_index = if targets.is_empty() { None } else { Some(0) };
        let panel = CrossReferencePanel {
            ref_type: ibis_doc_model::CrossReferenceType::Heading,
            ref_kind: ibis_doc_model::CrossReferenceKind::Text,
            chosen_index,
            hyperlink: true,
            targets,
            message: String::new(),
            ui: Default::default(),
        };
        if let Some(state) = self.doc_state_mut() {
            state.font_edit = None;
            state.color_edit = None;
            state.paragraph_edit = None;
            state.tab_edit = None;
            state.picture_edit = None;
            state.table_size = None;
            state.style_edit = None;
            state.link = None;
            state.find = None;
            state.comments = None;
            state.helper.page_setup = None;
            state.helper.notes = None;
            state.helper.bookmarks = None;
            state.helper.watermark = None;
            state.helper.new_style = None;
            state.helper.word_count = None;
            state.helper.field = None;
            state.helper.caption = None;
            state.helper.properties = None;
            state.helper.cross_reference = Some(panel);
        }
        self.sidebar_open = true;
        cx.notify();
    }

    pub(crate) fn choose_cross_reference_type(&mut self, ref_type: ibis_doc_model::CrossReferenceType, cx: &mut Context<Self>) {
        let targets = self.flow().map(|d| ibis_doc_model::cross_reference_targets(d, ref_type)).unwrap_or_default();
        let chosen_index = if targets.is_empty() { None } else { Some(0) };
        let default_kind = match ref_type {
            ibis_doc_model::CrossReferenceType::Heading | ibis_doc_model::CrossReferenceType::Bookmark => ibis_doc_model::CrossReferenceKind::Text,
            ibis_doc_model::CrossReferenceType::Footnote | ibis_doc_model::CrossReferenceType::Endnote => ibis_doc_model::CrossReferenceKind::NoteNumber,
            ibis_doc_model::CrossReferenceType::Caption => ibis_doc_model::CrossReferenceKind::LabelAndNumber,
        };
        if let Some(panel) = self.doc_state_mut().and_then(|s| s.helper.cross_reference.as_mut()) {
            panel.ref_type = ref_type;
            panel.ref_kind = default_kind;
            panel.chosen_index = chosen_index;
            panel.targets = targets;
            panel.message.clear();
        }
        cx.notify();
    }

    pub(crate) fn choose_cross_reference_kind(&mut self, kind: ibis_doc_model::CrossReferenceKind, cx: &mut Context<Self>) {
        if let Some(panel) = self.doc_state_mut().and_then(|s| s.helper.cross_reference.as_mut()) {
            panel.ref_kind = kind;
        }
        cx.notify();
    }

    pub(crate) fn select_cross_reference_item(&mut self, idx: usize, cx: &mut Context<Self>) {
        if let Some(panel) = self.doc_state_mut().and_then(|s| s.helper.cross_reference.as_mut()) {
            panel.chosen_index = Some(idx);
        }
        cx.notify();
    }

    pub(crate) fn toggle_cross_reference_hyperlink(&mut self, cx: &mut Context<Self>) {
        if let Some(panel) = self.doc_state_mut().and_then(|s| s.helper.cross_reference.as_mut()) {
            panel.hyperlink = !panel.hyperlink;
        }
        cx.notify();
    }

    pub(crate) fn apply_cross_reference(&mut self, cx: &mut Context<Self>) {
        let Some(panel) = self.doc_state().and_then(|s| s.helper.cross_reference.as_ref()) else { return };
        let Some(idx) = panel.chosen_index else { return };
        let Some(target) = panel.targets.get(idx).cloned() else { return };
        let ref_type = panel.ref_type;
        let ref_kind = panel.ref_kind;
        let hyperlink = panel.hyperlink;

        let Some((start, _)) = self.ordered_selection() else { return };
        let Some(doc) = self.flow() else { return };

        let Some(commands) = ibis_doc_model::insert_cross_reference_target(doc, start, &target, ref_type, ref_kind, hyperlink) else { return };
        if self.run_flow(commands, cx) {
            self.set_caret(ibis_doc_model::FlowPos::new(start.para, start.offset + 1), false, cx);
            if let Some(panel) = self.doc_state_mut().and_then(|s| s.helper.cross_reference.as_mut()) {
                panel.message = text("docx.cross-reference.inserted").to_string();
            }
        }
        cx.notify();
    }

    pub fn cross_reference_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let panel = self.doc_state()?.helper.cross_reference.as_ref()?;
        let theme = cx.theme();
        let ref_type = panel.ref_type;
        let ref_kind = panel.ref_kind;
        let chosen_index = panel.chosen_index;
        let hyperlink = panel.hyperlink;
        let targets = panel.targets.clone();
        let message = panel.message.clone();

        let mark = |id: &str, child: AnyElement| {
            let ui = panel.ui.clone();
            let id = id.to_string();
            div()
                .relative()
                .child(child)
                .child(canvas(|_, _, _| {}, move |bounds, _, _, _| {
                    ui.borrow_mut().insert(id.clone(), bounds);
                }).absolute().top_0().left_0().size_full())
                .into_any_element()
        };
        let mark_action = |id: &str, action: crate::shell::chrome::ActionDefinition| {
            let ui = panel.ui.clone();
            let id = id.to_string();
            action.on_bounds(move |bounds, _, _| {
                    ui.borrow_mut().insert(id.clone(), bounds);
                })
        };

        let mut body = v_flex().gap_3().px(px(14.)).py(px(10.)).p_0();

        // 1. 参照する項目（Reference Type）
        let types: [(ibis_doc_model::CrossReferenceType, &'static str); 5] = [
            (ibis_doc_model::CrossReferenceType::Heading, "docx.cross-reference.type.heading"),
            (ibis_doc_model::CrossReferenceType::Bookmark, "docx.cross-reference.type.bookmark"),
            (ibis_doc_model::CrossReferenceType::Footnote, "docx.cross-reference.type.footnote"),
            (ibis_doc_model::CrossReferenceType::Endnote, "docx.cross-reference.type.endnote"),
            (ibis_doc_model::CrossReferenceType::Caption, "docx.cross-reference.type.caption"),
        ];
        let type_buttons: Vec<AnyElement> = (types).into_iter().map(|(t, label_key)| {
            let is_sel = ref_type == t;
            let btn_id = format!("xref-type-{}", label_key.strip_prefix("docx.cross-reference.type.").unwrap_or(label_key));
            (
                mark(&btn_id,
                    radio_button(SharedString::from(btn_id.clone()), is_sel, false, text(label_key), cx.listener(move |this, _, _, cx| {
                            this.choose_cross_reference_type(t, cx);
                        }))
                        .into_any_element()
                )
            ).into_any_element()}).collect();
        body = body.child(
            v_flex().gap_1()
                .child(div().text_sm().text_color(theme.muted_foreground).child(text("docx.cross-reference.type")))
                .child(crate::shell::chrome::radio_group_row("", type_buttons))
        );

        // 2. 挿入する参照内容（Reference Content Kind）
        let available_kinds: Vec<(ibis_doc_model::CrossReferenceKind, &'static str)> = match ref_type {
            ibis_doc_model::CrossReferenceType::Heading => vec![
                (ibis_doc_model::CrossReferenceKind::Text, "docx.cross-reference.kind.text"),
                (ibis_doc_model::CrossReferenceKind::PageNumber, "docx.cross-reference.kind.page"),
                (ibis_doc_model::CrossReferenceKind::ParagraphNumber, "docx.cross-reference.kind.paragraph"),
                (ibis_doc_model::CrossReferenceKind::RelativePosition, "docx.cross-reference.kind.relative"),
            ],
            ibis_doc_model::CrossReferenceType::Bookmark => vec![
                (ibis_doc_model::CrossReferenceKind::Text, "docx.cross-reference.kind.text"),
                (ibis_doc_model::CrossReferenceKind::PageNumber, "docx.cross-reference.kind.page"),
                (ibis_doc_model::CrossReferenceKind::RelativePosition, "docx.cross-reference.kind.relative"),
            ],
            ibis_doc_model::CrossReferenceType::Footnote | ibis_doc_model::CrossReferenceType::Endnote => vec![
                (ibis_doc_model::CrossReferenceKind::NoteNumber, "docx.cross-reference.kind.note"),
                (ibis_doc_model::CrossReferenceKind::PageNumber, "docx.cross-reference.kind.page"),
                (ibis_doc_model::CrossReferenceKind::RelativePosition, "docx.cross-reference.kind.relative"),
            ],
            ibis_doc_model::CrossReferenceType::Caption => vec![
                (ibis_doc_model::CrossReferenceKind::LabelAndNumber, "docx.cross-reference.kind.label_number"),
                (ibis_doc_model::CrossReferenceKind::Text, "docx.cross-reference.kind.entire_caption"),
                (ibis_doc_model::CrossReferenceKind::CaptionText, "docx.cross-reference.kind.caption_text"),
                (ibis_doc_model::CrossReferenceKind::PageNumber, "docx.cross-reference.kind.page"),
                (ibis_doc_model::CrossReferenceKind::RelativePosition, "docx.cross-reference.kind.relative"),
            ],
        };
        let kind_buttons: Vec<AnyElement> = (available_kinds).into_iter().map(|(k, label_key)| {
            let is_sel = ref_kind == k;
            let btn_id = format!("xref-kind-{}", label_key.strip_prefix("docx.cross-reference.kind.").unwrap_or(label_key));
            (
                mark(&btn_id,
                    radio_button(SharedString::from(btn_id.clone()), is_sel, false, text(label_key), cx.listener(move |this, _, _, cx| {
                            this.choose_cross_reference_kind(k, cx);
                        }))
                        .into_any_element()
                )
            ).into_any_element()}).collect();
        body = body.child(
            v_flex().gap_1()
                .child(div().text_sm().text_color(theme.muted_foreground).child(text("docx.cross-reference.kind")))
                .child(crate::shell::chrome::radio_group_row("", kind_buttons))
        );

        // 3. ハイパーリンクチェックボックス
        body = body.child(crate::shell::chrome::checkbox_row("", [mark(
            "xref-hyperlink",
            checkbox_button("xref-hyperlink", text("docx.cross-reference.hyperlink"), hyperlink, false,
                cx.listener(|this, _, _, cx| {
                    this.toggle_cross_reference_hyperlink(cx);
                }))
                .into_any_element(),
        )]));

        // 4. 対象項目リスト
        let mut list_container = v_flex().gap_1();

        if targets.is_empty() {
            list_container = list_container.child(
                div()
                    .px(px(8.))
                    .py(px(4.))
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(text("docx.cross-reference.empty"))
            );
        } else {
            for (idx, target) in targets.into_iter().enumerate() {
                let is_sel = chosen_index == Some(idx);
                let item_id = format!("xref-item-{idx}");
                body = body.child(mark(
                    &item_id,
                    h_flex().id(SharedString::from(item_id.clone())).w_full().p_2().text_sm().cursor_pointer()
                        .when(is_sel,|d|d.bg(rgb(crate::shell::chrome::SELECTED_ROW_BG)))
                        .child(target.label)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.select_cross_reference_item(idx, cx);
                        }))
                        .into_any_element()
                ));
            }
        }
        body = body.child(list_container);

        // メッセージ
        if !message.is_empty() {
            body = body.child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(SharedString::from(message))
            );
        }

        // 5. アクションボタン
        let mut actions = crate::shell::chrome::action_bar();
        if chosen_index.is_some() {
            actions = actions.action(mark_action("xref-insert", crate::shell::chrome::ActionDefinition::new("xref-insert", text("docx.cross-reference.insert"), crate::shell::chrome::ActionButtonKind::Primary)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.apply_cross_reference(cx);
                    }))));
        }
        actions = actions.action(crate::shell::chrome::dialog_cancel_definition(cx));


        Some(SidebarPanel::with_footer(text("docx.cross-reference.title"), body.into_any_element(), actions))
    }

    /// 挿入 > 目次 > 目次の更新…: Word の「目次の更新」ダイアログ（パネル）を開く。
    pub fn open_update_toc_panel(&mut self, cx: &mut Context<Self>) {
        if let Some(s)=self.doc_state_mut(){s.tab_edit=None;}
        if let Some(s) = self.doc_state_mut() {
            s.find = None;
            s.link = None;
            s.style_edit = None;
            s.font_edit = None;
            s.color_edit = None;
            s.paragraph_edit = None;
            s.picture_edit = None;
            s.table_size = None;
            s.comments = None;
            s.ruby = None;
            s.text_box = None;
            s.merge = None;
            s.accessibility_panel = false;
            s.selection_pane = false;
            s.helper = HelpPanels::default();
            s.helper.update_toc = Some(UpdateTocPanel { kind: UpdateTocKind::PageNumbersOnly });
        }
        self.sidebar_open = true;
        cx.notify();
    }

    /// 目次の更新パネルを閉じる。
    pub fn close_update_toc_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(s) = self.doc_state_mut() {
            s.helper.update_toc = None;
        }
        self.close_dialog(window, cx);
    }

    /// 目次の更新パネルのオプション（ページ番号のみ / 目次全体）を設定。
    pub(crate) fn set_update_toc_kind(&mut self, kind: UpdateTocKind, cx: &mut Context<Self>) {
        if let Some(p) = self.doc_state_mut().and_then(|s| s.helper.update_toc.as_mut()) {
            p.kind = kind;
        }
        cx.notify();
    }

    /// 目次の更新パネルの現在の選択（kind）を取得。
    pub(crate) fn update_toc_kind(&self) -> Option<UpdateTocKind> {
        self.doc_state().and_then(|s| s.helper.update_toc.as_ref()).map(|p| p.kind)
    }

    /// 目次の更新パネルの「OK」実行：選択されたオプションで更新を適用。
    pub(crate) fn apply_update_toc_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let kind = self.update_toc_kind().unwrap_or_default();
        self.close_update_toc_panel(window, cx);
        match kind {
            UpdateTocKind::PageNumbersOnly => {
                self.update_toc_page_numbers_only(cx);
            }
            UpdateTocKind::EntireTable => {
                self.update_toc(None, cx);
            }
        }
    }

    /// Render the Update Table of Contents sidebar panel.
    pub fn update_toc_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let p = self.doc_state()?.helper.update_toc.as_ref()?;
        let current_kind = p.kind;
        let theme = cx.theme();

        let mut body = v_flex().gap_3().p_3().p_0();

        // 1. 説明プロンプト
        body = body.child(
            div()
                .text_sm()
                .text_color(theme.foreground)
                .child(text("docx.table-of-contents.update-dialog.prompt"))
        );

        // 2. ラジオ選択肢: ページ番号だけを更新する
        let is_pages = current_kind == UpdateTocKind::PageNumbersOnly;
        let pages_btn = radio_button("toc-update-radio-pages", is_pages, false, text("docx.table-of-contents.update-page-numbers-only"), cx.listener(|this, _, _, cx| {
                this.set_update_toc_kind(UpdateTocKind::PageNumbersOnly, cx);
            }));


        // 3. ラジオ選択肢: 目次をすべて更新する
        let is_entire = current_kind == UpdateTocKind::EntireTable;
        let entire_btn = radio_button("toc-update-radio-entire", is_entire, false, text("docx.table-of-contents.update-entire-table"), cx.listener(|this, _, _, cx| {
                this.set_update_toc_kind(UpdateTocKind::EntireTable, cx);
            }));
        body = body.child(crate::shell::chrome::radio_group_row("", vec![(pages_btn).into_any_element(), (entire_btn).into_any_element()]));

        // 4. アクションボタン: OK / キャンセル
        let actions = crate::shell::chrome::action_bar()
            .action(
                crate::shell::chrome::ActionDefinition::new("toc-update-ok", text("docx.table-of-contents.update-ok"), crate::shell::chrome::ActionButtonKind::Primary)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.apply_update_toc_panel(window, cx);
                    }))
            )
            .action(
                crate::shell::chrome::ActionDefinition::new("toc-update-cancel", text("docx.table-of-contents.update-cancel"), crate::shell::chrome::ActionButtonKind::Normal)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.close_update_toc_panel(window, cx);
                    }))
            );


        Some(SidebarPanel::with_footer(text("docx.table-of-contents.update-dialog.title"), body.into_any_element(), actions))
    }
}

/// 校閲 > ユーザー情報… (Word Options > 全般: ユーザー設定 DOCX-OPTIONS-003):
/// ユーザー名と頭文字の編集・適用・既定値リセット。
pub(crate) struct UserInfoPanel {
    pub(crate) name_input: Entity<InputState>,
    pub(crate) initials_input: Entity<InputState>,
}

#[ibis_office_macros::editor_ext(HelpPanelsExt8)]
impl BaseEditor {
    /// Open the User Information sidebar panel.
    pub fn open_user_info_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(s)=self.doc_state_mut(){s.tab_edit=None;}
        let cur_name = self.user_name();
        let cur_inits = self.user_initials();

        let name_input = cx.new(|cx| InputState::new(window, cx).default_value(cur_name).placeholder(text("docx.user-info.name-placeholder")));
        let initials_input = cx.new(|cx| InputState::new(window, cx).default_value(cur_inits).placeholder(text("docx.user-info.initials-placeholder")));

        let panel = UserInfoPanel {
            name_input,
            initials_input,
        };

        if let Some(s) = self.doc_state_mut() {
            s.find = None;
            s.link = None;
            s.style_edit = None;
            s.font_edit = None;
            s.color_edit = None;
            s.paragraph_edit = None;
            s.picture_edit = None;
            s.table_size = None;
            s.comments = None;
            s.ruby = None;
            s.text_box = None;
            s.merge = None;
            s.helper = HelpPanels::default();
            s.helper.user_info = Some(panel);
        }
        self.sidebar_open = true;
        cx.notify();
    }

    /// Close the User Information sidebar panel.
    pub(crate) fn close_user_info_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(s) = self.doc_state_mut() {
            s.helper.user_info = None;
        }
        self.close_dialog(window, cx);
    }

    /// Apply custom user name and initials from the panel.
    pub(crate) fn apply_user_info_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.doc_state().and_then(|s| s.helper.user_info.as_ref()) else { return };
        let name_val = p.name_input.read(cx).value().trim().to_string();
        let inits_val = p.initials_input.read(cx).value().trim().to_string();

        let name_opt = if name_val.is_empty() { None } else { Some(name_val) };
        let inits_opt = if inits_val.is_empty() { None } else { Some(inits_val) };

        self.set_user_info(name_opt, inits_opt, cx);

        if let Some(s) = self.doc_state_mut() {
            s.helper.user_info = None;
        }
        self.close_dialog(window, cx);
    }

    /// Reset user name and initials to system default.
    pub(crate) fn reset_user_info_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_user_info(None, None, cx);
        let def_name = crate::shell::user_name::default_user_name();
        let def_inits = crate::shell::user_name::initials(&def_name);

        if let Some(p) = self.doc_state().and_then(|s| s.helper.user_info.as_ref()) {
            p.name_input.update(cx, |i, cx| i.set_value(&def_name, window, cx));
            p.initials_input.update(cx, |i, cx| i.set_value(&def_inits, window, cx));
        }
        cx.notify();
    }

    /// Render the User Information panel element.
    pub fn user_info_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let p = self.doc_state()?.helper.user_info.as_ref()?;
        let theme = cx.theme();

        let mut body = v_flex().gap_3().p_3().p_0();

        body = body.child(
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(text("docx.user-info.description"))
        );

        // ユーザー名
        body = body.child(
            v_flex()
                .gap_1()
                .child(crate::shell::chrome::text_field_row(text("docx.user-info.name"), crate::shell::chrome::text_field(&p.name_input).full_width()))
        );

        // 頭文字
        body = body.child(
            v_flex()
                .gap_1()
                .child(crate::shell::chrome::text_field_row(text("docx.user-info.initials"), crate::shell::chrome::text_field(&p.initials_input).full_width()))
        );

        // アクションボタン: 適用 / 既定に戻す / キャンセル
        let actions=crate::shell::chrome::action_bar().flex_nowrap()
            .action(crate::shell::chrome::ActionDefinition::new("user-info-apply", text("docx.user-info.apply"), crate::shell::chrome::ActionButtonKind::Primary).on_click(cx.listener(|e,_,w,cx|e.apply_user_info_panel(w, cx))))
            .action(crate::shell::chrome::ActionDefinition::new("user-info-cancel", text("docx.user-info.cancel"), crate::shell::chrome::ActionButtonKind::Normal).on_click(cx.listener(|e,_,w,cx|e.close_user_info_panel(w, cx))))
            .action(crate::shell::chrome::ActionDefinition::new("user-info-reset", text("docx.user-info.reset-default"), crate::shell::chrome::ActionButtonKind::Normal).on_click(cx.listener(|e,_,w,cx|e.reset_user_info_panel(w,cx))));


        Some(SidebarPanel::with_footer(text("docx.user-info.title"), body.into_any_element(), actions))
    }
}



