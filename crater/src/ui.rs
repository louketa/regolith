use crate::app::{App, Row, Tab, project_label};
use crate::inspect::Tool;
use dynamic::View;
use mod_gpu::Theme;
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, List, ListItem, ListState, Paragraph, Widget, Wrap};
use services::State;

/// Hub-drawn screens take their colors from the active `theme` palette, like the modo screens do.
fn state_style(state: State, th: &Theme) -> (&'static str, &'static str, Color) {
    match state {
        State::Running => ("●", "rodando", th.ok),
        State::Starting => ("◐", "iniciando", th.warn),
        State::Partial => ("◑", "parcial", th.warn),
        State::Stopped => ("○", "parado", th.muted),
        State::Unreachable => ("⊘", "inalcançável", th.bad),
    }
}

/// Like `state_style`, but a read-only system that is up is drawn muted instead of green.
fn status_style(s: &services::Status, th: &Theme) -> (&'static str, &'static str, Color) {
    let (dot, label, color) = state_style(s.state, th);
    match (s.read_only, s.state) {
        (true, State::Running) => (dot, label, th.muted),
        _ => (dot, label, color),
    }
}

/// Bordered panel in the theme colors: accent border, bold accent2 title.
/// Rows of the Bots panel under the systems list (its worker line plus the bordered list).
const BOTS_PANEL_HEIGHT: u16 = 11;

/// `panel`, dimmed while another panel has the keyboard.
pub(crate) fn panel_for(title: &str, th: &Theme, focused: bool) -> Block<'static> {
    if focused {
        return panel(title, th);
    }
    Block::bordered()
        .border_style(th.muted())
        .title(Span::styled(format!(" {title} "), th.muted()))
}

pub(crate) fn panel(title: &str, th: &Theme) -> Block<'static> {
    Block::bordered()
        .border_style(Style::default().fg(th.accent))
        .title(Span::styled(format!(" {title} "), th.bold(th.accent2)))
}

/// `label: value` row with a muted label and a colored value.
fn field(label: &str, value: String, value_style: Style, th: &Theme) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{label}: "), th.muted()),
        Span::styled(value, value_style),
    ])
}

const ART_404: [&str; 5] = [
    "█  █  ███  █  █",
    "█  █  █ █  █  █",
    "████  █ █  ████",
    "   █  █ █     █",
    "   █  ███     █",
];

/// Error fallback of a panel: always a red ASCII 404; the original message hides behind a toggle line.
pub(crate) fn error_404(
    f: &mut Frame,
    area: Rect,
    block: Block<'static>,
    msg: &[String],
    open: bool,
    th: &Theme,
) {
    let inner = block.inner(area);
    f.render_widget(block, area);
    let red = Style::default().fg(th.bad);
    let width = usize::from(inner.width).max(1);
    let text_rows: usize = msg
        .iter()
        .map(|l| l.chars().count().div_ceil(width).max(1))
        .sum();
    let mut lines: Vec<Line> = Vec::new();
    // an open message that does not fit under the art takes the whole panel
    if !open || usize::from(inner.height) >= ART_404.len() + 2 + text_rows {
        lines.extend(
            ART_404
                .iter()
                .map(|l| Line::styled(*l, red.add_modifier(Modifier::BOLD)).centered()),
        );
    }
    let toggle = if open {
        "▾ ocultar mensagem original"
    } else {
        "▸ exibir mensagem original"
    };
    lines.push(Line::styled(toggle, th.muted()).centered());
    if open {
        lines.extend(msg.iter().map(|l| Line::styled(l.clone(), red)));
    }
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

/// MODOS outside WSL: the GPU/QWEN daemon is Windows-only, so the tab is just the 404 card.
fn draw_modos_unavailable(f: &mut Frame, app: &App, th: &Theme) {
    let [tabs, body, help] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(5),
        Constraint::Length(1),
    ])
    .areas(f.area());
    f.render_widget(Paragraph::new(strip(app, th)), tabs);
    let msg = [
        "Modo GPU/QWEN indisponível: depende do daemon Windows (nvlock) e só existe dentro do WSL.".to_string(),
        "Neste Linux nativo nada é lido, enviado nem gravado: sem nvidia-smi, powershell ou /mnt/c.".to_string(),
    ];
    error_404(f, body, panel("MODOS", th), &msg, app.modo_error_open, th);
    let toggle = if app.modo_error_open {
        "ocultar mensagem"
    } else {
        "mensagem original"
    };
    f.render_widget(
        Paragraph::new(key_hints(
            &[
                ("⏎", toggle),
                ("H", "início"),
                (app.tab_keys(), "aba"),
                ("?", "ajuda"),
                ("q", "sair"),
            ],
            th,
        )),
        help,
    );
}

/// Key hints (`j/k mover  s iniciar …`): keys in accent2, descriptions muted.
pub(crate) fn key_hints(hints: &[(&str, &str)], th: &Theme) -> Line<'static> {
    let mut spans = vec![Span::raw(" ")];
    for (key, what) in hints {
        spans.push(Span::styled((*key).to_string(), th.bold(th.accent2)));
        spans.push(Span::styled(format!(" {what}  "), th.muted()));
    }
    Line::from(spans)
}

/// One log line colored by what it says: errors, warnings, success markers and URLs stand out.
fn log_line(line: &str, th: &Theme) -> Line<'static> {
    let l = line.to_lowercase();
    let color = if ["error", "erro", "fatal", "failed", "exception", "panic"]
        .iter()
        .any(|k| l.contains(k))
    {
        th.bad
    } else if l.contains("warn") {
        th.warn
    } else if [
        "finished",
        "compiled",
        "success",
        "running at",
        "ready",
        "listening",
        "started",
    ]
    .iter()
    .any(|k| l.contains(k))
    {
        th.ok
    } else if l.contains("http://") || l.contains("https://") {
        th.accent2
    } else {
        th.text
    };
    Line::styled(line.to_string(), Style::default().fg(color))
}

