//! A small embedded terminal: runs a program on a PTY, keeps its screen in a `vt100` parser and
//! paints it into a ratatui buffer. Used to host lazygit / lazydocker inside hub tabs.

use anyhow::Context;
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;

pub struct Term {
    parser: Arc<Mutex<vt100::Parser>>,
    master: Box<dyn MasterPty + Send>,
    /// Shared with the reader thread, which answers terminal queries (see `TerminalQuery`).
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    child: Box<dyn Child + Send + Sync>,
    exited: Arc<AtomicBool>,
    /// Bumped whenever the program produced output, so the UI knows a redraw is worth it.
    generation: Arc<AtomicU64>,
    /// The cursor shape the program asked for (`CSI n SP q`, 0 = the user's default), for the host terminal.
    cursor_style: Arc<AtomicU8>,
    size: (u16, u16),
}

fn lock(parser: &Mutex<vt100::Parser>) -> MutexGuard<'_, vt100::Parser> {
    parser.lock().unwrap_or_else(|e| e.into_inner())
}

impl Term {
    /// Spawns `program args...` in `cwd` on a fresh PTY of `rows` x `cols`.
    pub fn spawn(
        program: &str,
        args: &[String],
        cwd: &Path,
        env: &[(String, String)],
        rows: u16,
        cols: u16,
    ) -> anyhow::Result<Term> {
        let (rows, cols) = (rows.max(2), cols.max(10));
        let pair = native_pty_system()
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| anyhow::anyhow!("{e}"))
            .context("abrindo o pty")?;
        let mut cmd = CommandBuilder::new(program);
        cmd.args(args);
        cmd.cwd(cwd);
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        // which Claude account runs is decided by the launch, never by the env the hub happened to start with
        cmd.env_remove("CLAUDE_CONFIG_DIR");
        for (k, v) in env {
            cmd.env(k, v);
        }
        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| anyhow::anyhow!("{e}"))
            .with_context(|| format!("rodando {program}"))?;
        drop(pair.slave);
        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let writer = Arc::new(Mutex::new(
            pair.master
                .take_writer()
                .map_err(|e| anyhow::anyhow!("{e}"))?,
        ));

        let parser = Arc::new(Mutex::new(vt100::Parser::new(rows, cols, 0)));
        let exited = Arc::new(AtomicBool::new(false));
        let generation = Arc::new(AtomicU64::new(0));
        let cursor_style = Arc::new(AtomicU8::new(0));
        {
            let (parser, exited, generation, writer) = (
                parser.clone(),
                exited.clone(),
                generation.clone(),
                writer.clone(),
            );
            let cursor_style = cursor_style.clone();
            thread::spawn(move || {
                let mut buf = [0u8; 8192];
                let mut hvp = HvpToCup::default();
                let mut query = TerminalQuery::default();
                let mut shape = CursorStyleScan::default();
                while let Ok(n) = reader.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    let chunk = &mut buf[..n];
                    hvp.rewrite(chunk);
                    let queries = query.count(chunk);
                    if let Some(style) = shape.scan(chunk) {
                        cursor_style.store(style, Ordering::Relaxed);
                    }
                    let mut parser = lock(&parser);
                    parser.process(chunk);
                    if queries != Queries::default() {
                        // the program waits for these (wtf stalls 5 s at startup without the cursor position,
                        // spotatui 4 s without the device status and attributes)
                        let (row, col) = parser.screen().cursor_position();
                        let mut report = format!("\x1b[{};{}R", row + 1, col + 1)
                            .repeat(queries.cursor_position);
                        report.push_str(&DEVICE_STATUS_REPLY.repeat(queries.device_status));
                        report.push_str(&DEVICE_ATTRIBUTES_REPLY.repeat(queries.device_attributes));
                        let mut w = writer.lock().unwrap_or_else(|e| e.into_inner());
                        let _ = w.write_all(report.as_bytes());
                        let _ = w.flush();
                    }
                    drop(parser);
                    generation.fetch_add(1, Ordering::Relaxed);
                }
                exited.store(true, Ordering::Relaxed);
                generation.fetch_add(1, Ordering::Relaxed);
            });
        }
        Ok(Term {
            parser,
            master: pair.master,
            writer,
            child,
            exited,
            generation,
            cursor_style,
            size: (rows, cols),
        })
    }

    /// True once the program ended on its own with a success status.
    pub fn exited_ok(&mut self) -> bool {
        self.is_finished() && matches!(self.child.try_wait(), Ok(Some(status)) if status.success())
    }

    pub fn exited(&mut self) -> bool {
        self.exited.load(Ordering::Relaxed) || matches!(self.child.try_wait(), Ok(Some(_)))
    }

    /// True once the program closed its side of the PTY (cheap, usable while drawing).
    pub fn is_finished(&self) -> bool {
        self.exited.load(Ordering::Relaxed)
    }

    /// True once the screen holds something visible; escape sequences alone (mode switches, queries) are not a frame.
    pub fn painted(&self) -> bool {
        lock(&self.parser)
            .screen()
            .contents()
            .chars()
            .any(|c| !c.is_whitespace())
    }

    /// Changes every time the program writes output or exits.
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::Relaxed)
    }

    pub fn resize(&mut self, rows: u16, cols: u16) {
        let (rows, cols) = (rows.max(2), cols.max(10));
        if (rows, cols) == self.size {
            return;
        }
        self.size = (rows, cols);
        let _ = self.master.resize(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        });
        lock(&self.parser).screen_mut().set_size(rows, cols);
    }

    pub fn send_key(&mut self, key: KeyEvent) {
        let app_cursor = lock(&self.parser).screen().application_cursor();
        if let Some(bytes) = encode_key(key, app_cursor) {
            self.send_bytes(&bytes);
        }
    }

    pub fn send_bytes(&mut self, bytes: &[u8]) {
        let mut w = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        let _ = w.write_all(bytes);
        let _ = w.flush();
    }

    pub fn kill(&mut self) {
        let _ = self.child.kill();
    }

    /// The cursor shape the program last asked for, as a DECSCUSR number: 0 default, 1/2 block, 3/4 underline,
    /// 5/6 bar (odd = blinking). vt100 does not track it, so the hub has to pass it on to the real terminal.
    pub fn cursor_style(&self) -> u8 {
        self.cursor_style.load(Ordering::Relaxed)
    }

    /// Cursor position relative to the terminal area, if the program shows one.
    pub fn cursor(&self) -> Option<(u16, u16)> {
        let parser = lock(&self.parser);
        let screen = parser.screen();
        (!screen.hide_cursor()).then(|| {
            let (row, col) = screen.cursor_position();
            (col, row)
        })
    }

    /// Paints the current screen into `area` of `buf`.
    pub fn render(&self, buf: &mut Buffer, area: Rect) {
        let parser = lock(&self.parser);
        let screen = parser.screen();
        for row in 0..area.height {
            for col in 0..area.width {
                let Some(cell) = screen.cell(row, col) else {
                    continue;
                };
                if cell.is_wide_continuation() {
                    continue;
                }
                let text = if cell.has_contents() {
                    cell.contents()
                } else {
                    " "
                };
                buf.set_string(area.x + col, area.y + row, text, cell_style(cell));
            }
        }
    }
}

