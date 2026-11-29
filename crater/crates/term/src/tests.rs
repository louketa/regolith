use super::*;
use ratatui::crossterm::event::KeyEvent;
use std::time::{Duration, Instant};

fn key(code: KeyCode, m: KeyModifiers) -> KeyEvent {
    KeyEvent::new(code, m)
}

fn enc(code: KeyCode, m: KeyModifiers) -> Vec<u8> {
    encode_key(key(code, m), false).unwrap()
}

#[test]
fn plain_and_control_chars() {
    assert_eq!(enc(KeyCode::Char('a'), KeyModifiers::NONE), b"a");
    assert_eq!(enc(KeyCode::Char('é'), KeyModifiers::NONE), "é".as_bytes());
    assert_eq!(enc(KeyCode::Char('c'), KeyModifiers::CONTROL), [3]);
    assert_eq!(enc(KeyCode::Char('\\'), KeyModifiers::CONTROL), [0x1c]);
    assert_eq!(enc(KeyCode::Char('x'), KeyModifiers::ALT), [0x1b, b'x']);
    assert_eq!(enc(KeyCode::Enter, KeyModifiers::NONE), b"\r");
    assert_eq!(enc(KeyCode::Backspace, KeyModifiers::NONE), [0x7f]);
}

#[test]
fn cursor_keys_follow_application_mode_and_modifiers() {
    assert_eq!(enc(KeyCode::Up, KeyModifiers::NONE), b"\x1b[A");
    assert_eq!(
        encode_key(key(KeyCode::Up, KeyModifiers::NONE), true).unwrap(),
        b"\x1bOA"
    );
    assert_eq!(enc(KeyCode::Right, KeyModifiers::CONTROL), b"\x1b[1;5C");
    assert_eq!(
        enc(KeyCode::Left, KeyModifiers::SHIFT | KeyModifiers::ALT),
        b"\x1b[1;4D"
    );
}

#[test]
fn navigation_and_function_keys() {
    assert_eq!(enc(KeyCode::PageDown, KeyModifiers::NONE), b"\x1b[6~");
    assert_eq!(enc(KeyCode::Delete, KeyModifiers::CONTROL), b"\x1b[3;5~");
    assert_eq!(enc(KeyCode::F(1), KeyModifiers::NONE), b"\x1bOP");
    assert_eq!(enc(KeyCode::F(5), KeyModifiers::NONE), b"\x1b[15~");
    assert_eq!(enc(KeyCode::F(12), KeyModifiers::NONE), b"\x1b[24~");
    assert!(encode_key(key(KeyCode::Null, KeyModifiers::NONE), false).is_none());
}

