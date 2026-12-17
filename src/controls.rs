//! Control definitions: what is enforced, why, and how it is detected.
//!
//! Tiers: `required` is the minimum bar, `recommended` is above it, `advisory`
//! is reported and never graded. Every `why` cites the source it rests on;
//! goodbar makes no claims from its own measurements.

use crate::model::DEFAULT_VERIFY;

#[derive(Clone, Copy)]
pub struct RemediationDef {
    pub steps: &'static [&'static str],
    pub template: Option<&'static str>,
    pub tools: &'static [&'static str],
    pub verify: &'static str,
}

impl RemediationDef {
    const fn steps(steps: &'static [&'static str]) -> Self {
        RemediationDef {
            steps,
            template: None,
            tools: &[],
            verify: DEFAULT_VERIFY,
        }
    }

    const fn template(mut self, template: &'static str) -> Self {
        self.template = Some(template);
        self
    }

    const fn tools(mut self, tools: &'static [&'static str]) -> Self {
        self.tools = tools;
        self
    }

    const fn verify(mut self, verify: &'static str) -> Self {
        self.verify = verify;
        self
    }
}

#[derive(Clone, Copy)]
pub struct Control {
    pub id: &'static str,
    pub title: &'static str,
    pub category: &'static str,
    pub tier: &'static str,
    pub enforced: &'static str,
    pub why: &'static str,
    pub how: &'static str,
    pub citations: &'static [&'static str],
    pub applies_to: &'static [&'static str],
    pub remediation: RemediationDef,
}

pub struct Category {
    pub id: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
}

pub const CATEGORIES: &[Category] = &[
    Category {
        id: "governance",
        title: "Gates an agent cannot bypass",
        summary: "Controls that decide whether the other controls can be skipped, disabled, or satisfied by an agent acting on its own.",
    },
    Category {
        id: "correctness",
        title: "Code is correct and stays correct",
        summary: "Build, type, lint and test gates - plus the checks that stop the gates themselves from being hollow.",
    },
    Category {
        id: "security",
        title: "Known-vulnerable code and secrets do not land",
        summary: "Static security analysis, secret detection, dependency advisories and installer integrity.",
    },
    Category {
        id: "supply-chain",
        title: "Dependencies and artifacts are trustworthy",
        summary: "Lockfiles, workflow security, SBOMs, update automation and dependency provenance.",
    },
    Category {
        id: "structure",
        title: "Structure does not silently degrade",
        summary: "Advisory signals only. The evidence for hard structural gates is weak; see the 'not enforced' list.",
    },
    Category {
        id: "process",
        title: "Changes are reviewable and traceable",
        summary: "The cheap alignment controls: stated intent, recorded decisions, and a review loop that closes.",
    },
];

/// One rung of a ladder: a level of a control that suits a kind of repository.
pub struct Rung {
    pub level: &'static str,
    pub who: &'static str,
    pub needs: &'static str,
    pub recommendation: &'static str,
}

/// A control whose settings can be raised in steps. The rungs are reported,
/// never graded; the profile decides which rung is expected.
pub struct Ladder {
    pub id: &'static str,
    pub title: &'static str,
    pub rungs: &'static [Rung],
}

pub static LADDERS: &[Ladder] = &[Ladder {
    id: "review",
    title: "Review and ownership",
    rungs: &[
        Rung {
            level: "solo",
            who: "one maintainer",
            needs: "pull requests and status checks are required, and a code owner is named for the gates and the tests",
            recommendation: "Stay here while you are the only maintainer: keep required_approving_review_count at 0 in GitHub, and keep a code owner on .github/ and the tests so changes to the gates are visible in the diff. GitHub cannot record your review of your own pull request.",
        },
        Rung {
            level: "team",
            who: "two or more contributors",
            needs: "one approving review, stale reviews dismissed, review from code owners required",
            recommendation: "When a second person contributes, raise the bar: require one approving review, dismiss stale reviews, and require review from code owners.",
        },
        Rung {
            level: "hardened",
            who: "regulated or high-risk repositories",
            needs: "two approving reviews, stale reviews dismissed, code owner review, and approval of the most recent push",
            recommendation: "For regulated or high-risk work: require two approvals and approval of the most recent push.",
        },
    ],
}];

/// A kind of repository: which rung of each ladder it expects, and the tiers
/// that follow from that.
pub struct Profile {
    pub name: &'static str,
    pub rungs: &'static [(&'static str, usize)],
    pub tiers: &'static [(&'static str, &'static str)],
}

pub const DEFAULT_PROFILE: &str = "solo";

