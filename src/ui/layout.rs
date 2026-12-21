//! Window geometry in logical pixels (96 DPI), straight from the approved mock, and the key table.
//! The on-screen keypad mirrors a physical numpad.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Rect { x, y, w, h }
    }
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
}

pub const W: f32 = 336.0;
pub const PAD: f32 = 12.0;
pub const TITLE_H: f32 = 36.0;
pub const TAPE: Rect = Rect::new(PAD, 40.0, W - 2.0 * PAD, 150.0);
pub const DY: f32 = 200.0;
pub const EXPR: Rect = Rect::new(PAD, DY, W - 2.0 * PAD - 4.0, 20.0);
pub const ANGLE: Rect = Rect::new(PAD, DY + 1.0, 34.0, 17.0);
pub const RESULT: Rect = Rect::new(PAD, DY + 24.0, W - 2.0 * PAD - 2.0, 62.0);
pub const FY: f32 = DY + 90.0;
pub const FN_H: f32 = 38.0;
pub const GAP: f32 = 6.0;
pub const KY: f32 = FY + FN_H + GAP + 4.0;
/// Key width: four columns across the window between the side margins.
pub const KW: f32 = (W - 2.0 * PAD - 3.0 * GAP) / 4.0;
pub const KH: f32 = 48.0;
pub const HINTS_Y: f32 = KY + 5.0 * KH + 4.0 * GAP + 12.0;
pub const H: f32 = HINTS_Y + 30.0;
pub const PIN: Rect = Rect::new(W - 8.0 - 72.0, 2.0, 34.0, 30.0);
pub const CLOSE: Rect = Rect::new(W - 8.0 - 36.0, 2.0, 34.0, 30.0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyKind {
    Fn,
    Op,
    Digit,
    Eq,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Char(char),
    Negate,
    ClearEntry,
    ClearAll,
    Backspace,
    Equals,
}

pub struct Key {
    /// Empty for the backspace key, which is drawn as an icon.
    pub label: &'static str,
    pub kind: KeyKind,
    pub action: Action,
    pub rect: Rect,
}

const fn grid(cx: f32, cy: f32, sw: f32, sh: f32) -> Rect {
    Rect::new(
        PAD + cx * (KW + GAP),
        KY + cy * (KH + GAP),
        KW * sw + GAP * (sw - 1.0),
        KH * sh + GAP * (sh - 1.0),
    )
}

const FW: f32 = KW;

const fn fnkey(i: f32) -> Rect {
    Rect::new(PAD + i * (FW + GAP), FY, FW, FN_H)
}

pub const KEYS: [Key; 21] = [
    Key {
        label: "%",
        kind: KeyKind::Fn,
        action: Action::Char('%'),
        rect: fnkey(0.0),
    },
    Key {
        label: "±",
        kind: KeyKind::Fn,
        action: Action::Negate,
        rect: fnkey(1.0),
    },
    Key {
        label: "CE",
        kind: KeyKind::Fn,
        action: Action::ClearEntry,
        rect: fnkey(2.0),
    },
    Key {
        label: "",
        kind: KeyKind::Fn,
        action: Action::Backspace,
        rect: fnkey(3.0),
    },
    Key {
        label: "C",
        kind: KeyKind::Op,
        action: Action::ClearAll,
        rect: grid(0.0, 0.0, 1.0, 1.0),
    },
    Key {
        label: "÷",
        kind: KeyKind::Op,
        action: Action::Char('÷'),
        rect: grid(1.0, 0.0, 1.0, 1.0),
    },
    Key {
        label: "×",
        kind: KeyKind::Op,
        action: Action::Char('×'),
        rect: grid(2.0, 0.0, 1.0, 1.0),
    },
    Key {
        label: "−",
        kind: KeyKind::Op,
        action: Action::Char('−'),
        rect: grid(3.0, 0.0, 1.0, 1.0),
    },
    Key {
        label: "7",
        kind: KeyKind::Digit,
        action: Action::Char('7'),
        rect: grid(0.0, 1.0, 1.0, 1.0),
    },
    Key {
        label: "8",
        kind: KeyKind::Digit,
        action: Action::Char('8'),
        rect: grid(1.0, 1.0, 1.0, 1.0),
    },
    Key {
        label: "9",
        kind: KeyKind::Digit,
        action: Action::Char('9'),
        rect: grid(2.0, 1.0, 1.0, 1.0),
    },
    Key {
        label: "+",
        kind: KeyKind::Op,
        action: Action::Char('+'),
        rect: grid(3.0, 1.0, 1.0, 2.0),
    },
    Key {
        label: "4",
        kind: KeyKind::Digit,
        action: Action::Char('4'),
        rect: grid(0.0, 2.0, 1.0, 1.0),
    },
    Key {
        label: "5",
        kind: KeyKind::Digit,
        action: Action::Char('5'),
        rect: grid(1.0, 2.0, 1.0, 1.0),
    },
    Key {
        label: "6",
        kind: KeyKind::Digit,
        action: Action::Char('6'),
        rect: grid(2.0, 2.0, 1.0, 1.0),
    },
    Key {
        label: "1",
        kind: KeyKind::Digit,
        action: Action::Char('1'),
        rect: grid(0.0, 3.0, 1.0, 1.0),
    },
    Key {
        label: "2",
        kind: KeyKind::Digit,
        action: Action::Char('2'),
        rect: grid(1.0, 3.0, 1.0, 1.0),
    },
    Key {
        label: "3",
        kind: KeyKind::Digit,
        action: Action::Char('3'),
        rect: grid(2.0, 3.0, 1.0, 1.0),
    },
    Key {
        label: "=",
        kind: KeyKind::Eq,
        action: Action::Equals,
        rect: grid(3.0, 3.0, 1.0, 2.0),
    },
    Key {
        label: "0",
        kind: KeyKind::Digit,
        action: Action::Char('0'),
        rect: grid(0.0, 4.0, 2.0, 1.0),
    },
    Key {
        label: ".",
        kind: KeyKind::Digit,
        action: Action::Char('.'),
        rect: grid(2.0, 4.0, 1.0, 1.0),
    },
];

pub fn key_at(x: f32, y: f32) -> Option<usize> {
    KEYS.iter().position(|k| k.rect.contains(x, y))
}

/// The on-screen key that a keyboard action corresponds to, so it can flash.
pub fn key_for(action: Action) -> Option<usize> {
    let action = match action {
        Action::Char('*') => Action::Char('×'),
        Action::Char('/') => Action::Char('÷'),
        Action::Char('-') => Action::Char('−'),
        a => a,
    };
    KEYS.iter().position(|k| k.action == action)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keypad_fits_the_window() {
        for k in &KEYS {
            assert!(k.rect.right() <= W - PAD + 0.5, "{}", k.label);
            assert!(k.rect.bottom() < HINTS_Y, "{}", k.label);
        }
        assert_eq!(H, 644.0);
    }

    #[test]
    fn tall_keys_cover_two_rows() {
        let plus = &KEYS[key_for(Action::Char('+')).unwrap()];
        assert_eq!(
            key_at(plus.rect.x + 5.0, KY + KH + GAP + KH + GAP + 5.0),
            Some(key_for(Action::Char('+')).unwrap())
        );
        assert_eq!(key_for(Action::Char('*')), key_for(Action::Char('×')));
        assert_eq!(key_at(1.0, 1.0), None);
    }
}
