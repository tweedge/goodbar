"""Baseline overrides and grading.

The baseline is the adjustable part of the standard: a TOML (or JSON) file that
moves a control between tiers, turns it off, or waives it with a reason and an
expiry. Nothing in the tool hard-codes a threshold that a solo developer cannot
change.
"""

from __future__ import annotations

import datetime as _dt
import json
from pathlib import Path
from typing import Any

from .controls import CONTROLS_BY_ID, CATEGORIES
from .model import FAIL, NA, PASS, UNKNOWN, Control, Grade, Result

TIERS = ("required", "recommended", "advisory", "off")
DEFAULT_BASELINE_NAMES = (".lowbar/baseline.toml", ".lowbar/baseline.json", "lowbar-baseline.toml")


def load_baseline(root: Path, explicit: str | None = None) -> dict[str, Any]:
    """Load a baseline file, if any. Returns {} when none is found."""
    candidates: list[Path] = []
    if explicit:
        candidates.append(Path(explicit))
    else:
        candidates.extend(root / name for name in DEFAULT_BASELINE_NAMES)
    for path in candidates:
        if not path.exists():
            continue
        text = path.read_text(encoding="utf-8", errors="replace")
        try:
            if path.suffix == ".json":
                data = json.loads(text)
            else:
                import tomllib

                data = tomllib.loads(text)
        except Exception as exc:  # noqa: BLE001 - a bad baseline must not break the audit
            return {"path": str(path), "error": f"could not parse baseline: {exc}", "overrides": {}}
        if not isinstance(data, dict):
            return {"path": str(path), "error": "baseline is not a table", "overrides": {}}
        data.setdefault("overrides", {})
        data["path"] = str(path)
        return data
    return {}


def effective_tier(control: Control, baseline: dict[str, Any]) -> tuple[str, dict[str, Any] | None]:
    """Return (tier, override_record). Expired overrides fall back to the default."""
    overrides = baseline.get("overrides") or {}
    ov = overrides.get(control.id)
    if not isinstance(ov, dict):
        return control.tier, None
    tier = ov.get("tier", control.tier)
    if tier not in TIERS:
        return control.tier, {**ov, "error": f"unknown tier {tier!r}"}
    expires = ov.get("expires")
    if expires:
        try:
            if _dt.date.fromisoformat(str(expires)) < _dt.date.today():
                return control.tier, {**ov, "expired": True}
        except ValueError:
            return control.tier, {**ov, "error": f"unparseable expires {expires!r}"}
    return tier, ov


def _counts(results: list[tuple[Control, Result, str]]) -> dict[str, int]:
    out = {PASS: 0, FAIL: 0, UNKNOWN: 0, NA: 0}
    for _control, result, _tier in results:
        out[result.status] = out.get(result.status, 0) + 1
    return out


def _ratio(counts: dict[str, int]) -> float:
    graded = counts.get(PASS, 0) + counts.get(FAIL, 0) + counts.get(UNKNOWN, 0)
    if graded == 0:
        return 1.0
    return counts.get(PASS, 0) / graded


def grade(results: list[tuple[Control, Result, str]]) -> Grade:
    required = [(c, r, t) for c, r, t in results if t == "required"]
    recommended = [(c, r, t) for c, r, t in results if t == "recommended"]
    advisory = [(c, r, t) for c, r, t in results if t == "advisory"]

    req_counts = _counts(required)
    rec_counts = _counts(recommended)
    adv_counts = _counts(advisory)

    graded_required = req_counts[PASS] + req_counts[FAIL] + req_counts[UNKNOWN]
    at_bar = graded_required > 0 and req_counts[FAIL] == 0 and req_counts[UNKNOWN] == 0
    req_ratio = _ratio(req_counts)
    rec_ratio = _ratio(rec_counts)

    notes: list[str] = []
    if graded_required == 0:
        letter = "N/A"
        notes.append("No required controls apply to this repository.")
    elif at_bar and rec_ratio >= 0.75:
        letter = "A"
    elif at_bar:
        letter = "B"
    elif req_ratio >= 0.8:
        letter = "C"
    elif req_ratio >= 0.5:
        letter = "D"
    else:
        letter = "F"

    if req_counts[UNKNOWN]:
        notes.append(
            f"{req_counts[UNKNOWN]} required control(s) could not be verified offline; "
            "the grade is provisional until the audit runs with --online."
        )
    if req_counts[NA] and graded_required:
        notes.append(f"{req_counts[NA]} required control(s) do not apply to this repository.")

    categories: list[dict[str, Any]] = []
    for cat in CATEGORIES:
        cat_results = [(c, r, t) for c, r, t in results if c.category == cat["id"]]
        if not cat_results:
            continue
        cat_req = [(c, r, t) for c, r, t in cat_results if t == "required"]
        cat_rec = [(c, r, t) for c, r, t in cat_results if t == "recommended"]
        categories.append(
            {
                "id": cat["id"],
                "title": cat["title"],
                "required": _counts(cat_req),
                "recommended": _counts(cat_rec),
                "required_total": len(cat_req),
                "recommended_total": len(cat_rec),
            }
        )

    return Grade(
        letter=letter,
        at_bar=at_bar,
        required=req_counts,
        recommended=rec_counts,
        advisory=adv_counts,
        categories=categories,
        notes=notes,
    )


def run_checks(ctx, checks: dict) -> list[tuple[Control, Result, str]]:
    """Run every control, applying baseline overrides. Returns (control, result, tier)."""
    from .model import GAP

    out: list[tuple[Control, Result, str]] = []
    for cid, control in CONTROLS_BY_ID.items():
        tier, override = effective_tier(control, ctx.baseline)
        if tier == "off":
            continue
        fn = checks.get(cid)
        if fn is None:
            out.append((control, Result(cid, GAP, "No implementation for this control."), tier))
            continue
        try:
            result = fn(ctx)
        except Exception as exc:  # noqa: BLE001 - one broken check must not kill the audit
            result = Result(cid, UNKNOWN, f"check raised {type(exc).__name__}: {exc}")
        if override:
            result.details.setdefault("override", override)
        out.append((control, result, tier))
    return out
