//! Worker config: `~/.config/regolith/bots.toml` (override with `HUB_BOTS_CONFIG`).

use anyhow::{Context, bail};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const EXAMPLE: &str = r#"# chmod 600 this file: it holds tokens
base_url = "http://localhost:8000"
worker_token = "<same value as BOT_WORKER_TOKEN in the backend .env>"
# admin_token = "<token from POST /api/login>"   # only for the hub BOTS tab
# worker_id = "my-pc"     # default: hostname
# poll_seconds = 10
# telegram_token = "<Bot API token>"   # enables the built-in telegram.dispatch (env BOT_TELEGRAM_TOKEN)
# telegram_api_base = "https://api.telegram.org"   # tests only

# Supplier credentials (enable the built-in supplier.import; env BOT_<SLUG>_APP_ID / BOT_<SLUG>_SECRET win):
# [suppliers.shopee]
# app_id = "<Shopee Affiliate AppID>"
# secret = "<Shopee Affiliate Secret>"
# endpoint = "https://open-api.affiliate.shopee.com.br/graphql"   # optional
# item_delay_ms = 2000   # optional; pause between items of a supplier.price_sync batch (0..60000)

[executors."meu.tipo"]
command = ["/home/me/bots/run", "--send"]
cwd = "~/bots"
"#;

#[derive(Deserialize)]
pub struct Executor {
    pub command: Vec<String>,
    pub cwd: Option<String>,
}

/// Suppliers the worker knows by slug; only used to read `BOT_<SLUG>_*` env credentials.
const ENV_SUPPLIERS: &[&str] = &["shopee"];

#[derive(Deserialize, Default)]
struct RawSupplier {
    app_id: Option<String>,
    secret: Option<String>,
    endpoint: Option<String>,
    item_delay_ms: Option<u64>,
}

/// Default pause between two items of a `supplier.price_sync` batch.
pub const DEFAULT_ITEM_DELAY_MS: u64 = 2000;
pub const MAX_ITEM_DELAY_MS: u64 = 60_000;

/// Credentials of one supplier (never in Debug).
#[derive(Clone)]
pub struct Supplier {
    pub app_id: String,
    pub secret: String,
    /// Overrides the supplier's default API endpoint.
    pub endpoint: Option<String>,
    /// Pause between items of a `supplier.price_sync` batch (rate limits are shared per AppId).
    pub item_delay_ms: u64,
}

impl std::fmt::Debug for Supplier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Supplier")
            .field("endpoint", &self.endpoint)
            .field("item_delay_ms", &self.item_delay_ms)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
struct Raw {
    base_url: String,
    #[serde(default)]
    worker_token: String,
    admin_token: Option<String>,
    worker_id: Option<String>,
    poll_seconds: Option<u64>,
    telegram_token: Option<String>,
    telegram_api_base: Option<String>,
    #[serde(default)]
    executors: BTreeMap<String, Executor>,
    #[serde(default)]
    suppliers: BTreeMap<String, RawSupplier>,
}

pub struct Config {
    pub base_url: String,
    pub worker_token: String,
    /// Sanctum token of an admin, used by the hub's BOTS tab.
    pub admin_token: Option<String>,
    pub worker_id: String,
    pub poll_seconds: u64,
    /// Bot API token for the built-in `telegram.dispatch` (never in Debug).
    pub telegram_token: Option<String>,
    /// Bot API base URL; only changed to point tests at a fake.
    pub telegram_api_base: String,
    pub executors: BTreeMap<String, Executor>,
    /// Supplier slug -> credentials; only suppliers with both `app_id` and `secret`.
    pub suppliers: BTreeMap<String, Supplier>,
    /// File-only settings of every `[suppliers.<slug>]` table (endpoint, delay), kept even without
    /// credentials in the file so env-provided credentials still get them.
    supplier_extras: BTreeMap<String, (Option<String>, u64)>,
}

// The token must never reach a log, so Debug is hand-written.
impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("base_url", &self.base_url)
            .field("worker_id", &self.worker_id)
            .field("poll_seconds", &self.poll_seconds)
            .finish_non_exhaustive()
    }
}

pub fn config_path() -> PathBuf {
    if let Some(p) = std::env::var_os("HUB_BOTS_CONFIG") {
        return PathBuf::from(p);
    }
    config_dir().join("bots.toml")
}

/// True when group or others can read/write the file (mode & 0o077).
pub fn mode_too_open(mode: u32) -> bool {
    mode & 0o077 != 0
}

