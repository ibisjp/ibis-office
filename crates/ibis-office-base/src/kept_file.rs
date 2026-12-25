// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The small files the app keeps for the user (the settings, the recent files, the AutoCorrect table, the seal of the AI keys...) are read and written here and nowhere else
//! (`crates/ibis-office-app/tests/kept_files_rule.rs`). What the user has set must not go away because another program (a virus checker, a backup, the indexer) has the file open at that moment, because two
//! windows or two processes write at once, or because the computer stops in the middle. So:
//! - a change is an edit: not the new file but what to do to the file, whatever is in it by then. Writers come one after the other, and each edits what the file has at that moment;
//! - a change that cannot be written is not dropped: it holds in this process ([`held`]), is written by the next change, by a try now and then, or when the app quits ([`finish`]), and the user is told once;
//! - a file that cannot be read is not a file that is not there: nothing is written over it, and what was read before holds;
//! - a file is written whole beside the old one, to the disk, and put in its place by a rename: a reader, and a computer that stopped, has the old file or the new one. It is never written in place;
//! - lines that are not text any more are left out, the others are read; the file is copied (`BROKEN_SUFFIX`) before it is written over.

use std::collections::{BTreeMap, HashSet};
use std::io::{Error, ErrorKind, Result, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::clock::Instant;

/// The two files this makes beside the kept ones: the copy of a file that is broken, in its folder and named after it (`settings.txt.broken`, the last one only), and the file the processes lock to write in
/// turn, in the settings folder. (The second is empty, or has the names of the files the last quit could not write.)
const BROKEN_SUFFIX: &str = ".broken";
const LOCK_NAME: &str = "settings.lock";

/// How long one change waits in all for a file that another program or another writer has, and how long apart the tries are. (The browser keeps no files and cannot wait.)
const PATIENCE: Duration = Duration::from_millis(if cfg!(target_family = "wasm") { 0 } else { 700 });
const TRY_AGAIN_AFTER: Duration = Duration::from_millis(10);

/// What is done to a file's bytes: the new ones, or `None` to leave it. It may be done again later to other bytes.
type Edit = Arc<dyn Fn(&[u8]) -> Option<Vec<u8>> + Send + Sync>;

/// What a file is, which says what is wrong with it and how it is made.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Lines of the app's own.
    Lines,
    /// Another program's file or a whole file (a template): its bytes are as they are.
    Bytes,
    /// Readable by its owner only.
    Private,
}

/// Why a file could not be written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Reason {
    /// Another program has it, or this user may not write it (the system does not always say which).
    InUse,
    ReadOnly,
    DiskFull,
    Other,
}

impl Reason {
    pub fn of(err: &Error) -> Self {
        match err.kind() {
            ErrorKind::ReadOnlyFilesystem => Self::ReadOnly,
            ErrorKind::StorageFull | ErrorKind::QuotaExceeded | ErrorKind::FileTooLarge => Self::DiskFull,
            ErrorKind::PermissionDenied | ErrorKind::WouldBlock | ErrorKind::ResourceBusy => Self::InUse,
            _ if held_by_another(err) => Self::InUse,
            _ => Self::Other,
        }
    }
}

/// What the user is told of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum What {
    /// A change is not in the file yet.
    NotSaved(Reason),
    /// Some of the file could not be read (the rest was); it is copied before it is written over.
    Broken,
    /// The file was empty: what was in it is gone.
    Emptied,
    /// The seal was damaged and is made again: the keys it sealed cannot be opened.
    KeysLost,
    /// The last quit could not write the file.
    LostAtQuit,
    /// What was told as not saved is in the file now.
    Saved,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub path: PathBuf,
    pub what: What,
}

type Tell = Box<dyn Fn(Notice) + Send + Sync>;

/// What this process knows of one file.
#[derive(Default)]
struct Known {
    /// What was read or written last.
    bytes: Option<Vec<u8>>,
    /// The changes that are not in the file.
    waiting: Vec<(Kind, Edit)>,
    /// It could not be had the last time, waiting included: the next time does not wait for it.
    stuck: bool,
    /// What was told already.
    told: HashSet<What>,
}

