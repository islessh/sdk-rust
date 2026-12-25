use std::fmt;
use std::future::IntoFuture;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bytes::Bytes;
use futures_util::future::BoxFuture;
use reqwest::{Method, Response, StatusCode, header};

use crate::api;
use crate::client::{Isles, MetricKind, MetricsRange, joined};
use crate::command::{Command, CommandOptions, IntoCommand, Runner};
use crate::desktop::Desktop;
use crate::env::Env;
use crate::error::{Error, Result};
use crate::exec::{Attach, Connection, Spawn};
use crate::transport::{encode, require_https, unreachable};

/// Fetch a new node token this long before the current one expires.
const REFRESH_MARGIN: Duration = Duration::from_secs(120);
const STARTUP: Duration = Duration::from_secs(90);

/// A sandbox. [`exec`](Sandbox::exec) runs commands in it, and its other methods manage it.
///
/// Clones are cheap and share one connection.
#[derive(Clone)]
pub struct Sandbox(pub(crate) Arc<Inner>);

pub(crate) struct Inner {
    pub(crate) client: Isles,
    pub(crate) name: String,
    pub(crate) connection: Connection,
    info: RwLock<Arc<api::Sandbox>>,
}

fn may_not_use() -> Error {
    Error::refused("forbidden", "this action requires the sandboxes:use permission", 403)
}

/// The error in a response from the sandbox's node. `other` is the code where the status has none of its own.
pub(crate) async fn refusal(response: Response, other: &str) -> Error {
    let status = response.status();
    let code = match status {
        StatusCode::NOT_FOUND => "not_found",
        StatusCode::CONFLICT => "wrong_state",
        _ => other,
    };
    let text = response.text().await.unwrap_or_default();
    let message = match text.trim() {
        "" => status
            .canonical_reason()
            .unwrap_or("the sandbox's node refused the request"),
        text => text,
    };
    Error::refused(code, message, status.as_u16())
}

impl Inner {
    fn info(&self) -> Arc<api::Sandbox> {
        self.info.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn update(&self, next: api::Sandbox) -> Result<()> {
        let mut info = self.info.write().unwrap_or_else(PoisonError::into_inner);
        if next.id != info.id {
            self.connection.close();
            return Err(Error::new("replaced", "the original sandbox was deleted"));
        }
        if next.revision >= info.revision {
            *info = Arc::new(next);
        }
        Ok(())
    }

    async fn refresh(&self) -> Result<()> {
        self.update(self.client.api().get_sandbox(&self.name).await?)
    }

    /// The address of the sandbox's node with a token for it, fetched again if `fresh` or about to expire.
    pub(crate) async fn access(&self, fresh: bool) -> Result<api::Node> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        let soon = (now + REFRESH_MARGIN).as_secs();
        let current = self.info().node.clone();
        let current = current.filter(|node| !fresh && node.expires_at > soon);
        let mut node = match current {
            Some(node) => node,
            None => {
                self.refresh().await?;
                self.info().node.clone().ok_or_else(may_not_use)?
            }
        };
        node.url = require_https(&node.url, "the address of the sandbox's node")?;
        Ok(node)
    }

