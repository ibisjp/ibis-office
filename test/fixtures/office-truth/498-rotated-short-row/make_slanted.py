"""GitHub issue #498: the lines and fills of turned cells, one sheet per question. Writes slanted-lines.xlsx, slanted-lines-2.xlsx, slanted-lines-3.xlsx and slanted-lines-4.xlsx next to this file.

Excel's PDFs (slanted-lines.pdf, slanted-lines-2.pdf, slanted-lines-3.pdf, slanted-lines-4.pdf): scripts/corpus/office_truth_win.ps1 -Format xlsx (Excel 365 for Windows, 2026-12-23)."""
import pathlib, zipfile
S=lambda st,c="FF000000": f'style="{st}"><color rgb="{c}"/>'
def bd(**k):
    o=''
    for e in ("left","right","top","bottom"):
        v=k.get(e); o+= f'<{e} {S(*v)}</{e}>' if v else f'<{e}/>'
    return o+'<diagonal/>'
R=("thin","FFFF0000");G=("thin","FF00A000");B=("thin","FF0000FF");K=("thin","FF000000");M=("thin","FFFF00FF")
fonts=['<font><sz val="11"/><name val="Calibri"/></font>','<font><sz val="14"/><name val="Calibri"/></font>']
borders=[bd()];fills=['<fill><patternFill patternType="none"/></fill>','<fill><patternFill patternType="gray125"/></fill>'];xfs=['<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>']
def st(b=None,fill=None,rot=0,h="center",v="bottom"):
    b=b or bd()
    if b not in borders: borders.append(b)
    fi=0
    if fill:
        f=f'<fill><patternFill patternType="solid"><fgColor rgb="{fill}"/></patternFill></fill>'
        if f not in fills: fills.append(f)
        fi=fills.index(f)
    x=f'<xf numFmtId="0" fontId="1" fillId="{fi}" borderId="{borders.index(b)}" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment horizontal="{h}" vertical="{v}" textRotation="{rot}"/></xf>'
    if x not in xfs: xfs.append(x)
    return xfs.index(x)
def col(i): return "ABCDEFGHIJKLMNOPQRSTUVWXYZ"[i]
ALL=bd(left=R,right=B,top=G,bottom=K)
def sheet(rows,width=8,merges=(),rtl=False,n=10):
    x=''
    for r,(ht,cells) in enumerate(rows,1):
        x+=f'<row r="{r}" ht="{ht}" customHeight="1">'+''.join((f'<c r="{col(c)}{r}" s="{s}" t="inlineStr"><is><t>{t}</t></is></c>' if t else f'<c r="{col(c)}{r}" s="{s}"/>') for c,s,t in cells)+'</row>'
    m=f'<mergeCells count="{len(merges)}">'+''.join(f'<mergeCell ref="{a}"/>' for a in merges)+'</mergeCells>' if merges else ''
    return ('<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetViews><sheetView workbookViewId="0"'+(' rightToLeft="1"' if rtl else '')+'/></sheetViews>'
      f'<cols><col min="1" max="{n}" width="{width}" customWidth="1"/></cols><sheetData>{x}</sheetData>{m}<pageMargins left="0.5" right="0.5" top="0.5" bottom="0.5" header="0.1" footer="0.1"/><pageSetup paperSize="9" orientation="portrait"/></worksheet>')
Y="FFFFFF00";C="FF00FFFF"


