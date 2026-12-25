# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (c) ibis inc.
# Additional terms under AGPL-3.0 section 7(b): see NOTICE.
"""GitHub issue #498: writes lined-cells.xlsx, turned texts in cells with a line on every, one or no edge, a fill alone, and a line of the cell above or to the left
(ROWS), 60 degrees up centred and left-aligned and 30 and 60 down centred (KINDS): which cells Excel slants. lined-cells.pdf: Excel 365 for Windows, by
scripts/corpus/office_truth_win.ps1, 2026-12-23.
python3 -X utf8 -I make_lined.py <out.xlsx>
"""
import sys, zipfile

src = sys.argv[1]
B = {"none":"<left/><right/><top/><bottom/>", "all":'<left style="thin"/><right style="thin"/><top style="thin"/><bottom style="thin"/>',
     "top":'<left/><right/><top style="thin"/><bottom/>', "bottom":'<left/><right/><top/><bottom style="thin"/>',
     "left":'<left style="thin"/><right/><top/><bottom/>', "right":'<left/><right style="thin"/><top/><bottom/>'}
names = list(B)
# rows: (border of the cell, fill, border of the cell above, border of the cell left)
ROWS = [("none",0,"",""),("all",0,"",""),("top",0,"",""),("bottom",0,"",""),("left",0,"",""),("right",0,"",""),("none",1,"",""),("none",0,"bottom",""),("none",0,"","right")]
KINDS = [(60,"center"),(60,"left"),(120,"center"),(150,"center")]
xfs=['<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>']; idx={}
def style(b,f,rot,h):
    k=(b,f,rot,h)
    if k not in idx:
        idx[k]=len(xfs)
        al=f'<alignment horizontal="{h}" vertical="bottom" textRotation="{rot}"/>' if rot else ""
        xfs.append(f'<xf numFmtId="0" fontId="{1 if rot else 0}" fillId="{2 if f else 0}" borderId="{names.index(b)}" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1">{al}</xf>')
    return idx[k]
rows=[];r=1
for b,f,up,le in ROWS:
    gap=''.join(f'<c r="{c}{r}" s="{style(up,0,0,"")}"/>' for c in "BDFH") if up else ''
    rows.append(f'<row r="{r}" ht="12" customHeight="1">{gap}</row>'); r+=1
    cells=''
    for (rot,h),(l,c) in zip(KINDS,("AB","CD","EF","GH")):
        if le: cells+=f'<c r="{l}{r}" s="{style(le,0,0,"")}"/>'
        cells+=f'<c r="{c}{r}" s="{style(b,f,rot,h)}" t="inlineStr"><is><t>回した</t></is></c>'
    rows.append(f'<row r="{r}" ht="66" customHeight="1">{cells}</row>'); r+=1
styles=('<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><fonts count="2"><font><sz val="11"/><name val="Calibri"/></font><font><sz val="20"/><name val="游ゴシック"/></font></fonts>'
 '<fills count="3"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill><fill><patternFill patternType="solid"><fgColor rgb="FFFFFF00"/></patternFill></fill></fills>'
 f'<borders count="{len(B)}">'+''.join(f'<border>{v}<diagonal/></border>' for v in B.values())+'</borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>'
 f'<cellXfs count="{len(xfs)}">{"".join(xfs)}</cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>')
cols='<cols>'+''.join(f'<col min="{i}" max="{i}" width="{8 if i%2 else 12}" customWidth="1"/>' for i in range(1,9))+'</cols>'
sheet=('<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">'+cols+f'<sheetData>{"".join(rows)}</sheetData><pageMargins left="0.5" right="0.5" top="0.3" bottom="0.3" header="0.1" footer="0.1"/><pageSetup paperSize="9" orientation="portrait"/></worksheet>')
R="http://schemas.openxmlformats.org/officeDocument/2006/relationships"; H='<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
P="application/vnd.openxmlformats-officedocument.spreadsheetml."
with zipfile.ZipFile(src,"w",zipfile.ZIP_DEFLATED) as z:
    z.writestr("[Content_Types].xml",H+f'<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="{P}sheet.main+xml"/><Override PartName="/xl/styles.xml" ContentType="{P}styles+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="{P}worksheet+xml"/></Types>')
    z.writestr("_rels/.rels",H+f'<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{R}/officeDocument" Target="xl/workbook.xml"/></Relationships>')
    z.writestr("xl/workbook.xml",H+f'<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="{R}"><sheets><sheet name="s" sheetId="1" r:id="rId1"/></sheets></workbook>')
    z.writestr("xl/_rels/workbook.xml.rels",H+f'<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{R}/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="{R}/styles" Target="styles.xml"/></Relationships>')
    z.writestr("xl/styles.xml",H+styles); z.writestr("xl/worksheets/sheet1.xml",H+sheet)
