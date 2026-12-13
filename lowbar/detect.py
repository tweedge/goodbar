"""Static detection: file index, languages, CI platforms, parsed workflows."""

from __future__ import annotations

import re
import subprocess
from pathlib import Path
from typing import Any

from . import yamlmini
from .model import Context, Job, Step, Workflow
from .util import index_files, read_text

LANG_SUFFIXES: dict[str, tuple[str, ...]] = {
    "python": (".py",),
    "rust": (".rs",),
    "typescript": (".ts", ".tsx", ".mts", ".cts"),
    "javascript": (".js", ".jsx", ".mjs", ".cjs"),
    "shell": (".sh", ".bash", ".zsh", ".ksh"),
}

LANG_MANIFESTS: dict[str, tuple[str, ...]] = {
    "python": ("pyproject.toml", "setup.py", "setup.cfg", "requirements.txt", "Pipfile"),
    "rust": ("Cargo.toml",),
    "typescript": ("tsconfig.json",),
    "javascript": ("package.json",),
}

MIN_FILES_FOR_LANGUAGE = 5

_LOCKFILES = {
    "uv.lock": "uv",
    "poetry.lock": "poetry",
    "pdm.lock": "pdm",
    "Pipfile.lock": "pipenv",
    "requirements.txt": "pip",
    "Cargo.lock": "cargo",
    "package-lock.json": "npm",
    "pnpm-lock.yaml": "pnpm",
    "yarn.lock": "yarn",
    "bun.lockb": "bun",
    "bun.lock": "bun",
}

_SHEBANG = re.compile(r"^#!\s*(?:/usr/bin/env\s+)?(?:/bin/|/usr/bin/)?(sh|bash|zsh|ksh|dash)\b")

_GITLAB_RESERVED = {
    "stages",
    "variables",
    "default",
    "include",
    "image",
    "services",
    "before_script",
    "after_script",
    "workflow",
    "cache",
    "pages",
}


def _count_sources(files: list[str], lang: str) -> list[str]:
    suffixes = LANG_SUFFIXES[lang]
    return [f for f in files if f.endswith(suffixes)]


def _shebang_scripts(root: Path, files: list[str]) -> list[str]:
    out: list[str] = []
    for rel in files[:400]:
        if "." in Path(rel).name and not rel.endswith((".sh", ".bash", ".zsh")):
            continue
        if rel.startswith((".github/", "research/", "docs/")):
            continue
        text = read_text(root / rel)
        if not text:
            continue
        first = text.split("\n", 1)[0]
        if _SHEBANG.match(first.strip()):
            out.append(rel)
    return out


def detect_languages(root: Path, files: list[str]) -> tuple[list[str], list[str]]:
    """Return (primary languages, incidental languages)."""
    primary: list[str] = []
    incidental: list[str] = []
    basenames = {Path(f).name for f in files}
    for lang in LANG_SUFFIXES:
        sources = _count_sources(files, lang)
        has_manifest = any(m in basenames for m in LANG_MANIFESTS.get(lang, ()))
        if lang == "shell":
            sources = sorted(set(sources) | set(_shebang_scripts(root, files)))
        if not sources:
            continue
        if has_manifest or len(sources) >= MIN_FILES_FOR_LANGUAGE:
            primary.append(lang)
        else:
            incidental.append(lang)
    if "javascript" in primary and "typescript" not in primary:
        # keep javascript as its own language; the registry covers both
        pass
    order = ["python", "rust", "typescript", "javascript", "shell"]
    primary.sort(key=order.index)
    incidental.sort(key=order.index)
    return primary, incidental


def detect_ci(files: list[str]) -> list[str]:
    platforms: list[str] = []
    if any(f.startswith(".github/workflows/") and f.endswith((".yml", ".yaml")) for f in files):
        platforms.append("github-actions")
    if any(f in (".gitlab-ci.yml", ".gitlab-ci.yaml") for f in files):
        platforms.append("gitlab-ci")
    return platforms


def detect_package_managers(files: list[str]) -> list[str]:
    basenames = {Path(f).name for f in files}
    found = [mgr for lock, mgr in _LOCKFILES.items() if lock in basenames]
    return sorted(set(found))


