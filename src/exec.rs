//! Processes in a sandbox, over one WebSocket to the sandbox's node.
//!
//! The connection carries any number of processes at once. Processes belong to the sandbox, not to the
//! connection: if it drops, they keep running, and the driver reconnects and continues their output where it
//! stopped. The driver is a task that runs while any process is followed.

use std::collections::BTreeMap;
use std::fmt;
use std::future::{Future, IntoFuture};
use std::ops::ControlFlow;
use std::pin::pin;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use bytes::Bytes;
use futures_util::future::BoxFuture;
use futures_util::{SinkExt, StreamExt};
use reqwest::{StatusCode, Upgraded, header};
use serde::Deserialize;
use serde_json::json;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::{Instant, sleep, sleep_until, timeout};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::handshake::{client::generate_key, derive_accept_key};
use tokio_tungstenite::tungstenite::protocol::{Role, WebSocketConfig};
use tokio_tungstenite::tungstenite::{Error as SocketError, Message};

use crate::error::{Error, Result};
use crate::sandbox::{Inner, refusal};
use crate::transport::unreachable;

type Socket = WebSocketStream<Upgraded>;
pub(crate) type Listener = Box<dyn FnMut(Bytes) + Send>;

const STDOUT: u8 = 1;
const HEADER: usize = 13;
/// The node sends output in messages far smaller than this.
const MAX_MESSAGE: usize = 1 << 20;
/// The node refuses messages over 1 MiB.
const INPUT_CHUNK: usize = 64 << 10;
/// An idle connection would keep the sandbox awake.
const IDLE: Duration = Duration::from_millis(100);
const KILL_AFTER: Duration = Duration::from_secs(5);
const HANDSHAKE: Duration = Duration::from_secs(30);
const CLOSING: Duration = Duration::from_secs(1);
const TERM: i32 = 15;
const KILL: i32 = 9;

/// How a process ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Exit {
    /// The exit status, or -1 if a signal killed the process.
    pub code: i32,
    /// The signal that killed the process, or 0.
    pub signal: i32,
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Where a followed process is in its life.
#[derive(Clone)]
enum Phase {
    Starting,
    Running,
    Done(Result<Exit>),
}

/// What a process's handle and the driver both see.
#[derive(Default)]
struct Shared {
    /// The process's ID in the sandbox, or 0 before it has started.
    process: AtomicU64,
    /// The sequence number of the next output.
    cursor: AtomicU64,
    /// Set once the SDK has closed the process's stdin.
    closed: AtomicBool,
    /// Why the process takes no more input.
    refused: Mutex<Option<Error>>,
}

/// A request to the driver.
enum Control {
    Begin(Box<Stream>),
    Signal(u32, i32),
    /// Send TERM, then KILL if the process is still running 5 seconds later.
    Stop(u32),
    Forget(u32),
    Close,
}

/// Stdin for a process: bytes, or its end.
struct Input {
    stream: u32,
    shared: Arc<Shared>,
    data: Option<Bytes>,
    sent: oneshot::Sender<()>,
}

/// The way to a running driver.
#[derive(Clone)]
struct Channel {
    control: mpsc::UnboundedSender<Control>,
    input: mpsc::Sender<Input>,
}

pub(crate) enum Request {
    Spawn {
        argv: Vec<String>,
        env: BTreeMap<String, String>,
        cwd: String,
        user: String,
        stdin: bool,
    },
    Attach {
        process: u64,
        from_seq: u64,
    },
}

#[derive(Default)]
pub(crate) struct Listeners {
    pub(crate) stdout: Option<Listener>,
    pub(crate) stderr: Option<Listener>,
}

#[derive(Default)]
pub(crate) struct Connection {
    channel: Mutex<Option<Channel>>,
    streams: AtomicU32,
}

