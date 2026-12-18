// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! アクセシビリティ チェック (Check Accessibility: XLSX-SEC-021, #417):
//! 共通規則エンジン (`ibis_formats::accessibility`) でワークブック全体を検査し、
//! 該当シート・セル・オブジェクトへのフォーカスを支援する。

use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ibis_doc_model::sheet::CellRange;
use ibis_doc_model::sheet_calc::sheet_of_slide;
use ibis_doc_model::{Command, Edge, Rgb, ShapeId, ShapeKind, SheetCommand, SlideId, StyleChange};
pub(crate) use ibis_formats::accessibility::{
    AccessibilityRuleId, AccessibilitySeverity as IssueSeverity, IssueLocation,
    REQUIRED_NON_TEXT_CONTRAST, contrast_ratio, fix_contrast_rgb, fix_contrast_sheet_theme,
    fix_contrast_theme_ref, required_text_contrast,
};

use crate::shell::chrome::SidebarPanel;
use crate::shell::editor::BaseEditor;
use crate::shell::i18n::text;
use crate::ext::*;

/// 検出されたアクセシビリティの問題
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessibilityIssue {
    pub rule: AccessibilityRuleId,
    pub(crate) severity: IssueSeverity,
    pub(crate) sheet_id: SlideId,
    pub(crate) sheet_index: usize,
    pub(crate) sheet_name: String,
    pub(crate) shape_id: Option<ShapeId>,
    pub(crate) cell: Option<(u32, u32)>,
    pub title: String,
    pub target_name: String,
    pub(crate) description: String,
}

/// ワークブックのアクセシビリティ検査結果
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccessibilityReport {
    pub errors: Vec<AccessibilityIssue>,
    pub warnings: Vec<AccessibilityIssue>,
    pub tips: Vec<AccessibilityIssue>,
    pub truncated: bool,
}

impl AccessibilityReport {
    pub(crate) fn is_clean(&self) -> bool {
        self.errors.is_empty() && self.warnings.is_empty()
    }

    #[allow(dead_code)]
    pub(crate) fn total_issues(&self) -> usize {
        self.errors.len() + self.warnings.len() + self.tips.len()
    }
}

/// ワークブック全体を共通エンジン (`ibis_formats::accessibility`) でスキャンする (#417 L4)。
pub(crate) fn check_accessibility(p: &ibis_doc_model::Presentation) -> AccessibilityReport {
    let shared = ibis_formats::accessibility::check_xlsx_accessibility(p);
    let fallback_slide = p.slides.first().map(|s| s.id).unwrap_or(SlideId(0));
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let mut tips = Vec::new();

    for item in shared.issues {
        let (sheet_id, sheet_index, sheet_name, shape_id, cell) = match item.location {
            IssueLocation::Xlsx { sheet_id, sheet_index, sheet_name, shape_id, cell } => {
                (sheet_id, sheet_index, sheet_name, shape_id, cell)
            }
            _ => (fallback_slide, 0, String::new(), None, None),
        };
        let title = text(item.rule.title_key()).to_string();
        let target_name = crate::shell::i18n::localize_accessibility_target(&item.target_name);
        let issue = AccessibilityIssue {
            rule: item.rule,
            severity: item.severity,
            sheet_id,
            sheet_index,
            sheet_name,
            shape_id,
            cell,
            title,
            target_name,
            description: text(item.rule.desc_key()).to_string(),
        };
        match item.severity {
            IssueSeverity::Error => errors.push(issue),
            IssueSeverity::Warning => warnings.push(issue),
            IssueSeverity::Notice => tips.push(issue),
        }
    }

    AccessibilityReport { errors, warnings, tips, truncated: shared.truncated }
}

/// サイドバーに表示するアクセシビリティ チェック パネル
pub struct AccessibilityPanel {
    pub report: AccessibilityReport,
    pub selected_issue: Option<usize>,
    pub(crate) message: String,
}

