//! Key-like text in chat and model calls (TM-006, decisions 0043, 0045). A customer message that
//! holds something that looks like a key or password is refused before it
//! is stored, logged or sent to a model. The customer is told to use the
//! secure field instead (Phase 2) and to rotate the key.
//!
//! Two kinds of evidence count:
//! - known formats: cloud and service keys with a fixed prefix, private key
//!   blocks and JSON Web Tokens;
//! - any other long token made of key characters, with letters and digits
//!   mixed and high entropy (random-looking).
//!
//! Hexadecimal strings (commit ids), UUIDs, ordinary words and web
//! addresses are not refused: their entropy is too low or they have no
//! digits.

/// What kind of key-like text was found. Logged instead of the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretKind {
    /// An AWS access key id.
    AwsAccessKey,
    /// A GitHub token.
    GitHubToken,
    /// A Stripe secret, restricted or webhook key.
    Stripe,
    /// A Slack token.
    Slack,
    /// A Google API key.
    GoogleApiKey,
    /// An API key in the `sk-…` style (model providers and others).
    ApiKey,
    /// A PEM private key block.
    PrivateKey,
    /// A JSON Web Token.
    Jwt,
    /// A long random-looking token.
    HighEntropy,
}

impl SecretKind {
    /// A short name for logs and metrics.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AwsAccessKey => "aws-access-key",
            Self::GitHubToken => "github-token",
            Self::Stripe => "stripe-key",
            Self::Slack => "slack-token",
            Self::GoogleApiKey => "google-api-key",
            Self::ApiKey => "api-key",
            Self::PrivateKey => "private-key",
            Self::Jwt => "jwt",
            Self::HighEntropy => "high-entropy",
        }
    }
}

/// Tokens shorter than this are never judged on entropy alone.
pub const MIN_HIGH_ENTROPY_LEN: usize = 32;
/// Bits per character above which a long mixed token counts as random.
/// Hexadecimal can reach at most 4.0, so commit ids and UUIDs stay below.
pub const ENTROPY_THRESHOLD: f64 = 4.2;

/// The first key-like thing in `text`, if any.
#[must_use]
pub fn find_secret(text: &str) -> Option<SecretKind> {
    if text.contains("-----BEGIN") && text.contains("PRIVATE KEY") {
        return Some(SecretKind::PrivateKey);
    }
    text.split(is_delimiter)
        .filter(|t| !t.is_empty())
        .find_map(classify)
}

/// What replaces key-like text in [`redact`].
pub const REDACTED: &str = "[nyckel borttagen]";

/// `text` with every key-like token and private key block replaced by
/// [`REDACTED`], and the kinds found, in order (decision 0045: before every
/// model call and before storing what a model wrote). Everything else,
/// delimiters included, is kept as it was.
#[must_use]
pub fn redact(text: &str) -> (String, Vec<SecretKind>) {
    let mut kinds = Vec::new();
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    // Private key blocks first: they span lines and delimiters.
    while let Some(start) = rest.find("-----BEGIN") {
        let block = &rest[start..];
        let header_end = block[10..].find("-----").map(|i| i + 15);
        let is_private = header_end.is_some_and(|e| block[..e].contains("PRIVATE KEY"));
        if !is_private {
            out.push_str(&redact_tokens(&rest[..start + 10], &mut kinds));
            rest = &rest[start + 10..];
            continue;
        }
        out.push_str(&redact_tokens(&rest[..start], &mut kinds));
        out.push_str(REDACTED);
        kinds.push(SecretKind::PrivateKey);
        // To the end of the matching footer, or of the text.
        let end = block
            .find("-----END")
            .and_then(|e| block[e + 8..].find("-----").map(|f| e + 8 + f + 5))
            .unwrap_or(block.len());
        rest = &block[end..];
    }
    out.push_str(&redact_tokens(rest, &mut kinds));
    (out, kinds)
}

