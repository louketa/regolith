//! Editor de configuração: o TUI (aba Criar) e a GUI desenham o mesmo esquema e chamam as mesmas operações.
//! Cada `Kind` diz onde os itens moram e quais campos têm; um tipo novo é só uma entrada nova aqui.
//! Os arquivos continuam sendo TOML comuns: comentários e campos desconhecidos são preservados.
//! Arquivos com token (`bots*.toml`) ficam fora de propósito.

use anyhow::{Context, bail};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Text,
    /// Várias linhas.
    Long,
    Bool,
    Number,
    /// Um texto por linha.
    List,
    /// Um número por linha.
    Numbers,
    Choice(&'static [&'static str]),
}

impl FieldKind {
    pub fn name(self) -> &'static str {
        match self {
            FieldKind::Text => "text",
            FieldKind::Long => "long",
            FieldKind::Bool => "bool",
            FieldKind::Number => "number",
            FieldKind::List => "list",
            FieldKind::Numbers => "numbers",
            FieldKind::Choice(_) => "choice",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Field {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: FieldKind,
    pub help: &'static str,
    pub required: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Kind {
    pub id: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    /// Dá para criar e apagar itens (os arquivos fixos só se editam).
    pub create: bool,
    /// A ordem dos itens importa e pode ser mudada.
    pub ordered: bool,
    pub fields: &'static [Field],
}

const fn f(key: &'static str, label: &'static str, kind: FieldKind, help: &'static str) -> Field {
    Field { key, label, kind, help, required: false }
}

const fn req(key: &'static str, label: &'static str, kind: FieldKind, help: &'static str) -> Field {
    Field { key, label, kind, help, required: true }
}

use FieldKind::{Bool, Choice, List, Long, Number, Numbers, Text};

const GROUP_FIELDS: &[Field] = &[
    req("nome", "Nome", Text, "aparece nas sub-abas de Sistemas"),
    f("sistemas", "Sistemas do grupo", List, "um por linha: projeto, projeto/sistema, *-prod ou * (o resto)"),
    f("confirmar", "Confirmar antes de iniciar/parar", Bool, "vale no painel mini"),
];

const SYSTEM_FIELDS: &[Field] = &[
    req("projeto", "Projeto", Text, "pasta que junta sistemas; só letras, números, - e _"),
    req("id", "Identificador", Text, "único no projeto; só letras, números, - e _"),
    f("name", "Nome", Text, "como aparece na lista"),
    f("description", "Descrição", Text, ""),
    f("url", "Endereço", Text, "o botão Abrir usa"),
    f("ports", "Portas", Numbers, "uma por linha; todas abertas = no ar"),
    f("cwd", "Pasta", Text, "onde os comandos rodam, ex.: ~/repo/app"),
    f("pre", "Antes de iniciar", List, "um comando por linha"),
    f("start", "Comando de iniciar", Long, "processo que fica rodando"),
    f("stop", "Comandos de parar", List, "um comando por linha"),
    f("check", "Comando de verificação", Long, "saiu 0 = no ar, 255 = inalcançável"),
    f("read_only", "Só observar", Bool, "sem botão de iniciar/parar"),
    f("db", "Banco (alias do pgcli)", Text, ""),
    f("only_on", "Só nesta máquina", Text, "nome do computador"),
];

const TAB_FIELDS: &[Field] = &[
    req("name", "Nome da aba", Text, ""),
    req("source", "Comando que traz os dados", Long, "o que ele imprimir vira a tela"),
    f("description", "Descrição", Text, ""),
    f("format", "Formato da saída", Choice(&["lines", "tsv", "json"]), "linhas, colunas separadas por tab ou JSON"),
    f("view", "Exibição", Choice(&["list", "table", "text"]), ""),
    f("columns", "Colunas", List, "uma por linha"),
    f("refresh", "Atualizar a cada (segundos)", Number, "0 = só manual"),
    f("cwd", "Pasta", Text, ""),
    f("actions", "Ações", List, "uma por linha: tecla | rótulo | comando (rótulo terminando em ? pede confirmação)"),
];

const SSH_FIELDS: &[Field] = &[
    req("id", "Identificador", Text, "só letras, números, - e _"),
    f("name", "Nome", Text, ""),
    f("description", "Descrição", Text, ""),
    req("args", "Argumentos do ssh", List, "um por linha, ex.: -i, ~/.ssh/chave, usuario@servidor"),
];

const FILE_FIELDS: &[Field] = &[f("texto", "Conteúdo (TOML)", Long, "só salva se o arquivo continuar válido")];

pub const KINDS: [Kind; 5] = [
    Kind { id: "grupos", label: "Grupos", help: "sub-abas de Sistemas", create: true, ordered: true, fields: GROUP_FIELDS },
    Kind { id: "sistemas", label: "Sistemas", help: "o que dá para iniciar, parar e observar", create: true, ordered: false, fields: SYSTEM_FIELDS },
    Kind { id: "abas", label: "Abas novas", help: "uma tela feita a partir de um comando", create: true, ordered: false, fields: TAB_FIELDS },
    Kind { id: "ssh", label: "SSH", help: "conexões da aba SSH", create: true, ordered: false, fields: SSH_FIELDS },
    Kind { id: "arquivos", label: "Arquivos", help: "WTF, Mr Smith, Daily e configurações, em texto", create: false, ordered: false, fields: FILE_FIELDS },
];

const FILES: [(&str, &str); 4] = [
    ("wtf.toml", "WTF (painéis)"),
    ("smith.toml", "Mr Smith"),
    ("daily.toml", "Daily"),
    ("settings.toml", "Configurações"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: String,
    pub label: String,
    pub sub: String,
}

pub fn kind(id: &str) -> anyhow::Result<&'static Kind> {
    KINDS.iter().find(|k| k.id == id).with_context(|| format!("tipo desconhecido: {id}"))
}

/// O esquema em JSON, para a GUI.
pub fn schema() -> Value {
    json!(KINDS.iter().map(|k| json!({
        "id": k.id, "label": k.label, "help": k.help, "create": k.create, "ordered": k.ordered,
        "fields": k.fields.iter().map(|f| json!({
            "key": f.key, "label": f.label, "kind": f.kind.name(), "help": f.help, "required": f.required,
            "options": match f.kind { Choice(o) => json!(o), _ => Value::Null },
        })).collect::<Vec<_>>(),
    })).collect::<Vec<_>>())
}

fn valid_name(name: &str) -> anyhow::Result<&str> {
    if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') {
        bail!("nome inválido: \"{name}\" (use letras, números, - e _)");
    }
    Ok(name)
}

fn read_doc(file: &Path) -> anyhow::Result<DocumentMut> {
    match std::fs::read_to_string(file) {
        // o erro do parser cita a linha do arquivo, que pode ter segredo: não repassa
        Ok(t) => t.parse().map_err(|_| anyhow::anyhow!("{} não é um TOML válido", file.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(DocumentMut::new()),
        Err(e) => Err(e).with_context(|| format!("lendo {}", file.display())),
    }
}

/// Grava ao lado e renomeia, guardando a versão anterior em `.bak`; um link continua sendo link.
fn write(file: &Path, text: &str) -> anyhow::Result<()> {
    let real = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    if let Some(dir) = real.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("criando {}", dir.display()))?;
    }
    if real.exists() {
        let _ = std::fs::copy(&real, real.with_extension("toml.bak"));
    }
    let tmp = real.with_extension("toml.tmp");
    std::fs::write(&tmp, text).with_context(|| format!("gravando {}", tmp.display()))?;
    std::fs::rename(&tmp, &real).with_context(|| format!("gravando {}", real.display()))
}

fn subdirs(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.starts_with('.'))
        .collect();
    out.sort();
    out
}

fn projects_dir(home: &Path) -> PathBuf {
    paths::conf_file(home, "projects")
}

fn services_file(home: &Path, project: &str) -> PathBuf {
    projects_dir(home).join(project).join("services.toml")
}

/// Manifestos de abas: `(id, caminho)`; o id é `arquivo` ou `projeto/arquivo`, sem a extensão.
pub fn tab_files(home: &Path) -> Vec<(String, PathBuf)> {
    let mut dirs = vec![(String::new(), paths::conf_file(home, "tabs"))];
    for p in subdirs(&projects_dir(home)) {
        let dir = projects_dir(home).join(&p).join("tabs");
        dirs.push((p, dir));
    }
    let mut out = Vec::new();
    for (project, dir) in dirs {
        let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "toml"))
            .collect();
        files.sort();
        for file in files {
            let stem = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let id = if project.is_empty() { stem } else { format!("{project}/{stem}") };
            out.push((id, file));
        }
    }
    out
}

