use super::*;

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

#[test]
fn an_app_that_paints_at_once_never_gets_the_card() {
    let t0 = Instant::now();
    let mut s = Splash::new(t0);
    s.update(t0 + ms(50), true, true);
    s.update(t0 + ms(200), true, true);
    assert!(!s.visible(t0 + ms(50)) && !s.visible(t0 + ms(200)) && !s.visible(t0 + ms(2000)));
}

#[test]
fn a_slow_app_gets_the_card_after_a_short_grace_and_keeps_it_until_it_paints() {
    let t0 = Instant::now();
    let mut s = Splash::new(t0);
    s.update(t0 + ms(60), false, true);
    assert!(!s.visible(t0 + ms(60)), "still within the grace period");
    s.update(t0 + ms(150), false, true);
    assert!(s.visible(t0 + ms(150)));
    s.update(t0 + ms(3000), false, true);
    assert!(s.visible(t0 + ms(3000)));
}

#[test]
fn once_shown_the_card_stays_a_minimum_time_so_it_never_flickers() {
    let t0 = Instant::now();
    let mut s = Splash::new(t0);
    s.update(t0 + ms(150), false, true); // shown at 150
    s.update(t0 + ms(200), true, true); // the app paints right after
    assert!(s.visible(t0 + ms(300)), "too early to take it down");
    assert!(!s.visible(t0 + ms(150) + SPLASH_MIN + ms(1)));
}

#[test]
fn the_card_gives_up_on_an_app_that_never_paints() {
    let t0 = Instant::now();
    let mut s = Splash::new(t0);
    s.update(t0 + ms(150), false, true);
    assert!(s.visible(t0 + SPLASH_MAX - ms(1)));
    assert!(!s.visible(t0 + SPLASH_MAX + SPLASH_MIN + ms(1)));
    assert!(
        !s.watching(t0 + SPLASH_MAX + ms(1)),
        "stops polling the screen"
    );
}

#[test]
fn a_program_that_already_ended_never_gets_the_card() {
    let t0 = Instant::now();
    let mut s = Splash::new(t0);
    s.update(t0 + ms(500), false, false);
    assert!(!s.visible(t0 + ms(500)));
}

#[test]
fn a_real_session_reports_the_card_while_the_program_is_silent_and_drops_it_after_painting() {
    let args = vec![
        "-c".to_string(),
        "sleep 0.5; printf 'pronto'; sleep 3".to_string(),
    ];
    let launch = Launch {
        tool: crate::inspect::Tool::Btop,
        program: "bash".into(),
        args,
        cwd: "/tmp".into(),
        env: Vec::new(),
        label: "t".into(),
        detail: "d".into(),
    };
    let mut s = Session::start(launch, 5, 40);
    let end = Instant::now() + Duration::from_secs(5);
    let mut saw_card = false;
    while Instant::now() < end {
        s.tick(5, 40);
        saw_card |= s.splash_visible();
        if saw_card && !s.splash_visible() {
            break;
        }
        std::thread::sleep(ms(20));
    }
    assert!(
        saw_card,
        "the card should show while the program was silent"
    );
    assert!(
        !s.splash_visible(),
        "and go away once it painted (after the minimum time)"
    );
}

fn silent_launch(tool: crate::inspect::Tool) -> Launch {
    Launch {
        tool,
        program: "bash".into(),
        args: vec!["-c".to_string(), "sleep 5".to_string()],
        cwd: "/tmp".into(),
        env: Vec::new(),
        label: "t".into(),
        detail: "d".into(),
    }
}

#[test]
fn a_theme_change_restarts_programs_that_only_read_colors_on_start() {
    let mut s = Session::start(silent_launch(crate::inspect::Tool::Lazygit), 5, 40);
    s.theme_changed();
    assert!(s.restart_at.is_some());
}

#[test]
fn wtf_recolors_itself_so_a_theme_change_does_not_restart_it() {
    let mut s = Session::start(silent_launch(crate::inspect::Tool::Wtf), 5, 40);
    s.theme_changed();
    assert!(
        s.restart_at.is_none(),
        "restarting wtf throws away its loaded data for nothing"
    );
}
