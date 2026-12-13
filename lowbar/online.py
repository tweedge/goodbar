"""Online (network) checks. Optional: the audit runs fully offline without them.

Only the GitHub CLI is used, and only when ``--online`` is passed. Results are
cached in the Context so each endpoint is queried once.
"""

from __future__ import annotations

import json
import shutil
import subprocess
from typing import Any

from .model import Context


def gh_available() -> bool:
    return shutil.which("gh") is not None


def _gh(args: list[str], timeout: int = 25) -> Any:
    try:
        out = subprocess.run(
            ["gh", *args],
            capture_output=True,
            text=True,
            timeout=timeout,
        )
    except (OSError, subprocess.SubprocessError):
        return None
    if out.returncode != 0:
        return None
    text = out.stdout.strip()
    if not text:
        return None
    try:
        return json.loads(text)
    except json.JSONDecodeError:
        return text


def collect(ctx: Context) -> dict[str, Any]:
    """Fetch repository settings and branch protection. Returns {} when unavailable."""
    if not gh_available():
        return {"available": False, "reason": "gh CLI not found"}

    owner_repo = ctx.online.get("owner_repo") or _owner_repo_from_remote(ctx.remote)
    if not owner_repo:
        return {"available": False, "reason": "no GitHub remote detected"}

    data: dict[str, Any] = {"available": True, "owner_repo": owner_repo}

    repo = _gh(["api", f"repos/{owner_repo}"])
    if isinstance(repo, dict):
        data["repo"] = {
            "private": repo.get("private"),
            "default_branch": repo.get("default_branch"),
            "security_and_analysis": repo.get("security_and_analysis"),
            "allow_auto_merge": repo.get("allow_auto_merge"),
            "delete_branch_on_merge": repo.get("delete_branch_on_merge"),
        }
        branch = repo.get("default_branch") or ctx.default_branch
    else:
        branch = ctx.default_branch
    data["default_branch"] = branch

    prot = _gh(["api", f"repos/{owner_repo}/branches/{branch}/protection"])
    if isinstance(prot, dict):
        checks = prot.get("required_status_checks") or {}
        reviews = prot.get("required_pull_request_reviews") or {}
        data["protection"] = {
            "required_status_checks": checks.get("contexts") or [
                c.get("context") for c in (checks.get("checks") or []) if isinstance(c, dict)
            ],
            "strict": checks.get("strict"),
            "required_approving_review_count": reviews.get("required_approving_review_count"),
            "require_code_owner_reviews": reviews.get("require_code_owner_reviews"),
            "dismiss_stale_reviews": reviews.get("dismiss_stale_reviews"),
            "enforce_admins": (prot.get("enforce_admins") or {}).get("enabled"),
            "allow_force_pushes": (prot.get("allow_force_pushes") or {}).get("enabled"),
            "allow_deletions": (prot.get("allow_deletions") or {}).get("enabled"),
        }
    else:
        data["protection"] = None

    rulesets = _gh(["api", f"repos/{owner_repo}/rulesets"])
    if isinstance(rulesets, list):
        data["rulesets"] = [
            {
                "name": r.get("name"),
                "enforcement": r.get("enforcement"),
                "target": r.get("target"),
                "rules": [x.get("type") for x in (r.get("rules") or []) if isinstance(x, dict)],
            }
            for r in rulesets
            if isinstance(r, dict)
        ]
    return data


def _owner_repo_from_remote(remote: str | None) -> str | None:
    if not remote:
        return None
    import re

    m = re.search(r"github\.com[:/]([^/]+)/([^/.]+?)(?:\.git)?$", remote)
    return f"{m.group(1)}/{m.group(2)}" if m else None
