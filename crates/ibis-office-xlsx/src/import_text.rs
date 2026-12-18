// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! データ > テキスト/CSV から…: a text file read into the sheet as Excel's
//! wizard does: its encoding (自動, UTF-8, Shift_JIS, UTF-16), its delimiter
//! (自動, カンマ, タブ, セミコロン, スペース), the row to start from, each
//! column read as typed (標準), kept as text (文字列: the leading zeros of a
//! code stay), read as a date in a chosen order (日付：YMD・MDY・DMY …) or left out (読み込まない); put from a destination cell, asking
//! before it replaces what is there. (Not a query: the cells do not
//! refresh from the file.)
use crate::shell::chrome::SidebarPanel;
use crate::shell::editor::BaseEditor;
use gpui_kit::component::input::InputState;
use gpui_kit::component::{Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ibis_calc::input::{DateOrder, Typed, parse_date_in_order, parse_imported};
use ibis_doc_model::{CellEdit, CellInput, CellRange, CellValue, Command, SheetCommand, SlideId, StyleChange};
use ibis_formats::csv::{ImportOptions, TextEncoding};
use crate::import_delimited::{delimited_records, read_delimited_bytes};
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
use crate::import_delimited::delimited_table;
use crate::ext::*;

/// How a column is read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ColumnType {
    /// 標準: numbers, dates and formulas as typed.
    #[default]
    Standard,
    /// 文字列: kept as written.
    Text,
    /// 日付: read in the given order of year, month and day (what is not a
    /// date in that order stays text).
    Date(DateOrder),
    /// 読み込まない.
    Skip,
}

impl ColumnType {
    pub(crate) fn next(self) -> Self {
        match self {
            Self::Standard => Self::Text,
            Self::Text => Self::Date(DateOrder::Ymd),
            Self::Date(o) => match DateOrder::ALL.iter().position(|&x| x == o) {
                Some(i) if i + 1 < DateOrder::ALL.len() => Self::Date(DateOrder::ALL[i + 1]),
                _ => Self::Skip,
            },
            Self::Skip => Self::Standard,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Standard => "_xlsx.general",
            Self::Text => "_xlsx.text",
            Self::Date(DateOrder::Ymd) => "_xlsx.date-ymd",
            Self::Date(DateOrder::Mdy) => "_xlsx.date-mdy",
            Self::Date(DateOrder::Dmy) => "_xlsx.date-dmy",
            Self::Date(DateOrder::Dym) => "_xlsx.date-dym",
            Self::Date(DateOrder::Myd) => "_xlsx.date-myd",
            Self::Date(DateOrder::Ydm) => "_xlsx.date-ydm",
            Self::Skip => "_xlsx.do-not-import-column-skip",
        }
    }
}

pub(crate) const ENCODINGS: [(TextEncoding, &str); 4] = [(TextEncoding::Auto, "_shell.auto"), (TextEncoding::Utf8, "UTF-8"), (TextEncoding::ShiftJis, "Shift_JIS"), (TextEncoding::Utf16, "UTF-16")];
const DELIMITERS: [(Option<char>, &str); 5] = [(None, "_shell.auto"), (Some(','), "fix.text-columns.comma"), (Some('\t'), "fix.text-columns.tab"), (Some(';'), "fix.text-columns.semicolon"), (Some(' '), "fix.text-columns.space")];

pub struct ImportTextPanel {
    /// The file's name, and its bytes (read once when picked).
    pub name: Option<String>,
    pub file_path:Entity<InputState>,
    _path_subscription:Subscription,
    pub data: Option<Vec<u8>>,
    pub(crate) encoding: TextEncoding,
    pub(crate) delimiter: Option<char>,
    query: bool,
    headers: bool,
    /// The row to start from (1 for the first).
    pub(crate) start_row: Entity<InputState>,
    /// How each column of the file is read (past the list: 標準).
    pub(crate) columns: Vec<ColumnType>,
    pub(crate) destination: Entity<InputState>,
    /// Fixed-width columns (not delimited), cut before the characters at the positions in `breaks` (empty: found from the text).
    pub(crate) fixed: bool,
    pub(crate) breaks: Entity<InputState>,
    /// Into a new sheet (from its A1) rather than from the destination cell.
    pub(crate) new_sheet: bool,
    /// Asked whether to replace the cells there: the next apply does.
    pub(crate) confirm: bool,
    pub(crate) message: String,
    pub(crate) ui: std::rc::Rc<std::cell::RefCell<std::collections::BTreeMap<String, Bounds<Pixels>>>>,
    slide: SlideId,
}

