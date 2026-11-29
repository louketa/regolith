//! Real pixels in the terminal: a card can hand the hub an RGB image instead of text cells. The hub paints it over the
//! card after each frame with the iTerm2 inline-image protocol (WezTerm and iTerm2 speak it), wrapped for tmux
//! passthrough when the hub runs inside tmux. On WSL the bytes cross ConPTY, which freezes WezTerm with the inline
//! picture and swallows the kitty sequences (APC), so there the picture is off and the caller keeps its text version;
//! `HUB_GFX=iterm` (light inline picture) and `HUB_GFX=kitty` (file mode, blank for now) force it back for tests.
//! Everywhere else (`enabled()` is false) the caller keeps its text version too.
//!
//! No dependency: the PNG is written here (Sub filter + run-length deflate with the fixed Huffman code, which is all a
//! flat-shaded picture needs).

use ratatui::layout::Rect;
use std::io::Write;
use std::sync::{Arc, Mutex, OnceLock};

/// How the picture reaches the terminal.
#[derive(Clone, PartialEq)]
enum Mode {
    Off,
    /// iTerm2 inline image: the PNG travels in the escape sequence.
    Inline,
    /// kitty graphics by file path (WSL): only the path travels; `String` is the Windows view of the WSL root
    /// (`\\wsl.localhost\Arch`).
    KittyFile(String),
}

/// `HUB_GFX=off` turns it off, `HUB_GFX=iterm` forces the inline image, `HUB_GFX=kitty` asks for the file mode (WSL,
/// does not work through ConPTY); otherwise it is on for WezTerm (also behind tmux) as the inline image, except on
/// WSL, where it stays off and the text room is drawn.
fn detect() -> Mode {
    if cfg!(test) {
        return Mode::Off;
    }
    match std::env::var("HUB_GFX").as_deref().map(str::trim) {
        Ok("off" | "0" | "no") => return Mode::Off,
        Ok("iterm" | "on" | "1") => return Mode::Inline,
        Ok("kitty" | "file") => return wsl_root().map_or(Mode::Inline, Mode::KittyFile),
        _ => {}
    }
    // WSL: both pictures cross ConPTY and neither is usable (freeze / blank), so the text room is the default
    if is_wsl() || !wezterm_terminal() {
        return Mode::Off;
    }
    Mode::Inline
}

fn wezterm_terminal() -> bool {
    let wez = |v: &str| v.to_lowercase().contains("wezterm");
    if std::env::var("TERM_PROGRAM").is_ok_and(|v| wez(&v))
        || std::env::var_os("WEZTERM_EXECUTABLE").is_some()
    {
        return true;
    }
    // the hub inside tmux: ask tmux which terminal the client is
    std::env::var_os("TMUX").is_some()
        && std::process::Command::new("tmux")
            .args([
                "display-message",
                "-p",
                "#{client_termtype} #{client_termname}",
            ])
            .output()
            .is_ok_and(|o| wez(&String::from_utf8_lossy(&o.stdout)))
}

/// The WSL root as Windows sees it (`\\wsl.localhost\Arch`), `None` when `wslpath` is not there.
fn wsl_root() -> Option<String> {
    let out = std::process::Command::new("wslpath")
        .args(["-w", "/"])
        .output()
        .ok()?;
    let root = String::from_utf8_lossy(&out.stdout)
        .trim()
        .trim_end_matches('\\')
        .to_string();
    (out.status.success() && root.starts_with("\\\\")).then_some(root)
}

fn mode() -> &'static Mode {
    static M: OnceLock<Mode> = OnceLock::new();
    M.get_or_init(detect)
}

/// Light image mode: a cheaper picture for the inline image on WSL, where every byte goes through ConPTY and the
/// full-density room (about 1 MB/s of escape sequences) can freeze the whole window. The file mode and native Linux
/// keep the full picture. `HUB_GFX_LITE=1|0` forces it either way.
pub fn lite() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        if cfg!(test) {
            return false;
        }
        match std::env::var("HUB_GFX_LITE").as_deref().map(str::trim) {
            Ok("1" | "on" | "yes") => return true,
            Ok("0" | "off" | "no") => return false,
            _ => {}
        }
        is_wsl() && *mode() == Mode::Inline
    })
}

