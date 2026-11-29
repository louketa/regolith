//! Calculator engine (CALC tab): a small recursive-descent evaluator over `f64`, no dependencies.
//! Pure on purpose: `calc_tab` owns the state and keys, `calc_ui` the drawing.
//!
//! Grammar (lowest to highest precedence):
//! `name = expr` (assignment), `+ -`, `* / %` (`%` is modulo), unary `-`/`+`, `^`/`**` (right-associative),
//! calls `f(x)`, numbers (`1_000`, `1.5`, `1,5`, `1e3`, `0xff`, `0b101`, `0o17`), constants and variables.

use std::collections::HashMap;

/// Variables set by `x = ...`, plus `ans` (the last result). Constants (`pi`, `e`, `tau`) are not stored here.
pub type Vars = HashMap<String, f64>;

/// Names that cannot be assigned: constants and functions.
const RESERVED: [&str; 3] = ["pi", "e", "tau"];

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    LParen,
    RParen,
    Comma,
    Assign,
}

fn lex(src: &str) -> Result<Vec<Tok>, String> {
    let chars: Vec<char> = src.chars().collect();
    let mut toks = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            c if c.is_whitespace() => i += 1,
            '+' => {
                toks.push(Tok::Plus);
                i += 1;
            }
            '-' | '−' => {
                toks.push(Tok::Minus);
                i += 1;
            }
            '*' | '×' if chars.get(i + 1) == Some(&'*') => {
                toks.push(Tok::Caret);
                i += 2;
            }
            '*' | '×' => {
                toks.push(Tok::Star);
                i += 1;
            }
            '/' | '÷' => {
                toks.push(Tok::Slash);
                i += 1;
            }
            '%' => {
                toks.push(Tok::Percent);
                i += 1;
            }
            '^' => {
                toks.push(Tok::Caret);
                i += 1;
            }
            '(' => {
                toks.push(Tok::LParen);
                i += 1;
            }
            ')' => {
                toks.push(Tok::RParen);
                i += 1;
            }
            ';' => {
                toks.push(Tok::Comma);
                i += 1;
            }
            '=' => {
                toks.push(Tok::Assign);
                i += 1;
            }
            'π' => {
                toks.push(Tok::Ident("pi".into()));
                i += 1;
            }
            '√' => {
                toks.push(Tok::Ident("sqrt".into()));
                i += 1;
            }
            c if c.is_ascii_digit() || c == '.' || c == ',' => {
                let (n, used) = number(&chars[i..])?;
                toks.push(Tok::Num(n));
                i += used;
            }
            c if c.is_alphabetic() || c == '_' => {
                let start = i;
                while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                toks.push(Tok::Ident(
                    chars[start..i].iter().collect::<String>().to_lowercase(),
                ));
            }
            other => return Err(format!("símbolo inesperado '{other}'")),
        }
    }
    Ok(toks)
}

