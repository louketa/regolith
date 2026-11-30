//! Drawing of the HOME tab (state lives in `home_tab`): the wtf grid, one bordered panel per config entry.

use crate::app::App;
use crate::home_cfg::{Grid, Kind, Panel};
use crate::home_src::azdo::AzColor;
use crate::home_src::feed::FeedPage;
use crate::home_src::github::{PullRequest, RepoBody};
use crate::home_src::ipinfo::IpState;
use crate::home_src::todoist::Task;
use crate::home_src::{self, UrlState};
use crate::home_tab::{Data, HomeTab, PanelState, ResData, State, SysData, TodoMode};
use crate::ui::{fit, key_hints, panel_for, spinner, strip};
use mod_gpu::Theme;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph, Wrap};

pub fn draw(f: &mut Frame, app: &App, th: &Theme) {
    draw_grid(f, app, &app.home, th);
}

/// Mr Smith is the same grid with its own layout and state.
pub fn draw_smith(f: &mut Frame, app: &App, th: &Theme) {
    draw_grid(f, app, &app.smith, th);
}

fn draw_grid(f: &mut Frame, app: &App, tab: &HomeTab, th: &Theme) {
    let [strip_area, body, status, help] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(5),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(f.area());
    f.render_widget(Paragraph::new(strip(app, th)), strip_area);
    draw_body(f, body, tab, th, home_src::now_unix());
    let (text, color) = match (&tab.config_error, &app.notice) {
        (Some(e), _) => (format!(" {e} (usando o layout padrão)"), th.bad),
        // a tool that could not open (e.g. `btop` not in the PATH) says why here
        (None, Some(notice)) => (format!(" {notice}"), th.warn),
        // a single page has nothing to say about pages
        (None, None) if tab.cfg.pages.len() < 2 => (String::new(), th.muted),
        (None, None) => (
            format!(
                " página {}/{}: {}",
                tab.page + 1,
                tab.cfg.pages.len(),
                tab.page_name()
            ),
            th.muted,
        ),
    };
    f.render_widget(
        Paragraph::new(text).style(Style::default().fg(color)),
        status,
    );
    f.render_widget(Paragraph::new(key_hints(&hints(tab), th)), help);
}

/// Bottom-line hints; the keys of the focused panel's kind come first.
fn hints(tab: &HomeTab) -> Vec<(&'static str, &'static str)> {
    if tab.capturing() {
        let input = tab.todo_input();
        let mut out = vec![
            (
                "⏎",
                if input.is_some_and(|i| i.mode == TodoMode::Add) {
                    "criar tarefa"
                } else {
                    "salvar"
                },
            ),
            ("Esc", "cancelar"),
            ("Ctrl+U", "limpar"),
        ];
        if input.is_some_and(|i| matches!(i.mode, TodoMode::EditDescription { .. })) {
            out.push(("Alt+⏎ Ctrl+J", "quebra de linha"));
        }
        return out;
    }
    let mut out = vec![("Tab", "painel"), ("1-9", "foco")];
    match tab.focused_kind() {
        Some(Kind::Todoist { .. }) if tab.todo_detail_open() => out.extend([
            ("j/k", "rolar"),
            ("e d D", "título/descrição/data"),
            ("x", "concluir"),
            ("v Esc", "voltar"),
            ("o", "navegador"),
        ]),
        Some(Kind::Todoist { .. }) => out.extend([
            ("j/k", "selecionar"),
            ("⏎ v", "abrir tarefa"),
            ("e d D", "título/descrição/data"),
            ("x", "concluir"),
            ("a", "nova"),
            ("r", "recarregar"),
            ("o", "navegador"),
        ]),
        Some(Kind::Github { .. }) => out.extend([
            ("h/l", "repo"),
            ("j/k", "PR"),
            ("⏎", "abrir PR"),
            ("o P I", "repo/PRs/issues"),
        ]),
        Some(Kind::Claude { .. }) => out.push(("h/l", "sessão")),
        Some(Kind::Feed { .. }) => {
            out.extend([("h/l", "portal"), ("j/k", "selecionar"), ("⏎ o", "abrir")])
        }
        Some(Kind::AzDo { .. } | Kind::HackerNews | Kind::UrlCheck { .. }) => {
            out.extend([("j/k", "selecionar"), ("⏎ o", "abrir")])
        }
        _ => out.push(("j/k", "rolar")),
    }
    if tab.cfg.pages.len() > 1 {
        out.push(("n", "página"));
    }
    out.extend([
        ("s", "sistemas"),
        ("b", "btop"),
        ("f", "spotatui"),
        ("i", "atac"),
        ("z", "whatsapp"),
        ("t", "temas"),
        ("H", "início"),
        ("[ ]", "aba"),
        ("?", "ajuda"),
        ("q", "sair"),
    ]);
    out
}

