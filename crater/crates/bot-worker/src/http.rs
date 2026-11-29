//! HTTP through the `curl` binary. URL and Authorization header go to curl via
//! stdin (`-K -`), never argv, so they do not show up in `ps`.

use anyhow::{Context, bail};
use serde_json::Value;
use std::io::Write;
use std::process::{Command, Stdio};

pub struct Reply {
    pub status: u16,
    pub body: String,
}

/// Minimal transport seam, so the job loop can be tested with a fake.
pub trait Transport {
    /// `body` is sent as JSON when present; `path` includes any query string.
    fn request(&self, method: &str, path: &str, body: Option<&Value>) -> anyhow::Result<Reply>;

    fn post(&self, path: &str, body: &Value) -> anyhow::Result<Reply> {
        self.request("POST", path, Some(body))
    }

    fn get(&self, path: &str) -> anyhow::Result<Reply> {
        self.request("GET", path, None)
    }
}

/// An empty `token` sends no Authorization header (used by the login call).
pub struct Curl {
    pub base_url: String,
    pub token: String,
}

/// Escapes a value for a double-quoted curl config string.
pub(crate) fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn curl_config(method: &str, url: &str, bearer: Option<&str>, body: Option<&str>) -> String {
    // globoff: query strings like filter[bot_id]=1 must not be read as curl ranges
    let mut cfg = format!(
        "globoff\nurl = {}\nrequest = {}\nheader = \"Accept: application/json\"\n",
        quote(url),
        quote(method)
    );
    if let Some(token) = bearer {
        cfg.push_str(&format!(
            "header = {}\n",
            quote(&format!("Authorization: Bearer {token}"))
        ));
    }
    if let Some(body) = body {
        cfg.push_str(&format!(
            "header = \"Content-Type: application/json\"\ndata-binary = {}\n",
            quote(body)
        ));
    }
    cfg
}

/// Splits `-w "\n%{http_code}"` output into (status, body).
pub fn split_output(out: &str) -> anyhow::Result<Reply> {
    let (body, code) = out.rsplit_once('\n').context("unexpected curl output")?;
    let status = code
        .trim()
        .parse::<u16>()
        .context("unexpected curl status")?;
    Ok(Reply {
        status,
        body: body.to_string(),
    })
}

/// Runs curl with the whole config on stdin (nothing sensitive in argv).
fn run_curl(config: &str) -> anyhow::Result<Reply> {
    run_curl_timeout(config, 20)
}

fn run_curl_timeout(config: &str, max_time: u64) -> anyhow::Result<Reply> {
    let mut child = Command::new("curl")
        .args([
            "-sS",
            "--max-time",
            &max_time.to_string(),
            "-K",
            "-",
            "-w",
            "\n%{http_code}",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("running curl (is it installed?)")?;
    // dropping stdin closes it so curl starts
    child
        .stdin
        .take()
        .context("curl stdin")?
        .write_all(config.as_bytes())?;
    let out = child.wait_with_output()?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("{}", err.lines().next().unwrap_or("curl failed").trim());
    }
    split_output(&String::from_utf8_lossy(&out.stdout))
}

impl Transport for Curl {
    fn request(&self, method: &str, path: &str, body: Option<&Value>) -> anyhow::Result<Reply> {
        let url = format!("{}{path}", self.base_url);
        let bearer = Some(self.token.as_str()).filter(|t| !t.is_empty());
        run_curl(&curl_config(
            method,
            &url,
            bearer,
            body.map(Value::to_string).as_deref(),
        ))
    }
}

/// Telegram Bot API: the token lives in the URL (`<base>/bot<token><path>`), so it only
/// ever travels on curl's stdin and is scrubbed from any error text.
pub struct TelegramCurl {
    pub base_url: String,
    pub token: String,
}

impl Transport for TelegramCurl {
    fn request(&self, method: &str, path: &str, body: Option<&Value>) -> anyhow::Result<Reply> {
        let url = format!("{}/bot{}{path}", self.base_url, self.token);
        run_curl(&curl_config(
            method,
            &url,
            None,
            body.map(Value::to_string).as_deref(),
        ))
        .map_err(|e| anyhow::anyhow!("{}", e.to_string().replace(&self.token, "***")))
    }
}

/// POST of an exact body string with one extra header to an absolute URL (supplier APIs
/// whose signature covers the body). Separate from `Transport` because the body must be
/// byte-for-byte what was signed.
pub trait RawPost {
    fn post_raw(&self, url: &str, header: &str, body: &str) -> anyhow::Result<Reply>;
}

/// Real implementation: everything (URL, signed header, body) goes through curl's stdin.
/// `secrets` are scrubbed from any error text.
pub struct RawCurl {
    pub secrets: Vec<String>,
}

impl RawPost for RawCurl {
    fn post_raw(&self, url: &str, header: &str, body: &str) -> anyhow::Result<Reply> {
        let mut cfg = format!(
            "globoff\nurl = {}\nrequest = \"POST\"\nheader = \"Accept: application/json\"\n",
            quote(url)
        );
        cfg.push_str(&format!(
            "header = {}\nheader = \"Content-Type: application/json\"\ndata-binary = {}\n",
            quote(header),
            quote(body)
        ));
        run_curl(&cfg).map_err(|e| {
            let mut msg = e.to_string();
            for s in self.secrets.iter().filter(|s| !s.is_empty()) {
                msg = msg.replace(s.as_str(), "***");
            }
            anyhow::anyhow!("{msg}")
        })
    }
}

/// Result of `Fetch::probe`: HTTP status and elapsed milliseconds (no body).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Probe {
    pub status: u16,
    pub ms: u64,
}