impl Known {
    /// The file as it will be: what is known with what waits.
    fn held(&self) -> Option<Vec<u8>> {
        let mut bytes = self.bytes.clone();
        for (_, edit) in &self.waiting {
            if let Some(new) = edit(bytes.as_deref().unwrap_or_default()) {
                bytes = Some(new);
            }
        }
        bytes
    }
}

static FILES: Mutex<BTreeMap<PathBuf, Known>> = Mutex::new(BTreeMap::new());
static TELL: Mutex<(Option<Tell>, Vec<Notice>)> = Mutex::new((None, Vec::new()));

fn locked<T>(mutex: &'static Mutex<T>) -> MutexGuard<'static, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn known<R>(path: &Path, f: impl FnOnce(&mut Known) -> R) -> R {
    f(locked(&FILES).entry(path.to_path_buf()).or_default())
}

/// `tell` is called with each notice, also those from before it was given. It is called from any thread, and must not itself read or write a kept file.
pub fn on_notice(tell: impl Fn(Notice) + Send + Sync + 'static) {
    let mut to = locked(&TELL);
    to.1.drain(..).for_each(&tell);
    to.0 = Some(Box::new(tell));
}

/// Tell the user, each thing once (a file that was written since is told again).
fn tell(path: &Path, what: What) {
    if !known(path, |k| k.told.insert(what)) {
        return;
    }
    log::warn!("{}: {what:?}", path.display());
    send(Notice { path: path.to_path_buf(), what });
}

fn send(notice: Notice) {
    let mut to = locked(&TELL);
    match &to.0 {
        Some(tell) => tell(notice),
        None => to.1.push(notice),
    }
}

/// Tell that `path`, which is not a file of this part (the browser's storage), could not be written.
pub fn tell_not_saved(path: &str, reason: Reason) {
    tell(Path::new(path), What::NotSaved(reason));
}

// ---- Waiting ----

/// Windows' own words for a file that somebody has: access denied (a rename over an open file), sharing violation, lock violation, a file with a mapped part.
fn held_by_another(err: &Error) -> bool {
    cfg!(windows) && matches!(err.raw_os_error(), Some(5 | 32 | 33 | 1224))
}

struct Patience {
    since: Instant,
    limit: Duration,
}

impl Patience {
    fn new(limit: Duration) -> Self {
        Self { since: crate::clock::Instant::now(), limit }
    }

    /// For a file that could not be had the last time there is no waiting (a screen with twenty settings must not stand still twenty times).
    fn with(path: &Path) -> Self {
        Self::new(if known(path, |k| k.stuck) { Duration::ZERO } else { PATIENCE })
    }

    /// `act` done again while somebody has the file.
    fn retry<T>(&self, act: impl Fn() -> Result<T>) -> Result<T> {
        loop {
            match act() {
                Err(err) if (held_by_another(&err) || matches!(err.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted)) && self.since.elapsed() < self.limit => std::thread::sleep(TRY_AGAIN_AFTER),
                done => return done,
            }
        }
    }
}

/// One writer at a time: this process's threads by a mutex, the processes by a lock on `LOCK_NAME` in the settings folder, one for all the files. Where there can be no lock (a folder that cannot be written, a
/// file system without locks) the writing goes on without it; a lock that another writer keeps is an error.
struct Turn {
    file: Option<std::fs::File>,
}

static THREADS: Mutex<()> = Mutex::new(());

/// The settings folder. (The browser has none.)
fn lock_folder() -> Option<PathBuf> {
    #[cfg(not(target_family = "wasm"))]
    return crate::settings::directory();
    #[cfg(target_family = "wasm")]
    None
}

impl Turn {
    fn take(patience: &Patience) -> Result<Self> {
        let Some(dir) = lock_folder() else { return Ok(Self { file: None }) };
        let _ = std::fs::create_dir_all(&dir);
        let open = || std::fs::OpenOptions::new().create(true).truncate(false).read(true).write(true).open(dir.join(LOCK_NAME));
        let file = match patience.retry(open) {
            Ok(file) => file,
            Err(err) if cfg!(windows) && matches!(err.raw_os_error(), Some(32 | 33)) => return Err(err),
            Err(_) => return Ok(Self { file: None }),
        };
        let locked = patience.retry(|| match file.try_lock() {
            Ok(()) => Ok(true),
            Err(std::fs::TryLockError::WouldBlock) => Err(ErrorKind::WouldBlock.into()),
            Err(std::fs::TryLockError::Error(_)) => Ok(false),
        })?;
        Ok(Self { file: locked.then_some(file) })
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        if let Some(file) = &self.file {
            let _ = file.unlock();
        }
    }
}

// ---- The bytes ----

/// The lines of `bytes` that are whole and text, each ended by a line feed, and whether there were others: a byte that is not UTF-8, the zeros a power cut leaves, a last line that was cut.
fn lines_of(bytes: &[u8]) -> (String, bool) {
    let (mut text, mut broken) = (String::new(), false);
    for line in bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes).split_inclusive(|b| *b == b'\n') {
        match line.strip_suffix(b"\n").map(|l| std::str::from_utf8(l.strip_suffix(b"\r").unwrap_or(l))) {
            Some(Ok(line)) if !line.contains('\0') => {
                text.push_str(line);
                text.push('\n');
            }
            _ => broken = true,
        }
    }
    (text, broken)
}

