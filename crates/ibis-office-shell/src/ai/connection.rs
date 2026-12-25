// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! AI接続情報 (#229): the list of the AI services the user connected, kept in the settings file, and what checks a connection's address.
//!
//! What is kept where:
//! * The settings file (`settings.txt`) has the list, one group of keys for each connection: `app.ai.connections` (the ids, in order),
//!   `app.ai.connection.<id>.name|service|base-url|model|env|status`, and `app.ai.selected-connection` (the one the panel uses, for the
//!   whole app).
//! * **The API key is not in the settings file as it is.** It is there encrypted (`ai.key-sealed.<id>`, see [`super::key_seal`]: AES-256-GCM, the key of the
//!   encryption in a file of its own beside the settings file), not in the operating system's vault (2026-12-01); where the seal cannot be made it is kept
//!   in memory for this run only. It is decrypted when something is sent, tested or listed, and kept in memory for the run.
//! * An environment variable is read only when the user picked it for a connection ("環境変数から読む") and connects with it; this
//!   module only asks whether it is set ([`env_is_set`]), never for its value.
//!
//! The first connection (the user's) is made in 設定 > AI; with none, nothing is sent and no environment variable is read.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, OnceLock};

/// The settings key that lists the connections' ids.
pub(crate) const LIST_KEY: &str = "app.ai.connections";
/// The settings key of the connection the panel uses.
pub(crate) const SELECTED_KEY: &str = "app.ai.selected-connection";
/// The settings key of how the AI's changes are applied.
pub(crate) const APPLY_MODE_KEY: &str = "app.ai.apply-mode";
/// The key that sends what is typed in the panel (K0138): `enter` (the default) or `shift-enter`.
pub(crate) const SEND_KEY_KEY: &str = "app.ai.send-key";
/// The settings key of the send log's switch (off by default).
pub(crate) const SEND_LOG_KEY: &str = "app.ai.send-log";
/// K0195: whether the AI may use the service's own web search and page reading ("1" / "0"; on when the key is not there).
pub(crate) const WEB_SEARCH_KEY: &str = "app.ai.web-search";
/// The old key of the fork's plain-text API key (sealed and removed at the first start that sees it).
pub(crate) const LEGACY_KEY: &str = "ai.api_key";
/// The old key of the fork's address (an address the user typed in the fork becomes the first connection's).
pub(crate) const LEGACY_BASE_URL_KEY: &str = "ai.base_url";
/// The old key of the fork's model name.
pub(crate) const LEGACY_MODEL_KEY: &str = "ai.model";

/// Which service (and so which way of talking to it) a connection is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    OpenAi,
    Claude,
    Gemini,
    /// Any service that speaks OpenAI's Chat Completions: the address is typed.
    Compat,
    /// Amazon Bedrock (the `converse-stream` of its runtime): signed with the AWS credentials of the environment or a profile, not an API key.
    Bedrock,
}

impl Service {
    pub(crate) const ALL: [Service; 5] = [Service::OpenAi, Service::Claude, Service::Gemini, Service::Compat, Service::Bedrock];

    /// The word kept in the settings file.
    pub fn id(self) -> &'static str {
        match self {
            Self::OpenAi => "openai",
            Self::Claude => "claude",
            Self::Gemini => "gemini",
            Self::Compat => "compat",
            Self::Bedrock => "bedrock",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.id() == id)
    }

    /// The address of the services that have one (the user does not type it), without a trailing slash.
    pub fn fixed_url(self) -> Option<&'static str> {
        match self {
            Self::OpenAi => Some("https://api.openai.com/v1"),
            Self::Claude => Some("https://api.anthropic.com"),
            Self::Gemini => Some("https://generativelanguage.googleapis.com"),
            Self::Compat | Self::Bedrock => None,
        }
    }

    /// The name the service has in the list (and the name a new connection starts with).
    pub fn default_name(self) -> &'static str {
        match self {
            Self::OpenAi => "OpenAI",
            Self::Claude => "Claude",
            Self::Gemini => "Gemini",
            Self::Compat => "OpenAI",
            Self::Bedrock => "Bedrock",
        }
    }

    /// The models offered before the service's own list is read (a test connection that succeeds, or one that is answered 404 for the model, replaces them with the service's list).
    /// Read 2026-12-01 from the services' own pages of models, which change: OpenAI https://developers.openai.com/api/docs/models, Anthropic
    /// https://platform.claude.com/docs/en/about-claude/models/overview (the Claude API IDs, and the Bedrock IDs of its table), Google https://ai.google.dev/gemini-api/docs/models
    /// (stable models first; `gemini-2.5-pro` and `-flash` are deprecated there). A name that is gone is answered with a 404, and the list of the service's models is then offered (`client::test_connection`).
    pub fn builtin_models(self) -> &'static [&'static str] {
        match self {
            Self::OpenAi | Self::Compat => &["gpt-6.2-astra", "gpt-6.2-sol", "gpt-6.1-terra", "gpt-6-luna"],
            Self::Claude => &["claude-sonnet-5-5", "claude-opus-5-5", "claude-haiku-5-5", "claude-fable-5-2"],
            Self::Gemini => &["gemini-flash-latest", "gemini-3.8-flash", "gemini-3.6-flash", "gemini-3.5-flash-lite", "gemini-3.1-pro-preview"],
            Self::Bedrock => &["anthropic.claude-sonnet-5-5", "anthropic.claude-opus-5-5", "anthropic.claude-haiku-5-5", "global.anthropic.claude-fable-5-2"],
        }
    }
}

/// How an OpenAI connection talks: Chat Completions, or Responses (the models that only answer there, and the newer way), or by the answer (自動).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ApiFormat {
    /// Chat Completions; when the service says the model needs Responses (a 400 that names it), Responses from then on (remembered for the connection).
    #[default]
    Auto,
    Chat,
    Responses,
}

impl ApiFormat {
    pub(crate) const ALL: [ApiFormat; 3] = [ApiFormat::Auto, ApiFormat::Chat, ApiFormat::Responses];

    pub fn id(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Chat => "chat",
            Self::Responses => "responses",
        }
    }

    pub fn from_id(id: &str) -> Self {
        Self::ALL.into_iter().find(|f| f.id() == id).unwrap_or_default()
    }
}

/// The reasoning efforts a connection can ask for (an empty text: none asked, the service's own).
pub const REASONING_EFFORTS: [&str; 4] = ["minimal", "low", "medium", "high"];

/// The environment variable a connection reads its key from ("環境変数から読む"). It also says which service the connection is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnvVar {
    OpenAiApiKey,
    AnthropicApiKey,
    GeminiApiKey,
}

impl EnvVar {
    pub(crate) const ALL: [EnvVar; 3] = [EnvVar::OpenAiApiKey, EnvVar::AnthropicApiKey, EnvVar::GeminiApiKey];

    /// The variable's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::OpenAiApiKey => "OPENAI_API_KEY",
            Self::AnthropicApiKey => "ANTHROPIC_API_KEY",
            Self::GeminiApiKey => "GEMINI_API_KEY",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.name() == name)
    }

    /// The service the variable's key is for.
    pub fn service(self) -> Service {
        match self {
            Self::OpenAiApiKey => Service::OpenAi,
            Self::AnthropicApiKey => Service::Claude,
            Self::GeminiApiKey => Service::Gemini,
        }
    }
}

static ENV_VALUE_READS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// How many times a variable's value was read (the tests: it is read when a connection is used, and at no other time).
pub fn env_value_reads() -> usize {
    ENV_VALUE_READS.load(std::sync::atomic::Ordering::SeqCst)
}

