# Developing goodbar

Local checks, repository layout, and the release process for contributors.

## Local checks

```bash
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo run -- audit . --write      # refresh goodbar.audit.json after changing a control
```

[AGENTS.md](../AGENTS.md) lists the conventions and the check that enforces each one. Every check change needs a test in `tests/cli.rs` or in the module it changes. After changing controls or checks, run `cargo run -- audit . --write` and commit the updated `goodbar.audit.json` so the committed audit stays a true record of what the tool reports.

## Repository layout

```
src/main.rs        command line: audit / verify / controls / tools / gaps / template / update
src/actions.rs     action pin resolution and updates
src/baseline.rs    the small TOML reader for baseline files
src/checks.rs      one static check per control
src/clock.rs       time helpers
src/controls.rs    control definitions: what, why, how, citations
src/detect.rs      file index, languages, CI, line-level workflow reading
src/grade.rs       baselines and grading
src/http.rs        the small HTTPS client
src/model.rs       shared data types
src/online.rs      GitHub API: repository settings, protection, rulesets
src/registry.rs    the tool registry, including gaps
src/report.rs      Markdown + JSON rendering
src/templates.rs   embedded template lookup
src/text.rs        file reading, globs, command-position matching
templates/         drop-in CI, CODEOWNERS, PR template, baseline
tests/cli.rs       end-to-end tests against built fixture repositories
research/          the literature behind every control
docs/              this file, controls, grading, tools, and vision
action.yml         the composite GitHub Action
scripts/install.sh release installer
```

## Release process

Releases are cut from `v*.*.*` tags by [`.github/workflows/release.yml`](../.github/workflows/release.yml):

- Five targets are built (`x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`, `x86_64-apple-darwin`, `aarch64-apple-darwin`, `x86_64-pc-windows-msvc`). The test step runs on the runner host without `--target`, then the release binary is built for the target.
- Build provenance through `actions/attest-build-provenance` covers the archives, `SHA256SUMS`, and the SBOM, signed keyless with the workflow's OIDC identity. `SHA256SUMS.bundle` is created afterward by cosign and is not attested.
- `SHA256SUMS` is published and signed with cosign; `goodbar.sbom.spdx.json` is attached to the release.
- The container image (`scratch`) is pushed to GHCR and signed by digest.

Verify a download with `sha256sum --check SHA256SUMS`; verify the signature with `cosign verify-blob --bundle SHA256SUMS.bundle --certificate-identity-regexp 'https://github.com/tweedge/goodbar/.*' --certificate-oidc-issuer https://token.actions.githubusercontent.com SHA256SUMS`.

Every action in every workflow is pinned to a commit SHA, and every workflow declares least-privilege permissions - goodbar audits its own repository on every pull request and fails below grade B.
