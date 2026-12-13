# Static analysis, type systems, and security scanning

Verified 2026-12-13. Every source was confirmed by a successful
Crossref/OpenAlex/arXiv fetch returning the title (most returned the abstract).
Findings are paraphrased from retrieved text only; three sources are
title-verified only and are marked as such. Unverified leads are quarantined at
the end.

**Bottom line for gate design:** static analysis has *high precision and poor
recall* — it should be a blocking gate for the defect classes it is good at
(known-vulnerability patterns, credential leakage, dependency declaration,
deprecation) and must never be read as "the code is safe". The two biggest
enforcement failures are not tool quality but **scope** (gates that do not cover
all files) and **suppression** (warnings that get silenced and never
re-examined).

---

## 1. Linting and static bug detection

| Source | Finding |
|---|---|
| **Why don't software developers use static analysis tools to find bugs?** — Johnson, Song, Murphy-Hill, Bowdidge et al., ICSE 2013, DOI 10.1109/icse.2013.6606613 | 20 developer interviews: although all participants felt use is beneficial, "false positives and the way in which the warnings are presented… are barriers to use." |
| **Tricorder: Building a Program Analysis Ecosystem** — Sadowski et al., ICSE 2015, DOI 10.1109/icse.2015.76 | A platform with explicit guiding principles and "a scalable architecture… empirical, in-situ evaluation… across Google" — the reference design for per-change analysis with curated, low-false-positive checks. |
| **Lessons from building static analysis tools at Google** — Sadowski et al., CACM 2018, DOI 10.1145/3188720 | "For a static analysis project to succeed, developers must feel they benefit from and enjoy using it." (Abstract is one sentence; treat the deeper lessons as unverified.) |
| **How many of all bugs do we find? A study of static bug detectors** — Habib & Pradel, ASE 2018, DOI 10.1145/3238147.3238213 | Three detectors on extended Defects4J (15 projects, 594 bugs): tools "find a non-negligible amount of all bugs", "different tools are mostly complementary", but "miss the large majority of the studied bugs." |
| **An Empirical Study of Suppressed Static Analysis Warnings** — Hu, Wang, Rubin, Pradel, PACMSE (FSE) 2025, DOI 10.1145/3715729 | 7,357 suppressions across 46 Python projects and 4 analyzers; counts "continuously increase over time"; **50.8% of suppressions do not affect any warning and hence are practically useless.** |
| **Why and how JavaScript developers use linters** — Tomasdottir, Aniche, van Deursen, ASE 2017, DOI 10.1109/ase.2017.8115668 | *Title-verified only* (abstract not retrievable). Do not quote findings. |

**Design consequences.**

- **Layer multiple analyzers.** They are complementary and each misses most bugs
  (Habib & Pradel). One linter is not a gate.
