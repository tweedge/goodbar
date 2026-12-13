# Code structure, complexity, duplication, and maintainability

Verified 2026-12-13 (Crossref/OpenAlex/publisher fetches). Findings are
paraphrased from retrieved abstracts only. Unverified leads are quarantined at
the end.

**Bottom line for gate design — and it is uncomfortable.** The "obvious"
structural rules are the least supported by evidence. Cyclomatic complexity is
largely a proxy for lines of code; code smells do not predict maintenance effort
once size is controlled; clones are not reliably defect-prone; refactoring rarely
removes smells; coding-standard compliance has little demonstrated fault
prevention. What *is* supported: **inconsistent edits to clones cause faults**,
**AI-authored PRs carry measurably more redundancy that reviewers do not flag**,
**formatting is free**, and **`unsafe`/error-handling auditing is worth doing**.

This means structural gates should be **advisory with a ratchet** (do not make
it worse) rather than blocking thresholds.

---

## 1. Complexity: a size proxy with weak predictive power

| Source | Finding |
|---|---|
| **A Complexity Measure** — McCabe, IEEE TSE 1976, DOI 10.1109/TSE.1976.233837 | Introduces the graph-theoretic measure: "complexity is independent of physical size… and complexity depends only on the decision structure of a program." Note the abstract makes **no** defect-prediction claim. |
| **A critique of cyclomatic complexity as a software metric** — Shepperd, Software Engineering Journal 1988, DOI 10.1049/sej.1988.0003 | "Based upon poor theoretical foundations and an inadequate model of software development"; for a large class of software CC "is no more than a proxy for, and in many cases is outperformed by, lines of code." |
| **A critique of software defect prediction models** — Fenton & Neil, IEEE TSE 1999, DOI 10.1109/32.815326 | Complexity/size-based defect models have "serious theoretical and practical problems"; the "Goldilocks" optimum-module-size conjecture "lacks support and… some models are misleading." |
| **An Empirical Validation of Cognitive Complexity as a Measure of Source Code Understandability** — Muñoz Barón et al., ESEM 2020, DOI 10.1145/3382494.3410636 | Meta-analysis of ~24,000 understandability evaluations of 427 snippets: Cognitive Complexity "positively correlates with comprehension time and subjective ratings", with "mixed results" for correctness of comprehension. |
| **A validation of object-oriented design metrics as quality indicators** — Basili, Briand & Melo, IEEE TSE 1996, DOI 10.1109/32.544352 | Eight systems with identical requirements: "several of Chidamber and Kemerer's OO metrics appear to be useful to predict class fault-proneness", and are "better predictors than 'traditional' code metrics" collected later. |

**Design consequence.** A per-function complexity ceiling is defensible as a
*readability and reviewability* proxy — and as an explicit size ceiling, which is
what it empirically is. It is not a validated defect predictor, and the
literature says so directly. Enforce it as a ratchet (no new function above the
ceiling; no worsening of an existing one) with a written justification escape
hatch. Note the asymmetry in tooling: complexity is the most widely tooled
structural rule across every language, which means it will be enforced where the
evidence is weakest.

## 2. Code smells: real prevalence, null effect on effort

| Source | Finding |
|---|---|
| **An Exploratory Study of the Impact of Code Smells on Software Change-proneness** — Khomh et al., WCRE 2009, DOI 10.1109/WCRE.2009.28 | 29 smells across 9 Azureus and 13 Eclipse releases: "in almost all releases… classes with code smells are more change-prone than others." |
| **Are all code smells harmful? God Classes and Brain Classes…** — Olbrich et al., ICSM 2010, DOI 10.1109/ICSM.2010.5609564 | 7–10 years of three OSS systems: God/Brain classes changed more and had more defects — **but** "when we normalized… with respect to size… [they] were less subject to change and had fewer defects than other classes." |
| **Quantifying the Effect of Code Smells on Maintenance Effort** — Sjøberg et al., IEEE TSE 2013, DOI 10.1109/TSE.2012.89 | 6 professional developers, 4 systems, 298 Java files, 12 smells: "**none of the 12 investigated smells was significantly associated with increased effort after we adjusted for file size and the number of changes**"; size and change count "explained almost all of the modeled variation." |
| **On the diffuseness and the impact on maintainability of code smells** — Palomba et al., EMSE 2017, DOI 10.1007/s10664-017-9535-z | 395 releases, 30 projects, 17,350 manually validated instances of 13 smells: "smelly classes have a higher change- and fault-proneness than smell-free classes." |
| **Does refactoring improve software structural quality? A longitudinal study of 25 projects** — Cedrim et al., SBES 2016, DOI 10.1145/2973839.2973848 | 2,635 refactorings: "**2,506 (95.1%) did not reduce or introduce code smells**"; only 2.24% removed smells and 2.66% introduced them; induced smells survived ~146 days. |
| **An Empirical Study of Refactoring Challenges and Benefits at Microsoft** — Kim et al., IEEE TSE 2014, DOI 10.1109/TSE.2014.2318734 | The top 5% of preferentially refactored modules saw "higher reduction in the number of inter-module dependencies and several complexity measures but increase size". |

