"""Minimal YAML subset parser.

`lowbar` deliberately has no third-party dependencies, so this module parses the
subset of YAML that CI configuration actually uses:

    key: value            mappings, nested by indentation
    - item                sequences (including ``- key: value`` mappings)
    |  /  >               block scalars, with ``-``/``+`` chomping
    [a, b] / {a: b}       flow collections
    # comments            stripped outside quotes

It does not support anchors, aliases, tags, or multiple documents (the first
document is returned). If parsing fails, ``load`` raises ``YamlError`` and
callers fall back to a line-oriented scan, so a malformed file degrades the
audit rather than breaking it.

Keys are kept as strings: YAML 1.1's ``on`` -> ``True`` coercion (which breaks
GitHub Actions parsing under PyYAML) does not happen here.
"""

from __future__ import annotations

import re
from typing import Any

__all__ = ["load", "YamlError"]


class YamlError(Exception):
    pass


class _Line:
    __slots__ = ("indent", "text", "raw", "no")

    def __init__(self, indent: int, text: str, raw: str, no: int) -> None:
        self.indent = indent
        self.text = text
        self.raw = raw
        self.no = no

    def __repr__(self) -> str:  # pragma: no cover - debugging aid
        return f"<Line {self.no} indent={self.indent} {self.text!r}>"


# YAML 1.2 core schema treats only true/false as booleans. YAML 1.1's
# yes/no/on/off would turn the GitHub Actions `on:` key into a boolean, so
# those stay strings here.
_SCALAR_TRUE = {"true"}
_SCALAR_FALSE = {"false"}
_SCALAR_NULL = {"", "null", "~"}
_INT_RE = re.compile(r"^[-+]?\d+$")
_FLOAT_RE = re.compile(r"^[-+]?(\d+\.\d*|\.\d+|\d+[eE][-+]?\d+)$")


def _strip_comment(text: str) -> str:
    """Remove a trailing ``#`` comment, respecting quotes."""
    out = []
    quote = None
    i = 0
    while i < len(text):
        ch = text[i]
        if quote:
            out.append(ch)
            if ch == "\\" and quote == '"' and i + 1 < len(text):
                out.append(text[i + 1])
                i += 2
                continue
            if ch == quote:
                quote = None
        elif ch in "\"'":
            quote = ch
            out.append(ch)
        elif ch == "#" and (not out or out[-1] in " \t"):
            break
        else:
            out.append(ch)
        i += 1
    return "".join(out).rstrip()


def _scalar(raw: str) -> Any:
    s = raw.strip()
    if len(s) >= 2 and s[0] == s[-1] and s[0] in "\"'":
        inner = s[1:-1]
        if s[0] == '"':
            inner = (
                inner.replace("\\n", "\n")
                .replace("\\t", "\t")
                .replace('\\"', '"')
                .replace("\\\\", "\\")
            )
        return inner
    low = s.lower()
    if low in _SCALAR_NULL:
        return None
    if low in _SCALAR_TRUE:
        return True
    if low in _SCALAR_FALSE:
        return False
    if _INT_RE.match(s):
        try:
            return int(s)
        except ValueError:
            return s
    if _FLOAT_RE.match(s):
        try:
            return float(s)
        except ValueError:
            return s
    return s


def _split_flow(body: str) -> list[str]:
    """Split a flow collection body on top-level commas."""
    parts, depth, quote, cur = [], 0, None, []
    for ch in body:
        if quote:
            cur.append(ch)
            if ch == quote:
                quote = None
            continue
        if ch in "\"'":
            quote = ch
            cur.append(ch)
        elif ch in "[{":
            depth += 1
            cur.append(ch)
        elif ch in "]}":
            depth -= 1
            cur.append(ch)
        elif ch == "," and depth == 0:
            parts.append("".join(cur))
            cur = []
        else:
            cur.append(ch)
    if cur:
        parts.append("".join(cur))
    return [p.strip() for p in parts if p.strip() != ""]


def _flow(raw: str) -> Any:
    s = raw.strip()
    if s.startswith("[") and s.endswith("]"):
        return [_flow(p) for p in _split_flow(s[1:-1])]
    if s.startswith("{") and s.endswith("}"):
        out: dict[str, Any] = {}
        for part in _split_flow(s[1:-1]):
            if ":" in part:
                k, _, v = part.partition(":")
                out[str(_scalar(k))] = _flow(v)
            else:
                out[str(_scalar(part))] = None
        return out
    return _scalar(s)


def _tokenize(text: str) -> list[_Line]:
    lines: list[_Line] = []
    for no, raw in enumerate(text.replace("\t", "    ").splitlines(), 1):
        stripped = _strip_comment(raw)
        if not stripped.strip():
            continue
        indent = len(stripped) - len(stripped.lstrip(" "))
        lines.append(_Line(indent, stripped.strip(), raw, no))
    return lines


