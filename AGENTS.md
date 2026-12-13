# Conventions for coding agents working in this repository.
#
# Instructions are guidance, not enforcement. Each rule below names the check
# that actually enforces it.

## What this repository is

goodbar is a static auditor for repository quality gates. It reads files and CI
configuration, executes nothing from the audited repository, and never writes
to it (except the audit record you ask for with `--write`).

## Rules

- **Keep it simple.** Plain functions over traits and generics; three direct
  dependencies (`serde_json`, `ureq`, `rustls`); no regex engine, no YAML parser. Enforced by review
  (CODEOWNERS on `src/`) - there is no automated complexity gate, because the
  evidence for one is weak (see `goodbar controls` and the not-enforced list).
- **Network access is narrow and visible.** It happens only in `src/http.rs`
  and `src/online.rs`, only to the GitHub API, and only when the origin is
  GitHub or `--online` is passed; `--offline` turns it off.
- **Claims need sources.** Text in `src/controls.rs` and `src/registry.rs` that
  says why something matters cites the paper or report it rests on. Do not add
  numbers without a source, and do not cite goodbar's own results: no
  large-scale study of goodbar has been run.
- **Formatting and lints.** `cargo fmt --all --check` and
  `cargo clippy --locked --all-targets -- -D warnings` (`.github/workflows/ci.yml`).
- **Tests.** `cargo test --locked --all-targets` (same workflow). Every check
  change needs a test in `tests/cli.rs` or in the module it changes.
- **Dependencies.** `cargo audit --deny warnings` and `cargo deny check`
  (`ci.yml`, supply-chain job) plus Dependabot (`.github/dependabot.yml`).
- **Workflow security.** zizmor and actionlint run on every change
  (`.github/workflows/security.yml`); actions are pinned to commit SHAs
  (`actions-pinned`), and every workflow declares `permissions:` (`least-privilege`).
- **The gates and the oracle are reviewed.** `.github/CODEOWNERS` covers
  `.github/`, `src/`, `tests/`, `templates/` and the release files.
- **Pull requests are watched until they are green.** After pushing a branch with a pull request, schedule a recurring wakeup that rechecks `gh pr checks <number>` until every required check passes, and look at the failing log rather than waiting when one is red. Do not call the work done while checks are pending or failing.
- **goodbar audits itself.** `.github/workflows/goodbar.yml` runs the action on
  every pull request and fails below grade B; `goodbar verify` fails when the
  committed `.goodbar/audit.json` drifts.

## After changing controls or checks

Run `cargo run -- audit . --write` and commit the updated `.goodbar/audit.json`,
so the committed audit stays a true record of what the tool reports.
