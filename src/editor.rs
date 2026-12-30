//! The expression line: what has been typed, where the caret is, and what happens on Enter.

use crate::Span;
use crate::dates::{self, Date};
use crate::eval::{Angle, Calc, CalcError, Number};
use crate::lexer::{self, ANS, Func};
use crate::mathline::MathLine;
use crate::parser::{BinOp, Expr, Node};
use crate::pretty;
use crate::query::{self, Query};
use crate::tape::{self, TapeLine, TapeSym};
use crate::units;

/// Longest text accepted from the clipboard.
const MAX_PASTE: usize = 200;
/// Significant digits a previous answer shows with inside an expression.
pub(crate) const ANS_DIGITS: usize = 12;

#[derive(Clone, Default)]
pub struct Editor {
    text: Vec<char>,
    caret: usize,
    committed: Option<Committed>,
    last_good: Option<Number>,
    /// The exact value of the `ANS` placeholder in `text`, after continuing from an answer.
    ans: Option<Number>,
    /// The unit and date breakdown that go with `last_good`.
    last_unit: Option<String>,
    last_detail: Option<String>,
    /// For "today" and dates written without a year; set by the window.
    today: Option<Date>,
}

#[derive(Clone)]
struct Committed {
    repeat: Option<Expr>,
    expression: MathLine,
    result: Number,
    unit: Option<String>,
    detail: Option<String>,
    /// The result as reparseable text, for chaining.
    plain: String,
}

/// What the display should show right now.
#[derive(Debug, Clone, PartialEq)]
pub struct EditorView {
    /// The expression line, with powers raised and roots drawn. After Enter it ends in ` =`.
    pub expression: MathLine,
    /// Grey `)` to draw after the expression for parentheses still open.
    pub ghost_parens: usize,
    /// Those brackets as drawn, each at the level of what it closes, innermost first.
    pub ghost: MathLine,
    /// Caret position in `expression` chars, while editing.
    pub caret: Option<usize>,
    /// How far the caret is raised: 1 while typing a power, 0 on the line.
    pub caret_level: u8,
    pub result: String,
    /// The result is a live preview (grey) rather than a committed answer.
    pub preview: bool,
    /// Chars of `expression` to underline as the problem.
    pub error_at: Option<Span>,
    /// A problem with no place to underline, shown instead of the answer.
    pub message: Option<&'static str>,
    /// The answer's unit, shown smaller after it (`kcal/kg`, `days`).
    pub unit: Option<String>,
    /// A date span's breakdown (`1 year, 8 months, 1 day`), shown above the answer.
    pub detail: Option<String>,
}

/// What a line works out to.
struct Answer {
    value: Number,
    unit: Option<String>,
    detail: Option<String>,
}

fn is_op(c: char) -> bool {
    matches!(c, '+' | '−' | '×' | '÷' | '^' | '%')
}

/// Whether a `−` typed right after `prev` is a sign (`3×−2`, `(−2`) rather than a minus.
/// `%` closes its operand, so `5%−2` subtracts.
fn sign_follows(prev: Option<char>) -> bool {
    match prev {
        None => true,
        Some('%') => false,
        Some(c) => is_op(c) || c == '(',
    }
}

/// A plain (ASCII) number as typed characters, with a true minus sign.
fn typed_chars(plain: &str) -> Vec<char> {
    plain
        .chars()
        .map(|c| if c == '-' { '−' } else { c })
        .collect()
}

impl Editor {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn text(&self) -> String {
        self.text.iter().collect()
    }

    pub fn caret(&self) -> usize {
        self.caret
    }

    pub fn is_committed(&self) -> bool {
        self.committed.is_some()
    }

    pub fn ghost_parens(&self) -> usize {
        let mut open = 0usize;
        for &c in &self.text {
            match c {
                '(' => open += 1,
                ')' => open = open.saturating_sub(1),
                _ => {}
            }
        }
        open
    }

    /// Types one character. ASCII operators become math symbols, `pi` becomes π and
    /// `sqrt` becomes √. After Enter, an operator continues from the answer and
    /// anything else starts a new calculation.
    pub fn insert_char(&mut self, c: char) {
        let after_number = self.caret > 0 && matches!(self.text[self.caret - 1], '0'..='9' | '.');
        let c = match c {
            '*' | 'x' | 'X' => '×',
            '/' => '÷',
            '-' => '−',
            'μ' => 'µ', // Greek mu → micro sign, as the units are spelled
            // An uppercase E right after a number is an exponent (1E3); any other e is e.
            'E' if after_number && self.committed.is_none() => 'E',
            c if c.is_ascii_alphabetic() => c.to_ascii_lowercase(),
            // After a month and a day (`dec 3, 2025`) a comma separates the year; anywhere
            // else it is a thousands separator and is dropped.
            ',' if self.committed.is_none() && self.after_month_and_day() => ' ',
            c => c,
        };
        // Words need one space between them, never two.
        let beside_space = (self.caret > 0 && self.text[self.caret - 1] == ' ')
            || self.text.get(self.caret) == Some(&' ');
        if c == ' ' && self.committed.is_none() && beside_space {
            return;
        }
        let ok = c.is_ascii_digit()
            || c.is_ascii_lowercase()
            || c == 'E'
            || is_op(c)
            || matches!(c, '.' | '(' | ')' | 'π' | '√' | 'µ' | ' ');
        if !ok {
            return;
        }
        if let Some(done) = self.committed.take() {
            // An operator continues from the exact answer; anything else starts fresh.
            if is_op(c) {
                self.text = vec![ANS];
                self.ans = Some(done.result);
            } else {
                self.text.clear();
            }
            self.caret = self.text.len();
        }
        self.text.insert(self.caret, c);
        self.caret += 1;
        if c.is_ascii_lowercase() {
            self.fold_name("pi", 'π');
            self.fold_name("sqrt", '√');
        }
    }

