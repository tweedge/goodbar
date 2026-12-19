//! Baseline handling and grading.

use crate::baseline::parse_toml;
use crate::controls::{Control, CONTROLS};
use crate::model::{Checked, Context, Counts, Grade, Result, GAP, UNKNOWN};
use crate::text::read_text;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// Where a repository's configuration is discovered, in order. The primary
/// location is a single tool-named file at the repository root; the next few
/// are conventional places to stash it without adding a folder. The legacy
/// paths stay readable so existing repositories do not break.
const CONFIG_CANDIDATES: &[&str] = &[
    "goodbar.toml",
    ".goodbar.toml",
    ".github/goodbar.toml",
    ".config/goodbar.toml",
    "goodbar-baseline.toml",
    ".goodbar/baseline.toml",
    ".goodbar/baseline.json",
];

/// The audit record goodbar writes with `--write`, at the repository root.
pub const AUDIT_FILE: &str = "goodbar.audit.json";

/// Where goodbar looks for a committed audit record, in order. The legacy
/// `.goodbar/audit.json` path stays readable so an existing repository can be
/// migrated.
const AUDIT_CANDIDATES: &[&str] = &[AUDIT_FILE, ".goodbar/audit.json"];

pub fn find_audit(root: &Path) -> Option<String> {
    AUDIT_CANDIDATES
        .iter()
        .find(|c| root.join(c).is_file())
        .map(|c| (*c).to_string())
}

/// The repository's configuration (the baseline), or `{}` when it has none.
/// A configuration that cannot be read or parsed is reported, never fatal.
pub fn load_baseline(root: &Path, explicit: Option<&str>) -> Value {
    let path: Option<PathBuf> = match explicit {
        Some(p) => Some(if Path::new(p).is_absolute() {
            p.into()
        } else {
            root.join(p)
        }),
        None => CONFIG_CANDIDATES
            .iter()
            .map(|c| root.join(c))
            .find(|p| p.is_file()),
    };
    let Some(path) = path else { return json!({}) };
    let shown = path
        .strip_prefix(root)
        .unwrap_or(&path)
        .display()
        .to_string()
        .replace('\\', "/");
    let Some(text) = read_text(&path) else {
        return json!({ "path": shown, "error": "unreadable" });
    };
    let parsed = if path.extension().is_some_and(|e| e == "json") {
        serde_json::from_str::<Value>(&text).ok()
    } else {
        parse_toml(&text).ok()
    };
    match parsed {
        Some(Value::Object(mut map)) => {
            map.insert("path".into(), Value::String(shown));
            Value::Object(map)
        }
        _ => json!({ "path": shown, "error": "could not parse baseline" }),
    }
}

fn is_expired(expires: &str) -> bool {
    let parts: Vec<i64> = expires.split('-').filter_map(|p| p.parse().ok()).collect();
    if parts.len() != 3 {
        return false;
    }
    crate::clock::days_from_civil(parts[0], parts[1], parts[2]) < crate::clock::days_since_epoch()
}

/// The profile the baseline declares, or the default. An unknown name falls
/// back to the default rather than failing the audit.
pub fn profile_name(baseline: &Value) -> &'static str {
    baseline
        .get("meta")
        .and_then(|meta| meta.get("profile"))
        .and_then(Value::as_str)
        .and_then(crate::controls::profile)
        .map_or(crate::controls::DEFAULT_PROFILE, |profile| profile.name)
}

/// The tier in effect for a control, plus the baseline record that changed it.
/// The profile sets the default tier; an explicit override wins over it.
pub fn effective_tier(control: &Control, baseline: &Value) -> (&'static str, Option<Value>) {
    let name = profile_name(baseline);
    let preset = crate::controls::profile(name)
        .and_then(|profile| profile.tiers.iter().find(|(id, _)| *id == control.id))
        .map(|(_, tier)| *tier);
    let default_tier = preset.unwrap_or(control.tier);

    let Some(entry) = baseline
        .get("overrides")
        .and_then(Value::as_object)
        .and_then(|overrides| overrides.get(control.id))
    else {
        let record = preset.map(|tier| {
            json!({
                "tier": tier,
                "reason": format!("profile `{name}`"),
                "profile": name,
                "default": true,
                "expires": Value::Null,
                "expired": false,
                "source": baseline.get("path"),
            })
        });
        return (default_tier, record);
    };

    let tier: &'static str = match entry.get("tier").and_then(Value::as_str) {
        Some("required") => "required",
        Some("recommended") => "recommended",
        Some("advisory") => "advisory",
        Some("off") => "off",
        _ => default_tier,
    };
    let expires = entry.get("expires").and_then(Value::as_str);
    let record = json!({
        "tier": tier,
        "reason": entry.get("reason").and_then(Value::as_str).unwrap_or(""),
        "profile": name,
        "expires": expires,
        "expired": expires.is_some_and(is_expired),
        "source": baseline.get("path"),
    });
    (tier, Some(record))
}

