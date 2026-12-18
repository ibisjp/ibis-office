// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! What a document's window keeps over the files loaded into it: the view settings and the options that are the
//! window's and not the file's (the rulers, the formatting marks, the white space between pages, how text is pasted,
//! the user's name, the print options). The shell makes one with the window's editor (`FormatEditor::new_prefs`) and
//! never looks into it. What the open document itself has is `State`, which is new with every file; nothing here is
//! written to the settings file.
use crate::shell::editor::BaseEditor;

/// Word Options > 詳細設定 > 切り取り、コピー、貼り付け: 貼付の既定動作 (DOCX-OPTIONS-006).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum DefaultPasteMode {
    /// 元の書式を保持 (Keep Source Formatting, Word既定値).
    #[default]
    KeepSourceFormatting,
    /// 書式を統合 (Merge Formatting / 貼り付け先の書式に合わせる).
    MergeFormatting,
    /// テキストのみ保持 (Keep Text Only).
    KeepTextOnly,
}

/// 編集記号の表示設定 (DOCX-OPTIONS-008: Word Options > 表示 > 常に画面に表示する編集記号).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FormattingMarksOptions {
    /// 常に表示する: タブ (→)
    pub(crate) show_tabs: bool,
    /// 常に表示する: スペース (·, □)
    pub(crate) show_spaces: bool,
    /// 常に表示する: 段落記号 (¶)
    pub(crate) show_paragraph_marks: bool,
    /// 常に表示する: 任意指定の改行 / 手動改行 (↵)
    pub(crate) show_line_breaks: bool,
    /// 常に表示する: 隠し文字 (下線点線)
    pub show_hidden_text: bool,
    /// 常に表示する: 任意指定のハイフン (¬)
    pub(crate) show_optional_hyphens: bool,
    /// 常に表示する: アンカー（オブジェクトの位置、⚓）
    pub(crate) show_object_anchors: bool,
}

impl Default for FormattingMarksOptions {
    /// What the settings say (ツール > 設定… > ドキュメント > 編集記号: GitHub issue #262), Word's where there is none.
    fn default() -> Self {
        let on = crate::shell::settings_dialog::docx_mark_shown;
        Self {
            show_tabs: on("docx.marks.tabs"),
            show_spaces: on("docx.marks.spaces"),
            show_paragraph_marks: on("docx.marks.paragraph"),
            show_line_breaks: on("docx.marks.line-breaks"),
            show_hidden_text: on("docx.marks.hidden-text"),
            show_optional_hyphens: on("docx.marks.optional-hyphens"),
            show_object_anchors: on("docx.marks.anchors"),
        }
    }
}

/// The colour the marks are drawn in: a bright light blue (it was grey; GitHub issue #262).
pub(crate) const MARK_COLOR: u32 = 0x4dc3ff;

/// For the browser tests (`web-test`; #331): whether any editing mark is shown in this window now (a view-only window has its own switches, off at first).
pub fn marks_visible_for_tests(editor: &crate::shell::editor::BaseEditor) -> bool {
    let (open, options) = editor.marks_state();
    options.any_visible(open)
}

impl FormattingMarksOptions {
    /// No item.
    pub(crate) const NONE: Self = Self { show_tabs: false, show_spaces: false, show_paragraph_marks: false, show_line_breaks: false, show_hidden_text: false, show_optional_hyphens: false, show_object_anchors: false };

    pub(crate) fn is_tabs_visible(&self, all_open: bool) -> bool {
        all_open || self.show_tabs
    }
    pub(crate) fn is_spaces_visible(&self, all_open: bool) -> bool {
        all_open || self.show_spaces
    }
    pub(crate) fn is_paragraph_marks_visible(&self, all_open: bool) -> bool {
        all_open || self.show_paragraph_marks
    }
    pub(crate) fn is_line_breaks_visible(&self, all_open: bool) -> bool {
        all_open || self.show_line_breaks
    }
    pub(crate) fn is_hidden_text_visible(&self, all_open: bool) -> bool {
        all_open || self.show_hidden_text
    }
    pub(crate) fn is_optional_hyphens_visible(&self, all_open: bool) -> bool {
        all_open || self.show_optional_hyphens
    }
    pub(crate) fn is_object_anchors_visible(&self, all_open: bool) -> bool {
        all_open || self.show_object_anchors
    }
    pub(crate) fn any_visible(&self, all_open: bool) -> bool {
        all_open || self.show_tabs || self.show_spaces || self.show_paragraph_marks || self.show_line_breaks || self.show_hidden_text || self.show_optional_hyphens || self.show_object_anchors
    }
}

