//! The paper tape. A plain run of additions and subtractions prints like an adding
//! machine (one entry per line, then the total with an item count); anything else
//! prints as the expression followed by its total.

use crate::eval::{Angle, Calc, Number};
use crate::mathline::MathLine;
use crate::parser::{BinOp, Expr, Node};
use crate::pretty;

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum TapeSym {
    Plus,
    Minus,
    /// A total, printed bold under a rule with `=`.
    Total,
    /// An expression line, no symbol.
    None,
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq)]
pub struct TapeLine {
    pub text: MathLine,
    pub sym: TapeSym,
    /// Printed red.
    pub negative: bool,
    /// Item count printed at the left of an adding-machine total.
    pub count: Option<usize>,
    /// What clicking the line inserts (ASCII, reparseable).
    pub reuse: Option<String>,
}

/// `ans` is the previous answer the expression continues from, if any.
pub(crate) fn lines(
    calc: &mut Calc,
    ast: &Expr,
    angle: Angle,
    result: &Number,
    ans: Option<&Number>,
) -> Vec<TapeLine> {
    let ans_plain = ans.map(|n| calc.format_plain(n));
    let ans_shown = ans.map(|n| calc.format_display(n, crate::editor::ANS_DIGITS));
    let total_plain = calc.format_plain(result);
    let negative = total_plain.starts_with('-');
    let total = |text: String, count| TapeLine {
        text: MathLine::plain(&text),
        sym: TapeSym::Total,
        negative,
        count,
        reuse: Some(total_plain.clone()),
    };

    let mut entries = Vec::new();
    if collect(ast, false, ans_plain.as_deref(), &mut entries) && entries.len() >= 2 {
        let decimals = entries
            .iter()
            .map(|(lit, _)| decimals(lit))
            .max()
            .unwrap_or(0);
        let count = entries.len();
        let text = pad_decimals(&calc.format_display(result, 16), decimals);
        let mut out: Vec<TapeLine> = entries
            .into_iter()
            .map(|(lit, minus)| TapeLine {
                text: MathLine::plain(&pretty::number(&lit)),
                sym: if minus { TapeSym::Minus } else { TapeSym::Plus },
                negative: false,
                count: None,
                // a subtracted entry is reused with its sign
                reuse: Some(if minus { format!("-{lit}") } else { lit }),
            })
            .collect();
        out.push(total(text, Some(count)));
        return out;
    }

    let text = calc.format_display(result, 16);
    vec![
        TapeLine {
            text: pretty::print(ast, angle, ans_shown.as_deref()),
            sym: TapeSym::None,
            negative: false,
            count: None,
            reuse: None,
        },
        total(text, None),
    ]
}

/// Flattens `a + b − c` over plain literals (and the previous answer, `ans` in plain
/// form) into `(literal, subtracted)`; false if the expression is anything else.
fn collect(e: &Expr, minus: bool, ans: Option<&str>, out: &mut Vec<(String, bool)>) -> bool {
    match &e.node {
        Node::Num(lit) if !lit.contains('E') => {
            out.push((lit.clone(), minus));
            true
        }
        Node::Ans => match ans {
            Some(a) if !a.contains('E') => {
                match a.strip_prefix('-') {
                    Some(pos) => out.push((pos.to_string(), !minus)),
                    None => out.push((a.to_string(), minus)),
                }
                true
            }
            _ => false,
        },
        Node::Neg(x) => matches!(&x.node, Node::Num(_) | Node::Ans) && collect(x, !minus, ans, out),
        Node::Bin(op @ (BinOp::Add | BinOp::Sub), l, r) => {
            collect(l, minus, ans, out) && collect(r, minus ^ (*op == BinOp::Sub), ans, out)
        }
        _ => false,
    }
}

fn decimals(lit: &str) -> usize {
    lit.split_once('.').map_or(0, |(_, f)| f.len())
}

/// `1,504.2` → `1,504.20` when the entries were typed with two decimals.
fn pad_decimals(s: &str, want: usize) -> String {
    if want == 0 || s.contains('E') {
        return s.to_string();
    }
    let have = decimals(s);
    if have >= want {
        return s.to_string();
    }
    let mut out = s.to_string();
    if have == 0 {
        out.push('.');
    }
    out.push_str(&"0".repeat(want - have));
    out
}