/// Run every control. One control cannot take the audit down: a check that
/// panics is reported as unknown and the rest still run.
pub fn run_checks(ctx: &Context) -> Vec<Checked> {
    CONTROLS
        .iter()
        .map(|control| {
            let (tier, record) = effective_tier(control, &ctx.baseline);
            let mut result = if tier == "off" {
                let reason = record
                    .as_ref()
                    .and_then(|r| r.get("reason"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                Result::new(
                    control.id,
                    UNKNOWN,
                    format!("Control disabled by baseline: {reason}"),
                )
            } else {
                match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    crate::checks::check(ctx, control.id)
                })) {
                    Ok(Some(result)) => result,
                    Ok(None) => Result::new(
                        control.id,
                        GAP,
                        "No implementation available for this control.",
                    ),
                    Err(_) => Result::new(
                        control.id,
                        UNKNOWN,
                        "The check failed to run (internal error).",
                    ),
                }
            };
            if let Some(record) = record {
                // A profile default is not a waiver; keep the two apart so a
                // consumer can tell them apart.
                let key = if record.get("default").and_then(Value::as_bool) == Some(true) {
                    "profile_default"
                } else {
                    "baseline_override"
                };
                result.details[key] = record;
            }
            (*control, result, tier)
        })
        .collect()
}

pub fn grade(checked: &[Checked]) -> Grade {
    let mut required = Counts::default();
    let mut recommended = Counts::default();
    let mut advisory = Counts::default();
    for (_, result, tier) in checked {
        match *tier {
            "required" => required.add(result.status),
            "recommended" => recommended.add(result.status),
            "advisory" => advisory.add(result.status),
            _ => {}
        }
    }

    let ratio = required.ratio();
    let letter = if required.fail == 0 && required.unknown == 0 {
        "A"
    } else if ratio >= 0.9 {
        "B"
    } else if ratio >= 0.7 {
        "C"
    } else if ratio >= 0.5 {
        "D"
    } else {
        "F"
    };

    let categories = crate::controls::CATEGORIES
        .iter()
        .map(|category| {
            let mut counts = Counts::default();
            for (control, result, tier) in checked {
                if control.category == category.id && *tier == "required" {
                    counts.add(result.status);
                }
            }
            json!({
                "id": category.id,
                "title": category.title,
                "summary": category.summary,
                "required_pass": counts.pass,
                "required_fail": counts.fail,
                "required_unknown": counts.unknown,
            })
        })
        .collect();

    let mut notes = Vec::new();
    if required.unknown > 0 {
        notes.push(format!(
            "{} required control(s) could not be verified offline; re-run with --online for a final grade.",
            required.unknown
        ));
    }
    let gaps = checked
        .iter()
        .filter(|(_, result, _)| result.status == GAP)
        .count();
    if gaps > 0 {
        notes.push(format!(
            "{gaps} control(s) have no implementation (reported as gaps)."
        ));
    }

    Grade {
        letter,
        at_bar: matches!(letter, "A" | "B"),
        required,
        recommended,
        advisory,
        categories,
        notes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expiry_uses_utc_days() {
        assert!(is_expired("2000-01-01"));
        assert!(!is_expired("2999-01-01"));
        assert!(!is_expired("not a date"));
    }

    #[test]
    fn the_profile_sets_the_default_tier() {
        let control = CONTROLS
            .iter()
            .find(|c| c.id == "review-required")
            .expect("control exists");
        assert_eq!(effective_tier(control, &json!({})).0, "recommended");
        assert_eq!(
            effective_tier(control, &json!({ "meta": { "profile": "solo" } })).0,
            "recommended"
        );
        let (tier, record) = effective_tier(control, &json!({ "meta": { "profile": "team" } }));
        assert_eq!(tier, "required");
        let record = record.expect("profile record");
        assert_eq!(record["default"], true);
        assert_eq!(record["reason"], "profile `team`");
        assert_eq!(
            effective_tier(control, &json!({ "meta": { "profile": "hardened" } })).0,
            "required"
        );
        assert_eq!(
            effective_tier(control, &json!({ "meta": { "profile": "nonsense" } })).0,
            "recommended"
        );

        // An explicit override still wins over the profile.
        let overridden = json!({
            "meta": { "profile": "team" },
            "overrides": { "review-required": { "tier": "advisory", "reason": "pair programming" } }
        });
        let (tier, record) = effective_tier(control, &overridden);
        assert_eq!(tier, "advisory");
        assert_eq!(
            record.expect("override record")["default"],
            Value::Null,
            "an explicit override is not a profile default"
        );

        let other = CONTROLS
            .iter()
            .find(|c| c.id == "lint-in-ci")
            .expect("control exists");
        assert_eq!(
            effective_tier(other, &json!({ "meta": { "profile": "team" } })),
            ("required", None)
        );
    }

    #[test]
    fn tiers_come_from_the_baseline() {
        let control = CONTROLS
            .iter()
            .find(|c| c.id == "lint-in-ci")
            .expect("control exists");
        let baseline = json!({ "overrides": { "lint-in-ci": { "tier": "off", "reason": "why" } } });
        let (tier, record) = effective_tier(control, &baseline);
        assert_eq!(tier, "off");
        assert_eq!(record.expect("record")["reason"], "why");
        assert_eq!(effective_tier(control, &json!({})).0, "required");
    }
}