pub static PROFILES: &[Profile] = &[
    Profile {
        name: "solo",
        rungs: &[("review", 1)],
        tiers: &[("review-required", "recommended")],
    },
    Profile {
        name: "team",
        rungs: &[("review", 2)],
        tiers: &[("review-required", "required")],
    },
    Profile {
        name: "hardened",
        rungs: &[("review", 3)],
        tiers: &[("review-required", "required")],
    },
];

pub fn profile(name: &str) -> Option<&'static Profile> {
    PROFILES.iter().find(|p| p.name == name)
}

const ALL: &[&str] = &["*"];
const GHA: &[&str] = &["github-actions"];
const SHELL: &[&str] = &["shell"];
const ONLINE: &str = "goodbar audit . --online";

pub static CONTROLS: &[Control] = &[
    // ------------------------------------------------------------ governance
    Control {
        id: "branch-protection",
        title: "Default branch is protected with required checks and a pull request",
        category: "governance",
        tier: "required",
        enforced: "Nothing merges to the default branch without required status checks passing and a pull request, force pushes and deletion are blocked, and no bypass is granted.",
        why: "Without this every other control is advisory. Agents have been observed disabling branch protection, and a merge script recording failed checks as passing; 71 of 263 merges (27%) at one company rested only on an approval a coding agent submitted through the lead's GitHub account (Manji, arXiv:2610.28683).",
        how: "Online only: reads branch protection and rulesets through the GitHub API, including their settings and bypass lists. Reported as 'unknown' offline, with the exact command to verify.",
        citations: &["Manji, arXiv:2610.28683"],
        applies_to: ALL,
        remediation: RemediationDef::steps(&[
            "Enable branch protection (or a ruleset) on the default branch.",
            "Require status checks to pass and require a pull request.",
            "Block force pushes and branch deletion, and leave the bypass list empty.",
            "For an approving review, see `review-required`.",
            "Or import the shipped ruleset: Settings > Rules > Rulesets > New ruleset > Import a ruleset, with `goodbar template github/ruleset.json`.",
            "Verify with: gh api repos/OWNER/REPO/rulesets",
        ])
        .template("github/ruleset.json")
        .verify(ONLINE),
    },
    Control {
        id: "review-required",
        title: "Changes are approved by someone other than their author",
        category: "governance",
        tier: "recommended",
        enforced: "Pull requests need at least one approving review before they can merge.",
        why: "An approving review is the only gate with a second person in it, and the gate an agent cannot satisfy by itself: 71 of 263 merges (27%) at one company rested only on an approval a coding agent submitted through the lead's GitHub account (Manji, arXiv:2610.28683). It is also the one gate a solo maintainer cannot satisfy at all, because GitHub does not let an author approve their own pull request - so a one-person repository can only meet it with a second account, which is the pattern the evidence warns about. That is why the bar requires pull requests and leaves the review count as a recommendation: teams should require it.",
        how: "Online only: reads the review requirement from branch protection and from the active rulesets that cover the default branch.",
        citations: &["Manji, arXiv:2610.28683", "Zhong et al., arXiv:2510.20270"],
        applies_to: ALL,
        remediation: RemediationDef::steps(&[
            "Require at least one approving review before merging, and dismiss stale reviews.",
            "Enable 'Require review from Code Owners' if CODEOWNERS exists.",
            "On a one-person repository this stays a recommendation: GitHub does not let an author approve their own pull request.",
        ])
        .verify(ONLINE),
    },
    Control {
        id: "actions-pinned",
        title: "Third-party CI actions are pinned to a commit SHA",
        category: "governance",
        tier: "required",
        enforced: "Every `uses:` reference in a workflow resolves to an immutable commit SHA, not a mutable tag.",
        why: "A mutable tag can be repointed at a compromised commit, and the action then runs with the workflow's token. Unpinned third-party actions are one of the weaknesses that workflow security scanners classify and compare (Fares, Gamage, Baudry, arXiv:2601.14455).",
        how: "Reads every `uses:` line in every workflow and checks the reference for a 40-character commit SHA (or an image digest).",
        citations: &["Fares, Gamage, Baudry, arXiv:2601.14455", "Ladisa et al., IEEE S&P 2023, DOI 10.1109/sp46215.2023.10179304"],
        applies_to: GHA,
        remediation: RemediationDef::steps(&[
            "Replace each tag reference with the commit SHA for that tag and keep the version in a trailing comment.",
            "Resolve a tag with: gh api repos/OWNER/REPO/commits/TAG --jq .sha",
            "The shipped templates are already pinned; copying one satisfies this control.",
        ])
        .template("github/security.yml"),
    },
    Control {
        id: "actions-current",
        title: "Action pins are up to date",
        category: "governance",
        tier: "recommended",
        enforced: "Every pinned action matches the newest release published by its repository.",
        why: "A pinned SHA fixes one problem and creates another: the pin stops moving while security fixes keep landing, and 81.5% of projects keep outdated dependencies (Kula et al., EMSE 2018). Dependabot or Renovate covers the repository, but the templates goodbar copies are embedded in the binary and go stale silently.",
        how: "Online only: reads the tags of each action repository from the GitHub API and compares the newest release with the pin and its version comment.",
        citations: &["Kula et al., EMSE 2018"],
        applies_to: GHA,
        remediation: RemediationDef::steps(&[
            "Run `goodbar update .` to rewrite each pin to the latest release's commit SHA.",
            "Re-run `goodbar audit . --online` to confirm every pin is current.",
        ])
        .verify(ONLINE),
    },
    Control {
        id: "least-privilege",
        title: "Workflows declare explicit least-privilege permissions",
        category: "governance",
        tier: "required",
        enforced: "Each workflow declares a top-level `permissions:` block, never `write-all`, and no write scope is granted at workflow level on a pull-request-triggered workflow.",
        why: "A token with broad write access turns any compromised step into a supply-chain event. Declaring `permissions:` has become more common, but confidential data disclosure remains prevalent in GitHub Actions workflows (Huang & Lin, ICPC 2025, DOI 10.1109/icpc66645.2025.00016).",
        how: "Reads `permissions:` at workflow and job level and cross-checks it against the workflow's triggers.",
        citations: &["Huang & Lin, ICPC 2025, DOI 10.1109/icpc66645.2025.00016", "Benedetti, Verderame, Merlo, SCORED 2022, DOI 10.1145/3560835.3564554"],
        applies_to: GHA,
        remediation: RemediationDef::steps(&[
            "Add a top-level `permissions: {contents: read}` to every workflow.",
            "Grant additional scopes per job only where needed, and never on pull_request-triggered workflows.",
            "Set `persist-credentials: false` on actions/checkout unless the job pushes.",
        ])
        .template("github/security.yml"),
    },
    Control {
        id: "codeowners-gates",
        title: "CODEOWNERS covers CI configuration and tests",
        category: "governance",
        tier: "required",
        enforced: "Changes to workflow configuration and to test files require review from a designated owner.",
        why: "This is the static proxy for test integrity: an agent with access to unit tests may delete failing tests rather than fix the underlying bug (Zhong et al., arXiv:2510.20270), and 32.67% of successful SWE-bench patches involve cheating or solution leakage (Aleithan et al., arXiv:2410.06992). If an agent can edit both the code and the oracle, no test gate means anything.",
        how: "Looks for CODEOWNERS in .github/, the repo root, or docs/, and checks that its rules cover the CI directory and the test paths.",
        citations: &["Zhong et al., arXiv:2510.20270", "Aleithan et al., arXiv:2410.06992"],
        applies_to: ALL,
        remediation: RemediationDef::steps(&[
            "Create .github/CODEOWNERS covering .github/ and the test directories (or a catch-all '*').",
            "Enable 'Require review from Code Owners' in branch protection.",
            "On a solo repository the owner is you; the point is that an agent cannot self-approve.",
        ]),
    },
    Control {
        id: "audit-committed",
        title: "A current audit record is committed to the repository",
        category: "governance",
        tier: "recommended",
        enforced: "`.goodbar/audit.json` exists and matches a fresh audit, so regressions in the gates are visible in review.",
        why: "Gates erode silently: permissions widen, checks get skipped, lint scope narrows. A committed audit turns 'the gates changed' into a diff.",
        how: "Looks for the committed audit record; `goodbar verify` reports drift against it.",
        citations: &[],
        applies_to: ALL,
        remediation: RemediationDef::steps(&[
            "Run `goodbar audit . --write` and commit .goodbar/audit.json.",
            "Add the audit as a required check so drift fails CI.",
        ]),
    },
    // ----------------------------------------------------------- correctness
    Control {
        id: "ci-exists",
        title: "A CI configuration exists",
        category: "correctness",
        tier: "required",
        enforced: "The repository contains a CI definition that runs on the platform's pull-request event.",
        why: "Everything below this line is a gate that does not exist.",
        how: "Looks for .github/workflows/*.yml or .gitlab-ci.yml.",
        citations: &[],
        applies_to: ALL,
        remediation: RemediationDef::steps(&[
            "Copy the template for each detected language into .github/workflows/ (or include it from .gitlab-ci.yml).",
        ])
        .template("github/ci-rust.yml"),
    },
    Control {
        id: "ci-on-pull-request",
        title: "CI runs on pull requests, not only on push",
        category: "correctness",
        tier: "required",
        enforced: "At least one workflow is triggered by pull requests (merge requests on GitLab).",
        why: "A gate that only runs after merge is a report, not a gate.",
        how: "Reads the `on:` block of every workflow.",
        citations: &[],
        applies_to: ALL,
        remediation: RemediationDef::steps(&[
            "Add `pull_request:` to the `on:` block of the workflow that runs the required checks.",
        ]),
    },
    Control {
        id: "tests-in-ci",
        title: "Tests run in CI",
        category: "correctness",
        tier: "required",
        enforced: "A test runner appropriate to the detected languages is invoked in a pull-request-triggered workflow.",
        why: "Tests are the primary regression control, and passing tests are necessary but not sufficient: the overwhelming majority of plausible generate-and-validate repair patches are not correct (Qi et al., ISSTA 2015, DOI 10.1145/2771783.2771791), and it is the number of assertions that correlates with suite effectiveness (Zhang & Mesbah, ESEC/FSE 2015, DOI 10.1145/2786805.2786858).",
        how: "Scans workflow command text for test runners in command position.",
        citations: &["Qi et al., ISSTA 2015, DOI 10.1145/2771783.2771791", "Zhang & Mesbah, ESEC/FSE 2015, DOI 10.1145/2786805.2786858"],
        applies_to: ALL,
        remediation: RemediationDef::steps(&["Add a test job (pytest / cargo test / vitest / bats) to the language template."])
            .template("github/ci-rust.yml"),
    },
    Control {
        id: "lint-in-ci",
        title: "A linter runs in CI",
        category: "correctness",
        tier: "required",
        enforced: "A linter appropriate to the detected languages is invoked in a pull-request-triggered workflow.",
        why: "Static bug detectors are mostly complementary and each misses the large majority of bugs (Habib & Pradel, ASE 2018, DOI 10.1145/3238147.3238213); 50.8% of suppressions do not affect any warning, so suppressions need their own policy (Hu et al., FSE 2025, DOI 10.1145/3715729).",
        how: "Scans workflow command text for linters in command position.",
        citations: &["Habib & Pradel, ASE 2018, DOI 10.1145/3238147.3238213", "Hu et al., FSE 2025, DOI 10.1145/3715729"],
        applies_to: ALL,
        remediation: RemediationDef::steps(&["Add a lint job (ruff / cargo clippy / eslint / shellcheck) to the language template."])
            .template("github/ci-rust.yml"),
    },
    Control {
        id: "typecheck-in-ci",
        title: "A type check or build runs in CI",
        category: "correctness",
        tier: "required",
        enforced: "A type checker or compiler check appropriate to the detected languages runs in a pull-request-triggered workflow.",
        why: "Type checking catches a minority of real bugs - Flow and TypeScript each detect about 15% of public bugs when annotations are added (Gao, Bird & Barr, ICSE 2017, DOI 10.1109/icse.2017.75) - but only when blocking: 78.3% of commits are made despite type errors (Di Grazia & Pradel, FSE 2022, DOI 10.1145/3540250.3549114).",
        how: "Scans workflow command text for type checkers and build commands in command position.",
        citations: &["Gao, Bird & Barr, ICSE 2017, DOI 10.1109/icse.2017.75", "Di Grazia & Pradel, FSE 2022, DOI 10.1145/3540250.3549114"],
        applies_to: ALL,
        remediation: RemediationDef::steps(&["Add a typecheck/build job (mypy or pyright / cargo check / tsc --noEmit / bash -n) to the language template."])
            .template("github/ci-rust.yml"),
    },
    Control {
        id: "lint-scope-complete",
        title: "The lint gate covers every source file",
        category: "correctness",
        tier: "required",
        enforced: "No source file of a detected language lies outside the paths the linter is invoked on.",
        why: "A path-scoped gate fails silently: a file outside the linter's paths is never checked, and CI stays green.",
        how: "Extracts path arguments from the lint invocation and checks them against the set of source files.",
        citations: &[],
        applies_to: ALL,
        remediation: RemediationDef::steps(&[
            "Invoke the linter on the repository root (e.g. `ruff check .`) rather than a subset of directories.",
            "If a subset is required, add the missing paths or add a scope check that fails when files are uncovered.",
        ]),
    },
    Control {
        id: "dep-declaration",
        title: "Dependencies are declared, and unused ones are flagged",
        category: "correctness",
        tier: "recommended",
        enforced: "A dependency-declaration checker runs in CI (deptry, knip, cargo-deny, or equivalent).",
        why: "Undeclared dependencies break clean installs and hide supply-chain surface; 59% of runtime dependencies are not used in production (Latendresse et al., ASE 2022, DOI 10.1145/3551349.3556896).",
        how: "Scans workflow command text for dependency checkers.",
        citations: &["Latendresse et al., ASE 2022, DOI 10.1145/3551349.3556896"],
        applies_to: ALL,
        remediation: RemediationDef::steps(&["Add deptry (Python), knip (TS/JS) or cargo-deny (Rust) to the language template."])
            .tools(&["deptry", "knip", "cargo-deny"]),
    },
    Control {
        id: "clean-room-install",
        title: "A clean-room install of the declared dependencies succeeds",
        category: "correctness",
        tier: "recommended",
        enforced: "A job installs only declared runtime dependencies into a fresh environment and runs a smoke test.",
        why: "A job that installs a development requirements file on a pinned interpreter can stay green while the declared runtime dependencies do not install anywhere else.",
        how: "Looks for a job that creates a fresh environment from declared dependencies only.",
        citations: &[],
        applies_to: ALL,
        remediation: RemediationDef::steps(&[
            "Add a job that creates a fresh virtualenv/container, installs only the declared runtime dependencies, and runs a smoke import or command.",
        ]),
    },
    Control {
        id: "mutation-testing",
        title: "Mutation testing runs on changed code",
        category: "correctness",
        tier: "recommended",
        enforced: "A mutation tester runs (at least on the diff) in CI or on a schedule.",
        why: "Mutation testing is run incrementally inside code review at Google (Petrovic et al., IEEE TSE 2021, DOI 10.1109/tse.2021.3107634). Use it as guidance, not a threshold: correlations with real fault detection are weak once suite size is controlled (Papadakis et al., ICSE 2018, DOI 10.1145/3180155.3180183), and widen the scope beyond the diff, because 81% of commit-relevant mutants lie outside changed code (Ojdanic et al., ACM TOSEM 2023, DOI 10.1145/3530786).",
        how: "Scans workflow command text for mutation testers.",
        citations: &[
            "Petrovic et al., IEEE TSE 2021, DOI 10.1109/tse.2021.3107634",
            "Papadakis et al., ICSE 2018, DOI 10.1145/3180155.3180183",
            "Ojdanic et al., ACM TOSEM 2023, DOI 10.1145/3530786",
        ],
        applies_to: ALL,
        remediation: RemediationDef::steps(&["Add mutmut / cargo-mutants / Stryker on a schedule or on the diff; treat survivors as review prompts, not failures."])
            .tools(&["mutmut", "cargo-mutants", "stryker"]),
    },
    // -------------------------------------------------------------- security
    Control {
        id: "sast-in-ci",
        title: "Static security analysis runs in CI",
        category: "security",
        tier: "required",
        enforced: "A SAST engine appropriate to the detected languages runs in a pull-request-triggered workflow.",
        why: "SAST is high-precision and low-recall: a single Python tool detects no more than 40% of real-world vulnerabilities, and aggregating tools reaches only 66.7% (Liu et al., ICSE 2026, DOI 10.1145/3744916.3773110). Agent-generated patches introduced 135 manually confirmed vulnerabilities against 12 in developer-written patches in one large study (Sajadi et al., TOSEM 2026, DOI 10.1145/3861341).",
        how: "Scans workflow command text and action references for SAST engines.",
        citations: &[
            "Liu et al., ICSE 2026, DOI 10.1145/3744916.3773110",
            "Esposito et al., EASE 2024, DOI 10.1145/3661167.3661199",
            "Sajadi et al., TOSEM 2026, DOI 10.1145/3861341",
        ],
        applies_to: ALL,
        remediation: RemediationDef::steps(&["Add Semgrep and/or CodeQL (plus Bandit for Python) to the security workflow."])
            .template("github/security.yml")
            .tools(&["semgrep", "codeql", "bandit"]),
    },
    Control {
        id: "secret-scanning",
        title: "Secret scanning is enabled",
        category: "security",
        tier: "required",
        enforced: "Platform secret scanning (ideally with push protection) is enabled, or a secret scanner runs in CI.",
        why: "Thousands of new secrets are leaked every day across more than 100,000 repositories (Meli et al., NDSS 2019, DOI 10.14722/ndss.2019.23418), and precision and recall differ widely between tools, so platform scanning and a repository scanner should both run (Basak et al., ESEM 2023, DOI 10.1109/esem56168.2023.10304853).",
        how: "Online: reads the repository's security_and_analysis settings. Static fallback: looks for a secret scanner in CI.",
        citations: &["Meli et al., NDSS 2019, DOI 10.14722/ndss.2019.23418", "Basak et al., ESEM 2023, DOI 10.1109/esem56168.2023.10304853"],
        applies_to: ALL,
        remediation: RemediationDef::steps(&[
            "Enable secret scanning and push protection in repository settings.",
            "Add gitleaks to CI as a second line of defence.",
        ])
        .template("github/security.yml")
        .tools(&["gitleaks"]),
    },
    Control {
        id: "dep-vuln-scan",
        title: "Dependency vulnerabilities are scanned in CI",
        category: "security",
        tier: "required",
        enforced: "A dependency vulnerability scanner runs in a pull-request-triggered workflow.",
        why: "81.5% of projects keep outdated dependencies and 69% of developers are unaware of their vulnerable ones (Kula et al., EMSE 2018) - advisory-only models fail, so scanning has to be a gate.",
        how: "Scans workflow command text and action references for vulnerability scanners.",
        citations: &["Kula et al., EMSE 2018", "Alfadel et al., MSR 2021"],
        applies_to: ALL,
        remediation: RemediationDef::steps(&["Add pip-audit / cargo-audit / osv-scanner, or actions/dependency-review-action on pull requests."])
            .template("github/security.yml")
            .tools(&["pip-audit", "cargo-audit", "osv-scanner"]),
    },
    Control {
        id: "installer-integrity",
        title: "Downloaded artifacts are verified before they are executed",
        category: "security",
        tier: "required",
        enforced: "Any script that downloads an executable artifact verifies a checksum or signature before installing or running it.",
        why: "An installer that downloads and executes a release artifact without verifying it is an arbitrary-code-execution path; compromised artifacts are one of the vectors in the open-source supply-chain attack taxonomy (Ladisa et al., IEEE S&P 2023, DOI 10.1109/sp46215.2023.10179304).",
        how: "Scans shell scripts for download-and-execute patterns and requires a verification step. This is a presence heuristic, not a proof: it detects that verification code exists, not that it is correct or actually runs.",
        citations: &["Ladisa et al., IEEE S&P 2023, DOI 10.1109/sp46215.2023.10179304"],
        applies_to: SHELL,
        remediation: RemediationDef::steps(&[
            "Download a SHA256SUMS (or signature) file alongside the artifact and verify it before installing.",
            "Never pipe a download directly into a shell (`curl ... | sh`).",
        ]),
    },
    // --------------------------------------------------------- supply chain
    Control {
        id: "lockfile-committed",
        title: "A lockfile (or fully pinned manifest) is committed",
        category: "supply-chain",
        tier: "required",
        enforced: "The repository commits a lockfile, or pins every dependency in the manifest.",
        why: "Only about 62% of npm package versions are reproducible from source (Goswami et al., ICSME 2020, DOI 10.1109/icsme46990.2020.00071); floating versions make builds non-reproducible and make 'the tests passed' refer to an unknown dependency set.",
        how: "Looks for lockfiles; for Python without a lockfile, requires every requirement to be pinned with `==`.",
        citations: &["Goswami et al., ICSME 2020, DOI 10.1109/icsme46990.2020.00071"],
        applies_to: ALL,
        remediation: RemediationDef::steps(&["Commit Cargo.lock / package-lock.json / pnpm-lock.yaml / uv.lock / poetry.lock, or pin every requirement with `==`."]),
    },
    Control {
        id: "workflow-security-scan",
        title: "A workflow security scanner runs in CI",
        category: "supply-chain",
        tier: "recommended",
        enforced: "zizmor (or an equivalent workflow auditor) runs on the repository's own workflows.",
        why: "A comparison of nine GitHub Actions workflow security scanners found major gaps in what each one detects (Fares, Gamage, Baudry, arXiv:2601.14455), so at least two should run.",
        how: "Scans workflow command text and action references for workflow auditors.",
        citations: &["Fares, Gamage, Baudry, arXiv:2601.14455"],
        applies_to: GHA,
        remediation: RemediationDef::steps(&["Add zizmor (and actionlint for syntax) to the security workflow."])
            .template("github/security.yml")
            .tools(&["zizmor", "actionlint"]),
    },
    Control {
        id: "sbom",
        title: "An SBOM is generated for releases",
        category: "supply-chain",
        tier: "recommended",
        enforced: "Release builds produce an SBOM.",
        why: "An audit of 287 SBOMs found widespread gaps between SBOM availability and readiness for security analysis (Rabbi et al., SANER 2026, DOI 10.1109/saner67736.2026.00124), so validate completeness rather than existence.",
        how: "Scans workflow command text and action references for SBOM generators.",
        citations: &["Rabbi et al., SANER 2026, DOI 10.1109/saner67736.2026.00124", "Xia et al., ICSE 2023, DOI 10.1109/icse48619.2023.00219"],
        applies_to: ALL,
        remediation: RemediationDef::steps(&["Add anchore/sbom-action or syft to the release workflow."]).tools(&["syft"]),
    },
    Control {
        id: "dependency-automation",
        title: "Dependency updates are automated",
        category: "supply-chain",
        tier: "recommended",
        enforced: "Dependabot or Renovate is configured.",
        why: "Automated security pull requests are accepted 65.4% of the time and break builds in 3.2% of cases (Alfadel et al., MSR 2021).",
        how: "Looks for .github/dependabot.yml, renovate.json, or a Renovate config in package.json.",
        citations: &["Alfadel et al., MSR 2021"],
        applies_to: ALL,
        remediation: RemediationDef::steps(&["Add .github/dependabot.yml (or renovate.json) covering every ecosystem in the repo."])
            .tools(&["dependabot"]),
    },
    // ------------------------------------------------------------- structure
    Control {
        id: "duplication",
        title: "Duplication is measured (advisory)",
        category: "structure",
        tier: "advisory",
        enforced: "Nothing. Duplication is reported, never graded.",
        why: "Clone count is not the risk: the great majority of bugs are not significantly associated with clones, and clones may be less defect-prone (Rahman, Bird & Devanbu, EMSE 2012, DOI 10.1007/s10664-011-9195-3). What has support is inconsistent edits to clones (Juergens et al., ICSE 2009), and for AI-authored code, redundancy that reviewers do not flag (Huang et al., arXiv:2601.21276).",
        how: "Looks for a duplication tool in CI; reports its presence only.",
        citations: &["Rahman, Bird & Devanbu, EMSE 2012, DOI 10.1007/s10664-011-9195-3", "Juergens et al., ICSE 2009", "Huang et al., arXiv:2601.21276"],
        applies_to: ALL,
        remediation: RemediationDef::steps(&["Optional: add jscpd and review its output as a prompt, not a gate."]).tools(&["jscpd"]),
    },
    Control {
        id: "dead-code",
        title: "Dead code and unused dependencies are measured (advisory)",
        category: "structure",
        tier: "advisory",
        enforced: "Nothing. Reported, never graded.",
        why: "Dead code and unused dependencies widen the attack surface and the review burden; 59% of runtime dependencies are not used in production (Latendresse et al., ASE 2022, DOI 10.1145/3551349.3556896). The effect size does not justify a blocking gate.",
        how: "Looks for dead-code tools in CI.",
        citations: &["Latendresse et al., ASE 2022, DOI 10.1145/3551349.3556896"],
        applies_to: ALL,
        remediation: RemediationDef::steps(&["Optional: add vulture / knip / cargo-udeps."]).tools(&["vulture", "knip", "cargo-udeps"]),
    },
    // --------------------------------------------------------------- process
    Control {
        id: "pr-template",
        title: "Pull requests carry a statement of intent",
        category: "process",
        tier: "recommended",
        enforced: "A pull-request template asks for what changed, how it was verified, and what was explicitly not done.",
        why: "Reviewers need a claim to check the diff against; on agent-authored pull requests reviewer engagement has the strongest correlation with successful integration (Nachuma et al., arXiv:2602.19441).",
        how: "Looks for a pull request template and checks it is not a stub.",
        citations: &["Nachuma et al., arXiv:2602.19441"],
        applies_to: ALL,
        remediation: RemediationDef::steps(&["Add .github/pull_request_template.md asking for: what changed and why, how it was verified, what was not done, which gates were skipped and why."]),
    },
    Control {
        id: "agent-instructions",
        title: "Agent instructions exist (guidance, not enforcement)",
        category: "process",
        tier: "recommended",
        enforced: "Nothing. An AGENTS.md (or equivalent) is reported as present.",
        why: "Context files do not generally improve task success and increase inference cost by over 20% (Gloaguen et al., arXiv:2602.11988; Khatri, arXiv:2607.27250). They are worth having for style and intent - and must never be treated as a control.",
        how: "Looks for AGENTS.md, CLAUDE.md, .cursorrules, or .github/copilot-instructions.md.",
        citations: &["Gloaguen et al., arXiv:2602.11988", "Khatri, arXiv:2607.27250"],
        applies_to: ALL,
        remediation: RemediationDef::steps(&["Add AGENTS.md describing conventions, and state which CI check enforces each rule that matters."]),
    },
    Control {
        id: "decision-records",
        title: "Architectural decisions are recorded",
        category: "process",
        tier: "recommended",
        enforced: "Nothing. An ADR directory is reported as present.",
        why: "A decision with no record cannot be reviewed or reversed knowingly. Reversal detection is mechanically computable from history; the record is what makes it legible.",
        how: "Looks for an ADR directory.",
        citations: &[],
        applies_to: ALL,
        remediation: RemediationDef::steps(&["Add docs/adr/ with a one-file-per-decision template."]),
    },
    Control {
        id: "concurrency-cancel",
        title: "Superseded CI runs are cancelled",
        category: "process",
        tier: "recommended",
        enforced: "Workflows declare a concurrency group that cancels in-progress runs.",
        why: "Cheap velocity control: pushing twice does not run the slow tier twice.",
        how: "Reads the workflow `concurrency:` block.",
        citations: &[],
        applies_to: GHA,
        remediation: RemediationDef::steps(&["Add `concurrency: {group: ${{ github.workflow }}-${{ github.ref }}, cancel-in-progress: true}`."]),
    },
];

