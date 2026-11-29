//! Palettes: `palettes/<name>.toml`, flattened into template variables.

use crate::ctx::Ctx;
use crate::template::Vars;
use anyhow::{Context, bail};
use std::cell::RefCell;
use toml::{Table, Value};

pub fn palettes(ctx: &Ctx) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(ctx.root.join("palettes"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            (p.extension()? == "toml")
                .then(|| p.file_stem()?.to_str().map(String::from))
                .flatten()
        })
        .collect();
    names.sort();
    names
}

pub fn load(ctx: &Ctx, name: &str) -> anyhow::Result<Table> {
    let path = ctx.root.join("palettes").join(format!("{name}.toml"));
    if !path.exists() {
        bail!(
            "paleta '{name}' não existe. Disponíveis: {}",
            palettes(ctx).join(", ")
        );
    }
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("lendo {}", path.display()))?;
    text.parse::<Table>()
        .with_context(|| format!("TOML inválido em {}", path.display()))
}

/// Flattens a palette into template variables (later groups override earlier ones, like Python's `dict.update`).
pub fn variables(p: &Table) -> anyhow::Result<Vars> {
    let mut v = Vars::new();
    let name = p.get("name").context("paleta sem 'name'")?.clone();
    v.insert(
        "label".into(),
        p.get("label").cloned().unwrap_or_else(|| name.clone()),
    );
    v.insert("name".into(), name);
    v.insert(
        "kind".into(),
        p.get("kind")
            .cloned()
            .unwrap_or_else(|| Value::String("dark".into())),
    );
    let colors = p
        .get("colors")
        .and_then(Value::as_table)
        .context("paleta sem [colors]")?;
    v.extend(colors.iter().map(|(k, x)| (k.clone(), x.clone())));
    for (list, prefix) in [("ansi", "ansi"), ("brights", "bright")] {
        let items = colors
            .get(list)
            .and_then(Value::as_array)
            .with_context(|| format!("[colors] sem '{list}'"))?;
        v.extend(
            items
                .iter()
                .enumerate()
                .map(|(i, c)| (format!("{prefix}{i}"), c.clone())),
        );
    }
    for (section, prefix) in [("diff", "diff_"), ("tabbar", "tab_"), ("mascot", "mascot_")] {
        if let Some(t) = p.get(section).and_then(Value::as_table) {
            v.extend(t.iter().map(|(k, x)| (format!("{prefix}{k}"), x.clone())));
        }
    }
    if let Some(t) = p.get("features").and_then(Value::as_table) {
        v.extend(t.iter().map(|(k, x)| (k.clone(), x.clone())));
    }
    Ok(v)
}

/// A table whose missing keys are collected instead of aborting at the first one;
/// call [`Keys::finish`] before using what was read.
pub struct Keys<'a> {
    table: Option<&'a Table>,
    label: &'static str,
    missing: RefCell<Vec<String>>,
}

impl<'a> Keys<'a> {
    pub fn new(p: &'a Table, section: &'static str) -> Keys<'a> {
        Keys {
            table: p.get(section).and_then(Value::as_table),
            label: section,
            missing: RefCell::new(Vec::new()),
        }
    }

    fn note(&self, key: &str) {
        self.missing
            .borrow_mut()
            .push(format!("[{}] {}", self.label, key));
    }

    pub fn at(&self, key: &str) -> String {
        match self.table.and_then(|t| t.get(key)).and_then(Value::as_str) {
            Some(s) => s.to_string(),
            None => {
                self.note(key);
                String::new()
            }
        }
    }

    /// `[section] key[index]` of a list of strings.
    pub fn nth(&self, key: &str, index: usize) -> String {
        match self
            .table
            .and_then(|t| t.get(key))
            .and_then(Value::as_array)
            .and_then(|a| a.get(index))
            .and_then(Value::as_str)
        {
            Some(s) => s.to_string(),
            None => {
                self.note(&format!("{key}[{index}]"));
                String::new()
            }
        }
    }

    pub fn list(&self, key: &str) -> Vec<String> {
        match self
            .table
            .and_then(|t| t.get(key))
            .and_then(Value::as_array)
        {
            Some(a) => a
                .iter()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect(),
            None => {
                self.note(key);
                Vec::new()
            }
        }
    }

    pub fn opt(&self, key: &str) -> Option<String> {
        self.table
            .and_then(|t| t.get(key))
            .and_then(Value::as_str)
            .map(String::from)
    }

    pub fn raw(&self) -> Option<&'a Table> {
        self.table
    }

    pub fn finish(&self) -> anyhow::Result<()> {
        let missing = self.missing.borrow();
        if missing.is_empty() {
            Ok(())
        } else {
            bail!("a paleta não define: {}", missing.join(", "))
        }
    }
}

pub fn feature<'a>(p: &'a Table, key: &str) -> Option<&'a Value> {
    p.get("features")
        .and_then(Value::as_table)
        .and_then(|f| f.get(key))
}

pub fn feature_on(p: &Table, key: &str) -> bool {
    crate::template::truthy(feature(p, key))
}

pub fn label(p: &Table) -> String {
    p.get("label")
        .or_else(|| p.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}
