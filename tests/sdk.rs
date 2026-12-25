//! The SDK against the real API. It creates one sandbox with a generated name, which costs money while it runs, and
//! deletes it at the end. It changes nothing else in the organization.
//!
//! ISLES_API_KEY=... cargo test --test sdk -- --ignored --nocapture
//!
//! The key needs sandboxes:manage, environments:use and connections:use.

use std::panic::AssertUnwindSafe;
use std::time::Duration;

use futures_util::FutureExt;
use isles::{Health, Isles, Sandbox, State, sh};
use serde_json::{Value, json};

#[tokio::test]
#[ignore = "needs ISLES_API_KEY and creates a sandbox"]
async fn live() {
    let client = Isles::new().unwrap();
    let sandbox = client.create().await.unwrap();
    println!("created {}", sandbox.name());

    // Delete the sandbox even if a check fails.
    let limit = tokio::time::timeout(Duration::from_secs(150), checks(&client, &sandbox));
    let outcome = AssertUnwindSafe(limit).catch_unwind().await;
    let deleted = sandbox.rm().await;
    if let Err(error) = &deleted {
        println!("could not delete {}: {error}", sandbox.name());
    }
    match outcome {
        Ok(finished) => finished.expect("the checks took too long"),
        Err(panic) => std::panic::resume_unwind(panic),
    }
    deleted.unwrap();
    assert_eq!(client.get(sandbox.name()).await.unwrap_err().code(), "not_found");
    println!("deleted {}", sandbox.name());
}

async fn checks(client: &Isles, sandbox: &Sandbox) {
    assert_eq!((sandbox.state(), sandbox.health()), (State::Running, Health::Healthy));
    let same = client.get(sandbox.name()).await.unwrap();
    assert_eq!(same.info().id, sandbox.info().id);
    commands(sandbox).await;
    println!("commands work");
    processes(sandbox).await;
    println!("processes work");
    files(sandbox).await;
    println!("files work");

    sandbox.stop().await.unwrap();
    assert_eq!(sandbox.state(), State::Stopped);
    sandbox.start().await.unwrap();
    assert_eq!(sandbox.state(), State::Running);
    assert_eq!(sandbox.read_text("/home/user/kept").await.unwrap(), "kept");
    println!("stop and start work");
}

async fn commands(sandbox: &Sandbox) {
    assert_eq!(sandbox.exec(["uname", "-s"]).text().await.unwrap(), "Linux");
    let nasty = "it's \"quoted\" $(touch /tmp/pwned) ; false\n second line";
    assert_eq!(sandbox.exec(["printf", "%s", nasty]).await.unwrap().stdout, nasty);
    assert_eq!(sandbox.exec(sh!("printf %s {}", nasty)).await.unwrap().stdout, nasty);
    let pwned = sandbox.exec(["test", "-e", "/tmp/pwned"]).nothrow(true).await.unwrap();
    assert_eq!(pwned.code, 1);

    let error = sandbox.exec(sh!("echo nope >&2; exit 4")).await.unwrap_err();
    let result = &error.exec().unwrap().result;
    assert_eq!((result.code, result.stderr.as_str()), (4, "nope\n"));
    sandbox.exec(["/no/such/program"]).await.unwrap_err();

    let command = sandbox
        .exec(sh!("echo $A $PWD $(id -u)"))
        .env("A", "1")
        .cwd("/tmp")
        .user("root");
    assert_eq!(command.text().await.unwrap(), "1 /tmp 0");
    let value: Value = sandbox.exec(["echo", r#"{"a": [1, 2]}"#]).json().await.unwrap();
    assert_eq!(value, json!({ "a": [1, 2] }));
    let piped = sandbox
        .exec(["tr", "a-z", "A-Z"])
        .stdin(sandbox.exec(["echo", "shout"]));
    assert_eq!(piped.text().await.unwrap(), "SHOUT");

    let mut lines = sandbox.exec(["seq", "1", "200000"]).lines();
    let (mut count, mut last) = (0, String::new());
    while let Some(line) = lines.next().await {
        last = line.unwrap();
        count += 1;
    }
    assert_eq!((count, last.as_str()), (200_000, "200000"));

    let error = sandbox
        .exec(["sleep", "60"])
        .timeout(Duration::from_secs(1))
        .await
        .unwrap_err();
    assert!(error.exec().unwrap().timed_out);
}

async fn processes(sandbox: &Sandbox) {
    let process = sandbox.spawn(["cat"]).stdin().await.unwrap();
    process.write("one\n").await.unwrap();
    process.close_stdin().await.unwrap();
    assert_eq!(process.exited().await.unwrap().code, 0);

    let first = sandbox.spawn(["sleep", "60"]).await.unwrap();
    let id = first.process_id();
    first.detach();
    let again = sandbox.attach(id).await.unwrap();
    again.kill(9).unwrap();
    assert_eq!(again.exited().await.unwrap().signal, 9);
}

async fn files(sandbox: &Sandbox) {
    sandbox
        .write_with_mode("/tmp/new dir/a b.txt", "héllo", 0o600)
        .await
        .unwrap();
    assert_eq!(sandbox.read_text("/tmp/new dir/a b.txt").await.unwrap(), "héllo");
    let mode = sandbox
        .exec(["stat", "-c", "%a", "/tmp/new dir/a b.txt"])
        .text()
        .await
        .unwrap();
    assert_eq!(mode, "600");
    assert_eq!(sandbox.read("/tmp/missing").await.unwrap_err().code(), "not_found");
    sandbox.write("/home/user/kept", "kept").await.unwrap();
}
