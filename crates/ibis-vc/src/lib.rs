// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/226)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Verifiable Credentials for the spreadsheet screen (K0072): SD-JWT and SD-JWT VC (RFC 9901), ISO mdoc/CBOR, OpenID4VP 1.0 requests, and the binding of
//! sheet cells to claims (`claim.*`, `sd.*`, `disclose.*` names). Hashing and signature checks are `ring`'s, signing `p256`'s (D2-B); the private keys
//! are sealed by the shell (D3-A), never kept in this crate's files.

pub mod direct_post;
pub mod sd_jwt;
pub mod sd_jwt_binding;
pub mod sd_jwt_import;
pub mod sd_jwt_mdoc;
mod sd_jwt_read;
pub mod sd_jwt_schema;
pub mod verify;

pub use direct_post::{DirectPostUriError, ValidatedDirectPostUri, validate_direct_post_uri};
pub use sd_jwt::{
    DcqlCredentialQuery, DcqlCredentialSet, Es256KeyPair, ExistingSdJwtPresentation,
    KeyBindingJwtOutput, MYNUMBER_OFFICIAL_MDOC_DOCTYPE, Oid4vpRequest, PLACEHOLDER_VERIFIER_CLIENT_ID, PresentRefusal,
    PreparedExternalSdJwtPresentation, PreparedSdJwt, SdJwtDisclosure, SdJwtOptions, SdJwtOutput,
    SplitWalletPartition, assemble_kb_jwt_from_raw_sig, base64url_decode, base64url_encode,
    build_kb_jwt_signing_input, hmac_sha256, issue_kb_jwt, issue_sd_jwt, issue_sheet_sd_jwt,
    list_sd_jwt_disclosure_paths, percent_encode_form_component,
    prepare_existing_sd_jwt_for_external_signer, prepare_sd_jwt, present_existing_sd_jwt, sha256, verify_es256,
};
pub use sd_jwt_binding::{
    BindingSource, BoundClaim, ClaimValue, DiscloseBinding, SdJwtTemplateKind, SheetClaimBindings,
    TEMPLATE_ISSUER, TemplateWords, bind_range_as_sd_claim_commands, build_sd_jwt_template_commands,
    extract_sheet_claims,
};
pub use sd_jwt_import::{
    CborValue, ParsedClaim, ParsedCredential, ParsedCredentialFormat, cose_sign1_to_be_signed, decode_cbor, encode_cbor,
    parse_mdoc_bytes, parse_mdoc_text, parse_sd_jwt, unwrap_cose_sign1_array, verify_cose_sign1,
};
pub use sd_jwt_mdoc::{
    MdocOptions, MdocOutput, P256PublicKey, ParsedIssuerSignedMdoc, PreparedMdoc, issue_mdoc, issue_sheet_mdoc,
    parse_issuer_signed_mdoc, prepare_mdoc,
};
pub use verify::{Expectation, SdJwtVerification, VerifyFailure, verify_mdoc_text, verify_sd_jwt};
pub use sd_jwt_schema::{
    SdJwtSchema, SdJwtSchemaClaim, SdJwtSchemaTableColumn, SdJwtSchemaValueType,
};

/// The keys of the crate's own tests, from fixed scalars (K0072 D6-B: no sample private key outside the tests).
#[cfg(test)]
pub(crate) mod test_keys {
    use crate::{Es256KeyPair, sha256};
    pub fn issuer() -> Es256KeyPair {
        Es256KeyPair::from_secret_bytes(sha256(b"ibis-vc tests: issuer")).unwrap()
    }
    pub fn holder() -> Es256KeyPair {
        Es256KeyPair::from_secret_bytes(sha256(b"ibis-vc tests: holder")).unwrap()
    }
}
