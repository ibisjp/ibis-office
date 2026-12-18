#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (c) ibis inc.
# Additional terms under AGPL-3.0 section 7(b): see NOTICE.
"""Write the lists of third-party components shipped and the notices their
licences require: www/license.md for the browser version,
crates/ibis-office-app/macos/license.md for the desktop app (copied into
ibisOffice.app by scripts/bundle-macos.sh), and
crates/ibis-office-app/linux/license.md for the Linux AppImage (copied into
it by scripts/bundle-linux.sh).

    scripts/gen-web-licenses.py          # all
    scripts/gen-web-licenses.py web      # www/license.md only
    scripts/gen-web-licenses.py macos    # the macOS app's only
    scripts/gen-web-licenses.py linux    # the Linux AppImage's only

Rust crates are those linked into each build (cargo tree for
wasm32-unknown-unknown, aarch64-apple-darwin and x86_64-unknown-linux-gnu,
with the AppImage's runtime for Linux); their copyright lines are taken from
each crate's own licence files. Run it again after changing dependencies.
"""
import json
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
# Output, cargo target and name of each build.
BUILDS = {
    "web": (os.path.join(ROOT, "www", "license.md"), "wasm32-unknown-unknown", "Web 版"),
    "macos": (os.path.join(ROOT, "crates", "ibis-office-app", "macos", "license.md"), "aarch64-apple-darwin", "macOS 版"),
    "linux": (os.path.join(ROOT, "crates", "ibis-office-app", "linux", "license.md"), "x86_64-unknown-linux-gnu", "Linux 版"),
}
# What each build ships besides the app: the AppImage's runtime is in the Linux one.
EXTRA_PACKAGES = {"linux": ["ibis-appimage"]}
OWN = {"ibis-office-app", "ibis-office-shell", "ibis-office-pptx", "ibis-office-docx", "ibis-office-xlsx", "ibis-office-render", "ibis-office-base", "ibis-doc-model", "ibis-formats", "ibis-emf", "ibis-eot", "ibis-imgdiff", "ibis-appimage"}


def run(*args):
    return subprocess.run(args, cwd=ROOT, check=True, capture_output=True, text=True).stdout


def crates(target, extra=()):
    tree = ""
    for package in ["ibis-office-app", *extra]:
        tree += run("cargo", "tree", "--locked", "-p", package, "--target", target,
                    "-e", "normal", "--prefix", "none", "-f", "{p}")
    names = set()
    for line in tree.splitlines():
        m = re.match(r"(\S+) v(\S+)", line.strip())
        if m:
            names.add((m.group(1), m.group(2)))
    meta = json.loads(run("cargo", "metadata", "--locked", "--format-version", "1"))
    by_id = {(p["name"], p["version"]): p for p in meta["packages"]}
    out = []
    for name, version in sorted(names):
        if name in OWN:
            continue
        p = by_id.get((name, version))
        if p is None:
            continue
        out.append(p)
    return out


def copyright_lines(package):
    """Copyright lines from a crate's licence and notice files."""
    folder = os.path.dirname(package["manifest_path"])
    lines = []
    for f in sorted(os.listdir(folder)):
        if not re.match(r"(?i)(licen[cs]e|copying|notice|copyright)", f):
            continue
        try:
            text = open(os.path.join(folder, f), encoding="utf-8", errors="replace").read()
        except (IsADirectoryError, OSError):
            continue
        for line in text.splitlines():
            line = line.strip()
            # Real notices, not the template lines of licence texts.
            if re.match(r"(?i)^(copyright|\(c\)|©)", line) and "[yyyy]" not in line and "<year>" not in line \
                    and "{yyyy}" not in line and "[year]" not in line and len(line) < 200:
                if line not in lines:
                    lines.append(line)
    return lines


LICENSE_TEXTS = {
    "MIT": """Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.""",
}


def find_license_file(package, pattern):
    folder = os.path.dirname(package["manifest_path"])
    for f in sorted(os.listdir(folder)):
        if re.match(pattern, f, re.I):
            return open(os.path.join(folder, f), encoding="utf-8", errors="replace").read().strip()
    return None


