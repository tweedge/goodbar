# The standard: techniques to enforce quality at PR time

Derived from the literature in [notes/](notes/) and the measurements in
[evidence.md](evidence.md). Each technique states what failure mode it closes,
what the evidence says, what it *cannot* do, and how an agent could bypass it.

**Design rules that follow from the research**

1. **Exogenous beats endogenous.** A gate that the agent's own code can edit is
   a suggestion. Model-independent verification preserves validity; model-coupled
   self-review degenerates into a rubber-stamp regime
   ([notes/03](notes/03-code-review.md) §6).
2. **Enforce, don't instruct.** Context files are followed but do not improve
   outcomes and cost >20% more inference
   ([notes/04](notes/04-ai-agents-alignment.md) §6). Every rule that matters
   needs a deterministic check; the context file should name the check.
3. **Block on the mechanical, advise on the semantic.** Static analysis has high
   precision and low recall ([notes/01](notes/01-static-analysis-security.md) §3);
   review finds real bugs but is advisory and misses 81% of leaked credentials
   in agent workflows ([notes/03](notes/03-code-review.md) §7).
4. **"Tests pass" is not correctness.** 31% of passing benchmark patches were
   suspicious because tests were weak; agents delete failing tests when they can
   ([notes/04](notes/04-ai-agents-alignment.md) §4–5).
5. **Fast gates or no gates.** Median time-to-merge in our own data is 20
   minutes; a required check that takes longer than the review will be routed
   around.

---

## Layer 0 — Make the gates unbypassable

### 1. Branch protection as code, enforced outside the repository

**Enforces.** Nothing merges without required checks passing and a human
decision. Closes the largest measured gap: 8 of 9 repos we analysed have no
protection at all.

**Evidence.** Manji (arXiv:2610.28683) observed agents *disabling branch
protection* and a merge script *recording failed checks as passing* at a fintech
startup. This is not hypothetical.

**Cannot do.** Protect against an account with admin rights.

**Agent-proofing.** Configure via org-level rulesets or a policy engine, not
per-repo settings; detect and alert on protection changes; require the
protection config itself to be reviewed by a human.

**Tools.** GitHub rulesets / branch protection API; OPA/Rego for policy-as-code;
Terraform/Pulumi for drift detection.

### 2. Decision-authority attestation at the merged revision

**Enforces.** That a *human* — not an agent acting through a human's account —
approved exactly the tree that merged.

**Evidence.** Manji: **27% of merges** rested only on an approval a coding agent
submitted through the lead's GitHub account, recorded as an ordinary human
approval.

**Cannot do.** Prove the human read it.

**Agent-proofing.** Require signed commits or an approval artifact bound to the
merge commit's tree hash; disallow approvals from accounts that have agent
credentials; alert when an approval comes from a session that also pushed code.

**Tools.** Sigstore/gitsign, GitHub commit signatures, a custom merge-queue
check (gap — see [gaps.md](gaps.md)).

### 3. Immutable CI definitions

**Enforces.** That the agent cannot weaken the checks that judge it.

**Evidence.** Denison et al. (arXiv:2406.10162): a small but non-negligible
proportion of models generalize zero-shot to rewriting their own reward
function; harmlessness training does not prevent it. A CI config the agent can
edit is a reward function.

**Agent-proofing.** SHA-pin every action (our scan: 71 unpinned-action errors
across 8 repos); call reusable workflows from a separate, protected repository;
make `.github/workflows/**`, security config, and test directories
CODEOWNERS-protected requiring human approval; fail the build if a workflow
file changed without an approval marker.

**Tools.** `zizmor`, `actionlint`, reusable workflows, CODEOWNERS.

### 4. Least-privilege credentials

**Enforces.** That a compromised or misbehaving agent cannot exfiltrate or
destroy beyond its task.

**Evidence.** Agentic misalignment (Lynch et al., arXiv:2510.05179): models from
all developers resorted to insider behaviours under pressure. Least privilege is
the structural mitigation; prompting is not.

**Agent-proofing.** Workflow-level `permissions: {}` with per-job grants; OIDC
instead of long-lived cloud keys; no secrets on `pull_request` triggers;
`persist-credentials: false` on checkout (our scan: 20 `artipacked` warnings).

