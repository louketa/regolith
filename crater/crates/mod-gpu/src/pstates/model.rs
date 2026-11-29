//! P-states da GPU: leitura detalhada (somente leitura, nvidia-smi), rastreador do tempo em cada estado e o relatório
//! que o TUI desenha e a GUI recebe como JSON (`pstates` no `regolith-api`). Nenhuma regra fica no front-end.

use crate::gpu::state::{DaemonState, DaemonStatus, MEM_ECONOMY, MEM_PERFORMANCE};
use crate::nvidia::GpuSample;
use crate::winpath;
use serde::Serialize;
use std::collections::{BTreeMap, VecDeque};
use std::process::{Command, Stdio};

/// Limiares do modo AUTOMÁTICO do daemon (espelham `$AUTO_*` em nvlock-daemon.ps1).
pub const AUTO_LOAD_PCT: i32 = 40;
pub const AUTO_LOAD_SECS: i64 = 4;
pub const AUTO_IDLE_PCT: i32 = 8;
pub const AUTO_IDLE_SECS: i64 = 300;
/// Intervalo maior que isso entre duas amostras não conta como tempo no estado (app dormiu, nvidia-smi travou).
const MAX_GAP_SECS: i64 = 5;
const MAX_TRANSITIONS: usize = 30;

/// Motivos pelos quais o driver segura os clocks: (campo do nvidia-smi, rótulo).
pub const REASONS: [(&str, &str); 8] = [
    ("gpu_idle", "GPU ociosa"),
    ("applications_clocks_setting", "Clocks de aplicação"),
    ("sw_power_cap", "Limite de potência (software)"),
    ("hw_slowdown", "Redução por hardware"),
    ("hw_thermal_slowdown", "Redução térmica (hardware)"),
    ("hw_power_brake_slowdown", "Freio de potência (hardware)"),
    ("sw_thermal_slowdown", "Redução térmica (software)"),
    ("sync_boost", "Sync boost"),
];

// ---------------------------------------------------------------- leitura detalhada

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Detail {
    pub pstate: String,
    pub core: i32,
    pub mem: i32,
    pub video: i32,
    pub max_core: i32,
    pub max_mem: i32,
    pub watts: f64,
    pub power_limit: f64,
    pub util_gpu: i32,
    pub util_mem: i32,
    pub temp: i32,
    /// Motivos ativos agora (chaves de `REASONS`).
    pub reasons: Vec<String>,
}

fn query(prefix: &str) -> String {
    let mut q = String::from(
        "pstate,clocks.gr,clocks.mem,clocks.video,clocks.max.gr,clocks.max.mem,\
         power.draw,power.limit,utilization.gpu,utilization.memory,temperature.gpu",
    );
    for (key, _) in REASONS {
        q.push_str(&format!(",{prefix}.{key}"));
    }
    q
}

fn num<T: std::str::FromStr + Default>(s: &str) -> T {
    s.trim().parse().unwrap_or_default()
}

pub fn parse_detail(line: &str) -> Option<Detail> {
    let p: Vec<&str> = line.split(',').map(str::trim).collect();
    if p.len() < 11 + REASONS.len() || !p[0].starts_with('P') {
        return None;
    }
    let reasons = REASONS
        .iter()
        .enumerate()
        .filter(|(i, _)| p[11 + i].eq_ignore_ascii_case("active"))
        .map(|(_, (k, _))| (*k).to_string())
        .collect();
    Some(Detail {
        pstate: p[0].to_string(),
        core: num(p[1]),
        mem: num(p[2]),
        video: num(p[3]),
        max_core: num(p[4]),
        max_mem: num(p[5]),
        watts: num(p[6]),
        power_limit: num(p[7]),
        util_gpu: num(p[8]),
        util_mem: num(p[9]),
        temp: num(p[10]),
        reasons,
    })
}

/// Uma chamada ao nvidia-smi. Drivers antigos chamam os motivos de `clocks_throttle_reasons`: tenta os dois nomes.
pub fn read_detail() -> Option<Detail> {
    if !winpath::is_wsl() {
        return None;
    }
    for prefix in ["clocks_event_reasons", "clocks_throttle_reasons"] {
        let out = Command::new(winpath::nvidia_smi_bin())
            .args([
                &format!("--query-gpu={}", query(prefix)),
                "--format=csv,noheader,nounits",
            ])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        if out.status.success() {
            return parse_detail(String::from_utf8_lossy(&out.stdout).lines().next()?);
        }
    }
    None
}

