//! A line of math as it is shown: text whose characters sit at a level (0 on the line,
//! 1 raised as a power, 2 raised again) and square roots drawn as a sign whose bar runs over
//! the argument. The window draws it; everything else builds it.
//!
//! It prints (`Display`) as markup, which is what the tests compare: raised text inside
//! `^{…}` and a root's argument inside `√{…}`, so `√(2+2)×2^10` reads `√{2 + 2} × 2^{10}`.

use std::fmt;

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct MathLine {
    chars: Vec<char>,
    levels: Vec<u8>,
    roots: Vec<Root>,
}

/// A square root: its sign is the `√` character at `sign`; its argument runs from the next
/// character up to `end` (exclusive).
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Root {
    pub sign: usize,
    pub end: usize,
}

impl MathLine {
    pub fn new() -> Self {
        Self::default()
    }

    /// Text that is all on the line.
    pub fn plain(s: &str) -> Self {
        let mut m = Self::new();
        m.push(s, 0);
        m
    }

    pub fn push(&mut self, s: &str, level: u8) {
        for c in s.chars() {
            self.push_char(c, level);
        }
    }

    pub fn push_char(&mut self, c: char, level: u8) {
        self.chars.push(c);
        self.levels.push(level);
    }

    /// Adds a `√` sign; finish the root with `close_root` once its argument is written.
    pub fn open_root(&mut self, level: u8) -> usize {
        let sign = self.chars.len();
        self.push_char('√', level);
        self.roots.push(Root {
            sign,
            end: sign + 1,
        });
        self.roots.len() - 1
    }

    pub fn close_root(&mut self, root: usize) {
        self.roots[root].end = self.chars.len();
    }

    /// A root whose sign and end are already in place (both in this line's positions).
    pub(crate) fn add_root(&mut self, sign: usize, end: usize) {
        debug_assert!(sign < end && end <= self.chars.len() && self.chars[sign] == '√');
        self.roots.push(Root { sign, end });
    }

    /// Appends `other`, keeping its roots.
    pub fn append(&mut self, other: MathLine) {
        let base = self.chars.len();
        self.chars.extend(other.chars);
        self.levels.extend(other.levels);
        self.roots.extend(other.roots.into_iter().map(|r| Root {
            sign: r.sign + base,
            end: r.end + base,
        }));
    }

    pub fn len(&self) -> usize {
        self.chars.len()
    }

    pub fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }

    pub fn chars(&self) -> &[char] {
        &self.chars
    }

    pub fn levels(&self) -> &[u8] {
        &self.levels
    }

    pub fn roots(&self) -> &[Root] {
        &self.roots
    }

    pub fn first_char(&self) -> Option<char> {
        self.chars.first().copied()
    }

    pub fn last_char(&self) -> Option<char> {
        self.chars.last().copied()
    }

    /// The characters alone, with no levels or roots.
    pub fn text(&self) -> String {
        self.chars.iter().collect()
    }
}

enum Group {
    Level(u8),
    Root(usize),
}

impl fmt::Display for MathLine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut stack: Vec<Group> = Vec::new();
        let level = |stack: &[Group]| {
            stack
                .iter()
                .rev()
                .find_map(|g| match g {
                    Group::Level(l) => Some(*l),
                    Group::Root(_) => None,
                })
                .unwrap_or(0)
        };
        for p in 0..=self.chars.len() {
            // Close the roots that end here, and everything opened inside them.
            while let Some(depth) = stack
                .iter()
                .position(|g| matches!(g, Group::Root(r) if self.roots[*r].end == p))
            {
                while stack.len() > depth {
                    stack.pop();
                    f.write_str("}")?;
                }
            }
            let target = self.levels.get(p).copied().unwrap_or(0);
            while matches!(stack.last(), Some(Group::Level(l)) if *l > target) {
                stack.pop();
                f.write_str("}")?;
            }
            if p == self.chars.len() {
                break;
            }
            while level(&stack) < target {
                stack.push(Group::Level(level(&stack) + 1));
                f.write_str("^{")?;
            }
            write!(f, "{}", self.chars[p])?;
            if let Some(r) = self.roots.iter().position(|r| r.sign == p) {
                f.write_str("{")?;
                stack.push(Group::Root(r));
                if self.roots[r].end == p + 1 {
                    stack.pop();
                    f.write_str("}")?;
                }
            }
        }
        while stack.pop().is_some() {
            f.write_str("}")?;
        }
        Ok(())
    }
}

impl PartialEq<str> for MathLine {
    fn eq(&self, other: &str) -> bool {
        self.to_string() == other
    }
}

impl PartialEq<&str> for MathLine {
    fn eq(&self, other: &&str) -> bool {
        self.to_string() == *other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markup_nests_powers_and_roots() {
        let mut m = MathLine::plain("2");
        m.push("3", 1);
        m.push("2", 2);
        assert_eq!(m, "2^{3^{2}}");

        let mut m = MathLine::new();
        let r = m.open_root(0);
        m.push("2", 0);
        m.push("2", 1);
        m.close_root(r);
        m.push(" × 10", 0);
        assert_eq!(m, "√{2^{2}} × 10");

        let mut m = MathLine::plain("2");
        let r = m.open_root(1);
        m.push("3", 1);
        m.close_root(r);
        assert_eq!(m, "2^{√{3}}");

        let mut m = MathLine::new();
        let r = m.open_root(0);
        m.close_root(r);
        assert_eq!(m, "√{}");
    }

    #[test]
    fn append_shifts_roots() {
        let mut a = MathLine::plain("1 + ");
        let mut b = MathLine::new();
        let r = b.open_root(0);
        b.push("4", 0);
        b.close_root(r);
        a.append(b);
        assert_eq!(a, "1 + √{4}");
    }
}
