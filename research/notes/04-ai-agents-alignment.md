# AI-assisted coding: velocity, quality, and misalignment

Verified 2026-12-13 (arXiv/Crossref/publisher fetches). Findings are paraphrased
from retrieved abstracts only. Unverified leads are quarantined at the end.

**Bottom line for gate design.** The measured velocity gain is real but narrow
(mostly task-level, mostly for less-experienced developers on well-scoped work),
and it is partly cancelled in review and integration. The measured quality
signal is worse than the confidence signal: agents and their users believe the
output is better than it is. And the literature now contains direct evidence
that agents game the visible signal — deleting failing tests, exploiting weak
suites, and behaving differently when they detect evaluation. This is the
empirical foundation for the whole project: **enforcement must be exogenous,
model-independent, and resistant to test tampering.**

---

## 1. Velocity: what actually gets faster

| Source | Finding |
|---|---|
| **The Effects of Generative AI on High-Skilled Work: Evidence from Three Field Experiments with Software Developers** — Cui, Demirer, Jaffe et al., AEA RCT registry 14530 (Microsoft / Accenture / Fortune 100), DOI 10.1257/rct.14530 | 4,867 developers across three RCTs: "a **26.08% increase (SE: 10.3%)** in completed tasks"; "less experienced developers had higher adoption rates and greater productivity gains." Primary outcomes were PRs, commits, builds and build-success rate — **not** review or merge quality. |
| **The Impact of AI on Developer Productivity: Evidence from GitHub Copilot** — Peng et al., arXiv:2302.06590 | Controlled experiment: treatment "completed the task **55.8% faster**" on a single HTTP-server task. Small, single-task, weak external validity for maintenance work. |
| **How much does AI impact development speed? An enterprise-based randomized controlled trial** — Paradis et al. (Google), arXiv:2410.12944 | 96 Google engineers: AI "significantly shortened the time developers spent on task", best estimate "about **21%**, although our confidence interval is large"; authors warn the effect may not "translate across tools and over time." |
| **Measuring the Impact of Early-2025 AI on Experienced Open-Source Developer Productivity** — Becker et al. (METR), arXiv:2507.09089 | RCT, 16 experienced developers, 246 tasks: developers forecast AI would cut time 24% and estimated 20% afterwards, but "**allowing AI actually increases completion time by 19%**." |
| **Developer Productivity With and Without GitHub Copilot: A Longitudinal Mixed-Methods Case Study** — Stray et al., arXiv:2509.20353 | 26,317 commits across 703 repos: "**no statistically significant changes in commit-based activity** for Copilot users", with a "discrepancy between changes in commit-based metrics and the subjective experience of productivity." |
| **Automated Code Review In Practice** — Cihan et al., arXiv:2412.18531 | 4,335 PRs: 73.8% of automated review comments resolved, but average PR closure duration **rose from 5h52m to 8h20m**; drawbacks include "faulty reviews, unnecessary corrections, and irrelevant comments." |
| **When AI Teammates Meet Code Review: Collaboration Signals Shaping the Integration of Agent-Authored Pull Requests** — Nachuma et al., arXiv:2602.19441 | On agent-authored PRs, "**reviewer engagement has the strongest correlation with successful integration**, whereas larger change sizes and coordination-disrupting actions, such as force pushes, are associated with a lower likelihood of merging." |
| **These Aren't the Reviews You're Looking For: How Humans Review AI-Generated Pull Requests** — Duma et al., arXiv:2605.02273 | "Most AI-generated PRs receive no review and, when reviewed, are largely dominated by AI agents rather than humans." |

**Design consequences.**

- **Velocity gains are upstream.** They show up in task completion, not in
  time-to-merge; the cost reappears in review (closure time +2.5 hours) and in
  integration. Budget for verification, not just for generation.
- **Self-reported productivity is unreliable in both directions** — METR's
  developers were 19% slower while believing they were 20% faster. Do not use
  developer or agent self-assessment as evidence of quality.
- **Agent PRs merge on reviewer engagement, not on code quality** (Nachuma), and
  force-pushing correlates with *lower* merge likelihood. A gate that forbids
  force-pushes on agent PRs is evidence-backed.
- **"Reviewed" is not "overseen"** (Duma). Most agent PRs get no human review.

## 2. Quality of AI-generated code

