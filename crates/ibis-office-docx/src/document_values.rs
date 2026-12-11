// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The values and operations of a document that the sidebar panes show and make (K0148 item 17, `shell/chrome/binding.rs`): a value the pane reads, shows and writes is a `DocumentValue`
//! (what the pane shows follows the document), an operation that does something (delete, remove) is a `DocumentAction`. Each is declared once with how it is made (one step of the history),
//! and a pane goes through these and does not edit the document itself (`tests/binding_item17_rule.rs`, R21).
use crate::ext::*;
use crate::shell::chrome::binding::{DocumentAction, DocumentOperation, DocumentValue};
use ibis_doc_model::flow::DocProperties;
use ibis_doc_model::{FieldMapData, FloatingAnchor, PictureLook, PictureWrapType};
use ibis_doc_model::{FlowCommand, flow_command};

/// 画像を圧縮しない (the 画像の圧縮 pane's, and the file's `doNotCompress`).
pub static DO_NOT_COMPRESS_IMAGES: DocumentValue<bool> = DocumentValue::new(
    |editor| editor.flow().is_some_and(|f| f.do_not_compress_images),
    |editor, value, cx| {
        let (dpi, crop) = editor.flow().map(|f| (f.default_image_dpi, f.discard_image_editing_data)).unwrap_or_default();
        editor.run_flow(vec![FlowCommand::SetImageQualitySettings { default_dpi: dpi, discard_crop: crop, do_not_compress: value }], cx);
    },
);

/// 画像の編集データを破棄する.
pub static DISCARD_IMAGE_EDITING_DATA: DocumentValue<bool> = DocumentValue::new(
    |editor| editor.flow().is_some_and(|f| f.discard_image_editing_data),
    |editor, value, cx| {
        let (dpi, comp) = editor.flow().map(|f| (f.default_image_dpi, f.do_not_compress_images)).unwrap_or_default();
        editor.run_flow(vec![FlowCommand::SetImageQualitySettings { default_dpi: dpi, discard_crop: value, do_not_compress: comp }], cx);
    },
);

/// 既定の解像度 of the pictures (`None`: the application's).
pub static DEFAULT_IMAGE_DPI: DocumentValue<Option<u32>> = DocumentValue::new(
    |editor| editor.flow().and_then(|f| f.default_image_dpi),
    |editor, dpi, cx| {
        let (crop, comp) = editor.flow().map(|f| (f.discard_image_editing_data, f.do_not_compress_images)).unwrap_or_default();
        editor.run_flow(vec![FlowCommand::SetImageQualitySettings { default_dpi: dpi, discard_crop: crop, do_not_compress: comp }], cx);
    },
);

/// 禁則処理の方式 (strict or the standard; the 禁則処理 pane).
pub static STRICT_KINSOKU: DocumentValue<bool> =
    DocumentValue::new(|editor| editor.flow().is_none_or(|d| d.strict_first_and_last_chars), |editor, strict, cx| {
    editor.run_flow(vec![FlowCommand::SetStrictFirstAndLastChars(strict)], cx);
});

/// The preset of the 禁則処理 (the standard or the strict): the method and the lists back to its own, in one step.
pub static APPLY_KINSOKU_PRESET: DocumentAction<bool> = DocumentAction::new(|editor, strict, cx| {
    editor.run_flow(vec![FlowCommand::SetStrictFirstAndLastChars(strict), FlowCommand::SetKinsokuLists { start: None, end: None }], cx);
});

/// The 禁則処理's lists the document keeps (`None`: the standard or strict ones).
pub static KINSOKU_LISTS: DocumentAction<(Option<String>, Option<String>)> = DocumentAction::new(|editor, (start, end), cx| {
    editor.run_flow(vec![FlowCommand::SetKinsokuLists { start, end }], cx);
});

/// The 検査 pane's removing of the document's properties and personal information.
pub static CLEAR_DOCUMENT_PROPERTIES: DocumentAction<()> = DocumentAction::new(|editor, (), cx| {
    editor.run_flow(vec![FlowCommand::SetDocumentProperties(DocProperties::default())], cx);
});

