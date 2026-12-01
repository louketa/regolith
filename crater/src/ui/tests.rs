use super::*;
use ratatui::Terminal;
use ratatui::backend::TestBackend;

fn render(w: u16, h: u16, tool: &str, detail: &str) -> Vec<String> {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| draw_splash(f, f.area(), tool, detail, &Theme::GPU))
        .unwrap();
    let buf = term.backend().buffer().clone();
    (0..buf.area.height)
        .map(|y| {
            (0..buf.area.width)
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect()
}

#[test]
fn the_card_names_the_tool_and_what_it_opens_and_sits_in_the_middle() {
    let rows = render(60, 15, "lazygit", "repo /home/x/crater");
    let at = |needle: &str| rows.iter().position(|r| r.contains(needle));
    let (name_row, detail_row) = (
        at("abrindo lazygit").expect("tool name"),
        at("repo /home/x/crater").expect("detail"),
    );
    assert!(detail_row > name_row);
    assert!(
        (5..=9).contains(&name_row),
        "vertically centered, got row {name_row}"
    );
    let col = rows[name_row].find("abrindo").unwrap();
    assert!(col > 10 && col < 40, "horizontally centered, got col {col}");
}

#[test]
fn a_long_detail_is_cut_to_fit_and_a_tiny_area_does_not_panic() {
    let long = "repo /very/long/path/".repeat(10);
    let rows = render(40, 12, "lazydocker", &long);
    assert!(rows.iter().all(|r| r.chars().count() <= 40));
    assert!(rows.iter().any(|r| r.contains('…')), "cut with an ellipsis");
    render(8, 2, "btop", "monitor"); // smaller than the card
}

#[test]
fn an_unfocused_panel_dims_its_border_and_title() {
    let corner = |focused: bool| {
        let mut term = Terminal::new(TestBackend::new(20, 4)).unwrap();
        term.draw(|f| f.render_widget(panel_for("Bots", &Theme::GPU, focused), f.area()))
            .unwrap();
        let buf = term.backend().buffer().clone();
        (buf[(0, 0)].style().fg, buf[(2, 0)].style().fg)
    };
    let th = Theme::GPU;
    assert_eq!(corner(true), (Some(th.accent), Some(th.accent2)));
    assert_eq!(corner(false), (th.muted().fg, th.muted().fg));
}

fn modos_app(wsl: bool) -> crate::app::App {
    crate::app::App::with_env(Vec::new(), Tab::Modos, Vec::new(), wsl)
}

fn draw_app(app: &crate::app::App) -> String {
    let mut term = Terminal::new(TestBackend::new(110, 30)).unwrap();
    term.draw(|f| draw(f, app)).unwrap();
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

fn press(app: &mut crate::app::App, code: ratatui::crossterm::event::KeyCode) {
    app.on_key(ratatui::crossterm::event::KeyEvent::from(code));
}

#[test]
fn modos_outside_wsl_is_a_tab_with_a_collapsed_404_that_expands() {
    use ratatui::crossterm::event::KeyCode;
    let mut app = modos_app(false);
    assert!(app.tabs.contains(&Tab::Modos));
    assert!(app.tab == Tab::Modos);

    let s = draw_app(&app);
    assert!(
        s.contains("MODOS") && s.contains("SISTEMAS"),
        "tab strip: {s}"
    );
    assert!(s.contains("█  █  ███  █  █"), "the 404 art: {s}");
    assert!(
        s.contains("exibir mensagem original") && !s.contains("nvlock"),
        "collapsed: {s}"
    );
    assert!(
        !s.contains("ECONOMIA") && !s.contains("MODO GPU"),
        "no GPU screen: {s}"
    );

    press(&mut app, KeyCode::Enter);
    let s = draw_app(&app);
    assert!(
        s.contains("ocultar mensagem original")
            && s.contains("daemon Windows (nvlock)")
            && s.contains("WSL"),
        "expanded: {s}"
    );
    press(&mut app, KeyCode::Char(' '));
    assert!(!draw_app(&app).contains("nvlock"));
}

#[test]
fn modos_outside_wsl_keeps_tab_switching_and_quit_and_ignores_gpu_keys() {
    use ratatui::crossterm::event::KeyCode;
    let mut app = modos_app(false);
    for k in ['a', 'r', 'X', 'i', 'p', 'h', 'l', 'j'] {
        press(&mut app, KeyCode::Char(k));
    }
    assert!(!app.quit && app.tab == Tab::Modos && !app.modo_error_open);
    press(&mut app, KeyCode::Char(']'));
    assert!(app.tab == Tab::Ssh, "] goes to the next tab (SSH)");
    press(&mut app, KeyCode::Char(']'));
    assert!(app.tab == Tab::Toasts, "then AVISOS");
    press(&mut app, KeyCode::Char(']'));
    assert!(app.tab == Tab::Studio, "CRIAR is the last one");
    press(&mut app, KeyCode::Char(']'));
    assert!(
        app.tab == Tab::Home,
        "] wraps around from the last tab to the first (WTF; Início is not in the cycle)"
    );
    press(&mut app, KeyCode::Char('['));
    assert!(app.tab == Tab::Studio);
    press(&mut app, KeyCode::Char('['));
    press(&mut app, KeyCode::Char('['));
    press(&mut app, KeyCode::Char('['));
    assert!(app.tab == Tab::Modos);
    press(&mut app, KeyCode::Char('['));
    assert!(app.tab == Tab::Smith);
    press(&mut app, KeyCode::Char(']'));

    press(&mut app, KeyCode::Char('?'));
    let s = draw_app(&app);
    assert!(
        s.contains("mostrar / ocultar a mensagem original") && !s.contains("desligar proteção"),
        "{s}"
    );
    press(&mut app, KeyCode::Char('x'));
    assert!(!app.help && !app.quit);

    press(&mut app, KeyCode::Char('q'));
    assert!(app.quit);
}

#[test]
fn modos_outside_wsl_hint_bar_only_lists_working_keys() {
    let s = draw_app(&modos_app(false));
    let last = s.lines().last().unwrap();
    assert!(
        last.contains("mensagem original") && last.contains("aba") && last.contains("sair"),
        "{last}"
    );
    assert!(
        !last.contains("aplicar") && !last.contains("iniciar") && !last.contains("retomada"),
        "{last}"
    );
}

#[test]
fn modos_inside_wsl_still_draws_the_gpu_screen() {
    let s = draw_app(&modos_app(true));
    assert!(
        s.contains("MODO GPU") && s.contains("MODO QWEN") && s.contains("ECONOMIA"),
        "{s}"
    );
    assert!(!s.contains("exibir mensagem original"));
}

#[test]
fn wsl_tab_keys_accept_p_and_c_cedilla_besides_brackets() {
    use ratatui::crossterm::event::KeyCode;
    let mut app = modos_app(true);
    press(&mut app, KeyCode::Char('ç'));
    assert!(app.tab == Tab::Ssh, "ç goes to the next tab");
    press(&mut app, KeyCode::Char('ç'));
    press(&mut app, KeyCode::Char('ç'));
    press(&mut app, KeyCode::Char('ç'));
    assert!(app.tab == Tab::Home, "and wraps to WTF after the last one");
    press(&mut app, KeyCode::Char('p'));
    press(&mut app, KeyCode::Char('p'));
    press(&mut app, KeyCode::Char('p'));
    assert!(app.tab == Tab::Ssh, "p goes back");
    press(&mut app, KeyCode::Char('p'));
    assert!(app.tab == Tab::Modos);
    press(&mut app, KeyCode::Char('['));
    assert!(app.tab == Tab::Smith, "brackets keep working");
    assert_eq!(app.tab_keys(), "p ç");

    let mut native = modos_app(false);
    press(&mut native, KeyCode::Char('ç'));
    press(&mut native, KeyCode::Char('p'));
    assert!(native.tab == Tab::Modos, "outside WSL p and ç do nothing");
    assert_eq!(native.tab_keys(), "[ ]");
}

#[test]
fn the_editor_screen_draws_lists_forms_and_typing() {
    use ratatui::crossterm::event::KeyCode;
    let home = std::env::temp_dir().join(format!("hub-studio-ui-{}", std::process::id()));
    std::fs::create_dir_all(home.join(".config/regolith/configuracoes")).unwrap();
    let mut app = modos_app(false);
    app.tab = Tab::Studio;
    app.studio.open(&home);
    assert!(draw_app(&app).contains("Grupos"));
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Enter);
    assert!(draw_app(&app).contains("Produção"));
    press(&mut app, KeyCode::Enter);
    assert!(draw_app(&app).contains("Entram sozinhos neste modo"));
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('q'));
    assert!(!app.quit && draw_app(&app).contains("Produçãoq"));
}
