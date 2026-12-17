//! Action pins: resolve the newest release of each GitHub Action and rewrite
//! `uses:` lines to the current commit SHA. Online only; offline callers keep
//! the versions embedded in the binary or the repository.

use crate::http::{self, Api};
use crate::model::Workflow;
use crate::text::uses_reference;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

const TAG_PAGE: usize = 100;
const MAX_TAG_PAGES: usize = 10;

#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    pub version: String,
    pub sha: String,
}

fn valid_segment(segment: &str) -> bool {
    !segment.is_empty()
        && segment
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        && segment != "."
        && segment != ".."
}

/// A ref or version comment safe to place in a URL path segment. No `..`,
/// whitespace, or query/fragment characters.
fn valid_ref(reference: &str) -> bool {
    !reference.is_empty()
        && reference.len() <= 100
        && !reference.contains("..")
        && reference
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c))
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
    if reference.is_empty() || reference.contains("..") || !valid_ref(reference) {
        return None;
    }
    let mut parts = name.split('/');
    let owner = parts.next().filter(|p| valid_segment(p))?;
    let repo = parts.next().filter(|p| valid_segment(p))?;
    let rest: Vec<&str> = parts.filter(|p| valid_segment(p)).collect();
    if rest.len() != name.split('/').count().saturating_sub(2) {
        return None;
    }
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
    if !valid_ref(reference) {
        return None;
    }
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
            // A moving ref (stable, nightly, a branch) must resolve to itself;
            // substituting a release tag would silently change the channel.
            return commit_of(base, token, repo, comment).map(|sha| Resolved {
                version: comment.to_string(),
                sha,
            });
        }
    }

    let mut best: Option<((u64, u64, u64), String, String)> = None;
    let mut saw_tags = false;
    let mut readable = false;
    for page in 1..=MAX_TAG_PAGES {
        let url = format!("{base}/repos/{repo}/tags?per_page={TAG_PAGE}&page={page}");
        match http::get(&url, token) {
            Api::Value(Value::Array(tags)) => {
                readable = true;
                saw_tags = saw_tags || !tags.is_empty();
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
                if tags.len() < TAG_PAGE {
                    break;
                }
            }
            // A failed or rate-limited lookup is not "no tags": refuse to
            // guess a version rather than silently falling back to HEAD.
            _ => return None,
        }
    }
    if let Some((_, version, sha)) = best {
        return Some(Resolved { version, sha });
    }
    if !readable || (saw_tags && best.is_none()) {
        // Either the tags could not be read, or tags exist but none is a
        // semantic version: do not silently rewrite to an arbitrary branch.
        return None;
    }

    // A repository with no tags at all: follow the default branch so actions
    // without releases still advance.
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

const MAX_LOOKUPS: usize = 128;

fn resolve_cached(
    base: &str,
    token: Option<&str>,
    cache: &mut BTreeMap<String, Option<Resolved>>,
    repo: &str,
    comment: Option<&str>,
) -> Option<Resolved> {
    if comment.is_some_and(|c| !valid_ref(c)) && comment.is_some_and(version_like) {
        return None;
    }
    let key = format!("{repo}|{}", comment.unwrap_or(""));
    if cache.contains_key(&key) {
        return cache.get(&key).cloned().flatten();
    }
    // Bound total lookups against untrusted workflow content, including
    // many distinct comments pointing at one repository.
    if cache.len() >= MAX_LOOKUPS {
        return None;
    }
    let resolved = resolve(base, token, repo, comment);
    cache.insert(key, resolved.clone());
    resolved
}

