# lowbar

**The lowest bar your repositories should clear.**

`lowbar` audits a repository against a research-backed *minimum* set of quality
gates — the controls that stop an AI-assisted change from landing unverified —
and produces a report that a coding agent can act on.

It is static (it reads configuration and files, executes nothing), has **no
third-party dependencies**, and is deliberately small: the tool measures, the
agent wires, and the tool re-measures to prove it.

The name is the joke and the specification: this is a floor, not a ceiling. A
repository at the bar is safe to hand to an agent. It is not finished.

This is the *assess → propose → apply → verify* loop from
[docs/vision.md](docs/vision.md), for repositories.

---

## Quick start

```bash
python -m lowbar audit .                  # markdown report to stdout
python -m lowbar audit . --online         # also read branch protection via gh
python -m lowbar audit . --json           # machine-readable, for an agent
python -m lowbar audit . --write          # commit .lowbar/audit.json
python -m lowbar verify .                 # compare a fresh audit with the committed one
python -m lowbar audit . --online --fail-under B   # exit 1 below grade B (for CI)
```

To audit a repository from anywhere without installing:

```bash
/home/tweedge/lowbar/bin/lowbar audit /path/to/repo --online
```

Other commands:

```bash
python -m lowbar controls                 # every control, grouped by category
python -m lowbar tools --language rust    # the tool registry for one language
python -m lowbar gaps                     # capabilities with no tool yet
python -m lowbar template --list          # drop-in CI templates
python -m lowbar template github/ci-python.yml --out .github/workflows/ci-python.yml
```

Requires Python 3.11+ and nothing else. `--online` uses the `gh` CLI if present.

---

## The loop

The tool is half of a two-part system. The other half is an agent.

```
  lowbar audit .  ──▶  report (md + json)
                         │
                         ▼
              agent reads "What to fix"
              agent copies templates / writes config
              agent runs the gates locally where it can
                         │
                         ▼
  lowbar audit . --online  ──▶  all required controls pass?
                         │
                         ▼
  lowbar audit . --write  ──▶  .lowbar/audit.json committed
                         │
                         ▼
  lowbar verify .   (in CI, forever)  ──▶  drift fails the build
```

The committed audit is what makes the gates durable: if a later change weakens a
check — permissions widen, a lint path narrows, a test directory stops being
owned — `lowbar verify` turns it into a failing check instead of a silent
regression.

---

## What is enforced

Six categories, 28 controls. **Required** controls are the minimum bar;
**recommended** controls are above it; **advisory** controls are reported and
never graded.

### 1. Gates an agent cannot bypass

| Control | Tier | What it enforces | Why |
|---|---|---|---|
| `branch-protection` | required | Required status checks + ≥1 approving review on the default branch | Without it every other control is advisory. Agents have been observed disabling branch protection, and a merge script recording failed checks as passing. |
| `actions-pinned` | required | Every `uses:` resolves to a commit SHA | A tag can be repointed at a compromised commit, which then runs with the workflow's token. |
| `least-privilege` | required | Explicit top-level `permissions:`, never `write-all`, no workflow-level write on PR-triggered workflows | A broad default token turns any compromised step into a supply-chain event. |
| `codeowners-gates` | required | CODEOWNERS covers CI config and tests | The static proxy for **test integrity**: if an agent can edit both the code and the oracle, no test gate means anything. |
| `audit-committed` | recommended | `.lowbar/audit.json` exists and has not drifted | Gates erode silently; a committed audit makes erosion a diff. |

### 2. Code is correct and stays correct

