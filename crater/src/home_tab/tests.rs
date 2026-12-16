use super::*;
use crate::home_src::Story;
use anyhow::anyhow;
use bot_worker::http::{Probe, Reply};
use ratatui::crossterm::event::{KeyCode, KeyEvent};

// default layout flat ids: page 1 = 0 calendar, 1 weather, 2 github, 3 feed, 4 github, 5 hacker news, 6 azdo,
// 7 ipinfo, 8 system; page 2 = 9 urlcheck, 10 resources, 11 notes
const WEATHER: usize = 1;
const HN: usize = 5;
const SYSTEM: usize = 8;
const RES: usize = 10;
const NOTES: usize = 11;
const GH1: usize = 2;
const FEED: usize = 3;
const GH2: usize = 4;
const AZ: usize = 6;
const IP: usize = 7;
const URL: usize = 9;

fn tab() -> HomeTab {
    HomeTab::new(Config::two_pages(), None)
}

fn key(c: KeyCode) -> KeyEvent {
    KeyEvent::from(c)
}

fn story(id: u64) -> Option<Story> {
    Some(Story {
        id,
        title: format!("t{id}"),
        score: 1,
        by: "u".into(),
        comments: 2,
        url: id.is_multiple_of(2).then(|| format!("https://x.io/{id}")),
    })
}

fn weather() -> Weather {
    Weather {
        lines: home_src::ansi_lines("\x1b[38;5;240;1m .-. \x1b[0m Sol\n"),
    }
}

#[test]
fn new_tab_has_calendar_ready_and_the_rest_loading() {
    let t = tab();
    assert_eq!(t.panels[0].state, State::Ready(Data::Calendar));
    assert!(t.panels[1..].iter().all(|p| p.state == State::Loading));
    assert!(t.loading());
    assert_eq!((t.page, t.focus, t.page_name()), (0, 0, "home"));
    assert_eq!(t.visible().len(), 9);
}

#[test]
fn first_tick_asks_for_everything_once_and_calendar_never() {
    let mut t = tab();
    let now = Instant::now();
    let cmds = t.tick(now, true);
    assert!(cmds.contains(&Cmd::Weather {
        id: WEATHER,
        city: "Sao Paulo".into()
    }));
    assert!(cmds.contains(&Cmd::HackerNews { id: HN }));
    assert!(cmds.contains(&Cmd::System { id: SYSTEM }));
    assert!(cmds.contains(&Cmd::Site {
        id: SYSTEM,
        url: "https://example.com".into()
    }));
    assert!(cmds.contains(&Cmd::Resources {
        id: RES,
        prev: None
    }));
    assert!(matches!(
        cmds.iter().find(|c| matches!(c, Cmd::Notes { .. })),
        Some(Cmd::Notes {
            id: NOTES,
            seen: None,
            ..
        })
    ));
    assert_eq!(cmds.len(), 12, "{cmds:?}");
    // everything is in flight now
    assert!(t.tick(now + Duration::from_secs(5000), true).is_empty());
}

#[test]
fn refresh_follows_the_panel_interval_on_screen_and_a_slow_one_off_screen() {
    let mut t = tab();
    let t0 = Instant::now();
    t.tick(t0, true);
    t.apply(Msg::System(
        SYSTEM,
        Ok(SysData {
            uptime: Some(1),
            load: None,
        }),
    ));
    t.apply(Msg::Site(SYSTEM, UrlState::Down("x".into())));
    t.apply(Msg::Resources(
        RES,
        Ok(ResData {
            cpu_percent: None,
            sample: None,
            mem: None,
        }),
    ));
    // system refreshes every second on screen; resources (page 2, off screen) wait for the idle interval
    let cmds = t.tick(t0 + Duration::from_secs(2), true);
    assert_eq!(cmds, vec![Cmd::System { id: SYSTEM }]);
    t.apply(Msg::System(
        SYSTEM,
        Ok(SysData {
            uptime: Some(2),
            load: None,
        }),
    ));
    assert!(
        t.tick(t0 + Duration::from_secs(30), true)
            .iter()
            .all(|c| matches!(c, Cmd::System { .. }))
    );
    let cmds = t.tick(t0 + Duration::from_secs(61), true);
    assert!(
        cmds.contains(&Cmd::Resources {
            id: RES,
            prev: None
        }) && cmds.contains(&Cmd::Site {
            id: SYSTEM,
            url: "https://example.com".into()
        }),
        "{cmds:?}"
    );
    // away from the tab, even the system panel is slow
    let mut t = tab();
    t.tick(t0, false);
    t.apply(Msg::System(
        SYSTEM,
        Ok(SysData {
            uptime: Some(1),
            load: None,
        }),
    ));
    assert!(t.tick(t0 + Duration::from_secs(10), false).is_empty());
    assert!(
        t.tick(t0 + Duration::from_secs(61), false)
            .contains(&Cmd::System { id: SYSTEM })
    );
}

#[test]
fn apply_stores_data_errors_and_clears_in_flight() {
    let mut t = tab();
    t.tick(Instant::now(), true);
    assert!(t.panels[WEATHER].in_flight);
    t.apply(Msg::Weather(WEATHER, Ok(weather())));
    assert!(!t.panels[WEATHER].in_flight);
    assert_eq!(
        t.panels[WEATHER].state,
        State::Ready(Data::Weather(weather()))
    );
    t.apply(Msg::HackerNews(
        HN,
        Err("rede intercepta o certificado".into()),
    ));
    assert_eq!(
        t.panels[HN].state,
        State::Error("rede intercepta o certificado".into())
    );
    assert!(t.loading(), "the panels of the next pass are still waiting");
    // an error does not stop the next refresh
    assert!(
        t.tick(Instant::now() + Duration::from_secs(901), true)
            .contains(&Cmd::HackerNews { id: HN })
    );
}

#[test]
fn cpu_sample_is_carried_to_the_next_resources_command() {
    let mut t = tab();
    let sample = CpuSample { idle: 5, total: 10 };
    t.apply(Msg::Resources(
        RES,
        Ok(ResData {
            cpu_percent: None,
            sample: Some(sample),
            mem: None,
        }),
    ));
    t.panels[RES].in_flight = false;
    let cmds = t.tick(Instant::now() + Duration::from_secs(120), false);
    assert!(cmds.contains(&Cmd::Resources {
        id: RES,
        prev: Some(sample)
    }));
}

