// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Unified Pure-Rust document accessibility linter (#417, WCAG 2.1 AA / JIS X 8341-3:2016).
//!
//! Single source of truth for accessibility rules, severities, WCAG 2.1 contrast calculation,
//! placeholder alt-text detection, ambiguous/raw/color-only link detection, table/heading/metadata
//! checks across all three document formats (DOCX, XLSX, PPTX) and MCP tools.

use std::collections::HashMap;

use ibis_doc_model::flow::FlowThemeColor;
use ibis_doc_model::sheet::ThemeColor as SheetThemeColor;
use ibis_doc_model::sheet_calc::sheet_of_slide;
use ibis_doc_model::theme_color::{ThemeRef, ThemeSlot};
use ibis_doc_model::{
    Block, Fill, FlowDocument, FlowPos, FlowRunKind, Presentation, Rgb, Shape, ShapeId, ShapeKind,
    Slide, SlideId, VerticalMerge,
};

/// Single unified severity enum shared across DOCX, XLSX, PPTX panels and MCP tools (#417 L4 / T17).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AccessibilitySeverity {
    Error,
    Warning,
    Notice,
}

impl AccessibilitySeverity {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Notice => "notice",
        }
    }

    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::Error => "a11y.severity.error",
            Self::Warning => "a11y.severity.warning",
            Self::Notice => "a11y.severity.notice",
        }
    }
}

/// Single unified accessibility rule catalog shared across all 3 screens and MCP (#417 L1 / L4 / T17).
#[repr(usize)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AccessibilityRuleId {
    MissingAltText,
    PlaceholderAltText,
    MissingH1,
    SkippedHeadingLevel,
    MissingSlideTitle,
    DuplicateSlideTitle,
    DefaultSheetName,
    AmbiguousLinkText,
    RawUrlLink,
    ColorOnlyLink,
    MissingTableHeader,
    ComplexTable,
    InsufficientContrast,
    InsufficientNonTextContrast,
    ConsecutiveEmptyParagraphs,
    MissingDocumentTitle,
    MissingDocumentLanguage,
    MissingMediaCaptions,
    CheckReadingOrder,
}

/// Static specification of one accessibility rule.
#[derive(Clone, Copy, Debug)]
pub struct RuleSpec {
    pub rule: AccessibilityRuleId,
    pub id: &'static str,
    pub severity: AccessibilitySeverity,
    pub wcag: &'static str,
    pub title_key: &'static str,
    pub desc_key: &'static str,
    pub en_title: &'static str,
    pub en_desc: &'static str,
}

/// The single rule table for DOCX, XLSX, PPTX and MCP (#417 T17).
pub const RULE_SPECS: &[RuleSpec] = &[
    RuleSpec {
        rule: AccessibilityRuleId::MissingAltText,
        id: "a11y.missing-alt-text",
        severity: AccessibilitySeverity::Error,
        wcag: "1.1.1",
        title_key: "a11y.rule.missing-alt-text.title",
        desc_key: "a11y.rule.missing-alt-text.desc",
        en_title: "Missing alternative text",
        en_desc: "Add alternative text or mark this object as decorative so screen readers can convey its purpose.",
    },
    RuleSpec {
        rule: AccessibilityRuleId::PlaceholderAltText,
        id: "a11y.placeholder-alt-text",
        severity: AccessibilitySeverity::Warning,
        wcag: "1.1.1",
        title_key: "a11y.rule.placeholder-alt-text.title",
        desc_key: "a11y.rule.placeholder-alt-text.desc",
        en_title: "Placeholder alternative text",
        en_desc: "Replace file names or generic numbered labels with meaningful alternative text.",
    },
    RuleSpec {
        rule: AccessibilityRuleId::MissingH1,
        id: "a11y.missing-h1",
        severity: AccessibilitySeverity::Warning,
        wcag: "1.3.1",
        title_key: "a11y.rule.missing-h1.title",
        desc_key: "a11y.rule.missing-h1.desc",
        en_title: "Document starts without Heading 1",
        en_desc: "Start the document heading hierarchy with Heading 1 before using lower heading levels.",
    },
    RuleSpec {
        rule: AccessibilityRuleId::SkippedHeadingLevel,
        id: "a11y.skipped-heading-level",
        severity: AccessibilitySeverity::Warning,
        wcag: "1.3.1",
        title_key: "a11y.rule.skipped-heading-level.title",
        desc_key: "a11y.rule.skipped-heading-level.desc",
        en_title: "Skipped heading level",
        en_desc: "Use sequential heading levels without skipping levels (for example, Heading 1 followed by Heading 2).",
    },
    RuleSpec {
        rule: AccessibilityRuleId::MissingSlideTitle,
        id: "a11y.missing-slide-title",
        severity: AccessibilitySeverity::Error,
        wcag: "2.4.2",
        title_key: "a11y.rule.missing-slide-title.title",
        desc_key: "a11y.rule.missing-slide-title.desc",
        en_title: "Missing slide title",
        en_desc: "Give each slide a title so screen reader users can navigate slides.",
    },
    RuleSpec {
        rule: AccessibilityRuleId::DuplicateSlideTitle,
        id: "a11y.duplicate-slide-title",
        severity: AccessibilitySeverity::Warning,
        wcag: "2.4.2",
        title_key: "a11y.rule.duplicate-slide-title.title",
        desc_key: "a11y.rule.duplicate-slide-title.desc",
        en_title: "Duplicate slide title",
        en_desc: "Give each slide a unique title so screen reader users can distinguish slides.",
    },
    RuleSpec {
        rule: AccessibilityRuleId::DefaultSheetName,
        id: "a11y.default-sheet-name",
        severity: AccessibilitySeverity::Warning,
        wcag: "2.4.2",
        title_key: "a11y.rule.default-sheet-name.title",
        desc_key: "a11y.rule.default-sheet-name.desc",
        en_title: "Default sheet name",
        en_desc: "Rename the worksheet to a descriptive name that explains its contents.",
    },
    RuleSpec {
        rule: AccessibilityRuleId::AmbiguousLinkText,
        id: "a11y.ambiguous-link-text",
        severity: AccessibilitySeverity::Notice,
        wcag: "2.4.4",
        title_key: "a11y.rule.ambiguous-link-text.title",
        desc_key: "a11y.rule.ambiguous-link-text.desc",
        en_title: "Ambiguous link text",
        en_desc: "Use descriptive link text that explains the destination instead of generic phrases.",
    },
    RuleSpec {
        rule: AccessibilityRuleId::RawUrlLink,
        id: "a11y.raw-url-link",
        severity: AccessibilitySeverity::Notice,
        wcag: "2.4.4",
        title_key: "a11y.rule.raw-url-link.title",
        desc_key: "a11y.rule.raw-url-link.desc",
        en_title: "Raw URL as link text",
        en_desc: "Replace raw URL text with a meaningful description of the link destination.",
    },
    RuleSpec {
        rule: AccessibilityRuleId::ColorOnlyLink,
        id: "a11y.color-only-link",
        severity: AccessibilitySeverity::Notice,
        wcag: "1.4.1",
        title_key: "a11y.rule.color-only-link.title",
        desc_key: "a11y.rule.color-only-link.desc",
        en_title: "Link relies on color alone",
        en_desc: "Add an underline or another non-color visual cue to distinguish the hyperlink.",
    },
    RuleSpec {
        rule: AccessibilityRuleId::MissingTableHeader,
        id: "a11y.missing-table-header",
        severity: AccessibilitySeverity::Warning,
        wcag: "1.3.1",
        title_key: "a11y.rule.missing-table-header.title",
        desc_key: "a11y.rule.missing-table-header.desc",
        en_title: "Table has no header row",
        en_desc: "Mark the first row as a header row so screen readers can announce column headers.",
    },
    RuleSpec {
        rule: AccessibilityRuleId::ComplexTable,
        id: "a11y.complex-table",
        severity: AccessibilitySeverity::Warning,
        wcag: "1.3.1",
        title_key: "a11y.rule.complex-table.title",
        desc_key: "a11y.rule.complex-table.desc",
        en_title: "Complex table structure",
        en_desc: "Avoid merged cells or nested tables so screen readers can follow row and column order.",
    },
    RuleSpec {
        rule: AccessibilityRuleId::InsufficientContrast,
        id: "a11y.insufficient-contrast",
        severity: AccessibilitySeverity::Warning,
        wcag: "1.4.3",
        title_key: "a11y.rule.insufficient-contrast.title",
        desc_key: "a11y.rule.insufficient-contrast.desc",
        en_title: "Insufficient text contrast",
        en_desc: "Increase contrast between text and background (at least 4.5:1 for normal text, 3.0:1 for large text).",
    },
    RuleSpec {
        rule: AccessibilityRuleId::InsufficientNonTextContrast,
        id: "a11y.insufficient-non-text-contrast",
        severity: AccessibilitySeverity::Warning,
        wcag: "1.4.11",
        title_key: "a11y.rule.insufficient-non-text-contrast.title",
        desc_key: "a11y.rule.insufficient-non-text-contrast.desc",
        en_title: "Insufficient graphic or border contrast",
        en_desc: "Increase contrast of graphical borders or strokes against the background to at least 3.0:1.",
    },
    RuleSpec {
        rule: AccessibilityRuleId::ConsecutiveEmptyParagraphs,
        id: "a11y.consecutive-empty-paragraphs",
        severity: AccessibilitySeverity::Notice,
        wcag: "1.3.1",
        title_key: "a11y.rule.consecutive-empty-paragraphs.title",
        desc_key: "a11y.rule.consecutive-empty-paragraphs.desc",
        en_title: "Consecutive empty paragraphs",
        en_desc: "Use paragraph spacing instead of multiple empty paragraphs for visual whitespace.",
    },
    RuleSpec {
        rule: AccessibilityRuleId::MissingDocumentTitle,
        id: "a11y.missing-document-title",
        severity: AccessibilitySeverity::Warning,
        wcag: "2.4.2",
        title_key: "a11y.rule.missing-document-title.title",
        desc_key: "a11y.rule.missing-document-title.desc",
        en_title: "Missing document title",
        en_desc: "Set a document title in document properties so assistive technology can identify the document.",
    },
    RuleSpec {
        rule: AccessibilityRuleId::MissingDocumentLanguage,
        id: "a11y.missing-document-language",
        severity: AccessibilitySeverity::Warning,
        wcag: "3.1.1",
        title_key: "a11y.rule.missing-document-language.title",
        desc_key: "a11y.rule.missing-document-language.desc",
        en_title: "Missing document language",
        en_desc: "Specify the primary document language so screen readers pronounce text accurately.",
    },
    RuleSpec {
        rule: AccessibilityRuleId::MissingMediaCaptions,
        id: "a11y.missing-media-captions",
        severity: AccessibilitySeverity::Warning,
        wcag: "1.2.2",
        title_key: "a11y.rule.missing-media-captions.title",
        desc_key: "a11y.rule.missing-media-captions.desc",
        en_title: "Media is missing captions",
        en_desc: "Add closed captions so people who are deaf or hard of hearing can access the media.",
    },
    RuleSpec {
        rule: AccessibilityRuleId::CheckReadingOrder,
        id: "a11y.check-reading-order",
        severity: AccessibilitySeverity::Notice,
        wcag: "1.3.2",
        title_key: "a11y.rule.check-reading-order.title",
        desc_key: "a11y.rule.check-reading-order.desc",
        en_title: "Check reading order",
        en_desc: "Verify the reading order of objects on this slide matches the intended logical flow.",
    },
];

