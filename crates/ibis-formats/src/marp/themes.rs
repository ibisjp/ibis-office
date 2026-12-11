// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The themes a Marp deck is shown in (GitHub #404): read from the data file `data/marp-themes/themes.tsv` (its README says where the values
//! come from). No colour or size of a theme is written in the source.

use ibis_doc_model::Rgb;

/// The data file.
const THEMES: &str = include_str!("../../data/marp-themes/themes.tsv");

/// The slots of a colour scheme, in the data file's order.
pub const SLOTS: [&str; 12] = ["dk1", "lt1", "dk2", "lt2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink", "folHlink"];

/// A theme of the data file.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    /// The name `theme:` gives.
    pub name: String,
    /// The name the list shows.
    pub label: String,
    /// The colour scheme: (slot, colour), the 12 of `SLOTS`.
    pub colors: Vec<(String, Rgb)>,
    /// The size of the body text, px (1 px = 0.75 pt).
    pub font_px: f64,
    /// The slide's margin, px.
    pub padding_px: f64,
    /// Headings 1 and 2, times the body text.
    pub h1_em: f64,
    pub h2_em: f64,
    /// The size of the header, the footer and the page number, px.
    pub small_px: f64,
}

/// Every theme of the data file, in its order.
pub fn themes() -> Vec<Theme> {
    THEMES
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .filter_map(|line| {
            let cells: Vec<&str> = line.split('\t').collect();
            if cells.len() < 19 {
                return None;
            }
            let colors = SLOTS
                .iter()
                .zip(&cells[2..14])
                .map(|(slot, hex)| Some((slot.to_string(), Rgb(u32::from_str_radix(hex.trim(), 16).ok()?))))
                .collect::<Option<Vec<_>>>()?;
            let number = |i: usize| cells[i].trim().parse::<f64>().ok();
            Some(Theme {
                name: cells[0].trim().to_string(),
                label: cells[1].trim().to_string(),
                colors,
                font_px: number(14)?,
                padding_px: number(15)?,
                h1_em: number(16)?,
                h2_em: number(17)?,
                small_px: number(18)?,
            })
        })
        .collect()
}

/// The theme `name` names (`None` when the data file has none of it).
pub fn theme(name: &str) -> Option<Theme> {
    themes().into_iter().find(|t| t.name == name)
}

/// The theme a deck is shown in when it names none, or one that is not known: the first of the data file (`default`).
pub fn default_theme() -> Theme {
    themes().into_iter().next().expect("the data file has a theme")
}

/// The theme whose colours are `colors` (a presentation's scheme), if one is.
pub fn theme_of_colors(colors: &[(String, Rgb)]) -> Option<Theme> {
    themes().into_iter().find(|t| t.colors.iter().all(|(slot, rgb)| colors.iter().any(|(s, c)| s == slot && c == rgb)))
}
