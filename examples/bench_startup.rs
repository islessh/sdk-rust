//! Set ISLES_API_KEY for a test account, then run
//! `cargo run --release --example bench_startup -- 10 2` for ten fresh size-2 sandboxes, one at a time.
//! The first sample includes establishing the API connection.

use std::time::Instant;

use isles::{Isles, Sandbox};
use serde_json::json;

fn ms(from: Instant, to: Instant) -> f64 {
    ((to - from).as_secs_f64() * 10_000.0).round() / 10.0
}

#[tokio::main]
async fn main() -> isles::Result<()> {
    let mut args = std::env::args().skip(1).map(|arg| arg.parse::<u32>().ok());
    let samples = args.next().flatten().filter(|samples| *samples > 0);
    let size = args
        .next()
        .unwrap_or(Some(1))
        .filter(|size| matches!(size, 1 | 2 | 4 | 8));
    let (Some(samples), Some(size)) = (samples, size) else {
        eprintln!("Usage: cargo run --release --example bench_startup -- <samples> [size]");
        std::process::exit(2);
    };
    let client = Isles::new()?;
    for sample in 1..=samples {
        let start = Instant::now();
        let sandbox = client.create().size(size).await?;
        let measured = measure(&sandbox, start).await;
        sandbox.rm().await?;
        let mut timings = measured?;
        timings["sample"] = sample.into();
        timings["size"] = size.into();
        println!("{timings}");
    }
    Ok(())
}

async fn measure(sandbox: &Sandbox, start: Instant) -> isles::Result<serde_json::Value> {
    let created = Instant::now();
    let child = sandbox.spawn(["true"]).await?;
    let started = Instant::now();
    child.exited().await?;
    let done = Instant::now();
    sandbox.exec(["true"]).await?;
    let second = Instant::now();
    Ok(json!({
        "create_ms": ms(start, created),
        "first_exec_ms": ms(created, done),
        "create_to_started_ms": ms(start, started),
        "create_to_exit_ms": ms(start, done),
        "second_exec_ms": ms(done, second),
    }))
}
