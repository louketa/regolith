//! Modelo dos jobs de GPU que os scripts do re-motion gravam em `~/.local/state/regolith/renders/`
//! (contrato versão 1: `re-motion/docs/jobs-gpu.md`). Somente leitura: este módulo nunca escreve nem apaga.

use serde::Deserialize;

/// Quantos jobs terminados a tela guarda.
pub const HISTORY_MAX: usize = 40;

#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Running,
    Resident,
    Ok,
    Error,
    /// Valor que esta versão não conhece: tratado como abandonado, nunca como "rodando".
    #[serde(other)]
    #[default]
    Unknown,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Job {
    pub version: u32,
    pub id: String,
    pub kind: String,
    pub brand: String,
    pub slug: String,
    pub status: Status,
    pub gpu: bool,
    pub pid: i64,
    pub pid_start: Option<u64>,
    pub started: i64,
    pub updated: i64,
    pub finished: Option<i64>,
    pub step: String,
    pub step_n: u32,
    pub step_total: u32,
    pub progress: Option<f64>,
    pub detail: String,
}

/// Situação para exibir: junta o `status` gravado com o processo estar vivo ou não.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Phase {
    Running,
    Resident,
    Done,
    Failed,
    /// Dizia "rodando", mas o processo sumiu (SIGKILL, WSL reiniciado): nunca mostrar como ativo.
    Abandoned,
}

impl Phase {
    pub fn is_active(self) -> bool {
        matches!(self, Phase::Running | Phase::Resident)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct JobView {
    pub job: Job,
    pub phase: Phase,
}

#[derive(Debug, Clone, Default)]
pub struct RendersSnapshot {
    /// Ativos primeiro (mais novos antes), depois os terminados (mais recentes antes).
    pub jobs: Vec<JobView>,
    /// False enquanto nenhum script do re-motion rodou nesta máquina.
    pub dir_exists: bool,
}

impl RendersSnapshot {
    pub fn active(&self) -> impl Iterator<Item = &JobView> {
        self.jobs.iter().filter(|j| j.phase.is_active())
    }

    pub fn history(&self) -> Vec<&JobView> {
        self.jobs.iter().filter(|j| !j.phase.is_active()).collect()
    }
}

/// Servidor de prévia de voz segurando VRAM enquanto outro job de GPU roda: a 3080 de 10 GB não comporta os dois.
pub fn vram_conflict(snap: &RendersSnapshot) -> bool {
    let resident = snap.active().any(|v| v.phase == Phase::Resident);
    let busy = snap
        .active()
        .any(|v| v.phase == Phase::Running && v.job.gpu);
    resident && busy
}

/// Arquivo com versão diferente de 1 ou JSON inválido vira `None` (não derruba a tela).
pub fn parse_job(json: &str) -> Option<Job> {
    let job: Job = serde_json::from_str(json.trim_start_matches('\u{feff}')).ok()?;
    (job.version == 1 && !job.id.is_empty()).then_some(job)
}

pub fn classify(job: &Job, alive: bool) -> Phase {
    match (job.status, alive) {
        (Status::Running, true) => Phase::Running,
        (Status::Resident, true) => Phase::Resident,
        (Status::Ok, _) => Phase::Done,
        (Status::Error, _) => Phase::Failed,
        _ => Phase::Abandoned,
    }
}

/// Ativos antes, depois o histórico; corta o histórico em `HISTORY_MAX`.
pub fn order(mut views: Vec<JobView>) -> Vec<JobView> {
    let finished_at = |v: &JobView| v.job.finished.unwrap_or(v.job.updated);
    views.sort_by(|a, b| match (a.phase.is_active(), b.phase.is_active()) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        (true, true) => b.job.started.cmp(&a.job.started),
        (false, false) => finished_at(b).cmp(&finished_at(a)),
    });
    let active = views.iter().filter(|v| v.phase.is_active()).count();
    views.truncate(active + HISTORY_MAX);
    views
}

/// "42s", "3m05s", "1h02m".
pub fn fmt_dur(secs: i64) -> String {
    let s = secs.max(0);
    match s {
        0..=59 => format!("{s}s"),
        60..=3599 => format!("{}m{:02}s", s / 60, s % 60),
        _ => format!("{}h{:02}m", s / 3600, (s % 3600) / 60),
    }
}

/// Tempo restante estimado, só quando há progresso fino (render) e já deu para medir um ritmo.
pub fn eta_secs(job: &Job, now: i64) -> Option<i64> {
    let p = job.progress?;
    if !(0.03..1.0).contains(&p) {
        return None;
    }
    let elapsed = (now - job.started).max(1) as f64;
    Some((elapsed * (1.0 - p) / p).round() as i64)
}

/// Duração de um job terminado (ou o tempo até a última atualização, se foi abandonado).
pub fn duration(job: &Job) -> i64 {
    job.finished.unwrap_or(job.updated) - job.started
}

#[cfg(test)]
mod tests {
    use super::*;

