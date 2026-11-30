use super::*;

fn systems() -> Vec<(String, String)> {
    vec![
        ("acme".into(), "Acme — Backend".into()),
        ("lojinha-prod".into(), "Lojinha — API".into()),
    ]
}

fn all() -> Vec<Entry> {
    let ssh = vec!["Acme — QA".to_string()];
    let tabs = vec!["Logs".to_string()];
    entries(&Catalog {
        systems: &systems(),
        ssh: &ssh,
        tabs: &tabs,
        panels: &panels(),
        groups: &["Produção".to_string(), "Local".to_string()],
    })
}

fn panel(page: usize, index: usize, page_name: &str, title: &str, kind: Kind) -> PanelInfo {
    PanelInfo {
        page,
        index,
        page_name: page_name.into(),
        title: title.into(),
        aliases: panel_aliases(&kind),
    }
}

/// A dashboard with two pages, like a real `wtf.toml`: two GitHub panels with different repos.
fn panels() -> Vec<PanelInfo> {
    let github = |repo: &str| Kind::Github {
        user: "louketa".into(),
        repos: vec![repo.into()],
    };
    vec![
        panel(0, 0, "home", "Calendário", Kind::Calendar),
        panel(
            0,
            1,
            "home",
            "Clima",
            Kind::Weather {
                city: "Sao Paulo".into(),
            },
        ),
        panel(0, 2, "home", "Meus projetos", github("louketa/crater")),
        panel(0, 3, "home", "acme-team", github("acme/report")),
        panel(
            1,
            0,
            "ops",
            "Notas",
            Kind::Notes {
                file: "notes.md".into(),
            },
        ),
    ]
}

fn palette() -> Palette {
    Palette::new(all())
}

fn type_str(p: &mut Palette, text: &str) {
    for c in text.chars() {
        p.on_key(KeyEvent::from(KeyCode::Char(c)));
    }
}

fn ctrl(p: &mut Palette, c: char) -> Outcome {
    p.on_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL))
}

fn labels(p: &Palette) -> Vec<&str> {
    p.results
        .iter()
        .map(|&i| p.entries[i].label.as_str())
        .collect()
}

fn first(p: &Palette) -> &str {
    p.current().map_or("", |e| e.label.as_str())
}

// ---------- catalog ----------

#[test]
fn the_catalog_lists_screens_tools_actions_and_whatever_the_hub_has_loaded() {
    let all = all();
    let has =
        |label: &str, action: Action| all.iter().any(|e| e.label == label && e.action == action);
    assert!(
        has("Início", Action::Home)
            && has("Daily", Action::Jump('D'))
            && has("Sistemas", Action::Jump('S'))
    );
    assert!(
        has("Lazygit", Action::Start('g'))
            && has("pgcli", Action::Start('c'))
            && has("Temas", Action::Start('t'))
    );
    assert!(
        has("Claude · conta work", Action::Claude(0))
            && has("Claude · conta personal", Action::Claude(1))
    );
    assert!(
        has("Daily · gerar com o claude", Action::Daily('g'))
            && has("Ajuda · teclas da tela", Action::Help)
            && has("Sair", Action::Quit)
    );
    assert!(
        has("acme · Acme — Backend", Action::System(0))
            && has("lojinha-prod · Lojinha — API", Action::System(1))
    );
    assert!(has("SSH · Acme — QA", Action::Ssh(0)) && has("Aba · Logs", Action::Dyn(0)));
}

#[test]
fn the_palette_never_starts_or_stops_a_system() {
    // prod safety: nothing here can act on a system besides selecting it
    for e in all() {
        assert!(
            !matches!(e.action, Action::Start('s' | 'x' | 'P' | 'X')),
            "{}",
            e.label
        );
    }
    let sys: Vec<_> = all().into_iter().filter(|e| e.group == "Sistema").collect();
    assert!(sys.iter().all(|e| matches!(e.action, Action::System(_))));
}

#[test]
fn every_entry_is_unique() {
    let all = all();
    for (i, a) in all.iter().enumerate() {
        assert!(
            !all[i + 1..].iter().any(|b| b.label == a.label),
            "{}",
            a.label
        );
    }
}

// ---------- matching ----------

