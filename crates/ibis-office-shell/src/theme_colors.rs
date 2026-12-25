// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! One palette-selection dialog and one custom-color editor for all three formats.
use gpui_kit::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::component::h_flex;
use crate::{chrome, editor::BaseEditor, format::with_format, i18n::text};
use ibis_doc_model::Rgb;

#[derive(Default)]
pub struct ThemeColorsUi {
    pub editing: bool,
    /// The panel shows the theme's fonts only (Theme Fonts → Customize Fonts…, GitHub #491), not its colours.
    pub fonts_only: bool,
    /// The list of palettes (#456: the shared table).
    pub table: crate::chrome::virtual_table::TableState,
}
/// The label column of the custom colour editor is 1.6 times the usual width (2026-11-04 user).
const COLOR_LABEL_SCALE:f32=1.6;
/// The rows of Customize Fonts… (GitHub #491): the input of `ThemePanel::fonts` each shows and its words, heading then body, as Word's Create New Theme
/// Fonts lists them (Latin, East Asian, complex script).
const FONT_ROWS:[(usize,&str,&str);6]=[
    (0,"theme-font-heading-latin","pptx.theme-panel.heading-font-latin"),
    (1,"theme-font-heading-east-asian","pptx.theme-panel.heading-font-east-asian"),
    (4,"theme-font-heading-complex","pptx.theme-panel.heading-font-complex"),
    (2,"theme-font-body-latin","pptx.theme-panel.body-font-latin"),
    (3,"theme-font-body-east-asian","pptx.theme-panel.body-font-east-asian"),
    (5,"theme-font-body-complex","pptx.theme-panel.body-font-complex"),
];
impl BaseEditor {
    /// Customize Fonts… (GitHub #491): the theme's six fonts, OK applies them (the format's apply, which keeps the colours), Cancel closes.
    fn theme_fonts_panel(&mut self,cx:&mut Context<Self>)->Option<chrome::SidebarPanel> {
        let inputs=with_format!(self, theme_panel(self))?.fonts.clone();
        let mut body=chrome::panel_form();
        for (index,id,label) in FONT_ROWS {
            body=body.child(chrome::font_dropdown_row(text(label),id,&inputs[index],cx,|_,_,_,cx|cx.notify()));
        }
        let error=with_format!(self, theme_panel(self))?.error.clone();
        if let Some(error)=error {body=body.child(div().text_color(crate::palette::rgb(0xb3261e)).child(error));}
        let actions=chrome::ActionBar::ok_cancel(
            "theme-fonts",
            cx.listener(|e,_,w,cx|{
                with_format!(e, theme_panel_apply(e, w, cx));
                if with_format!(e, theme_panel(e)).is_none() {e.theme_colors_ui.fonts_only=false;}
            }),
            cx.listener(|e,_,w,cx|{e.theme_colors_ui.fonts_only=false;e.close_dialog(w,cx);}),
        )
        .ok_id("theme-fonts-apply");
        Some(chrome::SidebarPanel::with_footer(text("theme.customize-fonts"),body.into_any_element(),actions))
    }
    fn reopen_theme_colors(&mut self, w:&mut Window,cx:&mut Context<Self>) {
        with_format!(self, theme_panel_open(self, w, cx));
    }
    pub(crate) fn set_theme_colors_editor(&mut self, editing:bool,w:&mut Window,cx:&mut Context<Self>) {
        // Rebuild the draft on both entry and cancellation; discarded edits never leak.
        self.reopen_theme_colors(w,cx);
        self.theme_colors_ui.editing=editing;
        self.reset_dialog_state();
        cx.notify();
    }
    pub fn shared_theme_colors_panel(&mut self,cx:&mut Context<Self>)->Option<chrome::SidebarPanel> {
        if self.theme_colors_ui.fonts_only {
            return self.theme_fonts_panel(cx);
        }
        let fields=with_format!(self, theme_panel(self))?.colors.clone();
        if self.theme_colors_ui.editing {
            let mut body=chrome::panel_form();
            for (index,(_,label,input)) in fields.iter().enumerate() {
                let id=["theme-color-0","theme-color-1","theme-color-2","theme-color-3","theme-color-4","theme-color-5","theme-color-6","theme-color-7","theme-color-8","theme-color-9","theme-color-10","theme-color-11"][index];
                body=body.child(chrome::control_row::color_row(text(label),chrome::panel_color_field(id,input,cx)).label_scale(COLOR_LABEL_SCALE));
            }
            let error=with_format!(self, theme_panel(self))?.error.clone();
            if let Some(error)=error {body=body.child(div().text_color(crate::palette::rgb(0xb3261e)).child(error));}
            let actions = chrome::ActionBar::ok_cancel(
                "theme-custom",
                cx.listener(|e, _, w, cx| {
                    with_format!(e, theme_panel_apply(e, w, cx));
                    // Validation failures keep the draft editor open.
                    let failed = with_format!(e, theme_panel(e)).is_some();
                    if !failed {
                        e.set_theme_colors_editor(false, w, cx);
                    }
                }),
                cx.listener(|e, _, w, cx| e.set_theme_colors_editor(false, w, cx)),
            )
            .ok_id("theme-custom-apply");
            return Some(chrome::SidebarPanel::with_footer(text("theme.custom-editor"),body.into_any_element(),actions));
        }
        let have:Vec<_>=fields.iter().filter_map(|(name,_,input)|u32::from_str_radix(input.read(cx).value().trim_start_matches('#'),16).ok().map(|c|(*name,Rgb(c)))).collect();
        let mut presets:Vec<(&'static str,&'static str,Vec<(&'static str,Rgb)>)>=with_format!(self, theme_palettes());
        // A custom document palette remains a visible, selected entry after editing.
        if !presets.iter().any(|(_,_,colors)|colors.iter().all(|(n,c)|have.iter().any(|(hn,hc)|hn==n&&hc==c))) {
            presets.push(("document-custom","theme.custom-scheme",have.clone()));
        }
        // The shared table (#456): the mark and the colours, then the name on one line, cut with a tooltip of all of it.
        use crate::chrome::virtual_table::{TableCell, TableColumn, TableRow};
        let count=presets.len();
        let editor=cx.weak_entity();
        let build=move|range:std::ops::Range<usize>,_:&mut Window,_:&mut App|->Vec<TableRow>{
            range.filter_map(|i|presets.get(i).cloned()).map(|(id,label,colors)|{
                let selected=colors.iter().all(|(n,c)|have.iter().any(|(hn,hc)|hn==n&&hc==c));
                let preview=h_flex().gap_1().children(colors.iter().filter(|(n,_)|!matches!(*n,"hlink"|"folHlink"|"dk1"|"lt1")).take(8).map(|(_,c)|div().size(px(18.)).flex_none().bg(crate::palette::rgb(c.0)).border_1().border_color(crate::palette::rgb(chrome::BORDER))));
                let check=div().w(px(20.)).flex_none().when(selected,|d|d.child(chrome::icon("check",16.,crate::palette::rgb(0x0b57d0).into())));
                let apply=editor.clone();
                TableRow::new(vec![TableCell::element(h_flex().items_center().gap_2().child(check).child(preview)),TableCell::text(text(label))])
                    .selected(selected)
                    .on_click(move|_,w,cx|{let _=apply.update(cx,|e,cx|{
                        with_format!(e, theme_palette_apply(e, id, w, cx));
                        e.reopen_theme_colors(w,cx);cx.notify();
                    });})
            }).collect()
        };
        let table=chrome::data_table::DataTable::virtualized("theme-palette-table",vec![TableColumn::fixed("colors",210.),TableColumn::flex("name")],vec![TableCell::text(text("theme.palette-list")),TableCell::text("")],self.theme_colors_ui.table.clone(),count,build,cx).fit_rows(8);
        let body=chrome::panel_form().child(h_flex().w_full().justify_end().child(chrome::action_button("theme-add").label(text("ui.add")).on_click(cx.listener(|e,_,w,cx|e.set_theme_colors_editor(true,w,cx)))))
            .child(table);
        let actions = chrome::ActionBar::close("dialog", cx.listener(|e, _, w, cx| e.close_dialog(w, cx)));
        Some(chrome::SidebarPanel::with_footer(text("theme.palette-list"),body.into_any_element(),actions))
    }
}
