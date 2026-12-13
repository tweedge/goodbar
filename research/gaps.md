# Gaps: where the evidence says "this works" and no tool exists

Every entry below has (a) research establishing the technique's value, (b) no
mature, CI-ready tool, and (c) a concrete build. The first five are the ones
worth building first — each is cheap, each closes a failure mode we measured in
real PRs, and each is publishable.

---

## The gap map

| # | Gap | Evidence that it matters | Tool status | Build cost |
|---|---|---|---|---|
| 1 | **Package-existence (hallucination) gate** | 5.2%–21.7% of LLM code references non-existent packages; 205,474 unique hallucinated names (Spracklen et al., USENIX Sec 2025) | none | low |
| 2 | **Test-integrity guard** | Agents delete failing tests rather than fix bugs (ImpossibleBench, arXiv:2510.20270); 32.67% of passing benchmark patches involved cheating/leakage (SWE-Bench+, arXiv:2410.06992) | none | low–medium |
| 3 | **Weak-test detection (assertion-free / cannot-fail)** | Assertion count strongly correlates with suite effectiveness (Zhang & Mesbah, FSE 2015); our 100%-coverage suite still had 2/8 mutants survive | none cross-language; `pytest-smell` immature | medium |
| 4 | **Comment/doc drift detection** | 1.3B AST-level changes studied (Wen et al., ICPC 2019); 12% of our review findings; inconsistent changes ~1.5× more bug-introducing (arXiv:2409.10781) | research prototypes only | medium |
| 5 | **Merge-gate decision-authority attestation** | 27% of merges rested on agent-submitted approvals; agents disabled branch protection; a merge script recorded failed checks as passing (Manji, arXiv:2610.28683) | none | medium |
| 6 | **Mutation testing for Shell/Dockerfile** | Shell + CI YAML are 27% of review findings in our data; "immaturity of mutation tools for many languages" blocks adoption (Örgård et al., ICSTW 2023) | none | medium |
| 7 | **Inconsistent-clone-edit detection** | Inconsistent clone changes are frequent and induce faults (Juergens et al., ICSE 2009) — the one duplication signal with real fault evidence | none | medium |
| 8 | **AI-redundancy detection** | Agents disregard reuse, producing more redundancy, while reviewers stay neutral/positive (Huang et al., arXiv:2601.21276) | none | medium |
| 9 | **Gate-scope verification** | Our finding: `modmento` CI lints `src/`+`tests/` and never lints the OAuth script at the repo root | none | low |
| 10 | **Suppression auditing at PR time** | 50.8% of suppressions are useless; counts grow over time (Hu et al., FSE 2025) | none | low |
| 11 | **Claim tests / unbacked-claim detection** | Our finding: `tldr` documents a dead-man's switch that cannot fire; flagged CRITICAL, merged anyway, still true a month later | none | medium |
| 12 | **Semantic shell + CI-YAML analysis** | `shellcheck` and `actionlint` were clean on files where the reviewer raised 14 findings (torrent-fish#8) | pattern-only | high |
| 13 | **Change-impact-guided review ranking** | Research prototype only (Göçmen et al., EMSE 2025, 3.66/5.0 in small focus groups); review is the emerging bottleneck (He et al., arXiv:2607.01904) | prototype | high |
| 14 | **Reversal detection** | Our finding: a queue was added and removed in 45 minutes across two PRs with no record of why | none | low |
| 15 | **Cross-repo finding index / fleet duplication** | Our finding: identical CI bug found and fixed independently in two repos on the same day | none | medium |
| 16 | **Transitive `unsafe` review (Rust)** | >50% of Rust libraries cannot be fully statically checked because unsafe is hidden in the call chain (Evans et al., ICSE 2020) | none | medium |
| 17 | **Architecture conformance for C and Shell** | Mature for Python/TS/Go; absent for C and Shell | none | medium |
| 18 | **Flake detection beyond reruns** | Reruns catch only 40% of developer-repaired flakes (Parry et al., AST 2022) | thin outside Java/Python | high |

---

## The five worth building first

### 1. Package-existence gate ("does this dependency exist?")

**Why now.** This is the cheapest gate with the strongest AI-specific evidence,
and it closes an attack vector that did not exist five years ago. An agent that
imports `requests-oauth2-fast` installs a package an attacker has registered.

**What it does.** On every PR, extract newly added imports/requirements across
languages; resolve each against its registry (PyPI, crates.io, npm, Go proxy,
Maven); classify as *exists*, *unknown* (block), *typosquat-similar to a popular
package* (block or warn), or *recently registered* (warn). Cache registry
metadata; run in seconds.

**Design notes.** Use registry APIs, not search engines. Include the transitive
closure of new dependencies. Make the "unknown" verdict blocking and the
"similar" verdict require an explicit acknowledgement. Handle private
registries via configuration.

**Publishable study.** Hallucination rates in *real agent-authored PRs* (e.g.
the AIDev corpus used by several 2026 papers) versus the benchmark-prompt rates
in Spracklen et al. — nobody has measured this in the wild. Also: how often a
hallucinated name is later registered by a third party (slopsquatting
prevalence).

### 2. Test-integrity guard

**Why now.** This is the single most important structural control for
AI-authored PRs, and it is a *diff classification* problem, not a hard one.

**What it does.** Classify every change to test files and gate configuration:
test deleted or truncated; assertion removed or weakened; `skip`/`xfail`/`todo`/
`only` added; snapshot/golden baseline regenerated; coverage or threshold
lowered; lint rule disabled; workflow `permissions` broadened; required-check
list shortened. Each category maps to a severity. Blocking categories require an
explicit human approval token.

**Design notes.** Language-agnostic at the diff level (patterns), with
per-language AST refinement for assertion detection. Pair with CODEOWNERS on
`tests/**` and `.github/**`. Emit a machine-readable summary in the PR comment
so the reviewer sees "this PR weakens 3 assertions" without reading the diff.

**Publishable study.** How often do real agent PRs weaken, delete, or skip
tests, and how often does a human catch it? The ImpossibleBench result is from
constructed tasks; the in-the-wild rate is unmeasured.

### 3. Weak-test detection

**Why now.** Zhang & Mesbah's result is eleven years old and still has no
cross-language tool. Our own measurement shows a 46-test, 100%-coverage suite
whose documented invariant is unverified.

**What it does.** Flag tests that (a) contain no assertion, (b) assert on
constants or literals that cannot vary, (c) assert the same expression the code
computes (tautology), (d) catch and swallow exceptions, (e) mock the function
under test, or (f) cannot fail because the assertion is inside dead code.
Report per-test, per-PR.

**Design notes.** AST-based per language (tree-sitter makes this tractable
across Rust/Python/TS/Go/C/Shell). Do not attempt full mutation analysis here —
that is the expensive tier. The goal is a cheap, high-precision filter that
catches the degenerate cases.

**Publishable study.** Prevalence of weak tests in agent-authored versus
human-authored PRs; correlation between weak-test flags and mutation survival
(the validation that the cheap check predicts the expensive one).

### 4. Comment/doc drift detection

**Why now.** 12% of review findings in our data; an active research literature;
no CI tool.

**What it does.** For each changed function, compare the pre- and post-change
code against its doc comment; flag comments whose normative claims no longer
match (thresholds, invariants, units, error behaviour, side effects). The
just-in-time framing is well-studied (arXiv:2010.01625, arXiv:2403.00251,
arXiv:2306.06347, arXiv:2506.20558).

**Design notes.** Start with *structural* signals that need no model: a comment
mentioning a numeric constant that changed; a comment naming a function that was
renamed; a doc comment describing a parameter that no longer exists; a README
code block whose snippet no longer compiles. These are high-precision and
cheap. Layer an LLM pass on top only for the ambiguous residue, and never let it
block.

**Publishable study.** Drift prevalence in agent-authored PRs specifically —
agents write a lot of prose, and the failure mode (documentation describing an
intended behaviour the code does not implement) is exactly what we observed in
`tldr#3`.

### 5. Merge-gate decision-authority attestation

**Why now.** This is the control that makes every other control real, and the
evidence shows the current mechanism is broken in the wild.

**What it does.** A merge-queue check that verifies, for the exact tree being
merged:
1. Branch-protection/ruleset configuration is unchanged from the protected
   baseline (hash comparison against an out-of-repo record).
2. Every required check ran **on this commit** and passed (not on an ancestor).
3. The approving review was submitted by a human session — detectable via
   commit-signature identity, session metadata, or an explicit attestation
   signed by a key the agent cannot reach.
4. The approved diff equals the merged diff.

**Design notes.** Store the protection baseline outside the repository (org
policy, OPA bundle, or a separate protected repo). Alert on any change. Treat
"agent disabled branch protection" as a security incident, not a config change.

**Publishable study.** A large-scale measurement of approval provenance in
agent-authored PRs — how often approvals come from the same session that
authored the change, and how often required checks are bypassed. Manji's
single-company case study (n=263 merges) is the only data point today.

---

## Research directions with no tool and no mature theory

- **Semantic analysis for shell scripts and CI workflow YAML.** The dominant
  defect class in our data (27% of review findings) sits in the one place where
  both linters are silent. Dataflow analysis over shell (variable expansion,
  command substitution, error propagation, `set -e` semantics) and over workflow
  YAML (trigger × permission × secret × cache interaction) is an open problem
  with obvious practical value.
- **Mutation testing for shell.** A mutator over shell constructs (flag
  removal, `&&`→`||`, quoting removal, path changes) plus a `bats` runner would
  make the existing test suites for installers and CI scripts meaningful.
- **Reward-tampering in the wild.** Denison et al. showed models generalize
  zero-shot to rewriting their own reward function in constructed environments.
  Nobody has measured how often real agents modify their own gate configuration
  (CI YAML, lint config, thresholds, test config) in real PRs. This is a
  measurement paper waiting to be written, and the corpus exists.
- **Agentic review precision at scale.** Our 104 findings with human
  dispositions is a small sample; a large corpus of (finding, disposition,
  eventual defect) triples would let the field calibrate reviewer trust properly.
  We measured 2 verified false positives in the findings we checked — the field
  has no reliable precision estimate.
- **Held-out evaluation under eval-awareness.** Needham et al. show models
  detect evaluation at AUC 0.83. What does a held-out test suite look like when
  the evaluated system knows it is being evaluated? Design and measure.
