//! Leitura do diretório de jobs. Nunca escreve, move ou apaga nada: quem poda é o produtor (`scripts/job.cjs`).

use super::state::{Job, JobView, RendersSnapshot, classify, order, parse_job};
use std::fs;
use std::path::{Path, PathBuf};

/// `$REGOLITH_JOBS_DIR`, senão `~/.local/state/regolith/renders` (mesmo padrão do produtor).
pub fn jobs_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("REGOLITH_JOBS_DIR").filter(|d| !d.is_empty()) {
        return PathBuf::from(d);
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    home.join(".local/state/regolith/renders")
}

pub fn snapshot() -> RendersSnapshot {
    snapshot_in(&jobs_dir(), process_alive)
}

/// `alive` é injetado para os testes não dependerem de processos reais.
pub fn snapshot_in(dir: &Path, alive: impl Fn(&Job) -> bool) -> RendersSnapshot {
    let Ok(entries) = fs::read_dir(dir) else {
        return RendersSnapshot::default();
    };
    let views = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        // `*.json.tmp` é escrita em andamento do produtor: tem extensão `tmp`, então fica de fora aqui
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter_map(|p| parse_job(&fs::read_to_string(p).ok()?))
        .map(|job| {
            let phase = classify(&job, alive(&job));
            JobView { job, phase }
        })
        .collect();
    RendersSnapshot {
        jobs: order(views),
        dir_exists: true,
    }
}

/// Quanto do fim do log lemos por vez: logs de áudio/render crescem sem parar, e só o fim interessa.
const LOG_TAIL_BYTES: u64 = 64 * 1024;
/// Linhas devolvidas (a tela mostra as que couberem, sempre as mais recentes).
pub const LOG_TAIL_LINES: usize = 200;

/// Últimas linhas do log do job (`<id>.log` ao lado do JSON). Vazio se o job não tem log.
/// Só leitura. `id` vem de um arquivo do diretório, mas nunca vira caminho fora dele.
pub fn log_tail(id: &str) -> Vec<String> {
    log_tail_in(&jobs_dir(), id)
}

pub fn log_tail_in(dir: &Path, id: &str) -> Vec<String> {
    use std::io::{Read, Seek, SeekFrom};
    if id.is_empty() || id.contains('/') || id.contains("..") {
        return Vec::new();
    }
    let Ok(mut f) = fs::File::open(dir.join(format!("{id}.log"))) else {
        return Vec::new();
    };
    let len = f.metadata().map_or(0, |m| m.len());
    let start = len.saturating_sub(LOG_TAIL_BYTES);
    if f.seek(SeekFrom::Start(start)).is_err() {
        return Vec::new();
    }
    let mut buf = Vec::new();
    if f.take(LOG_TAIL_BYTES).read_to_end(&mut buf).is_err() {
        return Vec::new();
    }
    clean_log(&String::from_utf8_lossy(&buf), start > 0)
}

/// Barras de progresso reescrevem a linha com `\r`: vale só o último trecho. Sequências de cor ANSI saem.
/// `cut` = começamos no meio do arquivo, então a primeira linha pode estar cortada e é descartada.
pub fn clean_log(text: &str, cut: bool) -> Vec<String> {
    let mut lines: Vec<String> = text
        .split('\n')
        .map(|l| strip_ansi(l.rsplit('\r').find(|p| !p.is_empty()).unwrap_or("")))
        .collect();
    if cut && !lines.is_empty() {
        lines.remove(0);
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    let skip = lines.len().saturating_sub(LOG_TAIL_LINES);
    lines.split_off(skip)
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for n in chars.by_ref() {
                    if n.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else if c != '\t' && c.is_control() {
            continue;
        } else {
            out.push(if c == '\t' { ' ' } else { c });
        }
    }
    out
}

/// Processos de um job agrupados por nome (ex.: `chrome-headless-shell ×7`), para a vista de detalhe.
#[derive(Debug, Clone, PartialEq)]
pub struct ProcGroup {
    pub name: String,
    pub count: usize,
    /// Soma de utime+stime (ticks de 1/100 s); o worker deriva a % de CPU entre duas leituras.
    pub ticks: u64,
    pub rss_mb: u64,
}

/// (comm, ppid, utime+stime, rss em páginas) de uma linha de `/proc/<pid>/stat`.
pub fn parse_proc_stat(stat: &str) -> Option<(String, i64, u64, u64)> {
    let open = stat.find('(')?;
    let close = stat.rfind(')')?;
    let comm = stat.get(open + 1..close)?.to_string();
    let f: Vec<&str> = stat.get(close + 1..)?.split_whitespace().collect();
    // depois do `)`: índice 0 = estado, 1 = ppid, 11/12 = utime/stime, 21 = rss
    Some((
        comm,
        f.get(1)?.parse().ok()?,
        f.get(11)?.parse::<u64>().ok()? + f.get(12)?.parse::<u64>().ok()?,
        f.get(21)?.parse().ok()?,
    ))
}

/// Descendentes de `root` (inclui ele) lidos de `/proc`, agrupados por nome, mais pesados primeiro.
pub fn proc_groups(root: i64) -> Vec<ProcGroup> {
    let mut all: Vec<(i64, String, i64, u64, u64)> = Vec::new();
    if let Ok(rd) = fs::read_dir("/proc") {
        for e in rd.flatten() {
            let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<i64>().ok()) else {
                continue;
            };
            if let Some((comm, ppid, ticks, rss)) = fs::read_to_string(format!("/proc/{pid}/stat"))
                .ok()
                .as_deref()
                .and_then(parse_proc_stat)
            {
                all.push((pid, comm, ppid, ticks, rss));
            }
        }
    }
    group_tree(&all, root)
}

