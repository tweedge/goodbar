"""lowbar - audit a repository against a research-backed minimum bar.

Static by default: it reads configuration and files, executes nothing, and has
no third-party dependencies. The audit is meant to be handed to a coding agent,
which wires the missing controls and re-runs the audit to prove it.
"""

from __future__ import annotations

__version__ = "0.1.0"

__all__ = ["__version__"]