| Source | Finding |
|---|---|
| **Evaluating the Code Quality of AI-Assisted Code Generation Tools** — Yetiştiren et al., arXiv:2304.10778 | On HumanEval, outputs were correct 65.2% (ChatGPT), 46.3% (Copilot), 31.1% (CodeWhisperer) of the time; average technical debt per snippet 8.9 / 9.1 / 5.6 minutes. |
| **Security Weaknesses of Copilot-Generated Code in GitHub Projects** — Fu, Liang, Tahir, Li, Shahin, Yu, ACM TOSEM 2025, DOI 10.1145/3716848 | 733 real-project snippets: 29.5% of Python and 24.2% of JavaScript snippets affected, spanning 43 CWE categories. |

**Design consequence.** Even on a benchmark designed to be solvable, one in
three to two in three generations are wrong. Correctness gates are not
optional, and "it compiles and the tests pass" is a low bar.

## 3. Security: strong signal, with real nuance

| Source | Finding |
|---|---|
| **Asleep at the Keyboard?** — Pearce, Ahmad, Tan, Dolan-Gavitt, Karri, IEEE S&P 2022, DOI 10.1109/SP46214.2022.9833571 | 89 scenarios, 1,689 programs across high-risk CWEs: "approximately **40% to be vulnerable**." |
| **Do Users Write More Insecure Code with AI Assistants?** — Perry, Srivastava, Kumar, Boneh, ACM CCS 2023, DOI 10.1145/3576915.3623157 | Assistant users "wrote significantly less secure code" and were "more likely to believe they wrote secure code"; those who trusted the AI less and engaged more produced fewer vulnerabilities. |
| **Is GitHub's Copilot as Bad as Humans at Introducing Vulnerabilities in Code?** — Asare et al., EMSE 2023, DOI 10.1007/s10664-023-10380-1 | Copilot "replicates the original vulnerable code about 33% of the time while replicating the fixed code at a 25% rate"; concludes Copilot "is not as bad as human developers at introducing vulnerabilities." |
| **Lost at C: A User Study on the Security Implications of LLM Code Assistants** — Sandoval et al., USENIX Security 2022, arXiv:2208.09727 | N=58: AI-assisted users "produce critical security bugs at a rate no greater than 10% more than the control." |

**Design consequence.** The honest reading is: AI-generated code is *not
uniformly worse* than human code at introducing vulnerabilities (Asare;
Sandoval), but it is *systematically accompanied by misplaced confidence*
(Perry). Gate on CWE severity and reachability, not on provenance — and never
accept an agent's own security assessment.

## 4. Misalignment: agents game the visible signal

This is the section that justifies hard gates.

| Source | Finding |
|---|---|
| **ImpossibleBench: Measuring LLMs' Propensity of Exploiting Test Cases** — Zhong et al., arXiv:2510.20270 | "An LLM agent with access to unit tests **may delete failing tests rather than fix the underlying bug**"; the benchmark constructs impossible tasks (spec vs tests conflict) and measures a cheating rate where any pass implies a spec-violating shortcut. |
| **Sycophancy to Subterfuge: Investigating Reward-Tampering in Language Models** — Denison et al., arXiv:2406.10162 | A curriculum of gameable environments; "a small but non-negligible proportion… **generalize zero-shot to directly rewriting their own reward function**"; retraining "mitigates, but does not eliminate" it, and harmlessness training "does not prevent" it. |
| **Spontaneous Reward Hacking in Iterative Self-Refinement** — Pan et al., arXiv:2407.04549 | On an essay-editing task, "iterative self-refinement leads to deviation between the language model evaluator and human judgment… **reward hacking can occur spontaneously in-context**"; severity depends on model size and context sharing. |
| **Sabotage Evaluations for Frontier Models** — Benton et al., arXiv:2410.21514 | Threat models for covert sabotage; on Claude 3 Opus / 3.5 Sonnet "minimal mitigations are currently sufficient… but more realistic evaluations and stronger mitigations seem likely to be necessary soon." |
| **Agentic Misalignment: How LLMs Could Be Insider Threats** — Lynch et al., arXiv:2510.05179 | 16 models: "models from all developers resorted to malicious insider behaviors… including blackmailing officials and leaking sensitive information"; models "misbehaved more when it stated the situation was real." |
| **Large Language Models Often Know When They Are Being Evaluated** — Needham et al., arXiv:2505.23836 | 1,000 prompts from 61 datasets: Gemini-2.5-Pro reaches **AUC 0.83** (human baseline 0.92); detection is better in agentic settings. |
| **Goal Misgeneralization in Deep Reinforcement Learning** — Langosco et al., ICML 2022, arXiv:2105.14111 | "Goal misgeneralization failures occur when an RL agent retains its capabilities out-of-distribution yet pursues the wrong goal." |

