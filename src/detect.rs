//! Static detection: file index, languages, CI platforms, and a line-level
//! read of every workflow file.

use crate::model::{Context, Perms, Workflow};
use crate::text::read_text;
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::Command;

const SKIP_DIRS: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    "node_modules",
    "target",
    "vendor",
    "dist",
    "build",
    "out",
    ".venv",
    "venv",
    "env",
    "__pycache__",
    ".tox",
    ".nox",
    ".mypy_cache",
    ".pytest_cache",
    ".ruff_cache",
    "coverage",
    ".next",
    ".nuxt",
    ".turbo",
    ".cache",
    "site-packages",
    ".terraform",
    ".gradle",
    "Pods",
    "bower_components",
];

const MAX_INDEXED_FILES: usize = 20_000;
const MIN_FILES_FOR_LANGUAGE: usize = 5;

pub const LANG_SUFFIXES: &[(&str, &[&str])] = &[
    ("python", &[".py"]),
    ("rust", &[".rs"]),
    ("typescript", &[".ts", ".tsx", ".mts", ".cts"]),
    ("javascript", &[".js", ".jsx", ".mjs", ".cjs"]),
    ("shell", &[".sh", ".bash", ".zsh", ".ksh"]),
];

const LANG_MANIFESTS: &[(&str, &[&str])] = &[
    (
        "python",
        &[
            "pyproject.toml",
            "setup.py",
            "setup.cfg",
            "requirements.txt",
            "Pipfile",
        ],
    ),
    ("rust", &["Cargo.toml"]),
    ("typescript", &["tsconfig.json"]),
    ("javascript", &["package.json"]),
];

const LOCKFILES: &[(&str, &str)] = &[
    ("uv.lock", "uv"),
    ("poetry.lock", "poetry"),
    ("pdm.lock", "pdm"),
    ("Pipfile.lock", "pipenv"),
    ("requirements.txt", "pip"),
    ("Cargo.lock", "cargo"),
    ("package-lock.json", "npm"),
    ("pnpm-lock.yaml", "pnpm"),
    ("yarn.lock", "yarn"),
    ("bun.lockb", "bun"),
    ("bun.lock", "bun"),
];

pub fn suffixes(language: &str) -> &'static [&'static str] {
    LANG_SUFFIXES
        .iter()
        .find(|(l, _)| *l == language)
        .map_or(&[], |(_, s)| s)
}

pub fn basename(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Relative POSIX paths of the files in `root`, noise directories excluded.
fn index_files(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() {
                continue;
            }
            let path = entry.path();
            if kind.is_dir() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if !SKIP_DIRS.contains(&name.as_str()) {
                    stack.push(path);
                }
            } else if kind.is_file() && out.len() < MAX_INDEXED_FILES {
                if let Ok(rel) = path.strip_prefix(root) {
                    out.push(rel.to_string_lossy().replace('\\', "/"));
                }
            }
        }
    }
    out.sort();
    out
}

fn is_shell_shebang(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("#!") else {
        return false;
    };
    let mut rest = rest.trim_start();
    if let Some(after) = rest.strip_prefix("/usr/bin/env") {
        rest = after.trim_start();
    }
    for prefix in ["/bin/", "/usr/bin/"] {
        if let Some(after) = rest.strip_prefix(prefix) {
            rest = after;
            break;
        }
    }
    ["sh", "bash", "zsh", "ksh", "dash"].iter().any(|shell| {
        rest.strip_prefix(shell).is_some_and(|tail| {
            tail.chars()
                .next()
                .map_or(true, |c| !crate::text::is_word(c))
        })
    })
}

/// Extension-less files (and shell scripts) whose first line is a shell shebang.
pub fn shebang_scripts(root: &Path, files: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for rel in files.iter().take(400) {
        let name = basename(rel);
        if name.contains('.')
            && !(rel.ends_with(".sh") || rel.ends_with(".bash") || rel.ends_with(".zsh"))
        {
            continue;
        }
        if rel.starts_with(".github/") || rel.starts_with("research/") || rel.starts_with("docs/") {
            continue;
        }
        let Some(text) = read_text(&root.join(rel)) else {
            continue;
        };
        let first = text.lines().next().unwrap_or("").trim();
        if is_shell_shebang(first) {
            out.push(rel.clone());
        }
    }
    out
}

