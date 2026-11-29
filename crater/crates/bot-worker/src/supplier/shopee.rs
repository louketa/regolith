//! Shopee Affiliate Open API (GraphQL `productOfferV2`). Mirrors the backend's
//! `ShopeeAffiliateClient` / `ShopeeOffer` so both produce the same offers.

use super::{Fetcher, ItemOutcome, ItemStatus, Offer, PRICE_CENTS_MAX, PriceLookup, Request, Sort};
use crate::config::Supplier;
use crate::http::{RawPost, Reply};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub const SLUG: &str = "shopee";
const DEFAULT_ENDPOINT: &str = "https://open-api.affiliate.shopee.com.br/graphql";
const IMAGE_MAX: usize = 255;
const LINK_MAX: usize = 2048;
const NAME_MAX: usize = 120;
const DESCRIPTION_MAX: usize = 255;
const FALLBACK_DESCRIPTION: &str = "Oferta da Shopee";

pub struct Shopee {
    app_id: String,
    secret: String,
    endpoint: String,
}

impl Shopee {
    pub fn new(s: &Supplier) -> Self {
        Self {
            app_id: s.app_id.clone(),
            secret: s.secret.clone(),
            endpoint: s
                .endpoint
                .clone()
                .unwrap_or_else(|| DEFAULT_ENDPOINT.into()),
        }
    }

    fn scrub(&self, msg: &str) -> String {
        msg.replace(&self.secret, "***")
            .replace(&self.app_id, "***")
    }
}

/// Shopee has no discount sort: highest_discount fetches by relevance (1) and is re-sorted afterwards.
fn sort_type(sort: Sort) -> u8 {
    match sort {
        Sort::BestSelling => 2,
        Sort::HighestDiscount => 1,
    }
}

/// Literal arguments only; the keyword is a JSON-escaped string.
pub fn query(sort: Sort, limit: u64, page: u64, keyword: &str) -> String {
    let mut args = format!(
        "sortType: {}, page: {page}, limit: {limit}",
        sort_type(sort)
    );
    let kw = keyword.trim();
    if !kw.is_empty() {
        args.push_str(&format!(
            ", keyword: {}",
            serde_json::to_string(kw).unwrap_or_default()
        ));
    }
    format!(
        "{{ productOfferV2({args}) {{ nodes {{ itemId productName priceMin priceDiscountRate imageUrl offerLink shopName sales ratingStar periodEndTime }} pageInfo {{ page limit hasNextPage }} }} }}"
    )
}