/// Warning text (no secrets) when the config file is readable by group/other.
pub fn permissions_warning(path: &Path) -> Option<String> {
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(path).ok()?.permissions().mode();
    mode_too_open(mode).then(|| {
        format!(
            "{} tem permissões abertas ({:03o}); rode: chmod 600 {}",
            path.display(),
            mode & 0o777,
            path.display()
        )
    })
}

pub fn expand_home(path: &str) -> PathBuf {
    match (path.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => Path::new(&home).join(rest),
        _ => PathBuf::from(path),
    }
}

fn hostname() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname")
        .map(|s| s.trim().to_string())
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "hub-worker".into())
}

pub fn load(path: &Path) -> anyhow::Result<Config> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => bail!(
            "config not found: {}\ncreate it with something like:\n\n{EXAMPLE}",
            path.display()
        ),
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    };
    let mut cfg = parse(
        &text,
        std::env::var("BOT_WORKER_TOKEN").ok(),
        std::env::var("BOT_ADMIN_TOKEN").ok(),
    )?;
    if let Some(t) = std::env::var("BOT_TELEGRAM_TOKEN")
        .ok()
        .filter(|t| !t.trim().is_empty())
    {
        cfg.set_telegram_token(t)?;
    }
    cfg.apply_supplier_env(|k| std::env::var(k).ok())?;
    Ok(cfg)
}

impl Config {
    /// `BOT_<SLUG>_APP_ID` / `BOT_<SLUG>_SECRET` take priority over the file.
    pub fn apply_supplier_env(
        &mut self,
        get: impl Fn(&str) -> Option<String>,
    ) -> anyhow::Result<()> {
        for slug in ENV_SUPPLIERS {
            let up = slug.to_uppercase();
            let pick = |name: &str| {
                get(&format!("BOT_{up}_{name}"))
                    .map(|v| v.trim().to_string())
                    .filter(|v| !v.is_empty())
            };
            let (app_id, secret) = (pick("APP_ID"), pick("SECRET"));
            if app_id.is_none() && secret.is_none() {
                continue;
            }
            let cur = self.suppliers.get(*slug).cloned();
            let (endpoint, item_delay_ms) = match (&cur, self.supplier_extras.get(*slug)) {
                (Some(c), _) => (c.endpoint.clone(), c.item_delay_ms),
                (None, Some((e, d))) => (e.clone(), *d),
                (None, None) => (None, DEFAULT_ITEM_DELAY_MS),
            };
            let sup = Supplier {
                app_id: app_id
                    .or(cur.as_ref().map(|c| c.app_id.clone()))
                    .unwrap_or_default(),
                secret: secret
                    .or(cur.as_ref().map(|c| c.secret.clone()))
                    .unwrap_or_default(),
                endpoint,
                item_delay_ms,
            };
            if sup.app_id.is_empty() || sup.secret.is_empty() {
                continue;
            }
            check_credential(slug, &sup)?;
            self.suppliers.insert((*slug).into(), sup);
        }
        Ok(())
    }

    pub fn set_telegram_token(&mut self, token: String) -> anyhow::Result<()> {
        let token = token.trim().to_string();
        if token.chars().any(|c| c.is_control() || c.is_whitespace()) {
            bail!("telegram_token must be a single token without spaces");
        }
        self.telegram_token = Some(token).filter(|t| !t.is_empty());
        Ok(())
    }

    /// The worker needs its token; the BOTS tab does not.
    pub fn require_worker_token(&self) -> anyhow::Result<()> {
        if self.worker_token.is_empty() {
            bail!("worker_token missing (set it in the config or in BOT_WORKER_TOKEN)");
        }
        if self.worker_token.contains(['\n', '\r']) {
            bail!("worker_token must be a single line");
        }
        Ok(())
    }
}

/// Credentials are signed into requests, so the endpoint must be https, or plain http to the local machine (tests).
fn endpoint_allowed(e: &str) -> bool {
    if e.starts_with("https://") {
        return true;
    }
    let Some(rest) = e.strip_prefix("http://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = if host.starts_with('[') {
        host.split_once(']')
            .map_or(host, |(h, _)| &host[..=h.len()])
    } else {
        host.split(':').next().unwrap_or("")
    };
    matches!(host, "localhost" | "127.0.0.1" | "[::1]")
}

