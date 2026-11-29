use dynamic::{LoadError, Manifest, Output, View};
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};

/// (tab index, section index) identify who a background result belongs to.
pub enum DynMsg {
    Fetched(usize, usize, Result<Output, String>),
    Action(usize, Result<String, String>),
}

/// One project's piece of a tab: same-named manifests of different projects share a tab.
pub struct Section {
    pub project: String,
    pub manifest: Option<Arc<Manifest>>,
    /// Why the manifest was rejected (the section then shows this instead of data).
    pub broken: Option<String>,
    pub out: Output,
    pub error: Option<String>,
    pub loading: bool,
    last_fetch: Option<Instant>,
}

impl Section {
    fn new(project: &str, loaded: Result<Manifest, LoadError>) -> Self {
        let (manifest, broken) = match loaded {
            Ok(m) => (Some(Arc::new(m)), None),
            Err(e) => (None, Some(e.message)),
        };
        Section {
            project: project.to_string(),
            manifest,
            broken,
            out: Output::default(),
            error: None,
            loading: false,
            last_fetch: None,
        }
    }

    /// Rows the cursor can land on (text views are read-only).
    pub fn selectable_rows(&self) -> usize {
        match &self.manifest {
            Some(m) if m.view != View::Text => self.out.rows.len(),
            _ => 0,
        }
    }

    fn tick(&mut self, tab: usize, idx: usize, tx: &Sender<DynMsg>) {
        let Some(m) = &self.manifest else { return };
        let due = match self.last_fetch {
            None => true,
            Some(at) => m.refresh > 0 && at.elapsed() >= Duration::from_secs(m.refresh),
        };
        if self.loading || !due {
            return;
        }
        self.loading = true;
        self.last_fetch = Some(Instant::now());
        let (m, tx) = (m.clone(), tx.clone());
        thread::spawn(move || {
            let _ = tx.send(DynMsg::Fetched(tab, idx, m.fetch()));
        });
    }
}

pub struct DynTab {
    pub title: String,
    pub sections: Vec<Section>,
    /// Index among all selectable rows of all sections, top to bottom.
    pub selected: usize,
    /// Last action result: (message, ok).
    pub status: Option<(String, bool)>,
    /// (section, action) waiting for y/n.
    pub confirm: Option<(usize, usize)>,
}

/// Groups manifests by name (case-insensitive), keeping first-seen order; each project becomes a section.
/// Rejected manifests stay visible as their own tab named after the file.
pub fn group(loaded: Vec<(String, Result<Manifest, LoadError>)>) -> Vec<DynTab> {
    let mut tabs: Vec<(String, DynTab)> = Vec::new();
    for (project, result) in loaded {
        let (key, title) = match &result {
            Ok(m) => (m.name.to_lowercase(), m.name.clone()),
            Err(e) => (format!("\0{project}/{}", e.file), e.file.clone()),
        };
        let section = Section::new(&project, result);
        match tabs.iter_mut().find(|(k, _)| *k == key) {
            Some((_, tab)) => tab.sections.push(section),
            None => tabs.push((
                key,
                DynTab {
                    title,
                    sections: vec![section],
                    selected: 0,
                    status: None,
                    confirm: None,
                },
            )),
        }
    }
    tabs.into_iter().map(|(_, t)| t).collect()
}

impl DynTab {
    fn total_rows(&self) -> usize {
        self.sections.iter().map(Section::selectable_rows).sum()
    }

    /// (section, row) under the cursor.
    pub fn cursor(&self) -> Option<(usize, usize)> {
        let mut left = self.selected;
        for (i, s) in self.sections.iter().enumerate() {
            let n = s.selectable_rows();
            if left < n {
                return Some((i, left));
            }
            left -= n;
        }
        None
    }

    /// Section whose actions apply: the one under the cursor, else the first with a manifest.
    pub fn active_section(&self) -> Option<usize> {
        self.cursor()
            .map(|(s, _)| s)
            .or_else(|| self.sections.iter().position(|s| s.manifest.is_some()))
    }

    pub fn move_selection(&mut self, delta: isize) {
        let last = self.total_rows().saturating_sub(1) as isize;
        self.selected = (self.selected as isize + delta).clamp(0, last) as usize;
    }

    /// Forces the next `tick` to fetch every section.
    pub fn invalidate(&mut self) {
        self.sections.iter_mut().for_each(|s| s.last_fetch = None);
    }

