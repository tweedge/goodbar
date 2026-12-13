"""Audit assembly and rendering (Markdown + JSON)."""

from __future__ import annotations

import datetime as _dt
import json
from typing import Any

from .controls import CATEGORIES, NOT_ENFORCED
from .model import FAIL, GAP, NA, PASS, UNKNOWN, Audit, Context, Control, Grade, Result
from .registry import TOOLS_BY_ID, gaps_for_languages

SCHEMA = "lowbar-audit/1"

STATUS_LABEL = {
    PASS: "pass",
    FAIL: "FAIL",
    UNKNOWN: "unknown",
    NA: "n/a",
    GAP: "gap",
}


def build_audit(
    ctx: Context,
    results: list[tuple[Control, Result, str]],
    grade: Grade,
    drift: dict[str, Any] | None = None,
) -> Audit:
    controls_out: list[dict[str, Any]] = []
    for control, result, tier in results:
        entry = control.to_dict()
        entry["tier"] = tier
        entry.update(result.to_dict())
        entry["control_id"] = control.id
        controls_out.append(entry)

    gaps = [t.to_dict() for t in gaps_for_languages(ctx.languages or ["*"])]

    return Audit(
        schema=SCHEMA,
        generated=_dt.datetime.now(_dt.timezone.utc).replace(microsecond=0).isoformat(),
        repo={
            "path": str(ctx.root),
            "name": ctx.name,
            "default_branch": ctx.default_branch,
            "remote": ctx.remote,
        },
        detected={
            "languages": ctx.languages,
            "incidental_languages": ctx.baseline.get("incidental_languages", []),
            "ci": ctx.ci,
            "package_managers": ctx.package_managers,
            "workflows": [w.path for w in ctx.workflows],
            "online": bool((ctx.online or {}).get("available")),
        },
        baseline={
            "path": ctx.baseline.get("path"),
            "name": (ctx.baseline.get("meta") or {}).get("name") if isinstance(ctx.baseline.get("meta"), dict) else None,
            "overrides": sorted((ctx.baseline.get("overrides") or {}).keys()),
            "error": ctx.baseline.get("error"),
        },
        grade=grade,
        controls=controls_out,
        gaps=gaps,
        not_enforced=NOT_ENFORCED,
        drift=drift,
    )


def render_json(audit: Audit) -> str:
    return json.dumps(audit.to_dict(), indent=2, sort_keys=False) + "\n"


def _table(rows: list[list[str]]) -> str:
    if not rows:
        return ""
    width = len(rows[0])
    out = ["| " + " | ".join(rows[0]) + " |", "|" + "|".join(["---"] * width) + "|"]
    for row in rows[1:]:
        out.append("| " + " | ".join(row) + " |")
    return "\n".join(out)


