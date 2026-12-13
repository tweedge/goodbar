# 1. Rewrite in Rust with one dependency

Date: 2026-12-13

## Status

Accepted.

## Context

The first implementation was a Python package with no third-party
dependencies. It needed to be distributed to CI runners in several forms: a
standalone CLI, a GitHub Action, a GitLab job, and a container image.

## Decision

Rewrite the tool in Rust as a single binary named `goodbar`, with one direct
dependency (`serde_json`) and no others:

- JSON is a real format with escaping, unicode and number edge cases; a
  maintained parser is less risk than one written for this tool.
- YAML is not parsed at all. Workflow files are read line by line (keys,
  indentation, shell text), which covers every check and removes the parser,
  its error handling, and the fallback path that existed for malformed files.
- The baseline format is a small TOML subset read by a reader of about a
  hundred lines, because the format is ours.
- Pattern matching is written out as small functions instead of a regex engine.

The binary links statically against musl, so the container image is built on
`scratch`. A second, distroless image adds the GitHub CLI for `--online`.

## Consequences

- The tool can be shipped as a single static binary and a scratch image.
- The dependency surface is `serde_json` and its transitive dependencies,
  pinned in `Cargo.lock` and checked by `cargo audit` and `cargo deny`.
- Checks that once used a YAML parse now depend on indentation conventions in
  workflow files. This is the same convention GitHub and GitLab require, and
  the checks degrade to "not found" rather than failing on unusual formatting.
