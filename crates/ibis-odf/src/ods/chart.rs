// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The charts of an `.ods` (an embedded object with `office:chart`, ODF 1.3 chapter 11) as the chart part of
//! the `.xlsx` made from it. The chart is read into the description the old workbooks' charts use
//! (`xls_chart`) and written by it: bars and columns, lines, areas, pies and rings, scatters, radars; their
//! series (the cells they read, or the data table the chart holds), colours, titles, legend and axes.

use std::collections::HashMap;

use roxmltree::Node;

use super::{TABLE, TEXT, attr, children, split_reference};
use ibis_formats::xls_chart::{Axis, Cell, Cells, Chart, Group, Kind, Ref, Series, Source};

const CHART: &str = "urn:oasis:names:tc:opendocument:xmlns:chart:1.0";
const STYLE: &str = super::STYLE;
const OFFICE: &str = super::OFFICE;

ibis_tls::thread_local! {
    /// The number format codes of the charts' axes (`style:data-style-name` of an axis whose `chart:link-data-style-to-source` is false), the index of an axis's format being 1000 + the
    /// place here: the workbook of an ODF chart has no format table of its own for the chart's `Axis::format` to name.
    static AXIS_FORMATS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The index of the format `code` among the axes' (added when new).
fn axis_format_index(code: &str) -> u16 {
    AXIS_FORMATS.with(|formats| {
        let mut formats = formats.borrow_mut();
        let at = formats.iter().position(|f| f == code).unwrap_or_else(|| {
            formats.push(code.to_string());
            formats.len() - 1
        });
        1000 + at as u16
    })
}

/// The sheets of the document by index (a `Ref`'s `ixti`), for reading the cells a series names.
pub(crate) struct OdsCells<'a> {
    pub tables: Vec<(String, Node<'a, 'a>)>,
    /// The number format codes of the cell styles, by the styles' names (what a chart linked to its source shows its values in).
    pub formats: HashMap<String, String>,
}

/// The value of a cell element.
fn cell_value(cell: Node) -> Cell {
    let number = |name: &str| attr(cell, OFFICE, name).and_then(|v| v.parse::<f64>().ok());
    match attr(cell, OFFICE, "value-type") {
        Some("float" | "percentage" | "currency") => number("value").map_or(Cell::Empty, Cell::Number),
        Some("string") => Cell::Text(attr(cell, OFFICE, "string-value").map(str::to_string).unwrap_or_else(|| super::cell_text(cell).0)),
        Some("boolean") => Cell::Number(if attr(cell, OFFICE, "boolean-value") == Some("true") { 1.0 } else { 0.0 }),
        Some("date") => attr(cell, OFFICE, "date-value").and_then(super::date_serial).map_or(Cell::Empty, Cell::Number),
        Some("time") => attr(cell, OFFICE, "time-value").and_then(super::time_serial).map_or(Cell::Empty, Cell::Number),
        _ => Cell::Empty,
    }
}

/// The cell element at (`row`, `column`) of a table (the rows and the cells counted with their repeats).
fn cell_node<'a>(table: Node<'a, 'a>, row: u32, column: u32) -> Option<Node<'a, 'a>> {
    let mut rows: Vec<Node> = Vec::new();
    for g in table.children().filter(|c| c.is_element()) {
        match g.tag_name().name() {
            "table-row" => rows.push(g),
            "table-row-group" | "table-header-rows" | "table-rows" => rows.extend(children(g, TABLE, "table-row")),
            _ => {}
        }
    }
    let mut at = 0u32;
    for r in rows {
        let repeat = attr(r, TABLE, "number-rows-repeated").and_then(|v| v.parse::<u32>().ok()).unwrap_or(1);
        if row < at + repeat {
            let mut c = 0u32;
            for cell in r.children().filter(|n| n.is_element() && matches!(n.tag_name().name(), "table-cell" | "covered-table-cell")) {
                let cr = attr(cell, TABLE, "number-columns-repeated").and_then(|v| v.parse::<u32>().ok()).unwrap_or(1);
                if column < c + cr {
                    return Some(cell);
                }
                c += cr;
            }
            return None;
        }
        at += repeat;
    }
    None
}

