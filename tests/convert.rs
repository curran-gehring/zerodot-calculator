//! Unit conversions and date spans, typed as text: "3.4 kg to lb", "dec 3, 2025 to aug 4, 2027".

use zerodot::dates::Date;
use zerodot::{Angle, Calc, Editor, TapeSym};

const TODAY: Date = Date {
    year: 2026,
    month: 12,
    day: 21,
};

fn typed(keys: &str) -> Editor {
    let mut e = Editor::new();
    e.set_today(TODAY);
    for c in keys.chars() {
        e.insert_char(c);
    }
    e
}

/// (answer, unit) as the display shows them.
fn answer(keys: &str) -> (String, Option<String>) {
    let mut calc = Calc::new();
    let v = typed(keys).view(&mut calc, Angle::Deg, 12);
    assert_eq!(v.error_at, None, "{keys}: {:?}", v.expression.to_string());
    (v.result, v.unit)
}

fn conv(keys: &str) -> (String, String) {
    let (r, u) = answer(keys);
    (r, u.unwrap_or_else(|| panic!("{keys}: no unit")))
}

#[test]
fn the_three_examples() {
    assert_eq!(
        conv("4356 kcal/lb to kcal/kg"),
        ("9,603.33614077".into(), "kcal/kg".into())
    );
    assert_eq!(conv("340 ppm to lb/ton"), ("0.68".into(), "lb/ton".into()));
    assert_eq!(conv("3.4 kg to lb"), ("7.49571691429".into(), "lb".into()));
}

#[test]
fn other_conversions() {
    assert_eq!(conv("100 bu corn to ton"), ("2.8".into(), "ton".into()));
    assert_eq!(conv("1 ton in lb"), ("2,000".into(), "lb".into()));
    assert_eq!(conv("(40*50) lb to kg"), ("907.18474".into(), "kg".into()));
    assert_eq!(conv("12 in in cm"), ("30.48".into(), "cm".into()));
    assert_eq!(conv("70 f to c"), ("21.1111111111".into(), "°C".into()));
    assert_eq!(conv("-40 f to c"), ("−40".into(), "°C".into()));
    assert_eq!(conv("0 c to f"), ("32".into(), "°F".into()));
    assert_eq!(
        conv("1 mcal/lb to kcal/kg"),
        ("2,204.62262185".into(), "kcal/kg".into())
    );
    assert_eq!(conv("0.5 to %"), ("50".into(), "%".into()));
    assert_eq!(conv("2 lb/ton to ppm"), ("1,000".into(), "ppm".into()));
}

#[test]
fn ordinary_math_is_untouched() {
    assert_eq!(answer("2+3"), ("5".into(), None));
    let mut calc = Calc::new();
    let v = typed("2 + 3").view(&mut calc, Angle::Deg, 12);
    assert_eq!(v.expression, "2 + 3");
    assert_eq!(v.result, "5");
}

#[test]
fn mismatched_units_underline_the_target() {
    let mut calc = Calc::new();
    let v = typed("3 kg to ft").view(&mut calc, Angle::Deg, 12);
    assert_eq!(v.expression.to_string(), "3 kg → ft");
    assert_eq!(v.error_at, Some(7..9));
}

#[test]
fn half_typed_conversions_are_not_errors() {
    let mut calc = Calc::new();
    let v = typed("3.4 kg").view(&mut calc, Angle::Deg, 12);
    assert_eq!(
        (v.error_at, v.result.as_str(), v.unit.as_deref()),
        (None, "3.4", Some("kg"))
    );
    let v = typed("3.4 kg to ").view(&mut calc, Angle::Deg, 12);
    assert_eq!(v.error_at, None);
}