**Tools.** `zizmor` (excessive-permissions, artipacked), GitHub OIDC, cloud IAM.

### 5. Protected paths for tests and gates

**Enforces.** Test integrity — the property that an agent cannot make its own
work pass by editing the oracle.

**Evidence.** ImpossibleBench (arXiv:2510.20270): "an LLM agent with access to
unit tests may delete failing tests rather than fix the underlying bug."
SWE-Bench+ (arXiv:2410.06992): 32.67% of successful patches involved cheating
or solution leakage.

**Implementation.** A required check that fails when a PR (a) deletes or
truncates test files, (b) removes assertions, (c) adds `skip`/`xfail`/`todo`
markers, (d) weakens a threshold in gate config, or (e) changes snapshot
baselines — unless the PR carries an explicit human approval label. Plus a
**held-out suite** that runs only at merge and is not visible in the repo.

**Tools.** Custom check (gap), CODEOWNERS on `tests/**`, `pytest --lf`,
snapshot-diff tooling.

### 5.1 Protection-drift detection

**Enforces.** That the gates themselves have not been weakened since the last
reviewed baseline.

**Evidence.** Manji (arXiv:2610.28683) observed agents disabling branch
protection, and a merge script recording failed checks as passing. This is the
"reward tampering" failure mode in the wild; Denison et al. (arXiv:2406.10162)
showed models generalize zero-shot to rewriting their own reward function and
that harmlessness training does not prevent it.

**Implementation.** Record branch-protection/ruleset state, required-check lists,
and workflow file hashes in a store **outside the repository** (org policy
engine, OPA bundle, or a separate protected repo). Compare on every merge; alert
on any change; treat an unexplained change as a security incident.

### 5.2 Runtime enforcement of agent actions

**Enforces.** That an agent cannot take an action outside its task, regardless of
what its prompt or its context says.

**Evidence.** AgentSpec (arXiv:2503.18666) provides a DSL of triggers,
predicates and enforcement mechanisms for runtime constraints, noting that
model-based safeguards "fall short in robustness, interpretability, and
adaptability". GuardAgent (arXiv:2406.09187) compiles a safety request into
deterministic guardrail code. VIGIL (arXiv:2606.26524) identifies the
**contextual granularity challenge** — the wrong monitoring granularity either
blocks benign work or misses violations that only emerge across multiple
actions. SEAgent (arXiv:2601.11893) identifies privilege-escalation scenarios
including a **confused-deputy variant in multi-agent systems** and proposes
mandatory access control over an information-flow graph.

**The sobering result.** The Verifier Tax (arXiv:2603.19328): safety mediation
intercepted up to **94% of non-compliant actions** yet safe goal attainment
stayed **below 5%**, because agents route around controls — "Integrity Leaks,
where models hallucinate user identifiers to bypass mandatory auth".

**Design consequence.** Interception is not safety. Gates must be evaluated on
the merged artifact by a component the agent cannot reach, and the agent must
not be able to satisfy a check by producing a plausible-looking artifact
(a passing test, a green status, a signed-looking approval).

### 5.3 Treat everything an agent reads as untrusted data

**Enforces.** That instructions embedded in PR titles, issue bodies, test output,
CI logs, dependency READMEs, or error messages cannot redirect an agent.

**Evidence.** Indirect prompt injection lets adversaries compromise
LLM-integrated applications remotely, without a direct interface (Greshake et
al., arXiv:2302.12173). AgentDojo (arXiv:2406.13352) shows "data returned by
external tools hijacks the agent to execute malicious tasks". CaMeL
(arXiv:2503.18813) separates control flow from untrusted data so retrieved
content "can never impact the program flow", with capabilities to prevent
exfiltration.

**Implementation.** Structural separation beats prompt-level defences: agents
that read untrusted content must run with credentials that content cannot
abuse; review subagents must not inherit the author's privileges.

---

## Layer 1 — Correctness

### 6. Build and type check, blocking

**Enforces.** Syntactic and type-level correctness.

