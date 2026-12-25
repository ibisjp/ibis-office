#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (c) ibis inc.
# Additional terms under AGPL-3.0 section 7(b): see NOTICE.
#
# Based on scripts/build-bom.py of masanork's fork (github.com/masanork/ibis-office, commit a3f62b8ca26d, GitHub issue #285), taken in with
# the author's CLA agreement. Changes: the platforms ibisOffice releases (Windows x64 and ARM64, macOS, Linux AppImage and Flatpak, Web), the
# version from crates/build-version.txt, the crypto records of this source tree only, and a self-check (`--check`) of the references and
# the hash in place of the XLSX conversion (the converter is not in this tree yet).
#
#   scripts/build-bom.py <platform> <distributed file> <output folder> [--appdir DIR] [--check]
#
# Run it in the source of the release (the tag): the source commit, the version (crates/build-version.txt), Cargo.lock and the crates are
# read from the current folder. It writes <platform>.sbom.cdx.json and <platform>.cbom.cdx.json (CycloneDX 1.6) for the file:
# - the Cargo dependencies of what was built for the target (`cargo tree`, no build), each with its licence as its manifest gives it (the
#   SPDX expression, or the text of its license-file), the SHA-256 crates.io published (Cargo.lock's checksum), and for the crates of this
#   repository and of the GPUI forks (forks/<name>, published as github.com/ibisjp/<name>) the path in the tree and the fork's commit, never
#   the absolute path of the machine that wrote the BOM;
# - the data, fonts and icons bundled (scripts/gen-web-licenses.py's bundled_parts, the table of the licence disclosure);
# - the files in the payload with their SHA-256, and the shared libraries an ELF names;
# - for the Web file, the npm packages of package-lock.json with the scope "excluded" (they build or test www/, none is in the file);
# - (CBOM) the cryptographic algorithms and protocols the code linked in uses, reviewed in the source (CRYPTO_RECORDS). A crate that uses a
#   cryptographic crate directly and has no record stops the run: its use is to be reviewed and recorded first.
# The inventory is marked incomplete (what the OS or the runtime provides is outside it). The same file gives the same BOM, byte for byte.
"""Generate scoped CycloneDX inventories for ibisOffice CI build outputs."""

import argparse
import base64
from collections import defaultdict
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import tomllib
import uuid
from urllib.parse import quote
import zipfile

# platform: (the line of crates/build-version.txt, Cargo target, the packages built, no default features, the build of the licence table)
PLATFORMS = {
    "linux-x64-appimage": ("Linux", "x86_64-unknown-linux-gnu", ("ibis-office-app", "ibis-appimage"), False, "linux"),
    "flatpak-x64": ("Linux", "x86_64-unknown-linux-gnu", ("ibis-office-app",), False, "linux"),
    "flatpak-arm64": ("Linux", "aarch64-unknown-linux-gnu", ("ibis-office-app",), False, "linux"),
    "macos-arm64": ("macOS", "aarch64-apple-darwin", ("ibis-office-app", "ibis-office-updater"), False, "macos"),
    "windows-x64": ("Windows", "x86_64-pc-windows-msvc", ("ibis-office-app", "ibis-office-updater", "ibis-mcp"), False, "windows"),
    "windows-arm64": ("Windows", "aarch64-pc-windows-msvc", ("ibis-office-app", "ibis-office-updater", "ibis-mcp"), False, "windows"),
    "wasm": ("wasm", "wasm32-unknown-unknown", ("ibis-office-app",), False, "web"),
    "android-arm64": ("Android", "aarch64-linux-android", ("ibis-office-app",), True, "android"),
    "android-x86_64": ("Android", "x86_64-linux-android", ("ibis-office-app",), True, "android"),
}
PACKAGE = re.compile(r"(\d+)\s*(\S+) v(\S+)(?: \((.*)\))?")
# The GPUI forks published on GitHub (scripts/publishForks.sh's FORKS).
FORKS = ("gpui-component", "gpui-base", "gpui-pre", "gpui-pre-apple", "gpui-pre-macos", "gpui-pre-web", "gpui-pre-windows",
         "gpui-pre-linux", "gpui-pre-wgpu")
