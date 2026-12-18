#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (c) ibis inc.
# Additional terms under AGPL-3.0 section 7(b): see NOTICE.
# Build the browser version into www/.
#
#   scripts/build-web.sh            debug build
#   scripts/build-web.sh --release  release build (with wasm-opt, which must be there; NO_WASM_OPT=1 for a test build)
#
# Needs: rustup, wasm-bindgen-cli whose version matches the wasm-bindgen crate
# in Cargo.lock, and `npm ci` for tsc. The Rust toolchain is chosen here: the
# wasm_thread crate (threads in Web Workers) uses #![feature], so the browser
# version builds with a pinned nightly (installed with the wasm32 target when
# missing); RUSTUP_TOOLCHAIN set by the caller wins.
set -euo pipefail
cd "$(dirname "$0")/.."
# The distribution keeps the release defaults (no incremental, default LTO); Cargo.toml's release profile is for development.
source scripts/dist-profile.sh
# wasm-bindgen reads the custom sections of the module: it is not stripped by Cargo (the size is wasm-opt's, below). GitHub #357.
unset CARGO_PROFILE_RELEASE_STRIP

WEB_TOOLCHAIN=nightly-2026-09-17
export RUSTUP_TOOLCHAIN="${RUSTUP_TOOLCHAIN:-$WEB_TOOLCHAIN}"
if ! rustup run "$RUSTUP_TOOLCHAIN" rustc --version >/dev/null 2>&1; then
  rustup toolchain install "$RUSTUP_TOOLCHAIN" --profile minimal --target wasm32-unknown-unknown
elif ! rustup target list --installed --toolchain "$RUSTUP_TOOLCHAIN" | grep -qx wasm32-unknown-unknown; then
  rustup target add wasm32-unknown-unknown --toolchain "$RUSTUP_TOOLCHAIN"
fi

# The browser version runs in a host's page under a strict Content-Security-Policy and shares its origin: no coupling to a host, no HTML built
# from a string, no eval (scripts/check-web-sources.py; a line with a reason carries `host-lint-allow: <reason>`).
if [[ -f scripts/check-web-sources.py ]]; then
  python3 scripts/check-web-sources.py --self-test
  python3 scripts/check-web-sources.py
fi

PROFILE=debug
FLAGS=()
FEATURES=()
TARGET=target/dist
PKG=www/pkg
for arg in "$@"; do
  case "$arg" in
    --release) PROFILE=release; FLAGS=(--release) ;;
    # For the browser tests (scripts/test-web-browser.mjs): adds `window.ibisOfficeRunCommand`. Never for a distributed build: the wasm goes to target/web-test-pkg
    # (its own cargo target directory too) and the page to target/web-test/, never into www/pkg or target/dist.
    --test-hooks) FEATURES=(--features web-test); TARGET=target/web-test-cargo; PKG=target/web-test-pkg ;;
  esac
done

# wasm-opt: the PATH's, or the one kept in work/tools. NO_WASM_OPT=1 leaves it out on purpose (a build for a test, not one to give out).
command -v wasm-opt >/dev/null || PATH="$PATH:$(pwd)/work/tools/binaryen/bin"
if [[ "$PROFILE" == release && "${NO_WASM_OPT:-0}" != 1 ]] && ! command -v wasm-opt >/dev/null; then
  echo "wasm-opt (binaryen) is not installed: the wasm would be about 45 MB larger, too large for npm's jsDelivr. Install it, or set NO_WASM_OPT=1 for a build that is not given out." >&2
  exit 1
fi

# A deep UI tree needs more than wasm-ld's default 1 MiB stack in debug builds
# (gpui-component's own web gallery does the same).
# The paths of this machine are not to go into the wasm (see bundle-macos.sh):
# rewritten, in a target directory of its own.
# Git Bash: the compiler wants C:/…, and the shell's own conversion leaves "$(pwd)=." as it is (0.8.11 had C:\Users\<name>\… of a crate's OUT_DIR in it).
REPO=$(pwd); HOMEDIR=$HOME
if command -v cygpath >/dev/null; then REPO=$(cygpath -m "$REPO"); HOMEDIR=$(cygpath -m "$HOMEDIR"); fi
REMAP="--remap-path-prefix=$HOMEDIR/.cargo/registry/src=crates.io --remap-path-prefix=$HOMEDIR/.cargo/git/checkouts=git --remap-path-prefix=$HOMEDIR/.rustup=rustup --remap-path-prefix=$REPO=."
RUSTFLAGS="$REMAP" CARGO_TARGET_DIR=$TARGET cargo rustc -p ibis-office-app --lib --crate-type cdylib --target wasm32-unknown-unknown ${FLAGS[@]+"${FLAGS[@]}"} ${FEATURES[@]+"${FEATURES[@]}"} -- \
  -C link-arg=-zstack-size=8388608

WASM="$TARGET/wasm32-unknown-unknown/$PROFILE/ibis_office_app.wasm"
wasm-bindgen "$WASM" --out-dir "$PKG" --target web

