use std::collections::VecDeque;
use std::fmt;
use std::time::Duration;

use futures_util::stream::{BoxStream, StreamExt, TryStreamExt, try_unfold};

use crate::api::{self, Control};
use crate::connections::{Agents, Connections};
use crate::env::{DEFAULT, Env, Environment};
use crate::error::{Error, Result};
use crate::sandbox::{CreateSandbox, Sandbox};
use crate::transport::Transport;

const API_URL: &str = "https://api.isles.sh";
const TIMEOUT: Duration = Duration::from_secs(120);
const PAGE: u64 = 100;

/// The time range of [metrics](Sandbox::metrics), up to now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum MetricsRange {
    #[default]
    Hour,
    Day,
    Week,
    Month,
}

impl MetricsRange {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Hour => "1h",
            Self::Day => "24h",
            Self::Week => "7d",
            Self::Month => "30d",
        }
    }
}

/// What to include in [metrics](Sandbox::metrics).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum MetricKind {
    Cpu,
    Memory,
    Net,
    Disk,
    /// Only for one sandbox.
    Connections,
}

impl MetricKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Cpu => "cpu",
            Self::Memory => "memory",
            Self::Net => "net",
            Self::Disk => "disk",
            Self::Connections => "connections",
        }
    }
}

/// What an API key allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Permission {
    SandboxesUse,
    ConnectionsUse,
    EnvironmentsUse,
    SandboxesManage,
    SandboxesRead,
    ConnectionsManage,
    ConnectionsRead,
    EnvironmentsManage,
    EnvironmentsRead,
    SnapshotsManage,
    SnapshotsRead,
    KeysManage,
    KeysRead,
    MembersManage,
    MembersRead,
    BillingManage,
    BillingRead,
    UsageRead,
    AuditRead,
}

impl Permission {
    /// The permission as the API names it, such as `sandboxes:use`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SandboxesUse => "sandboxes:use",
            Self::ConnectionsUse => "connections:use",
            Self::EnvironmentsUse => "environments:use",
            Self::SandboxesManage => "sandboxes:manage",
            Self::SandboxesRead => "sandboxes:read",
            Self::ConnectionsManage => "connections:manage",
            Self::ConnectionsRead => "connections:read",
            Self::EnvironmentsManage => "environments:manage",
            Self::EnvironmentsRead => "environments:read",
            Self::SnapshotsManage => "snapshots:manage",
            Self::SnapshotsRead => "snapshots:read",
            Self::KeysManage => "keys:manage",
            Self::KeysRead => "keys:read",
            Self::MembersManage => "members:manage",
            Self::MembersRead => "members:read",
            Self::BillingManage => "billing:manage",
            Self::BillingRead => "billing:read",
            Self::UsageRead => "usage:read",
            Self::AuditRead => "audit:read",
        }
    }
}

/// Settings for [`Isles::create_key`].
#[derive(Debug, Clone, Default)]
pub struct CreateKeyOptions {
    pub permissions: Vec<Permission>,
    /// Limit the key to the sandboxes with these names.
    pub sandboxes: Option<Vec<String>>,
    /// Limit the key to the environments with these names.
    pub environments: Option<Vec<String>>,
    /// A time in RFC 3339.
    pub expires_at: Option<String>,
}

/// A list as one query parameter, or none if it is empty.
pub(crate) fn joined<'a>(values: impl Iterator<Item = &'a str>) -> Option<String> {
    let joined = values.collect::<Vec<_>>().join(",");
    (!joined.is_empty()).then_some(joined)
}

