#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (c) ibis inc.
# Additional terms under AGPL-3.0 section 7(b): see NOTICE.
# Pack the browser version (www/, built by scripts/build-web.sh --release) for
# the release's download, the same files as the playground's app/ (see
# scripts/playground.sh), into target/dist/:
#
#   ibisOffice-<version>-Web.zip              index.html, main.js (+ boot.js, host-loader.js), ibisoffice-host.js and .d.ts, license.md, pkg/, assets/
#   ibisOffice-<version>-Web.zip.sha256       SHA-256 of the zip ("shasum -a 256" format)
#   ibisOffice-<version>-Web.files.sha256     SHA-256 of every file in the zip, by path
#
# Whoever embeds the browser version checks what it fetched with these
# (publish/docs/web-embedding.md). The zip is reproducible: files in sorted
# order, a fixed modification time, no extra fields, so the same www/ gives the
# same zip. The paths in the zip are relative to its root (it is the app/ folder).
#
#   scripts/package-web.sh <version>      e.g. scripts/package-web.sh 0.8.5
#
# <version> must be the wasm line of build-version.txt. Build www/ first:
#   scripts/build-web.sh --release
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION=${1:-}
[[ -n $VERSION ]] || { echo "usage: scripts/package-web.sh <version>" >&2; exit 1; }
WANT=$(awk -F'\t' '$1 == "wasm" { sub(/\r$/, "", $2); print $2 }' crates/build-version.txt)
[[ $VERSION == "$WANT" ]] || {
  echo "version $VERSION is not the wasm line of build-version.txt ($WANT); fix build-version.txt or the argument" >&2
  exit 1
}

for f in www/index.html www/main.js www/boot.js www/host-loader.js www/chunked-fetch.js www/subset-fetch.js www/language.js www/build-info.js www/ibisoffice-host.js www/ibisoffice-host.d.ts www/license.md www/pkg/ibis_office_app.js www/pkg/ibis_office_app_bg.wasm \
         www/assets/icons www/assets/artborders/ECMA-NOTICE.txt www/i18n/de.tsv; do
  [[ -e $f ]] || { echo "$f is missing; build www/ first: scripts/build-web.sh --release" >&2; exit 1; }
done

# No path or name of the machine that built it (the wasm of 0.8.11 had one).
scripts/check-symbol-paths.sh www/pkg

OUT=target/dist
NAME=ibisOffice-$VERSION-Web
mkdir -p "$OUT"
rm -f "$OUT/$NAME.zip" "$OUT/$NAME.zip.sha256" "$OUT/$NAME.files.sha256"

python3 -I - "$OUT" "$NAME" <<'PY'
import hashlib, os, sys, zipfile

out, name = sys.argv[1:3]
# What the playground's app/ holds (scripts/playground.sh): no typings (*.d.ts), no .DS_Store.
files = []
# ibisoffice-host.js and .d.ts are for the host page (the bridge `attachIframe` and the types; publish/docs/web-embedding.md).
# Every compiled module at the top of www/ goes in (0.8.13 lost verifiable-credentials.js to a hand-kept list,
# and the app stopped at "loading"). The same rule is in scripts/playground.sh.
tops = sorted(n for n in os.listdir("www") if n.endswith(".js")) + ["index.html", "ibisoffice-host.d.ts", "license.md"]
for top in tops:
    files.append(os.path.join("www", top))
# Every relative module a shipped script imports must be shipped too.
import re
shipped = set(tops)
for top in tops:
    if top.endswith(".js") or top.endswith(".html"):
        text = open(os.path.join("www", top), encoding="utf-8").read()
        for dep in re.findall(r"""(?:from\s*|import\s*\(\s*|import\s+|src=)['"]\./([\w.-]+\.js)['"]""", text):
            if dep not in shipped:
                sys.exit(f"www/{top} imports ./{dep}, which is not shipped")
for top in ("pkg", "assets", "i18n"):
    for root, _dirs, names in os.walk(os.path.join("www", top)):
        for n in names:
            if n == ".DS_Store" or (top == "pkg" and n.endswith(".d.ts")):
                continue
            files.append(os.path.join(root, n))
rels = sorted(os.path.relpath(f, "www").replace(os.sep, "/") for f in files)

# The npm package is this and a few small files, and jsDelivr serves a package only under 150 MB unpacked (scripts/check-release-sizes.py):
# stop here, before the archive is made. The usual cause is a wasm that did not go through wasm-opt (scripts/build-web.sh).
total = sum(os.path.getsize(f) for f in files)
if total >= 149_000_000:
    sys.exit("the files are %.1f MB together, over what npm's jsDelivr serves (150 MB); largest: %s" % (total / 1e6, max(files, key=os.path.getsize)))

lines = []
with zipfile.ZipFile(os.path.join(out, name + ".zip"), "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
    for rel in rels:
        data = open(os.path.join("www", rel), "rb").read()
        info = zipfile.ZipInfo(rel, date_time=(2020, 1, 1, 0, 0, 0))
        info.compress_type = zipfile.ZIP_DEFLATED
        info.external_attr = 0o100644 << 16
        info.create_system = 3
        z.writestr(info, data, compresslevel=9)
        lines.append("%s  %s\n" % (hashlib.sha256(data).hexdigest(), rel))
open(os.path.join(out, name + ".files.sha256"), "w", newline="\n").write("".join(lines))
print("packed %d files" % len(rels))
PY

(cd "$OUT" && shasum -a 256 "$NAME.zip" > "$NAME.zip.sha256")
echo "$OUT/$NAME.zip ($(du -h "$OUT/$NAME.zip" | cut -f1))"
cat "$OUT/$NAME.zip.sha256"
echo "$OUT/$NAME.files.sha256 ($(wc -l < "$OUT/$NAME.files.sha256" | tr -d ' ') files)"
