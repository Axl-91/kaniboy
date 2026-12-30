//! APU channel 4 (noise / LFSR).
//!
//! Implements NR41-NR44 behavior: length counter, volume envelope, polynomial
//! counter (7/15-bit LFSR modes), frequency timer, trigger semantics, and DMG
//! register read masks.

use crate::apu::envelope;
use crate::apu::length_counter::LengthCounter;

pub(super) const NR41_ADDRESS: u16 = 0xFF20;
const NR42_ADDRESS: u16 = 0xFF21;
const NR43_ADDRESS: u16 = 0xFF22;
const NR44_ADDRESS: u16 = 0xFF23;

const NR41_LENGTH_MASK: u8 = 0b0011_1111;

const NR44_TRIGGER_MASK: u8 = 0b1000_0000;
const NR44_LENGTH_ENABLE_MASK: u8 = 0b0100_0000;

const NR41_READ_VALUE: u8 = 0xFF;
const NR42_READ_MASK: u8 = 0b0000_0000;
const NR43_READ_MASK: u8 = 0b0000_0000;
const NR44_READ_MASK: u8 = 0b1011_1111;

const NR43_CLOCK_SHIFT_MASK: u8 = 0b1111_0000;
const NR43_WIDTH_MODE_MASK: u8 = 0b0000_1000;
const NR43_DIVISOR_MASK: u8 = 0b0000_0111;

const LFSR_INITIAL_VALUE: u16 = 0x7FFF;
const LFSR_FEEDBACK_MASK: u16 = 0b11;
const LFSR_SHORT_MODE_BIT: u16 = 6;
const LFSR_LONG_MODE_BIT: u16 = 14;

const NOISE_DIVISOR_BASE: u32 = 8;
const NOISE_DIVISORS: [u32; 8] = [8, 16, 32, 48, 64, 80, 96, 112];

pub(super) struct Channel4 {
    active: bool,

    nr41: u8,
    nr42: u8,
    nr43: u8,
    nr44: u8,

    length_counter: LengthCounter,
    length_enabled: bool,

    pub(super) lfsr: u16,
    volume: u8,
    envelope_timer: u8,

    noise_timer: u32,
}

impl Channel4 {
    pub(super) fn new() -> Self {
        Self {
            active: false,

            nr41: 0,
            nr42: 0,
            nr43: 0,
            nr44: 0,

            length_counter: LengthCounter::default(),
            length_enabled: false,

            lfsr: 0x7FFF,
            volume: 0,
            envelope_timer: 0,

            noise_timer: 0,
        }
    }

    pub(super) fn reset(&mut self) {
        let length = self.length_counter.get_counter();

        *self = Self::new();
        self.nr41 = 0x00;
        self.nr42 = 0x00;
        self.nr43 = 0x00;
        self.nr44 = 0x00;

        self.length_counter.set_counter(length);
    }

    pub(super) fn read(&self, address: u16) -> u8 {
        match address {
            NR41_ADDRESS => NR41_READ_VALUE,
            NR42_ADDRESS => self.nr42 | NR42_READ_MASK,
            NR43_ADDRESS => self.nr43 | NR43_READ_MASK,
            NR44_ADDRESS => self.nr44 | NR44_READ_MASK,
            _ => 0xFF,
        }
    }

    #[cfg(test)]
    pub(super) fn write(&mut self, address: u16, value: u8) {
        self.write_with_extra_length_clock(address, value, false);
    }

    pub(super) fn write_with_extra_length_clock(
        &mut self,
        address: u16,
        value: u8,
        extra_length_clock: bool,
    ) {
        match address {
            NR41_ADDRESS => {
                self.nr41 = value;
                self.length_counter
                    .load(u16::from(value & NR41_LENGTH_MASK));
            }
            NR42_ADDRESS => {
                self.nr42 = value;

                if !envelope::is_dac_enabled(value) {
                    self.active = false;
                }
            }
            NR43_ADDRESS => self.nr43 = value,
            NR44_ADDRESS => {
                let was_length_enabled = self.length_enabled;

                self.nr44 = value & !NR44_TRIGGER_MASK;
                self.length_enabled = value & NR44_LENGTH_ENABLE_MASK != 0;

                if !was_length_enabled
                    && self.length_enabled
                    && extra_length_clock
                    && self.length_counter.tick()
                {
                    self.active = false;
                }

                if value & NR44_TRIGGER_MASK != 0 {
                    self.trigger(extra_length_clock);
                }
            }
            _ => {}
        }
    }

