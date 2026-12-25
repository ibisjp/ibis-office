// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Excel Object Model (`Application`, `Workbooks`, `Worksheets`, `Range`, `Font`, `Interior`,
//! `Borders`, `Characters`, `ListObjects`, `ChartObjects`/`Chart`, `PivotTables`, `Shapes`,
//! `PageSetup`, `Names`, `Comments`/`CommentsThreaded`, `WorksheetFunction`, `Evaluate`,
//! `CreateObject`) hosted inside `ibis-vba-runtime` (GitHub issue #252 Phase 2).

use std::cmp::Ordering;
use std::collections::HashSet;
use std::time::SystemTime;

use ibis_calc::formula::{self, Axis};
use ibis_calc::input::{Typed, parse_imported};
use ibis_vba::{Debugger, Host, HostError, ObjectHandle, SequentialInput, Value, VbaArray};
use ibis_vba_abi::IbisVbaHostVtable;

use crate::array_list::ArrayLists;
use crate::excel_calc::{
    calc_result_to_vba, calc_to_json, eval_formula_in_workbook, find_cell_mut, format_a1,
    format_vba_arg_as_formula, get_or_insert_cell_mut, json_to_vba, parse_a1_range,
    recalculate_workbook, vba_to_json,
};
use crate::msxml::MsxmlObjects;
use crate::native_declare;
use crate::protocol::{
    CellSnapshot, CellValJson, ChartSnapshot, DefinedNameSnapshot, HostMutation, SandboxConfig,
    ShapeSnapshot, SheetSnapshot, TableSnapshot, WorkbookSnapshot,
};
use crate::sandbox::{self, SandboxObjects};
use crate::vbe_debugger::ChannelDebugger;

const MAX_HOST_OBJECTS: usize = 32_768;

/// Excel object model handle kinds allocated inside [`ExcelHost`].
#[derive(Clone, Debug)]
enum Obj {
    Application,
    Workbooks,
    Workbook(usize),
    /// `Worksheets`, or with `all` `Sheets` (the chart sheets too).
    Worksheets { wb: usize, all: bool },
    Worksheet { wb: usize, sheet: usize },
    Range { wb: usize, sheet: usize, r1: u32, c1: u32, r2: u32, c2: u32 },
    Font { wb: usize, sheet: usize, r1: u32, c1: u32, r2: u32, c2: u32 },
    Interior { wb: usize, sheet: usize, r1: u32, c1: u32, r2: u32, c2: u32 },
    Borders { wb: usize, sheet: usize, r1: u32, c1: u32, r2: u32, c2: u32 },
    Characters { wb: usize, sheet: usize, row: u32, col: u32, start: usize, len: Option<usize> },
    ListObjects { wb: usize, sheet: usize },
    ListObject { wb: usize, sheet: usize, index: usize },
    ChartObjects { wb: usize, sheet: usize },
    ChartObject { wb: usize, sheet: usize, index: usize },
    Chart { wb: usize, sheet: usize, index: usize },
    ChartTitle { wb: usize, sheet: usize, index: usize },
    PivotTables { wb: usize, sheet: usize },
    PivotTable { wb: usize, sheet: usize, index: usize },
    Shapes { wb: usize, sheet: usize },
    Shape { wb: usize, sheet: usize, index: usize },
    TextFrame { wb: usize, sheet: usize, index: usize },
    ShapeCharacters { wb: usize, sheet: usize, index: usize },
    PageSetup { wb: usize, sheet: usize },
    Names { wb: usize, sheet: Option<usize> },
    Name { wb: usize, index: usize },
    Comment { wb: usize, sheet: usize, row: u32, col: u32, threaded: bool },
    WorksheetFunction,
    /// What the macro has deleted, or what was on a sheet it deleted.
    Deleted,
}

impl Obj {
    /// The place of the sheet it is on, with its workbook.
    fn sheet_mut(&mut self) -> Option<(usize, &mut usize)> {
        match self {
            Obj::Worksheet { wb, sheet }
            | Obj::Range { wb, sheet, .. }
            | Obj::Font { wb, sheet, .. }
            | Obj::Interior { wb, sheet, .. }
            | Obj::Borders { wb, sheet, .. }
            | Obj::Characters { wb, sheet, .. }
            | Obj::ListObjects { wb, sheet }
            | Obj::ListObject { wb, sheet, .. }
            | Obj::ChartObjects { wb, sheet }
            | Obj::ChartObject { wb, sheet, .. }
            | Obj::Chart { wb, sheet, .. }
            | Obj::ChartTitle { wb, sheet, .. }
            | Obj::PivotTables { wb, sheet }
            | Obj::PivotTable { wb, sheet, .. }
            | Obj::Shapes { wb, sheet }
            | Obj::Shape { wb, sheet, .. }
            | Obj::TextFrame { wb, sheet, .. }
            | Obj::ShapeCharacters { wb, sheet, .. }
            | Obj::PageSetup { wb, sheet }
            | Obj::Names { wb, sheet: Some(sheet) }
            | Obj::Comment { wb, sheet, .. } => Some((*wb, sheet)),
            Obj::Application
            | Obj::Workbooks
            | Obj::Workbook(_)
            | Obj::Worksheets { .. }
            | Obj::Names { sheet: None, .. }
            | Obj::Name { .. }
            | Obj::WorksheetFunction
            | Obj::Deleted => None,
        }
    }

    /// Follow `count` rows or columns put in before `at` of the sheet it is on (`count` < 0: taken out from `at`), as a reference to the cells does. False
    /// when none of its cells is left.
    fn move_cells(&mut self, axis: Axis, at: u32, count: i64) -> bool {
        let (top, left, bottom, right) = match self {
            Obj::Range { r1, c1, r2, c2, .. } | Obj::Font { r1, c1, r2, c2, .. } | Obj::Interior { r1, c1, r2, c2, .. } | Obj::Borders { r1, c1, r2, c2, .. } => (r1, c1, Some(r2), Some(c2)),
            Obj::Characters { row, col, .. } | Obj::Comment { row, col, .. } => (row, col, None, None),
            _ => return true,
        };
        let corner = |row: u32, column: u32| formula::Corner { row, column, row_fixed: false, column_fixed: false };
        let end = corner(bottom.as_deref().map_or(*top, |r| *r), right.as_deref().map_or(*left, |c| *c));
        let area = formula::AreaRef { sheet: None, start: corner(*top, *left), end, whole_columns: false, whole_rows: false };
        let Some(moved) = formula::adjust_area(&area, "", "", axis, at, count) else { return false };
        (*top, *left) = (moved.start.row, moved.start.column);
        if let (Some(bottom), Some(right)) = (bottom, right) {
            (*bottom, *right) = (moved.end.row, moved.end.column);
        }
        true
    }

    /// What a macro asks of it (`name`; `set`: a property is given a value) that the editor has no command for: the change would be lost (#252).
    fn not_applied(&self, name: &str, set: bool, arguments: bool) -> Option<&'static str> {
        Some(match (self, name) {
            (Obj::ListObject { .. }, _) if set => "Changing a table",
            (Obj::Chart { .. } | Obj::ChartTitle { .. }, _) if set => "Changing a chart",
            (Obj::Shape { .. } | Obj::ShapeCharacters { .. }, _) if set => "Changing a shape",
            (Obj::PageSetup { .. }, _) if set => "Changing PageSetup",
            (Obj::Range { .. }, "formulaarray") if set => "Setting Range.FormulaArray",
            (Obj::Range { .. }, "locked") if set => "Setting Range.Locked",
            _ if set => return None,
            (Obj::ListObjects { .. }, "add") => "ListObjects.Add",
            (Obj::ChartObjects { .. }, "add") => "ChartObjects.Add",
            (Obj::Chart { .. }, "setsourcedata") => "Chart.SetSourceData",
            (Obj::PivotTable { .. }, "refreshtable") => "PivotTable.RefreshTable",
            (Obj::Shapes { .. }, "addshape" | "addtextbox") => "Adding a shape",
            (Obj::Shape { .. }, "delete") => "Shape.Delete",
            (Obj::Range { .. }, "autofilter") => "Range.AutoFilter",
            (Obj::Range { .. }, "addcommentthreaded") => "Range.AddCommentThreaded",
            (Obj::Comment { threaded: true, .. }, "delete") => "Deleting a threaded comment",
            (Obj::Comment { threaded: true, .. }, "text") if arguments => "Changing a threaded comment",
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug)]
struct RangeRect {
    wb: usize,
    sheet: usize,
    r1: u32,
    c1: u32,
    r2: u32,
    c2: u32,
}

#[derive(Clone, Debug)]
struct ClipboardRect {
    /// The first cell copied: a formula's references move by the distance from it.
    from: (u32, u32),
    rows: u32,
    cols: u32,
    cells: Vec<CellSnapshot>,
}

impl ClipboardRect {
    /// Excel fills a range that is a multiple of the copied one with copies, which is not done here yet: an error, not the first copy only (#252).
    fn ensure_pasted_once(&self, (r1, c1, r2, c2): (u32, u32, u32, u32)) -> Result<(), HostError> {
        let (rows, cols) = (r2 - r1 + 1, c2 - c1 + 1);
        if (rows, cols) != (self.rows, self.cols) && rows % self.rows == 0 && cols % self.cols == 0 {
            return Err(HostError::new(1004, "Pasting the copied cells more than once into a larger range is not supported yet"));
        }
        Ok(())
    }
}

/// Complete Excel VBA host state for a single macro execution.
pub(crate) struct ExcelHost {
    pub(crate) workbooks: Vec<WorkbookSnapshot>,
    pub(crate) active_wb: usize,
    pub(crate) sandbox_config: SandboxConfig,
    pub(crate) host_vtable: IbisVbaHostVtable,
    pub(crate) mutations: Vec<HostMutation>,
    pub(crate) sandbox_objects: SandboxObjects,
    array_lists: ArrayLists,
    msxml_objects: MsxmlObjects,
    pub(crate) debugger: Option<ChannelDebugger>,
    objects: Vec<Obj>,
    clipboard: Option<ClipboardRect>,
    screen_updating: bool,
    display_alerts: bool,
    enable_events: bool,
    calculation: i32,
    status_bar: String,
    /// The books closed by `Workbook.Close` (their places stay, so handles to the other books keep their indices; #252).
    closed: HashSet<usize>,
}

/// Where `Names.Add` has its parameter `RefersToR1C1`.
const NAMES_ADD_R1C1: usize = 9;

/// The `RefersToR1C1` of a name as `RefersTo` is kept (seen from A1).
fn name_from_r1c1(given: &str) -> Result<String, HostError> {
    let formula = ibis_calc::formula::name_from_r1c1(given.strip_prefix('=').unwrap_or(given));
    formula.map(|f| format!("={f}")).ok_or_else(|| HostError::new(1004, format!("RefersToR1C1 is not a formula of single cells and their ranges: '{given}'")))
}

impl ExcelHost {
    pub(crate) fn new(
        mut workbook: WorkbookSnapshot,
        sandbox_config: SandboxConfig,
        host_vtable: IbisVbaHostVtable,
    ) -> Self {
        if workbook.sheets.is_empty() {
            workbook.sheets.push(SheetSnapshot {
                name: "Sheet1".to_owned(),
                code_name: "Sheet1".to_owned(),
                ..SheetSnapshot::shown()
            });
        }
        if workbook.active_sheet >= workbook.sheets.len() {
            workbook.active_sheet = 0;
        }
        if workbook.read_only {
            // Mirror workbook read-only flag into sandbox config too.
        }
        let mut sb = sandbox_config;
        if sb.workbook_path.is_none() {
            sb.workbook_path = workbook.path.clone();
        }
        if workbook.read_only {
            sb.read_only = true;
        }
        Self {
            workbooks: vec![workbook],
            active_wb: 0,
            sandbox_config: sb,
            host_vtable,
            mutations: Vec::new(),
            sandbox_objects: SandboxObjects::default(),
            array_lists: ArrayLists::default(),
            msxml_objects: MsxmlObjects::default(),
            debugger: None,
            objects: Vec::new(),
            clipboard: None,
            screen_updating: true,
            display_alerts: true,
            enable_events: true,
            calculation: -4105, // xlCalculationAutomatic
            status_bar: String::new(),
            closed: HashSet::new(),
        }
    }

    fn alloc(&mut self, obj: Obj) -> Result<Value, HostError> {
        if self.objects.len() >= MAX_HOST_OBJECTS {
            return Err(HostError::new(28, "VBA host object limit exceeded"));
        }
        let handle = ObjectHandle((self.objects.len() + 1) as u64);
        self.objects.push(obj);
        Ok(Value::Object(handle))
    }

    fn get_obj(&self, handle: ObjectHandle) -> Option<Obj> {
        let idx = usize::try_from(handle.0.checked_sub(1)?).ok()?;
        self.objects.get(idx).cloned()
    }

    /// The object a call is on, refused when its sheet was deleted or not read, or when the editor could not apply the change (#252).
    fn check_call(&self, obj: &Obj, name: &str, set: bool, arguments: bool) -> Result<(), HostError> {
        if matches!(obj, Obj::Deleted) {
            return Err(HostError::new(424, "Object required: it was deleted"));
        }
        let Some((wb, &mut sheet)) = obj.clone().sheet_mut() else { return Ok(()) };
        let book = &self.workbooks[wb];
        let known = !set && matches!(obj, Obj::Worksheet { .. }) && matches!(name, "name" | "index" | "visible" | "codename");
        if let Some(s) = book.sheets.get(sheet).filter(|s| s.unread && !known) {
            return Err(HostError::new(1004, format!("The contents of the sheet '{}' cannot be read by a macro yet", s.name)));
        }
        match obj.not_applied(name, set, arguments).filter(|_| book.applied_by_editor) {
            Some(what) => Err(HostError::new(1004, format!("{what} is not supported yet by a macro"))),
            None => Ok(()),
        }
    }

    /// A hidden sheet of the editor's workbook is read only: the editor has no command for one (#252).
    fn ensure_shown(&self, wb: usize, sheet: usize) -> Result<(), HostError> {
        match self.workbooks.get(wb).filter(|b| b.applied_by_editor).and_then(|b| b.sheets.get(sheet)) {
            Some(s) if s.visible != -1 => Err(HostError::new(1004, format!("The sheet '{}' is hidden: a macro cannot change a hidden sheet yet", s.name))),
            _ => Ok(()),
        }
    }

    /// Take the sheet at `gone` out of the workbook: what the macro holds of the sheets after it follows them, and what it holds of `gone` is an error
    /// to use (#252: it was of the sheet that came into its place). The next shown sheet is active, or the one before.
    fn remove_sheet(&mut self, wb: usize, gone: usize) {
        for obj in &mut self.objects {
            let Some((of, sheet)) = obj.sheet_mut() else { continue };
            if of != wb || *sheet < gone {
                continue;
            }
            if *sheet == gone {
                *obj = Obj::Deleted;
            } else {
                *sheet -= 1;
            }
        }
        let book = &mut self.workbooks[wb];
        book.sheets.remove(gone);
        if book.active_sheet > gone {
            book.active_sheet -= 1;
        } else if book.active_sheet == gone {
            let shown = |i: &usize| book.sheets[*i].visible == -1;
            book.active_sheet = (gone..book.sheets.len()).find(shown).or_else(|| (0..gone).rev().find(shown)).unwrap_or(0);
        }
    }

    /// Put a new sheet at `at` of the workbook, active, and answer its name: what the macro holds of the sheets from there on follows them.
    fn add_sheet(&mut self, wb: usize, at: usize) -> String {
        for obj in &mut self.objects {
            if let Some((of, sheet)) = obj.sheet_mut()
                && of == wb
                && *sheet >= at
            {
                *sheet += 1;
            }
        }
        let book = &mut self.workbooks[wb];
        let mut n = book.sheets.len() + 1;
        while book.sheets.iter().any(|s| s.name.eq_ignore_ascii_case(&format!("Sheet{n}"))) {
            n += 1;
        }
        let name = format!("Sheet{n}");
        // (No code name when another sheet has that one, or when theirs are not known.)
        let taken = book.code_names_unknown || book.sheets.iter().any(|s| s.code_name.eq_ignore_ascii_case(&name));
        let code_name = if taken { String::new() } else { name.clone() };
        book.sheets.insert(at, SheetSnapshot { name: name.clone(), code_name, ..SheetSnapshot::shown() });
        book.active_sheet = at;
        name
    }

    /// The first formula of the cells of a range: what is put back as values there would lose it.
    fn has_formula(&self, wb: usize, sheet: usize, (r1, c1, r2, c2): (u32, u32, u32, u32)) -> bool {
        self.workbooks[wb].sheets[sheet].cells.iter().any(|c| (r1..=r2).contains(&c.row) && (c1..=c2).contains(&c.col) && (c.formula.is_some() || c.formula_hidden))
    }

    /// What the macro holds of the cells, the formulas and the names of the workbook after `count` rows or columns were put in before `at` of `sheet` (`count` < 0: taken out from `at`).
    fn move_references(&mut self, wb: usize, sheet: usize, axis: Axis, at: u32, count: i64) {
        for obj in &mut self.objects {
            if obj.sheet_mut().is_some_and(|(of, on)| (of, *on) == (wb, sheet)) && !obj.move_cells(axis, at, count) {
                *obj = Obj::Deleted;
            }
        }
        let target = self.sheet_name(wb, sheet);
        let book = &mut self.workbooks[wb];
        let names: Vec<String> = book.sheets.iter().map(|s| s.name.clone()).collect();
        let body = |f: &str| f.strip_prefix('=').unwrap_or(f).to_owned();
        for s in &mut book.sheets {
            for f in s.cells.iter_mut().filter_map(|c| c.formula.as_mut()) {
                *f = format!("={}", formula::adjust_references_in(&body(f), &names, &s.name, &target, axis, at, count));
            }
        }
        for n in &mut book.defined_names {
            let own = n.scope_sheet.clone().unwrap_or_default();
            n.refers_to = format!("={}", formula::adjust_name_references_in(&body(&n.refers_to), &names, &own, &target, axis, at, count));
        }
    }

    fn record(&mut self, wb: usize, mutation: HostMutation) {
        if wb == 0 {
            self.mutations.push(mutation);
        }
    }