fn sizes(v: &[u16]) -> Vec<Constraint> {
    // 0 shares what is left, like the Go wtf
    v.iter()
        .map(|n| {
            if *n == 0 {
                Constraint::Fill(1)
            } else {
                Constraint::Length(*n)
            }
        })
        .collect()
}

/// Screen rectangle of a panel spanning `height` x `width` grid cells from (`top`, `left`).
fn cell_rect(area: Rect, grid: &Grid, p: &Panel) -> Rect {
    let rows = Layout::vertical(sizes(&grid.rows)).split(area);
    let cols = Layout::horizontal(sizes(&grid.columns)).split(area);
    let (first_row, last_row) = (rows[p.top], rows[p.top + p.height - 1]);
    let (first_col, last_col) = (cols[p.left], cols[p.left + p.width - 1]);
    Rect::new(
        first_col.x,
        first_row.y,
        last_col.right() - first_col.x,
        last_row.bottom() - first_row.y,
    )
}

/// `now` is unix seconds, so tests can freeze the clock.
pub fn draw_body(f: &mut Frame, area: Rect, tab: &HomeTab, th: &Theme, now: i64) {
    let Some(page) = tab.cfg.pages.get(tab.page) else {
        return;
    };
    for (i, (panel, st)) in tab.visible().into_iter().enumerate() {
        let rect = cell_rect(area, &page.grid, panel);
        let block = panel_for(&panel_title(panel, st, i), th, i == tab.focus);
        let inner = block.inner(rect);
        f.render_widget(block, rect);
        draw_content(
            f,
            inner,
            panel,
            st,
            (i == tab.focus, tab.claude_sel),
            th,
            now,
        );
    }
}

/// `Título N`; a GitHub panel adds the repo on screen and its position (`· crater (1/4)`).
fn panel_title(panel: &Panel, st: &PanelState, index: usize) -> String {
    let base = format!("{} {}", panel.title, index + 1);
    match HomeTab::github_repo(st) {
        Some((r, i, total)) => format!(
            "{base} · {} ({}/{total})",
            r.name.rsplit('/').next().unwrap_or(&r.name),
            i + 1
        ),
        None => match HomeTab::feed_page(st) {
            Some((p, i, total)) => format!("{base} · {} ({}/{total})", p.source, i + 1),
            None => base,
        },
    }
}