/// The value of a variable, read now (the connection is being used: connected, tested or sent through). Nothing keeps it.
fn read_env(name: &str) -> Option<String> {
    ENV_VALUE_READS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

/// What a connection is used with: its key and its model.
pub struct Credentials {
    pub key: String,
    pub model: String,
}

/// The key and the model a connection is used with, read now. A connection that reads a variable takes the key from it (and, for Claude, the model from
/// `ANTHROPIC_MODEL` when none is named); a variable that is not set is `Err` with its name (nothing is sent). One that keeps its key has it from the vault; a
/// variable such as `OPENAI_API_KEY` is never used for it, and neither is the fork's `IBIS_AI_API_KEY`.
pub fn credentials_of(connection: &Connection) -> Result<Credentials, String> {
    match connection.env {
        Some(var) => {
            let key = read_env(var.name()).ok_or_else(|| var.name().to_string())?;
            Ok(Credentials { key, model: default_model_of(connection) })
        }
        None => Ok(Credentials { key: load_key(&connection.id).unwrap_or_default(), model: last_model(&connection.id) }),
    }
}

/// The model a connection is used with when the panel has not chosen one, WITHOUT reading its key (the panel asks for it each time it is drawn, and a key is
/// read from the operating system's vault, which may ask the person each time: 2026-12-01). The one chosen before; else, for a connection that reads a variable,
/// the model that variable's tools name (`ANTHROPIC_MODEL`, `GEMINI_MODEL`).
pub fn default_model_of(connection: &Connection) -> String {
    let last = last_model(&connection.id);
    match connection.env {
        Some(var) if last.is_empty() => {
            if var == EnvVar::AnthropicApiKey {
                read_env("ANTHROPIC_MODEL").unwrap_or_default()
            } else if var == EnvVar::GeminiApiKey {
                // The standard name the Gemini tools use for the model.
                read_env("GEMINI_MODEL").unwrap_or_default()
            } else {
                String::new()
            }
        }
        _ => last,
    }
}

/// The model the connection was last used with (K0138: a connection is a service, an address and a key, and the model is chosen in the panel from the service's list; this is what was chosen, kept for the connection;
/// empty: none chosen yet). A setting that an older version kept as the connection's own `model` is moved here the first time it is read, and taken away.
pub fn last_model(id: &str) -> String {
    if let Some(old) = crate::settings::get(&field_key(id, "model")) {
        if crate::settings::get(&field_key(id, "last-model")).is_none() && !old.trim().is_empty() {
            crate::settings::set(&field_key(id, "last-model"), old.trim());
        }
        crate::settings::remove(&field_key(id, "model"));
    }
    crate::settings::get(&field_key(id, "last-model")).unwrap_or_default()
}

/// Remember the model chosen for the connection (an empty one forgets it).
pub fn set_last_model(id: &str, model: &str) {
    if find(id).is_none() {
        return;
    }
    if model.trim().is_empty() {
        crate::settings::remove(&field_key(id, "last-model"));
    } else {
        crate::settings::set(&field_key(id, "last-model"), &one_line(model.trim()));
    }
}

/// What the service told this connection: its model needs Responses (remembered in the settings, so the next send goes there at once).
pub fn remember_responses(id: &str) {
    if find(id).is_some() {
        crate::settings::set(&field_key(id, "learned-format"), "responses");
    }
}

/// The models this connection was told it cannot chat with (Gemini's Interactions API only): kept in the settings, left out of the choices.
pub fn unusable_models(id: &str) -> Vec<String> {
    let mut list: Vec<String> = crate::settings::get(&field_key(id, "unusable-models")).unwrap_or_default().split(',').filter(|m| !m.is_empty()).map(str::to_string).collect();
    list.extend(quota_zero_models(id));
    list
}

/// The day (UTC) a quota of zero was told: the free tier's quotas are counted per day, so what was told today is forgotten tomorrow.
fn today() -> u64 {
    crate::clock::unix_millis() / 86_400_000
}

/// The models whose quota was told zero for this connection's key today (`model@day`, kept in the settings): not offered, not asked, until the day changes.
pub fn quota_zero_models(id: &str) -> Vec<String> {
    let day = today().to_string();
    crate::settings::get(&field_key(id, "quota-zero-models")).unwrap_or_default().split(',').filter_map(|e| e.rsplit_once('@')).filter(|(m, d)| !m.is_empty() && *d == day).map(|(m, _)| m.to_string()).collect()
}

/// Remember that the service answered a quota of 0 for the model today (RESOURCE_EXHAUSTED, `limit: 0`).
pub fn remember_quota_zero(id: &str, model: &str) {
    if find(id).is_none() || model.is_empty() || model.contains(',') || model.contains('@') || quota_zero_models(id).iter().any(|m| m == model) {
        return;
    }
    let day = today().to_string();
    // Yesterday's are dropped here.
    remember_in(&field_key(id, "quota-zero-models"), format!("{model}@{day}"), move |e| e.rsplit_once('@').is_some_and(|(_, d)| d == day));
}

/// Remember that the service refused the model for the chat (the next ones are chosen from the rest).
pub fn remember_unusable(id: &str, model: &str) {
    if find(id).is_none() || model.is_empty() || model.contains(',') || unusable_models(id).iter().any(|m| m == model) {
        return;
    }
    remember_in(&field_key(id, "unusable-models"), model.to_string(), |e| !e.is_empty());
}

/// Add `item` to the list of models kept under `key` (at most 50; those that are not to `keep` are dropped). Two windows that add one each keep both.
fn remember_in(key: &str, item: String, keep: impl Fn(&str) -> bool + Send + Sync + 'static) {
    crate::settings::update(key, move |old| {
        let mut list: Vec<String> = old.unwrap_or_default().split(',').filter(|e| keep(e) && *e != item).map(str::to_string).collect();
        list.push(item.clone());
        list.truncate(50);
        Some(one_line(&list.join(",")))
    });
}

/// Whether a connection is told to use Responses: chosen, or learned from the service's answer when it is left to itself.
pub fn uses_responses(connection: &Connection) -> bool {
    match connection.api_format {
        ApiFormat::Responses => true,
        ApiFormat::Chat => false,
        ApiFormat::Auto => crate::settings::get(&field_key(&connection.id, "learned-format")).as_deref() == Some("responses"),
    }
}

/// The address of Bedrock's runtime in a region.
pub fn bedrock_url(region: &str) -> String {
    format!("https://bedrock-runtime.{region}.amazonaws.com")
}

/// Whether the variable is set to something (its value is not read: the setting page only says whether it is there).
pub fn env_is_set(var: EnvVar) -> bool {
    std::env::var_os(var.name()).is_some_and(|v| !v.is_empty())
}

/// What the last test connection said (kept so the list can show it; not a promise that it works now).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Status {
    #[default]
    Untested,
    Connected,
    Failed,
}

impl Status {
    fn id(self) -> &'static str {
        match self {
            Self::Untested => "untested",
            Self::Connected => "connected",
            Self::Failed => "failed",
        }
    }

    fn from_id(id: &str) -> Self {
        match id {
            "connected" => Self::Connected,
            "failed" => Self::Failed,
            _ => Self::Untested,
        }
    }
}

/// One AI接続情報.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connection {
    /// Made when the connection is added; the vault's account is made of it. Never shown.
    pub id: String,
    pub name: String,
    pub service: Service,
    /// Where requests go (no trailing slash): the service's own for OpenAI, Claude and Gemini, typed for `Compat`.
    pub base_url: String,
    /// The key comes from this variable when the user connects (no key is kept).
    pub env: Option<EnvVar>,
    pub status: Status,
    /// Bedrock's region (what the signature names); empty for the other services.
    pub region: String,
    /// How an OpenAI-compatible connection talks (the other services have their own way).
    pub api_format: ApiFormat,
    /// The reasoning effort asked for (`REASONING_EFFORTS`), or empty.
    pub reasoning: String,
}

impl Connection {
    /// What the list shows as the destination: the host (with the port when it has one).
    pub fn host(&self) -> String {
        match check_base_url(&self.base_url) {
            Ok(checked) => checked.host_port,
            Err(_) => self.base_url.clone(),
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The address

/// Why an address is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UrlError {
    Empty,
    /// Not `https://` and not `http://`.
    Scheme,
    /// There is no host after the scheme.
    NoHost,
    /// `https://user:password@host/`: the key and the documents must not go where a password is part of the address.
    Credentials,
    /// `http://` to anything but this computer (the key and the text would cross the network unprotected).
    PlainHttp,
    /// The host or the port is not well formed.
    Malformed,
}

/// An address that may be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedUrl {
    /// As it is kept: trimmed, without a trailing slash.
    pub url: String,
    /// The host with the port when there is one (`localhost:11434`).
    pub host_port: String,
    pub host: String,
    /// A private-network address (`https://192.168.0.5`): allowed, with a one-line note (a company's own server).
    pub private_network: bool,
}

fn is_dns_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '-' || c == '.' || c == '_'
}

fn parse_ipv4(host: &str) -> Option<[u8; 4]> {
    let mut parts = host.split('.');
    let mut out = [0u8; 4];
    for slot in &mut out {
        let part = parts.next()?;
        if part.is_empty() || part.len() > 3 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *slot = part.parse().ok()?;
    }
    parts.next().is_none().then_some(out)
}

/// Whether `host` is this computer (`localhost`, `127.0.0.1`, `::1`) and nothing that only starts or ends like it.
fn is_loopback(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1" || host == "::1"
}

/// Check an address the user typed (or a settings file holds): `https://`, or `http://` to this computer only; no password in it.
/// The same check runs again just before anything is sent (the settings file can be edited by hand).
pub fn check_base_url(typed: &str) -> Result<CheckedUrl, UrlError> {
    let typed = typed.trim();
    if typed.is_empty() {
        return Err(UrlError::Empty);
    }
    let lower = typed.to_ascii_lowercase();
    let (https, rest) = if lower.starts_with("https://") {
        (true, &typed["https://".len()..])
    } else if lower.starts_with("http://") {
        (false, &typed["http://".len()..])
    } else {
        return Err(UrlError::Scheme);
    };
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(authority_end);
    if authority.is_empty() {
        return Err(UrlError::NoHost);
    }
    if authority.contains('@') {
        return Err(UrlError::Credentials);
    }
    let (host, port): (String, Option<&str>) = if let Some(inner) = authority.strip_prefix('[') {
        let close = inner.find(']').ok_or(UrlError::Malformed)?;
        let after = &inner[close + 1..];
        let port = if after.is_empty() { None } else { Some(after.strip_prefix(':').ok_or(UrlError::Malformed)?) };
        let host = &inner[..close];
        if host.is_empty() || !host.chars().all(|c| c.is_ascii_hexdigit() || c == ':' || c == '.') {
            return Err(UrlError::Malformed);
        }
        (host.to_ascii_lowercase(), port)
    } else {
        match authority.rsplit_once(':') {
            Some((host, port)) => (host.to_string(), Some(port)),
            None => (authority.to_string(), None),
        }
    };
    if host.is_empty() {
        return Err(UrlError::NoHost);
    }
    if !authority.starts_with('[') && !host.chars().all(is_dns_name_char) {
        return Err(UrlError::Malformed);
    }
    if let Some(port) = port {
        match port.parse::<u32>() {
            Ok(n) if (1..=65535).contains(&n) && port.bytes().all(|b| b.is_ascii_digit()) => {}
            _ => return Err(UrlError::Malformed),
        }
    }
    let host = host.to_ascii_lowercase();
    if !https && !is_loopback(&host) {
        return Err(UrlError::PlainHttp);
    }
    let private_network = https
        && parse_ipv4(&host).is_some_and(|[a, b, ..]| a == 10 || (a == 172 && (16..=31).contains(&b)) || (a == 192 && b == 168) || (a == 169 && b == 254));
    let scheme = if https { "https" } else { "http" };
    let host_port = match port {
        Some(port) if authority.starts_with('[') => format!("[{host}]:{port}"),
        Some(port) => format!("{host}:{port}"),
        None if authority.starts_with('[') => format!("[{host}]"),
        None => host.clone(),
    };
    let tail = tail.trim_end_matches('/');
    Ok(CheckedUrl { url: format!("{scheme}://{host_port}{tail}"), host_port, host, private_network })
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The keys

/// The keys that could not be sealed (no settings folder that takes the seal file), kept for this run only.
fn session_keys() -> &'static Mutex<BTreeMap<String, String>> {
    static SESSION: OnceLock<Mutex<BTreeMap<String, String>>> = OnceLock::new();
    SESSION.get_or_init(|| Mutex::new(BTreeMap::new()))
}

