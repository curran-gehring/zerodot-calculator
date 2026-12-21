//! Live math formatting on the expression line, after Enter and on the tape.
//! A `MathLine` prints as markup: raised text inside `^{…}`, a root's argument inside `√{…}`.

use zerodot::{Angle, Calc, Editor, pretty};

fn typed(keys: &str) -> Editor {
    let mut e = Editor::new();
    for c in keys.chars() {
        e.insert_char(c);
    }
    e
}

/// The line as it looks, grey ghost brackets included.
fn live(keys: &str) -> String {
    let mut calc = Calc::new();
    let v = typed(keys).view(&mut calc, Angle::Deg, 12);
    format!("{}{}", v.expression, v.ghost)
}

/// (markup, caret level) while typing.
fn live_caret(keys: &str) -> (String, u8) {
    let mut calc = Calc::new();
    let v = typed(keys).view(&mut calc, Angle::Deg, 12);
    (v.expression.to_string(), v.caret_level)
}

#[test]
fn powers_are_raised_and_the_caret_rises_with_them() {
    assert_eq!(live("45+96+(34*3)/pi^e"), "45 + 96 + (34 × 3) ÷ π^{e}");
    assert_eq!(live("2^10+3^-1"), "2^{10} + 3^{−1}");
    assert_eq!(live_caret("2^"), ("2".into(), 1));
    assert_eq!(live_caret("2^1"), ("2^{1}".into(), 1));
    assert_eq!(live_caret("2^10+"), ("2^{10} + ".into(), 0));
    // a bracketed power drops its brackets: being raised shows what it covers
    assert_eq!(live("2^(1+2)"), "2^{1 + 2}");
    assert_eq!(live_caret("2^("), ("2".into(), 1));
    // powers of powers go up again
    assert_eq!(live("2^3^2"), "2^{3^{2}}");
    // a power that is a function keeps the function's brackets
    assert_eq!(live("2^sin(30)"), "2^{sin(30)}");
}

#[test]
fn the_caret_level_follows_the_caret_not_the_end() {
    let mut calc = Calc::new();
    let mut e = typed("2^10+1");
    e.left();
    e.left();
    // "2^10|+1": still inside the power
    let v = e.view(&mut calc, Angle::Deg, 12);
    assert_eq!(v.caret_level, 1);
    e.home();
    let v = e.view(&mut calc, Angle::Deg, 12);
    assert_eq!((v.caret, v.caret_level), (Some(0), 0));
}

#[test]
fn a_root_covers_its_argument_without_brackets() {
    assert_eq!(live("sqrt(2+2)*10"), "√{2 + 2} × 10");
    assert_eq!(live("sqrt2*10"), "√{2} × 10");
    assert_eq!(live("sq(9)"), "√{9}");
    assert_eq!(live("sqrt2^2"), "√{2^{2}}");
    // still typing inside an open root: the bar runs to the end and no ghost ) is shown
    let mut calc = Calc::new();
    let v = typed("sqrt(1+2").view(&mut calc, Angle::Deg, 12);
    assert_eq!(
        (v.expression.to_string(), v.ghost_parens),
        ("√{1 + 2}".into(), 0)
    );
    let v = typed("sqrt(").view(&mut calc, Angle::Deg, 12);
    assert_eq!(
        (v.expression.to_string(), v.ghost_parens, v.caret),
        ("√{}".into(), 0, Some(1))
    );
    // an open bracket inside an open root still gets its ghost
    let v = typed("sqrt(1+(2").view(&mut calc, Angle::Deg, 12);
    assert_eq!(
        (v.expression.to_string(), v.ghost_parens),
        ("√{1 + (2}".into(), 1)
    );
    // the root's own bracket is the outer one, not an inner group's
    let v = typed("sqrt((1+2)").view(&mut calc, Angle::Deg, 12);
    assert_eq!(
        (v.expression.to_string(), v.ghost_parens),
        ("√{(1 + 2)}".into(), 0)
    );
}

#[test]
fn inverse_trig_reads_as_a_raised_minus_one() {
    assert_eq!(live("asin(0.5)+acos(0)"), "sin^{−1}(0.5) + cos^{−1}(0)");
    assert_eq!(live("atan1"), "tan^{−1}1");
    // half-typed names stay as typed
    assert_eq!(live("as"), "as");
}

