# lowbar audit: modmento

- **Grade: D** (below the bar)
- Generated: 2026-12-13T18:37:57+00:00
- Default branch: `main`
- Languages: python
- CI: github-actions

This is a **minimum bar, not a maximum**. A repo at the bar is safe to hand to an agent; it is not finished. Controls above the bar are listed as recommended.

## Summary

| Tier | pass | fail | unknown | n/a |
|---|---|---|---|---|
| required | 7 | 7 | 0 | 1 |
| recommended | 1 | 10 | 0 | 0 |

> 1 required control(s) do not apply to this repository.

## Controls

### Gates an agent cannot bypass

Controls that decide whether the other controls can be skipped, disabled, or satisfied by an agent acting on its own.

| Control | Tier | Status | What it enforces | Finding |
|---|---|---|---|---|
| `actions-pinned` | required | FAIL | Every `uses:` reference in a workflow resolves to an immutable commit SHA, not a mutable tag. | 12 of 12 action references are not pinned to a commit SHA. |
| `branch-protection` | required | FAIL | Nothing merges to the default branch without required status checks passing and at least one approving review. | Branch protection is incomplete: no ruleset requires status checks; no ruleset requires a pull request review. |
| `codeowners-gates` | required | FAIL | Changes to workflow configuration and to test files require review from a designated owner. | No CODEOWNERS file. |
| `least-privilege` | required | pass | Each workflow declares a top-level `permissions:` block, never `write-all`, and no write scope is granted at workflow level on a pull-request-triggered workflow. | Workflows declare explicit least-privilege permissions. |
| `audit-committed` | recommended | FAIL | `.lowbar/audit.json` exists and matches a fresh audit, so regressions in the gates are visible in review. | No committed audit record (.lowbar/audit.json). |

### Code is correct and stays correct

Build, type, lint and test gates — plus the checks that stop the gates themselves from being hollow.

| Control | Tier | Status | What it enforces | Finding |
|---|---|---|---|---|
| `ci-exists` | required | pass | The repository contains a CI definition that runs on the platform's pull-request event. | 3 CI configuration file(s) found. |
| `ci-on-pull-request` | required | pass | At least one workflow is triggered by pull requests (merge requests on GitLab). | 2 workflow(s) run on pull requests. |
| `lint-in-ci` | required | pass | A linter appropriate to the detected languages is invoked in a pull-request-triggered workflow. | Linter runs on pull requests (python: ruff). |
| `lint-scope-complete` | required | FAIL | No source file of a detected language lies outside the paths the linter is invoked on. | 1 source file(s) are outside the paths the linter runs on. |
| `tests-in-ci` | required | pass | A test runner appropriate to the detected languages is invoked in a pull-request-triggered workflow. | Test runner runs on pull requests (python: pytest). |
| `typecheck-in-ci` | required | pass | A type checker or compiler check appropriate to the detected languages runs in a pull-request-triggered workflow. | Type check or build runs on pull requests (python: mypy). |
| `clean-room-install` | recommended | FAIL | A job installs only declared runtime dependencies into a fresh environment and runs a smoke test. | No job installs only the declared runtime dependencies in a fresh environment. |
| `dep-declaration` | recommended | FAIL | A dependency-declaration checker runs in CI (deptry, knip, cargo-deny, or equivalent). | No dependency-declaration checker found in CI for: python (expected one of: deptry / knip / cargo-deny). |
| `mutation-testing` | recommended | FAIL | A mutation tester runs (at least on the diff) in CI or on a schedule. | No mutation tester found in CI for: python (expected one of: mutmut / cargo-mutants / stryker). |

### Known-vulnerable code and secrets do not land

Static security analysis, secret detection, dependency advisories and installer integrity.

| Control | Tier | Status | What it enforces | Finding |
|---|---|---|---|---|
| `dep-vuln-scan` | required | FAIL | A dependency vulnerability scanner runs in a pull-request-triggered workflow. | No dependency vulnerability scanner found in CI for: python (expected one of: pip-audit / cargo-audit / osv-scanner / npm audit / dependency-review-action). |
| `installer-integrity` | required | n/a | Any script that downloads an executable artifact verifies a checksum or signature before installing or running it. | No shell scripts found. |
| `sast-in-ci` | required | FAIL | A SAST engine appropriate to the detected languages runs in a pull-request-triggered workflow. | No static security analyser found in CI for: python (expected one of: semgrep / codeql / bandit). |
| `secret-scanning` | required | FAIL | Platform secret scanning (ideally with push protection) is enabled, or a secret scanner runs in CI. | Secret scanning is disabled and no scanner runs in CI. |

