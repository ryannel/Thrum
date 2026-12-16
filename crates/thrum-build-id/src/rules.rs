//! Host-only source identities used by both the game compiler and the CLI.
//! The recording and multiplayer identity predates the incremental check.
//! Never silently substitute normalized tokens for those Format 1 bytes.
use super::{Digest, Sha256, field};
use std::collections::BTreeMap;

/// The profile enforced on an isolated rules module.
pub const LINTS: [&str; 4] = [
    "float_arithmetic",
    "disallowed_methods",
    "disallowed_types",
    "disallowed_macros",
];

/// Byte identity for D1 and canonical token identity for the check receipt.
pub struct Fingerprint {
    /// Includes every byte of the original source.
    pub source: String,
    /// Comments and layout outside literals and documentation can change without running Clippy.
    pub tokens: String,
}

/// Digest sorted, relative rule paths with the portable lint profile.
/// Callers in a proc macro use the fallback lexer, as in the CLI.
pub fn fingerprint(profile: &[u8], files: &BTreeMap<String, impl AsRef<[u8]>>) -> Fingerprint {
    let mut source = Sha256::new();
    source.update(b"thrum-rule-sources-v1\0");
    source.update(LINTS.join(","));
    source.update(b",unsafe_code\0");
    field(&mut source, profile);
    let mut tokens = source.clone();
    // Different domains prevent a pre-tokenization pass from counting as
    // an isolated check of a canonicalized module.
    field(&mut tokens, b"rust-tokens");
    for (name, bytes) in files {
        let bytes = bytes.as_ref();
        field(&mut source, name.as_bytes());
        field(&mut source, bytes);
        field(&mut tokens, name.as_bytes());
        hash_tokens(&mut tokens, bytes);
    }
    Fingerprint {
        source: format!("{:x}", source.finalize()),
        tokens: format!("{:x}", tokens.finalize()),
    }
}

/// A lifted file affects what the checker compiles, but is outside the module.
pub fn lifted(bytes: &[u8]) -> String {
    let mut hash = Sha256::new();
    hash_tokens(&mut hash, bytes);
    format!("{:x}", hash.finalize())
}

fn hash_tokens(hash: &mut Sha256, bytes: &[u8]) {
    if let Some(stream) = std::str::from_utf8(bytes)
        .ok()
        .and_then(|text| text.parse::<proc_macro2::TokenStream>().ok())
    {
        hash.update([1]);
        field(hash, stream.to_string().as_bytes());
    } else {
        // Unparseable input cannot reuse a pass for a valid module. Leave
        // diagnostics and locations to the syntax checker.
        hash.update([0]);
        field(hash, bytes);
    }
}