/// sha256(AppId + Timestamp + Payload + Secret) as lowercase hex; Payload is the exact body sent.
pub fn signature(app_id: &str, timestamp: u64, payload: &str, secret: &str) -> String {
    let digest = Sha256::digest(format!("{app_id}{timestamp}{payload}{secret}").as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn authorization(app_id: &str, secret: &str, timestamp: u64, body: &str) -> String {
    format!(
        "Authorization: SHA256 Credential={app_id}, Timestamp={timestamp}, Signature={}",
        signature(app_id, timestamp, body, secret)
    )
}

/// Why a reply carries no usable `nodes`.
#[derive(Debug, PartialEq)]
enum Failure {
    /// GraphQL `errors[0].extensions.code` (None when absent).
    Api(Option<i64>),
    /// HTTP 429.
    RateLimit,
    /// Any other non-2xx status or a body without `nodes`.
    Http(u16),
}

/// Shopee error codes: 10030 = rate limit, 10020 / 10035 = bad or unauthorized credentials.
const CODE_RATE_LIMIT: i64 = 10030;
const CODES_CREDENTIAL: [i64; 2] = [10020, 10035];

/// Reads the reply: `errors` win over the status, then the status / `nodes` shape is checked.
fn analyze(reply: &Reply) -> Result<Vec<Value>, Failure> {
    let mut json: Value = serde_json::from_str(&reply.body).unwrap_or(Value::Null);
    if let Some(first) = json["errors"].as_array().and_then(|a| a.first()) {
        return Err(Failure::Api(first["extensions"]["code"].as_i64()));
    }
    // pointer_mut: indexing a non-object body with a key would panic
    let nodes = match json
        .pointer_mut("/data/productOfferV2/nodes")
        .map(Value::take)
    {
        Some(Value::Array(n)) if (200..300).contains(&reply.status) => n,
        _ if reply.status == 429 => return Err(Failure::RateLimit),
        _ => return Err(Failure::Http(reply.status)),
    };
    Ok(nodes)
}

impl Fetcher for Shopee {
    fn fetch(&self, http: &dyn RawPost, now: u64, req: &Request) -> anyhow::Result<Vec<Offer>> {
        let body = serde_json::to_string(
            &json!({"query": query(req.sort, req.limit, req.page, &req.keyword)}),
        )?;
        let header = authorization(&self.app_id, &self.secret, now, &body);
        let reply = http.post_raw(&self.endpoint, &header, &body).map_err(|e| {
            anyhow::anyhow!("Shopee request failed: {}", self.scrub(&e.to_string()))
        })?;
        let nodes = analyze(&reply).map_err(|f| match f {
            Failure::Api(code) => anyhow::anyhow!(
                "Shopee API error (code {})",
                code.map(|c| c.to_string())
                    .unwrap_or_else(|| "unknown".into())
            ),
            Failure::RateLimit => anyhow::anyhow!("Shopee rate limit (HTTP 429)"),
            Failure::Http(status) => anyhow::anyhow!("Shopee unexpected response (HTTP {status})"),
        })?;
        let mut offers: Vec<Offer> = nodes
            .iter()
            .filter_map(|n| offer_from_node(n, now))
            .collect();
        if req.sort == Sort::HighestDiscount {
            // stable: ties keep the API order; offers without a discount go last
            offers.sort_by_key(|o| std::cmp::Reverse(o.discount_percent.unwrap_or(0)));
        }
        Ok(offers)
    }
}

/// Same literal-only arguments the backend's `offerByItemId` sends; `item_id` is always a
/// formatted integer, never text.
pub fn item_query(item_id: u64) -> String {
    format!(
        "{{ productOfferV2(sortType: 1, page: 1, limit: 1, itemId: {item_id}) {{ nodes {{ itemId priceMin priceDiscountRate periodEndTime }} }} }}"
    )
}

impl PriceLookup for Shopee {
    fn lookup(&self, http: &dyn RawPost, now: u64, item_id: u64) -> ItemOutcome {
        let Ok(body) = serde_json::to_string(&json!({"query": item_query(item_id)})) else {
            return ItemOutcome::error("request not built", false);
        };
        let header = authorization(&self.app_id, &self.secret, now, &body);
        let reply = match http.post_raw(&self.endpoint, &header, &body) {
            Ok(r) => r,
            Err(e) => {
                return ItemOutcome::error(
                    format!("network: {}", cut(&self.scrub(&e.to_string()), 120)),
                    false,
                );
            }
        };
        // a 429 stops the batch whatever the body says
        if reply.status == 429 {
            return ItemOutcome::error("rate limit (HTTP 429)", true);
        }
        let nodes = match analyze(&reply) {
            Ok(n) => n,
            Err(Failure::Api(Some(code))) if code == CODE_RATE_LIMIT => {
                return ItemOutcome::error("rate limit (code 10030)", true);
            }
            Err(Failure::Api(Some(code))) if CODES_CREDENTIAL.contains(&code) => {
                return ItemOutcome::error(format!("credential error (code {code})"), true);
            }
            Err(Failure::Api(code)) => {
                return ItemOutcome::error(
                    format!(
                        "API error (code {})",
                        code.map_or("unknown".into(), |c| c.to_string())
                    ),
                    false,
                );
            }
            Err(Failure::RateLimit) => return ItemOutcome::error("rate limit (HTTP 429)", true),
            Err(Failure::Http(status)) => {
                return ItemOutcome::error(format!("unexpected response (HTTP {status})"), false);
            }
        };
        let Some(node) = nodes.iter().find(|n| n.is_object()) else {
            return ItemOutcome::of(ItemStatus::NotFound);
        };
        if text(&node["itemId"]).parse::<u64>().ok() != Some(item_id) {
            return ItemOutcome::of(ItemStatus::NotFound);
        }
        // missing, null or unreadable (non-numeric, NaN) is a schema/data problem, not proof the
        // product is gone: `error`, so a Shopee schema change never deactivates products in bulk
        let Some(price) = number(&node["priceMin"]) else {
            return ItemOutcome::error("priceMin missing or unreadable", false);
        };
        if price <= 0.0 {
            return ItemOutcome::of(ItemStatus::Unavailable);
        }
        let ends_at = number(&node["periodEndTime"]).unwrap_or(0.0) as i64;
        if ends_at > 0 && ends_at <= now as i64 {
            return ItemOutcome::of(ItemStatus::Unavailable);
        }
        let f = price_fields(price, number(&node["priceDiscountRate"]).unwrap_or(0.0));
        if !(1..=PRICE_CENTS_MAX).contains(&f.price_cents) {
            return ItemOutcome::error("price out of range", false);
        }
        // an original price above the cap is dropped together with the discount, to stay consistent
        let too_big = f.original_price_cents.is_some_and(|o| o > PRICE_CENTS_MAX);
        ItemOutcome {
            status: ItemStatus::Ok,
            price_cents: Some(f.price_cents),
            original_price_cents: f.original_price_cents.filter(|_| !too_big),
            discount_percent: f.discount_percent.filter(|_| !too_big),
            halt: false,
            note: None,
        }
    }
}

/// Price numbers derived from `priceMin` / `priceDiscountRate`, shared by import and price sync.
#[derive(Debug, PartialEq)]
pub struct PriceFields {
    pub price_cents: i64,
    /// Derived from the discount rate; None without a valid rate or when not above the price.
    pub original_price_cents: Option<i64>,
    pub discount_percent: Option<i64>,
}

/// `rate_raw` is the API's `priceDiscountRate`; only 1..=99 counts as a discount.
pub fn price_fields(price: f64, rate_raw: f64) -> PriceFields {
    let rate = rate_raw as i64;
    let rate = (1..=99).contains(&rate).then_some(rate);
    let price_cents = (price * 100.0).round() as i64;
    let original_price_cents = rate
        .map(|r| {
            ((price / (1.0 - r as f64 / 100.0) * 100.0).round() / 100.0 * 100.0).round() as i64
        })
        .filter(|o| *o > price_cents);
    PriceFields {
        price_cents,
        original_price_cents,
        discount_percent: rate,
    }
}

/// The API may send numbers as JSON numbers or decimal strings.
fn number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok().filter(|f| f.is_finite()),
        _ => None,
    }
}

fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn cut(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

/// Thousands with `.` like PHP `number_format($n, 0, ',', '.')`.
fn thousands(n: i64) -> String {
    let digits = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

fn description(shop: Option<&str>, sales: Option<f64>, rating: Option<f64>) -> String {
    let mut parts = Vec::new();
    if let Some(s) = shop {
        parts.push(s.to_string());
    }
    if let Some(s) = sales.filter(|s| *s > 0.0) {
        parts.push(format!("{} vendidos", thousands(s.round() as i64)));
    }
    if let Some(r) = rating.filter(|r| *r > 0.0) {
        let one = format!("{:.1}", (r * 10.0).round() / 10.0).replace('.', ",");
        parts.push(format!(
            "nota {}",
            one.trim_end_matches('0').trim_end_matches(',')
        ));
    }
    let text = cut(&parts.join(" · "), DESCRIPTION_MAX);
    if text.is_empty() {
        FALLBACK_DESCRIPTION.into()
    } else {
        text
    }
}

fn is_https(s: &str) -> bool {
    s.get(..8)
        .is_some_and(|p| p.eq_ignore_ascii_case("https://"))
}

/// None when the offer is unusable (same discard rules as the backend's `fromNode` + `isImportable`).
pub fn offer_from_node(node: &Value, now: u64) -> Option<Offer> {
    let item_id = text(&node["itemId"]);
    let name = text(&node["productName"]);
    let link = text(&node["offerLink"]);
    let image = text(&node["imageUrl"]);
    let price = number(&node["priceMin"])?;
    let ends_at = number(&node["periodEndTime"]).unwrap_or(0.0) as i64;
    if item_id.is_empty() || name.is_empty() || !is_https(&link) || price <= 0.0 {
        return None;
    }
    if ends_at > 0 && ends_at <= now as i64 {
        return None;
    }
    if link.chars().count() > LINK_MAX || !is_https(&image) || image.chars().count() > IMAGE_MAX {
        return None;
    }
    let PriceFields {
        price_cents,
        original_price_cents: original_cents,
        discount_percent: rate,
    } = price_fields(price, number(&node["priceDiscountRate"]).unwrap_or(0.0));
    let shop = Some(text(&node["shopName"])).filter(|s| !s.is_empty());
    let sales = number(&node["sales"]);
    let rating = number(&node["ratingStar"]);
    Some(Offer {
        external_id: item_id,
        name: cut(&name, NAME_MAX),
        description: Some(description(shop.as_deref(), sales, rating)),
        image,
        affiliate_url: link,
        price_cents,
        original_price_cents: original_cents,
        discount_percent: rate,
        sales,
        shop_name: shop,
        rating,
    })
}
