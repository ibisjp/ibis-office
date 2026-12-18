#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (c) ibis inc.
# Additional terms under AGPL-3.0 section 7(b): see NOTICE.
#
# Verify and summarize SLSA build provenance and CycloneDX SBOM attestations for ibisOffice releases (GitHub issue #285).
#
# Cryptographic signature verification is ALWAYS delegated to `gh attestation verify` (verify subcommand).
# Offline `inspect` decodes in-toto DSSE envelopes / GitHub attestation JSON to cross-check subject digests,
# repository URI, source commit, signer workflow, and SBOM consistency, and explicitly marks the signature
# status as unverified so offline inspection is never mistaken for cryptographic verification.
#
#   scripts/check-provenance.py verify <file> --repo ibisjp/ibis-office [--workflow ...] [--predicate-type ...]
#                                      [--commit SHA] [--sbom FILE] [--format md|json]
#   scripts/check-provenance.py inspect <bundle.json|.intoto.jsonl> [--file FILE] [--repo OWNER/REPO]
#                                       [--workflow PATH] [--commit SHA] [--sbom FILE] [--format md|json]
#   scripts/check-provenance.py --self-test
"""Verify and summarize SLSA build provenance and CycloneDX SBOM attestations."""

import argparse
import base64
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile

OIDC_ISSUER = "https://token.actions.githubusercontent.com"
SLSA_PREDICATE_PREFIX = "https://slsa.dev/provenance/"
CYCLONEDX_PREDICATE = "https://cyclonedx.org/bom"


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def load_records(text: str) -> list[dict]:
    """Parse either a single JSON object/array (gh attestation verify --format json) or JSONL (.intoto.jsonl)."""
    stripped = text.strip()
    if not stripped:
        raise ValueError("empty attestation bundle")
    try:
        parsed = json.loads(stripped)
        if isinstance(parsed, list):
            return [item for item in parsed if isinstance(item, dict)]
        if isinstance(parsed, dict):
            return [parsed]
        raise ValueError("attestation bundle must be a JSON object or array")
    except json.JSONDecodeError:
        records = []
        for idx, line in enumerate(stripped.splitlines(), 1):
            line = line.strip()
            if not line:
                continue
            item = json.loads(line)
            if not isinstance(item, dict):
                raise ValueError(f"line {idx}: expected JSON object")
            records.append(item)
        if not records:
            raise ValueError("no JSON records in bundle")
        return records


def decode_dsse_statement(envelope: dict) -> tuple[dict, bool]:
    """Decode a DSSE envelope's base64 payload into an in-toto statement and report whether signatures are present."""
    payload_b64 = envelope.get("payload")
    if not isinstance(payload_b64, str) or not payload_b64:
        raise ValueError("DSSE envelope has no base64 payload")
    try:
        raw = base64.b64decode(payload_b64, validate=True)
    except Exception as exc:
        raise ValueError(f"invalid base64 in DSSE payload: {exc}") from exc
    statement = json.loads(raw.decode("utf-8"))
    if not isinstance(statement, dict):
        raise ValueError("decoded DSSE payload is not a JSON object")
    sigs = envelope.get("signatures")
    has_sig = isinstance(sigs, list) and any(isinstance(s, dict) and bool(s.get("sig")) for s in sigs)
    return statement, has_sig


def extract_statement(record: dict) -> tuple[dict, dict, bool]:
    """Return (in-toto statement, verification_cert_summary, has_dsse_signature) from a gh/Sigstore/DSSE record."""
    cert_info = {}
    if isinstance(record.get("verificationResult"), dict):
        vr = record["verificationResult"]
        sig = vr.get("signature") or {}
        cert = sig.get("certificate") or {}
        if isinstance(cert, dict):
            cert_info = cert
        statement = vr.get("statement")
        if isinstance(statement, dict):
            bundle = record.get("bundle") or {}
            dsse = bundle.get("dsseEnvelope") or {}
            sigs = dsse.get("signatures") if isinstance(dsse, dict) else None
            has_sig = isinstance(sigs, list) and any(isinstance(s, dict) and bool(s.get("sig")) for s in sigs)
            return statement, cert_info, has_sig or bool(cert_info)
    if isinstance(record.get("bundle"), dict) and isinstance(record["bundle"].get("dsseEnvelope"), dict):
        statement, has_sig = decode_dsse_statement(record["bundle"]["dsseEnvelope"])
        return statement, cert_info, has_sig
    if isinstance(record.get("dsseEnvelope"), dict):
        statement, has_sig = decode_dsse_statement(record["dsseEnvelope"])
        return statement, cert_info, has_sig
    if "payload" in record and "payloadType" in record:
        statement, has_sig = decode_dsse_statement(record)
        return statement, cert_info, has_sig
    if "subject" in record and "predicateType" in record:
        return record, cert_info, False
    raise ValueError("unrecognized attestation record shape (expected gh verify JSON, Sigstore bundle, or DSSE envelope)")