    const RENDER: &str = r#"{"version":1,"id":"render-oxid-moon-gpu-vram-1794686733-498734","kind":"render","brand":"oxid-moon","slug":"gpu-vram","status":"running","gpu":true,"pid":498734,"pid_start":791813,"started":1000,"updated":1030,"finished":null,"step":"render","step_n":1,"step_total":3,"progress":0.25,"detail":"26/90, time remaining: 5s"}"#;

    fn job(status: Status, started: i64, finished: Option<i64>) -> Job {
        Job {
            version: 1,
            id: format!("j{started}"),
            status,
            started,
            updated: started + 5,
            finished,
            ..Job::default()
        }
    }

    fn view(status: Status, alive: bool, started: i64, finished: Option<i64>) -> JobView {
        let j = job(status, started, finished);
        let phase = classify(&j, alive);
        JobView { job: j, phase }
    }

    #[test]
    fn parses_what_the_producer_writes() {
        let j = parse_job(RENDER).unwrap();
        assert_eq!(
            (j.kind.as_str(), j.brand.as_str(), j.slug.as_str()),
            ("render", "oxid-moon", "gpu-vram")
        );
        assert_eq!(j.status, Status::Running);
        assert!(j.gpu);
        assert_eq!(
            (j.pid, j.pid_start, j.finished),
            (498734, Some(791813), None)
        );
        assert_eq!((j.step_n, j.step_total, j.progress), (1, 3, Some(0.25)));
    }

    #[test]
    fn rejects_unknown_version_garbage_and_missing_id() {
        assert!(parse_job(&RENDER.replace("\"version\":1", "\"version\":2")).is_none());
        assert!(parse_job("not json").is_none());
        assert!(parse_job("{}").is_none());
        assert!(
            parse_job(&RENDER.replace(
                "\"id\":\"render-oxid-moon-gpu-vram-1794686733-498734\"",
                "\"id\":\"\""
            ))
            .is_none()
        );
    }

    #[test]
    fn tolerates_bom_and_extra_fields() {
        let j = parse_job(&format!(
            "\u{feff}{}",
            RENDER.replace("\"detail\"", "\"novo\":1,\"detail\"")
        ))
        .unwrap();
        assert_eq!(j.step, "render");
    }

    #[test]
    fn unknown_status_never_shows_as_running() {
        let j = parse_job(&RENDER.replace("\"running\"", "\"pausado\"")).unwrap();
        assert_eq!(j.status, Status::Unknown);
        assert_eq!(classify(&j, true), Phase::Abandoned);
    }

    #[test]
    fn dead_process_is_abandoned_not_running() {
        let mut j = parse_job(RENDER).unwrap();
        assert_eq!(classify(&j, true), Phase::Running);
        assert_eq!(classify(&j, false), Phase::Abandoned);
        j.status = Status::Resident;
        assert_eq!(classify(&j, true), Phase::Resident);
        assert_eq!(classify(&j, false), Phase::Abandoned);
    }

