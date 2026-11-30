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
    /// Um dos modos do `grupos.toml`.
    Mode,
    /// Um dos grupos cadastrados.
    GroupName,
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
            FieldKind::Mode => "choice",
            FieldKind::GroupName => "choice",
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
    Field {
        key,
        label,
        kind,
        help,
        required: false,
    }
}

const fn req(key: &'static str, label: &'static str, kind: FieldKind, help: &'static str) -> Field {
    Field {
        key,
        label,
        kind,
        help,
        required: true,
    }
}

use FieldKind::{Bool, Choice, GroupName, List, Long, Mode, Number, Numbers, Text};

const PRODUCT_FIELDS: &[Field] = &[req(
    "nome",
    "Nome",
    Text,
    "o produto ou cliente, ex.: acme; renomear leva os sistemas junto",
)];

const MODE_FIELDS: &[Field] = &[
    req("nome", "Nome", Text, "ex.: Local, Produção, Homologação"),
    f(
        "sistemas",
        "Entram sozinhos neste modo",
        List,
        "um por linha: projeto, projeto/sistema, *-prod ou * (o resto)",
    ),
    f(
        "confirmar",
        "Confirmar antes de iniciar/parar",
        Bool,
        "vale no painel mini",
    ),
];

const SYSTEM_FIELDS: &[Field] = &[
    req("grupo", "Grupo", GroupName, "cadastrado na aba Grupos"),
    req("modo", "Modo", Mode, "Local, Produção... (aba Modos)"),
    req(
        "id",
        "Identificador",
        Text,
        "único no grupo e no modo; só letras, números, - e _",
    ),
    f("name", "Nome", Text, "como aparece na lista"),
    f("description", "Descrição", Text, ""),
    f("url", "Endereço", Text, "o botão Abrir usa"),
    f(
        "ports",
        "Portas",
        Numbers,
        "uma por linha; todas abertas = no ar",
    ),
    f(
        "cwd",
        "Pasta",
        Text,
        "onde os comandos rodam, ex.: ~/repo/app",
    ),
    f("pre", "Antes de iniciar", List, "um comando por linha"),
    f(
        "start",
        "Comando de iniciar",
        Long,
        "processo que fica rodando",
    ),
    f("stop", "Comandos de parar", List, "um comando por linha"),
    f(
        "check",
        "Comando de verificação",
        Long,
        "saiu 0 = no ar, 255 = inalcançável",
    ),
    f(
        "read_only",
        "Só observar",
        Bool,
        "sem botão de iniciar/parar",
    ),
    f("db", "Banco (alias do pgcli)", Text, ""),
    f("only_on", "Só nesta máquina", Text, "nome do computador"),
];

const TAB_FIELDS: &[Field] = &[
    req("name", "Nome da aba", Text, ""),
    req(
        "source",
        "Comando que traz os dados",
        Long,
        "o que ele imprimir vira a tela",
    ),
    f("description", "Descrição", Text, ""),
    f(
        "format",
        "Formato da saída",
        Choice(&["lines", "tsv", "json"]),
        "linhas, colunas separadas por tab ou JSON",
    ),
    f("view", "Exibição", Choice(&["list", "table", "text"]), ""),
    f("columns", "Colunas", List, "uma por linha"),
    f(
        "refresh",
        "Atualizar a cada (segundos)",
        Number,
        "0 = só manual",
    ),
    f("cwd", "Pasta", Text, ""),
    f(
        "actions",
        "Ações",
        List,
        "uma por linha: tecla | rótulo | comando (rótulo terminando em ? pede confirmação)",
    ),
    f(
        "output",
        "Comando da saída",
        Text,
        "imprime o log da linha escolhida (usa $FIELD_..., como as ações)",
    ),
];

const SSH_FIELDS: &[Field] = &[
    req("id", "Identificador", Text, "só letras, números, - e _"),
    f("name", "Nome", Text, ""),
    f("description", "Descrição", Text, ""),
    req(
        "args",
        "Argumentos do ssh",
        List,
        "um por linha, ex.: -i, ~/.ssh/chave, usuario@servidor",
    ),
];

const SHORTCUT_FIELDS: &[Field] = &[
    req("id", "Identificador", Text, "só letras, números, - e _"),
    f("nome", "Nome", Text, "como aparece na opção do microfone"),
    req(
        "falar",
        "Como falar",
        List,
        "uma frase por linha; o que vier depois dela vira o texto",
    ),
    req(
        "tipo",
        "O que faz",
        Choice(&crate::brain::ACTIONS),
        "nota, link, programa ou comando",
    ),
    f(
        "alvo",
        "Alvo",
        Long,
        "o link ({texto} vale), o programa ou o comando ($TEXTO); nota não usa",
    ),
    f(
        "confirmar",
        "Pedir confirmação",
        Bool,
        "comando sempre pede",
    ),
];

