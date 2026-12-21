//! Precedence-climbing parser.
//!
//! ```text
//! add     := mul (('+' | '-') mul)*          a ± b%  means  a ± a·b/100
//! mul     := unary (('*' | '/') unary | unary)*   juxtaposition multiplies: 2π, 3(4+1)
//! unary   := ('-' | '+') unary | pow
//! pow     := postfix ('^' unary)?             right-associative; -2^2 = -4
//! postfix := primary '%'*
//! primary := number | const | func arg | '(' add ')'
//! arg     := '(' add ')' | unary-without-juxtaposition   so sin30 + 1 = sin(30) + 1
//! ```
//! A `(` left open at the end of input is closed automatically.

use crate::Span;
use crate::eval::CalcError;
use crate::lexer::{Const, Func, Tok, Token};

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Num(String),
    Const(Const),
    /// The previous answer.
    Ans,
    Neg(Box<Expr>),
    Bin(BinOp, Box<Expr>, Box<Expr>),
    /// `x%` = x/100.
    Percent(Box<Expr>),
    /// `base ± pct%` = base ± base·pct/100. `op` is `+` or `-`.
    PercentOf(char, Box<Expr>, Box<Expr>),
    Call(Func, Box<Expr>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    /// Multiplication written without an operator (2π).
    Juxt,
    Div,
    Pow,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    pub node: Node,
    pub span: Span,
}

pub fn parse(tokens: &[Token], src_len: usize) -> Result<Expr, CalcError> {
    if tokens.is_empty() {
        return Err(CalcError::Empty);
    }
    let mut p = Parser {
        t: tokens,
        i: 0,
        src_len,
    };
    let e = p.add()?;
    if let Some(t) = p.peek() {
        return Err(CalcError::Syntax { at: t.span.clone() });
    }
    Ok(e)
}

struct Parser<'a> {
    t: &'a [Token],
    i: usize,
    src_len: usize,
}

fn bx(e: Expr) -> Box<Expr> {
    Box::new(e)
}

/// `x%` under any number of signs, as (whether the signs negate it, x); otherwise `e` back.
fn signed_percent(e: Expr) -> Result<(bool, Box<Expr>), Expr> {
    if !is_signed_percent(&e) {
        return Err(e);
    }
    let (mut negated, mut cur) = (false, e);
    loop {
        match cur.node {
            Node::Percent(pct) => return Ok((negated, pct)),
            Node::Neg(x) => {
                negated = !negated;
                cur = *x;
            }
            _ => unreachable!("is_signed_percent checked the shape"),
        }
    }
}