**Design consequence.** Size is the confounder behind nearly every smell result.
Two practical rules follow: (a) do not block a PR on smell *counts*; (b) do not
demand "refactor to pass the smell gate" — 95% of refactorings do not change
smell counts. The defensible version is a **ratchet**: a PR may not introduce a
*new* instance of a small, high-signal set (God class, long method beyond a hard
ceiling, cyclic dependency), and must not worsen an existing one.

## 3. Duplication: count is not the problem, inconsistency and AI redundancy are

| Source | Finding |
|---|---|
| **An empirical study of code clone genealogies** — Kim, Sazawal, Notkin, Murphy, ESEC/FSE 2005, DOI 10.1145/1081706.1081737 | Many clones exist only briefly; many long-lived, consistently-changed clones "are not easily refactorable"; "refactoring may not always improve software with respect to clones." |
| **Do code clones matter?** — Juergens et al., ICSE 2009, DOI 10.1109/ICSE.2009.5070547 | "Inconsistent changes to clones are very frequent", and the study "identified a significant number of faults induced by such changes" in commercial and OSS systems. |
| **Clones: what is that smell?** — Rahman, Bird & Devanbu, EMSE 2012, DOI 10.1007/s10664-011-9195-3 | Four medium–large OSS projects: "the great majority of bugs are not significantly associated with clones"; "clones may be **less** defect prone than non-cloned code"; little evidence that more copies means more errors. |
| **An Empirical Study of Code Clone Genealogies in Human–AI Collaborative Development** — MSR 2026, DOI 10.1145/3793302.3793613 | 350 clone lineages across 6 human–agent projects: humans introduce 85.71% of clones, agents 14.29%; survival rates are similar (80% vs 76%) but maintenance dynamics differ. |
| **More Code, Less Reuse: Investigating Code Quality and Reviewer Sentiment towards AI-generated Pull Requests** — Huang et al., arXiv:2601.21276 (preprint) | "LLM agents frequently disregard code reuse opportunities, resulting in higher levels of redundancy compared to human developers"; reviewers are "more neutral or positive" toward AI PRs — "surface-level plausibility of AI code masks redundancy, leading to the silent accumulation of technical debt." |

**Design consequences.**

- **Do not gate on clone count.** The best evidence says clones are not
  defect-prone (Rahman et al.) and that many are short-lived (Kim et al.).
- **Do gate on *inconsistent* clone edits** (Juergens et al.): when a PR
  modifies one copy of a known clone group and not the others, that is the
  fault-inducing pattern. This is mechanically detectable.
- **Do gate on AI redundancy specifically.** Huang et al. is the most on-point
  finding in this file: agents produce more redundancy *and* reviewers do not
  flag it. Human review will not catch this; an automated duplicate/redundancy
  check is the only control.
- Fleet-level duplication still matters for a different reason: our own data
  shows the same defect being found independently in two copies of a shared
  installer.

## 4. Naming, comments, logging, error handling

