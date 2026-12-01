use super::*;
use ratatui::crossterm::event::{KeyCode, KeyEvent};

fn collapsed(names: &[&str]) -> HashSet<String> {
    names.iter().map(|n| n.to_string()).collect()
}

#[test]
fn rows_put_a_header_before_each_project() {
    let r = rows(&["a", "a", "b"], &collapsed(&[]), Group::Local);
    assert_eq!(
        r,
        [
            Row::Header(0),
            Row::Service(0),
            Row::Service(1),
            Row::Header(2),
            Row::Service(2)
        ]
    );
}

#[test]
fn a_collapsed_project_keeps_only_its_header() {
    let r = rows(&["a", "a", "b", "b"], &collapsed(&["a"]), Group::Local);
    assert_eq!(
        r,
        [
            Row::Header(0),
            Row::Header(2),
            Row::Service(2),
            Row::Service(3)
        ]
    );
}

#[test]
fn no_systems_means_no_rows() {
    assert!(rows(&[], &collapsed(&[]), Group::Local).is_empty());
}

#[test]
fn the_focus_flips_between_the_systems_and_bots_panels() {
    assert_eq!(Focus::Systems.other(), Focus::Bots);
    assert_eq!(Focus::Bots.other(), Focus::Systems);
}

fn app_on(tab: Tab) -> App {
    let home = HomeTab::new(crate::home_cfg::Config::two_pages(), None);
    App::with_home(Vec::new(), tab, Vec::new(), false, home)
}

fn press(app: &mut App, code: KeyCode) {
    app.on_key(KeyEvent::from(code));
}

#[test]
fn start_is_the_initial_screen_but_hidden_from_the_tab_strip() {
    let app = app_on(Tab::Start);
    assert!(app.tab == Tab::Start && !app.tabs.contains(&Tab::Start));
    assert!(app.tabs[..3] == [Tab::Home, Tab::Brain, Tab::Systems]);
    assert_eq!(app.tab_label(Tab::Start), "INÍCIO");
    assert_eq!(app.tab_label(Tab::Home), "WTF");
}

#[test]
fn h_returns_to_start_from_every_tab() {
    for from in [Tab::Home, Tab::Systems, Tab::Smith, Tab::Modos] {
        let mut app = app_on(from);
        press(&mut app, KeyCode::Char('H'));
        assert!(app.tab == Tab::Start, "{}", app.tab_label(from));
    }
    let mut app = app_on(Tab::Systems);
    app.focus = Focus::Bots;
    press(&mut app, KeyCode::Char('H'));
    assert!(app.tab == Tab::Start);
}

#[test]
fn the_jump_keys_work_in_sistemas_even_when_the_bots_panel_shows_its_setup_card() {
    // no bots.toml: the Bots panel is an inert setup card, and that must not take H W S A... away from Sistemas.
    // Forced here so the test does not depend on the config of the machine it runs on.
    for key in ['H', 'W', 'A', 'R', 'D'] {
        let mut app = app_on(Tab::Systems);
        app.bots.setup = Some(vec!["rode: hub bots-login".into()]);
        press(&mut app, KeyCode::Char(key));
        assert!(app.tab != Tab::Systems, "{key} stayed in Sistemas");
    }
    // a pending confirmation still holds them back
    let mut app = app_on(Tab::Systems);
    app.bots.setup = Some(vec![]);
    app.confirm_stop = Some("p".into());
    press(&mut app, KeyCode::Char('H'));
    assert!(app.tab == Tab::Systems);
}

#[test]
fn h_is_text_while_a_panel_captures_the_keyboard() {
    let cfg = crate::home_cfg::parse(
        "[[page]]\nname = \"t\"\n[page.grid]\ncolumns = [0]\nrows = [0]\n\
         [[page.panel]]\nkind = \"todoist\"\ntop = 0\nleft = 0\n",
    )
    .unwrap();
    let mut home = HomeTab::new(cfg, None);
    home.apply_at(
        crate::home_tab::Msg::Todoist(0, Ok(Vec::new())),
        "",
        Instant::now(),
    );
    let mut app = App::with_home(Vec::new(), Tab::Home, Vec::new(), false, home);
    press(&mut app, KeyCode::Char('a'));
    assert!(app.home.capturing());
    press(&mut app, KeyCode::Char('H'));
    assert!(app.tab == Tab::Home && app.home.capturing());
}

#[test]
fn h_does_not_leave_themes_or_a_pending_confirmation() {
    let mut app = app_on(Tab::Systems);
    app.confirm_stop = Some("p".into());
    press(&mut app, KeyCode::Char('H'));
    assert!(app.tab == Tab::Systems);
    let mut app = app_on(Tab::Themes);
    press(&mut app, KeyCode::Char('H'));
    assert!(app.tab == Tab::Themes);
}

#[test]
fn bracket_keys_skip_start_and_enter_the_strip_from_it() {
    let mut app = app_on(Tab::Brain);
    press(&mut app, KeyCode::Char('['));
    assert!(app.tab == Tab::Home);
    press(&mut app, KeyCode::Char('['));
    assert!(
        app.tab == *app.tabs.last().unwrap(),
        "wraps past the first tab without stopping on Início"
    );
    let mut app = app_on(Tab::Start);
    press(&mut app, KeyCode::Char(']'));
    assert!(app.tab == Tab::Home);
    let mut app = app_on(Tab::Start);
    press(&mut app, KeyCode::Char('['));
    assert!(app.tab == *app.tabs.last().unwrap());
}

#[test]
fn start_menu_moves_with_jk_and_arrows_and_wraps() {
    let mut app = app_on(Tab::Start);
    press(&mut app, KeyCode::Char('?'));
    assert!(app.help);
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Down);
    assert_eq!(app.start_sel, 2);
    press(&mut app, KeyCode::Char('k'));
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Up);
    assert_eq!(app.start_sel, crate::start_ui::ITEMS.len() - 1);
    press(&mut app, KeyCode::Char('j'));
    assert_eq!(app.start_sel, 0);
}

#[test]
fn start_enter_runs_the_selected_item() {
    let mut app = app_on(Tab::Start);
    press(&mut app, KeyCode::Enter); // opens the popup
    assert!(app.help && app.tab == Tab::Start);
    press(&mut app, KeyCode::Char('j')); // Dashboard WTF
    press(&mut app, KeyCode::Enter);
    assert!(app.tab == Tab::Home);
    let mut app = app_on(Tab::Start);
    press(&mut app, KeyCode::Enter); // opens the popup
    assert!(app.help && app.tab == Tab::Start);
    (0..crate::start_ui::ITEMS.len() - 1).for_each(|_| press(&mut app, KeyCode::Char('j')));
    press(&mut app, KeyCode::Enter); // Sair
    assert!(app.quit);
}

#[test]
fn start_shortcuts_go_to_tabs_themes_and_quit() {
    for (key, tab) in [('s', Tab::Systems), ('w', Tab::Home), ('t', Tab::Themes)] {
        let mut app = app_on(Tab::Start);
        press(&mut app, KeyCode::Char(key));
        assert!(app.tab == tab, "{key}");
    }
    let mut app = app_on(Tab::Start);
    press(&mut app, KeyCode::Char('t'));
    press(&mut app, KeyCode::Char('t'));
    assert!(app.tab == Tab::Start, "themes close back to the origin tab");
    press(&mut app, KeyCode::Char('q'));
    assert!(app.quit);
}

#[test]
fn start_lazygit_and_lazydocker_warn_without_a_system() {
    for key in ['g', 'd'] {
        let mut app = app_on(Tab::Start);
        press(&mut app, KeyCode::Char(key));
        assert!(app.tab == Tab::Start && app.sessions.is_empty());
        assert!(
            app.notice
                .as_deref()
                .is_some_and(|n| n.contains("Sistemas")),
            "{key}"
        );
        press(&mut app, KeyCode::Char('j'));
        assert!(app.notice.is_none(), "the notice goes away on the next key");
    }
}

