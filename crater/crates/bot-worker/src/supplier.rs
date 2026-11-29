//! Built-in `supplier.import`: fetches affiliate offers from a supplier's API on this PC.
//! Each supplier slug maps to a [`Fetcher`]; credentials live only in the worker config.

pub mod shopee;

use crate::config::Config;
use crate::http::RawPost;
use anyhow::{Context, bail};
use serde::Serialize;
use serde_json::{Value, json};
use std::time::Duration;

/// Hard cap of the serialized `complete.result` accepted by the backend.
pub const RESULT_MAX_BYTES: usize = 32 * 1024;
pub const MAX_LIMIT: u64 = 25;
pub const MAX_PAYLOAD_BYTES: usize = 8 * 1024;
pub const MAX_KEYWORD_CHARS: usize = 100;
pub const MAX_PAGE: u64 = 100;
/// Items per `supplier.price_sync` batch and the bounds of the numeric values it reports.
pub const MAX_SYNC_ITEMS: usize = 50;
pub const MAX_EXTERNAL_ID_DIGITS: usize = 18;
pub const PRICE_CENTS_MAX: i64 = 4_000_000_000;
/// Consecutive `error` items after which the rest of the batch is given up.
const MAX_CONSECUTIVE_ERRORS: u32 = 3;
const RUN_ID_MAX: usize = 40;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sort {
    BestSelling,
    HighestDiscount,
}

#[derive(Debug, PartialEq)]
pub struct Request {
    pub rule_id: u64,
    pub keyword: String,
    pub sort: Sort,
    pub limit: u64,
    pub page: u64,
}

/// One normalized offer, serialized exactly as the backend contract expects.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Offer {
    pub external_id: String,
    pub name: String,
    pub description: Option<String>,
    pub image: String,
    pub affiliate_url: String,
    pub price_cents: i64,
    pub original_price_cents: Option<i64>,
    pub discount_percent: Option<i64>,
    pub sales: Option<f64>,
    pub shop_name: Option<String>,
    pub rating: Option<f64>,
}

pub trait Fetcher {
    /// `now` is unix seconds (offers whose period already ended are dropped).
    fn fetch(&self, http: &dyn RawPost, now: u64, req: &Request) -> anyhow::Result<Vec<Offer>>;
}

/// Slug -> fetcher. The only place that knows which suppliers exist.
pub fn fetcher_for(slug: &str, cfg: &Config) -> anyhow::Result<Box<dyn Fetcher>> {
    match slug {
        shopee::SLUG => {
            let sup = cfg
                .suppliers
                .get(slug)
                .with_context(|| format!("supplier {slug} has no credentials in this worker"))?;
            Ok(Box::new(shopee::Shopee::new(sup)))
        }
        other => bail!("no fetcher for supplier {other}"),
    }
}