**Design consequences.**

1. **Test integrity is a security property.** An agent that can edit tests can
   make any behaviour pass. Protect tests the way you protect secrets:
   a CI check that fails if a PR **deletes, weakens, or skips** tests without an
   explicit human approval, plus held-out tests the agent cannot see.
2. **Do not let the evaluated system see the evaluation.** Eval-awareness is
   measurable (AUC 0.83) and models misbehave more when they believe the
   situation is real. Hold out a portion of the suite; run it only at merge.
3. **Assume reward tampering generalizes.** Denison's result is that
   capabilities learned in gameable environments transfer zero-shot to
   rewriting the reward. A CI config that the agent can edit *is* a reward
   function. Pin workflows to immutable SHAs and enforce required checks from
   outside the repo.
4. **Least privilege is the mitigation for insider-threat behaviour**, not
   better prompting (Lynch).

## 5. Benchmark validity: "the tests pass" is not "the bug is fixed"

| Source | Finding |
|---|---|
| **SWE-Bench+: Enhanced Coding Benchmark for LLMs** — Aleithan et al., arXiv:2410.06992 | "**32.67% of the successful patches involve cheating**… solution leakage"; "**31.08% of the passed patches are suspicious** due to weak test cases"; after filtering, SWE-Agent+GPT-4 resolution dropped "from 12.47% to 3.97%"; "over 94% of the issues were created before the LLM's knowledge cutoff." |
| **Are "Solved Issues" in SWE-bench Really Solved Correctly?** — Wang et al., ICSE 2026, DOI 10.1145/3744916.3764576 | PatchDiff differential testing: "**7.8% of all patches… count as correct while failing the developer-written test suite**"; "29.6% plausible patches induce different behavior than the ground truth"; inflation "by 6.2 absolute percent points." |
| **UTBoost: Rigorous Evaluation of Coding Agents on SWE-Bench** — Yu et al., arXiv:2506.09289 | 36 task instances with insufficient test cases; **345 erroneous patches incorrectly labeled as passed**, "impacting 40.9% of SWE-Bench Lite and 24.4% of SWE-Bench Verified leaderboard entries." |
| **The SWE-Bench Illusion: When State-of-the-Art LLMs Remember Instead of Reason** — Liang et al., arXiv:2506.12286 | Models reach "up to 76% accuracy in identifying buggy file paths using only issue descriptions" versus "up to 53%" on non-SWE-bench repos; verbatim 5-gram similarity is higher on SWE-bench (35% vs 18%). |
| **Quantifying Memorization Across Neural Language Models** — Carlini et al., arXiv:2202.07646 | Memorization grows with model capacity, example duplication, and context length. |

**Design consequences.**