/// Reads one number literal from the start of `s`; returns the value and how many chars it used.
/// `,` is a decimal comma (`1,5`), so function arguments are separated by `;` (`max(1;2)`).
fn number(s: &[char]) -> Result<(f64, usize), String> {
    if s[0] == '0'
        && let Some(radix) = s.get(1).and_then(|c| match c.to_ascii_lowercase() {
            'x' => Some(16),
            'b' => Some(2),
            'o' => Some(8),
            _ => None,
        })
    {
        let digits: String = s[2..]
            .iter()
            .take_while(|c| c.is_digit(radix) || **c == '_')
            .filter(|c| **c != '_')
            .collect();
        let used = 2 + s[2..]
            .iter()
            .take_while(|c| c.is_digit(radix) || **c == '_')
            .count();
        if digits.is_empty() {
            return Err("número sem dígitos depois do prefixo".into());
        }
        let n =
            u64::from_str_radix(&digits, radix).map_err(|_| "número grande demais".to_string())?;
        return Ok((n as f64, used));
    }
    let mut text = String::new();
    let mut i = 0;
    let mut seen_dot = false;
    while i < s.len() {
        let c = s[i];
        if c.is_ascii_digit() {
            text.push(c);
        } else if c == '_' {
            // digit group separator
        } else if (c == '.' || c == ',')
            && !seen_dot
            && s.get(i + 1).is_some_and(|n| n.is_ascii_digit())
        {
            seen_dot = true;
            text.push('.');
        } else if c == '.' && !seen_dot && text.is_empty() {
            return Err("ponto sem dígito depois".into());
        } else {
            break;
        }
        i += 1;
    }
    // exponent: 1e3, 2.5e-4 (only when digits follow, so `2e` stays "2 times e")
    if matches!(s.get(i), Some('e' | 'E')) {
        let mut j = i + 1;
        if matches!(s.get(j), Some('+' | '-')) {
            j += 1;
        }
        if s.get(j).is_some_and(|c| c.is_ascii_digit()) {
            while s.get(j).is_some_and(|c| c.is_ascii_digit()) {
                j += 1;
            }
            text.extend(&s[i..j]);
            i = j;
        }
    }
    if text.is_empty() {
        return Err("número inválido".into());
    }
    let n: f64 = text
        .parse()
        .map_err(|_| format!("número inválido '{text}'"))?;
    Ok((n, i))
}

struct Parser<'a> {
    toks: Vec<Tok>,
    pos: usize,
    vars: &'a Vars,
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn eat(&mut self, t: &Tok) -> bool {
        if self.peek() == Some(t) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expr(&mut self) -> Result<f64, String> {
        let mut v = self.term()?;
        loop {
            if self.eat(&Tok::Plus) {
                v += self.term()?;
            } else if self.eat(&Tok::Minus) {
                v -= self.term()?;
            } else {
                return Ok(v);
            }
        }
    }

    fn term(&mut self) -> Result<f64, String> {
        let mut v = self.unary()?;
        loop {
            if self.eat(&Tok::Star) {
                v *= self.unary()?;
            } else if self.eat(&Tok::Slash) {
                let d = self.unary()?;
                if d == 0.0 {
                    return Err("divisão por zero".into());
                }
                v /= d;
            } else if self.eat(&Tok::Percent) {
                let d = self.unary()?;
                if d == 0.0 {
                    return Err("módulo por zero".into());
                }
                v %= d;
            } else if matches!(self.peek(), Some(Tok::Num(_) | Tok::Ident(_) | Tok::LParen)) {
                // implicit product: `2pi`, `3(4+1)`, `2 x`
                v *= self.unary()?;
            } else {
                return Ok(v);
            }
        }
    }

    fn unary(&mut self) -> Result<f64, String> {
        if self.eat(&Tok::Minus) {
            return Ok(-self.unary()?);
        }
        if self.eat(&Tok::Plus) {
            return self.unary();
        }
        self.power()
    }

    /// `^` binds tighter than unary minus on its left (`-2^2 = -4`) and takes a signed exponent (`2^-1`).
    fn power(&mut self) -> Result<f64, String> {
        let base = self.atom()?;
        if self.eat(&Tok::Caret) {
            let exp = self.unary()?;
            return Ok(base.powf(exp));
        }
        Ok(base)
    }

    fn atom(&mut self) -> Result<f64, String> {
        match self.toks.get(self.pos).cloned() {
            Some(Tok::Num(n)) => {
                self.pos += 1;
                Ok(n)
            }
            Some(Tok::LParen) => {
                self.pos += 1;
                let v = self.expr()?;
                if !self.eat(&Tok::RParen) {
                    return Err("falta fechar o parêntese".into());
                }
                Ok(v)
            }
            Some(Tok::Ident(name)) => {
                self.pos += 1;
                if self.peek() == Some(&Tok::LParen) {
                    self.pos += 1;
                    let args = self.args()?;
                    return call(&name, &args);
                }
                if let Some(v) = self.vars.get(&name) {
                    return Ok(*v);
                }
                match name.as_str() {
                    "pi" => Ok(std::f64::consts::PI),
                    "e" => Ok(std::f64::consts::E),
                    "tau" => Ok(std::f64::consts::TAU),
                    // `sqrt 9`, `ln e`: a function name without parentheses takes the next unary
                    _ if is_function(&name) => {
                        let arg = self.unary()?;
                        call(&name, &[arg])
                    }
                    _ => Err(format!("não conheço '{name}'")),
                }
            }
            Some(Tok::RParen) => Err("parêntese fechando sem abrir".into()),
            Some(_) => Err("faltou um número aqui".into()),
            None => Err("a expressão terminou antes da hora".into()),
        }
    }

    fn args(&mut self) -> Result<Vec<f64>, String> {
        let mut args = Vec::new();
        if self.eat(&Tok::RParen) {
            return Ok(args);
        }
        loop {
            args.push(self.expr()?);
            if self.eat(&Tok::RParen) {
                return Ok(args);
            }
            if !self.eat(&Tok::Comma) {
                return Err("falta fechar o parêntese".into());
            }
        }
    }
}

