//! Online checks: repository settings, branch protection and rulesets, read
//! from the GitHub API over HTTPS. Every other check is static.

use crate::detect::owner_repo;
use crate::http::{self, Api};
use crate::model::Context;
use serde_json::{json, Map, Value};
use std::env;

const PER_PAGE: usize = 100;

/// The API base URL: `GITHUB_API_URL` (set by Actions on Enterprise),
/// `https://{GH_HOST}/api/v3`, or github.com.
pub fn api_base() -> String {
    let from_env = |name: &str| env::var(name).ok().filter(|value| !value.trim().is_empty());
    if let Some(url) = from_env("GITHUB_API_URL") {
        return url.trim_end_matches('/').to_string();
    }
    if let Some(host) = from_env("GH_HOST") {
        return format!("https://{}/api/v3", host.trim_end_matches('/'));
    }
    "https://api.github.com".to_string()
}

/// The token to authenticate with, if the environment has one. Without a
/// token the public API still answers for public repositories.
pub fn token() -> Option<String> {
    ["GITHUB_TOKEN", "GH_TOKEN"]
        .iter()
        .find_map(|name| env::var(name).ok().filter(|value| !value.trim().is_empty()))
}

/// `owner/repo` for the audit: the GitHub origin, or `GITHUB_REPOSITORY`
/// when online checks are forced and the origin is not GitHub.
fn target(ctx: &Context, forced: bool) -> Option<String> {
    ctx.remote.as_deref().and_then(owner_repo).or_else(|| {
        forced
            .then(|| env::var("GITHUB_REPOSITORY").ok())
            .flatten()
            .filter(|value| value.contains('/'))
    })
}

/// Repository settings, branch protection and rulesets, plus the newest
/// release of every action pinned in the workflows. `available: false` when
/// there is no GitHub repository to read.
pub fn collect(ctx: &Context, forced: bool) -> Value {
    let base = api_base();
    let token = token();
    let updates = crate::actions::collect_updates(&base, token.as_deref(), &ctx.workflows);
    let Some(owner_repo) = target(ctx, forced) else {
        return json!({
            "available": false,
            "reason": "no GitHub remote detected",
            "actions": updates,
        });
    };
    let mut data = collect_from(&base, token.as_deref(), &owner_repo, &ctx.default_branch);
    data["actions"] = updates;
    data
}

/// Where a ruleset's details live: repository rulesets under the repository,
/// inherited ones under the organization that owns them.
fn ruleset_path(owner_repo: &str, listed: &Value) -> Option<String> {
    let id = listed.get("id")?.as_u64()?;
    if listed.get("source_type").and_then(Value::as_str) == Some("Organization") {
        let org = listed.get("source").and_then(Value::as_str)?;
        Some(format!("orgs/{org}/rulesets/{id}"))
    } else {
        Some(format!("repos/{owner_repo}/rulesets/{id}"))
    }
}