#[test]
fn numbers_get_separators_and_e_notation_becomes_times_ten() {
    assert_eq!(live("1234567*1.5E3"), "1,234,567 × 1.5 × 10^{3}");
    assert_eq!(live("12345.6789"), "12,345.6789");
    assert_eq!(live("2E-3"), "2 × 10^{−3}");
    assert_eq!(live_caret("2E"), ("2 × 10".into(), 1));
    // the caret sits after the digit it follows, separators included
    let mut calc = Calc::new();
    let mut e = typed("12345");
    e.left();
    // "12,34|5"
    assert_eq!(e.view(&mut calc, Angle::Deg, 12).caret, Some(5));
}

#[test]
fn errors_are_underlined_in_the_formatted_line() {
    let mut calc = Calc::new();
    let v = typed("1234+qz").view(&mut calc, Angle::Deg, 12);
    assert_eq!(v.expression.to_string(), "1,234 + qz");
    assert_eq!(v.error_at, Some(8..10));
}

#[test]
fn after_enter_and_on_the_tape_the_same_formatting_applies() {
    let mut calc = Calc::new();
    let mut e = typed("sqrt(2+2)*10+2^(1+2)");
    let lines = e.commit(&mut calc, Angle::Deg).unwrap();
    assert_eq!(lines[0].text, "√{2 + 2} × 10 + 2^{1 + 2}");
    assert_eq!(
        e.view(&mut calc, Angle::Deg, 12).expression,
        "√{2 + 2} × 10 + 2^{1 + 2} ="
    );

    let p = |s: &str| pretty(&calc, s, Angle::Deg).unwrap().to_string();
    assert_eq!(p("asin(0.5)"), "sin^{−1}(0.5)");
    assert_eq!(p("1.5E3*2"), "1.5 × 10^{3} × 2");
    assert_eq!(p("2^-1"), "2^{−1}");
}

#[test]
fn an_expanded_number_keeps_its_brackets_where_it_would_read_differently() {
    // 1/2E3 is 1 ÷ 2000, not (1 ÷ 2) × 1000
    assert_eq!(live("1/2E3"), "1 ÷ (2 × 10^{3})");
    assert_eq!(live("2E3^2"), "(2 × 10^{3})^{2}");
    assert_eq!(live("2E3%"), "(2 × 10^{3})%");
    // typed brackets aren't doubled, and harmless places need none
    assert_eq!(live("(2E3)^2"), "(2 × 10^{3})^{2}");
    assert_eq!(live("2E3/4"), "2 × 10^{3} ÷ 4");
    assert_eq!(live("1+2E3"), "1 + 2 × 10^{3}");

    let calc = Calc::new();
    let p = |s: &str| pretty(&calc, s, Angle::Deg).unwrap().to_string();
    assert_eq!(p("1/2E3"), "1 ÷ (2 × 10^{3})");
    assert_eq!(p("2E3^2"), "(2 × 10^{3})^{2}");
    assert_eq!(p("2E3/4"), "2 × 10^{3} ÷ 4");
}

#[test]
fn the_caret_drops_back_when_what_you_type_next_goes_on_the_line() {
    assert_eq!(live_caret("2^(3)").1, 0);
    assert_eq!(live_caret("2^sin(30)").1, 0);
    assert_eq!(live_caret("2^10").1, 1);
    assert_eq!(live_caret("2E3").1, 1);
    assert_eq!(live_caret("2^2^").1, 2);
}

#[test]
fn a_bare_function_argument_in_scientific_notation_stays_together() {
    assert_eq!(live("sin2E3"), "sin(2 × 10^{3})");
    assert_eq!(live("log1E3"), "log(1 × 10^{3})");
    // typed brackets aren't doubled
    assert_eq!(live("log(1E3)"), "log(1 × 10^{3})");
}