impl Connection {
    /// Start or attach to a process. The handle's `ready` waits until the node has done so.
    pub(crate) fn begin(sandbox: &Arc<Inner>, request: Request, listeners: Listeners) -> Handle {
        let connection = &sandbox.connection;
        let shared = Arc::new(Shared::default());
        if let Request::Attach { process, from_seq } = request {
            shared.process.store(process, Relaxed);
            shared.cursor.store(from_seq, Relaxed);
        }
        let (report, phase) = watch::channel(Phase::Starting);
        let id = connection.streams.fetch_add(1, Relaxed).wrapping_add(1);
        let mut begin = Control::Begin(Box::new(Stream {
            id,
            request: Some(request),
            shared: shared.clone(),
            phase: report,
            listeners,
            signals: Vec::new(),
            kill_at: None,
        }));
        let mut channel = lock(&connection.channel);
        if let Some(open) = &*channel {
            match open.control.send(begin) {
                Ok(()) => {
                    return Handle {
                        id,
                        shared,
                        phase,
                        channel: open.clone(),
                    };
                }
                // The driver is gone, with the runtime it was on.
                Err(mpsc::error::SendError(unsent)) => begin = unsent,
            }
        }
        let (control, commands) = mpsc::unbounded_channel();
        let (input, inputs) = mpsc::channel(1);
        // The receiver is right here, so this cannot fail.
        let _ = control.send(begin);
        let open = Channel { control, input };
        *channel = Some(open.clone());
        tokio::spawn(
            Driver {
                sandbox: sandbox.clone(),
                streams: Streams::default(),
                commands,
                inputs,
            }
            .run(),
        );
        Handle {
            id,
            shared,
            phase,
            channel: open,
        }
    }

    /// Stop following every process. They keep running in the sandbox.
    pub(crate) fn close(&self) {
        if let Some(open) = lock(&self.channel).take() {
            let _ = open.control.send(Control::Close);
        }
    }
}

/// A followed process, without the drop behavior of [`Process`].
pub(crate) struct Handle {
    id: u32,
    shared: Arc<Shared>,
    phase: watch::Receiver<Phase>,
    channel: Channel,
}

impl Handle {
    async fn reach(&self, wanted: impl FnMut(&Phase) -> bool) -> Phase {
        let mut phase = self.phase.clone();
        match phase.wait_for(wanted).await {
            Ok(phase) => phase.clone(),
            Err(_) => Phase::Done(Err(Error::new("closed", "the connection task ended"))),
        }
    }

    pub(crate) async fn ready(&self) -> Result<()> {
        match self.reach(|phase| !matches!(phase, Phase::Starting)).await {
            Phase::Done(Err(error)) => Err(error),
            _ => Ok(()),
        }
    }

    pub(crate) async fn wait(&self) -> Result<Exit> {
        match self.reach(|phase| matches!(phase, Phase::Done(_))).await {
            Phase::Done(result) => result,
            // `reach` returns only what was asked for.
            _ => Err(Error::lost()),
        }
    }

    pub(crate) fn is_done(&self) -> bool {
        matches!(*self.phase.borrow(), Phase::Done(_)) || self.phase.has_changed().is_err()
    }

    /// Why the process took no more input, if it refused any.
    pub(crate) fn refused(&self) -> Option<Error> {
        lock(&self.shared.refused).clone()
    }

    async fn input(&self, data: Option<Bytes>) -> Result<()> {
        if let Some(error) = self.refused() {
            return Err(error);
        }
        if self.shared.closed.load(Relaxed) {
            return Err(Error::new("stdin_closed", "the process's stdin is closed"));
        }
        let (sent, confirmed) = oneshot::channel();
        let input = Input {
            stream: self.id,
            shared: self.shared.clone(),
            data,
            sent,
        };
        let send = async {
            self.channel.input.send(input).await.map_err(|_| Error::lost())?;
            confirmed.await.map_err(|_| Error::lost())
        };
        tokio::select! {
            biased;
            _ = self.wait() => Err(Error::new("stdin_closed", "the process has exited")),
            result = send => result,
        }
    }

