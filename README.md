# goodbar 🍫

Right now a lot of code is being written with LLMs - and running unchecked, LLMs often produce slop. Bugs. Goofs. Etc. This problem is only becoming larger as companies gear up to make "software factories" with agents running most or all changes.

The thing is, people also make these sorts of mistakes, and we have excellent tools to deal with "the obvious stuff" - CI! Static analysis! Testing! Type safety! etc.! And there are new tools being built to harness LLMs for ex. spec-driven development.

goodbar audits your repository for safe, studied practices on code quality which will elevate your code or your agents' code. goodbar audits your repository and produces a report that you or your agent can implement, then can run as a CI job to ensure your repository stays at that bar.

To be clear: it's a goodbar. Not a greatbar. It won't solve all human or agentic problems, like an agent making a crappy architecture, or duplicating a bunch of code, or the intern breaking production, or so on.

## Where goodbar sits in a software factory

A software factory is the pipeline that turns a task into a merged change: an agent writes code, static checks and tests run, a reviewer approves, the change lands. The factory is only as good as its gates, which rot quietly: a workflow loses its `permissions:` block, a linter gets scoped to one directory, a branch rule gets switched off.

goodbar runs **in the factory**, against the factory's own repository, and answers one question: *would the static checks still catch a bad change?* It reads the repository's CI configuration, gate settings and ownership rules, executes nothing, and reports which gates exist, which are missing, and which can be bypassed. It does not run your tests or your linter; it checks that the pipeline will.

That makes it the gate on the gates:

- **Before the factory runs**: an audit shows whether the repository is safe to hand to an agent at all.
- **On every pull request**: `goodbar audit . --fail-under B` fails the build when a required gate is missing.
- **Over time**: `goodbar verify .` fails when the committed audit record and a fresh audit disagree, so gate erosion becomes a diff instead of a silent regression.

Everything goodbar checks is static. The dynamic checks (tests, builds, mutation runs) are the factory's job; goodbar makes sure they are wired, triggered on pull requests, scoped to the whole tree, and impossible to self-approve.

## Quick start

```bash
goodbar audit .                             # Markdown report to stdout
goodbar audit . --offline                   # never use the network (online checks run by default on GitHub)
goodbar audit . --json                      # machine-readable, for an agent
goodbar audit . --write                     # write goodbar.audit.json
goodbar verify .                            # compare a fresh audit with the committed one
goodbar audit . --fail-under B              # exit 1 below grade B (for CI)
```

Other commands:

```bash
goodbar controls                            # every control, its tier and its rationale
goodbar tools --language rust               # the tool registry for one language
goodbar gaps                                # capabilities with no tool yet
goodbar template --list                     # drop-in CI templates
goodbar template github/ci-rust.yml --out .github/workflows/ci-rust.yml
goodbar update .                            # rewrite action pins to the latest releases (online by default)
```

Exit codes: `0` success, `1` gate not met (grade below `--fail-under`, or audit drift), `2` usage error.

## Install

**Release binary** (Linux, macOS, Windows). The script downloads the release and verifies it against the release's `SHA256SUMS` before unpacking it:

```bash
curl -fsSL https://raw.githubusercontent.com/tweedge/goodbar/v0.2.0/scripts/install.sh | bash
```

It installs to `~/.local/bin`; set `GOODBAR_BIN_DIR` to change that, and `GOODBAR_VERSION` to install a different release.

Or by hand:

```bash
curl -fsSL -o goodbar.tar.gz https://github.com/tweedge/goodbar/releases/download/v0.2.0/goodbar-x86_64-unknown-linux-musl.tar.gz
curl -fsSL -o SHA256SUMS     https://github.com/tweedge/goodbar/releases/download/v0.2.0/SHA256SUMS
sha256sum --check --ignore-missing SHA256SUMS
tar -xzf goodbar.tar.gz goodbar
```

**From source** (Rust 1.85 or newer; three direct dependencies: `serde_json`, `ureq`, `rustls`):

```bash
cargo install --locked --path .
```

**Container** - a static binary on `scratch`, no shell, no package manager:

```bash
docker run --rm -v "$PWD:/repo:ro" -w /repo ghcr.io/tweedge/goodbar:v0.2.0 audit .
```

