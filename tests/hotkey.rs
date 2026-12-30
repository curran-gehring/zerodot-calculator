//! The 0 + . chord: hold the lead key (0 / Ins), press the trigger (. / Del).

use zerodot::hotkey::{Chord, Pad, Press, Role, Verdict};

const NUM: Pad = Pad::Numpad;
const DED: Pad = Pad::Dedicated;

fn down(role: Role, raw: &'static str) -> Press<&'static str> {
    Press {
        role,
        down: true,
        modifiers: false,
        raw,
    }
}

fn up(role: Role, raw: &'static str) -> Press<&'static str> {
    Press {
        role,
        down: false,
        modifiers: false,
        raw,
    }
}

fn run(presses: Vec<Press<&'static str>>) -> Vec<Verdict<&'static str>> {
    let mut chord = Chord::new();
    presses.into_iter().map(|p| chord.press(p)).collect()
}

use Verdict::{Pass, Replay, Swallow, Toggle};

#[test]
fn a_tap_of_the_lead_types_it_on_release() {
    assert_eq!(
        run(vec![down(Role::Lead(NUM), "0↓"), up(Role::Lead(NUM), "0↑")]),
        vec![Swallow, Replay(vec!["0↓", "0↑"])]
    );
}

#[test]
fn the_chord_toggles_and_neither_key_types() {
    assert_eq!(
        run(vec![
            down(Role::Lead(NUM), "0↓"),
            down(Role::Trigger(NUM), ".↓"),
            up(Role::Trigger(NUM), ".↑"),
            up(Role::Lead(NUM), "0↑"),
        ]),
        vec![Swallow, Toggle, Swallow, Swallow]
    );
    // releasing the lead first
    assert_eq!(
        run(vec![
            down(Role::Lead(DED), "Ins↓"),
            down(Role::Trigger(DED), "Del↓"),
            up(Role::Lead(DED), "Ins↑"),
            up(Role::Trigger(DED), "Del↑"),
        ]),
        vec![Swallow, Toggle, Swallow, Swallow]
    );
}

#[test]
fn each_trigger_press_while_held_toggles_again() {
    assert_eq!(
        run(vec![
            down(Role::Lead(NUM), "0↓"),
            down(Role::Trigger(NUM), ".↓"),
            up(Role::Trigger(NUM), ".↑"),
            down(Role::Trigger(NUM), ".↓"),
            up(Role::Trigger(NUM), ".↑"),
            up(Role::Lead(NUM), "0↑"),
        ]),
        vec![Swallow, Toggle, Swallow, Toggle, Swallow, Swallow]
    );
}

#[test]
fn rolling_over_onto_another_key_keeps_the_typed_order() {
    // typing "05" fast: 5 goes down before 0 comes up
    assert_eq!(
        run(vec![
            down(Role::Lead(NUM), "0↓"),
            down(Role::Other, "5↓"),
            up(Role::Lead(NUM), "0↑"),
            up(Role::Other, "5↑"),
        ]),
        vec![Swallow, Replay(vec!["0↓", "5↓"]), Pass, Pass]
    );
}

#[test]
fn holding_the_lead_alone_types_it_once() {
    assert_eq!(
        run(vec![
            down(Role::Lead(NUM), "0↓"),
            down(Role::Lead(NUM), "0↓ repeat"),
            down(Role::Lead(NUM), "0↓ repeat"),
            up(Role::Lead(NUM), "0↑"),
        ]),
        vec![Swallow, Swallow, Swallow, Replay(vec!["0↓", "0↑"])]
    );
}

#[test]
fn a_modifier_held_leaves_the_lead_alone() {
    // Shift+Insert pastes and Ctrl+Insert copies, at once
    let mut chord = Chord::new();
    let mut shifted = down(Role::Lead(DED), "Ins↓");
    shifted.modifiers = true;
    assert_eq!(chord.press(shifted), Pass);
    assert_eq!(chord.press(down(Role::Trigger(DED), "Del↓")), Pass);
    assert_eq!(chord.press(up(Role::Trigger(DED), "Del↑")), Pass);
    assert_eq!(chord.press(up(Role::Lead(DED), "Ins↑")), Pass);
}

#[test]
fn the_numpad_and_the_dedicated_keys_pair_only_with_their_own() {
    assert_eq!(
        run(vec![
            down(Role::Lead(NUM), "0↓"),
            down(Role::Trigger(DED), "Del↓"),
            up(Role::Trigger(DED), "Del↑"),
            up(Role::Lead(NUM), "0↑"),
        ]),
        vec![Swallow, Replay(vec!["0↓", "Del↓"]), Pass, Pass]
    );
}

#[test]
fn the_trigger_alone_is_untouched() {
    assert_eq!(
        run(vec![
            down(Role::Trigger(NUM), ".↓"),
            up(Role::Trigger(NUM), ".↑")
        ]),
        vec![Pass, Pass]
    );
}

#[test]
fn after_a_toggle_other_keys_pass_and_the_lead_stays_silent() {
    assert_eq!(
        run(vec![
            down(Role::Lead(NUM), "0↓"),
            down(Role::Trigger(NUM), ".↓"),
            up(Role::Trigger(NUM), ".↑"),
            down(Role::Other, "5↓"),
            up(Role::Other, "5↑"),
            up(Role::Lead(NUM), "0↑"),
        ]),
        vec![Swallow, Toggle, Swallow, Pass, Pass, Swallow]
    );
}

#[test]
fn a_trigger_already_down_when_the_lead_goes_down_releases_normally() {
    assert_eq!(
        run(vec![
            down(Role::Trigger(NUM), ".↓"),
            down(Role::Lead(NUM), "0↓"),
            up(Role::Trigger(NUM), ".↑"),
            up(Role::Lead(NUM), "0↑"),
        ]),
        vec![Pass, Swallow, Pass, Replay(vec!["0↓", "0↑"])]
    );
}

#[test]
fn holding_the_trigger_toggles_once() {
    assert_eq!(
        run(vec![
            down(Role::Lead(NUM), "0↓"),
            down(Role::Trigger(NUM), ".↓"),
            down(Role::Trigger(NUM), ".↓ repeat"),
            down(Role::Trigger(NUM), ".↓ repeat"),
            up(Role::Trigger(NUM), ".↑"),
            up(Role::Lead(NUM), "0↑"),
        ]),
        vec![Swallow, Toggle, Swallow, Swallow, Swallow, Swallow]
    );
    // the lead let go first: the trigger's repeats are still the chord's
    assert_eq!(
        run(vec![
            down(Role::Lead(NUM), "0↓"),
            down(Role::Trigger(NUM), ".↓"),
            up(Role::Lead(NUM), "0↑"),
            down(Role::Trigger(NUM), ".↓ repeat"),
            up(Role::Trigger(NUM), ".↑"),
        ]),
        vec![Swallow, Toggle, Swallow, Swallow, Swallow]
    );
}

#[test]
fn a_modified_trigger_is_its_own_shortcut_even_mid_chord() {
    let mut chord = Chord::new();
    assert_eq!(chord.press(down(Role::Lead(NUM), "0↓")), Swallow);
    assert_eq!(chord.press(down(Role::Trigger(NUM), ".↓")), Toggle);
    assert_eq!(chord.press(up(Role::Trigger(NUM), ".↑")), Swallow);
    assert_eq!(chord.press(down(Role::Other, "Ctrl↓")), Pass);
    let mut ctrl_dot = down(Role::Trigger(NUM), ".↓");
    ctrl_dot.modifiers = true;
    assert_eq!(chord.press(ctrl_dot), Pass);
    assert_eq!(chord.press(up(Role::Trigger(NUM), ".↑")), Pass);
    // before any toggle, the held 0 types first and then the shortcut
    let mut chord = Chord::new();
    assert_eq!(chord.press(down(Role::Lead(NUM), "0↓")), Swallow);
    let mut ctrl_dot = down(Role::Trigger(NUM), "^.↓");
    ctrl_dot.modifiers = true;
    assert_eq!(chord.press(ctrl_dot), Replay(vec!["0↓", "^.↓"]));
}

#[test]
fn a_trigger_that_went_down_as_itself_stays_itself_while_held() {
    // Ctrl+. passes; letting go of Ctrl mid-repeat doesn't turn the repeats into the chord
    let mut chord = Chord::new();
    assert_eq!(chord.press(down(Role::Lead(NUM), "0↓")), Swallow);
    assert_eq!(chord.press(down(Role::Trigger(NUM), ".↓")), Toggle);
    assert_eq!(chord.press(up(Role::Trigger(NUM), ".↑")), Swallow);
    let mut ctrl_dot = down(Role::Trigger(NUM), ".↓");
    ctrl_dot.modifiers = true;
    assert_eq!(chord.press(ctrl_dot), Pass);
    assert_eq!(chord.press(down(Role::Trigger(NUM), ".↓ repeat")), Pass);
    assert_eq!(chord.press(up(Role::Trigger(NUM), ".↑")), Pass);
    // . held first, then 0: the repeats type on (0 first, as with any key)
    assert_eq!(
        run(vec![
            down(Role::Trigger(NUM), ".↓"),
            down(Role::Lead(NUM), "0↓"),
            down(Role::Trigger(NUM), ".↓ repeat"),
            down(Role::Trigger(NUM), ".↓ repeat"),
            up(Role::Trigger(NUM), ".↑"),
            up(Role::Lead(NUM), "0↑"),
        ]),
        vec![
            Pass,
            Swallow,
            Replay(vec!["0↓", ".↓ repeat"]),
            Pass,
            Pass,
            Pass
        ]
    );
}

#[test]
fn a_lead_that_went_down_as_itself_stays_itself_while_held() {
    // rolled over onto 5, then 0 keeps repeating: plain typing, no second 0 on release
    assert_eq!(
        run(vec![
            down(Role::Lead(NUM), "0↓"),
            down(Role::Other, "5↓"),
            up(Role::Other, "5↑"),
            down(Role::Lead(NUM), "0↓ repeat"),
            up(Role::Lead(NUM), "0↑"),
        ]),
        vec![Swallow, Replay(vec!["0↓", "5↓"]), Pass, Pass, Pass]
    );
    // Shift+Insert, Shift let go mid-repeat
    let mut chord = Chord::new();
    let mut shifted = down(Role::Lead(DED), "Ins↓");
    shifted.modifiers = true;
    assert_eq!(chord.press(shifted), Pass);
    assert_eq!(chord.press(down(Role::Lead(DED), "Ins↓ repeat")), Pass);
    assert_eq!(chord.press(down(Role::Trigger(DED), "Del↓")), Pass);
    assert_eq!(chord.press(up(Role::Trigger(DED), "Del↑")), Pass);
    assert_eq!(chord.press(up(Role::Lead(DED), "Ins↑")), Pass);
    // and the next press is a lead again
    assert_eq!(chord.press(down(Role::Lead(DED), "Ins↓")), Swallow);
    assert_eq!(chord.press(down(Role::Trigger(DED), "Del↓")), Toggle);
}

#[test]
fn the_other_pads_lead_typed_behind_a_held_lead_stays_itself() {
    assert_eq!(
        run(vec![
            down(Role::Lead(NUM), "0↓"),
            down(Role::Lead(DED), "Ins↓"),
            down(Role::Lead(DED), "Ins↓ repeat"),
            up(Role::Lead(DED), "Ins↑"),
            up(Role::Lead(NUM), "0↑"),
        ]),
        vec![Swallow, Replay(vec!["0↓", "Ins↓"]), Pass, Pass, Pass]
    );
}

#[test]
fn a_passed_leads_repeat_lets_a_held_lead_type_first() {
    let mut chord = Chord::new();
    let mut shifted = down(Role::Lead(DED), "Ins↓");
    shifted.modifiers = true;
    assert_eq!(chord.press(shifted), Pass);
    assert_eq!(chord.press(down(Role::Lead(NUM), "0↓")), Swallow);
    assert_eq!(
        chord.press(down(Role::Lead(DED), "Ins↓ repeat")),
        Replay(vec!["0↓", "Ins↓ repeat"])
    );
    assert_eq!(chord.press(up(Role::Lead(NUM), "0↑")), Pass);
    assert_eq!(chord.press(up(Role::Lead(DED), "Ins↑")), Pass);
}

#[test]
fn focused_shortcuts_consume_both_keys_once_and_fast_overlaps_still_type() {
    for key in zerodot::hotkey::SHORTCUTS {
        let trigger = Role::Shortcut(key);
        let zero = Role::Lead(NUM);
        let mut c = Chord::new();
        assert_eq!(c.press(down(zero, "0")), Swallow);
        assert_eq!(
            c.press_with_shortcuts(down(trigger, "key"), true),
            Verdict::Run(key)
        );
        assert_eq!(c.press(up(zero, "up")), Swallow);
        assert_eq!(c.press(down(trigger, "repeat")), Swallow);
        assert_eq!(c.press(up(trigger, "release")), Swallow);
        assert_eq!(c.press(down(zero, "0")), Swallow);
        assert_eq!(c.press(down(trigger, "key")), Replay(vec!["0", "key"]));
        assert_eq!(c.press_with_shortcuts(down(trigger, "repeat"), true), Pass);
    }
}

#[test]
fn paste_requires_a_clean_numpad_chord() {
    let paste = Role::Shortcut(zerodot::hotkey::Shortcut::Paste);
    for (pad, modifiers, enabled) in [(DED, false, true), (NUM, true, true), (NUM, false, false)] {
        let mut chord = Chord::new();
        assert_eq!(chord.press(down(Role::Lead(pad), "lead")), Swallow);
        let mut key = down(paste, "9");
        key.modifiers = modifiers;
        assert_eq!(
            chord.press_with_shortcuts(key, enabled),
            Replay(vec!["lead", "9"])
        );
    }
}
