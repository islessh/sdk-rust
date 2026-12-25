//! The client and sandbox handles against a fake API.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

use common::{Fake, sandbox_json};
use isles::api;
use isles::{
    AgentChoice, CreateConnectionOptions, CreateKeyOptions, Egress, Health, Isles, Operation, Permission, Port, State,
    UsageDaysOptions,
};
use serde_json::{Value, json};

#[tokio::test]
async fn creating_sends_only_the_given_options() {
    let fake = Fake::start().await;
    let client = fake.client();
    let sandbox = client.sandbox("web").size(2).egress(Egress::deny()).await.unwrap();
    assert_eq!(sandbox.name(), "web");
    client.create().await.unwrap();

    let requests = fake.requests();
    assert_eq!(requests[0].line(), "PUT /v1/sandboxes/web");
    assert_eq!(requests[0].authorization, "Bearer isl_test");
    assert_eq!(requests[0].json(), json!({ "size": 2, "egress": { "mode": "deny" } }));
    assert_eq!(requests[1].line(), "POST /v1/sandboxes");
    assert_eq!(requests[1].json(), json!({}));
}

#[tokio::test]
async fn names_are_escaped_in_paths() {
    let fake = Fake::start().await;
    fake.client().get("a/b").await.unwrap();
    assert_eq!(fake.lines(), ["GET /v1/sandboxes/a%2Fb"]);
    assert_eq!(fake.client().get("..").await.unwrap_err().code(), "invalid");
}

#[tokio::test]
async fn responses_decode_even_with_values_added_later() {
    let ports = json!([
        { "port": 80, "kind": "https", "url": "https://web--80.isles.run/" },
        { "port": 53, "kind": "raw", "address": "web.isles.run:14021", "public_port": 14021 },
        { "port": 1, "kind": "carrier-pigeon" },
    ]);
    let info = sandbox_json("web", json!({ "ports": ports, "operation": "teleport" }));
    let fake = Fake::answering(move |_| Some((200, info.clone()))).await;
    let info = fake.sandbox().await.info();
    assert!(matches!(info.ports[0], Port::Https { port: 80, .. }));
    assert!(matches!(info.ports[1], Port::Raw { public_port: 14021, .. }));
    assert!(matches!(info.ports[2], Port::Unknown));
    assert_eq!(info.operation, Some(Operation::Unknown));
    assert_eq!(info.ssh.user, "web");
}

#[tokio::test]
async fn errors_carry_their_details() {
    let fake = Fake::answering(|request| {
        Some(match request.path.as_str() {
            "/v1/sandboxes/limited" => (
                429,
                json!({ "error": { "code": "rate_limited", "message": "slow down", "request_id": "log1", "retry_after": 4 } }),
            ),
            _ => (502, json!("bad gateway")),
        })
    })
    .await;
    let client = fake.client();
    let isles::Error::Isles(error) = client.get("limited").await.unwrap_err() else {
        panic!("expected an API error");
    };
    assert_eq!((error.code.as_str(), error.status), ("rate_limited", 429));
    assert_eq!(
        (error.request_id.as_deref(), error.retry_after),
        (Some("log1"), Some(4))
    );
    let error = client.get("other").await.unwrap_err();
    assert_eq!(
        (error.code(), error.status(), error.to_string().as_str()),
        ("api_error", 502, "bad gateway")
    );
}

#[tokio::test]
async fn an_unreachable_api_is_an_error() {
    // Nothing listens on a port that was just given back.
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let client = Isles::builder()
        .api_key("key")
        .api_url(format!("http://127.0.0.1:{port}"))
        .build()
        .unwrap();
    let error = client.list().await.unwrap_err();
    assert_eq!((error.code(), error.status()), ("unreachable", 0));
}

#[tokio::test]
async fn credentials_stay_out_of_debug_output_and_plain_http() {
    let node = json!({ "url": "http://node.example", "token": "node-token", "expires_at": 4_000_000_000_i64 });
    let info = sandbox_json("web", json!({ "node": node }));
    let fake = Fake::answering(move |_| Some((200, info.clone()))).await;
    let sandbox = fake.sandbox().await;
    let shown = format!("{:?} {:?} {:?}", fake.client(), sandbox, sandbox.info());
    for secret in ["isl_test", "node-token", "tok/en"] {
        assert!(!shown.contains(secret), "{shown}");
    }
    assert_eq!(sandbox.read("/x").await.unwrap_err().code(), "invalid");
}

