//! The keypad of the CALC tab: which keys exist, where they sit and what pressing one does. Pure data and lookups;
//! `calc_tab` applies the actions, `calc_ui` draws the grid.

pub const ROWS: usize = 6;
pub const COLS: usize = 5;

/// What pressing a key does to the line being typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Types this text at the cursor (`sin(`, `*`).
    Text(&'static str),
    /// Empties the line.
    Clear,
    /// Deletes the char before the cursor.
    Back,
    /// Evaluates the line.
    Equals,
}

/// Only for colors: the draw picks one per kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Digit,
    Op,
    Func,
    Edit,
    Equals,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub label: &'static str,
    pub act: Act,
    pub kind: Kind,
}

const fn k(label: &'static str, act: Act, kind: Kind) -> Key {
    Key { label, act, kind }
}

const fn digit(label: &'static str) -> Key {
    k(label, Act::Text(label), Kind::Digit)
}

const fn op(label: &'static str, text: &'static str) -> Key {
    k(label, Act::Text(text), Kind::Op)
}

const fn func(label: &'static str, text: &'static str) -> Key {
    k(label, Act::Text(text), Kind::Func)
}

pub const PAD: [[Key; COLS]; ROWS] = [
    [
        func("sin", "sin("),
        func("cos", "cos("),
        func("tan", "tan("),
        func("ln", "ln("),
        func("log", "log("),
    ],
    [
        k("C", Act::Clear, Kind::Edit),
        k("⌫", Act::Back, Kind::Edit),
        op("(", "("),
        op(")", ")"),
        op("^", "^"),
    ],
    [
        digit("7"),
        digit("8"),
        digit("9"),
        op("÷", "/"),
        func("√", "sqrt("),
    ],
    [
        digit("4"),
        digit("5"),
        digit("6"),
        op("×", "*"),
        op("%", "%"),
    ],
    [
        digit("1"),
        digit("2"),
        digit("3"),
        op("−", "-"),
        func("ans", "ans"),
    ],
    [
        digit("0"),
        digit("."),
        func("pi", "pi"),
        op("+", "+"),
        k("=", Act::Equals, Kind::Equals),
    ],
];

/// Where the cursor starts in the keys mode: the `5`.
pub const START: (usize, usize) = (3, 1);

/// The key a typed char stands for, so typing lights it up (`*` is `×`, `,` is the decimal point).
pub fn for_char(c: char) -> Option<(usize, usize)> {
    let label = match c {
        '0'..='9' => c.to_string(),
        '.' | ',' => ".".into(),
        '/' | '÷' => "÷".into(),
        '*' | '×' => "×".into(),
        '-' | '−' => "−".into(),
        '+' | '%' | '^' | '(' | ')' => c.to_string(),
        _ => return None,
    };
    find(&label)
}

/// A whole word the user just finished typing (`sin(`, `pi`, `ans`) lights its key too: `typed` is the text before
/// the cursor. A word glued to letters before it (`scans`) is not the key; a digit before it is fine (`2pi`).
pub fn for_suffix(typed: &str) -> Option<(usize, usize)> {
    for (r, row) in PAD.iter().enumerate() {
        for (c, key) in row.iter().enumerate() {
            let Act::Text(text) = key.act else { continue };
            if text.len() < 2 || !text.chars().all(|ch| ch.is_alphabetic() || ch == '(') {
                continue;
            }
            if let Some(head) = typed.strip_suffix(text)
                && !head
                    .chars()
                    .next_back()
                    .is_some_and(|p| p.is_alphabetic() || p == '_')
            {
                return Some((r, c));
            }
        }
    }
    None
}

pub fn find(label: &str) -> Option<(usize, usize)> {
    PAD.iter().enumerate().find_map(|(r, row)| {
        row.iter()
            .position(|key| key.label == label)
            .map(|c| (r, c))
    })
}

#[cfg(test)]
mod tests;