pub fn draw(f: &mut Frame, app: &App) {
    draw_tab(f, app);
    if let Some(sh) = &app.shell {
        crate::shell_ui::draw(f, sh, &app.modo.theme());
    }
    if let Some(p) = &app.palette {
        crate::palette_ui::draw(f, p, &app.modo.theme());
    }
    if app.help {
        // the Início has its own popup: a launcher with every app and tab
        if matches!(app.tab, Tab::Start) {
            crate::start_ui::draw_menu(f, &app.modo.theme(), app.start_sel, app.tab_keys());
        } else {
            draw_help(f, app);
        }
    }
}

fn draw_tab(f: &mut Frame, app: &App) {
    let th = app.modo.theme();
    match app.tab {
        Tab::Themes => return draw_themes(f, app, &th),
        Tab::Start => return crate::start_ui::draw(f, app, &th),
        Tab::Home => return crate::home_ui::draw(f, app, &th),
        Tab::Smith => return crate::home_ui::draw_smith(f, app, &th),
        Tab::Ssh => return crate::ssh_ui::draw(f, app, &th),
        Tab::Toasts => return crate::toasts_ui::draw(f, app, &th),
        Tab::Prospect => return crate::prospect_ui::draw(f, app, &th),
        Tab::Brain => return crate::brain_ui::draw(f, app, &th),
        Tab::Daily => return crate::daily_ui::draw(f, app, &th),
        Tab::Calc => return crate::calc_ui::draw(f, app, &th),
        Tab::Studio => return crate::studio_ui::draw(f, app, &th),
        Tab::Settings => return crate::settings_ui::draw(f, app, &th),
        Tab::Modos if !app.wsl => return draw_modos_unavailable(f, app, &th),
        Tab::Modos => {
            // the modo screen draws its own tab strip (with MODOS active); the other tabs follow
            let before: Vec<String> = app
                .tabs
                .iter()
                .take_while(|t| **t != Tab::Modos)
                .map(|t| app.tab_label(*t))
                .collect();
            let after: Vec<String> = app
                .tabs
                .iter()
                .skip_while(|t| **t != Tab::Modos)
                .skip(1)
                .map(|t| app.tab_label(*t))
                .collect();
            let (before, after): (Vec<&str>, Vec<&str>) = (
                before.iter().map(String::as_str).collect(),
                after.iter().map(String::as_str).collect(),
            );
            return mod_gpu::screen::draw(f, f.area(), &app.modo, &before, &after);
        }
        Tab::Dynamic(i) => return draw_dynamic(f, app, i, &th),
        Tab::Session(i) => return draw_session(f, app, i, &th),
        Tab::Systems => {}
    }
    let [tabs, body, help] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(5),
        Constraint::Length(1),
    ])
    .areas(f.area());
    f.render_widget(Paragraph::new(strip(app, &th)), tabs);
    let [left, right] =
        Layout::horizontal([Constraint::Percentage(35), Constraint::Percentage(65)]).areas(body);
    // the bots live in a panel of their own under the systems list (only when there are bots: `App::bots_on`)
    let bots_h = if app.bots_on() { BOTS_PANEL_HEIGHT } else { 0 };
    let [left, bots] =
        Layout::vertical([Constraint::Min(6), Constraint::Length(bots_h)]).areas(left);
    let statuses = app.statuses();

    // One selectable header row per project (folds its systems); `visual` is the cursor's list row.
    let rows = app.rows();
    let visual = app.cursor_row(&rows);
    let spin = spinner();
    let mut items: Vec<ListItem> = Vec::new();
    for row in &rows {
        match *row {
            Row::Header(i) => {
                let project = statuses[i].group_name.as_str();
                let of_project = || {
                    statuses
                        .iter()
                        .enumerate()
                        .filter(|(j, o)| {
                            o.group_name == project
                                && app.group_at(*j) == Some(app.group)
                                && !app.is_hidden(*j)
                        })
                        .map(|(_, o)| o)
                };
                let running = of_project()
                    .filter(|o| !matches!(o.state, State::Stopped | State::Unreachable))
                    .count();
                let total = of_project().count();
                let folded = app.collapsed.contains(project);
                // the project-wide actions (keys P/X) shown as a button: run everything, or stop it once all is up
                let (button, color) = if running == total {
                    ("[X] PARAR TUDO", th.warn)
                } else {
                    ("[P] RODAR TUDO", th.ok)
                };
                let mut spans = vec![
                    Span::styled(if folded { "▸ " } else { "▾ " }, th.muted()),
                    Span::styled(project_label(project).to_uppercase(), th.bold(th.accent2)),
                    Span::styled(format!("  {running}/{total} ativos  "), th.muted()),
                    Span::styled(button, th.bold(color)),
                ];
                if of_project().any(|o| o.activity.is_some()) {
                    spans.push(Span::styled(
                        format!("  {spin}"),
                        Style::default().fg(th.accent),
                    ));
                }
                items.push(ListItem::new(Line::from(spans)));
            }
            Row::Service(i) => {
                let s = &statuses[i];
                let (dot, label, color) = status_style(s, &th);
                // a pending start/stop/ssh answer replaces the dot and label with a spinner
                let (dot, label, color) = match s.activity {
                    Some(activity) => (spin, activity, th.accent),
                    None => (dot, label, color),
                };
                items.push(ListItem::new(Line::from(vec![
                    Span::styled(format!("    {dot} "), Style::default().fg(color)),
                    Span::styled(s.name.clone(), th.text()),
                    Span::styled(format!("  {label}"), Style::default().fg(color)),
                ])));
            }
        }
    }
    let mut list_state = ListState::default().with_selected((!rows.is_empty()).then_some(visual));
    let block = panel_for("Sistemas", &th, !app.in_bots());
    let inner = block.inner(left);
    f.render_widget(block, left);
    let [subtabs, list_area] =
        Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(inner);
    f.render_widget(Paragraph::new(group_strip(app, &th)), subtabs);
    f.render_stateful_widget(
        List::new(items).highlight_style(th.selected()),
        list_area,
        &mut list_state,
    );
    if app.bots_on() {
        crate::bots_ui::draw_panel(f, bots, app, &th, app.in_bots());
    }

    let detail = panel("Detalhes", &th);
    let inner = detail.inner(right);
    f.render_widget(detail, right);
    let Some(status) = statuses.get(app.selected).filter(|_| !rows.is_empty()) else {
        let msg = if statuses.is_empty() {
            "Nenhum sistema no registro."
        } else {
            "Nenhum sistema neste grupo."
        };
        f.render_widget(Paragraph::new(msg).style(th.muted()), inner);
        return;
    };
    if app.on_header {
        let lines = vec![
            Line::styled(
                project_label(&status.group_name).to_uppercase(),
                th.bold(th.accent),
            ),
            Line::styled(
                "Enter/Espaço recolhe ou expande a lista deste projeto; h recolhe, l expande.",
                th.text(),
            ),
            Line::styled("A roda tudo, X para tudo (pede confirmação).", th.muted()),
        ];
        f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
        draw_status_line(f, app, &th, help);
        return;
    }
    let (_, label, color) = status_style(status, &th);
    let mut header = vec![
        Line::styled(status.name.clone(), th.bold(th.accent)),
        Line::styled(status.description.clone(), th.text()),
        field(
            "projeto",
            project_label(&status.group_name).to_string(),
            Style::default().fg(th.accent2),
            &th,
        ),
        field("estado", label.to_string(), th.bold(color), &th),
        field(
            "url",
            status.url.clone(),
            Style::default()
                .fg(th.accent2)
                .add_modifier(Modifier::UNDERLINED),
            &th,
        ),
    ];
    if let Some(err) = &status.error {
        header.push(Line::styled(
            format!("erro: {err}"),
            Style::default().fg(th.bad),
        ));
    }
    let [top, log] = Layout::vertical([
        Constraint::Length(header.len() as u16 + 1),
        Constraint::Min(1),
    ])
    .areas(inner);
    f.render_widget(Paragraph::new(header).wrap(Wrap { trim: false }), top);

    let tail = app
        .current()
        .map(|s| s.log_tail(log.height as usize))
        .unwrap_or_default();
    let tail: Vec<Line> = tail.lines().map(|l| log_line(l, &th)).collect();
    f.render_widget(
        Paragraph::new(tail)
            .wrap(Wrap { trim: false })
            .block(panel("Log", &th)),
        log,
    );

    draw_status_line(f, app, &th, help);
    draw_menu(f, app, &th);
}