# The crates that are cryptography: a crate that depends on one directly needs a record in CRYPTO_RECORDS (one of these depending on another
# is the implementation, not a use).
CRYPTO_CRATES = {"aead", "aegis", "aes", "aes-gcm", "blake2", "blake3", "cbc", "chacha20", "chacha20poly1305", "ctr", "des", "ecb", "ecdsa",
                 "ed25519-dalek", "hkdf", "hmac", "md-5", "md5", "native-tls", "openssl", "p256", "p384", "pbkdf2", "rc4", "rfc6979", "ring",
                 "rsa", "rustls", "sha1", "sha2", "sha3", "sm2", "sm3", "sm4"}


def bundled_parts(build):
    """The bundled data, fonts and icons of a build, from the table of the licence disclosure (one list for both)."""
    spec = importlib.util.spec_from_file_location("gen_web_licenses", Path(__file__).with_name("gen-web-licenses.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module.bundled_parts(build)


def license_choice(expression):
    """The SPDX expression of a crate's licence (an old `MIT/Apache-2.0` is `MIT OR Apache-2.0`); None when the manifest has none."""
    expression = (expression or "").strip()
    if not expression:
        return None
    return [{"expression": " OR ".join(part.strip() for part in expression.split("/"))}]


def cargo_metadata(target):
    """name, version -> the package of `cargo metadata` (licence, licence file)."""
    meta = json.loads(subprocess.check_output(["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target],
                                              text=True, encoding="utf-8"))
    return {(p["name"], p["version"]): p for p in meta["packages"]}


def crate_licenses(package):
    """The licence of a crate as its manifest gives it: the SPDX expression, or the text of its license-file (no guess of an SPDX id)."""
    licenses = license_choice(package.get("license"))
    if licenses:
        return licenses
    if package.get("license_file"):
        path = Path(package["manifest_path"]).parent / package["license_file"]
        text = path.read_text(encoding="utf-8", errors="replace").strip()
        return [{"license": {"name": f"license-file: {package['license_file']}", "text": {"contentType": "text/plain", "content": text}}}]
    raise ValueError(f"{package['name']} {package['version']} has neither license nor license-file")


def lock_checksums():
    """The SHA-256 of each crates.io crate, from Cargo.lock."""
    lock = tomllib.loads(Path("Cargo.lock").read_text(encoding="utf-8"))
    return {(p["name"], p["version"]): p["checksum"] for p in lock.get("package", ()) if "checksum" in p}


def local_source(origin):
    """Where a path crate's source is, relative to the repository (the absolute path names the machine and its user)."""
    root = Path(subprocess.check_output(["git", "rev-parse", "--show-toplevel"], text=True).strip()).resolve()
    try:
        relative = Path(origin).resolve().relative_to(root).as_posix()
    except ValueError:
        raise ValueError("a path dependency outside the repository") from None
    properties = [{"name": "ibisOffice:sourcePath", "value": relative}]
    parts = relative.split("/")
    if len(parts) >= 2 and parts[0] == "forks" and parts[1] in FORKS:
        commit = subprocess.check_output(["git", "-C", str(root / "forks" / parts[1]), "rev-parse", "HEAD"], text=True).strip()
        properties.append({"name": "ibisOffice:forkCommit", "value": commit})
        return properties, [{"type": "vcs", "url": f"https://github.com/ibisjp/{parts[1]}"}]
    return properties, [{"type": "vcs", "url": "https://github.com/ibisjp/ibis-office"}]


def cargo_graph(target, packages, no_default_features, app_ref, metadata, checksums):
    command = ["cargo", "tree", "--locked", "--color", "never", "--target", target,
               "--edges", "normal,no-proc-macro", "--prefix", "depth", "--format", "{p}"]
    if no_default_features:
        command.append("--no-default-features")
    for package in packages:
        command.extend(("-p", package))
    tree = subprocess.check_output(command, text=True, encoding="utf-8")
    components, origins, edges = {}, {}, defaultdict(set)
    ancestors = []
    roots = set()
    for line in tree.splitlines():
        if not line.strip():
            continue
        match = PACKAGE.fullmatch(line[:-4] if line.endswith(" (*)") else line)
        if not match:
            raise ValueError(f"unexpected cargo tree line: {line}")
        depth, name, version, origin = match.groups()
        depth = int(depth)
        ref = f"pkg:cargo/{name}@{version}"
        if ref in origins and origins[ref] != origin:
            raise ValueError(f"ambiguous Cargo identity: {ref}")
        origins[ref] = origin
        if ref not in components:  # cargo tree prints a crate again under each crate that uses it
            component = {"type": "library", "bom-ref": ref, "name": name, "version": version,
                         "licenses": crate_licenses(metadata[(name, version)])}
            if origin is None:
                component["purl"] = ref
                if (name, version) in checksums:
                    component["hashes"] = [{"alg": "SHA-256", "content": checksums[(name, version)]}]
            else:
                component["properties"], component["externalReferences"] = local_source(origin)
            components[ref] = component
        if depth > len(ancestors):
            raise ValueError(f"unexpected Cargo tree depth: {line}")
        del ancestors[depth:]
        if ancestors:
            edges[ancestors[-1]].add(ref)
        else:
            roots.add(name)
            edges[app_ref].add(ref)
        ancestors.append(ref)
    if roots != set(packages):
        raise ValueError(f"unexpected Cargo roots: {sorted(roots)}")
    return components, edges


def stream_sha256(stream):
    digest = hashlib.sha256()
    for chunk in iter(lambda: stream.read(1024 * 1024), b""):
        digest.update(chunk)
    return digest.hexdigest()


def sha256(path):
    with path.open("rb") as stream:
        return stream_sha256(stream)


def inventory(platform, image_hash, components, edges, scope, app_ref):
    label = PLATFORMS[platform][0]
    target = PLATFORMS[platform][1]
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
    # The version the tag's source carries (version.txt on GitHub's main moves only after the release).
    version = next(line.split("\t", 1)[1].strip() for line in Path("crates/build-version.txt").read_text().splitlines()
                   if line.startswith(f"{label}\t"))
    return {
        "bomFormat": "CycloneDX", "specVersion": "1.6", "version": 1,
        "metadata": {
            "component": {
                "type": "application", "bom-ref": app_ref, "name": f"ibisOffice {platform}",
                "version": version, "hashes": [{"alg": "SHA-256", "content": image_hash}],
                "supplier": {"name": "ibis inc."}, "licenses": [{"expression": "AGPL-3.0-only"}],
                "externalReferences": [{"type": "vcs", "url": "https://github.com/ibisjp/ibis-office"}],
            },
            "properties": [
                {"name": "ibisOffice:sourceCommit", "value": revision},
                {"name": "ibisOffice:cargoTarget", "value": target},
                {"name": "ibisOffice:inventoryScope", "value": scope},
            ],
        },
        "components": [components[ref] for ref in sorted(components)],
        "compositions": [{"aggregate": "incomplete"}],
        "dependencies": [
            {"ref": ref, "dependsOn": sorted(edges.get(ref, ()))}
            for ref in sorted([app_ref, *components])
        ],
    }


def add_elf_links(path, source, components, edges):
    with path.open("rb") as stream:
        if stream.read(4) != b"\x7fELF":
            return
    output = subprocess.check_output(
        ["readelf", "-dW", path], text=True, env={**os.environ, "LC_ALL": "C"}
    )
    for line in output.splitlines():
        if "(NEEDED)" not in line:
            continue
        match = re.search(r"Shared library: \[([^\]]+)\]$", line.strip())
        if not match:
            raise ValueError(f"unexpected ELF NEEDED entry: {line}")
        name = match[1]
        ref = f"ibisoffice:elf:needed:{quote(name, safe='')}"
        components[ref] = {
            "type": "library", "bom-ref": ref, "name": name,
            "properties": [{"name": "ibisOffice:evidence", "value": "ELF DT_NEEDED name (provided by the OS or the runtime)"}],
        }
        edges[source].add(ref)


def add_payload(appdir, components, edges, namespace):
    if not appdir.is_dir():
        raise ValueError(f"missing payload directory: {appdir}")
    for path in sorted(appdir.rglob("*")):
        name = path.relative_to(appdir).as_posix()
        ref = f"ibisoffice:{namespace}:file:{quote(name, safe='/')}"
        component = {"type": "file", "bom-ref": ref, "name": name}
        if path.is_symlink():
            component["properties"] = [
                {"name": f"ibisOffice:{namespace}:symlinkTarget", "value": os.readlink(path)},
            ]
        elif path.is_file():
            component["hashes"] = [{"alg": "SHA-256", "content": sha256(path)}]
            add_elf_links(path, ref, components, edges)
        else:
            continue
        components[ref] = component


def add_zip_payload(archive, components):
    with zipfile.ZipFile(archive) as payload:
        for entry in payload.infolist():
            if entry.is_dir():
                continue
            name = entry.filename
            ref = f"ibisoffice:archive:file:{quote(name, safe='/')}"
            if ref in components:
                raise ValueError(f"duplicate ZIP entry: {name}")
            component = {"type": "file", "bom-ref": ref, "name": name}
            with payload.open(entry) as stream:
                if stat.S_ISLNK(entry.external_attr >> 16):
                    component["properties"] = [
                        {"name": "ibisOffice:archive:symlinkTarget", "value": stream.read().decode("utf-8")},
                    ]
                else:
                    component["hashes"] = [{"alg": "SHA-256", "content": stream_sha256(stream)}]
            components[ref] = component


def add_bundled(build, components, edges, app_ref):
    """The data, fonts and icons of the licence disclosure's table, each with its licence."""
    material = Path("crates/ibis-office-shell/icons/material/README.md")
    material_source = next((line[2:].strip() for line in material.read_text(encoding="utf-8").splitlines() if line.startswith("- 出典")), "")
    for name, use, licence, spdx in bundled_parts(build):
        ref = f"ibisoffice:bundled:{quote(name, safe='')}"
        component = {"type": "data", "bom-ref": ref, "name": name,
                     "licenses": [{"expression": spdx}] if spdx else [{"license": {"name": licence}}],
                     "properties": [{"name": "ibisOffice:use", "value": use}]}
        if name.startswith("Material Symbols") and material_source:
            component["properties"].append({"name": "ibisOffice:source", "value": material_source})
        components[ref] = component
        edges[app_ref].add(ref)


def add_npm(components):
    """The npm packages of package-lock.json: they build (tsc) or test www/, and none of them is shipped, so their scope is "excluded"."""
    lock = json.loads(Path("package-lock.json").read_text(encoding="utf-8"))
    for where, package in sorted(lock.get("packages", {}).items()):
        if not where.startswith("node_modules/"):
            continue
        if not package.get("dev"):
            raise ValueError(f"{where} is not a dev dependency: review whether it is in the Web file")
        name = where.split("node_modules/")[-1]
        version = package["version"]
        purl = f"pkg:npm/{quote(name, safe='/')}@{version}"
        component = {"type": "library", "bom-ref": purl, "name": name, "version": version, "purl": purl, "scope": "excluded",
                     "properties": [{"name": "ibisOffice:npm", "value": "dev: builds or tests www/, not in the file"}]}
        if package.get("license"):
            component["licenses"] = [{"expression": package["license"]}]
        algorithm, _, digest = package.get("integrity", "").partition("-")
        if algorithm == "sha512" and digest:
            component["hashes"] = [{"alg": "SHA-512", "content": base64.b64decode(digest).hex()}]
        components[purl] = component


def algorithm(primitive, functions, mode=None, parameters=None):
    properties = {"primitive": primitive, "cryptoFunctions": functions}
    if mode:
        properties["mode"] = mode
    if parameters:
        properties["parameterSetIdentifier"] = parameters
    return {"assetType": "algorithm", "algorithmProperties": properties}


TLS = {"assetType": "protocol", "protocolProperties": {"type": "tls"}}


def hashes(*names):
    return {name: algorithm("hash", ["digest"]) for name in names}


def aes(mode, functions, *bits):
    return {f"AES-{b}-{mode.upper()}": algorithm("block-cipher" if mode != "gcm" else "ae", functions, mode, str(b)) for b in bits}


# The uses of cryptography, reviewed in the source (#285): (consumer, the crypto crates it uses for this, where, what for, assets, platforms
# or None for every one). A record is written when its consumer is in the BOM with those crates (a platform without the feature has
# neither); `where` is a file of this repository, or `crate:` and the third-party crate's file.
CRYPTO_RECORDS = [
    ("ibis-ooxml", ("aes", "cbc", "hmac", "sha1", "sha2"), "crates/ibis-ooxml/src/encryption.rs",
     "OOXML document encryption and decryption (MS-OFFCRYPTO Agile: AES-CBC, hash, HMAC data integrity; Standard: AES-ECB)",
     {**aes("cbc", ["encrypt", "decrypt"], 128, 192, 256), **aes("ecb", ["encrypt", "decrypt"], 128, 192, 256),
      **hashes("SHA-1", "SHA-256", "SHA-384", "SHA-512"), "HMAC": algorithm("mac", ["tag", "verify"])}, None),
    ("ibis-ooxml", ("md-5", "sha1"), "crates/ibis-ooxml/src/legacy_crypt.rs",
     "decryption of the binary Office formats' RC4 encryption (RC4 and RC4 CryptoAPI keys from MD5 / SHA-1)",
     {"RC4": algorithm("stream-cipher", ["decrypt"]), **hashes("MD5", "SHA-1")}, None),
    ("ibis-ooxml", ("sha1", "sha2"), "crates/ibis-ooxml/src/modify_password.rs",
     "the hash of the password to modify (salted, iterated SHA-1 / SHA-2)", hashes("SHA-1", "SHA-256", "SHA-384", "SHA-512"), None),
    ("ibis-ooxml", ("sha1", "sha2"), "crates/ibis-ooxml/src/signature/x509.rs",
     "verification of the digital signatures of an OPC package (XML-DSig, RSASSA-PKCS1-v1_5; the certificate is not judged)",
     {"RSASSA-PKCS1-v1_5": algorithm("signature", ["verify"]), **hashes("SHA-1", "SHA-256", "SHA-384", "SHA-512")}, None),
    ("ibis-pdf", ("aes", "cbc", "md-5", "sha2"), "crates/ibis-pdf/src/crypt.rs",
     "PDF Standard Security Handler decryption and password/key processing",
     {**aes("cbc", ["decrypt"], 128, 256), "RC4": algorithm("stream-cipher", ["decrypt"]), **hashes("MD5", "SHA-256", "SHA-384", "SHA-512")}, None),
    ("ibis-ofd", ("sm2", "sm3"), "crates/ibis-ofd/src/signature.rs",
     "OFD signature value and reference digest verification",
     {"SM2-with-SM3": algorithm("signature", ["verify"]), "SM3": algorithm("hash", ["digest"])}, None),
    ("ibis-vc", ("p256", "ring"), "crates/ibis-vc/src/sd_jwt.rs",
     "Verifiable Credentials of a sheet (SD-JWT VC, ISO mdoc, OpenID4VP): issuing and checking ES256 signatures, the digests and salts of "
     "the claims, HMAC-SHA-256",
     {"ECDSA-P-256-SHA-256": algorithm("signature", ["keygen", "sign", "verify"], parameters="P-256"),
      "HMAC-SHA-256": algorithm("mac", ["tag"]), **hashes("SHA-256")}, None),
    ("ibis-vc", ("p256", "hmac", "sha2"), "crates/ibis-vc/src/sd_jwt.rs",
     "Web: Verifiable Credentials of a sheet (SD-JWT VC, ISO mdoc, OpenID4VP): issuing and checking ES256 signatures (p256), SHA-256 digests "
     "and HMAC-SHA-256 (sha2/hmac), random salts via browser WebCrypto crypto.getRandomValues",
     {"ECDSA-P-256-SHA-256": algorithm("signature", ["keygen", "sign", "verify"], parameters="P-256"),
      "HMAC-SHA-256": algorithm("mac", ["tag"]), **hashes("SHA-256")}, ("wasm",)),
    ("ibis-office-shell", ("hmac", "sha1", "sha2"), "crates/ibis-office-shell/src/ai/aws.rs",
     "AI assistant: signing of Amazon Bedrock requests (AWS Signature Version 4) and the name of the SSO cache file (SHA-1, not for security)",
     {"HMAC-SHA-256": algorithm("mac", ["tag"]), **hashes("SHA-256", "SHA-1")}, None),
    ("ibis-office-shell", ("aes-gcm",), "crates/ibis-office-shell/src/ai/key_seal.rs",
     "AI assistant: the API keys kept encrypted in the settings file (AES-256-GCM with a random key)",
     aes("gcm", ["encrypt", "decrypt"], 256), None),
    ("ibis-office-shell", (), "crates/ibis-office-shell/src/update.rs",
     "automatic update and font download: HTTPS by the OS's curl (TLS and certificate checks are the OS's), the download checked against "
     "its .sha256 by the OS's tool (certutil, sha256sum, shasum)", {"TLS": TLS, **hashes("SHA-256")},
     ("windows-x64", "windows-arm64", "macos-arm64", "linux-x64-appimage", "flatpak-x64", "flatpak-arm64")),
    ("ibis-doc-service", ("sha2",), "crates/ibis-doc-service/src/service.rs",
     "MCP / document service: SHA-256 to tell whether a file changed on disk", hashes("SHA-256"), None),
    ("ibis-formats", ("sha2",), "crates/ibis-formats/src/form_template.rs",
     "SHA-256 of form templates and of the files a BOM review lists (integrity, not secrecy)", hashes("SHA-256"), None),
    ("jetdb", ("aes", "cbc", "sha1", "sha2"), "crate:jetdb src/crypto.rs",
     "Access (.accdb) decryption (MS-OFFCRYPTO Agile, Standard and non-standard AES, RC4 CryptoAPI)",
     {**aes("cbc", ["decrypt"], 128, 192, 256), **aes("ecb", ["decrypt"], 128, 192, 256), "RC4": algorithm("stream-cipher", ["decrypt"]),
      **hashes("SHA-1", "SHA-256", "SHA-384", "SHA-512")}, None),
    ("oo7", ("aes", "cbc", "hmac", "md-5", "pbkdf2", "sha2"), "crate:oo7 (native_crypto)",
     "Linux: the desktop's keyring (Secret Service session encryption, or its file backend in a sandbox), used by gpui-pre-linux for credentials",
     {**aes("cbc", ["encrypt", "decrypt"], 128), "HKDF-SHA-256": algorithm("kdf", ["keyderive"]), "PBKDF2-SHA-256": algorithm("kdf", ["keyderive"]),
      "HMAC-SHA-256": algorithm("mac", ["tag", "verify"]), "DH-IETF-1024": algorithm("key-agree", ["keygen"]), **hashes("MD5", "SHA-256")}, None),
    ("turso_core", ("aes", "aes-gcm"), "crate:turso_core",
     "SQL query engine: AES-GCM and AEGIS are linked for database page encryption; ibisOffice does not enable turso's `encryption` feature",
     {"AES-GCM": algorithm("ae", ["encrypt", "decrypt"], "gcm"), "AEGIS": algorithm("ae", ["encrypt", "decrypt"])}, None),
    ("rustls-webpki", ("ring",), "crates/ibis-office-shell/src/signature_trust_linux.rs",
     "Linux: the trust of a digital signature's certificate (the chain to the system's roots) and the signatures of the revocation lists",
     {"RSASSA-PKCS1-v1_5": algorithm("signature", ["verify"]), "RSASSA-PSS": algorithm("signature", ["verify"]),
      "ECDSA-P-256": algorithm("signature", ["verify"], parameters="P-256"), "ECDSA-P-384": algorithm("signature", ["verify"], parameters="P-384"),
      "Ed25519": algorithm("signature", ["verify"], parameters="Ed25519"), **hashes("SHA-256", "SHA-384", "SHA-512")},
     ("linux-x64-appimage", "flatpak-x64", "flatpak-arm64")),
    ("rand", ("chacha20",), "crate:rand",
     "random numbers of rand's ChaCha-based generator (not for keys of ibisOffice)", {"ChaCha": algorithm("drbg", ["generate"])}, None),
    ("rust-embed-utils", ("sha2",), "crate:rust-embed-utils src/lib.rs",
     "SHA-256 of the files embedded in the binary (metadata)", hashes("SHA-256"), None),
]
# What the browser does for the Web version (no crypto crate shows it).
WEB_RECORDS = [
    ("www/chunked-fetch.ts", "the browser fetches the app's files over the page's connection (TLS and certificates are the browser's) and "
     "checks the parts of large files with crypto.subtle.digest('SHA-256')", {"TLS": TLS, **hashes("SHA-256")}),
]


def add_crypto(platform, components, edges, app_ref):
    def asset(name, properties, source, usage, consumer):
        ref = f"ibisoffice:crypto:{name}"
        asset = components.setdefault(ref, {
            "type": "cryptographic-asset", "bom-ref": ref, "name": name, "cryptoProperties": json.loads(json.dumps(properties)), "properties": [],
        })
        # One asset per algorithm: its functions are those of all its uses (AES-128-CBC encrypts in OOXML, only decrypts in PDF).
        mine, theirs = json.loads(json.dumps(asset["cryptoProperties"])), json.loads(json.dumps(properties))
        functions = set()
        for props in (mine, theirs):
            functions.update(props.get("algorithmProperties", {}).pop("cryptoFunctions", ()))
        if mine != theirs:
            raise ValueError(f"conflicting properties for {name}")
        if functions:
            asset["cryptoProperties"]["algorithmProperties"]["cryptoFunctions"] = sorted(functions)
        asset["properties"].extend([
            {"name": "ibisOffice:evidence:source", "value": source},
            {"name": "ibisOffice:evidence:usage", "value": usage},
        ])
        edges[consumer].add(ref)

    by_name = defaultdict(list)
    for ref, component in components.items():
        if ref.startswith("pkg:cargo/"):
            by_name[component["name"]].append(ref)
    for package, required, source, usage, assets, platforms in CRYPTO_RECORDS:
        if platforms is not None and platform not in platforms:
            continue
        for consumer in by_name.get(package, ()):
            dependencies = {components[ref]["name"] for ref in edges[consumer] if ref in components}
            if not set(required) <= dependencies:
                continue  # not with this feature on this platform
            if not source.startswith("crate:") and not Path(source).is_file():
                raise ValueError(f"the crypto record of {package} names {source}, which is gone: review it")
            for name, properties in assets.items():
                asset(name, properties, source, usage, consumer)
    if platform == "wasm":
        for source, usage, assets in WEB_RECORDS:
            for name, properties in assets.items():
                asset(name, properties, source, usage, app_ref)
    unreviewed = sorted(component["name"] for ref, component in components.items()
                        if ref.startswith("pkg:cargo/") and component["name"] not in CRYPTO_CRATES
                        and any(components.get(d, {}).get("name") in CRYPTO_CRATES for d in edges[ref] if d.startswith("pkg:cargo/"))
                        and not any(d.startswith("ibisoffice:crypto:") for d in edges[ref]))
    if unreviewed:
        raise ValueError(f"uses of cryptography not reviewed (add them to CRYPTO_RECORDS): {', '.join(unreviewed)}")


def check_bom(data, image_hash):
    """The references of the dependencies exist and the application's hash is the file's."""
    refs = {c["bom-ref"] for c in data["components"]} | {data["metadata"]["component"]["bom-ref"]}
    for dependency in data["dependencies"]:
        for ref in [dependency["ref"], *dependency["dependsOn"]]:
            if ref not in refs:
                raise ValueError(f"dangling reference: {ref}")
    if len(refs) != len(data["components"]) + 1:
        raise ValueError("duplicate bom-ref")
    if not re.fullmatch(r"urn:uuid:[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}", data.get("serialNumber", "")):
        raise ValueError("no serialNumber (actions/attest-sbom refuses a CycloneDX BOM without one)")
    if data["metadata"]["component"]["hashes"][0]["content"] != image_hash:
        raise ValueError("the hash of the application is not the file's")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("platform", choices=PLATFORMS)
    parser.add_argument("image", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--appdir", type=Path, help="Linux package payload directory")
    parser.add_argument("--check", action="store_true", help="check the references and the file's hash in each BOM written")
    args = parser.parse_args()
    _, target, packages, no_default_features, build = PLATFORMS[args.platform]
    app_ref = f"ibisoffice:{args.platform}"
    selections = [(package,) for package in packages] if args.platform == "wasm" else [packages]
    metadata, checksums = cargo_metadata(target), lock_checksums()
    components, edges = {}, defaultdict(set)
    for selection in selections:
        found, links = cargo_graph(target, selection, no_default_features, app_ref, metadata, checksums)
        components.update(found)
        for source, targets in links.items():
            edges[source].update(targets)
    add_bundled(build, components, edges, app_ref)
    if args.platform == "linux-x64-appimage":
        if args.appdir is None:
            parser.error("--appdir is required for the Linux AppImage")
        if not (args.appdir / "usr/bin/ibisOffice").is_file():
            parser.error("expected the extracted AppImage binary")
        add_elf_links(args.image, app_ref, components, edges)
        add_payload(args.appdir, components, edges, "appimage")
        payload_scope = ("Extracted AppImage files and symlinks, plus direct ELF DT_NEEDED from "
                         "the runtime and payload; host resolution and dlopen are outside scope.")
    elif args.platform.startswith("flatpak-"):
        if args.appdir is None or not (args.appdir / "bin/ibisOffice").is_file():
            parser.error("--appdir must point to the Flatpak build export's files directory")
        add_payload(args.appdir, components, edges, "flatpak")
        payload_scope = "Flatpak application files and ELF DT_NEEDED; Freedesktop runtime inventory is outside scope."
    elif args.platform.startswith("android-"):
        add_zip_payload(args.image, components)
        payload_scope = ("Android App Bundle (AAB) ZIP payload entries; Android OS/ART runtime and "
                         "Google Play App Signing delivery wrapper are outside scope.")
    else:
        add_zip_payload(args.image, components)
        payload_scope = "ZIP payload entries and symlinks; native system linkage (Windows DLLs, macOS frameworks) is outside scope."
        if args.platform == "wasm":
            add_npm(components)
            payload_scope = ("Generated www/pkg WASM and glue files; the browser, deployed Worker and site assets are outside scope. "
                             "No npm package is in the file: those of package-lock.json (scope excluded) build or test www/.")
    scope = ("Target Cargo normal dependencies, excluding build/dev dependencies and proc macros; the bundled data, fonts and icons of "
             "the licence disclosure. " + payload_scope)
    image_hash = sha256(args.image)
    sbom = inventory(args.platform, image_hash, components, edges, scope, app_ref)
    add_crypto(args.platform, components, edges, app_ref)
    cbom = inventory(args.platform, image_hash, components, edges, scope +
                     " Cryptography: the uses reviewed in the source of every crate that uses a cryptographic crate directly, the "
                     "updater's and downloads' HTTPS and SHA-256 (the OS's tools), and the browser's for the Web file.", app_ref)
    args.output.mkdir(parents=True, exist_ok=True)
    for kind, data in (("sbom", sbom), ("cbom", cbom)):
        # actions/attest-sbom takes a CycloneDX BOM only with a serialNumber ("Unsupported SBOM format", 0.8.11). The same
        # file, platform and kind give the same number (UUID v5), so a BOM written again for the same file is the same BOM.
        serial = "urn:uuid:" + str(uuid.uuid5(uuid.NAMESPACE_URL, f"https://github.com/ibisjp/ibis-office/{args.platform}/{kind}/{image_hash}"))
        data = {"bomFormat": data["bomFormat"], "specVersion": data["specVersion"], "serialNumber": serial,
                **{k: v for k, v in data.items() if k not in ("bomFormat", "specVersion")}}
        path = args.output / f"{args.platform}.{kind}.cdx.json"
        with path.open("w", encoding="utf-8", newline="\n") as out:
            out.write(json.dumps(data, ensure_ascii=False, indent=2) + "\n")
        if args.check:
            check_bom(data, image_hash)


if __name__ == "__main__":
    main()
