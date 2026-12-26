# Publishing a single crate

Release automation is off by default. Leave `publish = false` and the
`ENABLE_RELEASE_PLEASE` variable unset for private projects and the template.

## First publication

1. Rename the crate and update the README, license files and description.
   In the existing `[package]` section, set `repository` to your GitHub URL,
   set `readme = "README.md"` and replace `publish = false` with
   `publish = ["crates-io"]`. Match the initial version in
   `.release-please-manifest.json` and CHANGELOG.md to Cargo.toml.
2. Run `cargo check` to refresh Cargo.lock. Commit the changes, merge them to
   main and wait for CI. From that clean commit, run the
   [local checks](../README.md#local-checks) and inspect `cargo package --list`.
   Check for secrets, private data and missing files.
3. Verify your email on crates.io and create a short-lived token with
   **Publish new crates**. Paste it at the Cargo prompt. Keep it out of GitHub.
   For version 0.1.0, run these commands one at a time. Stop on any failure.
   Uploads are public and versions cannot be overwritten.

   ```sh
   cargo login --registry crates-io
   cargo publish --locked --dry-run --registry crates-io
   cargo publish --locked --registry crates-io
   git tag -a v0.1.0 -m "Release v0.1.0"
   git push origin v0.1.0
   gh release create v0.1.0 --verify-tag --generate-notes
   ```

4. Revoke the temporary token on crates.io and run
   `cargo logout --registry crates-io` to clear the local credential.

## Enable automated releases

1. In GitHub **Settings → Actions → General**, allow GitHub Actions to create
   and approve pull requests. The workflow only opens and updates PRs.
2. In **Settings → Environments**, create `crates-io`. Select **Selected branches
   and tags** and allow only the branch `main`. Limit who can push to main and
   review changes to release workflows.
3. In the published crate's **Settings → Trusted Publishing**, add GitHub.
   Enter your repository owner, repository name, workflow filename `release.yml`
   and environment `crates-io`. No crates.io secret is needed.
4. In GitHub **Settings → Secrets and variables → Actions → Variables**, set
   the repository variable `ENABLE_RELEASE_PLEASE` to `true`. Use **Actions →
   Release → Run workflow** on main for a validation-only run.

## Subsequent releases

Google Release Please updates a release PR on pushes to `main`. It manages
Cargo.toml, Cargo.lock, CHANGELOG.md and the version in
`.release-please-manifest.json`. Keep these versions in sync.

| Conventional Commit | Before 1.0 | From 1.0 |
| --- | --- | --- |
| `fix:`, `perf:`, `revert:` | Patch | Patch |
| `feat:` | Patch | Minor |
| `feat!:` or a `BREAKING CHANGE:` footer | Minor | Major |

Ordinary `docs:`, `chore:`, `ci:` and `test:` commits alone do not trigger a
release. Review the full change history and mark breaking changes explicitly.
The workflow checks proposed versions against the previous tag with
`cargo-semver-checks`. A compatibility failure blocks the release. Correct
the PR before merging. GitHub may require approval to run bot PR checks.

Merge the reviewed release PR to create the GitHub Release and tag after
validation. Only a newly created release can publish its tagged commit
through crates.io Trusted Publishing. Manual runs only validate.

If the upload fails after tagging, verify the version is absent on crates.io
and use **Re-run failed jobs** on that run to retry the publish job with
the original outputs. Do not move the tag or rerun the entire workflow.