/// The number format code of a cell: its style's (`formats`, the cell styles' codes by name, parents and the data styles of styles.xml included), `None` for General.
fn cell_format(cell: Node, formats: &HashMap<String, String>) -> Option<String> {
    formats.get(attr(cell, TABLE, "style-name")?).filter(|code| code.as_str() != "General").cloned()
}

/// The cells of rows `r0..=r1`, columns `c0..=c1` of a table, row by row.
fn table_range(table: Node, r0: u32, r1: u32, c0: u32, c1: u32) -> Vec<Cell> {
    let width = (c1 - c0 + 1) as usize;
    // A range of a hostile file (`A1:XFD1048576`) is not made into 17,000,000,000 cells: past 16 Mi cells it ends at the row where they run out.
    let rows = ((r1 - r0 + 1) as usize).min((16usize << 20) / width.max(1));
    // limit-ok: width * rows is at most 16 Mi cells (cut just above)
    let mut out = vec![Cell::Empty; width * rows];
    let mut rows: Vec<Node> = Vec::new();
    for g in table.children().filter(|c| c.is_element()) {
        match g.tag_name().name() {
            "table-row" => rows.push(g),
            "table-row-group" | "table-header-rows" | "table-rows" => rows.extend(children(g, TABLE, "table-row")),
            _ => {}
        }
    }
    let mut row = 0u32;
    for r in rows {
        let repeat = attr(r, TABLE, "number-rows-repeated").and_then(|v| v.parse::<u32>().ok()).unwrap_or(1);
        if row > r1 {
            break;
        }
        if row + repeat > r0 {
            let mut c = 0u32;
            for cell in r.children().filter(|n| n.is_element() && matches!(n.tag_name().name(), "table-cell" | "covered-table-cell")) {
                let cr = attr(cell, TABLE, "number-columns-repeated").and_then(|v| v.parse::<u32>().ok()).unwrap_or(1);
                if c > c1 {
                    break;
                }
                let v = cell_value(cell);
                if v != Cell::Empty {
                    for k in 0..cr.min(1024) {
                        let (cc, _) = (c + k, 0);
                        if cc < c0 || cc > c1 {
                            continue;
                        }
                        for rr in row.max(r0)..(row + repeat).min(r1 + 1) {
                            out[(rr - r0) as usize * width + (cc - c0) as usize] = v.clone();
                        }
                    }
                }
                c += cr;
            }
        }
        row += repeat;
    }
    out
}

impl Cells for OdsCells<'_> {
    fn range_format(&self, r: &Ref) -> Option<String> {
        let (_, table) = self.tables.get(r.ixti as usize)?;
        cell_format(cell_node(*table, r.rows.0 as u32, r.columns.0 as u32)?, &self.formats)
    }

    fn format_code(&self, index: u16) -> Option<String> {
        let at = (index as usize).checked_sub(1000)?;
        AXIS_FORMATS.with(|formats| formats.borrow().get(at).cloned())
    }

    fn range(&self, r: &Ref) -> Option<(String, Vec<Cell>)> {
        let (name, table) = self.tables.get(r.ixti as usize)?;
        Some((name.clone(), table_range(*table, r.rows.0 as u32, r.rows.1 as u32, r.columns.0 as u32, r.columns.1 as u32)))
    }

    fn color(&self, index: usize) -> u32 {
        const PALETTE: [u32; 8] = [0x004586, 0xFF420E, 0xFFD320, 0x579D1C, 0x7E0021, 0x83CAFF, 0x314004, 0xAECF00];
        PALETTE[index % PALETTE.len()]
    }
}

/// A range address (`Data.B4:Data.B8`, `$'My Sheet'.$A$1:.$A$9`) as a [`Ref`] into `tables`.
fn parse_ref(text: &str, tables: &[(String, Node)]) -> Option<Ref> {
    let first = text.split_whitespace().next()?;
    let (a, b) = super::split_range_colon(first);
    let b = b.unwrap_or(a);
    let (sheet, cell_a) = split_reference(a);
    let (_, cell_b) = split_reference(b);
    let (ca, ra) = super::cell_address(&cell_a)?;
    let (cb, rb) = super::cell_address(&cell_b)?;
    let ixti = match sheet {
        Some(name) => tables.iter().position(|(n, _)| *n == name)?,
        None => 0,
    };
    Some(Ref { ixti: ixti as u16, rows: (ra.min(rb) as u16, ra.max(rb) as u16), columns: (ca.min(cb) as u16, ca.max(cb) as u16) })
}