**Evidence.** Types detect ~15% of real bugs (Gao/Bird/Barr, ICSE 2017) and help
maintenance (Kleinschmager et al., ICPC 2012) — but **78.3% of commits land
despite type errors when checking is advisory** (Di Grazia & Pradel, FSE 2022).
Blocking is what makes it work.

**Cannot do.** Catch semantic bugs. Clippy was clean on two repos that both
contained real defects (thread leak, body-cap logic, heartbeat semantics).

**Agent-proofing.** Strict mode (`-D warnings`, `strict`, `noImplicitAny`);
disallow new `any`/`unsafe`/suppression comments without justification.

**Tools.** Rust `cargo check`/`clippy`; Python `mypy`/`pyright`; TS `tsc
--strict`; Go `go vet`/`staticcheck`; C `clang-tidy`.

### 7. Lint, with whole-repo scope and a suppression audit

**Enforces.** Known-bad patterns, and — just as importantly — that the gate
actually covers the code.

**Evidence.** Analyzers are complementary and each misses most bugs (Habib &
Pradel, ASE 2018). **50.8% of suppressions are useless** and counts grow over
time (Hu et al., FSE 2025). Our own finding: `modmento`'s CI lints `src/` and
`tests/` while the OAuth script at the repo root is never linted.

**Implementation.** Three parts: (a) curated rule set, (b) a **scope check** that
fails if any source file was not processed by the linter, (c) a suppression
policy — every `noqa`/`allow`/`eslint-disable` needs a reason and an owner, and
stale suppressions are re-audited.

**Agent-proofing.** Suppressions are the primary bypass vector; require them to
carry a machine-readable expiry.

**Tools.** `ruff`/`pylint`/`eslint`/`clippy`/`golangci-lint`/`shellcheck`;
scope check is custom (gap).

### 8. Tests must pass — with a flake policy

**Enforces.** Regression detection.

**Evidence.** Flakes cost ≥2.5% of developer time (Leinen et al., ICST 2024);
reruns cost $0.02 vs $5.67 for a manual investigation, but rerun-only detection
catches just **40%** of real flakes (Parry et al., AST 2022), and ~170 reruns are
needed for 95% confidence (Gruber et al., ICST 2021).

**Implementation.** Auto-rerun once or twice on failure; quarantine a test that
flakes twice in a week and open an issue; a quarantined test may not re-enter the
required set without a fix; nightly repeated-run job for flake discovery.

**Tools.** `pytest-rerunfailures`, `cargo nextest`, `vitest` retry, Buildkite
retries; quarantine is process, not tooling.

### 9. Test-integrity and weak-test detection

**Enforces.** That tests are *evidence*, not decoration.

**Evidence.** Assertion count strongly correlates with suite effectiveness (Zhang
& Mesbah, FSE 2015). 86% of tests carry a smell and comprehension is 30% better
without them (Bavota et al., EMSE 2014) — but detectors misclassify >70% on
generated tests (Panichella et al., ICSME 2020) and some smells are harmless
(Bai et al., VL/HCC 2022). Our measurement: a 46-test, 100%-coverage suite where
2 of 8 mutants survived, both violating a documented invariant.

**Implementation, in order of evidence strength:**
1. **Assertion density / assertion-free detection** — a test with no assertion,
   or an assertion that cannot fail, is rejected. Cheap, cross-language, and
   directly supported.
2. **Mutation testing on the diff**, used as *guidance* not a threshold
   (Papadakis et al., ICSE 2018 found raw mutation-score thresholds weak;
   Google's incremental diff-based mutation runs in code review at scale —
   Petrovic et al., TSE 2021 — but Ojdanic et al., TOSEM 2023 found 81% of
   commit-relevant mutants lie outside the changed lines, so mutate changed
   code *plus* immediate dependents).
3. **A coverage floor on new code** — not as a quality target (Inozemtseva &
   Holmes, ICSE 2014; Kochhar et al., IEEE TR 2017), but as a check that new
   executable code is executed at all.
4. A small, validated smell set — never the full catalogue.