    /// Send a request to the sandbox's node.
    ///
    /// The sandbox can move to another node while its token is still valid. An unreachable node on a read or a
    /// 401 (the sandbox is not on that node, or the token expired) gets one retry with fresh access.
    pub(crate) async fn node(
        &self,
        method: Method,
        path: &str,
        body: Option<(&'static str, Bytes)>,
    ) -> Result<Response> {
        let transport = self.client.transport();
        let is_file = path.starts_with("/v1/files");
        let mut again = false;
        loop {
            let access = self.access(again).await?;
            let url = format!("{}{path}", access.url);
            let mut request = transport.http().request(method.clone(), url).bearer_auth(&access.token);
            if !is_file {
                // A large file can take any time.
                request = request.timeout(transport.timeout());
            }
            if let Some((kind, data)) = &body {
                request = request.header(header::CONTENT_TYPE, *kind).body(data.clone());
            }
            let response = match request.send().await {
                Ok(response) => response,
                Err(_) if !again && method == Method::GET => {
                    again = true;
                    continue;
                }
                Err(error) => return Err(unreachable(&error, "the sandbox's node")),
            };
            if response.status().is_success() {
                return Ok(response);
            }
            if response.status() == StatusCode::UNAUTHORIZED && !again {
                again = true;
                continue;
            }
            return Err(refusal(response, if is_file { "file_error" } else { "node_error" }).await);
        }
    }

    pub(crate) async fn node_bytes(&self, path: &str) -> Result<Vec<u8>> {
        let response = self.node(Method::GET, path, None).await?;
        let body = response.bytes().await;
        body.map(Vec::from)
            .map_err(|error| unreachable(&error, "the sandbox's node"))
    }

    fn is_starting(&self) -> bool {
        use api::Operation::{Create, Restore, Start};
        matches!(self.info().operation, Some(Create | Restore | Start))
    }

    /// Wait for a sandbox that is starting. Any other is returned as it is.
    async fn started(&self) -> Result<()> {
        if !self.is_starting() {
            return Ok(());
        }
        let poll = async {
            let mut interval = Duration::from_millis(100);
            while self.is_starting() {
                tokio::time::sleep(interval).await;
                self.refresh().await?;
                interval = (interval * 2).min(Duration::from_secs(1));
            }
            Ok(())
        };
        match tokio::time::timeout(STARTUP, poll).await {
            Ok(result) => result?,
            Err(_) => return Err(Error::new("timeout", "sandbox startup deadline exceeded")),
        }
        let info = self.info();
        if info.state != api::State::Running || info.health != api::Health::Healthy {
            let message = format!("sandbox {} failed to start", self.name);
            return Err(Error::refused("unavailable", message, 503));
        }
        Ok(())
    }
}

impl api::Egress {
    /// Allow every outbound connection.
    pub fn open() -> Self {
        Self::mode("open")
    }

    /// Refuse every outbound connection.
    pub fn deny() -> Self {
        Self::mode("deny")
    }

    /// Allow only these domains. Set `cidrs` to also allow address ranges.
    pub fn allow<I>(domains: I) -> Self
    where
        I: IntoIterator,
        I::Item: Into<String>,
    {
        Self {
            domains: Some(domains.into_iter().map(Into::into).collect()),
            ..Self::mode("allow")
        }
    }

    fn mode(mode: &str) -> Self {
        Self {
            mode: mode.into(),
            ..Self::default()
        }
    }
}

impl From<u32> for api::Fork {
    fn from(count: u32) -> Self {
        Self {
            count: Some(count),
            names: None,
        }
    }
}

impl<T: Into<String>> From<Vec<T>> for api::Fork {
    fn from(names: Vec<T>) -> Self {
        Self {
            count: None,
            names: Some(names.into_iter().map(Into::into).collect()),
        }
    }
}

impl<T: Into<String>, const N: usize> From<[T; N]> for api::Fork {
    fn from(names: [T; N]) -> Self {
        Vec::from(names).into()
    }
}

/// A sandbox to find or create, from [`Isles::sandbox`] or [`Isles::create`]. Await it to get the running sandbox.
///
/// The options apply only when the sandbox is created.
#[derive(Debug)]
#[must_use = "a sandbox is created when this is awaited"]
pub struct CreateSandbox {
    client: Isles,
    name: Option<String>,
    options: api::Create,
}

impl CreateSandbox {
    pub(crate) fn new(client: Isles, name: Option<String>) -> Self {
        Self {
            client,
            name,
            options: api::Create::default(),
        }
    }

    /// The size: 1, 2, 4 or 8 units of 2 vCPUs and 4 GiB of memory. The default is 1, and 2 is recommended for
    /// coding agents.
    pub fn size(mut self, size: u32) -> Self {
        self.options.size = Some(size);
        self
    }

    /// Start from this snapshot, by its ID.
    pub fn from(mut self, id: impl Into<String>) -> Self {
        self.options.from_snapshot = Some(id.into());
        self
    }

    /// Limit the outbound connections it can make.
    pub fn egress(mut self, policy: api::Egress) -> Self {
        self.options.egress = Some(policy);
        self
    }

    /// The seconds of inactivity before it sleeps. 0 means it never sleeps.
    pub fn idle_timeout(mut self, seconds: u32) -> Self {
        self.options.idle_timeout = Some(seconds);
        self
    }

