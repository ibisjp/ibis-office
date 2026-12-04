// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The tools of the AIアシスタント (#229, #231): a chosen core of `ibis-doc-service`'s catalog (the MCP server's tools), run on the document of the window the
//! AI is in, through the same `LiveHost` the link of `--running-app` uses (`live_link.rs`): the edit is the window's own and Undo takes it back.
//! The shell asks for them through `ibis_office_shell::ai::tools`.

use std::cell::RefCell;

use gpui_kit::App;
use ibis_doc_service::{Access, LiveHost, LivePolicy, Limits, catalog};
use ibis_office_shell::ai::tools::{Backend, ToolDef};
use serde_json::Value;

/// The tools the AI is given: the reading and the common edits of each screen (a hundred and seventy tools would take the AI's whole attention).
const CORE: &[&str] = &[
    "xlsx_list_sheets", "xlsx_get_used_range", "xlsx_get_cells", "xlsx_find_text", "xlsx_replace_text", "xlsx_set_cells", "xlsx_clear_cells", "xlsx_set_format", "xlsx_add_sheet", "xlsx_rename_sheet",
    "xlsx_insert_rows", "xlsx_insert_columns", "xlsx_delete_rows", "xlsx_delete_columns", "xlsx_merge_cells",
    "docx_get_outline", "docx_get_text", "docx_list_paragraphs", "docx_get_paragraph", "docx_find_text", "docx_insert_text", "docx_delete_text", "docx_replace_text", "docx_set_run_format",
    "docx_set_paragraph_style", "docx_set_paragraph_format", "docx_insert_paragraph", "docx_insert_table", "docx_set_table_cell",
    "pptx_list_slides", "pptx_get_slide", "pptx_get_shape_text", "pptx_get_notes", "pptx_set_shape_text", "pptx_replace_text", "pptx_set_notes", "pptx_add_slide", "pptx_delete_slide", "pptx_copy_slide",
    "pptx_move_slide", "pptx_insert_shape", "pptx_set_fill",
];

/// The schema without what the AI does not give: the document (it is the window it is in) and the revision (the window's own Undo keeps the order).
fn schema_for_ai(mut schema: Value) -> Value {
    if let Some(props) = schema.get_mut("properties").and_then(Value::as_object_mut) {
        props.remove("document_id");
        props.remove("expected_revision");
    }
    if let Some(required) = schema.get_mut("required").and_then(Value::as_array_mut) {
        required.retain(|r| r != "document_id" && r != "expected_revision");
    }
    schema
}

fn definitions(screen: &str) -> Vec<ToolDef> {
    let prefix = format!("{screen}_");
    catalog()
        .iter()
        .filter(|t| CORE.contains(&t.name) && t.name.starts_with(&prefix))
        .map(|t| ToolDef { name: t.name.to_string(), description: t.description.to_string(), parameters: schema_for_ai((t.schema)()), edits: t.access != Access::Read })
        .collect()
}

thread_local! {
    static HOST: RefCell<Option<LiveHost>> = const { RefCell::new(None) };
}

fn call(cx: &mut App, window_id: &str, name: &str, args: &Value) -> Result<Value, String> {
    if !CORE.contains(&name) {
        return Err(format!("no tool {name}"));
    }
    let mut args = args.clone();
    if !args.is_object() {
        args = Value::Object(Default::default());
    }
    args["document_id"] = Value::String(window_id.to_string());
    let policy = LivePolicy { allow_dirs: Vec::new(), read_only: false, limits: Limits::default() };
    HOST.with(|host| {
        let mut host = host.borrow_mut();
        let host = host.get_or_insert_with(|| LiveHost::new(env!("CARGO_PKG_VERSION"), None));
        host.call(&mut crate::live_windows::AppWindows(cx), policy, name, &args).map_err(|e| e.to_string())
    })
}