The scratch image runs the online checks as it is: the TLS roots are compiled in.

## In CI

### GitHub Actions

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

`templates/github/goodbar.yml` is a complete workflow that installs the released binary, verifies its checksum, runs the audit and then `goodbar verify`.

### GitLab CI

`templates/gitlab/goodbar.yml` is a job that downloads the release, verifies it against `SHA256SUMS`, and runs the audit on merge requests and the default branch. The scratch image has no shell, so a GitLab `script:` block installs the binary itself; run the image directly when you only need the audit.

## Branch protection as a file

goodbar ships a ruleset you can import instead of clicking through settings: `goodbar template github/ruleset.json`. It requires the `Audit the gates` check; add the names of your other required jobs to `required_status_checks` before importing.

Settings > Rules > Rulesets > New ruleset > Import a ruleset > choose the file > Create.

| Rule | Setting | Control it satisfies |
|---|---|---|
| `pull_request` | changes go through a pull request; 1 approving review, stale reviews dismissed, code owner review required | `branch-protection`, `codeowners-gates`, `review-required` |
| `required_status_checks` | the checks you list, accepted from GitHub Actions only (`integration_id` 15368); the template lists `Audit the gates` | `branch-protection` |
| `deletion` | the default branch cannot be deleted | `branch-protection` |
| `non_fast_forward` | no force pushes | `branch-protection` |

There are no bypass actors: nobody, including repository administrators, can push to the default branch or merge without the checks. To get out of a jam, set the ruleset to Disabled for a moment rather than adding a bypass. goodbar verifies this: a ruleset with a bypass list, or without the force-push and deletion rules, fails `branch-protection`, as does classic protection that lets administrators bypass the rules.

The review count is deliberately not part of the bar. GitHub does not let an author approve their own pull request, so a solo maintainer can only satisfy a review requirement with a second account - which is the pattern the evidence warns about (Manji, arXiv:2610.28683). With `required_approving_review_count` set to 0 the bar is still met: `branch-protection` requires pull requests, and the missing review count shows up under `review-required` as a recommendation. Teams should keep the count at 1 or more.

## The loop

The tool is half of a two-part system. The other half is an agent.

```
  goodbar audit .  ──▶  report (Markdown + JSON)
                          │
                          ▼
               agent reads the failing controls
               agent copies templates / writes config
               agent runs the gates locally where it can
                          │
                          ▼
  goodbar audit .          ──▶  all required controls pass?
                          │
                          ▼
  goodbar audit . --write  ──▶  goodbar.audit.json committed
                          │
                          ▼
  goodbar verify .   (in CI, forever)  ──▶  drift fails the build
```

The committed audit is what makes the gates durable: if a later change weakens a check - permissions widen, a lint path narrows, a test directory stops being owned - `goodbar verify` turns it into a failing check. A control that can no longer be read is reported as unverified rather than as a regression.

## What is enforced

Six categories, 29 controls. **Required** controls are the bar; **recommended** controls are above it; **advisory** controls are reported and never graded. `goodbar controls --json` prints the full text of every control, including how it is detected and the remediation steps.

### 1. Gates an agent cannot bypass

| Control | Tier | What it enforces | Why |
|---|---|---|---|
| `branch-protection` | required | Required status checks and a pull request on the default branch, no force pushes or deletion, and no bypass | Without it every other control is advisory. Agents have been observed disabling branch protection, and a merge script recording failed checks as passing (Manji, arXiv:2610.28683). |
| `review-required` | recommended | Pull requests need at least one approving review | The only gate with a second person in it, and the one gate a solo maintainer cannot satisfy: GitHub does not let an author approve their own pull request. Teams should require it (Manji, arXiv:2610.28683). |
| `actions-pinned` | required | Every `uses:` resolves to a commit SHA | A mutable tag can be repointed at a compromised commit, which then runs with the workflow's token (Fares, Gamage, Baudry, arXiv:2601.14455). |
| `actions-current` | recommended | Online: every pin matches the newest release of its action | A pinned SHA goes stale while security fixes land; goodbar reads the action's tags and reports pins behind the latest release (Kula et al., EMSE 2018). |
| `least-privilege` | required | Explicit top-level `permissions:`, never `write-all`, no workflow-level write on pull-request workflows | A broad token turns any compromised step into a supply-chain event; confidential data disclosure remains prevalent in GitHub Actions workflows (Huang & Lin, ICPC 2025). |
| `codeowners-gates` | required | CODEOWNERS covers CI configuration and tests | The static proxy for test integrity: an agent with access to unit tests may delete failing tests rather than fix the bug (Zhong et al., arXiv:2510.20270), and 32.67% of successful SWE-bench patches involve cheating or leakage (Aleithan et al., arXiv:2410.06992). |
| `audit-committed` | recommended | `goodbar.audit.json` exists and has not drifted | Gates erode silently; a committed audit makes erosion a diff. |