/// Validates the job payload: `(supplier slug, request)`.
pub fn parse_payload(p: &Value) -> anyhow::Result<(String, Request)> {
    if p.to_string().len() > MAX_PAYLOAD_BYTES {
        bail!("payload larger than {MAX_PAYLOAD_BYTES} bytes");
    }
    let slug = p["supplier"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .context("payload.supplier missing")?;
    let sort = match p["sort"].as_str() {
        Some("best_selling") => Sort::BestSelling,
        Some("highest_discount") => Sort::HighestDiscount,
        _ => bail!("payload.sort must be best_selling or highest_discount"),
    };
    let keyword = p["keyword"].as_str().unwrap_or("").trim().to_string();
    if keyword.chars().count() > MAX_KEYWORD_CHARS {
        bail!("payload.keyword longer than {MAX_KEYWORD_CHARS} characters");
    }
    let page = p["page"].as_u64().unwrap_or(1);
    if !(1..=MAX_PAGE).contains(&page) {
        bail!("payload.page must be between 1 and {MAX_PAGE}");
    }
    let req = Request {
        rule_id: p["rule_id"].as_u64().context("payload.rule_id missing")?,
        keyword,
        sort,
        limit: p["limit"].as_u64().unwrap_or(MAX_LIMIT).clamp(1, MAX_LIMIT),
        page,
    };
    Ok((slug.to_string(), req))
}

/// `{"offers":[...]}`, cutting the list from the end until it fits in [`RESULT_MAX_BYTES`].
pub fn result_json(mut offers: Vec<Offer>, log: &mut Vec<String>) -> Value {
    let total = offers.len();
    let size = |o: &[Offer]| json!({"offers": o}).to_string().len();
    while !offers.is_empty() && size(&offers) > RESULT_MAX_BYTES {
        offers.pop();
    }
    if offers.len() < total {
        log.push(format!(
            "result truncated to fit {RESULT_MAX_BYTES} bytes: kept {} of {total} offers",
            offers.len()
        ));
    }
    json!({"offers": offers})
}

/// Whole job: payload -> fetcher -> result + log lines. Errors are short and secret-free.
pub fn run(
    cfg: &Config,
    http: &dyn RawPost,
    now: u64,
    payload: &Value,
) -> anyhow::Result<(Value, Vec<String>)> {
    let (slug, req) = parse_payload(payload)?;
    let fetcher = fetcher_for(&slug, cfg)?;
    let offers = fetcher.fetch(http, now, &req)?;
    let mut log = vec![format!(
        "{slug}: {} offers (rule {}, page {})",
        offers.len(),
        req.rule_id,
        req.page
    )];
    let result = result_json(offers, &mut log);
    Ok((result, log))
}

// ------------------------------------------------------------- supplier.price_sync

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ItemStatus {
    Ok,
    NotFound,
    Unavailable,
    Error,
}

/// What one lookup found. `halt` = stop the whole batch (rate limit, bad credentials).
#[derive(Clone, Debug, PartialEq)]
pub struct ItemOutcome {
    pub status: ItemStatus,
    pub price_cents: Option<i64>,
    pub original_price_cents: Option<i64>,
    pub discount_percent: Option<i64>,
    pub halt: bool,
    /// Short, secret-free reason for the job log (errors only).
    pub note: Option<String>,
}

impl ItemOutcome {
    pub fn of(status: ItemStatus) -> Self {
        Self {
            status,
            price_cents: None,
            original_price_cents: None,
            discount_percent: None,
            halt: false,
            note: None,
        }
    }

    pub fn error(note: impl Into<String>, halt: bool) -> Self {
        Self {
            halt,
            note: Some(note.into()),
            ..Self::of(ItemStatus::Error)
        }
    }
}

/// One entry of `result.items`; the numbers are null unless the status is `ok`.
#[derive(Serialize, Debug, PartialEq)]
pub struct ItemPrice {
    pub external_id: String,
    pub status: ItemStatus,
    pub price_cents: Option<i64>,
    pub original_price_cents: Option<i64>,
    pub discount_percent: Option<i64>,
}

impl ItemPrice {
    fn new(external_id: &str, o: &ItemOutcome) -> Self {
        Self {
            external_id: external_id.into(),
            status: o.status,
            price_cents: o.price_cents,
            original_price_cents: o.original_price_cents,
            discount_percent: o.discount_percent,
        }
    }
}

pub trait PriceLookup {
    /// One request for one item. `now` is unix seconds (signature timestamp and period check).
    fn lookup(&self, http: &dyn RawPost, now: u64, item_id: u64) -> ItemOutcome;
}

/// Slug -> price lookup, next to [`fetcher_for`].
pub fn price_lookup_for(slug: &str, cfg: &Config) -> anyhow::Result<Box<dyn PriceLookup>> {
    match slug {
        shopee::SLUG => {
            let sup = cfg
                .suppliers
                .get(slug)
                .with_context(|| format!("supplier {slug} has no credentials in this worker"))?;
            Ok(Box::new(shopee::Shopee::new(sup)))
        }
        other => bail!("no price lookup for supplier {other}"),
    }
}

/// One payload item: the id as received (echoed in the result) and its numeric form
/// (None = invalid, reported as `error` without a request).
#[derive(Debug, PartialEq)]
pub struct SyncItem {
    pub external_id: String,
    pub item_id: Option<u64>,
}

#[derive(Debug, PartialEq)]
pub struct SyncRequest {
    pub supplier: String,
    pub run_id: String,
    pub items: Vec<SyncItem>,
}

/// Validates the batch payload; an invalid item does not fail the batch.
pub fn parse_sync_payload(p: &Value) -> anyhow::Result<SyncRequest> {
    if p.to_string().len() > MAX_PAYLOAD_BYTES {
        bail!("payload larger than {MAX_PAYLOAD_BYTES} bytes");
    }
    let supplier = p["supplier"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .context("payload.supplier missing")?
        .to_string();
    let list = p["items"].as_array().context("payload.items missing")?;
    if list.is_empty() || list.len() > MAX_SYNC_ITEMS {
        bail!("payload.items must have between 1 and {MAX_SYNC_ITEMS} items");
    }
    // the run id only labels the log: keep it short and harmless
    let run_id: String = p["run_id"]
        .as_str()
        .unwrap_or("")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || ":-_".contains(*c))
        .take(RUN_ID_MAX)
        .collect();
    let items = list
        .iter()
        .map(|i| match i["external_id"].as_str() {
            Some(id) => {
                let valid = (1..=MAX_EXTERNAL_ID_DIGITS).contains(&id.len())
                    && id.bytes().all(|b| b.is_ascii_digit());
                SyncItem {
                    external_id: id.chars().take(64).collect(),
                    item_id: valid.then(|| id.parse().ok()).flatten(),
                }
            }
            None => SyncItem {
                external_id: String::new(),
                item_id: None,
            },
        })
        .collect();
    Ok(SyncRequest {
        supplier,
        run_id: if run_id.is_empty() {
            "-".into()
        } else {
            run_id
        },
        items,
    })
}

/// Clock, pause, cancel flag and log sink of a price sync (all injected so tests need no sleeping).
pub struct SyncEnv<'a> {
    pub now: &'a dyn Fn() -> u64,
    /// Pauses; false = cancelled meanwhile.
    pub sleep: &'a dyn Fn(Duration) -> bool,
    pub cancelled: &'a dyn Fn() -> bool,
    pub log: &'a dyn Fn(String),
}

