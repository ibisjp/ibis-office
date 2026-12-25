// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! テーマの色とフォント (書式 > テーマの色とフォント…): the theme's twelve
//! colours (by their `#RRGGBB`) and its heading and body fonts edited.
//! The shapes, backgrounds and layouts drawn in the theme's colours follow
//! (what the file gives them under the new theme, read back through it);
//! shapes the user has changed since the file was read keep theirs. No
//! colour sets are listed: the colours are the ones the file's theme has.

use gpui_kit::component::input::InputState;
use gpui_kit::*;
use ibis_doc_model::{Command, FontSet, Rgb, ThemeFonts};

use crate::chrome::SidebarPanel;
use crate::editor::BaseEditor;
use crate::chrome::{MenuEntry, MenuItem};

/// The scheme's colours in the order PowerPoint lists them, with their names.
pub const COLORS: [(&'static str, &'static str); 12] = [
    ("dk1", "pptx.theme-panel.text-background-dark-1"),
    ("lt1", "pptx.theme-panel.text-background-light-1"),
    ("dk2", "pptx.theme-panel.text-background-dark-2"),
    ("lt2", "pptx.theme-panel.text-background-light-2"),
    ("accent1", "_xlsx.accent-1"),
    ("accent2", "_xlsx.accent-2"),
    ("accent3", "_xlsx.accent-3"),
    ("accent4", "_xlsx.accent-4"),
    ("accent5", "_xlsx.accent-5"),
    ("accent6", "_xlsx.accent-6"),
    ("hlink", "pptx.links.hyperlink"),
    ("folHlink", "pptx.theme-panel.followed-hyperlink"),
];

