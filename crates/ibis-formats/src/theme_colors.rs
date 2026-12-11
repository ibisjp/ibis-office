// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The colour schemes a document can be given from the design tab: Microsoft 365's list, "Office" and the 23 schemes of Office's
//! `Document Themes 16\Theme Colors` folder (#290). The schemes are Office's files, bundled unchanged in `data/theme-colors/`
//! (its README.md says from which Office); their values and names are read from the files, not written here.
//!
//! Every format's list (the document's design tab, the spreadsheet's and the presentation's theme menus and panel) is this one.

use ibis_doc_model::Rgb;
use std::sync::OnceLock;

/// One colour scheme of the list.
#[derive(Clone, Debug, PartialEq)]
pub struct ColorScheme {
    /// The id of the scheme in ibisOffice (`office`, `grayscale`, `blue_ii`, ...): the end of its command and its name's i18n id.
    pub id: &'static str,
    /// Office's own (English) name of the scheme, as its file has it (`name` of `a:clrScheme`); "Office" for the scheme with no file.
    pub name: String,
    /// The 12 colours by their names in the scheme (`dk1`, `lt1`, `dk2`, `lt2`, `accent1` to `accent6`, `hlink`, `folHlink`).
    pub colors: [(&'static str, Rgb); 12],
}

/// The names of a scheme's colours, in the order of `a:clrScheme` (ECMA-376 Part 1, 20.1.6.2).
pub const SCHEME_COLOR_NAMES: [&str; 12] = ["dk1", "lt1", "dk2", "lt2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink", "folHlink"];

/// The list in Microsoft 365's order (Word's Design > Colors, the same in Excel and PowerPoint): the id and the file of the scheme
/// (`None`: "Office", a new document's own).
const LIST: [(&str, Option<&str>); 24] = [
    ("office", None),
    ("office_2013_2022", Some(include_str!("../data/theme-colors/Office 2013 - 2022.xml"))),
    ("office_2007_2010", Some(include_str!("../data/theme-colors/Office 2007 - 2010.xml"))),
    ("grayscale", Some(include_str!("../data/theme-colors/Grayscale.xml"))),
    ("blue_warm", Some(include_str!("../data/theme-colors/Blue Warm.xml"))),
    ("blue", Some(include_str!("../data/theme-colors/Blue.xml"))),
    ("blue_ii", Some(include_str!("../data/theme-colors/Blue II.xml"))),
    ("blue_green", Some(include_str!("../data/theme-colors/Blue Green.xml"))),
    ("green", Some(include_str!("../data/theme-colors/Green.xml"))),
    ("green_yellow", Some(include_str!("../data/theme-colors/Green Yellow.xml"))),
    ("yellow", Some(include_str!("../data/theme-colors/Yellow.xml"))),
    ("yellow_orange", Some(include_str!("../data/theme-colors/Yellow Orange.xml"))),
    ("orange", Some(include_str!("../data/theme-colors/Orange.xml"))),
    ("orange_red", Some(include_str!("../data/theme-colors/Orange Red.xml"))),
    ("red_orange", Some(include_str!("../data/theme-colors/Red Orange.xml"))),
    ("red", Some(include_str!("../data/theme-colors/Red.xml"))),
    ("red_violet", Some(include_str!("../data/theme-colors/Red Violet.xml"))),
    ("violet", Some(include_str!("../data/theme-colors/Violet.xml"))),
    ("violet_ii", Some(include_str!("../data/theme-colors/Violet II.xml"))),
    ("median", Some(include_str!("../data/theme-colors/Median.xml"))),
    ("paper", Some(include_str!("../data/theme-colors/Paper.xml"))),
    ("marquee", Some(include_str!("../data/theme-colors/Marquee.xml"))),
    ("slipstream", Some(include_str!("../data/theme-colors/Slipstream.xml"))),
    ("aspect", Some(include_str!("../data/theme-colors/Aspect.xml"))),
];

/// The colour schemes, in the order of the list.
pub fn color_schemes() -> &'static [ColorScheme] {
    static SCHEMES: OnceLock<Vec<ColorScheme>> = OnceLock::new();
    SCHEMES.get_or_init(|| {
        LIST.iter()
            .map(|(id, file)| match file {
                Some(xml) => parse_scheme(id, xml).unwrap_or_else(|| panic!("data/theme-colors: the scheme {id} cannot be read")),
                None => office_scheme(),
            })
            .collect()
    })
}

/// The scheme of that id.
pub fn color_scheme(id: &str) -> Option<&'static ColorScheme> {
    color_schemes().iter().find(|s| s.id == id)
}

/// "Office": the colours of a new document's theme (`new_file::theme_365_model`).
fn office_scheme() -> ColorScheme {
    let (model, _) = crate::new_file::theme_365_model();
    let get = |name: &str| match name {
        "dk1" => Rgb(0x000000),
        "lt1" => Rgb(0xFFFFFF),
        n => model.iter().find(|(m, _)| m == n).map_or(Rgb(0), |(_, c)| *c),
    };
    ColorScheme { id: "office", name: "Office".into(), colors: SCHEME_COLOR_NAMES.map(|n| (n, get(n))) }
}

/// One `a:clrScheme` of Office's files: its name and its 12 colours (`a:srgbClr/@val`, or `a:sysClr/@lastClr` for the system's).
pub fn parse_scheme(id: &'static str, xml: &str) -> Option<ColorScheme> {
    let attr = |text: &str, name: &str| -> Option<String> {
        let at = text.find(&format!(" {name}=\""))? + name.len() + 3;
        Some(text[at..at + text[at..].find('"')?].to_string())
    };
    let head = &xml[xml.find("<a:clrScheme")?..];
    let name = attr(&head[..head.find('>')?], "name")?;
    let mut colors = [("", Rgb(0)); 12];
    for (slot, key) in colors.iter_mut().zip(SCHEME_COLOR_NAMES) {
        let open = format!("<a:{key}>");
        let start = xml.find(&open)? + open.len();
        let body = &xml[start..start + xml[start..].find(&format!("</a:{key}>"))?];
        let hex = if body.starts_with("<a:sysClr") { attr(body, "lastClr")? } else { attr(body, "val")? };
        *slot = (key, Rgb(u32::from_str_radix(&hex, 16).ok()?));
    }
    Some(ColorScheme { id, name, colors })
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_file_is_read_and_the_list_is_microsoft_365s() {
        let schemes = super::color_schemes();
        assert_eq!(schemes.len(), 24);
        assert_eq!(schemes[0].name, "Office");
        let names: Vec<&str> = schemes.iter().map(|s| s.name.as_str()).collect();
        // Office writes "Office 2007-2010" in that file's name attribute (the file is "Office 2007 - 2010.xml").
        assert_eq!(names[1..4], ["Office 2013 - 2022", "Office 2007-2010", "Grayscale"]);
        assert_eq!(names[23], "Aspect");
        for s in schemes {
            assert!(s.colors.iter().all(|(n, _)| !n.is_empty()), "{}", s.id);
        }
        let gray = super::color_scheme("grayscale").unwrap();
        assert_eq!(gray.colors[0], ("dk1", ibis_doc_model::Rgb(0x000000)));
        assert_eq!(gray.colors[1], ("lt1", ibis_doc_model::Rgb(0xFFFFFF)));
    }
}
