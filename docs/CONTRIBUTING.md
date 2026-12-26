# Contributing

Branch from main with a prefix such as `feat/`, `fix/` or `docs/`. Use a
conventional commit title for the pull request. Describe the API change,
feature flags and verification in the PR.

Keep CLI arguments in src/main.rs and expose reusable APIs through src/lib.rs.
Add loopback tests under tests/ and runnable examples under examples/.
Use synthetic credentials and payloads only. Run the
[local checks](../README.md#local-checks). Report vulnerabilities through the
[security policy](SECURITY.md).