def normalize_repo_uri(repo: str) -> str:
    repo = repo.strip().rstrip("/")
    if repo.startswith("https://") or repo.startswith("http://"):
        return repo
    return f"https://github.com/{repo}"


def summarize_statement(record: dict, cryptographically_verified: bool) -> dict:
    """Extract normalized provenance/SBOM fields from one attestation record."""
    statement, cert, has_sig = extract_statement(record)
    stmt_type = statement.get("_type", "")
    if stmt_type and not stmt_type.startswith("https://in-toto.io/Statement/"):
        raise ValueError(f"unexpected in-toto statement _type: {stmt_type}")
    predicate_type = statement.get("predicateType", "")
    predicate = statement.get("predicate") or {}
    if not isinstance(predicate, dict):
        raise ValueError("statement predicate must be a JSON object")

    subjects = []
    for subj in statement.get("subject") or ():
        if not isinstance(subj, dict):
            continue
        digest = subj.get("digest") or {}
        subjects.append({
            "name": subj.get("name", ""),
            "sha256": str(digest.get("sha256", "")).lower(),
        })
    if not subjects:
        raise ValueError("in-toto statement has no subject entries")

    builder_id = ""
    source_uri = cert.get("sourceRepositoryURI", "")
    source_commit = cert.get("sourceRepositoryDigest", "")
    signer_workflow = cert.get("buildSignerURI", "") or cert.get("sourceRepositoryRef", "")
    workflow_path = ""

    if predicate_type.startswith(SLSA_PREDICATE_PREFIX):
        build_def = predicate.get("buildDefinition") or {}
        ext_params = build_def.get("externalParameters") or {}
        wf = ext_params.get("workflow") or {}
        if isinstance(wf, dict):
            source_uri = source_uri or str(wf.get("repository", ""))
            workflow_path = str(wf.get("path", ""))
            if not signer_workflow and source_uri and workflow_path:
                signer_workflow = f"{source_uri.removeprefix('https://github.com/')}/{workflow_path}"
        for dep in build_def.get("resolvedDependencies") or ():
            if isinstance(dep, dict):
                uri = str(dep.get("uri", ""))
                dig = dep.get("digest") or {}
                if not source_uri and uri.startswith("git+https://"):
                    source_uri = uri.removeprefix("git+").split("@", 1)[0]
                if not source_commit and isinstance(dig, dict) and dig.get("gitCommit"):
                    source_commit = str(dig["gitCommit"])
        run_details = predicate.get("runDetails") or {}
        builder = run_details.get("builder") or {}
        builder_id = str(builder.get("id", ""))
        # SLSA v0.2 fallback
        if not builder_id and isinstance(predicate.get("builder"), dict):
            builder_id = str(predicate["builder"].get("id", ""))
    elif predicate_type == CYCLONEDX_PREDICATE:
        meta = predicate.get("metadata") or {}
        if not source_commit:
            source_commit = next(
                (str(p.get("value", "")) for p in meta.get("properties") or () if p.get("name") == "ibisOffice:sourceCommit"),
                "",
            )
        if not source_uri:
            ext_refs = (meta.get("component") or {}).get("externalReferences") or ()
            source_uri = next((str(r.get("url", "")) for r in ext_refs if isinstance(r, dict) and r.get("type") == "vcs"), "")

    return {
        "predicateType": predicate_type,
        "subjects": subjects,
        "builderId": builder_id,
        "sourceRepositoryURI": source_uri,
        "sourceRepositoryDigest": source_commit,
        "signerWorkflow": signer_workflow,
        "workflowPath": workflow_path,
        "hasDsseSignature": has_sig,
        "signatureVerified": cryptographically_verified,
        "predicate": predicate if predicate_type == CYCLONEDX_PREDICATE else None,
    }