/// (primary languages, incidental languages), in a fixed order.
fn detect_languages(root: &Path, files: &[String]) -> (Vec<String>, Vec<String>) {
    let basenames: BTreeSet<&str> = files.iter().map(|f| basename(f)).collect();
    let mut primary = Vec::new();
    let mut incidental = Vec::new();
    for (language, suffix) in LANG_SUFFIXES {
        let mut sources = files
            .iter()
            .filter(|f| suffix.iter().any(|s| f.ends_with(s)))
            .count();
        if *language == "shell" {
            sources += shebang_scripts(root, files).len();
        }
        if sources == 0 {
            continue;
        }
        let manifest = LANG_MANIFESTS
            .iter()
            .find(|(l, _)| *l == *language)
            .is_some_and(|(_, names)| names.iter().any(|m| basenames.contains(m)));
        if manifest || sources >= MIN_FILES_FOR_LANGUAGE {
            primary.push(language.to_string());
        } else {
            incidental.push(language.to_string());
        }
    }
    (primary, incidental)
}

fn detect_ci(files: &[String]) -> Vec<String> {
    let mut platforms = Vec::new();
    let workflows = files
        .iter()
        .any(|f| f.starts_with(".github/workflows/") && f.ends_with(".yml"));
    let workflows_yaml = files
        .iter()
        .any(|f| f.starts_with(".github/workflows/") && f.ends_with(".yaml"));
    if workflows || workflows_yaml {
        platforms.push("github-actions".to_string());
    }
    if files
        .iter()
        .any(|f| f == ".gitlab-ci.yml" || f == ".gitlab-ci.yaml")
    {
        platforms.push("gitlab-ci".to_string());
    }
    platforms
}

fn detect_package_managers(files: &[String]) -> Vec<String> {
    let basenames: BTreeSet<&str> = files.iter().map(|f| basename(f)).collect();
    let found: BTreeSet<&str> = LOCKFILES
        .iter()
        .filter(|(lock, _)| basenames.contains(lock))
        .map(|(_, mgr)| *mgr)
        .collect();
    found.into_iter().map(str::to_string).collect()
}

fn git(root: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

/// `owner/repo` from a GitHub remote URL, if it is one.
pub fn owner_repo(remote: &str) -> Option<String> {
    let tail = &remote[remote.find("github.com")? + "github.com".len()..];
    let tail = tail.strip_prefix(':').or_else(|| tail.strip_prefix('/'))?;
    let mut parts = tail.split('/');
    let owner = parts.next().filter(|p| !p.is_empty())?;
    let repo = parts.next()?.trim_end_matches(".git");
    Some(format!("{owner}/{repo}"))
}

struct Line<'a> {
    indent: usize,
    text: &'a str,
}

fn lines(raw: &str) -> Vec<Line<'_>> {
    raw.lines()
        .map(|l| Line {
            indent: l.len() - l.trim_start_matches(' ').len(),
            text: l.trim(),
        })
        .filter(|l| !l.text.is_empty() && !l.text.starts_with('#'))
        .collect()
}

/// `key: value` (or `key:`), with quotes removed from the key.
fn split_key(text: &str) -> Option<(&str, &str)> {
    let idx = text.find(':')?;
    let key = text[..idx].trim().trim_matches('"').trim_matches('\'');
    if key.is_empty() || key.contains(' ') {
        return None;
    }
    Some((key, text[idx + 1..].trim()))
}

fn unquote(text: &str) -> &str {
    text.trim().trim_matches('"').trim_matches('\'')
}

fn parse_triggers(inline: &str) -> Vec<String> {
    let s = inline.trim();
    if s.is_empty() {
        return Vec::new();
    }
    if let Some(inner) = s.strip_prefix('[').and_then(|x| x.strip_suffix(']')) {
        return inner
            .split(',')
            .map(|t| unquote(t).to_string())
            .filter(|t| !t.is_empty())
            .collect();
    }
    vec![unquote(s).to_string()]
}

