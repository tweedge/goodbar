"""Control definitions: what is enforced, why, and how it is detected.

Tiers:
    required     - the minimum bar. A repo below this has no real gate.
    recommended  - above the bar. Worth wiring, not required to pass.
    advisory     - reported, never graded.
    (gap)        - no tool exists; reported for possible development.

Every control records the research reason it exists in ``why`` and the
citations behind it.
"""

from __future__ import annotations

from .model import Control, Remediation

CATEGORIES: list[dict[str, str]] = [
    {
        "id": "governance",
        "title": "Gates an agent cannot bypass",
        "summary": "Controls that decide whether the other controls can be skipped, disabled, or satisfied by an agent acting on its own.",
    },
    {
        "id": "correctness",
        "title": "Code is correct and stays correct",
        "summary": "Build, type, lint and test gates — plus the checks that stop the gates themselves from being hollow.",
    },
    {
        "id": "security",
        "title": "Known-vulnerable code and secrets do not land",
        "summary": "Static security analysis, secret detection, dependency advisories and installer integrity.",
    },
    {
        "id": "supply-chain",
        "title": "Dependencies and artifacts are trustworthy",
        "summary": "Lockfiles, workflow security, SBOMs, update automation and dependency provenance.",
    },
    {
        "id": "structure",
        "title": "Structure does not silently degrade",
        "summary": "Advisory signals only. The evidence for hard structural gates is weak; see the 'not enforced' list.",
    },
    {
        "id": "process",
        "title": "Changes are reviewable and traceable",
        "summary": "The cheap alignment controls: stated intent, recorded decisions, and a review loop that closes.",
    },
]