fn text_of(bytes: &[u8]) -> String {
    lines_of(bytes).0
}

/// The file's bytes as they are on the disk, `None` when there is no file.
fn on_disk(path: &Path, patience: &Patience) -> Result<Option<Vec<u8>>> {
    match patience.retry(|| std::fs::read(path)) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

/// Where the file is written before it takes its place. (The name is whole, so what another run left can be told and taken away.)
fn beside(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.tmp", std::process::id()));
    path.with_file_name(name)
}

/// What runs that were stopped left beside `path`. (Called with the turn taken: nobody else is writing.)
fn clear_left(path: &Path) {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) else { return };
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let left = entry.file_name();
        let number = left.to_str().and_then(|l| l.strip_prefix(name)?.strip_prefix('.')?.strip_suffix(".tmp"));
        if number.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// The file a link leads to (the link stays a link), or `path` itself.
fn target_of(path: &Path) -> PathBuf {
    let mut at = path.to_path_buf();
    for _ in 0..8 {
        match std::fs::read_link(&at) {
            Ok(to) => at = at.parent().map_or(to.clone(), |dir| dir.join(&to)),
            Err(_) => break,
        }
    }
    at
}

fn copy_broken(path: &Path) -> Result<()> {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(BROKEN_SUFFIX);
    std::fs::copy(path, path.with_file_name(name)).map(drop)
}

/// Make the file whole beside the old one with `make`, to the disk, and put it in its place. The old file is as it was when any step fails.
fn put(path: &Path, kind: Kind, turn: &Turn, patience: &Patience, make: impl FnOnce(&mut std::fs::File) -> Result<()>) -> Result<()> {
    let path = &target_of(path);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let old = std::fs::metadata(path).ok().map(|m| m.permissions());
    // (A rename would replace the file all the same on some systems: the user said it is not to be written.)
    if old.as_ref().is_some_and(std::fs::Permissions::readonly) {
        return Err(ErrorKind::ReadOnlyFilesystem.into());
    }
    if turn.file.is_some() {
        clear_left(path);
    }
    let new = beside(path);
    let written = write_beside(&new, kind, old, make).and_then(|()| {
        fault::at(Step::Written)?;
        patience.retry(|| std::fs::rename(&new, path))?;
        fault::at(Step::Placed)
    });
    if written.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    written
}

/// The new file with the permissions of the `old` one, else (the app's own files) for its owner only. (On Windows the access list of the folder, the user's own application data, does that.)
fn write_beside(new: &Path, kind: Kind, old: Option<std::fs::Permissions>, make: impl FnOnce(&mut std::fs::File) -> Result<()>) -> Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    if kind != Kind::Bytes {
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    }
    let mut file = options.open(new)?;
    fault::at(Step::Made)?;
    make(&mut file)?;
    if cfg!(unix) && let Some(old) = old {
        let _ = std::fs::set_permissions(new, old);
    }
    let _ = kind;
    file.sync_all()
}

