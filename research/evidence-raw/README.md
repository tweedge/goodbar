# Raw evidence artefacts

Supporting data for [../evidence.md](../evidence.md) and
[../pr-analysis.md](../pr-analysis.md). All collected 2026-12-13.

| File | What it is |
|---|---|
| `review-findings.json` | All 104 inline findings posted by `kilo-code-bot[bot]` across the 22 reviewed PRs, with severity, a keyword-derived category, the commit that was reviewed, the PR head, and whether the commented file was byte-identical between the two (`file_unchanged_at_merge` — i.e. the finding was still applicable when the PR merged). |
| `mutation-workers-email-archiver.json` | Result of the targeted mutation experiment on `workers-email-archiver/src/index.ts`: 8 mutants, each applied, full vitest suite run, source restored. Two survived (backoff exponent, backoff deadline cap) in a suite with 100% statement/branch/function/line coverage. |
| `duplication-jscpd.json` | Full `jscpd` report across the nine repositories (min 8 lines / 50 tokens, generated data excluded): 129 clones, 1,575 duplicated lines (3.22%), including the cross-repo pairs. |

## Caveats

- `category` in `review-findings.json` is a **keyword heuristic** (first match
  wins, ordered) over the finding body. It is indicative, not a validated
  taxonomy. The two most common categories (CI/build/release and security) are
  robust to reordering; the tail categories are not.
- `file_unchanged_at_merge` is a **lower bound** on unaddressed findings: if the
  file changed after the review, the finding may or may not have been addressed.
  49 of 104 findings were on unchanged files.
- The mutation experiment used hand-written mutants targeting the documented
  invariants, not a full mutation run. A full run (e.g. Stryker) would find more
  survivors; the two found are sufficient to demonstrate the point.
- Tool versions: zizmor 1.33.1 (offline mode), actionlint (latest via `go
  install`), osv-scanner v2, deptry 0.25.1, ruff 0.17.7, jscpd (npm global),
  lizard 1.26.1, shellcheck via `shellcheck-py`, vitest 4.1.12, cargo/clippy
  from the installed toolchain.
