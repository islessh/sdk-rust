use std::collections::BTreeMap;

use crate::api;
use crate::client::Isles;
use crate::env::DEFAULT;
use crate::error::Result;

/// The coding agents that sandboxes run, and the connection each runs on.
#[derive(Debug, Clone)]
pub struct Agents(pub(crate) Isles);

impl Agents {
    pub async fn list(&self) -> Result<Vec<api::AgentInfo>> {
        Ok(self.0.api().list_agents().await?.agents)
    }

    pub async fn get(&self, name: &str) -> Result<api::AgentInfo> {
        self.0.api().get_agent(name).await
    }

    /// Run the agent on a connection. Attaches the connection to the default environment if needed.
    pub async fn use_connection(&self, name: &str, connection: &str) -> Result<api::AgentInfo> {
        let setup = api::AgentSetup {
            connection: Some(Some(connection.into())),
            model: None,
        };
        self.set(name, &setup).await
    }

    /// Change the agent's connection or model.
    pub async fn set(&self, name: &str, setup: &api::AgentSetup) -> Result<api::AgentInfo> {
        self.0.api().configure_agent(name, setup).await
    }

    /// The models available to the agent on a connection, or on its current one.
    pub async fn models(&self, name: &str, connection: Option<&str>) -> Result<api::ModelList> {
        let query = api::ListModelsQuery {
            connection: connection.map(Into::into),
        };
        self.0.api().list_models(name, &query).await
    }

    pub async fn clear(&self, name: &str) -> Result<()> {
        self.0.api().clear_agent(name).await
    }
}

/// Settings for [`Connections::create`].
#[derive(Debug, Clone)]
pub struct CreateConnectionOptions {
    /// A preset from [`Connections::presets`], or `custom`, the default, with `hosts`, `header` and `format`.
    pub preset: String,
    pub hosts: Option<Vec<String>>,
    pub header: Option<String>,
    /// The header's value with `{secret}` in place of the secret, such as `Bearer {secret}`.
    pub format: Option<String>,
    pub variables: Option<BTreeMap<String, String>>,
    pub mcp: Option<String>,
    /// Attach it to the default environment, so that every sandbox there can use it from its next start. On by
    /// default.
    pub attach: bool,
}

impl Default for CreateConnectionOptions {
    fn default() -> Self {
        Self {
            preset: "custom".into(),
            hosts: None,
            header: None,
            format: None,
            variables: None,
            mcp: None,
            attach: true,
        }
    }
}

/// The organization's connections: credentials that sandboxes use without holding the secret.
///
/// No method returns a secret. A sandbox gets a connection at its next start after the connection is attached to
/// its environment, and loses it as soon as it is detached.
#[derive(Debug, Clone)]
pub struct Connections(pub(crate) Isles);

impl Connections {
    pub async fn list(&self) -> Result<Vec<api::ConnectionInfo>> {
        Ok(self.0.api().list_connections().await?.connections)
    }

    pub async fn get(&self, name: &str) -> Result<api::ConnectionInfo> {
        self.0.api().get_connection(name).await
    }

    pub async fn presets(&self) -> Result<Vec<api::PresetInfo>> {
        Ok(self.0.api().connection_presets().await?.presets)
    }

    pub async fn create(
        &self,
        name: &str,
        secret: impl Into<String>,
        options: CreateConnectionOptions,
    ) -> Result<api::ConnectionInfo> {
        let body = api::NewConnection {
            name: name.into(),
            secret: secret.into(),
            preset: options.preset,
            hosts: options.hosts,
            header: options.header,
            format: options.format,
            variables: options.variables,
            mcp: options.mcp,
        };
        let made = self.0.api().create_connection(&body).await?;
        if options.attach {
            return self.attach(name, DEFAULT).await;
        }
        Ok(made)
    }

    /// Change a connection. `repositories` and `permissions` apply to a GitHub connection.
    pub async fn update(&self, name: &str, changes: &api::ConnectionUpdate) -> Result<api::ConnectionInfo> {
        self.0.api().update_connection(name, changes).await
    }

    pub async fn block(&self, name: &str) -> Result<api::ConnectionInfo> {
        self.set_blocked(name, true).await
    }

    pub async fn unblock(&self, name: &str) -> Result<api::ConnectionInfo> {
        self.set_blocked(name, false).await
    }

    async fn set_blocked(&self, name: &str, blocked: bool) -> Result<api::ConnectionInfo> {
        let changes = api::ConnectionUpdate {
            blocked: Some(blocked),
            ..api::ConnectionUpdate::default()
        };
        self.update(name, &changes).await
    }

    /// Remove the connection and its secret. Succeeds if it does not exist.
    pub async fn remove(&self, name: &str) -> Result<()> {
        self.0.api().delete_connection(name).await
    }

    /// Attach the connection to an environment, such as `default`. Its sandboxes can use it from their next start.
    pub async fn attach(&self, name: &str, environment: &str) -> Result<api::ConnectionInfo> {
        self.0.api().attach_connection(environment, name).await
    }

    /// Detach the connection from an environment. Its sandboxes lose it immediately.
    pub async fn detach(&self, name: &str, environment: &str) -> Result<()> {
        self.0.api().detach_connection(environment, name).await
    }

    /// The connections attached to an environment.
    pub async fn attached(&self, environment: &str) -> Result<Vec<api::ConnectionInfo>> {
        Ok(self.0.api().environment_connections(environment).await?.connections)
    }

    /// The subscriptions that can be signed in to.
    pub async fn sign_ins(&self) -> Result<Vec<api::Provider>> {
        Ok(self.0.api().list_sign_ins().await?.sign_ins)
    }

    /// Start a sign-in to a subscription. The person then opens `url` and enters `code`, or runs `command`.
    pub async fn sign_in(&self, provider: &str, connection: Option<&str>) -> Result<api::SignInSession> {
        let body = api::StartSignIn {
            provider: provider.into(),
            connection: connection.map(Into::into),
        };
        self.0.api().start_sign_in(&body).await
    }

    /// Continue a sign-in: pass the token for a `token` sign-in, or nothing for a `device` one.
    ///
    /// Returns the pending session until the person has entered the code, then the connection.
    pub async fn finish_sign_in(&self, id: &str, token: Option<&str>) -> Result<api::SignInResult> {
        let body = api::FinishSignIn {
            token: token.map(Into::into),
        };
        self.0.api().finish_sign_in(id, &body).await
    }

    pub async fn cancel_sign_in(&self, id: &str) -> Result<()> {
        self.0.api().cancel_sign_in(id).await
    }

    /// The URL where a person installs the GitHub App for this connection, such as `github`, and the `state` GitHub
    /// returns with them.
    pub async fn github_install(&self, connection: &str) -> Result<api::GithubInstall> {
        let query = api::GithubInstallQuery {
            connection: Some(connection.into()),
        };
        self.0.api().github_install(&query).await
    }

    /// Create the connection from the values GitHub returns after the installation.
    pub async fn github_installed(&self, callback: &api::GithubCallback) -> Result<api::ConnectionInfo> {
        self.0.api().finish_github_install(callback).await
    }

    /// The repositories a GitHub connection's installation can reach.
    pub async fn repositories(&self, name: &str) -> Result<Vec<api::Repository>> {
        Ok(self.0.api().list_repositories(name).await?.repositories)
    }
}