/// Braille spinner frame, advancing with the wall clock (the run loop redraws while `App::syncing`).
pub(crate) fn spinner() -> &'static str {
    const FRAMES: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    FRAMES[(ms / 80) as usize % FRAMES.len()]
}

/// `Produção | Local` (the groups of `modos.toml`) header of the Systems list: the group in view in accent, the other muted.
fn group_strip(app: &App, th: &Theme) -> Line<'static> {
    let mut spans = Vec::new();
    for (i, group) in app.groups.list().iter().enumerate() {
        if i > 0 {
            spans.push(Span::styled(" | ", th.muted()));
        }
        let style = if i == app.group.0 {
            th.bold(th.accent)
        } else {
            th.muted()
        };
        spans.push(Span::styled(group.nome.clone(), style));
    }
    Line::from(spans)
}

/// Bottom line of the Systems tab: stop confirmation, sync spinner, notice, or the key hints.
fn draw_status_line(f: &mut Frame, app: &App, th: &Theme, help: Rect) {
    if app.in_bots() {
        f.render_widget(Paragraph::new(crate::bots_ui::footer(&app.bots, th)), help);
        return;
    }
    let waiting = app
        .statuses()
        .iter()
        .filter(|s| s.activity.is_some())
        .count();
    let line = match (&app.confirm_stop, &app.notice) {
        (Some(project), _) => Paragraph::new(format!(
            " Parar TODOS os sistemas de {}? [y/n]",
            project_label(project)
        ))
        .style(Style::default().fg(th.warn)),
        _ if waiting > 0 => Paragraph::new(format!(
            " {} Sincronizando {waiting} sistema(s)…",
            spinner()
        ))
        .style(Style::default().fg(th.accent)),
        (None, Some(notice)) => {
            Paragraph::new(format!(" {notice}")).style(Style::default().fg(th.ok))
        }
        (None, None) => Paragraph::new(key_hints(
            &[
                ("j/k", "mover"),
                ("⏎", "ativar/desativar · recolher"),
                ("h/l", "recolher/expandir"),
                ("1/2 , .", "grupos"),
                ("s", "iniciar"),
                ("x", "parar"),
                ("P/X", "projeto todo"),
                ("o", "navegador"),
                ("m", "abrir em…"),
                ("g", "lazygit"),
                ("d", "lazydocker"),
                ("C", "bash"),
                ("b", "btop"),
                ("f", "spotatui"),
                ("i", "atac"),
                ("z", "whatsapp"),
                ("t", "temas"),
                ("O", "config"),
                ("H", "início"),
                ("Tab", "painel bots"),
                (app.tab_keys(), "aba"),
                ("?", "ajuda"),
                ("q", "sair"),
            ],
            th,
        )),
    };
    f.render_widget(line, help);
}

/// Tab strip for the screens this crate draws itself (everything but the modo tabs).
pub(crate) fn strip(app: &App, th: &Theme) -> Line<'static> {
    let mut spans = Vec::new();
    for tab in &app.tabs {
        let style = if *tab == app.tab {
            Style::default()
                .fg(Color::Black)
                .bg(th.accent)
                .add_modifier(Modifier::BOLD)
        } else {
            th.muted()
        };
        spans.push(Span::styled(format!(" {} ", app.tab_label(*tab)), style));
        spans.push(Span::raw(" "));
    }
    // the themes and calculator screens are not tabs, but the strip still says where we are
    if matches!(app.tab, Tab::Themes | Tab::Calc | Tab::Settings) {
        spans.push(Span::styled(
            format!(" {} ", app.tab_label(app.tab)),
            Style::default()
                .fg(Color::Black)
                .bg(th.accent)
                .add_modifier(Modifier::BOLD),
        ));
    }
    Line::from(spans)
}

