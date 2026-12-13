# Vision

The original README of this repository, preserved verbatim:

> # standard
>
> Iterates through one's GitHub and ensures everything is set up correctly,
> security settings are applied, branch protection is applied, etc. (limits risk
> of agent mistakes). Also applies or updates chrome if desired.

## Where this fits

The loop that description implies is **assess → propose → apply → verify**, with
an agent doing the work and a human approving.

`lowbar` is the *assess* and *verify* half for repositories:

- **assess** — `lowbar audit .` measures the repository against a research-backed
  minimum bar and produces a report an agent can act on.
- **propose / apply** — the agent wires the missing controls, preferring drop-in
  templates from `lowbar/templates/`.
- **verify** — `lowbar audit . --online --fail-under B` proves the bar is met,
  and `lowbar verify .` in CI turns later erosion into a failing check.

The same shape extends to the rest of the fleet: repository settings (branch
protection, secret scanning, push protection), account-level configuration, and
anything else that should be true everywhere and currently is not. The research
in [`../research/`](../research/) is the evidence base for what "correctly set
up" should mean.
