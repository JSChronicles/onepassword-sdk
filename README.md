# onepassword-sdk

[![Rust CI](https://github.com/JSChronicles/onepassword-sdk/actions/workflows/rust.yaml/badge.svg)](https://github.com/JSChronicles/onepassword-sdk/actions/workflows/rust.yaml)

An unofficial async Rust client for 1Password. The bundled CLI uses Connect. The
library also supports OAuth, Users, Events v3 and Partnership on this branch.
Use a local path dependency for the new APIs until the next release.

## Authentication

You don't need a personal 1Password username or password. Choose credentials
for the APIs you use. `OnePassword::from_env()` reads these settings.

| Authentication method | What you can access | Environment variables |
| --- | --- | --- |
| Connect access token | Vaults, items, secrets and files through a Connect server | `OP_CONNECT_HOST`, `OP_CONNECT_TOKEN` |
| Service account token | In-process access with `embedded` or read-only CLI access with `service-account` | `OP_SERVICE_ACCOUNT_TOKEN` |
| OAuth 2.0 | Users and Events | `OP_API_HOST`, `OP_ACCOUNT_ID`, plus either `OP_CLIENT_ID` and `OP_CLIENT_SECRET` or `OP_ACCESS_TOKEN` |
| Partnership bearer token | Partner billing accounts | `OP_BILLING_HOST`, `OP_PARTNER_TOKEN` |

For vault secrets, choose Connect or a [service account](#service-account-quick-start).
OAuth and partner credentials cannot read vault secrets.

For OAuth, the SDK renews tokens automatically when you supply client
credentials. If you set `OP_ACCESS_TOKEN`, it takes precedence and your
application handles renewal.

## Service account quick start

### Embedded backend preview

Use the optional `embedded` feature for a self-contained executable. The
official 1Password core must be supplied **at build time** pending confirmation
of redistribution rights. Cargo packages omit it. There are no automatic
downloads. This preview has passed offline tests with the official core.
Successful live authentication and resource operations still need verification.

[Prepare the pinned module](docs/embedded-core.md#build-and-verify) and set
`ONEPASSWORD_CORE_PATH` to its absolute path before running Cargo.

```toml
[dependencies]
onepassword-sdk = { path = "../onepassword-sdk", default-features = false, features = ["embedded"] }
tokio = { version = "1", features = ["macros", "rt"] }
```

Provide `OP_SERVICE_ACCOUNT_TOKEN` from your secret manager at runtime.

```rust
use onepassword_sdk::{Error, OnePassword};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Error> {
    let sdk = OnePassword::from_env()?;
    let password = sdk.secrets()?.resolve("op://Production/Database/password").await?;
    // Pass password.expose() only to the intended consumer.
    sdk.account()?.release().await
}
```

For explicit credentials use `OnePassword::builder().service_account(token).build()?`.
The [offline example](examples/preflight.rs) checks the build. The
[read example](examples/embedded.rs) uses `OP_TEST_REFERENCE`.
See the [backend guide](docs/embedded-core.md) for limits and updates.

**Migrating from the CLI** — replace `service-account` with `embedded`,
remove `op_path` and keep the same resolver and runtime token. Replace
CLI-specific `sdk.service_account()?` calls with `sdk.account()?` and use
its `vaults()`, `items()` and `environments()` methods. The response schemas
differ. When both features are enabled, an explicit `op_path` selects the
CLI. Otherwise the embedded backend takes precedence. The SDK never retries
a failed embedded operation through a subprocess.

### CLI fallback

Enable the optional `service-account` feature and install the
[official 1Password CLI v2](https://www.1password.dev/cli/get-started).
[Create a service account](https://www.1password.dev/service-accounts/get-started)
with read access to the vaults you need. Supply `OP_SERVICE_ACCOUNT_TOKEN`
through your deployment secret manager. No Connect server is required.

```toml
[dependencies]
onepassword-sdk = { path = "../onepassword-sdk", default-features = false, features = ["service-account"] }
tokio = { version = "1", features = ["macros", "rt"] }
```

```rust
use onepassword_sdk::{Error, OnePassword};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Error> {
    let sdk = OnePassword::from_env()?;
    let secrets = sdk.secrets()?;
    let token = secrets.resolve("op://Production/PagerDuty/token").await?;
    // Pass token.expose() only to the intended consumer.
    Ok(())
}
```

The [service account example](examples/service_account.rs) reads
`OP_TEST_REFERENCE` without printing the value. Run
`cargo run --locked --features service-account --example service_account`.
For all secret backends, `sdk.secrets()?` provides `resolve`, `resolve_many`,
`resolve_config` and `validate`. When both are configured, explicitly choose
`sdk.connect()?.secrets()` or `sdk.service_account()?.secrets()`.

The CLI backend launches a trusted `op` executable for each uncached read. Pin its
absolute path with `OnePassword::builder().op_path(path)` or use a trusted PATH.
The SDK passes the token in the child environment and the reference as an
argument. References may be visible in process listings. The CLI handles cloud
authentication. The CLI backend supports reads only.

## Connect example

See the [async guide](src/guide.md) for environment variables, OAuth renewal,
timeouts, retries, typed items, batch reads, streaming and metrics.

```rust
use onepassword_sdk::OnePassword;

let sdk = OnePassword::builder().from_env()?.max_retries(2).build()?;
let vaults = sdk.connect()?.vaults().list().await?;
```

The library uses the caller's Tokio runtime. Applications choose when to
run requests concurrently. All network operations are asynchronous.

## API coverage

| API reference | Operations covered | Rust entry point |
| --- | --- | --- |
| [Connect](https://www.1password.dev/connect/api-reference) | 15 covering vaults, items, files, activity, health, heartbeat and metrics | `Client` |
| [OAuth v1](https://www.1password.dev/users-api/reference) | 3 shared operations to request, introspect and revoke tokens | `oauth::OAuthClient` |
| [Users v1](https://www.1password.dev/users-api/reference) | 4 to list, get, suspend and reactivate users | `AdminClient` |
| [Events v3](https://www.1password.dev/events-api/v3/reference) | 1 to retrieve audit events | `AdminClient` |
| [Partnership](https://www.1password.dev/partnership-api/reference) | 4 to create, get, update the end date and delete billing accounts | `partnership::PartnershipClient` |

These counts cover HTTP operations. They exclude legacy Events v1/v2 and
both optional service account backends. Verify permissions with a test account
before deploying.

## Cloud APIs

Use your trusted regional API root (`https://api.1password.com`,
`https://api.1password.ca` or `https://api.1password.eu`) for OAuth, Users
and Events. Supply credentials only to their intended server. The
[read-only example](examples/admin.rs) uses the example-specific variables
`OP_API_HOST`, `OP_ACCOUNT_ID`, `OP_CLIENT_ID` and `OP_CLIENT_SECRET`.
Grant the application permission to read users and audit events, then run
`cargo run --locked --example admin`. It prints first-page counts only.
Use `AdminClient::managed` or the builder's `oauth` method for automatic renewal.
Use `AdminClient::new` when your application supplies and rotates access tokens.
Retries default to zero.

Use `user_pages` and `audit_pages` for automatic pagination. For manual user pagination, keep the original filter and pass the nonempty
`next_page_token` as `UserQuery.page_token`. For events, switch from
`EventQuery::Window` to `EventQuery::Continue(token)`. A missing or empty
token ends pagination.

Partner billing requires a separate partner bearer token and billing root.
Use the test server assigned to your partnership before making changes.
For example, to look up an existing test account:

```rust
use onepassword_sdk::partnership::PartnershipClient;

let billing = PartnershipClient::new("https://billing.b5test.eu", partner_token)?;
let account = billing.get(customer_account_uid).await?;
```

## Connect quick start

Install [onepassword-sdk](https://crates.io/crates/onepassword-sdk) and Tokio.
See [docs.rs](https://docs.rs/onepassword-sdk) for the released API.

```toml
[dependencies]
onepassword-sdk = "0.4.0"
tokio = { version = "1", features = ["macros", "rt"] }
```

Set `OP_CONNECT_HOST` to the server root, for example `https://connect.example.org`
or `http://127.0.0.1:8080`. Omit the `/v1` suffix. Supply `OP_CONNECT_TOKEN`
through your secret manager. Use a token scoped to the vaults and operations you need.

```rust
use onepassword_sdk::{Client, Error};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Error> {
    let client = Client::from_env()?;
    let vault = client.vaults().by_name("Engineering").await?;
    let items = client.items(&vault.id);
    let login = items.by_title("Database").await?;
    let username = login.username()?;
    let password = login.password()?;
    // Pass these borrowed values to your database client. Keep the login alive.
    let _credentials = (username, password);
    Ok(())
}
```

## Resolve a field reference

The SDK supports [1Password field references](https://developer.1password.com/docs/cli/secret-reference-syntax/)
with the `items` feature.

```rust
let token = client.resolve_secret("op://Engineering/Deploy/API token").await?;
let key = client.resolve_secret("op://Dev/Cloud/Production/Access key").await?;
```

Each component can be a name or ID. Matching ignores ASCII case and accepts
letters, digits, spaces, hyphens, underscores and periods. Use IDs for other
characters. Include the section to distinguish repeated field labels.
Ambiguous matches fail. Connect field references support `?attribute=value`,
`id`, `purpose` and `type`, with `attr` as an alias. With `files` enabled,
use `?attr=size` for an attachment size or
`client.resolve_attachment("op://Dev/Deploy/key.bin").await?` for a binary
stream. Connect attachment references use three path components.
The embedded backend uses the official core parser. For example, the pinned
parser accepts `?attribute=totp`. Omit `?attribute=value` for an ordinary read.
The CLI backend passes text references to
[op read](https://www.1password.dev/cli/reference/commands/read).

Resolution lists accessible vaults, lists the selected vault's item summaries,
then fetches one full item. For a single request, use `read_secret` with IDs.
An unexpected item ID, conflicting vault ID or changed title during lookup
returns `Error::LookupMismatch`. Treat reference strings as private metadata.

## Reuse across services

Build one client at startup. Pass `&Client` to functions or clone the client
for Tokio tasks. Clones share the connection pool. Use `Client::new(host, token)`
for explicit credentials or `ClientConfig { timeout: Duration::from_secs(10), ..Default::default() }.from_env()?`
for a custom timeout.

For automation, store stable IDs in configuration. Read the token in one
request and expose it only when constructing the downstream client.

```rust
let token = client.read_secret(vault_id, item_id, "password").await?;
let downstream = reqwest::Client::new()
    .get("https://api.example.org/status")
    .bearer_auth(token.expose());
```

The [consumer example](examples/use_token.rs) builds a request without sending
the token anywhere. Set `OP_VAULT_ID`, `OP_ITEM_ID` and `OP_FIELD_ID`, then run `cargo run --locked --example use_token`.
The returned `Secret` redacts debug output and zeroizes its buffer on drop.
The SDK also wipes stored bearer credentials, OAuth secrets, field values,
inline file content and activation tokens on drop. This cannot erase copies
in caller-owned strings, environment variables, HTTP buffers, metadata,
serialized JSON, CLI processes or downloaded data. Calling `into_inner()`
transfers cleanup responsibility to the caller.

| Task | Call |
| --- | --- |
| List accessible vaults | `client.vaults().list().await?` |
| Fetch one item by ID | `items.get(item_id).await?` |
| Inspect a custom field | `login.field_by_label("API key")?.value.as_deref()` |
| Create a login | `items.create_login(title, username, password).await?` |
| Change only the title | `items.rename(item_id, title).await?` |
| List attachments | `client.files(vault_id, item_id).list().await?` |
| Download an attachment | `client.files(vault_id, item_id).download(file_id).await?` |

Name and label lookups are exact and case-sensitive. They return `Error::NotFound`
or `Error::Ambiguous` for zero or multiple matches. A title lookup lists summaries
and fetches the unique full item in a second request. Read several fields from
that item locally. Use `error.status()` to inspect server failures such as a 404.

### PagerDuty and Artifactory

In a service that uses both SDKs, load their credentials once at startup
and reuse the resulting clients. This example assumes each token lives in a
login's password field. Supply the appropriate field ID for other item types.
Use a trusted JFrog URL and handle errors from all three SDKs.

```rust
let connect = onepassword_sdk::Client::from_env()?;
let pd_token = connect.read_secret(vault_id, pagerduty_item, "password").await?;
let pagerduty = pagerduty_sdk::Client::new(pd_token.expose())?;

let jf_token = connect.read_secret(vault_id, artifactory_item, "password").await?;
let artifactory = artifactory_sdk::ClientConfig::default()
    .bearer(jfrog_url, jf_token.expose())?;
```

Rebuild the downstream clients when credentials rotate. The SDK does not
cache secrets between reads.

## Run the CLI

Both the CLI and the [example](examples/list_vaults.rs) print vault names and IDs.
Only run them where that metadata can be displayed safely.

```sh
cargo run --locked -- --help
cargo run --locked -- vaults
cargo run --locked --example list_vaults
```

## Features

| Feature | Operations |
| --- | --- |
| Always available | List vaults with an optional exact name filter and fetch a vault by ID |
| `items` | List summaries, get full items, create, replace, patch and delete |
| `files` | List attachments, inspect file details and download bytes |
| `server` | Heartbeat, health, Prometheus metrics and paginated API activity |
| `oauth` | OAuth client credentials and token management |
| `users` | User administration, includes OAuth |
| `events` | Audit events v3, includes OAuth |
| `partnership` | Partner billing accounts |
| `injection` | Apply resolved configuration to a Tokio child command |
| `embedded` | Optional service account backend with a verified build-time module, includes items |
| `service-account` | Optional read-only access through the official CLI, includes items |
| `full` | Enables HTTP API features and injection |
| `observability` | Optional process-wide counters and tracing, enabled separately |
| `cli` | Builds the vault listing command |

Defaults enable `full` and `cli`. To read vaults and work with items only, use

```toml
[dependencies.onepassword-sdk]
version = "0.4.0"
default-features = false
features = ["items"]
```

Reuse one client across requests. Requests time out after 30 seconds and
never follow redirects. HTTP is restricted to localhost, 127.0.0.1 and ::1.
Match `Error::Http { status, .. }` for server failures. Error messages omit response bodies.
SDK model debug output is redacted. Individual fields, serialized items,
tokens, audit records, user data and downloaded bytes can expose secrets. Avoid logging them.

Use `get_item` before `update_item` because a replacement can discard fields
missing from a list summary. Prefer `patch_item` for small edits. Use `files.stream(id)` for incremental
downloads or `files.download(id)` to buffer the whole file.

## Migrating from 0.3

| Previous code | Updated code |
| --- | --- |
| `Error::Http(code)` | `Error::Http { status: code, .. }` or `error.status()` |
| `ClientConfig { timeout }` | `ClientConfig { timeout, ..Default::default() }` |
| `item.category == "LOGIN"` | `item.category == Category::Login` |
| `field.kind == "CONCEALED"` | `field.kind == FieldKind::Concealed` |

Unknown categories and field types round-trip through the respective
`Other(String)` variants. Existing Connect-only applications can continue
using `Client::from_env()`. The multi-service builder is optional.

## Live verification

The eight read-only tests in [tests/live.rs](tests/live.rs) are ignored by
default. Select one with dedicated test credentials from the
[environment table](src/guide.md). Users and Events tests require OAuth
application credentials. Billing also needs `OP_CUSTOMER_ACCOUNT_UID` for an
existing test account. The OAuth test issues and introspects a short-lived
token. The field comparison requires `OP_TEST_REFERENCE`, `OP_VAULT_ID`,
`OP_ITEM_ID` and `OP_FIELD_ID` for the same nonempty value. Set
`OP_TEST_ATTACHMENT` to a nonempty attachment reference. The service account
test uses the official CLI, `OP_SERVICE_ACCOUNT_TOKEN` and `OP_TEST_REFERENCE`.
The tests print no records or tokens.

```sh
cargo test --locked --all-features --test live -- --ignored --exact connect_vaults
cargo test --locked --all-features --test live -- --ignored --exact connect_field
cargo test --locked --all-features --test live -- --ignored --exact connect_attachment
cargo test --locked --all-features --test live -- --ignored --exact oauth_token
cargo test --locked --all-features --test live -- --ignored --exact service_account
cargo test --locked --no-default-features --features embedded --test live -- --ignored --exact embedded_account
cargo test --locked --all-features --test live -- --ignored --exact users
cargo test --locked --all-features --test live -- --ignored --exact events
cargo test --locked --all-features --test live -- --ignored --exact billing
```

## Local checks

Install stable Rust with rustup. Tests use local loopback servers and synthetic
data. No 1Password credentials are required.

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-features
cargo test --locked --no-default-features
cargo doc --locked --all-features --no-deps
cargo build --locked --release
```

Run `prek install` to enable local formatting and lint hooks.
See the [repository setup](docs/GOVERNANCE.md),
[security policy](docs/SECURITY.md) and [changelog](CHANGELOG.md).

## License

onepassword-sdk is licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or [https://www.apache.org/licenses/LICENSE-2.0](https://www.apache.org/licenses/LICENSE-2.0))
- MIT license ([LICENSE-MIT](LICENSE-MIT) or [https://opensource.org/licenses/MIT](https://opensource.org/licenses/MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in onepassword-sdk by you, as defined in the Apache-2.0 license,
shall be dually licensed as above, without any additional terms or conditions.