def main():
    builds = sys.argv[1:] or list(BUILDS)
    for build in builds:
        if build not in BUILDS:
            sys.exit(f"unknown build {build}: one of {', '.join(BUILDS)}")
        write(build)


# The data, fonts and icons bundled (name, use, the licence as the disclosure writes it, its SPDX expression or None), for a build: web,
# macos, linux, or windows (no license.md of its own; scripts/build-bom.py reads this table for the BOM of each release file, GitHub issue
# #285). IBM Plex Sans is the web version's UI font; Carlito stands in for Calibri in the desktop app.
def bundled_parts(build):
    ecma = "Ecma テキスト著作権ポリシー"
    parts = [("ECMA-376 presetShapeDefinitions.xml", "図形（プリセット図形）の輪郭の定義", ecma, None),
             ("ECMA-376 presetTableStyles.xml", "Excel の組み込みテーブル スタイルの定義", ecma, None),
             ("ECMA-376 presetCellStyles.xml", "Excel の組み込みセルのスタイルの定義", ecma, None)]
    parts.append(("ECMA-376 OfficeOpenXML-WordprocessingMLArtBorders.zip", "Word のページの絵柄罫線の絵" + ("（`assets/artborders/` に PNG を 1 枚ずつ、改変せずに）" if build == "web" else ""), ecma, None))
    if build == "web":
        parts.append(("IBM Plex Sans", "UI の文字（Web 版）", "SIL Open Font License 1.1", "OFL-1.1"))
    else:
        parts.append(("Carlito", "Calibri が入っていないときの代わりの文字", "SIL Open Font License 1.1", "OFL-1.1"))
    if build != "web":
        # The transition sounds (crates/ibis-formats/sounds/): CC0 sounds of Kenney and of OpenGameArt's authors, and five of ibis inc.'s own; the web version carries none (it fetches them).
        parts.append(("画面切り替えの音 18 種（Kenney・OpenGameArt の作者の音と ibis inc. の音）", "プレゼンテーションの画面切り替えの音（実行ファイルに埋め込み）", "CC0-1.0（ibis inc. 自作の 5 種は本体と同じ）", "CC0-1.0"))
    if build in ("web", "linux", "android"):
        # K0129 Q3: the UI fonts of Hindi, Thai, Arabic and Hebrew (crates/ibis-office-app/fonts/noto/), for the web, Linux and Android builds (Windows and macOS use the system's).
        parts.append(("Noto Sans Devanagari・Thai・Arabic・Hebrew", "UI の言語が hi・th・ar・he のときの文字（OS に書体が無いとき。実行ファイルに埋め込み）" if build != "web" else "UI の言語が hi・th・ar・he のときの文字（wasm に埋め込み）", "SIL Open Font License 1.1", "OFL-1.1"))
    parts.append(("Hancom の HWP 5.0・HWPX 公開仕様", "HWP・HWPX の取り込み（仕様書を参考にした実装。部品は含まない）", "Hancom の公開文書の利用条件（表示：본 제품은 한글과컴퓨터의 한글 문서 파일(.hwp) 공개 문서를 참고하여 개발하였습니다.）", None))
    gjs = "Unicode-3.0 AND BSD-3-Clause AND Apache-2.0 AND MIT AND CC0-1.0"
    parts.append(("GJS 異体字クラスタ 基本版（dict20261129d）", "氏名の名寄せで確認が必要な異体字の候補（`IBIS.FIELDMATCH`。実行ファイルに埋め込み）", gjs, gjs))
    # Natural Earth v5.1.1 (crates/ibis-doc-model/data/geo/): Public Domain map boundaries (Admin 0 World + Admin 1 Japan 47 prefectures, GADM columns excluded; K0242).
    parts.append(("Natural Earth v5.1.1（Admin 0 世界・Admin 1 日本 47 都道府県）", "地図グラフ（`chartEx` `regionMap`）の地域境界データ（実行ファイルに埋め込み）", "Public Domain", None))
    # GitHub issue #378: the sRGB ICC profile a PDF/A's OutputIntent carries is krilla's own (krilla-0.8.2/icc/sRGB-v4.icc, from saucecontrol's Compact-ICC-Profiles, CC0), compiled into
    # krilla in every build; not a file of this repository.
    parts.append(("Compact ICC Profiles の sRGB-v4.icc（krilla に同梱）", "PDF/A の書き出しの出力の意図（OutputIntent）の色のプロファイル（krilla が実行ファイルに埋め込む）", "CC0-1.0", "CC0-1.0"))
    parts.append(("Lucide", "アイコン（`assets/icons/`）" if build == "web" else "アイコン（実行ファイルに埋め込み）", "ISC", "ISC"))
    # Material Symbols: the chrome's icons (crates/ibis-office-shell/icons/material/), embedded in the binary on both builds.
    parts.append(("Material Symbols（Google）", "タイトル行・メニュー・ツールバー・サイドバーのアイコン（実行ファイルに埋め込み）", "Apache-2.0", "Apache-2.0"))
    return parts


