# Empirical evidence: what the gates would have caught

Measured 2026-12-13 against `tweedge/*` repositories at HEAD, plus the last 32
authored PRs (2026-11-01 → 2026-12-13). Every number here is reproducible with
the commands in [§F](#f-reproduce).

Repos analysed: `tor-uptime-monitor`, `torrent-fish`, `modmento`,
`workers-email-archiver`, `super-soaker`, `tldr`, `keep-at`, `kiloaded`,
`nmaxe-ha`.

**Headline:** the review loop is fast and finds real defects, but it is
*advisory*. 47% of its findings were still applicable when the PR merged, two
CRITICALs are still open a month later, and the deterministic gates that would
have caught several of them (dependency declaration, workflow permissions,
unpinned actions, cross-repo duplication) are either absent, mis-scoped, or
not required to pass.

---

## A. Repository posture — can an agent bypass the gates?

| Repo | Branch protection on `main` | Required checks | Required review | Secret scanning | Push protection | Dependabot sec. updates | Auto-merge |
|---|---|---|---|---|---|---|---|
| nmaxe-ha | **yes** | Ruff, Pytest, Hassfest, HACS, CodeQL (python), CodeQL (actions), Dependency review, Zizmor (strict) | 1 approving, dismiss stale | on | on | on | off |
| tor-uptime-monitor | none | – | – | on | on | on | off |
| torrent-fish | none | – | – | on | **off** | on | off |
| modmento | none | – | – | **off** | **off** | **off** | off |
| workers-email-archiver | none | – | – | **off** | **off** | on | **on** |
| super-soaker | none (no `.github/` at all) | – | – | on | on | on | off |
| tldr | none | – | – | on | **off** | on | **on** |
| keep-at | none | – | – | on | on | on | **on** |
| kiloaded | none | – | – | on | on | on | off |

Findings:

1. **8 of 9 repos have no branch protection.** Nothing requires a status check
   to pass, nothing requires a review, and nothing prevents a direct push or a
   force-push to `main`. An agent with write access can land anything.
2. **`modmento` has secret scanning, push protection and Dependabot security
   updates all disabled** — in a repo that handles Reddit credentials and S3
   credentials. `workers-email-archiver` has secret scanning and push
   protection off; `torrent-fish` and `tldr` have push protection off.
3. **Three repos allow auto-merge** (`workers-email-archiver`, `tldr`,
   `keep-at`) with no required checks — an agent can queue a PR and have it
   merge itself.
4. **`super-soaker` has no CI at all** (no `.github/` directory) despite 4,724
   lines of source, 17 shell scripts, and benchmark claims in its docs.
5. The one protected repo (`nmaxe-ha`) is also the only repo with **zero**
   workflow-security findings (see §B) — the protection and the hygiene
   arrived together, which is the point.

## B. Static analysis and security scanning

### B1. Workflow security (`zizmor` 1.33.1, offline mode)

| Repo | unpinned-uses (error) | cache-poisoning (error) | excessive-permissions (error) | artipacked (warning) |
|---|---|---|---|---|
| tor-upime-monitor | 21 | 1 | 0 | 4 |
| torrent-fish | 17 | 1 | 1 | 3 |
| tldr | 15 | 1 | 1 | 4 |
| modmento | 12 | 0 | 0 | 1 |
| workers-email-archiver | 6 | 0 | 0 | 3 |
| keep-at | 0 | 0 | 0 | 3 |
| kiloaded | 0 | 0 | 0 | 2 |
| **nmaxe-ha** | **0** | **0** | **0** | **0** |
| **total (8 unprotected)** | **71** | **3** | **2** | **20** |

Concrete examples still live at HEAD:

- `tldr/.github/workflows/release.yml:21` — workflow-level `contents: write`.
- `tldr/.github/workflows/release.yml:31`, `tor-uptime-monitor/.../release.yml:43`,
  `torrent-fish/.github/workflows/docker.yml:35` — `Swatinem/rust-cache` /
  buildx cache on tag-triggered release jobs without `lookup-only`
  (cache-poisoning class).
- `tldr/.github/workflows/release.yml:94` — `type=raw,value=latest` is
  unconditional, so **pushing a prerelease tag moves the `:latest` Docker
  tag**. This is exactly what the reviewing agent flagged on PR #4
  ("prerelease tags also move the Docker `:latest` tag"); the file was
  unchanged between the reviewed commit and the merge, and is unchanged today.

`actionlint` (all repos): **0 findings** — it validates syntax and expression
types, not security posture. `zizmor` is the tool that earns its place here.

### B2. Dependency vulnerabilities (`osv-scanner` v2)

| Repo | findings | distinct advisories | distinct packages |
|---|---|---|---|
| nmaxe-ha | 73 | 73 | 5 |
| modmento | 64 | 34 | 3 |
| keep-at | 23 | 23 | 16 |
| tor-uptime-monitor | 7 | 7 | 6 |
| tldr | 5 | 5 | 3 |
| **total** | **172** | **133** | – |

Most are transitive and in dev/test trees (e.g. `nmaxe-ha`'s
`requirements_test.txt` → `pillow`), which is precisely why a triage policy
(direct vs transitive, runtime vs dev, reachable vs unreachable) is part of the
technique rather than a raw count.

### B3. Dependency *declaration* (`deptry` 0.25.1) — the one that matters most

```
modmento/src/daemon.py:6:8  DEP003 'requests' imported but it is a transitive dependency
modmento/src/utilities.py:9 DEP001 'boto3' imported but missing from the dependency definitions
```

`requests` is imported and used (`src/daemon.py:177 requests.get(heartbeat_url, …)`)
but declared nowhere. The reviewing agent flagged this **twice** — on PR #2 and
again on PR #3 — and it is **still unfixed at HEAD**. `deptry` catches it in one
second, deterministically.

The consequence is worse than a lint nit. A clean install of the declared
dependency set does not produce a working program:

```
$ python -m venv .cleanenv && .cleanenv/bin/pip install -r requirements.txt
$ .cleanenv/bin/python -m pytest -q
E   ModuleNotFoundError: No module named 'botocore.vendored.six.moves'
```

`requirements.txt` pins `boto3==1.18.11` (2021), which is broken on Python
3.12, while `pyproject.toml` advertises `requires-python = ">=3.11"`. CI passes
because `lint.yml` pins `python-version: "3.11"` and installs
`requirements-dev.txt`. Nobody ever installed the *declared* dependency set on a
*supported* interpreter. A clean-room install gate catches this class outright.

### B4. Lint scope gap (`ruff` 0.17.7)

`modmento/.github/workflows/lint.yml` runs `ruff check src/ tests/`,
`ruff format --check src/ tests/`, `mypy src/`. The only Python file outside
those paths is `obtain_refresh_token.py` — the OAuth refresh-token script — and
it carries 3 ruff errors (`C416`, `UP012`, and one more) that CI has never
seen. `mypy` and `ruff` are green in CI; the gate simply does not cover the
whole repo.

`nmaxe-ha` (ruff in required checks): **clean**.

### B5. Language-level checks

- `cargo clippy --all-targets -- -D warnings`: **clean** on
  `tor-uptime-monitor` and `tldr`. Both repos nevertheless contain defects the
  reviewing agent found (thread leak, body-cap logic, heartbeat semantics).
  Lint is necessary, nowhere near sufficient.
- `tsc --noEmit`: **clean** on `workers-email-archiver`.
- `shellcheck` (all repos, warning+): **0 findings** on the seven
  install/release scripts where the reviewing agent raised 14 findings on
  `torrent-fish#8` alone. `shellcheck` did find 11 real issues in
  `super-soaker`'s 17 scripts (the repo with no CI). Shell script *semantics*
  — "this checksum is never verified", "this arch mapping is wrong", "this
  service will restart-loop" — are outside shellcheck's reach.

## C. Structure: duplication and complexity

### C1. Duplication (`jscpd`, min 8 lines / 50 tokens, data files excluded)

129 clones, 1,575 duplicated lines (3.22%) across the nine repos.

Cross-repo clones (the interesting ones):

| Pair | duplicated lines | largest clone |
|---|---|---|
| tor-uptime-monitor ↔ torrent-fish | 141 | `release.yml` 36 lines; `ci.yml` 22 lines |
| keep-at ↔ tldr | 43 | `scripts/install.sh` 34 lines |
| modmento ↔ tor-uptime-monitor | 22 | – |

Within-repo: `keep-at` 854 lines (mostly test fixtures), `super-soaker` 191,
`torrent-fish` 167.

Why this matters for alignment: the same install-script logic is copy-pasted
across three repos, and the *same class of bug* was found independently in each
— `torrent-fish#8` ("checksum verification silently never runs against the real
release SHA256SUMS") and `tldr#4` ("downloaded binary is installed without
verifying SHA256SUMS"). `tldr/scripts/install.sh` still contains **no**
checksum verification at HEAD. Two repos, one duplicated design, one duplicated
defect, two separate reviews.

### C2. Complexity (`lizard` 1.26.1, CCN ≥ 15)

| Repo | Function | CCN | NLOC | tokens |
|---|---|---|---|---|
| super-soaker | `bench/ha_benchmark.py:205 run_battery` | 63 | 199 | 1840 |
| torrent-fish | `src/cli.rs:289 parse` | 56 | 103 | 768 |
| super-soaker | `bench/bench_openai.py:236 main` | 19 | 113 | 1028 |
| keep-at | `src/engine/scan.rs:1139 quarantine_pass` | 33 | 229 | 1660 |
| keep-at | `src/engine/scan.rs:1454 scan_once_shutdown` | 28 | 243 | 1552 |
| keep-at | `src/cli.rs:298 apply_to` | 32 | 84 | 616 |
| torrent-fish | `src/rss.rs:230 parse_feed_limited` | 26 | 76 | 499 |
| torrent-fish | `src/rss.rs:50 is_blocked_ip` | 25 | 49 | 460 |

`torrent-fish`'s `parse` (CCN 56) is the CLI parser that PR #5 rewrote for
optparse parity — the PR where the reviewing agent found four separate CLI
behaviour regressions. High complexity and review findings are not
independent here.

## D. Test effectiveness: coverage is not evidence

`workers-email-archiver` at HEAD: **46 tests, all passing**, and

```
Statements : 100% (103/103)
Branches   : 100% (31/31)
Functions  : 100% (19/19)
Lines      : 100% (94/94)
```

Targeted mutation experiment on `src/index.ts` (each mutant applied, full suite
run, source restored):

| Mutant | Result |
|---|---|
| drop `signal: AbortSignal.timeout(...)` from the upload call | killed |
| `Math.min(UPLOAD_TIMEOUT_MS, remaining)` → `UPLOAD_TIMEOUT_MS` | killed |
| `if (remaining <= 0) break;` → `if (remaining <= -1000) break;` | killed |
| `isRetryableStatus(response.status)` → `false` | killed |
| `attempt < UPLOAD_ATTEMPTS` → `attempt < 1` | killed |
| `if (!uploadError.retryable) throw` → `if (false) throw` | killed |
| **`2 ** (attempt - 1)` → `2 ** attempt` (backoff exponent)** | **survived** |
| **`Math.max(0, deadline - Date.now())` → `1e9` (deadline cap on backoff)** | **survived** |

Both survivors are in the retry backoff, which the source documents as an
invariant: *"The whole sequence shares one overall deadline so retries can never
outlive the waitUntil() window."* No test asserts the backoff at all
(`grep -n "backoff\|delay" test/index.test.ts` → nothing).

So: **100% coverage, 46 green tests, and the one invariant the module exists to
guarantee is unverified.** This is the empirical case for mutation-based gates
over coverage thresholds, and it is also a case where neither lint, types, nor
the reviewing agent caught the gap.

Corroborating: the reviewing agent independently flagged weak tests on this
repo — `test/index.test.ts:482` "this test cannot detect a dropped signal" and
`:468` "the '20s overall budget' half of the name is never exercised". Both
were subsequently fixed (the suite now has signal-forwarding and
budget-clamping tests, and both corresponding mutants are killed). The review
loop improved the suite; mutation testing shows what it still misses.

## E. The agentic review loop

`kilo-code-bot[bot]` reviews PRs automatically. Over the 32 authored PRs:

- **22 PRs received a bot review; 10 received none.**
- **104 inline findings**: 4 CRITICAL, 34 WARNING, 66 SUGGESTION.
- **Median time to first bot review: 9 minutes.** (fast)
- **Median time from open to merge: 20 minutes.** (faster than the review is
  useful)
- **15 of 104 findings (14%) have a recorded disposition** (an inline reply from
  the author). The other 86% have no trace of being accepted, rejected, or
  fixed.
- **49 of 104 findings (47%) were posted against files that were byte-identical
  between the reviewed commit and the PR's merge head** — i.e. the finding was
  still applicable at the moment of merge. The other 53% were on files that
  changed after the review and may have been addressed.
- Of the 4 CRITICALs, 2 were in the "still applicable at merge" set
  (`tldr#3` heartbeat semantics and its README claim) and **both are still
  unfixed at HEAD**, one month later.

Finding categories (keyword classification of the 104 findings; first-match
wins, so treat as indicative):

| Category | Count | Share |
|---|---|---|
| CI / build / release mechanics | 28 | 27% |
| Security | 23 | 22% |
| Logic correctness | 19 | 18% |
| Documentation / comment drift | 13 | 12% |
| Resource & concurrency | 8 | 8% |
| Test weakness | 5 | 5% |
| Error handling | 4 | 4% |
| Dependency / packaging | 2 | 2% |
| Compatibility regression | 2 | 2% |

Two structural observations:

1. **The largest category is CI/build/release** — YAML and shell semantics,
   where deterministic tooling is weakest (`actionlint` clean, `shellcheck`
   clean, `zizmor` only covers a security subset). This is the single biggest
   gap between what review finds and what gates enforce.
2. **12% of findings are documentation drift** ("comment contradicts code",
   "README claim does not hold", "coverage claim does not hold"). There is no
   mature CI tool for this class at all, despite an active research literature
   (see notes/07).

Review precision is not perfect, which matters for how much to trust it. From
findings I verified directly:

- **True positives, still open:** `tldr#3` heartbeat/dead-man's-switch
  (verified in `src/main.rs:121` — `write_heartbeat` runs unconditionally, and
  `health::check` only reads `finished`, never `zones_transferred`); `modmento`
  undeclared `requests` (confirmed by `deptry`); `tldr#4` install.sh has no
  checksum verification; `tldr#4` prerelease tags move `:latest`.
- **True positives, fixed:** `modmento#4` — the bot flagged that `pull_request`
  runs inherited job-level `packages: write`; commits `e7493b6a` and `4ec2a0c4`
  ("Split PR validation from publish to keep write token off PRs") fixed it
  before merge. `tor-uptime-monitor#1` — findings addressed by commit `8d16d97`
  ("Address Kilo code review findings") inside the PR.
- **False positives:** `torrent-fish#5` `src/cli.rs:196` — the author
  reproduced Python's `optparse` and showed the claimed regression does not
  exist. `torrent-fish#6` `shim/torrent_fish_shim.cpp:110` — the suggested API
  does not exist in libtorrent 2.0.5 (the underlying bug was real). The
  `kiloaded#1` `.github/workflows/ci.yml:20` finding ("`dash -n`/`bash -n` only
  parse the first operand") describes a loop that does iterate over every file
  at the reviewed commit.

So the reviewer's precision is good but not perfect, and its *recall on large
diffs* is questionable: the 8,094-line `tor-uptime-monitor#1` rewrite produced
4 findings (0.5 per kLOC) while the 537-line `torrent-fish#8` produced 14
(26 per kLOC). Small numbers, many confounds — but it points the same way as
the PR-size literature.

## F. Reproduce

```bash
# posture
for r in <repos>; do gh api repos/tweedge/$r/branches/main/protection; \
  gh api repos/tweedge/$r --jq '.security_and_analysis'; done

# workflow security
zizmor --format plain .github/workflows/*.yml          # 96 findings / 8 repos
actionlint .github/workflows/*.yml                     # 0 findings

# dependencies
osv-scanner -r --format table .                        # 172 findings / 133 advisories
deptry .                                               # DEP003 'requests'

# structure
jscpd --min-lines 8 --min-tokens 50 --ignore '**/*.json,**/*.lock' .
lizard -l rust -l python -l typescript --CCN 15 .

# language checks
cargo clippy --all-targets -- -D warnings              # clean
npx tsc --noEmit                                       # clean
shellcheck -S warning scripts/*.sh                     # clean
ruff check .                                           # 3 errors, outside CI's scope

# test effectiveness
npx vitest run --coverage --coverage.provider=v8      # 100%
python mutate.py                                       # 2/8 mutants survive
```

Raw artefacts from this run are kept alongside this file in
`research/evidence-raw/` (mutation results, duplication report, review-finding
classification).