/// The API conversation. The base URL and token are parameters so tests can
/// point it at a local server.
pub fn collect_from(
    base: &str,
    token: Option<&str>,
    owner_repo: &str,
    default_branch: &str,
) -> Value {
    let mut data = Map::new();
    let mut unreadable: Vec<String> = Vec::new();
    data.insert("available".into(), Value::Bool(true));
    data.insert("owner_repo".into(), Value::from(owner_repo));

    let mut branch = default_branch.to_string();
    match http::get(&format!("{base}/repos/{owner_repo}"), token) {
        Api::Value(repo) if repo.is_object() => {
            let mut summary = Map::new();
            for key in [
                "private",
                "default_branch",
                "security_and_analysis",
                "allow_auto_merge",
                "delete_branch_on_merge",
            ] {
                summary.insert(
                    key.to_string(),
                    repo.get(key).cloned().unwrap_or(Value::Null),
                );
            }
            if let Some(default_branch) = repo.get("default_branch").and_then(Value::as_str) {
                branch = default_branch.to_string();
            }
            data.insert("repo".into(), Value::Object(summary));
        }
        _ => unreadable.push("repository settings".to_string()),
    }
    data.insert("default_branch".into(), Value::from(branch.clone()));

    match http::get(
        &format!("{base}/repos/{owner_repo}/branches/{branch}/protection"),
        token,
    ) {
        Api::Value(prot) if prot.is_object() => {
            let checks = prot.get("required_status_checks");
            let mut contexts = checks
                .and_then(|c| c.get("contexts"))
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            if contexts.is_empty() {
                contexts = checks
                    .and_then(|c| c.get("checks"))
                    .and_then(Value::as_array)
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(|c| c.get("context").cloned())
                            .collect()
                    })
                    .unwrap_or_default();
            }
            let reviews = prot.get("required_pull_request_reviews");
            let enabled = |key: &str| prot.get(key).and_then(|v| v.get("enabled")).cloned();
            data.insert(
                "protection".into(),
                json!({
                    "required_status_checks": contexts,
                    "strict": checks.and_then(|c| c.get("strict")),
                    "pull_request_required": reviews.is_some_and(|reviews| !reviews.is_null()),
                    "required_approving_review_count": reviews.and_then(|r| r.get("required_approving_review_count")),
                    "require_code_owner_reviews": reviews.and_then(|r| r.get("require_code_owner_reviews")),
                    "dismiss_stale_reviews": reviews.and_then(|r| r.get("dismiss_stale_reviews")),
                    "require_last_push_approval": reviews.and_then(|r| r.get("require_last_push_approval")),
                    "enforce_admins": enabled("enforce_admins"),
                    "allow_force_pushes": enabled("allow_force_pushes"),
                    "allow_deletions": enabled("allow_deletions"),
                }),
            );
        }
        Api::NotFound => {
            data.insert("protection".into(), Value::Null);
        }
        _ => {
            // The protection endpoint needs a token, but the branch summary is
            // public and says whether classic protection is off entirely.
            let branch_url = format!("{base}/repos/{owner_repo}/branches/{branch}");
            let classic_off = match http::get(&branch_url, token) {
                Api::Value(branch) => {
                    let protected = branch.get("protected").and_then(Value::as_bool);
                    let enabled = branch
                        .get("protection")
                        .and_then(|p| p.get("enabled"))
                        .and_then(Value::as_bool);
                    protected == Some(false) || (protected == Some(true) && enabled == Some(false))
                }
                _ => false,
            };
            if !classic_off {
                unreadable.push(format!("branch protection for {branch}"));
            }
            data.insert("protection".into(), Value::Null);
        }
    }

    // The list endpoint omits the rules themselves, so fetch each ruleset.
    let mut listed = Vec::new();
    let mut page = 1;
    loop {
        let url = format!("{base}/repos/{owner_repo}/rulesets?per_page={PER_PAGE}&page={page}");
        match http::get(&url, token) {
            Api::Value(Value::Array(items)) => {
                let count = items.len();
                listed.extend(items);
                if count < PER_PAGE {
                    break;
                }
                page += 1;
            }
            _ => {
                unreadable.push("rulesets".to_string());
                break;
            }
        }
    }
    let summary: Vec<Value> = listed
        .iter()
        .map(|r| {
            let path = ruleset_path(owner_repo, r);
            let detail = match path
                .as_deref()
                .map(|path| http::get(&format!("{base}/{path}"), token))
            {
                Some(Api::Value(detail)) => detail,
                _ => {
                    let name = r.get("name").and_then(Value::as_str).unwrap_or("?");
                    unreadable.push(format!("ruleset {name}"));
                    Value::Null
                }
            };
            json!({
                "name": r.get("name"),
                "source": r.get("source"),
                "source_type": r.get("source_type"),
                "enforcement": r.get("enforcement"),
                "target": r.get("target"),
                "conditions": detail.get("conditions"),
                "rules": detail.get("rules"),
                "bypass_actors": detail.get("bypass_actors"),
            })
        })
        .collect();
    data.insert("rulesets".into(), Value::Array(summary));

    data.insert(
        "unreadable".into(),
        Value::Array(unreadable.into_iter().map(Value::from).collect()),
    );
    Value::Object(data)
}