fn draw_content(
    f: &mut Frame,
    area: Rect,
    panel: &Panel,
    st: &PanelState,
    (focused, claude_sel): (bool, Option<usize>),
    th: &Theme,
    now: i64,
) {
    let paragraph = |lines: Vec<Line<'static>>| Paragraph::new(lines).wrap(Wrap { trim: false });
    match &st.state {
        State::Loading => f.render_widget(
            Paragraph::new(Line::styled(
                format!("{} carregando…", spinner()),
                th.muted(),
            )),
            area,
        ),
        State::Error(msg) => f.render_widget(
            paragraph(vec![Line::styled(msg.clone(), Style::default().fg(th.bad))]),
            area,
        ),
        State::Ready(Data::Claude(sessions)) => {
            if let Kind::Claude { view } = &panel.kind {
                claude::draw(f, area, *view, sessions, claude_sel, th, now);
            }
        }
        State::Ready(Data::Calendar) => {
            f.render_widget(Paragraph::new(calendar_lines(now, th)), area)
        }
        // the art keeps wttr.in's own colors; text it left uncolored uses the theme
        State::Ready(Data::Weather(w)) => {
            f.render_widget(Paragraph::new(w.lines.clone()).style(th.text()), area)
        }
        State::Ready(Data::System(s)) => {
            f.render_widget(paragraph(system_lines(s, st, panel, now, th)), area)
        }
        State::Ready(Data::Resources(r)) => f.render_widget(
            Paragraph::new(resource_lines(r, usize::from(area.width), th)),
            area,
        ),
        State::Ready(Data::Notes(n)) => {
            let text = if n.text.trim().is_empty() {
                "(arquivo vazio)"
            } else {
                n.text.as_str()
            };
            let lines = text
                .lines()
                .map(|l| Line::styled(l.to_string(), th.text()))
                .collect::<Vec<_>>();
            f.render_widget(
                paragraph(lines).scroll((st.scroll.min(usize::from(u16::MAX)) as u16, 0)),
                area,
            );
        }
        State::Ready(Data::Github(_)) => {
            if let Some((report, _, _)) = HomeTab::github_repo(st) {
                draw_github(f, area, report, st.scroll, focused, th);
            }
        }
        State::Ready(Data::AzDo(d)) => {
            let [head, list] =
                Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
            f.render_widget(
                Paragraph::new(Line::styled(d.header.clone(), th.muted())),
                head,
            );
            let items: Vec<ListItem> = d
                .rows
                .iter()
                .map(|r| {
                    ListItem::new(Line::from(
                        r.parts
                            .iter()
                            .map(|p| Span::styled(p.text.clone(), az_style(p.color, p.bold, th)))
                            .collect::<Vec<_>>(),
                    ))
                })
                .collect();
            render_selectable(f, list, items, st.scroll, focused, th);
        }
        State::Ready(Data::Feed(_)) => match HomeTab::feed_page(st) {
            Some((
                FeedPage {
                    items: Ok(items), ..
                },
                _,
                _,
            )) => {
                let rows: Vec<ListItem> = items
                    .iter()
                    .map(|i| ListItem::new(Line::styled(i.title.clone(), th.text())))
                    .collect();
                render_selectable(f, area, rows, st.scroll, focused, th);
            }
            Some((
                FeedPage {
                    items: Err(msg), ..
                },
                _,
                _,
            )) => f.render_widget(
                paragraph(vec![Line::styled(msg.clone(), Style::default().fg(th.bad))]),
                area,
            ),
            None => {}
        },
        State::Ready(Data::Todoist(tasks)) => draw_todoist(f, area, tasks, st, focused, th, now),
        State::Ready(Data::IpInfo(ip)) => f.render_widget(Paragraph::new(ip_lines(ip, th)), area),
        State::Ready(Data::UrlCheck(list)) => {
            let rows: Vec<ListItem> = list
                .iter()
                .map(|(url, state)| {
                    let (mark, color) = match state {
                        UrlState::Up { .. } => ("● no ar      ", th.ok),
                        UrlState::Down(_) => ("✕ fora do ar  ", th.bad),
                    };
                    let tail = match state {
                        UrlState::Up { ms, .. } => format!("  {ms} ms"),
                        UrlState::Down(why) => format!("  {why}"),
                    };
                    ListItem::new(Line::from(vec![
                        Span::styled(mark, Style::default().fg(color)),
                        Span::styled(url.clone(), th.text()),
                        Span::styled(tail, th.muted()),
                    ]))
                })
                .collect();
            render_selectable(f, area, rows, st.scroll, focused, th);
        }
        State::Ready(Data::HackerNews(list)) => {
            let width = usize::from(area.width);
            let items: Vec<ListItem> = list
                .iter()
                .enumerate()
                .map(|(i, s)| match s {
                    Some(s) => {
                        let meta = format!(" {}▲ {}c", s.score, s.comments);
                        let head = format!("{:>3}. ", i + 1);
                        let room =
                            width.saturating_sub(head.chars().count() + meta.chars().count());
                        ListItem::new(Line::from(vec![
                            Span::styled(head, th.muted()),
                            Span::styled(fit(&s.title, room), th.text()),
                            Span::styled(meta, th.muted()),
                        ]))
                    }
                    None => ListItem::new(Line::styled(format!("{:>3}. —", i + 1), th.muted())),
                })
                .collect();
            let style = if focused {
                th.selected()
            } else {
                Style::default()
            };
            let mut state = ListState::default().with_selected(Some(st.scroll));
            f.render_stateful_widget(List::new(items).highlight_style(style), area, &mut state);
        }
    }
}

