//! Data sources of the Home (wtf) panels. Parsers are pure (fixtures in tests); the `fetch_*`
//! functions go through `bot_worker::http::Fetch`, so tests use a fake. User-facing errors are
//! short Portuguese strings and never carry secrets.

use crate::bots_tab::days_from_civil;
use bot_worker::http::Fetch;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use serde_json::Value;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub mod azdo;
pub mod claude;
pub mod feed;
pub mod github;
pub mod ipinfo;
#[doc(hidden)] // fakes de rede dos testes (o TUI também usa)
pub mod testutil;
pub mod todoist;

const NET_TIMEOUT: u64 = 10;
pub const HN_LIMIT: usize = 100;
pub const HN_PARALLEL: usize = 10;

// ---------- time and calendar ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateTime {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub min: u32,
    pub sec: u32,
    /// 0 = Monday .. 6 = Sunday.
    pub wday: u32,
}

pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Unix seconds to a UTC civil date (Howard Hinnant's `civil_from_days`).
pub fn utc(secs: i64) -> DateTime {
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    DateTime {
        year,
        month,
        day,
        hour: (rem / 3600) as u32,
        min: (rem % 3600 / 60) as u32,
        sec: (rem % 60) as u32,
        wday: (days + 3).rem_euclid(7) as u32,
    }
}

/// Unix seconds to the local civil date (libc `localtime_r`); falls back to UTC if it fails.
pub fn local(secs: i64) -> DateTime {
    let t: libc::time_t = secs as libc::time_t;
    // SAFETY: `tm` is plain data, zeroed is valid; `localtime_r` only writes into it.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let ok = unsafe { !libc::localtime_r(&t, &mut tm).is_null() };
    if !ok {
        return utc(secs);
    }
    DateTime {
        year: i64::from(tm.tm_year) + 1900,
        month: (tm.tm_mon + 1) as u32,
        day: tm.tm_mday as u32,
        hour: tm.tm_hour as u32,
        min: tm.tm_min as u32,
        sec: tm.tm_sec as u32,
        wday: ((tm.tm_wday + 6) % 7) as u32,
    }
}

pub const WEEKDAYS: [&str; 7] = [
    "Segunda", "Terça", "Quarta", "Quinta", "Sexta", "Sábado", "Domingo",
];
pub const MONTHS: [&str; 12] = [
    "Janeiro",
    "Fevereiro",
    "Março",
    "Abril",
    "Maio",
    "Junho",
    "Julho",
    "Agosto",
    "Setembro",
    "Outubro",
    "Novembro",
    "Dezembro",
];
const WEEKDAY_HEAD: &str = "Seg Ter Qua Qui Sex Sáb Dom";

impl DateTime {
    /// `Quinta, 29 de Outubro de 2026`
    pub fn date_text(&self) -> String {
        format!(
            "{}, {} de {} de {}",
            WEEKDAYS[self.wday as usize % 7],
            self.day,
            MONTHS[(self.month as usize + 11) % 12],
            self.year
        )
    }

    pub fn time_text(&self) -> String {
        format!("{:02}:{:02}:{:02}", self.hour, self.min, self.sec)
    }
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        2 if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Calendar {
    /// `Outubro 2026`
    pub title: String,
    /// Weeks starting on Monday; `None` pads the days outside the month.
    pub weeks: Vec<[Option<u32>; 7]>,
    pub today: Option<u32>,
}

/// Month grid, Monday first. `today` is the day number to highlight, if it is in this month.
pub fn month_grid(year: i64, month: u32, today: Option<u32>) -> Calendar {
    let first = (days_from_civil(year, i64::from(month), 1) + 3).rem_euclid(7) as usize;
    let mut weeks = vec![[None; 7]];
    let mut col = first;
    for day in 1..=days_in_month(year, month) {
        if col == 7 {
            weeks.push([None; 7]);
            col = 0;
        }
        if let Some(w) = weeks.last_mut() {
            w[col] = Some(day);
        }
        col += 1;
    }
    Calendar {
        title: format!("{} {year}", MONTHS[(month as usize + 11) % 12]),
        weeks,
        today,
    }
}

impl Calendar {
    /// Plain text rows (title, weekday header, one row per week); the UI colors `today`.
    pub fn lines(&self) -> Vec<String> {
        let mut out = vec![self.title.clone(), WEEKDAY_HEAD.to_string()];
        for w in &self.weeks {
            let cells: Vec<String> = w
                .iter()
                .map(|d| d.map(|d| format!("{d:>3}")).unwrap_or_else(|| "   ".into()))
                .collect();
            out.push(cells.join(" "));
        }
        out
    }
}

// ---------- /proc ----------

pub fn parse_uptime(text: &str) -> Option<u64> {
    text.split_whitespace()
        .next()?
        .parse::<f64>()
        .ok()
        .map(|s| s as u64)
}

/// `3d 4h 12m` / `4h 12m` / `12m`.
pub fn format_uptime(secs: u64) -> String {
    let (d, h, m) = (secs / 86400, secs % 86400 / 3600, secs % 3600 / 60);
    match (d, h) {
        (0, 0) => format!("{m}m"),
        (0, _) => format!("{h}h {m}m"),
        _ => format!("{d}d {h}h {m}m"),
    }
}

pub fn parse_loadavg(text: &str) -> Option<(f64, f64, f64)> {
    let mut it = text.split_whitespace().map(|s| s.parse::<f64>().ok());
    Some((it.next()??, it.next()??, it.next()??))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CpuSample {
    pub idle: u64,
    pub total: u64,
}

/// First `cpu ` line of `/proc/stat` (idle = idle + iowait).
pub fn parse_cpu_stat(text: &str) -> Option<CpuSample> {
    let line = text.lines().find(|l| l.starts_with("cpu "))?;
    let v: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .map(|s| s.parse().ok())
        .collect::<Option<_>>()?;
    if v.len() < 5 {
        return None;
    }
    Some(CpuSample {
        idle: v[3] + v[4],
        total: v.iter().sum(),
    })
}

/// Busy percentage between two samples; `None` when no time elapsed.
pub fn cpu_percent(prev: CpuSample, cur: CpuSample) -> Option<f64> {
    let total = cur.total.checked_sub(prev.total).filter(|t| *t > 0)?;
    let idle = cur.idle.saturating_sub(prev.idle).min(total);
    Some(100.0 * (total - idle) as f64 / total as f64)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Mem {
    pub total_kb: u64,
    pub available_kb: u64,
    pub swap_total_kb: u64,
    pub swap_free_kb: u64,
}

pub fn parse_meminfo(text: &str) -> Option<Mem> {
    let get = |key: &str| -> Option<u64> {
        let line = text
            .lines()
            .find(|l| l.strip_prefix(key).is_some_and(|r| r.starts_with(':')))?;
        line.split_whitespace().nth(1)?.parse().ok()
    };
    Some(Mem {
        total_kb: get("MemTotal")?,
        available_kb: get("MemAvailable")?,
        swap_total_kb: get("SwapTotal")?,
        swap_free_kb: get("SwapFree")?,
    })
}

impl Mem {
    pub fn used_kb(&self) -> u64 {
        self.total_kb.saturating_sub(self.available_kb)
    }

    pub fn used_percent(&self) -> f64 {
        pct(self.used_kb(), self.total_kb)
    }

    pub fn swap_used_kb(&self) -> u64 {
        self.swap_total_kb.saturating_sub(self.swap_free_kb)
    }

    pub fn swap_percent(&self) -> f64 {
        pct(self.swap_used_kb(), self.swap_total_kb)
    }
}

fn pct(part: u64, whole: u64) -> f64 {
    if whole == 0 {
        0.0
    } else {
        100.0 * part as f64 / whole as f64
    }
}

/// `7.3 GiB` from kibibytes.
pub fn format_kb(kb: u64) -> String {
    format!("{:.1} GiB", kb as f64 / 1_048_576.0)
}

fn read_proc(name: &str) -> Option<String> {
    std::fs::read_to_string(Path::new("/proc").join(name)).ok()
}

pub fn read_uptime() -> Option<u64> {
    parse_uptime(&read_proc("uptime")?)
}

pub fn read_loadavg() -> Option<(f64, f64, f64)> {
    parse_loadavg(&read_proc("loadavg")?)
}

pub fn read_cpu() -> Option<CpuSample> {
    parse_cpu_stat(&read_proc("stat")?)
}

pub fn read_mem() -> Option<Mem> {
    parse_meminfo(&read_proc("meminfo")?)
}

// ---------- notes ----------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notes {
    pub text: String,
    pub mtime: Option<SystemTime>,
}

/// Modification time, used to reload the notes only when the file changed.
pub fn notes_mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

pub fn read_notes(path: &Path) -> Result<Notes, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Notes {
            text,
            mtime: notes_mtime(path),
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(format!(
            "Arquivo de notas não encontrado: {}",
            path.display()
        )),
        Err(e) => Err(format!("Não consegui ler {}: {}", path.display(), e.kind())),
    }
}

// ---------- network errors ----------

/// Short Portuguese message for a curl/HTTP failure (`e` is the first stderr line of curl).
pub fn friendly_net_error(e: &str) -> String {
    let has = |code: &str| e.contains(&format!("curl: ({code})"));
    if has("60") || has("58") || has("51") || e.to_lowercase().contains("certificate") {
        "rede intercepta o certificado".into()
    } else if has("6") || has("7") {
        "sem conexão com a internet".into()
    } else if has("28") {
        "tempo esgotado".into()
    } else if e.chars().count() > 80 {
        format!("{}…", e.chars().take(80).collect::<String>())
    } else {
        e.to_string()
    }
}

pub(crate) fn http_error(status: u16) -> String {
    format!("HTTP {status}")
}

/// Transport error (not the HTTP status) as a short message, with every secret scrubbed from it.
pub(crate) fn net_error(e: &anyhow::Error, secrets: &[&str]) -> String {
    let mut msg = e.to_string();
    for s in secrets.iter().filter(|s| !s.is_empty()) {
        msg = msg.replace(s, "***");
    }
    friendly_net_error(&msg)
}

/// GET returning whatever HTTP status came back; the caller maps statuses to its own messages.
pub(crate) fn get_reply(
    f: &dyn Fetch,
    url: &str,
    headers: &[(String, String)],
    secrets: &[&str],
) -> Result<bot_worker::http::Reply, String> {
    get_reply_within(f, url, headers, secrets, NET_TIMEOUT)
}

pub(crate) fn get_reply_within(
    f: &dyn Fetch,
    url: &str,
    headers: &[(String, String)],
    secrets: &[&str],
    timeout_secs: u64,
) -> Result<bot_worker::http::Reply, String> {
    f.get(url, headers, timeout_secs)
        .map_err(|e| net_error(&e, secrets))
}

pub(crate) fn header(name: &str, value: &str) -> (String, String) {
    (name.to_string(), value.to_string())
}

#[derive(Debug, PartialEq, Eq)]
pub enum CommandError {
    Missing,
    Failed,
    TimedOut,
}

/// Runs a short command (a CLI that prints a token) and returns its trimmed stdout. stdin is closed,
/// stderr is dropped and the output is never put in an error, so the token stays in memory only.
pub fn command_output(
    program: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<String, CommandError> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                CommandError::Missing
            } else {
                CommandError::Failed
            }
        })?;
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(CommandError::TimedOut);
            }
            Err(_) => return Err(CommandError::Failed),
        }
    };
    let mut out = String::new();
    if let Some(mut stdout) = child.stdout.take() {
        let _ = std::io::Read::read_to_string(&mut stdout, &mut out);
    }
    let out = out.trim().to_string();
    if status.success() && !out.is_empty() {
        Ok(out)
    } else {
        Err(CommandError::Failed)
    }
}