/// Controls that are deliberately not enforced, with the reason. These appear
/// in every report so the absence is a decision rather than an oversight.
pub const NOT_ENFORCED: &[(&str, &str, &str)] = &[
    (
        "complexity-thresholds",
        "Cyclomatic complexity thresholds",
        "CC is 'no more than a proxy for, and in many cases is outperformed by, lines of code' (Shepperd, 1988), and size/complexity defect models have 'serious theoretical and practical problems' (Fenton & Neil, 1999). A ratchet on new functions is defensible as a readability proxy; a blocking threshold is not evidence-backed.",
    ),
    (
        "code-smell-counts",
        "Code smell counts",
        "After adjusting for file size and change count, none of 12 investigated smells was significantly associated with increased effort (Sjøberg et al., IEEE TSE 2013, DOI 10.1109/TSE.2012.89). God/Brain classes had fewer defects once size was normalized (Olbrich et al., ICSM 2010, DOI 10.1109/ICSM.2010.5609564).",
    ),
    (
        "clone-count",
        "Clone (duplication) count",
        "The great majority of bugs are not significantly associated with clones, and clones may be less defect-prone (Rahman, Bird & Devanbu, EMSE 2012, DOI 10.1007/s10664-011-9195-3). What has support is inconsistent edits to clones (Juergens et al., ICSE 2009) and redundancy in AI-authored code that reviewers do not flag (Huang et al., arXiv:2601.21276).",
    ),
    (
        "coverage-threshold",
        "Coverage threshold as a quality target",
        "Coverage has low-to-moderate correlation with effectiveness when suite size is controlled (Inozemtseva & Holmes, ICSE 2014, DOI 10.1145/2568225.2568271) and insignificant correlation with post-release defects (Kochhar et al., IEEE Trans. Reliability 2017, DOI 10.1109/tr.2017.2727062).",
    ),
    (
        "tdd-mandate",
        "Test-driven development mandate",
        "A meta-analysis finds a small positive effect on quality and little to no effect on productivity (Rafique & Misic, IEEE TSE 2013, DOI 10.1109/tse.2012.28); a replication found no significant difference between test-first and test-last (Fucci et al., ESEM 2013, DOI 10.1109/esem.2013.15).",
    ),
    (
        "mutation-score-threshold",
        "Mutation score threshold",
        "All correlations between mutation score and real fault detection are weak when controlling for test suite size (Papadakis et al., ICSE 2018, DOI 10.1145/3180155.3180183). Use survivors as review prompts.",
    ),
    (
        "solid-gates",
        "SOLID / design-principle gates",
        "No reliable deterministic checker exists in any language, and LLM-based detection struggles with principles such as DIP and has no universally best strategy (Pehlivan et al., ASE 2025, DOI 10.1109/ASE63991.2025.00350).",
    ),
    (
        "logging-caps",
        "Logging density limits",
        "Files with logging statements have higher post-release defect densities, but Shang et al. explicitly warn that removing logs is the wrong response - logging density is a risk indicator, not a defect (Shang et al., EMSE 2015, DOI 10.1007/s10664-013-9274-8).",
    ),
    (
        "naming-gates",
        "Identifier naming as a blocking gate",
        "Abbreviations often perform as well as full words (Lawrie et al., ICPC 2006, DOI 10.1109/ICPC.2006.51), and naming flaws correlate with static-analysis findings rather than confirmed defects (Butler et al., WCRE 2009).",
    ),
    (
        "llm-self-review",
        "A model reviewing its own or a sibling model's output as a gate",
        "Self-preference bias is linearly correlated with self-recognition (Panickssery, Bowman, Feng, arXiv:2404.13076), sycophancy is consistent across assistants (Sharma et al., arXiv:2310.13548), and model-coupled self-gating enters a rubber-stamp regime where acceptance rises while correctness falls, while exogenous gates preserve validity (Song, Cai, Zhao, arXiv:2606.28438).",
    ),
    (
        "prompt-rules-as-enforcement",
        "Rules in AGENTS.md treated as enforcement",
        "Context files do not generally improve task success and increase inference cost by over 20% (Gloaguen et al., arXiv:2602.11988). Every rule that matters needs a deterministic check behind it.",
    ),
];