### Dependencies and artifacts are trustworthy

Lockfiles, workflow security, SBOMs, update automation and dependency provenance.

| Control | Tier | Status | What it enforces | Finding |
|---|---|---|---|---|
| `lockfile-committed` | required | pass | The repository commits a lockfile, or pins every dependency in the manifest. | Lockfile or fully pinned manifest present. (requirements pinned with ==) |
| `dependency-automation` | recommended | FAIL | Dependabot or Renovate is configured. | No dependency update automation configured. |
| `sbom` | recommended | pass | Release builds produce an SBOM. | SBOM generation present (sbom). |
| `workflow-security-scan` | recommended | FAIL | zizmor (or an equivalent workflow auditor) runs on the repository's own workflows. | No workflow security scanner runs in CI. |

### Structure does not silently degrade

Advisory signals only. The evidence for hard structural gates is weak; see the 'not enforced' list.

| Control | Tier | Status | What it enforces | Finding |
|---|---|---|---|---|
| `dead-code` | advisory | FAIL | Nothing. Reported, never graded. | No dead-code or unused-dependency tool configured (advisory; not graded). |
| `duplication` | advisory | FAIL | Nothing. Duplication is reported, never graded. | No duplication tool configured (advisory; not graded). |

### Changes are reviewable and traceable

The cheap alignment controls: stated intent, recorded decisions, and a review loop that closes.

| Control | Tier | Status | What it enforces | Finding |
|---|---|---|---|---|
| `agent-instructions` | recommended | FAIL | Nothing. An AGENTS.md (or equivalent) is reported as present. | No agent instructions file. |
| `concurrency-cancel` | recommended | FAIL | Workflows declare a concurrency group that cancels in-progress runs. | No workflow declares a concurrency group. |
| `decision-records` | recommended | FAIL | Nothing. An ADR directory is reported as present. | No decision-record directory. |
| `pr-template` | recommended | FAIL | A pull-request template asks for what changed, how it was verified, and what was explicitly not done. | No pull request template. |

## What to fix

### `actions-pinned` - Third-party CI actions are pinned to a commit SHA (required, FAIL)

**Finding.** 12 of 12 action references are not pinned to a commit SHA.

**Evidence.**
- `.github/workflows/lint.yml:17` - `actions/checkout@v4`
- `.github/workflows/lint.yml:20` - `actions/setup-python@v5`
- `.github/workflows/publish.yml:35` - `docker/setup-buildx-action@v3`
- `.github/workflows/publish.yml:37` - `docker/login-action@v3`
- `.github/workflows/publish.yml:46` - `docker/build-push-action@v5`
- `.github/workflows/publish.yml:60` - `actions/upload-artifact@v4`

**Why this is enforced.** A tag can be repointed at a compromised commit; the action then runs with the workflow's token. Our audit of eight unprotected repos found 71 unpinned action references.

**Evidence base.** Ladisa et al., IEEE S&P 2023; Fares et al., arXiv:2601.14455

**How to fix.**
- Pin every action to a 40-character commit SHA and keep the version in a comment.
- Resolve a tag with: gh api repos/OWNER/REPO/commits/TAG --jq .sha

**Template.** `lowbar/templates/github/security.yml` (copy, then adjust paths and versions).

**Verify.** `python -m lowbar audit .`

### `branch-protection` - Default branch is protected with required checks and a required review (required, FAIL)

**Finding.** Branch protection is incomplete: no ruleset requires status checks; no ruleset requires a pull request review.

**Why this is enforced.** Without this every other control is advisory. Observed in the wild: agents disabling branch protection, and a merge script recording failed checks as passing. 27% of gated merges at one company rested only on an approval an agent submitted through a human account.

**Evidence base.** Manji, arXiv:2610.28683; Denison et al., arXiv:2406.10162