/// Same rule as `scripts/platform.sh`, including `HUB_FORCE_NATIVE=1` to behave as native Linux.
fn is_wsl() -> bool {
    if std::env::var_os("HUB_FORCE_NATIVE").is_some_and(|v| !v.is_empty()) {
        return false;
    }
    std::env::var_os("WSL_DISTRO_NAME").is_some()
        || std::fs::read_to_string("/proc/sys/kernel/osrelease")
            .is_ok_and(|v| v.to_lowercase().contains("microsoft"))
}

/// Milliseconds between two pictures (the room's animation step); slower in the light mode.
pub fn frame_ms() -> u64 {
    if lite() { 400 } else { 180 }
}

/// Pixels of one text cell (wide, tall) as the terminal reports them, `None` when it does not.
pub fn cell_px() -> Option<(usize, usize)> {
    let w = ratatui::crossterm::terminal::window_size().ok()?;
    if w.columns == 0 || w.rows == 0 || w.width == 0 || w.height == 0 {
        return None;
    }
    Some((
        usize::from(w.width / w.columns),
        usize::from(w.height / w.rows),
    ))
}

/// Pixels per cell the picture is drawn at when the terminal does not report them (inside tmux / ConPTY it reports
/// zero). `HUB_CELL_PX=WxH` sets it by hand. In the file mode no bytes cross the pipe, so the default is dense (the
/// terminal scales it down, which stays sharp); otherwise it is the small fixed size.
pub fn fallback_cell_px() -> (usize, usize) {
    let by_hand = std::env::var("HUB_CELL_PX").ok().and_then(|v| {
        let (w, h) = v.trim().split_once('x')?;
        Some((w.parse().ok()?, h.parse().ok()?))
    });
    by_hand.unwrap_or(if matches!(mode(), Mode::KittyFile(_)) {
        (14, 28)
    } else {
        (8, 16)
    })
}

pub fn enabled() -> bool {
    *mode() != Mode::Off
}

/// Whether an image is on screen right now (the hub redraws faster to animate it).
pub fn active() -> bool {
    enabled() && STATE.lock().is_ok_and(|s| !s.shown.is_empty())
}

struct Img {
    rect: Rect,
    png: Arc<Vec<u8>>,
    /// Send it again (a new frame); false = the picture on screen is still the right one.
    fresh: bool,
}

#[derive(Default)]
struct State {
    pending: Vec<Img>,
    shown: Vec<Rect>,
}

static STATE: Mutex<State> = Mutex::new(State {
    pending: Vec::new(),
    shown: Vec::new(),
});

/// Offset of the hub's tmux pane on the outer screen (the image protocol positions in screen cells).
fn pane_origin() -> (u16, u16) {
    static O: OnceLock<(u16, u16)> = OnceLock::new();
    *O.get_or_init(|| {
        if std::env::var_os("TMUX").is_none() {
            return (0, 0);
        }
        let out = std::process::Command::new("tmux")
            .args([
                "display-message",
                "-p",
                "-t",
                &std::env::var("TMUX_PANE").unwrap_or_default(),
                "#{pane_left} #{pane_top}",
            ])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default();
        let mut it = out.split_whitespace().filter_map(|s| s.parse().ok());
        (it.next().unwrap_or(0), it.next().unwrap_or(0))
    })
}

/// Asks for `png` to be painted over `rect` after this frame.
pub fn put(rect: Rect, png: Arc<Vec<u8>>, fresh: bool) {
    if let Ok(mut s) = STATE.lock() {
        s.pending.push(Img { rect, png, fresh });
    }
}