/// Keys of the tab on screen, for the `?` overlay: (section title, [(key, what)]).
/// The page key only shows up when the layout has more than one page.
fn with_pages(
    pages: usize,
    mut keys: Vec<(&'static str, &'static str)>,
) -> Vec<(&'static str, &'static str)> {
    if pages > 1 {
        keys.push(("n", "próxima página"));
    }
    keys
}

fn help_sections(app: &App) -> Vec<(&'static str, Vec<(&'static str, &'static str)>)> {
    let global = vec![
        (
            "/ Ctrl+P",
            "buscar qualquer tela, ferramenta, sistema ou ação (a paleta)",
        ),
        (
            "H",
            "voltar ao Início (Início é a tela inicial, fora da barra de abas)",
        ),
        (
            "W S D K A G Q R N",
            "ir direto para WTF / Sistemas / Daily / Calculadora / Mr Smith / GPU / QWEN / SSH / Avisos",
        ),
        (app.tab_keys(), "aba anterior / próxima"),
        ("?", "esta ajuda"),
        ("q", "sair"),
        ("Ctrl+C", "sair"),
    ];
    let tab: (&'static str, Vec<(&'static str, &'static str)>) = match app.tab {
        Tab::Systems if app.in_bots() => (
            "BOTS",
            vec![
                ("Tab", "foco nos Sistemas"),
                ("k no topo", "sobe para os Sistemas"),
                ("j/k", "mover"),
                ("⏎ espaço", "abrir / ligar-desligar"),
                ("J", "jobs do bot"),
                ("e", "enfileirar job echo"),
                ("c", "cancelar job"),
                ("r", "atualizar"),
                ("Esc h", "voltar um nível"),
                ("E", "trocar de ambiente"),
            ],
        ),
        Tab::Systems => (
            "SISTEMAS",
            vec![
                ("Tab", "foco Sistemas / Bots"),
                ("j no fim", "desce para o painel Bots"),
                ("j/k ↑↓", "mover"),
                ("⏎ espaço", "ligar/desligar (no cabeçalho: recolher)"),
                ("h/l ←→", "recolher / expandir o projeto"),
                ("1 / 2", "sub-aba (grupo) pelo número (`,` ou `.` alternam)"),
                ("s / x", "iniciar / parar"),
                ("P / X", "projeto todo (X pede y/n)"),
                ("o", "abrir no navegador"),
                (
                    "m",
                    "abrir em… (lazygit, lazydocker, nvim, pgcli, lazysql, atac, wp-tui)",
                ),
                ("g / d", "lazygit / lazydocker"),
                (
                    "C",
                    "bash em popup na pasta do sistema (Esc tira o foco, então q fecha)",
                ),
                ("b / f / i / z", "btop / spotatui / atac / whatsapp"),
                ("t", "temas"),
            ],
        ),
        // drawn by `start_ui::draw_menu`
        Tab::Start => ("INÍCIO", Vec::new()),
        Tab::Home => (
            "WTF",
            with_pages(
                app.home.cfg.pages.len(),
                vec![
                    ("Tab", "próximo painel (Shift+Tab volta)"),
                    ("1-9", "focar o painel"),
                    ("j/k ↑↓", "rolar / selecionar"),
                    ("PgUp/PgDn", "rolar de 10 em 10"),
                    ("Home/End", "início / fim"),
                    (
                        "⏎ o",
                        "abrir o item selecionado (notícia, work item, URL, PR)",
                    ),
                    ("GitHub", "h/l ←→ troca o repo · o repo · P PRs · I issues"),
                    (
                        "Notícias",
                        "h/l ←→ troca de portal (um por página, dá a volta) · ⏎ o abre a notícia",
                    ),
                    (
                        "Todoist",
                        "⏎ ou v abre a tarefa · o navegador · x conclui · a nova · e título · d descrição · D data (⏎ salva, Esc cancela, Alt+⏎ ou Ctrl+J quebra linha) · r recarrega",
                    ),
                    (
                        "Todoist detalhe",
                        "v ou espaço abre/fecha · j/k PgUp/PgDn rolam · e d D x ⏎ o agem na tarefa aberta",
                    ),
                    ("s", "ir para os Sistemas"),
                    ("b / f / i / z", "btop / spotatui / atac / whatsapp"),
                    ("t", "temas"),
                ],
            ),
        ),
        Tab::Ssh => (
            "SSH",
            vec![
                ("j/k ↑↓", "mover"),
                ("⏎", "abrir a conexão (o shell remoto roda dentro do hub)"),
                ("r", "reler o ssh.toml"),
                ("s", "ir para os Sistemas"),
                ("H", "voltar ao Início"),
            ],
        ),
        Tab::Toasts => (
            "AVISOS",
            vec![
                ("Tab", "trocar entre histórico e config"),
                ("j/k ↑↓", "mover"),
                ("⏎ o", "reabrir o aviso selecionado como toast"),
                ("X", "apagar o histórico"),
                ("⏎ espaço h l", "alterar e salvar a config"),
                ("r", "reler"),
                ("s", "ir para os Sistemas"),
                ("H", "voltar ao Início"),
            ],
        ),
        Tab::Brain => (
            "MEGA BRAIN",
            vec![
                ("espaço", "ligar / desligar o microfone e mostrar as opções"),
                ("j/k ⏎", "escolher e acionar uma opção"),
                ("1-9", "acionar direto"),
                ("s n", "confirmar / cancelar"),
                ("f", "salvar e abrir a nota"),
                ("L", "recolher / abrir o painel de baixo"),
                ("t", "pegar o microfone de uma sessão do Claude"),
                ("d c", "tempo de silêncio / confirmar antes de agir"),
                ("e r", "editar os atalhos (Criar > Atalhos) / reler"),
                ("M H", "ir para o Mega Brain / voltar ao Início"),
            ],
        ),
        Tab::Prospect => (
            "PROSPECÇÃO",
            vec![
                ("1 2 3", "serviços / perto / Brasil"),
                ("b", "buscar (f ramo, e estado, c cidade)"),
                ("espaço *", "marcar um / todos"),
                ("a x", "aprovar / recusar"),
                ("g i", "pôr no grupo / disparar ou parar"),
                ("w + -", "canal e intervalo do grupo"),
                ("v ⏎", "filtrar status / detalhes"),
                ("L", "recolher / abrir o log do bot"),
            ],
        ),
        Tab::Studio => (
            "CRIAR",
            vec![
                ("j/k ⏎", "escolher o tipo e o item"),
                ("n d", "novo / apagar"),
                ("J K", "ordem dos grupos"),
                ("s", "salvar o formulário"),
                ("Ctrl+S", "fechar um campo de várias linhas"),
                ("Esc", "voltar"),
            ],
        ),
        Tab::Settings => (
            "CONFIG",
            vec![
                ("J/K", "reordenar abas"),
                ("j/k", "mover"),
                ("⏎ espaço h l", "alterar e salvar"),
                ("Esc q , O", "voltar"),
            ],
        ),
        Tab::Calc => (
            "CALC",
            vec![
                (
                    "Esc / Tab",
                    "troca de modo: INSERT (digita, o teclado acende) e TECLAS (cursor no teclado); Esc em TECLAS volta ao Início",
                ),
                (
                    "INSERT",
                    "⏎ calcula · ↑ ↓ linhas anteriores · ← → Home End movem o cursor (Ctrl+A / Ctrl+E também) · q s / [ ] são texto",
                ),
                (
                    "TECLAS",
                    "h j k l ou ← ↓ ↑ → movem · ⏎ ou espaço aperta a tecla · i ou Tab volta a digitar · q ou Esc sai",
                ),
                (
                    "x = 5",
                    "guarda uma variável (nome não pode ser constante nem função); o resultado vira `ans`",
                ),
                ("Ctrl+U", "limpar a linha"),
                ("Ctrl+L", "limpar histórico e variáveis"),
                ("Ctrl+Y", "copiar o último resultado"),
                (
                    "+ - * / % ^",
                    "% é resto; ^ e ** são potência; 2pi e 3(4+1) multiplicam",
                ),
                (
                    "funções",
                    "sqrt cbrt abs sin cos tan asin acos atan ln log log2 exp floor ceil round trunc min max pow (ângulos em graus; vários argumentos separados por ;)",
                ),
                ("números", "1_000 · 1,5 · 1e3 · 0xff · 0b101 · 0o17"),
                ("Ctrl+C", "sai do hub"),
            ],
        ),
        Tab::Daily => (
            "DAILY",
            vec![
                (
                    "g ⏎",
                    "gerar a daily com o claude (conta work) a partir do que foi coletado",
                ),
                ("y", "copiar a daily"),
                ("r", "coletar de novo"),
                ("j/k ↑↓", "rolar a daily"),
                ("PgUp/PgDn", "rolar de 10 em 10"),
                ("Home", "voltar ao topo"),
                ("s", "ir para os Sistemas"),
                ("H", "voltar ao Início"),
            ],
        ),
        Tab::Smith => (
            "MR SMITH",
            with_pages(
                app.smith.cfg.pages.len(),
                vec![
                    ("Tab", "próximo painel (Shift+Tab volta)"),
                    ("1-9", "focar o painel"),
                    ("h/l ←→", "trocar a sessão descrita nos cartões"),
                    ("j/k ↑↓", "rolar"),
                    ("PgUp/PgDn", "rolar de 10 em 10"),
                    ("s", "ir para os Sistemas"),
                    ("H", "voltar ao Início"),
                    ("t", "temas"),
                ],
            ),
        ),
        Tab::Modos if !app.wsl => (
            "MODOS",
            vec![
                ("⏎ espaço", "mostrar / ocultar a mensagem original"),
                ("só no WSL", "GPU/QWEN dependem do daemon Windows"),
            ],
        ),
        Tab::Modos => (
            "MODOS",
            vec![
                ("h/l ←→", "abrir a seção GPU / QWEN"),
                ("j/k ↑↓", "navegar"),
                ("Tab 1-4", "painel"),
                ("⏎ espaço", "aplicar"),
                (
                    "GPU",
                    "a auto · r retomada · g modo jogo · X desligar proteção",
                ),
                ("QWEN", "i iniciar · p parar · d defesa · t ataque"),
            ],
        ),
        Tab::Themes => (
            "TEMAS",
            vec![
                ("j/k", "pré-visualizar"),
                ("g/G", "início / fim"),
                ("⏎ espaço", "aplicar"),
                ("o", "tema original"),
                ("Esc", "voltar ao tema ativo"),
                ("t q", "fechar os temas"),
            ],
        ),
        Tab::Dynamic(_) => (
            "ESTA ABA",
            vec![
                ("j/k", "mover"),
                ("r", "atualizar"),
                ("letras", "ações da aba (listadas na barra de baixo)"),
                ("y ⏎", "confirmar uma ação"),
            ],
        ),
        Tab::Session(_) => (
            "SESSÃO",
            vec![(
                "Ctrl+\\",
                "prefixo do hub (s sistemas, H início, / buscar, x fechar, r reiniciar, q sair)",
            )],
        ),
    };
    vec![("GLOBAL", global), tab]
}