#[ibis_office_macros::editor_ext(AccessibilityPanelExt)]
impl BaseEditor {
    /// アクセシビリティ チェック パネルを開く
    pub fn open_xlsx_accessibility_panel(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let report = check_accessibility(self.presentation());
        let panel = AccessibilityPanel {
            report,
            selected_issue: None,
            message: String::new(),
        };

        let state = self.wb_mut();
        state.close_settings();
        state.panels.accessibility = Some(panel);
        self.sidebar_open = true;
        self.promote_right_pane("xlsx_accessibility_panel");
        cx.notify();
    }

    pub fn is_xlsx_accessibility_panel_open(&self) -> bool {
        self.wb().panels.accessibility.is_some()
    }

    pub fn xlsx_accessibility_issue_count(&self) -> usize {
        self.wb().panels.accessibility.as_ref().map_or(0, |p| p.report.total_issues())
    }

    pub fn xlsx_accessibility_selected(&self) -> Option<usize> {
        self.wb().panels.accessibility.as_ref().and_then(|p| p.selected_issue)
    }

    pub fn find_xlsx_accessibility_issue(
        &self,
        sheet_id: SlideId,
        cell: Option<(u32, u32)>,
        shape_id: Option<ShapeId>,
        rule: AccessibilityRuleId,
    ) -> Option<usize> {
        let p = self.wb().panels.accessibility.as_ref()?;
        p.report
            .errors
            .iter()
            .chain(p.report.warnings.iter())
            .chain(p.report.tips.iter())
            .position(|i| i.sheet_id == sheet_id && i.cell == cell && i.shape_id == shape_id && i.rule == rule)
    }

    /// 再検査を実行
    pub fn recheck_xlsx_accessibility(&mut self, cx: &mut Context<Self>) {
        let report = check_accessibility(self.presentation());
        if let Some(p) = self.wb_mut().panels.accessibility.as_mut() {
            p.report = report;
            p.selected_issue = None;
            p.message = text("xlsx.accessibility.recheck-done").to_string();
            cx.notify();
        }
    }

    /// 問題のあるシートおよびセル・図形にジャンプ（フォーカス）
    pub fn jump_to_xlsx_accessibility_issue(&mut self, issue_idx: usize, cx: &mut Context<Self>) {
        let issue = {
            let Some(p) = self.wb().panels.accessibility.as_ref() else { return };
            let all: Vec<_> = p.report.errors.iter().chain(p.report.warnings.iter()).chain(p.report.tips.iter()).cloned().collect();
            if issue_idx < all.len() {
                all[issue_idx].clone()
            } else {
                return;
            }
        };

        // シートの切り替え
        self.set_current_slide(issue.sheet_id);

        // セルの選択
        if let Some((row, col)) = issue.cell {
            let wb = self.wb_mut();
            wb.cells.insert(issue.sheet_id, (col, row));
            wb.cell_ends.remove(&issue.sheet_id);
        }

        // 図形の選択
        if let Some(shape_id) = issue.shape_id {
            self.selection = Some(shape_id);
        }

        if let Some(p) = self.wb_mut().panels.accessibility.as_mut() {
            p.selected_issue = Some(issue_idx);
        }

        cx.notify();
    }

