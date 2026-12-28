//! APU channel 1 (pulse square wave with sweep and envelope).
//!
//! Implements NR10-NR14, including sweep negate/reload quirks and trigger
//! interactions with the length counter on frame-sequencer length steps.

use crate::apu::{envelope, length_counter::LengthCounter, pulse};

const NR10_ADDRESS: u16 = 0xFF10;
pub(super) const NR11_ADDRESS: u16 = 0xFF11;
const NR12_ADDRESS: u16 = 0xFF12;
const NR13_ADDRESS: u16 = 0xFF13;
const NR14_ADDRESS: u16 = 0xFF14;

const NR10_READ_MASK: u8 = 0x80;
const NR11_READ_MASK: u8 = 0x3F;
const NR13_READ_VALUE: u8 = 0xFF;
const NR14_READ_MASK: u8 = 0xBF;

const NR14_TRIGGER_MASK: u8 = 0x80;

const FREQUENCY_MAX: u16 = 0x07FF;
const NR14_FREQUENCY_MASK: u8 = 0b0000_0111;

const NR10_SWEEP_PERIOD_MASK: u8 = 0b0111_0000;
const NR10_SWEEP_PERIOD_SHIFT: u32 = 4;
const NR10_SWEEP_DIRECTION_MASK: u8 = 0b0000_1000;
const NR10_SWEEP_SHIFT_MASK: u8 = 0b0000_0111;

const NR11_LENGTH_MASK: u8 = 0x3F;
const NR14_LENGTH_ENABLE_MASK: u8 = 0x40;

const SWEEP_PERIOD_ZERO: u8 = 8;

pub(super) struct Channel1 {
    active: bool,
    initial_output_suppressed: bool,

    nr10: u8,
    nr11: u8,
    nr12: u8,
    nr13: u8,
    nr14: u8,

    frequency_timer: u16,
    duty_position: u8,

    envelope_volume: u8,
    envelope_timer: u8,

    sweep_timer: u8,
    sweep_shadow_frequency: u16,
    sweep_enabled: bool,

    length_counter: LengthCounter,
    length_enabled: bool,

    sweep_negate_calculated: bool,
}

impl Channel1 {
    pub(super) fn new() -> Self {
        Self {
            active: false,
            initial_output_suppressed: false,

            nr10: 0x00,
            nr11: 0b1000_0000,
            nr12: 0xF3,
            nr13: 0x00,
            nr14: 0x00,

            frequency_timer: 0,
            duty_position: 0,

            envelope_volume: 0,
            envelope_timer: 0,

            sweep_timer: 0,
            sweep_shadow_frequency: 0,
            sweep_enabled: false,

            length_counter: LengthCounter::default(),
            length_enabled: false,

            sweep_negate_calculated: false,
        }
    }

    pub(super) fn reset(&mut self) {
        let length = self.length_counter.get_counter();

        *self = Self::new();
        self.nr10 = 0x00;
        self.nr11 = 0x00;
        self.nr12 = 0x00;
        self.nr13 = 0x00;
        self.nr14 = 0x00;

        self.length_counter.set_counter(length);
    }

    pub(super) fn read(&self, address: u16) -> u8 {
        match address {
            NR10_ADDRESS => self.nr10 | NR10_READ_MASK,
            NR11_ADDRESS => self.nr11 | NR11_READ_MASK,
            NR12_ADDRESS => self.nr12,
            NR13_ADDRESS => NR13_READ_VALUE,
            NR14_ADDRESS => self.nr14 | NR14_READ_MASK,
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
            NR10_ADDRESS => {
                let was_negate = self.get_sweep_direction_decrease();
                let is_negate = value & NR10_SWEEP_DIRECTION_MASK != 0;

                if was_negate && !is_negate && self.sweep_negate_calculated {
                    self.active = false;
                }

                self.nr10 = value;
            }
            NR11_ADDRESS => {
                self.nr11 = value;
                self.length_counter
                    .load(u16::from(value & NR11_LENGTH_MASK));
            }
            NR12_ADDRESS => {
                super::envelope::apply_zombie_mode(
                    self.nr12,
                    value,
                    self.active,
                    self.envelope_timer,
                    &mut self.envelope_volume,
                );

                self.nr12 = value;

                if !self.is_dac_enabled() {
                    self.active = false;
                }
            }
            NR13_ADDRESS => self.nr13 = value,
            NR14_ADDRESS => {
                let was_length_enabled = self.length_enabled;

                self.nr14 = value & !NR14_TRIGGER_MASK;
                self.length_enabled = value & NR14_LENGTH_ENABLE_MASK != 0;

                if !was_length_enabled
                    && self.length_enabled
                    && extra_length_clock
                    && self.length_counter.tick()
                {
                    self.active = false;
                }

                if value & NR14_TRIGGER_MASK != 0 {
                    self.trigger(extra_length_clock);
                }
            }
            _ => {}
        }
    }