def check_summary(
    summary: dict,
    *,
    file_path: Path | None = None,
    expected_repo: str | None = None,
    expected_commit: str | None = None,
    expected_workflow: str | None = None,
    sbom_path: Path | None = None,
) -> list[str]:
    """Validate one normalized attestation summary against expected file, repo, commit, workflow, and SBOM."""
    errors = []
    if not summary["hasDsseSignature"] and not summary["signatureVerified"]:
        errors.append("no DSSE signature present in bundle")

    subject_hashes = {s["sha256"] for s in summary["subjects"] if s["sha256"]}
    if not subject_hashes:
        errors.append("subject has no sha256 digest")

    if file_path is not None:
        actual_hash = sha256_file(file_path).lower()
        if actual_hash not in subject_hashes:
            errors.append(f"file SHA-256 mismatch: {file_path.name} is {actual_hash}, subjects have {sorted(subject_hashes)}")

    if expected_repo:
        want_uri = normalize_repo_uri(expected_repo)
        got_uri = summary["sourceRepositoryURI"]
        if got_uri != want_uri:
            errors.append(f"sourceRepositoryURI mismatch: got {got_uri!r}, expected {want_uri!r}")

    if expected_commit:
        got_commit = summary["sourceRepositoryDigest"]
        if got_commit.lower() != expected_commit.lower():
            errors.append(f"sourceRepositoryDigest mismatch: got {got_commit!r}, expected {expected_commit!r}")

    if expected_workflow:
        want_wf = expected_workflow.strip()
        got_wf = summary["signerWorkflow"]
        got_path = summary["workflowPath"]
        if want_wf not in got_wf and want_wf != got_path and not got_wf.endswith(want_wf):
            errors.append(f"signer workflow mismatch: got {got_wf!r} (path={got_path!r}), expected {want_wf!r}")

    if sbom_path is not None:
        sbom = json.loads(sbom_path.read_text(encoding="utf-8"))
        comp_hashes = sbom.get("metadata", {}).get("component", {}).get("hashes") or []
        sbom_sha = next((str(h.get("content", "")).lower() for h in comp_hashes if h.get("alg") == "SHA-256"), "")
        if not sbom_sha or sbom_sha not in subject_hashes:
            errors.append(f"SBOM SHA-256 mismatch: SBOM has {sbom_sha!r}, provenance subjects have {sorted(subject_hashes)}")
        sbom_commit = next(
            (str(p.get("value", "")) for p in sbom.get("metadata", {}).get("properties") or () if p.get("name") == "ibisOffice:sourceCommit"),
            "",
        )
        if summary["sourceRepositoryDigest"] and sbom_commit and sbom_commit.lower() != summary["sourceRepositoryDigest"].lower():
            errors.append(f"SBOM sourceCommit mismatch: SBOM has {sbom_commit!r}, provenance has {summary['sourceRepositoryDigest']!r}")
        if summary["predicateType"] == CYCLONEDX_PREDICATE and summary["predicate"] is not None:
            if summary["predicate"] != sbom:
                errors.append("attested CycloneDX predicate JSON does not match the attached SBOM file")

    return errors


def format_markdown(summaries: list[dict], errors_by_idx: list[list[str]], *, target_sha: str | None = None) -> str:
    lines = [
        "## Attestation Summary",
        "",
        "| # | Predicate | Subject | SHA-256 (prefix) | Source Repo | Source Commit | Builder / Workflow | Signature | Result |",
        "| --- | --- | --- | --- | --- | --- | --- | --- | --- |",
    ]
    for idx, (s, errs) in enumerate(zip(summaries, errors_by_idx), 1):
        subj = next((x for x in s["subjects"] if target_sha and x["sha256"] == target_sha), s["subjects"][0])
        extra = f" (+{len(s['subjects']) - 1})" if len(s["subjects"]) > 1 else ""
        sha_short = subj["sha256"][:12] if subj["sha256"] else "-"
        commit_short = s["sourceRepositoryDigest"][:12] if s["sourceRepositoryDigest"] else "-"
        builder = s["signerWorkflow"] or s["builderId"] or "-"
        sig_label = "verified (`gh attestation verify`)" if s["signatureVerified"] else (
            "NOT verified (offline inspection only; DSSE sig present)" if s["hasDsseSignature"]
            else "NOT verified (no DSSE signature)"
        )
        result = "PASS" if not errs else f"FAIL ({len(errs)})"
        lines.append(
            f"| {idx} | `{s['predicateType']}` | `{subj['name']}{extra}` | `{sha_short}` | "
            f"`{s['sourceRepositoryURI'] or '-'}` | `{commit_short}` | `{builder}` | {sig_label} | {result} |"
        )
    all_errors = [(i + 1, e) for i, errs in enumerate(errors_by_idx) for e in errs]
    if all_errors:
        lines.append("")
        lines.append("### Findings")
        lines.append("")
        for idx, err in all_errors:
            lines.append(f"- Record #{idx}: {err}")
    return "\n".join(lines) + "\n"


