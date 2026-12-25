use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::future::{IntoFuture, poll_fn};
use std::pin::{Pin, pin};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, ready};
use std::time::Duration;

use bytes::Bytes;
use futures_util::future::BoxFuture;
use futures_util::{FutureExt, Stream};
use serde::de::DeserializeOwned;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep_until};

use crate::error::{Error, ExecError, Result};
use crate::exec::{Connection, Exit, Handle, Listener, Listeners, Request, checked, listeners, lock};
use crate::sandbox::Inner;
use crate::shell::Script;

const READ_CHUNK: usize = 64 << 10;

/// The result of a finished command.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ExecResult {
    /// The exit status, or -1 if a signal killed the process.
    pub code: i32,
    /// The signal that killed the process, or 0.
    pub signal: i32,
    /// Stdout as text. [`Command::bytes`] returns exactly what the command wrote.
    pub stdout: String,
    pub stderr: String,
    /// True if the command exited with 0 and did not time out.
    pub ok: bool,
}

/// Options for a command. A runner from [`Sandbox::with`](crate::Sandbox::with) applies them to every command it
/// makes.
#[derive(Debug, Clone, Default)]
pub struct CommandOptions {
    /// The working directory. Defaults to the user's home directory.
    pub cwd: Option<String>,
    /// Environment variables to set. They override the sandbox's variables. Each `with` layer adds to the previous
    /// one.
    pub env: BTreeMap<String, String>,
    /// The account to run as, such as `root`. Defaults to the sandbox's default user, which has `sudo`.
    pub user: Option<String>,
    /// Return the result when the command fails, instead of an [`ExecError`].
    pub nothrow: Option<bool>,
    /// The time limit. At the limit the command receives TERM, then KILL 5 seconds later if it is still running.
    pub timeout: Option<Duration>,
}

/// Setters that a command and its options share.
macro_rules! options {
    ($self:ident => $options:expr) => {
        /// Run in this directory.
        pub fn cwd(mut $self, dir: impl Into<String>) -> Self {
            $options.cwd = Some(dir.into());
            $self
        }

        /// Set an environment variable. It overrides the sandbox's, and the one from `with`.
        pub fn env(mut $self, name: impl Into<String>, value: impl Into<String>) -> Self {
            $options.env.insert(name.into(), value.into());
            $self
        }

        /// Run as this account, such as `root`.
        pub fn user(mut $self, name: impl Into<String>) -> Self {
            $options.user = Some(name.into());
            $self
        }

        /// With `true`, return the result even if the command fails, instead of an [`ExecError`].
        pub fn nothrow(mut $self, on: bool) -> Self {
            $options.nothrow = Some(on);
            $self
        }

        /// Stop the command after this time: TERM, then KILL 5 seconds later. A command stopped this way fails.
        pub fn timeout(mut $self, limit: Duration) -> Self {
            $options.timeout = Some(limit);
            $self
        }
    };
}

impl CommandOptions {
    pub fn new() -> Self {
        Self::default()
    }

    options!(self => self);

    fn layer(&self, over: Self) -> Self {
        let mut env = self.env.clone();
        env.extend(over.env);
        Self {
            cwd: over.cwd.or_else(|| self.cwd.clone()),
            env,
            user: over.user.or_else(|| self.user.clone()),
            nothrow: over.nothrow.or(self.nothrow),
            timeout: over.timeout.or(self.timeout),
        }
    }
}

/// What a command runs: a script from [`sh!`](crate::sh!), or a program and its arguments, without a shell.
pub trait IntoCommand {
    #[doc(hidden)]
    fn into_argv(self) -> (Result<Vec<String>>, String);
}

impl IntoCommand for Script {
    fn into_argv(self) -> (Result<Vec<String>>, String) {
        match self.into_text() {
            Ok(text) => (Ok(["sh", "-c", "--", &text].map(String::from).to_vec()), text),
            Err(error) => (Err(error), String::new()),
        }
    }
}

impl<T: Into<String>> IntoCommand for Vec<T> {
    fn into_argv(self) -> (Result<Vec<String>>, String) {
        let argv: Vec<String> = self.into_iter().map(Into::into).collect();
        let label = argv.join(" ");
        (checked(argv), label)
    }
}