def _split_key(text: str) -> tuple[str, str] | None:
    """Split ``key: value`` outside quotes. Returns None if not a mapping line."""
    quote = None
    i = 0
    while i < len(text):
        ch = text[i]
        if quote:
            if ch == quote:
                quote = None
        elif ch in "\"'":
            quote = ch
        elif ch == ":" and (i + 1 == len(text) or text[i + 1] in " \t"):
            return text[:i].strip(), text[i + 1 :].strip()
        i += 1
    return None


def _block_scalar(lines: list[_Line], i: int, indent: int, style: str) -> tuple[str, int]:
    """Consume an indented block scalar starting after the ``|``/``>`` marker."""
    chomp = ""
    explicit_indent = None
    for ch in style[1:]:
        if ch in "+-":
            chomp = ch
        elif ch.isdigit():
            explicit_indent = int(ch)
    body: list[str] = []
    base = None
    while i < len(lines):
        ln = lines[i]
        if ln.indent <= indent:
            break
        if base is None:
            base = explicit_indent + indent if explicit_indent else ln.indent
        body.append(" " * max(0, ln.indent - base) + ln.raw.strip())
        i += 1
    text = "\n".join(body)
    if style[0] == ">":
        # folded: join non-empty consecutive lines with a space
        folded: list[str] = []
        for para in text.split("\n"):
            if para.strip() == "":
                folded.append("")
            elif folded and folded[-1] != "":
                folded[-1] = folded[-1] + " " + para
            else:
                folded.append(para)
        text = "\n".join(folded)
    if chomp == "-":
        text = text.rstrip("\n")
    elif chomp == "":
        text = text.rstrip("\n") + "\n"
    else:
        text = text.rstrip("\n") + "\n\n"
    return text, i


def _parse_value(lines: list[_Line], i: int, indent: int, inline: str) -> tuple[Any, int]:
    if inline[:1] in ("|", ">") and (len(inline) == 1 or inline[1] in "+-0123456789"):
        return _block_scalar(lines, i, indent, inline)
    if inline:
        return _flow(inline), i
    # nested block
    if i >= len(lines) or lines[i].indent <= indent:
        return None, i
    return _parse_block(lines, i, lines[i].indent)


def _parse_block(lines: list[_Line], i: int, indent: int) -> tuple[Any, int]:
    if i >= len(lines):
        return None, i
    if lines[i].text.startswith("- "):
        return _parse_seq(lines, i, indent)
    if lines[i].text == "-":
        return _parse_seq(lines, i, indent)
    return _parse_map(lines, i, indent)


def _parse_seq(lines: list[_Line], i: int, indent: int) -> tuple[list[Any], int]:
    out: list[Any] = []
    while i < len(lines):
        ln = lines[i]
        if ln.indent < indent or not (ln.text == "-" or ln.text.startswith("- ")):
            break
        if ln.indent > indent:
            raise YamlError(f"line {ln.no}: unexpected indentation in sequence")
        rest = ln.text[1:].strip()
        if not rest:
            i += 1
            if i < len(lines) and lines[i].indent > indent:
                val, i = _parse_block(lines, i, lines[i].indent)
                out.append(val)
            else:
                out.append(None)
            continue
        kv = _split_key(rest)
        if kv is not None:
            # inline mapping item: "- key: value" possibly continued below
            key, inline = kv
            item_indent = ln.indent + 2
            val, i = _parse_value(lines, i + 1, ln.indent, inline)
            item: dict[str, Any] = {str(_scalar(key)): val}
            if i < len(lines) and lines[i].indent >= item_indent and not lines[i].text.startswith("- "):
                more, i = _parse_map(lines, i, lines[i].indent)
                if isinstance(more, dict):
                    item.update(more)
            out.append(item)
            continue
        val, i = _parse_value(lines, i + 1, ln.indent, rest)
        out.append(val)
    return out, i


def _parse_map(lines: list[_Line], i: int, indent: int) -> tuple[dict[str, Any], int]:
    out: dict[str, Any] = {}
    while i < len(lines):
        ln = lines[i]
        if ln.indent < indent:
            break
        if ln.indent > indent:
            raise YamlError(f"line {ln.no}: unexpected indentation in mapping")
        if ln.text.startswith("- "):
            break
        kv = _split_key(ln.text)
        if kv is None:
            raise YamlError(f"line {ln.no}: expected 'key: value', got {ln.text!r}")
        key, inline = kv
        key = str(_scalar(key))
        if key == "<<":  # merge key: unsupported, ignore the block
            _, i = _parse_value(lines, i + 1, indent, inline)
            continue
        val, i = _parse_value(lines, i + 1, indent, inline)
        out[key] = val
    return out, i


def load(text: str) -> Any:
    """Parse the first YAML document in *text*."""
    lines = _tokenize(text)
    if not lines:
        return None
    # stop at a document separator
    for idx, ln in enumerate(lines):
        if ln.text == "---" and idx > 0:
            lines = lines[:idx]
            break
    try:
        value, _ = _parse_block(lines, 0, lines[0].indent)
    except YamlError:
        raise
    except Exception as exc:  # pragma: no cover - defensive
        raise YamlError(str(exc)) from exc
    return value