#[test]
fn fold_drops_accents_and_case() {
    assert_eq!(fold("Início"), "inicio");
    assert_eq!(fold("Ação Ç"), "acao c");
    assert_eq!(fold("GPU"), "gpu");
}

#[test]
fn an_empty_query_shows_everything_in_catalog_order() {
    let p = palette();
    assert_eq!(p.results.len(), p.entries.len());
    assert_eq!(first(&p), "Início");
    let mut p = palette();
    type_str(&mut p, "   ");
    assert_eq!(p.results.len(), p.entries.len(), "blanks are not a query");
}

#[test]
fn search_ignores_accents_in_both_directions() {
    let mut p = palette();
    type_str(&mut p, "inicio");
    assert_eq!(first(&p), "Início");
    let mut p = palette();
    type_str(&mut p, "início");
    assert_eq!(first(&p), "Início");
}

#[test]
fn a_label_hit_beats_an_alias_hit_and_the_shorter_label_wins() {
    let mut p = palette();
    type_str(&mut p, "daily");
    assert_eq!(
        labels(&p)[..2],
        ["Daily", "Daily · copiar"],
        "{:?}",
        labels(&p)
    );
    assert!(labels(&p).contains(&"Daily · gerar com o claude"));

    let mut p = palette();
    type_str(&mut p, "git");
    assert_eq!(first(&p), "Lazygit", "{:?}", labels(&p));
}

#[test]
fn aliases_find_what_the_label_does_not_say() {
    let mut p = palette();
    type_str(&mut p, "banco");
    let found = labels(&p);
    assert!(
        found.contains(&"pgcli") && found.contains(&"lazysql"),
        "{found:?}"
    );
    assert!(
        !found.contains(&"Lazygit") && !found.contains(&"Sair"),
        "{found:?}"
    );

    // scattered letters never reach into the aliases: "banco" is not b-r-a-n-c-h in "branch ... repositorio"
    assert_eq!(found.len(), 2, "{found:?}");

    let mut p = palette();
    type_str(&mut p, "spotify");
    assert_eq!(first(&p), "spotatui");

    for q in ["postman", "insomnia", "request"] {
        let mut p = palette();
        type_str(&mut p, q);
        assert_eq!(first(&p), "atac", "{q}");
    }

    for q in ["whatsapp", "wpp", "zap", "wptui"] {
        let mut p = palette();
        type_str(&mut p, q);
        assert_eq!(first(&p), "WhatsApp", "{q}");
    }
}

#[test]
fn every_word_of_the_query_must_match() {
    let mut p = palette();
    type_str(&mut p, "daily gerar");
    assert_eq!(first(&p), "Daily · gerar com o claude");
    assert!(!labels(&p).contains(&"Daily · copiar"), "{:?}", labels(&p));

    let mut p = palette();
    type_str(&mut p, "daily zzzz");
    assert!(p.results.is_empty() && p.current().is_none());
}

#[test]
fn scattered_letters_match_only_from_three_letters_on() {
    let mut p = palette();
    type_str(&mut p, "lzg");
    assert_eq!(first(&p), "Lazygit", "{:?}", labels(&p));
    let mut p = palette();
    type_str(&mut p, "lg");
    assert!(
        p.results.is_empty(),
        "two scattered letters match too much to mean anything: {:?}",
        labels(&p)
    );
}

#[test]
fn scattered_letters_must_be_close_together_to_count() {
    // "dai" is d-a-i spread over "lojinha-prod · Lojinha — API": a coincidence, not what was meant
    let mut p = palette();
    type_str(&mut p, "dai");
    assert_eq!(first(&p), "Daily");
    assert!(
        p.results.iter().all(|&i| p.entries[i].group != "Sistema"),
        "{:?}",
        labels(&p)
    );
    // while a real abbreviation still works
    let mut p = palette();
    type_str(&mut p, "lzd");
    assert_eq!(first(&p), "Lazydocker", "{:?}", labels(&p));
}

