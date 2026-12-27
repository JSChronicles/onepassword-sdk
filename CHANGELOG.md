# Changelog

<!-- version list -->

## Unreleased

- Add the opt-in `embedded` service account backend for secrets, vaults,
  items, attachments and environments. Supply the pinned official module
  at build time. Live compatibility and redistribution remain under review.
- Keep the `service-account` CLI backend available. When both features are
  enabled, specify `op_path` to select the CLI.

## v0.4.0 (2026-12-27)

### Features

- Configure API clients with a shared builder
  ([`01a3cfc`](https://github.com/JSChronicles/onepassword-sdk/commit/01a3cfc9e27507cbf94038ba8e64a977dbab8edf))

- Expose opt-in HTTP metrics and redacted tracing
  ([`8f914de`](https://github.com/JSChronicles/onepassword-sdk/commit/8f914de9335ae6f9b1ca4eabecf144eefecb6d33))

- Expose validated request IDs and recognized API errors
  ([`8570e3a`](https://github.com/JSChronicles/onepassword-sdk/commit/8570e3af907b2ab6c949963d0a05cd47d3b215ac))

- Honor rate limits and retry transient GET failures
  ([`8149113`](https://github.com/JSChronicles/onepassword-sdk/commit/81491138aa851cb19e2c4243a4a8b6b457d9464e))

- List, retrieve, suspend and reactivate users
  ([`8a08f8a`](https://github.com/JSChronicles/onepassword-sdk/commit/8a08f8a012d2be41fe5fddc34cbb8b75246b30f2))

- Manage partner billing accounts
  ([`d82462b`](https://github.com/JSChronicles/onepassword-sdk/commit/d82462bc95d4fa92dc3b7a89014ff8cd92b8cd2a))

- Renew OAuth access tokens on demand across admin client clones
  ([`bf9a36c`](https://github.com/JSChronicles/onepassword-sdk/commit/bf9a36c411d73449e32d657296eb849dd7699c45))

- Request server-generated login passwords with Connect recipes
  ([`239aa4c`](https://github.com/JSChronicles/onepassword-sdk/commit/239aa4ca773d3ae6917ca209d568a7508b5c4434))

- Resolve Connect field attributes and stream attachment references
  ([`6855848`](https://github.com/JSChronicles/onepassword-sdk/commit/68558481f238a7c6a63cdb6158e9af577938f150))

- Resolve named secrets and populate async child environments
  ([`800d334`](https://github.com/JSChronicles/onepassword-sdk/commit/800d334b06c5e1edcc10f7193d2d4714115ac943))

- Resolve secret batches with per-call lookup reuse
  ([`2c81c3b`](https://github.com/JSChronicles/onepassword-sdk/commit/2c81c3bcf58b9643f2ad5987376efa9dec280dfb))

- Resolve service account secrets through the async 1Password CLI
  ([`c39e5bb`](https://github.com/JSChronicles/onepassword-sdk/commit/c39e5bb21d96d79b35895bfdbd3e7d69da09dbf0))

- Retrieve paginated audit events through Events v3
  ([`12a58a8`](https://github.com/JSChronicles/onepassword-sdk/commit/12a58a8814ae41e68839dd94c96af507ac0913b0))

- Stream attachment chunks into async writers
  ([`10eab73`](https://github.com/JSChronicles/onepassword-sdk/commit/10eab73a0abc3444dfe6f1109f9b37de293d1fac))

- Stream users, audit events and activity pages on demand
  ([`a2e771d`](https://github.com/JSChronicles/onepassword-sdk/commit/a2e771d8b145abd0b4add08d982958e1041a4d37))

- Support OAuth client credentials and token management
  ([`c1ab166`](https://github.com/JSChronicles/onepassword-sdk/commit/c1ab166dd7a8b6dd1b97e5005b337cf1cc98da7d))

- Type Connect item drafts, categories, field kinds and filters
  ([`390e37c`](https://github.com/JSChronicles/onepassword-sdk/commit/390e37c06ea5f8e71ce9cce88a50481b34498a15))

- Validate required secrets and report failures by index
  ([`7f94cfc`](https://github.com/JSChronicles/onepassword-sdk/commit/7f94cfced66b85a05b2eddc05bb37723fff67059))

- Zeroize secret values and stored credentials on drop
  ([`0d993cb`](https://github.com/JSChronicles/onepassword-sdk/commit/0d993cbf0b53f77852ec0ef5279d1e50de037ee9))


## v0.3.0 (2026-12-26)

### Features

- Resolve 1Password field references through Connect
  ([`c48beb0`](https://github.com/JSChronicles/onepassword-sdk/commit/c48beb06dd6e9d7f66419891ae42b0a7d75efa52))


## v0.2.0 (2026-12-26)

- Add an async 1Password Connect client for vaults, items, attachments, activity and server status.
- Add a read-only vault listing CLI and credential-free HTTP tests.
- Add reusable resource handles, environment configuration, login helpers and redacted secret reads.