    pub(crate) async fn write(&self, mut data: Bytes) -> Result<()> {
        while !data.is_empty() {
            let chunk = data.split_to(data.len().min(INPUT_CHUNK));
            self.input(Some(chunk)).await?;
        }
        Ok(())
    }

    pub(crate) async fn close_stdin(&self) -> Result<()> {
        self.input(None).await
    }

    fn tell(&self, control: Control) {
        // Without a driver nothing is followed, so there is nothing to tell.
        let _ = self.channel.control.send(control);
    }

    pub(crate) fn stop(&self) {
        self.tell(Control::Stop(self.id));
    }
}

/// A process running in a sandbox, from [`Sandbox::spawn`](crate::Sandbox::spawn) or
/// [`Sandbox::attach`](crate::Sandbox::attach).
///
/// Dropping it stops following the process, which keeps running in the sandbox.
#[must_use = "dropping a process stops following it: call exited() to follow it to its end"]
pub struct Process(Handle);

impl Process {
    /// The process's ID in the sandbox. Pass it to [`Sandbox::attach`](crate::Sandbox::attach) from any program.
    pub fn process_id(&self) -> u64 {
        self.0.shared.process.load(Relaxed)
    }

    /// The sequence number of the last output, if there was any. Attaching from the one after it continues where
    /// this process stopped.
    pub fn last_seq(&self) -> Option<u64> {
        self.0.shared.cursor.load(Relaxed).checked_sub(1)
    }

    /// True once the process exited or the SDK stopped following it.
    pub fn done(&self) -> bool {
        self.0.is_done()
    }

    /// Wait for the process to exit. Fails if the SDK can no longer follow it.
    pub async fn exited(&self) -> Result<Exit> {
        self.0.wait().await
    }

    /// Send bytes to the process's stdin. Needs [`Spawn::stdin`].
    ///
    /// Returns once the bytes are on the connection. If it drops at that moment, they may not arrive.
    pub async fn write(&self, data: impl Into<Bytes>) -> Result<()> {
        self.0.write(data.into()).await
    }

    /// Close the process's stdin. The process then reads end of file.
    pub async fn close_stdin(&self) -> Result<()> {
        self.0.close_stdin().await
    }

    /// Send a signal to the process's process group: 15 is TERM, 9 is KILL, 2 is INT.
    ///
    /// Does not wait for the process to receive it, and does nothing after the process exits.
    pub fn kill(&self, signal: i32) -> Result<()> {
        if !(1..=64).contains(&signal) {
            return Err(Error::new("invalid", "expected a signal from 1 to 64"));
        }
        self.0.tell(Control::Signal(self.0.id, signal));
        Ok(())
    }

    /// Stop following the process, the same as dropping it. It keeps running in the sandbox.
    pub fn detach(self) {}
}

impl Drop for Process {
    fn drop(&mut self) {
        self.0.tell(Control::Forget(self.0.id));
    }
}

impl fmt::Debug for Process {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Process")
            .field("process_id", &self.process_id())
            .finish_non_exhaustive()
    }
}

/// A process to start, from [`Sandbox::spawn`](crate::Sandbox::spawn). Await it to start it.
#[must_use = "a process starts when it is awaited"]
pub struct Spawn {
    sandbox: Arc<Inner>,
    argv: Vec<String>,
    env: BTreeMap<String, String>,
    cwd: String,
    user: String,
    stdin: bool,
    listeners: Listeners,
}

/// A process to follow, from [`Sandbox::attach`](crate::Sandbox::attach). Await it to follow it.
#[must_use = "a process is followed once this is awaited"]
pub struct Attach {
    sandbox: Arc<Inner>,
    process: u64,
    from_seq: u64,
    listeners: Listeners,
}