    /// Give it this environment's variables, secrets and connections, instead of the default environment's.
    pub fn environment(mut self, name: impl Into<String>) -> Self {
        self.options.environment = Some(name.into());
        self
    }
}

impl IntoFuture for CreateSandbox {
    type Output = Result<Sandbox>;
    type IntoFuture = BoxFuture<'static, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let generated = self.name.is_none();
            let info = match &self.name {
                Some(name) => self.client.api().ensure_sandbox(name, &self.options).await?,
                None => self.client.api().create_sandbox(&self.options).await?,
            };
            let sandbox = Sandbox::new(self.client, info);
            match sandbox.0.started().await {
                Ok(()) => Ok(sandbox),
                // Only this call knows a generated name, so nothing else could delete the sandbox.
                Err(error) if generated && error.code() != "replaced" => Err(sandbox.discard(error).await),
                Err(error) => Err(error),
            }
        })
    }
}

impl Sandbox {
    /// Delete a new sandbox that did not start, and return why it did not. If it remains, the error names it.
    async fn discard(&self, mut error: Error) -> Error {
        if let (Err(kept), Error::Isles(problem)) = (self.rm().await, &mut error) {
            problem.message += &format!("; sandbox {} still exists: could not delete it: {kept}", self.name());
        }
        error
    }

    pub(crate) fn new(client: Isles, info: api::Sandbox) -> Self {
        Self(Arc::new(Inner {
            client,
            name: info.name.clone(),
            connection: Connection::default(),
            info: RwLock::new(Arc::new(info)),
        }))
    }

    pub fn name(&self) -> &str {
        &self.0.name
    }

    /// The sandbox as of the last API call for it. [`refresh`](Sandbox::refresh) updates it.
    pub fn info(&self) -> Arc<api::Sandbox> {
        self.0.info()
    }

    /// The state as of the last API call for this sandbox.
    pub fn state(&self) -> api::State {
        self.info().state
    }

    /// The health as of the last API call for this sandbox.
    pub fn health(&self) -> api::Health {
        self.info().health
    }

    /// The operation in progress, as of the last API call for this sandbox.
    pub fn operation(&self) -> Option<api::Operation> {
        self.info().operation
    }

    /// Where to reach the sandbox over SSH.
    pub fn ssh(&self) -> api::Ssh {
        self.info().ssh.clone()
    }

    /// Wait for a sandbox that is starting. Any other returns at once.
    pub async fn started(&self) -> Result<()> {
        self.0.started().await
    }

    /// The token for the sandbox's private ports. Send it as `Authorization: Bearer`.
    pub fn token(&self) -> Result<String> {
        self.info().url_token.clone().ok_or_else(may_not_use)
    }

    /// Fetch the sandbox's current state and a fresh node token.
    pub async fn refresh(&self) -> Result<()> {
        self.0.refresh().await
    }

    /// The HTTPS URL of a port: `https://<name>--<port>.<domain>/`.
    ///
    /// Ports are private unless [exposed](Sandbox::expose). A request to a private port needs the sandbox's
    /// [token](Sandbox::token).
    pub fn url(&self, port: u16) -> Result<String> {
        if port == 0 {
            return Err(Error::new("invalid", "expected a port from 1 to 65535"));
        }
        let info = self.info();
        let (first, rest) = info.host.split_at(info.host.find('.').unwrap_or(info.host.len()));
        Ok(format!("https://{first}--{port}{rest}/"))
    }

    /// The URL of a port with the sandbox's token in it, for opening in a browser. An exposed port needs no token.
    pub fn url_with_token(&self, port: u16) -> Result<String> {
        let url = self.url(port)?;
        let exposed = |entry: &api::Port| matches!(entry, api::Port::Https { port: open, .. } if *open == port);
        if self.info().ports.iter().any(exposed) {
            return Ok(url);
        }
        Ok(format!("{url}?isles_token={}", encode(&self.token()?)))
    }

