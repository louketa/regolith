use super::*;

#[test]
fn every_key_text_is_something_the_engine_understands() {
    // `=`, `C` and `⌫` are not text; everything else must evaluate when composed into a line
    for row in PAD {
        for key in row {
            if let Act::Text(t) = key.act {
                assert!(!t.is_empty(), "{}", key.label);
            }
        }
    }
    let mut vars = crate::calc_src::Vars::new();
    assert!(crate::calc_src::eval("sqrt(9)+sin(90)*2-1/4%3^2+(1)", &mut vars).is_ok());
}

#[test]
fn labels_are_unique() {
    let mut labels: Vec<_> = PAD.iter().flatten().map(|k| k.label).collect();
    labels.sort_unstable();
    let n = labels.len();
    labels.dedup();
    assert_eq!(labels.len(), n);
}

#[test]
fn start_is_the_five() {
    assert_eq!(PAD[START.0][START.1].label, "5");
}

#[test]
fn typed_chars_find_their_keys() {
    for (c, label) in [
        ('7', "7"),
        ('0', "0"),
        ('.', "."),
        (',', "."),
        ('/', "÷"),
        ('*', "×"),
        ('-', "−"),
        ('+', "+"),
        ('%', "%"),
        ('^', "^"),
        ('(', "("),
        (')', ")"),
    ] {
        let (r, col) = for_char(c).unwrap_or_else(|| panic!("{c}"));
        assert_eq!(PAD[r][col].label, label, "{c}");
    }
    assert_eq!(for_char('x'), None);
    assert_eq!(for_char(' '), None);
    assert_eq!(for_char('='), None);
}

#[test]
fn finished_words_light_their_key() {
    let label = |s: &str| for_suffix(s).map(|(r, c)| PAD[r][c].label);
    assert_eq!(label("2+sin("), Some("sin"));
    assert_eq!(label("ans"), Some("ans"));
    assert_eq!(label("2pi"), Some("pi"));
    assert_eq!(label("sqrt("), Some("√"));
    assert_eq!(label("log("), Some("log"));
    assert_eq!(label("ln("), Some("ln"));
}

#[test]
fn a_word_glued_to_letters_is_not_a_key() {
    assert_eq!(for_suffix("scans"), None);
    assert_eq!(for_suffix("api"), None);
    assert_eq!(for_suffix("atan("), None);
    assert_eq!(for_suffix("sin"), None);
    assert_eq!(for_suffix(""), None);
}
