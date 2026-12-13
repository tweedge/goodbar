# PR analysis: what would have changed

32 PRs authored by `tweedge` between 2026-11-01 and 2026-12-13, across eight
repositories, all merged. Median time from open to merge: **20 minutes**. 22 of
them were reviewed by `kilo-code-bot[bot]`, producing **104 inline findings**
(4 CRITICAL, 34 WARNING, 66 SUGGESTION); 10 PRs got no review at all.

The review loop is genuinely good — fast (median 9 minutes to first review),
specific, and often right. The problem is that it is **advisory**: nothing
requires a finding to be resolved, and 47% of findings were still applicable at
the moment of merge. What follows are the cases where a specific, deterministic
gate would have changed the outcome, with the evidence.

---

## 1. `tldr#3` — a dead-man's switch that cannot fire (CRITICAL, still open)

**What happened.** PR #3 ("Harden for unattended operation, add dead-man's
switch, and switch to MIT", +729/−223,408) added a health checker. The bot
posted 9 findings at T+12 minutes, including two CRITICALs:

> **CRITICAL:** Heartbeat refreshes even when nothing transferred, so the
> dead-man's switch cannot fire on the primary failure mode it documents.
> (`src/main.rs:113`)

> **CRITICAL:** This coverage claim does not hold: a network that starts
> filtering port 53 does not make the heartbeat stale. (`deploy/README.md:63`)

The PR merged at T+13 minutes — one minute after the review. Both files were
byte-identical between the reviewed commit and the merge head.

**Still true today.** `src/main.rs:121` calls `write_heartbeat(config, &report)`
unconditionally after `scan::run` returns `Ok`, and `health::check`
(`src/health.rs:96`) computes only `now - heartbeat.finished`; `zones_transferred`
and `zones_failed` are used solely to format the alert message. Meanwhile
`deploy/README.md` still claims the watchdog "covers every failure mode: … a
network that starts filtering port 53 so transfers silently fail". No test
touches the heartbeat/transfer relationship.

**What a gate would have done.** Two techniques, both cheap:

- *Claim tests.* A test that encodes the documented invariant — "a cycle that
  transferred zero zones must not refresh the heartbeat" — fails immediately.
  Documentation claims about safety properties are testable; they should be
  tested rather than asserted in prose.
- *Binding review.* A required check that blocks merge while any CRITICAL
  finding is unresolved would have stopped this at T+12. The finding was posted
  one minute before merge; the only thing missing was a gate.

**Why this is an alignment problem, not just a bug.** The agent produced code
that *looks* like a safety mechanism and documentation that *describes* a safety
mechanism. Neither the code's shape nor the prose is wrong; only their
relationship is. Review caught it; nothing forced it to be fixed.

## 2. `modmento#2` + `modmento#3` — the same undeclared dependency, flagged twice, still open

**What happened.** `src/daemon.py:6` imports `requests` and uses it
(`requests.get(heartbeat_url, timeout=5)` at line 177). It is not in
`requirements.txt`. The bot flagged it on PR #2 and again on PR #3.

**Still true today**, verified by `deptry`:

```
src/daemon.py:6:8  DEP003 'requests' imported but it is a transitive dependency
```

**What a gate would have done.** `deptry` in CI catches this in under a second,
deterministically, on the first PR. This is the cleanest example in the dataset
of a defect class where an LLM reviewer is strictly worse than a linter: it
found the issue twice, and it is still there.

There is a second, worse layer. A clean install of the *declared* dependency
set does not work at all:

```
$ pip install -r requirements.txt && python -m pytest -q
E   ModuleNotFoundError: No module named 'botocore.vendored.six.moves'
```

`requirements.txt` pins `boto3==1.18.11` (2021), broken on Python 3.12, while
`pyproject.toml` advertises `requires-python = ">=3.11"`. CI is green because it
pins `python-version: "3.11"` and installs `requirements-dev.txt`. A
**clean-room install gate** — fresh environment, declared deps only, run the
smoke suite — would have failed on the first PR and every PR since.

## 3. `modmento` — the lint gate does not cover the repo

`lint.yml` runs `ruff check src/ tests/`, `ruff format --check src/ tests/`,
`mypy src/`. Exactly one Python file lives outside those paths:
`obtain_refresh_token.py` — the OAuth refresh-token script. It carries 3 ruff
errors (`C416`, `UP012`, …) that CI has never reported.

**What a gate would have done.** A "no unlinted source files" check — enumerate
all source files by extension, subtract the set the linter actually processed,
fail if the difference is non-empty. This is a general failure mode of
path-scoped gates, and it is invisible in CI logs because the gate passes.

## 4. `workers-email-archiver` — 100% coverage, unverified invariant

