# goodbar 🍫

[![License](https://img.shields.io/github/license/tweedge/goodbar)](https://github.com/tweedge/goodbar)
[![CI](https://github.com/tweedge/goodbar/actions/workflows/ci.yml/badge.svg)](https://github.com/tweedge/goodbar/actions/workflows/ci.yml)
[![Written By](https://img.shields.io/badge/written%20by-some%20nerd-red.svg)](https://chris.partridge.tech)
[![Follow author on Bluesky](https://img.shields.io/bluesky/followers/tweedge.net)](https://bsky.app/profile/tweedge.net)
[![Follow author on Mastodon](https://img.shields.io/mastodon/follow/108210086817505115?domain=https%3A%2F%2Fcybersecurity.theater)](https://cybersecurity.theater/@tweedge)

A lot of code is being written with LLMs, and running unchecked, LLMs often produce slop. Bugs. Goofs. Etc. This problem only grows as companies build "software factories" with agents running most or all changes.

People make these mistakes too, and we already have good tools for the obvious stuff: CI, static analysis, testing, type safety. Newer tools harness LLMs for spec-driven development and similar work. goodbar checks that those gates are actually wired up and hard to bypass.

To be clear: it's a goodbar. Not a greatbar. It won't catch an agent designing a crappy architecture, duplicating a bunch of code, or the intern breaking production.

## Quick start

Install the release binary on Linux or macOS:

```bash
curl -fsSL https://raw.githubusercontent.com/tweedge/goodbar/v0.2.0/scripts/install.sh | bash
```

The script downloads the release and verifies it against the release's `SHA256SUMS` before unpacking it. It installs to `~/.local/bin`; set `GOODBAR_BIN_DIR` to change that, and `GOODBAR_VERSION` to install a different release. Windows builds are a `.zip` on the releases page.

Then audit the current repository:

```bash
goodbar audit .
```

`goodbar audit .` prints a Markdown report with the grade, every control's status, ladders, categories and known gaps; `--json` adds structured evidence and remediation steps. Add `--write` to commit the result as `goodbar.audit.json`, and `goodbar verify .` to catch later drift against it.

Other install options:

- Manual download: fetch `goodbar-<target>.tar.gz` (or `.zip` on Windows) and `SHA256SUMS` from the matching [release](https://github.com/tweedge/goodbar/releases), run `sha256sum --check --ignore-missing SHA256SUMS`, then unpack `goodbar`.
- From source (Rust 1.85 or newer; three direct dependencies: `serde_json`, `ureq`, `rustls`): `cargo install --locked --path .`
- Container: a static binary on `scratch`, no shell, no package manager: `docker run --rm -v "$PWD:/repo:ro" -w /repo ghcr.io/tweedge/goodbar:0.2.0 audit .` The TLS roots are compiled in, so online checks can run in the container too: the image has no `git` to read an origin from, so pass `--online` with `GITHUB_REPOSITORY=owner/repo` set to select the repository.

## Common commands

```bash
goodbar audit .                             # Markdown report to stdout
goodbar audit . --offline                   # never use the network (online checks run by default on GitHub)
goodbar audit . --json                      # machine-readable, for an agent
goodbar audit . --write                     # write goodbar.audit.json
goodbar verify .                            # compare a fresh audit with the committed one
goodbar audit . --fail-under B              # exit 1 below grade B (for CI)
goodbar controls                            # every control, its tier and title
goodbar tools --language rust               # the tool registry for one language
goodbar gaps                                # capabilities with no tool yet
goodbar template --list                     # drop-in CI templates
goodbar template github/ci-rust.yml --out .github/workflows/ci-rust.yml
goodbar update .                            # rewrite action pins to the latest releases (online by default)
```

Exit codes: `0` success, `1` gate not met (grade below `--fail-under`, or audit drift), `2` usage error.

## In CI

The action builds goodbar from the pinned commit, so no binary is downloaded:

```yaml
- uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
  with:
    persist-credentials: false

- uses: tweedge/goodbar@<commit-sha> # v0.2.0
  with:
    fail-under: B
    report: goodbar-report.md
```

[`templates/github/goodbar.yml`](templates/github/goodbar.yml) is a complete workflow that runs the audit with the pinned action and then `goodbar verify`.

On GitLab, [`templates/gitlab/goodbar.yml`](templates/gitlab/goodbar.yml) is a job that downloads the release, verifies it against `SHA256SUMS`, and runs the audit on merge requests and the default branch. The scratch image has no shell, so a GitLab `script:` block installs the binary itself; run the image directly when you only need the audit.

## Branch protection as a file

goodbar ships a ruleset you can import instead of clicking through settings: `goodbar template github/ruleset.json`. It requires the `Audit the gates` check; add the names of your other required jobs to `required_status_checks` before importing. See [docs/TOOLS.md](docs/TOOLS.md#branch-protection-as-a-file) for the rules and how to import it.

## Grading preview

- **A**: no required control fails or is unknown.
- **B**: at least 90% of required controls pass.
- **C**: at least 70% of required controls pass.
- **D**: at least 50% of required controls pass.
- **F**: below that.

"At the bar" means A or B. Controls that need data goodbar cannot read (branch protection, the review requirement, or platform secret scanning when no CI scanner is configured) are reported as `unknown`. Any unknown required control makes the grade provisional: run with a token that can read them, or accept the provisional grade. Per-category counts are in the report, so you can see which layer is weak rather than only the aggregate.

Detailed grading rules, profiles, ladders, and how to adjust the bar with `goodbar.toml` are in [docs/GRADING.md](docs/GRADING.md).

## What it checks

Six categories, 29 controls. Required controls are the bar; recommended controls are above it; advisory controls are reported and never graded. `goodbar controls --json` prints the full text of every control, including how it is detected and the remediation steps.

- Gates an agent cannot bypass: branch protection, review, action pinning, least-privilege tokens, CODEOWNERS coverage, and audit records.
- Code is correct and stays correct: CI existence, pull request triggers, tests, lint, type checks, lint scope, dependency declarations, clean installs, and mutation testing.
- Known-vulnerable code and secrets do not land: SAST, secret scanning, dependency vulnerability scans, and installer integrity.
- Dependencies and artifacts are trustworthy: lockfiles, workflow security scans, SBOMs, and dependency automation.
- Structure does not silently degrade: duplication and dead-code advisory reports.
- Changes are reviewable and traceable: pull request templates, agent instructions, and concurrent run cancellation.

The full control catalog, the deliberately not-enforced list with its evidence, and the evidence policy are in [docs/CONTROLS.md](docs/CONTROLS.md). Drop-in templates, the tool registry and known gaps are in [docs/TOOLS.md](docs/TOOLS.md).

## Limits

- Static only. It reads files; it never runs your tests, your linter, or your build. A control that says "clippy runs in CI" is checking the workflow, not the result.
- Heuristics have edges. `installer-integrity` detects that verification code exists, not that it is correct - a script can contain a `sha256sum -c` that never runs. `lint-scope-complete` reads path arguments from the lint invocation; unusual shell constructs can confuse it.
- Workflows are read line by line, not parsed as YAML. The checks rely on ordinary indentation and key syntax; a workflow that is valid YAML but written unusually may be read as "not found" rather than as an error.
- Two CI platforms, four language families. GitHub Actions and GitLab CI; Python, Rust, TypeScript/JavaScript, Shell. Go, C and Dockerfile are not covered.
- Online checks read the GitHub API. They run when the origin is GitHub, and `--offline` turns them off. Without a token they work on public repositories (60 requests an hour, a handful per audit); private repositories and the platform's secret-scanning setting need `GITHUB_TOKEN` or `GH_TOKEN` with `Administration: read`. Classic branch protection needs the same token, but when it is off the public branch summary settles that without one; rulesets are read without a token on public repositories. An endpoint that cannot be read leaves its control `unknown`, never failed. `GITHUB_API_URL` or `GH_HOST` selects a GitHub Enterprise instance.
- It grades the gates, not the code. A repository can score B and still be wrong; the bar is about whether anything would notice.

## More docs

- [Grading](docs/GRADING.md): detailed grade rules, profiles, ladders, and adjusting the bar with overrides.
- [Controls](docs/CONTROLS.md): all 29 controls, what is deliberately not enforced, and the evidence policy.
- [Templates and tools](docs/TOOLS.md): drop-in CI templates, the branch ruleset, the tool registry, and known gaps.
- [Development](docs/DEVELOPMENT.md): repository layout, local checks, and the release process.
- [Vision](docs/vision.md): the original idea, where goodbar sits in an agent-assisted software factory, and the loop.
- [Research](research/README.md): the literature behind every control.
- [AGENTS.md](AGENTS.md): conventions for coding agents working on goodbar.

## License

MIT - see [LICENSE](LICENSE).