/// Tasks as `● title  DD/MM`, overdue dates in red; the last line is the new-task prompt or the outcome
/// of the last action.
fn draw_todoist(
    f: &mut Frame,
    area: Rect,
    tasks: &[Task],
    st: &PanelState,
    focused: bool,
    th: &Theme,
    now: i64,
) {
    let footer = st.todo_input.is_some() || st.todo_note.is_some();
    let [list, foot] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(u16::from(footer))]).areas(area);
    if let Some(task) = st
        .todo_detail
        .as_ref()
        .and_then(|d| tasks.iter().find(|t| t.id == d.task_id))
    {
        draw_todo_detail(f, list, task, st, th);
        draw_todo_footer(f, foot, st, th);
        return;
    }
    let d = home_src::local(now);
    let today = format!("{:04}-{:02}-{:02}", d.year, d.month, d.day);
    let width = usize::from(list.width);
    let rows: Vec<ListItem> = tasks
        .iter()
        .map(|t| {
            let dot = match t.priority {
                4 => th.bad,
                3 => th.warn,
                2 => th.accent,
                _ => th.muted,
            };
            let (tail, tail_color) = match t.due.as_deref() {
                Some(date) => (
                    format!("  {}", due_text(date)),
                    if date < today.as_str() {
                        th.bad
                    } else {
                        th.muted
                    },
                ),
                None => (String::new(), th.muted),
            };
            let room = width.saturating_sub(2 + tail.chars().count());
            ListItem::new(Line::from(vec![
                Span::styled("● ", Style::default().fg(dot)),
                Span::styled(fit(&t.content, room), th.text()),
                Span::styled(tail, Style::default().fg(tail_color)),
            ]))
        })
        .collect();
    if rows.is_empty() {
        f.render_widget(
            Paragraph::new(Line::styled("(nenhuma tarefa no filtro)", th.muted())),
            list,
        );
    } else {
        render_selectable(f, list, rows, st.scroll, focused, th);
    }
    draw_todo_footer(f, foot, st, th);
}

/// The last line: the field being typed (its tail, so the cursor stays visible) or the last outcome.
fn draw_todo_footer(f: &mut Frame, foot: Rect, st: &PanelState, th: &Theme) {
    if let Some(input) = &st.todo_input {
        let prompt = input.mode.prompt();
        let shown = input.text.replace('\n', "↵");
        let room = usize::from(foot.width).saturating_sub(prompt.chars().count() + 1);
        let skip = shown.chars().count().saturating_sub(room);
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(prompt, Style::default().fg(th.accent)),
                Span::styled(shown.chars().skip(skip).collect::<String>(), th.text()),
                Span::styled("▏", Style::default().fg(th.accent)),
            ])),
            foot,
        );
    } else if let Some((note, ok)) = &st.todo_note {
        let color = if *ok { th.ok } else { th.bad };
        f.render_widget(
            Paragraph::new(Line::styled(
                fit(note, usize::from(foot.width)),
                Style::default().fg(color),
            )),
            foot,
        );
    }
}

/// The whole task, scrollable: title, date, priority, labels, description (all wrapped to the width).
fn draw_todo_detail(f: &mut Frame, area: Rect, task: &Task, st: &PanelState, th: &Theme) {
    let width = usize::from(area.width).max(1);
    let label = |name: &str, value: String| {
        wrap(&format!("{name}: {value}"), width)
            .into_iter()
            .map(|l| Line::styled(l, th.muted()))
            .collect::<Vec<_>>()
    };
    let mut lines: Vec<Line> = wrap(&task.content, width)
        .into_iter()
        .map(|l| Line::styled(l, th.text().add_modifier(Modifier::BOLD)))
        .collect();
    let date = match (&task.due_string, &task.due) {
        (Some(s), Some(d)) => format!("{s} ({d})"),
        (Some(s), None) => s.clone(),
        (None, Some(d)) => d.clone(),
        (None, None) => "sem data".into(),
    };
    lines.extend(label("data", date));
    // the API sends 4 for urgent; Todoist shows that as p1
    lines.extend(label(
        "prioridade",
        format!("p{}", 5 - task.priority.clamp(1, 4)),
    ));
    if !task.labels.is_empty() {
        lines.extend(label("labels", task.labels.join(", ")));
    }
    if !task.description.is_empty() {
        lines.push(Line::raw(""));
        lines.extend(
            wrap(&task.description, width)
                .into_iter()
                .map(|l| Line::styled(l, th.text())),
        );
    }
    let max = lines.len().saturating_sub(usize::from(area.height));
    st.detail_max.set(max);
    let top = st.todo_detail.as_ref().map_or(0, |d| d.scroll).min(max);
    f.render_widget(
        Paragraph::new(lines.into_iter().skip(top).collect::<Vec<_>>()),
        area,
    );
}

