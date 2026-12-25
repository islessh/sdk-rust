//! Commands and processes against a fake node.

mod common;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{Fake, lock};
use futures_util::future::try_join_all;
use isles::{CommandOptions, Stdin, raw, sh};
use serde_json::{Value, json};

#[tokio::test]
async fn output_and_exit() {
    let fake = Fake::start().await;
    let sandbox = fake.sandbox().await;
    assert_eq!(
        sandbox.exec(["echo", "hello", "world"]).text().await.unwrap(),
        "hello world"
    );
    let result = sandbox.exec(["fail"]).nothrow(true).await.unwrap();
    assert_eq!((result.code, result.stderr.as_str(), result.ok), (3, "nope\n", false));
    let error = sandbox.exec(["fail"]).await.unwrap_err();
    assert_eq!(
        (error.code(), error.to_string().as_str()),
        ("command_failed", "fail exited with 3: nope")
    );
    assert_eq!(error.exec().unwrap().result, result);
    let argv = ["echo", "hello", "world"];
    let spawn = json!({ "op": "spawn", "id": 1, "argv": argv, "env": {}, "cwd": "", "stdin": false, "user": "" });
    assert_eq!(fake.ops("spawn")[0], spawn);
    assert_eq!(fake.connections()[0], "Bearer node-token");
}

#[tokio::test]
async fn scripts_quote_their_values() {
    let fake = Fake::start().await;
    let sandbox = fake.sandbox().await;
    assert_eq!(
        sandbox.exec(sh!("ls *.log | wc -l")).text().await.unwrap(),
        "ls *.log | wc -l"
    );
    let script = sh!("grep {} {}", "a b", raw("*.log"));
    assert_eq!(sandbox.exec(script).text().await.unwrap(), "grep 'a b' *.log");
    assert_eq!(sandbox.exec(sh!("echo `{}`", "x")).await.unwrap_err().code(), "invalid");
    assert_eq!(sandbox.exec(Vec::<String>::new()).await.unwrap_err().code(), "invalid");
}

#[tokio::test]
async fn options_layer() {
    let fake = Fake::start().await;
    let defaults = CommandOptions::new()
        .cwd("/app")
        .env("A", "1")
        .env("B", "1")
        .nothrow(true);
    let app = fake.sandbox().await.with(defaults);
    let root = app.with(CommandOptions::new().user("root").env("B", "2"));
    let seen: Value = root.exec(["options"]).env("C", "3").json().await.unwrap();
    assert_eq!(
        seen,
        json!({ "env": { "A": "1", "B": "2", "C": "3" }, "cwd": "/app", "user": "root" })
    );
    assert_eq!(app.exec(["fail"]).await.unwrap().code, 3);
    app.exec(["fail"]).nothrow(false).await.unwrap_err();
    let error = app.exec(["echo", "not json"]).json::<Value>().await.unwrap_err();
    assert_eq!(error.code(), "invalid_json");
}

#[tokio::test]
async fn stdin_from_text_readers_and_commands() {
    let fake = Fake::start().await;
    let sandbox = fake.sandbox().await;
    let cat = || sandbox.exec(["cat"]);
    assert_eq!(cat().stdin("shout").text().await.unwrap(), "shout");
    assert_eq!(cat().stdin(Stdin::reader(&b"read"[..])).text().await.unwrap(), "read");
    assert_eq!(
        cat().stdin(sandbox.exec(["echo", "piped"])).text().await.unwrap(),
        "piped"
    );
    let big = vec![b'x'; 200 << 10];
    assert!(cat().stdin(big.clone()).bytes().await.unwrap() == big);
    assert_eq!(fake.stdin_frames().into_iter().max(), Some(64 << 10));
    let error = cat().stdin(sandbox.exec(["fail"])).await.unwrap_err();
    assert_eq!(error.to_string(), "fail exited with 3: nope");
}

#[tokio::test]
async fn lines_stream_and_dropping_them_stops_the_command() {
    let fake = Fake::start().await;
    let sandbox = fake.sandbox().await;
    let mut lines = sandbox.exec(["ticks"]).lines();
    assert_eq!(lines.next().await.unwrap().unwrap(), "line 1");
    assert_eq!(lines.next().await.unwrap().unwrap(), "line 2");
    drop(lines);
    fake.signalled(15).await;

    let mut lines = sandbox.exec(sh!("a\r\nb")).lines();
    assert_eq!(lines.next().await.unwrap().unwrap(), "a");
    assert_eq!(lines.next().await.unwrap().unwrap(), "b");
    assert!(lines.next().await.is_none());
}