fn str_of<'a>(t: &'a Table, key: &str) -> &'a str {
    t.get(key).and_then(Item::as_str).unwrap_or("")
}

fn groups_doc(home: &Path) -> anyhow::Result<DocumentMut> {
    let file = crate::groups::path(home);
    let mut doc = read_doc(&file)?;
    // sem arquivo: começa pelos grupos que já aparecem na tela
    if doc.get("grupo").and_then(Item::as_array_of_tables).is_none_or(|a| a.is_empty()) {
        let mut list = ArrayOfTables::new();
        for g in crate::groups::Groups::default().list() {
            let mut t = Table::new();
            t["nome"] = value(g.nome.as_str());
            t["sistemas"] = value(g.sistemas.iter().map(String::as_str).collect::<Array>());
            if g.confirmar {
                t["confirmar"] = value(true);
            }
            list.push(t);
        }
        doc["grupo"] = Item::ArrayOfTables(list);
    }
    Ok(doc)
}

fn group_tables(doc: &DocumentMut) -> Vec<Table> {
    doc.get("grupo").and_then(Item::as_array_of_tables).map(|a| a.iter().cloned().collect()).unwrap_or_default()
}

fn save_groups(home: &Path, mut doc: DocumentMut, mut tables: Vec<Table>) -> anyhow::Result<()> {
    // o toml_edit escreve na ordem das posições originais: renumera para a ordem nova valer
    for (i, t) in tables.iter_mut().enumerate() {
        t.set_position(Some(i as isize));
    }
    doc["grupo"] = Item::ArrayOfTables(tables.into_iter().collect());
    let text = doc.to_string();
    crate::groups::Groups::parse(&text).map_err(|_| anyhow::anyhow!("grupos inválidos"))?;
    write(&crate::groups::path(home), &text)
}