pub struct ThemePalettePreset {
    pub id: &'static str,
    pub label_key: &'static str,
    /// The commands that give the file the scheme, one per format (the names each format had before the list was Office's: #290).
    pub docx_command: &'static str,
    pub xlsx_command: &'static str,
    pub pptx_command: &'static str,
    /// The presentation's command that gives the selected slides the scheme.
    pub(crate) selected_action_id: &'static str,
    pub colors: [(&'static str, Rgb); 12],
}

/// The colour schemes of the design tab, in every format (#290): Office's list (`ibis_formats::theme_colors`, read from Office's own files), each with
/// its name's i18n id (`theme-colors.<id>`) and the command that gives the selected slides the scheme.
pub static THEME_PALETTES: std::sync::LazyLock<Vec<ThemePalettePreset>> = std::sync::LazyLock::new(|| {
    ibis_formats::theme_colors::color_schemes()
        .iter()
        .map(|scheme| ThemePalettePreset {
            id: scheme.id,
            label_key: leak(format!("theme-colors.{}", scheme.id)),
            docx_command: leak(format!("docx.design.theme-colors.{}", scheme.id)),
            xlsx_command: leak(format!("xlsx.theme-palette.{}", scheme.id.replace('_', "-"))),
            pptx_command: leak(format!("pptx.theme.palette.{}", scheme.id)),
            selected_action_id: leak(format!("pptx.theme.palette-selected.{}", scheme.id)),
            colors: scheme.colors,
        })
        .collect()
});

/// A name made once for the whole run (the list is made once).
fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

pub struct ThemePanel {
    /// One input per colour of [`COLORS`] the theme has.
    pub colors: Vec<(&'static str, &'static str, Entity<InputState>)>,
    /// Heading Latin, heading East Asian, body Latin, body East Asian, heading complex script, body complex script ([`font_inputs`]).
    pub fonts: [Entity<InputState>; 6],
    pub error: Option<SharedString>,
}

/// The inputs of a theme's fonts, in the order of [`ThemePanel::fonts`].
pub fn font_inputs(fonts: &ThemeFonts, window: &mut Window, cx: &mut Context<BaseEditor>) -> [Entity<InputState>; 6] {
    let mut input = |v: &Option<String>| cx.new(|cx| InputState::new(window, cx).default_value(v.clone().unwrap_or_default()));
    [
        input(&fonts.major.latin),
        input(&fonts.major.east_asian),
        input(&fonts.minor.latin),
        input(&fonts.minor.east_asian),
        input(&fonts.major.complex),
        input(&fonts.minor.complex),
    ]
}

/// The theme's fonts as the inputs of `panel` say (an empty one: none); `None` where the file had no fonts and none are given.
pub fn fonts_of_inputs(panel: &ThemePanel, old: Option<&ThemeFonts>, cx: &App) -> Option<ThemeFonts> {
    let text = |i: usize| Some(panel.fonts[i].read(cx).value().trim().to_string()).filter(|t| !t.is_empty());
    let fonts = ThemeFonts { major: FontSet { latin: text(0), east_asian: text(1), complex: text(4) }, minor: FontSet { latin: text(2), east_asian: text(3), complex: text(5) } };
    Some(fonts).filter(|f| old.is_some() || *f != ThemeFonts::default())
}

/// A theme fonts preset of the design tab, the same in every format (Design → Fonts in Word, Page Layout → Fonts in Excel, Design → Variants → Fonts in
/// PowerPoint), and the command of each format that gives it.
pub struct ThemeFontsPreset {
    pub id: &'static str,
    pub label_key: &'static str,
    pub docx_command: &'static str,
    pub xlsx_command: &'static str,
    pub pptx_command: &'static str,
    pub major_latin: &'static str,
    pub major_ea: &'static str,
    pub minor_latin: &'static str,
    pub minor_ea: &'static str,
}

macro_rules! fonts_preset {
    ($id:literal, [$docx:literal, $xlsx:literal, $pptx:literal], $major_latin:literal, $major_ea:literal, $minor_latin:literal, $minor_ea:literal) => {
        ThemeFontsPreset {
            id: $id,
            label_key: $docx,
            docx_command: $docx,
            xlsx_command: $xlsx,
            pptx_command: $pptx,
            major_latin: $major_latin,
            major_ea: $major_ea,
            minor_latin: $minor_latin,
            minor_ea: $minor_ea,
        }
    };
}

/// The presets (the faces the document's and the workbook's lists had: the East Asian ones are Japanese).
pub const THEME_FONTS_PRESETS: [ThemeFontsPreset; 6] = [
    fonts_preset!("office", ["docx.design.theme-fonts.office", "xlsx.theme-fonts.office", "pptx.theme-fonts.office"], "Aptos Display", "Yu Gothic", "Aptos", "Yu Gothic"),
    fonts_preset!("calibri", ["docx.design.theme-fonts.calibri", "xlsx.theme-fonts.calibri", "pptx.theme-fonts.calibri"], "Calibri Light", "Yu Gothic Light", "Calibri", "Yu Gothic"),
    fonts_preset!("arial", ["docx.design.theme-fonts.arial", "xlsx.theme-fonts.arial", "pptx.theme-fonts.arial"], "Arial", "MS Gothic", "Arial", "MS PGothic"),
    fonts_preset!("times", ["docx.design.theme-fonts.times", "xlsx.theme-fonts.times", "pptx.theme-fonts.times"], "Times New Roman", "MS Mincho", "Times New Roman", "MS PMincho"),
    fonts_preset!("century-gothic", ["docx.design.theme-fonts.century-gothic", "xlsx.theme-fonts.century-gothic", "pptx.theme-fonts.century-gothic"], "Century Gothic", "Yu Gothic", "Century Gothic", "Yu Gothic"),
    fonts_preset!("meiryo", ["docx.design.theme-fonts.meiryo", "xlsx.theme-fonts.meiryo", "pptx.theme-fonts.meiryo"], "Meiryo UI", "Meiryo UI", "Meiryo", "Meiryo"),
];

impl ThemeFontsPreset {
    /// The theme's fonts this preset gives a file whose fonts are `current`. The East Asian faces of the presets are Japanese; in a UI of another East
    /// Asian language (Chinese, Korean) the face is the one Office's file of the preset gives that language's script (GitHub #491,
    /// `ibis_formats::theme_fonts`), and the file keeps its own when the files have none.
    pub fn fonts(&self, current: Option<&ThemeFonts>) -> ThemeFonts {
        let script = ibis_formats::ui_east_asian_script();
        let east_asian = |preset: &str, major: bool, kept: Option<&String>| {
            if script == "Jpan" {
                Some(preset.to_string())
            } else {
                ibis_formats::theme_fonts::preset_script_face(self.id, script, major).map(str::to_string).or_else(|| kept.cloned())
            }
        };
        ThemeFonts {
            major: FontSet { latin: Some(self.major_latin.to_string()), east_asian: east_asian(self.major_ea, true, current.and_then(|f| f.major.east_asian.as_ref())), complex: None },
            minor: FontSet { latin: Some(self.minor_latin.to_string()), east_asian: east_asian(self.minor_ea, false, current.and_then(|f| f.minor.east_asian.as_ref())), complex: None },
        }
    }
}

fn parse_hex(text: &str) -> Option<Rgb> {
    let t = text.trim().trim_start_matches('#');
    (t.len() == 6).then(|| u32::from_str_radix(t, 16).ok()).flatten().map(Rgb)
}

impl BaseEditor {
    pub fn open_theme_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.theme_colors_ui.editing=false;
        self.theme_colors_ui.fonts_only=false;
        self.end_text_edit(window, cx);
        let p = self.presentation();
        let have = p.theme_colors.clone();
        let fonts = p.theme_fonts.clone().unwrap_or_default();
        let colors = COLORS
            .iter()
            .filter_map(|(name, label)| {
                let rgb = have.iter().find(|(n, _)| n == name)?.1;
                let input = cx.new(|cx| InputState::new(window, cx).default_value(format!("#{:06X}", rgb.0 & 0xffffff)));
                Some((*name, *label, input))
            })
            .collect::<Vec<_>>();
        if colors.is_empty() {
            return self.set_status(crate::i18n::text("pptx.theme-panel.file-has-no-theme-colors").to_string(), cx);
        }
        let fonts = font_inputs(&fonts, window, cx);
        if self.uses_shape_edit() {
            self.shape_edit.theme_panel = Some(ThemePanel { colors, fonts, error: None });
        }
        self.sidebar_open = true;
        cx.notify();
    }

    pub fn close_theme_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.uses_shape_edit() {
            self.shape_edit.theme_panel = None;
        }
        self.close_dialog(window, cx);
    }