macro_rules! listeners {
    () => {
        /// Call this with each chunk of stdout as it arrives. It must not block.
        pub fn on_stdout(mut self, mut listener: impl FnMut(&[u8]) + Send + 'static) -> Self {
            self.listeners.stdout = Some(Box::new(move |chunk| listener(&chunk)));
            self
        }

        /// Call this with each chunk of stderr as it arrives. It must not block.
        pub fn on_stderr(mut self, mut listener: impl FnMut(&[u8]) + Send + 'static) -> Self {
            self.listeners.stderr = Some(Box::new(move |chunk| listener(&chunk)));
            self
        }
    };
}
pub(crate) use listeners;

impl Spawn {
    pub(crate) fn new(sandbox: Arc<Inner>, argv: Vec<String>) -> Self {
        Self {
            sandbox,
            argv,
            env: BTreeMap::new(),
            cwd: String::new(),
            user: String::new(),
            stdin: false,
            listeners: Listeners::default(),
        }
    }

    /// Set an environment variable. It overrides the sandbox's.
    pub fn env(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.insert(name.into(), value.into());
        self
    }

    /// Run in this directory, instead of the user's home directory.
    pub fn cwd(mut self, dir: impl Into<String>) -> Self {
        self.cwd = dir.into();
        self
    }

    /// Run as this account, such as `root`.
    pub fn user(mut self, name: impl Into<String>) -> Self {
        self.user = name.into();
        self
    }

    /// Keep the process's stdin open for [`Process::write`].
    pub fn stdin(mut self) -> Self {
        self.stdin = true;
        self
    }

    listeners!();
}

impl Attach {
    pub(crate) fn new(sandbox: Arc<Inner>, process: u64) -> Self {
        Self {
            sandbox,
            process,
            from_seq: 0,
            listeners: Listeners::default(),
        }
    }

    /// Start at this output number, such as the one after an earlier [`Process::last_seq`], instead of the oldest output held.
    pub fn from_seq(mut self, seq: u64) -> Self {
        self.from_seq = seq;
        self
    }

    listeners!();
}

impl fmt::Debug for Spawn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Spawn")
            .field("argv", &self.argv)
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for Attach {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Attach")
            .field("process", &self.process)
            .finish_non_exhaustive()
    }
}

async fn follow(sandbox: Arc<Inner>, request: Request, listeners: Listeners) -> Result<Process> {
    let process = Process(Connection::begin(&sandbox, request, listeners));
    process.0.ready().await?;
    Ok(process)
}

impl IntoFuture for Spawn {
    type Output = Result<Process>;
    type IntoFuture = BoxFuture<'static, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let request = Request::Spawn {
                argv: checked(self.argv)?,
                env: self.env,
                cwd: self.cwd,
                user: self.user,
                stdin: self.stdin,
            };
            follow(self.sandbox, request, self.listeners).await
        })
    }
}

impl IntoFuture for Attach {
    type Output = Result<Process>;
    type IntoFuture = BoxFuture<'static, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        let request = Request::Attach {
            process: self.process,
            from_seq: self.from_seq,
        };
        Box::pin(follow(self.sandbox, request, self.listeners))
    }
}

pub(crate) fn checked(argv: Vec<String>) -> Result<Vec<String>> {
    if argv.is_empty() {
        return Err(Error::new("invalid", "a command needs at least a program to run"));
    }
    Ok(argv)
}

/// A process the driver follows.
struct Stream {
    id: u32,
    /// Taken when it is sent.
    request: Option<Request>,
    shared: Arc<Shared>,
    phase: watch::Sender<Phase>,
    listeners: Listeners,
    /// Signals to send once connected.
    signals: Vec<i32>,
    kill_at: Option<Instant>,
}

impl Stream {
    fn finish(self, result: Result<Exit>) {
        // The listeners hold the other end of a reader's channel: it must see the end before the result.
        drop(self.listeners);
        self.phase.send_replace(Phase::Done(result));
    }

