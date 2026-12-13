"""Command line interface.

    python -m lowbar audit . [--online] [--baseline FILE] [--json] [--write] [--out FILE]
    python -m lowbar verify .
    python -m lowbar controls | tools | gaps | template
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path
from typing import Any

from . import __version__
from .checks import CHECKS
from .controls import CATEGORIES, CONTROLS, NOT_ENFORCED
from .detect import build_context
from .grade import grade as compute_grade
from .grade import load_baseline, run_checks
from .model import FAIL, PASS, UNKNOWN
from .online import collect as collect_online
from .registry import TOOLS, gaps_for_languages, tools_for_language
from .report import build_audit, render_json, render_markdown

GRADE_ORDER = {"A": 5, "B": 4, "C": 3, "D": 2, "F": 1, "N/A": 0}
AUDIT_PATH = ".lowbar/audit.json"


def _audit(root: Path, online: bool, baseline_path: str | None):
    ctx = build_context(root)
    ctx.baseline.update(load_baseline(root, baseline_path))
    if online:
        ctx.online = collect_online(ctx)
    results = run_checks(ctx, CHECKS)
    return ctx, results, compute_grade(results)


def cmd_audit(args: argparse.Namespace) -> int:
    root = Path(args.path).resolve()
    if not root.is_dir():
        print(f"not a directory: {root}", file=sys.stderr)
        return 2
    ctx, results, grade = _audit(root, args.online, args.baseline)
    audit = build_audit(ctx, results, grade)

    if args.json:
        out = render_json(audit)
    else:
        out = render_markdown(audit)

    if args.out:
        Path(args.out).write_text(out, encoding="utf-8")
        print(f"wrote {args.out}")
    else:
        print(out)

    if args.write:
        target = root / AUDIT_PATH
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(render_json(audit), encoding="utf-8")
        print(f"wrote {target}", file=sys.stderr)

    if args.fail_under:
        want = GRADE_ORDER.get(args.fail_under.upper())
        got = GRADE_ORDER.get(grade.letter, 0)
        if want is None:
            print(f"unknown grade {args.fail_under!r}", file=sys.stderr)
            return 2
        if got < want:
            print(f"grade {grade.letter} is below the required {args.fail_under.upper()}", file=sys.stderr)
            return 1
    return 0


def cmd_verify(args: argparse.Namespace) -> int:
    root = Path(args.path).resolve()
    committed_path = root / AUDIT_PATH
    if not committed_path.exists():
        print(f"no committed audit at {committed_path}", file=sys.stderr)
        return 2
    try:
        committed = json.loads(committed_path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        print(f"committed audit is not valid JSON: {exc}", file=sys.stderr)
        return 2

    ctx, results, grade = _audit(root, args.online, args.baseline)
    fresh = {c["control_id"]: c["status"] for c in build_audit(ctx, results, grade).controls}
    old = {c["control_id"]: c["status"] for c in committed.get("controls", [])}

    regressions, improvements, changed = [], [], []
    for cid, status in fresh.items():
        before = old.get(cid)
        if before is None:
            changed.append(f"{cid} (new)")
            continue
        if before == status:
            continue
        if before == PASS and status in (FAIL, UNKNOWN):
            regressions.append(f"{cid}: {before} -> {status}")
        elif before in (FAIL, UNKNOWN) and status == PASS:
            improvements.append(f"{cid}: {before} -> {status}")
        else:
            changed.append(f"{cid}: {before} -> {status}")
    for cid in old:
        if cid not in fresh:
            changed.append(f"{cid} (removed)")

    drift = {"regressions": regressions, "improvements": improvements, "changed": changed}
    old_grade = (committed.get("grade") or {}).get("letter")
    print(f"committed grade: {old_grade}   fresh grade: {grade.letter}")
    if not (regressions or improvements or changed):
        print("no drift")
        return 0
    for key, items in drift.items():
        if items:
            print(f"{key}:")
            for item in items:
                print(f"  - {item}")
    return 1 if regressions else 0


def cmd_controls(args: argparse.Namespace) -> int:
    if args.json:
        print(json.dumps([c.to_dict() for c in CONTROLS], indent=2))
        return 0
    for cat in CATEGORIES:
        print(f"\n{cat['title']}  [{cat['id']}]")
        print(f"  {cat['summary']}")
        for c in CONTROLS:
            if c.category != cat["id"]:
                continue
            print(f"  - {c.id} ({c.tier}): {c.title}")
            print(f"      enforces: {c.enforced}")
    print("\nDeliberately not enforced:")
    for item in NOT_ENFORCED:
        print(f"  - {item['title']}")
    return 0


def cmd_tools(args: argparse.Namespace) -> int:
    tools = tools_for_language(args.language) if args.language else TOOLS
    if args.json:
        print(json.dumps([t.to_dict() for t in tools], indent=2))
        return 0
    for t in tools:
        marker = "  [GAP]" if t.gap else ""
        print(f"{t.id}{marker}  ({t.kind}; {', '.join(t.languages)})")
        print(f"    {t.title}: {t.what}")
        print(f"    install: {t.install}")
        print(f"    invoke:  {t.invoke}")
        if t.gap_note:
            print(f"    gap:     {t.gap_note}")
    return 0


def cmd_gaps(args: argparse.Namespace) -> int:
    langs = [args.language] if args.language else ["python", "rust", "typescript", "shell"]
    gaps = gaps_for_languages(langs)
    if args.json:
        print(json.dumps([t.to_dict() for t in gaps], indent=2))
        return 0
    print(f"{len(gaps)} capability gap(s) for: {', '.join(langs)}\n")
    for t in gaps:
        print(f"- {t.title} [{t.id}]")
        print(f"    {t.why}")
        if t.gap_note:
            print(f"    {t.gap_note}")
    return 0


def cmd_template(args: argparse.Namespace) -> int:
    base = Path(__file__).parent / "templates"
    if args.list or not args.name:
        for p in sorted(base.rglob("*")):
            if p.is_file():
                print(p.relative_to(base))
        return 0
    target = base / args.name
    if not target.exists():
        matches = [p for p in base.rglob(args.name)]
        if len(matches) == 1:
            target = matches[0]
        else:
            print(f"no template named {args.name!r}; try --list", file=sys.stderr)
            return 2
    text = target.read_text(encoding="utf-8")
    if args.out:
        Path(args.out).write_text(text, encoding="utf-8")
        print(f"wrote {args.out}")
    else:
        print(text)
    return 0


def build_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(prog="lowbar", description="Audit a repository against a research-backed minimum bar.")
    p.add_argument("--version", action="version", version=f"lowbar {__version__}")
    sub = p.add_subparsers(dest="command", required=True)

    a = sub.add_parser("audit", help="audit a repository")
    a.add_argument("path", nargs="?", default=".")
    a.add_argument("--online", action="store_true", help="read branch protection and repo settings via the gh CLI")
    a.add_argument("--baseline", help="path to a baseline TOML/JSON file")
    a.add_argument("--json", action="store_true", help="emit JSON instead of Markdown")
    a.add_argument("--write", action="store_true", help=f"write {AUDIT_PATH} into the audited repository")
    a.add_argument("--out", help="write the report to a file")
    a.add_argument("--fail-under", help="exit 1 if the grade is below this letter (A-F)")
    a.set_defaults(func=cmd_audit)

    v = sub.add_parser("verify", help="compare a fresh audit with the committed one")
    v.add_argument("path", nargs="?", default=".")
    v.add_argument("--online", action="store_true")
    v.add_argument("--baseline")
    v.set_defaults(func=cmd_verify)

    c = sub.add_parser("controls", help="list controls")
    c.add_argument("--json", action="store_true")
    c.set_defaults(func=cmd_controls)

    t = sub.add_parser("tools", help="list the tool registry")
    t.add_argument("--language")
    t.add_argument("--json", action="store_true")
    t.set_defaults(func=cmd_tools)

    g = sub.add_parser("gaps", help="list capabilities with no tool")
    g.add_argument("--language")
    g.add_argument("--json", action="store_true")
    g.set_defaults(func=cmd_gaps)

    tpl = sub.add_parser("template", help="print or copy a CI template")
    tpl.add_argument("name", nargs="?")
    tpl.add_argument("--list", action="store_true")
    tpl.add_argument("--out")
    tpl.set_defaults(func=cmd_template)
    return p


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    return args.func(args)


if __name__ == "__main__":  # pragma: no cover
    raise SystemExit(main())
