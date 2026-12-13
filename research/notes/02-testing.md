# Testing science: what makes tests actually good

Verified 2026-12-13. Every source below was confirmed by a successful
Crossref/OpenAlex/publisher fetch that returned the paper's title (most returned
the abstract). Findings are paraphrased from retrieved text only. Unverified
recollections are quarantined at the end.

**Bottom line for gate design:** coverage is *not* a quality target; assertion
density and mutation-based fault detection are the load-bearing signals;
"the suite passes" is not a correctness oracle (automated program repair
research measured this directly); and the tooling to enforce any of this is
missing for Shell, Dockerfile, and — for test smells and weak-test detection —
almost everything except Java.

---

## 1. Coverage is not evidence of test effectiveness

| Source | Finding |
|---|---|
| **Coverage is not strongly correlated with test suite effectiveness** — Inozemtseva & Holmes, ICSE 2014, DOI 10.1145/2568225.2568271 | 31,000 generated suites over five systems (up to 724k LOC). "Low to moderate correlation between coverage and effectiveness when the number of test cases is controlled for"; stronger criteria (MC/DC) give no more insight. Conclusion: coverage "should not be used as a quality target." |
| **Code Coverage and Postrelease Defects: A Large-Scale Study on Open Source Projects** — Kochhar et al., IEEE Trans. Reliability 2017, DOI 10.1109/tr.2017.2727062 | 100 large OSS Java projects, real post-release bug reports (not mutants): coverage has an *insignificant* correlation with post-release bugs at project level and *no* correlation at file level. |
| **The impact of fault type on the relationship between code coverage and fault detection** — Schwartz et al., AST 2016, DOI 10.1145/2896921.2896926 | Across 26 fault types, detection ranged 0%–87.5% per type; some fault classes are consistently under-detected. A single coverage number is not uniformly meaningful. |
| **Achieving software quality with testing coverage measures** — Horgan et al., IEEE Computer 1994, DOI 10.1109/2.312032 | The ATAC dataflow-coverage origin story: coverage as a *diagnostic* that reveals structure. Weak evidence; this is where "coverage = quality" came from. |

