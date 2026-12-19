# Templates, tools, and gaps

Drop-in CI templates, the importable branch ruleset, the tool registry, and the capabilities goodbar does not yet have a tool for.

## Templates

Drop-in CI for the supported languages plus a shared security workflow:

```
templates/
  github/ci-python.yml        ruff + mypy + pytest + pip-audit + deptry
  github/ci-rust.yml          fmt + clippy + build + test + rustsec audit
  github/ci-typescript.yml    eslint + tsc + tests + npm audit
  github/ci-shell.yml         shellcheck + bash -n + bats
  github/security.yml         zizmor + dependency-review + gitleaks + CodeQL
  github/goodbar.yml          run this audit as a required check
  github/ruleset.json         branch ruleset to import (see below)
  gitlab/ci-*.yml             GitLab language jobs
  gitlab/security.yml         GitLab secret detection, SAST, and dependency audit
  gitlab/goodbar.yml          run this audit as a GitLab job
  CODEOWNERS                  protects the gates and the oracle
  pull_request_template.md    intent, verification, what was not done
  goodbar.toml                the default configuration
```

The GitHub workflow templates pin third-party actions to commit SHAs, declare top-level `permissions: contents: read`, run on pull requests, and cancel superseded runs. The language templates lint the repository rather than one directory (the shell templates run shellcheck and `bash -n` on tracked `*.sh` and `*.bash` files). The GitLab templates are fragments to include from `.gitlab-ci.yml`; they run on merge requests and the default branch. The GitLab `security.yml` fragment is not the same set of jobs as the GitHub one.

Copy an embedded template with `goodbar template <name> --out <path>`; `goodbar template --list` shows what is embedded in the binary. `templates/gitlab/goodbar.yml` is not embedded in the binary yet, so copy that file into `.gitlab/` directly. By default, action pins in a copied template are refreshed to the latest releases from the GitHub API when the network is available; pass `--offline` to use the versions packaged in the binary. If an action cannot be resolved online, its pin is left as packaged. `goodbar update .` rewrites the action pins in an existing repository's workflows to the latest releases (online by default, `--offline` uses the packaged versions).

## Branch protection as a file

goodbar ships a ruleset you can import instead of clicking through settings: `goodbar template github/ruleset.json`. It requires the `Audit the gates` check; add the names of your other required jobs to `required_status_checks` before importing.

Settings > Rules > Rulesets > New ruleset > Import a ruleset > choose the file > Create.

The ruleset contains:

- `pull_request`: changes go through a pull request; 1 approving review, stale reviews dismissed, code owner review required. Satisfies the pull-request rule for `branch-protection` and, with the approving review, `review-required`. It does not replace a CODEOWNERS file, which `codeowners-gates` still checks.
- `required_status_checks`: the checks you list, accepted from GitHub Actions only (`integration_id` 15368); the template lists `Audit the gates`. Satisfies the status-check rule for `branch-protection`.
- `deletion`: the default branch cannot be deleted. Satisfies `branch-protection`.
- `non_fast_forward`: no force pushes. Satisfies `branch-protection`.

There are no bypass actors: nobody, including repository administrators, can push to the default branch or merge without the checks. To get out of a jam, set the ruleset to Disabled for a moment rather than adding a bypass. goodbar verifies this: a ruleset with a bypass list, or without the force-push and deletion rules, fails `branch-protection`, as does classic protection that lets administrators bypass the rules.

The review count is deliberately not part of the bar. GitHub does not let an author approve their own pull request, so a solo maintainer can only satisfy a review requirement with a second account - which is the pattern the evidence warns about (Manji, arXiv:2610.28683). With `required_approving_review_count` set to 0 the solo profile still reaches the bar: `branch-protection` requires pull requests, and the missing review count shows up under `review-required` as a recommendation. Teams (the `team` and `hardened` profiles) should keep the count at 1 or more.

## Tool registry

`goodbar tools` prints the registry: the documented box an agent wires from. Each entry records what the tool does, why it is worth wiring (with its source), how to install it, how to invoke it, and which config files indicate it is present. The registry covers Python, Rust, TypeScript/JavaScript, Shell, and GitHub Actions workflows, plus cross-language tools.

`goodbar tools --language rust` limits the list to one language.

## Gaps

`goodbar gaps` lists capabilities the research supports but no mature tool provides. Each audit lists the gaps that apply to its detected primary languages, and none are graded - candidates for development, not failures:

- `package-existence`: LLM-generated code references hallucinated packages at rates that differ by model and prompt, across hundreds of thousands of unique names (Spracklen et al., USENIX Security 2025). No mature off-the-shelf per-language PR check exists.
- `test-integrity`: an agent with access to unit tests may delete failing tests rather than fix the underlying bug (Zhong et al., arXiv:2510.20270). Static proxy today: CODEOWNERS plus branch protection.
- `weak-test-detector`: assertion count correlates with suite effectiveness (Zhang & Mesbah, ESEC/FSE 2015), and no cross-language detector exists.
- `comment-drift`: code-comment inconsistencies are common; 1.3 billion AST-level changes across 1,500 systems show which changes leave comments stale (Wen et al., ICPC 2019).
- `merge-attestation`: 71 of 263 merges (27%) at one company rested only on an approval an agent submitted through a human account (Manji, arXiv:2610.28683).
- `shell-mutation`: no mutation tool exists for shell or Dockerfile; mutation testing in continuous integration is feasible but tool immaturity blocks adoption outside a few ecosystems (Örgård et al., ICSTW 2023).
- `shell-sast`: pattern linters and syntax checkers do not answer semantic questions about shell or workflow YAML, and no single workflow scanner covers the known weakness classes (Fares, Gamage, Baudry, arXiv:2601.14455).

Full research notes for the gaps are in [`research/gaps.md`](../research/gaps.md).