/// Word wrap to `width` columns; `\n` breaks lines and words longer than a line are cut.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut out = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        let mut len = 0;
        for word in para.split_whitespace() {
            let mut word: Vec<char> = word.chars().collect();
            let wlen = word.len();
            if len > 0 && len + 1 + wlen <= width {
                line.push(' ');
                line.extend(&word);
                len += 1 + wlen;
                continue;
            }
            if len > 0 {
                out.push(std::mem::take(&mut line));
            }
            while word.len() > width {
                out.push(word.drain(..width).collect());
            }
            len = word.len();
            line = word.into_iter().collect();
        }
        out.push(line);
    }
    out
}

/// `2026-10-31` as `31/10`.
fn due_text(date: &str) -> String {
    match (date.get(8..10), date.get(5..7)) {
        (Some(day), Some(month)) => format!("{day}/{month}"),
        _ => date.to_string(),
    }
}

/// A list with the selected row highlighted while the panel has the keyboard.
fn render_selectable(
    f: &mut Frame,
    area: Rect,
    items: Vec<ListItem<'static>>,
    selected: usize,
    focused: bool,
    th: &Theme,
) {
    let style = if focused {
        th.selected()
    } else {
        Style::default()
    };
    let mut state = ListState::default().with_selected(Some(selected));
    f.render_stateful_widget(List::new(items).highlight_style(style), area, &mut state);
}

/// Azure DevOps semantic colors, drawn with the theme palette.
fn az_style(color: Option<AzColor>, bold: bool, th: &Theme) -> Style {
    let fg = match color {
        Some(AzColor::Red) => th.bad,
        Some(AzColor::Green) => th.ok,
        Some(AzColor::Yellow) => th.warn,
        Some(AzColor::Blue) => th.accent,
        Some(AzColor::Fuchsia) => th.accent2,
        Some(AzColor::Aqua) => th.accent2,
        Some(AzColor::Gray) => th.muted,
        None => th.text,
    };
    let style = Style::default().fg(fg);
    if bold {
        style.add_modifier(Modifier::BOLD)
    } else {
        style
    }
}

/// `#12    title…  author`, cut to `width`: the title gives way first, then the author.
fn pr_item(p: &PullRequest, width: usize, th: &Theme) -> Line<'static> {
    let head = format!("#{:<5} ", p.number);
    let mut author = format!("  {}", p.author);
    let mut room = width.saturating_sub(head.chars().count() + author.chars().count());
    if room < 8 {
        author.clear();
        room = width.saturating_sub(head.chars().count());
    }
    Line::from(vec![
        Span::styled(head, Style::default().fg(th.accent)),
        Span::styled(fit(&p.title, room), th.text()),
        Span::styled(author, th.muted()),
    ])
}