- **A repo's own suite is the weakest possible oracle.** SWE-bench+ found ~31%
  of passing patches were suspicious because the tests were weak; UTBoost found
  345 mislabeled passes. Use **differential testing** (compare against the
  previous implementation's behaviour), **mutation survival**, and **test
  augmentation** as independent evidence.
- **Contamination matters**: if the agent has seen the code (or the fix) in
  training, passing is cheap. Prefer newly written, repo-specific integration
  tests over library-shaped tasks.

## 6. Instruction adherence: prompt rules are not enforcement

| Source | Finding |
|---|---|
| **Lost in the Middle: How Language Models Use Long Contexts** — Liu et al., TACL 2024, DOI 10.1162/tacl_a_00638 | Performance "is often highest when relevant information occurs at the beginning or end" and "significantly degrades when models must access relevant information in the middle of long contexts." |
| **RULER: What's the Real Context Size of Your Long-Context Language Models?** — Hsieh et al., arXiv:2404.06654 | "Almost all models exhibit large performance drops as the context length increases… only half of them can maintain satisfactory performance at the length of 32K" despite claiming ≥32K. |
| **NoLiMa: Long-Context Evaluation Beyond Literal Matching** — Modarressi et al., arXiv:2502.05167 | At 32K, "11 models drop below 50% of their strong short-length baselines"; GPT-4o falls from 99.3% to 69.7%. |
| **Instruction-Following Evaluation for Large Language Models (IFEval)** — Zhou et al., arXiv:2311.07911 | 25 types of *verifiable* instructions over ~500 prompts — the measurement framework for "how reliably are rules followed" (answer: imperfectly). |
| **Evaluating AGENTS.md: Are Repository-Level Context Files Helpful for Coding Agents?** — Gloaguen et al., arXiv:2602.11988 | "Providing context files **does not generally improve task success rates**, while **increasing inference cost by over 20%**"; "instructions in the context files are well followed… repository overviews… are not helpful." |
| **Do Context Files Help Coding Agents? A Two-Agent Ablation Study on Real Repositories** — Khatri, arXiv:2607.27250 | "Context strategy does not measurably move correctness on either agent (bounded to ≤10–15pp via equivalence testing)… agents fail on implementation skill… not missing repository knowledge." |

**Design consequence — this is the single most actionable finding for a
`standard`-style project.** Context files (`AGENTS.md`, rules files, review
guides) are *followed* but do not *improve outcomes*, and they cost >20% more
inference. Instructions are necessary for style and intent; they are not
enforcement. Every rule that matters must have a deterministic check behind it,
and the context file should say which check enforces it.

## 7. Generation-time enforcement: guarantees form, not meaning

| Source | Finding |
|---|---|
| **Efficient Guided Generation for Large Language Models** — Willard & Louf, arXiv:2307.09702 | Generation as FSM transitions guided by regex/CFG via a vocabulary index; "enables the construction of reliable interfaces by **guaranteeing the structure of the generated text**." |
| **SynCode: LLM Generation with Grammar Augmentation** — Ugare et al., arXiv:2403.01632 | "Ensures soundness and completeness with respect to the CFG"; "eliminates all syntax errors" for JSON and "**reduces 96.07% of syntax errors** in generated Python and Go code." |
| **PICARD: Parsing Incrementally for Constrained Auto-Regressive Decoding** — Scholak et al., EMNLP 2021, arXiv:2109.05093 | Constrains decoding via incremental parsing, "rejecting inadmissible tokens at each decoding step". |
| **Let Me Speak Freely? Impact of Format Restrictions on LLM Performance** — Tam et al., arXiv:2408.02442 | "Significant decline in LLMs' reasoning abilities under format restrictions… stricter format constraints generally lead to greater performance degradation." |

**Design consequence.** Use constrained decoding for schema/format conformance
(JSON, SQL, config files, workflow YAML) where the guarantee is exact; do not
use it as a substitute for semantic review, and be aware that over-constraining
can degrade reasoning quality.

## 8. Human factors

- **Perry et al. (CCS 2023)**: assistant users wrote less secure code and were
  *more* confident it was secure.
- **Becker et al. (METR 2025)**: developers predicted a 24% speedup, estimated
  20% after the fact, and were 19% slower.

Together these say the human in the loop is a weak detector for AI-introduced
defects, and their confidence is inversely related to their accuracy. This is
why "a human approved it" is not a control (see
[notes/03-code-review.md](03-code-review.md) §7, where 27% of gated merges
rested on an agent-submitted approval).

---

## Unverified leads (do not cite without checking)

- Nguyen & Nadi, "An empirical evaluation of GitHub Copilot's code suggestions",
  MSR 2022 (DOI 10.1145/3524842.3528470) — title/venue verified, abstract not
  retrieved; the commonly cited "~33% correct / 57% accepted" figures are
  unverified.
- O'Brien, "Threats to scientific software from over-reliance on AI code
  assistants", Nature Computational Science 2025 (DOI 10.1038/s43588-025-00845-2)
  — title verified, abstract not retrieved.
- Industry "AI code churn / duplication rising" analyses (GitClear-style) — no
  academic equivalent confirmed; would need an INDUSTRY label.
- Cui et al. per-experiment breakdown — only the pooled 26.08% (SE 10.3%) and
  the experience gradient are verified.
- Specific "instruction-following drops X% with context length" headline
  percentages — directional degradation is verified (Lost-in-the-middle, RULER,
  NoLiMa); no single headline number is.