/// What is known of the keys in memory is forgotten (the scenarios and the tests start from nothing).
pub fn reset_keys_for_tests() {
    key_states().lock().unwrap_or_else(|e| e.into_inner()).clear();
    session_keys().lock().unwrap_or_else(|e| e.into_inner()).clear();
    UNSEALS.store(0, std::sync::atomic::Ordering::SeqCst);
}

/// The scenarios start each one from no key known in memory (their settings and seal files are the scenario's own folder).
#[cfg(feature = "scenarios")]
pub fn replace_vault_for_scenarios() {
    reset_keys_for_tests();
    set_fixed_url_override_for_scenarios(None);
}

#[cfg(feature = "scenarios")]
fn scenario_fixed_url_override() -> &'static Mutex<Option<String>> {
    static OVERRIDE: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    OVERRIDE.get_or_init(|| Mutex::new(None))
}

/// Scenarios only: redirect fixed-URL providers (OpenAI / Claude / Gemini) to a local `FakeAi` address.
#[cfg(feature = "scenarios")]
pub fn set_fixed_url_override_for_scenarios(url: Option<String>) {
    *scenario_fixed_url_override().lock().unwrap_or_else(|e| e.into_inner()) = url;
}

/// How many times a sealed key was opened (read from the settings file and decrypted) in this process: the scenarios count it to see that drawing does not.
pub fn unseals() -> usize {
    UNSEALS.load(std::sync::atomic::Ordering::SeqCst)
}
static UNSEALS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The account an older version (before 2026-12-01) kept a connection's key under in the operating system's vault.
fn old_vault_account(id: &str) -> String {
    format!("ai.api-key.{id}")
}

/// A key an older version kept in the operating system's vault is carried to the sealed place once: for each connection that has a key of its own (no variable), has no sealed key, and has
/// one in `read` (given the old vault account), the key is sealed like any other and `forget` is called for the old account (the old copy goes). The shell itself never names a store of the
/// operating system (a rule test): the app gives the reader and the eraser where the older version had a vault (Windows). Returns how many keys were carried. Done at startup, not while drawing.
pub fn adopt_keys_from_old_vault(read: &dyn Fn(&str) -> Option<String>, forget: &dyn Fn(&str)) -> usize {
    let mut carried = 0;
    for connection in list() {
        if connection.env.is_some() || connection.service == Service::Bedrock || crate::settings::get(&sealed_key(&connection.id)).is_some() {
            continue;
        }
        let account = old_vault_account(&connection.id);
        let Some(key) = read(&account).map(|k| k.trim().to_string()).filter(|k| !k.is_empty()) else { continue };
        if save_key(&connection.id, &key) == KeyPlace::Saved {
            forget(&account);
            carried += 1;
        }
    }
    carried
}

/// The settings key of a connection's sealed key.
fn sealed_key(id: &str) -> String {
    format!("ai.key-sealed.{id}")
}

/// Where a connection's key is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyPlace {
    None,
    /// In the settings file, sealed.
    Saved,
    /// The seal could not be made: kept in memory until the app quits.
    Session,
    /// A key was saved but cannot be opened (the seal file is gone or changed): it has to be typed again.
    Lost,
}

/// Keep the key of connection `id`: sealed in the settings file, else for this run only. Never as it is in a file.
pub fn save_key(id: &str, key: &str) -> KeyPlace {
    let mut session = session_keys().lock().unwrap_or_else(|e| e.into_inner());
    let place = match super::key_seal::seal(id, key) {
        Ok(sealed) => {
            crate::settings::set(&sealed_key(id), &sealed);
            session.remove(id);
            KeyPlace::Saved
        }
        Err(error) => {
            log::warn!("the key of an AI connection could not be sealed ({error:?}); it is kept for this run only");
            session.insert(id.to_string(), key.to_string());
            KeyPlace::Session
        }
    };
    drop(session);
    let state = if place == KeyPlace::Saved { KeyState::Present(key.to_string()) } else { KeyState::Absent };
    key_states().lock().unwrap_or_else(|e| e.into_inner()).insert(id.to_string(), state);
    place
}

/// What this process knows of a connection's key. The sealed key is opened once, the first time it is needed (a send, the test of a connection, the read of the models), and kept
/// in memory until the process ends: a screen drawn thirty times a second must not read the file and decrypt each time (and, were the key in the operating system's vault, that
/// would be ten permission dialogs in a row: 2026-12-01). A key that cannot be opened is kept as that (`Lost`); the settings ask again when the person opens the connection.
#[derive(Clone, Debug, PartialEq, Eq)]
enum KeyState {
    Present(String),
    /// A sealed key is there and the seal file is (so it is saved), and it has not been opened: that is for when it is needed (the person pressed the eye, a send).
    Sealed,
    Absent,
    Lost,
}

fn key_states() -> &'static Mutex<HashMap<String, KeyState>> {
    static STATES: OnceLock<Mutex<HashMap<String, KeyState>>> = OnceLock::new();
    STATES.get_or_init(|| Mutex::new(HashMap::new()))
}