#[tokio::test]
async fn a_timeout_stops_the_command() {
    let fake = Fake::start().await;
    let sandbox = fake.sandbox().await;
    let error = sandbox
        .exec(["sleep"])
        .timeout(Duration::from_millis(200))
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "sleep timed out after 200 ms");
    let failed = error.exec().unwrap();
    assert!(failed.timed_out);
    assert_eq!(failed.result.signal, 15);
}

#[tokio::test]
async fn a_command_that_ignores_term_is_killed() {
    let fake = Fake::start().await;
    let sandbox = fake.sandbox().await;
    let started = Instant::now();
    let error = sandbox
        .exec(["stubborn"])
        .timeout(Duration::from_millis(100))
        .await
        .unwrap_err();
    assert_eq!(error.exec().unwrap().result.signal, 9);
    assert!(started.elapsed() >= Duration::from_secs(5));
}

#[tokio::test]
async fn dropping_a_running_command_stops_it() {
    let fake = Fake::start().await;
    let sandbox = fake.sandbox().await;
    let waiting = sandbox.exec(["sleep"]).into_future();
    tokio::time::timeout(Duration::from_millis(200), waiting)
        .await
        .unwrap_err();
    fake.signalled(15).await;
}

#[tokio::test]
async fn commands_share_one_connection() {
    let fake = Fake::start().await;
    let sandbox = fake.sandbox().await;
    let numbers: Vec<String> = (0..20).map(|number: u32| number.to_string()).collect();
    let results = try_join_all(numbers.iter().map(|number| sandbox.exec(["echo", number]).text()))
        .await
        .unwrap();
    assert_eq!(results, numbers);
    assert_eq!(fake.connections().len(), 1);
}

#[tokio::test]
async fn processes() {
    let fake = Fake::start().await;
    let sandbox = fake.sandbox().await;
    let error = sandbox.exec(["missing"]).await.unwrap_err();
    assert_eq!(
        (error.code(), error.to_string().as_str()),
        ("exec_failed", "no such program")
    );

    let output = Arc::new(Mutex::new(Vec::new()));
    let heard = output.clone();
    let process = sandbox
        .spawn(["cat"])
        .stdin()
        .on_stdout(move |chunk| lock(&heard).extend_from_slice(chunk))
        .await
        .unwrap();
    process.write("one\n").await.unwrap();
    process.close_stdin().await.unwrap();
    assert_eq!(process.exited().await.unwrap().code, 0);
    assert_eq!(*lock(&output), b"one\n");
    assert_eq!(process.write("two\n").await.unwrap_err().code(), "stdin_closed");

    let sleeper = sandbox.spawn(["sleep"]).await.unwrap();
    assert_eq!(sleeper.kill(0).unwrap_err().code(), "invalid");
    sleeper.kill(9).unwrap();
    assert_eq!(sleeper.exited().await.unwrap().signal, 9);
}

#[tokio::test]
async fn attaching_reads_the_output_so_far() {
    let fake = Fake::start().await;
    let sandbox = fake.sandbox().await;
    let first = sandbox.spawn(["ticks"]).await.unwrap();
    let id = first.process_id();
    first.detach();

    let output = Arc::new(Mutex::new(Vec::new()));
    let heard = output.clone();
    let again = sandbox
        .attach(id)
        .from_seq(2)
        .on_stdout(move |chunk| lock(&heard).extend_from_slice(chunk))
        .await
        .unwrap();
    again.kill(15).unwrap();
    assert_eq!(again.exited().await.unwrap().signal, 15);
    assert_eq!(*lock(&output), b"ne 2\r\nline 3\n");
    assert_eq!(again.last_seq(), Some(3));
}

#[tokio::test]
async fn an_unreadable_message_fails_the_command() {
    let fake = Fake::start().await;
    let sandbox = fake.sandbox().await;
    assert_eq!(sandbox.exec(["junk"]).await.unwrap_err().code(), "invalid_response");
    assert_eq!(sandbox.exec(["echo", "again"]).text().await.unwrap(), "again");
}

#[tokio::test]
async fn a_dropped_connection_resumes_the_output() {
    let fake = Fake::start().await;
    let sandbox = fake.sandbox().await;
    assert_eq!(sandbox.exec(["drop"]).text().await.unwrap(), "before\nafter\nlater");
    assert_eq!(
        fake.ops("attach"),
        [json!({ "op": "attach", "id": 1, "process": 1, "from_seq": 2 })]
    );
    assert_eq!(fake.connections().len(), 2);
}

#[tokio::test]
async fn closing_the_sandbox_stops_following() {
    let fake = Fake::start().await;
    let sandbox = fake.sandbox().await;
    let process = sandbox.spawn(["sleep"]).await.unwrap();
    sandbox.close();
    assert_eq!(process.exited().await.unwrap_err().code(), "closed");
    assert_eq!(sandbox.exec(["echo", "back"]).text().await.unwrap(), "back");
}