fn draw_help(f: &mut Frame, app: &App) {
    let th = app.modo.theme();
    let mut lines: Vec<Line> = Vec::new();
    for (title, keys) in help_sections(app) {
        if !lines.is_empty() {
            lines.push(Line::raw(""));
        }
        lines.push(Line::styled(title, th.bold(th.accent2)));
        for (key, what) in keys {
            lines.push(Line::from(vec![
                Span::styled(format!("  {key:<9} "), th.bold(th.accent)),
                Span::styled(what, th.text()),
            ]));
        }
    }
    lines.push(Line::raw(""));
    lines.push(Line::styled("qualquer tecla fecha", th.muted()));
    let area = f.area();
    let width = (lines.iter().map(|l| l.width() as u16).max().unwrap_or(30) + 4).min(area.width);
    let height = (lines.len() as u16 + 2).min(area.height);
    let rect = Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    );
    f.render_widget(ratatui::widgets::Clear, rect);
    f.render_widget(
        Paragraph::new(lines).block(
            Block::bordered()
                .title(" Ajuda ")
                .border_style(Style::default().fg(th.accent)),
        ),
        rect,
    );
}

fn draw_session(f: &mut Frame, app: &App, i: usize, th: &Theme) {
    let s = &app.sessions[i];
    // nvim has no help line of its own: the body takes that row, and the hint is only drawn over the last row
    // while it has something to say (a pending Ctrl+\ or a program that ended)
    let own_row = s.launch.tool == Tool::Nvim;
    let [strip_area, body, help] = if own_row {
        let [strip_area, body] =
            Layout::vertical([Constraint::Length(1), Constraint::Min(3)]).areas(f.area());
        [
            strip_area,
            body,
            Rect::new(body.x, body.bottom().saturating_sub(1), body.width, 1),
        ]
    } else {
        Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(3),
            Constraint::Length(1),
        ])
        .areas(f.area())
    };
    f.render_widget(Paragraph::new(strip(app, th)), strip_area);

    let finished = s.term.as_ref().is_none_or(|t| t.is_finished());
    match &s.term {
        Some(_) if !finished && s.splash_visible() => {
            draw_splash(f, body, s.launch.tool.name(), &s.launch.detail, th)
        }
        Some(t) => {
            t.render(f.buffer_mut(), body);
            if !finished && !s.prefix {
                if let Some((x, y)) = t.cursor() {
                    if x < body.width && y < body.height {
                        f.set_cursor_position((body.x + x, body.y + y));
                    }
                }
            }
        }
        None => {
            let msg = s
                .error
                .clone()
                .unwrap_or_else(|| "sessão não iniciada".into());
            f.render_widget(
                Paragraph::new(msg)
                    .style(Style::default().fg(th.bad))
                    .wrap(Wrap { trim: false }),
                body,
            );
        }
    }
    let (text, color) = if s.prefix {
        (" Ctrl+\\ …  ] [ aba   s sistemas   x fechar   r reiniciar   q sair do hub   \\ envia Ctrl+\\ ao programa".to_string(), th.warn)
    } else if finished {
        (
            format!(
                " {} encerrou — Enter reinicia · x fecha · [ ] troca de aba",
                s.launch.tool.name()
            ),
            th.warn,
        )
    } else if own_row {
        return;
    } else {
        (
            format!(
                " {} · {}   Ctrl+\\ = comandos do hub",
                s.launch.tool.name(),
                s.launch.detail
            ),
            th.muted,
        )
    };
    f.render_widget(Paragraph::new(text).style(Style::default().fg(color)), help);
}