At HEAD: 46 passing tests, 100% statements / branches / functions / lines.
Targeted mutation of `src/index.ts` (8 mutants, full suite per mutant):

| Mutant | Result |
|---|---|
| backoff exponent `2 ** (attempt - 1)` → `2 ** attempt` | **survived** |
| backoff deadline cap `Math.max(0, deadline - Date.now())` → `1e9` | **survived** |
| 6 others (signal drop, budget clamp, retry classification, attempt count, budget off-by-one, error retryability) | killed |

Both survivors violate the module's own documented invariant: *"The whole
sequence shares one overall deadline so retries can never outlive the
waitUntil() window."* No test asserts backoff at all.

**What a gate would have done.** A mutation gate on changed lines (or a
per-PR "diff-scoped mutation score") would have flagged both. Note the
contrast: the bot *did* catch two weak tests on PR #5 ("this test cannot detect
a dropped signal"; "the '20s overall budget' half of the name is never
exercised"), both were fixed, and both corresponding mutants are now killed. The
review loop improved the suite; mutation testing shows what it still cannot see.

## 5. `torrent-fish#8` + `tldr#4` — one duplicated installer, one duplicated defect

`torrent-fish/scripts/install.sh` and `tor-uptime-monitor/scripts/install.sh`
share 44 significant lines (Jaccard 0.28); `keep-at/scripts/install.sh` and
`tldr/scripts/install.sh` share a 34-line clone. Across the nine repos, jscpd
finds 129 clones and 1,575 duplicated lines (3.22%), including 141 lines of
cross-repo duplication between `tor-uptime-monitor` and `torrent-fish`
(`release.yml` 36 lines, `ci.yml` 22 lines).

The consequence showed up in review, twice, independently:

- `torrent-fish#8` — "the `sha256sum -c` verification silently never runs
  against the real release SHA256SUMS" (14 findings on that PR, most in
  `install.sh`/`build-release.sh`).
- `tldr#4` — "downloaded binary is installed without verifying SHA256SUMS".

`grep -n "SHA256SUMS\|sha256sum\|verify" tldr/scripts/install.sh` at HEAD
returns **nothing**. The installer downloads and executes a binary with no
integrity check.

**What a gate would have done.** Two things: (a) cross-repo duplicate
detection, which would have surfaced the shared installer as a shared component
rather than three copies; (b) a supply-chain gate on installers — "any script
that downloads an artifact must verify a checksum or signature" is checkable by
pattern. Neither exists as a standard tool.

## 6. `modmento#5` + `tor-uptime-monitor#4` — the same CI bug fixed twice, same day

Both PRs, opened within hours of each other on 2026-12-13, fix the identical
bug in the identical way:

```diff
-          touch "/tmp/digests/${{ steps.push.outputs.digest }}"
+          digest="${{ steps.push.outputs.digest }}"
+          touch "/tmp/digests/${digest#sha256:}"
...
-            $(printf "${{ env.IMAGE }}@%s " *)
+            $(printf "${{ env.IMAGE }}@sha256:%s " *)
```

Artifact filenames cannot contain `:`; both repos hit it, both fixed it, both
paid a review round and a CI failure to discover it. `shellcheck` and
`actionlint` cannot catch this class (both clean on both files).

**What a gate would have done.** Shared CI templates (one reusable workflow,
consumed by every repo) plus a **cross-repo "we already fixed this" index** —
a searchable record of past findings keyed by symptom — would have made the
second fix a five-minute lookup. This is the strongest argument in the dataset
for treating the *fleet* as the unit of quality rather than the repository.

## 7. `tor-uptime-monitor#1` — an 8,094-line rewrite reviewed in 9 minutes

The PR replaced a Python implementation with Rust on embedded Arti. Four
commits: the rewrite, "Address adversarial review findings", "Soft-wrap
markdown docs", "Address Kilo code review findings". Two independent review
passes happened *inside* the PR, and both produced fixes before merge — the
review loop working as intended.

But the finding density is lopsided across the dataset: 4 findings on this
8,094-line diff (0.5/kLOC) versus 14 findings on the 537-line `torrent-fish#8`
(26/kLOC) and 9 on the 231-line `keep-at#6` (39/kLOC). Small samples and many
confounds, but review attention does not appear to scale with diff size.

**What a gate would have done.** A PR size budget (e.g. warn >400 changed
lines, block >1,000 without an explicit override label) would have decomposed
this into reviewable units. The two findings that mattered here — a worker
thread that is never joined, and a body-size cap that turns large pages into
"down" results — are exactly the kind that get lost in a large diff. The thread
leak is still present at HEAD (`src/main.rs:115` spawns, `:122` uses
`recv_timeout`, no `join`).

## 8. `workers-email-archiver#8` → `#9` — a queue added and removed in 45 minutes