/// GET of an absolute URL with headers, plus a bodyless probe; the seam for the home panels.
/// `Sync` so the Hacker News fetch can share one instance across threads.
pub trait Fetch: Sync {
    fn get(
        &self,
        url: &str,
        headers: &[(String, String)],
        timeout_secs: u64,
    ) -> anyhow::Result<Reply>;
    fn probe(&self, url: &str, timeout_secs: u64) -> anyhow::Result<Probe>;
    /// POST of a JSON body (e.g. an Azure DevOps WIQL query).
    fn post(
        &self,
        url: &str,
        headers: &[(String, String)],
        body: &str,
        timeout_secs: u64,
    ) -> anyhow::Result<Reply>;
}

/// Real `Fetch`: URL and headers go through curl's stdin. `secrets` (and the value of any
/// authorization/token header) are scrubbed from error text.
#[derive(Default)]
pub struct CurlFetch {
    pub secrets: Vec<String>,
}

impl std::fmt::Debug for CurlFetch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CurlFetch").finish_non_exhaustive()
    }
}

fn fetch_config(url: &str, headers: &[(String, String)], head: bool) -> String {
    let mut cfg = format!("globoff\nurl = {}\n", quote(url));
    if head {
        // `head` = HEAD request (not `-X HEAD`, which would hang waiting for a body)
        cfg.push_str("head\n");
    }
    for (name, value) in headers {
        cfg.push_str(&format!(
            "header = {}\n",
            quote(&format!("{name}: {value}"))
        ));
    }
    cfg
}

fn post_config(url: &str, headers: &[(String, String)], body: &str) -> String {
    let mut cfg = fetch_config(url, headers, false);
    cfg.push_str(&format!(
        "request = \"POST\"\nheader = \"Content-Type: application/json\"\ndata-binary = {}\n",
        quote(body)
    ));
    cfg
}

impl CurlFetch {
    fn scrub(&self, headers: &[(String, String)], e: anyhow::Error) -> anyhow::Error {
        let mut msg = e.to_string();
        let sensitive = headers.iter().filter(|(n, _)| {
            let n = n.to_ascii_lowercase();
            n.contains("authorization") || n.contains("token") || n.contains("key")
        });
        let values = sensitive
            .map(|(_, v)| v.as_str())
            .chain(self.secrets.iter().map(String::as_str));
        for v in values.filter(|v| !v.is_empty()) {
            msg = msg.replace(v, "***");
        }
        anyhow::anyhow!("{msg}")
    }
}

impl Fetch for CurlFetch {
    fn get(
        &self,
        url: &str,
        headers: &[(String, String)],
        timeout_secs: u64,
    ) -> anyhow::Result<Reply> {
        run_curl_timeout(&fetch_config(url, headers, false), timeout_secs)
            .map_err(|e| self.scrub(headers, e))
    }

    fn post(
        &self,
        url: &str,
        headers: &[(String, String)],
        body: &str,
        timeout_secs: u64,
    ) -> anyhow::Result<Reply> {
        run_curl_timeout(&post_config(url, headers, body), timeout_secs)
            .map_err(|e| self.scrub(headers, e))
    }

