//! Works out, from a system's working directory, what lazygit and lazydocker should open.

use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool {
    Lazygit,
    Lazydocker,
    /// Editor, embedded like the others; starts at the git root of the folder it is given.
    Nvim,
    /// System monitor; not tied to a system, runs in its own embedded tab.
    Btop,
    /// Personal dashboard (wtfutil/wtf); global like btop, installed with `go install`.
    Wtf,
    /// Spotify client (spotatui); global like btop.
    Spotify,
    /// Postgres client; opens the database of a system through its pgcli alias (see `pgcli`).
    Pgcli,
    /// SQL client with its own connection picker; global like btop, installed with `go install`.
    Lazysql,
    /// API client (ATAC); runs in the folder of the selected system (its collections live in the cwd), `$HOME` without one.
    Atac,
    /// WhatsApp client (wptui, binary `wp-tui`); global like btop.
    Whatsapp,
    /// Video downloader (yt-dlp); global like btop. Runs behind a small prompt that asks for the link (see `YTDLP_SCRIPT`).
    YtDlp,
    /// A connection of the SSH tab: `ssh` with the arguments of an entry of `ssh.toml`.
    Ssh,
    /// Claude Code; the account (work or personal) is picked from the Início, see `claude`.
    Claude,
}

impl Tool {
    pub fn name(self) -> &'static str {
        match self {
            Tool::Lazygit => "lazygit",
            Tool::Lazydocker => "lazydocker",
            Tool::Nvim => "nvim",
            Tool::Btop => "btop",
            Tool::Wtf => "wtf",
            Tool::Spotify => "spotatui",
            Tool::Pgcli => "pgcli",
            Tool::Lazysql => "lazysql",
            Tool::Atac => "atac",
            Tool::Whatsapp => "wp-tui",
            Tool::YtDlp => "yt-dlp",
            Tool::Ssh => "ssh",
            Tool::Claude => "claude",
        }
    }
}

#[derive(Clone)]
pub struct Launch {
    pub tool: Tool,
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: Vec<(String, String)>,
    /// Tab label, e.g. `lazygit:acme-backend`.
    pub label: String,
    /// What was inferred, for the menu (repo root / compose file).
    pub detail: String,
}

/// The environment can carry a password (lazysql reads `PGPASSWORD`), so `Debug` shows only the variable names.
impl std::fmt::Debug for Launch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let env: Vec<&str> = self.env.iter().map(|(k, _)| k.as_str()).collect();
        f.debug_struct("Launch")
            .field("tool", &self.tool)
            .field("program", &self.program)
            .field("args", &self.args)
            .field("cwd", &self.cwd)
            .field("env", &env)
            .field("label", &self.label)
            .field("detail", &self.detail)
            .finish()
    }
}

/// Prompt in front of yt-dlp (`$1` = its path). Empty link cancels; `--` keeps a link from being read as an option;
/// it always waits for Enter so the result stays visible, and exits with yt-dlp's status (a failure keeps the tab open).
const YTDLP_SCRIPT: &str = r#"printf 'link (ou ytsearch5:termo; vazio cancela): '; read -r url; [ -n "$url" ] || exit 0; "$1" -- "$url"; s=$?; printf '\nyt-dlp terminou (status %s). Enter fecha. ' "$s"; read -r _; exit "$s""#;

const COMPOSE_FILES: [&str; 4] = [
    "docker-compose.yml",
    "docker-compose.yaml",
    "compose.yml",
    "compose.yaml",
];

/// Closest ancestor (or `dir` itself) holding a `.git`.
pub fn git_root(dir: &Path) -> Option<PathBuf> {
    dir.ancestors()
        .find(|d| d.join(".git").exists())
        .map(Path::to_path_buf)
}

pub fn compose_file(dir: &Path) -> Option<PathBuf> {
    COMPOSE_FILES
        .iter()
        .map(|n| dir.join(n))
        .find(|p| p.is_file())
}

pub fn find_in_path(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

fn base_name(dir: &Path) -> String {
    dir.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| dir.display().to_string())
}