#[tokio::test]
async fn bodies_tell_absent_from_null() {
    let agent = json!({
        "name": "codex", "title": "Codex", "command": "codex", "sign_in_command": null,
        "connection": null, "model": null, "ready": false, "accepts": [],
    });
    let variable = json!({ "name": "TOKEN", "kind": "secret", "value": null, "created_at": "", "updated_at": "" });
    let key = json!({
        "id": "k", "name": "ci", "prefix": "isl_", "created_at": "", "last_used_at": null, "expires_at": null,
        "permissions": ["sandboxes:read"], "sandboxes": null, "environments": null, "key": "isl_secret",
    });
    let diff =
        json!({ "from": 1, "to": 2, "added": [{ "name": "A", "kind": "variable" }], "changed": [], "removed": [] });
    let fake = Fake::answering(move |request| {
        let answer: &Value = match request.path.as_str() {
            "/v1/agents/codex" => &agent,
            "/v1/environments/default/env/TOKEN" => &variable,
            "/v1/keys" => &key,
            "/v1/environments/staging/diff" => &diff,
            _ => return None,
        };
        Some((200, answer.clone()))
    })
    .await;
    let client = fake.client();
    let no_model = AgentChoice {
        model: Some(None),
        ..AgentChoice::default()
    };
    client.agents().set("codex", &no_model).await.unwrap();
    client.agents().use_connection("codex", "chatgpt").await.unwrap();
    assert_eq!(client.env().set_secret("TOKEN", "x").await.unwrap().value, None);
    let new = CreateKeyOptions {
        permissions: vec![Permission::SandboxesRead],
        ..CreateKeyOptions::default()
    };
    let issued = client.create_key("ci", new).await.unwrap();
    assert_eq!(issued.key, "isl_secret");
    assert!(!format!("{issued:?}").contains("isl_secret"));
    assert_eq!(
        client.environment("staging").diff(1, 2).await.unwrap().added[0].name,
        "A"
    );
    fake.sandbox().await.set_spend_cap(None).await.unwrap();

    let requests = fake.requests();
    assert_eq!(requests[0].json(), json!({ "model": null }));
    assert_eq!(requests[1].json(), json!({ "connection": "chatgpt" }));
    assert_eq!(requests[2].json(), json!({ "kind": "secret", "value": "x" }));
    assert_eq!(
        requests[3].json(),
        json!({ "name": "ci", "permissions": ["sandboxes:read"] })
    );
    assert_eq!(
        (requests[4].query["from"].as_str(), requests[4].query["to"].as_str()),
        ("1", "2")
    );
    assert_eq!(requests.last().unwrap().json(), json!({ "spend_cap_micros": null }));
}

#[tokio::test]
async fn a_new_connection_is_attached_unless_told_not_to() {
    let connection = json!({
        "agents": [], "blocked": false, "created_at": "", "environments": [], "expires_at": null, "format": "",
        "github": null, "header": "", "hosts": [], "id": "c", "mcp": null, "name": "stripe", "needs_sign_in": false,
        "preset": "custom", "sign_in": null, "status": "ready", "updated_at": "", "url": "", "variables": {},
    });
    let fake = Fake::answering(move |_| Some((200, connection.clone()))).await;
    let connections = fake.client().connections();
    connections
        .create("stripe", "sk", CreateConnectionOptions::default())
        .await
        .unwrap();
    let alone = CreateConnectionOptions {
        attach: false,
        ..CreateConnectionOptions::default()
    };
    connections.create("stripe", "sk", alone).await.unwrap();
    let attached = "PUT /v1/environments/default/connections/stripe";
    assert_eq!(fake.lines(), ["POST /v1/connections", attached, "POST /v1/connections"]);
    assert_eq!(
        fake.requests()[0].json(),
        json!({ "name": "stripe", "secret": "sk", "preset": "custom" })
    );
}

#[tokio::test]
async fn query_parameters_are_sent() {
    let fake = Fake::answering(|_| Some((500, json!("unused")))).await;
    let query = UsageDaysOptions {
        tz: Some("Europe/London".into()),
        ..UsageDaysOptions::default()
    };
    fake.client().usage_days(&query).await.unwrap_err();
    let requests = fake.requests();
    assert_eq!(
        requests[0].query,
        [("tz".to_owned(), "Europe/London".to_owned())].into()
    );
}

#[tokio::test]
async fn port_urls() {
    let info = sandbox_json(
        "web",
        json!({ "ports": [{ "port": 3000, "kind": "https", "url": "u" }] }),
    );
    let fake = Fake::answering(move |_| Some((200, info.clone()))).await;
    let sandbox = fake.sandbox().await;
    assert_eq!(sandbox.url(8080).unwrap(), "https://web--8080.isles.run/");
    assert_eq!(
        sandbox.url_with_token(8080).unwrap(),
        "https://web--8080.isles.run/?isles_token=tok%2Fen"
    );
    assert_eq!(sandbox.url_with_token(3000).unwrap(), "https://web--3000.isles.run/");
    assert_eq!(sandbox.url(0).unwrap_err().code(), "invalid");
}

