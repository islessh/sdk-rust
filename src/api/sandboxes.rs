// Generated from the HTTP contract by scripts/generate.py. Do not edit.

//! Sandboxes.

use std::fmt;

use reqwest::Method;
use serde::{Deserialize, Serialize};

use super::Control;
use super::environments::{Replace, ValueInput, Variable, Variables};
use super::snapshots::Snapshot;
use crate::error::Result;
use crate::transport::{NONE, part};

impl Control {
    /// List sandboxes in name order.
    ///
    /// Pass next back as after to fetch the following page. The default limit is 100 and the maximum is 200.
    ///
    /// Needs the `sandboxes:read` permission.
    pub async fn list_sandboxes(&self, query: &ListSandboxesQuery) -> Result<Sandboxes> {
        self.0.send(Method::GET, "/v1/sandboxes", Some(query), NONE).await
    }

    /// Create a sandbox with a generated name.
    ///
    /// Needs the `sandboxes:manage` permission.
    pub async fn create_sandbox(&self, body: &Create) -> Result<Sandbox> {
        self.0.send(Method::POST, "/v1/sandboxes", NONE, Some(body)).await
    }

    /// Delete a sandbox and its disk.
    ///
    /// Needs the `sandboxes:manage` permission.
    pub async fn delete_sandbox(&self, name: &str) -> Result<()> {
        self.0
            .send_empty(Method::DELETE, &format!("/v1/sandboxes/{}", part(name)?), NONE, NONE)
            .await
    }

    /// Inspect a sandbox and refresh access.
    ///
    /// Needs the `sandboxes:read` permission.
    pub async fn get_sandbox(&self, name: &str) -> Result<Sandbox> {
        self.0
            .send(Method::GET, &format!("/v1/sandboxes/{}", part(name)?), NONE, NONE)
            .await
    }

    /// Resize a sandbox or change its idle timeout or spending cap.
    ///
    /// Send `size` separately from idle timeout and spending cap changes. Choose 1, 2, 4 or 8 units. Each unit provides 2 vCPUs and 4 GiB of memory. A stopped sandbox stays stopped. To resize a running or sleeping sandbox, include `restart: true` and grant `sandboxes:use`. Restarting ends processes and preserves files on disk. If the restart fails, check the sandbox's size and state before retrying.
    ///
    /// Omit `spend_cap_micros` to preserve the current cap. Set it to `null` to remove the cap.
    ///
    /// Needs the `sandboxes:manage` permission.
    pub async fn update_sandbox(&self, name: &str, body: &Update) -> Result<Sandbox> {
        self.0
            .send(
                Method::PATCH,
                &format!("/v1/sandboxes/{}", part(name)?),
                NONE,
                Some(body),
            )
            .await
    }

    /// Create a sandbox with an unused name.
    ///
    /// Needs the `sandboxes:manage` permission.
    pub async fn create_named_sandbox(&self, name: &str, body: &Create) -> Result<Sandbox> {
        self.0
            .send(
                Method::POST,
                &format!("/v1/sandboxes/{}", part(name)?),
                NONE,
                Some(body),
            )
            .await
    }

    /// Find or create a sandbox.
    ///
    /// Options apply on creation. An existing sandbox is returned unchanged. Retrying the same name is safe.
    ///
    /// Needs the `sandboxes:read to inspect, sandboxes:manage to create` permission.
    pub async fn ensure_sandbox(&self, name: &str, body: &Create) -> Result<Sandbox> {
        self.0
            .send(Method::PUT, &format!("/v1/sandboxes/{}", part(name)?), NONE, Some(body))
            .await
    }

    /// Set an outbound network policy.
    ///
    /// Needs the `sandboxes:manage` permission.
    pub async fn set_egress(&self, name: &str, body: &Egress) -> Result<Sandbox> {
        self.0
            .send(
                Method::PUT,
                &format!("/v1/sandboxes/{}/egress", part(name)?),
                NONE,
                Some(body),
            )
            .await
    }

    /// Read sandbox variables.
    ///
    /// Needs the `sandboxes:read` permission.
    pub async fn sandbox_variables(&self, name: &str) -> Result<Variables> {
        self.0
            .send(Method::GET, &format!("/v1/sandboxes/{}/env", part(name)?), NONE, NONE)
            .await
    }

    /// Replace sandbox variables.
    ///
    /// Needs the `sandboxes:manage` permission.
    pub async fn replace_sandbox_variables(&self, name: &str, body: &Replace) -> Result<Variables> {
        self.0
            .send(
                Method::PUT,
                &format!("/v1/sandboxes/{}/env", part(name)?),
                NONE,
                Some(body),
            )
            .await
    }