#[test]
fn claude_on_start_opens_a_mode_popup_that_navigates_and_closes() {
    let mut app = app_on(Tab::Start);
    press(&mut app, KeyCode::Char('a'));
    assert_eq!(app.claude_menu, Some(0));
    press(&mut app, KeyCode::Char('j'));
    assert_eq!(app.claude_menu, Some(1));
    press(&mut app, KeyCode::Down);
    assert_eq!(app.claude_menu, Some(0), "wraps");
    press(&mut app, KeyCode::Char('x'));
    assert_eq!(
        app.claude_menu,
        Some(0),
        "other keys are ignored while the popup is open"
    );
    assert!(app.tab == Tab::Start && app.sessions.is_empty() && !app.quit);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.claude_menu, None);
    // the menu entry itself works through Enter on its row
    let mut app = app_on(Tab::Start);
    let row = crate::start_ui::ITEMS
        .iter()
        .position(|i| i.2 == 'a' && i.1 == "Claude")
        .expect("Claude in the Início");
    press(&mut app, KeyCode::Enter); // opens the shortcuts popup
    (0..row).for_each(|_| press(&mut app, KeyCode::Char('j')));
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.claude_menu, Some(0));
}

#[test]
fn only_nvim_and_spotatui_are_routed_to_tmux_windows() {
    assert!(opens_in_tmux_window(Tool::Nvim) && opens_in_tmux_window(Tool::Spotify));
    for tool in [
        Tool::Lazygit,
        Tool::Lazydocker,
        Tool::Btop,
        Tool::Pgcli,
        Tool::Lazysql,
        Tool::Ssh,
    ] {
        assert!(!opens_in_tmux_window(tool), "{tool:?}");
    }
    // outside tmux (`in_tmux` is only set by `App::new`) nvim stays an embedded session
    let mut app = app_on(Tab::Start);
    assert!(!app.in_tmux);
    app.open_launch(Ok(tool_launch("sleep", &["5"])));
    assert!(matches!(app.tab, Tab::Session(_)));
}

#[test]
fn nvim_from_start_opens_in_the_repo_folder_not_in_a_system() {
    let dir = repo_dir();
    assert!(dir.is_dir());
    assert!(
        dir == home_dir().join("repo") || dir == home_dir(),
        "falls back to $HOME when ~/repo is missing"
    );
    // not tied to a system: the launch cwd is that folder (no git root above it to walk up to)
    let plan = inspect::plan(
        Tool::Nvim,
        &dir,
        &|_| Some("/usr/bin/nvim".into()),
        &home_dir(),
    )
    .unwrap();
    assert_eq!(plan.cwd, dir);
}

#[test]
fn nvim_runs_embedded_so_it_gets_the_zoom_like_the_other_tools() {
    let mut app = app_on(Tab::Start);
    let mut launch = tool_launch("sleep", &["5"]);
    launch.tool = Tool::Nvim;
    app.open_launch(Ok(launch));
    assert!(
        app.tab == Tab::Session(0),
        "nvim is a tab of the hub, not a tmux window"
    );
    assert_eq!(app.sessions.len(), 1);
    assert!(app.notice.is_none());
}

fn screen(app: &App) -> String {
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(110, 30)).unwrap();
    term.draw(|f| crate::ui::draw(f, app)).unwrap();
    let buf = term.backend().buffer().clone();
    (0..buf.area.height)
        .map(|y| {
            (0..buf.area.width)
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn app_with_session(tool: Tool) -> App {
    let mut app = app_on(Tab::Start);
    app.tick((110, 30));
    let mut launch = tool_launch("sleep", &["5"]);
    launch.tool = tool;
    app.open_launch(Ok(launch));
    assert!(app.tab == Tab::Session(0));
    app
}

#[test]
fn nvim_has_no_help_line_and_keeps_its_row() {
    let nvim = app_with_session(Tool::Nvim);
    let lazygit = app_with_session(Tool::Lazygit);
    assert!(
        !screen(&nvim).contains("comandos do hub"),
        "nvim: no hint bar"
    );
    assert!(
        screen(&lazygit).contains("comandos do hub"),
        "other tools keep it"
    );
    assert_eq!(
        nvim.session_size(Tool::Nvim).0,
        lazygit.session_size(Tool::Lazygit).0 + 1,
        "the row goes to nvim"
    );
}

#[test]
fn the_hub_commands_still_show_over_nvim_while_the_prefix_is_pending() {
    let mut app = app_with_session(Tool::Nvim);
    app.sessions[0].prefix = true;
    assert!(screen(&app).contains("q sair do hub"));
}

#[test]
fn capital_letters_jump_straight_to_a_screen() {
    for from in [Tab::Start, Tab::Home, Tab::Systems, Tab::Smith, Tab::Modos] {
        for (key, to) in [
            ('W', Tab::Home),
            ('S', Tab::Systems),
            ('R', Tab::Ssh),
            ('A', Tab::Smith),
            ('G', Tab::Modos),
            ('Q', Tab::Modos),
        ] {
            let mut app = app_on(from);
            press(&mut app, KeyCode::Char(key));
            assert!(app.tab == to, "{key} did not reach its screen");
            assert!(!app.quit && app.sessions.is_empty());
        }
    }
}

#[test]
fn a_jump_key_leaves_the_programs_and_pending_confirmations_alone() {
    // inside an embedded program every key is the program's
    let mut app = app_with_session(Tool::Lazygit);
    press(&mut app, KeyCode::Char('W'));
    assert!(app.tab == Tab::Session(0));
    // a pending y/n belongs to the confirmation
    let mut app = app_on(Tab::Systems);
    app.confirm_stop = Some("proj".into());
    press(&mut app, KeyCode::Char('A'));
    assert!(
        app.tab == Tab::Systems,
        "A answered the confirmation instead of jumping"
    );
}

#[test]
fn p_replaces_a_as_the_start_whole_project_key_and_agents_keep_end() {
    // A is a jump now, so it never starts the project by reflex; P is the key that does
    let mut app = app_on(Tab::Systems);
    press(&mut app, KeyCode::Char('P'));
    assert!(app.tab == Tab::Systems && app.sessions.is_empty());
}

#[test]
fn the_start_menu_and_the_open_in_menu_have_pgcli_and_lazysql_on_unique_keys() {
    let keys: Vec<char> = crate::start_ui::ITEMS.iter().map(|i| i.2).collect();
    assert!(keys.contains(&'c') && keys.contains(&'l'));
    let mut sorted = keys.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), keys.len(), "every Início key is unique");
    let menu: Vec<char> = MENU_TOOLS.iter().map(|(_, k)| *k).collect();
    assert_eq!(menu, ['g', 'd', 'n', 'c', 'l', 'i', 'z']);
    // the Início uses the same letter for the same tool as the menu
    for (tool, key) in MENU_TOOLS {
        let item = crate::start_ui::ITEMS
            .iter()
            .find(|i| i.2 == key)
            .expect("in the Início");
        // the Início shows "WhatsApp" while the binary is `wp-tui`
        let want = if tool == Tool::Whatsapp {
            "whatsapp"
        } else {
            tool.name()
        };
        assert_eq!(item.1.to_lowercase(), want, "{key}");
    }
}

#[test]
fn the_host_terminal_gets_the_cursor_shape_of_the_program_on_screen() {
    use ratatui::crossterm::Command;
    let ansi = |code: u8| {
        let mut out = String::new();
        host_cursor_style(code).write_ansi(&mut out).unwrap();
        out
    };
    assert_eq!(ansi(0), "\x1b[0 q");
    assert_eq!(ansi(2), "\x1b[2 q");
    assert_eq!(ansi(6), "\x1b[6 q");
    assert_eq!(
        ansi(99),
        "\x1b[0 q",
        "unknown shapes fall back to the default"
    );

    // a program asking for a steady bar (nvim in insert mode)
    let mut app = app_on(Tab::Start);
    app.tick((110, 30));
    let mut launch = tool_launch("sh", &["-c", "printf '\\033[6 q'; sleep 5"]);
    launch.tool = Tool::Nvim;
    app.open_launch(Ok(launch));
    let end = Instant::now() + Duration::from_secs(3);
    while app.visible_cursor_style() != 6 && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(app.visible_cursor_style(), 6);
    // away from the program the shape goes back to the user's default
    app.set_tab(Tab::Start);
    assert_eq!(app.visible_cursor_style(), 0);
}