impl AccessibilityRuleId {
    pub const fn spec(self) -> &'static RuleSpec {
        &RULE_SPECS[self as usize]
    }

    pub fn id(self) -> &'static str {
        self.spec().id
    }

    pub fn severity(self) -> AccessibilitySeverity {
        self.spec().severity
    }

    pub fn wcag(self) -> &'static str {
        self.spec().wcag
    }

    pub fn title_key(self) -> &'static str {
        self.spec().title_key
    }

    pub fn desc_key(self) -> &'static str {
        self.spec().desc_key
    }

    pub fn en_title(self) -> &'static str {
        self.spec().en_title
    }

    pub fn en_desc(self) -> &'static str {
        self.spec().en_desc
    }
}

/// Which DOCX part contains an issue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DocxPart {
    Body,
    Header,
    Footer,
    HeaderFirst,
    FooterFirst,
    HeaderEven,
    FooterEven,
}

impl DocxPart {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Body => "body",
            Self::Header => "header",
            Self::Footer => "footer",
            Self::HeaderFirst => "header_first",
            Self::FooterFirst => "footer_first",
            Self::HeaderEven => "header_even",
            Self::FooterEven => "footer_even",
        }
    }
}

/// Format-specific location for jumping to an issue in the GUI or reporting via MCP.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IssueLocation {
    Docx {
        part: DocxPart,
        pos: FlowPos,
    },
    Xlsx {
        sheet_id: SlideId,
        sheet_index: usize,
        sheet_name: String,
        shape_id: Option<ShapeId>,
        cell: Option<(u32, u32)>,
    },
    Pptx {
        slide_id: SlideId,
        slide_index: usize,
        shape_id: Option<ShapeId>,
    },
    DocumentMetadata,
}

/// One detected accessibility issue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessibilityIssue {
    pub rule: AccessibilityRuleId,
    pub severity: AccessibilitySeverity,
    pub location: IssueLocation,
    pub target_name: String,
    pub detail_en: String,
    pub contrast: Option<(u32, u32)>,
}

impl AccessibilityIssue {
    fn new(
        rule: AccessibilityRuleId,
        location: IssueLocation,
        target_name: impl Into<String>,
        detail_en: impl Into<String>,
    ) -> Self {
        Self {
            rule,
            severity: rule.severity(),
            location,
            target_name: target_name.into(),
            detail_en: detail_en.into(),
            contrast: None,
        }
    }
}

/// Aggregated result of an accessibility scan.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccessibilityReport {
    pub issues: Vec<AccessibilityIssue>,
    pub truncated: bool,
}

impl AccessibilityReport {
    pub fn errors(&self) -> impl Iterator<Item = &AccessibilityIssue> {
        self.issues.iter().filter(|i| i.severity == AccessibilitySeverity::Error)
    }

    pub fn warnings(&self) -> impl Iterator<Item = &AccessibilityIssue> {
        self.issues.iter().filter(|i| i.severity == AccessibilitySeverity::Warning)
    }

    pub fn notices(&self) -> impl Iterator<Item = &AccessibilityIssue> {
        self.issues.iter().filter(|i| i.severity == AccessibilitySeverity::Notice)
    }

    pub fn counts(&self) -> (usize, usize, usize) {
        let mut e = 0;
        let mut w = 0;
        let mut n = 0;
        for i in &self.issues {
            match i.severity {
                AccessibilitySeverity::Error => e += 1,
                AccessibilitySeverity::Warning => w += 1,
                AccessibilitySeverity::Notice => n += 1,
            }
        }
        (e, w, n)
    }

    pub fn is_clean(&self) -> bool {
        !self.issues.iter().any(|i| matches!(i.severity, AccessibilitySeverity::Error | AccessibilitySeverity::Warning))
    }

    pub fn is_empty(&self) -> bool {
        self.issues.is_empty()
    }
}

/// Deterministic scan limits to guarantee sub-200ms execution on huge documents (#417 L9 / T26).
#[derive(Clone, Copy, Debug)]
pub struct CheckOptions {
    pub max_issues: usize,
    pub max_cells_scanned: usize,
    pub check_metadata: bool,
}

impl Default for CheckOptions {
    fn default() -> Self {
        Self {
            max_issues: 2_000,
            max_cells_scanned: 50_000,
            check_metadata: true,
        }
    }
}

// =============================================================================
// Shared pure WCAG 2.1 helpers (contrast, alt text, links, sheet names)
// =============================================================================

/// Convert an sRGB 8-bit component (0..=255) to linear intensity using WCAG 2.1/2.2 threshold `0.04045`.
pub fn linear_srgb_component(c: u8) -> f64 {
    let s = c as f64 / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

/// Relative luminance per W3C WCAG 2.1 (`0.0..=1.0`).
pub fn relative_luminance(rgb: Rgb) -> f64 {
    0.2126 * linear_srgb_component(rgb.r())
        + 0.7152 * linear_srgb_component(rgb.g())
        + 0.0722 * linear_srgb_component(rgb.b())
}

/// WCAG 2.1 contrast ratio between two sRGB colors (`1.0..=21.0`).
pub fn contrast_ratio(c1: Rgb, c2: Rgb) -> f64 {
    let l1 = relative_luminance(c1);
    let l2 = relative_luminance(c2);
    let (lighter, darker) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (lighter + 0.05) / (darker + 0.05)
}

/// Required WCAG 2.1 AA contrast ratio for text: `3.0` for large text (`>= 18pt`, or `>= 14pt` bold), `4.5` otherwise.
/// `size_hundredths_pt` is font size in 1/100 pt (e.g. `1800` = 18 pt, `1400` = 14 pt).
pub fn required_text_contrast(size_hundredths_pt: u32, bold: bool) -> f64 {
    let is_large = size_hundredths_pt >= 1800 || (bold && size_hundredths_pt >= 1400);
    if is_large { 3.0 } else { 4.5 }
}

/// WCAG 2.1 AA non-text contrast threshold (1.4.11: graphical objects, borders, strokes).
pub const REQUIRED_NON_TEXT_CONTRAST: f64 = 3.0;

/// Small contrast safety margin added by automated contrast fixers so rounded sRGB values
/// always clear the exact WCAG threshold (4.5:1 or 3.0:1) without boundary wobble.
const CONTRAST_FIX_MARGIN: f64 = 0.05;

fn lerp_rgb(from: Rgb, to: Rgb, t: f64) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    let mix = |a: u8, b: u8| -> u8 { ((a as f64) + ((b as f64) - (a as f64)) * t).round().clamp(0.0, 255.0) as u8 };
    Rgb::from_rgb(mix(from.r(), to.r()), mix(from.g(), to.g()), mix(from.b(), to.b()))
}

fn rgb_dist_sq(a: Rgb, b: Rgb) -> i32 {
    let dr = i32::from(a.r()) - i32::from(b.r());
    let dg = i32::from(a.g()) - i32::from(b.g());
    let db = i32::from(a.b()) - i32::from(b.b());
    dr * dr + dg * dg + db * db
}

/// Find the closest sRGB foreground color to `fg` (shifting toward black or white while preserving
/// hue as closely as possible) whose WCAG 2.1 contrast ratio against `bg` is at least `required_ratio` (#417 D8 / T39).
pub fn fix_contrast_rgb(fg: Rgb, bg: Rgb, required_ratio: f64) -> Rgb {
    if contrast_ratio(fg, bg) >= required_ratio {
        return fg;
    }
    let target = required_ratio + CONTRAST_FIX_MARGIN;
    let search = |endpoint: Rgb| -> Option<Rgb> {
        if contrast_ratio(endpoint, bg) < required_ratio {
            return None;
        }
        let goal = target.min(contrast_ratio(endpoint, bg));
        let mut lo = 0.0_f64;
        let mut hi = 1.0_f64;
        let mut best = endpoint;
        for _ in 0..16 {
            let mid = (lo + hi) * 0.5;
            let cand = lerp_rgb(fg, endpoint, mid);
            if contrast_ratio(cand, bg) >= goal {
                best = cand;
                hi = mid;
            } else {
                lo = mid;
            }
        }
        if contrast_ratio(best, bg) >= required_ratio {
            Some(best)
        } else {
            Some(endpoint)
        }
    };
    match (search(Rgb::BLACK), search(Rgb::WHITE)) {
        (Some(d), Some(l)) => {
            if rgb_dist_sq(fg, d) <= rgb_dist_sq(fg, l) {
                d
            } else {
                l
            }
        }
        (Some(d), None) => d,
        (None, Some(l)) => l,
        (None, None) => {
            if contrast_ratio(Rgb::BLACK, bg) >= contrast_ratio(Rgb::WHITE, bg) {
                Rgb::BLACK
            } else {
                Rgb::WHITE
            }
        }
    }
}

