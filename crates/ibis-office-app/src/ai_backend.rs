// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The tools of the AIアシスタント (#229, #231): `ibis-doc-service`'s catalog (the MCP server's tools; K0194: all of it, found by categories), run on the document of the window the
//! AI is in, through the same `LiveHost` the link of `--running-app` uses (`live_link.rs`): the edit is the window's own and Undo takes it back.
//! The shell asks for them through `ibis_office_shell::ai::tools`.

use std::cell::RefCell;

use gpui_kit::App;
use ibis_doc_service::categories::{FINDERS, NOT_FOR_THE_AI};
use ibis_doc_service::{Access, LiveHost, LivePolicy, Limits, catalog};
use ibis_office_shell::ai::tools::{Backend, ToolDef};
use serde_json::Value;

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

/// The AI is told the two tools that find tools and the screen's reading tools with their arguments (K0194: a simple read then takes no search); every other tool of the catalog (the MCP server's) is
/// listed in the guide, found in its category and called by its name.
fn definitions(screen: &str) -> Vec<ToolDef> {
    let told = |name: &str| FINDERS.contains(&name) || is_told(name, screen);
    catalog().iter().filter(|t| told(t.name)).map(|t| ToolDef { name: t.name.to_string(), description: t.description.to_string(), parameters: schema_for_ai((t.schema)()), edits: t.access == Access::Edit || t.access == Access::File }).collect()
}

/// A tool of the screen that only reads is told with its arguments.
fn is_told(name: &str, screen: &str) -> bool {
    name.starts_with(&format!("{screen}_")) && catalog().iter().any(|t| t.name == name && t.access == Access::Read)
}

/// The first sentence of a description, short.
fn one_sentence(description: &str) -> String {
    let first = description.split(". ").next().unwrap_or(description).trim_end_matches('.');
    if first.chars().count() > 90 { first.chars().take(90).collect::<String>() + "…" } else { first.to_string() }
}

/// The lines for the system words: each tool of the screen (and the `app_` ones) that was not given with its arguments, with its category: `[category] name: sentence`.
fn guide(screen: &str) -> String {
    let mut lines = Vec::new();
    for t in catalog() {
        let ours = t.name.starts_with(&format!("{screen}_")) || t.name.starts_with("app_");
        if !ours || FINDERS.contains(&t.name) || NOT_FOR_THE_AI.contains(&t.name) || is_told(t.name, screen) {
            continue;
        }
        if let Some(category) = ibis_doc_service::categories::category_of(t.name) {
            lines.push(format!("[{category}] {}: {}", t.name, one_sentence(t.description)));
        }
    }
    lines.join("\n")
}

fn edit_names() -> Vec<String> {
    catalog().iter().filter(|t| matches!(t.access, Access::Edit | Access::File) && !NOT_FOR_THE_AI.contains(&t.name)).map(|t| t.name.to_string()).collect()
}

thread_local! {
    static HOST: RefCell<Option<LiveHost>> = const { RefCell::new(None) };
}

fn call(cx: &mut App, window_id: &str, name: &str, args: &Value, allow: &[std::path::PathBuf]) -> Result<Value, String> {
    // Every tool of the catalog but the ones that instruct the Assistant itself.
    let Some(tool) = catalog().iter().find(|t| t.name == name).filter(|t| !NOT_FOR_THE_AI.contains(&t.name)) else {
        return Err(format!("no tool {name}"));
    };
    let mut args = args.clone();
    if !args.is_object() {
        args = Value::Object(Default::default());
    }
    // The document is the window the AI is in, unless it names another document (another window's, or a file it opened itself).
    let schema = (tool.schema)();
    let needs_document = schema["required"].as_array().is_some_and(|r| r.iter().any(|n| n == "document_id"));
    if needs_document {
        let named = args.get("document_id").and_then(Value::as_str).filter(|id| !id.is_empty()).map(str::to_string);
        args["document_id"] = Value::String(named.unwrap_or_else(|| window_id.to_string()));
    }
    let policy = LivePolicy { allow_dirs: allow.to_vec(), read_only: false, limits: Limits::default() };
    HOST.with(|host| {
        let mut host = host.borrow_mut();
        let host = host.get_or_insert_with(|| LiveHost::new(env!("CARGO_PKG_VERSION"), None));
        host.call(&mut crate::live_windows::AppWindows(cx), policy, name, &args).map_err(|e| e.to_string())
    })
    .map(|mut result| {
        // The Assistant is not told of the tools that instruct itself.
        if let Some(list) = result.get_mut("tools").and_then(Value::as_array_mut) {
            list.retain(|t| !t["name"].as_str().is_some_and(|n| NOT_FOR_THE_AI.contains(&n)));
            // The schemas as the AI is given them: without the document and the revision (it names neither).
            for t in list.iter_mut() {
                if let Some(schema) = t.get_mut("inputSchema") {
                    *schema = schema_for_ai(schema.take());
                }
            }
        }
        if name == "app_list_tool_categories" {
            order_categories(&mut result, screen_of_window(cx, window_id));
        }
        result
    })
}

/// The screen (`docx`, `xlsx`, `pptx`) of a window's document.
fn screen_of_window(cx: &mut App, window_id: &str) -> Option<&'static str> {
    ibis_office_shell::live_access::list(cx).into_iter().find(|w| w.id == window_id).and_then(|w| ibis_office_shell::ai::tools::screen_of(w.kind))
}

/// The categories as the AI is told them: the tools of the screen it is in first (it looks in them first, and a send holds only so many characters), the `app_` ones next, the other screens' last;
/// the one the Assistant is not given anything of (its own prompts) is left out.
fn order_categories(result: &mut Value, screen: Option<&str>) {
    let Some(list) = result.get_mut("categories").and_then(Value::as_array_mut) else { return };
    list.retain(|c| c["id"].as_str().is_some_and(|id| id != "app-assistant"));
    let rank = |c: &Value| {
        let id = c["id"].as_str().unwrap_or_default();
        if screen.is_some_and(|s| id.starts_with(&format!("{s}-"))) { 0 } else if id.starts_with("app-") { 1 } else { 2 }
    };
    list.sort_by_key(rank);
}

/// Hand the tools to the shell.
pub(crate) fn register() {
    ibis_office_shell::ai::tools::register(Backend { definitions, guide, edit_names, call });
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibis_office_shell::ai::chat::gemini_schema;

    /// K0196: `app_add_document` makes a document: the AI is not told it with its arguments from the start (that is the screen's reading tools), it is in the guide to find; and it is not a change
    /// that waits for 適用 (it is made at once).
    #[test]
    fn k0196_the_tool_that_makes_a_document_is_in_the_guide_and_not_in_the_first_list() {
        for screen in ["docx", "xlsx", "pptx"] {
            assert!(!definitions(screen).iter().any(|d| d.name == "app_add_document"), "{screen}: not in the tools told from the start");
            assert!(guide(screen).contains("app_add_document"), "{screen}: in the guide");
        }
        assert!(!edit_names().iter().any(|n| n == "app_add_document"), "a change that waits for 適用 does not include it");
    }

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