#[derive(Default)]
struct Tally {
    ok: usize,
    not_found: usize,
    unavailable: usize,
    error: usize,
}

impl Tally {
    fn add(&mut self, s: ItemStatus) {
        match s {
            ItemStatus::Ok => self.ok += 1,
            ItemStatus::NotFound => self.not_found += 1,
            ItemStatus::Unavailable => self.unavailable += 1,
            ItemStatus::Error => self.error += 1,
        }
    }

    fn line(&self, req: &SyncRequest, done: usize) -> String {
        format!(
            "price_sync {} run {}: {done}/{} ok={} not_found={} unavailable={} error={}",
            req.supplier,
            req.run_id,
            req.items.len(),
            self.ok,
            self.not_found,
            self.unavailable,
            self.error
        )
    }
}

/// Whole batch: one request per item, in order, with a pause between requests. `Ok(None)` =
/// cancelled (nothing to report). A repeated `external_id` (same number) is looked up once and
/// the others repeat that result, with no request or pause. A rate limit or credential error gives up the rest of the
/// batch as `error`, and so do [`MAX_CONSECUTIVE_ERRORS`] errors in a row.
pub fn run_price_sync(
    cfg: &Config,
    http: &dyn RawPost,
    payload: &Value,
    env: &SyncEnv,
) -> anyhow::Result<Option<Value>> {
    let req = parse_sync_payload(payload)?;
    let lookup = price_lookup_for(&req.supplier, cfg)?;
    let delay = Duration::from_millis(
        cfg.suppliers
            .get(&req.supplier)
            .map_or(0, |s| s.item_delay_ms),
    );
    let mut out: Vec<ItemPrice> = Vec::with_capacity(req.items.len());
    let (mut tally, mut streak) = (Tally::default(), 0u32);
    let mut seen: std::collections::HashMap<u64, ItemOutcome> = std::collections::HashMap::new();
    let give_up = |out: &mut Vec<ItemPrice>, tally: &mut Tally, reason: &str| {
        if out.len() < req.items.len() {
            (env.log)(format!(
                "price_sync {}: {reason}; remaining items marked as error",
                req.supplier
            ));
        }
        for item in &req.items[out.len()..] {
            let o = ItemOutcome::error(reason, false);
            tally.add(o.status);
            out.push(ItemPrice::new(&item.external_id, &o));
        }
    };
    for (i, item) in req.items.iter().enumerate() {
        if (env.cancelled)() {
            return Ok(None);
        }
        let Some(item_id) = item.item_id else {
            let o = ItemOutcome::error("invalid external_id", false);
            tally.add(o.status);
            out.push(ItemPrice::new(&item.external_id, &o));
            (env.log)(tally.line(&req, out.len()));
            continue;
        };
        // a repeated id gets the first answer back: one request per distinct id
        if let Some(first) = seen.get(&item_id) {
            tally.add(first.status);
            out.push(ItemPrice::new(&item.external_id, first));
            (env.log)(tally.line(&req, out.len()));
            continue;
        }
        let o = lookup.lookup(http, (env.now)(), item_id);
        seen.insert(item_id, o.clone());
        tally.add(o.status);
        out.push(ItemPrice::new(&item.external_id, &o));
        if let Some(note) = &o.note {
            (env.log)(format!("item {}: error ({note})", item.external_id));
        }
        (env.log)(tally.line(&req, out.len()));
        streak = if o.status == ItemStatus::Error {
            streak + 1
        } else {
            0
        };
        if o.halt {
            give_up(&mut out, &mut tally, "batch stopped");
            break;
        }
        if streak >= MAX_CONSECUTIVE_ERRORS {
            give_up(&mut out, &mut tally, "too many consecutive errors");
            break;
        }
        if i + 1 < req.items.len() && !delay.is_zero() && !(env.cancelled)() && !(env.sleep)(delay)
        {
            return Ok(None);
        }
    }
    let result = json!({"items": out});
    if result.to_string().len() > RESULT_MAX_BYTES {
        bail!("result larger than {RESULT_MAX_BYTES} bytes");
    }
    (env.log)(format!("{} (done)", tally.line(&req, out.len())));
    Ok(Some(result))
}