/// The 検査 pane's removing of all comments.
pub static REMOVE_ALL_COMMENTS: DocumentAction<()> = DocumentAction::new(|editor, (), cx| {
    if let Some(command) = editor.flow().and_then(|d| flow_command::delete_all_comments(d)) {
        editor.run_flow(vec![command], cx);
    }
});

/// The 検査 pane's removing of all headers and footers.
pub static REMOVE_ALL_HEADERS_FOOTERS: DocumentAction<()> = DocumentAction::new(|editor, (), cx| {
    if let Some(command) = editor.flow().and_then(|d| flow_command::clear_all_headers_footers(d)) {
        editor.run_flow(vec![command], cx);
    }
});

/// The 検査 pane's removing of all hidden text.
pub static REMOVE_ALL_HIDDEN_TEXT: DocumentAction<()> = DocumentAction::new(|editor, (), cx| {
    if let Some(command) = editor.flow().and_then(|d| flow_command::remove_all_hidden_text(d)) {
        editor.run_flow(vec![command], cx);
    }
});

/// Declares operations that a pane makes of the commands it has worked out: each is one step of the history, and gives back whether the editor did it.
macro_rules! flow_operations {
    ($($(#[$doc:meta])* $name:ident),* $(,)?) => {
        $($(#[$doc])* pub static $name: DocumentOperation<Vec<FlowCommand>> = DocumentOperation::new(|editor, commands, cx| editor.run_flow(commands, cx));)*
    };
}

flow_operations! {
    /// The 禁則処理 pane's applying of the method and the two lists as typed.
    APPLY_KINSOKU_PANEL,
    /// The 画像の圧縮 pane's replacing of the pictures by the compressed ones.
    #[cfg(all(target_os = "macos", feature = "export"))] // Only where the pictures are compressed (compress_panel.rs).
    COMPRESS_PICTURES,
    /// The content control pane's setting of the control's gallery, category and repeating section.
    SET_CONTENT_CONTROL,
    /// The 文字の幅に合わせる pane's setting of the width the text is fitted to.
    SET_FIT_TEXT,
    /// The form-filling pane: one field's text.
    SET_FORM_FILL_VALUE,
    /// The form-filling pane: the text of several fields at once.
    SET_FORM_FILL_VALUES,
    /// The form-filling pane: the tag put on the selected text.
    TAG_FORM_FILL_FIELD,
    /// The link pane's setting of the link (and the text it is shown with).
    SET_LINK,
    /// The math pane: the formula replaces the paragraph's.
    REPLACE_MATH_PARAGRAPH,
    /// The math pane: a new formula at the caret.
    INSERT_MATH,
    /// The mail merge pane: the envelope's layout.
    SET_ENVELOPE_LAYOUT,
    /// The mail merge pane: the labels' layout.
    SET_LABEL_LAYOUT,
    /// The mail merge pane: a merge field, the address block, the greeting line or a rule at the caret.
    INSERT_MERGE_FIELD,
    /// The mail merge pane's mapping of the fields to the columns, made in its dialog.
    APPLY_MERGE_FIELD_MAP,
    /// The paragraph pane's applying of the changed values.
    APPLY_PARAGRAPH_FORMAT,
    /// The ルビ pane: a ruby, a phonetic guide.
    INSERT_RUBY,
    /// The ルビ pane: enclosed characters.
    ENCLOSE_CHARACTERS,
    /// The ルビ pane: the text of the range replaced.
    REPLACE_RANGE_TEXT,
    /// The spelling pane's replacing of the words that were found.
    APPLY_SPELLING_REPLACEMENT,
    /// The style pane: the style updated to match the selection.
    UPDATE_STYLE_TO_MATCH,
    /// The style pane: a style defined.
    DEFINE_STYLE,
    /// The tab stops pane's applying of the changed stops.
    APPLY_TAB_STOPS,
    /// The table size pane's applying of the new table.
    REPLACE_TABLE,
    /// The 縦中横 pane's setting of the run format.
    SET_TATE_CHU_YOKO,
    /// The picture pane's wrap polygon (the 折り返し点).
    SET_WRAP_POLYGON,
    /// The pictures' floating anchors that move together (distribute, align, the order the front to the back).
    FLOAT_PICTURES,
    /// The picture pane's size.
    RESIZE_PICTURE,
    /// The text box pane: the outline of the selected shapes.
    APPLY_SHAPES_LINE,
    /// The text box pane: the fill of the selected shapes.
    APPLY_SHAPES_FILL,
    /// The text box pane: the format of the text in a shape.
    FORMAT_SHAPE_TEXT,
    /// The text box pane: a change of the text body of the shapes.
    CHANGE_SHAPE_TEXT_BODY,
    /// The text box pane: a shape turned by the handle.
    ROTATE_SHAPE,
    /// The text box pane: the shapes dragged (with the connectors rerouted).
    MOVE_SHAPES,
    /// The text box pane: a text box put in (at the caret or where it was dragged out).
    INSERT_TEXT_BOX,
    /// The text box pane: a shape put in.
    INSERT_SHAPE,
    /// The text box pane: a connector put in.
    INSERT_CONNECTOR,
    /// The text box pane: the text of a text box.
    SET_TEXT_BOX_TEXT,
    /// The text box pane: the changed values of the shape.
    APPLY_SHAPE_FORMAT,
    /// The text box pane: the changed values of the text in the box.
    APPLY_TEXT_BOX_FORMAT,
    /// The text box pane: a shape's wrapping of the text.
    SET_SHAPE_WRAP,
}

/// How the text wraps round the picture at the caret (inline when it is not a picture).
pub static PICTURE_WRAP: DocumentValue<PictureWrapType> = DocumentValue::new(
    |editor| editor.picture_wrap_at_caret().unwrap_or(PictureWrapType::Inline),
    |editor, wrap, cx| {
        if let Some((at, ..)) = editor.picture_at_caret() {
            editor.run_flow(vec![FlowCommand::SetPictureWrap { at, wrap }], cx);
        }
    },
);

/// The floating anchor of the picture at the caret (position, distance from the text, the order, what is locked).
pub static PICTURE_FLOATING: DocumentValue<Option<FloatingAnchor>> = DocumentValue::new(
    |editor| editor.picture_floating_at_caret(),
    |editor, anchor, cx| {
        if let Some((at, ..)) = editor.picture_at_caret() {
            editor.run_flow(vec![FlowCommand::SetPictureFloating { at, anchor }], cx);
        }
    },
);

/// The look (outline, effects, correction) of the picture at the caret.
pub static PICTURE_LOOK: DocumentValue<Option<PictureLook>> = DocumentValue::new(
    |editor| editor.picture_look_at_caret(),
    |editor, look, cx| {
        if let (Some((at, ..)), Some(look)) = (editor.picture_at_caret(), look) {
            editor.run_flow(vec![FlowCommand::SetPictureLook { at, look }], cx);
        }
    },
);

/// The kind of the main document of a mail merge (`None`: an ordinary document).
pub static MAIL_MERGE_TYPE: DocumentValue<Option<String>> =
    DocumentValue::new(|editor| editor.flow().and_then(|d| d.mail_merge_type.clone()), |editor, kind, cx| {
        editor.run_flow(vec![FlowCommand::SetMailMergeType(kind)], cx);
    });

/// The mapping of the merge fields to the columns of the recipients.
pub static MAIL_MERGE_FIELD_MAP: DocumentValue<Vec<FieldMapData>> = DocumentValue::new(
    |editor| editor.flow().map(|d| d.mail_merge_field_map.clone()).unwrap_or_default(),
    |editor, map, cx| {
        editor.run_flow(vec![FlowCommand::SetMailMergeFieldMap(map)], cx);
    },
);

