# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (c) ibis inc.
# Additional terms under AGPL-3.0 section 7(b): see NOTICE.
"""K0298 samples: pictures with a side over 16384 px (eight vertical bands of known colours), put in place of the one picture of small files of each kind, and
picture bombs (a huge declared size in a small file). Run from the repository's root: python3 -X utf8 test/fixtures/office-truth/k0298-big-pictures/make.py"""
import io, os, struct, zlib, zipfile
from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
BANDS = [(230, 30, 30), (30, 160, 40), (40, 60, 220), (240, 200, 20), (150, 40, 170), (20, 190, 200), (250, 130, 20), (90, 90, 90)]

def bands(w, h, vertical=True):
    img = Image.new("RGB", (w, h))
    n = len(BANDS)
    if vertical:
        for i, c in enumerate(BANDS):
            img.paste(c, (w * i // n, 0, w * (i + 1) // n, h))
    else:
        for i, c in enumerate(BANDS):
            img.paste(c, (0, h * i // n, w, h * (i + 1) // n))
    return img

def png(img):
    b = io.BytesIO(); img.save(b, "PNG", optimize=True); return b.getvalue()

def jpeg(img):
    b = io.BytesIO(); img.save(b, "JPEG", quality=92); return b.getvalue()

def chunk(kind, data):
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)

def png_bomb(w, h, rows):
    """A PNG whose IHDR says w x h (8-bit RGB) and whose data holds `rows` real rows only (the file ends there)."""
    raw = (b"\x00" + b"\x80" * (3 * w)) * rows
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")

def swap(template, media, data, out, rename=None, edits=()):
    """`template` with `media` replaced by `data` (named `rename` if given) and each (part, old, new) of `edits` made."""
    with zipfile.ZipFile(template) as z, zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as o:
        for i in z.infolist():
            body = z.read(i.filename)
            name = i.filename
            if name == media:
                body = data
                if rename:
                    name = rename
            elif rename and name.endswith(".rels"):
                body = body.replace(os.path.basename(media).encode(), os.path.basename(rename).encode())
            elif rename and name == "[Content_Types].xml" and b'Extension="jpg"' not in body and b'Extension="jpeg"' not in body:
                body = body.replace(b"<Default ", b'<Default Extension="jpeg" ContentType="image/jpeg"/><Default ', 1)
            for part, old, new in edits:
                if name == part:
                    assert old in body, (part, old)
                    body = body.replace(old, new)
            o.writestr(name, body)
        for part, old, new in edits:
            if old is None:
                o.writestr(part, new)

def main():
    wide = png(bands(20000, 64))
    tall = png(bands(64, 20000, vertical=False))
    wide_jpg = jpeg(bands(17000, 120))
    for name, data in [("wide-20000x64.png", wide), ("tall-64x20000.png", tall), ("wide-17000x120.jpg", wide_jpg),
                       ("bomb-1000000-square.png", png_bomb(1_000_000, 1_000_000, 2)), ("bomb-20000-square.png", png_bomb(20000, 20000, 2))]:
        open(os.path.join(HERE, name), "wb").write(data)
    ed = "test/editing"
    six_by_two = [("word/document.xml", b'cx="190500" cy="190500"', b'cx="5486400" cy="1828800"')]
    two_by_six = [("word/document.xml", b'cx="190500" cy="190500"', b'cx="1828800" cy="5486400"')]
    pic = (b'<p:pic><p:nvPicPr><p:cNvPr id="900" name="K0298 bands"/><p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr>'
           b'<p:blipFill><a:blip r:embed="rId900"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x="914400" y="2743200"/>'
           b'<a:ext cx="7315200" cy="1828800"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic></p:spTree>')
    slide = [("ppt/slides/slide1.xml", b"</p:spTree>", pic),
             ("ppt/slides/_rels/slide1.xml.rels", b"</Relationships>",
              b'<Relationship Id="rId900" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/k0298.png"/></Relationships>'),
             ("ppt/media/k0298.png", None, wide)]
    swap(f"{ed}/docx-paste-source.docx", "word/media/image1.png", wide, os.path.join(HERE, "wide.docx"), edits=six_by_two)
    swap(f"{ed}/docx-paste-source.docx", "word/media/image1.png", tall, os.path.join(HERE, "tall.docx"), edits=two_by_six)
    swap(f"{ed}/docx-paste-source.docx", "word/media/image1.png", wide_jpg, os.path.join(HERE, "wide-jpg.docx"), rename="word/media/image1.jpeg", edits=six_by_two)
    swap(f"{ed}/docx-paste-source.docx", "word/media/image1.png", png_bomb(1_000_000, 1_000_000, 2), os.path.join(HERE, "bomb.docx"), edits=six_by_two)
    swap(f"{ed}/k0259-red-rect-margin.xlsx", "xl/media/image1.png", wide, os.path.join(HERE, "wide.xlsx"),
         edits=[("xl/drawings/drawing1.xml", b'cx="18087432" cy="9373432"', b'cx="5486400" cy="1828800"')])
    swap(f"{ed}/pptx-plan.pptx", None, None, os.path.join(HERE, "wide.pptx"), edits=slide)
    swap(f"{ed}/k0230/visio-authored-picture.vsdx", "visio/media/image1.png", wide, os.path.join(HERE, "wide.vsdx"))
    with open(os.path.join(HERE, "wide.md"), "w", encoding="utf-8", newline="\n") as f:
        f.write("# K0298\n\n![bands](wide-20000x64.png)\n")

main()
