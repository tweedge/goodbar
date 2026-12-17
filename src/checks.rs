//! Control implementations. Every check is static: nothing is executed.
//!
//! Each check returns a status, a one-line summary, file/line evidence, and -
//! when it fails - a remediation an agent can act on.

use crate::detect::{basename, shebang_scripts, suffixes};
use crate::model::{Context, Evidence, Remediation, Result, Workflow, FAIL, NA, PASS, UNKNOWN};
use crate::text::{
    command_mentions, extract_args, find_line, find_line_containing, find_line_starting, find_word,
    glob_match, has_tokens, has_word, is_word, read_text, squeeze, strip_yaml_key, uses_reference,
};
use serde_json::{json, Value};

const ONLINE: &str = "goodbar audit . --online";

// --------------------------------------------------------------------------
// tool patterns per language
// --------------------------------------------------------------------------

type ToolMap = &'static [(&'static str, &'static [&'static str])];

const TESTS: ToolMap = &[
    (
        "python",
        &[
            "pytest",
            "py.test",
            "tox",
            "nox",
            "python -m pytest",
            "python -m unittest",
        ],
    ),
    ("rust", &["cargo test", "cargo nextest"]),
    (
        "typescript",
        &[
            "vitest",
            "jest",
            "npm test",
            "npm run test",
            "pnpm test",
            "yarn test",
            "node --test",
        ],
    ),
    (
        "javascript",
        &[
            "vitest",
            "jest",
            "npm test",
            "npm run test",
            "pnpm test",
            "yarn test",
            "node --test",
        ],
    ),
    ("shell", &["bats", "shellspec"]),
];

const LINTS: ToolMap = &[
    ("python", &["ruff", "flake8", "pylint", "pyflakes"]),
    ("rust", &["cargo clippy"]),
    ("typescript", &["eslint", "biome"]),
    ("javascript", &["eslint", "biome"]),
    ("shell", &["shellcheck"]),
];

const TYPECHECKS: ToolMap = &[
    ("python", &["mypy", "pyright", "pyre"]),
    ("rust", &["cargo check", "cargo build", "cargo clippy"]),
    ("typescript", &["tsc", "typescript"]),
    ("javascript", &["tsc", "typescript"]),
    ("shell", &["bash -n", "sh -n", "dash -n"]),
];

const SAST: ToolMap = &[
    ("python", &["semgrep", "bandit", "codeql"]),
    ("rust", &["semgrep"]),
    ("typescript", &["semgrep", "codeql"]),
    ("javascript", &["semgrep", "codeql"]),
    ("shell", &["semgrep", "shellcheck"]),
];

const VULN: ToolMap = &[
    ("python", &["pip-audit", "safety", "osv-scanner"]),
    ("rust", &["cargo audit", "cargo deny", "osv-scanner"]),
    (
        "typescript",
        &["npm audit", "osv-scanner", "yarn audit", "pnpm audit"],
    ),
    (
        "javascript",
        &["npm audit", "osv-scanner", "yarn audit", "pnpm audit"],
    ),
    ("shell", &["osv-scanner"]),
];

const DEP_DECL: ToolMap = &[
    ("python", &["deptry"]),
    ("rust", &["cargo deny", "cargo udeps"]),
    ("typescript", &["knip", "depcheck"]),
    ("javascript", &["knip", "depcheck"]),
];

const DEADCODE: ToolMap = &[
    ("python", &["vulture"]),
    ("rust", &["cargo udeps"]),
    ("typescript", &["knip", "ts-prune"]),
    ("javascript", &["knip", "ts-prune"]),
];

const MUTATION: ToolMap = &[
    ("python", &["mutmut", "cosmic-ray"]),
    ("rust", &["cargo mutants"]),
    ("typescript", &["stryker"]),
    ("javascript", &["stryker"]),
];

/// Tools that arrive as an action reference rather than a shell command.
const ACTIONS: &[(&str, &str)] = &[
    ("codeql", "github/codeql-action/"),
    ("zizmor", "zizmorcore/zizmor-action"),
    ("actionlint", "rhysd/actionlint"),
    ("gitleaks", "gitleaks/gitleaks-action"),
    ("dependency-review", "actions/dependency-review-action"),
    ("sbom", "anchore/sbom-action"),
    ("trivy", "aquasecurity/trivy-action"),
];

const SECRET_TOOLS: &[&str] = &["gitleaks", "trufflehog", "detect-secrets"];
const WORKFLOW_SECURITY_TOOLS: &[&str] = &["zizmor", "actionlint"];
const SBOM_TOOLS: &[&str] = &["syft", "cyclonedx", "cdxgen"];
const DUP_TOOLS: &[&str] = &["jscpd", "simian"];

const CLEAN_ROOM: ToolMap = &[
    (
        "python",
        &[
            "python -m venv",
            "python3 -m venv",
            "uv venv",
            "uv sync --no-dev",
            "pip install -r requirements.txt",
        ],
    ),
    (
        "typescript",
        &[
            "npm ci --omit=dev",
            "pnpm install --prod",
            "yarn install --production",
        ],
    ),
    ("javascript", &["npm ci --omit=dev", "pnpm install --prod"]),
];

fn tools_for(map: ToolMap, language: &str) -> Option<&'static [&'static str]> {
    map.iter()
        .find(|(l, _)| *l == language)
        .map(|(_, tools)| *tools)
}

fn actions_named<'a>(names: &[&'a str]) -> Vec<(&'a str, &'static str)> {
    ACTIONS
        .iter()
        .filter(|(name, _)| names.contains(name))
        .copied()
        .collect()
}

// --------------------------------------------------------------------------
// finding tools in workflows
// --------------------------------------------------------------------------

struct Hit {
    tool: String,
    workflow: String,
    line: usize,
    text: String,
    on_pr: bool,
}

impl Hit {
    fn evidence(&self) -> Evidence {
        Evidence::at(
            self.workflow.clone(),
            self.line,
            self.text.chars().take(200).collect::<String>(),
        )
    }
}

