// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The tests of `tasks/doc/test-design/ai-key-and-model.md` that need a fake service: which model the test, the panel and a send ask (AM1), what is told when a service refuses (AM2 to AM9), and
//! the rules that keep it one place (R3, R6, R7). Each runs over every service that is asked over HTTP (`HTTP`); Bedrock is in `aws.rs`.

use std::sync::Arc;
use std::time::Duration;

use super::chat::{self, ChatMsg, Item, OpenAiOptions, Target};
use super::client::fake::{FakeAi, Recorded};
use super::client::{Answer, TestError, TestTarget, http_failure, test_connection};
use super::connection::{self, Connection, Service, Status};
use super::models::{self, Models};

/// The services asked over HTTP. (R7: a service added to `Service::ALL` fails `r7_the_tests_walk_every_service` until it is here or is Bedrock.)
const HTTP: [Service; 4] = [Service::OpenAi, Service::Claude, Service::Gemini, Service::Compat];

fn test_target(service: Service, url: &str, model: &str, key: &str, id: Option<&str>) -> TestTarget {
    TestTarget { service, base_url: url.to_string(), model: model.to_string(), key: key.to_string(), region: String::new(), format: Default::default(), connection_id: id.map(str::to_string), max_seconds: 8 }
}

fn send_target(service: Service, url: &str, model: &str, key: &str, id: Option<&str>) -> Target {
    Target { service, base_url: url.to_string(), model: model.to_string(), key: key.to_string(), tools: Vec::new(), guide: String::new(), web_search: false, region: String::new(), openai: OpenAiOptions { connection_id: id.map(str::to_string), ..Default::default() }, host: None }
}

/// A send: what text came and the error, if any.
fn send(target: &Target) -> (String, Option<TestError>) {
    let stream = chat::start(target, &[ChatMsg::user("hello")]).expect("starts");
    let (mut text, mut error) = (String::new(), None);
    while let Ok(item) = stream.rx.recv_timeout(Duration::from_secs(20)) {
        match item {
            Item::Text(t) => text.push_str(&t),
            Item::Done(_) => break,
            Item::Error(e) => {
                error = Some(e);
                break;
            }
        }
    }
    (text, error)
}

/// The service's list of models in its own shape.
fn list_json(service: Service, names: &[&str]) -> String {
    match service {
        Service::Gemini => format!("{{\"models\":[{}]}}", names.iter().map(|n| format!("{{\"name\":\"models/{n}\",\"supportedGenerationMethods\":[\"generateContent\"]}}")).collect::<Vec<_>>().join(",")),
        _ => format!("{{\"data\":[{}]}}", names.iter().map(|n| format!("{{\"id\":\"{n}\"}}")).collect::<Vec<_>>().join(",")),
    }
}

/// A good answer to a streamed send (and to the test's question), in the service's own shape.
fn stream_ok(service: Service) -> String {
    let event = match service {
        Service::Claude => r#"{"type":"content_block_delta","delta":{"type":"text_delta","text":"hi"}}"#.to_string() + "\n\ndata: {\"type\":\"message_stop\"}",
        Service::Gemini => r#"{"candidates":[{"content":{"parts":[{"text":"hi"}]}}]}"#.to_string(),
        _ => r#"{"choices":[{"delta":{"content":"hi"}}]}"#.to_string() + "\n\ndata: [DONE]",
    };
    format!("data: {event}\n\n")
}

/// The model a request names: in the address for Gemini, in the body for the others.
fn asked_model(service: Service, request: &Recorded) -> String {
    if service == Service::Gemini {
        let after = request.path.split("/models/").nth(1).unwrap_or_default();
        return after.split([':', '?']).next().unwrap_or_default().to_string();
    }
    serde_json::from_str::<serde_json::Value>(&request.body).ok().and_then(|v| v.get("model").and_then(|m| m.as_str()).map(str::to_string)).unwrap_or_default()
}