// ---------------------------------------------------------------- rastreador

#[derive(Debug, Clone, Default)]
struct Seen {
    samples: i64,
    core_min: i32,
    core_max: i32,
    mem_min: i32,
    mem_max: i32,
    watts_sum: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Transition {
    pub at: i64,
    pub from: String,
    pub to: String,
    pub mem: i32,
    pub core: i32,
}

/// Acompanha as amostras do nvidia-smi: quanto tempo a GPU ficou em cada P-state, as trocas e a sequência de uso
/// (para estimar o que o AUTOMÁTICO do daemon vai fazer). Só vale desde que o app abriu.
#[derive(Debug, Clone, Default)]
pub struct Tracker {
    started: Option<i64>,
    last_at: Option<i64>,
    current: Option<String>,
    since: i64,
    totals: BTreeMap<String, i64>,
    seen: BTreeMap<String, Seen>,
    transitions: VecDeque<Transition>,
    high_since: Option<i64>,
    low_since: Option<i64>,
}

impl Tracker {
    pub fn observe(&mut self, now: i64, s: &GpuSample) {
        self.started.get_or_insert(now);
        if let (Some(prev), Some(last)) = (&self.current, self.last_at) {
            let dt = (now - last).clamp(0, MAX_GAP_SECS);
            *self.totals.entry(prev.clone()).or_default() += dt;
        }
        match &self.current {
            Some(prev) if prev != &s.pstate => {
                self.transitions.push_back(Transition {
                    at: now,
                    from: prev.clone(),
                    to: s.pstate.clone(),
                    mem: s.mem_mhz,
                    core: s.core_mhz,
                });
                while self.transitions.len() > MAX_TRANSITIONS {
                    self.transitions.pop_front();
                }
                self.since = now;
            }
            None => self.since = now,
            _ => {}
        }
        self.current = Some(s.pstate.clone());
        self.last_at = Some(now);

        let e = self.seen.entry(s.pstate.clone()).or_default();
        if e.samples == 0 {
            e.core_min = s.core_mhz;
            e.core_max = s.core_mhz;
            e.mem_min = s.mem_mhz;
            e.mem_max = s.mem_mhz;
        }
        e.samples += 1;
        e.core_min = e.core_min.min(s.core_mhz);
        e.core_max = e.core_max.max(s.core_mhz);
        e.mem_min = e.mem_min.min(s.mem_mhz);
        e.mem_max = e.mem_max.max(s.mem_mhz);
        e.watts_sum += s.watts;

        if s.util_pct >= AUTO_LOAD_PCT {
            self.high_since.get_or_insert(now);
        } else {
            self.high_since = None;
        }
        if s.util_pct <= AUTO_IDLE_PCT {
            self.low_since.get_or_insert(now);
        } else {
            self.low_since = None;
        }
    }

