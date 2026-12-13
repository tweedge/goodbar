"""Control implementations. Every check is static: no code is executed.

Each check returns a ``Result`` with a status, a one-line summary, file/line
evidence, and - when it fails - a remediation the agent can act on.
"""

from __future__ import annotations

import fnmatch
import re
from dataclasses import dataclass
from pathlib import Path
from typing import Callable, Iterable

from .detect import LANG_SUFFIXES
from .model import FAIL, NA, PASS, UNKNOWN, Context, Evidence, Remediation, Result, Workflow
from .util import command_regex, extract_args, find_line, read_text, strip_yaml_key

# --------------------------------------------------------------------------
# tool patterns per language
# --------------------------------------------------------------------------

TESTS: dict[str, list[str]] = {
    "python": ["pytest", "py.test", "tox", "nox", "python -m pytest", "python -m unittest"],
    "rust": ["cargo test", "cargo nextest"],
    "typescript": ["vitest", "jest", "npm test", "npm run test", "pnpm test", "yarn test", "node --test"],
    "javascript": ["vitest", "jest", "npm test", "npm run test", "pnpm test", "yarn test", "node --test"],
    "shell": ["bats", "shellspec"],
}

LINTS: dict[str, list[str]] = {
    "python": ["ruff", "flake8", "pylint", "pyflakes"],
    "rust": ["cargo clippy"],
    "typescript": ["eslint", "biome"],
    "javascript": ["eslint", "biome"],
    "shell": ["shellcheck"],
}

TYPECHECKS: dict[str, list[str]] = {
    "python": ["mypy", "pyright", "pyre"],
    "rust": ["cargo check", "cargo build", "cargo clippy"],
    "typescript": ["tsc", "typescript"],
    "javascript": ["tsc", "typescript"],
    "shell": ["bash -n", "sh -n", "dash -n"],
}

SAST: dict[str, list[str]] = {
    "python": ["semgrep", "bandit", "codeql"],
    "rust": ["semgrep"],
    "typescript": ["semgrep", "codeql"],
    "javascript": ["semgrep", "codeql"],
    "shell": ["semgrep", "shellcheck"],
}

VULN: dict[str, list[str]] = {
    "python": ["pip-audit", "safety", "osv-scanner"],
    "rust": ["cargo audit", "cargo deny", "osv-scanner"],
    "typescript": ["npm audit", "osv-scanner", "yarn audit", "pnpm audit"],
    "javascript": ["npm audit", "osv-scanner", "yarn audit", "pnpm audit"],
    "shell": ["osv-scanner"],
}

DEP_DECL: dict[str, list[str]] = {
    "python": ["deptry"],
    "rust": ["cargo deny", "cargo udeps"],
    "typescript": ["knip", "depcheck"],
    "javascript": ["knip", "depcheck"],
}

DEADCODE: dict[str, list[str]] = {
    "python": ["vulture"],
    "rust": ["cargo udeps"],
    "typescript": ["knip", "ts-prune"],
    "javascript": ["knip", "ts-prune"],
}

MUTATION: dict[str, list[str]] = {
    "python": ["mutmut", "cosmic-ray"],
    "rust": ["cargo mutants"],
    "typescript": ["stryker"],
    "javascript": ["stryker"],
}

# action-based tools (matched on `uses:` lines)
ACTIONS: dict[str, str] = {
    "codeql": r"uses:\s*github/codeql-action/",
    "zizmor": r"uses:\s*zizmorcore/zizmor-action",
    "actionlint": r"uses:\s*rhysd/actionlint",
    "gitleaks": r"uses:\s*gitleaks/gitleaks-action",
    "dependency-review": r"uses:\s*actions/dependency-review-action",
    "sbom": r"uses:\s*anchore/sbom-action",
    "trivy": r"uses:\s*aquasecurity/trivy-action",
    "scorecard": r"uses:\s*ossf/scorecard-action",
}

SECRET_TOOLS = ["gitleaks", "trufflehog", "detect-secrets"]
WORKFLOW_SECURITY_TOOLS = ["zizmor", "actionlint"]
SBOM_TOOLS = ["syft", "cyclonedx", "cdxgen"]
DUP_TOOLS = ["jscpd", "simian"]


@dataclass
class Hit:
    tool: str
    workflow: str
    line: int
    text: str
    on_pr: bool


def scan(ctx: Context, tools: Iterable[str], actions: dict[str, str] | None = None) -> list[Hit]:
    """Find tool invocations in workflow command text and `uses:` references."""
    rxs = [(t, command_regex(t)) for t in tools]
    hits: list[Hit] = []
    seen: set[tuple[str, str]] = set()
    for wf in ctx.workflows:
        for i, line in enumerate(wf.raw.splitlines(), 1):
            stripped = line.strip()
            if stripped.startswith("#"):
                continue
            candidate = strip_yaml_key(line)
            for name, rx in rxs:
                if rx.search(candidate) and (name, wf.path) not in seen:
                    seen.add((name, wf.path))
                    hits.append(Hit(name, wf.path, i, stripped, wf.on_pull_request))
            if actions:
                for name, pat in actions.items():
                    if re.search(pat, line) and (name, wf.path) not in seen:
                        seen.add((name, wf.path))
                        hits.append(Hit(name, wf.path, i, stripped, wf.on_pull_request))
    return hits


def _ev(hit: Hit) -> Evidence:
    return Evidence(file=hit.workflow, line=hit.line, text=hit.text[:200])


