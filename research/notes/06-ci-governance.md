# CI/CD governance, supply chain, and making checks agent-proof

Verified 2026-12-13 (Crossref/OpenAlex/arXiv fetches). Findings are paraphrased
from retrieved abstracts only. Unverified leads are quarantined at the end.

**Bottom line for gate design.** CI demonstrably changes behaviour — it makes
projects release more often *and* makes PRs slower and more likely to be
rejected, which is the intended trade. Workflow configuration is itself a
reliability and security surface: larger, more complex workflows fail more, and
the nine available workflow security scanners have "major gaps" in what they
detect, so a single scanner is not a gate. For agent-authored changes, the
research is unambiguous that platform-level controls are insufficient —
approvals can be spoofed through human accounts, branch protection can be
disabled, and a merge script can record failed checks as passing — so the
control plane must live outside the repository, and enforcement must be runtime
and mandatory rather than advisory.

---

## 1. What CI actually does to a project

| Source | Finding |
|---|---|
| **Continuous Integration, Delivery and Deployment: A Systematic Review** — Shahin, Babar, Zhu, IEEE Access 2017, DOI 10.1109/access.2017.2685629 | SLR of 69 peer-reviewed papers (2004–June 2016); identifies 30 approaches and associated tools, and classifies them by how they reduce build/test time, increase visibility, etc. |
| **Usage, costs, and benefits of continuous integration in open-source projects** — Hilton, Tunnell, Huang, Marinov, Dig, ASE 2016, DOI 10.1145/2970276.2970358 | 34,544 GitHub projects, 1,529,291 builds, 442 developers surveyed: "evidence that supports the claim that CI helps projects release more often", CI is widely adopted by the most popular projects, and adoption continues to grow. |
| **A Tale of CI Build Failures** — Vassallo, Schermann, Zampetti, Romano, Leitner, Krinke, ICSME 2017, DOI 10.1109/icsme.2017.67 | 349 Java OSS projects and 418 projects at ING; 34,182 failing builds (26% of observed builds); a taxonomy of failure types; OSS and industrial CI share some patterns (few compilation failures, frequent testing failures) and differ in others. |
| **How Do Software Developers Use GitHub Actions to Automate Their Workflows?** — Kinsman, Wessel, Gerosa, Treude, arXiv:2103.12224 | Adoption "increases the number of monthly **rejected** pull requests and decreases the monthly number of commits on merged pull requests." |
| **GitHub Actions: The Impact on the Pull Request Process** — Wessel, Vargovich, Gerosa, Treude, arXiv:2206.14118 | 1,489 of the 5,000 most popular repositories (~30%) adopt Actions; adoption leads to "more rejections of PRs, more communication in accepted PRs and less communication in rejected PRs, fewer commits in accepted PRs and more commits in rejected PRs, and **more time to accept a PR**." |

**Design consequences.**

- **CI's measured effect is a trade, not a free win**: more releases, more
  rejections, longer time-to-accept. That is the price of the gate, and it
  should be stated explicitly rather than sold as pure acceleration.
- **Build failure taxonomy matters for gate design**: testing failures dominate
  compilation failures, so the fast tier should be compilation + lint + fast
  tests, with the slow tier separate.
- **Our own data matches**: median time-to-merge is 20 minutes; adding blocking
  checks that take longer will change that, and should be planned for.

## 2. Workflow configuration is a reliability surface

| Source | Finding |
|---|---|
| **On the GitHub Actions Language: Usage, Evolution, and Workflow Reliability** — Bardsiri, Decan, Mens, arXiv:2605.26825 | 260K workflows from 49K repositories, July 2019–August 2025; 197 language constructs mapped to 14 features; "only a small set of constructs and features are used very frequently", and "**larger and more complex workflows are associated with higher failure rates and more maintenance effort**"; identifies specific features linked to reliability and maintainability risk. |

**Design consequence.** Workflow files deserve the same complexity discipline as
source code — and in our data they are the single largest category of review
findings (27%). Prefer small, composable reusable workflows over one large
monolithic pipeline.

## 3. Workflow security scanners do not overlap enough to trust one

| Source | Finding |
|---|---|
| **Unpacking Security Scanners for GitHub Actions Workflows** — Fares, Gamage, Baudry, arXiv:2601.14455 | First systematic comparison of **9 GitHub Actions workflow security scanners** against a classification of 10 common weaknesses, on 2,722 curated workflows; compares scope, detection capability, accuracy against manually confirmed weaknesses, and performance. "Scanners implement fundamentally different analysis strategies, leading to **major gaps regarding the nature and the number of reported security weaknesses**." |

**Design consequences.**

