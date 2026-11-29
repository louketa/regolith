use super::*;

fn press(tab: &mut CalcTab, code: KeyCode) -> Out {
    tab.on_key(KeyEvent::from(code))
}

fn ctrl(tab: &mut CalcTab, c: char) -> Out {
    tab.on_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL))
}

fn type_str(tab: &mut CalcTab, text: &str) {
    for c in text.chars() {
        press(tab, KeyCode::Char(c));
    }
}

fn run(tab: &mut CalcTab, line: &str) {
    type_str(tab, line);
    press(tab, KeyCode::Enter);
}

#[test]
fn letters_are_text_not_commands() {
    let mut tab = CalcTab::default();
    type_str(&mut tab, "sqrt(q)s");
    assert_eq!(tab.input, "sqrt(q)s");
    assert_eq!(tab.cursor, 8);
}

#[test]
fn enter_evaluates_and_clears_the_input() {
    let mut tab = CalcTab::default();
    run(&mut tab, "1+2*3");
    assert_eq!(tab.history.len(), 1);
    assert_eq!(tab.history[0].result, Ok(7.0));
    assert_eq!(tab.history[0].input, "1+2*3");
    assert!(tab.input.is_empty());
    assert_eq!(tab.cursor, 0);
}

#[test]
fn empty_enter_does_nothing() {
    let mut tab = CalcTab::default();
    press(&mut tab, KeyCode::Enter);
    type_str(&mut tab, "   ");
    press(&mut tab, KeyCode::Enter);
    assert!(tab.history.is_empty());
}

#[test]
fn errors_stay_in_the_history() {
    let mut tab = CalcTab::default();
    run(&mut tab, "1/0");
    assert_eq!(tab.history[0].result, Err("divisão por zero".into()));
    assert_eq!(tab.last_ok(), None);
}

#[test]
fn ans_and_variables_carry_over() {
    let mut tab = CalcTab::default();
    run(&mut tab, "x = 5");
    run(&mut tab, "ans * x");
    assert_eq!(tab.history[1].result, Ok(25.0));
    assert_eq!(tab.named_vars(), vec![("x", 5.0)]);
}

#[test]
fn editing_in_the_middle_of_the_line() {
    let mut tab = CalcTab::default();
    type_str(&mut tab, "1+3");
    press(&mut tab, KeyCode::Left);
    type_str(&mut tab, "2");
    assert_eq!(tab.input, "1+23");
    press(&mut tab, KeyCode::Backspace);
    assert_eq!(tab.input, "1+3");
    press(&mut tab, KeyCode::Home);
    press(&mut tab, KeyCode::Delete);
    assert_eq!(tab.input, "+3");
    press(&mut tab, KeyCode::End);
    assert_eq!(tab.cursor, 2);
    press(&mut tab, KeyCode::Right);
    assert_eq!(tab.cursor, 2);
}

#[test]
fn backspace_at_start_and_multibyte_chars_are_safe() {
    let mut tab = CalcTab::default();
    press(&mut tab, KeyCode::Backspace);
    type_str(&mut tab, "π×2");
    assert_eq!(tab.cursor, 3);
    press(&mut tab, KeyCode::Left);
    press(&mut tab, KeyCode::Backspace);
    assert_eq!(tab.input, "π2");
    press(&mut tab, KeyCode::Enter);
    assert_eq!(tab.history[0].result, Ok(std::f64::consts::TAU));
}

#[test]
fn up_and_down_walk_the_history_and_restore_the_draft() {
    let mut tab = CalcTab::default();
    run(&mut tab, "1+1");
    run(&mut tab, "2+2");
    type_str(&mut tab, "draft");
    press(&mut tab, KeyCode::Up);
    assert_eq!(tab.input, "2+2");
    press(&mut tab, KeyCode::Up);
    assert_eq!(tab.input, "1+1");
    press(&mut tab, KeyCode::Up);
    assert_eq!(tab.input, "1+1");
    press(&mut tab, KeyCode::Down);
    assert_eq!(tab.input, "2+2");
    press(&mut tab, KeyCode::Down);
    assert_eq!(tab.input, "draft");
    assert_eq!(tab.cursor, 5);
    press(&mut tab, KeyCode::Down);
    assert_eq!(tab.input, "draft");
}

