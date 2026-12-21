//! The platform's user directory (Cognito on AWS): who is a platform
//! admin, whether they have a second factor, and creating tester accounts
//! (Phase 1 M1.2; TM-047). Self sign-up is off, so an account exists only
//! because an admin created it.

use std::{future::Future, pin::Pin};

/// The directory group whose members are platform admins.
pub const ADMIN_GROUP: &str = "admins";

/// A boxed future, so the trait can be used as `dyn Directory`.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// What the directory says about a signed-in person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AdminStatus {
    /// In the [`ADMIN_GROUP`] group.
    pub admin: bool,
    /// Has an authenticator app (TOTP) set up. With MFA optional in the pool
    /// and TOTP set up, every sign-in asks for the code.
    pub mfa: bool,
}

/// The result of inviting a tester.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Invited {
    /// A new account was created and the directory sent the invitation email.
    Created {
        /// The new account's stable id (`sub`).
        subject: String,
    },
    /// An account with this address already exists; nothing was sent.
    AlreadyExists {
        /// The existing account's stable id.
        subject: String,
    },
}

/// Directory errors, without endpoints or credentials.
#[derive(Debug, thiserror::Error)]
pub enum DirectoryError {
    /// The directory could not be reached or refused the request.
    #[error("directory unavailable: {0}")]
    Unavailable(String),
    /// The directory refused the address.
    #[error("invalid address")]
    InvalidAddress,
}

/// The platform's user directory.
pub trait Directory: Send + Sync {
    /// Admin group membership and second factor for the account `subject`.
    /// An unknown account is neither.
    fn admin_status<'a>(
        &'a self,
        subject: &'a str,
    ) -> BoxFuture<'a, Result<AdminStatus, DirectoryError>>;

    /// Create an account for `email` (marked verified) and send the
    /// directory's invitation email with a temporary password.
    fn invite_tester<'a>(
        &'a self,
        email: &'a str,
    ) -> BoxFuture<'a, Result<Invited, DirectoryError>>;
}

/// An in-memory directory for tests.
#[cfg(feature = "testing")]
pub mod memory {
    use std::{collections::HashMap, sync::Mutex};

    use super::{AdminStatus, BoxFuture, Directory, DirectoryError, Invited};

    #[derive(Debug, Default)]
    struct State {
        status: HashMap<String, AdminStatus>,
        accounts: HashMap<String, String>,
        failing: bool,
    }

    /// An in-memory directory.
    #[derive(Debug, Default)]
    pub struct MemoryDirectory {
        state: Mutex<State>,
    }

    impl MemoryDirectory {
        /// Set what the directory says about `subject`.
        pub fn set_status(&self, subject: &str, status: AdminStatus) {
            if let Ok(mut s) = self.state.lock() {
                s.status.insert(subject.to_owned(), status);
            }
        }

        /// Make every call fail, to simulate an outage.
        pub fn set_failing(&self, failing: bool) {
            if let Ok(mut s) = self.state.lock() {
                s.failing = failing;
            }
        }

        /// The addresses with accounts, sorted.
        #[must_use]
        pub fn accounts(&self) -> Vec<String> {
            let mut all: Vec<_> = self
                .state
                .lock()
                .map(|s| s.accounts.keys().cloned().collect())
                .unwrap_or_default();
            all.sort();
            all
        }

        fn with<T>(&self, f: impl FnOnce(&mut State) -> T) -> Result<T, DirectoryError> {
            let mut guard = self
                .state
                .lock()
                .map_err(|_| DirectoryError::Unavailable("poisoned".to_owned()))?;
            if guard.failing {
                return Err(DirectoryError::Unavailable("simulated outage".to_owned()));
            }
            Ok(f(&mut guard))
        }
    }

    impl Directory for MemoryDirectory {
        fn admin_status<'a>(
            &'a self,
            subject: &'a str,
        ) -> BoxFuture<'a, Result<AdminStatus, DirectoryError>> {
            let result = self.with(|s| s.status.get(subject).copied().unwrap_or_default());
            Box::pin(async move { result })
        }

        fn invite_tester<'a>(
            &'a self,
            email: &'a str,
        ) -> BoxFuture<'a, Result<Invited, DirectoryError>> {
            let result = self.with(|s| {
                let key = email.to_lowercase();
                if let Some(subject) = s.accounts.get(&key) {
                    return Invited::AlreadyExists {
                        subject: subject.clone(),
                    };
                }
                let subject = format!("sub-{}", s.accounts.len() + 1);
                s.accounts.insert(key, subject.clone());
                Invited::Created { subject }
            });
            Box::pin(async move { result })
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[tokio::test]
        async fn remembers_accounts_and_statuses() {
            let d = MemoryDirectory::default();
            assert_eq!(d.admin_status("x").await.ok(), Some(AdminStatus::default()));
            let status = AdminStatus {
                admin: true,
                mfa: false,
            };
            d.set_status("x", status);
            assert_eq!(d.admin_status("x").await.ok(), Some(status));
            let at = '@';
            let first = d.invite_tester(&format!("A{at}b.se")).await.ok();
            assert!(matches!(first, Some(Invited::Created { .. })));
            assert!(matches!(
                d.invite_tester(&format!("a{at}B.se")).await.ok(),
                Some(Invited::AlreadyExists { .. })
            ));
            assert_eq!(d.accounts(), [format!("a{at}b.se")]);
            d.set_failing(true);
            assert!(d.admin_status("x").await.is_err());
            assert!(d.invite_tester(&format!("c{at}d.se")).await.is_err());
        }
    }
}
