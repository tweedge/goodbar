//! A small TOML reader for baseline files (and for `pyproject.toml` when a
//! Python project has no lockfile). It covers the subset goodbar writes:
//! tables, dotted table headers, strings, booleans, numbers and arrays.
//! Anything else is an error rather than a guess.

use serde_json::{Map, Value};

pub fn parse_toml(text: &str) -> Result<Value, String> {
    let mut root = Map::new();
    let mut path: Vec<String> = Vec::new();
    let mut lines = text.lines();

    while let Some(raw) = lines.next() {
        let line = strip_comment(raw).trim().to_string();
        if line.is_empty() {
            continue;
        }
        if let Some(header) = line.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
            path = split_header(header)?;
            descend(&mut root, &path)?;
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| format!("expected `key = value`: {line}"))?;
        let mut value_text = value.trim().to_string();
        while unbalanced(&value_text) {
            let next = lines
                .next()
                .ok_or_else(|| format!("unterminated value for key `{}`", key.trim()))?;
            value_text.push(' ');
            value_text.push_str(strip_comment(next).trim());
        }
        let mut full = path.clone();
        full.push(unquote(key.trim()).to_string());
        let parsed = parse_value(&value_text)?;
        let (last, parents) = full.split_last().ok_or("empty key")?;
        let table = descend(&mut root, parents)?;
        table.insert(last.clone(), parsed);
    }
    Ok(Value::Object(root))
}

fn strip_comment(line: &str) -> &str {
    let mut quote = None;
    for (i, c) in line.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '"') | (None, '\'') => quote = Some(c),
            (None, '#') => return &line[..i],
            _ => {}
        }
    }
    line
}

fn unquote(text: &str) -> &str {
    text.trim().trim_matches('"').trim_matches('\'')
}

fn unbalanced(text: &str) -> bool {
    let mut depth = 0i32;
    let mut quote = None;
    for c in text.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '"') | (None, '\'') => quote = Some(c),
            (None, '[') => depth += 1,
            (None, ']') => depth -= 1,
            _ => {}
        }
    }
    depth > 0
}

fn split_header(header: &str) -> Result<Vec<String>, String> {
    let mut segments = Vec::new();
    let mut current = String::new();
    let mut quote = None;
    for c in header.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '"') | (None, '\'') => quote = Some(c),
            (None, '.') => {
                segments.push(unquote(&current).to_string());
                current.clear();
            }
            (_, c) => current.push(c),
        }
    }
    segments.push(unquote(&current).to_string());
    if segments.iter().any(String::is_empty) {
        return Err(format!("invalid table header: [{header}]"));
    }
    Ok(segments)
}

fn descend<'a>(
    root: &'a mut Map<String, Value>,
    path: &[String],
) -> Result<&'a mut Map<String, Value>, String> {
    let mut table = root;
    for segment in path {
        let entry = table
            .entry(segment.clone())
            .or_insert_with(|| Value::Object(Map::new()));
        table = entry
            .as_object_mut()
            .ok_or_else(|| format!("`{segment}` is not a table"))?;
    }
    Ok(table)
}

fn split_items(body: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut depth = 0i32;
    let mut quote = None;
    for c in body.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => {
                quote = None;
                current.push(c);
            }
            (None, '"') | (None, '\'') => {
                quote = Some(c);
                current.push(c);
            }
            (None, '[') => {
                depth += 1;
                current.push(c);
            }
            (None, ']') => {
                depth -= 1;
                current.push(c);
            }
            (None, ',') if depth == 0 => {
                parts.push(std::mem::take(&mut current));
            }
            (_, c) => current.push(c),
        }
    }
    if !current.trim().is_empty() {
        parts.push(current);
    }
    parts
}

fn parse_value(text: &str) -> Result<Value, String> {
    let s = text.trim();
    if s.len() >= 2 && s.starts_with('[') && s.ends_with(']') {
        let items = split_items(&s[1..s.len() - 1])
            .iter()
            .map(|item| parse_value(item))
            .collect::<Result<Vec<_>, _>>()?;
        return Ok(Value::Array(items));
    }
    if s.len() >= 2
        && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')))
    {
        let inner = &s[1..s.len() - 1];
        let text = if s.starts_with('"') {
            inner
                .replace("\\n", "\n")
                .replace("\\t", "\t")
                .replace("\\\"", "\"")
                .replace("\\\\", "\\")
        } else {
            inner.to_string()
        };
        return Ok(Value::String(text));
    }
    match s {
        "true" => return Ok(Value::Bool(true)),
        "false" => return Ok(Value::Bool(false)),
        _ => {}
    }
    if let Ok(n) = s.parse::<i64>() {
        return Ok(Value::from(n));
    }
    if let Ok(f) = s.parse::<f64>() {
        return Ok(Value::from(f));
    }
    // bare dates and times stay strings
    if !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_digit() || "-:.+TZ".contains(c))
    {
        return Ok(Value::String(s.to_string()));
    }
    Err(format!("unsupported value: {s}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_baseline() {
        let text = r#"
# comment
[meta]
name = "goodbar default"  # trailing comment

[overrides."lint-in-ci"]
tier = "off"
reason = "single-maintainer repo"
expires = "2027-03-01"

[overrides.sbom]
tier = "advisory"
allowed = ["a", "b"]
"#;
        let value = parse_toml(text).expect("parses");
        let overrides = &value["overrides"];
        assert_eq!(overrides["lint-in-ci"]["tier"], "off");
        assert_eq!(overrides["lint-in-ci"]["expires"], "2027-03-01");
        assert_eq!(overrides["sbom"]["allowed"][1], "b");
        assert_eq!(value["meta"]["name"], "goodbar default");
    }

    #[test]
    fn rejects_what_it_cannot_read() {
        assert!(parse_toml("key = { inline = true }").is_err());
        assert!(parse_toml("not a toml line").is_err());
    }
}
