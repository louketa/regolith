use super::*;

#[test]
fn example_parses_and_equals_the_builtin_default() {
    assert_eq!(parse(EXAMPLE).unwrap(), Config::default());
}

#[test]
fn builtin_default_has_one_page_with_notes_in_the_top_right_gap() {
    let c = Config::default();
    assert_eq!(c.pages.len(), 1);
    assert_eq!(c.pages[0].grid.rows, vec![10, 0, 0, 0, 0]);
    assert!(
        c.pages[0]
            .panels
            .iter()
            .all(|p| p.kind != Kind::HackerNews && !matches!(p.kind, Kind::Claude { .. }))
    );
    let feeds: Vec<_> = c.pages[0]
        .panels
        .iter()
        .filter(|p| matches!(p.kind, Kind::Feed { .. }))
        .collect();
    assert_eq!(feeds.len(), 1, "one news panel only");
    assert_eq!(
        (feeds[0].top, feeds[0].left, feeds[0].height, feeds[0].width),
        (1, 1, 2, 2)
    );
    assert!(
        matches!(&feeds[0].kind, Kind::Feed { feeds, .. } if feeds.last().map(String::as_str) == Some("hackernews"))
    );
    let notes = c.pages[0]
        .panels
        .iter()
        .find(|p| matches!(p.kind, Kind::Notes { .. }))
        .unwrap();
    assert_eq!(
        (notes.top, notes.left, notes.height, notes.width),
        (0, 2, 1, 1)
    );
}

#[test]
fn defaults_fill_title_refresh_size_and_city() {
    let c = parse("[[page]]\nname = \"p\"\n[page.grid]\ncolumns = [0]\nrows = [0]\n[[page.panel]]\nkind = \"weather\"\ntop = 0\nleft = 0\n").unwrap();
    let p = &c.pages[0].panels[0];
    assert_eq!(
        p.kind,
        Kind::Weather {
            city: "Sao Paulo".into()
        }
    );
    assert_eq!(
        (p.title.as_str(), p.refresh, p.height, p.width),
        ("Clima", 900, 1, 1)
    );
}

#[test]
fn overrides_are_applied() {
    let c = parse("[[page]]\nname = \"p\"\n[page.grid]\ncolumns = [0, 20]\nrows = [5]\n[[page.panel]]\nkind = \"notes\"\nfile = \"/tmp/n.md\"\ntitle = \"Meu\"\nrefresh = 9\ntop = 0\nleft = 1\n").unwrap();
    let p = &c.pages[0].panels[0];
    assert_eq!(
        p.kind,
        Kind::Notes {
            file: "/tmp/n.md".into()
        }
    );
    assert_eq!((p.title.as_str(), p.refresh), ("Meu", 9));
}

#[test]
fn errors_carry_the_line_number() {
    let e = parse("[[page]]\nname = \"p\"\n[page.grid]\ncolumns = [0]\nrows = [0]\n[[page.panel]]\nkind = \"bogus\"\ntop = 0\nleft = 0\n").unwrap_err();
    assert!(e.to_string().contains("linha 7"), "{e}");
    let e = parse("[[page]\n").unwrap_err();
    assert!(e.to_string().contains("linha 1"), "{e}");
}

#[test]
fn rejects_unknown_fields_empty_pages_and_out_of_grid_panels() {
    assert!(parse("").is_err());
    assert!(
        parse("[[page]]\nname = \"p\"\ncolour = 1\n[page.grid]\ncolumns = [0]\nrows = [0]\n")
            .is_err()
    );
    assert!(parse("[[page]]\nname = \"p\"\n[page.grid]\ncolumns = []\nrows = [0]\n").is_err());
    let out = "[[page]]\nname = \"p\"\n[page.grid]\ncolumns = [0]\nrows = [0]\n[[page.panel]]\nkind = \"calendar\"\ntop = 0\nleft = 0\nwidth = 2\n";
    assert!(
        parse(out)
            .unwrap_err()
            .to_string()
            .contains("fora da grade")
    );
}