    /// Start the process, or follow it again on a new connection.
    fn open(&mut self, out: &Outgoing) {
        let id = self.id;
        let attach =
            |process: u64, from_seq: u64| json!({ "op": "attach", "id": id, "process": process, "from_seq": from_seq });
        match self.request.take() {
            Some(Request::Spawn {
                argv,
                env,
                cwd,
                user,
                stdin,
            }) => out.op(&json!({
                "op": "spawn", "id": id, "argv": argv, "env": env, "cwd": cwd, "stdin": stdin, "user": user,
            })),
            Some(Request::Attach { process, from_seq }) => out.op(&attach(process, from_seq)),
            None => {
                out.op(&attach(
                    self.shared.process.load(Relaxed),
                    self.shared.cursor.load(Relaxed),
                ));
                if self.shared.closed.load(Relaxed) {
                    // The end of stdin may have been lost with the last connection.
                    out.op(&json!({ "op": "close_stdin", "id": id }));
                }
            }
        }
        for signal in self.signals.drain(..) {
            out.signal(id, signal);
        }
    }

    fn signal(&mut self, signal: i32, out: Option<&Outgoing>) {
        match out {
            Some(out) => out.signal(self.id, signal),
            None => self.signals.push(signal),
        }
    }
}

/// Messages waiting for the socket, ahead of any stdin.
struct Outgoing(mpsc::UnboundedSender<Message>);

impl Outgoing {
    fn send(&self, message: Message) {
        // The writer holds the receiver for as long as the socket works.
        let _ = self.0.send(message);
    }

    fn op(&self, op: &serde_json::Value) {
        self.send(Message::text(op.to_string()));
    }

    fn signal(&self, id: u32, signal: i32) {
        self.op(&json!({ "op": "signal", "id": id, "signal": signal }));
    }
}

#[derive(Deserialize)]
#[serde(tag = "ev", rename_all = "snake_case")]
enum Event {
    Started {
        id: u32,
        process: u64,
    },
    Exit {
        id: u32,
        code: i32,
        signal: i32,
    },
    Error {
        id: u32,
        code: Option<String>,
        message: Option<String>,
    },
    StdinRefused {
        id: u32,
        code: Option<String>,
        message: Option<String>,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Default)]
struct Streams(BTreeMap<u32, Stream>);

impl Streams {
    fn finish(&mut self, id: u32, result: Result<Exit>) {
        if let Some(stream) = self.0.remove(&id) {
            stream.finish(result);
        }
    }

    fn fail(&mut self, error: &Error) {
        for stream in std::mem::take(&mut self.0).into_values() {
            stream.finish(Err(error.clone()));
        }
    }

    /// Carry out a request from a handle. Without a connection, it takes effect once there is one.
    fn handle(&mut self, control: Control, out: Option<&Outgoing>) -> ControlFlow<()> {
        match control {
            Control::Begin(mut stream) => {
                if let Some(out) = out {
                    stream.open(out);
                }
                self.0.insert(stream.id, *stream);
            }
            Control::Signal(id, signal) => {
                if let Some(stream) = self.0.get_mut(&id) {
                    stream.signal(signal, out);
                }
            }
            Control::Stop(id) => match self.0.get_mut(&id) {
                Some(stream) if stream.request.is_some() => {
                    self.finish(id, Err(Error::new("cancelled", "stopped before it started")));
                }
                Some(stream) if stream.kill_at.is_none() => {
                    stream.signal(TERM, out);
                    stream.kill_at = Some(Instant::now() + KILL_AFTER);
                }
                _ => {}
            },
            Control::Forget(id) => {
                self.0.remove(&id);
            }
            Control::Close => {
                self.fail(&Error::new("closed", "the connection to the sandbox is closed"));
                return ControlFlow::Break(());
            }
        }
        ControlFlow::Continue(())
    }

    fn next_kill(&self) -> Option<Instant> {
        self.0.values().filter_map(|stream| stream.kill_at).min()
    }