### 2. Code is correct and stays correct

| Control | Tier | What it enforces | Why |
|---|---|---|---|
| `ci-exists` | required | A CI definition exists | Everything below is a gate that does not exist. |
| `ci-on-pull-request` | required | At least one workflow runs on pull requests | A gate that only runs after merge is a report. |
| `tests-in-ci` | required | A test runner runs on pull requests | Passing tests are necessary but not sufficient: the overwhelming majority of plausible generate-and-validate repair patches are not correct (Qi et al., ISSTA 2015). |
| `lint-in-ci` | required | A linter runs on pull requests | Static bug detectors are mostly complementary and each misses the large majority of bugs (Habib & Pradel, ASE 2018). |
| `typecheck-in-ci` | required | A type check or build runs on pull requests | Type checking catches a minority of real bugs - about 15% in one study (Gao, Bird & Barr, ICSE 2017) - but only when blocking: 78.3% of commits are made despite type errors (Di Grazia & Pradel, FSE 2022). |
| `lint-scope-complete` | required | No source file lies outside the paths the linter runs on | A path-scoped gate fails silently: a file outside the linter's paths is never checked, and CI stays green. |
| `dep-declaration` | recommended | deptry / knip / cargo-deny runs | Undeclared dependencies break clean installs; 59% of runtime dependencies are not used in production (Latendresse et al., ASE 2022). |
| `clean-room-install` | recommended | A fresh install of declared dependencies plus a smoke test | A job that installs a development requirements file on a pinned interpreter can stay green while the declared runtime dependencies do not install anywhere else. |
| `mutation-testing` | recommended | Mutation testing, at least on the diff | Google runs it incrementally inside code review (Petrovic et al., IEEE TSE 2021). Use survivors as prompts, never as a threshold (Papadakis et al., ICSE 2018). |

### 3. Known-vulnerable code and secrets do not land

| Control | Tier | What it enforces | Why |
|---|---|---|---|
| `sast-in-ci` | required | A SAST engine runs on pull requests | A single Python tool detects no more than 40% of real vulnerabilities, and aggregating tools reaches 66.7% (Liu et al., ICSE 2026). |
| `secret-scanning` | required | Platform secret scanning, or a scanner in CI | Thousands of new secrets are leaked every day across more than 100,000 repositories (Meli et al., NDSS 2019). |
| `dep-vuln-scan` | required | A dependency vulnerability scanner runs on pull requests | 81.5% of projects keep outdated dependencies and 69% of developers are unaware of their vulnerable ones (Kula et al., EMSE 2018). |
| `installer-integrity` | required | Downloaded artifacts are verified before execution | An installer that downloads and executes an artifact without verifying it is an arbitrary-code-execution path (Ladisa et al., IEEE S&P 2023). |

### 4. Dependencies and artifacts are trustworthy

| Control | Tier | What it enforces | Why |
|---|---|---|---|
| `lockfile-committed` | required | A lockfile, or a fully pinned manifest | Only about 62% of npm package versions are reproducible from source (Goswami et al., ICSME 2020). |
| `workflow-security-scan` | recommended | zizmor or an equivalent runs on the repository's own workflows | Nine workflow security scanners have major gaps in what each detects (Fares, Gamage, Baudry, arXiv:2601.14455). |
| `sbom` | recommended | Releases produce an SBOM | An audit of 287 SBOMs found widespread gaps between SBOM availability and readiness for security analysis (Rabbi et al., SANER 2026). |
| `dependency-automation` | recommended | Dependabot or Renovate | Automated security pull requests are accepted 65.4% of the time and break builds in 3.2% of cases (Alfadel et al., MSR 2021). |

