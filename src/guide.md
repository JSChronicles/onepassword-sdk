## Async workflows

Use a Tokio runtime with I/O and time enabled. Build clients once and borrow
them or clone them across tasks. The application controls concurrency. There
is no blocking facade, task pool or background token renewal task.

### Configure the APIs you need

```no_run
use onepassword_sdk::{Error, OnePassword};
use std::time::Duration;

# async fn run() -> Result<(), Error> {
let sdk = OnePassword::builder()
    .from_env()?
    .timeout(Duration::from_secs(15))
    .max_retries(2)
    .build()?;
let vaults = sdk.connect()?.vaults().list().await?;
# Ok(()) }
```

You can also supply credentials directly with `connect`, `oauth`, `admin`
and `billing`. The last setting for a service wins. The builder validates
configuration locally. Accessing an unconfigured service returns
`Error::Unconfigured`. Use only trusted server roots.

| Service | Environment variables |
| --- | --- |
| Connect | `OP_CONNECT_HOST`, `OP_CONNECT_TOKEN` |
| Service account (optional feature) | `OP_SERVICE_ACCOUNT_TOKEN` |
| Managed Users and Events | `OP_API_HOST`, `OP_ACCOUNT_ID`, `OP_CLIENT_ID`, `OP_CLIENT_SECRET` |
| Caller-managed Users and Events | `OP_API_HOST`, `OP_ACCOUNT_ID`, `OP_ACCESS_TOKEN` |
| Partner billing | `OP_BILLING_HOST`, `OP_PARTNER_TOKEN` |

Only configure enabled services. If `OP_ACCESS_TOKEN` is set it takes precedence
over OAuth application credentials. Managed clients obtain a token on the first
request and renew on demand within the last 10% of its lifetime, up to 30 seconds
before expiry. Clones share the cache. A revoked token can still return 401.
Recreate the client to discard the cache immediately.

### Handle transient failures

The default is zero additional attempts. With retries enabled, GET requests
may retry connection failures, timeouts before response headers, and HTTP
429, 502, 503 or 504. Each attempt has its own timeout, including reading
the body. Use a Tokio timeout around the complete operation for an overall
deadline. Retry waits start at 200 ms and double to 6.4 seconds. A numeric
`Retry-After` overrides backoff. Delays above 30 seconds return to the caller.
Use `error.status()` and `error.retry_after()` to decide what to do next.
Writes and partially consumed response bodies are never replayed by this policy.

Read `error.request_id()` for a validated request identifier and
`error.api_code()` for a recognized machine-readable code. Unknown codes
and free-form messages are discarded. Error responses above 8 KiB omit the
code. Treat request IDs as support metadata.

### Select the secret backend

`OnePassword::from_env()` reads `OP_SERVICE_ACCOUNT_TOKEN` when the optional
`embedded` or `service-account` feature is enabled. Embedded builds need
the pinned core at compile time. Select the embedded account with
`sdk.account()?`. Pinning an executable with `op_path` selects the CLI
when both features are enabled. Supply the token directly with
`OnePassword::builder().service_account(token).build()?`. The CLI backend
supports `list_vaults`, `get_vault`, `list_items` and `get_item` using IDs.
For secret reads it invokes `op read --no-newline` and preserves whitespace.
It accepts UTF-8 output up to 16 MiB per command, suppresses stderr and
terminates the child on timeout or cancellation. The HTTP retry policy
applies only to HTTP clients. If both backends are configured, `secrets()`
returns `Error::AmbiguousBackend` until you select a backend explicitly.

### Validate and inject configuration

```no_run
# async fn run(sdk: &onepassword_sdk::OnePassword) -> Result<(), Box<dyn std::error::Error>> {
let secrets = sdk.secrets()?;
let entries = [
    ("PD_TOKEN", "op://Production/PagerDuty/token"),
    ("JFROG_TOKEN", "op://Production/Artifactory/token"),
];
let config = secrets.resolve_config(entries).await?;
let token = config.get("PD_TOKEN")?;
let mut child = tokio::process::Command::new("trusted-worker");
child.env_clear();
config.apply_to(&mut child);
// Configure any other required child variables before spawning.
# Ok(()) }
```