- **Scope every gate to the whole repo, and prove it.** Our own measurement
  found `modmento`'s CI lints `src/` and `tests/` while the OAuth token script
  at the repo root is never linted ([evidence.md](../evidence.md#b4-lint-scope-gap-ruff-0177)).
  A gate that cannot enumerate what it skipped is not a gate.
- **Treat suppressions as a reviewed artifact.** Half of all suppressions are
  dead weight (Hu et al. 2025). Require a justification comment, and re-audit
  stale suppressions on a schedule. This is also the primary way an agent
  "accidentally" bypasses a check: `# noqa` / `#[allow(...)]` / `// eslint-disable`
  with no expiry.
- **Prefer diff-scoped, actionable findings** (Tricorder's design) over
  whole-repo warning dumps.

## 2. Type systems: real but partial, and only if enforced

| Source | Finding |
|---|---|
| **A Large-Scale Study of Programming Languages and Code Quality in GitHub** — Ray, Posnett, Devanbu, Filkov, CACM 2017 (FSE 2014), DOI 10.1145/3126905 | 728 projects, 63M SLOC, 1.5M commits, 17 languages: language design has "a significant, but modest effect"; effects "overwhelmingly dominated by… process factors such as project size." |
| **On the Impact of Programming Languages on Code Quality** — Berger, Hollenbeck, Maj, Vitek, Vitek, TOPLAS 2019, DOI 10.1145/3340571 | Reanalysis "reduces the number of languages with an association with defects down from 11 to only 4", effect size "exceedingly small", "Causation is not supported." |
| **To Type or Not to Type: Quantifying Detectable Bugs in JavaScript** — Gao, Bird, Barr, ICSE 2017, DOI 10.1109/icse.2017.75 | Flow 0.30 and TypeScript 2.0 each detect **15%** of public bugs when annotations are added to the pre-fix code (authors note this is a conservative lower bound). |
| **An experiment about static and dynamic type systems** — Hanenberg, OOPSLA 2010, DOI 10.1145/1869459.1869462 | 49 subjects, 27 hours: static typing had "neither a positive nor a negative impact on… development time." |
| **Do static type systems improve the maintainability of software systems?** — Kleinschmager, Robbes, Stefik, Hanenberg, Tanter, ICPC 2012, DOI 10.1109/icpc.2012.6240483 | "Rigorous empirical evidence that static type[s] are indeed beneficial… except for fixing semantic errors." |
| **The evolution of type annotations in Python** — Di Grazia & Pradel, FSE 2022, DOI 10.1145/3540250.3549114 | 1,414,936 annotation changes in 9,655 projects: more annotations find more type errors (0.704 correlation), yet **78.3% of commits are made despite having such errors.** |
| **An Empirical Study on Type Annotations** — Ore, Detweiler, Elbaum, TOSEM 2021, DOI 10.1145/3439775 | 97 developers select the correct type only 51% of the time; one correct suggestion helps, three help without downside. |

**Design consequences.**

- **Make type checking blocking.** Di Grazia & Pradel's 78.3% figure is the
  single most important number here: an advisory type checker is decorative.
- **Do not sell types as a defect gate.** ~15% of real bugs (Gao et al.), and
  the language-level defect claims largely collapse under reanalysis (Berger
  et al.).
- Types help *maintenance* (Kleinschmager et al.), which is where the
  grugbrain-style "simple, obvious code" argument has empirical backing — not in
  catching semantic bugs.

## 3. SAST: high precision, low recall, no single best tool

| Source | Finding |
|---|---|
| **An Extensive Comparison of Static Application Security Testing Tools** — Esposito, Falaschi, Falessi, EASE 2024, DOI 10.1145/3661167.3661199 | 1.5M test executions (Java): "SASTTs detect a tiny range of vulnerabilities"; "high Precision while falling short in Recall." |
| **Evaluating C/C++ Vulnerability Detectability of Query-Based SAST Tools** — Li et al., IEEE TDSC 2024, DOI 10.1109/tdsc.2024.3354789 | ~30K CWE/CVE programs; compares query-based (CodeQL-style) vs conventional SAST, using metamorphic testing to surface FPs/FNs. |
| **An Empirical Study on SAST Tools for Python** — Liu, Wang, Liu, Li, ICSE 2026, DOI 10.1145/3744916.3773110 | 8 tools from 117 candidates: "a single tool detects no more than 40%" of real-world vulnerabilities; aggregating tools reaches only 66.7%. |
| **An empirical study of security warnings from SAST tools** — Aloraini, Nagappan, Germán, Hayashi, Higo, JSS 2019, DOI 10.1016/j.jss.2019.110427 | 116 C++ projects, six tools; some warning types are far more false-positive-prone than others. |
| **Benchmarking Static Analysis Tools for Web Security** — Nunes, Medeiros, Fonseca, Neves, Correia, IEEE Trans. Reliability 2018, DOI 10.1109/tr.2018.2839339 | 134 WordPress plugins, five free PHP tools: "the best solution depends on the deployment scenario and class of vulnerability." |

**Design consequences.** Run at least two engines (a pattern engine like Semgrep
and a query engine like CodeQL) and treat "clean" as "no known-pattern
vulnerability", never as "secure". Triage policy should be warning-type-aware
rather than a uniform severity threshold.

## 4. Secret detection

| Source | Finding |
|---|---|
| **How Bad Can It Git? Characterizing Secret Leakage in Public GitHub Repositories** — Meli, McNiece, Reaves, Williams, NDSS 2019, DOI 10.14722/ndss.2019.23418 | First large-scale longitudinal analysis: leakage "affecting over 100,000 repositories", "thousands of new, unique secrets are leaked every day." |
| **A Comparative Study of Software Secrets Reporting by Secret Detection Tools** — Basak, Cox, Reaves, Williams, ESEM 2023, DOI 10.1109/esem56168.2023.10304853 | Precision: GitHub Secret Scanner 75%, Gitleaks 46%, a commercial tool 25%. Recall: Gitleaks 88%, SpectralOps 67%, TruffleHog 52%. False positives come from "generic regular expressions and ineffective entropy calculation"; false negatives from "faulty regular expressions, skipping specific file types, and insufficient rulesets." |

**Design consequences.** Enable platform secret scanning **and** push protection
(our data: 3 of 9 repos have push protection off, 2 have secret scanning off),
plus a repo-level scanner with history scanning. Expect to tune: the
precision/recall spread between tools is large and file-type coverage is a
common blind spot.

## 5. Deprecated, unsafe, and banned APIs

| Source | Finding |
|---|---|
| **How do developers react to API deprecation?** — Robbes, Lungu, Röthlisberger, FSE 2012, DOI 10.1145/2393596.2393662 | 7 years, 3,000+ contributors, 2,600+ systems, 577 deprecated methods: deprecation has large, slow ripple effects (frequency, magnitude, duration, adaptation, consistency). |
| **An Empirical Study on Package-Level Deprecation in the Python Ecosystem** — Zhong et al., ICSE 2025, DOI 10.1109/icse55347.2025.00046 | "75.4% of inactive package developers have no intention of releasing deprecation declarations", while ~89.5% of users express a need for them. |
| **How do programmers use unsafe Rust?** — Astrauskas, Matheja, Poli, Müller, Summers, OOPSLA 2020, DOI 10.1145/3428204 | Empirical study of `unsafe` usage and whether the "use sparingly, keep reviewable, hide behind a safe abstraction" hypothesis holds. |
| **Is Rust used safely by software developers?** — Evans, Campbell, Soffa, ICSE 2020, DOI 10.1145/3377811.3380413 | `unsafe` appears in "less than 30% of Rust libraries", but "more than half cannot be entirely statically checked… because of Unsafe Rust hidden somewhere in a library's call chain." |

**Design consequences.**

- **Deprecation must be detected, not declared.** Three quarters of abandoned
  packages never announce it, so a deprecation gate needs its own signal
  (registry metadata, last-release age, maintainer activity) rather than relying
  on upstream notices.
- **An `unsafe` ban is not sufficient in Rust.** Unsafety is transitive
  (Evans et al.), so the gate must be dependency-aware — and the actionable
  version is "every new `unsafe` block requires a written justification and a
  named reviewer", not a blanket ban.
- **Banned-API enforcement** has no mature cross-language tool; Semgrep custom
  rules are the practical route (this is a gap — see §9).

## 6. Dependency and supply-chain security

| Source | Finding |
|---|---|
| **Small World with High Risks: A Study of Security Threats in the npm Ecosystem** — Zimmermann, Staicu, Tenny, Pradel, USENIX Security 2019, arXiv:1902.09217 | 800,000+ packages: "a very small number of maintainer accounts could be used to inject malicious code into the majority of all packages"; "lack of maintenance causes many packages to depend on vulnerable code, even years after." |
| **Backstabber's Knife Collection** — Ohm, Plate, Sykosch, Meier, DIMVA 2020, arXiv:2005.09535 | Dataset of 174 malicious packages from npm/PyPI/RubyGems (2015–2019) with two attack trees for injection and execution. |
| **SoK: Taxonomy of Attacks on Open-Source Software Supply Chains** — Ladisa, Plate, Martinez, Barais, IEEE S&P 2023, DOI 10.1109/sp46215.2023.10179304 | Attack tree with "107 unique vectors, linked to 94 real-world incidents, and mapped to 33 mitigating safeguards", validated by 17 experts and 134 developers. |
| **Do developers update their library dependencies?** — Kula, German, Ouni, Ishio, Inoue, EMSE 2018, DOI 10.1007/s10664-017-9521-5 | 4,600+ projects: "81.5%… still keep their outdated dependencies"; "69%… claimed to be unaware of their vulnerable dependencies"; developers are unlikely to respond to a security advisory. |
| **On the Use of Dependabot Security Pull Requests** — Alfadel, Costa, Shihab, Mkhallalati, MSR 2021, DOI 10.1109/msr52588.2021.00037 | 2,904 JS projects: 65.42% of security PRs accepted, often merged within a day; only 3.2% caused build breakages. |
| **UPCY: Safely Updating Outdated Dependencies** — Dann, Hermann, Bodden, ICSE 2023, DOI 10.1109/icse48619.2023.00031 | 29,698 updates in 380 projects: where the naive bump fails, UPCY produces updates with fewer incompatibilities 41.1% of the time, and zero incompatibilities 70.1% of the time. |
| **Not All Dependencies are Equal** — Latendresse, Mujahid, Costa, Shihab, ASE 2022, DOI 10.1145/3551349.3556896 | "Less than 1% of the installed dependencies are released to production"; "59% of… runtime dependencies are not used in production", and "28.2% of… development dependencies are used in production." |
| **On the impact of security vulnerabilities in the npm package dependency network** — Decan, Mens, Constantinou, MSR 2018, DOI 10.1145/3196398.3196401 | ~400 security reports over 6 years across 610k+ packages; how vulnerabilities propagate through dependency constraints. |
| **Typosquatting and Combosquatting Attacks on the Python Ecosystem** — Vu, Pashchenko, Massacci, Plate, Sabetta, EuroS&PW 2020, DOI 10.1109/eurospw51379.2020.00074 | Identifies attack targets and proposes automated detection of combosquatting/typosquatting names on PyPI. |
| **Practical automated detection of malicious npm packages (Amalfi)** — Sejfia & Schäfer, ICSE 2022, DOI 10.1145/3510003.3510104 | ML classifiers plus a source-reproducibility check ("packages that are reproducible from source are not usually malicious"). |
| **On the Feasibility of Cross-Language Detection of Malicious Packages in npm and PyPI** — Ladisa et al., ACSAC 2023, DOI 10.1145/3627106.3627138 | Language-independent features detect malicious packages across both ecosystems; validated by scanning new uploads for 10 days. |
| **Investigating The Reproducibility of NPM Packages** — Goswami et al., ICSME 2020, DOI 10.1109/icsme46990.2020.00071 | 226 packages / 3,390 versions: only 2,087 versions are reproducible; causes include "flexible versioning information in package.json." |
| **Understanding the Response to Open-Source Dependency Abandonment** — Miller et al., ICSE 2025, DOI 10.1109/icse55347.2025.00004 | Abandonment is common among widely-used packages; exposed projects "often do not respond"; removal is faster when EOL status is explicit. |
| **An Empirical Study on Software Bill of Materials** — Xia, Bi, Xing, Lu, Zhu, ICSE 2023, DOI 10.1109/icse48619.2023.00219 | 17 interviews + 65 survey responses across 15 countries; SBOM adoption barriers are largely organizational. |
| **The SBOM Gap: Adoption and Compliance in Open Source Software** — Rabbi, Turzo, Champa, Zibran, SANER 2026, DOI 10.1109/saner67736.2026.00124 | 3,100+ repos, 261 SBOM-enabled, 287 SBOMs audited: "widespread gaps between SBOM availability and their readiness for security analysis." |

**Design consequences.**

- **Advisory-only dependency security fails.** 69% of developers do not know
  they have vulnerable dependencies (Kula et al.), so alerts must become
  blocking checks or auto-PRs. Automated security PRs are cheap and safe
  (Alfadel: 3.2% breakage) — enable them.
- **Manifest split is a bad risk proxy** (Latendresse et al.): runtime vs dev
  does not predict production exposure. Gate on *reachability*, not on which
  manifest a package sits in.
- **Validate SBOMs, do not just require them** (Rabbi et al.).
- **Pin, and verify reproducibility where it matters** — only ~62% of npm
  versions are reproducible (Goswami et al.).

## 7. LLM-specific: hallucinated packages and insecure generated code

| Source | Finding |
|---|---|
| **We Have a Package for You! A Comprehensive Analysis of Package Hallucinations by Code Generating LLMs** — Spracklen, Wijewickrama, Sakib, Maiti, Viswanath, Jadliwala, USENIX Security 2025, arXiv:2406.10279 | 16 LLMs, 576,000 code samples: hallucinated packages in "at least 5.2% for commercial models and 21.7% for open-source models", with "205,474 unique examples of hallucinated package names". |
| **Asleep at the Keyboard? Assessing the Security of GitHub Copilot's Code Contributions** — Pearce, Ahmad, Tan, Dolan-Gavitt, Karri, IEEE S&P 2022, arXiv:2108.09293 | 89 scenarios, 1,689 programs across high-risk CWEs: "approximately 40% to be vulnerable." |
| **Do Users Write More Insecure Code with AI Assistants?** — Perry, Srivastava, Kumar, Boneh, CCS 2023, arXiv:2211.03622 | Participants with an AI assistant "wrote significantly less secure code" and were "more likely to believe they wrote secure code"; lower trust and more prompt engagement correlated with fewer vulnerabilities. |
| **Security Weaknesses of Copilot-Generated Code in GitHub Projects** — Fu, Liang, Tahir, Li, Shahin, Yu, TOSEM 2025, DOI 10.1145/3716848 | 733 snippets: 29.5% of Python and 24.2% of JavaScript snippets affected, spanning 43 CWEs; feeding SAST warnings back to the model fixed "up to 55.5% of the security issues." |
| **How Safe Are AI-Generated Patches? A Large-scale Study on Security Risks in LLM and Agentic APR on SWE-bench** — Sajadi, Damevski, Chatterjee, TOSEM 2026, DOI 10.1145/3861341 | 20,000+ SWE-bench issues: Llama 3.3 introduced "135 manually confirmed vulnerabilities… compared with 12 in developer-written patches"; all four evaluated agentic frameworks introduced vulnerabilities; OpenHands "44 vulnerabilities across 11 issue instances." |

**Design consequences.**

- **Every added import must resolve against the registry at PR time.** Package
  hallucination is the cheapest gate in this entire document to implement and
  the most specific to AI-assisted work; 5–22% of generated references are
  hallucinated, and repeated hallucinations are exactly what an attacker
  registers ("slopsquatting").
- **Never trust an agent's self-assessment of security.** Perry et al. measured
  the confidence gap directly; Sajadi et al. measured the defect gap (135 vs 12).
- **Close the loop**: SAST findings fed back to the authoring model fixed up to
  55.5% of issues (Fu et al.). A blocking gate that returns actionable findings
  is more valuable than a report.

## 8. CI/CD workflow security

| Source | Finding |
|---|---|
| **Automatic Security Assessment of GitHub Actions Workflows (GHAST)** — Benedetti, Verderame, Merlo, SCORED 2022, DOI 10.1145/3560835.3564554 | Applied to 50 OSS projects: "a total of 24,905 security issues." |
| **Revisiting Security Practices for GitHub Actions Workflows** — Huang & Lin, ICPC 2025, DOI 10.1109/icpc66645.2025.00016 | 18,938 workflows from 5,246 repos, 2022 vs 2024: "No Permissions Specified" fell as more workflows declare `permissions:`, but "Confidential Data Disclosure… remain[s] prevalent." |
| **Dependency-Based Attacks on Node.js** — Pfretzschner & Othmane, IEEE SecDev 2016, DOI 10.1109/secdev.2016.023 | *Title-verified only.* Do not quote findings. |

**Design consequences.** Enforce: SHA-pinned actions, explicit least-privilege
`permissions:` at workflow level, no `pull_request_target` with untrusted
checkout, no cache writes on release/tag triggers, `persist-credentials: false`
on checkout. Our own scan found 71 unpinned-action errors, 3 cache-poisoning
and 2 excessive-permission errors across 8 unprotected repos, and zero in the
one repo that requires `zizmor` as a status check.

## 9. Tool maturity and gaps

| Language | Mature | Weak / missing |
|---|---|---|
| Rust | `rustc`, `clippy`, `cargo-deny`/`cargo-audit` + RustSec | No mature enforcement of `unsafe` justification; unsafe is transitive (Evans 2020) |
| Python | `ruff`/`flake8`/`pylint`, `mypy`/`pyright`, `bandit` + Semgrep, `pip-audit` | Deprecated/banned-API enforcement is custom; typing only helps if blocking |
| TS/JS | `eslint`, `tsc --strict`, Semgrep/CodeQL, `npm audit`, Dependabot/Renovate | Typosquat/dependency-confusion has no default gate; `any` escape hatches |
| Go | `go vet`, `staticcheck`, `golangci-lint`, `govulncheck` (call-graph reachability) | Thin general-purpose security SAST; little peer-reviewed effectiveness evidence |
| Shell/Bash | `shellcheck`, Semgrep bash rules, secret scanning | No type system, no real SAST — enforcement ceiling is low |
| C/C++ | `clang-tidy`, `cppcheck`, `gcc -fanalyzer`, CodeQL, ASan/UBSan | SAST recall problems (Li 2024) |
| Dockerfile | `hadolint`, Trivy/Grype | Hadolint covers a subset; expert-identified smells are uncatalogued |
| GitHub Actions | `actionlint`, `zizmor`, Scorecard, SHA pinning | Adoption uneven; secret disclosure persists (Huang 2025) |

**Gaps worth closing:**

1. **Package-hallucination gate.** Strong evidence (5.2%–21.7%), trivially
   decidable (does the name exist in the registry?), no mature off-the-shelf
   per-language PR check. This is the clearest "build this and publish it"
   opportunity in the whole report.
2. **Cross-language banned/deprecated-API gate.** Mature for Java (compiler +
   IDE); elsewhere it is bespoke Semgrep rules.
3. **Transitive `unsafe` review for Rust.** No mature tool enforces "no new
   transitive unsafety without review".
4. **Shell/Dockerfile security analysis** beyond pattern rules.
5. **Suppression auditing as a first-class check** — Hu et al. quantify the
   problem; no tool makes suppressions reviewable at PR time.

## Unverified leads (do not cite without checking)

- Research prototypes for hallucinated-package detection/mitigation appeared in
  arXiv searches (PackMonitor, BOUND, HFuzzer, "LLM Ghostbusters", "Importing
  Phantoms") — venues and peer review not confirmed.
- SLSA empirical work exists only as SSRN preprints (DOIs 10.2139/ssrn.4979511,
  10.2139/ssrn.5119626) — **not peer-reviewed**; do not cite as established.
- "Depresolve" / "learning to recommend deprecated APIs" — no verifiable record
  found; do not cite the title or numbers.
- No verified paper was found under a "types vs tests" framing; the closest
  verified anchors are Gao/Bird/Barr and the Hanenberg/Kleinschmager
  experiments. Avoid asserting "types substitute for tests".
- GitGuardian's "State of Secrets Sprawl" figures appear only as an industry
  statistic quoted inside Basak et al.; cite as INDUSTRY via Basak.
- The Sadowski CACM 2018 abstract is a single sentence; specific
  acceptance/false-positive figures from the Tricorder programme are **not**
  verified here — use the ICSE 2015 paper for platform claims.