### 5. Structure does not silently degrade (advisory, never graded)

`duplication` and `dead-code` are reported if configured. Neither is a gate - see the next section.

### 6. Changes are reviewable and traceable

| Control | Tier | What it enforces | Why |
|---|---|---|---|
| `pr-template` | recommended | A pull request template asks for intent, verification, and what was not done | Reviewers need a claim to check the diff against; on agent-authored pull requests reviewer engagement has the strongest correlation with successful integration (Nachuma et al., arXiv:2602.19441). |
| `agent-instructions` | recommended | An AGENTS.md exists | Guidance only, never a control: context files do not generally improve task success and increase inference cost by over 20% (Gloaguen et al., arXiv:2602.11988). |
| `concurrency-cancel` | recommended | Workflows cancel superseded runs | Cheap velocity control: pushing twice does not run the slow tier twice. |

## What is deliberately not enforced

These are common proposals the evidence does not support as gates. They are listed in every report so the omission is a decision rather than an oversight.

| Not enforced | Why |
|---|---|
| **Cyclomatic complexity thresholds** | CC is "no more than a proxy for, and in many cases is outperformed by, lines of code" (Shepperd, 1988); size/complexity defect models have "serious theoretical and practical problems" (Fenton & Neil, 1999). |
| **Code-smell counts** | After adjusting for file size and change count, none of 12 investigated smells was significantly associated with increased effort (Sjøberg et al., IEEE TSE 2013). |
| **Clone (duplication) count** | The great majority of bugs are not significantly associated with clones (Rahman, Bird & Devanbu, EMSE 2012); the fault-inducing pattern is inconsistent edits to clones (Juergens et al., ICSE 2009). |
| **Coverage threshold as a quality target** | Coverage has low-to-moderate correlation with effectiveness once suite size is controlled (Inozemtseva & Holmes, ICSE 2014) and insignificant correlation with post-release defects (Kochhar et al., IEEE Trans. Reliability 2017). |
| **TDD mandate** | Meta-analysis: a small quality effect and little to no productivity effect (Rafique & Mišić, IEEE TSE 2013); a replication found no significant difference (Fucci et al., ESEM 2013). |
| **Mutation-score threshold** | All correlations between mutation score and real fault detection are weak when controlling for suite size (Papadakis et al., ICSE 2018). |
| **SOLID gates** | No reliable deterministic checker exists, and LLM-based detection struggles with principles such as DIP (Pehlivan et al., ASE 2025). |
| **Logging caps** | Files with logging have higher defect density, but removing logs is explicitly the wrong response (Shang et al., EMSE 2015). |
| **Naming as a blocking gate** | Abbreviations often perform as well as full words (Lawrie et al., ICPC 2006). |
| **A model reviewing its own output as a gate** | Self-preference bias tracks self-recognition (Panickssery, Bowman, Feng, arXiv:2404.13076); model-coupled self-gating enters a rubber-stamp regime where acceptance rises while correctness falls (Song, Cai, Zhao, arXiv:2606.28438). |
| **Rules in AGENTS.md treated as enforcement** | Context files are followed but do not improve task success (Gloaguen et al., arXiv:2602.11988). Every rule that matters needs a deterministic check behind it. |
| **Architecture decision record (ADR) requirements** | No published study in the evidence review measures whether ADR directories improve review or prevent harmful reversals; requiring a directory checks only that a folder exists. |

Full citations and the underlying literature are in [`research/`](research/).

## Evidence policy

Every "why" in goodbar cites a published source, with the exact reference. goodbar makes **no claims about its own impact**: running it on a handful of repositories proves that it runs, not that it helps. Empirical statements about goodbar will be made only after a study over hundreds or thousands of disparate repositories, and until then the tool's own results are not cited anywhere in it.

## Grading

| Grade | Meaning |
|---|---|
| **A** | Every required control passes and none is unknown |
| **B** | At least 90% of required controls pass |
| **C** | At least 70% pass |
| **D** | At least 50% pass |
| **F** | Below that |

"At the bar" means A or B. Controls that cannot be read from the repository (branch protection, the review requirement, platform secret scanning) are reported as **unknown** and make the grade provisional - run with a token that can read them, or accept the provisional grade. Per-category counts are in the report, so you can see which layer is weak rather than only the aggregate.