fn b64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Wraps an escape sequence for tmux passthrough (every ESC doubled) when the hub runs inside tmux.
fn wrap(seq: &str) -> String {
    if std::env::var_os("TMUX").is_some() {
        format!("\x1bPtmux;{}\x1b\\", seq.replace('\x1b', "\x1b\x1b"))
    } else {
        seq.to_string()
    }
}

fn place(img: &Img) -> String {
    let (ox, oy) = pane_origin();
    let r = img.rect;
    let at = format!("\x1b7\x1b[{};{}H", oy + r.y + 1, ox + r.x + 1);
    let seq = match mode() {
        Mode::KittyFile(root) => {
            let Some(path) = write_frame(root, &img.png) else {
                return String::new();
            };
            // q=2: no answer from the terminal (it would land in our stdin); C=1: the cursor stays put
            format!(
                "{at}\x1b_Ga=T,f=100,t=f,c={},r={},q=2,C=1;{}\x1b\\\x1b8",
                r.width,
                r.height,
                b64(path.as_bytes())
            )
        }
        _ => format!(
            "{at}\x1b]1337;File=name={};size={};width={};height={};preserveAspectRatio=0;inline=1:{}\x07\x1b8",
            b64(b"room.png"),
            img.png.len(),
            r.width,
            r.height,
            b64(&img.png)
        ),
    };
    wrap(&seq)
}

/// Writes the picture where WezTerm (on Windows) can read it and returns the Windows path. The name rotates over a few
/// slots, so a frame is never overwritten while the terminal may still be reading it.
fn write_frame(root: &str, png: &[u8]) -> Option<String> {
    static SLOT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    static DIR: OnceLock<Option<std::path::PathBuf>> = OnceLock::new();
    let dir = DIR
        .get_or_init(|| {
            let d = std::env::temp_dir().join("regolith-gfx");
            std::fs::create_dir_all(&d).ok()?;
            // frames left by hubs that are gone: nothing is older than an hour in a running one
            for e in std::fs::read_dir(&d).ok()?.flatten() {
                let old = e
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.elapsed().ok())
                    .is_some_and(|age| age.as_secs() > 3600);
                if old {
                    let _ = std::fs::remove_file(e.path());
                }
            }
            Some(d)
        })
        .as_ref()?;
    let n = SLOT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 4;
    let file = dir.join(format!("{}-{n}.png", std::process::id()));
    std::fs::write(&file, png).ok()?;
    Some(format!(
        "{root}{}",
        file.to_string_lossy().replace('/', "\\")
    ))
}

/// Paints what was queued since the last call and clears what is no longer wanted. Returns `true` when something was
/// cleared: the caller must repaint the whole screen (`Terminal::clear`), because the cells under it changed behind
/// ratatui's back.
pub fn flush(out: &mut impl Write) -> std::io::Result<bool> {
    let Ok(mut s) = STATE.lock() else {
        return Ok(false);
    };
    let pending = std::mem::take(&mut s.pending);
    let mut cleared = false;
    let old = std::mem::take(&mut s.shown);
    for r in &old {
        if !pending.iter().any(|p| p.rect == *r) {
            cleared = true;
            let (ox, oy) = pane_origin();
            let mut seq = String::from("\x1b7");
            for y in 0..r.height {
                seq += &format!(
                    "\x1b[{};{}H{}",
                    oy + r.y + y + 1,
                    ox + r.x + 1,
                    " ".repeat(usize::from(r.width))
                );
            }
            seq += "\x1b8";
            out.write_all(seq.as_bytes())?;
        }
    }
    for img in &pending {
        if img.fresh || !old.contains(&img.rect) {
            out.write_all(place(img).as_bytes())?;
        }
        s.shown.push(img.rect);
    }
    out.flush()?;
    Ok(cleared)
}

// ---------- PNG ----------

