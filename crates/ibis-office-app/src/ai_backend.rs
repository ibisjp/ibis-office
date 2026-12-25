// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The tools of the AIアシスタント (#229, #231, K0263): `ibis-doc-service`'s catalog (the MCP server's tools) is the single source of truth.
//! Initial declarations expose every `{screen}_*` tool (reading + editing) and every `app_*` tool (excluding only `NOT_FOR_THE_AI`),
//! while tools of other screens are dynamically promoted on `app_list_category_tools`, `app_add_document`, or `app_open_document`.
//! All calls run through the same `LiveHost` as `--running-app` (`live_link.rs`): edits belong to the target window and Undo takes them back.

use std::cell::RefCell;

use gpui_kit::App;
use ibis_doc_service::categories::{
    NOT_FOR_THE_AI, ai_category_tools, ai_initial_tools, ai_other_categories, ai_screen_tools,
};
use ibis_doc_service::{Access, Limits, LiveHost, LivePolicy, Tool, catalog};
use ibis_office_shell::ai::tools::{Backend, ToolDef};
use serde_json::{Value, json};

const OPTIONAL_DOC_ID_DESC: &str = "Optional: omit to act on the current active window; pass the document_id returned by app_add_document, app_open_document, or app_list_window_documents to act on another document.";

/// Schema tailored for the AI Assistant (K0263 R3):
/// - `expected_revision` is stripped from both `properties` and `required` (the window's Undo owns ordering),
/// - `document_id` is removed from `required` ONLY, remaining in `properties` as an optional string so the AI
///   can omit it for the active window or pass another document's id (e.g., created via `app_add_document`).
fn schema_for_ai(mut schema: Value) -> Value {
    if let Some(props) = schema.get_mut("properties").and_then(Value::as_object_mut) {
        props.remove("expected_revision");
        if let Some(doc_id) = props.get_mut("document_id") {
            let mut prop = doc_id.as_object().cloned().unwrap_or_default();
            prop.insert("type".into(), json!("string"));
            prop.insert("description".into(), json!(OPTIONAL_DOC_ID_DESC));
            *doc_id = Value::Object(prop);
        }
    }
    if let Some(required) = schema.get_mut("required").and_then(Value::as_array_mut) {
        required.retain(|r| r != "document_id" && r != "expected_revision");
    }
    schema
}

fn to_tool_def(t: &Tool) -> ToolDef {
    ToolDef {
        name: t.name.to_string(),
        description: t.description.to_string(),
        parameters: schema_for_ai((t.schema)()),
        edits: matches!(t.access, Access::Edit | Access::File),
    }
}

/// Initial tools declared on `screen` (`"docx"`, `"xlsx"`, `"pptx"`): single source in `ibis-doc-service`.
fn definitions(screen: &str) -> Vec<ToolDef> {
    ai_initial_tools(screen).into_iter().map(to_tool_def).collect()
}

/// Tools of one catalog category for dynamic promotion (`app_list_category_tools`, K0263).
fn category_definitions(category: &str) -> Vec<ToolDef> {
    ai_category_tools(category).into_iter().map(to_tool_def).collect()
}

/// All tools of one document format screen for dynamic cross-format promotion (`app_add_document` / `app_open_document`, K0263).
fn screen_definitions(screen: &str) -> Vec<ToolDef> {
    ai_screen_tools(screen).into_iter().map(to_tool_def).collect()
}

/// The lines for the system words: ONLY categories of other screens not already declared initially (zero overlap with `{screen}_*` or `app_*`).
fn guide(screen: &str) -> String {
    ai_other_categories(screen)
        .into_iter()
        .map(|c| format!("[{}] {}: {}", c.id, c.title, c.description))
        .collect::<Vec<_>>()
        .join("\n")
}

fn edit_names() -> Vec<String> {
    catalog()
        .iter()
        .filter(|t| matches!(t.access, Access::Edit | Access::File) && !NOT_FOR_THE_AI.contains(&t.name))
        .map(|t| t.name.to_string())
        .collect()
}

ibis_tls::thread_local! {
    static HOST: RefCell<Option<LiveHost>> = const { RefCell::new(None) };
}