#[test]
fn enter_prints_the_conversion_and_copies_just_the_number() {
    let mut calc = Calc::new();
    let mut e = typed("3.4 kg to lb");
    let lines = e.commit(&mut calc, Angle::Deg).unwrap();
    assert_eq!(lines[0].text, "3.4 kg → lb");
    assert_eq!(lines[0].sym, TapeSym::None);
    assert_eq!(lines[1].text, "7.495716914285838 lb");
    assert_eq!(lines[1].sym, TapeSym::Total);
    let v = e.view(&mut calc, Angle::Deg, 12);
    assert_eq!(v.expression, "3.4 kg → lb =");
    assert_eq!(v.unit.as_deref(), Some("lb"));
    assert!(
        e.answer_plain(&mut calc, Angle::Deg)
            .unwrap()
            .starts_with("7.4957169142858")
    );
    // carrying on from the answer uses the number
    e.insert_char('*');
    e.insert_char('2');
    assert_eq!(e.view(&mut calc, Angle::Deg, 12).result, "14.9914338286");
}

#[test]
fn date_spans_show_days_and_the_calendar_breakdown() {
    let mut calc = Calc::new();
    let v = typed("dec 3, 2025 to august 4, 2027").view(&mut calc, Angle::Deg, 12);
    assert_eq!(v.result, "609");
    assert_eq!(v.unit.as_deref(), Some("days"));
    assert_eq!(v.detail.as_deref(), Some("1 year, 8 months, 1 day"));
    assert_eq!(v.error_at, None);

    // under a week the breakdown would only repeat the days
    let v = typed("today to dec 25").view(&mut calc, Angle::Deg, 12);
    assert_eq!(
        (v.result.as_str(), v.unit.as_deref(), v.detail),
        ("4", Some("days"), None)
    );
    let v = typed("today to tomorrow").view(&mut calc, Angle::Deg, 12);
    assert_eq!(v.unit.as_deref(), Some("day"));
    // backwards counts down
    let v = typed("dec 25 to dec 3").view(&mut calc, Angle::Deg, 12);
    assert_eq!(
        (v.result.as_str(), v.detail.as_deref()),
        ("−22", Some("3 weeks, 1 day"))
    );
}

#[test]
fn enter_prints_the_dates_the_breakdown_and_the_total() {
    let mut calc = Calc::new();
    let mut e = typed("12/3/2025 to aug 4 2027");
    let lines = e.commit(&mut calc, Angle::Deg).unwrap();
    let shown: Vec<(String, TapeSym)> = lines.iter().map(|l| (l.text.to_string(), l.sym)).collect();
    assert_eq!(
        shown,
        vec![
            ("Dec 3, 2025 → Aug 4, 2027".into(), TapeSym::None),
            ("1 year, 8 months, 1 day".into(), TapeSym::None),
            ("609 days".into(), TapeSym::Total),
        ]
    );
    assert_eq!(
        e.view(&mut calc, Angle::Deg, 12).expression,
        "Dec 3, 2025 → Aug 4, 2027 ="
    );
}

#[test]
fn pasting_a_conversion_works() {
    let mut e = Editor::new();
    e.set_today(TODAY);
    assert!(e.paste("3.4 kg to lb"));
    assert_eq!(e.text(), "3.4 kg to lb");
    assert!(!e.paste("rm -rf"));
}

#[test]
fn typing_to_after_a_unit_doesnt_flash_a_product() {
    // "3 kg t" is on its way to "3 kg to …", not 3 kg × tonnes
    let mut calc = Calc::new();
    let mut e = typed("3 kg");
    e.view(&mut calc, Angle::Deg, 12);
    e.insert_char(' ');
    e.insert_char('t');
    let v = e.view(&mut calc, Angle::Deg, 12);
    assert_eq!((v.error_at, v.unit.as_deref()), (None, Some("kg")));
    assert_eq!(v.expression, "3 kg t");
    // a tonne on its own is still a tonne
    assert_eq!(conv("3 t to lb").1, "lb");
    assert_eq!(answer("3 t").1.as_deref(), Some("t"));
}

#[test]
fn a_conversion_too_large_to_hold_says_so() {
    // finite before the conversion, past the number range after it
    let mut calc = Calc::new();
    let mut e = typed("10^646456990 lb to mg");
    let v = e.view(&mut calc, Angle::Deg, 12);
    assert_eq!(v.message, Some("Too large"));
    assert!(e.commit(&mut calc, Angle::Deg).is_err());
}

