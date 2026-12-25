// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0194: the tools in categories. The catalog is long (about 190 tools); a client that cannot hold it all (the AI Assistant, an MCP client started with `--tool-categories`)
//! asks `app_list_tool_categories` for the categories, then `app_list_category_tools` for the tools of one, and calls a tool by its name.
//! The categories are made from the catalog's tool names here, in one place (a tool added to the catalog is put in its category by its name; the unit test names a tool that falls in none).

use serde_json::{Value, json};

use crate::catalog::{Access, Tool, catalog, object, string};
use crate::error::ToolError;
use crate::service::{Args, Service};

/// The two tools that find tools: they are in no category.
pub const FINDERS: [&str; 2] = ["app_list_tool_categories", "app_list_category_tools"];

/// The tools that instruct the AI Assistant itself: they are for an MCP client, and the AI Assistant is not given them.
pub const NOT_FOR_THE_AI: [&str; 3] = ["app_add_assistant_prompt", "app_get_assistant_status", "app_get_assistant_result"];

/// A category: its id, title and what it holds.
pub struct Category {
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
}

/// In the order a client that looks through them one after the other reads the least: the small ones (by what `app_list_category_tools` gives) first within a screen.
pub const CATEGORIES: [Category; 10] = [
    Category { id: "app-documents", title: "Documents and files", description: "Open, save, export and close documents; the documents open in the windows; undo and redo; the files of the allowed folder; the text of a PDF." },
    Category { id: "app-assistant", title: "The AI Assistant", description: "Give the AI Assistant of the running ibisOffice a prompt and read its status and its result." },
    Category { id: "docx-layout", title: "Document page layout", description: "Page setup, page color, headers and footers, page numbers and breaks, the table of contents, the watermark and the document's properties (docx)." },
    Category { id: "docx-text", title: "Document text", description: "Read, find, replace, insert and delete the text of a document (docx); paragraphs, styles, numbering, hyperlinks, fields, comments and tracked changes." },
    Category { id: "docx-objects", title: "Document tables, pictures and shapes", description: "Tables and their cells, pictures, shapes, text boxes, charts and content controls in a document (docx)." },
    Category { id: "pptx-slides", title: "Presentation slides", description: "Slides (add, copy, move, delete), layouts, the theme, notes, comments, transitions, animations, headers and footers and the size (pptx)." },
    Category { id: "pptx-objects", title: "Presentation shapes and text", description: "Shapes, text, tables, pictures, charts, connectors and hyperlinks on a slide; their frames, fills, lines, grouping and order (pptx)." },
    Category { id: "xlsx-objects", title: "Spreadsheet charts, shapes and notes", description: "Charts, shapes, pictures, comments, hyperlinks, tables, conditional formats and validations on a sheet (xlsx)." },
    Category { id: "xlsx-sheets", title: "Spreadsheet sheets and workbook", description: "Sheets (add, rename, move, hide), names, calculation, protection, page setup, freeze panes, filters, SQL queries and the workbook's properties (xlsx)." },
    Category { id: "xlsx-cells", title: "Spreadsheet cells", description: "Read and write cells, copy, move, clear, find, replace, sort; formats, borders, sizes; rows and columns (xlsx)." },
];

/// The category of a tool, by its name; `None` for the two finders (and for a name that fits no category: the unit test names it).
pub fn category_of(name: &str) -> Option<&'static str> {
    if FINDERS.contains(&name) {
        return None;
    }
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    Some(if let Some(rest) = name.strip_prefix("app_") {
        if rest.contains("assistant") { "app-assistant" } else { "app-documents" }
    } else if name.starts_with("docx_") {
        if has(&["page_setup", "page_color", "_header", "_footer", "watermark", "page_break", "page_number", "table_of_contents", "document_properties"]) {
            "docx-layout"
        } else if has(&["table", "picture", "shape", "text_box", "chart", "content_control"]) {
            "docx-objects"
        } else {
            "docx-text"
        }
    } else if name.starts_with("xlsx_") {
        if has(&["chart", "shape", "picture", "comment", "hyperlink", "_table", "conditional", "validation", "_line", "_fill"]) {
            "xlsx-objects"
        } else if has(&["sheet_view", "_sheet", "_name", "calculat", "protection", "page_setup", "freeze", "auto_filter", "sql", "document_properties"]) {
            "xlsx-sheets"
        } else {
            "xlsx-cells"
        }
    } else if name.starts_with("pptx_") {
        if has(&["slide", "notes", "theme", "transition", "animation", "layout", "header_footer", "document_properties", "comment", "handout"]) { "pptx-slides" } else { "pptx-objects" }
    } else {
        return None;
    })
}

