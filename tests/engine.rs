//! Behaviour of the math engine: what a typed expression evaluates to and how results print.

use zerodot::{Angle, Calc, CalcError};

fn ev(src: &str) -> String {
    ev_in(src, Angle::Deg)
}

fn ev_in(src: &str, angle: Angle) -> String {
    let mut c = Calc::new();
    let n = c
        .eval(src, angle)
        .unwrap_or_else(|e| panic!("{src}: {e:?}"));
    c.format_plain(&n)
}

fn err(src: &str) -> CalcError {
    let mut c = Calc::new();
    c.eval(src, Angle::Deg).expect_err(src)
}

/// `shown` has at least `digits` significant digits and is `want` correctly rounded to them.
fn assert_close(shown: &str, want: f64, digits: usize) {
    let sig = shown
        .trim_start_matches(['-', '0', '.'])
        .replace('.', "")
        .len();
    assert!(sig >= digits, "{shown}: only {sig} digits");
    let got: f64 = shown.parse().unwrap();
    let half_ulp = 0.5 * 10f64.powi(want.abs().log10().floor() as i32 - sig as i32 + 1);
    assert!(
        (got - want).abs() <= half_ulp * 1.000001,
        "{shown} vs {want}"
    );
}

#[test]
fn decimal_results_are_exact_where_people_expect_them() {
    assert_eq!(ev("0.1+0.2"), "0.3");
    assert_eq!(ev("0.3-0.1-0.2"), "0");
    assert_eq!(ev("1/3*3"), "1");
    assert_eq!(ev("1504.25*7%"), "105.2975");
}

#[test]
fn exact_results_are_never_snapped_to_zero() {
    assert_eq!(ev("(2^300+1)-2^300"), "1");
    assert_eq!(ev("(2^100+3)-2^100"), "3");
}

#[test]
fn small_real_differences_survive_cancellation() {
    assert_eq!(ev("(1+1E-90)-1"), "1E-90");
    assert_eq!(ev("(1/3+1E-80)-1/3"), "1E-80");
    assert_eq!(ev("200+1E-90%-200"), "2E-90"); // 1E-90 percent of 200
    // the error a sum carries is its inputs' own, not a fraction of the larger one
    assert_eq!(ev("(2^400+0.1)-2^400"), "0.1");
    assert_eq!(ev("(1E50+0.3)-1E50-0.1-0.2"), "0");
    // a zero carrying uncertainty doesn't swallow a value added to it later
    assert_eq!(ev("0.1-0.1+1E-100"), "1E-100");
    assert_eq!(ev("(0.1-0.1+1E-100)*1E100"), "1");
    // equal values cancel exactly, so nothing uncertain is carried forward
    assert_eq!(ev("(0.1-0.1+2^-400)*2^400-0.75"), "0.25");
    // error bounds follow each function's own sensitivity
    assert_eq!(
        ev("ln(1.0000000000000000000000000000000000000001)-ln(1+1E-40)"),
        "0"
    );
    assert_eq!(ev("(0.3-0.1-0.2)^0-0.75"), "0.25");
    assert_eq!(ev("(sqrt(0.3-0.1-0.2)+1)-0.75"), "0.25");
    // only the digits the error bound vouches for are shown, and they are right
    assert_close(&ev("(log(10+1E-84)-1)*1E84"), 0.04342944819032518, 8);
    assert_eq!(ev("1^(1E200)+0.01-1"), "0.01");
    // a computed whole power of a negative base
    assert_eq!(ev("(-8)^log(1000)"), "-512");
    assert_eq!(ev("log(1000)-3"), "0");
    assert_eq!(ev("asin(1)-90"), "0");
    // while decimal rounding noise still cancels to zero
    assert_eq!(ev("0.3-0.1-0.2"), "0");
    assert_eq!(ev("0.1*3-0.3"), "0");
    assert_eq!(ev("1.1+2.2-3.3"), "0");
}

#[test]
fn precedence_and_associativity() {
    assert_eq!(ev("2+3*4"), "14");
    assert_eq!(ev("2^3^2"), "512");
    assert_eq!(ev("-2^2"), "-4");
    assert_eq!(ev("2^-1"), "0.5");
    assert_eq!(ev("(2+3)*4"), "20");
    assert_eq!(ev("10-4-3"), "3");
    assert_eq!(ev("12/4/3"), "1");
}

#[test]
fn pretty_operators_are_accepted() {
    assert_eq!(ev("6 × 7"), "42");
    assert_eq!(ev("84 ÷ 2"), "42");
    assert_eq!(ev("50 − 8"), "42");
}

