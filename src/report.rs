//! Rendering: JSON for machines, Markdown for humans and agents.

use crate::controls::{Control, RemediationDef, CATEGORIES, NOT_ENFORCED};
use crate::model::{Checked, Context, Grade, Result};
use crate::registry::{gaps_for_languages, Tool};
use serde_json::{json, Map, Value};

fn remediation_json(def: &RemediationDef) -> Value {
    let mut out = Map::new();
    out.insert(
        "steps".into(),
        Value::Array(def.steps.iter().map(|s| Value::from(*s)).collect()),
    );
    out.insert("verify".into(), Value::from(def.verify));
    if let Some(template) = def.template {
        out.insert("template".into(), Value::from(template));
    }
    if !def.tools.is_empty() {
        out.insert(
            "tools".into(),
            Value::Array(def.tools.iter().map(|t| Value::from(*t)).collect()),
        );
    }
    Value::Object(out)
}

fn control_json(control: &Control, result: &Result, tier: &str) -> Value {
    let mut entry = Map::new();
    entry.insert("id".into(), Value::from(control.id));
    entry.insert("title".into(), Value::from(control.title));
    entry.insert("category".into(), Value::from(control.category));
    entry.insert("tier".into(), Value::from(tier));
    entry.insert("enforced".into(), Value::from(control.enforced));
    entry.insert("why".into(), Value::from(control.why));
    entry.insert("how".into(), Value::from(control.how));
    entry.insert(
        "citations".into(),
        Value::Array(control.citations.iter().map(|c| Value::from(*c)).collect()),
    );
    entry.insert(
        "applies_to".into(),
        Value::Array(control.applies_to.iter().map(|a| Value::from(*a)).collect()),
    );
    entry.insert(
        "remediation".into(),
        result
            .remediation
            .as_ref()
            .map_or_else(|| remediation_json(&control.remediation), |r| r.to_json()),
    );
    entry.insert("status".into(), Value::from(result.status));
    entry.insert("summary".into(), Value::from(result.summary.clone()));
    entry.insert(
        "evidence".into(),
        Value::Array(result.evidence.iter().map(|e| e.to_json()).collect()),
    );
    entry.insert("details".into(), result.details.clone());
    if tier == "off" {
        entry.insert(
            "not_enforced_reason".into(),
            Value::from("disabled by baseline"),
        );
    }
    Value::Object(entry)
}

fn tool_json(tool: &Tool) -> Value {
    let mut out = Map::new();
    out.insert("id".into(), Value::from(tool.id));
    out.insert("title".into(), Value::from(tool.title));
    out.insert("kind".into(), Value::from(tool.kind));
    out.insert(
        "languages".into(),
        Value::Array(tool.languages.iter().map(|l| Value::from(*l)).collect()),
    );
    out.insert("what".into(), Value::from(tool.what));
    out.insert("why".into(), Value::from(tool.why));
    out.insert("install".into(), Value::from(tool.install));
    out.insert("invoke".into(), Value::from(tool.invoke));
    out.insert(
        "config".into(),
        Value::Array(tool.config.iter().map(|c| Value::from(*c)).collect()),
    );
    out.insert("docs".into(), tool.docs.map_or(Value::Null, Value::from));
    if tool.gap {
        out.insert("gap".into(), Value::Bool(true));
        out.insert(
            "gap_note".into(),
            tool.gap_note.map_or(Value::Null, Value::from),
        );
    }
    Value::Object(out)
}

pub fn control_doc(control: &Control) -> Value {
    control_json(
        control,
        &Result::new(control.id, "unknown", ""),
        control.tier,
    )
}

pub fn tool_doc(tool: &Tool) -> Value {
    tool_json(tool)
}

