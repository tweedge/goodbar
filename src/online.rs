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

/// Run `gh api ...` and parse stdout as JSON. Responses are small (repository
/// settings, protection, rulesets), so the pipe cannot fill while we wait.
fn gh(args: &[&str]) -> Option<Value> {
    let mut child = Command::new(gh_path()?)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => sleep(Duration::from_millis(50)),
            Ok(None) => {
                let _ = child.kill();
                return None;
            }
            Err(_) => return None,
        }
    }
    let out = child.wait_with_output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if text.is_empty() {
        return None;
    }
    serde_json::from_str(&text).ok()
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
    data.insert("available".into(), Value::Bool(true));
    data.insert("owner_repo".into(), Value::from(owner_repo.clone()));

    let mut branch = ctx.default_branch.clone();
    if let Some(repo) = gh(&["api", &format!("repos/{owner_repo}")]).filter(Value::is_object) {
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
    data.insert("default_branch".into(), Value::from(branch.clone()));

    match gh(&[
        "api",
        &format!("repos/{owner_repo}/branches/{branch}/protection"),
    ])
    .filter(Value::is_object)
    {
        Some(prot) => {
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
        None => {
            data.insert("protection".into(), Value::Null);
        }
    }

    if let Some(rulesets) =
        gh(&["api", &format!("repos/{owner_repo}/rulesets")]).filter(Value::is_array)
    {
        // The list endpoint omits the rules themselves, so fetch each ruleset.
        let summary: Vec<Value> = rulesets
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .map(|r| {
                        let detail = r
                            .get("id")
                            .and_then(Value::as_u64)
                            .and_then(|id| {
                                gh(&["api", &format!("repos/{owner_repo}/rulesets/{id}")])
                            })
                            .unwrap_or(Value::Null);
                        json!({
                            "name": r.get("name"),
                            "enforcement": r.get("enforcement"),
                            "target": r.get("target"),
                            "conditions": detail.get("conditions"),
                            "rules": detail.get("rules"),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        data.insert("rulesets".into(), Value::Array(summary));
    }

    Value::Object(data)
}