    /// Apply a predefined theme color palette to the presentation.
    pub fn apply_theme_palette(&mut self, preset_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(preset) = THEME_PALETTES.iter().find(|p| p.id == preset_id) else { return };
        let mut colors = self.presentation().theme_colors.clone();
        for (name, rgb) in preset.colors {
            if let Some(entry) = colors.iter_mut().find(|(n, _)| n == name) {
                entry.1 = rgb;
            } else {
                colors.push((name.to_string(), rgb));
            }
        }
        let fonts = self.presentation().theme_fonts.clone();
        self.end_text_edit(window, cx);
        if colors != self.presentation().theme_colors {
            let commands = match &self.source {
                Some(source) => source.retheme(self.presentation(), colors.clone(), fonts).map_err(|e| e.to_string()),
                None => Ok(vec![Command::SetTheme { colors, fonts }]),
            };
            match commands {
                Ok(commands) => self.run(commands, cx),
                Err(err) => log::warn!("Could not change the theme: {err}"),
            }
        }
        if self.shape_edit.theme_panel.as_ref().is_some() {
            self.open_theme_panel(window, cx);
        }
    }

    /// Apply a predefined theme color palette to the specified slides.
    pub(crate) fn apply_theme_palette_to_slides(&mut self, preset_id: &str, slide_ids: &[ibis_doc_model::SlideId], window: &mut Window, cx: &mut Context<Self>) {
        let Some(preset) = THEME_PALETTES.iter().find(|p| p.id == preset_id) else { return };
        let mut colors = self.presentation().theme_colors.clone();
        for (name, rgb) in preset.colors {
            if let Some(entry) = colors.iter_mut().find(|(n, _)| n == name) {
                entry.1 = rgb;
            } else {
                colors.push((name.to_string(), rgb));
            }
        }
        let fonts = self.presentation().theme_fonts.clone();
        self.end_text_edit(window, cx);
        let commands = match &self.source {
            Some(source) => source.retheme_slides(self.presentation(), slide_ids, colors, fonts).map_err(|e| e.to_string()),
            None => Ok(Vec::new()),
        };
        match commands {
            Ok(commands) if !commands.is_empty() => self.run(commands, cx),
            Ok(_) => {}
            Err(err) => log::warn!("Could not apply the theme to the selected slides: {err}"),
        }
    }