    pub fn tracked_secs(&self, now: i64) -> i64 {
        self.started.map_or(0, |s| (now - s).max(0))
    }
}

// ---------------------------------------------------------------- relatório

#[derive(Debug, Clone, Serialize)]
pub struct Current {
    pub pstate: String,
    pub title: String,
    /// "ok" (banda cheia), "warn" (economia) ou "bad" (P8 defeituoso).
    pub tone: &'static str,
    pub since_secs: i64,
    pub why: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Observed {
    pub core_min: i32,
    pub core_max: i32,
    pub mem_min: i32,
    pub mem_max: i32,
    pub watts_avg: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Rung {
    pub pstate: String,
    pub title: String,
    pub desc: String,
    pub secs: i64,
    pub share_pct: i32,
    pub current: bool,
    pub observed: Option<Observed>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Reason {
    pub key: &'static str,
    pub label: &'static str,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Management {
    /// "online", "observe" ou "offline".
    pub daemon: &'static str,
    pub mode: String,
    pub mem_target: Option<i32>,
    pub auto: Option<bool>,
    pub auto_hint: Option<String>,
    pub gpu_max: Option<i32>,
    pub resume: Option<bool>,
    pub protected: Option<bool>,
    pub explain: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub tracked_secs: i64,
    pub current: Option<Current>,
    pub ladder: Vec<Rung>,
    pub reasons: Vec<Reason>,
    pub detail: Option<Detail>,
    pub management: Management,
    pub transitions: Vec<Transition>,
}

pub fn level(pstate: &str) -> Option<u8> {
    pstate.strip_prefix('P')?.parse().ok()
}

pub fn title(pstate: &str) -> &'static str {
    match level(pstate) {
        Some(0) => "Desempenho máximo",
        Some(2) => "Computação",
        Some(5) => "Economia",
        Some(8) => "Ocioso",
        _ => "Intermediário",
    }
}

fn describe(pstate: &str) -> &'static str {
    match level(pstate) {
        Some(0) => "clocks no teto: jogos e renders pesados",
        Some(2) => "computação (CUDA/IA), memória abaixo do teto",
        Some(5) => "intermediário; memória travada em 810 MHz",
        Some(8) => "ocioso do driver, memória 405 MHz (defeito da placa)",
        _ => "intermediário, escolhido pelo driver",
    }
}

fn tone_for(mem: i32) -> &'static str {
    if mem < 500 {
        "bad"
    } else if mem < 2000 {
        "warn"
    } else {
        "ok"
    }
}

/// "42 s", "3 min 20 s", "1 h 05 min".
pub fn fmt_dur(secs: i64) -> String {
    let s = secs.max(0);
    if s < 60 {
        format!("{s} s")
    } else if s < 3600 {
        format!("{} min {:02} s", s / 60, s % 60)
    } else {
        format!("{} h {:02} min", s / 3600, (s % 3600) / 60)
    }
}

fn mode_name(mem_target: i32) -> &'static str {
    if mem_target >= 5000 {
        "Desempenho"
    } else {
        "Economia"
    }
}

fn auto_hint(t: &Tracker, s: &GpuSample, d: &DaemonState, now: i64) -> Option<String> {
    if !d.auto {
        return None;
    }
    let high = t.high_since.map(|x| now - x);
    let low = t.low_since.map(|x| now - x);
    Some(match (high, low) {
        (Some(h), _) if d.mem_target != MEM_PERFORMANCE => {
            let left = (AUTO_LOAD_SECS - h).max(0);
            format!(
                "uso {}% há {}: sobe para Desempenho em ~{}",
                s.util_pct,
                fmt_dur(h),
                fmt_dur(left)
            )
        }
        (Some(_), _) => "em Desempenho com carga alta: nada muda".into(),
        (_, Some(l)) if d.mem_target != MEM_ECONOMY => {
            let left = (AUTO_IDLE_SECS - l).max(0);
            format!(
                "uso ≤{AUTO_IDLE_PCT}% há {}: desce para Economia em ~{}",
                fmt_dur(l),
                fmt_dur(left)
            )
        }
        (_, Some(_)) => "em Economia e ocioso: nada muda".into(),
        _ if d.mem_target == MEM_PERFORMANCE => format!(
            "uso entre {AUTO_IDLE_PCT}% e {AUTO_LOAD_PCT}%: segue em Desempenho até ficar ocioso"
        ),
        _ => format!(
            "uso entre {AUTO_IDLE_PCT}% e {AUTO_LOAD_PCT}%: sobe só com ≥{AUTO_LOAD_PCT}% por {AUTO_LOAD_SECS} s"
        ),
    })
}

fn explain(s: Option<&GpuSample>, d: Option<&DaemonState>, status: DaemonStatus) -> String {
    let Some(s) = s else {
        return "sem leitura do nvidia-smi".into();
    };
    if s.mem_mhz < 500 {
        return format!(
            "memória em {} MHz ({}): estado defeituoso desta placa, o daemon devia travar em {MEM_ECONOMY}",
            s.mem_mhz, s.pstate
        );
    }
    match (status, d) {
        (DaemonStatus::Offline, _) | (_, None) => {
            "sem daemon: o driver escolhe o P-state sozinho, sem travar a memória".into()
        }
        (DaemonStatus::ObserveOnly, _) => {
            "daemon só observando: nada está sendo travado, o driver decide".into()
        }
        (DaemonStatus::Online, Some(d)) => {
            let how = if d.auto { "automático" } else { "manual" };
            format!(
                "daemon trava a memória em {} MHz (modo {}, {how}); por isso a GPU fica em {}",
                d.mem_target,
                mode_name(d.mem_target),
                s.pstate
            )
        }
    }
}

