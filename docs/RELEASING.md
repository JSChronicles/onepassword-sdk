# Publishing onepassword-sdk

The [release workflow](../.github/workflows/release.yml) uses the same
Python Semantic Release and GitHub App flow as the sibling SDKs.
The existing crates.io version 0.1.0 has no source tag in this repository.
Do not tag the starter commit as that version.

## One-time setup

1. Install the `python-release-bot` GitHub App for this repository with
   Contents write permission. Configure Actions secrets
   `PYTHON_RELEASE_BOT_CLIENT_ID` and `PYTHON_RELEASE_BOT_PRIVATE_KEY`.
   Allow only this App to bypass rules that would prevent its atomic release
   commit and tag push. Protect published tags from deletion and updates.
2. Create the GitHub environment `crates-io` and restrict deployments to
   `main`. Configure the crate's trusted publisher for
   `JSChronicles/onepassword-sdk`, workflow `release.yml`, environment
   `crates-io`. The publish job exchanges GitHub OIDC identity for a temporary
   token. Enable immutable GitHub Releases where available.
3. Confirm the [repository settings](GOVERNANCE.md) and required check names.
   Manual dispatch with an empty tag performs validation only.

## First release from this repository

Until a version tag exists, the workflow validates the package and stops.
For the first release, finalize the changelog date in a reviewed PR. From
a clean checkout of that exact merged commit on main, run the
[local checks](../README.md#local-checks) and confirm the version is available.

```sh
cargo publish --locked --dry-run --registry crates-io
```

When ready to publish, open **Actions → Release → Run workflow**, select
`main` and enter `v0.2.0` in the first-release field. This explicitly requests
tagging and publication. The workflow verifies the input against Cargo.toml,
runs the checks and tags the validated main commit without a version bump.
It creates the GitHub Release and publishes using the trusted publisher.
A mismatched tag or an existing version tag blocks first-release mode.

## Subsequent releases

On pushes to main, the preparation script checks the latest reachable version
tag against Cargo.toml. Before 1.0, `feat`, `fix`, `perf` and `revert` bump the
patch version. Breaking changes bump the minor version. Use conventional
commit titles when squashing PRs. Review the parser settings before 1.0.

The workflow updates Cargo.toml, Cargo.lock, the changelog and README dependency
examples. It runs API compatibility checks against the last tag, Rust checks
and a publish dry run. The bot pushes the verified release commit and tag
atomically. GitHub release creation precedes trusted publishing.

If publishing fails after tagging, check the registry before retrying the
failed job. Preserve the tag and release commit. Never reuse a published version.
