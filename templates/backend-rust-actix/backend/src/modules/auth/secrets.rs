//! Passwords, random tokens and their hashes.

use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use sha2::{Digest, Sha256};

use crate::error::AppError;

/// Shortest accepted password, in characters.
pub const MIN_PASSWORD_CHARS: usize = 12;
/// Longest accepted password, in bytes (hashing cost stays bounded).
pub const MAX_PASSWORD_BYTES: usize = 1024;

/// Whether `password` meets the length rules.
#[must_use]
pub fn acceptable_password(password: &str) -> bool {
    password.chars().count() >= MIN_PASSWORD_CHARS && password.len() <= MAX_PASSWORD_BYTES
}

/// An Argon2id hash in PHC form, with a random salt.
///
/// # Errors
/// [`AppError::Internal`] if hashing fails.
pub fn hash_password(password: &str) -> Result<String, AppError> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|h| h.to_string())
        .map_err(AppError::internal)
}

/// Whether `password` matches `stored`. A malformed hash never matches.
#[must_use]
pub fn verify_password(password: &str, stored: &str) -> bool {
    PasswordHash::new(stored).is_ok_and(|hash| {
        Argon2::default()
            .verify_password(password.as_bytes(), &hash)
            .is_ok()
    })
}

/// A hash to verify against when the account does not exist, so a wrong
/// address takes as long as a wrong password.
///
/// # Errors
/// [`AppError::Internal`] if hashing fails.
pub fn decoy_hash() -> Result<String, AppError> {
    hash_password("decoy password that never matches anything")
}

/// 256 random bits, hex (64 characters).
///
/// # Errors
/// [`AppError::Internal`] if the system random generator fails.
pub fn random_token() -> Result<String, AppError> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(AppError::internal)?;
    Ok(hex::encode(bytes))
}

/// SHA-256 of a token; the database stores only this.
#[must_use]
pub fn token_hash(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_verify_and_differ_per_salt() {
        let a = hash_password("correct horse battery").expect("hash");
        let b = hash_password("correct horse battery").expect("hash");
        assert_ne!(a, b);
        assert!(a.starts_with("$argon2id$"));
        assert!(verify_password("correct horse battery", &a));
        assert!(!verify_password("wrong horse battery", &a));
        assert!(!verify_password("anything", "not a hash"));
    }

    #[test]
    fn password_length_rules() {
        assert!(!acceptable_password("short"));
        assert!(!acceptable_password(&"x".repeat(11)));
        assert!(acceptable_password(&"x".repeat(12)));
        assert!(acceptable_password("åäöåäöåäöåäö"));
        assert!(!acceptable_password(&"x".repeat(MAX_PASSWORD_BYTES + 1)));
    }

    #[test]
    fn tokens_are_long_random_hex_and_hash_to_32_bytes() {
        let t = random_token().expect("token");
        assert_eq!(t.len(), 64);
        assert_ne!(t, random_token().expect("token"));
        assert_eq!(token_hash(&t).len(), 32);
        assert!(!verify_password("x", &decoy_hash().expect("decoy")));
    }
}