fn put_bytes(path: &Path, kind: Kind, bytes: &[u8], turn: &Turn, patience: &Patience) -> Result<()> {
    put(path, kind, turn, patience, |file| {
        let (first, rest) = bytes.split_at(bytes.len() / 2);
        file.write_all(first)?;
        fault::at(Step::Half)?;
        file.write_all(rest)
    })
}

/// What waits for `path`, and `edit` after it, done to what the file has now, and written.
fn write_now(path: &Path, edit: Option<(Kind, &Edit)>, patience: &Patience) -> Result<()> {
    // (Before the turn, which makes the settings folder.)
    let no_folder = path.parent().is_some_and(|dir| !dir.exists());
    let turn = Turn::take(patience)?;
    let disk = on_disk(path, patience)?;
    let (mut edits, before) = known(path, |k| (k.waiting.clone(), k.bytes.clone()));
    edits.extend(edit.map(|(kind, edit)| (kind, edit.clone())));
    let mut now = match &disk {
        Some(bytes) => bytes.clone(),
        // The folder was taken away while the app runs: what was in the file is written again. (A file alone that is gone was deleted, so its choices are.)
        None if no_folder => before.unwrap_or_default(),
        None => Vec::new(),
    };
    let mut kind = Kind::Lines;
    let mut changed = false;
    for (of, edit) in &edits {
        kind = *of;
        if let Some(new) = edit(&now) {
            now = new;
            changed = true;
        }
    }
    if changed {
        // (An empty file is one that lost what it had.)
        if now.is_empty() && kind == Kind::Lines {
            now.push(b'\n');
        }
        if disk.as_ref() != Some(&now) {
            if kind == Kind::Lines && disk.is_some_and(|bytes| lines_of(&bytes).1) {
                copy_broken(path)?;
            }
            put_bytes(path, kind, &now, &turn, patience)?;
        }
    }
    let was_told = known(path, |k| {
        k.bytes = (changed || !now.is_empty()).then_some(now);
        k.waiting.clear();
        k.stuck = false;
        let told = k.told.len();
        k.told.retain(|w| !matches!(w, What::NotSaved(_)));
        told != k.told.len()
    });
    if was_told {
        send(Notice { path: path.to_path_buf(), what: What::Saved });
    }
    Ok(())
}

fn change_by(path: &Path, kind: Kind, edit: Edit) -> Result<()> {
    let _threads = locked(&THREADS);
    let done = write_now(path, Some((kind, &edit)), &Patience::with(path));
    if let Err(err) = &done {
        known(path, |k| {
            k.waiting.push((kind, edit));
            k.stuck = true;
        });
        log::warn!("{} is not written: {err}", path.display());
        tell(path, What::NotSaved(Reason::of(err)));
        try_now_and_then();
    }
    done
}

// ---- What the others call ----

/// The lines of the file with what waits done to them, `None` when there is no file. A file that cannot be read gives what was read before, and an error when nothing was.
pub fn read_text(path: &Path) -> Result<Option<String>> {
    let read = read_lines(path, &Patience::with(path));
    known(path, |k| k.stuck = read.is_err());
    read.or_else(|err| held(path).map(Some).ok_or(err))
}

/// [`read_text`] with no waiting and with an error whenever the file cannot be read, for a caller that has what it read before (a drawing asks for the settings hundreds of times).
pub fn read_text_at_once(path: &Path) -> Result<Option<String>> {
    read_lines(path, &Patience::new(Duration::ZERO))
}

fn read_lines(path: &Path, patience: &Patience) -> Result<Option<String>> {
    let bytes = on_disk(path, patience).inspect_err(|err| log::warn!("{} cannot be read: {err}", path.display()))?;
    if let Some(bytes) = &bytes {
        if bytes.is_empty() {
            tell(path, What::Emptied);
        } else if lines_of(bytes).1 {
            tell(path, What::Broken);
        }
    }
    known(path, |k| k.bytes = bytes);
    Ok(held(path))
}

/// The lines as they are in this process: what was read or written last, with the changes that could not be written yet. `None` when there are none of either.
pub fn held(path: &Path) -> Option<String> {
    known(path, |k| k.held()).map(|bytes| text_of(&bytes))
}

