//! Shared volume envelope helpers for pulse/noise channels (NRx2 semantics).
//!
//! Includes DAC-enable detection, period/trigger handling, envelope clocking,
//! and the "zombie mode" volume adjustments applied by mid-active NRx2 writes.

const DAC_MASK: u8 = 0xF8;
const DIRECTION_MASK: u8 = 0b0000_1000;
const PERIOD_MASK: u8 = 0b0000_0111;
const INITIAL_VOLUME_SHIFT: u32 = 4;
const MAX_VOLUME: u8 = 0x0F;
const ZERO_PERIOD: u8 = 8;

const ENVELOPE_PERIOD_MASK: u8 = 0b0000_0111;
const ENVELOPE_DIRECTION_MASK: u8 = 0b0000_1000;
const ENVELOPE_MAX_VOLUME: u8 = 0x0F;
const ENVELOPE_VOLUME_MASK: u8 = 0x0F;

pub(super) fn is_dac_enabled(register: u8) -> bool {
    register & DAC_MASK != 0
}

pub(super) fn get_period(register: u8) -> u8 {
    let period = register & PERIOD_MASK;

    if period == 0 { ZERO_PERIOD } else { period }
}

pub(super) fn trigger(register: u8, volume: &mut u8, timer: &mut u8) {
    *volume = register >> INITIAL_VOLUME_SHIFT;
    *timer = get_period(register);
}

/// Applies the volume changes caused by writing to an envelope register
/// while the channel is active.
pub(super) fn apply_zombie_mode(
    old_register: u8,
    new_register: u8,
    active: bool,
    envelope_timer: u8,
    volume: &mut u8,
) {
    if !active {
        return;
    }

    if old_register & ENVELOPE_PERIOD_MASK == 0 && envelope_timer != 0 {
        *volume += 1;
    } else if old_register & ENVELOPE_DIRECTION_MASK == 0 {
        *volume += 2;
    }

    let direction_changed = (old_register ^ new_register) & ENVELOPE_DIRECTION_MASK != 0;

    if direction_changed {
        *volume = (ENVELOPE_MAX_VOLUME + 1).wrapping_sub(*volume);
    }

    *volume &= ENVELOPE_VOLUME_MASK;
}

pub(super) fn clock(register: u8, active: bool, volume: &mut u8, timer: &mut u8) {
    if !active || register & PERIOD_MASK == 0 {
        return;
    }

    *timer -= 1;

    if *timer > 0 {
        return;
    }

    *timer = get_period(register);

    let increasing = register & DIRECTION_MASK != 0;

    if increasing && *volume < MAX_VOLUME {
        *volume += 1;
    } else if !increasing && *volume > 0 {
        *volume -= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dac_requires_any_of_the_upper_five_bits() {
        for register in [0x00, 0x07] {
            assert!(!is_dac_enabled(register));
        }
        for register in [0x08, 0x10, 0x80, 0xFF] {
            assert!(is_dac_enabled(register));
        }
    }

    #[test]
    fn period_uses_lower_three_bits_with_zero_as_eight() {
        for (register, expected) in [
            (0xF0, 8),
            (0x01, 1),
            (0x07, 7),
            (0xFB, 3), // high bits ignored
        ] {
            assert_eq!(get_period(register), expected, "register {register:#04X}");
        }
    }

    #[test]
    fn trigger_loads_initial_volume_and_period() {
        for (register, volume, timer) in [(0x00, 0, 8), (0xA3, 10, 3), (0xF7, 15, 7)] {
            let mut actual_volume = 0;
            let mut actual_timer = 0;
            trigger(register, &mut actual_volume, &mut actual_timer);
            assert_eq!((actual_volume, actual_timer), (volume, timer));
        }
    }

    #[test]
    fn zero_period_does_not_change_volume() {
        let register = 0x08;
        let mut volume = 0;
        let mut timer = get_period(register);

        for _ in 0..16 {
            clock(register, true, &mut volume, &mut timer);
        }

        assert_eq!(volume, 0);
    }

    #[test]
    fn clock_decrements_and_increments_at_period_rate_and_clamps() {
        // Decreasing, period 2: volume drops every 2 clocks and stops at 0.
        let mut volume = 2;
        let mut timer = get_period(0x02);
        clock(0x02, true, &mut volume, &mut timer);
        assert_eq!(volume, 2);
        clock(0x02, true, &mut volume, &mut timer);
        assert_eq!((volume, timer), (1, 2));
        clock(0x02, true, &mut volume, &mut timer);
        clock(0x02, true, &mut volume, &mut timer);
        assert_eq!((volume, timer), (0, 2));
        for _ in 0..4 {
            clock(0x02, true, &mut volume, &mut timer);
        }
        assert_eq!(volume, 0);

        // Increasing, period 1: volume rises every clock and stops at 0x0F.
        let mut volume = 0x0E;
        let mut timer = get_period(0x09);
        clock(0x09, true, &mut volume, &mut timer);
        assert_eq!(volume, 0x0F);
        clock(0x09, true, &mut volume, &mut timer);
        assert_eq!(volume, 0x0F);
    }

    #[test]
    fn clock_ignores_inactive_channel() {
        let mut volume = 5;
        let mut timer = 1;
        clock(0x09, false, &mut volume, &mut timer);
        assert_eq!((volume, timer), (5, 1));
    }

    #[test]
    fn zombie_mode_applies_only_when_active() {
        let mut volume = 5;
        apply_zombie_mode(0x00, 0x00, false, 0, &mut volume);
        assert_eq!(volume, 5);
    }

    #[test]
    fn zombie_mode_adds_one_for_period_zero_with_running_timer() {
        let mut volume = 5;
        apply_zombie_mode(0x08, 0x08, true, 3, &mut volume);
        assert_eq!(volume, 6);

        // Timer at zero: no increment.
        let mut volume = 5;
        apply_zombie_mode(0x08, 0x08, true, 0, &mut volume);
        assert_eq!(volume, 5);
    }

    #[test]
    fn zombie_mode_applies_expected_volume_adjustments() {
        let cases = [
            // (old, new, timer, starting volume, expected volume)
            (0x00, 0x00, 0, 3, 5),   // decreasing with stopped timer: +2
            (0x02, 0x02, 1, 3, 5),   // decreasing, non-zero period: +2
            (0x0A, 0x0A, 1, 3, 3),   // increasing: no addition
            (0x00, 0x08, 0, 3, 11),  // +2 then invert direction: 16 - 5
            (0x08, 0x00, 0, 3, 13),  // no addition, invert direction: 16 - 3
            (0x00, 0x08, 0, 15, 15), // result masked to 4 bits
        ];

        for (old, new, timer, volume, expected) in cases {
            let mut actual = volume;
            apply_zombie_mode(old, new, true, timer, &mut actual);
            assert_eq!(actual, expected, "old {old:#04X} new {new:#04X}");
        }
    }
}
