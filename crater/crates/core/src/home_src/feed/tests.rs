use super::*;
use crate::home_src::testutil::FakeFetch;

/// Shape of `https://g1.globo.com/rss/g1/` (2026-10-29, trimmed): the channel and its image have their own
/// title/link, `<atom:subtitle>` must not be read as a title, descriptions are CDATA with markup.
const G1: &str = r#"<?xml version='1.0' encoding='UTF-8'?>
<rss xmlns:atom="http://www.w3.org/2005/Atom" xmlns:media="http://search.yahoo.com/mrss/" version="2.0">  <channel> <title>g1</title> <link>https://g1.globo.com/</link> <description>Últimas notícias</description> <atom:link href="https://g1.globo.com/rss/g1/" rel="self" type="application/rss+xml"/> <image> <url>https://s2-g1.glbimg.com/g1.png</url> <title>g1</title> <link>https://g1.globo.com/</link> <width>144</width> </image>  <item> <title>Dia de Finados: saiba o que abre e fecha na segunda (2) em Teresina</title>  <atom:subtitle>Lojas do Centro não abrem na segunda-feira (2).</atom:subtitle>  <link>https://g1.globo.com/pi/piaui/noticia/2026/10/29/dia-de-finados-abre-e-fecha-teresina.ghtml</link> <guid isPermaLink="true">https://g1.globo.com/pi/piaui/noticia/2026/10/29/dia-de-finados-abre-e-fecha-teresina.ghtml</guid> <description>  <![CDATA[ <img src="https://s2-g1.glbimg.com/x.png" /><br /> ]]>    Centro de Teresina
Divulgação/Sindilojas
O feriado altera o funcionamento do comércio.</description> </item> <item> <title>Segundo título</title> <link>https://g1.globo.com/segundo.ghtml</link> </item> </channel></rss>"#;

/// Shape of `https://tecnoblog.net/feed/` (trimmed): numeric entities in titles, CDATA creator/categories.
const TECNOBLOG: &str = r#"<?xml version="1.0" encoding="UTF-8"?><rss version="2.0" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:atom="http://www.w3.org/2005/Atom">

<channel>
	<title>Tecnoblog</title>
	<atom:link href="https://tecnoblog.net/feed/" rel="self" type="application/rss+xml" />
	<link>https://tecnoblog.net/</link>
	<atom:link rel="hub" href="https://websubhub.com/hub"/>
	<item>
		<title>Android 17: Jovi começa a liberar OriginOS 7 no Brasil</title>
		<link>https://tecnoblog.net/noticias/android-17-jovi-comeca-a-liberar-originos-7-no-brasil/</link>
					<comments>https://tecnoblog.net/noticias/android-17-jovi-comeca-a-liberar-originos-7-no-brasil/#respond</comments>
		<dc:creator><![CDATA[Felipe Faustino]]></dc:creator>
		<category><![CDATA[Android]]></category>
		<guid isPermaLink="false">https://tecnoblog.net/?post_type=noticias&#038;p=943842</guid>
		<description><![CDATA[<p>Sistema baseado no Android 17.</p>]]></description>
	</item>
	<item>
		<title>PowerToys 0.102: &#8220;canivete suíço&#8221; do Windows agora facilita uso do mouse</title>
		<link>https://tecnoblog.net/noticias/powertoys-0-102/</link>
	</item>
</channel></rss>"#;

const ATOM: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <title>Exemplo</title>
  <link href="https://example.org/" rel="alternate"/>
  <link href="https://example.org/feed.atom" rel="self"/>
  <entry>
    <title type="html">Rust &amp;amp; Cia: &lt;novo&gt;</title>
    <link rel="self" href="https://example.org/api/1"/>
    <link rel="alternate" href="https://example.org/post/1?a=1&amp;b=2"/>
    <id>urn:1</id>
  </entry>
  <entry>
    <title><![CDATA[Segundo & último]]></title>
    <link href="https://example.org/post/2"/>
  </entry>
</feed>"#;

#[test]
fn g1_items_skip_the_channel_title_and_atom_namespaced_tags() {
    let items = parse_feed(G1, "g1", 100);
    assert_eq!(items.len(), 2);
    assert_eq!(
        items[0].title,
        "Dia de Finados: saiba o que abre e fecha na segunda (2) em Teresina"
    );
    assert_eq!(
        items[0].link,
        "https://g1.globo.com/pi/piaui/noticia/2026/10/29/dia-de-finados-abre-e-fecha-teresina.ghtml"
    );
    assert_eq!(
        (
            items[1].title.as_str(),
            items[1].link.as_str(),
            items[1].source.as_str()
        ),
        ("Segundo título", "https://g1.globo.com/segundo.ghtml", "g1")
    );
}

#[test]
fn tecnoblog_decodes_numeric_entities() {
    let items = parse_feed(TECNOBLOG, "tecnoblog", 100);
    assert_eq!(items.len(), 2);
    assert_eq!(
        items[0].title,
        "Android 17: Jovi começa a liberar OriginOS 7 no Brasil"
    );
    assert_eq!(
        items[0].link,
        "https://tecnoblog.net/noticias/android-17-jovi-comeca-a-liberar-originos-7-no-brasil/"
    );
    assert_eq!(
        items[1].title,
        "PowerToys 0.102: “canivete suíço” do Windows agora facilita uso do mouse"
    );
}

