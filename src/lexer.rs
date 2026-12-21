//! Turns typed text into tokens. Positions are char indices into the source.

use crate::Span;
use crate::eval::CalcError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Func {
    Sqrt,
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Ln,
    Log,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Const {
    Pi,
    E,
}

/// Stands in the typed text for the previous answer, which the editor keeps exactly.
pub const ANS: char = '\u{E000}';

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    /// A number literal, normalised to ASCII (`1.5E+3`).
    Num(String),
    Const(Const),
    /// The previous answer.
    Ans,
    Func(Func),
    /// One of `+ - * / ^ %`, after mapping `× ÷ −`.
    Op(char),
    LParen,
    RParen,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub tok: Tok,
    pub span: Span,
}

/// Names, longest first so a run of letters splits greedily (`epi` = e·π, `asin` before `sin`).
const NAMES: &[(&str, Tok)] = &[
    ("sqrt", Tok::Func(Func::Sqrt)),
    ("sq", Tok::Func(Func::Sqrt)), // short for sqrt (after it, so sqrt still matches whole)
    ("asin", Tok::Func(Func::Asin)),
    ("acos", Tok::Func(Func::Acos)),
    ("atan", Tok::Func(Func::Atan)),
    ("sin", Tok::Func(Func::Sin)),
    ("cos", Tok::Func(Func::Cos)),
    ("tan", Tok::Func(Func::Tan)),
    ("log", Tok::Func(Func::Log)),
    ("ln", Tok::Func(Func::Ln)),
    ("pi", Tok::Const(Const::Pi)),
    ("e", Tok::Const(Const::E)),
];

pub fn lex(src: &str) -> Result<Vec<Token>, CalcError> {
    let cs: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        let start = i;
        match c {
            ' ' | '\t' => i += 1,
            '0'..='9' | '.' => {
                let (lit, end) = number(&cs, i)?;
                out.push(Token {
                    tok: Tok::Num(lit),
                    span: start..end,
                });
                i = end;
            }
            '+' | '-' | '*' | '/' | '^' | '%' | '×' | '÷' | '−' | '·' => {
                let op = match c {
                    '×' | '·' => '*',
                    '÷' => '/',
                    '−' => '-',
                    o => o,
                };
                out.push(Token {
                    tok: Tok::Op(op),
                    span: start..start + 1,
                });
                i += 1;
            }
            '(' => {
                out.push(Token {
                    tok: Tok::LParen,
                    span: start..start + 1,
                });
                i += 1;
            }
            ')' => {
                out.push(Token {
                    tok: Tok::RParen,
                    span: start..start + 1,
                });
                i += 1;
            }
            ANS => {
                out.push(Token {
                    tok: Tok::Ans,
                    span: start..start + 1,
                });
                i += 1;
            }
            'π' => {
                out.push(Token {
                    tok: Tok::Const(Const::Pi),
                    span: start..start + 1,
                });
                i += 1;
            }
            '√' => {
                out.push(Token {
                    tok: Tok::Func(Func::Sqrt),
                    span: start..start + 1,
                });
                i += 1;
            }
            c if c.is_ascii_alphabetic() => {
                let mut end = i;
                while end < cs.len() && cs[end].is_ascii_alphabetic() {
                    end += 1;
                }
                let run: String = cs[i..end].iter().collect::<String>().to_ascii_lowercase();
                let mut k = 0;
                while k < run.len() {
                    let rest = &run[k..];
                    match NAMES.iter().find(|(n, _)| rest.starts_with(n)) {
                        Some((n, tok)) => {
                            out.push(Token {
                                tok: tok.clone(),
                                span: i + k..i + k + n.len(),
                            });
                            k += n.len();
                        }
                        None => return Err(CalcError::UnknownName { at: i + k..end }),
                    }
                }
                i = end;
            }
            _ => {
                return Err(CalcError::Syntax {
                    at: start..start + 1,
                });
            }
        }
    }
    Ok(out)
}

/// Reads `digits[.digits][E[+-]digits]`. A lowercase `e` is always the constant.
fn number(cs: &[char], mut i: usize) -> Result<(String, usize), CalcError> {
    let mut lit = String::new();
    let mut seen_dot = false;
    let mut digits = 0;
    while i < cs.len() && (cs[i].is_ascii_digit() || cs[i] == '.') {
        if cs[i] == '.' {
            if seen_dot {
                return Err(CalcError::Syntax { at: i..i + 1 });
            }
            seen_dot = true;
        } else {
            digits += 1;
        }
        lit.push(cs[i]);
        i += 1;
    }
    if digits == 0 {
        return Err(CalcError::Syntax {
            at: i - lit.chars().count()..i,
        });
    }
    if i < cs.len() && cs[i] == 'E' {
        let mut j = i + 1;
        let mut exp = String::from("E");
        if j < cs.len() && (cs[j] == '+' || cs[j] == '-' || cs[j] == '−') {
            exp.push(if cs[j] == '+' { '+' } else { '-' });
            j += 1;
        }
        let d0 = j;
        while j < cs.len() && cs[j].is_ascii_digit() {
            exp.push(cs[j]);
            j += 1;
        }
        if j == d0 {
            // `2E` or `2E−` at the end is still being typed.
            return Err(if j == cs.len() {
                CalcError::Incomplete
            } else {
                CalcError::Syntax { at: i..j }
            });
        }
        lit.push_str(&exp);
        i = j;
    }
    Ok((lit, i))
}