    #[test]
    fn finished_jobs_keep_their_result_regardless_of_pid() {
        assert_eq!(classify(&job(Status::Ok, 1, Some(9)), false), Phase::Done);
        assert_eq!(
            classify(&job(Status::Error, 1, Some(9)), true),
            Phase::Failed
        );
    }

    #[test]
    fn active_first_then_history_newest_first() {
        let ordered = order(vec![
            view(Status::Ok, false, 10, Some(20)),
            view(Status::Running, true, 5, None),
            view(Status::Error, false, 30, Some(40)),
            view(Status::Resident, true, 50, None),
            view(Status::Running, false, 60, None), // abandonado (atualizado em 65): vai para o histórico
        ]);
        let ids: Vec<_> = ordered.iter().map(|v| v.job.started).collect();
        assert_eq!(ids, [50, 5, 60, 30, 10]);
    }

    #[test]
    fn history_is_capped_but_active_jobs_never_are() {
        let mut v: Vec<_> = (0..HISTORY_MAX as i64 + 10)
            .map(|i| view(Status::Ok, false, i, Some(i + 1)))
            .collect();
        v.push(view(Status::Running, true, 0, None));
        let ordered = order(v);
        assert_eq!(ordered.len(), HISTORY_MAX + 1);
        assert!(ordered[0].phase.is_active());
        // o histórico mantido é o mais recente
        assert_eq!(ordered[1].job.started, HISTORY_MAX as i64 + 9);
    }

    #[test]
    fn resident_server_plus_gpu_job_is_a_vram_conflict() {
        let mut gpu_job = view(Status::Running, true, 1, None);
        gpu_job.job.gpu = true;
        let mut cpu_job = view(Status::Running, true, 2, None);
        cpu_job.job.gpu = false;
        let resident = view(Status::Resident, true, 3, None);
        let snap = |jobs: Vec<JobView>| RendersSnapshot {
            jobs,
            dir_exists: true,
        };
        assert!(vram_conflict(&snap(vec![
            resident.clone(),
            gpu_job.clone()
        ])));
        assert!(
            !vram_conflict(&snap(vec![resident.clone(), cpu_job])),
            "job sem GPU não disputa VRAM"
        );
        assert!(
            !vram_conflict(&snap(vec![gpu_job])),
            "sem servidor residente não há conflito"
        );
        assert!(!vram_conflict(&snap(vec![resident])));
        // servidor morto (abandonado) não segura VRAM
        assert!(!vram_conflict(&snap(vec![
            view(Status::Resident, false, 4, None),
            view(Status::Running, true, 5, None)
        ])));
    }

    #[test]
    fn formats_durations() {
        assert_eq!(fmt_dur(-3), "0s");
        assert_eq!(fmt_dur(42), "42s");
        assert_eq!(fmt_dur(185), "3m05s");
        assert_eq!(fmt_dur(3720), "1h02m");
    }

    #[test]
    fn eta_needs_fine_progress_and_a_measurable_pace() {
        let mut j = parse_job(RENDER).unwrap(); // started 1000, progress 0.25
        assert_eq!(eta_secs(&j, 1030), Some(90)); // 30 s para 25% -> faltam 90 s
        j.progress = Some(0.01);
        assert_eq!(eta_secs(&j, 1030), None);
        j.progress = None;
        assert_eq!(eta_secs(&j, 1030), None);
        j.progress = Some(1.0);
        assert_eq!(eta_secs(&j, 1030), None);
    }

    #[test]
    fn duration_uses_finish_or_last_update() {
        assert_eq!(duration(&job(Status::Ok, 100, Some(160))), 60);
        assert_eq!(duration(&job(Status::Running, 100, None)), 5);
    }
}