pub(crate) fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "app_list_tool_categories",
            description: "The tools are in categories (documents and files, document text, spreadsheet cells, and so on). This gives each category's id, title and description; app_list_category_tools gives the tools of one, and a tool is called by its name.",
            access: Access::Read,
            returns_content: false,
            schema: &|| object(&[], &[]),
            run: list_categories,
        },
        Tool {
            name: "app_list_category_tools",
            description: "The tools of one category (its id is in app_list_tool_categories): each tool's name, what it does and the arguments it takes. Call a tool you found here by its name.",
            access: Access::Read,
            returns_content: false,
            schema: &|| object(&[("category", string("The category's id."))], &["category"]),
            run: list_category_tools,
        },
    ]
}

/// The tools of a category that the service offers (read-only drops the ones that change something).
fn offered(service: &Service, id: &str) -> Vec<&'static Tool> {
    catalog().iter().filter(|t| category_of(t.name) == Some(id) && (!service.read_only || t.access == Access::Read)).collect()
}

/// Single source of truth for the AI Assistant (K0263): every tool in the catalog except `NOT_FOR_THE_AI`.
/// Both MCP (`Service::tools()`) and the AI Assistant derive from `catalog()` with zero hand-written tool lists.
pub fn ai_all_tools() -> Vec<&'static Tool> {
    catalog().iter().filter(|t| !NOT_FOR_THE_AI.contains(&t.name)).collect()
}

/// Single source of truth for initial AI Assistant declarations on `screen` (`"docx"`, `"xlsx"`, `"pptx"`):
/// all `{screen}_*` tools (read + edit + future additions) plus all `app_*` tools, excluding only `NOT_FOR_THE_AI`.
pub fn ai_initial_tools(screen: &str) -> Vec<&'static Tool> {
    let prefix = format!("{screen}_");
    catalog()
        .iter()
        .filter(|t| !NOT_FOR_THE_AI.contains(&t.name) && (t.name.starts_with(&prefix) || t.name.starts_with("app_")))
        .collect()
}

/// Single source of truth for dynamic AI tool promotion of one category (excludes `NOT_FOR_THE_AI` and `app-assistant`).
pub fn ai_category_tools(category: &str) -> Vec<&'static Tool> {
    if category == "app-assistant" {
        return Vec::new();
    }
    catalog()
        .iter()
        .filter(|t| !NOT_FOR_THE_AI.contains(&t.name) && category_of(t.name) == Some(category))
        .collect()
}

/// Single source of truth for dynamic AI tool promotion of another format screen (`"docx"`, `"xlsx"`, `"pptx"`).
pub fn ai_screen_tools(screen: &str) -> Vec<&'static Tool> {
    let prefix = format!("{screen}_");
    catalog()
        .iter()
        .filter(|t| !NOT_FOR_THE_AI.contains(&t.name) && t.name.starts_with(&prefix))
        .collect()
}

/// Categories outside `screen` and `app-*` (the only ones not already declared initially on `screen`).
pub fn ai_other_categories(screen: &str) -> Vec<&'static Category> {
    let prefix = format!("{screen}-");
    CATEGORIES
        .iter()
        .filter(|c| !c.id.starts_with("app-") && !c.id.starts_with(&prefix))
        .collect()
}

/// Single source of truth for whether a tool's schema accepts a local filesystem path (`path`, `paths`, `folder`,
/// `*_path`, `*_paths`, including inside array-of-object items such as `xlsx_add_sql_query.inputs[].path`).
/// The browser version has no local filesystem, so `web_host_tools()` excludes these (K0295 R29 / Q3).
pub fn tool_takes_path(tool: &Tool) -> bool {
    fn schema_has_path(schema: &Value) -> bool {
        let Some(props) = schema.get("properties").and_then(Value::as_object) else {
            return false;
        };
        props.iter().any(|(k, v)| {
            matches!(k.as_str(), "path" | "paths" | "folder")
                || k.ends_with("_path")
                || k.ends_with("_paths")
                || v.get("items").is_some_and(schema_has_path)
        })
    }
    schema_has_path(&(tool.schema)())
}

