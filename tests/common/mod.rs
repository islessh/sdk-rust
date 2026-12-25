//! A fake API and sandbox node on one local port.

#![allow(dead_code, reason = "each test file uses its own part")]

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Request, State};
use axum::http::{Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use futures_util::{SinkExt, StreamExt};
use isles::{Isles, Sandbox};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, watch};
use tokio::time::sleep;

const STDOUT: u8 = 1;
const STDERR: u8 = 2;

pub struct Recorded {
    pub method: Method,
    /// As sent, with its percent-encoding.
    pub path: String,
    pub query: BTreeMap<String, String>,
    pub authorization: String,
    pub body: Bytes,
}

impl Recorded {
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_default()
    }

    /// Such as `GET /v1/sandboxes`.
    pub fn line(&self) -> String {
        format!("{} {}", self.method, self.path)
    }
}

type Answer = Box<dyn Fn(&Recorded) -> Option<(u16, Value)> + Send + Sync>;

struct Shared {
    url: String,
    answer: Answer,
    requests: Mutex<Vec<Recorded>>,
    files: Mutex<HashMap<String, Bytes>>,
    ops: Mutex<Vec<Value>>,
    stdin_frames: Mutex<Vec<usize>>,
    connections: Mutex<Vec<String>>,
    processes: Mutex<Vec<Arc<Running>>>,
}

pub struct Fake(Arc<Shared>);

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap()
}

/// A sandbox as the API returns it, with these fields changed.
pub fn sandbox_json(name: &str, changes: Value) -> Value {
    let mut info = json!({
        "name": name,
        "id": format!("machine-{name}"),
        "state": "running",
        "revision": 1,
        "operation": null,
        "operation_id": null,
        "health": "healthy",
        "inactive_since": null,
        "host": format!("{name}.isles.run"),
        "url_token": "tok/en",
        "ports": [],
        "ssh": { "host": "ssh.isles.run", "port": 22, "user": name, "host_keys": [] },
        "egress": { "mode": "open" },
        "idle_timeout": 0,
        "size": 1,
        "vcpus": 2,
        "memory_mib": 4096,
        "created_at": "2026-01-01T00:00:00Z",
        "environment": "default",
        "environment_outdated": false,
        "archived": false,
        "unit_hour_micros": 0,
        "spend_cap_micros": null,
        "stopped_for": null,
        "node": { "url": "http://127.0.0.1:9", "token": "node-token", "expires_at": 4_000_000_000_i64 },
        "a_field_added_later": true,
    });
    for (key, value) in changes.as_object().unwrap() {
        info[key] = value.clone();
    }
    info
}

impl Fake {
    /// Answers every API request with a sandbox whose node is this server.
    pub async fn start() -> Self {
        Self::answering(|_| None).await
    }

    /// Answers API requests with `answer`, and with a sandbox where it returns `None`.
    pub async fn answering(answer: impl Fn(&Recorded) -> Option<(u16, Value)> + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let shared = Arc::new(Shared {
            url: format!("http://{}", listener.local_addr().unwrap()),
            answer: Box::new(answer),
            requests: Mutex::default(),
            files: Mutex::default(),
            ops: Mutex::default(),
            stdin_frames: Mutex::default(),
            connections: Mutex::default(),
            processes: Mutex::default(),
        });
        let app = Router::new()
            .route("/v1/exec", get(exec))
            .fallback(respond)
            .with_state(shared.clone());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self(shared)
    }

    pub fn client(&self) -> Isles {
        Isles::builder()
            .api_key("isl_test")
            .api_url(&self.0.url)
            .build()
            .unwrap()
    }

    pub async fn sandbox(&self) -> Sandbox {
        self.client().get("web").await.unwrap()
    }

    pub fn requests(&self) -> MutexGuard<'_, Vec<Recorded>> {
        lock(&self.0.requests)
    }

    pub fn lines(&self) -> Vec<String> {
        self.requests().iter().map(Recorded::line).collect()
    }

    /// The messages of this kind that the node received.
    pub fn ops(&self, kind: &str) -> Vec<Value> {
        lock(&self.0.ops)
            .iter()
            .filter(|op| op["op"] == kind)
            .cloned()
            .collect()
    }

    /// Wait for the node to receive this signal.
    pub async fn signalled(&self, signal: i32) {
        let received = async {
            while !self.ops("signal").iter().any(|op| op["signal"] == signal) {
                sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(5), received)
            .await
            .expect("the signal did not arrive");
    }

    pub fn stdin_frames(&self) -> Vec<usize> {
        lock(&self.0.stdin_frames).clone()
    }

    /// The credentials of each WebSocket opened.
    pub fn connections(&self) -> Vec<String> {
        lock(&self.0.connections).clone()
    }
}