#[test]
fn up_with_empty_history_is_a_no_op() {
    let mut tab = CalcTab::default();
    type_str(&mut tab, "7");
    press(&mut tab, KeyCode::Up);
    assert_eq!(tab.input, "7");
}

#[test]
fn recalled_line_can_be_edited_and_run() {
    let mut tab = CalcTab::default();
    run(&mut tab, "10/4");
    press(&mut tab, KeyCode::Up);
    press(&mut tab, KeyCode::Backspace);
    type_str(&mut tab, "5");
    press(&mut tab, KeyCode::Enter);
    assert_eq!(tab.history[1].result, Ok(2.0));
}

#[test]
fn preview_shows_only_complete_lines_and_leaves_state_alone() {
    let mut tab = CalcTab::default();
    assert_eq!(tab.preview(), None);
    type_str(&mut tab, "x = 2*");
    assert_eq!(tab.preview(), None);
    type_str(&mut tab, "4");
    assert_eq!(tab.preview(), Some(8.0));
    assert!(tab.vars.is_empty());
}

#[test]
fn ctrl_u_clears_the_line_and_ctrl_l_the_session() {
    let mut tab = CalcTab::default();
    run(&mut tab, "x = 1");
    type_str(&mut tab, "abc");
    ctrl(&mut tab, 'u');
    assert!(tab.input.is_empty());
    assert_eq!(tab.cursor, 0);
    ctrl(&mut tab, 'l');
    assert!(tab.history.is_empty());
    assert!(tab.vars.is_empty());
}

#[test]
fn ctrl_a_and_ctrl_e_move_the_cursor() {
    let mut tab = CalcTab::default();
    type_str(&mut tab, "12+3");
    ctrl(&mut tab, 'a');
    assert_eq!(tab.cursor, 0);
    ctrl(&mut tab, 'e');
    assert_eq!(tab.cursor, 4);
}

#[test]
fn ctrl_y_copies_the_last_good_result_plain() {
    let mut tab = CalcTab::default();
    assert_eq!(ctrl(&mut tab, 'y'), Out::Nothing);
    assert!(tab.status.as_ref().is_some_and(|s| !s.1));
    run(&mut tab, "1000*1000");
    run(&mut tab, "1/0");
    assert_eq!(ctrl(&mut tab, 'y'), Out::Copy("1000000".to_string()));
}

#[test]
fn ctrl_chars_are_not_typed() {
    let mut tab = CalcTab::default();
    ctrl(&mut tab, 'k');
    assert!(tab.input.is_empty());
}

#[test]
fn history_and_input_are_capped() {
    let mut tab = CalcTab::default();
    for i in 0..(MAX_HISTORY + 5) {
        run(&mut tab, &i.to_string());
    }
    assert_eq!(tab.history.len(), MAX_HISTORY);
    assert_eq!(tab.history[0].result, Ok(5.0));
    type_str(&mut tab, &"1".repeat(MAX_INPUT + 50));
    assert_eq!(tab.input.chars().count(), MAX_INPUT);
}

fn key(tab: &mut CalcTab, label: &str) {
    let pos = calc_pad::find(label).unwrap();
    tab.sel = pos;
    press(tab, KeyCode::Enter);
}

fn lit_label(tab: &CalcTab) -> Option<&'static str> {
    tab.lit().map(|(r, c)| PAD[r][c].label)
}

#[test]
fn opens_in_insert_mode_with_the_cursor_on_the_five() {
    let tab = CalcTab::default();
    assert_eq!(tab.mode, Mode::Insert);
    assert_eq!(PAD[tab.sel.0][tab.sel.1].label, "5");
    assert_eq!(tab.lit(), None);
}

#[test]
fn typing_lights_each_key_as_it_is_typed() {
    let mut tab = CalcTab::default();
    for (c, label) in [('3', "3"), ('*', "×"), ('1', "1"), ('/', "÷"), ('.', ".")] {
        press(&mut tab, KeyCode::Char(c));
        assert_eq!(lit_label(&tab), Some(label), "{c}");
    }
    assert_eq!(tab.input, "3*1/.");
    press(&mut tab, KeyCode::Backspace);
    assert_eq!(lit_label(&tab), Some("⌫"));
    press(&mut tab, KeyCode::Enter);
    assert_eq!(lit_label(&tab), Some("="));
}

