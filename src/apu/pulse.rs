//! Shared pulse-channel helpers (duty waveform and frequency timer).
//!
//! Used by CH1/CH2 to decode NRxx frequency/duty registers and advance the
//! duty-step timer that produces the square-wave output.

const FREQUENCY_TIMER_MULTIPLIER: u16 = 4;

/// Maximum 11-bit pulse frequency value.
pub(super) const FREQUENCY_MAX: u16 = 0x07FF;
/// Number of duty waveform steps per cycle.
pub(super) const DUTY_STEPS: u8 = 8;

const FREQUENCY_HIGH_MASK: u8 = 0b0000_0111;

const DUTY_MASK: u8 = 0b1100_0000;
const DUTY_SHIFT: u32 = 6;

const DUTY_PATTERNS: [u8; 4] = [0b1000_0000, 0b1000_0001, 0b1110_0001, 0b0111_1110];

pub(super) fn get_frequency(low: u8, high: u8) -> u16 {
    let low = u16::from(low);
    let high = u16::from(high & FREQUENCY_HIGH_MASK);

    (high << u8::BITS) | low
}

pub(super) fn get_frequency_period(frequency: u16) -> u16 {
    (FREQUENCY_MAX + 1 - frequency) * FREQUENCY_TIMER_MULTIPLIER
}

pub(super) fn get_duty_output(duty_register: u8, duty_position: u8) -> bool {
    let duty = usize::from((duty_register & DUTY_MASK) >> DUTY_SHIFT);
    let pattern = DUTY_PATTERNS[duty];
    let bit = (pattern >> duty_position) & 1;

    bit != 0
}

pub(super) fn tick(
    active: bool,
    frequency_timer: &mut u16,
    frequency_period: u16,
    duty_position: &mut u8,
    initial_output_suppressed: &mut bool,
) {
    if !active {
        return;
    }

    *frequency_timer -= 1;

    if *frequency_timer == 0 {
        *frequency_timer = frequency_period;
        *duty_position = (*duty_position + 1) % DUTY_STEPS;
        *initial_output_suppressed = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_frequency_combines_eleven_bits_and_masks_high_bits() {
        for (low, high, expected) in [
            (0x00, 0x00, 0x000),
            (0x34, 0xF2, 0x234),
            (0xFF, 0xFF, FREQUENCY_MAX),
        ] {
            assert_eq!(get_frequency(low, high), expected);
        }
    }

    #[test]
    fn frequency_period_shrinks_as_frequency_grows() {
        assert_eq!(get_frequency_period(FREQUENCY_MAX), 4);
        assert_eq!(get_frequency_period(0x7FE), 8);
        assert_eq!(get_frequency_period(0), (FREQUENCY_MAX + 1) * 4);
    }

    #[test]
    fn duty_patterns_match_four_duty_cycles() {
        // 12.5%, 25%, 50%, 75% high at each of the 8 duty positions
        // (NRx1 bit 7 is duty position 0 in hardware, indexed from LSB here).
        let expected = [
            [false, false, false, false, false, false, false, true],
            [true, false, false, false, false, false, false, true],
            [true, false, false, false, false, true, true, true],
            [false, true, true, true, true, true, true, false],
        ];

        for (duty, pattern) in expected.iter().enumerate() {
            let register = (duty as u8) << 6;
            for position in 0..DUTY_STEPS {
                assert_eq!(
                    get_duty_output(register, position),
                    pattern[position as usize],
                    "duty {duty} position {position}"
                );
                // Lower bits of the NRx1 register do not affect the duty pattern.
                assert_eq!(
                    get_duty_output(register | 0x3F, position),
                    pattern[position as usize]
                );
            }
        }
    }

    #[test]
    fn tick_advances_duty_only_after_full_period() {
        let period = get_frequency_period(0x7FD); // 12 T-cycles
        let mut timer = period;
        let mut position = 0;
        let mut suppressed = true;

        for _ in 0..period - 1 {
            tick(true, &mut timer, period, &mut position, &mut suppressed);
            assert_eq!(position, 0);
            assert!(suppressed);
        }

        tick(true, &mut timer, period, &mut position, &mut suppressed);
        assert_eq!(timer, period);
        assert_eq!(position, 1);
        assert!(!suppressed);

        // Wraps around after 8 duty steps.
        timer = 1;
        position = DUTY_STEPS - 1;
        tick(true, &mut timer, period, &mut position, &mut suppressed);
        assert_eq!(position, 0);
    }

    #[test]
    fn tick_does_nothing_when_channel_is_inactive() {
        let period = 16;
        let mut timer = 4;
        let mut position = 3;
        let mut suppressed = true;

        tick(false, &mut timer, period, &mut position, &mut suppressed);

        assert_eq!(timer, 4);
        assert_eq!(position, 3);
        assert!(suppressed);
    }
}
