//! Action pins: resolve the newest release of each GitHub Action and rewrite
//! `uses:` lines to the current commit SHA. Online only; offline callers keep
//! the versions embedded in the binary or the repository.

use crate::http::{self, Api};
use crate::model::Workflow;
use crate::text::uses_reference;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

const TAG_PAGE: usize = 100;

#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    pub version: String,
    pub sha: String,
}

/// Split `owner/repo/path@ref` into its parts. Local paths and docker images
/// are not actions and return `None`.
pub fn split_uses(reference: &str) -> Option<(String, String, String)> {
    if reference.starts_with("./")
        || reference.starts_with(".\\")
        || reference.starts_with("docker://")
    {
        return None;
    }
    let (name, reference) = reference.split_once('@')?;
    let mut parts = name.split('/');
    let owner = parts.next().filter(|p| !p.is_empty())?;
    let repo = parts.next().filter(|p| !p.is_empty())?;
    let rest: Vec<&str> = parts.filter(|p| !p.is_empty()).collect();
    let subpath = if rest.is_empty() {
        String::new()
    } else {
        format!("/{}", rest.join("/"))
    };
    Some((format!("{owner}/{repo}"), subpath, reference.to_string()))
}

/// The version comment on a `uses:` line, trimmed.
pub fn pin_comment(line: &str) -> Option<&str> {
    line.split_once('#').map(|(_, comment)| comment.trim())
}

/// A comment that names a version (`v7.0.1`, `v4`, `stable`) rather than
/// prose. Only these comments are rewritten when a pin advances.
pub fn version_like(comment: &str) -> bool {
    semver(comment).is_some()
        || (!comment.contains(char::is_whitespace)
            && comment
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "/-_.".contains(c)))
}

/// The comment a rewritten pin should carry: the new version when the old
/// comment was a version, otherwise the original prose.
fn rewritten_comment(existing: Option<&str>, resolved: &Resolved) -> Option<String> {
    match existing {
        Some(comment) if !version_like(comment) => Some(comment.to_string()),
        _ => Some(resolved.version.clone()),
    }
}