/// Default Office theme color map used when a document carries no explicit theme color table.
fn effective_theme_colors(theme_colors: &[(String, Rgb)]) -> std::borrow::Cow<'_, [(String, Rgb)]> {
    if !theme_colors.is_empty() {
        return std::borrow::Cow::Borrowed(theme_colors);
    }
    std::borrow::Cow::Owned(vec![
        ("dk1".into(), Rgb(0x000000)),
        ("lt1".into(), Rgb(0xFFFFFF)),
        ("dk2".into(), Rgb(0x44546A)),
        ("lt2".into(), Rgb(0xE7E6E6)),
        ("accent1".into(), Rgb(0x4472C4)),
        ("accent2".into(), Rgb(0xED7D31)),
        ("accent3".into(), Rgb(0xA5A5A5)),
        ("accent4".into(), Rgb(0xFFC000)),
        ("accent5".into(), Rgb(0x5B9BD5)),
        ("accent6".into(), Rgb(0x70AD47)),
        ("hlink".into(), Rgb(0x0563C1)),
        ("folHlink".into(), Rgb(0x954F72)),
    ])
}

/// Adjust a DrawingML [`ThemeRef`] to meet `required_ratio` against `bg` while preserving its theme slot
/// (`lumMod` / `lumOff` brightness adjustment, falling back to `Dk1`/`Lt1` theme slots so theme linkage
/// is never silently replaced with a raw RGB value; #417 D8 / T39).
pub fn fix_contrast_theme_ref(
    tr: ThemeRef,
    bg: Rgb,
    required_ratio: f64,
    theme_colors: &[(String, Rgb)],
) -> Option<(Rgb, ThemeRef)> {
    let colors = effective_theme_colors(theme_colors);
    let cur_rgb = tr.resolve(&colors).map(|c| c.rgb).unwrap_or(tr.resolved_rgb);
    if contrast_ratio(cur_rgb, bg) >= required_ratio {
        return Some((cur_rgb, tr));
    }
    let target = required_ratio + CONTRAST_FIX_MARGIN;
    let cur_b = tr.brightness().unwrap_or(0.0);
    let mut best: Option<(f32, Rgb, ThemeRef)> = None;
    for step in -20i32..=20i32 {
        let b = (step as f32) * 0.05;
        let Some(cand_ref) = ThemeRef::with_brightness(tr.name, b) else {
            continue;
        };
        let Some(resolved) = cand_ref.resolve(&colors) else {
            continue;
        };
        let ratio = contrast_ratio(resolved.rgb, bg);
        if ratio >= target || (ratio >= required_ratio && step.abs() == 20) {
            let dist = (b - cur_b).abs();
            if best.is_none_or(|(bd, ..)| dist < bd) {
                let final_ref = resolved.theme.unwrap_or(cand_ref);
                best = Some((dist, resolved.rgb, final_ref));
            }
        }
    }
    if let Some((_, rgb, tr_fixed)) = best {
        return Some((rgb, tr_fixed));
    }
    // Fallback to contrasting primary theme slot (Dk1 or Lt1) to keep theme linkage intact.
    for slot in [ThemeSlot::Dk1, ThemeSlot::Lt1] {
        if let Some(cand_ref) = ThemeRef::with_brightness(slot, 0.0)
            && let Some(resolved) = cand_ref.resolve(&colors)
            && contrast_ratio(resolved.rgb, bg) >= required_ratio
        {
            return Some((resolved.rgb, resolved.theme.unwrap_or(cand_ref)));
        }
    }
    None
}

/// Adjust a WordprocessingML [`FlowThemeColor`] (`w:themeColor` + `w:themeTint`/`w:themeShade`) to meet
/// `required_ratio` against `bg` while preserving theme color linkage (#417 D8 / T39).
pub fn fix_contrast_flow_theme(
    ftc: &FlowThemeColor,
    bg: Rgb,
    required_ratio: f64,
    theme_colors: &[(String, Rgb)],
) -> Option<(Rgb, FlowThemeColor)> {
    let cur_rgb = ftc.resolve(theme_colors)?;
    if contrast_ratio(cur_rgb, bg) >= required_ratio {
        return Some((cur_rgb, ftc.clone()));
    }
    let target = required_ratio + CONTRAST_FIX_MARGIN;
    let mut best: Option<(i32, Rgb, FlowThemeColor)> = None;
    // Try darkening via shade (hex 0xFA down to 0x05) and lightening via tint (hex 0xFA down to 0x05).
    for is_tint in [false, true] {
        for step in (5u8..=250u8).step_by(5) {
            let hex = format!("{step:02X}");
            let cand = if is_tint {
                FlowThemeColor::new(ftc.name.clone(), Some(hex), None::<String>)
            } else {
                FlowThemeColor::new(ftc.name.clone(), None::<String>, Some(hex))
            };
            if let Some(rgb) = cand.resolve(theme_colors) {
                let ratio = contrast_ratio(rgb, bg);
                if ratio >= target || (ratio >= required_ratio && step == 5) {
                    let dist = rgb_dist_sq(cur_rgb, rgb);
                    if best.as_ref().is_none_or(|(bd, ..)| dist < *bd) {
                        best = Some((dist, rgb, cand));
                    }
                }
            }
        }
    }
    if let Some((_, rgb, fixed)) = best {
        return Some((rgb, fixed));
    }
    for slot_name in ["text1", "background1"] {
        let cand = FlowThemeColor::new(slot_name, None::<String>, None::<String>);
        if let Some(rgb) = cand.resolve(theme_colors)
            && contrast_ratio(rgb, bg) >= required_ratio
        {
            return Some((rgb, cand));
        }
    }
    None
}

/// Adjust a SpreadsheetML [`SheetThemeColor`] (`theme` + `tint`) to meet `required_ratio` against `bg`
/// while preserving theme color linkage (#417 D8 / T39).
pub fn fix_contrast_sheet_theme(
    tc: SheetThemeColor,
    bg: Rgb,
    required_ratio: f64,
    theme_colors: &[(String, Rgb)],
) -> Option<(Rgb, SheetThemeColor)> {
    let colors = effective_theme_colors(theme_colors);
    let cur_rgb = tc.resolve(&colors)?;
    if contrast_ratio(cur_rgb, bg) >= required_ratio {
        return Some((cur_rgb, tc));
    }
    let target = required_ratio + CONTRAST_FIX_MARGIN;
    let mut best: Option<(i32, Rgb, SheetThemeColor)> = None;
    for step in -50i32..=50i32 {
        let tint = step * 20_000;
        let cand = SheetThemeColor { index: tc.index, tint };
        if let Some(rgb) = cand.resolve(&colors) {
            let ratio = contrast_ratio(rgb, bg);
            if ratio >= target || (ratio >= required_ratio && step.abs() == 50) {
                let dist = (tint - tc.tint).abs();
                if best.is_none_or(|(bd, ..)| dist < bd) {
                    best = Some((dist, rgb, cand));
                }
            }
        }
    }
    if let Some((_, rgb, fixed)) = best {
        return Some((rgb, fixed));
    }
    // Index 1 = dk1, index 0 = lt1 in SheetThemeColor::NAMES
    for idx in [1u8, 0u8] {
        let cand = SheetThemeColor { index: idx, tint: 0 };
        if let Some(rgb) = cand.resolve(&colors)
            && contrast_ratio(rgb, bg) >= required_ratio
        {
            return Some((rgb, cand));
        }
    }
    None
}

const IMAGE_EXTENSIONS: &[&str] = &[
    ".png", ".jpg", ".jpeg", ".gif", ".bmp", ".svg", ".webp", ".tif", ".tiff", ".emf", ".wmf",
    ".heic", ".ico", ".avif",
];

const PLACEHOLDER_ALT_PREFIXES_JA: &[&str] = &[
    "図", // i18n-ok（形骸化代替テキストの照合語）
    "写真", // i18n-ok（形骸化代替テキストの照合語）
    "画像", // i18n-ok（形骸化代替テキストの照合語）
    "イラスト", // i18n-ok（形骸化代替テキストの照合語）
    "グラフ", // i18n-ok（形骸化代替テキストの照合語）
    "チャート", // i18n-ok（形骸化代替テキストの照合語）
    "アイコン", // i18n-ok（形骸化代替テキストの照合語）
    "スクリーンショット", // i18n-ok（形骸化代替テキストの照合語）
    "表", // i18n-ok（形骸化代替テキストの照合語）
];

const PLACEHOLDER_ALT_PREFIXES_EN: &[&str] = &[
    "alt text",
    "screenshot",
    "placeholder",
    "untitled",
    "picture",
    "figure",
    "graphic",
    "diagram",
    "image",
    "photo",
    "chart",
    "graph",
    "shape",
    "object",
    "slide",
    "table",
    "icon",
    "fig.",
    "fig",
    "img",
    "pic",
    "alt",
];

fn is_only_numbering_or_punct(s: &str) -> bool {
    s.chars().all(|c| {
        c.is_whitespace()
            || c.is_ascii_digit()
            || matches!(c, '０'..='９' | '#' | '-' | '_' | '.' | ':' | '：' | '・' | '(' | ')' | '（' | '）')
    })
}