/// Single source of truth for the Web host command bridge (`IbisOfficeHandle.listCommands`, K0295 R01 / R29):
/// every tool in `catalog()` except those that take a filesystem path.
pub fn web_host_tools() -> Vec<&'static Tool> {
    catalog().iter().filter(|t| !tool_takes_path(t)).collect()
}

/// Single source of truth for `IbisOfficeHandle.listCommandCategories` (K0295 R03 / R29):
/// every category in `CATEGORIES` paired with the number of `web_host_tools()` in it.
pub fn web_host_categories() -> Vec<(&'static Category, usize)> {
    let tools = web_host_tools();
    CATEGORIES
        .iter()
        .map(|c| {
            let count = tools.iter().filter(|t| category_of(t.name) == Some(c.id)).count();
            (c, count)
        })
        .collect()
}

/// Validate `args` against `tool`'s JSON Schema (required properties, `additionalProperties: false`,
/// and top-level JSON types) before invoking the tool (K0295 R05 / T16).
pub fn validate_args_against_schema(tool: &Tool, args: &Value) -> Result<(), ToolError> {
    let Some(obj) = args.as_object() else {
        return Err(ToolError::invalid("the arguments are not an object"));
    };
    let schema = (tool.schema)();
    let props = schema.get("properties").and_then(Value::as_object);
    if schema.get("additionalProperties").and_then(Value::as_bool) == Some(false)
        && let Some(props) = props
    {
        for key in obj.keys() {
            if !props.contains_key(key) {
                return Err(ToolError::invalid(format!("unknown argument: {key}")));
            }
        }
    }
    if let Some(req) = schema.get("required").and_then(Value::as_array) {
        for key in req.iter().filter_map(Value::as_str) {
            if obj.get(key).is_none_or(Value::is_null) {
                return Err(ToolError::invalid(format!("{key} is required")));
            }
        }
    }
    if let Some(props) = props {
        for (key, value) in obj {
            if value.is_null() {
                continue;
            }
            let Some(prop_schema) = props.get(key) else { continue };
            if let Some(ty) = prop_schema.get("type") {
                let matches_one = |t: &str| match t {
                    "string" => value.is_string(),
                    "integer" => value.as_i64().is_some() || value.as_u64().is_some(),
                    "number" => value.is_number(),
                    "boolean" => value.is_boolean(),
                    "array" => value.is_array(),
                    "object" => value.is_object(),
                    "null" => value.is_null(),
                    _ => true,
                };
                let ok = match ty {
                    Value::String(s) => matches_one(s),
                    Value::Array(list) => list.iter().filter_map(Value::as_str).any(matches_one),
                    _ => true,
                };
                if !ok {
                    return Err(ToolError::invalid(format!("{key} has the wrong type (expected {ty})")));
                }
            }
        }
    }
    Ok(())
}

fn list_categories(service: &mut Service, _: &Value) -> Result<Value, ToolError> {
    let list: Vec<Value> = CATEGORIES
        .iter()
        .filter_map(|c| {
            let n = offered(service, c.id).len();
            (n > 0).then(|| json!({ "id": c.id, "title": c.title, "description": c.description, "tools": n }))
        })
        .collect();
    Ok(json!({ "categories": list }))
}

fn list_category_tools(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    let id = args.str_arg("category")?;
    if !CATEGORIES.iter().any(|c| c.id == id) {
        let ids: Vec<&str> = CATEGORIES.iter().map(|c| c.id).collect();
        return Err(ToolError::invalid(format!("no category {id}: the categories are {}", ids.join(", "))));
    }
    let tools: Vec<Value> = offered(service, &id)
        .into_iter()
        .map(|t| json!({ "name": t.name, "description": t.description, "inputSchema": (t.schema)(), "readOnly": t.access == Access::Read }))
        .collect();
    Ok(json!({ "category": id, "tools": tools }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_is_in_a_category() {
        let lost: Vec<&str> = catalog().iter().map(|t| t.name).filter(|n| !FINDERS.contains(n) && category_of(n).is_none()).collect();
        assert!(lost.is_empty(), "in no category: {lost:?}");
        for c in &CATEGORIES {
            assert!(catalog().iter().any(|t| category_of(t.name) == Some(c.id)), "{} is empty", c.id);
        }
    }
}
