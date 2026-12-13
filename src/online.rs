//! Online checks. Optional: the audit runs fully offline without them.
//!
//! Only the GitHub CLI is used, and only when `--online` is passed. Results
//! are cached in the context so each endpoint is queried once.

use crate::detect::owner_repo;
use crate::model::Context;
use serde_json::{json, Map, Value};
use std::env;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(25);

fn gh_path() -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?)
        .map(|dir| dir.join("gh"))
        .find(|p| p.is_file())
}

/// What an API call came back with. A call that failed is not the same as a
/// resource that does not exist, so the caller records it as unreadable.
enum Api {
    Value(Value),
    NotFound,
    Failed,
}

/// Run `gh api ...`. Responses are small (repository settings, protection,
/// rulesets), so the pipe cannot fill while we wait.
fn gh(args: &[&str]) -> Api {
    let Some(path) = gh_path() else {
        return Api::Failed;
    };
    let Ok(mut child) = Command::new(path)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    else {
        return Api::Failed;
    };
    let deadline = Instant::now() + TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => sleep(Duration::from_millis(50)),
            Ok(None) => {
                let _ = child.kill();
                return Api::Failed;
            }
            Err(_) => return Api::Failed,
        }
    }
    let Ok(out) = child.wait_with_output() else {
        return Api::Failed;
    };
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return if stderr.contains("HTTP 404") {
            Api::NotFound
        } else {
            Api::Failed
        };
    }
    serde_json::from_str(String::from_utf8_lossy(&out.stdout).trim())
        .map_or(Api::Failed, Api::Value)
}

/// Repository settings and branch protection. `available: false` when offline.
pub fn collect(ctx: &Context) -> Value {
    if gh_path().is_none() {
        return json!({ "available": false, "reason": "gh CLI not found" });
    }
    let Some(owner_repo) = ctx.remote.as_deref().and_then(owner_repo) else {
        return json!({ "available": false, "reason": "no GitHub remote detected" });
    };

    let mut data = Map::new();
    let mut unreadable: Vec<String> = Vec::new();
    data.insert("available".into(), Value::Bool(true));
    data.insert("owner_repo".into(), Value::from(owner_repo.clone()));

    let mut branch = ctx.default_branch.clone();
    match gh(&["api", &format!("repos/{owner_repo}")]) {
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

    match gh(&[
        "api",
        &format!("repos/{owner_repo}/branches/{branch}/protection"),
    ]) {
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
                    "required_approving_review_count": reviews.and_then(|r| r.get("required_approving_review_count")),
                    "require_code_owner_reviews": reviews.and_then(|r| r.get("require_code_owner_reviews")),
                    "dismiss_stale_reviews": reviews.and_then(|r| r.get("dismiss_stale_reviews")),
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
            unreadable.push(format!("branch protection for {branch}"));
            data.insert("protection".into(), Value::Null);
        }
    }

    match gh(&["api", &format!("repos/{owner_repo}/rulesets")]) {
        Api::Value(Value::Array(items)) => {
            // The list endpoint omits the rules themselves, so fetch each ruleset.
            let summary: Vec<Value> = items
                .iter()
                .map(|r| {
                    let id = r.get("id").and_then(Value::as_u64);
                    let detail = match id
                        .map(|id| gh(&["api", &format!("repos/{owner_repo}/rulesets/{id}")]))
                    {
                        Some(Api::Value(detail)) => detail,
                        _ => {
                            let name = id.map_or_else(|| "?".to_string(), |id| id.to_string());
                            unreadable.push(format!("ruleset {name}"));
                            Value::Null
                        }
                    };
                    json!({
                        "name": r.get("name"),
                        "enforcement": r.get("enforcement"),
                        "target": r.get("target"),
                        "conditions": detail.get("conditions"),
                        "rules": detail.get("rules"),
                        "bypass_actors": detail.get("bypass_actors"),
                    })
                })
                .collect();
            data.insert("rulesets".into(), Value::Array(summary));
        }
        _ => unreadable.push("rulesets".to_string()),
    }

    data.insert(
        "unreadable".into(),
        Value::Array(unreadable.into_iter().map(Value::from).collect()),
    );
    Value::Object(data)
}