pub fn list(home: &Path, kind_id: &str) -> anyhow::Result<Vec<Entry>> {
    let entry = |id: String, label: &str, sub: String| Entry {
        label: if label.is_empty() { id.clone() } else { label.to_string() },
        id,
        sub,
    };
    Ok(match kind(kind_id)?.id {
        "grupos" => group_tables(&groups_doc(home)?)
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let members = t.get("sistemas").and_then(Item::as_array);
                let sub = members.map(|a| a.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(", "));
                entry(i.to_string(), str_of(t, "nome"), sub.unwrap_or_default())
            })
            .collect(),
        "sistemas" => {
            let mut out = Vec::new();
            for project in subdirs(&projects_dir(home)) {
                let Ok(doc) = read_doc(&services_file(home, &project)) else {
                    out.push(entry(format!("{project}/?"), &project, "services.toml com erro".into()));
                    continue;
                };
                for (id, item) in doc.iter() {
                    if let Some(t) = item.as_table() {
                        let full = format!("{project}/{id}");
                        out.push(entry(full.clone(), str_of(t, "name"), full));
                    }
                }
            }
            out
        }
        "abas" => tab_files(home)
            .into_iter()
            .map(|(id, file)| {
                let name = read_doc(&file).ok().map(|d| str_of(d.as_table(), "name").to_string());
                entry(id.clone(), &name.unwrap_or_default(), id)
            })
            .collect(),
        "ssh" => read_doc(&crate::ssh_tab::config_path(home))?
            .iter()
            .filter_map(|(id, item)| {
                let t = item.as_table()?;
                Some(entry(id.to_string(), str_of(t, "name"), str_of(t, "description").to_string()))
            })
            .collect(),
        _ => FILES.iter().map(|(file, label)| entry(file.to_string(), label, file.to_string())).collect(),
    })
}

fn to_json(item: &Item) -> Value {
    match item {
        Item::Value(v) => {
            if let Some(s) = v.as_str() {
                json!(s)
            } else if let Some(b) = v.as_bool() {
                json!(b)
            } else if let Some(n) = v.as_integer() {
                json!(n)
            } else if let Some(a) = v.as_array() {
                Value::Array(
                    a.iter()
                        .map(|x| x.as_str().map_or_else(|| json!(x.to_string().trim()), |s| json!(s)))
                        .collect(),
                )
            } else {
                Value::Null
            }
        }
        _ => Value::Null,
    }
}

