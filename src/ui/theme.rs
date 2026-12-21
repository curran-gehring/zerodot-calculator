//! Colours from the approved mock. The theme follows Windows' app light/dark setting.

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub win: u32,
    pub tape: u32,
    pub tape_line: u32,
    pub ink: u32,
    pub ink2: u32,
    pub ink3: u32,
    pub red: u32,
    pub key: u32,
    pub op: u32,
    pub func: u32,
    pub func_text: u32,
    pub eq: u32,
    pub eq_text: u32,
    /// Key and tape outline; dark mode has none.
    pub stroke: Option<u32>,
    pub hint: u32,
}

pub const DARK: Theme = Theme {
    dark: true,
    win: 0x141618,
    tape: 0x1B1D20,
    tape_line: 0x2A2D31,
    ink: 0xEEF0F2,
    ink2: 0x8C939C,
    ink3: 0x5D636B,
    red: 0xF0675C,
    key: 0x25282C,
    op: 0x1D1F22,
    func: 0x1D1F22,
    func_text: 0xAEB4BB,
    eq: 0xEEF0F2,
    eq_text: 0x141618,
    stroke: None,
    hint: 0x6B727A,
};

pub const LIGHT: Theme = Theme {
    dark: false,
    win: 0xF3F4F6,
    tape: 0xFFFFFF,
    tape_line: 0xE4E7EB,
    ink: 0x111315,
    ink2: 0x6A717A,
    ink3: 0x9AA0A8,
    red: 0xC8372C,
    key: 0xFFFFFF,
    op: 0xE7E9EC,
    func: 0xE7E9EC,
    func_text: 0x3E444B,
    eq: 0x16181B,
    eq_text: 0xFFFFFF,
    stroke: Some(0xD9DCE1),
    hint: 0x9AA0A8,
};

/// `a` moved toward `b` by `t` (0..1).
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |c: u32, s: u32| ((c >> s) & 0xFF) as f32;
    let one = |s| (ch(a, s) + (ch(b, s) - ch(a, s)) * t).round() as u32;
    (one(16) << 16) | (one(8) << 8) | one(0)
}

#[cfg(test)]
mod tests {
    #[test]
    fn mix_moves_between_colours() {
        assert_eq!(super::mix(0x000000, 0xFFFFFF, 0.0), 0x000000);
        assert_eq!(super::mix(0x000000, 0xFFFFFF, 1.0), 0xFFFFFF);
        assert_eq!(super::mix(0x000000, 0x0000FF, 0.5), 0x000080);
    }
}
