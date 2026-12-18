//! Permissions that every HTTP route must declare (docs/BRIEF.md §5:
//! "a route cannot be registered without declaring the permission it
//! requires"). Authorisation is deny by default: a request is served only
//! when the caller satisfies the route's permission.

use serde::Serialize;

/// What a caller must prove before a route is served.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    /// Served to anyone, including anonymous callers. Only health, readiness
    /// and the API description may use this.
    Public,
    /// Served only to a caller with a valid platform access token.
    Authenticated,
}

impl Permission {
    /// Whether a caller with the given authentication state may proceed.
    #[must_use]
    pub const fn allows(self, caller_is_authenticated: bool) -> bool {
        match self {
            Self::Public => true,
            Self::Authenticated => caller_is_authenticated,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Permission;

    #[test]
    fn public_allows_everyone() {
        assert!(Permission::Public.allows(false));
        assert!(Permission::Public.allows(true));
    }

    #[test]
    fn authenticated_denies_anonymous_callers() {
        assert!(!Permission::Authenticated.allows(false));
        assert!(Permission::Authenticated.allows(true));
    }
}