def _per_language(ctx: Context, mapping: dict[str, list[str]], actions: dict[str, str] | None = None) -> tuple[dict[str, list[Hit]], list[str]]:
    found: dict[str, list[Hit]] = {}
    missing: list[str] = []
    for lang in ctx.languages:
        tools = mapping.get(lang)
        if not tools:
            continue
        hits = scan(ctx, tools, actions)
        if hits:
            found[lang] = hits
        else:
            missing.append(lang)
    return found, missing


def _tool_result(
    ctx: Context,
    control_id: str,
    mapping: dict[str, list[str]],
    *,
    actions: dict[str, str] | None = None,
    noun: str,
    examples: str,
    template: str | None = None,
    tools: list[str] | None = None,
) -> Result:
    if not ctx.languages:
        return Result(control_id, NA, "No source language detected; nothing to check.")
    found, missing = _per_language(ctx, mapping, actions)
    if missing and not found:
        return Result(
            control_id,
            FAIL,
            f"No {noun} found in CI for: {', '.join(missing)} (expected one of: {examples}).",
            remediation=Remediation(
                steps=[f"Add a {noun} job for {', '.join(missing)} - expected one of: {examples}."],
                template=template,
                tools=tools or [],
            ),
        )
    pr_missing = [lang for lang, hits in found.items() if not any(h.on_pr for h in hits)]
    evidence = [_ev(h) for hits in found.values() for h in hits[:2]][:6]
    if pr_missing:
        return Result(
            control_id,
            FAIL,
            f"{noun.capitalize()} runs for {', '.join(pr_missing)} but not on pull requests.",
            evidence=evidence,
            remediation=Remediation(
                steps=["Add `pull_request:` to the `on:` block of the workflow that runs this check."],
                template=template,
            ),
        )
    if missing:
        return Result(
            control_id,
            FAIL,
            f"No {noun} found in CI for: {', '.join(missing)} (expected one of: {examples}).",
            evidence=evidence,
            remediation=Remediation(
                steps=[f"Add a {noun} job for {', '.join(missing)} - expected one of: {examples}."],
                template=template,
                tools=tools or [],
            ),
        )
    summary = ", ".join(f"{lang}: {hits[0].tool}" for lang, hits in found.items())
    return Result(control_id, PASS, f"{noun.capitalize()} runs on pull requests ({summary}).", evidence=evidence)


def _line_of(raw: str, pattern: str) -> int | None:
    found = find_line(raw, pattern, flags=re.MULTILINE)
    return found[0] if found else None


# --------------------------------------------------------------------------
# governance
# --------------------------------------------------------------------------


def check_branch_protection(ctx: Context) -> Result:
    cid = "branch-protection"
    data = ctx.online or {}
    if not data.get("available"):
        reason = data.get("reason", "online checks not requested")
        return Result(
            cid,
            UNKNOWN,
            f"Branch protection not verified ({reason}). Re-run with --online.",
            details={"verify_command": "gh api repos/OWNER/REPO/branches/BRANCH/protection"},
            remediation=Remediation(
                steps=[
                    "Re-run the audit with --online to read branch protection.",
                    "Enable required status checks and at least one approving review on the default branch.",
                ],
                verify="python -m lowbar audit . --online",
            ),
        )
    prot = data.get("protection")
    rulesets = data.get("rulesets") or []
    if prot is None and not rulesets:
        return Result(
            cid,
            FAIL,
            "No branch protection and no rulesets on the default branch.",
            details={"default_branch": data.get("default_branch"), "owner_repo": data.get("owner_repo")},
            remediation=Remediation(
                steps=[
                    "Enable branch protection on the default branch (or an org ruleset).",
                    "Require status checks to pass, require >=1 approving review, dismiss stale reviews.",
                    "Enable 'Require review from Code Owners' if CODEOWNERS exists.",
                ],
                verify="python -m lowbar audit . --online",
            ),
        )
    problems: list[str] = []
    if prot is not None:
        checks = prot.get("required_status_checks") or []
        if not checks:
            problems.append("no required status checks")
        if not prot.get("required_approving_review_count"):
            problems.append("no required approving review")
        if prot.get("allow_force_pushes"):
            problems.append("force pushes allowed")
        if prot.get("allow_deletions"):
            problems.append("branch deletion allowed")
    else:
        active = [r for r in rulesets if r.get("enforcement") == "active"]
        if not any("required_status_checks" in (r.get("rules") or []) for r in active):
            problems.append("no ruleset requires status checks")
        if not any("pull_request" in (r.get("rules") or []) for r in active):
            problems.append("no ruleset requires a pull request review")
    if problems:
        return Result(
            cid,
            FAIL,
            "Branch protection is incomplete: " + "; ".join(problems) + ".",
            details={"protection": prot, "rulesets": rulesets},
            remediation=Remediation(
                steps=[
                    "Require status checks to pass before merging.",
                    "Require at least one approving review and dismiss stale reviews.",
                    "Disable force pushes and branch deletion on the default branch.",
                ],
                verify="python -m lowbar audit . --online",
            ),
        )
    return Result(
        cid,
        PASS,
        "Default branch requires status checks and an approving review.",
        details={"protection": prot, "rulesets": rulesets},
    )


_SHA = re.compile(r"@[0-9a-f]{40}$")
_USES = re.compile(r"^\s*(?:-\s*)?uses:\s*(.+?)\s*$")