fn authorization(headers: &header::HeaderMap) -> String {
    headers
        .get(header::AUTHORIZATION)
        .map(|value| value.to_str().unwrap().to_owned())
        .unwrap_or_default()
}

async fn respond(State(shared): State<Arc<Shared>>, request: Request<Body>) -> Response {
    let (parts, body) = request.into_parts();
    let url = reqwest::Url::parse(&format!("http://fake{}", parts.uri)).unwrap();
    let request = Recorded {
        method: parts.method,
        path: url.path().to_owned(),
        query: url.query_pairs().into_owned().collect(),
        authorization: authorization(&parts.headers),
        body: axum::body::to_bytes(body, usize::MAX).await.unwrap(),
    };
    let answered = (shared.answer)(&request);
    let response = if let Some((status, body)) = answered {
        // A text answer is not JSON, as from a proxy.
        let text = body.as_str().map_or_else(|| body.to_string(), str::to_owned);
        (StatusCode::from_u16(status).unwrap(), text).into_response()
    } else if request.path == "/v1/files" {
        let path = request.query["path"].clone();
        if request.method == Method::PUT {
            lock(&shared.files).insert(path, request.body.clone());
            StatusCode::OK.into_response()
        } else {
            match lock(&shared.files).get(&path) {
                Some(data) => data.clone().into_response(),
                None => (StatusCode::NOT_FOUND, "no such file\n").into_response(),
            }
        }
    } else {
        let node = json!({ "url": shared.url, "token": "node-token", "expires_at": 4_000_000_000_i64 });
        sandbox_json("web", json!({ "node": node })).to_string().into_response()
    };
    lock(&shared.requests).push(request);
    response
}

/// A process: its output so far, and the sockets that follow it.
struct Running {
    number: u64,
    state: Mutex<Output>,
    stdin: Mutex<Vec<u8>>,
    stdin_closed: watch::Sender<bool>,
    signal: watch::Sender<i32>,
}

#[derive(Default)]
struct Output {
    chunks: Vec<(u8, Vec<u8>)>,
    exit: Option<(i32, i32)>,
    followers: Vec<(u64, mpsc::UnboundedSender<Message>)>,
}

fn event(event: Value) -> Message {
    Message::text(event.to_string())
}

fn frame(stream: u64, channel: u8, seq: usize, data: &[u8]) -> Message {
    let mut frame = u32::try_from(stream).unwrap().to_be_bytes().to_vec();
    frame.push(channel);
    frame.extend((seq as u64).to_be_bytes());
    frame.extend(data);
    Message::binary(frame)
}

fn exited(stream: u64, (code, signal): (i32, i32)) -> Message {
    event(json!({ "ev": "exit", "id": stream, "code": code, "signal": signal }))
}

impl Running {
    fn new(number: u64) -> Arc<Self> {
        Arc::new(Self {
            number,
            state: Mutex::default(),
            stdin: Mutex::default(),
            stdin_closed: watch::Sender::new(false),
            signal: watch::Sender::new(0),
        })
    }

    /// Send the output from `from_seq` on, then what follows.
    fn follow(&self, stream: u64, from_seq: usize, socket: &mpsc::UnboundedSender<Message>) {
        let mut state = lock(&self.state);
        let _ = socket.send(event(json!({ "ev": "started", "id": stream, "process": self.number })));
        for (seq, (channel, data)) in (1..).zip(&state.chunks) {
            if seq >= from_seq {
                let _ = socket.send(frame(stream, *channel, seq, data));
            }
        }
        match state.exit {
            Some(exit) => drop(socket.send(exited(stream, exit))),
            None => state.followers.push((stream, socket.clone())),
        }
    }

    fn emit(&self, channel: u8, data: impl Into<Vec<u8>>) {
        let mut state = lock(&self.state);
        let data = data.into();
        state.chunks.push((channel, data.clone()));
        let seq = state.chunks.len();
        state
            .followers
            .retain(|(stream, socket)| socket.send(frame(*stream, channel, seq, &data)).is_ok());
    }

    fn finish(&self, code: i32, signal: i32) {
        let mut state = lock(&self.state);
        state.exit = Some((code, signal));
        for (stream, socket) in state.followers.drain(..) {
            let _ = socket.send(exited(stream, (code, signal)));
        }
    }