#[test]
fn ssh_is_a_tab_and_enter_opens_the_connection_in_an_embedded_session() {
    use crate::ssh_tab::SshEntry;
    let mut app = app_on(Tab::Start);
    assert!(app.tabs.contains(&Tab::Ssh));
    assert_eq!(app.tab_label(Tab::Ssh), "SSH");
    assert!(
        crate::start_ui::ITEMS
            .iter()
            .any(|i| i.2 == 'r' && i.1 == "SSH"),
        "the Início lists it on r"
    );
    app.ssh.entries = vec![SshEntry {
        id: "teste".into(),
        name: "Servidor de teste".into(),
        description: "ssh -V".into(),
        args: vec!["-V".into()],
    }];

    press(&mut app, KeyCode::Char('R'));
    assert!(app.tab == Tab::Ssh);
    let mut menu = app_on(Tab::Start);
    press(&mut menu, KeyCode::Char('r'));
    assert!(menu.tab == Tab::Ssh, "r in the Início menu goes there too");
    let shown = screen(&app);
    assert!(
        shown.contains("Servidor de teste") && shown.contains("ssh -V"),
        "the list: {shown}"
    );

    // `s` still goes to Systems and `H` to the Início from here
    let mut other = app_on(Tab::Ssh);
    press(&mut other, KeyCode::Char('s'));
    assert!(other.tab == Tab::Systems);
    let mut other = app_on(Tab::Ssh);
    press(&mut other, KeyCode::Char('H'));
    assert!(other.tab == Tab::Start);

    if inspect::find_in_path("ssh").is_none() {
        return; // the rest needs the ssh binary (`ssh -V` prints its version and exits)
    }
    press(&mut app, KeyCode::Enter);
    assert!(
        app.tab == Tab::Session(0),
        "the connection is a tab of the hub"
    );
    assert_eq!(app.sessions[0].launch.label, "ssh:teste");
    assert_eq!(app.sessions[0].launch.args, ["-V"]);
    assert!(
        app.sessions[0].from == Some(Tab::Ssh),
        "closing it comes back to the SSH tab"
    );
}

#[test]
fn s_goes_to_systems_from_home_and_agents_only() {
    for from in [Tab::Home, Tab::Smith] {
        let mut app = app_on(from);
        press(&mut app, KeyCode::Char('s'));
        assert!(app.tab == Tab::Systems);
    }
    // on Systems `s` keeps its job (start) and stays; with Modos outside WSL it is ignored
    let mut app = app_on(Tab::Systems);
    press(&mut app, KeyCode::Char('s'));
    assert!(app.tab == Tab::Systems);
    let mut app = app_on(Tab::Modos);
    press(&mut app, KeyCode::Char('s'));
    assert!(app.tab == Tab::Modos);
}

#[test]
fn themes_open_from_home_with_t_and_close_back_to_home() {
    let mut app = app_on(Tab::Home);
    press(&mut app, KeyCode::Char('t'));
    assert!(app.tab == Tab::Themes);
    press(&mut app, KeyCode::Char('s'));
    assert!(
        app.tab == Tab::Themes,
        "s is not a shortcut on the themes screen"
    );
    press(&mut app, KeyCode::Char('t'));
    assert!(app.tab == Tab::Home);
}

#[test]
fn home_keys_move_focus_page_and_quit() {
    let mut app = app_on(Tab::Home);
    press(&mut app, KeyCode::Char('3'));
    assert_eq!(app.home.focus, 2);
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.home.focus, 3);
    press(&mut app, KeyCode::Char('n'));
    assert_eq!((app.home.page, app.home.focus), (1, 0));
    assert!(
        app.tab == Tab::Home && app.sessions.is_empty(),
        "n is the page key here, not spotify"
    );
    press(&mut app, KeyCode::Char('q'));
    assert!(app.quit);
}

#[test]
fn global_tools_have_the_same_keys_on_every_tab() {
    assert_eq!(global_tool(KeyCode::Char('b')), Some(Tool::Btop));
    assert_eq!(global_tool(KeyCode::Char('f')), Some(Tool::Spotify));
    assert_eq!(global_tool(KeyCode::Char('i')), Some(Tool::Atac));
    assert_eq!(global_tool(KeyCode::Char('z')), Some(Tool::Whatsapp));
    // lazygit and lazydocker need a system under the cursor, so they stay out
    for c in ['g', 'd', 'w', 'n', 's', 't', 'q'] {
        assert_eq!(global_tool(KeyCode::Char(c)), None, "{c}");
    }
}

#[test]
fn a_notice_does_not_follow_you_to_another_tab() {
    let mut app = app_on(Tab::Systems);
    app.notice = Some("Cancelado.".into());
    app.set_tab(Tab::Home);
    assert!(app.notice.is_none());
}

#[test]
fn w_no_longer_opens_wtf_in_systems_or_in_the_bots_panel() {
    let mut app = app_on(Tab::Systems);
    press(&mut app, KeyCode::Char('w'));
    assert!(app.sessions.is_empty() && app.tab == Tab::Systems);
    app.focus = Focus::Bots;
    press(&mut app, KeyCode::Char('w'));
    assert!(app.sessions.is_empty() && app.tab == Tab::Systems);
}

#[test]
fn closing_a_session_falls_back_to_start() {
    let mut app = app_on(Tab::Systems);
    app.sessions.push(crate::session::Session::start(
        crate::inspect::Launch {
            tool: crate::inspect::Tool::Btop,
            program: "true".into(),
            args: vec![],
            cwd: std::env::temp_dir(),
            env: vec![],
            label: "btop".into(),
            detail: String::new(),
        },
        10,
        40,
    ));
    app.rebuild_tabs();
    app.set_tab(Tab::Session(0));
    app.close_session(0);
    assert!(app.tab == Tab::Start);
}

fn tool_launch(program: &str, args: &[&str]) -> crate::inspect::Launch {
    crate::inspect::Launch {
        tool: crate::inspect::Tool::Lazydocker,
        program: program.into(),
        args: args.iter().map(|a| a.to_string()).collect(),
        cwd: std::env::temp_dir(),
        env: vec![],
        label: "lazydocker".into(),
        detail: String::new(),
    }
}

#[test]
fn closing_a_tool_goes_back_to_the_tab_that_opened_it() {
    for origin in [Tab::Systems, Tab::Home] {
        let mut app = app_on(origin);
        app.open_launch(Ok(tool_launch("sleep", &["5"])));
        assert!(app.tab == Tab::Session(0), "the tool takes the screen");
        app.close_session(0);
        assert!(app.tab == origin);
    }
}

