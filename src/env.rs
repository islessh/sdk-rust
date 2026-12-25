use crate::api;
use crate::client::Isles;
use crate::error::Result;

/// The environment for sandboxes created without naming one.
pub(crate) const DEFAULT: &str = "default";

/// Variables and secrets that sandboxes receive as environment variables.
///
/// [`Isles::env`] is the default environment, for sandboxes created without naming one. [`Environment::env`] is
/// for sandboxes created with that environment, and [`Sandbox::env`](crate::Sandbox::env) overrides either. A
/// sandbox receives them when it is created and at each start.
#[derive(Debug, Clone)]
pub struct Env {
    client: Isles,
    scope: Scope,
}

#[derive(Debug, Clone)]
enum Scope {
    Environment(String),
    Sandbox(String),
}

impl Env {
    pub(crate) fn environment(client: Isles, name: String) -> Self {
        let scope = Scope::Environment(name);
        Self { client, scope }
    }

    pub(crate) fn sandbox(client: Isles, name: String) -> Self {
        let scope = Scope::Sandbox(name);
        Self { client, scope }
    }

    /// The entries, sorted by name. A secret has no `value`.
    pub async fn list(&self) -> Result<Vec<api::Variable>> {
        let api = self.client.api();
        let variables = match &self.scope {
            Scope::Environment(name) => api.environment_variables(name).await?,
            Scope::Sandbox(name) => api.sandbox_variables(name).await?,
        };
        Ok(variables.env)
    }

    /// Create or update a variable.
    pub async fn set(&self, name: &str, value: impl Into<String>) -> Result<api::Variable> {
        self.put(name, api::VariableKind::Variable, value.into()).await
    }

    /// Create or update a secret. Its value cannot be read back.
    pub async fn set_secret(&self, name: &str, value: impl Into<String>) -> Result<api::Variable> {
        self.put(name, api::VariableKind::Secret, value.into()).await
    }

    async fn put(&self, variable: &str, kind: api::VariableKind, value: String) -> Result<api::Variable> {
        let api = self.client.api();
        let input = api::ValueInput {
            kind,
            value: Some(value),
        };
        match &self.scope {
            Scope::Environment(name) => api.set_environment_variable(name, variable, &input).await,
            Scope::Sandbox(name) => api.set_sandbox_variable(name, variable, &input).await,
        }
    }

    /// Replace all entries. Entries not listed are removed, and a secret without a value keeps its current one.
    pub async fn replace(&self, entries: Vec<api::NamedInput>) -> Result<Vec<api::Variable>> {
        let api = self.client.api();
        let body = api::Replace { env: entries };
        let variables = match &self.scope {
            Scope::Environment(name) => api.replace_environment_variables(name, &body).await?,
            Scope::Sandbox(name) => api.replace_sandbox_variables(name, &body).await?,
        };
        Ok(variables.env)
    }

    /// Remove an entry. Succeeds if it does not exist.
    pub async fn unset(&self, variable: &str) -> Result<()> {
        let api = self.client.api();
        match &self.scope {
            Scope::Environment(name) => api.delete_environment_variable(name, variable).await,
            Scope::Sandbox(name) => api.delete_sandbox_variable(name, variable).await,
        }
    }
}

/// An environment of the organization: variables and secrets to create sandboxes with.
///
/// Each change to its entries creates a new version.
#[derive(Debug, Clone)]
pub struct Environment {
    client: Isles,
    name: String,
}

impl Environment {
    pub(crate) fn new(client: Isles, name: String) -> Self {
        Self { client, name }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn env(&self) -> Env {
        Env::environment(self.client.clone(), self.name.clone())
    }

    /// Its details. Fails with `not_found` if it does not exist.
    pub async fn info(&self) -> Result<api::Environment> {
        self.client.api().get_environment(&self.name).await
    }

    /// Create it, empty, if it does not exist, and set its description if given. Safe to repeat.
    pub async fn create(&self, description: Option<&str>) -> Result<api::Environment> {
        let body = api::Describe {
            description: description.map(Into::into),
            copy_from: None,
        };
        self.client.api().set_environment(&self.name, &body).await
    }

    /// Create it with everything another environment has. Fails with `name_taken` if it exists.
    pub async fn create_from(&self, source: &str, description: Option<&str>) -> Result<api::Environment> {
        let body = api::Describe {
            description: description.map(Into::into),
            copy_from: Some(source.into()),
        };
        self.client.api().set_environment(&self.name, &body).await
    }

    /// Rename it, and return it under the new name. Its sandboxes, snapshots and API keys follow.
    pub async fn rename(&self, name: &str) -> Result<Self> {
        let body = api::RenameEnvironment { name: name.into() };
        self.client.api().rename_environment(&self.name, &body).await?;
        Ok(Self::new(self.client.clone(), name.into()))
    }

    /// Remove it and its entries. Fails with `in_use` while sandboxes created with it exist.
    pub async fn remove(&self) -> Result<()> {
        self.client.api().delete_environment(&self.name).await
    }

    /// Its versions, newest first, 50 at a time by default. Pass the last one's `version` as `before` for the next page.
    pub async fn versions(&self, query: &api::EnvironmentVersionsQuery) -> Result<Vec<api::Revision>> {
        Ok(self
            .client
            .api()
            .environment_versions(&self.name, query)
            .await?
            .versions)
    }

    /// The changes from one version to another, by name. Version 0 is the empty environment.
    pub async fn diff(&self, from: i32, to: i32) -> Result<api::Diff> {
        let query = api::EnvironmentDiffQuery { from, to };
        self.client.api().environment_diff(&self.name, &query).await
    }
}