/// `Err` carries the human reason the tool cannot open for this system.
pub fn plan(
    tool: Tool,
    service_cwd: &Path,
    find: &dyn Fn(&str) -> Option<PathBuf>,
    home: &Path,
) -> Result<Launch, String> {
    // `go install` puts wtf and lazysql in ~/go/bin, which is often not in PATH
    let go_bin = || {
        matches!(tool, Tool::Wtf | Tool::Lazysql)
            .then(|| home.join("go/bin").join(tool.name()))
            .filter(|p| p.is_file())
    };
    // the wptui release is usually dropped in ~/.local/bin
    let local_bin = || {
        (tool == Tool::Whatsapp)
            .then(|| home.join(".local/bin/wp-tui"))
            .filter(|p| p.is_file())
    };
    // `cargo install` puts atac in ~/.cargo/bin
    let cargo_bin = || {
        (tool == Tool::Atac)
            .then(|| home.join(".cargo/bin/atac"))
            .filter(|p| p.is_file())
    };
    // spotatui is also installed as `spt` by some packages
    let spt = || (tool == Tool::Spotify).then(|| find("spt")).flatten();
    let program = find(tool.name())
        .or_else(go_bin)
        .or_else(cargo_bin)
        .or_else(local_bin)
        .or_else(spt)
        .ok_or_else(|| match tool {
            Tool::Atac => "atac não encontrado no PATH (cargo install atac)".to_string(),
            Tool::Whatsapp => {
                "wp-tui não encontrado no PATH (github.com/Andiveli/wptui/releases)".to_string()
            }
            Tool::YtDlp => "yt-dlp não encontrado no PATH (pacman -S yt-dlp ffmpeg)".to_string(),
            _ => format!("{} não encontrado no PATH", tool.name()),
        })?;
    match tool {
        Tool::Lazygit => {
            let root = git_root(service_cwd)
                .ok_or_else(|| format!("{} não é um repositório git", service_cwd.display()))?;
            let mut env = Vec::new();
            // the theme engine exports this in zsh; rebuild it when the hub was not started from one
            if std::env::var_os("LG_CONFIG_FILE").is_none() {
                let files: Vec<String> = [
                    home.join(".config/lazygit/config.yml"),
                    home.join(".config/theme/build/current/lazygit.yml"),
                ]
                .into_iter()
                .filter(|p| p.exists())
                .map(|p| p.display().to_string())
                .collect();
                if !files.is_empty() {
                    env.push(("LG_CONFIG_FILE".to_string(), files.join(",")));
                }
            }
            Ok(Launch {
                tool,
                program,
                args: Vec::new(),
                label: format!("lazygit:{}", base_name(&root)),
                detail: format!("repo {}", root.display()),
                cwd: root,
                env,
            })
        }
        Tool::Btop => Ok(Launch {
            tool,
            program,
            args: Vec::new(),
            label: "btop".into(),
            detail: "monitor do sistema".into(),
            cwd: home.to_path_buf(),
            env: Vec::new(),
        }),
        Tool::Atac => {
            // a system gets its own collections in `<system>/.atac`; without one (cwd is $HOME) atac uses its global folder
            let project = service_cwd != home;
            let dir = service_cwd.join(".atac");
            // a failure here is not fatal: atac reports it itself if it cannot use the folder
            let _ = project.then(|| std::fs::create_dir_all(&dir));
            Ok(Launch {
                tool,
                program,
                args: if project {
                    vec!["-d".into(), dir.display().to_string()]
                } else {
                    Vec::new()
                },
                label: if project {
                    format!("atac:{}", base_name(service_cwd))
                } else {
                    "atac".into()
                },
                detail: if project {
                    format!("coleções em {}", dir.display())
                } else {
                    "cliente de API (coleções globais)".into()
                },
                cwd: service_cwd.to_path_buf(),
                env: Vec::new(),
            })
        }
        Tool::Whatsapp => Ok(Launch {
            tool,
            program,
            args: Vec::new(),
            label: "whatsapp".into(),
            detail: "cliente WhatsApp (wptui)".into(),
            cwd: home.to_path_buf(),
            env: Vec::new(),
        }),
        Tool::YtDlp => Ok(Launch {
            tool,
            // bash asks for the link, then runs the yt-dlp found above (`$1`); the defaults come from ~/.config/yt-dlp/config
            program: find("bash").unwrap_or_else(|| PathBuf::from("/bin/bash")),
            args: vec![
                "-c".into(),
                YTDLP_SCRIPT.into(),
                "yt-dlp".into(),
                program.display().to_string(),
            ],
            label: "yt-dlp".into(),
            detail: "baixar vídeo (config em ~/.config/yt-dlp)".into(),
            cwd: home.to_path_buf(),
            env: Vec::new(),
        }),
        Tool::Wtf => Ok(Launch {
            tool,
            program,
            args: Vec::new(),
            label: "wtf".into(),
            detail: "dashboard pessoal".into(),
            cwd: home.to_path_buf(),
            env: Vec::new(),
        }),
        Tool::Spotify => Ok(Launch {
            tool,
            program,
            args: Vec::new(),
            label: "spotify".into(),
            detail: "spotatui".into(),
            cwd: home.to_path_buf(),
            env: Vec::new(),
        }),
        Tool::Pgcli => Ok(Launch {
            tool,
            program,
            args: Vec::new(),
            label: "pgcli".into(),
            detail: "banco padrão do pgcli".into(),
            cwd: home.to_path_buf(),
            env: Vec::new(),
        }),
        Tool::Ssh => Ok(Launch {
            tool,
            program,
            args: Vec::new(),
            label: "ssh".into(),
            detail: "conexão SSH".into(),
            cwd: home.to_path_buf(),
            env: Vec::new(),
        }),
        Tool::Claude => Ok(Launch {
            tool,
            program,
            args: Vec::new(),
            label: "claude".into(),
            detail: "Claude Code".into(),
            cwd: service_cwd.to_path_buf(),
            env: Vec::new(),
        }),
        Tool::Lazysql => Ok(Launch {
            tool,
            program,
            args: Vec::new(),
            label: "lazysql".into(),
            detail: "seletor de conexões".into(),
            cwd: home.to_path_buf(),
            env: Vec::new(),
        }),
        Tool::Nvim => {
            let root = git_root(service_cwd).unwrap_or_else(|| service_cwd.to_path_buf());
            Ok(Launch {
                tool,
                program,
                args: Vec::new(),
                label: format!("nvim:{}", base_name(&root)),
                detail: format!("nvim em {}", root.display()),
                cwd: root,
                env: Vec::new(),
            })
        }
        Tool::Lazydocker => {
            let file = compose_file(service_cwd)
                .ok_or_else(|| format!("sem docker-compose.yml em {}", service_cwd.display()))?;
            Ok(Launch {
                tool,
                program,
                args: vec!["-f".into(), file.display().to_string()],
                label: format!("lazydocker:{}", base_name(service_cwd)),
                detail: format!("compose {}", file.display()),
                cwd: service_cwd.to_path_buf(),
                env: Vec::new(),
            })
        }
    }
}