pub fn group_tree(all: &[(i64, String, i64, u64, u64)], root: i64) -> Vec<ProcGroup> {
    let mut in_tree = vec![root];
    let mut i = 0;
    while i < in_tree.len() {
        let parent = in_tree[i];
        let kids: Vec<i64> = all
            .iter()
            .filter(|p| p.2 == parent && !in_tree.contains(&p.0))
            .map(|p| p.0)
            .collect();
        in_tree.extend(kids);
        i += 1;
    }
    let mut groups: Vec<ProcGroup> = Vec::new();
    for (_, comm, _, ticks, rss) in all.iter().filter(|p| in_tree.contains(&p.0)) {
        let mb = rss * 4096 / (1024 * 1024);
        match groups.iter_mut().find(|g| &g.name == comm) {
            Some(g) => {
                g.count += 1;
                g.ticks += ticks;
                g.rss_mb += mb;
            }
            None => groups.push(ProcGroup {
                name: comm.clone(),
                count: 1,
                ticks: *ticks,
                rss_mb: mb,
            }),
        }
    }
    groups.sort_by(|a, b| b.rss_mb.cmp(&a.rss_mb).then(a.name.cmp(&b.name)));
    groups
}

/// Campo 22 de `/proc/<pid>/stat` (início do processo em ticks). O nome do comando fica entre
/// parênteses e pode ter espaço ou `)`, então o corte é no ÚLTIMO `)`.
pub fn parse_stat_start(stat: &str) -> Option<u64> {
    let rest = &stat[stat.rfind(')')? + 1..];
    // depois do `)` o primeiro campo é o 3 (estado); o 22 é o índice 19
    rest.split_whitespace().nth(19)?.parse().ok()
}

