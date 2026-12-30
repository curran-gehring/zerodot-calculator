//! Typing, committing and the paper tape.

use zerodot::{Angle, Calc, Editor, TapeSym, pretty};

fn typed(keys: &str) -> Editor {
    let mut e = Editor::new();
    for c in keys.chars() {
        e.insert_char(c);
    }
    e
}

#[test]
fn ascii_operators_and_names_become_math_symbols_as_you_type() {
    assert_eq!(typed("2*3/4-1").text(), "2×3÷4−1");
    assert_eq!(typed("2pi").text(), "2π");
    assert_eq!(typed("sqrt2").text(), "√2");
    // sq is left as typed (it may still become sqrt) and reads as √ after Enter
    assert_eq!(typed("sq(9").text(), "sq(9");
    assert_eq!(typed("SIN(30").text(), "sin(30");
    assert_eq!(typed("asin(1").text(), "asin(1");
}

#[test]
fn the_expression_line_spaces_binary_operators_but_not_signs() {
    let mut calc = Calc::new();
    let mut e = typed("sqrt2*pi^2+sin(30");
    let v = e.view(&mut calc, Angle::Deg, 12);
    assert_eq!(v.expression, "√{2} × π^{2} + sin(30");
    assert_eq!(v.caret, Some(v.expression.len()));

    let mut e = typed("-2*(-3)-4");
    let v = e.view(&mut calc, Angle::Deg, 12);
    assert_eq!(v.expression, "−2 × (−3) − 4");

    // caret and error positions follow the spacing
    let mut e = typed("1+2");
    e.left();
    let v = e.view(&mut calc, Angle::Deg, 12);
    assert_eq!(v.caret, Some(4)); // "1 + |2"
    let mut e = typed("1+qz");
    let v = e.view(&mut calc, Angle::Deg, 12);
    assert_eq!(v.expression, "1 + qz");
    assert_eq!(v.error_at, Some(4..6));
}

fn commit_text(e: &mut Editor, calc: &mut Calc) -> String {
    e.commit(calc, Angle::Deg).unwrap();
    e.view(calc, Angle::Deg, 16).result
}

#[test]
fn chaining_uses_the_exact_answer_not_its_digits() {
    let mut calc = Calc::new();
    // a negative answer raised to a power is the answer squared, not minus its square
    let mut e = typed("0-2");
    commit_text(&mut e, &mut calc);
    for c in "^2".chars() {
        e.insert_char(c);
    }
    assert_eq!(e.view(&mut calc, Angle::Deg, 12).expression, "(−2)^{2}");
    assert_eq!(commit_text(&mut e, &mut calc), "4");

    // no precision is lost by continuing from 1/3
    let mut e = typed("1/3");
    commit_text(&mut e, &mut calc);
    for c in "*3-1".chars() {
        e.insert_char(c);
    }
    assert_eq!(commit_text(&mut e, &mut calc), "0");

    // the answer shows as its number, and backspace removes it whole
    let mut e = typed("1250+250");
    commit_text(&mut e, &mut calc);
    e.insert_char('+');
    assert_eq!(e.view(&mut calc, Angle::Deg, 12).expression, "1,500 + ");
    e.backspace();
    e.backspace();
    assert_eq!(e.text(), "");
}

#[test]
fn the_tape_shows_a_chained_answer_as_its_number() {
    let mut calc = Calc::new();
    let mut e = typed("1000+500");
    e.commit(&mut calc, Angle::Deg).unwrap();
    for c in "*2".chars() {
        e.insert_char(c);
    }
    let lines = e.commit(&mut calc, Angle::Deg).unwrap();
    assert_eq!(lines[0].text, "1,500 × 2");
    assert_eq!(e.view(&mut calc, Angle::Deg, 12).expression, "1,500 × 2 =");
}

#[test]
fn an_uppercase_e_after_digits_is_an_exponent() {
    let mut calc = Calc::new();
    let mut e = typed("1E3");
    assert_eq!(e.text(), "1E3");
    assert_eq!(commit_text(&mut e, &mut calc), "1,000");
    let mut e = typed("2E-2");
    assert_eq!(commit_text(&mut e, &mut calc), "0.02");
    // a lowercase e is always the constant
    assert_eq!(typed("2e").text(), "2e");
    // an unfinished exponent is incomplete, not an error
    let v = typed("2E").view(&mut calc, Angle::Deg, 12);
    assert_eq!(v.error_at, None);
}