#[test]
fn typing_a_function_name_lights_its_key_when_it_is_complete() {
    let mut tab = CalcTab::default();
    type_str(&mut tab, "sin");
    assert_eq!(tab.lit(), None, "the name alone is not the key yet");
    press(&mut tab, KeyCode::Char('('));
    assert_eq!(lit_label(&tab), Some("sin"));
    let mut tab = CalcTab::default();
    type_str(&mut tab, "2+(");
    assert_eq!(
        lit_label(&tab),
        Some("("),
        "a bare parenthesis is the parenthesis key"
    );
    let mut tab = CalcTab::default();
    type_str(&mut tab, "2pi");
    assert_eq!(lit_label(&tab), Some("pi"));
    let mut tab = CalcTab::default();
    type_str(&mut tab, "ans");
    assert_eq!(lit_label(&tab), Some("ans"));
}

#[test]
fn a_char_with_no_key_lights_nothing() {
    let mut tab = CalcTab::default();
    press(&mut tab, KeyCode::Char('x'));
    assert_eq!(tab.lit(), None);
}

#[test]
fn a_lit_key_goes_out_after_its_time() {
    let mut tab = CalcTab::default();
    press(&mut tab, KeyCode::Char('7'));
    tab.tick(Instant::now());
    assert!(tab.lit().is_some());
    tab.tick(Instant::now() + Duration::from_secs(1));
    assert_eq!(tab.lit(), None);
}

#[test]
fn esc_and_tab_toggle_between_the_modes() {
    let mut tab = CalcTab::default();
    assert_eq!(press(&mut tab, KeyCode::Esc), Out::Nothing);
    assert_eq!(tab.mode, Mode::Keys);
    press(&mut tab, KeyCode::Char('i'));
    assert_eq!(tab.mode, Mode::Insert);
    press(&mut tab, KeyCode::Tab);
    assert_eq!(tab.mode, Mode::Keys);
    press(&mut tab, KeyCode::Tab);
    assert_eq!(tab.mode, Mode::Insert);
    press(&mut tab, KeyCode::Esc);
    press(&mut tab, KeyCode::Insert);
    assert_eq!(tab.mode, Mode::Insert);
}

#[test]
fn esc_or_q_in_keys_mode_leaves() {
    let mut tab = CalcTab::default();
    press(&mut tab, KeyCode::Esc);
    assert_eq!(press(&mut tab, KeyCode::Esc), Out::Leave);
    assert_eq!(press(&mut tab, KeyCode::Char('q')), Out::Leave);
    // in insert mode `q` is text and Esc does not leave
    press(&mut tab, KeyCode::Tab);
    assert_eq!(press(&mut tab, KeyCode::Char('q')), Out::Nothing);
    assert_eq!(tab.input, "q");
}

#[test]
fn keys_mode_moves_the_cursor_and_stops_at_the_edges() {
    let mut tab = CalcTab::default();
    press(&mut tab, KeyCode::Esc);
    assert_eq!(tab.sel, (3, 1));
    press(&mut tab, KeyCode::Char('l'));
    press(&mut tab, KeyCode::Right);
    assert_eq!(tab.sel, (3, 3));
    press(&mut tab, KeyCode::Char('j'));
    press(&mut tab, KeyCode::Down);
    press(&mut tab, KeyCode::Down);
    assert_eq!(tab.sel, (ROWS - 1, 3));
    press(&mut tab, KeyCode::Char('k'));
    press(&mut tab, KeyCode::Up);
    assert_eq!(tab.sel, (3, 3));
    for _ in 0..9 {
        press(&mut tab, KeyCode::Char('h'));
        press(&mut tab, KeyCode::Char('k'));
    }
    assert_eq!(tab.sel, (0, 0));
    for _ in 0..9 {
        press(&mut tab, KeyCode::Char('l'));
        press(&mut tab, KeyCode::Char('j'));
    }
    assert_eq!(tab.sel, (ROWS - 1, COLS - 1));
}

