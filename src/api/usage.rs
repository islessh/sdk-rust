// Generated from the HTTP contract by scripts/generate.py. Do not edit.

//! Usage and metrics.

use std::collections::BTreeMap;

use reqwest::Method;
use serde::{Deserialize, Serialize};

use super::Control;
use super::billing::Prices;
use crate::error::Result;
use crate::transport::NONE;

impl Control {
    /// Fetch organization metrics.
    ///
    /// Needs the `sandboxes:read` permission.
    pub async fn metrics(&self, query: &MetricsQuery) -> Result<Metrics> {
        self.0.send(Method::GET, "/v1/metrics", Some(query), NONE).await
    }

    /// Inspect usage and limits.
    ///
    /// Needs the `usage:read, sandboxes:read or snapshots:read` permission.
    pub async fn usage(&self) -> Result<Usage> {
        self.0.send(Method::GET, "/v1/usage", NONE, NONE).await
    }

    /// Estimate usage costs by day.
    ///
    /// Calendar days follow the requested time zone. Each UTC hour belongs to the date on which it starts. Isles measures the highest total snapshot storage held at once by the organization in each hour, including the current hour so far. The free allowance applies separately to each hourly peak.
    ///
    /// The `snapshot_bytes` and `snapshots.bytes` fields average those peaks before the allowance. The byte-second fields sum the peaks in bytes multiplied by 3,600. Storage before the switch to hourly peaks remains prorated by duration. Restricted keys only see permitted snapshots. Estimates use current prices. Use the ledger for settled charges. Monetary amounts in micros are millionths of a US dollar.
    ///
    /// Needs the `usage:read` permission.
    pub async fn daily_usage(&self, query: &DailyUsageQuery) -> Result<DailyUsage> {
        self.0.send(Method::GET, "/v1/usage/days", Some(query), NONE).await
    }
}

/// Query parameters of [`Control::metrics`].
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct MetricsQuery {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metrics: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub names: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<String>,
}

/// Query parameters of [`Control::daily_usage`].
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct DailyUsageQuery {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub days: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tz: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct DailyUsage {
    pub compute: UsageCompute,
    pub cost: String,
    pub cost_micros: i64,
    pub days: Vec<UsageDay>,
    pub estimate: bool,
    pub from: String,
    pub prices: Prices,
    pub sandboxes: Vec<Runtime>,
    pub snapshots: UsageStorage,
    pub time_zone: String,
    pub to: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Metrics {
    pub end: u64,
    pub range: String,
    pub sandboxes: BTreeMap<String, Samples>,
    pub start: u64,
    pub step: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Runtime {
    pub cost_micros: i64,
    pub id: String,
    pub name: String,
    pub removed: bool,
    pub seconds: u64,
    pub size: i32,
    pub unit_seconds: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Samples {
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpu_percent: Option<Vec<Option<f64>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disk_read_bytes_per_sec: Option<Vec<Option<u64>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disk_write_bytes_per_sec: Option<Vec<Option<u64>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_used_mib: Option<Vec<Option<u64>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub net_in_bytes_per_sec: Option<Vec<Option<u64>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub net_out_bytes_per_sec: Option<Vec<Option<u64>>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SnapshotsCompute {
    pub count: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<i64>,
    pub units: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub units_limit: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SnapshotsStorage {
    pub count: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<i64>,
    pub stored_bytes: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stored_bytes_limit: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Usage {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sandboxes: Option<SnapshotsCompute>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshots: Option<SnapshotsStorage>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct UsageCompute {
    pub cost: String,
    pub cost_micros: i64,
    pub seconds: u64,
    pub unit_seconds: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct UsageDay {
    pub compute_cost_micros: i64,
    pub cost_micros: i64,
    pub date: String,
    pub other_unit_seconds: u64,
    pub sandboxes: BTreeMap<String, u64>,
    pub snapshot_byte_seconds: u64,
    pub snapshot_bytes: u64,
    pub snapshot_cost_micros: i64,
    pub start: String,
    pub unit_seconds: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct UsageStorage {
    pub byte_seconds: u64,
    pub bytes: u64,
    pub cost: String,
    pub cost_micros: i64,
}
