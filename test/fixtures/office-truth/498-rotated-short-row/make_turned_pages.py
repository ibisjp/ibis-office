#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (c) ibis inc.
"""A workbook of one-text sheets that tells which turned texts Excel counts into the printed columns (#498, #189): column A fills the page but for a narrow column B,
which has the text; a text that counts column C makes a second page. Usage: python3 -I make_turned_pages.py OUT.xlsx  (writes OUT.tsv, the cases, too).
`turned-pages.tsv` here is that list with the pages Excel 365 for Windows prints each sheet on, by `scripts/corpus/sheet_pages_win.ps1`, 2026-12-24."""
import sys
from openpyxl import Workbook
from openpyxl.styles import Alignment, Border, Font, PatternFill, Side

out = sys.argv[1]
cases = []
for angle in (5, 15, 30, 45, 60, 75, 89, 90, 91, 105, 120, 135, 150, 165, 180):
    for align in ('general', 'left', 'center', 'right', 'number'):
        for size, row in ((11, 60), (11, 150), (36, 150)):
            for n in (1, 3, 8):
                cases.append((angle, align, size, row, n, ''))
for angle in (0, 15, 45, 135):
    for align in ('left', 'center', 'right'):
        for how in ('', 'value', 'fill', 'next-fill', 'border', 'bottom', 'next-border'):
            cases.append((angle, align, 11, 60, 8, how))
wb = Workbook()
wb.remove(wb.active)
line = Side(style='thin')
with open(out[:-5] + '.tsv', 'w', encoding='utf-8', newline='\n') as t:
    t.write('sheet\tangle\talign\tsize\trow\tn\thow\n')
    for i, (angle, align, size, row, n, how) in enumerate(cases):
        s = wb.create_sheet(f's{i + 1}')
        s.page_setup.paperSize = 9
        s.page_margins.left = s.page_margins.right = 0.75
        s.column_dimensions['A'].width = 74
        s.column_dimensions['B'].width = 7
        s.row_dimensions[2].height = row
        s['A1'] = f'sheet{i + 1}x'
        c = s['B2']
        c.value = int('12345678'[:n]) if align == 'number' else 'MWMWMWMW'[:n]
        c.font = Font(name='Arial', size=size)
        c.alignment = Alignment(textRotation=angle, horizontal=None if align in ('general', 'number') else align)
        if how == 'value':
            s['C2'] = 'v'
        elif how in ('fill', 'next-fill'):
            s['B2' if how == 'fill' else 'C2'].fill = PatternFill('solid', fgColor='FFFF00')
        elif how in ('border', 'next-border'):
            s['B2' if how == 'border' else 'C2'].border = Border(left=line, right=line, top=line, bottom=line)
        elif how == 'bottom':
            c.border = Border(bottom=line)
        t.write(f's{i + 1}\t{angle}\t{align}\t{size}\t{row}\t{n}\t{how}\n')
wb.save(out)
