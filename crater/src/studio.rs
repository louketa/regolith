//! A aba CRIAR: editor de grupos, sistemas, abas, SSH e arquivos. O esquema e a gravação são do
//! `regolith_core::confedit` (a GUI usa o mesmo); aqui ficam o cursor e a digitação.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use regolith_core::confedit::{self, Entry, FieldKind, KINDS, Kind};
use serde_json::{Map, Value, json};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Level {
    #[default]
    Kinds,
    Items,
    Form,
}

/// Texto sendo digitado num campo.
pub struct Typing {
    pub text: Vec<char>,
    pub cursor: usize,
    pub multiline: bool,
}

#[derive(Default)]
pub struct Studio {
    home: PathBuf,
    pub level: Level,
    pub kind: usize,
    pub items: Vec<Entry>,
    pub item: usize,
    /// Id do item no formulário; vazio = novo.
    pub id: String,
    pub values: Map<String, Value>,
    pub field: usize,
    pub typing: Option<Typing>,
    pub confirm_delete: bool,
    pub dirty: bool,
    pub status: Option<(String, bool)>,
}

impl Studio {
    pub fn open(&mut self, home: impl Into<PathBuf>) {
        self.home = home.into();
        self.status = None;
        if self.level == Level::Items {
            self.refresh();
        }
    }

