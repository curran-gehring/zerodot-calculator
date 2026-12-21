//! Questions typed as text rather than as a calculation: a unit conversion
//! (`3.4 kg to lb`, `4356 kcal/lb in kcal/kg`, `0.5 to %`), a quantity on its own while the
//! question is still being typed (`3.4 kg`), and a date span (`dec 3, 2025 to aug 4, 2027`).
//!
//! Only text that doesn't parse as ordinary math is read this way, so `2e` stays 2·e and
//! nothing about plain calculations changes.

use crate::Span;
use crate::dates::{self, Date};
use crate::eval::Calc;
use crate::units::{self, Unit};

/// What a line of text asks.
#[derive(Debug, Clone)]
pub(crate) enum Query {
    /// `expr [unit] to unit`. `from` is None for a plain number (`0.5 to %`).
    Convert {
        expr: Span,
        from: Option<(Unit, Span)>,
        to: Result<(Unit, Span), Span>,
        keyword: Span,
    },
    /// `expr unit` with no target yet: shown as that quantity.
    Quantity { expr: Span, unit: (Unit, Span) },
    /// `date to date`.
    Dates { a: Date, b: Date, keyword: Span },
    /// A question cut off at its keyword (`3.4 kg to`, `dec 3 to`): nothing to show yet, and
    /// nothing wrong either.
    Unfinished { expr: Option<Span>, keyword: Span },
}

impl Query {
    /// Where the ordinary math ends (what is shaped like any calculation); the rest of the
    /// line is shown as typed.
    pub(crate) fn math_end(&self) -> usize {
        match self {
            Query::Convert { expr, .. } | Query::Quantity { expr, .. } => expr.end,
            Query::Unfinished { expr: Some(e), .. } => e.end,
            Query::Unfinished { expr: None, .. } | Query::Dates { .. } => 0,
        }
    }

    pub(crate) fn keyword(&self) -> Option<Span> {
        match self {
            Query::Convert { keyword, .. }
            | Query::Dates { keyword, .. }
            | Query::Unfinished { keyword, .. } => Some(keyword.clone()),
            Query::Quantity { .. } => None,
        }
    }
}

/// The text as ASCII words for the unit and date readers: π → pi, √ → sqrt, ÷ → /, × → *,
/// − → -. (The editor shows typed letters and operators as math symbols.)
fn words(text: &[char]) -> String {
    let mut out = String::with_capacity(text.len());
    for &c in text {
        match c {
            'π' => out.push_str("pi"),
            '√' => out.push_str("sqrt"),
            '÷' => out.push('/'),
            '×' => out.push('*'),
            '−' => out.push('-'),
            c => out.push(c),
        }
    }
    out
}

fn trim(text: &[char], s: Span) -> Span {
    let mut a = s.start;
    let mut b = s.end;
    while a < b && text[a] == ' ' {
        a += 1;
    }
    while b > a && text[b - 1] == ' ' {
        b -= 1;
    }
    a..b
}

/// Positions of a standalone `to` or `in` (any case), rightmost first.
fn keywords(text: &[char]) -> Vec<Span> {
    let n = text.len();
    let mut out = Vec::new();
    for k in (0..n.saturating_sub(1)).rev() {
        let w = (
            text[k].to_ascii_lowercase(),
            text[k + 1].to_ascii_lowercase(),
        );
        let word = matches!(w, ('t', 'o') | ('i', 'n'));
        let before = k == 0 || text[k - 1] == ' ';
        let after = k + 2 == n || text[k + 2] == ' ';
        if word && before && after {
            out.push(k..k + 2);
        }
    }
    out
}

fn parses(calc: &Calc, text: &[char], s: &Span) -> bool {
    !s.is_empty()
        && calc
            .parse(&text[s.clone()].iter().collect::<String>())
            .is_ok()
}