#[tokio::test]
async fn files_go_to_the_node_and_retry_after_a_401() {
    let refusals = AtomicUsize::new(0);
    let fake = Fake::answering(move |request| {
        let first = request.path == "/v1/files" && refusals.fetch_add(1, SeqCst) == 0;
        first.then(|| (401, json!("this sandbox is not on this node")))
    })
    .await;
    let sandbox = fake.sandbox().await;
    sandbox.write_with_mode("/work/a b.txt", "héllo", 0o600).await.unwrap();
    assert_eq!(sandbox.read_text("/work/a b.txt").await.unwrap(), "héllo");
    assert_eq!(sandbox.read("/missing").await.unwrap_err().code(), "not_found");

    // The 401 asked the API for the sandbox again before the retry.
    let start = [
        "GET /v1/sandboxes/web",
        "PUT /v1/files",
        "GET /v1/sandboxes/web",
        "PUT /v1/files",
    ];
    assert_eq!(fake.lines()[..4], start);
    let requests = fake.requests();
    assert_eq!(requests[3].authorization, "Bearer node-token");
    let query = [("path", "/work/a b.txt"), ("mode", "600")].map(|(name, value)| (name.to_owned(), value.to_owned()));
    assert_eq!(requests[3].query, query.into());
}

#[tokio::test]
async fn resizing_a_stopped_sandbox_leaves_it_stopped() {
    let fake = Fake::answering(|request| {
        let size = if request.method == "PATCH" { 2 } else { 1 };
        Some((
            200,
            sandbox_json("web", json!({ "state": "stopped", "size": size, "revision": size })),
        ))
    })
    .await;
    let sandbox = fake.sandbox().await;
    sandbox.resize(2).await.unwrap();
    assert_eq!((sandbox.state(), sandbox.info().size), (State::Stopped, 2));
    assert_eq!(sandbox.resize(3).await.unwrap_err().code(), "invalid");
    assert_eq!(fake.lines(), ["GET /v1/sandboxes/web", "PATCH /v1/sandboxes/web"]);
    assert_eq!(fake.requests()[1].json(), json!({ "size": 2, "restart": false }));
}

#[tokio::test]
async fn resizing_with_a_restart_waits_for_the_boot() {
    let calls = AtomicUsize::new(0);
    let fake = Fake::answering(move |request| {
        if calls.fetch_add(1, SeqCst) == 0 {
            return Some((200, sandbox_json("web", json!({ "state": "sleeping" }))));
        }
        if request.method == "GET" {
            return Some((200, sandbox_json("web", json!({ "revision": 3, "size": 4 }))));
        }
        if request.json()["restart"] == false {
            return Some((
                409,
                json!({ "error": { "code": "wrong_state", "message": "stop first" } }),
            ));
        }
        let booting = json!({ "state": "stopped", "operation": "start", "revision": 2, "size": 4 });
        Some((200, sandbox_json("web", booting)))
    })
    .await;
    let sandbox = fake.sandbox().await;
    assert_eq!(sandbox.resize(4).await.unwrap_err().code(), "wrong_state");
    assert_eq!(sandbox.info().size, 1);
    sandbox.resize_and_restart(4).await.unwrap();
    assert_eq!(
        (sandbox.state(), sandbox.health(), sandbox.info().size),
        (State::Running, Health::Healthy, 4)
    );
    assert_eq!(fake.requests().len(), 4);
}

#[tokio::test]
async fn a_sandbox_that_fails_to_start_is_an_error() {
    let fake = Fake::answering(|request| {
        let changes = match request.method.as_str() {
            "PUT" => json!({ "state": "stopped", "operation": "create" }),
            _ => json!({ "state": "stopped", "revision": 2 }),
        };
        Some((200, sandbox_json("web", changes)))
    })
    .await;
    assert_eq!(fake.client().sandbox("web").await.unwrap_err().code(), "unavailable");
}

#[tokio::test]
async fn a_new_sandbox_that_fails_to_start_is_deleted_or_named() {
    for (deletes, status) in [(true, 200), (false, 200), (true, 500)] {
        let fake = Fake::answering(move |request| {
            Some(match request.method.as_str() {
                "POST" => (200, sandbox_json("made-up", json!({ "operation": "create" }))),
                "DELETE" => (if deletes { 200 } else { 500 }, json!({})),
                _ => (
                    status,
                    sandbox_json("made-up", json!({ "state": "stopped", "revision": 2 })),
                ),
            })
        })
        .await;
        let error = fake.client().create().await.unwrap_err();
        assert_eq!(error.code(), if status == 200 { "unavailable" } else { "api_error" });
        assert_eq!(error.to_string().contains("made-up still exists"), !deletes, "{error}");
        assert_eq!(fake.lines().last().unwrap(), "DELETE /v1/sandboxes/made-up");
    }
    // A sandbox the caller named may have existed before.
    let fake = Fake::answering(|request| {
        let changes = match request.method.as_str() {
            "PUT" => json!({ "state": "stopped", "operation": "start" }),
            _ => json!({ "state": "stopped", "revision": 2 }),
        };
        Some((200, sandbox_json("web", changes)))
    })
    .await;
    fake.client().sandbox("web").await.unwrap_err();
    assert!(fake.requests().iter().all(|request| request.method != "DELETE"));
}