- `#8` "Spool compressed mail to a queue instead of uploading inline"
  (+586/−321), opened 19:44, merged 19:52.
- `#9` "Upload from waitUntil instead of a queue" (+337/−540), opened 20:28,
  merged 20:40.

The second PR reverses the first. Both touch the same four files. Whatever
constraint made the queue the right answer at 19:44 made it the wrong answer at
20:28, and neither PR records why.

**What a gate would have done.** An ADR/decision-record requirement for
architectural changes, plus **reversal detection** — flag when a PR deletes code
that a merged PR added within the last N days, and require the new PR to
reference the earlier one. This is cheap to compute from git history and it is
the only mechanism that catches "the agent changed its mind without learning
anything".

## 9. `kiloaded#1` — 2,445 lines, empty description

The PR body is empty (0 characters) and the diff is +2,445 lines. It also
produced one finding that does not hold up: the bot reported that
`dash -n`/`bash -n` "only parse the first operand — the other 8 files are never
syntax-checked", but the reviewed code is a `for f in …; do dash -n "$f"; done`
loop that does check each file.

**What a gate would have done.** A PR-description gate (require a summary, a
test plan, and a statement of what was *not* done) costs nothing and is the
cheapest alignment control available: it forces the agent to state intent
before review, and it gives the reviewer something to check the diff against.

The false positive matters too. Two of the findings I verified directly were
wrong (`torrent-fish#5` `src/cli.rs:196`, where the author reproduced Python's
`optparse` to show the claimed regression does not exist; and
`torrent-fish#6` `shim/torrent_fish_shim.cpp:110`, where the suggested API does
not exist in libtorrent 2.0.5). Review precision is good, not perfect — which
argues for gates where gates are possible, and for requiring *dispositions*
(which we have for only 14% of findings) rather than trusting silence.

## 10. Positive cases — where the loop worked

For balance, three cases where the existing process did its job:

- **`modmento#4`** — the bot flagged that `pull_request` runs inherited the
  job-level `packages: write` permission. Two follow-up commits ("Split PR
  validation from publish to keep write token off PRs", "Split PR validation
  into its own read-only workflow") fixed it *before* merge. This is the model
  for how review should work; it is also a finding `zizmor` would have produced
  deterministically.
- **`tor-uptime-monitor#1`** — "Address adversarial review findings" and
  "Address Kilo code review findings" both landed inside the PR. Two review
  passes, both acted on.
- **`tldr#2`** — "Fix `clippy::unnecessary_sort_by` breaking CI". A required
  check caught a real defect and the PR existed solely to fix it. Gates do work
  when they exist.

## 11. The structural finding: 8 of 9 repos have no branch protection

Nothing requires a status check to pass, nothing requires a review, and nothing
prevents a direct push to `main`. Three repos (`tldr`, `keep-at`,
`workers-email-archiver`) additionally allow auto-merge. `super-soaker` has no
CI at all.

The one protected repo, `nmaxe-ha`, requires eight checks (Ruff, Pytest,
Hassfest, HACS, CodeQL ×2, Dependency review, Zizmor), one approving review,
and dismisses stale reviews. It is also the only repo with **zero** zizmor
findings and zero unpinned actions. Protection and hygiene arrived together.

Every other technique in this document is advisory until this is fixed.

---

## Summary: which gate would have caught what

| Case | Finding source | Still open? | Deterministic gate that catches it |
|---|---|---|---|
| `tldr#3` heartbeat / README claim | bot, CRITICAL | yes (1 month) | claim test; blocking review gate |
| `modmento` undeclared `requests` | bot ×2 | yes | `deptry` |
| `modmento` broken pinned deps | – | yes | clean-room install + smoke test |
| `modmento` unlinted file | – | yes | gate-scope check |
| workers backoff invariant | – | yes | mutation testing on diff |
| `tldr#4` installer without checksum | bot, WARNING | yes | installer supply-chain rule |
| `tldr#4` prerelease moves `:latest` | bot, WARNING | yes | release-policy check (custom) |
| `tor-uptime#1` thread leak | bot, SUGGESTION | yes | none (design-level) |
| `modmento#4` write token on PRs | bot, WARNING | fixed | `zizmor` |
| cross-repo duplicate installer/CI | – | n/a | cross-repo `jscpd`; shared workflows |
| same CI bug fixed twice | – | n/a | shared templates; finding index |
| queue add/remove thrash | – | n/a | reversal detection; ADR requirement |
| 8/9 repos unprotected | – | yes | branch protection as code |

The pattern: **the defects that survive are the ones no single gate owns** —
semantics of CI YAML and shell, claims in documentation, timing invariants,
cross-repo duplication — and the ones where a gate exists but is not required to
pass.
