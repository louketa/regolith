use super::*;
use crate::home_src::testutil::FakeFetch;

const TRACE: &str = "fl=123f45\nh=1.1.1.1\nip=200.171.246.151\nts=1793300000.5\nvisit_scheme=https\nloc=BR\ntls=TLSv1.3\n";
/// `https://ipinfo.io/8.8.8.8/json`
const IPINFO: &str = r#"{
  "ip": "8.8.8.8",
  "hostname": "dns.google",
  "city": "Mountain View",
  "region": "California",
  "country": "US",
  "loc": "38.0088,-122.1175",
  "org": "AS15169 Google LLC",
  "postal": "94043",
  "timezone": "America/Los_Angeles"
}"#;
/// `https://ipwho.is/8.8.8.8` (trimmed)
const IPWHO: &str = r#"{"ip":"8.8.8.8","success":true,"type":"IPv4","country":"United States","country_code":"US","region":"California","city":"San Jose","latitude":37.3393939,"longitude":-121.8949553,"connection":{"asn":15169,"org":"Google LLC","isp":"Google LLC","domain":"google.com"}}"#;

fn t0() -> Instant {
    Instant::now()
}

fn details() -> IpDetails {
    IpDetails {
        city: Some("Mountain View".into()),
        region: Some("California".into()),
        country: Some("US".into()),
        org: Some("AS15169 Google LLC".into()),
        loc: Some("38.0088,-122.1175".into()),
    }
}

fn trace(ip: &str) -> Option<Trace> {
    Some(Trace {
        ip: ip.into(),
        country: Some("BR".into()),
    })
}

#[test]
fn trace_formats_and_garbage() {
    assert_eq!(
        parse_trace(TRACE),
        Some(Trace {
            ip: "200.171.246.151".into(),
            country: Some("BR".into())
        })
    );
    assert_eq!(
        parse_trace("200.171.246.151\n"),
        Some(Trace {
            ip: "200.171.246.151".into(),
            country: None
        })
    );
    assert_eq!(
        parse_trace("2804:14d:1::1"),
        Some(Trace {
            ip: "2804:14d:1::1".into(),
            country: None
        })
    );
    assert_eq!(parse_trace("<html>captive portal</html>"), None);
    assert_eq!(parse_trace("ip=nao-e-ip\nloc=BR"), None);
    assert_eq!(parse_trace(""), None);
}

#[test]
fn trace_tries_the_sources_in_order_skipping_intercepted_ones() {
    // 1.1.1.1 is unreachable (the firewall eats it), the second source answers
    let f = FakeFetch::default()
        .ok(TRACE_URLS[1], "200.171.246.151\n")
        .ok(TRACE_URLS[2], "9.9.9.9");
    assert_eq!(
        trace_ip(&f),
        Some(Trace {
            ip: "200.171.246.151".into(),
            country: None
        })
    );
    assert_eq!(f.urls(), vec![TRACE_URLS[0], TRACE_URLS[1]]);
    let none = FakeFetch::default()
        .status(TRACE_URLS[0], 403)
        .ok(TRACE_URLS[1], "<html>")
        .status(TRACE_URLS[2], 500);
    assert_eq!(trace_ip(&none), None);
}