    fn kill_overdue(&mut self, out: &Outgoing) {
        let now = Instant::now();
        for stream in self.0.values_mut() {
            if stream.kill_at.is_some_and(|at| at <= now) {
                // A process that survives this is asked again, in case the signal was lost.
                stream.kill_at = Some(now + KILL_AFTER);
                stream.signal(KILL, Some(out));
            }
        }
    }

    /// Fail the processes that cannot be found again: the node never confirmed that they started.
    fn disconnected(&mut self) {
        let unconfirmed = |stream: &Stream| stream.request.is_none() && stream.shared.process.load(Relaxed) == 0;
        let lost: Vec<u32> = self
            .0
            .values()
            .filter(|stream| unconfirmed(stream))
            .map(|stream| stream.id)
            .collect();
        for id in lost {
            let message = "the connection dropped while the process was starting";
            self.finish(id, Err(Error::new("unreachable", message)));
        }
    }

    /// Read a message from the node. Returns `None` if it is malformed.
    fn receive(&mut self, message: &Message) -> Option<()> {
        match message {
            Message::Text(text) => self.event(serde_json::from_str(text).ok()?),
            Message::Binary(frame) => self.output(frame)?,
            _ => {}
        }
        Some(())
    }

    fn event(&mut self, event: Event) {
        match event {
            Event::Started { id, process } => {
                if let Some(stream) = self.0.get(&id) {
                    stream.shared.process.store(process, Relaxed);
                    stream.phase.send_replace(Phase::Running);
                }
            }
            Event::Exit { id, code, signal } => self.finish(id, Ok(Exit { code, signal })),
            Event::Error { id, code, message } => {
                let code = code.unwrap_or_else(|| "exec_failed".into());
                let running = |stream: &Stream| matches!(*stream.phase.borrow(), Phase::Running);
                if code == "stdin_closed" && self.0.get(&id).is_some_and(running) {
                    // A signal arrived after the process exited. Its exit is on the way.
                    return;
                }
                let message = message.unwrap_or_else(|| "the node could not run the process".into());
                self.finish(id, Err(Error::new(&code, message)));
            }
            Event::StdinRefused { id, code, message } => {
                if let Some(stream) = self.0.get(&id) {
                    let code = code.unwrap_or_else(|| "stdin_closed".into());
                    let message = message.unwrap_or_else(|| "the process takes no input".into());
                    lock(&stream.shared.refused).get_or_insert_with(|| Error::new(&code, message));
                }
            }
            Event::Unknown => {}
        }
    }

    fn output(&mut self, frame: &Bytes) -> Option<()> {
        let (id, rest) = frame.split_first_chunk()?;
        let (channel, rest) = rest.split_first()?;
        let seq = u64::from_be_bytes(*rest.first_chunk()?);
        let Some(stream) = self.0.get_mut(&u32::from_be_bytes(*id)) else {
            return Some(());
        };
        if seq < stream.shared.cursor.load(Relaxed) {
            return Some(());
        }
        stream.shared.cursor.store(seq.saturating_add(1), Relaxed);
        let listener = if *channel == STDOUT {
            &mut stream.listeners.stdout
        } else {
            &mut stream.listeners.stderr
        };
        if let Some(listener) = listener {
            listener(frame.slice(HEADER..));
        }
        Some(())
    }
}

/// Why a connection ended.
enum End {
    /// No process is followed any more, and the next one starts a new driver.
    Idle,
    /// The connection was closed on purpose.
    Closed,
    Dropped,
    /// The node sent a message the SDK cannot read.
    Unreadable,
}

/// Follows a sandbox's processes until there are none left.
struct Driver {
    sandbox: Arc<Inner>,
    streams: Streams,
    commands: mpsc::UnboundedReceiver<Control>,
    inputs: mpsc::Receiver<Input>,
}