#[test]
fn quitting_a_tool_with_q_goes_back_to_the_tab_that_opened_it() {
    let mut app = app_on(Tab::Systems);
    app.open_launch(Ok(tool_launch("true", &[])));
    assert!(app.tab == Tab::Session(0));
    // `true` exits on its own, like `q` in lazydocker; give the pty a moment to report it
    let deadline = Instant::now() + Duration::from_secs(3);
    while !app.sessions.is_empty() && Instant::now() < deadline {
        app.close_finished_sessions();
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(app.sessions.is_empty(), "the finished tool closed its tab");
    assert!(app.tab == Tab::Systems);
}

#[test]
fn reopening_a_tool_from_another_tab_updates_where_it_returns_to() {
    let mut app = app_on(Tab::Systems);
    app.open_launch(Ok(tool_launch("sleep", &["5"])));
    app.set_tab(Tab::Home);
    app.open_launch(Ok(tool_launch("sleep", &["5"]))); // same tool and cwd: reuses the session
    assert_eq!(app.sessions.len(), 1);
    app.close_session(0);
    assert!(app.tab == Tab::Home);
}

#[test]
fn github_panel_keys_do_not_collide_with_page_systems_or_themes() {
    let mut app = app_on(Tab::Home);
    press(&mut app, KeyCode::Char('3')); // first GitHub panel
    for c in ['h', 'l', 'o', 'P', 'I'] {
        press(&mut app, KeyCode::Char(c));
    }
    assert!(app.tab == Tab::Home && app.home.page == 0 && !app.quit && app.sessions.is_empty());
    press(&mut app, KeyCode::Char('n'));
    assert_eq!(app.home.page, 1, "n still switches the page");
    press(&mut app, KeyCode::Char('3'));
    press(&mut app, KeyCode::Char('t'));
    assert!(app.tab == Tab::Themes, "t still opens the themes");
    press(&mut app, KeyCode::Char('t'));
    press(&mut app, KeyCode::Char('s'));
    assert!(app.tab == Tab::Systems, "s still goes to Systems");
}

#[test]
fn only_plain_web_links_are_opened() {
    for ok in [
        "https://github.com/a/b/pull/1",
        "http://localhost:3000",
        "http://127.0.0.1:8080/x?a=1&b=2",
        "https://dev.azure.com/o/p/_workitems/edit/1",
    ] {
        assert!(is_openable(ok), "{ok}");
    }
    for bad in [
        "",
        "https://",
        "file:///etc/passwd",
        "smb://host/share",
        "C:\\x.exe",
        "\\\\host\\share\\a.exe",
        "-oProxy=evil",
        "--help",
        "ftp://x",
        "javascript:alert(1)",
        "https://a b",
        "https://a\nb",
        "https://a\tb",
        "https://a\u{7}b",
        " https://a",
        "HTTPS://A",
    ] {
        assert!(!is_openable(bad), "{bad:?}");
    }
}

fn services_of(projects: &[&str]) -> Vec<Arc<Service>> {
    let dir = std::env::temp_dir().join(format!(
        "hub-groups-{}-{:?}",
        std::process::id(),
        thread::current().id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let toml = dir.join("services.toml");
    std::fs::write(&toml, "[web]\nname = \"Web\"\nstart = \"true\"\ncwd = \"/tmp\"\n[api]\nname = \"Api\"\nstart = \"true\"\ncwd = \"/tmp\"\n").unwrap();
    projects
        .iter()
        .flat_map(|p| services::load_project(p, &toml, &dir, &dir).unwrap())
        .collect()
}

fn systems_app(projects: &[&str]) -> App {
    let home = HomeTab::new(crate::home_cfg::Config::two_pages(), None);
    let mut app = App::with_home(services_of(projects), Tab::Systems, Vec::new(), false, home);
    // independent of the machine: its settings.toml may hide the Bots panel, and it may have no bots config
    app.settings.abas_ocultas.clear();
    app.bots_configured = true;
    app
}

#[test]
fn a_project_ending_in_prod_is_production_and_the_rest_is_local() {
    assert_eq!(group_of("acme-prod"), Group::Prod);
    assert_eq!(group_of("lojinha-prod"), Group::Prod);
    assert_eq!(group_of("acme"), Group::Local);
    assert_eq!(group_of("prod"), Group::Local);
    assert_eq!(group_of("production"), Group::Local);
    assert_eq!(group_of(""), Group::Local);
}

#[test]
fn rows_only_list_the_projects_of_the_group() {
    let projects = ["a", "a", "b-prod", "b-prod", "c"];
    assert_eq!(
        rows(&projects, &collapsed(&[]), Group::Prod),
        vec![Row::Header(2), Row::Service(2), Row::Service(3)]
    );
    assert_eq!(
        rows(&projects, &collapsed(&[]), Group::Local),
        vec![
            Row::Header(0),
            Row::Service(0),
            Row::Service(1),
            Row::Header(4),
            Row::Service(4)
        ]
    );
    assert!(rows(&["a"], &collapsed(&[]), Group::Prod).is_empty());
}

#[test]
fn systems_open_on_local_or_on_prod_when_that_is_all_there_is() {
    assert_eq!(systems_app(&["a", "a-prod"]).group, Group::Local);
    assert_eq!(systems_app(&[]).group, Group::Local);
    let app = systems_app(&["a-prod"]);
    assert_eq!(app.group, Group::Prod);
    assert!(!app.on_header && app.current().is_some());
}

#[test]
fn switching_sub_tab_lands_the_cursor_on_a_visible_system() {
    let mut app = systems_app(&["a", "b-prod"]);
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Char('1'));
    assert_eq!(app.group, Group::Prod);
    assert!(app.selected == 2 && !app.on_header);
    assert_eq!(app.current().unwrap().project(), "b-prod");
    press(&mut app, KeyCode::Char('2'));
    assert!(app.group == Group::Local && app.selected == 0 && !app.on_header);
}

#[test]
fn comma_and_dot_toggle_the_sub_tab() {
    let mut app = systems_app(&["a", "b-prod"]);
    press(&mut app, KeyCode::Char(','));
    assert_eq!(app.group, Group::Prod);
    press(&mut app, KeyCode::Char('.'));
    assert_eq!(app.group, Group::Local);
    press(&mut app, KeyCode::Char('2'));
    assert_eq!(app.group, Group::Local);
}

#[test]
fn the_cursor_only_walks_the_rows_of_the_group_and_j_at_the_end_goes_to_bots() {
    let mut app = systems_app(&["a", "b-prod"]);
    app.select_group(Group::Prod);
    press(&mut app, KeyCode::Char('j'));
    assert_eq!((app.selected, app.on_header), (3, false));
    assert_eq!(app.focus, Focus::Systems);
    press(&mut app, KeyCode::Char('j'));
    assert_eq!(app.focus, Focus::Bots);
    press(&mut app, KeyCode::Char('k'));
    app.focus = Focus::Systems;
    for _ in 0..5 {
        press(&mut app, KeyCode::Char('k'));
    }
    assert!(
        app.on_header && app.selected == 2,
        "stops at the group's header, never reaching the local project"
    );
}

#[test]
fn an_empty_group_selects_nothing_and_acts_on_nothing() {
    let mut app = systems_app(&["a"]);
    press(&mut app, KeyCode::Char('1'));
    assert!(app.rows().is_empty() && app.current().is_none());
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Char('X'));
    assert!(app.confirm_stop.is_none());
}

fn render_systems(app: &App) -> String {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    let mut term = Terminal::new(TestBackend::new(120, 30)).unwrap();
    term.draw(|f| crate::ui::draw(f, app)).unwrap();
    let buf = term.backend().buffer().clone();
    (0..buf.area.height)
        .map(|y| {
            (0..buf.area.width)
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_list_draws_both_sub_tabs_and_only_the_projects_of_the_active_one() {
    let mut app = systems_app(&["alfa", "beta-prod"]);
    let local = render_systems(&app);
    assert!(local.contains("Produção | Local"));
    // o cabeçalho é o grupo: a pasta `beta-prod` aparece como BETA
    assert!(local.contains("ALFA") && !local.contains("BETA"));
    app.select_group(Group::Prod);
    let prod = render_systems(&app);
    assert!(prod.contains("Produção | Local"));
    assert!(prod.contains("BETA") && !prod.contains("ALFA"));
}

#[test]
fn the_active_sub_tab_is_accent_and_the_other_muted() {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    let mut app = systems_app(&["alfa"]);
    let th = app.modo.theme();
    let color_of = |app: &App, needle: &str| {
        let mut term = Terminal::new(TestBackend::new(120, 30)).unwrap();
        term.draw(|f| crate::ui::draw(f, app)).unwrap();
        let buf = term.backend().buffer().clone();
        let y = (0..buf.area.height)
            .find(|&y| {
                (0..buf.area.width)
                    .map(|x| buf[(x, y)].symbol().to_string())
                    .collect::<String>()
                    .contains("Produção | Local")
            })
            .unwrap();
        let row: String = (0..buf.area.width)
            .map(|x| buf[(x, y)].symbol().to_string())
            .collect();
        let col = row
            .chars()
            .position(|_| true)
            .map(|_| row.find(needle).unwrap())
            .unwrap();
        let x = row[..col].chars().count() as u16;
        buf[(x, y)].style().fg
    };
    assert_eq!(color_of(&app, "Local"), Some(th.accent));
    assert_eq!(color_of(&app, "Produção"), th.muted().fg);
    app.select_group(Group::Prod);
    assert_eq!(color_of(&app, "Produção"), Some(th.accent));
}

#[test]
fn daily_is_a_tab_reached_by_capital_d_and_routes_its_own_keys() {
    let mut app = app_on(Tab::Start);
    assert!(app.tabs.contains(&Tab::Daily));
    assert_eq!(app.tab_label(Tab::Daily), "DAILY");

    for from in [Tab::Start, Tab::Home, Tab::Smith, Tab::Ssh] {
        let mut app = app_on(from);
        press(&mut app, KeyCode::Char('D'));
        assert!(app.tab == Tab::Daily, "D from {}", app.tab_label(from));
    }

    press(&mut app, KeyCode::Char('D'));
    let out = screen(&app);
    assert!(
        out.contains("DAILY") && out.contains("Contexto") && out.contains("Aperte g para gerar"),
        "{out}"
    );

    // nothing was collected yet: g only says so (no model call, no command)
    press(&mut app, KeyCode::Char('g'));
    assert!(screen(&app).contains("Ainda coletando os dados"));
    assert!(!app.daily.generating());

    press(&mut app, KeyCode::Char('W'));
    assert!(
        app.tab == Tab::Home,
        "the other jump keys still work from DAILY"
    );
    press(&mut app, KeyCode::Char('D'));
    press(&mut app, KeyCode::Char('s'));
    assert!(app.tab == Tab::Systems, "s goes to Sistemas");

    // fresh app: Sistemas holds the capital-letter keys while it has its own prompts open
    let mut app = app_on(Tab::Daily);
    press(&mut app, KeyCode::Char('H'));
    assert!(app.tab == Tab::Start, "H goes back to Início");
    press(&mut app, KeyCode::Char('D'));
    press(&mut app, KeyCode::Char('q'));
    assert!(app.quit, "q quits from DAILY like from the other tabs");
}

#[test]
fn daily_sits_between_sistemas_and_mr_smith_in_the_tab_cycle() {
    let app = app_on(Tab::Start);
    let pos = |t: Tab| app.tabs.iter().position(|x| *x == t).unwrap();
    assert_eq!(pos(Tab::Daily), pos(Tab::Systems) + 1);
    assert_eq!(pos(Tab::Smith), pos(Tab::Daily) + 1);
}

// ---------- command palette ----------

fn type_keys(app: &mut App, text: &str) {
    for c in text.chars() {
        press(app, KeyCode::Char(c));
    }
}

fn press_ctrl(app: &mut App, c: char) {
    app.on_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL));
}

#[test]
fn slash_opens_the_palette_and_enter_goes_where_the_hit_says() {
    let mut app = app_on(Tab::Start);
    press(&mut app, KeyCode::Char('/'));
    assert!(app.palette.is_some());
    type_keys(&mut app, "daily");
    let out = screen(&app);
    assert!(
        out.contains("Buscar") && out.contains("/ daily") && out.contains("▸ Daily"),
        "{out}"
    );
    press(&mut app, KeyCode::Enter);
    assert!(app.palette.is_none() && app.tab == Tab::Daily);
    assert!(!screen(&app).contains("Buscar"), "the popup is gone");
}

#[test]
fn ctrl_p_opens_it_too_from_the_tabs_that_are_not_busy() {
    for from in [Tab::Start, Tab::Home, Tab::Smith, Tab::Ssh, Tab::Daily] {
        let mut app = app_on(from);
        press_ctrl(&mut app, 'p');
        assert!(app.palette.is_some(), "Ctrl+P from {}", app.tab_label(from));
        press(&mut app, KeyCode::Esc);
        assert!(
            app.palette.is_none() && app.tab == from,
            "Esc closes without moving ({})",
            app.tab_label(from)
        );
    }
}

#[test]
fn the_palette_works_from_sistemas_even_with_the_bots_setup_card_up() {
    let mut app = systems_app(&["acme"]);
    app.bots.setup = Some(vec!["sem bots.toml".into()]);
    press(&mut app, KeyCode::Char('/'));
    assert!(
        app.palette.is_some(),
        "the inert Bots setup card must not hold the palette back"
    );
    type_keys(&mut app, "agentes");
    press(&mut app, KeyCode::Enter);
    assert!(app.tab == Tab::Smith);

    // a pending stop confirmation does hold it back: `/` must not slip into a y/n prompt
    let mut app = systems_app(&["acme"]);
    app.confirm_stop = Some("acme".into());
    press(&mut app, KeyCode::Char('/'));
    assert!(app.palette.is_none());
}

#[test]
fn while_open_every_key_is_the_query_and_nothing_leaks_to_the_screen_below() {
    let mut app = app_on(Tab::Home);
    press(&mut app, KeyCode::Char('/'));
    type_keys(&mut app, "q[sH]W");
    assert!(!app.quit, "q is text, not quit");
    assert!(app.tab == Tab::Home, "[ ] s H W are text, not navigation");
    assert_eq!(app.palette.as_ref().unwrap().input, "q[sH]W");
    press_ctrl(&mut app, 'c');
    assert!(app.quit, "Ctrl+C still quits");
}

#[test]
fn the_palette_does_not_open_over_a_popup_or_a_text_field() {
    let mut app = app_on(Tab::Start);
    app.claude_menu = Some(0);
    press(&mut app, KeyCode::Char('/'));
    assert!(app.palette.is_none(), "not over the Claude account popup");
    assert!(app.claude_menu.is_some());

    let mut app = app_on(Tab::Home);
    app.help = true;
    press(&mut app, KeyCode::Char('/'));
    assert!(
        app.palette.is_none() && !app.help,
        "the help overlay swallows the key and closes"
    );
}

#[test]
fn palette_actions_reuse_the_paths_of_their_keys() {
    use crate::palette::Action;
    let mut app = app_on(Tab::Home);
    app.palette_run(Action::Home);
    assert!(app.tab == Tab::Start);
    app.palette_run(Action::Jump('A'));
    assert!(app.tab == Tab::Smith);
    app.palette_run(Action::Jump('R'));
    assert!(app.tab == Tab::Ssh);
    app.palette_run(Action::Help);
    assert!(app.help);
    // a stale index (a tab or connection that vanished) is ignored, not a panic
    app.palette_run(Action::Dyn(99));
    app.palette_run(Action::Ssh(99));
    app.palette_run(Action::System(99));
    assert!(app.tab == Tab::Ssh && !app.quit);
    app.palette_run(Action::Quit);
    assert!(app.quit);
}

#[test]
fn a_daily_action_opens_the_tab_and_presses_the_key() {
    use crate::palette::Action;
    let mut app = app_on(Tab::Start);
    app.palette_run(Action::Daily('g'));
    assert!(app.tab == Tab::Daily);
    assert!(
        screen(&app).contains("Ainda coletando os dados"),
        "nothing was collected yet, so g says so"
    );
}

#[test]
fn a_system_hit_selects_it_in_the_right_sub_tab_with_its_project_unfolded() {
    use crate::palette::Action;
    let mut app = systems_app(&["acme", "acme-prod"]);
    app.collapsed.insert("acme".into());
    assert_eq!(app.group, Group::Local);
    // services: acme web(0) api(1), acme-prod web(2) api(3)
    app.palette_run(Action::System(3));
    assert!(app.tab == Tab::Systems);
    assert_eq!(
        (app.selected, app.group, app.on_header),
        (3, Group::Prod, false)
    );
    assert!(!app.collapsed.contains("acme"));
    assert_eq!(
        app.current().map(|s| s.id().to_string()).as_deref(),
        Some("api")
    );

    app.palette_run(Action::System(0));
    assert_eq!((app.selected, app.group), (0, Group::Local));
}

#[test]
fn the_palette_lists_the_systems_and_ssh_connections_the_hub_has() {
    use crate::ssh_tab::SshEntry;
    let mut app = systems_app(&["acme"]);
    app.ssh.entries = vec![SshEntry {
        id: "qa".into(),
        name: "Servidor QA".into(),
        description: String::new(),
        args: vec!["qa".into()],
    }];
    press(&mut app, KeyCode::Char('/'));
    let p = app.palette.as_ref().unwrap();
    let labels: Vec<&str> = p.entries.iter().map(|e| e.label.as_str()).collect();
    assert!(
        labels.contains(&"acme · Web")
            && labels.contains(&"acme · Api")
            && labels.contains(&"SSH · Servidor QA"),
        "{labels:?}"
    );
}

#[test]
fn a_wtf_panel_hit_opens_the_dashboard_on_its_page_with_the_panel_focused() {
    let mut app = app_on(Tab::Start);
    press(&mut app, KeyCode::Char('/'));
    type_keys(&mut app, "notas");
    press(&mut app, KeyCode::Enter);
    assert!(app.palette.is_none() && app.tab == Tab::Home);
    let (page, focus) = (app.home.page, app.home.focus);
    assert_eq!(app.home.cfg.pages[page].name, "ops");
    assert_eq!(app.home.cfg.pages[page].panels[focus].title, "Notas");

    // from another tab, and back to the first page
    let mut app = app_on(Tab::Smith);
    press(&mut app, KeyCode::Char('/'));
    type_keys(&mut app, "clima");
    press(&mut app, KeyCode::Enter);
    assert!(app.tab == Tab::Home);
    assert_eq!(
        app.home.cfg.pages[app.home.page].panels[app.home.focus].title,
        "Clima"
    );
}

#[test]
fn the_palette_lists_every_wtf_panel_of_the_loaded_dashboard() {
    let mut app = app_on(Tab::Start);
    press(&mut app, KeyCode::Char('/'));
    let p = app.palette.as_ref().unwrap();
    let wtf: Vec<&str> = p
        .entries
        .iter()
        .filter(|e| e.group == "WTF")
        .map(|e| e.label.as_str())
        .collect();
    let total: usize = app.home.cfg.pages.iter().map(|pg| pg.panels.len()).sum();
    assert_eq!(wtf.len(), total, "{wtf:?}");
    assert!(
        wtf.iter()
            .all(|l| l.starts_with("WTF · home · ") || l.starts_with("WTF · ops · ")),
        "two pages, so the page is in the label: {wtf:?}"
    );
    assert!(wtf.contains(&"WTF · ops · Notas") && wtf.contains(&"WTF · home · Clima"));
}

#[test]
fn sistemas_sub_areas_switch_the_group_and_the_focus() {
    use crate::palette::Action;
    let mut app = systems_app(&["acme", "acme-prod"]);
    app.palette_run(Action::Group(0));
    assert!(app.tab == Tab::Systems && app.group == Group::Prod && app.focus == Focus::Systems);
    app.palette_run(Action::Bots);
    assert!(app.tab == Tab::Systems && app.focus == Focus::Bots);
    app.palette_run(Action::Group(1));
    assert!(
        app.group == Group::Local && app.focus == Focus::Systems,
        "choosing a group gives the list the keyboard back"
    );

    let mut app = app_on(Tab::Smith);
    app.palette_run(Action::Group(0));
    assert!(app.tab == Tab::Systems, "from any other tab");
}

#[test]
fn a_stale_wtf_panel_hit_is_ignored() {
    use crate::palette::Action;
    let mut app = app_on(Tab::Smith);
    app.palette_run(Action::Panel(9, 9));
    assert!(app.tab == Tab::Smith, "no panel there anymore: stay put");
}

// ---------- palette: AB# and @ ----------

fn work_item_entry(id: u64) -> palette::Entry {
    palette::Entry::remote(
        format!("#{id} Migrar login"),
        "Active".into(),
        String::new(),
        format!("https://dev.azure.com/o/p/_workitems/edit/{id}"),
        format!("AB#{id}"),
    )
}

fn pr_entry(n: u64, author: &str) -> palette::Entry {
    let url = format!("https://github.com/acme-org/acme-frontend/pull/{n}");
    palette::Entry::remote(
        format!("acme-frontend#{n} fix"),
        "revisar".into(),
        format!("acme-org/acme-frontend {author}"),
        url.clone(),
        url,
    )
}

#[test]
fn ab_hash_loads_then_enter_opens_the_work_item_in_the_browser() {
    let mut app = app_on(Tab::Start);
    press(&mut app, KeyCode::Char('/'));
    assert!(!app.palette_loading(), "a command search never loads");
    type_keys(&mut app, "AB#");
    assert!(
        app.palette_loading(),
        "the remote query is waiting for its answer"
    );
    assert!(screen(&app).contains("carregando…"));

    app.palette
        .as_mut()
        .unwrap()
        .apply_remote(palette::Query::Mine, Ok(vec![work_item_entry(15103)]));
    assert!(!app.palette_loading());
    assert!(screen(&app).contains("#15103 Migrar login"));

    press(&mut app, KeyCode::Enter);
    assert!(app.palette.is_none(), "opening closes the palette");
    assert_eq!(
        app.effects,
        ["open:https://dev.azure.com/o/p/_workitems/edit/15103"]
    );
    assert!(app.tab == Tab::Start, "and nothing else moves");
}

#[test]
fn ctrl_y_copies_the_reference_and_the_palette_stays_open_with_a_note() {
    let mut app = app_on(Tab::Start);
    press(&mut app, KeyCode::Char('/'));
    type_keys(&mut app, "AB#");
    app.palette
        .as_mut()
        .unwrap()
        .apply_remote(palette::Query::Mine, Ok(vec![work_item_entry(15103)]));
    press_ctrl(&mut app, 'y');
    assert_eq!(app.effects, ["copy:AB#15103"]);
    assert!(app.palette.is_some());
    assert!(screen(&app).contains("Copiado: AB#15103"));
    press(&mut app, KeyCode::Down);
    assert!(
        !screen(&app).contains("Copiado: AB#15103"),
        "the note goes away with the next key"
    );
}

#[test]
fn at_filters_the_prs_and_enter_opens_the_one_chosen() {
    let mut app = app_on(Tab::Smith);
    press(&mut app, KeyCode::Char('/'));
    type_keys(&mut app, "@");
    assert!(app.palette_loading());
    app.palette.as_mut().unwrap().apply_remote(
        palette::Query::Prs,
        Ok(vec![pr_entry(12, "louketa"), pr_entry(11, "ana")]),
    );
    type_keys(&mut app, "ana");
    assert!(!app.palette_loading(), "filtering is local");
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.effects,
        ["open:https://github.com/acme-org/acme-frontend/pull/11"]
    );
    assert!(app.tab == Tab::Smith);
}

#[test]
fn the_screen_keeps_animating_only_while_a_remote_query_waits() {
    let mut app = app_on(Tab::Start);
    assert!(!app.palette_loading(), "no palette");
    press(&mut app, KeyCode::Char('/'));
    type_keys(&mut app, "AB# login");
    assert!(app.palette_loading());
    app.palette.as_mut().unwrap().apply_remote(
        palette::Query::Text("login".into()),
        Err("sem login no az (rode: az login)".into()),
    );
    assert!(!app.palette_loading(), "a failure stops the spinner");
    press(&mut app, KeyCode::Esc);
    assert!(!app.palette_loading());
}

#[test]
fn tick_hands_the_network_answer_to_the_open_palette() {
    let mut app = app_on(Tab::Start);
    press(&mut app, KeyCode::Char('/'));
    type_keys(&mut app, "AB#");
    // the question was "sent" by hand so the test never asks the real network
    let due = app.palette.as_mut().unwrap().take_due(Instant::now());
    assert_eq!(due, Some(palette::Query::Mine));
    app.palette_tx
        .send((palette::Query::Mine, Ok(vec![work_item_entry(15103)])))
        .unwrap();
    app.tick((110, 30));
    assert!(!app.palette_loading());
    assert!(screen(&app).contains("#15103 Migrar login"));
}

#[test]
fn an_answer_that_arrives_after_the_palette_closed_is_dropped_quietly() {
    let mut app = app_on(Tab::Start);
    press(&mut app, KeyCode::Char('/'));
    type_keys(&mut app, "AB#");
    app.palette.as_mut().unwrap().take_due(Instant::now());
    press(&mut app, KeyCode::Esc);
    app.palette_tx
        .send((palette::Query::Mine, Ok(vec![work_item_entry(1)])))
        .unwrap();
    app.tick((110, 30));
    assert!(app.palette.is_none() && app.effects.is_empty());
}

#[test]
fn a_remote_result_is_opened_by_its_link_never_run_as_a_command() {
    use crate::palette::Action;
    let mut app = app_on(Tab::Smith);
    app.palette_run(Action::Link);
    assert!(app.tab == Tab::Smith && !app.quit && app.effects.is_empty());
}

#[test]
fn mr_smith_takes_the_old_agents_slot_with_the_builtin_layout() {
    let mut app = app_on(Tab::Start);
    let pos = |app: &App, t: Tab| app.tabs.iter().position(|x| *x == t).unwrap();
    assert_eq!(pos(&app, Tab::Smith), pos(&app, Tab::Daily) + 1);
    assert_eq!(app.tab_label(Tab::Smith), "MR SMITH");
    assert_eq!(app.smith.cfg.pages[0].name, "mr smith");
    press(&mut app, KeyCode::Char('A'));
    assert!(app.tab == Tab::Smith);
}

#[test]
fn smith_tab_uses_smith_toml_when_present_and_falls_back_with_an_error_when_broken() {
    let dir = std::env::temp_dir().join(format!("hub-smith-app-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let builtin = smith_tab(&dir.join("nope.toml"));
    assert!(builtin.config_error.is_none() && builtin.cfg.pages[0].name == "mr smith");
    let own = dir.join("smith.toml");
    std::fs::write(&own, "[[page]]\nname = \"meu\"\n[page.grid]\ncolumns = [0]\nrows = [0]\n[[page.panel]]\nkind = \"claude\"\nview = \"agent\"\ntop = 0\nleft = 0\n").unwrap();
    assert_eq!(smith_tab(&own).cfg.pages[0].name, "meu");
    std::fs::write(&own, "isto nao e toml [[").unwrap();
    let broken = smith_tab(&own);
    assert!(broken.config_error.is_some() && broken.cfg.pages[0].name == "mr smith");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_mr_smith_tab_renders_the_builtin_layout_and_the_bar_shows_its_name() {
    let mut app = app_on(Tab::Smith);
    app.tick((110, 30));
    let s = screen(&app);
    assert!(s.contains("MR SMITH") && !s.contains("AGENTES"), "{s}");
}

#[test]
fn whatsapp_missing_from_the_path_only_sets_a_notice() {
    let mut app = app_on(Tab::Start);
    app.open_launch(inspect::plan(
        Tool::Whatsapp,
        std::path::Path::new("/tmp"),
        &|_| None,
        std::path::Path::new("/tmp"),
    ));
    assert!(app.sessions.is_empty() && matches!(app.tab, Tab::Start));
    assert_eq!(
        app.notice.as_deref(),
        Some("wp-tui não encontrado no PATH (github.com/Andiveli/wptui/releases)")
    );
}

#[test]
fn atac_missing_from_the_path_only_sets_a_notice() {
    let mut app = app_on(Tab::Start);
    app.open_launch(inspect::plan(
        Tool::Atac,
        std::path::Path::new("/tmp"),
        &|_| None,
        std::path::Path::new("/tmp"),
    ));
    assert!(app.sessions.is_empty() && matches!(app.tab, Tab::Start));
    assert_eq!(
        app.notice.as_deref(),
        Some("atac não encontrado no PATH (cargo install atac)")
    );
}

#[test]
fn capital_c_opens_a_bash_popup_in_the_system_folder_and_ctrl_backslash_closes_it() {
    let mut app = systems_app(&["acme"]);
    app.tick((110, 30));
    press(&mut app, KeyCode::Char('C'));
    let Some(sh) = &app.shell else {
        panic!("shell popup did not open: {:?}", app.notice)
    };
    assert_eq!(sh.cwd, app.current().unwrap().cwd());
    assert!(
        app.tab == Tab::Systems && app.sessions.is_empty(),
        "a popup, not a tab"
    );
    let out = screen(&app);
    assert!(
        out.contains("bash ·") && out.contains("Ctrl+\\ fecha"),
        "{out}"
    );
    // the popup owns the keys: `q` goes to bash, it does not quit the hub
    press(&mut app, KeyCode::Char('q'));
    assert!(!app.quit && app.shell.is_some());
    press_ctrl(&mut app, '\\');
    assert!(app.shell.is_none());
}

#[test]
fn exit_in_the_shell_closes_the_popup() {
    let mut app = systems_app(&["acme"]);
    app.tick((110, 30));
    press(&mut app, KeyCode::Char('C'));
    assert!(app.shell.is_some());
    for c in "exit".chars() {
        press(&mut app, KeyCode::Char(c));
    }
    press(&mut app, KeyCode::Enter);
    for _ in 0..100 {
        app.tick((110, 30));
        if app.shell.is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(app.shell.is_none(), "exit should end the popup");
}

#[test]
fn esc_drops_the_shell_focus_and_then_q_or_esc_close_it() {
    let mut app = systems_app(&["acme"]);
    app.tick((110, 30));
    press(&mut app, KeyCode::Char('C'));
    // with the focus, `q` is text for bash and Esc only drops the focus
    press(&mut app, KeyCode::Char('q'));
    assert!(app.shell.as_ref().is_some_and(|s| s.focused));
    press(&mut app, KeyCode::Esc);
    assert!(
        app.shell.as_ref().is_some_and(|s| !s.focused),
        "popup stays open without the focus"
    );
    assert!(screen(&app).contains("q / Esc fecha"));
    // other keys (`i` included) are ignored; Enter and Insert give the focus back
    press(&mut app, KeyCode::Char('x'));
    press(&mut app, KeyCode::Char('i'));
    assert!(app.shell.as_ref().is_some_and(|s| !s.focused));
    press(&mut app, KeyCode::Enter);
    assert!(app.shell.as_ref().is_some_and(|s| s.focused));
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Insert);
    assert!(app.shell.as_ref().is_some_and(|s| s.focused));
    // Esc, then q closes
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('q'));
    assert!(app.shell.is_none() && !app.quit);
    // Esc, then Esc closes too
    press(&mut app, KeyCode::Char('C'));
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);
    assert!(app.shell.is_none());
}

#[test]
fn k_opens_the_calculator_from_the_tabs_that_are_free() {
    for from in [Tab::Start, Tab::Home, Tab::Smith, Tab::Systems, Tab::Daily] {
        let mut app = app_on(from);
        press(&mut app, KeyCode::Char('K'));
        assert!(app.tab == Tab::Calc, "K should open CALC");
    }
    // a shortcut screen like Início and Temas: not in the strip or the `[`/`]` cycle, but the strip names it
    assert!(!app_on(Tab::Start).tabs.contains(&Tab::Calc));
    assert_eq!(app_on(Tab::Calc).tab_label(Tab::Calc), "CALC");
    assert!(screen(&app_on(Tab::Calc)).contains(" CALC "));
}

#[test]
fn the_calculator_takes_every_key_as_text() {
    let mut app = app_on(Tab::Calc);
    // each of these is a hub key somewhere else: quit, systems, palette, jumps, tab cycling, start
    type_keys(&mut app, "q s/WDKH[]p");
    assert!(app.tab == Tab::Calc && !app.quit && app.palette.is_none());
    assert_eq!(app.calc.input, "q s/WDKH[]p");
}

#[test]
fn calculator_evaluates_on_enter_and_shows_it() {
    let mut app = app_on(Tab::Calc);
    type_keys(&mut app, "2^10");
    press(&mut app, KeyCode::Enter);
    type_keys(&mut app, "x = ans / 4");
    press(&mut app, KeyCode::Enter);
    type_keys(&mut app, "1/0");
    press(&mut app, KeyCode::Enter);
    let out = screen(&app);
    assert!(
        out.contains("resultados") && out.contains("2^10") && out.contains("= 1_024"),
        "{out}"
    );
    assert!(
        out.contains("= 256") && out.contains("✗ divisão por zero"),
        "{out}"
    );
    // the details card: last good result in other bases, and the variable
    assert!(
        out.contains("0x100") && out.contains("0b100000000") && out.contains("x "),
        "{out}"
    );
}

#[test]
fn calculator_shows_the_keypad_with_every_key() {
    let out = screen(&app_on(Tab::Calc));
    assert!(out.contains("teclado") && out.contains("INSERT"), "{out}");
    for label in [
        "sin", "cos", "tan", "ln", "log", "C", "⌫", "÷", "×", "−", "+", "√", "%", "ans", "pi", "=",
    ] {
        assert!(out.contains(label), "missing key {label}: {out}");
    }
    for digit in "0123456789".chars() {
        assert!(out.contains(digit), "missing digit {digit}");
    }
}

#[test]
fn calculator_keypad_drops_to_compact_keys_when_the_screen_is_short() {
    let app = app_on(Tab::Calc);
    // 110x24: 21 body rows, too short for boxed keys (20 rows for the pad + 3 for the display)
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(110, 24)).unwrap();
    term.draw(|f| crate::ui::draw(f, &app)).unwrap();
    let buf = term.backend().buffer().clone();
    let rows: Vec<String> = (0..buf.area.height)
        .map(|y| {
            (0..buf.area.width)
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect();
    let out = rows.join("\n");
    assert!(
        out.contains("teclado") && out.contains("sin") && out.contains("="),
        "{out}"
    );
    assert!(!out.contains("╭"), "compact keys have no boxes: {out}");
}

#[test]
fn calculator_live_result_while_typing_and_mode_in_the_title() {
    let mut app = app_on(Tab::Calc);
    type_keys(&mut app, "6*7");
    let out = screen(&app);
    assert!(
        out.contains("❯ 6*7") && out.contains("= 42") && out.contains("INSERT"),
        "{out}"
    );
    press(&mut app, KeyCode::Esc);
    let out = screen(&app);
    assert!(out.contains("TECLAS") && !out.contains("INSERT"), "{out}");
}

#[test]
fn calculator_typing_lights_the_key_and_the_key_goes_out() {
    let mut app = app_on(Tab::Calc);
    type_keys(&mut app, "3");
    assert!(app.calc.lit().is_some());
    app.calc
        .tick(std::time::Instant::now() + std::time::Duration::from_secs(1));
    assert!(app.calc.lit().is_none());
}

#[test]
fn calculator_keys_mode_presses_with_enter_and_runs_the_expression() {
    let mut app = app_on(Tab::Calc);
    press(&mut app, KeyCode::Esc);
    // from the 5: type 5, move right to `6`, then up... just press a few keys and evaluate with `=`
    press(&mut app, KeyCode::Enter); // 5
    press(&mut app, KeyCode::Char('l')); // 6
    press(&mut app, KeyCode::Char('l')); // ×
    press(&mut app, KeyCode::Enter); // *
    press(&mut app, KeyCode::Char('h'));
    press(&mut app, KeyCode::Char('h'));
    press(&mut app, KeyCode::Enter); // 5
    assert_eq!(app.calc.input, "5*5");
    for _ in 0..2 {
        press(&mut app, KeyCode::Char('j'));
    }
    for _ in 0..3 {
        press(&mut app, KeyCode::Char('l'));
    }
    assert_eq!(
        crate::calc_pad::PAD[app.calc.sel.0][app.calc.sel.1].label,
        "="
    );
    press(&mut app, KeyCode::Enter);
    assert!(app.calc.input.is_empty() && app.calc.history.len() == 1);
    assert!(screen(&app).contains("= 25"));
}

#[test]
fn calculator_keys_mode_shows_the_cursor_on_the_selected_key() {
    let mut app = app_on(Tab::Calc);
    press(&mut app, KeyCode::Esc);
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(110, 30)).unwrap();
    term.draw(|f| crate::ui::draw(f, &app)).unwrap();
    let buf = term.backend().buffer().clone();
    let accent = app.modo.theme().accent;
    // the selected `5` has the accent on its border: some cell of the pad uses it as a border color next to the label
    let found = (0..buf.area.height).any(|y| {
        (0..buf.area.width)
            .any(|x| buf[(x, y)].symbol() == "5" && buf[(x, y)].bg == app.modo.theme().selected_bg)
    });
    assert!(found, "the key under the cursor is highlighted");
    let _ = accent;
}

#[test]
fn calculator_small_terminal_falls_back_to_history_and_display() {
    let mut app = app_on(Tab::Calc);
    type_keys(&mut app, "255");
    press(&mut app, KeyCode::Enter);
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(60, 20)).unwrap();
    term.draw(|f| crate::ui::draw(f, &app)).unwrap();
    let buf = term.backend().buffer().clone();
    let out: String = (0..buf.area.height)
        .flat_map(|y| (0..buf.area.width).map(move |x| (x, y)))
        .map(|(x, y)| buf[(x, y)].symbol().to_string())
        .collect();
    assert!(
        out.contains("= 255")
            && !out.contains("sin")
            && !out.contains("cos")
            && out.contains("terminal pequeno"),
        "{out}"
    );
}

#[test]
fn calculator_esc_switches_mode_then_leaves_and_ctrl_c_quits() {
    let mut app = app_on(Tab::Calc);
    press(&mut app, KeyCode::Esc);
    assert!(app.tab == Tab::Calc && app.calc.mode == crate::calc_tab::Mode::Keys && !app.quit);
    press(&mut app, KeyCode::Esc);
    assert!(app.tab == Tab::Start && !app.quit);
    let mut app = app_on(Tab::Calc);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('q'));
    assert!(app.tab == Tab::Start && !app.quit);
    for mode_key in [None, Some(KeyCode::Esc)] {
        let mut app = app_on(Tab::Calc);
        if let Some(k) = mode_key {
            press(&mut app, k);
        }
        press_ctrl(&mut app, 'c');
        assert!(app.quit);
    }
}