pub fn audit_json(ctx: &Context, checked: &[Checked], grade: &Grade, generated: &str) -> Value {
    json!({
        "schema": "goodbar-audit/1",
        "generated": generated,
        "repo": {
            "name": ctx.name,
            "path": ctx.root.display().to_string(),
            "default_branch": ctx.default_branch,
            "remote": ctx.remote,
        },
        "detected": {
            "languages": ctx.languages,
            "incidental_languages": ctx.incidental,
            "ci": ctx.ci,
            "package_managers": ctx.package_managers,
            "workflows": ctx.workflows.iter().map(|w| Value::from(w.path.clone())).collect::<Vec<_>>(),
        },
        "baseline": ctx.baseline,
        "profile": crate::grade::profile_name(&ctx.baseline),
        "ladders": crate::checks::ladders(ctx),
        "grade": {
            "letter": grade.letter,
            "at_bar": grade.at_bar,
            "required": grade.required.to_json(),
            "recommended": grade.recommended.to_json(),
            "advisory": grade.advisory.to_json(),
            "categories": grade.categories,
            "notes": grade.notes,
        },
        "controls": checked.iter().map(|(c, r, t)| control_json(c, r, t)).collect::<Vec<_>>(),
        "gaps": gaps_for_languages(&ctx.languages).iter().map(|t| tool_json(t)).collect::<Vec<_>>(),
        "not_enforced": NOT_ENFORCED.iter().map(|(control, reason, citation)| json!({
            "control": control,
            "reason": reason,
            "citations": [citation],
        })).collect::<Vec<_>>(),
    })
}

fn cell(text: &str) -> String {
    text.replace('|', "\\|")
}

fn table(headers: &[&str], rows: &[Vec<String>]) -> String {
    let mut out = format!(
        "| {} |\n| {} |\n",
        headers.join(" | "),
        headers
            .iter()
            .map(|_| "---")
            .collect::<Vec<_>>()
            .join(" | ")
    );
    for row in rows {
        out.push_str(&format!(
            "| {} |\n",
            row.iter().map(|c| cell(c)).collect::<Vec<_>>().join(" | ")
        ));
    }
    out
}

fn list(items: &[String]) -> String {
    if items.is_empty() {
        "none".to_string()
    } else {
        items.join(", ")
    }
}