    fn get_sweep_period(&self) -> u8 {
        (self.nr10 & NR10_SWEEP_PERIOD_MASK) >> NR10_SWEEP_PERIOD_SHIFT
    }

    fn get_sweep_direction_decrease(&self) -> bool {
        self.nr10 & NR10_SWEEP_DIRECTION_MASK != 0
    }

    fn get_sweep_shift(&self) -> u8 {
        self.nr10 & NR10_SWEEP_SHIFT_MASK
    }

    /// Writes the 11-bit frequency to NR13 and NR14.
    fn set_frequency(&mut self, frequency: u16) {
        self.nr13 = frequency as u8;

        self.nr14 = (self.nr14 & !NR14_FREQUENCY_MASK)
            | ((frequency >> u8::BITS) as u8 & NR14_FREQUENCY_MASK);
    }

    fn is_dac_enabled(&self) -> bool {
        envelope::is_dac_enabled(self.nr12)
    }

    pub(super) fn is_active(&self) -> bool {
        self.active
    }

    fn get_frequency(&self) -> u16 {
        pulse::get_frequency(self.nr13, self.nr14)
    }

    #[cfg(test)]
    pub(super) fn get_frequency_for_test(&self) -> u16 {
        self.get_frequency()
    }

    /// Calculates the pulse timer period in T-cycles from the 11-bit frequency.
    fn get_frequency_period(&self) -> u16 {
        pulse::get_frequency_period(self.get_frequency())
    }

    /// Calculates the next frequency according to the sweep settings.
    ///
    /// Returns `None` when the shift is zero or the result exceeds the
    /// maximum frequency.
    fn calculate_sweep_frequency(&mut self) -> Option<u16> {
        let shift = self.get_sweep_shift();

        let frequency = self.sweep_shadow_frequency;
        let delta = frequency >> shift;

        let new_frequency = if self.get_sweep_direction_decrease() {
            self.sweep_negate_calculated = true;
            frequency - delta
        } else {
            frequency + delta
        };

        if new_frequency > FREQUENCY_MAX {
            return None;
        }

        Some(new_frequency)
    }

    /// Advances the sweep and applies a new frequency when its timer expires.
    pub(super) fn clock_sweep(&mut self) {
        if !self.tick_sweep_timer() || self.get_sweep_period() == 0 {
            return;
        }

        let Some(frequency) = self.calculate_sweep_frequency() else {
            self.active = false;
            return;
        };

        if self.get_sweep_shift() == 0 {
            return;
        }

        self.sweep_shadow_frequency = frequency;
        self.set_frequency(frequency);

        if self.calculate_sweep_frequency().is_none() {
            self.active = false;
        }
    }

    pub(super) fn clock_length(&mut self) {
        if !self.length_enabled {
            return;
        }

        if self.length_counter.tick() {
            self.active = false;
        }
    }

    /// Triggers the channel and initializes its frequency timer and envelope.
    ///
    /// The channel becomes active only if its DAC is enabled.
    fn trigger(&mut self, extra_length_clock: bool) {
        self.sweep_negate_calculated = false;
        self.active = self.is_dac_enabled();

        if self.length_counter.is_zero() {
            self.length_counter.reload();

            if self.length_enabled && extra_length_clock {
                self.length_counter.tick();
            }
        }
        self.frequency_timer = self.get_frequency_period();

        self.sweep_shadow_frequency = self.get_frequency();

        let sweep_period = self.get_sweep_period();
        self.sweep_timer = if sweep_period == 0 {
            SWEEP_PERIOD_ZERO
        } else {
            sweep_period
        };

        self.sweep_enabled = sweep_period != 0 || self.get_sweep_shift() != 0;

        if self.get_sweep_shift() != 0 && self.calculate_sweep_frequency().is_none() {
            self.active = false;
        }

        super::envelope::trigger(
            self.nr12,
            &mut self.envelope_volume,
            &mut self.envelope_timer,
        );
        self.initial_output_suppressed = true;
    }

