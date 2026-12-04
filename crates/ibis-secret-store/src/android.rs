// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The Android vault (K0127): `jp.ne.ibis.ibisOffice.SecretVault` (apps/android: an AES-GCM key in the Android Keystore, the secrets sealed in a private SharedPreferences file),
//! called over JNI with the application context that `android-activity` gives `ndk-context`.
//!
//! The class is loaded through the context's class loader (a native thread's own `FindClass` cannot see the app's classes). Every failure of the call (no context yet, the class missing, an
//! exception on the Java side) is `Unavailable`; a secret that cannot be opened any more (the key was invalidated) is `Ok(None)` (the user types it again), as `SecretVault.get` says.

use super::SecretError;
use jni::objects::{JClass, JObject, JString, JValue};
use jni::{JNIEnv, JavaVM};

const CLASS: &str = "jp.ne.ibis.ibisOffice.SecretVault";

fn unavailable(what: &str) -> SecretError {
    SecretError::Unavailable(format!("Android Keystore: {what}"))
}

/// Calls the static `SecretVault.<method>(context, account[, secret])` and gives its String.
fn call(method: &str, account: &str, secret: Option<&str>) -> Result<String, SecretError> {
    let context = ndk_context::android_context();
    if context.vm().is_null() || context.context().is_null() {
        return Err(unavailable("no application context"));
    }
    // SAFETY: the pointers come from `android-activity`, which keeps the VM and the context alive for the process.
    let vm = unsafe { JavaVM::from_raw(context.vm().cast()) }.map_err(|_| unavailable("no VM"))?;
    let mut env = vm.attach_current_thread().map_err(|_| unavailable("cannot attach"))?;
    // SAFETY: as above.
    let activity = unsafe { JObject::from_raw(context.context().cast()) };
    let result = call_in(&mut env, &activity, method, account, secret);
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
        return Err(unavailable("exception"));
    }
    result
}

fn call_in(env: &mut JNIEnv, context: &JObject, method: &str, account: &str, secret: Option<&str>) -> Result<String, SecretError> {
    let loader = env.call_method(context, "getClassLoader", "()Ljava/lang/ClassLoader;", &[]).and_then(|v| v.l()).map_err(|_| unavailable("class loader"))?;
    let name = env.new_string(CLASS).map_err(|_| unavailable("string"))?;
    let class = env
        .call_method(&loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[JValue::Object(&name)])
        .and_then(|v| v.l())
        .map_err(|_| unavailable("class not found"))?;
    let class = JClass::from(class);
    let account = env.new_string(account).map_err(|_| unavailable("string"))?;
    let answer = match secret {
        Some(secret) => {
            let secret = env.new_string(secret).map_err(|_| unavailable("string"))?;
            env.call_static_method(
                &class,
                method,
                "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                &[JValue::Object(context), JValue::Object(&account), JValue::Object(&secret)],
            )
        }
        None => env.call_static_method(&class, method, "(Landroid/content/Context;Ljava/lang/String;)Ljava/lang/String;", &[JValue::Object(context), JValue::Object(&account)]),
    }
    .and_then(|v| v.l())
    .map_err(|_| unavailable("call"))?;
    let text: String = env.get_string(&JString::from(answer)).map_err(|_| unavailable("answer"))?.into();
    Ok(text)
}

/// Keeps `secret` under `account`, replacing what was there.
pub fn set(account: &str, secret: &str) -> Result<(), SecretError> {
    let answer = call("set", account, Some(secret))?;
    if answer == "ok" { Ok(()) } else { Err(unavailable(answer.strip_prefix("err:").unwrap_or("failed"))) }
}

/// The secret under `account`: `Ok(None)` when there is none or it cannot be opened any more.
pub fn get(account: &str) -> Result<Option<String>, SecretError> {
    let answer = call("get", account, None)?;
    match answer.strip_prefix("ok") {
        Some(secret) => Ok(Some(secret.to_string())),
        None if answer == "none" => Ok(None),
        None => Err(unavailable("unexpected answer")),
    }
}

/// Forgets the secret under `account` (no error when there was none).
pub fn delete(account: &str) -> Result<(), SecretError> {
    let answer = call("delete", account, None)?;
    if answer == "ok" { Ok(()) } else { Err(unavailable(answer.strip_prefix("err:").unwrap_or("failed"))) }
}