    async fn signalled(&self, wanted: impl FnMut(&i32) -> bool) -> i32 {
        *self.signal.subscribe().wait_for(wanted).await.unwrap()
    }

    async fn program(self: Arc<Self>, op: Value, socket: mpsc::UnboundedSender<Message>) {
        let argv: Vec<&str> = op["argv"]
            .as_array()
            .unwrap()
            .iter()
            .map(|arg| arg.as_str().unwrap())
            .collect();
        match argv[0] {
            "echo" => self.emit(STDOUT, argv[1..].join(" ") + "\n"),
            // Prints its script.
            "sh" => self.emit(STDOUT, *argv.last().unwrap()),
            "options" => {
                let seen = json!({ "env": op["env"], "cwd": op["cwd"], "user": op["user"] });
                self.emit(STDOUT, seen.to_string());
            }
            "cat" => {
                self.stdin_closed.subscribe().wait_for(|closed| *closed).await.unwrap();
                let data = lock(&self.stdin).clone();
                self.emit(STDOUT, data);
            }
            "fail" => {
                self.emit(STDERR, "nope\n");
                return self.finish(3, 0);
            }
            "ticks" | "sleep" => {
                if argv[0] == "ticks" {
                    // The second line comes in two pieces.
                    for piece in ["line 1\nli", "ne 2\r\n", "line 3\n"] {
                        self.emit(STDOUT, piece);
                    }
                }
                let signal = self.signalled(|signal| *signal != 0).await;
                return self.finish(-1, signal);
            }
            "stubborn" => {
                let signal = self.signalled(|signal| *signal == 9).await;
                return self.finish(-1, signal);
            }
            "junk" => return drop(socket.send(Message::text("[]"))),
            "drop" => {
                self.emit(STDOUT, "before\n");
                let _ = socket.send(Message::Close(None));
                sleep(Duration::from_millis(100)).await;
                self.emit(STDOUT, "after\n");
                sleep(Duration::from_millis(500)).await;
                self.emit(STDOUT, "later\n");
            }
            other => panic!("no fake program {other}"),
        }
        self.finish(0, 0);
    }
}

async fn exec(State(shared): State<Arc<Shared>>, headers: header::HeaderMap, upgrade: WebSocketUpgrade) -> Response {
    lock(&shared.connections).push(authorization(&headers));
    upgrade.on_upgrade(|socket| serve(shared, socket))
}

async fn serve(shared: Arc<Shared>, socket: WebSocket) {
    let (mut sink, mut source) = socket.split();
    let (sender, mut outgoing) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Some(message) = outgoing.recv().await {
            let closing = matches!(message, Message::Close(_));
            if sink.send(message).await.is_err() || closing {
                return;
            }
        }
    });
    let mut streams: HashMap<u64, Arc<Running>> = HashMap::new();
    while let Some(Ok(message)) = source.next().await {
        let op: Value = match message {
            Message::Binary(data) => {
                let (stream, data) = data.split_first_chunk().unwrap();
                lock(&shared.stdin_frames).push(data.len());
                lock(&streams[&u64::from(u32::from_be_bytes(*stream))].stdin).extend(data);
                continue;
            }
            Message::Text(text) => serde_json::from_str(&text).unwrap(),
            _ => continue,
        };
        lock(&shared.ops).push(op.clone());
        let stream = op["id"].as_u64().unwrap();
        match op["op"].as_str().unwrap() {
            "spawn" if op["argv"][0] == "missing" => {
                let _ = sender.send(event(
                    json!({ "ev": "error", "id": stream, "message": "no such program" }),
                ));
            }
            "spawn" => {
                let running = {
                    let mut processes = lock(&shared.processes);
                    let running = Running::new(processes.len() as u64 + 1);
                    processes.push(running.clone());
                    running
                };
                streams.insert(stream, running.clone());
                running.follow(stream, 0, &sender);
                tokio::spawn(running.program(op, sender.clone()));
            }
            "attach" => {
                let number = usize::try_from(op["process"].as_u64().unwrap()).unwrap();
                let running = lock(&shared.processes)[number - 1].clone();
                streams.insert(stream, running.clone());
                running.follow(
                    stream,
                    usize::try_from(op["from_seq"].as_u64().unwrap()).unwrap(),
                    &sender,
                );
            }
            "signal" => {
                let signal = i32::try_from(op["signal"].as_i64().unwrap()).unwrap();
                streams[&stream].signal.send_replace(signal);
            }
            "close_stdin" => drop(streams[&stream].stdin_closed.send_replace(true)),
            other => panic!("unknown op {other}"),
        }
    }
}