/// GitHub token from `gh auth token`.
pub fn gh_token() -> Result<String, String> {
    command_output("gh", &["auth", "token"], Duration::from_secs(10)).map_err(|e| match e {
        CommandError::Missing => "gh não encontrado (instale o GitHub CLI)".to_string(),
        CommandError::TimedOut => "o gh demorou demais".to_string(),
        CommandError::Failed => "sem login no gh (rode: gh auth login)".to_string(),
    })
}

/// Azure DevOps token from the `az` login (resource id of Azure DevOps).
pub fn az_token() -> Result<String, String> {
    let args = [
        "account",
        "get-access-token",
        "--resource",
        "499b84ac-1321-427f-aa17-267ca6975798",
        "--query",
        "accessToken",
        "-o",
        "tsv",
    ];
    command_output("az", &args, Duration::from_secs(30)).map_err(|e| match e {
        CommandError::Missing => "az não encontrado (instale o Azure CLI)".to_string(),
        CommandError::TimedOut => "o az demorou demais".to_string(),
        CommandError::Failed => "sem login no az (rode: az login)".to_string(),
    })
}

fn get_json(f: &dyn Fetch, url: &str) -> Result<String, String> {
    let r = f
        .get(
            url,
            &[("Accept".into(), "application/json".into())],
            NET_TIMEOUT,
        )
        .map_err(|e| friendly_net_error(&e.to_string()))?;
    if r.status != 200 {
        return Err(http_error(r.status));
    }
    Ok(r.body)
}

