// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! データ > 重複の削除: the rows of a range repeating an earlier row in
//! the columns chosen go (`SheetCommand::RemoveDuplicates`), as Excel's
//! dialog: the range (the current region), whether its first row is a
//! heading, the columns to compare (all at first), and a message of how
//! many rows went and how many are left.
use crate::shell::chrome::SidebarPanel;
use crate::shell::editor::BaseEditor;
use gpui_kit::component::input::InputState;
use gpui_kit::*;
use ibis_doc_model::{CellRange, Command, SheetCommand, SlideId};
use crate::ext::*;

pub struct DedupePanel {
    pub range: Entity<InputState>,
    /// The columns compared, by their index in the sheet.
    pub(crate) columns: Vec<u32>,
    pub(crate) header: bool,
    /// What happened, or what is wrong.
    pub(crate) message: String,
    pub(crate) ui: std::rc::Rc<std::cell::RefCell<std::collections::BTreeMap<String, Bounds<Pixels>>>>,
    /// The table of the columns to compare (#456: the shared table).
    table:crate::shell::chrome::virtual_table::TableState,
    slide: SlideId,
}

/// A range typed as `A1:C10` (or one cell).
pub(crate) fn parse_range(text: &str) -> Option<CellRange> {
    let mut ends = text.trim().split(':');
    let a = ibis_calc::formula::parser::parse_cell(ends.next()?)?;
    let b = match ends.next() {
        Some(s) => ibis_calc::formula::parser::parse_cell(s)?,
        None => a.clone(),
    };
    if ends.next().is_some() || a.row > b.row || a.column > b.column {
        return None;
    }
    Some(CellRange { first_row: a.row, last_row: b.row, first_column: a.column, last_column: b.column })
}

/// A column's letters (`A`, `AB`).
pub(crate) fn column_name(column: u32) -> String {
    let name = ibis_doc_model::cell_name(column, 0);
    name.strip_suffix('1').unwrap_or(&name).to_string()
}

