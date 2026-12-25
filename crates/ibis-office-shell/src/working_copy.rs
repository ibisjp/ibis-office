// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0170: the working copy of a file opened on Android and iOS is a temporary file while the document is open, never a substitute for the original.
//!
//! The system hands such a file over by a content URI or a bookmark, not by a path, so the document model reads a copy. The original is always the one that counts: each open (the recent
//! list too) makes the copy again from the original, the old copy is never opened, and the copy is deleted when the document is closed. Elsewhere (a path the user's files are at) there is
//! no copy and these do nothing.

use std::path::Path;

/// What making the copy again from the original gave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refresh {
    /// There is no original for this path: it is the file itself.
    NotACopy,
    /// The copy was made again from the original.
    Made,
    /// The original cannot be read (moved, deleted, the permission lost); the old copy is removed and must not be opened.
    Unreadable,
}

/// What giving the new content to the original gave (K0305 A12). A save or an export is done only with the first two: a failure is told, the document stays not saved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Delivery {
    /// The original has the new content.
    Written,
    /// There is no original for this path: the file itself is what the user has.
    NoOriginal,
    Failed(DeliveryError),
}

/// Why the original could not be written, and what it holds now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeliveryError {
    pub reason: DeliveryReason,
    pub original: OriginalNow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeliveryReason {
    /// The path is a working copy, but which file it was made from is not known any more.
    Lost,
    Missing,
    Denied,
    Full,
    /// Any other error, a size that is not the content's included.
    Incomplete,
}

/// What the original holds after a failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OriginalNow {
    /// It was never opened for writing.
    Untouched,
    /// It was emptied (the system empties it as it opens it), and what it had was written back.
    Restored,
    /// It may be empty or cut.
    Damaged,
}

impl Delivery {
    /// The answer of the phone's side (`IbisActivity.syncSavedFile`, `ibis_ios_sync_saved_file` through gpui-ios): `""` written, `none` no original, `lost`, or `<reason>:<original now>`. Words that
    /// are not known are a failure, never a success.
    pub fn from_answer(answer: &str) -> Self {
        let failed = |reason, original| Self::Failed(DeliveryError { reason, original });
        match answer {
            "" => return Self::Written,
            "none" => return Self::NoOriginal,
            "lost" => return failed(DeliveryReason::Lost, OriginalNow::Untouched),
            _ => {}
        }
        let (reason, original) = answer.split_once(':').unwrap_or((answer, ""));
        failed(
            match reason {
                "missing" => DeliveryReason::Missing,
                "denied" => DeliveryReason::Denied,
                "full" => DeliveryReason::Full,
                _ => DeliveryReason::Incomplete,
            },
            match original {
                "untouched" => OriginalNow::Untouched,
                "restored" => OriginalNow::Restored,
                _ => OriginalNow::Damaged,
            },
        )
    }
}

impl std::fmt::Display for DeliveryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use crate::i18n::text;
        f.write_str(&text(match self.reason {
            DeliveryReason::Lost => "file.original.lost",
            DeliveryReason::Missing => "file.original.missing",
            DeliveryReason::Denied => "file.original.denied",
            DeliveryReason::Full => "file.original.full",
            DeliveryReason::Incomplete => "file.original.incomplete",
        }))?;
        match self.original {
            OriginalNow::Untouched => Ok(()),
            OriginalNow::Restored => write!(f, " {}", text("file.original.restored")),
            OriginalNow::Damaged => write!(f, " {}", text("file.original.damaged")),
        }
    }
}

impl std::error::Error for DeliveryError {}

/// What a phone answers about originals, given by a scenario (K0305): a Mac or a PC has none. Taken off when the guard is dropped.
pub struct ForcedOriginals(());

/// The answers of [`ForcedOriginals`], each asked with the path of the working copy.
pub struct Originals {
    /// `deliver`: the working copy and the file that holds the new content; the answer as [`Delivery::from_answer`] reads it.
    pub deliver: Box<dyn Fn(&Path, &Path) -> String>,
    pub known: Box<dyn Fn(&Path) -> bool>,
    pub refresh: Box<dyn Fn(&Path) -> Result<bool, ()>>,
    pub place: Box<dyn Fn(&Path) -> String>,
}

ibis_tls::thread_local! {
    static FORCED: std::cell::RefCell<Option<std::rc::Rc<Originals>>> = const { std::cell::RefCell::new(None) };
}

impl ForcedOriginals {
    pub fn new(originals: Originals) -> Self {
        FORCED.with(|f| *f.borrow_mut() = Some(std::rc::Rc::new(originals)));
        Self(())
    }
}

impl Drop for ForcedOriginals {
    fn drop(&mut self) {
        FORCED.with(|f| *f.borrow_mut() = None);
    }
}

fn forced() -> Option<std::rc::Rc<Originals>> {
    FORCED.with(|f| f.borrow().clone())
}

/// Give the new content, the file `from`, to the original of the working copy at `path` (which may still hold the content before).
pub fn deliver(path: &Path, from: &Path) -> Delivery {
    if let Some(forced) = forced() {
        return Delivery::from_answer(&(forced.deliver)(path, from));
    }
    #[cfg(target_os = "android")]
    return Delivery::from_answer(&gpui_android::sync_saved_file(path, from));
    #[cfg(target_os = "ios")]
    return Delivery::from_answer(gpui_ios::sync_saved_file(path, from));
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let _ = (path, from);
        Delivery::NoOriginal
    }
}