    /// Remove a sandbox variable or secret.
    ///
    /// Needs the `sandboxes:manage` permission.
    pub async fn delete_sandbox_variable(&self, name: &str, variable: &str) -> Result<()> {
        self.0
            .send_empty(
                Method::DELETE,
                &format!("/v1/sandboxes/{}/env/{}", part(name)?, part(variable)?),
                NONE,
                NONE,
            )
            .await
    }

    /// Write a sandbox variable or secret.
    ///
    /// Needs the `sandboxes:manage` permission.
    pub async fn set_sandbox_variable(&self, name: &str, variable: &str, body: &ValueInput) -> Result<Variable> {
        self.0
            .send(
                Method::PUT,
                &format!("/v1/sandboxes/{}/env/{}", part(name)?, part(variable)?),
                NONE,
                Some(body),
            )
            .await
    }

    /// Fork one or more sandboxes.
    ///
    /// Needs the `sandboxes:manage` permission.
    pub async fn fork_sandbox(&self, name: &str, body: &Fork) -> Result<Sandboxes> {
        self.0
            .send(
                Method::POST,
                &format!("/v1/sandboxes/{}/fork", part(name)?),
                NONE,
                Some(body),
            )
            .await
    }

    /// Fetch a sandbox metrics series.
    ///
    /// Needs the `sandboxes:read` permission.
    pub async fn sandbox_metrics(&self, name: &str, query: &SandboxMetricsQuery) -> Result<SandboxMetrics> {
        self.0
            .send(
                Method::GET,
                &format!("/v1/sandboxes/{}/metrics", part(name)?),
                Some(query),
                NONE,
            )
            .await
    }

    /// Withdraw a published port.
    ///
    /// Needs the `sandboxes:manage` permission.
    pub async fn unpublish_port(&self, name: &str, port: u16) -> Result<Sandbox> {
        self.0
            .send(
                Method::DELETE,
                &format!("/v1/sandboxes/{}/ports/{}", part(name)?, part(port)?),
                NONE,
                NONE,
            )
            .await
    }

    /// Publish a service over HTTPS or raw TCP and UDP.
    ///
    /// Needs the `sandboxes:manage` permission.
    pub async fn publish_port(&self, name: &str, port: u16, body: &Exposure) -> Result<Sandbox> {
        self.0
            .send(
                Method::PUT,
                &format!("/v1/sandboxes/{}/ports/{}", part(name)?, part(port)?),
                NONE,
                Some(body),
            )
            .await
    }

    /// Create a persistent snapshot.
    ///
    /// A snapshot of a running sandbox includes memory. Stored snapshots can be restored on other nodes.
    ///
    /// Needs the `snapshots:manage` permission.
    pub async fn save_snapshot(&self, name: &str) -> Result<Snapshot> {
        self.0
            .send(
                Method::POST,
                &format!("/v1/sandboxes/{}/snapshots", part(name)?),
                NONE,
                NONE,
            )
            .await
    }

    /// Start or resume a sandbox.
    ///
    /// A sleeping sandbox resumes with memory. A stopped sandbox boots from disk.
    ///
    /// Needs the `sandboxes:use` permission.
    pub async fn start_sandbox(&self, name: &str) -> Result<Sandbox> {
        self.0
            .send(
                Method::POST,
                &format!("/v1/sandboxes/{}/start", part(name)?),
                NONE,
                NONE,
            )
            .await
    }

    /// Shut down a sandbox and keep its disk.
    ///
    /// Stopping releases memory and disables automatic wake. The disk is retained until deletion.
    ///
    /// Needs the `sandboxes:use` permission.
    pub async fn stop_sandbox(&self, name: &str) -> Result<Sandbox> {
        self.0
            .send(Method::POST, &format!("/v1/sandboxes/{}/stop", part(name)?), NONE, NONE)
            .await
    }
}

/// Query parameters of [`Control::list_sandboxes`].
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct ListSandboxesQuery {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<u64>,
}

