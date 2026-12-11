#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (c) ibis inc.
# Additional terms under AGPL-3.0 section 7(b): see NOTICE.
# Fails when the paths or names of the machine that built a distribution are found in what is distributed (GitHub #357, the debug symbols attached to a release):
#
#   scripts/check-symbol-paths.sh <directory or .zip>...
#
# Every file under a directory (a .dSYM, an .app) and every member of a .zip is read as bytes (like `strings -a | grep`) and searched for
#   - $HOME (the home folder of whoever runs this), and the user name ($USER / whoami) when it has 4 letters or more,
#   - the shape of a user's folder: /Users/<name>/ (any name: the other folders under /Users are found too), and C:\Users\<name>\,
#   - /private/var/folders and /Volumes/ (the temporary folders and the volumes of the build machine),
#   - the host name (4 letters or more, not "localhost").
# Names that short are searched only in the shape of a path (so that a user called "a" or "user" does not match every file).
# Each finding prints the file and the 60 bytes around it; the exit code is 1 if there is one. A check that always said "none" would be worth nothing:
# `scripts/check-symbol-paths.sh --self-test` writes a file that has the user's name in it and expects this script to fail on it.
set -euo pipefail
cd "$(dirname "$0")/.."

if [[ "${1:-}" == "--self-test" ]]; then
  dir=$(mktemp -d "${TMPDIR:-/tmp}/check-symbol-paths.XXXXXX")
  trap 'rm -rf "$dir"' EXIT
  printf 'x\0DW_AT_comp_dir /Users/%s/develop/ibisOffice\0y' "${USER:-someone}" > "$dir/dummy.macho"
  if "$0" "$dir" >/dev/null 2>&1; then echo "self-test: a file with /Users/${USER:-someone}/ in it was not found" >&2; exit 1; fi
  printf 'x\0crates.io/serde-1.0/src/lib.rs\0y' > "$dir/clean.macho"
  rm -f "$dir/dummy.macho"
  "$0" "$dir" >/dev/null 2>&1 || { echo "self-test: a clean file was reported" >&2; exit 1; }
  echo "self-test: ok"
  exit 0
fi
[[ $# -gt 0 ]] || { echo "usage: $0 <directory or .zip>... | --self-test" >&2; exit 2; }

CHECK_HOME="${HOME:-}" CHECK_USER="${USER:-$(whoami)}" CHECK_HOST="$(hostname -s 2>/dev/null || hostname)" exec python3 -I - "$@" <<'PY'
import os, re, sys, zipfile

home, user, host = os.environ["CHECK_HOME"], os.environ["CHECK_USER"], os.environ["CHECK_HOST"]
patterns = [rb"/Users/[A-Za-z0-9._ -]+/", rb"/Users/[A-Za-z0-9._ -]+\0", rb"C:\\Users\\[A-Za-z0-9._ -]+\\", rb"/private/var/folders", rb"/Volumes/"]
if len(home) > 1 and home != "/":
    patterns.append(re.escape(home.encode()))
if len(user) >= 4:
    patterns.append(rb"(?i)" + re.escape(user.encode()))
if len(host) >= 4 and host.lower() != "localhost":
    patterns.append(rb"(?i)" + re.escape(host.encode()))
# `(?i)` may only lead a whole expression: the alternatives are searched one by one.
regexes = [re.compile(p) for p in patterns]

CHUNK, KEEP = 64 << 20, 256
found = 0

def show(name, data, base, m):
    global found
    found += 1
    a, b = max(0, m.start() - 30), min(len(data), m.end() + 30)
    text = data[a:b].decode("latin-1").replace("\0", "\\0")
    print(f"{name}: offset {base + m.start()}: ...{text}...")

def scan(name, read):
    tail, base = b"", 0
    while True:
        block = read(CHUNK)
        if not block:
            break
        data = tail + block
        base_of_data = base - len(tail)
        for rx in regexes:
            for m in rx.finditer(data):
                if m.end() > len(tail) or not tail:  # not one that the last block already had
                    show(name, data, base_of_data, m)
        tail, base = data[-KEEP:], base + len(block)

for root in sys.argv[1:]:
    if os.path.isdir(root):
        for d, _, files in os.walk(root):
            for f in files:
                p = os.path.join(d, f)
                if os.path.islink(p) or not os.path.isfile(p):
                    continue
                with open(p, "rb") as fh:
                    scan(p, fh.read)
    elif zipfile.is_zipfile(root):
        with zipfile.ZipFile(root) as z:
            for info in z.infolist():
                if info.is_dir():
                    continue
                # the name of a member is checked as well
                for rx in regexes:
                    m = rx.search(info.filename.encode())
                    if m:
                        show(root + "!" + info.filename, info.filename.encode(), 0, m)
                with z.open(info) as fh:
                    scan(root + "!" + info.filename, fh.read)
    elif os.path.isfile(root):
        with open(root, "rb") as fh:
            scan(root, fh.read)
    else:
        print(f"{root}: not found", file=sys.stderr)
        sys.exit(2)

if found:
    print(f"check-symbol-paths: {found} place(s) with the paths or names of this machine", file=sys.stderr)
    sys.exit(1)
print("check-symbol-paths: none found")
PY