/// A fake that lists `names` and answers a question or a send well.
fn fake_with_list(service: Service, names: &[&str]) -> FakeAi {
    let (list, ok) = (list_json(service, names), stream_ok(service));
    FakeAi::start(Arc::new(move |r: &Recorded| if r.method == "GET" { (200, list.clone(), vec![]) } else { (200, ok.clone(), vec![]) }))
}

fn new_connection(service: Service, url: &str) -> Connection {
    let connection = Connection { id: connection::new_id(), name: format!("{service:?}"), service, base_url: url.to_string(), env: None, status: Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() };
    connection::save(&connection);
    connection
}

fn posts(fake: &FakeAi) -> Vec<Recorded> {
    fake.all().into_iter().filter(|r| r.method == "POST").collect()
}

/// (AM1, K0138) For every service, in the four states, the panel (`model_in_use`) and the send (the request that goes out) ask the same model, and the test connection asks none when the list is read: the one chosen, else the first the service lists
/// (Gemini's with a free tier first), else the variable's, else the first of the service's built-in ones.
#[test]
fn am1_three_paths_ask_the_same_model() {
    let _env = connection::tests::isolated("am1");
    for service in HTTP {
        let (flash, pro) = if service == Service::Gemini { ("gemini-3-flash", "gemini-3-aaa-pro") } else { ("m-a", "m-b") };
        let fake = fake_with_list(service, &[pro, flash]);
        let url = fake.url();
        // None chosen, the list is read: the test passes on the list and asks no model (K0138); the panel and the send ask the first of the order (Gemini: the model with a free tier, whatever the list's order).
        let c = new_connection(service, &url);
        let tested = test_connection(&test_target(service, &url, "", "sk-test-AM1", Some(&c.id))).expect("connects");
        assert!(tested.model.is_empty(), "{service:?}: the test asks no model");
        models::set_for_tests(&c.id, Models::Ready(tested.models.clone()));
        let in_use = models::model_in_use(&c, "");
        assert_eq!(in_use, flash, "{service:?}: the panel asks the first of the order");
        let n = posts(&fake).len();
        let (text, error) = send(&send_target(service, &url, &in_use, "sk-test-AM1", None));
        assert!(error.is_none() && text == "hi", "{service:?}: {error:?}");
        let requests = posts(&fake);
        assert_eq!(requests.len(), n + 1, "{service:?}: the test sent no question");
        assert_eq!(asked_model(service, &requests[n]), in_use, "{service:?}: the send's request names the panel's model");
        // One is chosen: the panel and the send ask it; the test still asks none.
        connection::set_last_model(&c.id, pro);
        let tested = test_connection(&test_target(service, &url, pro, "sk-test-AM1", Some(&c.id))).expect("connects");
        assert!(tested.model.is_empty(), "{service:?}: the test asks no model");
        let in_use = models::model_in_use(&c, "");
        assert_eq!(in_use, pro, "{service:?}: the panel's model is the one chosen");
        let n = posts(&fake).len();
        let (_, error) = send(&send_target(service, &url, &in_use, "sk-test-AM1", None));
        assert!(error.is_none());
        assert_eq!(asked_model(service, &posts(&fake)[n]), pro, "{service:?}: the send asks the one chosen");
        // The list could not be read, none chosen: the first of the built-in ones (in the same order, `choices`).
        let c3 = new_connection(service, &url);
        models::set_for_tests(&c3.id, Models::Failed("shell.ai.error.unreachable"));
        let built_in = models::choices(&c3);
        assert_eq!(models::model_in_use(&c3, ""), built_in.first().cloned().unwrap_or_default(), "{service:?}: the first built-in one");
        // A variable's model is the default while the list is not read, the one chosen wins over it, and a list that is read and lacks the chosen one does not move it (K0138 M3).
        assert_eq!(models::model_in_use(&c3, "env-model"), "env-model", "{service:?}");
        connection::set_last_model(&c3.id, "picked");
        assert_eq!(models::model_in_use(&c3, "env-model"), "picked", "{service:?}");
        models::set_for_tests(&c3.id, Models::Ready(vec![flash.to_string()]));
        assert_eq!(models::model_in_use(&c3, "env-model"), "picked", "{service:?}: the list is read and does not have the chosen one: it stays (K0138 M3)");
    }
}