fn scan(ctx: &Context, tools: &[&str], actions: &[(&str, &str)]) -> Vec<Hit> {
    let mut hits: Vec<Hit> = Vec::new();
    for wf in &ctx.workflows {
        for (i, line) in wf.raw.lines().enumerate() {
            let stripped = line.trim();
            if stripped.starts_with('#') {
                continue;
            }
            let candidate = strip_yaml_key(line);
            let mut record = |tool: &str| {
                if !hits.iter().any(|h| h.tool == tool && h.workflow == wf.path) {
                    hits.push(Hit {
                        tool: tool.to_string(),
                        workflow: wf.path.clone(),
                        line: i + 1,
                        text: stripped.to_string(),
                        on_pr: wf.on_pull_request,
                    });
                }
            };
            for tool in tools {
                if command_mentions(candidate, tool) {
                    record(tool);
                }
            }
            if let Some(reference) = uses_reference(line) {
                for (name, needle) in actions {
                    if reference.starts_with(needle) {
                        record(name);
                    }
                }
            }
        }
    }
    hits
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// The shared shape of "does a tool of this kind run in CI, on pull requests?".
#[allow(clippy::too_many_arguments)]
fn tool_result(
    ctx: &Context,
    cid: &'static str,
    map: ToolMap,
    actions: &[(&str, &str)],
    noun: &str,
    examples: &str,
    template: Option<&str>,
    tools: &[&str],
) -> Result {
    if ctx.languages.is_empty() {
        return Result::new(cid, NA, "No source language detected; nothing to check.");
    }
    let mut found: Vec<(&str, Vec<Hit>)> = Vec::new();
    let mut missing: Vec<String> = Vec::new();
    for language in &ctx.languages {
        let Some(tools) = tools_for(map, language) else {
            continue;
        };
        let hits = scan(ctx, tools, actions);
        if hits.is_empty() {
            missing.push(language.clone());
        } else {
            found.push((language.as_str(), hits));
        }
    }

    let missing_text = format!(
        "No {noun} found in CI for: {} (expected one of: {examples}).",
        missing.join(", ")
    );
    let missing_fix = Remediation::steps(&[&format!(
        "Add a {noun} job for {} - expected one of: {examples}.",
        missing.join(", ")
    )])
    .tools(tools);
    let missing_fix = match template {
        Some(t) => missing_fix.template(t),
        None => missing_fix,
    };

    if !missing.is_empty() && found.is_empty() {
        return Result::new(cid, FAIL, missing_text).remediation(missing_fix);
    }

    let evidence: Vec<Evidence> = found
        .iter()
        .flat_map(|(_, hits)| hits.iter().take(2))
        .take(6)
        .map(Hit::evidence)
        .collect();
    let pr_missing: Vec<&str> = found
        .iter()
        .filter(|(_, hits)| !hits.iter().any(|h| h.on_pr))
        .map(|(l, _)| *l)
        .collect();
    if !pr_missing.is_empty() {
        let mut fix = Remediation::steps(&[
            "Add `pull_request:` to the `on:` block of the workflow that runs this check.",
        ]);
        if let Some(t) = template {
            fix = fix.template(t);
        }
        return Result::new(
            cid,
            FAIL,
            format!(
                "{} runs for {} but not on pull requests.",
                capitalize(noun),
                pr_missing.join(", ")
            ),
        )
        .evidence(evidence)
        .remediation(fix);
    }
    if !missing.is_empty() {
        return Result::new(cid, FAIL, missing_text)
            .evidence(evidence)
            .remediation(missing_fix);
    }

    let summary = found
        .iter()
        .map(|(language, hits)| format!("{language}: {}", hits[0].tool))
        .collect::<Vec<_>>()
        .join(", ");
    Result::new(
        cid,
        PASS,
        format!("{} runs on pull requests ({summary}).", capitalize(noun)),
    )
    .evidence(evidence)
}

fn line_of(raw: &str, prefix: &str) -> usize {
    find_line_starting(raw, prefix).map_or(1, |(n, _)| n)
}

fn present(value: Option<&Value>) -> Option<&Value> {
    value.filter(|v| !v.is_null())
}

// --------------------------------------------------------------------------
// governance
// --------------------------------------------------------------------------

/// Match a ref pattern segment by segment: `*` stays inside one segment, and
/// a segment that is exactly `**` crosses segments.
fn ref_glob(pattern: &str, name: &str) -> bool {
    fn matches(pattern: &[&str], name: &[&str]) -> bool {
        match pattern.first() {
            None => name.is_empty(),
            Some(&"**") => (0..=name.len()).any(|skip| matches(&pattern[1..], &name[skip..])),
            Some(segment) => {
                name.first().is_some_and(|s| glob_match(s, segment))
                    && matches(&pattern[1..], &name[1..])
            }
        }
    }
    matches(
        &pattern.split('/').collect::<Vec<_>>(),
        &name.split('/').collect::<Vec<_>>(),
    )
}

/// Does this ref pattern select the default branch? `None` when the pattern
/// uses syntax goodbar does not evaluate: character classes, backslashes, and
/// `**` that is not a whole segment (GitHub lets that one cross `/`).
fn ref_selects(pattern: &str, branch: &str) -> Option<bool> {
    let crosses = pattern
        .split('/')
        .any(|segment| segment.contains("**") && segment != "**");
    if pattern.contains(['[', ']', '\\']) || crosses {
        return None;
    }
    if matches!(pattern, "~DEFAULT_BRANCH" | "~ALL") {
        return Some(true);
    }
    Some(pattern == branch || ref_glob(pattern, &format!("refs/heads/{branch}")))
}

enum Coverage {
    Yes,
    No,
    Unknown,
}

fn covers_default_branch(ruleset: &Value, branch: &str) -> Coverage {
    if ruleset
        .get("target")
        .and_then(Value::as_str)
        .is_some_and(|target| target != "branch")
    {
        return Coverage::No;
    }
    let Some(ref_name) = ruleset.get("conditions").and_then(|c| c.get("ref_name")) else {
        return Coverage::Yes;
    };
    let patterns = |key: &str| -> Vec<&str> {
        ref_name
            .get(key)
            .and_then(Value::as_array)
            .map(|items| items.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default()
    };
    let mut unknown = false;
    let mut included = false;
    for pattern in patterns("include") {
        match ref_selects(pattern, branch) {
            Some(true) => included = true,
            Some(false) => {}
            None => unknown = true,
        }
    }
    for pattern in patterns("exclude") {
        match ref_selects(pattern, branch) {
            Some(true) => return Coverage::No,
            Some(false) => {}
            None => unknown = true,
        }
    }
    if unknown {
        Coverage::Unknown
    } else if included {
        Coverage::Yes
    } else {
        Coverage::No
    }
}

/// Endpoints the online pass could not read. A control that needs one of them
/// is unknown, not failing.
fn unreadable(data: &Value) -> Vec<&str> {
    data.get("unreadable")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default()
}

/// Which requirements of the bar one protection mechanism provides.
#[derive(Clone, Copy, Default)]
struct Provided {
    status_checks: bool,
    pull_request: bool,
    approvals: u64,
    dismiss_stale: bool,
    code_owner_review: bool,
    last_push_approval: bool,
    no_force_push: bool,
    no_deletion: bool,
    no_bypass: bool,
}

impl Provided {
    /// What `branch-protection` asks for, in the order it lists them.
    fn requirements(&self) -> [bool; 5] {
        [
            self.status_checks,
            self.pull_request,
            self.no_force_push,
            self.no_deletion,
            self.no_bypass,
        ]
    }

    fn review(&self) -> bool {
        self.approvals > 0
    }

    fn from_protection(prot: &Value) -> Self {
        Provided {
            status_checks: prot
                .get("required_status_checks")
                .and_then(Value::as_array)
                .is_some_and(|contexts| !contexts.is_empty()),
            pull_request: prot.get("pull_request_required").and_then(Value::as_bool) == Some(true),
            approvals: prot
                .get("required_approving_review_count")
                .and_then(Value::as_u64)
                .unwrap_or(0),
            dismiss_stale: prot.get("dismiss_stale_reviews").and_then(Value::as_bool) == Some(true),
            code_owner_review: prot
                .get("require_code_owner_reviews")
                .and_then(Value::as_bool)
                == Some(true),
            last_push_approval: prot
                .get("require_last_push_approval")
                .and_then(Value::as_bool)
                == Some(true),
            no_force_push: prot.get("allow_force_pushes").and_then(Value::as_bool) != Some(true),
            no_deletion: prot.get("allow_deletions").and_then(Value::as_bool) != Some(true),
            no_bypass: prot.get("enforce_admins").and_then(Value::as_bool) != Some(false),
        }
    }

    /// What the active rulesets that cover the default branch provide. `None`
    /// when a ref pattern uses syntax goodbar does not evaluate.
    fn from_rulesets(rulesets: &[Value], default_branch: &str) -> Option<Self> {
        let mut unknown = false;
        let covering: Vec<&Value> = rulesets
            .iter()
            .filter(|r| r.get("enforcement").and_then(Value::as_str) == Some("active"))
            .filter(|r| match covers_default_branch(r, default_branch) {
                Coverage::Yes => true,
                Coverage::No => false,
                Coverage::Unknown => {
                    unknown = true;
                    false
                }
            })
            .collect();
        if unknown {
            return None;
        }

        let rules = || {
            covering
                .iter()
                .filter_map(|r| r.get("rules")?.as_array())
                .flatten()
        };
        let parameters = |kind: &str| -> Vec<&Value> {
            rules()
                .filter(|rule| rule.get("type").and_then(Value::as_str) == Some(kind))
                .filter_map(|rule| rule.get("parameters"))
                .collect()
        };
        let has_rule =
            |kind: &str| rules().any(|rule| rule.get("type").and_then(Value::as_str) == Some(kind));
        let reviews = parameters("pull_request");
        let flag = |name: &str| {
            reviews
                .iter()
                .any(|p| p.get(name).and_then(Value::as_bool) == Some(true))
        };
        Some(Provided {
            status_checks: parameters("required_status_checks").iter().any(|p| {
                p.get("required_status_checks")
                    .and_then(Value::as_array)
                    .is_some_and(|contexts| !contexts.is_empty())
            }),
            pull_request: has_rule("pull_request"),
            approvals: reviews
                .iter()
                .filter_map(|p| {
                    p.get("required_approving_review_count")
                        .and_then(Value::as_u64)
                })
                .max()
                .unwrap_or(0),
            dismiss_stale: flag("dismiss_stale_reviews_on_push"),
            code_owner_review: flag("require_code_owner_review"),
            last_push_approval: flag("require_last_push_approval"),
            no_force_push: has_rule("non_fast_forward"),
            no_deletion: has_rule("deletion"),
            no_bypass: !covering.iter().any(|r| {
                r.get("bypass_actors")
                    .and_then(Value::as_array)
                    .is_some_and(|actors| !actors.is_empty())
            }),
        })
    }
}

/// What classic protection and the rulesets each provide. `None` where the
/// data could not be read or evaluated. The two are independent restrictions:
/// either can provide a requirement, and neither can loosen the other.
fn protection_sources(data: &Value, default_branch: &str) -> (Option<Provided>, Option<Provided>) {
    let missing = unreadable(data);
    let classic = match present(data.get("protection")) {
        Some(prot) => Some(Provided::from_protection(prot)),
        None if missing
            .iter()
            .any(|item| item.starts_with("branch protection")) =>
        {
            None
        }
        None => Some(Provided::default()),
    };
    let rulesets = data
        .get("rulesets")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let rules = if missing
        .iter()
        .any(|item| *item == "rulesets" || item.starts_with("ruleset "))
    {
        None
    } else {
        Provided::from_rulesets(&rulesets, default_branch)
    };
    (classic, rules)
}

fn protection_details(data: &Value) -> Value {
    json!({
        "protection": data.get("protection"),
        "rulesets": data.get("rulesets"),
        "unreadable": unreadable(data),
    })
}

fn offline_reason(data: &Value) -> &str {
    data.get("reason")
        .and_then(Value::as_str)
        .unwrap_or("online checks not requested")
}

fn check_branch_protection(ctx: &Context) -> Result {
    let cid = "branch-protection";
    let data = &ctx.online;
    if data.get("available").and_then(Value::as_bool) != Some(true) {
        return Result::new(
            cid,
            UNKNOWN,
            format!("Branch protection not verified ({}). Re-run with --online.", offline_reason(data)),
        )
        .details(json!({ "verify_command": "gh api repos/OWNER/REPO/rulesets" }))
        .remediation(Remediation::steps(&[
            "Re-run the audit with --online to read branch protection.",
            "Require status checks and pull requests on the default branch, and block force pushes, deletion and bypasses.",
        ])
        .verify(ONLINE));
    }

    let branch = data
        .get("default_branch")
        .and_then(Value::as_str)
        .unwrap_or(&ctx.default_branch);
    let (classic, rules) = protection_sources(data, branch);
    let fix = Remediation::steps(&[
        "Require status checks to pass before merging, and require a pull request.",
        "Disable force pushes and branch deletion on the default branch.",
        "Leave the bypass list empty, and enable 'Do not allow bypassing the above settings'.",
    ])
    .verify(ONLINE);

    const REQUIREMENTS: [&str; 5] = [
        "no required status checks",
        "changes can be pushed without a pull request",
        "force pushes allowed",
        "branch deletion allowed",
        "a bypass is granted",
    ];
    let unmet: Vec<&str> = (0..REQUIREMENTS.len())
        .filter(|i| {
            !(classic.as_ref().is_some_and(|p| p.requirements()[*i])
                || rules.as_ref().is_some_and(|p| p.requirements()[*i]))
        })
        .map(|i| REQUIREMENTS[i])
        .collect();

    if unmet.is_empty() {
        return Result::new(
            cid,
            PASS,
            "Default branch requires status checks and a pull request, and cannot be force-pushed, deleted or bypassed.",
        )
        .details(protection_details(data));
    }
    if classic.is_none() || rules.is_none() {
        return Result::new(
            cid,
            UNKNOWN,
            format!(
                "Branch protection is not fully determined: {} (some data could not be read or evaluated).",
                unmet.join("; ")
            ),
        )
        .details(protection_details(data))
        .remediation(fix);
    }
    Result::new(
        cid,
        FAIL,
        format!("Branch protection is incomplete: {}.", unmet.join("; ")),
    )
    .details(protection_details(data))
    .remediation(fix)
}

/// The review count is a recommendation, not part of the bar: a solo
/// maintainer cannot approve their own pull request.
fn check_review_required(ctx: &Context) -> Result {
    let cid = "review-required";
    let data = &ctx.online;
    let fix = Remediation::steps(&[
        "Require at least one approving review before merging, and dismiss stale reviews.",
        "Enable 'Require review from Code Owners' if CODEOWNERS exists.",
        "A one-person repository cannot satisfy this: GitHub does not let an author approve their own pull request. Leave it as a recommendation there.",
    ])
    .verify(ONLINE);
    if data.get("available").and_then(Value::as_bool) != Some(true) {
        return Result::new(
            cid,
            UNKNOWN,
            format!(
                "Review requirement not verified ({}). Re-run with --online.",
                offline_reason(data)
            ),
        )
        .details(json!({ "verify_command": "gh api repos/OWNER/REPO/rulesets" }))
        .remediation(fix);
    }

    let branch = data
        .get("default_branch")
        .and_then(Value::as_str)
        .unwrap_or(&ctx.default_branch);
    let (classic, rules) = protection_sources(data, branch);
    if classic.as_ref().is_some_and(Provided::review)
        || rules.as_ref().is_some_and(Provided::review)
    {
        return Result::new(
            cid,
            PASS,
            "Pull requests need an approving review before they can merge.",
        )
        .details(protection_details(data));
    }
    if classic.is_none() || rules.is_none() {
        return Result::new(
            cid,
            UNKNOWN,
            "Review requirement is not fully determined: some data could not be read or evaluated.",
        )
        .details(protection_details(data))
        .remediation(fix);
    }
    Result::new(cid, FAIL, "No approving review is required before merging.")
        .details(protection_details(data))
        .remediation(fix)
}

/// True when a CODEOWNERS file names an owner for the CI configuration and the
/// test paths - the same coverage `codeowners-gates` asks for.
fn has_code_owner(ctx: &Context) -> bool {
    let Some(path) = CODEOWNER_PATHS.iter().find(|path| ctx.has_file(path)) else {
        return false;
    };
    let rules = codeowners_rules(&read_text(&ctx.root.join(path)).unwrap_or_default());
    if rules.is_empty() {
        return false;
    }
    let mut targets: Vec<String> = ctx
        .files
        .iter()
        .find(|f| f.starts_with(".github/workflows/") || *f == ".gitlab-ci.yml")
        .cloned()
        .into_iter()
        .collect();
    targets.extend(test_paths(ctx).into_iter().take(2));
    // An empty target list counts as covered, exactly as `codeowners-gates` treats it.
    targets.iter().all(|target| {
        rules
            .iter()
            .any(|(pattern, _)| codeowner_matches(target, pattern))
    })
}

/// The highest rung of the review ladder the repository has reached. `None`
/// when the online data cannot settle it.
fn review_rung(
    classic: &Option<Provided>,
    rules: &Option<Provided>,
    has_code_owner: bool,
) -> Option<usize> {
    let (classic, rules) = (classic.as_ref()?, rules.as_ref()?);
    let any = |pick: fn(&Provided) -> bool| pick(classic) || pick(rules);
    let approvals = classic.approvals.max(rules.approvals);
    let mut rung = 0;
    if any(|p| p.pull_request) && any(|p| p.status_checks) && has_code_owner {
        rung = 1;
    }
    if rung == 1 && approvals >= 1 && any(|p| p.dismiss_stale) && any(|p| p.code_owner_review) {
        rung = 2;
    }
    if rung == 2 && approvals >= 2 && any(|p| p.last_push_approval) {
        rung = 3;
    }
    Some(rung)
}

/// Where the repository sits on each ladder, and the rung its profile expects.
pub fn ladders(ctx: &Context) -> Vec<Value> {
    let profile = crate::grade::profile_name(&ctx.baseline);
    let online = &ctx.online;
    let branch = online
        .get("default_branch")
        .and_then(Value::as_str)
        .unwrap_or(&ctx.default_branch);
    let sources = protection_sources(online, branch);
    let online_available = online.get("available").and_then(Value::as_bool) == Some(true);

    crate::controls::LADDERS
        .iter()
        .map(|ladder| {
            let current = match ladder.id {
                "review" if online_available => {
                    review_rung(&sources.0, &sources.1, has_code_owner(ctx))
                }
                _ => None,
            };
            let expected = crate::controls::profile(profile)
                .and_then(|p| p.rungs.iter().find(|(id, _)| *id == ladder.id))
                .map_or(1, |(_, rung)| *rung);
            let rungs: Vec<Value> = ladder
                .rungs
                .iter()
                .enumerate()
                .map(|(i, rung)| {
                    json!({
                        "rung": i + 1,
                        "level": rung.level,
                        "who": rung.who,
                        "needs": rung.needs,
                        "recommendation": rung.recommendation,
                    })
                })
                .collect();
            let next = current
                .and_then(|current| ladder.rungs.get(current))
                .map(|rung| {
                    json!({
                        "level": rung.level,
                        "who": rung.who,
                        "recommendation": rung.recommendation,
                    })
                });
            json!({
                "id": ladder.id,
                "title": ladder.title,
                "profile": profile,
                "expected": expected,
                "current": current,
                "rungs": rungs,
                "next": next,
            })
        })
        .collect()
}

fn is_sha_pinned(reference: &str) -> bool {
    reference.rsplit_once('@').is_some_and(|(_, sha)| {
        sha.len() == 40
            && sha
                .chars()
                .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
    })
}

fn check_actions_pinned(ctx: &Context) -> Result {
    let cid = "actions-pinned";
    let gha: Vec<&Workflow> = ctx.workflows.iter().filter(|w| w.is_github()).collect();
    if gha.is_empty() {
        return Result::new(cid, NA, "No GitHub Actions workflows.");
    }
    let mut unpinned = Vec::new();
    let mut total = 0;
    for wf in gha {
        for (i, line) in wf.raw.lines().enumerate() {
            let Some(reference) = uses_reference(line) else {
                continue;
            };
            if reference.is_empty() || reference.starts_with("./") || reference.starts_with(".\\") {
                continue;
            }
            total += 1;
            let pinned = if reference.starts_with("docker://") {
                reference.contains("@sha256:")
            } else {
                is_sha_pinned(reference)
            };
            if !pinned {
                unpinned.push(Evidence::at(wf.path.clone(), i + 1, reference));
            }
        }
    }
    if unpinned.is_empty() {
        return Result::new(
            cid,
            PASS,
            format!("All {total} action references are pinned to commit SHAs."),
        );
    }
    let count = unpinned.len();
    Result::new(
        cid,
        FAIL,
        format!("{count} of {total} action references are not pinned to a commit SHA."),
    )
    .evidence(unpinned.into_iter().take(8).collect())
    .details(json!({ "unpinned": count, "total": total }))
    .remediation(
        Remediation::steps(&[
            "Pin every action to a 40-character commit SHA and keep the version in a comment.",
            "Resolve a tag with: gh api repos/OWNER/REPO/commits/TAG --jq .sha",
        ])
        .template("github/security.yml"),
    )
}

fn check_actions_current(ctx: &Context) -> Result {
    let cid = "actions-current";
    let gha: Vec<&Workflow> = ctx.workflows.iter().filter(|w| w.is_github()).collect();
    if gha.is_empty() {
        return Result::new(cid, NA, "No GitHub Actions workflows.");
    }
    let updates = ctx.online.get("actions").and_then(Value::as_object);
    let Some(updates) = updates else {
        return Result::new(
            cid,
            UNKNOWN,
            "Action versions need --online: `goodbar audit . --online` reads the latest releases from the GitHub API.",
        )
        .remediation(
            Remediation::steps(&[
                "Run `goodbar audit . --online` to check for newer action releases.",
                "Run `goodbar update .` to rewrite every action pin to its latest commit.",
            ])
            .verify(ONLINE),
        );
    };
    let mut outdated = Vec::new();
    let mut unknown = 0usize;
    let mut total = 0usize;
    for wf in gha {
        for (i, line) in wf.raw.lines().enumerate() {
            let Some(reference) = uses_reference(line) else {
                continue;
            };
            let Some((repo, subpath, _)) = crate::actions::split_uses(reference) else {
                continue;
            };
            // Tag references are reported by `actions-pinned`; this control
            // judges how fresh an immutable pin is.
            if !is_sha_pinned(reference) {
                continue;
            }
            total += 1;
            let comment = crate::actions::pin_comment(line);
            let key = format!("{repo}|{}", comment.unwrap_or(""));
            let Some(entry) = updates.get(&key).and_then(Value::as_object) else {
                unknown += 1;
                continue;
            };
            let latest_sha = entry.get("latest_sha").and_then(Value::as_str);
            let latest_version = entry.get("latest_version").and_then(Value::as_str);
            let Some((latest_sha, latest_version)) = latest_sha.zip(latest_version) else {
                unknown += 1;
                continue;
            };
            let expected = format!("{repo}{subpath}@{latest_sha}");
            let comment_current = match comment {
                Some(comment) if crate::actions::version_like(comment) => comment == latest_version,
                _ => true,
            };
            if reference != expected || !comment_current {
                outdated.push(Evidence::at(
                    wf.path.clone(),
                    i + 1,
                    format!("{reference} (latest {latest_version})"),
                ));
            }
        }
    }
    if !outdated.is_empty() {
        let count = outdated.len();
        return Result::new(
            cid,
            FAIL,
            format!("{count} of {total} action pins are behind the latest release."),
        )
        .evidence(outdated.into_iter().take(8).collect())
        .details(json!({ "outdated": count, "total": total, "unknown": unknown }))
        .remediation(
            Remediation::steps(&[
                "Run `goodbar update .` to rewrite each pin to the latest release's commit SHA.",
                "Re-run `goodbar audit . --online` to confirm every pin is current.",
            ])
            .verify(ONLINE),
        );
    }
    if unknown > 0 {
        return Result::new(
            cid,
            UNKNOWN,
            format!("{unknown} of {total} action pins could not be resolved online."),
        );
    }
    Result::new(
        cid,
        PASS,
        format!("All {total} action pins point at the latest release."),
    )
}

fn check_least_privilege(ctx: &Context) -> Result {
    let cid = "least-privilege";
    let gha: Vec<&Workflow> = ctx.workflows.iter().filter(|w| w.is_github()).collect();
    if gha.is_empty() {
        return Result::new(cid, NA, "No GitHub Actions workflows.");
    }
    let mut problems = Vec::new();
    let mut notes = Vec::new();
    for wf in gha {
        match &wf.top_permissions {
            None => problems.push(Evidence::at(
                wf.path.clone(),
                line_of(&wf.raw, "on:"),
                "no top-level permissions block",
            )),
            Some(perms) if perms.write_all => {
                problems.push(Evidence::at(
                    wf.path.clone(),
                    line_of(&wf.raw, "permissions:"),
                    "permissions: write-all",
                ));
            }
            Some(perms) if wf.on_pull_request && !perms.writes().is_empty() => {
                problems.push(Evidence::at(
                    wf.path.clone(),
                    line_of(&wf.raw, "permissions:"),
                    format!(
                        "workflow-level write on a pull_request workflow: {}",
                        perms.writes().join(", ")
                    ),
                ));
            }
            Some(_) => {}
        }
        if wf.on_pull_request {
            notes.extend(wf.job_writes.iter().map(|(job, scope)| {
                format!(
                    "{}: job '{job}' grants write ({scope}) on a pull_request workflow",
                    wf.path
                )
            }));
        }
        if wf.pull_request_target
            && squeeze(&wf.raw).contains("ref: ${{ github.event.pull_request.head")
        {
            let line = find_line_containing(&wf.raw, "pull_request_target").map_or(1, |(n, _)| n);
            problems.push(Evidence::at(
                wf.path.clone(),
                line,
                "pull_request_target with a checkout of the pull request head",
            ));
        }
    }
    if problems.is_empty() {
        return Result::new(
            cid,
            PASS,
            "Workflows declare explicit least-privilege permissions.",
        )
        .details(json!({ "notes": notes }));
    }
    let count = problems.len();
    Result::new(
        cid,
        FAIL,
        format!("{count} workflow(s) do not declare least-privilege permissions."),
    )
    .evidence(problems.into_iter().take(8).collect())
    .details(json!({ "notes": notes }))
    .remediation(
        Remediation::steps(&[
            "Add a top-level `permissions: {contents: read}` to every workflow.",
            "Grant extra scopes per job, and never on pull_request-triggered workflows.",
            "Avoid pull_request_target with a checkout of the PR head.",
        ])
        .template("github/security.yml"),
    )
}

const CODEOWNER_PATHS: &[&str] = &[".github/CODEOWNERS", "CODEOWNERS", "docs/CODEOWNERS"];

fn codeowners_rules(text: &str) -> Vec<(String, Vec<String>)> {
    text.lines()
        .map(|line| line.split('#').next().unwrap_or("").trim())
        .filter(|line| !line.is_empty())
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let pattern = parts.next()?;
            let owners: Vec<String> = parts.map(str::to_string).collect();
            if owners.is_empty() {
                None
            } else {
                Some((pattern.to_string(), owners))
            }
        })
        .collect()
}