    /// Replaces `name` just before the caret with `symbol`.
    fn fold_name(&mut self, name: &str, symbol: char) {
        let n = name.len();
        if self.caret < n {
            return;
        }
        let tail: String = self.text[self.caret - n..self.caret].iter().collect();
        if tail == name {
            self.text.splice(self.caret - n..self.caret, [symbol]);
            self.caret -= n - 1;
        }
    }

    pub fn backspace(&mut self) {
        if self.reopen() {
            return;
        }
        if self.caret == 0 {
            return;
        }
        let mut start = self.caret - 1;
        if self.text[start].is_ascii_lowercase() {
            while start > 0 && self.text[start - 1].is_ascii_lowercase() {
                start -= 1;
            }
        }
        self.text.drain(start..self.caret);
        self.caret = start;
    }

    /// After Enter, puts the answer back on the line to edit. Returns true if it did.
    fn reopen(&mut self) -> bool {
        match self.committed.take() {
            Some(done) => {
                self.text = typed_chars(&done.plain);
                self.caret = self.text.len();
                true
            }
            None => false,
        }
    }

    pub fn left(&mut self) {
        if !self.reopen() {
            self.caret = self.caret.saturating_sub(1);
        }
    }

    pub fn right(&mut self) {
        if !self.reopen() {
            self.caret = (self.caret + 1).min(self.text.len());
        }
    }

    pub fn home(&mut self) {
        self.reopen();
        self.caret = 0;
    }

    pub fn end(&mut self) {
        self.reopen();
        self.caret = self.text.len();
    }

    /// Esc / C.
    pub fn clear_all(&mut self) {
        *self = Editor {
            last_good: None,
            today: self.today,
            ..Editor::default()
        };
    }

    /// Del / CE: drops the number just before the caret.
    pub fn clear_entry(&mut self) {
        if self.committed.is_some() {
            return self.clear_all();
        }
        let (s, _) = self.number_at(self.caret);
        let removed = self.caret - s;
        self.text.drain(s..self.caret);
        self.caret -= removed;
    }

    /// The number touching position `at`, as a char range (empty if none).
    /// A scientific number (`2E−3`) is one number, exponent and its sign included.
    fn number_at(&self, at: usize) -> (usize, usize) {
        let t = &self.text;
        // The answer is one operand of its own, never part of a typed number beside it.
        if at > 0 && t[at - 1] == ANS && !(at < t.len() && (t[at].is_ascii_digit() || t[at] == '.'))
        {
            return (at - 1, at);
        }
        if at < t.len()
            && t[at] == ANS
            && !(at > 0 && (t[at - 1].is_ascii_digit() || t[at - 1] == '.'))
        {
            return (at, at + 1);
        }
        let num = |c: char| c.is_ascii_digit() || c == '.';
        let digit = |i: usize| i < t.len() && (t[i].is_ascii_digit() || t[i] == '.');
        let sign = |i: usize| i < t.len() && matches!(t[i], '−' | '+');
        let mut s = at;
        loop {
            if s > 0 && num(t[s - 1]) {
                s -= 1;
            } else if s > 1 && t[s - 1] == 'E' && digit(s - 2) {
                s -= 1;
            } else if s > 2 && sign(s - 1) && t[s - 2] == 'E' && digit(s - 3) {
                s -= 2;
            } else {
                break;
            }
        }
        let mut e = at;
        loop {
            if e < t.len() && num(t[e]) {
                e += 1;
            } else if e > 0 && t[e - 1] == 'E' && sign(e) {
                // the caret sat between an exponent's E and its sign
                e += 1;
            } else if e > s && e < t.len() && t[e] == 'E' {
                e += 1;
                if sign(e) {
                    e += 1;
                }
            } else {
                break;
            }
        }
        (s, e)
    }

    /// ± / F9: flips the sign of the number at the caret.
    pub fn negate(&mut self) {
        if let Some(done) = self.committed.take() {
            self.text = vec!['−', ANS];
            self.ans = Some(done.result);
            self.caret = self.text.len();
            return;
        }
        let (s, e) = self.number_at(self.caret);
        let t = &self.text;
        let unary = s > 0 && t[s - 1] == '−' && sign_follows(s.checked_sub(2).map(|p| t[p]));
        // π(−2), made by negating the 2 in π2: a second ± gives back π2.
        let bracketed = unary
            && s >= 2
            && t[s - 2] == '('
            && e < t.len()
            && t[e] == ')'
            && ends_operand(&t[..s - 2]);
        if bracketed {
            self.text.remove(e);
            self.text.drain(s - 2..s);
            self.caret = self.caret.min(e) - 2;
        } else if unary {
            self.text.remove(s - 1);
            self.caret -= 1;
        } else if ends_operand(&self.text[..s]) {
            // A factor written beside another (π2) is bracketed, so π2 → π(−2) stays a product.
            // The caret stays against the number, inside the brackets, ready for another ±.
            self.text.insert(e, ')');
            self.text.splice(s..s, ['(', '−']);
            self.caret = self.caret.min(e) + 2;
        } else {
            self.text.insert(s, '−');
            self.caret += 1;
        }
    }