/// Change the lines of the file. `edit` gets those it has at that moment (none when there is no file) and gives the new ones, or `None` to leave it. It may be called more than once, and later (a change that
/// cannot be written waits), so it says what to do to the lines, not what they are to be; it must not itself read or write a kept file. An error says that the change waits (the user has been told).
pub fn change(path: &Path, edit: impl Fn(&str) -> Option<String> + Send + Sync + 'static) -> Result<()> {
    change_by(path, Kind::Lines, Arc::new(move |bytes| edit(&text_of(bytes)).map(String::into_bytes)))
}

/// Change a file of choices kept in memory from what they were (`old`, the whole text) to what they are (`new`): only the lines that differ, each found by its `key`, so the changes of another process and the
/// lines of another version stay. A file that is not there yet gets all of `new`.
pub fn change_lines(path: &Path, old: &str, new: &str, key: fn(&str) -> &str) -> Result<()> {
    let whole = new.to_string();
    let gone: HashSet<String> = old.lines().map(key).filter(|k| !new.lines().any(|l| key(l) == *k)).map(str::to_string).collect();
    let set: Vec<String> = new.lines().filter(|line| !old.lines().any(|l| l == *line)).map(str::to_string).collect();
    change(path, move |text| {
        if text.trim().is_empty() {
            return Some(whole.clone());
        }
        let mut out = String::new();
        let mut placed = vec![false; set.len()]; // limit-ok: one for each changed line of the app's own settings
        for line in text.lines() {
            let k = key(line);
            match set.iter().position(|s| key(s) == k) {
                Some(i) if placed[i] => continue,
                Some(i) => {
                    placed[i] = true;
                    out.push_str(&set[i]);
                }
                None if gone.contains(k) => continue,
                None => out.push_str(line),
            }
            out.push('\n');
        }
        for (line, _) in set.iter().zip(&placed).filter(|(_, placed)| !**placed) {
            out.push_str(line);
            out.push('\n');
        }
        (out != text).then_some(out)
    })
}

/// [`change`] for a file that other programs write too (`mimeapps.list`): its bytes, each as the character of that number, so that what is not touched stays to the byte whatever its encoding is.
pub fn change_shared(path: &Path, edit: impl Fn(&str) -> Option<String> + Send + Sync + 'static) -> Result<()> {
    change_by(path, Kind::Bytes, Arc::new(move |bytes| {
        let text: String = bytes.iter().map(|b| char::from(*b)).collect();
        // (What is put in is ASCII: the names of types and programs.)
        edit(&text).map(|new| new.chars().map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?')).collect())
    }))
}

/// Write a whole file the user names (a template). An error is the caller's to tell; nothing waits.
pub fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    let _threads = locked(&THREADS);
    let patience = Patience::new(PATIENCE);
    put_bytes(path, Kind::Bytes, bytes, &Turn::take(&patience)?, &patience)
}

/// Copy a file over another: the copy there is (a backup) stays until the new one is whole. An error is the caller's to tell.
pub fn copy(from: &Path, to: &Path) -> Result<()> {
    let _threads = locked(&THREADS);
    let patience = Patience::new(PATIENCE);
    put(to, Kind::Bytes, &Turn::take(&patience)?, &patience, |file| std::io::copy(&mut patience.retry(|| std::fs::File::open(from))?, file).map(drop))
}

/// The bytes of a file that is not lines, `None` when there is no file.
pub fn read(path: &Path) -> Result<Option<Vec<u8>>> {
    on_disk(path, &Patience::new(PATIENCE))
}

/// The bytes of a file that only its owner may read, made by `make` when there is none. One that is not `whole` is copied and made again, and the user is told (`What::KeysLost`). Two processes that ask at once
/// get the same bytes.
pub fn read_or_make_private(path: &Path, whole: impl Fn(&[u8]) -> bool, make: impl FnOnce() -> Result<Vec<u8>>) -> Result<Vec<u8>> {
    let _threads = locked(&THREADS);
    let patience = Patience::new(PATIENCE);
    let made = (|| {
        let turn = Turn::take(&patience)?;
        let old = on_disk(path, &patience)?;
        if let Some(old) = &old {
            if whole(old) {
                return Ok((old.clone(), false));
            }
            copy_broken(path)?;
        }
        let new = make()?;
        put_bytes(path, Kind::Private, &new, &turn, &patience)?;
        Ok((new, old.is_some()))
    })();
    match made {
        Ok((bytes, again)) => {
            if again {
                tell(path, What::KeysLost);
            }
            Ok(bytes)
        }
        Err(err) => {
            tell(path, What::NotSaved(Reason::of(&err)));
            Err(err)
        }
    }
}