    /// Apply a predefined theme color palette to the slides selected in the list (the shown slide when one is chosen).
    pub(crate) fn apply_theme_palette_to_current_slide(&mut self, preset_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = self.selected_slide_ids();
        self.apply_theme_palette_to_slides(preset_id, &chosen, window, cx);
    }

    /// Check if the current presentation matches a given theme palette.
    pub fn is_theme_palette_active(&self, preset_id: &str) -> bool {
        let Some(preset) = THEME_PALETTES.iter().find(|p| p.id == preset_id) else { return false };
        let colors = &self.presentation().theme_colors;
        preset.colors.iter().all(|(name, rgb)| colors.iter().find(|(n, _)| n == name).is_some_and(|(_, c)| c == rgb))
    }

    /// Apply a predefined theme effect preset to the presentation.
    pub(crate) fn apply_theme_effects(&mut self, preset_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(preset) = ibis_formats::theme_effects::find_effect_preset(preset_id) else { return };
        self.end_text_edit(window, cx);
        let commands = match &self.source {
            Some(source) => source.retheme_effects(self.presentation(), preset.id).map_err(|e| e.to_string()),
            None => Ok(vec![Command::SetThemeEffects { name: Some(preset.id.to_string()) }]),
        };
        match commands {
            Ok(commands) => self.run(commands, cx),
            Err(err) => log::warn!("Could not change the theme effects: {err}"),
        }
        if self.shape_edit.theme_panel.as_ref().is_some() {
            self.open_theme_panel(window, cx);
        }
    }

    /// Check if the current presentation matches a given theme effect preset.
    pub fn is_theme_effects_active(&self, preset_id: &str) -> bool {
        let current = self.presentation().theme_effects.as_deref().unwrap_or("office");
        let Some(preset) = ibis_formats::theme_effects::find_effect_preset(preset_id) else { return false };
        current.eq_ignore_ascii_case(preset.id) || current.eq_ignore_ascii_case(preset.name)
    }