/// One repo: a single Stats line, then "Open Review Requests" and "My Pull Requests" as one list that
/// follows the selection. `selected` indexes the PRs of both sections, top to bottom.
fn draw_github(
    f: &mut Frame,
    area: Rect,
    report: &crate::home_src::github::RepoReport,
    selected: usize,
    focused: bool,
    th: &Theme,
) {
    let body: &RepoBody = match &report.body {
        Ok(b) => b,
        Err(e) => {
            f.render_widget(
                Paragraph::new(Line::styled(e.clone(), Style::default().fg(th.bad)))
                    .wrap(Wrap { trim: false }),
                area,
            );
            return;
        }
    };
    let [stats, list] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
    let plus = if body.prs_capped { "+" } else { "" };
    let mut spans = vec![
        Span::styled("PRs ", th.muted()),
        Span::styled(format!("{}{plus}", body.open_prs), th.text()),
        Span::styled("  Issues ", th.muted()),
        Span::styled(body.open_issues.to_string(), th.text()),
        Span::styled("  Stars ", th.muted()),
        Span::styled(body.stars.to_string(), th.text()),
    ];
    if body.prs_capped {
        spans.push(Span::styled("  (só os 100 primeiros)", th.muted()));
    }
    f.render_widget(Paragraph::new(Line::from(spans)), stats);

    let total_reviews = body.review_requests.len();
    // the section holding the selection gets the highlighted heading
    let in_reviews = selected < total_reviews;
    let width = usize::from(list.width);
    let mut items: Vec<ListItem> = Vec::new();
    let mut selected_row = None;
    for (title, prs, is_current) in [
        ("Open Review Requests", &body.review_requests, in_reviews),
        ("My Pull Requests", &body.my_prs, !in_reviews),
    ] {
        let heading = if is_current && focused {
            Span::styled(format!("▸ {title}"), th.bold(th.accent))
        } else {
            Span::styled(title.to_string(), th.bold(th.accent2))
        };
        items.push(ListItem::new(Line::from(heading)));
        if prs.is_empty() {
            items.push(ListItem::new(Line::styled("  none", th.muted())));
        }
        for (i, pr) in prs.iter().enumerate() {
            let flat = if title.starts_with("Open") {
                i
            } else {
                total_reviews + i
            };
            if flat == selected {
                selected_row = Some(items.len());
            }
            let mut line = pr_item(pr, width.saturating_sub(2), th);
            line.spans.insert(0, Span::raw("  "));
            items.push(ListItem::new(line));
        }
    }
    // the list scrolls to keep the selected PR in view
    let style = if focused {
        th.selected()
    } else {
        Style::default()
    };
    let mut state = ListState::default().with_selected(selected_row);
    f.render_stateful_widget(List::new(items).highlight_style(style), list, &mut state);
}

fn ip_lines(ip: &IpState, th: &Theme) -> Vec<Line<'static>> {
    let mut out: Vec<Line<'static>> = ip
        .fields()
        .into_iter()
        .map(|(label, value)| {
            Line::from(vec![
                Span::styled(format!("{label:>7} "), th.muted()),
                Span::styled(value, th.text()),
            ])
        })
        .collect();
    if ip.ip.is_none() {
        let msg = if ip.offline {
            "(sem conexão: ainda sem IP)".to_string()
        } else {
            format!("{} carregando…", spinner())
        };
        return vec![Line::styled(
            msg,
            if ip.offline {
                Style::default().fg(th.warn)
            } else {
                th.muted()
            },
        )];
    }
    if ip.pending {
        out.push(Line::raw(""));
        out.push(Line::styled(
            format!("  {} buscando detalhes…", spinner()),
            Style::default().fg(th.accent),
        ));
    } else if ip.partial {
        out.push(Line::raw(""));
        out.push(Line::styled(
            "(detalhes indisponíveis, tentando de novo)",
            th.muted(),
        ));
    }
    if ip.offline {
        out.push(Line::raw(""));
        out.push(Line::styled(
            "(sem conexão: mostrando o último IP)",
            Style::default().fg(th.warn),
        ));
    }
    out
}

fn calendar_lines(now: i64, th: &Theme) -> Vec<Line<'static>> {
    let today = home_src::local(now);
    let cal = home_src::month_grid(today.year, today.month, Some(today.day));
    let mut out = vec![
        Line::styled(cal.title.clone(), th.bold(th.accent2)).centered(),
        Line::styled(cal.lines()[1].clone(), th.muted()).centered(),
    ];
    let highlight = th.selected().add_modifier(Modifier::BOLD);
    for week in &cal.weeks {
        let mut spans = Vec::new();
        for (i, day) in week.iter().enumerate() {
            if i > 0 {
                spans.push(Span::raw(" "));
            }
            let text = day
                .map(|d| format!("{d:>3}"))
                .unwrap_or_else(|| "   ".into());
            let style = if *day == cal.today {
                highlight
            } else {
                th.text()
            };
            spans.push(Span::styled(text, style));
        }
        out.push(Line::from(spans).centered());
    }
    out
}

