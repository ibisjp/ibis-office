// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The faces Office's theme fonts give each script (GitHub #491): Office's files of `Document Themes 16\Theme Fonts`, bundled unchanged in
//! `data/theme-fonts/` (its README.md says from which Office and which file each preset reads); the faces are read from the files, not written here.

use std::sync::OnceLock;

/// The file of each preset of Theme Fonts (`shell::theme_panel::THEME_FONTS_PRESETS`), and whether its heading font gives the body too.
const LIST: [(&str, &str, bool); 6] = [
    ("office", include_str!("../data/theme-fonts/Office 2013 - 2022.xml"), false),
    ("calibri", include_str!("../data/theme-fonts/Office 2013 - 2022.xml"), false),
    ("arial", include_str!("../data/theme-fonts/Arial.xml"), false),
    ("times", include_str!("../data/theme-fonts/Times New Roman-Arial.xml"), true),
    ("century-gothic", include_str!("../data/theme-fonts/Century Gothic.xml"), false),
    ("meiryo", include_str!("../data/theme-fonts/Office 2013 - 2022.xml"), false),
];

/// The faces of one script (`Hans`, `Hant`, `Hang`, `Jpan`) of a font group: (script, face).
type Scripts = Vec<(String, String)>;

/// The heading and body faces of each script, by preset.
fn table() -> &'static [(&'static str, Scripts, Scripts)] {
    static TABLE: OnceLock<Vec<(&'static str, Scripts, Scripts)>> = OnceLock::new();
    TABLE.get_or_init(|| {
        LIST.iter()
            .map(|(id, xml, heading_for_both)| {
                let major = scripts(xml, "majorFont").unwrap_or_else(|| panic!("data/theme-fonts: the fonts of {id} cannot be read"));
                let minor = if *heading_for_both { major.clone() } else { scripts(xml, "minorFont").unwrap_or_else(|| panic!("data/theme-fonts: the fonts of {id} cannot be read")) };
                (*id, major, minor)
            })
            .collect()
    })
}

/// The `a:font script` faces of the group `group` (`majorFont`, `minorFont`) of a `a:fontScheme`.
fn scripts(xml: &str, group: &str) -> Option<Scripts> {
    let start = xml.find(&format!("<a:{group}>"))?;
    let body = &xml[start..start + xml[start..].find(&format!("</a:{group}>"))?];
    let attr = |tag: &str, name: &str| -> Option<String> {
        let at = tag.find(&format!(" {name}=\""))? + name.len() + 3;
        Some(tag[at..at + tag[at..].find('"')?].to_string())
    };
    Some(
        body.match_indices("<a:font ")
            .filter_map(|(i, _)| {
                let tag = &body[i..i + body[i..].find('>')?];
                Some((attr(tag, "script")?, attr(tag, "typeface")?))
            })
            .collect(),
    )
}

/// The face Office's file of the preset `preset` gives the script `script` (`Hans` …), for headings (`major`) or the body. `None` when the preset or
/// the script is not in the files.
pub fn preset_script_face(preset: &str, script: &str, major: bool) -> Option<&'static str> {
    let (_, heading, body) = table().iter().find(|(id, _, _)| *id == preset)?;
    let group = if major { heading } else { body };
    group.iter().find(|(s, f)| s == script && !f.is_empty()).map(|(_, f)| f.as_str())
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_file_is_read() {
        for (id, _, _) in super::LIST {
            for script in ["Hans", "Hant", "Hang", "Jpan"] {
                assert!(super::preset_script_face(id, script, true).is_some(), "{id} {script}");
                assert!(super::preset_script_face(id, script, false).is_some(), "{id} {script}");
            }
        }
        assert_eq!(super::preset_script_face("arial", "Hans", false), Some("黑体"));
        assert_eq!(super::preset_script_face("times", "Hang", false), Some("바탕"));
        assert_eq!(super::preset_script_face("nothing", "Hans", false), None);
    }
}
