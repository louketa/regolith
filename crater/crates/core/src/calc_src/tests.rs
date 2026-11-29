use super::*;

fn run(line: &str) -> Result<f64, String> {
    eval(line, &mut Vars::new())
}

fn ok(line: &str) -> f64 {
    run(line).unwrap_or_else(|e| panic!("{line}: {e}"))
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn basic_arithmetic_and_precedence() {
    assert_eq!(ok("1+2*3"), 7.0);
    assert_eq!(ok("(1+2)*3"), 9.0);
    assert_eq!(ok("10/4"), 2.5);
    assert_eq!(ok("10-2-3"), 5.0);
    assert_eq!(ok("17 % 5"), 2.0);
}

#[test]
fn power_is_right_associative_and_binds_tighter_than_minus() {
    assert_eq!(ok("2^3^2"), 512.0);
    assert_eq!(ok("-2^2"), -4.0);
    assert_eq!(ok("2^-1"), 0.5);
    assert_eq!(ok("2**10"), 1024.0);
}

#[test]
fn unary_signs() {
    assert_eq!(ok("--3"), 3.0);
    assert_eq!(ok("+4"), 4.0);
    assert_eq!(ok("3*-2"), -6.0);
}

#[test]
fn number_literals() {
    assert_eq!(ok("1_000+1"), 1001.0);
    assert_eq!(ok("1,5*2"), 3.0);
    assert_eq!(ok("1e3"), 1000.0);
    assert_eq!(ok("2.5e-1"), 0.25);
    assert_eq!(ok("0xff"), 255.0);
    assert_eq!(ok("0b101"), 5.0);
    assert_eq!(ok("0o17"), 15.0);
    assert!(run("0x").is_err());
}

#[test]
fn exponent_letter_without_digits_is_the_constant() {
    assert!(near(ok("2e"), 2.0 * std::f64::consts::E));
}

#[test]
fn constants_and_implicit_product() {
    assert!(near(ok("pi"), std::f64::consts::PI));
    assert!(near(ok("2pi"), std::f64::consts::TAU));
    assert_eq!(ok("3(4+1)"), 15.0);
    assert!(near(ok("tau/2"), std::f64::consts::PI));
}

#[test]
fn functions() {
    assert_eq!(ok("sqrt(16)"), 4.0);
    assert_eq!(ok("sqrt 9"), 3.0);
    assert_eq!(ok("abs(-3)"), 3.0);
    assert_eq!(ok("log(1000)"), 3.0);
    assert_eq!(ok("log2(8)"), 3.0);
    assert!(near(ok("ln(e)"), 1.0));
    assert_eq!(ok("floor(2.7)+ceil(2.1)"), 5.0);
    assert_eq!(ok("round(2.5)"), 3.0);
    assert_eq!(ok("min(3;1;2)"), 1.0);
    assert_eq!(ok("max(3;1;2)"), 3.0);
    assert_eq!(ok("pow(2;8)"), 256.0);
}

#[test]
fn trigonometry_is_in_degrees() {
    assert_eq!(ok("sin(90)"), 1.0);
    assert_eq!(ok("sin(180)"), 0.0);
    assert!(near(ok("cos(60)"), 0.5));
    assert!(near(ok("atan(1)"), 45.0));
    assert!(near(ok("asin(1)"), 90.0));
    assert!(run("tan(90)").is_err());
}

#[test]
fn variables_and_ans() {
    let mut vars = Vars::new();
    assert_eq!(eval("x = 4", &mut vars), Ok(4.0));
    assert_eq!(eval("x * 2", &mut vars), Ok(8.0));
    assert_eq!(eval("ans + 1", &mut vars), Ok(9.0));
    assert_eq!(vars["x"], 4.0);
}

#[test]
fn failed_line_keeps_ans() {
    let mut vars = Vars::new();
    eval("5", &mut vars).unwrap();
    assert!(eval("1/0", &mut vars).is_err());
    assert_eq!(vars["ans"], 5.0);
}

#[test]
fn reserved_names_cannot_be_assigned() {
    assert!(run("pi = 3").is_err());
    assert!(run("sqrt = 3").is_err());
    assert!(run("e = 1").is_err());
}

#[test]
fn errors_say_what_is_wrong() {
    assert_eq!(run("1/0"), Err("divisão por zero".into()));
    assert_eq!(run("5 % 0"), Err("módulo por zero".into()));
    assert_eq!(run("sqrt(-1)"), Err("raiz de número negativo".into()));
    assert_eq!(run("ln(0)"), Err("log de número que não é positivo".into()));
    assert_eq!(run("(1+2"), Err("falta fechar o parêntese".into()));
    assert_eq!(run("1+2)"), Err("parêntese fechando sem abrir".into()));
    assert_eq!(run("1+"), Err("a expressão terminou antes da hora".into()));
    assert_eq!(run("*3"), Err("faltou um número aqui".into()));
    assert_eq!(run("foo + 1"), Err("não conheço 'foo'".into()));
    assert_eq!(run("1 $ 2"), Err("símbolo inesperado '$'".into()));
    assert_eq!(run(""), Err("digite uma expressão".into()));
    assert_eq!(run("x ="), Err("faltou a expressão depois do =".into()));
    assert!(run("1 = 2").is_err());
    assert!(run("sqrt(1;2)").is_err());
}

#[test]
fn overflow_is_an_error_not_inf() {
    assert!(run("10^400").is_err());
    assert!(run("exp(1000)").is_err());
}

#[test]
fn big_hex_literal_does_not_panic() {
    assert!(run("0xFFFFFFFFFFFFFFFFFF").is_err());
}

#[test]
fn format_hides_float_noise() {
    assert_eq!(format_num(0.1 + 0.2), "0.3");
    assert_eq!(format_num(1.0 / 3.0), "0.333333333333");
    assert_eq!(format_num(42.0), "42");
    assert_eq!(format_num(-2.5), "-2.5");
    assert_eq!(format_num(0.0), "0");
    assert_eq!(format_num(-0.0), "0");
}

#[test]
fn format_uses_scientific_at_the_extremes() {
    assert_eq!(format_num(1e20), "1e20");
    assert_eq!(format_num(1.5e-9), "1.5e-9");
    assert_eq!(format_num(-2e16), "-2e16");
}

#[test]
fn group_thousands() {
    assert_eq!(group("1234567"), "1_234_567");
    assert_eq!(group("-1234567.25"), "-1_234_567.25");
    assert_eq!(group("999"), "999");
    assert_eq!(group("1e20"), "1e20");
    assert_eq!(group("0.5"), "0.5");
}

#[test]
fn radix_views_only_for_whole_non_negative_numbers() {
    assert_eq!(
        radix_views(255.0),
        Some(["0xFF".into(), "0b11111111".into(), "0o377".into()])
    );
    assert_eq!(radix_views(0.0).map(|v| v[0].clone()), Some("0x0".into()));
    assert_eq!(radix_views(2.5), None);
    assert_eq!(radix_views(-1.0), None);
    assert_eq!(radix_views(1e300), None);
}