/// An `[alias_dsn]` name from the pgcli config: letters, digits, `_`, `-` and `.`, never an option or a url.
fn valid_alias(alias: &str) -> bool {
    !alias.is_empty()
        && !alias.starts_with('-')
        && alias
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// pgcli on a system's database. `alias` names an entry of `[alias_dsn]` in the pgcli config, which keeps the
/// credentials: only that name travels in the arguments, and it is never echoed back in an error.
pub fn pgcli(
    alias: Option<&str>,
    find: &dyn Fn(&str) -> Option<PathBuf>,
    home: &Path,
) -> Result<Launch, String> {
    let mut launch = plan(Tool::Pgcli, home, find, home)?;
    if let Some(alias) = alias {
        if !valid_alias(alias) {
            return Err("alias de banco inválido (use o nome de um [alias_dsn] do pgcli)".into());
        }
        launch.args = vec!["-D".into(), alias.into()];
        launch.label = format!("pgcli:{alias}");
        launch.detail = format!("banco {alias} (alias do pgcli)");
    }
    Ok(launch)
}

/// `%40` -> `@`: the password of a url, as written in the pgcli config.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        match (
            bytes[i],
            bytes.get(i + 1).copied().and_then(hex),
            bytes.get(i + 2).copied().and_then(hex),
        ) {
            (b'%', Some(hi), Some(lo)) => {
                out.push((hi * 16 + lo) as u8);
                i += 3;
            }
            (b, ..) => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The `alias` entry of the `[alias_dsn]` section of the pgcli config, as a url without the password plus the
/// password itself (so it can travel in the environment instead of the arguments). A local server gets
/// `sslmode=disable` because lib/pq insists on SSL by default, unlike pgcli. Errors never echo the dsn.
fn alias_connection(config: &str, alias: &str) -> Result<(String, Option<String>), String> {
    let bad = || {
        "alias não encontrado no [alias_dsn] do pgcli (ou o valor não é uma URL de conexão)"
            .to_string()
    };
    let mut in_section = false;
    let dsn = config
        .lines()
        .find_map(|line| {
            let line = line.trim();
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                in_section = name == "alias_dsn";
                return None;
            }
            if !in_section || line.starts_with('#') {
                return None;
            }
            let (key, value) = line.split_once('=')?;
            (key.trim() == alias).then(|| value.trim().trim_matches(['"', '\'']).to_string())
        })
        .ok_or_else(bad)?;
    let rest = dsn
        .strip_prefix("postgresql://")
        .or_else(|| dsn.strip_prefix("postgres://"))
        .ok_or_else(bad)?;
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    let (userinfo, hostport) = authority
        .rsplit_once('@')
        .map_or((None, authority), |(u, h)| (Some(u), h));
    if hostport.is_empty() {
        return Err(bad());
    }
    let (user, password) =
        match userinfo.map(|u| u.split_once(':').map_or((u, None), |(u, p)| (u, Some(p)))) {
            Some((u, p)) => (Some(u), p.map(percent_decode).filter(|p| !p.is_empty())),
            None => (None, None),
        };
    let (db, query) = path.split_once('?').unwrap_or((path, ""));
    let mut query = query.to_string();
    if matches!(hostport.split(':').next(), Some("localhost" | "127.0.0.1"))
        && !query.contains("sslmode=")
    {
        if !query.is_empty() {
            query.push('&');
        }
        query.push_str("sslmode=disable");
    }
    let mut url = format!(
        "postgres://{}{hostport}/{db}",
        user.map(|u| format!("{u}@")).unwrap_or_default()
    );
    if !query.is_empty() {
        url.push('?');
        url.push_str(&query);
    }
    Ok((url, password))
}