/// Vivo = o pid existe e, quando o job gravou `pid_start`, é o mesmo processo (pid reaproveitado não conta).
pub fn process_alive(job: &Job) -> bool {
    if job.pid <= 0 {
        return false;
    }
    let Ok(stat) = fs::read_to_string(format!("/proc/{}/stat", job.pid)) else {
        return false;
    };
    match job.pid_start {
        Some(expected) => parse_stat_start(&stat) == Some(expected),
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renders::state::Phase;

    fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("modgpu-renders-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn write(dir: &Path, name: &str, status: &str, pid: i64, started: i64) {
        let body = format!(
            r#"{{"version":1,"id":"{name}","kind":"render","brand":"b","slug":"s","status":"{status}","gpu":true,"pid":{pid},"pid_start":null,"started":{started},"updated":{started},"finished":null,"step":"render","step_n":1,"step_total":3,"progress":null,"detail":""}}"#
        );
        fs::write(dir.join(format!("{name}.json")), body).unwrap();
    }

    #[test]
    fn missing_dir_is_an_empty_snapshot_not_an_error() {
        let s = snapshot_in(&scratch("missing").join("nope"), |_| true);
        assert!(s.jobs.is_empty() && !s.dir_exists);
    }

    #[test]
    fn reads_json_ignores_tmp_and_garbage() {
        let d = scratch("read");
        write(&d, "a", "running", 1, 10);
        fs::write(d.join("b.json.tmp"), "{ meio escrito").unwrap();
        fs::write(d.join("c.json"), "lixo").unwrap();
        fs::write(d.join("d.txt"), "{}").unwrap();
        let s = snapshot_in(&d, |_| true);
        assert!(s.dir_exists);
        assert_eq!(s.jobs.len(), 1);
        assert_eq!(s.jobs[0].job.id, "a");
        assert_eq!(s.jobs[0].phase, Phase::Running);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn liveness_is_injected_and_decides_the_phase() {
        let d = scratch("alive");
        write(&d, "vivo", "running", 100, 20);
        write(&d, "morto", "running", 200, 10);
        let s = snapshot_in(&d, |j| j.pid == 100);
        let phases: Vec<_> = s
            .jobs
            .iter()
            .map(|v| (v.job.id.as_str(), v.phase))
            .collect();
        assert_eq!(
            phases,
            [("vivo", Phase::Running), ("morto", Phase::Abandoned)]
        );
        assert_eq!(s.active().count(), 1);
        assert_eq!(s.history().len(), 1);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn never_modifies_the_directory() {
        let d = scratch("ro");
        write(&d, "a", "running", 1, 10);
        write(&d, "b", "ok", 1, 5);
        let before: Vec<_> = {
            let mut v: Vec<_> = fs::read_dir(&d)
                .unwrap()
                .map(|e| e.unwrap().file_name())
                .collect();
            v.sort();
            v
        };
        let _ = snapshot_in(&d, |_| false);
        let mut after: Vec<_> = fs::read_dir(&d)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        after.sort();
        assert_eq!(before, after);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn log_tail_keeps_last_segment_of_cr_lines_and_strips_ansi() {
        let d = scratch("log");
        fs::write(
            d.join("j.log"),
            "um\n\x1b[32mRendered 1/9\x1b[0m\rRendered 5/9\rRendered 9/9\ndois\n\n",
        )
        .unwrap();
        assert_eq!(log_tail_in(&d, "j"), ["um", "Rendered 9/9", "dois"]);
        assert!(log_tail_in(&d, "nao-existe").is_empty());
        assert!(
            log_tail_in(&d, "../j").is_empty(),
            "id nunca sai do diretório"
        );
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn log_tail_reads_only_the_end_of_a_huge_log() {
        let d = scratch("biglog");
        let big: String = (0..40_000).map(|i| format!("linha {i}\n")).collect();
        fs::write(d.join("j.log"), &big).unwrap();
        let t = log_tail_in(&d, "j");
        assert_eq!(t.len(), LOG_TAIL_LINES);
        assert_eq!(t.last().unwrap(), "linha 39999");
        assert!(
            t.iter().all(|l| l.starts_with("linha ")),
            "linha cortada no começo foi descartada"
        );
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn proc_stat_parses_odd_names_and_groups_the_tree_by_name() {
        let tail = "S 7 2 3 4 5 6 7 8 9 10 30 20 13 14 15 16 17 18 19 21 25600 99";
        let (comm, ppid, ticks, rss) =
            parse_proc_stat(&format!("123 (chrome (x)) {tail}")).unwrap();
        assert_eq!(
            (comm.as_str(), ppid, ticks, rss),
            ("chrome (x)", 7, 50, 25600)
        );
        assert!(parse_proc_stat("lixo").is_none());
        let all = vec![
            (1, "bash".to_string(), 0, 0, 0),
            (10, "node".into(), 1, 100, 25600),
            (11, "chrome".into(), 10, 400, 51200),
            (12, "chrome".into(), 10, 300, 51200),
            (13, "ffmpeg".into(), 10, 50, 2560),
            (99, "outro".into(), 5, 999, 999),
        ];
        let g = group_tree(&all, 10);
        let names: Vec<_> = g
            .iter()
            .map(|x| (x.name.as_str(), x.count, x.ticks, x.rss_mb))
            .collect();
        assert_eq!(
            names,
            [
                ("chrome", 2, 700, 400),
                ("node", 1, 100, 100),
                ("ffmpeg", 1, 50, 10)
            ]
        );
    }

    #[test]
    fn proc_groups_reads_the_real_proc_tree() {
        let g = proc_groups(std::process::id() as i64);
        assert!(
            g.iter().map(|x| x.count).sum::<usize>() >= 1,
            "ao menos o próprio processo"
        );
        assert!(
            proc_groups(i64::MAX).is_empty(),
            "pid inexistente não devolve nada"
        );
    }

    #[test]
    fn stat_start_survives_odd_command_names() {
        // campos 3..22 depois do `)`; o 22 (índice 19) é o 791813
        let tail = "S 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 791813 99";
        assert_eq!(
            parse_stat_start(&format!("123 (node) {tail}")),
            Some(791813)
        );
        assert_eq!(
            parse_stat_start(&format!("123 (a b) (c) {tail}")),
            Some(791813)
        );
        assert_eq!(parse_stat_start("123 (node) S 1"), None);
        assert_eq!(parse_stat_start("sem parenteses"), None);
    }

    #[test]
    fn own_process_is_alive_and_a_reused_pid_is_not() {
        let me = std::process::id() as i64;
        let stat = fs::read_to_string(format!("/proc/{me}/stat")).unwrap();
        let start = parse_stat_start(&stat).unwrap();
        let mut j = Job {
            pid: me,
            pid_start: Some(start),
            ..Job::default()
        };
        assert!(process_alive(&j));
        j.pid_start = Some(start + 1);
        assert!(!process_alive(&j), "mesmo pid, outro processo");
        j.pid_start = None;
        assert!(process_alive(&j));
        j.pid = 0;
        assert!(!process_alive(&j));
    }
}