**How to fix.**
- Require status checks to pass before merging.
- Require at least one approving review and dismiss stale reviews.
- Disable force pushes and branch deletion on the default branch.

**Verify.** `python -m lowbar audit . --online`

### `codeowners-gates` - CODEOWNERS covers CI configuration and tests (required, FAIL)

**Finding.** No CODEOWNERS file.

**Why this is enforced.** This is the static proxy for test integrity. Agents delete failing tests rather than fix bugs when a task is impossible, and 32.67% of passing benchmark patches involved cheating or solution leakage. If an agent can edit both the code and the oracle, no test gate means anything.

**Evidence base.** ImpossibleBench, arXiv:2510.20270; SWE-Bench+, arXiv:2410.06992

**How to fix.**
- Create .github/CODEOWNERS with rules covering .github/ and the test directories (or a catch-all '*').
- Enable 'Require review from Code Owners' in branch protection.

**Verify.** `python -m lowbar audit .`

### `dep-vuln-scan` - Dependency vulnerabilities are scanned in CI (required, FAIL)

**Finding.** No dependency vulnerability scanner found in CI for: python (expected one of: pip-audit / cargo-audit / osv-scanner / npm audit / dependency-review-action).

**Why this is enforced.** 81.5% of projects keep outdated dependencies and 69% of developers are unaware of vulnerable ones — advisory-only models fail, so scanning has to be a gate. Automated security PRs are safe (3.2% breakage) and accepted (65.4%).

**Evidence base.** Kula et al., EMSE 2018; Alfadel et al., MSR 2021

**How to fix.**
- Add a dependency vulnerability scanner job for python - expected one of: pip-audit / cargo-audit / osv-scanner / npm audit / dependency-review-action.

**Template.** `lowbar/templates/github/security.yml` (copy, then adjust paths and versions).

**Tools.** `pip-audit` (pip install pip-audit), `cargo-audit` (cargo install cargo-audit), `osv-scanner` (go install github.com/google/osv-scanner/v2/cmd/osv-scanner@latest)

**Verify.** `python -m lowbar audit .`

### `lint-scope-complete` - The lint gate covers every source file (required, FAIL)

**Finding.** 1 source file(s) are outside the paths the linter runs on.

**Evidence.**
- `.github/workflows/lint.yml:29` - `run: ruff check src/ tests/`

**Why this is enforced.** A path-scoped gate fails silently. Our audit found a repo whose CI linted `src/` and `tests/` while the OAuth token script at the repo root was never linted — and CI was green.

**How to fix.**
- Lint is scoped to src/, tests/, leaving 1 python file(s) unchecked (e.g. obtain_refresh_token.py).
- Invoke the linter on the repository root instead of a subset of directories.

**Verify.** `python -m lowbar audit .`

### `sast-in-ci` - Static security analysis runs in CI (required, FAIL)

**Finding.** No static security analyser found in CI for: python (expected one of: semgrep / codeql / bandit).

**Why this is enforced.** SAST is high-precision and low-recall: a single Python tool detects at most 40% of real vulnerabilities and eight together reach 66.7%. AI-generated code carries recurring CWE classes (29.5% of Python and 24.2% of JavaScript Copilot snippets), and agent patches introduced 135 confirmed vulnerabilities versus 12 in developer patches.

**Evidence base.** Esposito et al., EASE 2024; Liu et al., ICSE 2026; Fu et al., TOSEM 2025; Sajadi et al., TOSEM 2026

**How to fix.**
- Add a static security analyser job for python - expected one of: semgrep / codeql / bandit.

**Template.** `lowbar/templates/github/security.yml` (copy, then adjust paths and versions).

**Tools.** `semgrep` (pip install semgrep), `codeql` (github/codeql-action (pinned)), `bandit` (pip install bandit)

**Verify.** `python -m lowbar audit .`

### `secret-scanning` - Secret scanning is enabled (required, FAIL)

**Finding.** Secret scanning is disabled and no scanner runs in CI.

**Why this is enforced.** Thousands of new secrets leak daily across 100k+ repositories, and in agent workflows existing automated and human review failed to detect 81.1% of leaked credentials before integration.

**Evidence base.** Meli et al., NDSS 2019; Sakib et al., arXiv:2607.12428; Basak et al., ESEM 2023