/// lazysql straight into a system's database, or on its own connection picker without an `alias`.
/// `pgcli_config` is the text of the pgcli config. The url carries no password: it goes in `PGPASSWORD`.
pub fn lazysql(
    alias: Option<&str>,
    find: &dyn Fn(&str) -> Option<PathBuf>,
    home: &Path,
    pgcli_config: &str,
) -> Result<Launch, String> {
    let mut launch = plan(Tool::Lazysql, home, find, home)?;
    if let Some(alias) = alias {
        let (url, password) = alias_connection(pgcli_config, alias)?;
        launch.args = vec![url];
        launch.env = password
            .map(|p| ("PGPASSWORD".to_string(), p))
            .into_iter()
            .collect();
        launch.label = format!("lazysql:{alias}");
        launch.detail = format!("banco {alias} (alias do pgcli)");
    }
    Ok(launch)
}

/// A connection from the SSH tab: `args` go to `ssh` exactly as written in `ssh.toml` (key file, user@host, alias...).
pub fn ssh(
    id: &str,
    description: &str,
    args: &[String],
    find: &dyn Fn(&str) -> Option<PathBuf>,
    home: &Path,
) -> Result<Launch, String> {
    let target = args
        .last()
        .ok_or_else(|| "conexão sem argumentos".to_string())?;
    let mut launch = plan(Tool::Ssh, home, find, home)?;
    launch.args = args.to_vec();
    launch.label = format!("ssh:{id}");
    launch.detail = if description.is_empty() {
        format!("ssh {target}")
    } else {
        description.to_string()
    };
    Ok(launch)
}

/// Claude Code in `cwd` on one of the two accounts, like the shell aliases: work is plain `claude`
/// (`~/.claude`), personal sets `CLAUDE_CONFIG_DIR=~/.claude-personal`. The terminal drops any inherited
/// `CLAUDE_CONFIG_DIR`, so the account never depends on how the hub itself was started.
pub fn claude(
    personal: bool,
    cwd: &Path,
    find: &dyn Fn(&str) -> Option<PathBuf>,
    home: &Path,
) -> Result<Launch, String> {
    let mut launch = plan(Tool::Claude, cwd, find, home)?;
    if personal {
        launch.env = vec![(
            "CLAUDE_CONFIG_DIR".to_string(),
            home.join(".claude-personal").display().to_string(),
        )];
        launch.label = "claude-personal".into();
        launch.detail = "Claude Code, conta pessoal".into();
    } else {
        launch.label = "claude-work".into();
        launch.detail = "Claude Code, conta de trabalho".into();
    }
    Ok(launch)
}

/// Arguments of `tmux new-window` that run `launch` in a new window named after its label. Nothing passes
/// through a shell. The program goes through `env` when the launch sets variables, and for Claude always: a
/// launch without any drops the tmux server's own `CLAUDE_CONFIG_DIR`, so the account is never inherited.
pub fn tmux_window_args(launch: &Launch) -> Vec<String> {
    let mut args: Vec<String> = [
        "new-window",
        "-n",
        &launch.label,
        "-c",
        &launch.cwd.to_string_lossy(),
        "--",
    ]
    .map(String::from)
    .into();
    if !launch.env.is_empty() || launch.tool == Tool::Claude {
        args.push("env".into());
        if launch.env.is_empty() {
            args.extend(["-u".to_string(), "CLAUDE_CONFIG_DIR".to_string()]);
        }
        args.extend(launch.env.iter().map(|(k, v)| format!("{k}={v}")));
    }
    args.push(launch.program.to_string_lossy().into_owned());
    args.extend(launch.args.iter().cloned());
    args
}

