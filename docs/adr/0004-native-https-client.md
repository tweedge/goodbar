# 4. A native HTTPS client replaces the GitHub CLI

Date: 2026-12-13

## Status

Accepted.

## Context

Three controls - `branch-protection`, `review-required` and the platform half
of `secret-scanning` - read repository settings, branch protection and rulesets
from the GitHub API. The first implementation shelled out to `gh api`. That made
the tool depend on a second binary being installed and authenticated, and it
could not run inside the `scratch` image.

## Decision

- goodbar talks to the GitHub API itself over HTTPS. There is no `gh` code
  path and no fallback.
- The client is `ureq` (blocking) with rustls, the `ring` crypto provider and
  Mozilla's root certificates compiled in. No system TLS library, no
  certificate store, no cmake in the build.
- Authentication is `GITHUB_TOKEN`, then `GH_TOKEN`, otherwise anonymous.
  `GITHUB_API_URL` or `GH_HOST` selects a GitHub Enterprise instance; proxies
  come from the usual environment variables.
- The online checks run when the origin is GitHub. `--offline` disables them
  and `--online` forces them (for example inside a container with no origin).

## Consequences

- The tool is one static binary that works in the scratch image, in GitHub
  Actions and in GitLab without installing anything else.
- The dependency count goes from one direct dependency to three (`serde_json`,
  `ureq`, `rustls`) and about twenty-five crates in total, all pinned in
  `Cargo.lock` and covered by `cargo audit` and `cargo deny`. The minimum Rust
  version is 1.85, which `ureq` requires.
- `ring` has no post-quantum key exchange. The client sends a short-lived
  token and reads repository metadata, so that is an acceptable trade for a
  build that needs no C toolchain.
- An audit now makes a few requests to `api.github.com` unless `--offline` is
  passed. A call that fails leaves its control `unknown`, never failed.
- The distroless `-gh` image is gone: nothing needs the GitHub CLI.