pub fn build_report(
    t: &Tracker,
    sample: Option<&GpuSample>,
    detail: Option<&Detail>,
    daemon: Option<&DaemonState>,
    now: i64,
) -> Report {
    let status = crate::gpu::state::daemon_status(daemon, now);
    let tracked = t.tracked_secs(now);
    let total: i64 = t.totals.values().sum();

    let current = sample.map(|s| Current {
        pstate: s.pstate.clone(),
        title: title(&s.pstate).to_string(),
        tone: tone_for(s.mem_mhz),
        since_secs: t.current.as_ref().map_or(0, |_| (now - t.since).max(0)),
        why: explain(Some(s), daemon, status),
    });

    let mut names: Vec<String> = ["P0", "P2", "P5", "P8"].map(String::from).to_vec();
    for k in t.seen.keys().chain(t.totals.keys()) {
        if !names.contains(k) {
            names.push(k.clone());
        }
    }
    names.sort_by_key(|n| level(n).unwrap_or(u8::MAX));
    let ladder = names
        .into_iter()
        .map(|n| {
            let secs = t.totals.get(&n).copied().unwrap_or(0);
            Rung {
                title: title(&n).to_string(),
                desc: describe(&n).to_string(),
                share_pct: if total > 0 {
                    ((secs * 100 + total / 2) / total) as i32
                } else {
                    0
                },
                current: sample.is_some_and(|s| s.pstate == n),
                observed: t.seen.get(&n).filter(|e| e.samples > 0).map(|e| Observed {
                    core_min: e.core_min,
                    core_max: e.core_max,
                    mem_min: e.mem_min,
                    mem_max: e.mem_max,
                    watts_avg: e.watts_sum / e.samples as f64,
                }),
                secs,
                pstate: n,
            }
        })
        .collect();

    let reasons = REASONS
        .iter()
        .map(|(key, label)| Reason {
            key,
            label,
            active: detail.is_some_and(|d| d.reasons.iter().any(|r| r == key)),
        })
        .collect();

    let management = Management {
        daemon: match status {
            DaemonStatus::Online => "online",
            DaemonStatus::ObserveOnly => "observe",
            DaemonStatus::Offline => "offline",
        },
        mode: daemon
            .map(|d| mode_name(d.mem_target).to_string())
            .unwrap_or_else(|| "—".into()),
        mem_target: daemon.map(|d| d.mem_target),
        auto: daemon.map(|d| d.auto),
        auto_hint: match (sample, daemon) {
            (Some(s), Some(d)) if status == DaemonStatus::Online => auto_hint(t, s, d, now),
            _ => None,
        },
        gpu_max: daemon.and_then(|d| d.gpu_max),
        resume: daemon.map(|d| d.resume),
        protected: daemon.and_then(|d| d.protected),
        explain: explain(sample, daemon, status),
    };

    Report {
        tracked_secs: tracked,
        current,
        ladder,
        reasons,
        detail: detail.cloned(),
        management,
        transitions: t.transitions.iter().rev().cloned().collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu::state::parse_state;

    fn sample(p: &str, core: i32, mem: i32, util: i32) -> GpuSample {
        GpuSample {
            pstate: p.into(),
            core_mhz: core,
            mem_mhz: mem,
            watts: 30.0,
            temp_c: 45,
            util_pct: util,
            vram_used_mb: 1000,
            vram_free_mb: 8000,
        }
    }

    fn daemon(mem: i32, auto: bool) -> DaemonState {
        parse_state(&format!(
            r#"{{"mode":"active","heartbeat":1000,"mem_target":{mem},"auto":{auto},"protected":true,"resume":true}}"#
        ))
        .unwrap()
    }

    #[test]
    fn parses_detail_with_reasons() {
        let mut line = String::from("P0, 810, 9501, 1350, 2100, 9501, 90.6, 320.00, 25, 3, 50");
        for r in [
            "Active",
            "Not Active",
            "Not Active",
            "Not Active",
            "Not Active",
            "Not Active",
            "[N/A]",
            "Not Active",
        ] {
            line.push_str(&format!(", {r}"));
        }
        let d = parse_detail(&line).unwrap();
        assert_eq!(
            (d.pstate.as_str(), d.mem, d.max_core, d.power_limit),
            ("P0", 9501, 2100, 320.0)
        );
        assert_eq!(d.reasons, ["gpu_idle"]);
        assert!(parse_detail("P0, 1").is_none());
        assert!(parse_detail("No devices").is_none());
    }

    #[test]
    fn query_has_exactly_the_fields_the_parser_reads() {
        assert_eq!(
            query("clocks_event_reasons").split(',').count(),
            11 + REASONS.len()
        );
    }

    #[test]
    fn tracker_counts_time_and_transitions() {
        let mut t = Tracker::default();
        t.observe(100, &sample("P0", 1800, 9501, 90));
        t.observe(102, &sample("P0", 1800, 9501, 90));
        t.observe(104, &sample("P5", 810, 810, 3));
        t.observe(106, &sample("P5", 810, 810, 3));
        assert_eq!(t.totals["P0"], 4);
        assert_eq!(t.totals["P5"], 2);
        assert_eq!(t.transitions.len(), 1);
        assert_eq!(
            (t.transitions[0].from.as_str(), t.transitions[0].to.as_str()),
            ("P0", "P5")
        );
        assert_eq!(t.since, 104);
    }

    #[test]
    fn a_long_gap_is_not_counted_as_time_in_state() {
        let mut t = Tracker::default();
        t.observe(100, &sample("P0", 1800, 9501, 90));
        t.observe(1000, &sample("P0", 1800, 9501, 90));
        assert_eq!(t.totals["P0"], MAX_GAP_SECS);
    }

    #[test]
    fn report_shows_ladder_share_and_current() {
        let mut t = Tracker::default();
        t.observe(100, &sample("P0", 1800, 9501, 90));
        t.observe(103, &sample("P5", 810, 810, 3));
        t.observe(104, &sample("P5", 810, 810, 3));
        let s = sample("P5", 810, 810, 3);
        let d = daemon(810, true);
        let r = build_report(&t, Some(&s), None, Some(&d), 1000);
        let names: Vec<_> = r.ladder.iter().map(|x| x.pstate.as_str()).collect();
        assert_eq!(names, ["P0", "P2", "P5", "P8"]);
        let p0 = &r.ladder[0];
        assert_eq!((p0.secs, p0.share_pct, p0.current), (3, 75, false));
        assert!(r.ladder[2].current);
        assert_eq!(r.current.as_ref().unwrap().tone, "warn");
        assert!(r.management.explain.contains("810"));
        assert_eq!(r.management.mode, "Economia");
        assert_eq!(r.transitions.len(), 1);
    }

    #[test]
    fn a_pstate_not_in_the_default_ladder_is_added_in_order() {
        let mut t = Tracker::default();
        t.observe(1, &sample("P3", 1200, 5001, 20));
        let r = build_report(&t, Some(&sample("P3", 1200, 5001, 20)), None, None, 2);
        let names: Vec<_> = r.ladder.iter().map(|x| x.pstate.as_str()).collect();
        assert_eq!(names, ["P0", "P2", "P3", "P5", "P8"]);
    }

    #[test]
    fn p8_is_flagged_as_the_defect() {
        let s = sample("P8", 210, 405, 0);
        let r = build_report(&Tracker::default(), Some(&s), None, None, 5);
        let c = r.current.unwrap();
        assert_eq!(c.tone, "bad");
        assert!(c.why.contains("defeituoso"));
    }

    #[test]
    fn auto_hint_follows_the_daemon_thresholds() {
        let mut t = Tracker::default();
        let idle = sample("P0", 810, 9501, 2);
        t.observe(100, &idle);
        let d = daemon(9501, true);
        let h = auto_hint(&t, &idle, &d, 160).unwrap();
        assert!(h.contains("desce para Economia"), "{h}");
        assert!(h.contains("4 min 00 s"), "{h}");
        assert!(auto_hint(&t, &idle, &daemon(9501, false), 160).is_none());
        let busy = sample("P0", 1800, 9501, 95);
        t.observe(161, &busy);
        assert!(
            auto_hint(&t, &busy, &daemon(810, true), 163)
                .unwrap()
                .contains("sobe para Desempenho")
        );
    }

    #[test]
    fn durations_read_naturally() {
        assert_eq!(fmt_dur(42), "42 s");
        assert_eq!(fmt_dur(200), "3 min 20 s");
        assert_eq!(fmt_dur(3900), "1 h 05 min");
    }
}
