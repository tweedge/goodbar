//! goodbar - audit a repository's quality gates.
//!
//! Static by default: it reads configuration and files, executes nothing, and
//! never modifies the repository it audits.

mod actions;
mod baseline;
mod checks;
mod clock;
mod controls;
mod detect;
mod grade;
mod http;
mod model;
mod online;
mod registry;
mod report;
mod templates;
mod text;

use model::{Checked, Context, Grade};
use serde_json::Value;
use std::fs;
use std::io::Write;
use std::path::Path;

const USAGE: &str = "\
goodbar - static audit of a repository's quality gates

USAGE:
    goodbar <command> [path] [options]

COMMANDS:
    audit [path]     Audit a repository and print the report (default path: .)
    verify [path]    Compare a fresh audit with the committed goodbar.audit.json
    controls         List every control with its tier and rationale
    tools            List the tools an agent can wire in
    gaps             List capabilities no tool provides yet
    template [name]  Print a shipped template (see --list)
    update [path]    Rewrite action pins to the latest releases (online by default)

AUDIT OPTIONS:
    --online                 Read the GitHub API even when the origin is not GitHub
    --offline                Never use the network
    --baseline <file>        Use this baseline file instead of goodbar.toml
    --json                   Print JSON instead of Markdown
    --write                  Write the audit to goodbar.audit.json
    --out <file>             Write the report to a file as well as stdout
    --fail-under <A-F>       Exit 1 when the grade is below this letter
    --github-output <file>   Append grade=, at_bar= and report= to a GitHub Actions output file

VERIFY OPTIONS:
    --online, --offline, --baseline <file>

LIST OPTIONS:
    --json, --language <lang>

TEMPLATE OPTIONS:
    --list, --out <file>
    --online                 Resolve action pins to the latest releases
    --offline                Use the versions embedded in this binary

UPDATE OPTIONS:
    --online, --offline, --json
    --out <file>             Write the rewritten files to a directory instead of in place

EXIT CODES:
    0 success, 1 gate not met (grade below --fail-under, or audit drift), 2 usage error";

const VALUED_FLAGS: &[&str] = &[
    "--baseline",
    "--out",
    "--fail-under",
    "--github-output",
    "--language",
];

struct Cli {
    positional: Vec<String>,
    flags: Vec<(String, Option<String>)>,
}

impl Cli {
    fn parse(args: &[String], allowed: &[&str]) -> Result<Self, String> {
        let mut positional = Vec::new();
        let mut flags = Vec::new();
        let mut iter = args.iter();
        while let Some(arg) = iter.next() {
            if !arg.starts_with("--") {
                positional.push(arg.clone());
                continue;
            }
            let (name, inline) = match arg.split_once('=') {
                Some((name, value)) => (name.to_string(), Some(value.to_string())),
                None => (arg.clone(), None),
            };
            if !allowed.contains(&name.as_str()) {
                return Err(format!("unknown option: {name}"));
            }
            let value = match (VALUED_FLAGS.contains(&name.as_str()), inline) {
                (_, Some(value)) => Some(value),
                (true, None) => Some(
                    iter.next()
                        .cloned()
                        .ok_or_else(|| format!("{name} needs a value"))?,
                ),
                (false, None) => None,
            };
            flags.push((name, value));
        }
        Ok(Cli { positional, flags })
    }

    fn has(&self, name: &str) -> bool {
        self.flags.iter().any(|(n, _)| n == name)
    }

    fn value(&self, name: &str) -> Option<&str> {
        self.flags
            .iter()
            .find(|(n, _)| n == name)
            .and_then(|(_, v)| v.as_deref())
    }
}

fn main() {
    // The args rule warns against trusting args[0] for a security decision;
    // goodbar never reads it.
    // nosemgrep: rust.lang.security.args.args
    std::process::exit(run(std::env::args().skip(1).collect()));
}

