# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (c) ibis inc.
# Additional terms under AGPL-3.0 section 7(b): see NOTICE.
"""GitHub issue #499: writes punctuation.docx, a page of Japanese text with many punctuation marks whose settings squeeze punctuation
(`w:characterSpacingControl` compressPunctuation) in compatibility mode 15, and, with --forms, the same document with its XML written the other ways the
issue names (the meaning unchanged), for Word to print each and show that it reads them all the same:
  single.docx (attributes in ' quotes), spaced.docx (spaces around =), ns0.docx (prefix ns0 for w), utf16.docx (every part UTF-16 LE with a BOM).
python3 -X utf8 -I make.py <dir> [--forms]
"""
import os, sys, zipfile

W = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
SENTENCE = "いぬ、ねこ、うさぎ（白、黒）、「とり」、「さかな」を、へやに入れて、まどの外に、出しました。"

def parts(form):
    q = "'" if form == "single" else '"'
    eq = " = " if form == "spaced" else "="
    p = "ns0" if form == "ns0" else "w"
    a = lambda name, value: f" {p}:{name}{eq}{q}{value}{q}"
    decl_enc = "UTF-16" if form == "utf16" else "UTF-8"
    decl = f'<?xml version="1.0" encoding="{decl_enc}" standalone="yes"?>\n'
    ns = f' xmlns:{p}{eq}{q}{W}{q}'
    settings = (f"{decl}<{p}:settings{ns}><{p}:characterSpacingControl{a('val', 'compressPunctuation')}/>"
                f"<{p}:compat><{p}:compatSetting{a('name', 'compatibilityMode')}{a('uri', 'http://schemas.microsoft.com/office/word')}{a('val', '15')}/></{p}:compat></{p}:settings>")
    paragraphs = "".join(f"<{p}:p><{p}:r><{p}:t>{SENTENCE * 4}</{p}:t></{p}:r></{p}:p>" for _ in range(3))
    document = (f"{decl}<{p}:document{ns}><{p}:body>{paragraphs}"
                f"<{p}:sectPr><{p}:pgSz{a('w', '11906')}{a('h', '16838')}/>"
                f"<{p}:pgMar{a('top', '1701')}{a('right', '1701')}{a('bottom', '1701')}{a('left', '1701')}{a('header', '851')}{a('footer', '992')}{a('gutter', '0')}/></{p}:sectPr></{p}:body></{p}:document>")
    types = (f'{decl}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
             '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>'
             '<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>'
             '<Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/></Types>')
    rels = (f'{decl}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
            '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>')
    doc_rels = (f'{decl}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
                '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/></Relationships>')
    out = {"[Content_Types].xml": types, "_rels/.rels": rels, "word/_rels/document.xml.rels": doc_rels, "word/document.xml": document, "word/settings.xml": settings}
    enc = (lambda s: b"\xff\xfe" + s.encode("utf-16-le")) if form == "utf16" else (lambda s: s.encode("utf-8"))
    return {k: enc(v) for k, v in out.items()}

def write(path, form):
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as z:
        for name, data in parts(form).items():
            z.writestr(name, data)

if __name__ == "__main__":
    out = sys.argv[1]
    write(os.path.join(out, "punctuation.docx"), "double")
    if "--forms" in sys.argv:
        for form in ["single", "spaced", "ns0", "utf16"]:
            write(os.path.join(out, f"{form}.docx"), form)