impl ImportTextPanel {
    fn options(&self, cx: &App) -> ImportOptions {
        let start_row = self.start_row.read(cx).value().trim().parse::<usize>().ok().filter(|&n| n >= 1).unwrap_or(1);
        let fixed = self.fixed.then(|| {
            let mut breaks: Vec<usize> = self.breaks.read(cx).value().split([',', '、', ' ']).filter_map(|p| p.trim().parse::<usize>().ok()).filter(|&n| n > 0).collect();
            breaks.sort();
            breaks.dedup();
            breaks
        });
        ImportOptions { encoding: self.encoding, delimiter: self.delimiter, start_row, fixed }
    }

    fn column(&self, i: usize) -> ColumnType {
        self.columns.get(i).copied().unwrap_or_default()
    }
}

/// The cells a read file puts from `origin`: each field as its column says
/// (the columns left out leave no gap), and the number formats those take.
/// An empty field leaves its cell as it is (no edit).
pub(crate) fn cells_of(rows: &[Vec<String>], columns: &[ColumnType], origin: (u32, u32), date1904: bool) -> (Vec<CellEdit>, Vec<(CellRange, String)>) {
    let mut edits = Vec::new();
    let mut formats = Vec::new();
    for (r, record) in rows.iter().enumerate() {
        let mut to_column = origin.1;
        for (c, field) in record.iter().enumerate() {
            let kind = columns.get(c).copied().unwrap_or_default();
            if kind == ColumnType::Skip {
                continue;
            }
            let row = origin.0 + r as u32;
            let column = to_column;
            to_column += 1;
            if field.is_empty() {
                continue;
            }
            let one = CellRange { first_row: row, last_row: row, first_column: column, last_column: column };
            let input = match kind {
                ColumnType::Text => {
                    formats.push((one, "@".to_string()));
                    CellInput::Value(CellValue::Text(field.clone()))
                }
                ColumnType::Date(order) if parse_date_in_order(field, order, date1904).is_some() => {
                    formats.push((one, "yyyy/m/d".to_string()));
                    CellInput::Value(CellValue::Number(parse_date_in_order(field, order, date1904).unwrap_or_default()))
                }
                ColumnType::Date(_) => {
                    // Not a date in that order: kept as written, as text.
                    formats.push((one, "@".to_string()));
                    CellInput::Value(CellValue::Text(field.clone()))
                }
                _ => match parse_imported(field, date1904) {
                    Typed::Formula(f) => CellInput::Formula(f),
                    Typed::Value(v, format) => {
                        if let Some(code) = format {
                            formats.push((one, code.to_string()));
                        }
                        CellInput::Value(v)
                    }
                },
            };
            edits.push(CellEdit { row, column, input });
        }
    }
    (edits, formats)
}