/// Hand the tools to the shell.
pub(crate) fn register() {
    ibis_office_shell::ai::tools::register(Backend { definitions, call });
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibis_office_shell::ai::chat::gemini_schema;

    /// The keys of Gemini's `parameters` (a subset of OpenAPI's Schema): nothing else may be left in what is sent, or the whole send is a 400 (INVALID_ARGUMENT).
    const GEMINI_KEYS: [&str; 24] = [
        "type", "format", "description", "nullable", "enum", "items", "properties", "required", "minItems", "maxItems", "minimum", "maximum", "minLength", "maxLength", "pattern", "anyOf", "propertyOrdering", "default",
        "example", "title", "minProperties", "maxProperties", "min", "max",
    ];

    fn walk(schema: &Value, path: &str, problems: &mut Vec<String>) {
        let Some(map) = schema.as_object() else {
            problems.push(format!("{path}: not an object"));
            return;
        };
        for (key, value) in map {
            if !GEMINI_KEYS.contains(&key.as_str()) {
                problems.push(format!("{path}: the key {key} is not Gemini's"));
            }
            match key.as_str() {
                "type" if !value.is_string() => problems.push(format!("{path}: type is not a word")),
                "enum" if !value.as_array().is_some_and(|a| a.iter().all(Value::is_string)) => problems.push(format!("{path}: enum is not strings")),
                "properties" => value.as_object().into_iter().flatten().for_each(|(k, v)| walk(v, &format!("{path}.{k}"), problems)),
                "items" => walk(value, &format!("{path}[]"), problems),
                "anyOf" => value.as_array().into_iter().flatten().enumerate().for_each(|(i, v)| walk(v, &format!("{path}|{i}"), problems)),
                _ => {}
            }
        }
        if map.get("type").is_none() && !map.contains_key("anyOf") {
            problems.push(format!("{path}: no type"));
        }
        if let (Some(required), Some(properties)) = (map.get("required").and_then(Value::as_array), map.get("properties").and_then(Value::as_object)) {
            for r in required.iter().filter_map(Value::as_str) {
                if !properties.contains_key(r) {
                    problems.push(format!("{path}: required {r} is not a property"));
                }
            }
        }
    }

    /// K0141 (the Gemini send answered 400 INVALID_ARGUMENT while the test connection, which sends no tools, passed): every tool of the catalog, as the chat sends it to Gemini, has only what Gemini's
    /// `parameters` takes; and as the other services take theirs (OpenAI's `parameters`, Claude's `input_schema`, Bedrock's `inputSchema.json`) it is a JSON Schema object with a type.
    #[test]
    fn every_tool_schema_is_one_each_service_takes() {
        let mut problems = Vec::new();
        let mut count = 0;
        for tool in catalog() {
            count += 1;
            let schema = schema_for_ai((tool.schema)());
            // OpenAI, Claude and Bedrock take the JSON Schema as it is: an object with its properties.
            if schema.get("type").and_then(Value::as_str) != Some("object") || !schema.get("properties").is_some_and(Value::is_object) {
                problems.push(format!("{}: the top of the schema is not an object with properties: {schema}", tool.name));
            }
            walk(&gemini_schema(&schema), tool.name, &mut problems);
        }
        assert!(count > 100, "the whole catalog is looked at: {count}");
        assert!(problems.is_empty(), "{} problems, the first: {:?}", problems.len(), problems.iter().take(10).collect::<Vec<_>>());
    }

    /// What the converter does to the keys Gemini does not have.
    #[test]
    fn the_converter_turns_json_schema_into_what_gemini_takes() {
        let schema = serde_json::json!({
            "$schema": "http://json-schema.org/draft-07/schema#", "type": "object", "additionalProperties": false, "required": ["a", "gone"],
            "properties": {
                "a": {"type": ["string", "null"], "description": "x"}, "b": {"const": "fixed"}, "c": {"oneOf": [{"type": "integer", "format": "uint8"}, {"type": "string"}]},
                "d": {"type": "integer", "enum": [1, 2]}, "e": {"type": "array", "items": {"type": "object", "additionalProperties": true, "properties": {}}}
            }
        });
        let out = gemini_schema(&schema);
        assert_eq!(out["properties"]["a"], serde_json::json!({"type": "string", "nullable": true, "description": "x"}));
        assert_eq!(out["properties"]["b"], serde_json::json!({"type": "string", "enum": ["fixed"]}));
        assert_eq!(out["properties"]["c"]["anyOf"][0], serde_json::json!({"type": "integer"}));
        assert!(out["properties"]["d"].get("enum").is_none() && out["properties"]["d"]["description"].as_str().unwrap().contains("One of: 1, 2"));
        assert_eq!(out["required"], serde_json::json!(["a"]));
        let mut problems = Vec::new();
        walk(&out, "root", &mut problems);
        assert!(problems.is_empty(), "{problems:?}");
        assert!(out.get("additionalProperties").is_none() && out.get("$schema").is_none());
    }
}