    fn ensure_writable(
        &self,
        wb: usize,
        sheet: usize,
        r1: u32,
        c1: u32,
        r2: u32,
        c2: u32,
    ) -> Result<(), HostError> {
        self.ensure_shown(wb, sheet)?;
        let book = self
            .workbooks
            .get(wb)
            .ok_or_else(|| HostError::new(9, "Workbook index out of range"))?;
        if book.read_only {
            return Err(HostError::new(
                1004,
                "Cannot modify cells in a read-only workbook",
            ));
        }
        let sh = book
            .sheets
            .get(sheet)
            .ok_or_else(|| HostError::new(9, "Worksheet index out of range"))?;
        if sh.protected {
            // Check every cell in the target range; cells default to `locked = true`.
            for r in r1..=r2 {
                for c in c1..=c2 {
                    let locked = sh
                        .cells
                        .iter()
                        .find(|cell| cell.row == r && cell.col == c)
                        .is_none_or(|cell| cell.locked);
                    if locked {
                        return Err(HostError::new(
                            1004,
                            "The cell or chart you're trying to change is on a protected sheet",
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    fn ensure_sheet_structure_writable(&self, wb: usize, sheet: usize) -> Result<(), HostError> {
        self.ensure_shown(wb, sheet)?;
        let book = self
            .workbooks
            .get(wb)
            .ok_or_else(|| HostError::new(9, "Workbook index out of range"))?;
        if book.read_only {
            return Err(HostError::new(
                1004,
                "Cannot modify a read-only workbook",
            ));
        }
        if book.sheets.get(sheet).is_some_and(|s| s.protected) {
            return Err(HostError::new(
                1004,
                "Cannot modify protected worksheet structure",
            ));
        }
        Ok(())
    }

    fn sheet_name(&self, wb: usize, sheet: usize) -> String {
        self.workbooks
            .get(wb)
            .and_then(|b| b.sheets.get(sheet))
            .map(|s| s.name.clone())
            .unwrap_or_default()
    }

    fn resolve_sheet_index(&self, wb: usize, all: bool, arg: &Value) -> Result<usize, HostError> {
        let book = self
            .workbooks
            .get(wb)
            .ok_or_else(|| HostError::new(9, "Subscript out of range"))?;
        // Worksheets counts the hidden ones and not the chart sheets, as in Excel.
        let mut places = (0..book.sheets.len()).filter(|&i| all || !book.sheets[i].other);
        match arg {
            Value::Text(name) => places
                .find(|&i| book.sheets[i].name.eq_ignore_ascii_case(name))
                .ok_or_else(|| HostError::new(9, format!("Worksheet '{name}' not found"))),
            _ => {
                let i = value_to_i32(arg)?;
                let nth = usize::try_from(i).ok().and_then(|i| i.checked_sub(1));
                nth.and_then(|n| places.nth(n)).ok_or_else(|| HostError::new(9, "Worksheet index out of range"))
            }
        }
    }

    fn resolve_range(
        &mut self,
        wb: usize,
        default_sheet: usize,
        anchor: Option<(u32, u32)>,
        args: &[Value],
    ) -> Result<Value, HostError> {
        match args {
            [first] => {
                if let Value::Object(h) = first
                    && let Some(Obj::Range { wb: rwb, sheet, r1, c1, r2, c2 }) = self.get_obj(*h) {
                        return self.alloc(Obj::Range { wb: rwb, sheet, r1, c1, r2, c2 });
                    }
                let text = first.text();
                let trimmed = text.trim();
                // Check defined names first if not a direct A1 range.
                if let Some(parsed) = parse_a1_range(trimmed) {
                    let sheet = if let Some(ref sname) = parsed.sheet_name {
                        self.workbooks[wb]
                            .sheets
                            .iter()
                            .position(|s| s.name.eq_ignore_ascii_case(sname))
                            .ok_or_else(|| HostError::new(9, format!("Unknown sheet '{sname}'")))?
                    } else {
                        default_sheet
                    };
                    let (ar, ac) = anchor.unwrap_or((0, 0));
                    let r1 = ar.saturating_add(parsed.r1);
                    let c1 = ac.saturating_add(parsed.c1);
                    let mut r2 = ar.saturating_add(parsed.r2);
                    let mut c2 = ac.saturating_add(parsed.c2);
                    if parsed.spill
                        && let Some(cell) = self.workbooks[wb].sheets[sheet]
                            .cells
                            .iter()
                            .find(|c| c.row == r1 && c.col == c1)
                            && let Some((sr, sc)) = cell.spill_size {
                                r2 = r1 + sr.saturating_sub(1);
                                c2 = c1 + sc.saturating_sub(1);
                            }
                    return self.alloc(Obj::Range { wb, sheet, r1, c1, r2, c2 });
                }
                // Try resolving a workbook/sheet defined name.
                if let Some(dn) = self.find_defined_name(wb, default_sheet, trimmed)
                    && let Some(parsed) = parse_a1_range(&dn.refers_to) {
                        let sheet = if let Some(ref sname) = parsed.sheet_name {
                            self.workbooks[wb]
                                .sheets
                                .iter()
                                .position(|s| s.name.eq_ignore_ascii_case(sname))
                                // (Its sheet was deleted, or is another file's: not the same cells of the active sheet.)
                                .ok_or_else(|| HostError::new(1004, format!("The name '{trimmed}' refers to a sheet that is not in the workbook")))?
                        } else {
                            default_sheet
                        };
                        return self.alloc(Obj::Range {
                            wb,
                            sheet,
                            r1: parsed.r1,
                            c1: parsed.c1,
                            r2: parsed.r2,
                            c2: parsed.c2,
                        });
                    }
                Err(HostError::new(1004, format!("Invalid range reference '{trimmed}'")))
            }
            [first, second] => {
                let a = self.extract_range_coords(wb, default_sheet, anchor, first)?;
                let b = self.extract_range_coords(wb, default_sheet, anchor, second)?;
                if a.0 != b.0 {
                    return Err(HostError::new(1004, "The two cells of a Range are on different sheets"));
                }
                let r1 = a.1.min(b.1);
                let c1 = a.2.min(b.2);
                let r2 = a.3.max(b.3);
                let c2 = a.4.max(b.4);
                self.alloc(Obj::Range {
                    wb,
                    sheet: a.0,
                    r1,
                    c1,
                    r2,
                    c2,
                })
            }
            _ => Err(HostError::new(450, "Range expects 1 or 2 arguments")),
        }
    }

    fn extract_range_coords(
        &self,
        wb: usize,
        default_sheet: usize,
        anchor: Option<(u32, u32)>,
        arg: &Value,
    ) -> Result<(usize, u32, u32, u32, u32), HostError> {
        if let Value::Object(h) = arg
            && let Some(Obj::Range { wb: of, sheet, r1, c1, r2, c2 }) = self.get_obj(*h) {
                if of != wb {
                    return Err(HostError::new(1004, "A range of another workbook is not supported here yet"));
                }
                return Ok((sheet, r1, c1, r2, c2));
            }
        let text = arg.text();
        let parsed = parse_a1_range(&text)
            .ok_or_else(|| HostError::new(1004, format!("Invalid range corner '{text}'")))?;
        let sheet = if let Some(ref sname) = parsed.sheet_name {
            self.workbooks[wb]
                .sheets
                .iter()
                .position(|s| s.name.eq_ignore_ascii_case(sname))
                .ok_or_else(|| HostError::new(9, format!("Unknown sheet '{sname}'")))?
        } else {
            default_sheet
        };
        let (ar, ac) = anchor.unwrap_or((0, 0));
        Ok((
            sheet,
            ar.saturating_add(parsed.r1),
            ac.saturating_add(parsed.c1),
            ar.saturating_add(parsed.r2),
            ac.saturating_add(parsed.c2),
        ))
    }

    fn resolve_cells(
        &mut self,
        wb: usize,
        sheet: usize,
        origin: (u32, u32),
        parent_cols: Option<u32>,
        args: &[Value],
    ) -> Result<Value, HostError> {
        match args {
            [] => self.alloc(Obj::Range {
                wb,
                sheet,
                r1: origin.0,
                c1: origin.1,
                r2: 1_048_575,
                c2: 16_383,
            }),
            [idx_val] => {
                let idx = value_to_i32(idx_val)?;
                if idx < 1 {
                    return Err(HostError::new(1004, "Cells index must be >= 1"));
                }
                let cols = parent_cols.unwrap_or(16_384).max(1);
                let z = (idx - 1) as u32;
                let r = origin.0 + z / cols;
                let c = origin.1 + z % cols;
                self.alloc(Obj::Range { wb, sheet, r1: r, c1: c, r2: r, c2: c })
            }
            [row_val, col_val] => {
                let r = value_to_i32(row_val)?;
                if r < 1 {
                    return Err(HostError::new(1004, "Cells row must be >= 1"));
                }
                let c = match col_val {
                    Value::Text(letters) => crate::excel_calc::parse_col_letters(letters.trim())
                        .ok_or_else(|| HostError::new(1004, format!("Invalid column '{letters}'")))?,
                    _ => {
                        let ci = value_to_i32(col_val)?;
                        if ci < 1 {
                            return Err(HostError::new(1004, "Cells column must be >= 1"));
                        }
                        (ci - 1) as u32
                    }
                };
                let rr = origin.0 + (r - 1) as u32;
                let cc = origin.1 + c;
                self.alloc(Obj::Range { wb, sheet, r1: rr, c1: cc, r2: rr, c2: cc })
            }
            _ => Err(HostError::new(450, "Cells expects 0, 1, or 2 arguments")),
        }
    }

    fn find_defined_name(
        &self,
        wb: usize,
        sheet: usize,
        name: &str,
    ) -> Option<DefinedNameSnapshot> {
        let book = self.workbooks.get(wb)?;
        let sh_name = book.sheets.get(sheet).map(|s| s.name.as_str()).unwrap_or("");
        book.defined_names
            .iter()
            .find(|d| {
                d.name.eq_ignore_ascii_case(name)
                    && d.scope_sheet
                        .as_deref()
                        .is_some_and(|s| s.eq_ignore_ascii_case(sh_name))
            })
            .or_else(|| {
                book.defined_names
                    .iter()
                    .find(|d| d.name.eq_ignore_ascii_case(name) && d.scope_sheet.is_none())
            })
            .cloned()
    }

    /// Put `entry` into the workbook's names (in place of the one of its name and scope); its index. `refers_to` is taken as seen from A1, whatever cell is active
    /// (Excel's object model, measured: K0475), which is how a name is kept.
    fn define_name(&mut self, wb: usize, entry: DefinedNameSnapshot) -> usize {
        self.record(
            wb,
            HostMutation::SetDefinedName { name: entry.name.clone(), refers_to: entry.refers_to.clone(), scope_sheet: entry.scope_sheet.clone() },
        );
        let names = &mut self.workbooks[wb].defined_names;
        let index = names.iter().position(|d| d.name.eq_ignore_ascii_case(&entry.name) && d.scope_sheet == entry.scope_sheet);
        let index = index.unwrap_or(names.len());
        if index < names.len() {
            names[index] = entry;
        } else {
            names.push(entry);
        }
        if self.calculation != -4135 {
            recalculate_workbook(&mut self.workbooks[wb], None);
        }
        index
    }

    /// `Names` of the workbook or of a sheet, or the one name `Names(…)` asks for.
    fn names(&mut self, wb: usize, sheet: Option<usize>, arguments: &[Value]) -> Result<Option<Value>, HostError> {
        let names = self.alloc(Obj::Names { wb, sheet })?;
        match (&names, arguments.is_empty()) {
            (Value::Object(handle), false) => self.default_member(*handle, arguments),
            _ => Ok(Some(names)),
        }
    }

    /// `Evaluate`: a name alone is its range, seen from A1; anything else is calculated as in the active cell (Excel, measured: K0475).
    fn evaluate(&mut self, wb: usize, sheet: usize, expression: &str) -> Result<Value, HostError> {
        let body = expression.trim();
        let body = body.strip_prefix('=').unwrap_or(body).trim();
        if let Ok(ibis_calc::formula::Expr::Name { sheet: None, name }) = ibis_calc::formula::parse(body)
            && let Some(defined) = self.find_defined_name(wb, sheet, &name)
        {
            if parse_a1_range(&defined.refers_to).is_some() {
                return self.resolve_range(wb, sheet, None, &[Value::Text(name)]);
            }
            return calc_result_to_vba(&self.workbooks[wb], sheet, 0, 0, body);
        }
        let (row, column, _, _) = self.workbooks[wb].selection;
        calc_result_to_vba(&self.workbooks[wb], sheet, row, column, body)
    }

    /// A defined name as `RefersTo` gives it: what has no `$` is seen from the active cell (Excel, measured: K0475), though it is set as seen from A1.
    fn name_seen(&self, wb: usize, mut name: DefinedNameSnapshot) -> DefinedNameSnapshot {
        let (row, column, _, _) = self.workbooks[wb].selection;
        if let Some(formula) = name.refers_to.strip_prefix('=') {
            name.refers_to = format!("={}", ibis_calc::formula::name_shown_at(formula, (row, column)));
        }
        name
    }

    /// The terms of the system's region the `*Local` properties use (#252 R3).
    fn region(&self) -> crate::local_terms::Region {
        let text = |i: i32| self.system_worksheet_international(i).map(|v| v.text());
        let first = |i: i32, d: char| text(i).and_then(|t| t.chars().next()).unwrap_or(d);
        crate::local_terms::Region {
            list: first(5, ','),
            decimal: first(3, '.'),
            country: self.system_worksheet_international(2).and_then(|v| try_i32(&v)).unwrap_or(1),
        }
    }

    /// The text cell (`row`, `col`) shows (`Range.Text`, #252).
    fn shown_text(&self, wb: usize, sheet: usize, row: u32, col: u32) -> String {
        let book = &self.workbooks[wb];
        let sh = &book.sheets[sheet];
        let Some(cell) = sh.cells.iter().find(|c| c.row == row && c.col == col) else {
            return String::new();
        };
        // A column of no width given is the standard width in the book's standard font (`cell_text::shown`).
        let column_pt = sh.column_widths_pt.get(col as usize).copied().or(sh.default_column_width_pt);
        let font = cell.font_name.as_deref().or(book.standard_font.as_deref()).or(self.workbooks[0].standard_font.as_deref()).unwrap_or("Calibri");
        let size = cell.font_size.or(book.standard_font_size).or(self.workbooks[0].standard_font_size).unwrap_or(11.0);
        crate::cell_text::shown(
            &crate::cell_text::Cell {
                value: &cell.value,
                number_format: cell.number_format.as_deref(),
                font,
                size,
                bold: cell.bold.unwrap_or(false),
                column_pt,
                standard_font: book.standard_font.as_deref().or(self.workbooks[0].standard_font.as_deref()).unwrap_or("Calibri"),
                standard_size: book.standard_font_size.or(self.workbooks[0].standard_font_size).unwrap_or(11.0),
            },
            &self.host_vtable,
        )
    }

    fn get_cell_val(&self, wb: usize, sheet: usize, row: u32, col: u32) -> CellValJson {
        self.workbooks
            .get(wb)
            .and_then(|b| b.sheets.get(sheet))
            .and_then(|s| s.cells.iter().find(|c| c.row == row && c.col == col))
            .map(|c| c.value.clone())
            .unwrap_or(CellValJson::Empty)
    }

    fn set_cell_value_internal(
        &mut self,
        wb: usize,
        sheet: usize,
        row: u32,
        col: u32,
        val: CellValJson,
    ) {
        let sname = self.sheet_name(wb, sheet);
        {
            let sh = &mut self.workbooks[wb].sheets[sheet];
            let cell = get_or_insert_cell_mut(sh, row, col);
            cell.value = val.clone();
            cell.formula = None;
            cell.formula_hidden = false;
            cell.array_formula = false;
            cell.dynamic_array = false;
            cell.spill_size = None;
        }
        self.record(
            wb,
            HostMutation::SetCellValue {
                sheet: sname,
                row,
                col,
                value: val,
            },
        );
    }

    /// A value given to `Range.Value`: a text is read as Excel reads it there (measured, build 20625: a formula, a number, a date ... in the terms of
    /// US English whatever the system's region; a word led by a sign is text), and stays text in a cell of the text format or after an apostrophe. A
    /// cell of General takes the number format the text or the date brings. A formula given to a range is written for its first cell, `from` cells away.
    fn enter_value(&mut self, wb: usize, sheet: usize, (row, col): (u32, u32), from: (u32, u32), value: &Value) -> Result<(), HostError> {
        let format = self.workbooks[wb].sheets[sheet].cells.iter().find(|c| c.row == row && c.col == col).and_then(|c| c.number_format.clone());
        let format = format.unwrap_or_else(|| "General".to_owned());
        let (entered, brought) = match value {
            Value::Text(t) if t.is_empty() => (CellValJson::Empty, None),
            Value::Text(t) if format == "@" => (CellValJson::Text(t.strip_prefix('\'').unwrap_or(t).to_owned()), None),
            Value::Text(t) => {
                let us = ibis_calc::region::Region::named("en-US").unwrap_or_else(ibis_calc::region::Region::legacy);
                match ibis_calc::region::with_region(us, || parse_imported(t, false)) {
                    Typed::Formula(f) => {
                        formula::parse(&f).map_err(|e| HostError::new(1004, format!("The formula '={f}' cannot be read: {e}")))?;
                        let own = format!("={}", formula::shift(&f, i64::from(from.0), i64::from(from.1)));
                        self.set_cell_formula_internal(wb, sheet, row, col, &own, false);
                        return Ok(());
                    }
                    Typed::Value(v, brought) => (calc_to_json(&v), brought),
                }
            }
            Value::Date(d) if d.fract() == 0.0 => (vba_to_json(value), Some("yyyy/m/d")),
            Value::Date(d) if (0.0..1.0).contains(d) => (vba_to_json(value), Some("h:mm:ss AM/PM")),
            Value::Date(_) => (vba_to_json(value), Some("yyyy/m/d h:mm")),
            _ => (vba_to_json(value), None),
        };
        self.set_cell_value_internal(wb, sheet, row, col, entered);
        if let Some(brought) = brought.filter(|_| format.eq_ignore_ascii_case("general")) {
            self.set_number_format(wb, sheet, row, col, brought);
        }
        Ok(())
    }

    fn set_number_format(&mut self, wb: usize, sheet: usize, row: u32, col: u32, format: &str) {
        let sname = self.sheet_name(wb, sheet);
        get_or_insert_cell_mut(&mut self.workbooks[wb].sheets[sheet], row, col).number_format = Some(format.to_owned());
        self.record(
            wb,
            HostMutation::SetCellStyle {
                sheet: sname,
                row,
                col,
                bold: None,
                italic: None,
                font_name: None,
                font_size: None,
                font_color: None,
                fill_color: None,
                number_format: Some(format.to_owned()),
                border_style: None,
            },
        );
    }

    fn set_cell_formula_internal(
        &mut self,
        wb: usize,
        sheet: usize,
        row: u32,
        col: u32,
        raw: &str,
        dynamic: bool,
    ) {
        let sname = self.sheet_name(wb, sheet);
        if let Some(stripped) = raw.trim().strip_prefix('=') {
            let formula = format!("={stripped}");
            {
                let sh = &mut self.workbooks[wb].sheets[sheet];
                let cell = get_or_insert_cell_mut(sh, row, col);
                cell.formula = Some(formula.clone());
                cell.formula_hidden = false;
                cell.dynamic_array = dynamic;
                cell.array_formula = false;
            }
            self.record(
                wb,
                HostMutation::SetCellFormula {
                    sheet: sname,
                    row,
                    col,
                    formula,
                    array_range: None,
                    dynamic_array: dynamic,
                },
            );
            if self.calculation != -4135 {
                recalculate_workbook(&mut self.workbooks[wb], None);
            }
        } else {
            // Non-formula string assigned to `.Formula` stores as literal value (Excel parity!).
            let val = if raw.is_empty() {
                CellValJson::Empty
            } else if let Ok(num) = raw.trim().parse::<f64>() {
                CellValJson::Number(num)
            } else if raw.eq_ignore_ascii_case("true") {
                CellValJson::Bool(true)
            } else if raw.eq_ignore_ascii_case("false") {
                CellValJson::Bool(false)
            } else {
                CellValJson::Text(raw.to_owned())
            };
            self.set_cell_value_internal(wb, sheet, row, col, val);
        }
    }

    fn create_object(&mut self, args: &[Value]) -> Result<Value, HostError> {
        let [prog_id_val, ..] = args else {
            return Err(HostError::new(450, "CreateObject requires a ProgID"));
        };
        let prog_id = prog_id_val.text();
        let lower = prog_id.trim().to_ascii_lowercase();
        match lower.as_str() {
            "scripting.filesystemobject" => Ok(self.sandbox_objects.create_fso()),
            "system.collections.arraylist" => self.array_lists.create(),
            "adodb.connection" => self.sandbox_objects.create_adodb_connection(),
            "adodb.recordset" => self.sandbox_objects.create_adodb_recordset(),
            "msxml2.domdocument.6.0" => self.msxml_objects.create_dom_document(),
            "msxml2.mxnamespacemanager.6.0" => self.msxml_objects.create_namespace_manager(),
            // Explicitly reject dangerous COM / network / shell / CLR ProgIDs (T22, T25).
            _ => Err(HostError::new(
                429,
                format!("ActiveX component can't create object '{prog_id}'"),
            )),
        }
    }

    fn eval_worksheet_function(&self, name: &str, args: &[Value]) -> Result<Value, HostError> {
        // Never allow network-fetching worksheet functions in VBA (T25).
        if name.eq_ignore_ascii_case("webservice") {
            return Err(HostError::new(
                70,
                "Permission denied: WorksheetFunction.WebService is blocked (zero network policy)",
            ));
        }
        let wb = &self.workbooks[self.active_wb];
        let range_fmt = |h: ObjectHandle| -> Option<String> {
            match self.get_obj(h)? {
                Obj::Range { sheet, r1, c1, r2, c2, .. } => {
                    let sh_name = wb.sheets.get(sheet)?.name.as_str();
                    let quoted = if sh_name.contains([' ', '!', '\'']) {
                        format!("'{}'", sh_name.replace('\'', "''"))
                    } else {
                        sh_name.to_owned()
                    };
                    if r1 == r2 && c1 == c2 {
                        Some(format!("{quoted}!{}", format_a1(r1, c1, false, false)))
                    } else {
                        Some(format!(
                            "{quoted}!{}:{}",
                            format_a1(r1, c1, false, false),
                            format_a1(r2, c2, false, false)
                        ))
                    }
                }
                _ => None,
            }
        };
        // Convert VBA underscore names like `StDev_S` -> `STDEV.S`, `Rank_Eq` -> `RANK.EQ`.
        let excel_fn = normalize_wsf_name(name);
        // limit-ok: VBA argument count is bounded by call arity
        let mut arg_parts = Vec::with_capacity(args.len());
        for a in args {
            arg_parts.push(format_vba_arg_as_formula(a, &range_fmt)?);
        }
        let formula = format!("{excel_fn}({})", arg_parts.join(","));
        let res = calc_result_to_vba(wb, wb.active_sheet, 0, 0, &formula)?;
        if let Value::Error(code) = res {
            return Err(HostError::new(
                1004,
                format!("Unable to get the {excel_fn} property of the WorksheetFunction class (error {code})"),
            ));
        }
        Ok(res)
    }

    /// `Workbooks.Open` (`text` false) or `Workbooks.OpenText` of a text file (#252, `text_open.rs`): the file is read in the sandbox's folder,
    /// and the book it makes is added and active. A file that is not there, or a code page Excel refuses, is error 1004 and adds no book.
    fn open_text_file(&mut self, text: bool, args: &[Value]) -> Result<Option<Value>, HostError> {
        use crate::text_open::{Split, TextImport, open_coding, open_text_coding};
        let given = |i: usize| args.get(i).filter(|v| !matches!(v, Value::Missing | Value::Empty));
        let int = |i: usize| -> Result<Option<i32>, HostError> { given(i).map(value_to_i32).transpose() };
        let flag = |i: usize| given(i).is_some_and(value_truthy);
        let one_char = |i: usize| given(i).map(Value::text).and_then(|t| t.chars().next());
        let Some(file) = given(0).map(Value::text) else {
            return Err(HostError::new(450, "Workbooks.Open needs a file name"));
        };
        // Any file, as Excel opens it (12-23 user decision: no sandbox for Workbooks.Open/OpenText; a macro runs only when the user enabled
        // it). A relative name is the workbook's folder's.
        let path = {
            let p = std::path::PathBuf::from(&file);
            match self.sandbox_config.workbook_path.as_deref().map(std::path::Path::new).and_then(std::path::Path::parent) {
                Some(dir) if p.is_relative() => dir.join(p),
                _ => p,
            }
        };
        let extension = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        // A workbook file is not read here (the DLL has no reader of the book formats): error 1004, not its bytes as text.
        let not_text = || HostError::new(1004, format!("Workbooks.Open of '{file}': only text files are opened by a macro"));
        if self.sandbox_config.book_extensions.contains(&extension) {
            return Err(not_text());
        }
        let csv = self.sandbox_config.comma_extensions.contains(&extension);
        let ansi = self.ansi_code_page();
        let import = if text {
            // OpenText(FileName, Origin, StartRow, DataType, TextQualifier, ConsecutiveDelimiter, Tab, Semicolon, Comma, Space, Other, OtherChar,
            // FieldInfo, TextVisualLayout, DecimalSeparator, ThousandsSeparator, TrailingMinusNumbers, Local). A .csv is read as Excel reads it
            // from File > Open (comma, from its first line) whatever the delimiters and StartRow (Excel's answers); the Origin still counts.
            let coding = match (open_text_coding(int(1)?, ansi)?, int(1)?) {
                // A .csv with an Origin other than the system's code page by number is read byte by byte (`Coding::ByteByByte`).
                (crate::text_open::Coding::CodePage(page), Some(origin)) if csv && origin != i32::from(ansi) => {
                    crate::text_open::Coding::ByteByByte(page)
                }
                (coding, _) => coding,
            };
            let quote = match int(4)? {
                Some(-4142) => None,
                Some(2) => Some('\''),
                _ => Some('"'),
            };
            let (split, start_row) = if csv {
                (Split::comma(), 1)
            } else {
                let split = Split {
                    tab: flag(6),
                    semicolon: flag(7),
                    comma: flag(8),
                    space: flag(9),
                    other: if flag(10) { one_char(11) } else { None },
                    consecutive: flag(5),
                    quote,
                };
                (split, int(2)?.unwrap_or(1).max(1) as usize)
            };
            TextImport { coding, split, start_row, decimal: one_char(14), thousands: one_char(15) }
        } else {
            // Open(FileName, UpdateLinks, ReadOnly, Format, Password, WriteResPassword, IgnoreReadOnlyRecommended, Origin, Delimiter, ...):
            // a .csv is comma delimited whatever it holds; another text file is tab delimited.
            let coding = open_coding(int(7)?, ansi)?;
            let split = if csv { Split::comma() } else { Split { tab: true, quote: Some('"'), ..Split::default() } };
            TextImport { coding, split, start_row: 1, decimal: None, thousands: None }
        };
        let bytes = std::fs::read(&path).map_err(|e| HostError::new(1004, format!("'{file}' could not be found: {e}")))?;
        // A book by its first bytes (the zip of OOXML and OpenDocument, the compound file of .xls), whatever its name is.
        if bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) {
            return Err(not_text());
        }
        let mut book = crate::text_open::text_workbook(&path, &bytes, &import, ansi)?;
        // A book opened from a text file is in the application's standard font, its columns of the standard width in it (Excel's new book).
        book.standard_font = self.workbooks[0].application_standard_font.clone();
        book.standard_font_size = self.workbooks[0].application_standard_font_size;
        let idx = self.workbooks.len();
        self.workbooks.push(book);
        self.active_wb = idx;
        Ok(Some(self.alloc(Obj::Workbook(idx))?))
    }

    fn range_member(
        &mut self,
        rect: RangeRect,
        name: &str,
        args: &[Value],
    ) -> Result<Option<Value>, HostError> {
        let RangeRect { wb, sheet, r1, c1, r2, c2 } = rect;
        match name {
            "value" | "value2" => {
                if r1 == r2 && c1 == c2 {
                    return Ok(Some(json_to_vba(&self.get_cell_val(wb, sheet, r1, c1))));
                }
                let rows = (r2 - r1 + 1) as usize;
                let cols = (c2 - c1 + 1) as usize;
                if rows.saturating_mul(cols) > 65_536 {
                    return Err(HostError::new(7, "Range.Value exceeds VBA array limit"));
                }
                let mut vals = Vec::with_capacity(rows * cols);
                for r in r1..=r2 {
                    for c in c1..=c2 {
                        vals.push(json_to_vba(&self.get_cell_val(wb, sheet, r, c)));
                    }
                }
                let arr = VbaArray::matrix(rows as i32, cols as i32, vals)
                    .ok_or_else(|| HostError::new(7, "Range.Value array creation failed"))?;
                Ok(Some(Value::Array(Box::new(arr))))
            }
            "text" => {
                // The text the cell shows (#252, `cell_text.rs`); of more than one cell, the one text they all show, or Null.
                let mut shown: Option<String> = None;
                for r in r1..=r2 {
                    for c in c1..=c2 {
                        let t = self.shown_text(wb, sheet, r, c);
                        match &shown {
                            None => shown = Some(t),
                            Some(s) if *s == t => {}
                            Some(_) => return Ok(Some(Value::Null)),
                        }
                        if (r - r1 + 1) * (c - c1 + 1) > 65_536 {
                            break;
                        }
                    }
                }
                Ok(Some(Value::Text(shown.unwrap_or_default())))
            }
            "formula" | "formula2" | "formulaarray" | "formulalocal" | "formular1c1local" => {
                if name != "formulaarray" && (r1, c1) != (r2, c2) {
                    return Err(HostError::new(1004, "Reading the formulas of more than one cell at once is not supported yet"));
                }
                let cell = self.workbooks[wb].sheets[sheet]
                    .cells
                    .iter()
                    .find(|c| c.row == r1 && c.col == c1);
                if let Some(f) = cell.and_then(|c| c.formula.as_deref()) {
                    // The *Local ones in the region's terms (#252 R3); FormulaR1C1Local with R1C1 references.
                    let f = match name {
                        "formulalocal" => crate::local_terms::formula_local(f, &self.region()),
                        "formular1c1local" => crate::local_terms::formula_local(&crate::local_terms::a1_to_r1c1(f, r1, c1), &self.region()),
                        _ => f.to_owned(),
                    };
                    return Ok(Some(Value::Text(f)));
                }
                let v = cell.map(|c| json_to_vba(&c.value).text()).unwrap_or_default();
                Ok(Some(Value::Text(v)))
            }
            "hasformula" => {
                let has = self.workbooks[wb].sheets[sheet]
                    .cells
                    .iter()
                    .find(|c| c.row == r1 && c.col == c1)
                    .is_some_and(|c| c.formula.is_some());
                Ok(Some(Value::Boolean(has)))
            }
            "hasarray" => {
                let has = self.workbooks[wb].sheets[sheet]
                    .cells
                    .iter()
                    .find(|c| c.row == r1 && c.col == c1)
                    .is_some_and(|c| c.array_formula);
                Ok(Some(Value::Boolean(has)))
            }
            "hasspill" => {
                let has = self.workbooks[wb].sheets[sheet]
                    .cells
                    .iter()
                    .find(|c| c.row == r1 && c.col == c1)
                    .is_some_and(|c| c.spill_size.is_some());
                Ok(Some(Value::Boolean(has)))
            }
            "spillingtorange" => {
                let spill = self.workbooks[wb].sheets[sheet]
                    .cells
                    .iter()
                    .find(|c| c.row == r1 && c.col == c1)
                    .and_then(|c| c.spill_size);
                let Some((sr, sc)) = spill else {
                    return Err(HostError::new(1004, "Cell does not have a spill range"));
                };
                Ok(Some(self.alloc(Obj::Range {
                    wb,
                    sheet,
                    r1,
                    c1,
                    r2: r1 + sr.saturating_sub(1),
                    c2: c1 + sc.saturating_sub(1),
                })?))
            }
            "numberformat" | "numberformatlocal" => {
                let fmt = self.workbooks[wb].sheets[sheet]
                    .cells
                    .iter()
                    .find(|c| c.row == r1 && c.col == c1)
                    .and_then(|c| c.number_format.clone())
                    .unwrap_or_else(|| "General".to_owned());
                let fmt = if name == "numberformatlocal" { crate::local_terms::number_format_local(&fmt, &self.region()) } else { fmt };
                Ok(Some(Value::Text(fmt)))
            }
            "row" => Ok(Some(Value::Long((r1 + 1) as i32))),
            "column" => Ok(Some(Value::Long((c1 + 1) as i32))),
            "count" | "countlarge" => {
                let n = i64::from(r2 - r1 + 1) * i64::from(c2 - c1 + 1);
                Ok(Some(Value::Long(n.min(i32::MAX as i64) as i32)))
            }
            "address" => {
                let row_abs = args.first().is_none_or(value_truthy_default_true);
                let col_abs = args.get(1).is_none_or(value_truthy_default_true);
                let a = if r1 == r2 && c1 == c2 {
                    format_a1(r1, c1, row_abs, col_abs)
                } else {
                    format!(
                        "{}:{}",
                        format_a1(r1, c1, row_abs, col_abs),
                        format_a1(r2, c2, row_abs, col_abs)
                    )
                };
                Ok(Some(Value::Text(a)))
            }
            "offset" => {
                let dr = args.first().and_then(try_i32).unwrap_or(0);
                let dc = args.get(1).and_then(try_i32).unwrap_or(0);
                let nr1 = i64::from(r1) + i64::from(dr);
                let nc1 = i64::from(c1) + i64::from(dc);
                let nr2 = i64::from(r2) + i64::from(dr);
                let nc2 = i64::from(c2) + i64::from(dc);
                if nr1 < 0 || nc1 < 0 || nr2 >= 1_048_576 || nc2 >= 16_384 {
                    return Err(HostError::new(1004, "Range.Offset out of bounds"));
                }
                Ok(Some(self.alloc(Obj::Range {
                    wb,
                    sheet,
                    r1: nr1 as u32,
                    c1: nc1 as u32,
                    r2: nr2 as u32,
                    c2: nc2 as u32,
                })?))
            }
            "resize" => {
                let rows = args
                    .first()
                    .and_then(try_i32)
                    .unwrap_or((r2 - r1 + 1) as i32);
                let cols = args
                    .get(1)
                    .and_then(try_i32)
                    .unwrap_or((c2 - c1 + 1) as i32);
                if rows < 1 || cols < 1 {
                    return Err(HostError::new(1004, "Range.Resize dimensions must be >= 1"));
                }
                Ok(Some(self.alloc(Obj::Range {
                    wb,
                    sheet,
                    r1,
                    c1,
                    r2: r1 + (rows - 1) as u32,
                    c2: c1 + (cols - 1) as u32,
                })?))
            }
            "range" => Ok(Some(self.resolve_range(wb, sheet, Some((r1, c1)), args)?)),
            "cells" | "item" => Ok(Some(self.resolve_cells(
                wb,
                sheet,
                (r1, c1),
                Some(c2 - c1 + 1),
                args,
            )?)),
            "rows" => {
                if let Some(idx_val) = args.first().filter(|v| !matches!(v, Value::Missing)) {
                    let i = value_to_i32(idx_val)?;
                    if i < 1 {
                        return Err(HostError::new(1004, "Rows index must be >= 1"));
                    }
                    let rr = r1 + (i - 1) as u32;
                    return Ok(Some(self.alloc(Obj::Range { wb, sheet, r1: rr, c1, r2: rr, c2 })?));
                }
                Ok(Some(self.alloc(Obj::Range { wb, sheet, r1, c1, r2, c2 })?))
            }
            "columns" => {
                if let Some(idx_val) = args.first().filter(|v| !matches!(v, Value::Missing)) {
                    let i = value_to_i32(idx_val)?;
                    if i < 1 {
                        return Err(HostError::new(1004, "Columns index must be >= 1"));
                    }
                    let cc = c1 + (i - 1) as u32;
                    return Ok(Some(self.alloc(Obj::Range { wb, sheet, r1, c1: cc, r2, c2: cc })?));
                }
                Ok(Some(self.alloc(Obj::Range { wb, sheet, r1, c1, r2, c2 })?))
            }
            "entirerow" => Ok(Some(self.alloc(Obj::Range {
                wb,
                sheet,
                r1,
                c1: 0,
                r2,
                c2: 16_383,
            })?)),
            "entirecolumn" => Ok(Some(self.alloc(Obj::Range {
                wb,
                sheet,
                r1: 0,
                c1,
                r2: 1_048_575,
                c2,
            })?)),
            "end" => {
                let dir = args.first().and_then(try_i32).unwrap_or(-4121);
                let (er, ec) = self.range_end(wb, sheet, r1, c1, dir);
                Ok(Some(self.alloc(Obj::Range { wb, sheet, r1: er, c1: ec, r2: er, c2: ec })?))
            }
            "currentregion" => {
                let (cr1, cc1, cr2, cc2) = self.current_region(wb, sheet, r1, c1);
                Ok(Some(self.alloc(Obj::Range {
                    wb,
                    sheet,
                    r1: cr1,
                    c1: cc1,
                    r2: cr2,
                    c2: cc2,
                })?))
            }
            "font" => Ok(Some(self.alloc(Obj::Font { wb, sheet, r1, c1, r2, c2 })?)),
            "interior" => Ok(Some(self.alloc(Obj::Interior { wb, sheet, r1, c1, r2, c2 })?)),
            "borders" => Ok(Some(self.alloc(Obj::Borders { wb, sheet, r1, c1, r2, c2 })?)),
            "characters" => {
                let start = args.first().and_then(try_i32).unwrap_or(1).max(1) as usize;
                let len = args.get(1).and_then(try_i32).map(|n| n.max(0) as usize);
                Ok(Some(self.alloc(Obj::Characters {
                    wb,
                    sheet,
                    row: r1,
                    col: c1,
                    start,
                    len,
                })?))
            }
            "locked" => {
                let locked = self.workbooks[wb].sheets[sheet]
                    .cells
                    .iter()
                    .find(|c| c.row == r1 && c.col == c1)
                    .is_none_or(|c| c.locked);
                Ok(Some(Value::Boolean(locked)))
            }
            "hidden" => {
                let hidden = self.workbooks[wb].sheets[sheet].hidden_rows.contains(&r1);
                Ok(Some(Value::Boolean(hidden)))
            }
            "mergecells" => {
                let merged = self.workbooks[wb].sheets[sheet]
                    .merged
                    .iter()
                    .any(|&(mr1, mc1, mr2, mc2)| r1 >= mr1 && r1 <= mr2 && c1 >= mc1 && c1 <= mc2);
                Ok(Some(Value::Boolean(merged)))
            }
            "merge" => {
                self.ensure_writable(wb, sheet, r1, c1, r2, c2)?;
                let sname = self.sheet_name(wb, sheet);
                let rect = (r1, c1, r2, c2);
                if !self.workbooks[wb].sheets[sheet].merged.contains(&rect) {
                    self.workbooks[wb].sheets[sheet].merged.push(rect);
                }
                self.record(wb, HostMutation::MergeCells { sheet: sname, r1, c1, r2, c2 });
                Ok(Some(Value::Empty))
            }
            "unmerge" => {
                self.ensure_writable(wb, sheet, r1, c1, r2, c2)?;
                let sname = self.sheet_name(wb, sheet);
                self.workbooks[wb].sheets[sheet]
                    .merged
                    .retain(|&(mr1, mc1, mr2, mc2)| mr2 < r1 || mr1 > r2 || mc2 < c1 || mc1 > c2);
                self.record(wb, HostMutation::UnmergeCells { sheet: sname, r1, c1, r2, c2 });
                Ok(Some(Value::Empty))
            }
            "clear" | "clearcontents" | "clearformats" => {
                self.ensure_writable(wb, sheet, r1, c1, r2, c2)?;
                let contents = name != "clearformats";
                let formats = name != "clearcontents";
                let sname = self.sheet_name(wb, sheet);
                for cell in &mut self.workbooks[wb].sheets[sheet].cells {
                    if cell.row >= r1 && cell.row <= r2 && cell.col >= c1 && cell.col <= c2 {
                        if contents {
                            cell.value = CellValJson::Empty;
                            cell.formula = None;
                            cell.formula_hidden = false;
                            cell.array_formula = false;
                            cell.dynamic_array = false;
                            cell.spill_size = None;
                        }
                        if formats {
                            cell.bold = None;
                            cell.italic = None;
                            cell.font_name = None;
                            cell.font_size = None;
                            cell.font_color = None;
                            cell.fill_color = None;
                            cell.number_format = None;
                            cell.border_style = None;
                        }
                    }
                }
                self.record(
                    wb,
                    HostMutation::ClearCells { sheet: sname, r1, c1, r2, c2, contents, formats },
                );
                Ok(Some(Value::Empty))
            }
            "copy" => {
                let rect = self.snapshot_rect(wb, sheet, r1, c1, r2, c2);
                if let Some(dest_arg) = args.first().filter(|v| !matches!(v, Value::Missing)) {
                    let (ds, dr1, dc1, dr2, dc2) =
                        self.extract_range_coords(wb, sheet, None, dest_arg)?;
                    rect.ensure_pasted_once((dr1, dc1, dr2, dc2))?;
                    self.paste_rect(wb, ds, dr1, dc1, &rect, -4104)?;
                } else {
                    self.clipboard = Some(rect);
                }
                Ok(Some(Value::Empty))
            }
            "pastespecial" => {
                let paste = match args.first().filter(|v| !matches!(v, Value::Missing)) {
                    Some(v) => value_to_i32(v)?,
                    None => -4104,
                };
                if !matches!(paste, -4104 | -4163 | -4122) || args.iter().skip(1).any(|v| !matches!(v, Value::Missing)) {
                    return Err(HostError::new(1004, "Range.PasteSpecial supports xlPasteAll, xlPasteValues and xlPasteFormats only, with no other argument"));
                }
                let Some(rect) = self.clipboard.clone() else {
                    return Err(HostError::new(1004, "Clipboard is empty"));
                };
                rect.ensure_pasted_once((r1, c1, r2, c2))?;
                self.paste_rect(wb, sheet, r1, c1, &rect, paste)?;
                Ok(Some(Value::Empty))
            }
            "insert" => {
                self.ensure_sheet_structure_writable(wb, sheet)?;
                let is_whole_row = whole_rows("Insert", (r1, c1, r2, c2))?;
                let sname = self.sheet_name(wb, sheet);
                if is_whole_row {
                    let count = r2 - r1 + 1;
                    for cell in &mut self.workbooks[wb].sheets[sheet].cells {
                        if cell.row >= r1 {
                            cell.row += count;
                        }
                    }
                    self.move_references(wb, sheet, Axis::Rows, r1, i64::from(count));
                    self.record(wb, HostMutation::InsertRows { sheet: sname, row: r1, count });
                } else {
                    let count = c2 - c1 + 1;
                    for cell in &mut self.workbooks[wb].sheets[sheet].cells {
                        if cell.col >= c1 {
                            cell.col += count;
                        }
                    }
                    self.move_references(wb, sheet, Axis::Columns, c1, i64::from(count));
                    self.record(wb, HostMutation::InsertCols { sheet: sname, col: c1, count });
                }
                Ok(Some(Value::Empty))
            }
            "delete" => {
                self.ensure_sheet_structure_writable(wb, sheet)?;
                let is_whole_row = whole_rows("Delete", (r1, c1, r2, c2))?;
                let sname = self.sheet_name(wb, sheet);
                if is_whole_row {
                    let count = r2 - r1 + 1;
                    self.workbooks[wb].sheets[sheet]
                        .cells
                        .retain(|c| c.row < r1 || c.row > r2);
                    for cell in &mut self.workbooks[wb].sheets[sheet].cells {
                        if cell.row > r2 {
                            cell.row -= count;
                        }
                    }
                    self.move_references(wb, sheet, Axis::Rows, r1, -i64::from(count));
                    self.record(wb, HostMutation::DeleteRows { sheet: sname, row: r1, count });
                } else {
                    let count = c2 - c1 + 1;
                    self.workbooks[wb].sheets[sheet]
                        .cells
                        .retain(|c| c.col < c1 || c.col > c2);
                    for cell in &mut self.workbooks[wb].sheets[sheet].cells {
                        if cell.col > c2 {
                            cell.col -= count;
                        }
                    }
                    self.move_references(wb, sheet, Axis::Columns, c1, -i64::from(count));
                    self.record(wb, HostMutation::DeleteCols { sheet: sname, col: c1, count });
                }
                Ok(Some(Value::Empty))
            }
            "find" => self.range_find(RangeRect { wb, sheet, r1, c1, r2, c2 }, args),
            "replace" => self.range_replace(RangeRect { wb, sheet, r1, c1, r2, c2 }, args),
            "sort" => self.range_sort(RangeRect { wb, sheet, r1, c1, r2, c2 }, args),
            "autofill" => self.range_autofill(RangeRect { wb, sheet, r1, c1, r2, c2 }, args),
            "removeduplicates" => self.range_remove_duplicates(RangeRect { wb, sheet, r1, c1, r2, c2 }, args),
            "autofilter" => self.range_autofilter(RangeRect { wb, sheet, r1, c1, r2, c2 }, args),
            "calculate" => {
                recalculate_workbook(&mut self.workbooks[wb], Some(sheet));
                Ok(Some(Value::Empty))
            }
            "select" | "activate" => {
                self.ensure_shown(wb, sheet)?;
                self.workbooks[wb].active_sheet = sheet;
                self.workbooks[wb].selection = (r1, c1, r2, c2);
                Ok(Some(Value::Empty))
            }
            "autofit" => Ok(Some(Value::Empty)),
            "addcomment" | "addcommentthreaded" => {
                self.ensure_writable(wb, sheet, r1, c1, r1, c1)?;
                let threaded = name == "addcommentthreaded";
                let txt = args.first().map(|v| v.text()).unwrap_or_default();
                let sname = self.sheet_name(wb, sheet);
                {
                    let cell = get_or_insert_cell_mut(&mut self.workbooks[wb].sheets[sheet], r1, c1);
                    if threaded {
                        cell.threaded_comment = Some(txt.clone());
                    } else {
                        cell.comment = Some(txt.clone());
                    }
                }
                self.record(
                    wb,
                    HostMutation::SetComment {
                        sheet: sname,
                        row: r1,
                        col: c1,
                        text: Some(txt),
                        threaded,
                    },
                );
                Ok(Some(self.alloc(Obj::Comment {
                    wb,
                    sheet,
                    row: r1,
                    col: c1,
                    threaded,
                })?))
            }
            "comment" => {
                let has = self.workbooks[wb].sheets[sheet]
                    .cells
                    .iter()
                    .find(|c| c.row == r1 && c.col == c1)
                    .is_some_and(|c| c.comment.is_some());
                if has {
                    Ok(Some(self.alloc(Obj::Comment {
                        wb,
                        sheet,
                        row: r1,
                        col: c1,
                        threaded: false,
                    })?))
                } else {
                    Ok(Some(Value::Nothing))
                }
            }
            "commentthreaded" => {
                let has = self.workbooks[wb].sheets[sheet]
                    .cells
                    .iter()
                    .find(|c| c.row == r1 && c.col == c1)
                    .is_some_and(|c| c.threaded_comment.is_some());
                if has {
                    Ok(Some(self.alloc(Obj::Comment {
                        wb,
                        sheet,
                        row: r1,
                        col: c1,
                        threaded: true,
                    })?))
                } else {
                    Ok(Some(Value::Nothing))
                }
            }
            "worksheet" | "parent" => Ok(Some(self.alloc(Obj::Worksheet { wb, sheet })?)),
            _ => Err(HostError::new(
                438,
                format!("Range does not support member '{name}'"),
            )),
        }
    }

    fn set_range_member(
        &mut self,
        rect: RangeRect,
        name: &str,
        value: Value,
    ) -> Result<(), HostError> {
        let RangeRect { wb, sheet, r1, c1, r2, c2 } = rect;
        match name {
            "value" | "value2" => {
                self.ensure_writable(wb, sheet, r1, c1, r2, c2)?;
                if let Value::Array(arr) = &value {
                    let bounds = arr.bounds();
                    if bounds.len() == 2 {
                        let (r_lo, r_hi) = bounds[0];
                        let (c_lo, c_hi) = bounds[1];
                        for r in r1..=r2 {
                            for c in c1..=c2 {
                                let ar = r_lo + (r - r1) as i32;
                                let ac = c_lo + (c - c1) as i32;
                                let v = if ar <= r_hi && ac <= c_hi {
                                    arr.value_at(&[ar, ac]).unwrap_or(Value::Empty)
                                } else {
                                    Value::Error(2042)
                                };
                                self.enter_value(wb, sheet, (r, c), (0, 0), &v)?;
                            }
                        }
                    } else if bounds.len() == 1 {
                        let (lo, hi) = bounds[0];
                        for r in r1..=r2 {
                            for c in c1..=c2 {
                                let ac = lo + (c - c1) as i32;
                                let v = if ac <= hi {
                                    arr.value_at(&[ac]).unwrap_or(Value::Empty)
                                } else {
                                    Value::Error(2042)
                                };
                                self.enter_value(wb, sheet, (r, c), (0, 0), &v)?;
                            }
                        }
                    }
                } else {
                    for r in r1..=r2 {
                        for c in c1..=c2 {
                            self.enter_value(wb, sheet, (r, c), (r - r1, c - c1), &value)?;
                        }
                    }
                }
                if self.calculation != -4135 {
                    recalculate_workbook(&mut self.workbooks[wb], None);
                }
                Ok(())
            }
            "formula" | "formula2" | "formulalocal" => {
                self.ensure_writable(wb, sheet, r1, c1, r2, c2)?;
                if matches!(value, Value::Array(_)) {
                    return Err(HostError::new(1004, "Setting the formulas of a range from an array is not supported yet"));
                }
                let dynamic = name == "formula2";
                let raw = value.text();
                // FormulaLocal is written in the region's terms (#252 R3): a separator not the region's is error 1004.
                let raw = if name == "formulalocal" && raw.trim_start().starts_with('=') { crate::local_terms::formula_from_local(&raw, &self.region())? } else { raw };
                for r in r1..=r2 {
                    for c in c1..=c2 {
                        // Written for the first cell: its references move with each cell, as in Excel.
                        let own = match raw.trim().strip_prefix('=') {
                            Some(f) if (r, c) != (r1, c1) => format!("={}", formula::shift(f, i64::from(r - r1), i64::from(c - c1))),
                            _ => raw.clone(),
                        };
                        self.set_cell_formula_internal(wb, sheet, r, c, &own, dynamic);
                    }
                }
                Ok(())
            }
            "formulaarray" => {
                self.ensure_writable(wb, sheet, r1, c1, r2, c2)?;
                let raw = value.text();
                let sname = self.sheet_name(wb, sheet);
                let formula = if raw.trim().starts_with('=') {
                    raw.trim().to_owned()
                } else {
                    format!("={}", raw.trim())
                };
                // Evaluate as array across the target range (r1..=r2, c1..=c2).
                let eval_res =
                    eval_formula_in_workbook(&self.workbooks[wb], sheet, r1, c1, &formula, true);
                let (scalar, arr_opt) = eval_res.unwrap_or((ibis_calc::CellValue::Empty, None));
                for r in r1..=r2 {
                    for c in c1..=c2 {
                        let dr = r - r1;
                        let dc = c - c1;
                        let val = if let Some((ar, ac, ref flat)) = arr_opt {
                            let rr = if ar == 1 { 0 } else { dr };
                            let cc = if ac == 1 { 0 } else { dc };
                            if rr < ar && cc < ac {
                                calc_to_json(&flat[(rr * ac + cc) as usize])
                            } else {
                                CellValJson::Error("#N/A".to_owned())
                            }
                        } else {
                            calc_to_json(&scalar)
                        };
                        let sh = &mut self.workbooks[wb].sheets[sheet];
                        let cell = get_or_insert_cell_mut(sh, r, c);
                        cell.formula = Some(formula.clone());
                        cell.array_formula = true;
                        cell.value = val;
                    }
                }
                self.record(
                    wb,
                    HostMutation::SetCellFormula {
                        sheet: sname,
                        row: r1,
                        col: c1,
                        formula,
                        array_range: Some((r1, c1, r2, c2)),
                        dynamic_array: false,
                    },
                );
                Ok(())
            }
            "numberformat" | "numberformatlocal" => {
                self.ensure_writable(wb, sheet, r1, c1, r2, c2)?;
                let fmt = value.text();
                let fmt = if name == "numberformatlocal" { crate::local_terms::number_format_from_local(&fmt, &self.region()) } else { fmt };
                for r in r1..=r2 {
                    for c in c1..=c2 {
                        self.set_number_format(wb, sheet, r, c, &fmt);
                    }
                }
                Ok(())
            }
            "locked" => {
                self.ensure_sheet_structure_writable(wb, sheet)?;
                let locked = value_truthy(&value);
                for r in r1..=r2 {
                    for c in c1..=c2 {
                        let cell =
                            get_or_insert_cell_mut(&mut self.workbooks[wb].sheets[sheet], r, c);
                        cell.locked = locked;
                    }
                }
                Ok(())
            }
            "hidden" => {
                self.ensure_sheet_structure_writable(wb, sheet)?;
                let hidden = value_truthy(&value);
                let sname = self.sheet_name(wb, sheet);
                if c1 == 0 && c2 >= 16_383 {
                    for r in r1..=r2 {
                        let hr = &mut self.workbooks[wb].sheets[sheet].hidden_rows;
                        if hidden {
                            if !hr.contains(&r) {
                                hr.push(r);
                            }
                        } else {
                            hr.retain(|&x| x != r);
                        }
                        self.record(wb, HostMutation::SetRowHidden { sheet: sname.clone(), row: r, hidden });
                    }
                } else if r1 != 0 || r2 < 1_048_575 {
                    return Err(HostError::new(1004, "Range.Hidden is set for whole rows or whole columns only"));
                } else {
                    for c in c1..=c2 {
                        let hc = &mut self.workbooks[wb].sheets[sheet].hidden_cols;
                        if hidden {
                            if !hc.contains(&c) {
                                hc.push(c);
                            }
                        } else {
                            hc.retain(|&x| x != c);
                        }
                        self.record(wb, HostMutation::SetColHidden { sheet: sname.clone(), col: c, hidden });
                    }
                }
                Ok(())
            }
            _ => Err(HostError::new(
                438,
                format!("Range does not support writable property '{name}'"),
            )),
        }
    }

    fn snapshot_rect(
        &self,
        wb: usize,
        sheet: usize,
        r1: u32,
        c1: u32,
        r2: u32,
        c2: u32,
    ) -> ClipboardRect {
        let mut cells = Vec::new();
        for cell in &self.workbooks[wb].sheets[sheet].cells {
            if cell.row >= r1 && cell.row <= r2 && cell.col >= c1 && cell.col <= c2 {
                let mut rel = cell.clone();
                rel.row -= r1;
                rel.col -= c1;
                cells.push(rel);
            }
        }
        ClipboardRect {
            from: (r1, c1),
            rows: r2 - r1 + 1,
            cols: c2 - c1 + 1,
            cells,
        }
    }

    fn paste_rect(
        &mut self,
        wb: usize,
        sheet: usize,
        r1: u32,
        c1: u32,
        rect: &ClipboardRect,
        paste: i32,
    ) -> Result<(), HostError> {
        let r2 = r1 + rect.rows.saturating_sub(1);
        let c2 = c1 + rect.cols.saturating_sub(1);
        self.ensure_writable(wb, sheet, r1, c1, r2, c2)?;
        let values_only = paste == -4163; // xlPasteValues
        let formats_only = paste == -4122; // xlPasteFormats
        if !values_only && !formats_only && rect.cells.iter().any(|c| c.formula_hidden || c.array_formula) {
            return Err(HostError::new(1004, "Copying a hidden formula or an array formula is not supported yet"));
        }
        let sname = self.sheet_name(wb, sheet);
        if !formats_only {
            // The empty cells copied empty those they are pasted on.
            let copied: HashSet<(u32, u32)> = rect.cells.iter().map(|c| (r1 + c.row, c1 + c.col)).collect();
            let old = self.workbooks[wb].sheets[sheet].cells.iter().map(|c| (c.row, c.col));
            let emptied: Vec<(u32, u32)> = old.filter(|at| (r1..=r2).contains(&at.0) && (c1..=c2).contains(&at.1) && !copied.contains(at)).collect();
            for (r, c) in emptied {
                self.set_cell_value_internal(wb, sheet, r, c, CellValJson::Empty);
            }
        }
        let distance = (i64::from(r1) - i64::from(rect.from.0), i64::from(c1) - i64::from(rect.from.1));
        for src in &rect.cells {
            let rr = r1 + src.row;
            let cc = c1 + src.col;
            if !formats_only {
                if !values_only && let Some(ref f) = src.formula {
                    let moved = formula::shift(f.strip_prefix('=').unwrap_or(f), distance.0, distance.1);
                    self.set_cell_formula_internal(wb, sheet, rr, cc, &format!("={moved}"), src.dynamic_array);
                } else {
                    self.set_cell_value_internal(wb, sheet, rr, cc, src.value.clone());
                }
            }
            if !values_only {
                let cell = get_or_insert_cell_mut(&mut self.workbooks[wb].sheets[sheet], rr, cc);
                cell.bold = src.bold;
                cell.italic = src.italic;
                cell.font_name = src.font_name.clone();
                cell.font_size = src.font_size;
                cell.font_color = src.font_color;
                cell.fill_color = src.fill_color;
                cell.number_format = src.number_format.clone();
                cell.border_style = src.border_style;
                if src.bold.is_some()
                    || src.italic.is_some()
                    || src.font_color.is_some()
                    || src.fill_color.is_some()
                    || src.number_format.is_some()
                {
                    self.record(
                        wb,
                        HostMutation::SetCellStyle {
                            sheet: sname.clone(),
                            row: rr,
                            col: cc,
                            bold: src.bold,
                            italic: src.italic,
                            font_name: src.font_name.clone(),
                            font_size: src.font_size,
                            font_color: src.font_color,
                            fill_color: src.fill_color,
                            number_format: src.number_format.clone(),
                            border_style: src.border_style,
                        },
                    );
                }
            }
        }
        Ok(())
    }

    fn range_end(&self, wb: usize, sheet: usize, row: u32, col: u32, dir: i32) -> (u32, u32) {
        let is_filled = |r: u32, c: u32| -> bool {
            !matches!(self.get_cell_val(wb, sheet, r, c), CellValJson::Empty)
        };
        let (max_r, max_c) = self.used_bounds(wb, sheet).unwrap_or((row, col));
        match dir {
            -4121 => {
                // xlDown
                let start_filled = is_filled(row, col);
                if start_filled && is_filled(row + 1, col) {
                    let mut r = row + 1;
                    while r <= max_r && is_filled(r + 1, col) {
                        r += 1;
                    }
                    (r, col)
                } else {
                    for r in (row + 1)..=max_r {
                        if is_filled(r, col) {
                            return (r, col);
                        }
                    }
                    (max_r.max(row), col)
                }
            }
            -4162 => {
                // xlUp
                if row == 0 {
                    return (0, col);
                }
                let start_filled = is_filled(row, col);
                if start_filled && is_filled(row - 1, col) {
                    let mut r = row - 1;
                    while r > 0 && is_filled(r - 1, col) {
                        r -= 1;
                    }
                    (r, col)
                } else {
                    for r in (0..row).rev() {
                        if is_filled(r, col) {
                            return (r, col);
                        }
                    }
                    (0, col)
                }
            }
            -4161 => {
                // xlToRight
                let start_filled = is_filled(row, col);
                if start_filled && is_filled(row, col + 1) {
                    let mut c = col + 1;
                    while c <= max_c && is_filled(row, c + 1) {
                        c += 1;
                    }
                    (row, c)
                } else {
                    for c in (col + 1)..=max_c {
                        if is_filled(row, c) {
                            return (row, c);
                        }
                    }
                    (row, max_c.max(col))
                }
            }
            _ => {
                // xlToLeft (-4159)
                if col == 0 {
                    return (row, 0);
                }
                let start_filled = is_filled(row, col);
                if start_filled && is_filled(row, col - 1) {
                    let mut c = col - 1;
                    while c > 0 && is_filled(row, c - 1) {
                        c -= 1;
                    }
                    (row, c)
                } else {
                    for c in (0..col).rev() {
                        if is_filled(row, c) {
                            return (row, c);
                        }
                    }
                    (row, 0)
                }
            }
        }
    }

    fn used_bounds(&self, wb: usize, sheet: usize) -> Option<(u32, u32)> {
        let mut max_r = 0u32;
        let mut max_c = 0u32;
        let mut any = false;
        for cell in &self.workbooks[wb].sheets[sheet].cells {
            if !matches!(cell.value, CellValJson::Empty) || cell.formula.is_some() {
                max_r = max_r.max(cell.row);
                max_c = max_c.max(cell.col);
                any = true;
            }
        }
        any.then_some((max_r, max_c))
    }

    fn current_region(&self, wb: usize, sheet: usize, r0: u32, c0: u32) -> (u32, u32, u32, u32) {
        let filled: HashSet<(u32, u32)> = self.workbooks[wb].sheets[sheet]
            .cells
            .iter()
            .filter(|c| !matches!(c.value, CellValJson::Empty) || c.formula.is_some())
            .map(|c| (c.row, c.col))
            .collect();
        let (mut r1, mut c1, mut r2, mut c2) = (r0, c0, r0, c0);
        loop {
            let prev = (r1, c1, r2, c2);
            let er1 = r1.saturating_sub(1);
            let ec1 = c1.saturating_sub(1);
            let er2 = r2 + 1;
            let ec2 = c2 + 1;
            for &(r, c) in &filled {
                if r >= er1 && r <= er2 && c >= ec1 && c <= ec2 {
                    r1 = r1.min(r);
                    c1 = c1.min(c);
                    r2 = r2.max(r);
                    c2 = c2.max(c);
                }
            }
            if (r1, c1, r2, c2) == prev {
                break;
            }
        }
        (r1, c1, r2, c2)
    }

    fn range_find(&mut self, rect: RangeRect, args: &[Value]) -> Result<Option<Value>, HostError> {
        let RangeRect { wb, sheet, r1, c1, r2, c2 } = rect;
        let what = args
            .first()
            .map(|v| v.text())
            .ok_or_else(|| HostError::new(449, "Range.Find requires What"))?;
        let look_at = args.get(3).and_then(try_i32).unwrap_or(2); // 1=xlWhole, 2=xlPart
        let match_case = args.get(6).is_some_and(value_truthy);
        let (max_r, max_c) = self.used_bounds(wb, sheet).unwrap_or((r1, c1));
        let eff_r2 = r2.min(max_r);
        let eff_c2 = c2.min(max_c);
        for r in r1..=eff_r2 {
            for c in c1..=eff_c2 {
                let text = json_to_vba(&self.get_cell_val(wb, sheet, r, c)).text();
                let matched = if match_case {
                    if look_at == 1 { text == what } else { text.contains(&what) }
                } else {
                    let tl = text.to_lowercase();
                    let wl = what.to_lowercase();
                    if look_at == 1 { tl == wl } else { tl.contains(&wl) }
                };
                if matched {
                    return Ok(Some(self.alloc(Obj::Range { wb, sheet, r1: r, c1: c, r2: r, c2: c })?));
                }
            }
        }
        Ok(Some(Value::Nothing))
    }

    fn range_replace(&mut self, rect: RangeRect, args: &[Value]) -> Result<Option<Value>, HostError> {
        let RangeRect { wb, sheet, r1, c1, r2, c2 } = rect;
        let what = args
            .first()
            .map(|v| v.text())
            .ok_or_else(|| HostError::new(449, "Range.Replace requires What"))?;
        let replacement = args
            .get(1)
            .map(|v| v.text())
            .ok_or_else(|| HostError::new(449, "Range.Replace requires Replacement"))?;
        let look_at = args.get(2).and_then(try_i32).unwrap_or(2);
        let match_case = args.get(4).is_some_and(value_truthy);
        let (max_r, max_c) = self.used_bounds(wb, sheet).unwrap_or((r1, c1));
        let eff_r2 = r2.min(max_r);
        let eff_c2 = c2.min(max_c);
        self.ensure_writable(wb, sheet, r1, c1, eff_r2, eff_c2)?;
        if args.iter().skip(5).any(|v| !matches!(v, Value::Missing)) || what.contains(['*', '?', '~']) {
            return Err(HostError::new(1004, "Range.Replace with wildcards, or with arguments after MatchCase, is not supported yet"));
        }
        // Excel replaces in the text of the formulas; here they would become values.
        if self.has_formula(wb, sheet, (r1, c1, eff_r2, eff_c2)) {
            return Err(HostError::new(1004, "Range.Replace is not supported yet for a range with formulas"));
        }
        let mut any = false;
        for r in r1..=eff_r2 {
            for c in c1..=eff_c2 {
                let text = json_to_vba(&self.get_cell_val(wb, sheet, r, c)).text();
                if text.is_empty() && !what.is_empty() {
                    continue;
                }
                let updated = if look_at == 1 {
                    let eq = if match_case {
                        text == what
                    } else {
                        text.to_lowercase() == what.to_lowercase()
                    };
                    eq.then(|| replacement.clone())
                } else if match_case {
                    text.contains(&what).then(|| text.replace(&what, &replacement))
                } else {
                    replace_case_insensitive(&text, &what, &replacement)
                };
                if let Some(new_text) = updated {
                    let val = new_text
                        .parse::<f64>()
                        .map(CellValJson::Number)
                        .unwrap_or(CellValJson::Text(new_text));
                    self.set_cell_value_internal(wb, sheet, r, c, val);
                    any = true;
                }
            }
        }
        Ok(Some(Value::Boolean(any)))
    }

    fn range_sort(&mut self, rect: RangeRect, args: &[Value]) -> Result<Option<Value>, HostError> {
        let RangeRect { wb, sheet, r1, c1, r2, c2 } = rect;
        self.ensure_writable(wb, sheet, r1, c1, r2, c2)?;
        let given = |i: usize| args.get(i).filter(|v| !matches!(v, Value::Missing));
        let refused = |what: &str| Err(HostError::new(1004, format!("Range.Sort {what} is not supported yet")));
        // Sort(Key1, Order1, Key2, Type, Order2, Key3, Order3, Header, ...): one key, from the top down.
        if (2..=6).chain(8..args.len()).any(|i| given(i).is_some()) {
            return refused("with arguments other than Key1, Order1 and Header");
        }
        let key_col = match given(0) {
            None => c1,
            Some(Value::Object(h)) => match self.get_obj(*h) {
                Some(Obj::Range { wb: kw, sheet: ks, c1: kc, .. }) if (kw, ks) == (wb, sheet) && (c1..=c2).contains(&kc) => kc,
                _ => return refused("by a key outside the range"),
            },
            Some(_) => return refused("by a key that is not a Range"),
        };
        let order1 = given(1).map(value_to_i32).transpose()?.unwrap_or(1); // 1=xlAscending, 2=xlDescending
        let header = given(7).map(value_to_i32).transpose()?.unwrap_or(2); // 1=xlYes, 2=xlNo
        if !matches!(header, 1 | 2) {
            return refused("with Header:=xlGuess");
        }
        if (r1, c1) == (r2, c2) {
            return refused("of one cell (Excel sorts the cells around it)");
        }
        let start_row = if header == 1 { r1 + 1 } else { r1 };
        // (The empty rows below the last cell stay below.)
        let r2 = r2.min(self.used_bounds(wb, sheet).map_or(r1, |(row, _)| row));
        if start_row >= r2 {
            return Ok(Some(Value::Empty));
        }
        if self.has_formula(wb, sheet, (start_row, c1, r2, c2)) {
            return refused("of a range with formulas");
        }
        if self.workbooks[wb].sheets[sheet].merged.iter().any(|&(mr1, mc1, mr2, mc2)| mr1 <= r2 && mr2 >= start_row && mc1 <= c2 && mc2 >= c1) {
            return refused("of a range with merged cells");
        }

        let mut rows: Vec<Vec<CellValJson>> = Vec::new();
        for r in start_row..=r2 {
            // limit-ok: column span bounded by Excel MAX_COLUMN (16,384)
            let mut row_vals = Vec::with_capacity((c2 - c1 + 1) as usize);
            for c in c1..=c2 {
                row_vals.push(self.get_cell_val(wb, sheet, r, c));
            }
            rows.push(row_vals);
        }
        let rel_col = key_col.saturating_sub(c1) as usize;
        rows.sort_by(|a, b| {
            let va = a.get(rel_col).unwrap_or(&CellValJson::Empty);
            let vb = b.get(rel_col).unwrap_or(&CellValJson::Empty);
            let ord = cmp_cell_val(va, vb);
            // Empty cells are last in either order.
            let empty = matches!(va, CellValJson::Empty) || matches!(vb, CellValJson::Empty);
            if order1 == 2 && !empty { ord.reverse() } else { ord }
        });

        for (i, row_vals) in rows.into_iter().enumerate() {
            let r = start_row + i as u32;
            for (j, val) in row_vals.into_iter().enumerate() {
                self.set_cell_value_internal(wb, sheet, r, c1 + j as u32, val);
            }
        }
        Ok(Some(Value::Empty))
    }

    fn range_autofill(&mut self, rect: RangeRect, args: &[Value]) -> Result<Option<Value>, HostError> {
        let RangeRect { wb, sheet, r1, c1, r2, c2 } = rect;
        let dest_arg = args
            .first()
            .ok_or_else(|| HostError::new(449, "AutoFill requires Destination"))?;
        let (ds, dr1, dc1, dr2, dc2) = self.extract_range_coords(wb, sheet, None, dest_arg)?;
        let fill_type = match args.get(1).filter(|v| !matches!(v, Value::Missing)) {
            Some(v) => value_to_i32(v)?,
            None => 0,
        }; // 0=xlFillDefault, 1=xlFillCopy, 2=xlFillSeries
        self.ensure_writable(wb, sheet, dr1, dc1, dr2, dc2)?;
        let refused = |what: &str| Err(HostError::new(1004, format!("Range.AutoFill {what} is not supported yet")));
        if !matches!(fill_type, 0..=2) {
            return refused("of this Type");
        }
        // Down or to the right, from the range itself.
        if ds != sheet || (dr1, dc1) != (r1, c1) || !((dr2 > r2 && dc2 == c2) || (dr2 == r2 && dc2 > c2)) {
            return refused("to a Destination that does not extend the range down or to the right");
        }
        if self.has_formula(wb, sheet, (r1, c1, r2, c2)) {
            return refused("of formulas");
        }

        let vertical = dr2 > r2;

        if vertical {
            for c in c1..=c2 {
                let seed: Vec<CellValJson> = (r1..=r2)
                    .map(|r| self.get_cell_val(wb, sheet, r, c))
                    .collect();
                for r in (r2 + 1)..=dr2 {
                    let step_idx = (r - r1) as usize;
                    let val = compute_autofill_value(&seed, step_idx, fill_type);
                    self.set_cell_value_internal(wb, sheet, r, c, val);
                }
            }
        } else if dc2 > c2 {
            for r in r1..=r2 {
                let seed: Vec<CellValJson> = (c1..=c2)
                    .map(|c| self.get_cell_val(wb, sheet, r, c))
                    .collect();
                for c in (c2 + 1)..=dc2 {
                    let step_idx = (c - c1) as usize;
                    let val = compute_autofill_value(&seed, step_idx, fill_type);
                    self.set_cell_value_internal(wb, sheet, r, c, val);
                }
            }
        }
        Ok(Some(Value::Empty))
    }

    fn range_remove_duplicates(&mut self, rect: RangeRect, args: &[Value]) -> Result<Option<Value>, HostError> {
        let RangeRect { wb, sheet, r1, c1, r2, c2 } = rect;
        self.ensure_writable(wb, sheet, r1, c1, r2, c2)?;
        if self.workbooks[wb].sheets[sheet].cells.iter().any(|c| (r1..=r2).contains(&c.row) && (c1..=c2).contains(&c.col) && (c.formula_hidden || c.array_formula)) {
            return Err(HostError::new(1004, "Range.RemoveDuplicates is not supported yet for a range with hidden or array formulas"));
        }
        let mut key_cols: Vec<u32> = Vec::new();
        if let Some(cols_arg) = args.first() {
            match cols_arg {
                Value::Array(arr) => {
                    for idx in arr.indices() {
                        if let Some(v) = arr.value_at(&idx)
                            && let Some(n) = try_i32(&v)
                                && n >= 1 {
                                    key_cols.push(c1 + (n - 1) as u32);
                                }
                    }
                }
                other => {
                    if let Some(n) = try_i32(other)
                        && n >= 1 {
                            key_cols.push(c1 + (n - 1) as u32);
                        }
                }
            }
        }
        if key_cols.is_empty() {
            key_cols.extend(c1..=c2);
        }
        let header = args.get(1).and_then(try_i32).unwrap_or(2); // 1=xlYes, 2=xlNo
        let start_row = if header == 1 { r1 + 1 } else { r1 };
        let mut seen: HashSet<Vec<String>> = HashSet::new();
        // The rows that stay, each cell with its value, and its formula (and whether that is an array's).
        let mut kept: Vec<(u32, Vec<(CellValJson, Option<(String, bool)>)>)> = Vec::new();
        for r in start_row..=r2 {
            let key: Vec<String> = key_cols
                .iter()
                .map(|&kc| json_to_vba(&self.get_cell_val(wb, sheet, r, kc)).text().to_lowercase())
                .collect();
            if seen.insert(key) {
                kept.push((r, (c1..=c2).map(|c| self.cell_content(wb, sheet, r, c)).collect()));
            }
        }
        // Calculated once, when all are in their places.
        let calculation = std::mem::replace(&mut self.calculation, -4135);
        for (i, (from, row)) in kept.iter().enumerate() {
            let to = start_row + i as u32;
            if to == *from {
                continue;
            }
            for (c, (value, formula)) in (c1..=c2).zip(row) {
                match formula {
                    // Its references move as in the command of the window (K0443).
                    Some((f, dynamic)) => {
                        let moved = ibis_calc::formula::shift_sorted(f.trim_start_matches('='), to as i64 - *from as i64);
                        self.set_cell_formula_internal(wb, sheet, to, c, &format!("={moved}"), *dynamic);
                        get_or_insert_cell_mut(&mut self.workbooks[wb].sheets[sheet], to, c).value = value.clone();
                    }
                    None => self.set_cell_value_internal(wb, sheet, to, c, value.clone()),
                }
            }
        }
        for r in (start_row + kept.len() as u32)..=r2 {
            for c in c1..=c2 {
                self.set_cell_value_internal(wb, sheet, r, c, CellValJson::Empty);
            }
        }
        self.calculation = calculation;
        if self.calculation != -4135 {
            recalculate_workbook(&mut self.workbooks[wb], None);
        }
        Ok(Some(Value::Empty))
    }

    /// A cell's value, and its formula with whether it is an array's.
    fn cell_content(&self, wb: usize, sheet: usize, row: u32, col: u32) -> (CellValJson, Option<(String, bool)>) {
        let cell = self.workbooks.get(wb).and_then(|b| b.sheets.get(sheet)).and_then(|s| s.cells.iter().find(|c| c.row == row && c.col == col));
        cell.map_or((CellValJson::Empty, None), |c| (c.value.clone(), c.formula.clone().map(|f| (f, c.dynamic_array || c.array_formula))))
    }

    fn range_autofilter(&mut self, rect: RangeRect, args: &[Value]) -> Result<Option<Value>, HostError> {
        let RangeRect { wb, sheet, r1, c1, r2, c2 } = rect;
        self.ensure_sheet_structure_writable(wb, sheet)?;
        let sname = self.sheet_name(wb, sheet);
        if args.is_empty() {
            let next = if self.workbooks[wb].sheets[sheet].auto_filter.is_some() {
                self.workbooks[wb].sheets[sheet].hidden_rows.clear();
                None
            } else {
                Some((r1, c1, r2, c2))
            };
            self.workbooks[wb].sheets[sheet].auto_filter = next;
            self.record(wb, HostMutation::SetAutoFilter { sheet: sname, range: next });
            return Ok(Some(Value::Empty));
        }

        self.workbooks[wb].sheets[sheet].auto_filter = Some((r1, c1, r2, c2));
        self.record(
            wb,
            HostMutation::SetAutoFilter {
                sheet: sname.clone(),
                range: Some((r1, c1, r2, c2)),
            },
        );
        let field = args.first().and_then(try_i32).unwrap_or(1).max(1) as u32;
        let col = c1 + field - 1;
        if let Some(crit_val) = args.get(1).filter(|v| !matches!(v, Value::Missing)) {
            let crit = crit_val.text();
            for r in (r1 + 1)..=r2 {
                let cell_val = self.get_cell_val(wb, sheet, r, col);
                let matched = matches_autofilter_criteria(&cell_val, &crit);
                let hr = &mut self.workbooks[wb].sheets[sheet].hidden_rows;
                if !matched {
                    if !hr.contains(&r) {
                        hr.push(r);
                    }
                } else {
                    hr.retain(|&x| x != r);
                }
                self.record(
                    wb,
                    HostMutation::SetRowHidden {
                        sheet: sname.clone(),
                        row: r,
                        hidden: !matched,
                    },
                );
            }
        }
        Ok(Some(Value::Empty))
    }
}

impl Host for ExcelHost {
    fn debugger(&mut self) -> Option<&mut dyn Debugger> {
        self.debugger.as_mut().map(|d| d as &mut dyn Debugger)
    }

    fn call_declared_procedure(
        &mut self,
        library: &str,
        entry: &str,
        arguments: &mut [Value],
        by_ref: &[bool],
    ) -> Result<(Value, i32), HostError> {
        native_declare::invoke(library, entry, arguments, by_ref)
    }

    fn open_sequential_input(&mut self, path: &str) -> Result<SequentialInput, HostError> {
        sandbox::open_sequential_input(&self.sandbox_config, path)
    }

    fn create_file_output(&mut self, path: &str, readable: bool) -> Result<std::fs::File, HostError> {
        sandbox::create_file_output(&self.sandbox_config, path, readable)
    }

    fn append_file_output(&mut self, path: &str) -> Result<std::fs::File, HostError> {
        sandbox::append_file_output(&self.sandbox_config, path)
    }

    fn copy_file(&mut self, source: &str, destination: &str, limit: u32) -> Result<u32, HostError> {
        sandbox::copy_file(&self.sandbox_config, source, destination, limit)
    }

    fn file_modified_time(&mut self, path: &str) -> Result<SystemTime, HostError> {
        sandbox::file_modified_time(&self.sandbox_config, path)
    }

    fn file_attributes(&mut self, path: &str) -> Result<i16, HostError> {
        sandbox::file_attributes(&self.sandbox_config, path)
    }

    fn matching_files(&mut self, pattern: &str, _attributes: i32) -> Result<Vec<String>, HostError> {
        sandbox::matching_files(&self.sandbox_config, pattern)
    }

    fn object_type(&self, object: ObjectHandle) -> Option<&'static str> {
        if let Some(t) = self.sandbox_objects.object_type(object) {
            return Some(t);
        }
        if let Some(t) = self.msxml_objects.object_type(object) {
            return Some(t);
        }
        if self.array_lists.contains_handle(object) {
            return Some("ArrayList");
        }
        match self.get_obj(object)? {
            Obj::Application => Some("Application"),
            Obj::Workbooks => Some("Workbooks"),
            Obj::Workbook(_) => Some("Workbook"),
            Obj::Worksheets { .. } => Some("Sheets"),
            Obj::Worksheet { .. } => Some("Worksheet"),
            Obj::Range { .. } => Some("Range"),
            Obj::Font { .. } => Some("Font"),
            Obj::Interior { .. } => Some("Interior"),
            Obj::Borders { .. } => Some("Borders"),
            Obj::Characters { .. } | Obj::ShapeCharacters { .. } => Some("Characters"),
            Obj::ListObjects { .. } => Some("ListObjects"),
            Obj::ListObject { .. } => Some("ListObject"),
            Obj::ChartObjects { .. } => Some("ChartObjects"),
            Obj::ChartObject { .. } => Some("ChartObject"),
            Obj::Chart { .. } => Some("Chart"),
            Obj::ChartTitle { .. } => Some("ChartTitle"),
            Obj::PivotTables { .. } => Some("PivotTables"),
            Obj::PivotTable { .. } => Some("PivotTable"),
            Obj::Shapes { .. } => Some("Shapes"),
            Obj::Shape { .. } => Some("Shape"),
            Obj::TextFrame { .. } => Some("TextFrame"),
            Obj::PageSetup { .. } => Some("PageSetup"),
            Obj::Names { .. } => Some("Names"),
            Obj::Name { .. } => Some("Name"),
            Obj::Comment { threaded: false, .. } => Some("Comment"),
            Obj::Comment { threaded: true, .. } => Some("CommentThreaded"),
            Obj::WorksheetFunction => Some("WorksheetFunction"),
            Obj::Deleted => None,
        }
    }

    fn global_parameters(&self, name: &str) -> &'static [&'static str] {
        match name {
            "range" => &["cell1", "cell2"],
            "cells" => &["rowindex", "columnindex"],
            "createobject" => &["class", "servername"],
            _ => &[],
        }
    }

    fn member_parameters(&self, object: ObjectHandle, name: &str) -> &'static [&'static str] {
        if let Some(Obj::Workbooks) = self.get_obj(object) {
            return match name {
                "open" => &crate::text_open::OPEN_PARAMETERS,
                "opentext" => &crate::text_open::OPEN_TEXT_PARAMETERS,
                _ => &[],
            };
        }
        if let Some(Obj::Range { .. }) = self.get_obj(object) {
            return match name {
                "find" => &[
                    "what",
                    "after",
                    "lookin",
                    "lookat",
                    "searchorder",
                    "searchdirection",
                    "matchcase",
                ],
                "replace" => &["what", "replacement", "lookat", "searchorder", "matchcase"],
                "sort" => &[
                    "key1", "order1", "key2", "type", "order2", "key3", "order3", "header",
                ],
                "autofill" => &["destination", "type"],
                "removeduplicates" => &["columns", "header"],
                "autofilter" => &["field", "criteria1", "operator", "criteria2"],
                "copy" => &["destination"],
                "pastespecial" => &["paste"],
                "insert" | "delete" => &["shift"],
                "offset" => &["rowoffset", "columnoffset"],
                "resize" => &["rowsize", "columnsize"],
                "address" => &["rowabsolute", "columnabsolute"],
                _ => &[],
            };
        }
        if let Some(Obj::ListObjects { .. }) = self.get_obj(object)
            && name == "add" {
                return &[
                    "sourcetype",
                    "source",
                    "linksource",
                    "xllistobjecthasheaders",
                    "destination",
                ];
            }
        if let Some(Obj::Names { .. }) = self.get_obj(object)
            && name == "add" {
                // (The parameters between them are not supported: without their names, naming one stays an error.)
                return &["name", "refersto", "", "", "", "", "", "", "", "referstor1c1"];
            }
        if let Some(Obj::Worksheets { .. }) = self.get_obj(object)
            && name == "add" {
                return &["before", "after", "count", "type"];
            }
        &[]
    }

    fn global(&mut self, name: &str, arguments: &[Value]) -> Result<Option<Value>, HostError> {
        if let Some(c) = excel_constant(name) {
            return Ok(Some(Value::Long(c)));
        }
        let wb = self.active_wb;
        let active_sheet = self.workbooks[wb].active_sheet;
        match name {
            "application" => Ok(Some(self.alloc(Obj::Application)?)),
            "thisworkbook" => Ok(Some(self.alloc(Obj::Workbook(0))?)),
            "activeworkbook" => Ok(Some(self.alloc(Obj::Workbook(wb))?)),
            "workbooks" => {
                let h = self.alloc(Obj::Workbooks)?;
                if arguments.is_empty() {
                    Ok(Some(h))
                } else {
                    let Value::Object(oh) = h else { unreachable!() };
                    self.default_member(oh, arguments)
                }
            }
            "worksheets" | "sheets" => {
                let h = self.alloc(Obj::Worksheets { wb, all: name == "sheets" })?;
                if arguments.is_empty() {
                    Ok(Some(h))
                } else {
                    let Value::Object(oh) = h else { unreachable!() };
                    self.default_member(oh, arguments)
                }
            }
            "activesheet" => Ok(Some(self.alloc(Obj::Worksheet { wb, sheet: active_sheet })?)),
            "activecell" => {
                let (r1, c1, _, _) = self.workbooks[wb].selection;
                Ok(Some(self.alloc(Obj::Range {
                    wb,
                    sheet: active_sheet,
                    r1,
                    c1,
                    r2: r1,
                    c2: c1,
                })?))
            }
            "selection" => {
                let (r1, c1, r2, c2) = self.workbooks[wb].selection;
                Ok(Some(self.alloc(Obj::Range {
                    wb,
                    sheet: active_sheet,
                    r1,
                    c1,
                    r2,
                    c2,
                })?))
            }
            "range" => Ok(Some(self.resolve_range(wb, active_sheet, None, arguments)?)),
            "cells" => Ok(Some(self.resolve_cells(wb, active_sheet, (0, 0), None, arguments)?)),
            "rows" => {
                if let Some(arg) = arguments.first() {
                    let i = value_to_i32(arg)?;
                    if i < 1 {
                        return Err(HostError::new(1004, "Rows index must be >= 1"));
                    }
                    let r = (i - 1) as u32;
                    return Ok(Some(self.alloc(Obj::Range {
                        wb,
                        sheet: active_sheet,
                        r1: r,
                        c1: 0,
                        r2: r,
                        c2: 16_383,
                    })?));
                }
                Ok(Some(self.alloc(Obj::Range {
                    wb,
                    sheet: active_sheet,
                    r1: 0,
                    c1: 0,
                    r2: 1_048_575,
                    c2: 16_383,
                })?))
            }
            "columns" => {
                if let Some(arg) = arguments.first() {
                    let c = match arg {
                        Value::Text(s) => crate::excel_calc::parse_col_letters(s.trim())
                            .ok_or_else(|| HostError::new(1004, format!("Invalid column '{s}'")))?,
                        _ => {
                            let i = value_to_i32(arg)?;
                            if i < 1 {
                                return Err(HostError::new(1004, "Columns index must be >= 1"));
                            }
                            (i - 1) as u32
                        }
                    };
                    return Ok(Some(self.alloc(Obj::Range {
                        wb,
                        sheet: active_sheet,
                        r1: 0,
                        c1: c,
                        r2: 1_048_575,
                        c2: c,
                    })?));
                }
                Ok(Some(self.alloc(Obj::Range {
                    wb,
                    sheet: active_sheet,
                    r1: 0,
                    c1: 0,
                    r2: 1_048_575,
                    c2: 16_383,
                })?))
            }
            "names" => self.names(wb, None, arguments),
            "worksheetfunction" => Ok(Some(self.alloc(Obj::WorksheetFunction)?)),
            "evaluate" => {
                let expr = arguments
                    .first()
                    .map(|v| v.text())
                    .ok_or_else(|| HostError::new(449, "Evaluate requires an expression"))?;
                Ok(Some(self.evaluate(wb, active_sheet, &expr)?))
            }
            "createobject" => Ok(Some(self.create_object(arguments)?)),
            "shell" => Err(HostError::new(
                70,
                "Permission denied: VBA Shell command is disabled by the security sandbox",
            )),
            _ => {
                // The code names of the macro's own workbook (e.g. `Sheet1`), whichever is active; a sheet's name is not one.
                let book = &self.workbooks[0];
                if let Some(sheet) = book.sheets.iter().position(|s| !s.code_name.is_empty() && s.code_name.eq_ignore_ascii_case(name)) {
                    return Ok(Some(self.alloc(Obj::Worksheet { wb: 0, sheet })?));
                }
                let numbered = name.strip_prefix("sheet").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
                if book.applied_by_editor && (numbered || book.file_code_names.iter().any(|c| c.eq_ignore_ascii_case(name))) {
                    let why = if book.code_names_unknown {
                        "sheets were added, moved, deleted or renamed since the workbook was opened. Save it and open it again, or use Worksheets(\"name\")"
                    } else {
                        "no sheet of the workbook has it. Use Worksheets(\"name\")"
                    };
                    return Err(HostError::new(1004, format!("The code name '{name}' cannot be used: {why}")));
                }
                Ok(None)
            }
        }
    }

    fn member(
        &mut self,
        object: ObjectHandle,
        name: &str,
        arguments: &[Value],
    ) -> Result<Option<Value>, HostError> {
        if let Some(res) = self.sandbox_objects.member(
            &self.sandbox_config,
            &self.host_vtable,
            object,
            name,
            arguments,
        )? {
            return Ok(Some(res));
        }
        if let Some(res) = self.msxml_objects.member(object, name, arguments)? {
            return Ok(Some(res));
        }
        if self.array_lists.contains_handle(object) {
            return self.array_lists.member(object, name, arguments);
        }

        let Some(obj) = self.get_obj(object) else {
            return Ok(None);
        };
        self.check_call(&obj, name, false, arguments.iter().any(|v| !matches!(v, Value::Missing)))?;

        match obj {
            Obj::Application => match name {
                "name" => Ok(Some(Value::Text("ibisOffice".to_owned()))),
                "version" => Ok(Some(Value::Text("16.0".to_owned()))),
                "operatingsystem" => Ok(Some(Value::Text(std::env::consts::OS.to_owned()))),
                "screenupdating" => Ok(Some(Value::Boolean(self.screen_updating))),
                "displayalerts" => Ok(Some(Value::Boolean(self.display_alerts))),
                "enableevents" => Ok(Some(Value::Boolean(self.enable_events))),
                "calculation" => Ok(Some(Value::Long(self.calculation))),
                "statusbar" => Ok(Some(Value::Text(self.status_bar.clone()))),
                "cutcopymode" => Ok(Some(Value::Boolean(self.clipboard.is_some()))),
                "calculate" => {
                    recalculate_workbook(&mut self.workbooks[self.active_wb], None);
                    Ok(Some(Value::Empty))
                }
                "wait" => Ok(Some(Value::Boolean(true))),
                "workbooks" | "worksheets" | "sheets" | "activeworkbook" | "thisworkbook"
                | "activesheet" | "activecell" | "selection" | "range" | "cells"
                | "worksheetfunction" | "evaluate" | "names" => self.global(name, arguments),
                _ => Err(HostError::new(
                    438,
                    format!("Application does not support member '{name}'"),
                )),
            },
            Obj::Workbooks => match name {
                "count" => Ok(Some(Value::Long((self.workbooks.len() - self.closed.len()) as i32))),
                "open" | "opentext" => self.open_text_file(name == "opentext", arguments),
                "item" => self.default_member(object, arguments),
                "add" => {
                    let idx = self.workbooks.len();
                    self.workbooks.push(WorkbookSnapshot {
                        name: format!("Book{}.xlsx", idx + 1),
                        sheets: vec![SheetSnapshot {
                            name: "Sheet1".to_owned(),
                            code_name: "Sheet1".to_owned(),
                            ..SheetSnapshot::shown()
                        }],
                        ..WorkbookSnapshot::default()
                    });
                    self.active_wb = idx;
                    Ok(Some(self.alloc(Obj::Workbook(idx))?))
                }
                _ => Err(HostError::new(
                    438,
                    format!("Workbooks does not support member '{name}'"),
                )),
            },
            Obj::Workbook(wb) => match name {
                "name" => Ok(Some(Value::Text(self.workbooks[wb].name.clone()))),
                "fullname" => Ok(Some(Value::Text(
                    self.workbooks[wb]
                        .path
                        .clone()
                        .unwrap_or_else(|| self.workbooks[wb].name.clone()),
                ))),
                "path" => {
                    let dir = self.workbooks[wb]
                        .path
                        .as_deref()
                        .and_then(|p| std::path::Path::new(p).parent())
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    Ok(Some(Value::Text(dir)))
                }
                "readonly" => Ok(Some(Value::Boolean(self.workbooks[wb].read_only))),
                "saved" => Ok(Some(Value::Boolean(self.mutations.is_empty()))),
                "worksheets" | "sheets" => {
                    let h = self.alloc(Obj::Worksheets { wb, all: name == "sheets" })?;
                    if arguments.is_empty() {
                        Ok(Some(h))
                    } else {
                        let Value::Object(oh) = h else { unreachable!() };
                        self.default_member(oh, arguments)
                    }
                }
                "activesheet" => {
                    let si = self.workbooks[wb].active_sheet;
                    Ok(Some(self.alloc(Obj::Worksheet { wb, sheet: si })?))
                }
                "names" => self.names(wb, None, arguments),
                "activate" => {
                    self.active_wb = wb;
                    Ok(Some(Value::Empty))
                }
                "close" => {
                    // A book the macro opened goes (#252); the macro's own book stays (its window is the editor's).
                    if wb != 0 {
                        self.closed.insert(wb);
                        if self.active_wb == wb {
                            self.active_wb = (0..self.workbooks.len()).rev().find(|i| !self.closed.contains(i)).unwrap_or(0);
                        }
                    }
                    Ok(Some(Value::Empty))
                }
                _ => Err(HostError::new(
                    438,
                    format!("Workbook does not support member '{name}'"),
                )),
            },
            Obj::Worksheets { wb, all } => match name {
                "count" => Ok(Some(Value::Long(self.workbooks[wb].sheets.iter().filter(|s| all || !s.other).count() as i32))),
                "item" => self.default_member(object, arguments),
                "add" => {
                    if self.workbooks[wb].read_only {
                        return Err(HostError::new(1004, "Cannot add sheet to read-only workbook"));
                    }
                    // Add(Before, After, Count, Type): before the active sheet when neither place is given (Excel).
                    let refused = |what: &str| HostError::new(1004, format!("Worksheets.Add {what}"));
                    let given = |i: usize| arguments.get(i).filter(|v| !matches!(v, Value::Missing));
                    let beside = |v: &Value| match v {
                        Value::Object(h) => match self.get_obj(*h) {
                            Some(Obj::Worksheet { wb: of, sheet }) if of == wb => Ok(sheet),
                            _ => Err(refused("beside what is not a sheet of the workbook")),
                        },
                        _ => Err(refused("beside what is not a sheet")),
                    };
                    let (at, after) = match (given(0), given(1)) {
                        (Some(_), Some(_)) => return Err(refused("with both Before and After")),
                        (Some(v), None) => (beside(v)?, false),
                        (None, Some(v)) => (beside(v)? + 1, true),
                        (None, None) => (self.workbooks[wb].active_sheet, false),
                    };
                    let count = given(2).map(value_to_i32).transpose()?.unwrap_or(1);
                    if !(1..=255).contains(&count) {
                        return Err(refused("with that Count"));
                    }
                    // xlWorksheet (-4167).
                    if given(3).map(value_to_i32).transpose()?.is_some_and(|kind| kind != -4167) {
                        return Err(refused("of a sheet that is not a worksheet is not supported yet"));
                    }
                    // Each one is put in the same place, so that the last one made is the first of them; that one is active and answered.
                    let (mut before, mut behind) = (Some(self.sheet_name(wb, at)).filter(|_| !after), after.then(|| self.sheet_name(wb, at - 1)));
                    for _ in 0..count {
                        let name = self.add_sheet(wb, at);
                        self.record(wb, HostMutation::AddSheet { name: name.clone(), before: before.take(), after: behind.take() });
                        before = Some(name);
                    }
                    Ok(Some(self.alloc(Obj::Worksheet { wb, sheet: at })?))
                }
                _ => Err(HostError::new(
                    438,
                    format!("Worksheets does not support member '{name}'"),
                )),
            },
            Obj::Worksheet { wb, sheet } => match name {
                "name" => Ok(Some(Value::Text(self.workbooks[wb].sheets[sheet].name.clone()))),
                "codename" if self.workbooks[wb].code_names_unknown => {
                    Err(HostError::new(1004, "Worksheet.CodeName is not known: save the workbook and open it again"))
                }
                "codename" => Ok(Some(Value::Text(
                    self.workbooks[wb].sheets[sheet].code_name.clone(),
                ))),
                "index" => Ok(Some(Value::Long((sheet + 1) as i32))),
                "visible" => Ok(Some(Value::Long(self.workbooks[wb].sheets[sheet].visible))),
                "protectcontents" => Ok(Some(Value::Boolean(
                    self.workbooks[wb].sheets[sheet].protected,
                ))),
                "autofiltermode" => Ok(Some(Value::Boolean(
                    self.workbooks[wb].sheets[sheet].auto_filter.is_some(),
                ))),
                "filtermode" => Ok(Some(Value::Boolean(
                    !self.workbooks[wb].sheets[sheet].hidden_rows.is_empty(),
                ))),
                "range" => Ok(Some(self.resolve_range(wb, sheet, None, arguments)?)),
                "cells" => Ok(Some(self.resolve_cells(wb, sheet, (0, 0), None, arguments)?)),
                "rows" => {
                    if let Some(arg) = arguments.first() {
                        let i = value_to_i32(arg)?;
                        if i < 1 {
                            return Err(HostError::new(1004, "Rows index must be >= 1"));
                        }
                        let r = (i - 1) as u32;
                        return Ok(Some(self.alloc(Obj::Range {
                            wb,
                            sheet,
                            r1: r,
                            c1: 0,
                            r2: r,
                            c2: 16_383,
                        })?));
                    }
                    Ok(Some(self.alloc(Obj::Range {
                        wb,
                        sheet,
                        r1: 0,
                        c1: 0,
                        r2: 1_048_575,
                        c2: 16_383,
                    })?))
                }
                "columns" => {
                    if let Some(arg) = arguments.first() {
                        let c = match arg {
                            Value::Text(s) => crate::excel_calc::parse_col_letters(s.trim())
                                .ok_or_else(|| HostError::new(1004, format!("Invalid column '{s}'")))?,
                            _ => {
                                let i = value_to_i32(arg)?;
                                if i < 1 {
                                    return Err(HostError::new(1004, "Columns index must be >= 1"));
                                }
                                (i - 1) as u32
                            }
                        };
                        return Ok(Some(self.alloc(Obj::Range {
                            wb,
                            sheet,
                            r1: 0,
                            c1: c,
                            r2: 1_048_575,
                            c2: c,
                        })?));
                    }
                    Ok(Some(self.alloc(Obj::Range {
                        wb,
                        sheet,
                        r1: 0,
                        c1: 0,
                        r2: 1_048_575,
                        c2: 16_383,
                    })?))
                }
                "usedrange" => {
                    let (mut r1, mut c1, mut r2, mut c2) = (u32::MAX, u32::MAX, 0u32, 0u32);
                    for c in &self.workbooks[wb].sheets[sheet].cells {
                        if !matches!(c.value, CellValJson::Empty) || c.formula.is_some() {
                            r1 = r1.min(c.row);
                            c1 = c1.min(c.col);
                            r2 = r2.max(c.row);
                            c2 = c2.max(c.col);
                        }
                    }
                    if r1 == u32::MAX {
                        r1 = 0;
                        c1 = 0;
                    }
                    Ok(Some(self.alloc(Obj::Range { wb, sheet, r1, c1, r2, c2 })?))
                }
                "listobjects" => {
                    let h = self.alloc(Obj::ListObjects { wb, sheet })?;
                    if arguments.is_empty() {
                        Ok(Some(h))
                    } else {
                        let Value::Object(oh) = h else { unreachable!() };
                        self.default_member(oh, arguments)
                    }
                }
                "chartobjects" => {
                    let h = self.alloc(Obj::ChartObjects { wb, sheet })?;
                    if arguments.is_empty() {
                        Ok(Some(h))
                    } else {
                        let Value::Object(oh) = h else { unreachable!() };
                        self.default_member(oh, arguments)
                    }
                }
                "pivottables" => {
                    let h = self.alloc(Obj::PivotTables { wb, sheet })?;
                    if arguments.is_empty() {
                        Ok(Some(h))
                    } else {
                        let Value::Object(oh) = h else { unreachable!() };
                        self.default_member(oh, arguments)
                    }
                }
                "shapes" => {
                    let h = self.alloc(Obj::Shapes { wb, sheet })?;
                    if arguments.is_empty() {
                        Ok(Some(h))
                    } else {
                        let Value::Object(oh) = h else { unreachable!() };
                        self.default_member(oh, arguments)
                    }
                }
                "pagesetup" => Ok(Some(self.alloc(Obj::PageSetup { wb, sheet })?)),
                "names" => self.names(wb, Some(sheet), arguments),
                "evaluate" => {
                    let expr = arguments
                        .first()
                        .map(|v| v.text())
                        .ok_or_else(|| HostError::new(449, "Worksheet.Evaluate requires an expression"))?;
                    Ok(Some(self.evaluate(wb, sheet, &expr)?))
                }
                "activate" | "select" => {
                    self.ensure_shown(wb, sheet)?;
                    self.workbooks[wb].active_sheet = sheet;
                    let sname = self.sheet_name(wb, sheet);
                    self.record(wb, HostMutation::SetActiveSheet { sheet: sname });
                    Ok(Some(Value::Empty))
                }
                "calculate" => {
                    recalculate_workbook(&mut self.workbooks[wb], Some(sheet));
                    Ok(Some(Value::Empty))
                }
                "protect" => {
                    self.ensure_shown(wb, sheet)?;
                    if self.workbooks[wb].read_only {
                        return Err(HostError::new(1004, "Workbook is read-only"));
                    }
                    self.workbooks[wb].sheets[sheet].protected = true;
                    let sname = self.sheet_name(wb, sheet);
                    self.record(wb, HostMutation::SetSheetProtected { sheet: sname, protected: true });
                    Ok(Some(Value::Empty))
                }
                "unprotect" => {
                    self.ensure_shown(wb, sheet)?;
                    if self.workbooks[wb].read_only {
                        return Err(HostError::new(1004, "Workbook is read-only"));
                    }
                    self.workbooks[wb].sheets[sheet].protected = false;
                    let sname = self.sheet_name(wb, sheet);
                    self.record(wb, HostMutation::SetSheetProtected { sheet: sname, protected: false });
                    Ok(Some(Value::Empty))
                }
                "delete" => {
                    self.ensure_shown(wb, sheet)?;
                    if self.workbooks[wb].read_only {
                        return Err(HostError::new(1004, "Workbook is read-only"));
                    }
                    if !self.workbooks[wb].sheets.iter().enumerate().any(|(i, s)| i != sheet && s.visible == -1) {
                        return Err(HostError::new(1004, "Cannot delete the last visible sheet"));
                    }
                    let sname = self.sheet_name(wb, sheet);
                    self.remove_sheet(wb, sheet);
                    self.record(wb, HostMutation::DeleteSheet { name: sname });
                    Ok(Some(Value::Empty))
                }
                _ => Err(HostError::new(
                    438,
                    format!("Worksheet does not support member '{name}'"),
                )),
            },
            Obj::Range { wb, sheet, r1, c1, r2, c2 } => {
                self.range_member(RangeRect { wb, sheet, r1, c1, r2, c2 }, name, arguments)
            }
            Obj::Font { wb, sheet, r1, c1, .. } => {
                let cell = self.workbooks[wb].sheets[sheet]
                    .cells
                    .iter()
                    .find(|c| c.row == r1 && c.col == c1);
                match name {
                    "bold" => Ok(Some(Value::Boolean(cell.and_then(|c| c.bold).unwrap_or(false)))),
                    "italic" => Ok(Some(Value::Boolean(cell.and_then(|c| c.italic).unwrap_or(false)))),
                    "size" => Ok(Some(Value::Double(cell.and_then(|c| c.font_size).unwrap_or(11.0)))),
                    "name" => Ok(Some(Value::Text(
                        cell.and_then(|c| c.font_name.clone())
                            .unwrap_or_else(|| "Calibri".to_owned()),
                    ))),
                    "color" => Ok(Some(Value::Long(
                        rgb_to_ole_color(cell.and_then(|c| c.font_color).unwrap_or(0)) as i32,
                    ))),
                    _ => Err(HostError::new(438, format!("Font does not support '{name}'"))),
                }
            }
            Obj::Interior { wb, sheet, r1, c1, .. } => {
                let cell = self.workbooks[wb].sheets[sheet]
                    .cells
                    .iter()
                    .find(|c| c.row == r1 && c.col == c1);
                match name {
                    "color" => Ok(Some(Value::Long(
                        rgb_to_ole_color(cell.and_then(|c| c.fill_color).unwrap_or(0xFF_FFFF)) as i32,
                    ))),
                    "colorindex" => Ok(Some(Value::Long(if cell.and_then(|c| c.fill_color).is_some() {
                        1
                    } else {
                        -4142
                    }))),
                    _ => Err(HostError::new(438, format!("Interior does not support '{name}'"))),
                }
            }
            Obj::Borders { wb, sheet, r1, c1, .. } => {
                let cell = self.workbooks[wb].sheets[sheet]
                    .cells
                    .iter()
                    .find(|c| c.row == r1 && c.col == c1);
                match name {
                    "linestyle" => Ok(Some(Value::Long(
                        cell.and_then(|c| c.border_style).unwrap_or(-4142),
                    ))),
                    _ => Err(HostError::new(438, format!("Borders does not support '{name}'"))),
                }
            }
            Obj::Characters { wb, sheet, row, col, start, len } => {
                let full = json_to_vba(&self.get_cell_val(wb, sheet, row, col)).text();
                let chars: Vec<char> = full.chars().collect();
                let s_idx = start.saturating_sub(1).min(chars.len());
                let slice: String = match len {
                    Some(l) => chars[s_idx..(s_idx + l).min(chars.len())].iter().collect(),
                    None => chars[s_idx..].iter().collect(),
                };
                match name {
                    "text" => Ok(Some(Value::Text(slice))),
                    "count" => Ok(Some(Value::Long(slice.chars().count() as i32))),
                    "font" => Ok(Some(self.alloc(Obj::Font {
                        wb,
                        sheet,
                        r1: row,
                        c1: col,
                        r2: row,
                        c2: col,
                    })?)),
                    _ => Err(HostError::new(438, format!("Characters does not support '{name}'"))),
                }
            }
            Obj::ListObjects { wb, sheet } => match name {
                "count" => Ok(Some(Value::Long(
                    self.workbooks[wb].sheets[sheet].tables.len() as i32,
                ))),
                "item" => self.default_member(object, arguments),
                "add" => {
                    self.ensure_sheet_structure_writable(wb, sheet)?;
                    let src = arguments
                        .get(1)
                        .ok_or_else(|| HostError::new(449, "ListObjects.Add requires Source"))?;
                    let (_, r1, c1, r2, c2) = self.extract_range_coords(wb, sheet, None, src)?;
                    let has_headers = arguments.get(3).and_then(try_i32).unwrap_or(1) != 2;
                    let idx = self.workbooks[wb].sheets[sheet].tables.len();
                    let tname = format!("Table{}", idx + 1);
                    let sname = self.sheet_name(wb, sheet);
                    self.workbooks[wb].sheets[sheet].tables.push(TableSnapshot {
                        name: tname.clone(),
                        r1,
                        c1,
                        r2,
                        c2,
                        has_headers,
                        show_totals: false,
                    });
                    self.record(
                        wb,
                        HostMutation::AddListObject {
                            sheet: sname,
                            name: tname,
                            r1,
                            c1,
                            r2,
                            c2,
                            has_headers,
                            show_totals: false,
                        },
                    );
                    Ok(Some(self.alloc(Obj::ListObject { wb, sheet, index: idx })?))
                }
                _ => Err(HostError::new(438, format!("ListObjects does not support '{name}'"))),
            },
            Obj::ListObject { wb, sheet, index } => {
                let tbl = self.workbooks[wb].sheets[sheet]
                    .tables
                    .get(index)
                    .cloned()
                    .ok_or_else(|| HostError::new(9, "ListObject index out of range"))?;
                match name {
                    "name" => Ok(Some(Value::Text(tbl.name))),
                    "showtotals" => Ok(Some(Value::Boolean(tbl.show_totals))),
                    "range" => Ok(Some(self.alloc(Obj::Range {
                        wb,
                        sheet,
                        r1: tbl.r1,
                        c1: tbl.c1,
                        r2: tbl.r2,
                        c2: tbl.c2,
                    })?)),
                    "headerrowrange" => Ok(Some(self.alloc(Obj::Range {
                        wb,
                        sheet,
                        r1: tbl.r1,
                        c1: tbl.c1,
                        r2: tbl.r1,
                        c2: tbl.c2,
                    })?)),
                    "databodyrange" => {
                        let dr1 = if tbl.has_headers { tbl.r1 + 1 } else { tbl.r1 };
                        let dr2 = if tbl.show_totals && tbl.r2 > dr1 {
                            tbl.r2 - 1
                        } else {
                            tbl.r2
                        };
                        Ok(Some(self.alloc(Obj::Range {
                            wb,
                            sheet,
                            r1: dr1,
                            c1: tbl.c1,
                            r2: dr2,
                            c2: tbl.c2,
                        })?))
                    }
                    _ => Err(HostError::new(438, format!("ListObject does not support '{name}'"))),
                }
            }
            Obj::ChartObjects { wb, sheet } => match name {
                "count" => Ok(Some(Value::Long(
                    self.workbooks[wb].sheets[sheet].charts.len() as i32,
                ))),
                "item" => self.default_member(object, arguments),
                "add" => {
                    self.ensure_sheet_structure_writable(wb, sheet)?;
                    let left = arguments.first().and_then(try_f64).unwrap_or(50.0);
                    let top = arguments.get(1).and_then(try_f64).unwrap_or(50.0);
                    let width = arguments.get(2).and_then(try_f64).unwrap_or(360.0);
                    let height = arguments.get(3).and_then(try_f64).unwrap_or(216.0);
                    let idx = self.workbooks[wb].sheets[sheet].charts.len();
                    let cname = format!("Chart {}", idx + 1);
                    let sname = self.sheet_name(wb, sheet);
                    self.workbooks[wb].sheets[sheet].charts.push(ChartSnapshot {
                        name: cname.clone(),
                        chart_type: 51, // xlColumnClustered
                        title: None,
                        source_range: None,
                        left,
                        top,
                        width,
                        height,
                    });
                    self.record(
                        wb,
                        HostMutation::AddChart {
                            sheet: sname,
                            name: cname,
                            chart_type: 51,
                            title: None,
                            source_range: None,
                        },
                    );
                    Ok(Some(self.alloc(Obj::ChartObject { wb, sheet, index: idx })?))
                }
                _ => Err(HostError::new(438, format!("ChartObjects does not support '{name}'"))),
            },
            Obj::ChartObject { wb, sheet, index } => match name {
                "name" => Ok(Some(Value::Text(
                    self.workbooks[wb].sheets[sheet].charts[index].name.clone(),
                ))),
                "chart" => Ok(Some(self.alloc(Obj::Chart { wb, sheet, index })?)),
                _ => Err(HostError::new(438, format!("ChartObject does not support '{name}'"))),
            },
            Obj::Chart { wb, sheet, index } => match name {
                "charttype" => Ok(Some(Value::Long(
                    self.workbooks[wb].sheets[sheet].charts[index].chart_type,
                ))),
                "hastitle" => Ok(Some(Value::Boolean(
                    self.workbooks[wb].sheets[sheet].charts[index].title.is_some(),
                ))),
                "charttitle" => Ok(Some(self.alloc(Obj::ChartTitle { wb, sheet, index })?)),
                "setsourcedata" => {
                    let src = arguments
                        .first()
                        .ok_or_else(|| HostError::new(449, "SetSourceData requires Source"))?;
                    let (_, r1, c1, r2, c2) = self.extract_range_coords(wb, sheet, None, src)?;
                    let addr = format!("{}:{}", format_a1(r1, c1, true, true), format_a1(r2, c2, true, true));
                    self.workbooks[wb].sheets[sheet].charts[index].source_range = Some(addr);
                    Ok(Some(Value::Empty))
                }
                _ => Err(HostError::new(438, format!("Chart does not support '{name}'"))),
            },
            Obj::ChartTitle { wb, sheet, index } => match name {
                "text" => Ok(Some(Value::Text(
                    self.workbooks[wb].sheets[sheet].charts[index]
                        .title
                        .clone()
                        .unwrap_or_default(),
                ))),
                _ => Err(HostError::new(438, format!("ChartTitle does not support '{name}'"))),
            },
            Obj::PivotTables { wb, sheet } => match name {
                "count" => Ok(Some(Value::Long(
                    self.workbooks[wb].sheets[sheet].pivots.len() as i32,
                ))),
                "item" => self.default_member(object, arguments),
                _ => Err(HostError::new(438, format!("PivotTables does not support '{name}'"))),
            },
            Obj::PivotTable { wb, sheet, index } => match name {
                "name" => Ok(Some(Value::Text(
                    self.workbooks[wb].sheets[sheet].pivots[index].name.clone(),
                ))),
                "refreshtable" => {
                    let pname = self.workbooks[wb].sheets[sheet].pivots[index].name.clone();
                    let sname = self.sheet_name(wb, sheet);
                    self.workbooks[wb].sheets[sheet].pivots[index].refreshed = true;
                    self.record(wb, HostMutation::RefreshPivot { sheet: sname, name: pname });
                    Ok(Some(Value::Boolean(true)))
                }
                "tablerange1" => {
                    let p = &self.workbooks[wb].sheets[sheet].pivots[index];
                    Ok(Some(self.alloc(Obj::Range {
                        wb,
                        sheet,
                        r1: p.r1,
                        c1: p.c1,
                        r2: p.r2,
                        c2: p.c2,
                    })?))
                }
                _ => Err(HostError::new(438, format!("PivotTable does not support '{name}'"))),
            },
            Obj::Shapes { wb, sheet } => match name {
                "count" => Ok(Some(Value::Long(
                    self.workbooks[wb].sheets[sheet].shapes.len() as i32,
                ))),
                "item" => self.default_member(object, arguments),
                "addshape" | "addtextbox" => {
                    self.ensure_sheet_structure_writable(wb, sheet)?;
                    let kind = arguments.first().and_then(try_i32).unwrap_or(1);
                    let left = arguments.get(1).and_then(try_f64).unwrap_or(10.0);
                    let top = arguments.get(2).and_then(try_f64).unwrap_or(10.0);
                    let width = arguments.get(3).and_then(try_f64).unwrap_or(120.0);
                    let height = arguments.get(4).and_then(try_f64).unwrap_or(40.0);
                    let idx = self.workbooks[wb].sheets[sheet].shapes.len();
                    let sh_name = format!("Shape {}", idx + 1);
                    let sname = self.sheet_name(wb, sheet);
                    self.workbooks[wb].sheets[sheet].shapes.push(ShapeSnapshot {
                        name: sh_name.clone(),
                        shape_kind: kind,
                        left,
                        top,
                        width,
                        height,
                        text: String::new(),
                    });
                    self.record(
                        wb,
                        HostMutation::AddShape {
                            sheet: sname,
                            name: sh_name,
                            shape_kind: kind,
                            left,
                            top,
                            width,
                            height,
                            text: String::new(),
                        },
                    );
                    Ok(Some(self.alloc(Obj::Shape { wb, sheet, index: idx })?))
                }
                _ => Err(HostError::new(438, format!("Shapes does not support '{name}'"))),
            },
            Obj::Shape { wb, sheet, index } => {
                let sh = self.workbooks[wb].sheets[sheet]
                    .shapes
                    .get(index)
                    .cloned()
                    .ok_or_else(|| HostError::new(9, "Shape index out of range"))?;
                match name {
                    "name" => Ok(Some(Value::Text(sh.name))),
                    "left" => Ok(Some(Value::Double(sh.left))),
                    "top" => Ok(Some(Value::Double(sh.top))),
                    "width" => Ok(Some(Value::Double(sh.width))),
                    "height" => Ok(Some(Value::Double(sh.height))),
                    "textframe" | "textframe2" => {
                        Ok(Some(self.alloc(Obj::TextFrame { wb, sheet, index })?))
                    }
                    "delete" => {
                        self.ensure_sheet_structure_writable(wb, sheet)?;
                        let sname = self.sheet_name(wb, sheet);
                        let removed = self.workbooks[wb].sheets[sheet].shapes.remove(index);
                        self.record(wb, HostMutation::DeleteShape { sheet: sname, name: removed.name });
                        Ok(Some(Value::Empty))
                    }
                    _ => Err(HostError::new(438, format!("Shape does not support '{name}'"))),
                }
            }
            Obj::TextFrame { wb, sheet, index } => match name {
                "characters" | "textrange" => {
                    Ok(Some(self.alloc(Obj::ShapeCharacters { wb, sheet, index })?))
                }
                _ => Err(HostError::new(438, format!("TextFrame does not support '{name}'"))),
            },
            Obj::ShapeCharacters { wb, sheet, index } => match name {
                "text" => Ok(Some(Value::Text(
                    self.workbooks[wb].sheets[sheet].shapes[index].text.clone(),
                ))),
                _ => Err(HostError::new(438, format!("ShapeCharacters does not support '{name}'"))),
            },
            Obj::PageSetup { wb, sheet } => {
                let ps = &self.workbooks[wb].sheets[sheet].page_setup;
                match name {
                    "orientation" => Ok(Some(Value::Long(ps.orientation))),
                    "papersize" => Ok(Some(Value::Long(ps.paper_size))),
                    "fittopageswide" => Ok(Some(match ps.fit_wide {
                        Some(v) => Value::Long(v),
                        None => Value::Boolean(false),
                    })),
                    "fittopagestall" => Ok(Some(match ps.fit_tall {
                        Some(v) => Value::Long(v),
                        None => Value::Boolean(false),
                    })),
                    "printarea" => Ok(Some(Value::Text(ps.print_area.clone()))),
                    "centerheader" => Ok(Some(Value::Text(ps.center_header.clone()))),
                    "centerfooter" => Ok(Some(Value::Text(ps.center_footer.clone()))),
                    "leftmargin" => Ok(Some(Value::Double(ps.left_margin))),
                    "rightmargin" => Ok(Some(Value::Double(ps.right_margin))),
                    "topmargin" => Ok(Some(Value::Double(ps.top_margin))),
                    "bottommargin" => Ok(Some(Value::Double(ps.bottom_margin))),
                    _ => Err(HostError::new(438, format!("PageSetup does not support '{name}'"))),
                }
            }
            Obj::Names { wb, sheet } => match name {
                "count" => Ok(Some(Value::Long(self.workbooks[wb].defined_names.len() as i32))),
                "item" => self.default_member(object, arguments),
                "add" => {
                    if self.workbooks[wb].read_only {
                        return Err(HostError::new(1004, "Workbook is read-only"));
                    }
                    let dname = arguments
                        .first()
                        .map(|v| v.text())
                        .ok_or_else(|| HostError::new(449, "Names.Add requires Name"))?;
                    if (2..NAMES_ADD_R1C1).any(|i| arguments.get(i).is_some_and(|v| !matches!(v, Value::Missing))) {
                        return Err(HostError::new(450, "Names.Add takes Name, RefersTo and RefersToR1C1 only"));
                    }
                    let given = |i: usize| arguments.get(i).filter(|v| !matches!(v, Value::Missing)).map(Value::text);
                    let refers = match (given(1), given(NAMES_ADD_R1C1)) {
                        (Some(refers), _) => refers,
                        (None, Some(r1c1)) => name_from_r1c1(&r1c1)?,
                        (None, None) => return Err(HostError::new(449, "Names.Add requires RefersTo")),
                    };
                    let scope_sheet = sheet.map(|si| self.sheet_name(wb, si));
                    let idx = self.define_name(wb, DefinedNameSnapshot { name: dname, refers_to: refers, scope_sheet });
                    Ok(Some(self.alloc(Obj::Name { wb, index: idx })?))
                }
                _ => Err(HostError::new(438, format!("Names does not support '{name}'"))),
            },
            Obj::Name { wb, index } => {
                let dn = self.workbooks[wb]
                    .defined_names
                    .get(index)
                    .cloned()
                    .map(|d| self.name_seen(wb, d))
                    .ok_or_else(|| HostError::new(9, "DefinedName index out of range"))?;
                match name {
                    "name" => Ok(Some(Value::Text(dn.name))),
                    "refersto" | "value" => Ok(Some(Value::Text(dn.refers_to))),
                    "referstorange" => Ok(Some(self.resolve_range(
                        wb,
                        self.workbooks[wb].active_sheet,
                        None,
                        &[Value::Text(dn.refers_to)],
                    )?)),
                    "delete" => {
                        let removed = self.workbooks[wb].defined_names.remove(index);
                        // The names after it move: what the macro holds of them follows.
                        for obj in &mut self.objects {
                            match obj {
                                Obj::Name { wb: of, index: i } if *of == wb && *i == index => *obj = Obj::Deleted,
                                Obj::Name { wb: of, index: i } if *of == wb && *i > index => *i -= 1,
                                _ => {}
                            }
                        }
                        self.record(wb, HostMutation::DeleteDefinedName { name: removed.name, scope_sheet: removed.scope_sheet });
                        Ok(Some(Value::Empty))
                    }
                    _ => Err(HostError::new(438, format!("Name does not support '{name}'"))),
                }
            }
            Obj::Comment { wb, sheet, row, col, threaded } => match name {
                "text" => {
                    if let Some(new_text) = arguments.first().filter(|v| !matches!(v, Value::Missing)) {
                        self.ensure_writable(wb, sheet, row, col, row, col)?;
                        let txt = new_text.text();
                        let sname = self.sheet_name(wb, sheet);
                        let cell = get_or_insert_cell_mut(&mut self.workbooks[wb].sheets[sheet], row, col);
                        if threaded {
                            cell.threaded_comment = Some(txt.clone());
                        } else {
                            cell.comment = Some(txt.clone());
                        }
                        self.record(
                            wb,
                            HostMutation::SetComment {
                                sheet: sname,
                                row,
                                col,
                                text: Some(txt.clone()),
                                threaded,
                            },
                        );
                        return Ok(Some(Value::Text(txt)));
                    }
                    let txt = self.workbooks[wb].sheets[sheet]
                        .cells
                        .iter()
                        .find(|c| c.row == row && c.col == col)
                        .and_then(|c| {
                            if threaded {
                                c.threaded_comment.clone()
                            } else {
                                c.comment.clone()
                            }
                        })
                        .unwrap_or_default();
                    Ok(Some(Value::Text(txt)))
                }
                "delete" => {
                    self.ensure_writable(wb, sheet, row, col, row, col)?;
                    let sname = self.sheet_name(wb, sheet);
                    if let Some(cell) = find_cell_mut(&mut self.workbooks[wb].sheets[sheet], row, col) {
                        if threaded {
                            cell.threaded_comment = None;
                        } else {
                            cell.comment = None;
                        }
                    }
                    self.record(
                        wb,
                        HostMutation::SetComment {
                            sheet: sname,
                            row,
                            col,
                            text: None,
                            threaded,
                        },
                    );
                    Ok(Some(Value::Empty))
                }
                _ => Err(HostError::new(438, format!("Comment does not support '{name}'"))),
            },
            Obj::WorksheetFunction => Ok(Some(self.eval_worksheet_function(name, arguments)?)),
            Obj::Deleted => Ok(None),
        }
    }

    fn set_member(
        &mut self,
        object: ObjectHandle,
        name: &str,
        arguments: &[Value],
        value: Value,
    ) -> Result<(), HostError> {
        if self.sandbox_objects.set_member(object, name, value.clone())? {
            return Ok(());
        }
        if self.msxml_objects.set_member(object, name, value.clone())? {
            return Ok(());
        }
        if self.array_lists.contains_handle(object) {
            let _ = self.array_lists.set_member(object, name, arguments, value)?;
            return Ok(());
        }
        let Some(obj) = self.get_obj(object) else {
            return Err(HostError::new(438, "Unknown host object"));
        };
        self.check_call(&obj, name, true, true)?;
        match obj {
            Obj::Application => match name {
                "screenupdating" => {
                    self.screen_updating = value_truthy(&value);
                    Ok(())
                }
                "displayalerts" => {
                    self.display_alerts = value_truthy(&value);
                    Ok(())
                }
                "enableevents" => {
                    self.enable_events = value_truthy(&value);
                    Ok(())
                }
                "calculation" => {
                    self.calculation = value_to_i32(&value)?;
                    Ok(())
                }
                "statusbar" => {
                    self.status_bar = value.text();
                    Ok(())
                }
                "cutcopymode" => {
                    if !value_truthy(&value) {
                        self.clipboard = None;
                    }
                    Ok(())
                }
                _ => Err(HostError::new(438, format!("Application.{name} is not writable"))),
            },
            Obj::Worksheet { wb, sheet } => match name {
                "name" => {
                    self.ensure_sheet_structure_writable(wb, sheet)?;
                    let new_name = value.text();
                    if new_name.trim().is_empty() {
                        return Err(HostError::new(1004, "Worksheet name cannot be empty"));
                    }
                    if self.workbooks[wb].sheets.iter().enumerate().any(|(i, s)| i != sheet && s.name.eq_ignore_ascii_case(&new_name)) {
                        return Err(HostError::new(1004, format!("The name '{new_name}' is already taken by another sheet")));
                    }
                    let old_name = self.sheet_name(wb, sheet);
                    // The formulas and the names follow the sheet, as in the editor.
                    let book = &mut self.workbooks[wb];
                    let names: Vec<String> = book.sheets.iter().map(|s| s.name.clone()).collect();
                    let formulas = book.sheets.iter_mut().flat_map(|s| s.cells.iter_mut().filter_map(|c| c.formula.as_mut()));
                    for f in formulas.chain(book.defined_names.iter_mut().map(|n| &mut n.refers_to)) {
                        *f = format!("={}", formula::rename_sheet_in(f.strip_prefix('=').unwrap_or(f), &names, &old_name, &new_name));
                    }
                    for scope in book.defined_names.iter_mut().filter_map(|n| n.scope_sheet.as_mut()).filter(|s| **s == old_name) {
                        scope.clone_from(&new_name);
                    }
                    self.workbooks[wb].sheets[sheet].name = new_name.clone();
                    self.record(wb, HostMutation::RenameSheet { old_name, new_name });
                    Ok(())
                }
                "visible" => {
                    self.ensure_sheet_structure_writable(wb, sheet)?;
                    let visible = match value {
                        Value::Boolean(true) => -1,
                        Value::Boolean(false) => 0,
                        _ => value_to_i32(&value)?,
                    };
                    if self.workbooks[wb].applied_by_editor && visible != self.workbooks[wb].sheets[sheet].visible {
                        return Err(HostError::new(1004, "Hiding or showing a sheet is not supported yet by a macro"));
                    }
                    self.workbooks[wb].sheets[sheet].visible = visible;
                    Ok(())
                }
                _ => Err(HostError::new(438, format!("Worksheet.{name} is not writable"))),
            },
            Obj::Range { wb, sheet, r1, c1, r2, c2 } => {
                self.set_range_member(RangeRect { wb, sheet, r1, c1, r2, c2 }, name, value)
            }
            Obj::Font { wb, sheet, r1, c1, r2, c2 } => {
                self.ensure_writable(wb, sheet, r1, c1, r2, c2)?;
                let sname = self.sheet_name(wb, sheet);
                for r in r1..=r2 {
                    for c in c1..=c2 {
                        let cell =
                            get_or_insert_cell_mut(&mut self.workbooks[wb].sheets[sheet], r, c);
                        let (mut bold, mut italic, mut fname, mut fsize, mut fcolor) =
                            (None, None, None, None, None);
                        match name {
                            "bold" => {
                                let b = value_truthy(&value);
                                cell.bold = Some(b);
                                bold = Some(b);
                            }
                            "italic" => {
                                let b = value_truthy(&value);
                                cell.italic = Some(b);
                                italic = Some(b);
                            }
                            "name" => {
                                let s = value.text();
                                cell.font_name = Some(s.clone());
                                fname = Some(s);
                            }
                            "size" => {
                                let sz = try_f64(&value)
                                    .ok_or_else(|| HostError::new(13, "Font.Size must be numeric"))?;
                                cell.font_size = Some(sz);
                                fsize = Some(sz);
                            }
                            "color" => {
                                let rgb = ole_color_to_rgb(value_to_i32(&value)? as u32);
                                cell.font_color = Some(rgb);
                                fcolor = Some(rgb);
                            }
                            _ => return Err(HostError::new(438, format!("Font.{name} is not writable"))),
                        }
                        self.record(
                            wb,
                            HostMutation::SetCellStyle {
                                sheet: sname.clone(),
                                row: r,
                                col: c,
                                bold,
                                italic,
                                font_name: fname,
                                font_size: fsize,
                                font_color: fcolor,
                                fill_color: None,
                                number_format: None,
                                border_style: None,
                            },
                        );
                    }
                }
                Ok(())
            }
            Obj::Interior { wb, sheet, r1, c1, r2, c2 } => {
                self.ensure_writable(wb, sheet, r1, c1, r2, c2)?;
                let sname = self.sheet_name(wb, sheet);
                let rgb = match name {
                    "color" => Some(ole_color_to_rgb(value_to_i32(&value)? as u32)),
                    "colorindex" => {
                        let idx = value_to_i32(&value)?;
                        if idx == -4142 { None } else { Some(color_index_to_rgb(idx)) }
                    }
                    _ => return Err(HostError::new(438, format!("Interior.{name} is not writable"))),
                };
                for r in r1..=r2 {
                    for c in c1..=c2 {
                        let cell =
                            get_or_insert_cell_mut(&mut self.workbooks[wb].sheets[sheet], r, c);
                        cell.fill_color = rgb;
                        self.record(
                            wb,
                            HostMutation::SetCellStyle {
                                sheet: sname.clone(),
                                row: r,
                                col: c,
                                bold: None,
                                italic: None,
                                font_name: None,
                                font_size: None,
                                font_color: None,
                                fill_color: rgb,
                                number_format: None,
                                border_style: None,
                            },
                        );
                    }
                }
                Ok(())
            }
            Obj::Borders { wb, sheet, r1, c1, r2, c2 } => {
                self.ensure_writable(wb, sheet, r1, c1, r2, c2)?;
                if name != "linestyle" {
                    return Ok(());
                }
                let style = value_to_i32(&value)?;
                let sname = self.sheet_name(wb, sheet);
                for r in r1..=r2 {
                    for c in c1..=c2 {
                        let cell =
                            get_or_insert_cell_mut(&mut self.workbooks[wb].sheets[sheet], r, c);
                        cell.border_style = Some(style);
                        self.record(
                            wb,
                            HostMutation::SetCellStyle {
                                sheet: sname.clone(),
                                row: r,
                                col: c,
                                bold: None,
                                italic: None,
                                font_name: None,
                                font_size: None,
                                font_color: None,
                                fill_color: None,
                                number_format: None,
                                border_style: Some(style),
                            },
                        );
                    }
                }
                Ok(())
            }
            Obj::Characters { wb, sheet, row, col, start, len } => {
                if name != "text" {
                    return Err(HostError::new(438, format!("Characters.{name} is not writable")));
                }
                self.ensure_writable(wb, sheet, row, col, row, col)?;
                if self.has_formula(wb, sheet, (row, col, row, col)) {
                    return Err(HostError::new(1004, "Characters.Text cannot be set in a cell with a formula"));
                }
                let full = json_to_vba(&self.get_cell_val(wb, sheet, row, col)).text();
                let chars: Vec<char> = full.chars().collect();
                let s_idx = start.saturating_sub(1).min(chars.len());
                let e_idx = match len {
                    Some(l) => (s_idx + l).min(chars.len()),
                    None => chars.len(),
                };
                let mut rebuilt = String::new();
                for &ch in &chars[..s_idx] {
                    rebuilt.push(ch);
                }
                rebuilt.push_str(&value.text());
                for &ch in &chars[e_idx..] {
                    rebuilt.push(ch);
                }
                self.set_cell_value_internal(wb, sheet, row, col, CellValJson::Text(rebuilt));
                Ok(())
            }
            Obj::ListObject { wb, sheet, index } => match name {
                "name" => {
                    self.workbooks[wb].sheets[sheet].tables[index].name = value.text();
                    Ok(())
                }
                "showtotals" => {
                    self.workbooks[wb].sheets[sheet].tables[index].show_totals = value_truthy(&value);
                    Ok(())
                }
                _ => Err(HostError::new(438, format!("ListObject.{name} is not writable"))),
            },
            Obj::Chart { wb, sheet, index } => match name {
                "charttype" => {
                    self.workbooks[wb].sheets[sheet].charts[index].chart_type = value_to_i32(&value)?;
                    Ok(())
                }
                "hastitle" => {
                    if value_truthy(&value) {
                        let ch = &mut self.workbooks[wb].sheets[sheet].charts[index];
                        if ch.title.is_none() {
                            ch.title = Some("Chart Title".to_owned());
                        }
                    } else {
                        self.workbooks[wb].sheets[sheet].charts[index].title = None;
                    }
                    Ok(())
                }
                _ => Err(HostError::new(438, format!("Chart.{name} is not writable"))),
            },
            Obj::ChartTitle { wb, sheet, index } => {
                if name == "text" {
                    self.workbooks[wb].sheets[sheet].charts[index].title = Some(value.text());
                    return Ok(());
                }
                Err(HostError::new(438, format!("ChartTitle.{name} is not writable")))
            }
            Obj::Shape { wb, sheet, index } => {
                let sh = &mut self.workbooks[wb].sheets[sheet].shapes[index];
                match name {
                    "name" => sh.name = value.text(),
                    "left" => sh.left = try_f64(&value).unwrap_or(sh.left),
                    "top" => sh.top = try_f64(&value).unwrap_or(sh.top),
                    "width" => sh.width = try_f64(&value).unwrap_or(sh.width),
                    "height" => sh.height = try_f64(&value).unwrap_or(sh.height),
                    _ => return Err(HostError::new(438, format!("Shape.{name} is not writable"))),
                }
                Ok(())
            }
            Obj::ShapeCharacters { wb, sheet, index } => {
                if name == "text" {
                    self.workbooks[wb].sheets[sheet].shapes[index].text = value.text();
                    return Ok(());
                }
                Err(HostError::new(438, format!("ShapeCharacters.{name} is not writable")))
            }
            Obj::Name { wb, index } => {
                if self.workbooks[wb].read_only {
                    return Err(HostError::new(1004, "Workbook is read-only"));
                }
                let Some(mut entry) = self.workbooks[wb].defined_names.get(index).cloned() else {
                    return Err(HostError::new(9, "DefinedName index out of range"));
                };
                entry.refers_to = match name {
                    "refersto" | "value" => value.text(),
                    "referstor1c1" => name_from_r1c1(&value.text())?,
                    _ => return Err(HostError::new(438, format!("Name does not support setting '{name}'"))),
                };
                self.define_name(wb, entry);
                Ok(())
            }
            Obj::PageSetup { wb, sheet } => {
                self.ensure_sheet_structure_writable(wb, sheet)?;
                let ps = &mut self.workbooks[wb].sheets[sheet].page_setup;
                match name {
                    "orientation" => ps.orientation = value_to_i32(&value)?,
                    "papersize" => ps.paper_size = value_to_i32(&value)?,
                    "fittopageswide" => {
                        ps.fit_wide = if matches!(value, Value::Boolean(false)) {
                            None
                        } else {
                            Some(value_to_i32(&value)?)
                        };
                    }
                    "fittopagestall" => {
                        ps.fit_tall = if matches!(value, Value::Boolean(false)) {
                            None
                        } else {
                            Some(value_to_i32(&value)?)
                        };
                    }
                    "printarea" => ps.print_area = value.text(),
                    "centerheader" => ps.center_header = value.text(),
                    "centerfooter" => ps.center_footer = value.text(),
                    "leftmargin" => ps.left_margin = try_f64(&value).unwrap_or(ps.left_margin),
                    "rightmargin" => ps.right_margin = try_f64(&value).unwrap_or(ps.right_margin),
                    "topmargin" => ps.top_margin = try_f64(&value).unwrap_or(ps.top_margin),
                    "bottommargin" => ps.bottom_margin = try_f64(&value).unwrap_or(ps.bottom_margin),
                    _ => return Err(HostError::new(438, format!("PageSetup.{name} is not writable"))),
                }
                let setup_clone = self.workbooks[wb].sheets[sheet].page_setup.clone();
                let sname = self.sheet_name(wb, sheet);
                self.record(
                    wb,
                    HostMutation::SetPageSetup {
                        sheet: sname,
                        setup: setup_clone,
                    },
                );
                Ok(())
            }
            _ => Err(HostError::new(
                438,
                format!("Object does not support writable property '{name}'"),
            )),
        }
    }

    fn default_member(
        &mut self,
        object: ObjectHandle,
        arguments: &[Value],
    ) -> Result<Option<Value>, HostError> {
        if let Some(res) = self.msxml_objects.member(object, "", arguments)? {
            return Ok(Some(res));
        }
        if self.array_lists.contains_handle(object) {
            return self.array_lists.default_member(object, arguments);
        }
        let Some(obj) = self.get_obj(object) else {
            return Ok(None);
        };
        self.check_call(&obj, "", false, false)?;
        match obj {
            Obj::Workbooks => {
                let Some(arg) = arguments.first() else {
                    return Err(HostError::new(450, "Workbooks requires an index or name"));
                };
                let open: Vec<usize> = (0..self.workbooks.len()).filter(|i| !self.closed.contains(i)).collect();
                let idx = match arg {
                    Value::Text(name) => open
                        .iter()
                        .copied()
                        .find(|&i| self.workbooks[i].name.eq_ignore_ascii_case(name))
                        .ok_or_else(|| HostError::new(9, format!("Workbook '{name}' not found")))?,
                    _ => {
                        let i = value_to_i32(arg)?;
                        if i < 1 || (i as usize) > open.len() {
                            return Err(HostError::new(9, "Workbook index out of range"));
                        }
                        open[(i - 1) as usize]
                    }
                };
                Ok(Some(self.alloc(Obj::Workbook(idx))?))
            }
            Obj::Worksheets { wb, all } => {
                let Some(arg) = arguments.first() else {
                    return Err(HostError::new(450, "Worksheets requires an index or name"));
                };
                let si = self.resolve_sheet_index(wb, all, arg)?;
                Ok(Some(self.alloc(Obj::Worksheet { wb, sheet: si })?))
            }
            Obj::Range { wb, sheet, r1, c1, r2, c2 } => {
                if arguments.is_empty() {
                    self.range_member(RangeRect { wb, sheet, r1, c1, r2, c2 }, "value", &[])
                } else {
                    Ok(Some(self.resolve_cells(
                        wb,
                        sheet,
                        (r1, c1),
                        Some(c2 - c1 + 1),
                        arguments,
                    )?))
                }
            }
            Obj::ListObjects { wb, sheet } => {
                let Some(arg) = arguments.first() else {
                    return Err(HostError::new(450, "ListObjects requires an index or name"));
                };
                let tables = &self.workbooks[wb].sheets[sheet].tables;
                let idx = match arg {
                    Value::Text(n) => tables
                        .iter()
                        .position(|t| t.name.eq_ignore_ascii_case(n))
                        .ok_or_else(|| HostError::new(9, format!("ListObject '{n}' not found")))?,
                    _ => {
                        let i = value_to_i32(arg)?;
                        if i < 1 || (i as usize) > tables.len() {
                            return Err(HostError::new(9, "ListObject index out of range"));
                        }
                        (i - 1) as usize
                    }
                };
                Ok(Some(self.alloc(Obj::ListObject { wb, sheet, index: idx })?))
            }
            Obj::ChartObjects { wb, sheet } => {
                let Some(arg) = arguments.first() else {
                    return Err(HostError::new(450, "ChartObjects requires an index or name"));
                };
                let charts = &self.workbooks[wb].sheets[sheet].charts;
                let idx = match arg {
                    Value::Text(n) => charts
                        .iter()
                        .position(|c| c.name.eq_ignore_ascii_case(n))
                        .ok_or_else(|| HostError::new(9, format!("ChartObject '{n}' not found")))?,
                    _ => {
                        let i = value_to_i32(arg)?;
                        if i < 1 || (i as usize) > charts.len() {
                            return Err(HostError::new(9, "ChartObject index out of range"));
                        }
                        (i - 1) as usize
                    }
                };
                Ok(Some(self.alloc(Obj::ChartObject { wb, sheet, index: idx })?))
            }
            Obj::PivotTables { wb, sheet } => {
                let Some(arg) = arguments.first() else {
                    return Err(HostError::new(450, "PivotTables requires an index or name"));
                };
                let pivots = &self.workbooks[wb].sheets[sheet].pivots;
                let idx = match arg {
                    Value::Text(n) => pivots
                        .iter()
                        .position(|p| p.name.eq_ignore_ascii_case(n))
                        .ok_or_else(|| HostError::new(9, format!("PivotTable '{n}' not found")))?,
                    _ => {
                        let i = value_to_i32(arg)?;
                        if i < 1 || (i as usize) > pivots.len() {
                            return Err(HostError::new(9, "PivotTable index out of range"));
                        }
                        (i - 1) as usize
                    }
                };
                Ok(Some(self.alloc(Obj::PivotTable { wb, sheet, index: idx })?))
            }
            Obj::Shapes { wb, sheet } => {
                let Some(arg) = arguments.first() else {
                    return Err(HostError::new(450, "Shapes requires an index or name"));
                };
                let shapes = &self.workbooks[wb].sheets[sheet].shapes;
                let idx = match arg {
                    Value::Text(n) => shapes
                        .iter()
                        .position(|s| s.name.eq_ignore_ascii_case(n))
                        .ok_or_else(|| HostError::new(9, format!("Shape '{n}' not found")))?,
                    _ => {
                        let i = value_to_i32(arg)?;
                        if i < 1 || (i as usize) > shapes.len() {
                            return Err(HostError::new(9, "Shape index out of range"));
                        }
                        (i - 1) as usize
                    }
                };
                Ok(Some(self.alloc(Obj::Shape { wb, sheet, index: idx })?))
            }
            Obj::Names { wb, sheet } => {
                let own = sheet.map(|si| self.sheet_name(wb, si));
                let Some(arg) = arguments.first() else {
                    return Err(HostError::new(450, "Names requires an index or name"));
                };
                let names = &self.workbooks[wb].defined_names;
                let idx = match arg {
                    // (Of a sheet's names, its own one before the workbook's of the same name.)
                    Value::Text(n) => names
                        .iter()
                        .position(|d| own.is_some() && d.scope_sheet == own && d.name.eq_ignore_ascii_case(n))
                        .or_else(|| names.iter().position(|d| d.name.eq_ignore_ascii_case(n)))
                        .ok_or_else(|| HostError::new(9, format!("Name '{n}' not found")))?,
                    _ => {
                        let i = value_to_i32(arg)?;
                        if i < 1 || (i as usize) > names.len() {
                            return Err(HostError::new(9, "Name index out of range"));
                        }
                        (i - 1) as usize
                    }
                };
                Ok(Some(self.alloc(Obj::Name { wb, index: idx })?))
            }
            _ => Ok(None),
        }
    }

    fn set_default_member(
        &mut self,
        object: ObjectHandle,
        arguments: &[Value],
        value: Value,
    ) -> Result<(), HostError> {
        if self.array_lists.contains_handle(object) {
            let _ = self.array_lists.set_default_member(object, arguments, value)?;
            return Ok(());
        }
        let Some(obj) = self.get_obj(object) else {
            return Err(HostError::new(438, "Object has no writable default member"));
        };
        self.check_call(&obj, "", true, true)?;
        if let Obj::Range { wb, sheet, r1, c1, r2, c2 } = obj {
            if arguments.is_empty() {
                return self.set_range_member(RangeRect { wb, sheet, r1, c1, r2, c2 }, "value", value);
            }
            let target = self.resolve_cells(wb, sheet, (r1, c1), Some(c2 - c1 + 1), arguments)?;
            if let Value::Object(th) = target
                && let Some(Obj::Range { r1: tr1, c1: tc1, r2: tr2, c2: tc2, .. }) = self.get_obj(th) {
                    return self.set_range_member(
                        RangeRect { wb, sheet, r1: tr1, c1: tc1, r2: tr2, c2: tc2 },
                        "value",
                        value,
                    );
                }
        }
        Err(HostError::new(438, "Object has no writable default member"))
    }

    fn collection_items(&mut self, object: ObjectHandle) -> Result<Option<Vec<Value>>, HostError> {
        if let Some(items) = self.msxml_objects.iterate(object)? {
            return Ok(Some(items));
        }
        if let Some(items) = self.array_lists.collection_items(object) {
            return Ok(Some(items));
        }
        let Some(obj) = self.get_obj(object) else {
            return Ok(None);
        };
        self.check_call(&obj, "", false, false)?;
        match obj {
            Obj::Worksheets { wb, all } => {
                let n = self.workbooks[wb].sheets.len();
                let mut items = Vec::with_capacity(n);
                for si in (0..n).filter(|&i| all || !self.workbooks[wb].sheets[i].other).collect::<Vec<_>>() {
                    items.push(self.alloc(Obj::Worksheet { wb, sheet: si })?);
                }
                Ok(Some(items))
            }
            Obj::Range { wb, sheet, r1, c1, r2, c2 } => {
                let count = (r2 - r1 + 1) as usize * (c2 - c1 + 1) as usize;
                if count > 16_384 {
                    return Err(HostError::new(7, "For Each over Range exceeds limit"));
                }
                let mut items = Vec::with_capacity(count);
                for r in r1..=r2 {
                    for c in c1..=c2 {
                        items.push(self.alloc(Obj::Range { wb, sheet, r1: r, c1: c, r2: r, c2: c })?);
                    }
                }
                Ok(Some(items))
            }
            _ => Ok(None),
        }
    }

    /// The cells of a range are taken by their number in the range as it is then: rows deleted on the way make it shorter, and the cell that moved into the
    /// place of the one before is passed over (Excel, measured: 1 to 6, 2 and 3 deleted when met: 1, 2, 4, 5, 6).
    fn collection_item_is_next(&mut self, object: ObjectHandle, index: usize, item: &Value) -> Result<bool, HostError> {
        let place = match self.get_obj(object) {
            Some(Obj::Range { wb, sheet, r1, c1, r2, c2 }) => {
                let columns = c2 - c1 + 1;
                let (row, col) = (r1 + index as u32 / columns, c1 + index as u32 % columns);
                (row <= r2).then_some(Obj::Range { wb, sheet, r1: row, c1: col, r2: row, c2: col })
            }
            Some(Obj::Deleted) => None,
            _ => return Ok(true),
        };
        let Some(place) = place else { return Ok(false) };
        if let Value::Object(h) = item
            && let Some(held) = usize::try_from(h.0).ok().and_then(|n| self.objects.get_mut(n.checked_sub(1)?))
        {
            *held = place;
        }
        Ok(true)
    }
}

/// Whether the range `Range.Insert` or `Delete` (`method`) is for is whole rows (true) or whole columns (false). A part of them is refused: Excel shifts the
/// cells beside it only, which is not done here yet, and moving the whole rows or columns would take cells outside the range (#252).
fn whole_rows(method: &str, (r1, c1, r2, c2): (u32, u32, u32, u32)) -> Result<bool, HostError> {
    if c1 == 0 && c2 >= 16_383 {
        Ok(true)
    } else if r1 == 0 && r2 >= 1_048_575 {
        Ok(false)
    } else {
        Err(HostError::new(1004, format!("Range.{method} is not supported yet for a part of rows or columns; use EntireRow.{method} or EntireColumn.{method}")))
    }
}

fn value_to_i32(v: &Value) -> Result<i32, HostError> {
    try_i32(v).ok_or_else(|| HostError::new(13, "Type mismatch: expected integer"))
}

fn try_i32(v: &Value) -> Option<i32> {
    match v {
        Value::Byte(n) => Some(i32::from(*n)),
        Value::Integer(n) => Some(i32::from(*n)),
        Value::Long(n) => Some(*n),
        Value::LongLong(n) => i32::try_from(*n).ok(),
        Value::Single(f) => Some(f.round() as i32),
        Value::Double(f) => Some(f.round() as i32),
        Value::Boolean(b) => Some(if *b { -1 } else { 0 }),
        Value::Text(s) => s.trim().parse::<i32>().ok(),
        _ => None,
    }
}

fn try_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Byte(n) => Some(f64::from(*n)),
        Value::Integer(n) => Some(f64::from(*n)),
        Value::Long(n) => Some(f64::from(*n)),
        Value::LongLong(n) => Some(*n as f64),
        Value::Single(f) => Some(f64::from(*f)),
        Value::Double(f) => Some(*f),
        Value::Currency(n) => Some(*n as f64 / 10_000.0),
        Value::Text(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

fn value_truthy(v: &Value) -> bool {
    match v {
        Value::Boolean(b) => *b,
        Value::Byte(n) => *n != 0,
        Value::Integer(n) => *n != 0,
        Value::Long(n) => *n != 0,
        Value::LongLong(n) => *n != 0,
        Value::Single(f) => *f != 0.0,
        Value::Double(f) => *f != 0.0,
        Value::Text(s) => s.eq_ignore_ascii_case("true"),
        _ => false,
    }
}

fn value_truthy_default_true(v: &Value) -> bool {
    match v {
        Value::Missing => true,
        other => value_truthy(other),
    }
}

fn ole_color_to_rgb(ole: u32) -> u32 {
    // OLE_COLOR is 0x00BBGGRR; convert to 0x00RRGGBB.
    let r = ole & 0xFF;
    let g = (ole >> 8) & 0xFF;
    let b = (ole >> 16) & 0xFF;
    (r << 16) | (g << 8) | b
}

fn rgb_to_ole_color(rgb: u32) -> u32 {
    let r = (rgb >> 16) & 0xFF;
    let g = (rgb >> 8) & 0xFF;
    let b = rgb & 0xFF;
    (b << 16) | (g << 8) | r
}

fn color_index_to_rgb(idx: i32) -> u32 {
    match idx {
        1 => 0x000000,
        2 => 0xFFFFFF,
        3 => 0xFF0000,
        4 => 0x00FF00,
        5 => 0x0000FF,
        6 => 0xFFFF00,
        7 => 0xFF00FF,
        8 => 0x00FFFF,
        _ => 0xFFFFFF,
    }
}

fn cmp_cell_val(a: &CellValJson, b: &CellValJson) -> Ordering {
    match (a, b) {
        (CellValJson::Empty, CellValJson::Empty) => Ordering::Equal,
        (CellValJson::Empty, _) => Ordering::Greater,
        (_, CellValJson::Empty) => Ordering::Less,
        (CellValJson::Number(x), CellValJson::Number(y)) => x.total_cmp(y),
        (CellValJson::Number(_), _) => Ordering::Less,
        (_, CellValJson::Number(_)) => Ordering::Greater,
        (CellValJson::Text(x), CellValJson::Text(y)) => {
            x.to_lowercase().cmp(&y.to_lowercase())
        }
        (CellValJson::Bool(x), CellValJson::Bool(y)) => x.cmp(y),
        _ => json_to_vba(a).text().cmp(&json_to_vba(b).text()),
    }
}

fn compute_autofill_value(seed: &[CellValJson], idx: usize, fill_type: i32) -> CellValJson {
    if seed.is_empty() {
        return CellValJson::Empty;
    }
    if fill_type == 1 {
        // xlFillCopy
        return seed[idx % seed.len()].clone();
    }
    // Check linear numeric series (2+ numeric values or explicit xlFillSeries with 1 value).
    let nums: Vec<f64> = seed
        .iter()
        .filter_map(|v| match v {
            CellValJson::Number(n) => Some(*n),
            _ => None,
        })
        .collect();
    if nums.len() == seed.len() {
        if nums.len() >= 2 {
            let step = nums[1] - nums[0];
            return CellValJson::Number(nums[0] + step * idx as f64);
        }
        if fill_type == 2 {
            return CellValJson::Number(nums[0] + idx as f64);
        }
        return CellValJson::Number(nums[0]);
    }
    // Check trailing integer pattern (`"Item 1"`, `"Item 2"` -> `"Item 3"`).
    if seed.len() == 1 {
        if let CellValJson::Text(ref s) = seed[0]
            && let Some((prefix, num)) = split_trailing_number(s) {
                return CellValJson::Text(format!("{prefix}{}", num + idx as i64));
            }
    } else if let (CellValJson::Text(s0), CellValJson::Text(s1)) = (&seed[0], &seed[1])
        && let (Some((p0, n0)), Some((p1, n1))) = (split_trailing_number(s0), split_trailing_number(s1))
            && p0 == p1 {
                let step = n1 - n0;
                return CellValJson::Text(format!("{p0}{}", n0 + step * idx as i64));
            }
    seed[idx % seed.len()].clone()
}

fn split_trailing_number(s: &str) -> Option<(&str, i64)> {
    let bytes = s.as_bytes();
    let mut i = bytes.len();
    while i > 0 && bytes[i - 1].is_ascii_digit() {
        i -= 1;
    }
    if i == bytes.len() {
        return None;
    }
    let num = s[i..].parse::<i64>().ok()?;
    Some((&s[..i], num))
}

fn matches_autofilter_criteria(val: &CellValJson, criteria: &str) -> bool {
    let crit = criteria.trim();
    for (op, rest) in [
        (">=", crit.strip_prefix(">=")),
        ("<=", crit.strip_prefix("<=")),
        ("<>", crit.strip_prefix("<>")),
        (">", crit.strip_prefix('>')),
        ("<", crit.strip_prefix('<')),
        ("=", crit.strip_prefix('=')),
    ] {
        if let Some(rhs) = rest {
            let rhs = rhs.trim();
            if let (CellValJson::Number(lhs_n), Ok(rhs_n)) = (val, rhs.parse::<f64>()) {
                return match op {
                    ">=" => *lhs_n >= rhs_n,
                    "<=" => *lhs_n <= rhs_n,
                    "<>" => *lhs_n != rhs_n,
                    ">" => *lhs_n > rhs_n,
                    "<" => *lhs_n < rhs_n,
                    "=" => *lhs_n == rhs_n,
                    _ => false,
                };
            }
            let lhs_s = json_to_vba(val).text().to_lowercase();
            let rhs_s = rhs.to_lowercase();
            return match op {
                "<>" => lhs_s != rhs_s,
                "=" => lhs_s == rhs_s,
                _ => false,
            };
        }
    }
    let lhs = json_to_vba(val).text().to_lowercase();
    lhs == crit.to_lowercase()
}

fn replace_case_insensitive(text: &str, what: &str, replacement: &str) -> Option<String> {
    if what.is_empty() {
        return None;
    }
    let lower_text = text.to_lowercase();
    let lower_what = what.to_lowercase();
    if !lower_text.contains(&lower_what) {
        return None;
    }
    // Only safe when ASCII case folding preserves byte offsets; fall back to char-wise matching otherwise.
    if text.is_ascii() && what.is_ascii() {
        // limit-ok: input cell text already bounded by VBA MAX_TEXT_BYTES
        let mut out = String::with_capacity(text.len());
        let mut cursor = 0;
        while let Some(pos) = lower_text[cursor..].find(&lower_what) {
            out.push_str(&text[cursor..cursor + pos]);
            out.push_str(replacement);
            cursor += pos + what.len();
        }
        out.push_str(&text[cursor..]);
        return Some(out);
    }
    Some(text.replace(what, replacement))
}

fn normalize_wsf_name(name: &str) -> String {
    let upper = name.to_ascii_uppercase();
    match upper.as_str() {
        "STDEV_S" => "STDEV.S".to_owned(),
        "STDEV_P" => "STDEV.P".to_owned(),
        "VAR_S" => "VAR.S".to_owned(),
        "VAR_P" => "VAR.P".to_owned(),
        "RANK_EQ" => "RANK.EQ".to_owned(),
        "RANK_AVG" => "RANK.AVG".to_owned(),
        "CEILING_MATH" => "CEILING.MATH".to_owned(),
        "FLOOR_MATH" => "FLOOR.MATH".to_owned(),
        "NORM_DIST" => "NORM.DIST".to_owned(),
        "NORM_S_DIST" => "NORM.S.DIST".to_owned(),
        "NORM_INV" => "NORM.INV".to_owned(),
        "NORM_S_INV" => "NORM.S.INV".to_owned(),
        "PERCENTILE_INC" => "PERCENTILE.INC".to_owned(),
        "PERCENTILE_EXC" => "PERCENTILE.EXC".to_owned(),
        "QUARTILE_INC" => "QUARTILE.INC".to_owned(),
        "QUARTILE_EXC" => "QUARTILE.EXC".to_owned(),
        _ => upper,
    }
}

fn excel_constant(name: &str) -> Option<i32> {
    Some(match name {
        "xlup" => -4162,
        "xldown" => -4121,
        "xltoleft" => -4159,
        "xltoright" => -4161,
        "xlascending" => 1,
        "xldescending" => 2,
        "xlyes" => 1,
        "xlno" => 2,
        "xlguess" => 0,
        "xlvalues" => -4163,
        "xlformulas" => -4123,
        "xlwhole" => 1,
        "xlpart" => 2,
        "xlbyrows" => 1,
        "xlbycolumns" => 2,
        "xlnext" => 1,
        "xlprevious" => 2,
        "xlshiftdown" => -4121,
        "xlshifttoright" => -4161,
        "xlshiftup" => -4162,
        "xlshifttoleft" => -4159,
        "xlpasteall" => -4104,
        "xlpastevalues" => -4163,
        "xlpasteformats" => -4122,
        "xlpasteformulas" => -4123,
        "xlnone" => -4142,
        "xlcontinuous" => 1,
        "xlthin" => 2,
        "xlmedium" => -4138,
        "xlthick" => 4,
        "xlsolid" => 1,
        "xlautomatic" => -4105,
        "xlportrait" => 1,
        "xllandscape" => 2,
        "xlpaperletter" => 1,
        "xlpapera4" => 9,
        "xlsrcrange" => 1,
        "xlfilldefault" => 0,
        "xlfillcopy" => 1,
        "xlfillseries" => 2,
        "xlcalculationautomatic" => -4105,
        "xlcalculationmanual" => -4135,
        "xlsheetvisible" => -1,
        "xlsheethidden" => 0,
        "xlsheetveryhidden" => 2,
        "xlcolumnclustered" => 51,
        "xlline" => 4,
        "xlpie" => 5,
        "xlbarclustered" => 57,
        "xlarea" => 1,
        "xlxyscatter" => -4169,
        "xlcelltypeconstants" => 2,
        "xlcelltypeformulas" => -4123,
        "xlcelltypeblanks" => 4,
        "msoshaperectangle" => 1,
        "msoshapeoval" => 9,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::whole_rows;

    #[test]
    fn only_whole_rows_and_columns_are_inserted_and_deleted() {
        assert_eq!(whole_rows("Insert", (1, 0, 2, 16_383)).ok(), Some(true));
        assert_eq!(whole_rows("Delete", (0, 1, 1_048_575, 1)).ok(), Some(false));
        for part in [(1, 0, 1, 2), (1, 1, 1, 16_383), (0, 0, 9, 0)] {
            assert_eq!(whole_rows("Delete", part).unwrap_err().number, 1004, "{part:?}");
        }
    }
}
