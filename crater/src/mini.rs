//! `hub mini`: the compact side pane that `scripts/hub-mini` keeps in every tmux window: hardware readings,
//! the systems (same keys as the Sistemas tab) and shortcuts into the full hub. There is one process per window,
//! so what it starts is never killed when it exits: any other pane or hub stops it. The hardware readings and
//! graphs are shared by every window (`Feed`): one panel samples, all of them draw the same state.

use crate::app::{Group, open_url};
use crate::chats::{self, Agent, Chat, Chats};
use crate::{home_src, inspect, projects};
use mod_gpu::Theme;
use mod_gpu::nvidia::{GpuSample, parse_sample};
use ratatui::Frame;
use ratatui::crossterm::event::{
    self, DisableFocusChange, DisableMouseCapture, EnableFocusChange, EnableMouseCapture, Event,
    KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use regolith_core::groups::Groups;
use regolith_core::settings::{self, Settings};
use regolith_core::sync_state::{self, SyncState, Tone};
use serde::{Deserialize, Serialize};
use services::{Service, State, Status};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Conversations listed under the systems.
const CHAT_LIMIT: usize = 30;
const SAMPLE_EVERY: Duration = Duration::from_secs(2);
const SAMPLE_MS: u64 = 2_000;
/// nvidia-smi without a working driver is slow to fail: ask again only now and then.
const NVIDIA_RETRY_MS: u64 = 60_000;
/// A longer hole than this (every panel closed, the PC asleep) starts the graphs over: they are one time line.
const GAP_MS: u64 = 10_000;
/// Samples kept for the graphs: two per column of the widest pane worth drawing.
const HISTORY: usize = 160;
/// Dot bits of a braille cell, as `[column][row from the top]`.
const DOTS: [[u8; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Go {
    Wtf,
    Hub,
}

impl Go {
    fn arg(self) -> &'static str {
        match self {
            Go::Wtf => "wtf",
            Go::Hub => "open",
        }
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Readings {
    pub cpu: Option<f64>,
    pub cpu_temp: Option<i64>,
    pub mem: Option<home_src::Mem>,
    pub nvidia: Option<GpuSample>,
    /// Current and maximum clock of an integrated Intel GPU, in MHz.
    pub intel: Option<(i64, i64)>,
    pub disk_temp: Option<i64>,
    pub fan_rpm: Option<i64>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct History {
    cpu: VecDeque<f64>,
    ram: VecDeque<f64>,
    gpu: VecDeque<f64>,
}

impl History {
    fn push(&mut self, r: &Readings) {
        for (queue, value) in [
            (&mut self.cpu, r.cpu),
            (&mut self.ram, r.mem.map(|m| m.used_percent())),
            (
                &mut self.gpu,
                r.nvidia.as_ref().map(|g| f64::from(g.util_pct)),
            ),
        ] {
            let Some(value) = value else { continue };
            if queue.len() == HISTORY {
                queue.pop_front();
            }
            queue.push_back(value);
        }
    }
}

fn read_number(path: &Path) -> Option<i64> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

/// `file` of the first hwmon chip whose name is one of `names`.
fn hwmon(base: &Path, names: &[&str], file: &str) -> Option<i64> {
    std::fs::read_dir(base).ok()?.flatten().find_map(|entry| {
        let name = std::fs::read_to_string(entry.path().join("name")).ok()?;
        names
            .contains(&name.trim())
            .then(|| read_number(&entry.path().join(file)))?
    })
}

fn intel_clock(base: &Path) -> Option<(i64, i64)> {
    std::fs::read_dir(base).ok()?.flatten().find_map(|entry| {
        let dir = entry.path();
        Some((
            read_number(&dir.join("gt_cur_freq_mhz"))?,
            read_number(&dir.join("gt_max_freq_mhz"))?,
        ))
    })
}

fn nvidia_sample() -> Option<GpuSample> {
    let out = Command::new(mod_gpu::winpath::nvidia_smi_bin())
        .args([
            "--query-gpu=pstate,clocks.gr,clocks.mem,power.draw,temperature.gpu,utilization.gpu,memory.used,memory.free",
            "--format=csv,noheader,nounits",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    parse_sample(String::from_utf8_lossy(&out.stdout).lines().next()?)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// What every panel draws. The first panel to find it stale samples (under a file lock) and writes it back; the
/// others only read it, so all windows show the same numbers and the same graphs.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Shared {
    seq: u64,
    /// Unix time of the last sample, in ms.
    at: u64,
    /// `/proc/stat` counters of the last sample: the CPU % is the change since then, whoever took it.
    cpu_raw: Option<home_src::CpuSample>,
    nvidia_failed: Option<u64>,
    readings: Readings,
    history: History,
}

impl Shared {
    /// One new sample. Everything cheap is read every time, so the graphs have no holes; `nvidia-smi` (slow in WSL)
    /// only when some panel is on screen, otherwise the last GPU reading is kept.
    fn sample(&mut self, nvidia: bool, now: u64) {
        if now.saturating_sub(self.at) > GAP_MS {
            self.history = History::default();
            self.cpu_raw = None;
        }
        let cpu_now = home_src::read_cpu();
        let cpu = self
            .cpu_raw
            .zip(cpu_now)
            .and_then(|(prev, cur)| home_src::cpu_percent(prev, cur));
        self.cpu_raw = cpu_now;

        let mut gpu = self.readings.nvidia.take();
        let may_ask = self
            .nvidia_failed
            .is_none_or(|at| now.saturating_sub(at) >= NVIDIA_RETRY_MS);
        if nvidia && may_ask {
            gpu = nvidia_sample();
            self.nvidia_failed = gpu.is_none().then_some(now);
        }

        let chips = Path::new("/sys/class/hwmon");
        self.readings = Readings {
            cpu,
            cpu_temp: hwmon(chips, &["coretemp", "k10temp"], "temp1_input").map(|t| t / 1000),
            mem: home_src::read_mem(),
            nvidia: gpu,
            intel: intel_clock(Path::new("/sys/class/drm")),
            disk_temp: hwmon(chips, &["nvme"], "temp1_input").map(|t| t / 1000),
            fan_rpm: hwmon(chips, &["asus", "thinkpad"], "fan1_input"),
        };
        self.history.push(&self.readings);
        self.at = now;
        self.seq += 1;
    }
}

/// The shared hardware state on disk (`$XDG_RUNTIME_DIR/regolith-mini-hw.json`, gone on reboot).
struct Feed {
    file: PathBuf,
    lock: PathBuf,
    /// Last state seen: also what is drawn when the file cannot be read or written.
    state: Shared,
    seen: Option<u64>,
}

impl Feed {
    fn new(home: &Path) -> Self {
        let dir = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|d| d.is_dir())
            .unwrap_or_else(|| paths::cache_dir(home));
        Self::at(&dir)
    }

    fn at(dir: &Path) -> Self {
        let _ = std::fs::create_dir_all(dir);
        Self {
            file: dir.join("regolith-mini-hw.json"),
            lock: dir.join("regolith-mini-hw.lock"),
            state: Shared::default(),
            seen: None,
        }
    }

    fn load(&self) -> Option<Shared> {
        serde_json::from_str(&std::fs::read_to_string(&self.file).ok()?).ok()
    }

    /// Written beside and renamed: a panel never reads half a file.
    fn store(&self, state: &Shared) -> std::io::Result<()> {
        let tmp = self
            .file
            .with_extension(format!("json.{}", std::process::id()));
        std::fs::write(&tmp, serde_json::to_vec(state)?)?;
        std::fs::rename(&tmp, &self.file)
    }

    /// Samples when the state is older than `SAMPLE_EVERY` and says whether `state` changed since the last call.
    /// `nvidia` is only asked when this panel is the one sampling.
    fn poll(&mut self, nvidia: impl FnOnce() -> bool) -> bool {
        if let Some(state) = self.load() {
            self.state = state;
        }
        if now_ms().saturating_sub(self.state.at) >= SAMPLE_MS
            && let Ok(lock) = std::fs::OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(&self.lock)
            && lock.try_lock().is_ok()
        {
            // another panel may have sampled between the read and the lock
            if let Some(state) = self.load() {
                self.state = state;
            }
            let now = now_ms();
            if now.saturating_sub(self.state.at) >= SAMPLE_MS {
                self.state.sample(nvidia(), now);
                let _ = self.store(&self.state);
            }
        }
        let fresh = self.seen != Some(self.state.seq);
        self.seen = Some(self.state.seq);
        fresh
    }
}

fn load_color(percent: f64, th: &Theme) -> Color {
    match percent {
        p if p >= 85.0 => th.bad,
        p if p >= 60.0 => th.warn,
        _ => th.ok,
    }
}

fn temp_span(celsius: i64, th: &Theme) -> Span<'static> {
    let color = match celsius {
        t if t >= 85 => th.bad,
        t if t >= 70 => th.warn,
        _ => th.muted,
    };
    format!(" {celsius}°C").fg(color)
}

/// Filled area in braille dots, as `height` rows of cells: two samples per cell, newest at the right. Each cell
/// keeps its dot bits and whether it holds the top of a column (drawn bright; the fill below is dimmer).
fn area(values: &VecDeque<f64>, max: f64, width: usize, height: usize) -> Vec<Vec<(u8, bool)>> {
    let mut cells = vec![vec![(0u8, false); width]; height];
    let (columns, levels) = (width * 2, height * 4);
    let skip = values.len().saturating_sub(columns);
    let start = columns - (values.len() - skip);
    for (i, value) in values.iter().skip(skip).enumerate() {
        let x = start + i;
        // at least one dot: the floor of the graph stays visible at 0%
        let top =
            (((value / max).clamp(0.0, 1.0) * levels as f64).round() as usize).clamp(1, levels);
        for level in 0..top {
            let row = levels - 1 - level;
            let cell = &mut cells[row / 4][x / 2];
            cell.0 |= DOTS[x % 2][row % 4];
            cell.1 |= level == top - 1;
        }
    }
    cells
}

/// `a` mixed with `b`, `t` being the share of `a` (colors that are not RGB stay `a`).
fn blend(a: Color, b: Color, t: f64) -> Color {
    match (a, b) {
        (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) => {
            let mix = |x: u8, y: u8| (f64::from(x) * t + f64::from(y) * (1.0 - t)).round() as u8;
            Color::Rgb(mix(r1, r2), mix(g1, g2), mix(b1, b2))
        }
        _ => a,
    }
}

/// Top of the scale: the smallest of 25/50/100 % that holds every sample on screen, so a calm CPU still shows
/// its peaks instead of a flat line on the floor.
fn scale(values: &VecDeque<f64>, samples: usize) -> f64 {
    let peak = values
        .iter()
        .rev()
        .take(samples)
        .fold(0.0, |m: f64, v| m.max(*v));
    [25.0, 50.0, 100.0]
        .into_iter()
        .find(|s| peak <= *s)
        .unwrap_or(100.0)
}

/// Width taken by the scale label at the right of a graph (`" 100%"`).
const LABEL: usize = 5;

/// One graph: the area in `color` (bright edge, fill fading toward the bottom) and the top of its scale.
fn graph(
    values: &VecDeque<f64>,
    max: Option<f64>,
    width: usize,
    height: usize,
    color: Color,
    th: &Theme,
) -> Vec<Line<'static>> {
    let cols = width.saturating_sub(LABEL).max(4);
    let top = max.unwrap_or_else(|| scale(values, cols * 2));
    let cells = area(values, top, cols, height);
    cells
        .iter()
        .enumerate()
        .map(|(row, cells)| {
            let fill = blend(
                color,
                th.selected_bg,
                0.75 - 0.4 * row as f64 / height.max(1) as f64,
            );
            let mut spans = vec![Span::raw(" ")];
            spans.extend(cells.iter().map(|(bits, edge)| {
                let dot = char::from_u32(0x2800 + u32::from(*bits)).filter(|_| *bits != 0);
                dot.unwrap_or(' ')
                    .to_string()
                    .fg(if *edge { color } else { fill })
            }));
            let label = if row == 0 {
                format!("{:>width$}", format!("{top:.0}%"), width = LABEL)
            } else {
                " ".repeat(LABEL)
            };
            spans.push(label.fg(th.muted));
            Line::from(spans)
        })
        .collect()
}

/// Title on the left, current values pushed to the right edge.
fn header(title: &str, values: Vec<Span<'static>>, width: usize, th: &Theme) -> Line<'static> {
    let used = title.chars().count()
        + values
            .iter()
            .map(|s| s.content.chars().count())
            .sum::<usize>();
    let mut spans = vec![
        format!(" {title}").fg(th.text).bold(),
        " ".repeat(width.saturating_sub(used).max(1)).into(),
    ];
    spans.extend(values);
    Line::from(spans)
}

/// `Acme — Backend` shows as `Backend`: the project is already the header above it.
fn short_name(name: &str) -> &str {
    name.rsplit_once("— ").map_or(name, |(_, short)| short)
}

/// What a click on a line does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Click {
    Item(Item),
    /// Index in the list of systems on screen.
    System(usize),
    Group,
    /// The agent tabs above the history: a click shows the next one.
    Agent,
}

type Row = (Line<'static>, Option<Click>);

/// What sits under the systems list; the cursor walks into it after the last system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    /// One conversation of the Claude history, newest first.
    Chat(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Start,
    Stop,
    StartProject,
    StopProject,
}

pub struct Panel {
    services: Vec<Arc<Service>>,
    /// Which systems CONFIG hides (the file is re-read on every sample).
    settings: Settings,
    readings: Readings,
    history: History,
    /// Size of the pane, which sets how big the graphs are.
    size: (u16, u16),
    /// Services of the sub-tab on screen, with their last status.
    shown: Vec<(Arc<Service>, Status)>,
    group: Group,
    groups: Groups,
    /// Cursor over the systems and then the `SHORTCUTS`, as one list.
    selected: usize,
    /// Where Ctrl+↑ goes back to after Ctrl+↓ left the systems.
    last_system: usize,
    /// Recent Claude Code conversations of both accounts, listed under the systems.
    chats: Chats,
    /// Whose conversations the list shows.
    agent: Agent,
    home: PathBuf,
    focused: bool,
    confirm: Option<Act>,
    notice: Option<String>,
    /// Last status of each system (`project/id`), written by the background `probe`.
    probed: Arc<Mutex<HashMap<String, Status>>>,
    /// A probe is running: the next one waits for it.
    probing: Arc<AtomicBool>,
    /// A probe finished since the last `refresh`.
    fresh: Arc<AtomicBool>,
    /// Last round of the automatic sync between machines (`hub-sync auto`), re-read on every sample.
    sync: Option<SyncState>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Out {
    Nothing,
    Go(Go),
    Config,
    /// Index of the conversation to resume in a new window.
    Resume(usize),
    Log(std::path::PathBuf),
    /// Give the keyboard back to the pane being worked on.
    Back,
}

impl Panel {
    pub fn new(services: Vec<Arc<Service>>) -> Self {
        Self {
            services,
            settings: Settings::default(),
            readings: Readings::default(),
            history: History::default(),
            size: (40, 34),
            shown: Vec::new(),
            group: Group(Groups::default().rest()),
            groups: Groups::default(),
            selected: 0,
            last_system: 0,
            chats: Chats::default(),
            agent: Agent::default(),
            home: PathBuf::new(),
            focused: false,
            confirm: None,
            notice: None,
            probed: Arc::default(),
            probing: Arc::default(),
            fresh: Arc::default(),
            sync: None,
        }
    }

    fn key(s: &Service) -> String {
        format!("{}/{}", s.project(), s.id())
    }

    /// Probes the systems on screen in a thread: closed ports wait up to 300 ms each (WSL's mirrored
    /// network does not refuse them), which froze the panel and its keys when done in the draw loop.
    fn probe(&self) {
        if self.probing.swap(true, Ordering::AcqRel) {
            return;
        }
        let list: Vec<Arc<Service>> = self.shown.iter().map(|(s, _)| Arc::clone(s)).collect();
        let (probed, probing, fresh) = (
            Arc::clone(&self.probed),
            Arc::clone(&self.probing),
            Arc::clone(&self.fresh),
        );
        std::thread::spawn(move || {
            let statuses = services::statuses(&list);
            let mut map = probed.lock().unwrap_or_else(|e| e.into_inner());
            for (s, status) in list.iter().zip(statuses) {
                map.insert(Self::key(s), status);
            }
            drop(map);
            fresh.store(true, Ordering::Release);
            probing.store(false, Ordering::Release);
        });
    }

    /// True once after a background probe finished.
    fn take_fresh(&self) -> bool {
        self.fresh.swap(false, Ordering::AcqRel)
    }

    fn status_of(&self, s: &Service) -> Status {
        // tests read the status directly: they need the real state, not the stand-in
        if cfg!(test) {
            return s.status();
        }
        let map = self.probed.lock().unwrap_or_else(|e| e.into_inner());
        map.get(&Self::key(s))
            .cloned()
            .unwrap_or_else(|| s.pending_status())
    }

    /// Only the sub-tab on screen is probed: production checks go over ssh and the network.
    fn refresh(&mut self) {
        // a cursor on a shortcut stays on it when the number of systems changes
        let before = self.shown.len();
        let shortcut = self.selected.checked_sub(before).filter(|_| before > 0);
        self.shown = self
            .services
            .iter()
            .filter(|s| self.groups.of_mode(s.project(), s.id(), s.mode()) == self.group.0)
            .filter(|s| !self.settings.hides(s.project(), s.id()))
            .map(|s| (Arc::clone(s), self.status_of(s)))
            .collect();
        let len = self.shown.len();
        self.selected = match shortcut {
            Some(i) => len + i.min(self.items().len() - 1),
            None => self.selected.min(len.saturating_sub(1)),
        };
    }

    fn set_group(&mut self, group: Group) {
        if self.group != group {
            (self.group, self.selected, self.confirm) = (group, 0, None);
            self.refresh();
            self.probe();
        }
    }

    /// Shows the history of another agent; the cursor stays on the list when it was there.
    fn set_agent(&mut self, agent: Agent) {
        self.agent = agent;
        self.chats.reload(&self.home, agent, CHAT_LIMIT);
        let end = (self.shown.len() + self.chats.list.len()).saturating_sub(1);
        self.selected = self.selected.min(end);
    }

    fn other_group(&self) -> Group {
        Group((self.group.0 + 1) % self.groups.len().max(1))
    }

    fn items(&self) -> Vec<Item> {
        (0..self.chats.list.len()).map(Item::Chat).collect()
    }

    /// The item under the cursor, when it is past the systems.
    fn shortcut(&self) -> Option<Item> {
        let i = self.selected.checked_sub(self.shown.len())?;
        self.items().get(i).copied()
    }

    fn activate(&mut self, item: Item) -> Out {
        match item {
            Item::Chat(i) => Out::Resume(i),
        }
    }

    /// Ctrl+↓ jumps to the shortcuts and Ctrl+↑ back to the system the cursor was on.
    pub fn jump(&mut self, down: bool) {
        (self.confirm, self.notice) = (None, None);
        let len = self.shown.len();
        if down && self.selected < len {
            (self.last_system, self.selected) = (self.selected, len);
        } else if !down && self.selected >= len {
            self.selected = self.last_system.min(len.saturating_sub(1));
        }
    }

    /// Production and whole-project stops wait for `y`.
    fn ask(&mut self, act: Act) {
        // on a shortcut there is no system to act on
        if self.shown.get(self.selected).is_none() {
            return;
        }
        if self.groups.confirms(self.group.0) || act == Act::StopProject {
            self.confirm = Some(act);
        } else {
            self.run_act(act);
        }
    }

    fn run_act(&mut self, act: Act) {
        let Some((current, _)) = self.shown.get(self.selected) else {
            return;
        };
        let targets: Vec<Arc<Service>> = match act {
            Act::Start | Act::Stop => vec![Arc::clone(current)],
            Act::StartProject | Act::StopProject => self
                .shown
                .iter()
                .filter(|(s, _)| s.group_name() == current.group_name())
                .map(|(s, _)| Arc::clone(s))
                .collect(),
        };
        self.notice = None;
        for svc in targets {
            if svc.read_only() {
                self.notice = Some("Somente leitura.".into());
            } else if matches!(act, Act::Start | Act::StartProject) {
                svc.start();
            } else if svc.can_stop() {
                svc.stop_in_background();
            } else if act == Act::Stop {
                self.notice = Some("Subiu fora do hub: pare onde ligou.".into());
            }
        }
        self.refresh();
        self.probe();
    }

    fn running(&self) -> bool {
        self.shown
            .get(self.selected)
            .is_some_and(|(_, s)| !matches!(s.state, State::Stopped | State::Unreachable))
    }

    /// Same keys as the Sistemas tab of the full hub.
    pub fn on_key(&mut self, code: KeyCode) -> Out {
        if let Some(act) = self.confirm.take() {
            if matches!(code, KeyCode::Char('y') | KeyCode::Enter) {
                self.run_act(act);
            } else {
                self.notice = Some("Cancelado.".into());
            }
            return Out::Nothing;
        }
        self.notice = None;
        let last = (self.shown.len() + self.items().len()).saturating_sub(1);
        match code {
            KeyCode::Char('j') | KeyCode::Down => self.selected = (self.selected + 1).min(last),
            KeyCode::Char('k') | KeyCode::Up => self.selected = self.selected.saturating_sub(1),
            KeyCode::Tab if self.shortcut().is_some() => self.set_agent(self.agent.next()),
            KeyCode::BackTab => self.set_agent(self.agent.prev()),
            KeyCode::Char('a') => self.set_agent(self.agent.next()),
            KeyCode::Char('A') => self.set_agent(self.agent.prev()),
            KeyCode::Char(c @ '1'..='6')
                if self.shortcut().is_some() && (c as usize - '1' as usize) < Agent::ALL.len() =>
            {
                self.set_agent(Agent::ALL[c as usize - '1' as usize])
            }
            KeyCode::Char(c @ '1'..='9') if (c as usize - '1' as usize) < self.groups.len() => {
                self.set_group(Group(c as usize - '1' as usize))
            }
            KeyCode::Tab | KeyCode::Char(',' | '.') => self.set_group(self.other_group()),
            KeyCode::Char('s') => self.ask(Act::Start),
            KeyCode::Char('x') => self.ask(Act::Stop),
            KeyCode::Enter | KeyCode::Char(' ') => {
                if let Some(item) = self.shortcut() {
                    return self.activate(item);
                }
                self.ask(if self.running() {
                    Act::Stop
                } else {
                    Act::Start
                });
            }
            KeyCode::Char('P') => self.ask(Act::StartProject),
            KeyCode::Char('X') => self.ask(Act::StopProject),
            KeyCode::Char('o') => {
                if let Some((svc, _)) = self.shown.get(self.selected) {
                    open_url(svc.url());
                }
            }
            KeyCode::Char('l') => match self.shown.get(self.selected) {
                Some((svc, _)) if svc.log_file().exists() => {
                    return Out::Log(svc.log_file().to_path_buf());
                }
                Some(_) => self.notice = Some("Sem log ainda.".into()),
                None => {}
            },
            KeyCode::Char('O') => return Out::Config,
            KeyCode::Char('w') => return Out::Go(Go::Wtf),
            KeyCode::Char('h') => return Out::Go(Go::Hub),
            KeyCode::Char('q') | KeyCode::Esc => return Out::Back,
            _ => {}
        }
        Out::Nothing
    }

    fn on_click(&mut self, click: Click) -> Out {
        match click {
            Click::Item(item) => {
                if let Some(i) = self.items().iter().position(|x| *x == item) {
                    (self.selected, self.confirm) = (self.shown.len() + i, None);
                }
                return self.activate(item);
            }
            Click::System(i) => (self.selected, self.confirm) = (i, None),
            Click::Group => self.set_group(self.other_group()),
            Click::Agent => self.set_agent(self.agent.next()),
        }
        Out::Nothing
    }

    /// Every line of the pane, with what a click on it does.
    fn rows(&self, th: &Theme) -> Vec<Row> {
        let r = &self.readings;
        // which side has the keyboard is said by the tmux border title (`scripts/hub-mini`)
        let mut out: Vec<Row> = Vec::new();
        let graphs = hardware(r, &self.history, self.size, th);
        out.extend(graphs.into_iter().map(|line| (line, None)));

        out.push((Line::default(), None));
        let mut header = vec![" SISTEMAS  ".fg(th.accent).bold()];
        for (i, group) in self.groups.list().iter().enumerate() {
            if i > 0 {
                header.push(" | ".fg(th.muted));
            }
            let span = group.nome.clone();
            header.push(if self.group.0 == i {
                span.fg(th.accent).bold().underlined()
            } else {
                span.fg(th.muted)
            });
        }
        out.push((Line::from(header), Some(Click::Group)));
        if self.shown.is_empty() {
            out.push((Line::from(" nenhum sistema".fg(th.muted)), None));
        }
        let mut project = None;
        for (i, (_, s)) in self.shown.iter().enumerate() {
            if project != Some(&s.group_name) {
                project = Some(&s.group_name);
                out.push((
                    Line::from(format!(" {}", s.group_name).fg(th.accent2)),
                    None,
                ));
            }
            let (mark, color) = match s.state {
                State::Running => ("●", th.ok),
                State::Partial | State::Starting => ("◐", th.warn),
                State::Unreachable => ("✕", th.bad),
                State::Stopped => ("○", th.muted),
            };
            let selected = self.focused && i == self.selected;
            let name = if s.state == State::Stopped && !selected {
                th.muted
            } else {
                th.text
            };
            let note = s
                .activity
                .map(|a| a.to_string().fg(th.warn))
                .or_else(|| s.error.is_some().then(|| "erro (l)".fg(th.bad)));
            let mut line = Line::from(vec![
                if selected { " ▌" } else { "  " }.fg(th.accent),
                format!("{mark} ").fg(color),
                format!("{:<22}", short_name(&s.name)).fg(name),
            ]);
            line.spans.extend(note);
            if selected {
                line = line.style(Style::default().bg(th.selected_bg));
            }
            out.push((line, Some(Click::System(i))));
        }
        if let Some(act) = self.confirm {
            let what = match act {
                Act::Start => "Ligar",
                Act::Stop => "Parar",
                Act::StartProject => "Ligar o projeto",
                Act::StopProject => "Parar o projeto",
            };
            out.push((
                Line::from(format!(" {what}? y confirma").fg(th.warn).bold()),
                None,
            ));
        } else if let Some(notice) = &self.notice {
            out.push((Line::from(format!(" {notice}").fg(th.warn)), None));
        }

        out.push((Line::default(), None));
        out.push((self.sync_line(now_ms() / 1000, th), None));
        out.push((
            Line::from(format!(" {}", "─".repeat(36)).fg(th.muted)),
            None,
        ));
        let mut tabs = vec![" ".into()];
        for (i, agent) in Agent::ALL.iter().enumerate() {
            if i > 0 {
                tabs.push(" ".into());
            }
            let span = agent.label().to_string();
            tabs.push(if *agent == self.agent {
                span.fg(th.accent).bold().underlined()
            } else {
                span.fg(th.muted)
            });
        }
        out.push((Line::from(tabs), Some(Click::Agent)));
        for (i, item) in self.items().into_iter().enumerate() {
            let selected = self.focused && self.selected == self.shown.len() + i;
            out.push((self.item_line(item, selected, th), Some(Click::Item(item))));
        }
        if self.chats.list.is_empty() {
            out.push((
                Line::from(" nenhuma conversa deste agente".fg(th.muted)),
                None,
            ));
        }
        out
    }

    /// `SYNC` and how the last `hub-sync auto` went, cut to the pane.
    fn sync_line(&self, now: u64, th: &Theme) -> Line<'static> {
        let (mark, text, color) = match &self.sync {
            None => ("·", "sem registro (abra um terminal)".to_string(), th.muted),
            Some(state) => {
                let (tone, text) = state.describe(now);
                match tone {
                    Tone::Ok => ("✓", text, th.ok),
                    Tone::Busy => ("⟳", text, th.warn),
                    Tone::Bad => ("✕", text, th.bad),
                }
            }
        };
        let room = usize::from(self.size.0).saturating_sub(10).max(8);
        let text: String = if text.chars().count() > room {
            text.chars().take(room - 1).chain(['…']).collect()
        } else {
            text
        };
        Line::from(vec![
            " SYNC  ".fg(th.accent).bold(),
            format!("{mark} ").fg(color),
            text.fg(if color == th.muted { th.muted } else { th.text }),
        ])
    }

    fn item_line(&self, item: Item, selected: bool, th: &Theme) -> Line<'static> {
        let Item::Chat(i) = item;
        let Some(chat) = self.chats.list.get(i) else {
            return Line::default();
        };
        let age = chats::age(chat.modified, SystemTime::now());
        let width = usize::from(self.size.0).max(20);
        let room = width.saturating_sub(age.chars().count() + 6);
        let mut title: String = chat.title.chars().take(room).collect();
        if chat.title.chars().count() > room {
            title.pop();
            title.push('…');
        }
        let pad = " ".repeat(room.saturating_sub(title.chars().count()));
        // personal account marked, so the same title on both accounts is told apart
        let mark = if chat.personal { " ◦" } else { " •" };
        // a solid button, so it never looks like one more system
        if selected {
            Line::from(format!("{mark} {title}{pad} {age}"))
                .style(Style::default().bg(th.accent).fg(Color::Black).bold())
        } else {
            Line::from(vec![
                format!("{mark} ").fg(if chat.personal { th.accent2 } else { th.muted }),
                format!("{title}{pad}").fg(th.text),
                format!(" {age}").fg(th.muted),
            ])
        }
    }

    /// Lines scrolled away so the cursor stays on a short pane.
    fn scroll(&self, rows: &[Row], height: usize) -> usize {
        if !self.focused || rows.len() <= height {
            return 0;
        }
        let cursor = self
            .shortcut()
            .map_or(Click::System(self.selected), Click::Item);
        rows.iter()
            .position(|(_, c)| *c == Some(cursor))
            .map_or(0, |at| (at + 3).saturating_sub(height))
    }
}

/// Rows of each graph: tall enough to see the peaks, shorter in a low pane so the systems keep their room.
fn graph_rows(height: u16) -> usize {
    match height {
        h if h >= 40 => 4,
        h if h >= 30 => 3,
        _ => 2,
    }
}

fn hardware(r: &Readings, h: &History, size: (u16, u16), th: &Theme) -> Vec<Line<'static>> {
    let width = usize::from(size.0.saturating_sub(2)).clamp(10, HISTORY / 2 + LABEL);
    let rows = graph_rows(size.1);
    let value = |v: Option<f64>| v.map_or("…".into(), |p| format!("{p:.0}%"));

    let load = r.cpu.map_or(th.muted, |p| load_color(p, th));
    let mut cpu = vec![value(r.cpu).fg(load).bold()];
    cpu.extend(r.cpu_temp.map(|t| temp_span(t, th)));
    let mut out = vec![header("CPU", cpu, width, th)];
    out.extend(graph(&h.cpu, None, width, rows, th.accent, th));
    out.push(Line::default());

    let mut ram = Vec::new();
    if let Some(m) = r.mem {
        ram.push(format!("{:.1} GiB · ", m.used_kb() as f64 / 1_048_576.0).fg(th.muted));
    }
    let used = r.mem.map(|m| m.used_percent());
    ram.push(
        value(used)
            .fg(used.map_or(th.muted, |p| load_color(p, th)))
            .bold(),
    );
    out.push(header("Memória", ram, width, th));
    // memory moves slowly: a fixed 0-100 % scale, or every MiB would look like a peak
    out.extend(graph(&h.ram, Some(100.0), width, rows, th.accent2, th));
    out.push(Line::default());

    if let Some(g) = &r.nvidia {
        let gib = |mb: i32| f64::from(mb) / 1024.0;
        let util = f64::from(g.util_pct);
        let gpu = vec![
            format!(
                "{:.1}/{:.0} GiB · ",
                gib(g.vram_used_mb),
                gib(g.vram_used_mb + g.vram_free_mb)
            )
            .fg(th.muted),
            value(Some(util)).fg(load_color(util, th)).bold(),
            temp_span(i64::from(g.temp_c), th),
        ];
        out.push(header("GPU", gpu, width, th));
        out.extend(graph(&h.gpu, None, width, rows, th.ok, th));
    }
    if let Some((cur, max)) = r.intel {
        let clock = format!("{cur}/{max} MHz");
        out.push(Line::from(vec![" iGPU ".fg(th.muted), clock.fg(th.text)]));
    }
    if r.nvidia.is_none() {
        out.push(Line::from(" NVIDIA sem leitura".fg(th.muted)));
    }
    let mut other = Vec::new();
    if let Some(t) = r.disk_temp {
        other.push(" SSD".fg(th.muted));
        other.push(temp_span(t, th));
    }
    if let Some(rpm) = r.fan_rpm {
        other.push(format!("  fan {rpm} rpm").fg(th.muted));
    }
    out.push(Line::from(other));
    out
}

fn draw(f: &mut Frame, panel: &mut Panel) -> (Vec<Row>, usize) {
    let area = f.area();
    panel.size = (area.width, area.height);
    let rows = panel.rows(&mod_gpu::active_theme());
    let offset = panel.scroll(&rows, usize::from(area.height));
    let text: Vec<Line> = rows
        .iter()
        .skip(offset)
        .map(|(line, _)| line.clone())
        .collect();
    f.render_widget(Paragraph::new(text), area);
    (rows, offset)
}

fn tmux_output(args: &[&str]) -> Option<String> {
    let out = Command::new("tmux")
        .args(args)
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Whether any mini panel is on screen (`nvidia-smi` is only worth asking then). Outside tmux: yes.
fn someone_sees(pane: Option<&str>) -> bool {
    if pane.is_none() {
        return true;
    }
    tmux_output(&[
        "list-panes",
        "-a",
        "-F",
        "#{@hub_mini}#{window_active}#{?session_attached,1,0}",
    ])
    .is_none_or(|out| out.lines().any(|l| l == "111"))
}

/// Only the pane someone can see does any work. Outside tmux it is always visible.
fn visible(pane: Option<&str>) -> bool {
    let Some(pane) = pane else {
        return true;
    };
    tmux_output(&[
        "display-message",
        "-p",
        "-t",
        pane,
        "#{window_active} #{session_attached}",
    ])
    .is_none_or(|v| {
        let mut it = v.split_whitespace();
        it.next() == Some("1") && it.next() != Some("0")
    })
}

/// Whether tmux has this pane as the active one of an active, attached window. Terminal focus events
/// are not enough: through WSL's ConPTY they get lost or arrive out of order, and the panel stayed
/// without its cursor (looking frozen) until a key came. `None` outside tmux or when tmux fails.
fn tmux_focused(pane: Option<&str>) -> Option<bool> {
    let v = tmux_output(&[
        "display-message",
        "-p",
        "-t",
        pane?,
        "#{pane_active}#{window_active}#{?session_attached,1,0}",
    ])?;
    Some(v == "111")
}

/// Hands the keyboard back to the pane being worked on, then runs the shortcut.
fn follow(go: Go, home: &Path, pane: Option<&str>) {
    let Some(pane) = pane else {
        return;
    };
    let _ = tmux_output(&["last-pane", "-t", pane]);
    let ids = tmux_output(&[
        "display-message",
        "-p",
        "-t",
        pane,
        "#{client_name}\t#{session_id}",
    ])
    .unwrap_or_default();
    let (client, session) = ids.split_once('\t').unwrap_or_default();
    let _ = Command::new(home.join(".local/bin/hub-mini"))
        .args([go.arg(), client, session])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn all_systems(home: &Path) -> anyhow::Result<Vec<Arc<Service>>> {
    let projects_dir = std::env::var_os("HUB_TUI_PROJECTS")
        .map(Into::into)
        .unwrap_or_else(|| paths::conf_file(home, "projects"));
    let log_dir = paths::cache_dir(home);
    let root = std::env::current_dir()?;
    let mut loaded = projects::Loaded::default();
    for name in projects::list(&projects_dir) {
        loaded.add_project(&projects_dir, &name, &root, &log_dir)?;
    }
    services::sort_by_group(
        &mut loaded.services,
        &regolith_core::products::registered(home),
    );
    Ok(loaded.services)
}

/// The log opens over the whole window: the pane is too narrow to read it.
fn show_log(log: &Path, pane: Option<&str>) {
    let Some(pane) = pane else {
        return;
    };
    let mut popup = Command::new("tmux");
    popup
        .args([
            "display-popup",
            "-t",
            pane,
            "-E",
            "-w",
            "85%",
            "-h",
            "80%",
            "--",
        ])
        .args(["less", "-R", "+G"])
        .arg(log);
    std::thread::spawn(move || popup.status());
}

/// A popup over the whole window, run without blocking the pane.
fn popup(pane: Option<&str>, title: &str, program: &Path, args: &[&str]) {
    let Some(pane) = pane else {
        return;
    };
    let mut popup = Command::new("tmux");
    popup
        .args(["display-popup", "-t", pane, "-T", title])
        .args(["-E", "-w", "80%", "-h", "80%", "--"])
        .arg(program)
        .args(args);
    std::thread::spawn(move || popup.status());
}

/// A new tmux window that reopens the conversation in its folder: Claude on the account it came from, the
/// other agents by their own resume flag.
fn resume_args(chat: &Chat, home: &Path) -> Result<Vec<String>, String> {
    let cwd = if chat.cwd.is_dir() {
        chat.cwd.clone()
    } else {
        home.to_path_buf()
    };
    let (program, args) = chat.agent.resume(&chat.id);
    if chat.agent == Agent::Claude {
        let mut launch = inspect::claude(chat.personal, &cwd, &inspect::find_in_path, home)?;
        launch.args.extend(args);
        return Ok(inspect::tmux_window_args(&launch));
    }
    let path =
        inspect::find_in_path(program).ok_or_else(|| format!("{program} não está no PATH"))?;
    let mut out: Vec<String> = ["new-window", "-n", program, "-c"].map(String::from).into();
    out.push(cwd.to_string_lossy().into_owned());
    out.push("--".into());
    out.push(path.to_string_lossy().into_owned());
    out.extend(args);
    Ok(out)
}

fn resume(chat: &Chat, home: &Path, pane: Option<&str>) -> Result<(), String> {
    let pane = pane.ok_or("fora do tmux")?;
    let args = resume_args(chat, home)?;
    let _ = tmux_output(&["last-pane", "-t", pane]);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    tmux_output(&args)
        .map(drop)
        .ok_or_else(|| "o tmux não abriu a janela".to_string())
}

pub fn run(home: &Path) -> anyhow::Result<()> {
    let mut panel = Panel::new(all_systems(home)?);
    let settings_file = settings::path(home);
    panel.groups = Groups::load(home);
    panel.group = Group(panel.groups.rest());
    panel.home = home.to_path_buf();
    let pane = std::env::var("TMUX_PANE").ok();
    let mut feed = Feed::new(home);
    let mut terminal = ratatui::init();
    let out = &mut std::io::stdout();
    ratatui::crossterm::execute!(out, EnableMouseCapture, EnableFocusChange)?;
    let result = (|| -> anyhow::Result<()> {
        let (mut rows, mut offset) = (Vec::new(), 0);
        let mut sampled: Option<Instant> = None;
        let mut dirty = true;
        let mut on_screen = true;
        loop {
            let due = sampled.is_none_or(|t| t.elapsed() >= SAMPLE_EVERY);
            // every pane follows the shared state each turn (a small file), hidden ones too: switching windows
            // shows the same graph at once instead of a stale one
            if feed.poll(|| someone_sees(pane.as_deref())) {
                panel.readings = feed.state.readings.clone();
                panel.history = feed.state.history.clone();
                dirty = true;
            }
            if due {
                let shown = sampled.is_none() || visible(pane.as_deref());
                on_screen = shown;
                if shown {
                    panel.settings = Settings::load(&settings_file);
                    panel.sync = sync_state::load(home);
                    panel.chats.reload(home, panel.agent, CHAT_LIMIT);
                    panel.refresh();
                    panel.probe();
                    dirty = true;
                }
                sampled = Some(Instant::now());
            }
            if panel.take_fresh() {
                panel.refresh();
                dirty = true;
            }
            if dirty {
                terminal.draw(|f| (rows, offset) = draw(f, &mut panel))?;
                dirty = false;
            }
            if !event::poll(Duration::from_millis(500))? {
                // a lost focus event is fixed within half a second (only the window on screen asks)
                if on_screen
                    && let Some(focused) = tmux_focused(pane.as_deref())
                    && focused != panel.focused
                {
                    (panel.focused, dirty) = (focused, true);
                    if !focused {
                        panel.confirm = None;
                    }
                }
                continue;
            }
            dirty = true;
            let event = event::read()?;
            // keys and clicks only reach the active pane
            if matches!(event, Event::Key(_) | Event::Mouse(_)) {
                panel.focused = true;
            }
            let act = match event {
                Event::Key(k) if k.kind == KeyEventKind::Press => match k.code {
                    KeyCode::Up | KeyCode::Down if k.modifiers.contains(KeyModifiers::CONTROL) => {
                        panel.jump(k.code == KeyCode::Down);
                        Out::Nothing
                    }
                    code => panel.on_key(code),
                },
                Event::Mouse(m) if m.kind == MouseEventKind::Down(MouseButton::Left) => rows
                    .get(usize::from(m.row) + offset)
                    .and_then(|(_, click)| *click)
                    .map_or(Out::Nothing, |click| panel.on_click(click)),
                // tmux has the last word: a late focus-out after coming back must not hide the cursor
                Event::FocusGained | Event::FocusLost => {
                    let gained = matches!(event, Event::FocusGained);
                    panel.focused = tmux_focused(pane.as_deref()).unwrap_or(gained);
                    if !panel.focused {
                        panel.confirm = None;
                    }
                    Out::Nothing
                }
                _ => Out::Nothing,
            };
            match act {
                Out::Nothing => {}
                Out::Go(go) => follow(go, home, pane.as_deref()),
                Out::Config => popup(
                    pane.as_deref(),
                    " configurações ",
                    &home.join(".local/bin/hub"),
                    &["config"],
                ),
                Out::Resume(i) => {
                    if let Some(chat) = panel.chats.list.get(i) {
                        panel.notice = resume(chat, home, pane.as_deref()).err();
                        dirty = true;
                    }
                }
                Out::Log(log) => show_log(&log, pane.as_deref()),
                Out::Back => {
                    if let Some(pane) = pane.as_deref() {
                        let _ = tmux_output(&["last-pane", "-t", pane]);
                    }
                }
            }
        }
    })();
    let out = &mut std::io::stdout();
    let _ = ratatui::crossterm::execute!(out, DisableFocusChange, DisableMouseCapture);
    ratatui::restore();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panel(toml: &str, project: &str) -> Panel {
        let dir = std::env::temp_dir().join(format!("hub-mini-{project}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let registry = dir.join("services.toml");
        std::fs::write(&registry, toml).unwrap();
        let mut p = Panel::new(services::load_project(project, &registry, &dir, &dir).unwrap());
        p.refresh();
        p
    }

    const TWO: &str = "[back]\nname = \"X — Backend\"\n[front]\nname = \"X — Frontend\"\n";

    fn text(p: &Panel) -> Vec<String> {
        p.rows(&mod_gpu::active_theme())
            .iter()
            .map(|(l, _)| l.to_string().trim_end().to_string())
            .collect()
    }

    #[test]
    fn cursor_only_shows_with_the_focus() {
        let mut p = panel(TWO, "foco");
        assert!(!text(&p).iter().any(|l| l.contains('▌')));
        p.focused = true;
        p.on_key(KeyCode::Char('j'));
        assert!(text(&p).iter().any(|l| l.starts_with(" ▌○ Frontend")));
    }

    fn chat(id: &str, title: &str, personal: bool) -> Chat {
        Chat {
            agent: Agent::Claude,
            id: id.into(),
            title: title.into(),
            cwd: PathBuf::from("/nao/existe"),
            personal,
            modified: SystemTime::now(),
        }
    }

    #[test]
    fn the_cursor_walks_from_the_systems_into_the_chats() {
        let mut p = panel(TWO, "atalho");
        p.chats.list = vec![chat("a", "Login quebrado", false), chat("b", "Outra", true)];
        p.focused = true;
        for _ in 0..2 {
            p.on_key(KeyCode::Char('j'));
        }
        assert!(text(&p).iter().any(|l| l.starts_with(" • Login quebrado")));
        assert!(!text(&p).iter().any(|l| l.contains('▌')));
        // no system under the cursor: nothing to start, stop or confirm
        p.on_key(KeyCode::Char('X'));
        p.on_key(KeyCode::Char('s'));
        assert_eq!((p.confirm, p.notice.as_deref()), (None, None));
        assert_eq!(p.on_key(KeyCode::Enter), Out::Resume(0));
        p.on_key(KeyCode::Char('j'));
        assert_eq!(p.on_key(KeyCode::Enter), Out::Resume(1));
        // the end of the list holds
        p.on_key(KeyCode::Char('j'));
        assert_eq!(p.shortcut(), Some(Item::Chat(1)));
        for _ in 0..2 {
            p.on_key(KeyCode::Char('k'));
        }
        assert!(text(&p).iter().any(|l| l.starts_with(" ▌○ Frontend")));
    }

    #[test]
    fn an_empty_history_says_so_and_a_click_resumes() {
        let mut p = panel(TWO, "vazio");
        assert!(text(&p).iter().any(|l| l.contains("nenhuma conversa")));
        p.chats.list = vec![chat("a", "Um", false)];
        assert_eq!(p.on_click(Click::Item(Item::Chat(0))), Out::Resume(0));
    }

    #[test]
    fn resuming_runs_claude_in_the_chat_folder_on_its_account() {
        let home = Path::new("/home/x");
        let Ok(args) = resume_args(&chat("abc", "t", true), home) else {
            return; // no `claude` in PATH on this machine
        };
        assert_eq!(args[..2], ["new-window", "-n"]);
        assert!(
            args.iter()
                .any(|a| a == "CLAUDE_CONFIG_DIR=/home/x/.claude-personal")
        );
        assert_eq!(args[args.len() - 2..], ["--resume", "abc"]);
        // the folder is gone: starts at home instead of failing
        assert!(args.windows(2).any(|w| w == ["-c", "/home/x"]));
    }

    #[test]
    fn tab_on_the_history_switches_agent_and_on_the_systems_the_group() {
        let mut p = panel(TWO, "agente");
        p.focused = true;
        // switching reloads from disk (empty here), so the cursor is put back on a fake chat each time
        let on_history = |p: &mut Panel| {
            p.chats.list = vec![chat("a", "Um", false)];
            p.selected = p.shown.len();
        };
        // over the systems Tab keeps its old job
        p.on_key(KeyCode::Tab);
        assert_eq!(p.agent, Agent::Claude);
        on_history(&mut p);
        p.on_key(KeyCode::Tab);
        assert_eq!(p.agent, Agent::Codex);
        p.on_key(KeyCode::BackTab);
        p.on_key(KeyCode::BackTab);
        assert_eq!(p.agent, Agent::Cursor);
        on_history(&mut p);
        p.on_key(KeyCode::Char('3'));
        assert_eq!(p.agent, Agent::Junie);
        p.on_key(KeyCode::Char('a'));
        assert_eq!(p.agent, Agent::Agy);
        p.on_key(KeyCode::Char('A'));
        p.on_key(KeyCode::Char('A'));
        p.on_key(KeyCode::Char('A'));
        assert_eq!(p.agent, Agent::Claude);
        assert!(
            text(&p)
                .iter()
                .any(|l| l.trim() == "claude codex junie agy copilot agent")
        );
        assert_eq!(p.on_click(Click::Agent), Out::Nothing);
        assert_eq!(p.agent, Agent::Codex);
    }

    #[test]
    fn other_agents_resume_by_their_own_flag() {
        let home = Path::new("/home/x");
        for (agent, tail) in [
            (Agent::Codex, vec!["resume", "id1"]),
            (Agent::Junie, vec!["--session-id=id1", "--resume"]),
            (Agent::Agy, vec!["--conversation", "id1"]),
            (Agent::Copilot, vec!["--resume=id1"]),
            (Agent::Cursor, vec!["--resume", "id1"]),
        ] {
            let mut c = chat("id1", "t", false);
            c.agent = agent;
            let Ok(args) = resume_args(&c, home) else {
                continue; // agent not installed here
            };
            assert_eq!(&args[args.len() - tail.len()..], tail.as_slice());
            assert!(args.iter().any(|a| a == "--"));
        }
    }

    #[test]
    fn ctrl_arrows_switch_blocks_and_remember_the_system() {
        let mut p = panel(TWO, "salto");
        p.chats.list = vec![chat("a", "Um", false)];
        p.on_key(KeyCode::Char('j'));
        p.jump(true);
        assert_eq!(p.shortcut(), Some(Item::Chat(0)));
        p.jump(true);
        assert_eq!(p.shortcut(), Some(Item::Chat(0)));
        p.jump(false);
        assert_eq!((p.selected, p.shortcut()), (1, None));
    }

    #[test]
    fn the_sync_line_says_how_the_last_round_went() {
        let mut p = panel(TWO, "sync");
        assert!(
            text(&p)
                .iter()
                .any(|l| l.contains("SYNC") && l.contains("sem registro"))
        );
        let now = now_ms() / 1000;
        p.sync = sync_state::parse(&format!("estado=ok\nfim={}\nresumo=enviou\n", now - 120));
        assert!(
            text(&p)
                .iter()
                .any(|l| l.contains("SYNC  ✓ enviou · há 2 min"))
        );
        p.sync = sync_state::parse(&format!("estado=falhou\nfim={now}\nresumo=pasta privada\n"));
        assert!(
            text(&p)
                .iter()
                .any(|l| l.contains("✕ falhou: pasta privada"))
        );
    }

    #[test]
    fn hidden_systems_are_not_listed() {
        let mut p = panel(TWO, "some");
        p.settings.set_hidden("some/back", true);
        p.refresh();
        assert!(!text(&p).iter().any(|l| l.contains("Backend")));
        p.settings.set_hidden("some", true);
        p.refresh();
        assert!(p.shown.is_empty());
    }

    #[test]
    fn production_is_a_sub_tab_and_its_actions_wait_for_y() {
        let mut p = panel(TWO, "loja-prod");
        assert!(p.shown.is_empty());
        p.on_key(KeyCode::Char('1'));
        assert_eq!(p.shown.len(), 2);
        p.on_key(KeyCode::Char('s'));
        assert_eq!(p.confirm, Some(Act::Start));
        p.on_key(KeyCode::Char('n'));
        assert_eq!((p.confirm, p.notice.as_deref()), (None, Some("Cancelado.")));
    }

    #[test]
    fn stopping_a_whole_project_asks_and_escape_gives_the_keyboard_back() {
        let mut p = panel(TWO, "local");
        p.on_key(KeyCode::Char('X'));
        assert_eq!(p.confirm, Some(Act::StopProject));
        p.on_key(KeyCode::Esc);
        assert_eq!(p.on_key(KeyCode::Esc), Out::Back);
        assert_eq!(p.on_key(KeyCode::Char('w')), Out::Go(Go::Wtf));
    }

    #[test]
    fn graph_is_a_filled_area_with_the_newest_sample_on_the_right() {
        let values: VecDeque<f64> = [0.0, 100.0].into();
        let cells = area(&values, 100.0, 3, 2);
        assert!(cells.iter().all(|row| row[0].0 == 0 && row[1].0 == 0));
        // 0 % keeps the floor dot (bottom left), 100 % fills the whole right half; the tops are marked as edges
        let full = 0x08 | 0x10 | 0x20 | 0x80;
        assert_eq!(cells[0][2], (full, true));
        assert_eq!(cells[1][2], (0x40 | full, true));
    }

    #[test]
    fn the_scale_follows_the_peak_on_screen() {
        let calm: VecDeque<f64> = [5.0, 9.0, 7.0].into();
        assert_eq!(scale(&calm, 10), 25.0);
        let busy: VecDeque<f64> = [90.0, 30.0, 7.0].into();
        assert_eq!(scale(&busy, 10), 100.0);
        assert_eq!(
            scale(&busy, 2),
            50.0,
            "a peak that scrolled off no longer counts"
        );
    }

    #[test]
    fn graphs_survive_overflow_and_grow_in_a_tall_pane() {
        let mut h = History::default();
        let r = Readings {
            cpu: Some(130.0),
            nvidia: parse_sample("P2, 1800, 9501, 120.5, 44, 34, 2562, 7492"),
            ..Readings::default()
        };
        for _ in 0..HISTORY + 5 {
            h.push(&r);
        }
        assert_eq!(h.cpu.len(), HISTORY);
        assert_eq!(h.gpu.len(), HISTORY);
        let th = mod_gpu::active_theme();
        let text = |size| -> Vec<String> {
            hardware(&r, &h, size, &th)
                .iter()
                .map(|l| l.to_string())
                .collect()
        };
        // low pane: header + 2 graph rows per block, a blank line between blocks, then the SSD/fan line
        let low = text((40, 28));
        assert_eq!(low.len(), 3 * 3 + 2 + 1, "{low:#?}");
        assert!(low[8].starts_with(" GPU") && low[8].ends_with("2.5/10 GiB · 34% 44°C"));
        assert!(
            low[1].ends_with(" 100%"),
            "130 % is drawn on the 100 % scale: {}",
            low[1]
        );
        let mid = text((40, 34));
        assert_eq!(mid.len(), 3 * 4 + 2 + 1, "{mid:#?}");
        let tall = text((40, 48));
        assert_eq!(tall.len(), 3 * 5 + 2 + 1, "{tall:#?}");
        assert!(tall.iter().all(|l| l.chars().count() <= 40), "{tall:#?}");
    }

    /// One side computed the number and the other read it back from JSON, which may change the last digit.
    fn assert_same(a: &std::collections::VecDeque<f64>, b: &std::collections::VecDeque<f64>) {
        assert_eq!(a.len(), b.len(), "{a:?} {b:?}");
        assert!(
            a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9),
            "{a:?} {b:?}"
        );
    }

    #[test]
    fn every_panel_reads_the_same_samples() {
        let dir = std::env::temp_dir().join(format!("regolith-mini-feed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mut a, mut b) = (Feed::at(&dir), Feed::at(&dir));
        assert!(a.poll(|| false), "the first panel samples");
        assert!(b.poll(|| panic!("a fresh state is not sampled again")));
        assert_eq!(a.state.seq, b.state.seq);
        assert_same(&a.state.history.ram, &b.state.history.ram);
        assert!(!a.poll(|| false), "nothing new within the interval");
        // stale state: whoever polls first samples it, and the other one picks the same sample up
        let mut old = a.state.clone();
        old.at -= SAMPLE_MS;
        a.store(&old).unwrap();
        // a process another test is spawning holds a copy of the lock until it execs: the panel just
        // samples on a later tick, so the test waits for it
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !b.poll(|| false) {
            assert!(
                std::time::Instant::now() < until,
                "the stale state is never sampled"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(a.poll(|| false));
        assert_eq!((a.state.seq, a.state.history.ram.len()), (2, 2));
        assert_same(&a.state.history.ram, &b.state.history.ram);
        let _ = std::fs::remove_dir_all(dir);
    }
}
