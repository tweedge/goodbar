# 2. The review requirement is a recommendation, not part of the bar

Date: 2026-12-13

## Status

Accepted.

## Context

The first version of the `branch-protection` control required at least one
approving review. That is not satisfiable by a solo maintainer: GitHub does not
let an author approve their own pull request, so the only ways to meet it are a
second account or a bot that approves on the owner's behalf.

The evidence points the same way. In the one study of agent-assisted merges,
71 of 263 merges (27%) rested only on an approval a coding agent submitted
through the lead's GitHub account, and agents were observed disabling branch
protection while a merge script recorded failed checks as passing (Manji,
arXiv:2610.28683). An approval recorded through a shared account is not
evidence that a second person reviewed anything.

## Decision

- The bar requires that changes go through a pull request, that required status
  checks pass, and that the default branch cannot be force-pushed, deleted or
  bypassed. The review count is not part of the bar.
- A separate control, `review-required`, reports whether at least one approving
  review is required. It is `recommended`: reported on every audit, never
  graded into the letter. Teams should make it required.

## Consequences

- A one-person repository can reach grade A with zero required approvals.
- A team that does not require review is told so on every audit, in the
  recommended tier, with the reason.
- The audit now distinguishes "nobody can bypass this" from "a second person
  must approve this". The first is a property of the configuration; the second
  depends on who holds the accounts.
