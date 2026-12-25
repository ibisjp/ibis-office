// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The models of a connection's service as the AI panel's dropdown offers them (K0138): a connection is a service, an address and a key, and the model is chosen in the panel from the service's own list.
//! The list is read when the panel needs it (the panel is opened, the connection is changed), in the background, and kept for five minutes; until it is read, and when it cannot be, the
//! built-in candidates of the service are offered (`Service::builtin_models`) and any other name can be typed. What was chosen is kept for the connection (`connection::last_model`).

use std::cell::RefCell;
use std::collections::HashMap;

use gpui_kit::*;

use super::client::{TestTarget, list_models};
use super::connection::{self, Connection, Service};
use crate::editor::BaseEditor;

/// How long a list that was read is used before it is read again.
const FRESH_MILLIS: u64 = 5 * 60 * 1000;

/// What is known of a connection's models.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Models {
    /// Being read.
    Loading,
    /// The service's own list.
    Ready(Vec<String>),
    /// It could not be read (the id of the words that say why).
    Failed(&'static str),
}

ibis_tls::thread_local! {
    /// By connection id: when it was read (milliseconds) and what came of it. (The panel is the window's, on the one thread.)
    static LISTS: RefCell<HashMap<String, (u64, Models)>> = RefCell::new(HashMap::new());
}

/// What is known of the models of connection `id` now (`None`: not asked yet).
pub fn known(id: &str) -> Option<Models> {
    LISTS.with(|l| l.borrow().get(id).map(|(_, m)| m.clone()))
}

/// Forget what is known of the models of a connection (it was changed or deleted).
pub fn forget(id: &str) {
    LISTS.with(|l| l.borrow_mut().remove(id));
}

/// The models to choose from: the service's own list when it was read, else the built-in candidates.
pub fn choices(connection: &Connection) -> Vec<String> {
    let list: Vec<String> = match known(&connection.id) {
        Some(Models::Ready(list)) if !list.is_empty() => list,
        _ => connection.service.builtin_models().iter().map(|m| m.to_string()).collect(),
    };
    // The models the service refused for the chat are not offered (as long as another is left); Gemini's with a free tier come first (`client::ordered_models`).
    let unusable = connection::unusable_models(&connection.id);
    let ordered = super::client::ordered_models(connection.service, list.clone(), &unusable);
    if ordered.is_empty() { super::client::ordered_models(connection.service, list, &[]) } else { ordered }
}

/// The model a send with this connection goes to: the one chosen before when the service has it (or the list is not known: it is trusted), else the first the service lists, else the
/// first built-in candidate, else (a variable's, `ANTHROPIC_MODEL`) the default the credentials give.
pub fn model_in_use(connection: &Connection, default: &str) -> String {
    let list = choices(connection);
    let ready = matches!(known(&connection.id), Some(Models::Ready(l)) if !l.is_empty());
    super::client::model_to_ask(connection.service, &connection::last_model(&connection.id), &list, ready, &connection::unusable_models(&connection.id), default)
}