fn hex(text: &str) -> Option<u32> {
    u32::from_str_radix(text.trim().strip_prefix('#')?, 16).ok()
}

fn text_of(n: Node) -> String {
    children(n, TEXT, "p").map(|p| p.descendants().filter(|d| d.is_text()).filter_map(|d| d.text()).collect::<String>()).collect::<Vec<_>>().join("\n")
}

/// The chart of the sub-document `content` (`content.xml` of an embedded chart object) as a chart.
pub(crate) fn read_chart(content: &str, tables: &[(String, Node)]) -> Option<Chart> {
    let doc = crate::parse_lenient(content, true)?;
    let root = doc.root_element();
    let body = children(root, OFFICE, "body").next()?;
    let chart_el = children(body, OFFICE, "chart").next().and_then(|c| children(c, CHART, "chart").next())?;
    // The automatic styles: each name's properties (attributes of the property elements, by local name).
    let mut styles: HashMap<String, HashMap<String, String>> = HashMap::new();
    for holder in children(root, OFFICE, "automatic-styles") {
        for st in holder.children().filter(|c| c.is_element() && c.tag_name().name() == "style") {
            let Some(name) = attr(st, STYLE, "name") else { continue };
            let entry = styles.entry(name.to_string()).or_default();
            if let Some(d) = attr(st, STYLE, "data-style-name") {
                entry.insert("data-style-name".to_string(), d.to_string());
            }
            for props in st.children().filter(|c| c.is_element()) {
                for a in props.attributes() {
                    entry.insert(a.name().to_string(), a.value().to_string());
                }
            }
        }
    }
    let data_codes = data_style_codes(root);
    let style_of = |n: Node| -> HashMap<String, String> { attr(n, CHART, "style-name").and_then(|s| styles.get(s)).cloned().unwrap_or_default() };
    fn class_of<'a>(n: Node<'a, '_>) -> Option<&'a str> {
        attr(n, CHART, "class").map(|c| c.trim_start_matches("chart:"))
    }
    let chart_class = class_of(chart_el).unwrap_or("bar").to_string();
    let plot = children(chart_el, CHART, "plot-area").next()?;
    let plot_style = style_of(plot);
    let flag = |m: &HashMap<String, String>, k: &str| m.get(k).map(String::as_str) == Some("true");

    let mut out = Chart::default();
    // The plot area's rectangle (`svg:x`, `svg:y`, `svg:width`, `svg:height` in the chart's own size) is the inside of the axes (the labels are outside it).
    {
        let len = |n: Node, k: &str| -> Option<f64> {
            let v = n.attribute(("urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0", k))?.trim();
            let (num, mul) = if let Some(n) = v.strip_suffix("in") { (n, 72.0) } else if let Some(n) = v.strip_suffix("pt") { (n, 1.0) } else if let Some(n) = v.strip_suffix("cm") { (n, 72.0 / 2.54) } else if let Some(n) = v.strip_suffix("mm") { (n, 72.0 / 25.4) } else { return None };
            Some(num.trim().parse::<f64>().ok()? * mul)
        };
        if let (Some(cw), Some(ch), Some(x), Some(y), Some(w), Some(h)) = (len(chart_el, "width"), len(chart_el, "height"), len(plot, "x"), len(plot, "y"), len(plot, "width"), len(plot, "height")) {
            if cw > 0.0 && ch > 0.0 && w > 0.0 && h > 0.0 {
                out.plot_layout = Some(ibis_formats::xls_chart::PlotLayout { inner: true, x: x / cw, y: y / ch, width: w / cw, height: h / ch });
            }
        }
    }
    out.title = children(chart_el, CHART, "title").next().map(text_of).filter(|t| !t.is_empty());
    out.legend = children(chart_el, CHART, "legend").next().and_then(|l| {
        let pos = attr(l, CHART, "legend-position").unwrap_or("end");
        let align = attr(l, CHART, "legend-align");
        Some(match (pos, align) {
            ("top", Some("end")) | ("end", Some("start")) => "tr",
            ("start", _) => "l",
            ("top", _) => "t",
            ("bottom", _) => "b",
            _ => "r",
        })
    });
    // The axes.
    let mut categories: Source = Source::None;
    // The rows of the chart's own table the categories name (`local-table.$A$2:.$A$639`).
    let mut category_rows: Option<(usize, usize)> = None;
    let mut y_style = HashMap::new();
    for axis in children(plot, CHART, "axis") {
        let dim = attr(axis, CHART, "dimension").unwrap_or("");
        let st = style_of(axis);
        // The secondary axes (`chart:name` "secondary-x"/"secondary-y", which the series attach to) are the second axis pair.
        let secondary = attr(axis, CHART, "name").is_some_and(|n| n.to_ascii_lowercase().starts_with("secondary"));
        let target = match (dim == "y", secondary) {
            (true, false) => &mut out.value,
            (true, true) => &mut out.value2,
            (false, false) => &mut out.category,
            (false, true) => &mut out.category2,
        };
        if dim == "x" || dim == "y" {
            let num = |k: &str| st.get(k).and_then(|v| v.parse::<f64>().ok());
            let format = st.get("data-style-name").filter(|_| st.get("link-data-style-to-source").map(String::as_str) == Some("false")).and_then(|name| data_codes.get(name)).filter(|code| code.as_str() != "General").map(|code| axis_format_index(code));
            *target = Axis { format, min: num("minimum"), max: num("maximum"), major: num("interval-major"), log: flag(&st, "logarithmic"), reversed: flag(&st, "reverse-direction"), grid: children(axis, CHART, "grid").next().is_some_and(|g| attr(g, CHART, "class") != Some("minor")), title: children(axis, CHART, "title").next().map(text_of).filter(|t| !t.is_empty()), display_unit: None };
        }
        if dim == "y" && !secondary && y_style.is_empty() {
            y_style = st.clone();
        }
        if dim == "x" && !secondary {
            if let Some(rows) = children(axis, CHART, "categories").next().and_then(|c| attr(c, TABLE, "cell-range-address")).and_then(local_table_rows) {
                category_rows = Some(rows);
            }
            if let Some(cat) = children(axis, CHART, "categories").next().and_then(|c| attr(c, TABLE, "cell-range-address")).and_then(|a| parse_ref(a, tables)) {
                categories = Source::Ref(cat);
            }
        }
    }
    // The groups: one for each class of series.
    let kind_of = |class: &str| -> Option<(Kind, bool, u16)> {
        Some(match class {
            "bar" => (Kind::Bar, false, 0),
            "line" => (Kind::Line, false, 0),
            "area" => (Kind::Area, false, 0),
            "circle" => (Kind::Pie, false, 0),
            "ring" => (Kind::Pie, false, 50),
            "scatter" | "bubble" => (Kind::Scatter, false, 0),
            "radar" | "net" => (Kind::Radar, false, 0),
            "filled-radar" | "filled-net" => (Kind::Radar, true, 0),
            _ => return None,
        })
    };
    let mut classes: Vec<(String, bool)> = Vec::new();
    // The column of the chart's own table each series names (`local-table.$D$1`), by series,
    // and each scatter series's own domain column (`local-table.C2:.C5`) when present (ODF-S6).
    let mut table_columns: Vec<Option<usize>> = Vec::new();
    // The rows of the chart's own table each series' values name (`local-table.$B$2:.$B$603`), by series.
    let mut table_rows: Vec<Option<(usize, usize)>> = Vec::new();
    let mut domain_columns: Vec<Option<usize>> = Vec::new();
    // The rows of a scatter series' domain, as its values have the rows of their range.
    let mut domain_rows: Vec<Option<(usize, usize)>> = Vec::new();
    let default_class = chart_class.clone();
    for (i, s) in children(plot, CHART, "series").enumerate() {
        let class = class_of(s).map(str::to_string).unwrap_or_else(|| default_class.clone());
        let Some((kind, filled, hole)) = kind_of(&class) else { continue };
        let on_secondary = attr(s, CHART, "attached-axis").is_some_and(|a| a.to_ascii_lowercase().starts_with("secondary"));
        let group = match classes.iter().position(|c| *c == (class.clone(), on_secondary)) {
            Some(g) => g,
            None => {
                classes.push((class.clone(), on_secondary));
                out.group_secondary.push(on_secondary);
                out.groups.push(Group {
                    kind,
                    horizontal: kind == Kind::Bar && flag(&plot_style, "vertical"),
                    stacked: flag(&plot_style, "stacked"),
                    percent: flag(&plot_style, "percentage"),
                    overlap: y_style.get("overlap").and_then(|v| v.parse().ok()).unwrap_or(0),
                    gap: y_style.get("gap-width").and_then(|v| v.parse().ok()).unwrap_or(150),
                    hole,
                    angle: 0,
                    filled,
                });
                classes.len() - 1
            }
        };
        let st = style_of(s);
        let mut series = Series { group, fill: st.get("fill-color").and_then(|c| hex(c)), line: st.get("stroke-color").and_then(|c| hex(c)), smooth: plot_style.get("interpolation").is_some_and(|v| v != "none"), ..Default::default() };
        series.line_none = st.get("stroke").map(String::as_str) == Some("none") && matches!(kind, Kind::Line | Kind::Scatter);
        series.values = attr(s, CHART, "values-cell-range-address").and_then(|a| parse_ref(a, tables)).map_or(Source::None, Source::Ref);
        series.name = attr(s, CHART, "label-cell-address").and_then(|a| parse_ref(a, tables)).map_or(Source::None, Source::Ref);
        series.categories = if kind == Kind::Scatter { children(s, CHART, "domain").next().and_then(|d| attr(d, TABLE, "cell-range-address")).and_then(|a| parse_ref(a, tables)).map_or(Source::None, Source::Ref) } else { categories.clone() };
        // The colours of single points (a pie's slices).
        let mut at = 0u16;
        for p in children(s, CHART, "data-point") {
            let repeated = attr(p, CHART, "repeated").and_then(|v| v.parse::<u16>().ok()).unwrap_or(1);
            if let Some(c) = style_of(p).get("fill-color").and_then(|c| hex(c)) {
                for k in 0..repeated {
                    series.points.push((at + k, c));
                }
            }
            at += repeated;
        }
        let _ = i;
        table_columns.push(attr(s, CHART, "label-cell-address").or_else(|| attr(s, CHART, "values-cell-range-address")).and_then(local_table_column));
        table_rows.push(attr(s, CHART, "values-cell-range-address").and_then(local_table_rows));
        let domain = children(s, CHART, "domain").next().and_then(|d| attr(d, TABLE, "cell-range-address"));
        domain_columns.push(domain.and_then(local_table_column));
        domain_rows.push(domain.and_then(local_table_rows));
        out.series.push(series);
    }
    // A name that is in the chart's own table beside values of the sheet (a series named by a text, not by a cell).
    if out.series.iter().any(|s| s.values != Source::None && s.name == Source::None)
        && let Some(names) = children(chart_el, TABLE, "table").next().and_then(|t| table_cells(t).into_iter().next())
    {
        for (k, s) in out.series.iter_mut().enumerate().filter(|(_, s)| s.values != Source::None && s.name == Source::None) {
            if let Some(name) = table_columns.get(k).copied().flatten().and_then(|column| names.get(column)).filter(|n| **n != Cell::Empty) {
                s.name = Source::Lit(vec![name.clone()]);
            }
        }
    }
    // A chart with a table of its own and no cells: the series read the table.
    if out.series.iter().any(|s| s.values == Source::None) {
        let local = chart_el.descendants().find(|n| n.is_element() && n.tag_name().name() == "table" && n.tag_name().namespace() == Some(TABLE))?;
        let rows = table_cells(local);
        let names: Vec<Cell> = rows.first().cloned().unwrap_or_default();
        let body_rows = &rows[1.min(rows.len())..];
        // The rows a range names (ODF 1.3 9.2.5 cell range address; the table's first row is row 1), else every row but the header.
        let rows_of = |range: Option<(usize, usize)>| -> &[Vec<Cell>] {
            match range {
                Some((first, last)) if first <= last && first < rows.len() => &rows[first..=last.min(rows.len() - 1)],
                Some(_) => &[],
                None => body_rows,
            }
        };
        let cats: Vec<Cell> = rows_of(category_rows).iter().map(|r| r.first().cloned().unwrap_or(Cell::Empty)).collect();
        for (k, s) in out.series.iter_mut().enumerate() {
            if s.values != Source::None {
                continue;
            }
            // The series' own column (an area chart lists its series from the last column to the first) and its own rows.
            let col = table_columns.get(k).copied().flatten().unwrap_or(k + 1);
            s.values = Source::Lit(rows_of(table_rows.get(k).copied().flatten()).iter().map(|r| r.get(col).cloned().unwrap_or(Cell::Empty)).collect());
            s.name = Source::Lit(vec![names.get(col).cloned().unwrap_or(Cell::Empty)]);
            s.categories = if let Some(dcol) = domain_columns.get(k).copied().flatten() {
                Source::Lit(rows_of(domain_rows.get(k).copied().flatten()).iter().map(|r| r.get(dcol).cloned().unwrap_or(Cell::Empty)).collect())
            } else {
                Source::Lit(cats.clone())
            };
        }
    }
    out.series.retain(|s| s.values != Source::None);
    if out.groups.is_empty() || out.series.is_empty() {
        return None;
    }
    Some(out)
}

