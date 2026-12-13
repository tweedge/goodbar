"""Data model for the audit: controls, results, evidence, tools, audit report."""

from __future__ import annotations

from dataclasses import dataclass, field, asdict
from typing import Any, Literal

Status = Literal["pass", "fail", "unknown", "na", "gap"]
Tier = Literal["required", "recommended", "advisory"]

PASS: Status = "pass"
FAIL: Status = "fail"
UNKNOWN: Status = "unknown"
NA: Status = "na"
GAP: Status = "gap"


@dataclass
class Evidence:
    file: str
    line: int | None = None
    text: str | None = None

    def to_dict(self) -> dict[str, Any]:
        return {k: v for k, v in asdict(self).items() if v is not None}


@dataclass
class Remediation:
    """How an agent should close a failing control.

    ``template`` is a path inside ``lowbar/templates`` that can be copied
    verbatim; ``tools`` are registry tool ids to wire up; ``steps`` are the
    instructions for anything that needs judgement.
    """

    steps: list[str] = field(default_factory=list)
    template: str | None = None
    tools: list[str] = field(default_factory=list)
    verify: str = "python -m lowbar audit ."

    def to_dict(self) -> dict[str, Any]:
        out: dict[str, Any] = {"steps": self.steps, "verify": self.verify}
        if self.template:
            out["template"] = self.template
        if self.tools:
            out["tools"] = self.tools
        return out


@dataclass
class Tool:
    """A tool in the registry: the "box" an agent wires from."""

    id: str
    title: str
    kind: str  # lint | typecheck | test | sast | secrets | deps | sbom | mutation | ...
    languages: list[str]
    what: str
    why: str
    install: str
    invoke: str
    config: list[str] = field(default_factory=list)
    docs: str | None = None
    gap: bool = False
    gap_note: str | None = None

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


@dataclass
class Control:
    id: str
    title: str
    category: str
    tier: Tier
    enforced: str  # what the control enforces, one sentence
    why: str  # why it is enforced, with the research reason
    how: str  # how it is detected
    citations: list[str] = field(default_factory=list)
    applies_to: list[str] = field(default_factory=lambda: ["*"])
    remediation: Remediation = field(default_factory=Remediation)
    not_enforced_reason: str | None = None  # set for documented non-controls

    def to_dict(self) -> dict[str, Any]:
        out = asdict(self)
        out["remediation"] = self.remediation.to_dict()
        return out


@dataclass
class Result:
    control_id: str
    status: Status
    summary: str
    evidence: list[Evidence] = field(default_factory=list)
    details: dict[str, Any] = field(default_factory=dict)
    remediation: Remediation | None = None

    def to_dict(self) -> dict[str, Any]:
        out: dict[str, Any] = {
            "control_id": self.control_id,
            "status": self.status,
            "summary": self.summary,
        }
        if self.evidence:
            out["evidence"] = [e.to_dict() for e in self.evidence]
        if self.details:
            out["details"] = self.details
        if self.remediation:
            out["remediation"] = self.remediation.to_dict()
        return out


@dataclass
class Step:
    name: str | None = None
    uses: str | None = None
    run: str | None = None
    with_: dict[str, Any] = field(default_factory=dict)


@dataclass
class Job:
    key: str
    name: str | None = None
    runs_on: Any = None
    permissions: Any = None
    steps: list[Step] = field(default_factory=list)
    script: list[str] = field(default_factory=list)  # GitLab
    rules: Any = None  # GitLab


@dataclass
class Workflow:
    path: str
    platform: str  # "github-actions" | "gitlab-ci"
    raw: str
    data: Any = None
    parse_error: str | None = None
    triggers: list[str] = field(default_factory=list)
    permissions: Any = None
    concurrency: Any = None
    jobs: dict[str, Job] = field(default_factory=dict)

    @property
    def on_pull_request(self) -> bool:
        return any(t in ("pull_request", "merge_request", "merge_requests") for t in self.triggers)

    def command_text(self) -> str:
        """All shell text this workflow executes, for tool detection."""
        chunks: list[str] = []
        for job in self.jobs.values():
            chunks.extend(job.script)
            for step in job.steps:
                if step.run:
                    chunks.append(step.run)
        return "\n".join(chunks)

    def uses_text(self) -> str:
        return "\n".join(s.uses for j in self.jobs.values() for s in j.steps if s.uses)


@dataclass
class Context:
    root: Any
    name: str
    files: list[str]
    languages: list[str]
    ci: list[str]
    workflows: list[Workflow]
    package_managers: list[str] = field(default_factory=list)
    default_branch: str = "main"
    remote: str | None = None
    online: dict[str, Any] = field(default_factory=dict)
    baseline: dict[str, Any] = field(default_factory=dict)

    def has_language(self, lang: str) -> bool:
        return lang in self.languages


@dataclass
class Grade:
    letter: str
    at_bar: bool
    required: dict[str, int]
    recommended: dict[str, int]
    advisory: dict[str, int]
    categories: list[dict[str, Any]] = field(default_factory=list)
    notes: list[str] = field(default_factory=list)

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


@dataclass
class Audit:
    schema: str
    generated: str
    repo: dict[str, Any]
    detected: dict[str, Any]
    baseline: dict[str, Any]
    grade: Grade
    controls: list[dict[str, Any]]
    gaps: list[dict[str, Any]]
    not_enforced: list[dict[str, Any]]
    drift: dict[str, Any] | None = None

    def to_dict(self) -> dict[str, Any]:
        out = {
            "schema": self.schema,
            "generated": self.generated,
            "repo": self.repo,
            "detected": self.detected,
            "baseline": self.baseline,
            "grade": self.grade.to_dict(),
            "controls": self.controls,
            "gaps": self.gaps,
            "not_enforced": self.not_enforced,
        }
        if self.drift:
            out["drift"] = self.drift
        return out