    /// Ctrl+V. Accepts a number or expression (separators, `$` and spaces are dropped);
    /// anything the calculator can't read is refused and nothing changes.
    pub fn paste(&mut self, clip: &str) -> bool {
        // Thousands separators and `$` go, any other comma separates words (`Dec 3,2025`), and
        // runs of spaces become one (conversions and dates are words).
        let kept = without_thousands_commas(clip)
            .replace(',', " ")
            .replace('$', "")
            .replace('μ', "µ");
        let cleaned = kept.split_whitespace().collect::<Vec<_>>().join(" ");
        if cleaned.is_empty() || cleaned.chars().count() > MAX_PASTE || cleaned.contains(ANS) {
            return false;
        }
        let chars: Vec<char> = cleaned.chars().collect();
        let math = lexer::lex(&cleaned).is_ok();
        let question = || {
            matches!(
                query::recognize(&Calc::new(), &chars, self.today()),
                Some(Query::Convert { .. } | Query::Quantity { .. } | Query::Dates { .. })
            )
        };
        if !math && !question() {
            return false;
        }
        if self.committed.take().is_some() {
            self.text.clear();
            self.caret = 0;
        }
        let mapped = cleaned.chars().map(|c| match c {
            '*' => '×',
            '/' => '÷',
            '-' => '−',
            c => c,
        });
        let n = cleaned.chars().count();
        let tail = self.text.split_off(self.caret);
        self.text.extend(mapped);
        self.text.extend(tail);
        self.caret += n;
        true
    }

    /// Inserts a number taken from the tape at the caret, starting fresh after Enter.
    pub fn insert_number(&mut self, plain: &str) {
        if self.committed.take().is_some() {
            self.text.clear();
            self.caret = 0;
        }
        let mapped: Vec<char> = plain
            .chars()
            .map(|c| if c == '-' { '−' } else { c })
            .collect();
        let n = mapped.len();
        let tail = self.text.split_off(self.caret);
        self.text.extend(mapped);
        self.text.extend(tail);
        self.caret += n;
    }

    /// Enter. On success the line shows `expression =` and the answer, and the returned
    /// lines go on the tape. On failure the text stays for fixing.
    pub fn commit(&mut self, calc: &mut Calc, angle: Angle) -> Result<Vec<TapeLine>, CalcError> {
        // Reapply the outer operation using the full-precision result as its left operand.
        // A failed repeat leaves the last successful answer intact.
        let mut repeat = None;
        let previous = self
            .committed
            .as_ref()
            .map(|done| &done.result)
            .or(self.ans.as_ref());
        let shown = previous.map(|n| calc.format_display(n, ANS_DIGITS));
        let (expression, answer, lines) = match self.query(calc) {
            None => {
                let mut ast = if let Some(done) = &self.committed {
                    let Some(op) = &done.repeat else {
                        return Ok(Vec::new());
                    };
                    op.clone()
                } else {
                    calc.parse(&self.text())?
                };
                let result = calc.eval_ast(&ast, angle, previous)?;
                let lines = tape::lines(calc, &ast, angle, &result, previous);
                let expression = pretty::print(&ast, angle, shown.as_deref());
                match &mut ast.node {
                    Node::Bin(op, lhs, _) if *op != BinOp::Juxt => {
                        lhs.node = Node::Ans;
                        repeat = Some(ast);
                    }
                    Node::PercentOf(_, lhs, _) => {
                        lhs.node = Node::Ans;
                        repeat = Some(ast);
                    }
                    _ => {}
                }
                let answer = Answer {
                    value: result,
                    unit: None,
                    detail: None,
                };
                (expression, answer, lines)
            }
            Some(q) => {
                let answer = self.answer(calc, angle)?;
                let expression = self.question_line(calc, angle, &q, shown.as_deref());
                let lines = question_tape(calc, &expression, &answer);
                (expression, answer, lines)
            }
        };
        let plain = calc.format_plain(&answer.value);
        self.committed = Some(Committed {
            repeat,
            expression,
            result: answer.value.clone(),
            unit: answer.unit.clone(),
            detail: answer.detail.clone(),
            plain,
        });
        self.last_good = Some(answer.value);
        self.last_unit = answer.unit;
        self.last_detail = answer.detail;
        self.text.clear();
        self.caret = 0;
        self.ans = None;
        Ok(lines)
    }

    /// The line shown after Enter for a question: `3.4 kg → lb`, `Dec 3, 2025 → Aug 4, 2027`.
    fn question_line(&self, calc: &Calc, angle: Angle, q: &Query, ans: Option<&str>) -> MathLine {
        let math = |span: &Span| {
            let src: String = self.text[span.clone()].iter().collect();
            match calc.parse(&src) {
                Ok(ast) => pretty::print(&ast, angle, ans),
                Err(_) => MathLine::plain(&src),
            }
        };
        let mut line;
        match q {
            Query::Convert { expr, from, to, .. } => {
                line = math(expr);
                if let Some((u, _)) = from {
                    line.push(&format!(" {}", u.display), 0);
                }
                if let Ok((u, _)) = to {
                    line.push(&format!(" → {}", u.display), 0);
                }
            }
            Query::Quantity { expr, unit } => {
                line = math(expr);
                line.push(&format!(" {}", unit.0.display), 0);
            }
            Query::Dates { a, b, .. } => {
                line = MathLine::plain(&format!(
                    "{} → {}",
                    dates::format_date(*a),
                    dates::format_date(*b)
                ));
            }
            Query::Unfinished { .. } => line = MathLine::plain(&self.text()),
        }
        line
    }

