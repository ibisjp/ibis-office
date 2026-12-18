#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (c) ibis inc.
# Additional terms under AGPL-3.0 section 7(b): see NOTICE.
#
# Checks the BOMs scripts/build-bom.py wrote for the files of a release (GitHub issue #285; the tests T2-T16 of
# tasks/doc/test-design/issue-285.md). The same script runs in sbom.yml and on a PC, in the source of the release (the tag).
#
#   scripts/check-bom.py --schema <folder> [--release <folder>] [--payload <platform>=<folder>]... [--cargo] [--expect-all] <BOM folder>
#   scripts/check-bom.py --self-test --schema <folder>
#   scripts/check-bom.py --self-test --no-schema
#
# --schema     bom-1.6.schema.json, spdx.schema.json and jsf-0.82.schema.json of github.com/CycloneDX/specification (Apache-2.0; sbom.yml
#              takes them from the tag 1.6.1 at a fixed commit). Needs the Python package jsonschema (MIT).
# --release    the release files (ibisOffice-<version>-Windows.zip, ...): each BOM's hash is the file's, and a zip's files are the BOM's.
# --payload    an unpacked Linux package (the AppImage's squashfs-root, the Flatpak's files): its files are the BOM's.
# --cargo      the crates of each BOM are those `cargo tree` gives for the target, with the licence `cargo metadata` gives.
# --expect-all every platform of build-bom.py has its SBOM and CBOM.
# What is checked for each BOM: the CycloneDX 1.6 schema; the references and bom-refs; SBOM's bom-refs in the CBOM; serialNumber, bomFormat,
# specVersion and at most 16 MiB (what actions/attest-sbom takes); the version and source commit of the tag; every licence in the list
# AGENTS.md allows (deny.toml's allow, the licences of the bundled data allowed one by one, ibis inc.'s own crates); the bundled data of the
# licence disclosure; the npm packages; the scope (incomplete, with what is outside it); a CBOM record for every crate that uses a
# cryptographic crate directly; no absolute path, user or machine name, or e-mail address.
"""Check the CycloneDX BOMs of the release files."""

import argparse
import copy
import getpass
import importlib.util
import json
from pathlib import Path
import platform as host
import re
import subprocess
import sys
import tomllib
import zipfile

MAX_SIZE = 16 * 1024 * 1024  # actions/attest-sbom (the predicate's limit)
FILES = {  # platform -> the release file, by its version
    "windows-x64": "ibisOffice-{v}-Windows.zip", "windows-arm64": "ibisOffice-{v}-Windows-arm64.zip", "macos-arm64": "ibisOffice-{v}-macOS.zip",
    "wasm": "ibisOffice-{v}-Web.zip", "linux-x64-appimage": "ibisOffice-{v}-Linux.AppImage",
    "flatpak-x64": "ibisOffice-{v}-Linux-x86_64.flatpak", "flatpak-arm64": "ibisOffice-{v}-Linux-aarch64.flatpak",
    "android-arm64": "ibisOffice-{v}-Android.aab", "android-x86_64": "ibisOffice-{v}-Android.aab",
}
# Android is distributed exclusively via Google Play (.aab, #435 D1=Option C), not attached to GitHub Releases.
STORE_ONLY_PLATFORMS = {"android-arm64", "android-x86_64"}