const FILE_FIELDS: &[Field] = &[f(
    "texto",
    "Conteúdo (TOML)",
    Long,
    "só salva se o arquivo continuar válido",
)];

pub const KINDS: [Kind; 9] = [
    Kind {
        id: "grupos",
        label: "Grupos",
        help: "os produtos ou clientes que juntam sistemas",
        create: true,
        ordered: true,
        fields: PRODUCT_FIELDS,
    },
    Kind {
        id: "modos",
        label: "Modos",
        help: "Local, Produção...: as sub-abas de Sistemas",
        create: true,
        ordered: true,
        fields: MODE_FIELDS,
    },
    Kind {
        id: "sistemas",
        label: "Sistemas",
        help: "o que dá para iniciar, parar e observar",
        create: true,
        ordered: false,
        fields: SYSTEM_FIELDS,
    },
    Kind {
        id: "abas",
        label: "Abas novas",
        help: "uma tela feita a partir de um comando",
        create: true,
        ordered: false,
        fields: TAB_FIELDS,
    },
    Kind {
        id: "ssh",
        label: "SSH",
        help: "conexões da aba SSH",
        create: true,
        ordered: false,
        fields: SSH_FIELDS,
    },
    Kind {
        id: "atalhos",
        label: "Atalhos",
        help: "o que o microfone do Mega Brain sabe fazer",
        create: true,
        ordered: false,
        fields: SHORTCUT_FIELDS,
    },
    Kind {
        id: "voz",
        label: "Voz",
        help: "voz das respostas, ditado e microfone dos mods do Claude",
        create: false,
        ordered: false,
        fields: crate::voz_conf::SETTINGS_FIELDS,
    },
    Kind {
        id: "palavras",
        label: "Palavras",
        help: "o que falar para apagar, mover, pontuar e organizar",
        create: false,
        ordered: false,
        fields: crate::voz_conf::WORDS_FIELDS,
    },
    Kind {
        id: "arquivos",
        label: "Arquivos",
        help: "WTF, Mr Smith, Daily e configurações, em texto",
        create: false,
        ordered: false,
        fields: FILE_FIELDS,
    },
];

const FILES: [(&str, &str); 5] = [
    ("prospeccao.toml", "Prospecção (estado e cidade iniciais)"),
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
    /// Onde o item fica na lista: grupo e modo (só sistemas; vazio nos outros).
    pub group: String,
    pub mode: String,
}

pub fn kind(id: &str) -> anyhow::Result<&'static Kind> {
    KINDS
        .iter()
        .find(|k| k.id == id)
        .with_context(|| format!("tipo desconhecido: {id}"))
}

/// Opções de um campo agora (modos e grupos vêm dos arquivos).
pub fn options(home: &Path, kind: FieldKind) -> Vec<String> {
    match kind {
        Choice(o) => o.iter().map(|s| s.to_string()).collect(),
        Mode => crate::groups::Groups::load(home)
            .list()
            .iter()
            .map(|g| g.nome.clone())
            .collect(),
        GroupName => product_names(home),
        _ => Vec::new(),
    }
}

/// O esquema em JSON, para a GUI.
/// Em que bloco do formulário o campo aparece (só a GUI divide em cartões).
pub fn section(kind: &str, key: &str) -> &'static str {
    match (kind, key) {
        ("sistemas", "grupo" | "modo" | "id" | "name" | "description") => "Identificação",
        ("sistemas", "url" | "ports" | "check" | "read_only" | "db" | "only_on") => {
            "Acesso e estado"
        }
        ("sistemas", _) => "Execução",
        _ => "",
    }
}

pub fn schema(home: &Path) -> Value {
    json!(KINDS.iter().map(|k| json!({
        "id": k.id, "label": k.label, "help": k.help, "create": k.create, "ordered": k.ordered,
        "fields": k.fields.iter().map(|f| json!({
            "key": f.key, "label": f.label, "kind": f.kind.name(), "help": f.help, "required": f.required,
            "options": options(home, f.kind),
            "section": section(k.id, f.key),
        })).collect::<Vec<_>>(),
    })).collect::<Vec<_>>())
}

/// Grupo e modo de um sistema: o que está escrito nele ou o que a pasta e os padrões dizem.
fn placement(
    groups: &crate::groups::Groups,
    project: &str,
    id: &str,
    t: &Table,
) -> (String, String) {
    let own = |key: &str| Some(str_of(t, key)).filter(|v| !v.is_empty());
    let group = own("grupo").unwrap_or_else(|| services::default_group(project));
    let mode = groups.label(groups.of_mode(project, id, own("modo")));
    (group.to_string(), mode.to_string())
}