def check_actions_pinned(ctx: Context) -> Result:
    cid = "actions-pinned"
    gha = [w for w in ctx.workflows if w.platform == "github-actions"]
    if not gha:
        return Result(cid, NA, "No GitHub Actions workflows.")
    unpinned: list[Evidence] = []
    total = 0
    for wf in gha:
        for i, line in enumerate(wf.raw.splitlines(), 1):
            m = _USES.match(line)
            if not m:
                continue
            ref = m.group(1).split("#", 1)[0].strip().strip("'\"")
            if not ref or ref.startswith("./") or ref.startswith(".\\"):
                continue
            total += 1
            ok = "@sha256:" in ref if ref.startswith("docker://") else bool(_SHA.search(ref))
            if not ok:
                unpinned.append(Evidence(file=wf.path, line=i, text=ref))
    if unpinned:
        return Result(
            cid,
            FAIL,
            f"{len(unpinned)} of {total} action references are not pinned to a commit SHA.",
            evidence=unpinned[:8],
            details={"unpinned": len(unpinned), "total": total},
            remediation=Remediation(
                steps=[
                    "Pin every action to a 40-character commit SHA and keep the version in a comment.",
                    "Resolve a tag with: gh api repos/OWNER/REPO/commits/TAG --jq .sha",
                ],
                template="github/security.yml",
            ),
        )
    return Result(cid, PASS, f"All {total} action references are pinned to commit SHAs.")


def check_least_privilege(ctx: Context) -> Result:
    cid = "least-privilege"
    gha = [w for w in ctx.workflows if w.platform == "github-actions"]
    if not gha:
        return Result(cid, NA, "No GitHub Actions workflows.")
    problems: list[Evidence] = []
    notes: list[str] = []
    for wf in gha:
        top = wf.permissions
        if top is None:
            problems.append(Evidence(file=wf.path, line=_line_of(wf.raw, r"^on:") or 1, text="no top-level permissions block"))
            continue
        if isinstance(top, str):
            if top.strip() == "write-all":
                problems.append(Evidence(file=wf.path, line=_line_of(wf.raw, r"^permissions:") or 1, text="permissions: write-all"))
            continue
        if isinstance(top, dict) and wf.on_pull_request:
            writes = [k for k, v in top.items() if isinstance(v, str) and v.strip() == "write"]
            if writes:
                problems.append(
                    Evidence(
                        file=wf.path,
                        line=_line_of(wf.raw, r"^permissions:") or 1,
                        text="workflow-level write on a pull_request workflow: " + ", ".join(writes),
                    )
                )
        for job in wf.jobs.values():
            if isinstance(job.permissions, dict) and wf.on_pull_request:
                writes = [k for k, v in job.permissions.items() if isinstance(v, str) and v.strip() == "write"]
                if writes:
                    notes.append(f"{wf.path}: job '{job.key}' grants write ({', '.join(writes)}) on a pull_request workflow")
        if "pull_request_target" in wf.triggers and re.search(r"ref:\s*\$\{\{\s*github\.event\.pull_request\.head", wf.raw):
            problems.append(
                Evidence(
                    file=wf.path,
                    line=_line_of(wf.raw, r"pull_request_target") or 1,
                    text="pull_request_target with a checkout of the pull request head",
                )
            )
    if problems:
        return Result(
            cid,
            FAIL,
            f"{len(problems)} workflow(s) do not declare least-privilege permissions.",
            evidence=problems[:8],
            details={"notes": notes},
            remediation=Remediation(
                steps=[
                    "Add a top-level `permissions: {contents: read}` to every workflow.",
                    "Grant extra scopes per job, and never on pull_request-triggered workflows.",
                    "Avoid pull_request_target with a checkout of the PR head.",
                ],
                template="github/security.yml",
            ),
        )
    return Result(cid, PASS, "Workflows declare explicit least-privilege permissions.", details={"notes": notes})


_CODEOWNER_PATHS = (".github/CODEOWNERS", "CODEOWNERS", "docs/CODEOWNERS")


def _codeowners_rules(text: str) -> list[tuple[str, list[str]]]:
    rules: list[tuple[str, list[str]]] = []
    for line in text.splitlines():
        line = line.split("#", 1)[0].strip()
        if not line:
            continue
        parts = line.split()
        if len(parts) < 2:
            continue
        rules.append((parts[0], parts[1:]))
    return rules


def _codeowner_matches(path: str, pattern: str) -> bool:
    if pattern == "*":
        return True
    if pattern.startswith("/"):
        pattern = pattern[1:]
    if pattern.endswith("/"):
        return path.startswith(pattern) or path == pattern.rstrip("/")
    if "*" in pattern or "?" in pattern:
        if fnmatch.fnmatch(path, pattern) or fnmatch.fnmatch(path, pattern + "/*"):
            return True
        return path.startswith(pattern.split("*", 1)[0].rstrip("/") + "/")
    return path == pattern or path.startswith(pattern.rstrip("/") + "/")


def _owner_for(path: str, rules: list[tuple[str, list[str]]]) -> list[str] | None:
    """CODEOWNERS semantics: the last matching rule wins."""
    owner = None
    for pattern, owners in rules:
        if _codeowner_matches(path, pattern):
            owner = owners
    return owner


