use super::*;

fn joypad_with_select(select: u8) -> Joypad {
    let mut joypad = Joypad::new();
    joypad.write(select);
    joypad
}

mod select {
    use super::*;

    #[test]
    fn no_group_selected_initially() {
        let joypad = Joypad::new();
        assert_eq!(joypad.read(), 0xCF);
    }

    #[test]
    fn write_only_uses_bits_4_and_5() {
        let mut joypad = Joypad::new();

        for value in [0x00_u8, 0x0F, 0x30, 0x3F, 0xA5, 0xFF] {
            joypad.write(value);
            let expected_low = if value & 0x30 == 0x30 { 0x0F } else { 0x0F };
            // Selection bits are echoed; lower nibble stays inactive when nothing is pressed.
            assert_eq!(joypad.read(), 0xC0 | (value & 0x30) | expected_low);
        }
    }

    #[test]
    fn unused_bits_always_read_as_set() {
        let mut joypad = Joypad::new();

        for value in [0x00_u8, 0x10, 0x20, 0x30, 0xFF] {
            joypad.write(value);
            assert_eq!(joypad.read() & 0xC0, 0xC0);
        }
    }

    #[test]
    fn selecting_no_group_reports_inactive_nibble() {
        let joypad = joypad_with_select(0x30);
        assert_eq!(joypad.read() & 0x0F, 0x0F);
    }
}

mod dpad {
    use super::*;

    const DPAD_SELECTED: u8 = 0x20;

    #[test]
    fn no_buttons_pressed_initially() {
        let joypad = joypad_with_select(DPAD_SELECTED);
        assert_eq!(joypad.read() & 0x0F, 0x0F);
    }

    #[test]
    fn each_button_clears_its_own_bit() {
        let cases = [
            (Button::Right, 0b1110),
            (Button::Left, 0b1101),
            (Button::Up, 0b1011),
            (Button::Down, 0b0111),
        ];

        for (button, expected_low) in cases {
            let mut joypad = joypad_with_select(DPAD_SELECTED);
            joypad.press(button);
            assert_eq!(joypad.read() & 0x0F, expected_low, "{button:?}");
        }
    }

    #[test]
    fn release_sets_the_corresponding_bit() {
        let mut joypad = joypad_with_select(DPAD_SELECTED);

        joypad.press(Button::Up);
        joypad.release(Button::Up);

        assert_eq!(joypad.read() & 0x0F, 0x0F);
    }

    #[test]
    fn pressing_dpad_button_does_not_affect_action_group() {
        let mut joypad = joypad_with_select(0x10); // action buttons selected
        joypad.press(Button::Down);

        assert_eq!(joypad.read() & 0x0F, 0x0F);
    }
}

mod action_buttons {
    use super::*;

    const ACTION_SELECTED: u8 = 0x10;

    #[test]
    fn no_buttons_pressed_initially() {
        let joypad = joypad_with_select(ACTION_SELECTED);
        assert_eq!(joypad.read() & 0x0F, 0x0F);
    }

    #[test]
    fn each_button_clears_its_own_bit() {
        let cases = [
            (Button::A, 0b1110),
            (Button::B, 0b1101),
            (Button::Select, 0b1011),
            (Button::Start, 0b0111),
        ];

        for (button, expected_low) in cases {
            let mut joypad = joypad_with_select(ACTION_SELECTED);
            joypad.press(button);
            assert_eq!(joypad.read() & 0x0F, expected_low, "{button:?}");
        }
    }

    #[test]
    fn release_sets_the_corresponding_bit() {
        let mut joypad = joypad_with_select(ACTION_SELECTED);

        joypad.press(Button::A);
        joypad.release(Button::A);

        assert_eq!(joypad.read() & 0x0F, 0x0F);
    }

    #[test]
    fn pressing_action_button_does_not_affect_dpad_group() {
        let mut joypad = joypad_with_select(0x20); // d-pad selected
        joypad.press(Button::Start);

        assert_eq!(joypad.read() & 0x0F, 0x0F);
    }
}

