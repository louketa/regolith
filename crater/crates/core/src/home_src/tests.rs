use super::testutil::FakeFetch;
use super::*;
use bot_worker::http::Probe;
use std::path::PathBuf;

fn unix(y: i64, m: i64, d: i64, h: i64) -> i64 {
    days_from_civil(y, m, d) * 86400 + h * 3600
}

#[test]
fn utc_converts_known_instants() {
    let dt = utc(unix(2026, 10, 29, 18) + 5 * 60 + 9);
    assert_eq!(
        (dt.year, dt.month, dt.day, dt.hour, dt.min, dt.sec, dt.wday),
        (2026, 10, 29, 18, 5, 9, 3)
    );
    assert_eq!(dt.date_text(), "Quinta, 29 de Outubro de 2026");
    assert_eq!(dt.time_text(), "18:05:09");
    let leap = utc(unix(2000, 2, 29, 0));
    assert_eq!((leap.month, leap.day, leap.wday), (2, 29, 1));
    assert_eq!(utc(0).wday, 3);
    assert_eq!(utc(-1).year, 1969);
}

#[test]
fn local_is_close_to_utc_and_consistent() {
    let t = now_unix();
    let (l, u) = (local(t), utc(t));
    // zones differ by at most a day in either direction
    assert!((l.year - u.year).abs() <= 1 && l.wday < 7 && (1..=12).contains(&l.month));
}

#[test]
fn month_grid_starts_on_monday_and_marks_today() {
    // October 2026 starts on a Thursday and has 31 days
    let c = month_grid(2026, 10, Some(29));
    assert_eq!(c.title, "Outubro 2026");
    assert_eq!(
        c.weeks[0],
        [None, None, None, Some(1), Some(2), Some(3), Some(4)]
    );
    assert_eq!(c.weeks.len(), 5);
    assert_eq!(c.weeks[4][3], Some(29));
    assert_eq!((c.weeks[4][5], c.weeks[4][6]), (Some(31), None));
    assert_eq!(c.today, Some(29));
    let lines = c.lines();
    assert_eq!(lines[1], "Seg Ter Qua Qui Sex Sáb Dom");
    assert_eq!(lines[2], "              1   2   3   4");
}

#[test]
fn month_grid_handles_leap_february_and_six_week_months() {
    assert_eq!(
        month_grid(2024, 2, None)
            .weeks
            .iter()
            .flatten()
            .flatten()
            .count(),
        29
    );
    assert_eq!(
        month_grid(2026, 2, None)
            .weeks
            .iter()
            .flatten()
            .flatten()
            .count(),
        28
    );
    // March 2026 starts on a Sunday and has 31 days: six rows
    assert_eq!(month_grid(2026, 3, None).weeks.len(), 6);
    assert_eq!(month_grid(2026, 3, None).weeks[0][6], Some(1));
}

#[test]
fn proc_parsers_read_real_formats() {
    assert_eq!(parse_uptime("25465.41 118114.66\n"), Some(25465));
    assert_eq!(parse_uptime("garbage"), None);
    assert_eq!(format_uptime(25465), "7h 4m");
    assert_eq!(format_uptime(90061), "1d 1h 1m");
    assert_eq!(format_uptime(59), "0m");
    assert_eq!(
        parse_loadavg("3.05 2.32 2.11 9/1172 1831405\n"),
        Some((3.05, 2.32, 2.11))
    );
    assert_eq!(parse_loadavg("1.0"), None);
}

#[test]
fn cpu_uses_the_delta_between_samples() {
    let a = parse_cpu_stat("cpu  100 0 100 700 100 0 0 0 0 0\ncpu0 1 1 1 1 1 0 0\n").unwrap();
    assert_eq!(
        a,
        CpuSample {
            idle: 800,
            total: 1000
        }
    );
    let b = parse_cpu_stat("cpu  200 0 200 750 150 0 0 0 0 0\n").unwrap();
    // delta: total 300, idle 100 -> 66.67% busy
    let p = cpu_percent(a, b).unwrap();
    assert!((p - 66.666).abs() < 0.01, "{p}");
    assert_eq!(cpu_percent(a, a), None);
    assert_eq!(parse_cpu_stat("cpu0 1 2 3\n"), None);
    assert_eq!(parse_cpu_stat("cpu  1 2\n"), None);
}