/// Todos os sistemas, ordenados por grupo, modo e nome.
fn systems(home: &Path) -> Vec<Entry> {
    let groups = crate::groups::Groups::load(home);
    let mut out = Vec::new();
    for project in subdirs(&projects_dir(home)) {
        let Ok(doc) = read_doc(&services_file(home, &project)) else {
            out.push(Entry {
                id: format!("{project}/?"),
                label: project.clone(),
                sub: "services.toml com erro".into(),
                group: services::default_group(&project).into(),
                mode: String::new(),
            });
            continue;
        };
        for (id, item) in doc.iter() {
            if let Some(t) = item.as_table() {
                let full = format!("{project}/{id}");
                let (group, mode) = placement(&groups, &project, id, t);
                let name = str_of(t, "name");
                let label = if name.is_empty() {
                    id.to_string()
                } else {
                    name.to_string()
                };
                out.push(Entry {
                    label,
                    sub: id.to_string(),
                    id: full,
                    group,
                    mode,
                });
            }
        }
    }
    let order = |m: &str| groups.list().iter().position(|g| g.nome == m);
    let products = crate::products::registered(home);
    let at = |g: &str| {
        products
            .iter()
            .position(|p| p == g)
            .unwrap_or(products.len())
    };
    out.sort_by(|a, b| {
        (at(&a.group), &a.group, order(&a.mode)).cmp(&(at(&b.group), &b.group, order(&b.mode)))
    });
    out
}

/// Pasta de um sistema novo: a que já guarda esse grupo e modo; senão `grupo` ou `grupo-modo`.
fn project_for(home: &Path, group: &str, mode: &str) -> String {
    let found = systems(home)
        .into_iter()
        .find(|e| e.group == group && e.mode == mode)
        .and_then(|e| e.id.split_once('/').map(|(p, _)| p.to_string()));
    found.unwrap_or_else(|| {
        let groups = crate::groups::Groups::load(home);
        let base = slug(group);
        if mode == groups.label(groups.rest()) {
            base
        } else if mode == "Produção" {
            format!("{base}-prod")
        } else {
            format!("{base}-{}", slug(mode))
        }
    })
}

fn valid_name(name: &str) -> anyhow::Result<&str> {
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
    {
        bail!("nome inválido: \"{name}\" (use letras, números, - e _)");
    }
    Ok(name)
}

fn read_doc(file: &Path) -> anyhow::Result<DocumentMut> {
    match std::fs::read_to_string(file) {
        // o erro do parser cita a linha do arquivo, que pode ter segredo: não repassa
        Ok(t) => t
            .parse()
            .map_err(|_| anyhow::anyhow!("{} não é um TOML válido", file.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(DocumentMut::new()),
        Err(e) => Err(e).with_context(|| format!("lendo {}", file.display())),
    }
}

/// Grava ao lado e renomeia, guardando a versão anterior em `.bak`; um link continua sendo link.
pub(crate) fn write(file: &Path, text: &str) -> anyhow::Result<()> {
    let real = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    if let Some(dir) = real.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("criando {}", dir.display()))?;
    }
    let ext = real
        .extension()
        .map_or("toml".into(), |e| e.to_string_lossy());
    if real.exists() {
        let _ = std::fs::copy(&real, real.with_extension(format!("{ext}.bak")));
    }
    let tmp = real.with_extension(format!("{ext}.tmp"));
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
            let stem = file
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let id = if project.is_empty() {
                stem
            } else {
                format!("{project}/{stem}")
            };
            out.push((id, file));
        }
    }
    out
}

fn str_of<'a>(t: &'a Table, key: &str) -> &'a str {
    t.get(key).and_then(Item::as_str).unwrap_or("")
}

/// Cadastrados e, depois, os que só aparecem em algum sistema.
fn product_names(home: &Path) -> Vec<String> {
    let mut names = crate::products::registered(home);
    let mut used: Vec<String> = systems(home).into_iter().map(|e| e.group).collect();
    used.sort();
    for g in used {
        if !g.is_empty() && !names.contains(&g) {
            names.push(g);
        }
    }
    names
}

/// Grava o cadastro com os nomes nesta ordem, mantendo o que cada entrada já tinha.
fn save_products(home: &Path, names: &[String]) -> anyhow::Result<()> {
    let file = crate::products::path(home);
    let mut doc = read_doc(&file)?;
    let old: Vec<Table> = doc
        .get("grupo")
        .and_then(Item::as_array_of_tables)
        .map(|a| a.iter().cloned().collect())
        .unwrap_or_default();
    let mut list = ArrayOfTables::new();
    for (i, name) in names.iter().enumerate() {
        let mut t = old
            .iter()
            .find(|t| str_of(t, "nome") == name)
            .cloned()
            .unwrap_or_default();
        t["nome"] = value(name.as_str());
        t.set_position(Some(i as isize));
        list.push(t);
    }
    doc["grupo"] = Item::ArrayOfTables(list);
    write(&file, &doc.to_string())
}