    fn get_noise_period(&self) -> u32 {
        let clock_shift = u32::from((self.nr43 & NR43_CLOCK_SHIFT_MASK) >> 4);
        let divisor_code = u32::from(self.nr43 & NR43_DIVISOR_MASK);

        let divisor = if divisor_code == 0 {
            NOISE_DIVISOR_BASE
        } else {
            NOISE_DIVISORS[divisor_code as usize]
        };

        divisor << clock_shift
    }

    fn clock_lfsr(&mut self) {
        let feedback = (self.lfsr & LFSR_FEEDBACK_MASK).count_ones() as u16 & 1;

        self.lfsr >>= 1;
        self.lfsr |= feedback << LFSR_LONG_MODE_BIT;

        if self.nr43 & NR43_WIDTH_MODE_MASK != 0 {
            self.lfsr &= !(1 << LFSR_SHORT_MODE_BIT);
            self.lfsr |= feedback << LFSR_SHORT_MODE_BIT;
        }
    }

    pub(super) fn clock_envelope(&mut self) {
        envelope::clock(
            self.nr42,
            self.active,
            &mut self.volume,
            &mut self.envelope_timer,
        );
    }

    fn trigger(&mut self, extra_length_clock: bool) {
        self.active = envelope::is_dac_enabled(self.nr42);

        if self.length_counter.is_zero() {
            self.length_counter.reload();

            if self.length_enabled && extra_length_clock && self.length_counter.tick() {
                self.active = false;
            }
        }

        envelope::trigger(self.nr42, &mut self.volume, &mut self.envelope_timer);
        self.lfsr = LFSR_INITIAL_VALUE;
        self.noise_timer = self.get_noise_period();
    }

    pub(super) fn clock_length(&mut self) {
        if !self.length_enabled {
            return;
        }

        if self.length_counter.tick() {
            self.active = false;
        }
    }

    pub(super) fn is_active(&self) -> bool {
        self.active
    }

    pub(super) fn get_output(&self) -> u8 {
        if !self.active || !envelope::is_dac_enabled(self.nr42) || self.lfsr & 1 != 0 {
            return 0;
        }

        self.volume
    }

    pub(super) fn tick(&mut self) {
        if !self.active {
            return;
        }

        if self.noise_timer > 0 {
            self.noise_timer -= 1;
        }

        if self.noise_timer == 0 {
            self.noise_timer = self.get_noise_period();
            self.clock_lfsr();
        }
    }

    pub(super) fn write_length_counter(&mut self, value: u8) {
        self.length_counter
            .load(u16::from(value & NR41_LENGTH_MASK));
    }

    #[cfg(test)]
    pub(super) fn get_length_counter_for_test(&self) -> u16 {
        self.length_counter.get_counter()
    }
}

impl Default for Channel4 {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use crate::apu::{Apu, length_counter::LENGTH_COUNTER_MAX};

    use super::*;

    const DAC_ENABLED: u8 = 0xF0; // volume 15, decreasing, period 0
    const MAX_VOLUME: u8 = 0x0F;
    const NOISE_CLOCKS_TO_CLEAR_LONG_LFSR: u32 = 15;
    const NOISE_CLOCKS_TO_CLEAR_SHORT_LFSR: u32 = 7;

    fn triggered(nr42: u8, nr43: u8) -> Channel4 {
        let mut channel = Channel4::new();
        channel.write(NR42_ADDRESS, nr42);
        channel.write(NR43_ADDRESS, nr43);
        channel.write(NR44_ADDRESS, NR44_TRIGGER_MASK);
        channel
    }

    /// Triggers in long mode (8 T-cycles per noise clock) and advances to the
    /// first noise clock that clears the LFSR output bit.
    fn cleared_output(nr42: u8) -> Channel4 {
        let mut channel = triggered(nr42, 0);
        for _ in 0..NOISE_CLOCKS_TO_CLEAR_LONG_LFSR * 8 {
            channel.tick();
        }
        channel
    }

    #[test]
    fn register_reads_apply_masks_and_unknown_address_reads_ff() {
        let mut channel = Channel4::new();
        channel.write(NR41_ADDRESS, 0x00);
        channel.write(NR42_ADDRESS, 0b1100_0101);
        channel.write(NR43_ADDRESS, 0b0101_1011);
        channel.write(NR44_ADDRESS, NR44_LENGTH_ENABLE_MASK);

        assert_eq!(channel.read(NR41_ADDRESS), 0xFF);
        assert_eq!(channel.read(NR42_ADDRESS), 0b1100_0101);
        assert_eq!(channel.read(NR43_ADDRESS), 0b0101_1011);
        assert_eq!(channel.read(NR44_ADDRESS), 0xFF); // length enable | 0xBF
        assert_eq!(channel.read(0xFF24), 0xFF);

        // The trigger bit is stripped on write and reads back as zero.
        channel.write(NR44_ADDRESS, NR44_TRIGGER_MASK);
        assert_eq!(channel.read(NR44_ADDRESS), NR44_READ_MASK);
    }