    pub fn apply_theme_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = self.shape_edit.theme_panel.as_ref() else { return };
        let mut colors = self.presentation().theme_colors.clone();
        for (name, _, input) in &panel.colors {
            let Some(rgb) = parse_hex(input.read(cx).value().as_ref()) else {
                if let Some(p) = self.shape_edit.theme_panel.as_mut() {
                    p.error = Some(crate::i18n::text("pptx.theme-panel.enter-colors-rrggbb").into());
                }
                return cx.notify();
            };
            if let Some(entry) = colors.iter_mut().find(|(n, _)| n == name) {
                entry.1 = rgb;
            }
        }
        let old = self.presentation().theme_fonts.clone();
        let fonts = fonts_of_inputs(panel, old.as_ref(), cx);
        self.end_text_edit(window, cx);
        if colors != self.presentation().theme_colors || fonts != old {
            let commands = match &self.source {
                Some(source) => source.retheme(self.presentation(), colors.clone(), fonts.clone()).map_err(|e| e.to_string()),
                None => Ok(vec![Command::SetTheme { colors, fonts }]),
            };
            match commands {
                Ok(commands) => self.run(commands, cx),
                Err(err) => log::warn!("Could not change the theme: {err}"),
            }
        }
        self.close_theme_panel(window, cx);
    }

    pub fn theme_panel_context_menu_entries(&self, preset_id: Option<&'static str>) -> Vec<crate::chrome::MenuEntry> {
        use crate::chrome::{MenuEntry, MenuItem, Submenu};
        if self.shape_edit.theme_panel.as_ref().is_none() {
            return Vec::new();
        }
        let mut items = Vec::new();
        if let Some(pid) = preset_id {
            if let Some(preset) = THEME_PALETTES.iter().find(|p| p.id == pid) {
                items.push(
                    MenuItem::new(preset.pptx_command, crate::i18n::text(preset.label_key))
                        .checked(self.is_theme_palette_active(pid))
                        .on(move |e, w, cx| e.apply_theme_palette(pid, w, cx))
                        .into(),
                );
                items.push(
                    MenuItem::new(
                        preset.selected_action_id,
                        format!("{} ({})", crate::i18n::text("pptx.theme.palette-selected"), crate::i18n::text(preset.label_key)),
                    )
                    .on(move |e, w, cx| e.apply_theme_palette_to_current_slide(pid, w, cx))
                    .into(),
                );
                items.push(MenuEntry::Separator);
            }
        }
        items.push(
            MenuItem::tr("_shell.apply")
                .icon("check")
                .on(|e, w, cx| e.apply_theme_panel(w, cx))
                .into(),
        );
        items.push(MenuEntry::Separator);
        let palette_items: Vec<MenuEntry> = THEME_PALETTES
            .iter()
            .map(|preset| {
                let pid = preset.id;
                MenuItem::new(preset.pptx_command, crate::i18n::text(preset.label_key))
                    .checked(self.is_theme_palette_active(pid))
                    .on(move |e, w, cx| e.apply_theme_palette(pid, w, cx))
                    .into()
            })
            .collect();
        items.push(Submenu::tr("pptx.theme.palette", "palette", palette_items).into());
        items.push(Submenu::tr("pptx.theme.palette-selected", "palette", theme_palette_selected_items(self)).into());
        items.push(Submenu::tr("pptx.theme.effects", "auto_awesome", theme_effects_items(self)).into());
        items.push(MenuEntry::Separator);
        items.push(
            MenuItem::tr("pptx.theme.save-theme")
                .icon("save")
                .on(|e, w, cx| e.export_thmx(w, cx))
                .into(),
        );
        items.push(MenuEntry::Separator);
        items.push(
            MenuItem::tr("_shell.close")
                .icon("close")
                .on(|e, w, cx| e.close_theme_panel(w, cx))
                .into(),
        );
        items
    }

    pub fn theme_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        self.shared_theme_colors_panel(cx)
    }

    /// Theme Fonts → Customize Fonts… (every format, GitHub #491): the theme's panel showing its heading and body fonts only (Latin, East Asian,
    /// complex script), as Word's Create New Theme Fonts dialog; OK applies them through the format's own apply.
    pub fn open_theme_fonts_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        crate::format::with_format!(self, theme_panel_open(self, window, cx));
        self.theme_colors_ui.fonts_only = crate::format::with_format!(self, theme_panel(self)).is_some();
        cx.notify();
    }

    /// The presentation's theme fonts preset (Design → Variants → Fonts).
    pub fn apply_theme_fonts_preset(&mut self, preset_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(preset) = THEME_FONTS_PRESETS.iter().find(|p| p.id == preset_id) else { return };
        let old = self.presentation().theme_fonts.clone();
        let fonts = Some(preset.fonts(old.as_ref()));
        if fonts == old {
            return;
        }
        let colors = self.presentation().theme_colors.clone();
        self.end_text_edit(window, cx);
        let commands = match &self.source {
            Some(source) => source.retheme(self.presentation(), colors, fonts).map_err(|e| e.to_string()),
            None => Ok(vec![Command::SetTheme { colors, fonts }]),
        };
        match commands {
            Ok(commands) => self.run(commands, cx),
            Err(err) => log::warn!("Could not change the theme fonts: {err}"),
        }
    }

    /// Whether the presentation's theme has the preset's Latin faces.
    pub fn is_theme_fonts_preset_active(&self, preset_id: &str) -> bool {
        let Some(preset) = THEME_FONTS_PRESETS.iter().find(|p| p.id == preset_id) else { return false };
        self.presentation().theme_fonts.as_ref().is_some_and(|f| f.major.latin.as_deref() == Some(preset.major_latin) && f.minor.latin.as_deref() == Some(preset.minor_latin))
    }
}

