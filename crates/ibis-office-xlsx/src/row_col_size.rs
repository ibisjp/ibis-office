// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! 行の高さ・列の幅（Row Height & Column Width）の数値指定パネル・コマンド.

use gpui_kit::component::input::InputState;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::*;
use crate::shell::palette::rgb;
use ibis_doc_model::{EMU_PER_POINT, Emu, sheet_command::Axis};

use super::dedupe_edit::column_name;
use super::line_ranges::{LineSpan, LineUse};
use crate::shell::chrome::{ShownNumber, SidebarPanel, SpinnerSpec, Typed};
use crate::shell::editor::BaseEditor;
use crate::shell::i18n::text;
use crate::ext::*;

/// 行の高さ・列の幅の設定パネル.
pub struct RowColSizePanel {
    pub axis: Axis,
    pub(crate) value: Entity<InputState>,
    /// The size of the first line as the sheet has it (EMU) and as the field shows it (pt, or characters of 6.4 pt): pressing Enter
    /// without an edit writes the exact size, not the two digits shown.
    number: ShownNumber,
    /// The lines selected when it opened.
    pub(crate) lines: Vec<LineSpan>,
    pub(crate) message: String,
    _subscription: Subscription,
}

/// The digits a row height (pt) and a column width (characters) are shown with.
fn spec_for(axis: Axis) -> SpinnerSpec {
    match axis {
        Axis::Rows => SpinnerSpec::new(1.0, 6).decimals(2),
        Axis::Columns => SpinnerSpec::new(1.0, 6).decimals(2),
    }
}