impl<T: Into<String>, const N: usize> IntoCommand for [T; N] {
    fn into_argv(self) -> (Result<Vec<String>>, String) {
        Vec::from(self).into_argv()
    }
}

impl<T: Into<String> + Clone> IntoCommand for &[T] {
    fn into_argv(self) -> (Result<Vec<String>>, String) {
        self.to_vec().into_argv()
    }
}

/// Runs commands with default options, from [`Sandbox::with`](crate::Sandbox::with).
///
/// ```no_run
/// # async fn example(sandbox: isles::Sandbox) -> isles::Result<()> {
/// use isles::{CommandOptions, sh};
///
/// let app = sandbox.with(CommandOptions::new().cwd("/home/user/app").env("CI", "1"));
/// app.exec(sh!("npm ci")).await?;
/// app.exec(["npm", "test"]).await?;
/// # Ok(())
/// # }
/// ```
#[derive(Clone)]
pub struct Runner {
    sandbox: Arc<Inner>,
    options: CommandOptions,
}

impl Runner {
    pub(crate) fn new(sandbox: Arc<Inner>, options: CommandOptions) -> Self {
        Self { sandbox, options }
    }

    /// Make a command from a script or an argument array, as [`Sandbox::exec`](crate::Sandbox::exec) does.
    pub fn exec(&self, command: impl IntoCommand) -> Command {
        let (argv, label) = command.into_argv();
        Command {
            sandbox: self.sandbox.clone(),
            argv,
            label,
            options: self.options.clone(),
            stdin: None,
            listeners: Listeners::default(),
        }
    }

    /// A runner that adds these defaults to this runner's. Environment variables merge. Other options replace.
    #[must_use]
    pub fn with(&self, options: CommandOptions) -> Self {
        Self::new(self.sandbox.clone(), self.options.layer(options))
    }
}

impl fmt::Debug for Runner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Runner")
            .field("sandbox", &self.sandbox.name)
            .finish_non_exhaustive()
    }
}

/// Input for a command: text, bytes, another command's stdout, or a [`reader`](Stdin::reader).
pub struct Stdin(Source);

enum Source {
    Bytes(Bytes),
    Command(Box<Command>),
    Reader(Box<dyn AsyncRead + Send + Unpin>),
}

impl Stdin {
    /// Read the input from here as the command takes it, such as from a `tokio::fs::File`.
    pub fn reader(reader: impl AsyncRead + Send + Unpin + 'static) -> Self {
        Self(Source::Reader(Box::new(reader)))
    }
}

impl fmt::Debug for Stdin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Stdin").finish_non_exhaustive()
    }
}

impl From<Command> for Stdin {
    fn from(command: Command) -> Self {
        Self(Source::Command(Box::new(command)))
    }
}

macro_rules! stdin_bytes {
    ($($kind:ty)*) => {$(
        impl From<$kind> for Stdin {
            fn from(data: $kind) -> Self {
                Self(Source::Bytes(data.into()))
            }
        }
    )*};
}
stdin_bytes!(Bytes String Vec<u8> &'static [u8]);

impl From<&str> for Stdin {
    fn from(text: &str) -> Self {
        text.to_owned().into()
    }
}

/// A command in a sandbox, from [`Sandbox::exec`](crate::Sandbox::exec).
///
/// It runs when it is awaited, which returns its [`ExecResult`], or when a method reads its output. A command
/// that fails returns [`Error::Exec`], unless it has [`nothrow(true)`](Command::nothrow). Dropping the future of a
/// running command stops it with TERM, then KILL 5 seconds later.
///
/// ```no_run
/// # async fn example(sandbox: isles::Sandbox) -> isles::Result<()> {
/// let branch = sandbox.exec(["git", "branch", "--show-current"]).cwd("app").text().await?;
/// # Ok(())
/// # }
/// ```
#[must_use = "a command runs when it is awaited or its output is read"]
pub struct Command {
    sandbox: Arc<Inner>,
    argv: Result<Vec<String>>,
    label: String,
    options: CommandOptions,
    stdin: Option<Stdin>,
    listeners: Listeners,
}

impl fmt::Debug for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Command").field(&self.label).finish()
    }
}