    fn probe(&self, url: &str, timeout_secs: u64) -> anyhow::Result<Probe> {
        let started = std::time::Instant::now();
        let reply = run_curl_timeout(&fetch_config(url, &[], true), timeout_secs)
            .map_err(|e| self.scrub(&[], e))?;
        Ok(Probe {
            status: reply.status,
            ms: started.elapsed().as_millis() as u64,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    /// One-shot local HTTP server: answers 204 and returns the raw request head.
    fn serve_once() -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/x", listener.local_addr().unwrap());
        let h = std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut head = String::new();
            let mut r = BufReader::new(sock.try_clone().unwrap());
            loop {
                let mut line = String::new();
                if r.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                    break;
                }
                head.push_str(&line);
            }
            sock.write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")
                .unwrap();
            head
        });
        (url, h)
    }

    #[test]
    fn fetch_config_puts_url_and_headers_in_config_and_uses_head_option() {
        let h = vec![("Authorization".to_string(), "Bearer s3cr\"et".to_string())];
        let cfg = fetch_config("https://x.io/a?b[]=1", &h, true);
        assert!(cfg.contains("\nhead\n") && !cfg.contains("HEAD"), "{cfg}");
        assert!(cfg.contains("url = \"https://x.io/a?b[]=1\""));
        assert!(cfg.contains("header = \"Authorization: Bearer s3cr\\\"et\""));
        assert!(!fetch_config("https://x.io", &[], false).contains("head\n"));
    }

    #[test]
    fn errors_scrub_secrets_and_sensitive_header_values_and_debug_hides_them() {
        let f = CurlFetch {
            secrets: vec!["TOPSECRET".into()],
        };
        let h = vec![
            ("Authorization".to_string(), "Bearer abc123".to_string()),
            ("Accept".to_string(), "json".to_string()),
        ];
        let e = f.scrub(
            &h,
            anyhow::anyhow!("curl: bad TOPSECRET and Bearer abc123 but json stays"),
        );
        assert_eq!(e.to_string(), "curl: bad *** and *** but json stays");
        assert!(!format!("{f:?}").contains("TOPSECRET"));
    }

    #[test]
    fn real_curl_get_sends_headers_and_probe_sends_head() {
        let (url, server) = serve_once();
        let f = CurlFetch::default();
        let r = f.get(&url, &[("X-Test".into(), "yes".into())], 5).unwrap();
        assert_eq!(r.status, 204);
        let head = server.join().unwrap();
        assert!(
            head.starts_with("GET /x") && head.contains("X-Test: yes"),
            "{head}"
        );

        let (url, server) = serve_once();
        let p = f.probe(&url, 5).unwrap();
        assert_eq!(p.status, 204);
        assert!(server.join().unwrap().starts_with("HEAD /x"));
    }

    #[test]
    fn post_config_carries_body_and_headers_only_in_the_config() {
        let h = vec![("Authorization".to_string(), "Bearer tok".to_string())];
        let cfg = post_config("https://x.io/a", &h, r#"{"q":"a\"b"}"#);
        assert!(
            cfg.contains("request = \"POST\"")
                && cfg.contains("header = \"Authorization: Bearer tok\""),
            "{cfg}"
        );
        assert!(
            cfg.contains("data-binary = \"{\\\"q\\\":\\\"a\\\\\\\"b\\\"}\""),
            "{cfg}"
        );
    }

    #[test]
    fn real_curl_post_sends_the_body() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/wiql", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut r = BufReader::new(sock.try_clone().unwrap());
            let (mut head, mut len) = (String::new(), 0usize);
            loop {
                let mut line = String::new();
                r.read_line(&mut line).unwrap();
                if line == "\r\n" {
                    break;
                }
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap();
                }
                head.push_str(&line);
            }
            let mut body = vec![0u8; len];
            std::io::Read::read_exact(&mut r, &mut body).unwrap();
            sock.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
                .unwrap();
            (head, String::from_utf8(body).unwrap())
        });
        let r = CurlFetch::default()
            .post(&url, &[("X-T".into(), "1".into())], r#"{"query":"x"}"#, 5)
            .unwrap();
        assert_eq!((r.status, r.body.as_str()), (200, "ok"));
        let (head, body) = server.join().unwrap();
        assert!(
            head.starts_with("POST /wiql")
                && head.contains("X-T: 1")
                && head.contains("application/json"),
            "{head}"
        );
        assert_eq!(body, r#"{"query":"x"}"#);
    }

    #[test]
    fn probe_of_closed_port_is_an_error_not_a_hang() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        drop(l);
        let e = CurlFetch::default()
            .probe(&format!("http://127.0.0.1:{port}/"), 3)
            .unwrap_err();
        assert!(e.to_string().contains("curl: (7)"), "{e}");
    }
}
