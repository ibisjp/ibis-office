// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The link between `ibisOffice --mcp` (and `--call`) and the running ibisOffice (GitHub issue #159, design `tasks/doc/design/159-gui-socket.md`), so that the documents
//! of the windows, with their unsaved changes, can be read and written.
//!
//! The way is a per-user local endpoint, made with the standard library and the system's own calls only:
//!
//! * Windows: a named pipe `\\.\pipe\ibisOffice-live-<user name>`, made with an access list that lets in the user who runs ibisOffice and no one else (not even other
//!   members of Users; no remote client).
//! * Linux and macOS: a Unix domain socket `live.sock` in a directory of mode 0700 (`$XDG_RUNTIME_DIR`, else `~/.cache/ibisOffice`), with the mode 0600.
//!
//! Both carry the same lines of JSON. The first line a client sends is its `hello` (the folders it may touch, whether it only reads, its limits: the running program
//! keeps to them, as `--mcp` itself would); each line after it is a call `{"name": ..., "args": {...}}` and is answered by one line, `{"result": ...}` or
//! `{"error": {"code": ..., "message": ...}}`. A call is made by the program that has the windows (`ibis_doc_service::LiveHost`); this module only carries it.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::sync::Arc;

use ibis_doc_service::{Limits, LivePolicy, RemoteLink, ToolError};
use serde_json::{Value, json};

/// The longest line that is taken (a result is paged below this).
const MAX_LINE: usize = 64 * 1024 * 1024;

/// Where the running ibisOffice listens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint(pub String);

impl Endpoint {
    /// This user's endpoint.
    pub fn of_user() -> Option<Self> {
        // A test (or a second ibisOffice kept apart from the user's own) names its own: a pipe name or a socket path.
        if let Some(name) = std::env::var("IBIS_LIVE_LINK").ok().filter(|n| !n.is_empty()) {
            return Some(Self(name));
        }
        #[cfg(windows)]
        {
            let user = std::env::var("USERNAME").ok().filter(|u| !u.is_empty())?;
            let clean: String = user.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
            Some(Self(format!(r"\\.\pipe\ibisOffice-live-{clean}")))
        }
        #[cfg(not(windows))]
        {
            let dir = match std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty()) {
                Some(dir) => PathBuf::from(dir),
                None => PathBuf::from(std::env::var_os("HOME")?).join(".cache").join("ibisOffice"),
            };
            Some(Self(dir.join("live.sock").to_string_lossy().into_owned()))
        }
    }
}

/// What the running program does with a call: the call as `LiveHost::call` takes it.
pub type Handler = dyn Fn(LivePolicy, &str, &Value) -> Result<Value, ToolError> + Send + Sync;

fn read_line(reader: &mut impl BufRead) -> std::io::Result<Option<String>> {
    let mut line = Vec::new();
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            return Ok(if line.is_empty() { None } else { Some(String::from_utf8_lossy(&line).into_owned()) });
        }
        let (take, found) = match available.iter().position(|b| *b == b'\n') {
            Some(i) => (i + 1, true),
            None => (available.len(), false),
        };
        if line.len() + take > MAX_LINE {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "a line of the link is too long"));
        }
        line.extend_from_slice(&available[..take]);
        reader.consume(take);
        if found {
            let text = String::from_utf8_lossy(&line).into_owned();
            return Ok(Some(text.trim_end_matches(['\r', '\n']).to_string()));
        }
    }
}

fn write_line(writer: &mut impl Write, value: &Value) -> std::io::Result<()> {
    let mut text = value.to_string();
    text.push('\n');
    writer.write_all(text.as_bytes())?;
    writer.flush()
}

fn hello(allow_dirs: &[PathBuf], read_only: bool, limits: &Limits) -> Value {
    json!({
        "hello": 1,
        "allow_dirs": allow_dirs.iter().map(|d| d.to_string_lossy()).collect::<Vec<_>>(),
        "read_only": read_only,
        "limits": { "max_documents": limits.max_documents, "max_file_size": limits.max_file_size, "max_expansion": limits.max_expansion, "page_bytes": limits.page_bytes },
    })
}