/// Credentials end up in an HTTP header, so they must be a single visible line.
fn check_credential(slug: &str, s: &Supplier) -> anyhow::Result<()> {
    if [&s.app_id, &s.secret]
        .iter()
        .any(|v| v.chars().any(|c| c.is_control() || c.is_whitespace()))
    {
        bail!("suppliers.{slug}: app_id and secret must be single tokens without spaces");
    }
    if s.endpoint.as_deref().is_some_and(|e| !endpoint_allowed(e)) {
        bail!(
            "suppliers.{slug}.endpoint must be https:// (http:// only for localhost, 127.0.0.1 or [::1])"
        );
    }
    Ok(())
}

/// Pure parsing. TOML errors quote the offending line, which may hold the token,
/// so only the message and the line number are reported.
pub fn parse(
    text: &str,
    env_token: Option<String>,
    env_admin: Option<String>,
) -> anyhow::Result<Config> {
    let raw: Raw = toml::from_str(text).map_err(|e| {
        let line = e.span().map(|s| text[..s.start].matches('\n').count() + 1);
        match line {
            Some(l) => anyhow::anyhow!("invalid config (line {l}): {}", e.message()),
            None => anyhow::anyhow!("invalid config: {}", e.message()),
        }
    })?;
    let base_url = raw.base_url.trim().trim_end_matches('/').to_string();
    if !(base_url.starts_with("http://") || base_url.starts_with("https://")) {
        bail!("base_url must start with http:// or https://");
    }
    let worker_token = env_token
        .filter(|t| !t.is_empty())
        .unwrap_or(raw.worker_token);
    let admin_token = env_admin
        .filter(|t| !t.is_empty())
        .or(raw.admin_token)
        .filter(|t| !t.is_empty());
    if admin_token
        .as_deref()
        .is_some_and(|t| t.contains(['\n', '\r']))
    {
        bail!("admin_token must be a single line");
    }
    let telegram_api_base = raw
        .telegram_api_base
        .map(|b| b.trim().trim_end_matches('/').to_string())
        .filter(|b| !b.is_empty())
        .unwrap_or_else(|| "https://api.telegram.org".into());
    if !(telegram_api_base.starts_with("http://") || telegram_api_base.starts_with("https://")) {
        bail!("telegram_api_base must start with http:// or https://");
    }
    for (kind, ex) in &raw.executors {
        if ex.command.is_empty() {
            bail!("executors.{kind}.command is empty");
        }
    }
    let mut suppliers = BTreeMap::new();
    let mut supplier_extras = BTreeMap::new();
    for (slug, r) in raw.suppliers {
        let clean = |v: Option<String>| v.map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
        let endpoint = clean(r.endpoint).map(|e| e.trim_end_matches('/').to_string());
        let item_delay_ms = r.item_delay_ms.unwrap_or(DEFAULT_ITEM_DELAY_MS);
        if item_delay_ms > MAX_ITEM_DELAY_MS {
            bail!("suppliers.{slug}.item_delay_ms must be between 0 and {MAX_ITEM_DELAY_MS}");
        }
        supplier_extras.insert(slug.clone(), (endpoint.clone(), item_delay_ms));
        let (Some(app_id), Some(secret)) = (clean(r.app_id), clean(r.secret)) else {
            continue;
        };
        let sup = Supplier {
            app_id,
            secret,
            endpoint,
            item_delay_ms,
        };
        check_credential(&slug, &sup)?;
        suppliers.insert(slug, sup);
    }
    let worker_id: String = raw
        .worker_id
        .unwrap_or_else(hostname)
        .chars()
        .take(64)
        .collect();
    let mut cfg = Config {
        base_url,
        worker_token,
        admin_token,
        worker_id,
        poll_seconds: raw.poll_seconds.unwrap_or(10).max(1),
        telegram_token: None,
        telegram_api_base,
        executors: raw.executors,
        suppliers,
        supplier_extras,
    };
    if let Some(t) = raw.telegram_token {
        cfg.set_telegram_token(t)?;
    }
    Ok(cfg)
}

/// Job types this worker asks for (the built-in `echo` is always available;
/// `telegram.dispatch` only when a Telegram token is configured and `supplier.import` / `supplier.price_sync`
/// only when some supplier has credentials, so jobs are not claimed otherwise).
pub fn job_types(cfg: &Config) -> Vec<String> {
    let mut types: Vec<String> = cfg.executors.keys().cloned().collect();
    for builtin in ["echo", "echo.test"] {
        if !cfg.executors.contains_key(builtin) {
            types.push(builtin.into());
        }
    }
    if cfg.telegram_token.is_some() && !cfg.executors.contains_key("telegram.dispatch") {
        types.push("telegram.dispatch".into());
    }
    if !cfg.suppliers.is_empty() && !cfg.executors.contains_key(SUPPLIER_IMPORT) {
        types.push(SUPPLIER_IMPORT.into());
    }
    if !cfg.suppliers.is_empty() && !cfg.executors.contains_key(SUPPLIER_PRICE_SYNC) {
        types.push(SUPPLIER_PRICE_SYNC.into());
    }
    types
}

