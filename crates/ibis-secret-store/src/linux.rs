// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The Linux vault (K0127): the freedesktop Secret Service (`org.freedesktop.secrets`: GNOME Keyring, KWallet) over the session bus, spoken with `zbus`.
//!
//! The secret goes over a `plain` session (the bus is the user's own, the same trust as `secret-tool`). An item is found by its attributes (`service` = `ibisOffice`, `account` = the
//! account), in the default collection (`ReadAlias("default")`); `CreateItem` with `replace` makes `set` a replacement. A locked collection is not asked to be unlocked (that is a dialog
//! the caller cannot wait for): the call says `Unavailable("locked")` and the caller keeps the secret in memory. Each call opens its own connection and runs in a thread that is waited for
//! at most [`LIMIT`] seconds, so no call holds the window up: a session bus that does not answer, a service that is being started, are `Unavailable("timeout")`.

use super::{SERVICE, SecretError};
use std::collections::HashMap;
use std::sync::mpsc;
use std::time::Duration;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

/// How many seconds a call is waited for.
pub const LIMIT: u64 = 5;

const BUS_NAME: &str = "org.freedesktop.secrets";
const SERVICE_PATH: &str = "/org/freedesktop/secrets";
const ATTRIBUTES: &str = "org.freedesktop.Secret.Item.Attributes";
const LABEL: &str = "org.freedesktop.Secret.Item.Label";

fn unavailable(what: &str, error: impl std::fmt::Display) -> SecretError {
    // The message names the step and what the bus said, never the secret (it is not in any of them).
    SecretError::Unavailable(format!("Secret Service {what}: {error}"))
}

/// Runs `job` in a thread of its own and waits for it `limit` (a job that does not answer is left to end by itself).
pub fn within<T: Send + 'static>(limit: Duration, job: impl FnOnce() -> Result<T, SecretError> + Send + 'static) -> Result<T, SecretError> {
    let (sender, receiver) = mpsc::channel();
    let spawned = std::thread::Builder::new().name("secret-service".into()).spawn(move || {
        let _ = sender.send(job());
    });
    if spawned.is_err() {
        return Err(SecretError::Unavailable("Secret Service: no thread".into()));
    }
    match receiver.recv_timeout(limit) {
        Ok(result) => result,
        Err(_) => Err(SecretError::Unavailable("Secret Service: timeout".into())),
    }
}

/// A connection to the service with an open session and the default collection unlocked.
struct Opened {
    connection: Connection,
    session: OwnedObjectPath,
    collection: OwnedObjectPath,
}

fn service(connection: &Connection) -> Result<Proxy<'static>, SecretError> {
    Proxy::new(connection, BUS_NAME, SERVICE_PATH, "org.freedesktop.Secret.Service").map_err(|e| unavailable("proxy", e))
}

fn open() -> Result<Opened, SecretError> {
    let connection = Connection::session().map_err(|e| unavailable("session bus", e))?;
    let proxy = service(&connection)?;
    let (_output, session): (OwnedValue, OwnedObjectPath) = proxy.call("OpenSession", &("plain", Value::from(""))).map_err(|e| unavailable("OpenSession", e))?;
    let mut collection: OwnedObjectPath = proxy.call("ReadAlias", &("default",)).map_err(|e| unavailable("ReadAlias", e))?;
    if collection.as_str() == "/" {
        // No alias set: the usual name of the login collection.
        collection = OwnedObjectPath::try_from("/org/freedesktop/secrets/aliases/default").map_err(|e| unavailable("collection", e))?;
    }
    let (unlocked, _prompt): (Vec<OwnedObjectPath>, OwnedObjectPath) = proxy.call("Unlock", &(vec![ObjectPath::from(&collection)],)).map_err(|e| unavailable("Unlock", e))?;
    if unlocked.is_empty() {
        return Err(SecretError::Unavailable("Secret Service: locked".into()));
    }
    Ok(Opened { connection, session, collection })
}

fn attributes(account: &str) -> HashMap<String, String> {
    HashMap::from([("service".to_string(), SERVICE.to_string()), ("account".to_string(), account.to_string())])
}

fn find(opened: &Opened, account: &str) -> Result<Option<OwnedObjectPath>, SecretError> {
    let proxy = service(&opened.connection)?;
    let (unlocked, locked): (Vec<OwnedObjectPath>, Vec<OwnedObjectPath>) = proxy.call("SearchItems", &(attributes(account),)).map_err(|e| unavailable("SearchItems", e))?;
    if let Some(item) = unlocked.into_iter().next() {
        return Ok(Some(item));
    }
    if locked.is_empty() { Ok(None) } else { Err(SecretError::Unavailable("Secret Service: locked".into())) }
}

fn close(opened: &Opened) {
    if let Ok(proxy) = Proxy::new(&opened.connection, BUS_NAME, ObjectPath::from(&opened.session), "org.freedesktop.Secret.Session") {
        let _: Result<(), _> = proxy.call("Close", &());
    }
}

