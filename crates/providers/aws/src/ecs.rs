//! Builder sandboxes as ECS tasks on Fargate (decisions 0034 and 0041). One
//! task per session in the environment's sandbox cluster, in subnets with no
//! route out, with no task role. A task is found by `startedBy` (the session
//! id) and checked against its `shipsure:session` tag.

use std::{net::Ipv4Addr, time::Duration};

use aws_config::{BehaviorVersion, timeout::TimeoutConfig};
use aws_sdk_ecs::{
    Client,
    error::ProvideErrorMetadata,
    types::{
        AssignPublicIp, AwsVpcConfiguration, ContainerOverride, DesiredStatus, KeyValuePair,
        LaunchType, NetworkConfiguration, Tag, TaskField, TaskOverride,
    },
};
use shipsure_providers::sandbox::{
    PREVIEW_PORTS, SandboxAddress, SandboxError, SandboxSpec, SandboxState, Sandboxes,
};

/// The tag that names a task's session.
pub const SESSION_TAG: &str = "shipsure:session";
/// The tag that records a task's preview port.
pub const PORT_TAG: &str = "shipsure:preview-port";
/// The sandbox container's name in the task definition.
const CONTAINER: &str = "sandbox";

/// Where sandboxes run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EcsSandboxConfig {
    /// The sandbox cluster's name.
    pub cluster: String,
    /// The sandbox task definition (family, or ARN without revision).
    pub task_definition: String,
    /// Sandbox subnets (no route out).
    pub subnets: Vec<String>,
    /// The sandbox security group.
    pub security_group: String,
}

/// [`Sandboxes`] on ECS.
#[derive(Debug, Clone)]
pub struct EcsSandboxes {
    client: Client,
    config: EcsSandboxConfig,
}

fn runtime<E: ProvideErrorMetadata>(e: &E) -> SandboxError {
    SandboxError::Runtime(e.code().unwrap_or("unknown error").to_owned())
}

impl EcsSandboxes {
    /// A client from the environment's credentials (the task role).
    pub async fn from_env(config: EcsSandboxConfig) -> Self {
        let sdk = aws_config::defaults(BehaviorVersion::latest())
            .timeout_config(
                TimeoutConfig::builder()
                    .connect_timeout(Duration::from_secs(3))
                    .operation_timeout(Duration::from_secs(10))
                    .build(),
            )
            .load()
            .await;
        Self {
            client: Client::new(&sdk),
            config,
        }
    }

    async fn describe(
        &self,
        arns: Vec<String>,
    ) -> Result<Vec<aws_sdk_ecs::types::Task>, SandboxError> {
        if arns.is_empty() {
            return Ok(Vec::new());
        }
        let out = self
            .client
            .describe_tasks()
            .cluster(&self.config.cluster)
            .set_tasks(Some(arns))
            .include(TaskField::Tags)
            .send()
            .await
            .map_err(|e| runtime(&e))?;
        Ok(out.tasks.unwrap_or_default())
    }
}

/// The task's tag `key`, if present.
fn tag<'a>(task: &'a aws_sdk_ecs::types::Task, key: &str) -> Option<&'a str> {
    task.tags()
        .iter()
        .find(|t| t.key() == Some(key))
        .and_then(Tag::value)
}

/// The task's private IPv4 address, from its network interface attachment.
fn private_ip(task: &aws_sdk_ecs::types::Task) -> Option<Ipv4Addr> {
    task.attachments()
        .iter()
        .flat_map(|a| a.details())
        .find(|d| d.name() == Some("privateIPv4Address"))
        .and_then(KeyValuePair::value)
        .and_then(|v| v.parse().ok())
}

/// Map ECS's `lastStatus` to a [`SandboxState`].
#[must_use]
pub fn state_of(last_status: Option<&str>) -> SandboxState {
    match last_status {
        Some("RUNNING") => SandboxState::Running,
        Some("PROVISIONING" | "PENDING" | "ACTIVATING") => SandboxState::Starting,
        _ => SandboxState::Stopped,
    }
}