| Source | Finding |
|---|---|
| **What's in a Name? A Study of Identifiers** — Lawrie et al., ICPC 2006, DOI 10.1109/ICPC.2006.51 | >100 programmers, 12 functions: "full word identifiers lead to the best comprehension; however, in many cases, there is no statistical difference between full words and abbreviations." |
| **Relating Identifier Naming Flaws and Code Quality** — Butler et al., WCRE 2009, DOI 10.1109/WCRE.2009.50 | 8 OSS Java libraries, 12 naming guidelines: "statistically significant associations between flawed identifiers… and code quality issues reported by FindBugs." |
| **Exploring the Influence of Identifier Names on Code Quality** — Butler et al., CSMR 2010, DOI 10.1109/CSMR.2010.27 | Extends the association to method granularity and shows flawed identifiers remain associated with richer quality/readability metrics; usable as a "light-weight diagnostic of potentially problematic Java source code". |
| **Program readability: procedures versus comments** — Tenny, IEEE TSE 1988, DOI 10.1109/32.6171 | 3×2 factorial: "without comments the procedureless program was the least readable and with comments it was the most readable." |
| **A Large-Scale Empirical Study on Code-Comment Inconsistencies** — Wen et al., ICPC 2019, DOI 10.1109/ICPC.2019.00019 | 1.3 billion AST-level changes across 1,500 systems plus 500 manually analyzed commits; identifies which code changes trigger comment updates and builds a taxonomy of developer-fixed inconsistencies. |
| **Studying the relationship between logging characteristics and the code quality of platform software** — Shang et al., EMSE 2015, DOI 10.1007/s10664-013-9274-8 | Hadoop and JBoss, 4 releases: "files with logging statements have higher post-release defect densities… in 7 out of 8 studied releases"; log metrics add "up to 40% improvement in explanatory power"; but "removing logs is not the answer." |
| **How do programmers use unsafe Rust?** — Astrauskas et al., OOPSLA 2020, DOI 10.1145/3428204 | The "Rust hypothesis" is only "partially" supported: most unsafe code is simple and well-encapsulated, but "unsafe features are used extensively, especially for interoperability with other languages." |
| **Assessing the value of coding standards: An empirical study** — Boogerd & Moonen, ICSM 2008, DOI 10.1109/ICSM.2008.4658076 | "Little empirical evidence supporting the intuition that [rules] prevent the introduction of faults"; compliance with low-impact rules is "wasted effort" and some changes "can actually result in an increase in faults" (MISRA C 2004, industrial case). |

**Design consequences.**

- **Naming lint is a weak proxy** — it correlates with static-analysis findings,
  not confirmed defects, and abbreviations are often fine. Keep it advisory.
- **Logging density is a risk *indicator*, not a defect** — do not cap logging;
  Shang et al. explicitly warn that removing logs is the wrong response.
- **Comment staleness is empirically common** (Wen et al.) and is 12% of the
  review findings in our own dataset — but no mature tool exists.
- **Coding standards need rule-level evidence.** Boogerd & Moonen is the
  strongest argument against blanket style enforcement: some rules may increase
  faults. Enforce formatters (zero-cost, no semantic risk) and a small set of
  rules with known defect classes; treat the rest as style.
- **`unsafe` auditing, not banning** (Astrauskas et al.), plus the transitive
  caveat from Evans et al. (ICSE 2020, in
  [notes/01](01-static-analysis-security.md)).

## 5. Technical debt

| Source | Finding |
|---|---|
| **Technical debt cripples software developer productivity** — Besker et al., TechDebt@ICSE 2018, DOI 10.1145/3194164.3194178 | 43 developers surveyed plus 16 interviews: "developers waste, on average, **23% of their development time** due to TD", and are frequently forced to introduce new TD because of existing TD; the most common extra activity is additional testing. |

**Design consequence.** The cost is real and large, but no study demonstrates
that a *metric gate* changes the outcome. Track and communicate debt; do not
pretend a threshold is a control.

## 6. Design principles and architecture

| Source | Finding |
|---|---|
| **Are We SOLID Yet? An Empirical Study on Prompting LLMs to Detect Design Principle Violations** — Pehlivan et al., ASE 2025, DOI 10.1109/ASE63991.2025.00350 | 4 LLMs on 240 validated examples: GPT-4o Mini is best but "struggles with challenging principles like DIP"; "no single strategy is universally best"; accuracy "degrades sharply with increasing code complexity." |
| **How Propense Are Large Language Models at Producing Code Smells? A Benchmarking Study** — Velasco et al., arXiv:2412.18989 (preprint) | Introduces CodeSmellEval with a "Propensity Smelly Score" and a method-level smell dataset. |

