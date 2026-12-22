use std::fmt;

use serde::{Deserialize, Serialize};
use thrum_asset::{ContentHash, Head};
use thrum_core::sim::RuleSetIdentity;

use crate::ReviewError;

/// Stable, opaque identifier for one project's take store, safe to share in markers and manifests.
///
/// Contains only lowercase hexadecimal digits and carries no path, host name, user name or
/// credential.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ProjectId(String);

impl ProjectId {
    /// Mint a fresh 128-bit random project identifier encoded as 32 lowercase hex digits.
    ///
    /// # Errors
    /// Returns [`ReviewError::Entropy`] if platform randomness fails.
    pub fn generate() -> Result<Self, ReviewError> {
        let mut bytes = [0u8; 16];
        getrandom::fill(&mut bytes).map_err(|err| ReviewError::Entropy(err.to_string()))?;
        Ok(Self(hex_encode(&bytes)))
    }

    /// Validate and wrap an existing opaque project identifier.
    ///
    /// Identifiers must be 8 to 64 ASCII alphanumeric, `-` or `_` characters with no whitespace or
    /// path separators.
    ///
    /// # Errors
    /// Returns [`ReviewError::InvalidData`] if the identifier is malformed.
    pub fn parse(text: &str) -> Result<Self, ReviewError> {
        if !(8..=64).contains(&text.len())
            || !text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Err(ReviewError::invalid(
                "project_id",
                "project identifier must be 8..=64 ASCII alphanumeric, '-' or '_' characters",
            ));
        }
        Ok(Self(text.to_owned()))
    }

    /// Borrow the identifier as a string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ProjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Content-addressed identity of a [`crate::Take`]: the BLAKE3-256 hash of its canonical manifest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TakeId(ContentHash);

impl TakeId {
    /// Wrap a BLAKE3-256 hash of canonical manifest bytes.
    #[must_use]
    pub const fn from_hash(hash: ContentHash) -> Self {
        Self(hash)
    }

    /// Compute the take identity from canonical manifest bytes.
    #[must_use]
    pub fn of_manifest(bytes: &[u8]) -> Self {
        Self(ContentHash::of(bytes))
    }

    /// Parse a 64-character lowercase hexadecimal take identity.
    #[must_use]
    pub fn from_hex(text: &str) -> Option<Self> {
        ContentHash::from_hex(text).map(Self)
    }

    /// Format as 64 lowercase hexadecimal characters.
    #[must_use]
    pub fn to_hex(self) -> String {
        self.0.to_hex()
    }

    /// Return the underlying content hash.
    #[must_use]
    pub const fn as_hash(self) -> ContentHash {
        self.0
    }
}

impl fmt::Display for TakeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

impl Serialize for TakeId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for TakeId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::from_hex(&text).ok_or_else(|| serde::de::Error::custom("invalid take id hex"))
    }
}

/// Build identity recorded with a take (from `thrum-build-id` and the tool version).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildIdentity {
    /// Engine / simulation build fingerprint (for example from `thrum-build-id`).
    pub build_id: String,
    /// Tool version that recorded the take.
    pub tool_version: String,
}

/// Drawn cooked-content publication identity from `CONTENT-LOOP` (`thrum-asset`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContentIdentity {
    /// Optional store epoch (present when constructed from [`Head`]).
    pub epoch: Option<u32>,
    /// Publication generation drawn by the frame.
    pub generation: u64,
    /// Manifest hash of the drawn publication (`CONTENT-LOOP` WP6).
    pub manifest: ContentHash,
}

impl ContentIdentity {
    /// Construct from a `CONTENT-LOOP` [`Head`] record.
    #[must_use]
    pub const fn from_head(head: Head) -> Self {
        Self {
            epoch: Some(head.epoch),
            generation: head.generation,
            manifest: head.manifest,
        }
    }

    /// Construct from the drawn publication observation (`generation` and `manifest` hash).
    #[must_use]
    pub const fn from_drawn(generation: u64, manifest: ContentHash) -> Self {
        Self {
            epoch: None,
            generation,
            manifest,
        }
    }
}

impl From<Head> for ContentIdentity {
    fn from(head: Head) -> Self {
        Self::from_head(head)
    }
}

#[derive(Serialize, Deserialize)]
struct ContentIdentityWire {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    epoch: Option<u32>,
    generation: u64,
    manifest: String,
}

impl Serialize for ContentIdentity {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        ContentIdentityWire {
            epoch: self.epoch,
            generation: self.generation,
            manifest: self.manifest.to_hex(),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for ContentIdentity {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = ContentIdentityWire::deserialize(deserializer)?;
        let manifest = ContentHash::from_hex(&wire.manifest)
            .ok_or_else(|| serde::de::Error::custom("invalid content manifest hash"))?;
        Ok(Self {
            epoch: wire.epoch,
            generation: wire.generation,
            manifest,
        })
    }
}

/// Format a [`RuleSetIdentity`] as 64 lowercase hexadecimal characters.
#[must_use]
pub fn rule_set_to_hex(identity: RuleSetIdentity) -> String {
    hex_encode(&identity.0)
}

/// Parse a 64-character lowercase hexadecimal string into a [`RuleSetIdentity`].
///
/// # Errors
/// Returns [`ReviewError::InvalidData`] if `text` is not 64 lowercase hexadecimal digits.
pub fn rule_set_from_hex(text: &str) -> Result<RuleSetIdentity, ReviewError> {
    let bytes = text.as_bytes();
    if bytes.len() != 64 {
        return Err(ReviewError::invalid(
            "rule_set_identity",
            "expected 64 lowercase hexadecimal digits",
        ));
    }
    let mut out = [0u8; 32];
    for (index, pair) in bytes.as_chunks::<2>().0.iter().enumerate() {
        let hi = nibble(pair[0]).ok_or_else(|| {
            ReviewError::invalid(
                "rule_set_identity",
                "non-hex character in rule-set identity",
            )
        })?;
        let lo = nibble(pair[1]).ok_or_else(|| {
            ReviewError::invalid(
                "rule_set_identity",
                "non-hex character in rule-set identity",
            )
        })?;
        out[index] = (hi << 4) | lo;
    }
    Ok(RuleSetIdentity(out))
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(char::from(HEX[usize::from(byte >> 4)]));
        out.push(char::from(HEX[usize::from(byte & 15)]));
    }
    out
}

const fn nibble(digit: u8) -> Option<u8> {
    match digit {
        b'0'..=b'9' => Some(digit - b'0'),
        b'a'..=b'f' => Some(digit - b'a' + 10),
        _ => None,
    }
}