fn redact_tokens(text: &str, kinds: &mut Vec<SecretKind>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut token_start: Option<usize> = None;
    let mut flush = |out: &mut String, token: &str| match classify(token) {
        Some(kind) => {
            kinds.push(kind);
            out.push_str(REDACTED);
        }
        None => out.push_str(token),
    };
    for (i, c) in text.char_indices() {
        if is_delimiter(c) {
            if let Some(s) = token_start.take() {
                flush(&mut out, &text[s..i]);
            }
            out.push(c);
        } else if token_start.is_none() {
            token_start = Some(i);
        }
    }
    if let Some(s) = token_start {
        flush(&mut out, &text[s..]);
    }
    out
}

/// Characters that end a token: whitespace, quotes, brackets and the
/// separators of `key=value`, `key: value` and lists.
fn is_delimiter(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '"' | '\''
                | '`'
                | '='
                | ':'
                | ';'
                | ','
                | '('
                | ')'
                | '['
                | ']'
                | '{'
                | '}'
                | '<'
                | '>'
                | '|'
                | '\\'
        )
}

fn classify(token: &str) -> Option<SecretKind> {
    known_format(token).or_else(|| high_entropy(token).then_some(SecretKind::HighEntropy))
}

fn all(s: &str, ok: impl Fn(char) -> bool) -> bool {
    s.chars().all(ok)
}

fn alnum(c: char) -> bool {
    c.is_ascii_alphanumeric()
}