def _test_paths(ctx: Context) -> list[str]:
    out: list[str] = []
    for f in ctx.files:
        base = Path(f).name
        if (
            f.startswith(("tests/", "test/", "__tests__/", "spec/"))
            or base.startswith("test_")
            or base.endswith(("_test.py", "_test.rs", ".test.ts", ".test.js", ".spec.ts", ".spec.js", ".bats"))
        ):
            out.append(f)
    return out


def check_codeowners(ctx: Context) -> Result:
    cid = "codeowners-gates"
    found = next((p for p in _CODEOWNER_PATHS if p in ctx.files), None)
    if not found:
        return Result(
            cid,
            FAIL,
            "No CODEOWNERS file.",
            remediation=Remediation(
                steps=[
                    "Create .github/CODEOWNERS with rules covering .github/ and the test directories (or a catch-all '*').",
                    "Enable 'Require review from Code Owners' in branch protection.",
                ]
            ),
        )
    text = read_text(ctx.root / found) or ""
    rules = _codeowners_rules(text)
    if not rules:
        return Result(cid, FAIL, f"{found} contains no rules.", evidence=[Evidence(file=found)])
    targets: list[str] = []
    ci_file = next((f for f in ctx.files if f.startswith(".github/workflows/") or f == ".gitlab-ci.yml"), None)
    if ci_file:
        targets.append(ci_file)
    targets.extend(_test_paths(ctx)[:2])
    uncovered = [t for t in targets if not _owner_for(t, rules)]
    if uncovered:
        return Result(
            cid,
            FAIL,
            f"CODEOWNERS does not cover: {', '.join(uncovered)}.",
            evidence=[Evidence(file=found, line=1, text=f"{len(rules)} rule(s)")],
            details={"uncovered": uncovered, "rules": [r[0] for r in rules][:10]},
            remediation=Remediation(
                steps=[
                    f"Add rules to {found} covering {', '.join(uncovered)} (or a catch-all '*').",
                    "Enable 'Require review from Code Owners' in branch protection.",
                ]
            ),
        )
    return Result(cid, PASS, f"CODEOWNERS covers CI configuration and test paths ({found}).")


def check_audit_committed(ctx: Context) -> Result:
    cid = "audit-committed"
    path = ".lowbar/audit.json"
    if path not in ctx.files:
        return Result(
            cid,
            FAIL,
            "No committed audit record (.lowbar/audit.json).",
            remediation=Remediation(steps=["Run `python -m lowbar audit . --write` and commit .lowbar/audit.json."]),
        )
    return Result(cid, PASS, "A committed audit record exists (.lowbar/audit.json).")


# --------------------------------------------------------------------------
# correctness
# --------------------------------------------------------------------------


def check_ci_exists(ctx: Context) -> Result:
    cid = "ci-exists"
    if not ctx.workflows:
        return Result(
            cid,
            FAIL,
            "No CI configuration found.",
            remediation=Remediation(
                steps=[
                    "Copy the template for each detected language into .github/workflows/.",
                    "For GitLab, include the language template from .gitlab-ci.yml.",
                ],
                template="github/ci-python.yml",
            ),
        )
    return Result(cid, PASS, f"{len(ctx.workflows)} CI configuration file(s) found.")


def check_ci_on_pr(ctx: Context) -> Result:
    cid = "ci-on-pull-request"
    if not ctx.workflows:
        return Result(cid, FAIL, "No CI configuration found.")
    pr = [w for w in ctx.workflows if w.on_pull_request]
    if not pr:
        return Result(
            cid,
            FAIL,
            "No workflow is triggered by pull requests.",
            evidence=[
                Evidence(file=w.path, line=_line_of(w.raw, r"^on:") or 1, text="triggers: " + ", ".join(w.triggers))
                for w in ctx.workflows[:3]
            ],
            remediation=Remediation(steps=["Add `pull_request:` to the `on:` block of the workflow that runs the required checks."]),
        )
    return Result(cid, PASS, f"{len(pr)} workflow(s) run on pull requests.", evidence=[Evidence(file=w.path) for w in pr[:3]])


def check_tests(ctx: Context) -> Result:
    return _tool_result(ctx, "tests-in-ci", TESTS, noun="test runner", examples="pytest / cargo test / vitest / bats", template="github/ci-python.yml")


def check_lint(ctx: Context) -> Result:
    return _tool_result(ctx, "lint-in-ci", LINTS, noun="linter", examples="ruff / cargo clippy / eslint / shellcheck", template="github/ci-python.yml")


def check_typecheck(ctx: Context) -> Result:
    return _tool_result(ctx, "typecheck-in-ci", TYPECHECKS, noun="type check or build", examples="mypy / cargo check / tsc / bash -n", template="github/ci-python.yml")


def _normalize_arg(arg: str) -> str:
    a = arg.strip().strip("'\"")
    while a.startswith("./"):
        a = a[2:]
    return a.rstrip("/")


def _covered(path: str, args: list[str]) -> bool:
    for raw in args:
        a = _normalize_arg(raw)
        if a in ("", "."):
            return True
        if "*" in a or "?" in a:
            if fnmatch.fnmatch(path, a) or fnmatch.fnmatch(path, a + "/*"):
                return True
            continue
        if path == a or path.startswith(a + "/"):
            return True
    return False