def first():
    sheets={}
    # 1 neighbours: each row: list of rotations of adjacent cells with ALL borders (0 = a plain cell)
    rows=[(15,[])]
    for rots in ([45,45,45],[45,0,45],[0,45,0],[45,60,30],[60,45,135],[135,135,45],[45,90,45],[90,45,0],[90+45,0,135]):
        rows.append((50,[(i+3,st(ALL,None,r),"ab") for i,r in enumerate(rots)])); rows.append((15,[]))
    sheets["neigh"]=sheet(rows)
    # 2 shared line owned by one side only (own / neighbour, left/right/above/below), 45
    rows=[(15,[])]
    for own,le,ri,up,dn in ((None,bd(right=R),None,None,None),(None,None,bd(left=R),None,None),(None,None,None,bd(bottom=G),None),(None,None,None,None,bd(top=G)),(bd(left=B),bd(right=R),None,None,None),(bd(top=B),None,None,bd(bottom=G),None),(bd(bottom=B),None,None,None,bd(top=G))):
        rows.append((15,[(4,st(up),"")] if up else []))
        c=[]
        if le: c.append((3,st(le),""))
        c.append((4,st(own,None,45),"ab"))
        if ri: c.append((5,st(ri),""))
        rows.append((50,c)); rows.append((15,[(4,st(dn),"")] if dn else []))
    sheets["shared"]=sheet(rows)
    # 3 stacked turned cells: rows of turned cells above one another, and styles of line
    rows=[(15,[]),(50,[(3,st(ALL,None,45),"ab"),(4,st(ALL,None,45),"ab")]),(40,[(3,st(ALL,None,45),"cd"),(4,st(ALL,None,60),"cd")]),(30,[(3,st(ALL),"x"),(4,st(ALL),"y")]),(15,[])]
    sheets["stack"]=sheet(rows)
    # 4 fills
    rows=[(15,[])]
    rows+=[(50,[(3,st(ALL,Y,45),"ab"),(4,st(ALL,C,45),"cd"),(5,st(ALL,Y),"ef")]),(15,[]),(50,[(3,st(None,Y,45),"ab"),(4,st(ALL,C,45),"cd"),(5,st(None,Y),"ef")]),(15,[]),(50,[(3,st(ALL,Y),"ab"),(4,st(ALL,C,135),"cd"),(5,st(None,Y,45),"ef")]),(15,[]),(50,[(3,st(bd(bottom=K),Y,60),"ab"),(4,st(bd(bottom=K),C,60),"cd")])]
    sheets["fill"]=sheet(rows)
    # 5 merged
    E=st(ALL,None,45)
    rows=[(15,[]),(30,[(3,E,"ab"),(4,E,"")]),(15,[]),(30,[(3,E,"cd"),(5,st(ALL),"p")]),(30,[(3,E,""),(5,st(ALL),"q")]),(15,[]),(30,[(3,st(ALL,Y,45),"ef"),(4,st(ALL,Y,45),"")]),(30,[(3,st(ALL,Y,45),""),(4,st(ALL,Y,45),"")])]
    sheets["merge"]=sheet(rows,merges=["D2:E2","D4:D5","D7:E8"])
    # 6 right to left, as neigh + fill
    rows=[(15,[])]
    for rots in ([45,45,45],[45,0,45],[135,135,0]):
        rows.append((50,[(i+3,st(ALL,Y if i==1 else None,r),"ab") for i,r in enumerate(rots)])); rows.append((15,[]))
    sheets["rtl"]=sheet(rows,rtl=True)
    # 7 angles, one cell each
    rows=[(15,[])]
    for a in (1,5,15,30,60,75,89,90,91,95,105,120,150,165,179,180):
        rows.append((36,[(3,st(ALL,Y,a),"ab"),(5,st(None,None,a),"abcdefghij")])); rows.append((8,[]))
    sheets["angles"]=sheet(rows)
    # 8 styles of line
    rows=[(15,[])]
    for s in ("hair","dotted","dashed","dashDot","dashDotDot","slantDashDot","medium","mediumDashed","mediumDashDot","mediumDashDotDot","thick","double"):
        q=(s,"FF000000"); a=bd(left=q,right=q,top=q,bottom=q)
        rows.append((40,[(2,st(a,None,45),"ab"),(3,st(a,None,45),"ab"),(6,st(a),"cd")])); rows.append((10,[]))
    sheets["styles"]=sheet(rows)
    # 9 turned texts without a line, wider than the column, beside filled cells
    T="abcdefgh"
    rows=[(15,[])]
    for a in (45,30,135,90,180):
        for h in ("left","center","right"):
            rows.append((30,[(2,st(),"L"),(3,st(None,None,a,h),T),(4,st(),"R"),(6,st(None,None,a,h),T)]))
    sheets["unlined"]=sheet(rows,width=3)
    return sheets