/// Returns `true` when non-empty `alt` text is only a file name, generic label/number
/// (e.g. `image.png`, `IMG_0012.JPG`, `図1`, `Figure 3`, `写真`), or punctuation/whitespace (#417 T9).
/// Descriptive strings such as `"図1 売上の推移"` or `"Figure 3: Quarterly revenue"` return `false`.
pub fn is_placeholder_alt_text(alt: &str) -> bool {
    let trimmed = alt.trim();
    if trimmed.is_empty() {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();

    // 1. Single token ending with an image file extension (e.g. `image.png`, `IMG_0012.JPG`)
    if !trimmed.contains(char::is_whitespace) && IMAGE_EXTENSIONS.iter().any(|ext| lower.ends_with(ext)) {
        return true;
    }

    // 2. Pure digits / numbering / punctuation only
    if is_only_numbering_or_punct(trimmed) {
        return true;
    }

    // 3. Japanese generic label alone or followed only by numbering/punctuation (`図1`, `写真`, `画像 2`)
    for prefix in PLACEHOLDER_ALT_PREFIXES_JA {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            if rest.is_empty() || is_only_numbering_or_punct(rest) {
                return true;
            }
        }
    }

    // 4. English generic label alone or followed only by numbering/punctuation (`Figure 3`, `IMG_0012`, `Image 1`)
    for prefix in PLACEHOLDER_ALT_PREFIXES_EN {
        if let Some(rest) = lower.strip_prefix(prefix) {
            if rest.is_empty() {
                return true;
            }
            let first = rest.chars().next().unwrap_or(' ');
            if !first.is_ascii_alphabetic() && is_only_numbering_or_punct(rest) {
                return true;
            }
        }
    }

    false
}

/// Single shared vocabulary of ambiguous/non-descriptive link phrases across all 3 screens (#417 T12).
pub const AMBIGUOUS_LINK_PHRASES: &[&str] = &[
    // Japanese
    "ここをクリック", // i18n-ok（曖昧なリンク文言の照合語）
    "ここをクリックしてください", // i18n-ok（曖昧なリンク文言の照合語）
    "こちらをクリック", // i18n-ok（曖昧なリンク文言の照合語）
    "こちら", // i18n-ok（曖昧なリンク文言の照合語）
    "ここ", // i18n-ok（曖昧なリンク文言の照合語）
    "詳細", // i18n-ok（曖昧なリンク文言の照合語）
    "詳細はこちら", // i18n-ok（曖昧なリンク文言の照合語）
    "詳しくはこちら", // i18n-ok（曖昧なリンク文言の照合語）
    "もっと見る", // i18n-ok（曖昧なリンク文言の照合語）
    "続きを読む", // i18n-ok（曖昧なリンク文言の照合語）
    "クリック", // i18n-ok（曖昧なリンク文言の照合語）
    "リンク", // i18n-ok（曖昧なリンク文言の照合語）
    "ハイパーリンク", // i18n-ok（曖昧なリンク文言の照合語）
    "ウェブサイト", // i18n-ok（曖昧なリンク文言の照合語）
    "サイト", // i18n-ok（曖昧なリンク文言の照合語）
    "ホームページ", // i18n-ok（曖昧なリンク文言の照合語）
    // English
    "click here",
    "click",
    "here",
    "link",
    "hyperlink",
    "more",
    "more info",
    "details",
    "website",
    "read more",
    "learn more",
    "page",
];

/// Returns `true` when link display text is a raw URL (or identical to the link target).
pub fn is_raw_url_link_text(text: &str, target: Option<&str>) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("ftp://")
        || lower.starts_with("www.")
        || lower.starts_with("mailto:")
    {
        return true;
    }
    if let Some(t) = target.map(str::trim).filter(|t| !t.is_empty()) {
        if trimmed.eq_ignore_ascii_case(t) {
            return true;
        }
    }
    false
}

/// Returns `true` when link display text is an ambiguous generic phrase (`こちら`, `詳細`, `click here`, `more`, ...).
pub fn is_ambiguous_link_text(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return true;
    }
    let lower = trimmed.to_lowercase();
    AMBIGUOUS_LINK_PHRASES.iter().any(|p| lower == *p)
}

/// Returns `true` when link display text is neither a raw URL nor an ambiguous generic phrase.
pub fn is_meaningful_link_text(text: &str) -> bool {
    let trimmed = text.trim();
    !trimmed.is_empty() && !is_raw_url_link_text(trimmed, None) && !is_ambiguous_link_text(trimmed)
}

/// Returns `true` for default Excel/Calc worksheet names (`Sheet1`, `シート1`, `Feuil1`, `Tabelle1`, ...).
pub fn is_default_sheet_name(name: &str) -> bool {
    let s = name.trim();
    const PREFIXES: &[&str] = &[
        "Sheet",
        "シート", // i18n-ok（既定のシート名の照合語）
        "Feuil",
        "Tabelle",
        "Hoja",
        "Foglio",
        "Planilha",
        "Blad",
        "Лист", // i18n-ok（既定のシート名の照合語）
        "工作表", // i18n-ok（既定のシート名の照合語）
    ];
    PREFIXES.iter().any(|p| {
        s.strip_prefix(p)
            .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))
    })
}

/// Extract slide title from title placeholder or slide name.
pub fn slide_title(slide: &Slide) -> Option<String> {
    slide
        .shapes
        .iter()
        .find_map(|s| {
            let is_title_ph = slide
                .placeholders
                .get(&s.id)
                .is_some_and(|ph| ph.placeholder.normalized() == "title");
            if is_title_ph {
                s.text_body().and_then(|tb| {
                    let t = tb.text().trim().to_string();
                    (!t.is_empty()).then_some(t)
                })
            } else {
                None
            }
        })
        .or_else(|| {
            slide.name.as_ref().and_then(|n| {
                let t = n.trim().to_string();
                (!t.is_empty()).then_some(t)
            })
        })
}

fn column_letters(mut col: u32) -> String {
    let mut out = Vec::new();
    loop {
        out.push((b'A' + (col % 26) as u8) as char);
        if col < 26 {
            break;
        }
        col = col / 26 - 1;
    }
    out.into_iter().rev().collect()
}

fn preview_snippet(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() > max_chars {
        format!("{}...", trimmed.chars().take(max_chars.saturating_sub(3)).collect::<String>())
    } else {
        trimmed.to_string()
    }
}

fn push_issue(report: &mut AccessibilityReport, issue: AccessibilityIssue, opts: CheckOptions) -> bool {
    if report.issues.len() >= opts.max_issues {
        report.truncated = true;
        return false;
    }
    report.issues.push(issue);
    true
}

fn check_doc_properties(props: &ibis_doc_model::DocProperties, report: &mut AccessibilityReport, opts: CheckOptions) {
    if !opts.check_metadata {
        return;
    }
    if props.title.as_deref().map(str::trim).unwrap_or("").is_empty() {
        push_issue(
            report,
            AccessibilityIssue::new(
                AccessibilityRuleId::MissingDocumentTitle,
                IssueLocation::DocumentMetadata,
                "Document properties",
                AccessibilityRuleId::MissingDocumentTitle.en_desc(),
            ),
            opts,
        );
    }
    if props.language.as_deref().map(str::trim).unwrap_or("").is_empty() {
        push_issue(
            report,
            AccessibilityIssue::new(
                AccessibilityRuleId::MissingDocumentLanguage,
                IssueLocation::DocumentMetadata,
                "Document properties",
                AccessibilityRuleId::MissingDocumentLanguage.en_desc(),
            ),
            opts,
        );
    }
}

fn combined_alt_text<'a>(title: &'a str, desc: &'a str) -> Option<&'a str> {
    let d = desc.trim();
    if !d.is_empty() {
        return Some(d);
    }
    let t = title.trim();
    if !t.is_empty() {
        return Some(t);
    }
    None
}

// =============================================================================
// DOCX Accessibility Scanner
// =============================================================================

pub fn check_docx_accessibility(doc: &FlowDocument) -> AccessibilityReport {
    check_docx_accessibility_with(doc, CheckOptions::default())
}

pub fn check_docx_accessibility_with(doc: &FlowDocument, opts: CheckOptions) -> AccessibilityReport {
    let mut report = AccessibilityReport::default();

    // 1. Document-level metadata (title & language, T16)
    check_doc_properties(&doc.properties, &mut report, opts);

    // 2. Heading hierarchy (H1 missing / skipped levels, T10)
    let mut prev_heading_level = 0u32;
    let mut saw_any_heading = false;
    for b in &doc.body {
        if let Block::Paragraph(p) = b {
            if let Some(level) = ibis_doc_model::flow_command::heading_level(&doc.styles, p) {
                let text = preview_snippet(&p.text(), 28);
                if !saw_any_heading {
                    saw_any_heading = true;
                    if level > 1 {
                        push_issue(
                            &mut report,
                            AccessibilityIssue::new(
                                AccessibilityRuleId::MissingH1,
                                IssueLocation::Docx { part: DocxPart::Body, pos: FlowPos::new(p.id, 0) },
                                format!("H{level}: {text}"),
                                format!("Document starts at Heading {level} without Heading 1 ({text})."),
                            ),
                            opts,
                        );
                    }
                } else if level > prev_heading_level + 1 {
                    push_issue(
                        &mut report,
                        AccessibilityIssue::new(
                            AccessibilityRuleId::SkippedHeadingLevel,
                            IssueLocation::Docx { part: DocxPart::Body, pos: FlowPos::new(p.id, 0) },
                            format!("H{prev_heading_level} -> H{level}"),
                            format!("Heading level skipped from H{prev_heading_level} to H{level}: {text}"),
                        ),
                        opts,
                    );
                }
                prev_heading_level = level;
            }
        }
    }

    // 3. Consecutive empty paragraphs in body (D4: >= 2 consecutive empty spacer paragraphs = 1 issue, T15)
    scan_consecutive_empty_paragraphs(&doc.body, DocxPart::Body, &mut report, opts);

    // 4. Scan body, headers, and footers for alt text, links, tables, and contrast
    let page_bg = doc.page_color.unwrap_or(Rgb::WHITE);
    let parts: [(DocxPart, &[Block]); 7] = [
        (DocxPart::Body, &doc.body),
        (DocxPart::Header, &doc.header),
        (DocxPart::Footer, &doc.footer),
        (DocxPart::HeaderFirst, &doc.header_first),
        (DocxPart::FooterFirst, &doc.footer_first),
        (DocxPart::HeaderEven, &doc.header_even),
        (DocxPart::FooterEven, &doc.footer_even),
    ];
    for (part, blocks) in parts {
        if blocks.is_empty() {
            continue;
        }
        scan_docx_blocks(blocks, doc, part, page_bg, &mut report, opts);
        if report.truncated {
            break;
        }
    }

    report
}