fn set_now(account: &str, secret: &str) -> Result<(), SecretError> {
    let opened = open()?;
    let result = (|| {
        let collection = Proxy::new(&opened.connection, BUS_NAME, ObjectPath::from(&opened.collection), "org.freedesktop.Secret.Collection").map_err(|e| unavailable("proxy", e))?;
        let properties: HashMap<&str, Value> = HashMap::from([(LABEL, Value::from(format!("{SERVICE}: {account}"))), (ATTRIBUTES, Value::from(attributes(account)))]);
        let secret = (ObjectPath::from(&opened.session), Vec::<u8>::new(), secret.as_bytes().to_vec(), "text/plain");
        let (_item, prompt): (OwnedObjectPath, OwnedObjectPath) = collection.call("CreateItem", &(properties, secret, true)).map_err(|e| unavailable("CreateItem", e))?;
        if prompt.as_str() != "/" {
            return Err(SecretError::Unavailable("Secret Service: asked for a prompt".into()));
        }
        Ok(())
    })();
    close(&opened);
    result
}

fn get_now(account: &str) -> Result<Option<String>, SecretError> {
    let opened = open()?;
    let result = (|| {
        let Some(item) = find(&opened, account)? else { return Ok(None) };
        let proxy = Proxy::new(&opened.connection, BUS_NAME, ObjectPath::from(&item), "org.freedesktop.Secret.Item").map_err(|e| unavailable("proxy", e))?;
        let (_session, _parameters, value, _content_type): (OwnedObjectPath, Vec<u8>, Vec<u8>, String) =
            proxy.call("GetSecret", &(ObjectPath::from(&opened.session),)).map_err(|e| unavailable("GetSecret", e))?;
        Ok(Some(String::from_utf8_lossy(&value).into_owned()))
    })();
    close(&opened);
    result
}

fn delete_now(account: &str) -> Result<(), SecretError> {
    let opened = open()?;
    let result = (|| {
        let Some(item) = find(&opened, account)? else { return Ok(()) };
        let proxy = Proxy::new(&opened.connection, BUS_NAME, ObjectPath::from(&item), "org.freedesktop.Secret.Item").map_err(|e| unavailable("proxy", e))?;
        let _prompt: OwnedObjectPath = proxy.call("Delete", &()).map_err(|e| unavailable("Delete", e))?;
        Ok(())
    })();
    close(&opened);
    result
}

/// Set when a call was not answered in time: the vault is left alone for the rest of the run (every later call is `Unavailable` at once), so a bus that hangs holds the window up once and not at
/// each call (the caller asks the vault again and again: for the screen's "saved" mark, at each request).
static HUNG: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn guarded<T: Send + 'static>(job: impl FnOnce() -> Result<T, SecretError> + Send + 'static) -> Result<T, SecretError> {
    use std::sync::atomic::Ordering::SeqCst;
    if HUNG.load(SeqCst) {
        return Err(SecretError::Unavailable("Secret Service: not answering (left alone for this run)".into()));
    }
    let result = within(Duration::from_secs(LIMIT), job);
    if matches!(&result, Err(SecretError::Unavailable(why)) if why.ends_with("timeout")) {
        HUNG.store(true, SeqCst);
    }
    result
}

/// Keeps `secret` under `account`, replacing what was there.
pub fn set(account: &str, secret: &str) -> Result<(), SecretError> {
    let (account, secret) = (account.to_string(), secret.to_string());
    guarded(move || set_now(&account, &secret))
}

/// The secret under `account`, `Ok(None)` when there is none.
pub fn get(account: &str) -> Result<Option<String>, SecretError> {
    let account = account.to_string();
    guarded(move || get_now(&account))
}

/// Forgets the secret under `account` (no error when there was none).
pub fn delete(account: &str) -> Result<(), SecretError> {
    let account = account.to_string();
    guarded(move || delete_now(&account))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// K0127 U1 U8: a call that does not answer is `Unavailable` after the limit, not waited for; one that fails is `Unavailable` at once.
    #[test]
    fn a_slow_call_is_unavailable_after_the_limit_and_does_not_hold_the_caller() {
        let finished = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = finished.clone();
        let slow = within(Duration::from_millis(100), move || {
            std::thread::sleep(Duration::from_secs(3));
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        });
        assert!(matches!(slow, Err(SecretError::Unavailable(ref why)) if why.contains("timeout")), "{slow:?}");
        assert!(!finished.load(std::sync::atomic::Ordering::SeqCst), "returned without waiting for the job");
        let fast: Result<(), SecretError> = within(Duration::from_secs(5), || Err(SecretError::Unavailable("no bus".into())));
        assert_eq!(fast, Err(SecretError::Unavailable("no bus".into())));
        assert_eq!(within(Duration::from_secs(5), || Ok(7)), Ok(7));
    }

    /// K0127 U1: with no session bus (the variable removed, a socket that is not there) a call answers `Unavailable` within the limit.
    #[test]
    fn without_a_session_bus_the_vault_is_unavailable_and_quick() {
        // The session bus is looked for at `DBUS_SESSION_BUS_ADDRESS`; a socket that is not there cannot be connected to.
        let result = within(Duration::from_secs(LIMIT), || {
            let address = "unix:path=/nonexistent/ibis-no-bus";
            zbus::blocking::connection::Builder::address(address).map_err(|e| unavailable("address", e))?.build().map(|_| ()).map_err(|e| unavailable("session bus", e))
        });
        assert!(matches!(result, Err(SecretError::Unavailable(ref why)) if !why.contains("timeout")), "answered at once, not by the limit: {result:?}");
    }
}