fn run(args: Vec<String>) -> i32 {
    let Some(command) = args.first() else {
        eprintln!("{USAGE}");
        return 2;
    };
    match command.as_str() {
        "-h" | "--help" | "help" => {
            println!("{USAGE}");
            0
        }
        "-V" | "--version" => {
            println!("goodbar {}", env!("CARGO_PKG_VERSION"));
            0
        }
        "audit" => audit(&args[1..]),
        "verify" => verify(&args[1..]),
        "controls" => list_controls(&args[1..]),
        "tools" => list_tools(&args[1..], false),
        "gaps" => list_tools(&args[1..], true),
        "template" => template(&args[1..]),
        "update" => update(&args[1..]),
        other => {
            eprintln!("unknown command: {other}\n\n{USAGE}");
            2
        }
    }
}

fn usage_error(message: &str) -> i32 {
    eprintln!("{message}\n\n{USAGE}");
    2
}

/// When to read the GitHub API: by default, when the origin is GitHub.
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Auto,
    Online,
    Offline,
}

fn mode(cli: &Cli) -> Result<Mode, String> {
    match (cli.has("--online"), cli.has("--offline")) {
        (true, true) => Err("--online and --offline cannot be combined".to_string()),
        (true, false) => Ok(Mode::Online),
        (false, true) => Ok(Mode::Offline),
        (false, false) => Ok(Mode::Auto),
    }
}

/// Build the context and run every control.
fn analyse(root: &Path, baseline: Option<&str>, mode: Mode) -> (Context, Vec<Checked>, Grade) {
    let mut ctx = detect::build_context(root);
    ctx.baseline = grade::load_baseline(&ctx.root, baseline);
    let github = ctx
        .remote
        .as_deref()
        .is_some_and(|remote| detect::owner_repo(remote).is_some());
    if mode == Mode::Online || (mode == Mode::Auto && github) {
        ctx.online = online::collect(&ctx, mode == Mode::Online);
    }
    let checked = grade::run_checks(&ctx);
    let grade = grade::grade(&checked);
    (ctx, checked, grade)
}

fn at_least(letter: &str, threshold: &str) -> bool {
    let rank = |l: &str| "FDCBA".find(l).map_or(0, |i| i + 1);
    rank(letter) >= rank(threshold)
}

fn audit(args: &[String]) -> i32 {
    let allowed = [
        "--online",
        "--offline",
        "--baseline",
        "--json",
        "--write",
        "--out",
        "--fail-under",
        "--github-output",
    ];
    let (mode, cli) = match Cli::parse(args, &allowed).and_then(|cli| Ok((mode(&cli)?, cli))) {
        Ok(parsed) => parsed,
        Err(message) => return usage_error(&message),
    };
    let root = Path::new(cli.positional.first().map_or(".", String::as_str));
    if !root.is_dir() {
        return usage_error(&format!("not a directory: {}", root.display()));
    }

    let (ctx, checked, grade) = analyse(root, cli.value("--baseline"), mode);
    let json = report::audit_json(&ctx, &checked, &grade, &clock::now_iso());
    let text = if cli.has("--json") {
        format!("{}\n", json)
    } else {
        report::render_markdown(&ctx, &checked, &grade)
    };
    print!("{text}");

    if let Some(out) = cli.value("--out") {
        if let Err(error) = fs::write(out, &text) {
            eprintln!("could not write {out}: {error}");
            return 2;
        }
    }
    if cli.has("--write") {
        let path = ctx.root.join(grade::AUDIT_FILE);
        if let Err(error) = fs::write(&path, format!("{json:#}\n")) {
            eprintln!("could not write {}: {error}", grade::AUDIT_FILE);
            return 2;
        }
    }
    if let Some(path) = cli.value("--github-output") {
        let report_path = cli.value("--out").unwrap_or("-");
        let lines = format!(
            "grade={}\nat_bar={}\nreport={report_path}\n",
            grade.letter, grade.at_bar
        );
        if let Err(error) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .and_then(|mut f| f.write_all(lines.as_bytes()))
        {
            eprintln!("could not write {path}: {error}");
            return 2;
        }
    }
    if let Some(threshold) = cli.value("--fail-under") {
        if !at_least(grade.letter, threshold) {
            return 1;
        }
    }
    0
}

