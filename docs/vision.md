# Vision

Where the original idea came from and how goodbar fits in an agent-assisted workflow.

The original README of this repository, preserved verbatim:

> # standard
> Iterates through one's GitHub and ensures everything is set up correctly, security settings are applied, branch protection is applied, etc. (limits risk of agent mistakes). Also applies or updates chrome if desired.

## Where this fits

The loop that description implies is **assess → propose → apply → verify**, with an agent doing the work and a human approving.

`goodbar` is the assess and verify half for repositories:

- **assess**: `goodbar audit .` measures the repository against a research-backed minimum bar and produces a report an agent can act on.
- **propose / apply**: the agent wires the missing controls, preferring drop-in templates from `templates/`.
- **verify**: `goodbar audit . --online --fail-under B` confirms the repository is at or above grade B, and `goodbar verify .` in CI catches regressions against the committed audit.

The same shape extends to the rest of the fleet: repository settings (branch protection, secret scanning, push protection), account-level configuration, and anything else that should be true everywhere and currently is not. The research in [`../research/`](../research/) is the evidence base for what "correctly set up" should mean.

## Where goodbar sits in a software factory

A software factory is the pipeline that turns a task into a merged change: an agent writes code, static checks and tests run, a reviewer approves, the change lands. The factory is only as good as its gates, which rot quietly: a workflow loses its `permissions:` block, a linter gets scoped to one directory, a branch rule gets switched off.

goodbar runs in the factory, against the factory's own repository, and answers one question: would the static checks still catch a bad change? It reads the repository's CI configuration, gate settings and ownership rules, executes nothing, and reports which gates exist, which are missing, and which can be bypassed. It does not run your tests or your linter; it checks that the pipeline will.

That makes it the gate on the gates:

- Before the factory runs: an audit shows whether the repository is safe to hand to an agent at all.
- On every pull request: `goodbar audit . --fail-under B` fails the build when the grade drops below B.
- Over time: `goodbar verify .` fails when a control regresses against the committed audit record, so gate erosion becomes a diff instead of a silent regression.

Everything goodbar checks is static. The dynamic checks (tests, builds, mutation runs) are the factory's job; goodbar makes sure they are wired, triggered on pull requests, scoped to the whole tree, and gated on approvals that cannot come from the change's author when the profile requires review.

## The loop

The tool is half of a two-part system. The other half is an agent.

```
  goodbar audit .  ──▶  report (Markdown + JSON)
                          │
                          ▼
               agent reads the failing controls
               agent copies templates / writes config
               agent runs the gates locally where it can
                          │
                          ▼
  goodbar audit .          ──▶  all required controls pass?
                          │
                          ▼
  goodbar audit . --write  ──▶  goodbar.audit.json committed
                          │
                          ▼
  goodbar verify .   (in CI, forever)  ──▶  a regression fails the build
```

The committed audit is what makes the gates durable: if a later change weakens a check - permissions widen, a lint path narrows, a test directory stops being owned - `goodbar verify` reports it as a regression. A control that can no longer be read is reported as unverified rather than as a regression.