/// Cuts `text` to `width` characters, ending in `…` when it did not fit (unlike `fit`, never pads).
fn ellipsize(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        return text.to_string();
    }
    text.chars()
        .take(width.saturating_sub(1))
        .chain(width.checked_sub(1).map(|_| '…'))
        .collect()
}

/// "Opening…" card, centered in `area`: shown while an embedded program is still silent.
fn draw_splash(f: &mut Frame, area: Rect, tool: &str, detail: &str, th: &Theme) {
    let title = format!("{} abrindo {tool}", spinner());
    let inner = title.chars().count().max(detail.chars().count()).max(20);
    let width = (inner + 6).min(area.width as usize) as u16;
    let height = 5.min(area.height);
    let rect = Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    );
    let room = (width as usize).saturating_sub(6);
    let lines = vec![
        Line::raw(""),
        Line::styled(ellipsize(&title, room), th.bold(th.accent)),
        Line::styled(ellipsize(detail, room), th.muted()),
    ];
    let card = Block::bordered()
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(th.accent));
    f.render_widget(
        Paragraph::new(lines)
            .alignment(ratatui::layout::Alignment::Center)
            .block(card),
        rect,
    );
}

/// Centered popup listing where the selected system can be opened.
fn draw_menu(f: &mut Frame, app: &App, th: &Theme) {
    let Some(menu) = &app.menu else { return };
    let name = app
        .services
        .get(menu.service)
        .map(|s| s.id())
        .unwrap_or("?");
    let mut lines = vec![
        Line::styled(format!("Abrir “{name}” em…"), th.bold(th.accent)),
        Line::raw(""),
    ];
    for (i, (tool, plan)) in menu.items.iter().enumerate() {
        let key = crate::app::MENU_TOOLS[i].1;
        let marker = if i == menu.selected { "▸" } else { " " };
        let (text, style) = match plan {
            Ok(l) => (
                format!("{marker} {key}  {:<11} {}", tool.name(), l.detail),
                th.text(),
            ),
            Err(reason) => (
                format!("{marker} {key}  {:<11} indisponível: {reason}", tool.name()),
                th.muted(),
            ),
        };
        let style = if i == menu.selected {
            style.add_modifier(Modifier::BOLD)
        } else {
            style
        };
        lines.push(Line::styled(text, style));
    }
    lines.push(Line::raw(""));
    let keys = crate::app::MENU_TOOLS.map(|(_, k)| k.to_string()).join("/");
    lines.push(Line::styled(
        format!("{keys} ou ⏎ abre · j/k move · Esc cancela"),
        th.muted(),
    ));
    let width = lines.iter().map(|l| l.width() as u16).max().unwrap_or(30) + 4;
    let area = f.area();
    let rect = ratatui::layout::Rect::new(
        area.x + area.width.saturating_sub(width) / 2,
        area.y + area.height.saturating_sub(lines.len() as u16 + 2) / 2,
        width.min(area.width),
        (lines.len() as u16 + 2).min(area.height),
    );
    let popup =
        Paragraph::new(lines).block(Block::bordered().border_style(Style::default().fg(th.accent)));
    let grow = menu.grow();
    if grow >= 1.0 {
        f.render_widget(ratatui::widgets::Clear, rect);
        f.render_widget(popup, rect);
        return;
    }
    // opening: the finished popup is revealed from its center outwards
    let mut scratch = Buffer::empty(rect);
    ratatui::widgets::Clear.render(rect, &mut scratch);
    popup.render(rect, &mut scratch);
    let scale = |len: u16| ((len as f32 * grow).round() as u16).clamp(1, len);
    let (w, h) = (scale(rect.width), scale(rect.height));
    let shown = Rect::new(
        rect.x + (rect.width - w) / 2,
        rect.y + (rect.height - h) / 2,
        w,
        h,
    );
    for y in shown.y..shown.y + shown.height {
        for x in shown.x..shown.x + shown.width {
            f.buffer_mut()[(x, y)] = scratch[(x, y)].clone();
        }
    }
}