    /// How the previous answer reads on screen, if the text continues from one.
    fn ans_shown(&self, calc: &mut Calc) -> Option<String> {
        self.ans
            .as_ref()
            .map(|n| calc.format_display(n, ANS_DIGITS))
    }

    /// The text before the caret ends with a month and a day of one or two digits (`dec 3`,
    /// `dec. 3`).
    fn after_month_and_day(&self) -> bool {
        let before = &self.text[..self.caret];
        let digits = before
            .iter()
            .rev()
            .take_while(|c| c.is_ascii_digit())
            .count();
        let rest = &before[..before.len() - digits];
        let spaces = rest.iter().rev().take_while(|&&c| c == ' ').count();
        let rest = &rest[..rest.len() - spaces];
        let rest = rest.strip_suffix(&['.']).unwrap_or(rest);
        let letters = rest
            .iter()
            .rev()
            .take_while(|c| c.is_ascii_alphabetic())
            .count();
        let (head, word) = rest.split_at(rest.len() - letters);
        (1..=2).contains(&digits)
            && spaces > 0
            && head.last().is_none_or(|&c| c == ' ')
            && dates::is_month_name(&word.iter().collect::<String>().to_ascii_lowercase())
    }

    /// Sets the date "today" and dates without a year mean.
    pub fn set_today(&mut self, today: Date) {
        self.today = Some(today);
    }

    fn today(&self) -> Date {
        self.today.unwrap_or(Date {
            year: 2000,
            month: 1,
            day: 1,
        })
    }

    /// The text as a question (a conversion or date span), if it isn't ordinary math.
    fn query(&self, calc: &Calc) -> Option<Query> {
        if self.text.is_empty() || calc.parse(&self.text()).is_ok() {
            return None;
        }
        query::recognize(calc, &self.text, self.today())
    }

    /// Evaluates the ordinary math in `span` of the text.
    fn eval_span(&self, calc: &mut Calc, angle: Angle, span: &Span) -> Result<Number, CalcError> {
        let src: String = self.text[span.clone()].iter().collect();
        let ast = calc.parse(&src).map_err(|e| e.shifted(span.start))?;
        calc.eval_ast(&ast, angle, self.ans.as_ref())
            .map_err(|e| e.shifted(span.start))
    }

    /// What the line works out to: a number, or a converted quantity, or a date span.
    fn answer(&self, calc: &mut Calc, angle: Angle) -> Result<Answer, CalcError> {
        let plain = |value| Answer {
            value,
            unit: None,
            detail: None,
        };
        let Some(q) = self.query(calc) else {
            return self.eval_text(calc, angle).map(plain);
        };
        match q {
            Query::Convert { expr, from, to, .. } => {
                let (to, to_at) = to.map_err(|at| CalcError::Units { at })?;
                let fits = match &from {
                    Some((u, _)) => units::compatible(u, &to),
                    None => to.dims == [0; 6],
                };
                if !fits {
                    return Err(CalcError::Units { at: to_at });
                }
                let n = self.eval_span(calc, angle, &expr)?;
                let value = calc.convert(&n, from.as_ref().map(|(u, _)| u), &to)?;
                Ok(Answer {
                    value,
                    unit: Some(to.display),
                    detail: None,
                })
            }
            Query::Quantity { expr, unit } => {
                let value = self.eval_span(calc, angle, &expr)?;
                Ok(Answer {
                    value,
                    unit: Some(unit.0.display),
                    detail: None,
                })
            }
            Query::Dates { a, b, .. } => {
                let days = dates::days_between(a, b);
                let unit = if days.abs() == 1 { "day" } else { "days" };
                // under a week the breakdown would only repeat the days
                let detail =
                    (days.abs() >= 7).then(|| dates::describe(dates::span(a.min(b), a.max(b))));
                Ok(Answer {
                    value: calc.integer(days),
                    unit: Some(unit.into()),
                    detail,
                })
            }
            Query::Unfinished { .. } => Err(CalcError::Incomplete),
        }
    }

    fn eval_text(&self, calc: &mut Calc, angle: Angle) -> Result<Number, CalcError> {
        let ast = calc.parse(&self.text())?;
        calc.eval_ast(&ast, angle, self.ans.as_ref())
    }

    /// Ctrl+C: the answer on screen (committed or live), full precision, ASCII.
    pub fn answer_plain(&mut self, calc: &mut Calc, angle: Angle) -> Option<String> {
        if let Some(done) = &self.committed {
            return Some(done.plain.clone());
        }
        let a = self.answer(calc, angle).ok()?;
        Some(calc.format_plain(&a.value))
    }

    /// The answer from the last `view`, reformatted to `sig` digits without evaluating again.
    pub fn result_at(&mut self, calc: &mut Calc, sig: usize) -> String {
        match (&self.committed, &self.last_good) {
            (Some(done), _) => calc.format_display(&done.result, sig),
            (None, Some(n)) => calc.format_display(n, sig),
            (None, None) => "0".into(),
        }
    }