#[test]
fn sign_and_clear_entry_treat_scientific_numbers_as_one_number() {
    let mut calc = Calc::new();
    let mut e = typed("1E3");
    e.negate();
    assert_eq!(e.text(), "−1E3");
    assert_eq!(commit_text(&mut e, &mut calc), "−1,000");
    let mut e = typed("5+2E-3");
    e.negate();
    assert_eq!(e.text(), "5+−2E−3");
    let mut e = typed("5+2E-3");
    e.clear_entry();
    assert_eq!(e.text(), "5+");
    let mut e = typed("5+2E");
    e.clear_entry();
    assert_eq!(e.text(), "5+");
    // with the caret between the E and its sign
    let mut e = typed("π2E-3");
    e.left();
    e.left();
    e.negate();
    assert_eq!(e.text(), "π(−2E−3)");
}

#[test]
fn an_answer_next_to_a_number_shows_the_multiplication() {
    let mut calc = Calc::new();
    let mut e = typed("2");
    commit_text(&mut e, &mut calc);
    e.insert_char('+');
    e.backspace();
    e.insert_char('3');
    assert_eq!(e.view(&mut calc, Angle::Deg, 12).expression, "2 × 3");
    assert_eq!(commit_text(&mut e, &mut calc), "6");
}

#[test]
fn an_answer_after_a_function_name_is_its_argument() {
    let mut calc = Calc::new();
    let mut e = typed("2");
    commit_text(&mut e, &mut calc);
    e.insert_char('+');
    e.backspace();
    e.home();
    for c in "sin".chars() {
        e.insert_char(c);
    }
    assert_eq!(e.view(&mut calc, Angle::Deg, 12).expression, "sin2");
    // a constant before the answer still multiplies it
    let mut e = typed("2");
    commit_text(&mut e, &mut calc);
    e.insert_char('+');
    e.backspace();
    e.home();
    e.insert_char('e');
    assert_eq!(e.view(&mut calc, Angle::Deg, 12).expression, "e × 2");
}

#[test]
fn a_minus_after_percent_is_subtraction() {
    let mut calc = Calc::new();
    let mut e = typed("5%-2");
    assert_eq!(e.view(&mut calc, Angle::Deg, 12).expression, "5% − 2");
    e.negate();
    assert_eq!(e.text(), "5%−−2");
    assert_eq!(e.view(&mut calc, Angle::Deg, 12).expression, "5% − −2");
}

#[test]
fn negating_a_factor_written_beside_another_keeps_the_product() {
    let mut calc = Calc::new();
    let mut e = typed("π2");
    e.negate();
    assert_eq!(e.text(), "π(−2)");
    e.negate();
    assert_eq!(e.text(), "π2", "a second ± undoes the first");
    e.negate();
    assert!(commit_text(&mut e, &mut calc).starts_with("−6.28318"));
    // after an operator the sign goes straight on
    let mut e = typed("3×2");
    e.negate();
    assert_eq!(e.text(), "3×−2");
}

#[test]
fn f9_on_a_number_beside_the_answer_negates_only_that_number() {
    let mut calc = Calc::new();
    let mut e = typed("2");
    commit_text(&mut e, &mut calc);
    e.insert_char('+');
    e.backspace();
    for c in "3^2".chars() {
        e.insert_char(c);
    }
    e.left();
    e.left();
    e.negate();
    assert_eq!(e.view(&mut calc, Angle::Deg, 12).expression, "2 × (−3)^{2}");
    assert_eq!(commit_text(&mut e, &mut calc), "18");
}

#[test]
fn the_answer_placeholder_cannot_be_pasted() {
    let mut e = Editor::new();
    assert!(!e.paste("\u{E000}+1"));
}

#[test]
fn ghost_parens_count_unclosed_opens() {
    assert_eq!(typed("sin(30").ghost_parens(), 1);
    assert_eq!(typed("((1+2)").ghost_parens(), 1);
    assert_eq!(typed("(1)").ghost_parens(), 0);
}

#[test]
fn caret_editing() {
    let mut e = typed("123");
    e.left();
    e.backspace();
    assert_eq!(e.text(), "13");
    e.home();
    e.insert_char('9');
    assert_eq!(e.text(), "913");
    assert_eq!(e.caret(), 1);
    e.end();
    e.backspace();
    assert_eq!(e.text(), "91");
}

#[test]
fn backspace_removes_a_whole_name() {
    let mut e = typed("2+sin");
    e.backspace();
    assert_eq!(e.text(), "2+");
}

#[test]
fn clear_entry_drops_the_trailing_number() {
    let mut e = typed("12+345");
    e.clear_entry();
    assert_eq!(e.text(), "12+");
}

