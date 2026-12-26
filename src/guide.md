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
