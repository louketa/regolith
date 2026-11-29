//! News panel: RSS/Atom with a minimal hand-written parser (no XML dependency). Only what the list
//! needs: per `<item>`/`<entry>`, the `<title>` and the link (`<link>` text or Atom `<link href>`).

use super::{get_reply, header, http_error};
use bot_worker::http::Fetch;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedItem {
    /// Short name of the feed (`g1`, `tecnoblog`).
    pub source: String,
    pub title: String,
    pub link: String,
}

/// One portal: its name and its items (feed order = newest first), or why it failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedPage {
    pub source: String,
    pub items: Result<Vec<FeedItem>, String>,
}

/// `(attributes, inner text)` of each `<name ...>...</name>` (or self-closing) in `xml`; the tag name must
/// match exactly, so `<atom:link>` is not a `<link>` and `<items>` is not an `<item>`.
fn elements<'a>(xml: &'a str, name: &str) -> Vec<(&'a str, &'a str)> {
    let open = format!("<{name}");
    let close = format!("</{name}>");
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(at) = rest.find(&open) {
        let after = &rest[at + open.len()..];
        let boundary = after
            .chars()
            .next()
            .is_some_and(|c| c == '>' || c == '/' || c.is_whitespace());
        let Some(end) = after.find('>').filter(|_| boundary) else {
            rest = after;
            continue;
        };
        let attrs = &after[..end];
        let body = &after[end + 1..];
        if let Some(stripped) = attrs.strip_suffix('/') {
            out.push((stripped, ""));
            rest = body;
        } else if let Some(stop) = body.find(&close) {
            out.push((attrs, &body[..stop]));
            rest = &body[stop + close.len()..];
        } else {
            break;
        }
    }
    out
}

fn attribute<'a>(attrs: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("{name}=");
    let mut from = 0;
    while let Some(i) = attrs[from..].find(&key) {
        let at = from + i;
        let before_ok = at == 0 || attrs[..at].ends_with(char::is_whitespace);
        let value = &attrs[at + key.len()..];
        if before_ok && let Some(quote) = value.chars().next().filter(|c| *c == '"' || *c == '\'') {
            let inner = &value[1..];
            return inner.find(quote).map(|e| &inner[..e]);
        }
        from = at + key.len();
    }
    None
}

/// Basic named entities and numeric ones (`&#8220;`, `&#x201C;`); unknown ones stay as written.
pub fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let decoded = tail.find(';').filter(|e| *e <= 10).and_then(|e| {
            let name = &tail[1..e];
            let ch = match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ => name
                    .strip_prefix('#')
                    .and_then(|n| match n.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok(),
                        None => n.parse().ok(),
                    })
                    .and_then(char::from_u32),
            };
            ch.map(|c| (c, e))
        });
        match decoded {
            Some((c, e)) => {
                out.push(c);
                rest = &tail[e + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Element text: a CDATA section is taken as is, anything else has its entities decoded. Whitespace runs
/// (newlines in wrapped titles) become single spaces.
fn text_of(inner: &str) -> String {
    let t = inner.trim();
    let raw = match t
        .strip_prefix("<![CDATA[")
        .and_then(|c| c.strip_suffix("]]>"))
    {
        Some(cdata) => cdata.to_string(),
        None => decode_entities(t),
    };
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn link_of(item: &str) -> String {
    let links = elements(item, "link");
    // RSS: text inside <link>; Atom: href, preferring rel="alternate" (or none)
    if let Some((_, inner)) = links.iter().find(|(_, inner)| !inner.trim().is_empty()) {
        return text_of(inner);
    }
    links
        .iter()
        .filter(|(attrs, _)| attribute(attrs, "rel").is_none_or(|r| r == "alternate"))
        .find_map(|(attrs, _)| attribute(attrs, "href"))
        .map(decode_entities)
        .unwrap_or_default()
}

/// Up to `limit` items in feed order; items without a title are dropped.
pub fn parse_feed(xml: &str, source: &str, limit: usize) -> Vec<FeedItem> {
    let mut blocks = elements(xml, "item");
    if blocks.is_empty() {
        blocks = elements(xml, "entry");
    }
    blocks
        .into_iter()
        .filter_map(|(_, item)| {
            let title = elements(item, "title")
                .first()
                .map(|(_, t)| text_of(t))
                .filter(|t| !t.is_empty())?;
            Some(FeedItem {
                source: source.to_string(),
                title,
                link: link_of(item),
            })
        })
        .take(limit)
        .collect()
}

/// `https://g1.globo.com/rss/g1/` -> `g1`; `https://tecnoblog.net/feed/` -> `tecnoblog`.
pub fn source_name(url: &str) -> String {
    let host = url
        .split("://")
        .last()
        .unwrap_or(url)
        .split('/')
        .next()
        .unwrap_or_default();
    host.split('.')
        .find(|l| !matches!(*l, "www" | "feeds" | "feed" | "rss"))
        .unwrap_or(host)
        .to_string()
}

/// Special entry of `feeds`: the Hacker News top stories become one more page.
pub const HN_FEED: &str = "hackernews";
const HN_NAME: &str = "Hacker News";

fn fetch_hn_page(f: &dyn Fetch, limit: usize) -> Result<Vec<FeedItem>, String> {
    let stories = super::fetch_hn(f, limit.min(super::HN_LIMIT), super::HN_PARALLEL)?;
    Ok(stories
        .into_iter()
        .flatten()
        .map(|s| FeedItem {
            source: HN_NAME.into(),
            title: format!("{} ({}▲ {}c)", s.title, s.score, s.comments),
            link: s.link(),
        })
        .collect())
}

fn fetch_one(f: &dyn Fetch, url: &str, limit: usize) -> Result<Vec<FeedItem>, String> {
    let headers = [
        header(
            "Accept",
            "application/rss+xml, application/atom+xml, application/xml, text/xml",
        ),
        header("User-Agent", "crater"),
    ];
    let r = get_reply(f, url, &headers, &[])?;
    if r.status != 200 {
        return Err(http_error(r.status));
    }
    let items = parse_feed(&r.body, &source_name(url), limit);
    if items.is_empty() && !r.body.contains("<rss") && !r.body.contains("<feed") {
        return Err("resposta não parece um feed".into());
    }
    Ok(items)
}

/// All feeds in parallel, one page per feed in the order of `feeds`. A feed that fails only marks its own
/// page; the panel errors when none of them answered.
pub fn fetch_feeds(f: &dyn Fetch, feeds: &[String], limit: usize) -> Result<Vec<FeedPage>, String> {
    let results: Vec<Result<Vec<FeedItem>, String>> = std::thread::scope(|s| {
        let handles: Vec<_> = feeds
            .iter()
            .map(|u| {
                s.spawn(move || {
                    if u == HN_FEED {
                        fetch_hn_page(f, limit)
                    } else {
                        fetch_one(f, u, limit)
                    }
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or_else(|_| Err("falha interna".into())))
            .collect()
    });
    if !results.is_empty() && results.iter().all(Result::is_err) {
        return Err(results
            .into_iter()
            .find_map(Result::err)
            .unwrap_or_default());
    }
    Ok(feeds
        .iter()
        .zip(results)
        .map(|(u, items)| FeedPage {
            source: if u == HN_FEED {
                HN_NAME.into()
            } else {
                source_name(u)
            },
            items,
        })
        .collect())
}

#[cfg(test)]
mod tests;