#[ibis_office_macros::editor_ext(ImportText)]
impl BaseEditor {
    pub(crate) fn open_import_text_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_import_text_panel(window, cx);
        self.pick_import_text_file(window, cx);
    }

    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    pub(crate) fn open_delimited_query(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_import_text_panel(window, cx);
        if let Some(panel) = self.wb_mut().panels.import_text.as_mut() {
            panel.query = true;
        }
        self.pick_import_text_file(window, cx);
    }

    /// The panel, with no file yet.
    pub fn show_import_text_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_cell_edit(cx);
        let Some((column, row)) = self.current_cell() else { return };
        let input = |text: String, placeholder: &'static str, window: &mut Window, cx: &mut Context<Self>| {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(crate::shell::i18n::text(placeholder)));
            input.update(cx, |i, cx| i.set_value(text, window, cx));
            input
        };
        let file_path=input(String::new(),"_xlsx.no-file-chosen",window,cx);
        // Enter in the path loads the file (it does not submit the form): `on_field_enter` marks it as the field's.
        let path_subscription=crate::shell::dialog::on_field_enter(&file_path,window,cx,|e,input,w,cx|{
            e.load_import_text_path(std::path::PathBuf::from(input.read(cx).value().to_string()),w,cx);
        });
        let panel = ImportTextPanel {
            name: None,
            file_path,
            _path_subscription:path_subscription,
            data: None,
            encoding: TextEncoding::Auto,
            delimiter: None,
            query: false,
            headers: true,
            start_row: input("1".into(), "1", window, cx),
            columns: Vec::new(),
            destination: input(ibis_doc_model::cell_name(column, row), "A1", window, cx),
            fixed: false,
            breaks: input(String::new(), "3, 8", window, cx),
            new_sheet: false,
            confirm: false,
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
        state.close_settings();
        state.panels.import_text = Some(panel);
        self.sidebar_open = true;
        cx.notify();
    }

    fn load_import_text_path(&mut self,path:std::path::PathBuf,w:&mut Window,cx:&mut Context<Self>){
        if let Some(p)=self.wb_mut().panels.import_text.as_mut(){p.file_path.update(cx,|i,cx|i.set_value(path.to_string_lossy().into_owned(),w,cx));}
        let for_query = self.sheet_state().and_then(|state| state.panels.import_text.as_ref()).is_some_and(|panel| panel.query);
        let result = if for_query { read_delimited_bytes(&path) } else { std::fs::read(&path).map_err(|error| error.to_string()) };
        match result {
            Ok(data)=>{let name=path.file_name().map(|n|n.to_string_lossy().into_owned()).unwrap_or_default();self.set_import_text_data(name,data,cx);},
            Err(error)=>self.import_text_message(error.to_string(),cx),
        }
    }

    /// Ask for the text file, and read it into the panel.
    pub(crate) fn pick_import_text_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(not(target_family = "wasm"))]
        {
            let picked = cx.prompt_for_paths(PathPromptOptions {
                files: true,
                directories: false, filters: crate::shell::open_filters::subset_filters("file.open-filter.subset.delimited-text", ibis_formats::document_types::PickerSubset::DelimitedText),
                multiple: false,
                prompt: Some(crate::shell::i18n::text("_xlsx.load").to_string().into()),
            });
            cx.spawn_in(window, async move |this, cx| {
                let Ok(Ok(Some(paths))) = picked.await else { return };
                let Some(path) = paths.into_iter().next() else { return };
                this.update_in(cx, |this,w,cx| this.load_import_text_path(path,w,cx)).ok();
            })
            .detach();
        }
        #[cfg(target_family = "wasm")]
        {
            cx.spawn_in(window, async move |this, cx| {
                let Ok(Some((name, data))) = crate::web::pick_file().await else { return };
                this.update(cx, |this, cx| this.set_import_text_data(name, data, cx)).ok();
            })
            .detach();
        }
    }

    /// The text file the panel reads: its name and bytes.
    pub fn set_import_text_data(&mut self, name: String, data: Vec<u8>, cx: &mut Context<Self>) {
        if let Some(p) = self.wb_mut().panels.import_text.as_mut() {
            p.name = Some(name);
            p.data = Some(data);
            p.columns.clear();
            p.confirm = false;
            p.message.clear();
        }
        cx.notify();
    }

    fn import_text_message(&mut self, text: String, cx: &mut Context<Self>) {
        if let Some(p) = self.wb_mut().panels.import_text.as_mut() {
            p.message = text;
        }
        cx.notify();
    }

    pub(crate) fn apply_import_text_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.protection_refuses(crate::protection::Guarded::Cells, cx) {
            return;
        }
        let Some(p) = self.sheet_state().and_then(|s| s.panels.import_text.as_ref()) else { return };
        if p.slide != self.current_slide {
            return self.import_text_message(crate::shell::i18n::text("_xlsx.the-sheet-has-changed-reopen-it").into(), cx);
        }
        let Some(data) = p.data.as_ref() else {
            return self.import_text_message(crate::shell::i18n::text("_xlsx.choose-a-file-to-load").into(), cx);
        };
        #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
        if p.query {
            use ibis_doc_model::query::Source;
            let options = p.options(cx);
            let encoding = ENCODINGS.iter().find(|(encoding, _)| *encoding == options.encoding)
                .map(|(_, id)| *id).unwrap_or("_shell.auto");
            let definition = Source::Delimited {
                name: p.name.clone().unwrap_or_default(), encoding: encoding.into(),
                delimiter: options.delimiter, start_row: options.start_row, headers: p.headers,
            };
            let source = delimited_table(data, &options, p.headers);
            self.finish_external_query(definition, source, None, false, window, cx);
            return;
        }
        let imported = match ibis_formats::csv::import(data, &p.options(cx)) {
            Ok(i) => i,
            Err(e) => return self.import_text_message(e.to_string(), cx),
        };
        let new_sheet = p.new_sheet;
        let destination = if new_sheet {
            CellRange { first_row: 0, first_column: 0, last_row: 0, last_column: 0 }
        } else {
            let Some(destination) = super::dedupe_edit::parse_range(&p.destination.read(cx).value()) else {
                return self.import_text_message(crate::shell::i18n::text("fix.text-columns.enter-destination-cell-e-g").into(), cx);
            };
            destination
        };
        let (confirm, mut slide, columns) = (p.confirm, p.slide, p.columns.clone());
        let date1904 = self.presentation().workbook.as_ref().is_some_and(|w| w.date1904);
        let (edits, formats) = cells_of(&imported.rows, &columns, (destination.first_row, destination.first_column), date1904);
        if edits.is_empty() {
            return self.import_text_message(crate::shell::i18n::text("_xlsx.there-is-no-data-to-load").into(), cx);
        }
        let Some((_, sheet)) = self.current_sheet() else { return };
        let occupied = !new_sheet && edits.iter().any(|e| sheet.cell(e.row, e.column).is_some_and(|c| !c.value.is_empty() || c.formula.is_some()));
        if occupied && !confirm {
            if let Some(p) = self.wb_mut().panels.import_text.as_mut() {
                p.confirm = true;
            }
            return self.import_text_message(crate::shell::i18n::text("_xlsx.there-is-already-data-here-press-load-again-to-r").into(), cx);
        }
        let rows = imported.rows.len();
        // A new sheet after the current one, named for the file, made in the same step as its cells.
        let mut commands = Vec::new();
        if new_sheet {
            let Some(wb) = self.presentation().workbook.clone() else { return };
            let index = wb.sheets.iter().position(|s| s.slide == Some(self.current_slide)).map_or(wb.sheets.len(), |i| i + 1);
            let stem = self.sheet_state().and_then(|s| s.panels.import_text.as_ref()).and_then(|p| p.name.clone()).map(|n| n.rsplit_once('.').map_or(n.clone(), |(a, _)| a.to_string())).filter(|n| !n.is_empty()).unwrap_or_else(|| "Sheet".into());
            let stem: String = stem.chars().filter(|c| !"[]:*?/\\".contains(*c)).take(28).collect();
            let mut n = 1;
            let name = loop {
                let name = if n == 1 { stem.clone() } else { format!("{stem} {n}") };
                if ibis_doc_model::sheet_ops::valid_sheet_name(self.presentation(), &name, None) {
                    break name;
                }
                n += 1;
            };
            slide = self.document.ids().new_slide_id();
            let shape = self.document.ids().new_shape_id();
            commands.push(Command::Sheet(SheetCommand::AddSheet { index, name, sheet: slide, shape }));
        }
        commands.push(Command::Sheet(SheetCommand::SetCells { sheet: slide, edits }));
        for (range, code) in formats {
            commands.push(Command::Sheet(SheetCommand::SetFormat { sheet: slide, ranges: vec![range], change: StyleChange::NumberFormat(code) }));
        }
        if let Err(error) = self.document.execute(commands) {
            return self.import_text_message(error.to_string(), cx);
        }
        if new_sheet {
            self.select_slide(slide, window, cx);
        }
        self.wb_mut().last_fill = None;
        if let Some(p) = self.wb_mut().panels.import_text.as_mut() {
            p.confirm = false;
            if new_sheet {
                p.slide = slide;
            }
        }
        self.import_text_message(crate::shell::i18n::plural("import-text.done", Some(rows as u64), &[("rows", &rows)]), cx);
    }

    pub fn import_text_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let preview: Vec<Vec<String>> = {
            let p = self.sheet_state()?.panels.import_text.as_ref()?;
            let options = p.options(cx);
            if p.query {
                p.data.as_ref().and_then(|data| ibis_formats::csv::decode_as(data, options.encoding).ok())
                    .map_or_else(Vec::new, |text| delimited_records(&text, &options).take(6).collect())
            } else {
            match p.data.as_ref().map(|d| ibis_formats::csv::import(d, &options)) {
                Some(Ok(i)) => i.rows.into_iter().take(6).collect(),
                _ => Vec::new(),
            }
            }
        };
        let p = self.sheet_state()?.panels.import_text.as_ref()?;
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
        type Change = Box<dyn Fn(&mut ImportTextPanel)>;
        let button = |id: String, label: String, change: Change| {
            mark(
                &id.clone(),
                crate::shell::chrome::action_button(SharedString::from(id))
                    .small()
                    .label(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(p) = this.wb_mut().panels.import_text.as_mut() {
                            change(p);
                            p.confirm = false;
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
            )
        };
        let encoding=ENCODINGS.iter().find(|(e,_)|*e==p.encoding).map_or("",|(_,label)|*label);
        let delimiter=DELIMITERS.iter().find(|(d,_)|*d==p.delimiter).map_or("",|(_,label)|*label);
        let encoding_choices=ENCODINGS.into_iter().map(|(encoding,label)|crate::shell::chrome::MenuItem::new("import-encoding-choice",crate::shell::i18n::text(label)).checked(p.encoding==encoding).on(move|e,_,cx|{if let Some(p)=e.wb_mut().panels.import_text.as_mut(){p.encoding=encoding;p.confirm=false;}cx.notify();}).into()).collect();
        let delimiter_choices=DELIMITERS.into_iter().map(|(delimiter,label)|crate::shell::chrome::MenuItem::new("import-delimiter-choice",crate::shell::i18n::text(label)).checked(p.delimiter==delimiter).on(move|e,_,cx|{if let Some(p)=e.wb_mut().panels.import_text.as_mut(){p.delimiter=delimiter;p.confirm=false;}cx.notify();}).into()).collect();
        let mode_choices=[(false,"fix.text-columns.delimiters"),(true,"fix.text-columns.fixed-width")].into_iter().map(|(fixed,label)|crate::shell::chrome::MenuItem::new("import-mode-choice",crate::shell::i18n::text(label)).checked(p.fixed==fixed).on(move|e,_,cx|{if let Some(p)=e.wb_mut().panels.import_text.as_mut(){p.fixed=fixed;p.confirm=false;}cx.notify();}).into()).collect();
        let dropdown=|id:&'static str,label:SharedString,entries|crate::shell::chrome::Dropdown::from_entries(id,label,entries,true,0,&cx.weak_entity()).wide();
        let encoding_label=crate::shell::i18n::format("import-text.encoding", &[("encoding", &"")]).trim_end_matches(['：',':',' ']).to_string();
        let mut body=crate::shell::chrome::panel_form().p_0()
            .child(crate::shell::chrome::text_field_row(crate::shell::i18n::text("_shell.file"),crate::shell::chrome::text_field(&p.file_path).full_width().path_picker("import-text-pick",crate::shell::chrome::PathMode::File,crate::shell::open_filters::subset_filters("file.open-filter.subset.delimited-text",ibis_formats::document_types::PickerSubset::DelimitedText),cx,|e,path,w,cx|e.load_import_text_path(path,w,cx))))
            .child(crate::shell::chrome::dropdown_row(encoding_label,mark("import-text-encoding",dropdown("import-text-encoding",crate::shell::i18n::text(encoding),encoding_choices).into_any_element())))
            .child(crate::shell::chrome::dropdown_row(crate::shell::i18n::text("query.field.separator"),mark("import-text-delimiter",dropdown("import-text-delimiter",crate::shell::i18n::text(delimiter),delimiter_choices).into_any_element())))
            .when(!p.query, |body| body.child(crate::shell::chrome::dropdown_row(crate::shell::i18n::text("fix.series.type"),mark("import-text-fixed",dropdown("import-text-fixed",crate::shell::i18n::text(if p.fixed{"fix.text-columns.fixed-width"}else{"fix.text-columns.delimiters"}),mode_choices).into_any_element()))))
            .child(crate::shell::chrome::text_field_row(crate::shell::i18n::text("_xlsx.start-at-row"),crate::shell::chrome::text_field(&p.start_row).spinner("import-text-start-row",crate::shell::chrome::SpinnerSpec::new(1., 3).range(1.,1_048_576.).integer_only(),cx,|_,_,_,cx|cx.notify())))
            ;
        if p.query {
            let on = p.headers;
            body = body.child(crate::shell::chrome::checkbox_row("", [crate::shell::chrome::checkbox_button(
                "query-delimited-headers",
                crate::shell::i18n::text("query.delimited-headers"),
                on,
                false,
                cx.listener(move |this, _, _, cx| {
                    if let Some(panel) = this.wb_mut().panels.import_text.as_mut() { panel.headers = !on; }
                    cx.notify();
                }),
            )]));
        } else {
        body = body.child(crate::shell::i18n::text("_xlsx.column-data-format-click-to-change"));
        let shown = preview.iter().map(Vec::len).max().unwrap_or(0).min(8);
        let mut types = h_flex().gap_1().flex_wrap();
        for i in 0..shown {
            let kind = p.column(i);
            types = types.child(button(
                format!("import-text-column-{i}"),
                crate::shell::i18n::format("import-text.column", &[("n", &(i + 1)), ("format", &crate::shell::i18n::text(kind.label()))]),
                Box::new(move |p| {
                    if p.columns.len() <= i {
                        p.columns.resize(i + 1, ColumnType::Standard);
                    }
                    p.columns[i] = p.columns[i].next();
                }),
            ));
        }
        body = body.child(types);
        if shown > 0 {
            body = body.child(button(
                "import-text-all-text".into(),
                crate::shell::i18n::text("_xlsx.make-all-columns-text").to_string(),
                Box::new(move |p| {
                    let n = p.data.as_ref().and_then(|d| ibis_formats::csv::import(d, &ImportOptions { encoding: p.encoding, delimiter: p.delimiter, start_row: 1, fixed: p.fixed.then(Vec::new) }).ok()).map_or(0, |i| i.rows.iter().map(Vec::len).max().unwrap_or(0));
                    p.columns = vec![ColumnType::Text; n];
                }),
            ));
        }
        if p.fixed {
            body = body.child(crate::shell::chrome::control_row(crate::shell::i18n::text("import-text.breaks"), mark("breaks", crate::shell::chrome::text_field(&p.breaks).full_width().into_any_element())));
        }
        body = body.child(button(
            "import-text-new-sheet".into(),
            crate::shell::i18n::text(if p.new_sheet { "import-text.to-new-sheet" } else { "import-text.to-this-sheet" }).to_string(),
            Box::new(|p| p.new_sheet = !p.new_sheet),
        ));
        if !p.new_sheet {
            body = body.child(crate::shell::i18n::text("fix.text-columns.destination")).child(mark("destination", super::range_field::local_range_field(&p.destination,"import-text-destination",true,cx).into_any_element()));
        }
        }
        body = body.child(crate::shell::i18n::text("fix.text-columns.preview"));
        // Synthetic spreadsheet headings preserve the first CSV record as data.
        let column_count=preview.iter().map(Vec::len).max().unwrap_or(0);
        let fields=(0..column_count).map(|c|super::dedupe_edit::column_name(c as u32)).collect::<Vec<_>>();
        body=body.child(crate::shell::chrome::sheet_preview("import-text-sheet-preview",&fields,&preview,&self.resources));
        body = body
            .children(crate::shell::chrome::panel_message(&p.message))
            ;
        let panel_terminal_actions = crate::shell::chrome::action_bar().action(mark_action("apply", crate::shell::chrome::ActionDefinition::new("import-text-apply", "", crate::shell::chrome::ActionButtonKind::Primary).label(crate::shell::i18n::text(if p.confirm { "fix.text-columns.replace" } else { "_xlsx.import" })).on_click(cx.listener(|this, _, window, cx| this.apply_import_text_panel(window, cx)))))
            .action(crate::shell::chrome::dialog_cancel_definition(cx));
        Some(SidebarPanel::with_footer(crate::shell::i18n::text("_xlsx.from-text-csv"), body.into_any_element(), panel_terminal_actions))
    }
}