/// The number formats of a chart's data styles (`office:automatic-styles`), by name, as the cells' are made: two passes, so that a
/// style whose `style:map` names another (a negative section with its positive one in `value()>=0`) has that one's code first.
pub(crate) fn data_style_codes(root: Node) -> HashMap<String, String> {
    let mut codes: HashMap<String, String> = HashMap::new();
    for _ in 0..2 {
        for holder in children(root, OFFICE, "automatic-styles") {
            for st in holder.children().filter(|c| c.is_element() && c.tag_name().namespace() == Some(super::NUMBER)) {
                if let (Some(name), Some(code)) = (attr(st, STYLE, "name"), super::number_code(st, &codes)) {
                    codes.insert(name.to_string(), code);
                }
            }
        }
    }
    codes
}

/// The column index (0 = the first column, the categories') of a cell address of the chart's own table (`local-table.$D$1` -> 3).
fn local_table_column(address: &str) -> Option<usize> {
    let cell = address.strip_prefix("local-table.")?;
    let letters: String = cell.trim_start_matches('$').chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    if letters.is_empty() {
        return None;
    }
    Some(letters.to_ascii_uppercase().bytes().fold(0usize, |n, b| n * 26 + (b - b'A') as usize + 1) - 1)
}

/// The first and last row (0 = the table's first row, the series' names) of a cell range address of the chart's own table
/// (`local-table.$B$2:.$B$603` -> (1, 602)); a single cell is a range of one row.
fn local_table_rows(address: &str) -> Option<(usize, usize)> {
    let range = address.strip_prefix("local-table.")?;
    let row = |cell: &str| -> Option<usize> {
        let cell = cell.trim_start_matches("local-table").trim_start_matches('.');
        let digits: String = cell.trim_start_matches('$').trim_start_matches(|c: char| c.is_ascii_alphabetic()).trim_start_matches('$').chars().take_while(char::is_ascii_digit).collect();
        digits.parse::<usize>().ok().filter(|&r| r > 0).map(|r| r - 1)
    };
    let (a, b) = range.split_once(':').unwrap_or((range, range));
    Some((row(a)?, row(b)?))
}

