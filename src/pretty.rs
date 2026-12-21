//! Prints a parsed expression the way it is shown after Enter and on the tape:
//! `√2 × π² + sin(30°)`, with powers raised and roots drawn (see `MathLine`).

use crate::eval::{Angle, Calc, CalcError};
use crate::format::group;
use crate::lexer::{Const, Func};
use crate::mathline::MathLine;
use crate::parser::{self, BinOp, Expr, Node};

/// The committed form of `src`, with math symbols, separators, raised powers and drawn
/// roots. With no previous answer to show, `Ans` prints as the word.
pub fn pretty(calc: &Calc, src: &str, angle: Angle) -> Result<MathLine, CalcError> {
    Ok(print(&calc.parse(src)?, angle, None))
}

/// `ans` is how the previous answer reads on screen (`1,500`, `−2`).
pub(crate) fn print(e: &Expr, angle: Angle, ans: Option<&str>) -> MathLine {
    let mut out = MathLine::new();
    Printer { angle, ans }.write(e, 0, 0, &mut out);
    out
}

const ADD: u8 = 1;
const MUL: u8 = 2;
const NEG: u8 = 3;
const POW: u8 = 4;
const POSTFIX: u8 = 5;
const ATOM: u8 = 6;

fn prec(e: &Expr) -> u8 {
    match &e.node {
        Node::Bin(BinOp::Add | BinOp::Sub, ..) | Node::PercentOf(..) => ADD,
        Node::Bin(BinOp::Mul | BinOp::Div | BinOp::Juxt, ..) => MUL,
        Node::Neg(_) => NEG,
        Node::Bin(BinOp::Pow, ..) => POW,
        Node::Percent(_) => POSTFIX,
        // √ written without brackets binds like a sign: (√4)% and (√2)² need theirs.
        Node::Call(Func::Sqrt, _) => NEG,
        // 1.5E3 prints as 1.5 × 10³, a product: 1 ÷ (2 × 10³) and (2 × 10³)² keep brackets.
        Node::Num(lit) if lit.contains('E') => MUL,
        Node::Num(_) | Node::Const(_) | Node::Ans | Node::Call(..) => ATOM,
    }
}

struct Printer<'a> {
    angle: Angle,
    ans: Option<&'a str>,
}

