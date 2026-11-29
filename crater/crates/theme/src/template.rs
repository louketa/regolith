//! Template language of the engine: `{{#if k}}`/`{{#if k=v}}` … `{{#else}}` … `{{/if}}` (nestable)
//! and `{{var}}` / `{{var|rgb}}`.

use crate::color::hex_rgb;
use anyhow::bail;
use regex::Regex;
use std::collections::HashMap;
use std::sync::LazyLock;
use toml::Value;

pub type Vars = HashMap<String, Value>;

static VAR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{\{\s*([A-Za-z0-9_]+)(?:\|(\w+))?\s*\}\}").expect("var regex"));

/// Python's `str()` of a TOML-derived value.
pub fn py_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Boolean(b) => if *b { "True" } else { "False" }.to_string(),
        Value::Integer(i) => i.to_string(),
        Value::Float(f) => format!("{f:?}"),
        other => other.to_string(),
    }
}

/// Python's `bool()` of a TOML-derived value (missing = false).
pub fn truthy(v: Option<&Value>) -> bool {
    match v {
        None => false,
        Some(Value::Boolean(b)) => *b,
        Some(Value::Integer(i)) => *i != 0,
        Some(Value::Float(f)) => *f != 0.0,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Table(t)) => !t.is_empty(),
        Some(Value::Datetime(_)) => true,
    }
}

fn condition(expr: &str, v: &Vars) -> bool {
    let expr = expr.trim();
    match expr.split_once('=') {
        Some((k, want)) => v.get(k.trim()).map_or("None".to_string(), py_str) == want.trim(),
        None => truthy(v.get(expr)),
    }
}

/// Resolves innermost blocks first, until none is left.
fn resolve_ifs(mut text: String, v: &Vars) -> String {
    const OPEN: &str = "{{#if ";
    const ELSE: &str = "{{#else}}";
    const CLOSE: &str = "{{/if}}";
    loop {
        let Some(close) = text.find(CLOSE) else { break };
        let Some(open) = text[..close].rfind(OPEN) else {
            break;
        };
        let Some(header_len) = text[open..].find("}}") else {
            break;
        };
        let header_end = open + header_len;
        if header_end > close {
            break;
        }
        let expr = &text[open + OPEN.len()..header_end];
        if expr.is_empty() || expr.contains('}') {
            break;
        }
        let skip_newline = |s: &str| if s.starts_with('\n') { 1 } else { 0 };
        let body_start = header_end + 2 + skip_newline(&text[header_end + 2..]);
        let inner = &text[body_start.min(close)..close];
        let (yes, no) = match inner.split_once(ELSE) {
            Some((yes, rest)) => (yes, &rest[skip_newline(rest)..]),
            None => (inner, ""),
        };
        let chosen = if condition(expr, v) { yes } else { no }.to_string();
        let after = close + CLOSE.len();
        let after = after + skip_newline(&text[after..]);
        text = format!("{}{}{}", &text[..open], chosen, &text[after..]);
    }
    text
}

pub fn render(text: &str, v: &Vars) -> anyhow::Result<String> {
    let text = resolve_ifs(text.to_string(), v);
    let mut missing = None;
    let out = VAR.replace_all(&text, |caps: &regex::Captures| {
        let key = &caps[1];
        match v.get(key) {
            Some(val) => {
                let s = py_str(val);
                if caps.get(2).is_some_and(|f| f.as_str() == "rgb") {
                    hex_rgb(&s)
                } else {
                    s
                }
            }
            None => {
                missing.get_or_insert_with(|| key.to_string());
                String::new()
            }
        }
    });
    if let Some(key) = missing {
        bail!("variável '{key}' não existe na paleta");
    }
    Ok(out.into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(pairs: &[(&str, Value)]) -> Vars {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect()
    }

    fn s(x: &str) -> Value {
        Value::String(x.into())
    }

    #[test]
    fn substitutes_variables_and_the_rgb_filter() {
        let v = vars(&[("a", s("#ff0000")), ("n", Value::Integer(3))]);
        assert_eq!(
            render("{{a}} {{ a|rgb }} {{n}}", &v).unwrap(),
            "#ff0000 255;0;0 3"
        );
    }

    #[test]
    fn three_braces_keep_the_outer_ones_like_python() {
        let v = vars(&[("dim", s("#112233"))]);
        assert_eq!(render("%F{{{dim}}}", &v).unwrap(), "%F{#112233}");
    }

    #[test]
    fn if_else_equals_and_truthiness() {
        let v = vars(&[
            ("tmux", s("neon")),
            ("neko", Value::Boolean(false)),
            ("zero", Value::Integer(0)),
        ]);
        assert_eq!(
            render("{{#if tmux=neon}}A{{#else}}B{{/if}}", &v).unwrap(),
            "A"
        );
        assert_eq!(
            render("{{#if tmux=classic}}A{{#else}}B{{/if}}", &v).unwrap(),
            "B"
        );
        assert_eq!(render("{{#if neko}}A{{/if}}x", &v).unwrap(), "x");
        assert_eq!(render("{{#if zero}}A{{#else}}B{{/if}}", &v).unwrap(), "B");
        assert_eq!(
            render("{{#if missing}}A{{#else}}B{{/if}}", &v).unwrap(),
            "B"
        );
        assert_eq!(render("{{#if neko=False}}F{{/if}}", &v).unwrap(), "F"); // Python str(False)
    }

    #[test]
    fn nested_blocks_and_newline_handling() {
        let v = vars(&[("a", Value::Boolean(true)), ("b", Value::Boolean(false))]);
        let t = "{{#if a}}\n1\n{{#if b}}\n2\n{{#else}}\n3\n{{/if}}\n4\n{{/if}}\nend";
        assert_eq!(render(t, &v).unwrap(), "1\n3\n4\nend");
        assert_eq!(
            render("x{{#if a}}1{{/if}}{{#if b}}2{{/if}}y", &v).unwrap(),
            "x1y"
        );
    }

    #[test]
    fn unknown_variable_is_an_error() {
        let err = render("{{nope}}", &Vars::new()).unwrap_err().to_string();
        assert!(err.contains("'nope'"), "{err}");
    }
}