#[test]
fn notes_reload_only_when_the_mtime_changes() {
    let dir = std::env::temp_dir().join(format!("hub-hometab-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("n.md");
    std::fs::write(&file, "um\ndois\n").unwrap();
    let fetch = Fake;
    let first = exec(
        &fetch,
        Cmd::Notes {
            id: NOTES,
            path: file.clone(),
            seen: None,
        },
    );
    let mut t = tab();
    t.apply(first);
    let State::Ready(Data::Notes(n)) = &t.panels[NOTES].state else {
        panic!("{:?}", t.panels[NOTES].state)
    };
    assert_eq!(n.text, "um\ndois\n");
    let seen = t.panels[NOTES].notes_seen;
    assert!(seen.is_some());
    // same mtime: unchanged, the state is kept
    t.apply(exec(
        &fetch,
        Cmd::Notes {
            id: NOTES,
            path: file.clone(),
            seen,
        },
    ));
    assert!(
        matches!(&t.panels[NOTES].state, State::Ready(Data::Notes(n)) if n.text == "um\ndois\n")
    );
    // file replaced and mtime moved: read again
    std::fs::write(&file, "novo\n").unwrap();
    let f = std::fs::File::options().write(true).open(&file).unwrap();
    f.set_modified(SystemTime::now() + Duration::from_secs(10))
        .unwrap();
    t.apply(exec(
        &fetch,
        Cmd::Notes {
            id: NOTES,
            path: file.clone(),
            seen,
        },
    ));
    assert!(matches!(&t.panels[NOTES].state, State::Ready(Data::Notes(n)) if n.text == "novo\n"));
    // missing file: short error
    t.apply(exec(
        &fetch,
        Cmd::Notes {
            id: NOTES,
            path: dir.join("x"),
            seen: None,
        },
    ));
    assert!(
        matches!(&t.panels[NOTES].state, State::Error(e) if e.starts_with("Arquivo de notas não encontrado"))
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[derive(Default)]
struct Fake;

impl Fetch for Fake {
    fn get(&self, url: &str, _: &[(String, String)], _: u64) -> anyhow::Result<Reply> {
        if url.contains("wttr.in") {
            return Ok(Reply {
                status: 200,
                body: crate::home_src::testutil::WTTR_ANSI.into(),
            });
        }
        Err(anyhow!("curl: (60) SSL certificate problem"))
    }

    fn post(&self, _: &str, _: &[(String, String)], _: &str, _: u64) -> anyhow::Result<Reply> {
        Err(anyhow!("curl: (6) Could not resolve host"))
    }

    fn probe(&self, _: &str, _: u64) -> anyhow::Result<Probe> {
        Ok(Probe { status: 200, ms: 7 })
    }
}

#[test]
fn exec_runs_each_command_against_the_fetcher() {
    let f = Fake;
    assert!(
        matches!(exec(&f, Cmd::Weather { id: 1, city: "Sao Paulo".into() }), Msg::Weather(1, Ok(w)) if w.lines.len() == 7)
    );
    assert!(
        matches!(exec(&f, Cmd::HackerNews { id: 2 }), Msg::HackerNews(2, Err(e)) if e == "rede intercepta o certificado")
    );
    assert!(matches!(
        exec(
            &f,
            Cmd::Site {
                id: 3,
                url: "https://x".into()
            }
        ),
        Msg::Site(3, UrlState::Up { status: 200, ms: 7 })
    ));
    assert!(matches!(
        exec(&f, Cmd::System { id: 3 }),
        Msg::System(3, Ok(_))
    ));
    // the first resources sample has no delta yet; the second has
    let Msg::Resources(_, Ok(first)) = exec(&f, Cmd::Resources { id: 4, prev: None }) else {
        panic!("resources")
    };
    assert!(first.cpu_percent.is_none() && first.mem.is_some());
    let Msg::Resources(_, Ok(second)) = exec(
        &f,
        Cmd::Resources {
            id: 4,
            prev: Some(CpuSample { idle: 0, total: 0 }),
        },
    ) else {
        panic!("resources")
    };
    assert!(second.cpu_percent.is_some());
}

#[test]
fn keys_cycle_focus_pick_by_number_and_switch_pages() {
    let mut t = tab();
    t.on_key(key(KeyCode::Tab));
    assert_eq!(t.focus, 1);
    t.on_key(key(KeyCode::BackTab));
    t.on_key(key(KeyCode::BackTab));
    assert_eq!(t.focus, 8, "wraps backwards over the 9 panels of page 1");
    t.on_key(key(KeyCode::Char('6')));
    assert_eq!(t.focus, 5);
    t.on_key(key(KeyCode::Char('n')));
    assert_eq!((t.page, t.focus, t.page_name()), (1, 0, "ops"));
    assert_eq!(t.visible().len(), 3);
    t.on_key(key(KeyCode::Char('9')));
    assert_eq!(t.focus, 0, "a number past the last panel is ignored");
    t.on_key(key(KeyCode::Char('n')));
    assert_eq!(t.page, 0);
}

#[test]
fn hacker_news_selection_scrolls_clamps_and_opens_the_link() {
    let mut t = tab();
    t.apply(Msg::HackerNews(HN, Ok(vec![story(1), None, story(2)])));
    t.on_key(key(KeyCode::Char('6')));
    assert_eq!(
        t.on_key(key(KeyCode::Enter)),
        Some("https://news.ycombinator.com/item?id=1".into())
    );
    t.on_key(key(KeyCode::Char('j')));
    assert_eq!(
        t.on_key(key(KeyCode::Char('o'))),
        None,
        "an empty slot has no link"
    );
    t.on_key(key(KeyCode::Down));
    assert_eq!(t.on_key(key(KeyCode::Enter)), Some("https://x.io/2".into()));
    t.on_key(key(KeyCode::Char('j')));
    assert_eq!(t.panels[HN].scroll, 2, "clamped at the last story");
    t.on_key(key(KeyCode::PageUp));
    assert_eq!(t.panels[HN].scroll, 0);
    t.on_key(key(KeyCode::End));
    assert_eq!(t.panels[HN].scroll, 2);
    t.on_key(key(KeyCode::Home));
    assert_eq!(t.panels[HN].scroll, 0);
    // another panel: Enter opens nothing
    t.on_key(key(KeyCode::Char('1')));
    assert_eq!(t.on_key(key(KeyCode::Enter)), None);
}

#[test]
fn a_shrinking_list_pulls_the_selection_back() {
    let mut t = tab();
    t.apply(Msg::HackerNews(HN, Ok((1..=5).map(story).collect())));
    t.panels[HN].scroll = 4;
    t.apply(Msg::HackerNews(HN, Ok(vec![story(1), story(2)])));
    assert_eq!(t.panels[HN].scroll, 1);
}

#[test]
fn a_panel_in_error_retries_in_30s_not_after_its_normal_refresh() {
    let mut t = tab();
    let t0 = Instant::now();
    t.tick(t0, true);
    t.apply(Msg::Weather(
        WEATHER,
        Err("sem conexão com a internet".into()),
    ));
    t.apply(Msg::HackerNews(HN, Ok(vec![])));
    assert!(
        !t.tick(t0 + Duration::from_secs(10), true)
            .contains(&Cmd::Weather {
                id: WEATHER,
                city: "Sao Paulo".into()
            })
    );
    let cmds = t.tick(t0 + Duration::from_secs(31), true);
    assert!(
        cmds.contains(&Cmd::Weather {
            id: WEATHER,
            city: "Sao Paulo".into()
        }),
        "{cmds:?}"
    );
    // a healthy panel keeps its 900 s refresh
    assert!(!cmds.contains(&Cmd::HackerNews { id: HN }));
}

use crate::home_src::azdo::{AzColor, AzData, AzPart, AzRow};
use crate::home_src::feed::FeedItem;
use crate::home_src::github::{PullRequest, RepoBody, RepoReport};
use crate::home_src::ipinfo::{IpDetails, IpState, Trace};
use crate::home_src::testutil::FakeFetch;

fn pr(n: u64) -> PullRequest {
    PullRequest {
        number: n,
        title: format!("pr {n}"),
        author: "ana".into(),
        url: format!("https://github.com/a/one/pull/{n}"),
    }
}

fn report(name: &str, reviews: &[u64], mine: &[u64]) -> RepoReport {
    RepoReport {
        name: name.into(),
        url: format!("https://github.com/{name}"),
        body: Ok(RepoBody {
            stars: 7,
            open_prs: 3,
            prs_capped: false,
            open_issues: 2,
            review_requests: reviews.iter().map(|n| pr(*n)).collect(),
            my_prs: mine.iter().map(|n| pr(*n)).collect(),
        }),
    }
}

fn github_tab() -> HomeTab {
    let mut t = tab();
    t.apply(Msg::Github(
        GH1,
        Ok(vec![
            report("a/one", &[11], &[12, 13]),
            report("a/two", &[], &[]),
            report("a/three", &[], &[]),
        ]),
    ));
    t.on_key(key(KeyCode::Char('3'))); // the first GitHub panel
    t
}

fn az_data() -> AzData {
    let part = |t: &str| AzPart {
        text: t.into(),
        color: Some(AzColor::Red),
        bold: false,
    };
    AzData {
        header: "org / proj · 2 itens abertos".into(),
        rows: vec![
            AzRow {
                parts: vec![part("#1")],
                url: "https://dev.azure.com/org/proj/_workitems/edit/1".into(),
            },
            AzRow {
                parts: vec![part("#2")],
                url: "https://dev.azure.com/org/proj/_workitems/edit/2".into(),
            },
        ],
    }
}

#[test]
fn first_tick_wires_the_new_panels_with_their_config() {
    let mut t = tab();
    let cmds = t.tick(Instant::now(), true);
    let Some(Cmd::Github { user, repos, .. }) = cmds
        .iter()
        .find(|c| matches!(c, Cmd::Github { id: GH1, .. }))
    else {
        panic!("{cmds:?}")
    };
    assert_eq!(
        (user.as_str(), repos.len(), repos[0].as_str()),
        ("octocat", 3, "oxid-moon/regolith")
    );
    assert!(
        cmds.iter().any(
            |c| matches!(c, Cmd::Github { id: GH2, repos, .. } if repos[0] == "neovim/neovim")
        )
    );
    assert!(cmds.contains(&Cmd::AzDo {
        id: AZ,
        org: "minha-org".into(),
        project: "meu-projeto".into()
    }));
    assert!(
        matches!(cmds.iter().find(|c| matches!(c, Cmd::Feed { id: FEED, .. })), Some(Cmd::Feed { feeds, limit: 100, .. }) if feeds.len() == 3)
    );
    assert!(cmds.contains(&Cmd::IpTrace { id: IP }));
    // the URL check lives on page 2 (off screen): it still asks once, then waits
    assert!(
        matches!(cmds.iter().find(|c| matches!(c, Cmd::UrlCheck { .. })), Some(Cmd::UrlCheck { id: URL, urls, timeout: 5 }) if urls.len() == 3)
    );
    assert!(t.panels[GH1].in_flight && t.panels[AZ].in_flight && t.panels[IP].in_flight);
}

#[test]
fn new_panels_follow_their_refresh_and_retry_errors_in_30s() {
    let mut t = tab();
    let t0 = Instant::now();
    t.tick(t0, true);
    t.apply(Msg::Github(GH1, Ok(vec![report("a/one", &[], &[])])));
    t.apply(Msg::AzDo(
        AZ,
        Err("sem login no az (rode: az login)".into()),
    ));
    t.apply(Msg::IpTrace(IP, None));
    let has = |cmds: &[Cmd], f: fn(&Cmd) -> bool| cmds.iter().any(f);
    let cmds = t.tick(t0 + Duration::from_secs(4), true);
    assert!(
        has(&cmds, |c| matches!(c, Cmd::IpTrace { .. })),
        "ip checks every 3 s on screen: {cmds:?}"
    );
    assert!(!has(&cmds, |c| matches!(
        c,
        Cmd::Github { .. } | Cmd::AzDo { .. }
    )));
    let cmds = t.tick(t0 + Duration::from_secs(31), true);
    assert!(
        has(&cmds, |c| matches!(c, Cmd::AzDo { .. })),
        "an error retries after 30 s, not 120 s"
    );
    assert!(
        !has(&cmds, |c| matches!(c, Cmd::Github { id: GH1, .. })),
        "a healthy github keeps its 300 s"
    );
    let cmds = t.tick(t0 + Duration::from_secs(301), true);
    assert!(has(&cmds, |c| matches!(c, Cmd::Github { id: GH1, .. })));
}

#[test]
fn off_screen_new_panels_use_the_idle_pace() {
    let mut t = tab();
    let t0 = Instant::now();
    t.tick(t0, false);
    t.apply(Msg::IpTrace(IP, None));
    assert!(
        !t.tick(t0 + Duration::from_secs(10), false)
            .iter()
            .any(|c| matches!(c, Cmd::IpTrace { .. }))
    );
    assert!(
        t.tick(t0 + Duration::from_secs(61), false)
            .iter()
            .any(|c| matches!(c, Cmd::IpTrace { .. }))
    );
}

#[test]
fn github_keys_switch_repo_and_open_pages_without_touching_the_page_key() {
    let mut t = github_tab();
    assert_eq!(
        t.on_key(key(KeyCode::Char('o'))),
        Some("https://github.com/a/one".into())
    );
    assert_eq!(
        t.on_key(key(KeyCode::Char('P'))),
        Some("https://github.com/a/one/pulls".into())
    );
    assert_eq!(
        t.on_key(key(KeyCode::Char('I'))),
        Some("https://github.com/a/one/issues".into())
    );
    t.on_key(key(KeyCode::Char('l')));
    assert_eq!(t.panels[GH1].repo, 1);
    assert_eq!(
        t.on_key(key(KeyCode::Char('I'))),
        Some("https://github.com/a/two/issues".into())
    );
    t.on_key(key(KeyCode::Right));
    t.on_key(key(KeyCode::Char('l')));
    assert_eq!(t.panels[GH1].repo, 0, "wraps after the last repo");
    t.on_key(key(KeyCode::Char('h')));
    assert_eq!(t.panels[GH1].repo, 2, "and before the first");
    t.on_key(key(KeyCode::Left));
    assert_eq!(t.panels[GH1].repo, 1);
    // `p` is still the page key
    t.on_key(key(KeyCode::Char('n')));
    assert_eq!((t.page, t.panels[GH1].repo), (1, 1));
}

#[test]
fn github_enter_opens_the_selected_pr_in_review_then_mine_order() {
    let mut t = github_tab();
    assert_eq!(
        t.on_key(key(KeyCode::Enter)),
        Some("https://github.com/a/one/pull/11".into())
    );
    t.on_key(key(KeyCode::Char('j')));
    assert_eq!(
        t.on_key(key(KeyCode::Enter)),
        Some("https://github.com/a/one/pull/12".into())
    );
    t.on_key(key(KeyCode::Char('j')));
    t.on_key(key(KeyCode::Char('j')));
    assert_eq!(t.panels[GH1].scroll, 2, "clamped at the last PR");
    assert_eq!(
        t.on_key(key(KeyCode::Enter)),
        Some("https://github.com/a/one/pull/13".into())
    );
    // a repo without PRs: Enter falls back to the repo page; switching repos resets the selection
    t.on_key(key(KeyCode::Char('l')));
    assert_eq!(t.panels[GH1].scroll, 0);
    assert_eq!(
        t.on_key(key(KeyCode::Enter)),
        Some("https://github.com/a/two".into())
    );
}

#[test]
fn h_l_o_p_i_do_nothing_special_off_github_panels() {
    let mut t = tab();
    t.apply(Msg::HackerNews(HN, Ok(vec![story(1)])));
    t.on_key(key(KeyCode::Char('6')));
    for c in ['h', 'l', 'P', 'I'] {
        assert_eq!(t.on_key(key(KeyCode::Char(c))), None);
    }
    assert_eq!((t.page, t.focus), (0, 5));
    assert_eq!(
        t.on_key(key(KeyCode::Char('o'))),
        Some("https://news.ycombinator.com/item?id=1".into())
    );
}

#[test]
fn a_failed_repo_has_no_links_and_a_github_error_has_none_either() {
    let mut t = tab();
    let mut broken = report("a/one", &[], &[]);
    broken.body = Err("repositório não encontrado (ou sem acesso)".into());
    t.apply(Msg::Github(GH1, Ok(vec![broken])));
    t.on_key(key(KeyCode::Char('3')));
    assert_eq!(
        t.on_key(key(KeyCode::Char('P'))),
        Some("https://github.com/a/one/pulls".into())
    );
    t.apply(Msg::Github(
        GH1,
        Err("sem login no gh (rode: gh auth login)".into()),
    ));
    assert_eq!(t.on_key(key(KeyCode::Char('P'))), None);
    assert_eq!(t.on_key(key(KeyCode::Enter)), None);
}

#[test]
fn azure_feed_and_urlcheck_select_and_open() {
    let mut t = tab();
    t.apply(Msg::AzDo(AZ, Ok(az_data())));
    t.apply(Msg::Feed(
        FEED,
        Ok(vec![
            crate::home_src::feed::FeedPage {
                source: "g1".into(),
                items: Ok(vec![
                    FeedItem {
                        source: "g1".into(),
                        title: "a".into(),
                        link: "https://g1/a".into(),
                    },
                    FeedItem {
                        source: "g1".into(),
                        title: "b".into(),
                        link: String::new(),
                    },
                ]),
            },
            crate::home_src::feed::FeedPage {
                source: "blog".into(),
                items: Ok(vec![FeedItem {
                    source: "blog".into(),
                    title: "c".into(),
                    link: "https://blog/c".into(),
                }]),
            },
        ]),
    ));
    t.on_key(key(KeyCode::Char('7'))); // azdo
    t.on_key(key(KeyCode::Down));
    assert_eq!(
        t.on_key(key(KeyCode::Enter)),
        Some("https://dev.azure.com/org/proj/_workitems/edit/2".into())
    );
    t.on_key(key(KeyCode::Home));
    assert_eq!(
        t.on_key(key(KeyCode::Char('o'))),
        Some("https://dev.azure.com/org/proj/_workitems/edit/1".into())
    );
    t.on_key(key(KeyCode::Char('4'))); // feed
    assert_eq!(t.on_key(key(KeyCode::Enter)), Some("https://g1/a".into()));
    // h/l and the arrows page between portals, wrap around, and Enter opens the item of the page on screen
    t.on_key(key(KeyCode::Char('l')));
    assert_eq!(t.on_key(key(KeyCode::Enter)), Some("https://blog/c".into()));
    t.on_key(key(KeyCode::Right));
    assert_eq!(t.on_key(key(KeyCode::Enter)), Some("https://g1/a".into()));
    t.on_key(key(KeyCode::Left));
    assert_eq!(t.on_key(key(KeyCode::Enter)), Some("https://blog/c".into()));
    t.on_key(key(KeyCode::Char('h')));
    t.on_key(key(KeyCode::Char('j')));
    assert_eq!(
        t.on_key(key(KeyCode::Enter)),
        None,
        "an item without link opens nothing"
    );
    t.on_key(key(KeyCode::Char('n')));
    t.apply(Msg::UrlCheck(
        URL,
        vec![
            (
                "https://github.com".into(),
                UrlState::Up { status: 200, ms: 9 },
            ),
            (
                "https://x.io".into(),
                UrlState::Down("tempo esgotado".into()),
            ),
        ],
    ));
    t.on_key(key(KeyCode::Char('1')));
    t.on_key(key(KeyCode::Char('j')));
    assert_eq!(t.on_key(key(KeyCode::Enter)), Some("https://x.io".into()));
}

#[test]
fn selection_is_clamped_when_a_refresh_shrinks_the_list() {
    let mut t = tab();
    t.apply(Msg::AzDo(AZ, Ok(az_data())));
    t.panels[AZ].scroll = 1;
    let mut small = az_data();
    small.rows.truncate(1);
    t.apply(Msg::AzDo(AZ, Ok(small)));
    assert_eq!(t.panels[AZ].scroll, 0);
    t.panels[GH1].repo = 2;
    t.apply(Msg::Github(GH1, Ok(vec![report("a/one", &[], &[])])));
    assert_eq!(t.panels[GH1].repo, 0);
}

fn trace(ip: &str) -> Option<Trace> {
    Some(Trace {
        ip: ip.into(),
        country: Some("BR".into()),
    })
}

fn details() -> IpDetails {
    IpDetails {
        city: Some("São Paulo".into()),
        ..Default::default()
    }
}

fn ip_of(t: &HomeTab) -> &IpState {
    &t.panels[IP].ip_state
}

#[test]
fn ip_trace_shows_the_ip_at_once_then_asks_for_details_only_once() {
    let mut t = tab();
    let now = Instant::now();
    let cmd = t.apply_at(Msg::IpTrace(IP, trace("1.2.3.4")), "10:00:00", now);
    assert_eq!(
        cmd,
        Some(Cmd::IpLookup {
            id: IP,
            ip: "1.2.3.4".into()
        })
    );
    assert!(
        matches!(&t.panels[IP].state, State::Ready(Data::IpInfo(s)) if s.pending && s.ip.as_deref() == Some("1.2.3.4"))
    );
    // the next check, while the lookup is still running, does not ask again
    assert_eq!(
        t.apply_at(Msg::IpTrace(IP, trace("1.2.3.4")), "10:00:03", now),
        None
    );
    assert_eq!(
        t.apply_at(
            Msg::IpLookup(IP, "1.2.3.4".into(), Some(details())),
            "10:00:04",
            now
        ),
        None
    );
    assert!(!ip_of(&t).pending && ip_of(&t).details.is_some());
    assert!(matches!(&t.panels[IP].state, State::Ready(Data::IpInfo(s)) if s.details.is_some()));
}

#[test]
fn a_late_lookup_for_an_old_ip_is_dropped_and_a_failure_is_partial() {
    let mut t = tab();
    let now = Instant::now();
    t.apply_at(Msg::IpTrace(IP, trace("1.2.3.4")), "10:00:00", now);
    t.apply_at(
        Msg::IpLookup(IP, "1.2.3.4".into(), Some(details())),
        "x",
        now,
    );
    // the VPN switched the IP; the answer for the first one arrives afterwards
    assert!(
        t.apply_at(Msg::IpTrace(IP, trace("5.6.7.8")), "10:05:00", now)
            .is_some()
    );
    t.apply_at(
        Msg::IpLookup(IP, "1.2.3.4".into(), Some(details())),
        "x",
        now,
    );
    assert!(ip_of(&t).details.is_none() && ip_of(&t).ip.as_deref() == Some("5.6.7.8"));
    t.apply_at(Msg::IpLookup(IP, "5.6.7.8".into(), None), "x", now);
    assert!(ip_of(&t).partial);
}

#[test]
fn offline_before_any_ip_still_gives_a_ready_panel() {
    let mut t = tab();
    assert_eq!(
        t.apply_at(Msg::IpTrace(IP, None), "10:00:00", Instant::now()),
        None
    );
    assert!(
        matches!(&t.panels[IP].state, State::Ready(Data::IpInfo(s)) if s.offline && s.ip.is_none())
    );
}

fn tokens_ok() -> impl Fn() -> Result<String, String> {
    || Ok("SECRETTOKEN".to_string())
}

#[test]
fn exec_github_and_azure_use_the_token_sources_and_report_login_problems() {
    let no_az = || Err::<String, String>("sem login no az (rode: az login)".into());
    let no_gh = || Err::<String, String>("sem login no gh (rode: gh auth login)".into());
    let f = FakeFetch::default()
        .ok(
            "https://api.github.com/repos/a/one",
            r#"{"stargazers_count":1,"open_issues_count":0}"#,
        )
        .ok(
            "https://api.github.com/repos/a/one/pulls?state=open&per_page=100",
            "[]",
        );
    let cmd = || Cmd::Github {
        id: GH1,
        user: "u".into(),
        repos: vec!["a/one".into()],
    };
    let Msg::Github(GH1, Ok(reports)) = exec_with(&f, cmd(), &tokens_ok(), &no_az) else {
        panic!("github")
    };
    assert_eq!(reports[0].body.as_ref().unwrap().stars, 1);
    assert!(f.calls.lock().unwrap().iter().all(|c| {
        c.2.iter()
            .any(|(n, v)| n == "Authorization" && v == "Bearer SECRETTOKEN")
    }));
    assert!(
        matches!(exec_with(&f, cmd(), &no_gh, &no_az), Msg::Github(GH1, Err(e)) if e == "sem login no gh (rode: gh auth login)")
    );
    let az = Cmd::AzDo {
        id: AZ,
        org: "o".into(),
        project: "p".into(),
    };
    assert!(
        matches!(exec_with(&f, az, &tokens_ok(), &no_az), Msg::AzDo(AZ, Err(e)) if e == "sem login no az (rode: az login)")
    );
    let az = Cmd::AzDo {
        id: AZ,
        org: "o".into(),
        project: "p".into(),
    };
    // token fine but the network is dead: a short message without the token
    let Msg::AzDo(_, Err(e)) = exec_with(&FakeFetch::default(), az, &tokens_ok(), &|| {
        Ok("AZSECRET".into())
    }) else {
        panic!("azdo")
    };
    assert!(!e.contains("SECRET"), "{e}");
}

#[test]
fn exec_runs_feed_ip_and_urlcheck_commands() {
    let f = FakeFetch::default()
        .ok(
            "https://g1.globo.com/rss/g1/",
            "<rss><channel><item><title>t</title><link>https://g1/t</link></item></channel></rss>",
        )
        .ok("https://ipinfo.io/ip", "9.9.9.9");
    let none = || Err::<String, String>(String::new());
    let Msg::Feed(FEED, Ok(pages)) = exec_with(
        &f,
        Cmd::Feed {
            id: FEED,
            feeds: vec!["https://g1.globo.com/rss/g1/".into()],
            limit: 10,
        },
        &none,
        &none,
    ) else {
        panic!("feed")
    };
    let items = pages[0].items.as_ref().unwrap();
    assert_eq!(
        (pages.len(), items.len(), items[0].source.as_str()),
        (1, 1, "g1")
    );
    assert!(
        matches!(exec_with(&f, Cmd::IpTrace { id: IP }, &none, &none), Msg::IpTrace(IP, Some(t)) if t.ip == "9.9.9.9")
    );
    assert!(
        matches!(exec_with(&f, Cmd::IpLookup { id: IP, ip: "9.9.9.9".into() }, &none, &none), Msg::IpLookup(IP, ip, None) if ip == "9.9.9.9")
    );
    let probe = FakeFetch {
        probe: Some(Ok(bot_worker::http::Probe { status: 200, ms: 3 })),
        ..Default::default()
    };
    assert!(
        matches!(exec_with(&probe, Cmd::UrlCheck { id: URL, urls: vec!["https://a".into()], timeout: 5 }, &none, &none), Msg::UrlCheck(URL, l) if l.len() == 1)
    );
}

#[test]
fn an_ip_that_changed_during_a_lookup_still_gets_its_own_lookup() {
    let mut t = tab();
    let now = Instant::now();
    assert_eq!(
        t.apply_at(Msg::IpTrace(IP, trace("1.1.1.1")), "10:00:00", now),
        Some(Cmd::IpLookup {
            id: IP,
            ip: "1.1.1.1".into()
        })
    );
    // the IP flips to B while A's lookup is still running: no second command yet
    assert_eq!(
        t.apply_at(Msg::IpTrace(IP, trace("2.2.2.2")), "10:00:03", now),
        None
    );
    // A's answer is dropped, and B gets its lookup right then
    assert_eq!(
        t.apply_at(
            Msg::IpLookup(IP, "1.1.1.1".into(), Some(details())),
            "x",
            now
        ),
        Some(Cmd::IpLookup {
            id: IP,
            ip: "2.2.2.2".into()
        })
    );
    assert!(ip_of(&t).pending && ip_of(&t).details.is_none());
    // B is looked up once: the next check does not repeat the command while it runs
    assert_eq!(
        t.apply_at(Msg::IpTrace(IP, trace("2.2.2.2")), "10:00:06", now),
        None
    );
    assert_eq!(
        t.apply_at(
            Msg::IpLookup(IP, "2.2.2.2".into(), Some(details())),
            "x",
            now
        ),
        None
    );
    assert!(!ip_of(&t).pending && ip_of(&t).details.is_some());
}

#[test]
fn a_pending_ip_without_a_lookup_in_flight_is_asked_again_by_the_next_trace() {
    let mut t = tab();
    let now = Instant::now();
    t.apply_at(Msg::IpTrace(IP, trace("1.1.1.1")), "10:00:00", now);
    // the lookup command was lost: flag cleared by hand, as a thread that never answered would leave it
    t.panels[IP].ip_lookup_in_flight = false;
    assert_eq!(
        t.apply_at(Msg::IpTrace(IP, trace("1.1.1.1")), "10:00:03", now),
        Some(Cmd::IpLookup {
            id: IP,
            ip: "1.1.1.1".into()
        })
    );
}

struct PanicFetch;

impl Fetch for PanicFetch {
    fn get(&self, _: &str, _: &[(String, String)], _: u64) -> anyhow::Result<Reply> {
        panic!("boom with a secret detail");
    }

    fn post(&self, _: &str, _: &[(String, String)], _: &str, _: u64) -> anyhow::Result<Reply> {
        panic!("boom");
    }

    fn probe(&self, _: &str, _: u64) -> anyhow::Result<Probe> {
        panic!("boom");
    }
}

#[test]
fn a_panicking_command_still_answers_and_releases_the_panel_flags() {
    let mut t = tab();
    let now = Instant::now();
    t.tick(now, true);
    t.apply_at(Msg::IpTrace(IP, trace("1.1.1.1")), "x", now); // IpLookup now "in flight"
    assert!(t.panels[WEATHER].in_flight && t.panels[IP].ip_lookup_in_flight);
    let weather = exec_safe(
        &PanicFetch,
        Cmd::Weather {
            id: WEATHER,
            city: "x".into(),
        },
    );
    assert!(
        matches!(&weather, Msg::Weather(WEATHER, Err(e)) if e == "falha interna" && !e.contains("boom"))
    );
    t.apply(weather);
    assert!(!t.panels[WEATHER].in_flight);
    assert!(matches!(&t.panels[WEATHER].state, State::Error(e) if e == "falha interna"));
    let lookup = exec_safe(
        &PanicFetch,
        Cmd::IpLookup {
            id: IP,
            ip: "1.1.1.1".into(),
        },
    );
    // lookup_ip swallows fetch errors but not panics; either way a message comes back and clears the flag
    t.apply(lookup);
    assert!(!t.panels[IP].ip_lookup_in_flight);
    let urls = exec_safe(
        &PanicFetch,
        Cmd::UrlCheck {
            id: URL,
            urls: vec!["https://a".into()],
            timeout: 5,
        },
    );
    assert!(
        matches!(&urls, Msg::UrlCheck(URL, l) if l.len() == 1 && matches!(&l[0].1, UrlState::Down(e) if e == "falha interna"))
    );
}

// ---------- todoist ----------

fn todo_tab() -> HomeTab {
    let cfg = crate::home_cfg::parse(
        "[[page]]\nname = \"t\"\n[page.grid]\ncolumns = [0]\nrows = [0]\n\
         [[page.panel]]\nkind = \"todoist\"\ntop = 0\nleft = 0\n",
    )
    .unwrap();
    HomeTab::new(cfg, None)
}

fn todo(id: &str, content: &str) -> todoist::Task {
    todoist::Task {
        id: id.into(),
        content: content.into(),
        due: Some("2026-10-30".into()),
        priority: 1,
        description: String::new(),
        labels: Vec::new(),
        due_string: None,
    }
}

fn todo_ready(t: &mut HomeTab) {
    t.apply_at(
        Msg::Todoist(0, Ok(vec![todo("a1", "um"), todo("b2", "dois")])),
        "",
        Instant::now(),
    );
}

fn typed(t: &mut HomeTab, s: &str) {
    for c in s.chars() {
        t.on_key(key(KeyCode::Char(c)));
    }
}

fn input_text(t: &HomeTab) -> Option<&str> {
    t.panels[0].todo_input.as_ref().map(|i| i.text.as_str())
}

fn alt_enter() -> KeyEvent {
    KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT)
}

/// Two tasks where the first has everything filled in.
fn todo_full(t: &mut HomeTab) {
    let mut a = todo("a1", "um");
    a.description = "linha 1\nlinha 2".into();
    a.due_string = Some("every monday".into());
    t.apply_at(
        Msg::Todoist(0, Ok(vec![a, todo("b2", "dois")])),
        "",
        Instant::now(),
    );
}

#[test]
fn todoist_first_tick_loads_with_the_default_filter_and_token_file() {
    let mut t = todo_tab();
    let cmds = t.tick(Instant::now(), true);
    assert_eq!(
        cmds,
        vec![Cmd::Todoist {
            id: 0,
            filter: "today | overdue".into(),
            token_file: expand_home("~/.config/regolith/todoist.token")
        }]
    );
}

#[test]
fn todoist_enter_opens_the_task_here_o_opens_the_browser_and_x_closes() {
    let mut t = todo_tab();
    todo_ready(&mut t);
    t.on_key(key(KeyCode::Char('j')));
    assert_eq!(
        t.on_key(key(KeyCode::Enter)),
        None,
        "Enter no longer leaves the terminal"
    );
    assert!(t.todo_detail_open());
    t.on_key(key(KeyCode::Esc));
    assert!(!t.todo_detail_open());
    assert_eq!(
        t.on_key(key(KeyCode::Char('o'))).as_deref(),
        Some("https://app.todoist.com/app/task/b2")
    );
    t.on_key(key(KeyCode::Char('x')));
    let cmds = t.tick(Instant::now(), true);
    assert!(
        matches!(&cmds[..], [Cmd::TodoistClose { id: 0, task_id, .. }] if task_id == "b2"),
        "{cmds:?}"
    );
    assert!(
        t.panels[0].in_flight,
        "the periodic reload waits for the action"
    );
}

#[test]
fn todoist_x_and_a_do_nothing_before_the_list_is_ready() {
    let mut t = todo_tab();
    t.on_key(key(KeyCode::Char('x')));
    t.on_key(key(KeyCode::Char('a')));
    assert!(!t.capturing());
    assert!(t.pending.is_empty());
}

#[test]
fn todoist_typing_takes_every_key_and_enter_creates() {
    let mut t = todo_tab();
    todo_ready(&mut t);
    assert!(!t.capturing());
    t.on_key(key(KeyCode::Char('a')));
    assert!(t.capturing());
    // `q`, `n`, `x`, digits and spaces are text, not commands
    typed(&mut t, "qn x1");
    t.on_key(key(KeyCode::Backspace));
    assert_eq!(input_text(&t), Some("qn x"));
    t.on_key(key(KeyCode::Enter));
    assert!(!t.capturing());
    let cmds = t.tick(Instant::now(), true);
    assert!(
        matches!(&cmds[..], [Cmd::TodoistAdd { id: 0, text, .. }] if text == "qn x"),
        "{cmds:?}"
    );
}

#[test]
fn todoist_esc_and_empty_enter_create_nothing_and_ctrl_u_clears() {
    let mut t = todo_tab();
    todo_ready(&mut t);
    t.on_key(key(KeyCode::Char('a')));
    typed(&mut t, "abc");
    t.on_key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
    assert_eq!(input_text(&t), Some(""));
    typed(&mut t, "  ");
    t.on_key(key(KeyCode::Enter));
    assert!(t.pending.is_empty() && !t.capturing());
    t.on_key(key(KeyCode::Char('a')));
    typed(&mut t, "x");
    t.on_key(key(KeyCode::Esc));
    assert!(t.pending.is_empty() && !t.capturing());
}

#[test]
fn todoist_action_result_replaces_the_list_or_keeps_it_with_the_reason() {
    let mut t = todo_tab();
    todo_ready(&mut t);
    t.panels[0].in_flight = true;
    t.apply_at(
        Msg::TodoistAct(0, Ok(("tarefa concluída".into(), vec![todo("b2", "dois")]))),
        "",
        Instant::now(),
    );
    assert_eq!(
        t.panels[0].todo_note,
        Some(("tarefa concluída".into(), true))
    );
    assert!(!t.panels[0].in_flight);
    assert!(matches!(&t.panels[0].state, State::Ready(Data::Todoist(l)) if l.len() == 1));

    t.apply_at(
        Msg::TodoistAct(0, Err("HTTP 500".into())),
        "",
        Instant::now(),
    );
    assert_eq!(t.panels[0].todo_note, Some(("HTTP 500".into(), false)));
    assert!(matches!(&t.panels[0].state, State::Ready(Data::Todoist(l)) if l.len() == 1));

    // the next key clears the note; a periodic reload does too
    t.on_key(key(KeyCode::Char('j')));
    assert_eq!(t.panels[0].todo_note, None);
}

#[test]
fn todoist_selection_stays_inside_a_list_that_shrank() {
    let mut t = todo_tab();
    todo_ready(&mut t);
    t.on_key(key(KeyCode::Char('j')));
    assert_eq!(t.panels[0].scroll, 1);
    t.apply_at(
        Msg::Todoist(0, Ok(vec![todo("a1", "um")])),
        "",
        Instant::now(),
    );
    assert_eq!(t.panels[0].scroll, 0);
}

#[test]
fn todoist_exec_closes_adds_and_reloads_with_the_token_only_in_the_header() {
    use crate::home_src::testutil::FakeFetch;
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("hub-todo-exec-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let token_file = dir.join("todoist.token");
    std::fs::write(&token_file, "tdst-SECRET\n").unwrap();
    std::fs::set_permissions(&token_file, std::fs::Permissions::from_mode(0o600)).unwrap();

    let list = r#"{"results":[{"id":"b2","content":"dois","priority":1,"due":null}]}"#;
    let f = FakeFetch::default()
        .ok(&todoist::filter_url("today"), list)
        .post_ok("https://api.todoist.com/api/v1/tasks/a1/close", "")
        .post_ok("https://api.todoist.com/api/v1/tasks", "{}");
    let run = |cmd| exec_with(&f, cmd, &|| Err("no gh".into()), &|| Err("no az".into()));

    let Msg::TodoistAct(0, Ok((done, tasks))) = run(Cmd::TodoistClose {
        id: 0,
        filter: "today".into(),
        token_file: token_file.clone(),
        task_id: "a1".into(),
    }) else {
        panic!("close")
    };
    assert_eq!((done.as_str(), tasks.len()), ("tarefa concluída", 1));

    let Msg::TodoistAct(0, Ok((done, _))) = run(Cmd::TodoistAdd {
        id: 0,
        filter: "today".into(),
        token_file: token_file.clone(),
        text: "nova".into(),
    }) else {
        panic!("add")
    };
    assert_eq!(done, "tarefa criada para hoje");
    assert!(f.urls().iter().all(|u| !u.contains("SECRET")));

    // a close that fails does not reload and reports why
    let f2 = FakeFetch::default();
    let Msg::TodoistAct(0, Err(why)) = exec_with(
        &f2,
        Cmd::TodoistClose {
            id: 0,
            filter: "today".into(),
            token_file,
            task_id: "a1".into(),
        },
        &|| Err(String::new()),
        &|| Err(String::new()),
    ) else {
        panic!("failed close")
    };
    assert!(!why.is_empty() && !why.contains("SECRET"));
    assert_eq!(
        f2.calls.lock().unwrap().len(),
        1,
        "no reload after a failed action"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn todoist_missing_token_file_is_the_panel_error() {
    use crate::home_src::testutil::FakeFetch;
    let f = FakeFetch::default();
    let Msg::Todoist(0, Err(why)) = exec_with(
        &f,
        Cmd::Todoist {
            id: 0,
            filter: "today".into(),
            token_file: "/nonexistent/todoist.token".into(),
        },
        &|| Err(String::new()),
        &|| Err(String::new()),
    ) else {
        panic!("todoist")
    };
    assert!(why.contains("chmod 600"), "{why}");
    assert!(f.calls.lock().unwrap().is_empty());
}

#[test]
fn todoist_e_d_big_d_open_prefilled_fields_and_save_the_edit() {
    let mut t = todo_tab();
    todo_full(&mut t);
    for (k, prompt, pre, field, add) in [
        ('e', "título: ", "um", todoist::Field::Content, "!"),
        (
            'd',
            "descrição: ",
            "linha 1\nlinha 2",
            todoist::Field::Description,
            "!",
        ),
        (
            'D',
            "data: ",
            "every monday",
            todoist::Field::DueString,
            "!",
        ),
    ] {
        t.on_key(key(KeyCode::Char(k)));
        assert!(t.capturing());
        assert_eq!(t.todo_input().unwrap().mode.prompt(), prompt);
        assert_eq!(input_text(&t), Some(pre));
        typed(&mut t, add);
        t.on_key(key(KeyCode::Enter));
        assert!(!t.capturing());
        let cmds = t.tick(Instant::now(), true);
        assert!(
            matches!(&cmds[..], [Cmd::TodoistEdit { id: 0, task_id, field: f, value, .. }]
                if task_id == "a1" && *f == field && *value == format!("{pre}{add}")),
            "{k}: {cmds:?}"
        );
        t.panels[0].in_flight = false;
        t.panels[0].todo_acting = false;
    }
}

#[test]
fn todoist_edit_on_the_second_row_targets_that_task_with_empty_prefill() {
    let mut t = todo_tab();
    todo_full(&mut t);
    t.on_key(key(KeyCode::Char('j')));
    t.on_key(key(KeyCode::Char('D')));
    assert_eq!(input_text(&t), Some(""));
    typed(&mut t, "tomorrow");
    t.on_key(key(KeyCode::Enter));
    assert!(matches!(&t.pending[..], [Cmd::TodoistEdit { task_id, .. }] if task_id == "b2"));
}

#[test]
fn todoist_edit_esc_unchanged_and_empty_title_send_nothing() {
    let mut t = todo_tab();
    todo_full(&mut t);
    t.on_key(key(KeyCode::Char('e')));
    t.on_key(key(KeyCode::Esc));
    assert!(t.pending.is_empty() && !t.capturing());
    // saved as it was: no network
    for k in ['e', 'd', 'D'] {
        t.on_key(key(KeyCode::Char(k)));
        t.on_key(key(KeyCode::Enter));
    }
    assert!(t.pending.is_empty() && !t.panels[0].in_flight);
    // a blank title is not saved, but a blank description clears it
    t.on_key(key(KeyCode::Char('e')));
    t.on_key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
    t.on_key(key(KeyCode::Enter));
    assert!(t.pending.is_empty());
    t.on_key(key(KeyCode::Char('d')));
    t.on_key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
    t.on_key(key(KeyCode::Enter));
    assert!(
        matches!(&t.pending[..], [Cmd::TodoistEdit { field: todoist::Field::Description, value, .. }] if value.is_empty())
    );
    assert!(t.panels[0].in_flight);
}

#[test]
fn todoist_alt_enter_breaks_the_line_only_in_the_description() {
    let mut t = todo_tab();
    todo_full(&mut t);
    t.on_key(key(KeyCode::Char('d')));
    typed(&mut t, "x");
    t.on_key(alt_enter());
    typed(&mut t, "y");
    assert_eq!(input_text(&t), Some("linha 1\nlinha 2x\ny"));
    assert!(t.capturing(), "Alt+Enter does not save");
    t.on_key(key(KeyCode::Esc));
    t.on_key(key(KeyCode::Char('e')));
    t.on_key(alt_enter());
    assert_eq!(input_text(&t), Some("um"), "no line break in a title");
}

#[test]
fn todoist_edit_result_reloads_or_keeps_the_list_with_the_reason() {
    let mut t = todo_tab();
    todo_full(&mut t);
    t.panels[0].in_flight = true;
    t.apply_at(
        Msg::TodoistAct(
            0,
            Ok(("tarefa atualizada".into(), vec![todo("a1", "novo")])),
        ),
        "",
        Instant::now(),
    );
    assert_eq!(
        t.panels[0].todo_note,
        Some(("tarefa atualizada".into(), true))
    );
    assert!(!t.panels[0].in_flight);
    assert!(matches!(&t.panels[0].state, State::Ready(Data::Todoist(l)) if l[0].content == "novo"));
    t.panels[0].in_flight = true;
    t.apply_at(
        Msg::TodoistAct(0, Err("HTTP 404".into())),
        "",
        Instant::now(),
    );
    assert_eq!(t.panels[0].todo_note, Some(("HTTP 404".into(), false)));
    assert!(!t.panels[0].in_flight);
    assert!(matches!(&t.panels[0].state, State::Ready(Data::Todoist(l)) if l.len() == 1));
}

#[test]
fn todoist_exec_edit_updates_reloads_and_validates_before_the_network() {
    use crate::home_src::testutil::FakeFetch;
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("hub-todo-edit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let token_file = dir.join("todoist.token");
    std::fs::write(&token_file, "tdst-SECRET\n").unwrap();
    std::fs::set_permissions(&token_file, std::fs::Permissions::from_mode(0o600)).unwrap();
    let list = r#"{"results":[{"id":"a1","content":"novo","priority":1}]}"#;
    let f = FakeFetch::default()
        .ok(&todoist::filter_url("today"), list)
        .post_ok("https://api.todoist.com/api/v1/tasks/a1", "{}");
    let run = |f: &FakeFetch, value: &str| {
        exec_with(
            f,
            Cmd::TodoistEdit {
                id: 0,
                filter: "today".into(),
                token_file: token_file.clone(),
                task_id: "a1".into(),
                field: todoist::Field::Content,
                value: value.into(),
            },
            &|| Err(String::new()),
            &|| Err(String::new()),
        )
    };
    let Msg::TodoistAct(0, Ok((done, tasks))) = run(&f, "novo") else {
        panic!("edit")
    };
    assert_eq!(
        (done.as_str(), tasks[0].content.as_str()),
        ("tarefa atualizada", "novo")
    );
    assert!(f.urls().iter().all(|u| !u.contains("SECRET")));
    let f2 = FakeFetch::default();
    assert!(matches!(run(&f2, "  "), Msg::TodoistAct(0, Err(_))));
    assert!(f2.calls.lock().unwrap().is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn todoist_detail_opens_by_id_and_closes_with_v_space_or_esc() {
    let mut t = todo_tab();
    todo_full(&mut t);
    t.on_key(key(KeyCode::Char('j')));
    t.on_key(key(KeyCode::Char('v')));
    assert!(t.todo_detail_open());
    assert_eq!(t.panels[0].todo_detail.as_ref().unwrap().task_id, "b2");
    t.on_key(key(KeyCode::Char('v')));
    assert!(!t.todo_detail_open());
    t.on_key(key(KeyCode::Char(' ')));
    assert!(t.todo_detail_open());
    t.on_key(key(KeyCode::Esc));
    assert!(!t.todo_detail_open());
    // a reload that reorders keeps the same task on screen
    t.on_key(key(KeyCode::Char('v')));
    t.apply_at(
        Msg::Todoist(0, Ok(vec![todo("c3", "tres"), todo("b2", "dois")])),
        "",
        Instant::now(),
    );
    assert_eq!(t.todo_task(0).unwrap().id, "b2");
}

#[test]
fn todoist_detail_scrolls_within_the_limit_the_drawing_set() {
    let mut t = todo_tab();
    todo_full(&mut t);
    t.on_key(key(KeyCode::Char('v')));
    t.panels[0].detail_max.set(12);
    let scroll = |t: &HomeTab| t.panels[0].todo_detail.as_ref().unwrap().scroll;
    t.on_key(key(KeyCode::Char('j')));
    t.on_key(key(KeyCode::Down));
    assert_eq!(scroll(&t), 2);
    t.on_key(key(KeyCode::PageDown));
    assert_eq!(scroll(&t), 12);
    t.on_key(key(KeyCode::Char('k')));
    assert_eq!(scroll(&t), 11);
    t.on_key(key(KeyCode::Home));
    assert_eq!(scroll(&t), 0);
    t.on_key(key(KeyCode::PageUp));
    assert_eq!(scroll(&t), 0);
    assert_eq!(t.panels[0].scroll, 0, "list selection untouched");
}

#[test]
fn todoist_detail_vanishes_when_the_task_does() {
    let mut t = todo_tab();
    todo_full(&mut t);
    t.on_key(key(KeyCode::Char('v')));
    t.apply_at(
        Msg::Todoist(0, Ok(vec![todo("b2", "dois")])),
        "",
        Instant::now(),
    );
    assert!(!t.todo_detail_open());
    t.on_key(key(KeyCode::Char('v')));
    t.apply_at(
        Msg::TodoistAct(0, Ok(("tarefa concluída".into(), vec![]))),
        "",
        Instant::now(),
    );
    assert!(!t.todo_detail_open());
}

#[test]
fn todoist_actions_work_on_the_task_shown_in_detail() {
    let mut t = todo_tab();
    todo_full(&mut t);
    t.on_key(key(KeyCode::Char('j')));
    t.on_key(key(KeyCode::Char('v')));
    // Enter inside the detail does nothing (it must not reset the scroll or leave the terminal)
    assert_eq!(t.on_key(key(KeyCode::Enter)), None);
    assert!(t.todo_detail_open());
    assert_eq!(
        t.on_key(key(KeyCode::Char('o'))),
        Some("https://app.todoist.com/app/task/b2".into())
    );
    t.on_key(key(KeyCode::Char('e')));
    assert_eq!(input_text(&t), Some("dois"));
    t.on_key(key(KeyCode::Esc));
    assert!(
        t.todo_detail_open(),
        "Esc in the field only cancels the field"
    );
    t.on_key(key(KeyCode::Char('x')));
    assert!(!t.todo_detail_open(), "x returns to the list");
    assert!(matches!(&t.pending[..], [Cmd::TodoistClose { task_id, .. }] if task_id == "b2"));
}

fn ctrl(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)
}

#[test]
fn todoist_failed_refresh_closes_the_field_and_the_detail() {
    let mut t = todo_tab();
    todo_full(&mut t);
    t.on_key(key(KeyCode::Char('v')));
    t.on_key(key(KeyCode::Char('e')));
    assert!(t.capturing());
    t.apply_at(Msg::Todoist(0, Err("HTTP 500".into())), "", Instant::now());
    assert!(!t.capturing() && !t.todo_detail_open());
    assert!(matches!(&t.panels[0].state, State::Error(e) if e == "HTTP 500"));
}

#[test]
fn todoist_refresh_answer_older_than_an_action_is_dropped() {
    let mut t = todo_tab();
    todo_full(&mut t);
    // a refresh is running when `x` is pressed
    t.panels[0].in_flight = true;
    t.on_key(key(KeyCode::Char('x')));
    t.apply_at(
        Msg::TodoistAct(0, Ok(("tarefa concluída".into(), vec![todo("b2", "dois")]))),
        "",
        Instant::now(),
    );
    t.apply_at(
        Msg::Todoist(0, Ok(vec![todo("a1", "um"), todo("b2", "dois")])),
        "",
        Instant::now(),
    );
    assert!(matches!(&t.panels[0].state, State::Ready(Data::Todoist(l)) if l.len() == 1));
    assert_eq!(
        t.panels[0].todo_note,
        Some(("tarefa concluída".into(), true))
    );
    // the next refresh is applied again
    t.apply_at(
        Msg::Todoist(0, Ok(vec![todo("b2", "dois"), todo("c3", "tres")])),
        "",
        Instant::now(),
    );
    assert!(matches!(&t.panels[0].state, State::Ready(Data::Todoist(l)) if l.len() == 2));
}

#[test]
fn todoist_stale_refresh_arriving_mid_action_keeps_the_action_running_and_the_note() {
    let mut t = todo_tab();
    todo_full(&mut t);
    t.panels[0].in_flight = true;
    t.on_key(key(KeyCode::Char('x')));
    t.apply_at(
        Msg::Todoist(0, Ok(vec![todo("a1", "um")])),
        "",
        Instant::now(),
    );
    assert!(t.panels[0].in_flight, "the action is still running");
    assert!(matches!(&t.panels[0].state, State::Ready(Data::Todoist(l)) if l.len() == 2));
}

#[test]
fn todoist_periodic_refresh_keeps_the_error_note_until_a_key() {
    let mut t = todo_tab();
    todo_full(&mut t);
    t.apply_at(
        Msg::TodoistAct(0, Err("HTTP 500".into())),
        "",
        Instant::now(),
    );
    t.apply_at(
        Msg::Todoist(0, Ok(vec![todo("a1", "um")])),
        "",
        Instant::now(),
    );
    assert_eq!(t.panels[0].todo_note, Some(("HTTP 500".into(), false)));
    t.on_key(key(KeyCode::Char('j')));
    assert_eq!(t.panels[0].todo_note, None);
}

#[test]
fn todoist_actions_are_ignored_while_one_is_pending() {
    let mut t = todo_tab();
    todo_full(&mut t);
    t.on_key(key(KeyCode::Char('x')));
    t.on_key(key(KeyCode::Char('x')));
    t.on_key(key(KeyCode::Char('e')));
    assert!(!t.capturing());
    assert_eq!(t.pending.len(), 1);
    t.apply_at(
        Msg::TodoistAct(0, Err("HTTP 500".into())),
        "",
        Instant::now(),
    );
    t.on_key(key(KeyCode::Char('x')));
    assert_eq!(t.pending.len(), 2, "free again after the answer");
}

#[test]
fn todoist_selection_follows_the_edited_task_after_the_list_reorders() {
    let mut t = todo_tab();
    todo_full(&mut t);
    t.on_key(key(KeyCode::Char('D')));
    typed(&mut t, "!");
    t.on_key(key(KeyCode::Enter));
    t.apply_at(
        Msg::TodoistAct(
            0,
            Ok((
                "tarefa atualizada".into(),
                vec![todo("b2", "dois"), todo("a1", "um")],
            )),
        ),
        "",
        Instant::now(),
    );
    assert_eq!(t.panels[0].scroll, 1);
    assert_eq!(t.todo_task(0).unwrap().id, "a1");
}

#[test]
fn todoist_field_for_a_task_that_vanished_is_closed_with_a_note() {
    let mut t = todo_tab();
    todo_full(&mut t);
    t.on_key(key(KeyCode::Char('e')));
    t.apply_at(
        Msg::Todoist(0, Ok(vec![todo("b2", "dois")])),
        "",
        Instant::now(),
    );
    assert!(!t.capturing());
    assert_eq!(
        t.panels[0].todo_note,
        Some(("a tarefa sumiu, edição cancelada".into(), false))
    );
    // adding a task is not tied to any task
    t.on_key(key(KeyCode::Char('a')));
    t.apply_at(
        Msg::Todoist(0, Ok(vec![todo("c3", "tres")])),
        "",
        Instant::now(),
    );
    assert!(t.capturing());
}

#[test]
fn todoist_ctrl_j_breaks_the_line_in_the_description_only() {
    let mut t = todo_tab();
    todo_full(&mut t);
    t.on_key(key(KeyCode::Char('d')));
    t.on_key(ctrl('j'));
    typed(&mut t, "z");
    assert_eq!(input_text(&t), Some("linha 1\nlinha 2\nz"));
    t.on_key(key(KeyCode::Esc));
    t.on_key(key(KeyCode::Char('e')));
    t.on_key(ctrl('j'));
    assert_eq!(input_text(&t), Some("um"));
}

#[test]
fn todoist_detail_scroll_left_past_the_end_by_a_resize_moves_on_the_next_key() {
    let mut t = todo_tab();
    todo_full(&mut t);
    t.on_key(key(KeyCode::Char('v')));
    t.panels[0].todo_detail.as_mut().unwrap().scroll = 12;
    t.panels[0].detail_max.set(3);
    t.on_key(key(KeyCode::Char('k')));
    assert_eq!(t.panels[0].todo_detail.as_ref().unwrap().scroll, 2);
}

#[test]
fn show_panel_moves_the_page_and_the_focus_and_ignores_what_no_longer_exists() {
    let mut tab = HomeTab::new(crate::home_cfg::Config::two_pages(), None);
    assert!(tab.show_panel(1, 2));
    assert_eq!((tab.page, tab.focus), (1, 2));
    assert!(tab.show_panel(0, 0));
    assert_eq!((tab.page, tab.focus), (0, 0));
    assert!(
        !tab.show_panel(1, 99) && !tab.show_panel(9, 0),
        "a panel that vanished after a config reload"
    );
    assert_eq!((tab.page, tab.focus), (0, 0), "nothing moved");
}

#[test]
fn n_only_changes_page_when_the_layout_has_more_than_one() {
    let mut one = HomeTab::new(Config::default(), None);
    one.on_key(key(KeyCode::Char('n')));
    assert_eq!(one.page, 0);
    let mut two = tab();
    two.on_key(key(KeyCode::Char('n')));
    assert_eq!(two.page, 1);
}