    /// The display, with the answer at up to `sig` significant digits.
    pub fn view(&mut self, calc: &mut Calc, angle: Angle, sig: usize) -> EditorView {
        if let Some(done) = &self.committed {
            let mut expression = done.expression.clone();
            expression.push(" =", 0);
            return EditorView {
                expression,
                ghost_parens: 0,
                ghost: MathLine::new(),
                caret: None,
                caret_level: 0,
                result: calc.format_display(&done.result, sig),
                preview: false,
                error_at: None,
                message: None,
                unit: done.unit.clone(),
                detail: done.detail.clone(),
            };
        }
        let mut message = None;
        let (preview, error_at) = match self.answer(calc, angle) {
            Ok(a) => {
                self.last_good = Some(a.value);
                self.last_unit = a.unit;
                self.last_detail = a.detail;
                (true, None)
            }
            Err(CalcError::Empty) => {
                self.last_good = None;
                self.last_unit = None;
                self.last_detail = None;
                (false, None)
            }
            Err(CalcError::Incomplete) => (true, None),
            Err(CalcError::Overflow) => {
                message = Some("Too large");
                (true, None)
            }
            Err(e) => (true, e.span()),
        };
        let result = match &self.last_good {
            Some(n) => calc.format_display(n, sig),
            None => "0".into(),
        };
        let shown = self.ans_shown(calc);
        let (shape, caret_level) = match self.query(calc) {
            Some(q) => {
                let m = q.math_end();
                let level = if self.caret <= m && m > 0 {
                    shape(calc, &self.text[..m], shown.as_deref()).caret_level(
                        calc,
                        &self.text[..m],
                        self.caret,
                        shown.as_deref(),
                    )
                } else {
                    0
                };
                (
                    shape_question(calc, &self.text, &q, shown.as_deref()),
                    level,
                )
            }
            None => {
                let sh = shape(calc, &self.text, shown.as_deref());
                let level = sh.caret_level(calc, &self.text, self.caret, shown.as_deref());
                (sh, level)
            }
        };
        EditorView {
            caret_level,
            ghost_parens: shape.ghost.len(),
            ghost: shape.ghost,
            caret: Some(shape.at[self.caret]),
            result,
            preview,
            error_at: error_at.map(|s| shape.at[s.start]..shape.at[s.end]),
            message,
            expression: shape.line,
            unit: self.last_unit.clone(),
            detail: self.last_detail.clone(),
        }
    }
}

/// The live line for a question: its math shaped like any calculation, the rest (units,
/// dates) as typed, and the `to`/`in` shown as an arrow. Brackets the math leaves open close
/// right after it, before the units.
fn shape_question(calc: &Calc, text: &[char], q: &Query, ans: Option<&str>) -> Shape {
    let m = q.math_end();
    let mut sh = if m > 0 {
        shape(calc, &text[..m], ans)
    } else {
        Shape {
            line: MathLine::new(),
            at: vec![0],
            levels: vec![0],
            ghost: MathLine::new(),
            parsed: false,
        }
    };
    let closing = std::mem::take(&mut sh.ghost);
    sh.line.append(closing);
    sh.at.pop();
    let keyword = q.keyword();
    for (i, &c) in text.iter().enumerate().skip(m) {
        sh.at.push(sh.line.len());
        if let Some(k) = &keyword
            && k.contains(&i)
        {
            if i == k.start {
                sh.line.push_char('→', 0);
            }
            continue;
        }
        if c == ' ' && matches!(sh.line.last_char(), None | Some(' ')) {
            continue;
        }
        // units and dates read with plain slashes and dots, not the math operators
        let shown = match c {
            '÷' => '/',
            '×' => '·',
            '−' => '-',
            c => c,
        };
        sh.line.push_char(shown, 0);
    }
    sh.at.push(sh.line.len());
    sh.levels.resize(text.len() + 1, 0);
    sh
}

/// A question on the tape: the question, a date span's breakdown, then the answer with its
/// unit as the total.
fn question_tape(calc: &mut Calc, question: &MathLine, a: &Answer) -> Vec<TapeLine> {
    let plain = calc.format_plain(&a.value);
    let mut total = calc.format_display(&a.value, 16);
    if let Some(u) = &a.unit {
        total.push(' ');
        total.push_str(u);
    }
    let note = |text: MathLine| TapeLine {
        text,
        sym: TapeSym::None,
        negative: false,
        count: None,
        reuse: None,
    };
    let mut lines = vec![note(question.clone())];
    if let Some(d) = &a.detail {
        lines.push(note(MathLine::plain(d)));
    }
    lines.push(TapeLine {
        text: MathLine::plain(&total),
        sym: TapeSym::Total,
        negative: plain.starts_with('-'),
        count: None,
        reuse: Some(plain),
    });
    lines
}

/// Whether `before` ends with a finished operand (`2`, `π`, `)`, `e`), as opposed to an
/// operator or a function name waiting for its argument (`sin`).
fn ends_operand(before: &[char]) -> bool {
    let Some(&last) = before.last() else {
        return false;
    };
    if last.is_ascii_lowercase() {
        let start = before
            .iter()
            .rposition(|c| !c.is_ascii_lowercase())
            .map_or(0, |p| p + 1);
        let run: String = before[start..].iter().collect();
        return matches!(lexer::lex(&run).ok().and_then(|t| t.last().cloned()), Some(t) if !matches!(t.tok, lexer::Tok::Func(_)));
    }
    last.is_ascii_alphanumeric() || matches!(last, '.' | ')' | 'π' | '%' | ANS)
}

