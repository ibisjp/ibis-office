#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (c) ibis inc.
# Additional terms under AGPL-3.0 section 7(b): see NOTICE.
#
# Summarize Cargo.lock and package-lock.json dependency diffs between two Git refs or files (GitHub issue #285).
# Highlights added, removed, updated, and same-version checksum/source changes, plus crates in build-bom.py's
# CRYPTO_CRATES (for CBOM review) and non-dev npm runtime additions. Does not perform export-control classification.
#
#   scripts/diff-lockfiles.py <base_ref> <head_ref> [--format md|json] [--out FILE]
#   scripts/diff-lockfiles.py --old-cargo FILE --new-cargo FILE [--old-npm FILE --new-npm FILE] [--format md|json]
#   scripts/diff-lockfiles.py --self-test
"""Generate deterministic Markdown or JSON diff tables for Cargo.lock and package-lock.json."""

import argparse
from collections import defaultdict
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tomllib


def load_crypto_crates() -> set[str]:
    """Single source of truth for cryptographic crate names: scripts/build-bom.py CRYPTO_CRATES."""
    bom_path = Path(__file__).with_name("build-bom.py")
    spec = importlib.util.spec_from_file_location("build_bom", bom_path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return set(module.CRYPTO_CRATES)


def parse_cargo_lock(text: str) -> dict[str, dict[str, dict]]:
    """name -> {version: {source, checksum}}."""
    if not text.strip():
        return {}
    data = tomllib.loads(text)
    out: dict[str, dict[str, dict]] = defaultdict(dict)
    for pkg in data.get("package", ()):
        name = str(pkg["name"])
        version = str(pkg["version"])
        out[name][version] = {
            "source": str(pkg.get("source", "workspace")),
            "checksum": str(pkg.get("checksum", "")),
        }
    return dict(out)


def parse_package_lock(text: str) -> dict[str, dict[str, dict]]:
    """npm package name -> {version: {dev, license, integrity}}."""
    if not text.strip():
        return {}
    data = json.loads(text)
    out: dict[str, dict[str, dict]] = defaultdict(dict)
    for where, pkg in sorted((data.get("packages") or {}).items()):
        if not where.startswith("node_modules/"):
            continue
        name = where.split("node_modules/")[-1]
        version = str(pkg.get("version", ""))
        if not version:
            continue
        out[name][version] = {
            "dev": bool(pkg.get("dev", False)),
            "license": str(pkg.get("license", "")),
            "integrity": str(pkg.get("integrity", "")),
        }
    return dict(out)


def diff_packages(old: dict[str, dict[str, dict]], new: dict[str, dict[str, dict]], *, crypto_crates: set[str] | None = None, is_npm: bool = False) -> dict:
    """Compute added, removed, updated, and checksum/source-changed entries cleanly across multi-version packages."""
    added, removed, updated, integrity_changed = [], [], [], []
    all_names = sorted(set(old) | set(new))
    for name in all_names:
        old_vers = old.get(name, {})
        new_vers = new.get(name, {})
        old_only = sorted(set(old_vers) - set(new_vers))
        new_only = sorted(set(new_vers) - set(old_vers))
        common = sorted(set(old_vers) & set(new_vers))

        notes = []
        if crypto_crates and name in crypto_crates:
            notes.append("crypto-crate (CBOM review)")

        for ver in common:
            o_meta, n_meta = old_vers[ver], new_vers[ver]
            if is_npm:
                if o_meta["integrity"] != n_meta["integrity"]:
                    integrity_changed.append({
                        "name": name, "version": ver,
                        "oldIntegrity": o_meta["integrity"], "newIntegrity": n_meta["integrity"],
                        "notes": ["same-version integrity changed"],
                    })
            else:
                if o_meta["checksum"] != n_meta["checksum"] or o_meta["source"] != n_meta["source"]:
                    integrity_changed.append({
                        "name": name, "version": ver,
                        "oldChecksum": o_meta["checksum"], "newChecksum": n_meta["checksum"],
                        "oldSource": o_meta["source"], "newSource": n_meta["source"],
                        "notes": [*notes, "same-version checksum/source changed"],
                    })

        if old_only and new_only:
            extra_notes = list(notes)
            if is_npm and any(not new_vers[v]["dev"] for v in new_only):
                extra_notes.append("non-dev npm dependency (review Web BOM)")
            updated.append({
                "name": name,
                "from": old_only,
                "to": new_only,
                "notes": extra_notes,
            })
        elif new_only:
            for ver in new_only:
                extra_notes = list(notes)
                if is_npm and not new_vers[ver]["dev"]:
                    extra_notes.append("non-dev npm dependency (review Web BOM)")
                added.append({"name": name, "version": ver, "notes": extra_notes})
        elif old_only:
            for ver in old_only:
                removed.append({"name": name, "version": ver, "notes": list(notes)})

    return {
        "added": added,
        "removed": removed,
        "updated": updated,
        "integrityChanged": integrity_changed,
    }


def render_section(title: str, diff: dict) -> list[str]:
    total = sum(len(diff[k]) for k in ("added", "removed", "updated", "integrityChanged"))
    lines = [
        f"## {title}",
        "",
        f"- Added: {len(diff['added'])} / Updated: {len(diff['updated'])} / Removed: {len(diff['removed'])} / Checksum or Source Changed: {len(diff['integrityChanged'])}",
        "",
    ]
    if total == 0:
        lines.append("No changes.")
        lines.append("")
        return lines

    lines.extend([
        "| Change | Package | Old | New | Notes |",
        "| --- | --- | --- | --- | --- |",
    ])
    for item in diff["integrityChanged"]:
        lines.append(f"| Checksum/Source | `{item['name']}` | `{item['version']}` | `{item['version']}` | {'; '.join(item['notes'])} |")
    for item in diff["added"]:
        lines.append(f"| Added | `{item['name']}` | - | `{item['version']}` | {'; '.join(item['notes']) or '-'} |")
    for item in diff["updated"]:
        lines.append(f"| Updated | `{item['name']}` | `{', '.join(item['from'])}` | `{', '.join(item['to'])}` | {'; '.join(item['notes']) or '-'} |")
    for item in diff["removed"]:
        lines.append(f"| Removed | `{item['name']}` | `{item['version']}` | - | {'; '.join(item['notes']) or '-'} |")
    lines.append("")
    return lines


def format_markdown(label: str, cargo_diff: dict | None, npm_diff: dict | None) -> str:
    lines = [f"# Lockfile Dependency Diff ({label})", ""]
    if cargo_diff is not None:
        lines.extend(render_section("Cargo.lock", cargo_diff))
    if npm_diff is not None:
        lines.extend(render_section("package-lock.json", npm_diff))
    return "\n".join(lines).rstrip() + "\n"


def git_show_optional(ref: str, rel_path: str) -> str:
    proc = subprocess.run(["git", "show", f"{ref}:{rel_path}"], capture_output=True, text=True, encoding="utf-8")
    if proc.returncode != 0:
        return ""
    return proc.stdout


def self_test() -> int:
    crypto = load_crypto_crates()
    assert "aes" in crypto and "sha2" in crypto

    old_cargo = """
[[package]]
name = "alpha"
version = "1.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "aaaa"

[[package]]
name = "beta"
version = "1.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "bbbb"

[[package]]
name = "gamma"
version = "2.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "cccc"

[[package]]
name = "multi"
version = "1.0.0"
checksum = "m1"

[[package]]
name = "multi"
version = "2.0.0"
checksum = "m2"
"""
    new_cargo = """
[[package]]
name = "alpha"
version = "1.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "aaaa-changed"

[[package]]
name = "beta"
version = "1.1.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "bbbb2"

[[package]]
name = "sha2"
version = "0.10.9"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "ssss"

[[package]]
name = "multi"
version = "1.0.0"
checksum = "m1"

[[package]]
name = "multi"
version = "2.1.0"
checksum = "m21"
"""
    c_diff = diff_packages(parse_cargo_lock(old_cargo), parse_cargo_lock(new_cargo), crypto_crates=crypto)
    assert [x["name"] for x in c_diff["added"]] == ["sha2"]
    assert "crypto-crate (CBOM review)" in c_diff["added"][0]["notes"]
    assert [x["name"] for x in c_diff["removed"]] == ["gamma"]
    assert [x["name"] for x in c_diff["updated"]] == ["beta", "multi"]
    assert c_diff["updated"][1]["from"] == ["2.0.0"] and c_diff["updated"][1]["to"] == ["2.1.0"]
    assert [x["name"] for x in c_diff["integrityChanged"]] == ["alpha"]

    old_npm = json.dumps({"packages": {"node_modules/ts": {"version": "5.0.0", "dev": True, "integrity": "sha512-a"}}})
    new_npm = json.dumps({"packages": {
        "node_modules/ts": {"version": "5.1.0", "dev": True, "integrity": "sha512-b"},
        "node_modules/runtime-pkg": {"version": "1.0.0", "dev": False, "integrity": "sha512-r"},
    }})
    n_diff = diff_packages(parse_package_lock(old_npm), parse_package_lock(new_npm), is_npm=True)
    assert [x["name"] for x in n_diff["added"]] == ["runtime-pkg"]
    assert any("non-dev" in note for note in n_diff["added"][0]["notes"])
    assert [x["name"] for x in n_diff["updated"]] == ["ts"]

    # Identical lockfiles -> zero changes
    empty = diff_packages(parse_cargo_lock(old_cargo), parse_cargo_lock(old_cargo), crypto_crates=crypto)
    assert all(not empty[k] for k in empty)

    md = format_markdown("self-test", c_diff, n_diff)
    assert "## Cargo.lock" in md and "## package-lock.json" in md and "sha2" in md and "runtime-pkg" in md
    for forbidden in ("EAR Cat", "export control", "export-control"):
        assert forbidden.lower() not in md.lower(), f"unexpected export-control text: {forbidden}"

    print("diff-lockfiles self-test: OK (Cargo + npm + multi-version + checksum + crypto + non-dev)")
    return 0


def main() -> int:
    if "--self-test" in sys.argv[1:]:
        return self_test()
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("refs", nargs="*", help="Two git refs: <base_ref> <head_ref>")
    parser.add_argument("--old-cargo", type=Path)
    parser.add_argument("--new-cargo", type=Path)
    parser.add_argument("--old-npm", type=Path)
    parser.add_argument("--new-npm", type=Path)
    parser.add_argument("--format", choices=("md", "json"), default="md")
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()

    crypto = load_crypto_crates()
    cargo_diff = None
    npm_diff = None

    if len(args.refs) == 2:
        base_ref, head_ref = args.refs
        label = f"{base_ref}..{head_ref}"
        cargo_diff = diff_packages(
            parse_cargo_lock(git_show_optional(base_ref, "Cargo.lock")),
            parse_cargo_lock(git_show_optional(head_ref, "Cargo.lock")),
            crypto_crates=crypto,
        )
        npm_diff = diff_packages(
            parse_package_lock(git_show_optional(base_ref, "package-lock.json")),
            parse_package_lock(git_show_optional(head_ref, "package-lock.json")),
            is_npm=True,
        )
    elif args.old_cargo or args.new_cargo or args.old_npm or args.new_npm:
        label = "files"
        if args.old_cargo and args.new_cargo:
            cargo_diff = diff_packages(
                parse_cargo_lock(args.old_cargo.read_text(encoding="utf-8")),
                parse_cargo_lock(args.new_cargo.read_text(encoding="utf-8")),
                crypto_crates=crypto,
            )
        if args.old_npm and args.new_npm:
            npm_diff = diff_packages(
                parse_package_lock(args.old_npm.read_text(encoding="utf-8")),
                parse_package_lock(args.new_npm.read_text(encoding="utf-8")),
                is_npm=True,
            )
    else:
        parser.error("provide either <base_ref> <head_ref> or --old-cargo/--new-cargo")

    if args.format == "json":
        text = json.dumps({"label": label, "cargo": cargo_diff, "npm": npm_diff}, ensure_ascii=False, indent=2) + "\n"
    else:
        text = format_markdown(label, cargo_diff, npm_diff)

    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(text, encoding="utf-8", newline="\n")
    else:
        sys.stdout.write(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