def load(name):
    spec = importlib.util.spec_from_file_location(name.replace("-", "_"), Path(__file__).with_name(f"{name}.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


BOM = load("build-bom")


def validator(folder):
    from jsonschema import Draft7Validator
    from referencing import Registry, Resource
    from referencing.jsonschema import DRAFT7
    registry = Registry()
    for path in sorted(Path(folder).glob("*.schema.json")):
        resource = Resource.from_contents(json.loads(path.read_text(encoding="utf-8")), default_specification=DRAFT7)
        # bom-1.6 refers to the others by their file name.
        registry = registry.with_resource(path.name, resource).with_resource(f"http://cyclonedx.org/schema/{path.name}", resource)
    return Draft7Validator(json.loads((Path(folder) / "bom-1.6.schema.json").read_text(encoding="utf-8")), registry=registry)


def allowed_licences():
    """deny.toml's allow (AGENTS.md's list for the crates)."""
    return set(tomllib.loads(Path("deny.toml").read_text(encoding="utf-8"))["licenses"]["allow"])


def expression_allowed(expression, allowed):
    """An SPDX expression is allowed when one side of each OR and both sides of each AND are (`A WITH B` is one id, as deny.toml writes it)."""
    tokens = re.findall(r"\(|\)|[^\s()]+", expression)
    position = 0

    def take():
        nonlocal position
        position += 1
        return tokens[position - 1]

    def peek():
        return tokens[position] if position < len(tokens) else None

    def atom():
        if peek() == "(":
            take()
            value = either()
            if take() != ")":
                raise ValueError(f"unbalanced: {expression}")
            return value
        ident = take()
        if peek() == "WITH":
            take()
            ident = f"{ident} WITH {take()}"
        return ident in allowed

    def both():
        value = atom()
        while peek() == "AND":
            take()
            value = atom() and value
        return value

    def either():
        value = both()
        while peek() == "OR":
            take()
            value = both() or value
        return value

    try:
        value = either()
    except (IndexError, ValueError):
        return False
    return value and position == len(tokens)


def personal_patterns():
    """What names the machine or its user: absolute paths, e-mail addresses, the user and the machine."""
    words = {w for w in (getpass.getuser(), host.node()) if w and len(w) >= 3}
    return [re.compile(r"(?<![A-Za-z])[A-Za-z]:(\\|/(?!/))"),  # C:\ or C:/ (not the s:// of a URL)
re.compile(r"(^|[^A-Za-z0-9.])/(Users|home|root|runner|tmp|private|var|opt)/"),
            re.compile(r"\.cargo[\\/]registry"),
            re.compile(r"(?<![:/\w.-])[\w.+-]+@[\w-]+\.[A-Za-z][\w.-]*"),  # an address (not pkg:npm/x@1.0 nor a URL's user)
            *[re.compile(rf"(?<![\w-]){re.escape(w)}(?![\w-])", re.I) for w in sorted(words)]]


def strings(value):
    if isinstance(value, dict):
        for v in value.values():
            yield from strings(v)
    elif isinstance(value, list):
        for v in value:
            yield from strings(v)
    elif isinstance(value, str):
        yield value


def property_value(bom, name):
    return next((p["value"] for p in bom["metadata"].get("properties", ()) if p["name"] == name), None)


def check_one(path, bom, schema, allowed, platform, kind, context):
    errors = []
    size = path.stat().st_size if path else len(json.dumps(bom))
    if size > MAX_SIZE:
        errors.append(f"{size} bytes: more than actions/attest-sbom takes ({MAX_SIZE})")
    for key in ("bomFormat", "specVersion", "serialNumber"):
        if not bom.get(key):
            errors.append(f"no {key} (actions/attest-sbom: Unsupported SBOM format)")
    if schema is not None:
        errors += [f"schema: {'/'.join(map(str, e.absolute_path))}: {e.message[:200]}" for e in schema.iter_errors(bom)]
    components = bom.get("components", [])
    refs = [c.get("bom-ref") for c in components]
    if len(set(refs)) != len(refs):
        errors.append("a bom-ref twice")
    known = set(refs) | {bom.get("metadata", {}).get("component", {}).get("bom-ref")}
    for dependency in bom.get("dependencies", ()):
        for ref in [dependency.get("ref"), *dependency.get("dependsOn", ())]:
            if ref not in known:
                errors.append(f"dangling reference: {ref}")
    # The version and the source commit of the tag.
    label = BOM.PLATFORMS[platform][0]
    version = next(line.split("\t", 1)[1].strip() for line in Path("crates/build-version.txt").read_text().splitlines() if line.startswith(f"{label}\t"))
    if bom["metadata"]["component"].get("version") != version:
        errors.append(f"version {bom['metadata']['component'].get('version')}, the source says {version}")
    if property_value(bom, "ibisOffice:sourceCommit") != context["commit"]:
        errors.append(f"source commit {property_value(bom, 'ibisOffice:sourceCommit')}, the source is {context['commit']}")
    # The scope: incomplete, and what is outside it.
    if [c.get("aggregate") for c in bom.get("compositions", ())] != ["incomplete"] or "outside scope" not in (property_value(bom, "ibisOffice:inventoryScope") or ""):
        errors.append("the scope (compositions incomplete and what is outside it) is not written")
    # Licences.
    for c in components:
        if c.get("type") == "cryptographic-asset" or c.get("bom-ref", "").startswith("ibisoffice:elf:"):
            continue
        if c.get("type") == "file":
            continue  # the files of the payload: their licences are those of what they are (the crates and the bundled data)
        own = any(p["name"] == "ibisOffice:sourcePath" and p["value"].startswith("crates/") for p in c.get("properties", ()))
        licences = c.get("licenses")
        if not licences:
            errors.append(f"{c.get('name')}: no licence")
            continue
        for licence in licences:
            if "expression" in licence:
                if not (own and licence["expression"] == "AGPL-3.0-only") and not expression_allowed(licence["expression"], allowed):
                    errors.append(f"{c.get('name')} {c.get('version', '')}: {licence['expression']} is not in the allowed list")
            elif not (licence.get("license", {}).get("name", "").startswith("license-file:") or c.get("bom-ref", "").startswith("ibisoffice:bundled:")):
                errors.append(f"{c.get('name')}: a licence by name only")
    # The bundled data of the licence disclosure.
    build = BOM.PLATFORMS[platform][4]
    want = {name: spdx for name, _, _, spdx in BOM.bundled_parts(build)}
    have = {c["name"]: c for c in components if c.get("bom-ref", "").startswith("ibisoffice:bundled:")}
    if set(want) != set(have):
        errors.append(f"bundled data: missing {sorted(set(want) - set(have))}, not in the table {sorted(set(have) - set(want))}")
    for name, spdx in want.items():
        if name in have and spdx and have[name]["licenses"] != [{"expression": spdx}]:
            errors.append(f"bundled {name}: licence {have[name]['licenses']} is not {spdx}")
    material = have.get(next((n for n in have if n.startswith("Material Symbols")), ""), {})
    if material and not any(p["name"] == "ibisOffice:source" and re.search(r"[0-9a-f]{40}", p["value"]) for p in material.get("properties", ())):
        errors.append("Material Symbols: no source commit")
    # npm: only the Web file's BOM, all of package-lock.json, scope excluded.
    # By name and version: the lock can hold two versions of a package (string-width 7.2.0 and 8.3.0, 0.8.12).
    npm = {(c["name"], c.get("version")): c for c in components if c.get("bom-ref", "").startswith("pkg:npm/")}
    if platform == "wasm":
        lock = json.loads(Path("package-lock.json").read_text(encoding="utf-8"))["packages"]
        want_npm = {(k.split("node_modules/")[-1], v.get("version")): v for k, v in lock.items() if k.startswith("node_modules/")}
        if set(npm) != set(want_npm):
            errors.append(f"npm: missing {sorted(set(want_npm) - set(npm))}, extra {sorted(set(npm) - set(want_npm))}")
        for key, c in npm.items():
            if key in want_npm and (c.get("scope") != "excluded" or c.get("licenses") != [{"expression": want_npm[key].get("license")}]):
                errors.append(f"npm {key[0]} {key[1]}: licence or scope (excluded) is not package-lock.json's")
    elif npm:
        errors.append("npm packages in a BOM that is not the Web file's")
    # The crates and their licences, as cargo gives them.
    if context.get("cargo"):
        errors += check_crates(bom, platform, context)
    # Cryptography: every crate that uses a cryptographic crate directly has a record.
    if kind == "cbom":
        names = {c["bom-ref"]: c.get("name") for c in components}
        for dependency in bom.get("dependencies", ()):
            ref = dependency["ref"]
            if not ref.startswith("pkg:cargo/") or names.get(ref) in BOM.CRYPTO_CRATES:
                continue
            uses = [d for d in dependency["dependsOn"] if names.get(d) in BOM.CRYPTO_CRATES]
            if uses and not any(d.startswith("ibisoffice:crypto:") for d in dependency["dependsOn"]):
                errors.append(f"{names[ref]} uses {', '.join(sorted({names[d] for d in uses}))} with no CBOM record")
        if platform != "wasm" and not any(c["name"] == "TLS" for c in components if c.get("type") == "cryptographic-asset"):
            errors.append("no record of the updater's HTTPS")
        if platform == "wasm" and not any("browser" in p["value"] for c in components if c.get("type") == "cryptographic-asset"
                                          for p in c.get("properties", ())):
            errors.append("no record of what the browser does")
    # Nothing that names the machine or its user.
    for text in strings(bom):
        for pattern in context["personal"]:
            if pattern.search(text):
                errors.append(f"personal or local: {pattern.pattern} in {text[:80]!r}")
                break
    return errors


def check_crates(bom, platform, context):
    _, target, packages, no_default, _ = BOM.PLATFORMS[platform]
    want = {}
    selections = [(p,) for p in packages] if platform == "wasm" else [packages]
    for selection in selections:
        command = ["cargo", "tree", "--locked", "--color", "never", "--target", target, "-e", "normal,no-proc-macro", "--prefix", "none", "--format", "{p}"]
        if no_default:
            command.append("--no-default-features")
        for p in selection:
            command += ["-p", p]
        for line in subprocess.check_output(command, text=True, encoding="utf-8").splitlines():
            if not line.strip():
                continue
            name, version = line.removesuffix(" (*)").split(" ")[:2]
            want[name, version.lstrip("v")] = True
    have = {(c["name"], c["version"]): c for c in bom["components"] if c.get("bom-ref", "").startswith("pkg:cargo/")}
    errors = []
    if set(want) != set(have):
        errors.append(f"crates: missing {sorted(set(want) - set(have))[:10]}, extra {sorted(set(have) - set(want))[:10]}")
    meta = context["metadata"].setdefault(target, BOM.cargo_metadata(target))
    for key, c in have.items():
        package = meta.get(key)
        if package is None:
            errors.append(f"{key}: not in cargo metadata")
            continue
        if (package.get("source") or "").startswith("registry+") != ("purl" in c):
            errors.append(f"{key}: purl is for the crates of crates.io")
        if "purl" not in c and not any(p["name"] == "ibisOffice:sourcePath" for p in c.get("properties", ())):
            errors.append(f"{key}: neither purl nor the source's path")
        if any(p["value"].startswith("forks/") for p in c.get("properties", ()) if p["name"] == "ibisOffice:sourcePath") and \
                not any(p["name"] == "ibisOffice:forkCommit" and re.fullmatch(r"[0-9a-f]{40}", p["value"]) for p in c.get("properties", ())):
            errors.append(f"{key}: a fork's crate without its commit")
        if c.get("licenses") != BOM.crate_licenses(package):
            errors.append(f"{key}: licence {c.get('licenses')} is not the manifest's {package.get('license')}")
    return errors


def check_payload(bom, files):
    """files: path -> SHA-256 of the payload; the BOM's file components are the same."""
    have = {c["name"]: (c.get("hashes") or [{}])[0].get("content") for c in bom["components"] if c.get("type") == "file"}
    errors = []
    if set(have) != set(files):
        errors.append(f"payload: missing {sorted(set(files) - set(have))[:10]}, extra {sorted(set(have) - set(files))[:10]}")
    errors += [f"payload {name}: hash differs" for name in sorted(set(have) & set(files)) if files[name] is not None and have[name] != files[name]]
    return errors


def zip_files(path):
    import hashlib
    out = {}
    with zipfile.ZipFile(path) as archive:
        for entry in archive.infolist():
            if entry.is_dir():
                continue
            with archive.open(entry) as stream:
                out[entry.filename] = None if (entry.external_attr >> 16) & 0o170000 == 0o120000 else BOM.stream_sha256(stream)
    return out


def folder_files(folder):
    folder = Path(folder)
    return {p.relative_to(folder).as_posix(): (None if p.is_symlink() else BOM.sha256(p)) for p in sorted(folder.rglob("*"))
            if p.is_symlink() or p.is_file()}


def run(args):
    schema = validator(args.schema)
    allowed = allowed_licences()
    context = {"commit": subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip(), "cargo": args.cargo, "metadata": {},
               "personal": personal_patterns()}
    folder = Path(args.boms)
    payloads = dict(p.split("=", 1) for p in args.payload)
    failed = False
    found = 0
    for platform in BOM.PLATFORMS:
        pair = {kind: folder / f"{platform}.{kind}.cdx.json" for kind in ("sbom", "cbom")}
        if not any(p.exists() for p in pair.values()):
            required = (args.expect_all and platform not in STORE_ONLY_PLATFORMS) or (
                args.expect_android and platform in STORE_ONLY_PLATFORMS
            )
            if required:
                print(f"{platform}: no SBOM nor CBOM")
                failed = True
            continue
        boms = {}
        for kind, path in pair.items():
            if not path.exists():
                print(f"{path.name}: missing")
                failed = True
                continue
            found += 1
            boms[kind] = json.loads(path.read_text(encoding="utf-8"))
            errors = check_one(path, boms[kind], schema, allowed, platform, kind, context)
            if args.release:
                version = boms[kind]["metadata"]["component"]["version"]
                release = Path(args.release) / FILES[platform].format(v=version)
                if not release.exists():
                    errors.append(f"no release file {release.name}")
                else:
                    if boms[kind]["metadata"]["component"]["hashes"][0]["content"] != BOM.sha256(release):
                        errors.append(f"the hash is not that of {release.name}")
                    if release.suffix in (".zip", ".aab", ".apk"):
                        errors += check_payload(boms[kind], zip_files(release))
            if platform in payloads:
                errors += check_payload(boms[kind], folder_files(payloads[platform]))
                if not any(c.get("bom-ref", "").startswith("ibisoffice:elf:") for c in boms[kind]["components"]):
                    errors.append("no ELF DT_NEEDED of the Linux package")
            print(f"{path.name}: {len(errors)} errors, {len(boms[kind].get('components', ()))} components, {path.stat().st_size} bytes")
            for error in errors[:30]:
                print(f"  {error}")
            failed |= bool(errors)
        if len(boms) == 2:
            missing = {c["bom-ref"] for c in boms["sbom"]["components"]} - {c["bom-ref"] for c in boms["cbom"]["components"]}
            if missing:
                print(f"{platform}: {len(missing)} components of the SBOM not in the CBOM")
                failed = True
    if not found:
        print(f"no BOM in {folder}")
        failed = True
    return 1 if failed else 0


def self_test(schema_folder):
    """The checks refuse what they are for (T4, T5, T8, T13, T14, T16 of the test design): each broken copy of a small good BOM fails."""
    schema = validator(schema_folder) if schema_folder else None
    allowed = allowed_licences()
    commit = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
    version = next(line.split("\t", 1)[1].strip() for line in Path("crates/build-version.txt").read_text().splitlines() if line.startswith("Windows\t"))
    bundled = [{"type": "data", "bom-ref": f"ibisoffice:bundled:{i}", "name": name,
                "licenses": [{"expression": spdx}] if spdx else [{"license": {"name": lic}}],
                "properties": [{"name": "ibisOffice:source", "value": "x " + "a" * 40}]} for i, (name, _, lic, spdx) in enumerate(BOM.bundled_parts("windows"))]
    good = {
        "bomFormat": "CycloneDX", "specVersion": "1.6", "serialNumber": "urn:uuid:00000000-0000-5000-8000-000000000000", "version": 1,
        "metadata": {"component": {"type": "application", "bom-ref": "app", "name": "ibisOffice windows-x64", "version": version,
                                   "hashes": [{"alg": "SHA-256", "content": "0" * 64}]},
                     "properties": [{"name": "ibisOffice:sourceCommit", "value": commit},
                                    {"name": "ibisOffice:inventoryScope", "value": "the OS is outside scope"}]},
        "components": [{"type": "library", "bom-ref": "pkg:cargo/ibis-ooxml@1.0.0", "name": "ibis-ooxml", "version": "1.0.0",
                        "licenses": [{"expression": "AGPL-3.0-only"}], "properties": [{"name": "ibisOffice:sourcePath", "value": "crates/ibis-ooxml"}]},
                       {"type": "library", "bom-ref": "pkg:cargo/aes@0.8.4", "name": "aes", "version": "0.8.4", "purl": "pkg:cargo/aes@0.8.4",
                        "licenses": [{"expression": "MIT OR Apache-2.0"}]},
                       {"type": "cryptographic-asset", "bom-ref": "ibisoffice:crypto:TLS", "name": "TLS",
                        "cryptoProperties": {"assetType": "protocol", "protocolProperties": {"type": "tls"}}},
                       *bundled],
        "compositions": [{"aggregate": "incomplete"}],
        "dependencies": [{"ref": "app", "dependsOn": ["pkg:cargo/ibis-ooxml@1.0.0"]},
                         {"ref": "pkg:cargo/ibis-ooxml@1.0.0", "dependsOn": ["pkg:cargo/aes@0.8.4", "ibisoffice:crypto:TLS"]},
                         {"ref": "pkg:cargo/aes@0.8.4", "dependsOn": []}, {"ref": "ibisoffice:crypto:TLS", "dependsOn": []},
                         *[{"ref": b["bom-ref"], "dependsOn": []} for b in bundled]],
    }
    context = {"commit": commit, "cargo": False, "metadata": {}, "personal": personal_patterns()}

    def errors(bom):
        return check_one(None, bom, schema, allowed, "windows-x64", "cbom", context)

    assert errors(good) == [], errors(good)

    def broken(change):
        bom = copy.deepcopy(good)
        change(bom)
        return bom

    cases = {
        "T4 no specVersion": lambda b: b.pop("specVersion"),
        "T5 a dangling reference": lambda b: b["dependencies"][0]["dependsOn"].append("pkg:cargo/gone@1.0.0"),
        "T5 a bom-ref twice": lambda b: b["components"].append(copy.deepcopy(b["components"][1])),
        "T8 GPL": lambda b: b["components"].append({"type": "library", "bom-ref": "pkg:cargo/gpl@1.0.0", "name": "gpl", "version": "1.0.0",
                                                    "licenses": [{"expression": "GPL-3.0-only"}]}),
        "T8 AGPL not ours": lambda b: b["components"][1].update(licenses=[{"expression": "AGPL-3.0-only"}]),
        "T8 MIT AND LGPL": lambda b: b["components"][1].update(licenses=[{"expression": "MIT AND LGPL-2.1-only"}]),
        "T9 a bundled row missing": lambda b: b["components"].remove(next(c for c in b["components"] if c["name"] == "Lucide")),
        "T12 complete": lambda b: b["compositions"][0].update(aggregate="complete"),
        "T13 a crypto use with no record": lambda b: b["dependencies"][1]["dependsOn"].remove("ibisoffice:crypto:TLS"),
        "T14 a Windows path": lambda b: b["components"][0]["properties"].append({"name": "x", "value": "C:\\Users\\someone\\crate"}),
        "T14 a home path": lambda b: b["components"][0]["properties"].append({"name": "x", "value": "/home/someone/crate"}),
        "T14 an e-mail address": lambda b: b["components"][0]["properties"].append({"name": "x", "value": "someone@example.com"}),
        "T16 no serialNumber (0.8.11)": lambda b: b.pop("serialNumber"),
        "R2 another commit": lambda b: b["metadata"]["properties"][0].update(value="0" * 40),
    }
    if schema is not None:
        cases["T4 hashes.alg SHA256"] = lambda b: b["metadata"]["component"]["hashes"][0].update(alg="SHA256")
        cases["T4 type lib"] = lambda b: b["components"][1].update(type="lib")
    for name, change in cases.items():
        assert errors(broken(change)), f"{name}: accepted"
    assert expression_allowed("(MIT OR Apache-2.0) AND Unicode-3.0", allowed)
    assert expression_allowed("Apache-2.0 WITH LLVM-exception", allowed)
    assert not expression_allowed("GPL-2.0-only OR LGPL-2.1-only", allowed)
    # Policy (#285): BOMs must not carry export-control classifications.
    good_json = json.dumps(good, ensure_ascii=False)
    for forbidden in ("EAR Cat", "export control", "export-control"):
        assert forbidden.lower() not in good_json.lower(), f"unexpected export-control string in BOM: {forbidden}"
    mode = "with schema" if schema is not None else "no schema"
    print(f"check-bom self-test: OK ({len(cases)} broken BOMs refused, {mode})")
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("boms", nargs="?")
    parser.add_argument("--schema")
    parser.add_argument("--no-schema", action="store_true", help="allow --self-test without CycloneDX JSON schema files")
    parser.add_argument("--release")
    parser.add_argument("--payload", action="append", default=[])
    parser.add_argument("--cargo", action="store_true")
    parser.add_argument("--expect-all", action="store_true")
    parser.add_argument("--expect-android", action="store_true")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        if not args.schema and not args.no_schema:
            parser.error("--self-test requires --schema <folder> or --no-schema")
        return self_test(args.schema)
    if not args.schema:
        parser.error("--schema is required")
    if not args.boms:
        parser.error("the BOM folder")
    return run(args)


if __name__ == "__main__":
    sys.exit(main())