#[test]
fn constants_and_roots() {
    assert_eq!(ev("pi").get(..12).unwrap(), "3.1415926535");
    assert_eq!(ev("π"), ev("pi"));
    assert_eq!(ev("e").get(..12).unwrap(), "2.7182818284");
    assert_eq!(ev("sqrt(9)"), "3");
    assert_eq!(ev("√16"), "4");
    assert_eq!(ev("√2^2"), "2");
    assert_eq!(ev("sqrt(2)*sqrt(2)"), "2");
    // sq is short for sqrt
    assert_eq!(ev("sq(9)"), "3");
    assert_eq!(ev("sq9"), "3");
    assert_eq!(ev("2sq(16)"), "8");
    assert_eq!(ev("SQ(25)"), "5");
}

#[test]
fn implicit_multiplication() {
    assert_eq!(ev("2π"), ev("2*pi"));
    assert_eq!(ev("3(4+1)"), "15");
    assert_eq!(ev("(1+2)(3+4)"), "21");
    assert_eq!(ev("2sin(30)"), "1");
    assert_eq!(ev("2√9"), "6");
}

#[test]
fn trig_in_degrees_is_exact_at_the_usual_angles() {
    assert_eq!(ev("sin(30)"), "0.5");
    assert_eq!(ev("cos(90)"), "0");
    assert_eq!(ev("cos(60)"), "0.5");
    assert_eq!(ev("sin(180)"), "0");
    assert_eq!(ev("sin(-90)"), "-1");
    assert_eq!(ev("tan(45)"), "1");
    assert_eq!(ev("cos(720)"), "1");
    assert_eq!(ev("asin(1)"), "90");
    assert_eq!(ev("atan(1)"), "45");
    assert_eq!(ev("sin30"), "0.5");
}

#[test]
fn trig_in_radians() {
    assert_eq!(ev_in("sin(pi)", Angle::Rad), "0");
    assert_eq!(ev_in("cos(pi)", Angle::Rad), "-1");
    assert_eq!(ev_in("sin(pi/6)", Angle::Rad), "0.5");
    assert_eq!(ev_in("acos(-1)", Angle::Rad), ev("pi"));
}

#[test]
fn tiny_trig_results_are_kept_but_noise_at_multiples_of_pi_is_not() {
    assert_eq!(ev_in("sin(1E-100)", Angle::Rad), "1E-100");
    assert_eq!(ev_in("tan(1E-90)", Angle::Rad), "1E-90");
    assert_eq!(ev_in("sin(1E-100)", Angle::Deg).get(..6).unwrap(), "1.7453");
    assert_eq!(ev_in("sin(1000pi)", Angle::Rad), "0");
    assert_eq!(ev_in("cos(pi/2)", Angle::Rad), "0");
    // an offset bigger than π's rounding is real
    assert_eq!(ev_in("sin(pi+1E-90)*1E90", Angle::Rad), "-1");
}

#[test]
fn huge_radian_arguments_keep_their_values() {
    let mut c = Calc::new();
    for f in ["sin", "cos", "tan"] {
        let src = format!("{f}(2^300)");
        let v = c
            .eval(&src, Angle::Rad)
            .unwrap_or_else(|e| panic!("{src}: {e:?}"));
        assert_ne!(c.format_plain(&v), "0", "{src}");
    }
}

#[test]
fn tiny_angles_survive_in_degrees() {
    assert_eq!(ev("sin(-1E-100)").get(..9).unwrap(), "-1.745329");
    assert_eq!(ev("asin(1E-100)").get(..11).unwrap(), "5.729577951");
    assert_eq!(ev("atan(1E-100)").get(..11).unwrap(), "5.729577951");
    // exact answers stay exact
    assert_eq!(ev("acos(1)"), "0");
    assert_eq!(ev("log(1)"), "0");
    assert_eq!(ev("sin(-450)"), "-1");
    assert_eq!(ev("cos(-360)"), "1");
    assert_eq!(ev("sin(-30)"), "-0.5");
}

#[test]
fn huge_whole_angles_reduce_exactly_in_degrees() {
    // 2^400 mod 360 = 16
    assert_eq!(ev("sin(2^400)"), ev("sin(16)"));
    // 2^300 + 314 fits in 320 bits exactly and is 90 more than a whole number of turns
    assert_eq!(ev("cos(2^300+314)"), "0");
    assert_eq!(ev("sin(-(2^400))"), ev("sin(-16)"));
}

#[test]
fn logs_and_powers() {
    assert_eq!(ev("ln(e)"), "1");
    assert_eq!(ev("log(1000)"), "3");
    assert_eq!(ev("(-8)^3"), "-512");
    assert_eq!(ev("(-2)^2"), "4");
    assert_eq!(ev("0^0"), "1");
    assert_eq!(ev("2^100"), "1267650600228229401496703205376");
    // parity of an exponent wider than the working precision
    assert_eq!(ev("(-1)^(2^400+1)"), "-1");
    assert_eq!(ev("(-1)^(2^400)"), "1");
}