// ---------- weather ----------

pub fn percent_encode(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

pub fn weather_url(city: &str) -> String {
    // `0` = today only, `m` = metric; the text (with art) is what wttr.in sends to curl-like clients
    format!("https://wttr.in/{}?0&lang=pt&m", percent_encode(city))
}

/// wttr.in text with its colors, ready to draw: one `Line` per output line.
#[derive(Debug, Clone, PartialEq)]
pub struct Weather {
    pub lines: Vec<Line<'static>>,
}

/// Basic palette (0-15) as named colors (they follow the terminal theme); 16-231 is the 6x6x6 cube
/// and 232-255 the gray ramp.
fn palette_color(n: u8) -> Color {
    const BASIC: [Color; 16] = [
        Color::Black,
        Color::Red,
        Color::Green,
        Color::Yellow,
        Color::Blue,
        Color::Magenta,
        Color::Cyan,
        Color::Gray,
        Color::DarkGray,
        Color::LightRed,
        Color::LightGreen,
        Color::LightYellow,
        Color::LightBlue,
        Color::LightMagenta,
        Color::LightCyan,
        Color::White,
    ];
    match n {
        0..=15 => BASIC[usize::from(n)],
        16..=231 => {
            let i = n - 16;
            let level = |v: u8| if v == 0 { 0 } else { 55 + 40 * v };
            Color::Rgb(level(i / 36), level(i / 6 % 6), level(i % 6))
        }
        _ => {
            let g = 8 + 10 * (n - 232);
            Color::Rgb(g, g, g)
        }
    }
}

/// Applies the parameters of one SGR sequence (`ESC [ ... m`) to `style`. Reset, bold, 30-37/90-97,
/// `38;5;n`, `38;2;r;g;b` and 39 are understood; anything else is ignored.
fn apply_sgr(params: &str, style: Style) -> Style {
    let mut style = style;
    let mut codes = params.split(';').map(|p| {
        if p.is_empty() {
            Some(0)
        } else {
            p.parse::<u16>().ok()
        }
    });
    while let Some(code) = codes.next() {
        match code {
            Some(0) => style = Style::default(),
            Some(1) => style = style.add_modifier(Modifier::BOLD),
            Some(22) => style = style.remove_modifier(Modifier::BOLD),
            Some(n @ 30..=37) => style = style.fg(palette_color((n - 30) as u8)),
            Some(n @ 90..=97) => style = style.fg(palette_color((n - 90 + 8) as u8)),
            Some(39) => style.fg = None,
            Some(38) => match codes.next() {
                Some(Some(5)) => {
                    if let Some(Some(n)) = codes.next() {
                        style = style.fg(palette_color(n.min(255) as u8));
                    }
                }
                Some(Some(2)) => {
                    let mut rgb = (&mut codes).take(3).map(|v| v.unwrap_or(0).min(255) as u8);
                    if let (Some(r), Some(g), Some(b)) = (rgb.next(), rgb.next(), rgb.next()) {
                        style = style.fg(Color::Rgb(r, g, b));
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
    style
}

/// Converts text with ANSI SGR colors into styled lines. Only SGR is interpreted; any other escape
/// sequence and every other control character is dropped, so no `ESC` ever reaches the screen.
pub fn ansi_lines(text: &str) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    let mut spans: Vec<Span<'static>> = Vec::new();
    let mut buf = String::new();
    let mut style = Style::default();
    let flush = |buf: &mut String, spans: &mut Vec<Span<'static>>, style: Style| {
        if !buf.is_empty() {
            spans.push(Span::styled(std::mem::take(buf), style));
        }
    };
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\x1b' => {
                match chars.peek() {
                    Some('[') => {}
                    Some(']') => {
                        // OSC (e.g. a window title): dropped up to BEL or ESC \
                        while let Some(n) = chars.next() {
                            if n == '\x07' || (n == '\x1b' && chars.next_if_eq(&'\\').is_some()) {
                                break;
                            }
                        }
                        continue;
                    }
                    _ => continue,
                }
                chars.next();
                // parameter and intermediate bytes, then one final byte
                let mut params = String::new();
                let mut last = None;
                for n in chars.by_ref() {
                    // a control character means the sequence is broken: drop it
                    if n.is_control() {
                        break;
                    }
                    if ('\u{40}'..='\u{7e}').contains(&n) {
                        last = Some(n);
                        break;
                    }
                    params.push(n);
                }
                if last == Some('m') {
                    flush(&mut buf, &mut spans, style);
                    style = apply_sgr(&params, style);
                }
            }
            '\n' => {
                flush(&mut buf, &mut spans, style);
                lines.push(Line::from(std::mem::take(&mut spans)));
            }
            '\t' => buf.push(' '),
            c if c.is_control() => {}
            c => buf.push(c),
        }
    }
    flush(&mut buf, &mut spans, style);
    if !spans.is_empty() {
        lines.push(Line::from(spans));
    }
    lines
}

impl Weather {
    /// "22° chuva fraca": temperature and condition read from the wttr.in drawing (art on the left, data from
    /// column 15 on; the condition is the line above the temperature).
    pub fn summary(&self) -> Option<String> {
        const ART: usize = 15;
        let text: Vec<String> = self
            .lines
            .iter()
            .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
            .collect();
        let data = |line: &str| {
            line.chars()
                .skip(ART)
                .collect::<String>()
                .trim()
                .to_string()
        };
        let at = text
            .iter()
            .position(|l| l.contains("°C") || l.contains("°F"))?;
        let temp = data(&text[at]);
        let degrees: String = temp
            .trim_start_matches('+')
            .chars()
            .take_while(|c| *c == '-' || c.is_ascii_digit())
            .collect();
        if degrees.is_empty() {
            return None;
        }
        let condition = data(&text[at.checked_sub(1)?]).to_lowercase();
        Some(format!("{degrees}° {condition}").trim_end().to_string())
    }
}

/// The wttr.in text output (not an HTML page, not an `ERROR` line) as a `Weather`.
pub fn parse_weather(text: &str) -> anyhow::Result<Weather> {
    let t = text.trim();
    if t.is_empty() || t.starts_with('<') {
        anyhow::bail!("resposta do clima inválida");
    }
    if let Some(msg) = t.strip_prefix("ERROR") {
        anyhow::bail!(
            "clima: {}",
            msg.trim_start_matches([':', ' '])
                .lines()
                .next()
                .unwrap_or("erro")
        );
    }
    Ok(Weather {
        lines: ansi_lines(text),
    })
}

pub fn fetch_weather(f: &dyn Fetch, city: &str) -> Result<Weather, String> {
    // wttr.in answers curl-like clients with text and everything else with an HTML page
    let headers = [
        header("User-Agent", "curl/8.0"),
        header("Accept", "text/plain"),
    ];
    let r = get_reply(f, &weather_url(city), &headers, &[])?;
    if r.status != 200 {
        return Err(http_error(r.status));
    }
    parse_weather(&r.body).map_err(|e| e.to_string())
}

// ---------- Hacker News ----------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Story {
    pub id: u64,
    pub title: String,
    pub score: u64,
    pub by: String,
    pub comments: u64,
    pub url: Option<String>,
}