#[test]
fn systems_ssh_and_tabs_are_found_by_their_names() {
    let mut p = palette();
    type_str(&mut p, "backend");
    assert_eq!(p.current().map(|e| e.action), Some(Action::System(0)));
    let mut p = palette();
    type_str(&mut p, "qa");
    assert_eq!(
        p.current().map(|e| e.action),
        Some(Action::Ssh(0)),
        "{:?}",
        labels(&p)
    );
    let mut p = palette();
    type_str(&mut p, "logs");
    assert_eq!(p.current().map(|e| e.action), Some(Action::Dyn(0)));
    // "prod" first offers the Produção view, then the system that lives there
    let mut p = palette();
    type_str(&mut p, "prod");
    assert_eq!(
        p.current().map(|e| e.action),
        Some(Action::Group(0)),
        "{:?}",
        labels(&p)
    );
    let actions: Vec<Action> = p.results.iter().map(|&i| p.entries[i].action).collect();
    assert!(actions.contains(&Action::System(1)), "{:?}", labels(&p));
}

// ---------- keys ----------

#[test]
fn typing_filters_and_resets_the_selection_to_the_best_hit() {
    let mut p = palette();
    p.on_key(KeyEvent::from(KeyCode::Down));
    p.on_key(KeyEvent::from(KeyCode::Down));
    assert_eq!(p.selected, 2);
    type_str(&mut p, "q");
    assert_eq!(p.selected, 0);
    assert_eq!(p.input, "q");
}

#[test]
fn letters_that_are_hub_keys_are_just_text_here() {
    let mut p = palette();
    for c in ['q', 's', 'j', 'k', '[', '?', 'H', '/'] {
        assert_eq!(
            p.on_key(KeyEvent::from(KeyCode::Char(c))),
            Outcome::Nothing,
            "{c}"
        );
    }
    assert_eq!(p.input, "qsjk[?H/");
}

#[test]
fn arrows_tab_and_ctrl_n_p_move_and_wrap() {
    let mut p = palette();
    let n = p.results.len();
    p.on_key(KeyEvent::from(KeyCode::Up));
    assert_eq!(p.selected, n - 1, "up from the first wraps to the last");
    p.on_key(KeyEvent::from(KeyCode::Down));
    assert_eq!(p.selected, 0);
    p.on_key(KeyEvent::from(KeyCode::Tab));
    ctrl(&mut p, 'n');
    assert_eq!(p.selected, 2);
    ctrl(&mut p, 'p');
    p.on_key(KeyEvent::from(KeyCode::BackTab));
    assert_eq!(p.selected, 0);
}

#[test]
fn page_keys_stop_at_the_ends() {
    let mut p = palette();
    p.on_key(KeyEvent::from(KeyCode::PageDown));
    assert_eq!(p.selected, PAGE);
    for _ in 0..10 {
        p.on_key(KeyEvent::from(KeyCode::PageDown));
    }
    assert_eq!(p.selected, p.results.len() - 1);
    for _ in 0..10 {
        p.on_key(KeyEvent::from(KeyCode::PageUp));
    }
    assert_eq!(p.selected, 0);
}

#[test]
fn backspace_ctrl_u_and_ctrl_w_edit_the_query() {
    let mut p = palette();
    type_str(&mut p, "daily gerar");
    p.on_key(KeyEvent::from(KeyCode::Backspace));
    assert_eq!(p.input, "daily gera");
    ctrl(&mut p, 'w');
    assert_eq!(p.input, "daily ", "ctrl-w drops the last word");
    ctrl(&mut p, 'w');
    assert_eq!(p.input, "");
    type_str(&mut p, "abc");
    ctrl(&mut p, 'u');
    assert_eq!(p.input, "");
    assert_eq!(p.results.len(), p.entries.len());
    p.on_key(KeyEvent::from(KeyCode::Backspace));
    assert_eq!(p.input, "", "backspace on nothing is harmless");
}

#[test]
fn enter_runs_the_selected_entry_and_does_nothing_without_one() {
    let mut p = palette();
    type_str(&mut p, "daily");
    assert_eq!(
        p.on_key(KeyEvent::from(KeyCode::Enter)),
        Outcome::Run(Action::Jump('D'))
    );
    type_str(&mut p, "zzzz");
    assert_eq!(p.on_key(KeyEvent::from(KeyCode::Enter)), Outcome::Nothing);
}

#[test]
fn esc_closes_and_ctrl_c_quits() {
    let mut p = palette();
    assert_eq!(p.on_key(KeyEvent::from(KeyCode::Esc)), Outcome::Close);
    assert_eq!(ctrl(&mut p, 'c'), Outcome::Quit);
}