impl Sandboxes for EcsSandboxes {
    async fn create_sandbox(&self, spec: &SandboxSpec) -> Result<String, SandboxError> {
        let env = |name: &str, value: &str| KeyValuePair::builder().name(name).value(value).build();
        let tag = |key: &str, value: String| Tag::builder().key(key).value(value).build();
        let out = self
            .client
            .run_task()
            .cluster(&self.config.cluster)
            .task_definition(&self.config.task_definition)
            .launch_type(LaunchType::Fargate)
            .count(1)
            .started_by(&spec.session_id)
            .enable_execute_command(false)
            .network_configuration(
                NetworkConfiguration::builder()
                    .awsvpc_configuration(
                        AwsVpcConfiguration::builder()
                            .set_subnets(Some(self.config.subnets.clone()))
                            .security_groups(&self.config.security_group)
                            .assign_public_ip(AssignPublicIp::Disabled)
                            .build()
                            .map_err(|e| SandboxError::Runtime(e.to_string()))?,
                    )
                    .build(),
            )
            .overrides(
                TaskOverride::builder()
                    .container_overrides(
                        ContainerOverride::builder()
                            .name(CONTAINER)
                            .environment(env("SESSION_ID", &spec.session_id))
                            .environment(env("REPOSITORY", &spec.repository))
                            .environment(env("BRANCH", &spec.branch))
                            .environment(env("MODEL_TOKEN", &spec.model_token))
                            .environment(env("WEB_KIND", &spec.web_kind))
                            .build(),
                    )
                    .build(),
            )
            .tags(tag(SESSION_TAG, spec.session_id.clone()))
            .tags(tag(PORT_TAG, spec.preview_port().to_string()))
            .send()
            .await
            .map_err(|e| runtime(&e))?;
        if let Some(failure) = out.failures().first() {
            return Err(SandboxError::Capacity(
                failure.reason().unwrap_or("unknown").to_owned(),
            ));
        }
        out.tasks()
            .first()
            .and_then(|t| t.task_arn())
            .map(str::to_owned)
            .ok_or_else(|| SandboxError::Runtime("no task started".to_owned()))
    }

    async fn sandbox_status(&self, reference: &str) -> Result<SandboxState, SandboxError> {
        let tasks = self.describe(vec![reference.to_owned()]).await?;
        Ok(tasks
            .first()
            .map_or(SandboxState::Stopped, |t| state_of(t.last_status())))
    }

    async fn stop_sandbox(&self, reference: &str, reason: &str) -> Result<(), SandboxError> {
        match self
            .client
            .stop_task()
            .cluster(&self.config.cluster)
            .task(reference)
            .reason(reason)
            .send()
            .await
        {
            Ok(_) => Ok(()),
            // Already gone (stopped tasks are forgotten after about an hour).
            Err(e) if e.code() == Some("InvalidParameterException") => Ok(()),
            Err(e) => Err(runtime(&e)),
        }
    }

    async fn find_sandbox(&self, session_id: &str) -> Result<Option<SandboxAddress>, SandboxError> {
        let listed = self
            .client
            .list_tasks()
            .cluster(&self.config.cluster)
            .started_by(session_id)
            .desired_status(DesiredStatus::Running)
            .send()
            .await
            .map_err(|e| runtime(&e))?;
        let tasks = self.describe(listed.task_arns().to_vec()).await?;
        Ok(tasks.iter().find_map(|task| {
            if task.last_status() != Some("RUNNING")
                || task.started_by() != Some(session_id)
                || tag(task, SESSION_TAG) != Some(session_id)
            {
                return None;
            }
            let port: u16 = tag(task, PORT_TAG)?.parse().ok()?;
            if !PREVIEW_PORTS.contains(&port) {
                return None;
            }
            Some(SandboxAddress {
                ip: private_ip(task)?,
                port,
            })
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aws_sdk_ecs::types::{Attachment, Task};

    fn task(status: &str, session: &str, port: &str, ip: &str) -> Task {
        Task::builder()
            .last_status(status)
            .started_by(session)
            .tags(Tag::builder().key(SESSION_TAG).value(session).build())
            .tags(Tag::builder().key(PORT_TAG).value(port).build())
            .attachments(
                Attachment::builder()
                    .details(
                        KeyValuePair::builder()
                            .name("privateIPv4Address")
                            .value(ip)
                            .build(),
                    )
                    .build(),
            )
            .build()
    }

    #[test]
    fn states_map_from_ecs() {
        assert_eq!(state_of(Some("RUNNING")), SandboxState::Running);
        assert_eq!(state_of(Some("PROVISIONING")), SandboxState::Starting);
        assert_eq!(state_of(Some("PENDING")), SandboxState::Starting);
        assert_eq!(state_of(Some("DEPROVISIONING")), SandboxState::Stopped);
        assert_eq!(state_of(Some("STOPPED")), SandboxState::Stopped);
        assert_eq!(state_of(None), SandboxState::Stopped);
    }

    #[test]
    fn a_task_yields_its_tags_and_address() {
        let t = task("RUNNING", "ses_a", "5173", "10.120.16.5");
        assert_eq!(tag(&t, SESSION_TAG), Some("ses_a"));
        assert_eq!(tag(&t, PORT_TAG), Some("5173"));
        assert_eq!(tag(&t, "other"), None);
        assert_eq!(private_ip(&t), Some(Ipv4Addr::new(10, 120, 16, 5)));
        assert_eq!(private_ip(&task("RUNNING", "s", "1", "not-an-ip")), None);
    }
}
