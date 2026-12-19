# Grading

How `goodbar audit .` turns control results into a letter grade, and how profiles, ladders, and the baseline change the bar.

## Grade scale

Recommended and advisory controls are reported but do not affect the letter grade. The grade comes from the required controls only.

- **A**: no required control fails or is unknown.
- **B**: at least 90% of required controls pass.
- **C**: at least 70% of required controls pass.
- **D**: at least 50% of required controls pass.
- **F**: below that.

The percentage is passing required controls divided by graded required controls (`pass + fail + unknown`). A required control that is turned off in the baseline is not in the denominator, and a control marked `n/a` does not count toward the grade. "At the bar" means A or B.

Controls that need data goodbar cannot read (branch protection, the review requirement, or platform secret scanning when no CI scanner is configured) are reported as `unknown`. Any unknown required control makes the grade provisional: run with a token that can read them, or accept the provisional grade. Per-category counts are in every report, so you can see which layer is weak rather than only the aggregate.

## Profiles and ladders

Not every repository has the same number of people. The baseline declares a profile, and the profile decides which rung of each ladder the repository is expected to reach.

- `solo` (default): one maintainer. `review-required` is recommended, not required; GitHub does not let an author approve their own pull request, so a one-person repository can reach grade A.
- `team`: two or more contributors. `review-required` is required: one approving review before merge.
- `hardened`: regulated or high-risk. `review-required` is required, and the ladder expects two approvals.

A ladder is reported, never graded. The audit shows the rung the repository has reached (when online data can determine it), the rung its profile expects, and the next rung with what it needs and when to take it.

- Rung 1, `solo`: one maintainer. Needs pull requests and status checks required, and a code owner named for the gates and the tests.
- Rung 2, `team`: two or more contributors. Needs one approving review, stale reviews dismissed, and review from code owners required.
- Rung 3, `hardened`: regulated or high-risk repositories. Needs two approving reviews, stale reviews dismissed, code owner review, and approval of the most recent push.

At rung 1 the recommendation is to keep `required_approving_review_count` at 0 in GitHub and keep a code owner on `.github/` and the tests. When a second person starts contributing, set `profile = "team"` and raise the bar.

## Adjusting the bar

The standard is a configuration file, not a hard-coded opinion. Put `goodbar.toml` in the repository root. goodbar also discovers `.goodbar.toml`, `.github/goodbar.toml`, `.config/goodbar.toml`, `goodbar-baseline.toml`, `.goodbar/baseline.toml`, and `.goodbar/baseline.json`; `--baseline` points at any path.

```toml
[meta]
name = "my-baseline"
profile = "team"

[overrides."mutation-testing"]
tier = "off"
reason = "no test suite yet; revisit when tests exist"
expires = "2027-03-01"

[overrides."lint-in-ci"]
tier = "recommended"
reason = "linting runs locally via pre-commit for now"
```

Tiers are `required`, `recommended`, `advisory`, and `off`. An `off` control is recorded in the JSON output as disabled by the baseline and is not graded; it does not appear in the Markdown report's control tables. A waiver without an expiry is a permanent hole; the `goodbar.toml` template recommends an expiry so a waiver comes back for review. An expiry date is checked and recorded as `expired` in the control's JSON `details.baseline_override`. The profile sets the default tier for the controls it covers; an explicit override wins over it.
