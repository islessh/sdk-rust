// Generated from the HTTP contract by scripts/generate.py. Do not edit.

//! Snapshots.

use reqwest::Method;
use serde::{Deserialize, Serialize};

use super::Control;
use crate::error::Result;
use crate::transport::{NONE, part};

impl Control {
    /// List persistent snapshots.
    ///
    /// Needs the `snapshots:read` permission.
    pub async fn list_snapshots(&self) -> Result<Snapshots> {
        self.0.send(Method::GET, "/v1/snapshots", NONE, NONE).await
    }

    /// Delete a snapshot.
    ///
    /// Needs the `snapshots:manage` permission.
    pub async fn delete_snapshot(&self, id: &str) -> Result<()> {
        self.0
            .send_empty(Method::DELETE, &format!("/v1/snapshots/{}", part(id)?), NONE, NONE)
            .await
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Snapshot {
    pub billed_bytes: Option<i64>,
    pub created_at: String,
    pub id: String,
    pub size: i32,
    pub source: String,
    pub stored: bool,
    pub stored_bytes: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Snapshots {
    pub snapshots: Vec<Snapshot>,
}