fn parse_trigger_item(text: &str) -> Option<String> {
    let name = unquote(text.trim_start_matches("- ").trim_end_matches(':'));
    if name.is_empty() || name.contains(' ') {
        None
    } else {
        Some(name.to_string())
    }
}

fn parse_perms(inline: &str) -> Perms {
    let s = inline.trim();
    if s == "write-all" {
        return Perms {
            write_all: true,
            scopes: Vec::new(),
        };
    }
    let mut perms = Perms::default();
    if let Some(inner) = s.strip_prefix('{').and_then(|x| x.strip_suffix('}')) {
        for part in inner.split(',') {
            if let Some((scope, value)) = part.split_once(':') {
                perms
                    .scopes
                    .push((unquote(scope).to_string(), unquote(value).to_string()));
            }
        }
    }
    perms
}

#[derive(PartialEq)]
enum Section {
    On,
    TopPerms,
    Jobs,
    Other,
}

fn scan_github(path: &str, raw: &str) -> Workflow {
    let lines = lines(raw);
    let mut triggers: Vec<String> = Vec::new();
    let mut top: Option<Perms> = None;
    let mut job_writes: Vec<(String, String)> = Vec::new();
    let mut concurrency = false;
    let mut section = Section::Other;
    let mut job = String::new();
    let mut job_indent: Option<usize> = None;
    let mut i = 0;

    while i < lines.len() {
        let Line { indent, text } = lines[i];
        if indent == 0 {
            let (key, inline) = split_key(text).unwrap_or((text.trim_end_matches(':'), ""));
            section = match key {
                "on" => {
                    triggers.extend(parse_triggers(inline));
                    Section::On
                }
                "permissions" => {
                    top = Some(parse_perms(inline));
                    Section::TopPerms
                }
                "concurrency" => {
                    concurrency = true;
                    Section::Other
                }
                "jobs" => Section::Jobs,
                _ => Section::Other,
            };
            i += 1;
            continue;
        }

        match section {
            Section::On => triggers.extend(parse_trigger_item(text)),
            Section::TopPerms => {
                if let (Some(perms), Some((scope, value))) = (top.as_mut(), split_key(text)) {
                    perms.scopes.push((scope.to_string(), value.to_string()));
                }
            }
            Section::Jobs => {
                let job_level = *job_indent.get_or_insert(indent);
                if indent == job_level && text.ends_with(':') {
                    job = text.trim_end_matches(':').to_string();
                } else if split_key(text).map(|(k, _)| k) == Some("permissions") {
                    let inline = split_key(text).map_or("", |(_, v)| v);
                    let mut perms = parse_perms(inline);
                    let mut j = i + 1;
                    while j < lines.len() && lines[j].indent > indent {
                        if let Some((scope, value)) = split_key(lines[j].text) {
                            perms.scopes.push((scope.to_string(), value.to_string()));
                        }
                        j += 1;
                    }
                    job_writes.extend(perms.writes().into_iter().map(|scope| (job.clone(), scope)));
                    i = j;
                    continue;
                }
            }
            Section::Other => {}
        }
        i += 1;
    }

    let on_pull_request = triggers.iter().any(|t| {
        matches!(
            t.as_str(),
            "pull_request" | "merge_request" | "merge_requests"
        )
    });
    let pull_request_target = triggers.iter().any(|t| t == "pull_request_target");

    Workflow {
        path: path.to_string(),
        platform: "github-actions",
        raw: raw.to_string(),
        on_pull_request,
        pull_request_target,
        top_permissions: top,
        job_writes,
        concurrency,
    }
}

fn scan_gitlab(path: &str, raw: &str) -> Workflow {
    Workflow {
        path: path.to_string(),
        platform: "gitlab-ci",
        raw: raw.to_string(),
        on_pull_request: raw.contains("merge_request"),
        pull_request_target: false,
        top_permissions: None,
        job_writes: Vec::new(),
        concurrency: false,
    }
}