def second():
    sheets={}

    STYLES=("hair","dotted","dashed","dashDot","dashDotDot","slantDashDot","medium","mediumDashed","mediumDashDot","mediumDashDotDot","thick","double")
    def one(q): return bd(left=q,right=q,top=q,bottom=q)
    for a in (60,30,120):
        rows=[(15,[])]
        for s in STYLES: rows+= [(40,[(4,st(one((s,"FF000000")),None,a),"ab")]),(10,[])]
        sheets["st%d"%a]=sheet(rows)
    # tops of different colours, and missing, beside a plain cell
    def T(c): return bd(top=c,left=K,right=K)
    rows=[(15,[])]
    for t in ((R,G,B),(None,G,None),(R,None,B),(G,None,None),(None,None,G)):
        for rots in ((0,45,0),(45,0,45),(0,135,0)):
            rows+=[(30,[(3+i,st(T(t[i]),None,rots[i]),"a") for i in range(3)]),(10,[])]
    sheets["tops"]=sheet(rows)
    # right to left: angles apart, 90, without lines
    rows=[(15,[])]
    for rots in ((45,60,30),(60,45,135),(90,45,0),(135,45,90)):
        rows+=[(50,[(3+i,st(ALL,None,r),"ab") for i,r in enumerate(rots)]),(10,[])]
    for r in (30,45,60,90,120,135,180): rows+=[(40,[(3+i,st(None,None,r,h),"abcd") for i,h in enumerate(("left","center","right"))])]
    rows+=[(40,[(3,st(None,None,255),"ab"),(4,st(None,None,45,"general"),"ab"),(5,st(ALL,None,45,"left"),"ab")])]
    sheets["rtl2"]=sheet(rows,rtl=True)
    # a merged turned cell with lines beside slanted cells, and above and below them
    E=st(ALL,None,45)
    rows=[(15,[]),(40,[(3,E,"ab"),(4,E,"cd"),(5,E,""),(6,E,"ef")]),(40,[(3,E,"gh"),(4,E,"ij"),(5,E,"kl"),(6,E,"mn")]),(15,[])]
    sheets["merge2"]=sheet(rows,merges=["E2:F2"])
    return sheets


def third():
    sheets={}
    def side(l=None,r=None,t=None,b=None): return bd(left=l,right=r,top=t,bottom=b)
    rows=[(15,[])]
    X=[side(R,B,G,K),side(K,K,K,K),side(R,B,G,None),side(K,K,K,None),side(None,K,None,None),side(None,B,None,K),side(None,K,K,None),side(R,B,None,None),side(K,B,None,None)]
    for b in X: rows+=[(30,[(2,st(b,None,45),"a"),(3,st(b),"b"),(4,st(),"")]),(10,[])]
    for b in X[:2]: rows+=[(30,[(2,st(b,None,45),"a"),(3,st(b),"b"),(4,st(b),"c")]),(10,[]),(30,[(2,st(b,None,45),"a"),(4,st(b),"c")]),(10,[])]
    sheets["right"]=sheet(rows)
    # ties of colour: left cell's right against right cell's left, straight and slanted; above's bottom against below's top
    Q={"R":"FFFF0000","G":"FF00A000","B":"FF0000FF","K":"FF000000","Y":"FFFFFF00","W":"FFC0C0C0"}
    P2=[("R","B"),("B","R"),("G","B"),("B","G"),("R","G"),("G","R"),("K","B"),("B","K"),("Y","W"),("W","Y"),("G","K"),("K","G")]
    rows=[(15,[])]
    for a,b in P2:
        A=("thin",Q[a]);C2=("thin",Q[b])
        rows+=[(20,[(1,st(side(r=A)),""),(2,st(side(l=C2)),""),(4,st(side(r=A)),""),(5,st(side(l=C2),None,45),"x")]),(10,[]),(15,[(1,st(side(b=A)),""),(4,st(side(b=A)),"")]),(15,[(1,st(side(t=C2)),""),(4,st(side(t=C2),None,45),"x")]),(5,[])]
    sheets["ties"]=sheet(rows)
    rows=[(15,[])]
    for r in (45,90,135,180): rows+=[(40,[(2+i,st(None,None,r,h),t) for i,(h,t) in enumerate((("general","ab"),("left","ab"),("right","ab"),("general","12")))])]
    sheets["rtlgen"]=sheet(rows,rtl=True); sheets["ltrgen"]=sheet(rows)
    return sheets