def check_lint_scope(ctx: Context) -> Result:
    cid = "lint-scope-complete"
    if not ctx.languages:
        return Result(cid, NA, "No source language detected.")
    problems: list[dict[str, object]] = []
    evidence: list[Evidence] = []
    linted_any = False
    for lang in ctx.languages:
        tools = LINTS.get(lang, [])
        if not tools:
            continue
        hits = scan(ctx, tools)
        if not hits:
            continue
        linted_any = True
        args: list[str] = []
        for h in hits:
            wf = next((w for w in ctx.workflows if w.path == h.workflow), None)
            if wf is not None:
                args.extend(extract_args(wf.raw, h.tool))
        args = [a for a in args if not a.startswith("-")]
        args = list(dict.fromkeys(args))  # dedupe, keep order
        if not args:
            continue
        sources = [f for f in ctx.files if f.endswith(LANG_SUFFIXES[lang])]
        uncovered = [f for f in sources if not _covered(f, args)]
        if uncovered:
            problems.append({"language": lang, "args": args, "uncovered": uncovered[:10], "count": len(uncovered)})
            evidence.append(Evidence(file=hits[0].workflow, line=hits[0].line, text=hits[0].text[:160]))
    if not linted_any:
        return Result(cid, NA, "No linter is configured; see `lint-in-ci`.")
    if problems:
        total = sum(int(p["count"]) for p in problems)  # type: ignore[arg-type]
        first = problems[0]
        return Result(
            cid,
            FAIL,
            f"{total} source file(s) are outside the paths the linter runs on.",
            evidence=evidence[:4],
            details={"problems": problems},
            remediation=Remediation(
                steps=[
                    "Lint is scoped to "
                    + ", ".join(str(a) for a in first["args"])  # type: ignore[union-attr]
                    + f", leaving {first['count']} {first['language']} file(s) unchecked (e.g. "
                    + ", ".join(first["uncovered"][:3])  # type: ignore[index]
                    + ").",
                    "Invoke the linter on the repository root instead of a subset of directories.",
                ]
            ),
        )
    return Result(cid, PASS, "The lint gate covers every source file of the detected languages.")


_CLEAN_ROOM: dict[str, list[str]] = {
    "python": [r"python3?\s+-m\s+venv", r"uv\s+venv", r"pip\s+install\s+-r\s+requirements\.txt\b", r"uv\s+sync\s+--no-dev", r"pip\s+install\s+\."],
    "typescript": [r"npm\s+ci\s+--omit=dev", r"pnpm\s+install\s+--prod", r"yarn\s+install\s+--production"],
    "javascript": [r"npm\s+ci\s+--omit=dev", r"pnpm\s+install\s+--prod"],
}


def check_clean_room(ctx: Context) -> Result:
    cid = "clean-room-install"
    if not ctx.languages:
        return Result(cid, NA, "No source language detected.")
    if set(ctx.languages) <= {"rust", "shell"}:
        return Result(cid, NA, "Cargo and shell resolve dependencies from the manifest; a clean-room job adds little here.")
    text = "\n".join(w.raw for w in ctx.workflows)
    found = any(re.search(pat, text) for lang in ctx.languages for pat in _CLEAN_ROOM.get(lang, []))
    if not found:
        return Result(
            cid,
            FAIL,
            "No job installs only the declared runtime dependencies in a fresh environment.",
            remediation=Remediation(
                steps=[
                    "Add a job that creates a fresh environment, installs only declared runtime dependencies, and runs a smoke command.",
                    "Example (Python): python -m venv .venv && .venv/bin/pip install -r requirements.txt && .venv/bin/python -c 'import mypkg'",
                ]
            ),
        )
    return Result(cid, PASS, "A fresh-environment install of declared dependencies is present.")


def check_mutation(ctx: Context) -> Result:
    return _tool_result(
        ctx,
        "mutation-testing",
        MUTATION,
        noun="mutation tester",
        examples="mutmut / cargo-mutants / stryker",
        tools=["mutmut", "cargo-mutants", "stryker"],
    )


def check_dep_declaration(ctx: Context) -> Result:
    return _tool_result(
        ctx,
        "dep-declaration",
        DEP_DECL,
        noun="dependency-declaration checker",
        examples="deptry / knip / cargo-deny",
        tools=["deptry", "knip", "cargo-deny"],
    )


# --------------------------------------------------------------------------
# security
# --------------------------------------------------------------------------


def check_sast(ctx: Context) -> Result:
    res = _tool_result(
        ctx,
        "sast-in-ci",
        SAST,
        actions={"codeql": ACTIONS["codeql"]},
        noun="static security analyser",
        examples="semgrep / codeql / bandit",
        template="github/security.yml",
        tools=["semgrep", "codeql", "bandit"],
    )
    if res.status == FAIL and set(ctx.languages) == {"rust"}:
        res.details["note"] = (
            "Rust SAST is thin: CodeQL does not support Rust and Semgrep's Rust rules are limited. "
            "cargo-deny (advisories/bans) plus clippy are the practical floor."
        )
    return res


