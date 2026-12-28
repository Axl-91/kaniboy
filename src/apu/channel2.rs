//! APU channel 2 (pulse square wave with envelope, no sweep).
//!
//! Implements NR21-NR24 behavior: duty/length, volume envelope, frequency
//! timer, trigger semantics, and DMG register read masks.

use crate::apu::{length_counter::LengthCounter, pulse};

pub(super) const NR21_ADDRESS: u16 = 0xFF16;
const NR22_ADDRESS: u16 = 0xFF17;
const NR23_ADDRESS: u16 = 0xFF18;
const NR24_ADDRESS: u16 = 0xFF19;

const NR21_READ_MASK: u8 = 0x3F;
const NR23_READ_VALUE: u8 = 0xFF;
const NR24_READ_MASK: u8 = 0xBF;

const NR24_TRIGGER_MASK: u8 = 0x80;

const NR21_LENGTH_MASK: u8 = 0x3F;
const NR24_LENGTH_ENABLE_MASK: u8 = 0x40;

pub(super) struct Channel2 {
    active: bool,
    initial_output_suppressed: bool,

    nr21: u8,
    nr22: u8,
    nr23: u8,
    nr24: u8,

    frequency_timer: u16,
    duty_position: u8,

    envelope_volume: u8,
    envelope_timer: u8,

    length_counter: LengthCounter,
    length_enabled: bool,
}

impl Channel2 {
    pub(crate) fn new() -> Self {
        Self {
            active: false,
            initial_output_suppressed: false,

            nr21: 0,
            nr22: 0,
            nr23: 0,
            nr24: 0,

            frequency_timer: 0,
            duty_position: 0,

            envelope_volume: 0,
            envelope_timer: 0,

            length_counter: LengthCounter::default(),
            length_enabled: false,
        }
    }

    pub(super) fn reset(&mut self) {
        let length = self.length_counter.get_counter();

        *self = Self::new();
        self.nr21 = 0x00;
        self.nr22 = 0x00;
        self.nr23 = 0x00;
        self.nr24 = 0x00;

        self.length_counter.set_counter(length);
    }

    pub(crate) fn read(&self, address: u16) -> u8 {
        match address {
            NR21_ADDRESS => self.nr21 | NR21_READ_MASK,
            NR22_ADDRESS => self.nr22,
            NR23_ADDRESS => NR23_READ_VALUE,
            NR24_ADDRESS => self.nr24 | NR24_READ_MASK,
            _ => 0xFF,
        }
    }

    #[cfg(test)]
    pub(crate) fn write(&mut self, address: u16, value: u8) {
        self.write_with_extra_length_clock(address, value, false);
    }

    pub(super) fn write_with_extra_length_clock(
        &mut self,
        address: u16,
        value: u8,
        extra_length_clock: bool,
    ) {
        match address {
            NR21_ADDRESS => {
                self.nr21 = value;
                self.length_counter
                    .load(u16::from(value & NR21_LENGTH_MASK));
            }
            NR22_ADDRESS => {
                super::envelope::apply_zombie_mode(
                    self.nr22,
                    value,
                    self.active,
                    self.envelope_timer,
                    &mut self.envelope_volume,
                );

                self.nr22 = value;

                if !self.is_dac_enabled() {
                    self.active = false;
                }
            }
            NR23_ADDRESS => self.nr23 = value,
            NR24_ADDRESS => {
                let was_length_enabled = self.length_enabled;

                self.nr24 = value & !NR24_TRIGGER_MASK;
                self.length_enabled = value & NR24_LENGTH_ENABLE_MASK != 0;

                if !was_length_enabled
                    && self.length_enabled
                    && extra_length_clock
                    && self.length_counter.tick()
                {
                    self.active = false;
                }

                if value & NR24_TRIGGER_MASK != 0 {
                    self.trigger(extra_length_clock);
                }
            }
            _ => {}
        }
    }

    fn is_dac_enabled(&self) -> bool {
        super::envelope::is_dac_enabled(self.nr22)
    }

    fn get_frequency(&self) -> u16 {
        pulse::get_frequency(self.nr23, self.nr24)
    }

    fn get_frequency_period(&self) -> u16 {
        pulse::get_frequency_period(self.get_frequency())
    }

    fn trigger(&mut self, extra_length_clock: bool) {
        self.active = self.is_dac_enabled();

        if self.length_counter.is_zero() {
            self.length_counter.reload();

            if self.length_enabled && extra_length_clock {
                self.length_counter.tick();
            }
        }

        self.frequency_timer = self.get_frequency_period();

        super::envelope::trigger(
            self.nr22,
            &mut self.envelope_volume,
            &mut self.envelope_timer,
        );

        self.initial_output_suppressed = true;
    }

