//! Comandos das abas além de Sistemas/GPU/Temas: Home (wtf), Mr Smith, SSH, Daily, Calc, Bots, Qwen e Renders.
//! Tudo vem dos mesmos módulos do TUI (`regolith-core`, `mod-gpu`); aqui só há tradução para JSON.

use crate::Api;
use anyhow::{Context, bail};
use bot_worker::http::CurlFetch;
use mod_gpu::qwen::server as qwen;
use mod_gpu::renders::{client as rclient, state as rstate};
use mod_gpu::winpath;
use regolith_core::bots_tab::{self, Cmd as BotCmd, Msg as BotMsg};
use regolith_core::home_cfg::{self, Kind};
use regolith_core::home_src::{self, azdo, claude, feed, github, ipinfo, todoist};
use regolith_core::{calc_src, daily_src, ssh_tab, toasts};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::atomic::Ordering;

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
}

fn expand(path: &str) -> PathBuf {
    match path.strip_prefix("~/") {
        Some(rest) => home().join(rest),
        None => PathBuf::from(path),
    }
}

fn s(args: &Value, key: &str) -> String {
    args.get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn n(args: &Value, key: &str) -> anyhow::Result<u64> {
    args.get(key)
        .and_then(Value::as_u64)
        .with_context(|| format!("falta o número '{key}'"))
}

/// Despacha os comandos destas abas; `None` = não é daqui.
pub fn dispatch(api: &Api, cmd: &str, args: &Value) -> Option<anyhow::Result<Value>> {
    Some(match cmd {
        "home_layout" => Ok(home_layout()),
        "home_panel" => home_panel(api, args),
        "todoist_close" => todoist_close(args),
        "todoist_add" => todoist_add(args),
        "claude" => Ok(claude_json()),
        "settings" => Ok(settings_json(api)),
        "prospect" => Ok(prospect_json()),
        "states" => regolith_core::locations::states(&home())
            .map(|l| json!(l.iter().map(|s| json!({ "uf": s.uf, "name": s.name })).collect::<Vec<_>>())),
        "cities" => regolith_core::locations::cities(&home(), &s(args, "uf")).map(|l| json!(l)),
        "prospect_do" => prospect_do(args),
        "settings_set" => settings_set(api, args),
        "zebar_set" => zebar_set(args),
        "mic_set" => mic_set(args),
        "calc" => calc(api, args),
        "calc_reset" => {
            api.calc.lock().unwrap_or_else(|e| e.into_inner()).clear();
            Ok(Value::Null)
        }
        "ssh_list" => Ok(ssh_list()),
        "toasts" => Ok(toasts_json(None)),
        "toasts_set" => toasts_set(args),
        "toasts_reshow" => toasts_reshow(args),
        "toasts_clear" => toasts::clear_history(&toasts::history_path(&home())).map(|_| toasts_json(None)),
        "ssh_connect" => ssh_connect(&s(args, "id")),
        "daily_status" => Ok(daily_status(api)),
        "daily_generate" => daily_generate(api),
        "bots" => bots(api, args),
        "bots_env" => {
            let n = bots_envs(api).list.len().max(1);
            let next = (api.bots_env.load(Ordering::Relaxed) + 1) % n;
            api.bots_env.store(next, Ordering::Relaxed);
            Ok(json!(next))
        }
        "bots_toggle" => bots_toggle(api, args),
        "bots_cancel" => bots_msg(api, BotCmd::Cancel(n(args, "job").unwrap_or(0))),
        "bots_enqueue" => bots_msg(
            api,
            BotCmd::Enqueue {
                bot: n(args, "bot").unwrap_or(0),
                enabled: args.get("enabled").and_then(Value::as_bool).unwrap_or(true),
            },
        ),
        "bots_detail" => bots_msg(api, BotCmd::Detail(n(args, "job").unwrap_or(0))),
        "brain" => Ok(api.with_brain(|b| b.reload())),
        "brain_listen" => {
            let flag = |k: &str| args.get(k).and_then(Value::as_bool).unwrap_or(false);
            let (on, take) = (flag("on"), flag("take"));
            Ok(api.with_brain(|b| match (on, take) {
                (true, true) => b.take_mic(),
                (true, false) => b.listen(),
                _ => b.stop(),
            }))
        }
        "brain_run" => {
            let id = s(args, "id");
            Ok(api.with_brain(|b| b.run(&id, "")))
        }
        "brain_confirm" => {
            let yes = args.get("yes").and_then(Value::as_bool).unwrap_or(false);
            Ok(api.with_brain(|b| b.confirm(yes)))
        }
        "brain_finish" => Ok(api.with_brain(|b| b.finish_note())),
        "qwen" => Ok(qwen_json()),
        "qwen_start" => {
            let id = s(args, "profile");
            if !qwen::PROFILES.iter().any(|p| p.id == id) {
                Err(anyhow::anyhow!("perfil desconhecido"))
            } else {
                qwen::start_server(&id);
                Ok(Value::Null)
            }
        }
        "qwen_stop" => {
            qwen::stop_server();
            Ok(Value::Null)
        }
        "renders" => Ok(renders_json()),
        "renders_log" => Ok(json!(rclient::log_tail(&s(args, "id")))),
        "renders_procs" => Ok(json!(
            rclient::proc_groups(args.get("pid").and_then(Value::as_i64).unwrap_or(0))
                .iter()
                .map(|g| json!({"name": g.name, "count": g.count, "ticks": g.ticks, "rss_mb": g.rss_mb}))
                .collect::<Vec<_>>()
        )),
        _ => return None,
    })
}

// ---------- Home (wtf) ----------

fn kind_json(k: &Kind) -> Value {
    match k {
        Kind::Calendar => json!({"kind": "calendar"}),
        Kind::Weather { city } => json!({"kind": "weather", "city": city}),
        Kind::System { url } => json!({"kind": "system", "url": url}),
        Kind::HackerNews => json!({"kind": "hackernews"}),
        Kind::Resources => json!({"kind": "resources"}),
        Kind::Notes { file } => json!({"kind": "notes", "file": file}),
        Kind::Github { user, repos } => json!({"kind": "github", "user": user, "repos": repos}),
        Kind::AzDo { org, project } => json!({"kind": "azdo", "org": org, "project": project}),
        Kind::Feed { feeds, limit } => json!({"kind": "feed", "feeds": feeds, "limit": limit}),
        Kind::IpInfo => json!({"kind": "ipinfo"}),
        Kind::UrlCheck { urls, timeout } => {
            json!({"kind": "urlcheck", "urls": urls, "timeout": timeout})
        }
        Kind::Todoist { filter, .. } => json!({"kind": "todoist", "filter": filter}),
        Kind::Claude { view } => json!({"kind": "claude", "view": view.title()}),
    }
}

fn layout_json(cfg: &home_cfg::Config, error: Option<String>) -> Value {
    let pages: Vec<Value> = cfg
        .pages
        .iter()
        .enumerate()
        .map(|(pi, p)| {
            json!({
                "index": pi, "name": p.name, "columns": p.grid.columns, "rows": p.grid.rows,
                "panels": p.panels.iter().enumerate().map(|(i, pn)| {
                    let mut v = kind_json(&pn.kind);
                    v["index"] = json!(i);
                    v["title"] = json!(pn.title);
                    v["top"] = json!(pn.top);
                    v["left"] = json!(pn.left);
                    v["height"] = json!(pn.height);
                    v["width"] = json!(pn.width);
                    v["refresh"] = json!(pn.refresh);
                    v
                }).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({"pages": pages, "error": error})
}

fn home_layout() -> Value {
    match home_cfg::load(&home_cfg::config_path()) {
        Ok(c) => layout_json(&c, None),
        Err(e) => layout_json(&home_cfg::Config::default(), Some(format!("{e:#}"))),
    }
}

fn find_panel(args: &Value) -> anyhow::Result<Kind> {
    let cfg =
        home_cfg::load(&home_cfg::config_path()).unwrap_or_else(|_| home_cfg::Config::default());
    let page = n(args, "page")? as usize;
    let idx = n(args, "index")? as usize;
    let panel = cfg
        .pages
        .get(page)
        .and_then(|p| p.panels.get(idx))
        .context("painel não existe")?;
    Ok(panel.kind.clone())
}

fn lines_text<'a>(lines: impl Iterator<Item = impl Iterator<Item = &'a str>>) -> String {
    lines
        .map(|l| l.collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

fn home_panel(api: &Api, args: &Value) -> anyhow::Result<Value> {
    let kind = find_panel(args)?;
    let f = CurlFetch {
        secrets: Vec::new(),
    };
    let data = (|| -> Result<Value, String> {
        Ok(match &kind {
            Kind::Calendar => json!({}),
            Kind::Weather { city } => {
                let w = home_src::fetch_weather(&f, city)?;
                json!({
                    "text": lines_text(w.lines.iter().map(|l| l.spans.iter().map(|sp| sp.content.as_ref()))),
                    "summary": w.summary(),
                })
            }
            Kind::System { url } => {
                let up = home_src::check_url(&f, url, 5);
                json!({
                    "uptime": home_src::read_uptime().map(home_src::format_uptime),
                    "load": home_src::read_loadavg().map(|(a, b, c)| json!([a, b, c])),
                    "url": url, "check": url_state(&up),
                })
            }
            Kind::HackerNews => {
                let stories = home_src::fetch_hn(&f, home_src::HN_LIMIT, home_src::HN_PARALLEL)?;
                json!(
                    stories
                        .into_iter()
                        .flatten()
                        .map(|st| json!({
                            "id": st.id, "title": st.title, "score": st.score, "by": st.by,
                            "comments": st.comments, "url": st.url,
                        }))
                        .collect::<Vec<_>>()
                )
            }
            Kind::Resources => {
                let sample = home_src::read_cpu();
                let prev = api
                    .cpu_prev
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .replace_with(sample);
                let cpu = prev
                    .zip(sample)
                    .and_then(|(a, b)| home_src::cpu_percent(a, b));
                let mem = home_src::read_mem();
                json!({
                    "cpu": cpu,
                    "mem": mem.as_ref().map(|m| json!({
                        "used_kb": m.used_kb(), "total_kb": m.total_kb, "percent": m.used_percent(),
                        "swap_used_kb": m.swap_used_kb(), "swap_percent": m.swap_percent(),
                    })),
                })
            }
            Kind::Notes { file } => {
                let notes = home_src::read_notes(&expand(file))?;
                json!({"text": notes.text, "file": file})
            }
            Kind::Github { user, repos } => {
                let token = home_src::gh_token()?;
                json!(github::fetch_github(&f, &token, user, repos).iter().map(|r| json!({
                    "name": r.name, "url": r.url,
                    "error": r.body.as_ref().err(),
                    "body": r.body.as_ref().ok().map(|b| json!({
                        "stars": b.stars, "open_prs": b.open_prs, "prs_capped": b.prs_capped, "open_issues": b.open_issues,
                        "review_requests": b.review_requests.iter().map(pr_json).collect::<Vec<_>>(),
                        "my_prs": b.my_prs.iter().map(pr_json).collect::<Vec<_>>(),
                    })),
                })).collect::<Vec<_>>())
            }
            Kind::AzDo { org, project } => {
                let token = home_src::az_token()?;
                let d = azdo::fetch_azdo(&f, &token, org, project)?;
                json!({"header": d.header, "rows": d.rows.iter().map(|r| json!({
                    "url": r.url,
                    "parts": r.parts.iter().map(|p| json!({"text": p.text, "color": p.color.as_ref().map(az_color), "bold": p.bold})).collect::<Vec<_>>(),
                })).collect::<Vec<_>>()})
            }
            Kind::Feed { feeds, limit } => {
                json!(feed::fetch_feeds(&f, feeds, *limit)?.iter().map(|p| json!({
                    "source": p.source,
                    "error": p.items.as_ref().err(),
                    "items": p.items.as_ref().ok().map(|v| v.iter().map(|i| json!({"source": i.source, "title": i.title, "link": i.link})).collect::<Vec<_>>()),
                })).collect::<Vec<_>>())
            }
            Kind::IpInfo => match ipinfo::trace_ip(&f) {
                None => json!({"offline": true}),
                Some(t) => {
                    let d = ipinfo::lookup_ip(&f, &t.ip);
                    json!({"ip": t.ip, "country": t.country, "details": d.map(|d| json!({
                        "city": d.city, "region": d.region, "country": d.country, "org": d.org, "loc": d.loc,
                    }))})
                }
            },
            Kind::UrlCheck { urls, timeout } => {
                json!(
                    home_src::fetch_urlcheck(&f, urls, *timeout)
                        .iter()
                        .map(|(u, st)| json!({"url": u, "state": url_state(st)}))
                        .collect::<Vec<_>>()
                )
            }
            Kind::Todoist { filter, token_file } => {
                let token = todoist::read_token(&expand(token_file))?;
                json!(todoist::fetch_tasks(&f, &token, filter)?.iter().map(|t| json!({
                    "id": t.id, "content": t.content, "due": t.due, "priority": t.priority,
                    "description": t.description, "labels": t.labels, "due_string": t.due_string,
                })).collect::<Vec<_>>())
            }
            Kind::Claude { .. } => claude_json(),
        })
    })();
    match data {
        Ok(d) => Ok(json!({"data": d})),
        Err(e) => Ok(json!({"error": e})),
    }
}

trait ReplaceWith<T> {
    fn replace_with(&mut self, new: T) -> T;
}
impl<T: Copy> ReplaceWith<Option<T>> for Option<T> {
    fn replace_with(&mut self, new: Option<T>) -> Option<T> {
        std::mem::replace(self, new)
    }
}

fn url_state(st: &home_src::UrlState) -> Value {
    match st {
        home_src::UrlState::Up { status, ms } => json!({"up": true, "status": status, "ms": ms}),
        home_src::UrlState::Down(e) => json!({"up": false, "error": e}),
    }
}

fn pr_json(p: &github::PullRequest) -> Value {
    json!({"number": p.number, "title": p.title, "author": p.author, "url": p.url})
}

fn az_color(c: &azdo::AzColor) -> &'static str {
    use azdo::AzColor::*;
    match c {
        Red => "red",
        Blue => "blue",
        Green => "green",
        Fuchsia => "magenta",
        Gray => "gray",
        Aqua => "cyan",
        Yellow => "yellow",
    }
}

fn todoist_token(args: &Value) -> Result<String, String> {
    let cfg = home_cfg::load(&home_cfg::config_path()).map_err(|e| e.to_string())?;
    let page = args.get("page").and_then(Value::as_u64).unwrap_or(0) as usize;
    let idx = args.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
    match cfg
        .pages
        .get(page)
        .and_then(|p| p.panels.get(idx))
        .map(|p| &p.kind)
    {
        Some(Kind::Todoist { token_file, .. }) => todoist::read_token(&expand(token_file)),
        _ => Err("painel Todoist não encontrado".into()),
    }
}

fn todoist_close(args: &Value) -> anyhow::Result<Value> {
    let token = todoist_token(args).map_err(anyhow::Error::msg)?;
    let f = CurlFetch {
        secrets: Vec::new(),
    };
    todoist::close_task(&f, &token, &s(args, "task")).map_err(anyhow::Error::msg)?;
    Ok(Value::Null)
}

fn todoist_add(args: &Value) -> anyhow::Result<Value> {
    let token = todoist_token(args).map_err(anyhow::Error::msg)?;
    let f = CurlFetch {
        secrets: Vec::new(),
    };
    todoist::add_task(&f, &token, s(args, "text").trim()).map_err(anyhow::Error::msg)?;
    Ok(Value::Null)
}

// ---------- Mr Smith (dashboard do Claude Code) ----------

fn claude_json() -> Value {
    let now = home_src::now_unix() as f64;
    match claude::load(&claude::dir(), now) {
        Err(e) => json!({"error": e, "sessions": []}),
        Ok(list) => json!({"now": now, "sessions": list.iter().map(|c| json!({
            "pane": c.pane, "profile": c.profile,
            "state": format!("{:?}", c.effective_state(now)).to_lowercase(),
            "state_ts": c.state_ts, "tool": c.tool, "subagents": c.subagents,
            "request": c.request, "request_ts": c.request_ts, "first_ts": c.first_ts, "last_ts": c.last_ts,
            "interactions": c.interactions, "running_test": c.running_test, "attention": c.attention,
            "files_read": c.files_read, "files_changed": c.files_changed, "tools": c.tools,
            "activity": c.activity,
            "snap": {
                "profile": c.snap.profile, "cwd": c.snap.cwd, "repo": c.snap.repo, "branch": c.snap.branch,
                "dirty": c.snap.dirty, "commits": c.snap.commits, "stack": c.snap.stack,
                "added": c.snap.added, "modified": c.snap.modified, "removed": c.snap.removed,
                "ins": c.snap.ins, "del": c.snap.del, "ctx_pct": c.snap.ctx_pct, "ctx_used": c.snap.ctx_used,
                "ctx_size": c.snap.ctx_size, "model": c.snap.model, "version": c.snap.version,
            },
            "phases": c.phases.iter().map(|p| json!({
                "phase": format!("{:?}", p.phase).to_lowercase(), "count": p.count, "failed": p.failed, "targets": p.targets,
            })).collect::<Vec<_>>(),
            "last_test": c.last_test.as_ref().map(|t| json!({"command": t.command, "failed": t.failed, "ts": t.ts})),
            "feed": c.feed.iter().map(|st| json!({
                "phase": format!("{:?}", st.phase).to_lowercase(), "tool": st.tool, "target": st.target, "failed": st.failed,
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>()}),
    }
}

// ---------- Calc ----------

fn calc(api: &Api, args: &Value) -> anyhow::Result<Value> {
    let line = s(args, "line");
    let mut vars = api.calc.lock().unwrap_or_else(|e| e.into_inner());
    match calc_src::eval(&line, &mut vars) {
        Err(e) => Ok(json!({"error": e})),
        Ok(v) => {
            vars.insert("ans".into(), v);
            let mut list: Vec<_> = vars
                .iter()
                .map(|(k, v)| (k.clone(), calc_src::format_num(*v)))
                .collect();
            list.sort();
            Ok(json!({
                "text": calc_src::format_num(v),
                "radix": calc_src::radix_views(v),
                "vars": list.into_iter().map(|(k, v)| json!({"name": k, "value": v})).collect::<Vec<_>>(),
            }))
        }
    }
}

// ---------- Avisos (toasts dos agentes) ----------

fn toasts_json(notice: Option<String>) -> Value {
    let home = home();
    let (cfg, err) = toasts::Config::load(&home);
    let now = toasts::now();
    let fields: Vec<Value> = toasts::FIELDS
        .iter()
        .map(|f| {
            json!({
                "key": f.key, "label": f.label, "value": cfg.show(f.key),
                "on": cfg.flag(f.key), "number": cfg.number(f.key),
                "range": f.range.map(|(lo, hi, step)| json!([lo, hi, step])),
            })
        })
        .collect();
    let live: Vec<Value> = toasts::live(&toasts::runtime_dir())
        .iter()
        .map(|l| {
            let (done, total) = l.progress();
            json!({
                "session": l.session, "project": l.project, "state": l.state(), "running": l.running,
                "percent": l.percent(), "done": done, "total": total,
                "current": if l.current.is_empty() { &l.activity } else { &l.current },
                "elapsed": toasts::fmt_dur(l.elapsed(now)),
            })
        })
        .collect();
    let history: Vec<Value> = toasts::history(&toasts::history_path(&home))
        .iter()
        .map(|h| json!({ "ts": h.ts, "clock": toasts::clock(h.ts), "kind": h.kind, "title": h.title, "body": h.body }))
        .collect();
    json!({ "active": cfg.ativo, "fields": fields, "live": live, "history": history, "error": err, "notice": notice })
}

/// `{key, dir}` alterna/anda um passo; `{key, value}` grava o número (limitado à faixa do campo).
fn toasts_set(args: &Value) -> anyhow::Result<Value> {
    let home = home();
    let key = s(args, "key");
    anyhow::ensure!(
        toasts::FIELDS.iter().any(|f| f.key == key),
        "campo desconhecido"
    );
    let (mut cfg, _) = toasts::Config::load(&home);
    match args.get("value").and_then(Value::as_i64) {
        Some(v) => cfg.set_number(&key, v),
        None => cfg.step(&key, args.get("dir").and_then(Value::as_i64).unwrap_or(1)),
    }
    cfg.save(&home)?;
    Ok(toasts_json(None))
}

/// Reabre um aviso do histórico (achado pelo `ts`; o texto nunca vem da página).
fn toasts_reshow(args: &Value) -> anyhow::Result<Value> {
    let ts = args
        .get("ts")
        .and_then(Value::as_f64)
        .context("falta o 'ts'")?;
    let hist = toasts::history(&toasts::history_path(&home()));
    let sent = hist
        .iter()
        .find(|h| h.ts == ts)
        .context("aviso não está mais no histórico")?;
    toasts::reshow(&home(), sent)?;
    Ok(Value::Null)
}

// ---------- SSH ----------

fn ssh_tab_load() -> ssh_tab::SshTab {
    let home = home();
    ssh_tab::SshTab::load(&ssh_tab::config_path(&home), &home)
}

fn ssh_list() -> Value {
    let t = ssh_tab_load();
    json!({"error": t.error, "entries": t.entries.iter().map(|e| json!({
        "id": e.id, "name": e.name, "description": e.description, "command": format!("ssh {}", e.args.join(" ")),
    })).collect::<Vec<_>>()})
}

/// Abre o `ssh` do cadastro (nunca um comando vindo da página) num terminal do sistema.
fn ssh_connect(id: &str) -> anyhow::Result<Value> {
    let t = ssh_tab_load();
    let e = t
        .entries
        .iter()
        .find(|e| e.id == id)
        .context("conexão não cadastrada")?;
    let mut ssh = vec!["ssh".to_string()];
    ssh.extend(e.args.iter().cloned());
    spawn_terminal(&ssh)?;
    Ok(json!(e.name))
}

fn spawn_terminal(argv: &[String]) -> anyhow::Result<()> {
    use std::process::Command;
    if winpath::is_wsl() {
        let wez = "/mnt/c/Program Files/WezTerm/wezterm-gui.exe";
        let mut c = if std::path::Path::new(wez).exists() {
            let mut c = Command::new(wez);
            c.args(["start", "--", "wsl.exe", "-e"]);
            c
        } else {
            let mut c = Command::new("/mnt/c/Windows/System32/cmd.exe");
            c.args(["/C", "start", "", "wsl.exe", "-e"]);
            c
        };
        c.args(argv)
            .spawn()
            .context("não consegui abrir o terminal")?;
        return Ok(());
    }
    for term in ["alacritty", "foot", "kitty", "wezterm", "xterm"] {
        let mut c = Command::new(term);
        match term {
            "wezterm" => c.args(["start", "--"]),
            _ => c.arg("-e"),
        };
        if c.args(argv).spawn().is_ok() {
            return Ok(());
        }
    }
    bail!("nenhum terminal encontrado (alacritty, foot, kitty, wezterm, xterm)")
}

// ---------- Daily ----------

fn daily_status(api: &Api) -> Value {
    let h = home();
    let now = home_src::now_unix();
    let date = daily_src::today(now);
    let (cfg, err) = match daily_src::load_config(&h) {
        Ok(c) => (c, None),
        Err(e) => (daily_src::Config::default(), Some(e)),
    };
    let _ = api;
    json!({
        "date": date, "since": daily_src::since_date(now), "config_error": err,
        "text": daily_src::load(&daily_src::daily_dir(&h), &date),
        "github": cfg.github, "org": cfg.org, "project": cfg.project,
    })
}

/// Coleta commits/PRs/work items e pede a daily ao `claude -p`; leva um tempo (até 3 min).
fn daily_generate(api: &Api) -> anyhow::Result<Value> {
    let h = home();
    let (cfg, config_error) = match daily_src::load_config(&h) {
        Ok(c) => (c, None),
        Err(e) => (daily_src::Config::default(), Some(e)),
    };
    let dirs: Vec<PathBuf> = api
        .systems()
        .iter()
        .map(|s| s.cwd().to_path_buf())
        .collect();
    let f = CurlFetch {
        secrets: Vec::new(),
    };
    let mut ctx = daily_src::collect(&cfg, &dirs, home_src::now_unix(), &f);
    ctx.warnings.extend(config_error);
    if ctx.is_empty() {
        return Ok(json!({"empty": true, "warnings": ctx.warnings}));
    }
    let text = daily_src::run_claude(
        &daily_src::build_prompt(&ctx),
        cfg.model.as_deref(),
        &h,
        daily_src::CLAUDE_TIMEOUT,
    )
    .map_err(anyhow::Error::msg)?;
    let save_error = daily_src::save(&daily_src::daily_dir(&h), &ctx.today, &text).err();
    Ok(json!({
        "text": text, "save_error": save_error, "warnings": ctx.warnings,
        "commits": ctx.commits.len(), "prs": ctx.prs.len(),
    }))
}

// ---------- Bots ----------

fn bots_envs(api: &Api) -> bots_tab::Envs {
    let mut envs = bots_tab::Envs::discover();
    let i = api.bots_env.load(Ordering::Relaxed);
    if i < envs.list.len() {
        envs.active = i;
    }
    envs
}

fn bots_run(api: &Api, cmd: BotCmd) -> anyhow::Result<(BotMsg, Value)> {
    let envs = bots_envs(api);
    let (_, curl) = envs.open();
    let env = json!({"name": envs.current().name, "envs": envs.list.iter().map(|e| e.name.clone()).collect::<Vec<_>>()});
    let curl = curl.context(
        "Bots sem token: rode `hub bots-login` (ou crie o arquivo de config do ambiente)",
    )?;
    Ok((bots_tab::exec(&curl, cmd), env))
}

fn bots(api: &Api, args: &Value) -> anyhow::Result<Value> {
    let jobs_of = args.get("bot").and_then(Value::as_u64);
    let (msg, env) = bots_run(api, BotCmd::Refresh { jobs_of })?;
    match msg {
        BotMsg::Snapshot { result: Ok(sn), .. } => Ok(json!({
            "env": env,
            "projects": sn.projects.iter().map(|p| json!({"id": p.id, "name": p.name, "bots_count": p.bots_count})).collect::<Vec<_>>(),
            "bots": sn.bots.iter().map(|b| json!({"id": b.id, "project_id": b.project_id, "name": b.name, "kind": b.kind, "enabled": b.enabled, "pending": b.pending})).collect::<Vec<_>>(),
            "worker": sn.worker.as_ref().map(|w| json!({"id": w.id, "heartbeat_at": w.heartbeat_at})),
            "now": bots_tab::now_secs(),
            "jobs": sn.jobs.iter().map(job_row).collect::<Vec<_>>(),
        })),
        BotMsg::Snapshot { result: Err(e), .. } => bail!("{e}"),
        _ => bail!("resposta inesperada"),
    }
}

fn job_row(j: &bots_tab::JobRow) -> Value {
    json!({"id": j.id, "kind": j.kind, "status": j.status, "created_at": j.created_at, "error": j.error})
}

fn bots_toggle(api: &Api, args: &Value) -> anyhow::Result<Value> {
    let cmd = BotCmd::Toggle {
        bot: n(args, "bot")?,
        enabled: args
            .get("enabled")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    };
    match bots_run(api, cmd)?.0 {
        BotMsg::Toggled { result: Ok(on), .. } => Ok(json!(on)),
        BotMsg::Toggled { result: Err(e), .. } => bail!("{e}"),
        _ => bail!("resposta inesperada"),
    }
}

fn bots_msg(api: &Api, cmd: BotCmd) -> anyhow::Result<Value> {
    match bots_run(api, cmd)?.0 {
        BotMsg::Done(Ok(m)) => Ok(json!(m)),
        BotMsg::Done(Err(e)) => bail!("{e}"),
        BotMsg::Detail(Ok(d)) => Ok(json!({
            "row": job_row(&d.row), "attempts": d.attempts, "worker_id": d.worker_id,
            "payload": d.payload, "result": d.result, "log_tail": d.log_tail,
        })),
        BotMsg::Detail(Err(e)) => bail!("{e}"),
        _ => bail!("resposta inesperada"),
    }
}

// ---------- Qwen ----------

fn qwen_json() -> Value {
    let sn = qwen::snapshot();
    let phase = match sn.server.phase {
        qwen::Phase::Down => "down",
        qwen::Phase::Loading => "loading",
        qwen::Phase::Up => "up",
    };
    json!({
        "wsl": winpath::is_wsl(),
        "phase": phase, "profile": sn.server.active_profile, "ctx": sn.server.ctx, "ram_gb": sn.server.ram_gb,
        "saved_profile": sn.saved_profile, "log": sn.log_tail,
        "gpu": sn.gpu.map(|g| json!({"util": g.util_pct, "temp": g.temp_c, "watts": g.watts, "vram_used": g.vram_used_mb, "vram_free": g.vram_free_mb})),
        "agent": sn.watched.as_ref().map(|w| json!({"active": w.active_agent, "activity": w.activity})),
        "profiles": qwen::PROFILES.iter().map(|p| json!({"id": p.id, "name": p.name, "ctx": p.ctx, "desc": p.desc, "note": p.note})).collect::<Vec<_>>(),
    })
}

// ---------- Renders ----------

fn renders_json() -> Value {
    let sn = rclient::snapshot();
    let phase = |p: rstate::Phase| match p {
        rstate::Phase::Running => "running",
        rstate::Phase::Resident => "resident",
        rstate::Phase::Done => "done",
        rstate::Phase::Failed => "failed",
        rstate::Phase::Abandoned => "abandoned",
    };
    json!({
        "dir_exists": sn.dir_exists, "vram_conflict": rstate::vram_conflict(&sn), "now": winpath::epoch_now(),
        "jobs": sn.jobs.iter().map(|v| json!({
            "id": v.job.id, "kind": v.job.kind, "brand": v.job.brand, "slug": v.job.slug, "phase": phase(v.phase),
            "gpu": v.job.gpu, "pid": v.job.pid, "started": v.job.started, "updated": v.job.updated, "finished": v.job.finished,
            "step": v.job.step, "step_n": v.job.step_n, "step_total": v.job.step_total, "progress": v.job.progress,
            "detail": v.job.detail, "eta": rstate::eta_secs(&v.job, winpath::epoch_now()),
        })).collect::<Vec<_>>(),
    })
}

/// Configurações compartilhadas com o TUI (`~/.config/regolith/settings.toml`).
/// Os sistemas com grupo e modo, na ordem das telas (grupo, depois modo).
fn settings_systems(api: &Api) -> Vec<Value> {
    let modes = regolith_core::groups::Groups::load(&home());
    let systems = api.systems();
    let mut list: Vec<(usize, usize, Value)> = Vec::new();
    let mut groups: Vec<&str> = Vec::new();
    for s in &systems {
        if !groups.contains(&s.group_name()) {
            groups.push(s.group_name());
        }
        let group = groups
            .iter()
            .position(|g| *g == s.group_name())
            .unwrap_or(0);
        let mode = modes.of_mode(s.project(), s.id(), s.mode());
        let v = json!({ "project": s.project(), "id": s.id(), "name": s.pending_status().name, "grupo": s.group_name(), "modo": modes.label(mode) });
        list.push((group, mode, v));
    }
    list.sort_by_key(|(g, m, _)| (*g, *m));
    list.into_iter().map(|(_, _, v)| v).collect()
}

fn settings_json(api: &Api) -> Value {
    let cfg = regolith_core::settings::Settings::load(&regolith_core::settings::path(&home()));
    json!({
        "tabs": regolith_core::settings::TABS.iter().map(|(k, l)| json!({ "key": k, "label": l })).collect::<Vec<_>>(),
        "order": cfg.tab_order(),
        "values": { "abas_ocultas": cfg.abas_ocultas, "abas_ordem": cfg.abas_ordem, "animacoes": cfg.animacoes, "inicio": cfg.inicio, "ocultos": cfg.ocultos, "mini": cfg.mini, "nome": cfg.nome, "recursos": cfg.recursos, "megabrain_silencio": cfg.megabrain_silencio, "megabrain_confirmar": cfg.megabrain_confirmar,
            "bots": cfg.has("bots") || regolith_core::bots_tab::Envs::discover().list.iter().any(|e| e.path.exists()) },
        "systems": settings_systems(api),
        "screens": regolith_core::settings::SCREENS.iter().map(|(k, l)| json!({ "key": k, "label": l })).collect::<Vec<_>>(),
        "file": regolith_core::settings::path(&home()).display().to_string(),
        "zebar": zebar_json(),
        "mic": mic_json(),
    })
}

/// Prospecção (recurso `prospeccao`): estado, log do bot e ações do script.
fn prospect_json() -> Value {
    use regolith_core::prospect;
    let mut out = prospect::raw(&home());
    out["log"] = json!(prospect::log_tail(&home(), 60));
    out["modes"] = json!(
        prospect::MODES
            .iter()
            .map(|(k, l)| json!({ "key": k, "label": l }))
            .collect::<Vec<_>>()
    );
    out["ramos"] = json!(prospect::RAMOS);
    let place = prospect::place(&home());
    out["estado"] = json!(place.estado);
    out["cidade"] = json!(place.cidade);
    out
}

fn prospect_do(args: &Value) -> anyhow::Result<Value> {
    use regolith_core::{prospect, settings};
    if !settings::Settings::load(&settings::path(&home())).has(prospect::FEATURE) {
        anyhow::bail!("prospecção desligada");
    }
    let list: Vec<String> = args
        .get("args")
        .and_then(Value::as_array)
        .context("falta 'args'")?
        .iter()
        .filter_map(|v| v.as_str().map(String::from))
        .collect();
    prospect::command(&home(), &list)?;
    Ok(Value::Null)
}

fn settings_set(api: &Api, args: &Value) -> anyhow::Result<Value> {
    use regolith_core::settings::{Settings, path};
    let file = path(&home());
    let mut cfg = Settings::load(&file);
    let key = s(args, "key");
    cfg.set(&key, args.get("value").unwrap_or(&Value::Null))?;
    cfg.save(&file)?;
    let mut out = settings_json(api);
    // painel mini: salvo, liga/desliga já no tmux aberto (falha vira aviso, a escolha fica salva)
    if key == "mini" {
        out["aviso"] = match regolith_core::settings::apply_mini(&home(), cfg.mini) {
            Ok(msg) => json!({ "msg": msg, "ok": true }),
            Err(e) => json!({ "msg": format!("painel mini: {e:#}"), "ok": false }),
        };
    }
    Ok(out)
}

/// Microfone sempre ligado: só existe onde o motor na placa foi instalado (PC pessoal).
fn mic_json() -> Value {
    let state = regolith_core::voz_conf::mic(&home());
    json!({ "available": state.is_some(), "enabled": state == Some(true) })
}

fn mic_set(args: &Value) -> anyhow::Result<Value> {
    let on = args
        .get("on")
        .and_then(Value::as_bool)
        .context("falta 'on'")?;
    regolith_core::voz_conf::set_mic(&home(), on)?;
    Ok(mic_json())
}

/// Interruptor do Zebar (sidebar do Windows): só existe no WSL com o Zebar instalado.
fn zebar_json() -> Value {
    let available = winpath::zebar_installed();
    json!({
        "available": available,
        "enabled": available && winpath::zebar_enabled(),
        "running": available && winpath::zebar_running(),
    })
}

fn zebar_set(args: &Value) -> anyhow::Result<Value> {
    let on = args
        .get("on")
        .and_then(Value::as_bool)
        .context("falta 'on'")?;
    winpath::set_zebar(on).context("zebar")?;
    Ok(zebar_json())
}