impl Printer<'_> {
    /// Writes `e` at `level` (0 on the line, 1 raised, …), bracketed if it binds looser
    /// than `need`.
    fn write(&self, e: &Expr, need: u8, level: u8, out: &mut MathLine) {
        let angle = self.angle;
        let paren = prec(e) < need;
        if paren {
            out.push_char('(', level);
        }
        match &e.node {
            Node::Num(lit) => number_into(lit, level, out),
            Node::Const(Const::Pi) => out.push_char('π', level),
            Node::Const(Const::E) => out.push_char('e', level),
            Node::Ans => match self.ans {
                // A negative answer is one value: (−2)² is 4, not −4.
                Some(a) if a.starts_with('−') => {
                    out.push_char('(', level);
                    out.push(a, level);
                    out.push_char(')', level);
                }
                Some(a) => out.push(a, level),
                None => out.push("Ans", level),
            },
            Node::Neg(x) => {
                out.push_char('−', level);
                self.write(x, NEG, level, out);
            }
            Node::Percent(x) => {
                self.write(x, POSTFIX, level, out);
                out.push_char('%', level);
            }
            Node::PercentOf(op, base, pct) => {
                self.write(base, ADD, level, out);
                out.push(if *op == '+' { " + " } else { " − " }, level);
                self.write(pct, POSTFIX, level, out);
                out.push_char('%', level);
            }
            Node::Bin(op, l, r) => match op {
                BinOp::Add | BinOp::Sub => {
                    self.write(l, ADD, level, out);
                    out.push(if *op == BinOp::Add { " + " } else { " − " }, level);
                    // a + (b + c% + d) keeps its brackets: without them c% would be a percent of a + b.
                    let grouped = *op == BinOp::Sub || percent_first(r);
                    self.write(r, if grouped { MUL } else { ADD }, level, out);
                }
                BinOp::Mul | BinOp::Div => {
                    self.write(l, MUL, level, out);
                    out.push(if *op == BinOp::Mul { " × " } else { " ÷ " }, level);
                    self.write(r, if *op == BinOp::Mul { MUL } else { NEG }, level, out);
                }
                BinOp::Juxt => {
                    self.write(l, MUL, level, out);
                    let mut right = MathLine::new();
                    // A signed factor keeps its brackets: 2(−3) is a product, 2−3 is not.
                    // (2√9 is fine as it is: the √ takes the 9 and the pair multiplies.)
                    let need = if matches!(r.node, Node::Call(Func::Sqrt, _)) {
                        NEG
                    } else {
                        POW
                    };
                    self.write(r, need, level, &mut right);
                    // Two numbers side by side would read as one: spell the × out.
                    let digit_next = right.first_char().is_some_and(|c| c.is_ascii_digit());
                    let digit_before = out.last_char().is_some_and(|c| c.is_ascii_digit());
                    if digit_next || (digit_before && right.first_char() == Some('e')) {
                        out.push(" × ", level);
                    }
                    out.append(right);
                }
                BinOp::Pow => {
                    self.write(l, POSTFIX, level, out);
                    // Being raised shows what the power covers, so it needs no brackets.
                    self.write(r, 0, level.saturating_add(1), out);
                }
            },
            Node::Call(f, x) => {
                if *f == Func::Sqrt {
                    // The bar over the argument shows what the root covers.
                    let root = out.open_root(level);
                    self.write(x, 0, level, out);
                    out.close_root(root);
                } else {
                    let (name, inverse) = name(*f);
                    out.push(name, level);
                    if inverse {
                        out.push("−1", level.saturating_add(1));
                    }
                    out.push_char('(', level);
                    self.write(x, 0, level, out);
                    let trig = matches!(f, Func::Sin | Func::Cos | Func::Tan);
                    let literal = matches!(&x.node, Node::Num(_))
                        || matches!(&x.node, Node::Neg(n) if matches!(n.node, Node::Num(_)));
                    if trig && literal && angle == Angle::Deg {
                        out.push_char('°', level);
                    }
                    out.push_char(')', level);
                }
            }
        }
        if paren {
            out.push_char(')', level);
        }
    }
}

/// Whether the leftmost additive step of `e` is a percent-of (`b + c%`, `b + c% + d`), so
/// dropping brackets around `e` would change that percent's base.
fn percent_first(e: &Expr) -> bool {
    match &e.node {
        // a bare `10%` (or `−10%`, `−−10%`) leading the group would become a percent of
        // what's before it
        Node::PercentOf(..) => true,
        _ if parser::is_signed_percent(e) => true,
        Node::Bin(BinOp::Add | BinOp::Sub, l, _) => percent_first(l),
        _ => false,
    }
}

/// A function's name as shown, and whether it is an inverse (shown with a raised −1).
fn name(f: Func) -> (&'static str, bool) {
    match f {
        Func::Sqrt => ("√", false),
        Func::Sin => ("sin", false),
        Func::Cos => ("cos", false),
        Func::Tan => ("tan", false),
        Func::Asin => ("sin", true),
        Func::Acos => ("cos", true),
        Func::Atan => ("tan", true),
        Func::Ln => ("ln", false),
        Func::Log => ("log", false),
    }
}

/// A literal as typed, with separators in its whole part, and scientific notation as a
/// power of ten: `1250.5` → `1,250.5`, `1.5E3` → `1.5 × 10³`.
fn number_into(lit: &str, level: u8, out: &mut MathLine) {
    match lit.split_once('E') {
        Some((mant, exp)) => {
            out.push(&number(mant), level);
            out.push(" × 10", level);
            let exp = exp.strip_prefix('+').unwrap_or(exp);
            out.push(&exp.replace('-', "−"), level.saturating_add(1));
        }
        None => out.push(&number(lit), level),
    }
}

/// A literal without an exponent, with separators in its whole part (`1250.5` → `1,250.5`).
pub(crate) fn number(lit: &str) -> String {
    match lit.split_once('.') {
        Some((int, frac)) => format!(
            "{}.{frac}",
            if int.is_empty() {
                "0".into()
            } else {
                group(int)
            }
        ),
        None => group(lit),
    }
}