#[test]
fn meminfo_gives_memory_and_swap() {
    let t = "MemTotal:       16102600 kB\nMemFree:          462236 kB\nMemAvailable:    8051300 kB\nSwapCached:            0 kB\nSwapTotal:       2000000 kB\nSwapFree:        1500000 kB\n";
    let m = parse_meminfo(t).unwrap();
    assert_eq!(m.used_kb(), 8051300);
    assert!((m.used_percent() - 50.0).abs() < 0.01);
    assert_eq!(m.swap_used_kb(), 500000);
    assert!((m.swap_percent() - 25.0).abs() < 0.01);
    assert_eq!(format_kb(1_048_576), "1.0 GiB");
    let no_swap = parse_meminfo(&t.replace("2000000", "0").replace("1500000", "0")).unwrap();
    assert_eq!(no_swap.swap_percent(), 0.0);
    assert_eq!(parse_meminfo("MemTotal: 1 kB\n"), None);
}

#[test]
fn notes_read_the_file_and_report_missing_ones() {
    let dir: PathBuf = std::env::temp_dir().join(format!("hub-notes-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("n.md");
    std::fs::write(&f, "# oi\n- a\n").unwrap();
    let n = read_notes(&f).unwrap();
    assert_eq!(n.text, "# oi\n- a\n");
    assert_eq!(n.mtime, notes_mtime(&f));
    assert!(n.mtime.is_some());
    let e = read_notes(&dir.join("nada.md")).unwrap_err();
    assert!(e.starts_with("Arquivo de notas não encontrado"), "{e}");
    std::fs::remove_dir_all(&dir).unwrap();
}

use super::testutil::WTTR_ANSI;
use ratatui::style::{Color, Modifier, Style};

fn plain(lines: &[ratatui::text::Line<'_>]) -> Vec<String> {
    lines
        .iter()
        .map(|l| l.spans.iter().map(|s| s.content.to_string()).collect())
        .collect()
}

fn span_style(line: &ratatui::text::Line<'_>, text: &str) -> Style {
    line.spans
        .iter()
        .find(|s| s.content.contains(text))
        .map(|s| s.style)
        .unwrap_or_default()
}

#[test]
fn real_wttr_output_becomes_colored_lines_without_escapes() {
    let w = parse_weather(WTTR_ANSI).unwrap();
    let text = plain(&w.lines);
    assert_eq!(text.len(), 7);
    assert_eq!(text[0], "Previsão do tempo para: Sao Paulo");
    assert_eq!(text[2], "       .-.      Chuva moderada");
    assert_eq!(text[3], "      (   ).    +19(20) °C");
    assert_eq!(text[4], "     (___(__)   → 9 km/h");
    assert!(
        text.iter()
            .all(|l| !l.contains('\x1b') && !l.contains("[38;5") && !l.contains("[0m")),
        "{text:?}"
    );
    // the cloud is gray + bold (38;5;240;1), the temperature 38;5;190 (cube color), the arrow is only bold
    assert_eq!(
        span_style(&w.lines[2], ".-.").fg,
        Some(Color::Rgb(88, 88, 88))
    );
    assert!(
        span_style(&w.lines[2], ".-.")
            .add_modifier
            .contains(Modifier::BOLD)
    );
    assert_eq!(
        span_style(&w.lines[3], "+19").fg,
        Some(Color::Rgb(215, 255, 0))
    );
    assert!(
        !span_style(&w.lines[3], "+19")
            .add_modifier
            .contains(Modifier::BOLD)
    );
    let arrow = span_style(&w.lines[4], "→");
    assert!(arrow.fg.is_none() && arrow.add_modifier.contains(Modifier::BOLD));
    // plain text after a reset carries no color
    assert_eq!(span_style(&w.lines[2], "Chuva moderada"), Style::default());
    assert_eq!(span_style(&w.lines[5], "‚").fg, Some(Color::Rgb(0, 0, 255)));
}

#[test]
fn sgr_colors_cover_basic_bright_palette_cube_gray_and_truecolor() {
    let lines = ansi_lines(
        "\x1b[31mred\x1b[0m \x1b[92mbright\x1b[39m \x1b[38;5;9mp9\x1b[38;5;16mcube0\x1b[38;5;231mcube231\x1b[38;5;232mg0\x1b[38;5;255mg23\x1b[38;2;1;2;3mtc",
    );
    let fg = |t: &str| span_style(&lines[0], t).fg;
    assert_eq!(fg("red"), Some(Color::Red));
    assert_eq!(fg("bright"), Some(Color::LightGreen));
    assert_eq!(fg("p9"), Some(Color::LightRed));
    assert_eq!(fg("cube0"), Some(Color::Rgb(0, 0, 0)));
    assert_eq!(fg("cube231"), Some(Color::Rgb(255, 255, 255)));
    assert_eq!(fg("g0"), Some(Color::Rgb(8, 8, 8)));
    assert_eq!(fg("g23"), Some(Color::Rgb(238, 238, 238)));
    assert_eq!(fg("tc"), Some(Color::Rgb(1, 2, 3)));
    // after 39 the color is back to default (bold stays), and a reset clears bold too
    let lines = ansi_lines("\x1b[1;33mA\x1b[39mB\x1b[0mC");
    assert_eq!(
        (lines[0].spans[0].style.fg, lines[0].spans[1].style.fg),
        (Some(Color::Yellow), None)
    );
    assert!(
        lines[0].spans[1]
            .style
            .add_modifier
            .contains(Modifier::BOLD)
    );
    assert_eq!(lines[0].spans[2].style, Style::default());
}

#[test]
fn unknown_sequences_and_control_characters_never_leak_or_panic() {
    let lines = ansi_lines(
        "a\x1b[2Jb\x1b[?25lc\x1b]0;title\x07d\x1b[38;5mx\x1b[38;5;999my\x1b[99;100mz\x1b[mw\x1b[1;31\x07\r\x00e\tf\x1b",
    );
    let text = plain(&lines).concat();
    for bad in ['\x1b', '\x07', '\r', '\0'] {
        assert!(!text.contains(bad), "{text:?}");
    }
    assert!(
        text.starts_with("abcdxyzw") && !text.contains("title") && text.contains("e f"),
        "{text:?}"
    );
    assert!(ansi_lines("").is_empty());
    assert_eq!(plain(&ansi_lines("one\ntwo\n")), vec!["one", "two"]);
    assert!(plain(&ansi_lines("\x1b[31m\x1b[0m")).is_empty());
}

#[test]
fn weather_fetch_asks_for_text_as_curl_and_maps_errors() {
    assert_eq!(
        weather_url("Sao Paulo"),
        "https://wttr.in/Sao%20Paulo?0&lang=pt&m"
    );
    assert_eq!(weather_url("São"), "https://wttr.in/S%C3%A3o?0&lang=pt&m");
    let f = FakeFetch::default().ok(&weather_url("Sao Paulo"), WTTR_ANSI);
    assert_eq!(fetch_weather(&f, "Sao Paulo").unwrap().lines.len(), 7);
    let calls = f.calls.lock().unwrap();
    assert!(
        calls[0]
            .2
            .iter()
            .any(|(n, v)| n == "User-Agent" && v.starts_with("curl/")),
        "{:?}",
        calls[0].2
    );
    drop(calls);
    assert_eq!(
        fetch_weather(&FakeFetch::default(), "Sao Paulo").unwrap_err(),
        "sem conexão com a internet"
    );
    let mut bad = FakeFetch::default();
    bad.routes
        .insert(weather_url("X"), Ok((503, String::new())));
    assert_eq!(fetch_weather(&bad, "X").unwrap_err(), "HTTP 503");
    for body in ["<!DOCTYPE html><html></html>", "", "   \n"] {
        let page = FakeFetch::default().ok(&weather_url("X"), body);
        assert_eq!(
            fetch_weather(&page, "X").unwrap_err(),
            "resposta do clima inválida",
            "{body:?}"
        );
    }
    let unknown = FakeFetch::default().ok(
        &weather_url("X"),
        "ERROR: Unknown location; please try ~Cidade\n",
    );
    assert_eq!(
        fetch_weather(&unknown, "X").unwrap_err(),
        "clima: Unknown location; please try ~Cidade"
    );
}

#[test]
fn network_errors_are_short_portuguese() {
    assert_eq!(
        friendly_net_error(
            "curl: (60) SSL certificate problem: self-signed certificate in certificate chain"
        ),
        "rede intercepta o certificado"
    );
    assert_eq!(
        friendly_net_error("curl: (35) schannel: bad certificate"),
        "rede intercepta o certificado"
    );
    assert_eq!(
        friendly_net_error("curl: (6) Could not resolve host: x"),
        "sem conexão com a internet"
    );
    assert_eq!(
        friendly_net_error("curl: (28) Operation timed out"),
        "tempo esgotado"
    );
    assert_eq!(friendly_net_error("algo"), "algo");
    assert!(friendly_net_error(&"x".repeat(200)).chars().count() <= 81);
}

#[test]
fn story_parser_handles_links_text_posts_and_dead_items() {
    let s = parse_story(r#"{"by":"dhouston","descendants":71,"id":8863,"kids":[9224],"score":104,"time":1175714200,"title":"My YC app","type":"story","url":"http://www.getdropbox.com/u/2/screencast.html"}"#).unwrap();
    assert_eq!(
        (s.id, s.score, s.comments, s.by.as_str()),
        (8863, 104, 71, "dhouston")
    );
    assert_eq!(s.link(), "http://www.getdropbox.com/u/2/screencast.html");
    let ask = parse_story(
        r#"{"by":"a","id":5,"score":3,"title":"Ask HN: x","type":"story","text":"hi"}"#,
    )
    .unwrap();
    assert_eq!(ask.link(), "https://news.ycombinator.com/item?id=5");
    assert_eq!(
        parse_story(r#"{"id":1,"deleted":true,"type":"story"}"#),
        None
    );
    assert_eq!(parse_story(r#"{"id":1,"dead":true,"title":"t"}"#), None);
    assert_eq!(parse_story("null"), None);
    assert_eq!(parse_top_ids("[3,1,2]").unwrap(), vec![3, 1, 2]);
    assert!(parse_top_ids("{}").is_err());
}

fn item(id: u64) -> String {
    format!(r#"{{"id":{id},"title":"t{id}","score":{id},"by":"u","type":"story"}}"#)
}

const TOP: &str = "https://hacker-news.firebaseio.com/v0/topstories.json";
fn item_url(id: u64) -> String {
    format!("https://hacker-news.firebaseio.com/v0/item/{id}.json")
}

#[test]
fn hn_keeps_order_limits_and_turns_failures_into_empty_slots() {
    let mut f = FakeFetch::default().ok(TOP, "[10,20,30,40,50,60,70]");
    for id in [10, 20, 40, 50, 60] {
        f = f.ok(&item_url(id), &item(id));
    }
    // 30 is dead, 40 fails the request, 70 is beyond the limit
    f.routes
        .insert(item_url(30), Ok((200, r#"{"id":30,"dead":true}"#.into())));
    f.routes
        .insert(item_url(40), Err("curl: (28) Operation timed out".into()));
    let r = fetch_hn(&f, 6, 3).unwrap();
    let ids: Vec<Option<u64>> = r.iter().map(|s| s.as_ref().map(|s| s.id)).collect();
    assert_eq!(
        ids,
        vec![Some(10), Some(20), None, None, Some(50), Some(60)]
    );
    assert!(!f.urls().contains(&item_url(70)));
}

#[test]
fn hn_fetches_100_items_in_parallel_in_order() {
    let ids: Vec<u64> = (1..=150).collect();
    let mut f = FakeFetch::default().ok(TOP, &serde_json::to_string(&ids).unwrap());
    for id in &ids {
        f = f.ok(&item_url(*id), &item(*id));
    }
    let r = fetch_hn(&f, HN_LIMIT, HN_PARALLEL).unwrap();
    assert_eq!(r.len(), 100);
    assert!(
        r.iter()
            .enumerate()
            .all(|(i, s)| s.as_ref().map(|s| s.id) == Some(i as u64 + 1))
    );
    assert_eq!(f.urls().len(), 101);
}

#[test]
fn hn_list_failure_is_an_error_and_empty_list_is_fine() {
    assert_eq!(
        fetch_hn(&FakeFetch::default(), 100, 10).unwrap_err(),
        "sem conexão com a internet"
    );
    assert!(
        fetch_hn(&FakeFetch::default().ok(TOP, "[]"), 100, 10)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn url_check_reports_up_down_and_friendly_errors() {
    let up = FakeFetch {
        probe: Some(Ok(Probe {
            status: 200,
            ms: 42,
        })),
        ..Default::default()
    };
    assert_eq!(
        check_url(&up, "https://x", 5),
        UrlState::Up {
            status: 200,
            ms: 42
        }
    );
    assert_eq!(check_url(&up, "https://x", 5).text(), "no ar (42 ms)");
    let auth = FakeFetch {
        probe: Some(Ok(Probe { status: 401, ms: 1 })),
        ..Default::default()
    };
    assert!(matches!(
        check_url(&auth, "https://x", 5),
        UrlState::Up { .. }
    ));
    let bad = FakeFetch {
        probe: Some(Ok(Probe { status: 502, ms: 1 })),
        ..Default::default()
    };
    assert_eq!(
        check_url(&bad, "https://x", 5),
        UrlState::Down("HTTP 502".into())
    );
    let cert = FakeFetch {
        probe: Some(Err("curl: (60) SSL certificate problem".into())),
        ..Default::default()
    };
    assert_eq!(
        check_url(&cert, "https://x", 5).text(),
        "fora do ar (rede intercepta o certificado)"
    );
}

#[test]
fn command_output_returns_trimmed_stdout_and_classifies_failures() {
    assert_eq!(
        command_output("sh", &["-c", "echo '  tok123  '"], Duration::from_secs(5)).unwrap(),
        "tok123"
    );
    assert_eq!(
        command_output("sh", &["-c", "echo secret; exit 3"], Duration::from_secs(5)),
        Err(CommandError::Failed)
    );
    assert_eq!(
        command_output("sh", &["-c", "true"], Duration::from_secs(5)),
        Err(CommandError::Failed),
        "empty output is no token"
    );
    assert_eq!(
        // absolute path: no PATH lookup, so an unreadable PATH entry (WSL's /mnt/c) cannot turn NotFound into PermissionDenied
        command_output(
            "/nonexistent/hub-no-such-binary",
            &[],
            Duration::from_secs(1)
        ),
        Err(CommandError::Missing)
    );
    let started = Instant::now();
    assert_eq!(
        command_output("sh", &["-c", "sleep 5"], Duration::from_millis(200)),
        Err(CommandError::TimedOut)
    );
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[test]
fn net_error_scrubs_secrets_before_shortening() {
    let e = anyhow::anyhow!("curl: (22) bad request with Bearer TOPSECRETTOKEN in it");
    let msg = net_error(&e, &["TOPSECRETTOKEN"]);
    assert!(
        !msg.contains("TOPSECRETTOKEN") && msg.contains("***"),
        "{msg}"
    );
}

#[test]
fn urlcheck_keeps_order_and_reports_each_state() {
    let up = FakeFetch {
        probe: Some(Ok(Probe { status: 200, ms: 5 })),
        ..Default::default()
    };
    let r = fetch_urlcheck(&up, &["https://a".to_string(), "https://b".to_string()], 5);
    assert_eq!(
        r.iter().map(|(u, _)| u.as_str()).collect::<Vec<_>>(),
        ["https://a", "https://b"]
    );
    assert!(
        r.iter()
            .all(|(_, s)| *s == UrlState::Up { status: 200, ms: 5 })
    );
    assert!(fetch_urlcheck(&up, &[], 5).is_empty());
}

#[test]
fn weather_summary_reads_temperature_and_condition() {
    let text =
        "Previsão do tempo: Sao Paulo\n\n      .-.      Chuva fraca\n     (   ).    +22(23) °C\n";
    assert_eq!(
        parse_weather(text).unwrap().summary().as_deref(),
        Some("22° chuva fraca")
    );
    assert_eq!(parse_weather("sem nada").unwrap().summary(), None);
}