def render_markdown(audit: Audit) -> str:
    g = audit.grade
    lines: list[str] = []
    add = lines.append

    add(f"# lowbar audit: {audit.repo['name']}")
    add("")
    add(f"- **Grade: {g.letter}** ({'at the bar' if g.at_bar else 'below the bar'})")
    add(f"- Generated: {audit.generated}")
    add(f"- Default branch: `{audit.repo['default_branch']}`")
    langs = ", ".join(audit.detected["languages"]) or "none detected"
    ci = ", ".join(audit.detected["ci"]) or "none"
    add(f"- Languages: {langs}")
    add(f"- CI: {ci}")
    if audit.detected["incidental_languages"]:
        add(f"- Incidental (not graded): {', '.join(audit.detected['incidental_languages'])}")
    if audit.baseline.get("path"):
        add(f"- Baseline: `{audit.baseline['path']}` ({len(audit.baseline['overrides'])} override(s))")
    if audit.baseline.get("error"):
        add(f"- **Baseline error:** {audit.baseline['error']}")
    add("")
    add("This is a **minimum bar, not a maximum**. A repo at the bar is safe to hand to an")
    add("agent; it is not finished. Controls above the bar are listed as recommended.")
    add("")

    req, rec = g.required, g.recommended
    add("## Summary")
    add("")
    add(
        _table(
            [
                ["Tier", "pass", "fail", "unknown", "n/a"],
                ["required", str(req.get(PASS, 0)), str(req.get(FAIL, 0)), str(req.get(UNKNOWN, 0)), str(req.get(NA, 0))],
                ["recommended", str(rec.get(PASS, 0)), str(rec.get(FAIL, 0)), str(rec.get(UNKNOWN, 0)), str(rec.get(NA, 0))],
            ]
        )
    )
    add("")
    for note in g.notes:
        add(f"> {note}")
    if g.notes:
        add("")

    if audit.drift:
        add("## Drift since the committed audit")
        add("")
        for key in ("regressions", "improvements", "changed"):
            items = audit.drift.get(key) or []
            if items:
                add(f"- **{key}**: " + ", ".join(items))
        add("")

    # per-category tables
    by_cat: dict[str, list[dict[str, Any]]] = {}
    for c in audit.controls:
        by_cat.setdefault(c["category"], []).append(c)

    add("## Controls")
    add("")
    for cat in CATEGORIES:
        entries = by_cat.get(cat["id"])
        if not entries:
            continue
        add(f"### {cat['title']}")
        add("")
        add(cat["summary"])
        add("")
        rows = [["Control", "Tier", "Status", "What it enforces", "Finding"]]
        for c in sorted(entries, key=lambda x: (x["tier"] != "required", x["control_id"])):
            rows.append(
                [
                    f"`{c['control_id']}`",
                    c["tier"],
                    STATUS_LABEL.get(c["status"], c["status"]),
                    c["enforced"].replace("|", "\\|"),
                    c["summary"].replace("|", "\\|"),
                ]
            )
        add(_table(rows))
        add("")

    # failures with remediation
    failures = [c for c in audit.controls if c["status"] in (FAIL, UNKNOWN)]
    if failures:
        add("## What to fix")
        add("")
        for c in sorted(failures, key=lambda x: (x["tier"] != "required", x["control_id"])):
            add(f"### `{c['control_id']}` - {c['title']} ({c['tier']}, {STATUS_LABEL.get(c['status'], c['status'])})")
            add("")
            add(f"**Finding.** {c['summary']}")
            add("")
            if c.get("evidence"):
                add("**Evidence.**")
                for ev in c["evidence"][:6]:
                    loc = ev["file"] + (f":{ev['line']}" if ev.get("line") else "")
                    add(f"- `{loc}`" + (f" - `{ev['text']}`" if ev.get("text") else ""))
                add("")
            add(f"**Why this is enforced.** {c['why']}")
            add("")
            note = (c.get("details") or {}).get("note")
            if note:
                add(f"**Caveat.** {note}")
                add("")
            if c.get("citations"):
                add("**Evidence base.** " + "; ".join(c["citations"]))
                add("")
            rem = c.get("remediation") or {}
            if rem.get("steps"):
                add("**How to fix.**")
                for step in rem["steps"]:
                    add(f"- {step}")
                add("")
            if rem.get("template"):
                add(f"**Template.** `lowbar/templates/{rem['template']}` (copy, then adjust paths and versions).")
                add("")
            if rem.get("tools"):
                tools = []
                for tid in rem["tools"]:
                    t = TOOLS_BY_ID.get(tid)
                    tools.append(f"`{tid}`" + (f" ({t.install})" if t else ""))
                add("**Tools.** " + ", ".join(tools))
                add("")
            add(f"**Verify.** `{rem.get('verify', 'python -m lowbar audit .')}`")
            add("")

    # baseline overrides
    overridden = [(c["control_id"], c.get("details", {}).get("override")) for c in audit.controls if (c.get("details") or {}).get("override")]
    if overridden or audit.baseline.get("overrides"):
        add("## Baseline overrides")
        add("")
        rows = [["Control", "Tier", "Reason", "Expires", "State"]]
        for cid, ov in overridden:
            if not isinstance(ov, dict):
                continue
            state = "expired - back to default tier" if ov.get("expired") else ("error: " + ov["error"] if ov.get("error") else "active")
            rows.append(
                [
                    f"`{cid}`",
                    str(ov.get("tier", "")),
                    str(ov.get("reason", "")).replace("|", "\\|"),
                    str(ov.get("expires", "-")),
                    state,
                ]
            )
        missing = [c for c in audit.baseline.get("overrides", []) if c not in {cid for cid, _ in overridden}]
        for cid in missing:
            rows.append([f"`{cid}`", "off", "(control disabled by baseline)", "-", "active"])
        if len(rows) > 1:
            add(_table(rows))
            add("")

    # gaps
    if audit.gaps:
        add("## Tool gaps (no tool exists - candidates for development)")
        add("")
        add("These capabilities are supported by the research but have no mature tool for the")
        add("detected languages. They are reported, never graded.")
        add("")
        rows = [["Capability", "Languages", "Why it matters", "Status"]]
        for gap in audit.gaps:
            rows.append(
                [
                    f"`{gap['id']}`",
                    ", ".join(gap["languages"]),
                    gap["why"].replace("|", "\\|"),
                    (gap.get("gap_note") or "no tool").replace("|", "\\|"),
                ]
            )
        add(_table(rows))
        add("")

    # not enforced
    add("## Deliberately not enforced")
    add("")
    add("These are common proposals that the evidence does not support as gates. Listing them")
    add("here makes the omission a decision rather than an oversight.")
    add("")
    for item in audit.not_enforced:
        add(f"- **{item['title']}** - {item['reason']}")
    add("")

    # agent handoff
    add("## For the agent")
    add("")
    add("1. Work through **What to fix** above, required controls first.")
    add("2. Prefer copying a template from `lowbar/templates/` over writing a workflow from scratch.")
    add("3. Where a control needs judgement (CODEOWNERS, PR template, decision records), write it.")
    add("4. Re-run `python -m lowbar audit . --online` until every required control passes.")
    add("5. Commit `.lowbar/audit.json` (`--write`) so the next agent can detect drift.")
    add("")
    return "\n".join(lines)