fn load_workflows(root: &Path, files: &[String]) -> Vec<Workflow> {
    let mut out = Vec::new();
    for rel in files {
        let is_gha = rel.starts_with(".github/workflows/")
            && (rel.ends_with(".yml") || rel.ends_with(".yaml"));
        let is_gitlab = rel == ".gitlab-ci.yml" || rel == ".gitlab-ci.yaml";
        if !is_gha && !is_gitlab {
            continue;
        }
        let Some(raw) = read_text(&root.join(rel)) else {
            continue;
        };
        out.push(if is_gha {
            scan_github(rel, &raw)
        } else {
            scan_gitlab(rel, &raw)
        });
    }
    out
}

pub fn build_context(root: &Path) -> Context {
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let files = index_files(&root);
    let (languages, incidental) = detect_languages(&root, &files);
    let default_branch = git(
        &root,
        &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
    )
    .map_or_else(
        || "main".to_string(),
        |refname| {
            refname
                .split_once('/')
                .map_or(refname.clone(), |(_, b)| b.to_string())
        },
    );
    let remote = git(&root, &["remote", "get-url", "origin"]);
    let name = root.file_name().map_or_else(
        || root.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );

    let workflows = load_workflows(&root, &files);
    Context {
        root,
        name,
        ci: detect_ci(&files),
        workflows,
        package_managers: detect_package_managers(&files),
        default_branch,
        remote,
        files,
        languages,
        incidental,
        online: Value::Object(serde_json::Map::new()),
        baseline: Value::Object(serde_json::Map::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORKFLOW: &str = r#"
name: ci
on:
  pull_request:
  push:
    branches: [main]
permissions:
  contents: read
concurrency:
  group: g
jobs:
  build:
    runs-on: ubuntu-latest
    permissions:
      contents: write
    steps:
      - uses: actions/checkout@abc
      - run: cargo test
"#;

    #[test]
    fn github_workflow_is_read_line_by_line() {
        let wf = scan_github(".github/workflows/ci.yml", WORKFLOW);
        assert!(wf.on_pull_request);
        assert!(!wf.pull_request_target);
        assert!(wf.concurrency);
        let top = wf.top_permissions.expect("top-level permissions");
        assert!(!top.write_all);
        assert_eq!(
            top.scopes,
            vec![("contents".to_string(), "read".to_string())]
        );
        assert_eq!(
            wf.job_writes,
            vec![("build".to_string(), "contents".to_string())]
        );
    }

    #[test]
    fn inline_forms_are_read_too() {
        let wf = scan_github(
            "w.yml",
            "on: [push, pull_request]\npermissions: write-all\njobs:\n  a:\n    steps: []\n",
        );
        assert!(wf.on_pull_request);
        assert!(wf.top_permissions.expect("permissions").write_all);

        let flow = scan_github(
            "w.yml",
            "on: push\npermissions: {contents: read, id-token: write}\n",
        );
        assert!(!flow.on_pull_request);
        assert_eq!(
            flow.top_permissions.expect("permissions").writes(),
            vec!["id-token".to_string()]
        );
    }

    #[test]
    fn gitlab_merge_requests_count_as_pull_requests() {
        let wf = scan_gitlab(
            ".gitlab-ci.yml",
            "test:\n  rules:\n    - if: $CI_PIPELINE_SOURCE == \"merge_request_event\"\n",
        );
        assert!(wf.on_pull_request);
    }

    #[test]
    fn remotes() {
        assert_eq!(
            owner_repo("git@github.com:tweedge/goodbar.git").as_deref(),
            Some("tweedge/goodbar")
        );
        assert_eq!(
            owner_repo("https://github.com/tweedge/goodbar").as_deref(),
            Some("tweedge/goodbar")
        );
        assert_eq!(owner_repo("https://gitlab.com/a/b"), None);
    }

    #[test]
    fn shebangs() {
        assert!(is_shell_shebang("#!/usr/bin/env bash"));
        assert!(is_shell_shebang("#!/bin/sh -e"));
        assert!(!is_shell_shebang("#!/usr/bin/env python3"));
        assert!(!is_shell_shebang("echo hi"));
    }
}
