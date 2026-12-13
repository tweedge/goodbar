# 3. Profiles and ladders

Date: 2026-12-13

## Status

Accepted.

## Context

The review requirement is a recommendation, not part of the bar (ADR 2), but
"recommended" says nothing about when to adopt it. The audit also has no way to
show what the next step up looks like, so a repository that has outgrown its
current setup gets a list of failures rather than a direction.

## Decision

- The baseline declares a profile: `solo` (the default), `team` or `hardened`.
  A profile sets the default tier of the controls it covers - today only
  `review-required` - and the rung of each ladder the repository is expected to
  reach. An explicit override still wins over the profile.
- A ladder is a small ordered set of rungs for one control. The audit reports
  the rung the repository has reached, the rung its profile expects, and the
  next rung with what it needs and when to take it. Ladders are never graded.
- The default is `solo`, so a one-person repository can reach grade A without
  a second account, and a team that has not raised its bar is told so.

## Consequences

- Moving from solo to team is one line in the baseline, and the audit explains
  what changes.
- The ladder gives a direction instead of a score. It is a reading of settings
  goodbar already collects, so it costs no new data.
- A team can leave the profile at `solo` and still pass. The profile is a
  declaration, not a detection; the audit states which one is in force.