fn policy_of(hello: &Value) -> Option<LivePolicy> {
    if hello.get("hello").and_then(Value::as_u64) != Some(1) {
        return None;
    }
    let limits = hello.get("limits")?;
    let number = |name: &str| limits.get(name).and_then(Value::as_u64);
    Some(LivePolicy {
        allow_dirs: hello.get("allow_dirs")?.as_array()?.iter().filter_map(|d| d.as_str().map(PathBuf::from)).collect(),
        read_only: hello.get("read_only")?.as_bool()?,
        limits: Limits { max_documents: number("max_documents")? as usize, max_file_size: number("max_file_size")?, max_expansion: number("max_expansion")?, page_bytes: number("page_bytes")? as usize },
    })
}

/// One connection, served until the client leaves.
fn serve_connection(reader: impl Read, mut writer: impl Write, handler: &Handler) {
    let mut reader = BufReader::new(reader);
    let Ok(Some(first)) = read_line(&mut reader) else { return };
    let Some(policy) = serde_json::from_str::<Value>(&first).ok().and_then(|h| policy_of(&h)) else {
        let _ = write_line(&mut writer, &json!({ "error": { "code": "invalid_argument", "message": "the first line of the link is not a hello" } }));
        return;
    };
    if write_line(&mut writer, &json!({ "ok": true, "version": crate::VERSION })).is_err() {
        return;
    }
    while let Ok(Some(line)) = read_line(&mut reader) {
        let answer = match serde_json::from_str::<Value>(&line) {
            Ok(call) => match (call.get("name").and_then(Value::as_str), call.get("args")) {
                (Some(name), Some(args)) if args.is_object() => {
                    let policy = LivePolicy { allow_dirs: policy.allow_dirs.clone(), read_only: policy.read_only, limits: policy.limits.clone() };
                    match handler(policy, name, args) {
                        Ok(result) => json!({ "result": result }),
                        Err(error) => json!({ "error": error.to_json() }),
                    }
                }
                _ => json!({ "error": { "code": "invalid_argument", "message": "a call has a name and arguments (an object)" } }),
            },
            Err(e) => json!({ "error": { "code": "invalid_argument", "message": format!("not JSON: {e}") } }),
        };
        if write_line(&mut writer, &answer).is_err() {
            return;
        }
    }
}

/// The client: a connection to the running ibisOffice. A call is one line out and one line back.
pub struct LinkClient {
    reader: BufReader<Box<dyn Read + Send>>,
    writer: Box<dyn Write + Send>,
}

impl LinkClient {
    /// Connect and say what this client may touch (`service.policy()`); the running program keeps to it.
    pub fn connect(endpoint: &Endpoint, allow_dirs: &[PathBuf], read_only: bool, limits: &Limits) -> Result<Self, String> {
        let (reader, writer) = sys::connect(endpoint).map_err(|e| format!("cannot reach the running ibisOffice ({}): {e}", endpoint.0))?;
        let mut client = Self { reader: BufReader::new(reader), writer };
        write_line(&mut client.writer, &hello(allow_dirs, read_only, limits)).map_err(|e| e.to_string())?;
        let answer = read_line(&mut client.reader).map_err(|e| e.to_string())?.ok_or("the running ibisOffice closed the link")?;
        let answer: Value = serde_json::from_str(&answer).map_err(|e| e.to_string())?;
        if answer.get("ok").and_then(Value::as_bool) == Some(true) {
            Ok(client)
        } else {
            Err(ToolError::from_json(answer.get("error").unwrap_or(&Value::Null)).to_string())
        }
    }
}

impl RemoteLink for LinkClient {
    fn call(&mut self, name: &str, args: &Value) -> Result<Value, ToolError> {
        let broken = |e: std::io::Error| ToolError::new("no_running_app", format!("the link to the running ibisOffice broke: {e}"));
        write_line(&mut self.writer, &json!({ "name": name, "args": args })).map_err(broken)?;
        let line = read_line(&mut self.reader).map_err(broken)?.ok_or_else(|| ToolError::new("no_running_app", "the running ibisOffice closed the link"))?;
        let answer: Value = serde_json::from_str(&line).map_err(|e| ToolError::new("internal", format!("the running ibisOffice answered with what is not JSON: {e}")))?;
        match answer.get("error") {
            Some(error) => Err(ToolError::from_json(error)),
            None => Ok(answer.get("result").cloned().unwrap_or(Value::Null)),
        }
    }
}

