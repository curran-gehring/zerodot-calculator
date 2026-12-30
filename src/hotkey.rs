//! The show/hide chord: hold the lead key (numpad 0, or Ins) and press the trigger (numpad .,
//! or Del). Platform-neutral: the window's keyboard hook classifies each key event into a
//! [`Press`] and does what the [`Verdict`] says.

/// Which pair of keys: the numpad's 0 and . (Ins and Del with NumLock off), or the
/// dedicated Insert and Delete keys. A pair only chords with itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pad {
    Numpad,
    Dedicated,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    Copy,
    Back,
    Recall,
    Pin,
    ClearEntry,
    Undo,
    Paste,
}

pub const SHORTCUTS: [Shortcut; 7] = [
    Shortcut::Copy,
    Shortcut::Back,
    Shortcut::Recall,
    Shortcut::Pin,
    Shortcut::ClearEntry,
    Shortcut::Undo,
    Shortcut::Paste,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Lead(Pad),
    Trigger(Pad),
    Shortcut(Shortcut),
    Other,
}

/// One key event. `raw` is the event as the hook saw it, kept so it can be typed again.
#[derive(Clone, Copy, Debug)]
pub struct Press<R> {
    pub role: Role,
    pub down: bool,
    /// Ctrl, Alt, Shift or Win is held.
    pub modifiers: bool,
    pub raw: R,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Verdict<R> {
    /// Let the event through.
    Pass,
    /// Drop the event.
    Swallow,
    /// Drop the event and show or hide the calculator.
    Toggle,
    Run(Shortcut),
    /// Drop the event and type these instead, in order.
    Replay(Vec<R>),
}

/// A lead key that went down and was held back.
struct Held<R> {
    pad: Pad,
    down: R,
    /// The chord fired while this lead was held, so the lead itself never types.
    used: bool,
}

/// How a trigger that is down went down.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Down {
    /// It fired the chord: its repeats and its release are swallowed too.
    Chord,
    /// It went through as itself: it stays itself until released.
    Passed,
}

pub struct Chord<R> {
    held: Option<Held<R>>,
    /// Each pad's trigger while it is down.
    triggers: [Option<Down>; 2 + SHORTCUTS.len()],
    /// Each pad's lead while it is down and the apps see it (it went through, or was typed
    /// again): it stays an ordinary key until released.
    leads: [bool; 2],
}

impl<R: Copy> Default for Chord<R> {
    fn default() -> Self {
        Self::new()
    }
}

impl<R: Copy> Chord<R> {
    pub fn new() -> Self {
        Chord {
            held: None,
            triggers: [None; 2 + SHORTCUTS.len()],
            leads: [false; 2],
        }
    }

    pub fn press(&mut self, p: Press<R>) -> Verdict<R> {
        self.press_with_shortcuts(p, false)
    }

    pub fn press_with_shortcuts(&mut self, p: Press<R>, enabled: bool) -> Verdict<R> {
        if let Role::Lead(pad) = p.role {
            let slot = pad as usize;
            if self.leads[slot] {
                self.leads[slot] = p.down;
                // A repeat behind a held lead of the other pad: that lead types first.
                return if p.down && self.held.is_some() {
                    self.decide(p, false)
                } else {
                    Verdict::Pass
                };
            }
            let verdict = self.decide(p, false);
            // Through, or typed again behind a held lead of the other pad.
            if p.down && matches!(verdict, Verdict::Pass | Verdict::Replay(_)) {
                self.leads[slot] = true;
            }
            return verdict;
        }
        let (slot, allowed) = match p.role {
            Role::Trigger(pad) => (pad as usize, true),
            Role::Shortcut(key) => (2 + key as usize, enabled),
            _ => return self.decide(p, false),
        };
        if !p.down {
            return match self.triggers[slot].take() {
                Some(Down::Chord) => Verdict::Swallow,
                _ => self.decide(p, false),
            };
        }
        match self.triggers[slot] {
            Some(Down::Chord) => Verdict::Swallow,
            // A repeat of a trigger the apps already see never becomes the chord.
            Some(Down::Passed) => self.decide(p, false),
            None => {
                let verdict = self.decide(p, allowed);
                self.triggers[slot] =
                    Some(if matches!(verdict, Verdict::Toggle | Verdict::Run(_)) {
                        Down::Chord
                    } else {
                        Down::Passed
                    });
                verdict
            }
        }
    }

    /// What to do with `p`; a trigger fires the chord only if `may_chord`.
    fn decide(&mut self, p: Press<R>, may_chord: bool) -> Verdict<R> {
        let Some(held) = &mut self.held else {
            return match p.role {
                // With a modifier the lead is a shortcut of its own (Shift+Insert pastes).
                Role::Lead(pad) if p.down && !p.modifiers => {
                    self.held = Some(Held {
                        pad,
                        down: p.raw,
                        used: false,
                    });
                    Verdict::Swallow
                }
                _ => Verdict::Pass,
            };
        };
        match (p.role, p.down) {
            // The key repeating while held.
            (Role::Lead(pad), true) if pad == held.pad => Verdict::Swallow,
            (Role::Lead(pad), false) if pad == held.pad => {
                let Held { down, used, .. } = self.held.take().expect("held");
                if used {
                    Verdict::Swallow
                } else {
                    // A tap: the lead types now, on its release.
                    Verdict::Replay(vec![down, p.raw])
                }
            }
            // With a modifier the trigger is a shortcut of its own (Ctrl+Del).
            (Role::Trigger(pad), true) if pad == held.pad && may_chord && !p.modifiers => {
                held.used = true;
                Verdict::Toggle
            }
            (Role::Shortcut(key), true) if held.pad == Pad::Numpad && may_chord && !p.modifiers => {
                held.used = true;
                Verdict::Run(key)
            }
            (_, true) if !held.used => {
                // Typing on (`05` with the keys overlapping): the lead goes first, then this
                // key, and from here the lead is an ordinary key whose release passes.
                let Held { pad, down, .. } = self.held.take().expect("held");
                self.leads[pad as usize] = true;
                Verdict::Replay(vec![down, p.raw])
            }
            _ => Verdict::Pass,
        }
    }
}