#[ibis_office_macros::editor_ext(RowColSize)]
impl BaseEditor {
    /// 行の高さパネルを開く (`xlsx.row-height`)
    pub fn open_row_height_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_row_col_size_panel(Axis::Rows, window, cx);
    }

    /// 列の幅パネルを開く (`xlsx.column-width`)
    pub fn open_column_width_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_row_col_size_panel(Axis::Columns, window, cx);
    }

    fn open_row_col_size_panel(&mut self, axis: Axis, window: &mut Window, cx: &mut Context<Self>) {
        if self.protection_refuses(super::protection::size_guard(axis), cx) {
            return;
        }
        let Some(lines) = self.command_lines(axis, LineUse::Joined, cx) else { return };
        let Some((_, sheet)) = self.current_sheet() else { return };
        let (sizes, default, fallback, per_unit) = match axis {
            Axis::Rows => (&sheet.rows, sheet.default_row, 238_125, EMU_PER_POINT as f64), // 18.75 pt
            // 1文字あたり約 7 pt (約 54 pt = 8.43 文字)
            Axis::Columns => (&sheet.columns, sheet.default_column, 685_800, EMU_PER_POINT as f64 * 6.4), // 54 pt
        };
        let fallback = if default > 0 { default } else { fallback };
        // The lines past the ones the sheet holds all have the default size: one of them stands for the rest.
        let held = sizes.len() as u32;
        let shown: Vec<u32> = lines.iter().flat_map(|&(first, last)| first..=last.min(held.max(first))).collect();
        let size = |line: &u32| sizes.get(*line as usize).copied().filter(|&v| v > 0).unwrap_or(fallback) as i64;
        let number = ShownNumber::of(&shown, size, per_unit, spec_for(axis));

        let input = number.input(window, cx);
        input.update(cx, |i, cx| i.focus(window, cx));
        let subscription = crate::shell::dialog::on_field_enter(&input, window, cx, |this, _, _, cx| this.apply_row_col_size(cx));

        self.wb_mut().panels.row_col_size = Some(RowColSizePanel {
            axis,
            value: input,
            number,
            lines,
            message: String::new(),
            _subscription: subscription,
        });
        self.sidebar_open = true;
        cx.notify();
    }

    /// 行の高さ（pt単位）を直接設定
    pub(crate) fn set_selected_row_height(&mut self, height_pt: f32, cx: &mut Context<Self>) {
        let size = (height_pt.clamp(0.0, super::headers::MAX_ROW_HEIGHT_PT) * EMU_PER_POINT as f32).round() as Emu;
        if let Some(lines) = self.command_lines(Axis::Rows, LineUse::Joined, cx) {
            self.set_line_sizes(Axis::Rows, &lines, size, cx);
        }
    }

    /// 列の幅（文字数単位）を直接設定
    pub(crate) fn set_selected_column_width(&mut self, width_chars: f32, cx: &mut Context<Self>) {
        let size = (width_chars.clamp(0.0, super::headers::MAX_COLUMN_WIDTH_CHARS) * 6.4 * EMU_PER_POINT as f32).round() as Emu;
        if let Some(lines) = self.command_lines(Axis::Columns, LineUse::Joined, cx) {
            self.set_line_sizes(Axis::Columns, &lines, size, cx);
        }
    }

    /// パネルで入力された数値を適用
    pub fn apply_row_col_size(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.sheet_state().and_then(|s| s.panels.row_col_size.as_ref()) else { return };
        let (axis, lines) = (p.axis, p.lines.clone());
        let typed = p.number.resolve(p.value.read(cx).value().as_ref());
        let emu: Emu = match typed {
            Typed::Value(emu) if emu >= 0.0 => match axis {
                Axis::Rows => emu.min(409. * EMU_PER_POINT as f64) as Emu,
                Axis::Columns => emu.min(255. * 6.4 * EMU_PER_POINT as f64) as Emu,
            },
            // The sizes differ and none was typed: each line keeps its own.
            Typed::Untouched => return cx.notify(),
            _ => {
                if let Some(p) = self.wb_mut().panels.row_col_size.as_mut() {
                    p.message = text("_xlsx.enter-a-valid-number").to_string();
                }
                return cx.notify();
            }
        };

        self.set_line_sizes(axis, &lines, emu, cx);
        if let Some(p) = self.wb_mut().panels.row_col_size.as_mut() {
            p.message = text("_xlsx.applied").to_string();
        }
        cx.notify();
    }

    pub(crate) fn close_row_col_size_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(s) = self.sheet_state_mut() {
            s.panels.row_col_size = None;
        }
        self.close_dialog(window, cx);
    }

    pub fn row_col_size_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let p = self.sheet_state()?.panels.row_col_size.as_ref()?;
        let axis = p.axis;
        let title = match axis {
            Axis::Rows => text("_xlsx.row-height"),
            Axis::Columns => text("_xlsx.column-width"),
        };
        let label = match axis {
            Axis::Rows => text("_xlsx.row-height-pt"),
            Axis::Columns => text("_xlsx.column-width-chars"),
        };
        let (unit, name): (_, fn(u32) -> String) = match axis {
            Axis::Rows => (text("_xlsx.row"), |line| (line + 1).to_string()),
            Axis::Columns => (text("_xlsx.column"), |line| column_name(line).to_string()),
        };
        let spans: Vec<String> = p.lines.iter().map(|&(first, last)| format!("{}-{}", name(first), name(last))).collect();
        let span_text = format!("{unit} {}", spans.join(", "));
        let message = p.message.clone();
        // Row height in points (0–409), column width in characters (0–255), as `apply_row_col_size` clamps them.
        let spec = match axis {
            Axis::Rows => crate::shell::chrome::SpinnerSpec::new(1.0, 5).range(0.0, 409.0),
            Axis::Columns => crate::shell::chrome::SpinnerSpec::new(1.0, 5).range(0.0, 255.0),
        };

        let mut body = crate::shell::chrome::panel_form().gap(px(12.))
            .p_0().child(div().text_sm().text_color(cx.theme().muted_foreground).child(span_text))
            .child(
                v_flex().gap(px(4.))
                    .child(crate::shell::chrome::text_field_row(label, crate::shell::chrome::text_field(&p.value).full_width().when_unit(matches!(axis, Axis::Rows), "pt", px(20.)).spinner("row-col-size-value", spec, cx, |this, _, _, cx| this.apply_row_col_size(cx)))),
            );

        if !message.is_empty() {
            body = body.child(div().text_sm().text_color(rgb(0x107c41)).child(message));
        }

        let presets = match axis {
            Axis::Rows => vec![(crate::shell::chrome::number_text("13.5 pt"), 13.5f32), (text("xlsx.size.preset-default-row").to_string(), 18.75), ("24 pt".to_string(), 24.0), ("30 pt".to_string(), 30.0)],
            Axis::Columns => vec![
                (crate::shell::i18n::plural("xlsx.size.preset-chars", Some(4), &[]), 4.0f32),
                (text("xlsx.size.preset-default-column").to_string(), 8.43),
                (crate::shell::i18n::plural("xlsx.size.preset-chars", Some(12), &[]), 12.0),
                (crate::shell::i18n::plural("xlsx.size.preset-chars", Some(20), &[]), 20.0),
            ],
        };

        let mut preset_row = h_flex().gap(px(6.)).flex_wrap();
        for (name, val) in presets {
            preset_row = preset_row.child(
                crate::shell::chrome::action_button(format!("preset-{val}"))
                    .small()
                    .label(name)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(p) = this.sheet_state().and_then(|s| s.panels.row_col_size.as_ref()) {
                            p.value.update(cx, |i, cx| i.set_value(crate::shell::chrome::number_text(format!("{val}")), window, cx));
                        }
                        this.apply_row_col_size(cx);
                    })),
            );
        }

        body = body.child(v_flex().gap(px(4.)).child(div().text_sm().text_color(cx.theme().muted_foreground).child(text("_xlsx.presets"))).child(preset_row));
        let panel_actions = crate::shell::chrome::action_bar()
                .action(
                    crate::shell::chrome::ActionDefinition::new("row-col-size-apply", "", crate::shell::chrome::ActionButtonKind::Primary)
                        .label(text("_xlsx.apply"))
                        .on_click(cx.listener(|this, _, _, cx| this.apply_row_col_size(cx))),
                )

            .action(crate::shell::chrome::dialog_cancel_definition(cx));
        Some(SidebarPanel::with_footer(title, body.into_any_element(), panel_actions))
    }
}