impl Driver {
    async fn run(mut self) {
        let mut again = false;
        loop {
            let failure = match self.connect(again).await {
                ControlFlow::Break(()) => return,
                ControlFlow::Continue(Ok(Some(socket))) => match self.session(socket).await {
                    End::Idle | End::Closed => return,
                    End::Dropped => None,
                    // Connecting again would only receive the same message again.
                    End::Unreadable => Some(Error::new(
                        "invalid_response",
                        "the sandbox's node sent a message the SDK cannot read",
                    )),
                },
                ControlFlow::Continue(Ok(None)) => None,
                ControlFlow::Continue(Err(error)) => Some(error),
            };
            again = failure.is_none();
            match failure {
                Some(error) => self.streams.fail(&error),
                None => self.streams.disconnected(),
            }
            if self.streams.0.is_empty() {
                if retire(&self.sandbox, &self.commands) {
                    return;
                }
                again = false;
            }
        }
    }

    /// Connect to the node while there is a process to follow. Breaks if the connection was closed on purpose.
    async fn connect(&mut self, again: bool) -> ControlFlow<(), Result<Option<Socket>>> {
        while let Ok(control) = self.commands.try_recv() {
            self.streams.handle(control, None)?;
        }
        let mut dialing = pin!(dial(&self.sandbox, again));
        while !self.streams.0.is_empty() {
            tokio::select! {
                result = &mut dialing => return ControlFlow::Continue(result.map(Some)),
                control = self.commands.recv() => match control {
                    Some(control) => self.streams.handle(control, None)?,
                    None => return ControlFlow::Break(()),
                },
            }
        }
        ControlFlow::Continue(Ok(None))
    }

    /// Follow the processes over one connection.
    async fn session(&mut self, socket: Socket) -> End {
        let Self {
            sandbox,
            streams,
            commands,
            inputs,
        } = self;
        let (sink, mut source) = socket.split();
        let (sender, outgoing) = mpsc::unbounded_channel();
        let out = Outgoing(sender);
        for stream in streams.0.values_mut() {
            stream.open(&out);
        }
        // Sending and receiving do not wait for each other, or a full buffer on both sides would stop both.
        let mut writer = pin!(transmit(sink, outgoing, inputs));
        let mut idle: Option<Instant> = None;
        let end = loop {
            idle = match streams.0.is_empty() {
                true => idle.or_else(|| Some(Instant::now() + IDLE)),
                false => None,
            };
            let wake = idle.or_else(|| streams.next_kill());
            tokio::select! {
                _ = &mut writer => return End::Dropped,
                message = source.next() => match message {
                    Some(Ok(Message::Close(_))) | None => return End::Dropped,
                    Some(Ok(message)) => if streams.receive(&message).is_none() {
                        return End::Unreadable;
                    },
                    Some(Err(SocketError::Capacity(_) | SocketError::Utf8(_))) => return End::Unreadable,
                    Some(Err(_)) => return End::Dropped,
                },
                control = commands.recv() => match control {
                    Some(control) => if streams.handle(control, Some(&out)).is_break() {
                        break End::Closed;
                    },
                    None => break End::Closed,
                },
                () = sleep_until(wake.unwrap_or_else(Instant::now)), if wake.is_some() => {
                    if idle.take().is_none() {
                        streams.kill_overdue(&out);
                    } else if retire(sandbox, commands) {
                        break End::Idle;
                    }
                }
            }
        };
        out.send(Message::Close(None));
        let _ = timeout(CLOSING, writer).await;
        end
    }
}

/// Take a driver with nothing to do out of use. Returns false if a request arrived just before.
fn retire(sandbox: &Inner, commands: &mpsc::UnboundedReceiver<Control>) -> bool {
    // Requests are sent under this lock. While none waits here, not even one to close, the channel is this driver's.
    let mut channel = lock(&sandbox.connection.channel);
    let idle = commands.is_empty();
    if idle {
        *channel = None;
    }
    idle
}