/// Job type of the built-in supplier offer fetch.
pub const SUPPLIER_IMPORT: &str = "supplier.import";

/// Job type of the built-in price check of already registered products.
pub const SUPPLIER_PRICE_SYNC: &str = "supplier.price_sync";

// ---------------------------------------------------------------- environments

/// One backend the hub can talk to: `bots.toml` is "local", `bots-<name>.toml` is "<name>".
#[derive(Clone, Debug, PartialEq)]
pub struct Env {
    pub name: String,
    pub path: PathBuf,
}

pub fn config_dir() -> PathBuf {
    paths::config_dir(
        &std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default(),
    )
}

/// Environment name for a config file name: `bots.toml` -> "local", `bots-prod.toml` -> "prod".
pub fn env_name(path: &Path) -> String {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("local");
    match stem.strip_prefix("bots-") {
        Some(n) if !n.is_empty() => n.to_string(),
        _ => {
            if stem == "bots" {
                "local".into()
            } else {
                stem.to_string()
            }
        }
    }
}

/// File of an environment inside `dir`.
pub fn env_path(dir: &Path, name: &str) -> PathBuf {
    if name == "local" {
        dir.join("bots.toml")
    } else {
        dir.join(format!("bots-{name}.toml"))
    }
}

/// Finds `bots.toml` and every `bots-<name>.toml` in `dir`; "local" first, the rest sorted by name.
pub fn discover_envs(dir: &Path) -> Vec<Env> {
    let mut envs: Vec<Env> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "toml"))
        .filter(|p| {
            p.file_stem().and_then(|s| s.to_str()).is_some_and(|s| {
                s == "bots" || s.strip_prefix("bots-").is_some_and(|n| !n.is_empty())
            })
        })
        .map(|path| Env {
            name: env_name(&path),
            path,
        })
        .collect();
    envs.sort_by(|a, b| (a.name != "local", &a.name).cmp(&(b.name != "local", &b.name)));
    envs
}

/// Host (with port) of a base URL, for display.
pub fn host_of(base_url: &str) -> String {
    let rest = base_url.split_once("://").map_or(base_url, |(_, r)| r);
    rest.split('/').next().unwrap_or(rest).to_string()
}

/// Writes `admin_token = "..."` into the config, keeping everything else: replaces the existing
/// (or commented) top-level line, else inserts before the first table / appends. Atomic (temp + rename), mode 0600.
pub fn set_admin_token(path: &Path, token: &str) -> anyhow::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    if token.is_empty()
        || token
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '"' || c == '\\')
    {
        bail!("token inválido recebido do servidor");
    }
    let text =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let new_line = format!("admin_token = \"{token}\"");
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let top = lines
        .iter()
        .position(|l| l.trim_start().starts_with('['))
        .unwrap_or(lines.len());
    let is_key = |l: &str| {
        l.trim_start()
            .strip_prefix("admin_token")
            .is_some_and(|r| r.trim_start().starts_with('='))
    };
    let is_commented = |l: &str| {
        l.trim_start()
            .strip_prefix('#')
            .is_some_and(|r| is_key(r.trim_start()))
    };
    if let Some(i) = lines[..top]
        .iter()
        .position(|l| is_key(l))
        .or_else(|| lines[..top].iter().position(|l| is_commented(l)))
    {
        lines[i] = new_line;
    } else {
        // go above blank lines that separate the header, and keep one between key and header
        let mut at = top;
        while at > 0 && lines[at - 1].trim().is_empty() {
            at -= 1;
        }
        lines.insert(at, new_line);
        if lines
            .get(at + 1)
            .is_some_and(|l| l.trim_start().starts_with('['))
        {
            lines.insert(at + 1, String::new());
        }
    }
    let out = lines.join("\n") + "\n";

    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("bots.toml");
    let tmp = path.with_file_name(format!(".{name}.tmp{}", std::process::id()));
    let write = || -> std::io::Result<()> {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)?;
        f.write_all(out.as_bytes())?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)
    };
    write().map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        anyhow::anyhow!("gravando {}: {e}", path.display())
    })
}