/// `expr unit` inside `s`: the longest unit at the end with ordinary math before it.
fn quantity(calc: &Calc, text: &[char], s: &Span) -> Option<(Span, Unit, Span)> {
    for split in s.start + 1..s.end {
        let c = text[split];
        // A unit with nothing on top is written `1/s`, after a space.
        let reciprocal =
            c == '1' && text[split - 1] == ' ' && matches!(text.get(split + 1), Some('/' | '÷'));
        let starts_unit =
            reciprocal || c.is_ascii_alphabetic() || matches!(c, '%' | '°' | 'µ' | 'π' | '√');
        if !starts_unit {
            continue;
        }
        let expr = trim(text, s.start..split);
        let unit = trim(text, split..s.end);
        if unit.is_empty() || !parses(calc, text, &expr) {
            continue;
        }
        if let Ok(u) = units::parse_unit(&words(&text[unit.clone()])) {
            return Some((expr, u, unit));
        }
    }
    None
}

/// `text` read as a question split at `keyword`, if that split makes one.
fn at_keyword(calc: &Calc, text: &[char], today: Date, all: &Span, keyword: Span) -> Option<Query> {
    let left = trim(text, all.start..keyword.start);
    let right = trim(text, keyword.end..all.end);
    if left.is_empty() {
        return None;
    }
    if right.is_empty() {
        if dates::parse_date(&words(&text[left.clone()]), today).is_some() {
            return Some(Query::Unfinished {
                expr: None,
                keyword,
            });
        }
        // `12 in` is twelve inches; `3 kg in` is a question being typed.
        let inches = text[keyword.start].eq_ignore_ascii_case(&'i');
        if parses(calc, text, &left) && !inches {
            return Some(Query::Unfinished {
                expr: Some(left),
                keyword,
            });
        }
        let (expr, _, _) = quantity(calc, text, &left)?;
        return Some(Query::Unfinished {
            expr: Some(expr),
            keyword,
        });
    }
    let a = dates::parse_date(&words(&text[left.clone()]), today);
    let b = dates::parse_date(&words(&text[right.clone()]), today);
    if let (Some(a), Some(b)) = (a, b) {
        return Some(Query::Dates { a, b, keyword });
    }
    let (expr, from) = if parses(calc, text, &left) {
        (left.clone(), None)
    } else {
        let (expr, u, us) = quantity(calc, text, &left)?;
        (expr, Some((u, us)))
    };
    let to = match units::parse_unit(&words(&text[right.clone()])) {
        Ok(u) => Ok((u, right)),
        Err(_) => Err(right),
    };
    Some(Query::Convert {
        expr,
        from,
        to,
        keyword,
    })
}

/// Reads `text` as a question, if it is one. Call only for text that isn't ordinary math.
pub(crate) fn recognize(calc: &Calc, text: &[char], today: Date) -> Option<Query> {
    let all = trim(text, 0..text.len());
    // A complete reading at any keyword wins over a half-typed one at a later keyword:
    // `12 ft in in` converts at the first `in`, though `ft in` is also a unit.
    let mut fallback = None;
    for keyword in keywords(text) {
        match at_keyword(calc, text, today, &all, keyword) {
            Some(q @ (Query::Dates { .. } | Query::Convert { to: Ok(_), .. })) => return Some(q),
            Some(q) => {
                fallback.get_or_insert(q);
            }
            None => {}
        }
    }
    if fallback.is_some() {
        return fallback;
    }
    // A lone `t` or `i` after a quantity is `to`/`in` being typed, not a tonne or an inch
    // multiplying it (`3 kg t` → `3 kg to …`).
    if let Some(space) = text[all.clone()].iter().rposition(|&c| c == ' ') {
        let last = all.start + space + 1..all.end;
        let lone = last.len() == 1 && matches!(text[last.start], 't' | 'T' | 'i' | 'I');
        let before = trim(text, all.start..last.start);
        if lone && let Some((expr, _, _)) = quantity(calc, text, &before) {
            // shown as typed: it isn't a keyword yet
            return Some(Query::Unfinished {
                expr: Some(expr),
                keyword: last.end..last.end,
            });
        }
    }
    quantity(calc, text, &all).map(|(expr, u, us)| Query::Quantity {
        expr,
        unit: (u, us),
    })
}