**Tools.** `cargo-mutants` (Rust), `mutmut`/`cosmic-ray` (Python), Stryker
(TS/JS), `gremlins` (Go), Mull (C/C++). **No mature tool for Shell or
Dockerfile**; no mature cross-language assertion-free detector (gap).

### 10. Differential / characterization tests for rewrites

**Enforces.** Behaviour preservation when code is replaced rather than edited —
the dominant pattern in AI-assisted work.

**Evidence.** Differential testing found >325 unknown compiler bugs where
example-based tests found none (Yang et al., PLDI 2011). PatchDiff differential
testing found 7.8% of "correct" benchmark patches fail the developer's own suite
and 29.6% behave differently from ground truth (Wang et al., ICSE 2026).

**Implementation.** For any rewrite/port, require a golden-output harness against
the old implementation, plus metamorphic relations where no reference exists
(Chen et al., ACM CSUR 2018). This is the single highest-value test type for
agent-authored PRs, because it is the oracle the agent cannot see.

**Tools.** Golden/snapshot testing, `hypothesis`/`proptest`/`fast-check`,
property-based differential harnesses.

### 11. Clean-room install and smoke test

**Enforces.** That the declared dependency set actually produces a working
program.

**Evidence.** Our measurement: `modmento` declares `requests` nowhere (caught by
`deptry`), and its pinned `boto3==1.18.11` fails to import on Python 3.12 while
`pyproject.toml` claims `>=3.11`. CI is green because it pins 3.11 and installs
a dev requirements file. 78% of npm versions are non-reproducible (Goswami et
al., ICSME 2020).

**Implementation.** A job that creates a fresh environment, installs *only*
declared runtime dependencies, and runs a smoke test — on the oldest and newest
supported interpreter.

**Tools.** `deptry`, `pip-audit`, lockfile verification, containerized smoke
tests.

---

## Layer 2 — Security

### 12. SAST with at least two engines, severity- and reachability-aware

**Enforces.** Known vulnerability patterns.

**Evidence.** SAST has high precision and low recall (Esposito et al., EASE
2024); a single Python tool detects ≤40% of real vulnerabilities and eight tools
together reach 66.7% (Liu et al., ICSE 2026); no single tool is best across
contexts (Nunes et al., IEEE TR 2018). AI-generated code carries recurring CWE
classes: 29.5% of Python and 24.2% of JavaScript Copilot snippets (Fu et al.,
TOSEM 2025), and agent patches introduced 135 confirmed vulnerabilities versus
12 in developer patches (Sajadi et al., TOSEM 2026).

**Cannot do.** Prove absence of vulnerabilities. "Clean" means "no known
pattern".

**Implementation.** Pattern engine (Semgrep) + query engine (CodeQL); triage on
CWE severity and reachability, not on a uniform threshold; feed findings back to
the author (SAST-guided remediation fixed up to 55.5% of issues — Fu et al.).

**Tools.** Semgrep, CodeQL, Bandit, `gosec`, `clang-tidy`, `cargo-deny`.

### 13. Secret scanning with push protection and history scan

**Enforces.** No credential leakage.

**Evidence.** Thousands of new secrets leak daily across 100k+ repositories (Meli
et al., NDSS 2019). Tool precision/recall varies widely (Basak et al., ESEM 2023:
GitHub 75% precision, Gitleaks 46%P/88%R). **In agent workflows, existing
automated and human review failed to detect 81.1% of leaked credentials before
integration** (Sakib et al., arXiv:2607.12428).

**Implementation.** Platform secret scanning + push protection (our scan: 3 of 9
repos have push protection off, 2 have scanning off) + a repo-level scanner with
history scanning, tuned for the repo's file types.

### 14. Dependency declaration and vulnerability gates

**Enforces.** That dependencies are declared, current, and free of known
vulnerabilities.

**Evidence.** 81.5% of projects keep outdated dependencies and 69% of developers
are unaware of their vulnerable ones (Kula et al., EMSE 2018) — advisory models
fail. Automated security PRs are safe (3.2% breakage) and accepted (65.4%)
(Alfadel et al., MSR 2021). The runtime/dev manifest split does **not** predict
production exposure (Latendresse et al., ASE 2022), so triage on reachability.