/// Rewrite every action pin in `text` using `lookup`. Returns the new text
/// and the changes made.
pub fn rewrite_text(
    text: &str,
    mut lookup: impl FnMut(&str, Option<&str>) -> Option<Resolved>,
) -> (String, Vec<Change>) {
    let original_ended_with_newline = text.ends_with('\n');
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut changes = Vec::new();
    let mut out = Vec::new();
    for line in text
        .lines()
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
    {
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
    let mut text = out.join(newline);
    if original_ended_with_newline {
        text.push_str(newline);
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
        // A moving channel (stable, nightly) must not become a release tag;
        // an older semantic version can advance to the packaged release.
        if version_like(comment) && semver(comment).is_none() {
            return None;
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
    let mut seen_repos: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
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
            // Bound work on untrusted workflow content: at most 64 distinct
            // action repositories per audit.
            if !seen_repos.contains(&repo) && seen_repos.len() >= 64 {
                entries.insert(key, Value::Null);
                continue;
            }
            seen_repos.insert(repo.clone());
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
            "/repos/actions/checkout/tags?per_page=100&page=1",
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
            route("/repos/tweedge/goodbar/tags?per_page=100&page=1", json!([])),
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
                "/repos/actions/checkout/tags?per_page=100&page=1",
                json!([{ "name": "v7.0.1", "commit": { "sha": "1111111111111111111111111111111111111111" } }]),
            ),
            route(
                "/repos/github/codeql-action/tags?per_page=100&page=1",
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
            "/repos/actions/checkout/tags?per_page=100&page=1",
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
    #[test]
    fn rejects_unsafe_or_unversioned_lookups() {
        assert!(split_uses("../../evil@abc").is_none());
        assert!(split_uses("actions/checkout@").is_none());
        assert!(split_uses("actions/checkout@..").is_none());
        assert!(split_uses("actions/checkout@v1?x").is_none());
        assert!(split_uses("actions/checkout@v1#frag").is_none());
        assert_eq!(semver("v7.0.1"), Some((7, 0, 1)));
    }

    #[test]
    fn tag_listing_reads_later_pages() {
        let first: Vec<Value> = (0..100)
            .map(|i| json!({"name": format!("v0.0.{i}"), "commit": {"sha": "old"}}))
            .collect();
        let (base, _) = serve(vec![
            route(
                "/repos/actions/checkout/tags?per_page=100&page=1",
                Value::Array(first),
            ),
            route(
                "/repos/actions/checkout/tags?per_page=100&page=2",
                json!([{"name":"v9.0.0","commit":{"sha":"new"}}]),
            ),
        ]);
        let resolved = resolve(&base, None, "actions/checkout", Some("v1.0.0")).expect("resolved");
        assert_eq!(resolved.version, "v9.0.0");
        assert_eq!(resolved.sha, "new");
    }

    #[test]
    fn failed_tag_lookup_returns_none_instead_of_head() {
        let (base, _) = serve(vec![(
            "/repos/actions/checkout/tags?per_page=100&page=1".to_string(),
            500,
            "{}".to_string(),
        )]);
        assert!(resolve(&base, None, "actions/checkout", Some("v1.0.0")).is_none());
    }

    #[test]
    fn rewrite_preserves_crlf_and_moving_channels() {
        let packaged = packaged_versions();
        let text = "      - uses: actions/checkout@old # v5.1.0\r\n      - uses: dtolnay/rust-toolchain@old # nightly\r\n";
        let (out, _) = rewrite_text(text, |repo, comment| {
            packaged_lookup(&packaged, repo, comment)
        });
        assert!(out.contains("\r\n"), "CRLF preserved");
        assert_eq!(out.matches("doc: nightly").count(), 0);
        // A packaged 'nightly' is not replaced with 'stable'.
        assert!(
            !out.contains("# stable\n      - uses: dtolnay/rust-toolchain"),
            "{out}"
        );
        let (out, _) = rewrite_text(text, |_, _| None);
        assert_eq!(out, text);
    }

    #[test]
    fn packaged_lookup_rejects_a_different_channel() {
        let packaged = packaged_versions();
        assert!(packaged_lookup(&packaged, "dtolnay/rust-toolchain", Some("nightly")).is_none());
        assert!(packaged_lookup(&packaged, "dtolnay/rust-toolchain", Some("stable")).is_some());
        // An older release pin can advance to the packaged release.
        assert!(packaged_lookup(&packaged, "actions/checkout", Some("v5.1.0")).is_some());
    }
}