const FUNCTIONS: [&str; 23] = [
    "sqrt", "cbrt", "abs", "sin", "cos", "tan", "asin", "acos", "atan", "ln", "log", "log2", "exp",
    "floor", "ceil", "round", "trunc", "sinh", "cosh", "tanh", "min", "max", "pow",
];

fn is_function(name: &str) -> bool {
    FUNCTIONS.contains(&name)
}

fn call(name: &str, args: &[f64]) -> Result<f64, String> {
    let one = |f: fn(f64) -> f64| match args {
        [x] => Ok(f(*x)),
        _ => Err(format!("{name} quer 1 argumento")),
    };
    let checked = |f: fn(f64) -> f64, ok: fn(f64) -> bool, why: &str| match args {
        [x] if ok(*x) => Ok(f(*x)),
        [_] => Err(why.to_string()),
        _ => Err(format!("{name} quer 1 argumento")),
    };
    match name {
        "sqrt" => checked(f64::sqrt, |x| x >= 0.0, "raiz de número negativo"),
        "cbrt" => one(f64::cbrt),
        "abs" => one(f64::abs),
        // trigonometry works in degrees: `sin(90) = 1` (for radians, multiply by `180/pi` first)
        "sin" => one(|x| trig(x.to_radians().sin())),
        "cos" => one(|x| trig(x.to_radians().cos())),
        "tan" => checked(
            |x| trig(x.to_radians().tan()),
            |x| (x % 180.0).abs() != 90.0,
            "tangente indefinida",
        ),
        "asin" => checked(
            |x| x.asin().to_degrees(),
            |x| (-1.0..=1.0).contains(&x),
            "asin só aceita de -1 a 1",
        ),
        "acos" => checked(
            |x| x.acos().to_degrees(),
            |x| (-1.0..=1.0).contains(&x),
            "acos só aceita de -1 a 1",
        ),
        "atan" => one(|x| x.atan().to_degrees()),
        "sinh" => one(f64::sinh),
        "cosh" => one(f64::cosh),
        "tanh" => one(f64::tanh),
        "ln" => checked(f64::ln, |x| x > 0.0, "log de número que não é positivo"),
        "log" => checked(f64::log10, |x| x > 0.0, "log de número que não é positivo"),
        "log2" => checked(f64::log2, |x| x > 0.0, "log de número que não é positivo"),
        "exp" => one(f64::exp),
        "floor" => one(f64::floor),
        "ceil" => one(f64::ceil),
        "round" => one(f64::round),
        "trunc" => one(f64::trunc),
        "min" | "max" => {
            if args.is_empty() {
                return Err(format!("{name} quer pelo menos 1 argumento"));
            }
            let pick = if name == "min" { f64::min } else { f64::max };
            Ok(args.iter().copied().reduce(pick).unwrap_or(0.0))
        }
        "pow" => match args {
            [a, b] => Ok(a.powf(*b)),
            _ => Err("pow quer 2 argumentos (base; expoente)".into()),
        },
        _ => Err(format!("não conheço a função '{name}'")),
    }
}