#[cfg(test)]
mod tests {
    use super::{collect_from, ruleset_path};
    use crate::http::tests::serve;
    use serde_json::{json, Value};

    fn route(path: &str, body: Value) -> (String, u16, String) {
        (path.to_string(), 200, body.to_string())
    }

    #[test]
    fn reads_settings_protection_and_rulesets() {
        let (base, seen) = serve(vec![
            route(
                "/repos/o/r",
                json!({
                    "default_branch": "main",
                    "security_and_analysis": { "secret_scanning": { "status": "enabled" } }
                }),
            ),
            route(
                "/repos/o/r/branches/main/protection",
                json!({
                    "required_status_checks": { "contexts": ["ci"] },
                    "required_pull_request_reviews": { "required_approving_review_count": 1 },
                    "enforce_admins": { "enabled": true }
                }),
            ),
            route(
                "/repos/o/r/rulesets?per_page=100&page=1",
                json!([{ "id": 7, "name": "bar", "source": "o/r", "source_type": "Repository", "enforcement": "active", "target": "branch" }]),
            ),
            route(
                "/repos/o/r/rulesets/7",
                json!({
                    "conditions": { "ref_name": { "include": ["~DEFAULT_BRANCH"], "exclude": [] } },
                    "rules": [{ "type": "deletion" }, { "type": "non_fast_forward" }],
                    "bypass_actors": []
                }),
            ),
        ]);

        let data = collect_from(&base, Some("t"), "o/r", "trunk");
        assert_eq!(data["available"], true);
        assert_eq!(
            data["default_branch"], "main",
            "the API's default branch wins"
        );
        assert_eq!(
            data["repo"]["security_and_analysis"]["secret_scanning"]["status"],
            "enabled"
        );
        assert_eq!(data["protection"]["pull_request_required"], true);
        assert_eq!(data["protection"]["required_status_checks"], json!(["ci"]));
        assert_eq!(data["protection"]["enforce_admins"], true);
        assert_eq!(data["rulesets"][0]["rules"][1]["type"], "non_fast_forward");
        assert_eq!(data["unreadable"], json!([]));

        let requests = seen.lock().expect("log").join("").to_lowercase();
        assert_eq!(
            requests.matches("authorization: bearer t").count(),
            4,
            "every request carries the token"
        );
    }

    #[test]
    fn inherited_rulesets_are_read_from_the_organization() {
        let repo_level =
            json!({ "id": 1, "source": "tweedge/goodbar", "source_type": "Repository" });
        assert_eq!(
            ruleset_path("tweedge/goodbar", &repo_level).as_deref(),
            Some("repos/tweedge/goodbar/rulesets/1")
        );
        let inherited = json!({ "id": 2, "source": "tweedge", "source_type": "Organization" });
        assert_eq!(
            ruleset_path("tweedge/goodbar", &inherited).as_deref(),
            Some("orgs/tweedge/rulesets/2")
        );
        assert_eq!(
            ruleset_path("tweedge/goodbar", &json!({ "source_type": "Organization" })),
            None
        );

        let (base, _) = serve(vec![
            route(
                "/repos/o/r/rulesets?per_page=100&page=1",
                json!([{ "id": 9, "name": "org bar", "source": "acme", "source_type": "Organization", "enforcement": "active", "target": "branch" }]),
            ),
            route(
                "/orgs/acme/rulesets/9",
                json!({ "rules": [{ "type": "deletion" }] }),
            ),
        ]);
        let data = collect_from(&base, None, "o/r", "main");
        assert_eq!(data["rulesets"][0]["source_type"], "Organization");
        assert_eq!(data["rulesets"][0]["rules"][0]["type"], "deletion");
        // A protection endpoint that answers 404 is "no protection", not a failure.
        assert_eq!(data["unreadable"], json!(["repository settings"]));
        assert_eq!(data["protection"], Value::Null);
    }