/// A link that is made at the first call that needs it and made again after it broke: the AI app starts `--mcp` before ibisOffice is opened, and ibisOffice may be closed and opened again.
pub struct LazyLink {
    endpoint: Endpoint,
    allow_dirs: Vec<PathBuf>,
    read_only: bool,
    limits: Limits,
    client: Option<LinkClient>,
}

impl LazyLink {
    pub fn new(endpoint: Endpoint, allow_dirs: Vec<PathBuf>, read_only: bool, limits: Limits) -> Self {
        Self { endpoint, allow_dirs, read_only, limits, client: None }
    }
}

impl RemoteLink for LazyLink {
    fn call(&mut self, name: &str, args: &Value) -> Result<Value, ToolError> {
        if self.client.is_none() {
            let client = LinkClient::connect(&self.endpoint, &self.allow_dirs, self.read_only, &self.limits).map_err(|why| ToolError::new("no_running_app", format!("{why} (is ibisOffice running?)")))?;
            self.client = Some(client);
        }
        let result = self.client.as_mut().map(|c| c.call(name, args)).unwrap_or(Err(ToolError::new("no_running_app", "no link")));
        if matches!(&result, Err(e) if e.code == "no_running_app") {
            self.client = None;
        }
        result
    }
}

/// Listen on `endpoint`: every connection is served on a thread of its own, its calls handed to `handler`. Returns when the endpoint is made (it is served on until the process ends).
/// Fails with `AddrInUse` when another process serves it.
pub fn serve(endpoint: &Endpoint, handler: Arc<Handler>) -> std::io::Result<()> {
    sys::serve(endpoint, handler)
}

/// Take a socket file away at the end of the process (Linux and macOS; Windows has nothing left).
pub fn stop(endpoint: &Endpoint) {
    sys::stop(endpoint);
}

#[cfg(not(windows))]
mod sys {
    use super::*;
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::Path;

    pub(super) fn connect(endpoint: &Endpoint) -> std::io::Result<(Box<dyn Read + Send>, Box<dyn Write + Send>)> {
        let stream = UnixStream::connect(&endpoint.0)?;
        let reader = stream.try_clone()?;
        Ok((Box::new(reader), Box::new(stream)))
    }

    pub(super) fn serve(endpoint: &Endpoint, handler: Arc<Handler>) -> std::io::Result<()> {
        let path = Path::new(&endpoint.0);
        if let Some(dir) = path.parent() {
            // The directory that holds the socket is the user's own (mode 0700); one that exists is tightened below, once the socket is made in it.
            if !dir.exists() {
                std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
            }
        }
        if path.exists() {
            if UnixStream::connect(path).is_ok() {
                return Err(std::io::Error::new(std::io::ErrorKind::AddrInUse, "another ibisOffice serves the link"));
            }
            std::fs::remove_file(path).ok();
        }
        let listener = UnixListener::bind(path)?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        // A folder that was already there (`~/.cache/ibisOffice` when there is no `$XDG_RUNTIME_DIR`, made by other code with the user's umask: 0775 on the Linux check of #159) is the
        // user's own too when the socket just made in it is of the same owner: it is tightened to 0700 so that no one else can take the socket's name from it.
        if let Some(dir) = path.parent() {
            use std::os::unix::fs::MetadataExt;
            if let (Ok(dir_meta), Ok(socket_meta)) = (std::fs::metadata(dir), std::fs::metadata(path)) {
                if dir_meta.uid() == socket_meta.uid() && dir_meta.permissions().mode() & 0o077 != 0 {
                    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
                }
            }
        }
        std::thread::Builder::new().name("ibisOffice-live-link".into()).spawn(move || {
            for stream in listener.incoming().flatten() {
                let handler = handler.clone();
                std::thread::spawn(move || {
                    let Ok(reader) = stream.try_clone() else { return };
                    super::serve_connection(reader, stream, &*handler);
                });
            }
        })?;
        Ok(())
    }

