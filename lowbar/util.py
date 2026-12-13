"""Small shared helpers: file access, line lookup, command-position matching."""

from __future__ import annotations

import os
import re
from pathlib import Path
from typing import Iterable, Iterator

SKIP_DIRS = {
    ".git",
    ".hg",
    ".svn",
    "node_modules",
    "target",
    "vendor",
    "dist",
    "build",
    "out",
    ".venv",
    "venv",
    "env",
    "__pycache__",
    ".tox",
    ".nox",
    ".mypy_cache",
    ".pytest_cache",
    ".ruff_cache",
    "coverage",
    ".next",
    ".nuxt",
    ".turbo",
    ".cache",
    "site-packages",
    ".terraform",
    ".gradle",
    "Pods",
    "bower_components",
}

MAX_INDEXED_FILES = 20000
MAX_FILE_BYTES = 2_000_000


def read_text(path: Path) -> str | None:
    try:
        if path.stat().st_size > MAX_FILE_BYTES:
            return None
        return path.read_text(encoding="utf-8", errors="replace")
    except (OSError, UnicodeDecodeError):
        return None


def index_files(root: Path) -> list[str]:
    """Relative POSIX paths of tracked-ish files, noise directories excluded."""
    out: list[str] = []
    root = root.resolve()
    for dirpath, dirnames, filenames in os.walk(root):
        # NOTE: `.github` must survive - it starts with ".git" but is not the
        # git directory, and it holds the workflows this tool audits.
        dirnames[:] = [d for d in dirnames if d not in SKIP_DIRS]
        for fn in filenames:
            rel = os.path.relpath(os.path.join(dirpath, fn), root)
            out.append(rel.replace(os.sep, "/"))
            if len(out) >= MAX_INDEXED_FILES:
                return sorted(out)
    return sorted(out)


def find_line(raw: str, pattern: str | re.Pattern[str], *, flags: int = 0) -> tuple[int, str] | None:
    """First line matching *pattern*, as (1-based number, text)."""
    rx = pattern if isinstance(pattern, re.Pattern) else re.compile(pattern, flags)
    for i, line in enumerate(raw.splitlines(), 1):
        if rx.search(line):
            return i, line.strip()
    return None


def find_lines(raw: str, pattern: str | re.Pattern[str], *, flags: int = 0, limit: int = 20) -> list[tuple[int, str]]:
    rx = pattern if isinstance(pattern, re.Pattern) else re.compile(pattern, flags)
    out: list[tuple[int, str]] = []
    for i, line in enumerate(raw.splitlines(), 1):
        if rx.search(line):
            out.append((i, line.strip()))
            if len(out) >= limit:
                break
    return out


# A tool counts as "run" when its name appears in command position, not merely
# mentioned in a comment, an env var, or an install line that never executes it.
_CMD_PREFIX = r"(?:^|[;&|(\n]\s*|\b(?:sudo|env|exec|npx|pnpx|pnpm\s+exec|yarn|bunx|uvx|pipx\s+run|poetry\s+run|cargo|go\s+run|dotnet|python3?\s+-m|python3?\s+-m\s+pip\s+run)\s+)"

_YAML_KEY = re.compile(r"^\s*(?:-\s*)?(?:run|script|before_script|after_script|cmd|command)\s*:\s*")


def strip_yaml_key(line: str) -> str:
    """Remove a leading ``run:``/``script:`` key so command matching works."""
    return _YAML_KEY.sub("", line, count=1)


def command_regex(tool: str) -> re.Pattern[str]:
    """Regex matching *tool* in command position (multi-word tools allowed)."""
    parts = [re.escape(p) for p in tool.split()]
    return re.compile(_CMD_PREFIX + r"\s+".join(parts) + r"\b", re.MULTILINE)


def command_mentions(text: str, tool: str) -> bool:
    """True if *tool* appears in command position in *text*."""
    return bool(command_regex(tool).search(text))


def command_mentions_any(text: str, tools: Iterable[str]) -> str | None:
    for t in tools:
        if command_mentions(text, t):
            return t
    return None


def extract_args(command_line: str, tool: str) -> list[str]:
    """Best-effort path arguments from the line(s) invoking *tool*.

    Returns tokens that look like paths (contain ``/`` or are ``.``), excluding
    flags. Multi-line commands are handled by scanning every line that mentions
    the tool and joining continuations ending in ``\\``.
    """
    lines = command_line.splitlines()
    joined: list[str] = []
    buf = ""
    for line in lines:
        stripped = strip_yaml_key(line).strip()
        if buf:
            buf += " " + stripped
        else:
            buf = stripped
        if buf.endswith("\\"):
            buf = buf[:-1]
            continue
        joined.append(buf)
        buf = ""
    if buf:
        joined.append(buf)

    args: list[str] = []
    for line in joined:
        if not command_mentions(line, tool):
            continue
        # drop everything up to and including the tool token
        parts = re.split(r"\s+", line)
        try:
            idx = next(i for i, p in enumerate(parts) if p == tool or p.endswith("/" + tool))
        except StopIteration:
            continue
        for tok in parts[idx + 1 :]:
            if tok.startswith("-"):
                continue
            if tok in {"|", "&&", "||", ";", ">", ">>", "<", "2>&1"}:
                break
            if tok.startswith("'"):
                tok = tok.strip("'")
            if tok.startswith('"'):
                tok = tok.strip('"')
            if tok.endswith(";"):
                tok = tok[:-1]
            if not tok:
                continue
            if tok.startswith("$") or tok.startswith("`"):
                continue
            if "/" in tok or tok in {".", ".."}:
                args.append(tok)
    return args


def under_any(path: str, prefixes: Iterable[str]) -> bool:
    for p in prefixes:
        p = p.rstrip("/")
        if p in {"", "."}:
            return True
        if path == p or path.startswith(p + "/"):
            return True
    return False


def iter_paths(files: Iterable[str], suffixes: Iterable[str]) -> Iterator[str]:
    suf = tuple(suffixes)
    for f in files:
        if f.endswith(suf):
            yield f