#[test]
fn inches_after_plain_math_are_a_quantity() {
    assert_eq!(answer("12 in"), ("12".into(), Some("in".into())));
    assert_eq!(conv("12 in to cm"), ("30.48".into(), "cm".into()));
    // after a quantity, a trailing "in" is still a keyword being typed
    let mut calc = Calc::new();
    let mut e = typed("3 kg");
    e.view(&mut calc, Angle::Deg, 12);
    for c in " in".chars() {
        e.insert_char(c);
    }
    let v = e.view(&mut calc, Angle::Deg, 12);
    assert_eq!((v.error_at, v.unit.as_deref()), (None, Some("kg")));
    assert_eq!(v.expression, "3 kg →");
}

#[test]
fn micro_units_and_upper_case_keywords() {
    assert_eq!(conv("5 µg to mg"), ("0.005".into(), "mg".into()));
    assert_eq!(conv("5 μg to mg"), ("0.005".into(), "mg".into())); // Greek mu
    let mut e = Editor::new();
    e.set_today(TODAY);
    assert!(e.paste("3.4 kg TO lb"));
    let mut calc = Calc::new();
    assert_eq!(
        e.view(&mut calc, Angle::Deg, 12).unit.as_deref(),
        Some("lb")
    );
}

#[test]
fn clearing_keeps_today() {
    let mut calc = Calc::new();
    let mut e = typed("1");
    e.clear_all();
    for c in "today to dec 25".chars() {
        e.insert_char(c);
    }
    assert_eq!(e.view(&mut calc, Angle::Deg, 12).result, "4");
}

#[test]
fn commas_in_dates_separate_the_day_from_the_year() {
    let mut calc = Calc::new();
    // typed: a comma among words is a space, and spaces don't double up
    let mut e = typed("dec 3,2025 to aug 4, 2027");
    assert_eq!(e.text(), "dec 3 2025 to aug 4 2027");
    assert_eq!(e.view(&mut calc, Angle::Deg, 12).result, "609");
    // typed in plain math it is still a thousands separator and dropped
    assert_eq!(typed("1,234+1").text(), "1234+1");
    // pasted: thousands separators go, other commas become spaces
    let mut e = Editor::new();
    e.set_today(TODAY);
    assert!(e.paste("Dec 3,2025 to Aug 4, 2027"));
    assert_eq!(e.text(), "Dec 3 2025 to Aug 4 2027");
    assert_eq!(e.view(&mut calc, Angle::Deg, 12).result, "609");
    let mut e = Editor::new();
    assert!(e.paste("1,234,567 kg to lb"));
    assert_eq!(e.text(), "1234567 kg to lb");
    let mut e = Editor::new();
    assert!(e.paste("5 μg")); // Greek mu reads as the micro sign
    assert_eq!(e.text(), "5 µg");
}

#[test]
fn a_huge_value_converts_when_the_answer_fits() {
    let mut calc = Calc::new();
    for keys in ["10^646456990 Mcal to Mcal", "10^646456990 kg to lb"] {
        let v = typed(keys).view(&mut calc, Angle::Deg, 12);
        assert_eq!((v.message, v.error_at.clone()), (None, None), "{keys}");
        assert!(v.unit.is_some(), "{keys}");
    }
}

#[test]
fn converting_into_inches_with_in() {
    assert_eq!(conv("12 ft in in"), ("144".into(), "in".into()));
    assert_eq!(conv("30.48 cm in in"), ("12".into(), "in".into()));
    assert_eq!(conv("12 in in in"), ("12".into(), "in".into()));
}

#[test]
fn commas_inside_math_with_functions_are_thousands_separators() {
    assert_eq!(typed("sin(1,234)").text(), "sin(1234)");
    assert_eq!(typed("2 kg×1,000").text(), "2 kg×1000");
}

#[test]
fn dotted_months_take_a_comma_too() {
    let mut calc = Calc::new();
    let mut e = typed("Dec. 3,2025 to Aug. 4,2027");
    assert_eq!(e.text(), "dec. 3 2025 to aug. 4 2027");
    assert_eq!(e.view(&mut calc, Angle::Deg, 12).result, "609");
}

#[test]
fn reciprocal_units_convert() {
    assert_eq!(conv("5 1/s to 1/min"), ("300".into(), "1/min".into()));
    assert_eq!(answer("5 1/s"), ("5".into(), Some("1/s".into())));
}