    pub(super) fn stop(endpoint: &Endpoint) {
        std::fs::remove_file(&endpoint.0).ok();
    }
}

#[cfg(windows)]
mod sys {
    //! A named pipe whose access list lets in the user who runs this process only (`D:P(A;;GA;;;<the user's SID>)`: no inheritance, nobody else, no remote client).
    use super::*;
    use std::os::windows::io::{FromRawHandle, RawHandle};
    use windows::Win32::Foundation::{ERROR_PIPE_CONNECTED, GetLastError, HANDLE, HLOCAL, INVALID_HANDLE_VALUE, LocalFree};
    use windows::Win32::Security::Authorization::{ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
    use windows::Win32::Security::{GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser};
    use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAGS_AND_ATTRIBUTES, PIPE_ACCESS_DUPLEX};
    use windows::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows::core::PCWSTR;

    const ERROR_PIPE_BUSY: i32 = 231;

    pub(super) fn connect(endpoint: &Endpoint) -> std::io::Result<(Box<dyn Read + Send>, Box<dyn Write + Send>)> {
        let mut tries = 0;
        let file = loop {
            match std::fs::OpenOptions::new().read(true).write(true).open(&endpoint.0) {
                Ok(file) => break file,
                // Every instance is serving someone: the server makes the next one at once.
                Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) && tries < 100 => {
                    tries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                Err(e) => return Err(e),
            }
        };
        let reader = file.try_clone()?;
        Ok((Box::new(reader), Box::new(file)))
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// The SID of the user of this process, as the text SDDL takes.
    fn user_sid_text() -> std::io::Result<String> {
        let other = |what: String| std::io::Error::other(what);
        // SAFETY: the calls of the token of this process; every buffer is as long as the call says and lives through it.
        unsafe {
            let mut token = HANDLE::default();
            OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).map_err(|e| other(e.to_string()))?;
            let mut needed = 0u32;
            let _ = GetTokenInformation(token, TokenUser, None, 0, &mut needed);
            // limit-ok: the size the Windows API says it needs for a security identifier
            let mut buffer = vec![0u8; needed as usize];
            let read = GetTokenInformation(token, TokenUser, Some(buffer.as_mut_ptr() as *mut _), needed, &mut needed);
            let _ = windows::Win32::Foundation::CloseHandle(token);
            read.map_err(|e| other(e.to_string()))?;
            let user = &*(buffer.as_ptr() as *const TOKEN_USER);
            let mut text = windows::core::PWSTR::null();
            ConvertSidToStringSidW(user.User.Sid, &mut text).map_err(|e| other(e.to_string()))?;
            let sid = text.to_string().map_err(|e| other(e.to_string()));
            let _ = LocalFree(Some(HLOCAL(text.0 as *mut _)));
            sid
        }
    }

