// Generated from the HTTP contract by scripts/generate.py. Do not edit.

//! Device logins.

use std::fmt;

use reqwest::Method;
use serde::{Deserialize, Serialize};

use super::Control;
use crate::error::Result;
use crate::transport::{NONE, part};

impl Control {
    /// Request a device code.
    pub async fn begin_login(&self, body: &LoginRequest) -> Result<LoginChallenge> {
        self.0.send(Method::POST, "/v1/cli-logins", NONE, Some(body)).await
    }

    /// Exchange an approved device code for a key.
    ///
    /// Wait at least the interval returned by the device challenge between polls.
    pub async fn poll_login(&self, body: &LoginPoll) -> Result<LoginSession> {
        self.0
            .send(Method::POST, "/v1/cli-logins/token", NONE, Some(body))
            .await
    }

    /// Inspect a device login request.
    ///
    /// Needs the `Dashboard member` permission.
    pub async fn login_prompt(&self, user_code: &str) -> Result<LoginPrompt> {
        self.0
            .send(Method::GET, &format!("/v1/cli-logins/{}", part(user_code)?), NONE, NONE)
            .await
    }

    /// Authorize a device.
    ///
    /// Needs the `keys:manage` permission.
    pub async fn approve_login(&self, user_code: &str) -> Result<()> {
        self.0
            .send_empty(
                Method::POST,
                &format!("/v1/cli-logins/{}/approve", part(user_code)?),
                NONE,
                NONE,
            )
            .await
    }

    /// Reject a device.
    ///
    /// Needs the `Dashboard member` permission.
    pub async fn deny_login(&self, user_code: &str) -> Result<()> {
        self.0
            .send_empty(
                Method::POST,
                &format!("/v1/cli-logins/{}/deny", part(user_code)?),
                NONE,
                NONE,
            )
            .await
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct LoginChallenge {
    pub device_code: String,
    pub expires_in: u32,
    pub interval: u32,
    pub user_code: String,
    pub verification_uri: String,
    pub verification_uri_complete: String,
}

impl fmt::Debug for LoginChallenge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LoginChallenge")
            .field("device_code", &"[hidden]")
            .field("expires_in", &self.expires_in)
            .field("interval", &self.interval)
            .field("user_code", &self.user_code)
            .field("verification_uri", &self.verification_uri)
            .field("verification_uri_complete", &self.verification_uri_complete)
            .finish()
    }
}

#[derive(Clone, PartialEq, Default, Serialize)]
pub struct LoginPoll {
    pub device_code: String,
}

impl fmt::Debug for LoginPoll {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LoginPoll").field("device_code", &"[hidden]").finish()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct LoginPrompt {
    pub created_at: String,
    pub expires_at: String,
    pub key_expires_at: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct LoginRequest {
    pub name: String,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct LoginSession {
    pub key: String,
    pub org: String,
}

impl fmt::Debug for LoginSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LoginSession")
            .field("key", &"[hidden]")
            .field("org", &self.org)
            .finish()
    }
}