fn screen_text(term: &Term, area: Rect) -> String {
    let mut buf = Buffer::empty(area);
    term.render(&mut buf, area);
    (0..area.height)
        .map(|y| {
            (0..area.width)
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn wait_for(term: &Term, area: Rect, needle: &str) -> String {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        let text = screen_text(term, area);
        if text.contains(needle) || Instant::now() > end {
            return text;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn runs_a_program_and_paints_its_output_with_colors() {
    let area = Rect::new(0, 0, 40, 5);
    let args = vec![
        "-c".to_string(),
        "printf 'ola \\033[31mvermelho\\033[0m mundo'; sleep 1".to_string(),
    ];
    let term = Term::spawn("bash", &args, Path::new("/tmp"), &[], 5, 40).unwrap();
    let text = wait_for(&term, area, "mundo");
    assert!(text.contains("ola vermelho mundo"), "{text}");
    let mut buf = Buffer::empty(area);
    term.render(&mut buf, area);
    assert_eq!(buf[(4, 0)].fg, Color::Indexed(1), "'v' should be red");
    assert_eq!(buf[(0, 0)].fg, Color::Reset);
}

#[test]
fn keys_reach_the_program_and_resize_updates_the_screen() {
    let area = Rect::new(0, 0, 40, 5);
    // `cat` echoes what it receives; stty size reports the pty geometry
    let mut term = Term::spawn(
        "bash",
        &[
            "-c".into(),
            "read -r line; echo \"got:$line\"; sleep 1; stty size; sleep 1".into(),
        ],
        Path::new("/tmp"),
        &[],
        5,
        40,
    )
    .unwrap();
    for c in "abc".chars() {
        term.send_key(key(KeyCode::Char(c), KeyModifiers::NONE));
    }
    term.send_key(key(KeyCode::Enter, KeyModifiers::NONE));
    assert!(wait_for(&term, area, "got:abc").contains("got:abc"));
    term.resize(7, 30);
    let text = wait_for(&term, Rect::new(0, 0, 30, 7), "7 30");
    assert!(text.contains("7 30"), "{text}");
}

#[test]
fn reports_exit() {
    let mut term = Term::spawn(
        "bash",
        &["-c".into(), "exit 0".into()],
        Path::new("/tmp"),
        &[],
        3,
        20,
    )
    .unwrap();
    let end = Instant::now() + Duration::from_secs(5);
    while !term.exited() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(term.exited());
}

#[test]
fn hvp_becomes_cup_even_across_reads() {
    let mut f = super::HvpToCup::default();
    let mut a = *b"\x1b[3;";
    let mut b = *b"4fx\x1b[0m1f";
    f.rewrite(&mut a);
    f.rewrite(&mut b);
    assert_eq!((&a, &b), (b"\x1b[3;", b"4Hx\x1b[0m1f"));
}

#[test]
fn terminal_queries_are_counted_even_when_split_across_reads() {
    let mut q = TerminalQuery::default();
    let found = |cursor_position, device_attributes| Queries {
        cursor_position,
        device_status: 0,
        device_attributes,
    };
    assert_eq!(q.count(b"abc\x1b[6nxyz\x1b[6n"), found(2, 0));
    assert_eq!(q.count(b"\x1b[6"), found(0, 0));
    assert_eq!(q.count(b"n"), found(1, 0));
    assert_eq!(q.count(b"\x1b[c\x1b[0c"), found(0, 2));
    assert_eq!(q.count(b"\x1b["), found(0, 0));
    assert_eq!(q.count(b"c"), found(0, 1));
    // other reports (or other sequences ending in n or c) are not these queries
    assert_eq!(
        q.count(b"\x1b[5n\x1b[5n"),
        Queries {
            cursor_position: 0,
            device_status: 2,
            device_attributes: 0
        }
    );
    assert_eq!(
        q.count(b"\x1b[16n\x1b[6;1n\x1b[?6n\x1b[?5n\x1b[15n\x1b[?1;2c\x1b[>c\x1b[1c\x1b[0;1c"),
        found(0, 0)
    );
}

#[test]
fn answers_a_cursor_position_query_instead_of_leaving_the_program_waiting() {
    let area = Rect::new(0, 0, 40, 5);
    // wtf asks `CSI 6 n` at startup and sits on a 5 s timeout when nobody replies
    let script = r#"printf 'abc\033[6n'; IFS= read -rs -d R reply; printf '\nGOT %s' "${reply//$'\033'/ESC}"; sleep 1"#;
    let term = Term::spawn(
        "bash",
        &["-c".to_string(), script.to_string()],
        Path::new("/tmp"),
        &[],
        5,
        40,
    )
    .unwrap();
    let text = wait_for(&term, area, "GOT ESC[1;4");
    assert!(text.contains("GOT ESC[1;4"), "{text}");
}

#[test]
fn painted_only_once_something_visible_is_drawn() {
    let area = Rect::new(0, 0, 40, 5);
    // only mode switches at first (what a full-screen app does before its first frame), text after a pause
    let script = "printf '\\033[?25l\\033[?1049h'; sleep 0.8; printf 'hi'; sleep 2";
    let term = Term::spawn(
        "bash",
        &["-c".to_string(), script.to_string()],
        Path::new("/tmp"),
        &[],
        5,
        40,
    )
    .unwrap();
    std::thread::sleep(Duration::from_millis(250));
    assert!(!term.painted(), "escape sequences alone are not a frame");
    assert!(wait_for(&term, area, "hi").contains("hi"));
    assert!(term.painted());
}

#[test]
fn answers_device_status_and_attributes_queries_instead_of_leaving_the_program_waiting() {
    let area = Rect::new(0, 0, 40, 5);
    // capability probes (spotatui) send `CSI 5 n` and `CSI c` and wait for both
    let script = r#"printf 'abc\033[5n'; IFS= read -rs -d n status; printf '\033[c'; IFS= read -rs -d c reply; printf '\nGOT %s|%s' "${status//$'\033'/ESC}" "${reply//$'\033'/ESC}"; sleep 1"#;
    let term = Term::spawn(
        "bash",
        &["-c".to_string(), script.to_string()],
        Path::new("/tmp"),
        &[],
        5,
        40,
    )
    .unwrap();
    let text = wait_for(&term, area, "GOT ESC[0|ESC[?1;2");
    assert!(text.contains("GOT ESC[0|ESC[?1;2"), "{text}");
}

#[test]
fn cursor_style_requests_are_found_even_split_across_reads() {
    let mut scan = CursorStyleScan::default();
    assert_eq!(scan.scan(b"abc\x1b[6 qdef"), Some(6));
    assert_eq!(scan.scan(b"\x1b[5"), None);
    assert_eq!(
        scan.scan(b" q"),
        Some(5),
        "the request was split in two reads"
    );
    assert_eq!(
        scan.scan(b"\x1b[ q"),
        Some(0),
        "no parameter means the default shape"
    );
    assert_eq!(scan.scan(b"\x1b[2 q\x1b[6 q"), Some(6), "the last one wins");
    // not DECSCUSR: no space, a private marker, two parameters, a shape that does not exist, another final byte
    for other in [
        &b"\x1b[6q"[..],
        b"\x1b[?6 q",
        b"\x1b[1;2 q",
        b"\x1b[9 q",
        b"\x1b[6 p",
    ] {
        assert_eq!(scan.scan(other), None, "{other:?}");
    }
}

#[test]
fn a_program_choosing_its_cursor_shape_reaches_the_term() {
    // what nvim sends when it enters insert mode (steady bar)
    let args = ["-c".to_string(), "printf '\\033[6 q'; sleep 2".to_string()];
    let t = Term::spawn("sh", &args, std::path::Path::new("/tmp"), &[], 5, 20).unwrap();
    assert_eq!(
        t.cursor_style(),
        0,
        "the default shape until the program asks for another"
    );
    let end = Instant::now() + Duration::from_secs(3);
    while t.cursor_style() != 6 && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(t.cursor_style(), 6);
}
