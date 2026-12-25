// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Flowing documents (Word): paragraphs and tables that are laid out into
//! pages by the viewer, which knows the fonts' measures.
//!
//! Formatting is resolved when the document is read (styles, direct
//! formatting and theme fonts folded into each paragraph and run), so the
//! layout only has to break lines and pages.

use crate::drawing::{Rgb, Stroke};
use crate::geometry::{Emu, EmuSize};
use crate::merge::FieldMapData;
use crate::model::{MediaId, Shape};
use crate::text::FontAlign;

/// 複数ページ設定（見開きページ、袋とじ、本（袋とじ）、1枚に2ページ）
/// ECMA-376 Part 1 §17.15.1.58 (mirrorMargins), §17.15.1.11 (bookFoldPrinting),
/// §17.15.1.12 (bookFoldRevPrinting), §17.15.1.70 (printTwoOnOne).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum MultiplePages {
    /// 通常 (Normal).
    #[default]
    Normal,
    /// 見開きページ (`w:mirrorMargins`).
    MirrorMargins,
    /// 袋とじ (`w:bookFoldPrinting`).
    BookFold,
    /// 本（袋とじ） (`w:bookFoldRevPrinting`).
    ReverseBookFold,
    /// 1枚に2ページ (`w:printTwoOnOne`).
    TwoOnOne,
}

impl MultiplePages {
    pub const ALL: [MultiplePages; 5] = [
        Self::Normal,
        Self::MirrorMargins,
        Self::BookFold,
        Self::ReverseBookFold,
        Self::TwoOnOne,
    ];

    /// Whether inside and outside margins are mirrored on facing pages.
    pub fn is_mirrored(&self) -> bool {
        matches!(self, Self::MirrorMargins | Self::BookFold | Self::ReverseBookFold)
    }

    /// Whether this multiple pages mode involves booklet printing.
    pub fn is_book_fold(&self) -> bool {
        matches!(self, Self::BookFold | Self::ReverseBookFold)
    }
}

/// Page size, margins and the distances of the header and footer from the
/// page's edges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageSetup {
    pub size: EmuSize,
    pub top: Emu,
    pub right: Emu,
    pub bottom: Emu,
    pub left: Emu,
    /// Exact top margin (`w:pgMar/@w:top < 0`, ECMA-376 §17.6.11): a tall header does not push the body down (K0192 Phase G, G-D5).
    pub top_exact: bool,
    /// Exact bottom margin (`w:pgMar/@w:bottom < 0`, ECMA-376 §17.6.11): a tall footer does not push the body up (K0192 Phase G, G-D5).
    pub bottom_exact: bool,
    pub header: Emu,
    pub footer: Emu,
    /// The line grid's pitch (`w:docGrid/@w:linePitch`), for paragraphs
    /// that snap to it; `None` without a grid.
    pub line_pitch: Option<Emu>,
    /// 文字ピッチ・字間 (`w:docGrid/@w:charSpace`).
    pub char_space: Option<Emu>,
    /// 文書グリッドの種類 (`w:docGrid/@w:type`).
    pub doc_grid_type: DocGridType,
    /// The number of the first page.
    pub first_page: u32,
    /// Page borders (`w:pgBorders`): top, right, bottom, left.
    pub borders: [Option<FlowBorder>; 4],
    /// The borders' `space` is from the text (the margins), else from the
    /// page's edges.
    pub borders_from_text: bool,
    /// とじしろ (`w:pgMar/@w:gutter`): added to the left margin (to the
    /// inside one with mirrored margins), or to the top with
    /// `gutter_at_top`.
    pub gutter: Emu,
    /// とじしろの位置: 上 (`w:gutterAtTop` in the settings: the document's).
    pub gutter_at_top: bool,
    /// 見開きページ (`w:mirrorMargins` in the settings: the document's): the
    /// left and right margins are the inside and outside ones, swapped on
    /// even pages.
    pub mirror_margins: bool,
    /// 複数ページ設定 (`w:mirrorMargins`, `w:bookFoldPrinting`, `w:bookFoldRevPrinting`, `w:printTwoOnOne`).
    pub multiple_pages: MultiplePages,
    /// 袋とじの印刷枚数 (`w:bookFoldPrintingSheets/@w:val`): None は「すべて」(all pages in 1 booklet)。
    pub book_fold_sheets: Option<u32>,
    /// 垂直方向の配置 (`w:vAlign`): where the body sits on its pages.
    pub v_align: PageVAlign,
    /// 脚注 and 文末脚注の設定 (`w:footnotePr`, `w:endnotePr`).
    pub footnotes: NoteSettings,
    pub endnotes: NoteSettings,
    /// The text's columns (段組み, `w:cols`).
    pub columns: PageColumns,
    /// 行番号 (`w:lnNumType`).
    pub line_numbers: Option<LineNumbers>,
    /// 文字列の方向 (`w:sectPr/w:textDirection`): across (`LrTb`), down with
    /// the lines right to left (`TbRl`, 縦書き) or up (`BtLr`).
    pub direction: CellDirection,
    /// 描画グリッド (the settings' `w:drawingGrid*`: the document's): the lines 表示 > グリッド線 draws.
    pub drawing_grid: DrawingGrid,
}

/// The drawing grid (描画グリッド; the settings' `w:drawingGridHorizontalSpacing`, `w:drawingGridVerticalSpacing`, `w:displayHorizontalDrawingGridEvery`,
/// `w:displayVerticalDrawingGridEvery`, `w:doNotUseMarginsForDrawingGridOrigin`, `w:drawingGridHorizontalOrigin`, `w:drawingGridVerticalOrigin`), which Word's 表示 > グリッド線
/// draws (not the document grid `w:docGrid`: #287). Word 365 on Windows, `Document.GridDistanceHorizontal` and the others of a file without each setting: 9 pt, every 1,
/// from the margins (the origin 85.05 pt, 99.2 pt = 1701, 1984 twips when the margins are not used and no origin is given). `Horizontal` is along the text (across writing: the
/// vertical lines' distance; vertical writing: the horizontal lines'), `Vertical` across it. Spacings and origins in EMU.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DrawingGrid {
    pub horizontal_spacing: Emu,
    pub vertical_spacing: Emu,
    /// A line is drawn every this many grid steps (0: no lines in that direction, Word 365).
    pub horizontal_every: u32,
    pub vertical_every: u32,
    /// The origin is the text area's corner (`w:doNotUseMarginsForDrawingGridOrigin` absent); else the paper's.
    pub origin_from_margins: bool,
    pub horizontal_origin: Emu,
    pub vertical_origin: Emu,
}

impl Default for DrawingGrid {
    fn default() -> Self {
        Self {
            horizontal_spacing: 9 * 12_700,
            vertical_spacing: 9 * 12_700,
            horizontal_every: 1,
            vertical_every: 1,
            origin_from_margins: true,
            horizontal_origin: 1701 * 635,
            vertical_origin: 1984 * 635,
        }
    }
}

/// 行番号 (`w:lnNumType`): every `count_by`th line numbered, from `start`,
/// `distance` (EMU; 0: Word's quarter inch) left of the text, counted again
/// on each page, in each section, or on through the document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineNumbers {
    pub count_by: u32,
    pub start: u32,
    pub distance: Emu,
    pub restart: LineNumberRestart,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineNumberRestart {
    #[default]
    NewPage,
    NewSection,
    Continuous,
}

/// A section's columns (`w:cols`): how many, their widths and the room
/// after each (EMU; equal when `w:equalWidth` is not off), and a line
/// between them (`w:sep`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageColumns {
    pub count: u8,
    /// Each column's width and the room after it, when not equal (up to
    /// [`PageColumns::MAX`]).
    pub widths: Option<[(Emu, Emu); PageColumns::MAX]>,
    /// The room between equal columns.
    pub space: Emu,
    pub separator: bool,
}

impl PageColumns {
    pub const MAX: usize = 12;

    /// The columns' left edges from the text's and widths, in `width` of
    /// text (EMU).
    pub fn layout(&self, width: Emu) -> Vec<(Emu, Emu)> {
        let n = (self.count as usize).clamp(1, Self::MAX);
        match &self.widths {
            Some(cols) => {
                let mut x = 0;
                cols[..n].iter().map(|&(w, space)| {
                    let at = x;
                    x += w + space;
                    (at, w)
                }).collect()
            }
            None => {
                let w = (width - self.space * (n as Emu - 1)) / n as Emu;
                (0..n).map(|i| (i as Emu * (w + self.space), w)).collect()
            }
        }
    }
}

impl Default for PageColumns {
    fn default() -> Self {
        Self { count: 1, widths: None, space: 425 * 635, separator: false }
    }
}

/// How notes are numbered and placed (`w:footnotePr` / `w:endnotePr`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoteSettings {
    pub format: NoteFormat,
    /// `w:numStart`.
    pub start: u32,
    pub restart: NoteRestart,
    pub position: NotePosition,
}

impl NoteSettings {
    /// Word's defaults: footnotes 1, 2, 3 at the page's bottom; endnotes
    /// i, ii, iii at the document's end.
    pub const FOOTNOTES: NoteSettings = NoteSettings { format: NoteFormat::Decimal, start: 1, restart: NoteRestart::Continuous, position: NotePosition::PageBottom };
    pub const ENDNOTES: NoteSettings = NoteSettings { format: NoteFormat::LowerRoman, start: 1, restart: NoteRestart::Continuous, position: NotePosition::DocumentEnd };
}

/// The numbers' format (`w:numFmt`), those Word's note dialog lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteFormat {
    Decimal,
    UpperRoman,
    LowerRoman,
    UpperLetter,
    LowerLetter,
    /// `chicago`: *, †, ‡, §.
    Symbol,
    DecimalEnclosedCircle,
    DecimalFullWidth,
    /// `japaneseCounting`: 一, 二, 三 (read and written; not in the notes panel's list, `ALL`).
    JapaneseCounting,
}

impl NoteFormat {
    pub const ALL: [NoteFormat; 8] = [Self::Decimal, Self::UpperRoman, Self::LowerRoman, Self::UpperLetter, Self::LowerLetter, Self::Symbol, Self::DecimalEnclosedCircle, Self::DecimalFullWidth];

    pub fn ooxml(self) -> &'static str {
        match self {
            Self::Decimal => "decimal",
            Self::UpperRoman => "upperRoman",
            Self::LowerRoman => "lowerRoman",
            Self::UpperLetter => "upperLetter",
            Self::LowerLetter => "lowerLetter",
            Self::Symbol => "chicago",
            Self::DecimalEnclosedCircle => "decimalEnclosedCircle",
            Self::DecimalFullWidth => "decimalFullWidth",
            Self::JapaneseCounting => "japaneseCounting",
        }
    }

    pub fn from_ooxml(value: &str) -> Option<Self> {
        Self::ALL.into_iter().chain([Self::JapaneseCounting]).find(|f| f.ooxml() == value)
    }

    /// Note `n` (1 the first) written in the format.
    pub fn number(self, n: u32) -> String {
        match self {
            Self::Symbol => {
                // *, †, ‡, §, then doubled, tripled…
                let marks = ['*', '†', '‡', '§'];
                let i = (n.max(1) - 1) as usize;
                std::iter::repeat_n(marks[i % 4], i / 4 + 1).collect()
            }
            other => format_list_number(n, other.ooxml()),
        }
    }
}

/// When note numbers start again (`w:numRestart`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NoteRestart {
    #[default]
    Continuous,
    EachSection,
    EachPage,
}

/// Where notes go (`w:pos`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NotePosition {
    /// Footnotes: at the page's bottom.
    #[default]
    PageBottom,
    /// Footnotes: right under the page's text.
    BeneathText,
    /// Endnotes: at the section's end.
    SectionEnd,
    /// Endnotes: at the document's end.
    DocumentEnd,
}

/// The body's place on its pages (`w:vAlign`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PageVAlign {
    #[default]
    Top,
    Center,
    Bottom,
    /// 両端揃え (`both`): laid out as at the top here.
    Both,
}

impl PageVAlign {
    /// `w:vAlign/@w:val`.
    pub fn ooxml(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Center => "center",
            Self::Bottom => "bottom",
            Self::Both => "both",
        }
    }
}

/// 文書グリッドの種類 (`w:docGrid/@w:type`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DocGridType {
    /// 文字と行のグリッドなし (`default`).
    #[default]
    Default,
    /// 行数だけを指定する (`lines`).
    Lines,
    /// 文字数と行数を指定する (`linesAndChars`).
    LinesAndChars,
    /// 文字グリッドのみ (`snapToChars`).
    SnapToChars,
}

impl DocGridType {
    pub fn ooxml(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Lines => "lines",
            Self::LinesAndChars => "linesAndChars",
            Self::SnapToChars => "snapToChars",
        }
    }
}

/// The view mode of a Word document (`w:view` in `word/settings.xml`, ECMA-376 Part 1 §17.15.1.92).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum DocumentViewMode {
    #[default]
    Print,
    Reading,
    Web,
    Outline,
    Draft,
}

impl DocumentViewMode {
    pub fn as_wval(&self) -> &'static str {
        match self {
            Self::Print => "print",
            Self::Reading => "reading",
            Self::Web => "web",
            Self::Outline => "outline",
            Self::Draft => "normal",
        }
    }

    pub fn from_wval(s: &str) -> Self {
        match s {
            "reading" => Self::Reading,
            "web" => Self::Web,
            "outline" => Self::Outline,
            "normal" | "draft" | "none" => Self::Draft,
            _ => Self::Print,
        }
    }
}

/// 文書の編集制限・保護モード (`w:documentProtection/@w:edit`, ECMA-376 Part 1 §17.15.1.29).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum DocumentProtection {
    #[default]
    None,
    /// 変更不可（読み取り専用 / `readOnly`、DOCX-SEC-002）。
    ReadOnly,
    /// フォームへの入力のみ許可 (`forms`、DOCX-SEC-004）。
    Forms,
    /// コメントのみ許可 (`comments`)。
    Comments,
    /// 変更履歴の記録のみ許可 (`trackedChanges`、DOCX-SEC-005 / DOCX-REVIEW-010）。
    TrackedChanges,
}

impl DocumentProtection {
    pub fn as_wedit(&self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::ReadOnly => Some("readOnly"),
            Self::Forms => Some("forms"),
            Self::Comments => Some("comments"),
            Self::TrackedChanges => Some("trackedChanges"),
        }
    }

    pub fn from_wedit(s: &str) -> Self {
        match s {
            "readOnly" => Self::ReadOnly,
            "forms" => Self::Forms,
            "comments" => Self::Comments,
            "trackedChanges" => Self::TrackedChanges,
            _ => Self::None,
        }
    }
}

/// Word の 閲覧・レビュー・編集モード（DOCX-VIEW-021）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum DocumentInteractionMode {
    /// 編集: ドキュメントを直接編集する通常モード。
    #[default]
    Editing,
    /// レビュー: 変更履歴の記録がオンになり、変更履歴とコメントを許可。
    Reviewing,
    /// 閲覧: 誤入力を防ぐため、文書全体を読み取り専用として表示。
    Viewing,
}

impl Default for PageSetup {
    /// A4 with Word's default margins.
    fn default() -> Self {
        Self {
            size: EmuSize::new(7_560_310, 10_692_130),
            top: 1_080_135,
            right: 1_080_135,
            bottom: 1_080_135,
            left: 1_080_135,
            top_exact: false,
            bottom_exact: false,
            header: 540_385,
            footer: 540_385,
            line_pitch: None,
            char_space: None,
            doc_grid_type: DocGridType::Default,
            first_page: 1,
            borders: [None; 4],
            borders_from_text: false,
            gutter: 0,
            gutter_at_top: false,
            mirror_margins: false,
            multiple_pages: MultiplePages::Normal,
            book_fold_sheets: None,
            v_align: PageVAlign::Top,
            footnotes: NoteSettings::FOOTNOTES,
            endnotes: NoteSettings::ENDNOTES,
            columns: PageColumns::default(),
            line_numbers: None,
            direction: CellDirection::LrTb,
            drawing_grid: DrawingGrid::default(),
        }
    }
}

impl PageSetup {
    /// One twip in EMU (1/20 pt = 635 EMU).
    pub const EMU_PER_TWIP: Emu = 635;

    /// ECMA-376 / Word default page setup when `w:pgSz` or `w:pgMar` is omitted in a `.docx` file
    /// (US Letter 12240×15840 twips = 612×792 pt, 1 in = 1440 twips margins, 720 twips header/footer; K0192 D1-2).
    /// `PageSetup::default()` remains A4 / 30 mm for new documents created in the UI.
    pub fn ooxml_default() -> Self {
        Self {
            size: EmuSize::new(12_240 * Self::EMU_PER_TWIP, 15_840 * Self::EMU_PER_TWIP),
            top: 1_440 * Self::EMU_PER_TWIP,
            right: 1_440 * Self::EMU_PER_TWIP,
            bottom: 1_440 * Self::EMU_PER_TWIP,
            left: 1_440 * Self::EMU_PER_TWIP,
            header: 720 * Self::EMU_PER_TWIP,
            footer: 720 * Self::EMU_PER_TWIP,
            ..Self::default()
        }
    }

    /// 見開き（偶数ページで左右余白を入れ替える）かどうか。
    /// 見開きページ、袋とじ、本（袋とじ）のいずれか、または mirror_margins が有効な場合。
    pub fn is_mirrored(&self) -> bool {
        self.mirror_margins || self.multiple_pages.is_mirrored()
    }

    /// The text area of a page along its lines (characters) and across them (lines), EMU:
    /// for horizontal writing `(width - left - right - gutter_h, height - top - bottom - gutter_v)`,
    /// for vertical writing (`tbRl`) the two axes swap (Word's "文字数と行数" definition, K0160 D4/R12).
    pub fn grid_area_dims(
        width: Emu,
        height: Emu,
        top: Emu,
        bottom: Emu,
        left: Emu,
        right: Emu,
        gutter: Emu,
        gutter_at_top: bool,
        vertical: bool,
    ) -> (Emu, Emu) {
        let w = width - left - right - if !gutter_at_top { gutter } else { 0 };
        let h = height - top - bottom - if gutter_at_top { gutter } else { 0 };
        let (along, across) = if vertical { (h, w) } else { (w, h) };
        (along.max(1), across.max(1))
    }

    /// `(along_area, across_area)` in EMU for this page setup.
    pub fn grid_area(&self) -> (Emu, Emu) {
        let vertical = matches!(self.direction, CellDirection::TbRl | CellDirection::TbRlV);
        Self::grid_area_dims(
            self.size.width,
            self.size.height,
            self.top,
            self.bottom,
            self.left,
            self.right,
            self.gutter,
            self.gutter_at_top,
            vertical,
        )
    }

    /// `w:docGrid/@w:linePitch` in EMU so that `lines_per_page` lines fit within `across_area` without
    /// rounding overflow: `floor(across_twips / lines_per_page).max(1) * EMU_PER_TWIP` (K0160 R10/R12).
    pub fn line_pitch_for_area(across_area: Emu, lines_per_page: u32) -> Emu {
        let across_twips = (across_area / Self::EMU_PER_TWIP).max(1);
        let pitch_twips = (across_twips / i64::from(lines_per_page.max(1))).max(1);
        pitch_twips * Self::EMU_PER_TWIP
    }

    /// `w:docGrid/@w:linePitch` in EMU for `lines_per_page` on this page (`None` if 0 or no positive text area).
    /// Takes the minimum of the EMU-domain and saved-twip-domain effective span so neither ibisOffice's EMU
    /// layout nor Word's twip-rounded `w:pgSz`/`w:pgMar` can ever overflow the N-th line onto page 2.
    pub fn line_pitch_for_lines(&self, lines_per_page: u32) -> Option<Emu> {
        if lines_per_page == 0 {
            return None;
        }
        let vertical = matches!(self.direction, CellDirection::TbRl | CellDirection::TbRlV);
        let to_twips = |emu: Emu| (emu as f64 / Self::EMU_PER_TWIP as f64).round() as i64;
        let (size_emu, m1_emu, m2_emu, gutter_emu) = if vertical {
            (self.size.width, self.left, self.right, if !self.gutter_at_top { self.gutter } else { 0 })
        } else {
            (self.size.height, self.top, self.bottom, if self.gutter_at_top { self.gutter } else { 0 })
        };
        let across_emu = size_emu - m1_emu - m2_emu - gutter_emu;
        let across_twips_saved = to_twips(size_emu) - to_twips(m1_emu) - to_twips(m2_emu) - to_twips(gutter_emu);
        let effective_twips = (across_emu / Self::EMU_PER_TWIP).min(across_twips_saved);
        if effective_twips < 1 {
            return None;
        }
        Some(Self::line_pitch_for_area(effective_twips * Self::EMU_PER_TWIP, lines_per_page))
    }

    /// `w:docGrid/@w:charSpace` in EMU for a character pitch of `char_pitch_emu`: the pitch minus the
    /// default character size (`base_font_emu`), rounded to whole 1/4096 pt (Word's unit).
    pub fn char_space_of(char_pitch_emu: f64, base_font_emu: Emu) -> Emu {
        (((char_pitch_emu - base_font_emu as f64) * 4096.0 / crate::EMU_PER_POINT as f64).round() as i64) * crate::EMU_PER_POINT / 4096
    }

    /// `w:docGrid/@w:charSpace` in EMU so that `chars_per_line` characters fit along this page's text area.
    pub fn char_space_for_chars(&self, chars_per_line: u32, base_font_emu: Emu) -> Option<Emu> {
        if chars_per_line == 0 {
            return None;
        }
        let (along, _) = self.grid_area();
        if along <= 1 {
            return None;
        }
        Some(Self::char_space_of(along as f64 / f64::from(chars_per_line), base_font_emu))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FlowAlign {
    #[default]
    Left,
    Center,
    Right,
    /// Both edges, the last line to the left.
    Justify,
    /// Both edges, the last line too.
    Distribute,
}

/// The height of a paragraph's lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineHeight {
    /// A multiple of single spacing, in 240ths (240 is single).
    Auto(u32),
    AtLeast(Emu),
    Exact(Emu),
}

impl Default for LineHeight {
    fn default() -> Self {
        LineHeight::Auto(240)
    }
}

/// Presets for document-wide paragraph spacing (Word's デザイン > ドキュメントの書式設定 > 段落の間隔).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParagraphSpacingPreset {
    Default,
    NoSpace,
    Compact,
    Tight,
    Open,
    Relaxed,
    Double,
}

impl ParagraphSpacingPreset {
    /// Spacing before (EMU), spacing after (EMU), and line height.
    pub fn spacing(self) -> (Emu, Emu, LineHeight) {
        match self {
            ParagraphSpacingPreset::Default => (0, 0, LineHeight::Auto(240)),
            ParagraphSpacingPreset::NoSpace => (0, 0, LineHeight::Auto(240)),
            ParagraphSpacingPreset::Compact => (0, 4 * 12_700, LineHeight::Auto(240)),
            ParagraphSpacingPreset::Tight => (0, 6 * 12_700, LineHeight::Auto(276)),
            ParagraphSpacingPreset::Open => (0, 10 * 12_700, LineHeight::Auto(276)),
            ParagraphSpacingPreset::Relaxed => (0, 6 * 12_700, LineHeight::Auto(360)),
            ParagraphSpacingPreset::Double => (0, 8 * 12_700, LineHeight::Auto(480)),
        }
    }
}

/// Presets for document-wide style sets (Word's デザイン > ドキュメントの書式設定 > スタイル セット).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StyleSetPreset {
    Default,
    Casual,
    Centered,
    Formal,
    Elegant,
    Modern,
    Simple,
    Minimalist,
}

impl StyleSetPreset {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Casual => "casual",
            Self::Centered => "centered",
            Self::Formal => "formal",
            Self::Elegant => "elegant",
            Self::Modern => "modern",
            Self::Simple => "simple",
            Self::Minimalist => "minimalist",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "default" => Some(Self::Default),
            "casual" => Some(Self::Casual),
            "centered" => Some(Self::Centered),
            "formal" => Some(Self::Formal),
            "elegant" => Some(Self::Elegant),
            "modern" => Some(Self::Modern),
            "simple" => Some(Self::Simple),
            "minimalist" => Some(Self::Minimalist),
            _ => None,
        }
    }

    /// Apply the style set formatting to document styles.
    pub fn apply(self, styles: &mut FlowStyles) {
        let normal_id = styles.default_paragraph.clone().or_else(|| {
            styles.paragraph_style_named("Normal").map(str::to_string)
        });

        let mut ensure_or_update = |name: &str, priority: u32, update_fn: &dyn Fn(&mut FlowStyle)| {
            if let Some(id) = styles.paragraph_style_named(name).map(str::to_string) {
                if let Some(st) = styles.styles.get_mut(&id) {
                    st.run.theme_color = None;
                    update_fn(st);
                }
            } else {
                let mut style_id = name.replace(' ', "");
                while styles.styles.contains_key(&style_id) {
                    style_id.push('_');
                }
                let mut st = FlowStyle {
                    kind: StyleKind::Paragraph,
                    name: name.to_string(),
                    based_on: normal_id.clone(),
                    para: ParaFormat::default(),
                    run: RunFormat::default(),
                    next: normal_id.clone(),
                    auto_update: false,
                    ui_priority: Some(priority),
                    quick: true,
                    conditional: Vec::new(),
                    num_id: None,
                };
                update_fn(&mut st);
                styles.styles.insert(style_id, st);
            }
        };

        match self {
            Self::Default => {
                ensure_or_update("Title", 10, &|s| {
                    s.run.size = Some(2800);
                    s.run.bold = Some(false);
                    s.run.color = Some(crate::drawing::Rgb(0x2E74B5));
                    s.para.align = Some(FlowAlign::Left);
                    s.para.before = Some(0);
                    s.para.after = Some(120 * 635);
                });
                ensure_or_update("Subtitle", 11, &|s| {
                    s.run.size = Some(1100);
                    s.run.italic = Some(true);
                    s.run.color = Some(crate::drawing::Rgb(0x5A5A5A));
                    s.para.align = Some(FlowAlign::Left);
                    s.para.before = Some(0);
                    s.para.after = Some(160 * 635);
                });
                ensure_or_update("heading 1", 1, &|s| {
                    s.run.size = Some(1600);
                    s.run.bold = Some(true);
                    s.run.color = Some(crate::drawing::Rgb(0x2E74B5));
                    s.para.align = Some(FlowAlign::Left);
                    s.para.before = Some(240 * 635);
                    s.para.after = Some(60 * 635);
                });
                ensure_or_update("heading 2", 2, &|s| {
                    s.run.size = Some(1300);
                    s.run.bold = Some(true);
                    s.run.color = Some(crate::drawing::Rgb(0x2E74B5));
                    s.para.align = Some(FlowAlign::Left);
                    s.para.before = Some(180 * 635);
                    s.para.after = Some(40 * 635);
                });
                ensure_or_update("heading 3", 3, &|s| {
                    s.run.size = Some(1200);
                    s.run.bold = Some(true);
                    s.run.color = Some(crate::drawing::Rgb(0x1F4E79));
                    s.para.align = Some(FlowAlign::Left);
                    s.para.before = Some(120 * 635);
                    s.para.after = Some(40 * 635);
                });
            }
            Self::Casual => {
                ensure_or_update("Title", 10, &|s| {
                    s.run.size = Some(2600);
                    s.run.bold = Some(true);
                    s.run.italic = Some(true);
                    s.run.color = Some(crate::drawing::Rgb(0x7030A0));
                    s.para.align = Some(FlowAlign::Left);
                    s.para.after = Some(140 * 635);
                });
                ensure_or_update("Subtitle", 11, &|s| {
                    s.run.size = Some(1200);
                    s.run.italic = Some(false);
                    s.run.color = Some(crate::drawing::Rgb(0x7030A0));
                    s.para.align = Some(FlowAlign::Left);
                    s.para.after = Some(160 * 635);
                });
                ensure_or_update("heading 1", 1, &|s| {
                    s.run.size = Some(1500);
                    s.run.bold = Some(true);
                    s.run.italic = Some(true);
                    s.run.color = Some(crate::drawing::Rgb(0x7030A0));
                    s.para.align = Some(FlowAlign::Left);
                    s.para.before = Some(200 * 635);
                    s.para.after = Some(60 * 635);
                });
                ensure_or_update("heading 2", 2, &|s| {
                    s.run.size = Some(1300);
                    s.run.bold = Some(true);
                    s.run.italic = Some(true);
                    s.run.color = Some(crate::drawing::Rgb(0x7030A0));
                    s.para.align = Some(FlowAlign::Left);
                    s.para.before = Some(160 * 635);
                    s.para.after = Some(40 * 635);
                });
                ensure_or_update("heading 3", 3, &|s| {
                    s.run.size = Some(1100);
                    s.run.bold = Some(true);
                    s.run.color = Some(crate::drawing::Rgb(0x3B3838));
                    s.para.align = Some(FlowAlign::Left);
                    s.para.before = Some(120 * 635);
                    s.para.after = Some(40 * 635);
                });
            }
            Self::Centered => {
                ensure_or_update("Title", 10, &|s| {
                    s.run.size = Some(2600);
                    s.run.bold = Some(true);
                    s.run.color = Some(crate::drawing::Rgb(0x1F4E79));
                    s.para.align = Some(FlowAlign::Center);
                    s.para.after = Some(160 * 635);
                });
                ensure_or_update("Subtitle", 11, &|s| {
                    s.run.size = Some(1200);
                    s.run.italic = Some(true);
                    s.run.color = Some(crate::drawing::Rgb(0x595959));
                    s.para.align = Some(FlowAlign::Center);
                    s.para.after = Some(200 * 635);
                });
                ensure_or_update("heading 1", 1, &|s| {
                    s.run.size = Some(1600);
                    s.run.bold = Some(true);
                    s.run.color = Some(crate::drawing::Rgb(0x1F4E79));
                    s.para.align = Some(FlowAlign::Center);
                    s.para.before = Some(240 * 635);
                    s.para.after = Some(80 * 635);
                });
                ensure_or_update("heading 2", 2, &|s| {
                    s.run.size = Some(1300);
                    s.run.bold = Some(true);
                    s.run.color = Some(crate::drawing::Rgb(0x1F4E79));
                    s.para.align = Some(FlowAlign::Center);
                    s.para.before = Some(180 * 635);
                    s.para.after = Some(60 * 635);
                });
                ensure_or_update("heading 3", 3, &|s| {
                    s.run.size = Some(1200);
                    s.run.bold = Some(false);
                    s.run.color = Some(crate::drawing::Rgb(0x595959));
                    s.para.align = Some(FlowAlign::Center);
                    s.para.before = Some(120 * 635);
                    s.para.after = Some(40 * 635);
                });
            }
            Self::Formal => {
                ensure_or_update("Title", 10, &|s| {
                    s.run.size = Some(2400);
                    s.run.bold = Some(true);
                    s.run.font = Some("Times New Roman".to_string());
                    s.run.color = Some(crate::drawing::Rgb(0x000000));
                    s.para.align = Some(FlowAlign::Center);
                    s.para.after = Some(140 * 635);
                });
                ensure_or_update("Subtitle", 11, &|s| {
                    s.run.size = Some(1100);
                    s.run.italic = Some(true);
                    s.run.font = Some("Times New Roman".to_string());
                    s.run.color = Some(crate::drawing::Rgb(0x333333));
                    s.para.align = Some(FlowAlign::Center);
                    s.para.after = Some(180 * 635);
                });
                ensure_or_update("heading 1", 1, &|s| {
                    s.run.size = Some(1400);
                    s.run.bold = Some(true);
                    s.run.font = Some("Times New Roman".to_string());
                    s.run.color = Some(crate::drawing::Rgb(0x000000));
                    s.para.align = Some(FlowAlign::Left);
                    s.para.before = Some(240 * 635);
                    s.para.after = Some(60 * 635);
                });
                ensure_or_update("heading 2", 2, &|s| {
                    s.run.size = Some(1200);
                    s.run.bold = Some(true);
                    s.run.italic = Some(true);
                    s.run.font = Some("Times New Roman".to_string());
                    s.run.color = Some(crate::drawing::Rgb(0x000000));
                    s.para.align = Some(FlowAlign::Left);
                    s.para.before = Some(180 * 635);
                    s.para.after = Some(40 * 635);
                });
                ensure_or_update("heading 3", 3, &|s| {
                    s.run.size = Some(1100);
                    s.run.bold = Some(true);
                    s.run.font = Some("Times New Roman".to_string());
                    s.run.color = Some(crate::drawing::Rgb(0x333333));
                    s.para.align = Some(FlowAlign::Left);
                    s.para.before = Some(120 * 635);
                    s.para.after = Some(40 * 635);
                });
            }
            Self::Elegant => {
                ensure_or_update("Title", 10, &|s| {
                    s.run.size = Some(2600);
                    s.run.bold = Some(false);
                    s.run.italic = Some(true);
                    s.run.color = Some(crate::drawing::Rgb(0x385723));
                    s.para.align = Some(FlowAlign::Center);
                    s.para.after = Some(180 * 635);
                });
                ensure_or_update("Subtitle", 11, &|s| {
                    s.run.size = Some(1150);
                    s.run.italic = Some(true);
                    s.run.color = Some(crate::drawing::Rgb(0x548235));
                    s.para.align = Some(FlowAlign::Center);
                    s.para.after = Some(200 * 635);
                });
                ensure_or_update("heading 1", 1, &|s| {
                    s.run.size = Some(1500);
                    s.run.bold = Some(false);
                    s.run.italic = Some(true);
                    s.run.color = Some(crate::drawing::Rgb(0x385723));
                    s.para.align = Some(FlowAlign::Center);
                    s.para.before = Some(240 * 635);
                    s.para.after = Some(80 * 635);
                });
                ensure_or_update("heading 2", 2, &|s| {
                    s.run.size = Some(1300);
                    s.run.bold = Some(false);
                    s.run.italic = Some(true);
                    s.run.color = Some(crate::drawing::Rgb(0x548235));
                    s.para.align = Some(FlowAlign::Center);
                    s.para.before = Some(180 * 635);
                    s.para.after = Some(60 * 635);
                });
                ensure_or_update("heading 3", 3, &|s| {
                    s.run.size = Some(1150);
                    s.run.bold = Some(false);
                    s.run.italic = Some(true);
                    s.run.color = Some(crate::drawing::Rgb(0x70AD47));
                    s.para.align = Some(FlowAlign::Center);
                    s.para.before = Some(120 * 635);
                    s.para.after = Some(40 * 635);
                });
            }
            Self::Modern => {
                ensure_or_update("Title", 10, &|s| {
                    s.run.size = Some(2800);
                    s.run.bold = Some(true);
                    s.run.font = Some("Arial".to_string());
                    s.run.color = Some(crate::drawing::Rgb(0xC00000));
                    s.para.align = Some(FlowAlign::Left);
                    s.para.after = Some(120 * 635);
                });
                ensure_or_update("Subtitle", 11, &|s| {
                    s.run.size = Some(1200);
                    s.run.bold = Some(false);
                    s.run.font = Some("Arial".to_string());
                    s.run.color = Some(crate::drawing::Rgb(0x595959));
                    s.para.align = Some(FlowAlign::Left);
                    s.para.after = Some(160 * 635);
                });
                ensure_or_update("heading 1", 1, &|s| {
                    s.run.size = Some(1600);
                    s.run.bold = Some(true);
                    s.run.font = Some("Arial".to_string());
                    s.run.color = Some(crate::drawing::Rgb(0xC00000));
                    s.para.align = Some(FlowAlign::Left);
                    s.para.before = Some(240 * 635);
                    s.para.after = Some(60 * 635);
                });
                ensure_or_update("heading 2", 2, &|s| {
                    s.run.size = Some(1400);
                    s.run.bold = Some(true);
                    s.run.font = Some("Arial".to_string());
                    s.run.color = Some(crate::drawing::Rgb(0x262626));
                    s.para.align = Some(FlowAlign::Left);
                    s.para.before = Some(180 * 635);
                    s.para.after = Some(40 * 635);
                });
                ensure_or_update("heading 3", 3, &|s| {
                    s.run.size = Some(1200);
                    s.run.bold = Some(true);
                    s.run.font = Some("Arial".to_string());
                    s.run.color = Some(crate::drawing::Rgb(0x595959));
                    s.para.align = Some(FlowAlign::Left);
                    s.para.before = Some(120 * 635);
                    s.para.after = Some(40 * 635);
                });
            }
            Self::Simple => {
                ensure_or_update("Title", 10, &|s| {
                    s.run.size = Some(2200);
                    s.run.bold = Some(true);
                    s.run.color = Some(crate::drawing::Rgb(0x000000));
                    s.para.align = Some(FlowAlign::Left);
                    s.para.after = Some(100 * 635);
                });
                ensure_or_update("Subtitle", 11, &|s| {
                    s.run.size = Some(1100);
                    s.run.bold = Some(false);
                    s.run.color = Some(crate::drawing::Rgb(0x595959));
                    s.para.align = Some(FlowAlign::Left);
                    s.para.after = Some(140 * 635);
                });
                ensure_or_update("heading 1", 1, &|s| {
                    s.run.size = Some(1400);
                    s.run.bold = Some(true);
                    s.run.color = Some(crate::drawing::Rgb(0x000000));
                    s.para.align = Some(FlowAlign::Left);
                    s.para.before = Some(180 * 635);
                    s.para.after = Some(60 * 635);
                });
                ensure_or_update("heading 2", 2, &|s| {
                    s.run.size = Some(1200);
                    s.run.bold = Some(true);
                    s.run.color = Some(crate::drawing::Rgb(0x333333));
                    s.para.align = Some(FlowAlign::Left);
                    s.para.before = Some(140 * 635);
                    s.para.after = Some(40 * 635);
                });
                ensure_or_update("heading 3", 3, &|s| {
                    s.run.size = Some(1100);
                    s.run.bold = Some(true);
                    s.run.color = Some(crate::drawing::Rgb(0x595959));
                    s.para.align = Some(FlowAlign::Left);
                    s.para.before = Some(100 * 635);
                    s.para.after = Some(30 * 635);
                });
            }
            Self::Minimalist => {
                ensure_or_update("Title", 10, &|s| {
                    s.run.size = Some(2000);
                    s.run.bold = Some(false);
                    s.run.color = Some(crate::drawing::Rgb(0x262626));
                    s.para.align = Some(FlowAlign::Left);
                    s.para.after = Some(80 * 635);
                });
                ensure_or_update("Subtitle", 11, &|s| {
                    s.run.size = Some(1050);
                    s.run.bold = Some(false);
                    s.run.color = Some(crate::drawing::Rgb(0x7F7F7F));
                    s.para.align = Some(FlowAlign::Left);
                    s.para.after = Some(100 * 635);
                });
                ensure_or_update("heading 1", 1, &|s| {
                    s.run.size = Some(1300);
                    s.run.bold = Some(true);
                    s.run.color = Some(crate::drawing::Rgb(0x262626));
                    s.para.align = Some(FlowAlign::Left);
                    s.para.before = Some(120 * 635);
                    s.para.after = Some(40 * 635);
                });
                ensure_or_update("heading 2", 2, &|s| {
                    s.run.size = Some(1150);
                    s.run.bold = Some(true);
                    s.run.color = Some(crate::drawing::Rgb(0x595959));
                    s.para.align = Some(FlowAlign::Left);
                    s.para.before = Some(80 * 635);
                    s.para.after = Some(30 * 635);
                });
                ensure_or_update("heading 3", 3, &|s| {
                    s.run.size = Some(1050);
                    s.run.bold = Some(true);
                    s.run.color = Some(crate::drawing::Rgb(0x7F7F7F));
                    s.para.align = Some(FlowAlign::Left);
                    s.para.before = Some(60 * 635);
                    s.para.after = Some(20 * 635);
                });
            }
        }
    }
}

/// How an underline is drawn (`ST_Underline`, but `none`, which is no
/// underline).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum UnderlineStyle {
    #[default]
    Single,
    /// Under the words, not the spaces between them.
    Words,
    Double,
    Thick,
    Dotted,
    DottedHeavy,
    Dash,
    DashedHeavy,
    DashLong,
    DashLongHeavy,
    DotDash,
    DashDotHeavy,
    DotDotDash,
    DashDotDotHeavy,
    Wave,
    WavyHeavy,
    WavyDouble,
}

impl UnderlineStyle {
    /// The value's name in `w:u/@w:val`.
    pub fn name(self) -> &'static str {
        use UnderlineStyle::*;
        match self {
            Single => "single",
            Words => "words",
            Double => "double",
            Thick => "thick",
            Dotted => "dotted",
            DottedHeavy => "dottedHeavy",
            Dash => "dash",
            DashedHeavy => "dashedHeavy",
            DashLong => "dashLong",
            DashLongHeavy => "dashLongHeavy",
            DotDash => "dotDash",
            DashDotHeavy => "dashDotHeavy",
            DotDotDash => "dotDotDash",
            DashDotDotHeavy => "dashDotDotHeavy",
            Wave => "wave",
            WavyHeavy => "wavyHeavy",
            WavyDouble => "wavyDouble",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        use UnderlineStyle::*;
        [Single, Words, Double, Thick, Dotted, DottedHeavy, Dash, DashedHeavy, DashLong, DashLongHeavy, DotDash, DashDotHeavy, DotDotDash, DashDotDotHeavy, Wave, WavyHeavy, WavyDouble].into_iter().find(|s| s.name() == name)
    }

    /// Drawn thick (`thick` and the heavy ones).
    pub fn heavy(self) -> bool {
        use UnderlineStyle::*;
        matches!(self, Thick | DottedHeavy | DashedHeavy | DashLongHeavy | DashDotHeavy | DashDotDotHeavy | WavyHeavy)
    }

    /// The dashes along the line, drawn and gap lengths repeating, in
    /// points (measured on Word's PDF; they do not grow with the text).
    pub fn dashes(self) -> Option<&'static [f32]> {
        use UnderlineStyle::*;
        Some(match self {
            Dotted | DottedHeavy => &[1.4, 1.5],
            Dash | DashedHeavy => &[3.9, 1.9],
            DashLong | DashLongHeavy => &[7.9, 3.9],
            DotDash | DashDotHeavy => &[2.9, 1.0, 1.0, 1.0],
            DotDotDash | DashDotDotHeavy => &[2.1, 0.75, 0.75, 0.75, 0.75, 0.75],
            _ => return None,
        })
    }

    /// Converts a Word (`ST_Underline`) underline style to a DrawingML [`crate::text::Underline`].
    pub fn to_drawing_underline(self) -> crate::text::Underline {
        use crate::text::Underline;
        use UnderlineStyle::*;
        match self {
            Single => Underline::Single,
            Words => Underline::Words,
            Double => Underline::Double,
            Thick => Underline::Heavy,
            Dotted => Underline::Dotted,
            DottedHeavy => Underline::DottedHeavy,
            Dash => Underline::Dash,
            DashedHeavy => Underline::DashHeavy,
            DashLong => Underline::DashLong,
            DashLongHeavy => Underline::DashLongHeavy,
            DotDash => Underline::DotDash,
            DashDotHeavy => Underline::DotDashHeavy,
            DotDotDash => Underline::DotDotDash,
            DashDotDotHeavy => Underline::DotDotDashHeavy,
            Wave => Underline::Wavy,
            WavyHeavy => Underline::WavyHeavy,
            WavyDouble => Underline::WavyDouble,
        }
    }

    /// Converts a DrawingML [`crate::text::Underline`] to a Word (`ST_Underline`) underline style.
    pub fn from_drawing_underline(u: crate::text::Underline) -> Self {
        use crate::text::Underline;
        use UnderlineStyle::*;
        match u {
            Underline::Single => Single,
            Underline::Words => Words,
            Underline::Double => Double,
            Underline::Heavy => Thick,
            Underline::Dotted => Dotted,
            Underline::DottedHeavy => DottedHeavy,
            Underline::Dash => Dash,
            Underline::DashHeavy => DashedHeavy,
            Underline::DashLong => DashLong,
            Underline::DashLongHeavy => DashLongHeavy,
            Underline::DotDash => DotDash,
            Underline::DotDashHeavy => DashDotHeavy,
            Underline::DotDotDash => DotDotDash,
            Underline::DotDotDashHeavy => DashDotDotHeavy,
            Underline::Wavy => Wave,
            Underline::WavyHeavy => WavyHeavy,
            Underline::WavyDouble => WavyDouble,
        }
    }
}

/// Where the section after a section break starts (`w:sectPr/w:type`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SectionBreak {
    /// No section ends here.
    #[default]
    None,
    /// On the same page (`continuous`).
    Continuous,
    /// On the next page (`nextPage`).
    NextPage,
    /// In the next column (`nextColumn`; the next page without columns).
    NextColumn,
    /// On the next odd or even page (a blank page between if needed).
    OddPage,
    EvenPage,
}

/// The raise a ruby is drawn at (hundredths of a point), from its `raise` (the file's `w:hpsRaise`, half points kept): Word draws it in whole points rounded down
/// (Word's XPS, GitHub issue #179: base sizes of 6 to 72 pt, `hpsRaise` 19 is drawn 9 pt up).
pub fn ruby_drawn_raise(raise: u32) -> u32 {
    raise / 100 * 100
}

/// A new ruby's size, raise and alignment over a base of `base_size` (all in hundredths of a point), as Word gives them (GitHub issue #380, T68, Word 16.0.20625's
/// `Range.PhoneticGuide` over bases of 10.5, 12, 20 and 36 pt, `scripts/corpus/issue380_word_ruby_win.ps1`): `w:hps` half the base's half points rounded down
/// (10.5 pt: 5 pt), `w:hpsRaise` the base's whole points less one (10.5 pt: 9 pt, 36 pt: 35 pt), 均等割り付け 2 (`distributeSpace`).
pub fn new_ruby_defaults(base_size: u32) -> (u32, u32, RubyAlign) {
    (base_size / 50 / 2 * 50, (base_size / 100).saturating_sub(1) * 100, RubyAlign::DistributeSpace)
}

/// The ルビ dialog's オフセット of a ruby raised `raise` over a base of `base_size` (both in hundredths of a point): how much higher than a new ruby's
/// (`new_ruby_defaults`) it is. Word's dialog writes `w:hpsRaise` = 2 × (the base's whole points − 1) + 2 × オフセット, whatever the ruby's size (GitHub issue
/// #380, T65: Word 16.0.20625's dialog over bases of 10.5, 12, 20 and 36 pt × ruby sizes 5 and 8 pt × オフセット 0, 1, 2, 5 and 10 pt, and opened again it shows
/// the オフセット it was given; `scripts/corpus/issue380_word_ruby_dialog_win.ps1`).
pub fn ruby_offset(raise: u32, base_size: u32) -> i32 {
    raise as i32 - new_ruby_defaults(base_size).1 as i32
}

/// The raise (hundredths of a point) of a ruby `offset` hundredths of a point above a new ruby's over a base of `base_size` ([`ruby_offset`]'s inverse; not below 0).
pub fn ruby_raise_for_offset(offset: i32, base_size: u32) -> u32 {
    (new_ruby_defaults(base_size).1 as i32 + offset).max(0) as u32
}

/// A ruby's own typefaces (the `w:rFonts` of `w:rt`'s run): `latin` is `w:ascii` and `w:hAnsi`, `east_asian` is `w:eastAsia`; `None` keeps the base's. Word's ルビ dialog writes
/// a typeface with the Japanese code page (`OS/2` ulCodePageRange1 bit 17) as all three and one without it (Arial) as `w:ascii` and `w:hAnsi` only, the base's `w:eastAsia`
/// staying (GitHub issue #380, Word 16.0.20625's `Range.PhoneticGuide` with ＭＳ ゴシック and Arial, `scripts/corpus/issue380_word_ruby_win.ps1`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct RubyFonts {
    pub latin: Option<String>,
    pub east_asian: Option<String>,
}

impl RubyFonts {
    /// The typefaces Word's ルビ dialog writes for `name`: all of them for a typeface with the Japanese code page (`japanese`), the Latin ones only for one without it.
    pub fn chosen(name: &str, japanese: bool) -> Self {
        Self { latin: Some(name.to_string()), east_asian: japanese.then(|| name.to_string()) }
    }
}

/// How ルビ is placed over its base (`w:rubyAlign`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RubyAlign {
    #[default]
    Center,
    /// 均等割り付け: the first character at the base's left, the last at
    /// its right.
    DistributeLetter,
    /// 1-2-1: equal room around each character.
    DistributeSpace,
    Left,
    Right,
    /// Beside the base (vertical text); drawn centred above here.
    RightVertical,
}

impl RubyAlign {
    pub fn from_name(name: &str) -> Self {
        match name {
            "distributeLetter" => Self::DistributeLetter,
            "distributeSpace" => Self::DistributeSpace,
            "left" => Self::Left,
            "right" => Self::Right,
            "rightVertical" => Self::RightVertical,
            _ => Self::Center,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Center => "center",
            Self::DistributeLetter => "distributeLetter",
            Self::DistributeSpace => "distributeSpace",
            Self::Left => "left",
            Self::Right => "right",
            Self::RightVertical => "rightVertical",
        }
    }
}

/// 組み文字 (`w:eastAsianLayout w:combine`): the run's characters in two
/// lines of half the size in the room of one, in brackets or not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Combine {
    #[default]
    Plain,
    Round,
    Square,
    Angle,
    Curly,
}

impl Combine {
    /// From `w:combineBrackets`.
    pub fn from_brackets(name: Option<&str>) -> Self {
        match name {
            Some("round") => Self::Round,
            Some("square") => Self::Square,
            Some("angle") => Self::Angle,
            Some("curly") => Self::Curly,
            _ => Self::Plain,
        }
    }

    /// Its brackets, if any.
    pub fn brackets(self) -> Option<(char, char)> {
        match self {
            Self::Plain => None,
            Self::Round => Some(('(', ')')),
            Self::Square => Some(('[', ']')),
            Self::Angle => Some(('<', '>')),
            Self::Curly => Some(('{', '}')),
        }
    }
}

/// 傍点 (`w:em`): a mark over (or under) each character.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum EmphasisMark {
    #[default]
    None,
    /// A dot above (ゴマではなく点, Word's 「・」).
    Dot,
    /// A sesame comma above (、).
    Comma,
    /// A small circle above.
    Circle,
    /// A dot below.
    UnderDot,
}

impl EmphasisMark {
    /// From `w:em/@w:val`.
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "none" => Self::None,
            "dot" => Self::Dot,
            "comma" => Self::Comma,
            "circle" => Self::Circle,
            "underDot" => Self::UnderDot,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Dot => "dot",
            Self::Comma => "comma",
            Self::Circle => "circle",
            Self::UnderDot => "underDot",
        }
    }
}

/// OpenType の合字 (`w14:ligatures`).
/// ST_Ligatures (MS-DOCX §2.5.31).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Ligatures {
    #[default]
    None,
    Standard,
    Contextual,
    Historical,
    Discretional,
    StandardContextual,
    StandardHistorical,
    ContextualHistorical,
    StandardDiscretional,
    ContextualDiscretional,
    HistoricalDiscretional,
    StandardContextualHistorical,
    StandardContextualDiscretional,
    StandardHistoricalDiscretional,
    ContextualHistoricalDiscretional,
    All,
}

impl Ligatures {
    pub fn from_ooxml(v: &str) -> Option<Self> {
        match v {
            "none" => Some(Self::None),
            "standard" => Some(Self::Standard),
            "contextual" => Some(Self::Contextual),
            "historical" => Some(Self::Historical),
            "discretional" | "discretionary" => Some(Self::Discretional),
            "standardContextual" => Some(Self::StandardContextual),
            "standardHistorical" => Some(Self::StandardHistorical),
            "contextualHistorical" => Some(Self::ContextualHistorical),
            "standardDiscretional" | "standardDiscretionary" => Some(Self::StandardDiscretional),
            "contextualDiscretional" | "contextualDiscretionary" => Some(Self::ContextualDiscretional),
            "historicalDiscretional" | "historicalDiscretionary" | "historicalAndDiscretionary" => Some(Self::HistoricalDiscretional),
            "standardContextualHistorical" => Some(Self::StandardContextualHistorical),
            "standardContextualDiscretional" | "standardContextualDiscretionary" => Some(Self::StandardContextualDiscretional),
            "standardHistoricalDiscretional" | "standardHistoricalDiscretionary" => Some(Self::StandardHistoricalDiscretional),
            "contextualHistoricalDiscretional" | "contextualHistoricalDiscretionary" => Some(Self::ContextualHistoricalDiscretional),
            "all" => Some(Self::All),
            _ => None,
        }
    }

    pub fn to_ooxml(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Standard => "standard",
            Self::Contextual => "contextual",
            Self::Historical => "historical",
            Self::Discretional => "discretional",
            Self::StandardContextual => "standardContextual",
            Self::StandardHistorical => "standardHistorical",
            Self::ContextualHistorical => "contextualHistorical",
            Self::StandardDiscretional => "standardDiscretional",
            Self::ContextualDiscretional => "contextualDiscretional",
            Self::HistoricalDiscretional => "historicalDiscretional",
            Self::StandardContextualHistorical => "standardContextualHistorical",
            Self::StandardContextualDiscretional => "standardContextualDiscretional",
            Self::StandardHistoricalDiscretional => "standardHistoricalDiscretional",
            Self::ContextualHistoricalDiscretional => "contextualHistoricalDiscretional",
            Self::All => "all",
        }
    }
}

/// OpenType の数字のスタイル (`w14:numForm`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum NumberForm {
    #[default]
    Default,
    Lining,
    OldStyle,
}

impl NumberForm {
    pub fn from_ooxml(v: &str) -> Option<Self> {
        match v {
            "default" => Some(Self::Default),
            "lining" => Some(Self::Lining),
            "oldStyle" => Some(Self::OldStyle),
            _ => None,
        }
    }

    pub fn to_ooxml(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Lining => "lining",
            Self::OldStyle => "oldStyle",
        }
    }
}

/// OpenType の数字の間隔 (`w14:numSpacing`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum NumberSpacing {
    #[default]
    Default,
    Proportional,
    Tabular,
}

impl NumberSpacing {
    pub fn from_ooxml(v: &str) -> Option<Self> {
        match v {
            "default" => Some(Self::Default),
            "proportional" => Some(Self::Proportional),
            "tabular" => Some(Self::Tabular),
            _ => None,
        }
    }

    pub fn to_ooxml(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Proportional => "proportional",
            Self::Tabular => "tabular",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum VerticalPosition {
    #[default]
    Baseline,
    Superscript,
    Subscript,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlowRunStyle {
    /// Typeface for Latin text.
    pub font: Option<String>,
    /// Typeface for East Asian text.
    pub east_asian_font: Option<String>,
    /// Typeface for the non-ASCII characters Word takes as Latin (`w:rFonts/@w:hAnsi`), where the file gives one that is not the ASCII one.
    pub h_ansi_font: Option<String>,
    /// Typeface for Complex Script text (Arabic, Hebrew, Thai, Indic, etc.).
    pub cs_font: Option<String>,
    /// Whether `w:rFonts/@w:hint="eastAsia"` selects the East Asian font for ambiguous characters.
    pub east_asia_hint: bool,
    /// Hundredths of a point.
    pub size: u32,
    /// Complex Script font size (hundredths of a point, `w:szCs`).
    pub cs_size: Option<u32>,
    pub bold: bool,
    /// Complex Script bold (`w:bCs`).
    pub cs_bold: bool,
    pub italic: bool,
    /// Complex Script italic (`w:iCs`).
    pub cs_italic: bool,
    /// Explicit Complex Script / right-to-left run (`w:rtl`).
    pub rtl: bool,
    /// The run is Complex Script text whatever its characters are (`w:cs`).
    pub complex_script: bool,
    pub underline: bool,
    /// How the underline is drawn, and its colour (`None`: the text's).
    pub underline_style: UnderlineStyle,
    pub underline_color: Option<Rgb>,
    pub strike: bool,
    /// 二重取り消し線 (`w:dstrike`).
    pub double_strike: bool,
    pub caps: bool,
    pub small_caps: bool,
    pub color: Rgb,
    /// The colour is Word's automatic one (`w:color="auto"`, or no colour set anywhere): black, or white on a dark background (GitHub #473). `color` is
    /// black then; the layout picks what is drawn (`flow_layout::auto_text_colour`).
    pub color_auto: bool,
    pub highlight: Option<Rgb>,
    /// The pattern of a run's shading (`w:shd` with a stripe or a grid) and its colour, over the highlight (its fill).
    pub shd_pattern: Option<(ShadingPattern, Rgb)>,
    /// Word 2010's text effects (`w14:textOutline`, `w14:glow`, `w14:shadow`, `w14:textFill`).
    pub effects: Option<std::sync::Arc<TextEffects>>,
    pub position: VerticalPosition,
    /// How far the text is raised above its baseline (lowered if negative), in half-points (`w:position`, ECMA-376 17.3.2.24). Apart from `position` (`w:vertAlign`).
    pub raise: i32,
    /// Added after each character, in EMU (`w:spacing`).
    pub spacing: Emu,
    /// Horizontal scale in percent (`w:w`).
    pub scale: u32,
    /// The width in twips a run of characters is fitted to and the id that
    /// joins the runs of one span (`w:fitText`).
    pub fit_text: Option<(u32, u32)>,
    /// Run border line (`w:bdr`).
    pub border: Option<FlowBorder>,
    /// Pair kerning from this size up, in half-points (`w:kern`); `None`:
    /// no kerning.
    pub kern: Option<u32>,
    /// 傍点 (`w:em`).
    pub emphasis: EmphasisMark,
    /// 組み文字 (`w:eastAsianLayout w:combine`).
    pub combine: Option<Combine>,
    /// 縦中横 (`w:eastAsianLayout w:vert`).
    pub tate_chu_yoko: bool,
    /// 縦中横の「行の幅に合わせる」 (`w:eastAsianLayout w:vertCompress`): the text is squeezed to the line's width when it is
    /// wider; off, the line grows to hold it.
    pub tate_chu_yoko_fit: bool,
    /// 隠し文字 (`w:vanish`).
    pub hidden: bool,
    /// スタイルセパレータ用の段落マーク隠し (`w:specVanish`, ECMA-376 17.3.2.36).
    pub spec_vanish: bool,
    /// Web レイアウト時のみ非表示 (`w:webHidden`, ECMA-376 17.3.2.44; 印刷レイアウト・PDF では表示).
    pub web_hidden: bool,
    /// 中抜き・輪郭 (`w:outline`).
    pub outline: bool,
    /// 影付き (`w:shadow`).
    pub shadow: bool,
    /// 浮き出し (`w:emboss`).
    pub emboss: bool,
    /// 浮き彫り (`w:imprint`).
    pub imprint: bool,
    /// OpenType 合字 (`w14:ligatures`).
    pub ligatures: Ligatures,
    /// OpenType 数字のスタイル (`w14:numForm`).
    pub num_form: NumberForm,
    /// OpenType 数字の間隔 (`w14:numSpacing`).
    pub num_spacing: NumberSpacing,
    /// OpenType 前後関係に依存する異体字 (`w14:cntxtAlts`).
    pub contextual_alternates: bool,
    /// An `EQ \o\ac` field's sizes (hundredths of a point) of its enclosure and of
    /// the character in it, as the runs of its code have them (`None`: the run's own).
    pub enclosure_sizes: Option<(u32, u32)>,
    /// HTML `<nobr>` non-breaking span (K0188 R5-4): keeps characters together on one line unless the span exceeds a single line width.
    pub no_break: bool,
    /// Whether the run's characters take the character grid's added pitch (`w:snapToGrid` of a run, ECMA-376 §17.3.2.34): `false` sets them at their
    /// own widths on a page of `linesAndChars` (an Ichitaro document's characters of property 0x14 bit 8, K0290 R2). The lines keep the grid.
    pub snap_to_grid: bool,
}

impl Default for FlowRunStyle {
    /// Word's default: 10.5 pt, black.
    fn default() -> Self {
        Self {
            font: None,
            east_asian_font: None,
            h_ansi_font: None,
            cs_font: None,
            east_asia_hint: false,
            size: 1050,
            cs_size: None,
            bold: false,
            cs_bold: false,
            italic: false,
            cs_italic: false,
            rtl: false,
            complex_script: false,
            underline: false,
            underline_style: UnderlineStyle::Single,
            underline_color: None,
            strike: false,
            double_strike: false,
            caps: false,
            small_caps: false,
            color: Rgb::BLACK,
            color_auto: false,
            highlight: None,
            shd_pattern: None,
            effects: None,
            position: VerticalPosition::Baseline,
            raise: 0,
            spacing: 0,
            scale: 100,
            fit_text: None,
            border: None,
            kern: None,
            emphasis: EmphasisMark::None,
            combine: None,
            tate_chu_yoko: false,
            tate_chu_yoko_fit: false,
            hidden: false,
            spec_vanish: false,
            web_hidden: false,
            outline: false,
            shadow: false,
            emboss: false,
            imprint: false,
            ligatures: Ligatures::None,
            num_form: NumberForm::Default,
            num_spacing: NumberSpacing::Default,
            contextual_alternates: false,
            enclosure_sizes: None,
            no_break: false,
            snap_to_grid: true,
        }
    }
}

/// Whether a character belongs to a Complex Script (Arabic, Hebrew, Indic, Thai, etc.).
pub fn is_complex_script(c: char) -> bool {
    let u = c as u32;
    matches!(
        u,
        0x0590..=0x08FF // Hebrew, Arabic, Syriac, Thaana, NKo, Samaritan, Mandaic, Arabic Ext-A
        | 0x0900..=0x0DFF // Indic: Devanagari, Bengali, Gurmukhi, Gujarati, Oriya, Tamil, Telugu, Kannada, Malayalam, Sinhala
        | 0x0E00..=0x0EFF // Thai, Lao
        | 0x0F00..=0x0FFF // Tibetan
        | 0x1000..=0x10FF // Myanmar, Georgian
        | 0x1780..=0x17FF // Khmer
        | 0x19E0..=0x19FF // Khmer Symbols
        | 0xA8E0..=0xA8FF // Devanagari Ext
        | 0xAA60..=0xAA7F // Myanmar Ext
        | 0xFB50..=0xFDFF // Arabic Presentation Forms-A
        | 0xFE70..=0xFEFF // Arabic Presentation Forms-B
    )
}

/// Whether a character is of a script that goes from right to left (Hebrew, Arabic, Syriac, Thaana, N'Ko and the like).
pub fn is_right_to_left_script(c: char) -> bool {
    matches!(u32::from(c), 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF)
}

impl FlowRunStyle {
    /// Whether the run takes Complex Script formatting (`w:szCs`, `w:bCs`, `w:iCs`): all of it when it is `<w:rtl/>` or `<w:cs/>`, Latin letters, digits and kana too, and none of it
    /// when it is neither, Arabic, Hebrew, Thai and Devanagari too (ECMA-376 §17.3.2.7 and §17.3.2.30; Word 365's PDF of `test/editing/k0129-cs-runs.docx`: 7 scripts x 3 kinds of run).
    pub fn uses_cs(&self) -> bool {
        self.rtl || self.complex_script
    }

    /// The font size for a character.
    pub fn size_for(&self, _c: char) -> u32 {
        if self.uses_cs()
            && let Some(sz) = self.cs_size
        {
            return sz;
        }
        self.size
    }

    /// Whether `c` is bold in this run (`w:bCs` in a run that `uses_cs`, `w:b` otherwise).
    pub fn bold_for(&self, _c: char) -> bool {
        if self.uses_cs() { self.cs_bold } else { self.bold }
    }

    /// Whether `c` is italic in this run (`w:iCs` in a run that `uses_cs`, `w:i` otherwise).
    pub fn italic_for(&self, _c: char) -> bool {
        if self.uses_cs() { self.cs_italic } else { self.italic }
    }

    /// The typeface for a character: the one of its font slot (`font_slot`), where the run's `w:rFonts` has it, else the first the run has of the
    /// Latin, East Asian and Complex Script ones. A slot's typeface that lacks the character is not looked at here (the text system's fallback
    /// draws it; Word's per-character fallback typefaces, ※ in ＭＳ 明朝 or ① in Cambria Math, are not modelled).
    pub fn font_for(&self, c: char) -> Option<&str> {
        self.font_for_with_hint(c, self.east_asia_hint)
    }

    /// The typeface a font box shows for a character (GitHub issue #387): the one its `w:rFonts` slot names (`font_slot`; Complex Script for those characters), as
    /// the file names it, else the first of the others the run has. Unlike [`font_for`](Self::font_for), no stand-in replaces it (ＭＳ 明朝 for a Latin `eastAsia`
    /// drawing kana): the box shows the typeface the text is set in. A document of a Chinese Word (`eastAsia` 新宋体, `ascii` Times New Roman) shows Times New
    /// Roman on its Latin letters and 新宋体 on its ideographs.
    pub fn slot_typeface(&self, c: char) -> Option<&str> {
        slot_typeface_in(c, self.east_asia_hint, self.font.as_deref(), self.h_ansi_font.as_deref(), self.east_asian_font.as_deref(), self.cs_font.as_deref())
    }

    /// `font_for` for a given `w:hint="eastAsia"` (a list's mark has none, whatever the paragraph mark it is drawn from has).
    pub fn font_for_with_hint(&self, c: char, east_asia_hint: bool) -> Option<&str> {
        self.slot_font_with_hint(c, east_asia_hint).map(typeface_before_comma)
    }

    /// The typeface of a Complex Script character `c` in a run that does not `uses_cs` where its Latin font slot's typeface has the glyph: that typeface, as Word
    /// draws it there; `None` for any other character or run (the run's `w:cs` typeface, `font_for`, draws it). Windows Word 16.0.20625's PDFs of 2026-12-19
    /// (`test/fixtures/k0192-0814/cs-font-*.docx`; `ascii`/`hAnsi` Arial or Times New Roman and `cs` Courier New): Arabic and Hebrew in a plain run are in Arial or Times
    /// New Roman, at `w:sz` and `w:b`; with `ascii` Georgia or Aptos, which have no Arabic, in Courier New. `has_glyph` tells whether a typeface has a character.
    pub fn latin_typeface_for_complex_script(&self, c: char, has_glyph: impl Fn(&str, char) -> bool) -> Option<&str> {
        if self.uses_cs() || !is_complex_script(c) || self.cs_font.is_none() {
            return None;
        }
        let latin = self.font.as_deref();
        let name = match font_slot(c, self.east_asia_hint) {
            FontSlot::Ascii => latin,
            FontSlot::HAnsi => self.h_ansi_font.as_deref().or(latin),
            FontSlot::EastAsia => None,
        }
        .map(typeface_before_comma)?;
        has_glyph(name, c).then_some(name)
    }

    /// Whether character `c` is set in the run's `w:cs` typeface (`slot_font_with_hint`): a Complex Script character, and in a run that `uses_cs` every character but the
    /// East Asian ones (Latin letters and digits too), where the run names a `w:cs` typeface
    /// (Windows Word 16.0.20625's PDFs of 2026-12-19, `test/fixtures/k0192-0814/cs-font-*.docx`: Latin letters and digits of an `rtl` or `cs` run in Courier New,
    /// its kana and kanji in the `eastAsia` ＭＳ 明朝). In a plain run the Latin slot's typeface draws a Complex Script character it has: the layout asks
    /// `latin_typeface_for_complex_script`.
    pub fn in_complex_script_slot(&self, c: char) -> bool {
        self.cs_font.is_some() && self.complex_script_slot_with_hint(c, self.east_asia_hint)
    }

    fn complex_script_slot_with_hint(&self, c: char, east_asia_hint: bool) -> bool {
        is_complex_script(c) || (self.uses_cs() && font_slot(c, east_asia_hint) != FontSlot::EastAsia)
    }

    fn slot_font_with_hint(&self, c: char, east_asia_hint: bool) -> Option<&str> {
        if self.complex_script_slot_with_hint(c, east_asia_hint) {
            if let Some(f) = self.cs_font.as_deref() {
                return Some(f);
            }
        }
        let latin = self.font.as_deref();
        match font_slot(c, east_asia_hint) {
            FontSlot::Ascii => latin.or(self.east_asian_font.as_deref()).or(self.cs_font.as_deref()),
            FontSlot::HAnsi => self.h_ansi_font.as_deref().or(latin).or(self.east_asian_font.as_deref()).or(self.cs_font.as_deref()),
            FontSlot::EastAsia => {
                // [MS-OI29500] 2.1.88: with `eastAsia` Times New Roman and `ascii` equal to `hAnsi`, the `ascii` typeface is used.
                if self.east_asian_font.as_deref() == Some("Times New Roman") && latin.is_some() && self.h_ansi_font.as_deref().is_none_or(|h| Some(h) == latin) {
                    return latin.map(|n| substitute_for_kana(typeface_before_comma(n)));
                }
                self.east_asian_font.as_deref().map(|n| substitute_for_kana(typeface_before_comma(n))).or(latin).or(self.cs_font.as_deref())
            }
        }
    }
}

/// The typeface Word sets a run in when its `w:rFonts` names a list, as a document made from HTML does (`Verdana, Geneva, sans-serif`): the name before
/// the first comma, its spaces trimmed. A name in quotes keeps them and so names no typeface (`"Calibri", Arial` is drawn as a typeface the PC lacks),
/// and the names after the comma are not tried (`Zzq Sans, Arial` is not Arial). Windows Word 16.0.20625, modes 14 and 15, and the Mac Word PDFs of
/// #400's bench (838af02d11 Verdana, 8bf3c89c49 Roboto, e85eaac49d and 6955182af0 Cambria); `tasks/scratch/k0192-myriad` probes css and css2. Not the
/// font table's `w:altName`, which Word reads whole (`ibis_formats`' reader).
pub fn typeface_before_comma(name: &str) -> &str {
    match name.split_once(',') {
        Some((first, _)) if !first.trim().is_empty() => first.trim(),
        _ => name,
    }
}

/// A Latin typeface named as the `w:eastAsia` one has no kana or kanji: Word draws them in ＭＳ 明朝 (the Japanese default of the PC), the line and the glyphs
/// those of it (Word's XPS, GitHub issue #179: Arial, Times New Roman, Calibri, Century, Cambria, Verdana, Segoe UI and Consolas as `w:eastAsia`, kana and
/// kanji lines 13.63 pt apart at 10.5 pt). The typefaces are the Latin ones Office ships (the ones with Japanese glyphs, Arial Unicode MS, are not here).
fn substitute_for_kana(name: &str) -> &str {
    const LATIN_ONLY: [&str; 24] = [
        "Arial", "Arial Black", "Arial Narrow", "Times New Roman", "Calibri", "Calibri Light", "Century", "Century Gothic", "Century Schoolbook", "Cambria", "Cambria Math",
        "Verdana", "Segoe UI", "Consolas", "Courier New", "Tahoma", "Georgia", "Trebuchet MS", "Garamond", "Book Antiqua", "Palatino Linotype", "Comic Sans MS", "Impact", "Aptos",
    ];
    // The names Windows' FontSubstitutes (HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\FontSubstitutes) gives one of those: Word looks the
    // typeface up through it, so "Helvetica" is Arial and its kana and kanji are ＭＳ 明朝 too (#400: Word's PDF of M7-cjk-line.docx C66, C67 and of
    // test/fixtures/issue400-ea-fallback/t/w-subst-*.docx).
    const SUBSTITUTED: [(&str, &str); 5] = [("Helvetica", "Arial"), ("Times", "Times New Roman"), ("Arabic Transparent", "Arial"), ("\u{ff8d}\u{ff99}\u{ff8d}\u{ff9e}\u{ff81}\u{ff76}", "Arial"), ("\u{ff80}\u{ff72}\u{ff91}\u{ff7d}\u{ff9e}\u{ff9b}\u{ff8f}\u{ff9d}", "Times New Roman")];
    let trimmed = name.trim();
    let looked_up = SUBSTITUTED.iter().find(|(asked, _)| trimmed.eq_ignore_ascii_case(asked)).map_or(trimmed, |(_, to)| *to);
    if LATIN_ONLY.iter().any(|l| looked_up.eq_ignore_ascii_case(l)) { "\u{ff2d}\u{ff33} \u{660e}\u{671d}" } else { name }
}

/// The typeface Word draws a character in when the typeface of its font slot has no glyph for it and the character stands apart from the others (no character
/// before it in the line that was drawn in a typeface of this kind: `FallbackCarry` is the rule for those): one for each character, whatever the `hAnsi` or the
/// `eastAsia` typeface, the language is. The table is the data file `fallback_typefaces.tsv` (ranges `first last typeface`, one range per row so that a measured
/// range can be widened by a row), made by `scripts/gen-word-fallback-typefaces.py` from Word 365's PDFs on Windows of 2026-11-11
/// (`tasks/doc/m98-fallback-isolated.tsv`: 1283 characters of nine blocks, 2000 - 206F, 2100 - 218F, 2190 - 22FF, 2460 - 24FF, 25A0 - 27BF, each set apart by
/// spaces, in `hAnsi` Century and Calibri with `eastAsia` Yu Mincho and MS Mincho; the drawn typeface read from the PDF's BaseFont). Measured and not derived from a
/// rule (user decision 2026-11-11, docs/rule/measuredConstantsRule.md "測った係数を使ってよい例外"); only the characters measured are in it. Not measured: the table for
/// `hAnsi` typefaces other than Century and Calibri (expected to be this one, as the two agree character for character), `w:hint="eastAsia"`, Complex Script, vertical text.
const FALLBACK_TYPEFACES_TSV: &str = include_str!("fallback_typefaces.tsv");

/// Where the fallback typeface depends on the `hAnsi` typeface (#188, Word 365 on Windows, 2026-11-27): the rows of `fallback_typefaces_by_hansi.tsv`, made by
/// `scripts/gen-word-fallback-by-hansi.py` from the characters of the nine blocks above set apart, in 15 `hAnsi` typefaces. An `hAnsi` typeface of the Mincho family (ＭＳ 明朝,
/// ＭＳ Ｐ明朝, 游明朝) draws ⁊ ⁎ ⁕ (204A - 205E), ‗ ‣ ⇕ ▬ ► ◄ ◘ ◙ in Times New Roman, where Calibri, Century, Arial, Courier New, Meiryo, ＭＳ ゴシック and 游ゴシック draw them in
/// Segoe UI Symbol, Cambria Math or Courier New; Segoe UI draws ․ ‥ ‵ ※ Ⅰ - ⅼ ⑴ - ⒵ in ＭＳ ゴシック instead of ＭＳ 明朝. The `eastAsia` typeface does not change it.
const FALLBACK_BY_HANSI_TSV: &str = include_str!("fallback_typefaces_by_hansi.tsv");

/// The family of an `hAnsi` typeface that has its own fallback typefaces (`fallback_typefaces_by_hansi.tsv`).
fn hansi_family(typeface: &str) -> Option<&'static str> {
    let t = typeface.trim();
    const MINCHO: [&str; 6] = ["ＭＳ 明朝", "ＭＳ Ｐ明朝", "游明朝", "MS Mincho", "MS PMincho", "Yu Mincho"];
    if MINCHO.iter().any(|m| t.eq_ignore_ascii_case(m)) {
        Some("mincho")
    } else if t.eq_ignore_ascii_case("Segoe UI") {
        Some("segoeui")
    } else {
        None
    }
}

/// `fallback_typeface` for a character of the `hAnsi` typeface `h_ansi`: the typeface its family draws it in where that differs (`fallback_typefaces_by_hansi.tsv`).
pub fn fallback_typeface_in(h_ansi: &str, c: char) -> Option<&'static str> {
    hansi_family(h_ansi).and_then(|family| family_fallback_typeface(family, c)).or_else(|| fallback_typeface(c))
}

/// The row of `fallback_typefaces_by_hansi.tsv` for `c` in the family `family` (`hansi_family`'s names), if it has one.
fn family_fallback_typeface(family: &str, c: char) -> Option<&'static str> {
    static TABLE: std::sync::OnceLock<Vec<(&'static str, u32, u32, &'static str)>> = std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        FALLBACK_BY_HANSI_TSV
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .filter_map(|l| {
                let mut f = l.split('\t');
                Some((f.next()?, u32::from_str_radix(f.next()?, 16).ok()?, u32::from_str_radix(f.next()?, 16).ok()?, f.next()?))
            })
            .collect()
    });
    let u = c as u32;
    table.iter().find(|(fam, first, last, _)| *fam == family && *first <= u && u <= *last).map(|(.., name)| *name)
}

/// The typeface Excel for Windows draws `c` in when the cell's typeface has no glyph for it, where that is measured: the box drawing characters and the block
/// elements (2500-259F), whatever the cell's typeface, in the typefaces Word takes for them in Segoe UI (─ ═ █ in Arial, ┌ ━ in ＭＳ ゴシック, ╭ in Segoe UI
/// Symbol, ▁ in Cambria Math). Excel 365's PDFs (K0279, 2026-12-18): every character of the two blocks, set apart, in cells of Calibri, Segoe UI and Candara,
/// all three alike. `None` for the other characters (not measured: Excel takes Arial where Word takes Courier New for ■ and → in Candara, so Word's table is
/// not Excel's).
pub fn excel_fallback_typeface(c: char) -> Option<&'static str> {
    if !(0x2500..=0x259f).contains(&(c as u32)) {
        return None;
    }
    family_fallback_typeface("segoeui", c).or_else(|| fallback_typeface(c))
}

/// A character the carrying over of Word's fallback typeface looks at: see `FallbackCarry::next`.
#[derive(Clone, Copy, Debug)]
pub struct CarryInput<'a> {
    pub c: char,
    pub slot: FontSlot,
    /// The `ascii` / `hAnsi` typeface of the character's run (the typeface of its slot).
    pub typeface: &'a str,
    pub bold: bool,
    pub italic: bool,
    /// Whether the character begins a line that is wrapped (not the paragraph's first, nor one after `w:br`: those are cut by the text before them being no text).
    pub line_start: bool,
    /// Whether `typeface` has a glyph for the character.
    pub has_glyph: bool,
}

/// What `FallbackCarry::next` decided for a character.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CarryChoice {
    /// The typeface Word draws the character in when `typeface` has no glyph for it (`None`: `typeface` itself, or what the table does not know).
    pub fallback: Option<&'static str>,
    /// The previous character's typeface was taken, and the character set apart would have another: a line that begins with the character draws it in the other.
    pub carried: bool,
}

/// Word's carrying over of a fallback typeface from the character before (#M98, `tasks/doc/m98-word-fallback-carry.md`, Word 365 on Windows).
///
/// For a character of the `hAnsi` slot (no `w:hint`) whose run's typeface `H` has no glyph for it: if the character before it, seen past a zero width space, is a
/// character of the `hAnsi` slot that was drawn in a fallback typeface `F` (set apart or carried over), on the same line, in a run with the same `hAnsi` typeface,
/// bold and italic, and `F` has a glyph for the character, it is drawn in `F`; else in the typeface the table (`fallback_typeface`) gives it. What cuts the
/// carrying over: a space, a no-break space, a tab, a character `H` has (so one drawn in `H`), a character of another slot, `w:br` or a paragraph's end
/// (`reset`), the first character of a wrapped line (`CarryInput::line_start`), a change of the run's `hAnsi` typeface, bold or italic. What does not: a run
/// boundary where only colour, size, underline, language or the `eastAsia` typeface differ. It goes on for any number of characters, and does not act backwards.
#[derive(Clone, Debug, Default)]
pub struct FallbackCarry {
    /// The previous character's Word typeface, and the typeface, bold and italic of its run.
    previous: Option<(&'static str, String, bool, bool)>,
}

impl FallbackCarry {
    /// Nothing before the next character: a tab, a line break, a picture, the start of a paragraph.
    pub fn reset(&mut self) {
        self.previous = None;
    }

    /// Decide for the next character of the line. `has_glyph(typeface, c)` is whether Word's typeface has a glyph (`None`: not known, taken as none).
    pub fn next(&mut self, input: CarryInput, has_glyph: impl Fn(&str, char) -> Option<bool>) -> CarryChoice {
        let CarryInput { c, slot, typeface, bold, italic, line_start, has_glyph: own } = input;
        // A zero width space is seen through: it neither cuts nor carries.
        if c == '\u{200b}' {
            return CarryChoice { fallback: fallback_typeface_in(typeface, c), carried: false };
        }
        if slot != FontSlot::HAnsi || own || c == ' ' || c == '\u{a0}' || c == '\t' {
            self.previous = None;
            return CarryChoice { fallback: None, carried: false };
        }
        let apart = fallback_typeface_in(typeface, c);
        let carried_from = self
            .previous
            .as_ref()
            .filter(|(_, h, b, i)| !line_start && h == typeface && *b == bold && *i == italic)
            .map(|(f, ..)| *f)
            .filter(|f| has_glyph(f, c) == Some(true));
        let chosen = carried_from.or(apart);
        let carried = carried_from.is_some() && carried_from != apart;
        self.previous = chosen.map(|f| (f, typeface.to_string(), bold, italic));
        CarryChoice { fallback: chosen, carried }
    }

    /// Whether a fallback typeface is waiting to be carried to the next character.
    pub fn is_carrying(&self) -> bool {
        self.previous.is_some()
    }
}

/// The typeface Word draws `c` in when its slot's typeface has no glyph for it (`fallback_typefaces.tsv`), if that is known.
pub fn fallback_typeface(c: char) -> Option<&'static str> {
    static TABLE: std::sync::OnceLock<Vec<(u32, u32, &'static str)>> = std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        FALLBACK_TYPEFACES_TSV
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .filter_map(|l| {
                let mut f = l.split('\t');
                Some((u32::from_str_radix(f.next()?, 16).ok()?, u32::from_str_radix(f.next()?, 16).ok()?, f.next()?))
            })
            .collect()
    });
    let u = c as u32;
    let at = table.partition_point(|(_, last, _)| *last < u);
    table.get(at).filter(|(first, _, _)| *first <= u).map(|(_, _, name)| *name)
}

/// The typeface Word draws a CJK ideograph in when the run's `eastAsia` typeface has no glyph for it (`fallback_typefaces_cjk.tsv`, made by
/// `scripts/gen-word-fallback-cjk.py` from Windows Word 16.0.20625's PDFs of 2026-12-20, `tasks/doc/k0192-cjk-fallback-isolated.tsv`: the 15245 ideographs of
/// U+3400..4DBF, U+4E00..9FFF and U+F900..FAFF that ＭＳ 明朝 lacks, each set apart, in SimSun, PMingLiU, Yu Gothic or Batang, the same in runs of `eastAsia`
/// ＭＳ 明朝 in English and Japanese, Calibri and 游明朝; #400 60c8b69ce1). Measured, not derived from a rule: the fallback typefaces are an exception the user allowed
/// (docs/rule/measuredConstantsRule.md, "測った係数を使ってよい例外"). `None` for a character not in it.
pub fn fallback_typeface_east_asian(c: char) -> Option<&'static str> {
    static TABLE: std::sync::OnceLock<Vec<(u32, u32, &'static str)>> = std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        include_str!("fallback_typefaces_cjk.tsv")
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .filter_map(|l| {
                let mut f = l.split('\t');
                Some((u32::from_str_radix(f.next()?, 16).ok()?, u32::from_str_radix(f.next()?, 16).ok()?, f.next()?))
            })
            .collect()
    });
    let u = c as u32;
    // The Mathematical Alphanumeric Symbols (U+1D400..1D7FF, outside the BMP, so of the `eastAsia` slot) are drawn in Cambria Math, at its own widths, whatever the run's `ascii`,
    // `hAnsi` and `eastAsia` typefaces (Word 365's PDF of `test/fixtures/issue461/w08_math_letters.docx`: 𝑥 𝑦 𝑧 𝐀 𝐁 𝟙 𝟚 in five runs of Calibri, Cambria Math and ＭＳ 明朝 all
    // in CambriaMath, 7.47 / 7.86 / 6.78 pt at 14 pt; 𠀋 of the same runs stays in ＭＳ 明朝; #461 T08).
    if (0x1D400..=0x1D7FF).contains(&u) {
        return Some("Cambria Math");
    }
    let at = table.partition_point(|(_, last, _)| *last < u);
    table.get(at).filter(|(first, _, _)| *first <= u).map(|(_, _, name)| *name)
}

/// The typeface a font box shows for character `c` of a run whose typefaces by script are these (GitHub issue #387): the one of its slot (`font_slot`; the
/// Complex Script one for those characters), else the first of the others. The one rule of every font box: the document's runs (`FlowRunStyle::slot_typeface`)
/// and the text of shapes, slides and sheets' shapes (`TextStyle::shown_typeface`) ask it.
pub fn slot_typeface_in<'a>(c: char, east_asia_hint: bool, latin: Option<&'a str>, h_ansi: Option<&'a str>, east_asian: Option<&'a str>, cs: Option<&'a str>) -> Option<&'a str> {
    if is_complex_script(c)
        && let Some(f) = cs
    {
        return Some(f);
    }
    match font_slot(c, east_asia_hint) {
        FontSlot::Ascii => latin.or(east_asian),
        FontSlot::HAnsi => h_ansi.or(latin).or(east_asian),
        FontSlot::EastAsia => east_asian.or(latin),
    }
    .or(cs)
}

/// The `w:rFonts` attribute whose typeface draws a character.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontSlot {
    Ascii,
    HAnsi,
    EastAsia,
}

/// The font slot of a character, by its Unicode range and `w:hint="eastAsia"` (`east_asia_hint`): [MS-OI29500] 2.1.88 (Part 1 17.3.2.26, rFonts), the
/// table of Unicode blocks, in its ranges; what it does not list is `hAnsi`. Word 365 on Windows draws the characters of Word's PDFs (tasks/doc/m76-word-font-slots.md,
/// m78-word-fallback-fonts.md: letters, é, ■ □ … ‘ ’ “ ” — → × ÷ ° ± α Я ‰ § † ※ ① ♪ ☆ in the `hAnsi` typeface, and with the hint all of them but é in the
/// `eastAsia` one; ㈱ 〒 ㎡ in `eastAsia` without it) in these slots; neither the language, the neighbours nor the paragraph's text change it.
/// Not here: the exceptions of the table that depend on the run's language being Chinese or on the `eastAsia` typeface's character set (E0 – FC, 0100 – 02AF, 1E00 – 1EFF
/// with the hint), which nothing measured.
pub fn font_slot(c: char, east_asia_hint: bool) -> FontSlot {
    let u = c as u32;
    let by_hint = if east_asia_hint { FontSlot::EastAsia } else { FontSlot::HAnsi };
    match u {
        0x0000..=0x007f => FontSlot::Ascii,
        0x00a1 | 0x00a4 | 0x00a7 | 0x00a8 | 0x00aa | 0x00ad | 0x00af | 0x00b0..=0x00b4 | 0x00b6..=0x00ba | 0x00bc..=0x00bf | 0x00d7 | 0x00f7 => by_hint,
        0x00a0..=0x02af => FontSlot::HAnsi,
        // Spacing Modifier Letters, Combining Diacritical Marks, Greek, Cyrillic.
        0x02b0..=0x03cf | 0x0400..=0x04ff => by_hint,
        // Hebrew to Thaana.
        0x0590..=0x07bf => FontSlot::Ascii,
        0x1100..=0x11ff => FontSlot::EastAsia,
        0x1e00..=0x1eff => FontSlot::HAnsi,
        // General Punctuation to Dingbats (2000 – 27BF, every block of them).
        0x2000..=0x27bf => by_hint,
        0x2e80..=0x2eff => by_hint,
        // Kangxi Radicals, Ideographic Description, CJK Symbols and Punctuation to CJK Compatibility, Extension A, Unified Ideographs, Yi.
        0x2f00..=0x2fdf | 0x2ff0..=0x33ff | 0x3400..=0x4dbf | 0x4e00..=0x9faf | 0xa000..=0xa4cf => FontSlot::EastAsia,
        // Hangul Syllables to the surrogates (so a character outside the BMP too).
        0xac00..=0xd7af | 0xd800..=0xdfff | 0x10000.. => FontSlot::EastAsia,
        0xe000..=0xf8ff => by_hint,
        0xf900..=0xfaff => FontSlot::EastAsia,
        0xfb00..=0xfb1c => by_hint,
        0xfb1d..=0xfdff => FontSlot::Ascii,
        0xfe30..=0xfe6f => FontSlot::EastAsia,
        0xfe70..=0xfefe => FontSlot::Ascii,
        0xff00..=0xffef => FontSlot::EastAsia,
        _ => FontSlot::HAnsi,
    }
}

/// How an inline picture is turned, flipped, cut and outlined (`a:xfrm` rot,
/// flipH, flipV, `a:srcRect` and `a:ln` of its `pic:pic`); the default changes nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PictureLook {
    /// Clockwise, in 60 000ths of a degree (0 to 21 600 000).
    pub rotation: i32,
    pub flip_h: bool,
    pub flip_v: bool,
    /// The part of the picture left out at each side, in 100 000ths.
    pub crop: crate::model::Crop,
    /// Outline around the picture (`pic:spPr/a:ln`).
    pub stroke: Option<Stroke>,
    /// 明るさ・コントラスト (`a:lum`): bright and contrast in 100 000ths (-100 000 to 100 000).
    pub luminance: Option<(i32, i32)>,
    /// Recoloured from dark to light between two colours (`a:duotone`; grayscale is black and white).
    pub duotone: Option<(crate::drawing::Rgb, crate::drawing::Rgb)>,
    /// Alternative text (`wp:docPr/@descr`, `@title`).
    pub alt_text: crate::model::AltText,
    /// Whether the picture is marked as decorative (`a1611:decorative/@val="1"`).
    pub decorative: bool,
    /// Object name (`wp:docPr/@name`).
    pub name: String,
    /// The file an `INCLUDEPICTURE` field names, when the picture is that field's result (read again when the fields are updated).
    pub linked_file: Option<String>,
    /// Soft edge blur radius in EMU (`a:effectLst/a:softEdge`).
    pub soft_edge: Option<i64>,
    /// The shadow and the reflection (`a:effectLst/a:outerShdw`, `a:reflection`).
    pub shadow: Option<crate::Shadow>,
    pub reflection: Option<crate::Reflection>,
    /// The colour made clear (`a:blip/a:clrChange` to a colour with no opacity).
    pub clear: Option<crate::drawing::Rgb>,
    /// Additional colour and opacity effects on the picture (`a:blip`'s children).
    pub effects: crate::model::BlipEffects,
    /// Preset geometry the picture is cut to (`pic:spPr/a:prstGeom/@prst`), or None for standard rectangle.
    pub geometry: Option<crate::drawing::Geometry>,
    /// The room a shadow, a line or a turn takes around the picture (`wp:effectExtent` l, t, r, b), in EMU.
    pub effect_extent: [i64; 4],
}

impl PictureLook {
    /// Whether the picture has no turn, flips, crop, stroke, colour, shape, shadow, reflection or transparent colour (it is drawn
    /// as a simple inline picture; anything else is drawn as a picture shape, which draws it: K0119 T4).
    pub fn is_visual_default(&self) -> bool {
        self.rotation == 0
            && !self.flip_h
            && !self.flip_v
            && self.crop == Default::default()
            && self.stroke.is_none()
            && self.luminance.is_none()
            && self.duotone.is_none()
            && self.soft_edge.is_none()
            && self.effects.is_none()
            && self.shadow.is_none()
            && self.reflection.is_none()
            && self.clear.is_none()
            && self.geometry.as_ref().map_or(true, |g| matches!(g, crate::drawing::Geometry::Rect))
    }
}

/// How a text-wrapping line break (`<w:br w:type="textWrapping" w:clear="…"/>`,
/// ECMA-376 Part 1 §17.18.3 `ST_BrClear`) advances past floating objects.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub enum BreakClear {
    /// Normal line break (`w:clear="none"` or omitted).
    #[default]
    None,
    /// Advance below floating objects on the left side (`w:clear="left"`).
    Left,
    /// Advance below floating objects on the right side (`w:clear="right"`).
    Right,
    /// Advance below floating objects on both sides (`w:clear="all"`).
    All,
}

impl BreakClear {
    /// Parse an OOXML `w:clear` attribute value into a [`BreakClear`].
    pub fn from_xml(val: Option<&str>) -> Self {
        match val {
            Some("left") => Self::Left,
            Some("right") => Self::Right,
            Some("all") => Self::All,
            _ => Self::None,
        }
    }

    /// OOXML `w:clear` attribute value, or `None` for the default (`BreakClear::None`).
    pub fn to_xml(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Left => Some("left"),
            Self::Right => Some("right"),
            Self::All => Some("all"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FlowRunKind {
    Text(String),
    /// A tab character: moves to the next tab stop.
    Tab,
    /// An absolute position tab (`w:ptab`, ECMA-376 Part 1 §17.3.3.23): moves to the left, centre or right
    /// of the margins (`relative_to_margin`: `true`) or of the paragraph's indents (`false`).
    PositionalTab { align: TabAlign, relative_to_margin: bool, leader: bool },
    /// A line break within the paragraph.
    LineBreak,
    /// A text-wrapping line break that clears floating objects on one or both sides
    /// (`<w:br w:type="textWrapping" w:clear="left|right|all"/>`).
    ClearBreak(BreakClear),
    /// An inline picture of this size (turned, flipped and cut as `look` says).
    Picture { media: MediaId, size: EmuSize, look: PictureLook },
    /// An inline or anchored DrawingML / WordprocessingML shape.
    Shape(Box<Shape>),
    /// The number of the page the run is on (a `PAGE` field).
    PageNumber,
    /// Continue on the next page.
    PageBreak,
    /// Continue in the next column (`w:br w:type="column"`; the next page
    /// without columns).
    ColumnBreak,
    /// The document's file name (a `FILENAME` field), with the text Word
    /// last showed for it.
    FileName(String),
    /// The page number of bookmark `bookmark` (a `PAGEREF` field), shown
    /// as `shown` (the field's result, as last updated).
    PageRef { bookmark: String, shown: String },
    /// ルビ (`w:ruby`): `base` in the run's style with `text` over it,
    /// `size` (hundredths of a point) and `raise` (from the base's
    /// baseline to the ruby's, hundredths of a point) as `w:hps` and
    /// `w:hpsRaise` give them (`raise` keeps the file's half points: Word draws it in whole points, `ruby_drawn_raise`), aligned as `align`;
    /// `font` is the ruby's own typefaces (the `w:rFonts` of `w:rt`'s run, GitHub issue #380), `None` for the base's.
    Ruby { base: String, text: String, size: u32, raise: u32, align: RubyAlign, font: Option<RubyFonts> },
    /// A field ibisOffice works out (`SEQ` for a caption's number, `REF`
    /// for a cross-reference), shown as `shown` (its last result).
    /// `instruction` is the field's code, trimmed (`SEQ 図 \* ARABIC`).
    Field { instruction: String, shown: String },
    /// A footnote's (or endnote's) mark in the text (`w:footnoteReference`,
    /// `w:endnoteReference`): note `id` of [`FlowDocument::footnotes`] or
    /// `endnotes`, shown as its number.
    NoteRef { endnote: bool, id: u32 },
    /// The note's number at the start of its own text (`w:footnoteRef`,
    /// `w:endnoteRef`).
    NoteMark,
    /// The line of a note separator (`w:separator`, ECMA-376 Part 1 §17.11.23: 2 inches; `full`: `w:continuationSeparator`, §17.11.1: as wide as the paragraph). Only in the
    /// paragraphs of [`NoteSeparatorBlocks`].
    NoteSeparatorLine { full: bool },
    /// Where comment `id`'s range starts and ends (`w:commentRangeStart`,
    /// `w:commentRangeEnd`), and its mark (`w:commentReference`): not drawn.
    CommentStart(u32),
    CommentEnd(u32),
    CommentRef(u32),
    /// A checkbox content control (`w14:checkbox` within `w:sdt`).
    CheckBox { checked: bool, checked_char: char, unchecked_char: char },
    /// A drop-down list or combo box content control (`w:dropDownList` or `w:comboBox` within `w:sdt`).
    DropDownList { items: Vec<(String, String)>, selected: usize, combo: bool },
    /// A date picker content control (`w:date` within `w:sdt`).
    DatePicker { full_date: String, date_format: String, text: String },
    /// A rich text content control (`w:sdt` without type-specific controls);
    /// `placeholder`: `text` is the prompt (`w:showingPlcHdr`), not content.
    RichText { text: String, placeholder: bool },
    /// A plain text content control (`w:text` within `w:sdt`); `placeholder` as above.
    PlainText { text: String, placeholder: bool },
    /// A picture content control (`w14:picture` or `w:picture` within `w:sdt`);
    /// `placeholder`: whether it is showing the placeholder image (`w:showingPlcHdr`).
    PictureControl { media: MediaId, size: EmuSize, look: PictureLook, placeholder: bool },
    /// A building block gallery content control (`w:docPartList` or `w:docPartObj` within `w:sdt`).
    BuildingBlockGallery { gallery: String, category: String, text: String, placeholder: bool },
    /// A repeating section content control (`w15:repeatingSection` within `w:sdt`).
    RepeatingSection { section_title: String, items: Vec<String>, selected: usize, do_not_allow_insert_delete: bool },
    /// A group content control (`w:group` within `w:sdt`).
    Group { text: String, placeholder: bool },
    /// A legacy form field (`w:ffData` within `w:fldChar`: `FORMTEXT`, `FORMCHECKBOX`, or `FORMDROPDOWN`).
    FormField(FormFieldData),
    /// A math formula (`m:oMath`, `m:oMathPara`, or a MathType OLE equation `w:object` #403).
    /// `display`: paragraph-level display equation (`m:oMathPara`).
    /// `ole`: provenance when opened from a MathType OLE object (`Equation.DSMT4` / `Equation.3`);
    /// `None` for native OMML or newly created / pasted formulas.
    Math { math: crate::math::Math, display: bool, ole: Option<Box<MathOle>> },
}

/// Provenance of a MathType OLE equation (`w:object`, `ProgID="Equation.DSMT4"` / `"Equation.3"`, #403).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MathOle {
    /// Original preview picture (`v:imagedata`) and its VML display size when opened.
    pub preview: Option<(MediaId, EmuSize)>,
    /// Original `o:OLEObject/@ProgID` (e.g. `"Equation.DSMT4"` or `"Equation.3"`).
    pub prog_id: String,
    /// Formula as parsed on open; while the run's `math == *original_math`, the OLE object is untouched
    /// (drawn from its original preview at exact Word size and saved back byte-for-byte).
    pub original_math: Box<crate::math::Math>,
    /// Unique identifier within the opened document (`"{part}#{ole_rid}#{shape_id}"`) binding the run
    /// back to its original `<w:object>` on save. Cleared on paste so pasted copies save as OMML.
    pub source_key: Option<String>,
}

impl MathOle {
    /// Whether this MathType equation is still unchanged from when the document was opened.
    pub fn is_untouched(&self, current: &crate::math::Math) -> bool {
        self.source_key.is_some() && current == self.original_math.as_ref()
    }
}

impl FlowRunKind {
    /// Construct a native OMML math run (`ole: None`).
    pub fn math(math: crate::math::Math, display: bool) -> Self {
        Self::Math { math, display, ole: None }
    }

    /// Return the [`BreakClear`] mode if this run is a line break (normal or clearing).
    pub fn break_clear(&self) -> Option<BreakClear> {
        match self {
            Self::LineBreak => Some(BreakClear::None),
            Self::ClearBreak(clear) => Some(*clear),
            _ => None,
        }
    }
}

/// A legacy form field's data (`w:ffData` within `w:fldChar`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormFieldData {
    pub name: String,
    pub enabled: bool,
    pub calc_on_exit: bool,
    pub kind: FormFieldKind,
}

/// The kind of legacy form field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormFieldKind {
    /// Text input form field (`FORMTEXT` / `w:textInput`).
    TextInput {
        value: String,
        default: String,
        max_length: usize,
        /// `true` when the OOXML field had an explicit `<w:fldChar w:fldCharType="separate"/>` with empty result text
        /// (`A::END`, K0192 Phase H6 H6-4), suppressing fabrication of 5 placeholder NBSPs.
        empty_result: bool,
    },
    /// Check box form field (`FORMCHECKBOX` / `w:checkBox`).
    CheckBox {
        checked: bool,
        default: bool,
        size_auto: bool,
        /// Explicit checkbox size in half-points (`<w:size w:val="..."/>`, K0192 Phase H6 H6-4); `None` when `size_auto` or omitted.
        size: Option<u32>,
    },
    /// Drop-down list form field (`FORMDROPDOWN` / `w:ddList`).
    DropDown {
        items: Vec<String>,
        selected: usize,
        default: usize,
    },
}

impl FormFieldKind {
    /// The characters of a text field's blank result: what Word leaves in a field nobody has typed in.
    const BLANK_RESULT: &'static str = "\u{a0}\u{a0}\u{a0}\u{a0}\u{a0}";

    /// The text the field shows: a text field's result, nothing where the file's result is empty (the default text does not stand in for it: Word), or its default text, or the blank result; a drop-down's
    /// chosen item; nothing for a check box (it is a drawing, one position wide). The paragraph's text, its length, the layout and the save all take it from here.
    pub fn shown_text(&self) -> &str {
        match self {
            FormFieldKind::TextInput { value, .. } if !value.is_empty() => value,
            FormFieldKind::TextInput { empty_result: true, .. } => "",
            FormFieldKind::TextInput { default, .. } if !default.is_empty() => default,
            FormFieldKind::TextInput { .. } => Self::BLANK_RESULT,
            FormFieldKind::CheckBox { .. } => "",
            FormFieldKind::DropDown { items, selected, .. } => items.get(*selected).map_or("", |s| s.as_str()),
        }
    }
}

/// A comment (`comments.xml`), a reply to another (`parent`) and whether
/// it is resolved (`commentsExtended.xml`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Comment {
    pub id: u32,
    pub author: String,
    pub initials: String,
    /// `w:date`, as written (`2026-10-01T09:00:00Z`).
    pub date: String,
    pub blocks: Vec<Block>,
    /// The comment this one answers.
    pub parent: Option<u32>,
    pub done: bool,
    /// The `w14:paraId` of its last paragraph, which `commentsExtended.xml`
    /// names it by.
    pub para_id: Option<String>,
}

/// A footnote or endnote: its id (`w:id`) and its text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Note {
    pub id: u32,
    pub blocks: Vec<Block>,
    /// The reference to it has a mark of its own (`w:customMarkFollows`: the text after the reference is the mark, `*`, `†`): it takes no automatic number, nor does it count
    /// in the numbering of the others (Word: 1, *, 2).
    pub custom_mark: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlowRun {
    pub kind: FlowRunKind,
    /// The formatting the run is drawn with: styles and direct formatting
    /// folded together (see [`FlowParagraph::resolve`]).
    pub style: FlowRunStyle,
    /// The run's direct formatting (its `w:rPr`, without the character
    /// style).
    pub format: RunFormat,
    /// The character style (`w:rStyle`).
    pub char_style: Option<String>,
    /// The link the run is part of (`w:hyperlink`).
    pub link: Option<Link>,
    /// A tracked change the run is (`w:ins`, `w:del`, `w:rPrChange`).
    pub revision: Option<Revision>,
    /// 個別のフィールドコード表示（Word の「フィールドコードの表示/非表示」Shift+F9 / ⇧F9）。
    pub show_field_code: bool,
    /// フィールドのロック（Word の「フィールドのロック」Ctrl+F11 / ⌘F11、w:fldLock="1"）。
    /// ロック中はフィールド更新（F9）による再計算をスキップする。
    pub field_locked: bool,
    /// What a content control run (`w:sdt`) says about itself: its title, tag
    /// and locks (`None` when it has none).
    pub control: Option<Box<ControlInfo>>,
}

/// A content control's title (`w:alias`), tag (`w:tag`), lock (`w:lock`) and plain-text multi-line flag (`w:text/@w:multiLine`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ControlInfo {
    pub title: String,
    pub tag: String,
    pub lock: ControlLock,
    pub multi_line: bool,
    /// What it is bound to (`w:dataBinding`, K0434).
    pub binding: Option<crate::bound_controls::BoundTo>,
}

/// `w:lock`: whether the control can be deleted and whether its content can
/// be edited.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ControlLock {
    #[default]
    None,
    /// `sdtLocked`: the control cannot be deleted; its content can be edited.
    Control,
    /// `contentLocked`: the content cannot be edited; the control can be deleted.
    Content,
    /// `sdtContentLocked`: neither.
    Both,
}

impl ControlLock {
    pub fn keeps_control(self) -> bool {
        matches!(self, Self::Control | Self::Both)
    }
    pub fn keeps_content(self) -> bool {
        matches!(self, Self::Content | Self::Both)
    }
    /// The `w:lock/@w:val`.
    pub fn name(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Control => Some("sdtLocked"),
            Self::Content => Some("contentLocked"),
            Self::Both => Some("sdtContentLocked"),
        }
    }
    pub fn from_name(name: &str) -> Self {
        match name {
            "sdtLocked" => Self::Control,
            "contentLocked" => Self::Content,
            "sdtContentLocked" => Self::Both,
            _ => Self::None,
        }
    }
}

/// A tracked change: who made it, when, and what.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Revision {
    pub kind: RevisionKind,
    pub author: String,
    /// `w:date`, as written.
    pub date: String,
    /// The other change of the same text (K0345): the insertion a deletion is in (`w:del` inside `w:ins`: one added it, another deleted it), or the
    /// formatting change of text that is inserted or deleted too (`w:rPrChange`).
    pub also: Option<Box<Revision>>,
}

impl Revision {
    pub fn new(kind: RevisionKind, author: impl Into<String>, date: impl Into<String>) -> Self {
        Self { kind, author: author.into(), date: date.into(), also: None }
    }

    /// The changes of the text: this one, and the others it has.
    pub fn all(&self) -> impl Iterator<Item = &Revision> {
        std::iter::successors(Some(self), |r| r.also.as_deref())
    }

    /// The insertion among them, if the text was added as a tracked change.
    pub fn insertion(&self) -> Option<&Revision> {
        self.all().find(|r| r.kind.is_insert())
    }

    /// The deletion among them.
    pub fn deletion(&self) -> Option<&Revision> {
        self.all().find(|r| r.kind.is_delete())
    }

    /// The formatting change among them.
    pub fn formatting(&self) -> Option<&Revision> {
        self.all().find(|r| matches!(r.kind, RevisionKind::Format(_)))
    }

    /// The same change (what it is, by whom, when), whatever others the text has.
    pub fn is_same(&self, other: &Revision) -> bool {
        self.kind == other.kind && self.author == other.author && self.date == other.date
    }

    /// Whether the text goes when `author` deletes it with the changes recorded: what one added oneself is not marked, it is taken away.
    pub fn goes_when_deleted_by(&self, author: &str) -> bool {
        self.insertion().is_some_and(|i| i.author == author)
    }

    /// `change` made to text that has `had` already.
    pub fn over(had: Option<Revision>, mut change: Revision) -> Revision {
        change.also = had.map(Box::new);
        change
    }

    /// The text after the changes `resolves` takes are accepted or rejected (its formatting put back where that is what one says): the changes that
    /// are left, or an error when the text goes.
    pub fn settle(self, accept: bool, resolves: &dyn Fn(&Revision) -> bool, format: &mut RunFormat) -> Result<Option<Revision>, Gone> {
        let mut left: Vec<Revision> = Vec::new();
        let mut next = Some(self);
        while let Some(mut r) = next {
            next = r.also.take().map(|b| *b);
            if !resolves(&r) {
                left.push(r);
                continue;
            }
            match r.kind {
                RevisionKind::Insert | RevisionKind::MoveTo if !accept => return Err(Gone),
                RevisionKind::Delete | RevisionKind::MoveFrom if accept => return Err(Gone),
                RevisionKind::Format(old) if !accept => *format = old,
                _ => {}
            }
        }
        Ok(left.into_iter().rev().fold(None, |had, r| Some(Revision::over(had, r))))
    }
}

/// The text goes with the change that is settled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gone;

/// A paragraph's formatting changed as a tracked change (`w:pPrChange`): the style and the direct formatting it had before, who changed
/// it and when (#396 S3). Rejecting it puts them back.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParaRevision {
    pub style: Option<String>,
    pub direct: ParaFormat,
    pub author: String,
    /// `w:date`, as written.
    pub date: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RevisionKind {
    /// Text inserted (`w:ins`).
    Insert,
    /// Text deleted, still in the document until accepted (`w:del`).
    Delete,
    /// Formatting changed; this was the run's own formatting before
    /// (`w:rPrChange`).
    Format(RunFormat),
    /// Text moved from this location (`w:moveFrom`).
    MoveFrom,
    /// Text moved to this location (`w:moveTo`).
    MoveTo,
}

impl RevisionKind {
    /// Whether this revision acts as an insertion (new text appearing).
    pub fn is_insert(&self) -> bool {
        matches!(self, Self::Insert | Self::MoveTo)
    }

    /// Whether this revision acts as a deletion (text being removed).
    pub fn is_delete(&self) -> bool {
        matches!(self, Self::Delete | Self::MoveFrom)
    }

    /// Whether what this revision marks goes when it is accepted (`accept`) or rejected: a deletion accepted, an insertion rejected (a
    /// formatting change goes neither way).
    pub fn mark_goes(&self, accept: bool) -> bool {
        if accept { self.is_delete() } else { self.is_insert() }
    }

    /// Whether this revision is part of a move operation (`w:moveFrom` or `w:moveTo`).
    pub fn is_move(&self) -> bool {
        matches!(self, Self::MoveFrom | Self::MoveTo)
    }
}

/// Where a link goes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Link {
    /// An address outside the document (a relationship's target).
    Url(String),
    /// A bookmark of the document (`w:anchor`).
    Anchor(String),
}

impl FlowRun {
    /// A run with no direct formatting, drawn with `style` until the
    /// paragraph is resolved again.
    pub fn new(kind: FlowRunKind, style: FlowRunStyle) -> Self {
        Self { kind, style, format: RunFormat::default(), char_style: None, link: None, revision: None, show_field_code: false, field_locked: false, control: None }
    }

    /// The characters the run takes in a paragraph's positions: a text
    /// run's characters, one for anything else.
    pub fn len(&self) -> usize {
        match &self.kind {
            FlowRunKind::Text(t) => t.chars().count(),
            // A drop-down is one position (as Word and the saving count it), whatever item it shows.
            FlowRunKind::DropDownList { .. } => 1,
            FlowRunKind::DatePicker { text, .. } => text.chars().count(),
            // A ruby is as many positions as its base has characters: the caret goes between them (K0211 R49, D24 A, as a text content control's text).
            FlowRunKind::Ruby { base, .. } => base.chars().count(),
            FlowRunKind::RichText { text, .. }
            | FlowRunKind::PlainText { text, .. }
            | FlowRunKind::BuildingBlockGallery { text, .. }
            | FlowRunKind::Group { text, .. } => text.chars().count(),
            FlowRunKind::RepeatingSection { items, selected, .. } => {
                items.get(*selected).map_or(0, |s| s.chars().count())
            }
            FlowRunKind::FormField(f) => match &f.kind {
                FormFieldKind::CheckBox { .. } => 1,
                kind => kind.shown_text().chars().count(),
            },
            _ => 1,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Whether this run is a legacy form field (`w:ffData`).
    pub fn is_form_field(&self) -> bool {
        matches!(self.kind, FlowRunKind::FormField(_))
    }

    /// The legacy form field data, if applicable.
    pub fn form_field(&self) -> Option<&FormFieldData> {
        match &self.kind {
            FlowRunKind::FormField(f) => Some(f),
            _ => None,
        }
    }

    /// The legacy form field data as mutable, if applicable.
    pub fn form_field_mut(&mut self) -> Option<&mut FormFieldData> {
        match &mut self.kind {
            FlowRunKind::FormField(f) => Some(f),
            _ => None,
        }
    }

    /// Whether this run is a content control (`w:sdt`).
    pub fn is_content_control(&self) -> bool {
        matches!(self.kind, FlowRunKind::CheckBox { .. } | FlowRunKind::DropDownList { .. } | FlowRunKind::DatePicker { .. } | FlowRunKind::RichText { .. } | FlowRunKind::PlainText { .. } | FlowRunKind::PictureControl { .. } | FlowRunKind::BuildingBlockGallery { .. } | FlowRunKind::RepeatingSection { .. } | FlowRunKind::Group { .. })
    }

    /// Whether this run is a group content control (`w:group`).
    pub fn is_group(&self) -> bool {
        matches!(self.kind, FlowRunKind::Group { .. })
    }

    /// The group content control properties (text, placeholder), if applicable.
    pub fn group(&self) -> Option<(&str, bool)> {
        match &self.kind {
            FlowRunKind::Group { text, placeholder } => Some((text.as_str(), *placeholder)),
            _ => None,
        }
    }

    /// Whether this run is a repeating section content control.
    pub fn is_repeating_section(&self) -> bool {
        matches!(self.kind, FlowRunKind::RepeatingSection { .. })
    }

    /// The repeating section properties (section_title, items, selected, do_not_allow_insert_delete), if applicable.
    pub fn repeating_section(&self) -> Option<(&str, &[String], usize, bool)> {
        match &self.kind {
            FlowRunKind::RepeatingSection { section_title, items, selected, do_not_allow_insert_delete } => {
                Some((section_title.as_str(), items.as_slice(), *selected, *do_not_allow_insert_delete))
            }
            _ => None,
        }
    }

    /// Whether this run is a building block gallery content control.
    pub fn is_building_block_gallery(&self) -> bool {
        matches!(self.kind, FlowRunKind::BuildingBlockGallery { .. })
    }

    /// The building block gallery properties (gallery, category, text, placeholder), if applicable.
    pub fn building_block_gallery(&self) -> Option<(&str, &str, &str, bool)> {
        match &self.kind {
            FlowRunKind::BuildingBlockGallery { gallery, category, text, placeholder } => {
                Some((gallery.as_str(), category.as_str(), text.as_str(), *placeholder))
            }
            _ => None,
        }
    }

    /// Whether this run is a picture (`Picture` or `PictureControl`).
    pub fn is_picture(&self) -> bool {
        matches!(self.kind, FlowRunKind::Picture { .. } | FlowRunKind::PictureControl { .. })
    }

    /// The picture's media id, size and look, if it is a picture run.
    pub fn picture(&self) -> Option<(MediaId, EmuSize, &PictureLook)> {
        match &self.kind {
            FlowRunKind::Picture { media, size, look } | FlowRunKind::PictureControl { media, size, look, .. } => Some((*media, *size, look)),
            _ => None,
        }
    }

    /// Whether this run is a field (`PageNumber`, `FileName`, `PageRef`, `Field`).
    pub fn is_field(&self) -> bool {
        matches!(self.kind, FlowRunKind::PageNumber | FlowRunKind::FileName(_) | FlowRunKind::PageRef { .. } | FlowRunKind::Field { .. })
    }

    /// Whether this field is locked from recalculation.
    pub fn is_field_locked(&self) -> bool {
        self.is_field() && self.field_locked
    }

    /// The field code instruction of this run, if it is a field.
    pub fn field_code(&self) -> Option<String> {
        match &self.kind {
            FlowRunKind::PageNumber => Some("PAGE".to_string()),
            FlowRunKind::FileName(_) => Some("FILENAME".to_string()),
            FlowRunKind::PageRef { bookmark, .. } => Some(format!("PAGEREF {bookmark}")),
            FlowRunKind::Field { instruction, .. } => Some(instruction.trim().to_string()),
            _ => None,
        }
    }

    /// The formatted field code with braces as shown in Word (`{ PAGE }`).
    pub fn display_field_code(&self) -> Option<String> {
        self.field_code().map(|code| format!("{{ {code} }}"))
    }

    /// Whether this field should show its field code rather than its cached result.
    /// In Word, this is evaluated as the XOR of the document-wide toggle (Alt+F9)
    /// and the per-field toggle (Shift+F9).
    pub fn is_field_code_shown(&self, doc_global: bool) -> bool {
        self.is_field() && (doc_global ^ self.show_field_code)
    }
}

impl Default for FlowRun {
    fn default() -> Self {
        Self {
            kind: FlowRunKind::Text(String::new()),
            style: FlowRunStyle::default(),
            format: RunFormat::default(),
            char_style: None,
            link: None,
            revision: None,
            show_field_code: false,
            field_locked: false, control: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabAlign {
    #[default]
    Left,
    Center,
    Right,
    Decimal,
    /// A vertical bar drawn at the position (`w:val="bar"`); text does not stop there.
    Bar,
    /// A list tab (`w:val="num"`).
    Num,
}

impl TabAlign {
    /// The values of `w:tab/@w:val` (a stop's kind) and of `w:ptab/@w:alignment`, one table for reading and writing.
    const NAMES: [(&'static str, TabAlign); 6] = [
        ("left", TabAlign::Left),
        ("center", TabAlign::Center),
        ("right", TabAlign::Right),
        ("decimal", TabAlign::Decimal),
        ("bar", TabAlign::Bar),
        ("num", TabAlign::Num),
    ];

    /// The kind a `w:val` names (`end` is the strict spelling of `right`, `start` of `left`); `None` for `clear` and unknown ones.
    pub fn from_xml(name: &str) -> Option<TabAlign> {
        match name {
            "end" => Some(TabAlign::Right),
            "start" => Some(TabAlign::Left),
            _ => Self::NAMES.iter().find(|(n, _)| *n == name).map(|(_, a)| *a),
        }
    }

    /// The `w:val` that names this kind.
    pub fn xml_name(self) -> &'static str {
        Self::NAMES.iter().find(|(_, a)| *a == self).map_or("left", |(n, _)| n)
    }
}

/// What leads to a tab stop (`w:tab/@w:leader`): kept as the file has it, so saving does not turn one kind into another.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabLeader {
    #[default]
    None,
    Dot,
    Hyphen,
    Underscore,
    Heavy,
    MiddleDot,
}

impl TabLeader {
    const NAMES: [(&'static str, TabLeader); 5] = [
        ("dot", TabLeader::Dot),
        ("hyphen", TabLeader::Hyphen),
        ("underscore", TabLeader::Underscore),
        ("heavy", TabLeader::Heavy),
        ("middleDot", TabLeader::MiddleDot),
    ];

    /// The leader a `w:leader` names (`none`, absent and unknown ones are no leader).
    pub fn from_xml(name: Option<&str>) -> TabLeader {
        name.and_then(|name| Self::NAMES.iter().find(|(n, _)| *n == name)).map_or(TabLeader::None, |(_, l)| *l)
    }

    /// The `w:leader` that names this leader (`None` when there is no leader to write).
    pub fn xml_name(self) -> Option<&'static str> {
        Self::NAMES.iter().find(|(_, l)| *l == self).map(|(n, _)| *n)
    }

    pub fn is_some(self) -> bool {
        self != TabLeader::None
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TabStop {
    /// From the paragraph's left edge of the text area (the page margin).
    pub position: Emu,
    pub align: TabAlign,
    /// Dots or a line leading to the stop.
    pub leader: TabLeader,
}

/// Word 2010's text effects of a run (the `w14:` elements of its `w:rPr`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextEffects {
    /// An outline (`w14:textOutline`): its width (EMU) and colour.
    pub outline: Option<(Emu, Rgb)>,
    /// A glow (`w14:glow`): its radius (EMU), colour and opacity (0 to 255).
    pub glow: Option<(Emu, Rgb, u8)>,
    /// A shadow (`w14:shadow`).
    pub shadow: Option<TextShadow>,
    /// A gradient fill (`w14:textFill/w14:gradFill`): stops (position in 100 000ths, colour) and the angle in
    /// 60 000ths of a degree (0: left to right).
    pub gradient: Option<(Vec<(u32, Rgb)>, i32)>,
    /// The gradient is a path one (`w14:path`, from the middle) and not a linear one.
    pub gradient_path: bool,
    /// A solid fill (`w14:textFill/w14:solidFill`): colour and opacity (0 to 255).
    pub solid_fill: Option<(Rgb, u8)>,
    /// No fill (`w14:textFill/w14:noFill`): only the outline shows.
    pub no_fill: bool,
    /// The outline's dash (`w14:textOutline/w14:prstDash`, `a:prstDash`'s names), `None` solid.
    pub outline_dash: Option<crate::LineDash>,
    /// A gradient of the outline (`w14:textOutline/w14:gradFill`), as `gradient`.
    pub outline_gradient: Option<(Vec<(u32, Rgb)>, i32)>,
    /// A reflection (`w14:reflection`).
    pub reflection: Option<crate::Reflection>,
    /// A bevel (`w14:props3d/w14:bevelT`).
    pub bevel: Option<crate::Bevel>,
}

/// A text shadow (`w14:shadow`): blur and distance (EMU), direction (60 000ths of a degree), colour, opacity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextShadow {
    pub blur: Emu,
    pub distance: Emu,
    pub direction: i32,
    pub color: Rgb,
    pub alpha: u8,
    /// Scale (`w14:sx`, `w14:sy`, 100 000ths), skew (`w14:kx`, `w14:ky`, 60 000ths of a degree) and alignment (`w14:algn`).
    pub sx: i32,
    pub sy: i32,
    pub kx: i32,
    pub ky: i32,
    pub align: crate::TileAlign,
}

/// A two-color shading pattern (`ST_Shd` stripes and crosses).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShadingPattern {
    HorzStripe,
    VertStripe,
    ReverseDiagStripe,
    DiagStripe,
    HorzCross,
    DiagCross,
    ThinHorzStripe,
    ThinVertStripe,
    ThinReverseDiagStripe,
    ThinDiagStripe,
    ThinHorzCross,
    ThinDiagCross,
}

impl ShadingPattern {
    pub fn from_ooxml(v: &str) -> Option<Self> {
        match v {
            "horzStripe" => Some(Self::HorzStripe),
            "vertStripe" => Some(Self::VertStripe),
            "reverseDiagStripe" => Some(Self::ReverseDiagStripe),
            "diagStripe" => Some(Self::DiagStripe),
            "horzCross" => Some(Self::HorzCross),
            "diagCross" => Some(Self::DiagCross),
            "thinHorzStripe" => Some(Self::ThinHorzStripe),
            "thinVertStripe" => Some(Self::ThinVertStripe),
            "thinReverseDiagStripe" => Some(Self::ThinReverseDiagStripe),
            "thinDiagStripe" => Some(Self::ThinDiagStripe),
            "thinHorzCross" => Some(Self::ThinHorzCross),
            "thinDiagCross" => Some(Self::ThinDiagCross),
            _ => None,
        }
    }

    /// `w:shd/@w:val`.
    pub fn ooxml(self) -> &'static str {
        match self {
            Self::HorzStripe => "horzStripe",
            Self::VertStripe => "vertStripe",
            Self::ReverseDiagStripe => "reverseDiagStripe",
            Self::DiagStripe => "diagStripe",
            Self::HorzCross => "horzCross",
            Self::DiagCross => "diagCross",
            Self::ThinHorzStripe => "thinHorzStripe",
            Self::ThinVertStripe => "thinVertStripe",
            Self::ThinReverseDiagStripe => "thinReverseDiagStripe",
            Self::ThinDiagStripe => "thinDiagStripe",
            Self::ThinHorzCross => "thinHorzCross",
            Self::ThinDiagCross => "thinDiagCross",
        }
    }
}

/// How a border is drawn (`ST_Border`). The art borders (`apples`, …),
/// which Word draws as plain lines around paragraphs and cells, are
/// `Single`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BorderStyle {
    #[default]
    Single,
    /// Drawn as `Single`; heavier where borders meet.
    Thick,
    Double,
    Triple,
    Dotted,
    Dashed,
    DotDash,
    DotDotDash,
    DashSmallGap,
    DashDotStroked,
    ThinThickSmallGap,
    ThickThinSmallGap,
    ThinThickThinSmallGap,
    ThinThickMediumGap,
    ThickThinMediumGap,
    ThinThickThinMediumGap,
    ThinThickLargeGap,
    ThickThinLargeGap,
    ThinThickThinLargeGap,
    Wave,
    DoubleWave,
    ThreeDEmboss,
    ThreeDEngrave,
    Outset,
    Inset,
}

impl BorderStyle {
    /// The `ST_Border` name of the line (`w:val` of a border).
    pub fn ooxml(self) -> &'static str {
        use BorderStyle::*;
        match self {
            Single => "single",
            Thick => "thick",
            Double => "double",
            Triple => "triple",
            Dotted => "dotted",
            Dashed => "dashed",
            DotDash => "dotDash",
            DotDotDash => "dotDotDash",
            DashSmallGap => "dashSmallGap",
            DashDotStroked => "dashDotStroked",
            ThinThickSmallGap => "thinThickSmallGap",
            ThickThinSmallGap => "thickThinSmallGap",
            ThinThickThinSmallGap => "thinThickThinSmallGap",
            ThinThickMediumGap => "thinThickMediumGap",
            ThickThinMediumGap => "thickThinMediumGap",
            ThinThickThinMediumGap => "thinThickThinMediumGap",
            ThinThickLargeGap => "thinThickLargeGap",
            ThickThinLargeGap => "thickThinLargeGap",
            ThinThickThinLargeGap => "thinThickThinLargeGap",
            Wave => "wave",
            DoubleWave => "doubleWave",
            ThreeDEmboss => "threeDEmboss",
            ThreeDEngrave => "threeDEngrave",
            Outset => "outset",
            Inset => "inset",
        }
    }
}

macro_rules! define_art_borders {
    ($(($variant:ident, $name:literal)),* $(,)?) => {
        /// An ECMA-376 picture / art border style (`ST_Border`).
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum ArtBorder {
            $($variant),*
        }

        impl ArtBorder {
            /// Every art border, in ST_Border's order.
            pub const ALL: &'static [ArtBorder] = &[$(Self::$variant),*];

            pub fn from_name(name: &str) -> Option<Self> {
                match name {
                    $($name => Some(Self::$variant),)*
                    _ => None,
                }
            }

            pub fn as_str(&self) -> &'static str {
                match self {
                    $(Self::$variant => $name,)*
                }
            }
        }
    };
}

define_art_borders! {
    (Apples, "apples"),
    (ArchedScallops, "archedScallops"),
    (BabyPacifier, "babyPacifier"),
    (BabyRattle, "babyRattle"),
    (Balloons3Colors, "balloons3Colors"),
    (BalloonsHotAir, "balloonsHotAir"),
    (BasicBlackDashes, "basicBlackDashes"),
    (BasicBlackDots, "basicBlackDots"),
    (BasicBlackSquares, "basicBlackSquares"),
    (BasicThinLines, "basicThinLines"),
    (BasicWhiteDashes, "basicWhiteDashes"),
    (BasicWhiteDots, "basicWhiteDots"),
    (BasicWhiteSquares, "basicWhiteSquares"),
    (BasicWideInline, "basicWideInline"),
    (BasicWideMidline, "basicWideMidline"),
    (BasicWideOutline, "basicWideOutline"),
    (Bats, "bats"),
    (Birds, "birds"),
    (BirdsFlight, "birdsFlight"),
    (Cabins, "cabins"),
    (CakeSlice, "cakeSlice"),
    (CandyCorn, "candyCorn"),
    (CelticKnotwork, "celticKnotwork"),
    (CertificateBanner, "certificateBanner"),
    (ChainLink, "chainLink"),
    (ChampagneBottle, "champagneBottle"),
    (CheckedBarBlack, "checkedBarBlack"),
    (CheckedBarColor, "checkedBarColor"),
    (Checkered, "checkered"),
    (ChristmasTree, "christmasTree"),
    (CirclesLines, "circlesLines"),
    (CirclesRectangles, "circlesRectangles"),
    (ClassicalWave, "classicalWave"),
    (Clocks, "clocks"),
    (Compass, "compass"),
    (Confetti, "confetti"),
    (ConfettiGrays, "confettiGrays"),
    (ConfettiOutline, "confettiOutline"),
    (ConfettiStreamers, "confettiStreamers"),
    (ConfettiWhite, "confettiWhite"),
    (CornerTriangles, "cornerTriangles"),
    (CouponCutoutDashes, "couponCutoutDashes"),
    (CouponCutoutDots, "couponCutoutDots"),
    (CrazyMaze, "crazyMaze"),
    (CreaturesButterfly, "creaturesButterfly"),
    (CreaturesFish, "creaturesFish"),
    (CreaturesInsects, "creaturesInsects"),
    (CreaturesLadyBug, "creaturesLadyBug"),
    (CrossStitch, "crossStitch"),
    (Cup, "cup"),
    (DecoArch, "decoArch"),
    (DecoArchColor, "decoArchColor"),
    (DecoBlocks, "decoBlocks"),
    (DiamondsGray, "diamondsGray"),
    (DoubleD, "doubleD"),
    (DoubleDiamonds, "doubleDiamonds"),
    (Earth1, "earth1"),
    (Earth2, "earth2"),
    (EclipsingSquares1, "eclipsingSquares1"),
    (EclipsingSquares2, "eclipsingSquares2"),
    (EggsBlack, "eggsBlack"),
    (Fans, "fans"),
    (Film, "film"),
    (Firecrackers, "firecrackers"),
    (FlowersBlockPrint, "flowersBlockPrint"),
    (FlowersDaisies, "flowersDaisies"),
    (FlowersModern1, "flowersModern1"),
    (FlowersModern2, "flowersModern2"),
    (FlowersPansy, "flowersPansy"),
    (FlowersRedRose, "flowersRedRose"),
    (FlowersRoses, "flowersRoses"),
    (FlowersTeacup, "flowersTeacup"),
    (FlowersTiny, "flowersTiny"),
    (Gems, "gems"),
    (GingerbreadMan, "gingerbreadMan"),
    (Gradient, "gradient"),
    (Handmade1, "handmade1"),
    (Handmade2, "handmade2"),
    (HeartBalloon, "heartBalloon"),
    (HeartGray, "heartGray"),
    (Hearts, "hearts"),
    (HeebieJeebies, "heebieJeebies"),
    (Holly, "holly"),
    (HouseFunky, "houseFunky"),
    (Hypnotic, "hypnotic"),
    (IceCreamCones, "iceCreamCones"),
    (LightBulb, "lightBulb"),
    (Lightning1, "lightning1"),
    (Lightning2, "lightning2"),
    (MapPins, "mapPins"),
    (MapleLeaf, "mapleLeaf"),
    (MapleMuffins, "mapleMuffins"),
    (Marquee, "marquee"),
    (MarqueeToothed, "marqueeToothed"),
    (Moons, "moons"),
    (Mosaic, "mosaic"),
    (MusicNotes, "musicNotes"),
    (Northwest, "northwest"),
    (Ovals, "ovals"),
    (Packages, "packages"),
    (PalmsBlack, "palmsBlack"),
    (PalmsColor, "palmsColor"),
    (PaperClips, "paperClips"),
    (Papyrus, "papyrus"),
    (PartyFavor, "partyFavor"),
    (PartyGlass, "partyGlass"),
    (Pencils, "pencils"),
    (People, "people"),
    (PeopleWaving, "peopleWaving"),
    (PeopleHats, "peopleHats"),
    (Poinsettias, "poinsettias"),
    (PostageStamp, "postageStamp"),
    (Pumpkin1, "pumpkin1"),
    (PushPinNote2, "pushPinNote2"),
    (PushPinNote1, "pushPinNote1"),
    (Pyramids, "pyramids"),
    (PyramidsAbove, "pyramidsAbove"),
    (Quadrants, "quadrants"),
    (Rings, "rings"),
    (Safari, "safari"),
    (Sawtooth, "sawtooth"),
    (SawtoothGray, "sawtoothGray"),
    (ScaredCat, "scaredCat"),
    (Seattle, "seattle"),
    (ShadowedSquares, "shadowedSquares"),
    (SharksTeeth, "sharksTeeth"),
    (ShorebirdTracks, "shorebirdTracks"),
    (Skyrocket, "skyrocket"),
    (SnowflakeFancy, "snowflakeFancy"),
    (Snowflakes, "snowflakes"),
    (Sombrero, "sombrero"),
    (Southwest, "southwest"),
    (Stars, "stars"),
    (StarsTop, "starsTop"),
    (Stars3d, "stars3d"),
    (StarsBlack, "starsBlack"),
    (StarsShadowed, "starsShadowed"),
    (Sun, "sun"),
    (Swirligig, "swirligig"),
    (TornPaper, "tornPaper"),
    (TornPaperBlack, "tornPaperBlack"),
    (Trees, "trees"),
    (TriangleParty, "triangleParty"),
    (Triangles, "triangles"),
    (Tribal1, "tribal1"),
    (Tribal2, "tribal2"),
    (Tribal3, "tribal3"),
    (Tribal4, "tribal4"),
    (Tribal5, "tribal5"),
    (Tribal6, "tribal6"),
    (Triangle1, "triangle1"),
    (Triangle2, "triangle2"),
    (TriangleCircle1, "triangleCircle1"),
    (TriangleCircle2, "triangleCircle2"),
    (Shapes1, "shapes1"),
    (Shapes2, "shapes2"),
    (TwistedLines1, "twistedLines1"),
    (TwistedLines2, "twistedLines2"),
    (Vine, "vine"),
    (Waveline, "waveline"),
    (WeavingAngles, "weavingAngles"),
    (WeavingBraid, "weavingBraid"),
    (WeavingRibbon, "weavingRibbon"),
    (WeavingStrips, "weavingStrips"),
    (WhiteFlowers, "whiteFlowers"),
    (Woodwork, "woodwork"),
    (XIllusions, "xIllusions"),
    (ZanyTriangles, "zanyTriangles"),
    (ZigZag, "zigZag"),
    (ZigZagStitch, "zigZagStitch"),
}

/// A border line (of a paragraph or a table cell).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlowBorder {
    /// The line's width (`w:sz`), EMU.
    pub width: Emu,
    pub color: Rgb,
    pub style: BorderStyle,
    /// The distance from the text (`w:space`, points), EMU.
    pub space: Emu,
    /// Picture border (art border) style for page borders (`w:pgBorders`).
    pub art: Option<ArtBorder>,
    /// `w:color="auto"`: the colour is Word's automatic one (black on a light page; `color` is what is drawn).
    pub auto: bool,
    /// The theme colour the line refers to (`w:themeColor`, `w:themeTint`, `w:themeShade`; `color` is what it works out to).
    pub theme: Option<crate::ThemeRef>,
}

impl FlowBorder {
    /// The bands across the border from its outer side: widths in EMU and
    /// whether each is drawn (a line) or a gap. Measured on Word's PDF: the
    /// "thin" lines of the small and large gaps are 0.75 pt.
    pub fn bands(&self) -> Vec<(Emu, bool)> {
        const PT: Emu = 12_700;
        let w = self.width;
        let t = PT * 3 / 4;
        use BorderStyle::*;
        let (lines, gaps): (Vec<Emu>, Vec<Emu>) = match self.style {
            Double => (vec![w, w], vec![w]),
            Triple => (vec![w, w, w], vec![w, w]),
            ThinThickSmallGap => (vec![w, t], vec![t]),
            ThickThinSmallGap => (vec![t, w], vec![t]),
            ThinThickThinSmallGap => (vec![t, w, t], vec![t, t]),
            ThinThickMediumGap => (vec![w, w / 2], vec![w / 2]),
            ThickThinMediumGap => (vec![w / 2, w], vec![w / 2]),
            ThinThickThinMediumGap => (vec![w / 2, w, w / 2], vec![w / 2, w / 2]),
            ThinThickLargeGap => (vec![2 * t, t], vec![w]),
            ThickThinLargeGap => (vec![t, 2 * t], vec![w]),
            ThinThickThinLargeGap => (vec![t, 2 * t, t], vec![w, w]),
            // Word: a wave is 2.5 pt high and a double wave two of them, one above the other (a 0.75 pt line).
            DoubleWave => (vec![PT * 11 / 4, PT * 11 / 4], vec![]),
            Wave => (vec![PT * 13 / 4], vec![]),
            // Word: a band 3.5 pt across whatever the width, of short slanted lines.
            DashDotStroked => (vec![PT * 7 / 2], vec![]),
            ThreeDEmboss | ThreeDEngrave => (vec![w + t], vec![]),
            _ => (vec![w], vec![]),
        };
        let mut out = Vec::new();
        for (i, l) in lines.iter().enumerate() {
            out.push((*l, true));
            if let Some(g) = gaps.get(i) {
                out.push((*g, false));
            }
        }
        out
    }

    /// The whole width across the border.
    pub fn total(&self) -> Emu {
        self.bands().iter().map(|b| b.0).sum()
    }

    /// The dashes along the border, drawn and gap lengths repeating (EMU);
    /// `None` for a solid line. Measured on Word's PDF, in line widths.
    pub fn dashes(&self) -> Option<Vec<Emu>> {
        let w = self.width.max(3_175);
        use BorderStyle::*;
        Some(match self.style {
            Dotted => vec![w, w],
            Dashed => vec![3 * w, w],
            DashSmallGap => vec![4 * w, w],
            DotDash => vec![27 * w / 4, 3 * w, 3 * w, 3 * w],
            DotDotDash => vec![23 * w / 4, 2 * w, 2 * w, 2 * w, 2 * w, 2 * w],
            _ => return None,
        })
    }
}

/// Where a drop cap is placed (`w:framePr/@w:dropCap`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum DropCapLocation {
    #[default]
    None,
    Drop,
    Margin,
}

/// Text frame drop cap properties (`w:framePr/@w:dropCap`, `@w:lines`, `@w:hSpace`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DropCap {
    pub location: DropCapLocation,
    /// Vertical height in lines (default 3, 1..=10).
    pub lines: u32,
    /// Distance from surrounding text in EMU (default 0).
    pub space: Emu,
}

impl Default for DropCap {
    fn default() -> Self {
        Self {
            location: DropCapLocation::None,
            lines: 3,
            space: 0,
        }
    }
}

/// A paragraph's text frame placed on the page (`w:framePr` with `w:w`, not a drop cap): its width and where it goes, as a floating table's (`w:hAnchor`, `w:vAnchor`, `w:x`,
/// `w:xAlign`, `w:y`, `w:yAlign`, and `w:hSpace`, `w:vSpace` as the distance from the text), and whether the text goes round it (`w:wrap` `around`, `auto`, `tight`, `through`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextFrame {
    /// Its width (`w:w`); 0 when the frame has none: it is as wide as its widest line of text.
    pub width: Emu,
    pub float: TableFloat,
    pub wrap: FrameWrap,
    /// Its height (`w:h`), 0 when it has none, and what the height means.
    pub height: Emu,
    pub height_rule: FrameHeightRule,
}

/// How the text goes round a paragraph's frame (`w:framePr/@w:wrap`): beside it (`around`, `auto`, `tight`, `through`), only above and below it (`notBeside`: the frame takes the
/// whole width of the text), or not at all (`none`: the frame is drawn over the text, which is set as if it were not there; Word's PDFs of #191's frame tests).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameWrap {
    Around,
    NotBeside,
    None,
}

/// `w:framePr/@w:hRule`: the frame's height is `w:h` (`exact`: the lines that start below it are not drawn), at least it (`atLeast`, and also when `w:hRule` is left out), or
/// its text's (`auto`: `w:h` is not read). Word's PDFs of #191's frame tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameHeightRule {
    Auto,
    AtLeast,
    Exact,
}

/// Attribute-level `w:framePr` properties so a paragraph style and direct `w:framePr` merge per attribute (ECMA-376 §17.3.1.11).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextFramePatch {
    pub width: Option<Emu>,
    pub horz_anchor: Option<TableAnchor>,
    pub vert_anchor: Option<TableAnchor>,
    pub x: Option<Emu>,
    pub x_align: Option<TableAlign>,
    pub y: Option<Emu>,
    pub y_align: Option<TableAlign>,
    pub h_space: Option<Emu>,
    pub v_space: Option<Emu>,
    pub wrap: Option<FrameWrap>,
    pub height: Option<Emu>,
    pub height_rule: Option<FrameHeightRule>,
}

impl TextFramePatch {
    pub fn overlay(&mut self, other: &Self) {
        if other.width.is_some() {
            self.width = other.width;
        }
        if other.horz_anchor.is_some() {
            self.horz_anchor = other.horz_anchor;
        }
        if other.vert_anchor.is_some() {
            self.vert_anchor = other.vert_anchor;
        }
        if other.x_align.is_some() {
            self.x_align = other.x_align;
            self.x = other.x;
        } else if other.x.is_some() {
            self.x = other.x;
            self.x_align = None;
        }
        if other.y_align.is_some() {
            self.y_align = other.y_align;
            self.y = other.y;
        } else if other.y.is_some() {
            self.y = other.y;
            self.y_align = None;
        }
        if other.h_space.is_some() {
            self.h_space = other.h_space;
        }
        if other.v_space.is_some() {
            self.v_space = other.v_space;
        }
        if other.wrap.is_some() {
            self.wrap = other.wrap;
        }
        if other.height.is_some() {
            self.height = other.height;
        }
        if other.height_rule.is_some() {
            self.height_rule = other.height_rule;
        }
    }

    pub fn resolve(&self) -> Option<TextFrame> {
        let width = self.width.filter(|&w| w > 0);
        let placed = self.x.is_some() || self.y.is_some() || self.x_align.is_some() || self.y_align.is_some() || self.height.is_some();
        let width = width.or(if placed { Some(0) } else { None })?;
        let horz_anchor = self.horz_anchor.unwrap_or(TableAnchor::Text);
        // Word 365 (issue #400 G4 fr13 probe): an omitted vAnchor with an explicit y / non-inline yAlign anchors to the margin; without one it anchors to the text.
        let vert_anchor = self.vert_anchor.unwrap_or_else(|| {
            if self.y.is_some() || self.y_align.is_some_and(|a| a != TableAlign::Inline) {
                TableAnchor::Margin
            } else {
                TableAnchor::Text
            }
        });
        let h_space = self.h_space.unwrap_or(0);
        let v_space = self.v_space.unwrap_or(0);
        let height = self.height.filter(|&h| h > 0).unwrap_or(0);
        let height_rule = match (self.height_rule, height > 0) {
            (Some(r), _) => r,
            (None, false) => FrameHeightRule::Auto,
            (None, true) => FrameHeightRule::AtLeast,
        };
        Some(TextFrame {
            width,
            float: TableFloat {
                horz_anchor,
                vert_anchor,
                x: self.x.unwrap_or(0),
                x_align: self.x_align,
                y: self.y.unwrap_or(0),
                y_align: self.y_align,
                distance: [h_space, h_space, v_space, v_space],
                overlap: TableOverlap::Overlap,
            },
            wrap: self.wrap.unwrap_or(FrameWrap::Around),
            height,
            height_rule,
        })
    }
}

/// What the model holds for a `w:softHyphen` (an optional hyphen) in a run's text, a private-use character, so that a U+00AD written in `w:t` (which Word draws
/// as a hyphen, #M136) stays U+00AD and the two can be told apart. [`FlowParagraph::text`] has it as U+00AD; the layout takes it as the optional hyphen.
pub const OPTIONAL_HYPHEN: char = '\u{F8AD}';

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FlowParagraph {
    /// Names the paragraph in the document (unique; see
    /// [`FlowDocument::new_id`]). A save finds the paragraph's element by it.
    pub id: u32,
    /// A drop cap on the paragraph's initial letter (`w:framePr w:dropCap="drop|margin"`).
    pub drop_cap: Option<DropCap>,
    /// A text frame (`w:framePr` without `w:dropCap`), such as a page-number frame in a footer.
    pub framed: bool,
    /// Where such a frame with a width of its own (`w:framePr w:w`) is placed on the page, the body's text going round it.
    pub frame: Option<TextFrame>,
    /// The paragraph style (`w:pStyle`); `None` for the default one.
    pub style: Option<String>,
    /// The style of the table the paragraph is in, which it inherits from.
    pub table_style: Option<String>,
    /// The parts of that table its cell is in (its style's conditional
    /// formatting, in order).
    pub table_regions: Vec<TableRegion>,
    /// Direct paragraph formatting (`w:pPr`).
    pub direct: ParaFormat,
    /// Direct formatting of the paragraph mark (`w:pPr/w:rPr`).
    pub mark_format: RunFormat,
    /// The character style of the paragraph mark (`w:pPr/w:rPr/w:rStyle`), under its direct formatting: a style that hides it hides the mark as a direct `w:vanish`
    /// does (Windows Word's PDFs, K0192 Phase H8 H8-5). Kept for the layout; the save keeps the element as the file has it.
    pub mark_char_style: Option<String>,
    /// The paragraph mark is a tracked change (`w:pPr/w:rPr/w:del`, `w:ins`, `w:moveFrom`, `w:moveTo`): a deleted one joins the
    /// paragraph to the next when it is accepted, an inserted one when it is rejected (#123, #396 S2).
    pub mark_revision: Option<Revision>,
    /// The paragraph's formatting changed as a tracked change (`w:pPr/w:pPrChange`): the style and the formatting before (#396 S3).
    pub format_revision: Option<ParaRevision>,
    pub runs: Vec<FlowRun>,
    pub align: FlowAlign,
    pub text_alignment: FontAlign,
    /// Indents from the text area's edges.
    pub left: Emu,
    pub right: Emu,
    /// Where the first line starts, relative to `left` (negative for a
    /// hanging indent).
    pub first_line: Emu,
    /// Indents in character units (1/100 of a character, e.g. 100 = 1 char).
    /// `w:ind/@w:leftChars`, `w:ind/@w:rightChars`, `w:ind/@w:firstLineChars` (negative for `w:hangingChars`).
    pub left_chars: Option<i32>,
    pub right_chars: Option<i32>,
    pub first_line_chars: Option<i32>,
    pub space_before: Emu,
    pub space_after: Emu,
    /// The space before and after in lines (`w:spacing/@w:beforeLines`, `@w:afterLines`; 1/100 of a line). When present they take
    /// precedence over `space_before` and `space_after` (ECMA-376 17.3.1.33); the layout turns them into lengths.
    pub space_before_lines: Option<i32>,
    pub space_after_lines: Option<i32>,
    pub line: LineHeight,
    /// Lines snap to the page's line grid.
    pub snap_to_grid: bool,
    /// A line of exact spacing (`line`) is taller by as much as its largest text is larger than the paragraph mark, and its baseline goes down with it
    /// (`FlowDocument::exact_line_baseline_em`). `false` (every Word paragraph): the line is its spacing whatever its text. Set by a reader of another
    /// word processor's files whose lines are spaced so: Ichitaro's (`ibis-jtd`), for the paragraphs on the page's line grid, not those with a line feed of
    /// their own (K0290).
    pub exact_line_grows: bool,
    /// A quarter em of space between Japanese and Latin letters
    /// (`w:autoSpaceDE`), and between Japanese and digits (`w:autoSpaceDN`).
    pub auto_space_letters: bool,
    pub auto_space_digits: bool,
    pub page_break_before: bool,
    /// Its lines get no line numbers (`w:suppressLineNumbers`).
    pub suppress_line_numbers: bool,
    /// 段落単位で自動ハイフネーションを行わない (`w:suppressAutoHyphens`).
    pub suppress_auto_hyphens: bool,
    /// 同じスタイルの段落間にスペースを追加しない (`w:contextualSpacing`):
    /// the space before and after is not added between paragraphs of the
    /// same style.
    pub contextual_spacing: bool,
    /// The space before or after is Word's automatic one (`w:beforeAutospacing`, `w:afterAutospacing`; 14 pt, none at a
    /// cell's start or end).
    pub auto_before: bool,
    pub auto_after: bool,
    /// widow/orphan control (`w:widowControl`, on unless the file turns it
    /// off): a paragraph's page does not end with its first line alone or
    /// start with its last line alone.
    pub widow_control: bool,
    pub keep_with_next: bool,
    pub keep_lines: bool,
    pub kinsoku: bool,
    pub word_wrap: bool,
    pub overflow_punct: bool,
    pub bidi: bool,
    /// 見出し段落が折りたたまれているか (`w15:collapsed`, MS-DOCX 2.6.27 `CT_OnOff`).
    pub collapsed: bool,
    pub tabs: Vec<TabStop>,
    /// Tab stop positions explicitly cleared (`<w:tab w:val="clear" w:pos="..."/>`) in the
    /// resolved paragraph style + direct `w:tabs` overlay, used to suppress the implicit
    /// hanging-indent tab stop at `pos == left` (ECMA-376 Part 1 §17.3.1.12, K0192 Phase H3).
    pub cleared_tabs: Vec<Emu>,
    pub shading: Option<Rgb>,
    pub shading_fill: Option<Rgb>,
    pub shading_pattern: Option<ShadingPattern>,
    pub shading_color: Option<Rgb>,
    /// Borders: top, right, bottom, left.
    pub borders: [Option<FlowBorder>; 4],
    /// The space (`w:space`, EMU) of an edge of `w:pBdr` set to `none` (top, right, bottom, left; 0 for any other edge, `nil` included): Word draws no line
    /// there but keeps the space as room above (top) and below (bottom) the group of paragraphs with the same borders (#400 547e7; Word for Mac's and
    /// Windows Word 365's PDFs of `test/fixtures/issue400-h/h.docx`: 10 pt more under the group with `<w:bottom w:val="none" w:sz="0" w:space="10"/>`, none
    /// with `nil`).
    pub none_border_space: [Emu; 4],
    /// The border between this paragraph and the next when the two are one group (`w:pBdr/w:between`, ECMA-376 Part 1 §17.3.1.4; GitHub issue #400).
    pub border_between: Option<FlowBorder>,
    /// The style of the paragraph mark, which sets an empty paragraph's
    /// height.
    pub mark: FlowRunStyle,
    /// The list item the paragraph is (resolved from its style and its own
    /// `w:numPr`): the list and the level.
    pub list: Option<ListRef>,
    /// A section ends with the paragraph (`w:pPr/w:sectPr`): where the next
    /// starts. The sections' own page setups are not read.
    pub section_break: SectionBreak,
    /// The setup of the section the paragraph ends (with a section break).
    pub section: Option<std::sync::Arc<SectionSetup>>,
    /// Bookmarks starting in the paragraph (their names), such as the
    /// `_Toc…` a table of contents links to.
    pub bookmarks: Vec<String>,
    /// Where each of `bookmarks` starts in the paragraph's text, in characters (as read from the file; editing the paragraph does not move them, so a place is kept to the
    /// paragraph's length when it is used): the PDF's destination of a link to a bookmark is at the character it starts at. Empty or shorter than `bookmarks`: 0.
    pub bookmark_at: Vec<usize>,
    /// The bookmarks that end in this paragraph (`w:bookmarkEnd`), by name: a bookmark that spans pages has its end
    /// here (an index entry's page range). Read, not edited.
    pub bookmark_ends: Vec<String>,
    /// A field spanning paragraphs starts at this paragraph's start (its
    /// instruction, such as `TOC \o "1-3" \h \z \u`), or ends at its end.
    pub field_start: Option<String>,
    pub field_end: bool,
    /// The field starting here is marked `w:dirty`: its result is out of date, and Word makes it again as it opens the file.
    pub field_dirty: bool,
    /// The field starting here is locked (`w:fldLock`): its result stays as it is, on opening and on an update.
    pub field_locked: bool,
    /// The style of the list item's number or bullet.
    pub list_style: FlowRunStyle,
    /// Subdocument reference (`<w:subDoc r:id="..."/>`, ECMA-376 Part 1 §17.17.1.1, DOCX-TOC-016).
    pub subdoc: Option<SubdocumentInfo>,
}

/// Subdocument reference attached to a paragraph (`<w:subDoc r:id="..."/>`, ECMA-376 Part 1 §17.17.1.1).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SubdocumentInfo {
    /// Target file path or URI of the subdocument (`Target` of the `subDocument` relationship).
    pub target: String,
    /// Display title / heading of the subdocument.
    pub title: String,
    /// Whether the subdocument is currently expanded inline in master document view.
    pub expanded: bool,
    /// Whether the subdocument is locked against editing (`locked`).
    pub locked: bool,
    /// Inline paragraphs/lines stored when created or collapsed from the master document.
    pub content_paragraphs: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CellAnchor {
    #[default]
    Top,
    Center,
    Bottom,
}

/// How a cell takes part in a vertical merge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VerticalMerge {
    #[default]
    None,
    /// The first cell of a merged column of cells.
    Start,
    /// Covered by the cell above.
    Continue,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FlowCell {
    /// Names the cell, as [`FlowParagraph::id`].
    pub id: u32,
    /// The cell's own borders (`w:tcBorders`), over the table's: top,
    /// right, bottom, left; `Some(None)` for none.
    pub own_borders: [Option<Option<FlowBorder>>; 4],
    /// Grid columns spanned.
    pub span: u32,
    pub merge: VerticalMerge,
    pub blocks: Vec<Block>,
    /// Borders: top, right, bottom, left.
    pub borders: [Option<FlowBorder>; 4],
    pub shading: Option<Rgb>,
    pub shading_fill: Option<Rgb>,
    pub shading_pattern: Option<ShadingPattern>,
    pub shading_color: Option<Rgb>,
    pub anchor: CellAnchor,
    /// Margins: top, right, bottom, left.
    pub margins: [Emu; 4],
    /// The diagonal lines: top-left to bottom-right, top-right to bottom-left.
    pub diagonals: [Option<FlowBorder>; 2],
    /// The fill its table's style gives it (under its own `shading`).
    pub style_fill: Option<Rgb>,
    /// The direction of its text (`w:textDirection`).
    pub direction: CellDirection,
    /// Whether cell text should not wrap (`w:noWrap`).
    pub no_wrap: bool,
    /// Ignore the trailing empty paragraph's glyph height when computing row height (ECMA-376 §17.4.22 `w:hideMark`, K0192 Phase H2-1).
    pub hide_mark: bool,
    /// The cell inserted or deleted as a tracked change (`w:tcPr/w:cellIns`, `w:tcPr/w:cellDel`, ECMA-376 Part 1 §17.13.5.4 and §17.13.5.5): only
    /// [`RevisionKind::Insert`] or [`RevisionKind::Delete`]. Printed with its markup, a deleted cell is a change of the markup pane (#400, Word for Mac's
    /// 「削除されたセル」 balloons); the cell itself is laid out as it is.
    pub revision: Option<Revision>,
}

/// A cell's text direction (`w:textDirection`, `ST_TextDirection`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CellDirection {
    /// Across, lines down (`lrTb`).
    #[default]
    LrTb,
    /// Down, lines right to left, all of it turned clockwise (`tbRl`;
    /// Word's cell: Japanese lies on its side too).
    TbRl,
    /// Down, lines right to left; Japanese upright, Latin turned
    /// clockwise (`tbRlV`).
    TbRlV,
    /// Up, lines left to right; all turned anticlockwise (`btLr`).
    BtLr,
    /// Across, Japanese turned anticlockwise (`lrTbV`).
    LrTbV,
    /// Down, lines left to right (`tbLrV`).
    TbLrV,
}

impl CellDirection {
    pub fn from_name(name: &str) -> Self {
        match name {
            // Word's PDFs of GitHub issue #188 (`n5-vertical.docx`, D7b-D7d): `rlV` reads as `tbRlV`, `lrV` as `tbLrV` and `tbV` as `lrTbV`.
            "tbRl" | "rl" => Self::TbRl,
            "tbRlV" | "rlV" => Self::TbRlV,
            "btLr" | "lr" => Self::BtLr,
            "lrTbV" | "tbLr" | "tbV" => Self::LrTbV,
            "tbLrV" | "lrV" => Self::TbLrV,
            _ => Self::LrTb,
        }
    }

    /// A section's direction: `tbRlV` is as `tbRl` there (the page's text is vertical either way).
    pub fn from_section_name(name: &str) -> Self {
        match Self::from_name(name) {
            Self::TbRlV => Self::TbRl,
            d => d,
        }
    }

    /// The `ST_TextDirection` name it is written as (`lrTb` is the default).
    pub fn name(self) -> &'static str {
        match self {
            Self::LrTb => "lrTb",
            Self::TbRl => "tbRl",
            Self::TbRlV => "tbRlV",
            Self::BtLr => "btLr",
            Self::LrTbV => "lrTbV",
            Self::TbLrV => "tbLrV",
        }
    }

    /// Its lines run down or up.
    pub fn vertical(self) -> bool {
        matches!(self, Self::TbRl | Self::TbRlV | Self::BtLr | Self::TbLrV)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RowHeight {
    #[default]
    Auto,
    AtLeast(Emu),
    Exact(Emu),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FlowRow {
    /// Names the row, as [`FlowParagraph::id`].
    pub id: u32,
    pub height: RowHeight,
    /// Repeated at the top of each page the table continues on.
    pub header: bool,
    /// Kept on one page.
    pub cant_split: bool,
    /// Leading skipped grid columns before the row's first cell (`w:trPr/w:gridBefore`, ECMA-376 §17.4.15; K0192 Phase G, G-D2).
    pub grid_before: u32,
    /// Trailing skipped grid columns after the row's last cell (`w:trPr/w:gridAfter`, ECMA-376 §17.4.14; K0192 Phase G, G-D2).
    pub grid_after: u32,
    pub cells: Vec<FlowCell>,
    /// Additional line segments relative to the row's table width and height.
    /// Coordinates use ten-thousandths (0..=10000). These display-only lines
    /// are not represented by ordinary DOCX cell borders.
    pub lines: Vec<FlowRowLine>,
    /// The row inserted or deleted as a tracked change (`w:trPr/w:ins`, `w:trPr/w:del`, ECMA-376 Part 1 §17.13.5.12 and §17.13.5.20; #393): only
    /// [`RevisionKind::Insert`] or [`RevisionKind::Delete`]. Where the markup shows the final text, a deleted row is not there; where it shows the
    /// original, an inserted one is not; accepting removes a deleted row, rejecting an inserted one, and a table with no row left goes with them.
    pub revision: Option<Revision>,
}

/// A line segment inside a table row, in normalized row coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlowRowLine {
    pub x1: u16,
    pub y1: u16,
    pub x2: u16,
    pub y2: u16,
    pub border: FlowBorder,
}

impl FlowRowLine {
    /// Place the segment in a row's current, potentially fitted, dimensions.
    pub fn points(&self, width: f32, height: f32) -> ((f32, f32), (f32, f32)) {
        let x = |n: u16| width * f32::from(n.min(10_000)) / 10_000.0;
        let y = |n: u16| height * f32::from(n.min(10_000)) / 10_000.0;
        ((x(self.x1), y(self.y1)), (x(self.x2), y(self.y2)))
    }
}

#[cfg(test)]
mod typeface_before_comma_tests {
    use super::typeface_before_comma;

    #[test]
    fn a_list_of_typefaces_is_its_first_name() {
        // Windows Word 16.0.20625's PDFs of `test/fixtures/k0192-0814/font-list-*.docx`.
        for (asked, set) in [
            ("Verdana, Geneva, sans-serif", "Verdana"),
            ("Verdana ,Arial", "Verdana"),
            ("  Verdana,Arial", "Verdana"),
            ("Verdana,", "Verdana"),
            ("Zzq Sans, Arial, sans-serif", "Zzq Sans"),
            ("\"Calibri\", Arial", "\"Calibri\""),
            ("Verdana;Arial", "Verdana;Arial"),
            ("Arial", "Arial"),
            (", Arial", ", Arial"),
        ] {
            assert_eq!(typeface_before_comma(asked), set, "{asked}");
        }
    }
}

#[cfg(test)]
mod flow_row_line_tests {
    use super::{BorderStyle, FlowBorder, FlowRowLine};
    use crate::Rgb;

    #[test]
    fn row_segments_follow_fitted_dimensions_and_are_bounded() {
        let line = FlowRowLine { x1: 2500, y1: 5000, x2: 15_000, y2: 10_000, border: FlowBorder { width: 6350, color: Rgb::BLACK, style: BorderStyle::Single, space: 0, art: None, auto: false, theme: None } };
        assert_eq!(line.points(200.0, 40.0), ((50.0, 20.0), (200.0, 40.0)));
        assert_eq!(line.points(80.0, 20.0), ((20.0, 10.0), (80.0, 20.0)));
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FlowTable {
    /// Names the table in the document, as [`FlowParagraph::id`].
    pub id: u32,
    /// The table's borders (its style's and `w:tblBorders`): top, right,
    /// bottom, left, inside horizontal, inside vertical.
    pub borders: [Option<Option<FlowBorder>>; 6],
    /// Widths of the grid columns.
    pub columns: Vec<Emu>,
    /// From the text area's left edge to the table's left edge (as Word
    /// 2013 and later read `w:tblInd`).
    pub indent: Emu,
    pub align: FlowAlign,
    pub rows: Vec<FlowRow>,
    /// Its style, when that formats parts of it (`w:tblStylePr`).
    pub style: Option<TableStyleRef>,
    /// The options (`w:tblLook`, テーブル デザイン) the style's parts are found by: the table's own, with a style or without (Word writes them
    /// on a table without a style too, and takes them from its ribbon there: K0151).
    pub look: TableLook,
    /// 浮動の表 (`w:tblpPr`): placed on its page, the text round it.
    pub floating: Option<TableFloat>,
    /// Laid out from its content and preferred widths (Word's 自動調整,
    /// `w:tblLayout` autofit) rather than by `columns`, when the file's
    /// grid does not say the widths (cells or table without a width, in
    /// percent, or disagreeing with the grid).
    pub autofit: Option<AutoFit>,
    /// An automatically laid out table of no set width (`w:tblLayout` autofit, `w:tblW` auto): wider than the text, its
    /// columns are cut down in proportion (to the text's width), not less than their content's least width.
    pub fit_to_page: bool,
    /// A fixed layout table (`w:tblLayout` fixed) whose width (`w:tblW`) is in percent (fiftieths of one) of the text's width: `columns` are
    /// cut or stretched to it in proportion when the text's width is known (a width in twips is already in `columns`; GitHub issue #178).
    pub fixed_percent: Option<u32>,
    /// セル間隔 (`w:tblCellSpacing`).
    pub cell_spacing: Option<Emu>,
    /// Right-to-left visual column order (`w:tblPr/w:bidiVisual`, #355 T20): column 0 is at the right and subsequent columns run leftward.
    pub bidi_visual: bool,
    /// The table's formatting changed as a tracked change (`w:tblPrChange`, `w:tblGridChange`, `w:trPrChange`, `w:tcPrChange`, #396 S4).
    pub format_revision: Option<TableRevision>,
    /// Markdown HTML `<table>` origin for verbatim `.md` roundtrip and surgical cell-edit splicing (K0188 R7; transient, not written to OOXML).
    pub html_origin: Option<std::sync::Arc<HtmlTableOrigin>>,
}

/// Original raw HTML `<table>` source and per-cell inner spans for lossless `.md` roundtrip (K0188 R7).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HtmlTableOrigin {
    /// Raw HTML `<table>...</table>` source as originally written in Markdown.
    pub raw: String,
    /// Byte spans of each non-synthetic cell's inner content inside `raw`, paired with its initial serialized text.
    pub cells: Vec<HtmlTableCellOrigin>,
}

/// One cell's inner byte range inside [`HtmlTableOrigin::raw`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HtmlTableCellOrigin {
    pub row: usize,
    pub cell: usize,
    pub inner_start: usize,
    pub inner_end: usize,
    pub initial_markdown: String,
}

/// A table's formatting changed as a tracked change (#396 S4): the table as it was before (its rows and cells, their contents left out),
/// who changed it and when. Rejecting it puts the formatting of the table, its rows and its cells back.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TableRevision {
    pub before: Box<FlowTable>,
    pub author: String,
    /// `w:date`, as written.
    pub date: String,
}

/// A preferred width (`w:tblW`, `w:tcW`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PreferredWidth {
    #[default]
    Auto,
    Fixed(Emu),
    /// Fiftieths of a percent (5000: all of it) of the table's width (a
    /// cell's) or of the text's (the table's).
    Percent(u32),
    /// `nil` (`w:type`): no width of its own, so the grid's (GitHub issue #178: Word keeps a cell of type `nil` as wide as its grid
    /// column, where `auto` is as wide as its content).
    Nil,
}

/// The preferred widths an automatically fitted table is laid out from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AutoFit {
    pub width: PreferredWidth,
    /// Each row's cells' widths, as `rows`.
    pub cells: Vec<Vec<PreferredWidth>>,
    /// The file's grid says the widths (it agrees with the cells' widths and the table's): kept as long as each column holds its content's least width (Word writes the
    /// widths it laid out into the grid, and lays the table out again when it opens it).
    pub grid_trusted: bool,
    /// The grid (`w:tblGrid`) gives every column a width: a width in percent of the table's (a cell's) is of the grid's total when the
    /// table has no width of its own (GitHub issue #178), not of the text's.
    pub grid_given: bool,
}

/// How far a table's edge is out of its first cell's text in the compatibility modes before 15, where `w:tblInd` is to that text: the cell's left margin, at least half its left border;
/// in a table with spacing between its cells (`w:tblCellSpacing`), which stands twice inside the table's edge and whose cells have their borders inside them, the spacing, the whole border
/// and the margin (Windows Word's PDFs of 2026-12-17, modes 12 and 14: spacings of 1, 3 and 6 pt, borders of none, 0.75 and 3 pt, `tblInd` 0 and 163 twips: the first cell's text at
/// the indent in all of them, the table's line that far out).
pub fn table_text_inset(margin: Emu, border: Option<FlowBorder>, cell_spacing: Option<Emu>) -> Emu {
    let border = border.map_or(0, |b| b.total());
    match cell_spacing.filter(|s| *s > 0) {
        Some(spacing) => 2 * spacing + border + margin,
        None => margin.max(border / 2),
    }
}

impl FlowTable {
    /// [`table_text_inset`] of this table.
    pub fn text_inset(&self) -> Emu {
        self.rows.first().and_then(|r| r.cells.first()).map_or(0, |c| table_text_inset(c.margins[3], c.borders[3], self.cell_spacing))
    }

    /// The table's formatting now, to keep as the formatting before a tracked change (#396 S4): the cells' contents and the rows' tracked
    /// insertions and deletions left out.
    pub fn format_snapshot(&self) -> FlowTable {
        let mut t = self.clone();
        t.format_revision = None;
        // A row inserted or deleted as a tracked change is not its formatting (accepting it changes no format, #396 S5).
        for row in &mut t.rows {
            row.revision = None;
        }
        for cell in t.rows.iter_mut().flat_map(|r| r.cells.iter_mut()) {
            cell.blocks.clear();
        }
        t
    }

    /// The formatting of `before` put back (#396 S4): the table's, and its rows' and cells' (found by id), not their contents, their
    /// merging or the rows inserted or deleted.
    pub fn restore_format(&mut self, before: &FlowTable) {
        let rows = std::mem::take(&mut self.rows);
        let id = self.id;
        // A column or a cell inserted with the changes recorded is kept when rejected (as Word does, #396 S5): so are the grid and the cells' widths it needs.
        // With the cells as they were (none inserted), the grid and the cells' spans are put back whole: Word's change of a column's
        // width can keep a grid of other columns as the one before (a 2x2 table's column made narrower: 4 columns before, each cell
        // spanning 2; Word 16.0.20625, test/editing/docx-tracked-structure/s4-word.docx).
        let shape = |t: &FlowTable| t.rows.iter().map(|r| r.cells.len()).collect::<Vec<_>>();
        let reshaped = shape(before) != rows.iter().map(|r| r.cells.len()).collect::<Vec<_>>();
        let columns = (reshaped && before.columns.len() != self.columns.len()).then(|| std::mem::take(&mut self.columns));
        let cells = reshaped.then(|| self.autofit.take());
        *self = FlowTable { id, rows, format_revision: None, html_origin: self.html_origin.clone(), ..before.clone() };
        if let Some(columns) = columns {
            self.columns = columns;
        }
        if let Some(autofit) = cells {
            self.autofit = autofit;
        }
        for row in &mut self.rows {
            let Some(was) = before.rows.iter().find(|r| r.id == row.id) else { continue };
            row.height = was.height;
            row.header = was.header;
            row.cant_split = was.cant_split;
            for cell in &mut row.cells {
                let Some(was) = was.cells.iter().find(|c| c.id == cell.id) else { continue };
                let blocks = std::mem::take(&mut cell.blocks);
                let span = if reshaped { cell.span } else { was.span };
                *cell = FlowCell { id: cell.id, span, merge: cell.merge, blocks, ..was.clone() };
            }
        }
    }

    /// The parts of the table its style formats (the heading row, the
    /// bands…) found again: each cell's fill from its style and its
    /// paragraphs' formatting (after the options or the rows changed).
    pub fn apply_style(&mut self, styles: &FlowStyles) {
        let Some(style) = self.style.clone() else { return };
        let chain = styles.chain(&style.id);
        let defines = |r: TableRegion| chain.iter().any(|s| s.conditional.iter().any(|c| c.region == r));
        let look = self.look;
        let bands = TableLook {
            first_row: look.first_row && defines(TableRegion::FirstRow),
            last_row: look.last_row && defines(TableRegion::LastRow),
            first_column: look.first_column && defines(TableRegion::FirstCol),
            last_column: look.last_column && defines(TableRegion::LastCol),
            ..look
        };
        let any = chain.iter().any(|s| !s.conditional.is_empty());
        let (rows, cols) = (self.rows.len(), self.columns.len());
        for (r, row) in self.rows.iter_mut().enumerate() {
            let mut col = 0usize;
            for cell in &mut row.cells {
                let span = cell.span.max(1) as usize;
                let regions = if any {
                    let last = (col + span).min(cols).max(1) - 1;
                    let at = if last != col && look.last_column && last + 1 == cols { last } else { col };
                    TableRegion::of_cell(r, at, rows, cols, look, bands, style.row_band as usize, style.col_band as usize)
                } else {
                    Vec::new()
                };
                col += span;
                cell.style_fill = None;
                for region in &regions {
                    for s in &chain {
                        for c in s.conditional.iter().filter(|c| c.region == *region) {
                            if c.fill.is_some() {
                                cell.style_fill = c.fill;
                            }
                        }
                    }
                }
                for block in &mut cell.blocks {
                    if let Block::Paragraph(p) = block
                        && p.table_regions != regions
                    {
                        p.table_regions = regions.clone();
                        p.resolve(styles);
                    }
                }
            }
        }
    }

    /// Each cell's borders from the table's at its edges and its own (after
    /// rows or cells were added or removed).
    pub fn resolve_borders(&mut self) {
        let b = self.borders;
        let count = self.rows.len();
        for (r, row) in self.rows.iter_mut().enumerate() {
            let cells = row.cells.len();
            for (c, cell) in row.cells.iter_mut().enumerate() {
                let outer = |i: usize| b[i].flatten();
                let mut edges = [
                    if r == 0 { outer(0) } else { b[4].flatten() },
                    if c + 1 == cells { outer(1) } else { b[5].flatten() },
                    if r + 1 == count { outer(2) } else { b[4].flatten() },
                    if c == 0 { outer(3) } else { b[5].flatten() },
                ];
                for (e, own) in edges.iter_mut().zip(cell.own_borders) {
                    if let Some(own) = own {
                        *e = own;
                    }
                }
                cell.borders = edges;
            }
        }
    }
}

/// Most blocks are paragraphs, so they are kept inline (the lint's boxing
/// would add an allocation to each).
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Paragraph(FlowParagraph),
    Table(FlowTable),
}

/// Which of a section's headers and footers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PartKind {
    Header,
    Footer,
    HeaderFirst,
    FooterFirst,
    HeaderEven,
    FooterEven,
}

impl PartKind {
    pub const ALL: [PartKind; 6] = [PartKind::Header, PartKind::Footer, PartKind::HeaderFirst, PartKind::FooterFirst, PartKind::HeaderEven, PartKind::FooterEven];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn is_footer(self) -> bool {
        matches!(self, PartKind::Footer | PartKind::FooterFirst | PartKind::FooterEven)
    }

    /// `w:headerReference/@w:type`'s value.
    pub fn reference_type(self) -> &'static str {
        match self {
            PartKind::Header | PartKind::Footer => "default",
            PartKind::HeaderFirst | PartKind::FooterFirst => "first",
            PartKind::HeaderEven | PartKind::FooterEven => "even",
        }
    }
}

/// A section's own setup (`w:sectPr` in the paragraph that ends it): its
/// page, page numbers and headers and footers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SectionSetup {
    pub page: PageSetup,
    /// The page numbers start again at `page.first_page` (`w:pgNumType/@w:start`);
    /// else they go on from the section before.
    pub restart_numbering: bool,
    pub page_number_format: Option<String>,
    /// The page numbers include the chapter number (`w:pgNumType/@w:chapStyle`, the level of the
    /// heading style) and the separator (`@w:chapSep`: hyphen, period, colon, emDash, enDash).
    pub page_chapter: Option<(u32, String)>,
    pub title_page: bool,
    /// The headers and footers, by [`PartKind::index`]; `None`: the
    /// previous section's (前と同じ).
    pub parts: [Option<Vec<Block>>; 6],
    /// The page setup changed as a tracked change (`w:sectPrChange`, #396 S6).
    pub page_revision: Option<PageRevision>,
}

/// A section's page setup changed as a tracked change (`w:sectPrChange`, #396 S6): the page setup before, who changed it and when.
/// Rejecting it puts the page setup back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageRevision {
    pub before: PageSetup,
    pub author: String,
    /// `w:date`, as written.
    pub date: String,
}

/// The line above the footnotes (or the endnotes): `w:footnote w:type="separator"`'s content.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NoteSeparator {
    /// The short line (`w:separator`).
    #[default]
    Standard,
    /// A line across the text (`w:continuationSeparator`).
    Full,
    /// None (an empty paragraph).
    Hidden,
}

impl NoteSeparator {
    /// What is in the separator's paragraph.
    pub fn runs(self) -> Vec<FlowRun> {
        match self {
            NoteSeparator::Standard => vec![FlowRun { kind: FlowRunKind::NoteSeparatorLine { full: false }, ..FlowRun::default() }],
            NoteSeparator::Full => vec![FlowRun { kind: FlowRunKind::NoteSeparatorLine { full: true }, ..FlowRun::default() }],
            NoteSeparator::Hidden => Vec::new(),
        }
    }
}

/// The paragraphs of the file's note separators: `first` above the notes on the page of their marks (`w:type="separator"`), `continuation` above the ones that go on from the page
/// before (`continuationSeparator`). `None` where the settings do not name the separator (`w:footnotePr/w:footnote`, ECMA-376 Part 1 §17.11.9): Word takes its own line then,
/// whatever the notes' part has (Word 365's PDFs of K0192 Phase H7, `fn01b` and `fn01c`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NoteSeparatorBlocks {
    pub first: Option<Vec<Block>>,
    pub continuation: Option<Vec<Block>>,
}

/// 文書の既定テーマフォント言語（ECMA-376 Part 1 §17.15.1.88 `w:themeFontLang`、DOCX-JA-019）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThemeFontLang {
    /// Latin / 欧文テキスト言語 (`w:val`, 例: `en-US`).
    pub val: Option<String>,
    /// East Asian / 東アジア・和文テキスト言語 (`w:eastAsia`, 例: `ja-JP`).
    pub east_asia: Option<String>,
    /// Complex Script / Bidi テキスト言語 (`w:bidi`, 例: `ar-SA`).
    pub bidi: Option<String>,
}

/// How an Ichitaro document (`FlowDocument::exact_line_baseline_em.is_some()`) sizes exact lines
/// when text is larger than the paragraph mark or grid (`DocumentViewStyles` `0x1012` / `0x1013`, K0290).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ExactLineGrowMode {
    /// Continuous growth: `growth = (size - mark).max(0.0)` (`0x1012` absent/off or `0x1013` absent/off/0xffff).
    #[default]
    Continuous,
    /// Grid-multiple line taking (`0x1012 = [mask, 0, 1 | 2]` with active `0x1013`):
    /// `n = ceil(1.3 * size / feed).max(1)`, `growth = (n - 1) * feed`, baseline `top + em * (mark + growth)`.
    GridMultiple,
    /// Size-proportional 1.3x line feed (`0x1012 = [mask, 0, 0]` with active `0x1013`):
    /// non-fixed lines use `1.3 * size * ratio`, baseline `top + em * (1.3 * size)`.
    Proportional130,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FlowDocument {
    /// The file's name, for `FILENAME` fields; `None` shows the text saved
    /// with them.
    pub file_name: Option<String>,
    /// The file's size in bytes, for `FILESIZE` fields.
    pub file_size: Option<u64>,
    pub page: PageSetup,
    /// The last section's page setup changed as a tracked change (`w:body/w:sectPr/w:sectPrChange`, #396 S6).
    pub page_revision: Option<PageRevision>,
    pub header: Vec<Block>,
    pub footer: Vec<Block>,
    pub body: Vec<Block>,
    /// The first page's header and footer (with `title_page`), and the even
    /// pages' (with `even_and_odd`). Not edited yet.
    pub header_first: Vec<Block>,
    pub footer_first: Vec<Block>,
    pub header_even: Vec<Block>,
    pub footer_even: Vec<Block>,
    /// The first page has its own header and footer (`w:titlePg`).
    pub title_page: bool,
    /// Even pages have their own (`w:evenAndOddHeaders` in the settings).
    pub even_and_odd: bool,
    /// The default tab stop's spacing (`w:defaultTabStop` in the settings), in EMU; `None` when the file
    /// says none.
    pub default_tab_stop: Option<Emu>,
    /// How page numbers are written (`w:pgNumType/@w:fmt`, a list format).
    pub page_number_format: Option<String>,
    /// The last section's chapter number in its page numbers (see [`SectionSetup::page_chapter`]).
    pub page_chapter: Option<(u32, String)>,
    /// The last section's page numbers start again (else they go on from
    /// the section before; the first section starts at `page.first_page`).
    pub restart_numbering: bool,
    /// The last section's headers and footers that are the previous
    /// section's (前と同じ: no reference of their own), by [`PartKind::index`].
    pub linked: [bool; 6],
    /// The footnotes and endnotes (`footnotes.xml`, `endnotes.xml`; their
    /// separators aside).
    pub footnotes: Vec<Note>,
    pub endnotes: Vec<Note>,
    /// The comments and their replies (`comments.xml`).
    pub comments: Vec<Comment>,
    /// Changes are tracked (`w:trackRevisions` in the settings).
    pub track_changes: bool,
    /// The styles, for resolving formatting after an edit.
    pub styles: std::sync::Arc<FlowStyles>,
    /// The largest id given when the document was read: new paragraphs and
    /// tables get larger ones, so none is taken for an element of the file.
    pub id_floor: u32,
    /// 透かし: the text Word draws behind every page (a WordArt shape in
    /// the headers).
    pub watermark: Option<Watermark>,
    /// 原稿用紙設定 (K0063): the squares, underlines or frame Word draws as a shape in the header of every page.
    pub genko: Option<GenkoPaper>,
    /// The sections' own watermarks when they differ (a file's), by the
    /// section's paragraph id (0: the last section's); empty: `watermark`
    /// on every page.
    pub section_watermarks: Vec<(u32, Option<Watermark>)>,
    /// ページの色 (`w:background`, shown with `displayBackgroundShape`):
    /// drawn on the screen only, not in a PDF or on paper (as Word for Mac).
    pub page_color: Option<Rgb>,
    /// Whether `document.xml` has a `w:background` that `page_color` leaves out (no `displayBackgroundShape` in the settings): Word for Mac lays a
    /// page with a page colour out as one with it shown (`flow_layout`'s `mac_page_colour_parts`); `page_color` is what is shown. `SetPageColor` clears it.
    pub page_background_hidden: bool,
    /// ドキュメント全体の段落の間隔のプリセット（Word's デザイン > 段落の間隔: NoSpace, Compact, Tight, Open, Relaxed, Double）.
    pub paragraph_spacing_preset: Option<ParagraphSpacingPreset>,
    /// ドキュメント全体のスタイル セットのプリセット（Word's デザイン > ドキュメントの書式設定 > スタイル セット）.
    pub style_set_preset: Option<StyleSetPreset>,
    /// フィールドコードの表示（Word の「フィールドコードの表示/非表示」Alt+F9 / ⌥F9）。
    pub show_field_codes: bool,
    /// コンテンツ コントロールのデザイン モード（Word の「デザイン モード」開発 > デザイン モード）。
    pub form_design_mode: bool,
    /// 文書のプロパティ（`docProps/core.xml`, `docProps/app.xml`: タイトル、作成者、作成日時等）。
    pub properties: DocProperties,
    /// The content controls bound to the properties or to custom XML (K0434).
    pub bound: crate::bound_controls::BoundControls,
    /// 最終版としてマーク（Word の「最終版にする」: `docProps/custom.xml` の `_MarkAsFinal`）。
    pub mark_as_final: bool,
    /// 禁則文字の設定（`word/settings.xml` の `w:noLineBreaksBefore`・`w:noLineBreaksAfter`、日本語）: 行頭に置かない文字・行末に置かない文字。
    /// `None` は標準の文字。
    pub no_line_start: Option<String>,
    pub no_line_end: Option<String>,
    /// 禁則処理の方式（Word の「禁則処理の方式」標準/厳密: `word/settings.xml` の `w:strictFirstAndLastChars`, ECMA-376 Part 1 §17.15.1.84, DOCX-JA-010）。
    /// `true`: 厳密（Strict: 小書き仮名や長音記号等を行頭禁則とする、Word 日本語版の標準）、`false`: 標準（Normal）。
    pub strict_first_and_last_chars: bool,
    /// 約物を詰める (`w:characterSpacingControl` compressPunctuation): a line that is a little too long fits by squeezing its
    /// stops and brackets to half an em.
    pub compress_punctuation: bool,
    /// Also the kana (`w:characterSpacingControl` compressPunctuationAndJapaneseKana, which squeezes punctuation too, `compress_punctuation` is on with it): a line that is a
    /// little too long fits by giving up a sixteenth of an em after each kana.
    pub compress_kana: bool,
    /// Where the baseline of a line of exact spacing is: this many thousandths of the line's largest text size below the line's top. `None` (every Word
    /// document): Word's 0.8 of the line. Set by a reader of another word processor's files whose lines are placed so (Ichitaro's, `ibis-jtd`).
    pub exact_line_baseline_em: Option<u32>,
    /// How an Ichitaro document (`exact_line_baseline_em.is_some()`) sizes exact lines (`0x1012`/`0x1013`, K0290).
    /// Ignored for Word documents (`exact_line_baseline_em == None`).
    pub exact_line_grow_mode: ExactLineGrowMode,
    /// The file's font table (`word/fontTable.xml`, ECMA-376 Part 1 §17.8.3) by typeface name: Word draws a typeface that is not
    /// installed with its `w:altName`s if one is, else with Cambria if the table says `w:family` `roman` or does not list it, and with
    /// Calibri if it lists it otherwise.
    pub font_table: std::collections::BTreeMap<String, FontTableEntry>,
    /// 半角と全角の幅を調整する (`w:balanceSingleByteDoubleByteWidth` compat): a half-width space is half an em, whatever the
    /// font.
    pub balance_single_double_byte_width: bool,
    /// WordPerfect 6.x の両端揃えをエミュレートする (`w:wpJustification` compat, ECMA-376 Part 4 §2.15.3.65, [MS-OE376]):
    /// in compatibility mode < 15, justified lines pull an overflowing word using the effective width `col_width * 281 / 7200`
    /// and compress all character advances uniformly instead of compressing only inter-word spaces.
    pub wp_justification: bool,
    /// 下線付きの行末の空白を数える (`w:ulTrailSpace` compat): the spaces of a line's end that are underlined are not left to hang past the margin, they take
    /// room as the other characters do (a line of underlined blanks that does not fit goes on the next line, as Word draws it).
    pub ul_trail_space: bool,
    /// 表内の行の高さを文書グリッドに合わせる (`w:adjustLineHeightInTable` compat): the lines in a table's cells are on the line
    /// grid too.
    pub adjust_line_height_in_table: bool,
    /// HTML の段落の自動間隔を使わない (`w:doNotUseHTMLParagraphAutoSpacing` compat): adjacent paragraphs' space after and space
    /// before are summed rather than collapsed to the larger one.
    pub do_not_use_html_paragraph_auto_spacing: bool,
    /// 改ページの後の段落記号を常に次のページへ (`w:splitPgBreakAndParaMark` compat): a paragraph that ends with a page break
    /// has its mark on the next page, an empty line there; without it the mark stays with the break.
    pub split_pg_break_and_para_mark: bool,
    /// ぶら下げインデントの暗黙タブストップを作らない (`w:noTabHangInd` compat, ECMA-376 Part 4 §2.15.3.34, K0192 Phase H3).
    pub no_tab_hang_ind: bool,
    /// 小数点揃えタブ (`TabAlign::Decimal`) の基準記号 (`w:decimalSymbol/@w:val`, ECMA-376 Part 1 §17.15.1.23; 省略時は `'.'`, K0192 Phase H3).
    pub decimal_symbol: Option<char>,
    /// Word's compatibility mode (`w:compatSetting` compatibilityMode: 11 for Word 2003-era files, 15 for 2013 and later). A .docx that names none is read as
    /// [`UNNAMED_COMPAT_MODE`]; `None` is a document of another format. Layout reads it only through [`FlowDocument::compat_mode`] (K0192 H8 D3, the rule
    /// test `compat_mode_is_read_in_one_place`); the save keeps the file's own value.
    pub compat_mode: Option<u32>,
    /// フォーム フィールドの網かけを画面に出さない (`w:doNotShadeFormData`, ECMA-376 Part 1 §17.15.1.38). Read only to draw; the save keeps the element.
    pub do_not_shade_form_data: bool,
    /// 印刷レイアウトでページ間の上下余白・ヘッダー・フッターを隠した状態で開く (`w:doNotDisplayPageBoundaries`, ECMA-376 Part 1 §17.15.1.39, #468). Read only to initialize the view; the save keeps the file's own element unchanged.
    pub do_not_display_page_boundaries: bool,
    /// 文書の既定テーマフォント言語・既定言語（Word の「校正言語の設定 > 既定に設定」: `word/settings.xml` の `w:themeFontLang`, ECMA-376 Part 1 §17.15.1.88, DOCX-JA-019）。
    pub theme_font_lang: Option<ThemeFontLang>,
    /// The theme's typefaces (`word/theme/theme1.xml`, resolved as the reader resolves `w:asciiTheme` and the like), for the style's font lists (K0086).
    pub theme_fonts: Option<crate::text::ThemeFonts>,
    /// 読み取り専用を推奨（Word の「読み取り専用を推奨する」: `word/settings.xml` の `w:readOnlyRecommended`）。
    pub read_only_recommended: bool,
    /// 印刷前・文書オープン時にフィールドを更新（Word の「印刷前にフィールドを更新する」: `word/settings.xml` の `w:updateFields`）。
    pub update_fields: bool,
    /// The lines above the footnotes and the endnotes.
    pub note_separators: [NoteSeparator; 2],
    /// Their paragraphs in the file (the footnotes' and the endnotes').
    pub note_separator_blocks: [NoteSeparatorBlocks; 2],
    /// The footnotes ([0]) and the endnotes ([1]), by id, whose last paragraph is the empty one a reader of an .odt adds to every note (Word's does,
    /// and so does `ibis_odf`'s import, as Word lays the notes out with it, #249): the .odt writer leaves out that paragraph and no other, so that an .odt
    /// opened and saved again has the paragraphs it had. Empty for a document not read from an .odt: an empty last paragraph of a note of a .docx, or one
    /// typed, is the note's own and is written.
    pub odt_reader_note_paragraphs: [Vec<u32>; 2],
    /// 差し込み印刷の文書の種類（`word/settings.xml` の `w:mailMerge/w:mainDocumentType`: `formLetters`・`email`・`fax`・`envelopes`・`mailingLabels`・`catalog`。無ければ通常の文書）。
    pub mail_merge_type: Option<String>,
    /// 差し込み印刷のフィールドと列の対応（`word/settings.xml` の `w:mailMerge/w:odso/w:fieldMapData`、ECMA-376 Part 1 §17.14.15、DOCX-MERGE-009）。
    pub mail_merge_field_map: Vec<FieldMapData>,
    /// 変更履歴の記録をロック（Word の「変更履歴の記録をロック」: `word/settings.xml` の `w:documentProtection w:edit="trackedChanges"`）。
    pub lock_tracking: bool,
    /// 文書変数（Word の `w:settings/w:docVars/w:docVar`）。
    pub doc_variables: std::collections::BTreeMap<String, String>,
    /// 添付テンプレート（Word の `word/settings.xml` の `w:attachedTemplate`）。
    pub attached_template: Option<String>,
    /// 文書のスタイルを自動更新する（Word の `word/settings.xml` の `w:linkStyles`, DOCX-STYLE-017, DOCX-FILE-009）。
    pub link_styles: bool,
    /// 表示モード（Word の `word/settings.xml` の `w:view`: print, reading, web, normal 等、DOCX-VIEW-005）。
    pub view_mode: DocumentViewMode,
    /// Whether `view_mode` was explicitly set by the user or read from `w:view` in a `.docx` file (K0261 D2 / R13).
    /// Pageless imports (`.md`/`.eml`/`.html`/`.txt`) open with `view_mode = Web, view_mode_explicit = false` so saving
    /// them to `.docx` without an explicit view switch keeps Word's default `Print` view.
    pub view_mode_explicit: bool,
    /// 文書の編集制限・保護モード (`word/settings.xml` の `w:documentProtection/@w:edit`、ECMA-376 Part 1 §17.15.1.29、DOCX-SEC-002, DOCX-SEC-004, DOCX-SEC-005)。
    pub protection: DocumentProtection,
    /// 書式変更の制限 (`word/settings.xml` の `w:documentProtection/@w:formatting`、ECMA-376 Part 1 §17.15.1.29、DOCX-SEC-003)。
    pub formatting_protection: bool,
    /// 閲覧・レビュー・編集モード（Word の 編集/レビュー/閲覧 ドロップダウンモード切替、DOCX-VIEW-021）。
    pub interaction_mode: DocumentInteractionMode,
    /// ファイル内の画像を圧縮しない (Word の「ファイル内の画像を圧縮しない」: `word/settings.xml` の `w:doNotAutoCompressPictures`, DOCX-OPTIONS-011)。
    pub do_not_compress_images: bool,
    /// 既定の解像度 (Word の「既定の解像度」: `word/settings.xml` の `w14:defaultImageDpi`, DOCX-OPTIONS-011)。
    pub default_image_dpi: Option<u32>,
    /// 画像のトリミング部分を破棄する (Word の「画像のトリミング部分を破棄する」: `word/settings.xml` の `w14:discardImageEditingData`, DOCX-OPTIONS-011)。
    pub discard_image_editing_data: bool,
    /// 自動回復用データの保存間隔（分、ECMA-376 Part 1 §17.15.1.72 `w:saveFrequency`、DOCX-OPTIONS-012）。
    pub save_frequency: Option<u32>,
    /// ファイルにフォントを埋め込む (Word の「ファイルにフォントを埋め込む」: `word/settings.xml` の `w:embedTrueTypeFonts`, ECMA-376 Part 1 §17.15.1.35, DOCX-OPTIONS-013)。
    pub embed_true_type_fonts: bool,
    /// 標準のシステム フォントを埋め込む (`word/settings.xml` の `w:embedSystemFonts`, ECMA-376 Part 1 §17.15.1.34, DOCX-OPTIONS-013)。
    pub embed_system_fonts: bool,
    /// 文書で使用されている文字だけを埋め込む (`word/settings.xml` の `w:saveSubsetFonts`, ECMA-376 Part 1 §17.15.1.75, DOCX-OPTIONS-013)。
    pub save_subset_fonts: bool,
    /// 互換性モード (Word の「この文書を開くときに使用する互換性モード」: `word/settings.xml` の `<w:compatSetting w:name="compatibilityMode" w:val="..."/>`, DOCX-OPTIONS-013)。
    pub compatibility_mode: Option<u32>,
    /// 互換性オプション: 東アジアのレイアウトを使用 (`word/settings.xml` の `w:compat/w:useFELayout`, DOCX-OPTIONS-013)。
    pub use_fe_layout: bool,
    /// 互換性オプション: Shift+Return で終わる行の文字間隔を広げない (`word/settings.xml` の `w:compat/w:doNotExpandShiftReturn`, DOCX-OPTIONS-013)。
    pub do_not_expand_shift_return: bool,
    /// 図形のグループ階層 (`wpg:wgp`, DOCX-FLOAT-016)。
    pub shape_groups: Vec<crate::ShapeGroup>,
    /// `<wp:inline><wpg:wgp>` インライングループ図形の全体サイズ (`wp:extent` cx, cy)、先頭リーフ図形 ID で参照 (K0192 Phase H5, H5-1)。
    pub inline_group_extents: std::collections::BTreeMap<crate::ShapeId, crate::EmuSize>,
    /// The box a floating group (`<wp:anchor><wpg:wgp>`) takes for the text that goes round it, by each of its shapes: the anchor's extent (`wp:extent`), from the shape's own
    /// offset (moved with the group). Word wraps text round the group's extent, not its shapes (K0192: a group of 80.95 pt whose picture ends 19 pt above its foot sends the
    /// header's line under the foot in Windows Word's PDF of #400's `3936a8fe56`).
    pub floating_group_wrap: std::collections::BTreeMap<crate::ShapeId, crate::EmuRect>,
    /// The colour of the text typed into a shape the file has with no text (K0409): the one its style gives its text (`wps:style/a:fontRef`); `None`, Word's automatic colour (black or white by
    /// what is under it), where it has no such style (an old VML shape). A shape made here is not in it: its text is white ([`crate::TextBody::in_a_shape`]).
    pub empty_shape_text: std::collections::BTreeMap<crate::ShapeId, Option<crate::Rgb>>,
}

impl FlowDocument {
    /// The `w:view` mode to persist when saving this document to `.docx` / `.odt` (K0261 D2 / R13):
    /// a default Web Layout opened from a pageless format (`view_mode == Web && !view_mode_explicit`) saves as `Print`,
    /// whereas an explicit user switch or a `.docx` loaded with `w:view="web"` preserves `Web`.
    pub fn effective_saved_view_mode(&self) -> DocumentViewMode {
        if self.view_mode == DocumentViewMode::Web && !self.view_mode_explicit {
            DocumentViewMode::Print
        } else {
            self.view_mode
        }
    }
}

/// A custom document property value (`docProps/custom.xml`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CustomPropertyValue {
    Text(String),
    Number(String),
    Bool(bool),
    DateTime(String),
}

/// A custom document property (`docProps/custom.xml`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomProperty {
    pub name: String,
    pub value: CustomPropertyValue,
}

/// Core, extended and custom document properties (`docProps/core.xml`, `docProps/app.xml`, `docProps/custom.xml`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DocProperties {
    pub title: Option<String>,
    pub subject: Option<String>,
    pub creator: Option<String>,
    pub keywords: Option<String>,
    pub description: Option<String>,
    pub language: Option<String>,
    pub last_modified_by: Option<String>,
    pub revision: Option<String>,
    pub category: Option<String>,
    pub content_status: Option<String>,
    pub created: Option<String>,
    pub modified: Option<String>,
    pub last_printed: Option<String>,
    pub company: Option<String>,
    pub manager: Option<String>,
    pub custom: Vec<CustomProperty>,
}

/// The style of a 原稿用紙 (Word's 原稿用紙設定 > スタイル; the last number of the shape's name `Genko:A4:20:20:L:<n>::`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GenkoStyle {
    /// マス目付き原稿用紙 (0).
    Grid,
    /// 下線付き原稿用紙 (1).
    Underline,
    /// 外枠付き原稿用紙 (2).
    Frame,
}

impl GenkoStyle {
    pub const ALL: [GenkoStyle; 3] = [GenkoStyle::Grid, GenkoStyle::Underline, GenkoStyle::Frame];

    /// The number Word writes in the shape's name.
    pub fn code(self) -> u8 {
        match self {
            GenkoStyle::Grid => 0,
            GenkoStyle::Underline => 1,
            GenkoStyle::Frame => 2,
        }
    }

    pub fn from_code(code: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.code() == code)
    }
}

/// One line drawing of a 原稿用紙, in EMU from the corner of the text area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GenkoPart {
    /// A rectangle of the 原稿用紙; `thick`: the outer frame's 1 pt line (else 0.5 pt);
    /// `fill_gap`: true for the `m + 1` inter-line gap strips that mask the underlying
    /// character-column dividers so each gap strip renders as one continuous band (#326).
    Rect { x: i64, y: i64, w: i64, h: i64, thick: bool, fill_gap: bool },
    /// A straight line from (x, y) by (w, h).
    Line { x: i64, y: i64, w: i64, h: i64 },
}

/// 原稿用紙設定 (Word's レイアウト > 原稿用紙設定): the style, the counts and the line colour. Word draws the paper as one drawing in
/// the header (named `Genko:<paper>:<chars>:<lines>:<L|P>:<style>::`); the text area, the margins and the document grid are the page's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GenkoPaper {
    pub style: GenkoStyle,
    /// 文字数: the characters in a line.
    pub chars: u32,
    /// 行数: the lines on a page.
    pub lines: u32,
    /// 罫線の色 (Word's default is 009300).
    pub color: Rgb,
    /// The paper's name in the drawing's name (`A4`).
    pub paper: String,
}

impl GenkoPaper {
    /// Word's default line colour.
    pub const DEFAULT_COLOR: Rgb = Rgb(0x009300);

    /// The drawing's name Word gives (`Genko:A4:20:20:L:0::`); `vertical`: 縦書き (`L`), else across (`P`).
    pub fn name(&self, vertical: bool) -> String {
        format!("Genko:{}:{}:{}:{}:{}::", self.paper, self.chars, self.lines, if vertical { 'L' } else { 'P' }, self.style.code())
    }

    /// The paper of a drawing's name; the colour is the caller's.
    pub fn from_name(name: &str, color: Rgb) -> Option<Self> {
        let mut parts = name.strip_prefix("Genko:")?.split(':');
        let paper = parts.next()?.to_string();
        let chars = parts.next()?.parse().ok().filter(|n| *n >= 1)?;
        let lines = parts.next()?.parse().ok().filter(|n| *n >= 1)?;
        let _direction = parts.next()?;
        let style = GenkoStyle::from_code(parts.next()?.parse().ok()?)?;
        Some(Self { style, chars, lines, color, paper })
    }

    /// The drawing's lines on a text area of `width` × `height` EMU. The characters' squares run along the text (`vertical`: down the
    /// page), the lines across it; between two lines is the gap the line pitch leaves beyond a character's square (Word draws it as
    /// a strip of rectangles centred on each line's boundary), so the boxes left on the page are the squares of the characters.
    pub fn parts(&self, width: i64, height: i64, vertical: bool) -> Vec<GenkoPart> {
        let (along, across) = if vertical { (height, width) } else { (width, height) };
        let (n, m) = (self.chars.max(1) as i64, self.lines.max(1) as i64);
        let char_pitch = along as f64 / n as f64;
        let line_pitch = across as f64 / m as f64;
        // A position `a` across the lines and `b` along them, with their lengths, as x, y, w, h.
        let place = |a: i64, b: i64, la: i64, lb: i64| if vertical { (a, b, la, lb) } else { (b, a, lb, la) };
        let mut out = Vec::new();
        let frame = GenkoPart::Rect { x: 0, y: 0, w: width, h: height, thick: true, fill_gap: false };
        match self.style {
            GenkoStyle::Grid => {
                for k in 0..n {
                    let (from, to) = ((k as f64 * char_pitch).round() as i64, ((k + 1) as f64 * char_pitch).round() as i64);
                    let (x, y, w, h) = place(0, from, across, to - from);
                    out.push(GenkoPart::Rect { x, y, w, h, thick: false, fill_gap: false });
                }
                let gap = (line_pitch - char_pitch).max(0.0);
                if gap > 0.0 {
                    for k in 0..=m {
                        let centre = k as f64 * line_pitch;
                        let from = (centre - gap / 2.0).max(0.0).round() as i64;
                        let to = (centre + gap / 2.0).min(across as f64).round() as i64;
                        if to > from {
                            let (x, y, w, h) = place(from, 0, to - from, along);
                            out.push(GenkoPart::Rect { x, y, w, h, thick: false, fill_gap: true });
                        }
                    }
                }
                out.push(frame);
            }
            GenkoStyle::Underline => {
                // A line under each line of text (for 縦書き at the left of each column, as the lines run from the right).
                for k in 1..=m {
                    let at = (k as f64 * line_pitch).round() as i64;
                    let a = if vertical { across - at } else { at };
                    let (x, y, w, h) = place(a, 0, 0, along);
                    out.push(GenkoPart::Line { x, y, w, h });
                }
                out.push(frame);
            }
            GenkoStyle::Frame => out.push(frame),
        }
        out
    }
}

/// A text watermark (Word's デザイン > 透かし > ユーザー設定の透かし >
/// テキスト): the size is Word's 自動, the shape fitted to the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Watermark {
    pub text: String,
    pub font: String,
    pub color: Rgb,
    /// 半透明にする (`v:fill opacity=".5"`).
    pub semitransparent: bool,
    /// The turn, clockwise in degrees (`rotation` of the shape's style):
    /// Word's レイアウト 対角線上 is 315, 水平 0.
    pub rotation: i32,
    /// The shape's width and height (hundredths of a point) a file gives;
    /// `None`: Word's 自動 ([`Watermark::size_in`]).
    pub size: Option<(u32, u32)>,
}

impl Watermark {
    /// Turned (Word's 対角線上, or another turn a file gives).
    pub fn diagonal(&self) -> bool {
        self.rotation.rem_euclid(360) != 0
    }

    /// The shape's size (points) on a page whose margins leave `area_w` ×
    /// `area_h`, as Word's 自動 makes it: the text's box at the text's
    /// proportions (a wide character one em, a narrow one about 0.6),
    /// turned (if diagonal) within the area.
    pub fn size_in(&self, area_w: f32, area_h: f32) -> (f32, f32) {
        if let Some((w, h)) = self.size {
            return (w as f32 / 100.0, h as f32 / 100.0);
        }
        let ems: f32 = self.text.chars().map(|c| if (c as u32) >= 0x2E80 { 1.0 } else if c.is_ascii_uppercase() { 0.72 } else { 0.58 }).sum::<f32>().max(1.0);
        if self.diagonal() {
            // (w + h) / √2 across the shorter side.
            let side = area_w.min(area_h) * 0.92;
            let w = side * std::f32::consts::SQRT_2 / (1.0 + 1.0 / ems);
            (w, w / ems)
        } else {
            let w = area_w * 0.92;
            let h = (w / ems).min(area_h * 0.5);
            (h * ems, h)
        }
    }
}

/// A theme colour reference for flow runs (`w:color`'s `w:themeColor`, `w:themeTint`, `w:themeShade`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FlowThemeColor {
    /// The theme colour name (`dark1`, `light1`, `accent1`–`accent6`, `text1`, `background1`, etc.).
    pub name: String,
    /// Tint modifier in two-digit hex (e.g. "80", "CC").
    pub tint: Option<String>,
    /// Shade modifier in two-digit hex (e.g. "BF", "7F").
    pub shade: Option<String>,
}

impl FlowThemeColor {
    pub fn new(name: impl Into<String>, tint: Option<impl Into<String>>, shade: Option<impl Into<String>>) -> Self {
        Self {
            name: name.into(),
            tint: tint.map(Into::into),
            shade: shade.map(Into::into),
        }
    }

    /// This reference as DrawingML's (a text box's text keeps its colour as a [`crate::ThemeRef`], GitHub issue #389): the slot, and `w:themeTint` t as `lumMod` t, `lumOff` 1 - t and
    /// `w:themeShade` s as `lumMod` s (the same lightness arithmetic as [`Self::resolve`]). `None` for a name that is no slot.
    pub fn theme_ref(&self) -> Option<crate::ThemeRef> {
        let key = match self.name.as_str() {
            "text1" | "dark1" => "dk1",
            "background1" | "light1" => "lt1",
            "text2" | "dark2" => "dk2",
            "background2" | "light2" => "lt2",
            "hyperlink" => "hlink",
            "followedHyperlink" => "folHlink",
            other => other,
        };
        let slot = crate::ThemeSlot::from_name(key)?;
        let per = |v: &Option<String>| v.as_deref().and_then(|s| u8::from_str_radix(s, 16).ok()).map(|b| (i32::from(b) * 100_000 + 127) / 255);
        let mut mods = Vec::new();
        if let Some(t) = per(&self.tint) {
            mods.push(crate::ThemeMod::new("lumMod", t)?);
            mods.push(crate::ThemeMod::new("lumOff", 100_000 - t)?);
        }
        if let Some(s) = per(&self.shade) {
            mods.push(crate::ThemeMod::new("lumMod", s)?);
        }
        crate::ThemeRef::new(slot, slot, &mods)
    }

    /// Resolve this theme colour (`accent1`, `text1`, `dk1`, etc.) with its optional hex `tint` and `shade`
    /// against `colors` (falling back to the default Office theme colours when absent).
    pub fn resolve(&self, colors: &[(String, Rgb)]) -> Option<Rgb> {
        let key = match self.name.as_str() {
            "text1" | "dark1" => "dk1",
            "background1" | "light1" => "lt1",
            "text2" | "dark2" => "dk2",
            "background2" | "light2" => "lt2",
            "hyperlink" => "hlink",
            "followedHyperlink" => "folHlink",
            other => other,
        };
        let base = colors
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key) || k.eq_ignore_ascii_case(&self.name))
            .map(|(_, c)| *c)
            .or_else(|| match key {
                "dk1" => Some(Rgb(0x000000)),
                "lt1" => Some(Rgb(0xffffff)),
                "dk2" => Some(Rgb(0x44546a)),
                "lt2" => Some(Rgb(0xe7e6e6)),
                "accent1" => Some(Rgb(0x4472c4)),
                "accent2" => Some(Rgb(0xed7d31)),
                "accent3" => Some(Rgb(0xa5a5a5)),
                "accent4" => Some(Rgb(0xffc000)),
                "accent5" => Some(Rgb(0x5b9bd5)),
                "accent6" => Some(Rgb(0x70ad47)),
                "hlink" => Some(Rgb(0x0563c1)),
                "folHlink" => Some(Rgb(0x954f72)),
                _ => None,
            })?;
        let byte = |v: Option<&str>| v.and_then(|s| u8::from_str_radix(s, 16).ok()).map(|b| f64::from(b) / 255.0);
        let (tint, shade) = (byte(self.tint.as_deref()), byte(self.shade.as_deref()));
        if tint.is_none() && shade.is_none() {
            return Some(base);
        }
        // Word works on the colour's lightness (HSL), not on its channels (Microsoft Word 16.0.20625, all 60 squares of the colour table of a new document, `tasks/doc/requests/2026-11-30-290-theme-truth-result.md`:
        // text 2, 0E2841, 90% lighter: DCEAF7, where the channels' own tint gives E7EAEC): `w:themeTint` t is `L * t + (1 - t)`, `w:themeShade` s is `L * s`; the channels are cut, not rounded
        // (E8E8E8 with BF: ADADAD). Word's own integer steps of hue and saturation leave a channel one off in some squares.
        let (h, mut l, sat) = rgb_to_hls(base);
        if let Some(t) = tint {
            l = l * t + (1.0 - t);
        }
        if let Some(s) = shade {
            l *= s;
        }
        Some(hls_to_rgb(h, l.clamp(0.0, 1.0), sat))
    }
}

fn rgb_to_hls(rgb: Rgb) -> (f64, f64, f64) {
    let (r, g, b) = (f64::from((rgb.0 >> 16) & 0xff) / 255.0, f64::from((rgb.0 >> 8) & 0xff) / 255.0, f64::from(rgb.0 & 0xff) / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    if max == min {
        return (0.0, l, 0.0);
    }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if max == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    } / 6.0;
    (h, l, s)
}

fn hls_to_rgb(h: f64, l: f64, s: f64) -> Rgb {
    let channel = |t: f64, p: f64, q: f64| {
        let t = t.rem_euclid(1.0);
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    let (r, g, b) = if s == 0.0 {
        (l, l, l)
    } else {
        let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
        let p = 2.0 * l - q;
        (channel(h + 1.0 / 3.0, p, q), channel(h, p, q), channel(h - 1.0 / 3.0, p, q))
    };
    // Cut to the channel (a whole 8-bit step is never reached by arithmetic noise: the 1e-9).
    let byte = |v: f64| (v * 255.0 + 1e-9).floor().clamp(0.0, 255.0) as u32;
    Rgb((byte(r) << 16) | (byte(g) << 8) | byte(b))
}

/// Run properties, each unset (`None`) until some level sets it: the direct
/// formatting of a run, or what a style sets.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunFormat {
    /// Latin typeface (`w:rFonts/@w:ascii`, theme fonts resolved).
    pub font: Option<String>,
    /// East Asian typeface (`w:rFonts/@w:eastAsia`).
    pub east_asian_font: Option<String>,
    /// The typeface of the characters Word takes as Latin that are not ASCII (`w:rFonts/@w:hAnsi`; read, not written: the file's `hAnsi` is the Latin typeface
    /// when this is not set). A list's bullet in the geometric shapes is drawn in it (Word's PDF of a document with `ascii` ＭＳ 明朝 and `hAnsi`
    /// Courier New in its Normal style: ■ □ in Courier New, GitHub issue #142).
    pub h_ansi_font: Option<String>,
    /// Complex Script typeface (`w:rFonts/@w:cs`).
    pub cs_font: Option<String>,
    /// The theme font each typeface above refers to (`w:asciiTheme`, `w:eastAsiaTheme`, `w:hAnsiTheme`, `w:cstheme`: `minorHAnsi`, `majorEastAsia`, ...), with the typeface
    /// it resolves to in the field above. A style that refers to the theme keeps the reference when it is saved (K0086).
    pub font_theme: Option<String>,
    pub east_asian_font_theme: Option<String>,
    pub h_ansi_font_theme: Option<String>,
    pub cs_font_theme: Option<String>,
    /// Whether `w:rFonts/@w:hint="eastAsia"` selects the East Asian font for ambiguous characters.
    pub east_asia_hint: Option<bool>,
    /// Hundredths of a point.
    pub size: Option<u32>,
    /// Complex Script font size (hundredths of a point, `w:szCs`).
    pub cs_size: Option<u32>,
    pub bold: Option<bool>,
    /// Complex Script bold (`w:bCs`).
    pub cs_bold: Option<bool>,
    pub italic: Option<bool>,
    /// Complex Script italic (`w:iCs`).
    pub cs_italic: Option<bool>,
    /// Complex Script / right-to-left run (`w:rtl`).
    pub rtl: Option<bool>,
    /// The run is Complex Script text whatever its characters are (`w:cs`).
    pub complex_script: Option<bool>,
    pub underline: Option<bool>,
    pub underline_style: Option<UnderlineStyle>,
    /// `Some(None)`: the text's colour.
    pub underline_color: Option<Option<Rgb>>,
    pub strike: Option<bool>,
    pub double_strike: Option<bool>,
    pub caps: Option<bool>,
    pub small_caps: Option<bool>,
    pub color: Option<Rgb>,
    /// `color` is Word's automatic colour (`w:color w:val="auto"`); it goes with `color` (set and cleared with it), and means nothing without it.
    /// A bool, not an `Option`: an explicit colour is `false` whoever set it (the reader, a command, a style made here), so a format read back from a file is
    /// the one that was saved (GitHub #473: `None` and `Some(false)` meant the same and compared unequal).
    pub color_auto: bool,
    /// Theme colour reference (`w:color/@w:themeColor`, `@w:themeTint`, `@w:themeShade`).
    pub theme_color: Option<FlowThemeColor>,
    /// `Some(None)` sets no highlight.
    pub highlight: Option<Option<Rgb>>,
    /// The pattern of the shading over the highlight (`Some(None)` none).
    pub shd_pattern: Option<Option<(ShadingPattern, Rgb)>>,
    /// The text effects (`Some(None)` none).
    pub effects: Option<Option<std::sync::Arc<TextEffects>>>,
    pub position: Option<VerticalPosition>,
    /// Half-points above the baseline (`w:position`).
    pub raise: Option<i32>,
    /// EMU.
    pub spacing: Option<Emu>,
    pub scale: Option<u32>,
    /// `Some(None)` sets no fitting.
    pub fit_text: Option<Option<(u32, u32)>>,
    pub hidden: Option<bool>,
    pub spec_vanish: Option<bool>,
    pub web_hidden: Option<bool>,
    /// `Some(None)` sets no border.
    pub border: Option<Option<FlowBorder>>,
    /// Half-points (`w:kern`); `Some(0)` turns kerning off.
    pub kern: Option<u32>,
    /// 傍点 (`w:em`); `Some(EmphasisMark::None)` sets none.
    pub emphasis: Option<EmphasisMark>,
    /// 組み文字; `Some(None)` sets none.
    pub combine: Option<Option<Combine>>,
    /// 縦中横; `Some(false)` sets off.
    pub tate_chu_yoko: Option<bool>,
    /// 縦中横の「行の幅に合わせる」; `Some(false)` sets off.
    pub tate_chu_yoko_fit: Option<bool>,
    /// 中抜き・輪郭 (`w:outline`).
    pub outline: Option<bool>,
    /// 影付き (`w:shadow`).
    pub shadow: Option<bool>,
    /// 浮き出し (`w:emboss`).
    pub emboss: Option<bool>,
    /// 浮き彫り (`w:imprint`).
    pub imprint: Option<bool>,
    /// 校正しない (`w:noProof`): the text is not checked for spelling.
    pub no_proof: Option<bool>,
    /// The language of the text (`w:lang/@w:val`, `en-US`), of its East
    /// Asian text (`w:lang/@w:eastAsia`, `ja-JP`), and of its Complex Script/Bidi text (`w:lang/@w:bidi`, `ar-SA`).
    pub lang: Option<String>,
    pub lang_east_asia: Option<String>,
    pub lang_bidi: Option<String>,
    /// OpenType 合字 (`w14:ligatures`).
    pub ligatures: Option<Ligatures>,
    /// OpenType 数字のスタイル (`w14:numForm`).
    pub num_form: Option<NumberForm>,
    /// OpenType 数字の間隔 (`w14:numSpacing`).
    pub num_spacing: Option<NumberSpacing>,
    /// OpenType 前後関係に依存する異体字 (`w14:cntxtAlts`).
    pub contextual_alternates: Option<bool>,
    /// An `EQ \oc` field's sizes of its enclosure and character (see `FlowRunStyle::enclosure_sizes`).
    pub enclosure_sizes: Option<(u32, u32)>,
    /// HTML `<nobr>` non-breaking span (K0188 R5-4).
    pub no_break: Option<bool>,
}

impl RunFormat {
    /// The typefaces that refer to the theme's (`w:asciiTheme` and the like) as `fonts` has them; one the theme does not name stays as it is.
    pub fn resolve_theme_fonts(&mut self, fonts: &crate::text::ThemeFonts) {
        let named = |reference: &Option<String>| -> Option<String> {
            let t = reference.as_deref()?;
            let set = if t.starts_with("major") { &fonts.major } else { &fonts.minor };
            let face = if t.ends_with("EastAsia") {
                &set.east_asian
            } else if t.ends_with("Bidi") || t.ends_with("Cs") {
                &set.complex
            } else {
                &set.latin
            };
            face.clone().filter(|f| !f.is_empty())
        };
        for (font, reference) in [
            (&mut self.font, &self.font_theme),
            (&mut self.east_asian_font, &self.east_asian_font_theme),
            (&mut self.h_ansi_font, &self.h_ansi_font_theme),
            (&mut self.cs_font, &self.cs_font_theme),
        ] {
            if let Some(face) = named(reference) {
                *font = Some(face);
            }
        }
    }

    /// Set what `other` sets, over what this sets.
    pub fn overlay(&mut self, other: &RunFormat) {
        fn set<T: Clone>(a: &mut Option<T>, b: &Option<T>) {
            if b.is_some() {
                a.clone_from(b);
            }
        }
        // A theme reference goes with the typeface it resolves to: a typeface set without one drops the reference under it.
        for (font, theme, other_font, other_theme) in [
            (&mut self.font, &mut self.font_theme, &other.font, &other.font_theme),
            (&mut self.east_asian_font, &mut self.east_asian_font_theme, &other.east_asian_font, &other.east_asian_font_theme),
            (&mut self.h_ansi_font, &mut self.h_ansi_font_theme, &other.h_ansi_font, &other.h_ansi_font_theme),
            (&mut self.cs_font, &mut self.cs_font_theme, &other.cs_font, &other.cs_font_theme),
        ] {
            if other_font.is_some() {
                font.clone_from(other_font);
                theme.clone_from(other_theme);
            }
        }
        set(&mut self.east_asia_hint, &other.east_asia_hint);
        set(&mut self.size, &other.size);
        set(&mut self.cs_size, &other.cs_size);
        set(&mut self.bold, &other.bold);
        set(&mut self.cs_bold, &other.cs_bold);
        set(&mut self.italic, &other.italic);
        set(&mut self.cs_italic, &other.cs_italic);
        set(&mut self.rtl, &other.rtl);
        set(&mut self.complex_script, &other.complex_script);
        set(&mut self.underline, &other.underline);
        set(&mut self.underline_style, &other.underline_style);
        set(&mut self.underline_color, &other.underline_color);
        set(&mut self.strike, &other.strike);
        set(&mut self.double_strike, &other.double_strike);
        set(&mut self.caps, &other.caps);
        set(&mut self.small_caps, &other.small_caps);
        if other.color.is_some() {
            self.color = other.color;
            self.color_auto = other.color_auto;
        }
        set(&mut self.theme_color, &other.theme_color);
        set(&mut self.highlight, &other.highlight);
        set(&mut self.shd_pattern, &other.shd_pattern);
        set(&mut self.effects, &other.effects);
        set(&mut self.position, &other.position);
        set(&mut self.raise, &other.raise);
        set(&mut self.spacing, &other.spacing);
        set(&mut self.scale, &other.scale);
        set(&mut self.fit_text, &other.fit_text);
        set(&mut self.hidden, &other.hidden);
        set(&mut self.spec_vanish, &other.spec_vanish);
        set(&mut self.web_hidden, &other.web_hidden);
        set(&mut self.border, &other.border);
        set(&mut self.kern, &other.kern);
        set(&mut self.emphasis, &other.emphasis);
        set(&mut self.combine, &other.combine);
        set(&mut self.tate_chu_yoko, &other.tate_chu_yoko);
        set(&mut self.tate_chu_yoko_fit, &other.tate_chu_yoko_fit);
        set(&mut self.outline, &other.outline);
        set(&mut self.shadow, &other.shadow);
        set(&mut self.emboss, &other.emboss);
        set(&mut self.imprint, &other.imprint);
        set(&mut self.no_proof, &other.no_proof);
        set(&mut self.lang, &other.lang);
        set(&mut self.lang_east_asia, &other.lang_east_asia);
        set(&mut self.lang_bidi, &other.lang_bidi);
        set(&mut self.ligatures, &other.ligatures);
        set(&mut self.num_form, &other.num_form);
        set(&mut self.num_spacing, &other.num_spacing);
        set(&mut self.contextual_alternates, &other.contextual_alternates);
        set(&mut self.enclosure_sizes, &other.enclosure_sizes);
        set(&mut self.no_break, &other.no_break);
    }

    /// This without what `other` sets to the same values (formatting a
    /// style has taken over).
    pub fn without(&self, other: &RunFormat) -> RunFormat {
        fn clear<T: PartialEq>(a: &mut Option<T>, b: &Option<T>) {
            if b.is_some() && a == b {
                *a = None;
            }
        }
        let mut f = self.clone();
        for (font, theme, other_font) in [
            (&mut f.font, &mut f.font_theme, &other.font),
            (&mut f.east_asian_font, &mut f.east_asian_font_theme, &other.east_asian_font),
            (&mut f.h_ansi_font, &mut f.h_ansi_font_theme, &other.h_ansi_font),
            (&mut f.cs_font, &mut f.cs_font_theme, &other.cs_font),
        ] {
            if other_font.is_some() && font == other_font {
                *font = None;
                *theme = None;
            }
        }
        clear(&mut f.east_asia_hint, &other.east_asia_hint);
        clear(&mut f.size, &other.size);
        clear(&mut f.cs_size, &other.cs_size);
        clear(&mut f.bold, &other.bold);
        clear(&mut f.cs_bold, &other.cs_bold);
        clear(&mut f.italic, &other.italic);
        clear(&mut f.cs_italic, &other.cs_italic);
        clear(&mut f.rtl, &other.rtl);
        clear(&mut f.complex_script, &other.complex_script);
        clear(&mut f.underline, &other.underline);
        clear(&mut f.underline_style, &other.underline_style);
        clear(&mut f.underline_color, &other.underline_color);
        clear(&mut f.strike, &other.strike);
        clear(&mut f.double_strike, &other.double_strike);
        clear(&mut f.caps, &other.caps);
        clear(&mut f.small_caps, &other.small_caps);
        if other.color.is_some() && f.color == other.color && f.color_auto == other.color_auto {
            f.color = None;
            f.color_auto = false;
        }
        clear(&mut f.theme_color, &other.theme_color);
        clear(&mut f.highlight, &other.highlight);
        clear(&mut f.shd_pattern, &other.shd_pattern);
        clear(&mut f.effects, &other.effects);
        clear(&mut f.position, &other.position);
        clear(&mut f.raise, &other.raise);
        clear(&mut f.spacing, &other.spacing);
        clear(&mut f.scale, &other.scale);
        clear(&mut f.fit_text, &other.fit_text);
        clear(&mut f.hidden, &other.hidden);
        clear(&mut f.spec_vanish, &other.spec_vanish);
        clear(&mut f.web_hidden, &other.web_hidden);
        clear(&mut f.border, &other.border);
        clear(&mut f.kern, &other.kern);
        clear(&mut f.emphasis, &other.emphasis);
        clear(&mut f.combine, &other.combine);
        clear(&mut f.tate_chu_yoko, &other.tate_chu_yoko);
        clear(&mut f.tate_chu_yoko_fit, &other.tate_chu_yoko_fit);
        clear(&mut f.outline, &other.outline);
        clear(&mut f.shadow, &other.shadow);
        clear(&mut f.emboss, &other.emboss);
        clear(&mut f.imprint, &other.imprint);
        clear(&mut f.no_proof, &other.no_proof);
        clear(&mut f.lang, &other.lang);
        clear(&mut f.lang_east_asia, &other.lang_east_asia);
        clear(&mut f.lang_bidi, &other.lang_bidi);
        clear(&mut f.ligatures, &other.ligatures);
        clear(&mut f.num_form, &other.num_form);
        clear(&mut f.num_spacing, &other.num_spacing);
        clear(&mut f.contextual_alternates, &other.contextual_alternates);
        clear(&mut f.enclosure_sizes, &other.enclosure_sizes);
        clear(&mut f.no_break, &other.no_break);
        f
    }

    /// The style drawn, with the defaults for what nothing sets.
    pub fn style(&self) -> FlowRunStyle {
        let d = FlowRunStyle::default();
        FlowRunStyle {
            font: self.font.clone(),
            east_asian_font: self.east_asian_font.clone(),
            h_ansi_font: self.h_ansi_font.clone(),
            cs_font: self.cs_font.clone(),
            east_asia_hint: self.east_asia_hint.unwrap_or(false),
            size: self.size.unwrap_or(d.size),
            cs_size: self.cs_size,
            bold: self.bold.unwrap_or(false),
            cs_bold: self.cs_bold.unwrap_or(false),
            italic: self.italic.unwrap_or(false),
            cs_italic: self.cs_italic.unwrap_or(false),
            rtl: self.rtl.unwrap_or(false),
            complex_script: self.complex_script.unwrap_or(false),
            underline: self.underline.unwrap_or(false),
            underline_style: self.underline_style.unwrap_or_default(),
            underline_color: self.underline_color.flatten(),
            strike: self.strike.unwrap_or(false),
            double_strike: self.double_strike.unwrap_or(false),
            caps: self.caps.unwrap_or(false),
            small_caps: self.small_caps.unwrap_or(false),
            color: self.color.unwrap_or(Rgb::BLACK),
            color_auto: self.color.is_none() || self.color_auto,
            highlight: self.highlight.flatten(),
            shd_pattern: self.shd_pattern.flatten(),
            effects: self.effects.clone().flatten(),
            position: self.position.unwrap_or_default(),
            raise: self.raise.unwrap_or_default(),
            spacing: self.spacing.unwrap_or(0),
            scale: self.scale.unwrap_or(100),
            fit_text: self.fit_text.flatten(),
            border: self.border.flatten(),
            kern: self.kern.filter(|&k| k > 0),
            emphasis: self.emphasis.unwrap_or_default(),
            combine: self.combine.flatten(),
            tate_chu_yoko: self.tate_chu_yoko.unwrap_or(false),
            tate_chu_yoko_fit: self.tate_chu_yoko_fit.unwrap_or(false),
            hidden: self.hidden.unwrap_or(false),
            spec_vanish: self.spec_vanish.unwrap_or(false),
            web_hidden: self.web_hidden.unwrap_or(false),
            outline: self.outline.unwrap_or(false),
            shadow: self.shadow.unwrap_or(false),
            emboss: self.emboss.unwrap_or(false),
            imprint: self.imprint.unwrap_or(false),
            ligatures: self.ligatures.unwrap_or_default(),
            num_form: self.num_form.unwrap_or_default(),
            num_spacing: self.num_spacing.unwrap_or_default(),
            contextual_alternates: self.contextual_alternates.unwrap_or(false),
            enclosure_sizes: self.enclosure_sizes,
            no_break: self.no_break.unwrap_or(false),
            snap_to_grid: d.snap_to_grid,
        }
    }
}

/// A tab stop set (`Some`) or cleared (`None`) at a position (`w:tabs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabChange {
    pub position: Emu,
    pub stop: Option<TabStop>,
}

/// Paragraph properties, each unset until some level sets it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParaFormat {
    pub align: Option<FlowAlign>,
    pub text_alignment: Option<FontAlign>,
    pub left: Option<Emu>,
    pub right: Option<Emu>,
    pub first_line: Option<Emu>,
    /// Indents in characters (see `FlowParagraph::left_chars`). 0 beside a length: the length is the indent, and not the characters a style or a list says (Word goes by those over a length alone).
    pub left_chars: Option<i32>,
    pub right_chars: Option<i32>,
    pub first_line_chars: Option<i32>,
    pub before: Option<Emu>,
    pub after: Option<Emu>,
    /// `w:beforeLines`, `w:afterLines` (1/100 of a line): see `FlowParagraph::space_before_lines`. 0 beside a length: the length, as `left_chars`.
    pub before_lines: Option<i32>,
    pub after_lines: Option<i32>,
    pub line: Option<LineHeight>,
    pub snap: Option<bool>,
    pub auto_space_letters: Option<bool>,
    pub auto_space_digits: Option<bool>,
    pub page_break_before: Option<bool>,
    pub suppress_line_numbers: Option<bool>,
    pub suppress_auto_hyphens: Option<bool>,
    pub contextual_spacing: Option<bool>,
    pub auto_before: Option<bool>,
    pub auto_after: Option<bool>,
    pub widow_control: Option<bool>,
    pub keep_next: Option<bool>,
    pub keep_lines: Option<bool>,
    pub kinsoku: Option<bool>,
    pub word_wrap: Option<bool>,
    pub overflow_punct: Option<bool>,
    pub bidi: Option<bool>,
    pub collapsed: Option<bool>,
    pub tabs: Vec<TabChange>,
    pub shading: Option<Option<Rgb>>,
    pub shading_fill: Option<Option<Rgb>>,
    pub shading_pattern: Option<Option<ShadingPattern>>,
    pub shading_color: Option<Option<Rgb>>,
    pub borders: [Option<Option<FlowBorder>>; 4],
    /// The space of an edge of `w:pBdr` set to `none` (see `FlowParagraph::none_border_space`); 0 where the edge is set to anything else.
    pub none_border_space: [Option<Emu>; 4],
    /// `w:pBdr/w:between` (see `FlowParagraph::border_between`).
    pub border_between: Option<Option<FlowBorder>>,
    /// The list the paragraph is in (`w:numPr/w:numId`; 0 is none).
    pub num_id: Option<u32>,
    /// Its level in the list (`w:numPr/w:ilvl`).
    pub level: Option<u32>,
    pub drop_cap: Option<Option<DropCap>>,
    pub framed: Option<bool>,
    pub frame: Option<TextFrame>,
    pub frame_patch: Option<TextFramePatch>,
}

impl ParaFormat {
    pub fn overlay(&mut self, other: &ParaFormat) {
        fn set<T: Clone>(a: &mut Option<T>, b: &Option<T>) {
            if b.is_some() {
                a.clone_from(b);
            }
        }
        set(&mut self.align, &other.align);
        set(&mut self.text_alignment, &other.text_alignment);
        // Characters say where the first line starts, and the text's left is that and the hanging (Word, `box_left`): a hanging given as a length over an indent in characters moves the text with it
        // (K0473: 16 pt hung by 12 more is 28). One given in characters does too, whatever length of the left indent is beside it: 16 pt hung by 2 characters of 8 is 32.
        let hung = other.first_line_chars.is_some_and(|n| n < 0);
        let moved = match other.first_line {
            Some(first)
                if other.left_chars.is_none()
                    && self.left_chars.is_some_and(|n| n != 0)
                    && (hung || (other.left.is_none() && other.first_line_chars.or(self.first_line_chars).is_none_or(|n| n == 0))) =>
            {
                Some(self.left.unwrap_or(0) + self.first_line.unwrap_or(0).min(0) - first.min(0))
            }
            _ => None,
        };
        set(&mut self.left, &moved.or(other.left));
        set(&mut self.right, &other.right);
        set(&mut self.first_line, &other.first_line);
        set(&mut self.left_chars, &other.left_chars);
        set(&mut self.right_chars, &other.right_chars);
        set(&mut self.first_line_chars, &other.first_line_chars);
        // A length set on a later layer replaces the lines of an earlier one, and the other way round. (0 lines beside a length are that length.)
        if other.before.is_some() || other.before_lines.is_some() {
            self.before_lines = other.before_lines.filter(|n| *n != 0 || other.before.is_none());
        }
        if other.after.is_some() || other.after_lines.is_some() {
            self.after_lines = other.after_lines.filter(|n| *n != 0 || other.after.is_none());
        }
        set(&mut self.before, &other.before);
        set(&mut self.after, &other.after);
        set(&mut self.line, &other.line);
        set(&mut self.snap, &other.snap);
        set(&mut self.auto_space_letters, &other.auto_space_letters);
        set(&mut self.auto_space_digits, &other.auto_space_digits);
        set(&mut self.page_break_before, &other.page_break_before);
        set(&mut self.suppress_line_numbers, &other.suppress_line_numbers);
        set(&mut self.suppress_auto_hyphens, &other.suppress_auto_hyphens);
        set(&mut self.contextual_spacing, &other.contextual_spacing);
        set(&mut self.auto_before, &other.auto_before);
        set(&mut self.auto_after, &other.auto_after);
        set(&mut self.widow_control, &other.widow_control);
        set(&mut self.keep_next, &other.keep_next);
        set(&mut self.keep_lines, &other.keep_lines);
        set(&mut self.kinsoku, &other.kinsoku);
        set(&mut self.word_wrap, &other.word_wrap);
        set(&mut self.overflow_punct, &other.overflow_punct);
        set(&mut self.bidi, &other.bidi);
        set(&mut self.collapsed, &other.collapsed);
        self.tabs.extend(other.tabs.iter().copied());
        set(&mut self.shading, &other.shading);
        set(&mut self.shading_fill, &other.shading_fill);
        set(&mut self.shading_pattern, &other.shading_pattern);
        set(&mut self.shading_color, &other.shading_color);
        for (a, b) in self.borders.iter_mut().zip(&other.borders) {
            set(a, b);
        }
        for (a, b) in self.none_border_space.iter_mut().zip(&other.none_border_space) {
            set(a, b);
        }
        set(&mut self.border_between, &other.border_between);
        set(&mut self.num_id, &other.num_id);
        set(&mut self.level, &other.level);
        set(&mut self.drop_cap, &other.drop_cap);
        set(&mut self.framed, &other.framed);
        set(&mut self.frame, &other.frame);
        if let Some(patch) = &other.frame_patch {
            match &mut self.frame_patch {
                Some(existing) => existing.overlay(patch),
                None => self.frame_patch = Some(*patch),
            }
        }
    }

    /// The tab stops after setting and clearing them in order.
    pub fn tab_stops(&self) -> Vec<TabStop> {
        let mut out: Vec<TabStop> = Vec::new();
        for change in &self.tabs {
            out.retain(|t| t.position != change.position);
            if let Some(stop) = change.stop {
                out.push(stop);
            }
        }
        out.sort_by_key(|t| t.position);
        out
    }

    /// Tab positions explicitly cleared (`<w:tab w:val="clear"/>`) and not subsequently re-added
    /// at the same position in overlay order (ECMA-376 Part 1 §17.3.1.12, K0192 Phase H3).
    pub fn cleared_tab_stops(&self) -> Vec<Emu> {
        let mut out: Vec<Emu> = Vec::new();
        for change in &self.tabs {
            out.retain(|&pos| pos != change.position);
            if change.stop.is_none() {
                out.push(change.position);
            }
        }
        out.sort();
        out
    }

    /// The text's left indent. A hanging in characters with none of the left indent's: Word leaves the length `w:left`, the first line starts at 0 and the text at the hanging, `w:leftChars="0"` or not
    /// (K0473: 20 mm hung by 2 characters of 8 pt is 16 pt).
    pub fn text_left(&self) -> Option<Emu> {
        match (self.left_chars, self.first_line_chars) {
            (None | Some(0), Some(hanging)) if hanging < 0 => Some(-self.first_line.unwrap_or(0)),
            _ => self.left,
        }
    }

    /// The left indent and the first line's to write as lengths where `left` or `first` of them is changed to one, this being what the paragraph has before: the other one too where Word would reckon it, or the
    /// changed one, from the characters of the two together (K0473: 36 pt over a hanging of 2 characters is 16 pt unless the hanging is a length too; a hanging of 12 pt moves an indent in characters).
    pub fn indents_as_lengths(&self, left: Option<Emu>, first: Option<Emu>) -> (Option<Emu>, Option<Emu>) {
        let hung = self.first_line_chars.is_some_and(|n| n < 0);
        let started = self.left_chars.is_some_and(|n| n != 0);
        let hangs = self.first_line.unwrap_or(0) < 0 || first.is_some_and(|f| f < 0);
        (
            left.or_else(|| (first.is_some() && hangs && (hung || started)).then(|| self.text_left().unwrap_or(0))),
            first.or_else(|| (left.is_some() && hung).then(|| self.first_line.unwrap_or(0))),
        )
    }

    /// What a paragraph over this one (its style's and its list's) says beside a length of its own, for the length to count: 0 characters or lines where this one counts in them (K0473: Word goes by the
    /// style's `w:firstLineChars` and leaves the paragraph's `w:firstLine`, unless the paragraph says `w:firstLineChars="0"`).
    pub fn counts_off(&self) -> ParaFormat {
        let off = |count: Option<i32>| count.filter(|n| *n != 0).map(|_| 0);
        ParaFormat {
            left_chars: off(self.left_chars),
            right_chars: off(self.right_chars),
            first_line_chars: off(self.first_line_chars),
            before_lines: off(self.before_lines),
            after_lines: off(self.after_lines),
            ..ParaFormat::default()
        }
    }

    /// Set a paragraph's drawn properties from this (the defaults for what
    /// nothing sets).
    pub fn apply_to(&self, p: &mut FlowParagraph) {
        p.align = self.align.unwrap_or_default();
        p.text_alignment = self.text_alignment.unwrap_or_default();
        p.left = self.text_left().unwrap_or(0);
        p.right = self.right.unwrap_or(0);
        p.first_line = self.first_line.unwrap_or(0);
        let chars = |count: Option<i32>| count.filter(|n| *n != 0);
        p.left_chars = chars(self.left_chars);
        p.right_chars = chars(self.right_chars);
        p.first_line_chars = chars(self.first_line_chars);
        p.space_before = self.before.unwrap_or(0);
        p.space_after = self.after.unwrap_or(0);
        p.space_before_lines = self.before_lines;
        p.space_after_lines = self.after_lines;
        p.line = self.line.unwrap_or_default();
        p.snap_to_grid = self.snap.unwrap_or(true);
        p.auto_space_letters = self.auto_space_letters.unwrap_or(true);
        p.auto_space_digits = self.auto_space_digits.unwrap_or(true);
        p.page_break_before = self.page_break_before.unwrap_or(false);
        p.suppress_line_numbers = self.suppress_line_numbers.unwrap_or(false);
        p.suppress_auto_hyphens = self.suppress_auto_hyphens.unwrap_or(false);
        p.contextual_spacing = self.contextual_spacing.unwrap_or(false);
        p.auto_before = self.auto_before.unwrap_or(false);
        p.auto_after = self.auto_after.unwrap_or(false);
        p.widow_control = self.widow_control.unwrap_or(true);
        p.keep_with_next = self.keep_next.unwrap_or(false);
        p.keep_lines = self.keep_lines.unwrap_or(false);
        p.kinsoku = self.kinsoku.unwrap_or(true);
        p.word_wrap = self.word_wrap.unwrap_or(true);
        p.overflow_punct = self.overflow_punct.unwrap_or(true);
        p.bidi = self.bidi.unwrap_or(false);
        p.collapsed = self.collapsed.unwrap_or(false);
        p.tabs = self.tab_stops();
        p.cleared_tabs = self.cleared_tab_stops();
        p.shading = self.shading.flatten();
        p.shading_fill = self.shading_fill.flatten();
        p.shading_pattern = self.shading_pattern.flatten();
        p.shading_color = self.shading_color.flatten();
        p.borders = self.borders.map(Option::flatten);
        p.none_border_space = self.none_border_space.map(|space| space.unwrap_or(0));
        p.border_between = self.border_between.flatten();
        if let Some(dc) = self.drop_cap {
            p.drop_cap = dc;
        }
        p.framed = self.framed.unwrap_or(false);
        p.frame = self.frame_patch.and_then(|fp| fp.resolve()).or(self.frame);
        // A frame placed by `xAlign` without a width of its own (a page number in a footer): align the paragraph in the text area when nothing else sets its alignment.
        if self.align.is_none()
            && let Some(fp) = self.frame_patch
            && fp.width.is_none_or(|w| w <= 0)
        {
            p.align = match fp.x_align {
                Some(TableAlign::Center) => FlowAlign::Center,
                Some(TableAlign::End) => FlowAlign::Right,
                _ => p.align,
            };
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StyleKind {
    #[default]
    Paragraph,
    Character,
    Table,
    Numbering,
}

/// A style of `styles.xml`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FlowStyle {
    pub kind: StyleKind,
    /// The name shown (`w:name`), such as `heading 1`.
    pub name: String,
    pub based_on: Option<String>,
    pub para: ParaFormat,
    pub run: RunFormat,
    /// The style of the paragraph Enter starts after one of this style
    /// (`w:next`): 標準 after a heading.
    pub next: Option<String>,
    /// スタイルを自動的に更新する (`w:autoRedefine`): formatting changed by hand on a
    /// paragraph of this style is taken into the style.
    pub auto_update: bool,
    /// Where the style comes in the gallery (`w:uiPriority`; 99 when it has none).
    pub ui_priority: Option<u32>,
    /// Whether the gallery offers it (`w:qFormat`).
    pub quick: bool,
    /// A table style's formatting of some of its cells and their
    /// paragraphs (`w:tblStylePr`: the heading row, the bands…).
    pub conditional: Vec<TableCondition>,
    /// A numbering style's list instance id (`w:pPr/w:numPr/w:numId`).
    pub num_id: Option<u32>,
}

/// A table style's formatting of one part of its tables (`w:tblStylePr`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TableCondition {
    pub region: TableRegion,
    pub para: ParaFormat,
    pub run: RunFormat,
    /// The cells' fill (`w:tcPr/w:shd`).
    pub fill: Option<Rgb>,
}

/// What a floating table is placed from (`w:vertAnchor`, `w:horzAnchor`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TableAnchor {
    /// The text: the column across, the paragraph after it down.
    #[default]
    Text,
    Margin,
    Page,
}

/// Where a floating table goes across (`w:tblpXSpec`) or down
/// (`w:tblpYSpec`) in its anchor, rather than at an offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableAlign {
    Start,
    Center,
    End,
    /// The inside or outside of facing pages (left on odd pages for
    /// inside).
    Inside,
    Outside,
    /// Inline at the current text position (`w:tblpYSpec="inline"` / `w:yAlign="inline"`).
    Inline,
}

/// Whether a floating table may overlap another floating table (`w:tblPr/w:tblOverlap`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TableOverlap {
    #[default]
    Overlap,
    Never,
}

/// A floating table's placement (`w:tblpPr`, EMU).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TableFloat {
    pub horz_anchor: TableAnchor,
    pub vert_anchor: TableAnchor,
    pub x: Emu,
    pub x_align: Option<TableAlign>,
    pub y: Emu,
    pub y_align: Option<TableAlign>,
    /// The room kept from the text: left, right, top, bottom.
    pub distance: [Emu; 4],
    pub overlap: TableOverlap,
}

impl TableFloat {
    /// Standard floating table: Margin anchor, Start (left/top) align, 9pt left/right distance, 0pt top/bottom distance.
    pub fn standard() -> Self {
        Self {
            horz_anchor: TableAnchor::Margin,
            vert_anchor: TableAnchor::Margin,
            x: 0,
            x_align: Some(TableAlign::Start),
            y: 0,
            y_align: Some(TableAlign::Start),
            distance: [180 * 635, 180 * 635, 0, 0],
            overlap: TableOverlap::Overlap,
        }
    }
}

/// The paragraph style of the cells of a Markdown text's tables (no space before and after, K0272). Only a document read from Markdown has it.
pub const MARKDOWN_TABLE_CELL_STYLE: &str = "MarkdownTableCell";

/// The paragraph style of the items of a Markdown text's tight lists (no space between the items, K0272). Only a document read from Markdown has it.
pub const MARKDOWN_LIST_ITEM_STYLE: &str = "MarkdownListItem";

/// The style a table is drawn with and its options.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TableStyleRef {
    pub id: String,
    /// Rows and columns in each band (`w:tblStyleRowBandSize`, `ColBandSize`).
    pub row_band: u32,
    pub col_band: u32,
}

/// The parts of a table its style formats apart (`ST_TblStyleOverrideType`),
/// in the order they go over each other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TableRegion {
    #[default]
    WholeTable,
    Band1Vert,
    Band2Vert,
    Band1Horz,
    Band2Horz,
    FirstCol,
    LastCol,
    FirstRow,
    LastRow,
    NwCell,
    NeCell,
    SwCell,
    SeCell,
}

impl TableRegion {
    /// The name of the part (`ST_TblStyleOverrideType`): what `from_name` reads.
    pub fn name(self) -> &'static str {
        match self {
            Self::WholeTable => "wholeTable",
            Self::Band1Vert => "band1Vert",
            Self::Band2Vert => "band2Vert",
            Self::Band1Horz => "band1Horz",
            Self::Band2Horz => "band2Horz",
            Self::FirstCol => "firstCol",
            Self::LastCol => "lastCol",
            Self::FirstRow => "firstRow",
            Self::LastRow => "lastRow",
            Self::NwCell => "nwCell",
            Self::NeCell => "neCell",
            Self::SwCell => "swCell",
            Self::SeCell => "seCell",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "wholeTable" => Self::WholeTable,
            "band1Vert" => Self::Band1Vert,
            "band2Vert" => Self::Band2Vert,
            "band1Horz" => Self::Band1Horz,
            "band2Horz" => Self::Band2Horz,
            "firstCol" => Self::FirstCol,
            "lastCol" => Self::LastCol,
            "firstRow" => Self::FirstRow,
            "lastRow" => Self::LastRow,
            "nwCell" => Self::NwCell,
            "neCell" => Self::NeCell,
            "swCell" => Self::SwCell,
            "seCell" => Self::SeCell,
            _ => return None,
        })
    }

    /// The parts cell (`row`, `col`) of a `rows` × `cols` table is in, in
    /// the order they apply, as its style's options (`w:tblLook`) and band
    /// sizes say. The bands leave out the heading and total rows and the
    /// first and last columns only when the style formats those
    /// (`bands`: the options for that); the columns' bands go over the
    /// rows' (Word's PDF of DTST).
    #[allow(clippy::too_many_arguments)]
    pub fn of_cell(row: usize, col: usize, rows: usize, cols: usize, look: TableLook, bands: TableLook, row_band: usize, col_band: usize) -> Vec<TableRegion> {
        let mut out = vec![TableRegion::WholeTable];
        let first_row = look.first_row && row == 0;
        let last_row = look.last_row && row + 1 == rows && rows > 1;
        let first_col = look.first_column && col == 0;
        let last_col = look.last_column && col + 1 == cols && cols > 1;
        let skip_row = (bands.first_row && row == 0) || (bands.last_row && row + 1 == rows && rows > 1);
        let skip_col = (bands.first_column && col == 0) || (bands.last_column && col + 1 == cols && cols > 1);
        if !look.no_hband && !skip_row {
            let r = row - usize::from(bands.first_row);
            out.push(if (r / row_band.max(1)) % 2 == 0 { TableRegion::Band1Horz } else { TableRegion::Band2Horz });
        }
        if !look.no_vband && !skip_col {
            let c = col - usize::from(bands.first_column);
            out.push(if (c / col_band.max(1)) % 2 == 0 { TableRegion::Band1Vert } else { TableRegion::Band2Vert });
        }
        if first_col {
            out.push(TableRegion::FirstCol);
        }
        if last_col {
            out.push(TableRegion::LastCol);
        }
        if first_row {
            out.push(TableRegion::FirstRow);
        }
        if last_row {
            out.push(TableRegion::LastRow);
        }
        if first_row && first_col {
            out.push(TableRegion::NwCell);
        }
        if first_row && last_col {
            out.push(TableRegion::NeCell);
        }
        if last_row && first_col {
            out.push(TableRegion::SwCell);
        }
        if last_row && last_col {
            out.push(TableRegion::SeCell);
        }
        out
    }

    /// Which sides (top, right, bottom, left) of the cell of row `row` and columns `cols` are the edge of this part of a `rows` × `columns` table: there the part's
    /// `top`, `end`, `bottom` and `start` borders are, and its `insideH` and `insideV` between its cells (Windows Word's PDFs of 45 tables, 2026-12-15). A band ends with the
    /// last of its rows (columns), so a table that stops in the middle of one has the band's inside border at its foot.
    pub fn outer_sides(self, row: usize, cols: std::ops::Range<usize>, rows: usize, columns: usize, bands: TableLook, row_band: usize, col_band: usize) -> [bool; 4] {
        let table = [row == 0, cols.end >= columns, row + 1 >= rows, cols.start == 0];
        match self {
            TableRegion::WholeTable => table,
            TableRegion::FirstRow | TableRegion::LastRow => [true, table[1], true, table[3]],
            TableRegion::FirstCol | TableRegion::LastCol => [table[0], true, table[2], true],
            TableRegion::Band1Horz | TableRegion::Band2Horz => {
                let (band, at) = (row_band.max(1), row.saturating_sub(usize::from(bands.first_row)));
                [at % band == 0, table[1], (at + 1) % band == 0, table[3]]
            }
            TableRegion::Band1Vert | TableRegion::Band2Vert => {
                let (band, first) = (col_band.max(1), usize::from(bands.first_column));
                [table[0], cols.end.saturating_sub(first) % band == 0, table[2], cols.start.saturating_sub(first) % band == 0]
            }
            TableRegion::NwCell | TableRegion::NeCell | TableRegion::SwCell | TableRegion::SeCell => [true; 4],
        }
    }
}

/// A table's style options (`w:tblLook`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TableLook {
    pub first_row: bool,
    pub last_row: bool,
    pub first_column: bool,
    pub last_column: bool,
    pub no_hband: bool,
    pub no_vband: bool,
}

/// The document's styles and defaults: what paragraphs and runs inherit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FlowStyles {
    pub defaults_run: RunFormat,
    pub defaults_para: ParaFormat,
    pub styles: std::collections::BTreeMap<String, FlowStyle>,
    pub default_paragraph: Option<String>,
    pub default_table: Option<String>,
    /// Whether the stylesheet's default for `w:widowControl` is off: a document with a `styles.xml` part that defines no default paragraph style (Normal) has the
    /// Normal of the Word that opens it, whatever `w:docDefaults` says; the Japanese Word's leaves widow/orphan control off unless set on a style or paragraph directly
    /// (Windows Word 16.0.20625's PDFs of `test/fixtures/k0192-0814/widow-*.docx`, 2026-12-19, #400; the reader decides it, `ibis_formats`' `normal_template`).
    pub widow_control_default_off: bool,
    /// The list definitions (`numbering.xml`).
    pub numbering: Numbering,
}

impl FlowStyles {
    /// The chain of styles from the root to `id`.
    pub fn chain(&self, id: &str) -> Vec<&FlowStyle> {
        let mut out = Vec::new();
        let mut at = Some(id);
        while let Some(id) = at {
            let Some(style) = self.styles.get(id) else { break };
            if out.len() > 16 {
                break;
            }
            out.push(style);
            at = style.based_on.as_deref();
        }
        out.reverse();
        out
    }

    /// What a paragraph inherits (defaults, its table's style, its style)
    /// before its direct formatting.
    pub fn paragraph_base(&self, style: Option<&str>, table_style: Option<&str>) -> (ParaFormat, RunFormat) {
        self.paragraph_base_in(style, table_style, &[])
    }

    /// [`FlowStyles::paragraph_base`] in a cell that is in `regions` of its
    /// table (the table style's conditional formatting, over its own).
    pub fn paragraph_base_in(&self, style: Option<&str>, table_style: Option<&str>, regions: &[TableRegion]) -> (ParaFormat, RunFormat) {
        let mut para = self.defaults_para.clone();
        if self.widow_control_default_off {
            // Word ignores `w:pPrDefault`'s `w:widowControl` and defaults widow control to off when `styles.xml` has no default paragraph style (Normal)
            // (`test/fixtures/k0192-0814/widow-*.docx`, #400). A style or direct `<w:pPr>` overlaid below still sets it.
            para.widow_control = Some(false);
        }
        let mut run = self.defaults_run.clone();
        // Without a size in `w:docDefaults` the text is 10 pt (a style that is not based on Normal does not get Normal's
        // size; Word's PDF of a document whose style `a3` has no `w:basedOn` shows its 10.5 pt Normal text at 10 pt in it).
        if run.size.is_none() {
            run.size = Some(1000);
        }
        if let Some(id) = table_style {
            let chain = self.chain(id);
            for s in &chain {
                para.overlay(&s.para);
                run.overlay(&s.run);
            }
            for region in regions {
                for s in &chain {
                    for c in s.conditional.iter().filter(|c| c.region == *region) {
                        para.overlay(&c.para);
                        run.overlay(&c.run);
                    }
                }
            }
        }
        // ECMA-376 Part 1 §17.3.1.27: w:pStyle references a paragraph style; a character style (e.g. HeaderChar) or unknown id falls back to the default paragraph style (Normal), as Word 365 does (K0192 tc11/tc11b).
        let resolved_style = style.filter(|id| self.styles.get(*id).is_some_and(|s| s.kind == StyleKind::Paragraph));
        if let Some(id) = resolved_style.or(self.default_paragraph.as_deref()) {
            for s in self.chain(id) {
                para.overlay(&s.para);
                run.overlay(&s.run);
            }
        }
        (para, run)
    }

    /// A run's formatting over its paragraph's `base`.
    pub fn run_format(&self, base: &RunFormat, char_style: Option<&str>, direct: &RunFormat) -> RunFormat {
        let mut run = base.clone();
        if let Some(id) = char_style {
            let chain = self.chain(id);
            if chain.is_empty() {
                if id.eq_ignore_ascii_case("hyperlink") {
                    run.overlay(&RunFormat {
                        color: Some(Rgb(0x0563C1)),
                        underline: Some(true),
                        underline_style: Some(UnderlineStyle::Single),
                        ..RunFormat::default()
                    });
                } else if id.eq_ignore_ascii_case("followedhyperlink") {
                    run.overlay(&RunFormat {
                        color: Some(Rgb(0x954F72)),
                        underline: Some(true),
                        underline_style: Some(UnderlineStyle::Single),
                        ..RunFormat::default()
                    });
                }
            } else {
                for s in chain {
                    run.overlay(&s.run);
                }
            }
        }
        run.overlay(direct);
        run
    }

    /// The id of the paragraph style named `name` (`heading 1`), ignoring case; failing that the one whose name is the same with the spaces, hyphens and underscores taken out (`Heading1`, `heading-1`: K0144 R9).
    pub fn paragraph_style_named(&self, name: &str) -> Option<&str> {
        let paragraphs = || self.styles.iter().filter(|(_, s)| s.kind == StyleKind::Paragraph);
        if let Some((id, _)) = paragraphs().find(|(_, s)| s.name.eq_ignore_ascii_case(name)) {
            return Some(id.as_str());
        }
        let wanted = style_key(name);
        paragraphs().find(|(_, s)| style_key(&s.name) == wanted).map(|(id, _)| id.as_str())
    }
}

/// The key styles are compared by: a name or an id with its case, spaces, hyphens and underscores taken out (`heading 1`, `Heading 1` and `Heading1` are one).
pub fn style_key(name: &str) -> String {
    name.chars().filter(|c| !c.is_whitespace() && *c != '-' && *c != '_').flat_map(char::to_lowercase).collect()
}

impl FlowParagraph {
    /// The instruction of the field of the kind `name` (`TOC`, `INDEX`) that starts here, if Word makes it again as it opens the file: the field is marked
    /// `w:dirty` or the document asks for all (`all`: `w:updateFields`), and it is not locked (measured for INDEX, K0453).
    pub fn field_made_on_open(&self, name: &str, all: bool) -> Option<&str> {
        self.field_start.as_deref().filter(|f| (all || self.field_dirty) && !self.field_locked && f.trim_start().to_ascii_uppercase().starts_with(name))
    }

    /// The blocks of the Word text boxes anchored in the paragraph's runs, as they are laid out (`TextBody::flow_blocks`): what walks the document's
    /// paragraphs (their list numbers, their spacing) walks these too, where the box is anchored (#402).
    pub fn text_box_blocks(&self) -> impl Iterator<Item = &[Block]> {
        self.runs.iter().filter_map(|r| match &r.kind {
            FlowRunKind::Shape(shape) => shape.text_body().and_then(crate::text::TextBody::flow_blocks),
            _ => None,
        })
    }
}

impl FlowParagraph {
    /// What this paragraph has from its style, its table's and its list, under its own (`direct`); and its runs' base and the level of its list.
    pub fn inherited<'a>(&self, styles: &'a FlowStyles) -> (ParaFormat, RunFormat, Option<(ListRef, &'a ListLevel)>) {
        let (mut para, base) = styles.paragraph_base_in(self.style.as_deref(), self.table_style.as_deref(), &self.table_regions);
        // ECMA-376 Part 1 §17.7.2 (K0192 Phase H5 H5-8, Word 365 `h5_p10`/`h5_p15`):
        // - When the paragraph itself sets `<w:numPr>` directly (`self.direct.num_id.is_some()`),
        //   the numbering level's `<w:pPr>` overrides the paragraph style's `<w:pPr>`, and direct
        //   paragraph formatting overrides both.
        // - When `<w:numPr>` is inherited from the paragraph style chain (`self.direct.num_id.is_none()`),
        //   the style's explicit `<w:ind>` / `<w:pPr>` fields win over the numbering level's `<w:lvl><w:pPr>`,
        //   while unspecified fields inherit from the numbering level.
        let level = styles.numbering.level_of(&self.direct, &para);
        if let Some((_, lvl)) = level {
            if self.direct.num_id.is_some() {
                para.overlay(&lvl.para);
            } else {
                let mut merged = lvl.para.clone();
                merged.overlay(&para);
                para = merged;
            }
        }
        (para, base, level)
    }

    /// Its left indent and its first line's, those given, set as lengths and not in characters, and the other with it where Word reckons the two together (`ParaFormat::indents_as_lengths`).
    pub fn set_indent_lengths(&mut self, left: Option<Emu>, first: Option<Emu>, styles: &FlowStyles) {
        let mut now = self.inherited(styles).0;
        let off = now.counts_off();
        now.overlay(&self.direct);
        let (left, first) = now.indents_as_lengths(left, first);
        if left.is_some() {
            (self.direct.left, self.direct.left_chars) = (left, off.left_chars);
        }
        if first.is_some() {
            (self.direct.first_line, self.direct.first_line_chars) = (first, off.first_line_chars);
        }
    }

    /// Its first line's indent set to `length`, `chars` hundredths of a character. A hanging where the left indent is a length is written as a length: Word has no such left indent with a hanging in
    /// characters (`ParaFormat::text_left`).
    pub fn set_first_line_chars(&mut self, length: Emu, chars: i32, styles: &FlowStyles) {
        let mut now = self.inherited(styles).0;
        now.overlay(&self.direct);
        let counted = |count: Option<i32>| count.is_some_and(|n| n != 0);
        let left = now.left.filter(|left| *left != 0 && !counted(now.left_chars) && now.first_line_chars.is_none_or(|n| n >= 0));
        if chars < 0 && left.is_some() {
            self.set_indent_lengths(left, Some(length), styles);
        } else {
            (self.direct.first_line, self.direct.first_line_chars) = (Some(length), Some(chars));
        }
    }

    /// Fold the styles and the direct formatting into the paragraph's drawn
    /// properties and its runs' styles, after its formatting changed.
    pub fn resolve(&mut self, styles: &FlowStyles) {
        let (mut para, base, level) = self.inherited(styles);
        self.list = level.map(|(list, _)| list);
        let list_run = level.map(|(_, l)| l.run.clone());
        para.overlay(&self.direct);
        para.apply_to(self);
        for run in &mut self.runs {
            let style = styles.run_format(&base, run.char_style.as_deref(), &run.format).style();
            // A ruby whose base changed size keeps its オフセット (GitHub issue #380, R20): its raise moves as much as Word's raise of a new ruby
            // moves between the two sizes, so the ruby stays as far over its base, bigger or smaller (`ruby_offset`).
            if let FlowRunKind::Ruby { raise, .. } = &mut run.kind
                && style.size != run.style.size
            {
                *raise = ruby_raise_for_offset(ruby_offset(*raise, run.style.size), style.size);
            }
            run.style = style;
        }
        let mark = styles.run_format(&base, self.mark_char_style.as_deref(), &self.mark_format);
        self.mark = mark.style();
        self.list_style = match list_run {
            Some(run) => {
                let mut m = mark;
                m.overlay(&run);
                m.style()
            }
            None => FlowRunStyle::default(),
        };
    }

    /// The characters of the paragraph's positions (one for each tab,
    /// break, picture and field).
    pub fn len(&self) -> usize {
        self.runs.iter().map(FlowRun::len).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.runs.is_empty()
    }
}

impl FlowDocument {
    /// The first chart among the shapes `ids`, wherever it is (the body, a table, a header or a footer).
    pub fn chart_among(&self, ids: &std::collections::HashSet<crate::model::ShapeId>) -> Option<crate::model::ShapeId> {
        crate::flow_command::all_paragraphs_everywhere(self).into_iter().flat_map(|p| &p.runs).find_map(|r| match &r.kind {
            FlowRunKind::Shape(s) if matches!(s.kind, crate::model::ShapeKind::Chart(_)) && ids.contains(&s.id) => Some(s.id),
            _ => None,
        })
    }

    /// The width of a new table in the body (Word's Tables.Add, 挿入 > 表): the page's text width, between the margins, less in mode 15 the
    /// halves of its end borders of 0.5 pt that lie inside it (Word 365's Tables.Add of 3 columns in 10772 twips of text: 3587, 3587 and
    /// 3588 twips, 10762; in a document of mode 14 the text's 8498 whole, 2832, 2833 and 2833).
    pub fn new_table_width(&self) -> Emu {
        let text = self.page.size.width - self.page.left - self.page.right;
        if self.compat_mode() >= 15 { text - 12_700 / 2 } else { text }
    }
    /// The compatibility mode the document is laid out in, the one place that decides it (K0192 Phase H8 D3): the file's `compatibilityMode`; a .docx
    /// that names none is read as [`UNNAMED_COMPAT_MODE`] (12) by the reader; a document of another format that ibisOffice makes into this model
    /// (Markdown, mail, HWP, WordPerfect and the like) is laid out as Word lays out a document it makes new, [`NEW_DOCUMENT_COMPAT_MODE`] (15).
    pub fn compat_mode(&self) -> u32 {
        self.compat_mode.unwrap_or(NEW_DOCUMENT_COMPAT_MODE)
    }
    /// An id for a new shape (a chart): above the ids of the shapes in the document, and as `new_id`.
    pub fn new_shape_id(&self) -> u64 {
        // limit-ok: walks a document tree whose nest is kept within MAX_TABLE_NESTING / MAX_PARSE_DEPTH by every reader of a file and by the commands that make one (`container_table_depth`, `valid_groups`)
        fn max(blocks: &[Block], m: &mut u64) {
            for b in blocks {
                match b {
                    Block::Paragraph(p) => {
                        for r in &p.runs {
                            if let FlowRunKind::Shape(s) = &r.kind {
                                *m = (*m).max(s.id.0);
                            }
                        }
                    }
                    Block::Table(t) => t.rows.iter().flat_map(|r| &r.cells).for_each(|c| max(&c.blocks, m)),
                }
            }
        }
        let mut m = u64::from(self.new_id());
        max(&self.body, &mut m);
        max(&self.header, &mut m);
        max(&self.footer, &mut m);
        for list in [&self.header_first, &self.footer_first, &self.header_even, &self.footer_even] {
            max(list, &mut m);
        }
        for note in self.footnotes.iter().chain(&self.endnotes) {
            max(&note.blocks, &mut m);
        }
        for c in &self.comments {
            max(&c.blocks, &mut m);
        }
        m + 1
    }

    /// An id for a new paragraph or table: larger than any in the document
    /// and than any the file had.
    pub fn new_id(&self) -> u32 {
        // limit-ok: walks a document tree whose nest is kept by every reader and command (`MAX_TABLE_NESTING`, `valid_groups`)
        fn max(blocks: &[Block], m: &mut u32) {
            for b in blocks {
                match b {
                    Block::Paragraph(p) => *m = (*m).max(p.id),
                    Block::Table(t) => {
                        *m = (*m).max(t.id);
                        for row in &t.rows {
                            *m = (*m).max(row.id);
                            for cell in &row.cells {
                                *m = (*m).max(cell.id);
                                max(&cell.blocks, m);
                            }
                        }
                    }
                }
            }
        }
        let mut m = self.id_floor;
        max(&self.header, &mut m);
        max(&self.footer, &mut m);
        max(&self.body, &mut m);
        for list in [&self.header_first, &self.footer_first, &self.header_even, &self.footer_even] {
            max(list, &mut m);
        }
        for b in &self.body {
            if let Block::Paragraph(p) = b
                && let Some(section) = &p.section
            {
                for list in section.parts.iter().flatten() {
                    max(list, &mut m);
                }
            }
        }
        for note in self.footnotes.iter().chain(&self.endnotes) {
            max(&note.blocks, &mut m);
        }
        for c in &self.comments {
            max(&c.blocks, &mut m);
        }
        m + 1
    }

    /// Whether the document is in Word Compatibility Mode (`compatibilityMode` < 15: Word 2003=11, 2007=12, 2010=14).
    pub fn is_compatibility_mode(&self) -> bool {
        self.compatibility_mode.is_some_and(|m| m < 15)
    }

    /// Human-readable Word format version name for `compatibility_mode`.
    pub fn compatibility_mode_version_name(&self) -> &'static str {
        match self.compatibility_mode {
            Some(11) => "Word 2003",
            Some(12) => "Word 2007",
            Some(14) => "Word 2010",
            Some(m) if m < 15 => "Word 97-2003",
            _ => "Word 2013-2024",
        }
    }

    /// Re-resolve all theme colour references (`FlowThemeColor`) in styles and paragraphs against `colors`.
    pub fn retheme(&mut self, colors: &[(String, Rgb)]) {
        let styles = std::sync::Arc::make_mut(&mut self.styles);
        for style in styles.styles.values_mut() {
            if let Some(tc) = &style.run.theme_color
                && let Some(rgb) = tc.resolve(colors)
            {
                style.run.color = Some(rgb);
            }
        }
        let styles_arc = self.styles.clone();
        // limit-ok: walks a document tree whose nest is kept within MAX_TABLE_NESTING / MAX_PARSE_DEPTH by every reader of a file and by the commands that make one (`container_table_depth`, `valid_groups`)
        fn retheme_blocks(blocks: &mut [Block], colors: &[(String, Rgb)], styles: &FlowStyles) {
            for b in blocks {
                match b {
                    Block::Paragraph(p) => {
                        if let Some(tc) = &p.mark_format.theme_color
                            && let Some(rgb) = tc.resolve(colors)
                        {
                            p.mark_format.color = Some(rgb);
                        }
                        for r in &mut p.runs {
                            if let Some(tc) = &r.format.theme_color
                                && let Some(rgb) = tc.resolve(colors)
                            {
                                r.format.color = Some(rgb);
                            }
                            // A floating or inline shape's colours that follow the theme (GitHub issue #389).
                            if let FlowRunKind::Shape(shape) = &mut r.kind {
                                crate::theme_color::retheme_shape(shape, colors);
                            }
                        }
                        if let Some(sec) = &mut p.section {
                            let sec = std::sync::Arc::make_mut(sec);
                            for part in sec.parts.iter_mut().flatten() {
                                retheme_blocks(part, colors, styles);
                            }
                        }
                        p.resolve(styles);
                    }
                    Block::Table(t) => {
                        for row in &mut t.rows {
                            for cell in &mut row.cells {
                                retheme_blocks(&mut cell.blocks, colors, styles);
                            }
                        }
                    }
                }
            }
        }
        for list in [
            &mut self.body,
            &mut self.header,
            &mut self.footer,
            &mut self.header_first,
            &mut self.footer_first,
            &mut self.header_even,
            &mut self.footer_even,
        ] {
            retheme_blocks(list, colors, &styles_arc);
        }
        for note in self.footnotes.iter_mut().chain(&mut self.endnotes) {
            retheme_blocks(&mut note.blocks, colors, &styles_arc);
        }
        for comment in &mut self.comments {
            retheme_blocks(&mut comment.blocks, colors, &styles_arc);
        }
    }

    /// Re-resolve theme-inherited chart fonts in every inline/floating chart across all document parts.
    pub fn retheme_fonts(&mut self, theme_fonts: Option<&crate::text::ThemeFonts>) {
        // limit-ok: walks a document tree whose nest is kept within MAX_TABLE_NESTING / MAX_PARSE_DEPTH by every reader of a file and by the commands that make one (`container_table_depth`, `valid_groups`)
        fn retheme_block_fonts(blocks: &mut [Block], theme_fonts: Option<&crate::text::ThemeFonts>) {
            for b in blocks {
                match b {
                    Block::Paragraph(p) => {
                        for r in &mut p.runs {
                            if let FlowRunKind::Shape(shape) = &mut r.kind {
                                shape.retheme_fonts(theme_fonts);
                            }
                        }
                        if let Some(sec) = &mut p.section {
                            let sec = std::sync::Arc::make_mut(sec);
                            for part in sec.parts.iter_mut().flatten() {
                                retheme_block_fonts(part, theme_fonts);
                            }
                        }
                    }
                    Block::Table(t) => {
                        for row in &mut t.rows {
                            for cell in &mut row.cells {
                                retheme_block_fonts(&mut cell.blocks, theme_fonts);
                            }
                        }
                    }
                }
            }
        }
        for list in [
            &mut self.body,
            &mut self.header,
            &mut self.footer,
            &mut self.header_first,
            &mut self.footer_first,
            &mut self.header_even,
            &mut self.footer_even,
        ] {
            retheme_block_fonts(list, theme_fonts);
        }
        for note in self.footnotes.iter_mut().chain(&mut self.endnotes) {
            retheme_block_fonts(&mut note.blocks, theme_fonts);
        }
        for comment in &mut self.comments {
            retheme_block_fonts(&mut comment.blocks, theme_fonts);
        }
    }
}

/// A paragraph's place in a list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ListRef {
    pub num_id: u32,
    pub level: u32,
}

/// What follows a list item's number (`w:suff`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ListSuffix {
    #[default]
    Tab,
    Space,
    Nothing,
}

/// A level of a list (`w:lvl`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListLevel {
    pub start: u32,
    /// `w:numFmt` (`decimal`, `bullet`, `lowerLetter`, …), or [`CUSTOM_NUMBER_FORMAT`] and a pattern.
    pub format: String,
    /// `w:lvlText`: `%1.` and the like, or the bullet (symbol fonts' private
    /// use characters mapped to Unicode).
    pub text: String,
    pub suffix: ListSuffix,
    /// How the number sits on its position (`w:lvlJc`): left of it
    /// starting there, centred on it, or ending there.
    pub align: FlowAlign,
    /// The level's paragraph properties (its indents).
    pub para: ParaFormat,
    /// The number's run properties.
    pub run: RunFormat,
    /// A picture bullet (`w:lvlPicBulletId`): the id of one of
    /// [`Numbering::pic_bullets`]; the bullet is that picture.
    pub pic_bullet: Option<u32>,
    /// A bullet of a symbol typeface (Wingdings, Symbol): the typeface and the character in it (the private use one, U+F000 and the
    /// code). `text` has the Unicode character that stands in for it; the bullet takes the room the typeface gives the character.
    pub symbol: Option<(String, char)>,
    /// `w:lvlRestart` (ECMA-376 §17.9.10): `None` = restart on any higher level (`0..ilvl`),
    /// `Some(0)` = never restart, `Some(v)` = restart only when a 0-based level `< v` appears.
    pub lvl_restart: Option<u32>,
    /// `w:isLgl` (ECMA-376 §17.9.4): format all levels referenced in `%1..%9` as `decimal`.
    pub is_lgl: bool,
}

/// A list definition (`w:abstractNum`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AbstractList {
    pub levels: Vec<ListLevel>,
    /// Link to a numbering style (`w:numStyleLink`): the styleId of the style in `styles.xml`.
    pub num_style_link: Option<String>,
    /// Numbering style defined by this abstract list (`w:styleLink`).
    pub style_link: Option<String>,
}

/// A list (`w:num`): a definition, with levels restarted at other numbers or overridden (`w:lvlOverride`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListInstance {
    pub abstract_id: u32,
    pub start_overrides: std::collections::BTreeMap<u32, u32>,
    /// Level definition overrides (`w:lvlOverride/w:lvl`), keyed by `ilvl` (K0192 D3-2).
    pub level_overrides: std::collections::BTreeMap<u32, ListLevel>,
}

/// The lists of a document (`numbering.xml`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Numbering {
    pub abstracts: std::collections::BTreeMap<u32, AbstractList>,
    pub nums: std::collections::BTreeMap<u32, ListInstance>,
    /// The pictures of the picture bullets (`w:numPicBullet`), by id: the media
    /// and its size when the bullet says one.
    pub pic_bullets: std::collections::BTreeMap<u32, (crate::model::MediaId, Option<crate::geometry::EmuSize>)>,
    /// Map from numbering style `styleId` (`w:style[@w:type="numbering"]`) to its `numId` (`w:pPr/w:numPr/w:numId`),
    /// used to resolve `AbstractList::num_style_link` (K0192 D3-3).
    pub style_nums: std::collections::BTreeMap<String, u32>,
}

impl Numbering {
    /// Resolve `start_id` following `w:numStyleLink` chains (up to 8 hops, cycle-safe) when `levels` is empty (K0192 D3-3).
    pub fn resolve_abstract_id(&self, start_id: u32) -> Option<u32> {
        let mut cur = start_id;
        let mut seen = [0u32; 8];
        let mut depth = 0usize;
        while depth < seen.len() {
            if seen[..depth].contains(&cur) {
                return None;
            }
            seen[depth] = cur;
            depth += 1;
            let abs = self.abstracts.get(&cur)?;
            if !abs.levels.is_empty() {
                return Some(cur);
            }
            let Some(style_id) = abs.num_style_link.as_deref() else {
                return Some(cur);
            };
            let next_abs = self
                .style_nums
                .get(style_id)
                .and_then(|num_id| self.nums.get(num_id))
                .map(|num| num.abstract_id)
                .or_else(|| {
                    self.abstracts
                        .iter()
                        .find(|(id, a)| **id != cur && !a.levels.is_empty() && a.style_link.as_deref() == Some(style_id))
                        .map(|(&id, _)| id)
                })?;
            cur = next_abs;
        }
        None
    }

    /// The list level a paragraph is in, the one rule of the body's paragraphs (`FlowParagraph::resolve`) and a text box's: the paragraph's own `numPr` over its style's (`numId` 0
    /// takes it out of a list its style puts it in), the level 0 where none is said. `None` for a paragraph in no list.
    pub fn level_of(&self, direct: &ParaFormat, style: &ParaFormat) -> Option<(ListRef, &ListLevel)> {
        let num_id = direct.num_id.or(style.num_id).unwrap_or(0);
        let level = direct.level.or(style.level).unwrap_or(0);
        self.level(num_id, level).map(|l| (ListRef { num_id, level }, l))
    }

    pub fn level(&self, num_id: u32, level: u32) -> Option<&ListLevel> {
        if num_id == 0 {
            return None;
        }
        let num = self.nums.get(&num_id)?;
        if let Some(overridden) = num.level_overrides.get(&level) {
            return Some(overridden);
        }
        let abs_id = self.resolve_abstract_id(num.abstract_id)?;
        let levels = &self.abstracts.get(&abs_id)?.levels;
        levels.get(level as usize).or_else(|| levels.last())
    }

    /// The number the list of `at` begins with at its level, and the text shown of it there.
    pub fn first_number(&self, at: ListRef) -> Option<(u32, String)> {
        let levels = LevelsOf::new(self, self.nums.get(&at.num_id)?);
        let level = (at.level as usize).min(8);
        let lvl = levels.level_or_last(level)?;
        let mut counters = [0; 9];
        counters[level] = levels.start(level);
        let mut text = String::new();
        levels.text(lvl, &counters, &mut |piece, _| text.push_str(piece));
        Some((counters[level], text))
    }

    /// These definitions with a new list of bullets or numbers (Word's
    /// defaults for Japanese: 9 levels, 22 pt apart), and its id.
    pub fn with_new_list(&self, bullet: bool) -> (Numbering, u32) {
        let mut out = self.clone();
        let abstract_id = out.abstracts.keys().max().map_or(0, |m| m + 1);
        let num_id = out.nums.keys().max().map_or(1, |m| m + 1);
        let levels = (0..9u32)
            .map(|l| {
                // Japanese Word 365's default bullets (#M140, tasks/doc/m140/numbering.xml, #142): Wingdings F06C ●, F0D8 ➢,
                // F0B2 ✧ in turn over the 9 levels. Saved with the Wingdings code (`symbol`); `text` is the Unicode stand-in
                // drawn where Wingdings is missing.
                const WORD_BULLETS: [(&str, char); 3] = [("●", '\u{f06c}'), ("➢", '\u{f0d8}'), ("✧", '\u{f0b2}')];
                let (format, text) = if bullet {
                    ("bullet", WORD_BULLETS[l as usize % 3].0.to_string())
                } else {
                    let n = l + 1;
                    match l % 3 {
                        0 => ("decimal", format!("%{n}.")),
                        1 => ("aiueoFullWidth", format!("(%{n})")),
                        _ => ("decimalEnclosedCircle", format!("%{n}")),
                    }
                };
                ListLevel {
                    start: 1,
                    format: format.into(),
                    text,
                    suffix: ListSuffix::Tab,
                    align: FlowAlign::Left,
                    para: ParaFormat { left: Some(440 * 635 * (l as i64 + 1)), first_line: Some(-440 * 635), ..ParaFormat::default() },
                    run: RunFormat::default(),
                    pic_bullet: None,
                    symbol: bullet.then(|| ("Wingdings".to_string(), WORD_BULLETS[l as usize % 3].1)),
                    lvl_restart: None,
                    is_lgl: false,
                }
            })
            .collect();
        out.abstracts.insert(abstract_id, AbstractList { levels, num_style_link: None, style_link: None });
        out.nums.insert(num_id, ListInstance { abstract_id, start_overrides: Default::default(), level_overrides: Default::default() });
        (out, num_id)
    }

    /// These definitions with a new list style (`w:numStyleLink`) with the given style ID,
    /// optional custom levels, returning the updated Numbering and the newly created `num_id`.
    pub fn with_new_list_style(&self, style_id: &str, levels: Option<Vec<ListLevel>>) -> (Numbering, u32) {
        let (mut out, num_id) = self.with_new_list(false);
        let abstract_id = out.nums[&num_id].abstract_id;
        if let Some(list) = out.abstracts.get_mut(&abstract_id) {
            list.num_style_link = Some(style_id.to_string());
            if let Some(lvls) = levels {
                list.levels = lvls;
            }
        }
        (out, num_id)
    }

    /// These definitions with a new list whose bullets are the picture `media` (`size`: the bullet's own, or the text's size), and its id.
    pub fn with_new_picture_list(&self, media: crate::model::MediaId, size: Option<crate::geometry::EmuSize>) -> (Numbering, u32) {
        let (mut out, num_id) = self.with_new_list(true);
        let picture_id = out.pic_bullets.keys().max().map_or(0, |m| m + 1);
        out.pic_bullets.insert(picture_id, (media, size));
        let abstract_id = out.nums[&num_id].abstract_id;
        if let Some(list) = out.abstracts.get_mut(&abstract_id) {
            for level in &mut list.levels {
                level.pic_bullet = Some(picture_id);
                level.text = "\u{2022}".to_string();
                level.symbol = None;
            }
        }
        (out, num_id)
    }

    /// The first list whose first level is a bullet (`bullet`) or a number.
    pub fn find(&self, bullet: bool) -> Option<u32> {
        self.nums.keys().find(|&&id| self.level(id, 0).is_some_and(|l| (l.format == "bullet") == bullet)).copied()
    }
}

/// A list's format written by a pattern (`w:numFmt w:val="custom"`) is kept in [`ListLevel::format`] as this and the pattern (`w:format`): "custom:001, 002, 003, ...".
pub const CUSTOM_NUMBER_FORMAT: &str = "custom:";

/// The digits a number of a custom format is filled up to with zeros: the pattern's first number is zeros and a 1 (Word's 001, 0001 and 00001). `None`: another pattern, or no custom format.
fn custom_number_digits(format: &str) -> Option<usize> {
    let first = format.strip_prefix(CUSTOM_NUMBER_FORMAT)?.split(',').next()?.trim();
    // limit-ok: Word's patterns have at most five digits; a longer one is not a width to fill
    (first.len() <= 16 && first.strip_suffix('1')?.chars().all(|c| c == '0')).then_some(first.len())
}

/// The text of a number in a list format (`ST_NumberFormat`, or [`CUSTOM_NUMBER_FORMAT`]).
pub fn format_list_number(n: u32, format: &str) -> String {
    fn roman(mut n: u32) -> String {
        let table = [(1000, "m"), (900, "cm"), (500, "d"), (400, "cd"), (100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")];
        let mut s = String::new();
        for (v, r) in table {
            while n >= v {
                s.push_str(r);
                n -= v;
            }
        }
        s
    }
    fn letters(n: u32) -> String {
        // a…z, then aa…zz, as Word counts.
        if n == 0 {
            return String::new();
        }
        let c = char::from(b'a' + ((n - 1) % 26) as u8);
        std::iter::repeat_n(c, ((n - 1) / 26 + 1) as usize).collect()
    }
    fn kanji(n: u32) -> String {
        let digits = ['〇', '一', '二', '三', '四', '五', '六', '七', '八', '九'];
        if n == 0 {
            return "〇".into();
        }
        let mut s = String::new();
        let (th, h, t, o) = (n / 1000 % 10, n / 100 % 10, n / 10 % 10, n % 10);
        for (d, unit) in [(th, "千"), (h, "百"), (t, "十")] {
            if d > 0 {
                if d > 1 {
                    s.push(digits[d as usize]);
                }
                s.push_str(unit);
            }
        }
        if o > 0 {
            s.push(digits[o as usize]);
        }
        s
    }
    fn full_width(s: &str) -> String {
        s.chars().map(|c| if c.is_ascii_digit() { char::from_u32(c as u32 - '0' as u32 + 0xff10).unwrap_or(c) } else { c }).collect()
    }
    if let Some(digits) = custom_number_digits(format) {
        return format!("{n:0digits$}");
    }
    match format {
        "upperRoman" => roman(n).to_uppercase(),
        "lowerRoman" => roman(n),
        "upperLetter" => letters(n).to_uppercase(),
        "lowerLetter" => letters(n),
        "decimalZero" => format!("{n:02}"),
        "decimalEnclosedCircle" | "decimalEnclosedCircleChinese" if (1..=20).contains(&n) => char::from_u32(0x2460 + n - 1).map(String::from).unwrap_or_default(),
        "decimalEnclosedCircle" | "decimalEnclosedCircleChinese" => n.to_string(),
        "decimalFullWidth" | "decimalFullWidth2" => full_width(&n.to_string()),
        "decimalEnclosedParen" => format!("({n})"),
        "decimalEnclosedFullstop" => format!("{n}."),
        "japaneseCounting" | "chineseCounting" | "chineseCountingThousand" => kanji(n),
        // 이십칠: the Sino-Korean numerals, with no 일 before 십・백・천 (measured on Word's PDF of DNUM).
        "koreanCounting" => {
            let digits = ['영', '일', '이', '삼', '사', '오', '육', '칠', '팔', '구'];
            if n == 0 {
                return "영".into();
            }
            let mut s = String::new();
            for (d, unit) in [(n / 1000 % 10, "천"), (n / 100 % 10, "백"), (n / 10 % 10, "십")] {
                if d > 0 {
                    if d > 1 {
                        s.push(digits[d as usize]);
                    }
                    s.push_str(unit);
                }
            }
            if n % 10 > 0 {
                s.push(digits[(n % 10) as usize]);
            }
            s
        }
        // 이칠: the digits one by one.
        "koreanDigital" => n.to_string().chars().map(|c| ['영', '일', '이', '삼', '사', '오', '육', '칠', '팔', '구'][c.to_digit(10).unwrap_or(0) as usize]).collect(),
        // 스물일곱: the native Korean numerals.
        "koreanLegal" => {
            const ONES: [&str; 10] = ["", "하나", "둘", "셋", "넷", "다섯", "여섯", "일곱", "여덟", "아홉"];
            const TENS: [&str; 10] = ["", "열", "스물", "서른", "마흔", "쉰", "예순", "일흔", "여든", "아흔"];
            if n == 0 || n >= 100 {
                return n.to_string();
            }
            format!("{}{}", TENS[(n / 10) as usize], ONES[(n % 10) as usize])
        }
        // 贰拾柒 / 貳拾柒: the legal digits, with the units (a digit before 拾 and 佰 always).
        "chineseLegalSimplified" | "ideographLegalTraditional" => {
            let d: [char; 10] = if format == "chineseLegalSimplified" { ['零', '壹', '贰', '叁', '肆', '伍', '陆', '柒', '捌', '玖'] } else { ['零', '壹', '貳', '參', '肆', '伍', '陸', '柒', '捌', '玖'] };
            let mut s = String::new();
            for (v, unit) in [(n / 1000 % 10, '仟'), (n / 100 % 10, '佰'), (n / 10 % 10, '拾')] {
                if v > 0 {
                    s.push(d[v as usize]);
                    s.push(unit);
                }
            }
            if n % 10 > 0 || s.is_empty() {
                s.push(d[(n % 10) as usize]);
            }
            s
        }
        // 庚寅: the stem and the branch of the sexagenary cycle.
        "ideographZodiacTraditional" => {
            let i = (n.max(1) - 1) as usize;
            format!("{}{}", "甲乙丙丁戊己庚辛壬癸".chars().nth(i % 10).unwrap_or('甲'), "子丑寅卯辰巳午未申酉戌亥".chars().nth(i % 12).unwrap_or('子'))
        }
        "hindiNumbers" => n.to_string().chars().map(|c| ['०', '१', '२', '३', '४', '५', '६', '७', '८', '९'][c.to_digit(10).unwrap_or(0) as usize]).collect(),
        // Word 365's numbers 1 to 50 (2026-12-17, K0278): the two with no `FullWidth` are half-width, except ヰ and ヱ, which have no half-width form.
        "aiueoFullWidth" | "aiueo" | "iroha" | "irohaFullWidth" => {
            let letters: &str = match format {
                "aiueoFullWidth" => "アイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワヲン",
                "aiueo" => "ｱｲｳｴｵｶｷｸｹｺｻｼｽｾｿﾀﾁﾂﾃﾄﾅﾆﾇﾈﾉﾊﾋﾌﾍﾎﾏﾐﾑﾒﾓﾔﾕﾖﾗﾘﾙﾚﾛﾜｦﾝ",
                "irohaFullWidth" => "イロハニホヘトチリヌルヲワカヨタレソツネナラムウヰノオクヤマケフコエテアサキユメミシヱヒモセスン",
                _ => "ｲﾛﾊﾆﾎﾍﾄﾁﾘﾇﾙｦﾜｶﾖﾀﾚｿﾂﾈﾅﾗﾑｳヰﾉｵｸﾔﾏｹﾌｺｴﾃｱｻｷﾕﾒﾐｼヱﾋﾓｾｽﾝ",
            };
            letters.chars().nth((n.max(1) - 1) as usize % letters.chars().count()).map(String::from).unwrap_or_default()
        }
        "none" | "bullet" => String::new(),
        "hex" => format!("{n:X}"),
        "ordinal" => {
            let suffix = match (n % 10, n % 100) {
                (_, 11..=13) => "th",
                (1, _) => "st",
                (2, _) => "nd",
                (3, _) => "rd",
                _ => "th",
            };
            format!("{n}{suffix}")
        }
        "cardinalText" | "ordinalText" => {
            const ONES: [&str; 20] = ["Zero", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten", "Eleven", "Twelve", "Thirteen", "Fourteen", "Fifteen", "Sixteen", "Seventeen", "Eighteen", "Nineteen"];
            const ORD: [&str; 20] = ["Zeroth", "First", "Second", "Third", "Fourth", "Fifth", "Sixth", "Seventh", "Eighth", "Ninth", "Tenth", "Eleventh", "Twelfth", "Thirteenth", "Fourteenth", "Fifteenth", "Sixteenth", "Seventeenth", "Eighteenth", "Nineteenth"];
            let table = if format == "ordinalText" { &ORD } else { &ONES };
            table.get(n as usize).map_or_else(|| n.to_string(), |s| s.to_string())
        }
        "chicago" => {
            const SYMBOLS: [char; 4] = ['*', '†', '‡', '§'];
            let i = (n.max(1) - 1) as usize;
            std::iter::repeat_n(SYMBOLS[i % 4], i / 4 + 1).collect()
        }
        "ideographDigital" | "japaneseDigitalTenThousand" => n.to_string().chars().map(|c| ['〇', '一', '二', '三', '四', '五', '六', '七', '八', '九'][c.to_digit(10).unwrap_or(0) as usize]).collect(),
        "japaneseLegal" => {
            // 壱弐参 for the digits, with the units.
            let d = ['〇', '壱', '弐', '参', '四', '伍', '六', '七', '八', '九'];
            let (h, t, o) = (n / 100 % 10, n / 10 % 10, n % 10);
            let mut s = String::new();
            if h > 0 {
                s.push(d[h as usize]);
                s.push('百');
            }
            if t > 0 {
                s.push(d[t as usize]);
                s.push('拾');
            }
            if o > 0 || s.is_empty() {
                s.push(d[o as usize]);
            }
            s
        }
        "ideographEnclosedCircle" if (1..=10).contains(&n) => char::from_u32(0x3280 + n - 1).map(String::from).unwrap_or_default(),
        "ideographTraditional" => "甲乙丙丁戊己庚辛壬癸".chars().nth(((n.max(1) - 1) % 10) as usize).map(String::from).unwrap_or_default(),
        "ideographZodiac" => "子丑寅卯辰巳午未申酉戌亥".chars().nth(((n.max(1) - 1) % 12) as usize).map(String::from).unwrap_or_default(),
        "decimalHalfWidth" => n.to_string(),
        "numberInDash" => format!("- {n} -"),
        "russianLower" | "russianUpper" => {
            const R: &str = "абвгдежзиклмнопрстуфхцчшщэюя";
            let c = R.chars().nth(((n.max(1) - 1) % 28) as usize).unwrap_or('а');
            let times = ((n.max(1) - 1) / 28 + 1) as usize;
            let s: String = std::iter::repeat_n(c, times).collect();
            if format == "russianUpper" { s.to_uppercase() } else { s }
        }
        "ganada" => "가나다라마바사아자차카타파하".chars().nth(((n.max(1) - 1) % 14) as usize).map(String::from).unwrap_or_default(),
        "chosung" => "ㄱㄴㄷㄹㅁㅂㅅㅇㅈㅊㅋㅌㅍㅎ".chars().nth(((n.max(1) - 1) % 14) as usize).map(String::from).unwrap_or_default(),
        _ => n.to_string(),
    }
}

/// Format a page number according to Word's page number format rules.
/// Word renders `cardinalText` and `ordinalText` in lowercase for page numbers
/// (e.g. "five", "fifth"), whereas list numbering renders them in title case (e.g. "Five", "Fifth").
pub fn format_page_number(n: u32, format: &str) -> String {
    let s = format_list_number(n, format);
    if format == "cardinalText" || format == "ordinalText" {
        s.to_lowercase()
    } else {
        s
    }
}

/// Word's HTML automatic paragraph spacing (`w:beforeAutospacing` / `w:afterAutospacing`): 14 pt = 280 twips (Word 365, #400 G5).
pub const HTML_AUTO_SPACING_EMU: Emu = 280 * 635;

/// Whether `p` is an entirely hidden paragraph (empty or all runs hidden, with a hidden or `w:specVanish` paragraph mark)
/// that takes no room, no borders/shading, and no list counter when `show_hidden` is false (K0188, #400 G6).
/// `w:webHidden` is intentionally excluded (it applies only to Web layout, never print/PDF).
/// The compatibility mode Word lays out a .docx that names none in (no `compatibilityMode`, no `w:compat`, no settings part): Word 2007's, 12 (Windows Word's PDFs,
/// K0192 Phase H8 H8-4; Word 365's `Document.CompatibilityMode` of such files is 12 for all four, Windows Word 16.0.20625, 2026-12-19).
pub const UNNAMED_COMPAT_MODE: u32 = 12;

/// The compatibility mode of a document Word makes new: Word 365's `Documents.Add` gives `CompatibilityMode` 15 (Windows Word 16.0.20625, 2026-12-19),
/// as ibisOffice's own new document (`blank.rs`) names it (K0192 Phase H8 D3).
pub const NEW_DOCUMENT_COMPAT_MODE: u32 = 15;

#[inline]
pub fn is_hidden_paragraph(p: &FlowParagraph, show_hidden: bool) -> bool {
    if !p.mark.spec_vanish && (!p.mark.hidden || show_hidden) {
        return false;
    }
    p.runs.is_empty() || p.runs.iter().all(|r| r.style.hidden)
}

impl FlowParagraph {
    /// Effective space before (`Emu`) considering `w:beforeAutospacing` and `w:doNotUseHTMLParagraphAutoSpacing` (#400 G5).
    /// When HTML autospacing is active, `auto_before` yields 14 pt (`HTML_AUTO_SPACING_EMU`); otherwise `space_before` applies.
    pub fn effective_space_before(&self, no_html_auto: bool) -> Emu {
        if self.auto_before && !no_html_auto { HTML_AUTO_SPACING_EMU } else { self.space_before }
    }

    /// Effective space after (`Emu`) considering `w:afterAutospacing` and `w:doNotUseHTMLParagraphAutoSpacing` (#400 G5).
    pub fn effective_space_after(&self, no_html_auto: bool) -> Emu {
        if self.auto_after && !no_html_auto { HTML_AUTO_SPACING_EMU } else { self.space_after }
    }
}

/// The labels of a document's list items, by paragraph id, counted in
/// reading order (the body with its tables, then header and footer).
pub fn list_labels(doc: &FlowDocument) -> std::collections::HashMap<u32, String> {
    labels_and_chapter_numbers_for(doc, false, true, true, false).0
}

/// Same as [`list_labels`], choosing whether hidden paragraphs (`is_hidden_paragraph`) are shown and counted.
pub fn list_labels_with_hidden(doc: &FlowDocument, show_hidden: bool) -> std::collections::HashMap<u32, String> {
    labels_and_chapter_numbers_for(doc, show_hidden, true, true, false).0
}

/// Fast path for [`list_labels_with_hidden`] when the caller already scanned `doc` and knows whether
/// any hidden paragraphs or text boxes exist.
pub fn list_labels_with_hidden_fast(doc: &FlowDocument, show_hidden: bool, has_hidden: bool, has_text_boxes: bool) -> std::collections::HashMap<u32, String> {
    labels_and_chapter_numbers_for(doc, show_hidden, has_hidden, has_text_boxes, false).0
}

/// Which revision track [`list_labels_for_track`] counts (#400 Wave 5 W5-E2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListCountTrack {
    /// Count every visible paragraph unconditionally.
    All,
    /// Final document numbering: skip paragraphs whose mark is deleted (`Delete` / `MoveFrom`).
    Final,
    /// Original document numbering: skip paragraphs whose mark is inserted (`Insert` / `MoveTo`).
    Original,
}

/// The list label of each list paragraph for a specific revision `track` (#400 Wave 5 W5-E2).
pub fn list_labels_for_track(
    doc: &FlowDocument,
    show_hidden: bool,
    has_hidden: bool,
    has_text_boxes: bool,
    track: ListCountTrack,
) -> std::collections::HashMap<u32, String> {
    match track {
        ListCountTrack::All => count_lists(doc, show_hidden, has_hidden, has_text_boxes, false, None, None).0,
        ListCountTrack::Final => count_lists(doc, show_hidden, has_hidden, has_text_boxes, false, Some(&|p| p.mark_revision.as_ref().is_some_and(|r| r.kind.is_delete())), None).0,
        ListCountTrack::Original => count_lists(doc, show_hidden, has_hidden, has_text_boxes, false, Some(&|p| p.mark_revision.as_ref().is_some_and(|r| r.kind.is_insert())), None).0,
    }
}

/// The list label of each list paragraph, skipping paragraphs for which `skip_para` returns true
/// (#400 Wave 5 W5-E2: Original/Final dual numbering with reviewer visibility).
pub fn list_labels_for_predicate(
    doc: &FlowDocument,
    show_hidden: bool,
    has_hidden: bool,
    has_text_boxes: bool,
    skip_para: &dyn Fn(&FlowParagraph) -> bool,
) -> std::collections::HashMap<u32, String> {
    count_lists(doc, show_hidden, has_hidden, has_text_boxes, false, Some(skip_para), None).0
}

/// The chapter number of each numbered paragraph, as Word puts it before the page number (`w:pgNumType/@w:chapStyle`): the counters of the
/// numbering levels down to the paragraph's own, each in its level's number format (`w:numFmt`), joined with ".". Only the numbers, not the
/// text around them in `w:lvlText` (第1章 gives 1, Chapter 1 gives 1, 第一章 with japaneseCounting gives 一; Word 365, GitHub issue #296).
pub fn chapter_numbers(doc: &FlowDocument) -> std::collections::HashMap<u32, String> {
    labels_and_chapter_numbers_for(doc, false, true, true, true).1
}

/// A numbered paragraph's place in its list: the list, the level, and the count of each level at it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListNumber {
    num_id: u32,
    /// The counters it shares with the other paragraphs of its list.
    pub list: (u32, bool),
    pub level: usize,
    /// 0 for a level not come to.
    pub counters: [u32; 9],
}

impl ListNumber {
    /// Gives `each` the pieces of the text of level `level` (`w:lvlText`) at this place: the characters between the numbers, and the numbers with the level each is of.
    pub fn level_text(&self, numbering: &Numbering, level: usize, each: &mut dyn FnMut(&str, Option<usize>)) {
        let Some(num) = numbering.nums.get(&self.num_id) else { return };
        let levels = LevelsOf::new(numbering, num);
        if let Some(lvl) = levels.level_or_last(level) {
            levels.text(lvl, &self.counters, each);
        }
    }

    /// Whether its own level is a bullet.
    pub fn is_bullet(&self, numbering: &Numbering) -> bool {
        numbering.nums.get(&self.num_id).and_then(|num| LevelsOf::new(numbering, num).level_or_last(self.level)).is_some_and(|l| l.format == "bullet")
    }
}

/// The levels of a list: those of its definition, with what the list has in their place (`w:lvlOverride`).
struct LevelsOf<'a> {
    num: &'a ListInstance,
    abstract_id: u32,
    abs: Option<&'a AbstractList>,
}

impl<'a> LevelsOf<'a> {
    fn new(numbering: &'a Numbering, num: &'a ListInstance) -> Self {
        let abstract_id = numbering.resolve_abstract_id(num.abstract_id).unwrap_or(num.abstract_id);
        Self { num, abstract_id, abs: numbering.abstracts.get(&abstract_id) }
    }

    /// Effective level definition: `w:lvlOverride/w:lvl` overrides `abstractNum/lvl` (K0192 D3-2).
    fn level(&self, l: usize) -> Option<&'a ListLevel> {
        self.num.level_overrides.get(&(l as u32)).or_else(|| self.abs.and_then(|a| a.levels.get(l)))
    }

    fn level_or_last(&self, l: usize) -> Option<&'a ListLevel> {
        self.level(l).or_else(|| self.abs.and_then(|a| a.levels.last()))
    }

    fn start(&self, l: usize) -> u32 {
        self.num.start_overrides.get(&(l as u32)).copied().unwrap_or_else(|| self.level(l).map_or(1, |x| x.start))
    }

    /// The number of level `l` at `counters`, as it is written in the text of level `within`.
    fn number(&self, within: &ListLevel, l: usize, counters: &[u32; 9]) -> String {
        let n = if counters[l] == 0 { self.start(l) } else { counters[l] };
        let format = if within.is_lgl { "decimal" } else { self.level(l).map_or("decimal", |x| x.format.as_str()) };
        format_list_number(n, format)
    }

    fn text(&self, lvl: &ListLevel, counters: &[u32; 9], each: &mut dyn FnMut(&str, Option<usize>)) {
        let text = lvl.text.as_str();
        let (mut from, mut at) = (0, 0);
        while let Some(found) = text[at..].find('%') {
            let percent = at + found;
            at = percent + 1;
            if let Some(d) = text[at..].chars().next().and_then(|d| d.to_digit(10)) {
                if from < percent {
                    each(&text[from..percent], None);
                }
                let l = (d as usize).saturating_sub(1).min(8);
                each(&self.number(lvl, l, counters), Some(l));
                at += 1;
                from = at;
            }
        }
        if from < text.len() {
            each(&text[from..], None);
        }
    }
}

/// Every paragraph in the order the lists are counted, with its place in its list if it is in one (what a cross-reference to a number is made from).
pub fn list_numbers(doc: &FlowDocument) -> Vec<(u32, Option<ListNumber>)> {
    let mut places = Vec::new();
    count_lists(doc, false, true, true, false, None, Some(&mut places));
    places
}

fn labels_and_chapter_numbers_for(
    doc: &FlowDocument,
    show_hidden: bool,
    has_hidden: bool,
    has_text_boxes: bool,
    want_chapters: bool,
) -> (std::collections::HashMap<u32, String>, std::collections::HashMap<u32, String>) {
    count_lists(doc, show_hidden, has_hidden, has_text_boxes, want_chapters, None, None)
}

/// Counts the lists through the document: the labels and the chapter numbers, and in `places` each paragraph's place in its list.
fn count_lists(
    doc: &FlowDocument,
    show_hidden: bool,
    has_hidden: bool,
    has_text_boxes: bool,
    want_chapters: bool,
    skip_para: Option<&dyn Fn(&FlowParagraph) -> bool>,
    mut places: Option<&mut Vec<(u32, Option<ListNumber>)>>,
) -> (std::collections::HashMap<u32, String>, std::collections::HashMap<u32, String>) {
    use std::collections::HashMap;
    let numbering = &doc.styles.numbering;
    if numbering.nums.is_empty() {
        return (HashMap::new(), HashMap::new());
    }
    // Counters per list definition (or per list, when it restarts levels).
    let mut counters: HashMap<(u32, bool), [u32; 9]> = HashMap::new();
    let mut out = HashMap::new();
    let mut chapters = HashMap::new();
    #[allow(clippy::too_many_arguments)]
    // limit-ok: walks a document tree whose nest is kept within MAX_TABLE_NESTING / MAX_PARSE_DEPTH by every reader of a file and by the commands that make one (`container_table_depth`, `valid_groups`)
    fn walk(
        blocks: &[Block],
        show_hidden: bool,
        has_hidden: bool,
        has_text_boxes: bool,
        want_chapters: bool,
        skip_para: Option<&dyn Fn(&FlowParagraph) -> bool>,
        numbering: &Numbering,
        counters: &mut HashMap<(u32, bool), [u32; 9]>,
        out: &mut HashMap<u32, String>,
        chapters: &mut HashMap<u32, String>,
        places: &mut Option<&mut Vec<(u32, Option<ListNumber>)>>,
    ) {
        for b in blocks {
            match b {
                Block::Paragraph(p) => {
                    if let Some(places) = places {
                        places.push((p.id, None));
                    }
                    'own: {
                        let Some(list) = p.list else { break 'own };
                        if has_hidden && is_hidden_paragraph(p, show_hidden) {
                            break 'own;
                        }
                        if skip_para.is_some_and(|f| f(p)) {
                            break 'own;
                        }
                        let Some(num) = numbering.nums.get(&list.num_id) else { break 'own };
                        let levels = LevelsOf::new(numbering, num);
                        let key = if num.start_overrides.is_empty() { (levels.abstract_id, false) } else { (list.num_id, true) };
                        let level = (list.level as usize).min(8);
                        let c = counters.entry(key).or_insert([0; 9]);
                        c[level] = if c[level] == 0 { levels.start(level) } else { c[level] + 1 };
                        for deeper_idx in (level + 1)..9 {
                            let should_reset = match levels.level(deeper_idx).and_then(|x| x.lvl_restart) {
                                None => true,
                                Some(0) => false,
                                Some(v) => (level as u32) < v,
                            };
                            if should_reset {
                                c[deeper_idx] = 0;
                            }
                        }
                        if let Some(place) = places.as_mut().and_then(|places| places.last_mut()) {
                            place.1 = Some(ListNumber { num_id: list.num_id, list: key, level, counters: *c });
                        }
                        let Some(lvl) = levels.level_or_last(level) else { break 'own };
                        let mut text = String::new();
                        levels.text(lvl, c, &mut |piece, _| text.push_str(piece));
                        out.insert(p.id, text);
                        if want_chapters {
                            chapters.insert(p.id, (0..=level).map(|l| levels.number(lvl, l, c)).collect::<Vec<_>>().join("."));
                        }
                    }
                    // The paragraphs of its text boxes are counted after it (they are in the document where the box's anchor is: #402).
                    if has_text_boxes {
                        for inside in p.text_box_blocks() {
                            walk(inside, show_hidden, has_hidden, has_text_boxes, want_chapters, skip_para, numbering, counters, out, chapters, places);
                        }
                    }
                }
                Block::Table(t) => {
                    for row in &t.rows {
                        for cell in &row.cells {
                            // The cell a merge goes on in is not shown: Word does not count its paragraphs.
                            if cell.merge == VerticalMerge::Continue {
                                continue;
                            }
                            walk(&cell.blocks, show_hidden, has_hidden, has_text_boxes, want_chapters, skip_para, numbering, counters, out, chapters, places);
                        }
                    }
                }
            }
        }
    }
    walk(&doc.body, show_hidden, has_hidden, has_text_boxes, want_chapters, skip_para, numbering, &mut counters, &mut out, &mut chapters, &mut places);
    walk(&doc.header, show_hidden, has_hidden, has_text_boxes, want_chapters, skip_para, numbering, &mut counters, &mut out, &mut chapters, &mut places);
    walk(&doc.footer, show_hidden, has_hidden, has_text_boxes, want_chapters, skip_para, numbering, &mut counters, &mut out, &mut chapters, &mut places);
    (out, chapters)
}

impl FlowDocument {
    /// What `CREATEDATE` field `instruction` shows.
    pub fn created_date_text(&self, instruction: &str) -> Option<String> {
        let t = self
            .properties
            .created
            .as_deref()
            .and_then(crate::date_field::parse_iso8601)
            .unwrap_or(crate::date_field::LocalTime { year: 2026, month: 10, day: 8, hour: 0, minute: 0, second: 0, weekday: 4 });
        crate::date_field::date_field_text(instruction, &t)
    }

    /// What `SAVEDATE` field `instruction` shows.
    pub fn saved_date_text(&self, instruction: &str) -> Option<String> {
        let t = self
            .properties
            .modified
            .as_deref()
            .and_then(crate::date_field::parse_iso8601)
            .unwrap_or(crate::date_field::LocalTime { year: 2026, month: 10, day: 8, hour: 0, minute: 0, second: 0, weekday: 4 });
        crate::date_field::date_field_text(instruction, &t)
    }

    /// What `PRINTDATE` field `instruction` shows.
    pub fn print_date_text(&self, instruction: &str) -> Option<String> {
        let t = self
            .properties
            .last_printed
            .as_deref()
            .and_then(crate::date_field::parse_iso8601)
            .unwrap_or(crate::date_field::LocalTime { year: 2026, month: 10, day: 8, hour: 0, minute: 0, second: 0, weekday: 4 });
        crate::date_field::date_field_text(instruction, &t)
    }

    /// What `DOCPROPERTY` field `instruction` shows.
    pub fn doc_property_text(&self, instruction: &str) -> Option<String> {
        let trimmed = instruction.trim();
        let words = crate::flow_command::field_words(trimmed);
        let prop_name = words.get(1).copied().unwrap_or("");
        let name_upper = prop_name.trim_matches('"').to_ascii_uppercase();
        let val = match name_upper.as_str() {
            "TITLE" => self.properties.title.clone().unwrap_or_default(),
            "SUBJECT" => self.properties.subject.clone().unwrap_or_default(),
            "AUTHOR" => self.properties.creator.clone().unwrap_or_else(|| "Author".to_string()),
            "KEYWORDS" => self.properties.keywords.clone().unwrap_or_default(),
            "COMMENTS" => self.properties.description.clone().unwrap_or_default(),
            "LASTSAVEDBY" => self.properties.last_modified_by.clone().unwrap_or_default(),
            "REVISION" => self.properties.revision.clone().unwrap_or_else(|| "1".to_string()),
            "CATEGORY" => self.properties.category.clone().unwrap_or_default(),
            "COMPANY" => self.properties.company.clone().unwrap_or_default(),
            "MANAGER" => self.properties.manager.clone().unwrap_or_default(),
            "CREATETIME" | "CREATED" => return self.created_date_text(instruction).or_else(|| self.properties.created.clone()),
            "LASTSAVETIME" | "LASTSAVED" | "SAVED" => return self.saved_date_text(instruction).or_else(|| self.properties.modified.clone()),
            "LASTPRINTDATE" => return self.print_date_text(instruction).or_else(|| self.properties.last_printed.clone()),
            "PAGES" => "1".to_string(),
            "WORDS" => self.word_count().to_string(),
            "CHARACTERS" => self.character_count().to_string(),
            _ => {
                let raw_name = prop_name.trim_matches('"');
                self.properties
                    .custom
                    .iter()
                    .find(|p| p.name.eq_ignore_ascii_case(raw_name) || p.name == raw_name)
                    .map(|p| match &p.value {
                        CustomPropertyValue::Text(s) => s.clone(),
                        CustomPropertyValue::Number(s) => s.clone(),
                        CustomPropertyValue::Bool(b) => (if *b { "true" } else { "false" }).to_string(),
                        CustomPropertyValue::DateTime(s) => s.clone(),
                    })
                    .unwrap_or_default()
            }
        };
        Some(val)
    }

    pub fn author_text(&self, instruction: &str) -> String {
        let words = crate::flow_command::field_words(instruction);
        if let Some(arg) = words.get(1) {
            if !arg.starts_with('\\') {
                return arg.trim_matches('"').to_string();
            }
        }
        self.properties.creator.clone().unwrap_or_else(|| "Author".to_string())
    }

    pub fn title_text(&self, instruction: &str) -> String {
        let words = crate::flow_command::field_words(instruction);
        if let Some(arg) = words.get(1) {
            if !arg.starts_with('\\') {
                return arg.trim_matches('"').to_string();
            }
        }
        self.properties.title.clone().unwrap_or_else(|| "Title".to_string())
    }

    pub fn subject_text(&self, instruction: &str) -> String {
        let words = crate::flow_command::field_words(instruction);
        if let Some(arg) = words.get(1) {
            if !arg.starts_with('\\') {
                return arg.trim_matches('"').to_string();
            }
        }
        self.properties.subject.clone().unwrap_or_default()
    }

    pub fn comments_text(&self, instruction: &str) -> String {
        let words = crate::flow_command::field_words(instruction);
        if let Some(arg) = words.get(1) {
            if !arg.starts_with('\\') {
                return arg.trim_matches('"').to_string();
            }
        }
        self.properties.description.clone().unwrap_or_default()
    }

    pub fn file_size_text(&self, instruction: &str) -> String {
        crate::field_format::format_filesize(self.file_size.unwrap_or(0), instruction)
    }

    pub fn doc_variable_text(&self, instruction: &str) -> String {
        crate::field_format::format_doc_variable(instruction, &self.doc_variables)
    }

    pub fn user_name_text(&self, instruction: &str) -> String {
        let name = self.properties.creator.as_deref().unwrap_or("ibisOffice");
        crate::field_format::format_user_name(name, instruction)
    }

    pub fn user_initials_text(&self, instruction: &str) -> String {
        let name = self.properties.creator.as_deref().unwrap_or("ibisOffice");
        let inits = crate::field_format::initials_from_name(name);
        crate::field_format::format_user_initials(&inits, instruction)
    }

    pub fn user_address_text(&self, instruction: &str) -> String {
        crate::field_format::format_user_address("", instruction)
    }

    pub fn quote_text(&self, instruction: &str) -> String {
        crate::field_format::format_quote(instruction)
    }

    pub fn symbol_text(&self, instruction: &str) -> String {
        crate::field_format::format_symbol(instruction)
    }

    /// What a `TEMPLATE` field shows for this document.
    pub fn template_text(&self, instruction: &str) -> String {
        crate::field_format::format_template_field(instruction, self.attached_template.as_deref())
    }

    /// What a `HYPERLINK` field shows for this document.
    pub fn hyperlink_text(&self, instruction: &str, current_shown: &str) -> String {
        crate::field_format::format_hyperlink_field(instruction, current_shown)
    }

    /// What an `ADVANCE` field shows for this document (always empty string).
    pub fn advance_text(&self, _instruction: &str) -> String {
        String::new()
    }

    /// What an `ASK` field shows for this document (always empty string).
    pub fn ask_text(&self, _instruction: &str) -> String {
        String::new()
    }

    /// What a `FILLIN` / `FILL-IN` field shows for this document (ECMA-376 Part 1 §17.16.5.24).
    pub fn fillin_text(&self, instruction: &str) -> String {
        crate::field_format::format_fillin(instruction)
    }

    /// What the document-information fields `KEYWORDS`, `LASTSAVEDBY`, `NUMCHARS`, `NUMWORDS` and `REVNUM` show (ECMA-376
    /// Part 1 §17.16.5.35, .36, .44, .45, .53): what `INFO` shows for the same property. `None` for another field.
    pub fn bare_info_text(&self, instruction: &str) -> Option<String> {
        let words = crate::flow_command::field_words(instruction);
        let first = words.first()?.to_ascii_uppercase();
        let property = match first.as_str() {
            "KEYWORDS" | "LASTSAVEDBY" | "NUMCHARS" | "NUMWORDS" => first.as_str(),
            "REVNUM" => "REVISION",
            _ => return None,
        };
        self.info_text(&format!("INFO {property} {}", words[1..].join(" ")))
    }

    /// What an `INFO` field shows for this document (ECMA-376 Part 1 §17.16.5.30).
    pub fn info_text(&self, instruction: &str) -> Option<String> {
        let prop = crate::field_format::parse_info_field(instruction)?;
        let prop_upper = prop.to_ascii_uppercase();
        let words = crate::flow_command::field_words(instruction);
        let new_value = words.get(2).and_then(|w| if !w.starts_with('\\') { Some(w.trim_matches('"').to_string()) } else { None });
        let val = if let Some(nv) = new_value {
            nv
        } else {
            match prop_upper.as_str() {
                "AUTHOR" => self.properties.creator.clone().unwrap_or_else(|| "Author".to_string()),
                "TITLE" => self.properties.title.clone().unwrap_or_else(|| "Title".to_string()),
                "SUBJECT" => self.properties.subject.clone().unwrap_or_default(),
                "COMMENTS" => self.properties.description.clone().unwrap_or_default(),
                "KEYWORDS" => self.properties.keywords.clone().unwrap_or_default(),
                "LASTSAVEDBY" => self.properties.last_modified_by.clone().unwrap_or_default(),
                "REVISION" => self.properties.revision.clone().unwrap_or_else(|| "1".to_string()),
                "CATEGORY" => self.properties.category.clone().unwrap_or_default(),
                "NUMPAGES" | "PAGES" => "1".to_string(),
                "NUMWORDS" | "WORDS" => self.word_count().to_string(),
                "NUMCHARS" | "CHARACTERS" => self.character_count().to_string(),
                "CREATEDATE" | "CREATED" => self.created_date_text(instruction).unwrap_or_else(|| "2026/10/8".to_string()),
                "SAVEDATE" | "SAVED" => self.saved_date_text(instruction).unwrap_or_else(|| "2026/10/8".to_string()),
                "PRINTDATE" => self.print_date_text(instruction).unwrap_or_else(|| "2026/10/8".to_string()),
                "FILENAME" => self.file_name.clone().unwrap_or_else(|| "Document.docx".to_string()),
                "FILESIZE" => self.file_size_text(instruction),
                "TEMPLATE" => self.template_text(instruction),
                _ => self.doc_property_text(&format!("DOCPROPERTY {prop} {instruction}")).unwrap_or_default(),
            }
        };
        Some(crate::field_format::apply_instruction_text_switches(val, instruction))
    }

    /// The words of the body and its tables, the list items' numbers and bullets with them, as Word's 文字カウント counts them (`crate::word_count`): what `NUMWORDS` shows. A field's result is no word
    /// (a field is U+FFFC in a paragraph's text), so `NUMWORDS` leaves out its own: Word 365 shows 3 after "one two three", and 66554 at the start of
    /// `test/benchmark/securities-registration-statement.docx`, its 文字カウント without the field (#295, `tasks/doc/test-design/issue-295.md` 9.2 (G)).
    pub fn word_count(&self) -> usize {
        // limit-ok: walks a document tree whose nest is kept within MAX_TABLE_NESTING / MAX_PARSE_DEPTH by every reader of a file and by the commands that make one
        fn walk(blocks: &[crate::Block], labels: &std::collections::HashMap<u32, String>) -> usize {
            blocks
                .iter()
                .map(|b| match b {
                    crate::Block::Paragraph(p) => {
                        let label = labels.get(&p.id).map_or("", String::as_str);
                        crate::word_count::count_paragraph(&format!("{label}{}", p.text_with_note_marks(true))).words
                    }
                    crate::Block::Table(t) => t.rows.iter().flat_map(|r| &r.cells).map(|c| walk(&c.blocks, labels)).sum(),
                })
                .sum()
        }
        walk(&self.body, &crate::word_count::list_label_prefixes(self))
    }

    /// Count characters across all paragraphs in the document body.
    pub fn character_count(&self) -> usize {
        let mut count = 0;
        for b in &self.body {
            if let crate::Block::Paragraph(p) = b {
                count += p.text().chars().count();
            }
        }
        count
    }

    /// Resolve a `NOTEREF` field instruction to its referenced footnote or endnote number.
    /// ECMA-376 Part 1 §17.16.5.42: `{ NOTEREF bookmark [\f] [\h] [\p] }`
    ///
    /// A bookmark that is on no note gives the first note's number, or 1: for a field being put in. What a saved field shows is [`Self::noteref_number`].
    pub fn noteref_text(&self, instruction: &str) -> Option<String> {
        self.noteref_number(instruction).or_else(|| {
            if !instruction.trim_start().to_ascii_uppercase().starts_with("NOTEREF") {
                None
            } else if !self.footnotes.is_empty() {
                Some(self.page.footnotes.format.number(self.page.footnotes.start))
            } else if !self.endnotes.is_empty() {
                Some(self.page.endnotes.format.number(self.page.endnotes.start))
            } else {
                Some("1".to_string())
            }
        })
    }

    /// [`Self::noteref_text`], or `None` where the bookmark is on no note or a switch is not known: the field keeps what it shows.
    pub fn noteref_number(&self, instruction: &str) -> Option<String> {
        if crate::paragraph_number::ReferenceSwitches::read(instruction).unknown {
            return None;
        }
        let words = crate::flow_command::field_words(instruction);
        let first = words.first()?.to_ascii_uppercase();
        if first != "NOTEREF" {
            return None;
        }
        let bookmark = words.get(1)?.trim_matches('"');
        let has_p = words.iter().any(|&w| w.eq_ignore_ascii_case("\\p"));

        if has_p {
            // Relative position switch: defaults to "上" / "above"
            return Some("上".to_string());
        }

        // 1. Search in footnotes
        for (i, note) in self.footnotes.iter().enumerate() {
            let note_num = self.page.footnotes.start.saturating_add(i as u32);
            for b in &note.blocks {
                if let crate::Block::Paragraph(p) = b {
                    if p.bookmarks.iter().any(|bm| bm.eq_ignore_ascii_case(bookmark)) {
                        return Some(self.page.footnotes.format.number(note_num));
                    }
                }
            }
        }

        // 2. Search in endnotes
        for (i, note) in self.endnotes.iter().enumerate() {
            let note_num = self.page.endnotes.start.saturating_add(i as u32);
            for b in &note.blocks {
                if let crate::Block::Paragraph(p) = b {
                    if p.bookmarks.iter().any(|bm| bm.eq_ignore_ascii_case(bookmark)) {
                        return Some(self.page.endnotes.format.number(note_num));
                    }
                }
            }
        }

        // 3. Search in body paragraphs for the bookmark and check for NoteRef runs
        for b in &self.body {
            if let crate::Block::Paragraph(p) = b {
                if p.bookmarks.iter().any(|bm| bm.eq_ignore_ascii_case(bookmark)) {
                    // Check if this paragraph contains a NoteRef run
                    for r in &p.runs {
                        if let FlowRunKind::NoteRef { endnote, id } = &r.kind {
                            if *endnote {
                                if let Some(idx) = self.endnotes.iter().position(|n| n.id == *id) {
                                    let num = self.page.endnotes.start.saturating_add(idx as u32);
                                    return Some(self.page.endnotes.format.number(num));
                                }
                            } else {
                                if let Some(idx) = self.footnotes.iter().position(|n| n.id == *id) {
                                    let num = self.page.footnotes.start.saturating_add(idx as u32);
                                    return Some(self.page.footnotes.format.number(num));
                                }
                            }
                        }
                    }
                }
            }
        }

        None
    }

    /// Resolve a `STYLEREF` field instruction to the text or paragraph number
    /// of the nearest paragraph formatted with the specified style.
    /// ECMA-376 Part 1 §17.16.5.56: `{ STYLEREF style-identifier [\l] [\n] [\p] [\r] [\t] [\w] }`
    pub fn styleref_text(&self, instruction: &str) -> Option<String> {
        self.styleref_text_at(instruction, None)
    }

    /// [`FlowDocument::styleref_text`] for a field in paragraph `anchor` of the body: the nearest paragraph of the style
    /// before it (itself included), else after it (Word's STYLEREF in the body text). The field is taken to be at the paragraph's end: see
    /// [`FlowDocument::styleref_text_at_run`].
    pub fn styleref_text_at(&self, instruction: &str, anchor: Option<u32>) -> Option<String> {
        self.styleref_text_in(instruction, anchor.map(|a| (a, usize::MAX)), None)
    }

    /// [`FlowDocument::styleref_text_at`] for a field that is run `run` of paragraph `anchor`. In the body Word looks from the field back to the start, then on
    /// from it to the end, `\l` or not, and a character style's text is the nearest group of its runs: the last before the field (in the field's paragraph, then
    /// in each before it), else the first after it (Windows Word 16.0.20625's PDFs of `test/fixtures/k0192-0814/bsref-*.docx`, 2026-12-19, the fields with a
    /// saved result and without: two groups in a paragraph before the field show the second, a group before the field in its paragraph shows it, `\l` the same).
    pub fn styleref_text_at_run(&self, instruction: &str, anchor: u32, run: usize) -> Option<String> {
        self.styleref_text_in(instruction, Some((anchor, run)), None)
    }

    /// [`FlowDocument::styleref_text`] for a field in a page's header or footer, `page` the body's paragraphs on the page in their order: the first paragraph
    /// (with `\l` the last) of the style on the page, else the nearest before the page, else the nearest after it. A character style's text is its first (`\l`:
    /// last) run of the style in the paragraph, with the runs of the style next to it (Windows Word 16.0.20625's PDFs of
    /// `test/fixtures/k0192-0814/styleref-hdr-*`, 2026-12-19: a paragraph style and a character style, on a page with none, one or two of them).
    pub fn styleref_text_on_page(&self, instruction: &str, page: &[u32]) -> Option<String> {
        self.styleref_text_in(instruction, None, Some(page))
    }

    fn styleref_text_in(&self, instruction: &str, anchor: Option<(u32, usize)>, page: Option<&[u32]>) -> Option<String> {
        let mut words = Vec::new();
        let mut chars = instruction.chars().peekable();
        while let Some(&c) = chars.peek() {
            if c.is_whitespace() {
                chars.next();
                continue;
            }
            if c == '"' {
                chars.next();
                let mut s = String::new();
                while let Some(&ch) = chars.peek() {
                    chars.next();
                    if ch == '"' {
                        break;
                    }
                    s.push(ch);
                }
                words.push(s);
            } else {
                let mut s = String::new();
                while let Some(&ch) = chars.peek() {
                    if ch.is_whitespace() {
                        break;
                    }
                    chars.next();
                    s.push(ch);
                }
                words.push(s);
            }
        }
        let first = words.first()?.to_ascii_uppercase();
        if first != "STYLEREF" {
            return None;
        }
        let switches = crate::paragraph_number::ReferenceSwitches::read(instruction);
        if switches.unknown {
            return None;
        }
        let target_style = switches.target.as_str();
        let has_l = switches.last;
        if switches.position && switches.number.is_none() {
            return Some("上".to_string());
        }

        let norm = |s: &str| s.chars().filter(|c| !c.is_whitespace() && *c != '_' && *c != '-').collect::<String>().to_lowercase();
        let target_norm = norm(target_style);

        let matches_style = |p_style: &str| -> bool {
            if p_style.eq_ignore_ascii_case(target_style) {
                return true;
            }
            let p_norm = norm(p_style);
            if p_norm == target_norm {
                return true;
            }
            for s in self.styles.chain(p_style) {
                if s.name.eq_ignore_ascii_case(target_style) {
                    return true;
                }
                let s_norm = norm(&s.name);
                if s_norm == target_norm {
                    return true;
                }
                if target_norm == "1" && (s_norm == "heading1" || s_norm == "見出し1") {
                    return true;
                }
                if target_norm == "2" && (s_norm == "heading2" || s_norm == "見出し2") {
                    return true;
                }
                if target_norm == "3" && (s_norm == "heading3" || s_norm == "見出し3") {
                    return true;
                }
                if (target_norm == "heading1" && s_norm == "見出し1") || (target_norm == "見出し1" && s_norm == "heading1") {
                    return true;
                }
                if (target_norm == "heading2" && s_norm == "見出し2") || (target_norm == "見出し2" && s_norm == "heading2") {
                    return true;
                }
                if (target_norm == "heading3" && s_norm == "見出し3") || (target_norm == "見出し3" && s_norm == "heading3") {
                    return true;
                }
                if (target_norm == "title" && s_norm == "タイトル") || (target_norm == "タイトル" && s_norm == "title") {
                    return true;
                }
            }
            if target_norm == "1" && (p_norm == "heading1" || p_norm == "見出し1") {
                return true;
            }
            if target_norm == "2" && (p_norm == "heading2" || p_norm == "見出し2") {
                return true;
            }
            if target_norm == "3" && (p_norm == "heading3" || p_norm == "見出し3") {
                return true;
            }
            if (target_norm == "heading1" && p_norm == "見出し1") || (target_norm == "見出し1" && p_norm == "heading1") {
                return true;
            }
            if (target_norm == "heading2" && p_norm == "見出し2") || (target_norm == "見出し2" && p_norm == "heading2") {
                return true;
            }
            if (target_norm == "heading3" && p_norm == "見出し3") || (target_norm == "見出し3" && p_norm == "heading3") {
                return true;
            }
            if (target_norm == "title" && p_norm == "タイトル") || (target_norm == "タイトル" && p_norm == "title") {
                return true;
            }
            false
        };

        // limit-ok: walks a document tree whose nest is kept within MAX_TABLE_NESTING / MAX_PARSE_DEPTH by every reader of a file and by the commands that make one (`container_table_depth`, `valid_groups`)
        fn collect_blocks<'a>(blocks: &'a [crate::Block], rev: bool, ps: &mut Vec<&'a FlowParagraph>) {
            let iter: Box<dyn Iterator<Item = &'a crate::Block>> = if rev {
                Box::new(blocks.iter().rev())
            } else {
                Box::new(blocks.iter())
            };
            for b in iter {
                match b {
                    crate::Block::Paragraph(p) => ps.push(p),
                    crate::Block::Table(t) => {
                        let rows: Box<dyn Iterator<Item = &FlowRow>> = if rev { Box::new(t.rows.iter().rev()) } else { Box::new(t.rows.iter()) };
                        for row in rows {
                            let cells: Box<dyn Iterator<Item = &FlowCell>> = if rev { Box::new(row.cells.iter().rev()) } else { Box::new(row.cells.iter()) };
                            for cell in cells {
                                collect_blocks(&cell.blocks, rev, ps);
                            }
                        }
                    }
                }
            }
        }

        // Which of a paragraph's groups of runs of a character style is taken: the first, the last, the last of those before run `n`, the first of those after it.
        #[derive(Clone, Copy)]
        enum Pick {
            First,
            Last,
            Before(usize),
            After(usize),
        }
        let mut ps: Vec<&FlowParagraph> = Vec::new();
        // (In document order for a page and in the body, `\l` or not.)
        collect_blocks(&self.body, page.is_none() && anchor.is_none() && has_l, &mut ps);
        let pick = if has_l { Pick::Last } else { Pick::First };
        let mut order: Vec<(&FlowParagraph, Pick)> = ps.iter().map(|p| (*p, pick)).collect();
        if let Some(page) = page.filter(|page| !page.is_empty()) {
            // The page's paragraphs (the last first with `\l`), then back from the page's first to the start, then on from its last to the end.
            let on: std::collections::HashSet<u32> = page.iter().copied().collect();
            let first = ps.iter().position(|p| p.id == page[0]);
            let last = ps.iter().rposition(|p| page.last().is_some_and(|l| *l == p.id));
            if let (Some(first), Some(last)) = (first, last) {
                let mut on_page: Vec<&FlowParagraph> = ps.iter().filter(|p| on.contains(&p.id)).copied().collect();
                if has_l {
                    on_page.reverse();
                }
                order = on_page.into_iter().map(|p| (p, pick)).collect();
                order.extend(ps[..first].iter().rev().map(|p| (*p, pick)));
                order.extend(ps[last + 1..].iter().map(|p| (*p, pick)));
            }
        } else if let Some((anchor, run)) = anchor && let Some(at) = ps.iter().position(|p| p.id == anchor) {
            // From the field back to the start (the nearest group of each paragraph, the last), then on from it to the end (the first).
            order = vec![(ps[at], Pick::Before(run))];
            order.extend(ps[..at].iter().rev().map(|p| (*p, Pick::Last)));
            order.push((ps[at], Pick::After(run)));
            order.extend(ps[at + 1..].iter().map(|p| (*p, Pick::First)));
        }

        for (p, pick) in order {
            // (The field's own paragraph once, as it is looked at back from the field.)
            let matched = !matches!(pick, Pick::After(_)) && p.style.as_deref().is_some_and(matches_style);
            if matched {
                if let Some(extent) = switches.number {
                    let number = crate::paragraph_number::ParagraphNumbers::of(self).text(p.id, anchor.map(|a| a.0), extent, switches.plain)?;
                    return Some(if switches.position { format!("{number} 上") } else { number });
                }
                let text = p.text();
                return Some(text);
            }
            // A character style: a group of the runs of it next to each other in the paragraph.
            if switches.number.is_none() {
                // (Each group's text and its first and last runs.)
                let mut groups: Vec<(String, usize, usize)> = Vec::new();
                let mut open = false;
                for (i, run) in p.runs.iter().enumerate() {
                    let of_style = run.char_style.as_deref().is_some_and(matches_style);
                    if of_style {
                        if !open {
                            groups.push((String::new(), i, i));
                            open = true;
                        }
                        let group = groups.last_mut().expect("a group");
                        group.2 = i;
                        if let FlowRunKind::Text(t) = &run.kind {
                            group.0.push_str(t);
                        }
                    } else {
                        open = false;
                    }
                }
                let group = match pick {
                    Pick::First => groups.into_iter().next(),
                    Pick::Last => groups.pop(),
                    Pick::Before(n) => groups.into_iter().filter(|g| g.2 < n).last(),
                    Pick::After(n) => groups.into_iter().find(|g| g.1 > n && n != usize::MAX),
                };
                if let Some((text, ..)) = group {
                    return Some(text);
                }
            }
        }

        None
    }
}


/// The prompt a text content control shows when it has no content and its
/// document does not give one (`w:placeholder`'s building block is not read).
pub const DEFAULT_CONTROL_PROMPT: &str = "クリックまたはタップしてテキストを入力してください。"; // i18n-ok（Word の既定の案内文）

/// Word 標準の画像コンテンツ コントロールの初期プレースホルダー PNG 画像 (120×90 ピクセル、4:3 比率)。
pub const DEFAULT_PICTURE_CONTROL_PLACEHOLDER_PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x78, 0x00, 0x00, 0x00, 0x5a, 0x08, 0x02, 0x00, 0x00, 0x00, 0xfc, 0x62, 0x05,
    0xb8, 0x00, 0x00, 0x01, 0x3d, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0xed, 0xdb, 0x31, 0x0e, 0xc2,
    0x20, 0x18, 0x80, 0xd1, 0xde, 0x7f, 0xe8, 0xe2, 0x3d, 0x3a, 0x38, 0x79, 0x8d, 0x2e, 0xde, 0xa0,
    0x0e, 0x9d, 0x1b, 0x67, 0x9b, 0x34, 0x71, 0xd0, 0x68, 0x0a, 0x08, 0xa2, 0xbc, 0xe4, 0x73, 0x75,
    0x78, 0x31, 0x04, 0x7e, 0xa4, 0x1b, 0xc7, 0xb3, 0x0a, 0xd4, 0xad, 0x9f, 0x65, 0xb9, 0x2a, 0x6b,
    0xa0, 0x41, 0x83, 0x16, 0x68, 0xd0, 0xa0, 0x41, 0x83, 0x06, 0x2d, 0xd0, 0xa0, 0x41, 0x83, 0x06,
    0x0d, 0x5a, 0xa0, 0x41, 0x83, 0x06, 0x0d, 0x1a, 0xb4, 0x40, 0x83, 0x06, 0x0d, 0x1a, 0x34, 0x68,
    0xd5, 0x0c, 0xdd, 0xf7, 0x87, 0x3a, 0xfb, 0x43, 0xe8, 0x69, 0x9a, 0x6b, 0x0b, 0x34, 0x68, 0xd0,
    0xa0, 0x41, 0x83, 0x06, 0x0d, 0x1a, 0x74, 0x16, 0xe8, 0xcb, 0xa9, 0xdb, 0x02, 0x9d, 0x11, 0xfa,
    0xae, 0x5c, 0xde, 0xba, 0x21, 0xe8, 0x07, 0xe5, 0xc2, 0xd6, 0xa0, 0x41, 0x83, 0xb6, 0x46, 0x83,
    0xb6, 0xeb, 0xb0, 0x8f, 0x06, 0x0d, 0x1a, 0x34, 0x68, 0xd0, 0xa0, 0x7f, 0xe3, 0xce, 0x70, 0x18,
    0x8e, 0x99, 0x02, 0x5d, 0xc2, 0xda, 0x2f, 0xba, 0x84, 0xb5, 0xa5, 0xa3, 0x84, 0xb5, 0x35, 0x1a,
    0x74, 0x35, 0x7f, 0xa0, 0xf9, 0xa0, 0x32, 0xe8, 0x8c, 0xd6, 0xad, 0xec, 0xa3, 0xbf, 0x6b, 0xdd,
    0xd6, 0x81, 0x05, 0x74, 0xb9, 0x93, 0x61, 0x3a, 0xf4, 0xfa, 0x25, 0xe9, 0xca, 0x4d, 0x1c, 0xc1,
    0x13, 0x95, 0xb7, 0x12, 0x95, 0x5b, 0x99, 0x75, 0x24, 0x2a, 0xef, 0xb7, 0x36, 0x54, 0x9a, 0x13,
    0x95, 0x41, 0x07, 0x4c, 0xef, 0x52, 0x94, 0xf7, 0x58, 0x1b, 0x93, 0x86, 0x59, 0xbf, 0xf7, 0x8a,
    0x53, 0x6e, 0x71, 0x1e, 0x9d, 0xa2, 0xfc, 0xca, 0xda, 0xe0, 0x3f, 0xcc, 0x7a, 0xe7, 0x08, 0x1f,
    0x74, 0xc0, 0x0d, 0x4b, 0xb4, 0xf2, 0xb3, 0xb5, 0xab, 0xac, 0x00, 0xeb, 0x88, 0xab, 0xa9, 0x20,
    0xe5, 0xd6, 0xef, 0x0c, 0xa3, 0x95, 0xdd, 0x19, 0x7a, 0x67, 0xe8, 0xe5, 0xac, 0x27, 0xca, 0xa0,
    0x05, 0x1a, 0x34, 0x68, 0xd0, 0xa0, 0x41, 0x0b, 0x34, 0x68, 0xd0, 0xa0, 0x41, 0x83, 0x16, 0x68,
    0xd0, 0xa0, 0x41, 0x83, 0x06, 0x2d, 0xd0, 0xa0, 0x41, 0x83, 0x06, 0x0d, 0x5a, 0x31, 0xd0, 0x2a,
    0xd0, 0x0d, 0x2a, 0x3f, 0x0c, 0xf3, 0xd4, 0x1a, 0x9b, 0xad, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

/// 画像コンテンツ コントロールの既定の幅 (120 pt = 1,524,000 EMU)。
pub const DEFAULT_PICTURE_CONTROL_WIDTH_EMU: i64 = 1_524_000;
/// 画像コンテンツ コントロールの既定の高さ (90 pt = 1,143,000 EMU)。
pub const DEFAULT_PICTURE_CONTROL_HEIGHT_EMU: i64 = 1_143_000;

/// Word 標準の文書パーツ ギャラリー コンテンツ コントロールの初期プレースホルダー案内文。
pub const DEFAULT_BUILDING_BLOCK_GALLERY_PROMPT: &str = "ここをクリックまたはタップして、文書パーツ ギャラリーの項目を挿入します。"; // i18n-ok（Word の既定の案内文）
/// 文書パーツ ギャラリーの既定のギャラリー名。
pub const DEFAULT_BUILDING_BLOCK_GALLERY_NAME: &str = "Custom";
/// 文書パーツ ギャラリーの既定のカテゴリ名。
pub const DEFAULT_BUILDING_BLOCK_GALLERY_CATEGORY: &str = "General";

/// Word 標準の繰返しセクション コンテンツ コントロールの既定のセクション名。
pub const DEFAULT_REPEATING_SECTION_TITLE: &str = "セクション";
/// Word 標準の繰返しセクション コンテンツ コントロールの初期項目案内文。
pub const DEFAULT_REPEATING_SECTION_ITEM_PROMPT: &str = "ここをクリックまたはタップして、セクションの内容を入力します。"; // i18n-ok（Word の既定の案内文）

/// Word 標準のグループ化コンテンツ コントロールの初期プレースホルダー案内文。
pub const DEFAULT_GROUP_PROMPT: &str = "ここをクリックまたはタップして、グループ化されたテキストを入力します。"; // i18n-ok（Word の既定の案内文）


/// A typeface of a document's font table (`w:font` of `word/fontTable.xml`, ECMA-376 Part 1 §17.8.3.9).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FontTableEntry {
    /// `w:altName`: the name of the typeface to use when this one is not installed. The value is one name, commas and all, as Word reads it (a value of two names
    /// that commas part names no typeface: `ibis_formats`' reader, K0192); one at the most from a .docx, more from a format that lists them.
    pub alt_names: Vec<String>,
    /// `w:charset` (a hexadecimal byte, §17.8.3.1; 0x80 is Shift-JIS).
    pub charset: Option<u8>,
    /// `w:family` (`roman`, `swiss`, `modern`, `script`, `decorative`, `auto`), or empty.
    pub family: String,
    /// `w:pitch` (`fixed`, `variable`, `default`), or empty.
    pub pitch: String,
    /// `w:panose1` (ten bytes as hex), or empty.
    pub panose: String,
    /// `w:sig/@w:csb0`: the first 32 bits of the typeface's code page ranges (`OS/2` ulCodePageRange1; bit 17 is Japanese), when the font table has them.
    pub csb0: Option<u32>,
}

#[cfg(test)]
mod genko_tests {
    use super::*;

    /// #326 T01: `GenkoPaper::parts()` distinguishes opaque inter-line gap strips (`fill_gap == true`)
    /// from transparent character strips and the outer frame (`fill_gap == false`) across grid sizes,
    /// orientations, non-grid styles, and the `gap <= 0` boundary.
    #[test]
    fn genko_grid_parts_mark_gap_strips_opaque() {
        let cases = [
            (20, 20, true, 8_573_000_i64, 5_731_000_i64),
            (20, 20, false, 5_731_000, 8_573_000),
            (20, 10, false, 5_731_000, 8_573_000),
            (20, 25, false, 5_731_000, 8_573_000),
            (24, 24, true, 8_573_000, 5_731_000),
        ];
        for (chars, lines, vertical, w, h) in cases {
            let g = GenkoPaper { style: GenkoStyle::Grid, chars, lines, color: GenkoPaper::DEFAULT_COLOR, paper: "A4".into() };
            let parts = g.parts(w, h, vertical);
            let n = chars as usize;
            let m = lines as usize;
            assert_eq!(parts.len(), n + (m + 1) + 1, "({chars}x{lines}, vertical={vertical})");
            for (i, p) in parts.iter().enumerate() {
                match *p {
                    GenkoPart::Rect { w: pw, h: ph, thick, fill_gap, .. } => {
                        assert!(pw > 0 && ph > 0, "positive extent at {i}: {pw}x{ph}");
                        if i < n {
                            assert!(!thick && !fill_gap, "char strip {i} must be transparent 0.5pt");
                        } else if i < n + m + 1 {
                            assert!(!thick && fill_gap, "gap strip {i} must be opaque 0.5pt");
                        } else {
                            assert!(thick && !fill_gap, "outer frame must be transparent 1pt");
                        }
                    }
                    GenkoPart::Line { .. } => panic!("Grid must not emit Line"),
                }
            }
        }

        let ul = GenkoPaper { style: GenkoStyle::Underline, chars: 20, lines: 10, color: GenkoPaper::DEFAULT_COLOR, paper: "A4".into() };
        let ul_parts = ul.parts(5_731_000, 8_573_000, false);
        assert_eq!(ul_parts.len(), 11);
        assert!(matches!(ul_parts.last(), Some(GenkoPart::Rect { thick: true, fill_gap: false, .. })));

        let fr = GenkoPaper { style: GenkoStyle::Frame, chars: 20, lines: 20, color: GenkoPaper::DEFAULT_COLOR, paper: "A4".into() };
        let fr_parts = fr.parts(5_731_000, 8_573_000, false);
        assert_eq!(fr_parts.len(), 1);
        assert!(matches!(fr_parts[0], GenkoPart::Rect { thick: true, fill_gap: false, .. }));

        // Boundary `gap <= 0` (10 chars x 20 lines horizontal: char_pitch > line_pitch -> 0 gap strips, no negative rect).
        let no_gap = GenkoPaper { style: GenkoStyle::Grid, chars: 10, lines: 20, color: GenkoPaper::DEFAULT_COLOR, paper: "A4".into() };
        let ng_parts = no_gap.parts(5_731_000, 8_573_000, false);
        assert_eq!(ng_parts.len(), 10 + 1);
        assert!(ng_parts.iter().all(|p| matches!(*p, GenkoPart::Rect { w, h, fill_gap: false, .. } if w > 0 && h > 0)));
    }
}
