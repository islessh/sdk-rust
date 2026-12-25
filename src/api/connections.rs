// Generated from the HTTP contract by scripts/generate.py. Do not edit.

//! Connections and the ways to make them.

use std::collections::BTreeMap;
use std::fmt;

use reqwest::Method;
use serde::{Deserialize, Serialize};

use super::Control;
use crate::error::Result;
use crate::transport::{NONE, part};

impl Control {
    /// List provider presets.
    ///
    /// Needs the `connections:read` permission.
    pub async fn connection_presets(&self) -> Result<Presets> {
        self.0.send(Method::GET, "/v1/connection-presets", NONE, NONE).await
    }

    /// List connections.
    ///
    /// Needs the `connections:read` permission.
    pub async fn list_connections(&self) -> Result<Connections> {
        self.0.send(Method::GET, "/v1/connections", NONE, NONE).await
    }

    /// Create a connection.
    ///
    /// Needs the `connections:manage` permission.
    pub async fn create_connection(&self, body: &NewConnection) -> Result<ConnectionInfo> {
        self.0.send(Method::POST, "/v1/connections", NONE, Some(body)).await
    }

    /// Delete a connection.
    ///
    /// Needs the `connections:manage` permission.
    pub async fn delete_connection(&self, connection: &str) -> Result<()> {
        self.0
            .send_empty(
                Method::DELETE,
                &format!("/v1/connections/{}", part(connection)?),
                NONE,
                NONE,
            )
            .await
    }

    /// Inspect a connection.
    ///
    /// Needs the `connections:read` permission.
    pub async fn get_connection(&self, connection: &str) -> Result<ConnectionInfo> {
        self.0
            .send(
                Method::GET,
                &format!("/v1/connections/{}", part(connection)?),
                NONE,
                NONE,
            )
            .await
    }

    /// Change a connection or rotate a credential.
    ///
    /// Needs the `connections:manage` permission.
    pub async fn update_connection(&self, connection: &str, body: &ConnectionUpdate) -> Result<ConnectionInfo> {
        self.0
            .send(
                Method::PATCH,
                &format!("/v1/connections/{}", part(connection)?),
                NONE,
                Some(body),
            )
            .await
    }

    /// List repositories available to GitHub.
    ///
    /// Needs the `connections:manage` permission.
    pub async fn list_repositories(&self, connection: &str) -> Result<Repositories> {
        self.0
            .send(
                Method::GET,
                &format!("/v1/connections/{}/repositories", part(connection)?),
                NONE,
                NONE,
            )
            .await
    }

    /// Begin a GitHub installation.
    ///
    /// Needs the `connections:manage` permission.
    pub async fn github_install(&self, query: &GithubInstallQuery) -> Result<GithubInstall> {
        self.0.send(Method::GET, "/v1/github/install", Some(query), NONE).await
    }

    /// Complete a GitHub installation.
    ///
    /// Needs the `connections:manage` permission.
    pub async fn finish_github_install(&self, body: &GithubCallback) -> Result<ConnectionInfo> {
        self.0.send(Method::POST, "/v1/github/install", NONE, Some(body)).await
    }

    /// List supported sign-in providers.
    ///
    /// Needs the `connections:read` permission.
    pub async fn list_sign_ins(&self) -> Result<Providers> {
        self.0.send(Method::GET, "/v1/sign-ins", NONE, NONE).await
    }

    /// Begin a provider sign-in.
    ///
    /// Needs the `connections:manage` permission.
    pub async fn start_sign_in(&self, body: &StartSignIn) -> Result<SignInSession> {
        self.0.send(Method::POST, "/v1/sign-ins", NONE, Some(body)).await
    }

    /// Cancel a provider sign-in.
    ///
    /// Needs the `connections:manage` permission.
    pub async fn cancel_sign_in(&self, id: &str) -> Result<()> {
        self.0
            .send_empty(Method::DELETE, &format!("/v1/sign-ins/{}", part(id)?), NONE, NONE)
            .await
    }

    /// Poll or complete a provider sign-in.
    ///
    /// Needs the `connections:manage` permission.
    pub async fn finish_sign_in(&self, id: &str, body: &FinishSignIn) -> Result<SignInResult> {
        self.0
            .send(Method::POST, &format!("/v1/sign-ins/{}", part(id)?), NONE, Some(body))
            .await
    }
}

/// Query parameters of [`Control::github_install`].
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct GithubInstallQuery {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ConnectionInfo {
    pub agents: Vec<String>,
    pub blocked: bool,
    pub created_at: String,
    pub environments: Vec<String>,
    pub expires_at: Option<String>,
    pub format: String,
    pub github: Option<GithubAccess>,
    pub header: String,
    pub hosts: Vec<String>,
    pub id: String,
    pub mcp: Option<String>,
    pub name: String,
    pub needs_sign_in: bool,
    pub preset: String,
    pub sign_in: Option<String>,
    pub status: String,
    pub updated_at: String,
    pub url: String,
    pub variables: BTreeMap<String, String>,
}

#[derive(Clone, PartialEq, Default, Serialize)]
pub struct ConnectionUpdate {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permissions: Option<BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repositories: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secret: Option<String>,
}

impl fmt::Debug for ConnectionUpdate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConnectionUpdate")
            .field("blocked", &self.blocked)
            .field("permissions", &self.permissions)
            .field("repositories", &self.repositories)
            .field("secret", &"[hidden]")
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Connections {
    pub connections: Vec<ConnectionInfo>,
}

#[derive(Clone, PartialEq, Default, Serialize)]
pub struct FinishSignIn {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
}

impl fmt::Debug for FinishSignIn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FinishSignIn").field("token", &"[hidden]").finish()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct GithubAccess {
    pub account: String,
    pub admin: bool,
    pub installation_id: u64,
    pub permissions: BTreeMap<String, String>,
    pub repositories: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct GithubCallback {
    pub code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub installation_id: Option<u64>,
    pub state: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct GithubInstall {
    pub expires_at: String,
    pub state: String,
    pub url: String,
}

#[derive(Clone, PartialEq, Default, Serialize)]
pub struct NewConnection {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub header: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hosts: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mcp: Option<String>,
    pub name: String,
    pub preset: String,
    pub secret: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variables: Option<BTreeMap<String, String>>,
}

impl fmt::Debug for NewConnection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NewConnection")
            .field("format", &self.format)
            .field("header", &self.header)
            .field("hosts", &self.hosts)
            .field("mcp", &self.mcp)
            .field("name", &self.name)
            .field("preset", &self.preset)
            .field("secret", &"[hidden]")
            .field("variables", &self.variables)
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PresetInfo {
    pub format: String,
    pub header: String,
    pub hosts: Vec<String>,
    pub name: String,
    pub sign_in: Option<String>,
    pub variables: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Presets {
    pub presets: Vec<PresetInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Provider {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    pub flow: String,
    pub hosts: Vec<String>,
    pub name: String,
    pub preset: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Providers {
    pub sign_ins: Vec<Provider>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Repositories {
    pub repositories: Vec<Repository>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Repository {
    pub access: String,
    pub name: String,
    pub private: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SignInResult {
    SignInSession(Box<SignInSession>),
    ConnectionInfo(Box<ConnectionInfo>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SignInSession {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    pub connection: String,
    pub expires_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flow: Option<String>,
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interval: Option<u64>,
    pub provider: String,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct StartSignIn {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection: Option<String>,
    pub provider: String,
}