fn committed_status(audit: &Value, control_id: &str) -> Option<String> {
    audit
        .get("controls")?
        .as_array()?
        .iter()
        .find(|c| c.get("id").and_then(Value::as_str) == Some(control_id))?
        .get("status")?
        .as_str()
        .map(str::to_string)
}

/// How a control's fresh status compares with the committed one. A control
/// that can no longer be read is unverified, not a regression.
fn drift(old: Option<&str>, new: &str) -> Option<&'static str> {
    match (old, new) {
        (Some(old), _) if old == new => None,
        (_, "unknown") => Some("unverified"),
        (Some(old), "fail") if old != "fail" => Some("regressed"),
        (Some("fail"), "pass") => Some("improved"),
        (Some(_), _) => Some("changed"),
        (None, _) => Some("new"),
    }
}

fn verify(args: &[String]) -> i32 {
    let (mode, cli) = match Cli::parse(args, &["--online", "--offline", "--baseline"])
        .and_then(|cli| Ok((mode(&cli)?, cli)))
    {
        Ok(parsed) => parsed,
        Err(message) => return usage_error(&message),
    };
    let root = Path::new(cli.positional.first().map_or(".", String::as_str));
    if !root.is_dir() {
        return usage_error(&format!("not a directory: {}", root.display()));
    }

    let (ctx, checked, grade) = analyse(root, cli.value("--baseline"), mode);
    let Some(audit_file) = grade::find_audit(&ctx.root) else {
        println!("No committed audit at goodbar.audit.json; run `goodbar audit . --write`.");
        return 1;
    };
    let Some(committed) = text::read_text(&ctx.root.join(&audit_file)) else {
        println!("No committed audit at {audit_file}; run `goodbar audit . --write`.");
        return 1;
    };
    let Ok(committed) = serde_json::from_str::<Value>(&committed) else {
        println!("{audit_file} is not valid JSON; run `goodbar audit . --write`.");
        return 1;
    };

    let mut regressed = Vec::new();
    let mut improved = Vec::new();
    let mut unverified = Vec::new();
    let mut changed = Vec::new();
    let mut added = Vec::new();
    for (_, result, _) in &checked {
        let old = committed_status(&committed, result.control_id);
        match drift(old.as_deref(), result.status) {
            Some("regressed") => regressed.push(result.control_id),
            Some("improved") => improved.push(result.control_id),
            Some("unverified") => unverified.push(result.control_id),
            Some("changed") => changed.push(result.control_id),
            Some(_) => added.push(result.control_id),
            None => {}
        }
    }

    println!("# goodbar verify: {}\n", ctx.name);
    println!(
        "Committed grade: {}",
        committed
            .get("grade")
            .and_then(|g| g.get("letter"))
            .and_then(Value::as_str)
            .unwrap_or("?")
    );
    println!("Current grade:   {}\n", grade.letter);
    for (label, ids) in [
        ("Regressed", &regressed),
        ("Improved", &improved),
        (
            "Unverified now (could not be read or evaluated)",
            &unverified,
        ),
        ("Changed", &changed),
        ("New since the committed audit", &added),
    ] {
        if !ids.is_empty() {
            println!("{label}: {}", ids.join(", "));
        }
    }
    if regressed.is_empty() {
        println!("\nNo regressions against the committed audit.");
        0
    } else {
        println!("\nGates regressed. Run `goodbar audit .` for details.");
        1
    }
}

fn list_controls(args: &[String]) -> i32 {
    let cli = match Cli::parse(args, &["--json"]) {
        Ok(cli) => cli,
        Err(message) => return usage_error(&message),
    };
    if cli.has("--json") {
        let docs: Vec<Value> = controls::CONTROLS.iter().map(report::control_doc).collect();
        println!("{}", serde_json::json!({ "controls": docs }));
        return 0;
    }
    for control in controls::CONTROLS {
        println!("{:26} {:12} {}", control.id, control.tier, control.title);
    }
    0
}

