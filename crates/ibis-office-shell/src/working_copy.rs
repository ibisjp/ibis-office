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

/// Make the working copy at `path` again from its original, before the document is opened.
pub fn refresh_from_original(path: &Path) -> Refresh {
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

#[cfg(any(target_os = "android", target_os = "ios"))]
fn from_native(answer: Result<bool, ()>) -> Refresh {
    match answer {
        Ok(true) => Refresh::Made,
        Ok(false) => Refresh::NotACopy,
        Err(()) => Refresh::Unreadable,
    }
}

/// Whether `path` is the working copy of a file opened on a phone (`<app folder>/opened/<hash of the original>/<name>`): a place of the app's own, not of the user, so a list shows the name only
/// and never this folder (K0170). `mobile` is whether this is a phone; elsewhere no path is a copy (a user's folder may be called `opened`).
pub fn is_copy_path(path: &Path, mobile: bool) -> bool {
    mobile && path.parent().and_then(Path::parent).and_then(Path::file_name).is_some_and(|n| n == "opened")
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

/// Whether a recent-list item can be opened: the file is there, or its original is known (the copy is made at the open).
pub fn available(path: &Path) -> bool {
    if path.is_file() {
        return true;
    }
    #[cfg(target_os = "android")]
    return gpui_android::has_original(path);
    #[cfg(target_os = "ios")]
    return gpui_ios::has_original(path);
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// K0170: the start view's second line is no place of the app's own: a working copy's folder is not shown (the name only), a file of the user's folders is shown as before.
    #[test]
    fn a_working_copy_has_no_place_to_show() {
        let copy = Path::new("/var/mobile/Containers/Data/Application/A/Documents/opened/7d132294b9e6c7b7/k0151-base.docx");
        assert!(is_copy_path(copy, true), "a phone's working copy");
        assert!(!is_copy_path(copy, false), "on a desktop a folder called opened is the user's");
        assert!(!is_copy_path(Path::new("/Users/a/Documents/k0151-base.docx"), true), "a file in the user's folder");
        assert!(!is_copy_path(Path::new("/Users/a/opened/k0151-base.docx"), true), "opened as the parent only is not the copy's shape");
    }
}
