//! IP panel (port of `ipinfo-live.py`) with the state kept in memory only. The caller drives it in two
//! steps so a new IP shows at once and its details follow: `trace_ip` -> `IpState::on_trace` (says whether to
//! look the IP up) -> `lookup_ip` -> `IpState::on_lookup`. Nothing is written to disk.

use super::{get_reply_within, header};
use bot_worker::http::Fetch;
use serde_json::Value;
use std::net::IpAddr;
use std::time::{Duration, Instant};

/// A failed details lookup is retried after this long.
pub const RETRY_AFTER: Duration = Duration::from_secs(30);
/// In order: Cloudflare trace (also gives the country), then plain-text IP services. Corporate firewalls
/// may intercept the first one.
pub const TRACE_URLS: [&str; 3] = [
    "https://1.1.1.1/cdn-cgi/trace",
    "https://ipinfo.io/ip",
    "https://api.ipify.org",
];
/// Seconds for a trace source / a details source.
const TRACE_TIMEOUT: u64 = 3;
const LOOKUP_TIMEOUT: u64 = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trace {
    pub ip: String,
    pub country: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IpDetails {
    pub city: Option<String>,
    pub region: Option<String>,
    pub country: Option<String>,
    pub org: Option<String>,
    /// `lat,lon`
    pub loc: Option<String>,
}

/// Cloudflare trace (`ip=...`, `loc=XX`) or a bare IP; anything that is not an IP gives `None`.
pub fn parse_trace(body: &str) -> Option<Trace> {
    let kv = |key: &str| {
        body.lines()
            .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
            .map(|v| v.trim().to_string())
    };
    let ip = kv("ip").unwrap_or_else(|| body.trim().to_string());
    ip.parse::<IpAddr>().ok()?;
    Some(Trace {
        ip,
        country: kv("loc").filter(|c| !c.is_empty()),
    })
}

/// First source that answers with a valid IP; `None` means offline.
pub fn trace_ip(f: &dyn Fetch) -> Option<Trace> {
    let headers = [header("User-Agent", "crater")];
    TRACE_URLS.iter().find_map(|url| {
        let r = get_reply_within(f, url, &headers, &[], TRACE_TIMEOUT)
            .ok()
            .filter(|r| r.status == 200)?;
        parse_trace(&r.body)
    })
}

fn field(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

pub fn parse_ipinfo(json: &str) -> anyhow::Result<IpDetails> {
    let v: Value = serde_json::from_str(json)?;
    if field(&v, "ip").is_none() || v.get("bogon").is_some() || v.get("error").is_some() {
        anyhow::bail!("resposta sem dados");
    }
    Ok(IpDetails {
        city: field(&v, "city"),
        region: field(&v, "region"),
        country: field(&v, "country"),
        org: field(&v, "org"),
        loc: field(&v, "loc"),
    })
}

pub fn parse_ipwho(json: &str) -> anyhow::Result<IpDetails> {
    let v: Value = serde_json::from_str(json)?;
    if v.get("success").and_then(Value::as_bool) == Some(false) || field(&v, "ip").is_none() {
        anyhow::bail!("resposta sem dados");
    }
    let conn = v.get("connection").unwrap_or(&Value::Null);
    let asn = conn
        .get("asn")
        .and_then(Value::as_u64)
        .map(|n| format!("AS{n}"));
    let name = field(conn, "org").or_else(|| field(conn, "isp"));
    let org = [asn, name]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
    let loc = match (
        v.get("latitude").and_then(Value::as_f64),
        v.get("longitude").and_then(Value::as_f64),
    ) {
        (Some(la), Some(lo)) => Some(format!("{la},{lo}")),
        _ => None,
    };
    Ok(IpDetails {
        city: field(&v, "city"),
        region: field(&v, "region"),
        country: field(&v, "country_code"),
        org: Some(org).filter(|o| !o.is_empty()),
        loc,
    })
}

fn lookup_from(
    f: &dyn Fetch,
    url: &str,
    parse: fn(&str) -> anyhow::Result<IpDetails>,
) -> Option<IpDetails> {
    let r = get_reply_within(
        f,
        url,
        &[header("User-Agent", "crater")],
        &[],
        LOOKUP_TIMEOUT,
    )
    .ok()
    .filter(|r| r.status == 200)?;
    parse(&r.body).ok()
}

/// Details from ipinfo.io, with ipwho.is as the reserve (shared VPN exit IPs can be refused with 429).
pub fn lookup_ip(f: &dyn Fetch, ip: &str) -> Option<IpDetails> {
    // `ip` came from `parse_trace`, so it is a bare address and safe in a URL
    lookup_from(f, &format!("https://ipinfo.io/{ip}/json"), parse_ipinfo)
        .or_else(|| lookup_from(f, &format!("https://ipwho.is/{ip}"), parse_ipwho))
}

/// Everything the panel shows, in memory.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IpState {
    pub ip: Option<String>,
    /// Country from the trace, shown until the details arrive.
    pub country: Option<String>,
    pub details: Option<IpDetails>,
    /// A new IP whose details are being fetched.
    pub pending: bool,
    /// The details lookup failed; it is retried after `RETRY_AFTER`.
    pub partial: bool,
    /// The last check could not reach any source (the last IP stays on screen).
    pub offline: bool,
    /// Local time (`HH:MM:SS`) the current IP was first seen.
    pub since: Option<String>,
    retry_at: Option<Instant>,
}

impl IpState {
    /// Folds in a trace result. Returns the IP whose details must be looked up now: a new IP, or the same
    /// one after a failed lookup once the retry time came.
    pub fn on_trace(&mut self, trace: Option<Trace>, clock: &str, now: Instant) -> Option<String> {
        let Some(t) = trace else {
            self.offline = true;
            return None;
        };
        self.offline = false;
        if self.ip.as_deref() != Some(t.ip.as_str()) {
            *self = IpState {
                ip: Some(t.ip.clone()),
                country: t.country,
                pending: true,
                since: Some(clock.to_string()),
                ..Default::default()
            };
            return Some(t.ip);
        }
        self.country = t.country.or(self.country.take());
        (self.partial && self.retry_at.is_none_or(|at| now >= at)).then_some(t.ip)
    }

    /// Folds in a lookup result; one for an IP that is no longer the current one is dropped.
    pub fn on_lookup(&mut self, ip: &str, details: Option<IpDetails>, now: Instant) {
        if self.ip.as_deref() != Some(ip) {
            return;
        }
        self.pending = false;
        match details {
            Some(d) => (self.details, self.partial, self.retry_at) = (Some(d), false, None),
            None => {
                (self.details, self.partial, self.retry_at) = (None, true, Some(now + RETRY_AFTER))
            }
        }
    }

    /// `(label, value)` rows: IP, Cidade, Região, País, Org, Loc, Desde.
    pub fn fields(&self) -> Vec<(&'static str, String)> {
        let Some(ip) = &self.ip else {
            return Vec::new();
        };
        let d = self.details.clone().unwrap_or_default();
        let mut out = vec![("IP", ip.clone())];
        let country = d.country.clone().or_else(|| self.country.clone());
        for (label, value) in [
            ("Cidade", d.city),
            ("Região", d.region),
            ("País", country),
            ("Org", d.org),
            ("Loc", d.loc),
            ("Desde", self.since.clone()),
        ] {
            if let Some(v) = value {
                out.push((label, v));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests;
