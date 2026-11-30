//! Editor de configuração e abas criadas pelo usuário (manifestos `tabs/*.toml`), para a GUI.
//! A página só manda campos; quem monta e valida o arquivo é o `regolith_core::confedit`.

use crate::Api;
use anyhow::{Context, bail};
use regolith_core::confedit;
use serde_json::{Map, Value, json};
use std::path::PathBuf;

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
}

fn text<'a>(args: &'a Value, key: &str) -> &'a str {
    args.get(key).and_then(Value::as_str).unwrap_or("")
}

pub fn dispatch(api: &Api, cmd: &str, args: &Value) -> Option<anyhow::Result<Value>> {
    let (kind, id) = (text(args, "kind"), text(args, "id"));
    Some(match cmd {
        "groups" => Ok(groups()),
        "conf_kinds" => Ok(confedit::schema(&home())),
        "conf_list" => confedit::list(&home(), kind).map(|l| {
            json!(l.iter().map(|e| json!({"id": e.id, "label": e.label, "sub": e.sub, "group": e.group, "mode": e.mode})).collect::<Vec<_>>())
        }),
        "conf_get" => confedit::get(&home(), kind, id).map(Value::Object),
        "conf_save" => save(api, kind, id, args),
        "conf_delete" => confedit::delete(&home(), kind, id).map(|()| {
            api.reload_services();
            Value::Null
        }),
        "conf_move" => {
            let delta = args.get("delta").and_then(Value::as_i64).unwrap_or(0);
            confedit::reorder(&home(), kind, id, delta as isize).map(|id| json!(id))
        }
        "dyn_list" => Ok(dyn_list()),
        "dyn_fetch" => dyn_fetch(args),
        "dyn_action" => dyn_action(args),
        "dyn_output" => dyn_output(args),
        _ => return None,
    })
}

fn save(api: &Api, kind: &str, id: &str, args: &Value) -> anyhow::Result<Value> {
    let empty = Map::new();
    let values = args
        .get("values")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let id = confedit::save(&home(), kind, id, values)?;
    api.reload_services();
    Ok(json!(id))
}

fn groups() -> Value {
    let groups = regolith_core::groups::Groups::load(&home());
    json!({
        "rest": groups.rest(),
        "list": groups.list().iter().map(|g| g.nome.as_str()).collect::<Vec<_>>(),
        // modos que pedem confirmação antes de iniciar/parar (`confirmar` no modos.toml)
        "confirm": groups.list().iter().map(|g| g.confirmar).collect::<Vec<_>>(),
    })
}

fn manifest(id: &str) -> anyhow::Result<dynamic::Manifest> {
    let (_, file) = confedit::tab_files(&home())
        .into_iter()
        .find(|t| t.0 == id)
        .context("aba não encontrada")?;
    dynamic::Manifest::parse(&std::fs::read_to_string(file)?).map_err(|e| anyhow::anyhow!(e))
}

/// A ação usa a linha escolhida (as variáveis que só existem com uma linha).
fn uses_row(run: &str) -> bool {
    ["FIELD_", "COL_", "ROW"]
        .iter()
        .any(|v| run.contains(&format!("${v}")) || run.contains(&format!("${{{v}")))
}

fn dyn_list() -> Value {
    json!(confedit::tab_files(&home()).into_iter().map(|(id, _)| match manifest(&id) {
        Ok(m) => json!({
            "id": id, "name": m.name, "description": m.description, "refresh": m.refresh,
            "view": match m.view { dynamic::View::List => "list", dynamic::View::Table => "table", dynamic::View::Text => "text" },
            "output": m.output.is_some(),
            // `row`: a ação usa a linha escolhida
            "actions": m.actions.iter().map(|a| json!({"key": a.key.to_string(), "label": a.label, "confirm": a.confirm,
                "row": uses_row(&a.run)})).collect::<Vec<_>>(),
        }),
        Err(e) => json!({"id": id, "name": id, "broken": format!("{e:#}")}),
    }).collect::<Vec<_>>())
}

fn dyn_fetch(args: &Value) -> anyhow::Result<Value> {
    let out = manifest(text(args, "tab"))?
        .fetch()
        .map_err(|e| anyhow::anyhow!(e))?;
    Ok(json!({
        "columns": out.columns,
        "text": out.text,
        "rows": out.rows.iter().map(|r| json!({"cells": r.cells, "raw": r.raw})).collect::<Vec<_>>(),
    }))
}

fn row_of(args: &Value) -> Option<dynamic::Row> {
    args.get("row")
        .filter(|r| r.is_object())
        .map(|r| dynamic::Row {
            raw: text(r, "raw").to_string(),
            cells: r["cells"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| c.as_str().map(String::from))
                .collect(),
        })
}

fn dyn_output(args: &Value) -> anyhow::Result<Value> {
    let m = manifest(text(args, "tab"))?;
    let row = row_of(args).context("escolha uma linha")?;
    m.row_output(&row)
        .map(|t| json!(t))
        .map_err(|e| anyhow::anyhow!(e))
}

/// O comando vem do manifesto; a linha escolhida só chega a ele por variável de ambiente.
fn dyn_action(args: &Value) -> anyhow::Result<Value> {
    let m = manifest(text(args, "tab"))?;
    let key = text(args, "key");
    let Some(action) = m.actions.iter().find(|a| a.key.to_string() == key) else {
        bail!("ação desconhecida");
    };
    let row = row_of(args);
    m.run_action(action, row.as_ref())
        .map(|msg| json!(msg))
        .map_err(|e| anyhow::anyhow!(e))
}