**Design consequence.** There is **no reliable deterministic SOLID checker** in
any language, and LLM-based detection degrades with complexity. Do not gate PRs
on SOLID violations. Architecture-conformance checking *is* mature for
Python/TS/Go (import-linter, dependency-cruiser, go-arch-lint) and absent for C
and Shell — and cyclic-dependency growth is a real, measurable drift signal.

## 7. Tool maturity

| Technique | Rust | Python | TS/JS | Go | Shell | C |
|---|---|---|---|---|---|---|
| Complexity | clippy `cognitive_complexity`, `lizard` | `radon`/`xenon`, `lizard` | ESLint `complexity`, SonarJS | `gocyclo` (archived), via golangci-lint | **none** | `lizard`, `pmccabe` |
| Duplication | `jscpd`, SonarQube | `jscpd`, pylint | `jscpd`, PMD CPD | `dupl`, `jscpd` | weak | PMD CPD, `jscpd` |
| Naming quality | clippy only | pylint `invalid-name` | ESLint `camelcase` (deprecated) | revive/golint-style | none | none |
| Comment staleness | **none** | pydocstyle (presence only) | ESLint jsdoc (presence only) | revive (presence only) | none | none |
| Formatting | `rustfmt` | `black`/`ruff format` | `prettier` | `gofmt`/`gofumpt` | `shfmt` | `clang-format` |
| Unsafe / error handling | `cargo-geiger`, clippy, Miri | pylint `broad-except` | ESLint `no-empty` | `errcheck`/`staticcheck` | `shellcheck` (partial) | compiler warnings, cppcheck |
| Architecture rules | **none** | `import-linter` | `dependency-cruiser` | `go-arch-lint` | none | none |

## 8. Gaps worth closing

1. **Comment/documentation staleness detection** — empirically common (Wen
   2019), 12% of our review findings, and **no mature tool in any language**.
   Research prototypes exist (FreshDoc, DocChecker, CCISolver); nothing
   CI-ready.
2. **Inconsistent-clone-edit detection** — the one duplication signal with
   direct fault evidence (Juergens 2009), and no tool surfaces it at PR time.
3. **AI-redundancy detection** — the most on-point risk for agent PRs (Huang
   2026) with no mature tool.
4. **Architecture conformance for C and Shell** — absent.
5. **Shell complexity/duplication tooling** — essentially nonexistent.
6. **Deterministic SOLID checking** — no reliable tool anywhere.

## Unverified leads (do not cite without checking)

- Roy, Cordy & Koschke, "Comparison and evaluation of code clone detection
  techniques and tools" (SCP 2009, DOI 10.1016/j.scico.2009.02.007) — title
  verified, abstract not retrievable.
- Bellon et al., "Comparison and Evaluation of Clone Detection Tools" (TSE
  2007, DOI 10.1109/TSE.2007.70725) — abstract truncated before the numeric
  comparison.
- Kapser & Godfrey, "Cloning considered harmful considered harmful" (EMSE 2008,
  DOI 10.1007/s10664-008-9076-6) — abstract retrieved by the research agent:
  "as many as 71% of the clones could be considered to have a positive impact on
  the maintainability"; verify before citing.
- de Silva & Balasubramaniam, "Controlling software architecture erosion"
  (JSS 2012) — title verified only.
- Gnoyke et al., "Evolution patterns of software-architecture smells" (JSS
  2024, DOI 10.1016/j.jss.2024.112170) — 485 releases, 14 systems; cyclic
  dependencies grow complex. Promote if an architecture-drift source is needed.
- Hatton, "Reexamining the fault density component size connection" (IEEE
  Software 1997) — medium-sized components most reliable; relevant to file-size
  limits.
- Li, Avgeriou & Liang, "A systematic mapping study on technical debt" (JSS
  2015) — 94 studies, 10 TD types, 29 tools; notes the term is used ambiguously.
- Kitchenham "What's up with software metrics?" (JSS 2010), Boucher & Badri
  threshold comparison (IST 2018), Lavazza cognitive-complexity evaluation
  (JSS 2023) — titles verified, abstracts not retrieved; check before citing any
  threshold claim.
- No peer-reviewed study of copy-paste defect outcomes in LLM-generated code
  beyond Huang 2026 / Velasco 2024 — treat as an open gap.
