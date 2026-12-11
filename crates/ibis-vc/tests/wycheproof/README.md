# Wycheproof test vectors (bundled, Apache-2.0)

Test data of Project Wycheproof, used by `k0072_wycheproof_ecdsa_p256` in `../k0072.rs` to check that every ES256 signature check of the
crate (`ibis_vc::verify_es256`) accepts the valid signatures and refuses the invalid ones (K0072 test design C6, D7-B). The files are not
ibis inc.'s: they stay under their own licence ([LICENSE](LICENSE), Apache License 2.0), copyright the Wycheproof authors.

- Source: https://github.com/C2SP/wycheproof
- Commit: `c0cfeee0654850a5f407628a00381e6e685227cd` (main, 2026-12-08)
- Taken: `testvectors_v1/ecdsa_secp256r1_sha256_p1363_test.json` (ECDSA P-256 with SHA-256, IEEE P1363 `r || s` signatures, 262 tests) and `LICENSE`
- Changes: none (the files are as they are in the repository)

Only the tests read these files; nothing here is built into ibisOffice.