impl Drop for Term {
    fn drop(&mut self) {
        self.kill();
    }
}

/// vt100 ignores HVP (`CSI r;c f`, what btop positions with); it is the same move as CUP (`CSI r;c H`).
/// Works on the byte stream in place, so sequences split across reads are still caught.
#[derive(Default)]
struct HvpToCup {
    state: CsiState,
}

#[derive(Default, Clone, Copy, PartialEq)]
enum CsiState {
    #[default]
    Ground,
    Esc,
    /// Inside `ESC [`, with only parameter bytes seen so far.
    Csi,
}

impl HvpToCup {
    fn rewrite(&mut self, bytes: &mut [u8]) {
        for b in bytes {
            self.state = match (self.state, *b) {
                (_, 0x1b) => CsiState::Esc,
                (CsiState::Esc, b'[') => CsiState::Csi,
                (CsiState::Csi, 0x30..=0x3f) => CsiState::Csi,
                (CsiState::Csi, b'f') => {
                    *b = b'H';
                    CsiState::Ground
                }
                _ => CsiState::Ground,
            };
        }
    }
}

/// Terminal queries vt100 does not answer, found in the byte stream: `CSI 6 n` (cursor position), `CSI 5 n`
/// (device status) and `CSI c` / `CSI 0 c` (primary device attributes). Image/keyboard capability probes
/// (spotatui) end with the last two, and need both answered: with only one the program stalls even longer.
/// Like `HvpToCup`, it keeps state, so a sequence split across reads is still caught.
#[derive(Default)]
struct TerminalQuery {
    state: QueryState,
}