| Control | Tier | What it enforces | Why |
|---|---|---|---|
| `ci-exists` | required | A CI definition exists | Everything below is a gate that does not exist. |
| `ci-on-pull-request` | required | At least one workflow runs on pull requests | A gate that only runs after merge is a report. |
| `tests-in-ci` | required | A test runner runs on PRs | Primary regression control — necessary, not sufficient. |
| `lint-in-ci` | required | A linter runs on PRs | High precision on known-bad patterns; complementary analyzers catch more than any one. |
| `typecheck-in-ci` | required | A type check or build runs on PRs | Types catch a minority of real bugs, but only when blocking: 78.3% of commits land despite type errors when checking is advisory. |
| `lint-scope-complete` | required | No source file lies outside the paths the linter runs on | A path-scoped gate fails silently. This control exists because we found a repo whose CI linted `src/` and `tests/` while the OAuth script at the root was never linted — and CI was green. |
| `dep-declaration` | recommended | deptry / knip / cargo-deny | Undeclared dependencies break clean installs; unused ones widen the attack surface. |
| `clean-room-install` | recommended | A fresh install of *declared* deps + smoke test | We found a repo whose pinned dependencies do not import on a supported interpreter while CI stayed green. |
| `mutation-testing` | recommended | Mutation testing on the diff | Mutant detection correlates with real fault detection independently of coverage; Google runs it in code review. Use survivors as prompts, not as a threshold. |

### 3. Known-vulnerable code and secrets do not land

| Control | Tier | What it enforces | Why |
|---|---|---|---|
| `sast-in-ci` | required | A SAST engine runs on PRs | SAST is high-precision, low-recall: one Python tool finds ≤40% of real vulnerabilities, eight together 66.7%. AI-generated code carries recurring CWE classes. |
| `secret-scanning` | required | Platform secret scanning (ideally push protection) or a CI scanner | In agent workflows, existing automated and human review missed 81.1% of leaked credentials before integration. |
| `dep-vuln-scan` | required | A dependency vulnerability scanner runs on PRs | 81.5% of projects keep outdated dependencies and 69% of developers do not know they are vulnerable — advisory models fail. |
| `installer-integrity` | required (if shell scripts exist) | Downloaded artifacts are verified before execution | We found an installer that downloads and executes a release binary with no integrity check at all. |

### 4. Dependencies and artifacts are trustworthy

| Control | Tier | What it enforces | Why |
|---|---|---|---|
| `lockfile-committed` | required | A lockfile, or a fully pinned manifest | Only ~62% of npm versions are reproducible; floating versions make "the tests passed" refer to an unknown dependency set. |
| `workflow-security-scan` | recommended | zizmor (or equivalent) runs on the repo's own workflows | Nine workflow scanners have major gaps in what they detect; run more than one. |
| `sbom` | recommended | Releases produce an SBOM | SBOM presence is not SBOM usability — validate completeness, not existence. |
| `dependency-automation` | recommended | Dependabot or Renovate | Automated security PRs are accepted 65.4% of the time and break builds 3.2% of the time. |

### 5. Structure does not silently degrade (advisory, never graded)

`duplication` and `dead-code` are reported if configured. Neither is a gate —
see the next section for why.

### 6. Changes are reviewable and traceable

| Control | Tier | What it enforces | Why |
|---|---|---|---|
| `pr-template` | recommended | A PR template asks for intent, verification, and what was *not* done | Reviewers need a claim to check the diff against; agent PRs merge on reviewer engagement, not on code quality. We found a 2,445-line PR merged with an empty description. |
| `agent-instructions` | recommended | An AGENTS.md exists | Guidance only, **never a control**: context files are followed but do not improve outcomes and cost >20% more inference. |
| `decision-records` | recommended | An ADR directory exists | We found a queue added and removed 45 minutes later across two PRs, with no record of why. |
| `concurrency-cancel` | recommended | Workflows cancel superseded runs | Cheap velocity control for a solo developer. |

---

## What is deliberately *not* enforced

These are common proposals the evidence does not support as gates. They are
listed in every report so the omission is a decision rather than an oversight.