**Design consequence.** Do not gate on a coverage threshold. Use coverage as a
*floor check for untested new code* (a diff that adds executable code with zero
coverage is suspicious regardless of the absolute number) and never as a
quality claim. Our own measurement agrees: `workers-email-archiver` has 100%
coverage on all four metrics and still has an unverified invariant
(see [evidence.md](../evidence.md#d-test-effectiveness-coverage-is-not-evidence)).

## 2. What *does* predict effectiveness

| Source | Finding |
|---|---|
| **Assertions are strongly correlated with test suite effectiveness** — Zhang & Mesbah, ESEC/FSE 2015, DOI 10.1145/2786805.2786858 | 6,700 suites built from 24,000 assertions across five Java projects: "the number of assertions in a test suite strongly correlates with its effectiveness", and assertion coverage correlates too. |
| **Are mutants a valid substitute for real faults in software testing?** — Just et al., FSE 2014, DOI 10.1145/2635868.2635929 | 357 real faults in 5 OSS apps (~321k LOC): "statistically significant correlation between mutant detection and real fault detection, independently of code coverage." |

**Design consequence.** Two cheap, enforceable proxies beat coverage:
**assertion density** (a test with no assertions, or assertions that cannot
fail, is a smell with direct empirical support) and **mutation survival**.

## 3. Mutation testing — strong signal, with caveats on thresholds

| Source | Finding |
|---|---|
| **An Analysis and Survey of the Development of Mutation Testing** — Jia & Harman, IEEE TSE 2011, DOI 10.1109/tse.2010.62 | Canonical survey; concludes the field has reached "a state of maturity and applicability." |
| **Are mutation scores correlated with real fault detection? A large-scale empirical study** — Papadakis et al., ICSE 2018, DOI 10.1145/3180155.3180183 | On CoreBench + Defects4J, "all correlations between mutation scores and real fault detection are weak when controlling for test suite size", with low predictive power — but the top-ranked suites by mutation score "improve significantly the fault detection." |
| **State of mutation testing at Google** — Petrovic et al., ICSE-SEIP 2018, DOI 10.1145/3183519.3183521 | Diff-based probabilistic mutation analysis in the **mandatory code review process**; ~6,000 engineers, >13,000 code authors, ~30% of all diffs with statement coverage. |
| **Practical Mutation Testing at Scale: A View from Google** — Petrovic et al., IEEE TSE 2021, DOI 10.1109/tse.2021.3107634 | "Mutation testing is done incrementally, mutating only changed code during code review"; >24,000 developers, >1,000 projects; filters irrelevant mutants, caps mutants per line/review — "orders of magnitude fewer mutants" with better actionability. |
| **Mutation Testing in Continuous Integration: An Exploratory Industrial Case Study** — Örgård et al., ICSTW 2023, DOI 10.1109/icstw58534.2023.00063 | Zenseact (automotive, C++): Dextool/Mull usable in a GitHub Actions workflow; recommends trend visualisation and commit-level application; cites cost and "immaturity of mutation tools for many languages" as blockers. |
| **Mutation Testing in Evolving Systems: Studying the Relevance of Mutants to Code Evolution** — Ojdanic et al., ACM TOSEM 2023, DOI 10.1145/3530786 | >10M mutants, 288 commits, 68,213 CPU-days: **81% of commit-relevant mutants are located outside the changed code**; selecting commit-relevant mutants could cut mutant count by up to 93%. |

**Design consequence.** Mutation testing is the best available fault-based
adequacy signal, and Google's deployment shows it is feasible *inside code
review* — but:

1. Use it as **guidance/ranking**, not a hard threshold (Papadakis 2018).
2. Diff-scoped mutation is what makes it affordable (Petrovic 2021), yet
   diff-only mutation misses ~81% of commit-relevant mutants (Ojdanic 2023).
   Practical compromise: mutate changed lines *plus* their immediate
   dependents, and never report "mutation score" as a project-level number.
3. Tool maturity is the binding constraint (see §9).

## 4. Test smells: real, under-detected by humans, over-detected by tools

| Source | Finding |
|---|---|
| **An empirical analysis of the distribution of unit test smells and their impact on software maintenance** — Bavota et al., ICSM 2012, DOI 10.1109/icsm.2012.6405253 | 18 systems; controlled experiment with 20 developers: "most of the test smells have a strong negative impact on the comprehensibility of test suites and production code." |
| **Are test smells really harmful? An empirical study** — Bavota et al., EMSE 2014, DOI 10.1007/s10664-014-9313-0 | "86% of JUnit tests [show] at least one test smell"; comprehension is **30% better** in the absence of smells. |
| **An empirical investigation into the nature of test smells** — Tufano et al., ASE 2016, DOI 10.1145/2970276.2970340 | "Developers generally do not recognize (potentially harmful) test smells"; smells are introduced with the first commit of a test and "tend to remain in a system for a long time." |
| **tsDetect: an open source test smells detection tool** — Peruma et al., ESEC/FSE 2020, DOI 10.1145/3368089.3417921 | Java tool, 19 smell types, 65 test files: average precision 96%, recall 97%. |
| **Revisiting Test Smells in Automatically Generated Tests** — Panichella et al., ICSME 2020, DOI 10.1109/icsme46990.2020.00056 | On 2,340 EvoSuite-generated tests, detectors "poorly characterized the issues"; one tool "misclassified over 70% of test smells, both missing real instances and marking many smell-free tests as smelly." |
| **Is Assertion Roulette still a test smell?** — Bai et al., VL/HCC 2022, DOI 10.1109/vl/hcc53370.2022.9833107 | Controlled study with 42 students: impact "minimal"; "it would seem the Assertion Roulette smell is no longer a smell at all." |

**Design consequence.** Enforce a *small* set of high-signal smells (assertion-
free tests, tests that cannot fail, tests that re-implement the function under
test) and treat the catalogue as advisory. Detector accuracy on *generated*
tests — which is what an AI-assisted PR contains — is poor, so any smell gate
needs its own validation before it is allowed to block.

## 5. Flaky tests are a CI-trust problem, not just noise

| Source | Finding |
|---|---|
| **An empirical analysis of flaky tests** — Luo et al., FSE 2014, DOI 10.1145/2635868.2635920 | First extensive study: 201 flake-fixing commits across 51 projects; root-cause taxonomy (async wait, concurrency, order dependency). |
| **A Survey of Flaky Tests** — Parry et al., ACM TOSEM 2021, DOI 10.1145/3476105 | 76 papers; "59% [of developers] claimed to deal with flaky tests on a monthly, weekly, or daily basis"; flakiness is "a threat to the validity of any methodology that assumes the outcome of a test only depends on the source code." |
| **Understanding flaky tests: the developer's perspective** — Eck et al., ESEC/FSE 2019, DOI 10.1145/3338906.3338945 | 121 developers surveyed: flakiness affects "resource allocation, scheduling, and the perceived reliability of the test suite." |
| **An Empirical Study of Flaky Tests in Python** — Gruber et al., ICST 2021, DOI 10.1109/icst49551.2021.00026 | 22,352 PyPI projects, 876,186 test cases, 7,571 flaky; order dependency 59%, infrastructure 28%; **~170 reruns needed for 95% confidence that a passing test is not flaky**. |
| **Cost of Flaky Tests in Continuous Integration** — Leinen et al., ICST 2024, DOI 10.1109/icst60714.2024.00037 | ~1M SLoC over 5 years: flakes cost "at least 2.5% of productive developer time"; a rerun costs **$0.02** versus **$5.67** for a manual investigation. |
| **What do developer-repaired flaky tests tell us about the effectiveness of automated flaky test detection?** — Parry et al., AST 2022, DOI 10.1145/3524481.3527227 | Automated rerunning detects only **40%** of developer-repaired flaky tests. |

**Design consequence.** Auto-rerun on failure (cheap, big cost win), plus a
**flake budget**: a test that fails intermittently gets quarantined and an issue
is filed; it may not silently re-enter the required set. Reruns alone will miss
60% of flakes, so pair them with a nightly repeated-run job.

## 6. The oracle problem bounds every test-generation strategy

| Source | Finding |
|---|---|
| **The Oracle Problem in Software Testing: A Survey** — Barr et al., IEEE TSE 2015, DOI 10.1109/tse.2014.2372785 | "The final source of test oracle information remains the human." |
| **Metamorphic Testing: A Review of Challenges and Opportunities** — Chen et al., ACM Computing Surveys 2018, DOI 10.1145/3143561 | Relations between inputs/outputs substitute for an expected value — the practical answer for oracle-deficient code. |
| **QuickCheck** — Claessen & Hughes, ICFP 2000, DOI 10.1145/351240.351266 | Property-based testing: properties as executable predicates over generated inputs. |
| **Property-Based Testing in Practice** — Goldstein et al., ICSE 2024, DOI 10.1145/3597503.3639581 | 30 interviews at Jane Street: PBT's strength is "testing complex code and increasing confidence beyond conventional testing"; weaknesses are "the relative complexity of writing properties and random data generators and the difficulty of evaluating their effectiveness." |
| **Finding and understanding bugs in C compilers** — Yang et al., PLDI 2011, DOI 10.1145/1993498.1993532 | Csmith differential testing found >325 previously unknown compiler bugs; "every compiler we tested was found to crash and also to silently generate wrong code." |
| **The Art, Science, and Engineering of Fuzzing: A Survey** — Manes et al., IEEE TSE 2019, DOI 10.1109/tse.2019.2946563 | Unified model + taxonomy; "vast amount of empirical evidence in discovering real-world software vulnerabilities." |
| **Magma: A Ground-Truth Fuzzing Benchmark** — Hazimeh et al., ACM SIGMETRICS PER 2021, DOI 10.1145/3543516.3456276 | Crash count is "inaccurate due to imperfections in deduplication" — do not use raw crash counts as a quality metric. |

**Design consequence.** For parsers, encoders, and protocol handlers, prefer
differential/metamorphic/property oracles over example-based assertions — they
are far harder for an agent to satisfy accidentally. Do not mandate PBT
everywhere: writing good properties is itself hard (Goldstein 2024).

## 7. "The tests pass" is not a correctness oracle

This is the most important section for AI-assisted PRs.

| Source | Finding |
|---|---|
| **An analysis of patch plausibility and correctness for generate-and-validate patch generation systems** — Qi et al., ISSTA 2015, DOI 10.1145/2771783.2771791 | For GenProg, RSRepair, AE: "the majority of the reported patches are not plausible", and "the overwhelming majority… are not correct and are equivalent to a single modification that simply deletes functionality", with security and functionality regressions. |
| **Is the cure worse than the disease? Overfitting in automated program repair** — Smith et al., ESEC/FSE 2015, DOI 10.1145/2786805.2786825 | On tests independent of the repair tests, tools "are unlikely to improve the proportion of independent tests passed"; patch quality is "proportional to the coverage of the test suite used during repair"; "for programs that pass most tests, the tools are as likely to break tests as to fix them." |

An agent that "fixes" a failing test is running a generate-and-validate repair
loop against exactly the suite that Smith et al. and Qi et al. studied. The
measured failure mode — plausible patches that delete functionality — is
indistinguishable from "the agent made the test pass". Gates must therefore
include *independent* evidence (mutation survival, differential comparison,
contract/property checks), not just a green suite.

## 8. Keeping required checks fast

| Source | Finding |
|---|---|
| **Regression testing minimization, selection and prioritization: a survey** — Yoo & Harman, STVR 2012, DOI 10.1002/stvr.430 | The canonical taxonomy: minimization, selection, prioritization. |
| **Empirical studies of test-suite reduction** — Rothermel et al., STVR 2002, DOI 10.1002/stvr.256 | "The fault-detection capabilities of test suites can be severely compromised by test-suite reduction." |
| **An extensive study of static regression test selection in modern software evolution** — Legunsen et al., FSE 2016, DOI 10.1145/2950290.2950361 | 985 revisions of 22 projects: class-level static RTS is comparable to Ekstazi "but at the risk of being unsafe sometimes"; method-level static RTS "performs rather poorly." |
| **Predictive Test Selection** — Machalica et al., ICSE-SEIP 2019, DOI 10.1109/icse-seip.2019.00018 | Facebook: ML-based selection "reduces the total infrastructure cost of testing code changes by a factor of two, while guaranteeing that over 95% of individual test failures and over 99.9% of faulty changes are still reported." |

**Design consequence.** Prefer *safe* selection (conservative, class/file-level)
over aggressive minimization; reserve ML-based selection for the non-blocking
tier. A required check that takes 20 minutes will be routed around by humans
and agents alike.

## 9. Test-first / TDD: do not over-claim

| Source | Finding |
|---|---|
| **The Effects of Test-Driven Development on External Quality and Productivity: A Meta-Analysis** — Rafique & Mišić, IEEE TSE 2013, DOI 10.1109/tse.2012.28 | 27 studies: "TDD has a small positive effect on quality but little to no discernible effect on productivity." |
| **Realizing quality improvement through test driven development** — Nagappan et al., EMSE 2008, DOI 10.1007/s10664-008-9062-z | Microsoft (3 teams) + IBM: pre-release defect density "decreased between 40% and 90%", with "15–35% increase in initial development time." |
| **A Replicated Experiment on the Effectiveness of Test-First Development** — Fucci et al., ESEM 2013, DOI 10.1109/esem.2013.15 | Replication found "no significant difference" between test-first and test-last; test-first "neither improves nor deteriorates" external quality or productivity. |

**Design consequence.** Require *tests*, not *test-first*. For agent-authored
work the useful ordering constraint is different: require that the PR's test
changes are reviewed independently of its source changes (see
[gaps.md](../gaps.md)).

## 10. LLM-generated tests: good for coverage, unproven for fault detection

| Source | Finding |
|---|---|
| **An Empirical Evaluation of Using Large Language Models for Automated Unit Test Generation** — Schäfer et al., IEEE TSE 2024, DOI 10.1109/tse.2023.3334955 | TestPilot on 25 npm packages / 1,684 API functions: median 70.2% statement and 52.8% branch coverage (vs 51.3%/25.6% for the prior state of the art); 92.8% of generated tests ≤50% similar to existing tests. |
| **Automated Unit Test Improvement using Large Language Models at Meta** — Alshahwan et al., FSE Companion 2024, DOI 10.1145/3663529.3663839 | TestGen-LLM "verifies that its generated test classes successfully clear a set of filters that assure measurable improvement". On Instagram: 75% built correctly, 57% passed reliably, **25% increased coverage**; 73% of recommendations accepted by engineers. |
| **Do Automatically Generated Unit Tests Find Real Faults?** — Shamshiri et al., ASE 2015, DOI 10.1109/ase.2015.86 | 357 Defects4J faults: suites detected 55.7% of faults in aggregate, but "only 19.9% of all the individual test suites detected a fault." |
| **Detecting Test Smells in Python Test Code Generated by LLM** — Alves et al., SBES 2024, DOI 10.5753/sbes.2024.3561 | 194 Copilot-generated tests: "47.4%… had at least one test smell", most commonly undocumented assertions. |
| **Evaluating LLM-Generated Unit Tests with Mutation Testing: ChatGPT vs DeepSeek** — Cabral et al., SBQS 2025, DOI 10.5753/sbqs.2025.13792 | Mutation score (not coverage) distinguishes models; results are model-dependent and stability varies. |
| **Software Testing With Large Language Models: Survey, Landscape, and Vision** — Wang et al., IEEE TSE 2024, DOI 10.1109/tse.2024.3368208 | 102 studies reviewed; test preparation and program repair dominate. |

**Design consequence — the TestGen-LLM filter is the reusable pattern.** A
generated test is admitted only if it (1) builds, (2) passes reliably, and
(3) *increases a measurable signal* (coverage of previously-uncovered lines,
or kills a mutant that previously survived). Applied to agent-authored tests,
this is a concrete PR-time gate: **a PR that adds a test which does not change
coverage or kill any mutant has not added evidence.**

## 11. Tool maturity (verified live, Dec 2026)

| Language | Mutation | Property-based | Coverage | Test-smell / weak-test detection |
|---|---|---|---|---|
| Rust | `cargo-mutants` 27.x (mature) | `proptest`, `quickcheck`, `arbitrary` | `cargo-llvm-cov`, `tarpaulin` | **gap** |
| Python | `mutmut` 3.x, `cosmic-ray` (mature) | `hypothesis` (very mature), `atheris` | `coverage.py` | weak (`pytest-smell`, immature) |
| TS/JS | `@stryker-mutator/core` 10.x (mature) | `fast-check` | `c8` | **gap** |
| Go | `gremlins` (young), `go-mutesting` (stale) | `pgregory.net/rapid` | `go test -cover` | **gap** |
| C/C++ | `Mull` (usable, low adoption) | **gap** (fuzzing substitutes) | `gcov`/`llvm-cov` | **gap** |
| Shell/Bash | **gap** | **gap** | weak | **gap** (`shellcheck` is lint, not adequacy) |
| Dockerfile | **gap** | **gap** | **gap** | **gap** |

## 12. Gaps worth closing

1. **No mutation testing for Shell/Bash or Dockerfile** — and Shell + CI YAML
   are 27% of the review findings in our own dataset. This is the single
   largest mismatch between where defects are found and where adequacy tooling
   exists.
2. **No cross-language weak-test detector.** Zhang & Mesbah's result (assertion
   count predicts effectiveness) is 11 years old and there is still no mature,
   language-agnostic tool that flags assertion-free, tautological, or
   cannot-fail tests. `pytest-smell` is the only Python option and is immature;
   nothing exists for JS/TS, Go, Rust, C, or Shell.
3. **Test-smell detection is mature only for Java** (tsDetect), and even there
   it misclassifies >70% on generated tests.
4. **No open, academic-grade gate for LLM-authored test quality.** The
   build/pass/coverage-gain filter is a published pattern (Alshahwan 2024) but
   the assertion-strength and mutation-score variants exist only as vendor
   features or bespoke scripts.
5. **Flake detection beyond reruns is thin** outside Java/Python, and reruns
   catch only 40% of real flakes.

## Unverified leads (do not cite without checking)

- van Deursen, Moonen, van den Bergh, Kok, *Refactoring Test Code* — the
  original test-smell catalogue; widely cited, DOI not confirmed.
- **TestEater** (Delplanque et al., believed ICSE 2020) — the main *test-waste*
  detection tool lead; DOI not retrievable.
- A separate Lam et al. flaky-test survey may exist alongside Parry et al.
  (2021); verify authorship before citing.
- Papadakis et al. 2019, *Mutation Testing Advances* (DOI
  10.1016/bs.adcom.2018.03.015) — title verified, abstract not retrieved.
- Bartocci et al., *Introduction to Runtime Verification* (LNCS 2018, DOI
  10.1007/978-3-319-75632-5_1) — title verified, abstract not retrieved.
- No paper was found validating a *numeric coverage threshold* against defect
  outcomes; the verified literature argues against thresholds.