    pub(crate) fn is_active(&self) -> bool {
        self.active
    }

    pub(crate) fn clock_envelope(&mut self) {
        super::envelope::clock(
            self.nr22,
            self.active,
            &mut self.envelope_volume,
            &mut self.envelope_timer,
        );
    }

    pub(crate) fn clock_length(&mut self) {
        if !self.length_enabled {
            return;
        }

        if self.length_counter.tick() {
            self.active = false;
        }
    }

    pub(crate) fn tick(&mut self) {
        let frequency_period = self.get_frequency_period();

        pulse::tick(
            self.active,
            &mut self.frequency_timer,
            frequency_period,
            &mut self.duty_position,
            &mut self.initial_output_suppressed,
        );
    }

    fn get_duty_output(&self) -> bool {
        pulse::get_duty_output(self.nr21, self.duty_position)
    }

    pub(crate) fn get_output(&self) -> u8 {
        if !self.active || !self.is_dac_enabled() || self.initial_output_suppressed {
            return 0;
        }

        if self.get_duty_output() {
            self.envelope_volume
        } else {
            0
        }
    }

    pub(super) fn write_length_counter(&mut self, value: u8) {
        self.length_counter
            .load(u16::from(value & NR21_LENGTH_MASK));
    }

    #[cfg(test)]
    pub(super) fn get_length_counter_for_test(&self) -> u16 {
        self.length_counter.get_counter()
    }
}

impl Default for Channel2 {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use crate::apu::{Apu, length_counter::LENGTH_COUNTER_MAX};

    use super::*;

    const DAC_ENABLED: u8 = 0xF8;
    const DUTY_3: u8 = 0b1100_0000; // high at duty positions 1..=6
    const MAX_FREQUENCY: u16 = 0x07FF;

    /// Sets NR21..NR24 and triggers the channel with the given frequency.
    fn triggered(nr21: u8, nr22: u8, frequency: u16) -> Channel2 {
        let mut channel = Channel2::new();
        channel.write(NR21_ADDRESS, nr21);
        channel.write(NR22_ADDRESS, nr22);
        channel.write(NR23_ADDRESS, frequency as u8);
        channel.write(
            NR24_ADDRESS,
            NR24_TRIGGER_MASK | ((frequency >> 8) as u8 & 0b0000_0111),
        );
        channel
    }

    /// Advances one frequency period, enough to leave a duty-3 high step.
    fn tick_to_high_duty(channel: &mut Channel2, frequency: u16) {
        for _ in 0..pulse::get_frequency_period(frequency) {
            channel.tick();
        }
    }

    #[test]
    fn register_reads_apply_masks_and_unknown_address_reads_ff() {
        let mut channel = Channel2::new();
        channel.write(NR21_ADDRESS, 0b1000_1010);
        channel.write(NR22_ADDRESS, 0b1100_0101);
        channel.write(NR23_ADDRESS, 0b0110_1010);
        channel.write(NR24_ADDRESS, 0b0100_0011);

        assert_eq!(channel.read(NR21_ADDRESS), 0b1011_1111);
        assert_eq!(channel.read(NR22_ADDRESS), 0b1100_0101);
        assert_eq!(channel.read(NR23_ADDRESS), 0xFF);
        assert_eq!(channel.read(NR24_ADDRESS), 0xFF);
        assert_eq!(channel.read(0xFF20), 0xFF);
    }

    #[test]
    fn trigger_requires_dac_and_disabling_dac_stops_output() {
        let mut channel = Channel2::new();
        assert!(!channel.is_active());
        assert_eq!(channel.get_output(), 0);

        channel.write(NR22_ADDRESS, 0x00);
        channel.write(NR24_ADDRESS, NR24_TRIGGER_MASK);
        assert!(!channel.is_active());

        channel.write(NR22_ADDRESS, DAC_ENABLED);
        channel.write(NR24_ADDRESS, NR24_TRIGGER_MASK);
        assert!(channel.is_active());
        assert_eq!(channel.get_output(), 0); // initial output suppressed

        channel.write(NR22_ADDRESS, 0x00);
        assert!(!channel.is_active());
        assert_eq!(channel.get_output(), 0);
    }

