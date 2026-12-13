//! Shipped templates, embedded so the binary stands alone.

pub const TEMPLATES: &[(&str, &str)] = &[
    ("CODEOWNERS", include_str!("../templates/CODEOWNERS")),
    ("baseline.toml", include_str!("../templates/baseline.toml")),
    (
        "github/ci-python.yml",
        include_str!("../templates/github/ci-python.yml"),
    ),
    (
        "github/ci-rust.yml",
        include_str!("../templates/github/ci-rust.yml"),
    ),
    (
        "github/ci-shell.yml",
        include_str!("../templates/github/ci-shell.yml"),
    ),
    (
        "github/ci-typescript.yml",
        include_str!("../templates/github/ci-typescript.yml"),
    ),
    (
        "github/goodbar.yml",
        include_str!("../templates/github/goodbar.yml"),
    ),
    (
        "github/ruleset.json",
        include_str!("../templates/github/ruleset.json"),
    ),
    (
        "github/security.yml",
        include_str!("../templates/github/security.yml"),
    ),
    (
        "gitlab/ci-python.yml",
        include_str!("../templates/gitlab/ci-python.yml"),
    ),
    (
        "gitlab/ci-rust.yml",
        include_str!("../templates/gitlab/ci-rust.yml"),
    ),
    (
        "gitlab/ci-shell.yml",
        include_str!("../templates/gitlab/ci-shell.yml"),
    ),
    (
        "gitlab/ci-typescript.yml",
        include_str!("../templates/gitlab/ci-typescript.yml"),
    ),
    (
        "gitlab/security.yml",
        include_str!("../templates/gitlab/security.yml"),
    ),
    (
        "pull_request_template.md",
        include_str!("../templates/pull_request_template.md"),
    ),
];

/// Exact name first, then a unique suffix (`ci-rust.yml` finds `github/ci-rust.yml`).
pub fn find(name: &str) -> Option<&'static str> {
    if let Some((_, text)) = TEMPLATES.iter().find(|(n, _)| *n == name) {
        return Some(text);
    }
    let matches: Vec<&(&str, &str)> = TEMPLATES
        .iter()
        .filter(|(n, _)| n.ends_with(name))
        .collect();
    match matches.as_slice() {
        [(_, text)] => Some(text),
        _ => None,
    }
}