impl Story {
    /// External link, or the HN discussion for text posts.
    pub fn link(&self) -> String {
        self.url
            .clone()
            .unwrap_or_else(|| format!("https://news.ycombinator.com/item?id={}", self.id))
    }
}

pub fn parse_top_ids(json: &str) -> anyhow::Result<Vec<u64>> {
    serde_json::from_str(json).map_err(|_| anyhow::anyhow!("lista do Hacker News inválida"))
}

/// `item/<id>.json`; deleted/dead items and anything without a title give `None`.
pub fn parse_story(json: &str) -> Option<Story> {
    let v: Value = serde_json::from_str(json).ok()?;
    let flag = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
    if flag("deleted") || flag("dead") {
        return None;
    }
    let num = |k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0);
    let text = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
    Some(Story {
        id: v.get("id")?.as_u64()?,
        title: text("title").filter(|t| !t.is_empty())?,
        score: num("score"),
        by: text("by").unwrap_or_default(),
        comments: num("descendants"),
        url: text("url").filter(|u| !u.is_empty()),
    })
}

/// Top stories in ranking order. `parallel` worker threads pull ids; a failed item is an empty slot.
pub fn fetch_hn(
    f: &dyn Fetch,
    limit: usize,
    parallel: usize,
) -> Result<Vec<Option<Story>>, String> {
    let ids = parse_top_ids(&get_json(
        f,
        "https://hacker-news.firebaseio.com/v0/topstories.json",
    )?)
    .map_err(|e| e.to_string())?;
    let ids: Vec<u64> = ids.into_iter().take(limit).collect();
    let slots: Mutex<Vec<Option<Story>>> = Mutex::new(vec![None; ids.len()]);
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..parallel.clamp(1, ids.len().max(1)) {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(id) = ids.get(i) else { break };
                    let story = get_json(
                        f,
                        &format!("https://hacker-news.firebaseio.com/v0/item/{id}.json"),
                    )
                    .ok()
                    .and_then(|b| parse_story(&b));
                    if let Ok(mut g) = slots.lock() {
                        g[i] = story;
                    }
                }
            });
        }
    });
    Ok(slots.into_inner().unwrap_or_default())
}

