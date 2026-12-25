// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! What the edit tools share: running commands as one undo step, the result of an edit, and the shapes of the format arguments (design 6.6).

use ibis_doc_model::sheet_protection::{Guarded, ProtectionNeed};
use ibis_doc_model::sheet::CellRange;
use ibis_doc_model::{Command, Rgb, SlideId};
use serde_json::{Value, json};

use crate::error::ToolError;
use crate::service::Open;

/// The commands as one step of the undo history (a failure puts the document back as it was).
pub(crate) fn execute(open: &mut Open, commands: Vec<Command>) -> Result<(), ToolError> {
    respect_protection(open, &commands)?;
    execute_checked(open, commands)
}

/// [`execute`] for commands that together ask less, or more, of the sheet's protection than each of them does: `what` on the ranges of the sheet instead.
pub(crate) fn execute_as(open: &mut Open, (slide, what, ranges): (SlideId, Guarded, &[CellRange]), commands: Vec<Command>) -> Result<(), ToolError> {
    respect_need(open, slide, &[what], ranges)?;
    execute_checked(open, commands)
}

fn execute_checked(open: &mut Open, commands: Vec<Command>) -> Result<(), ToolError> {
    open.document.execute(commands).map_err(|e| ToolError::new("edit_rejected", format!("{e:?}")))
}

/// A protected sheet refuses here what it refuses on the screen (K0402), before anything is changed: every edit tool comes through [`execute`].
fn respect_protection(open: &Open, commands: &[Command]) -> Result<(), ToolError> {
    if open.kind != ibis_formats::Kind::Workbook {
        return Ok(());
    }
    for command in commands {
        let (slide, needs, ranges) = match command {
            Command::Sheet(c) => match c.protection_need() {
                ProtectionNeed::All(slide, needs, ranges) => (slide, needs, ranges),
                ProtectionNeed::UnprotectedSheet(name) => {
                    let sheet = open.document.presentation().workbook.as_ref().and_then(|w| w.sheet_index(&name).and_then(|i| w.sheets[i].slide));
                    match sheet {
                        Some(slide) => (slide, vec![Guarded::Unprotected], Vec::new()),
                        None => continue,
                    }
                }
                ProtectionNeed::Nothing | ProtectionNeed::Undecided => continue,
            },
            Command::InsertShape { slide, .. } | Command::DeleteShape { slide, .. } | Command::SetShapeKind { slide, .. } | Command::SetFrame { slide, .. } => (*slide, vec![Guarded::Objects], Vec::new()),
            _ => continue,
        };
        respect_need(open, slide, &needs, &ranges)?;
    }
    Ok(())
}

fn respect_need(open: &Open, slide: SlideId, needs: &[Guarded], ranges: &[CellRange]) -> Result<(), ToolError> {
    let Some((name, sheet)) = crate::tools_xlsx::sheet_of(open, slide) else { return Ok(()) };
    // (A range whose password was given in a window is not known here: it stays locked.)
    match needs.iter().find(|what| sheet.protection_refuses(**what, ranges, &Default::default())) {
        Some(what) => Err(refused(&name, sheet, *what)),
        None => Ok(()),
    }
}

/// The refusal says what to do next: whoever protected the sheet meant it, so the user is asked first.
fn refused(name: &str, sheet: &ibis_doc_model::Sheet, what: Guarded) -> ToolError {
    let why = match what.permission() {
        None if what == Guarded::AutoFilterOf => "its AutoFilter is not put on, moved or taken off then (its criteria are, with \"auto_filter\")".to_string(),
        None if what == Guarded::Unprotected => "no permission allows this on a protected sheet".to_string(),
        None => "a cell to change is locked".to_string(),
        Some(permission) => format!("its protection does not allow \"{permission}\""),
    };
    let password = sheet.protection.as_ref().is_some_and(|p| p.hash.is_some() || p.legacy.is_some());
    let next = if password {
        "The protection has a password, which no tool takes: the user can take it off in the app.".to_string()
    } else {
        let allow = what.permission().map(|p| format!("allow it with xlsx_set_protection (value: true, allow: {{ \"{p}\": true }}), or ")).unwrap_or_default();
        format!("Ask the user first; if they agree, {allow}take the protection off with xlsx_set_protection (value: false) and put it back after the change.")
    };
    ToolError::new("sheet_protected", format!("the sheet {name} is protected and {why}. Nothing was changed. {next}"))
}

