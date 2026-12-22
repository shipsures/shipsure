//! Prefixed, sortable identifiers (`AGENTS.md` §11): a type prefix, an
//! underscore and 26 characters of lowercase Crockford base32 encoding a
//! UUIDv7, so ids sort by creation time as text. This module only encodes
//! and checks ids; generating the UUID (clock and randomness) happens
//! outside the domain crate.

use std::{fmt, marker::PhantomData, str::FromStr};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

const ALPHABET: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";
const BODY_LEN: usize = 26;

/// A kind of id and its prefix.
pub trait IdKind: Copy + Eq + std::hash::Hash + fmt::Debug {
    /// The prefix, without the underscore.
    const PREFIX: &'static str;
}

macro_rules! kinds {
    ($($(#[$doc:meta])* $name:ident => $prefix:literal),+ $(,)?) => {
        $(
            $(#[$doc])*
            #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
            pub struct $name;
            impl IdKind for $name {
                const PREFIX: &'static str = $prefix;
            }
        )+
    };
}

kinds! {
    /// A workspace (customer).
    Workspace => "ws",
    /// A person.
    User => "usr",
    /// A project (app).
    Project => "prj",
    /// A builder session.
    BuilderSession => "ses",
    /// A chat message in a builder session.
    Message => "msg",
    /// An invitation to a workspace.
    Invitation => "inv",
    /// A metered usage event.
    Usage => "use",
    /// An audit event.
    AuditEvent => "evt",
    /// A checkpoint in a builder session (decision 0043).
    Checkpoint => "chk",
}

/// An id of kind `K`.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Id<K: IdKind> {
    text: String,
    kind: PhantomData<K>,
}

/// Why a string is not a valid id.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("not a valid {expected} id")]
pub struct InvalidId {
    expected: &'static str,
}

impl<K: IdKind> Id<K> {
    /// The id for a UUID's 128 bits (in practice a UUIDv7, so ids sort by
    /// creation time).
    #[must_use]
    pub fn from_u128(value: u128) -> Self {
        let mut body = [0u8; BODY_LEN];
        // 26 characters × 5 bits = 130 bits; the top two bits are zero.
        for (i, slot) in body.iter_mut().enumerate() {
            let shift = 5 * (BODY_LEN - 1 - i);
            let index = usize::try_from((value >> shift) & 0x1f).unwrap_or(0);
            *slot = ALPHABET[index];
        }
        let body = String::from_utf8_lossy(&body);
        Self {
            text: format!("{}_{body}", K::PREFIX),
            kind: PhantomData,
        }
    }

    /// The id as text, for example `ws_01h...`.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// Parse and check an id of this kind.
    ///
    /// # Errors
    /// [`InvalidId`] if the prefix, length or alphabet is wrong, or the
    /// value does not fit 128 bits.
    pub fn parse(text: &str) -> Result<Self, InvalidId> {
        let invalid = InvalidId {
            expected: K::PREFIX,
        };
        let body = text
            .strip_prefix(K::PREFIX)
            .and_then(|rest| rest.strip_prefix('_'))
            .ok_or(invalid.clone())?;
        if body.len() != BODY_LEN || !body.bytes().all(|b| ALPHABET.contains(&b)) {
            return Err(invalid);
        }
        // The first character carries only 3 significant bits.
        if !matches!(body.as_bytes().first(), Some(b'0'..=b'7')) {
            return Err(invalid);
        }
        Ok(Self {
            text: text.to_owned(),
            kind: PhantomData,
        })
    }
}

impl<K: IdKind> fmt::Debug for Id<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl<K: IdKind> fmt::Display for Id<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl<K: IdKind> FromStr for Id<K> {
    type Err = InvalidId;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl<K: IdKind> Serialize for Id<K> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.text)
    }
}

impl<'de, K: IdKind> Deserialize<'de> for Id<K> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text).map_err(serde::de::Error::custom)
    }
}

/// A workspace id.
pub type WorkspaceId = Id<Workspace>;
/// A user id.
pub type UserId = Id<User>;
/// A project id.
pub type ProjectId = Id<Project>;
/// A builder session id.
pub type BuilderSessionId = Id<BuilderSession>;
/// A message id.
pub type MessageId = Id<Message>;
/// An invitation id.
pub type InvitationId = Id<Invitation>;
/// A usage event id.
pub type UsageId = Id<Usage>;
/// An audit event id.
pub type AuditEventId = Id<AuditEvent>;
/// A checkpoint id (`chk_…`).
pub type CheckpointId = Id<Checkpoint>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_with_prefix_and_fixed_length() {
        let id = WorkspaceId::from_u128(0);
        assert_eq!(id.as_str(), "ws_00000000000000000000000000");
        let max = UserId::from_u128(u128::MAX);
        assert_eq!(max.as_str().len(), "usr_".len() + 26);
        assert!(max.as_str().starts_with("usr_7"));
    }

    #[test]
    fn round_trips_through_parse_and_serde() {
        for value in [
            0,
            1,
            31,
            32,
            0x0190_0000_0000_7000_8000_0000_0000_0001,
            u128::MAX,
        ] {
            let id = ProjectId::from_u128(value);
            assert_eq!(ProjectId::parse(id.as_str()), Ok(id.clone()));
            let json = serde_json::to_string(&id).expect("serialise");
            assert_eq!(serde_json::from_str::<ProjectId>(&json).expect("parse"), id);
        }
    }

    #[test]
    fn text_order_follows_numeric_order() {
        let ids: Vec<_> = [5u128, 1 << 40, 1 << 90, u128::MAX]
            .into_iter()
            .map(AuditEventId::from_u128)
            .collect();
        assert!(ids.windows(2).all(|w| w[0].as_str() < w[1].as_str()));
    }

    #[test]
    fn rejects_wrong_prefix_length_alphabet_and_overflow() {
        let good = WorkspaceId::from_u128(42);
        let body = &good.as_str()[3..];
        for bad in [
            format!("usr_{body}"),
            format!("ws{body}"),
            format!("ws_{}", &body[1..]),
            format!("ws_{body}0"),
            format!("ws_{}", body.replace('0', "u")),
            format!("ws_{}", body.to_uppercase().replacen('0', "8", 1)),
            "ws_80000000000000000000000000".to_owned(),
            String::new(),
        ] {
            assert!(WorkspaceId::parse(&bad).is_err(), "accepted {bad}");
        }
        assert!(serde_json::from_str::<WorkspaceId>("\"usr_00000000000000000000000000\"").is_err());
    }

    #[test]
    fn error_names_the_kind_but_not_the_input() {
        let err = UserId::parse("secret-looking-input").expect_err("invalid");
        assert_eq!(err.to_string(), "not a valid usr id");
    }
}