/// The presentation's Theme Fonts list: the presets and Customize Fonts… (GitHub #491: the slides had none).
pub fn theme_fonts_items(editor: &BaseEditor) -> Vec<MenuEntry> {
    THEME_FONTS_PRESETS
        .iter()
        .map(|preset| {
            let id = preset.id;
            MenuItem::new(preset.pptx_command, crate::i18n::text(preset.label_key)).checked(editor.is_theme_fonts_preset_active(id)).on(move |e, w, cx| e.apply_theme_fonts_preset(id, w, cx)).into()
        })
        .chain(std::iter::once(MenuItem::tr("pptx.theme-fonts.customize").icon("tune").on(|e, w, cx| e.open_theme_fonts_panel(w, cx)).into()))
        .collect()
}

pub fn theme_palette_items(editor: &BaseEditor) -> Vec<MenuEntry> {
    THEME_PALETTES
        .iter()
        .map(|preset| {
            let pid = preset.id;
            let active = editor.is_theme_palette_active(pid);
            MenuItem::new(preset.pptx_command, crate::i18n::text(preset.label_key))
                .lead(crate::chrome::lead_marks::accent_chips(&preset.colors))
                .checked(active)
                .on(move |e, w, cx| e.apply_theme_palette(pid, w, cx))
                .into()
        })
        .collect()
}

pub fn theme_palette_selected_items(_editor: &BaseEditor) -> Vec<MenuEntry> {
    THEME_PALETTES
        .iter()
        .map(|preset| {
            let pid = preset.id;
            MenuItem::new(preset.selected_action_id, crate::i18n::text(preset.label_key))
                .lead(crate::chrome::lead_marks::accent_chips(&preset.colors))
                .on(move |e, w, cx| e.apply_theme_palette_to_current_slide(pid, w, cx))
                .into()
        })
        .collect()
}

pub fn theme_effects_items(editor: &BaseEditor) -> Vec<MenuEntry> {
    ibis_formats::theme_effects::THEME_EFFECTS
        .iter()
        .map(|preset| {
            let pid = preset.id;
            let active = editor.is_theme_effects_active(pid);
            MenuItem::tr(preset.label_key)
                .lead(crate::chrome::lead_marks::effect_samples(pid))
                .checked(active)
                .on(move |e, w, cx| e.apply_theme_effects(pid, w, cx))
                .into()
        })
        .collect()
}

#[cfg(test)]
mod issue290_tests {
    use super::THEME_PALETTES;
    use crate::i18n::{Language, lookup_in};

