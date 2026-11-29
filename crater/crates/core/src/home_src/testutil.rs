//! Fake `Fetch` shared by the tests of the home sources.

use anyhow::anyhow;
use bot_worker::http::{Fetch, Probe, Reply};
use std::collections::HashMap;
use std::sync::Mutex;

type Route = Result<(u16, String), String>;
/// (method, url, headers, body)
type Call = (String, String, Vec<(String, String)>, String);

/// Answers by exact URL (GET and POST apart); unknown URLs fail like a dead network.
#[derive(Default)]
pub struct FakeFetch {
    pub routes: HashMap<String, Route>,
    pub posts: HashMap<String, Route>,
    pub probe: Option<Result<Probe, String>>,
    /// Every request seen.
    pub calls: Mutex<Vec<Call>>,
}

impl FakeFetch {
    pub fn ok(mut self, url: &str, body: &str) -> Self {
        self.routes.insert(url.into(), Ok((200, body.into())));
        self
    }

    pub fn status(mut self, url: &str, status: u16) -> Self {
        self.routes.insert(url.into(), Ok((status, String::new())));
        self
    }

    pub fn post_ok(mut self, url: &str, body: &str) -> Self {
        self.posts.insert(url.into(), Ok((200, body.into())));
        self
    }

    pub fn urls(&self) -> Vec<String> {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .map(|c| c.1.clone())
            .collect()
    }

    fn answer(route: Option<&Route>) -> anyhow::Result<Reply> {
        match route {
            Some(Ok((status, body))) => Ok(Reply {
                status: *status,
                body: body.clone(),
            }),
            Some(Err(e)) => Err(anyhow!("{e}")),
            None => Err(anyhow!("curl: (6) Could not resolve host")),
        }
    }
}

impl Fetch for FakeFetch {
    fn get(&self, url: &str, headers: &[(String, String)], _timeout: u64) -> anyhow::Result<Reply> {
        self.calls.lock().unwrap().push((
            "GET".into(),
            url.into(),
            headers.to_vec(),
            String::new(),
        ));
        Self::answer(self.routes.get(url))
    }

    fn post(
        &self,
        url: &str,
        headers: &[(String, String)],
        body: &str,
        _timeout: u64,
    ) -> anyhow::Result<Reply> {
        self.calls
            .lock()
            .unwrap()
            .push(("POST".into(), url.into(), headers.to_vec(), body.into()));
        Self::answer(self.posts.get(url))
    }

    fn probe(&self, _url: &str, _timeout: u64) -> anyhow::Result<Probe> {
        match self.probe.clone() {
            Some(Ok(p)) => Ok(p),
            Some(Err(e)) => Err(anyhow!("{e}")),
            None => Err(anyhow!("no probe")),
        }
    }
}

/// Real output of `curl 'https://wttr.in/Sao%20Paulo?0&lang=pt&m'` (2026-10-29), escapes included.
pub const WTTR_ANSI: &str = "Previsão do tempo para: Sao Paulo\n\n  \x1b[38;5;240;1m     .-.     \x1b[0m Chuva moderada\n  \x1b[38;5;240;1m    (   ).   \x1b[0m \x1b[38;5;190m+19\x1b[0m(\x1b[38;5;190m20\x1b[0m) °C\x1b[0m\n  \x1b[38;5;240;1m   (___(__)  \x1b[0m \x1b[1m→\x1b[0m \x1b[38;5;154m9\x1b[0m km/h\x1b[0m\n  \x1b[38;5;21;1m  ‚‘‚‘‚‘‚‘   \x1b[0m 7 km\x1b[0m\n  \x1b[38;5;21;1m  ‚’‚’‚’‚’   \x1b[0m 2.9 mm\x1b[0m\n";