#[test]
fn control_and_alt_chords_are_not_typed_and_the_query_has_a_limit() {
    let mut p = palette();
    ctrl(&mut p, 'x');
    p.on_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::ALT));
    assert_eq!(p.input, "");
    for _ in 0..200 {
        p.on_key(KeyEvent::from(KeyCode::Char('a')));
    }
    assert_eq!(p.input.chars().count(), MAX_INPUT);
}

// ---------- sub-areas: WTF panels and Sistemas ----------

#[test]
fn wtf_panels_and_the_sistemas_sub_areas_are_in_the_catalog() {
    let all = all();
    let has =
        |label: &str, action: Action| all.iter().any(|e| e.label == label && e.action == action);
    assert!(
        has("WTF · home · Clima", Action::Panel(0, 1))
            && has("WTF · ops · Notas", Action::Panel(1, 0)),
        "page and panel index travel with the entry"
    );
    assert!(
        has("Sistemas · Produção", Action::Group(0))
            && has("Sistemas · Local", Action::Group(1))
            && has("Sistemas · Bots", Action::Bots)
    );
    // they sit with the screens, before the long lists of what the hub has loaded
    let pos = |a: Action| all.iter().position(|e| e.action == a).unwrap();
    assert!(
        pos(Action::Panel(1, 0)) < pos(Action::System(0))
            && pos(Action::Group(0)) < pos(Action::System(0))
    );
}

#[test]
fn a_single_page_dashboard_leaves_the_page_out_of_the_label() {
    let one = vec![panel(0, 0, "", "Clima", Kind::Weather { city: "x".into() })];
    let all = entries(&Catalog {
        systems: &[],
        ssh: &[],
        tabs: &[],
        panels: &one,
        groups: &["Produção".to_string(), "Local".to_string()],
    });
    assert!(
        all.iter()
            .any(|e| e.label == "WTF · Clima" && e.action == Action::Panel(0, 0))
    );
}

#[test]
fn a_panel_is_found_by_its_title_by_what_it_shows_and_by_its_data() {
    let first_of = |q: &str| {
        let mut p = palette();
        type_str(&mut p, q);
        first(&p).to_string()
    };
    assert_eq!(first_of("clima"), "WTF · home · Clima");
    assert_eq!(
        first_of("tempo"),
        "WTF · home · Clima",
        "an alias finds it too"
    );
    assert_eq!(first_of("anotacoes"), "WTF · ops · Notas");
    assert_eq!(
        first_of("crater"),
        "WTF · home · Meus projetos",
        "the repo a GitHub panel lists leads to that panel"
    );
    assert_eq!(first_of("report"), "WTF · home · acme-team");
}

#[test]
fn github_leads_to_the_github_panels_not_to_the_generic_dashboard_entry() {
    let mut p = palette();
    type_str(&mut p, "github");
    let found = labels(&p);
    assert!(
        found.contains(&"WTF · home · Meus projetos")
            && found.contains(&"WTF · home · acme-team"),
        "{found:?}"
    );
    assert!(!found.contains(&"WTF · dashboard"), "{found:?}");
}

#[test]
fn typing_wtf_browses_every_panel_and_sistemas_sub_areas_are_reachable() {
    let mut p = palette();
    type_str(&mut p, "wtf");
    assert_eq!(
        p.results.len(),
        6,
        "the dashboard plus its five panels: {:?}",
        labels(&p)
    );
    assert_eq!(first(&p), "WTF · dashboard");

    let mut p = palette();
    type_str(&mut p, "producao");
    assert_eq!(first(&p), "Sistemas · Produção");
    let mut p = palette();
    type_str(&mut p, "bots");
    assert_eq!(first(&p), "Sistemas · Bots");
    assert_eq!(
        p.on_key(KeyEvent::from(KeyCode::Enter)),
        Outcome::Run(Action::Bots)
    );
}

#[test]
fn every_panel_aliases_name_what_it_shows() {
    let al = |k: Kind| panel_aliases(&k);
    assert!(al(Kind::Calendar).contains("agenda") && al(Kind::HackerNews).contains("hacker"));
    assert!(
        fold(&al(Kind::Weather {
            city: "Recife".into()
        }))
        .contains("recife"),
        "the matcher folds both sides"
    );
    assert!(
        al(Kind::AzDo {
            org: "acme".into(),
            project: "Web".into()
        })
        .contains("acme")
    );
    assert!(
        al(Kind::Todoist {
            filter: String::new(),
            token_file: String::new()
        })
        .contains("todoist")
    );
    assert!(
        al(Kind::UrlCheck {
            urls: vec![],
            timeout: 5
        })
        .contains("no ar")
    );
}