fn is_empty_spacer_paragraph(p: &ibis_doc_model::FlowParagraph) -> bool {
    if p.page_break_before || p.list.is_some() {
        return false;
    }
    for r in &p.runs {
        match &r.kind {
            FlowRunKind::Text(t) => {
                if !t.trim().is_empty() {
                    return false;
                }
            }
            FlowRunKind::Tab => {}
            _ => return false,
        }
    }
    true
}

fn scan_consecutive_empty_paragraphs(
    blocks: &[Block],
    part: DocxPart,
    report: &mut AccessibilityReport,
    opts: CheckOptions,
) {
    let mut run_start: Option<u32> = None;
    let mut run_count = 0usize;
    let flush = |start: &mut Option<u32>, count: &mut usize, report: &mut AccessibilityReport| {
        if *count >= 2
            && let Some(pid) = *start
        {
            push_issue(
                report,
                AccessibilityIssue::new(
                    AccessibilityRuleId::ConsecutiveEmptyParagraphs,
                    IssueLocation::Docx { part, pos: FlowPos::new(pid, 0) },
                    format!("{count} empty paragraphs"),
                    format!("Found {count} consecutive empty paragraphs; use paragraph spacing instead."),
                ),
                opts,
            );
        }
        *start = None;
        *count = 0;
    };
    for b in blocks {
        if let Block::Paragraph(p) = b
            && is_empty_spacer_paragraph(p)
        {
            if run_start.is_none() {
                run_start = Some(p.id);
            }
            run_count += 1;
        } else {
            flush(&mut run_start, &mut run_count, report);
        }
    }
    flush(&mut run_start, &mut run_count, report);
}

