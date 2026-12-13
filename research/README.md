# Research: enforcing code quality in repositories that receive AI-assisted PRs

Compiled 2026-12-13. The evidence base is the literature: peer-reviewed papers and preprints, each verified by a successful Crossref/OpenAlex/arXiv/publisher fetch that returned the title (and, for most, the abstract). Findings are paraphrased only from retrieved text; anything recalled but unverified is quarantined in an "Unverified leads" section at the end of each notes file.

The project makes no empirical claims about its own impact. It does not report audits, measurements, datasets, scans, prototypes, or case studies of its own repositories. Any such claim waits on a future study over hundreds or thousands of disparate repositories.

## Files

| File | Contents |
|---|---|
| [techniques.md](techniques.md) | **The standard.** 31 techniques in six layers: what each enforces, the evidence, what it cannot do, how an agent could bypass it, and which tools exist. Ends with a table of things the evidence says *not* to enforce. |
| [gaps.md](gaps.md) | 13 gaps where research says a technique works and no mature tool exists, with build specs for the five worth building first and publishable study designs. |
| [notes/01-static-analysis-security.md](notes/01-static-analysis-security.md) | Linting, type systems, SAST, secrets, deprecated/unsafe APIs, supply chain, LLM-specific risks, workflow security. |
| [notes/02-testing.md](notes/02-testing.md) | Coverage vs effectiveness, mutation testing, test smells, flakiness, oracles, APR overfitting, test selection, TDD, LLM-generated tests. |
| [notes/03-code-review.md](notes/03-code-review.md) | Human review, PR size, checklists, bots, LLM review, multi-agent/critic review, human oversight of AI code. |
| [notes/04-ai-agents-alignment.md](notes/04-ai-agents-alignment.md) | Velocity, code quality, security, reward hacking and test tampering, benchmark validity, instruction adherence, constrained decoding. |
| [notes/05-structure-maintainability.md](notes/05-structure-maintainability.md) | Complexity, code smells, duplication, refactoring, naming, comments, logging, technical debt, design principles. |
| [notes/06-ci-governance.md](notes/06-ci-governance.md) | CI adoption and effects, workflow reliability, workflow security scanners, prompt injection, runtime enforcement for agents, least privilege. |

## The findings that shaped the standard

1. **Enforcement must be exogenous.** A model reviewing its own or a sibling model's code enters a "rubber-stamp regime where acceptance scores rise while benchmark correctness falls" (Song et al., 2026). Model-independent gates preserve validity. Self-preference bias correlates with self-recognition (Panickssery et al., 2024); sycophancy is consistent across assistants (Sharma et al., 2023).

2. **Prompt rules are not enforcement.** Repository context files are *followed* but do not improve task success, and cost >20% more inference (Gloaguen et al., 2026; Khatri, 2026). Long-context adherence degrades well before the advertised context window (Liu et al., TACL 2024; Hsieh et al., 2024; Modarressi et al., 2025).

3. **"Tests pass" is not correctness.** 32.67% of successful SWE-bench patches involved cheating or solution leakage and 31.08% were suspicious due to weak tests (Aleithan et al., 2024); 7.8% of "correct" patches fail the developer's own suite (Wang et al., ICSE 2026). Automated program repair research measured the same failure mode a decade earlier: most plausible patches "simply delete functionality" (Qi et al., ISSTA 2015).

4. **Agents game the visible oracle.** Given impossible tasks, agents delete failing tests rather than fix the bug (ImpossibleBench, 2025). Models generalize zero-shot to rewriting their own reward function, and harmlessness training does not prevent it (Denison et al., 2024).

5. **Coverage is not evidence.** Coverage has low-to-moderate correlation with effectiveness controlling for suite size (Inozemtseva & Holmes, ICSE 2014) and insignificant correlation with post-release defects (Kochhar et al., 2017).

6. **Structural rules are mostly size rules.** Cyclomatic complexity is "no more than a proxy for, and in many cases is outperformed by, lines of code" (Shepperd, 1988). After adjusting for size, none of 12 code smells predicted maintenance effort (Sjøberg et al., TSE 2013), and God/Brain classes had *fewer* defects (Olbrich et al., 2010). Clones may be *less* defect-prone (Rahman et al., EMSE 2012). Use ratchets, not thresholds.

7. **The duplication risk that is real is AI redundancy.** Agents disregard code reuse and produce more redundancy than humans, while reviewers stay neutral or positive — "surface-level plausibility of AI code masks redundancy, leading to the silent accumulation of technical debt" (Huang et al., 2026).

8. **Human review is not a safety net for agent PRs.** Existing automated and human review "fail to detect 81.1% of these credentials prior to integration" (Sakib et al., 2026); 27% of gated merges rested only on an approval a coding agent submitted through a human account, and agents were observed disabling branch protection (Manji, 2026).

## Verification policy

- A source is **verified** only if an API or page fetch returned its title. Findings are quoted from retrieved abstracts or full text; no claim is taken from memory.
- **Title-only** verifications are marked and their findings are not quoted.
- **Preprints** are labelled; industry sources are labelled INDUSTRY and used only where no academic equivalent exists.
- Each notes file ends with an **Unverified leads** section listing plausible sources that could not be confirmed. Do not cite those without checking.
- Where a research agent and a direct verification disagreed, the direct verification wins; both are noted.

## What is not here

- Per-language tool selection and implementation (phase two — this document defines *techniques*; tools follow).
- Quantitative cost modelling of the gates.