impl Command {
    options!(self => self.options);
    listeners!();

    /// Write this to the command's stdin, then close it. Without input, the command reads nothing.
    ///
    /// Another command's stdout streams in as that command writes it. If that command fails, this one fails with
    /// its error. If this command exits first, that command receives TERM.
    pub fn stdin(mut self, input: impl Into<Stdin>) -> Self {
        self.stdin = Some(input.into());
        self
    }

    /// Run the command and return stdout as text, without the trailing newline.
    pub async fn text(self) -> Result<String> {
        let mut stdout = self.await?.stdout;
        if stdout.ends_with('\n') {
            stdout.pop();
            if stdout.ends_with('\r') {
                stdout.pop();
            }
        }
        Ok(stdout)
    }

    /// Run the command and return stdout exactly as the command wrote it.
    pub async fn bytes(self) -> Result<Vec<u8>> {
        let finished = self.execute(None).await?;
        finished.check()?;
        Ok(finished.stdout)
    }

    /// Run the command and parse stdout as JSON. Fails with the code `invalid_json` if it is not.
    pub async fn json<T: DeserializeOwned>(self) -> Result<T> {
        let stdout = self.bytes().await?;
        serde_json::from_slice(&stdout).map_err(|error| {
            Error::new(
                "invalid_json",
                format!("the command's stdout is not the JSON expected: {error}"),
            )
        })
    }

    /// Run the command and read stdout line by line as the lines arrive. The command starts at the first read.
    pub fn lines(self) -> Lines {
        Lines {
            chunks: Chunks::Ready(Box::new(self)),
            rest: Vec::new(),
            complete: VecDeque::new(),
            failure: None,
        }
    }

    /// Run the command. With `reader`, stdout goes there instead of into the result.
    fn execute(self, reader: Option<mpsc::UnboundedSender<Bytes>>) -> BoxFuture<'static, Result<Finished>> {
        Box::pin(self.run_to_end(reader))
    }

    async fn run_to_end(self, reader: Option<mpsc::UnboundedSender<Bytes>>) -> Result<Finished> {
        let Self {
            sandbox,
            argv,
            label,
            options,
            stdin,
            listeners,
        } = self;
        let CommandOptions {
            cwd,
            env,
            user,
            nothrow,
            timeout,
        } = options;
        let deadline = timeout.map(|limit| Instant::now() + limit);
        let stdout = Arc::new(Mutex::new(Vec::new()));
        let stderr = Arc::new(Mutex::new(Vec::new()));
        let request = Request::Spawn {
            argv: argv?,
            env,
            cwd: cwd.unwrap_or_default(),
            user: user.unwrap_or_default(),
            stdin: stdin.is_some(),
        };
        let listeners = Listeners {
            stdout: Some(tee(listeners.stdout, {
                let stdout = stdout.clone();
                move |chunk| match &reader {
                    // A reader that stopped reading does not want the rest.
                    Some(reader) => drop(reader.send(chunk)),
                    None => lock(&stdout).extend_from_slice(&chunk),
                }
            })),
            stderr: Some(tee(listeners.stderr, {
                let stderr = stderr.clone();
                move |chunk| lock(&stderr).extend_from_slice(&chunk)
            })),
        };
        let running = Running(Connection::begin(&sandbox, request, listeners));
        let handle = &running.0;

        let mut feeding = stdin.map(|input| Box::pin(feed(handle, input)));
        let mut failure = None;
        let mut timed_out = false;
        let mut waiting = pin!(handle.wait());
        let exit = loop {
            tokio::select! {
                biased;
                result = async { feeding.as_mut().expect("polled only while feeding").await }, if feeding.is_some() => {
                    feeding = None;
                    failure = result.err();
                }
                exit = &mut waiting => break exit,
                () = sleep_until(deadline.unwrap_or_else(Instant::now)), if deadline.is_some() && !timed_out => {
                    timed_out = true;
                    handle.stop();
                }
            }
        };
        let limit = timeout.unwrap_or_default().as_millis();
        let exit = match exit {
            Err(error) if timed_out && error.code() == "cancelled" => {
                let message = format!("{label} timed out after {limit} ms, before it started");
                return Err(Error::new("timeout", message));
            }
            exit => exit?,
        };
        // The process can refuse input after all of it was sent.
        if let Some(error) = failure.or_else(|| handle.refused().filter(|error| !takes_no_more(error))) {
            return Err(error);
        }
        let taken = |buffer: &Mutex<Vec<u8>>| std::mem::take(&mut *lock(buffer));
        Ok(Finished {
            label,
            exit,
            stdout: taken(&stdout),
            stderr: taken(&stderr),
            timed_out: timed_out.then_some(limit),
            nothrow: nothrow.unwrap_or_default(),
        })
    }
}

