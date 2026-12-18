// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The values and operations of a workbook that the sidebar panes show and make (K0148 item 17, `shell/chrome/binding.rs`): each is declared once with how it is made (one step of the
//! history). A pane goes through these and does not edit the document itself (`tests/binding_item17_rule.rs`, R21). An operation the document can refuse gives back the reason
//! (`DocumentTry`), and the pane shows it as it did.
use crate::shell::chrome::binding::{DocumentAction, DocumentTry, DocumentValue};
use ibis_doc_model::flow::DocProperties;
use ibis_doc_model::{CellEdit, Command, SheetCommand, SlideId};

/// The workbook's properties (title, author, keywords, the custom ones…): the プロパティ pane.
pub static WORKBOOK_PROPERTIES: DocumentValue<DocProperties> = DocumentValue::new(
    |editor| editor.presentation().workbook.as_deref().map(|w| w.properties.clone()).unwrap_or_default(),
    |editor, properties, cx| editor.execute(vec![Command::Sheet(SheetCommand::SetDocumentProperties(properties))], cx),
);

/// What an analysis tool made, written into the sheet (a new sheet, the cells, the number formats; one step).
pub static WRITE_ANALYSIS_OUTPUT: DocumentTry<Vec<Command>> = DocumentTry::new(|editor, commands, _| editor.document.execute(commands).map_err(|e| e.to_string()));

/// The names of a workbook changed: deleting the ones with errors, defining or changing one (one step).
pub static CHANGE_NAMES: DocumentTry<Vec<Command>> = DocumentTry::new(|editor, commands, _| editor.document.execute(commands).map_err(|e| e.to_string()));

/// The solver's answer written into the cells, with its reports (one step).
pub static WRITE_SOLVER_RESULT: DocumentTry<Vec<Command>> = DocumentTry::new(|editor, commands, _| editor.document.execute(commands).map_err(|e| e.to_string()));

/// A spelling change of the cells (the cells' texts and the commands that go with it; one step).
pub static APPLY_SPELLING_CHANGE: DocumentTry<Vec<Command>> = DocumentTry::new(|editor, commands, _| editor.document.execute(commands).map_err(|e| e.to_string()));

/// The colours of a cell or a shape made strong enough against what is behind them (the アクセシビリティ チェック pane's mending of the contrast, #417): one step.
pub static FIX_CONTRAST: DocumentAction<Command> = DocumentAction::new(|editor, command, cx| editor.execute(vec![command], cx));

/// A cell's text put in place by the thesaurus.
pub static REPLACE_CELL_TEXT: DocumentTry<(SlideId, CellEdit)> =
    DocumentTry::new(|editor, (sheet, edit), _| editor.document.execute(vec![Command::Sheet(SheetCommand::SetCells { sheet, edits: vec![edit] })]).map_err(|e| e.to_string()));