def run_verify(args) -> int:
    cmd = [
        "gh", "attestation", "verify", str(args.file),
        "--repo", args.repo,
        "--cert-oidc-issuer", OIDC_ISSUER,
        "--format", "json",
    ]
    if args.workflow:
        wf = args.workflow if "/" in args.workflow and not args.workflow.startswith(".github/") else f"{args.repo}/{args.workflow}"
        cmd.extend(["--signer-workflow", wf])
    if args.predicate_type:
        cmd.extend(["--predicate-type", args.predicate_type])

    proc = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8")
    if proc.returncode != 0:
        sys.stderr.write(proc.stderr or proc.stdout or f"gh attestation verify failed (exit {proc.returncode})\n")
        return proc.returncode or 1

    records = load_records(proc.stdout)
    summaries = [summarize_statement(r, cryptographically_verified=True) for r in records]
    errors_by_idx = [
        check_summary(
            s,
            file_path=args.file,
            expected_repo=args.repo,
            expected_commit=args.commit,
            expected_workflow=args.workflow,
            sbom_path=args.sbom,
        )
        for s in summaries
    ]
    target_sha = sha256_file(args.file).lower() if args.file else None
    emit_output(summaries, errors_by_idx, args.format, target_sha=target_sha)
    return 1 if any(errors_by_idx) else 0


def run_inspect(args) -> int:
    records = load_records(args.bundle.read_text(encoding="utf-8"))
    summaries = [summarize_statement(r, cryptographically_verified=False) for r in records]
    if args.predicate_type:
        summaries = [s for s in summaries if s["predicateType"] == args.predicate_type]
        if not summaries:
            sys.stderr.write(f"no attestation record with predicateType {args.predicate_type!r}\n")
            return 1
    target_sha = sha256_file(args.file).lower() if args.file else None
    if target_sha is None and args.sbom is not None:
        sbom = json.loads(args.sbom.read_text(encoding="utf-8"))
        comp_hashes = sbom.get("metadata", {}).get("component", {}).get("hashes") or []
        target_sha = next((str(h.get("content", "")).lower() for h in comp_hashes if h.get("alg") == "SHA-256"), None)
    errors_by_idx = [
        check_summary(
            s,
            file_path=args.file,
            expected_repo=args.repo,
            expected_commit=args.commit,
            expected_workflow=args.workflow,
            sbom_path=args.sbom,
        )
        for s in summaries
    ]
    emit_output(summaries, errors_by_idx, args.format, target_sha=target_sha)
    return 1 if any(errors_by_idx) else 0


def emit_output(summaries: list[dict], errors_by_idx: list[list[str]], fmt: str, *, target_sha: str | None = None) -> None:
    if fmt == "json":
        payload = [
            {**{k: v for k, v in s.items() if k != "predicate"}, "errors": errs}
            for s, errs in zip(summaries, errors_by_idx)
        ]
        print(json.dumps(payload, ensure_ascii=False, indent=2))
    else:
        print(format_markdown(summaries, errors_by_idx, target_sha=target_sha), end="")