fn variable(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// Settings for a client, from [`Isles::builder`].
#[derive(Clone, Default)]
#[must_use]
pub struct Options {
    api_key: Option<String>,
    api_url: Option<String>,
    timeout: Option<Duration>,
}

impl Options {
    /// The API key. Defaults to the `ISLES_API_KEY` environment variable.
    pub fn api_key(mut self, key: impl Into<String>) -> Self {
        self.api_key = Some(key.into());
        self
    }

    /// The API URL, which must be an https origin unless it is on this computer. Defaults to the `ISLES_API_URL`
    /// environment variable, then to `https://api.isles.sh`.
    pub fn api_url(mut self, url: impl Into<String>) -> Self {
        self.api_url = Some(url.into());
        self
    }

    /// The time limit of one request, 2 minutes by default. It does not apply to commands or file transfers.
    pub fn timeout(mut self, limit: Duration) -> Self {
        self.timeout = Some(limit);
        self
    }

    /// Make the client. Fails with the code `invalid` if the API URL is not safe to send a key to.
    pub fn build(self) -> Result<Isles> {
        let url = self.api_url.or_else(|| variable("ISLES_API_URL"));
        let key = self.api_key.or_else(|| variable("ISLES_API_KEY"));
        let transport = Transport::new(
            url.as_deref().unwrap_or(API_URL),
            key.filter(|key| !key.is_empty()),
            self.timeout.unwrap_or(TIMEOUT),
        )?;
        Ok(Isles(Control(transport)))
    }
}

impl fmt::Debug for Options {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Options")
            .field("api_url", &self.api_url)
            .field("timeout", &self.timeout)
            .finish_non_exhaustive()
    }
}

/// The isles API. Clones are cheap and share their HTTP connections.
///
/// ```no_run
/// # async fn example() -> isles::Result<()> {
/// let client = isles::Isles::new()?;
/// let sandbox = client.sandbox("demo").size(2).await?;
/// println!("{}", sandbox.exec(["uname", "-a"]).text().await?);
/// # Ok(())
/// # }
/// ```
#[derive(Clone)]
pub struct Isles(Control);

impl fmt::Debug for Isles {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Isles")
            .field("api_url", &self.transport().url())
            .finish_non_exhaustive()
    }
}

impl Isles {
    /// Make a client with the API key in the `ISLES_API_KEY` environment variable.
    pub fn new() -> Result<Self> {
        Self::builder().build()
    }

    /// Make a client with other settings.
    pub fn builder() -> Options {
        Options::default()
    }

    pub(crate) fn transport(&self) -> &Transport {
        &self.0.0
    }

    /// Every HTTP operation, as the API defines it.
    pub fn api(&self) -> &Control {
        &self.0
    }

    /// The running sandbox with this name. It is created if it does not exist, and started if it is stopped.
    ///
    /// Await it, after setting any options for its creation.
    pub fn sandbox(&self, name: impl Into<String>) -> CreateSandbox {
        CreateSandbox::new(self.clone(), Some(name.into()))
    }

    /// A new sandbox with a generated name. Await it, after setting any options.
    ///
    /// If it does not start, it is deleted. If that fails too, the error's message has its name.
    pub fn create(&self) -> CreateSandbox {
        CreateSandbox::new(self.clone(), None)
    }

    /// An existing sandbox, without starting it. Fails with `not_found` if it does not exist.
    pub async fn get(&self, name: &str) -> Result<Sandbox> {
        Ok(Sandbox::new(self.clone(), self.api().get_sandbox(name).await?))
    }

    /// All accessible sandboxes, in name order.
    pub async fn list(&self) -> Result<Vec<Sandbox>> {
        self.iterate().try_collect().await
    }

