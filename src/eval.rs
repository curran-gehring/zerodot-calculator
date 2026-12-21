//! Evaluates a parsed expression with binary floating point at 320 bits (about 96 decimal
//! digits); sums and differences are exact. Results are shown to at most 32 significant
//! digits, so the rounding error of decimal inputs like 0.1 never reaches the screen.
//!
//! Every value carries a bound on its absolute error (none for exact values such as 2^300
//! or 0.5). A cancellation that leaves only that much (0.3 − 0.1 − 0.2) is an exact zero;
//! anything larger ((1 + 1E-90) − 1, (2^400 + 0.1) − 2^400) is a real answer and is kept.

use astro_float::{BigFloat, Consts, Radix, RoundingMode};

use crate::Span;
use crate::format::{self, Decimal};
use crate::lexer::{self, Const, Func};
use crate::parser::{self, BinOp, Expr, Node};
use crate::units::{self, Unit};

const P: usize = 320;
const RM: RoundingMode = RoundingMode::ToEven;
/// Function results smaller than 2^-SNAP relative to their inputs are rounding noise.
const SNAP: i32 = 280;
/// Sums and differences are exact up to this many bits, and rounded only past it.
const SUM_P: usize = 4096;
/// A cancellation result within 2^NOISE_MARGIN of its error bound is that noise.
const NOISE_MARGIN: i32 = 8;
/// sin/cos snapping never reaches above 2^-(SNAP - TRIG_ARG_CAP): past a 2^140 argument the
/// reduction noise is no longer smaller than real values, and nothing is snapped beyond that.
const TRIG_ARG_CAP: i32 = 140;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Angle {
    Deg,
    Rad,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CalcError {
    /// Nothing typed.
    Empty,
    /// The expression stops where an operand is still needed (`2+`).
    Incomplete,
    Syntax {
        at: Span,
    },
    UnknownName {
        at: Span,
    },
    DivideByZero {
        at: Span,
    },
    /// Outside a function's domain: √ of a negative, ln 0, tan 90°, asin 2, (−8)^0.5.
    Domain {
        at: Span,
    },
    /// The result is too large to represent.
    Overflow,
    /// A unit that can't be used here: unknown, needing more words (`bu`), or a different
    /// kind of quantity from the one converted (`3 kg to ft`).
    Units {
        at: Span,
    },
}

impl CalcError {
    /// Where to underline, if the error has a place.
    pub fn span(&self) -> Option<Span> {
        match self {
            CalcError::Syntax { at }
            | CalcError::UnknownName { at }
            | CalcError::DivideByZero { at }
            | CalcError::Domain { at }
            | CalcError::Units { at } => Some(at.clone()),
            _ => None,
        }
    }
}

/// A computed value.
#[derive(Debug, Clone)]
pub struct Number(V);

/// A value and the binary exponent bounding its absolute error (None: exact).
#[derive(Debug, Clone)]
struct V {
    x: BigFloat,
    err: Option<i32>,
}

/// Binary exponent of `x`; zero counts as far below any other value. (astro-float gives
/// zero an exponent too, so it has to be checked first.)
fn exp(x: &BigFloat) -> i32 {
    if x.is_zero() {
        return i32::MIN / 4;
    }
    x.exponent().unwrap_or(i32::MIN / 4)
}

impl V {
    /// A freshly computed value whose only error is its own rounding, if any.
    fn rounded(x: BigFloat) -> V {
        let err = x.inexact().then(|| exp(&x) - P as i32);
        V { x, err }
    }

    /// The error relative to the value, as a binary exponent (0 for a noisy zero).
    fn rel(&self) -> Option<i32> {
        self.err.map(|e| {
            if self.x.is_zero() {
                0
            } else {
                e - exp(&self.x)
            }
        })
    }

    /// A value computed from `ins` by a rounding operation (×, ÷, powers, functions): its
    /// relative error is the worst input's, plus a little, and at least its own rounding.
    fn derived(x: BigFloat, ins: &[&V]) -> V {
        let worst = ins.iter().filter_map(|v| v.rel()).max();
        let rel = match (worst, x.inexact()) {
            (None, false) => None,
            (None, true) => Some(-(P as i32)),
            (Some(r), _) => Some(r.max(-(P as i32)) + 2),
        };
        let err = rel.map(|r| exp(&x).saturating_add(r));
        V { x, err }
    }
}

pub struct Calc {
    cc: Consts,
    /// The value `Ans` stands for while evaluating.
    ans: Option<V>,
}

impl Default for Calc {
    fn default() -> Self {
        Self::new()
    }
}

impl Calc {
    pub fn new() -> Self {
        Calc {
            cc: Consts::new().expect("astro-float constants cache"),
            ans: None,
        }
    }

    /// Parses and evaluates `src`. Open parentheses at the end are closed for you.
    pub fn eval(&mut self, src: &str, angle: Angle) -> Result<Number, CalcError> {
        let ast = self.parse(src)?;
        self.eval_ast(&ast, angle, None)
    }

    pub(crate) fn parse(&self, src: &str) -> Result<Expr, CalcError> {
        let toks = lexer::lex(src)?;
        parser::parse(&toks, src.chars().count())
    }

    /// Evaluates a parsed expression in which `Ans` is `ans`.
    pub(crate) fn eval_ast(
        &mut self,
        ast: &Expr,
        angle: Angle,
        ans: Option<&Number>,
    ) -> Result<Number, CalcError> {
        self.ans = ans.map(|n| n.0.clone());
        let v = self.ev(ast, angle);
        self.ans = None;
        let v = v?;
        if v.x.is_inf() {
            return Err(CalcError::Overflow);
        }
        if v.x.is_nan() {
            return Err(CalcError::Domain {
                at: ast.span.clone(),
            });
        }
        Ok(Number(v))
    }

    /// For the big display: at most `sig` significant digits, thousands separators,
    /// a true minus sign, and E notation when the number won't fit plainly.
    /// Never more digits than the value's error bound vouches for.
    pub fn format_display(&mut self, n: &Number, sig: usize) -> String {
        format::display(&self.decimal(n), sig.min(reliable_digits(&n.0)))
    }

    /// For the clipboard and for chaining: 32 significant digits, ASCII, no separators,
    /// and the lexer reads it back as the same number.
    pub fn format_plain(&mut self, n: &Number) -> String {
        format::plain(&self.decimal(n), 32.min(reliable_digits(&n.0)))
    }

    fn decimal(&mut self, n: &Number) -> Decimal {
        if n.0.x.is_zero() {
            return Decimal::zero();
        }
        let s =
            n.0.x
                .format(Radix::Dec, RM, &mut self.cc)
                .expect("format a finite BigFloat");
        Decimal::parse(&s).unwrap_or_else(|| panic!("unexpected astro-float format: {s}"))
    }

    /// A whole number, exactly.
    pub(crate) fn integer(&mut self, n: i64) -> Number {
        Number(V {
            x: BigFloat::from_i64(n, P),
            err: None,
        })
    }

    /// `n`, measured in `from` (None: a plain number), expressed in `to`. The caller has
    /// checked that the two are the same kind of quantity.
    /// `n` in `from` (a plain number when None) expressed in `to`. Fails with Overflow when the
    /// answer is past the number range.
    pub(crate) fn convert(
        &mut self,
        n: &Number,
        from: Option<&Unit>,
        to: &Unit,
    ) -> Result<Number, CalcError> {
        let out = self.convert_value(n.0.clone(), from, to);
        if out.x.is_inf() || out.x.is_nan() {
            return Err(CalcError::Overflow);
        }
        Ok(Number(out))
    }

    fn convert_value(&mut self, v: V, from: Option<&Unit>, to: &Unit) -> V {
        // The source and target factors are combined first, so a value near the top of the
        // range converts whenever the answer fits (10^646456990 Mcal to Mcal).
        let one = V::rounded(self.int(1));
        // Two temperatures convert through kelvin with an offset: 70 °F is 21.1 °C.
        if let (Some(tf), Some(tt)) = (from.and_then(|u| u.temperature), to.temperature) {
            let (add_from, num, den) = units::to_kelvin(tf);
            let ratio = self.scale(one, &[(num, 1), (den, -1)], false);
            let (add_to, num, den) = units::to_kelvin(tt);
            let ratio = self.scale(ratio, &[(num, 1), (den, -1)], true);
            let add_from = V::rounded(self.num(add_from));
            let add_to = V::rounded(self.num(add_to));
            let out = times(&sum(&v, &add_from, false), &ratio);
            return sum(&out, &add_to, true);
        }
        let ratio = match from {
            Some(u) => self.scale(one, &u.factors, false),
            None => one,
        };
        let ratio = self.scale(ratio, &to.factors, true);
        times(&v, &ratio)
    }

    /// `v` times the product of factor^power (divided by it with `invert`).
    fn scale(&mut self, v: V, factors: &[(&str, i32)], invert: bool) -> V {
        let mut out = v;
        for &(f, p) in factors {
            let base = V::rounded(self.num(f));
            let k = V::derived(base.x.powi(p.unsigned_abs() as usize, P, RM), &[&base]);
            out = if (p > 0) != invert {
                V::derived(out.x.mul(&k.x, P, RM), &[&out, &k])
            } else {
                V::derived(out.x.div(&k.x, P, RM), &[&out, &k])
            };
        }
        out
    }

    fn num(&mut self, lit: &str) -> BigFloat {
        BigFloat::parse(lit, Radix::Dec, P, RM, &mut self.cc)
    }

    fn int(&mut self, n: u64) -> BigFloat {
        BigFloat::from_u64(n, P)
    }

    fn ev(&mut self, e: &Expr, angle: Angle) -> Result<V, CalcError> {
        let at = || e.span.clone();
        Ok(match &e.node {
            Node::Num(lit) => {
                let v = self.num(lit);
                if v.is_nan() {
                    return Err(CalcError::Syntax { at: at() });
                }
                V::rounded(v)
            }
            Node::Const(Const::Pi) => V::rounded(self.cc.pi(P, RM)),
            Node::Const(Const::E) => V::rounded(self.cc.e(P, RM)),
            Node::Ans => match &self.ans {
                Some(v) => v.clone(),
                None => return Err(CalcError::Syntax { at: at() }),
            },
            Node::Neg(x) => {
                let v = self.ev(x, angle)?;
                V {
                    x: v.x.neg(),
                    err: v.err,
                }
            }
            Node::Percent(x) => {
                let v = self.ev(x, angle)?;
                let h = self.int(100);
                V::derived(v.x.div(&h, P, RM), &[&v])
            }
            Node::PercentOf(op, base, pct) => {
                let b = self.ev(base, angle)?;
                let p = self.ev(pct, angle)?;
                let h = self.int(100);
                let part = V::derived(b.x.mul(&p.x, P, RM).div(&h, P, RM), &[&b, &p]);
                sum(&b, &part, *op == '-')
            }
            Node::Bin(op, l, r) => {
                let a = self.ev(l, angle)?;
                let b = self.ev(r, angle)?;
                match op {
                    BinOp::Add => sum(&a, &b, false),
                    BinOp::Sub => sum(&a, &b, true),
                    BinOp::Mul | BinOp::Juxt => V::derived(a.x.mul(&b.x, P, RM), &[&a, &b]),
                    BinOp::Div => {
                        if b.x.is_zero() {
                            return Err(CalcError::DivideByZero { at: r.span.clone() });
                        }
                        V::derived(a.x.div(&b.x, P, RM), &[&a, &b])
                    }
                    BinOp::Pow => {
                        // A negative base needs a whole power; one computed within its own
                        // error of a whole number (log 1000) is that number.
                        let whole = b.x.round(0, RM);
                        let near_whole = !b.x.is_int()
                            && b.err
                                .is_some_and(|e| exp(&b.x.sub(&whole, P, RM)) < e + NOISE_MARGIN);
                        let power = if a.x.is_negative() && near_whole {
                            &whole
                        } else {
                            &b.x
                        };
                        let x = self.pow(&a.x, power, at())?;
                        let err = self.pow_err(&a, &b, &x);
                        V { x, err }
                    }
                }
            }
            Node::Call(f, x) => {
                let v = self.ev(x, angle)?;
                let x = self.call(*f, v.x.clone(), v.err, angle, at())?;
                let err = self.call_err(*f, &v, &x, angle);
                V { x, err }
            }
        })
    }

    fn pow(&mut self, a: &BigFloat, b: &BigFloat, at: Span) -> Result<BigFloat, CalcError> {
        if b.is_zero() {
            return Ok(self.int(1));
        }
        if a.is_zero() {
            return if b.is_negative() {
                Err(CalcError::DivideByZero { at })
            } else {
                Ok(a.clone())
            };
        }
        if b.is_int() {
            // Exact repeated squaring for ordinary integer powers.
            if let Some(n) = small_uint(&b.abs()) {
                let r = a.powi(n, P, RM);
                return Ok(if b.is_negative() {
                    self.int(1).div(&r, P, RM)
                } else {
                    r
                });
            }
        }
        if a.is_negative() {
            if !b.is_int() {
                return Err(CalcError::Domain { at });
            }
            let mag = a.abs().pow(b, P, RM, &mut self.cc);
            // An exact remainder: dividing a wide exponent by 2 at P bits could lose its .5.
            let two = self.int(2);
            let odd = !b.rem(&two).is_zero();
            return Ok(if odd { mag.neg() } else { mag });
        }
        Ok(a.pow(b, P, RM, &mut self.cc))
    }

    /// The error bound of `a^b = r`: relative error |b|·(a's relative error) plus
    /// |ln a|·(b's absolute error), plus rounding. So x^0 and 1^x are exactly 1.
    fn pow_err(&mut self, a: &V, b: &V, r: &BigFloat) -> Option<i32> {
        let rounding = r.inexact().then(|| exp(r) - P as i32 + 1);
        if r.is_zero() {
            return rounding;
        }
        let from_a = if b.x.is_zero() {
            None
        } else {
            a.rel().map(|ra| ra + exp(&b.x).max(0) + 1)
        };
        let from_b = match b.err {
            Some(eb) if !a.x.is_zero() => {
                let ln = a.x.abs().ln(P, RM, &mut self.cc);
                (!ln.is_zero()).then(|| eb + exp(&ln) + 1)
            }
            _ => None,
        };
        from_a
            .max(from_b)
            .map(|q| exp(r).saturating_add(q))
            .max(rounding)
    }

    /// The error bound of `f(v) = r`: the argument's error times how fast `f` changes
    /// there (ln keeps absolute error, tan grows it near 90°, asin near ±1), plus rounding.
    fn call_err(&mut self, f: Func, v: &V, r: &BigFloat, angle: Angle) -> Option<i32> {
        let rounding = r.inexact().then(|| exp(r) - P as i32 + 1);
        let Some(e) = v.err else { return rounding };
        // degrees: forward functions see the error scaled by π/180 < 2^-5, inverse
        // functions return degrees, scaled by 180/π < 2^6.
        let (fwd, inv) = if angle == Angle::Deg { (-5, 6) } else { (0, 0) };
        let prop = match f {
            // d√x = dx / (2√x), and never more than √dx (|√a − √b| ≤ √|a − b|),
            // which is what bounds it at 0.
            Func::Sqrt => {
                let root = (e + 1).div_euclid(2);
                if r.is_zero() {
                    root
                } else {
                    (e - exp(r)).min(root)
                }
            }
            Func::Ln | Func::Log => e - exp(&v.x) + 1, // d ln x = dx / x
            Func::Sin | Func::Cos => e + fwd,          // |sin'|, |cos'| ≤ 1
            Func::Atan => e + inv,                     // |atan'| ≤ 1
            Func::Tan => e + fwd + 2 * exp(r).max(0) + 1, // d tan = (1 + tan²) dx
            Func::Asin | Func::Acos => {
                // d asin x = dx / √(1 − x²): unbounded at ±1, where it is √(2·dx).
                let one = self.int(1);
                let rest = one.sub(&v.x.mul(&v.x, P, RM), P, RM);
                if rest.is_zero() || rest.is_negative() {
                    (e + 1) / 2 + inv + 1
                } else {
                    e - exp(&rest) / 2 + inv + 1
                }
            }
        };
        Some(prop).max(rounding)
    }

    /// `f(v)`, where `err` bounds the argument's absolute error.
    fn call(
        &mut self,
        f: Func,
        v: BigFloat,
        err: Option<i32>,
        angle: Angle,
        at: Span,
    ) -> Result<BigFloat, CalcError> {
        let domain = || Err(CalcError::Domain { at: at.clone() });
        match f {
            Func::Sqrt => {
                if v.is_negative() {
                    return domain();
                }
                Ok(v.sqrt(P, RM))
            }
            Func::Ln | Func::Log => {
                if v.is_zero() || v.is_negative() {
                    return domain();
                }
                let ln = v.ln(P, RM, &mut self.cc);
                if f == Func::Ln {
                    return Ok(ln);
                }
                let ten = self.int(10);
                let ln10 = ten.ln(P, RM, &mut self.cc);
                Ok(ln.div(&ln10, P, RM))
            }
            Func::Sin | Func::Cos | Func::Tan => self.trig(f, v, err, angle, at),
            Func::Asin | Func::Acos | Func::Atan => {
                let one = self.int(1);
                if f != Func::Atan && v.abs().cmp(&one) == Some(1) {
                    return domain();
                }
                let r = match f {
                    Func::Asin => v.asin(P, RM, &mut self.cc),
                    Func::Acos => v.acos(P, RM, &mut self.cc),
                    _ => v.atan(P, RM, &mut self.cc),
                };
                Ok(match angle {
                    Angle::Rad => r,
                    Angle::Deg => {
                        let pi = self.cc.pi(P, RM);
                        let d = self.int(180);
                        r.mul(&d, P, RM).div(&pi, P, RM)
                    }
                })
            }
        }
    }

    fn trig(
        &mut self,
        f: Func,
        v: BigFloat,
        err: Option<i32>,
        angle: Angle,
        at: Span,
    ) -> Result<BigFloat, CalcError> {
        if angle == Angle::Deg {
            // Reduce exactly in degrees so whole multiples of 90° give exact answers.
            let full = self.int(360);
            // An exact remainder (sign of the angle): huge whole angles reduce exactly
            // (2^400 → 16°) and a tiny negative angle stays tiny instead of rounding to 360.
            // A whole negative angle then moves into 0..360 exactly.
            let mut r = v.rem(&full);
            if r.is_int() && r.is_negative() {
                r = r.add(&full, P, RM);
            }
            if r.is_int() {
                if let Some(deg) = small_uint(&r) {
                    if deg % 90 == 0 {
                        let (s, c): (i64, i64) = match deg / 90 % 4 {
                            0 => (0, 1),
                            1 => (1, 0),
                            2 => (0, -1),
                            _ => (-1, 0),
                        };
                        let k = |x: i64, me: &mut Self| {
                            let m = me.int(x.unsigned_abs());
                            if x < 0 { m.neg() } else { m }
                        };
                        return match f {
                            Func::Sin => Ok(k(s, self)),
                            Func::Cos => Ok(k(c, self)),
                            _ if c == 0 => Err(CalcError::Domain { at }),
                            _ => Ok(k(s * c, self)),
                        };
                    }
                }
            }
            let pi = self.cc.pi(P, RM);
            let d = self.int(180);
            let rad = r.mul(&pi, P, RM).div(&d, P, RM);
            // π/180 < 2^-5, so the angle's error shrinks; the conversion adds its rounding.
            let rad_err = err.map(|e| e - 5).max(Some(exp(&rad) - P as i32 + 2));
            return self.trig(f, rad, rad_err, Angle::Rad, at);
        }
        // sin and cos change no faster than their argument, so their noise is the argument's
        // error (and its rounding); a result within that is zero. Past a 2^TRIG_ARG_CAP
        // argument that noise is no longer meaningful, so it is capped.
        let noise = err
            .max(Some(exp(&v) - P as i32))
            .unwrap_or(i32::MIN / 4)
            .min(TRIG_ARG_CAP - SNAP);
        let s = snap_unit(v.sin(P, RM, &mut self.cc), noise);
        let c = snap_unit(v.cos(P, RM, &mut self.cc), noise);
        match f {
            Func::Sin => Ok(s),
            Func::Cos => Ok(c),
            _ => {
                if c.is_zero() {
                    return Err(CalcError::Domain { at });
                }
                Ok(s.div(&c, P, RM))
            }
        }
    }
}

/// `n` when `x` is a non-negative integer that fits comfortably in a usize.
fn small_uint(x: &BigFloat) -> Option<usize> {
    if !x.is_int() || x.is_negative() {
        return None;
    }
    if x.is_zero() {
        return Some(0);
    }
    let e = x.exponent()?;
    if e > 40 {
        return None;
    }
    let mut n: usize = 0;
    let mut rest = x.clone();
    // Peel off bits from the top; at most 40 iterations.
    for bit in (0..e as u32).rev() {
        let w = BigFloat::from_u64(1u64 << bit, P);
        if rest.cmp(&w) != Some(-1) {
            rest = rest.sub(&w, P, RM);
            n |= 1 << bit;
        }
    }
    Some(n)
}

/// Significant decimal digits of `v` that its error bound leaves correct.
fn reliable_digits(v: &V) -> usize {
    match v.err {
        Some(e) if !v.x.is_zero() => {
            let bits = exp(&v.x).saturating_sub(e).saturating_sub(1).max(4);
            (f64::from(bits) * std::f64::consts::LOG10_2)
                .floor()
                .max(1.0) as usize
        }
        _ => usize::MAX,
    }
}

/// `a + b`, or `a − b` when `minus`, computed exactly (up to SUM_P bits). Its error is
/// its inputs' errors added (plus any rounding past SUM_P). When the inputs cancel here
/// (the result is far below the larger input) and what's left is no bigger than that
/// error, it is cancellation noise and becomes an exact zero. Without cancellation nothing
/// is snapped, so a zero carrying uncertainty never swallows a value added to it.
fn times(a: &V, b: &V) -> V {
    V::derived(a.x.mul(&b.x, P, RM), &[a, b])
}

fn sum(a: &V, b: &V, minus: bool) -> V {
    let x = if minus {
        a.x.sub(&b.x, SUM_P, RM)
    } else {
        a.x.add(&b.x, SUM_P, RM)
    };
    let carried = a.err.max(b.err).map(|e| e + 1);
    let rounding = x.inexact().then(|| exp(&x) - SUM_P as i32);
    let err = carried.max(rounding);
    if x.is_zero() {
        // Equal values cancel exactly: the same input rounds the same way (0.1 − 0.1).
        return V { x, err: None };
    }
    let cancelled = exp(&x) < exp(&a.x).max(exp(&b.x)) - 1;
    match err {
        Some(e) if cancelled && exp(&x) < e + NOISE_MARGIN => V {
            x: BigFloat::from_u64(0, P),
            err,
        },
        _ => V { x, err },
    }
}

/// A sin/cos value no bigger than the noise its argument carries is zero (sin π).
fn snap_unit(x: BigFloat, noise: i32) -> BigFloat {
    if !x.is_zero() && exp(&x) < noise + NOISE_MARGIN {
        BigFloat::from_u64(0, P)
    } else {
        x
    }
}

impl CalcError {
    /// The same error with its place moved `by` chars right (for an error found in part of
    /// a line).
    pub(crate) fn shifted(self, by: usize) -> CalcError {
        let mv = |at: Span| at.start + by..at.end + by;
        match self {
            CalcError::Syntax { at } => CalcError::Syntax { at: mv(at) },
            CalcError::UnknownName { at } => CalcError::UnknownName { at: mv(at) },
            CalcError::DivideByZero { at } => CalcError::DivideByZero { at: mv(at) },
            CalcError::Domain { at } => CalcError::Domain { at: mv(at) },
            CalcError::Units { at } => CalcError::Units { at: mv(at) },
            other => other,
        }
    }
}