def fourth():
    sheets={}
    rows=[(15,[])]
    for rots in ((20,0,0,0,0),(0,0,0,0,160),(30,0,0,0,0),(0,0,20,0,0),(0,0,160,0,0),(20,60,0,0,0),(20,90,0,0,0)):
        rows+=[(36,[(3+i,st(ALL,None,a),"a") for i,a in enumerate(rots)]),(10,[])]
    rows+=[(36,[(3,st(ALL,None,20),"a"),(5,st(ALL),"b"),(6,st(ALL),"")]),(10,[])]
    rows+=[(36,[(3,st(bd(top=G,bottom=K),None,20),"a"),(4,st(ALL),"b"),(5,st(ALL),"b"),(6,st(ALL),"")]),(10,[])]
    rows+=[(36,[(3,st(bd(left=R),None,20),"a"),(4,st(bd(right=B)),"b"),(5,st(bd(right=B)),"b"),(6,st(bd(right=B)),"")]),(10,[])]
    rows+=[(36,[(3,st(ALL,Y,30),"a"),(4,st(ALL,C),"b"),(5,st(ALL,C),"")]),(10,[]),(36,[(3,st(ALL,Y,45),"a"),(4,st(ALL,C),"b"),(5,st(ALL,C),"")]),(10,[])]
    rows+=[(36,[(4,st(ALL),"b"),(5,st(ALL),""),(6,st(ALL,None,135),"a")]),(10,[]),(36,[(4,st(ALL),"b"),(5,st(ALL),""),(6,st(ALL,None,45),"a")]),(10,[])]
    n=len(rows)
    sheets["cross"]=sheet(rows,merges=["E%d:F%d"%(r,r) for r in (n-7,n-5)]+["E%d:F%d"%(r,r) for r in (n-3,n-1)])
    return sheets


H='<?xml version="1.0" encoding="UTF-8" standalone="yes"?>';RR="http://schemas.openxmlformats.org/officeDocument/2006/relationships";P="application/vnd.openxmlformats-officedocument.spreadsheetml."


def write(name,sheets):
    sty=(f'<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><fonts count="2">{"".join(fonts)}</fonts><fills count="{len(fills)}">{"".join(fills)}</fills><borders count="{len(borders)}">'+''.join(f'<border>{b}</border>' for b in borders)+f'</borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="{len(xfs)}">{"".join(xfs)}</cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>')
    with zipfile.ZipFile(pathlib.Path(__file__).with_name(name),"w",zipfile.ZIP_DEFLATED) as z:
        N=list(sheets)
        z.writestr("[Content_Types].xml",H+f'<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="{P}sheet.main+xml"/><Override PartName="/xl/styles.xml" ContentType="{P}styles+xml"/>'+''.join(f'<Override PartName="/xl/worksheets/sheet{i}.xml" ContentType="{P}worksheet+xml"/>' for i in range(1,len(N)+1))+'</Types>')
        z.writestr("_rels/.rels",H+f'<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{RR}/officeDocument" Target="xl/workbook.xml"/></Relationships>')
        z.writestr("xl/workbook.xml",H+f'<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="{RR}"><sheets>'+''.join(f'<sheet name="{n}" sheetId="{i}" r:id="rId{i}"/>' for i,n in enumerate(N,1))+'</sheets></workbook>')
        z.writestr("xl/_rels/workbook.xml.rels",H+'<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'+''.join(f'<Relationship Id="rId{i}" Type="{RR}/worksheet" Target="worksheets/sheet{i}.xml"/>' for i in range(1,len(N)+1))+f'<Relationship Id="rId99" Type="{RR}/styles" Target="styles.xml"/></Relationships>')
        z.writestr("xl/styles.xml",H+sty)
        for i,n in enumerate(N,1): z.writestr(f"xl/worksheets/sheet{i}.xml",H+sheets[n])


BASE=(list(borders),list(fills),list(xfs))
for name,make in (("slanted-lines.xlsx",first),("slanted-lines-2.xlsx",second),("slanted-lines-3.xlsx",third),("slanted-lines-4.xlsx",fourth)):
    borders[:],fills[:],xfs[:]=map(list,BASE)
    write(name,make())