/// Query parameters of [`Control::sandbox_metrics`].
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct SandboxMetricsQuery {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metrics: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub names: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AbuseHold {
    pub id: String,
    pub reason: String,
    pub review_required: bool,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Create {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub egress: Option<Egress>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub environment: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_snapshot: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub idle_timeout: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Egress {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cidrs: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub domains: Option<Vec<String>>,
    pub mode: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Exposure {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<Kind>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Fork {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub names: Option<Vec<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Health {
    #[serde(rename = "healthy")]
    Healthy,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "lost")]
    Lost,
    #[serde(rename = "unreachable")]
    Unreachable,
    /// A value this version of the SDK does not know.
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Kind {
    #[serde(rename = "https")]
    Https,
    #[serde(rename = "raw")]
    Raw,
    /// A value this version of the SDK does not know.
    #[serde(other)]
    Unknown,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Node {
    pub expires_at: u64,
    pub token: String,
    pub url: String,
}

impl fmt::Debug for Node {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Node")
            .field("expires_at", &self.expires_at)
            .field("token", &"[hidden]")
            .field("url", &self.url)
            .finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Operation {
    #[serde(rename = "create")]
    Create,
    #[serde(rename = "configure")]
    Configure,
    #[serde(rename = "start")]
    Start,
    #[serde(rename = "stop")]
    Stop,
    #[serde(rename = "move")]
    Move,
    #[serde(rename = "archive")]
    Archive,
    #[serde(rename = "restore")]
    Restore,
    #[serde(rename = "recover")]
    Recover,
    #[serde(rename = "delete")]
    Delete,
    #[serde(rename = "expire")]
    Expire,
    /// A value this version of the SDK does not know.
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode")]
#[non_exhaustive]
pub enum Policy {
    #[serde(rename = "open")]
    Open,
    #[serde(rename = "deny")]
    Deny,
    #[serde(rename = "allow")]
    Allow {
        #[serde(default)]
        cidrs: Vec<String>,
        #[serde(default)]
        domains: Vec<String>,
    },
    /// A value this version of the SDK does not know.
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
#[non_exhaustive]
pub enum Port {
    #[serde(rename = "https")]
    Https { port: u16, url: String },
    #[serde(rename = "raw")]
    Raw {
        address: String,
        port: u16,
        public_port: u16,
    },
    /// A value this version of the SDK does not know.
    #[serde(other)]
    Unknown,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Sandbox {
    pub abuse_hold: Option<AbuseHold>,
    pub archived: bool,
    pub created_at: String,
    pub delete_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub desktop_url: Option<String>,
    pub egress: Policy,
    pub environment: String,
    pub environment_outdated: bool,
    pub health: Health,
    pub host: String,
    pub id: String,
    pub idle_timeout: u32,
    pub inactive_since: Option<String>,
    pub memory_mib: u32,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node: Option<Node>,
    pub operation: Option<Operation>,
    pub operation_id: Option<String>,
    pub ports: Vec<Port>,
    pub revision: i64,
    pub size: u32,
    pub spend_cap_micros: Option<i64>,
    pub ssh: Ssh,
    pub state: State,
    pub stopped_for: Option<String>,
    pub unit_hour_micros: i64,
    pub url_token: Option<String>,
    pub vcpus: u32,
}

impl fmt::Debug for Sandbox {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sandbox")
            .field("abuse_hold", &self.abuse_hold)
            .field("archived", &self.archived)
            .field("created_at", &self.created_at)
            .field("delete_at", &self.delete_at)
            .field("desktop_url", &self.desktop_url)
            .field("egress", &self.egress)
            .field("environment", &self.environment)
            .field("environment_outdated", &self.environment_outdated)
            .field("health", &self.health)
            .field("host", &self.host)
            .field("id", &self.id)
            .field("idle_timeout", &self.idle_timeout)
            .field("inactive_since", &self.inactive_since)
            .field("memory_mib", &self.memory_mib)
            .field("name", &self.name)
            .field("node", &self.node)
            .field("operation", &self.operation)
            .field("operation_id", &self.operation_id)
            .field("ports", &self.ports)
            .field("revision", &self.revision)
            .field("size", &self.size)
            .field("spend_cap_micros", &self.spend_cap_micros)
            .field("ssh", &self.ssh)
            .field("state", &self.state)
            .field("stopped_for", &self.stopped_for)
            .field("unit_hour_micros", &self.unit_hour_micros)
            .field("url_token", &"[hidden]")
            .field("vcpus", &self.vcpus)
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SandboxMetrics {
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connections: Option<Vec<Traffic>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpu_percent: Option<Vec<Option<f64>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disk_read_bytes_per_sec: Option<Vec<Option<u64>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disk_write_bytes_per_sec: Option<Vec<Option<u64>>>,
    pub end: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_used_mib: Option<Vec<Option<u64>>>,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub net_in_bytes_per_sec: Option<Vec<Option<u64>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub net_out_bytes_per_sec: Option<Vec<Option<u64>>>,
    pub range: String,
    pub start: u64,
    pub step: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Sandboxes {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
    pub sandboxes: Vec<Sandbox>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Ssh {
    pub host: String,
    pub host_keys: Vec<String>,
    pub port: u16,
    pub user: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum State {
    #[serde(rename = "running")]
    Running,
    #[serde(rename = "sleeping")]
    Sleeping,
    #[serde(rename = "stopped")]
    Stopped,
    /// A value this version of the SDK does not know.
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Traffic {
    pub bytes_received: Vec<u64>,
    pub bytes_sent: Vec<u64>,
    pub id: String,
    pub name: String,
    pub refused: Vec<u64>,
    pub requests: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Update {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub idle_timeout: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub restart: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u32>,
    /// `None` keeps the current value, and `Some(None)` clears it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spend_cap_micros: Option<Option<i64>>,
}
