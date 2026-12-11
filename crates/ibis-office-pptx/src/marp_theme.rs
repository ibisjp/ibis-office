// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The theme of a Marp deck (GitHub #404): a pane of the right side with one row, a dropdown of the themes of the data file
//! (`ibis_formats::marp::themes`). Choosing one changes the colour scheme of the whole deck (`Command::SetTheme`, undone as any edit); the
//! theme chosen is the one whose colours the deck has, so nothing else keeps it. Saved as Markdown, the deck's `theme:` names it.

use gpui_kit::component::v_flex;
use gpui_kit::*;

use crate::ext::*;
use crate::shell::chrome::{MenuEntry, MenuId, MenuItem, Menus, SidebarPanel};
use crate::shell::editor::BaseEditor;
use crate::shell::i18n::text;

#[ibis_office_macros::editor_ext(MarpTheme)]
impl BaseEditor {
    /// The theme pane opened (the right pane shows it).
    pub fn open_marp_theme_pane(&mut self, cx: &mut Context<Self>) {
        if self.presentation().marp.is_none() {
            return;
        }
        if let Some(state) = self.pptx_mut() {
            state.marp_theme_pane = true;
        }
        self.sidebar_open = true;
        cx.notify();
    }

    /// The name of the theme the deck's colours are, if they are one of the data file's.
    pub fn marp_theme_name(&self) -> Option<String> {
        ibis_formats::marp::themes::theme_of_colors(&self.presentation().theme_colors).map(|t| t.name)
    }

    /// Change the deck's colour scheme to the theme `name`'s (its typefaces kept).
    pub fn set_marp_theme(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(theme) = ibis_formats::marp::themes::theme(name) else { return };
        if theme.colors == self.presentation().theme_colors {
            return;
        }
        let fonts = self.presentation().theme_fonts.clone();
        self.run(vec![ibis_doc_model::Command::SetTheme { colors: theme.colors, fonts }], cx);
    }

    /// The theme pane, while it is open and the deck is a Marp deck.
    pub fn marp_theme_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        if !self.pptx()?.marp_theme_pane || self.presentation().marp.is_none() {
            return None;
        }
        let current = self.marp_theme_name();
        let themes = ibis_formats::marp::themes::themes();
        let shown = current.as_deref().and_then(|name| themes.iter().find(|t| t.name == name)).map_or_else(|| text("pptx.marp-theme.custom").to_string(), |t| t.label.clone());
        let entries: Vec<MenuEntry> = themes
            .iter()
            .map(|theme| {
                let name = theme.name.clone();
                // The theme's own name (Marp's names are not translated).
                MenuItem::new("pptx.marp-theme.item", theme.label.clone())
                    .lead(crate::shell::chrome::lead_marks::accent_chips(&theme.colors.iter().map(|(slot, c)| (slot.as_str(), *c)).collect::<Vec<_>>()))
                    .checked(current.as_deref() == Some(theme.name.as_str()))
                    .on(move |e, _, cx| e.set_marp_theme(&name, cx))
                    .into()
            })
            .collect();
        let dropdown = crate::shell::chrome::Dropdown::from_entries("marp-theme", shown, entries, true, 0, &cx.weak_entity()).fill_width();
        let body = v_flex().gap_3().child(crate::shell::chrome::dropdown_row(text("pptx.marp-theme.theme"), dropdown));
        Some(SidebarPanel { title: text("pptx.marp-theme.title"), body: body.into_any_element() })
    }
}

/// The menu's line that opens the pane (Design), for a Marp deck.
pub(crate) fn append_menus(editor: &BaseEditor, menus: &mut Menus) {
    if editor.presentation().marp.is_none() {
        return;
    }
    menus.items_mut(MenuId::Design).push(MenuItem::tr("pptx.marp-theme").icon("palette").on(|this, _, cx| this.open_marp_theme_pane(cx)).into());
}
