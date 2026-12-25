// Generated from the HTTP contract by scripts/generate.py. Do not edit.

//! Environments and their variables.

use std::collections::BTreeMap;
use std::fmt;

use reqwest::Method;
use serde::{Deserialize, Serialize};

use super::Control;
use super::agents::{AgentInfo, AgentSetup, Agents};
use super::connections::{ConnectionInfo, Connections};
use crate::error::Result;
use crate::transport::{NONE, part};

impl Control {
    /// List environments.
    ///
    /// Needs the `environments:read` permission.
    pub async fn list_environments(&self) -> Result<Environments> {
        self.0.send(Method::GET, "/v1/environments", NONE, NONE).await
    }

    /// Delete an unused environment.
    ///
    /// Needs the `environments:manage` permission.
    pub async fn delete_environment(&self, environment: &str) -> Result<()> {
        self.0
            .send_empty(
                Method::DELETE,
                &format!("/v1/environments/{}", part(environment)?),
                NONE,
                NONE,
            )
            .await
    }

    /// Inspect an environment.
    ///
    /// Needs the `environments:read` permission.
    pub async fn get_environment(&self, environment: &str) -> Result<Environment> {
        self.0
            .send(
                Method::GET,
                &format!("/v1/environments/{}", part(environment)?),
                NONE,
                NONE,
            )
            .await
    }

    /// Rename an environment.
    ///
    /// Needs the `environments:manage` permission.
    pub async fn rename_environment(&self, environment: &str, body: &RenameEnvironment) -> Result<Environment> {
        self.0
            .send(
                Method::PATCH,
                &format!("/v1/environments/{}", part(environment)?),
                NONE,
                Some(body),
            )
            .await
    }

    /// Create, copy or describe an environment.
    ///
    /// Needs the `environments:manage` permission.
    pub async fn set_environment(&self, environment: &str, body: &Describe) -> Result<Environment> {
        self.0
            .send(
                Method::PUT,
                &format!("/v1/environments/{}", part(environment)?),
                NONE,
                Some(body),
            )
            .await
    }

    /// List an environment's agents.
    ///
    /// Needs the `environments:read and connections:read` permission.
    pub async fn environment_agents(&self, environment: &str) -> Result<Agents> {
        self.0
            .send(
                Method::GET,
                &format!("/v1/environments/{}/agents", part(environment)?),
                NONE,
                NONE,
            )
            .await
    }

    /// Turn off an agent in an environment.
    ///
    /// Needs the `environments:manage` permission.
    pub async fn clear_environment_agent(&self, environment: &str, agent: &str) -> Result<()> {
        self.0
            .send_empty(
                Method::DELETE,
                &format!("/v1/environments/{}/agents/{}", part(environment)?, part(agent)?),
                NONE,
                NONE,
            )
            .await
    }

    /// Turn on an agent in an environment.
    ///
    /// Needs the `environments:manage and connections:use` permission.
    pub async fn set_environment_agent(&self, environment: &str, agent: &str, body: &AgentSetup) -> Result<AgentInfo> {
        self.0
            .send(
                Method::PUT,
                &format!("/v1/environments/{}/agents/{}", part(environment)?, part(agent)?),
                NONE,
                Some(body),
            )
            .await
    }

    /// List attached connections.
    ///
    /// Needs the `environments:read and connections:read` permission.
    pub async fn environment_connections(&self, environment: &str) -> Result<Connections> {
        self.0
            .send(
                Method::GET,
                &format!("/v1/environments/{}/connections", part(environment)?),
                NONE,
                NONE,
            )
            .await
    }

    /// Detach a connection.
    ///
    /// Needs the `environments:manage` permission.
    pub async fn detach_connection(&self, environment: &str, connection: &str) -> Result<()> {
        self.0
            .send_empty(
                Method::DELETE,
                &format!(
                    "/v1/environments/{}/connections/{}",
                    part(environment)?,
                    part(connection)?
                ),
                NONE,
                NONE,
            )
            .await
    }

    /// Attach a connection.
    ///
    /// Needs the `environments:manage and connections:use` permission.
    pub async fn attach_connection(&self, environment: &str, connection: &str) -> Result<ConnectionInfo> {
        self.0
            .send(
                Method::PUT,
                &format!(
                    "/v1/environments/{}/connections/{}",
                    part(environment)?,
                    part(connection)?
                ),
                NONE,
                NONE,
            )
            .await
    }

    /// Compare two revisions.
    ///
    /// Needs the `environments:read` permission.
    pub async fn environment_diff(&self, environment: &str, query: &EnvironmentDiffQuery) -> Result<Diff> {
        self.0
            .send(
                Method::GET,
                &format!("/v1/environments/{}/diff", part(environment)?),
                Some(query),
                NONE,
            )
            .await
    }

    /// Read environment variables.
    ///
    /// Needs the `environments:read` permission.
    pub async fn environment_variables(&self, environment: &str) -> Result<Variables> {
        self.0
            .send(
                Method::GET,
                &format!("/v1/environments/{}/env", part(environment)?),
                NONE,
                NONE,
            )
            .await
    }

