// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issues #350, #351: an expression, a formula or a LaTeX text that nests without end is read in the 2 MiB of a thread and ends with a result or a reason (it does not overflow the stack).
use std::sync::mpsc;
use std::time::Duration;

fn within(what: &'static str, work: impl FnOnce() + Send + 'static) {
    let (send, receive) = mpsc::channel();
    std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(move || {
            work();
            let _ = send.send(());
        })
        .unwrap();
    if receive.recv_timeout(Duration::from_secs(60)).is_err() {
        panic!("{what}: not done in 60 s");
    }
}

const N: usize = 100_000;

#[test]
fn a_query_expression_nested_without_end() {
    within("query expression", || {
        for text in [format!("{}1{}", "(".repeat(N), ")".repeat(N)), format!("{}1", "-".repeat(N)), format!("{}1", "not ".repeat(N))] {
            let _ = ibis_doc_model::query::Expr::parse(&text);
        }
    });
}

#[test]
fn a_formula_field_nested_without_end() {
    within("formula field", || {
        let _ = ibis_doc_model::field_format::evaluate(&format!("{}1{}", "(".repeat(N), ")".repeat(N)));
        let _ = ibis_doc_model::field_format::evaluate(&format!("{}1", "-".repeat(N)));
        let _ = ibis_doc_model::field_format::evaluate(&format!("1{}", "^2".repeat(N)));
    });
}

#[test]
fn latex_nested_without_end() {
    within("latex", || {
        let _ = ibis_doc_model::latex::parse_latex(&format!("{}x{}", r"\frac{".repeat(N / 10), "}{1}".repeat(N / 10)));
        let _ = ibis_doc_model::latex::parse_latex(&"{".repeat(N));
    });
}

mod made_by_commands {
    use ibis_doc_model::flow_command::apply_to;
    use ibis_doc_model::{Block, EditError, FlowCell, FlowCommand, FlowDocument, FlowParagraph, FlowPos, FlowRow, FlowTable, MAX_TABLE_NESTING};

    fn cell_paragraph(table: &FlowTable) -> Option<u32> {
        match &table.rows[0].cells[0].blocks.iter().find_map(|b| if let Block::Paragraph(p) = b { Some(p.id) } else { None }) {
            Some(id) => Some(*id),
            None => None,
        }
    }

    fn innermost(blocks: &[Block]) -> u32 {
        for block in blocks {
            if let Block::Table(table) = block {
                let cell = &table.rows[0].cells[0];
                if cell.blocks.iter().any(|b| matches!(b, Block::Table(_))) {
                    return innermost(&cell.blocks);
                }
                return cell_paragraph(table).unwrap();
            }
        }
        match blocks.iter().find_map(|b| if let Block::Paragraph(p) = b { Some(p.id) } else { None }) {
            Some(id) => id,
            None => 0,
        }
    }

    /// InsertTable at the paragraph of the innermost cell again and again (the MCP tool docx_insert_table does this) stops at `MAX_TABLE_NESTING`.
    #[test]
    fn insert_table_again_and_again_in_a_cell_stops_at_the_limit() {
        let mut doc = FlowDocument::default();
        doc.body.push(Block::Paragraph(FlowParagraph { id: 1, ..FlowParagraph::default() }));
        let mut made = 0;
        for _ in 0..(MAX_TABLE_NESTING + 20) {
            let at = FlowPos::new(innermost(&doc.body), 0);
            match apply_to(&mut doc, FlowCommand::InsertTable { at, rows: 1, columns: 1, width: 635 * 100 }) {
                Ok(_) => made += 1,
                Err(error) => {
                    assert_eq!(error, EditError::TooDeep);
                    break;
                }
            }
        }
        assert_eq!(made, MAX_TABLE_NESTING);
    }

    /// A paste (ReplaceBlockRange) of a table nested deeper than the limit, or into a cell, is refused.
    #[test]
    fn replace_block_range_with_deep_tables_is_refused() {
        let mut doc = FlowDocument::default();
        doc.body.push(Block::Paragraph(FlowParagraph { id: 1, ..FlowParagraph::default() }));
        let mut inner = vec![Block::Paragraph(FlowParagraph { id: 2, ..FlowParagraph::default() })];
        for i in 0..(MAX_TABLE_NESTING + 5) {
            let cell = FlowCell { id: 10 + i as u32, blocks: inner, span: 1, ..FlowCell::default() };
            inner = vec![Block::Table(FlowTable { id: 1000 + i as u32, rows: vec![FlowRow { id: 2000 + i as u32, cells: vec![cell], ..FlowRow::default() }], ..FlowTable::default() })];
        }
        let result = apply_to(&mut doc, FlowCommand::ReplaceBlockRange { container: ibis_doc_model::Container::Body, index: 0, remove: 1, blocks: inner });
        assert_eq!(result.unwrap_err(), EditError::TooDeep);
    }
}

/// A pivot table whose source range is the whole sheet (`A1:XFD1048576` in a hostile file) does not make 17,000,000,000 cells.
#[test]
fn a_pivot_source_of_the_whole_sheet_is_cut_to_the_cells() {
    use ibis_doc_model::{CellRange, Sheet};
    let sheet = Sheet::default();
    let range = CellRange { first_row: 0, first_column: 0, last_row: 1_048_575, last_column: 16_383 };
    let data = ibis_doc_model::pivot::source_data(&sheet, range);
    assert!(data.records.len() < 10);
}
