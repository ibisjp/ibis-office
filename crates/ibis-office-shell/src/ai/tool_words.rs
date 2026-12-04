// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! What a tool that changes the document did, in a person's words (K0138): 「表を挿入しました」 in the panel's record and on the card of 変更案, never the tool's name and its JSON. A tool is named
//! `{screen}_{verb}_{object}` (`docx_insert_table`); the verb and the object each have a word in the 19 languages (`shell.ai.verb.*`, `shell.ai.object.*`), and the verb's word has a place for the
//! object. A tool whose verb or object has no word of its own is said as `shell.ai.did.other` (the document was changed), so that nothing is shown in the tool's own name.

use crate::i18n::text;

/// The key of the verb's words, for the verbs that have them.
fn verb_key(verb: &str) -> Option<&'static str> {
    Some(match verb {
        "set" => "shell.ai.verb.set",
        "insert" => "shell.ai.verb.insert",
        "delete" => "shell.ai.verb.delete",
        "add" => "shell.ai.verb.add",
        "copy" => "shell.ai.verb.copy",
        "move" => "shell.ai.verb.move",
        "replace" => "shell.ai.verb.replace",
        "show" => "shell.ai.verb.show",
        "hide" => "shell.ai.verb.hide",
        "merge" => "shell.ai.verb.merge",
        "apply" => "shell.ai.verb.apply",
        _ => return None,
    })
}

/// The key of the object's word: the tools' objects that mean the same thing (`shapes` and `shape`, `table_cells` and `table_cell`) share one.
fn object_key(object: &str) -> Option<&'static str> {
    Some(match object {
        "sheet" | "workbook" | "sheet_view" | "freeze_panes" | "protection" => "shell.ai.object.sheet",
        "cells" | "range" | "borders" | "subtotal" | "calculation" | "auto_filter" | "duplicates" | "size" => "shell.ai.object.cells",
        "text" | "shape_text" | "text_frame" | "paragraph" | "field" => "shell.ai.object.text",
        "comment" => "shell.ai.object.comment",
        "chart" | "chart_data" => "shell.ai.object.chart",
        "table" | "table_format" | "table_of_contents" => "shell.ai.object.table",
        "slide" | "slide_properties" | "slide_size" => "shell.ai.object.slide",
        "shape" | "shapes" | "shape_properties" | "connector" | "frame" => "shell.ai.object.shape",
        "rows" | "table_rows" => "shell.ai.object.rows",
        "columns" | "table_columns" => "shell.ai.object.columns",
        "table_cell" | "table_cells" => "shell.ai.object.table_cell",
        "document_properties" | "document" => "shell.ai.object.document_properties",
        "picture" | "picture_properties" | "picture_wrap" => "shell.ai.object.picture",
        "run_format" | "paragraph_format" | "paragraph_style" | "format" | "numbering" | "theme" | "track_changes" | "revisions" => "shell.ai.object.format",
        "page_setup" | "page_color" | "page_number" | "page_break" => "shell.ai.object.page_setup",
        "name" => "shell.ai.object.name",
        "hyperlink" => "shell.ai.object.hyperlink",
        "conditional_format" => "shell.ai.object.conditional_format",
        "animation" => "shell.ai.object.animation",
        "header" | "footer" | "header_footer" => "shell.ai.object.header_footer",
        "text_box" | "content_control" => "shell.ai.object.text_box",
        "watermark" => "shell.ai.object.watermark",
        "validation" => "shell.ai.object.validation",
        "transition" => "shell.ai.object.transition",
        "notes" => "shell.ai.object.notes",
        "line" => "shell.ai.object.line",
        "fill" => "shell.ai.object.fill",
        "sql_query" => "shell.ai.object.sql_query",
        _ => return None,
    })
}

/// The key of the words of a verb that is being done (`Inserting: {object}`): the verbs that change the document, and `read` for the ones that read it.
fn doing_key(verb: &str) -> Option<&'static str> {
    Some(match verb {
        "set" => "shell.ai.doing.set",
        "insert" => "shell.ai.doing.insert",
        "delete" => "shell.ai.doing.delete",
        "add" => "shell.ai.doing.add",
        "copy" => "shell.ai.doing.copy",
        "move" => "shell.ai.doing.move",
        "replace" => "shell.ai.doing.replace",
        "show" => "shell.ai.doing.show",
        "hide" => "shell.ai.doing.hide",
        "merge" => "shell.ai.doing.merge",
        "apply" => "shell.ai.doing.apply",
        "get" | "list" | "find" | "read" | "search" => "shell.ai.doing.read",
        _ => return None,
    })
}

/// What the call of `tool` is doing now, in a person's words (the one line of the panel while the AI works: 「文字を挿入しています」, 「段落を読んでいます」): the same words of the objects as `done`, the verb in the
/// form of being done. Never the tool's name or its arguments (K0138).
pub fn doing(tool: &str) -> String {
    let mut parts = tool.splitn(3, '_');
    let (_screen, verb, object) = (parts.next(), parts.next(), parts.next());
    match (verb.and_then(doing_key), object.and_then(object_key)) {
        (Some(verb), Some(object)) => text(verb).replace("{object}", &text(object)),
        _ => text("shell.ai.doing.other").to_string(),
    }
}

/// What the call of `tool` did, in the language shown. Never the tool's name or its arguments.
pub fn done(tool: &str) -> String {
    let mut parts = tool.splitn(3, '_');
    let (_screen, verb, object) = (parts.next(), parts.next(), parts.next());
    match (verb.and_then(verb_key), object.and_then(object_key)) {
        (Some(verb), Some(object)) => text(verb).replace("{object}", &text(object)),
        _ => text("shell.ai.did.other").to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// P2: the words of a tool that inserts a table, in the language shown; a tool with no words of its own is said in general words (and none shows the tool's name).
    #[test]
    fn a_change_is_said_in_words() {
        let said = done("docx_insert_table");
        assert!(!said.contains("docx") && !said.contains('_') && !said.contains("{object}") && !said.is_empty(), "{said}");
        assert_eq!(done("xlsx_unknown_thing"), text("shell.ai.did.other"));
        assert!(!done("pptx_set_shape_properties").contains("pptx"));
    }

    /// R3: what is being done is said in words, for a change and for a read; a tool with no words of its own is said generally.
    #[test]
    fn what_is_being_done_is_said_in_words() {
        for tool in ["docx_insert_table", "docx_get_paragraph", "xlsx_set_cells", "docx_list_tables", "xlsx_unknown_thing", "pptx_find_text"] {
            let said = doing(tool);
            assert!(!said.contains("shell.ai.") && !said.contains("docx") && !said.contains("{object}") && !said.contains('_') && !said.is_empty(), "{tool}: {said}");
        }
        assert_ne!(doing("docx_get_paragraph"), doing("docx_insert_table"));
    }

    /// The words are in the tables: every edit tool's verb and object that this part knows has its key (the keys are static, so a key that is not in the table shows as itself and is caught here).
    #[test]
    fn every_word_is_in_the_table() {
        for key in ["shell.ai.did.other", "shell.ai.panel.to-bottom", "shell.ai.doing.other", "shell.ai.doing.read", "shell.ai.progress.n"] {
            assert_ne!(text(key).as_str(), key, "{key}");
        }
        for tool in ["docx_insert_table", "xlsx_set_cells", "pptx_add_slide", "docx_delete_text", "xlsx_hide_rows", "pptx_merge_table_cells", "docx_replace_text", "xlsx_copy_sheet"] {
            let said = done(tool);
            assert!(!said.contains("shell.ai."), "{tool}: {said}");
        }
    }
}