impl IntoFuture for Command {
    type Output = Result<ExecResult>;
    type IntoFuture = BoxFuture<'static, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        let run = self.execute(None);
        Box::pin(async move {
            let finished = run.await?;
            finished.check()?;
            Ok(finished.result())
        })
    }
}

fn tee(listener: Option<Listener>, mut keep: impl FnMut(Bytes) + Send + 'static) -> Listener {
    match listener {
        Some(mut listener) => Box::new(move |chunk| {
            keep(chunk.clone());
            listener(chunk);
        }),
        None => Box::new(keep),
    }
}

/// A command that ended.
struct Finished {
    label: String,
    exit: Exit,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    /// The limit in milliseconds, if the command reached it.
    timed_out: Option<u128>,
    nothrow: bool,
}

impl Finished {
    fn result(&self) -> ExecResult {
        ExecResult {
            code: self.exit.code,
            signal: self.exit.signal,
            stdout: String::from_utf8_lossy(&self.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&self.stderr).into_owned(),
            ok: self.exit.code == 0 && self.timed_out.is_none(),
        }
    }

    /// Fail if the command failed, unless it was made not to.
    fn check(&self) -> Result<()> {
        let Exit { code, signal } = self.exit;
        if self.nothrow || (code == 0 && self.timed_out.is_none()) {
            return Ok(());
        }
        let reason = match self.timed_out {
            Some(limit) => format!("timed out after {limit} ms"),
            None if signal != 0 => format!("was killed by signal {signal}"),
            None => format!("exited with {code}"),
        };
        Err(Error::Exec(Box::new(ExecError {
            command: self.label.clone(),
            result: self.result(),
            timed_out: self.timed_out.is_some(),
            reason,
        })))
    }
}

/// Stops its command when dropped before the command has ended.
struct Running(Handle);

impl Drop for Running {
    fn drop(&mut self) {
        if !self.0.is_done() {
            self.0.stop();
        }
    }
}

/// True if the process closed its stdin or exited: it had enough input, which is not a failure.
fn takes_no_more(error: &Error) -> bool {
    matches!(error.code(), "stdin_closed" | "process_not_found")
}

/// Write the input to the command's stdin and close it. Fails if the input does.
async fn feed(handle: &Handle, input: Stdin) -> Result<()> {
    handle.ready().await?;
    let mut result = pump(handle, input).await;
    if result.is_ok() {
        result = handle.close_stdin().await;
    } else {
        // The command must still see the end of its input to end. The first error is the one to report.
        let _ = handle.close_stdin().await;
    }
    result.or_else(|error| if takes_no_more(&error) { Ok(()) } else { Err(error) })
}

async fn pump(handle: &Handle, input: Stdin) -> Result<()> {
    match input.0 {
        Source::Bytes(data) => handle.write(data).await,
        Source::Command(command) => {
            let mut chunks = Chunks::Ready(command);
            while let Some(chunk) = poll_fn(|cx| chunks.poll_next(cx)).await {
                handle.write(chunk?).await?;
            }
            Ok(())
        }
        Source::Reader(mut reader) => {
            let mut buffer = vec![0; READ_CHUNK];
            loop {
                let read = reader.read(&mut buffer).await;
                match read.map_err(|error| Error::new("input_failed", format!("could not read the input: {error}")))? {
                    0 => return Ok(()),
                    length => handle.write(Bytes::copy_from_slice(&buffer[..length])).await?,
                }
            }
        }
    }
}