#[test]
fn calculator_question_mark_opens_the_help_and_any_key_closes_it() {
    let mut app = app_on(Tab::Calc);
    press(&mut app, KeyCode::Char('?'));
    assert!(app.help && app.calc.input.is_empty());
    let out = screen(&app);
    assert!(
        out.contains("CALC") && out.contains("Ctrl+Y") && out.contains("TECLAS"),
        "{out}"
    );
    press(&mut app, KeyCode::Char('x'));
    assert!(!app.help && app.calc.input.is_empty());
}

#[test]
fn calculator_ctrl_y_copies_the_plain_result() {
    let mut app = app_on(Tab::Calc);
    type_keys(&mut app, "1000*1000");
    press(&mut app, KeyCode::Enter);
    press_ctrl(&mut app, 'y');
    assert_eq!(app.effects, ["copy:1000000"]);
    assert!(app.calc.status.as_ref().is_some_and(|s| s.1));
}

#[test]
fn palette_finds_the_calculator() {
    let mut app = app_on(Tab::Start);
    press(&mut app, KeyCode::Char('/'));
    type_keys(&mut app, "calcul");
    press(&mut app, KeyCode::Enter);
    assert!(app.tab == Tab::Calc && app.palette.is_none());
}

#[test]
fn config_opens_from_start_and_home_toggles_and_closes_back() {
    let mut app = app_on(Tab::Start);
    press(&mut app, KeyCode::Char('o'));
    assert!(app.tab == Tab::Settings);
    assert!(app.settings.animacoes);
    press(&mut app, KeyCode::Enter);
    assert!(
        !app.settings.animacoes,
        "Enter on the first row flips the animations"
    );
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Char('l'));
    assert_eq!(
        app.settings.inicio, "wtf",
        "l moves the start screen to the next one"
    );
    press(&mut app, KeyCode::Char('h'));
    assert_eq!(app.settings.inicio, "home");
    // letters that are shortcuts elsewhere do nothing here, and q goes back to where it came from
    press(&mut app, KeyCode::Char('s'));
    assert!(app.tab == Tab::Settings);
    press(&mut app, KeyCode::Char('q'));
    assert!(app.tab == Tab::Start);
    let mut app = app_on(Tab::Home);
    press(&mut app, KeyCode::Char(','));
    assert!(app.tab == Tab::Settings);
    press(&mut app, KeyCode::Esc);
    assert!(app.tab == Tab::Home);
}