/// `v1.2.3` / `1.2` / `v4` as a comparable triple. Pre-release tags do not
/// count as the newest release.
pub fn semver(tag: &str) -> Option<(u64, u64, u64)> {
    let text = tag.strip_prefix('v').unwrap_or(tag);
    if text.contains('-') {
        return None;
    }
    let mut parts = text.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

fn commit_of(base: &str, token: Option<&str>, repo: &str, reference: &str) -> Option<String> {
    match http::get(&format!("{base}/repos/{repo}/commits/{reference}"), token) {
        Api::Value(value) => value.get("sha").and_then(Value::as_str).map(str::to_string),
        _ => None,
    }
}

/// Resolve one action repository to its newest release (by semver tag), or -
/// for a moving ref such as `stable` named in the comment - to that ref's
/// current commit. Returns `None` when the API cannot answer.
pub fn resolve(
    base: &str,
    token: Option<&str>,
    repo: &str,
    comment: Option<&str>,
) -> Option<Resolved> {
    if let Some(comment) = comment {
        let moving = version_like(comment) && semver(comment).is_none();
        if moving {
            if let Some(sha) = commit_of(base, token, repo, comment) {
                return Some(Resolved {
                    version: comment.to_string(),
                    sha,
                });
            }
            // A prose comment or an unreadable ref name falls back to the
            // repository's tags below.
        }
    }

    if let Api::Value(Value::Array(tags)) = http::get(
        &format!("{base}/repos/{repo}/tags?per_page={TAG_PAGE}"),
        token,
    ) {
        let mut best: Option<((u64, u64, u64), String, String)> = None;
        for tag in &tags {
            let Some(name) = tag.get("name").and_then(Value::as_str) else {
                continue;
            };
            let Some(version) = semver(name) else {
                continue;
            };
            let Some(sha) = tag
                .get("commit")
                .and_then(|c| c.get("sha"))
                .and_then(Value::as_str)
            else {
                continue;
            };
            if best
                .as_ref()
                .is_none_or(|(current, _, _)| version > *current)
            {
                best = Some((version, name.to_string(), sha.to_string()));
            }
        }
        if let Some((_, version, sha)) = best {
            return Some(Resolved { version, sha });
        }
    }

    // No version tag (or the tag list was unreadable): follow the default
    // branch so repositories without releases still advance.
    let branch = match http::get(&format!("{base}/repos/{repo}"), token) {
        Api::Value(repo) => repo
            .get("default_branch")
            .and_then(Value::as_str)
            .unwrap_or("main")
            .to_string(),
        _ => "main".to_string(),
    };
    let sha = commit_of(base, token, repo, &branch)?;
    Some(Resolved {
        version: branch,
        sha,
    })
}

fn resolve_cached(
    base: &str,
    token: Option<&str>,
    cache: &mut BTreeMap<String, Option<Resolved>>,
    repo: &str,
    comment: Option<&str>,
) -> Option<Resolved> {
    let key = format!("{repo}|{}", comment.unwrap_or(""));
    cache
        .entry(key)
        .or_insert_with(|| resolve(base, token, repo, comment))
        .clone()
}

/// Rewrite every action pin in `text` using `lookup`. Returns the new text
/// and the changes made.
pub fn rewrite_text(
    text: &str,
    mut lookup: impl FnMut(&str, Option<&str>) -> Option<Resolved>,
) -> (String, Vec<Change>) {
    let original_ended_with_newline = text.ends_with('\n');
    let mut changes = Vec::new();
    let mut out = Vec::new();
    for line in text.lines() {
        let Some(reference) = uses_reference(line) else {
            out.push(line.to_string());
            continue;
        };
        let Some((repo, subpath, _)) = split_uses(reference) else {
            out.push(line.to_string());
            continue;
        };
        let comment = pin_comment(line);
        let Some(resolved) = lookup(&repo, comment) else {
            out.push(line.to_string());
            continue;
        };
        let new_reference = format!("{repo}{subpath}@{}", resolved.sha);
        let new_comment = rewritten_comment(comment, &resolved);
        let desired = match &new_comment {
            Some(comment) => format!("{new_reference} # {comment}"),
            None => new_reference.clone(),
        };
        let existing = match comment {
            Some(comment) => format!("{reference} # {comment}"),
            None => reference.to_string(),
        };
        if existing == desired {
            out.push(line.to_string());
            continue;
        }
        if let Some(index) = line.find("uses:") {
            let prefix = &line[..index + "uses:".len()];
            let rewritten = format!("{prefix} {desired}");
            changes.push(Change {
                from: reference.to_string(),
                to: new_reference.clone(),
                version: new_comment.unwrap_or_default(),
            });
            out.push(rewritten);
        } else {
            out.push(line.to_string());
        }
    }
    let mut text = out.join("\n");
    if original_ended_with_newline {
        text.push('\n');
    }
    (text, changes)
}

/// Resolve a pin from the versions embedded in the shipped templates. Used by
/// `--offline` so an update still lands on the packaged baseline.
pub fn packaged_versions() -> BTreeMap<String, Resolved> {
    let mut map = BTreeMap::new();
    for (_, text) in crate::templates::TEMPLATES {
        for line in text.lines() {
            let Some(reference) = uses_reference(line) else {
                continue;
            };
            let Some((repo, _, sha)) = split_uses(reference) else {
                continue;
            };
            let Some(version) = pin_comment(line) else {
                continue;
            };
            if semver(version).is_none() && version.contains(char::is_whitespace) {
                continue;
            }
            map.entry(format!("{repo}|{version}"))
                .or_insert_with(|| Resolved {
                    version: version.to_string(),
                    sha,
                });
        }
    }
    map
}

/// Offline lookup: exact repo+version comment, then any packaged pin for the
/// repository.
pub fn packaged_lookup(
    packaged: &BTreeMap<String, Resolved>,
    repo: &str,
    comment: Option<&str>,
) -> Option<Resolved> {
    if let Some(comment) = comment {
        if let Some(found) = packaged.get(&format!("{repo}|{comment}")) {
            return Some(found.clone());
        }
    }
    packaged
        .iter()
        .find(|(key, _)| key.starts_with(&format!("{repo}|")))
        .map(|(_, value)| value.clone())
}

/// Online lookup with caching; a `None` result is cached too so a repo that
/// cannot be read is only asked once.
pub fn online_lookup<'a>(
    base: &'a str,
    token: Option<&'a str>,
    cache: &'a mut BTreeMap<String, Option<Resolved>>,
) -> impl FnMut(&str, Option<&str>) -> Option<Resolved> + 'a {
    move |repo, comment| resolve_cached(base, token, cache, repo, comment)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub from: String,
    pub to: String,
    pub version: String,
}

