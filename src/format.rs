//! Decimal printing. Rounding is done on decimal digits, so what is shown is the
//! correctly rounded decimal value, not a rounded binary one.

/// `±d.ddd × 10^exp`, with `digits` free of leading and trailing zeros. Empty digits = zero.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decimal {
    pub neg: bool,
    pub digits: Vec<u8>,
    pub exp: i64,
}

impl Decimal {
    pub fn zero() -> Self {
        Decimal {
            neg: false,
            digits: Vec::new(),
            exp: 0,
        }
    }

    /// Reads `[-]digits[.digits][e[+-]digits]`, the decimal form astro-float prints.
    pub fn parse(s: &str) -> Option<Decimal> {
        let s = s.trim();
        let (neg, s) = match s.strip_prefix('-') {
            Some(r) => (true, r),
            None => (false, s.strip_prefix('+').unwrap_or(s)),
        };
        let (mant, e) = match s.find(['e', 'E']) {
            Some(i) => (&s[..i], s[i + 1..].parse::<i64>().ok()?),
            None => (s, 0),
        };
        let (int, frac) = mant.split_once('.').unwrap_or((mant, ""));
        if int.is_empty() && frac.is_empty() {
            return None;
        }
        let mut digits = Vec::with_capacity(int.len() + frac.len());
        for c in int.chars().chain(frac.chars()) {
            digits.push(c.to_digit(10)? as u8);
        }
        // value = 0.digits × 10^(len(int) + e)  ->  d.ddd × 10^(len(int) + e - 1)
        let mut exp = int.len() as i64 + e - 1;
        let lead = digits.iter().take_while(|&&d| d == 0).count();
        digits.drain(..lead);
        exp -= lead as i64;
        while digits.last() == Some(&0) {
            digits.pop();
        }
        if digits.is_empty() {
            return Some(Decimal::zero());
        }
        Some(Decimal { neg, digits, exp })
    }

    /// Rounded to `sig` significant digits, half away from zero.
    pub fn round(&self, sig: usize) -> Decimal {
        let sig = sig.max(1);
        if self.digits.len() <= sig {
            return self.clone();
        }
        let mut d = self.digits[..sig].to_vec();
        let mut exp = self.exp;
        if self.digits[sig] >= 5 {
            let mut i = sig;
            loop {
                if i == 0 {
                    d.insert(0, 1);
                    d.pop();
                    exp += 1;
                    break;
                }
                i -= 1;
                if d[i] == 9 {
                    d[i] = 0;
                } else {
                    d[i] += 1;
                    break;
                }
            }
        }
        while d.last() == Some(&0) {
            d.pop();
        }
        Decimal {
            neg: self.neg,
            digits: d,
            exp,
        }
    }
}

struct Style {
    group: bool,
    minus: &'static str,
}

/// For the big display: separators, `−`, E notation unless -7 < exp < sig.
pub fn display(d: &Decimal, sig: usize) -> String {
    render(
        &d.round(sig),
        sig,
        Style {
            group: true,
            minus: "−",
        },
    )
}

/// For copying and chaining: ASCII, no separators, reparseable by the lexer.
pub fn plain(d: &Decimal, sig: usize) -> String {
    render(
        &d.round(sig),
        sig,
        Style {
            group: false,
            minus: "-",
        },
    )
}

fn render(d: &Decimal, sig: usize, st: Style) -> String {
    if d.digits.is_empty() {
        return "0".into();
    }
    let ds: String = d.digits.iter().map(|x| char::from(b'0' + x)).collect();
    let body = if d.exp >= sig as i64 || d.exp <= -7 {
        let (first, rest) = ds.split_at(1);
        let sign = if d.exp < 0 { '-' } else { '+' };
        if rest.is_empty() {
            format!("{first}E{sign}{}", d.exp.abs())
        } else {
            format!("{first}.{rest}E{sign}{}", d.exp.abs())
        }
    } else if d.exp < 0 {
        format!("0.{}{ds}", "0".repeat((-d.exp - 1) as usize))
    } else {
        let int_len = d.exp as usize + 1;
        let (int, frac) = if ds.len() > int_len {
            (ds[..int_len].to_string(), ds[int_len..].to_string())
        } else {
            (
                format!("{ds}{}", "0".repeat(int_len - ds.len())),
                String::new(),
            )
        };
        let int = if st.group { group(&int) } else { int };
        if frac.is_empty() {
            int
        } else {
            format!("{int}.{frac}")
        }
    };
    if d.neg {
        format!("{}{body}", st.minus)
    } else {
        body
    }
}

/// Inserts thousands separators into a run of digits.
pub fn group(int: &str) -> String {
    let n = int.len();
    let mut out = String::with_capacity(n + n / 3);
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (n - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_astro_float_output() {
        let d = Decimal::parse("1.2345e+3").unwrap();
        assert_eq!((d.digits.clone(), d.exp), (vec![1, 2, 3, 4, 5], 3));
        let d = Decimal::parse("-0.000500e-2").unwrap();
        assert_eq!((d.neg, d.digits.clone(), d.exp), (true, vec![5], -6));
        assert_eq!(Decimal::parse("0.000"), Some(Decimal::zero()));
        assert_eq!(Decimal::parse("12x"), None);
    }

    #[test]
    fn rounding_carries() {
        let d = Decimal::parse("9.996").unwrap().round(3);
        assert_eq!((d.digits, d.exp), (vec![1], 1));
    }

    #[test]
    fn groups_thousands() {
        assert_eq!(group("1"), "1");
        assert_eq!(group("1234"), "1,234");
        assert_eq!(group("1234567"), "1,234,567");
    }
}
