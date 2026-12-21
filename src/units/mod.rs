//! Unit conversion: parse a unit expression such as `kcal/lb` or `g/head/day` into its
//! dimensions, exact decimal SI factors and canonical display string.

mod table;

use table::{Entry, TABLE};

/// Dimension exponents, in this order: mass, length, time, temperature, IU, head.
pub type Dims = [i8; 6];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Temp {
    F,
    C,
    K,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    /// Canonical spelling for display, e.g. "kcal/kg", "lb/ton", "g/head/day", "ft²", "bu corn".
    pub display: String,
    pub dims: Dims,
    /// One of this unit, in SI base units, is the product of factor^power over this list.
    /// Each factor is an exact positive decimal string such as "0.45359237" or "1000".
    pub factors: Vec<(&'static str, i32)>,
    /// Some(t) only when the whole expression is exactly one temperature unit to the power 1
    /// (e.g. "°F", "degc", "K"); such a value converts with an offset. None otherwise.
    pub temperature: Option<Temp>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnitError {
    /// A word that is not a unit. Holds the word as written (lowercased).
    Unknown(String),
    /// A unit that needs more words. Holds a short hint for the user.
    Ambiguous(&'static str),
    /// Anything else malformed: empty text, a dangling "/", a bad power.
    Syntax,
}

pub fn parse_unit(text: &str) -> Result<Unit, UnitError> {
    let tokens = lex(&text.to_lowercase());
    let mut parser = Parser { tokens, pos: 0 };
    let parts = parser.expression()?;
    build(&parts)
}

/// Same dimensions.
pub fn compatible(a: &Unit, b: &Unit) -> bool {
    a.dims == b.dims
}

/// For an offset temperature: kelvin = (value + add) * num / den, as exact decimal strings.
pub fn to_kelvin(t: Temp) -> (&'static str, &'static str, &'static str) {
    match t {
        Temp::F => ("459.67", "5", "9"),
        Temp::C => ("273.15", "1", "1"),
        Temp::K => ("0", "1", "1"),
    }
}

#[derive(Debug, PartialEq)]
enum Tok {
    /// A run of letters, plus any digits glued straight onto it (`ft2`).
    Word {
        text: String,
        glued: String,
    },
    Slash,
    Mul,
    Caret,
    Minus,
    Num(String),
    /// `²` or `³`.
    Sup(i32),
    /// Any other character; always a syntax error where it is reached.
    Other,
}

fn lex(text: &str) -> Vec<Tok> {
    let is_letter = |c: char| c.is_ascii_alphabetic() || c == 'µ' || c == '°';
    let mut chars = text.chars().peekable();
    let mut out = Vec::new();
    while let Some(c) = chars.next() {
        match c {
            c if c.is_whitespace() => {}
            '/' | '÷' => out.push(Tok::Slash),
            '*' | '·' | '×' => out.push(Tok::Mul),
            '^' => out.push(Tok::Caret),
            '-' => out.push(Tok::Minus),
            '²' => out.push(Tok::Sup(2)),
            '³' => out.push(Tok::Sup(3)),
            '%' => out.push(Tok::Word {
                text: "%".into(),
                glued: String::new(),
            }),
            c if c.is_ascii_digit() => {
                let mut digits = String::from(c);
                while let Some(d) = chars.next_if(char::is_ascii_digit) {
                    digits.push(d);
                }
                out.push(Tok::Num(digits));
            }
            c if is_letter(c) => {
                let mut word = String::from(c);
                while let Some(l) = chars.next_if(|&l| is_letter(l)) {
                    word.push(l);
                }
                let mut glued = String::new();
                while let Some(d) = chars.next_if(char::is_ascii_digit) {
                    glued.push(d);
                }
                if word == "per" && glued.is_empty() {
                    out.push(Tok::Slash);
                } else {
                    out.push(Tok::Word { text: word, glued });
                }
            }
            _ => out.push(Tok::Other),
        }
    }
    out
}

/// The largest power one factor may carry; anything past it is a typo, and a huge power of
/// a dimensionless unit (`ppm^1000000000`) would overflow the conversion.
const MAX_POWER: i32 = 12;

/// One factor of the expression: a table entry and its net power
/// (already negated when it sits after the first `/`).
type Part = (&'static Entry, i32);

struct Parser {
    tokens: Vec<Tok>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.tokens.get(self.pos)
    }

    fn expression(&mut self) -> Result<Vec<Part>, UnitError> {
        let mut parts = Vec::new();
        let mut denominator = false;
        // A leading "1/" is how a unit with nothing on top displays ("1/s").
        if let [Tok::Num(one), Tok::Slash, ..] = &self.tokens[self.pos..]
            && one == "1"
        {
            self.pos += 2;
            denominator = true;
        }
        loop {
            let (entry, power) = self.factor()?;
            parts.push((entry, if denominator { -power } else { power }));
            match self.peek() {
                None => return Ok(parts),
                Some(Tok::Slash) => {
                    self.pos += 1;
                    denominator = true;
                }
                Some(Tok::Mul) => self.pos += 1,
                Some(Tok::Word { .. }) => {}
                Some(_) => return Err(UnitError::Syntax),
            }
        }
    }

    fn factor(&mut self) -> Result<Part, UnitError> {
        let mut prefix: i32 = 1;
        if let Some(Tok::Word { text, glued }) = self.peek()
            && glued.is_empty()
            && let Some(p) = match text.as_str() {
                "sq" | "square" => Some(2),
                "cu" | "cubic" => Some(3),
                _ => None,
            }
        {
            prefix = p;
            self.pos += 1;
        }
        let (entry, glued) = self.name()?;
        let mut explicit = match glued.as_str() {
            "" => None,
            "2" => Some(2),
            "3" => Some(3),
            _ => return Err(UnitError::Syntax),
        };
        match self.peek() {
            Some(Tok::Sup(n)) if explicit.is_none() => {
                explicit = Some(*n);
                self.pos += 1;
            }
            Some(Tok::Caret) if explicit.is_none() => {
                self.pos += 1;
                let negative = matches!(self.peek(), Some(Tok::Minus));
                if negative {
                    self.pos += 1;
                }
                let Some(Tok::Num(digits)) = self.peek() else {
                    return Err(UnitError::Syntax);
                };
                let n: i32 = digits.parse().map_err(|_| UnitError::Syntax)?;
                self.pos += 1;
                explicit = Some(if negative { -n } else { n });
            }
            _ => {}
        }
        // A second power (`ft2^2`, `ft²²`) is left for `expression` to reject.
        if explicit == Some(0) {
            return Err(UnitError::Syntax);
        }
        let power = prefix
            .checked_mul(explicit.unwrap_or(1))
            .filter(|p| p.abs() <= MAX_POWER)
            .ok_or(UnitError::Syntax)?;
        Ok((entry, power))
    }

    /// Match the longest table name at the cursor (most words first).
    /// Returns the entry and the digits glued to its last word.
    fn name(&mut self) -> Result<(&'static Entry, String), UnitError> {
        let words: Vec<(&str, &str)> = self.tokens[self.pos..]
            .iter()
            .map_while(|t| match t {
                Tok::Word { text, glued } => Some((text.as_str(), glued.as_str())),
                _ => None,
            })
            .take(3)
            .collect();
        let Some(&(first, _)) = words.first() else {
            return Err(UnitError::Syntax);
        };
        for n in (1..=words.len()).rev() {
            if words[..n - 1].iter().any(|(_, glued)| !glued.is_empty()) {
                continue;
            }
            let candidate = words[..n]
                .iter()
                .map(|(text, _)| *text)
                .collect::<Vec<_>>()
                .join(" ");
            if let Some(entry) = lookup(&candidate) {
                let glued = words[n - 1].1.to_string();
                self.pos += n;
                return Ok((entry, glued));
            }
        }
        match first {
            "bu" | "bushel" | "bushels" => Err(UnitError::Ambiguous(
                "say bu corn, bu wheat, bu soybeans, bu oats, bu barley or bu milo",
            )),
            _ => Err(UnitError::Unknown(first.to_string())),
        }
    }
}

fn lookup(lowercase_name: &str) -> Option<&'static Entry> {
    TABLE.iter().find(|e| {
        e.name.eq_ignore_ascii_case(lowercase_name) || e.aliases.contains(&lowercase_name)
    })
}

fn build(parts: &[Part]) -> Result<Unit, UnitError> {
    let mut dims = [0i64; 6];
    let mut factors = Vec::new();
    let mut numerator = Vec::new();
    let mut denominator = String::new();
    for &(entry, power) in parts {
        for (slot, d) in dims.iter_mut().zip(entry.dims) {
            *slot += i64::from(d) * i64::from(power);
        }
        factors.extend(entry.factors.iter().map(|&(f, e)| (f, e * power)));
        let shown = format!("{}{}", entry.name, power_text(power.abs()));
        if power > 0 {
            numerator.push(shown);
        } else {
            denominator.push('/');
            denominator.push_str(&shown);
        }
    }
    let mut out = [0i8; 6];
    for (slot, d) in out.iter_mut().zip(dims) {
        *slot = i8::try_from(d).map_err(|_| UnitError::Syntax)?;
    }
    let numerator = if numerator.is_empty() {
        "1".to_string()
    } else {
        numerator.join("·")
    };
    let temperature = match parts {
        [(entry, 1)] => entry.temp,
        _ => None,
    };
    Ok(Unit {
        display: numerator + &denominator,
        dims: out,
        factors,
        temperature,
    })
}

fn power_text(power: i32) -> String {
    match power {
        1 => String::new(),
        2 => "²".into(),
        3 => "³".into(),
        n => format!("^{n}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(text: &str) -> Unit {
        parse_unit(text).unwrap_or_else(|e| panic!("{text:?} failed: {e:?}"))
    }

    const AMBIGUOUS_BU: &str = "say bu corn, bu wheat, bu soybeans, bu oats, bu barley or bu milo";

    #[test]
    fn kcal_per_lb() {
        let k = u("kcal/lb");
        assert_eq!(k.dims, [0, 2, -2, 0, 0, 0]);
        assert_eq!(k.factors, vec![("4184", 1), ("0.45359237", -1)]);
        assert_eq!(k.display, "kcal/lb");
        assert_eq!(k.temperature, None);
    }

    #[test]
    fn lb_per_ton_is_dimensionless_and_matches_ppm() {
        let r = u("lb/ton");
        assert_eq!(r.dims, [0; 6]);
        assert_eq!(r.display, "lb/ton");
        assert!(compatible(&r, &u("ppm")));
    }

    #[test]
    fn grams_per_head_per_day() {
        let g = u("g/head/day");
        assert_eq!(g.display, "g/head/day");
        assert_eq!(g.dims, [1, 0, -1, 0, 0, -1]);
        assert_eq!(g.factors, vec![("0.001", 1), ("86400", -1)]);
    }

    #[test]
    fn area_and_volume_spellings() {
        for t in [
            "sq ft",
            "ft^2",
            "ft2",
            "ft²",
            "square feet",
            "SQ FT",
            "sq  ft",
            "ft ^ 2",
        ] {
            let a = u(t);
            assert_eq!(a.display, "ft²", "{t}");
            assert_eq!(a.dims, [0, 2, 0, 0, 0, 0], "{t}");
            assert_eq!(a.factors, vec![("0.3048", 2)], "{t}");
        }
        assert_eq!(u("cu ft").display, "ft³");
        assert_eq!(u("cubic ft").dims, [0, 3, 0, 0, 0, 0]);
        assert_eq!(u("m3").display, "m³");
        assert_eq!(u("m³").display, "m³");
        assert_eq!(u("s^4").display, "s^4");
        assert_eq!(u("s^4").dims, [0, 0, 4, 0, 0, 0]);
    }

    #[test]
    fn prefix_and_explicit_power_multiply() {
        let a = u("sq ft^2");
        assert_eq!(a.display, "ft^4");
        assert_eq!(a.factors, vec![("0.3048", 4)]);
        assert_eq!(a.dims, [0, 4, 0, 0, 0, 0]);
    }

    #[test]
    fn bushels() {
        assert_eq!(u("BU CORN").display, "bu corn");
        assert_eq!(u("bushels wheat").display, "bu wheat");
        assert_eq!(u("bu sorghum").display, "bu milo");
        assert_eq!(u("bu beans").factors, vec![("27.2155422", 1)]);
        assert_eq!(u("bu corn").dims, [1, 0, 0, 0, 0, 0]);
        assert_eq!(u("bu corn/acre").display, "bu corn/acre");
        assert_eq!(parse_unit("bu"), Err(UnitError::Ambiguous(AMBIGUOUS_BU)));
        assert_eq!(
            parse_unit("bushel"),
            Err(UnitError::Ambiguous(AMBIGUOUS_BU))
        );
        assert_eq!(
            parse_unit("bu/acre"),
            Err(UnitError::Ambiguous(AMBIGUOUS_BU))
        );
        assert_eq!(parse_unit("bu ft"), Err(UnitError::Ambiguous(AMBIGUOUS_BU)));
    }

    #[test]
    fn multi_word_names_win_over_single_words() {
        assert_eq!(u("fl oz").dims, [0, 3, 0, 0, 0, 0]);
        assert_eq!(u("oz").dims, [1, 0, 0, 0, 0, 0]);
        assert_eq!(u("fluid ounces").display, "fl oz");
        assert_eq!(u("metric ton").display, "t");
        assert_eq!(u("short tons").display, "ton");
        assert_eq!(u("ton").factors, vec![("907.18474", 1)]);
        assert_eq!(u("t").factors, vec![("1000", 1)]);
    }

    #[test]
    fn temperature_only_when_alone() {
        assert_eq!(u("°F").temperature, Some(Temp::F));
        assert_eq!(u("degc").temperature, Some(Temp::C));
        assert_eq!(u("deg f").temperature, Some(Temp::F));
        assert_eq!(u("K").temperature, Some(Temp::K));
        assert_eq!(u("kelvin").temperature, Some(Temp::K));
        assert_eq!(u("kcal/°F").temperature, None);
        assert_eq!(u("°F²").temperature, None);
        assert_eq!(u("°F").display, "°F");
        assert_eq!(u("°F").dims, [0, 0, 0, 1, 0, 0]);
        assert_eq!(u("°F").factors, vec![("5", 1), ("9", -1)]);
        assert!(u("°C").factors.is_empty());
        assert_eq!(u("kcal/°F").dims, [1, 2, -2, -1, 0, 0]);
    }

    #[test]
    fn per_word_and_aliases() {
        assert_eq!(u("lbs per hour").display, "lb/h");
        assert_eq!(u("pounds per ton").display, "lb/ton");
        assert_eq!(u("kcal / lb").display, "kcal/lb");
        assert_eq!(u("kcal ÷ lb").display, "kcal/lb");
        assert_eq!(u("  kcal   /  lb  ").display, "kcal/lb");
        assert_eq!(u("µg").display, "mcg");
        assert_eq!(u("kIU").display, "KIU");
        assert_eq!(u("ML").display, "mL");
        assert_eq!(u("l").display, "L");
    }

    #[test]
    fn negative_powers_swap_sides() {
        let a = u("kg/m^-1");
        assert_eq!(a.display, "kg·m");
        assert_eq!(a.dims, [1, 1, 0, 0, 0, 0]);
        let b = u("kg·s^-2");
        assert_eq!(b.display, "kg/s²");
        assert_eq!(b.dims, [1, 0, -2, 0, 0, 0]);
        assert_eq!(u("s^-1").display, "1/s");
    }

    #[test]
    fn products_and_compounds() {
        assert_eq!(u("ft·lb").display, "ft·lb");
        assert_eq!(u("ft*lb").display, "ft·lb");
        assert_eq!(u("ft × lb").display, "ft·lb");
        assert_eq!(u("ft lb").display, "ft·lb");
        assert_eq!(u("m/s²").display, "m/s²");
        assert_eq!(u("m/s^2").dims, [0, 1, -2, 0, 0, 0]);
        // everything after the first slash divides
        assert_eq!(u("kg/m·s").display, "kg/m/s");
        assert_eq!(u("kg/m·s").dims, [1, -1, -1, 0, 0, 0]);
        assert_eq!(u("kg/m*s").dims, [1, -1, -1, 0, 0, 0]);
    }

    #[test]
    fn mass_has_no_factors() {
        let k = u("kg");
        assert!(k.factors.is_empty());
        assert_eq!(k.dims, [1, 0, 0, 0, 0, 0]);
        assert_eq!(k.display, "kg");
        assert!(u("W").factors.is_empty());
        assert!(u("Pa").factors.is_empty());
        assert!(u("IU").factors.is_empty());
        assert!(u("head").factors.is_empty());
    }

    #[test]
    fn repeated_factors_are_not_merged() {
        let k = u("kg/kg");
        assert_eq!(k.dims, [0; 6]);
        assert!(k.factors.is_empty());
        assert_eq!(k.display, "kg/kg");
        let l = u("lb/lb");
        assert_eq!(l.factors, vec![("0.45359237", 1), ("0.45359237", -1)]);
        assert_eq!(l.display, "lb/lb");
    }

    #[test]
    fn speed_units() {
        let m = u("mph");
        assert_eq!(m.dims, [0, 1, -1, 0, 0, 0]);
        assert_eq!(m.factors, vec![("1609.344", 1), ("3600", -1)]);
        assert_eq!(m.display, "mph");
        assert_eq!(u("kph").factors, vec![("1000", 1), ("3600", -1)]);
        assert_eq!(u("km/h").dims, [0, 1, -1, 0, 0, 0]);
        assert_eq!(u("km/h").display, "km/h");
    }

    #[test]
    fn energy_power_pressure_ratio_vitamin() {
        assert_eq!(u("kcal").dims, [1, 2, -2, 0, 0, 0]);
        assert_eq!(u("cal").factors, vec![("4.184", 1)]);
        assert_eq!(u("Mcal").factors, vec![("4184000", 1)]);
        assert_eq!(
            u("hp").factors,
            vec![("550", 1), ("0.3048", 1), ("4.4482216152605", 1)]
        );
        assert_eq!(u("hp").dims, [1, 2, -3, 0, 0, 0]);
        assert_eq!(
            u("psi").factors,
            vec![("4.4482216152605", 1), ("0.0254", -2)]
        );
        assert_eq!(u("psi").dims, [1, -1, -2, 0, 0, 0]);
        assert_eq!(u("%").factors, vec![("0.01", 1)]);
        assert_eq!(u("percent").display, "%");
        assert_eq!(u("ppm").dims, [0; 6]);
        assert_eq!(u("KIU/lb").dims, [-1, 0, 0, 0, 1, 0]);
        assert_eq!(u("KIU").dims, [0, 0, 0, 0, 1, 0]);
        assert_eq!(u("hd").display, "head");
        assert_eq!(u("acres").dims, [0, 2, 0, 0, 0, 0]);
        assert_eq!(u("gal").dims, [0, 3, 0, 0, 0, 0]);
    }

    #[test]
    fn unknown_and_syntax_errors() {
        assert_eq!(
            parse_unit("furlong"),
            Err(UnitError::Unknown("furlong".into()))
        );
        assert_eq!(
            parse_unit("FURLONG"),
            Err(UnitError::Unknown("furlong".into()))
        );
        assert_eq!(
            parse_unit("furlong2"),
            Err(UnitError::Unknown("furlong".into()))
        );
        assert_eq!(
            parse_unit("kg/furlong"),
            Err(UnitError::Unknown("furlong".into()))
        );
        // first error left to right
        assert_eq!(
            parse_unit("furlong/"),
            Err(UnitError::Unknown("furlong".into()))
        );
        assert_eq!(
            parse_unit("bu/furlong"),
            Err(UnitError::Ambiguous(AMBIGUOUS_BU))
        );
        assert_eq!(parse_unit(""), Err(UnitError::Syntax));
        assert_eq!(parse_unit("   "), Err(UnitError::Syntax));
        assert_eq!(parse_unit("kg/"), Err(UnitError::Syntax));
        assert_eq!(parse_unit("/kg"), Err(UnitError::Syntax));
        assert_eq!(parse_unit("kg//lb"), Err(UnitError::Syntax));
        assert_eq!(parse_unit("kg per"), Err(UnitError::Syntax));
        assert_eq!(parse_unit("kg*"), Err(UnitError::Syntax));
        assert_eq!(parse_unit("*kg"), Err(UnitError::Syntax));
        assert_eq!(parse_unit("sq"), Err(UnitError::Syntax));
        assert_eq!(parse_unit("^2"), Err(UnitError::Syntax));
        assert_eq!(parse_unit("²"), Err(UnitError::Syntax));
        assert_eq!(parse_unit("kg/^2"), Err(UnitError::Syntax));
        assert_eq!(parse_unit("kg^"), Err(UnitError::Syntax));
        assert_eq!(parse_unit("kg^x"), Err(UnitError::Syntax));
        assert_eq!(parse_unit("kg^-"), Err(UnitError::Syntax));
        assert_eq!(parse_unit("kg^0"), Err(UnitError::Syntax));
        assert_eq!(parse_unit("kg^99999999999"), Err(UnitError::Syntax));
        assert_eq!(parse_unit("kg^200"), Err(UnitError::Syntax));
        assert_eq!(parse_unit("kg5"), Err(UnitError::Syntax));
        assert_eq!(parse_unit("kg23"), Err(UnitError::Syntax));
        assert_eq!(parse_unit("kg 2"), Err(UnitError::Syntax));
        assert_eq!(parse_unit("kg-lb"), Err(UnitError::Syntax));
        assert_eq!(parse_unit("kg$"), Err(UnitError::Syntax));
        assert_eq!(parse_unit("ft2^2"), Err(UnitError::Syntax));
        assert_eq!(parse_unit("ft²²"), Err(UnitError::Syntax));
        assert_eq!(parse_unit("kg^2^2"), Err(UnitError::Syntax));
        assert_eq!(parse_unit("ft2³"), Err(UnitError::Syntax));
        assert_eq!(parse_unit("1"), Err(UnitError::Syntax));
        assert_eq!(parse_unit("1/"), Err(UnitError::Syntax));
        assert_eq!(parse_unit("2/s"), Err(UnitError::Syntax));
        assert_eq!(parse_unit("kg/1/s"), Err(UnitError::Syntax));
    }

    #[test]
    fn powers_are_capped_at_twelve() {
        assert_eq!(u("ppm^12").factors, vec![("0.000001", 12)]);
        assert_eq!(u("ppm^-12").display, "1/ppm^12");
        for t in [
            "ppm^13",
            "ppm^-13",
            "ppm^1000000000",
            "cu ft^5",
            "kg^-2147483648",
        ] {
            assert_eq!(parse_unit(t), Err(UnitError::Syntax), "{t}");
        }
    }

    #[test]
    fn displays_parse_back_to_the_same_unit() {
        for t in [
            "s^-1",
            "1/s",
            "kg^-1/s",
            "lb/ton",
            "ft²",
            "kcal/kg",
            "g/head/day",
        ] {
            let unit = u(t);
            assert_eq!(u(&unit.display), unit, "{t} -> {}", unit.display);
        }
        assert_eq!(u("1/s").display, "1/s");
        assert_eq!(u("1/s").dims, [0, 0, -1, 0, 0, 0]);
    }

    #[test]
    fn incompatible_dimensions() {
        assert!(!compatible(&u("kg"), &u("ft")));
        assert!(compatible(&u("kg"), &u("lb")));
        assert!(compatible(&u("ft"), &u("m")));
        assert!(compatible(&u("sq ft"), &u("acre")));
    }

    #[test]
    fn kelvin_conversion_constants() {
        assert_eq!(to_kelvin(Temp::F), ("459.67", "5", "9"));
        assert_eq!(to_kelvin(Temp::C), ("273.15", "1", "1"));
        assert_eq!(to_kelvin(Temp::K), ("0", "1", "1"));
    }

    #[test]
    fn table_names_are_unique_lowercase_and_free_of_pi() {
        let mut seen = std::collections::HashSet::new();
        for entry in TABLE {
            let lowered = entry.name.to_lowercase();
            for name in std::iter::once(lowered.as_str()).chain(entry.aliases.iter().copied()) {
                assert_eq!(name, name.to_lowercase(), "alias not lowercase: {name}");
                assert!(!name.contains("pi"), "contains pi: {name}");
                assert!(seen.insert(name.to_string()), "duplicate name: {name}");
            }
        }
    }

    #[test]
    fn every_table_name_parses_to_itself() {
        for entry in TABLE {
            let alone = parse_unit(entry.name).unwrap();
            assert_eq!(alone.display, entry.name);
            assert_eq!(alone.dims, entry.dims);
            for alias in entry.aliases {
                assert_eq!(parse_unit(alias).unwrap().display, entry.name, "{alias}");
            }
        }
    }
}