mod both_groups_selected {
    use super::*;

    #[test]
    fn reads_as_not_pressed_when_nothing_is_pressed() {
        let joypad = joypad_with_select(0x00);
        assert_eq!(joypad.read() & 0x0F, 0x0F);
    }

    #[test]
    fn reflects_a_press_in_either_group() {
        let mut joypad = joypad_with_select(0x00);
        joypad.press(Button::A);

        assert_eq!(joypad.read() & 0x0F, 0b1110);
    }

    #[test]
    fn combines_presses_from_both_groups() {
        let mut joypad = joypad_with_select(0x00);
        joypad.press(Button::A); // bit 0
        joypad.press(Button::Left); // bit 1

        assert_eq!(joypad.read() & 0x0F, 0b1100);
    }

    #[test]
    fn same_bit_position_in_both_groups_is_active_low_and() {
        let mut joypad = joypad_with_select(0x00);

        joypad.press(Button::Right); // d-pad bit 0
        assert_eq!(joypad.read() & 0x0F, 0b1110);

        joypad.press(Button::A); // action bit 0 (already pressed on d-pad side)
        assert_eq!(joypad.read() & 0x0F, 0b1110);

        joypad.release(Button::Right);
        assert_eq!(joypad.read() & 0x0F, 0b1110);

        joypad.release(Button::A);
        assert_eq!(joypad.read() & 0x0F, 0b1111);
    }
}

mod interrupt_transition {
    use super::*;

    #[test]
    fn press_returns_true_only_on_newly_selected_high_to_low_transition() {
        let mut joypad = joypad_with_select(0x10); // action selected

        assert!(joypad.press(Button::A));
        assert!(
            !joypad.press(Button::A),
            "already pressed: no new transition"
        );
    }

    #[test]
    fn press_returns_false_when_pressed_group_is_not_selected() {
        let mut joypad = joypad_with_select(0x20); // d-pad selected

        assert!(!joypad.press(Button::A));
        assert!(!joypad.is_joypad_active());
    }

    #[test]
    fn write_can_trigger_transition_when_press_happened_while_group_was_unselected() {
        let mut joypad = joypad_with_select(0x20); // d-pad selected only
        assert!(!joypad.press(Button::A)); // action group not selected

        let interrupt = joypad.write(0x10); // select action group
        assert!(interrupt);
        assert_eq!(joypad.read() & 0x0F, 0b1110);
    }

    #[test]
    fn write_returns_false_when_selection_does_not_expose_new_press() {
        let mut joypad = joypad_with_select(0x10);
        joypad.press(Button::A);

        let interrupt = joypad.write(0x10);
        assert!(!interrupt);
    }

    #[test]
    fn release_then_press_triggers_again() {
        let mut joypad = joypad_with_select(0x20);

        assert!(joypad.press(Button::Up));
        joypad.release(Button::Up);
        assert!(joypad.press(Button::Up));
    }
}

mod is_joypad_active {
    use super::*;

    #[test]
    fn false_when_nothing_pressed() {
        let joypad = Joypad::new();
        assert!(!joypad.is_joypad_active());
    }

    #[test]
    fn false_when_pressed_button_group_is_not_selected() {
        let mut joypad = joypad_with_select(0x20); // d-pad selected
        joypad.press(Button::A);

        assert!(!joypad.is_joypad_active());
    }

    #[test]
    fn true_when_pressed_button_group_is_selected() {
        let mut joypad = joypad_with_select(0x10);
        joypad.press(Button::B);

        assert!(joypad.is_joypad_active());
    }

    #[test]
    fn true_when_both_groups_are_selected() {
        let mut joypad = joypad_with_select(0x00);
        joypad.press(Button::Down);

        assert!(joypad.is_joypad_active());
    }

    #[test]
    fn false_after_release() {
        let mut joypad = joypad_with_select(0x10);
        joypad.press(Button::Start);
        joypad.release(Button::Start);

        assert!(!joypad.is_joypad_active());
    }
}