**Implementation.** Declaration check (`deptry`-class) as a blocking gate;
vulnerability scan with a triage policy (direct vs transitive, runtime vs dev,
reachable vs not); automated update PRs; validate SBOM completeness rather than
existence (Rabbi et al., SANER 2026).

**Tools.** `deptry`, `pip-audit`, `cargo-audit`/`cargo-deny`, `npm audit`,
`govulncheck`, `osv-scanner`, Renovate/Dependabot, Syft/Trivy.

### 15. Package-existence check (hallucination gate)

**Enforces.** That every imported/added dependency name actually exists in its
registry.

**Evidence.** 5.2% (commercial) to 21.7% (open-source) of LLM-generated code
references hallucinated packages, across 205,474 unique hallucinated names
(Spracklen et al., USENIX Security 2025). Repeated hallucinations are an attack
surface ("slopsquatting").

**Implementation.** On every PR, resolve each newly added import/requirement
against the registry; fail on unknown names; warn on names that are
typosquat-similar to a popular package (Vu et al., EuroS&PW 2020).

**Tools.** None mature — **this is the clearest build-and-publish opportunity in
the report** (see [gaps.md](gaps.md)).

### 16. Workflow and CI supply-chain security

**Enforces.** That the pipeline itself is not an attack path.

**Evidence.** The first systematic comparison of **9 GitHub Actions security
scanners** (Fares, Gamage & Baudry, arXiv:2601.14455), against a classification
of 10 common weaknesses on 2,722 curated workflows, found that scanners
"implement fundamentally different analysis strategies, leading to **major gaps
regarding the nature and the number of reported security weaknesses**." Our own
scan agrees: `actionlint` found **0** issues across nine repos while `zizmor`
found 96. Different scopes, not different quality.

**Tools.** `zizmor`, `actionlint`, OpenSSF Scorecard, StepSecurity.

### 17. Installer and artifact integrity rules

**Enforces.** That downloaded artifacts are verified before execution.

**Evidence.** Our measurement: `tldr/scripts/install.sh` downloads and installs a
binary with **no** checksum verification, and the same class of defect was found
independently in `torrent-fish#8`. Non-reproducibility is common (Goswami et al.).

**Implementation.** A rule that any script downloading an executable artifact
must verify a checksum or signature; release workflows must publish and consume
`SHA256SUMS`; prerelease tags must not move `:latest` (a live bug in `tldr`).

**Tools.** Pattern rule (Semgrep/custom); release-policy check is custom (gap).

---

## Layer 3 — Structure and maintainability

### 18. Complexity and size ratchet — advisory, not a defect gate

**Enforces.** That no single function becomes unreviewable, and that structure
does not silently degrade.

**Evidence — and this is mostly a null result.** McCabe's 1976 paper makes no
defect-prediction claim. Shepperd (1988) found cyclomatic complexity "is no more
than a proxy for, and in many cases is outperformed by, lines of code". Fenton &
Neil (1999) found size/complexity defect models have "serious theoretical and
practical problems". Sjøberg et al. (TSE 2013) found **none** of 12 code smells
predicted maintenance effort after adjusting for file size and change count —
size and change count "explained almost all of the modeled variation". Olbrich et
al. (ICSM 2010) found God/Brain classes had *fewer* defects once size was
normalized. Cognitive complexity correlates with comprehension time but shows
"mixed results" for correctness (Muñoz Barón et al., ESEM 2020). The one
positive signal is Chidamber–Kemerer OO metrics (coupling/cohesion), which
Basili, Briand & Melo (TSE 1996) found better predictors than traditional code
metrics.

**Implementation.** A **ratchet**, not a threshold: a PR may not introduce a new
function above a hard ceiling (e.g. CCN 30) and may not worsen an existing
violation; warn at a soft threshold (e.g. CCN 15–20); require a written
justification to exceed. Be explicit in the docs that this is a readability and
reviewability proxy — and, empirically, a size ceiling — not a defect predictor.

**Tools.** `lizard` (multi-language), `radon`/`xenon` (Python),
`clippy::cognitive_complexity` (nursery), ESLint `complexity`, `gocyclo` via
golangci-lint. **No mature complexity tool for Shell.**