**How to fix.**
- Enable secret scanning and push protection in repository settings.
- Add gitleaks to CI as a second line of defence.

**Template.** `lowbar/templates/github/security.yml` (copy, then adjust paths and versions).

**Tools.** `gitleaks` (gitleaks/gitleaks-action (pinned) or brew install gitleaks)

**Verify.** `python -m lowbar audit .`

### `agent-instructions` - Agent instructions exist (guidance, not enforcement) (recommended, FAIL)

**Finding.** No agent instructions file.

**Why this is enforced.** Context files are followed but do not improve task success and cost over 20% more inference. They are worth having for style and intent — and must never be treated as a control.

**Evidence base.** Gloaguen et al., arXiv:2602.11988; Khatri, arXiv:2607.27250

**How to fix.**
- Add AGENTS.md describing conventions.
- State which CI check enforces each rule that matters - instructions are guidance, not enforcement.

**Verify.** `python -m lowbar audit .`

### `audit-committed` - A current audit record is committed to the repository (recommended, FAIL)

**Finding.** No committed audit record (.lowbar/audit.json).

**Why this is enforced.** Gates erode silently: permissions widen, checks get skipped, lint scope narrows. A committed audit turns 'the gates changed' into a diff.

**How to fix.**
- Run `python -m lowbar audit . --write` and commit .lowbar/audit.json.

**Verify.** `python -m lowbar audit .`

### `clean-room-install` - A clean-room install of the declared dependencies succeeds (recommended, FAIL)

**Finding.** No job installs only the declared runtime dependencies in a fresh environment.

**Why this is enforced.** Our audit found a repo whose pinned dependencies do not import on a supported interpreter while CI stayed green because it installed a dev requirements file on a pinned older Python.

**How to fix.**
- Add a job that creates a fresh environment, installs only declared runtime dependencies, and runs a smoke command.
- Example (Python): python -m venv .venv && .venv/bin/pip install -r requirements.txt && .venv/bin/python -c 'import mypkg'

**Verify.** `python -m lowbar audit .`

### `concurrency-cancel` - Superseded CI runs are cancelled (recommended, FAIL)

**Finding.** No workflow declares a concurrency group.

**Why this is enforced.** Cheap velocity control for a solo developer: pushing twice does not run the slow tier twice.

**How to fix.**
- Add `concurrency: {group: ${{ github.workflow }}-${{ github.ref }}, cancel-in-progress: true}`.

**Verify.** `python -m lowbar audit .`

### `dead-code` - Dead code and unused dependencies are measured (advisory) (advisory, FAIL)

**Finding.** No dead-code or unused-dependency tool configured (advisory; not graded).

**Why this is enforced.** Dead code and unused dependencies widen the attack surface and the review burden, but the effect size does not justify a blocking gate.

**Evidence base.** Latendresse et al., ASE 2022

**How to fix.**
- Optional: add vulture / knip / cargo-udeps.

**Tools.** `vulture` (pip install vulture), `knip` (npm i -D knip), `cargo-udeps` (cargo install cargo-udeps)

**Verify.** `python -m lowbar audit .`

### `decision-records` - Architectural decisions are recorded (recommended, FAIL)

**Finding.** No decision-record directory.

**Why this is enforced.** Our audit found a queue added and removed 45 minutes later across two PRs touching the same four files, with no record of why. Reversal detection is mechanically computable from history; the record is what makes it legible.

**How to fix.**
- Add docs/adr/ with a one-file-per-decision template.

**Verify.** `python -m lowbar audit .`

### `dep-declaration` - Dependencies are declared, and unused ones are flagged (recommended, FAIL)

**Finding.** No dependency-declaration checker found in CI for: python (expected one of: deptry / knip / cargo-deny).

**Why this is enforced.** Undeclared dependencies break clean installs and hide supply-chain surface; 59% of runtime dependencies are unused in production.

**Evidence base.** Latendresse et al., ASE 2022

**How to fix.**
- Add a dependency-declaration checker job for python - expected one of: deptry / knip / cargo-deny.

**Tools.** `deptry` (pip install deptry), `knip` (npm i -D knip), `cargo-deny` (cargo install cargo-deny)