#[test]
fn negate_toggles_the_number_at_the_caret() {
    let mut e = typed("12+5");
    e.negate();
    assert_eq!(e.text(), "12+−5");
    e.negate();
    assert_eq!(e.text(), "12+5");
    let mut e = typed("7");
    e.negate();
    assert_eq!(e.text(), "−7");
}

#[test]
fn enter_commits_and_the_next_key_decides_whether_to_chain() {
    let mut calc = Calc::new();
    let mut e = typed("1250+340.50-86.25");
    let lines = e.commit(&mut calc, Angle::Deg).unwrap();
    assert_eq!(e.view(&mut calc, Angle::Deg, 12).result, "1,504.25");
    assert_eq!(
        e.view(&mut calc, Angle::Deg, 12).expression,
        "1,250 + 340.50 − 86.25 ="
    );
    // adding-machine tape: each entry with its sign, then the total with the item count
    let shown: Vec<(String, TapeSym)> = lines.iter().map(|l| (l.text.to_string(), l.sym)).collect();
    assert_eq!(
        shown,
        vec![
            ("1,250".into(), TapeSym::Plus),
            ("340.50".into(), TapeSym::Plus),
            ("86.25".into(), TapeSym::Minus),
            ("1,504.25".into(), TapeSym::Total),
        ]
    );
    assert_eq!(lines[3].count, Some(3));
    // clicking a subtracted entry reuses it with its sign
    assert_eq!(lines[2].reuse.as_deref(), Some("-86.25"));
    assert_eq!(lines[0].reuse.as_deref(), Some("1250"));
    assert_eq!(lines[3].reuse.as_deref(), Some("1504.25"));

    // an operator continues from the result (held exactly, shown as its number)
    e.insert_char('*');
    assert_eq!(e.view(&mut calc, Angle::Deg, 12).expression, "1,504.25 × ");
    // a digit starts fresh
    let mut e2 = typed("2+2");
    e2.commit(&mut calc, Angle::Deg).unwrap();
    e2.insert_char('5');
    assert_eq!(e2.text(), "5");
}

#[test]
fn other_expressions_print_as_one_line_and_the_total() {
    let mut calc = Calc::new();
    let mut e = typed("sqrt2*pi^2+sin(30");
    let lines = e.commit(&mut calc, Angle::Deg).unwrap();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].text, "√{2} × π^{2} + sin(30°)");
    assert_eq!(lines[0].sym, TapeSym::None);
    assert_eq!(lines[1].sym, TapeSym::Total);
    assert_eq!(lines[1].count, None);
}

#[test]
fn negative_totals_are_flagged_for_red() {
    let mut calc = Calc::new();
    let mut e = typed("980-1192.40");
    let lines = e.commit(&mut calc, Angle::Deg).unwrap();
    assert_eq!(lines.last().unwrap().text, "−212.40");
    assert!(lines.last().unwrap().negative);
}

#[test]
fn a_failed_commit_keeps_the_text() {
    let mut calc = Calc::new();
    let mut e = typed("1/0");
    assert!(e.commit(&mut calc, Angle::Deg).is_err());
    assert_eq!(e.text(), "1÷0");
}

#[test]
fn live_preview_keeps_the_last_good_answer_while_the_expression_is_unfinished() {
    let mut calc = Calc::new();
    let mut e = typed("12+3");
    assert_eq!(e.view(&mut calc, Angle::Deg, 12).result, "15");
    e.insert_char('+');
    let v = e.view(&mut calc, Angle::Deg, 12);
    assert_eq!(v.result, "15");
    assert!(v.preview);
    assert_eq!(v.error_at, None);
}

#[test]
fn result_at_reformats_the_current_answer_to_fewer_digits() {
    let mut calc = Calc::new();
    let mut e = typed("1/3");
    e.view(&mut calc, Angle::Deg, 16);
    assert_eq!(e.result_at(&mut calc, 4), "0.3333");
    e.commit(&mut calc, Angle::Deg).unwrap();
    assert_eq!(e.result_at(&mut calc, 6), "0.333333");
    assert_eq!(Editor::new().result_at(&mut calc, 6), "0");
}

#[test]
fn a_result_too_large_to_hold_says_so() {
    let mut calc = Calc::new();
    let mut e = typed("10^10^10^10");
    let v = e.view(&mut calc, Angle::Deg, 12);
    assert_eq!(v.message, Some("Too large"));
    assert!(e.commit(&mut calc, Angle::Deg).is_err());
    // an ordinary expression has no message
    assert_eq!(typed("2+2").view(&mut calc, Angle::Deg, 12).message, None);
}