    #[test]
    fn output_follows_duty_step_and_envelope_volume() {
        let mut channel = triggered(DUTY_3, 0xA1, MAX_FREQUENCY); // volume 10, period 1, -
        assert_eq!(channel.get_output(), 0);

        tick_to_high_duty(&mut channel, MAX_FREQUENCY);
        assert_eq!(channel.get_output(), 10);

        for _ in 0..7 {
            tick_to_high_duty(&mut channel, MAX_FREQUENCY); // position 0 (low duty step)
        }
        assert_eq!(channel.get_output(), 0);

        channel.clock_envelope(); // 10 -> 9
        tick_to_high_duty(&mut channel, MAX_FREQUENCY);
        assert_eq!(channel.get_output(), 9);
    }

    #[test]
    fn envelope_clamps_in_both_directions_and_holds_on_period_zero() {
        let mut increasing = triggered(DUTY_3, 0xF9, MAX_FREQUENCY); // 15, period 1, +
        for _ in 0..20 {
            increasing.clock_envelope();
        }
        tick_to_high_duty(&mut increasing, MAX_FREQUENCY);
        assert_eq!(increasing.get_output(), 0x0F);

        let mut decreasing = triggered(DUTY_3, 0x02, MAX_FREQUENCY); // 0, period 2, -
        for _ in 0..20 {
            decreasing.clock_envelope();
        }
        tick_to_high_duty(&mut decreasing, MAX_FREQUENCY);
        assert_eq!(decreasing.get_output(), 0);

        let mut static_volume = triggered(DUTY_3, 0x58, MAX_FREQUENCY); // 5, period 0
        for _ in 0..16 {
            static_volume.clock_envelope();
        }
        tick_to_high_duty(&mut static_volume, MAX_FREQUENCY);
        assert_eq!(static_volume.get_output(), 5);
    }

    #[test]
    fn length_counter_disables_channel_only_when_length_enabled() {
        let mut with_length = triggered(0xFF, DAC_ENABLED, 0); // length 63 -> 1 step
        with_length.write(NR24_ADDRESS, NR24_LENGTH_ENABLE_MASK);
        assert!(with_length.is_active());
        with_length.clock_length();
        assert!(!with_length.is_active());

        let mut without_length = triggered(0xFF, DAC_ENABLED, 0);
        without_length.write(NR24_ADDRESS, 0);
        without_length.clock_length();
        assert!(without_length.is_active());
    }

    #[test]
    fn extra_length_clock_on_length_enable_and_trigger() {
        let mut channel = Channel2::new();
        channel.write_with_extra_length_clock(NR21_ADDRESS, 0xFF, false); // 1 step left
        channel.write_with_extra_length_clock(NR24_ADDRESS, NR24_LENGTH_ENABLE_MASK, true);
        assert_eq!(channel.get_length_counter_for_test(), 0);
        assert!(!channel.is_active());

        channel.write(NR22_ADDRESS, DAC_ENABLED);
        channel.write_with_extra_length_clock(
            NR24_ADDRESS,
            NR24_TRIGGER_MASK | NR24_LENGTH_ENABLE_MASK,
            true,
        );
        assert!(channel.is_active());
        assert_eq!(
            channel.get_length_counter_for_test(),
            LENGTH_COUNTER_MAX - 1
        );
    }

    #[test]
    fn zombie_mode_on_nr22_write_changes_output() {
        let mut channel = triggered(DUTY_3, 0xF0, MAX_FREQUENCY); // volume 15, period 0
        tick_to_high_duty(&mut channel, MAX_FREQUENCY);
        assert_eq!(channel.get_output(), 15);

        channel.write(NR22_ADDRESS, 0x18); // +1 (period 0, timer running), then invert -> 0
        assert_eq!(channel.get_output(), 0);
    }

    #[test]
    fn reset_clears_state_but_preserves_length_counter() {
        let mut channel = triggered(DUTY_3, DAC_ENABLED, MAX_FREQUENCY);
        channel.write_length_counter(10);
        tick_to_high_duty(&mut channel, MAX_FREQUENCY);

        channel.reset();

        assert!(!channel.is_active());
        assert_eq!(
            channel.get_length_counter_for_test(),
            LENGTH_COUNTER_MAX - 10
        );
        assert_eq!(channel.read(NR21_ADDRESS), 0x3F);
        assert_eq!(channel.read(NR22_ADDRESS), 0x00);
        assert_eq!(channel.read(NR23_ADDRESS), 0xFF);
        assert_eq!(channel.read(NR24_ADDRESS), 0xBF);
    }

    #[test]
    fn length_counter_can_be_written_when_apu_is_disabled() {
        let mut apu = Apu::new();

        apu.write(0xFF26, 0x00); // NR52: APU off
        apu.write(NR21_ADDRESS, 10);

        assert_eq!(
            apu.channel2.get_length_counter_for_test(),
            LENGTH_COUNTER_MAX - 10
        );
        assert_eq!(apu.read(0xFF26), 0x70);
    }
}