/// Whether `e` is `x%` under any number of signs.
pub(crate) fn is_signed_percent(e: &Expr) -> bool {
    match &e.node {
        Node::Percent(_) => true,
        Node::Neg(x) => is_signed_percent(x),
        _ => false,
    }
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Token> {
        self.t.get(self.i)
    }

    fn is_op(&self, ops: &[char]) -> Option<char> {
        match self.peek() {
            Some(Token {
                tok: Tok::Op(c), ..
            }) if ops.contains(c) => Some(*c),
            _ => None,
        }
    }

    fn starts_operand(&self) -> bool {
        matches!(
            self.peek(),
            Some(Token {
                tok: Tok::Num(_) | Tok::Const(_) | Tok::Ans | Tok::Func(_) | Tok::LParen,
                ..
            })
        )
    }

    fn add(&mut self) -> Result<Expr, CalcError> {
        let mut lhs = self.mul()?;
        while let Some(op) = self.is_op(&['+', '-']) {
            self.i += 1;
            let rhs = self.mul()?;
            let span = lhs.span.start..rhs.span.end;
            lhs = match signed_percent(rhs) {
                // 200 + 10% = 220; 200 + −10% = 180: a sign flips the percent's direction.
                Ok((negated, pct)) => {
                    let dir = if negated == (op == '+') { '-' } else { '+' };
                    Expr {
                        node: Node::PercentOf(dir, bx(lhs), pct),
                        span,
                    }
                }
                Err(rhs) => {
                    let b = if op == '+' { BinOp::Add } else { BinOp::Sub };
                    Expr {
                        node: Node::Bin(b, bx(lhs), bx(rhs)),
                        span,
                    }
                }
            };
        }
        Ok(lhs)
    }

    fn mul(&mut self) -> Result<Expr, CalcError> {
        let mut lhs = self.unary()?;
        loop {
            let op = if let Some(c) = self.is_op(&['*', '/']) {
                self.i += 1;
                if c == '*' { BinOp::Mul } else { BinOp::Div }
            } else if self.starts_operand() {
                BinOp::Juxt
            } else {
                break;
            };
            let rhs = self.unary()?;
            let span = lhs.span.start..rhs.span.end;
            lhs = Expr {
                node: Node::Bin(op, bx(lhs), bx(rhs)),
                span,
            };
        }
        Ok(lhs)
    }

    fn unary(&mut self) -> Result<Expr, CalcError> {
        if let Some(op) = self.is_op(&['-', '+']) {
            let start = self.t[self.i].span.start;
            self.i += 1;
            let inner = self.unary()?;
            let span = start..inner.span.end;
            return Ok(if op == '-' {
                Expr {
                    node: Node::Neg(bx(inner)),
                    span,
                }
            } else {
                inner
            });
        }
        self.pow()
    }

    fn pow(&mut self) -> Result<Expr, CalcError> {
        let base = self.postfix()?;
        if self.is_op(&['^']).is_some() {
            self.i += 1;
            let exp = self.unary()?;
            let span = base.span.start..exp.span.end;
            return Ok(Expr {
                node: Node::Bin(BinOp::Pow, bx(base), bx(exp)),
                span,
            });
        }
        Ok(base)
    }

    fn postfix(&mut self) -> Result<Expr, CalcError> {
        let mut e = self.primary()?;
        while self.is_op(&['%']).is_some() {
            let end = self.t[self.i].span.end;
            self.i += 1;
            let span = e.span.start..end;
            e = Expr {
                node: Node::Percent(bx(e)),
                span,
            };
        }
        Ok(e)
    }

    fn primary(&mut self) -> Result<Expr, CalcError> {
        let Some(t) = self.peek().cloned() else {
            return Err(CalcError::Incomplete);
        };
        self.i += 1;
        match t.tok {
            Tok::Num(s) => Ok(Expr {
                node: Node::Num(s),
                span: t.span,
            }),
            Tok::Const(c) => Ok(Expr {
                node: Node::Const(c),
                span: t.span,
            }),
            Tok::Ans => Ok(Expr {
                node: Node::Ans,
                span: t.span,
            }),
            Tok::LParen => self.paren_tail(t.span.start),
            Tok::Func(f) => {
                let arg = match self.peek() {
                    Some(Token {
                        tok: Tok::LParen,
                        span,
                    }) => {
                        let s = span.start;
                        self.i += 1;
                        self.paren_tail(s)?
                    }
                    _ => self.unary()?,
                };
                let span = t.span.start..arg.span.end;
                Ok(Expr {
                    node: Node::Call(f, bx(arg)),
                    span,
                })
            }
            Tok::Op(_) | Tok::RParen => Err(CalcError::Syntax { at: t.span }),
        }
    }

    /// After `(`: the inner expression and its `)`, which may be missing at the end of input.
    fn paren_tail(&mut self, start: usize) -> Result<Expr, CalcError> {
        let inner = self.add()?;
        let end = match self.peek() {
            Some(Token {
                tok: Tok::RParen,
                span,
            }) => {
                let e = span.end;
                self.i += 1;
                e
            }
            Some(t) => return Err(CalcError::Syntax { at: t.span.clone() }),
            None => self.src_len,
        };
        Ok(Expr {
            node: inner.node,
            span: start..end,
        })
    }
}