#[test]
fn percent_follows_desk_calculator_rules() {
    assert_eq!(ev("200+10%"), "220");
    assert_eq!(ev("200-10%"), "180");
    assert_eq!(ev("50%"), "0.5");
    assert_eq!(ev("200*10%"), "20");
    // a negated percent is still a percent of the base
    assert_eq!(ev("200+-10%"), "180");
    assert_eq!(ev("200--10%"), "220");
    assert_eq!(ev("200+-(-10%)"), "220");
    assert_eq!(ev("200+---10%"), "180");
}

#[test]
fn missing_closing_parens_are_supplied() {
    assert_eq!(ev("√2 × π^2 + sin(30").get(..13).unwrap(), "14.4577283992");
    assert_eq!(ev("((1+2"), "3");
}

#[test]
fn scientific_notation_round_trips() {
    assert_eq!(ev("1.5E+3"), "1500");
    assert_eq!(ev("2E-2"), "0.02");
    assert_eq!(ev("2e"), ev("2*e"));
}

#[test]
fn errors_point_at_the_problem() {
    assert!(matches!(err(""), CalcError::Empty));
    assert!(matches!(err("1/0"), CalcError::DivideByZero { at } if at == (2..3)));
    assert!(matches!(err("sqrt(-1)"), CalcError::Domain { .. }));
    assert!(matches!(err("ln(0)"), CalcError::Domain { .. }));
    assert!(matches!(err("tan(90)"), CalcError::Domain { .. }));
    assert!(matches!(err("asin(2)"), CalcError::Domain { .. }));
    assert!(matches!(err("(-8)^0.5"), CalcError::Domain { .. }));
    assert!(matches!(err("qz(4)"), CalcError::UnknownName { at } if at == (0..2)));
    assert!(matches!(err("1.2.3"), CalcError::Syntax { at } if at == (3..4)));
    assert!(matches!(err("2+"), CalcError::Incomplete));
    assert!(matches!(err("2)"), CalcError::Syntax { at } if at == (1..2)));
    assert!(matches!(err("2,5"), CalcError::Syntax { at } if at == (1..2)));
}

#[test]
fn digits_beyond_the_error_bound_are_not_shown() {
    let mut c = Calc::new();
    let n = c.eval("(log(10+1E-84)-1)*1E84", Angle::Deg).unwrap();
    let s = c.format_display(&n, 16);
    assert!(s.len() < 16, "{s}");
    assert_close(&s, 0.04342944819032518, 8);
    // exact and well-known values keep all their digits
    let n = c.eval("1/3", Angle::Deg).unwrap();
    assert_eq!(c.format_display(&n, 16), "0.3333333333333333");
    let n = c.eval("0.1+0.2", Angle::Deg).unwrap();
    assert_eq!(c.format_plain(&n), "0.3");
}

#[test]
fn display_format_groups_and_rounds() {
    let mut c = Calc::new();
    let n = c.eval("1504.25", Angle::Deg).unwrap();
    assert_eq!(c.format_display(&n, 12), "1,504.25");
    let n = c.eval("√2 × π^2 + sin(30)", Angle::Deg).unwrap();
    assert_eq!(c.format_display(&n, 12), "14.4577283993");
    let n = c.eval("-212.4", Angle::Deg).unwrap();
    assert_eq!(c.format_display(&n, 12), "−212.4");
    let n = c.eval("2^100", Angle::Deg).unwrap();
    assert_eq!(c.format_display(&n, 12), "1.26765060023E+30");
    let n = c.eval("1/3", Angle::Deg).unwrap();
    assert_eq!(c.format_display(&n, 8), "0.33333333");
    let n = c.eval("0.00000012", Angle::Deg).unwrap();
    assert_eq!(c.format_display(&n, 12), "1.2E-7");
    let n = c.eval("999999999999.6", Angle::Deg).unwrap();
    assert_eq!(c.format_display(&n, 12), "1E+12");
    let n = c.eval("0", Angle::Deg).unwrap();
    assert_eq!(c.format_display(&n, 12), "0");
}

#[test]
fn plain_format_is_reparseable() {
    let mut c = Calc::new();
    for src in ["2^100", "1/3", "-0.00000012", "pi*1E+40"] {
        let n = c.eval(src, Angle::Deg).unwrap();
        let s = c.format_plain(&n);
        let back = c.eval(&s, Angle::Deg).unwrap();
        assert_eq!(c.format_plain(&back), s, "{src}");
    }
}