/// Write messages and stdin to the socket until it fails or is closed.
async fn transmit(
    mut sink: impl futures_util::Sink<Message, Error = SocketError> + Unpin,
    mut outgoing: mpsc::UnboundedReceiver<Message>,
    inputs: &mut mpsc::Receiver<Input>,
) -> Result<(), SocketError> {
    loop {
        tokio::select! {
            biased;
            message = outgoing.recv() => match message {
                Some(message) => {
                    let closing = message.is_close();
                    sink.send(message).await?;
                    if closing {
                        return Ok(());
                    }
                }
                None => return Ok(()),
            },
            Some(input) = inputs.recv() => {
                let message = match input.data {
                    Some(data) => {
                        let mut frame = Vec::with_capacity(4 + data.len());
                        frame.extend(input.stream.to_be_bytes());
                        frame.extend(data);
                        Message::binary(frame)
                    }
                    None => {
                        input.shared.closed.store(true, Relaxed);
                        Message::text(json!({ "op": "close_stdin", "id": input.stream }).to_string())
                    }
                };
                sink.send(message).await?;
                let _ = input.sent.send(());
            }
        }
    }
}

fn is_transient(error: &Error) -> bool {
    matches!(error.code(), "unreachable" | "timeout") || error.status() >= 500 || error.status() == 429
}

/// Connect to the sandbox's node, with a fresh token for each try after the first.
async fn dial(sandbox: &Arc<Inner>, again: bool) -> Result<Socket> {
    let mut last = Error::lost();
    for attempt in 0..if again { 5 } else { 2 } {
        if again || attempt > 0 {
            sleep(Duration::from_millis(200 << attempt)).await;
        }
        let access = match sandbox.access(again || attempt > 0).await {
            Ok(access) => access,
            Err(error) if is_transient(&error) => {
                last = error;
                continue;
            }
            Err(error) => return Err(error),
        };
        let connected = timeout(HANDSHAKE, handshake(sandbox, &access.url, &access.token)).await;
        match connected.unwrap_or_else(|_| Err(Error::new("timeout", "the sandbox's node did not answer in time"))) {
            Ok(socket) => return Ok(socket),
            // The token expired, or the sandbox moved to another node.
            Err(error) if is_transient(&error) || error.status() == 401 => last = error,
            Err(error) => return Err(error),
        }
    }
    Err(last)
}

fn handshake<'a>(sandbox: &'a Inner, url: &'a str, token: &'a str) -> impl Future<Output = Result<Socket>> + Send + 'a {
    const NODE: &str = "the sandbox's node";
    async move {
        let key = generate_key();
        let request = sandbox.client.transport().sockets().get(format!("{url}/v1/exec"));
        let response = request
            .bearer_auth(token)
            .header(header::CONNECTION, "Upgrade")
            .header(header::UPGRADE, "websocket")
            .header(header::SEC_WEBSOCKET_VERSION, "13")
            .header(header::SEC_WEBSOCKET_KEY, &key)
            .send()
            .await
            .map_err(|error| unreachable(&error, NODE))?;
        if response.status() != StatusCode::SWITCHING_PROTOCOLS {
            return Err(refusal(response, "node_error").await);
        }
        let accept = response.headers().get(header::SEC_WEBSOCKET_ACCEPT);
        if accept.is_none_or(|accept| accept.as_bytes() != derive_accept_key(key.as_bytes()).as_bytes()) {
            return Err(Error::new(
                "invalid_response",
                "the sandbox's node did not open a WebSocket",
            ));
        }
        let stream = response.upgrade().await.map_err(|error| unreachable(&error, NODE))?;
        let config = WebSocketConfig::default()
            .max_message_size(Some(MAX_MESSAGE))
            .max_frame_size(Some(MAX_MESSAGE));
        Ok(WebSocketStream::from_raw_socket(stream, Role::Client, Some(config)).await)
    }
}