/// The result of an edit tool: the handle, whether there are unsaved changes, the undo state, and what was changed besides what was asked.
pub(crate) fn edited(id: &str, open: &Open, mut extra: Value, warnings: Vec<Value>) -> Value {
    if !extra.is_object() {
        extra = json!({});
    }
    extra["document_id"] = json!(id);
    extra["dirty"] = json!(open.document.is_dirty());
    extra["can_undo"] = json!(open.document.can_undo());
    extra["warnings"] = json!(warnings);
    extra
}

/// A colour argument (design 6.6): `"#RRGGBB"`, or a theme colour `{ "theme": name, "brightness"?: -1.0..1.0 }`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ColorArg {
    Rgb(Rgb),
    Theme { name: String, brightness: f64 },
    /// `null`: back to the colour the styles give.
    Inherit,
}

pub(crate) const THEME_NAMES: [&str; 12] = ["text1", "background1", "text2", "background2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hyperlink", "followed_hyperlink"];

pub(crate) fn parse_color(name: &str, value: &Value) -> Result<ColorArg, ToolError> {
    let bad = || ToolError::invalid(format!("{name} is \"#RRGGBB\" or {{ \"theme\": text1|background1|text2|background2|accent1..accent6|hyperlink|followed_hyperlink, \"brightness\"?: -1..1 }}"));
    match value {
        Value::String(s) => {
            let hex = s.strip_prefix('#').filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit())).ok_or_else(bad)?;
            Ok(ColorArg::Rgb(Rgb(u32::from_str_radix(hex, 16).map_err(|_| bad())?)))
        }
        Value::Object(map) => {
            let theme = map.get("theme").and_then(Value::as_str).filter(|t| THEME_NAMES.contains(t)).ok_or_else(bad)?;
            let brightness = match map.get("brightness") {
                None | Some(Value::Null) => 0.0,
                Some(v) => v.as_f64().filter(|b| (-1.0..=1.0).contains(b)).ok_or_else(bad)?,
            };
            Ok(ColorArg::Theme { name: theme.to_string(), brightness })
        }
        Value::Null => Ok(ColorArg::Inherit),
        _ => Err(bad()),
    }
}

/// A size in points (design 6.6) as hundredths of a point: 1 to 409.5 in steps of 0.5, as Office has it.
pub(crate) fn parse_size(name: &str, value: &Value) -> Result<u32, ToolError> {
    let bad = || ToolError::invalid(format!("{name} is a number of points, 1 to 409.5 in steps of 0.5"));
    let pt = value.as_f64().ok_or_else(bad)?;
    if !(1.0..=409.5).contains(&pt) || (pt * 2.0).fract().abs() > 1e-9 {
        return Err(bad());
    }
    Ok((pt * 100.0).round() as u32)
}

/// A typeface argument: a name for every script, `{ latin?, east_asian?, complex_script? }`, or `{ theme: major|minor }`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FontArg {
    All(String),
    Split { latin: Option<String>, east_asian: Option<String>, complex_script: Option<String> },
    /// The theme's heading (`major`) or body (`minor`) typeface.
    Theme { major: bool },
    /// `null`: back to the typeface the styles give.
    Inherit,
}