const INTERACTIONS_400: &str = r#"{"error":{"code":400,"message":"This model only supports Interactions API.","status":"INVALID_ARGUMENT"}}"#;

/// (AM2, send) Gemini says the chosen model only answers the Interactions API (400): the send is told the model cannot be used in the chat, the connection remembers it, the model leaves the choices, and the next send asks another.
#[test]
fn am2_gemini_interactions_only_400_on_a_send() {
    let _env = connection::tests::isolated("am2");
    let fake = FakeAi::start(Arc::new(|r: &Recorded| {
        if r.method == "GET" {
            (200, list_json(Service::Gemini, &["zz-agent-preview", "gemini-ok-flash"]), vec![])
        } else if r.path.contains("zz-agent-preview") {
            (400, INTERACTIONS_400.to_string(), vec![])
        } else {
            (200, stream_ok(Service::Gemini), vec![])
        }
    }));
    let c = new_connection(Service::Gemini, &fake.url());
    models::set_for_tests(&c.id, Models::Ready(vec!["gemini-ok-flash".into(), "zz-agent-preview".into()]));
    connection::set_last_model(&c.id, "zz-agent-preview");
    assert_eq!(models::model_in_use(&c, ""), "zz-agent-preview");
    let (_, error) = send(&send_target(Service::Gemini, &fake.url(), "zz-agent-preview", "sk-test-AM2", Some(&c.id)));
    assert_eq!(error.expect("told").summary, "shell.ai.error.model-unusable");
    assert_eq!(connection::unusable_models(&c.id), ["zz-agent-preview"]);
    assert!(!models::choices(&c).contains(&"zz-agent-preview".to_string()), "no longer a choice");
    let next = models::model_in_use(&c, "");
    assert_eq!(next, "gemini-ok-flash");
    let (text, error) = send(&send_target(Service::Gemini, &fake.url(), &next, "sk-test-AM2", Some(&c.id)));
    assert!(error.is_none() && text == "hi", "{error:?}");
    let asked: Vec<String> = posts(&fake).iter().map(|r| asked_model(Service::Gemini, r)).collect();
    assert_eq!(asked, ["zz-agent-preview", "gemini-ok-flash"], "the first send asked the one chosen, the second another");
}

const ZERO_429: &str = r#"{"error":{"code":429,"message":"You exceeded your current quota. * Quota exceeded for metric: generativelanguage.googleapis.com/generate_content_free_tier_requests, limit: 0, model: gemini-aaa-pro","status":"RESOURCE_EXHAUSTED","details":[{"@type":"type.googleapis.com/google.rpc.QuotaFailure","violations":[{"quotaMetric":"generativelanguage.googleapis.com/generate_content_free_tier_requests","quotaDimensions":{"model":"gemini-aaa-pro"},"quotaValue":"0"}]}]}}"#;
const MINUTE_429: &str = r#"{"error":{"code":429,"message":"You exceeded your current quota. * Quota exceeded for metric: generativelanguage.googleapis.com/generate_content_free_tier_requests, limit: 5, model: gemini-aaa-pro","status":"RESOURCE_EXHAUSTED","details":[{"@type":"type.googleapis.com/google.rpc.QuotaFailure","violations":[{"quotaId":"GenerateRequestsPerMinutePerProjectPerModel-FreeTier","quotaValue":"5"}]}]}}"#;

/// (AM3, AM4, send) Gemini's 429 on a send: a quota of zero and a per-minute limit are both told as the limit, with the model that was asked first and the service's whole words; the send is asked once.
#[test]
fn am3_am4_gemini_429_on_a_send_names_the_model_and_is_not_repeated() {
    let _env = connection::tests::isolated("am3");
    for (body, words) in [(ZERO_429, "limit: 0, model: gemini-aaa-pro"), (MINUTE_429, "limit: 5, model: gemini-aaa-pro")] {
        let fake = FakeAi::start(Arc::new(move |_: &Recorded| (429, body.to_string(), vec![])));
        let (_, error) = send(&send_target(Service::Gemini, &fake.url(), "gemini-aaa-pro", "sk-test-AM3", None));
        let error = error.expect("told");
        assert_eq!(error.summary, "shell.ai.error.rate-limit");
        assert!(error.detail.starts_with("gemini-aaa-pro: HTTP 429"), "{}", error.detail);
        assert!(error.detail.contains(words), "{}", error.detail);
        assert_eq!(posts(&fake).len(), 1);
    }
}