/// Resolve every workflow's action pins into an object keyed by `repo|comment`
/// for the online `actions-current` control.
pub fn collect_updates(base: &str, token: Option<&str>, workflows: &[Workflow]) -> Value {
    let mut cache: BTreeMap<String, Option<Resolved>> = BTreeMap::new();
    let mut entries = Map::new();
    for workflow in workflows.iter().filter(|w| w.is_github()) {
        for line in workflow.raw.lines() {
            let Some(reference) = uses_reference(line) else {
                continue;
            };
            let Some((repo, _, _)) = split_uses(reference) else {
                continue;
            };
            let comment = pin_comment(line);
            let key = format!("{repo}|{}", comment.unwrap_or(""));
            if entries.contains_key(&key) {
                continue;
            }
            let resolved = resolve_cached(base, token, &mut cache, &repo, comment);
            let value = match resolved {
                Some(resolved) => json!({
                    "latest_version": resolved.version,
                    "latest_sha": resolved.sha,
                }),
                None => Value::Null,
            };
            entries.insert(key, value);
        }
    }
    Value::Object(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::tests::serve;

    fn route(path: &str, body: Value) -> (String, u16, String) {
        (path.to_string(), 200, body.to_string())
    }

    #[test]
    fn splits_action_references() {
        assert_eq!(
            split_uses("actions/checkout@abc"),
            Some((
                "actions/checkout".to_string(),
                String::new(),
                "abc".to_string()
            ))
        );
        assert_eq!(
            split_uses("github/codeql-action/init@abc"),
            Some((
                "github/codeql-action".to_string(),
                "/init".to_string(),
                "abc".to_string()
            ))
        );
        assert_eq!(split_uses("./local@x"), None);
        assert_eq!(split_uses("docker://alpine@sha256:abc"), None);
        assert_eq!(split_uses("actions/checkout"), None);
    }

    #[test]
    fn semver_orders_and_ignores_prereleases() {
        assert_eq!(semver("v7.0.1"), Some((7, 0, 1)));
        assert_eq!(semver("v4"), Some((4, 0, 0)));
        assert_eq!(semver("1.2"), Some((1, 2, 0)));
        assert_eq!(semver("v4.0.0-rc.1"), None);
        assert_eq!(semver("codeql-bundle-v2.27.7"), None);
        assert!(semver("v7.0.1") > semver("v6.19.2"));
    }

    #[test]
    fn picks_the_highest_semver_tag() {
        let (base, _) = serve(vec![route(
            "/repos/actions/checkout/tags?per_page=100",
            json!([
                { "name": "v7.0.1", "commit": { "sha": "new" } },
                { "name": "v7.0.0", "commit": { "sha": "old" } },
                { "name": "v6.19.2", "commit": { "sha": "older" } },
                { "name": "v8-beta", "commit": { "sha": "beta" } }
            ]),
        )]);
        let resolved = resolve(&base, None, "actions/checkout", Some("v5.1.0")).expect("resolved");
        assert_eq!(resolved.version, "v7.0.1");
        assert_eq!(resolved.sha, "new");
    }

    #[test]
    fn follows_a_moving_ref_named_in_the_comment() {
        let (base, _) = serve(vec![route(
            "/repos/dtolnay/rust-toolchain/commits/stable",
            json!({ "sha": "current" }),
        )]);
        let resolved =
            resolve(&base, None, "dtolnay/rust-toolchain", Some("stable")).expect("resolved");
        assert_eq!(resolved.version, "stable");
        assert_eq!(resolved.sha, "current");
    }

    #[test]
    fn falls_back_to_the_default_branch_without_tags() {
        let (base, _) = serve(vec![
            route("/repos/tweedge/goodbar/tags?per_page=100", json!([])),
            route(
                "/repos/tweedge/goodbar",
                json!({ "default_branch": "trunk" }),
            ),
            route(
                "/repos/tweedge/goodbar/commits/trunk",
                json!({ "sha": "head" }),
            ),
        ]);
        let resolved = resolve(&base, None, "tweedge/goodbar", None).expect("resolved");
        assert_eq!(resolved.version, "trunk");
        assert_eq!(resolved.sha, "head");
    }

    #[test]
    fn rewrites_workflow_pins_preserving_subpaths() {
        let (base, _) = serve(vec![
            route(
                "/repos/actions/checkout/tags?per_page=100",
                json!([{ "name": "v7.0.1", "commit": { "sha": "1111111111111111111111111111111111111111" } }]),
            ),
            route(
                "/repos/github/codeql-action/tags?per_page=100",
                json!([{ "name": "v4.39.7", "commit": { "sha": "2222222222222222222222222222222222222222" } }]),
            ),
        ]);
        let text = "      - uses: actions/checkout@aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa # v5.1.0\n      - uses: github/codeql-action/init@bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb # v3.39.6\n      - run: echo hi\n";
        let mut cache = BTreeMap::new();
        let (out, changes) = rewrite_text(text, online_lookup(&base, None, &mut cache));
        assert!(
            out.contains("actions/checkout@1111111111111111111111111111111111111111 # v7.0.1"),
            "{out}"
        );
        assert!(
            out.contains(
                "github/codeql-action/init@2222222222222222222222222222222222222222 # v4.39.7"
            ),
            "{out}"
        );
        assert!(out.contains("- run: echo hi"), "{out}");
        assert_eq!(changes.len(), 2);
    }

    #[test]
    fn collect_updates_reports_each_pin() {
        let (base, _) = serve(vec![route(
            "/repos/actions/checkout/tags?per_page=100",
            json!([{ "name": "v7.0.1", "commit": { "sha": "new" } }]),
        )]);
        let workflow = Workflow {
            path: ".github/workflows/ci.yml".to_string(),
            platform: "github-actions",
            raw: "      - uses: actions/checkout@old # v5.1.0\n".to_string(),
            on_pull_request: true,
            pull_request_target: false,
            top_permissions: None,
            job_writes: Vec::new(),
            concurrency: false,
        };
        let updates = collect_updates(&base, None, &[workflow]);
        assert_eq!(
            updates["actions/checkout|v5.1.0"]["latest_version"],
            "v7.0.1"
        );
        assert_eq!(updates["actions/checkout|v5.1.0"]["latest_sha"], "new");
    }
}
