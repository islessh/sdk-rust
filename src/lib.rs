//! Run commands and manage persistent Linux sandboxes with [isles](https://docs.isles.sh).
//!
//! ```no_run
//! use isles::{Isles, isle, sh};
//!
//! #[tokio::main]
//! async fn main() -> isles::Result<()> {
//!     // Reads the API key from ISLES_API_KEY.
//!     let sandbox = isle("demo").await?;
//!     let file = "/etc/os-release";
//!     let result = sandbox.exec(sh!("cat {}", file)).await?;
//!     println!("{}", result.stdout);
//!
//!     let client = Isles::new()?;
//!     let info = client.api().get_sandbox("demo").await?;
//!     println!("{:?} {:?} {:?}", info.state, info.health, info.operation);
//!     Ok(())
//! }
//! ```
//!
//! Everything runs on a [Tokio](https://docs.rs/tokio) runtime.

#![warn(missing_debug_implementations, unreachable_pub)]
#![forbid(unsafe_code)]

pub mod api;
mod client;
mod command;
mod connections;
mod desktop;
mod env;
mod error;
mod exec;
mod sandbox;
mod shell;
mod transport;

pub use api::{
    Billing, DailyUsage as UsageDays, DailyUsageQuery as UsageDaysOptions, Key as ApiKey, LedgerEntry, Prices,
    Snapshot, SshKey, Tier as BillingTier, Usage,
};
pub use client::{CreateKeyOptions, Isles, MetricKind, MetricsRange, Options, Permission, isle};

pub use api::{Egress, Health, Operation, Port, Sandbox as SandboxInfo, State};
pub use sandbox::{CreateSandbox, Sandbox};

pub use api::{
    Diff as EnvironmentDiff, Environment as EnvironmentInfo, NamedInput as EnvInput, Revision as EnvironmentVersion,
    Variable as EnvEntry, VariableKind as EnvKind,
};
pub use env::{Env, Environment};

pub use api::{
    AgentInfo as Agent, AgentSetup as AgentChoice, ConnectionInfo as Connection,
    ConnectionUpdate as UpdateConnectionOptions, GithubAccess as GitHubInstallation, PresetInfo as ConnectionPreset,
    Provider as SignInKind, SignInSession as SignIn, Traffic as ConnectionUse,
};
pub use connections::{Agents, Connections, CreateConnectionOptions};

pub use command::{Command, CommandOptions, ExecResult, IntoCommand, Lines, Runner, Stdin};
pub use exec::{Attach, Exit, Process, Spawn};

pub use desktop::{Button, Desktop, DesktopAction};

pub use error::{Error, ExecError, IslesError, Result};

#[doc(hidden)]
pub use shell::check_template as __check_template;
pub use shell::{Raw, Script, ShellArg, quote, raw};