**Verify.** `python -m lowbar audit .`

### `dependency-automation` - Dependency updates are automated (recommended, FAIL)

**Finding.** No dependency update automation configured.

**Why this is enforced.** Automated security PRs are accepted 65.4% of the time, usually merged within a day, and break builds in only 3.2% of cases.

**Evidence base.** Alfadel et al., MSR 2021

**How to fix.**
- Add .github/dependabot.yml (or renovate.json) covering every ecosystem in the repo.

**Tools.** `dependabot` ((platform feature))

**Verify.** `python -m lowbar audit .`

### `duplication` - Duplication is measured (advisory) (advisory, FAIL)

**Finding.** No duplication tool configured (advisory; not graded).

**Why this is enforced.** Clone count is not the risk: most bugs are not associated with clones and clones may be less defect-prone. The fault-inducing pattern is inconsistent edits to clones, and for AI PRs, redundancy that reviewers do not flag.

**Evidence base.** Rahman et al., EMSE 2012; Juergens et al., ICSE 2009; Huang et al., arXiv:2601.21276

**How to fix.**
- Optional: add jscpd and review its output as a prompt, not a gate.

**Tools.** `jscpd` (npm i -g jscpd)

**Verify.** `python -m lowbar audit .`

### `mutation-testing` - Mutation testing runs on changed code (recommended, FAIL)

**Finding.** No mutation tester found in CI for: python (expected one of: mutmut / cargo-mutants / stryker).

**Why this is enforced.** Mutant detection correlates with real fault detection independently of coverage, and Google runs incremental diff-based mutation inside code review. Use it as guidance, not a threshold — and widen scope beyond the diff, because 81% of commit-relevant mutants lie outside changed lines.

**Evidence base.** Just et al., FSE 2014; Petrovic et al., TSE 2021; Ojdanic et al., TOSEM 2023; Papadakis et al., ICSE 2018

**How to fix.**
- Add a mutation tester job for python - expected one of: mutmut / cargo-mutants / stryker.

**Tools.** `mutmut` (pip install mutmut), `cargo-mutants` (cargo install cargo-mutants), `stryker` (npm i -D @stryker-mutator/core)

**Verify.** `python -m lowbar audit .`

### `pr-template` - Pull requests carry a statement of intent (recommended, FAIL)

**Finding.** No pull request template.

**Why this is enforced.** Reviewers need a claim to check the diff against, and agent PRs merge on reviewer engagement rather than on code quality. Our audit found a 2,445-line PR merged with an empty description.

**Evidence base.** Nachuma et al., arXiv:2602.19441

**How to fix.**
- Add .github/pull_request_template.md asking for: what changed and why, how it was verified,
- what was explicitly not done, and which gates were skipped and why.

**Verify.** `python -m lowbar audit .`

### `workflow-security-scan` - A workflow security scanner runs in CI (recommended, FAIL)

**Finding.** No workflow security scanner runs in CI.

**Why this is enforced.** Nine workflow security scanners have major gaps in what they detect, so at least two should run. Our audit found 96 issues across eight repos where a syntax linter found none.

**Evidence base.** Fares et al., arXiv:2601.14455

**How to fix.**
- Add zizmor (and actionlint for syntax) to the security workflow.

**Template.** `lowbar/templates/github/security.yml` (copy, then adjust paths and versions).