#[tokio::test]
async fn listing_follows_the_cursor() {
    let fake = Fake::answering(|request| {
        Some(match request.query.get("after").map(String::as_str) {
            Some("a") => (
                200,
                json!({ "sandboxes": [sandbox_json("b", json!({ "state": "sleeping" }))], "next": null }),
            ),
            _ => (
                200,
                json!({ "sandboxes": [sandbox_json("a", json!({ "operation": "move" }))], "next": "a" }),
            ),
        })
    })
    .await;
    let sandboxes = fake.client().list().await.unwrap();
    assert_eq!(
        sandboxes.iter().map(isles::Sandbox::name).collect::<Vec<_>>(),
        ["a", "b"]
    );
    assert_eq!(sandboxes[0].info().operation, Some(Operation::Move));
    assert_eq!(sandboxes[1].state(), State::Sleeping);
    assert_eq!(fake.requests().len(), 2);
}

#[tokio::test]
async fn a_cursor_that_does_not_advance_ends_the_listing() {
    let fake = Fake::answering(|_| Some((200, json!({ "sandboxes": [], "next": "a" })))).await;
    assert_eq!(fake.client().list().await.unwrap_err().code(), "invalid_response");
}

#[tokio::test]
async fn a_handle_does_not_switch_to_a_new_sandbox_with_its_name() {
    let count = AtomicUsize::new(0);
    let fake = Fake::answering(move |_| {
        let id = count.fetch_add(1, SeqCst).to_string();
        Some((200, sandbox_json("web", json!({ "id": id }))))
    })
    .await;
    assert_eq!(fake.sandbox().await.refresh().await.unwrap_err().code(), "replaced");
}

#[tokio::test]
async fn desktop_actions_go_to_the_node() {
    let fake = Fake::answering(|request| request.path.starts_with("/v1/desktop").then(|| (200, json!("copied")))).await;
    let desktop = fake.sandbox().await.desktop();
    desktop.click(3, 4).await.unwrap();
    assert_eq!(desktop.clipboard().await.unwrap(), "copied");
    let click = json!({ "type": "click", "x": 3, "y": 4, "button": "left", "count": 1 });
    assert_eq!(fake.requests()[1].json(), json!({ "actions": [click] }));
}

#[tokio::test]
async fn forking_takes_a_count_or_names() {
    let fake = Fake::answering(|request| {
        let copies = json!({ "sandboxes": [sandbox_json("a", json!({})), sandbox_json("b", json!({}))] });
        request.path.ends_with("/fork").then_some((200, copies))
    })
    .await;
    let sandbox = fake.sandbox().await;
    assert_eq!(sandbox.fork(2).await.unwrap().len(), 2);
    assert_eq!(sandbox.fork(["a", "b"]).await.unwrap()[1].name(), "b");
    assert_eq!(fake.requests()[1].json(), json!({ "count": 2 }));
    assert_eq!(fake.requests()[2].json(), json!({ "names": ["a", "b"] }));
}

#[tokio::test]
async fn exposing_returns_the_port() {
    let fake = Fake::answering(|request| {
        let raw = json!({ "port": 53, "kind": "raw", "address": "web.isles.run:14021", "public_port": 14021 });
        let ports = if request.method == "PUT" {
            json!([raw])
        } else {
            json!([])
        };
        Some((200, sandbox_json("web", json!({ "ports": ports }))))
    })
    .await;
    let sandbox = fake.sandbox().await;
    let port = sandbox.expose_raw(53).await.unwrap();
    assert!(matches!(
        port,
        Port::Raw {
            port: 53,
            public_port: 14021,
            ..
        }
    ));
    assert_eq!(fake.requests()[1].json(), json!({ "kind": "raw" }));
    assert_eq!(sandbox.expose(53).await.unwrap_err().code(), "api_error");
}

#[test]
fn every_wire_type_is_at_the_top_of_the_api_module() {
    // One from each file in src/api: the files are not part of the public paths.
    fn exists<T>() {}
    exists::<(
        api::AgentInfo,
        api::Billing,
        api::ConnectionInfo,
        api::Environment,
        api::Key,
    )>();
    exists::<(
        api::LoginChallenge,
        api::Snapshot,
        api::Sandbox,
        api::Usage,
        api::Control,
    )>();
}