#[test]
fn paste_accepts_numbers_with_separators_and_rejects_junk() {
    let mut e = Editor::new();
    assert!(e.paste("$1,234.50"));
    assert_eq!(e.text(), "1234.50");
    assert!(!e.paste("rm -rf"));
    assert_eq!(e.text(), "1234.50");
}

#[test]
fn pretty_prints_the_committed_expression() {
    let calc = Calc::new();
    let p = |s: &str| pretty(&calc, s, Angle::Deg).unwrap().to_string();
    assert_eq!(p("2^10"), "2^{10}");
    assert_eq!(p("2^0.5"), "2^{0.5}");
    assert_eq!(p("2^(1+2)"), "2^{1 + 2}");
    assert_eq!(p("3(4+1)"), "3(4 + 1)");
    assert_eq!(p("2pi"), "2π");
    assert_eq!(p("sqrt(2+2)"), "√{2 + 2}");
    assert_eq!(p("(2+3)*4"), "(2 + 3) × 4");
    assert_eq!(p("2-(3-4)"), "2 − (3 − 4)");
    assert_eq!(p("-2^2"), "−2^{2}");
    assert_eq!(p("(-2)^2"), "(−2)^{2}");
    assert_eq!(p("200+10%"), "200 + 10%");
    // grouping that changes a percent's base is kept
    assert_eq!(p("100+(200+10%)"), "100 + (200 + 10%)");
    assert_eq!(p("100+(200+10%+5)"), "100 + (200 + 10% + 5)");
    assert_eq!(p("100+(200+5)"), "100 + 200 + 5");
    assert_eq!(p("100+(10%+1)"), "100 + (10% + 1)");
    assert_eq!(p("100+(-10%+1)"), "100 + (−10% + 1)");
    assert_eq!(p("100+(-(-10%)+1)"), "100 + (−−10% + 1)");
    // a √ followed by % or a power keeps its own brackets
    assert_eq!(p("sqrt(4)%"), "(√{4})%");
    assert_eq!(p("100+sqrt(4)%"), "100 + (√{4})%");
    assert_eq!(p("sqrt(2)^2"), "(√{2})^{2}");
    assert_eq!(p("2sqrt9"), "2√{9}");
    assert_eq!(p("sqrt(2^2)"), "√{2^{2}}");
    assert_eq!(p("sq(9)"), "√{9}");
    // a negative factor written beside another keeps its brackets
    assert_eq!(p("2(-3)"), "2(−3)");
    assert_eq!(p("2pi^2"), "2π^{2}");
    assert_eq!(
        pretty(&calc, "sin(pi/6)", Angle::Rad).unwrap(),
        "sin(π ÷ 6)"
    );
}

#[test]
fn repeat_equals_reuses_outer_operation_and_prints_each_result() {
    let mut calc = Calc::new();
    for (input, expected) in [
        ("5*2", ["10", "20", "40"]),
        ("2+3*4", ["14", "26", "38"]),
        ("100+10%", ["110", "121", "133.1"]),
        ("8/2", ["4", "2", "1"]),
        ("2-3", ["-1", "-4", "-7"]),
    ] {
        let mut e = typed(input);
        for answer in expected {
            let lines = e.commit(&mut calc, Angle::Deg).unwrap();
            assert_eq!(lines.last().unwrap().reuse.as_deref(), Some(answer));
        }
        e.insert_char('7');
        e.commit(&mut calc, Angle::Deg).unwrap();
        assert!(e.commit(&mut calc, Angle::Deg).unwrap().is_empty());
    }
}

#[test]
fn copy_uses_plain_unformatted_numbers() {
    let mut calc = Calc::new();
    let mut e = typed("30000*260");
    assert_eq!(
        e.answer_plain(&mut calc, Angle::Deg).as_deref(),
        Some("7800000")
    );
    e.commit(&mut calc, Angle::Deg).unwrap();
    assert_eq!(
        e.answer_plain(&mut calc, Angle::Deg).as_deref(),
        Some("7800000")
    );
}

#[test]
fn repeated_equals_does_not_reprint_a_conversion_or_single_value() {
    for input in ["3 kg to lb", "sqrt(9)", "123"] {
        let mut e = typed(input);
        let mut calc = Calc::new();
        e.commit(&mut calc, Angle::Deg).unwrap();
        let answer = e.answer_plain(&mut calc, Angle::Deg);
        assert!(e.commit(&mut calc, Angle::Deg).unwrap().is_empty());
        assert_eq!(answer, e.answer_plain(&mut calc, Angle::Deg));
    }
}