def check_secret_scanning(ctx: Context) -> Result:
    cid = "secret-scanning"
    online = ctx.online or {}
    repo = online.get("repo") or {}
    sa = repo.get("security_and_analysis") or {}
    scanning = (sa.get("secret_scanning") or {}).get("status")
    push = (sa.get("secret_scanning_push_protection") or {}).get("status")
    hits = scan(ctx, SECRET_TOOLS, actions={"gitleaks": ACTIONS["gitleaks"]})
    if scanning == "enabled":
        note = "push protection enabled" if push == "enabled" else "push protection NOT enabled"
        return Result(cid, PASS, f"Platform secret scanning is enabled ({note}).", details={"secret_scanning": scanning, "push_protection": push})
    if hits:
        return Result(
            cid,
            PASS,
            f"A secret scanner runs in CI ({hits[0].tool}).",
            evidence=[_ev(hits[0])],
            details={"secret_scanning": scanning, "push_protection": push},
        )
    steps = [
        "Enable secret scanning and push protection in repository settings.",
        "Add gitleaks to CI as a second line of defence.",
    ]
    if not online.get("available"):
        return Result(
            cid,
            UNKNOWN,
            "Secret scanning not verified (online checks not requested) and no scanner found in CI.",
            remediation=Remediation(steps=steps, template="github/security.yml", tools=["gitleaks"], verify="python -m lowbar audit . --online"),
        )
    return Result(
        cid,
        FAIL,
        "Secret scanning is disabled and no scanner runs in CI.",
        details={"secret_scanning": scanning, "push_protection": push},
        remediation=Remediation(steps=steps, template="github/security.yml", tools=["gitleaks"]),
    )


def check_dep_vuln(ctx: Context) -> Result:
    return _tool_result(
        ctx,
        "dep-vuln-scan",
        VULN,
        actions={k: ACTIONS[k] for k in ("dependency-review", "trivy")},
        noun="dependency vulnerability scanner",
        examples="pip-audit / cargo-audit / osv-scanner / npm audit / dependency-review-action",
        template="github/security.yml",
        tools=["pip-audit", "cargo-audit", "osv-scanner"],
    )


_DOWNLOAD = re.compile(r"\b(curl|wget)\b")
_EXECUTE = re.compile(
    r"chmod\s+\+x|\|\s*(sudo\s+)?(sh|bash|zsh)\b|\binstall\s+-m|\btar\s+-x|\bunzip\b|\bcp\s+.*\bbin\b|\bmv\s+.*\bbin\b"
)
_VERIFY = re.compile(
    r"sha256sum\s+-c|shasum\s+-c|gpg\s+--verify|cosign\s+verify|openssl\s+dgst|sha256sum\s+\S+\s*\|\s*(grep|awk|read|cut)"
)
_PIPE_TO_SHELL = re.compile(r"(curl|wget)[^\n|]*\|\s*(sudo\s+)?(sh|bash|zsh)\b")


def _code_only(text: str) -> str:
    """Blank out shell comment lines, preserving line numbers."""
    out: list[str] = []
    for line in text.splitlines():
        out.append("" if line.lstrip().startswith("#") else line)
    return "\n".join(out)


def check_installer_integrity(ctx: Context) -> Result:
    cid = "installer-integrity"
    from .detect import _shebang_scripts

    scripts = sorted({f for f in ctx.files if f.endswith((".sh", ".bash"))} | set(_shebang_scripts(ctx.root, ctx.files)))
    if not scripts:
        return Result(cid, NA, "No shell scripts found.")
    problems: list[Evidence] = []
    piped: list[Evidence] = []
    for rel in scripts:
        raw = read_text(ctx.root / rel)
        if not raw:
            continue
        text = _code_only(raw)
        if not _DOWNLOAD.search(text):
            continue
        if _PIPE_TO_SHELL.search(text):
            found = find_line(text, _PIPE_TO_SHELL)
            piped.append(Evidence(file=rel, line=found[0] if found else None, text=(found[1] if found else "")[:160]))
            continue
        if not _EXECUTE.search(text):
            continue
        if _VERIFY.search(text):
            continue
        found = find_line(text, r"(curl|wget)[^\n]*\s(?:-o|-O|--output)\s+[\"']?[^\s\"']*[/$]")
        if not found:
            found = find_line(text, _DOWNLOAD)
        problems.append(Evidence(file=rel, line=found[0] if found else None, text=(found[1] if found else "")[:160]))
    if piped or problems:
        parts = []
        if piped:
            parts.append(f"{len(piped)} script(s) pipe a download straight into a shell")
        if problems:
            parts.append(f"{len(problems)} script(s) download and execute an artifact without verifying it")
        return Result(
            cid,
            FAIL,
            "; ".join(parts).capitalize() + ".",
            evidence=(piped + problems)[:8],
            remediation=Remediation(
                steps=[
                    "Download a checksum or signature file alongside the artifact and verify it before installing.",
                    "Never pipe a download directly into a shell.",
                    "Example: curl -fsSL -o app.tar.gz URL && curl -fsSL -o SHA256SUMS URL2 && sha256sum -c SHA256SUMS",
                ]
            ),
        )
    return Result(cid, PASS, f"{len(scripts)} shell script(s) checked; downloaded artifacts are verified.")


# --------------------------------------------------------------------------
# supply chain
# --------------------------------------------------------------------------

LOCKS: dict[str, tuple[str, ...]] = {
    "python": ("uv.lock", "poetry.lock", "pdm.lock", "Pipfile.lock"),
    "rust": ("Cargo.lock",),
    "typescript": ("package-lock.json", "pnpm-lock.yaml", "yarn.lock", "bun.lockb", "bun.lock"),
    "javascript": ("package-lock.json", "pnpm-lock.yaml", "yarn.lock", "bun.lockb", "bun.lock"),
}


