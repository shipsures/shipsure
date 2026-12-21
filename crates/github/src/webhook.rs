//! Webhook signatures (TM-014). GitHub signs each delivery's raw body with
//! HMAC-SHA256 and the webhook secret, in `X-Hub-Signature-256:
//! sha256=<hex>`. Replays are refused by the receiver, which records each
//! `X-GitHub-Delivery` id once.

use aws_lc_rs::hmac;

/// Whether `signature_header` is a valid signature of `body` with `secret`.
/// The comparison takes the same time wherever the signatures differ.
#[must_use]
pub fn verify(secret: &[u8], body: &[u8], signature_header: &str) -> bool {
    let Some(hex) = signature_header.strip_prefix("sha256=") else {
        return false;
    };
    let Some(given) = decode_hex(hex) else {
        return false;
    };
    if secret.is_empty() {
        return false;
    }
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret);
    hmac::verify(&key, body, &given).is_ok()
}

/// The `X-Hub-Signature-256` value for `body` (tests and tooling).
#[must_use]
pub fn sign(secret: &[u8], body: &[u8]) -> String {
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret);
    let tag = hmac::sign(&key, body);
    let hex: String = tag.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    format!("sha256={hex}")
}

fn decode_hex(text: &str) -> Option<Vec<u8>> {
    if text.len() != 64 {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_the_right_signature() {
        let secret = b"webhook secret";
        let body = br#"{"action":"opened"}"#;
        let good = sign(secret, body);
        assert!(good.starts_with("sha256=") && good.len() == 71);
        assert!(verify(secret, body, &good));
        assert!(
            !verify(secret, br#"{"action":"closed"}"#, &good),
            "another body"
        );
        assert!(!verify(b"other secret", body, &good), "another secret");
        assert!(!verify(b"", body, &sign(b"", body)), "no secret configured");
        for bad in [
            "",
            "sha256=",
            "sha1=abcd",
            &good[..70],
            &good.replace("sha256=", "sha256=zz")[..71],
            &good.to_uppercase(),
        ] {
            assert!(!verify(secret, body, bad), "{bad}");
        }
    }
}