| Not enforced | Why |
|---|---|
| **Cyclomatic complexity thresholds** | CC is "no more than a proxy for, and in many cases is outperformed by, lines of code" (Shepperd 1988); size/complexity defect models have "serious theoretical and practical problems" (Fenton & Neil 1999). A ratchet on *new* functions is defensible as a readability proxy; a blocking threshold is not. |
| **Code-smell counts** | After adjusting for file size and change count, none of 12 smells predicted maintenance effort, and size + change count explained almost all the variance (Sjøberg et al., TSE 2013). |
| **Clone (duplication) count** | Most bugs are not associated with clones, and clones may be *less* defect-prone (Rahman et al., EMSE 2012). The fault-inducing pattern is *inconsistent edits* to clones (Juergens et al., ICSE 2009) and AI redundancy reviewers do not flag (Huang et al. 2026). |
| **Coverage threshold as a quality target** | Coverage has low-to-moderate correlation with effectiveness controlling for suite size (Inozemtseva & Holmes, ICSE 2014) and insignificant correlation with post-release defects (Kochhar et al. 2017). Our own measurement: 100% coverage on all four metrics with 2 of 8 mutants surviving. |
| **TDD mandate** | Meta-analysis: small quality effect, no productivity effect (Rafique & Mišić 2013); a replication found no significant difference (Fucci et al. 2013). |
| **Mutation-score threshold** | Correlations with real fault detection are weak when controlling for suite size (Papadakis et al., ICSE 2018). |
| **SOLID gates** | No reliable deterministic checker exists; LLM-based detection degrades sharply with complexity (Pehlivan et al., ASE 2025). |
| **Logging caps** | Files with logging have higher defect density, but removing logs is explicitly not the answer (Shang et al., EMSE 2015). |
| **Naming as a blocking gate** | Abbreviations often perform as well as full words (Lawrie et al. 2006); naming flaws correlate with static-analysis findings, not confirmed defects (Butler et al. 2009). |
| **A model reviewing its own output as a gate** | Self-preference bias tracks self-recognition (Panickssery et al. 2024); model-coupled self-gating enters a rubber-stamp regime where acceptance rises while correctness falls (Song et al. 2026). |
| **Rules in AGENTS.md treated as enforcement** | Context files are followed but do not improve task success (Gloaguen et al. 2026). Every rule that matters needs a deterministic check behind it. |

Full citations and the underlying research are in [`research/`](research/).

---

## Grading

| Grade | Meaning |
|---|---|
| **A** | At the bar, and ≥75% of recommended controls pass |
| **B** | At the bar: every applicable required control passes |
| **C** | ≥80% of required controls pass |
| **D** | ≥50% of required controls pass |
| **F** | Below that |
| **N/A** | No required control applies |

"At the bar" is a separate boolean: every required control passes, with none
unknown. Controls that cannot be verified offline (branch protection, platform
secret scanning) are reported as **unknown** and make the grade provisional —
re-run with `--online` to resolve them.

Per-category counts are in the report, so you can see which layer is weak rather
than only the aggregate.

---

## Adjusting the bar

The standard is a baseline file, not a hard-coded opinion. Put
`.lowbar/baseline.toml` in the repository (or pass `--baseline`):

```toml
[meta]
name = "my-baseline"

[overrides."mutation-testing"]
tier = "off"
reason = "no test suite yet; revisit when tests exist"
expires = "2027-03-01"

[overrides."lint-in-ci"]
tier = "recommended"
reason = "linting runs locally via pre-commit for now"
```

Tiers are `required`, `recommended`, `advisory`, `off`. A waiver without an
expiry is a permanent hole; prefer an expiry so it comes back for review.
Expired overrides fall back to the default tier and are flagged in the report.

---

## Templates

Drop-in CI for the four supported languages plus a shared security workflow.
Every template is SHA-pinned, declares least-privilege permissions, runs on pull
requests, cancels superseded runs, and lints the repository root (so
`lint-scope-complete` passes).

```
lowbar/templates/
  github/ci-python.yml        ruff + mypy + pytest + pip-audit + deptry
  github/ci-rust.yml          fmt + clippy + build + test + rustsec audit
  github/ci-typescript.yml    eslint + tsc + tests + npm audit
  github/ci-shell.yml         shellcheck + bash -n + bats
  github/security.yml         zizmor + dependency-review + gitleaks + CodeQL
  github/lowbar.yml           run this audit as a required check
  gitlab/ci-*.yml             the same jobs as GitLab fragments
  CODEOWNERS                  protects the gates and the oracle
  pull_request_template.md    intent, verification, what was not done
```