    /// Returns the high/low state of the selected duty pattern at the current phase.
    fn get_duty_output(&self) -> bool {
        pulse::get_duty_output(self.nr11, self.duty_position)
    }

    /// Returns the channel's current digital output level.
    ///
    /// The output is zero when the channel or DAC is disabled, or while the
    /// initial output is suppressed.
    pub(super) fn get_output(&self) -> u8 {
        if !self.active || !self.is_dac_enabled() || self.initial_output_suppressed {
            return 0;
        }

        if self.get_duty_output() {
            self.envelope_volume
        } else {
            0
        }
    }

    /// Applies one envelope clock from the frame sequencer.
    ///
    /// Changes the current volume by one step in the configured direction,
    /// without allowing it to exceed the range 0–15.
    pub(super) fn clock_envelope(&mut self) {
        super::envelope::clock(
            self.nr12,
            self.active,
            &mut self.envelope_volume,
            &mut self.envelope_timer,
        );
    }

    pub(super) fn write_length_counter(&mut self, value: u8) {
        self.length_counter
            .load(u16::from(value & NR11_LENGTH_MASK));
    }

    #[cfg(test)]
    pub(super) fn get_length_counter_for_test(&self) -> u16 {
        self.length_counter.get_counter()
    }

    /// Advances the sweep timer by one frame sequencer clock.
    ///
    /// Returns `true` when the timer expires and must perform a sweep calculation.
    fn tick_sweep_timer(&mut self) -> bool {
        if !self.sweep_enabled {
            return false;
        }

        self.sweep_timer -= 1;

        if self.sweep_timer > 0 {
            return false;
        }

        let period = self.get_sweep_period();

        self.sweep_timer = if period == 0 {
            SWEEP_PERIOD_ZERO
        } else {
            period
        };

        true
    }

    /// Advances the channel's frequency timer by one T-cycle.
    ///
    /// When the timer expires, reloads it and advances the duty-cycle position.
    pub(super) fn tick(&mut self) {
        let frequency_period = self.get_frequency_period();

        pulse::tick(
            self.active,
            &mut self.frequency_timer,
            frequency_period,
            &mut self.duty_position,
            &mut self.initial_output_suppressed,
        );
    }
}

impl Default for Channel1 {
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

    /// Sets NR10..NR14 and triggers the channel with the DAC enabled.
    fn triggered(nr10: u8, nr11: u8, nr12: u8, frequency: u16) -> Channel1 {
        let mut channel = Channel1::new();
        channel.write(NR10_ADDRESS, nr10);
        channel.write(NR11_ADDRESS, nr11);
        channel.write(NR12_ADDRESS, nr12);
        channel.write(NR13_ADDRESS, frequency as u8);
        channel.write(
            NR14_ADDRESS,
            NR14_TRIGGER_MASK | ((frequency >> 8) as u8 & NR14_FREQUENCY_MASK),
        );
        channel
    }

    /// Advances one frequency period, enough to leave a duty-3 high step.
    fn tick_to_high_duty(channel: &mut Channel1) {
        let period = pulse::get_frequency_period(channel.get_frequency_for_test());
        for _ in 0..period {
            channel.tick();
        }
    }

    #[test]
    fn register_reads_apply_masks_and_unknown_address_reads_ff() {
        let mut channel = Channel1::new();
        channel.write(NR10_ADDRESS, 0b0101_0011);
        channel.write(NR11_ADDRESS, 0b1000_1010);
        channel.write(NR12_ADDRESS, 0b1100_0101);
        channel.write(NR13_ADDRESS, 0b0110_1010);
        channel.write(NR14_ADDRESS, 0b0100_0011);

        assert_eq!(channel.read(NR10_ADDRESS), 0b1101_0011);
        assert_eq!(channel.read(NR11_ADDRESS), 0b1011_1111);
        assert_eq!(channel.read(NR12_ADDRESS), 0b1100_0101);
        assert_eq!(channel.read(NR13_ADDRESS), 0xFF);
        assert_eq!(channel.read(NR14_ADDRESS), 0xFF);
        assert_eq!(channel.read(0xFF20), 0xFF);
    }