def self_test() -> int:
    with tempfile.TemporaryDirectory() as tmp:
        tmp_dir = Path(tmp)
        artifact = tmp_dir / "ibisOffice-0.8.12-Linux.AppImage"
        artifact.write_bytes(b"ibisOffice provenance self-test payload")
        artifact_sha = sha256_file(artifact)
        tampered = tmp_dir / "tampered.AppImage"
        tampered.write_bytes(b"ibisOffice provenance self-test payloadX")

        commit = "32211bc57ac40d243190d7232a9a0c61823920e5"
        sbom_data = {
            "bomFormat": "CycloneDX",
            "specVersion": "1.6",
            "serialNumber": "urn:uuid:9a46eabb-b7a5-529b-836f-8c22c4d0237d",
            "version": 1,
            "metadata": {
                "component": {
                    "type": "application",
                    "bom-ref": "ibisoffice:linux-x64-appimage",
                    "name": "ibisOffice linux-x64-appimage",
                    "version": "0.8.12",
                    "hashes": [{"alg": "SHA-256", "content": artifact_sha}],
                    "externalReferences": [{"type": "vcs", "url": "https://github.com/ibisjp/ibis-office"}],
                },
                "properties": [{"name": "ibisOffice:sourceCommit", "value": commit}],
            },
            "components": [],
        }
        sbom_path = tmp_dir / "linux-x64-appimage.sbom.cdx.json"
        sbom_path.write_text(json.dumps(sbom_data), encoding="utf-8")

        bad_sbom_path = tmp_dir / "bad.sbom.cdx.json"
        bad_sbom_data = json.loads(json.dumps(sbom_data))
        bad_sbom_data["metadata"]["component"]["hashes"][0]["content"] = "0" * 64
        bad_sbom_path.write_text(json.dumps(bad_sbom_data), encoding="utf-8")

        slsa_stmt = {
            "_type": "https://in-toto.io/Statement/v1",
            "subject": [{"name": artifact.name, "digest": {"sha256": artifact_sha}}],
            "predicateType": "https://slsa.dev/provenance/v1",
            "predicate": {
                "buildDefinition": {
                    "buildType": "https://actions.github.io/buildtypes/workflow/v1",
                    "externalParameters": {
                        "workflow": {
                            "ref": "refs/heads/main",
                            "repository": "https://github.com/ibisjp/ibis-office",
                            "path": ".github/workflows/flatpak.yml",
                        }
                    },
                    "resolvedDependencies": [
                        {"uri": "git+https://github.com/ibisjp/ibis-office@refs/heads/main", "digest": {"gitCommit": commit}}
                    ],
                },
                "runDetails": {"builder": {"id": "https://github.com/actions/runner/github-hosted"}},
            },
        }
        dsse = {
            "payloadType": "application/vnd.in-toto+json",
            "payload": base64.b64encode(json.dumps(slsa_stmt).encode("utf-8")).decode("ascii"),
            "signatures": [{"sig": base64.b64encode(b"sig-placeholder").decode("ascii")}],
        }
        # 1. Valid DSSE offline inspection + matching file & SBOM -> 0 errors, marked NOT verified
        s1 = summarize_statement(dsse, cryptographically_verified=False)
        assert not s1["signatureVerified"]
        assert check_summary(
            s1, file_path=artifact, expected_repo="ibisjp/ibis-office",
            expected_commit=commit, expected_workflow=".github/workflows/flatpak.yml", sbom_path=sbom_path,
        ) == []
        md = format_markdown([s1], [[]])
        assert "NOT verified" in md and "flatpak.yml" in md and "PASS" in md

        # 2. Valid gh verify JSON (SLSA) -> 0 errors, marked verified
        gh_slsa = [{
            "verificationResult": {
                "statement": slsa_stmt,
                "signature": {"certificate": {
                    "sourceRepositoryURI": "https://github.com/ibisjp/ibis-office",
                    "sourceRepositoryDigest": commit,
                    "buildSignerURI": "https://github.com/ibisjp/ibis-office/.github/workflows/flatpak.yml@refs/heads/main",
                }},
            }
        }]
        s2 = summarize_statement(load_records(json.dumps(gh_slsa))[0], cryptographically_verified=True)
        assert s2["signatureVerified"]
        assert check_summary(
            s2, file_path=artifact, expected_repo="ibisjp/ibis-office",
            expected_commit=commit, expected_workflow="flatpak.yml", sbom_path=sbom_path,
        ) == []

        # 3. Valid gh verify JSON (CycloneDX SBOM attestation) -> exact predicate match
        gh_sbom = [{
            "verificationResult": {
                "statement": {
                    "_type": "https://in-toto.io/Statement/v1",
                    "subject": [{"name": artifact.name, "digest": {"sha256": artifact_sha}}],
                    "predicateType": CYCLONEDX_PREDICATE,
                    "predicate": sbom_data,
                },
                "signature": {"certificate": {
                    "sourceRepositoryURI": "https://github.com/ibisjp/ibis-office",
                    "sourceRepositoryDigest": commit,
                    "buildSignerURI": "https://github.com/ibisjp/ibis-office/.github/workflows/sbom.yml@refs/heads/main",
                }},
            }
        }]
        s3 = summarize_statement(load_records(json.dumps(gh_sbom))[0], cryptographically_verified=True)
        assert check_summary(s3, file_path=artifact, expected_repo="ibisjp/ibis-office", sbom_path=sbom_path) == []

        # 3b. Raw DSSE CycloneDX SBOM bundle (without gh verify certificate) + multi-subject SLSA display
        dsse_sbom = {
            "payloadType": "application/vnd.in-toto+json",
            "payload": base64.b64encode(json.dumps({
                "_type": "https://in-toto.io/Statement/v1",
                "subject": [{"name": artifact.name, "digest": {"sha256": artifact_sha}}],
                "predicateType": CYCLONEDX_PREDICATE,
                "predicate": sbom_data,
            }).encode("utf-8")).decode("ascii"),
            "signatures": [{"sig": base64.b64encode(b"sig-placeholder").decode("ascii")}],
        }
        s3b = summarize_statement(dsse_sbom, cryptographically_verified=False)
        assert check_summary(s3b, file_path=artifact, expected_repo="ibisjp/ibis-office", expected_commit=commit, sbom_path=sbom_path) == []

        multi_stmt = json.loads(json.dumps(slsa_stmt))
        multi_stmt["subject"] = [
            {"name": "other.flatpak", "digest": {"sha256": "1" * 64}},
            {"name": artifact.name, "digest": {"sha256": artifact_sha}},
        ]
        s_multi = summarize_statement(
            {"payloadType": "application/vnd.in-toto+json",
             "payload": base64.b64encode(json.dumps(multi_stmt).encode("utf-8")).decode("ascii"),
             "signatures": [{"sig": base64.b64encode(b"sig-placeholder").decode("ascii")}]},
            cryptographically_verified=False,
        )
        md_multi = format_markdown([s_multi], [[]], target_sha=artifact_sha)
        assert f"`{artifact.name} (+1)`" in md_multi

        # 4. Negative cases: tampered file, wrong repo, wrong commit, wrong workflow, SBOM mismatch, unsigned DSSE, malformed
        assert check_summary(s2, file_path=tampered)
        assert check_summary(s2, expected_repo="ibisjp/not-this-repository")
        assert check_summary(s2, expected_commit="0" * 40)
        assert check_summary(s2, expected_workflow="nix.yml")
        assert check_summary(s2, sbom_path=bad_sbom_path)
        assert check_summary(s3, sbom_path=bad_sbom_path)

        unsigned = {**dsse, "signatures": []}
        s_unsigned = summarize_statement(unsigned, cryptographically_verified=False)
        assert check_summary(s_unsigned, file_path=artifact)

        try:
            load_records("not json at all")
            raise AssertionError("malformed bundle accepted")
        except ValueError:
            pass

    print("check-provenance self-test: OK (12 cases)")
    return 0


