//! Permissions that every HTTP route must declare (docs/BRIEF.md §5:
//! "a route cannot be registered without declaring the permission it
//! requires"). Authorisation is deny by default: a request is served only
//! when the caller satisfies the route's permission.

use serde::Serialize;

use crate::Role;

/// What a caller must prove before a route is served.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    /// Served to anyone, including anonymous callers. Only health, readiness,
    /// the API description and the sign-in redirects may use this.
    Public,
    /// Served only to a caller with a valid platform access token or session.
    Authenticated,
    /// Served only to a member of the workspace named in the route's
    /// `{workspace_id}` segment whose role includes this one (plan section
    /// 16, "Roles"; TM-050). Anyone else gets the same refusal, whether or
    /// not the workspace exists.
    Workspace(Role),
    /// Served only to a platform admin who has a second factor set up (plan
    /// section 16 "Platform admin"; M1.2). An admin without one is refused.
    Admin,
}

/// What is known about a caller when a route's permission is checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Access {
    /// A valid token or session was presented.
    pub authenticated: bool,
    /// The caller's role in the route's workspace, if they are a member.
    pub role: Option<Role>,
    /// The caller is a platform admin.
    pub admin: bool,
    /// The caller has a second factor set up.
    pub mfa: bool,
}

impl Permission {
    /// Whether a caller with `access` may proceed.
    #[must_use]
    pub fn allows(self, access: Access) -> bool {
        match self {
            Self::Public => true,
            Self::Authenticated => access.authenticated,
            Self::Workspace(required) => {
                access.authenticated && access.role.is_some_and(|role| role.includes(required))
            }
            Self::Admin => access.authenticated && access.admin && access.mfa,
        }
    }

    /// Whether checking this permission needs the caller's admin status.
    #[must_use]
    pub const fn needs_admin_status(self) -> bool {
        matches!(self, Self::Admin)
    }

    /// Whether checking this permission needs the caller's workspace role.
    #[must_use]
    pub const fn needs_role(self) -> bool {
        matches!(self, Self::Workspace(_))
    }
}

#[cfg(test)]
mod tests {
    use super::{Access, Permission};
    use crate::Role;

    const ROLES: [Option<Role>; 4] = [
        None,
        Some(Role::Viewer),
        Some(Role::Editor),
        Some(Role::Owner),
    ];

    #[test]
    fn public_allows_everyone() {
        assert!(Permission::Public.allows(Access::default()));
        assert!(Permission::Public.allows(Access {
            authenticated: true,
            ..Access::default()
        }));
    }

    #[test]
    fn authenticated_denies_anonymous_callers() {
        assert!(!Permission::Authenticated.allows(Access::default()));
        assert!(Permission::Authenticated.allows(Access {
            authenticated: true,
            ..Access::default()
        }));
    }

    #[test]
    fn workspace_needs_a_membership_with_a_high_enough_role() {
        for required in [Role::Viewer, Role::Editor, Role::Owner] {
            let permission = Permission::Workspace(required);
            assert!(permission.needs_role());
            for role in ROLES {
                let signed_in = Access {
                    authenticated: true,
                    role,
                    ..Access::default()
                };
                assert_eq!(
                    permission.allows(signed_in),
                    role.is_some_and(|r| r >= required),
                    "{required:?} with {role:?}"
                );
                // A role without authentication never counts.
                assert!(!permission.allows(Access {
                    authenticated: false,
                    role,
                    ..Access::default()
                }));
            }
        }
        assert!(!Permission::Public.needs_role());
        assert!(!Permission::Authenticated.needs_role());
        assert!(!Permission::Admin.needs_role());
    }

    #[test]
    fn admin_needs_the_group_and_a_second_factor() {
        assert!(Permission::Admin.needs_admin_status());
        assert!(!Permission::Workspace(Role::Owner).needs_admin_status());
        for authenticated in [false, true] {
            for admin in [false, true] {
                for mfa in [false, true] {
                    let access = Access {
                        authenticated,
                        role: Some(Role::Owner),
                        admin,
                        mfa,
                    };
                    assert_eq!(
                        Permission::Admin.allows(access),
                        authenticated && admin && mfa,
                        "{access:?}"
                    );
                }
            }
        }
    }
}