#[derive(Default, Clone, Copy, PartialEq)]
enum QueryState {
    #[default]
    Ground,
    Esc,
    Csi,
    Six,
    Five,
    Zero,
}

#[derive(Default, Debug, PartialEq)]
struct Queries {
    cursor_position: usize,
    device_status: usize,
    device_attributes: usize,
}

impl TerminalQuery {
    fn count(&mut self, bytes: &[u8]) -> Queries {
        let mut found = Queries::default();
        for &b in bytes {
            self.state = match (self.state, b) {
                (_, 0x1b) => QueryState::Esc,
                (QueryState::Esc, b'[') => QueryState::Csi,
                (QueryState::Csi, b'6') => QueryState::Six,
                (QueryState::Csi, b'5') => QueryState::Five,
                (QueryState::Csi, b'0') => QueryState::Zero,
                (QueryState::Six, b'n') => {
                    found.cursor_position += 1;
                    QueryState::Ground
                }
                (QueryState::Five, b'n') => {
                    found.device_status += 1;
                    QueryState::Ground
                }
                (QueryState::Csi | QueryState::Zero, b'c') => {
                    found.device_attributes += 1;
                    QueryState::Ground
                }
                _ => QueryState::Ground,
            };
        }
        found
    }
}

/// Finds cursor shape requests (DECSCUSR, `CSI n SP q`, what nvim sends when it changes mode) in the byte stream,
/// which vt100 ignores. Keeps state like the scanners above, so a request split across reads is still caught.
#[derive(Default)]
struct CursorStyleScan {
    state: StyleState,
    value: u16,
}

#[derive(Default, Clone, Copy, PartialEq)]
enum StyleState {
    #[default]
    Ground,
    Esc,
    /// Inside `ESC [`, with only digits so far (`value`).
    Csi,
    /// The space before the final `q`.
    Space,
}

impl CursorStyleScan {
    /// The last shape requested in `bytes`, if any.
    fn scan(&mut self, bytes: &[u8]) -> Option<u8> {
        let mut found = None;
        for &b in bytes {
            self.state = match (self.state, b) {
                (_, 0x1b) => {
                    self.value = 0;
                    StyleState::Esc
                }
                (StyleState::Esc, b'[') => StyleState::Csi,
                (StyleState::Csi, b'0'..=b'9') => {
                    self.value = self
                        .value
                        .saturating_mul(10)
                        .saturating_add(u16::from(b - b'0'));
                    StyleState::Csi
                }
                (StyleState::Csi, b' ') => StyleState::Space,
                (StyleState::Space, b'q') => {
                    if self.value <= 6 {
                        found = Some(self.value as u8);
                    }
                    StyleState::Ground
                }
                _ => StyleState::Ground,
            };
        }
        found
    }
}

/// What the PTY answers to `CSI 5 n`: terminal OK.
const DEVICE_STATUS_REPLY: &str = "\x1b[0n";

/// What the PTY answers to `CSI c`: a plain VT100 with advanced video. No sixel or kitty graphics claimed,
/// so programs that probe for them settle on half-blocks (all vt100 can draw) instead of waiting out a timeout.
const DEVICE_ATTRIBUTES_REPLY: &str = "\x1b[?1;2c";

fn color(c: vt100::Color) -> Color {
    match c {
        vt100::Color::Default => Color::Reset,
        vt100::Color::Idx(i) => Color::Indexed(i),
        vt100::Color::Rgb(r, g, b) => Color::Rgb(r, g, b),
    }
}

