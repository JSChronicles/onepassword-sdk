# Repository setup

Keep the default branch on `main`. Give [code owners](../CODEOWNERS) write
access. Require reviewed pull requests and the Rust `check` job before merging.
Block branch deletion and force pushes. Enable private vulnerability reporting.

Create these labels before setting the Actions variable `ENABLE_PR_LABELER=true`.

- `Type: Breaking change`, `Type: Feature`, `Type: Bug`
- `Deprecation`, `Type: Maintenance`, `Type: Documentation`

The [labeler](../.github/labeler.yml) matches branch prefixes using the base
branch configuration. It runs without checking out pull request code.

Create `dependencies`, `github-actions`, `rust` and `cargo` for the monthly
[Dependabot groups](../.github/dependabot.yml). The auto-update workflow requests
approval and squash auto-merge for minor and patch updates. This requires
auto-merge, squash merging and Actions PR approvals to be allowed. If the
Dependabot token is read-only, maintainers must review and merge manually.

Run `actionlint` and `gh actions-lock --verify` on workflow changes.
Regenerate [actions.lock](../.github/workflows/actions.lock) with
`gh actions-lock` after updating action versions.

Follow [release setup](RELEASING.md) before tagging the first SDK release.