pub fn render_markdown(ctx: &Context, checked: &[Checked], grade: &Grade) -> String {
    let mut out = format!("# goodbar audit: {}\n\n", ctx.name);
    out.push_str(&format!(
        "**Grade: {}** - required controls: {} pass / {} fail / {} unknown / {} n/a.\n\n",
        grade.letter,
        grade.required.pass,
        grade.required.fail,
        grade.required.unknown,
        grade.required.na
    ));
    for note in &grade.notes {
        out.push_str(&format!("> {note}\n\n"));
    }

    out.push_str("## Detected\n\n");
    out.push_str(&format!("- Languages: {}\n", list(&ctx.languages)));
    out.push_str(&format!("- CI platforms: {}\n", list(&ctx.ci)));
    out.push_str(&format!(
        "- Package managers: {}\n",
        list(&ctx.package_managers)
    ));
    out.push_str(&format!("- Workflows: {}\n\n", ctx.workflows.len()));

    for (tier, heading) in [
        ("required", "## Required controls"),
        ("recommended", "## Recommended controls"),
        ("advisory", "## Advisory (reported, not graded)"),
    ] {
        let rows: Vec<Vec<String>> = checked
            .iter()
            .filter(|(_, _, t)| *t == tier)
            .map(|(control, result, _)| {
                vec![
                    format!("`{}` - {}", control.id, control.title),
                    result.status.to_string(),
                    result.summary.clone(),
                ]
            })
            .collect();
        if rows.is_empty() {
            continue;
        }
        out.push_str(&format!(
            "{heading}\n\n{}\n",
            table(&["Control", "Status", "Summary"], &rows)
        ));
    }

    let ladders = crate::checks::ladders(ctx);
    if !ladders.is_empty() {
        out.push_str("## Ladders\n\n");
    }
    for ladder in ladders {
        let title = ladder["title"].as_str().unwrap_or("");
        let rungs = ladder["rungs"].as_array().map_or(&[][..], Vec::as_slice);
        let expected = ladder["expected"].as_u64().unwrap_or(1);
        let profile = ladder["profile"].as_str().unwrap_or("");
        let current = ladder["current"].as_u64();
        let level = |rung: u64| {
            rungs
                .get(rung.saturating_sub(1) as usize)
                .and_then(|r| r["level"].as_str())
                .unwrap_or("?")
                .to_string()
        };
        let position = match current {
            Some(0) => {
                "below rung 1 (a pull request rule, required status checks, or a code owner for the gates and the tests is missing)".to_string()
            }
            Some(current) => {
                let verdict = if current >= expected {
                    "at or above the rung your profile expects"
                } else {
                    "below the rung your profile expects"
                };
                format!(
                    "rung {current} of {} ({}), {verdict}",
                    rungs.len(),
                    level(current)
                )
            }
            None => "not determined (needs --online with a token that can read branch protection)"
                .to_string(),
        };
        out.push_str(&format!("### {title}: {position}\n\n"));
        out.push_str(&format!(
            "Profile `{profile}` expects rung {expected} ({}).\n\n",
            level(expected)
        ));
        let rows: Vec<Vec<String>> = rungs
            .iter()
            .map(|rung| {
                let number = rung["rung"].as_u64().unwrap_or(0);
                let status = match current {
                    Some(current) if current == number => "you are here",
                    _ if number == expected => "your profile",
                    _ => "",
                };
                vec![
                    format!("{number} {}", rung["level"].as_str().unwrap_or("")),
                    rung["who"].as_str().unwrap_or("").to_string(),
                    rung["needs"].as_str().unwrap_or("").to_string(),
                    status.to_string(),
                ]
            })
            .collect();
        out.push_str(&table(
            &["Rung", "Who it is for", "What it needs", "Status"],
            &rows,
        ));
        if let Some(next) = ladder["next"].as_object() {
            out.push_str(&format!(
                "\nNext rung, **{}**: {}\n",
                next["level"].as_str().unwrap_or(""),
                next["recommendation"].as_str().unwrap_or("")
            ));
        }
        out.push('\n');
    }

    out.push_str("## Categories\n\n");
    let category_rows: Vec<Vec<String>> = CATEGORIES
        .iter()
        .map(|category| {
            let counts = checked
                .iter()
                .filter(|(control, _, tier)| control.category == category.id && *tier == "required")
                .fold(
                    (0, 0, 0),
                    |(pass, fail, unknown), (_, result, _)| match result.status {
                        "pass" => (pass + 1, fail, unknown),
                        "fail" => (pass, fail + 1, unknown),
                        "unknown" => (pass, fail, unknown + 1),
                        _ => (pass, fail, unknown),
                    },
                );
            vec![
                category.title.to_string(),
                counts.0.to_string(),
                counts.1.to_string(),
                counts.2.to_string(),
            ]
        })
        .collect();
    out.push_str(&table(
        &["Category", "Pass", "Fail", "Unknown"],
        &category_rows,
    ));
    out.push('\n');

    out.push_str("## Not enforced (and why)\n\n");
    let not_enforced: Vec<Vec<String>> = NOT_ENFORCED
        .iter()
        .map(|(control, reason, _)| vec![control.to_string(), reason.to_string()])
        .collect();
    out.push_str(&table(&["Control", "Reason"], &not_enforced));
    out.push('\n');

    let gaps = gaps_for_languages(&ctx.languages);
    if !gaps.is_empty() {
        out.push_str("## Gaps (no tool exists yet)\n\n");
        let rows: Vec<Vec<String>> = gaps
            .iter()
            .map(|tool| {
                vec![
                    tool.title.to_string(),
                    tool.what.to_string(),
                    tool.gap_note.unwrap_or("").to_string(),
                ]
            })
            .collect();
        out.push_str(&table(&["Gap", "What it would do", "Note"], &rows));
        out.push('\n');
    }

    out.push_str("## How to read this\n\n");
    out.push_str("- A required control that fails is the work list; its `remediation.steps` in the JSON output say what to change.\n");
    out.push_str("- `unknown` means the check needs information goodbar cannot read offline; re-run with `--online`.\n");
    out.push_str("- Advisory controls are reported, never graded.\n");
    out.push_str("- Fix the gates, then re-run: the audit is the proof.\n");
    out
}
