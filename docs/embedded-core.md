# Embedded service accounts

## Decision and evidence

The [official SDK catalog](https://developer.1password.com/docs/sdks/) does
not document a native Rust interface. The Go binding embeds a single
Extism module and serializes calls. See [the pinned implementation](https://github.com/1Password/onepassword-sdk-go/tree/1908ee1d1b4f9ccc30a44efde7f3f5ba1d3bb410/internal)
and the generated methods in the repository root. This ABI is internal and
can change between releases.

A local Rust probe with wasmi 2.0.6 validated and instantiated the release
module, linked all 20 function imports by signature, and called all three
exports as () -> i32. Each reached the deliberately trapping input_length
stub. This establishes interpreter compatibility at entry. Test actual
requests separately. Extism supplies the kernel and uses Wasmtime, adding
a compiler and general plugin facilities. Direct Wasmtime retains the
compiler and requires a custom host too. Choose wasmi with validation,
without WAT or memory64, for a smaller interpreter and no JIT. The tradeoff
is CPU cost and responsibility for the limited Extism ABI.

Run on Tokio's blocking facility with isolated stores, finite fuel and
bounded memory. Reuse idle sessions, including across clones. Keep HTTP
on reqwest with production host checks. Never implement authentication
or cryptography outside the official module.

## Provenance and permission

The latest stable Go tag observed was v0.5.0, commit
1908ee1d1b4f9ccc30a44efde7f3f5ba1d3bb410. The file
`internal/wasm/core.wasm` is 13,410,917 bytes with SHA-256
`63e47f361fd31c35fd702db07d957e8b43ab3efd9fd0d84b9b6afbc2c16cfc87`.
Upstream main at 8ae1c33 has different bytes.

The [repository MIT license](https://github.com/1Password/onepassword-sdk-go/blob/v0.5.0/LICENSE)
requires retaining the copyright and permission notice. See the adjacent
[upstream notice](1password-MIT.txt). The [API and SDK terms](https://1password.com/legal/api-sdk-terms-of-service)
(June 16, 2026, sections 1 and 2) defer to open source licenses for covered
code and describe limited integrated object-code distribution. API use
remains subject to those terms. No separate artifact license or complete
third-party notice inventory was found alongside the module. Confirm with
1Password that MIT covers this compiled core and that redistribution in a
Rust library is permitted, including any additional notices, before shipping
it. Keep the binary out of Git and Cargo packages. Changing its encoding
or compression would not change these obligations.

## Build and verify

Use the Go artifact only. The other observed releases were
[JavaScript v0.6.0](https://github.com/1Password/onepassword-sdk-js/releases/tag/v0.6.0)
and [Python v0.5.0](https://github.com/1Password/onepassword-sdk-python/releases/tag/v0.5.0).
Their packaging is outside the compatibility contract.

For local evaluation, review the terms and keep the upstream checkout and
its notices together. These PowerShell commands run from this repository.
A local copy of the exact file is sufficient when building offline.

```powershell
git clone --depth 1 --branch v0.5.0 https://github.com/1Password/onepassword-sdk-go.git target/upstream-go
git -C target/upstream-go rev-parse HEAD
$env:ONEPASSWORD_CORE_PATH = (Resolve-Path target/upstream-go/internal/wasm/core.wasm).Path
Get-FileHash -Algorithm SHA256 $env:ONEPASSWORD_CORE_PATH
cargo run --locked --no-default-features --features embedded --example preflight
cargo test --locked --no-default-features --features embedded
```

The build script checks the length and digest of the same bytes it copies
to Cargo's output directory. A mismatch stops compilation. An absent path
allows documentation and unrelated features to build. Selecting an embedded
account then returns `Error::CoreUnavailable`. Use the offline preflight in
deployment builds to catch this before using credentials. No core path is
read at runtime. Treat executables, build outputs and caches containing the
module as copies subject to the same licensing review.

For an opt-in read check set `OP_SERVICE_ACCOUNT_TOKEN` and a non-rotating
`OP_TEST_REFERENCE` in a dedicated test account with vault list permission.

```sh
cargo run --locked --no-default-features --features embedded --example embedded
cargo test --locked --no-default-features --features embedded --test live -- --ignored --exact embedded_account
```

## Behavior and limits

- The first call initializes a client. Each account keeps one idle store.
  Concurrent requests can create independent stores. No worker pool or
  concurrency limit is added. Budget memory for each simultaneous call.
  Drop all clones to discard the store or await `account.release()` after
  outstanding calls to explicitly invoke the release export.
- Tokio blocking tasks execute the interpreter. The caller's timeout covers
  scheduling, initialization and the core call. Cancellation interrupts HTTP
  and is polled between fuel grants during guest execution. Compilation and
  synchronous host work may finish after cancellation. A timed-out mutation
  may already have reached the server. Check its result before retrying.
- Limits per store include one instance, one 256 MiB linear memory and one
  table with at most 100,000 elements. A call has five billion fuel units,
  50 MiB per message and a cumulative host allocation budget of 200 MiB.
  File contents are buffered and base64 expansion counts toward the limit.
- Only HTTPS subdomains of 1password.com, 1password.ca and 1password.eu on
  the default port are accepted. Redirects and proxy discovery are disabled.
  Development endpoints and external storage hosts are excluded.
- Secret resolution uses the upstream parser. `embedded::validate_reference`
  checks syntax offline. `secrets().validate(...)` resolves values and
  checks for missing or empty secrets. Batch results retain input order.
- Resource methods follow [upstream types.go](https://github.com/1Password/onepassword-sdk-go/blob/v0.5.0/types.go).
  For example, `account.items().get(vault_id, item_id).await?.field("password", None)?`
  reads a field by ID. Use `Response::decode` to deserialize other JSON.
  The SDK wipes owned token, frame and response buffers and exported guest
  memory on disposal. Caller JSON, decoded copies, allocator remnants,
  interpreter internals and HTTP buffers may retain plaintext. Never log them.
  Explicitly request only permissions needed by the application.

## Updating the pin

1. Review the new tag, commit, complete upstream notices and terms. Confirm
   redistribution separately. Compare the official imports, exported
   signatures, generated request names, payloads and response types.
2. Verify the raw file against the approved source. Record its commit,
   byte count and SHA-256 here and in build.rs. Update the SDK build ID
   in session.rs from internal/release/version-build. Recheck allowlists
   and resource limits. Never trust a checksum supplied by the build caller.
3. Run offline and opt-in compatibility tests. Ensure a same-size modified
   fixture fails the build and repeat the repository checks with and without
   the path set. Inspect `cargo package --list` and the resulting archive.
   Keep binaries out of the package until distribution is cleared.
4. Measure the executable using the embedded example in release mode. The
   v0.5.0 module alone measured 4,123,948 bytes with gzip locally. It is
   embedded uncompressed to avoid decompression overhead.