def _all_pinned(ctx: Context, reqs: list[str]) -> bool:
    for rel in reqs:
        text = read_text(ctx.root / rel)
        if text is None:
            continue
        for line in text.splitlines():
            s = line.split("#", 1)[0].strip()
            if not s or s.startswith("-"):
                continue
            if "==" not in s and "@" not in s and "://" not in s:
                return False
    return True


def _declares_python_dependencies(ctx: Context) -> bool:
    """True if pyproject.toml (or setup.py) declares any runtime dependency."""
    for f in ctx.files:
        name = Path(f).name
        if name == "pyproject.toml":
            text = read_text(ctx.root / f) or ""
            m = re.search(r"^\s*dependencies\s*=\s*\[(.*?)\]", text, re.MULTILINE | re.DOTALL)
            if m and m.group(1).strip():
                return True
            for block in re.findall(
                r"^\s*\[project\.optional-dependencies\](.*?)(?=^\s*\[|\Z)", text, re.MULTILINE | re.DOTALL
            ):
                if re.search(r"=\s*\[(.*?)\]", block, re.DOTALL) and re.search(r"\"[^\"]+\"", block):
                    return True
        if name == "setup.py":
            text = read_text(ctx.root / f) or ""
            if re.search(r"install_requires\s*=\s*\[[^\]]*\S", text):
                return True
    return False


def _is_binary_crate(ctx: Context) -> bool:
    if any(f.endswith("src/main.rs") for f in ctx.files):
        return True
    for f in ctx.files:
        if Path(f).name == "Cargo.toml":
            text = read_text(ctx.root / f) or ""
            if "[[bin]]" in text:
                return True
    return False


def check_lockfile(ctx: Context) -> Result:
    cid = "lockfile-committed"
    if not ctx.languages:
        return Result(cid, NA, "No source language detected.")
    basenames = {Path(f).name for f in ctx.files}
    missing: list[str] = []
    notes: list[str] = []
    for lang in ctx.languages:
        locks = LOCKS.get(lang)
        if not locks:
            continue
        if any(l in basenames for l in locks):
            continue
        if lang == "python":
            reqs = [f for f in ctx.files if Path(f).name.startswith("requirements") and f.endswith(".txt")]
            if reqs and _all_pinned(ctx, reqs):
                notes.append("requirements pinned with ==")
                continue
            if not reqs and not _declares_python_dependencies(ctx):
                notes.append("no Python dependencies declared, so nothing to lock")
                continue
            missing.append("python (no lockfile; requirements are not fully pinned)")
            continue
        if lang == "rust":
            if not _is_binary_crate(ctx):
                notes.append("library crate: Cargo.lock is optional but recommended")
                continue
            missing.append("rust (Cargo.lock)")
            continue
        missing.append(f"{lang} ({' or '.join(locks)})")
    if missing:
        return Result(
            cid,
            FAIL,
            "No lockfile for: " + "; ".join(missing) + ".",
            remediation=Remediation(
                steps=[
                    "Commit a lockfile so builds are reproducible and 'the tests passed' refers to a known dependency set.",
                    "Python: uv.lock / poetry.lock, or pin every requirement with `==`.",
                    "JS/TS: package-lock.json, pnpm-lock.yaml or yarn.lock.",
                ]
            ),
        )
    return Result(cid, PASS, "Lockfile or fully pinned manifest present." + (f" ({'; '.join(notes)})" if notes else ""))


def check_workflow_security(ctx: Context) -> Result:
    cid = "workflow-security-scan"
    if "github-actions" not in ctx.ci:
        return Result(cid, NA, "No GitHub Actions workflows.")
    hits = scan(ctx, WORKFLOW_SECURITY_TOOLS, actions={k: ACTIONS[k] for k in ("zizmor", "actionlint")})
    if not hits:
        return Result(
            cid,
            FAIL,
            "No workflow security scanner runs in CI.",
            remediation=Remediation(
                steps=["Add zizmor (and actionlint for syntax) to the security workflow."],
                template="github/security.yml",
                tools=["zizmor", "actionlint"],
            ),
        )
    return Result(cid, PASS, f"Workflow security scanner present ({', '.join(sorted({h.tool for h in hits}))}).", evidence=[_ev(hits[0])])


def check_sbom(ctx: Context) -> Result:
    cid = "sbom"
    hits = scan(ctx, SBOM_TOOLS, actions={"sbom": ACTIONS["sbom"]})
    if not hits:
        return Result(
            cid,
            FAIL,
            "No SBOM generation found.",
            remediation=Remediation(steps=["Add anchore/sbom-action or syft to the release workflow."], tools=["syft"]),
        )
    return Result(cid, PASS, f"SBOM generation present ({hits[0].tool}).", evidence=[_ev(hits[0])])


def check_dependency_automation(ctx: Context) -> Result:
    cid = "dependency-automation"
    candidates = [".github/dependabot.yml", ".github/dependabot.yaml", "renovate.json", "renovate.json5", ".renovaterc.json", ".github/renovate.json"]
    found = next((c for c in candidates if c in ctx.files), None)
    if not found:
        pkg = next((f for f in ctx.files if Path(f).name == "package.json"), None)
        if pkg and "renovate" in (read_text(ctx.root / pkg) or ""):
            found = pkg
    if not found:
        return Result(
            cid,
            FAIL,
            "No dependency update automation configured.",
            remediation=Remediation(steps=["Add .github/dependabot.yml (or renovate.json) covering every ecosystem in the repo."], tools=["dependabot"]),
        )
    return Result(cid, PASS, f"Dependency automation configured ({found}).")