/// The document's settings of one window. They stay when another file is loaded into the window, of whatever kind.
pub struct Prefs {
    /// The ruler (ルーラー) is shown.
    pub ruler_open: bool,
    /// The vertical ruler (垂直ルーラー) is shown (DOCX-VIEW-012).
    pub vertical_ruler_open: bool,
    /// The formatting marks (編集記号) are shown.
    pub(crate) formatting_marks_open: bool,
    /// 常に画面に表示する編集記号オプション (DOCX-OPTIONS-008).
    pub(crate) formatting_marks_options: FormattingMarksOptions,
    /// A view-only window (`?view=1`, the host's read-only document: GitHub issue #331) has its own switches, off at first and kept in memory only: the state comes before the user's settings, and what is
    /// pressed there is never written to the settings (the browser's `localStorage` is the page's, and a view of a document is not where the user's choice for editing is made).
    pub(crate) view_marks_open: bool,
    pub(crate) view_marks_options: FormattingMarksOptions,
    /// Whether the window was view-only when it last looked (a change resets the view-only switches and shows or hides the hidden text).
    pub(crate) view_only_seen: bool,
    /// How many changes of the marks' settings this window has read (`settings_dialog::docx_marks_generation`).
    pub(crate) marks_generation: u64,
    /// UI language seen when `formatting_marks_options` was last loaded (`#438`: unset defaults depend on language).
    pub(crate) marks_language: crate::shell::i18n::Language,
    /// ページ間の余白の表示 (DOCX-VIEW-017). True displays normal page gaps and margins; false collapses page gaps into a thin dividing line.
    pub(crate) show_white_space: bool,
    /// 貼付の既定動作 (DOCX-OPTIONS-006).
    pub(crate) default_paste_mode: DefaultPasteMode,
    /// ユーザー名設定 (DOCX-OPTIONS-003).
    pub custom_user_name: Option<String>,
    /// ユーザー頭文字設定 (DOCX-OPTIONS-003).
    pub custom_user_initials: Option<String>,
    /// 印刷前にリンクされたデータを更新する (DOCX-OPTIONS-009).
    pub(crate) update_links_before_printing: bool,
    /// 印刷オプション: 背景の色とイメージを印刷する (DOCX-OPTIONS-010).
    pub(crate) print_backgrounds: bool,
    /// 印刷オプション: 隠し文字を印刷する (DOCX-OPTIONS-010).
    pub(crate) print_hidden_text: bool,
    /// 印刷オプション: 変更履歴とコメントを印刷する (DOCX-SEC-014).
    pub(crate) print_markup: bool,
    /// ヘッダー/フッター編集時に文書内のテキストを表示する (Word Header & Footer Tools > オプション > 文書内のテキストを表示).
    pub(crate) show_document_text: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            ruler_open: true,
            vertical_ruler_open: true,
            formatting_marks_open: false,
            formatting_marks_options: FormattingMarksOptions::default(),
            view_marks_open: false,
            view_marks_options: FormattingMarksOptions::NONE,
            view_only_seen: false,
            marks_generation: crate::shell::settings_dialog::docx_marks_generation(),
            marks_language: crate::shell::i18n::language(),
            show_white_space: true,
            default_paste_mode: DefaultPasteMode::default(),
            custom_user_name: None,
            custom_user_initials: None,
            update_links_before_printing: false,
            print_backgrounds: false,
            print_hidden_text: false,
            print_markup: true,
            show_document_text: true,
        }
    }
}

#[ibis_office_macros::editor_ext(PrefsExt)]
impl BaseEditor {
    /// The marks this window shows now: (the ¶ button is on, the items). A view-only window (#331) has its own switches, off at first; any other window the settings' and the window's.
    pub(crate) fn marks_state(&self) -> (bool, FormattingMarksOptions) {
        let prefs = self.doc_prefs();
        if self.is_view_only_window() { (prefs.view_marks_open, prefs.view_marks_options) } else { (prefs.formatting_marks_open, prefs.formatting_marks_options) }
    }

    /// Change the switches that are in use (the view-only window's, or the editing window's).
    pub(crate) fn edit_marks(&mut self, change: impl FnOnce(&mut bool, &mut FormattingMarksOptions)) {
        let view_only = self.is_view_only_window();
        let prefs = self.doc_prefs_mut();
        if view_only { change(&mut prefs.view_marks_open, &mut prefs.view_marks_options) } else { change(&mut prefs.formatting_marks_open, &mut prefs.formatting_marks_options) }
    }

    /// Whether the hidden text is shown now (it changes the layout).
    pub(crate) fn marks_show_hidden(&self) -> bool {
        let (open, options) = self.marks_state();
        options.is_hidden_text_visible(open)
    }

    /// The document's settings of this window (there whatever kind of file is open).
    pub fn doc_prefs(&self) -> &Prefs {
        self.format_prefs::<Prefs>()
    }

    pub(crate) fn doc_prefs_mut(&mut self) -> &mut Prefs {
        self.format_prefs_mut::<Prefs>()
    }
}
