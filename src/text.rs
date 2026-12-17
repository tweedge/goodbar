//! Text helpers: file reading, line lookup, globs, and "is this tool actually
//! run?" matching. Everything here is plain string work - no regex engine.

use std::fs;
use std::path::Path;

const MAX_FILE_BYTES: u64 = 2_000_000;

/// Read a file as text, or `None` when it is missing, too large, or unreadable.
pub fn read_text(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

pub fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// First line for which `pred` is true, as (1-based number, trimmed text).
pub fn find_line(raw: &str, pred: impl Fn(&str) -> bool) -> Option<(usize, String)> {
    raw.lines()
        .enumerate()
        .find(|(_, line)| pred(line))
        .map(|(i, line)| (i + 1, line.trim().to_string()))
}

/// First line that starts with `prefix` at column 0.
pub fn find_line_starting(raw: &str, prefix: &str) -> Option<(usize, String)> {
    find_line(raw, |line| line.starts_with(prefix))
}

/// First line that contains `needle`.
pub fn find_line_containing(raw: &str, needle: &str) -> Option<(usize, String)> {
    find_line(raw, |line| line.contains(needle))
}

/// `needle` as a whole word anywhere in `text`, as (start, end) byte offsets.
pub fn find_word(text: &str, needle: &str) -> Option<(usize, usize)> {
    let mut from = 0;
    while let Some(off) = text[from..].find(needle) {
        let start = from + off;
        let end = start + needle.len();
        let before_ok = text[..start]
            .chars()
            .next_back()
            .is_none_or(|c| !is_word(c));
        let after_ok = text[end..].chars().next().is_none_or(|c| !is_word(c));
        if before_ok && after_ok {
            return Some((start, end));
        }
        from = end;
    }
    None
}

pub fn has_word(text: &str, needle: &str) -> bool {
    find_word(text, needle).is_some()
}

/// Whitespace-separated tokens appearing in order anywhere in `text`
/// (each token on a word boundary), as (start, end) byte offsets.
pub fn find_tokens(text: &str, tokens: &[&str]) -> Option<(usize, usize)> {
    let first = *tokens.first()?;
    let mut from = 0;
    while let Some(off) = text[from..].find(first) {
        let start = from + off;
        if let Some(end) = tokens_match_at(text, tokens, start) {
            return Some((start, end));
        }
        from = start + first.len();
    }
    None
}

pub fn has_tokens(text: &str, tokens: &[&str]) -> bool {
    find_tokens(text, tokens).is_some()
}

/// Match `tokens` starting at `at`, separated by whitespace, ending on a word
/// boundary. Returns the end offset.
fn tokens_match_at(text: &str, tokens: &[&str], at: usize) -> Option<usize> {
    let mut pos = at;
    for (i, tok) in tokens.iter().enumerate() {
        if i > 0 {
            let before = pos;
            while pos < text.len() && text.as_bytes()[pos].is_ascii_whitespace() {
                pos += 1;
            }
            if pos == before {
                return None;
            }
        }
        if !text[pos..].starts_with(tok) {
            return None;
        }
        pos += tok.len();
    }
    match text[pos..].chars().next() {
        Some(c) if is_word(c) => None,
        _ => Some(pos),
    }
}

/// `tokens` at the very end of `text`; returns the start offset.
fn tokens_at_end(text: &str, tokens: &[&str]) -> Option<usize> {
    let last = *tokens.last()?;
    if !text.ends_with(last) {
        return None;
    }
    let mut end = text.len() - last.len();
    for tok in tokens[..tokens.len() - 1].iter().rev() {
        let mut p = end;
        while p > 0 && text.as_bytes()[p - 1].is_ascii_whitespace() {
            p -= 1;
        }
        if p == end || !text[..p].ends_with(tok) {
            return None;
        }
        end = p - tok.len();
    }
    Some(end)
}

// A tool counts as "run" when its name appears in command position: at the
// start of a line, right after a shell separator, or after a wrapper command.
// A mention inside a comment, an env var, or an install line does not count.
const WRAPPERS: &[&[&str]] = &[
    &["sudo"],
    &["env"],
    &["exec"],
    &["npx"],
    &["pnpx"],
    &["pnpm", "exec"],
    &["yarn"],
    &["bunx"],
    &["uvx"],
    &["pipx", "run"],
    &["poetry", "run"],
    &["cargo"],
    &["go", "run"],
    &["dotnet"],
    &["python", "-m"],
    &["python3", "-m"],
];

fn in_command_position(before: &str) -> bool {
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    if before[line_start..].chars().all(|c| c == ' ' || c == '\t') {
        return true;
    }
    let trimmed = before.trim_end();
    if trimmed
        .chars()
        .next_back()
        .is_some_and(|c| ";&|(".contains(c))
    {
        return true;
    }
    if trimmed.len() == before.len() {
        return false; // a wrapper must be followed by whitespace
    }
    WRAPPERS.iter().any(|wrapper| {
        tokens_at_end(trimmed, wrapper).is_some_and(|start| {
            trimmed[..start]
                .chars()
                .next_back()
                .is_none_or(|c| !is_word(c))
        })
    })
}

/// True if `tool` (which may be several words) is invoked in command position.
pub fn command_mentions(text: &str, tool: &str) -> bool {
    let tokens: Vec<&str> = tool.split_whitespace().collect();
    let Some(first) = tokens.first() else {
        return false;
    };
    let mut from = 0;
    while let Some(off) = text[from..].find(first) {
        let at = from + off;
        if tokens_match_at(text, &tokens, at).is_some() && in_command_position(&text[..at]) {
            return true;
        }
        from = at + first.len();
    }
    false
}

/// Remove a leading `run:` / `script:` / `- run:` style key so command
/// matching sees the shell text.
pub fn strip_yaml_key(line: &str) -> &str {
    let mut s = line.trim_start();
    if let Some(rest) = s.strip_prefix('-') {
        s = rest.trim_start();
    }
    for key in [
        "run",
        "script",
        "before_script",
        "after_script",
        "cmd",
        "command",
    ] {
        if let Some(rest) = s.strip_prefix(key) {
            if let Some(after) = rest.trim_start().strip_prefix(':') {
                return after.trim_start();
            }
        }
    }
    line
}

/// The reference on a `uses:` line, without a trailing version comment.
pub fn uses_reference(line: &str) -> Option<&str> {
    let mut text = line.trim_start();
    if let Some(rest) = text.strip_prefix('-') {
        text = rest.trim_start();
    }
    let rest = text.strip_prefix("uses:")?;
    Some(
        rest.split('#')
            .next()
            .unwrap_or("")
            .trim()
            .trim_matches('\'')
            .trim_matches('"'),
    )
}

/// Best-effort path arguments from the line(s) invoking `tool`.
///
/// Tokens that look like paths (contain `/`, or are `.` / `..`) and are not
/// flags. Lines ending in `\` are joined with the next one first.
pub fn extract_args(command_text: &str, tool: &str) -> Vec<String> {
    let mut joined: Vec<String> = Vec::new();
    let mut buf = String::new();
    for line in command_text.lines() {
        buf.push_str(strip_yaml_key(line).trim());
        if buf.ends_with('\\') {
            buf.pop();
            buf.push(' ');
            continue;
        }
        joined.push(std::mem::take(&mut buf));
    }
    if !buf.is_empty() {
        joined.push(buf);
    }

    let mut args = Vec::new();
    for line in &joined {
        if !command_mentions(line, tool) {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        let Some(idx) = parts
            .iter()
            .position(|p| *p == tool || p.ends_with(&format!("/{tool}")))
        else {
            continue;
        };
        for tok in &parts[idx + 1..] {
            if tok.starts_with('-') {
                continue;
            }
            if matches!(*tok, "|" | "&&" | "||" | ";" | ">" | ">>" | "<" | "2>&1") {
                break;
            }
            let tok = tok
                .trim_matches('\'')
                .trim_matches('"')
                .trim_end_matches(';');
            if tok.is_empty() || tok.starts_with('$') || tok.starts_with('`') {
                continue;
            }
            if tok.contains('/') || tok == "." || tok == ".." {
                args.push(tok.to_string());
            }
        }
    }
    args
}

/// fnmatch-style glob: `*` matches any run of characters, `?` matches one.
pub fn glob_match(name: &str, pattern: &str) -> bool {
    let (n, p) = (name.as_bytes(), pattern.as_bytes());
    let (mut i, mut j) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut mark = 0usize;
    while i < n.len() {
        if j < p.len() && (p[j] == b'?' || p[j] == n[i]) {
            i += 1;
            j += 1;
        } else if j < p.len() && p[j] == b'*' {
            star = Some(j);
            mark = i;
            j += 1;
        } else if let Some(s) = star {
            j = s + 1;
            mark += 1;
            i = mark;
        } else {
            return false;
        }
    }
    p[j..].iter().all(|c| *c == b'*')
}

/// Collapse every run of whitespace to a single space, for matching shell
/// text that is spread over several lines.
pub fn squeeze(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_position() {
        assert!(command_mentions(
            "  cargo clippy --all-targets",
            "cargo clippy"
        ));
        assert!(command_mentions(strip_yaml_key("run: pytest -q"), "pytest"));
        assert!(command_mentions("lint && ruff check .", "ruff"));
        assert!(command_mentions(
            "sudo apt-get update; shellcheck scripts/*.sh",
            "shellcheck"
        ));
        assert!(command_mentions("python -m pytest", "pytest"));
        assert!(command_mentions("npm run test", "npm run test"));
        assert!(!command_mentions("# ruff is not run here", "ruff"));
        assert!(!command_mentions("pip install ruff", "ruff"));
        assert!(!command_mentions("RUFF=1 cargo test", "ruff"));
        assert!(!command_mentions("mycargo test", "cargo test"));
        assert!(!command_mentions("cargo testbook", "cargo test"));
    }

    #[test]
    fn yaml_keys_are_stripped() {
        assert_eq!(strip_yaml_key("  - run: pytest"), "pytest");
        assert_eq!(strip_yaml_key("      script: cargo test"), "cargo test");
        assert_eq!(
            strip_yaml_key("      runner: cargo test"),
            "      runner: cargo test"
        );
    }

    #[test]
    fn args_come_from_the_invocation() {
        let text = "      - run: ruff check src/ tests/ --fix\n      - run: echo done\n";
        assert_eq!(extract_args(text, "ruff"), vec!["src/", "tests/"]);
        assert!(extract_args(text, "cargo clippy").is_empty());
    }

    #[test]
    fn globs() {
        assert!(glob_match("src/main.rs", "src/*"));
        assert!(glob_match("tests/cli.rs", "tests/*"));
        assert!(!glob_match("src/main.rs", "tests/*"));
        assert!(glob_match("a.rs", "*.rs"));
        assert!(glob_match("abc", "a?c"));
    }

    #[test]
    fn words_and_tokens() {
        assert!(has_word("curl -fsSL url", "curl"));
        assert!(!has_word("curling", "curl"));
        assert!(has_tokens(
            "python  -m   venv .venv",
            &["python", "-m", "venv"]
        ));
        assert!(!has_tokens("python venv", &["python", "-m", "venv"]));
    }
}