fn call(cx: &mut App, window_id: &str, name: &str, args: &Value, allow: &[std::path::PathBuf]) -> Result<Value, String> {
    // Every tool of the catalog except the ones that instruct the Assistant itself.
    let Some(tool) = catalog().iter().find(|t| t.name == name).filter(|t| !NOT_FOR_THE_AI.contains(&t.name)) else {
        return Err(format!("no tool {name}"));
    };
    let mut args = args.clone();
    if !args.is_object() {
        args = Value::Object(Default::default());
    }
    // Target the window the AI is in unless it explicitly passes another document_id (e.g., created by app_add_document).
    let schema = (tool.schema)();
    let needs_document = schema["required"].as_array().is_some_and(|r| r.iter().any(|n| n == "document_id"));
    if needs_document {
        let named = args.get("document_id").and_then(Value::as_str).filter(|id| !id.is_empty()).map(str::to_string);
        args["document_id"] = Value::String(named.unwrap_or_else(|| window_id.to_string()));
    }
    let policy = LivePolicy { allow_dirs: allow.to_vec(), read_only: false, limits: Limits::default() };
    HOST.with(|host| {
        let mut host = host.borrow_mut();
        let host = host.get_or_insert_with(|| {
            #[cfg(not(target_family = "wasm"))]
            // The app itself, whatever the user named it; a test program is not started again.
            let exporter = std::env::current_exe().ok().filter(|_| !ibis_office_shell::external::is_test_program());
            #[cfg(target_family = "wasm")]
            let exporter = None;
            LiveHost::new(env!("CARGO_PKG_VERSION"), exporter)
        });
        host.call(&mut crate::live_windows::AppWindows(cx), policy, name, &args).map_err(|e| e.to_string())
    })
    .map(|mut result| {
        // The Assistant is not told of the tools that instruct itself.
        if let Some(list) = result.get_mut("tools").and_then(Value::as_array_mut) {
            list.retain(|t| !t["name"].as_str().is_some_and(|n| NOT_FOR_THE_AI.contains(&n)));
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

/// Order categories: the active screen first, `app-documents` next, other screens last; `app-assistant` omitted.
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
    ibis_office_shell::ai::tools::register(Backend {
        definitions,
        category_definitions,
        screen_definitions,
        guide,
        edit_names,
        call,
    });
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use ibis_doc_service::categories::{CATEGORIES, ai_all_tools};
    use ibis_office_shell::ai::chat::{
        ChatMsg, OPENAI_MAX_TOOLS, gemini_schema, wire_bedrock_request_body, wire_openai_responses_body,
        wire_stream_request_body,
    };
    use ibis_office_shell::ai::connection::Service as AiService;
    use ibis_office_shell::ai::host_chat::HostRequest;

    /// K0196 + K0263: `app_add_document` is automatically included in initial declarations as part of `app_*`,
    /// is NOT duplicated in `guide(screen)`, and is NOT in `edit_names()` (executes immediately without proposal wait).
    #[test]
    fn k0196_the_tool_that_makes_a_document_is_in_initial_list_and_immediate() {
        for screen in ["docx", "xlsx", "pptx"] {
            assert!(
                definitions(screen).iter().any(|d| d.name == "app_add_document"),
                "{screen}: app_add_document must be included in initial app_* declarations"
            );
            assert!(
                !guide(screen).contains("app_add_document"),
                "{screen}: guide must not duplicate already-declared app_add_document"
            );
        }
        assert!(
            !edit_names().iter().any(|n| n == "app_add_document"),
            "app_add_document executes immediately without waiting for Apply"
        );
    }

    /// K0263 T01: On every screen (`xlsx`, `docx`, `pptx`), initial `definitions(screen)` equals
    /// `{ t ∈ catalog() | (t starts with {screen}_ or app_) && t ∉ NOT_FOR_THE_AI }` with zero missing or extra items,
    /// and stays within OpenAI's 128-tool cap (R8).
    #[test]
    fn k0263_t01_initial_definitions_equal_screen_and_app_catalog() {
        for screen in ["xlsx", "docx", "pptx"] {
            let defs = definitions(screen);
            assert!(
                defs.len() <= OPENAI_MAX_TOOLS,
                "{screen}: initial tool count {} exceeds OpenAI 128 limit",
                defs.len()
            );
            let actual: BTreeSet<String> = defs.iter().map(|d| d.name.clone()).collect();
            assert_eq!(actual.len(), defs.len(), "{screen}: duplicate names in initial definitions");
            let prefix = format!("{screen}_");
            let expected: BTreeSet<String> = catalog()
                .iter()
                .filter(|t| (t.name.starts_with(&prefix) || t.name.starts_with("app_")) && !NOT_FOR_THE_AI.contains(&t.name))
                .map(|t| t.name.to_string())
                .collect();
            assert_eq!(actual, expected, "{screen}: initial definitions diverged from catalog single source");
            for forbidden in NOT_FOR_THE_AI {
                assert!(!actual.contains(forbidden), "{screen}: forbidden tool {forbidden} leaked");
            }
        }
        // Spot-check editing + app tools that previously failed on real Gemini.
        let xlsx_names: BTreeSet<String> = definitions("xlsx").into_iter().map(|d| d.name).collect();
        for must in ["xlsx_set_cells", "xlsx_insert_chart", "xlsx_insert_shape", "app_add_document", "app_save_document"] {
            assert!(xlsx_names.contains(must), "xlsx initial definitions must contain {must}");
        }
        let docx_names: BTreeSet<String> = definitions("docx").into_iter().map(|d| d.name).collect();
        for must in ["docx_insert_text", "docx_insert_table", "app_add_document"] {
            assert!(docx_names.contains(must), "docx initial definitions must contain {must}");
        }
    }

    fn extract_gemini_names(body: &Value) -> Vec<String> {
        body["tools"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| t.get("functionDeclarations").and_then(Value::as_array))
            .flatten()
            .filter_map(|d| d.get("name").and_then(Value::as_str).map(str::to_string))
            .collect()
    }

    fn extract_openai_chat_names(body: &Value) -> Vec<String> {
        body["tools"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| t.pointer("/function/name").and_then(Value::as_str).map(str::to_string))
            .collect()
    }

    fn extract_openai_responses_names(body: &Value) -> Vec<String> {
        body["tools"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|t| t.get("type").and_then(Value::as_str) == Some("function"))
            .filter_map(|t| t.get("name").and_then(Value::as_str).map(str::to_string))
            .collect()
    }

    fn extract_claude_names(body: &Value) -> Vec<String> {
        body["tools"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| t.get("name").and_then(Value::as_str).map(str::to_string))
            .collect()
    }

    fn extract_bedrock_names(body: &Value) -> Vec<String> {
        body.pointer("/toolConfig/tools")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|t| t.pointer("/toolSpec/name").and_then(Value::as_str).map(str::to_string))
            .collect()
    }

    fn extract_host_names(body: &Value) -> Vec<String> {
        body["tools"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| t.get("name").and_then(Value::as_str).map(str::to_string))
            .collect()
    }

    fn assert_no_dups(names: &[String], label: &str) {
        let uniq: BTreeSet<&String> = names.iter().collect();
        assert_eq!(uniq.len(), names.len(), "{label}: duplicate function declarations detected");
    }

    /// K0263 T02: 100% MCP <-> AI wire JSON parity across ALL 4 providers (Gemini, OpenAI Chat & Responses,
    /// Claude, Bedrock) + `HostRequest` on ALL 3 screens (`xlsx`, `docx`, `pptx`).
    #[test]
    fn k0263_t02_mcp_ai_wire_json_100pct_parity_all_providers() {
        let mcp_service = ibis_doc_service::Service::new(&[], false, Limits::default());
        let mcp_set: BTreeSet<String> = mcp_service
            .tools()
            .iter()
            .filter(|t| !NOT_FOR_THE_AI.contains(&t.name))
            .map(|t| t.name.to_string())
            .collect();
        let single_source: BTreeSet<String> = ai_all_tools().into_iter().map(|t| t.name.to_string()).collect();
        assert_eq!(mcp_set, single_source, "MCP Service::tools() \\ NOT_FOR_THE_AI must equal ai_all_tools()");

        let msgs = vec![ChatMsg::user("parity")];
        for screen in ["xlsx", "docx", "pptx"] {
            let init = definitions(screen);
            let mut full_promoted = init.clone();
            let mut seen: BTreeSet<String> = full_promoted.iter().map(|t| t.name.clone()).collect();
            for cat in &CATEGORIES {
                for t in category_definitions(cat.id) {
                    if seen.insert(t.name.clone()) {
                        full_promoted.push(t);
                    }
                }
            }

            // 1) Providers without 128 cap: Gemini, Claude, Bedrock, HostRequest — full union in a single wire payload == M
            let gem_v: Value = serde_json::from_str(&wire_stream_request_body(AiService::Gemini, &msgs, &full_promoted, "", false)).unwrap();
            let gem = extract_gemini_names(&gem_v);
            assert_no_dups(&gem, &format!("{screen}/gemini"));
            assert_eq!(gem.into_iter().collect::<BTreeSet<_>>(), mcp_set, "{screen}/gemini wire parity");

            let claude_v: Value = serde_json::from_str(&wire_stream_request_body(AiService::Claude, &msgs, &full_promoted, "", false)).unwrap();
            let claude = extract_claude_names(&claude_v);
            assert_no_dups(&claude, &format!("{screen}/claude"));
            assert_eq!(claude.into_iter().collect::<BTreeSet<_>>(), mcp_set, "{screen}/claude wire parity");

            let bedrock_v: Value = serde_json::from_str(&wire_bedrock_request_body(&msgs, &full_promoted, "")).unwrap();
            let bedrock = extract_bedrock_names(&bedrock_v);
            assert_no_dups(&bedrock, &format!("{screen}/bedrock"));
            assert_eq!(bedrock.into_iter().collect::<BTreeSet<_>>(), mcp_set, "{screen}/bedrock wire parity");

            let host_v = HostRequest { system: String::new(), messages: msgs.clone(), tools: full_promoted.clone() }.to_json();
            let host = extract_host_names(&host_v);
            assert_no_dups(&host, &format!("{screen}/host"));
            assert_eq!(host.into_iter().collect::<BTreeSet<_>>(), mcp_set, "{screen}/host wire parity");

            // 2) OpenAI Chat Completions & Responses (128-tool cap per single request):
            //    union of initial payload + per-category promoted payloads must equal M with zero missing/extra.
            let mut oa_chat_union = BTreeSet::new();
            let mut oa_resp_union = BTreeSet::new();
            let init_chat_v: Value = serde_json::from_str(&wire_stream_request_body(AiService::OpenAi, &msgs, &init, "", false)).unwrap();
            let init_chat = extract_openai_chat_names(&init_chat_v);
            assert_no_dups(&init_chat, &format!("{screen}/openai-chat-init"));
            assert!(init_chat.len() <= OPENAI_MAX_TOOLS);
            oa_chat_union.extend(init_chat);

            let init_resp_v: Value = serde_json::from_str(&wire_openai_responses_body(&msgs, &init, "", false)).unwrap();
            let init_resp = extract_openai_responses_names(&init_resp_v);
            assert_no_dups(&init_resp, &format!("{screen}/openai-resp-init"));
            assert!(init_resp.len() <= OPENAI_MAX_TOOLS);
            oa_resp_union.extend(init_resp);

            for cat in ai_other_categories(screen) {
                let mut combined = init.clone();
                let mut seen_c: BTreeSet<String> = combined.iter().map(|t| t.name.clone()).collect();
                for t in category_definitions(cat.id) {
                    if seen_c.insert(t.name.clone()) {
                        combined.push(t);
                    }
                }
                let chat_v: Value = serde_json::from_str(&wire_stream_request_body(AiService::OpenAi, &msgs, &combined, "", false)).unwrap();
                let chat_n = extract_openai_chat_names(&chat_v);
                assert_no_dups(&chat_n, &format!("{screen}/openai-chat/{}", cat.id));
                assert!(chat_n.len() <= OPENAI_MAX_TOOLS);
                oa_chat_union.extend(chat_n);

                let resp_v: Value = serde_json::from_str(&wire_openai_responses_body(&msgs, &combined, "", false)).unwrap();
                let resp_n = extract_openai_responses_names(&resp_v);
                assert_no_dups(&resp_n, &format!("{screen}/openai-resp/{}", cat.id));
                assert!(resp_n.len() <= OPENAI_MAX_TOOLS);
                oa_resp_union.extend(resp_n);
            }
            assert_eq!(oa_chat_union, mcp_set, "{screen}/openai-chat union wire parity");
            assert_eq!(oa_resp_union, mcp_set, "{screen}/openai-responses union wire parity");
        }
    }

    /// K0263 T03: `guide(screen)` never duplicates any initially declared `{screen}_*` or `app_*` tool,
    /// listing ONLY undeclared categories of the other two screens.
    #[test]
    fn k0263_t03_guide_excludes_all_initially_declared_tools() {
        for screen in ["xlsx", "docx", "pptx"] {
            let g = guide(screen);
            assert!(!g.is_empty(), "{screen}: guide must mention other screens' categories");
            for d in definitions(screen) {
                assert!(!g.contains(&d.name), "{screen}: guide duplicated initially declared tool {}", d.name);
            }
            for cat in ai_other_categories(screen) {
                assert!(g.contains(&format!("[{}]", cat.id)), "{screen}: guide missing other category {}", cat.id);
            }
            assert!(!g.contains("[app-documents]") && !g.contains("[app-assistant]"), "{screen}: guide must not list app-* categories");
            assert!(!g.contains(&format!("[{screen}-")), "{screen}: guide must not list own screen categories");
        }
    }

    /// K0263 T04: `schema_for_ai` preserves `properties["document_id"]` as an optional string with description,
    /// removes `document_id` from `required`, strips `expected_revision` from both, and produces valid schemas
    /// across 100% of `catalog()`.
    #[test]
    fn k0263_t04_schema_keeps_optional_document_id_and_valid_all_catalog() {
        let mut saw_doc_id = 0usize;
        let mut problems = Vec::new();
        for tool in catalog() {
            let orig = (tool.schema)();
            let has_orig_doc_id = orig.pointer("/properties/document_id").is_some();
            let ai = schema_for_ai(orig);
            assert!(ai.pointer("/properties/expected_revision").is_none(), "{}: expected_revision left in properties", tool.name);
            let req: Vec<&str> = ai["required"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            assert!(!req.contains(&"document_id"), "{}: document_id must be removed from required", tool.name);
            assert!(!req.contains(&"expected_revision"), "{}: expected_revision must be removed from required", tool.name);
            if has_orig_doc_id {
                saw_doc_id += 1;
                let prop = ai.pointer("/properties/document_id").unwrap_or_else(|| panic!("{}: document_id missing from properties", tool.name));
                assert_eq!(prop.get("type").and_then(Value::as_str), Some("string"), "{}: document_id type", tool.name);
                assert!(prop.get("description").and_then(Value::as_str).is_some_and(|s| !s.is_empty()), "{}: document_id description", tool.name);
            }
            walk(&gemini_schema(&ai), tool.name, &mut problems);
        }
        assert!(saw_doc_id > 150, "expected >150 tools with document_id, saw {saw_doc_id}");
        assert!(problems.is_empty(), "{problems:?}");
    }

    /// The keys of Gemini's `parameters` (a subset of OpenAPI's Schema): nothing else may be left in what is sent, or the whole send is a 400 (INVALID_ARGUMENT).
    const GEMINI_KEYS: [&str; 24] = [
        "type", "format", "description", "nullable", "enum", "items", "properties", "required", "minItems", "maxItems", "minimum", "maximum", "minLength", "maxLength", "pattern", "anyOf", "propertyOrdering", "default",
        "example", "title", "minProperties", "maxProperties", "min", "max",
    ];

    /// The valid `Schema.Type` values accepted by Gemini OpenAPI Schema (`null` is NOT a valid type; use `nullable: true`).
    const GEMINI_TYPES: [&str; 6] = ["string", "number", "integer", "boolean", "array", "object"];

    fn walk(schema: &Value, path: &str, problems: &mut Vec<String>) {
        walk_node(schema, path, true, problems);
    }

    fn walk_node(schema: &Value, path: &str, is_root: bool, problems: &mut Vec<String>) {
        let Some(map) = schema.as_object() else {
            problems.push(format!("{path}: not an object"));
            return;
        };
        for (key, value) in map {
            if !GEMINI_KEYS.contains(&key.as_str()) {
                problems.push(format!("{path}: the key {key} is not Gemini's"));
            }
            match key.as_str() {
                "type" => match value.as_str() {
                    Some(t) if GEMINI_TYPES.contains(&t) => {}
                    Some(t) => problems.push(format!("{path}: invalid Gemini type {t:?}")),
                    None => problems.push(format!("{path}: type is not a word")),
                },
                "enum" if !value.as_array().is_some_and(|a| a.iter().all(Value::is_string)) => problems.push(format!("{path}: enum is not strings")),
                "properties" => value.as_object().into_iter().flatten().for_each(|(k, v)| walk_node(v, &format!("{path}.{k}"), false, problems)),
                "items" => walk_node(value, &format!("{path}[]"), false, problems),
                "anyOf" => {
                    match value.as_array() {
                        Some(arr) if !arr.is_empty() => arr.iter().enumerate().for_each(|(i, v)| walk_node(v, &format!("{path}|{i}"), false, problems)),
                        _ => problems.push(format!("{path}: anyOf must be a non-empty array")),
                    }
                }
                _ => {}
            }
        }
        if map.get("type").is_none() && !map.contains_key("anyOf") {
            problems.push(format!("{path}: no type"));
        }
        if map.contains_key("type") && map.contains_key("anyOf") {
            problems.push(format!("{path}: cannot combine type and anyOf"));
        }
        if map.contains_key("nullable") && map.contains_key("anyOf") {
            problems.push(format!("{path}: cannot combine nullable and anyOf (put nullable on a typed branch)"));
        }
        if map.get("type").and_then(Value::as_str) == Some("array") && !map.contains_key("items") {
            problems.push(format!("{path}: array schema is missing required `items` field"));
        }
        if !is_root && map.get("type").and_then(Value::as_str) == Some("object") {
            let empty_props = map.get("properties").and_then(Value::as_object).is_none_or(|p| p.is_empty());
            if empty_props {
                problems.push(format!("{path}: nested object schema must have non-empty `properties` for Gemini"));
            }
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
                "d": {"type": "integer", "enum": [1, 2]}, "e": {"type": "array", "items": {"type": "object", "additionalProperties": true, "properties": {"k": {"type": "string"}}}},
                "f": {"type": "array"},
                "g": {"type": ["string", "number", "boolean", "null"]},
                "h": {"oneOf": [{"type": "string"}, {"type": "null"}]}
            }
        });
        let out = gemini_schema(&schema);
        assert_eq!(out["properties"]["a"], serde_json::json!({"type": "string", "nullable": true, "description": "x"}));
        assert_eq!(out["properties"]["b"], serde_json::json!({"type": "string", "enum": ["fixed"]}));
        assert_eq!(out["properties"]["c"]["anyOf"][0], serde_json::json!({"type": "integer"}));
        assert!(out["properties"]["d"].get("enum").is_none() && out["properties"]["d"]["description"].as_str().unwrap().contains("One of: 1, 2"));
        assert!(out["properties"]["f"].get("items").is_some(), "missing items on array is auto-filled");
        assert_eq!(out["properties"]["g"]["anyOf"].as_array().unwrap().len(), 3, "multi-type array converted to anyOf");
        assert!(out["properties"]["g"].get("nullable").is_none(), "nullable moved onto typed branch of anyOf");
        assert_eq!(out["properties"]["g"]["anyOf"][0]["nullable"], serde_json::json!(true));
        assert_eq!(out["properties"]["h"], serde_json::json!({"type": "string", "nullable": true}), "oneOf with null flattened");
        assert_eq!(out["required"], serde_json::json!(["a"]));
        let mut problems = Vec::new();
        walk(&out, "root", &mut problems);
        assert!(problems.is_empty(), "{problems:?}");
        assert!(out.get("additionalProperties").is_none() && out.get("$schema").is_none());
    }
}
