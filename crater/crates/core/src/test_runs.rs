//! Testes rodando agora (vitest, jest, playwright, pytest, cargo test, dotnet test, go test...), achados pela
//! lista de processos do sistema. Só leitura: o `hub mini` mostra, nada aqui mexe em processo.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Ticks por segundo do `starttime` do `/proc/<pid>/stat` (100 em todo Linux comum).
const CLK_TCK: f64 = 100.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestRun {
    pub pid: u32,
    /// Nome do executor: `vitest`, `playwright`, `cargo test`...
    pub runner: &'static str,
    /// Pasta de onde o teste roda (só o último trecho).
    pub project: String,
    /// Segundos desde que o processo começou.
    pub secs: u64,
    /// `starttime` do processo (ticks desde o boot): com o pid, identifica a execução mesmo se o pid voltar.
    pub start: u64,
}

fn base(arg: &str) -> &str {
    let name = arg.rsplit('/').next().unwrap_or(arg);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

fn direct(name: &str) -> Option<&'static str> {
    Some(match name {
        "vitest" => "vitest",
        "jest" => "jest",
        "pytest" | "py.test" => "pytest",
        "mocha" => "mocha",
        "karma" => "karma",
        "playwright" => "playwright",
        "cypress" => "cypress",
        _ => return None,
    })
}

/// Qual executor de testes é esta linha de comando, se for. Só olha o começo (o programa e o primeiro
/// argumento), para `grep vitest` ou `vim pytest` não contarem.
pub fn classify(args: &[String]) -> Option<&'static str> {
    let exe = base(args.first()?);
    let has = |word: &str| args.iter().skip(1).take(4).any(|a| a == word);
    match exe {
        "cargo" if has("test") => return Some("cargo test"),
        "cargo" if has("nextest") => return Some("cargo nextest"),
        "dotnet" if has("test") => return Some("dotnet test"),
        "go" if has("test") => return Some("go test"),
        _ => {}
    }
    let runner = if let Some(r) = direct(exe) {
        r
    } else {
        let python = exe.starts_with("python");
        if !(python || matches!(exe, "node" | "nodejs" | "bun" | "deno" | "npx" | "pnpx")) {
            return None;
        }
        let first = args.get(1)?;
        if python && first == "-m" {
            direct(base(args.get(2)?))?
        } else if first.contains("playwright") {
            "playwright"
        } else {
            direct(base(first))?
        }
    };
    let needs = match runner {
        "playwright" => has("test"),
        "cypress" => has("run"),
        _ => true,
    };
    needs.then_some(runner)
}

fn uptime(root: &Path) -> Option<f64> {
    fs::read_to_string(root.join("uptime"))
        .ok()?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

/// Segundos de vida do processo, pelo `starttime` (campo 22 do `stat`, depois do `)` do nome).
fn age(stat: &str, uptime: f64) -> (u64, u64) {
    let start: u64 = stat
        .rsplit_once(')')
        .and_then(|(_, rest)| rest.split_whitespace().nth(19))
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    ((uptime - start as f64 / CLK_TCK).max(0.0) as u64, start)
}

/// Testes rodando em `root` (`/proc`). Executor repetido na mesma pasta conta uma vez; mais antigo primeiro.
pub fn scan(root: &Path) -> Vec<TestRun> {
    let Some(up) = uptime(root) else {
        return Vec::new();
    };
    let Ok(dir) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut runs: Vec<TestRun> = Vec::new();
    for entry in dir.flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|n| n.parse::<u32>().ok())
        else {
            continue;
        };
        let path: PathBuf = entry.path();
        let Ok(raw) = fs::read(path.join("cmdline")) else {
            continue;
        };
        let args: Vec<String> = raw
            .split(|b| *b == 0)
            .filter(|a| !a.is_empty())
            .map(|a| String::from_utf8_lossy(a).into_owned())
            .collect();
        let Some(runner) = classify(&args) else {
            continue;
        };
        let project = fs::read_link(path.join("cwd"))
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_default();
        let (secs, start) = fs::read_to_string(path.join("stat")).map_or((0, 0), |s| age(&s, up));
        match runs
            .iter_mut()
            .find(|r| r.runner == runner && r.project == project)
        {
            Some(old) => old.secs = old.secs.max(secs),
            None => runs.push(TestRun {
                pid,
                runner,
                project,
                secs,
                start,
            }),
        }
    }
    runs.sort_by(|a, b| b.secs.cmp(&a.secs).then(a.pid.cmp(&b.pid)));
    runs
}