    /// コントラスト不足（セル文字色・セル罫線・図形テキスト/線）を WCAG 2.1 AA 基準へ 1 手で修正（Undo/Redo・テーマ色維持対応; #417 D8 / T39）
    pub fn fix_xlsx_accessibility_contrast(&mut self, issue_idx: usize, cx: &mut Context<Self>) -> bool {
        let issue = {
            let Some(p) = self.wb().panels.accessibility.as_ref() else { return false };
            let all: Vec<_> = p.report.errors.iter().chain(p.report.warnings.iter()).chain(p.report.tips.iter()).cloned().collect();
            let Some(item) = all.get(issue_idx).cloned() else { return false };
            item
        };
        if !matches!(
            issue.rule,
            AccessibilityRuleId::InsufficientContrast | AccessibilityRuleId::InsufficientNonTextContrast
        ) {
            return false;
        }
        self.jump_to_xlsx_accessibility_issue(issue_idx, cx);

        let theme_colors: Vec<(String, Rgb)> = self
            .presentation()
            .workbook
            .as_ref()
            .filter(|w| !w.theme_colors.is_empty())
            .map(|w| w.theme_colors.clone())
            .unwrap_or_else(|| self.presentation().theme_colors.clone());
        let Some(slide) = self.presentation().slides.iter().find(|s| s.id == issue.sheet_id) else {
            return false;
        };
        let mut commands: Vec<Command> = Vec::new();

        if let Some((row, col)) = issue.cell
            && let Some(sheet) = sheet_of_slide(slide)
            && let Some(cell) = sheet.cell(row, col)
            && let Some(style) = sheet.styles.get(cell.style as usize)
        {
            let bg = style.fill.unwrap_or(Rgb::WHITE);
            let range = CellRange {
                first_row: row,
                last_row: row,
                first_column: col,
                last_column: col,
            };
            match issue.rule {
                AccessibilityRuleId::InsufficientContrast => {
                    let size_hp = if style.font_size == 0 { 1100 } else { style.font_size };
                    let req = required_text_contrast(size_hp, style.bold);
                    if contrast_ratio(style.color, bg) < req {
                        let change = if let Some(tc) = style.color_theme
                            && let Some((rgb, fixed_tc)) =
                                fix_contrast_sheet_theme(tc, bg, req, &theme_colors)
                        {
                            StyleChange::ColorTheme(rgb, fixed_tc)
                        } else {
                            StyleChange::Color(fix_contrast_rgb(style.color, bg, req))
                        };
                        commands.push(Command::Sheet(SheetCommand::SetFormat {
                            sheet: issue.sheet_id,
                            ranges: vec![range],
                            change,
                        }));
                    }
                }
                AccessibilityRuleId::InsufficientNonTextContrast => {
                    let edges = [
                        (Edge::Top, &style.top),
                        (Edge::Bottom, &style.bottom),
                        (Edge::Left, &style.left),
                        (Edge::Right, &style.right),
                    ];
                    for (edge, border_opt) in edges {
                        if let Some(border) = border_opt
                            && contrast_ratio(border.color, bg) < REQUIRED_NON_TEXT_CONTRAST
                        {
                            let mut fixed = border.clone();
                            fixed.color = fix_contrast_rgb(border.color, bg, REQUIRED_NON_TEXT_CONTRAST);
                            commands.push(Command::Sheet(SheetCommand::SetFormat {
                                sheet: issue.sheet_id,
                                ranges: vec![range],
                                change: StyleChange::Border(edge, Some(fixed)),
                            }));
                        }
                    }
                }
                _ => {}
            }
        } else if let Some(shape_id) = issue.shape_id
            && let Some(shape) = slide.shapes.iter().find(|s| s.id == shape_id)
        {
            match issue.rule {
                AccessibilityRuleId::InsufficientContrast => {
                    let shape_bg = shape.backdrop_rgb().unwrap_or(Rgb::WHITE);
                    if let Some(tb) = shape.text_body() {
                        let mut new_tb = tb.clone();
                        let mut changed = false;
                        for p in &mut new_tb.paragraphs {
                            for r in &mut p.runs {
                                if r.text.trim().is_empty() {
                                    continue;
                                }
                                let look = new_tb.style.with_run(&r.style);
                                let req = required_text_contrast(look.font_size, look.bold);
                                if contrast_ratio(look.color, shape_bg) < req {
                                    if let Some(tr) = r.style.color_theme.or(new_tb.style.color_theme)
                                        && let Some((rgb, fixed_tr)) =
                                            fix_contrast_theme_ref(tr, shape_bg, req, &theme_colors)
                                    {
                                        r.style.color = Some(rgb);
                                        r.style.color_theme = Some(fixed_tr);
                                    } else {
                                        r.style.color = Some(fix_contrast_rgb(look.color, shape_bg, req));
                                        r.style.color_theme = None;
                                    }
                                    changed = true;
                                }
                            }
                        }
                        if changed {
                            commands.push(Command::SetTextBody {
                                slide: issue.sheet_id,
                                shape: shape_id,
                                body: new_tb,
                            });
                        }
                    }
                }
                AccessibilityRuleId::InsufficientNonTextContrast => {
                    let existing_stroke = match &shape.kind {
                        ShapeKind::Auto(a) => a.stroke.clone(),
                        ShapeKind::Picture(p) => p.stroke.clone(),
                        ShapeKind::Line(s) => Some(s.clone()),
                        _ => None,
                    };
                    if let Some(mut stroke) = existing_stroke
                        && contrast_ratio(stroke.color.rgb, Rgb::WHITE) < REQUIRED_NON_TEXT_CONTRAST
                    {
                        if let Some(tr) = stroke.color.theme
                            && let Some((rgb, fixed_tr)) = fix_contrast_theme_ref(
                                tr,
                                Rgb::WHITE,
                                REQUIRED_NON_TEXT_CONTRAST,
                                &theme_colors,
                            )
                        {
                            stroke.color.rgb = rgb;
                            stroke.color.theme = Some(fixed_tr);
                        } else {
                            stroke.color.rgb =
                                fix_contrast_rgb(stroke.color.rgb, Rgb::WHITE, REQUIRED_NON_TEXT_CONTRAST);
                            stroke.color.theme = None;
                        }
                        commands.push(Command::SetStroke {
                            slide: issue.sheet_id,
                            shape: shape_id,
                            stroke: Some(stroke),
                        });
                    }
                }
                _ => {}
            }
        }

        if commands.is_empty() {
            return false;
        }
        let batch = if commands.len() == 1 {
            commands.remove(0)
        } else {
            Command::Batch(commands)
        };
        crate::document_values::FIX_CONTRAST.run(self, batch, cx);
        self.recheck_xlsx_accessibility(cx);
        true
    }

