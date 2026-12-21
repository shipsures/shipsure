//! [`Directory`] on an Amazon Cognito user pool. Credentials come from the
//! environment (the API's ECS task role, which may call only the three
//! admin actions below on its own environment's pool).

use std::time::Duration;

use aws_config::{BehaviorVersion, timeout::TimeoutConfig};
use aws_sdk_cognitoidentityprovider::{
    Client,
    error::ProvideErrorMetadata,
    types::{AttributeType, DeliveryMediumType},
};
use shipsure_providers::{
    AdminStatus, Directory, DirectoryError, Invited,
    directory::{ADMIN_GROUP, BoxFuture},
};

/// The Cognito MFA setting name for an authenticator app.
const TOTP: &str = "SOFTWARE_TOKEN_MFA";

/// A Cognito user pool.
#[derive(Debug, Clone)]
pub struct CognitoDirectory {
    client: Client,
    pool_id: String,
}

impl CognitoDirectory {
    /// Connect using the default AWS configuration chain, with timeouts on
    /// every call (connect 3 s, operation 5 s).
    pub async fn from_env(pool_id: String) -> Self {
        let config = aws_config::defaults(BehaviorVersion::latest())
            .timeout_config(
                TimeoutConfig::builder()
                    .connect_timeout(Duration::from_secs(3))
                    .operation_timeout(Duration::from_secs(5))
                    .build(),
            )
            .load()
            .await;
        Self::with_client(Client::new(&config), pool_id)
    }

    /// Use an existing client (tests, or custom endpoints).
    #[must_use]
    pub const fn with_client(client: Client, pool_id: String) -> Self {
        Self { client, pool_id }
    }

    async fn subject_of(&self, username: &str) -> Result<Option<String>, DirectoryError> {
        match self
            .client
            .admin_get_user()
            .user_pool_id(&self.pool_id)
            .username(username)
            .send()
            .await
        {
            Ok(user) => Ok(user
                .user_attributes()
                .iter()
                .find(|a| a.name() == "sub")
                .and_then(|a| a.value().map(str::to_owned))),
            Err(e) if e.code() == Some("UserNotFoundException") => Ok(None),
            Err(e) => Err(unavailable("get user", &e)),
        }
    }
}

fn unavailable(operation: &str, error: &impl ProvideErrorMetadata) -> DirectoryError {
    // Only the operation and the error code: messages can echo the address.
    DirectoryError::Unavailable(format!(
        "{operation}: {}",
        error.code().unwrap_or("unknown error")
    ))
}

impl Directory for CognitoDirectory {
    fn admin_status<'a>(
        &'a self,
        subject: &'a str,
    ) -> BoxFuture<'a, Result<AdminStatus, DirectoryError>> {
        Box::pin(async move {
            // Cognito accepts the `sub` as the username in admin calls.
            let user = match self
                .client
                .admin_get_user()
                .user_pool_id(&self.pool_id)
                .username(subject)
                .send()
                .await
            {
                Ok(user) => user,
                Err(e) if e.code() == Some("UserNotFoundException") => {
                    return Ok(AdminStatus::default());
                }
                Err(e) => return Err(unavailable("get user", &e)),
            };
            let mfa = user.user_mfa_setting_list().iter().any(|m| m == TOTP);
            let groups = self
                .client
                .admin_list_groups_for_user()
                .user_pool_id(&self.pool_id)
                .username(subject)
                .limit(60)
                .send()
                .await
                .map_err(|e| unavailable("list groups", &e))?;
            let admin = groups
                .groups()
                .iter()
                .any(|g| g.group_name() == Some(ADMIN_GROUP));
            Ok(AdminStatus { admin, mfa })
        })
    }

    fn invite_tester<'a>(
        &'a self,
        email: &'a str,
    ) -> BoxFuture<'a, Result<Invited, DirectoryError>> {
        Box::pin(async move {
            let attribute = |name: &str, value: &str| {
                AttributeType::builder()
                    .name(name)
                    .value(value)
                    .build()
                    .map_err(|_| DirectoryError::InvalidAddress)
            };
            let created = self
                .client
                .admin_create_user()
                .user_pool_id(&self.pool_id)
                .username(email)
                .user_attributes(attribute("email", email)?)
                .user_attributes(attribute("email_verified", "true")?)
                .desired_delivery_mediums(DeliveryMediumType::Email)
                .send()
                .await;
            match created {
                Ok(out) => out
                    .user()
                    .and_then(|u| u.attributes().iter().find(|a| a.name() == "sub"))
                    .and_then(|a| a.value().map(str::to_owned))
                    .map(|subject| Invited::Created { subject })
                    .ok_or_else(|| DirectoryError::Unavailable("create user: no sub".to_owned())),
                Err(e) if e.code() == Some("UsernameExistsException") => self
                    .subject_of(email)
                    .await?
                    .map(|subject| Invited::AlreadyExists { subject })
                    .ok_or_else(|| DirectoryError::Unavailable("get user: no sub".to_owned())),
                Err(e) if e.code() == Some("InvalidParameterException") => {
                    Err(DirectoryError::InvalidAddress)
                }
                Err(e) => Err(unavailable("create user", &e)),
            }
        })
    }
}