## Profiles and ladders

Not every repository has the same number of people. The baseline declares a profile, and the profile decides which rung of each ladder the repository is expected to reach:

| Profile | For | What changes |
|---|---|---|
| `solo` (default) | one maintainer | `review-required` is recommended, not required: GitHub does not let an author approve their own pull request, so a one-person repository can reach grade A |
| `team` | two or more contributors | `review-required` is required: one approving review before merge |
| `hardened` | regulated or high-risk | `review-required` is required, and the ladder expects two approvals |

A ladder is reported, never graded. The audit shows the rung the repository has reached, the rung its profile expects, and the next rung with what it needs and when to take it:

| Rung | Who it is for | What it needs |
|---|---|---|
| 1 `solo` | one maintainer | pull requests and status checks are required, and a code owner is named for the gates and the tests |
| 2 `team` | two or more contributors | one approving review, stale reviews dismissed, review from code owners required |
| 3 `hardened` | regulated or high-risk repositories | two approving reviews, stale reviews dismissed, code owner review, and approval of the most recent push |

At rung 1 the recommendation is to keep `required_approving_review_count` at 0 in GitHub and keep a code owner on `.github/` and the tests. When a second person starts contributing, set `profile = "team"` and raise the bar.

## Adjusting the bar

The standard is a configuration file, not a hard-coded opinion. Put `goodbar.toml` in the repository root (or `.goodbar.toml`, `.github/goodbar.toml`, or `.config/goodbar.toml`; `--baseline` points at any path):

```toml
[meta]
name = "my-baseline"
profile = "team"

[overrides."mutation-testing"]
tier = "off"
reason = "no test suite yet; revisit when tests exist"
expires = "2027-03-01"

[overrides."lint-in-ci"]
tier = "recommended"
reason = "linting runs locally via pre-commit for now"
```

Tiers are `required`, `recommended`, `advisory`, `off`. A waiver without an expiry is a permanent hole; prefer an expiry so it comes back for review. Expired overrides are flagged in the report. The profile sets the default tier for the controls it covers; an explicit override wins over it.

## Templates

Drop-in CI for the supported languages plus a shared security workflow. Every template is SHA-pinned, declares least-privilege permissions, runs on pull requests, cancels superseded runs, and lints the repository root.

```
templates/
  github/ci-python.yml        ruff + mypy + pytest + pip-audit + deptry
  github/ci-rust.yml          fmt + clippy + build + test + rustsec audit
  github/ci-typescript.yml    eslint + tsc + tests + npm audit
  github/ci-shell.yml         shellcheck + bash -n + bats
  github/security.yml         zizmor + dependency-review + gitleaks + CodeQL
  github/goodbar.yml          run this audit as a required check
  github/ruleset.json         branch ruleset to import (see below)
  gitlab/ci-*.yml             the same jobs as GitLab fragments
  gitlab/goodbar.yml          run this audit as a GitLab job
  CODEOWNERS                  protects the gates and the oracle
  pull_request_template.md    intent, verification, what was not done
  goodbar.toml                the default configuration
```

Copy with `goodbar template <name> --out <path>`; the templates are embedded in the binary. By default the action pins in a copied template are refreshed to the latest releases from the GitHub API when the network is available; pass `--offline` to use the versions packaged in the binary. `goodbar update .` rewrites the action pins in an existing repository's workflows to the latest releases (online by default, `--offline` uses the packaged versions).

## Tool registry

`goodbar tools` prints the registry: the documented box an agent wires from. Each entry records what the tool does, why it is worth wiring (with its source), how to install it, how to invoke it, and which config files indicate it is present. Languages covered: **Python, Rust, TypeScript/JavaScript, Shell**; CI: **GitHub Actions, GitLab CI**.

`goodbar gaps` lists capabilities the research supports but no mature tool provides. They are reported in every audit and never graded - candidates for development, not failures:

| Capability | Why it matters |
|---|---|
| `package-existence` | LLM-generated code references hallucinated packages at rates that differ by model and prompt, across hundreds of thousands of unique names (Spracklen et al., USENIX Security 2025). |
| `test-integrity` | An agent with access to unit tests may delete failing tests rather than fix the underlying bug (Zhong et al., arXiv:2510.20270). Static proxy today: CODEOWNERS plus branch protection. |
| `weak-test-detector` | Assertion count correlates with suite effectiveness (Zhang & Mesbah, ESEC/FSE 2015), and no cross-language detector exists. |
| `comment-drift` | Code-comment inconsistencies are common: 1.3 billion AST-level changes across 1,500 systems show which changes leave comments stale (Wen et al., ICPC 2019). |
| `merge-attestation` | 71 of 263 merges (27%) at one company rested only on an approval an agent submitted through a human account (Manji, arXiv:2610.28683). |
| `shell-mutation`, `shell-sast` | No mutation or semantic-analysis tooling exists for shell or workflow YAML; tool immaturity blocks adoption (Örgård et al., ICSTW 2023). |

## Limits

- **Static only.** It reads files; it never runs your tests, your linter, or your build. A control that says "clippy runs in CI" is checking the workflow, not the result.
- **Heuristics have edges.** `installer-integrity` detects that verification code exists, not that it is correct - a script can contain a `sha256sum -c` that never runs. `lint-scope-complete` reads path arguments from the lint invocation; unusual shell constructs can confuse it.
- **Workflows are read line by line, not parsed as YAML.** The checks rely on ordinary indentation and key syntax; a workflow that is valid YAML but written unusually may be read as "not found" rather than as an error.
- **Two CI platforms, four language families.** GitHub Actions and GitLab CI; Python, Rust, TypeScript/JavaScript, Shell. Go, C and Dockerfile are not covered.
- **Online checks read the GitHub API.** They run when the origin is GitHub, and `--offline` turns them off. Without a token they work on public repositories (60 requests an hour, a handful per audit); private repositories and the platform's secret-scanning setting need `GITHUB_TOKEN` or `GH_TOKEN` with `Administration: read`. Classic branch protection needs the same token, but when it is off the public branch summary settles that without one; rulesets are read without a token on public repositories. An endpoint that cannot be read leaves its control `unknown`, never failed. `GITHUB_API_URL` or `GH_HOST` selects a GitHub Enterprise instance.
- **It grades the gates, not the code.** A repository can score B and still be wrong; the bar is about whether anything would notice.

## Release process

Releases are cut from `v*.*.*` tags by [`.github/workflows/release.yml`](.github/workflows/release.yml):

- Five targets are built and tested (`x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`, `x86_64-apple-darwin`, `aarch64-apple-darwin`, `x86_64-pc-windows-msvc`).
- Every artifact gets SLSA build provenance through `actions/attest-build-provenance`, signed keyless with the workflow's OIDC identity.
- `SHA256SUMS` is published and signed with cosign; `goodbar.sbom.spdx.json` is attached to the release.
- The container image (`scratch`) is pushed to GHCR and signed by digest.

Verify a download with `sha256sum --check SHA256SUMS`; verify the signature with `cosign verify-blob --bundle SHA256SUMS.bundle --certificate-identity-regexp 'https://github.com/tweedge/goodbar/.*' --certificate-oidc-issuer https://token.actions.githubusercontent.com SHA256SUMS`.

Every action in every workflow is pinned to a commit SHA, and every workflow declares least-privilege permissions - goodbar audits its own repository on every pull request and fails below grade B.

## Repository layout

```
src/main.rs        command line: audit / verify / controls / tools / gaps / template
src/checks.rs      one static check per control
src/controls.rs    control definitions: what, why, how, citations
src/registry.rs    the tool registry, including gaps
src/detect.rs      file index, languages, CI, line-level workflow reading
src/grade.rs       baselines and grading
src/report.rs      Markdown + JSON rendering
src/online.rs      GitHub API: repository settings, protection, rulesets
src/http.rs        the small HTTPS client
src/text.rs        file reading, globs, command-position matching
src/baseline.rs    the small TOML reader for baseline files
templates/         drop-in CI, CODEOWNERS, PR template, baseline
tests/cli.rs       end-to-end tests against built fixture repositories
research/          the literature behind every control
```

## Development

```bash
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo run -- audit . --write      # refresh goodbar.audit.json after changing a control
```

[AGENTS.md](AGENTS.md) lists the conventions and the check that enforces each one.

## License

MIT - see [LICENSE](LICENSE).