fn cell_style(cell: &vt100::Cell) -> Style {
    let mut style = Style::default()
        .fg(color(cell.fgcolor()))
        .bg(color(cell.bgcolor()));
    for (on, m) in [
        (cell.bold(), Modifier::BOLD),
        (cell.italic(), Modifier::ITALIC),
        (cell.underline(), Modifier::UNDERLINED),
        (cell.inverse(), Modifier::REVERSED),
    ] {
        if on {
            style = style.add_modifier(m);
        }
    }
    style
}

/// xterm modifier parameter: 1 + shift(1) + alt(2) + ctrl(4); `None` when no modifier is held.
fn modifier_param(m: KeyModifiers) -> Option<u8> {
    let bits = (m.contains(KeyModifiers::SHIFT) as u8)
        | ((m.contains(KeyModifiers::ALT) as u8) << 1)
        | ((m.contains(KeyModifiers::CONTROL) as u8) << 2);
    (bits != 0).then_some(1 + bits)
}

/// Bytes a terminal would send for `key`; `None` for keys with no encoding.
pub fn encode_key(key: KeyEvent, app_cursor: bool) -> Option<Vec<u8>> {
    let m = key.modifiers;
    let csi = |final_byte: char, tilde: Option<u8>| -> Vec<u8> {
        match (tilde, modifier_param(m)) {
            (Some(n), Some(p)) => format!("\x1b[{n};{p}~").into_bytes(),
            (Some(n), None) => format!("\x1b[{n}~").into_bytes(),
            (None, Some(p)) => format!("\x1b[1;{p}{final_byte}").into_bytes(),
            (None, None) if app_cursor => format!("\x1bO{final_byte}").into_bytes(),
            (None, None) => format!("\x1b[{final_byte}").into_bytes(),
        }
    };
    Some(match key.code {
        KeyCode::Char(c) if m.contains(KeyModifiers::CONTROL) => {
            let byte = match c {
                'a'..='z' => c as u8 - b'a' + 1,
                'A'..='Z' => c as u8 - b'A' + 1,
                ' ' | '@' | '2' => 0,
                // legacy terminals report Ctrl+\ ] ^ _ as Ctrl+4..7 (and Ctrl+8 as DEL)
                '4' => 0x1c,
                '5' => 0x1d,
                '6' => 0x1e,
                '7' => 0x1f,
                '8' => 0x7f,
                '[' => 0x1b,
                '\\' => 0x1c,
                ']' => 0x1d,
                '^' => 0x1e,
                '_' => 0x1f,
                _ => return None,
            };
            if m.contains(KeyModifiers::ALT) {
                vec![0x1b, byte]
            } else {
                vec![byte]
            }
        }
        KeyCode::Char(c) => {
            let mut out = Vec::new();
            if m.contains(KeyModifiers::ALT) {
                out.push(0x1b);
            }
            out.extend_from_slice(c.to_string().as_bytes());
            out
        }
        KeyCode::Enter => b"\r".to_vec(),
        KeyCode::Tab => b"\t".to_vec(),
        KeyCode::BackTab => b"\x1b[Z".to_vec(),
        KeyCode::Backspace => {
            if m.contains(KeyModifiers::ALT) {
                vec![0x1b, 0x7f]
            } else {
                vec![0x7f]
            }
        }
        KeyCode::Esc => vec![0x1b],
        KeyCode::Up => csi('A', None),
        KeyCode::Down => csi('B', None),
        KeyCode::Right => csi('C', None),
        KeyCode::Left => csi('D', None),
        KeyCode::Home => csi('H', None),
        KeyCode::End => csi('F', None),
        KeyCode::Insert => csi('~', Some(2)),
        KeyCode::Delete => csi('~', Some(3)),
        KeyCode::PageUp => csi('~', Some(5)),
        KeyCode::PageDown => csi('~', Some(6)),
        KeyCode::F(n @ 1..=4) => {
            let letter = ['P', 'Q', 'R', 'S'][n as usize - 1];
            match modifier_param(m) {
                Some(p) => format!("\x1b[1;{p}{letter}").into_bytes(),
                None => format!("\x1bO{letter}").into_bytes(),
            }
        }
        KeyCode::F(n @ 5..=12) => csi('~', Some([15, 17, 18, 19, 20, 21, 23, 24][n as usize - 5])),
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