/// Pads or cuts `text` to exactly `width` characters (an ellipsis marks a cut).
pub(crate) fn fit(text: &str, width: usize) -> String {
    let count = text.chars().count();
    if count <= width {
        format!("{text:<width$}")
    } else {
        text.chars()
            .take(width.saturating_sub(1))
            .chain(std::iter::once('…'))
            .collect()
    }
}

/// Column header (if any) and aligned data lines of a table section.
fn table_lines(columns: &[String], rows: &[dynamic::Row]) -> (Option<String>, Vec<String>) {
    let ncols = rows
        .iter()
        .map(|r| r.cells.len())
        .chain([columns.len()])
        .max()
        .unwrap_or(0);
    let widths: Vec<usize> = (0..ncols)
        .map(|c| {
            let header = columns.get(c).map_or(0, |h| h.chars().count());
            rows.iter()
                .filter_map(|r| r.cells.get(c))
                .map(|v| v.chars().count())
                .chain([header])
                .max()
                .unwrap_or(0)
                .min(36)
        })
        .collect();
    let line = |cells: &mut dyn Iterator<Item = &str>| {
        let mut cells = cells.map(String::from).collect::<Vec<_>>();
        cells.resize(ncols, String::new());
        cells
            .iter()
            .zip(&widths)
            .map(|(c, w)| fit(c, *w))
            .collect::<Vec<_>>()
            .join("  ")
            .trim_end()
            .to_string()
    };
    let header = (!columns.is_empty()).then(|| line(&mut columns.iter().map(String::as_str)));
    let data = rows
        .iter()
        .map(|r| line(&mut r.cells.iter().map(String::as_str)))
        .collect();
    (header, data)
}

fn draw_dynamic(f: &mut Frame, app: &App, i: usize, th: &Theme) {
    let tab = &app.dyn_tabs[i];
    let [strip_area, body, status, help] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(5),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(f.area());
    f.render_widget(Paragraph::new(strip(app, th)), strip_area);

    // One block per project, stacked; `visual` maps the cursor row to its list line.
    let cursor = tab.cursor();
    let mut items: Vec<ListItem> = Vec::new();
    let mut visual = None;
    for (si, sec) in tab.sections.iter().enumerate() {
        if si > 0 {
            items.push(ListItem::new(""));
        }
        let label = if sec.project.is_empty() {
            "GERAL".to_string()
        } else {
            sec.project.to_uppercase()
        };
        let mut head = vec![Span::styled(format!("▌{label}"), th.bold(th.accent2))];
        if let Some(m) = &sec.manifest {
            if !m.description.is_empty() {
                head.push(Span::styled(format!("  {}", m.description), th.muted()));
            }
        }
        if sec.loading {
            head.push(Span::styled("  (atualizando)", th.muted()));
        }
        items.push(ListItem::new(Line::from(head)));
        if let Some(msg) = &sec.broken {
            for line in msg.lines().take(6) {
                items.push(ListItem::new(Line::styled(
                    format!("  {line}"),
                    Style::default().fg(th.bad),
                )));
            }
            continue;
        }
        if let Some(err) = &sec.error {
            items.push(ListItem::new(Line::styled(
                format!("  erro ao atualizar: {err}"),
                Style::default().fg(th.bad),
            )));
        }
        let Some(m) = &sec.manifest else { continue };
        match m.view {
            View::Text => {
                items.extend(
                    sec.out
                        .text
                        .lines()
                        .map(|l| ListItem::new(Line::styled(format!("  {l}"), th.text()))),
                );
            }
            View::List => {
                for (r, row) in sec.out.rows.iter().enumerate() {
                    if cursor == Some((si, r)) {
                        visual = Some(items.len());
                    }
                    items.push(ListItem::new(Line::styled(
                        format!("  {}", row.raw),
                        th.text(),
                    )));
                }
            }
            View::Table => {
                let (header, data) = table_lines(&sec.out.columns, &sec.out.rows);
                if let Some(h) = header {
                    items.push(ListItem::new(Line::styled(
                        format!("  {h}"),
                        th.muted().add_modifier(Modifier::BOLD),
                    )));
                }
                for (r, line) in data.into_iter().enumerate() {
                    if cursor == Some((si, r)) {
                        visual = Some(items.len());
                    }
                    items.push(ListItem::new(Line::styled(format!("  {line}"), th.text())));
                }
            }
        }
        if sec.out.rows.is_empty() && sec.out.text.is_empty() && !sec.loading && sec.error.is_none()
        {
            items.push(ListItem::new(Line::styled("  (vazio)", th.muted())));
        }
    }
    let title = if tab.loading() {
        format!("{} (atualizando)", tab.title)
    } else {
        tab.title.clone()
    };
    let mut state = ListState::default().with_selected(visual);
    f.render_stateful_widget(
        List::new(items)
            .block(panel(&title, th))
            .highlight_style(th.selected()),
        body,
        &mut state,
    );

    let confirm_text = tab.confirm.and_then(|(sec, n)| {
        let m = tab.sections[sec].manifest.as_ref()?;
        Some(format!(
            " Confirmar '{}' em {}? [y/n]",
            m.actions[n].label,
            project_name(&tab.sections[sec].project)
        ))
    });
    let (text, color) = if let Some(text) = confirm_text {
        (text, th.warn)
    } else if let Some((msg, ok)) = &tab.status {
        (format!(" {msg}"), if *ok { th.ok } else { th.bad })
    } else {
        (String::new(), th.muted)
    };
    f.render_widget(
        Paragraph::new(text).style(Style::default().fg(color)),
        status,
    );

    let mut hints = String::from("j/k mover  r atualizar  ");
    if let Some(sec) = tab.active_section() {
        if let Some(m) = &tab.sections[sec].manifest {
            for a in &m.actions {
                hints.push_str(&format!(
                    "{} {} ({})  ",
                    a.key,
                    a.label,
                    project_name(&tab.sections[sec].project)
                ));
            }
        }
    }
    hints.push_str("[ ] aba  ? ajuda  q sair");
    f.render_widget(Paragraph::new(hints).style(th.muted()), help);
}