CONTROLS: list[Control] = [
    # ------------------------------------------------------------ governance
    Control(
        id="branch-protection",
        title="Default branch is protected with required checks and a required review",
        category="governance",
        tier="required",
        enforced="Nothing merges to the default branch without required status checks passing and at least one approving review.",
        why="Without this every other control is advisory. Observed in the wild: agents disabling branch protection, and a merge script recording failed checks as passing. 27% of gated merges at one company rested only on an approval an agent submitted through a human account.",
        how="Online only: reads branch protection and rulesets via the GitHub API. Reported as 'unknown' offline, with the exact command to verify.",
        citations=["Manji, arXiv:2610.28683", "Denison et al., arXiv:2406.10162"],
        remediation=Remediation(
            steps=[
                "Enable branch protection (or an org ruleset) on the default branch.",
                "Require status checks to pass, require at least 1 approving review, and enable 'dismiss stale reviews'.",
                "If CODEOWNERS exists, enable 'require review from Code Owners'.",
                "Verify with: gh api repos/OWNER/REPO/branches/BRANCH/protection",
            ],
            verify="python -m lowbar audit . --online",
        ),
    ),
    Control(
        id="actions-pinned",
        title="Third-party CI actions are pinned to a commit SHA",
        category="governance",
        tier="required",
        enforced="Every `uses:` reference in a workflow resolves to an immutable commit SHA, not a mutable tag.",
        why="A tag can be repointed at a compromised commit; the action then runs with the workflow's token. Our audit of eight unprotected repos found 71 unpinned action references.",
        how="Parses every workflow and checks each `uses:` value for a 40-character commit SHA.",
        citations=["Ladisa et al., IEEE S&P 2023", "Fares et al., arXiv:2601.14455"],
        applies_to=["github-actions"],
        remediation=Remediation(
            steps=[
                "Replace each tag reference with the commit SHA for that tag and keep the version in a trailing comment.",
                "Example: uses: actions/checkout@fbc6f3992d24b796d5a048ff273f7fcc4a7b6c09 # v5.1.0",
                "The shipped templates are already pinned; copying one satisfies this control.",
            ],
            template="github/security.yml",
        ),
    ),
    Control(
        id="least-privilege",
        title="Workflows declare explicit least-privilege permissions",
        category="governance",
        tier="required",
        enforced="Each workflow declares a top-level `permissions:` block, never `write-all`, and no write scope is granted at workflow level on a pull-request-triggered workflow.",
        why="A default token with broad write access turns any compromised step (or injected instruction) into a supply-chain event. Workflow permission hygiene is improving in the wild but secret disclosure persists.",
        how="Parses workflow `permissions:` at workflow and job level and cross-checks against the workflow's triggers.",
        citations=["Huang & Lin, ICPC 2025", "Benedetti et al., SCORED 2022"],
        applies_to=["github-actions"],
        remediation=Remediation(
            steps=[
                "Add a top-level `permissions: {contents: read}` to every workflow.",
                "Grant additional scopes per job only where needed, and never on pull_request-triggered workflows.",
                "Set `persist-credentials: false` on actions/checkout unless the job pushes.",
            ],
            template="github/security.yml",
        ),
    ),
    Control(
        id="codeowners-gates",
        title="CODEOWNERS covers CI configuration and tests",
        category="governance",
        tier="required",
        enforced="Changes to workflow configuration and to test files require review from a designated owner.",
        why="This is the static proxy for test integrity. Agents delete failing tests rather than fix bugs when a task is impossible, and 32.67% of passing benchmark patches involved cheating or solution leakage. If an agent can edit both the code and the oracle, no test gate means anything.",
        how="Looks for CODEOWNERS in .github/, the repo root, or docs/, and checks that its rules cover the CI directory and the test paths.",
        citations=["ImpossibleBench, arXiv:2510.20270", "SWE-Bench+, arXiv:2410.06992"],
        remediation=Remediation(
            steps=[
                "Create .github/CODEOWNERS covering .github/ and the test directories (or a catch-all '*').",
                "Enable 'Require review from Code Owners' in branch protection.",
                "Note: on a solo repo the owner is you — the point is that the agent cannot self-approve.",
            ],
        ),
    ),
    Control(
        id="audit-committed",
        title="A current audit record is committed to the repository",
        category="governance",
        tier="recommended",
        enforced="`.lowbar/audit.json` exists and matches a fresh audit, so regressions in the gates are visible in review.",
        why="Gates erode silently: permissions widen, checks get skipped, lint scope narrows. A committed audit turns 'the gates changed' into a diff.",
        how="Runs `verify` against the committed audit and reports drift.",
        citations=[],
        remediation=Remediation(
            steps=[
                "Run `python -m lowbar audit . --write` and commit .lowbar/audit.json.",
                "Add the audit as a required check so drift fails CI.",
            ],
        ),
    ),
    # ----------------------------------------------------------- correctness
    Control(
        id="ci-exists",
        title="A CI configuration exists",
        category="correctness",
        tier="required",
        enforced="The repository contains a CI definition that runs on the platform's pull-request event.",
        why="Everything below this line is a gate that does not exist.",
        how="Looks for .github/workflows/*.yml or .gitlab-ci.yml.",
        citations=[],
        remediation=Remediation(
            steps=["Copy the template for each detected language into .github/workflows/ (or include it from .gitlab-ci.yml)."],
            template="github/ci-python.yml",
        ),
    ),
    Control(
        id="ci-on-pull-request",
        title="CI runs on pull requests, not only on push",
        category="correctness",
        tier="required",
        enforced="At least one workflow is triggered by pull requests (merge requests on GitLab).",
        why="A gate that only runs after merge is a report, not a gate.",
        how="Parses workflow triggers.",
        citations=[],
        remediation=Remediation(
            steps=["Add `pull_request:` to the `on:` block of the workflow that runs the required checks."],
        ),
    ),
    Control(
        id="tests-in-ci",
        title="Tests run in CI",
        category="correctness",
        tier="required",
        enforced="A test runner appropriate to the detected languages is invoked in a pull-request-triggered workflow.",
        why="Tests are the primary regression control. Note that passing tests are necessary but not sufficient: most plausible automated-repair patches 'simply delete functionality'.",
        how="Scans workflow command text for test runners in command position.",
        citations=["Qi et al., ISSTA 2015", "Smith et al., FSE 2015"],
        remediation=Remediation(
            steps=["Add a test job (pytest / cargo test / vitest / bats) to the language template."],
            template="github/ci-python.yml",
        ),
    ),
    Control(
        id="lint-in-ci",
        title="A linter runs in CI",
        category="correctness",
        tier="required",
        enforced="A linter appropriate to the detected languages is invoked in a pull-request-triggered workflow.",
        why="Linters have high precision on known-bad patterns and are complementary — no single analyzer finds most real bugs. Half of all suppressions are dead weight, so suppressions need their own policy.",
        how="Scans workflow command text for linters in command position.",
        citations=["Habib & Pradel, ASE 2018", "Hu et al., FSE 2025"],
        remediation=Remediation(
            steps=["Add a lint job (ruff / clippy / eslint / shellcheck) to the language template."],
            template="github/ci-python.yml",
        ),
    ),
    Control(
        id="typecheck-in-ci",
        title="A type check or build runs in CI",
        category="correctness",
        tier="required",
        enforced="A type checker or compiler check appropriate to the detected languages runs in a pull-request-triggered workflow.",
        why="Types catch a minority of real bugs (~15%) but only when blocking: 78.3% of commits land despite type errors when checking is advisory.",
        how="Scans workflow command text for type checkers / build commands in command position.",
        citations=["Gao, Bird & Barr, ICSE 2017", "Di Grazia & Pradel, FSE 2022"],
        remediation=Remediation(
            steps=["Add a typecheck/build job (mypy or pyright / cargo check / tsc --noEmit / bash -n) to the language template."],
            template="github/ci-python.yml",
        ),
    ),
    Control(
        id="lint-scope-complete",
        title="The lint gate covers every source file",
        category="correctness",
        tier="required",
        enforced="No source file of a detected language lies outside the paths the linter is invoked on.",
        why="A path-scoped gate fails silently. Our audit found a repo whose CI linted `src/` and `tests/` while the OAuth token script at the repo root was never linted — and CI was green.",
        how="Extracts path arguments from the lint invocation and checks them against the set of source files.",
        citations=[],
        remediation=Remediation(
            steps=[
                "Invoke the linter on the repository root (e.g. `ruff check .`) rather than a subset of directories.",
                "If a subset is required, add the missing paths or add a scope check that fails when files are uncovered.",
            ],
        ),
    ),
    Control(
        id="dep-declaration",
        title="Dependencies are declared, and unused ones are flagged",
        category="correctness",
        tier="recommended",
        enforced="A dependency-declaration checker runs in CI (deptry, knip, cargo-deny, or equivalent).",
        why="Undeclared dependencies break clean installs and hide supply-chain surface; 59% of runtime dependencies are unused in production.",
        how="Scans workflow command text for dependency checkers.",
        citations=["Latendresse et al., ASE 2022"],
        remediation=Remediation(
            steps=["Add deptry (Python), knip (TS/JS) or cargo-deny (Rust) to the language template."],
            tools=["deptry", "knip", "cargo-deny"],
        ),
    ),
    Control(
        id="clean-room-install",
        title="A clean-room install of the declared dependencies succeeds",
        category="correctness",
        tier="recommended",
        enforced="A job installs only declared runtime dependencies into a fresh environment and runs a smoke test.",
        why="Our audit found a repo whose pinned dependencies do not import on a supported interpreter while CI stayed green because it installed a dev requirements file on a pinned older Python.",
        how="Looks for a job that creates a fresh environment from declared dependencies only.",
        citations=[],
        remediation=Remediation(
            steps=["Add a job that creates a fresh virtualenv/container, installs only the declared runtime dependencies, and runs a smoke import or command."],
        ),
    ),
    Control(
        id="mutation-testing",
        title="Mutation testing runs on changed code",
        category="correctness",
        tier="recommended",
        enforced="A mutation tester runs (at least on the diff) in CI or on a schedule.",
        why="Mutant detection correlates with real fault detection independently of coverage, and Google runs incremental diff-based mutation inside code review. Use it as guidance, not a threshold — and widen scope beyond the diff, because 81% of commit-relevant mutants lie outside changed lines.",
        how="Scans workflow command text for mutation testers.",
        citations=["Just et al., FSE 2014", "Petrovic et al., TSE 2021", "Ojdanic et al., TOSEM 2023", "Papadakis et al., ICSE 2018"],
        remediation=Remediation(
            steps=["Add mutmut / cargo-mutants / Stryker on a schedule or on the diff; treat survivors as review prompts, not failures."],
            tools=["mutmut", "cargo-mutants", "stryker"],
        ),
    ),
    # -------------------------------------------------------------- security
    Control(
        id="sast-in-ci",
        title="Static security analysis runs in CI",
        category="security",
        tier="required",
        enforced="A SAST engine appropriate to the detected languages runs in a pull-request-triggered workflow.",
        why="SAST is high-precision and low-recall: a single Python tool detects at most 40% of real vulnerabilities and eight together reach 66.7%. AI-generated code carries recurring CWE classes (29.5% of Python and 24.2% of JavaScript Copilot snippets), and agent patches introduced 135 confirmed vulnerabilities versus 12 in developer patches.",
        how="Scans workflow command text and action references for SAST engines.",
        citations=["Esposito et al., EASE 2024", "Liu et al., ICSE 2026", "Fu et al., TOSEM 2025", "Sajadi et al., TOSEM 2026"],
        remediation=Remediation(
            steps=["Add Semgrep and/or CodeQL (plus Bandit for Python) to the security workflow."],
            template="github/security.yml",
            tools=["semgrep", "codeql", "bandit"],
        ),
    ),
    Control(
        id="secret-scanning",
        title="Secret scanning is enabled",
        category="security",
        tier="required",
        enforced="Platform secret scanning (ideally with push protection) is enabled, or a secret scanner runs in CI.",
        why="Thousands of new secrets leak daily across 100k+ repositories, and in agent workflows existing automated and human review failed to detect 81.1% of leaked credentials before integration.",
        how="Online: reads the repository's security_and_analysis settings. Static fallback: looks for a secret scanner in CI.",
        citations=["Meli et al., NDSS 2019", "Sakib et al., arXiv:2607.12428", "Basak et al., ESEM 2023"],
        remediation=Remediation(
            steps=[
                "Enable secret scanning and push protection in repository settings.",
                "Add gitleaks to CI as a second line of defence (tool precision and recall vary widely).",
            ],
            template="github/security.yml",
            tools=["gitleaks"],
        ),
    ),
    Control(
        id="dep-vuln-scan",
        title="Dependency vulnerabilities are scanned in CI",
        category="security",
        tier="required",
        enforced="A dependency vulnerability scanner runs in a pull-request-triggered workflow.",
        why="81.5% of projects keep outdated dependencies and 69% of developers are unaware of vulnerable ones — advisory-only models fail, so scanning has to be a gate. Automated security PRs are safe (3.2% breakage) and accepted (65.4%).",
        how="Scans workflow command text and action references for vulnerability scanners.",
        citations=["Kula et al., EMSE 2018", "Alfadel et al., MSR 2021"],
        remediation=Remediation(
            steps=["Add pip-audit / cargo-audit / osv-scanner, or actions/dependency-review-action on pull requests."],
            template="github/security.yml",
            tools=["pip-audit", "cargo-audit", "osv-scanner"],
        ),
    ),
    Control(
        id="installer-integrity",
        title="Downloaded artifacts are verified before they are executed",
        category="security",
        tier="required",
        enforced="Any script that downloads an executable artifact verifies a checksum or signature before installing or running it.",
        why="Our audit found an installer that downloads and executes a release binary with no integrity check at all, and the same defect class in a second repo through copy-pasted installer logic.",
        how="Scans shell scripts for download-and-execute patterns and requires a verification step. This is a presence heuristic, not a proof: it detects that verification code exists, not that it is correct or actually runs.",
        citations=["Goswami et al., ICSME 2020"],
        applies_to=["shell"],
        remediation=Remediation(
            steps=[
                "Download a SHA256SUMS (or signature) file alongside the artifact and verify it before installing.",
                "Never pipe a download directly into a shell (`curl ... | sh`).",
            ],
        ),
    ),
    # --------------------------------------------------------- supply chain
    Control(
        id="lockfile-committed",
        title="A lockfile (or fully pinned manifest) is committed",
        category="supply-chain",
        tier="required",
        enforced="The repository commits a lockfile, or pins every dependency in the manifest.",
        why="Only ~62% of npm package versions are reproducible from source; floating versions make builds non-reproducible and make 'the tests passed' refer to an unknown dependency set.",
        how="Looks for lockfiles; for Python without a lockfile, requires every requirement to be pinned with `==`.",
        citations=["Goswami et al., ICSME 2020"],
        remediation=Remediation(
            steps=["Commit Cargo.lock / package-lock.json / pnpm-lock.yaml / uv.lock / poetry.lock, or pin every requirement with `==`."],
        ),
    ),
    Control(
        id="workflow-security-scan",
        title="A workflow security scanner runs in CI",
        category="supply-chain",
        tier="recommended",
        enforced="zizmor (or an equivalent workflow auditor) runs on the repository's own workflows.",
        why="Nine workflow security scanners have major gaps in what they detect, so at least two should run. Our audit found 96 issues across eight repos where a syntax linter found none.",
        how="Scans workflow command text and action references for workflow auditors.",
        citations=["Fares et al., arXiv:2601.14455"],
        applies_to=["github-actions"],
        remediation=Remediation(
            steps=["Add zizmor (and actionlint for syntax) to the security workflow."],
            template="github/security.yml",
            tools=["zizmor", "actionlint"],
        ),
    ),
    Control(
        id="sbom",
        title="An SBOM is generated for releases",
        category="supply-chain",
        tier="recommended",
        enforced="Release builds produce an SBOM.",
        why="SBOM presence is not SBOM usability — an audit of 287 SBOMs found widespread readiness gaps, so validate completeness rather than existence.",
        how="Scans workflow command text and action references for SBOM generators.",
        citations=["Rabbi et al., SANER 2026", "Xia et al., ICSE 2023"],
        remediation=Remediation(
            steps=["Add anchore/sbom-action or syft to the release workflow."],
            tools=["syft"],
        ),
    ),
    Control(
        id="dependency-automation",
        title="Dependency updates are automated",
        category="supply-chain",
        tier="recommended",
        enforced="Dependabot or Renovate is configured.",
        why="Automated security PRs are accepted 65.4% of the time, usually merged within a day, and break builds in only 3.2% of cases.",
        how="Looks for .github/dependabot.yml, renovate.json, or a Renovate config in package.json.",
        citations=["Alfadel et al., MSR 2021"],
        remediation=Remediation(
            steps=["Add .github/dependabot.yml (or renovate.json) covering every ecosystem in the repo."],
            tools=["dependabot"],
        ),
    ),
    # ------------------------------------------------------------- structure
    Control(
        id="duplication",
        title="Duplication is measured (advisory)",
        category="structure",
        tier="advisory",
        enforced="Nothing. Duplication is reported, never graded.",
        why="Clone count is not the risk: most bugs are not associated with clones and clones may be less defect-prone. The fault-inducing pattern is inconsistent edits to clones, and for AI PRs, redundancy that reviewers do not flag.",
        how="Looks for a duplication tool in CI; reports its presence only.",
        citations=["Rahman et al., EMSE 2012", "Juergens et al., ICSE 2009", "Huang et al., arXiv:2601.21276"],
        remediation=Remediation(steps=["Optional: add jscpd and review its output as a prompt, not a gate."], tools=["jscpd"]),
    ),
    Control(
        id="dead-code",
        title="Dead code and unused dependencies are measured (advisory)",
        category="structure",
        tier="advisory",
        enforced="Nothing. Reported, never graded.",
        why="Dead code and unused dependencies widen the attack surface and the review burden, but the effect size does not justify a blocking gate.",
        how="Looks for dead-code tools in CI.",
        citations=["Latendresse et al., ASE 2022"],
        remediation=Remediation(steps=["Optional: add vulture / knip / cargo-udeps."], tools=["vulture", "knip", "cargo-udeps"]),
    ),
    # --------------------------------------------------------------- process
    Control(
        id="pr-template",
        title="Pull requests carry a statement of intent",
        category="process",
        tier="recommended",
        enforced="A pull-request template asks for what changed, how it was verified, and what was explicitly not done.",
        why="Reviewers need a claim to check the diff against, and agent PRs merge on reviewer engagement rather than on code quality. Our audit found a 2,445-line PR merged with an empty description.",
        how="Looks for a pull request template and checks it is not a stub.",
        citations=["Nachuma et al., arXiv:2602.19441"],
        remediation=Remediation(
            steps=["Add .github/pull_request_template.md asking for: what changed and why, how it was verified, what was not done, which gates were skipped and why."],
        ),
    ),
    Control(
        id="agent-instructions",
        title="Agent instructions exist (guidance, not enforcement)",
        category="process",
        tier="recommended",
        enforced="Nothing. An AGENTS.md (or equivalent) is reported as present.",
        why="Context files are followed but do not improve task success and cost over 20% more inference. They are worth having for style and intent — and must never be treated as a control.",
        how="Looks for AGENTS.md, CLAUDE.md, .cursorrules, or .github/copilot-instructions.md.",
        citations=["Gloaguen et al., arXiv:2602.11988", "Khatri, arXiv:2607.27250"],
        remediation=Remediation(
            steps=["Add AGENTS.md describing conventions, and state which CI check enforces each rule that matters."],
        ),
    ),
    Control(
        id="decision-records",
        title="Architectural decisions are recorded",
        category="process",
        tier="recommended",
        enforced="Nothing. An ADR directory is reported as present.",
        why="Our audit found a queue added and removed 45 minutes later across two PRs touching the same four files, with no record of why. Reversal detection is mechanically computable from history; the record is what makes it legible.",
        how="Looks for an ADR directory.",
        citations=[],
        remediation=Remediation(steps=["Add docs/adr/ with a one-file-per-decision template."]),
    ),
    Control(
        id="concurrency-cancel",
        title="Superseded CI runs are cancelled",
        category="process",
        tier="recommended",
        enforced="Workflows declare a concurrency group that cancels in-progress runs.",
        why="Cheap velocity control for a solo developer: pushing twice does not run the slow tier twice.",
        how="Parses the workflow `concurrency:` block.",
        citations=[],
        applies_to=["github-actions"],
        remediation=Remediation(
            steps=["Add `concurrency: {group: ${{ github.workflow }}-${{ github.ref }}, cancel-in-progress: true}`."],
        ),
    ),
]