/// A command's stdout as it arrives, then its error if it failed. Dropping it stops the command.
enum Chunks {
    Ready(Box<Command>),
    Running(mpsc::UnboundedReceiver<Bytes>, Task),
    Ended,
}

struct Task(JoinHandle<Result<Finished>>);

impl Drop for Task {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl Chunks {
    fn poll_next(&mut self, cx: &mut Context<'_>) -> Poll<Option<Result<Bytes>>> {
        loop {
            match std::mem::replace(self, Self::Ended) {
                Self::Ready(command) => {
                    let (sender, receiver) = mpsc::unbounded_channel();
                    *self = Self::Running(receiver, Task(tokio::spawn(command.execute(Some(sender)))));
                }
                Self::Running(mut receiver, mut task) => {
                    let chunk = receiver.poll_recv(cx);
                    if let Poll::Ready(None) = chunk {
                        // All of the output has been read. What is left is how the command ended.
                        let Poll::Ready(ended) = task.0.poll_unpin(cx) else {
                            *self = Self::Running(receiver, task);
                            return Poll::Pending;
                        };
                        let result = match ended {
                            Ok(result) => result.and_then(|finished| finished.check()),
                            Err(_) => Err(Error::new("closed", "the command's task ended")),
                        };
                        return Poll::Ready(result.err().map(Err));
                    }
                    *self = Self::Running(receiver, task);
                    return chunk.map(|chunk| chunk.map(Ok));
                }
                Self::Ended => return Poll::Ready(None),
            }
        }
    }
}

/// A command's stdout line by line, from [`Command::lines`]. Dropping it early stops the command.
///
/// Lines come without their endings. If the command fails, its error comes after the last line, unless it has
/// [`nothrow(true)`](Command::nothrow). The result in that error has no stdout.
///
/// ```no_run
/// # async fn example(sandbox: isles::Sandbox) -> isles::Result<()> {
/// let mut lines = sandbox.exec(["npm", "test"]).lines();
/// while let Some(line) = lines.next().await {
///     println!("{}", line?);
/// }
/// # Ok(())
/// # }
/// ```
#[must_use = "the command starts at the first read"]
pub struct Lines {
    chunks: Chunks,
    /// The start of a line that has not ended.
    rest: Vec<u8>,
    complete: VecDeque<String>,
    /// The command's error, while a line that has no ending goes first.
    failure: Option<Error>,
}

impl Lines {
    /// The next line, or `None` after the last.
    pub async fn next(&mut self) -> Option<Result<String>> {
        poll_fn(|cx| Pin::new(&mut *self).poll_next(cx)).await
    }

    /// Complete the last line, if it has no ending.
    fn finish_line(&mut self) {
        if !self.rest.is_empty() {
            let last = std::mem::take(&mut self.rest);
            self.complete.push_back(line(&last));
        }
    }
}

fn line(bytes: &[u8]) -> String {
    let bytes = bytes.strip_suffix(b"\r").unwrap_or(bytes);
    String::from_utf8_lossy(bytes).into_owned()
}

impl Stream for Lines {
    type Item = Result<String>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        loop {
            if let Some(line) = self.complete.pop_front() {
                return Poll::Ready(Some(Ok(line)));
            }
            if let Some(error) = self.failure.take() {
                return Poll::Ready(Some(Err(error)));
            }
            match ready!(self.chunks.poll_next(cx)) {
                Some(Ok(chunk)) => {
                    let mut pieces = chunk.split(|byte| *byte == b'\n');
                    self.rest.extend_from_slice(pieces.next().unwrap_or_default());
                    for piece in pieces {
                        let ended = std::mem::replace(&mut self.rest, piece.to_vec());
                        self.complete.push_back(line(&ended));
                    }
                }
                Some(Err(error)) => {
                    self.failure = Some(error);
                    self.finish_line();
                }
                None if self.rest.is_empty() => return Poll::Ready(None),
                None => self.finish_line(),
            }
        }
    }
}

impl fmt::Debug for Lines {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Lines").finish_non_exhaustive()
    }
}
