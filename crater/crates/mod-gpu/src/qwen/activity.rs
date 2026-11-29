//! Histórico de chamadas da skill `/local-agent` (`.claude/local-agent.log` do projeto): uma linha
//! por evento, `<ISO-8601> START|OK|ERR <agent-id> <nota>`.

use std::time::{Duration, SystemTime};

/// Sem `OK`/`ERR` depois de um `START` por mais que isso, a chamada é dada como abandonada (sessão
/// caiu no meio) em vez de "chamando..." pra sempre.
const STALE_AFTER: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Start,
    Ok,
    Err,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// Prefixo ISO-8601 bruto (`date -Iseconds`); só pra exibir — `HH:MM` é `&ts[11..16]`.
    pub ts: String,
    pub event: Event,
    pub agent: String,
    pub note: String,
}

/// Linha mal formada é ignorada (não derruba o painel inteiro por causa de um `echo` quebrado).
pub fn parse_lines(lines: &[String]) -> Vec<Entry> {
    lines.iter().filter_map(|l| parse_line(l)).collect()
}

fn parse_line(line: &str) -> Option<Entry> {
    let mut parts = line.splitn(4, ' ');
    let ts = parts.next()?.to_string();
    let event = match parts.next()? {
        "START" => Event::Start,
        "OK" => Event::Ok,
        "ERR" => Event::Err,
        _ => return None,
    };
    let agent = parts.next()?.to_string();
    let note = parts.next().unwrap_or("").to_string();
    Some(Entry {
        ts,
        event,
        agent,
        note,
    })
}

/// Agente da chamada em andamento (última entrada é `Start` sem `Ok`/`Err` depois) se o log ainda
/// não estiver "parado" há mais que `STALE_AFTER` — `log_mtime` evita precisar parsear o timestamp
/// ISO da linha pra calcular o tempo decorrido.
pub fn current_call(entries: &[Entry], log_mtime: SystemTime) -> Option<&str> {
    let last = entries.last()?;
    if last.event != Event::Start {
        return None;
    }
    let elapsed = SystemTime::now().duration_since(log_mtime).ok()?;
    (elapsed < STALE_AFTER).then_some(last.agent.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(raw: &[&str]) -> Vec<String> {
        raw.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parses_known_events_and_skips_bad_lines() {
        let entries = parse_lines(&lines(&[
            "2026-10-26T15:40:12-03:00 START qa-shopee rodar pint",
            "linha quebrada sem evento",
            "2026-10-26T15:40:45-03:00 OK qa-shopee concluido",
        ]));
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].event, Event::Start);
        assert_eq!(entries[0].agent, "qa-shopee");
        assert_eq!(entries[0].note, "rodar pint");
        assert_eq!(entries[1].event, Event::Ok);
    }

    #[test]
    fn current_call_is_none_without_a_dangling_start() {
        let entries = parse_lines(&lines(&[
            "2026-10-26T15:40:12-03:00 START qa-shopee x",
            "2026-10-26T15:40:45-03:00 OK qa-shopee x",
        ]));
        assert_eq!(current_call(&entries, SystemTime::now()), None);
    }

    #[test]
    fn current_call_is_some_right_after_a_fresh_start() {
        let entries = parse_lines(&lines(&["2026-10-26T15:40:12-03:00 START qa-shopee x"]));
        assert_eq!(current_call(&entries, SystemTime::now()), Some("qa-shopee"));
    }

    #[test]
    fn current_call_is_none_when_the_start_is_stale() {
        let entries = parse_lines(&lines(&["2026-10-26T15:40:12-03:00 START qa-shopee x"]));
        let old = SystemTime::now() - Duration::from_secs(20 * 60);
        assert_eq!(current_call(&entries, old), None);
    }
}