#[test]
fn the_caret_stays_inside_an_expanded_number_it_is_still_extending() {
    // at the end, the closing bracket is a grey ghost after the caret
    let mut calc = Calc::new();
    let v = typed("1/2E3").view(&mut calc, Angle::Deg, 12);
    assert_eq!(v.expression.to_string(), "1 ÷ (2 × 10^{3}");
    assert_eq!((v.ghost_parens, v.caret_level), (1, 1));
    assert_eq!(v.caret, Some(v.expression.len()));
    // in the middle, the caret sits before the generated bracket
    let mut e = typed("1/2E3+1");
    e.left();
    e.left();
    let v = e.view(&mut calc, Angle::Deg, 12);
    assert_eq!(v.expression.to_string(), "1 ÷ (2 × 10^{3}) + 1");
    assert_eq!((v.caret, v.caret_level), (Some(12), 1));
}

#[test]
fn a_root_inside_brackets_keeps_its_own_sign() {
    assert_eq!(live("(sqrt2)^2"), "(√{2})^{2}");
    assert_eq!(live("2^(sqrt4)"), "2^{√{4}}");
    assert_eq!(live("3(sq(9))"), "3(√{9})");
}

#[test]
fn ghost_brackets_sit_at_the_level_of_what_they_close() {
    let mut calc = Calc::new();
    let v = typed("2^sin(30").view(&mut calc, Angle::Deg, 12);
    assert_eq!(v.expression.to_string(), "2^{sin(30}");
    assert_eq!(v.ghost.to_string(), "^{)}");
    // the innermost closes first
    let v = typed("(1+2^(3+sin(4").view(&mut calc, Angle::Deg, 12);
    assert_eq!(v.ghost.to_string(), "^{)})");
}

#[test]
fn a_root_right_after_an_expanded_number_is_drawn_on_its_own_sign() {
    assert_eq!(live("1/2E3sqrt4"), "1 ÷ (2 × 10^{3})√{4}");
}

#[test]
fn a_half_typed_expanded_number_still_shows_its_closing_ghost() {
    assert_eq!(live("1/2E"), "1 ÷ (2 × 10)");
    assert_eq!(live_caret("1/2E").1, 1);
}

#[test]
fn a_bare_function_argument_that_is_more_than_a_number_gets_brackets() {
    assert_eq!(live("log1E1^2"), "log((1 × 10^{1})^{2})");
    assert_eq!(live("sin2^2"), "sin(2^{2})");
    assert_eq!(live("sin-30"), "sin(−30)");
    // a plain number or name needs none
    assert_eq!(live("sin30"), "sin30");
    assert_eq!(live("sinpi"), "sinπ");
}

#[test]
fn a_root_bar_covers_a_generated_bracket_at_its_end() {
    assert_eq!(live("sqrtsin2E3+1"), "√{sin(2 × 10^{3})} + 1");
    assert_eq!(live("sqrt-2E3+1"), "√{−(2 × 10^{3})} + 1");
}

#[test]
fn generated_and_typed_ghosts_close_innermost_first() {
    let mut calc = Calc::new();
    let v = typed("sin2^sin(3").view(&mut calc, Angle::Deg, 12);
    assert_eq!(v.expression.to_string(), "sin(2^{sin(3}");
    assert_eq!(v.ghost.to_string(), "^{)})");
}

#[test]
fn a_root_bar_stops_before_brackets_that_belong_outside_it() {
    assert_eq!(live("sin-sqrt4+1"), "sin(−√{4}) + 1");
    assert_eq!(live("sin2^sqrt4+1"), "sin(2^{√{4}}) + 1");
    // but covers the ones inside it
    assert_eq!(live("sqrtsin2E3+1"), "√{sin(2 × 10^{3})} + 1");
}

#[test]
fn a_root_ending_the_line_leaves_its_inner_ghosts_after_the_bar() {
    let mut calc = Calc::new();
    let v = typed("sqrtsin2E3").view(&mut calc, Angle::Deg, 12);
    assert_eq!(v.expression.to_string(), "√{sin(2 × 10^{3}}");
    assert_eq!(v.ghost.to_string(), ")");
}

#[test]
fn a_bracket_opening_at_a_hidden_letter_is_still_drawn() {
    assert_eq!(live("sinasin(0.5)^2+1"), "sin(sin^{−1}(0.5)^{2}) + 1");
    assert_eq!(live("sinasin(0.5)^2"), "sin(sin^{−1}(0.5)^{2})");
}