fn tmux(args: &[String]) -> Result<(), String> {
    let out = std::process::Command::new("tmux")
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("tmux: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "tmux: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

/// Opens `launch` in a new tmux window (which becomes the current one). Needs the hub to run inside tmux.
/// With `reuse`, a window of this session that already has the launch's label (exact name) is selected
/// instead, for programs that should run once (spotatui).
pub fn open_in_tmux(launch: &Launch, reuse: bool) -> Result<(), String> {
    if std::env::var_os("TMUX").is_none() {
        return Err("o hub não está rodando dentro do tmux".into());
    }
    if reuse
        && tmux(&[
            "select-window".into(),
            "-t".into(),
            format!(":={}", launch.label),
        ])
        .is_ok()
    {
        return Ok(());
    }
    tmux(&tmux_window_args(launch))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("crater-inspect-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn fake(name: &str) -> Option<PathBuf> {
        Some(PathBuf::from(format!("/usr/bin/{name}")))
    }

    #[test]
    fn git_root_walks_up_and_compose_only_looks_in_place() {
        let base = tmp("root");
        std::fs::create_dir_all(base.join(".git")).unwrap();
        std::fs::create_dir_all(base.join("sub/deep")).unwrap();
        std::fs::write(base.join("compose.yaml"), "").unwrap();
        assert_eq!(git_root(&base.join("sub/deep")), Some(base.clone()));
        assert_eq!(compose_file(&base), Some(base.join("compose.yaml")));
        assert_eq!(compose_file(&base.join("sub")), None);
    }

    #[test]
    fn lazygit_opens_the_repo_root_and_lazydocker_the_compose_file() {
        let base = tmp("plan");
        std::fs::create_dir_all(base.join(".git")).unwrap();
        std::fs::create_dir_all(base.join("app")).unwrap();
        std::fs::write(base.join("app/docker-compose.yml"), "").unwrap();

        let git = plan(Tool::Lazygit, &base.join("app"), &fake, &base).unwrap();
        assert_eq!(git.cwd, base);
        assert!(git.label.starts_with("lazygit:crater-inspect-plan"));

        let dock = plan(Tool::Lazydocker, &base.join("app"), &fake, &base).unwrap();
        assert_eq!(dock.cwd, base.join("app"));
        assert_eq!(
            dock.args,
            ["-f", base.join("app/docker-compose.yml").to_str().unwrap()]
        );
        assert_eq!(dock.label, "lazydocker:app");
    }

    #[test]
    fn lazysql_is_global_opens_its_own_picker_and_is_found_in_go_bin() {
        let base = tmp("lazysql");
        let l = plan(Tool::Lazysql, &base.join("anywhere"), &fake, &base).unwrap();
        assert_eq!(
            (l.label.as_str(), l.cwd, l.args.is_empty()),
            ("lazysql", base.clone(), true)
        );
        // `go install` puts it in ~/go/bin, often outside the PATH
        std::fs::create_dir_all(base.join("go/bin")).unwrap();
        std::fs::write(base.join("go/bin/lazysql"), "").unwrap();
        let l = plan(Tool::Lazysql, &base, &|_| None, &base).unwrap();
        assert_eq!(l.program, base.join("go/bin/lazysql"));
    }

    #[test]
    fn pgcli_connects_through_the_alias_and_never_puts_a_password_in_the_arguments() {
        let base = tmp("pgcli");
        let l = pgcli(Some("acme"), &fake, &base).unwrap();
        assert_eq!(l.args, ["-D", "acme"]);
        assert_eq!((l.label.as_str(), l.cwd), ("pgcli:acme", base.clone()));
        assert!(l.detail.contains("acme"));
        let plain = pgcli(None, &fake, &base).unwrap();
        assert!(plain.args.is_empty() && plain.label == "pgcli");
        // an alias is a name from the pgcli config, never an option or a url with credentials
        for bad in ["", "-h", "a b", "postgres://u:p@h/db"] {
            assert!(pgcli(Some(bad), &fake, &base).is_err(), "{bad:?}");
        }
        assert!(
            pgcli(Some("acme"), &|_| None, &base)
                .unwrap_err()
                .contains("não encontrado no PATH")
        );
    }

    const PGCLI_CONFIG: &str = "[main]\nsmart_completion = True\n\n[alias_dsn]\n# example_dsn = postgresql://user:pw@host/db\nacme = postgresql://postgres:s3cr%40t@localhost:5432/acme\nremoto = postgresql://app:abc@db.example.com:5432/app?sslmode=require\nsempw = postgresql://postgres@127.0.0.1/x\nlibpq = host=localhost dbname=x\n\n[alias_dsn.init-commands]\nacme = SET search_path TO s\nso_aqui = postgresql://u:p@h/db\n";

    #[test]
    fn lazysql_goes_straight_to_the_alias_database_with_the_password_only_in_the_environment() {
        let base = tmp("lazysql-db");
        let l = lazysql(Some("acme"), &fake, &base, PGCLI_CONFIG).unwrap();
        // a local server has no SSL and lib/pq would insist on it; the password stays out of the arguments
        assert_eq!(
            l.args,
            ["postgres://postgres@localhost:5432/acme?sslmode=disable"]
        );
        assert_eq!(l.env, [("PGPASSWORD".to_string(), "s3cr@t".to_string())]);
        assert_eq!(
            (l.label.as_str(), l.cwd.clone()),
            ("lazysql:acme", base.clone())
        );
        assert!(
            !format!("{l:?}").contains("s3cr"),
            "Debug must not print the environment values"
        );
        // without an alias it is still the plain connection picker
        let plain = lazysql(None, &fake, &base, "").unwrap();
        assert!(plain.args.is_empty() && plain.env.is_empty() && plain.label == "lazysql");
    }

    #[test]
    fn lazysql_keeps_a_remote_servers_ssl_and_needs_no_password_when_there_is_none() {
        let base = tmp("lazysql-ssl");
        let remote = lazysql(Some("remoto"), &fake, &base, PGCLI_CONFIG).unwrap();
        assert_eq!(
            remote.args,
            ["postgres://app@db.example.com:5432/app?sslmode=require"]
        );
        assert_eq!(remote.env, [("PGPASSWORD".to_string(), "abc".to_string())]);
        let local = lazysql(Some("sempw"), &fake, &base, PGCLI_CONFIG).unwrap();
        assert_eq!(
            local.args,
            ["postgres://postgres@127.0.0.1/x?sslmode=disable"]
        );
        assert!(local.env.is_empty());
    }

    #[test]
    fn lazysql_errors_never_echo_the_connection() {
        let base = tmp("lazysql-err");
        // an unknown alias, one only in another section, and a non-url dsn
        for alias in ["naoexiste", "so_aqui", "libpq", "-x"] {
            let err = lazysql(Some(alias), &fake, &base, PGCLI_CONFIG).unwrap_err();
            assert!(
                !err.contains("s3cr") && !err.contains("postgres://") && !err.contains("localhost"),
                "{err}"
            );
        }
        assert!(
            lazysql(Some("acme"), &|_| None, &base, PGCLI_CONFIG)
                .unwrap_err()
                .contains("não encontrado no PATH")
        );
    }

    #[test]
    fn ssh_opens_the_entry_arguments_as_given_and_names_the_target_when_there_is_no_description() {
        let base = tmp("ssh");
        let l = ssh(
            "prod-box",
            "Chromebook",
            &["prod-box".to_string()],
            &fake,
            &base,
        )
        .unwrap();
        assert_eq!(
            (l.label.as_str(), l.detail.as_str(), l.cwd.clone()),
            ("ssh:prod-box", "Chromebook", base.clone())
        );
        assert_eq!(l.args, ["prod-box"]);
        assert!(l.env.is_empty());
        let args: Vec<String> = ["-o", "IdentitiesOnly=yes", "-i", "/k.pem", "ubuntu@qa"]
            .map(String::from)
            .to_vec();
        assert_eq!(
            ssh("qa", "", &args, &fake, &base).unwrap().detail,
            "ssh ubuntu@qa"
        );
        assert!(
            ssh("x", "", &[], &fake, &base).is_err(),
            "nothing to connect to"
        );
        assert!(
            ssh("x", "", &args, &|_| None, &base)
                .unwrap_err()
                .contains("não encontrado no PATH")
        );
    }

    #[test]
    fn btop_is_global_and_runs_from_home() {
        let base = tmp("btop");
        let l = plan(Tool::Btop, &base.join("anywhere"), &fake, &base).unwrap();
        assert_eq!((l.label.as_str(), l.cwd), ("btop", base.clone()));
        assert!(
            plan(Tool::Btop, &base, &|_| None, &base)
                .unwrap_err()
                .contains("não encontrado no PATH")
        );
    }

    #[test]
    fn wtf_is_global_and_runs_from_home() {
        let base = tmp("wtf");
        let l = plan(Tool::Wtf, &base.join("anywhere"), &fake, &base).unwrap();
        assert_eq!(
            (l.label.as_str(), l.cwd, l.program),
            ("wtf", base.clone(), PathBuf::from("/usr/bin/wtf"))
        );
    }

    #[test]
    fn whatsapp_is_global_and_says_where_to_get_it() {
        let base = tmp("wpp");
        let fake = |n: &str| (n == "wp-tui").then(|| PathBuf::from("/usr/bin/wp-tui"));
        let l = plan(Tool::Whatsapp, &base.join("anywhere"), &fake, &base).unwrap();
        assert_eq!(
            (l.label.as_str(), l.detail.as_str()),
            ("whatsapp", "cliente WhatsApp (wptui)")
        );
        assert_eq!(
            (
                l.program.clone(),
                l.cwd.clone(),
                l.args.is_empty(),
                l.env.is_empty()
            ),
            (PathBuf::from("/usr/bin/wp-tui"), base.clone(), true, true)
        );
        // fallback to ~/.local/bin
        std::fs::create_dir_all(base.join(".local/bin")).unwrap();
        std::fs::write(base.join(".local/bin/wp-tui"), "").unwrap();
        assert_eq!(
            plan(Tool::Whatsapp, &base, &|_| None, &base)
                .unwrap()
                .program,
            base.join(".local/bin/wp-tui")
        );
        std::fs::remove_file(base.join(".local/bin/wp-tui")).unwrap();
        let err = plan(Tool::Whatsapp, &base, &|_| None, &base).unwrap_err();
        assert_eq!(
            err,
            "wp-tui não encontrado no PATH (github.com/Andiveli/wptui/releases)"
        );
    }

    #[test]
    fn ytdlp_is_global_runs_behind_a_link_prompt_and_says_how_to_install_it() {
        let base = tmp("ytdlp");
        let fake = |n: &str| match n {
            "yt-dlp" => Some(PathBuf::from("/usr/bin/yt-dlp")),
            "bash" => Some(PathBuf::from("/usr/bin/bash")),
            _ => None,
        };
        let l = plan(Tool::YtDlp, &base.join("anywhere"), &fake, &base).unwrap();
        assert_eq!(
            (
                l.label.as_str(),
                l.cwd.clone(),
                l.program.clone(),
                l.env.is_empty()
            ),
            ("yt-dlp", base.clone(), PathBuf::from("/usr/bin/bash"), true)
        );
        // the script gets yt-dlp's own path as `$1`, and the link is never spliced into the script text
        assert_eq!(l.args[0], "-c");
        assert_eq!(
            l.args[2..],
            ["yt-dlp".to_string(), "/usr/bin/yt-dlp".to_string()]
        );
        assert!(l.args[1].contains(r#""$1" -- "$url""#));
        let err = plan(Tool::YtDlp, &base, &|_| None, &base).unwrap_err();
        assert_eq!(
            err,
            "yt-dlp não encontrado no PATH (pacman -S yt-dlp ffmpeg)"
        );
    }

    #[test]
    fn atac_runs_in_the_system_folder_and_says_how_to_install_it() {
        let base = tmp("atac");
        let fake = |n: &str| (n == "atac").then(|| PathBuf::from("/usr/bin/atac"));
        let proj = base.join("proj");
        let l = plan(Tool::Atac, &proj, &fake, &base).unwrap();
        let dir = proj.join(".atac");
        assert_eq!(
            (l.label.as_str(), l.cwd.clone(), l.args.clone()),
            (
                "atac:proj",
                proj.clone(),
                vec!["-d".to_string(), dir.display().to_string()]
            )
        );
        assert!(dir.is_dir(), "the collections folder is created");
        // without a system (cwd = $HOME) atac keeps its global folder: no -d
        let g = plan(Tool::Atac, &base, &fake, &base).unwrap();
        assert_eq!((g.label.as_str(), g.args.is_empty()), ("atac", true));
        // `cargo install` puts it in ~/.cargo/bin, often outside the PATH
        std::fs::create_dir_all(base.join(".cargo/bin")).unwrap();
        std::fs::write(base.join(".cargo/bin/atac"), "").unwrap();
        assert_eq!(
            plan(Tool::Atac, &base, &|_| None, &base).unwrap().program,
            base.join(".cargo/bin/atac")
        );
        std::fs::remove_file(base.join(".cargo/bin/atac")).unwrap();
        let err = plan(Tool::Atac, &proj, &|_| None, &base).unwrap_err();
        assert_eq!(err, "atac não encontrado no PATH (cargo install atac)");
    }

    #[test]
    fn spotify_is_global_and_runs_spotatui_from_home() {
        let base = tmp("spotify");
        let fake = |n: &str| (n == "spotatui").then(|| PathBuf::from("/usr/bin/spotatui"));
        let l = plan(Tool::Spotify, &base.join("anywhere"), &fake, &base).unwrap();
        assert_eq!(
            (l.label.as_str(), l.cwd, l.program),
            ("spotify", base.clone(), PathBuf::from("/usr/bin/spotatui"))
        );
    }

    #[test]
    fn spotify_is_global_and_runs_spt_from_home() {
        let base = tmp("spotify");
        let fake = |n: &str| (n == "spt").then(|| PathBuf::from("/usr/bin/spt"));
        let l = plan(Tool::Spotify, &base.join("anywhere"), &fake, &base).unwrap();
        assert_eq!(
            (l.label.as_str(), l.cwd, l.program),
            ("spotify", base.clone(), PathBuf::from("/usr/bin/spt"))
        );
    }

    #[test]
    fn wtf_falls_back_to_go_bin_when_it_is_not_in_path() {
        let base = tmp("wtf-gobin");
        let err = plan(Tool::Wtf, &base, &|_| None, &base).unwrap_err();
        assert!(err.contains("não encontrado no PATH"), "{err}");

        std::fs::create_dir_all(base.join("go/bin")).unwrap();
        std::fs::write(base.join("go/bin/wtf"), "").unwrap();
        let l = plan(Tool::Wtf, &base, &|_| None, &base).unwrap();
        assert_eq!(l.program, base.join("go/bin/wtf"));
        // only wtf gets the fallback
        assert!(plan(Tool::Btop, &base, &|_| None, &base).is_err());
    }

    #[test]
    fn explains_why_a_tool_is_unavailable() {
        let base = tmp("why");
        let no_git = plan(Tool::Lazygit, &base, &fake, &base).unwrap_err();
        assert!(no_git.contains("não é um repositório git"), "{no_git}");
        let no_compose = plan(Tool::Lazydocker, &base, &fake, &base).unwrap_err();
        assert!(
            no_compose.contains("sem docker-compose.yml"),
            "{no_compose}"
        );
        let missing = plan(Tool::Lazygit, &base, &|_| None, &base).unwrap_err();
        assert!(missing.contains("não encontrado no PATH"), "{missing}");
    }

    #[test]
    fn claude_work_is_plain_and_personal_sets_its_config_dir() {
        let (cwd, home) = (PathBuf::from("/work/proj"), PathBuf::from("/home/u"));
        let work = claude(false, &cwd, &fake, &home).unwrap();
        assert_eq!(
            (work.tool, work.label.as_str(), work.cwd.as_path()),
            (Tool::Claude, "claude-work", cwd.as_path())
        );
        assert!(work.args.is_empty() && work.env.is_empty());
        let personal = claude(true, &cwd, &fake, &home).unwrap();
        assert_eq!(personal.label, "claude-personal");
        assert_eq!(
            personal.env,
            vec![(
                "CLAUDE_CONFIG_DIR".to_string(),
                "/home/u/.claude-personal".to_string()
            )]
        );
        assert!(
            claude(true, &cwd, &|_| None, &home)
                .unwrap_err()
                .contains("claude")
        );
    }

    #[test]
    fn tmux_window_args_run_claude_through_env_without_a_shell() {
        let (cwd, home) = (PathBuf::from("/work/proj"), PathBuf::from("/home/u"));
        let work = tmux_window_args(&claude(false, &cwd, &fake, &home).unwrap());
        assert_eq!(
            work,
            [
                "new-window",
                "-n",
                "claude-work",
                "-c",
                "/work/proj",
                "--",
                "env",
                "-u",
                "CLAUDE_CONFIG_DIR",
                "/usr/bin/claude"
            ]
        );
        let personal = tmux_window_args(&claude(true, &cwd, &fake, &home).unwrap());
        assert_eq!(
            personal,
            [
                "new-window",
                "-n",
                "claude-personal",
                "-c",
                "/work/proj",
                "--",
                "env",
                "CLAUDE_CONFIG_DIR=/home/u/.claude-personal",
                "/usr/bin/claude"
            ]
        );
    }

    #[test]
    fn tmux_window_args_skip_env_for_other_tools() {
        let home = PathBuf::from("/home/u");
        let spotify = plan(Tool::Spotify, &home, &fake, &home).unwrap();
        assert_eq!(
            tmux_window_args(&spotify),
            [
                "new-window",
                "-n",
                "spotify",
                "-c",
                "/home/u",
                "--",
                "/usr/bin/spotatui"
            ]
        );
    }
}