Copy with `python -m lowbar template <name> --out <path>`.

---

## Tool registry

`lowbar tools` prints the registry: the documented box an agent wires from. Each
entry records what the tool does, why it is worth wiring (with the research
reason), how to install it, how to invoke it, and which config files indicate it
is present. Languages covered: **Python, Rust, TypeScript/JavaScript, Shell**;
CI: **GitHub Actions, GitLab CI**.

### Capability gaps

`lowbar gaps` lists capabilities the research supports but no mature tool
provides. These are reported in every audit and never graded — they are
candidates for development, not failures:

| Capability | Why it matters |
|---|---|
| `package-existence` | 5.2%–21.7% of LLM-generated code references packages that do not exist, across 205,474 unique hallucinated names. Repeated hallucinations are an attack surface. |
| `test-integrity` | Agents delete failing tests rather than fix bugs when a task is impossible; 32.67% of passing benchmark patches involved cheating or leakage. Static proxy today: CODEOWNERS + branch protection. |
| `weak-test-detector` | Assertion count predicts suite effectiveness, and no cross-language detector exists. |
| `comment-drift` | 12% of review findings in our dataset were documentation drift; research prototypes only. |
| `merge-attestation` | 27% of merges at one company rested on an approval an agent submitted through a human account. |
| `shell-mutation`, `shell-sast` | Shell and CI YAML are the largest review-finding category and have no adequacy or semantic tooling. |

---

## Prototype results

Run against three repositories on 2026-12-13 (`--online`):

| Repo | Grade | Required pass/fail | Most interesting finding |
|---|---|---|---|
| `torrent-fish` | **D** | 10 / 5 | 17 of 17 action references unpinned; no SAST or dependency-vulnerability gate |
| `modmento` | **D** | 7 / 7 | `lint-scope-complete` fails: CI lints `src/ tests/` and never lints `obtain_refresh_token.py`, the OAuth token script |
| `keep-at` | **D** | 10 / 5 | `installer-integrity` fails: `scripts/install.sh:57` downloads a release binary and installs it with no checksum verification |

All three fail `branch-protection` and `codeowners-gates` — which is the point:
every other control is advisory until those two exist.

Reports are in [`reports/`](reports/) (Markdown and JSON).

---

## Limits

- **Static only.** It reads files; it never runs your tests, your linter, or your
  build. A control that says "ruff runs in CI" is checking the workflow, not the
  result.
- **Heuristics have edges.** `installer-integrity` detects that verification
  *code exists*, not that it is correct — a script can contain `sha256sum -c`
  that never runs. `lint-scope-complete` parses path arguments from the lint
  invocation; unusual shell constructs can confuse it.
- **Two CI platforms, four languages.** GitHub Actions and GitLab CI; Python,
  Rust, TypeScript/JavaScript, Shell. Go, C and Dockerfile are not covered.
- **Online checks need `gh`.** Branch protection and platform secret scanning
  cannot be read from the repository, so they are `unknown` offline.
- **It grades the gates, not the code.** A repo can score B and still be wrong;
  the bar is about whether anything would notice.

---

## Repository layout

```
lowbar/                    the tool (no third-party dependencies)
  cli.py                   audit / verify / controls / tools / gaps / template
  detect.py                language + CI detection, workflow parsing
  yamlmini.py              minimal YAML subset parser (PyYAML-free)
  checks.py                one static check per control
  controls.py              control definitions: what, why, how, citations
  registry.py              the tool registry, including gaps
  grade.py                 baselines and grading
  report.py                Markdown + JSON rendering
  online.py                optional gh-backed checks
  templates/               drop-in CI, CODEOWNERS, PR template
  baselines/default.toml   the default bar
research/                  the literature and measurements behind every control
reports/                   audit output for the three prototype repositories
```