def git_info(root: Path) -> dict[str, Any]:
    info: dict[str, Any] = {"default_branch": "main", "remote": None, "owner_repo": None}
    try:
        out = subprocess.run(
            ["git", "-C", str(root), "symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
            capture_output=True,
            text=True,
            timeout=10,
        )
        if out.returncode == 0 and out.stdout.strip():
            info["default_branch"] = out.stdout.strip().split("/", 1)[-1]
    except (OSError, subprocess.SubprocessError):
        pass
    try:
        out = subprocess.run(
            ["git", "-C", str(root), "remote", "get-url", "origin"],
            capture_output=True,
            text=True,
            timeout=10,
        )
        if out.returncode == 0:
            url = out.stdout.strip()
            info["remote"] = url
            m = re.search(r"github\.com[:/]([^/]+)/([^/.]+?)(?:\.git)?$", url)
            if m:
                info["owner_repo"] = f"{m.group(1)}/{m.group(2)}"
    except (OSError, subprocess.SubprocessError):
        pass
    return info


def _triggers_from(data: Any) -> list[str]:
    if not isinstance(data, dict):
        return []
    on = None
    for key in ("on", True, "True", "On"):
        if key in data:
            on = data[key]
            break
    if isinstance(on, str):
        return [on]
    if isinstance(on, list):
        return [str(x) for x in on]
    if isinstance(on, dict):
        return [str(k) for k in on]
    return []


def _steps_from(raw_steps: Any) -> list[Step]:
    steps: list[Step] = []
    if not isinstance(raw_steps, list):
        return steps
    for item in raw_steps:
        if not isinstance(item, dict):
            continue
        steps.append(
            Step(
                name=item.get("name") if isinstance(item.get("name"), str) else None,
                uses=item.get("uses") if isinstance(item.get("uses"), str) else None,
                run=item.get("run") if isinstance(item.get("run"), str) else None,
                with_=item.get("with") if isinstance(item.get("with"), dict) else {},
            )
        )
    return steps


def _github_workflow(path: str, raw: str) -> Workflow:
    wf = Workflow(path=path, platform="github-actions", raw=raw)
    try:
        data = yamlmini.load(raw)
    except yamlmini.YamlError as exc:
        wf.parse_error = str(exc)
        return _fallback_workflow(wf)
    if not isinstance(data, dict):
        wf.parse_error = "top level is not a mapping"
        return _fallback_workflow(wf)
    wf.data = data
    wf.triggers = _triggers_from(data)
    wf.permissions = data.get("permissions")
    wf.concurrency = data.get("concurrency")
    jobs = data.get("jobs")
    if isinstance(jobs, dict):
        for key, spec in jobs.items():
            if not isinstance(spec, dict):
                continue
            wf.jobs[str(key)] = Job(
                key=str(key),
                name=spec.get("name") if isinstance(spec.get("name"), str) else None,
                runs_on=spec.get("runs-on"),
                permissions=spec.get("permissions"),
                steps=_steps_from(spec.get("steps")),
            )
    return wf


def _gitlab_workflow(path: str, raw: str) -> Workflow:
    wf = Workflow(path=path, platform="gitlab-ci", raw=raw)
    try:
        data = yamlmini.load(raw)
    except yamlmini.YamlError as exc:
        wf.parse_error = str(exc)
        return _fallback_workflow(wf)
    if not isinstance(data, dict):
        wf.parse_error = "top level is not a mapping"
        return _fallback_workflow(wf)
    wf.data = data
    wf.triggers = []
    if re.search(r"merge_request_event|merge_requests", raw):
        wf.triggers.append("merge_request")
    if re.search(r"^\s*-\s*push\b|\bpush\b", raw, re.MULTILINE):
        wf.triggers.append("push")
    for key, spec in data.items():
        if key in _GITLAB_RESERVED or not isinstance(spec, dict):
            continue
        script: list[str] = []
        for field in ("before_script", "script", "after_script"):
            val = spec.get(field)
            if isinstance(val, str):
                script.append(val)
            elif isinstance(val, list):
                script.extend(str(x) for x in val if isinstance(x, (str, int, float)))
        wf.jobs[str(key)] = Job(
            key=str(key),
            name=spec.get("stage") if isinstance(spec.get("stage"), str) else None,
            script=script,
            rules=spec.get("rules"),
        )
    return wf


def _fallback_workflow(wf: Workflow) -> Workflow:
    """Line-oriented recovery so a malformed file still contributes evidence."""
    raw = wf.raw
    if re.search(r"^\s*on:", raw, re.MULTILINE):
        if re.search(r"pull_request", raw):
            wf.triggers.append("pull_request")
        if re.search(r"^\s*push:", raw, re.MULTILINE):
            wf.triggers.append("push")
    if re.search(r"merge_request_event|merge_requests", raw):
        wf.triggers.append("merge_request")
    m = re.search(r"^permissions:\s*(.*)$", raw, re.MULTILINE)
    if m and m.group(1).strip():
        wf.permissions = m.group(1).strip()
    job = Job(key="<unparsed>")
    for line in raw.splitlines():
        s = line.strip()
        if s.startswith("uses:"):
            job.steps.append(Step(uses=s.split(":", 1)[1].strip()))
        elif s.startswith("run:"):
            rest = s.split(":", 1)[1].strip()
            if rest and rest not in ("|", ">", "|-", ">-"):
                job.steps.append(Step(run=rest))
    # capture block scalars after `run: |`
    lines = raw.splitlines()
    i = 0
    while i < len(lines):
        if re.match(r"^\s*-?\s*run:\s*[|>]-?\s*$", lines[i]):
            indent = len(lines[i]) - len(lines[i].lstrip())
            body = []
            i += 1
            while i < len(lines):
                cur = lines[i]
                if cur.strip() and (len(cur) - len(cur.lstrip())) <= indent:
                    break
                body.append(cur.strip())
                i += 1
            job.steps.append(Step(run="\n".join(body)))
            continue
        i += 1
    wf.jobs[job.key] = job
    return wf


def load_workflows(root: Path, files: list[str]) -> list[Workflow]:
    out: list[Workflow] = []
    for rel in files:
        if rel.startswith(".github/workflows/") and rel.endswith((".yml", ".yaml")):
            raw = read_text(root / rel)
            if raw is None:
                continue
            out.append(_github_workflow(rel, raw))
        elif rel in (".gitlab-ci.yml", ".gitlab-ci.yaml"):
            raw = read_text(root / rel)
            if raw is None:
                continue
            out.append(_gitlab_workflow(rel, raw))
    return out


def build_context(root: Path, online: dict[str, Any] | None = None) -> Context:
    root = root.resolve()
    files = index_files(root)
    languages, incidental = detect_languages(root, files)
    ci = detect_ci(files)
    workflows = load_workflows(root, files)
    git = git_info(root)
    ctx = Context(
        root=root,
        name=root.name,
        files=files,
        languages=languages,
        ci=ci,
        workflows=workflows,
        package_managers=detect_package_managers(files),
        default_branch=git["default_branch"],
        remote=git["remote"],
        online=online or {},
    )
    ctx.baseline = {"incidental_languages": incidental}
    return ctx