Keys must be portable environment names and unique ignoring ASCII case.
Resolution returns all values or an error. The optional `injection` feature
adds `apply_to`. It sets plaintext values on the child command and leaves
the parent process unchanged. Avoid logging the command.

For a standalone startup check, call `secrets.validate(references).await`.
It rejects missing or empty values and returns all failures by zero-based
input index. This reads and discards the values. A later configuration
lookup performs fresh reads. Only exact successful references are reused
within a service account batch.

### Read several fields together

```no_run
# async fn run(client: &onepassword_sdk::Client) -> Result<(), onepassword_sdk::Error> {
let results = client.resolve_many([
    "op://Engineering/Database/username",
    "op://Engineering/Database/password",
]).await;
for result in results {
    let secret = result?;
    // Pass secret.expose() to the consumer without logging it.
}
# Ok(()) }
```

Results preserve order and include individual errors. Lookups run sequentially.
Successful vault lists, item summaries and full items are reused within the
batch and dropped when it finishes. Split very large batches to limit memory.

### Create and filter items

The following example creates a login when executed. Use a test vault.

```no_run
use onepassword_sdk::{Category, Client, Error, ItemFilter, NewItem};

# async fn run(client: &Client, vault_id: &str, username: &str, password: &str) -> Result<(), Error> {
let items = client.items(vault_id);
let draft = NewItem::login("Database", username, password).tag("automation");
let item = items.create(&draft).await?;
let matches = items.list_filtered(ItemFilter {
    title: Some("Database"),
    category: Some(Category::Login),
}).await?;
# Ok(()) }
```

To generate a password during creation, use a Connect recipe. The server
generates and saves the password in the new login.

```no_run
use onepassword_sdk::{CharacterSet, NewItem, PasswordRecipe};
# async fn run(items: onepassword_sdk::Items<'_>) -> Result<(), onepassword_sdk::Error> {
let recipe = PasswordRecipe {
    length: std::num::NonZeroU16::new(32),
    character_sets: vec![CharacterSet::Letters, CharacterSet::Digits],
    exclude_characters: "O0".into(),
};
let draft = NewItem::generated_login("Deployment", "worker", recipe);
let created = items.create(&draft).await?;
# Ok(()) }
```

Connect filters by title. The SDK checks the category locally. Raw JSON
creation and patch operations remain available for uncommon item shapes.

### Stream pages

Add `futures-util = "0.3"` to your application to use `StreamExt`.
Pages are requested only when polled. Drop the stream to stop early.
A repeated token yields `Error::PaginationLoop`. The stream retains visited
tokens for cycle detection. Store checkpoints as sensitive data.

```no_run
use futures_util::StreamExt;
use onepassword_sdk::{AdminClient, Error, users::{UserFilter, UserQuery}};

# async fn run(admin: &AdminClient) -> Result<(), Error> {
let mut pages = std::pin::pin!(admin.user_pages(UserQuery {
    filter: Some(UserFilter::Active),
    ..Default::default()
}));
while let Some(page) = pages.next().await {
    let users = page?.results;
    // Process this page before requesting the next one.
}
# Ok(()) }
```

Use `admin.audit_pages(query, 100)` for Events v3 or
`client.activity_pages(limit)` with a nonzero page size for Connect activity.
The one-page methods remain available for manual checkpointing.

### Stream a file

```no_run
# async fn run(client: &onepassword_sdk::Client, vault: &str, item: &str, file: &str, output: &mut (impl tokio::io::AsyncWrite + Unpin)) -> Result<(), onepassword_sdk::Error> {
let download = client.files(vault, item).stream(file).await?;
let bytes_written = download.copy_to(output).await?;
# Ok(()) }
```

Use `chunk().await?` to process individual chunks. Flush your own writer and
discard partial output on failure or cancellation. Choose a timeout that
allows the entire transfer to finish.

### Observe requests

Enable the separate `observability` feature for `observability::snapshot()`
and debug events on the `onepassword_sdk::http` tracing target. Install a
subscriber in your application. Counters cover all SDK clients in this process
and measure attempts through response headers. Status zero denotes a transport
error. The SDK emits method, status, retry index and elapsed microseconds.
Other libraries may log request details independently.