fn url_safe(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

/// `token` starts with one of `prefixes` followed by at least `min`
/// characters accepted by `ok`.
fn prefixed(token: &str, prefixes: &[&str], min: usize, ok: impl Fn(char) -> bool) -> bool {
    prefixes.iter().any(|p| {
        token
            .strip_prefix(p)
            .is_some_and(|rest| rest.len() >= min && all(rest, &ok))
    })
}

fn known_format(token: &str) -> Option<SecretKind> {
    let aws = ["AKIA", "ASIA", "ABIA", "ACCA"].iter().any(|p| {
        token.strip_prefix(p).is_some_and(|rest| {
            rest.len() == 16 && all(rest, |c| c.is_ascii_uppercase() || c.is_ascii_digit())
        })
    });
    if aws {
        return Some(SecretKind::AwsAccessKey);
    }
    if prefixed(token, &["ghp_", "gho_", "ghu_", "ghs_", "ghr_"], 30, alnum)
        || prefixed(token, &["github_pat_"], 22, |c| alnum(c) || c == '_')
    {
        return Some(SecretKind::GitHubToken);
    }
    if prefixed(
        token,
        &["sk_live_", "rk_live_", "sk_test_", "rk_test_", "whsec_"],
        16,
        alnum,
    ) {
        return Some(SecretKind::Stripe);
    }
    if prefixed(
        token,
        &["xoxa-", "xoxb-", "xoxp-", "xoxo-", "xoxr-", "xoxs-"],
        10,
        |c| alnum(c) || c == '-',
    ) {
        return Some(SecretKind::Slack);
    }
    if prefixed(token, &["AIza"], 35, url_safe) {
        return Some(SecretKind::GoogleApiKey);
    }
    if prefixed(token, &["sk-"], 20, url_safe) {
        return Some(SecretKind::ApiKey);
    }
    if is_jwt(token) {
        return Some(SecretKind::Jwt);
    }
    None
}

fn is_jwt(token: &str) -> bool {
    let mut parts = token.split('.');
    let (Some(header), Some(payload), Some(signature), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    header.starts_with("eyJ")
        && [header, payload, signature]
            .iter()
            .all(|p| p.len() >= 10 && all(p, url_safe))
}

fn high_entropy(token: &str) -> bool {
    if token.len() < MIN_HIGH_ENTROPY_LEN
        || !all(token, |c| url_safe(c) || c == '+' || c == '/' || c == '.')
    {
        return false;
    }
    let lower = token.chars().any(|c| c.is_ascii_lowercase());
    let upper = token.chars().any(|c| c.is_ascii_uppercase());
    let digit = token.chars().any(|c| c.is_ascii_digit());
    digit && (lower || upper) && entropy(token) > ENTROPY_THRESHOLD
}

/// Shannon entropy in bits per character.
fn entropy(s: &str) -> f64 {
    let mut counts = [0u32; 128];
    let mut n = 0u32;
    for b in s.bytes().filter(u8::is_ascii) {
        counts[usize::from(b)] += 1;
        n += 1;
    }
    if n == 0 {
        return 0.0;
    }
    let n = f64::from(n);
    counts
        .iter()
        .filter(|&&c| c > 0)
        .map(|&c| {
            let p = f64::from(c) / n;
            -p * p.log2()
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    // Built from parts so that secret scanners do not flag the test file.
    fn join(parts: &[&str]) -> String {
        parts.concat()
    }

    #[test]
    fn finds_known_formats() {
        let cases = [
            (
                join(&["AKIA", "IOSFODNN7", "EXAMPLE"]),
                SecretKind::AwsAccessKey,
            ),
            (
                join(&["ghp_", "abcdefghijklmnopqrstuvwxyz0123456789"]),
                SecretKind::GitHubToken,
            ),
            (
                join(&["github_", "pat_", "11ABCDEFG0123456789_abcdefghijkl"]),
                SecretKind::GitHubToken,
            ),
            (
                join(&["sk_", "live_", "4eC39HqLyjWDarjtT1zdp7dc"]),
                SecretKind::Stripe,
            ),
            (
                join(&["xox", "b-", "1234567890-abcdefghij"]),
                SecretKind::Slack,
            ),
            (
                join(&["AI", "za", "SyA-abcdefghijklmnopqrstuvwxyz012345"]),
                SecretKind::GoogleApiKey,
            ),
            (
                join(&["sk-", "proj-", "abcdefghijklmnopqrstuvwxyz"]),
                SecretKind::ApiKey,
            ),
            (
                join(&[
                    "eyJhbGciOiJIUzI1NiJ9",
                    ".",
                    "eyJzdWIiOiIxMjM0NTY3ODkwIn0",
                    ".",
                    "abcdefghijklmnop",
                ]),
                SecretKind::Jwt,
            ),
        ];
        for (secret, kind) in cases {
            let text = format!("Här är nyckeln: {secret} tack!");
            assert_eq!(find_secret(&text), Some(kind), "{kind:?}");
            assert_eq!(find_secret(&format!("KEY=\"{secret}\"")), Some(kind));
        }
    }

    #[test]
    fn finds_private_key_blocks() {
        let pem = join(&["-----BEGIN ", "RSA PRIVATE KEY", "-----\nMIIE...\n"]);
        assert_eq!(find_secret(&pem), Some(SecretKind::PrivateKey));
    }

    #[test]
    fn finds_random_tokens() {
        // An AWS-style secret access key shape: 40 base64 characters.
        let secret = join(&["wJalrXUtnFEMI", "/K7MDENG/bPxRfiCY", "EXAMPLEKEY"]);
        assert_eq!(find_secret(&secret), Some(SecretKind::HighEntropy));
    }

    #[test]
    fn leaves_ordinary_text_alone() {
        for text in [
            "Kan du lägga till en kontaktsida med ett formulär?",
            "Make the header blue and the buttons rounder, please.",
            "Commit 9e92e6d1f2b3a4c5d6e7f8091a2b3c4d5e6f7a8b broke it",
            "Order 123e4567-e89b-12d3-a456-426614174000 is missing",
            "See https://github.com/shipsures/shipsure/pull/71 for details",
            "Ring 070-123 45 67 eller mejla oss",
            "Donaudampfschiffahrtsgesellschaftskapitänskajütenschlüssel",
            "skriv sk-ärende om det behövs",
        ] {
            assert_eq!(find_secret(text), None, "{text}");
        }
    }

    #[test]
    fn kinds_have_log_names() {
        assert_eq!(SecretKind::HighEntropy.as_str(), "high-entropy");
        assert_eq!(SecretKind::Jwt.as_str(), "jwt");
    }

    #[test]
    fn redaction_replaces_keys_and_keeps_the_rest() {
        let key = join(&["ghp_", "abcdefghijklmnopqrstuvwxyz0123456789"]);
        let text = format!("token=\"{key}\"\nKan du fixa (det)?");
        let (clean, kinds) = redact(&text);
        assert_eq!(clean, format!("token=\"{REDACTED}\"\nKan du fixa (det)?"));
        assert_eq!(kinds, vec![SecretKind::GitHubToken]);
        let plain = "Gör rubriken blå, commit 9e92e6d1f2b3a4c5d6e7f8091a2b3c4d5e6f7a8b.";
        assert_eq!(redact(plain), (plain.to_owned(), vec![]));
    }

    #[test]
    fn redaction_removes_whole_private_key_blocks() {
        let pem = join(&[
            "a\n-----BEGIN ",
            "PRIVATE KEY",
            "-----\nMIIEv QIB ADAN\nBgkq hkiG\n-----END ",
            "PRIVATE KEY",
            "-----\nb",
        ]);
        let (clean, kinds) = redact(&pem);
        assert_eq!(clean, format!("a\n{REDACTED}\nb"));
        assert_eq!(kinds, vec![SecretKind::PrivateKey]);
        // A certificate is not a private key and stays.
        let cert = "-----BEGIN CERTIFICATE-----\nabc\n-----END CERTIFICATE-----";
        assert_eq!(redact(cert).0, cert);
        // An unterminated block is removed to the end.
        let open = join(&["x -----BEGIN ", "EC PRIVATE KEY", "-----\nMHc"]);
        assert_eq!(redact(&open).0, format!("x {REDACTED}"));
    }

    fn surrounding() -> impl Strategy<Value = String> {
        "[a-zåäöA-ZÅÄÖ ,.!?]{0,200}"
    }

    proptest! {
        #[test]
        fn any_github_token_in_any_text_is_found(
            before in surrounding(),
            body in "[A-Za-z0-9]{36}",
            after in surrounding(),
        ) {
            let token = join(&["gh", "p_", &body]);
            let text = format!("{before} {token} {after}");
            prop_assert_eq!(find_secret(&text), Some(SecretKind::GitHubToken));
        }

        #[test]
        fn any_aws_key_id_in_any_text_is_found(
            before in surrounding(),
            body in "[A-Z0-9]{16}",
            after in surrounding(),
        ) {
            let token = join(&["AK", "IA", &body]);
            let text = format!("{before}\n{token}\n{after}");
            prop_assert_eq!(find_secret(&text), Some(SecretKind::AwsAccessKey));
        }

        #[test]
        fn random_mixed_tokens_are_found(
            token in "[A-Za-z0-9]{40}"
                .prop_filter("letters and digits", |t| {
                    t.chars().any(|c| c.is_ascii_digit())
                        && t.chars().any(|c| c.is_ascii_lowercase())
                        && t.chars().any(|c| c.is_ascii_uppercase())
                }),
        ) {
            let text = format!("password: {token}");
            prop_assert!(find_secret(&text).is_some());
        }

        #[test]
        fn redacted_text_holds_no_secret(
            before in surrounding(),
            body in "[A-Za-z0-9]{36}",
            after in surrounding(),
        ) {
            let token = join(&["gh", "p_", &body]);
            let (clean, kinds) = redact(&format!("{before} {token} {after}"));
            prop_assert_eq!(find_secret(&clean), None);
            prop_assert!(!clean.contains(&token));
            prop_assert_eq!(kinds.first().copied(), Some(SecretKind::GitHubToken));
        }

        #[test]
        fn redaction_keeps_plain_text(text in "[a-zåäöA-ZÅÄÖ ,.!?\n]{0,600}") {
            prop_assert_eq!(redact(&text), (text.clone(), vec![]));
        }

        #[test]
        fn plain_text_is_never_refused(text in "[a-zåäöA-ZÅÄÖ ,.!?\n]{0,600}") {
            prop_assert_eq!(find_secret(&text), None);
        }

        #[test]
        fn hex_ids_are_never_refused(hex in "[0-9a-f]{40}", uuid in "[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}") {
            prop_assert_eq!(find_secret(&format!("commit {hex} order {uuid}")), None);
        }
    }
}