// ---------- url check (Site) ----------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UrlState {
    Up { status: u16, ms: u64 },
    Down(String),
}

/// Up means the server answered with anything below 500 (401/403 still means "alive").
pub fn check_url(f: &dyn Fetch, url: &str, timeout_secs: u64) -> UrlState {
    match f.probe(url, timeout_secs) {
        Ok(p) if p.status < 500 => UrlState::Up {
            status: p.status,
            ms: p.ms,
        },
        Ok(p) => UrlState::Down(http_error(p.status)),
        Err(e) => UrlState::Down(friendly_net_error(&e.to_string())),
    }
}

/// Checks several URLs in parallel (one thread each); the result keeps the order of `urls`.
pub fn fetch_urlcheck(
    f: &dyn Fetch,
    urls: &[String],
    timeout_secs: u64,
) -> Vec<(String, UrlState)> {
    std::thread::scope(|s| {
        let handles: Vec<_> = urls
            .iter()
            .map(|u| s.spawn(move || check_url(f, u, timeout_secs)))
            .collect();
        urls.iter()
            .zip(handles)
            .map(|(u, h)| {
                (
                    u.clone(),
                    h.join()
                        .unwrap_or_else(|_| UrlState::Down("falha interna".into())),
                )
            })
            .collect()
    })
}

impl UrlState {
    pub fn text(&self) -> String {
        match self {
            UrlState::Up { ms, .. } => format!("no ar ({ms} ms)"),
            UrlState::Down(why) => format!("fora do ar ({why})"),
        }
    }
}

#[cfg(test)]
mod tests;