fn list_tools(args: &[String], gaps_only: bool) -> i32 {
    let cli = match Cli::parse(args, &["--json", "--language"]) {
        Ok(cli) => cli,
        Err(message) => return usage_error(&message),
    };
    let language = cli.value("--language");
    let tools: Vec<&registry::Tool> = if gaps_only {
        registry::TOOLS
            .iter()
            .filter(|t| {
                t.gap
                    && language
                        .is_none_or(|l| t.languages.contains(&"*") || t.languages.contains(&l))
            })
            .collect()
    } else {
        registry::tools_for_language(language)
    };

    if cli.has("--json") {
        let docs: Vec<Value> = tools.iter().map(|t| report::tool_doc(t)).collect();
        println!("{}", serde_json::json!({ "tools": docs }));
        return 0;
    }
    for tool in tools {
        println!(
            "{} - {} [{}; {}]",
            tool.id,
            tool.title,
            tool.kind,
            tool.languages.join(", ")
        );
        println!("  what:    {}", tool.what);
        println!("  why:     {}", tool.why);
        println!("  install: {}    invoke: {}", tool.install, tool.invoke);
        if let Some(note) = tool.gap_note {
            println!("  gap:     {note}");
        }
    }
    0
}

fn refresh_template(content: &str, online: bool) -> String {
    if online {
        let mut cache = std::collections::BTreeMap::new();
        let base = online::api_base();
        let token = online::token();
        actions::rewrite_text(
            content,
            actions::online_lookup(&base, token.as_deref(), &mut cache),
        )
        .0
    } else {
        let packaged = actions::packaged_versions();
        actions::rewrite_text(content, |repo, comment| {
            actions::packaged_lookup(&packaged, repo, comment)
        })
        .0
    }
}

fn template(args: &[String]) -> i32 {
    let cli = match Cli::parse(args, &["--list", "--out", "--online", "--offline"]) {
        Ok(cli) => cli,
        Err(message) => return usage_error(&message),
    };
    if cli.has("--online") && cli.has("--offline") {
        return usage_error("--online and --offline cannot be combined");
    }
    // Latest releases are preferred by default; --offline uses the versions
    // embedded in this binary.
    let online_only = !cli.has("--offline");
    if cli.has("--list") || cli.positional.is_empty() {
        if cli.positional.is_empty() && !cli.has("--list") {
            return usage_error("template name required (try --list)");
        }
        for (name, _) in templates::TEMPLATES {
            println!("{name}");
        }
        return 0;
    }
    let name = &cli.positional[0];
    let Some(content) = templates::find(name) else {
        let ambiguous = templates::TEMPLATES
            .iter()
            .filter(|(n, _)| n.ends_with(name.as_str()))
            .count()
            > 1;
        if ambiguous {
            eprintln!("ambiguous template name: {name} (try --list)");
        } else {
            eprintln!("unknown template: {name} (try --list)");
        }
        return 2;
    };
    let content = refresh_template(content, online_only).into_bytes();
    match cli.value("--out") {
        Some(out) => match fs::write(out, &content) {
            Ok(()) => {
                println!("wrote {out}");
                0
            }
            Err(error) => usage_error(&format!("could not write {out}: {error}")),
        },
        None => {
            print!("{}", String::from_utf8_lossy(&content));
            0
        }
    }
}