/// What each service says when it refuses: (status, the body it sends, the summary on the test connection, the summary on a send, a word that must be in the detail).
type Case = (u16, &'static str, &'static str, &'static str, &'static str);

fn cases(service: Service) -> Vec<Case> {
    match service {
        Service::OpenAi | Service::Compat => vec![
            (401, r#"{"error":{"message":"Incorrect API key provided: sk-test-AM5KEY","type":"invalid_request_error","code":"invalid_api_key"}}"#, "shell.ai.error.key", "shell.ai.error.key", "invalid_api_key"),
            (404, r#"{"error":{"message":"The model `gone` does not exist","type":"invalid_request_error","code":"model_not_found"}}"#, "shell.ai.error.model-not-found", "shell.ai.error.not-found", "gone"),
            (429, r#"{"error":{"message":"You exceeded your current quota. sk-test-AM5KEY","type":"insufficient_quota","code":"insufficient_quota"}}"#, "shell.ai.error.rate-limit", "shell.ai.error.rate-limit", "insufficient_quota"),
            (500, r#"{"error":{"message":"The server had an error while processing your request"}}"#, "shell.ai.error.server", "shell.ai.error.server", "The server had an error"),
        ],
        Service::Claude => vec![
            (401, r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#, "shell.ai.error.key", "shell.ai.error.key", "authentication_error"),
            (404, r#"{"type":"error","error":{"type":"not_found_error","message":"model: gone"}}"#, "shell.ai.error.model-not-found", "shell.ai.error.not-found", "gone"),
            (429, r#"{"type":"error","error":{"type":"rate_limit_error","message":"This request would exceed the rate limit. sk-test-AM5KEY"}}"#, "shell.ai.error.rate-limit", "shell.ai.error.rate-limit", "rate_limit_error"),
            (529, r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#, "shell.ai.error.server", "shell.ai.error.server", "overloaded_error"),
        ],
        Service::Gemini => vec![
            (403, r#"{"error":{"code":403,"message":"Method doesn't allow unregistered callers.","status":"PERMISSION_DENIED"}}"#, "shell.ai.error.key", "shell.ai.error.key", "PERMISSION_DENIED"),
            (404, r#"{"error":{"code":404,"message":"models/gone is not found","status":"NOT_FOUND"}}"#, "shell.ai.error.model-not-found", "shell.ai.error.not-found", "gone"),
            (500, r#"{"error":{"code":500,"message":"Internal error encountered.","status":"INTERNAL"}}"#, "shell.ai.error.server", "shell.ai.error.server", "Internal error encountered"),
        ],
        Service::Bedrock => Vec::new(),
    }
}

/// (AM5, AM6, AM11) Every service's refusals, on the test connection and on a send: each has its own words (the summary a person reads), names the status, the service's code and the model asked, and the key echoed by the
/// service is taken out. (A 429's `retry-after` header is not shown: the answer's headers are not read. Told in the report.)
#[test]
fn am5_am6_am11_every_services_refusals_say_what_they_are() {
    let _env = crate::test_env::settings_folder();
    for service in HTTP {
        for (status, body, on_test, on_send, word) in cases(service) {
            let list = list_json(service, &["m-a"]);
            let fake = FakeAi::start(Arc::new(move |r: &Recorded| if r.method == "GET" { (200, list.clone(), vec![]) } else { (status, body.to_string(), vec![]) }));
            // K0138: a list that is read is the test: nothing is asked, so a refusal of the model is not the test's.
            assert!(test_connection(&test_target(service, &fake.url(), "gone", "sk-test-AM5KEY", None)).is_ok(), "{service:?} {status}: the list was read");
            // A service whose list cannot be read is tested by the question: the refusal is told with the model asked.
            let no_list = FakeAi::start(Arc::new(move |r: &Recorded| if r.method == "GET" { (404, "{}".to_string(), vec![]) } else { (status, body.to_string(), vec![]) }));
            let error = test_connection(&test_target(service, &no_list.url(), "gone", "sk-test-AM5KEY", None)).unwrap_err();
            if status != 404 {
                assert_eq!(error.summary, on_test, "{service:?} {status}: {}", error.detail);
                assert!(error.detail.contains(word), "{service:?} {status}: the detail has {word:?}: {}", error.detail);
                assert!(error.detail.contains(&format!("gone: HTTP {status}")), "{service:?} {status}: the model asked, then the status: {}", error.detail);
            }
            assert!(!error.detail.contains("sk-test-AM5KEY"), "{service:?} {status}: the key is taken out: {}", error.detail);
            // A send: the same service, the same refusal.
            let (_, error) = send(&send_target(service, &fake.url(), "gone", "sk-test-AM5KEY", None));
            let error = error.expect("told");
            assert_eq!(error.summary, on_send, "{service:?} {status} (send): {}", error.detail);
            assert!(error.detail.starts_with(&format!("gone: HTTP {status}")), "{service:?} {status} (send): the model asked, then the status: {}", error.detail);
            assert!(error.detail.contains(word) && !error.detail.contains("sk-test-AM5KEY"), "{service:?} {status} (send): {}", error.detail);
        }
    }
}

/// (AM8) A compatible service (an address that is typed: Ollama, LM Studio, OpenRouter): no list is not a failure; a chat address that is not there is told as such, with the model; an HTML error page (not JSON) is read to its end.
#[test]
fn am8_a_compatible_service_with_no_list_and_a_page_that_is_not_json() {
    let _env = crate::test_env::settings_folder();
    let fake = FakeAi::start(Arc::new(|r: &Recorded| if r.method == "GET" { (404, "404 page not found".to_string(), vec![]) } else { (200, r#"{"choices":[{"message":{"content":"OK"}}]}"#.to_string(), vec![]) }));
    assert!(test_connection(&test_target(Service::Compat, &format!("{}/v1", fake.url()), "m", "", None)).is_ok(), "no list: the question decides");
    let none = FakeAi::start(Arc::new(|_: &Recorded| (404, "404 page not found".to_string(), vec![])));
    let error = test_connection(&test_target(Service::Compat, &format!("{}/v1", none.url()), "m", "", None)).unwrap_err();
    assert_eq!(error.summary, "shell.ai.error.not-found");
    assert!(error.detail.starts_with("m: HTTP 404") && error.detail.contains("404 page not found"), "{}", error.detail);
    let page: String = format!("<html><body>{}<p>the last words of the page</p></body></html>", (0..100).map(|n| format!("<p>line number {n} of a proxy's page</p>\n")).collect::<String>());
    let shown = page.clone();
    let proxy = FakeAi::start(Arc::new(move |_: &Recorded| (502, shown.clone(), vec![])));
    let error = test_connection(&test_target(Service::Compat, &format!("{}/v1", proxy.url()), "m", "", None)).unwrap_err();
    assert_eq!(error.summary, "shell.ai.error.server");
    assert!(error.detail.contains("line number 0 ") && error.detail.contains("the last words of the page"), "all of the page: {}", error.detail);
    let (_, error) = send(&send_target(Service::Compat, &format!("{}/v1", proxy.url()), "m", "", None));
    let error = error.expect("told");
    assert!(error.detail.starts_with("m: HTTP 502") && error.detail.contains("the last words of the page"), "{}", error.detail);
}

/// (AM9) A long, many-lined, Japanese body that echoes the key (as a header and as `key=`): the detail has it from the first line to the last, the key is taken out wherever it stands. The message box scrolls and copies
/// it whole (the scenario `an_alert_scrolls_and_copies_a_long_service_error_whole`).
#[test]
fn am9_the_detail_is_whole_and_has_no_key() {
    let _env = crate::test_env::settings_folder();
    let key = "sk-test-AM9-KEY-0123456789";
    let body: String = (0..60).map(|n| format!("\u{884c}{n}: \u{30b5}\u{30fc}\u{30d3}\u{30b9} line {n} Authorization: Bearer {key} ?key={key}\n")).collect::<String>() + "the very last line";
    assert!(body.chars().count() > 5000, "{}", body.chars().count());
    for status in [400u32, 429, 500] {
        let error = http_failure(&Answer { status, body: body.clone() }, key);
        assert!(error.detail.contains("\u{884c}0:") && error.detail.contains("\u{884c}59:") && error.detail.contains("the very last line"), "{status}: whole: {}", error.detail.chars().count());
        assert!(!error.detail.contains(key), "{status}: no key");
        assert!(error.detail.contains("Bearer ***") && error.detail.contains("?key=***"), "{status}: the key's place is shown as ***");
    }
    let json = serde_json::json!({"error": {"message": body.clone(), "status": "INVALID_ARGUMENT"}}).to_string();
    let error = http_failure(&Answer { status: 400, body: json }, key);
    assert!(error.detail.contains("the very last line") && !error.detail.contains(key), "{}", error.detail.chars().count());
    // A page without end is cut at a size, not read for ever.
    let huge = Answer { status: 500, body: "x".repeat(200_000) };
    assert!(http_failure(&huge, key).detail.chars().count() < 9000);
}

/// (R3) Every way to open the editor of a connection is one function (`ai_edit_open`): the sources have it called by the add button (the table's and the empty page's), the row and Enter, and by nothing else.
#[test]
fn r3_every_entry_opens_the_same_editor() {
    let _env = crate::test_env::settings_folder();
    fn walk(dir: &std::path::Path, count: &mut usize) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                if !path.ends_with("tests") {
                    walk(&path, count);
                }
            } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("ai/client.rs") && !path.ends_with("ai/failure_tests.rs") {
                *count += std::fs::read_to_string(&path).unwrap_or_default().matches("ai_edit_open(").count();
            }
        }
    }
    let mut count = 0;
    walk(&std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/src")), &mut count);
    assert_eq!(count, 5, "the definition and the four ways in (add, the empty page's add, row, Enter): a new way in is a new entry to test (the scenario `the_key_field_from_every_entry`)");
}

/// (R6) The detail of a failure is made in one function: `http_failure` writes "HTTP <status>" and the service's words, `naming_model` puts the model first. No other source writes them.
#[test]
fn r6_one_function_formats_the_error() {
    let _env = crate::test_env::settings_folder();
    for (name, text) in [("chat.rs", include_str!("chat.rs")), ("chat_ui.rs", include_str!("chat_ui.rs")), ("panel.rs", include_str!("panel.rs")), ("models.rs", include_str!("models.rs")), ("settings_page.rs", include_str!("settings_page.rs"))] {
        let production = text.split("#[cfg(test)]").next().unwrap();
        assert!(!production.contains("\"HTTP ") && !production.contains("format!(\"HTTP"), "{name} writes an HTTP status itself");
    }
    let chat = include_str!("chat.rs").split("#[cfg(test)]").next().unwrap();
    assert_eq!(chat.matches("naming_model(").count(), 1, "a send names the model through the one function");
    assert!(include_str!("client.rs").split("#[cfg(test)]\nmod tests").next().unwrap().matches("naming_model(").count() >= 3, "the test connection and Bedrock's do too");
}

/// (R7) The tests above walk every service: one added to `Service::ALL` is either asked over HTTP (and in `HTTP`) or is Bedrock, else this fails and says to add it.
#[test]
fn r7_the_tests_walk_every_service() {
    let _env = crate::test_env::settings_folder();
    for service in Service::ALL {
        assert!(HTTP.contains(&service) || service == Service::Bedrock, "{service:?} is in no test's list: add it to `HTTP` in failure_tests.rs (and a row to `cases`)");
        assert!(service == Service::Bedrock || !cases(service).is_empty(), "{service:?} has no refusals in `cases`");
    }
}