def main() -> int:
    if "--self-test" in sys.argv[1:]:
        return self_test()
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="cmd", required=True)

    p_verify = sub.add_parser("verify", help="Verify attestation via `gh attestation verify` and cross-check metadata/SBOM")
    p_verify.add_argument("file", type=Path)
    p_verify.add_argument("--repo", required=True, help="owner/repo (e.g. ibisjp/ibis-office)")
    p_verify.add_argument("--workflow", help="Expected signer workflow path (e.g. .github/workflows/flatpak.yml)")
    p_verify.add_argument("--predicate-type", help="Expected predicate type URI (e.g. https://cyclonedx.org/bom)")
    p_verify.add_argument("--commit", help="Expected source repository commit SHA")
    p_verify.add_argument("--sbom", type=Path, help="Optional CycloneDX SBOM JSON to cross-check")
    p_verify.add_argument("--format", choices=("md", "json"), default="md")

    p_inspect = sub.add_parser("inspect", help="Offline structural inspection of a DSSE / gh attestation JSON bundle (no signature verification)")
    p_inspect.add_argument("bundle", type=Path)
    p_inspect.add_argument("--file", type=Path, help="Optional artifact file to cross-check SHA-256")
    p_inspect.add_argument("--repo", help="Expected owner/repo")
    p_inspect.add_argument("--workflow", help="Expected signer workflow path")
    p_inspect.add_argument("--predicate-type", help="Filter records to a specific predicateType URI")
    p_inspect.add_argument("--commit", help="Expected source commit SHA")
    p_inspect.add_argument("--sbom", type=Path, help="Optional CycloneDX SBOM JSON to cross-check")
    p_inspect.add_argument("--format", choices=("md", "json"), default="md")

    args = parser.parse_args()
    if args.cmd == "verify":
        return run_verify(args)
    return run_inspect(args)


if __name__ == "__main__":
    sys.exit(main())