    /// All accessible sandboxes in name order, fetched a page at a time as the stream is read.
    pub fn iterate(&self) -> BoxStream<'static, Result<Sandbox>> {
        // The sandboxes left of a page, and the cursor of the next.
        let start = (self.clone(), VecDeque::new(), Some(None::<String>));
        let sandboxes = try_unfold(start, |(client, mut page, mut next)| async move {
            loop {
                if let Some(info) = page.pop_front() {
                    let sandbox = Sandbox::new(client.clone(), info);
                    return Ok(Some((sandbox, (client, page, next))));
                }
                let Some(after) = next else {
                    return Ok(None);
                };
                let query = api::ListSandboxesQuery {
                    after: after.clone(),
                    limit: Some(PAGE),
                };
                let fetched = client.api().list_sandboxes(&query).await?;
                if after.is_some() && fetched.next.is_some() && fetched.next <= after {
                    return Err(Error::new("invalid_response", "sandbox cursor did not advance"));
                }
                page = fetched.sandboxes.into();
                next = fetched.next.map(Some);
            }
        });
        sandboxes.boxed()
    }

    /// The variables and secrets of the default environment, for sandboxes created without naming one.
    pub fn env(&self) -> Env {
        self.environment(DEFAULT).env()
    }

    /// The environment with this name. This makes no request: [`Environment::create`] creates it.
    pub fn environment(&self, name: impl Into<String>) -> Environment {
        Environment::new(self.clone(), name.into())
    }

    pub async fn environments(&self) -> Result<Vec<api::Environment>> {
        Ok(self.api().list_environments().await?.environments)
    }

    /// Credentials that sandboxes use without holding the secret.
    pub fn connections(&self) -> Connections {
        Connections(self.clone())
    }

    /// The coding agents that sandboxes run.
    pub fn agents(&self) -> Agents {
        Agents(self.clone())
    }

    pub async fn snapshots(&self) -> Result<Vec<api::Snapshot>> {
        Ok(self.api().list_snapshots().await?.snapshots)
    }

    /// Remove a snapshot. Sandboxes created from it are not affected.
    pub async fn remove_snapshot(&self, id: &str) -> Result<()> {
        self.api().delete_snapshot(id).await
    }

    /// The organization's sandbox and snapshot counts and their limits.
    pub async fn usage(&self) -> Result<api::Usage> {
        self.api().usage().await
    }

    /// The organization's usage for each day of a range, both ends included.
    ///
    /// Dates are `YYYY-MM-DD`. Without `from`, the range is `days` days (default 30) ending at `to` (default today).
    /// `tz` is an IANA name that sets day boundaries, UTC by default. `top` is the number of most-used sandboxes
    /// listed separately in each day (default 10).
    pub async fn usage_days(&self, query: &api::DailyUsageQuery) -> Result<api::DailyUsage> {
        self.api().daily_usage(query).await
    }

    /// The organization's balance, burn rate, spend caps and limits.
    pub async fn billing(&self) -> Result<api::Billing> {
        self.api().billing().await
    }

    /// Set the monthly spend cap, auto top-up, or both.
    pub async fn set_billing(&self, changes: &api::BillingUpdate) -> Result<api::Billing> {
        self.api().update_billing(changes).await
    }

    /// Payments, credits and charges, newest first. Pass `next_before` as `before` for the next page.
    pub async fn ledger(&self, query: &api::LedgerQuery) -> Result<api::Ledger> {
        self.api().ledger(query).await
    }

    /// The resource use of these sandboxes, keyed by name, or of every sandbox if `names` is empty. At most 200
    /// sandboxes. An empty list of `metrics` means all.
    pub async fn metrics(&self, range: MetricsRange, metrics: &[MetricKind], names: &[&str]) -> Result<api::Metrics> {
        let query = api::MetricsQuery {
            range: Some(range.as_str().into()),
            metrics: joined(metrics.iter().map(|metric| metric.as_str())),
            names: joined(names.iter().copied()),
        };
        self.api().metrics(&query).await
    }

    pub async fn keys(&self) -> Result<Vec<api::Key>> {
        Ok(self.api().list_keys().await?.keys)
    }

    /// Create an API key. Its `key` field holds the key itself, which the API never shows again. A key cannot grant
    /// more than the one that creates it.
    pub async fn create_key(&self, name: &str, options: CreateKeyOptions) -> Result<api::IssuedKey> {
        let permissions = options.permissions.iter().map(|permission| permission.as_str().into());
        let body = api::NewKey {
            name: name.into(),
            permissions: permissions.collect(),
            sandboxes: options.sandboxes,
            environments: options.environments,
            expires_at: options.expires_at,
        };
        self.api().create_key(&body).await
    }

    /// Revoke an API key. It stops working within a few seconds.
    pub async fn revoke_key(&self, id: &str) -> Result<()> {
        self.api().revoke_key(id).await
    }

    pub async fn ssh_keys(&self) -> Result<Vec<api::SshKey>> {
        Ok(self.api().list_ssh_keys().await?.keys)
    }

    /// Add a public key (a `.pub` file's contents) that can log in to every sandbox of the organization.
    pub async fn add_ssh_key(&self, public_key: &str, name: Option<&str>) -> Result<api::SshKey> {
        let body = api::NewSshKey {
            public_key: public_key.into(),
            name: name.map(Into::into),
        };
        self.api().register_ssh_key(&body).await
    }

    /// Remove an SSH key. It stops working immediately.
    pub async fn remove_ssh_key(&self, id: &str) -> Result<()> {
        self.api().remove_ssh_key(id).await
    }
}

/// The running sandbox with this name, with the API key in `ISLES_API_KEY`. It is created if it does not exist.
pub async fn isle(name: &str) -> Result<Sandbox> {
    Isles::new()?.sandbox(name).await
}