    #[test]
    fn trigger_requires_dac_and_disabling_dac_stops_output() {
        let mut channel = Channel4::new();
        assert!(!channel.is_active());
        assert_eq!(channel.get_output(), 0);
        for _ in 0..16 {
            channel.tick(); // inactive channel ignores ticks
        }
        assert!(!channel.is_active());

        channel.write(NR42_ADDRESS, 0x07); // DAC disabled: only envelope bits set
        channel.write(NR44_ADDRESS, NR44_TRIGGER_MASK);
        assert!(!channel.is_active());

        channel.write(NR42_ADDRESS, DAC_ENABLED);
        channel.write(NR44_ADDRESS, NR44_TRIGGER_MASK);
        assert!(channel.is_active());
        assert_eq!(channel.get_output(), 0); // LFSR bit 0 starts set

        channel.write(NR42_ADDRESS, 0);
        assert!(!channel.is_active());
        assert_eq!(channel.get_output(), 0);
    }

    #[test]
    fn output_follows_envelope_volume_and_clamps() {
        let mut increasing = cleared_output(0x19); // volume 1, +, period 1
        assert_eq!(increasing.get_output(), 1);
        for _ in 0..20 {
            increasing.clock_envelope();
        }
        assert_eq!(increasing.get_output(), MAX_VOLUME);

        let mut decreasing = cleared_output(0xE1); // volume 14, -, period 1
        assert_eq!(decreasing.get_output(), 14);
        for _ in 0..20 {
            decreasing.clock_envelope();
        }
        assert_eq!(decreasing.get_output(), 0);

        let mut static_volume = cleared_output(0x78); // volume 7, period 0
        for _ in 0..16 {
            static_volume.clock_envelope();
        }
        assert_eq!(static_volume.get_output(), 7);
    }

    #[test]
    fn envelope_period_gates_volume_steps() {
        let mut channel = cleared_output(0x1A); // volume 1, +, period 2
        assert_eq!(channel.get_output(), 1);

        channel.clock_envelope();
        assert_eq!(channel.get_output(), 1);

        channel.clock_envelope();
        assert_eq!(channel.get_output(), 2);
    }

    #[test]
    fn envelope_register_write_keeps_current_volume_until_retrigger() {
        let mut channel = cleared_output(0xA1); // volume 10, decreasing, period 1
        assert_eq!(channel.get_output(), 10);

        channel.write(NR42_ADDRESS, 0x51); // volume 5, decreasing, period 1
        assert_eq!(channel.get_output(), 10);

        channel.write(NR44_ADDRESS, NR44_TRIGGER_MASK);
        for _ in 0..NOISE_CLOCKS_TO_CLEAR_LONG_LFSR * 8 {
            channel.tick();
        }
        assert_eq!(channel.get_output(), 5);
    }

    #[test]
    fn length_counter_disables_channel_only_when_length_enabled() {
        let mut with_length = Channel4::new();
        with_length.write(NR41_ADDRESS, 0xFF); // 1 step left
        with_length.write(NR42_ADDRESS, DAC_ENABLED);
        with_length.write(NR44_ADDRESS, NR44_TRIGGER_MASK | NR44_LENGTH_ENABLE_MASK);
        assert!(with_length.is_active());
        with_length.clock_length();
        assert!(!with_length.is_active());

        let mut without_length = Channel4::new();
        without_length.write(NR41_ADDRESS, 0xFF);
        without_length.write(NR42_ADDRESS, DAC_ENABLED);
        without_length.write(NR44_ADDRESS, NR44_TRIGGER_MASK);
        without_length.clock_length();
        assert!(without_length.is_active());
    }

    #[test]
    fn extra_length_clock_on_length_enable_and_trigger() {
        let mut channel = Channel4::new();
        channel.write_with_extra_length_clock(NR41_ADDRESS, 0xFF, false); // 1 step left
        channel.write_with_extra_length_clock(NR44_ADDRESS, NR44_LENGTH_ENABLE_MASK, true);
        assert_eq!(channel.get_length_counter_for_test(), 0);
        assert!(!channel.is_active());

        channel.write(NR42_ADDRESS, DAC_ENABLED);
        channel.write_with_extra_length_clock(
            NR44_ADDRESS,
            NR44_TRIGGER_MASK | NR44_LENGTH_ENABLE_MASK,
            true,
        );
        assert!(channel.is_active());
        assert_eq!(
            channel.get_length_counter_for_test(),
            LENGTH_COUNTER_MAX - 1
        );
    }