fn starts_operand(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '(' | 'π' | '√' | ANS)
}

/// The live line: the typed text as it is shown, and where each typed position lands in it.
struct Shape {
    line: MathLine,
    /// `at[i]`: where typed char `i` lands in `line`; `at[len]` is the end.
    at: Vec<usize>,
    /// The level each typed char is shown at; `levels[len]` is the level of whatever is
    /// typed next at the end (1 right after `2^`).
    levels: Vec<u8>,
    /// Grey `)` still to come, not counting the brackets of powers and roots.
    ghost: MathLine,
    /// The structure came from a parse (otherwise the line is shown flat).
    parsed: bool,
}

impl Shape {
    /// The caret sits at the level of what typing at it would make: a digit typed at
    /// `2^10|` joins the power, at `2^(3)|` it doesn't. Asked of the parser by shaping the
    /// text with a `1` at the caret; text that can't be read keeps the level of the char
    /// before the caret.
    fn caret_level(&self, calc: &Calc, text: &[char], caret: usize, ans: Option<&str>) -> u8 {
        let mut probe = text.to_vec();
        probe.insert(caret, '1');
        let shaped = shape(calc, &probe, ans);
        if shaped.parsed {
            return shaped.levels[caret];
        }
        match caret.checked_sub(1) {
            Some(p) => self.levels[p],
            None => 0,
        }
    }
}

/// What parsing says about the typed text: which chars are raised as powers, which
/// brackets the display drops, and where the roots are (all in typed positions).
struct Structure {
    levels: Vec<u8>,
    hidden: Vec<bool>,
    /// (first char of the name, end of the argument) for each square root.
    roots: Vec<(usize, usize)>,
    /// The text (or the text with a `1` after it) parsed, so the above means something.
    parsed: bool,
    /// Expanded scientific numbers that need brackets on screen.
    wrap: Vec<Span>,
}