pub(crate) fn parse_font(name: &str, value: &Value) -> Result<FontArg, ToolError> {
    let bad = || ToolError::invalid(format!("{name} is a typeface name or {{ latin?, east_asian?, complex_script? }}"));
    match value {
        Value::String(s) if !s.trim().is_empty() => Ok(FontArg::All(s.trim().to_string())),
        Value::Object(map) if map.contains_key("theme") => match (map.len(), map.get("theme").and_then(Value::as_str)) {
            (1, Some("major")) => Ok(FontArg::Theme { major: true }),
            (1, Some("minor")) => Ok(FontArg::Theme { major: false }),
            _ => Err(ToolError::invalid(format!("{name} is {{ \"theme\": \"major\" | \"minor\" }} for a theme typeface"))),
        },
        Value::Object(map) => {
            let get = |k: &str| -> Result<Option<String>, ToolError> {
                match map.get(k) {
                    None | Some(Value::Null) => Ok(None),
                    Some(Value::String(s)) if !s.trim().is_empty() => Ok(Some(s.trim().to_string())),
                    _ => Err(bad()),
                }
            };
            let split = FontArg::Split { latin: get("latin")?, east_asian: get("east_asian")?, complex_script: get("complex_script")? };
            if split == (FontArg::Split { latin: None, east_asian: None, complex_script: None }) {
                return Err(bad());
            }
            Ok(split)
        }
        Value::Null => Ok(FontArg::Inherit),
        _ => Err(bad()),
    }
}

/// A true or false argument.
pub(crate) fn parse_bool(name: &str, value: &Value) -> Result<bool, ToolError> {
    value.as_bool().ok_or_else(|| ToolError::invalid(format!("{name} is true or false")))
}

/// The arguments that are not a known name (a misspelled `colour` is not ignored).
pub(crate) fn only_known(args: &Value, known: &[&str]) -> Result<(), ToolError> {
    if let Some(map) = args.as_object() {
        for key in map.keys() {
            if !known.contains(&key.as_str()) {
                return Err(ToolError::invalid(format!("{key} is not an argument of this tool")));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_sizes_and_fonts_have_one_shape() {
        assert_eq!(parse_color("color", &json!("#ff8000")).unwrap(), ColorArg::Rgb(Rgb(0xFF8000)));
        assert_eq!(parse_color("color", &json!({ "theme": "accent1", "brightness": 0.4 })).unwrap(), ColorArg::Theme { name: "accent1".into(), brightness: 0.4 });
        for bad in [json!("ff8000"), json!("#ff80"), json!("#gg0000"), json!({ "theme": "accent9" }), json!({ "theme": "accent1", "brightness": 2 }), json!(5)] {
            assert_eq!(parse_color("color", &bad).unwrap_err().code, "invalid_argument", "{bad}");
        }
        assert_eq!(parse_color("color", &Value::Null).unwrap(), ColorArg::Inherit);
        assert_eq!(parse_size("size", &json!(10.5)).unwrap(), 1050);
        for bad in [json!(0.5), json!(410), json!(10.3), json!("12")] {
            assert_eq!(parse_size("size", &bad).unwrap_err().code, "invalid_argument", "{bad}");
        }
        assert_eq!(parse_font("font", &json!("BIZ UDゴシック")).unwrap(), FontArg::All("BIZ UDゴシック".into()));
        assert_eq!(parse_font("font", &json!({ "east_asian": "游明朝" })).unwrap(), FontArg::Split { latin: None, east_asian: Some("游明朝".into()), complex_script: None });
        assert_eq!(parse_font("font", &json!({})).unwrap_err().code, "invalid_argument");
        assert_eq!(parse_font("font", &json!({ "theme": "minor" })).unwrap(), FontArg::Theme { major: false });
        assert_eq!(parse_font("font", &json!({ "theme": "major" })).unwrap(), FontArg::Theme { major: true });
        assert_eq!(parse_font("font", &Value::Null).unwrap(), FontArg::Inherit);
        for bad in [json!({ "theme": "other" }), json!({ "theme": "minor", "latin": "Arial" })] {
            assert_eq!(parse_font("font", &bad).unwrap_err().code, "invalid_argument", "{bad}");
        }
    }
}
