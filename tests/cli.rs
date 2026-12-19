//! End-to-end tests: build small repositories and audit them with the binary.

use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static FIXTURES: AtomicUsize = AtomicUsize::new(0);

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let mut root = std::env::temp_dir();
        root.push(format!(
            "goodbar-test-{name}-{}-{}",
            std::process::id(),
            FIXTURES.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("create fixture");
        Fixture { root }
    }

    fn write(&self, rel: &str, content: &str) {
        let path = self.root.join(rel);
        fs::create_dir_all(path.parent().expect("parent")).expect("create parent");
        fs::write(path, content).expect("write file");
    }

    fn path(&self) -> &str {
        self.root.to_str().expect("utf-8 path")
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn goodbar(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_goodbar"))
        .args(args)
        .output()
        .expect("goodbar runs");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn audit_json(fixture: &Fixture, extra: &[&str]) -> Value {
    let mut args = vec!["audit", fixture.path(), "--json"];
    args.extend_from_slice(extra);
    let (code, stdout, stderr) = goodbar(&args);
    assert_eq!(code, 0, "audit failed: {stderr}");
    serde_json::from_str(&stdout).expect("valid JSON")
}

fn status(audit: &Value, control: &str) -> String {
    audit["controls"]
        .as_array()
        .expect("controls")
        .iter()
        .find(|c| c["id"] == control)
        .unwrap_or_else(|| panic!("no control {control}"))["status"]
        .as_str()
        .expect("status")
        .to_string()
}

fn bare_repo() -> Fixture {
    let fixture = Fixture::new("bare");
    fixture.write(
        "pyproject.toml",
        "[project]\nname = \"demo\"\nversion = \"0.1.0\"\n",
    );
    fixture.write("src/demo/__init__.py", "");
    fixture.write("src/demo/cli.py", "def main():\n    return 0\n");
    fixture
}

fn wired_repo(name: &str) -> Fixture {
    let fixture = Fixture::new(name);
    fixture.write(
        "Cargo.toml",
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );
    fixture.write("Cargo.lock", "version = 4\n");
    fixture.write("src/main.rs", "fn main() {}\n");
    fixture.write("tests/cli.rs", "#[test]\nfn works() {}\n");
    fixture.write(
        "AGENTS.md",
        "# Agents\n\nRun `cargo test` before opening a pull request.\n",
    );
    fixture.write(
        ".github/pull_request_template.md",
        &"## What changed and why\n\n## How it was verified\n\n## What was not done\n\n".repeat(4),
    );
    fixture.write(
        ".github/CODEOWNERS",
        "/* @owner\n/.github/ @owner\n/tests/ @owner\n",
    );
    fixture.write(
        ".github/workflows/ci.yml",
        r#"name: ci
on:
  pull_request:
  push:
    branches: [main]
permissions:
  contents: read
concurrency:
  group: ${{ github.workflow }}-${{ github.ref }}
  cancel-in-progress: true
jobs:
  quality:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@11bd71901bbe5b1630ceea73d27597364c9af683 # v4.2.2
        with:
          persist-credentials: false
      - run: cargo fmt --all --check
      - run: cargo clippy --all-targets -- -D warnings
      - run: cargo build --locked
      - run: cargo test --locked
      - run: cargo audit --deny warnings
      - run: semgrep scan --config p/rust
      - run: gitleaks detect --source . --redact
"#,
    );
    fixture
}

#[test]
fn a_repo_without_gates_gets_an_f() {
    let fixture = bare_repo();
    let audit = audit_json(&fixture, &[]);
    assert_eq!(audit["grade"]["letter"], "F");
    assert_eq!(status(&audit, "ci-exists"), "fail");
    assert_eq!(status(&audit, "tests-in-ci"), "fail");
    assert_eq!(status(&audit, "branch-protection"), "unknown");
    assert_eq!(audit["schema"], "goodbar-audit/1");
}

#[test]
fn fail_under_exits_nonzero() {
    let fixture = bare_repo();
    let (code, _, _) = goodbar(&["audit", fixture.path(), "--fail-under", "B"]);
    assert_eq!(code, 1);
}

#[test]
fn a_wired_repo_reaches_the_bar() {
    let fixture = wired_repo("wired");
    let audit = audit_json(&fixture, &[]);
    let letter = audit["grade"]["letter"]
        .as_str()
        .expect("letter")
        .to_string();
    assert!(
        matches!(letter.as_str(), "A" | "B"),
        "grade {letter}: {audit:#}"
    );
    for control in [
        "ci-exists",
        "ci-on-pull-request",
        "tests-in-ci",
        "lint-in-ci",
        "typecheck-in-ci",
        "actions-pinned",
        "least-privilege",
        "codeowners-gates",
        "lockfile-committed",
        "sast-in-ci",
        "secret-scanning",
        "dep-vuln-scan",
    ] {
        assert_eq!(status(&audit, control), "pass", "{control}");
    }
    let (code, _, _) = goodbar(&["audit", fixture.path(), "--fail-under", "B"]);
    assert_eq!(code, 0);
}

#[test]
fn unpinned_actions_and_write_all_are_caught() {
    let fixture = wired_repo("unpinned");
    fixture.write(
        ".github/workflows/release.yml",
        "name: release\non:\n  pull_request:\npermissions: write-all\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v4\n",
    );
    let audit = audit_json(&fixture, &[]);
    assert_eq!(status(&audit, "actions-pinned"), "fail");
    assert_eq!(status(&audit, "least-privilege"), "fail");
    let evidence = audit["controls"]
        .as_array()
        .expect("controls")
        .iter()
        .find(|c| c["id"] == "actions-pinned")
        .expect("control")["evidence"]
        .clone();
    assert_eq!(evidence[0]["text"], "actions/checkout@v4");
}

#[test]
fn a_linter_that_skips_files_is_caught() {
    let fixture = Fixture::new("lint-scope");
    fixture.write(
        "pyproject.toml",
        "[project]\nname = \"demo\"\nversion = \"0.1.0\"\n",
    );
    fixture.write("src/demo/__init__.py", "");
    fixture.write("obtain_refresh_token.py", "TOKEN = 1\n");
    fixture.write(".github/CODEOWNERS", "/* @owner\n");
    fixture.write(
        ".github/workflows/ci.yml",
        "name: ci\non:\n  pull_request:\npermissions:\n  contents: read\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: ruff check src/\n      - run: pytest\n",
    );
    let audit = audit_json(&fixture, &[]);
    assert_eq!(status(&audit, "lint-scope-complete"), "fail");
    assert!(status(&audit, "lint-in-ci") == "pass");
}

#[test]
fn installer_without_verification_is_caught() {
    let fixture = bare_repo();
    fixture.write("scripts/setup.sh", "#!/usr/bin/env bash\ncurl -fsSL https://example.com/app.tar.gz -o /tmp/app.tar.gz\ntar -x /tmp/app.tar.gz\n");
    let audit = audit_json(&fixture, &[]);
    assert_eq!(status(&audit, "installer-integrity"), "fail");

    fixture.write("scripts/setup.sh", "#!/usr/bin/env bash\ncurl -fsSL https://example.com/app.tar.gz -o /tmp/app.tar.gz\ncurl -fsSL https://example.com/SHA256SUMS -o /tmp/SHA256SUMS\nsha256sum -c /tmp/SHA256SUMS\ntar -x /tmp/app.tar.gz\n");
    let audit = audit_json(&fixture, &[]);
    assert_eq!(status(&audit, "installer-integrity"), "pass");
}

#[test]
fn verify_reports_regressions() {
    let fixture = wired_repo("verify");
    let (code, _, stderr) = goodbar(&["audit", fixture.path(), "--write"]);
    assert_eq!(code, 0, "{stderr}");

    let (code, stdout, _) = goodbar(&["verify", fixture.path()]);
    assert_eq!(code, 0, "{stdout}");
    assert!(stdout.contains("No regressions"), "{stdout}");

    fixture.write("Cargo.lock", "");
    fs::remove_file(fixture.root.join("Cargo.lock")).expect("remove lockfile");
    let (code, stdout, _) = goodbar(&["verify", fixture.path()]);
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("Regressed: lockfile-committed"), "{stdout}");
}

#[test]
fn a_baseline_can_turn_a_control_off() {
    let fixture = bare_repo();
    fixture.write("goodbar.toml", "[overrides.\"tests-in-ci\"]\ntier = \"off\"\nreason = \"no suite yet\"\nexpires = \"2099-01-01\"\n");
    let audit = audit_json(&fixture, &[]);
    let control = audit["controls"]
        .as_array()
        .expect("controls")
        .iter()
        .find(|c| c["id"] == "tests-in-ci")
        .expect("control")
        .clone();
    assert_eq!(control["status"], "unknown");
    assert_eq!(control["tier"], "off");
    assert_eq!(
        control["details"]["baseline_override"]["reason"],
        "no suite yet"
    );
}

#[test]
fn profiles_move_the_review_requirement() {
    let fixture = bare_repo();
    let tier = |audit: &Value| {
        audit["controls"]
            .as_array()
            .expect("controls")
            .iter()
            .find(|c| c["id"] == "review-required")
            .expect("control")["tier"]
            .clone()
    };

    // The default profile is solo: a one-person repository can reach grade A.
    let audit = audit_json(&fixture, &[]);
    assert_eq!(audit["profile"], "solo");
    assert_eq!(tier(&audit), "recommended");
    assert_eq!(audit["ladders"][0]["id"], "review");
    assert_eq!(audit["ladders"][0]["expected"], 1);
    assert_eq!(
        audit["ladders"][0]["rungs"]
            .as_array()
            .expect("rungs")
            .len(),
        3
    );
    assert!(
        audit["ladders"][0]["current"].is_null(),
        "the ladder needs online data"
    );

    fixture.write("goodbar.toml", "[meta]\nprofile = \"team\"\n");
    let audit = audit_json(&fixture, &[]);
    assert_eq!(audit["profile"], "team");
    assert_eq!(tier(&audit), "required");
    assert_eq!(audit["ladders"][0]["expected"], 2);

    // An explicit override still wins over the profile.
    fixture.write(
        "goodbar.toml",
        "[meta]\nprofile = \"team\"\n\n[overrides.\"review-required\"]\ntier = \"advisory\"\nreason = \"pair programming\"\n",
    );
    assert_eq!(tier(&audit_json(&fixture, &[])), "advisory");
}

#[test]
fn the_single_config_file_is_discovered_and_the_legacy_path_still_reads() {
    let fixture = bare_repo();
    for candidate in [
        "goodbar.toml",
        ".goodbar.toml",
        ".github/goodbar.toml",
        ".config/goodbar.toml",
        ".goodbar/baseline.toml",
    ] {
        let _ = fs::remove_file(fixture.root.join("goodbar.toml"));
        let _ = fs::remove_file(fixture.root.join(".goodbar.toml"));
        let _ = fs::remove_file(fixture.root.join(".github/goodbar.toml"));
        let _ = fs::remove_file(fixture.root.join(".config/goodbar.toml"));
        let _ = fs::remove_file(fixture.root.join(".goodbar/baseline.toml"));
        fixture.write(candidate, "[meta]\nprofile = \"team\"\n");
        let audit = audit_json(&fixture, &[]);
        assert_eq!(audit["profile"], "team", "{candidate} should be read");
        assert_eq!(audit["baseline"]["path"], candidate);
    }
}

#[test]
fn the_audit_record_lives_at_the_repository_root() {
    let fixture = wired_repo("audit-record");
    let (code, _, stderr) = goodbar(&["audit", fixture.path(), "--write"]);
    assert_eq!(code, 0, "{stderr}");
    assert!(fixture.root.join("goodbar.audit.json").is_file());
    assert!(!fixture.root.join(".goodbar").exists());
    let audit = audit_json(&fixture, &[]);
    assert_eq!(status(&audit, "audit-committed"), "pass");
    let (code, stdout, _) = goodbar(&["verify", fixture.path()]);
    assert_eq!(code, 0, "{stdout}");
}

#[test]
fn reports_and_github_outputs_are_written() {
    let fixture = bare_repo();
    let report = fixture.root.join("report.md");
    let output = fixture.root.join("gh-output");
    let (code, stdout, stderr) = goodbar(&[
        "audit",
        fixture.path(),
        "--out",
        report.to_str().expect("path"),
        "--github-output",
        output.to_str().expect("path"),
    ]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.starts_with("# goodbar audit:"), "{stdout}");
    assert!(fs::read_to_string(&report)
        .expect("report")
        .contains("**Grade: F**"));
    let outputs = fs::read_to_string(&output).expect("outputs");
    assert!(outputs.contains("grade=F\n"), "{outputs}");
    assert!(outputs.contains("at_bar=false\n"), "{outputs}");
}

#[test]
fn listing_commands_work() {
    let (code, stdout, _) = goodbar(&["controls", "--json"]);
    assert_eq!(code, 0);
    let controls: Value = serde_json::from_str(&stdout).expect("json");
    assert_eq!(controls["controls"].as_array().expect("array").len(), 29);

    let (code, stdout, _) = goodbar(&["tools", "--language", "rust", "--json"]);
    assert_eq!(code, 0);
    let tools: Value = serde_json::from_str(&stdout).expect("json");
    let ids: Vec<&str> = tools["tools"]
        .as_array()
        .expect("array")
        .iter()
        .filter_map(|t| t["id"].as_str())
        .collect();
    assert!(
        ids.contains(&"clippy") && ids.contains(&"semgrep") && !ids.contains(&"ruff"),
        "{ids:?}"
    );

    let (code, stdout, _) = goodbar(&["gaps", "--json"]);
    assert_eq!(code, 0);
    let gaps: Value = serde_json::from_str(&stdout).expect("json");
    assert!(!gaps["tools"].as_array().expect("array").is_empty());
}

#[test]
fn templates_are_embedded() {
    let (code, stdout, _) = goodbar(&["template", "--list"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("github/ci-rust.yml"), "{stdout}");

    let (code, stdout, _) = goodbar(&["template", "github/ci-rust.yml", "--offline"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("cargo clippy"), "{stdout}");

    // A suffix that matches more than one template is not resolved silently.
    let (code, _, stderr) = goodbar(&["template", "ci-rust.yml"]);
    assert_eq!(code, 2);
    assert!(stderr.contains("ambiguous"), "{stderr}");

    let (code, _, stderr) = goodbar(&["template", "nope.yml"]);
    assert_eq!(code, 2);
    assert!(stderr.contains("unknown template"), "{stderr}");
}

#[test]
fn templates_pin_their_toolchains_and_tools() {
    let (code, stdout, _) = goodbar(&["template", "github/ci-rust.yml", "--offline"]);
    assert_eq!(code, 0);
    assert!(
        stdout.contains("toolchain: stable"),
        "pinned rust-toolchain needs an explicit toolchain input: {stdout}"
    );
    assert!(
        stdout.contains("cargo clippy --locked"),
        "clippy should honor the lockfile: {stdout}"
    );

    let (code, stdout, _) = goodbar(&["template", "github/security.yml", "--offline"]);
    assert_eq!(code, 0);
    assert!(
        stdout.contains("advanced-security: ${{ github.event_name != 'pull_request' }}"),
        "SARIF upload must be skipped on pull requests: {stdout}"
    );
    let (code, stdout, _) = goodbar(&["template", "github/ci-python.yml", "--offline"]);
    assert_eq!(code, 0);
    assert!(
        stdout.contains("pip=="),
        "Python tooling should be pinned: {stdout}"
    );

    let (code, stdout, _) = goodbar(&["template", "gitlab/security.yml", "--offline"]);
    assert_eq!(code, 0);
    assert!(
        stdout.contains("semgrep==") && stdout.contains("pip=="),
        "Python tools should be pinned: {stdout}"
    );

    let (code, stdout, _) = goodbar(&["template", "CODEOWNERS", "--offline"]);
    assert_eq!(code, 0);
    assert!(
        stdout.lines().any(|l| l.starts_with("* ")),
        "default owner must be recursive: {stdout}"
    );
}

#[test]
fn online_and_offline_cannot_be_combined() {
    let fixture = bare_repo();
    let (code, _, stderr) = goodbar(&["audit", fixture.path(), "--online", "--offline"]);
    assert_eq!(code, 2);
    assert!(stderr.contains("cannot be combined"), "{stderr}");

    // A repository with no GitHub origin stays offline: the online controls are unknown.
    let audit = audit_json(&fixture, &[]);
    assert_eq!(status(&audit, "branch-protection"), "unknown");
    let audit = audit_json(&fixture, &["--offline"]);
    assert_eq!(status(&audit, "branch-protection"), "unknown");
}

#[test]
fn usage_errors_are_distinct_from_gate_failures() {
    let (code, _, stderr) = goodbar(&["audit", "--nonsense"]);
    assert_eq!(code, 2);
    assert!(stderr.contains("unknown option"), "{stderr}");

    let (code, _, _) = goodbar(&["frobnicate"]);
    assert_eq!(code, 2);

    let (code, stdout, _) = goodbar(&["--version"]);
    assert_eq!(code, 0);
    assert!(stdout.starts_with("goodbar "), "{stdout}");
}

#[test]
fn actions_current_is_unknown_offline_and_rewrites_online() {
    let fixture = wired_repo("actions-current");
    let audit = audit_json(&fixture, &["--offline"]);
    assert_eq!(status(&audit, "actions-current"), "unknown");

    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("address").port();
    std::thread::spawn(move || {
        use std::io::{BufRead, BufReader, Write};
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let Ok(cloned) = stream.try_clone() else {
                continue;
            };
            let mut reader = BufReader::new(cloned);
            let mut request = String::new();
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                request.push_str(&line);
            }
            let path = request
                .lines()
                .next()
                .and_then(|l| l.split_whitespace().nth(1))
                .unwrap_or("");
            let body = if path.starts_with("/repos/o/r") {
                r#"{"default_branch":"main"}"#.to_string()
            } else if path.starts_with("/repos/actions/checkout/tags") {
                r#"[{"name":"v9.9.9","commit":{"sha":"eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee"}}]"#
                    .to_string()
            } else if path.contains("/rulesets") {
                "[]".to_string()
            } else {
                "{\"message\":\"Not Found\"}".to_string()
            };
            let status = if body.contains("Not Found") { 404 } else { 200 };
            let head = format!(
                "HTTP/1.1 {status} Status\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body.as_bytes());
        }
    });
    let base = format!("http://127.0.0.1:{port}");
    let out = Command::new(env!("CARGO_BIN_EXE_goodbar"))
        .args(["audit", fixture.path(), "--json", "--online"])
        .env("GITHUB_API_URL", &base)
        .env_remove("GITHUB_TOKEN")
        .env_remove("GH_TOKEN")
        .output()
        .expect("audit runs");
    assert!(out.status.success());
    let audit: Value = serde_json::from_slice(&out.stdout).expect("json");
    assert_eq!(status(&audit, "actions-current"), "fail");

    let out = Command::new(env!("CARGO_BIN_EXE_goodbar"))
        .args(["update", fixture.path(), "--online", "--json"])
        .env("GITHUB_API_URL", &base)
        .env_remove("GITHUB_TOKEN")
        .env_remove("GH_TOKEN")
        .output()
        .expect("update runs");
    assert!(out.status.success());
    let workflow = fs::read_to_string(fixture.root.join(".github/workflows/ci.yml")).expect("read");
    assert!(
        workflow.contains("actions/checkout@eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee # v9.9.9"),
        "{workflow}"
    );

    let out = Command::new(env!("CARGO_BIN_EXE_goodbar"))
        .args(["--version"])
        .output()
        .expect("version");
    assert!(out.status.success());
}

#[test]
fn template_offline_keeps_the_packaged_pins() {
    let (code, stdout, _) = goodbar(&["template", "github/ci-rust.yml", "--offline"]);
    assert_eq!(code, 0);
    assert!(
        stdout.contains("actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1"),
        "{stdout}"
    );
}