/// Uma execução que terminou (sumiu da lista de processos). O código de saída não dá para saber de fora do
/// processo: o histórico guarda o que se mede dali (quanto tempo levou), não se passou ou falhou.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finished {
    pub runner: String,
    pub project: String,
    pub secs: u64,
    /// Unix time em que sumiu.
    pub end: u64,
    key: String,
}

/// Onde o histórico fica (`~/.local/share/regolith/testes.jsonl`): um arquivo só para todas as janelas.
pub fn history_path(home: &Path) -> PathBuf {
    paths::data_dir(home).join("testes.jsonl")
}

const KEEP: usize = 500;

fn read_all(file: &Path) -> Vec<Finished> {
    fs::read_to_string(file)
        .map(|t| {
            t.lines()
                .filter_map(|l| serde_json::from_str(l).ok())
                .collect()
        })
        .unwrap_or_default()
}

/// As últimas execuções, a mais antiga primeiro.
pub fn load_history(file: &Path) -> Vec<Finished> {
    read_all(file)
}

/// Quem estava em `before` e não está mais em `now`.
pub fn gone(before: &[TestRun], now: &[TestRun]) -> Vec<TestRun> {
    before
        .iter()
        .filter(|b| !now.iter().any(|n| n.pid == b.pid && n.start == b.start))
        .cloned()
        .collect()
}

/// Grava o fim de uma execução. Cada janela do tmux tem o seu painel e todas veem o mesmo teste acabar:
/// a mesma execução (pid + início) só entra uma vez. Devolve se gravou.
pub fn record(file: &Path, run: &TestRun, now_unix: u64) -> std::io::Result<bool> {
    let key = format!("{}-{}", run.pid, run.start);
    let mut all = read_all(file);
    if all.iter().rev().take(50).any(|f| f.key == key) {
        return Ok(false);
    }
    all.push(Finished {
        runner: run.runner.into(),
        project: run.project.clone(),
        secs: run.secs,
        end: now_unix,
        key,
    });
    if all.len() > KEEP {
        all.drain(..all.len() - KEEP);
    }
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut out = fs::File::create(file)?;
    for f in &all {
        writeln!(
            out,
            "{}",
            serde_json::to_string(f).map_err(std::io::Error::other)?
        )?;
    }
    Ok(true)
}

/// Números de um par executor + projeto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stat {
    pub runs: usize,
    pub avg: u64,
    pub min: u64,
    pub max: u64,
}

pub fn stat(history: &[Finished], runner: &str, project: &str) -> Option<Stat> {
    let secs: Vec<u64> = history
        .iter()
        .filter(|f| f.runner == runner && f.project == project)
        .map(|f| f.secs)
        .collect();
    let runs = secs.len();
    (runs > 0).then(|| Stat {
        runs,
        avg: secs.iter().sum::<u64>() / runs as u64,
        min: secs.iter().copied().min().unwrap_or(0),
        max: secs.iter().copied().max().unwrap_or(0),
    })
}

/// Quanto deve levar: a média das últimas 5 execuções do mesmo par. Sem histórico, não há estimativa.
pub fn estimate(history: &[Finished], runner: &str, project: &str) -> Option<u64> {
    let last: Vec<u64> = history
        .iter()
        .rev()
        .filter(|f| f.runner == runner && f.project == project && f.secs > 0)
        .take(5)
        .map(|f| f.secs)
        .collect();
    (!last.is_empty()).then(|| last.iter().sum::<u64>() / last.len() as u64)
}

/// 0.0..=0.99: o tempo corrido sobre o estimado; nunca chega a 100 % até o teste acabar de verdade.
pub fn progress(secs: u64, estimate: u64) -> f64 {
    (secs as f64 / estimate.max(1) as f64).min(0.99)
}