    #[test]
    fn trigger_requires_dac_and_disabling_dac_stops_output() {
        let mut channel = Channel1::new();
        assert!(!channel.is_active());
        assert_eq!(channel.get_output(), 0);

        channel.write(NR12_ADDRESS, 0x00);
        channel.write(NR14_ADDRESS, NR14_TRIGGER_MASK);
        assert!(!channel.is_active());

        channel.write(NR12_ADDRESS, DAC_ENABLED);
        channel.write(NR14_ADDRESS, NR14_TRIGGER_MASK);
        assert!(channel.is_active());
        assert_eq!(channel.get_output(), 0); // initial output suppressed

        channel.write(NR12_ADDRESS, 0x00);
        assert!(!channel.is_active());
        assert_eq!(channel.get_output(), 0);
    }

    #[test]
    fn output_follows_duty_step_and_envelope_volume() {
        let mut channel = triggered(0, DUTY_3, 0xA1, MAX_FREQUENCY); // volume 10, period 1, decreasing
        assert_eq!(channel.get_output(), 0);

        tick_to_high_duty(&mut channel);
        assert_eq!(channel.get_output(), 10);

        for _ in 0..7 {
            tick_to_high_duty(&mut channel); // back to position 0 (low duty step)
        }
        assert_eq!(channel.get_output(), 0);

        channel.clock_envelope(); // decreasing: 10 -> 9
        tick_to_high_duty(&mut channel);
        assert_eq!(channel.get_output(), 9);
    }

    #[test]
    fn envelope_clamps_in_both_directions_and_holds_on_period_zero() {
        let mut increasing = triggered(0, DUTY_3, 0xF9, MAX_FREQUENCY); // 15, period 1, +
        for _ in 0..20 {
            increasing.clock_envelope();
        }
        tick_to_high_duty(&mut increasing);
        assert_eq!(increasing.get_output(), 0x0F);

        let mut decreasing = triggered(0, DUTY_3, 0x02, MAX_FREQUENCY); // 0, period 2, -
        for _ in 0..20 {
            decreasing.clock_envelope();
        }
        tick_to_high_duty(&mut decreasing);
        assert_eq!(decreasing.get_output(), 0);

        let mut static_volume = triggered(0, DUTY_3, 0x58, MAX_FREQUENCY); // 5, period 0
        for _ in 0..16 {
            static_volume.clock_envelope();
        }
        tick_to_high_duty(&mut static_volume);
        assert_eq!(static_volume.get_output(), 5);
    }

    #[test]
    fn length_counter_disables_channel_only_when_length_enabled() {
        let mut with_length = triggered(0, 0xFF, DAC_ENABLED, 0); // length 63 -> 1 step
        with_length.write(NR14_ADDRESS, NR14_LENGTH_ENABLE_MASK);
        assert!(with_length.is_active());
        with_length.clock_length();
        assert!(!with_length.is_active());

        let mut without_length = triggered(0, 0xFF, DAC_ENABLED, 0);
        without_length.write(NR14_ADDRESS, 0); // length disabled
        without_length.clock_length();
        assert!(without_length.is_active());
    }

    #[test]
    fn extra_length_clock_on_length_enable_and_trigger() {
        let mut channel = Channel1::new();
        channel.write_with_extra_length_clock(NR11_ADDRESS, 0xFF, false); // 1 step left
        channel.write_with_extra_length_clock(NR14_ADDRESS, NR14_LENGTH_ENABLE_MASK, true);
        assert_eq!(channel.get_length_counter_for_test(), 0);
        assert!(!channel.is_active());

        // Triggering with a zero counter reloads to max, then takes the extra tick.
        channel.write_with_extra_length_clock(
            NR14_ADDRESS,
            NR14_TRIGGER_MASK | NR14_LENGTH_ENABLE_MASK,
            true,
        );
        assert!(channel.is_active());
        assert_eq!(
            channel.get_length_counter_for_test(),
            LENGTH_COUNTER_MAX - 1
        );
    }