/// Make the working copy at `path` again from its original, before the document is opened.
pub fn refresh_from_original(path: &Path) -> Refresh {
    if let Some(forced) = forced() {
        return from_native((forced.refresh)(path));
    }
    #[cfg(target_os = "android")]
    return from_native(gpui_android::refresh_from_original(path));
    #[cfg(target_os = "ios")]
    return from_native(gpui_ios::refresh_from_original(path));
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let _ = path;
        Refresh::NotACopy
    }
}

fn from_native(answer: Result<bool, ()>) -> Refresh {
    match answer {
        Ok(true) => Refresh::Made,
        Ok(false) => Refresh::NotACopy,
        Err(()) => Refresh::Unreadable,
    }
}

/// Whether `path` is a working copy on a phone: of a file opened, or saved under a name the user chose (`<app folder>/opened/<hash of the original>/<name>`; `saf_save` is where Android kept the
/// second kind before K0305): a place of the app's own, not of the user, so a list shows the original's place and never this folder (K0170). `mobile` is whether this is a phone; elsewhere no path
/// is a copy (a user's folder may be called `opened`).
pub fn is_copy_path(path: &Path, mobile: bool) -> bool {
    mobile && path.parent().and_then(Path::parent).and_then(Path::file_name).is_some_and(|n| n == "opened" || n == "saf_save")
}

/// The document of `path` is closed: delete its working copy (the original stays; the next open makes the copy again).
pub fn release(path: &Path) {
    #[cfg(target_os = "android")]
    gpui_android::release_working_copy(path);
    #[cfg(target_os = "ios")]
    gpui_ios::release_working_copy(path);
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let _ = path;
}

/// Whether a recent-list item can be opened: the file is there, or its original is known (the copy is made at the open). A working copy alone is no file of the user's (K0305 A11).
pub fn available(path: &Path) -> bool {
    has_original(path) || (path.is_file() && !is_copy_path(path, crate::mobile_os::is_mobile_os()))
}

fn has_original(path: &Path) -> bool {
    if let Some(forced) = forced() {
        return (forced.known)(path);
    }
    #[cfg(target_os = "android")]
    return gpui_android::has_original(path);
    #[cfg(target_os = "ios")]
    return gpui_ios::has_original(path);
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let _ = path;
        false
    }
}

/// Where the file of `path` is, in the words of the person who put it there (its folder, or the name of the storage it is in); empty when the phone does not say. A path of the app's own is never
/// given (K0305 A11). Off the window's thread: the phone's side asks the provider of the file.
pub fn place(path: &Path) -> String {
    if !crate::mobile_os::is_mobile_os() {
        return path.parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
    }
    if let Some(forced) = forced() {
        return (forced.place)(path);
    }
    #[cfg(target_os = "android")]
    return gpui_android::original_place(path);
    #[cfg(target_os = "ios")]
    return gpui_ios::original_place(path);
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// K0305 A12: only what the phone says is written counts as written; an answer that is not known is a failure whose original may be cut.
    #[test]
    fn only_the_words_of_success_are_a_success() {
        let failed = |reason, original| Delivery::Failed(DeliveryError { reason, original });
        assert_eq!(Delivery::from_answer(""), Delivery::Written);
        assert_eq!(Delivery::from_answer("none"), Delivery::NoOriginal);
        assert_eq!(Delivery::from_answer("lost"), failed(DeliveryReason::Lost, OriginalNow::Untouched));
        assert_eq!(Delivery::from_answer("missing:untouched"), failed(DeliveryReason::Missing, OriginalNow::Untouched));
        assert_eq!(Delivery::from_answer("denied:untouched"), failed(DeliveryReason::Denied, OriginalNow::Untouched));
        assert_eq!(Delivery::from_answer("full:restored"), failed(DeliveryReason::Full, OriginalNow::Restored));
        assert_eq!(Delivery::from_answer("incomplete:damaged"), failed(DeliveryReason::Incomplete, OriginalNow::Damaged));
        for strange in ["ok", "true", "written", ":", "full", "full:?"] {
            assert!(matches!(Delivery::from_answer(strange), Delivery::Failed(DeliveryError { original: OriginalNow::Damaged, .. })), "{strange}");
        }
    }

    /// K0170: the start view's second line is no place of the app's own: a working copy's folder is not shown (the name only), a file of the user's folders is shown as before.
    #[test]
    fn a_working_copy_has_no_place_to_show() {
        let copy = Path::new("/var/mobile/Containers/Data/Application/A/Documents/opened/7d132294b9e6c7b7/k0151-base.docx");
        assert!(is_copy_path(copy, true), "a phone's working copy");
        assert!(is_copy_path(Path::new("/data/user/0/jp.ne.ibis.ibisOffice/cache/saf_save/1734940000000/a.docx"), true), "where Android kept a file saved under another name before K0305");
        assert!(!is_copy_path(copy, false), "on a desktop a folder called opened is the user's");
        assert!(!is_copy_path(Path::new("/Users/a/Documents/k0151-base.docx"), true), "a file in the user's folder");
        assert!(!is_copy_path(Path::new("/Users/a/opened/k0151-base.docx"), true), "opened as the parent only is not the copy's shape");
    }
}