    /// Office's colour scheme files: the install's folder, else a copy in `test/github-issue/290/` (Mac, Linux). `None` where neither is.
    fn office_scheme_files() -> Option<Vec<(String, String)>> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dirs = [
            std::path::PathBuf::from(r"C:\Program Files\Microsoft Office\root\Document Themes 16\Theme Colors"),
            root.join("test/github-issue/290"),
        ];
        let dir = dirs.iter().find(|d| d.join("Grayscale.xml").is_file())?;
        let mut files: Vec<(String, String)> = std::fs::read_dir(dir)
            .ok()?
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "xml"))
            .map(|e| (e.path().file_stem().unwrap().to_string_lossy().into_owned(), std::fs::read_to_string(e.path()).unwrap()))
            .collect();
        files.sort();
        Some(files)
    }

    /// The 12 colours of an `a:clrScheme`, read here on their own (not with the program's reader): `srgbClr/@val`, or `sysClr/@lastClr`.
    fn colours_of(xml: &str) -> Vec<(String, u32)> {
        ["dk1", "lt1", "dk2", "lt2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink", "folHlink"]
            .iter()
            .map(|name| {
                let body = xml.split(&format!("<a:{name}>")).nth(1).and_then(|b| b.split(&format!("</a:{name}>")).next()).expect(name);
                let key = if body.contains("sysClr") { "lastClr=\"" } else { "val=\"" };
                let hex = &body[body.find(key).unwrap() + key.len()..][..6];
                (name.to_string(), u32::from_str_radix(hex, 16).unwrap())
            })
            .collect()
    }

    /// The list every format shows (the shell's default hook: the spreadsheet and the presentation; the document uses the same list, see
    /// `ibis-office-docx`'s `issue290r_docx_uses_the_shared_list`).
    fn shown() -> Vec<(&'static str, String, Vec<(String, u32)>)> {
        THEME_PALETTES
            .iter()
            .map(|p| (p.id, lookup_in(Language::English, p.label_key).unwrap_or("?").to_string(), p.colors.iter().map(|(n, c)| (n.to_string(), c.0)).collect()))
            .collect()
    }

    /// T28: every scheme of the list has the 12 colours of Office's file of the same name (all 23 files).
    #[test]
    fn issue290r_t28_presets_match_office_scheme_files() {
        let Some(files) = office_scheme_files() else {
            eprintln!("T28: no Office scheme files on this PC (Windows' Office, or test/github-issue/290/): skipped");
            return;
        };
        assert_eq!(files.len(), 23, "Office's Theme Colors folder has 23 schemes");
        let shown = shown();
        for (stem, xml) in &files {
            let entry = shown.iter().find(|(_, name, _)| name == stem).unwrap_or_else(|| panic!("T28: {stem} is not in the list"));
            assert_eq!(entry.2, colours_of(xml), "T28: the colours of {stem}");
        }
    }

    /// T29: the list is Office's: "Office" and the 23 files in Microsoft 365's order, by their names (no Apex, Slate or Orient).
    #[test]
    fn issue290r_t29_preset_list_is_microsoft_365s() {
        let names: Vec<String> = shown().into_iter().map(|(_, n, _)| n).collect();
        let expected = [
            "Office", "Office 2013 - 2022", "Office 2007 - 2010", "Grayscale", "Blue Warm", "Blue", "Blue II", "Blue Green", "Green", "Green Yellow", "Yellow",
            "Yellow Orange", "Orange", "Orange Red", "Red Orange", "Red", "Red Violet", "Violet", "Violet II", "Median", "Paper", "Marquee", "Slipstream", "Aspect",
        ];
        assert_eq!(names, expected, "T29: the list and its order");
        if let Some(files) = office_scheme_files() {
            let mut stems: Vec<&str> = files.iter().map(|(s, _)| s.as_str()).collect();
            stems.sort();
            let mut ours: Vec<&str> = expected[1..].to_vec();
            ours.sort();
            assert_eq!(ours, stems, "T29: the names are the files'");
        }
        // The Japanese names are Office's Japanese ones (Office's MSOINTL.DLL, language 1041): a few to see the table is the Japanese one.
        for (id, ja) in [("grayscale", "グレースケール"), ("blue_warm", "暖かみのある青"), ("blue_ii", "青 II"), ("yellow_orange", "黄色がかったオレンジ"), ("red_orange", "赤味がかったオレンジ")] {
            assert_eq!(lookup_in(Language::Japanese, &format!("theme-colors.{id}")), Some(ja), "T29: {id} in Japanese");
        }
        // The first scheme, "Office", is a new document's (#290 R1, R2).
        let office = &THEME_PALETTES[0];
        assert_eq!(office.id, "office");
        let ten = ibis_formats::new_file::theme_365_ten();
        assert!(office.colors.iter().any(|(n, c)| *n == "accent1" && *c == ten[4]), "Office's accent1 is a new document's");
    }
}