fn project_name(project: &str) -> &str {
    if project.is_empty() { "geral" } else { project }
}

fn swatch(hex: &str) -> Span<'static> {
    let (r, g, b) = theme_engine::color::rgb(hex);
    Span::styled("██████", Style::default().fg(Color::Rgb(r, g, b)))
}

fn draw_themes(f: &mut Frame, app: &App, th: &Theme) {
    let t = &app.themes;
    let [strip_area, body, status, help] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(5),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(f.area());
    f.render_widget(Paragraph::new(strip(app, th)), strip_area);
    let [left, right] =
        Layout::horizontal([Constraint::Percentage(34), Constraint::Percentage(66)]).areas(body);

    let mut items: Vec<ListItem> = t
        .names
        .iter()
        .map(|n| {
            let (mark, style) = if *n == t.original {
                ("● ", Style::default().fg(th.ok))
            } else {
                ("  ", th.text())
            };
            ListItem::new(Line::from(vec![
                Span::styled(mark, style),
                Span::raw(n.clone()),
            ]))
        })
        .collect();
    // the original look is not part of the j/k walk: its own entry, below a divider (reached with `o`)
    let mut visual = (!t.names.is_empty()).then_some(t.selected);
    if t.has_original {
        items.push(ListItem::new(Line::styled("─ original ─", th.muted())));
        let (mark, style) = if t.original == "classic" {
            ("● ", Style::default().fg(th.ok))
        } else {
            ("  ", th.text())
        };
        items.push(ListItem::new(Line::from(vec![
            Span::styled(mark, style),
            Span::raw("classic"),
            Span::styled("  (visual original)", th.muted()),
        ])));
        if t.on_original {
            visual = Some(t.names.len() + 1);
        }
    }
    let mut state = ListState::default().with_selected(visual);
    f.render_stateful_widget(
        List::new(items)
            .block(Block::bordered().title(" Temas "))
            .highlight_style(th.selected()),
        left,
        &mut state,
    );

    let block = Block::bordered().title(" Prévia ");
    let inner = block.inner(right);
    f.render_widget(block, right);
    let Some(p) = &t.detail else {
        f.render_widget(
            Paragraph::new("Nenhuma paleta encontrada em ~/.config/theme/palettes.")
                .style(th.muted()),
            inner,
        );
        return;
    };
    let name = t.highlighted().unwrap_or("");
    let mut lines = vec![
        Line::from(vec![
            Span::styled(t.label_of(name), th.bold(th.accent)),
            Span::styled(
                if name == t.original {
                    "   ● ativo"
                } else {
                    ""
                },
                Style::default().fg(th.ok),
            ),
        ]),
        Line::styled(name.to_string(), th.muted()),
        Line::raw(""),
    ];
    let colors = crate::themes::section_colors(p, "colors");
    for pair in colors.chunks(2) {
        let mut spans = Vec::new();
        for (key, hex) in pair {
            spans.push(swatch(hex));
            spans.push(Span::styled(format!(" {key:<8} {hex}   "), th.text()));
        }
        lines.push(Line::from(spans));
    }
    for (title, key) in [("ansi", "ansi"), ("brights", "brights")] {
        lines.push(Line::raw(""));
        let mut spans = vec![Span::styled(format!("{title:<8}"), th.muted())];
        spans.extend(
            crate::themes::list_colors(p, key)
                .iter()
                .flat_map(|h| [swatch(h), Span::raw(" ")]),
        );
        lines.push(Line::from(spans));
    }
    lines.push(Line::raw(""));
    lines.extend(
        crate::themes::feature_text(p)
            .into_iter()
            .map(|l| Line::styled(l, th.muted())),
    );
    f.render_widget(Paragraph::new(lines), inner);

    let (text, color) = match &t.status {
        Some((msg, ok)) => (
            format!(" {msg}"),
            if *ok {
                if t.previewing() { th.warn } else { th.ok }
            } else {
                th.bad
            },
        ),
        None => (String::new(), th.muted),
    };
    f.render_widget(
        Paragraph::new(text).style(Style::default().fg(color)),
        status,
    );
    f.render_widget(
        Paragraph::new("j/k pré-visualiza  ⏎ aplica  o original  Esc volta ao tema ativo  g/G início/fim  ? ajuda  t/q voltar").style(th.muted()),
        help,
    );
}

#[cfg(test)]
mod tests;
