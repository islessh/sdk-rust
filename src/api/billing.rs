// Generated from the HTTP contract by scripts/generate.py. Do not edit.

//! Billing.

use reqwest::Method;
use serde::{Deserialize, Serialize};

use super::Control;
use crate::error::Result;
use crate::transport::NONE;

impl Control {
    /// Read balance and billing policy.
    ///
    /// Needs the `billing:read` permission.
    pub async fn billing(&self) -> Result<Billing> {
        self.0.send(Method::GET, "/v1/billing", NONE, NONE).await
    }

    /// Change billing preferences.
    ///
    /// Needs the `billing:manage` permission.
    pub async fn update_billing(&self, body: &BillingUpdate) -> Result<Billing> {
        self.0.send(Method::PATCH, "/v1/billing", NONE, Some(body)).await
    }

    /// List account ledger entries.
    ///
    /// Needs the `billing:read` permission.
    pub async fn ledger(&self, query: &LedgerQuery) -> Result<Ledger> {
        self.0.send(Method::GET, "/v1/billing/ledger", Some(query), NONE).await
    }
}

/// Query parameters of [`Control::ledger`].
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct LedgerQuery {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct AutoTopUp {
    pub amount_micros: i64,
    pub below_micros: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Billing {
    pub auto_top_up: Funding,
    pub balance: String,
    pub balance_micros: i64,
    pub burn: Burn,
    pub card_credit_micros: i64,
    pub card_on_file: bool,
    pub currency: String,
    pub delete_at: Option<String>,
    pub deleted_at: Option<String>,
    pub depleted_at: Option<String>,
    pub first_paid_at: Option<String>,
    pub limits: Limits,
    pub metered_to: String,
    pub paid_in_micros: i64,
    pub prices: Prices,
    pub recovered_at: Option<String>,
    pub runs_out_at: Option<String>,
    pub spend: Spend,
    pub stop_at: Option<String>,
    pub stopped_at: Option<String>,
    pub tier: Option<CurrentTier>,
    pub tiers: Vec<Tier>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct BillingUpdate {
    /// `None` keeps the current value, and `Some(None)` clears it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_top_up: Option<Option<AutoTopUp>>,
    /// `None` keeps the current value, and `Some(None)` clears it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spend_cap_micros: Option<Option<i64>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Budget {
    pub cap_micros: i64,
    pub name: String,
    pub spent_micros: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Burn {
    pub compute_micros_per_hour: i64,
    pub micros_per_hour: i64,
    pub storage_micros_per_hour: i64,
    pub units: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CurrentTier {
    pub max_units: i32,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Funding {
    pub amount_micros: Option<i64>,
    pub below_micros: Option<i64>,
    pub due: bool,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Ledger {
    pub entries: Vec<LedgerEntry>,
    pub next_before: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct LedgerEntry {
    pub amount: String,
    pub amount_micros: i64,
    pub at: String,
    pub detail: serde_json::Value,
    pub id: i64,
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Limits {
    pub units: Units,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Prices {
    pub currency: String,
    pub snapshot_free_bytes: i64,
    pub snapshot_gib_month: String,
    pub snapshot_gib_month_micros: i64,
    pub snapshot_month_seconds: i32,
    pub unit_hour: String,
    pub unit_hour_micros: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Spend {
    pub cap_micros: Option<i64>,
    pub cap_reached: bool,
    pub month: String,
    pub sandboxes: Vec<Budget>,
    pub spent: String,
    pub spent_micros: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Tier {
    pub max_units: i32,
    pub min_days: i32,
    pub min_paid_micros: i64,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Units {
    pub count: i64,
    pub limit: Option<i32>,
    pub set_by_staff: bool,
}
