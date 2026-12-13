//! The data the audit works with: results, workflows, context, grades.

use serde_json::Value;
use std::path::PathBuf;

pub const PASS: &str = "pass";
pub const FAIL: &str = "fail";
pub const UNKNOWN: &str = "unknown";
pub const NA: &str = "na";
pub const GAP: &str = "gap";

pub const DEFAULT_VERIFY: &str = "goodbar audit .";

#[derive(Clone, Debug)]
pub struct Evidence {
    pub file: String,
    pub line: Option<usize>,
    pub text: Option<String>,
}

impl Evidence {
    pub fn file(file: impl Into<String>) -> Self {
        Evidence {
            file: file.into(),
            line: None,
            text: None,
        }
    }

    pub fn at(file: impl Into<String>, line: usize, text: impl Into<String>) -> Self {
        Evidence {
            file: file.into(),
            line: Some(line),
            text: Some(text.into()),
        }
    }

    pub fn to_json(&self) -> Value {
        let mut out = serde_json::Map::new();
        out.insert("file".into(), Value::String(self.file.clone()));
        if let Some(line) = self.line {
            out.insert("line".into(), line.into());
        }
        if let Some(text) = &self.text {
            out.insert("text".into(), Value::String(text.clone()));
        }
        Value::Object(out)
    }
}

/// How an agent should close a failing control.
#[derive(Clone, Debug)]
pub struct Remediation {
    pub steps: Vec<String>,
    pub template: Option<String>,
    pub tools: Vec<String>,
    pub verify: String,
}

impl Remediation {
    pub fn steps(steps: &[&str]) -> Self {
        Remediation {
            steps: steps.iter().map(|s| s.to_string()).collect(),
            template: None,
            tools: Vec::new(),
            verify: DEFAULT_VERIFY.to_string(),
        }
    }

    pub fn template(mut self, template: &str) -> Self {
        self.template = Some(template.to_string());
        self
    }

    pub fn tools(mut self, tools: &[&str]) -> Self {
        self.tools = tools.iter().map(|t| t.to_string()).collect();
        self
    }

    pub fn verify(mut self, verify: &str) -> Self {
        self.verify = verify.to_string();
        self
    }

    pub fn to_json(&self) -> Value {
        let mut out = serde_json::Map::new();
        out.insert(
            "steps".into(),
            Value::Array(self.steps.iter().map(|s| Value::from(s.as_str())).collect()),
        );
        out.insert("verify".into(), Value::String(self.verify.clone()));
        if let Some(template) = &self.template {
            out.insert("template".into(), Value::String(template.clone()));
        }
        if !self.tools.is_empty() {
            out.insert(
                "tools".into(),
                Value::Array(self.tools.iter().map(|t| Value::from(t.as_str())).collect()),
            );
        }
        Value::Object(out)
    }
}

#[derive(Clone, Debug)]
pub struct Result {
    pub control_id: &'static str,
    pub status: &'static str,
    pub summary: String,
    pub evidence: Vec<Evidence>,
    pub details: Value,
    pub remediation: Option<Remediation>,
}

impl Result {
    pub fn new(control_id: &'static str, status: &'static str, summary: impl Into<String>) -> Self {
        Result {
            control_id,
            status,
            summary: summary.into(),
            evidence: Vec::new(),
            details: Value::Object(serde_json::Map::new()),
            remediation: None,
        }
    }

    pub fn evidence(mut self, evidence: Vec<Evidence>) -> Self {
        self.evidence = evidence;
        self
    }

    pub fn details(mut self, details: Value) -> Self {
        self.details = details;
        self
    }

    pub fn remediation(mut self, remediation: Remediation) -> Self {
        self.remediation = Some(remediation);
        self
    }
}

/// A `permissions:` block: `write-all`, or scope/value pairs.
#[derive(Clone, Debug, Default)]
pub struct Perms {
    pub write_all: bool,
    pub scopes: Vec<(String, String)>,
}

impl Perms {
    pub fn writes(&self) -> Vec<String> {
        self.scopes
            .iter()
            .filter(|(_, v)| v == "write")
            .map(|(k, _)| k.clone())
            .collect()
    }
}

/// One CI configuration file, read line by line. goodbar never executes it and
/// never needs a full YAML parse: it looks at keys, indentation, and the shell
/// text.
#[derive(Clone, Debug)]
pub struct Workflow {
    pub path: String,
    pub platform: &'static str,
    pub raw: String,
    pub on_pull_request: bool,
    pub pull_request_target: bool,
    pub top_permissions: Option<Perms>,
    /// (job, scope) for every write scope granted at job level.
    pub job_writes: Vec<(String, String)>,
    pub concurrency: bool,
}

impl Workflow {
    pub fn is_github(&self) -> bool {
        self.platform == "github-actions"
    }
}

#[derive(Clone, Debug)]
pub struct Context {
    pub root: PathBuf,
    pub name: String,
    pub files: Vec<String>,
    pub languages: Vec<String>,
    pub incidental: Vec<String>,
    pub ci: Vec<String>,
    pub workflows: Vec<Workflow>,
    pub package_managers: Vec<String>,
    pub default_branch: String,
    pub remote: Option<String>,
    pub online: Value,
    pub baseline: Value,
}

impl Context {
    pub fn has_file(&self, path: &str) -> bool {
        self.files.iter().any(|f| f == path)
    }

    pub fn basenames(&self) -> Vec<&str> {
        self.files
            .iter()
            .map(|f| f.rsplit('/').next().unwrap_or(f))
            .collect()
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Counts {
    pub pass: usize,
    pub fail: usize,
    pub unknown: usize,
    pub na: usize,
}

impl Counts {
    pub fn add(&mut self, status: &str) {
        match status {
            PASS => self.pass += 1,
            FAIL => self.fail += 1,
            UNKNOWN => self.unknown += 1,
            _ => self.na += 1,
        }
    }

    pub fn graded(&self) -> usize {
        self.pass + self.fail + self.unknown
    }

    pub fn ratio(&self) -> f64 {
        if self.graded() == 0 {
            1.0
        } else {
            self.pass as f64 / self.graded() as f64
        }
    }

    pub fn to_json(self) -> Value {
        serde_json::json!({ "pass": self.pass, "fail": self.fail, "unknown": self.unknown, "na": self.na })
    }
}

#[derive(Clone, Debug)]
pub struct Grade {
    pub letter: &'static str,
    pub at_bar: bool,
    pub required: Counts,
    pub recommended: Counts,
    pub advisory: Counts,
    pub categories: Vec<Value>,
    pub notes: Vec<String>,
}

/// A control after it ran: the control, its result, and the tier in effect.
pub type Checked = (crate::controls::Control, Result, &'static str);