    /// Make a command. Await it to run it.
    ///
    /// A script from [`sh!`](crate::sh!) runs in a shell, with its values quoted. An argument array runs a program
    /// with exactly these arguments, without a shell.
    ///
    /// ```no_run
    /// # async fn example(sandbox: isles::Sandbox, pattern: String) -> isles::Result<()> {
    /// use isles::sh;
    ///
    /// let count = sandbox.exec(sh!("grep -r {} . | wc -l", pattern)).text().await?;
    /// let release = sandbox.exec(["cat", "/etc/os-release"]).text().await?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn exec(&self, command: impl IntoCommand) -> Command {
        self.with(CommandOptions::default()).exec(command)
    }

    /// A runner, for giving many commands the same options.
    pub fn with(&self, options: CommandOptions) -> Runner {
        Runner::new(self.0.clone(), options)
    }

    /// Start a process without waiting for it to end. It keeps running after this program exits.
    pub fn spawn<I>(&self, argv: I) -> Spawn
    where
        I: IntoIterator,
        I::Item: Into<String>,
    {
        Spawn::new(self.0.clone(), argv.into_iter().map(Into::into).collect())
    }

    /// Follow a process started earlier, by its [`Process::process_id`](crate::Process::process_id).
    pub fn attach(&self, process: u64) -> Attach {
        Attach::new(self.0.clone(), process)
    }

    /// Write a file, creating its directories.
    pub async fn write(&self, path: &str, data: impl Into<Bytes>) -> Result<()> {
        self.put(format!("/v1/files?path={}", encode(path)), data.into()).await
    }

    /// Write a file with these permissions, such as `0o600`, creating its directories.
    pub async fn write_with_mode(&self, path: &str, data: impl Into<Bytes>, mode: u32) -> Result<()> {
        let path = format!("/v1/files?path={}&mode={mode:o}", encode(path));
        self.put(path, data.into()).await
    }

    async fn put(&self, path: String, data: Bytes) -> Result<()> {
        let body = Some(("application/octet-stream", data));
        self.0.node(Method::PUT, &path, body).await.map(drop)
    }

    /// Read a file. Fails with `not_found` if it does not exist.
    pub async fn read(&self, path: &str) -> Result<Vec<u8>> {
        self.0.node_bytes(&format!("/v1/files?path={}", encode(path))).await
    }

    /// Read a file as UTF-8 text.
    pub async fn read_text(&self, path: &str) -> Result<String> {
        Ok(String::from_utf8_lossy(&self.read(path).await?).into_owned())
    }

    /// The sandbox's desktop: screenshots and input.
    pub fn desktop(&self) -> Desktop {
        Desktop(self.0.clone())
    }

    /// The sandbox's own variables and secrets. They override its environment's and apply at its next start.
    pub fn env(&self) -> Env {
        Env::sandbox(self.0.client.clone(), self.0.name.clone())
    }

    /// Copy the running sandbox, memory included: a number of copies, or one under each of these names. Each copy
    /// continues from the same instant, with the same files and processes.
    pub async fn fork(&self, copies: impl Into<api::Fork>) -> Result<Vec<Self>> {
        let client = &self.0.client;
        let made = client.api().fork_sandbox(self.name(), &copies.into()).await?;
        let copy = |info| Self::new(client.clone(), info);
        Ok(made.sandboxes.into_iter().map(copy).collect())
    }

    /// Shut the sandbox down. Its disk stays, and its memory does not.
    pub async fn stop(&self) -> Result<()> {
        self.0.update(self.0.client.api().stop_sandbox(self.name()).await?)?;
        self.close();
        Ok(())
    }

    /// Start a stopped sandbox. It receives its current variables and secrets.
    pub async fn start(&self) -> Result<()> {
        self.0.update(self.0.client.api().start_sandbox(self.name()).await?)?;
        self.0.started().await
    }

    /// Put the running sandbox to sleep now. The next command, file call or request wakes it.
    pub async fn sleep(&self) -> Result<()> {
        self.0.node(Method::POST, "/v1/sleep", None).await?;
        self.close();
        // The node answers once the sandbox is asleep. The API learns of it a moment later.
        let mut info = self.0.info.write().unwrap_or_else(PoisonError::into_inner);
        Arc::make_mut(&mut info).state = api::State::Sleeping;
        Ok(())
    }

    /// Change the CPU and memory of a stopped sandbox, which stays stopped. `size` is 1, 2, 4 or 8 units of 2 vCPUs
    /// and 4 GiB of memory.
    pub async fn resize(&self, size: u32) -> Result<()> {
        self.resize_as(size, false).await
    }

    /// [Resize](Sandbox::resize) a running or sleeping sandbox, then restart it with the same disk. This ends its
    /// processes.
    pub async fn resize_and_restart(&self, size: u32) -> Result<()> {
        self.resize_as(size, true).await
    }

    async fn resize_as(&self, size: u32, restart: bool) -> Result<()> {
        if !matches!(size, 1 | 2 | 4 | 8) {
            return Err(Error::new("invalid", "expected size 1, 2, 4 or 8"));
        }
        let previous = self.info().size;
        self.change(&api::Update {
            size: Some(size),
            restart: Some(restart),
            ..api::Update::default()
        })
        .await?;
        if self.info().size != previous {
            self.close();
        }
        self.0.started().await
    }

    async fn change(&self, update: &api::Update) -> Result<()> {
        self.0
            .update(self.0.client.api().update_sandbox(self.name(), update).await?)
    }

    /// Limit what the sandbox can spend in a calendar month (UTC), in micro-dollars. `None` removes the limit.
    pub async fn set_spend_cap(&self, micros: Option<i64>) -> Result<()> {
        self.change(&api::Update {
            spend_cap_micros: Some(micros),
            ..api::Update::default()
        })
        .await
    }

    /// Set the seconds of inactivity before the sandbox goes to sleep. 0 means it never sleeps.
    pub async fn set_idle_timeout(&self, seconds: u32) -> Result<()> {
        self.change(&api::Update {
            idle_timeout: Some(seconds),
            ..api::Update::default()
        })
        .await
    }

    /// Limit the outbound connections the sandbox can make.
    pub async fn egress(&self, policy: &api::Egress) -> Result<()> {
        self.0
            .update(self.0.client.api().set_egress(self.name(), policy).await?)
    }

    /// Open a port to anyone over HTTPS, with no token.
    pub async fn expose(&self, port: u16) -> Result<api::Port> {
        self.publish(port, api::Kind::Https).await
    }

    /// Open a port to anyone over TCP and UDP, for services that are not HTTP. Its address stays the same while the
    /// port is exposed.
    pub async fn expose_raw(&self, port: u16) -> Result<api::Port> {
        self.publish(port, api::Kind::Raw).await
    }

    async fn publish(&self, port: u16, kind: api::Kind) -> Result<api::Port> {
        let exposure = api::Exposure { kind: Some(kind) };
        self.0
            .update(self.0.client.api().publish_port(self.name(), port, &exposure).await?)?;
        let published = |entry: &&api::Port| match entry {
            api::Port::Https { port: open, .. } => kind == api::Kind::Https && *open == port,
            api::Port::Raw { port: open, .. } => kind == api::Kind::Raw && *open == port,
            api::Port::Unknown => false,
        };
        let info = self.info();
        let entry = info.ports.iter().find(published).cloned();
        entry.ok_or_else(|| Error::new("api_error", "expected the newly published port"))
    }

    /// Stop exposing a port, over HTTPS or raw.
    pub async fn unexpose(&self, port: u16) -> Result<()> {
        self.0
            .update(self.0.client.api().unpublish_port(self.name(), port).await?)
    }

    /// The sandbox's CPU, memory, network and disk use over a time range. An empty list of `metrics` means all.
    ///
    /// The request does not wake the sandbox or keep it awake.
    pub async fn metrics(&self, range: MetricsRange, metrics: &[MetricKind]) -> Result<api::SandboxMetrics> {
        let query = api::SandboxMetricsQuery {
            range: Some(range.as_str().into()),
            metrics: joined(metrics.iter().map(|metric| metric.as_str())),
            names: None,
        };
        self.0.client.api().sandbox_metrics(self.name(), &query).await
    }

    /// Take a snapshot. [`CreateSandbox::from`] creates sandboxes from it.
    pub async fn snapshot(&self) -> Result<api::Snapshot> {
        self.0.client.api().save_snapshot(self.name()).await
    }

    /// Delete the sandbox and everything in it. Succeeds if it does not exist.
    pub async fn rm(&self) -> Result<()> {
        self.0.client.api().delete_sandbox(self.name()).await?;
        self.close();
        Ok(())
    }

    /// Close the connection to the sandbox, for every clone. Processes in it keep running.
    ///
    /// The connection also closes by itself soon after the last process it follows.
    pub fn close(&self) {
        self.0.connection.close();
    }
}

impl fmt::Debug for Sandbox {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sandbox")
            .field("name", &self.0.name)
            .field("state", &self.state())
            .finish_non_exhaustive()
    }
}