    pub(super) fn serve(endpoint: &Endpoint, handler: Arc<Handler>) -> std::io::Result<()> {
        let name = wide(&endpoint.0);
        let sddl = wide(&format!("D:P(A;;GA;;;{})", user_sid_text()?));
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: `sddl` is a NUL-terminated wide string; the descriptor it makes is kept for the life of the process (every instance of the pipe is made with it).
        unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(PCWSTR(sddl.as_ptr()), SDDL_REVISION_1, &mut descriptor, None) }.map_err(|e| std::io::Error::other(e.to_string()))?;
        struct Attributes(SECURITY_ATTRIBUTES);
        // SAFETY: the descriptor it points at is made once and never changed or freed.
        unsafe impl Send for Attributes {}
        impl Attributes {
            fn get(&self) -> &SECURITY_ATTRIBUTES {
                &self.0
            }
        }
        let attributes = Attributes(SECURITY_ATTRIBUTES { nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: descriptor.0, bInheritHandle: false.into() });
        let make = move |first: bool| -> std::io::Result<HANDLE> {
            let open_mode = FILE_FLAGS_AND_ATTRIBUTES(PIPE_ACCESS_DUPLEX.0 | if first { FILE_FLAG_FIRST_PIPE_INSTANCE.0 } else { 0 });
            // SAFETY: `name` is NUL-terminated and `attributes` points at a valid descriptor; both live through the call.
            let handle = unsafe { CreateNamedPipeW(PCWSTR(name.as_ptr()), open_mode, PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, PIPE_UNLIMITED_INSTANCES, 64 * 1024, 64 * 1024, 0, Some(attributes.get())) };
            if handle == INVALID_HANDLE_VALUE {
                let error = std::io::Error::last_os_error();
                // The first instance of a name another process has already made.
                return Err(if error.raw_os_error() == Some(5) || error.raw_os_error() == Some(231) { std::io::Error::new(std::io::ErrorKind::AddrInUse, "another ibisOffice serves the link") } else { error });
            }
            Ok(handle)
        };
        let first = make(true)?;
        struct Send_(HANDLE);
        // SAFETY: a pipe handle is used by one thread at a time (it is handed to the thread that serves it).
        unsafe impl Send for Send_ {}
        let first = Send_(first);
        std::thread::Builder::new().name("ibisOffice-live-link".into()).spawn(move || {
            let mut next = Some(first);
            loop {
                let Some(Send_(handle)) = next.take() else { return };
                // SAFETY: `handle` is a pipe instance made above; a client that connected between the making and this call is `ERROR_PIPE_CONNECTED`.
                let connected = unsafe { ConnectNamedPipe(handle, None) }.is_ok() || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED;
                // The next instance is made before this one is served, so that a second client never finds none.
                next = make(false).ok().map(Send_);
                if connected {
                    let handler = handler.clone();
                    let served = Send_(handle);
                    std::thread::spawn(move || {
                        let served = served;
                        // SAFETY: the handle is a connected pipe instance, owned from here by the `File` (closed when the connection ends).
                        let file = unsafe { std::fs::File::from_raw_handle(served.0.0 as RawHandle) };
                        super::serve_connection(&file, &file, &*handler);
                    });
                } else {
                    // SAFETY: the instance was never connected.
                    let _ = unsafe { windows::Win32::Foundation::CloseHandle(handle) };
                }
            }
        })?;
        Ok(())
    }

    pub(super) fn stop(_: &Endpoint) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn endpoint(name: &str) -> Endpoint {
        #[cfg(windows)]
        {
            Endpoint(format!(r"\\.\pipe\ibisOffice-live-test-{}-{name}", std::process::id()))
        }
        #[cfg(not(windows))]
        {
            let dir = std::env::temp_dir().join(format!("ibis-live-{}-{name}", std::process::id()));
            std::fs::remove_dir_all(&dir).ok();
            Endpoint(dir.join("live.sock").to_string_lossy().into_owned())
        }
    }

    fn echo() -> Arc<Handler> {
        Arc::new(|policy, name, args| match name {
            "fail" => Err(ToolError::new("revision_mismatch", "stale")),
            _ => Ok(json!({ "name": name, "args": args, "read_only": policy.read_only, "folders": policy.allow_dirs.len(), "max_documents": policy.limits.max_documents })),
        })
    }

    #[test]
    fn a_call_goes_over_the_link_with_what_the_client_may_touch() {
        let at = endpoint("call");
        serve(&at, echo()).unwrap();
        let limits = Limits { max_documents: 3, ..Limits::default() };
        let mut client = LinkClient::connect(&at, &[PathBuf::from("a"), PathBuf::from("b")], true, &limits).unwrap();
        let result = client.call("docx_get_text", &json!({ "document_id": "w1" })).unwrap();
        assert_eq!(result, json!({ "name": "docx_get_text", "args": { "document_id": "w1" }, "read_only": true, "folders": 2, "max_documents": 3 }));
        let error = client.call("fail", &json!({})).unwrap_err();
        assert_eq!((error.code, error.message.as_str()), ("revision_mismatch", "stale"));
        // A second client, at the same time, with other limits.
        let mut other = LinkClient::connect(&at, &[], false, &Limits::default()).unwrap();
        let result = other.call("x", &json!({})).unwrap();
        assert_eq!((result["read_only"].clone(), result["max_documents"].clone()), (json!(false), json!(8)));
        // The first still works.
        assert_eq!(client.call("y", &json!({})).unwrap()["name"], json!("y"));
        stop(&at);
    }

    #[test]
    fn nobody_serves_or_a_second_server_is_refused() {
        let at = endpoint("twice");
        assert!(LinkClient::connect(&at, &[], false, &Limits::default()).is_err());
        serve(&at, echo()).unwrap();
        assert_eq!(serve(&at, echo()).unwrap_err().kind(), std::io::ErrorKind::AddrInUse);
        stop(&at);
    }

    #[test]
    fn a_first_line_that_is_not_a_hello_is_refused() {
        let at = endpoint("hello");
        serve(&at, echo()).unwrap();
        let (reader, mut writer) = sys::connect(&at).unwrap();
        write_line(&mut writer, &json!({ "name": "x", "args": {} })).unwrap();
        let answer = read_line(&mut BufReader::new(reader)).unwrap().unwrap();
        assert!(answer.contains("invalid_argument"), "{answer}");
        stop(&at);
    }

    #[cfg(windows)]
    #[test]
    fn the_pipe_lets_in_only_the_user() {
        // The access list of the pipe is the user's alone: asked for as the pipe's security descriptor text, it has one entry, for this user's SID.
        let at = endpoint("acl");
        serve(&at, echo()).unwrap();
        use windows::Win32::Foundation::{HLOCAL, LocalFree};
        use windows::Win32::Security::Authorization::{ConvertSecurityDescriptorToStringSecurityDescriptorW, GetNamedSecurityInfoW, SDDL_REVISION_1, SE_FILE_OBJECT};
        use windows::Win32::Security::{DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR};
        use windows::core::PCWSTR;
        let name: Vec<u16> = at.0.encode_utf16().chain(std::iter::once(0)).collect();
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: the calls read the security descriptor of the pipe made above; the text and the descriptor are freed after.
        let text = unsafe {
            let status = GetNamedSecurityInfoW(PCWSTR(name.as_ptr()), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, None, None, None, None, &mut descriptor);
            assert_eq!(status.0, 0, "GetNamedSecurityInfo");
            let mut text = windows::core::PWSTR::null();
            ConvertSecurityDescriptorToStringSecurityDescriptorW(descriptor, SDDL_REVISION_1, DACL_SECURITY_INFORMATION, &mut text, None).unwrap();
            let s = text.to_string().unwrap();
            let _ = LocalFree(Some(HLOCAL(text.0 as *mut _)));
            let _ = LocalFree(Some(HLOCAL(descriptor.0)));
            s
        };
        // `D:P(A;;FA;;;S-1-5-21-...)` (GA, generic all, is stored as FA, file all access): protected, one allowed entry.
        assert!(text.starts_with("D:P(A;;FA;;;S-1-5-") && text.ends_with(')'), "{text}");
        assert_eq!(text.matches("(A;").count(), 1, "{text}");
        assert!(!text.contains("WD") && !text.contains("S-1-1-0"), "no Everyone: {text}");
    }

    #[cfg(unix)]
    #[test]
    fn the_socket_and_its_folder_are_the_users_alone() {
        use std::os::unix::fs::PermissionsExt;
        let at = endpoint("mode");
        serve(&at, echo()).unwrap();
        let path = std::path::Path::new(&at.0);
        assert_eq!(std::fs::metadata(path).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::metadata(path.parent().unwrap()).unwrap().permissions().mode() & 0o777, 0o700);
        stop(&at);
    }

    /// Found on the Linux check of #159: with no `$XDG_RUNTIME_DIR` the socket goes to `~/.cache/ibisOffice`, which was already there with the user's umask (0775): it is 0700 once the link is served.
    #[cfg(unix)]
    #[test]
    fn a_folder_that_was_already_there_is_tightened_to_the_users_alone() {
        use std::os::unix::fs::PermissionsExt;
        let at = endpoint("mode-old");
        let dir = std::path::Path::new(&at.0).parent().unwrap().to_path_buf();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o775)).unwrap();
        serve(&at, echo()).unwrap();
        assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700, "the folder is the user's alone");
        stop(&at);
    }
}