def write(build):
    out_path, target, label = BUILDS[build]
    packages = crates(target, EXTRA_PACKAGES.get(build, ()))
    licences = {}
    rows = []
    notices = []
    for p in packages:
        lic = p.get("license") or "（license-file：" + str(p.get("license_file")) + "）"
        repo = p.get("repository") or p.get("homepage") or f"https://crates.io/crates/{p['name']}"
        rows.append(f"| {p['name']} | {p['version']} | {lic} | {repo} |")
        for ident in re.findall(r"[A-Za-z0-9.\-]+(?: WITH [A-Za-z0-9.\-]+)?", lic.replace("/", " OR ")):
            if ident not in ("OR", "AND", "WITH"):
                licences.setdefault(ident, p)
        lines = copyright_lines(p)
        if lines:
            notices.append((f"{p['name']} {p['version']}", lines))

    # Full texts of the licences, from a crate that ships a file with that
    # text (recognised by its wording).
    markers = {
        "Apache-2.0": ["Apache License", "Version 2.0"],
        "BSD-2-Clause": ["Redistribution and use", "2. Redistributions in binary form"],
        "BSD-3-Clause": ["Redistribution and use", "Neither the name"],
        "ISC": ["Permission to use, copy, modify, and/or distribute"],
        "Zlib": ["This software is provided 'as-is'", "altered source versions"],
        "Unicode-3.0": ["UNICODE LICENSE V3"],
        "MPL-2.0": ["Mozilla Public License Version 2.0"],
        "BSL-1.0": ["Boost Software License - Version 1.0"],
        "0BSD": ["Permission to use, copy, modify, and/or distribute", "WITHOUT ANY WARRANTY"],
        "Unlicense": ["This is free and unencumbered software"],
        "bzip2-1.0.6": ["bzip2", "Redistribution and use"],
        "CC0-1.0": ["CC0 1.0 Universal"],
    }
    users = {}
    for p in packages:
        lic = (p.get("license") or "").replace("/", " OR ")
        for ident in re.findall(r"[A-Za-z0-9.\-]+", lic):
            users.setdefault(ident, []).append(p)
    texts = []
    for ident in sorted(licences):
        if ident in LICENSE_TEXTS:
            texts.append((ident, LICENSE_TEXTS[ident]))
            continue
        want = markers.get(ident)
        if not want:
            continue
        found = None
        for p in users.get(ident, []):
            folder = os.path.dirname(p["manifest_path"])
            for f in sorted(os.listdir(folder)):
                if not re.match(r"(?i)(licen[cs]e|copying)", f):
                    continue
                path = os.path.join(folder, f)
                if not os.path.isfile(path):
                    continue
                t = open(path, encoding="utf-8", errors="replace").read().strip()
                if all(m in t for m in want) and len(t) < 30_000:
                    found = t
                    break
            if found:
                break
        if found:
            texts.append((ident, found))
        else:
            # Only offered as an alternative (such as "Unlicense OR MIT"), or its
            # crates are listed with their own text below.
            pass

    # A crate under a single licence other than MIT and Apache ships its own
    # text (with its notice); include it whole.
    own_texts = []
    for p in packages:
        lic = (p.get("license") or "").strip()
        if not lic or re.search(r"\b(OR|AND)\b|/", lic) or lic in ("MIT", "Apache-2.0"):
            continue
        folder = os.path.dirname(p["manifest_path"])
        for f in sorted(os.listdir(folder)):
            path = os.path.join(folder, f)
            if re.match(r"(?i)(licen[cs]e|copying)", f) and os.path.isfile(path):
                own_texts.append((f"{p['name']} {p['version']}（{lic}）", open(path, encoding="utf-8", errors="replace").read().strip()))
                break

    ecma = open(os.path.join(ROOT, "crates", "ibis-formats", "data", "ECMA-NOTICE.txt"), encoding="utf-8").read().strip()
    # The art page borders' pictures: the desktop app reads them from the zip
    # in its Resources; the web version serves its PNG files one by one.
    ecma_art = open(os.path.join(ROOT, "crates", "ibis-formats", "data", "artborders", "ECMA-NOTICE.txt"), encoding="utf-8").read().strip()
    plex = open(os.path.join(ROOT, "crates", "ibis-office-app", "fonts", "OFL.txt"), encoding="utf-8").read().strip()
    carlito = open(os.path.join(ROOT, "crates", "ibis-office-render", "fonts", "carlito", "OFL.txt"), encoding="utf-8").read().strip()
    assets = json.loads(run("cargo", "metadata", "--locked", "--format-version", "1"))
    lucide_dir = next(os.path.dirname(p["manifest_path"]) for p in assets["packages"] if p["name"] == "gpui-kit-assets")
    lucide = open(os.path.join(lucide_dir, "LICENSE-LUCIDE"), encoding="utf-8").read().strip()

    bundled = [(name, use, lic) for name, use, lic, _ in bundled_parts(build)]
    if build != "macos":
        noto = {name: open(os.path.join(ROOT, "crates", "ibis-office-app", "fonts", "noto", name.lower(), "OFL.txt"), encoding="utf-8").read().strip() for name in ("Devanagari", "Thai", "Arabic", "Hebrew")}
    material_readme = open(os.path.join(ROOT, "crates", "ibis-office-shell", "icons", "material", "README.md"), encoding="utf-8").read()
    material_source = next((l[2:] for l in material_readme.splitlines() if l.startswith("- 出典")), "")
    vc_dir = os.path.join(ROOT, "crates", "ibis-doc-model", "data", "variant-clusters", "basic")
    vc_notice = open(os.path.join(vc_dir, "NOTICE.md"), encoding="utf-8").read().strip()
    vc_licenses = [(n, open(os.path.join(vc_dir, f"LICENSE-{n}.txt"), encoding="utf-8").read().strip()) for n in ("Mozc", "NIJL", "OpenCC", "Unicode")]
    ne_license = open(os.path.join(ROOT, "crates", "ibis-doc-model", "data", "geo", "LICENSE"), encoding="utf-8").read().strip()
    where = {"web": " Web 版（`www/`）", "macos": " macOS 版（`ibisOffice.app`）", "linux": " Linux 版（AppImage）"}[build]
    md = [f"# サードパーティのライセンス（{label}）",
          "",
          f"ibisOffice の{where}に含まれる、ibisOffice 以外の部品と、そのライセンスが求める表示です。"
          "このファイルは `scripts/gen-web-licenses.py` で生成しています。",
          "",
          "## 同梱しているデータ・フォント・アイコン",
          "",
          "| 部品 | 用途 | ライセンス |",
          "|---|---|---|",
          *[f"| {name} | {use} | {lic} |" for name, use, lic in bundled],
          "",
          f"## Rust の部品（{len(rows)} 件）",
          "",
          "| 名前 | 版 | ライセンス | 入手先 |",
          "|---|---|---|---|",
          *rows,
          "",
          "MPL-2.0 の部品は、ソースを改変せずに使っています。ソースは上の入手先と crates.io から入手できます。",
          *(["", "Independent JPEG Group（IJG）のライセンスの部品（libjpeg 由来の DCT を含むもの）を使っています。This software is based in part on the work of the Independent JPEG Group."] if any("IJG" in r for r in rows) else []),
          "",
          "## 著作権表示",
          "",
          "### ECMA-376（Ecma International）",
          "",
          "```text", ecma, "```",
          "",
          "```text", ecma_art, "```",
          "",
          *(["### IBM Plex Sans", "", "```text", plex, "```", ""] if build == "web" else
            ["### Carlito", "", "```text", carlito, "```", ""]),
          *(["### 画面切り替えの音（Kenney・OpenGameArt の作者の CC0 の音）", "",
             "Sounds of Kenney Vleugels (https://www.kenney.nl) and of qubodup and Cassie-OrbitGames on OpenGameArt, released as CC0 1.0 Universal (public domain dedication); changed only by "
             "cutting, fading, normalising and encoding as Ogg Vorbis. Sources, files and licence text: `crates/ibis-formats/sounds/`.", ""] if build != "web" else []),
          *([line for name, text in noto.items() for line in (f"### Noto Sans {name}", "", "```text", text, "```", "")] if build != "macos" else []),
          "### Hancom（한글과컴퓨터）の HWP 5.0・HWPX 公開仕様",
          "",
          "HWP・HWPX の取り込みは、Hancom の公開文書（https://www.hancom.com/support/downloadCenter/hwpOwpml）を参考にして開発しています。",
          "본 제품은 한글과컴퓨터의 한글 문서 파일(.hwp) 공개 문서를 참고하여 개발하였습니다.",
          "",
          "### GJS 異体字クラスタ 基本版（dict20261129d）",
          "",
          "https://moji.sorane.dev/datasets/variant-clusters/ の基本版（SA 条件なし）を改変せずに同梱しています（`crates/ibis-doc-model/data/variant-clusters/basic/`）。出典と条件は同梱の NOTICE.md のとおりです。",
          "",
          "```text", vc_notice, "```",
          "",
          *[line for name, text in vc_licenses for line in (f"#### {name}", "", "```text", text, "```", "")],
          "### Natural Earth v5.1.1",
          "",
          "地図グラフの境界データ（世界 242 国・地域および日本 47 都道府県）は、Natural Earth v5.1.1（https://www.naturalearthdata.com/、Public Domain）から GADM 由来列を除外し、ポリゴン座標と標準識別子・名称のみを簡略化・圧縮して同梱しています（`crates/ibis-doc-model/data/geo/`）。",
          "",
          "```text", ne_license, "```",
          "",
          "### Compact ICC Profiles（sRGB-v4.icc）",
          "",
          "PDF/A の出力の意図の sRGB のプロファイルは、krilla 0.8.2 が同梱する https://github.com/saucecontrol/Compact-ICC-Profiles の sRGB-v4.icc を改変せずに使っています。CC0 1.0 Universal（著作権を放棄したもの）。",
          "",
          "### Lucide",
          "",
          "```text", lucide, "```",
          "",
          "### Material Symbols（Google）",
          "",
          "Copyright Google LLC. Apache License 2.0（本文は下の「ライセンス本文」の Apache-2.0）。" + (f" {material_source}。" if material_source else ""),
          "ファイル名から寸法の接尾辞（`_20px`）を除き、塗りつぶし版は `_fill` と名付けた。図形は変えていない。",
          "",
          "### Rust の部品",
          "",
          "各部品のライセンス ファイルにある著作権表示です（ライセンス ファイルに表示がない部品は、上の一覧のライセンスと入手先に従います）。",
          ""]
    for name, lines in notices:
        md.append(f"- **{name}**：" + " / ".join(lines))
    md += ["", "## 単一のライセンス（MIT・Apache-2.0 以外）の部品のライセンス本文", ""]
    for name, text in own_texts:
        md += [f"### {name}", "", "```text", text, "```", ""]
    md += ["", "## ライセンス本文", "", "複数のライセンスから選べる部品は、MIT または Apache-2.0 を選んでいます。", ""]
    for ident, text in texts:
        md += [f"### {ident}", "", "```text", text, "```", ""]
    with open(out_path, "w", encoding="utf-8") as f:
        f.write("\n".join(md) + "\n")
    print(f"wrote {os.path.relpath(out_path, ROOT)}: {len(rows)} crates, {len(texts)} licence texts")


if __name__ == "__main__":
    sys.exit(main())
