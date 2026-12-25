// Generated from the HTTP contract by scripts/generate.py. Do not edit.

//! Coding agents.

use reqwest::Method;
use serde::{Deserialize, Serialize};

use super::Control;
use crate::error::Result;
use crate::transport::{NONE, part};

impl Control {
    /// List agent configurations.
    ///
    /// Needs the `connections:read` permission.
    pub async fn list_agents(&self) -> Result<Agents> {
        self.0.send(Method::GET, "/v1/agents", NONE, NONE).await
    }

    /// Reset an agent.
    ///
    /// Needs the `environments:manage` permission.
    pub async fn clear_agent(&self, agent: &str) -> Result<()> {
        self.0
            .send_empty(Method::DELETE, &format!("/v1/agents/{}", part(agent)?), NONE, NONE)
            .await
    }

    /// Inspect an agent.
    ///
    /// Needs the `connections:read` permission.
    pub async fn get_agent(&self, agent: &str) -> Result<AgentInfo> {
        self.0
            .send(Method::GET, &format!("/v1/agents/{}", part(agent)?), NONE, NONE)
            .await
    }

    /// Configure an agent.
    ///
    /// Needs the `environments:manage and connections:use` permission.
    pub async fn configure_agent(&self, agent: &str, body: &AgentSetup) -> Result<AgentInfo> {
        self.0
            .send(Method::PUT, &format!("/v1/agents/{}", part(agent)?), NONE, Some(body))
            .await
    }

    /// Discover models for an agent.
    ///
    /// Needs the `connections:read` permission.
    pub async fn list_models(&self, agent: &str, query: &ListModelsQuery) -> Result<ModelList> {
        self.0
            .send(
                Method::GET,
                &format!("/v1/agents/{}/models", part(agent)?),
                Some(query),
                NONE,
            )
            .await
    }
}

/// Query parameters of [`Control::list_models`].
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct ListModelsQuery {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AgentInfo {
    pub accepts: Vec<AgentOption>,
    pub command: String,
    pub connection: Option<String>,
    pub model: Option<String>,
    pub name: String,
    pub ready: bool,
    pub sign_in_command: Option<String>,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AgentOption {
    pub connections: Vec<String>,
    pub default_model: Option<String>,
    pub files: Vec<String>,
    pub preset: String,
    pub sign_in: Option<String>,
    pub variables: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct AgentSetup {
    /// `None` keeps the current value, and `Some(None)` clears it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection: Option<Option<String>>,
    /// `None` keeps the current value, and `Some(None)` clears it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<Option<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Agents {
    pub agents: Vec<AgentInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ModelList {
    pub agent: String,
    pub connection: String,
    pub listed: bool,
    pub models: Vec<String>,
}