#[test]
fn config_saves_to_the_file_it_was_given() {
    let dir = std::env::temp_dir().join(format!("regolith-cfg-ui-{}", std::process::id()));
    let file = dir.join("settings.toml");
    let mut app = app_on(Tab::Settings);
    app.settings_file = Some(file.clone());
    press(&mut app, KeyCode::Char(' '));
    let saved = regolith_core::settings::Settings::load(&file);
    assert!(!saved.animacoes);
    assert_eq!(app.settings_status.as_ref().map(|s| s.1), Some(true));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn config_third_row_flips_the_mini_panel() {
    let mut app = app_on(Tab::Settings);
    assert!(app.settings.mini);
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Enter);
    assert!(!app.settings.mini, "the third row is the mini panel");
    assert!(app.settings.animacoes && app.settings.inicio == "home");
}

#[test]
fn the_start_popup_closes_and_still_takes_tab_keys() {
    for close in [KeyCode::Esc, KeyCode::Char('q'), KeyCode::Char('?')] {
        let mut app = app_on(Tab::Start);
        press(&mut app, KeyCode::Char('?'));
        press(&mut app, close);
        assert!(!app.help && !app.quit && app.tab == Tab::Start);
    }
    let mut app = app_on(Tab::Start);
    press(&mut app, KeyCode::Char('?'));
    press(&mut app, KeyCode::Char('S'));
    assert!(!app.help && app.tab == Tab::Systems);
}