/// The rows of a chart's own table (`table:table`), header rows first.
fn table_cells(table: Node) -> Vec<Vec<Cell>> {
    table
        .descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == "table-row" && n.tag_name().namespace() == Some(TABLE))
        .map(|r| {
            let mut row = Vec::new();
            for c in r.children().filter(|n| n.is_element() && n.tag_name().name() == "table-cell") {
                let repeat = attr(c, TABLE, "number-columns-repeated").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).min(256);
                let v = cell_value(c);
                for _ in 0..repeat {
                    row.push(v.clone());
                }
            }
            row
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GitHub issue #249: the number format of an axis (`style:data-style-name`, when `chart:link-data-style-to-source` is false) is the format of its labels (a percent axis: 0%, 10%, ...).
    #[test]
    fn an_axis_with_a_data_style_of_its_own_has_its_format() {
        let content = r##"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:chart="urn:oasis:names:tc:opendocument:xmlns:chart:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:number="urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0">
<office:automatic-styles>
<number:percentage-style style:name="N13"><number:number number:decimal-places="0" number:min-decimal-places="0" number:min-integer-digits="1"/><number:text>%</number:text></number:percentage-style>
<number:number-style style:name="N0"><number:number number:min-integer-digits="1"/></number:number-style>
<style:style style:family="chart" style:name="Axs0" style:data-style-name="N0"><style:chart-properties chart:link-data-style-to-source="true"/></style:style>
<style:style style:family="chart" style:name="Axs1" style:data-style-name="N13"><style:chart-properties chart:link-data-style-to-source="false"/></style:style>
</office:automatic-styles>
<office:body><office:chart><chart:chart chart:class="chart:bar"><chart:plot-area>
<chart:axis chart:dimension="x" chart:name="primary-x" chart:style-name="Axs0"/>
<chart:axis chart:dimension="y" chart:name="primary-y" chart:style-name="Axs1"/>
<chart:series chart:class="chart:bar" chart:attached-axis="primary-y"/>
</chart:plot-area>
<table:table table:name="local-table"><table:table-header-rows><table:table-row><table:table-cell/><table:table-cell office:value-type="string"><text:p>S</text:p></table:table-cell></table:table-row></table:table-header-rows>
<table:table-rows><table:table-row><table:table-cell office:value-type="string"><text:p>A</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="0.1"/></table:table-row></table:table-rows></table:table>
</chart:chart></office:chart></office:body></office:document-content>"##;
        let chart = read_chart(content, &[]).expect("the chart is read");
        let index = chart.value.format.expect("the value axis has a format of its own");
        assert!(index >= 1000);
        assert_eq!(OdsCells { tables: Vec::new(), formats: HashMap::new() }.format_code(index).as_deref(), Some("0%"));
        assert_eq!(chart.category.format, None, "an axis linked to the source has none");
    }

    /// A series of the chart's own table has the rows its `chart:values-cell-range-address` names, not the whole column; the categories
    /// the rows of their `table:cell-range-address`.
    #[test]
    fn a_series_of_the_local_table_has_the_rows_of_its_range() {
        assert_eq!(local_table_rows("local-table.$B$2:.$B$603"), Some((1, 602)));
        assert_eq!(local_table_rows("local-table.$C$2:local-table.$C$4"), Some((1, 3)));
        assert_eq!(local_table_rows("local-table.$B$1"), Some((0, 0)));
        let row = |c: &str, a: &str, b: &str| format!(r#"<table:table-row><table:table-cell office:value-type="string"><text:p>{c}</text:p></table:table-cell>{a}{b}</table:table-row>"#);
        let num = |v: &str| format!(r#"<table:table-cell office:value-type="float" office:value="{v}"/>"#);
        let rows = [row("A", &num("1"), &num("10")), row("B", &num("2"), &num("20")), row("C", "<table:table-cell/>", &num("30"))].concat();
        let content = format!(
            r##"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:chart="urn:oasis:names:tc:opendocument:xmlns:chart:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"><office:body><office:chart><chart:chart chart:class="chart:line"><chart:plot-area>
<chart:axis chart:dimension="x" chart:name="primary-x"><chart:categories table:cell-range-address="local-table.$A$2:.$A$4"/></chart:axis>
<chart:series chart:label-cell-address="local-table.$B$1" chart:values-cell-range-address="local-table.$B$2:.$B$3"/>
<chart:series chart:label-cell-address="local-table.$C$1" chart:values-cell-range-address="local-table.$C$2:.$C$4"/>
</chart:plot-area><table:table table:name="local-table"><table:table-header-rows><table:table-row><table:table-cell/><table:table-cell office:value-type="string"><text:p>S1</text:p></table:table-cell><table:table-cell office:value-type="string"><text:p>S2</text:p></table:table-cell></table:table-row></table:table-header-rows><table:table-rows>{rows}</table:table-rows></table:table></chart:chart></office:chart></office:body></office:document-content>"##
        );
        let chart = read_chart(&content, &[]).expect("the chart is read");
        assert_eq!(chart.series[0].values, Source::Lit(vec![Cell::Number(1.0), Cell::Number(2.0)]));
        assert_eq!(chart.series[1].values, Source::Lit(vec![Cell::Number(10.0), Cell::Number(20.0), Cell::Number(30.0)]));
        assert_eq!(chart.series[0].categories, Source::Lit(vec![Cell::Text("A".into()), Cell::Text("B".into()), Cell::Text("C".into())]));
    }
}
