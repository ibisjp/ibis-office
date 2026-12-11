// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0163: the chooser of every "insert a picture" entry.
//! One place for every "insert a picture" chooser (`BaseEditor::pick_image_paths`). On iOS and Android it first asks Photos or Files in the
//! shared message box (words from the i18n table, `shell.pick-image.*`), then opens one of the two OS pickers: the photo picker
//! or the picture file picker (both are the OS layer's own calls, not file dialogs with a filter); the OS layer gives back a JPEG or PNG file
//! (a HEIC / HEIF photo is converted there). On a computer the file dialog opens at once, as before.
use gpui_kit::{Context, PathPromptOptions, SharedString};
use std::path::PathBuf;
use std::rc::Rc;
use crate::editor::BaseEditor;


/// Whether the picture chooser first asks Photos or Files (a phone or tablet; a computer opens the file dialog at once).
pub fn asks_the_source(mobile: bool) -> bool {
    mobile
}

/// The OS layer's picture file picker (iOS document picker limited to pictures, Android ACTION_OPEN_DOCUMENT "image/*"; HEIC / HEIF come back as JPEG).
fn open_image_file_picker() -> futures::channel::oneshot::Receiver<anyhow::Result<Option<Vec<PathBuf>>>> {
    #[cfg(target_os = "ios")]
    return gpui_ios::pick_image_file_for_open();
    #[cfg(target_os = "android")]
    return gpui_android::pick_image_file_for_open();
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    {
        let (tx, rx) = futures::channel::oneshot::channel();
        let _ = tx.send(Ok(None));
        rx
    }
}

/// The system photo picker (iOS PHPicker, Android photo picker): the OS layer's own call, not a file chooser with a filter. Only a phone or tablet
/// has it; elsewhere the answer is nothing (the shell never asks there: `pick_image_paths` opens the file dialog on a computer).
fn open_photo_picker() -> futures::channel::oneshot::Receiver<anyhow::Result<Option<Vec<PathBuf>>>> {
    #[cfg(target_os = "ios")]
    return gpui_ios::pick_photo_for_open();
    #[cfg(target_os = "android")]
    return gpui_android::pick_photo_for_open();
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    {
        let (tx, rx) = futures::channel::oneshot::channel();
        let _ = tx.send(Ok(None));
        rx
    }
}

impl BaseEditor {
    /// The chooser of a picture (every entry that inserts or replaces a picture goes through here). On a computer: the file dialog. On a phone or
    /// tablet: a question (Photos / Files), then the photo picker or the picture file picker. The answer is the picked path(s); cancelling at any step
    /// (キャンセル, Escape, the picker's cancel) answers nothing.
    pub fn pick_image_paths(&mut self, multiple: bool, prompt: Option<SharedString>, cx: &mut Context<Self>) -> futures::channel::oneshot::Receiver<anyhow::Result<Option<Vec<PathBuf>>>> {
        if !asks_the_source(crate::mobile_os::is_mobile_os()) {
            return cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, extensions: Vec::new(), multiple, prompt });
        }
        let (tx, rx) = futures::channel::oneshot::channel();
        let tx = Rc::new(std::cell::RefCell::new(Some(tx)));
        // `photos`: the photo picker; otherwise the file picker with the picture formats.
        let open = |photos: bool| {
            let tx = tx.clone();
            Rc::new(move |_: &mut BaseEditor, cx: &mut Context<BaseEditor>| {
                let picked = if photos { open_photo_picker() } else { open_image_file_picker() };
                let tx = tx.clone();
                cx.spawn(async move |_, _| {
                    let answer = picked.await.unwrap_or(Ok(None));
                    if let Some(tx) = tx.borrow_mut().take() {
                        let _ = tx.send(answer);
                    }
                })
                .detach();
            }) as Rc<dyn Fn(&mut BaseEditor, &mut Context<BaseEditor>)>
        };
        self.ask_with_alternative(
            crate::i18n::text("shell.pick-image.title"),
            (crate::i18n::text("shell.pick-image.photos"), open(true)),
            (crate::i18n::text("shell.pick-image.files"), open(false)),
            cx,
        );
        rx
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// K0163 T1: on a computer the picture chooser opens the file dialog at once (no question about the source).
    #[test]
    fn computer_opens_the_file_dialog_at_once() {
        assert!(!asks_the_source(false));
        assert!(!asks_the_source(crate::mobile_os::is_mobile_os()));
    }

    /// K0163 T3: on a phone or tablet (and in a scenario that behaves as one) the chooser asks Photos or Files first.
    #[test]
    fn phone_asks_photos_or_files() {
        assert!(asks_the_source(true));
        let _g = crate::mobile_os::ForcedMobileOs::new();
        assert!(asks_the_source(crate::mobile_os::is_mobile_os()));
    }
}
