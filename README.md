# isles

Run commands and manage persistent Linux sandboxes from Rust 1.88+ on [Tokio](https://docs.rs/tokio).

```sh
cargo add isles
cargo add tokio --features macros,rt-multi-thread
```

Supply `ISLES_API_KEY` on the server. Keep organization credentials out of programs you distribute.

```rust
use isles::{Isles, isle, sh};

#[tokio::main]
async fn main() -> isles::Result<()> {
    let sandbox = isle("demo").await?;
    let file = "/etc/os-release";
    let result = sandbox.exec(sh!("cat {}", file)).await?;
    println!("{}", result.stdout);

    let client = Isles::new()?;
    let info = client.api().get_sandbox("demo").await?;
    println!("{:?} {:?} {:?}", info.state, info.health, info.operation);
    Ok(())
}
```

`isle("demo")` creates the sandbox if missing and starts it if necessary. Creation options apply on first use. Use `client.create()` for a fresh sandbox. Use `client.get("demo")` for inspection without starting it, or `client.api().create_named_sandbox("demo", &Default::default())` to reject an existing name.

Keep interpolated values in the `sh!` template. The SDK quotes them for their shell context and rejects unsupported positions. Pass an argument array to bypass the shell. Use `client.iterate()` for a stream of paginated inventory.

`client.api()` exposes the generated HTTP operations and `isles::api` exports the wire types. The higher-level handles also manage execution, files, desktop and streaming. Stopping a sandbox discards memory and retains the disk.

## Resize a sandbox

Use `sandbox.resize(2).await?` to resize a stopped sandbox. It stays stopped. To resize a running or sleeping sandbox, save your work and use `sandbox.resize_and_restart(2).await?`. Restarting ends processes and keeps files on disk.

Choose size 1, 2, 4 or 8. Each unit provides 2 vCPUs and 4 GiB of memory. The default is 1, and 2 is recommended for coding agents: `client.sandbox("demo").size(2).await?`. Read the result from `sandbox.info().size` and `sandbox.state()`.

[Quickstart](https://docs.isles.sh/quickstart) | [Guides](https://docs.isles.sh) | [API reference](https://docs.rs/isles) | [MIT](LICENSE)