**Tools.** `zizmor` (pip install zizmor  # or zizmorcore/zizmor-action (pinned)), `actionlint` (go install github.com/rhysd/actionlint/cmd/actionlint@latest)

**Verify.** `python -m lowbar audit .`

## Tool gaps (no tool exists - candidates for development)

These capabilities are supported by the research but have no mature tool for the detected languages. They are reported, never graded.

| Capability | Languages | Why it matters | Status |
|---|---|---|---|
| `package-existence` | python, rust, typescript, javascript, shell | 5.2% (commercial) to 21.7% (open-source) of LLM-generated code references hallucinated packages, across 205,474 unique names (Spracklen et al., USENIX Security 2025). Repeated hallucinations are an attack surface. | No mature off-the-shelf per-language PR check. Build candidate #1 in research/gaps.md. |
| `test-integrity` | python, rust, typescript, javascript, shell | Agents delete failing tests rather than fix bugs when the task is impossible (ImpossibleBench, 2025); 32.67% of passing benchmark patches involved cheating or leakage (SWE-Bench+, 2024). | Static proxy today: CODEOWNERS on tests/** plus branch protection. Build candidate #2 in research/gaps.md. |
| `weak-test-detector` | python, rust, typescript, javascript, shell | Assertion count strongly correlates with suite effectiveness (Zhang & Mesbah, FSE 2015). Our own measurement: a 46-test suite at 100% coverage still had 2 of 8 mutants survive. | Build candidate #3 in research/gaps.md. |
| `comment-drift` | python, rust, typescript, javascript, shell | 12% of review findings in our dataset were documentation drift; inconsistent changes are ~1.5x more likely to be bug-introducing (arXiv:2409.10781); 1.3B AST-level changes studied (Wen et al., ICPC 2019). | Research prototypes only (DocChecker, CCISolver, HatCUP). Build candidate #4 in research/gaps.md. |

## Deliberately not enforced

These are common proposals that the evidence does not support as gates. Listing them here makes the omission a decision rather than an oversight.

- **Cyclomatic complexity thresholds** - CC is 'no more than a proxy for, and in many cases is outperformed by, lines of code' (Shepperd, 1988), and size/complexity defect models have 'serious theoretical and practical problems' (Fenton & Neil, 1999). A ratchet on new functions is defensible as a readability proxy; a blocking threshold is not evidence-backed.
- **Code smell counts** - After adjusting for file size and change count, none of 12 investigated smells was significantly associated with increased maintenance effort, and size plus change count explained almost all of the variance (Sjøberg et al., TSE 2013). God/Brain classes had fewer defects once size was normalized (Olbrich et al., ICSM 2010).
- **Clone (duplication) count** - The great majority of bugs are not significantly associated with clones, and clones may be less defect-prone (Rahman et al., EMSE 2012). What has support is inconsistent edits to clones (Juergens et al., ICSE 2009) and AI redundancy (Huang et al., 2026).
- **Coverage threshold as a quality target** - Coverage has low-to-moderate correlation with effectiveness when suite size is controlled (Inozemtseva & Holmes, ICSE 2014) and insignificant correlation with post-release defects (Kochhar et al., 2017). Our own measurement: 100% coverage on all four metrics with 2 of 8 mutants surviving.
- **Test-driven development mandate** - Meta-analysis finds a small quality effect and no productivity effect (Rafique & Misic, TSE 2013); a replication found no significant difference between test-first and test-last (Fucci et al., ESEM 2013).
- **Mutation score threshold** - Correlations between mutation score and real fault detection are weak when controlling for suite size (Papadakis et al., ICSE 2018). Use survivors as review prompts.
- **SOLID / design-principle gates** - No reliable deterministic checker exists in any language, and LLM-based detection degrades sharply with code complexity (Pehlivan et al., ASE 2025).
- **Logging density limits** - Files with logging have higher post-release defect density, but removing logs is explicitly not the answer — logging density is a risk indicator, not a defect (Shang et al., EMSE 2015).
- **Identifier naming as a blocking gate** - Abbreviations often perform as well as full words (Lawrie et al., ICPC 2006) and naming flaws correlate with static-analysis findings rather than confirmed defects (Butler et al., WCRE 2009).
- **A model reviewing its own or a sibling model's output as a gate** - Self-preference bias tracks self-recognition (Panickssery et al., 2024), sycophancy is consistent across assistants (Sharma et al., 2023), and model-coupled self-gating enters a rubber-stamp regime where acceptance rises while correctness falls (Song et al., 2026).
- **Rules in AGENTS.md treated as enforcement** - Context files are followed but do not improve task success and increase inference cost by over 20% (Gloaguen et al., 2026). Every rule that matters needs a deterministic check behind it.

## For the agent

1. Work through **What to fix** above, required controls first.
2. Prefer copying a template from `lowbar/templates/` over writing a workflow from scratch.
3. Where a control needs judgement (CODEOWNERS, PR template, decision records), write it.
4. Re-run `python -m lowbar audit . --online` until every required control passes.
5. Commit `.lowbar/audit.json` (`--write`) so the next agent can detect drift.