impl BaseEditor {
    /// Ask for the models of the connection when they are not known or are old (in the background; the panel is drawn again when they come).
    pub(crate) fn ai_models_ensure(&mut self, connection: &Connection, cx: &mut Context<Self>) {
        if connection.service == Service::Bedrock {
            return;
        }
        let now = crate::clock::unix_millis();
        let needed = LISTS.with(|l| match l.borrow().get(&connection.id) {
            None => true,
            Some((_, Models::Loading)) => false,
            Some((at, _)) => now.saturating_sub(*at) > FRESH_MILLIS,
        });
        if !needed {
            return;
        }
        let credentials = match connection::credentials_of(connection) {
            Ok(credentials) => credentials,
            Err(_) => {
                LISTS.with(|l| l.borrow_mut().insert(connection.id.clone(), (now, Models::Failed("shell.ai.error.no-variable"))));
                return;
            }
        };
        let id = connection.id.clone();
        LISTS.with(|l| l.borrow_mut().insert(id.clone(), (now, Models::Loading)));
        let target = TestTarget {
            service: connection.service,
            base_url: connection.base_url.clone(),
            model: String::new(),
            key: credentials.key,
            region: connection.region.clone(),
            format: Default::default(),
            connection_id: Some(id.clone()),
            max_seconds: 10,
        };
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { list_models(&target) }).await;
            let state = match result {
                Ok(list) => Models::Ready(list),
                Err(error) => Models::Failed(error.summary),
            };
            this.update(cx, |_, cx| {
                LISTS.with(|l| l.borrow_mut().insert(id, (crate::clock::unix_millis(), state)));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

#[cfg(test)]
pub(crate) fn set_for_tests(id: &str, models: Models) {
    LISTS.with(|l| l.borrow_mut().insert(id.to_string(), (crate::clock::unix_millis(), models)));
}

#[cfg(test)]
mod model_choice_tests {
    // Not `super::*`: it holds gpui's own `test` attribute, which `#[test]` would then be.
    use super::{Connection, Models, Service, choices, forget, model_in_use, set_for_tests};
    use crate::ai::connection::{ApiFormat, Status};

    fn connection(id: &str, service: Service) -> Connection {
        Connection { id: id.into(), name: id.into(), service, base_url: String::new(), env: None, status: Status::Untested, region: String::new(), api_format: ApiFormat::Auto, reasoning: String::new() }
    }

    /// K0138 T10, T11, T12, T15 (R5, R6, R7, R8): the choices are the service's own list once read, the built-in candidates before and when it could not be; a connection's list is its own; the model sent is the
    /// one chosen when the service has it, else the first of the list.
    #[test]
    fn the_choices_follow_the_services_list_and_the_model_in_use_falls_back() {
        run_checks();
    }

    fn run_checks() {
        let (a, b) = (connection("k38-a", Service::Gemini), connection("k38-b", Service::Claude));
        let _env = crate::ai::connection::tests::isolated("models-gone");
        crate::ai::connection::save(&a);
        crate::ai::connection::set_last_model(&a.id, "");
        forget(&a.id);
        forget(&b.id);
        assert_eq!(choices(&a), Service::Gemini.builtin_models().iter().map(|m| m.to_string()).collect::<Vec<_>>(), "before the list is read: the built-in ones");
        set_for_tests(&a.id, Models::Loading);
        assert_eq!(choices(&a).len(), Service::Gemini.builtin_models().len());
        set_for_tests(&a.id, Models::Failed("shell.ai.error.network"));
        assert_eq!(choices(&a).len(), Service::Gemini.builtin_models().len(), "a failure: the built-in ones");
        set_for_tests(&a.id, Models::Ready(vec!["g-1".into(), "g-2".into()]));
        set_for_tests(&b.id, Models::Ready(vec!["c-1".into()]));
        assert_eq!(choices(&a), ["g-1", "g-2"]);
        assert_eq!(choices(&b), ["c-1"], "each connection has its own list");
        assert_eq!(model_in_use(&a, ""), "g-1", "none chosen: the first");
        // K0138 M3: what was chosen (or answered last, or typed: an Azure deployment is in no list) stays whatever the list says: the list that is read does not move it.
        crate::ai::connection::set_last_model(&a.id, "g-2");
        assert_eq!(model_in_use(&a, ""), "g-2");
        crate::ai::connection::set_last_model(&a.id, "g-0-retired");
        assert_eq!(model_in_use(&a, ""), "g-0-retired", "not in the list: it stays; a send that fails says so");
        assert_eq!(crate::ai::connection::last_model(&a.id), "g-0-retired", "nothing was written over it");
        crate::ai::connection::set_last_model(&a.id, "my-deployment");
        assert_eq!(model_in_use(&a, ""), "my-deployment");
        // M4: each connection has its own.
        crate::ai::connection::save(&b);
        crate::ai::connection::set_last_model(&b.id, "c-1");
        assert_eq!((model_in_use(&a, "").as_str(), model_in_use(&b, "").as_str()), ("my-deployment", "c-1"), "the other connection's value is not written over");
        // The list could not be read: what was chosen is trusted too.
        set_for_tests(&a.id, Models::Failed("shell.ai.error.network"));
        assert_eq!(model_in_use(&a, ""), "my-deployment");
        forget(&a.id);
        forget(&b.id);
    }

    /// K0138 T19: a connection that reads a variable has its model (`ANTHROPIC_MODEL`) as the default under what was chosen: used while nothing is chosen and the list is not known; the one chosen wins; a known list that lacks the default
    /// uses the list's first.
    #[test]
    fn a_variables_model_is_the_default_under_the_one_chosen() {
        let c = connection("k38-env", Service::Claude);
        forget(&c.id);
        let _env = crate::ai::connection::tests::isolated("env-default");
        crate::ai::connection::save(&c);
        assert_eq!(model_in_use(&c, "claude-env-model"), "claude-env-model", "nothing chosen, nothing read: the variable's");
        crate::ai::connection::set_last_model(&c.id, "claude-chosen");
        assert_eq!(model_in_use(&c, "claude-env-model"), "claude-chosen", "the one chosen wins");
        crate::ai::connection::set_last_model(&c.id, "");
        set_for_tests(&c.id, Models::Ready(vec!["c-1".into()]));
        assert_eq!(model_in_use(&c, "claude-env-model"), "c-1", "none chosen and a list that lacks the default: the list's first");
        forget(&c.id);
    }

    /// K0138 T29: two writers saving different connections at once keep both (the settings are written under one lock, each read-modify-write whole).
    #[test]
    fn two_saves_at_once_keep_both() {
        let _env = crate::ai::connection::tests::isolated("two-saves");
        let threads: Vec<_> = (0..2)
            .map(|n| {
                std::thread::spawn(move || {
                    for i in 0..10 {
                        crate::ai::connection::save(&connection(&format!("par{n}-{i}"), Service::OpenAi));
                    }
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        assert_eq!(crate::ai::connection::list().len(), 20, "both writers' connections are kept");
    }
}