#[test]
fn atom_entries_use_href_cdata_and_entities() {
    let items = parse_feed(ATOM, "ex", 100);
    assert_eq!(items.len(), 2);
    // `&amp;amp;` decodes once; the alternate link wins over `rel="self"`, with its entity decoded
    assert_eq!(items[0].title, "Rust &amp; Cia: <novo>");
    assert_eq!(items[0].link, "https://example.org/post/1?a=1&b=2");
    assert_eq!(
        (items[1].title.as_str(), items[1].link.as_str()),
        ("Segundo & último", "https://example.org/post/2")
    );
}

#[test]
fn limit_and_missing_titles_are_respected() {
    assert_eq!(parse_feed(G1, "g1", 1).len(), 1);
    assert_eq!(parse_feed("<rss><channel><item><link>https://x</link></item><item><title>ok</title></item></channel></rss>", "s", 10).len(), 1);
    assert!(parse_feed("<html>portal cativo</html>", "s", 10).is_empty());
    assert!(parse_feed("", "s", 10).is_empty());
}

#[test]
fn entities_named_numeric_and_unknown() {
    assert_eq!(
        decode_entities(
            "a &amp; b &lt;c&gt; &quot;d&quot; &apos;e&apos; &#8220;f&#x201D; &nbsp; & solto &#zzz;"
        ),
        "a & b <c> \"d\" 'e' “f” &nbsp; & solto &#zzz;"
    );
}

#[test]
fn source_names_come_from_the_host() {
    assert_eq!(source_name("https://g1.globo.com/rss/g1/"), "g1");
    assert_eq!(source_name("https://tecnoblog.net/feed/"), "tecnoblog");
    assert_eq!(source_name("https://www.example.org/rss"), "example");
    assert_eq!(source_name("https://feeds.bbci.co.uk/news/rss.xml"), "bbci");
}

#[test]
fn fetch_makes_one_page_per_feed_and_survives_one_failure() {
    let f = FakeFetch::default()
        .ok("https://g1.globo.com/rss/g1/", G1)
        .ok("https://tecnoblog.net/feed/", TECNOBLOG);
    let feeds: Vec<String> = vec![
        "https://g1.globo.com/rss/g1/".into(),
        "https://tecnoblog.net/feed/".into(),
    ];
    let pages = fetch_feeds(&f, &feeds, 100).unwrap();
    assert_eq!(
        pages.iter().map(|p| p.source.as_str()).collect::<Vec<_>>(),
        ["g1", "tecnoblog"]
    );
    assert_eq!(pages[0].items.as_ref().unwrap().len(), 2);
    assert_eq!(pages[1].items.as_ref().unwrap().len(), 2);
    // one portal down: only its page carries the error, the other is intact and `limit` is per feed
    let only_g1 = FakeFetch::default().ok("https://g1.globo.com/rss/g1/", G1);
    let pages = fetch_feeds(&only_g1, &feeds, 1).unwrap();
    assert_eq!(pages[0].items.as_ref().unwrap().len(), 1);
    assert!(pages[1].items.is_err() && pages[1].source == "tecnoblog");
}

#[test]
fn fetch_errors_are_short_when_nothing_answers() {
    let feeds: Vec<String> = vec!["https://g1.globo.com/rss/g1/".into()];
    assert_eq!(
        fetch_feeds(&FakeFetch::default(), &feeds, 10).unwrap_err(),
        "sem conexão com a internet"
    );
    let mut cert = FakeFetch::default();
    cert.routes.insert(
        feeds[0].clone(),
        Err("curl: (60) SSL certificate problem".into()),
    );
    assert_eq!(
        fetch_feeds(&cert, &feeds, 10).unwrap_err(),
        "rede intercepta o certificado"
    );
    let portal = FakeFetch::default().ok(&feeds[0], "<html>entre na rede</html>");
    assert_eq!(
        fetch_feeds(&portal, &feeds, 10).unwrap_err(),
        "resposta não parece um feed"
    );
    assert_eq!(
        fetch_feeds(&FakeFetch::default().status(&feeds[0], 503), &feeds, 10).unwrap_err(),
        "HTTP 503"
    );
}

#[test]
fn hackernews_entry_becomes_one_more_page_and_fails_alone() {
    let top = "https://hacker-news.firebaseio.com/v0/topstories.json";
    let story = r#"{"id":7,"title":"Show HN: x","score":42,"descendants":3,"by":"u","type":"story","url":"https://x.dev"}"#;
    let g1 = "https://g1.globo.com/rss/g1/";
    let feeds: Vec<String> = vec![g1.into(), HN_FEED.into()];
    let f = FakeFetch::default()
        .ok(g1, G1)
        .ok(top, "[7]")
        .ok("https://hacker-news.firebaseio.com/v0/item/7.json", story);
    let pages = fetch_feeds(&f, &feeds, 10).unwrap();
    assert_eq!(pages[1].source, "Hacker News");
    let items = pages[1].items.as_ref().unwrap();
    assert_eq!((items.len(), items[0].link.as_str()), (1, "https://x.dev"));
    assert!(
        items[0].title.starts_with("Show HN: x"),
        "{}",
        items[0].title
    );
    // HN down: only its page carries the error
    let pages = fetch_feeds(&FakeFetch::default().ok(g1, G1), &feeds, 10).unwrap();
    assert!(pages[0].items.is_ok() && pages[1].items.is_err() && pages[1].source == "Hacker News");
}