/// Snaps float noise on exact trig points: `sin(180)` is `0`, not `1.2e-16`.
fn trig(x: f64) -> f64 {
    if x.abs() < 1e-12 { 0.0 } else { x }
}

/// Evaluates one line. `name = expr` stores the variable; the result is also stored as `ans`.
pub fn eval(line: &str, vars: &mut Vars) -> Result<f64, String> {
    let toks = lex(line)?;
    if toks.is_empty() {
        return Err("digite uma expressão".into());
    }
    let (target, body) = match toks.as_slice() {
        [Tok::Ident(name), Tok::Assign, rest @ ..] => (Some(name.clone()), rest.to_vec()),
        _ if toks.contains(&Tok::Assign) => return Err("atribuição é `nome = expressão`".into()),
        _ => (None, toks),
    };
    if let Some(name) = &target
        && (RESERVED.contains(&name.as_str()) || is_function(name))
    {
        return Err(format!("'{name}' já é nome de constante ou função"));
    }
    if body.is_empty() {
        return Err("faltou a expressão depois do =".into());
    }
    let mut p = Parser {
        toks: body,
        pos: 0,
        vars,
    };
    let v = p.expr()?;
    if p.pos < p.toks.len() {
        return Err(match p.toks[p.pos] {
            Tok::RParen => "parêntese fechando sem abrir".into(),
            _ => "sobrou coisa depois da expressão".into(),
        });
    }
    if !v.is_finite() {
        return Err("o resultado estourou (infinito ou indefinido)".into());
    }
    if let Some(name) = target {
        vars.insert(name, v);
    }
    vars.insert("ans".into(), v);
    Ok(v)
}

/// A result as text: 12 significant decimals at most, no float noise (`0.1+0.2` is `0.3`), scientific past 1e15.
pub fn format_num(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    let abs = v.abs();
    if !(1e-6..1e15).contains(&abs) {
        let s = format!("{v:.10e}");
        let (mant, exp) = s.split_once('e').unwrap_or((&s, "0"));
        let mant = if mant.contains('.') {
            mant.trim_end_matches('0').trim_end_matches('.')
        } else {
            mant
        };
        return format!("{mant}e{exp}");
    }
    let s = format!("{v:.12}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Groups the integer part by thousands with `_`: `1234567.5` -> `1_234_567.5`.
pub fn group(num: &str) -> String {
    if num.contains('e') {
        return num.to_string();
    }
    let (sign, rest) = num.strip_prefix('-').map_or(("", num), |r| ("-", r));
    let (int, frac) = rest
        .split_once('.')
        .map_or((rest, None), |(i, f)| (i, Some(f)));
    let mut out = String::new();
    for (n, c) in int.chars().enumerate() {
        if n > 0 && (int.len() - n) % 3 == 0 {
            out.push('_');
        }
        out.push(c);
    }
    match frac {
        Some(f) => format!("{sign}{out}.{f}"),
        None => format!("{sign}{out}"),
    }
}

/// Hex, binary and octal of a whole non-negative result up to 2^53 (where `f64` is still exact), for the dev side.
pub fn radix_views(v: f64) -> Option<[String; 3]> {
    if v.fract() != 0.0 || !(0.0..=9_007_199_254_740_992.0).contains(&v) {
        return None;
    }
    let n = v as u64;
    Some([format!("0x{n:X}"), format!("0b{n:b}"), format!("0o{n:o}")])
}

#[cfg(test)]
mod tests;