fn crc32(data: &[u8]) -> u32 {
    static T: OnceLock<[u32; 256]> = OnceLock::new();
    let t = T.get_or_init(|| {
        let mut t = [0u32; 256];
        for (i, e) in t.iter_mut().enumerate() {
            let mut c = i as u32;
            for _ in 0..8 {
                c = if c & 1 == 1 {
                    0xEDB8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
            }
            *e = c;
        }
        t
    });
    !data.iter().fold(!0u32, |c, &b| {
        t[((c ^ u32::from(b)) & 255) as usize] ^ (c >> 8)
    })
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    // 5552 bytes is the most that cannot overflow `u32` before the modulo
    for chunk in data.chunks(5552) {
        for &d in chunk {
            a += u32::from(d);
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    (b << 16) | a
}

struct Bits {
    out: Vec<u8>,
    acc: u32,
    n: u32,
}

impl Bits {
    /// `len` bits of `v`, least significant first (how deflate packs everything but Huffman codes).
    fn put(&mut self, v: u32, len: u32) {
        self.acc |= v << self.n;
        self.n += len;
        while self.n >= 8 {
            self.out.push(self.acc as u8);
            self.acc >>= 8;
            self.n -= 8;
        }
    }

    /// A Huffman code: most significant bit first.
    fn code(&mut self, v: u32, len: u32) {
        let rev = v.reverse_bits() >> (32 - len);
        self.put(rev, len);
    }

    fn literal(&mut self, b: u8) {
        if b < 144 {
            self.code(0x30 + u32::from(b), 8);
        } else {
            self.code(0x190 + u32::from(b) - 144, 9);
        }
    }

    fn symbol(&mut self, s: u32) {
        if s < 280 {
            self.code(s - 256, 7);
        } else {
            self.code(0xC0 + s - 280, 8);
        }
    }

    /// A match of `len` bytes (3..=258) at distance 1.
    fn run(&mut self, len: usize) {
        const BASE: [u32; 29] = [
            3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99,
            115, 131, 163, 195, 227, 258,
        ];
        const EXTRA: [u32; 29] = [
            0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
        ];
        let l = len as u32;
        let i = BASE.iter().rposition(|&b| b <= l).unwrap_or(0);
        self.symbol(257 + i as u32);
        self.put(l - BASE[i], EXTRA[i]);
        self.code(0, 5); // distance code 0 = 1
    }
}

/// Deflate with one fixed-Huffman block; only runs of one byte are matched (flat areas after the Sub filter).
fn deflate(data: &[u8]) -> Vec<u8> {
    let mut b = Bits {
        out: Vec::with_capacity(data.len() / 8 + 16),
        acc: 0,
        n: 0,
    };
    b.put(1, 1); // final block
    b.put(1, 2); // fixed Huffman
    let mut i = 0;
    while i < data.len() {
        let v = data[i];
        let mut run = 1;
        while i + run < data.len() && data[i + run] == v {
            run += 1;
        }
        b.literal(v);
        let mut rest = run - 1;
        i += run;
        while rest >= 3 {
            let take = rest.min(258);
            b.run(take);
            rest -= take;
        }
        for _ in 0..rest {
            b.literal(v);
        }
    }
    b.symbol(256);
    if b.n > 0 {
        b.out.push(b.acc as u8);
    }
    b.out
}

/// An RGB image (`w` x `h`, 3 bytes per pixel) as a PNG.
pub fn png(w: usize, h: usize, rgb: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity((w * 3 + 1) * h);
    for y in 0..h {
        raw.push(1); // Sub: each byte minus the same channel of the pixel on its left
        let row = &rgb[y * w * 3..(y + 1) * w * 3];
        for (x, &v) in row.iter().enumerate() {
            raw.push(if x >= 3 {
                v.wrapping_sub(row[x - 3])
            } else {
                v
            });
        }
    }
    let mut z = vec![0x78, 0x01];
    z.extend(deflate(&raw));
    z.extend(adler32(&raw).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |tag: &[u8; 4], body: &[u8]| {
        out.extend((body.len() as u32).to_be_bytes());
        let mut c = tag.to_vec();
        c.extend(body);
        out.extend(&c);
        out.extend(crc32(&c).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend((w as u32).to_be_bytes());
    ihdr.extend((h as u32).to_be_bytes());
    ihdr.extend([8, 2, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_for_wezterm_on_windows_is_a_file_under_the_wsl_root() {
        let path = write_frame("\\\\wsl.localhost\\Arch", b"png").unwrap();
        assert!(path.starts_with("\\\\wsl.localhost\\Arch\\"), "{path}");
        assert!(path.ends_with(".png") && !path.contains('/'), "{path}");
        let local = path
            .trim_start_matches("\\\\wsl.localhost\\Arch")
            .replace('\\', "/");
        assert_eq!(std::fs::read(local).unwrap(), b"png");
    }

    #[test]
    fn base64_matches_the_standard_examples() {
        assert_eq!(b64(b""), "");
        assert_eq!(b64(b"f"), "Zg==");
        assert_eq!(b64(b"fo"), "Zm8=");
        assert_eq!(b64(b"foo"), "Zm9v");
        assert_eq!(b64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn adler_without_a_modulo_per_byte_matches_the_plain_formula_on_long_input() {
        let data: Vec<u8> = (0..70_000u32).map(|i| (i * 7 + i / 13) as u8).collect();
        let (mut a, mut b) = (1u32, 0u32);
        for &d in &data {
            a = (a + u32::from(d)) % 65521;
            b = (b + a) % 65521;
        }
        assert_eq!(adler32(&data), (b << 16) | a);
    }

    #[test]
    fn crc_and_adler_match_known_values() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    }

    #[test]
    fn a_flat_picture_compresses_to_a_small_png_with_a_valid_header() {
        let img = vec![40u8; 300 * 100 * 3];
        let p = png(300, 100, &img);
        assert_eq!(&p[..8], b"\x89PNG\r\n\x1a\n");
        assert!(p.len() < 2000, "{}", p.len());
        assert_eq!(&p[p.len() - 8..p.len() - 4], b"IEND");
    }

    /// Decodes our own deflate by hand (fixed Huffman, literals and distance-1 runs) and checks the filtered rows.
    #[test]
    fn the_deflate_stream_round_trips() {
        let data: Vec<u8> = (0..5000u32)
            .map(|i| {
                if i % 700 < 500 {
                    7
                } else {
                    (i * 31 % 251) as u8
                }
            })
            .collect();
        let z = deflate(&data);
        // bit reader
        let mut pos = 0usize;
        let mut bit = || {
            let v = (z[pos / 8] >> (pos % 8)) & 1;
            pos += 1;
            u32::from(v)
        };
        assert_eq!((bit(), bit() | bit() << 1), (1, 1));
        let mut out: Vec<u8> = Vec::new();
        const BASE: [usize; 29] = [
            3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99,
            115, 131, 163, 195, 227, 258,
        ];
        const EXTRA: [u32; 29] = [
            0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
        ];
        loop {
            let mut v = 0u32;
            for _ in 0..7 {
                v = v << 1 | bit();
            }
            let sym = if v <= 0b0010111 {
                256 + v
            } else {
                v = v << 1 | bit();
                if (0x30..=0xBF).contains(&v) {
                    v - 0x30
                } else if (0xC0..=0xC7).contains(&v) {
                    280 + v - 0xC0
                } else {
                    v = v << 1 | bit();
                    144 + v - 0x190
                }
            };
            match sym {
                256 => break,
                0..=255 => out.push(sym as u8),
                s => {
                    let i = (s - 257) as usize;
                    let mut extra = 0usize;
                    for k in 0..EXTRA[i] {
                        extra |= (bit() as usize) << k;
                    }
                    for _ in 0..5 {
                        assert_eq!(bit(), 0);
                    }
                    let last = *out.last().unwrap();
                    out.extend(std::iter::repeat_n(last, BASE[i] + extra));
                }
            }
        }
        assert_eq!(out, data);
    }
}