    /// Replace environment variables.
    ///
    /// Needs the `environments:manage` permission.
    pub async fn replace_environment_variables(&self, environment: &str, body: &Replace) -> Result<Variables> {
        self.0
            .send(
                Method::PUT,
                &format!("/v1/environments/{}/env", part(environment)?),
                NONE,
                Some(body),
            )
            .await
    }

    /// Remove a variable or secret.
    ///
    /// Needs the `environments:manage` permission.
    pub async fn delete_environment_variable(&self, environment: &str, variable: &str) -> Result<()> {
        self.0
            .send_empty(
                Method::DELETE,
                &format!("/v1/environments/{}/env/{}", part(environment)?, part(variable)?),
                NONE,
                NONE,
            )
            .await
    }

    /// Write a variable or secret.
    ///
    /// Needs the `environments:manage` permission.
    pub async fn set_environment_variable(
        &self,
        environment: &str,
        variable: &str,
        body: &ValueInput,
    ) -> Result<Variable> {
        self.0
            .send(
                Method::PUT,
                &format!("/v1/environments/{}/env/{}", part(environment)?, part(variable)?),
                NONE,
                Some(body),
            )
            .await
    }

    /// Remove an environment's own GitHub repositories.
    ///
    /// Needs the `environments:manage` permission.
    pub async fn clear_environment_github(&self, environment: &str) -> Result<()> {
        self.0
            .send_empty(
                Method::DELETE,
                &format!("/v1/environments/{}/github", part(environment)?),
                NONE,
                NONE,
            )
            .await
    }

    /// Show an environment's GitHub repositories.
    ///
    /// Needs the `environments:read and connections:read` permission.
    pub async fn environment_github(&self, environment: &str) -> Result<EnvironmentGithub> {
        self.0
            .send(
                Method::GET,
                &format!("/v1/environments/{}/github", part(environment)?),
                NONE,
                NONE,
            )
            .await
    }

    /// Choose an environment's GitHub repositories.
    ///
    /// Needs the `environments:manage and connections:manage` permission.
    pub async fn set_environment_github(&self, environment: &str, body: &GithubSetup) -> Result<EnvironmentGithub> {
        self.0
            .send(
                Method::PUT,
                &format!("/v1/environments/{}/github", part(environment)?),
                NONE,
                Some(body),
            )
            .await
    }

    /// List environment revisions.
    ///
    /// Needs the `environments:read` permission.
    pub async fn environment_versions(&self, environment: &str, query: &EnvironmentVersionsQuery) -> Result<Revisions> {
        self.0
            .send(
                Method::GET,
                &format!("/v1/environments/{}/versions", part(environment)?),
                Some(query),
                NONE,
            )
            .await
    }
}

/// Query parameters of [`Control::environment_diff`].
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct EnvironmentDiffQuery {
    pub from: i32,
    pub to: i32,
}

/// Query parameters of [`Control::environment_versions`].
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct EnvironmentVersionsQuery {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Describe {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub copy_from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Diff {
    pub added: Vec<Field>,
    pub changed: Vec<Field>,
    pub from: i32,
    pub removed: Vec<Field>,
    pub to: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Edit {
    pub change: String,
    pub kind: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Environment {
    pub created_at: Option<String>,
    pub description: String,
    pub entries: i64,
    pub name: String,
    pub sandboxes: i64,
    pub updated_at: Option<String>,
    pub version: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct EnvironmentGithub {
    pub own: Option<GithubGrant>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Environments {
    pub environments: Vec<Environment>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Field {
    pub kind: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct GithubGrant {
    pub account: String,
    pub permissions: BTreeMap<String, String>,
    pub repositories: Vec<String>,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct GithubSetup {
    pub connection: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permissions: Option<BTreeMap<String, String>>,
    pub repositories: Vec<String>,
}

#[derive(Clone, PartialEq, Serialize)]
pub struct NamedInput {
    pub kind: VariableKind,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

impl fmt::Debug for NamedInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NamedInput")
            .field("kind", &self.kind)
            .field("name", &self.name)
            .field("value", &"[hidden]")
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct RenameEnvironment {
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Replace {
    pub env: Vec<NamedInput>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Revision {
    pub changes: Vec<Edit>,
    pub created_at: String,
    pub created_by: Option<String>,
    pub version: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Revisions {
    pub next_before: Option<i32>,
    pub version: i32,
    pub versions: Vec<Revision>,
}

#[derive(Clone, PartialEq, Serialize)]
pub struct ValueInput {
    pub kind: VariableKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

impl fmt::Debug for ValueInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ValueInput")
            .field("kind", &self.kind)
            .field("value", &"[hidden]")
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Variable {
    pub created_at: String,
    pub kind: VariableKind,
    pub name: String,
    pub updated_at: String,
    pub value: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum VariableKind {
    #[serde(rename = "secret")]
    Secret,
    #[serde(rename = "variable")]
    Variable,
    /// A value this version of the SDK does not know.
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Variables {
    pub env: Vec<Variable>,
}