// ---- What waits ----

/// Write what waits, each file tried once. Whether nothing waits any more.
fn write_waiting() -> bool {
    let paths: Vec<PathBuf> = locked(&FILES).iter().filter(|(_, k)| !k.waiting.is_empty()).map(|(p, _)| p.clone()).collect();
    paths.iter().fold(true, |all, path| {
        let _threads = locked(&THREADS);
        write_now(path, None, &Patience::new(Duration::ZERO)).is_ok() && all
    })
}

/// A thread that tries what waits again soon, then after twice as long each time up to a minute, until nothing waits.
fn try_now_and_then() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static RUNS: AtomicBool = AtomicBool::new(false);
    if cfg!(target_family = "wasm") || RUNS.swap(true, Ordering::AcqRel) {
        return;
    }
    let started = std::thread::Builder::new().name("kept files".into()).spawn(|| {
        let mut wait = Duration::from_millis(500);
        loop {
            std::thread::sleep(wait);
            if write_waiting() {
                RUNS.store(false, Ordering::Release);
                // (A change may have failed between the two.)
                if !locked(&FILES).values().any(|k| !k.waiting.is_empty()) || RUNS.swap(true, Ordering::AcqRel) {
                    return;
                }
            }
            wait = (wait * 2).min(Duration::from_secs(60));
        }
    });
    if started.is_err() {
        RUNS.store(false, Ordering::Release);
    }
}

/// The app quits: what waits is tried for a second more. The names of the files that still cannot be written are left in the lock file for the next start ([`begin`]).
pub fn finish() {
    let since = crate::clock::Instant::now();
    while !write_waiting() {
        if since.elapsed() >= Duration::from_secs(1) {
            let names: String = locked(&FILES).iter().filter(|(_, k)| !k.waiting.is_empty()).filter_map(|(p, _)| Some(format!("{}\n", p.file_name()?.to_str()?))).collect();
            log::warn!("not written at the quit: {}", names.replace('\n', " "));
            let _threads = locked(&THREADS);
            if let Ok(Turn { file: Some(file) }) = Turn::take(&Patience::new(Duration::ZERO)).as_ref() {
                let _ = file.set_len(0).and_then(|()| (&*file).write_all(names.as_bytes()));
            }
            return;
        }
        std::thread::sleep(TRY_AGAIN_AFTER);
    }
}

/// The app starts: the user is told of the files the last quit could not write.
pub fn begin() {
    use std::io::Read as _;
    let _threads = locked(&THREADS);
    let Ok(turn) = Turn::take(&Patience::new(PATIENCE)) else { return };
    let mut names = String::new();
    if let Some(file) = &turn.file
        && (&*file).read_to_string(&mut names).is_ok()
        && !names.is_empty()
    {
        let _ = file.set_len(0);
        names.lines().for_each(|name| tell(Path::new(name), What::LostAtQuit));
    }
}

// ---- One value in a line ----

/// The character a value starts with when it is written another way than it is. (Those that need it were broken by the versions before.)
const CODED: char = '\u{1}';

/// `value` as a part of a line: as it is, unless it has one of `ends` (what parts the line), a line feed, or spaces at its ends (the readers trim).
pub fn part(value: &str, ends: &[char]) -> String {
    if value == value.trim() && !value.starts_with(CODED) && !value.contains('\n') && !value.contains(ends) {
        return value.to_string();
    }
    let mut out = String::from(CODED);
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ' ' => out.push_str("\\s"),
            c if c.is_whitespace() => out.push_str(&format!("\\{{{:x}}}", u32::from(c))),
            c => out.push(c),
        }
    }
    out
}