/// Passa os sistemas do grupo `from` para `to`.
fn move_systems(home: &Path, from: &str, to: &str) -> anyhow::Result<()> {
    for system in systems(home).into_iter().filter(|e| e.group == from) {
        let Some((project, id)) = system.id.split_once('/') else {
            continue;
        };
        let file = services_file(home, project);
        let mut doc = read_doc(&file)?;
        let Some(t) = doc.get_mut(id).and_then(Item::as_table_mut) else {
            continue;
        };
        if to == services::default_group(project) {
            t.remove("grupo");
        } else {
            t["grupo"] = value(to);
        }
        write(&file, &doc.to_string())?;
    }
    Ok(())
}

fn modes_doc(home: &Path) -> anyhow::Result<DocumentMut> {
    let file = crate::groups::path(home);
    let mut doc = read_doc(&file)?;
    // sem arquivo: começa pelos grupos que já aparecem na tela
    if doc
        .get("modo")
        .and_then(Item::as_array_of_tables)
        .is_none_or(|a| a.is_empty())
    {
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
        doc["modo"] = Item::ArrayOfTables(list);
    }
    Ok(doc)
}

fn mode_tables(doc: &DocumentMut) -> Vec<Table> {
    doc.get("modo")
        .and_then(Item::as_array_of_tables)
        .map(|a| a.iter().cloned().collect())
        .unwrap_or_default()
}

fn save_modes(home: &Path, mut doc: DocumentMut, mut tables: Vec<Table>) -> anyhow::Result<()> {
    // o toml_edit escreve na ordem das posições originais: renumera para a ordem nova valer
    for (i, t) in tables.iter_mut().enumerate() {
        t.set_position(Some(i as isize));
    }
    doc["modo"] = Item::ArrayOfTables(tables.into_iter().collect());
    let text = doc.to_string();
    crate::groups::Groups::parse(&text).map_err(|_| anyhow::anyhow!("modos inválidos"))?;
    write(&crate::groups::path(home), &text)
}

pub fn list(home: &Path, kind_id: &str) -> anyhow::Result<Vec<Entry>> {
    let entry = |id: String, label: &str, sub: String| Entry {
        label: if label.is_empty() {
            id.clone()
        } else {
            label.to_string()
        },
        id,
        sub,
        group: String::new(),
        mode: String::new(),
    };
    Ok(match kind(kind_id)?.id {
        k @ ("voz" | "palavras") => {
            let (id, label) = crate::voz_conf::item(k);
            vec![entry(id.into(), label, String::new())]
        }
        "grupos" => {
            let all = systems(home);
            product_names(home)
                .into_iter()
                .map(|name| {
                    let n = all.iter().filter(|e| e.group == name).count();
                    entry(name.clone(), &name, format!("{n} sistema(s)"))
                })
                .collect()
        }
        "modos" => mode_tables(&modes_doc(home)?)
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let members = t.get("sistemas").and_then(Item::as_array);
                let sub = members.map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                });
                entry(i.to_string(), str_of(t, "nome"), sub.unwrap_or_default())
            })
            .collect(),
        "sistemas" => systems(home),
        "abas" => tab_files(home)
            .into_iter()
            .map(|(id, file)| {
                let name = read_doc(&file)
                    .ok()
                    .map(|d| str_of(d.as_table(), "name").to_string());
                entry(id.clone(), &name.unwrap_or_default(), id)
            })
            .collect(),
        "atalhos" => shortcuts_doc(home)?
            .iter()
            .filter_map(|(id, item)| {
                let t = item.as_table()?;
                Some(entry(
                    id.to_string(),
                    str_of(t, "nome"),
                    str_of(t, "tipo").to_string(),
                ))
            })
            .collect(),
        "ssh" => read_doc(&crate::ssh_tab::config_path(home))?
            .iter()
            .filter_map(|(id, item)| {
                let t = item.as_table()?;
                Some(entry(
                    id.to_string(),
                    str_of(t, "name"),
                    str_of(t, "description").to_string(),
                ))
            })
            .collect(),
        _ => FILES
            .iter()
            .map(|(file, label)| entry(file.to_string(), label, file.to_string()))
            .collect(),
    })
}