    #[test]
    fn long_and_short_lfsr_modes_clear_output_at_different_clocks() {
        let mut long = triggered(DAC_ENABLED, 0x00);
        let mut short = triggered(DAC_ENABLED, NR43_WIDTH_MODE_MASK);

        for _ in 0..(NOISE_CLOCKS_TO_CLEAR_SHORT_LFSR - 1) * 8 {
            long.tick();
            short.tick();
        }
        assert_eq!(long.get_output(), 0);
        assert_eq!(short.get_output(), 0);

        for _ in 0..8 {
            long.tick();
            short.tick();
        }
        assert_eq!(short.get_output(), MAX_VOLUME);
        assert_eq!(long.get_output(), 0);

        for _ in 0..(NOISE_CLOCKS_TO_CLEAR_LONG_LFSR - NOISE_CLOCKS_TO_CLEAR_SHORT_LFSR) * 8 {
            long.tick();
        }
        assert_eq!(long.get_output(), MAX_VOLUME);
    }

    #[test]
    fn long_mode_output_clears_after_fifteen_noise_clocks_for_every_divisor() {
        let divisors = [8u32, 16, 32, 48, 64, 80, 96, 112];

        for (divisor_code, divisor) in divisors.into_iter().enumerate() {
            let nr43 = divisor_code as u8;
            let mut channel = triggered(DAC_ENABLED, nr43);
            let clear_tick = NOISE_CLOCKS_TO_CLEAR_LONG_LFSR * divisor;

            for _ in 0..clear_tick - 1 {
                channel.tick();
            }
            assert_eq!(
                channel.get_output(),
                0,
                "divisor code {divisor_code} cleared too early"
            );

            channel.tick();
            assert_eq!(
                channel.get_output(),
                MAX_VOLUME,
                "divisor code {divisor_code} did not clear at {clear_tick} ticks"
            );
        }
    }

    #[test]
    fn clock_shift_scales_noise_period() {
        // Divisor code 3 -> 48 T-cycles, shift 2 -> 192 T-cycles per noise clock.
        let clock_shift = 2u8;
        let divisor = 48u32;
        let period = divisor << clock_shift;
        let mut channel = triggered(DAC_ENABLED, (clock_shift << 4) | 3);

        for _ in 0..NOISE_CLOCKS_TO_CLEAR_LONG_LFSR * period - 1 {
            channel.tick();
        }
        assert_eq!(channel.get_output(), 0);

        channel.tick();
        assert_eq!(channel.get_output(), MAX_VOLUME);
    }

    #[test]
    fn retrigger_resets_lfsr_and_noise_timer() {
        let mut channel = triggered(DAC_ENABLED, 0);
        for _ in 0..NOISE_CLOCKS_TO_CLEAR_LONG_LFSR * 8 {
            channel.tick();
        }
        assert_eq!(channel.get_output(), MAX_VOLUME);

        channel.write(NR44_ADDRESS, NR44_TRIGGER_MASK);
        assert_eq!(channel.get_output(), 0);

        for _ in 0..NOISE_CLOCKS_TO_CLEAR_LONG_LFSR * 8 - 1 {
            channel.tick();
        }
        assert_eq!(channel.get_output(), 0);

        channel.tick();
        assert_eq!(channel.get_output(), MAX_VOLUME);
    }

    #[test]
    fn reset_clears_state_but_preserves_length_counter() {
        let mut channel = triggered(DAC_ENABLED, 0x00);
        channel.write_length_counter(10);
        for _ in 0..NOISE_CLOCKS_TO_CLEAR_LONG_LFSR * 8 {
            channel.tick();
        }
        assert_eq!(channel.get_output(), MAX_VOLUME);

        channel.reset();

        assert!(!channel.is_active());
        assert_eq!(channel.get_output(), 0);
        assert_eq!(
            channel.get_length_counter_for_test(),
            LENGTH_COUNTER_MAX - 10
        );
        assert_eq!(channel.read(NR41_ADDRESS), 0xFF);
        assert_eq!(channel.read(NR42_ADDRESS), 0x00);
        assert_eq!(channel.read(NR43_ADDRESS), 0x00);
        assert_eq!(channel.read(NR44_ADDRESS), 0xBF);
    }

    #[test]
    fn length_counter_can_be_written_when_apu_is_disabled() {
        let mut apu = Apu::new();

        apu.write(0xFF26, 0x00); // NR52: APU off
        apu.write(NR41_ADDRESS, 10);

        assert_eq!(
            apu.channel4.get_length_counter_for_test(),
            LENGTH_COUNTER_MAX - 10
        );
        assert_eq!(apu.read(0xFF26), 0x70);
    }
}