#[test]
fn missing_file_falls_back_to_default_and_bad_file_errors() {
    let dir = std::env::temp_dir().join(format!("hub-wtfcfg-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(load(&dir.join("nope.toml")).unwrap(), Config::default());
    std::fs::write(dir.join("bad.toml"), "x = ").unwrap();
    assert!(load(&dir.join("bad.toml")).is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}

fn one_panel(kind_fields: &str) -> String {
    format!(
        "[[page]]\nname = \"p\"\n[page.grid]\ncolumns = [0, 0]\nrows = [0, 0]\n[[page.panel]]\ntop = 0\nleft = 0\n{kind_fields}\n"
    )
}

#[test]
fn builtin_default_is_the_final_wtf_layout() {
    let c = Config::default();
    let at = |page: usize, title: &str| {
        c.pages[page]
            .panels
            .iter()
            .find(|p| p.title == title)
            .map(|p| (p.top, p.left, p.height, p.width))
            .unwrap()
    };
    assert_eq!(at(0, "Meus projetos"), (1, 0, 1, 1));
    assert_eq!(at(0, "Notícias"), (1, 1, 2, 2));
    assert_eq!(at(0, "Ferramentas"), (2, 0, 1, 1));
    assert_eq!(at(0, "Azure DevOps"), (3, 0, 2, 2));
    assert_eq!(at(0, "IPInfo"), (3, 2, 1, 1));
    assert_eq!(at(0, "Notas"), (0, 2, 1, 1));
    assert_eq!(c.pages[0].panels.len(), 9);
    assert_eq!(c.pages.len(), 1);
    let Kind::Github { user, repos } = &c.pages[0].panels[2].kind else {
        panic!("github")
    };
    assert_eq!(
        (user.as_str(), repos.len(), repos[0].as_str()),
        ("octocat", 3, "louketa/regolith")
    );
}

#[test]
fn new_kinds_take_their_defaults() {
    let p = |f: &str| {
        parse(&one_panel(f))
            .unwrap()
            .pages
            .remove(0)
            .panels
            .remove(0)
    };
    let az = p("kind = \"azdo\"");
    assert_eq!(
        az.kind,
        Kind::AzDo {
            org: "minha-org".into(),
            project: "meu-projeto".into()
        }
    );
    assert_eq!((az.title.as_str(), az.refresh), ("Azure DevOps", 120));
    let Kind::Feed { feeds, limit } = p("kind = \"feed\"").kind else {
        panic!("feed")
    };
    assert_eq!((feeds.len(), limit), (3, 100));
    let Kind::UrlCheck { urls, timeout } = p("kind = \"urlcheck\"\ntimeout = 9").kind else {
        panic!("urlcheck")
    };
    assert_eq!((urls.len(), timeout), (3, 9));
    assert_eq!(p("kind = \"ipinfo\"").refresh, 3);
    assert_eq!(
        p("kind = \"github\"\nrepos = [\" a/b \", \"\"]").kind,
        Kind::Github {
            user: "octocat".into(),
            repos: vec!["a/b".into()]
        }
    );
}

#[test]
fn github_needs_well_formed_repos() {
    let e = parse(&one_panel("kind = \"github\""))
        .unwrap_err()
        .to_string();
    assert!(
        e.contains("página 1, painel 1") || format!("{e:#}").contains("repos"),
        "{e}"
    );
    assert!(
        format!(
            "{:#}",
            parse(&one_panel("kind = \"github\"\nrepos = [\"so-nome\"]")).unwrap_err()
        )
        .contains("dono/repo")
    );
}

#[test]
fn todoist_panel_has_defaults_and_accepts_overrides() {
    let kind = |body: &str| parse(&one_panel(body)).unwrap().pages[0].panels[0].clone();
    let d = kind("kind = \"todoist\"");
    assert_eq!(
        d.kind,
        Kind::Todoist {
            filter: "today | overdue".into(),
            token_file: "~/.config/regolith/todoist.token".into()
        }
    );
    assert_eq!((d.title.as_str(), d.refresh), ("Todoist", 60));
    let o = kind("kind = \"todoist\"\nfilter = \" p1 \"\ntoken_file = \"/x/t\"\nrefresh = 30");
    assert_eq!(
        o.kind,
        Kind::Todoist {
            filter: "p1".into(),
            token_file: "/x/t".into()
        }
    );
    assert_eq!(o.refresh, 30);
}

#[test]
fn claude_panel_needs_a_known_view_and_refreshes_every_second() {
    let kind = |body: &str| parse(&one_panel(body)).unwrap().pages[0].panels[0].clone();
    let p = kind("kind = \"claude\"\nview = \"map\"");
    assert_eq!(
        p.kind,
        Kind::Claude {
            view: ClaudeView::Map
        }
    );
    assert_eq!((p.title.as_str(), p.refresh), ("Session Map", 1));
    let p = kind("kind = \"claude\"\nview = \" agent \"\ntitle = \"Smith\"\nrefresh = 2");
    assert_eq!(
        (p.kind, p.title.as_str(), p.refresh),
        (
            Kind::Claude {
                view: ClaudeView::Agent
            },
            "Smith",
            2
        )
    );
    // every name in `ALL` is accepted
    for (name, view) in ClaudeView::ALL {
        assert_eq!(
            kind(&format!("kind = \"claude\"\nview = \"{name}\"")).kind,
            Kind::Claude { view }
        );
    }
    for bad in ["kind = \"claude\"", "kind = \"claude\"\nview = \"nada\""] {
        let e = format!("{:#}", parse(&one_panel(bad)).unwrap_err());
        assert!(
            e.contains("painel claude precisa de view") && e.contains("header"),
            "{e}"
        );
    }
}

#[test]
fn the_smith_layout_is_valid_and_has_the_bar_and_the_room() {
    let c = parse(SMITH_LAYOUT).unwrap();
    assert_eq!(c.pages.len(), 1);
    assert_eq!(c.pages[0].name, "mr smith");
    let views: Vec<ClaudeView> = c.pages[0]
        .panels
        .iter()
        .map(|p| match p.kind {
            Kind::Claude { view } => view,
            _ => panic!("painel que não é claude na página claude"),
        })
        .collect();
    // the default layout: the Claude Code bar and the room, which carries the rest of the information as objects
    let want = [ClaudeView::Overview, ClaudeView::Agent];
    assert_eq!(views.len(), want.len());
    for v in want {
        assert_eq!(
            views.iter().filter(|x| **x == v).count(),
            1,
            "{v:?} deve aparecer uma vez"
        );
    }
}

/// The layout with every card as its own panel stays available (`docs/mr-smith-classico.toml`).
#[test]
fn the_classic_smith_layout_has_every_claude_view_once() {
    let c = parse(include_str!("../../../../docs/mr-smith-classico.toml")).unwrap();
    let views: Vec<ClaudeView> = c.pages[0]
        .panels
        .iter()
        .map(|p| match p.kind {
            Kind::Claude { view } => view,
            _ => panic!("painel que não é claude na página claude"),
        })
        .collect();
    for v in [
        ClaudeView::Overview,
        ClaudeView::Context,
        ClaudeView::Agent,
        ClaudeView::Map,
        ClaudeView::Quick,
        ClaudeView::Session,
        ClaudeView::Changes,
        ClaudeView::Model,
    ] {
        assert_eq!(views.iter().filter(|x| **x == v).count(), 1, "{v:?}");
    }
}

#[test]
fn smith_loads_the_builtin_layout_without_a_file_and_the_file_when_present() {
    let dir = std::env::temp_dir().join(format!("hub-smith-cfg-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(
        load_smith(&dir.join("nope.toml")).unwrap(),
        parse(SMITH_LAYOUT).unwrap()
    );
    let own = dir.join("smith.toml");
    std::fs::write(&own, "[[page]]\nname = \"meu\"\n[page.grid]\ncolumns = [0]\nrows = [0]\n[[page.panel]]\nkind = \"claude\"\nview = \"agent\"\ntop = 0\nleft = 0\n").unwrap();
    assert_eq!(load_smith(&own).unwrap().pages[0].name, "meu");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn smith_config_path_follows_the_env_override() {
    // SAFETY: only this test touches HUB_SMITH_CONFIG
    unsafe { std::env::set_var("HUB_SMITH_CONFIG", "/tmp/x-smith.toml") };
    assert_eq!(smith_config_path(), PathBuf::from("/tmp/x-smith.toml"));
    unsafe { std::env::remove_var("HUB_SMITH_CONFIG") };
}