// ---------- AB# and @: remote searches ----------

fn wi(id: u64, title: &str, state: &str) -> Entry {
    Entry::remote(
        format!("#{id} {title}"),
        state.into(),
        String::new(),
        format!("https://x/{id}"),
        format!("AB#{id}"),
    )
}

fn pr(repo: &str, number: u64, title: &str, author: &str, group: &str) -> Entry {
    let short = repo.rsplit('/').next().unwrap();
    let url = format!("https://github.com/{repo}/pull/{number}");
    Entry::remote(
        format!("{short}#{number} {title}"),
        group.into(),
        format!("{repo} {author}"),
        url.clone(),
        url,
    )
}

fn ms(t0: Instant, n: u64) -> Instant {
    t0 + Duration::from_millis(n)
}

fn type_at(p: &mut Palette, text: &str, now: Instant) {
    for c in text.chars() {
        p.on_key_at(KeyEvent::from(KeyCode::Char(c)), now);
    }
}

fn press_at(p: &mut Palette, code: KeyCode, now: Instant) -> Outcome {
    p.on_key_at(KeyEvent::from(code), now)
}

/// Labels of what a remote query is showing, best first.
fn shown_labels(p: &Palette) -> Vec<&str> {
    p.results
        .iter()
        .map(|&i| p.shown()[i].label.as_str())
        .collect()
}

const FRONT: &str = "acme-org/acme-frontend";
const BACK: &str = "acme-org/acme-backend";

fn some_prs() -> Vec<Entry> {
    vec![
        pr(FRONT, 12, "feat: filtro", "louketa", "meu"),
        pr(FRONT, 11, "fix: login", "ana", "revisar"),
        pr(BACK, 5, "chore: deps", "bob", "revisar"),
    ]
}

#[test]
fn ab_hash_and_at_are_recognised_and_everything_else_is_a_command_search() {
    let q = |s: &str| parse_query(s);
    assert_eq!(q("AB#"), Some((Query::Mine, String::new())));
    assert_eq!(q("ab#"), Some((Query::Mine, String::new())), "any case");
    assert_eq!(q("  AB#  "), Some((Query::Mine, String::new())));
    assert_eq!(q("AB#15103"), Some((Query::Id(15103), String::new())));
    assert_eq!(q("ab# 15103 "), Some((Query::Id(15103), String::new())));
    assert_eq!(
        q("AB# login"),
        Some((Query::Text("login".into()), String::new()))
    );
    assert_eq!(
        q("AB#15 login"),
        Some((Query::Text("15 login".into()), String::new())),
        "a number followed by words is a title"
    );
    assert_eq!(
        q("AB#12a"),
        Some((Query::Text("12a".into()), String::new()))
    );
    assert_eq!(
        q("AB#99999999999999999999999"),
        Some((Query::Text("99999999999999999999999".into()), String::new())),
        "too big to be a number"
    );
    assert_eq!(q("@"), Some((Query::Prs, String::new())));
    assert_eq!(q("@ ana"), Some((Query::Prs, "ana".into())));
    assert_eq!(q("@ana  fix"), Some((Query::Prs, "ana  fix".into())));
    for plain in [
        "", "ab", "abrir", "a@b", "lazygit", "AB", "ação", "çç", "é#",
    ] {
        assert_eq!(q(plain), None, "{plain:?}");
    }
}

#[test]
fn a_number_or_title_waits_for_the_typing_pause_and_is_asked_once() {
    let t0 = Instant::now();
    let mut p = palette();
    type_at(&mut p, "AB#1", t0);
    type_at(&mut p, "5", ms(t0, 100));
    type_at(&mut p, "1", ms(t0, 200));
    assert_eq!(p.input, "AB#151");
    assert!(p.loading() && p.results.is_empty());
    assert_eq!(
        p.take_due(ms(t0, 549)),
        None,
        "the pause counts from the last key, not the first"
    );
    assert_eq!(p.take_due(ms(t0, 550)), Some(Query::Id(151)));
    assert_eq!(p.take_due(ms(t0, 9000)), None, "asked once");
    assert!(p.loading(), "and still waiting for the answer");
}