    #[test]
    fn an_unreadable_endpoint_is_recorded_not_treated_as_absent() {
        let (base, _) = serve(vec![
            ("/repos/o/r".to_string(), 500, "{}".to_string()),
            (
                "/repos/o/r/branches/main/protection".to_string(),
                403,
                "{}".to_string(),
            ),
            route(
                "/repos/o/r/rulesets?per_page=100&page=1",
                json!([{ "id": 7, "name": "bar", "source_type": "Repository" }]),
            ),
            ("/repos/o/r/rulesets/7".to_string(), 500, "{}".to_string()),
        ]);
        let data = collect_from(&base, None, "o/r", "main");
        assert_eq!(
            data["unreadable"],
            json!([
                "repository settings",
                "branch protection for main",
                "ruleset bar"
            ])
        );
        assert_eq!(data["protection"], Value::Null);
        assert_eq!(data["rulesets"][0]["rules"], Value::Null);
    }

    #[test]
    fn protection_off_is_confirmed_from_the_public_branch_summary() {
        let (base, _) = serve(vec![
            (
                "/repos/o/r/branches/main/protection".to_string(),
                401,
                "{}".to_string(),
            ),
            route(
                "/repos/o/r/branches/main",
                json!({
                    "protected": true,
                    "protection": { "enabled": false, "required_status_checks": { "enforcement_level": "off" } }
                }),
            ),
            route(
                "/repos/o/r/rulesets?per_page=100&page=1",
                json!([{ "id": 7, "name": "bar", "source_type": "Repository", "enforcement": "active", "target": "branch" }]),
            ),
            route(
                "/repos/o/r/rulesets/7",
                json!({
                    "conditions": { "ref_name": { "include": ["~DEFAULT_BRANCH"], "exclude": [] } },
                    "rules": [{ "type": "deletion" }],
                    "bypass_actors": []
                }),
            ),
        ]);
        let data = collect_from(&base, None, "o/r", "main");
        assert_eq!(data["protection"], Value::Null);
        assert!(
            !data["unreadable"]
                .as_array()
                .expect("unreadable")
                .iter()
                .any(|item| item
                    .as_str()
                    .is_some_and(|s| s.starts_with("branch protection"))),
            "protection off is settled, not unreadable: {}",
            data["unreadable"]
        );
    }

    #[test]
    fn protection_unknown_stays_unreadable_without_the_branch_summary() {
        let (base, _) = serve(vec![
            (
                "/repos/o/r/branches/main/protection".to_string(),
                401,
                "{}".to_string(),
            ),
            route(
                "/repos/o/r/branches/main",
                json!({ "protected": true, "protection": { "enabled": true } }),
            ),
        ]);
        let data = collect_from(&base, None, "o/r", "main");
        assert!(data["unreadable"]
            .as_array()
            .expect("unreadable")
            .iter()
            .any(|item| item == "branch protection for main"));
    }

    #[test]
    fn ruleset_pages_are_followed() {
        let first: Vec<Value> = (1..=100)
            .map(|id| json!({ "id": id, "name": format!("r{id}") }))
            .collect();
        let (base, _) = serve(vec![
            route(
                "/repos/o/r/rulesets?per_page=100&page=1",
                Value::Array(first),
            ),
            route(
                "/repos/o/r/rulesets?per_page=100&page=2",
                json!([{ "id": 101, "name": "r101" }]),
            ),
            route("/repos/o/r/rulesets/*", json!({ "rules": [] })),
        ]);
        let data = collect_from(&base, None, "o/r", "main");
        assert_eq!(data["rulesets"].as_array().expect("rulesets").len(), 101);
        // A protection endpoint that answers 404 is "no protection", not a failure.
        assert_eq!(data["unreadable"], json!(["repository settings"]));
        assert_eq!(data["protection"], Value::Null);
    }
}