/// What is known is forgotten.
pub fn forget_key_places() {
    key_states().lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// Open the sealed key of `id` now and keep what it said.
fn read_sealed(id: &str) -> KeyState {
    let state = match crate::settings::get(&sealed_key(id)) {
        None => KeyState::Absent,
        Some(sealed) => {
            UNSEALS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            match super::key_seal::open(id, &sealed) {
                Ok(key) => KeyState::Present(key),
                Err(error) => {
                    log::warn!("the sealed key of an AI connection cannot be opened ({error:?}): it has to be typed again");
                    KeyState::Lost
                }
            }
        }
    };
    key_states().lock().unwrap_or_else(|e| e.into_inner()).insert(id.to_string(), state.clone());
    state
}

/// The key of connection `id` (for a request; not for the screen: the screen never shows a key). It is opened once per process (see `KeyState`).
pub(crate) fn load_key(id: &str) -> Option<String> {
    if let Some(key) = session_keys().lock().unwrap_or_else(|e| e.into_inner()).get(id).cloned() {
        return Some(key);
    }
    let known = key_states().lock().unwrap_or_else(|e| e.into_inner()).get(id).cloned();
    let state = match known {
        Some(KeyState::Present(key)) => return Some(key),
        Some(KeyState::Absent) => return None,
        Some(KeyState::Lost) => return None,
        Some(KeyState::Sealed) | None => read_sealed(id),
    };
    match state {
        KeyState::Present(key) => Some(key),
        _ => None,
    }
}

/// Where the key is, for the person who opened the connection in the settings: a key that was lost is looked at again (the seal file may have been put back).
pub fn key_place_again(id: &str) -> KeyPlace {
    let mut states = key_states().lock().unwrap_or_else(|e| e.into_inner());
    if states.get(id) == Some(&KeyState::Lost) {
        states.remove(id);
    }
    drop(states);
    key_place(id)
}

/// Where the key of connection `id` is, from what is known: it never reads the file (the screen asks this each time it is drawn). `None`: not found out yet.
pub fn key_place_known(id: &str) -> Option<KeyPlace> {
    if session_keys().lock().unwrap_or_else(|e| e.into_inner()).contains_key(id) {
        return Some(KeyPlace::Session);
    }
    match key_states().lock().unwrap_or_else(|e| e.into_inner()).get(id) {
        Some(KeyState::Present(_) | KeyState::Sealed) => Some(KeyPlace::Saved),
        Some(KeyState::Absent) => Some(KeyPlace::None),
        Some(KeyState::Lost) => Some(KeyPlace::Lost),
        None => None,
    }
}

/// Where the key of connection `id` is: found out once, then known (for what happens, not for drawing: open the editor, save).
pub fn key_place(id: &str) -> KeyPlace {
    if let Some(place) = key_place_known(id) {
        return place;
    }
    // Looked at without opening the key: a sealed text is there and so is the seal file. (A key that then does not open is found out when it is opened.)
    let state = match crate::settings::get(&sealed_key(id)) {
        None => KeyState::Absent,
        Some(_) if super::key_seal::seal_file_ok() => KeyState::Sealed,
        Some(_) => KeyState::Lost,
    };
    key_states().lock().unwrap_or_else(|e| e.into_inner()).insert(id.to_string(), state.clone());
    match state {
        KeyState::Sealed | KeyState::Present(_) => KeyPlace::Saved,
        KeyState::Absent => KeyPlace::None,
        KeyState::Lost => KeyPlace::Lost,
    }
}

/// Forget the key of connection `id` (the sealed one and the session's).
pub fn delete_key(id: &str) {
    session_keys().lock().unwrap_or_else(|e| e.into_inner()).remove(id);
    key_states().lock().unwrap_or_else(|e| e.into_inner()).insert(id.to_string(), KeyState::Absent);
    crate::settings::remove(&sealed_key(id));
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The list in the settings file

fn field_key(id: &str, field: &str) -> String {
    format!("app.ai.connection.{id}.{field}")
}

/// A value that fits the settings file's one line (no line break; the file is read line by line).
fn one_line(value: &str) -> String {
    value.replace(['\r', '\n'], " ")
}

fn parse_ids(value: Option<&str>) -> Vec<String> {
    value.map(|v| v.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect()).unwrap_or_default()
}

fn ids() -> Vec<String> {
    parse_ids(crate::settings::get(LIST_KEY).as_deref())
}

fn read(id: &str) -> Option<Connection> {
    let get = |field: &str| crate::settings::get(&field_key(id, field));
    let env = get("env").and_then(|n| EnvVar::from_name(&n));
    let service = match env {
        Some(var) => var.service(),
        None => Service::from_id(&get("service")?)?,
    };
    let base_url = {
        #[cfg(feature = "scenarios")]
        let overridden = service.fixed_url().and_then(|_| scenario_fixed_url_override().lock().unwrap_or_else(|e| e.into_inner()).clone());
        #[cfg(not(feature = "scenarios"))]
        let overridden: Option<String> = None;
        overridden.or_else(|| service.fixed_url().map(str::to_string)).or_else(|| get("base-url")).unwrap_or_default()
    };
    Some(Connection { id: id.to_string(), name: get("name").unwrap_or_default(), service, base_url, env, status: Status::from_id(&get("status").unwrap_or_default()), region: get("region").unwrap_or_default(), api_format: ApiFormat::from_id(&get("api-format").unwrap_or_default()), reasoning: get("reasoning").unwrap_or_default() })
}

/// The connections the user made, in the order of the list.
pub fn list() -> Vec<Connection> {
    ids().iter().filter_map(|id| read(id)).collect()
}

/// The connection `id`.
pub fn find(id: &str) -> Option<Connection> {
    ids().iter().any(|i| i == id).then(|| read(id)).flatten()
}

/// A new id, put in the list at once: the free number is chosen from the list read again under the settings lock, so two windows (or processes) asking at the same time get different ids. An id that is
/// asked for and never saved stays in the list as a name without settings (`list` and `find` do not show it, and it is not used again).
pub fn new_id() -> String {
    let chosen = std::sync::Arc::new(std::sync::OnceLock::<String>::new());
    let choice = chosen.clone();
    crate::settings::update(LIST_KEY, move |old| {
        let mut all = parse_ids(old.as_deref());
        // (Chosen once: a list that could not be written is asked for again later, when the id is in use.)
        let id = choice.get_or_init(|| (1..).map(|n| format!("c{n}")).find(|id| !all.contains(id)).unwrap_or_default());
        if !all.contains(id) {
            all.push(id.clone());
        }
        Some(all.join(","))
    });
    chosen.get().cloned().unwrap_or_default()
}

/// Keep a connection (added at the end of the list when it is new). The key is not here (see [`save_key`]).
pub fn save(connection: &Connection) {
    let id = &connection.id;
    let set = |field: &str, value: &str| crate::settings::set(&field_key(id, field), &one_line(value));
    set("name", &connection.name);
    set("service", connection.service.id());
    if connection.service == Service::Bedrock {
        set("region", &connection.region);
    } else {
        crate::settings::remove(&field_key(id, "region"));
    }
    set("api-format", connection.api_format.id());
    set("reasoning", &connection.reasoning);
    if matches!(connection.service, Service::Compat | Service::Bedrock) {
        set("base-url", &connection.base_url);
    } else {
        crate::settings::remove(&field_key(id, "base-url"));
    }
    match connection.env {
        Some(var) => set("env", var.name()),
        None => crate::settings::remove(&field_key(id, "env")),
    }
    set("status", connection.status.id());
    // The list is read again and changed under the settings lock, so two windows (or processes) adding at once keep both.
    let new = id.clone();
    crate::settings::update(LIST_KEY, move |old| {
        let mut all = parse_ids(old.as_deref());
        if all.contains(&new) {
            return old;
        }
        all.push(new.clone());
        Some(all.join(","))
    });
}

/// Record what the last test connection said.
pub fn set_status(id: &str, status: Status) {
    if find(id).is_some() {
        crate::settings::set(&field_key(id, "status"), status.id());
    }
}

/// Take a connection and its key away. The selected connection moves to the first one left (or none).
pub fn delete(id: &str) {
    delete_key(id);
    for field in ["name", "service", "base-url", "model", "last-model", "env", "status", "region", "api-format", "reasoning", "learned-format", "unusable-models", "quota-zero-models"] {
        crate::settings::remove(&field_key(id, field));
    }
    let gone = id.to_string();
    crate::settings::update(LIST_KEY, move |old| {
        let left: Vec<String> = parse_ids(old.as_deref()).into_iter().filter(|i| *i != gone).collect();
        if left.is_empty() { None } else { Some(left.join(",")) }
    });
    if crate::settings::get(SELECTED_KEY).as_deref() == Some(id) {
        match ids().first() {
            Some(first) => crate::settings::set(SELECTED_KEY, first),
            None => crate::settings::remove(SELECTED_KEY),
        }
    }
}

/// The connection the panel uses: the one chosen (for the whole app), else the first.
pub fn selected() -> Option<Connection> {
    crate::settings::get(SELECTED_KEY).and_then(|id| find(&id)).or_else(|| list().into_iter().next())
}

/// Choose the connection the panel uses.
pub fn select(id: &str) {
    if find(id).is_some() {
        crate::settings::set(SELECTED_KEY, id);
    }
}

/// A name for a new connection of `service`: the service's name, or with a number when a connection has it ("OpenAI 2").
/// `except` is the connection being edited (its own name is not a clash).
pub fn unique_name(wanted: &str, except: Option<&str>) -> String {
    let taken: Vec<String> = list().into_iter().filter(|c| Some(c.id.as_str()) != except).map(|c| c.name).collect();
    if !taken.iter().any(|n| n == wanted) {
        return wanted.to_string();
    }
    (2..).map(|n| format!("{wanted} {n}")).find(|candidate| !taken.contains(candidate)).unwrap_or_else(|| wanted.to_string())
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Settings of the page

/// How the AI's changes to the document are applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApplyMode {
    /// The changes are shown and the user presses 適用.
    Ask,
    /// The changes are applied at once, and the panel says what was done in words (one Undo takes them back): the default (K0138).
    Auto,
}

/// The one place that decides the default: applied at once unless the person chose to be asked first (K0138).
pub fn apply_mode() -> ApplyMode {
    match crate::settings::get(APPLY_MODE_KEY).as_deref() {
        Some("ask") => ApplyMode::Ask,
        _ => ApplyMode::Auto,
    }
}

pub fn set_apply_mode(mode: ApplyMode) {
    crate::settings::set(APPLY_MODE_KEY, if mode == ApplyMode::Auto { "auto" } else { "ask" });
}

/// The key that sends the panel's message; the other one makes a new line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendKey {
    /// Enter sends, Shift+Enter is a new line: the default (K0138).
    Enter,
    /// Shift+Enter sends, Enter is a new line.
    ShiftEnter,
}

/// The one place that reads the send key and decides the default.
pub fn send_key() -> SendKey {
    match crate::settings::get(SEND_KEY_KEY).as_deref() {
        Some("shift-enter") => SendKey::ShiftEnter,
        _ => SendKey::Enter,
    }
}

pub fn set_send_key(key: SendKey) {
    crate::settings::set(SEND_KEY_KEY, if key == SendKey::Enter { "enter" } else { "shift-enter" });
}

/// Whether the Enter that was pressed (`shift`: with Shift) sends. The one place the panel's input decides; a soft keyboard (no Shift) never sends by Enter: the button does.
pub fn enter_sends(shift: bool) -> bool {
    if crate::mobile_os::is_mobile_os() {
        return false;
    }
    match send_key() {
        SendKey::Enter => !shift,
        SendKey::ShiftEnter => shift,
    }
}

/// Whether what is sent is logged (when, where to, how many characters, which range; never the text). Off by default.
pub fn send_log_enabled() -> bool {
    crate::settings::get(SEND_LOG_KEY).as_deref() == Some("1")
}

/// Whether the send asks the AI service for its built-in web search and page reading. On by default.
pub fn web_search_enabled() -> bool {
    crate::settings::get(WEB_SEARCH_KEY).as_deref() != Some("0")
}

pub fn set_web_search_enabled(on: bool) {
    crate::settings::set(WEB_SEARCH_KEY, if on { "1" } else { "0" });
}

pub fn set_send_log_enabled(on: bool) {
    crate::settings::set(SEND_LOG_KEY, if on { "1" } else { "0" });
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The fork's old settings

/// The plain-text key the fork kept in the settings file (`ai.api_key`) is sealed (as the first connection's, when the user had
/// an address there too), and the plain text is removed from the file. Done at the first start that finds it; a second start finds
/// nothing. Where it cannot be sealed, the key is kept for this run only (never left in the file).
pub fn migrate_legacy_key() {
    let Some(key) = crate::settings::get(LEGACY_KEY) else { return };
    let base_url = crate::settings::get(LEGACY_BASE_URL_KEY);
    let model = crate::settings::get(LEGACY_MODEL_KEY).unwrap_or_default();
    crate::settings::remove(LEGACY_KEY);
    crate::settings::remove(LEGACY_BASE_URL_KEY);
    crate::settings::remove(LEGACY_MODEL_KEY);
    if key.trim().is_empty() {
        return;
    }
    let id = new_id();
    let (service, url) = match base_url.as_deref().map(str::trim) {
        Some(url) if !url.is_empty() && !url.trim_end_matches('/').eq_ignore_ascii_case("https://api.openai.com/v1") => (Service::Compat, url.trim_end_matches('/').to_string()),
        _ => (Service::OpenAi, Service::OpenAi.fixed_url().unwrap_or_default().to_string()),
    };
    if service == Service::Compat && check_base_url(&url).is_err() {
        // An address that would be refused now: the key is not carried to a connection that could not be used.
        return;
    }
    let name = unique_name(service.default_name(), None);
    save(&Connection { id: id.clone(), name, service, base_url: url, env: None, status: Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
    set_last_model(&id, &model);
    save_key(&id, key.trim());
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The tests share the settings file and the vault: one at a time, each with a settings folder of its own.
    pub(crate) struct Isolated {
        _guard: crate::test_env::Folder,
    }

    /// K0146 Z9: a folder a test may empty is under this repository's `target/` or the system's temporary folder, and nowhere else (checked before the first file is removed).
    pub(crate) fn inside_test_area(dir: &std::path::Path) -> bool {
        use std::path::Component;
        let target = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target"));
        let temp = std::env::temp_dir(); // temp-ok: a prefix to compare with
        [target, temp].iter().any(|root| dir.strip_prefix(root).is_ok_and(|rest| !rest.as_os_str().is_empty() && !rest.components().any(|c| matches!(c, Component::ParentDir))))
    }

    pub(crate) fn isolated(_name: &str) -> Isolated {
        // The one lock of the tests that set or read the settings folder (`crate::test_env`); what these tests keep is theirs alone
        // (`app.ai.*`, `ai.*`) and is cleared here.
        let guard = crate::test_env::settings_folder();
        let dir = crate::test_env::folder();
        assert!(inside_test_area(&dir), "{} is not a test folder: nothing is removed there", dir.display());
        reset_keys_for_tests();
        // No seal file from another test (a folder in its place is how a test makes the seal impossible).
        let seal = dir.join("ai-key-seal.bin");
        let _ = std::fs::remove_file(&seal);
        let _ = std::fs::remove_dir_all(&seal);
        for id in ids() {
            delete(&id);
        }
        for key in [LIST_KEY, SELECTED_KEY, APPLY_MODE_KEY, SEND_LOG_KEY, LEGACY_KEY, LEGACY_BASE_URL_KEY, LEGACY_MODEL_KEY] {
            crate::settings::remove(key);
        }
        Isolated { _guard: guard }
    }

    /// C4: the addresses that may be used and the ones refused, as a table.
    #[test]
    fn ai229_url_validation_table() {
        for ok in [
            "https://example.com/v1",
            "http://localhost:11434/v1",
            "http://127.0.0.1:1234",
            "http://[::1]:8080",
            "https://192.168.0.5",
            "  https://api.openai.com/v1/  ",
            "HTTP://LOCALHOST:8080/v1",
        ] {
            assert!(check_base_url(ok).is_ok(), "{ok:?} is allowed");
        }
        let refused: [(&str, UrlError); 14] = [
            ("http://example.com", UrlError::PlainHttp),
            ("http://192.168.0.5", UrlError::PlainHttp),
            ("ftp://example.com", UrlError::Scheme),
            ("file:///etc/passwd", UrlError::Scheme),
            ("https://user:pass@host/", UrlError::Credentials),
            ("", UrlError::Empty),
            ("   ", UrlError::Empty),
            ("https://", UrlError::NoHost),
            ("http://localhost.evil.com", UrlError::PlainHttp),
            ("http://127.0.0.1.evil.com", UrlError::PlainHttp),
            ("http://localhost@evil.com", UrlError::Credentials),
            ("https://[::1", UrlError::Malformed),
            ("https://host:99999", UrlError::Malformed),
            ("https://ho st/", UrlError::Malformed),
        ];
        for (typed, error) in refused {
            assert_eq!(check_base_url(typed).err(), Some(error), "{typed:?} is refused");
        }
        assert_eq!(check_base_url("https://api.openai.com/v1/").unwrap().url, "https://api.openai.com/v1");
        assert_eq!(check_base_url("http://localhost:11434/v1").unwrap().host_port, "localhost:11434");
    }

    /// D11: a private address over https is allowed and flagged (the page says so in one line); a public one is not flagged.
    #[test]
    fn ai229_private_address_https_warns_but_allowed() {
        for (typed, private) in [("https://192.168.0.5", true), ("https://10.1.2.3/v1", true), ("https://172.16.0.1", true), ("https://172.32.0.1", false), ("https://example.com", false), ("http://127.0.0.1:1", false)] {
            assert_eq!(check_base_url(typed).unwrap().private_network, private, "{typed}");
        }
    }

    /// P5: the defaults.
    #[test]
    fn ai229_defaults() {
        let _env = isolated("defaults");
        assert!(list().is_empty());
        assert!(selected().is_none());
        assert!(!send_log_enabled(), "the send log is off by default");
        assert_eq!(apply_mode(), ApplyMode::Auto, "the changes are applied at once by default (K0138)");
    }

    #[test]
    fn a_connection_is_kept_listed_edited_and_deleted_with_its_key() {
        let _env = isolated("keeps");
        let id = new_id();
        save(&Connection { id: id.clone(), name: "OpenAI".into(), service: Service::OpenAi, base_url: Service::OpenAi.fixed_url().unwrap().into(), env: None, status: Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
        assert_eq!(save_key(&id, "sk-test-123"), KeyPlace::Saved);
        let second = new_id();
        assert_ne!(second, id);
        save(&Connection { id: second.clone(), name: "ローカル".into(), service: Service::Compat, base_url: "http://localhost:11434/v1".into(), env: None, status: Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
        let all = list();
        assert_eq!(all.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["OpenAI", "ローカル"]);
        assert_eq!(all[1].host(), "localhost:11434");
        // C16: the one chosen is for the whole app; deleting it moves to the first left.
        select(&second);
        assert_eq!(selected().map(|c| c.id), Some(second.clone()));
        delete(&second);
        assert_eq!(selected().map(|c| c.id), Some(id.clone()));
        // C12: deleting takes the key out (the sealed text is gone from the settings).
        assert_eq!(key_place(&id), KeyPlace::Saved);
        delete(&id);
        assert_eq!(key_place(&id), KeyPlace::None);
        assert!(list().is_empty() && selected().is_none());
        assert_eq!(new_id(), "c1");
    }

    /// Two windows asking for a new id at the same time get different ones (the id is chosen and listed under one settings lock).
    #[test]
    fn two_new_ids_at_once_are_different() {
        let _env = isolated("two-ids");
        let threads: Vec<_> = (0..2).map(|_| std::thread::spawn(|| (0..15).map(|_| new_id()).collect::<Vec<_>>())).collect();
        let mut all: Vec<String> = threads.into_iter().flat_map(|t| t.join().unwrap()).collect();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), 30, "no id was given twice");
        assert!(list().is_empty(), "an id that is asked for and not saved is not a connection");
    }

    /// K0137: a connection that another ibisOffice process saved (it writes the settings file, as `save` and `select` do) is this process's too, within the settings' recheck time: the AI panel of a window
    /// that was open before shows the chat and not the guide to the settings. Nothing of the connections is kept in the process (`list`, `selected` read the settings each time; the key comes from the vault).
    #[test]
    fn a_connection_another_process_saved_is_found_here() {
        let _env = isolated("other-process");
        assert!(selected().is_none());
        let file = std::path::PathBuf::from(std::env::var_os("IBIS_SETTINGS_DIR").unwrap()).join("settings.txt");
        let before = std::fs::read_to_string(&file).unwrap_or_default();
        let outside = format!(
            "{before}
{LIST_KEY}=c7
{SELECTED_KEY}=c7
app.ai.connection.c7.name=Gemini
app.ai.connection.c7.service=gemini
app.ai.connection.c7.model=gemini-flash-latest
"
        );
        std::fs::write(&file, outside).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let found = selected().expect("the connection the other process saved and chose");
        assert_eq!((found.id.as_str(), found.name.as_str(), found.service), ("c7", "Gemini", Service::Gemini));
        assert_eq!(list().len(), 1);
        // And deleted there: gone here.
        std::fs::write(&file, before).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(selected().is_none() && list().is_empty());
    }

    /// K0138 T08, T14, T16, T17, T18: a connection has no model of its own; the one chosen is kept for each connection and forgotten with it; a model a setting of an older version kept
    /// is moved to it once (the old key goes), whatever the connection, and an empty one moves nothing.
    #[test]
    fn the_model_is_the_last_chosen_one_kept_for_the_connection() {
        let _env = isolated("last-model");
        let (a, b) = (new_id(), "c9".to_string());
        save(&Connection { id: a.clone(), name: "A".into(), service: Service::OpenAi, base_url: String::new(), env: None, status: Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
        save(&Connection { id: b.clone(), name: "B".into(), service: Service::Claude, base_url: String::new(), env: None, status: Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
        assert_eq!(last_model(&a), "");
        set_last_model(&a, "gpt-x");
        set_last_model(&b, "claude-y");
        assert_eq!((last_model(&a).as_str(), last_model(&b).as_str()), ("gpt-x", "claude-y"), "kept for each connection");
        assert!(crate::settings::get(&field_key(&a, "model")).is_none(), "nothing is saved as the connection's model");
        // An older version's connection with its model in the settings: moved once, the old key gone; the second read changes nothing.
        crate::settings::set(&field_key(&b, "model"), "old-claude");
        crate::settings::remove(&field_key(&b, "last-model"));
        assert_eq!(last_model(&b), "old-claude");
        assert!(crate::settings::get(&field_key(&b, "model")).is_none());
        assert_eq!(last_model(&b), "old-claude");
        // One that was chosen already is not overwritten by the old one; an empty old one moves nothing.
        crate::settings::set(&field_key(&a, "model"), "stale");
        assert_eq!(last_model(&a), "gpt-x");
        crate::settings::set(&field_key(&a, "model"), "  ");
        crate::settings::remove(&field_key(&a, "last-model"));
        assert_eq!(last_model(&a), "");
        // Deleting forgets it.
        set_last_model(&b, "claude-y");
        delete(&b);
        assert!(crate::settings::get(&field_key(&b, "last-model")).is_none());
    }

    /// C2: a second connection to the same service is named with a number.
    #[test]
    fn ai229_dialog_name_dedup() {
        let _env = isolated("dedup");
        assert_eq!(unique_name("OpenAI", None), "OpenAI");
        save(&Connection { id: "c1".into(), name: "OpenAI".into(), service: Service::OpenAi, base_url: String::new(), env: None, status: Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
        assert_eq!(unique_name("OpenAI", None), "OpenAI 2");
        assert_eq!(unique_name("OpenAI", Some("c1")), "OpenAI", "the connection being edited does not clash with itself");
    }

    /// C11: the list survives a restart (it is read from the settings file each time), and a variable that is not set does not hide it.
    #[test]
    fn ai229_connection_persists_across_restart() {
        let _env = isolated("persist");
        save(&Connection { id: "c1".into(), name: "env".into(), service: Service::Claude, base_url: String::new(), env: Some(EnvVar::AnthropicApiKey), status: Status::Connected, region: String::new(), api_format: Default::default(), reasoning: String::new() });
        let read_again = list();
        assert_eq!(read_again.len(), 1);
        assert_eq!(read_again[0].env, Some(EnvVar::AnthropicApiKey));
        assert_eq!(read_again[0].service, Service::Claude);
        assert_eq!(read_again[0].status, Status::Connected);
        assert_eq!(read_again[0].base_url, "https://api.anthropic.com");
    }

    /// K1: the key is sealed in the settings file, and as it is nowhere in the settings folder (searched in every file).
    #[test]
    fn ai229_key_not_in_settings_files() {
        let _env = isolated("key-files");
        let marker = "sk-test-MARKER-8f3a1c";
        save(&Connection { id: "c1".into(), name: "OpenAI".into(), service: Service::OpenAi, base_url: String::new(), env: None, status: Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
        assert_eq!(save_key("c1", marker), KeyPlace::Saved);
        assert_eq!(load_key("c1").as_deref(), Some(marker));
        let dir = std::path::PathBuf::from(std::env::var_os("IBIS_SETTINGS_DIR").unwrap());
        let mut checked = 0;
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let bytes = std::fs::read(entry.path()).unwrap_or_default();
            assert!(!String::from_utf8_lossy(&bytes).contains(marker), "{:?} holds the key", entry.path());
            checked += 1;
        }
        assert!(checked > 1, "the settings file and the seal file were looked at");
        assert!(crate::settings::get("ai.key-sealed.c1").is_some_and(|text| !text.is_empty() && !text.contains(marker)), "what the settings file has of it is the sealed text");
        let debug = format!("{:?}", list());
        assert!(!debug.contains(marker), "no connection type carries the key");
    }

    /// K2: the fork's plain-text key is sealed once and is gone from the file.
    #[test]
    fn ai229_legacy_api_key_migrated_once() {
        let _env = isolated("legacy");
        crate::settings::set(LEGACY_KEY, "sk-legacy-xyz");
        crate::settings::set(LEGACY_MODEL_KEY, "gpt-4o");
        migrate_legacy_key();
        assert_eq!(crate::settings::get(LEGACY_KEY), None, "no plain key is left in the file");
        let all = list();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].service, Service::OpenAi);
        assert_eq!(last_model(&all[0].id), "gpt-4o");
        assert_eq!(load_key(&all[0].id).as_deref(), Some("sk-legacy-xyz"));
        migrate_legacy_key();
        assert_eq!(list().len(), 1, "the second start does nothing");
    }

    /// K2/K3: with no seal that can be made the plain key is still removed from the file, and kept for this run only.
    #[test]
    fn ai229_seal_unavailable_session_only() {
        let _env = isolated("no-vault");
        // A folder where the seal file would be: the seal cannot be made.
        std::fs::create_dir_all(std::path::PathBuf::from(std::env::var_os("IBIS_SETTINGS_DIR").unwrap()).join("ai-key-seal.bin")).unwrap();
        crate::settings::set(LEGACY_KEY, "sk-legacy-abc");
        migrate_legacy_key();
        let all = list();
        assert_eq!(all.len(), 1);
        assert_eq!(key_place(&all[0].id), KeyPlace::Session);
        assert_eq!(load_key(&all[0].id).as_deref(), Some("sk-legacy-abc"));
        let dir = std::path::PathBuf::from(std::env::var_os("IBIS_SETTINGS_DIR").unwrap());
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let text = String::from_utf8_lossy(&std::fs::read(entry.path()).unwrap_or_default()).into_owned();
            assert!(!text.contains("sk-legacy-abc"), "the key is not written to {:?}", entry.path());
        }
        // After the restart (the session is gone) the connection is there and the key is not.
        session_keys().lock().unwrap().clear();
        assert_eq!(key_place(&all[0].id), KeyPlace::None);
        assert_eq!(list().len(), 1);
    }

    /// A key is not carried to an address that would be refused now.
    #[test]
    fn a_legacy_key_with_a_refused_address_is_dropped_not_moved() {
        let _env = isolated("legacy-bad");
        crate::settings::set(LEGACY_KEY, "sk-legacy-1");
        crate::settings::set(LEGACY_BASE_URL_KEY, "http://example.com/v1");
        migrate_legacy_key();
        assert!(list().is_empty());
        assert_eq!(crate::settings::get(LEGACY_KEY), None);
    }

    /// K8 (the part of this page): choosing a variable only asks whether it is set.
    #[test]
    fn env_is_only_asked_whether_it_is_set() {
        let var = EnvVar::GeminiApiKey;
        assert_eq!(env_is_set(var), std::env::var_os(var.name()).is_some_and(|v| !v.is_empty()));
        assert_eq!(EnvVar::from_name("ANTHROPIC_API_KEY"), Some(EnvVar::AnthropicApiKey));
        assert_eq!(EnvVar::from_name("OPENAI_API_KEY").map(EnvVar::service), Some(Service::OpenAi));
        assert_eq!(EnvVar::from_name("IBIS_AI_API_KEY"), None, "the fork's own variable is not read");
    }

    /// K7: no `keyring` crate in the build (the AI keys are sealed by `key_seal`, not kept in an operating system's vault: 2026-12-01).
    #[test]
    fn ai229_no_keyring_crate() {
        let lock = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.lock")).expect("Cargo.lock");
        assert!(!lock.contains("name = \"keyring\""), "the keyring crate is not used");
    }

    /// K8, K9, K11: a variable is read only when a connection that names it is used; Claude's key and model come from `ANTHROPIC_API_KEY` and `ANTHROPIC_MODEL`
    /// and reach the service (the fake on this computer); a variable that was removed is a "no variable" and nothing is sent; a connection that keeps its key
    /// never uses `OPENAI_API_KEY` or the fork's `IBIS_AI_API_KEY`; nothing that was read is kept in the settings.
    #[test]
    fn ai229_env_claude_key_and_model_used() {
        use crate::ai::chat::{self, ChatMsg, Item};
        use crate::ai::client::fake::{FakeAi, Recorded};
        use std::sync::Arc;
        let _env = isolated("env-claude");
        // SAFETY: the tests that touch these variables hold the lock of `isolated`.
        unsafe {
            std::env::set_var("ANTHROPIC_API_KEY", "sk-ant-ENVKEY-1");
            std::env::set_var("ANTHROPIC_MODEL", "claude-env-model");
            std::env::set_var("OPENAI_API_KEY", "sk-env-OPENAI-2");
            std::env::set_var("IBIS_AI_API_KEY", "sk-env-IBIS-3");
        }
        let claude = Connection { id: "c1".into(), name: "env claude".into(), service: Service::Claude, base_url: Service::Claude.fixed_url().unwrap().into(), env: Some(EnvVar::AnthropicApiKey), status: Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() };
        let kept = Connection { id: "c2".into(), name: "OpenAI".into(), service: Service::OpenAi, base_url: Service::OpenAi.fixed_url().unwrap().into(), env: None, status: Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() };
        save(&claude);
        save(&kept);
        save_key("c2", "sk-test-vault-KEPT");
        set_last_model("c2", "gpt");
        // K8: listing, choosing, asking whether a variable is set: none of it reads a value.
        let before = env_value_reads();
        let _ = (list(), selected(), find("c1"), env_is_set(EnvVar::AnthropicApiKey), claude.host());
        assert_eq!(env_value_reads(), before, "no value was read");
        // K11: the connection that keeps its key uses it, not the variables.
        let credentials = credentials_of(&kept).unwrap();
        assert_eq!((credentials.key.as_str(), credentials.model.as_str()), ("sk-test-vault-KEPT", "gpt"));
        assert_eq!(env_value_reads(), before, "and read none");
        // K9: the variable's key and model reach the service.
        let fake = FakeAi::start(Arc::new(|_: &Recorded| (200, "data: {\"type\":\"message_stop\"}\n\n".to_string(), vec![])));
        let credentials = credentials_of(&claude).unwrap();
        assert_eq!((credentials.key.as_str(), credentials.model.as_str()), ("sk-ant-ENVKEY-1", "claude-env-model"));
        assert_eq!(env_value_reads(), before + 2, "read when it was used: the key and the model");
        let target = chat::Target { service: Service::Claude, base_url: fake.url(), model: credentials.model, key: credentials.key, tools: Vec::new(), guide: String::new(), web_search: false, region: String::new(), openai: Default::default(), host: None };
        let stream = chat::start(&target, &[ChatMsg::user("hi")]).unwrap();
        while let Ok(item) = stream.rx.recv_timeout(std::time::Duration::from_secs(20)) {
            if matches!(item, Item::Done(_) | Item::Error(_)) {
                break;
            }
        }
        let request = &fake.all()[0];
        assert!(request.headers.iter().any(|(k, v)| k.eq_ignore_ascii_case("x-api-key") && v == "sk-ant-ENVKEY-1"));
        assert!(request.body.contains("claude-env-model"));
        // The value is nowhere in the settings.
        let dir = std::path::PathBuf::from(std::env::var_os("IBIS_SETTINGS_DIR").unwrap());
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let text = String::from_utf8_lossy(&std::fs::read(entry.path()).unwrap_or_default()).into_owned();
            assert!(!text.contains("sk-ant-ENVKEY-1") && !text.contains("claude-env-model"), "{:?}", entry.path());
        }
        // A variable that is gone: "no variable", and nothing is sent.
        unsafe { std::env::remove_var("ANTHROPIC_API_KEY") };
        assert_eq!(credentials_of(&claude).err().as_deref(), Some("ANTHROPIC_API_KEY"));
        assert_eq!(fake.count(), 1);
        unsafe {
            std::env::remove_var("ANTHROPIC_MODEL");
            std::env::remove_var("OPENAI_API_KEY");
            std::env::remove_var("IBIS_AI_API_KEY");
        }
    }

    /// A model the service refused for the chat (Gemini's Interactions API only) is remembered for the connection and left out of the choices and of the model in use.
    #[test]
    fn a_model_the_service_refused_is_remembered_and_not_offered() {
        let _env = isolated("unusable-model");
        let c = Connection { id: "g1".into(), name: "Gemini".into(), service: Service::Gemini, base_url: Service::Gemini.fixed_url().unwrap().into(), env: None, status: Status::Untested, region: String::new(), api_format: ApiFormat::Auto, reasoning: String::new() };
        save(&c);
        crate::ai::models::set_for_tests("g1", crate::ai::models::Models::Ready(vec!["agent-x".into(), "gemini-ok".into()]));
        set_last_model("g1", "agent-x");
        assert_eq!(crate::ai::models::model_in_use(&c, ""), "agent-x");
        remember_unusable("g1", "agent-x");
        assert_eq!(unusable_models("g1"), ["agent-x"]);
        assert_eq!(crate::ai::models::choices(&c), ["gemini-ok"]);
        assert_eq!(crate::ai::models::model_in_use(&c, ""), "gemini-ok");
    }

    /// The API format and the reasoning effort are kept with the connection; what the service taught (Responses) is remembered for a connection left to itself and goes with it when deleted.
    #[test]
    fn ai229_api_format_and_reasoning_are_kept() {
        let _env = isolated("api-format");
        let mut c = Connection { id: "c1".into(), name: "OpenAI".into(), service: Service::OpenAi, base_url: Service::OpenAi.fixed_url().unwrap().into(), env: None, status: Status::Untested, region: String::new(), api_format: ApiFormat::Auto, reasoning: "high".into() };
        save(&c);
        let read = find("c1").unwrap();
        assert_eq!((read.api_format, read.reasoning.as_str()), (ApiFormat::Auto, "high"));
        assert!(!uses_responses(&read), "left to itself: Chat Completions until told");
        remember_responses("c1");
        assert!(uses_responses(&find("c1").unwrap()), "remembered");
        c.api_format = ApiFormat::Chat;
        save(&c);
        assert!(!uses_responses(&find("c1").unwrap()), "chosen Chat: what was learned is not used");
        c.api_format = ApiFormat::Responses;
        save(&c);
        assert!(uses_responses(&find("c1").unwrap()));
        delete("c1");
        assert!(crate::settings::get("app.ai.connection.c1.learned-format").is_none());
    }

    /// The seal: a saved key is read back (after the process forgot what it knew), is not in any file as it is, two connections have another text each, and the settings file has no plain key.
    #[test]
    fn a_sealed_key_is_read_back_and_never_plain() {
        let _env = isolated("seal-round");
        let marker = "sk-test-SEALED-91bd";
        for id in ["c1", "c2"] {
            save(&Connection { id: id.into(), name: id.into(), service: Service::OpenAi, base_url: String::new(), env: None, status: Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
            assert_eq!(save_key(id, marker), KeyPlace::Saved);
        }
        let (a, b) = (crate::settings::get("ai.key-sealed.c1").unwrap(), crate::settings::get("ai.key-sealed.c2").unwrap());
        assert_ne!(a, b, "the same key is another text for each connection (own nonce)");
        forget_key_places();
        assert_eq!(load_key("c1").as_deref(), Some(marker));
        assert_eq!(unseals(), 1, "opened once");
        assert_eq!(load_key("c1").as_deref(), Some(marker));
        assert_eq!(unseals(), 1, "and kept in memory");
        let dir = std::path::PathBuf::from(std::env::var_os("IBIS_SETTINGS_DIR").unwrap());
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let bytes = std::fs::read(entry.path()).unwrap_or_default();
            assert!(!bytes.windows(marker.len()).any(|w| w == marker.as_bytes()), "{:?} holds the key as it is", entry.path());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(dir.join("ai-key-seal.bin")).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "the seal file is the owner's alone");
        }
    }

    /// Without the seal file (deleted, or the settings moved alone) or with it changed, the key cannot be opened and that is said (`Lost`), not an empty key.
    #[test]
    fn a_lost_seal_is_said_not_an_empty_key() {
        let _env = isolated("seal-lost");
        save(&Connection { id: "c1".into(), name: "OpenAI".into(), service: Service::OpenAi, base_url: String::new(), env: None, status: Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
        save_key("c1", "sk-test-LOST");
        let seal = std::path::PathBuf::from(std::env::var_os("IBIS_SETTINGS_DIR").unwrap()).join("ai-key-seal.bin");
        std::fs::remove_file(&seal).unwrap();
        forget_key_places();
        assert_eq!(key_place("c1"), KeyPlace::Lost);
        assert_eq!(load_key("c1"), None);
        // Typed again: a new seal is made and the key is there.
        save_key("c1", "sk-test-AGAIN");
        forget_key_places();
        assert_eq!(key_place_again("c1"), KeyPlace::Saved);
        assert_eq!(load_key("c1").as_deref(), Some("sk-test-AGAIN"));
        // A changed seal file.
        std::fs::write(&seal, b"short").unwrap();
        forget_key_places();
        assert_eq!(key_place_again("c1"), KeyPlace::Lost);
    }

    /// A key an older version kept in the vault (a connection made then: saved, tested, "connected") is carried once to the sealed place: the editor shows dots, the key is the old one, the old copy is asked to go, and a second start carries nothing.
    #[test]
    fn a_key_in_the_old_vault_is_carried_to_the_sealed_place_once() {
        let _env = isolated("old-vault");
        let id = new_id();
        save(&Connection { id: id.clone(), name: "Old".into(), service: Service::Gemini, base_url: "https://generativelanguage.googleapis.com".into(), env: None, status: Status::Connected, region: String::new(), api_format: Default::default(), reasoning: String::new() });
        forget_key_places();
        assert_eq!(key_place(&id), KeyPlace::None, "before: the editor would say the key is not set");
        let old = std::cell::RefCell::new(std::collections::BTreeMap::from([(format!("ai.api-key.{id}"), "AIza-old-KEY".to_string())]));
        let carried = adopt_keys_from_old_vault(&|a| old.borrow().get(a).cloned(), &|a| {
            old.borrow_mut().remove(a);
        });
        assert_eq!(carried, 1);
        assert!(old.borrow().is_empty(), "the old copy is gone");
        forget_key_places();
        assert_eq!(key_place(&id), KeyPlace::Saved);
        assert_eq!(load_key(&id).as_deref(), Some("AIza-old-KEY"));
        assert!(!std::fs::read_to_string(std::path::PathBuf::from(std::env::var_os("IBIS_SETTINGS_DIR").unwrap()).join("settings.txt")).unwrap().contains("AIza-old-KEY"), "never in the file as it is");
        assert_eq!(adopt_keys_from_old_vault(&|a| old.borrow().get(a).cloned(), &|_| {}), 0, "a second start carries nothing");
        // A connection that has a key of its own already is left alone.
        let other = new_id();
        save(&Connection { id: other.clone(), name: "New".into(), service: Service::Compat, base_url: "http://127.0.0.1:9/v1".into(), env: None, status: Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
        save_key(&other, "sk-test-new");
        assert_eq!(adopt_keys_from_old_vault(&|_| Some("sk-other".to_string()), &|_| {}), 0);
        assert_eq!(load_key(&other).as_deref(), Some("sk-test-new"));
    }
    /// K0146: on no operating system do the AI keys go to an operating system's store (the macOS keychain, the Windows Credential Manager, the Linux Secret Service): nothing of the shell's source names one.
    #[test]
    fn no_operating_system_store_is_used_for_the_ai_keys() {
        fn walk(dir: &std::path::Path, found: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, found);
                } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("ai/connection.rs") && !path.ends_with("tests/settings_dialog.rs") {
                    let text = std::fs::read_to_string(&path).unwrap_or_default();
                    for word in ["OsStore", "ibis_secret_store", "SecItemCopyMatching", "SecKeychain", "CredReadW", "CredWriteW", "secret-service", "keyring::"] {
                        if text.contains(word) {
                            found.push(format!("{} names {word}", path.display()));
                        }
                    }
                }
            }
        }
        let mut found = Vec::new();
        walk(&std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/src")), &mut found);
        assert!(found.is_empty(), "{found:?}");
        let manifest = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")).unwrap();
        assert!(!manifest.contains("ibis-secret-store") && !manifest.contains("keyring"), "the shell does not depend on a store of the operating system");
    }

    /// K0146: a key saved by one process is read by another (the settings file and the seal file are all there is), and without the seal file the other says it is lost. The other process is this test program run again for the one ignored test below.
    #[test]
    fn a_key_saved_by_one_process_is_read_by_another() {
        let _env = isolated("two-processes");
        save(&Connection { id: "c1".into(), name: "OpenAI".into(), service: Service::OpenAi, base_url: String::new(), env: None, status: Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
        assert_eq!(save_key("c1", "sk-test-OTHER-PROCESS"), KeyPlace::Saved);
        let run = |expect: &str| {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "ai::connection::tests::the_other_process_reads_the_key", "--include-ignored", "--test-threads=1"])
                .env("IBIS_KEY_CHILD", expect)
                .output()
                .unwrap();
            assert!(output.status.success(), "{expect}: {}", String::from_utf8_lossy(&output.stdout));
        };
        run("reads");
        std::fs::remove_file(std::path::PathBuf::from(std::env::var_os("IBIS_SETTINGS_DIR").unwrap()).join("ai-key-seal.bin")).unwrap();
        run("lost");
    }

    /// The other process of the test above (it does nothing unless that test started it).
    #[test]
    #[ignore]
    fn the_other_process_reads_the_key() {
        let Ok(expect) = std::env::var("IBIS_KEY_CHILD") else { return };
        // The settings folder is the parent's (the variable is inherited); nothing is reset here.
        match expect.as_str() {
            "reads" => {
                assert_eq!(load_key("c1").as_deref(), Some("sk-test-OTHER-PROCESS"));
                assert_eq!(key_place("c1"), KeyPlace::Saved);
            }
            _ => {
                assert_eq!(load_key("c1"), None);
                assert_eq!(key_place("c1"), KeyPlace::Lost, "without the seal file: type the key again");
            }
        }
    }
}

/// K0146: the tests that keep the user's own settings and AI keys out of every test (Z3, Z9) and the entrance's shape (E1, E3).
#[cfg(all(test, not(target_family = "wasm")))]
mod user_data_guard_tests {
    use super::tests::{inside_test_area, isolated};
    use std::path::PathBuf;

    /// Z9: the folder the tests empty is a test folder; the real folder, the home and a path that climbs out are not.
    #[test]
    fn z9_cleanup_only_inside_the_test_folder() {
        let target = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target"));
        assert!(inside_test_area(&target.join("test-settings-262")));
        assert!(inside_test_area(&std::env::temp_dir().join("x"))); // temp-ok: only compared
        assert!(!inside_test_area(&target), "the whole target folder is not a test folder");
        assert!(!inside_test_area(&target.join("../Library/Application Support/ibisOffice")));
        assert!(!inside_test_area(&PathBuf::from("/Users/someone/Library/Application Support/ibisOffice")));
        assert!(!inside_test_area(&PathBuf::from("C:\\Users\\someone\\AppData\\Roaming\\ibisOffice")));
        assert!(!inside_test_area(&PathBuf::new()));
        let _env = isolated("z9");
        assert!(inside_test_area(&PathBuf::from(std::env::var_os("IBIS_SETTINGS_DIR").unwrap())));
    }

    /// Puts the variables back when the test ends or fails.
    struct Restore(Vec<(&'static str, Option<std::ffi::OsString>)>);
    impl Restore {
        fn set(vars: &[(&'static str, Option<&std::ffi::OsStr>)]) -> Self {
            let saved = vars.iter().map(|(k, _)| (*k, std::env::var_os(k))).collect();
            for (k, v) in vars {
                // SAFETY: the caller holds the lock of `isolated`, which the tests that read these take too.
                unsafe {
                    match v {
                        Some(v) => std::env::set_var(k, v),
                        None => std::env::remove_var(k),
                    }
                }
            }
            Self(saved)
        }
    }
    impl Drop for Restore {
        fn drop(&mut self) {
            for (k, v) in &self.0 {
                unsafe {
                    match v {
                        Some(v) => std::env::set_var(k, v),
                        None => std::env::remove_var(k),
                    }
                }
            }
        }
    }

    /// Z3: the seal file lies beside the test's settings (`IBIS_SETTINGS_DIR`); and with the settings variable pointing at "the user's own folder" (a made-up home, never the real one) the seal is not
    /// made: the test stops before any file is touched there.
    #[test]
    fn z3_the_seal_file_is_beside_the_test_settings_only() {
        let _env = isolated("z3");
        let dir = PathBuf::from(std::env::var_os("IBIS_SETTINGS_DIR").unwrap());
        super::super::key_seal::seal("test-z3", "sk-test-z3").expect("sealed in the test folder");
        assert!(dir.join("ai-key-seal.bin").is_file(), "beside the settings");
        let home = std::env::temp_dir().join(format!("ibis-z3-home-{}", std::process::id())); // temp-ok: a made-up home
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        let folder = if cfg!(target_os = "macos") { home.join("Library/Application Support/ibisOffice") } else if cfg!(windows) { home.join("ibisOffice") } else { home.join(".config/ibisOffice") };
        let _vars = Restore::set(&[
            ("HOME", Some(home.as_os_str())),
            ("APPDATA", Some(home.as_os_str())),
            ("XDG_CONFIG_HOME", None),
            ("IBIS_UNDER_TEST", Some("1".as_ref())),
            ("IBIS_SETTINGS_DIR", Some(folder.as_os_str())),
        ]);
        let stopped = std::panic::catch_unwind(|| super::super::key_seal::seal("test-z3", "sk-test-z3"));
        assert!(stopped.is_err(), "the user's own folder is refused under test");
        assert!(!folder.exists(), "nothing was made there");
        drop(_vars);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// E3: with no settings folder decided nothing is sealed and nothing is made (`Unavailable`): `save_key` then keeps the key for this run (`ai229_seal_unavailable_session_only`).
    #[test]
    fn e3_no_settings_folder_keeps_the_key_in_memory() {
        use super::super::key_seal::{SealError, seal_in};
        assert!(matches!(seal_in(None, "test-e3", "sk-test-e3"), Err(SealError::Unavailable(why)) if why.contains("no settings folder")));
    }

    /// E1: the entrance and the seal have no branch for an operating system: `cfg(unix)`, `cfg(windows)` and `target_family = "wasm"` are all they use.
    #[test]
    fn e1_the_key_entrance_has_no_os_branch() {
        for file in ["src/ai/connection.rs", "src/ai/key_seal.rs"] {
            let text = std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(file)).unwrap();
            // This test's own words are not the code.
            let code = text.split("mod user_data_guard_tests").next().unwrap();
            let bad: Vec<_> = code.lines().filter(|l| !l.trim_start().starts_with("//")).filter(|l| l.contains("cfg(target_os") || l.contains("target_os =")).collect();
            assert!(bad.is_empty(), "{file}: {bad:?}");
        }
    }
}
