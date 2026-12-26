# Publishing onepassword-sdk

The [release workflow](../.github/workflows/release.yml) uses the same
Python Semantic Release and GitHub App flow as the sibling SDKs.
The first release from this repository was [v0.2.0](https://github.com/JSChronicles/onepassword-sdk/releases/tag/v0.2.0).
Use that tag as the baseline until the next automated release.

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

## Validate a proposed release

Run the [local checks](../README.md#local-checks) and verify the package
from a clean checkout.

```sh
cargo package --locked
```

For GitHub validation, run the Release workflow with the initial tag field
blank. First-release mode is disabled once version tags exist.

## Subsequent releases

On pushes to main, the preparation script checks the latest reachable version
tag against Cargo.toml. A `feat:` commit bumps the minor version (0.2.1 to 0.3.0).
A `fix:`, `perf:` or `revert:` commit bumps the patch version. Before 1.0,
breaking changes also bump the minor version. Preserve the Conventional
Commit title when squashing PRs.

The workflow updates Cargo.toml, Cargo.lock, the changelog and README dependency
examples. It runs API compatibility checks against the last tag, Rust checks
and a publish dry run. The bot pushes the verified release commit and tag
atomically. GitHub release creation precedes trusted publishing.

If publishing fails after tagging, check the registry before retrying the
failed job. Preserve the tag and release commit. Never reuse a published version.