    pub fn current_kind(&self) -> &'static Kind {
        &KINDS[self.kind]
    }

    /// Dentro de um tipo, todas as teclas são do editor.
    pub fn capturing(&self) -> bool {
        self.level != Level::Kinds
    }

    /// O valor do campo como texto (listas: uma linha por item).
    pub fn text(&self, key: &str) -> String {
        match self.values.get(key) {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Array(a)) => a
                .iter()
                .map(|v| v.as_str().map_or_else(|| v.to_string(), String::from))
                .collect::<Vec<_>>()
                .join("\n"),
            Some(Value::Bool(b)) => if *b { "sim" } else { "não" }.into(),
            Some(Value::Null) | None => String::new(),
            Some(v) => v.to_string(),
        }
    }

    fn refresh(&mut self) {
        match confedit::list(&self.home, self.current_kind().id) {
            Ok(items) => self.items = items,
            Err(e) => {
                self.items = Vec::new();
                self.status = Some((format!("{e:#}"), false));
            }
        }
        self.item = self.item.min(self.items.len().saturating_sub(1));
    }

    fn edit(&mut self, id: String) {
        match confedit::get(&self.home, self.current_kind().id, &id) {
            Ok(values) => {
                (self.id, self.values, self.level) = (id, values, Level::Form);
                (self.field, self.dirty, self.status) = (0, false, None);
            }
            Err(e) => self.status = Some((format!("{e:#}"), false)),
        }
    }

    fn report<T>(&mut self, result: anyhow::Result<T>, ok: &str) -> Option<T> {
        match result {
            Ok(v) => {
                self.status = Some((ok.into(), true));
                Some(v)
            }
            Err(e) => {
                self.status = Some((format!("{e:#}"), false));
                None
            }
        }
    }

    fn type_key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let Some(t) = &mut self.typing else { return };
        let line_start = |t: &Typing, at: usize| {
            t.text[..at]
                .iter()
                .rposition(|c| *c == '\n')
                .map_or(0, |i| i + 1)
        };
        let line_end = |t: &Typing, at: usize| {
            t.text[at..]
                .iter()
                .position(|c| *c == '\n')
                .map_or(t.text.len(), |i| at + i)
        };
        let done = match key.code {
            KeyCode::Esc => {
                self.typing = None;
                return;
            }
            KeyCode::Char('s') if ctrl => true,
            KeyCode::Enter if !t.multiline => true,
            KeyCode::Enter => {
                t.text.insert(t.cursor, '\n');
                t.cursor += 1;
                false
            }
            KeyCode::Char(c) if !ctrl => {
                t.text.insert(t.cursor, c);
                t.cursor += 1;
                false
            }
            KeyCode::Backspace if t.cursor > 0 => {
                t.cursor -= 1;
                t.text.remove(t.cursor);
                false
            }
            KeyCode::Delete if t.cursor < t.text.len() => {
                t.text.remove(t.cursor);
                false
            }
            KeyCode::Left => {
                t.cursor = t.cursor.saturating_sub(1);
                false
            }
            KeyCode::Right => {
                t.cursor = (t.cursor + 1).min(t.text.len());
                false
            }
            KeyCode::Home => {
                t.cursor = line_start(t, t.cursor);
                false
            }
            KeyCode::End => {
                t.cursor = line_end(t, t.cursor);
                false
            }
            KeyCode::Up | KeyCode::Down => {
                let start = line_start(t, t.cursor);
                let column = t.cursor - start;
                let target = if key.code == KeyCode::Up {
                    start.checked_sub(1).map(|end| (line_start(t, end), end))
                } else {
                    let end = line_end(t, t.cursor);
                    (end < t.text.len()).then(|| (end + 1, line_end(t, end + 1)))
                };
                if let Some((from, to)) = target {
                    t.cursor = (from + column).min(to);
                }
                false
            }
            _ => false,
        };
        if done {
            let text: String = t.text.iter().collect();
            let field = self.current_kind().fields[self.field];
            self.values.insert(field.key.into(), json!(text));
            (self.typing, self.dirty) = (None, true);
        }
    }

    fn form_key(&mut self, key: KeyEvent) -> bool {
        let kind = self.current_kind();
        let n = kind.fields.len();
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => self.field = (self.field + 1) % n,
            KeyCode::Char('k') | KeyCode::Up => self.field = (self.field + n - 1) % n,
            KeyCode::Enter | KeyCode::Char(' ') => {
                let field = kind.fields[self.field];
                match field.kind {
                    FieldKind::Bool => {
                        let on = self
                            .values
                            .get(field.key)
                            .and_then(Value::as_bool)
                            .unwrap_or(false);
                        self.values.insert(field.key.into(), json!(!on));
                        self.dirty = true;
                    }
                    FieldKind::Choice(_) | FieldKind::Mode | FieldKind::GroupName => {
                        let options = confedit::options(&self.home, field.kind);
                        if options.is_empty() {
                            return false;
                        }
                        let now = self.text(field.key);
                        let next = options
                            .iter()
                            .position(|o| **o == now)
                            .map_or(0, |i| (i + 1) % options.len());
                        self.values.insert(field.key.into(), json!(options[next]));
                        self.dirty = true;
                    }
                    _ => {
                        let text: Vec<char> = self.text(field.key).chars().collect();
                        let multiline = matches!(
                            field.kind,
                            FieldKind::Long | FieldKind::List | FieldKind::Numbers
                        );
                        // um arquivo abre no começo; um campo, no fim do texto
                        let cursor = if kind.id == "arquivos" { 0 } else { text.len() };
                        self.typing = Some(Typing {
                            text,
                            cursor,
                            multiline,
                        });
                    }
                }
            }
            KeyCode::Char('s') if ctrl || key.modifiers.is_empty() => {
                let result = confedit::save(&self.home, kind.id, &self.id, &self.values);
                if let Some(id) = self.report(result, "salvo") {
                    (self.id, self.dirty) = (id, false);
                    return true;
                }
            }
            KeyCode::Esc | KeyCode::Char('q') => {
                // com mudança sem salvar, o primeiro Esc só avisa
                if self.dirty {
                    self.dirty = false;
                    self.status = Some(("não salvo: s salva, Esc de novo descarta".into(), false));
                } else {
                    (self.level, self.status) = (Level::Items, None);
                    self.refresh();
                }
            }
            _ => {}
        }
        false
    }

    fn items_key(&mut self, key: KeyEvent) -> bool {
        let kind = self.current_kind();
        let n = self.items.len();
        let current = self.items.get(self.item).map(|e| e.id.clone());
        if std::mem::take(&mut self.confirm_delete) {
            if matches!(key.code, KeyCode::Char('y') | KeyCode::Enter)
                && let Some(id) = current
            {
                let result = confedit::delete(&self.home, kind.id, &id);
                let done = self.report(result, "apagado").is_some();
                self.refresh();
                return done;
            }
            self.status = None;
            return false;
        }
        match key.code {
            KeyCode::Char('j') | KeyCode::Down if n > 0 => self.item = (self.item + 1) % n,
            KeyCode::Char('k') | KeyCode::Up if n > 0 => self.item = (self.item + n - 1) % n,
            KeyCode::Enter => {
                if let Some(id) = current {
                    self.edit(id);
                }
            }
            KeyCode::Char('n') if kind.create => self.edit(String::new()),
            KeyCode::Char('d') if kind.create && n > 0 => {
                self.confirm_delete = true;
                self.status = Some((
                    format!("apagar \"{}\"? y confirma", self.items[self.item].label),
                    false,
                ));
            }
            KeyCode::Char(c @ ('J' | 'K')) if kind.ordered => {
                if let Some(id) = current {
                    let delta = if c == 'J' { 1 } else { -1 };
                    let result = confedit::reorder(&self.home, kind.id, &id, delta);
                    if let Some(new) = self.report(result, "ordem salva") {
                        self.item = new.parse().unwrap_or(self.item);
                        self.refresh();
                        return true;
                    }
                }
            }
            KeyCode::Esc | KeyCode::Char('q') => (self.level, self.status) = (Level::Kinds, None),
            _ => {}
        }
        false
    }

    /// `true` = algum arquivo mudou e o hub precisa reler.
    pub fn on_key(&mut self, key: KeyEvent) -> bool {
        if self.typing.is_some() {
            self.type_key(key);
            return false;
        }
        match self.level {
            Level::Kinds => {
                let n = KINDS.len();
                match key.code {
                    KeyCode::Char('j') | KeyCode::Down => self.kind = (self.kind + 1) % n,
                    KeyCode::Char('k') | KeyCode::Up => self.kind = (self.kind + n - 1) % n,
                    KeyCode::Enter | KeyCode::Char('l') => {
                        (self.level, self.item, self.status) = (Level::Items, 0, None);
                        self.refresh();
                    }
                    _ => {}
                }
                false
            }
            Level::Items => self.items_key(key),
            Level::Form => self.form_key(key),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(s: &mut Studio, code: KeyCode) -> bool {
        s.on_key(KeyEvent::new(code, KeyModifiers::NONE))
    }

    #[test]
    fn creates_a_group_by_typing() {
        let home = std::env::temp_dir().join(format!("hub-studio-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join(".config/regolith/configuracoes")).unwrap();
        let mut s = Studio::default();
        s.open(&home);
        press(&mut s, KeyCode::Enter);
        press(&mut s, KeyCode::Char('n'));
        press(&mut s, KeyCode::Enter);
        for c in "Clientes".chars() {
            press(&mut s, KeyCode::Char(c));
        }
        press(&mut s, KeyCode::Enter);
        assert!(press(&mut s, KeyCode::Char('s')), "{:?}", s.status);
        assert_eq!(regolith_core::products::registered(&home), ["Clientes"]);
    }
}