fn update(args: &[String]) -> i32 {
    let (mode, cli) = match Cli::parse(args, &["--online", "--offline", "--json", "--out"])
        .and_then(|cli| Ok((mode(&cli)?, cli)))
    {
        Ok(parsed) => parsed,
        Err(message) => return usage_error(&message),
    };
    let root = Path::new(cli.positional.first().map_or(".", String::as_str));
    if !root.is_dir() {
        return usage_error(&format!("not a directory: {}", root.display()));
    }
    let workflows_dir = root.join(".github/workflows");
    let mut files = Vec::new();
    if let Ok(entries) = fs::read_dir(&workflows_dir) {
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if kind.is_file()
                && !kind.is_symlink()
                && (name.ends_with(".yml") || name.ends_with(".yaml"))
            {
                files.push(path);
            }
        }
    }
    files.sort();
    let online = mode != Mode::Offline;
    let mut cache = std::collections::BTreeMap::new();
    let base = online::api_base();
    let token = online::token();
    let packaged = actions::packaged_versions();
    let mut changed_files = Vec::new();
    let mut all_changes = Vec::new();
    let mut unresolved: Vec<String> = Vec::new();
    for path in &files {
        let Some(text) = text::read_text(path) else {
            continue;
        };
        let (rewritten, changes) = if online {
            let mut lookup = actions::online_lookup(&base, token.as_deref(), &mut cache);
            actions::rewrite_text(&text, |repo, comment| {
                let resolved = lookup(repo, comment);
                if resolved.is_none() {
                    unresolved.push(match comment {
                        Some(comment) => format!("{repo}#{comment}"),
                        None => repo.to_string(),
                    });
                }
                resolved
            })
        } else {
            actions::rewrite_text(&text, |repo, comment| {
                let resolved = actions::packaged_lookup(&packaged, repo, comment);
                if resolved.is_none() {
                    unresolved.push(match comment {
                        Some(comment) => format!("{repo}#{comment}"),
                        None => repo.to_string(),
                    });
                }
                resolved
            })
        };
        if changes.is_empty() {
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .map_or_else(|_| path.display().to_string(), |p| p.display().to_string());
        if let Some(out) = cli.value("--out") {
            let destination = Path::new(out).join(&rel);
            if let Some(parent) = destination.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Err(error) = fs::write(&destination, &rewritten) {
                eprintln!("could not write {}: {error}", destination.display());
                return 2;
            }
        } else if let Err(error) = fs::write(path, &rewritten) {
            eprintln!("could not write {rel}: {error}");
            return 2;
        }
        let entries: Vec<Value> = changes
            .iter()
            .map(|change| {
                serde_json::json!({
                    "file": rel,
                    "from": change.from,
                    "to": change.to,
                    "version": change.version,
                })
            })
            .collect();
        all_changes.extend(entries);
        changed_files.push(rel);
    }
    unresolved.sort();
    unresolved.dedup();
    if cli.has("--json") {
        println!(
            "{}",
            serde_json::json!({
                "changed": changed_files,
                "updates": all_changes,
                "unresolved": unresolved,
            })
        );
    } else if !unresolved.is_empty() && changed_files.is_empty() {
        eprintln!(
            "Could not resolve {} action pin(s): {}",
            unresolved.len(),
            unresolved.join(", ")
        );
        return 1;
    } else if changed_files.is_empty() {
        println!("Every action pin is already current.");
    } else {
        for change in &all_changes {
            println!(
                "{}: {} -> {} (# {})",
                change["file"].as_str().unwrap_or(""),
                change["from"].as_str().unwrap_or(""),
                change["to"].as_str().unwrap_or(""),
                change["version"].as_str().unwrap_or("")
            );
        }
    }
    if !unresolved.is_empty() {
        eprintln!(
            "Could not resolve {} action pin(s): {}",
            unresolved.len(),
            unresolved.join(", ")
        );
        return 1;
    }
    0
}

#[cfg(test)]
mod tests {
    use super::drift;

    #[test]
    fn drift_classifies_a_fresh_status_against_the_committed_one() {
        assert_eq!(drift(Some("pass"), "pass"), None);
        assert_eq!(drift(Some("pass"), "fail"), Some("regressed"));
        assert_eq!(drift(Some("unknown"), "fail"), Some("regressed"));
        assert_eq!(drift(Some("na"), "fail"), Some("regressed"));
        assert_eq!(drift(Some("fail"), "pass"), Some("improved"));
        assert_eq!(drift(Some("pass"), "unknown"), Some("unverified"));
        assert_eq!(drift(Some("fail"), "unknown"), Some("unverified"));
        assert_eq!(drift(Some("pass"), "na"), Some("changed"));
        assert_eq!(drift(None, "pass"), Some("new"));
    }
}