fn codeowner_matches(path: &str, pattern: &str) -> bool {
    if pattern == "*" {
        return true;
    }
    let pattern = pattern.strip_prefix('/').unwrap_or(pattern);
    if let Some(dir) = pattern.strip_suffix('/') {
        return path.starts_with(pattern) || path == dir;
    }
    if pattern.contains('*') || pattern.contains('?') {
        if glob_match(path, pattern) || glob_match(path, &format!("{pattern}/*")) {
            return true;
        }
        let prefix = pattern
            .split('*')
            .next()
            .unwrap_or("")
            .trim_end_matches('/');
        return path.starts_with(&format!("{prefix}/"));
    }
    path == pattern || path.starts_with(&format!("{}/", pattern.trim_end_matches('/')))
}

fn test_paths(ctx: &Context) -> Vec<String> {
    ctx.files
        .iter()
        .filter(|f| {
            let base = basename(f);
            f.starts_with("tests/")
                || f.starts_with("test/")
                || f.starts_with("__tests__/")
                || f.starts_with("spec/")
                || base.starts_with("test_")
                || [
                    ".bats", "_test.py", "_test.rs", ".test.ts", ".test.js", ".spec.ts", ".spec.js",
                ]
                .iter()
                .any(|s| base.ends_with(s))
        })
        .cloned()
        .collect()
}