    /// サイドバーのアクセシビリティ チェック パネル UI 要素
    pub fn xlsx_accessibility_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let panel = self.wb().panels.accessibility.as_ref()?;
        let report = panel.report.clone();
        let selected_idx = panel.selected_issue;
        let msg = panel.message.clone();

        let header = v_flex()
            .gap_1()
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(text("xlsx.accessibility.desc").to_string()),
            );

        let is_clean = report.is_clean();

        let clean_box = is_clean.then(|| {
            let passed_label = text("xlsx.accessibility.passed");
            v_flex()
                .id("xlsx-accessibility-passed")
                .role(gpui_kit::Role::Status)
                .aria_label(passed_label.clone())
                .p_3()
                .gap_1()
                .rounded_md()
                .border_1()
                .border_color(cx.theme().primary.opacity(0.3))
                .bg(cx.theme().primary.opacity(0.08))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_sm()
                        .text_color(cx.theme().primary)
                        .child(passed_label.to_string()),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(text("xlsx.accessibility.passed-sub").to_string()),
                )
        });

        let mut issues_list = v_flex()
            .id("xlsx-accessibility-items")
            .role(gpui_kit::Role::List)
            .aria_label(text("xlsx.accessibility.title"))
            .accessibility_id("xlsx-accessibility-items")
            .gap_2();

        let all_issues: Vec<_> = report.errors.iter().chain(report.warnings.iter()).chain(report.tips.iter()).cloned().collect();
        let total_issues = all_issues.len();
        let truncated = report.truncated || total_issues > 200;

        for (ix, issue) in all_issues.iter().take(200).enumerate() {
            let is_selected = selected_idx == Some(ix);
            let is_error = issue.severity == IssueSeverity::Error;
            let is_warning = issue.severity == IssueSeverity::Warning;
            let title = issue.title.clone();
            let target_name = issue.target_name.clone();
            let desc = issue.description.clone();

            let border_color = if is_selected {
                cx.theme().primary
            } else if is_error {
                cx.theme().danger.opacity(0.4)
            } else if is_warning {
                cx.theme().warning.opacity(0.4)
            } else {
                cx.theme().border
            };

            let bg_color = if is_selected {
                cx.theme().primary.opacity(0.08)
            } else if is_error {
                cx.theme().danger.opacity(0.04)
            } else {
                cx.theme().background
            };

            let can_fix_contrast = matches!(
                issue.rule,
                AccessibilityRuleId::InsufficientContrast | AccessibilityRuleId::InsufficientNonTextContrast
            );
            let sev_label = text(issue.severity.i18n_key());
            let card_aria_label = if target_name.is_empty() {
                format!("{sev_label}: {title}")
            } else {
                format!("{sev_label}: {title} — {target_name}")
            };
            let card_aria_desc = desc.clone();
            let has_target = !target_name.is_empty();
            let item = v_flex().w_full().min_w_0().overflow_hidden()
                .id(("xlsx-acc-issue", ix))
                .role(gpui_kit::Role::ListItem)
                .aria_label(card_aria_label)
                .aria_description(card_aria_desc)
                .accessibility_id(format!("xlsx-acc-issue-{ix}"))
                .p_2()
                .gap_1()
                .rounded_md()
                .border_1()
                .border_color(border_color)
                .bg(bg_color)
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _window, cx| {
                    this.jump_to_xlsx_accessibility_issue(ix, cx);
                }))
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_sm()
                        .text_color(if is_error {
                            cx.theme().danger
                        } else if is_warning {
                            cx.theme().warning
                        } else {
                            cx.theme().foreground
                        })
                        .child(title),
                )
                .when(has_target, |el| {
                    el.child(
                        div()
                            .w_full()
                            .min_w_0()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(target_name),
                    )
                })
                .child(
                    div()
                        .w_full()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .min_w_0().overflow_hidden().child(desc),
                )
                .child(
                    h_flex()
                        .w_full()
                        .flex_wrap()
                        .gap_1()
                        .items_center()
                        .pt(px(2.))
                        .when(can_fix_contrast, |el| {
                            el.child(
                                crate::shell::chrome::action_button(("xlsx-acc-fix-contrast", ix))
                                    .label(text("a11y.fix.contrast"))
                                    .small()
                                    .on_click(cx.listener(move |this, _, _window, cx| {
                                        cx.stop_propagation();
                                        this.fix_xlsx_accessibility_contrast(ix, cx);
                                    })),
                            )
                        })
                        .child(
                            crate::shell::chrome::action_button(("jump-issue", ix))
                                .label(text("_shell.view"))
                                .small()
                                .on_click(cx.listener(move |this, _, _window, cx| {
                                    this.jump_to_xlsx_accessibility_issue(ix, cx);
                                })),
                        ),
                );

            issues_list = issues_list.child(item);
        }

        let bottom_actions = crate::shell::chrome::action_bar()
            .action(
                crate::shell::chrome::ActionDefinition::new("access-recheck", "", crate::shell::chrome::ActionButtonKind::Normal)
                    .label(text("xlsx.accessibility.recheck"))
                    .on_click(cx.listener(|this, _, _, cx| this.recheck_xlsx_accessibility(cx))),
            );

        let content = crate::shell::chrome::navigable_panel_list(
            v_flex()
                .id("xlsx-accessibility-list")
                .p_4()
                .gap_3()
                .p_0(),
            cx,
            total_issues,
            |this, delta, count| {
                if let Some(p) = this.wb_mut().panels.accessibility.as_mut() {
                    p.selected_issue = crate::shell::chrome::step_list_index(p.selected_issue, delta, count);
                }
            },
            move |this, cx| {
                let idx = this
                    .wb()
                    .panels
                    .accessibility
                    .as_ref()
                    .and_then(|p| p.selected_issue)
                    .unwrap_or(0)
                    .min(total_issues - 1);
                this.jump_to_xlsx_accessibility_issue(idx, cx);
            },
        )
            .child(header)
            .when(!msg.is_empty(), |el| {
                el.child(
                    div()
                        .p_2()
                        .rounded_md()
                        .bg(cx.theme().primary.opacity(0.1))
                        .text_sm()
                        .text_color(cx.theme().primary)
                        .child(msg),
                )
            })
            .when(truncated, |el| {
                el.child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(text("a11y.truncated").to_string()),
                )
            })
            .children(clean_box)
            .child(issues_list)
            .child(div().h_2());

        let panel_terminal_actions = bottom_actions;
        Some(SidebarPanel::with_footer(text("xlsx.accessibility.title"), content.into_any_element(), panel_terminal_actions))
    }
}