fn values_of(t: &Table, fields: &[Field]) -> Map<String, Value> {
    fields
        .iter()
        .filter_map(|f| Some((f.key.to_string(), to_json(t.get(f.key)?))))
        .collect()
}

fn action_line(t: &dyn toml_edit::TableLike) -> String {
    let s = |k: &str| t.get(k).and_then(Item::as_str).unwrap_or("").to_string();
    let ask = if t.get("confirm").and_then(Item::as_bool).unwrap_or(false) { "?" } else { "" };
    format!("{} | {}{ask} | {}", s("key"), s("label"), s("run"))
}

fn action_lines(doc: &DocumentMut) -> Vec<String> {
    match doc.get("actions") {
        Some(Item::ArrayOfTables(a)) => a.iter().map(|t| action_line(t)).collect(),
        Some(Item::Value(v)) => v
            .as_array()
            .map(|a| a.iter().filter_map(|x| x.as_inline_table()).map(|t| action_line(t)).collect())
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// Valores de um item; `id` vazio = item novo.
pub fn get(home: &Path, kind_id: &str, id: &str) -> anyhow::Result<Map<String, Value>> {
    let k = kind(kind_id)?;
    if id.is_empty() {
        return Ok(Map::new());
    }
    let missing = || anyhow::anyhow!("item não encontrado: {id}");
    Ok(match k.id {
        "grupos" => {
            let i: usize = id.parse().map_err(|_| missing())?;
            values_of(group_tables(&groups_doc(home)?).get(i).ok_or_else(missing)?, k.fields)
        }
        "sistemas" => {
            let (project, system) = id.split_once('/').ok_or_else(missing)?;
            let doc = read_doc(&services_file(home, valid_name(project)?))?;
            let t = doc.get(system).and_then(Item::as_table).ok_or_else(missing)?;
            let mut out = values_of(t, k.fields);
            out.insert("projeto".into(), json!(project));
            out.insert("id".into(), json!(system));
            out
        }
        "abas" => {
            let (_, file) = tab_files(home).into_iter().find(|t| t.0 == id).ok_or_else(missing)?;
            let doc = read_doc(&file)?;
            let mut out = values_of(doc.as_table(), k.fields);
            out.insert("actions".into(), json!(action_lines(&doc)));
            out
        }
        "ssh" => {
            let doc = read_doc(&crate::ssh_tab::config_path(home))?;
            let t = doc.get(id).and_then(Item::as_table).ok_or_else(missing)?;
            let mut out = values_of(t, k.fields);
            out.insert("id".into(), json!(id));
            out
        }
        _ => {
            let file = FILES.iter().find(|f| f.0 == id).ok_or_else(missing)?.0;
            let text = std::fs::read_to_string(paths::conf_file(home, file)).unwrap_or_default();
            Map::from_iter([("texto".to_string(), json!(text))])
        }
    })
}

fn text_of(values: &Map<String, Value>, key: &str) -> String {
    values.get(key).and_then(Value::as_str).unwrap_or("").trim().to_string()
}

fn lines_of(v: &Value) -> Vec<String> {
    let raw: Vec<String> = match v {
        Value::Array(a) => a.iter().map(|x| x.as_str().map_or_else(|| x.to_string(), String::from)).collect(),
        Value::String(s) => s.lines().map(String::from).collect(),
        _ => Vec::new(),
    };
    raw.into_iter().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect()
}

/// Escreve os campos na tabela; vazio/desligado remove a chave. `skip` são os que viram nome de tabela ou de arquivo.
fn apply(t: &mut Table, fields: &[Field], values: &Map<String, Value>, skip: &[&str]) -> anyhow::Result<()> {
    for f in fields {
        if skip.contains(&f.key) {
            continue;
        }
        let v = values.get(f.key).unwrap_or(&Value::Null);
        let new: Option<Item> = match f.kind {
            Text | Long | Choice(_) => {
                let s = v.as_str().unwrap_or("");
                if let Choice(options) = f.kind
                    && !s.is_empty()
                    && !options.contains(&s)
                {
                    bail!("{}: escolha {}", f.label, options.join(", "));
                }
                (!s.trim().is_empty()).then(|| value(s.trim_end()))
            }
            Bool => v.as_bool().unwrap_or(false).then(|| value(true)),
            Number => {
                let s = v.as_str().map_or_else(|| if v.is_null() { String::new() } else { v.to_string() }, String::from);
                if s.trim().is_empty() {
                    None
                } else {
                    let n: u32 = s.trim().parse().with_context(|| format!("{}: número inválido", f.label))?;
                    Some(value(i64::from(n)))
                }
            }
            List => {
                let lines = lines_of(v);
                (!lines.is_empty()).then(|| value(lines.iter().map(String::as_str).collect::<Array>()))
            }
            Numbers => {
                let mut a = Array::new();
                for l in lines_of(v) {
                    let n: u16 = l.parse().with_context(|| format!("{}: \"{l}\" não é uma porta", f.label))?;
                    a.push(i64::from(n));
                }
                (!a.is_empty()).then(|| value(a))
            }
        };
        if f.required && new.is_none() {
            bail!("preencha: {}", f.label);
        }
        match new {
            // igual ao que já está: não reescreve (mantém aspas e comentários do arquivo)
            Some(new) if t.get(f.key).map(to_json) != Some(to_json(&new)) => {
                t[f.key] = new;
            }
            Some(_) => {}
            None => {
                t.remove(f.key);
            }
        }
    }
    Ok(())
}

fn actions_of(values: &Map<String, Value>) -> anyhow::Result<ArrayOfTables> {
    let mut out = ArrayOfTables::new();
    for line in lines_of(values.get("actions").unwrap_or(&Value::Null)) {
        let mut parts = line.splitn(3, '|').map(str::trim);
        let (Some(key), Some(label), Some(run)) = (parts.next(), parts.next(), parts.next()) else {
            bail!("ação precisa ser: tecla | rótulo | comando");
        };
        if key.chars().count() != 1 || run.is_empty() {
            bail!("ação \"{label}\": a tecla é um caractere só e o comando não pode ser vazio");
        }
        let mut t = Table::new();
        t["key"] = value(key);
        t["label"] = value(label.trim_end_matches('?'));
        t["run"] = value(run);
        if label.ends_with('?') {
            t["confirm"] = value(true);
        }
        out.push(t);
    }
    Ok(out)
}

fn slug(text: &str) -> String {
    let s: String = text
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let s = s.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    if s.is_empty() { "aba".into() } else { s }
}

/// Cria (`id` vazio) ou altera um item; devolve o id novo.
pub fn save(home: &Path, kind_id: &str, id: &str, values: &Map<String, Value>) -> anyhow::Result<String> {
    let k = kind(kind_id)?;
    match k.id {
        "grupos" => {
            let doc = groups_doc(home)?;
            let mut tables = group_tables(&doc);
            let i = if id.is_empty() {
                tables.push(Table::new());
                tables.len() - 1
            } else {
                id.parse().ok().filter(|i| *i < tables.len()).context("grupo não encontrado")?
            };
            apply(&mut tables[i], k.fields, values, &[])?;
            save_groups(home, doc, tables)?;
            Ok(i.to_string())
        }
        "sistemas" => {
            let (project, system) = (text_of(values, "projeto"), text_of(values, "id"));
            let (project, system) = (valid_name(&project)?, valid_name(&system)?);
            let new_id = format!("{project}/{system}");
            let old = id.split_once('/');
            let file = services_file(home, project);
            let mut doc = read_doc(&file)?;
            if id != new_id && doc.contains_key(system) {
                bail!("já existe um sistema {new_id}");
            }
            // parte da tabela antiga, para não perder campos que o editor não conhece
            let mut table = match old {
                Some((p, s)) => read_doc(&services_file(home, valid_name(p)?))?
                    .get(s)
                    .and_then(Item::as_table)
                    .cloned()
                    .context("sistema não encontrado")?,
                None => Table::new(),
            };
            apply(&mut table, k.fields, values, &["projeto", "id"])?;
            match old {
                Some((p, s)) if p == project && s != system => {
                    doc.remove(s);
                }
                _ => {}
            }
            table.set_implicit(false);
            doc[system] = Item::Table(table);
            let text = doc.to_string();
            check_services(&text)?;
            write(&file, &text)?;
            if let Some((p, _)) = old
                && p != project
            {
                delete(home, "sistemas", id)?;
            }
            Ok(new_id)
        }
        "abas" => {
            let existing = tab_files(home).into_iter().find(|t| t.0 == id);
            let (new_id, file) = match existing {
                Some(found) => found,
                None if id.is_empty() => {
                    let stem = slug(&text_of(values, "name"));
                    let file = paths::conf_file(home, "tabs").join(format!("{stem}.toml"));
                    if file.exists() {
                        bail!("já existe uma aba {stem}");
                    }
                    (stem, file)
                }
                None => bail!("aba não encontrada"),
            };
            let mut doc = read_doc(&file)?;
            apply(doc.as_table_mut(), k.fields, values, &["actions"])?;
            let actions = actions_of(values)?;
            if action_lines(&doc) != lines_of(values.get("actions").unwrap_or(&Value::Null)) {
                doc.remove("actions");
                if !actions.is_empty() {
                    doc["actions"] = Item::ArrayOfTables(actions);
                }
            }
            let text = doc.to_string();
            dynamic::Manifest::parse(&text).map_err(|e| anyhow::anyhow!("aba inválida: {e}"))?;
            write(&file, &text)?;
            Ok(new_id)
        }
        "ssh" => {
            let new_id = text_of(values, "id");
            let new_id = valid_name(&new_id)?.to_string();
            let file = crate::ssh_tab::config_path(home);
            let mut doc = read_doc(&file)?;
            if id != new_id && doc.contains_key(&new_id) {
                bail!("já existe a conexão {new_id}");
            }
            let mut table = doc.get(id).and_then(Item::as_table).cloned().unwrap_or_default();
            apply(&mut table, k.fields, values, &["id"])?;
            if !id.is_empty() && id != new_id {
                doc.remove(id);
            }
            table.set_implicit(false);
            doc[&new_id] = Item::Table(table);
            let text = doc.to_string();
            crate::ssh_tab::parse(&text, home).map_err(|e| anyhow::anyhow!(e))?;
            write(&file, &text)?;
            Ok(new_id)
        }
        _ => {
            let name = FILES.iter().find(|f| f.0 == id).context("arquivo não editável")?.0;
            let mut text = values.get("texto").and_then(Value::as_str).unwrap_or("").to_string();
            if !text.ends_with('\n') {
                text.push('\n');
            }
            check_file(home, name, &text)?;
            write(&paths::conf_file(home, name), &text)?;
            Ok(name.to_string())
        }
    }
}

fn check_services(text: &str) -> anyhow::Result<()> {
    let dir = std::env::temp_dir().join(format!("regolith-check-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let file = dir.join("services.toml");
    std::fs::write(&file, text)?;
    let result = services::load_project("check", &file, &dir, &dir);
    let _ = std::fs::remove_dir_all(&dir);
    result.map(drop).map_err(|_| anyhow::anyhow!("o registro de sistemas ficaria inválido"))
}

fn check_file(home: &Path, name: &str, text: &str) -> anyhow::Result<()> {
    text.parse::<DocumentMut>()
        .map_err(|e| anyhow::anyhow!("TOML inválido: {}", e.message()))?;
    let bad = |what: String| anyhow::anyhow!("{name} inválido: {what}");
    match name {
        "wtf.toml" | "smith.toml" => crate::home_cfg::parse(text).map(drop).map_err(|e| bad(e.to_string())),
        "daily.toml" => crate::daily_src::parse_config(text, home).map(drop).map_err(bad),
        _ => toml::from_str::<crate::settings::Settings>(text).map(drop).map_err(|e| bad(e.message().into())),
    }
}

pub fn delete(home: &Path, kind_id: &str, id: &str) -> anyhow::Result<()> {
    let k = kind(kind_id)?;
    if !k.create {
        bail!("este arquivo não se apaga por aqui");
    }
    match k.id {
        "grupos" => {
            let doc = groups_doc(home)?;
            let mut tables = group_tables(&doc);
            let i: usize = id.parse().ok().filter(|i| *i < tables.len()).context("grupo não encontrado")?;
            if tables.len() == 1 {
                bail!("precisa sobrar um grupo");
            }
            tables.remove(i);
            save_groups(home, doc, tables)
        }
        "sistemas" => {
            let (project, system) = id.split_once('/').context("sistema não encontrado")?;
            let file = services_file(home, valid_name(project)?);
            let mut doc = read_doc(&file)?;
            doc.remove(system).context("sistema não encontrado")?;
            write(&file, &doc.to_string())
        }
        "abas" => {
            let (_, file) = tab_files(home).into_iter().find(|t| t.0 == id).context("aba não encontrada")?;
            // vira .bak: dá para recuperar
            std::fs::rename(&file, file.with_extension("toml.bak")).context("apagando a aba")
        }
        _ => {
            let file = crate::ssh_tab::config_path(home);
            let mut doc = read_doc(&file)?;
            doc.remove(id).context("conexão não encontrada")?;
            write(&file, &doc.to_string())
        }
    }
}

/// Move um grupo `delta` posições.
pub fn reorder(home: &Path, kind_id: &str, id: &str, delta: isize) -> anyhow::Result<String> {
    if !kind(kind_id)?.ordered {
        bail!("a ordem não muda aqui");
    }
    let doc = groups_doc(home)?;
    let mut tables = group_tables(&doc);
    let i: usize = id.parse().ok().filter(|i| *i < tables.len()).context("grupo não encontrado")?;
    let to = i.saturating_add_signed(delta).min(tables.len() - 1);
    let item = tables.remove(i);
    tables.insert(to, item);
    save_groups(home, doc, tables)?;
    Ok(to.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("regolith-confedit-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join(".config/regolith/configuracoes")).unwrap();
        d
    }

    fn map(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn groups_start_from_the_default_and_can_be_added_moved_and_removed() {
        let home = tmp("grupos");
        assert_eq!(list(&home, "grupos").unwrap().len(), 2);
        let id = save(&home, "grupos", "", &map(json!({"nome": "Clientes", "sistemas": ["acme"]}))).unwrap();
        assert_eq!(id, "2");
        reorder(&home, "grupos", &id, -2).unwrap();
        assert_eq!(crate::groups::Groups::load(&home).label(0), "Clientes");
        delete(&home, "grupos", "0").unwrap();
        assert_eq!(crate::groups::Groups::load(&home).label(0), "Produção");
    }

    #[test]
    fn a_system_keeps_comments_and_unknown_fields_when_edited_and_renamed() {
        let home = tmp("sistemas");
        let id = save(&home, "sistemas", "", &map(json!({"projeto": "loja", "id": "web", "ports": ["80"]}))).unwrap();
        let file = services_file(&home, "loja");
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, format!("# nota\n{text}extra = 1\n")).unwrap();
        let mut v = get(&home, "sistemas", &id).unwrap();
        v.insert("id".into(), json!("site"));
        v.insert("name".into(), json!("Site"));
        assert_eq!(save(&home, "sistemas", &id, &v).unwrap(), "loja/site");
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("extra = 1") && text.contains("[site]") && !text.contains("[web]"));
        assert!(save(&home, "sistemas", "", &map(json!({"projeto": "../x", "id": "a"}))).is_err());
        assert!(save(&home, "sistemas", "", &map(json!({"projeto": "loja", "id": "b", "ports": ["x"]}))).is_err());
    }

    #[test]
    fn a_tab_with_actions_round_trips() {
        let home = tmp("abas");
        let values = map(json!({"name": "Meus Pods", "source": "ls", "actions": ["a | Apagar? | rm x | cat"]}));
        let id = save(&home, "abas", "", &values).unwrap();
        assert_eq!(id, "meus-pods");
        assert_eq!(get(&home, "abas", &id).unwrap()["actions"], json!(["a | Apagar? | rm x | cat"]));
        delete(&home, "abas", &id).unwrap();
        assert!(list(&home, "abas").unwrap().is_empty());
    }

    #[test]
    fn invalid_text_is_not_written() {
        let home = tmp("arquivos");
        assert!(save(&home, "arquivos", "settings.toml", &map(json!({"texto": "a = ["}))).is_err());
        assert!(save(&home, "arquivos", "bots.toml", &map(json!({"texto": ""}))).is_err());
        assert!(!paths::conf_file(&home, "settings.toml").exists());
    }
}