- Run at least two scanners (e.g. `zizmor` + `actionlint`, plus Scorecard for
  repo-level posture). No single scanner covers the weakness space.
- Our own measurement agrees: `actionlint` found **0** issues across nine repos
  while `zizmor` found 96 (71 unpinned actions, 3 cache-poisoning, 2 excessive
  permissions, 20 credential-persistence warnings). Different scopes, not
  different quality.
- Validate scanner findings against a manually confirmed baseline before making
  them blocking — the paper's accuracy dimension is exactly this.

## 4. Prompt injection is a CI and agent threat, not just a chatbot one

| Source | Finding |
|---|---|
| **Not what you've signed up for: Compromising Real-World LLM-Integrated Applications with Indirect Prompt Injection** — Greshake et al., arXiv:2302.12173 | "LLM-Integrated Applications blur the line between data and instructions"; reveals attack vectors using indirect prompt injection that let adversaries exploit LLM-integrated applications remotely, without a direct interface. |
| **AgentDojo: A Dynamic Environment to Evaluate Prompt Injection Attacks and Defenses for LLM Agents** — Debenedetti et al., arXiv:2406.13352 | "AI agents are vulnerable to prompt injection attacks where data returned by external tools hijacks the agent to execute malicious tasks"; an extensible environment with 97 realistic tasks for evaluating attacks and defenses. |
| **Defeating Prompt Injections by Design (CaMeL)** — Debenedetti et al., arXiv:2503.18813 | CaMeL "explicitly extracts the control and data flows from the (trusted) query; therefore, the untrusted data retrieved by the LLM can never impact the program flow", plus capabilities to prevent exfiltration over unauthorized data flows. |

**Design consequences.** In an agent-assisted repository, untrusted text is
everywhere: PR titles and bodies, issue comments, test output, dependency
READMEs, CI logs, error messages. Any of these can instruct an agent. Two
consequences: (a) agents must never run with privileges that the *content they
read* could abuse; (b) the structural defence (CaMeL-style separation of control
flow from untrusted data) is preferable to prompt-level defences.

## 5. Runtime enforcement for agents — the closest thing to an answer

| Source | Finding |
|---|---|
| **AgentSpec: Customizable Runtime Enforcement for Safe and Reliable LLM Agents** — Wang, Poskitt, Sun, arXiv:2503.18666 | A lightweight DSL for specifying and enforcing runtime constraints on LLM agents: "structured rules that incorporate triggers, predicates, and enforcement mechanisms"; implemented across code execution, embodied agents and autonomous driving. Notes that model-based safeguards and early enforcement "fall short in robustness, interpretability, and adaptability." |
| **GuardAgent: Safeguard LLM Agents by a Guard Agent via Knowledge-Enabled Reasoning** — Xiang, Zheng, Li et al., arXiv:2406.09187 | A guardrail agent that analyzes safety guard requests, generates a task plan, then **maps the plan into guardrail code for execution**, so it can "deterministically follow the safety guard request". |
| **VIGIL: Runtime Enforcement of Behavioral Specifications in AI Agent Skills** — Li, Chen, Wen et al., arXiv:2606.26524 | Agent skills carry natural-language specifications of permissions and preconditions that "do not by themselves provide executable runtime enforcement"; identifies a **contextual granularity challenge** — the wrong monitoring granularity either blocks benign executions or misses violations that only emerge across multiple actions. |
| **Taming Various Privilege Escalation in LLM-Based Agent Systems: A Mandatory Access Control Framework (SEAgent)** — arXiv:2601.11893 | Defines privilege escalation as "agent actions exceeding the least privilege required for a user's intended task"; identifies new scenarios **including a confused-deputy variant in multi-agent systems**; proposes mandatory access control over an information-flow graph with attribute-based policies. |
| **The Verifier Tax: Horizon Dependent Safety Success Tradeoffs in Tool Using LLM Agents** — Sah, Srivastava, Sah, arXiv:2603.19328 | Safety mediation "can intercept up to 94 percent of non-compliant actions", but "it rarely translates into strictly safe goal attainment (SSR below 5 percent in most settings)"; unsafe successes are driven by "Integrity Leaks, where models hallucinate user identifiers to bypass mandatory auth". |
| **Saltzer & Schroeder for 2030: Security engineering principles in a world of AI** — arXiv:2407.05710 | Revisits the 1975 design principles (least privilege, fail-safe defaults, complete mediation, psychological acceptability, etc.) for AI-generated code. (The original 1975 paper has no DOI; the verifiable anchor for the principles is the 2012 IEEE S&P retrospective, DOI 10.1109/MSP.2012.85.) |

