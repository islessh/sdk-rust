// Generated from the HTTP contract by scripts/generate.py. Do not edit.

//! The HTTP API: one method on [`Control`] for each operation, and its wire types.

mod agents;
mod billing;
mod connections;
mod environments;
mod keys;
mod logins;
mod sandboxes;
mod snapshots;
mod usage;

pub use agents::*;
pub use billing::*;
pub use connections::*;
pub use environments::*;
pub use keys::*;
pub use logins::*;
pub use sandboxes::*;
pub use snapshots::*;
pub use usage::*;

use crate::transport::Transport;

/// The HTTP operations, from [`Isles::api`](crate::Isles::api).
#[derive(Debug, Clone)]
pub struct Control(pub(crate) Transport);