// limit-ok: tables nest at most ibis_doc_model::MAX_TABLE_NESTING (64) levels in a document that is read or made
fn scan_docx_blocks(
    blocks: &[Block],
    doc: &FlowDocument,
    part: DocxPart,
    inherited_bg: Rgb,
    report: &mut AccessibilityReport,
    opts: CheckOptions,
) {
    for b in blocks {
        if report.truncated {
            return;
        }
        match b {
            Block::Paragraph(p) => {
                let para_bg = p.shading.unwrap_or(inherited_bg);
                let mut offset = 0usize;
                let mut para_worst_contrast: Option<(f64, f64, Rgb, Rgb, usize)> = None;

                for r in &p.runs {
                    if report.truncated {
                        return;
                    }
                    let loc = IssueLocation::Docx { part, pos: FlowPos::new(p.id, offset) };
                    match &r.kind {
                        FlowRunKind::Picture { look, .. } => {
                            if !look.decorative {
                                let name = if look.name.is_empty() {
                                    "Picture".to_string()
                                } else {
                                    look.name.clone()
                                };
                                // Internal mermaid/plantuml/diagram markers store source in description; check normally.
                                let is_internal_diagram = look.alt_text.title.starts_with("__mermaid__")
                                    || look.alt_text.title.starts_with("__plantuml__")
                                    || look.alt_text.title.starts_with("__diagram__:");
                                if !is_internal_diagram {
                                    match combined_alt_text(&look.alt_text.title, &look.alt_text.description) {
                                        None => {
                                            push_issue(
                                                report,
                                                AccessibilityIssue::new(
                                                    AccessibilityRuleId::MissingAltText,
                                                    loc,
                                                    name,
                                                    AccessibilityRuleId::MissingAltText.en_desc(),
                                                ),
                                                opts,
                                            );
                                        }
                                        Some(alt) if is_placeholder_alt_text(alt) => {
                                            push_issue(
                                                report,
                                                AccessibilityIssue::new(
                                                    AccessibilityRuleId::PlaceholderAltText,
                                                    loc,
                                                    name,
                                                    format!("Alternative text '{alt}' appears to be a file name or placeholder."),
                                                ),
                                                opts,
                                            );
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        }
                        FlowRunKind::Shape(shape) => {
                            scan_docx_shape(shape, loc, para_bg, report, opts);
                        }
                        FlowRunKind::Text(text) => {
                            let trimmed = text.trim();
                            if !trimmed.is_empty() {
                                if let Some(link) = &r.link {
                                    let target = match link {
                                        ibis_doc_model::Link::Url(u) => Some(u.as_str()),
                                        ibis_doc_model::Link::Anchor(_) => None,
                                    };
                                    if is_raw_url_link_text(trimmed, target) {
                                        push_issue(
                                            report,
                                            AccessibilityIssue::new(
                                                AccessibilityRuleId::RawUrlLink,
                                                loc.clone(),
                                                preview_snippet(trimmed, 30),
                                                format!("Link text '{trimmed}' is a raw URL; use descriptive text."),
                                            ),
                                            opts,
                                        );
                                    } else if is_ambiguous_link_text(trimmed) {
                                        push_issue(
                                            report,
                                            AccessibilityIssue::new(
                                                AccessibilityRuleId::AmbiguousLinkText,
                                                loc.clone(),
                                                preview_snippet(trimmed, 30),
                                                format!("Link text '{trimmed}' is ambiguous; describe the destination."),
                                            ),
                                            opts,
                                        );
                                    }
                                    // WCAG 1.4.1: Color-only link when underline is off (explicitly disabled or colored link without underline).
                                    if !r.style.underline && (r.format.underline == Some(false) || r.style.color != Rgb::BLACK) {
                                        push_issue(
                                            report,
                                            AccessibilityIssue::new(
                                                AccessibilityRuleId::ColorOnlyLink,
                                                loc.clone(),
                                                preview_snippet(trimmed, 30),
                                                format!("Link '{trimmed}' has no underline and relies on color alone."),
                                            ),
                                            opts,
                                        );
                                    }
                                }
                                // WCAG 1.4.3: Text contrast
                                let run_bg = r
                                    .style
                                    .highlight
                                    .or_else(|| r.style.shd_pattern.map(|(_, c)| c))
                                    .unwrap_or(para_bg);
                                let fg = r.style.color;
                                let req = required_text_contrast(r.style.size, r.style.bold);
                                let ratio = contrast_ratio(fg, run_bg);
                                if ratio < req {
                                    let worse = para_worst_contrast.is_none_or(|(min_r, ..)| ratio < min_r);
                                    if worse {
                                        para_worst_contrast = Some((ratio, req, fg, run_bg, offset));
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                    offset += r.len();
                }

                if let Some((ratio, req, fg, bg, at_offset)) = para_worst_contrast {
                    let mut issue = AccessibilityIssue::new(
                        AccessibilityRuleId::InsufficientContrast,
                        IssueLocation::Docx { part, pos: FlowPos::new(p.id, at_offset) },
                        preview_snippet(&p.text(), 28),
                        format!(
                            "Text contrast ratio {:.2}:1 (#{:06X} on #{:06X}) is below {:.1}:1.",
                            ratio,
                            fg.0 & 0xFF_FFFF,
                            bg.0 & 0xFF_FFFF,
                            req
                        ),
                    );
                    issue.contrast = Some(((ratio * 100.0).round() as u32, (req * 100.0).round() as u32));
                    push_issue(report, issue, opts);
                }
            }
            Block::Table(table) => {
                let first_pos = table
                    .rows
                    .first()
                    .and_then(|r| r.cells.first())
                    .and_then(|c| c.blocks.first())
                    .and_then(|b| if let Block::Paragraph(p) = b { Some(FlowPos::new(p.id, 0)) } else { None })
                    .unwrap_or(FlowPos::new(table.id, 0));
                let table_loc = IssueLocation::Docx { part, pos: first_pos };
                let table_label = format!("Table ({}x{})", table.rows.len(), table.columns.len());

                // Missing header row (T13)
                let has_header = table.rows.first().is_some_and(|r| r.header);
                if !has_header && !table.rows.is_empty() {
                    push_issue(
                        report,
                        AccessibilityIssue::new(
                            AccessibilityRuleId::MissingTableHeader,
                            table_loc.clone(),
                            table_label.clone(),
                            AccessibilityRuleId::MissingTableHeader.en_desc(),
                        ),
                        opts,
                    );
                }

                // Complex table: merged cells or nested tables (T13)
                let mut has_merge = false;
                let mut has_nested = false;
                let mut border_contrast_low: Option<(f64, Rgb, Rgb)> = None;
                for border in table.borders.iter().flatten().flatten() {
                    let ratio = contrast_ratio(border.color, inherited_bg);
                    if ratio < REQUIRED_NON_TEXT_CONTRAST
                        && border_contrast_low.is_none_or(|(min_r, ..)| ratio < min_r)
                    {
                        border_contrast_low = Some((ratio, border.color, inherited_bg));
                    }
                }
                for row in &table.rows {
                    for cell in &row.cells {
                        if cell.span > 1 || cell.merge != VerticalMerge::None {
                            has_merge = true;
                        }
                        if cell.blocks.iter().any(|cb| matches!(cb, Block::Table(_))) {
                            has_nested = true;
                        }
                    }
                }
                if has_merge || has_nested {
                    let detail = match (has_merge, has_nested) {
                        (true, true) => "Table contains merged cells and nested tables.",
                        (true, false) => "Table contains merged cells.",
                        (false, true) => "Table contains nested tables.",
                        _ => AccessibilityRuleId::ComplexTable.en_desc(),
                    };
                    push_issue(
                        report,
                        AccessibilityIssue::new(
                            AccessibilityRuleId::ComplexTable,
                            table_loc.clone(),
                            table_label.clone(),
                            detail,
                        ),
                        opts,
                    );
                }
                if let Some((ratio, fg, bg)) = border_contrast_low {
                    let mut issue = AccessibilityIssue::new(
                        AccessibilityRuleId::InsufficientNonTextContrast,
                        table_loc,
                        table_label,
                        format!(
                            "Table border contrast ratio {:.2}:1 (#{:06X} on #{:06X}) is below 3.0:1.",
                            ratio,
                            fg.0 & 0xFF_FFFF,
                            bg.0 & 0xFF_FFFF,
                        ),
                    );
                    issue.contrast = Some(((ratio * 100.0).round() as u32, 300));
                    push_issue(report, issue, opts);
                }

                for row in &table.rows {
                    for cell in &row.cells {
                        let cell_bg = cell.shading.unwrap_or(inherited_bg);
                        scan_docx_blocks(&cell.blocks, doc, part, cell_bg, report, opts);
                    }
                }
            }
        }
    }
}

fn scan_docx_shape(
    shape: &Shape,
    loc: IssueLocation,
    parent_bg: Rgb,
    report: &mut AccessibilityReport,
    opts: CheckOptions,
) {
    match &shape.kind {
        ShapeKind::Picture(pic) => {
            if !pic.decorative {
                let name = if pic.name.is_empty() { "Picture".to_string() } else { pic.name.clone() };
                match combined_alt_text(&pic.alt_text.title, &pic.alt_text.description) {
                    None => {
                        push_issue(
                            report,
                            AccessibilityIssue::new(
                                AccessibilityRuleId::MissingAltText,
                                loc.clone(),
                                name,
                                AccessibilityRuleId::MissingAltText.en_desc(),
                            ),
                            opts,
                        );
                    }
                    Some(alt) if is_placeholder_alt_text(alt) => {
                        push_issue(
                            report,
                            AccessibilityIssue::new(
                                AccessibilityRuleId::PlaceholderAltText,
                                loc.clone(),
                                name,
                                format!("Alternative text '{alt}' appears to be a file name or placeholder."),
                            ),
                            opts,
                        );
                    }
                    _ => {}
                }
            }
            if let Some(stroke) = &pic.stroke {
                check_stroke_contrast(stroke.color.rgb, parent_bg, "Picture border", loc, report, opts);
            }
        }
        ShapeKind::Chart(chart) => {
            let name = chart
                .title
                .as_ref()
                .map(|t| t.text.as_str())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("Chart")
                .to_string();
            push_issue(
                report,
                AccessibilityIssue::new(
                    AccessibilityRuleId::MissingAltText,
                    loc,
                    name,
                    AccessibilityRuleId::MissingAltText.en_desc(),
                ),
                opts,
            );
        }
        ShapeKind::Auto(auto) => {
            let has_text = auto.text.as_ref().is_some_and(|tb| !tb.text().trim().is_empty());
            if !has_text {
                push_issue(
                    report,
                    AccessibilityIssue::new(
                        AccessibilityRuleId::MissingAltText,
                        loc.clone(),
                        "Shape",
                        AccessibilityRuleId::MissingAltText.en_desc(),
                    ),
                    opts,
                );
            }
            let shape_bg = auto.fill.backdrop_rgb().unwrap_or(parent_bg);
            if let Some(tb) = &auto.text {
                scan_text_body_links_and_contrast(tb, shape_bg, "Shape", &loc, report, opts);
            }
            if let Some(stroke) = &auto.stroke {
                check_stroke_contrast(stroke.color.rgb, parent_bg, "Shape outline", loc, report, opts);
            }
        }
        ShapeKind::TextBox(tb) => {
            // Word does not flag non-empty text boxes for missing alt text (#417 T8); check links & contrast inside.
            scan_text_body_links_and_contrast(tb, parent_bg, "Text box", &loc, report, opts);
        }
        ShapeKind::Line(stroke) => {
            check_stroke_contrast(stroke.color.rgb, parent_bg, "Line", loc, report, opts);
        }
        ShapeKind::Placeholder(
            ibis_doc_model::Placeholder::Diagram
            | ibis_doc_model::Placeholder::Chart
            | ibis_doc_model::Placeholder::Picture(_),
        ) => {
            push_issue(
                report,
                AccessibilityIssue::new(
                    AccessibilityRuleId::MissingAltText,
                    loc,
                    "SmartArt",
                    AccessibilityRuleId::MissingAltText.en_desc(),
                ),
                opts,
            );
        }
        _ => {}
    }
}

fn check_stroke_contrast(
    stroke_rgb: Rgb,
    bg_rgb: Rgb,
    label: &str,
    loc: IssueLocation,
    report: &mut AccessibilityReport,
    opts: CheckOptions,
) {
    let ratio = contrast_ratio(stroke_rgb, bg_rgb);
    if ratio < REQUIRED_NON_TEXT_CONTRAST {
        let mut issue = AccessibilityIssue::new(
            AccessibilityRuleId::InsufficientNonTextContrast,
            loc,
            label,
            format!(
                "Graphic stroke contrast ratio {:.2}:1 (#{:06X} on #{:06X}) is below 3.0:1.",
                ratio,
                stroke_rgb.0 & 0xFF_FFFF,
                bg_rgb.0 & 0xFF_FFFF,
            ),
        );
        issue.contrast = Some(((ratio * 100.0).round() as u32, 300));
        push_issue(report, issue, opts);
    }
}

fn scan_text_body_links_and_contrast(
    tb: &ibis_doc_model::TextBody,
    bg_rgb: Rgb,
    target_name: &str,
    loc: &IssueLocation,
    report: &mut AccessibilityReport,
    opts: CheckOptions,
) {
    let mut min_contrast: Option<(f64, f64, Rgb, Rgb)> = None;
    for p in &tb.paragraphs {
        for run in &p.runs {
            let trimmed = run.text.trim();
            if trimmed.is_empty() {
                continue;
            }
            let look = tb.style.with_run(&run.style);
            if let Some(link) = &run.style.link {
                let target = match link {
                    ibis_doc_model::SlideLink::Url(u) => Some(u.as_str()),
                    _ => None,
                };
                if is_raw_url_link_text(trimmed, target) {
                    push_issue(
                        report,
                        AccessibilityIssue::new(
                            AccessibilityRuleId::RawUrlLink,
                            loc.clone(),
                            preview_snippet(trimmed, 30),
                            format!("Link text '{trimmed}' is a raw URL; use descriptive text."),
                        ),
                        opts,
                    );
                } else if is_ambiguous_link_text(trimmed) {
                    push_issue(
                        report,
                        AccessibilityIssue::new(
                            AccessibilityRuleId::AmbiguousLinkText,
                            loc.clone(),
                            preview_snippet(trimmed, 30),
                            format!("Link text '{trimmed}' is ambiguous; describe the destination."),
                        ),
                        opts,
                    );
                }
                if !run.style.underline && look.color != Rgb::BLACK {
                    push_issue(
                        report,
                        AccessibilityIssue::new(
                            AccessibilityRuleId::ColorOnlyLink,
                            loc.clone(),
                            preview_snippet(trimmed, 30),
                            format!("Link '{trimmed}' has no underline and relies on color alone."),
                        ),
                        opts,
                    );
                }
            }
            let req = required_text_contrast(look.font_size, look.bold);
            let ratio = contrast_ratio(look.color, bg_rgb);
            if ratio < req && min_contrast.is_none_or(|(min_r, ..)| ratio < min_r) {
                min_contrast = Some((ratio, req, look.color, bg_rgb));
            }
        }
    }
    if let Some((ratio, req, fg, bg)) = min_contrast {
        let mut issue = AccessibilityIssue::new(
            AccessibilityRuleId::InsufficientContrast,
            loc.clone(),
            target_name,
            format!(
                "Text contrast ratio {:.2}:1 (#{:06X} on #{:06X}) is below {:.1}:1.",
                ratio,
                fg.0 & 0xFF_FFFF,
                bg.0 & 0xFF_FFFF,
                req,
            ),
        );
        issue.contrast = Some(((ratio * 100.0).round() as u32, (req * 100.0).round() as u32));
        push_issue(report, issue, opts);
    }
}

// =============================================================================
// XLSX Accessibility Scanner
// =============================================================================

pub fn check_xlsx_accessibility(pres: &Presentation) -> AccessibilityReport {
    check_xlsx_accessibility_with(pres, CheckOptions::default())
}

pub fn check_xlsx_accessibility_with(pres: &Presentation, opts: CheckOptions) -> AccessibilityReport {
    let mut report = AccessibilityReport::default();

    // 1. Workbook-level metadata (title & language, T16)
    let props = pres.workbook.as_ref().map(|w| &w.properties).unwrap_or(&pres.properties);
    check_doc_properties(props, &mut report, opts);

    let mut cells_scanned = 0usize;

    for (idx, slide) in pres.slides.iter().enumerate() {
        if report.truncated {
            break;
        }
        let sheet_name = slide.name.clone().unwrap_or_else(|| format!("Sheet{}", idx + 1));

        // 2. Default sheet name
        if is_default_sheet_name(&sheet_name) {
            push_issue(
                &mut report,
                AccessibilityIssue::new(
                    AccessibilityRuleId::DefaultSheetName,
                    IssueLocation::Xlsx {
                        sheet_id: slide.id,
                        sheet_index: idx,
                        sheet_name: sheet_name.clone(),
                        shape_id: None,
                        cell: None,
                    },
                    sheet_name.clone(),
                    format!("Worksheet '{sheet_name}' uses a default name."),
                ),
                opts,
            );
        }

        // 3. Shapes / images / charts / SmartArt alt text & contrast
        for shape in &slide.shapes {
            if report.truncated {
                break;
            }
            if matches!(shape.kind, ShapeKind::Sheet(_)) {
                continue;
            }
            let shape_name = slide
                .shape_names
                .get(&shape.id)
                .cloned()
                .unwrap_or_else(|| "Object".to_string());
            let loc = IssueLocation::Xlsx {
                sheet_id: slide.id,
                sheet_index: idx,
                sheet_name: sheet_name.clone(),
                shape_id: Some(shape.id),
                cell: None,
            };
            check_slide_shape_alt(slide, shape, &shape_name, &loc, &mut report, opts);
            let bg = shape.backdrop_rgb().unwrap_or(Rgb::WHITE);
            if let Some(tb) = shape.text_body() {
                scan_text_body_links_and_contrast(tb, bg, &shape_name, &loc, &mut report, opts);
            }
            if let ShapeKind::Auto(auto) = &shape.kind
                && let Some(stroke) = &auto.stroke
            {
                check_stroke_contrast(stroke.color.rgb, Rgb::WHITE, &shape_name, loc, &mut report, opts);
            }
        }

        // 4. Tables, hyperlinks, and cell contrast (sparse cells with budget cap for T26)
        if let Some(sheet) = sheet_of_slide(slide) {
            for table in &sheet.tables {
                if table.header_rows == 0 {
                    let tbl_name = if table.name.is_empty() {
                        "Table".to_string()
                    } else {
                        table.name.clone()
                    };
                    push_issue(
                        &mut report,
                        AccessibilityIssue::new(
                            AccessibilityRuleId::MissingTableHeader,
                            IssueLocation::Xlsx {
                                sheet_id: slide.id,
                                sheet_index: idx,
                                sheet_name: sheet_name.clone(),
                                shape_id: None,
                                cell: Some((table.range.first_row, table.range.first_column)),
                            },
                            format!("{sheet_name} / {tbl_name}"),
                            format!("Table '{tbl_name}' on '{sheet_name}' has no header row."),
                        ),
                        opts,
                    );
                }
            }

            // Build fast lookup for hyperlinks only (typically small)
            for hl in &sheet.hyperlinks {
                let row = hl.range.first_row;
                let col = hl.range.first_column;
                let cell_opt = sheet.cell(row, col);
                let cell_text = cell_opt.map(|c| c.text.as_str()).unwrap_or("");
                let target = hl.target.as_deref().or(hl.location.as_deref());
                let cell_ref = format!("{}{}", column_letters(col), row + 1);
                let loc = IssueLocation::Xlsx {
                    sheet_id: slide.id,
                    sheet_index: idx,
                    sheet_name: sheet_name.clone(),
                    shape_id: None,
                    cell: Some((row, col)),
                };
                if is_raw_url_link_text(cell_text, target) {
                    push_issue(
                        &mut report,
                        AccessibilityIssue::new(
                            AccessibilityRuleId::RawUrlLink,
                            loc.clone(),
                            format!("{sheet_name} {cell_ref}"),
                            format!("Hyperlink in {sheet_name}!{cell_ref} displays raw URL '{cell_text}'."),
                        ),
                        opts,
                    );
                } else if is_ambiguous_link_text(cell_text) {
                    push_issue(
                        &mut report,
                        AccessibilityIssue::new(
                            AccessibilityRuleId::AmbiguousLinkText,
                            loc.clone(),
                            format!("{sheet_name} {cell_ref}"),
                            format!("Hyperlink in {sheet_name}!{cell_ref} has ambiguous text '{cell_text}'."),
                        ),
                        opts,
                    );
                }
                if let Some(cell) = cell_opt
                    && let Some(style) = sheet.styles.get(cell.style as usize)
                    && !style.underline.enabled()
                    && style.color != Rgb::BLACK
                {
                    push_issue(
                        &mut report,
                        AccessibilityIssue::new(
                            AccessibilityRuleId::ColorOnlyLink,
                            loc,
                            format!("{sheet_name} {cell_ref}"),
                            format!("Hyperlink in {sheet_name}!{cell_ref} has no underline and relies on color alone."),
                        ),
                        opts,
                    );
                }
            }

            // Cell text & explicit border contrast (bounded by `max_cells_scanned` to stay well under 200ms on 600k-cell workbooks)
            for cell in &sheet.cells {
                if report.truncated || cells_scanned >= opts.max_cells_scanned {
                    if cells_scanned >= opts.max_cells_scanned {
                        report.truncated = true;
                    }
                    break;
                }
                cells_scanned += 1;
                let Some(style) = sheet.styles.get(cell.style as usize) else {
                    continue;
                };
                let bg = style.fill.unwrap_or(Rgb::WHITE);
                if !cell.text.trim().is_empty() {
                    let fg = style.color;
                    // Fast-path: black on white is always 21:1.
                    if !(fg == Rgb::BLACK && bg == Rgb::WHITE) {
                        let size_hp = if style.font_size == 0 { 1100 } else { style.font_size };
                        let req = required_text_contrast(size_hp, style.bold);
                        let ratio = contrast_ratio(fg, bg);
                        if ratio < req {
                            let cell_ref = format!("{}{}", column_letters(cell.column), cell.row + 1);
                            let mut issue = AccessibilityIssue::new(
                                AccessibilityRuleId::InsufficientContrast,
                                IssueLocation::Xlsx {
                                    sheet_id: slide.id,
                                    sheet_index: idx,
                                    sheet_name: sheet_name.clone(),
                                    shape_id: None,
                                    cell: Some((cell.row, cell.column)),
                                },
                                format!("{sheet_name} {cell_ref}"),
                                format!(
                                    "Cell {sheet_name}!{cell_ref} text contrast ratio {:.2}:1 (#{:06X} on #{:06X}) is below {:.1}:1.",
                                    ratio,
                                    fg.0 & 0xFF_FFFF,
                                    bg.0 & 0xFF_FFFF,
                                    req,
                                ),
                            );
                            issue.contrast = Some(((ratio * 100.0).round() as u32, (req * 100.0).round() as u32));
                            push_issue(&mut report, issue, opts);
                        }
                    }
                }
                // Explicit cell border non-text contrast (WCAG 1.4.11: >= 3.0:1; #417 T39)
                let mut worst_border: Option<(f64, Rgb)> = None;
                for border in [&style.top, &style.bottom, &style.left, &style.right].into_iter().flatten() {
                    if border.color == Rgb::BLACK && bg == Rgb::WHITE {
                        continue;
                    }
                    let ratio = contrast_ratio(border.color, bg);
                    if ratio < REQUIRED_NON_TEXT_CONTRAST
                        && worst_border.is_none_or(|(min_r, _)| ratio < min_r)
                    {
                        worst_border = Some((ratio, border.color));
                    }
                }
                if let Some((ratio, fg)) = worst_border {
                    let cell_ref = format!("{}{}", column_letters(cell.column), cell.row + 1);
                    let mut issue = AccessibilityIssue::new(
                        AccessibilityRuleId::InsufficientNonTextContrast,
                        IssueLocation::Xlsx {
                            sheet_id: slide.id,
                            sheet_index: idx,
                            sheet_name: sheet_name.clone(),
                            shape_id: None,
                            cell: Some((cell.row, cell.column)),
                        },
                        format!("{sheet_name} {cell_ref}"),
                        format!(
                            "Cell {sheet_name}!{cell_ref} border contrast ratio {:.2}:1 (#{:06X} on #{:06X}) is below 3.0:1.",
                            ratio,
                            fg.0 & 0xFF_FFFF,
                            bg.0 & 0xFF_FFFF,
                        ),
                    );
                    issue.contrast = Some(((ratio * 100.0).round() as u32, 300));
                    push_issue(&mut report, issue, opts);
                }
            }
        }
    }

    report
}

// =============================================================================
// PPTX Accessibility Scanner
// =============================================================================

pub fn check_pptx_accessibility(pres: &Presentation) -> AccessibilityReport {
    check_pptx_accessibility_with(pres, CheckOptions::default())
}

pub fn check_pptx_accessibility_with(pres: &Presentation, opts: CheckOptions) -> AccessibilityReport {
    let mut report = AccessibilityReport::default();

    // 1. Presentation-level metadata (title & language, T16)
    check_doc_properties(&pres.properties, &mut report, opts);

    let mut title_occurrences: HashMap<String, Vec<usize>> = HashMap::new();

    for (idx, slide) in pres.slides.iter().enumerate() {
        if report.truncated {
            break;
        }
        let slide_num = idx + 1;
        let slide_bg = match &slide.background {
            Fill::Solid(c) => c.rgb,
            _ => Rgb::WHITE,
        };

        // 2. Slide title presence (T11)
        if let Some(t) = slide_title(slide) {
            title_occurrences.entry(t).or_default().push(idx);
        } else {
            push_issue(
                &mut report,
                AccessibilityIssue::new(
                    AccessibilityRuleId::MissingSlideTitle,
                    IssueLocation::Pptx { slide_id: slide.id, slide_index: idx, shape_id: None },
                    format!("Slide {slide_num}"),
                    format!("Slide {slide_num} is missing a slide title."),
                ),
                opts,
            );
        }

        // 3. Shapes, images, charts, tables, links, contrast, captions
        for shape in &slide.shapes {
            if report.truncated {
                break;
            }
            let shape_name = slide
                .shape_names
                .get(&shape.id)
                .cloned()
                .unwrap_or_else(|| "Shape".to_string());
            let loc = IssueLocation::Pptx {
                slide_id: slide.id,
                slide_index: idx,
                shape_id: Some(shape.id),
            };
            let is_decorative = slide.decorative_shapes.contains(&shape.id);

            check_slide_shape_alt(slide, shape, &shape_name, &loc, &mut report, opts);

            match &shape.kind {
                ShapeKind::Picture(pic) => {
                    if let Some(clip) = &pic.clip
                        && !clip.options.has_captions()
                        && !is_decorative
                    {
                        push_issue(
                            &mut report,
                            AccessibilityIssue::new(
                                AccessibilityRuleId::MissingMediaCaptions,
                                loc.clone(),
                                format!("Slide {slide_num} / {shape_name}"),
                                format!("Slide {slide_num}: media '{shape_name}' is missing captions."),
                            ),
                            opts,
                        );
                    }
                    if let Some(stroke) = &pic.stroke {
                        check_stroke_contrast(stroke.color.rgb, slide_bg, &format!("Slide {slide_num} / {shape_name}"), loc.clone(), &mut report, opts);
                    }
                }
                ShapeKind::Auto(auto) => {
                    if let Some(stroke) = &auto.stroke {
                        check_stroke_contrast(stroke.color.rgb, slide_bg, &format!("Slide {slide_num} / {shape_name}"), loc.clone(), &mut report, opts);
                    }
                }
                ShapeKind::Line(stroke) => {
                    check_stroke_contrast(stroke.color.rgb, slide_bg, &format!("Slide {slide_num} / {shape_name}"), loc.clone(), &mut report, opts);
                }
                ShapeKind::Table(table) => {
                    if !table.style_options.first_row {
                        push_issue(
                            &mut report,
                            AccessibilityIssue::new(
                                AccessibilityRuleId::MissingTableHeader,
                                loc.clone(),
                                format!("Slide {slide_num} / {shape_name}"),
                                format!("Slide {slide_num}: table header row is not enabled."),
                            ),
                            opts,
                        );
                    }
                    let has_merge = table
                        .rows
                        .iter()
                        .any(|r| r.cells.iter().any(|c| c.column_span > 1 || c.row_span > 1));
                    if has_merge {
                        push_issue(
                            &mut report,
                            AccessibilityIssue::new(
                                AccessibilityRuleId::ComplexTable,
                                loc.clone(),
                                format!("Slide {slide_num} / {shape_name}"),
                                format!("Slide {slide_num}: table contains merged cells."),
                            ),
                            opts,
                        );
                    }
                    // Table cell text & border contrast (WCAG 1.4.3 / 1.4.11; #417 T39)
                    let mut border_low: Option<(f64, Rgb, Rgb)> = None;
                    let mut text_low_emitted = false;
                    for row in &table.rows {
                        for cell in &row.cells {
                            if cell.merged {
                                continue;
                            }
                            let cell_bg = cell.fill.backdrop_rgb().unwrap_or(slide_bg);
                            if !text_low_emitted {
                                let before = report.issues.len();
                                scan_text_body_links_and_contrast(
                                    &cell.text,
                                    cell_bg,
                                    &format!("Slide {slide_num} / {shape_name}"),
                                    &loc,
                                    &mut report,
                                    opts,
                                );
                                if report.issues[before..].iter().any(|i| i.rule == AccessibilityRuleId::InsufficientContrast) {
                                    text_low_emitted = true;
                                }
                            }
                            for border in [&cell.borders.top, &cell.borders.bottom, &cell.borders.left, &cell.borders.right]
                                .into_iter()
                                .flatten()
                            {
                                let ratio = contrast_ratio(border.color.rgb, cell_bg);
                                if ratio < REQUIRED_NON_TEXT_CONTRAST
                                    && border_low.is_none_or(|(min_r, ..)| ratio < min_r)
                                {
                                    border_low = Some((ratio, border.color.rgb, cell_bg));
                                }
                            }
                        }
                    }
                    if let Some((ratio, fg, bg)) = border_low {
                        let mut issue = AccessibilityIssue::new(
                            AccessibilityRuleId::InsufficientNonTextContrast,
                            loc.clone(),
                            format!("Slide {slide_num} / {shape_name}"),
                            format!(
                                "Slide {slide_num}: table border contrast ratio {:.2}:1 (#{:06X} on #{:06X}) is below 3.0:1.",
                                ratio,
                                fg.0 & 0xFF_FFFF,
                                bg.0 & 0xFF_FFFF,
                            ),
                        );
                        issue.contrast = Some(((ratio * 100.0).round() as u32, 300));
                        push_issue(&mut report, issue, opts);
                    }
                }
                _ => {}
            }

            // Text links & contrast
            let bg = shape.backdrop_rgb().unwrap_or(slide_bg);
            if let Some(tb) = shape.text_body() {
                scan_text_body_links_and_contrast(tb, bg, &format!("Slide {slide_num} / {shape_name}"), &loc, &mut report, opts);
            }

            // Shape-level hyperlink
            if let Some(link) = slide.shape_links.get(&shape.id) {
                let text = shape.text_body().map(|tb| tb.text()).unwrap_or_default();
                let target = match link {
                    ibis_doc_model::SlideLink::Url(u) => Some(u.as_str()),
                    _ => None,
                };
                if is_raw_url_link_text(&text, target) {
                    push_issue(
                        &mut report,
                        AccessibilityIssue::new(
                            AccessibilityRuleId::RawUrlLink,
                            loc,
                            format!("Slide {slide_num} / {}", preview_snippet(&text, 25)),
                            format!("Slide {slide_num}: linked shape displays raw URL."),
                        ),
                        opts,
                    );
                } else if is_ambiguous_link_text(&text) {
                    let label = if text.trim().is_empty() { shape_name.clone() } else { preview_snippet(&text, 25) };
                    push_issue(
                        &mut report,
                        AccessibilityIssue::new(
                            AccessibilityRuleId::AmbiguousLinkText,
                            loc,
                            format!("Slide {slide_num} / {label}"),
                            format!("Slide {slide_num}: linked shape uses ambiguous text '{label}'."),
                        ),
                        opts,
                    );
                }
            }
        }

        // 4. Reading order notice
        let content_count = slide
            .shapes
            .iter()
            .filter(|s| !slide.decorative_shapes.contains(&s.id))
            .count();
        if content_count >= 2 {
            push_issue(
                &mut report,
                AccessibilityIssue::new(
                    AccessibilityRuleId::CheckReadingOrder,
                    IssueLocation::Pptx { slide_id: slide.id, slide_index: idx, shape_id: None },
                    format!("Slide {slide_num}"),
                    format!("Slide {slide_num}: verify object reading order."),
                ),
                opts,
            );
        }
    }

    // 5. Duplicate slide titles (T11)
    let mut dup_entries: Vec<(usize, String)> = Vec::new();
    for (title, indices) in title_occurrences {
        if indices.len() > 1 {
            for idx in indices {
                dup_entries.push((idx, title.clone()));
            }
        }
    }
    dup_entries.sort_by_key(|(idx, _)| *idx);
    for (idx, title) in dup_entries {
        let slide = &pres.slides[idx];
        let slide_num = idx + 1;
        push_issue(
            &mut report,
            AccessibilityIssue::new(
                AccessibilityRuleId::DuplicateSlideTitle,
                IssueLocation::Pptx { slide_id: slide.id, slide_index: idx, shape_id: None },
                format!("Slide {slide_num}: {title}"),
                format!("Slide {slide_num} duplicates slide title '{title}'."),
            ),
            opts,
        );
    }

    report
}

fn check_slide_shape_alt(
    slide: &Slide,
    shape: &Shape,
    shape_name: &str,
    loc: &IssueLocation,
    report: &mut AccessibilityReport,
    opts: CheckOptions,
) {
    let is_decorative = slide.decorative_shapes.contains(&shape.id)
        || matches!(&shape.kind, ShapeKind::Picture(p) if p.decorative);
    if is_decorative {
        return;
    }

    let needs_alt = match &shape.kind {
        ShapeKind::Picture(_)
        | ShapeKind::Chart(_)
        | ShapeKind::Placeholder(
            ibis_doc_model::Placeholder::Diagram
            | ibis_doc_model::Placeholder::Chart
            | ibis_doc_model::Placeholder::Picture(_),
        ) => true,
        ShapeKind::Auto(auto) => !auto.text.as_ref().is_some_and(|tb| !tb.text().trim().is_empty()),
        ShapeKind::TextBox(tb) => tb.text().trim().is_empty(),
        _ => false,
    };
    if !needs_alt {
        return;
    }

    let alt_entry = slide.shape_alt_texts.get(&shape.id).or_else(|| match &shape.kind {
        ShapeKind::Picture(p) => Some(&p.alt_text),
        _ => None,
    });
    match alt_entry.and_then(|a| combined_alt_text(&a.title, &a.description)) {
        None => {
            push_issue(
                report,
                AccessibilityIssue::new(
                    AccessibilityRuleId::MissingAltText,
                    loc.clone(),
                    shape_name,
                    AccessibilityRuleId::MissingAltText.en_desc(),
                ),
                opts,
            );
        }
        Some(alt) if is_placeholder_alt_text(alt) => {
            push_issue(
                report,
                AccessibilityIssue::new(
                    AccessibilityRuleId::PlaceholderAltText,
                    loc.clone(),
                    shape_name,
                    format!("Alternative text '{alt}' appears to be a file name or placeholder."),
                ),
                opts,
            );
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrast_ratio_matches_wcag21_formula() {
        let round2 = |v: f64| (v * 100.0).round() / 100.0;
        assert_eq!(round2(contrast_ratio(Rgb::BLACK, Rgb::WHITE)), 21.00);
        assert_eq!(round2(contrast_ratio(Rgb(0x777777), Rgb::WHITE)), 4.48);
        assert_eq!(round2(contrast_ratio(Rgb(0x767676), Rgb::WHITE)), 4.54);
        assert!(contrast_ratio(Rgb(0x777777), Rgb::WHITE) < 4.5);
        assert!(contrast_ratio(Rgb(0x767676), Rgb::WHITE) >= 4.5);
        assert_eq!(required_text_contrast(1800, false), 3.0);
        assert_eq!(required_text_contrast(1400, true), 3.0);
        assert_eq!(required_text_contrast(1400, false), 4.5);
    }

    #[test]
    fn placeholder_alt_text_detection() {
        for bad in ["image.png", "IMG_0012.JPG", "図1", "Figure 3", "写真", "   ", "pic_01.webp", "123"] {
            assert!(is_placeholder_alt_text(bad), "expected placeholder: {bad:?}");
        }
        for good in ["図1 売上の推移", "Figure 3: Quarterly revenue growth", "会社ロゴ", "売上推移グラフ"] {
            assert!(!is_placeholder_alt_text(good), "expected meaningful alt: {good:?}");
        }
    }

    #[test]
    fn link_text_classification() {
        for amb in ["こちら", "詳細", "ここ", "ここをクリック", "click here", "more", "details"] {
            assert!(is_ambiguous_link_text(amb), "expected ambiguous: {amb:?}");
        }
        assert!(is_raw_url_link_text("https://example.com/report", None));
        assert!(is_raw_url_link_text("http://example.org", None));
        assert!(is_meaningful_link_text("2026年度 事業計画書"));
        assert!(is_meaningful_link_text("Annual accessibility guidelines"));
    }
}