    pub fn loading(&self) -> bool {
        self.sections.iter().any(|s| s.loading)
    }

    /// Starts background fetches for sections that are due; only called for the visible tab.
    pub fn tick(&mut self, idx: usize, tx: &Sender<DynMsg>) {
        for (i, s) in self.sections.iter_mut().enumerate() {
            s.tick(idx, i, tx);
        }
    }

    pub fn run_action(&mut self, tab: usize, section: usize, action: usize, tx: &Sender<DynMsg>) {
        let Some(m) = self.sections[section].manifest.clone() else {
            return;
        };
        let row = match self.cursor() {
            Some((s, r)) if s == section => self.sections[s].out.rows.get(r).cloned(),
            _ => None,
        };
        let tx = tx.clone();
        self.status = Some((format!("{}...", m.actions[action].label), true));
        thread::spawn(move || {
            let _ = tx.send(DynMsg::Action(
                tab,
                m.run_action(&m.actions[action], row.as_ref()),
            ));
        });
    }

    pub fn apply(&mut self, msg: DynMsg) {
        match msg {
            DynMsg::Fetched(_, i, result) => {
                if let Some(s) = self.sections.get_mut(i) {
                    s.loading = false;
                    match result {
                        Ok(out) => {
                            s.out = out;
                            s.error = None;
                        }
                        // keep the previous rows on screen; a flaky refresh should not blank the section
                        Err(e) => s.error = Some(e),
                    }
                }
                self.selected = self.selected.min(self.total_rows().saturating_sub(1));
            }
            DynMsg::Action(_, result) => {
                self.status = Some(match result {
                    Ok(msg) => (msg, true),
                    Err(e) => (e, false),
                });
                self.invalidate();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dynamic::Row;

    fn manifest(name: &str, view: &str) -> Result<Manifest, LoadError> {
        Ok(Manifest::parse(&format!(
            "name = \"{name}\"\nsource = \"true\"\nview = \"{view}\"\n"
        ))
        .unwrap())
    }

    fn with_rows(tab: &mut DynTab, section: usize, n: usize) {
        tab.sections[section].out.rows = (0..n)
            .map(|i| Row {
                cells: vec![i.to_string()],
                raw: i.to_string(),
            })
            .collect();
    }

    #[test]
    fn same_name_across_projects_shares_one_tab_in_first_seen_order() {
        let tabs = group(vec![
            ("acme".into(), manifest("DOCKER", "list")),
            ("acme".into(), manifest("GIT", "list")),
            ("shopee".into(), manifest("docker", "list")),
            ("shopee".into(), manifest("GIT", "list")),
        ]);
        assert_eq!(
            tabs.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(),
            ["DOCKER", "GIT"]
        );
        let docker: Vec<_> = tabs[0]
            .sections
            .iter()
            .map(|s| s.project.as_str())
            .collect();
        assert_eq!(docker, ["acme", "shopee"]);
    }

    #[test]
    fn rejected_manifests_keep_their_own_tab() {
        let bad = Err(LoadError {
            file: "05-x.toml".into(),
            message: "boom".into(),
        });
        let tabs = group(vec![
            ("a".into(), bad),
            ("a".into(), manifest("GIT", "list")),
        ]);
        assert_eq!(tabs.len(), 2);
        assert_eq!(tabs[0].title, "05-x.toml");
        assert_eq!(tabs[0].sections[0].broken.as_deref(), Some("boom"));
    }

    #[test]
    fn cursor_walks_rows_across_sections_and_skips_text_views() {
        let mut tabs = group(vec![
            ("a".into(), manifest("T", "list")),
            ("b".into(), manifest("T", "text")),
            ("c".into(), manifest("T", "table")),
        ]);
        let t = &mut tabs[0];
        with_rows(t, 0, 2);
        with_rows(t, 1, 5); // text: not selectable
        with_rows(t, 2, 2);
        assert_eq!(t.total_rows(), 4);
        assert_eq!(t.cursor(), Some((0, 0)));
        t.move_selection(1);
        assert_eq!(t.cursor(), Some((0, 1)));
        t.move_selection(1);
        assert_eq!(t.cursor(), Some((2, 0)));
        t.move_selection(10);
        assert_eq!(t.cursor(), Some((2, 1)));
        assert_eq!(t.active_section(), Some(2));
    }
}