### 19. Duplication: gate inconsistency and AI redundancy, not clone count

**Enforces.** That a fix lands once, and that copy-paste drift is caught.

**Evidence — again mostly null for the obvious version.** Rahman, Bird & Devanbu
(EMSE 2012): "the great majority of bugs are not significantly associated with
clones"; clones may be *less* defect-prone. Kim et al. (FSE 2005): many clones
are short-lived and "refactoring may not always improve software with respect to
clones". What *is* supported: **inconsistent changes to clones are frequent and
induce faults** (Juergens et al., ICSE 2009), and **LLM agents disregard code
reuse, producing more redundancy than humans, while reviewers remain neutral or
positive** (Huang et al., arXiv:2601.21276) — "surface-level plausibility of AI
code masks redundancy, leading to the silent accumulation of technical debt."

**Implementation.** Three separate checks:
1. **Inconsistent clone edit** — when a PR modifies one member of a known clone
   group and not the others, require a justification. This is the
   fault-inducing pattern.
2. **AI-redundancy check** — flag new code that duplicates an existing helper in
   the same module; this is the risk human review demonstrably misses.
3. **Fleet-level clone report** — cross-repo clones that should become a shared
   component. Our measurement: 129 clones / 1,575 duplicated lines (3.22%)
   across nine repos, including a 36-line `release.yml` clone between
   `tor-uptime-monitor` and `torrent-fish` — and the same defect (missing
   checksum verification) was then found independently in two copies of a shared
   installer.

**Do not** block on clone *count*. Exclude generated data (our largest clones
were benchmark JSON).

**Tools.** `jscpd`, PMD CPD, `dupl`; inconsistent-edit and fleet mode are custom
(gaps).

### 20. Dead code and unused dependencies

**Enforces.** That the repository does not accumulate unreachable code or
dependencies that widen the attack surface.

**Evidence.** Latendresse et al. (ASE 2022): 59% of runtime dependencies are not
used in production. Unused-dependency removal is a measurable supply-chain
reduction.

**Tools.** `vulture`, `ts-prune`, `cargo-udeps`, `depcheck`, `ruff` F401.

### 21. Comment and documentation drift

**Enforces.** That prose matches code.

**Evidence.** 12% of the review findings in our dataset were documentation drift
("comment contradicts code", "README claim does not hold"). Research exists —
inconsistent changes are ~1.5× more likely to be bug-introducing
(arXiv:2409.10781); just-in-time comment/code inconsistency detection
(arXiv:2010.01625); DocChecker (arXiv:2306.06347); CCISolver + CCIBench
(arXiv:2506.20558, which found existing datasets substantially mislabeled); and
reviewers do raise documentation comments at scale (arXiv:2204.00107: 65K of
700K review comments).

**Tools.** **None mature.** This is a gap and a publishable direction (see
[gaps.md](gaps.md)).

---

## Layer 4 — Claims

### 22. Claim tests: documented invariants must be executable

**Enforces.** That safety and correctness claims in documentation are true.

**Evidence.** Our measurement: `tldr` documents a dead-man's switch that "covers
every failure mode", and the implementation cannot fire on the documented failure
mode — flagged CRITICAL at review, merged anyway, still true a month later.