/// Os atalhos do Mega Brain: o arquivo do usuário ou o que vem embutido (a primeira edição o grava).
fn shortcuts_doc(home: &Path) -> anyhow::Result<toml_edit::DocumentMut> {
    crate::brain::text(home)
        .parse()
        .context("megabrain.toml inválido")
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
                        .map(|x| {
                            x.as_str()
                                .map_or_else(|| json!(x.to_string().trim()), |s| json!(s))
                        })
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
    let ask = if t.get("confirm").and_then(Item::as_bool).unwrap_or(false) {
        "?"
    } else {
        ""
    };
    format!("{} | {}{ask} | {}", s("key"), s("label"), s("run"))
}

fn action_lines(doc: &DocumentMut) -> Vec<String> {
    match doc.get("actions") {
        Some(Item::ArrayOfTables(a)) => a.iter().map(|t| action_line(t)).collect(),
        Some(Item::Value(v)) => v
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_inline_table())
                    .map(|t| action_line(t))
                    .collect()
            })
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
    if matches!(k.id, "voz" | "palavras") {
        return crate::voz_conf::get(home, k.id);
    }
    Ok(match k.id {
        "grupos" => {
            if !product_names(home).iter().any(|n| n == id) {
                return Err(missing());
            }
            Map::from_iter([("nome".to_string(), json!(id))])
        }
        "modos" => {
            let i: usize = id.parse().map_err(|_| missing())?;
            values_of(
                mode_tables(&modes_doc(home)?).get(i).ok_or_else(missing)?,
                k.fields,
            )
        }
        "sistemas" => {
            let (project, system) = id.split_once('/').ok_or_else(missing)?;
            let doc = read_doc(&services_file(home, valid_name(project)?))?;
            let t = doc
                .get(system)
                .and_then(Item::as_table)
                .ok_or_else(missing)?;
            let mut out = values_of(t, k.fields);
            let (group, mode) = placement(&crate::groups::Groups::load(home), project, system, t);
            out.insert("grupo".into(), json!(group));
            out.insert("modo".into(), json!(mode));
            out.insert("id".into(), json!(system));
            out
        }
        "abas" => {
            let (_, file) = tab_files(home)
                .into_iter()
                .find(|t| t.0 == id)
                .ok_or_else(missing)?;
            let doc = read_doc(&file)?;
            let mut out = values_of(doc.as_table(), k.fields);
            out.insert("actions".into(), json!(action_lines(&doc)));
            out
        }
        "atalhos" => {
            let doc = shortcuts_doc(home)?;
            let t = doc.get(id).and_then(Item::as_table).ok_or_else(missing)?;
            let mut out = values_of(t, k.fields);
            out.insert("id".into(), json!(id));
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
            let mut text =
                std::fs::read_to_string(paths::conf_file(home, file)).unwrap_or_default();
            if text.is_empty() && file == "prospeccao.toml" {
                let p = crate::prospect::place(home);
                text = format!("estado = \"{}\"\ncidade = \"{}\"\n", p.estado, p.cidade);
            }
            Map::from_iter([("texto".to_string(), json!(text))])
        }
    })
}

fn text_of(values: &Map<String, Value>, key: &str) -> String {
    values
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string()
}