#[test]
fn my_items_and_the_prs_are_asked_at_once() {
    let t0 = Instant::now();
    let mut p = palette();
    type_at(&mut p, "AB#", t0);
    assert_eq!(p.take_due(t0), Some(Query::Mine));
    let mut p = palette();
    type_at(&mut p, "@", t0);
    assert_eq!(p.take_due(t0), Some(Query::Prs));
}

#[test]
fn the_answer_fills_the_list_and_stops_the_loading() {
    let t0 = Instant::now();
    let mut p = palette();
    type_at(&mut p, "AB#", t0);
    assert_eq!(p.view(), View::Loading);
    p.take_due(t0);
    p.apply_remote(
        Query::Mine,
        Ok(vec![
            wi(15103, "Migrar login", "Active"),
            wi(15110, "Dashboard", "New"),
        ]),
    );
    assert_eq!(p.view(), View::Results);
    assert!(!p.loading());
    assert_eq!(
        shown_labels(&p),
        ["#15103 Migrar login", "#15110 Dashboard"],
        "the server's order is kept"
    );
    assert_eq!(first(&p), "#15103 Migrar login");
}

#[test]
fn an_answer_for_a_query_no_longer_typed_is_kept_for_when_it_comes_back() {
    let t0 = Instant::now();
    let mut p = palette();
    type_at(&mut p, "AB#10", t0);
    assert_eq!(p.take_due(ms(t0, 400)), Some(Query::Id(10)));
    type_at(&mut p, "5", ms(t0, 410));
    p.apply_remote(Query::Id(10), Ok(vec![wi(10, "Quebra", "Active")]));
    assert!(
        p.loading() && p.results.is_empty(),
        "the list on screen belongs to AB#105, not to the late answer"
    );
    press_at(&mut p, KeyCode::Backspace, ms(t0, 420));
    assert_eq!(
        p.view(),
        View::Results,
        "back to AB#10: served from the cache"
    );
    assert_eq!(first(&p), "#10 Quebra");
    assert_eq!(p.take_due(ms(t0, 9000)), None, "no second request");
}

#[test]
fn a_query_already_on_its_way_is_not_asked_twice() {
    let t0 = Instant::now();
    let mut p = palette();
    type_at(&mut p, "AB#", t0);
    assert_eq!(p.take_due(t0), Some(Query::Mine));
    press_at(&mut p, KeyCode::Backspace, ms(t0, 10));
    type_at(&mut p, "#", ms(t0, 20));
    assert!(p.loading());
    assert_eq!(
        p.take_due(ms(t0, 9000)),
        None,
        "the first request will answer for both"
    );
    p.apply_remote(Query::Mine, Ok(vec![wi(1, "Uma", "New")]));
    assert_eq!(p.view(), View::Results);
}

#[test]
fn a_failure_shows_its_reason_and_leaving_and_coming_back_tries_again() {
    let t0 = Instant::now();
    let mut p = palette();
    type_at(&mut p, "AB#", t0);
    p.take_due(t0);
    p.apply_remote(
        Query::Mine,
        Err("sessão do az expirada (rode: az login)".into()),
    );
    assert_eq!(
        p.view(),
        View::Failed("sessão do az expirada (rode: az login)")
    );
    assert!(!p.loading() && p.results.is_empty());
    assert_eq!(
        press_at(&mut p, KeyCode::Enter, ms(t0, 5)),
        Outcome::Nothing,
        "nothing to open on an error"
    );

    ctrl(&mut p, 'u');
    type_at(&mut p, "AB#", ms(t0, 10));
    assert!(p.loading());
    assert_eq!(
        p.take_due(ms(t0, 10)),
        Some(Query::Mine),
        "an error is not cached: it asks again"
    );
}

#[test]
fn an_empty_answer_is_an_answer() {
    let t0 = Instant::now();
    let mut p = palette();
    type_at(&mut p, "AB#7", t0);
    p.take_due(ms(t0, 400));
    p.apply_remote(Query::Id(7), Ok(vec![]));
    assert_eq!(p.view(), View::Results);
    assert!(p.results.is_empty() && p.current().is_none());
}