fn system_lines(
    s: &SysData,
    st: &PanelState,
    panel: &Panel,
    now: i64,
    th: &Theme,
) -> Vec<Line<'static>> {
    let row = |label: &str, value: String, style: Style| {
        Line::from(vec![
            Span::styled(format!("{label:<8} "), th.muted()),
            Span::styled(value, style),
        ])
    };
    let (local, utc) = (home_src::local(now), home_src::utc(now));
    let mut out = vec![
        Line::styled(local.date_text(), th.bold(th.accent2)),
        row("Hora", local.time_text(), th.text()),
        row("UTC", utc.time_text(), th.text()),
    ];
    if let Some(u) = s.uptime {
        out.push(row("Uptime", home_src::format_uptime(u), th.text()));
    }
    if let Some((a, b, c)) = s.load {
        out.push(row("Load", format!("{a:.2} {b:.2} {c:.2}"), th.text()));
    }
    if let Kind::System { url } = &panel.kind {
        // the checked site shows by its host name (`https://example.com/x` -> `example.com`)
        let host = url
            .split("://")
            .last()
            .unwrap_or(url)
            .split('/')
            .next()
            .unwrap_or("site");
        let host = if host.is_empty() { "site" } else { host };
        out.push(match &st.site {
            None => row(host, format!("{} verificando…", spinner()), th.muted()),
            Some(state @ UrlState::Up { .. }) => row(
                host,
                format!("● {}", state.text()),
                Style::default().fg(th.ok),
            ),
            Some(state) => row(
                host,
                format!("○ {}", state.text()),
                Style::default().fg(th.bad),
            ),
        });
    }
    out
}

fn bar(percent: f64, width: usize) -> String {
    let filled = ((percent.clamp(0.0, 100.0) / 100.0) * width as f64).round() as usize;
    format!(
        "{}{}",
        "█".repeat(filled),
        "░".repeat(width.saturating_sub(filled))
    )
}

fn level_color(percent: f64, th: &Theme) -> Color {
    match percent {
        p if p >= 85.0 => th.bad,
        p if p >= 60.0 => th.warn,
        _ => th.ok,
    }
}

fn resource_lines(r: &ResData, width: usize, th: &Theme) -> Vec<Line<'static>> {
    let bar_width = width.saturating_sub(24).clamp(4, 30);
    let meter = |label: &str, percent: f64, detail: String| {
        Line::from(vec![
            Span::styled(format!("{label:<5}"), th.muted()),
            Span::styled(
                bar(percent, bar_width),
                Style::default().fg(level_color(percent, th)),
            ),
            Span::styled(format!(" {percent:>3.0}% {detail}"), th.text()),
        ])
    };
    let mut out = Vec::new();
    match r.cpu_percent {
        Some(p) => out.push(meter("CPU", p, String::new())),
        None => out.push(Line::styled("CPU  medindo…", th.muted())),
    }
    if let Some(m) = &r.mem {
        out.push(meter(
            "Mem",
            m.used_percent(),
            format!(
                "{}/{}",
                home_src::format_kb(m.used_kb()),
                home_src::format_kb(m.total_kb)
            ),
        ));
        if m.swap_total_kb > 0 {
            out.push(meter(
                "Swap",
                m.swap_percent(),
                format!(
                    "{}/{}",
                    home_src::format_kb(m.swap_used_kb()),
                    home_src::format_kb(m.swap_total_kb)
                ),
            ));
        }
    }
    out
}

mod claude;

/// `e` on a Claude card: room per account <-> isometric room.
pub(crate) fn toggle_office() {
    claude::toggle_iso();
}

/// Puts the 3D room's camera on session `idx`; `false` when the 3D room is not the view on.
pub(crate) fn office_focus(idx: usize) -> bool {
    let on = claude::is_3d();
    if on {
        claude::focus_on(idx);
    }
    on
}

pub(crate) fn office_unfocus() {
    claude::focus_off();
}

/// An agent is in focus in the 3D room.
pub(crate) fn office_focused() -> bool {
    claude::focused()
}

/// The camera is flying: redraw fast.
pub(crate) fn office_animating() -> bool {
    claude::animating()
}

/// Session whose desk is under the text cell (`x`, `y`) of the 3D room.
pub(crate) fn office_hit(x: u16, y: u16) -> Option<usize> {
    claude::hit(x, y)
}

#[cfg(test)]
mod tests;
