//! Sign-in session rules (decision 0027). Pure functions and constants; the
//! API applies them.

/// Name of the session cookie. The `__Host-` prefix makes browsers require
/// `Secure`, `Path=/` and no `Domain`, so no subdomain can set or read it.
pub const COOKIE_NAME: &str = "__Host-shipsure_session";

/// A session ends after this long without a request (seconds).
pub const IDLE_TIMEOUT_SECS: i64 = 60 * 60;

/// A session ends this long after sign-in, whatever its use (seconds).
pub const ABSOLUTE_TIMEOUT_SECS: i64 = 12 * 60 * 60;

/// A started sign-in must finish within this time (seconds).
pub const LOGIN_ATTEMPT_TTL_SECS: i64 = 10 * 60;

// Checked at compile time: a sign-in finishes before a session could idle
// out, and the idle limit is shorter than the absolute one.
const _: () = assert!(LOGIN_ATTEMPT_TTL_SECS < IDLE_TIMEOUT_SECS);
const _: () = assert!(IDLE_TIMEOUT_SECS < ABSOLUTE_TIMEOUT_SECS);

/// Longest accepted return path.
pub const MAX_RETURN_TO_LEN: usize = 512;

/// The path to send the user to after sign-in. Only a same-origin absolute
/// path is accepted (no scheme, no `//host`, no backslashes, no control
/// characters); anything else becomes `/`. This prevents open redirects.
#[must_use]
pub fn safe_return_to(requested: Option<&str>) -> String {
    let Some(path) = requested else {
        return "/".to_owned();
    };
    let ok = path.len() <= MAX_RETURN_TO_LEN
        && path.starts_with('/')
        && !path.starts_with("//")
        && !path.contains('\\')
        && !path.chars().any(char::is_control);
    if ok { path.to_owned() } else { "/".to_owned() }
}

/// Whether an HTTP method can change state, so a cookie-authenticated
/// request with it needs a matching `Origin` (CSRF protection).
#[must_use]
pub fn is_unsafe_method(method: &str) -> bool {
    !matches!(method, "GET" | "HEAD" | "OPTIONS")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_origin_paths_are_kept() {
        for p in ["/", "/projects", "/projects/1?tab=chat#x", "/a/b/c"] {
            assert_eq!(safe_return_to(Some(p)), p);
        }
    }

    #[test]
    fn anything_that_could_leave_the_origin_becomes_root() {
        let long = format!("/{}", "a".repeat(MAX_RETURN_TO_LEN));
        for p in [
            "",
            "https://evil.example",
            "//evil.example",
            "///evil.example",
            "/\\evil.example",
            "\\\\evil.example",
            "javascript:alert(1)",
            "projects",
            "/\nset-cookie",
            "/\t//evil.example",
            long.as_str(),
        ] {
            assert_eq!(safe_return_to(Some(p)), "/", "{p:?}");
        }
        assert_eq!(safe_return_to(None), "/");
    }

    #[test]
    fn only_read_methods_are_safe() {
        for m in ["GET", "HEAD", "OPTIONS"] {
            assert!(!is_unsafe_method(m));
        }
        for m in ["POST", "PUT", "PATCH", "DELETE", "get"] {
            assert!(is_unsafe_method(m));
        }
    }
}