# --------------------------------------------------------------------------
# structure (advisory)
# --------------------------------------------------------------------------


def check_duplication(ctx: Context) -> Result:
    cid = "duplication"
    hits = scan(ctx, DUP_TOOLS)
    if not hits:
        return Result(cid, FAIL, "No duplication tool configured (advisory; not graded).")
    return Result(cid, PASS, f"Duplication measured ({hits[0].tool}); advisory only.", evidence=[_ev(hits[0])])


def check_dead_code(ctx: Context) -> Result:
    cid = "dead-code"
    if not ctx.languages:
        return Result(cid, NA, "No source language detected.")
    hits = scan(ctx, [t for lang in ctx.languages for t in DEADCODE.get(lang, [])])
    if not hits:
        return Result(cid, FAIL, "No dead-code or unused-dependency tool configured (advisory; not graded).")
    return Result(cid, PASS, f"Dead code measured ({hits[0].tool}); advisory only.", evidence=[_ev(hits[0])])


# --------------------------------------------------------------------------
# process
# --------------------------------------------------------------------------

PR_TEMPLATES = (
    ".github/pull_request_template.md",
    ".github/PULL_REQUEST_TEMPLATE.md",
    "docs/pull_request_template.md",
    ".github/pull_request_template/default.md",
)


def check_pr_template(ctx: Context) -> Result:
    cid = "pr-template"
    found = next((p for p in PR_TEMPLATES if p in ctx.files), None)
    if not found:
        found = next((f for f in ctx.files if f.startswith(".github/pull_request_template/")), None)
    if not found:
        return Result(
            cid,
            FAIL,
            "No pull request template.",
            remediation=Remediation(
                steps=[
                    "Add .github/pull_request_template.md asking for: what changed and why, how it was verified,",
                    "what was explicitly not done, and which gates were skipped and why.",
                ]
            ),
        )
    text = (read_text(ctx.root / found) or "").strip()
    if len(text) < 120:
        return Result(cid, FAIL, f"{found} is a stub ({len(text)} characters).", evidence=[Evidence(file=found)])
    return Result(cid, PASS, f"Pull request template present ({found}).")


AGENT_FILES = ("AGENTS.md", "CLAUDE.md", ".cursorrules", ".github/copilot-instructions.md", ".cursor/rules")


def check_agent_instructions(ctx: Context) -> Result:
    cid = "agent-instructions"
    found = [f for f in AGENT_FILES if f in ctx.files]
    if not found:
        return Result(
            cid,
            FAIL,
            "No agent instructions file.",
            remediation=Remediation(
                steps=[
                    "Add AGENTS.md describing conventions.",
                    "State which CI check enforces each rule that matters - instructions are guidance, not enforcement.",
                ]
            ),
        )
    return Result(cid, PASS, f"Agent instructions present ({', '.join(found)}); guidance only, never a control.")


ADR_DIRS = ("docs/adr", "adr", "docs/decisions", "doc/adr", "docs/architecture/decisions")


def check_decision_records(ctx: Context) -> Result:
    cid = "decision-records"
    found = next((d for d in ADR_DIRS if any(f.startswith(d + "/") for f in ctx.files)), None)
    if not found:
        return Result(cid, FAIL, "No decision-record directory.", remediation=Remediation(steps=["Add docs/adr/ with a one-file-per-decision template."]))
    return Result(cid, PASS, f"Decision records present ({found}/).")


def check_concurrency(ctx: Context) -> Result:
    cid = "concurrency-cancel"
    gha = [w for w in ctx.workflows if w.platform == "github-actions"]
    if not gha:
        return Result(cid, NA, "No GitHub Actions workflows.")
    with_concurrency = [w for w in gha if w.concurrency]
    if not with_concurrency:
        return Result(
            cid,
            FAIL,
            "No workflow declares a concurrency group.",
            remediation=Remediation(steps=["Add `concurrency: {group: ${{ github.workflow }}-${{ github.ref }}, cancel-in-progress: true}`."]),
        )
    return Result(cid, PASS, f"{len(with_concurrency)} workflow(s) declare a concurrency group.")


CHECKS: dict[str, Callable[[Context], Result]] = {
    "branch-protection": check_branch_protection,
    "actions-pinned": check_actions_pinned,
    "least-privilege": check_least_privilege,
    "codeowners-gates": check_codeowners,
    "audit-committed": check_audit_committed,
    "ci-exists": check_ci_exists,
    "ci-on-pull-request": check_ci_on_pr,
    "tests-in-ci": check_tests,
    "lint-in-ci": check_lint,
    "typecheck-in-ci": check_typecheck,
    "lint-scope-complete": check_lint_scope,
    "dep-declaration": check_dep_declaration,
    "clean-room-install": check_clean_room,
    "mutation-testing": check_mutation,
    "sast-in-ci": check_sast,
    "secret-scanning": check_secret_scanning,
    "dep-vuln-scan": check_dep_vuln,
    "installer-integrity": check_installer_integrity,
    "lockfile-committed": check_lockfile,
    "workflow-security-scan": check_workflow_security,
    "sbom": check_sbom,
    "dependency-automation": check_dependency_automation,
    "duplication": check_duplication,
    "dead-code": check_dead_code,
    "pr-template": check_pr_template,
    "agent-instructions": check_agent_instructions,
    "decision-records": check_decision_records,
    "concurrency-cancel": check_concurrency,
}