#[test]
fn enter_opens_the_result_and_ctrl_y_copies_its_reference() {
    let t0 = Instant::now();
    let mut p = palette();
    type_at(&mut p, "AB#", t0);
    p.take_due(t0);
    p.apply_remote(
        Query::Mine,
        Ok(vec![
            wi(15103, "Login", "Active"),
            wi(15110, "Dashboard", "New"),
        ]),
    );
    press_at(&mut p, KeyCode::Down, t0);
    assert_eq!(
        press_at(&mut p, KeyCode::Enter, t0),
        Outcome::Open("https://x/15110".into())
    );
    assert_eq!(
        p.on_key_at(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::CONTROL), t0),
        Outcome::Copy("AB#15110".into())
    );
    // a PR copies its address
    let mut p = palette();
    type_at(&mut p, "@", t0);
    p.take_due(t0);
    p.apply_remote(Query::Prs, Ok(some_prs()));
    assert_eq!(
        p.on_key_at(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::CONTROL), t0),
        Outcome::Copy(format!("https://github.com/{FRONT}/pull/12"))
    );
}

#[test]
fn ctrl_y_does_nothing_on_a_command_and_the_footer_note_goes_with_the_next_key() {
    let mut p = palette();
    assert_eq!(
        ctrl(&mut p, 'y'),
        Outcome::Nothing,
        "a command has no reference to copy"
    );
    p.note = Some(("Copiado: AB#1".into(), true));
    type_str(&mut p, "d");
    assert_eq!(p.note, None);
}

#[test]
fn after_at_the_words_filter_the_prs_without_new_requests() {
    let t0 = Instant::now();
    let mut p = palette();
    type_at(&mut p, "@", t0);
    assert_eq!(p.take_due(t0), Some(Query::Prs));
    p.apply_remote(Query::Prs, Ok(some_prs()));
    assert_eq!(p.results.len(), 3);

    type_at(&mut p, "ana", ms(t0, 10));
    assert_eq!(
        shown_labels(&p),
        ["acme-frontend#11 fix: login"],
        "the author is searchable"
    );
    assert_eq!(p.take_due(ms(t0, 9000)), None, "filtering is local");
    assert_eq!(
        press_at(&mut p, KeyCode::Enter, t0),
        Outcome::Open(format!("https://github.com/{FRONT}/pull/11"))
    );

    ctrl(&mut p, 'u');
    type_at(&mut p, "@frontend", ms(t0, 20));
    assert_eq!(
        p.results.len(),
        2,
        "the repo is searchable too: {:?}",
        shown_labels(&p)
    );
    assert_eq!(
        p.view(),
        View::Results,
        "and coming back to @ was served from the cache"
    );
    type_at(&mut p, "zzzz", ms(t0, 30));
    assert!(p.results.is_empty());
}

#[test]
fn leaving_the_remote_mode_brings_the_commands_back() {
    let t0 = Instant::now();
    let mut p = palette();
    type_at(&mut p, "AB#", t0);
    assert!(p.loading());
    ctrl(&mut p, 'u');
    type_str(&mut p, "daily");
    assert_eq!(p.view(), View::Commands);
    assert_eq!(first(&p), "Daily");
    assert_eq!(
        p.take_due(ms(t0, 9000)),
        None,
        "the abandoned query is never sent"
    );
}

#[test]
fn a_late_answer_after_leaving_the_mode_is_only_cached() {
    let t0 = Instant::now();
    let mut p = palette();
    type_at(&mut p, "AB#", t0);
    p.take_due(t0);
    ctrl(&mut p, 'u');
    type_str(&mut p, "daily");
    p.apply_remote(Query::Mine, Ok(vec![wi(1, "Uma", "New")]));
    assert_eq!(p.view(), View::Commands, "the command list is untouched");
    assert_eq!(first(&p), "Daily");
    ctrl(&mut p, 'u');
    type_at(&mut p, "AB#", ms(t0, 50));
    assert_eq!(
        p.view(),
        View::Results,
        "but it is there when the query comes back"
    );
}

#[test]
fn remote_results_never_run_a_command() {
    // the result has a link, so Enter opens it; the placeholder action is never handed to the app
    let e = wi(1, "x", "New");
    assert_eq!(e.action, Action::Link);
    assert!(e.link.is_some() && e.hint.is_empty());
}