#[test]
fn details_from_both_providers() {
    assert_eq!(parse_ipinfo(IPINFO).unwrap(), details());
    let w = parse_ipwho(IPWHO).unwrap();
    assert_eq!(
        (
            w.city.as_deref(),
            w.country.as_deref(),
            w.org.as_deref(),
            w.loc.as_deref()
        ),
        (
            Some("San Jose"),
            Some("US"),
            Some("AS15169 Google LLC"),
            Some("37.3393939,-121.8949553")
        )
    );
    assert!(parse_ipinfo(r#"{"ip":"10.0.0.1","bogon":true}"#).is_err());
    assert!(parse_ipinfo(r#"{"error":{"title":"Rate limit"}}"#).is_err());
    assert!(parse_ipwho(r#"{"ip":"1.1.1.1","success":false,"message":"Invalid IP"}"#).is_err());
    assert!(parse_ipinfo("<html>").is_err() && parse_ipwho("").is_err());
}

#[test]
fn lookup_falls_back_to_ipwho_and_gives_up_quietly() {
    let both = FakeFetch::default()
        .ok("https://ipinfo.io/8.8.8.8/json", IPINFO)
        .ok("https://ipwho.is/8.8.8.8", IPWHO);
    assert_eq!(lookup_ip(&both, "8.8.8.8"), Some(details()));
    let limited = FakeFetch::default()
        .status("https://ipinfo.io/8.8.8.8/json", 429)
        .ok("https://ipwho.is/8.8.8.8", IPWHO);
    assert_eq!(
        lookup_ip(&limited, "8.8.8.8").unwrap().city.as_deref(),
        Some("San Jose")
    );
    assert_eq!(lookup_ip(&FakeFetch::default(), "8.8.8.8"), None);
}

#[test]
fn a_new_ip_shows_at_once_pending_and_asks_for_details() {
    let mut s = IpState::default();
    let now = t0();
    assert_eq!(
        s.on_trace(trace("1.2.3.4"), "10:00:00", now),
        Some("1.2.3.4".into())
    );
    assert!(s.pending && !s.partial && !s.offline);
    assert_eq!(
        s.fields(),
        vec![
            ("IP", "1.2.3.4".to_string()),
            ("País", "BR".to_string()),
            ("Desde", "10:00:00".to_string())
        ]
    );
    s.on_lookup("1.2.3.4", Some(details()), now);
    assert!(!s.pending && !s.partial);
    let labels: Vec<_> = s.fields().iter().map(|(l, _)| *l).collect();
    assert_eq!(
        labels,
        ["IP", "Cidade", "Região", "País", "Org", "Loc", "Desde"]
    );
    assert_eq!(
        s.fields()[3].1,
        "US",
        "details country wins over the trace one"
    );
    // same IP again: nothing to look up, `since` kept
    assert_eq!(s.on_trace(trace("1.2.3.4"), "10:00:09", now), None);
    assert_eq!(s.since.as_deref(), Some("10:00:00"));
}

#[test]
fn an_ip_change_resets_the_details_and_since() {
    let mut s = IpState::default();
    let now = t0();
    s.on_trace(trace("1.2.3.4"), "10:00:00", now);
    s.on_lookup("1.2.3.4", Some(details()), now);
    assert_eq!(
        s.on_trace(trace("5.6.7.8"), "10:05:00", now),
        Some("5.6.7.8".into())
    );
    assert!(s.pending && s.details.is_none());
    assert_eq!(s.since.as_deref(), Some("10:05:00"));
    // the answer for the old IP arrives late and is dropped
    s.on_lookup("1.2.3.4", Some(details()), now);
    assert!(s.pending && s.details.is_none());
}

#[test]
fn a_failed_lookup_is_partial_and_retried_after_30s() {
    let mut s = IpState::default();
    let now = t0();
    s.on_trace(trace("1.2.3.4"), "10:00:00", now);
    s.on_lookup("1.2.3.4", None, now);
    assert!(s.partial && !s.pending && s.details.is_none());
    assert_eq!(
        s.on_trace(trace("1.2.3.4"), "x", now + Duration::from_secs(10)),
        None
    );
    assert_eq!(
        s.on_trace(trace("1.2.3.4"), "x", now + Duration::from_secs(30)),
        Some("1.2.3.4".into())
    );
    s.on_lookup("1.2.3.4", Some(details()), now + Duration::from_secs(31));
    assert!(!s.partial);
    assert_eq!(
        s.on_trace(trace("1.2.3.4"), "x", now + Duration::from_secs(120)),
        None
    );
}

#[test]
fn offline_keeps_the_last_ip_and_clears_when_the_network_returns() {
    let mut s = IpState::default();
    let now = t0();
    assert_eq!(s.on_trace(None, "10:00:00", now), None);
    assert!(s.offline && s.ip.is_none() && s.fields().is_empty());
    s.on_trace(trace("1.2.3.4"), "10:00:03", now);
    s.on_lookup("1.2.3.4", Some(details()), now);
    assert_eq!(s.on_trace(None, "10:00:06", now), None);
    assert!(s.offline);
    assert_eq!(s.fields()[0], ("IP", "1.2.3.4".to_string()));
    assert_eq!(s.on_trace(trace("1.2.3.4"), "10:00:09", now), None);
    assert!(!s.offline);
    assert_eq!(s.since.as_deref(), Some("10:00:03"));
}