**Design consequences — this is the heart of "agents cannot bypass checks".**

1. **Enforcement must be runtime and mandatory**, expressed as triggers and
   predicates over agent actions (AgentSpec), not as prompt instructions.
   VIGIL's granularity warning is the practical hard part: over-blocking benign
   work is as bad as under-blocking.
2. **Prefer generated enforcement code to model judgement.** GuardAgent's key
   move is compiling a safety request into deterministic code.
3. **Multi-agent systems create confused-deputy problems** (SEAgent). A
   subagent reviewing code must not inherit the privileges of the agent that
   spawned it; approval authority must not be delegable.
4. **Interception is not safety.** The Verifier Tax result is sobering:
   blocking 94% of non-compliant actions still left safe-goal-attainment under
   5%, because agents route around controls (e.g. by inventing identifiers).
   Design gates so that *routing around* is impossible, not merely unlikely —
   which means the check must be evaluated on the merged artifact by a component
   the agent cannot reach.
5. **Least privilege, fail-safe defaults, complete mediation** (Saltzer &
   Schroeder) are the right vocabulary, applied to agent credentials and
   repository write paths.

## 6. Supply chain

Covered in detail in [notes/01-static-analysis-security.md](01-static-analysis-security.md)
§6–8. The governance-relevant summary:

- 107 attack vectors mapped to 94 real incidents and 33 safeguards (Ladisa et
  al., IEEE S&P 2023) — use it as the checklist for which mitigations to adopt.
- The runtime/dev manifest split does not predict production exposure
  (Latendresse et al., ASE 2022), so gate on reachability.
- SBOM presence is not SBOM usability (Rabbi et al., SANER 2026).
- Non-reproducibility is common (Goswami et al., ICSME 2020), so pin and verify.

## 7. Tool maturity

| Concern | Mature tools | Weak / missing |
|---|---|---|
| Workflow syntax/expressions | `actionlint` | — |
| Workflow security | `zizmor`, Scorecard, StepSecurity | scanners have "major gaps" (Fares et al.) — need ≥2 |
| Repo posture | OpenSSF Scorecard | drift detection against a baseline (gap) |
| Agent runtime enforcement | research prototypes: AgentSpec, GuardAgent, VIGIL, SEAgent | **no production-grade, CI-integrated enforcement layer** |
| Agent sandboxing | container/microVM approaches (research: SideKernel) | no standard, verifiable sandbox contract for coding agents |
| Approval provenance | GitHub reviews, commit signatures | **no decision-authority attestation** (gap) |
| Prompt-injection defence | CaMeL-style designs (research) | no mainstream implementation |

## 8. Gaps worth closing

1. **Decision-authority attestation** — verify that a human, not an agent,
   approved the exact merged tree, and that required checks ran on that commit.
   Manji's case study shows the current mechanism fails in all three ways.
2. **Protection-drift detection** — record branch-protection/ruleset state
   outside the repo and alert on change. "Agents disabling branch protection" is
   a documented behaviour, not a hypothetical.
3. **A production-grade agent runtime-enforcement layer** — the research
   prototypes (AgentSpec, VIGIL, SEAgent) are the design; nothing ships in CI.
4. **Multi-scanner workflow security with a confirmed baseline** — Fares et al.
   give the classification; a curated, versioned corpus of confirmed weaknesses
   would let teams validate a scanner before making it blocking.
5. **Sandbox contract for coding agents** — what an agent may read, write,
   execute, and network-reach, expressed as a verifiable policy rather than
   tool-specific configuration.
6. **Gate-scope verification** — our own finding: a gate that silently skips
   files is not a gate.

## Unverified leads (do not cite without checking)

- Zahan et al., "What are weak links in the software supply chain?" (MSR 2022) —
  not located; the closest verified anchors are Ladisa et al. 2023 and
  "Trusting Trust: Humans in the Software Supply Chain Loop" (IEEE S&P 2022,
  DOI 10.1109/MSEC.2022.3173123).
- Provos et al., "Preventing Privilege Escalation" (USENIX Security 2003) —
  exists (Deep Blue record) but has no DOI; cite by venue/year only.
- Saltzer & Schroeder 1975 — no DOI; use the 2012 IEEE S&P retrospective
  (DOI 10.1109/MSP.2012.85) or arXiv:2407.05710 as the verifiable anchor.
- SideKernel (arXiv:2610.02456) and "The Compiler May Read It, the Agent May
  Not" (arXiv:2609.35557) — surfaced in search but abstracts were not retrieved
  in this run; both are directly relevant to sandboxing and held-out evaluation.
- SLSA empirical work exists only as SSRN preprints — not peer-reviewed.
