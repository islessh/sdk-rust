// Generated from the HTTP contract by scripts/generate.py. Do not edit.

//! API keys, SSH keys and the key in use.

use std::fmt;

use reqwest::Method;
use serde::{Deserialize, Serialize};

use super::Control;
use crate::error::Result;
use crate::transport::{NONE, part};

impl Control {
    /// List API keys.
    ///
    /// Needs the `keys:read` permission.
    pub async fn list_keys(&self) -> Result<Keys> {
        self.0.send(Method::GET, "/v1/keys", NONE, NONE).await
    }

    /// Issue an API key.
    ///
    /// Save the key when issued. It cannot be retrieved again.
    ///
    /// Needs the `keys:manage` permission.
    pub async fn create_key(&self, body: &NewKey) -> Result<IssuedKey> {
        self.0.send(Method::POST, "/v1/keys", NONE, Some(body)).await
    }

    /// Revoke an API key.
    ///
    /// Needs the `keys:manage` permission.
    pub async fn revoke_key(&self, id: &str) -> Result<()> {
        self.0
            .send_empty(Method::DELETE, &format!("/v1/keys/{}", part(id)?), NONE, NONE)
            .await
    }

    /// List SSH public keys.
    ///
    /// Needs the `keys:read` permission.
    pub async fn list_ssh_keys(&self) -> Result<SshKeys> {
        self.0.send(Method::GET, "/v1/ssh-keys", NONE, NONE).await
    }

    /// Register an SSH public key.
    ///
    /// A registered key grants access to all sandboxes in its organization.
    ///
    /// Needs the `keys:manage and sandboxes:use` permission.
    pub async fn register_ssh_key(&self, body: &NewSshKey) -> Result<SshKey> {
        self.0.send(Method::POST, "/v1/ssh-keys", NONE, Some(body)).await
    }

    /// Revoke an SSH public key.
    ///
    /// Needs the `keys:manage` permission.
    pub async fn remove_ssh_key(&self, id: &str) -> Result<()> {
        self.0
            .send_empty(Method::DELETE, &format!("/v1/ssh-keys/{}", part(id)?), NONE, NONE)
            .await
    }

    /// Inspect the caller and organization.
    ///
    /// Needs the `Authenticated` permission.
    pub async fn whoami(&self) -> Result<Identity> {
        self.0.send(Method::GET, "/v1/whoami", NONE, NONE).await
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Identity {
    pub key: Option<Key>,
    pub org: String,
    pub org_name: String,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct IssuedKey {
    pub created_at: String,
    pub environments: Option<Vec<String>>,
    pub expires_at: Option<String>,
    pub id: String,
    pub key: String,
    pub last_used_at: Option<String>,
    pub name: String,
    pub permissions: Vec<String>,
    pub prefix: String,
    pub sandboxes: Option<Vec<String>>,
}

impl fmt::Debug for IssuedKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IssuedKey")
            .field("created_at", &self.created_at)
            .field("environments", &self.environments)
            .field("expires_at", &self.expires_at)
            .field("id", &self.id)
            .field("key", &"[hidden]")
            .field("last_used_at", &self.last_used_at)
            .field("name", &self.name)
            .field("permissions", &self.permissions)
            .field("prefix", &self.prefix)
            .field("sandboxes", &self.sandboxes)
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Key {
    pub created_at: String,
    pub environments: Option<Vec<String>>,
    pub expires_at: Option<String>,
    pub id: String,
    pub last_used_at: Option<String>,
    pub name: String,
    pub permissions: Vec<String>,
    pub prefix: String,
    pub sandboxes: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Keys {
    pub keys: Vec<Key>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct NewKey {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub environments: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<String>,
    pub name: String,
    pub permissions: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sandboxes: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct NewSshKey {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub public_key: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SshKey {
    pub created_at: String,
    pub id: String,
    pub name: String,
    pub public_key: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SshKeys {
    pub keys: Vec<SshKey>,
}