/// What [`part`] was given.
pub fn whole(part: &str) -> String {
    part.strip_prefix(CODED).map_or_else(|| part.to_string(), unescape)
}

/// The text with its backslash escapes (`\\`, `\n`, `\r`, `\t`, `\s`, `\{hex}`) read, each once from the left.
pub fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text.chars();
    while let Some(c) = rest.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match rest.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('s') => out.push(' '),
            Some('{') => {
                let hex: String = rest.by_ref().take_while(|c| *c != '}').collect();
                out.extend(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32));
            }
            Some('\\') | None => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
        }
    }
    out
}

/// The items of a list that this process changed from `old` to `new`, done to `now`, what the list has by then: the items another writer added stay (after the others), and those it took away stay away.
pub fn merged<T: PartialEq + Clone>(old: &[T], new: &[T], now: &[T]) -> Vec<T> {
    let mut out: Vec<T> = new.iter().filter(|item| now.contains(item) || !old.contains(item)).cloned().collect();
    for item in now {
        if !old.contains(item) && !out.contains(item) {
            out.push(item.clone());
        }
    }
    out
}

// ---- Files that are kept in memory ----

/// When a file was last looked at, and its modified time and size then.
type Seen = (Instant, Option<(std::time::SystemTime, u64)>);

/// For a file whose choices are kept in memory: says when the file has others (another process wrote them), so that what is shown and changed starts from them.
pub struct Watch(Mutex<Option<Seen>>);

impl Watch {
    /// The file is looked at again after this long (a look costs some 70 microseconds on Windows).
    const AGAIN_AFTER: Duration = Duration::from_millis(200);

    #[allow(clippy::new_without_default)]
    pub const fn new() -> Self {
        Self(Mutex::new(None))
    }

    /// The file's text when it is read for the first time or has changed since; `None` when it is as it was, or cannot be read now (asked again the next time). No file is the empty text.
    pub fn changed(&self, path: &Path) -> Option<String> {
        let mut seen = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if seen.as_ref().is_some_and(|(looked, _)| looked.elapsed() < Self::AGAIN_AFTER) {
            return None;
        }
        let now = std::fs::metadata(path).ok().and_then(|m| Some((m.modified().ok()?, m.len())));
        if let Some((looked, stamp)) = seen.as_mut()
            && *stamp == now
        {
            *looked = crate::clock::Instant::now();
            return None;
        }
        let text = if seen.is_some() { read_text_at_once(path) } else { read_text(path) }.ok()?;
        *seen = Some((crate::clock::Instant::now(), now));
        Some(text.unwrap_or_default())
    }

    /// Read again at the next call.
    pub fn forget(&self) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

// ---- Failures on purpose, for the tests ----

/// The steps of a writing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The new file is there, empty.
    Made,
    /// Half of it is written.
    Half,
    /// All of it is, on the disk.
    Written,
    /// It is in the place of the old one.
    Placed,
}

/// The one place where a test makes a writing fail, or the process end, at a step.
#[cfg(any(test, feature = "scenarios", feature = "test-user-data"))]
pub mod fault {
    use super::{Step, locked};
    use std::io::{ErrorKind, Result};
    use std::sync::Mutex;

    #[derive(Clone, Copy, Debug)]
    pub enum Fault {
        Fails(ErrorKind),
        Ends,
    }

    static NOW: Mutex<Option<(Step, Fault)>> = Mutex::new(None);

    /// Every writing of this process does `fault` at `step`, until another is given.
    pub fn set(fault: Option<(Step, Fault)>) {
        *locked(&NOW) = fault;
    }

    /// A test starts: no fault, and nothing is known of any file (what waited is dropped).
    pub fn reset() {
        set(None);
        locked(&super::FILES).clear();
    }

    pub(super) fn at(step: Step) -> Result<()> {
        match *locked(&NOW) {
            Some((s, Fault::Fails(kind))) if s == step => Err(kind.into()),
            Some((s, Fault::Ends)) if s == step => std::process::abort(),
            _ => Ok(()),
        }
    }
}

#[cfg(not(any(test, feature = "scenarios", feature = "test-user-data")))]
mod fault {
    pub(super) fn at(_: super::Step) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
#[path = "kept_file_tests.rs"]
mod tests;