#[test]
fn keys_mode_does_not_type_letters_or_digits() {
    let mut tab = CalcTab::default();
    press(&mut tab, KeyCode::Esc);
    type_str(&mut tab, "7+x");
    assert!(tab.input.is_empty());
}

#[test]
fn enter_and_space_press_the_key_under_the_cursor() {
    let mut tab = CalcTab::default();
    press(&mut tab, KeyCode::Esc);
    press(&mut tab, KeyCode::Enter);
    press(&mut tab, KeyCode::Char(' '));
    assert_eq!(tab.input, "55");
    assert_eq!(lit_label(&tab), Some("5"));
}

#[test]
fn pressing_keys_builds_and_runs_an_expression() {
    let mut tab = CalcTab::default();
    press(&mut tab, KeyCode::Esc);
    for label in ["3", "×", "1", "2", "+", "√", "9", ")", "="] {
        key(&mut tab, label);
    }
    assert_eq!(tab.history.len(), 1);
    assert_eq!(tab.history[0].input, "3*12+sqrt(9)");
    assert_eq!(tab.history[0].result, Ok(39.0));
    assert!(tab.input.is_empty());
}

#[test]
fn keypad_edit_keys_clear_and_delete() {
    let mut tab = CalcTab::default();
    press(&mut tab, KeyCode::Esc);
    for label in ["1", "2", "3", "⌫"] {
        key(&mut tab, label);
    }
    assert_eq!(tab.input, "12");
    key(&mut tab, "C");
    assert!(tab.input.is_empty());
    assert_eq!(tab.cursor, 0);
}

#[test]
fn keypad_function_and_constant_keys_type_their_text() {
    let mut tab = CalcTab::default();
    press(&mut tab, KeyCode::Esc);
    for label in ["sin", "9", "0", ")", "+", "pi", "+", "ans"] {
        key(&mut tab, label);
    }
    assert_eq!(tab.input, "sin(90)+pi+ans");
}

#[test]
fn equals_on_an_empty_line_does_nothing() {
    let mut tab = CalcTab::default();
    press(&mut tab, KeyCode::Esc);
    key(&mut tab, "=");
    assert!(tab.history.is_empty());
}

#[test]
fn both_modes_share_one_line_and_cursor() {
    let mut tab = CalcTab::default();
    type_str(&mut tab, "12");
    press(&mut tab, KeyCode::Esc);
    key(&mut tab, "+");
    key(&mut tab, "8");
    press(&mut tab, KeyCode::Char('i'));
    type_str(&mut tab, "*2");
    assert_eq!(tab.input, "12+8*2");
    press(&mut tab, KeyCode::Enter);
    assert_eq!(tab.history[0].result, Ok(28.0));
}

#[test]
fn keypad_inserts_at_the_cursor_not_only_at_the_end() {
    let mut tab = CalcTab::default();
    type_str(&mut tab, "13");
    press(&mut tab, KeyCode::Left);
    press(&mut tab, KeyCode::Esc);
    key(&mut tab, "2");
    assert_eq!(tab.input, "123");
    assert_eq!(tab.cursor, 2);
}

#[test]
fn copy_clear_and_line_clear_work_from_the_keys_mode_too() {
    let mut tab = CalcTab::default();
    type_str(&mut tab, "6*7");
    press(&mut tab, KeyCode::Enter);
    type_str(&mut tab, "99");
    press(&mut tab, KeyCode::Esc);
    assert_eq!(ctrl(&mut tab, 'y'), Out::Copy("42".to_string()));
    ctrl(&mut tab, 'u');
    assert!(tab.input.is_empty());
    ctrl(&mut tab, 'l');
    assert!(tab.history.is_empty());
}

#[test]
fn arrow_keys_edit_in_insert_mode_but_move_the_pad_in_keys_mode() {
    let mut tab = CalcTab::default();
    type_str(&mut tab, "12");
    press(&mut tab, KeyCode::Left);
    assert_eq!((tab.cursor, tab.sel), (1, calc_pad::START));
    press(&mut tab, KeyCode::Esc);
    press(&mut tab, KeyCode::Left);
    assert_eq!((tab.cursor, tab.sel), (1, (3, 0)));
}