# -O2, not -Oz (tasks/doc/reports/2026-12-05-wasm-opt-speed.md): the gzip parts are within 1 % of -Oz's (29.7 MB against 29.5 MB, 32.8 MB without wasm-opt), the app runs
# no slower in that measure, and wasm-opt takes 118 s where -Oz takes 613 s (-O3 723 s).
# A release build without it stops (below, before the build): 0.8.11 and the first 0.8.12 (170 MB unpacked, over jsDelivr's 150) were made without it, in silence.
if [[ "$PROFILE" == release && "${NO_WASM_OPT:-0}" != 1 ]]; then
  wasm-opt -O2 --enable-bulk-memory --enable-nontrapping-float-to-int \
    $PKG/ibis_office_app_bg.wasm -o $PKG/ibis_office_app_bg.wasm
fi

# The tables of the languages the program does not hold (it holds English's and Japanese's only: ibis-office-base's i18n.rs, `other_files!`), one file a language, fetched by
# the page when the language is shown (www/language.ts): the files of the language's folder one after the other.
rm -rf www/i18n && mkdir -p www/i18n
for dir in crates/ibis-office-base/i18n/*/; do
  code=$(basename "$dir")
  [[ $code == en || $code == ja ]] && continue
  awk 1 "$dir"*.tsv > "www/i18n/$code.tsv"
done

# The wasm's size, for the download's progress bar: a server that compresses
# it (GitHub Pages sends gzip) gives Content-Length of the compressed bytes,
# while the browser hands main.ts the uncompressed ones.
# BSD stat (macOS) or GNU stat (Linux, Git Bash on Windows).
stat -f %z $PKG/ibis_office_app_bg.wasm > $PKG/ibis_office_app_bg.wasm.size 2>/dev/null || stat -c %s $PKG/ibis_office_app_bg.wasm > $PKG/ibis_office_app_bg.wasm.size

# main.ts imports the typings wasm-bindgen just wrote (a test build has them in its own directory: the typings of the last normal build in www/pkg are used).
if [[ "$PKG" != www/pkg && ! -f www/pkg/ibis_office_app.d.ts ]]; then
  echo "Build www/ without --test-hooks first (tsc needs www/pkg's typings)." >&2
  exit 1
fi
if [[ ! -x node_modules/.bin/tsc ]]; then
  echo "TypeScript is not installed; run: npm ci" >&2
  exit 1
fi
# The version of this build, for the loader to check a loader-manifest.json against (the parts of the wasm are of one build: scripts/web-loader-setup.mjs).
printf "export const APP_VERSION = '%s';\n" "$(awk -F'\t' '$1 == "wasm" { sub(/\r$/, "", $2); print $2 }' crates/build-version.txt)" > www/build-info.ts
node_modules/.bin/tsc -p www
# tsc keeps the copyright header of ibisoffice-host.ts in the .js but drops it from the .d.ts: the same header (the first three lines of the
# source) goes on the .d.ts, as it ships in the Web archive.
{ head -n 3 www/ibisoffice-host.ts; echo; grep -v '^// \(SPDX-License-Identifier\|Copyright (c)\|Additional terms\)' www/ibisoffice-host.d.ts; } > www/ibisoffice-host.d.ts.new
mv www/ibisoffice-host.d.ts.new www/ibisoffice-host.d.ts
# The loader and the host bridge's own tests (node; the same TypeScript).
if [[ -x scripts/test-web.sh ]]; then
  scripts/test-web.sh
fi

# The same checks on what was built (wasm-bindgen's JavaScript shows what the Rust calls: a `new Function` there would need `unsafe-eval`).
if [[ -f scripts/check-web-sources.py ]]; then
  python3 scripts/check-web-sources.py --dist
fi

# Icons are fetched on demand from /assets/icons/*.svg.
ASSETS_DIR=$(cargo metadata --format-version 1 | python3 -c '
import json, os, sys
meta = json.load(sys.stdin)
pkg = next(p for p in meta["packages"] if p["name"] == "gpui-kit-assets")
print(os.path.join(os.path.dirname(pkg["manifest_path"]), "assets"))')
mkdir -p www/assets
rm -rf www/assets/icons
cp -R "$ASSETS_DIR/icons" www/assets/icons

# The art page borders' pictures, ECMA-376's PNG files taken out of the zip
# unmodified (fetched one by one when a document uses them), with the notice.
rm -rf www/assets/artborders
mkdir -p www/assets/artborders
unzip -q -o crates/ibis-formats/data/artborders/OfficeOpenXML-WordprocessingMLArtBorders.zip -d www/assets/artborders
cp crates/ibis-formats/data/artborders/ECMA-NOTICE.txt www/assets/artborders/

if [[ "$PKG" != www/pkg ]]; then
  # The test page: a copy of www/ with the test build's wasm. www/pkg is not touched.
  rm -rf target/web-test
  cp -R www target/web-test
  rm -rf target/web-test/pkg
  cp -R "$PKG" target/web-test/pkg
  echo "Built target/web-test/ ($PROFILE, with the test hooks; not for distribution). Serve it: node scripts/serve-web.mjs target/web-test"
  exit 0
fi
echo "Built www/ ($PROFILE). Serve it, e.g.: python3 -m http.server -d www --bind 127.0.0.1 8080, or node scripts/serve-web.mjs www (--lan for a phone on the network)"