    #[test]
    fn sweep_updates_frequency_only_when_timer_expires() {
        let mut channel = triggered(0x21, DUTY_3, DAC_ENABLED, 0x200); // period 2, +1 shift
        assert_eq!(channel.get_frequency_for_test(), 0x200);

        channel.clock_sweep();
        assert_eq!(channel.get_frequency_for_test(), 0x200);

        channel.clock_sweep();
        assert_eq!(channel.get_frequency_for_test(), 0x300);
        assert!(channel.is_active());
    }

    #[test]
    fn sweep_uses_shadow_frequency_not_later_nr13_nr14_writes() {
        let mut channel = triggered(0x11, DUTY_3, DAC_ENABLED, 0x200); // period 1, +1 shift
        channel.write(NR13_ADDRESS, 0x00);
        channel.write(NR14_ADDRESS, 0x00);

        channel.clock_sweep();
        assert_eq!(channel.get_frequency_for_test(), 0x300);
    }

    #[test]
    fn sweep_deactivates_on_overflow_during_clock_and_during_trigger() {
        let mut channel = triggered(0x11, DUTY_3, DAC_ENABLED, 0x500); // +1 shift
        assert!(channel.is_active());
        channel.clock_sweep(); // 0x500 -> 0x780, next step would overflow
        assert_eq!(channel.get_frequency_for_test(), 0x780);
        assert!(!channel.is_active());

        let overflow_on_trigger = triggered(0x11, DUTY_3, DAC_ENABLED, MAX_FREQUENCY);
        assert!(!overflow_on_trigger.is_active());
    }

    #[test]
    fn sweep_negate_quirk_disables_channel_when_direction_cleared() {
        let mut channel = triggered(0x0A, DUTY_3, DAC_ENABLED, 0x200); // negate, shift 2
        assert!(channel.is_active());

        channel.write(NR10_ADDRESS, 0x02); // increase, shift 2
        assert!(!channel.is_active());
    }

    #[test]
    fn sweep_shift_zero_and_period_zero_follow_quirks() {
        let mut shift_zero = triggered(0x10, DUTY_3, DAC_ENABLED, 0x200); // period 1, shift 0
        for _ in 0..3 {
            shift_zero.clock_sweep();
        }
        assert_eq!(shift_zero.get_frequency_for_test(), 0x200);
        assert!(shift_zero.is_active());

        let mut period_zero = triggered(0x01, DUTY_3, DAC_ENABLED, 0x200); // period 0 -> 8 clocks
        for _ in 0..16 {
            period_zero.clock_sweep();
        }
        assert_eq!(period_zero.get_frequency_for_test(), 0x200); // period 0 skips calculation
        assert_eq!(period_zero.sweep_timer, SWEEP_PERIOD_ZERO);
        assert!(period_zero.is_active());
    }

    #[test]
    fn zombie_mode_on_nr12_write_changes_output() {
        let mut channel = triggered(0, DUTY_3, 0xF0, MAX_FREQUENCY); // volume 15, period 0
        tick_to_high_duty(&mut channel);
        assert_eq!(channel.get_output(), 15);

        channel.write(NR12_ADDRESS, 0x18); // +1 (period 0, timer running), then invert -> 0
        assert_eq!(channel.get_output(), 0);
    }

    #[test]
    fn reset_clears_state_but_preserves_length_counter() {
        let mut channel = triggered(0x21, DUTY_3, DAC_ENABLED, 0x200);
        channel.write_length_counter(10);
        channel.clock_sweep();

        channel.reset();

        assert!(!channel.is_active());
        assert_eq!(
            channel.get_length_counter_for_test(),
            LENGTH_COUNTER_MAX - 10
        );
        assert_eq!(channel.read(NR10_ADDRESS), 0x80);
        assert_eq!(channel.read(NR11_ADDRESS), 0x3F);
        assert_eq!(channel.read(NR12_ADDRESS), 0x00);
        assert_eq!(channel.read(NR13_ADDRESS), 0xFF);
        assert_eq!(channel.read(NR14_ADDRESS), 0xBF);
    }

    #[test]
    fn length_counter_can_be_written_when_apu_is_disabled() {
        let mut apu = Apu::new();

        apu.write(0xFF26, 0x00); // NR52: APU off
        apu.write(NR11_ADDRESS, 10);

        assert_eq!(
            apu.channel1.get_length_counter_for_test(),
            LENGTH_COUNTER_MAX - 10
        );
        assert_eq!(apu.read(0xFF26), 0x70);
    }
}
