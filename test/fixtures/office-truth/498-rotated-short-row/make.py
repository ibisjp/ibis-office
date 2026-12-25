# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (c) ibis inc.
# Additional terms under AGPL-3.0 section 7(b): see NOTICE.
"""GitHub issue #498: writes short-row.xlsx, turned texts in rows too low for them (and rows high enough), one sheet per turn and typeface.

A: empty, with the borders only (the rows' heights are HEIGHTS). B, C, D: the text aligned top, centre, bottom. Every cell has a thin top and bottom border (no left or right ones: Excel slants those of a turned cell) so that a test finds the rows on a printed page.
python3 -X utf8 -I make.py <out.xlsx>
"""
import sys, zipfile

HEIGHTS = [54, 60, 66, 72, 78, 84, 90, 111]
# (sheet name, font index, textRotation): 150 is 60 degrees downward.
SHEETS = [("yu60", 1, 60), ("yu45", 1, 45), ("mincho60", 2, 60), ("arial60", 3, 60), ("yu60down", 1, 150)]
FONTS = ["Calibri", "游ゴシック", "ＭＳ 明朝", "Arial"]
VERTICAL = ["top", "center", "bottom"]

def styles():
    fonts = "".join(f'<font><sz val="{11 if i == 0 else 20}"/><name val="{n}"/></font>' for i, n in enumerate(FONTS))
    xfs = ['<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>',
           '<xf numFmtId="0" fontId="0" fillId="0" borderId="1" xfId="0" applyBorder="1"/>']
    for _, font, turn in SHEETS:
        for v in VERTICAL:
            xfs.append(f'<xf numFmtId="0" fontId="{font}" fillId="0" borderId="1" xfId="0" applyFont="1" applyBorder="1" applyAlignment="1">'
                       f'<alignment horizontal="center" vertical="{v}" textRotation="{turn}"/></xf>')
    thin = '<left/><right/><top style="thin"/><bottom style="thin"/><diagonal/>'
    return ('<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
            '<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">'
            f'<fonts count="{len(FONTS)}">{fonts}</fonts>'
            '<fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills>'
            f'<borders count="2"><border><left/><right/><top/><bottom/><diagonal/></border><border>{thin}</border></borders>'
            '<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>'
            f'<cellXfs count="{len(xfs)}">{"".join(xfs)}</cellXfs>'
            '<cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>')

def sheet(k):
    rows = []
    for r, h in enumerate(HEIGHTS, 1):
        cells = [f'<c r="A{r}" s="1"/>']
        for j, col in enumerate("BCD"):
            cells.append(f'<c r="{col}{r}" s="{2 + 3 * k + j}" t="inlineStr"><is><t>回した</t></is></c>')
        rows.append(f'<row r="{r}" ht="{h}" customHeight="1">{"".join(cells)}</row>')
    return ('<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
            '<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">'
            '<sheetFormatPr defaultRowHeight="15"/><cols><col min="1" max="1" width="8" customWidth="1"/>'
            '<col min="2" max="4" width="22" customWidth="1"/></cols>'
            f'<sheetData>{"".join(rows)}</sheetData>'
            '<pageMargins left="0.7" right="0.7" top="0.75" bottom="0.75" header="0.3" footer="0.3"/></worksheet>')

def main(out):
    ns_r = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        over = "".join(f'<Override PartName="/xl/worksheets/sheet{i}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>' for i in range(1, len(SHEETS) + 1))
        z.writestr("[Content_Types].xml", '<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
                   '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>'
                   '<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>'
                   '<Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>' + over + '</Types>')
        z.writestr("_rels/.rels", '<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
                   '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>')
        sheets = "".join(f'<sheet name="{n}" sheetId="{i}" r:id="rId{i}"/>' for i, (n, _, _) in enumerate(SHEETS, 1))
        z.writestr("xl/workbook.xml", f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="{ns_r}"><sheets>{sheets}</sheets></workbook>')
        rels = "".join(f'<Relationship Id="rId{i}" Type="{ns_r}/worksheet" Target="worksheets/sheet{i}.xml"/>' for i in range(1, len(SHEETS) + 1))
        rels += f'<Relationship Id="rId{len(SHEETS) + 1}" Type="{ns_r}/styles" Target="styles.xml"/>'
        z.writestr("xl/_rels/workbook.xml.rels", f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rels}</Relationships>')
        z.writestr("xl/styles.xml", styles())
        for k in range(len(SHEETS)):
            z.writestr(f"xl/worksheets/sheet{k + 1}.xml", sheet(k))

if __name__ == "__main__":
    main(sys.argv[1])