CONTROLS_BY_ID: dict[str, Control] = {c.id: c for c in CONTROLS}

# Controls that are deliberately not enforced, with the reason. These appear in
# every report so the absence is a decision rather than an oversight.
NOT_ENFORCED: list[dict[str, str]] = [
    {
        "id": "complexity-thresholds",
        "title": "Cyclomatic complexity thresholds",
        "reason": "CC is 'no more than a proxy for, and in many cases is outperformed by, lines of code' (Shepperd, 1988), and size/complexity defect models have 'serious theoretical and practical problems' (Fenton & Neil, 1999). A ratchet on new functions is defensible as a readability proxy; a blocking threshold is not evidence-backed.",
    },
    {
        "id": "code-smell-counts",
        "title": "Code smell counts",
        "reason": "After adjusting for file size and change count, none of 12 investigated smells was significantly associated with increased maintenance effort, and size plus change count explained almost all of the variance (Sjøberg et al., TSE 2013). God/Brain classes had fewer defects once size was normalized (Olbrich et al., ICSM 2010).",
    },
    {
        "id": "clone-count",
        "title": "Clone (duplication) count",
        "reason": "The great majority of bugs are not significantly associated with clones, and clones may be less defect-prone (Rahman et al., EMSE 2012). What has support is inconsistent edits to clones (Juergens et al., ICSE 2009) and AI redundancy (Huang et al., 2026).",
    },
    {
        "id": "coverage-threshold",
        "title": "Coverage threshold as a quality target",
        "reason": "Coverage has low-to-moderate correlation with effectiveness when suite size is controlled (Inozemtseva & Holmes, ICSE 2014) and insignificant correlation with post-release defects (Kochhar et al., 2017). Our own measurement: 100% coverage on all four metrics with 2 of 8 mutants surviving.",
    },
    {
        "id": "tdd-mandate",
        "title": "Test-driven development mandate",
        "reason": "Meta-analysis finds a small quality effect and no productivity effect (Rafique & Misic, TSE 2013); a replication found no significant difference between test-first and test-last (Fucci et al., ESEM 2013).",
    },
    {
        "id": "mutation-score-threshold",
        "title": "Mutation score threshold",
        "reason": "Correlations between mutation score and real fault detection are weak when controlling for suite size (Papadakis et al., ICSE 2018). Use survivors as review prompts.",
    },
    {
        "id": "solid-gates",
        "title": "SOLID / design-principle gates",
        "reason": "No reliable deterministic checker exists in any language, and LLM-based detection degrades sharply with code complexity (Pehlivan et al., ASE 2025).",
    },
    {
        "id": "logging-caps",
        "title": "Logging density limits",
        "reason": "Files with logging have higher post-release defect density, but removing logs is explicitly not the answer — logging density is a risk indicator, not a defect (Shang et al., EMSE 2015).",
    },
    {
        "id": "naming-gates",
        "title": "Identifier naming as a blocking gate",
        "reason": "Abbreviations often perform as well as full words (Lawrie et al., ICPC 2006) and naming flaws correlate with static-analysis findings rather than confirmed defects (Butler et al., WCRE 2009).",
    },
    {
        "id": "llm-self-review",
        "title": "A model reviewing its own or a sibling model's output as a gate",
        "reason": "Self-preference bias tracks self-recognition (Panickssery et al., 2024), sycophancy is consistent across assistants (Sharma et al., 2023), and model-coupled self-gating enters a rubber-stamp regime where acceptance rises while correctness falls (Song et al., 2026).",
    },
    {
        "id": "prompt-rules-as-enforcement",
        "title": "Rules in AGENTS.md treated as enforcement",
        "reason": "Context files are followed but do not improve task success and increase inference cost by over 20% (Gloaguen et al., 2026). Every rule that matters needs a deterministic check behind it.",
    },
]