fn check_codeowners(ctx: &Context) -> Result {
    let cid = "codeowners-gates";
    let Some(found) = CODEOWNER_PATHS.iter().find(|p| ctx.has_file(p)) else {
        return Result::new(cid, FAIL, "No CODEOWNERS file.").remediation(Remediation::steps(&[
            "Create .github/CODEOWNERS with rules covering .github/ and the test directories (or a catch-all '*').",
            "Enable 'Require review from Code Owners' in branch protection.",
        ]));
    };
    let rules = codeowners_rules(&read_text(&ctx.root.join(found)).unwrap_or_default());
    if rules.is_empty() {
        return Result::new(cid, FAIL, format!("{found} contains no rules."))
            .evidence(vec![Evidence::file(*found)]);
    }

    let mut targets: Vec<String> = ctx
        .files
        .iter()
        .find(|f| f.starts_with(".github/workflows/") || *f == ".gitlab-ci.yml")
        .cloned()
        .into_iter()
        .collect();
    targets.extend(test_paths(ctx).into_iter().take(2));

    let uncovered: Vec<String> = targets
        .into_iter()
        .filter(|t| {
            !rules
                .iter()
                .any(|(pattern, _)| codeowner_matches(t, pattern))
        })
        .collect();
    if uncovered.is_empty() {
        return Result::new(
            cid,
            PASS,
            format!("CODEOWNERS covers CI configuration and test paths ({found})."),
        );
    }
    Result::new(
        cid,
        FAIL,
        format!("CODEOWNERS does not cover: {}.", uncovered.join(", ")),
    )
    .evidence(vec![Evidence::at(
        *found,
        1,
        format!("{} rule(s)", rules.len()),
    )])
    .details(json!({
        "uncovered": uncovered,
        "rules": rules.iter().map(|(p, _)| p.clone()).take(10).collect::<Vec<_>>(),
    }))
    .remediation(Remediation::steps(&[
        &format!(
            "Add rules to {found} covering {} (or a catch-all '*').",
            uncovered.join(", ")
        ),
        "Enable 'Require review from Code Owners' in branch protection.",
    ]))
}

fn check_audit_committed(ctx: &Context) -> Result {
    let cid = "audit-committed";
    if ctx.has_file(".goodbar/audit.json") {
        Result::new(
            cid,
            PASS,
            "A committed audit record exists (.goodbar/audit.json).",
        )
    } else {
        Result::new(
            cid,
            FAIL,
            "No committed audit record (.goodbar/audit.json).",
        )
        .remediation(Remediation::steps(&[
            "Run `goodbar audit . --write` and commit .goodbar/audit.json.",
        ]))
    }
}

// --------------------------------------------------------------------------
// correctness
// --------------------------------------------------------------------------

fn check_ci_exists(ctx: &Context) -> Result {
    let cid = "ci-exists";
    if ctx.workflows.is_empty() {
        return Result::new(cid, FAIL, "No CI configuration found.").remediation(
            Remediation::steps(&[
                "Copy the template for each detected language into .github/workflows/.",
                "For GitLab, include the language template from .gitlab-ci.yml.",
            ])
            .template("github/ci-rust.yml"),
        );
    }
    Result::new(
        cid,
        PASS,
        format!("{} CI configuration file(s) found.", ctx.workflows.len()),
    )
}

fn check_ci_on_pr(ctx: &Context) -> Result {
    let cid = "ci-on-pull-request";
    if ctx.workflows.is_empty() {
        return Result::new(cid, FAIL, "No CI configuration found.");
    }
    let on_pr: Vec<&Workflow> = ctx.workflows.iter().filter(|w| w.on_pull_request).collect();
    if on_pr.is_empty() {
        return Result::new(cid, FAIL, "No workflow is triggered by pull requests.")
            .evidence(ctx.workflows.iter().take(3).map(|w| Evidence::file(w.path.clone())).collect())
            .remediation(Remediation::steps(&["Add `pull_request:` to the `on:` block of the workflow that runs the required checks."]));
    }
    Result::new(
        cid,
        PASS,
        format!("{} workflow(s) run on pull requests.", on_pr.len()),
    )
    .evidence(
        on_pr
            .iter()
            .take(3)
            .map(|w| Evidence::file(w.path.clone()))
            .collect(),
    )
}

fn normalize_arg(arg: &str) -> String {
    let mut a = arg.trim().trim_matches('\'').trim_matches('"');
    while let Some(rest) = a.strip_prefix("./") {
        a = rest;
    }
    a.trim_end_matches('/').to_string()
}

fn covered(path: &str, args: &[String]) -> bool {
    args.iter().any(|raw| {
        let a = normalize_arg(raw);
        if a.is_empty() || a == "." {
            return true;
        }
        if a.contains('*') || a.contains('?') {
            return glob_match(path, &a) || glob_match(path, &format!("{a}/*"));
        }
        path == a || path.starts_with(&format!("{a}/"))
    })
}