/// The index of the `)` that closes the `(` at `open`, if it is typed.
fn closing(chars: &[char], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (i, &c) in chars.iter().enumerate().skip(open) {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

impl Structure {
    /// Hides the brackets of `span` when they wrap all of it: `(1+2)` in `2^(1+2)` but not
    /// in `2^(1)^2`. A bracket left open at the end is the whole rest of the line.
    fn hide_group(&mut self, chars: &[char], span: &Span) {
        if span.start >= chars.len() || chars[span.start] != '(' {
            return;
        }
        match closing(chars, span.start) {
            Some(close) if close + 1 == span.end => {
                self.hidden[span.start] = true;
                self.hidden[close] = true;
            }
            None if span.end == chars.len() => self.hidden[span.start] = true,
            _ => {}
        }
    }

    fn walk(&mut self, chars: &[char], e: &Expr) {
        match &e.node {
            Node::Bin(BinOp::Pow, l, r) => {
                self.group_expanded(chars, l);
                self.walk(chars, l);
                for i in r.span.clone() {
                    self.levels[i] = self.levels[i].saturating_add(1);
                }
                self.hide_group(chars, &r.span);
                self.walk(chars, r);
            }
            Node::Call(Func::Sqrt, x) => {
                // `√`, or a spelled-out `sq`/`sqrt` whose first letter becomes the sign. The
                // name sits right before the argument (e's span may start at a bracket).
                let sign = root_sign(chars, x.span.start);
                for i in sign + 1..x.span.start {
                    self.hidden[i] = true;
                }
                self.roots.push((sign, x.span.end));
                self.hide_group(chars, &x.span);
                self.walk(chars, x);
            }
            Node::Bin(op, l, r) => {
                if matches!(op, BinOp::Div | BinOp::Juxt) {
                    self.group_expanded(chars, r);
                }
                self.walk(chars, l);
                self.walk(chars, r);
            }
            Node::PercentOf(_, l, r) => {
                self.group_expanded(chars, r);
                self.walk(chars, l);
                self.walk(chars, r);
            }
            Node::Neg(x) | Node::Percent(x) => {
                self.group_expanded(chars, x);
                self.walk(chars, x);
            }
            Node::Call(_, x) => {
                // A bare argument that is more than a number or name (sin2E3, sin2^2, sin−30)
                // is shown in brackets, so it can't read as applying the function first.
                let atom = matches!(&x.node, Node::Num(lit) if !lit.contains('E'))
                    || matches!(x.node, Node::Const(_) | Node::Ans | Node::Call(..));
                if !atom && chars.get(x.span.start) != Some(&'(') {
                    self.wrap.push(x.span.clone());
                }
                self.walk(chars, x);
            }
            Node::Num(_) | Node::Const(_) | Node::Ans => {}
        }
    }

    /// `1.5E3` shows as `1.5 × 10³`, a product. Where that would read differently (after
    /// `÷`, under a power, before `%`) it gets brackets, unless it was typed with them.
    fn group_expanded(&mut self, chars: &[char], e: &Expr) {
        if matches!(&e.node, Node::Num(lit) if lit.contains('E'))
            && chars.get(e.span.start) != Some(&'(')
        {
            self.wrap.push(e.span.clone());
        }
    }
}

/// Where the root's name starts, given where its argument starts: the `√` just before it,
/// or the `sqrt`/`sq` letters ending there.
fn root_sign(chars: &[char], arg: usize) -> usize {
    let letters: String = chars[..arg]
        .iter()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    if letters.ends_with("sqrt") {
        arg - 4
    } else if letters.ends_with("sq") {
        arg - 2
    } else {
        arg - 1
    }
}

/// Parses the text, or the text with a `1` after it when it stops short (`2^`, `√(`), so
/// a power or root still being typed is shown as one. Text that can't be read either way
/// has no structure and is shown flat.
fn structure(calc: &Calc, text: &[char]) -> Structure {
    let mut chars = text.to_vec();
    let src: String = chars.iter().collect();
    let ast = match calc.parse(&src) {
        Ok(ast) => Some(ast),
        Err(_) => {
            chars.push('1');
            calc.parse(&format!("{src}1")).ok()
        }
    };
    let mut st = Structure {
        levels: vec![0; chars.len().max(text.len() + 1)],
        hidden: vec![false; chars.len().max(text.len() + 1)],
        roots: Vec::new(),
        parsed: ast.is_some(),
        wrap: Vec::new(),
    };
    if let Some(ast) = ast {
        st.walk(&chars, &ast);
    }
    st
}

/// Separators go before a whole-part digit with a multiple of three digits after it.
fn needs_separator(text: &[char], i: usize) -> bool {
    let digit = |k: usize| text.get(k).is_some_and(|c| c.is_ascii_digit());
    if !digit(i) || i == 0 || !digit(i - 1) {
        return false;
    }
    // walk back to the start of this run of digits; a run after `.` or an `E` isn't whole
    let mut s = i;
    while s > 0 && digit(s - 1) {
        s -= 1;
    }
    if s > 0 && (text[s - 1] == '.' || in_exponent(text, s)) {
        return false;
    }
    let mut e = i;
    while digit(e) {
        e += 1;
    }
    (e - i).is_multiple_of(3)
}

/// Whether the digits starting at `s` are the exponent of `1.5E3` / `2E−3`.
fn in_exponent(text: &[char], s: usize) -> bool {
    let mut k = s;
    if k > 0 && matches!(text[k - 1], '+' | '−') {
        k -= 1;
    }
    k > 0 && text[k - 1] == 'E'
}

/// The live line: spaces around binary `+ − × ÷` (`2×3−1` → `2 × 3 − 1`), the previous
/// answer written out (in brackets when negative), separators in numbers, `1.5E3` as
/// `1.5 × 10³`, `asin` as `sin⁻¹`, powers raised and roots drawn.
fn shape(calc: &Calc, text: &[char], ans: Option<&str>) -> Shape {
    let n = text.len();
    let st = structure(calc, text);
    let mut levels = st.levels.clone();
    let mut hidden = st.hidden.clone();
    let mut raises_next = vec![false; n];
    // Chars that read as something else: (shown instead, raised text after it).
    let mut shown_as: Vec<Option<char>> = vec![None; n];
    let mut after_text: Vec<Option<&str>> = vec![None; n];

    // A power's `^` takes no room once the parse says what the power covers.
    if st.parsed {
        for i in 0..n {
            if text[i] == '^' {
                hidden[i] = true;
                raises_next[i] = true;
            }
        }
    }

    // Scientific notation: `E` shows as ` × 10` and its exponent goes up a level.
    let mut i = 0;
    while i < n {
        if text[i] == 'E' && i > 0 && matches!(text[i - 1], '0'..='9' | '.') {
            raises_next[i] = true;
            let mut k = i + 1;
            if text.get(k).is_some_and(|c| matches!(c, '+' | '−')) {
                if text[k] == '+' {
                    hidden[k] = true;
                }
                levels[k] = levels[i].saturating_add(1);
                k += 1;
            }
            while k < n && text[k].is_ascii_digit() {
                levels[k] = levels[i].saturating_add(1);
                k += 1;
            }
            if k == n {
                levels[n] = levels[n].max(levels[i].saturating_add(1));
            }
            i = k;
            continue;
        }
        i += 1;
    }

    // Spelled-out names: `pi` → π, `asin` → sin⁻¹. (`sq`/`sqrt` are roots, set above.)
    let mut i = 0;
    while i < n {
        if !text[i].is_ascii_lowercase() {
            i += 1;
            continue;
        }
        let mut e = i;
        while e < n && text[e].is_ascii_lowercase() {
            e += 1;
        }
        let run: String = text[i..e].iter().collect();
        if let Ok(tokens) = lexer::lex(&run) {
            for t in tokens {
                let (s, end) = (i + t.span.start, i + t.span.end);
                match t.tok {
                    lexer::Tok::Const(lexer::Const::Pi) if end - s == 2 => {
                        shown_as[s] = Some('π');
                        hidden[s + 1] = true;
                    }
                    lexer::Tok::Func(Func::Asin | Func::Acos | Func::Atan) => {
                        hidden[s] = true;
                        after_text[end - 1] = Some("−1");
                    }
                    _ => {}
                }
            }
        }
        i = e;
    }
    for &(sign, _) in &st.roots {
        if sign < n {
            shown_as[sign] = Some('√');
        }
    }

    let mut line = MathLine::new();
    let mut at = Vec::with_capacity(n + 1);
    // the line's length once typed char i is written (where a root's bar stops)
    let mut after = Vec::with_capacity(n);
    // A generated `)` waits until the next char, so a caret right after the bracketed part
    // sits inside it (typing there extends it); at the end of the text it's a ghost.
    let mut pending: Vec<u8> = Vec::new();
    // where each typed char's own glyph went (a root's sign is drawn there)
    let mut drawn_at = vec![0usize; n];
    // Brackets still open at the end, as (where each opened, its level): typed and generated
    // alike, so their ghosts can close innermost first.
    let mut still_open: Vec<(usize, u8)> = Vec::new();
    // Schedules the generated `)` of brackets ending with char i, innermost first.
    let close = |i: usize, pending: &mut Vec<u8>, still_open: &mut Vec<(usize, u8)>| {
        let mut ending: Vec<&Span> = st.wrap.iter().filter(|w| w.end == i + 1).collect();
        ending.sort_by_key(|w| std::cmp::Reverse(w.start));
        for w in ending {
            if i + 1 < n {
                pending.push(levels[w.start]);
            } else {
                still_open.push((w.start, levels[w.start]));
            }
        }
    };
    for (i, &c) in text.iter().enumerate() {
        let lv = levels[i];
        let before_close = line.len();
        let closed = !pending.is_empty();
        for l in pending.drain(..) {
            line.push_char(')', l);
        }
        if hidden[i] {
            // A hidden char (the `a` of `asin`) can still start an operand: the answer beside
            // it multiplies, and generated brackets open there.
            if i > 0 && text[i - 1] == ANS && starts_operand(c) {
                line.push(" × ", lv);
            }
            for _ in st.wrap.iter().filter(|w| w.start == i) {
                line.push_char('(', lv);
            }
            at.push(if closed { before_close } else { line.len() });
            after.push(line.len());
            close(i, &mut pending, &mut still_open);
            continue;
        }
        // A sign, not a minus, when nothing finished comes before it: at the start, after an
        // operator or `(`, after the `E` of 2E−3, and after a function's name (sin−30, √−2).
        let sign =
            matches!(c, '−' | '+') && (i > 0 && text[i - 1] == 'E' || !ends_operand(&text[..i]));
        let binary = matches!(c, '+' | '−' | '×' | '÷') && !sign;
        if binary && line.last_char() != Some(' ') {
            line.push_char(' ', lv);
        }
        // The answer beside a number multiplies it: say so, or `2` then `3` reads as 23.
        let juxtaposed = c == ANS && i > 0 && ends_operand(&text[..i])
            || i > 0 && text[i - 1] == ANS && starts_operand(c);
        if juxtaposed {
            line.push(" × ", lv);
        }
        if needs_separator(text, i) {
            line.push_char(',', lv);
        }
        for _ in st.wrap.iter().filter(|w| w.start == i) {
            line.push_char('(', lv);
        }
        at.push(if closed { before_close } else { line.len() });
        if c == ANS {
            let a = ans.unwrap_or("Ans");
            if a.starts_with('−') {
                line.push(&format!("({a})"), lv);
            } else {
                line.push(a, lv);
            }
        } else if raises_next[i] {
            line.push(" × 10", lv);
        } else {
            drawn_at[i] = line.len();
            line.push_char(shown_as[i].unwrap_or(c), lv);
        }
        if let Some(t) = after_text[i] {
            line.push(t, lv.saturating_add(1));
        }
        close(i, &mut pending, &mut still_open);
        if binary {
            line.push_char(' ', lv);
        }
        after.push(line.len());
    }
    at.push(line.len());

    // Roots: the bar runs from the sign over the argument typed so far.
    for &(sign, end) in &st.roots {
        if sign >= n {
            continue;
        }
        let end = end.min(n);
        let at_sign = drawn_at[sign];
        let stop = if end > sign + 1 {
            // generated brackets that opened inside the argument and close with it are under
            // the bar too; they come first, innermost first, before any that belong outside
            // (at the very end they are ghosts, drawn after the line)
            after[end - 1]
                + st.wrap
                    .iter()
                    .filter(|w| w.end == end && w.start > sign && end < n)
                    .count()
        } else {
            at_sign + 1
        };
        line.add_root(at_sign, stop.max(at_sign + 1));
    }

    // Open brackets still to close, apart from those of powers and roots.
    let mut open = Vec::new();
    for (i, &c) in text.iter().enumerate() {
        match c {
            '(' => open.push(i),
            ')' => {
                open.pop();
            }
            _ => {}
        }
    }
    // generated brackets around something still being typed (their end is past the text)
    for w in &st.wrap {
        if w.start < n && w.end > n {
            still_open.push((w.start, levels[w.start]));
        }
    }
    for &i in &open {
        if !hidden[i] {
            still_open.push((i, levels[i]));
        }
    }
    // the bracket opened last closes first
    still_open.sort_by_key(|&(start, _)| std::cmp::Reverse(start));
    let mut ghost = MathLine::new();
    for (_, level) in still_open {
        ghost.push_char(')', level);
    }

    levels.truncate(n + 1);
    hidden.truncate(n + 1);
    Shape {
        line,
        at,
        levels,
        ghost,
        parsed: st.parsed,
    }
}

/// Drops each comma that groups digits: a digit before it, then exactly three digits that
/// end the number (`1,234.50`, `1,234,567`). Other commas are left alone.
fn without_thousands_commas(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let digit = |i: usize| chars.get(i).is_some_and(char::is_ascii_digit);
    chars
        .iter()
        .enumerate()
        .filter(|&(i, &c)| {
            let grouping =
                c == ',' && i > 0 && digit(i - 1) && (1..=3).all(|k| digit(i + k)) && !digit(i + 4);
            !grouping
        })
        .map(|(_, &c)| c)
        .collect()
}