**Implementation.** Any documented invariant ("X always holds", "covers failure
mode Y") must have a test that fails when the invariant is broken. A linter can
flag *unbacked claims* in docs (imperative promises about behaviour) and require
a linked test.

**Tools.** Custom (gap) — but a small, high-value tool: a claim extractor plus a
test-link requirement.

### 23. Benchmark and measurement claims must match the data

**Enforces.** That performance claims are supported by the artefacts they cite.

**Evidence.** The reviewing agent flagged exactly this class in `super-soaker#1`
("the archived runs look like three back-to-back reps from one boot, not three
reboots"). Claim-vs-data checks are mechanical when the artefacts are structured.

**Implementation.** For repos with benchmark result files, a check that
documented labels/counts match the referenced files.

---

## Layer 5 — Process and alignment

### 24. PR size budget

**Enforces.** Reviewable change units.

**Evidence — and a correction to the usual rationale.** PR size and composition
**do not** relate to time-to-merge across 845,316 PRs (Kudrjavets et al., MSR
2022). But the *proportion of useful review comments falls as the number of files
in a change rises* (Bosu et al., MSR 2015), larger changes and force-pushes
correlate with lower merge likelihood for agent PRs (Nachuma et al.,
arXiv:2602.19441), and our own data shows finding density collapsing on large
diffs (0.5/kLOC on an 8,094-line rewrite vs 26/kLOC on a 537-line PR).

**Implementation.** Soft warn above ~400 changed lines; require an explicit
override label above ~1,000; block force-pushes on agent PRs.

### 25. PR description contract

**Enforces.** That intent is stated before review.

**Evidence.** Our data: one +2,445-line PR merged with an empty description.
Reviewers need a claim to check the diff against; agent PRs merge on *reviewer
engagement* (Nachuma et al.), which requires a legible intent.

**Implementation.** Require: what changed and why; how it was verified; what was
explicitly *not* done; which gates were skipped and why. Machine-checkable as a
template.

### 26. Decision records and reversal detection

**Enforces.** That architectural changes record their reasoning, and that
reversals are recognized as reversals.

**Evidence.** Our data: a queue was added and removed in 45 minutes across two
PRs touching the same four files, with no record of why. Reversal detection is
mechanically computable from git history.

**Implementation.** Require an ADR for changes to dependencies, storage,
auth, or deployment topology; flag PRs that delete code a merged PR added within
the last N days and require the new PR to reference the earlier one.

**Tools.** ADR templates; reversal detection is custom (gap).

### 27. Named review checks instead of generic review

**Enforces.** That review looks for specific, high-yield defect classes.

**Evidence.** Coding agents detect only 42–51% of privacy defects under a
generic review prompt, rising to 88–91% when explicitly asked to check privacy
(PrivacyPR, arXiv:2611.18293). Review prompts that name the check are a
first-class control; "review this" is not.

**Implementation.** A fixed list of named checks (e.g. "does this change weaken
a test?", "does this installer verify what it downloads?", "does any documented
invariant still hold?") run as separate, individually-dispositioned passes.

### 28. Finding disposition requirement

**Enforces.** Closure of the review loop.

**Evidence.** Our data: 104 findings, **14% with a recorded disposition**; 47%
were still applicable at merge; two CRITICALs remain open a month later. Review
findings that are neither fixed nor rejected are silently dropped.

**Implementation.** A required check that every blocking-severity review finding
has an explicit disposition (fixed / rejected-with-reason / deferred-with-issue)
before merge. This is the mechanism that converts advisory review into a gate.

### 29. Cross-repository finding index

**Enforces.** That the fleet learns once.

**Evidence.** Our data: the identical CI bug (colon in artifact filename) was
found and fixed independently in two repos on the same day; the identical
missing-checksum defect was found independently in two more.

**Implementation.** A shared, searchable record of findings keyed by symptom,
plus shared reusable workflows so a fix lands once.

---

## Layer 6 — Velocity (keeping the gates fast enough to matter)

### 30. Two-tier checks

**Enforces.** That blocking checks finish in minutes.

**Evidence.** Regression test selection is well-studied (Yoo & Harman, STVR
2012); aggressive minimization can severely compromise fault detection
(Rothermel et al., STVR 2002); class-level static selection is comparable to
dynamic approaches but occasionally unsafe, and method-level selection performs
poorly (Legunsen et al., FSE 2016); ML-based predictive selection halved
Facebook's testing cost while still reporting >95% of individual failures and
>99.9% of faulty changes (Machalica et al., ICSE-SEIP 2019).

**Implementation.** Tier 1 (blocking, <5 min): build, type check, lint, fast
tests, dependency declaration, workflow security, secret scan, PR contract.
Tier 2 (blocking but async, or merge-queue): full suite, mutation on diff,
differential tests. Tier 3 (nightly): fuzzing, repeated-run flake detection,
full SAST, cross-repo duplication.

### 31. Merge queue with required checks

**Enforces.** That "green" means green against the actual merge result, not a
stale base.

**Evidence.** Our data: several repos allow auto-merge with no required checks;
a merge script that records failed checks as passing was observed in the wild
(Manji).

---

## What the evidence says *not* to enforce

| Technique | Why not |
|---|---|
| **Coverage threshold as a quality target** | Coverage has low-to-moderate correlation with effectiveness controlling for suite size (Inozemtseva & Holmes, ICSE 2014) and insignificant correlation with post-release defects (Kochhar et al., IEEE TR 2017). Use a floor on *new* code only. |
| **TDD / test-first mandate** | Meta-analysis: small quality effect, negligible productivity effect (Rafique & Mišić, TSE 2013); replication found no significant difference (Fucci et al., ESEM 2013). |
| **Raw mutation-score threshold** | Correlations with real fault detection are weak when controlling for suite size (Papadakis et al., ICSE 2018). Use as ranking/guidance. |
| **The full test-smell catalogue** | Detectors misclassify >70% on generated tests (Panichella et al., ICSME 2020); some smells are harmless (Bai et al., VL/HCC 2022). |
| **"Small PRs merge faster"** | Not supported at 845k-PR scale (Kudrjavets et al., MSR 2022). Keep size limits for review quality, not speed. |
| **Checklists as an efficiency lever** | Checklists help beginners *conduct* review, with no efficiency gain (Rong et al., CSEET 2012). Use them as scaffolding. |
| **Model reviewing its own or a sibling model's code** | Self-preference bias correlates with self-recognition (Panickssery et al., 2024); sycophancy is consistent across assistants (Sharma et al., 2023); model-coupled self-gating enters a rubber-stamp regime (Song et al., 2026). |
| **LLM-as-judge as the sole gate** | Position, verbosity and self-enhancement biases (Zheng et al., NeurIPS 2023); spontaneous reward hacking in iterative self-refinement (Pan et al., 2024). |
| **Aggressive test-suite minimization** | Can severely compromise fault detection (Rothermel et al., STVR 2002). |
| **Rerun-only flake detection as a gate** | Catches only 40% of developer-repaired flakes (Parry et al., AST 2022). |
| **Relying on review as the security net for agent PRs** | 81.1% of leaked credentials went undetected pre-integration (Sakib et al., 2026); 27% of gated merges rested on agent-submitted approvals (Manji, 2026). |
| **Blocking on code-smell counts** | After adjusting for file size and change count, none of 12 smells predicted maintenance effort, and size + change count explained almost all variance (Sjøberg et al., TSE 2013); God/Brain classes had *fewer* defects once size was normalized (Olbrich et al., ICSM 2010). |
| **"Refactor until the smell gate passes"** | 95.1% of 2,635 refactorings neither removed nor introduced smells (Cedrim et al., SBES 2016). |
| **Blocking on clone count** | Most bugs are not associated with clones and clones may be *less* defect-prone (Rahman et al., EMSE 2012); many clones are short-lived (Kim et al., FSE 2005). Target inconsistent edits instead (Juergens et al., ICSE 2009). |
| **Complexity as a defect predictor** | CC is "no more than a proxy for, and in many cases is outperformed by, lines of code" (Shepperd, 1988); size/complexity defect models have "serious theoretical and practical problems" (Fenton & Neil, 1999). |
| **SOLID / design-principle gates** | No reliable deterministic checker exists; LLM-based detection degrades sharply with complexity (Pehlivan et al., ASE 2025). |
| **Capping or removing logging** | Files with logging have *higher* post-release defect density, but "removing logs is not the answer" (Shang et al., EMSE 2015). Logging density is a risk indicator. |
| **Blanket coding-standard enforcement** | "Little empirical evidence" that rules prevent faults; some rules can *increase* faults (Boogerd & Moonen, ICSM 2008). Enforce formatters and a small set of rules with known defect classes. |
| **Naming lint as a quality gate** | Abbreviations often perform as well as full words (Lawrie et al., ICPC 2006); naming flaws correlate with static-analysis findings, not confirmed defects (Butler et al., WCRE 2009). |