/// `45s`, `3min`, `1h05`.
pub fn elapsed(secs: u64) -> String {
    match secs {
        s if s < 60 => format!("{s}s"),
        s if s < 3600 => format!("{}min", s / 60),
        s => format!("{}h{:02}", s / 3600, s % 3600 / 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(line: &str) -> Vec<String> {
        line.split(' ').map(String::from).collect()
    }

    #[test]
    fn knows_the_usual_runners() {
        let case = |line: &str| classify(&args(line));
        assert_eq!(case("node /p/node_modules/.bin/vitest run"), Some("vitest"));
        assert_eq!(case("node /p/node_modules/jest/bin/jest.js"), Some("jest"));
        assert_eq!(case("python3 -m pytest -x"), Some("pytest"));
        assert_eq!(case("cargo test --workspace"), Some("cargo test"));
        assert_eq!(case("cargo +nightly test"), Some("cargo test"));
        assert_eq!(case("dotnet test Foo.sln"), Some("dotnet test"));
        assert_eq!(case("go test ./..."), Some("go test"));
        assert_eq!(
            case("node /p/node_modules/@playwright/test/cli.js test"),
            Some("playwright")
        );
    }

    #[test]
    fn ignores_what_only_mentions_a_runner() {
        let case = |line: &str| classify(&args(line));
        assert_eq!(case("grep vitest src"), None);
        assert_eq!(case("vim pytest.ini"), None);
        assert_eq!(case("cargo build"), None);
        assert_eq!(case("node /p/playwright/cli.js install"), None);
        assert_eq!(case("node server.js"), None);
    }

    #[test]
    fn scans_a_fake_proc() {
        let root = std::env::temp_dir().join(format!("test-runs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("42")).unwrap();
        fs::create_dir_all(root.join("43")).unwrap();
        fs::write(root.join("uptime"), "1000.50 900.00\n").unwrap();
        fs::write(root.join("42/cmdline"), b"cargo\0test\0").unwrap();
        // starttime = campo 22: 100 s de uptime * 100 ticks = 10000 -> 900 s de vida
        fs::write(
            root.join("42/stat"),
            "42 (cargo test) S 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 10000 0",
        )
        .unwrap();
        std::os::unix::fs::symlink("/home/x/frontend", root.join("42/cwd")).unwrap();
        fs::write(root.join("43/cmdline"), b"zsh\0").unwrap();
        let runs = scan(&root);
        let _ = fs::remove_dir_all(&root);
        assert_eq!(runs.len(), 1);
        assert_eq!(
            (runs[0].runner, runs[0].project.as_str(), runs[0].secs),
            ("cargo test", "frontend", 900)
        );
    }

    fn run(pid: u32, secs: u64) -> TestRun {
        TestRun {
            pid,
            runner: "vitest",
            project: "front".into(),
            secs,
            start: 7,
        }
    }

    #[test]
    fn history_records_once_and_estimates_from_the_last_runs() {
        let dir = std::env::temp_dir().join(format!("test-hist-{}", std::process::id()));
        let file = dir.join("testes.jsonl");
        let _ = fs::remove_dir_all(&dir);
        assert!(record(&file, &run(1, 60), 1000).unwrap());
        // a segunda janela viu o mesmo teste acabar
        assert!(!record(&file, &run(1, 60), 1001).unwrap());
        assert!(record(&file, &run(2, 120), 1100).unwrap());
        let hist = load_history(&file);
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(hist.len(), 2);
        assert_eq!(estimate(&hist, "vitest", "front"), Some(90));
        assert_eq!(estimate(&hist, "vitest", "outro"), None);
        let st = stat(&hist, "vitest", "front").unwrap();
        assert_eq!((st.runs, st.avg, st.min, st.max), (2, 90, 60, 120));
    }

    #[test]
    fn finished_runs_are_the_ones_that_left_the_list() {
        let (a, b) = (run(1, 10), run(2, 5));
        let gone = gone(&[a.clone(), b.clone()], &[b]);
        assert_eq!(gone, vec![a]);
        assert!(progress(500, 100) < 1.0);
        assert!((progress(50, 100) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn elapsed_reads_short() {
        assert_eq!(elapsed(5), "5s");
        assert_eq!(elapsed(180), "3min");
        assert_eq!(elapsed(3900), "1h05");
    }
}