fn lines_of(v: &Value) -> Vec<String> {
    let raw: Vec<String> = match v {
        Value::Array(a) => a
            .iter()
            .map(|x| x.as_str().map_or_else(|| x.to_string(), String::from))
            .collect(),
        Value::String(s) => s.lines().map(String::from).collect(),
        _ => Vec::new(),
    };
    raw.into_iter()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

/// Escreve os campos na tabela; vazio/desligado remove a chave. `skip` são os que viram nome de tabela ou de arquivo.
fn apply(
    t: &mut Table,
    fields: &[Field],
    values: &Map<String, Value>,
    skip: &[&str],
) -> anyhow::Result<()> {
    for f in fields {
        if skip.contains(&f.key) {
            continue;
        }
        let v = values.get(f.key).unwrap_or(&Value::Null);
        let new: Option<Item> = match f.kind {
            Text | Long | Choice(_) | Mode | GroupName => {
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
                let s = v.as_str().map_or_else(
                    || {
                        if v.is_null() {
                            String::new()
                        } else {
                            v.to_string()
                        }
                    },
                    String::from,
                );
                if s.trim().is_empty() {
                    None
                } else {
                    let n: u32 = s
                        .trim()
                        .parse()
                        .with_context(|| format!("{}: número inválido", f.label))?;
                    Some(value(i64::from(n)))
                }
            }
            List => {
                let lines = lines_of(v);
                (!lines.is_empty())
                    .then(|| value(lines.iter().map(String::as_str).collect::<Array>()))
            }
            Numbers => {
                let mut a = Array::new();
                for l in lines_of(v) {
                    let n: u16 = l
                        .parse()
                        .with_context(|| format!("{}: \"{l}\" não é uma porta", f.label))?;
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
    let s = s
        .split('-')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    if s.is_empty() { "aba".into() } else { s }
}

/// Cria (`id` vazio) ou altera um item; devolve o id novo.
pub fn save(
    home: &Path,
    kind_id: &str,
    id: &str,
    values: &Map<String, Value>,
) -> anyhow::Result<String> {
    let k = kind(kind_id)?;
    if matches!(k.id, "voz" | "palavras") {
        crate::voz_conf::save(home, k.id, values)?;
        return Ok(crate::voz_conf::item(k.id).0.to_string());
    }
    match k.id {
        "grupos" => {
            let name = text_of(values, "nome");
            if name.is_empty() {
                bail!("preencha: Nome");
            }
            let mut names = product_names(home);
            if name != id && names.contains(&name) {
                bail!("já existe o grupo {name}");
            }
            if id.is_empty() {
                names.push(name.clone());
                save_products(home, &names)?;
            } else {
                let i = names
                    .iter()
                    .position(|n| n == id)
                    .context("grupo não encontrado")?;
                names[i] = name.clone();
                save_products(home, &names)?;
                move_systems(home, id, &name)?;
            }
            Ok(name)
        }
        "modos" => {
            let doc = modes_doc(home)?;
            let mut tables = mode_tables(&doc);
            let i = if id.is_empty() {
                tables.push(Table::new());
                tables.len() - 1
            } else {
                id.parse()
                    .ok()
                    .filter(|i| *i < tables.len())
                    .context("modo não encontrado")?
            };
            apply(&mut tables[i], k.fields, values, &[])?;
            save_modes(home, doc, tables)?;
            Ok(i.to_string())
        }
        "sistemas" => {
            let (group, mode, system) = (
                text_of(values, "grupo"),
                text_of(values, "modo"),
                text_of(values, "id"),
            );
            if !product_names(home).contains(&group) {
                bail!("preencha: Grupo (cadastre na aba Grupos)");
            }
            let groups = crate::groups::Groups::load(home);
            if !groups.list().iter().any(|g| g.nome == mode) {
                bail!("preencha: Modo");
            }
            let system = valid_name(&system)?;
            let old = id.split_once('/');
            // editar não muda o sistema de pasta (logs e ocultos continuam valendo); só um novo escolhe
            let project = match old {
                Some((p, _)) => p.to_string(),
                None => project_for(home, &group, &mode),
            };
            let project = valid_name(&project)?;
            let new_id = format!("{project}/{system}");
            let file = services_file(home, project);
            let mut doc = read_doc(&file)?;
            if id != new_id && doc.contains_key(system) {
                bail!("já existe um sistema \"{system}\" nesse grupo e modo");
            }
            // parte da tabela antiga, para não perder campos que o editor não conhece
            let mut table = match old {
                Some((_, s)) => doc
                    .get(s)
                    .and_then(Item::as_table)
                    .cloned()
                    .context("sistema não encontrado")?,
                None => Table::new(),
            };
            apply(&mut table, k.fields, values, &["grupo", "modo", "id"])?;
            // grupo e modo só vão para o arquivo quando a pasta e os padrões não dizem o mesmo
            table.remove("grupo");
            table.remove("modo");
            if group != services::default_group(project) {
                table["grupo"] = value(group.as_str());
            }
            if mode != groups.label(groups.of(project, system)) {
                table["modo"] = value(mode.as_str());
            }
            if let Some((_, s)) = old
                && s != system
            {
                doc.remove(s);
            }
            table.set_implicit(false);
            doc[system] = Item::Table(table);
            let text = doc.to_string();
            check_services(&text)?;
            write(&file, &text)?;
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
        "atalhos" => {
            let new_id = text_of(values, "id");
            let new_id = valid_name(&new_id)?.to_string();
            let mut doc = shortcuts_doc(home)?;
            if id != new_id && doc.contains_key(&new_id) {
                bail!("já existe o atalho {new_id}");
            }
            let mut table = doc
                .get(id)
                .and_then(Item::as_table)
                .cloned()
                .unwrap_or_default();
            apply(&mut table, k.fields, values, &["id"])?;
            if !id.is_empty() && id != new_id {
                doc.remove(id);
            }
            table.set_implicit(false);
            doc[&new_id] = Item::Table(table);
            let text = doc.to_string();
            crate::brain::parse(&text).map_err(|e| anyhow::anyhow!(e))?;
            write(&crate::brain::path(home), &text)?;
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
            let mut table = doc
                .get(id)
                .and_then(Item::as_table)
                .cloned()
                .unwrap_or_default();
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
            let name = FILES
                .iter()
                .find(|f| f.0 == id)
                .context("arquivo não editável")?
                .0;
            let mut text = values
                .get("texto")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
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
    // uma pasta por chamada: duas gravações ao mesmo tempo (a GUI atende em threads) não se atropelam
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("regolith-check-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let file = dir.join("services.toml");
    std::fs::write(&file, text)?;
    let result = services::load_project("check", &file, &dir, &dir);
    let _ = std::fs::remove_dir_all(&dir);
    result
        .map(drop)
        .map_err(|_| anyhow::anyhow!("o registro de sistemas ficaria inválido"))
}

fn check_file(home: &Path, name: &str, text: &str) -> anyhow::Result<()> {
    text.parse::<DocumentMut>()
        .map_err(|e| anyhow::anyhow!("TOML inválido: {}", e.message()))?;
    let bad = |what: String| anyhow::anyhow!("{name} inválido: {what}");
    match name {
        "wtf.toml" | "smith.toml" => crate::home_cfg::parse(text)
            .map(drop)
            .map_err(|e| bad(e.to_string())),
        "daily.toml" => crate::daily_src::parse_config(text, home)
            .map(drop)
            .map_err(bad),
        "prospeccao.toml" => toml::from_str::<crate::prospect::Place>(text)
            .map(drop)
            .map_err(|e| bad(e.message().into())),
        _ => toml::from_str::<crate::settings::Settings>(text)
            .map(drop)
            .map_err(|e| bad(e.message().into())),
    }
}

pub fn delete(home: &Path, kind_id: &str, id: &str) -> anyhow::Result<()> {
    let k = kind(kind_id)?;
    if !k.create {
        bail!("este arquivo não se apaga por aqui");
    }
    match k.id {
        "grupos" => {
            if systems(home).iter().any(|e| e.group == id) {
                bail!("o grupo {id} ainda tem sistemas: mova ou apague antes");
            }
            let mut names = product_names(home);
            names.retain(|n| n != id);
            save_products(home, &names)
        }
        "modos" => {
            let doc = modes_doc(home)?;
            let mut tables = mode_tables(&doc);
            let i: usize = id
                .parse()
                .ok()
                .filter(|i| *i < tables.len())
                .context("modo não encontrado")?;
            if tables.len() == 1 {
                bail!("precisa sobrar um modo");
            }
            tables.remove(i);
            save_modes(home, doc, tables)
        }
        "sistemas" => {
            let (project, system) = id.split_once('/').context("sistema não encontrado")?;
            let file = services_file(home, valid_name(project)?);
            let mut doc = read_doc(&file)?;
            doc.remove(system).context("sistema não encontrado")?;
            write(&file, &doc.to_string())
        }
        "abas" => {
            let (_, file) = tab_files(home)
                .into_iter()
                .find(|t| t.0 == id)
                .context("aba não encontrada")?;
            // vira .bak: dá para recuperar
            std::fs::rename(&file, file.with_extension("toml.bak")).context("apagando a aba")
        }
        "atalhos" => {
            let mut doc = shortcuts_doc(home)?;
            doc.remove(id).context("atalho não encontrado")?;
            write(&crate::brain::path(home), &doc.to_string())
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
    if kind_id == "grupos" {
        let mut names = product_names(home);
        let i = names
            .iter()
            .position(|n| n == id)
            .context("grupo não encontrado")?;
        let to = i.saturating_add_signed(delta).min(names.len() - 1);
        let item = names.remove(i);
        names.insert(to, item);
        save_products(home, &names)?;
        return Ok(id.to_string());
    }
    let doc = modes_doc(home)?;
    let mut tables = mode_tables(&doc);
    let i: usize = id
        .parse()
        .ok()
        .filter(|i| *i < tables.len())
        .context("modo não encontrado")?;
    let to = i.saturating_add_signed(delta).min(tables.len() - 1);
    let item = tables.remove(i);
    tables.insert(to, item);
    save_modes(home, doc, tables)?;
    Ok(to.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("regolith-confedit-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join(".config/regolith/configuracoes")).unwrap();
        d
    }

    fn map(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn modes_start_from_the_default_and_can_be_added_moved_and_removed() {
        let home = tmp("modos");
        assert_eq!(list(&home, "modos").unwrap().len(), 2);
        let id = save(
            &home,
            "modos",
            "",
            &map(json!({"nome": "Homologação", "sistemas": ["acme"]})),
        )
        .unwrap();
        assert_eq!(id, "2");
        reorder(&home, "modos", &id, -2).unwrap();
        assert_eq!(crate::groups::Groups::load(&home).label(0), "Homologação");
        delete(&home, "modos", "0").unwrap();
        assert_eq!(crate::groups::Groups::load(&home).label(0), "Produção");
    }

    fn group(home: &Path, name: &str) {
        save(home, "grupos", "", &map(json!({"nome": name}))).unwrap();
    }

    #[test]
    fn renaming_a_group_takes_its_systems_and_a_used_group_stays() {
        let home = tmp("grupos");
        group(&home, "acme");
        group(&home, "loja");
        save(
            &home,
            "sistemas",
            "",
            &map(json!({"grupo": "acme", "modo": "Local", "id": "web"})),
        )
        .unwrap();
        assert!(delete(&home, "grupos", "acme").is_err());
        save(&home, "grupos", "acme", &map(json!({"nome": "Acme SA"}))).unwrap();
        assert_eq!(
            get(&home, "sistemas", "acme/web").unwrap()["grupo"],
            json!("Acme SA")
        );
        reorder(&home, "grupos", "loja", -1).unwrap();
        assert_eq!(crate::products::registered(&home), ["loja", "Acme SA"]);
        delete(&home, "grupos", "loja").unwrap();
        assert_eq!(crate::products::registered(&home), ["Acme SA"]);
    }

    #[test]
    fn a_system_keeps_comments_and_unknown_fields_when_edited_and_renamed() {
        let home = tmp("sistemas");
        group(&home, "loja");
        let id = save(
            &home,
            "sistemas",
            "",
            &map(json!({"grupo": "loja", "modo": "Local", "id": "web", "ports": ["80"]})),
        )
        .unwrap();
        let file = services_file(&home, "loja");
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, format!("# nota\n{text}extra = 1\n")).unwrap();
        let mut v = get(&home, "sistemas", &id).unwrap();
        v.insert("id".into(), json!("site"));
        v.insert("name".into(), json!("Site"));
        assert_eq!(save(&home, "sistemas", &id, &v).unwrap(), "loja/site");
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("extra = 1") && text.contains("[site]") && !text.contains("[web]"));
        assert!(
            save(
                &home,
                "sistemas",
                "",
                &map(json!({"grupo": "loja", "modo": "Local", "id": "../a"}))
            )
            .is_err()
        );
        assert!(
            save(
                &home,
                "sistemas",
                "",
                &map(json!({"grupo": "loja", "modo": "Local", "id": "b", "ports": ["x"]}))
            )
            .is_err()
        );
    }

    #[test]
    fn systems_are_placed_by_group_and_mode() {
        let home = tmp("grupo-modo");
        for name in ["Outra Loja", "acme"] {
            group(&home, name);
        }
        let new = |group: &str, mode: &str, id: &str| {
            save(
                &home,
                "sistemas",
                "",
                &map(json!({"grupo": group, "modo": mode, "id": id})),
            )
            .unwrap()
        };
        assert_eq!(new("acme", "Produção", "site"), "acme-prod/site");
        assert_eq!(new("acme", "Local", "web"), "acme/web");
        assert_eq!(new("Outra Loja", "Local", "web"), "outra-loja/web");
        let all = list(&home, "sistemas").unwrap();
        let placed: Vec<_> = all
            .iter()
            .map(|e| (e.group.as_str(), e.mode.as_str()))
            .collect();
        assert_eq!(
            placed,
            [
                ("Outra Loja", "Local"),
                ("acme", "Produção"),
                ("acme", "Local")
            ]
        );
        // mudar o modo não muda a pasta: fica escrito no sistema
        let mut v = get(&home, "sistemas", "acme/web").unwrap();
        v.insert("modo".into(), json!("Produção"));
        assert_eq!(save(&home, "sistemas", "acme/web", &v).unwrap(), "acme/web");
        assert_eq!(
            get(&home, "sistemas", "acme/web").unwrap()["modo"],
            json!("Produção")
        );
    }

    #[test]
    fn a_tab_with_actions_round_trips() {
        let home = tmp("abas");
        let values = map(
            json!({"name": "Meus Pods", "source": "ls", "actions": ["a | Apagar? | rm x | cat"]}),
        );
        let id = save(&home, "abas", "", &values).unwrap();
        assert_eq!(id, "meus-pods");
        assert_eq!(
            get(&home, "abas", &id).unwrap()["actions"],
            json!(["a | Apagar? | rm x | cat"])
        );
        delete(&home, "abas", &id).unwrap();
        assert!(list(&home, "abas").unwrap().is_empty());
    }

    #[test]
    fn invalid_text_is_not_written() {
        let home = tmp("arquivos");
        assert!(
            save(
                &home,
                "arquivos",
                "settings.toml",
                &map(json!({"texto": "a = ["}))
            )
            .is_err()
        );
        assert!(save(&home, "arquivos", "bots.toml", &map(json!({"texto": ""}))).is_err());
        assert!(!paths::conf_file(&home, "settings.toml").exists());
    }
}