#[ibis_office_macros::editor_ext(DedupeEdit)]
impl BaseEditor {
    pub fn open_dedupe_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_cell_edit(cx);
        let Some((r, _, header)) = self.sort_selection() else { return };
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("A1:C10"));
        input.update(cx, |i, cx| {
            i.set_value(format!("{}:{}", ibis_doc_model::cell_name(r.first_column, r.first_row), ibis_doc_model::cell_name(r.last_column, r.last_row)), window, cx);
        });
        let panel = DedupePanel {
            table:Default::default(),
            range: input,
            columns: (r.first_column..=r.last_column).collect(),
            header,
            message: String::new(),
            ui: Default::default(),
            slide: self.current_slide,
        };
        let state = self.wb_mut();
        state.custom_format = None;
        state.page_setup = false;
        state.names = None;
        state.validation = None;
        state.find = None;
        state.link = None;
        state.conditional_edit = None;
        state.sort_edit = None;
        state.close_settings_keeping(crate::right_pane::ParentKept::TableDesign);
        state.panels.dedupe = Some(panel);
        self.sidebar_open = true;
        cx.notify();
    }

    fn dedupe_message(&mut self, text: String, cx: &mut Context<Self>) {
        if let Some(p) = self.wb_mut().panels.dedupe.as_mut() {
            p.message = text;
        }
        cx.notify();
    }

    /// The range typed, its columns in the sheet: the columns chosen made
    /// to fit a range changed since (all of a new one's).
    fn dedupe_range(&self, cx: &App) -> Option<CellRange> {
        let p = self.sheet_state()?.panels.dedupe.as_ref()?;
        let val = p.range.read(cx).value().to_string();
        if let Some((slide_id, r)) = super::sheet_ui::parse_reference(val.trim()).and_then(|ref_| self.resolve_reference(&ref_))
            && slide_id == self.current_slide
        {
            return Some(r);
        }
        parse_range(&val)
    }

    pub(crate) fn refresh_dedupe_range_from_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((r, _, header)) = self.sort_selection() else { return };
        let range_str = format!(
            "{}:{}",
            ibis_doc_model::cell_name(r.first_column, r.first_row),
            ibis_doc_model::cell_name(r.last_column, r.last_row)
        );
        let cur_slide = self.current_slide;
        if let Some(p) = self.wb_mut().panels.dedupe.as_mut() {
            p.range.update(cx, |i, cx| i.set_value(range_str, window, cx));
            p.columns = (r.first_column..=r.last_column).collect();
            p.header = header;
            p.slide = cur_slide;
        }
        cx.notify();
    }

    pub(crate) fn apply_dedupe_panel(&mut self, cx: &mut Context<Self>) {
        if self.protection_refuses(crate::protection::Guarded::Cells, cx) {
            return;
        }
        let Some(p) = self.sheet_state().and_then(|s| s.panels.dedupe.as_ref()) else { return };
        if p.slide != self.current_slide {
            self.dedupe_message(crate::shell::i18n::text("_xlsx.the-sheet-has-changed-reopen-it").into(), cx);
            return;
        }
        let Some(r) = self.dedupe_range(cx) else {
            self.dedupe_message(crate::shell::i18n::text("_xlsx.enter-a-valid-cell-range").into(), cx);
            return;
        };
        let (header, slide) = (p.header, p.slide);
        let columns: Vec<u32> = p.columns.iter().copied().filter(|c| (r.first_column..=r.last_column).contains(c)).collect();
        if columns.is_empty() {
            self.dedupe_message(crate::shell::i18n::text("_xlsx.select-at-least-one-column").into(), cx);
            return;
        }
        let Some((_, sheet)) = self.current_sheet() else { return };
        if header && r.first_row == r.last_row {
            self.dedupe_message(crate::shell::i18n::text("_xlsx.check-the-range-and-headers").into(), cx);
            return;
        }
        let gone = ibis_doc_model::sheet_command::duplicate_rows(sheet, r, &columns, header).len();
        let rows = (r.last_row - r.first_row + 1 - u32::from(header)) as usize;
        if gone > 0
            && let Err(error) = self.document.execute(vec![Command::Sheet(SheetCommand::RemoveDuplicates { sheet: slide, range: r, columns, header })])
        {
            self.dedupe_message(error.to_string(), cx);
            return;
        }
        self.wb_mut().last_fill = None;
        // Excel's message.
        let text = if gone == 0 {
            crate::shell::i18n::text("_xlsx.no-duplicate-values-were-found").to_string()
        } else {
            crate::shell::i18n::plural("dedupe.done", Some(gone as u64), &[("gone", &gone), ("left", &crate::shell::i18n::plural("dedupe.unique-left", Some((rows - gone) as u64), &[]))])
        };
        self.dedupe_message(text, cx);
    }

    pub fn dedupe_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let r = self.dedupe_range(cx);
        let p = self.sheet_state()?.panels.dedupe.as_ref()?;
        let mark = |id: &str, child: AnyElement| {
            let ui = p.ui.clone();
            let id = id.to_string();
            div()
                .relative()
                .child(child)
                .child(canvas(|_, _, _| {}, move |bounds, _, _, _| {
                    ui.borrow_mut().insert(id.clone(), bounds);
                }).absolute().top_0().left_0().size_full())
                .into_any_element()
        };
        let mark_action = |id: &str, action: crate::shell::chrome::ActionDefinition| {
            let ui = p.ui.clone();
            let id = id.to_string();
            action.on_bounds(move |bounds, _, _| {
                    ui.borrow_mut().insert(id.clone(), bounds);
                })
        };
        use crate::shell::chrome as chrome;
        let mut body=chrome::panel_form().h_full().min_h_0()
            .p_0().child(crate::shell::i18n::text("_shell.range"))
            .child(mark("range",super::range_field::local_range_field(&p.range,"dedupe-range",false,cx).into_any_element()))
            .child(crate::shell::chrome::checkbox_row("", [mark("header",chrome::checkbox_button("dedupe-header",crate::shell::i18n::text("fix.dedupe-edit.my-data-has-headers"),p.header,false,cx.listener(|e,_,_,cx|{if let Some(p)=e.wb_mut().panels.dedupe.as_mut(){p.header=!p.header;}cx.notify();})).into_any_element())]));
        if let Some(r)=r {
            let all=(r.first_column..=r.last_column).all(|c|p.columns.contains(&c));
            let heading=crate::shell::chrome::checkbox_row("", [chrome::checkbox_button("dedupe-all",crate::shell::i18n::text("fix.dedupe-edit.columns-compare"),all,false,cx.listener(move |e,_,_,cx|{if let Some(p)=e.wb_mut().panels.dedupe.as_mut(){p.columns=if all{vec![]}else{(r.first_column..=r.last_column).collect()};}cx.notify();}))]);
            // The shared table (#456). Its cells are check boxes (fields: no tooltip); the heading checks all of them.
            use crate::shell::chrome::virtual_table::{TableCell, TableColumn, TableRow};
            let sheet=self.current_sheet().map(|(_,s)|s);
            let names:Vec<(u32,String)>=(r.first_column..=r.last_column).map(|column|(column,sheet.filter(|_|p.header).and_then(|s|s.cell(r.first_row,column)).map(|c|c.text.clone()).filter(|t|!t.is_empty()).unwrap_or_else(||column_name(column)))).collect();
            let (count,checked,ui,editor)=(names.len(),p.columns.clone(),p.ui.clone(),cx.weak_entity());
            let build=move|range:std::ops::Range<usize>,_:&mut Window,_:&mut App|->Vec<TableRow>{
                range.filter_map(|i|names.get(i).cloned()).map(|(column,name)|{
                    let (ui,id,ed)=(ui.clone(),format!("column-{}",column_name(column)),editor.clone());
                    // ui-row-ok: a check box in a cell of the shared table (#456), put in checkbox_row below; its row is the table's row
                    let check=chrome::checkbox_button(("dedupe-column",column as usize),name,checked.contains(&column),false,move|_,_,cx|{let _=ed.update(cx,|e,cx|{if let Some(p)=e.wb_mut().panels.dedupe.as_mut(){if let Some(i)=p.columns.iter().position(|c|*c==column){p.columns.remove(i);}else{p.columns.push(column);}}cx.notify();});});
                    let cell=div().relative().child(check).child(canvas(|_,_,_|{},move|bounds,_,_,_|{ui.borrow_mut().insert(id.clone(),bounds);}).absolute().top_0().left_0().size_full());
                    TableRow::new(vec![TableCell::element(chrome::checkbox_row("",[cell.into_any_element()]))])
                }).collect()
            };
            let table=crate::shell::chrome::data_table::DataTable::virtualized("dedupe-columns",vec![TableColumn::flex("column")],vec![TableCell::element(heading.into_any_element())],p.table.clone(),count,build,cx);
            body=body.child(div().flex_1().min_h_0().child(table));
        }
        body=body.children(chrome::panel_message(&p.message));
        let panel_terminal_actions=chrome::action_bar().action(mark_action("apply", crate::shell::chrome::ActionDefinition::new("dedupe-apply", "", crate::shell::chrome::ActionButtonKind::Primary).label(crate::shell::i18n::text("fix.dedupe-edit.remove-duplicates")).on_click(cx.listener(|e,_,_,cx|e.apply_dedupe_panel(cx)))))
            .action(crate::shell::chrome::ActionDefinition::new("dedupe-close", "", crate::shell::chrome::ActionButtonKind::Normal).label(crate::shell::i18n::text("_shell.close")).on_click(cx.listener(|e,_,w,cx|e.close_dialog(w,cx))));

        Some(SidebarPanel::with_footer("fix.dedupe-edit.remove-duplicates", body.into_any_element(), panel_terminal_actions))
    }
}