fn check_lint_scope(ctx: &Context) -> Result {
    let cid = "lint-scope-complete";
    if ctx.languages.is_empty() {
        return Result::new(cid, NA, "No source language detected.");
    }
    let mut problems: Vec<Value> = Vec::new();
    let mut evidence = Vec::new();
    let mut linted_any = false;

    for language in &ctx.languages {
        let Some(tools) = tools_for(LINTS, language) else {
            continue;
        };
        let hits = scan(ctx, tools, &[]);
        if hits.is_empty() {
            continue;
        }
        linted_any = true;
        let mut args: Vec<String> = Vec::new();
        for hit in &hits {
            if let Some(wf) = ctx.workflows.iter().find(|w| w.path == hit.workflow) {
                for arg in extract_args(&wf.raw, &hit.tool) {
                    if !args.contains(&arg) {
                        args.push(arg);
                    }
                }
            }
        }
        if args.is_empty() {
            continue;
        }
        let suffix = suffixes(language);
        let uncovered: Vec<String> = ctx
            .files
            .iter()
            .filter(|f| suffix.iter().any(|s| f.ends_with(s)))
            .filter(|f| !covered(f, &args))
            .cloned()
            .collect();
        if !uncovered.is_empty() {
            problems.push(json!({
                "language": language,
                "args": args,
                "uncovered": uncovered.iter().take(10).collect::<Vec<_>>(),
                "count": uncovered.len(),
            }));
            evidence.push(hits[0].evidence());
        }
    }

    if !linted_any {
        return Result::new(cid, NA, "No linter is configured; see `lint-in-ci`.");
    }
    if problems.is_empty() {
        return Result::new(
            cid,
            PASS,
            "The lint gate covers every source file of the detected languages.",
        );
    }
    let total: usize = problems
        .iter()
        .filter_map(|p| p.get("count").and_then(Value::as_u64))
        .sum::<u64>() as usize;
    let first = &problems[0];
    let args = first
        .get("args")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();
    let count = first.get("count").and_then(Value::as_u64).unwrap_or(0);
    let language = first.get("language").and_then(Value::as_str).unwrap_or("");
    let examples = first
        .get("uncovered")
        .and_then(Value::as_array)
        .map(|u| {
            u.iter()
                .filter_map(Value::as_str)
                .take(3)
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();
    Result::new(cid, FAIL, format!("{total} source file(s) are outside the paths the linter runs on."))
        .evidence(evidence.into_iter().take(4).collect())
        .details(json!({ "problems": problems }))
        .remediation(Remediation::steps(&[
            &format!("Lint is scoped to {args}, leaving {count} {language} file(s) unchecked (e.g. {examples})."),
            "Invoke the linter on the repository root instead of a subset of directories.",
        ]))
}

fn check_clean_room(ctx: &Context) -> Result {
    let cid = "clean-room-install";
    if ctx.languages.is_empty() {
        return Result::new(cid, NA, "No source language detected.");
    }
    if ctx.languages.iter().all(|l| l == "rust" || l == "shell") {
        return Result::new(cid, NA, "Cargo and shell resolve dependencies from the manifest; a clean-room job adds little here.");
    }
    let text = squeeze(
        &ctx.workflows
            .iter()
            .map(|w| w.raw.as_str())
            .collect::<Vec<_>>()
            .join(" "),
    );
    let found = ctx
        .languages
        .iter()
        .filter_map(|l| tools_for(CLEAN_ROOM, l))
        .flatten()
        .any(|pattern| text.contains(pattern));
    if found {
        return Result::new(
            cid,
            PASS,
            "A fresh-environment install of declared dependencies is present.",
        );
    }
    Result::new(cid, FAIL, "No job installs only the declared runtime dependencies in a fresh environment.")
        .remediation(Remediation::steps(&[
            "Add a job that creates a fresh environment, installs only declared runtime dependencies, and runs a smoke command.",
            "Example (Python): python -m venv .venv && .venv/bin/pip install -r requirements.txt && .venv/bin/python -c 'import mypkg'",
        ]))
}

// --------------------------------------------------------------------------
// security
// --------------------------------------------------------------------------

/// The platform's secret scanning status, as the API reported it. `None` when
/// the API did not show the setting - which is what a token without admin
/// access gets - and also when the repository has no such setting.
fn platform_secret_scanning(online: &Value) -> (Option<&str>, Option<&str>) {
    let status = |key: &str| {
        online
            .get("repo")
            .and_then(|repo| repo.get("security_and_analysis"))
            .and_then(|security| security.get(key))
            .and_then(|value| value.get("status"))
            .and_then(Value::as_str)
    };
    (
        status("secret_scanning"),
        status("secret_scanning_push_protection"),
    )
}

fn check_secret_scanning(ctx: &Context) -> Result {
    let cid = "secret-scanning";
    let (scanning, push) = platform_secret_scanning(&ctx.online);
    let hits = scan(ctx, SECRET_TOOLS, &actions_named(&["gitleaks"]));

    if scanning == Some("enabled") {
        let note = if push == Some("enabled") {
            "push protection enabled"
        } else {
            "push protection NOT enabled"
        };
        return Result::new(
            cid,
            PASS,
            format!("Platform secret scanning is enabled ({note})."),
        )
        .details(json!({ "secret_scanning": scanning, "push_protection": push }));
    }
    if let Some(hit) = hits.first() {
        return Result::new(
            cid,
            PASS,
            format!("A secret scanner runs in CI ({}).", hit.tool),
        )
        .evidence(vec![hit.evidence()])
        .details(json!({ "secret_scanning": scanning, "push_protection": push }));
    }

    let steps = [
        "Enable secret scanning and push protection in repository settings.",
        "Add gitleaks to CI as a second line of defence.",
    ];
    let fix = Remediation::steps(&steps)
        .template("github/security.yml")
        .tools(&["gitleaks"]);
    if ctx.online.get("available").and_then(Value::as_bool) != Some(true) {
        return Result::new(cid, UNKNOWN, "Secret scanning not verified (online checks not requested) and no scanner found in CI.")
            .remediation(fix.verify(ONLINE));
    }
    if unreadable(&ctx.online).contains(&"repository settings") {
        return Result::new(
            cid,
            UNKNOWN,
            "Repository settings could not be read from the GitHub API and no scanner runs in CI.",
        )
        .remediation(fix.verify(ONLINE));
    }
    if scanning.is_none() {
        // The API hides `security_and_analysis` from tokens without admin
        // access; absent is not the same as disabled.
        return Result::new(
            cid,
            UNKNOWN,
            "Repository settings do not show secret scanning (reading it needs a token with admin access) and no scanner runs in CI.",
        )
        .remediation(fix.verify(ONLINE));
    }
    Result::new(
        cid,
        FAIL,
        "Secret scanning is disabled and no scanner runs in CI.",
    )
    .details(json!({ "secret_scanning": scanning, "push_protection": push }))
    .remediation(fix)
}

fn pipe_to_shell(line: &str) -> bool {
    let Some((start, _)) = find_word(line, "curl").or_else(|| find_word(line, "wget")) else {
        return false;
    };
    let Some(pipe) = line[start..].find('|') else {
        return false;
    };
    let after = line[start + pipe + 1..].trim_start();
    let after = after.strip_prefix("sudo").map_or(after, |r| r.trim_start());
    ["sh", "bash", "zsh"].iter().any(|shell| {
        after
            .strip_prefix(shell)
            .is_some_and(|tail| tail.chars().next().is_none_or(|c| !is_word(c)))
    })
}

fn moves_into_bin(line: &str) -> bool {
    ["cp", "mv"].iter().any(|cmd| {
        find_word(line, cmd).is_some_and(|(start, _)| find_word(&line[start..], "bin").is_some())
    })
}

fn executes(text: &str) -> bool {
    has_tokens(text, &["chmod", "+x"])
        || has_tokens(text, &["install", "-m"])
        || has_tokens(text, &["tar", "-x"])
        || has_word(text, "unzip")
        || text
            .lines()
            .any(|line| pipe_to_shell(line) || moves_into_bin(line))
}

fn verifies(text: &str) -> bool {
    has_tokens(text, &["sha256sum", "-c"])
        || has_tokens(text, &["shasum", "-c"])
        || has_tokens(text, &["gpg", "--verify"])
        || has_tokens(text, &["cosign", "verify"])
        || has_tokens(text, &["openssl", "dgst"])
        || text.lines().any(|line| {
            let Some((_, end)) = find_word(line, "sha256sum") else {
                return false;
            };
            let rest = line[end..].trim_start();
            if rest.is_empty() || rest.starts_with('|') {
                return false;
            }
            let Some(pipe) = rest.find('|') else {
                return false;
            };
            let after = rest[pipe + 1..].trim_start();
            ["grep", "awk", "read", "cut"].iter().any(|tool| {
                after
                    .strip_prefix(tool)
                    .is_some_and(|tail| tail.chars().next().is_none_or(|c| !is_word(c)))
            })
        })
}

/// A `curl`/`wget` line that writes to a file whose name contains `/` or starts with `$`.
fn downloads_to_file(line: &str) -> bool {
    let Some((_, end)) = find_word(line, "curl").or_else(|| find_word(line, "wget")) else {
        return false;
    };
    let tokens: Vec<&str> = line[end..].split_whitespace().collect();
    tokens.windows(2).any(|pair| {
        matches!(pair[0], "-o" | "-O" | "--output") && {
            let target = pair[1].trim_start_matches(['"', '\'']);
            target.contains('/') || target.starts_with('$')
        }
    })
}

/// Blank out shell comment lines, preserving line numbers.
fn code_only(text: &str) -> String {
    text.lines()
        .map(|line| {
            if line.trim_start().starts_with('#') {
                ""
            } else {
                line
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn check_installer_integrity(ctx: &Context) -> Result {
    let cid = "installer-integrity";
    let mut scripts: Vec<String> = ctx
        .files
        .iter()
        .filter(|f| f.ends_with(".sh") || f.ends_with(".bash"))
        .cloned()
        .collect();
    for script in shebang_scripts(&ctx.root, &ctx.files) {
        if !scripts.contains(&script) {
            scripts.push(script);
        }
    }
    scripts.sort();
    if scripts.is_empty() {
        return Result::new(cid, NA, "No shell scripts found.");
    }

    let mut piped = Vec::new();
    let mut problems = Vec::new();
    for rel in &scripts {
        let Some(raw) = read_text(&ctx.root.join(rel)) else {
            continue;
        };
        let text = code_only(&raw);
        if !has_word(&text, "curl") && !has_word(&text, "wget") {
            continue;
        }
        if let Some((line, text)) = find_line(&text, pipe_to_shell) {
            piped.push(Evidence::at(
                rel.clone(),
                line,
                text.chars().take(160).collect::<String>(),
            ));
            continue;
        }
        if !executes(&text) || verifies(&text) {
            continue;
        }
        let found = find_line(&text, downloads_to_file)
            .or_else(|| find_line(&text, |l| has_word(l, "curl") || has_word(l, "wget")));
        let evidence = match found {
            Some((line, text)) => Evidence::at(
                rel.clone(),
                line,
                text.chars().take(160).collect::<String>(),
            ),
            None => Evidence::file(rel.clone()),
        };
        problems.push(evidence);
    }

    if piped.is_empty() && problems.is_empty() {
        return Result::new(
            cid,
            PASS,
            format!(
                "{} shell script(s) checked; downloaded artifacts are verified.",
                scripts.len()
            ),
        );
    }
    let mut parts = Vec::new();
    if !piped.is_empty() {
        parts.push(format!(
            "{} script(s) pipe a download straight into a shell",
            piped.len()
        ));
    }
    if !problems.is_empty() {
        parts.push(format!(
            "{} script(s) download and execute an artifact without verifying it",
            problems.len()
        ));
    }
    let mut evidence = piped;
    evidence.extend(problems);
    Result::new(cid, FAIL, format!("{}.", capitalize(&parts.join("; "))))
        .evidence(evidence.into_iter().take(8).collect())
        .remediation(Remediation::steps(&[
            "Download a checksum or signature file alongside the artifact and verify it before installing.",
            "Never pipe a download directly into a shell.",
            "Example: curl -fsSL -o app.tar.gz URL && curl -fsSL -o SHA256SUMS URL2 && sha256sum -c SHA256SUMS",
        ]))
}

// --------------------------------------------------------------------------
// supply chain
// --------------------------------------------------------------------------

const LOCKS: &[(&str, &[&str])] = &[
    (
        "python",
        &["uv.lock", "poetry.lock", "pdm.lock", "Pipfile.lock"],
    ),
    ("rust", &["Cargo.lock"]),
    (
        "typescript",
        &[
            "package-lock.json",
            "pnpm-lock.yaml",
            "yarn.lock",
            "bun.lockb",
            "bun.lock",
        ],
    ),
    (
        "javascript",
        &[
            "package-lock.json",
            "pnpm-lock.yaml",
            "yarn.lock",
            "bun.lockb",
            "bun.lock",
        ],
    ),
];

fn all_pinned(ctx: &Context, requirements: &[String]) -> bool {
    requirements.iter().all(|rel| {
        let Some(text) = read_text(&ctx.root.join(rel)) else {
            return true;
        };
        text.lines()
            .map(|line| line.split('#').next().unwrap_or("").trim())
            .filter(|s| !s.is_empty() && !s.starts_with('-'))
            .all(|s| s.contains("==") || s.contains('@') || s.contains("://"))
    })
}

fn declares_python_dependencies(ctx: &Context) -> bool {
    for file in &ctx.files {
        match basename(file) {
            "pyproject.toml" => {
                let Some(text) = read_text(&ctx.root.join(file)) else {
                    continue;
                };
                let Ok(toml) = crate::baseline::parse_toml(&text) else {
                    continue;
                };
                let project = toml.get("project");
                let has = |key: &str| {
                    project
                        .and_then(|p| p.get(key))
                        .and_then(Value::as_array)
                        .is_some_and(|items| !items.is_empty())
                };
                if has("dependencies") {
                    return true;
                }
                let optional = project
                    .and_then(|p| p.get("optional-dependencies"))
                    .and_then(Value::as_object);
                if optional.is_some_and(|groups| {
                    groups
                        .values()
                        .any(|g| g.as_array().is_some_and(|items| !items.is_empty()))
                }) {
                    return true;
                }
            }
            "setup.py" => {
                let Some(text) = read_text(&ctx.root.join(file)) else {
                    continue;
                };
                if let Some(start) = text
                    .find("install_requires")
                    .and_then(|i| text[i..].find('[').map(|j| i + j))
                {
                    if text[start + 1..].trim_start().starts_with(']') {
                        continue;
                    }
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

fn is_binary_crate(ctx: &Context) -> bool {
    ctx.files.iter().any(|f| f.ends_with("src/main.rs"))
        || ctx
            .files
            .iter()
            .filter(|f| basename(f) == "Cargo.toml")
            .any(|f| read_text(&ctx.root.join(f)).is_some_and(|text| text.contains("[[bin]]")))
}

fn check_lockfile(ctx: &Context) -> Result {
    let cid = "lockfile-committed";
    if ctx.languages.is_empty() {
        return Result::new(cid, NA, "No source language detected.");
    }
    let basenames = ctx.basenames();
    let mut missing = Vec::new();
    let mut notes = Vec::new();
    for language in &ctx.languages {
        let Some(locks) = LOCKS
            .iter()
            .find(|(l, _)| l == language)
            .map(|(_, locks)| locks)
        else {
            continue;
        };
        if locks.iter().any(|l| basenames.contains(l)) {
            continue;
        }
        if language == "python" {
            let requirements: Vec<String> = ctx
                .files
                .iter()
                .filter(|f| basename(f).starts_with("requirements") && f.ends_with(".txt"))
                .cloned()
                .collect();
            if !requirements.is_empty() && all_pinned(ctx, &requirements) {
                notes.push("requirements pinned with ==");
            } else if requirements.is_empty() && !declares_python_dependencies(ctx) {
                notes.push("no Python dependencies declared, so nothing to lock");
            } else {
                missing.push("python (no lockfile; requirements are not fully pinned)".to_string());
            }
        } else if language == "rust" {
            if is_binary_crate(ctx) {
                missing.push("rust (Cargo.lock)".to_string());
            } else {
                notes.push("library crate: Cargo.lock is optional but recommended");
            }
        } else {
            missing.push(format!("{language} ({})", locks.join(" or ")));
        }
    }
    if !missing.is_empty() {
        return Result::new(cid, FAIL, format!("No lockfile for: {}.", missing.join("; "))).remediation(Remediation::steps(&[
            "Commit a lockfile so builds are reproducible and 'the tests passed' refers to a known dependency set.",
            "Python: uv.lock / poetry.lock, or pin every requirement with `==`.",
            "JS/TS: package-lock.json, pnpm-lock.yaml or yarn.lock.",
        ]));
    }
    let mut summary = "Lockfile or fully pinned manifest present.".to_string();
    if !notes.is_empty() {
        summary.push_str(&format!(" ({})", notes.join("; ")));
    }
    Result::new(cid, PASS, summary)
}

fn check_workflow_security(ctx: &Context) -> Result {
    let cid = "workflow-security-scan";
    if !ctx.ci.iter().any(|p| p == "github-actions") {
        return Result::new(cid, NA, "No GitHub Actions workflows.");
    }
    let hits = scan(
        ctx,
        WORKFLOW_SECURITY_TOOLS,
        &actions_named(&["zizmor", "actionlint"]),
    );
    if hits.is_empty() {
        return Result::new(cid, FAIL, "No workflow security scanner runs in CI.").remediation(
            Remediation::steps(&[
                "Add zizmor (and actionlint for syntax) to the security workflow.",
            ])
            .template("github/security.yml")
            .tools(&["zizmor", "actionlint"]),
        );
    }
    let mut names: Vec<&str> = hits.iter().map(|h| h.tool.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    Result::new(
        cid,
        PASS,
        format!("Workflow security scanner present ({}).", names.join(", ")),
    )
    .evidence(vec![hits[0].evidence()])
}

fn check_sbom(ctx: &Context) -> Result {
    let cid = "sbom";
    let hits = scan(ctx, SBOM_TOOLS, &actions_named(&["sbom"]));
    match hits.first() {
        None => Result::new(cid, FAIL, "No SBOM generation found.").remediation(
            Remediation::steps(&["Add anchore/sbom-action or syft to the release workflow."])
                .tools(&["syft"]),
        ),
        Some(hit) => Result::new(
            cid,
            PASS,
            format!("SBOM generation present ({}).", hit.tool),
        )
        .evidence(vec![hit.evidence()]),
    }
}

fn check_dependency_automation(ctx: &Context) -> Result {
    let cid = "dependency-automation";
    let candidates = [
        ".github/dependabot.yml",
        ".github/dependabot.yaml",
        "renovate.json",
        "renovate.json5",
        ".renovaterc.json",
        ".github/renovate.json",
    ];
    let mut found = candidates.iter().find(|c| ctx.has_file(c)).copied();
    if found.is_none() {
        found = ctx
            .files
            .iter()
            .find(|f| {
                basename(f) == "package.json"
                    && read_text(&ctx.root.join(f)).is_some_and(|t| t.contains("renovate"))
            })
            .map(String::as_str);
    }
    match found {
        Some(path) => Result::new(cid, PASS, format!("Dependency automation configured ({path}).")),
        None => Result::new(cid, FAIL, "No dependency update automation configured.").remediation(
            Remediation::steps(&["Add .github/dependabot.yml (or renovate.json) covering every ecosystem in the repo."])
                .tools(&["dependabot"]),
        ),
    }
}

// --------------------------------------------------------------------------
// structure (advisory)
// --------------------------------------------------------------------------

fn check_duplication(ctx: &Context) -> Result {
    let cid = "duplication";
    match scan(ctx, DUP_TOOLS, &[]).first() {
        Some(hit) => Result::new(
            cid,
            PASS,
            format!("Duplication measured ({}); advisory only.", hit.tool),
        )
        .evidence(vec![hit.evidence()]),
        None => Result::new(
            cid,
            FAIL,
            "No duplication tool configured (advisory; not graded).",
        ),
    }
}

fn check_dead_code(ctx: &Context) -> Result {
    let cid = "dead-code";
    if ctx.languages.is_empty() {
        return Result::new(cid, NA, "No source language detected.");
    }
    let tools: Vec<&str> = ctx
        .languages
        .iter()
        .filter_map(|l| tools_for(DEADCODE, l))
        .flatten()
        .copied()
        .collect();
    match scan(ctx, &tools, &[]).first() {
        Some(hit) => Result::new(
            cid,
            PASS,
            format!("Dead code measured ({}); advisory only.", hit.tool),
        )
        .evidence(vec![hit.evidence()]),
        None => Result::new(
            cid,
            FAIL,
            "No dead-code or unused-dependency tool configured (advisory; not graded).",
        ),
    }
}

// --------------------------------------------------------------------------
// process
// --------------------------------------------------------------------------

const PR_TEMPLATES: &[&str] = &[
    ".github/pull_request_template.md",
    ".github/PULL_REQUEST_TEMPLATE.md",
    "docs/pull_request_template.md",
    ".github/pull_request_template/default.md",
];

fn check_pr_template(ctx: &Context) -> Result {
    let cid = "pr-template";
    let found = PR_TEMPLATES
        .iter()
        .find(|p| ctx.has_file(p))
        .copied()
        .or_else(|| {
            ctx.files
                .iter()
                .find(|f| f.starts_with(".github/pull_request_template/"))
                .map(String::as_str)
        });
    let Some(found) = found else {
        return Result::new(cid, FAIL, "No pull request template.").remediation(Remediation::steps(&[
            "Add .github/pull_request_template.md asking for: what changed and why, how it was verified, what was explicitly not done, and which gates were skipped and why.",
        ]));
    };
    let text = read_text(&ctx.root.join(found)).unwrap_or_default();
    let length = text.trim().chars().count();
    if length < 120 {
        return Result::new(
            cid,
            FAIL,
            format!("{found} is a stub ({length} characters.)"),
        )
        .evidence(vec![Evidence::file(found)]);
    }
    Result::new(
        cid,
        PASS,
        format!("Pull request template present ({found})."),
    )
}

const AGENT_FILES: &[&str] = &[
    "AGENTS.md",
    "CLAUDE.md",
    ".cursorrules",
    ".github/copilot-instructions.md",
    ".cursor/rules",
];

fn check_agent_instructions(ctx: &Context) -> Result {
    let cid = "agent-instructions";
    let found: Vec<&str> = AGENT_FILES
        .iter()
        .filter(|f| ctx.has_file(f))
        .copied()
        .collect();
    if found.is_empty() {
        return Result::new(cid, FAIL, "No agent instructions file.").remediation(Remediation::steps(&[
            "Add AGENTS.md describing conventions.",
            "State which CI check enforces each rule that matters - instructions are guidance, not enforcement.",
        ]));
    }
    Result::new(
        cid,
        PASS,
        format!(
            "Agent instructions present ({}); guidance only, never a control.",
            found.join(", ")
        ),
    )
}

const ADR_DIRS: &[&str] = &[
    "docs/adr",
    "adr",
    "docs/decisions",
    "doc/adr",
    "docs/architecture/decisions",
];

fn check_decision_records(ctx: &Context) -> Result {
    let cid = "decision-records";
    match ADR_DIRS
        .iter()
        .find(|d| ctx.files.iter().any(|f| f.starts_with(&format!("{d}/"))))
    {
        Some(dir) => Result::new(cid, PASS, format!("Decision records present ({dir}/).")),
        None => Result::new(cid, FAIL, "No decision-record directory.").remediation(
            Remediation::steps(&["Add docs/adr/ with a one-file-per-decision template."]),
        ),
    }
}

fn check_concurrency(ctx: &Context) -> Result {
    let cid = "concurrency-cancel";
    let gha: Vec<&Workflow> = ctx.workflows.iter().filter(|w| w.is_github()).collect();
    if gha.is_empty() {
        return Result::new(cid, NA, "No GitHub Actions workflows.");
    }
    let with_concurrency = gha.iter().filter(|w| w.concurrency).count();
    if with_concurrency == 0 {
        return Result::new(cid, FAIL, "No workflow declares a concurrency group.").remediation(Remediation::steps(&[
            "Add `concurrency: {group: ${{ github.workflow }}-${{ github.ref }}, cancel-in-progress: true}`.",
        ]));
    }
    Result::new(
        cid,
        PASS,
        format!("{with_concurrency} workflow(s) declare a concurrency group."),
    )
}

// --------------------------------------------------------------------------
// dispatch
// --------------------------------------------------------------------------

/// Run one control. `None` means the control has no implementation (a gap).
pub fn check(ctx: &Context, id: &'static str) -> Option<Result> {
    let result = match id {
        "branch-protection" => check_branch_protection(ctx),
        "review-required" => check_review_required(ctx),
        "actions-pinned" => check_actions_pinned(ctx),
        "actions-current" => check_actions_current(ctx),
        "least-privilege" => check_least_privilege(ctx),
        "codeowners-gates" => check_codeowners(ctx),
        "audit-committed" => check_audit_committed(ctx),
        "ci-exists" => check_ci_exists(ctx),
        "ci-on-pull-request" => check_ci_on_pr(ctx),
        "tests-in-ci" => tool_result(
            ctx,
            id,
            TESTS,
            &[],
            "test runner",
            "pytest / cargo test / vitest / bats",
            Some("github/ci-rust.yml"),
            &[],
        ),
        "lint-in-ci" => tool_result(
            ctx,
            id,
            LINTS,
            &[],
            "linter",
            "ruff / cargo clippy / eslint / shellcheck",
            Some("github/ci-rust.yml"),
            &[],
        ),
        "typecheck-in-ci" => tool_result(
            ctx,
            id,
            TYPECHECKS,
            &[],
            "type check or build",
            "mypy / cargo check / tsc / bash -n",
            Some("github/ci-rust.yml"),
            &[],
        ),
        "lint-scope-complete" => check_lint_scope(ctx),
        "dep-declaration" => tool_result(
            ctx,
            id,
            DEP_DECL,
            &[],
            "dependency-declaration checker",
            "deptry / knip / cargo-deny",
            None,
            &["deptry", "knip", "cargo-deny"],
        ),
        "clean-room-install" => check_clean_room(ctx),
        "mutation-testing" => tool_result(
            ctx,
            id,
            MUTATION,
            &[],
            "mutation tester",
            "mutmut / cargo-mutants / stryker",
            None,
            &["mutmut", "cargo-mutants", "stryker"],
        ),
        "sast-in-ci" => {
            let actions = actions_named(&["codeql"]);
            let mut result = tool_result(
                ctx,
                id,
                SAST,
                &actions,
                "static security analyser",
                "semgrep / codeql / bandit",
                Some("github/security.yml"),
                &["semgrep", "codeql", "bandit"],
            );
            if result.status == FAIL && ctx.languages == ["rust"] {
                result.details["note"] = json!("Rust SAST is thin: CodeQL does not support Rust and Semgrep's Rust rules are limited. cargo-deny (advisories/bans) plus clippy are the practical floor.");
            }
            result
        }
        "secret-scanning" => check_secret_scanning(ctx),
        "dep-vuln-scan" => {
            let actions = actions_named(&["dependency-review", "trivy"]);
            tool_result(
                ctx,
                id,
                VULN,
                &actions,
                "dependency vulnerability scanner",
                "pip-audit / cargo-audit / osv-scanner / npm audit / dependency-review-action",
                Some("github/security.yml"),
                &["pip-audit", "cargo-audit", "osv-scanner"],
            )
        }
        "installer-integrity" => check_installer_integrity(ctx),
        "lockfile-committed" => check_lockfile(ctx),
        "workflow-security-scan" => check_workflow_security(ctx),
        "sbom" => check_sbom(ctx),
        "dependency-automation" => check_dependency_automation(ctx),
        "duplication" => check_duplication(ctx),
        "dead-code" => check_dead_code(ctx),
        "pr-template" => check_pr_template(ctx),
        "agent-instructions" => check_agent_instructions(ctx),
        "decision-records" => check_decision_records(ctx),
        "concurrency-cancel" => check_concurrency(ctx),
        _ => return None,
    };
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ruleset with everything the bar asks for, and a review requirement.
    fn full_ruleset() -> Value {
        serde_json::json!({
            "enforcement": "active",
            "target": "branch",
            "conditions": { "ref_name": { "include": ["~DEFAULT_BRANCH"], "exclude": [] } },
            "bypass_actors": [],
            "rules": [
                { "type": "deletion" },
                { "type": "non_fast_forward" },
                { "type": "pull_request", "parameters": { "required_approving_review_count": 1 } },
                { "type": "required_status_checks", "parameters": { "required_status_checks": [{ "context": "x" }] } }
            ]
        })
    }

    /// The bar's five requirements, then whether a review is required.
    fn provided(rulesets: &[Value]) -> Option<([bool; 5], bool)> {
        Provided::from_rulesets(rulesets, "main").map(|p| (p.requirements(), p.review()))
    }

    #[test]
    fn the_shipped_ruleset_meets_the_bar() {
        let ruleset: Value = serde_json::from_str(include_str!("../templates/github/ruleset.json"))
            .expect("valid JSON");
        assert_eq!(provided(&[ruleset]), Some(([true; 5], true)));
        assert_eq!(provided(&[full_ruleset()]), Some(([true; 5], true)));
    }

    #[test]
    fn zero_required_reviews_still_meets_the_bar() {
        let mut solo = full_ruleset();
        solo["rules"][2]["parameters"]["required_approving_review_count"] = serde_json::json!(0);
        assert_eq!(provided(&[solo]), Some(([true; 5], false)));

        let mut direct_pushes = full_ruleset();
        direct_pushes["rules"] = serde_json::json!([
            { "type": "deletion" },
            { "type": "non_fast_forward" },
            { "type": "required_status_checks", "parameters": { "required_status_checks": [{ "context": "x" }] } }
        ]);
        assert_eq!(
            provided(&[direct_pushes]),
            Some(([true, false, true, true, true], false))
        );
    }

    #[test]
    fn rulesets_are_judged_on_their_settings() {
        let weak = vec![serde_json::json!({
            "enforcement": "active",
            "rules": [
                { "type": "pull_request", "parameters": { "required_approving_review_count": 0 } },
                { "type": "required_status_checks", "parameters": { "required_status_checks": [] } }
            ]
        })];
        assert_eq!(
            provided(&weak),
            Some(([false, true, false, false, true], false))
        );

        // Nothing covering the branch means nothing granted as a bypass either.
        let disabled = vec![serde_json::json!({ "enforcement": "disabled", "rules": [] })];
        assert_eq!(
            provided(&disabled),
            Some(([false, false, false, false, true], false))
        );
        assert_eq!(
            provided(&[]),
            Some(([false, false, false, false, true], false))
        );
    }

    #[test]
    fn a_ruleset_with_a_bypass_list_does_not_pass() {
        let mut ruleset = full_ruleset();
        ruleset["bypass_actors"] =
            serde_json::json!([{ "actor_type": "RepositoryAdmin", "bypass_mode": "always" }]);
        assert_eq!(
            provided(&[ruleset]),
            Some(([true, true, true, true, false], true))
        );

        let mut unprotected = full_ruleset();
        unprotected["rules"] = serde_json::json!([{ "type": "pull_request", "parameters": { "required_approving_review_count": 1 } }]);
        assert_eq!(
            provided(&[unprotected]),
            Some(([false, true, false, false, true], true))
        );
    }

    #[test]
    fn classic_protection_is_read_from_its_settings() {
        let strict = serde_json::json!({
            "required_status_checks": ["ci"],
            "pull_request_required": true,
            "required_approving_review_count": 1,
            "allow_force_pushes": false,
            "allow_deletions": false,
            "enforce_admins": true
        });
        let provided = Provided::from_protection(&strict);
        assert_eq!(provided.requirements(), [true; 5]);
        assert!(provided.review());

        let lax = serde_json::json!({
            "required_status_checks": [],
            "pull_request_required": false,
            "required_approving_review_count": 0,
            "allow_force_pushes": true,
            "allow_deletions": true,
            "enforce_admins": false
        });
        let provided = Provided::from_protection(&lax);
        assert_eq!(provided.requirements(), [false; 5]);
        assert!(!provided.review());
    }

    #[test]
    fn the_review_ladder_counts_its_rungs() {
        let solo = Provided {
            pull_request: true,
            status_checks: true,
            ..Provided::default()
        };
        let team = Provided {
            approvals: 1,
            dismiss_stale: true,
            code_owner_review: true,
            ..solo
        };
        let hardened = Provided {
            approvals: 2,
            last_push_approval: true,
            ..team
        };
        let nothing = Some(Provided::default());

        assert_eq!(review_rung(&Some(solo), &nothing, true), Some(1));
        assert_eq!(review_rung(&Some(solo), &nothing, false), Some(0));
        assert_eq!(review_rung(&Some(team), &nothing, true), Some(2));
        assert_eq!(review_rung(&Some(hardened), &nothing, true), Some(3));

        // One approving review without the other settings is still the solo rung.
        let half = Provided {
            approvals: 1,
            ..solo
        };
        assert_eq!(review_rung(&Some(half), &nothing, true), Some(1));

        // Either source can lift a rung; an unreadable source leaves it open.
        assert_eq!(review_rung(&nothing, &Some(team), true), Some(2));
        assert_eq!(review_rung(&Some(team), &None, true), None);
    }

    #[test]
    fn ref_patterns_are_matched_as_github_matches_them() {
        for pattern in [
            "~DEFAULT_BRANCH",
            "~ALL",
            "refs/heads/main",
            "main",
            "refs/heads/*",
            "refs/heads/**",
            "refs/heads/m*",
        ] {
            assert_eq!(ref_selects(pattern, "main"), Some(true), "{pattern}");
        }
        for pattern in ["refs/heads/other", "refs/heads/release/*", "refs/heads/dev"] {
            assert_eq!(ref_selects(pattern, "main"), Some(false), "{pattern}");
        }
        assert_eq!(ref_selects("refs/heads/*", "release/v1"), Some(false));
        assert_eq!(ref_selects("refs/heads/**", "release/v1"), Some(true));
        assert_eq!(ref_selects("refs/heads/[mn]ain", "main"), None);
        assert_eq!(ref_selects("refs/heads/release**", "main"), None);
        assert_eq!(ref_selects("refs/heads/**/main", "main"), Some(true));
    }

    #[test]
    fn coverage_reads_include_and_exclude() {
        let with = |include: Value, exclude: Value| {
            let mut ruleset = full_ruleset();
            ruleset["conditions"] =
                serde_json::json!({ "ref_name": { "include": include, "exclude": exclude } });
            provided(&[ruleset])
        };
        let covering = Some(([true; 5], true));
        let not_covering = Some(([false, false, false, false, true], false));
        assert_eq!(
            with(
                serde_json::json!(["refs/heads/main"]),
                serde_json::json!([])
            ),
            covering
        );
        assert_eq!(
            with(serde_json::json!(["~ALL"]), serde_json::json!([])),
            covering
        );
        assert_eq!(
            with(
                serde_json::json!(["~ALL"]),
                serde_json::json!(["refs/heads/main"])
            ),
            not_covering
        );
        assert_eq!(
            with(serde_json::json!(["release/*"]), serde_json::json!([])),
            not_covering
        );
        assert_eq!(
            with(
                serde_json::json!(["refs/heads/[mn]ain"]),
                serde_json::json!([])
            ),
            None
        );
    }

    #[test]
    fn unreadable_endpoints_are_listed() {
        let data = serde_json::json!({ "unreadable": ["ruleset 12", "repository settings"] });
        assert_eq!(unreadable(&data), vec!["ruleset 12", "repository settings"]);
        assert!(unreadable(&serde_json::json!({})).is_empty());
    }

    #[test]
    fn platform_secret_scanning_distinguishes_hidden_from_disabled() {
        let hidden = serde_json::json!({ "repo": { "security_and_analysis": null } });
        assert_eq!(platform_secret_scanning(&hidden), (None, None));

        let missing = serde_json::json!({ "repo": {} });
        assert_eq!(platform_secret_scanning(&missing), (None, None));

        let disabled = serde_json::json!({
            "repo": { "security_and_analysis": {
                "secret_scanning": { "status": "disabled" },
                "secret_scanning_push_protection": { "status": "disabled" }
            } }
        });
        assert_eq!(
            platform_secret_scanning(&disabled),
            (Some("disabled"), Some("disabled"))
        );
    }

    #[test]
    fn sha_pinning() {
        assert!(is_sha_pinned(
            "actions/checkout@11bd71901bbe5b1630ceea73d27597364c9af683"
        ));
        assert!(!is_sha_pinned("actions/checkout@v4"));
        assert!(!is_sha_pinned(
            "actions/checkout@11bd71901bbe5b1630ceea73d27597364c9af68"
        ));
        assert!(!is_sha_pinned("actions/checkout"));
    }

    #[test]
    fn uses_references() {
        assert_eq!(
            uses_reference("      - uses: actions/checkout@v4 # v4.2.2"),
            Some("actions/checkout@v4")
        );
        assert_eq!(
            uses_reference("        uses: ./local-action"),
            Some("./local-action")
        );
        assert_eq!(uses_reference("      - run: echo uses:"), None);
    }

    #[test]
    fn codeowners_semantics() {
        assert!(codeowner_matches("src/main.rs", "*"));
        assert!(codeowner_matches(".github/workflows/ci.yml", "/.github/"));
        assert!(codeowner_matches("tests/cli.rs", "/tests/"));
        assert!(codeowner_matches("tests/cli.rs", "*.rs"));
        assert!(!codeowner_matches("src/main.rs", "/tests/"));
    }

    #[test]
    fn installer_heuristics() {
        assert!(pipe_to_shell(
            "curl -fsSL https://example.com/install.sh | sh"
        ));
        assert!(pipe_to_shell("wget -qO- https://example.com/x | sudo bash"));
        assert!(!pipe_to_shell("curl -fsSL https://example.com/x -o /tmp/x"));
        assert!(executes("chmod +x ./goodbar"));
        assert!(executes("cp ./goodbar /usr/local/bin/goodbar"));
        assert!(!executes("echo hello"));
        assert!(verifies("sha256sum -c SHA256SUMS"));
        assert!(verifies("sha256sum goodbar.tar.gz | grep -q abc123"));
        assert!(!verifies("echo verified"));
        assert!(downloads_to_file(
            "curl -fsSL -o /tmp/goodbar.tar.gz https://example.com/x"
        ));
        assert!(!downloads_to_file("curl -fsSL https://example.com/x"));
    }

    #[test]
    fn lint_scope_coverage() {
        let args = vec!["src/".to_string(), "tests/".to_string()];
        assert!(covered("src/main.rs", &args));
        assert!(covered("tests/cli.rs", &args));
        assert!(!covered("obtain_refresh_token.py", &args));
        assert!(covered("anything", &[".".to_string()]));
        assert!(covered("src/a.rs", &["src/*".to_string()]));
    }
}
