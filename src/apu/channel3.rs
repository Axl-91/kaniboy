//! APU channel 3 (programmable wave).
//!
//! Implements NR30-NR34 and wave RAM (`$FF30-$FF3F`) access. Wave RAM reads
//! while the channel is active expose the currently accessed sample window on
//! DMG; trigger timing also models the DMG retrigger/corruption behavior.

use crate::apu::length_counter::LengthCounter;
use crate::apu::pulse;

const NR30_ADDRESS: u16 = 0xFF1A;
pub(super) const NR31_ADDRESS: u16 = 0xFF1B;
const NR32_ADDRESS: u16 = 0xFF1C;
const NR33_ADDRESS: u16 = 0xFF1D;
const NR34_ADDRESS: u16 = 0xFF1E;

const WAVE_RAM_START: u16 = 0xFF30;
const WAVE_RAM_END: u16 = 0xFF3F;

const NR30_DAC_MASK: u8 = 0b1000_0000;
const NR31_LENGTH_MASK: u8 = 0xFF;

const NR34_TRIGGER_MASK: u8 = 0b1000_0000;
const NR34_LENGTH_ENABLE_MASK: u8 = 0b0100_0000;

const NR30_READ_MASK: u8 = 0b0111_1111;
const NR31_READ_VALUE: u8 = 0xFF;
const NR32_READ_MASK: u8 = 0b1001_1111;
const NR33_READ_VALUE: u8 = 0xFF;
const NR34_READ_MASK: u8 = 0b1011_1111;

const WAVE_RAM_SIZE: usize = 16;
const WAVE_SAMPLE_COUNT: u8 = 32;
const WAVE_SAMPLE_MASK: u8 = 0x0F;

const NR32_OUTPUT_LEVEL_MASK: u8 = 0b0110_0000;
const NR32_OUTPUT_LEVEL_SHIFT: u32 = 5;

const NR32_OUTPUT_LEVEL_MUTE: u8 = 0;
const NR32_OUTPUT_LEVEL_FULL: u8 = 1;
const NR32_OUTPUT_LEVEL_HALF: u8 = 2;
const NR32_OUTPUT_LEVEL_QUARTER: u8 = 3;

const FREQUENCY_TIMER_BASE: u16 = 2048;
const FREQUENCY_TIMER_MULTIPLIER: u16 = 2;

const CHANNEL3_LENGTH_COUNTER_MAX: u16 = 256;

const WAVE_RAM_ACCESS_WINDOW_T_CYCLES: u8 = 2;
const WAVE_RAM_ACCESS_BLOCKED_T_CYCLES: u8 = WAVE_RAM_ACCESS_WINDOW_T_CYCLES + 1;
const WAVE_RAM_TRIGGER_DELAY_T_CYCLES: u16 = 6;

const WAVE_RAM_RETRIGGER_LOOKAHEAD_T_CYCLES: u16 = 2;

pub(super) struct Channel3 {
    active: bool,

    nr30: u8,
    nr31: u8,
    nr32: u8,
    nr33: u8,
    nr34: u8,

    wave_ram: [u8; WAVE_RAM_SIZE],

    frequency_timer: u16,
    wave_position: u8,

    length_counter: LengthCounter,
    length_enabled: bool,

    t_cycles_since_wave_ram_read: u8,
}

impl Channel3 {
    pub(crate) fn new() -> Self {
        Self {
            active: false,

            nr30: 0,
            nr31: 0,
            nr32: 0,
            nr33: 0,
            nr34: 0,

            wave_ram: [0; WAVE_RAM_SIZE],

            frequency_timer: 0,
            wave_position: 0,

            length_counter: LengthCounter::new(CHANNEL3_LENGTH_COUNTER_MAX),
            length_enabled: false,

            t_cycles_since_wave_ram_read: WAVE_RAM_ACCESS_BLOCKED_T_CYCLES,
        }
    }

    pub(super) fn reset(&mut self) {
        let length = self.length_counter.get_counter();
        let wave_ram = self.wave_ram;

        *self = Self::new();
        self.nr30 = 0x00;
        self.nr31 = 0x00;
        self.nr32 = 0x00;
        self.nr33 = 0x00;
        self.nr34 = 0x00;

        self.length_counter.set_counter(length);
        self.wave_ram = wave_ram;
    }

    fn can_access_wave_ram(&self) -> bool {
        self.t_cycles_since_wave_ram_read < WAVE_RAM_ACCESS_WINDOW_T_CYCLES
    }

    pub(crate) fn read(&self, address: u16) -> u8 {
        match address {
            NR30_ADDRESS => self.nr30 | NR30_READ_MASK,
            NR31_ADDRESS => NR31_READ_VALUE,
            NR32_ADDRESS => self.nr32 | NR32_READ_MASK,
            NR33_ADDRESS => NR33_READ_VALUE,
            NR34_ADDRESS => self.nr34 | NR34_READ_MASK,
            WAVE_RAM_START..=WAVE_RAM_END => {
                if !self.active {
                    let index = usize::from(address - WAVE_RAM_START);
                    self.wave_ram[index]
                } else if self.can_access_wave_ram() {
                    let index = usize::from(self.wave_position / 2);
                    self.wave_ram[index]
                } else {
                    0xFF
                }
            }
            _ => 0xFF,
        }
    }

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
            NR30_ADDRESS => {
                self.nr30 = value;

                if !self.is_dac_enabled() {
                    self.active = false;
                }
            }
            NR31_ADDRESS => {
                self.nr31 = value;
                self.length_counter
                    .load(u16::from(value & NR31_LENGTH_MASK));
            }
            NR32_ADDRESS => self.nr32 = value,
            NR33_ADDRESS => self.nr33 = value,
            NR34_ADDRESS => {
                let was_length_enabled = self.length_enabled;

                self.nr34 = value & !NR34_TRIGGER_MASK;
                self.length_enabled = value & NR34_LENGTH_ENABLE_MASK != 0;

                if !was_length_enabled
                    && self.length_enabled
                    && extra_length_clock
                    && self.length_counter.tick()
                {
                    self.active = false;
                }

                if value & NR34_TRIGGER_MASK != 0 {
                    self.trigger(extra_length_clock);
                }
            }
            WAVE_RAM_START..=WAVE_RAM_END => {
                if !self.active {
                    let index = usize::from(address - WAVE_RAM_START);
                    self.wave_ram[index] = value;
                } else if self.can_access_wave_ram() {
                    let index = usize::from(self.wave_position / 2);
                    self.wave_ram[index] = value;
                }
            }
            _ => {}
        }
    }

    fn is_dac_enabled(&self) -> bool {
        self.nr30 & NR30_DAC_MASK != 0
    }

    fn get_frequency(&self) -> u16 {
        pulse::get_frequency(self.nr33, self.nr34)
    }

    fn get_frequency_period(&self) -> u16 {
        (FREQUENCY_TIMER_BASE - self.get_frequency()) * FREQUENCY_TIMER_MULTIPLIER
    }

    fn get_wave_sample(&self) -> u8 {
        let byte_index = usize::from(self.wave_position / 2);
        let sample_byte = self.wave_ram[byte_index];

        let sample = if self.wave_position.is_multiple_of(2) {
            sample_byte >> 4
        } else {
            sample_byte & WAVE_SAMPLE_MASK
        };

        sample & WAVE_SAMPLE_MASK
    }

    pub(crate) fn get_output(&self) -> u8 {
        if !self.active {
            return 0;
        }

        let output_level = (self.nr32 & NR32_OUTPUT_LEVEL_MASK) >> NR32_OUTPUT_LEVEL_SHIFT;

        match output_level {
            NR32_OUTPUT_LEVEL_MUTE => 0,
            NR32_OUTPUT_LEVEL_FULL => self.get_wave_sample(),
            NR32_OUTPUT_LEVEL_HALF => self.get_wave_sample() >> 1,
            NR32_OUTPUT_LEVEL_QUARTER => self.get_wave_sample() >> 2,
            _ => unreachable!("NR32 output level is a two-bit value"),
        }
    }

    pub(crate) fn clock_length(&mut self) {
        if !self.length_enabled {
            return;
        }

        if self.length_counter.tick() {
            self.active = false;
        }
    }

    fn corrupt_wave_ram_on_retrigger(&mut self) {
        // The retrigger lands right before the next read, so the byte being
        // fetched belongs to the next sample (wave_position has not advanced yet).
        let next_position = (self.wave_position + 1) % WAVE_SAMPLE_COUNT;
        let current_byte = usize::from(next_position / 2);

        if current_byte < 4 {
            self.wave_ram[0] = self.wave_ram[current_byte];
            return;
        }

        let aligned_byte = current_byte & !0b11;

        let corrupted_bytes = [
            self.wave_ram[aligned_byte],
            self.wave_ram[aligned_byte + 1],
            self.wave_ram[aligned_byte + 2],
            self.wave_ram[aligned_byte + 3],
        ];

        self.wave_ram[..corrupted_bytes.len()].copy_from_slice(&corrupted_bytes);
    }

    fn trigger(&mut self, extra_length_clock: bool) {
        let was_active = self.active;

        if was_active
            && self.is_dac_enabled()
            && self.frequency_timer <= WAVE_RAM_RETRIGGER_LOOKAHEAD_T_CYCLES
        {
            self.corrupt_wave_ram_on_retrigger();
        }

        self.active = self.is_dac_enabled();

        if self.length_counter.is_zero() {
            self.length_counter.reload();

            if self.length_enabled && extra_length_clock && self.length_counter.tick() {
                self.active = false;
            }
        }

        self.frequency_timer = self.get_frequency_period() + WAVE_RAM_TRIGGER_DELAY_T_CYCLES;
        self.wave_position = 0;
        self.t_cycles_since_wave_ram_read = WAVE_RAM_ACCESS_BLOCKED_T_CYCLES;
    }

    pub(crate) fn is_active(&self) -> bool {
        self.active
    }

    /// Advances the channel by one T-cycle.
    pub(crate) fn tick(&mut self) {
        if !self.active {
            return;
        }

        self.frequency_timer -= 1;

        if self.frequency_timer == 0 {
            self.frequency_timer = self.get_frequency_period();
            self.wave_position = (self.wave_position + 1) % WAVE_SAMPLE_COUNT;
            self.t_cycles_since_wave_ram_read = 0;
        } else {
            self.t_cycles_since_wave_ram_read = self.t_cycles_since_wave_ram_read.saturating_add(1);
        }
    }

    pub(super) fn write_length_counter(&mut self, value: u8) {
        self.length_counter.load(u16::from(value));
    }

    #[cfg(test)]
    pub(super) fn get_length_counter_for_test(&self) -> u16 {
        self.length_counter.get_counter()
    }
}

impl Default for Channel3 {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use crate::apu::Apu;

    use super::*;

    const DAC_ENABLED: u8 = NR30_DAC_MASK;
    const MAX_FREQUENCY: u16 = 0x07FF;

    fn wave_pattern() -> [u8; WAVE_RAM_SIZE] {
        core::array::from_fn(|i| ((i as u8) << 4) | (0x0F - i as u8))
    }

    fn load_wave_ram(channel: &mut Channel3, wave: [u8; WAVE_RAM_SIZE]) {
        for (offset, byte) in wave.into_iter().enumerate() {
            channel.write(WAVE_RAM_START + offset as u16, byte);
        }
    }

    fn triggered(frequency: u16) -> Channel3 {
        let mut channel = Channel3::new();
        channel.write(NR30_ADDRESS, DAC_ENABLED);
        channel.write(NR33_ADDRESS, frequency as u8);
        channel.write(
            NR34_ADDRESS,
            NR34_TRIGGER_MASK | ((frequency >> 8) as u8 & 0b0000_0111),
        );
        channel
    }

    fn read_wave_ram(channel: &Channel3) -> [u8; WAVE_RAM_SIZE] {
        core::array::from_fn(|i| channel.read(WAVE_RAM_START + i as u16))
    }

    #[test]
    fn register_reads_apply_masks_and_unknown_address_reads_ff() {
        let mut channel = Channel3::new();
        channel.write(NR30_ADDRESS, 0x00);
        channel.write(NR31_ADDRESS, 0x20);
        channel.write(NR32_ADDRESS, 0b0100_0000); // output level 2
        channel.write(NR33_ADDRESS, 0x34);
        channel.write(NR34_ADDRESS, 0x03);

        assert_eq!(channel.read(NR30_ADDRESS), 0x7F);
        assert_eq!(channel.read(NR31_ADDRESS), 0xFF);
        assert_eq!(channel.read(NR32_ADDRESS), 0xDF);
        assert_eq!(channel.read(NR33_ADDRESS), 0xFF);
        assert_eq!(channel.read(NR34_ADDRESS), 0xBF);
        assert_eq!(channel.read(0xFF20), 0xFF);
    }

    #[test]
    fn trigger_requires_dac_and_disabling_dac_stops_output() {
        let mut channel = Channel3::new();
        assert!(!channel.is_active());
        assert_eq!(channel.get_output(), 0);

        channel.write(NR34_ADDRESS, NR34_TRIGGER_MASK);
        assert!(!channel.is_active());

        channel.write(NR30_ADDRESS, DAC_ENABLED);
        channel.write(NR34_ADDRESS, NR34_TRIGGER_MASK);
        assert!(channel.is_active());

        channel.write(NR30_ADDRESS, 0);
        assert!(!channel.is_active());
        assert_eq!(channel.get_output(), 0);
    }

    #[test]
    fn wave_ram_is_directly_accessible_while_inactive() {
        let wave = wave_pattern();
        let mut channel = Channel3::new();

        load_wave_ram(&mut channel, wave);
        assert_eq!(read_wave_ram(&channel), wave);
    }

    #[test]
    fn active_wave_ram_access_is_windowed_and_mirrored() {
        let wave = wave_pattern();
        let mut channel = Channel3::new();
        load_wave_ram(&mut channel, wave);

        // Frequency 0x700 -> period 512, plus 6-cycle trigger delay.
        channel.write(NR30_ADDRESS, DAC_ENABLED);
        channel.write(NR33_ADDRESS, 0x00);
        channel.write(NR34_ADDRESS, NR34_TRIGGER_MASK | 0x07);
        assert_eq!(channel.read(WAVE_RAM_START), 0xFF); // blocked right after trigger

        for _ in 0..518 {
            channel.tick(); // timer expires, wave position becomes 1
        }
        assert_eq!(channel.read(WAVE_RAM_END), wave[0]); // mirrors current byte
        channel.write(WAVE_RAM_END, 0x5A); // writes the mirrored byte
        channel.tick();
        assert_eq!(channel.read(WAVE_RAM_START), 0x5A);
        channel.tick(); // access window closes
        assert_eq!(channel.read(WAVE_RAM_START), 0xFF);
        channel.write(WAVE_RAM_START, 0x99); // ignored

        channel.write(NR30_ADDRESS, 0); // disable DAC to read wave RAM directly
        assert_eq!(channel.read(WAVE_RAM_START), 0x5A);
        assert_eq!(channel.read(WAVE_RAM_END), wave[WAVE_RAM_SIZE - 1]);
    }

    #[test]
    fn output_scales_wave_nibbles_by_output_level() {
        let mut wave = [0; WAVE_RAM_SIZE];
        wave[0] = 0xAB;
        wave[1] = 0xCD;
        wave[2] = 0xEF;
        let mut channel = Channel3::new();
        load_wave_ram(&mut channel, wave);
        channel.write(NR30_ADDRESS, DAC_ENABLED);
        channel.write(
            NR32_ADDRESS,
            NR32_OUTPUT_LEVEL_FULL << NR32_OUTPUT_LEVEL_SHIFT,
        );
        channel.write(NR33_ADDRESS, 0xFF);
        channel.write(NR34_ADDRESS, NR34_TRIGGER_MASK | 0x07);
        assert_eq!(channel.get_output(), 0x0A); // high nibble of byte 0

        for (level, expected) in [
            (NR32_OUTPUT_LEVEL_FULL, 0x0A),
            (NR32_OUTPUT_LEVEL_HALF, 0x05),
            (NR32_OUTPUT_LEVEL_QUARTER, 0x02),
            (NR32_OUTPUT_LEVEL_MUTE, 0x00),
        ] {
            channel.write(NR32_ADDRESS, level << NR32_OUTPUT_LEVEL_SHIFT);
            assert_eq!(channel.get_output(), expected, "level {level}");
        }

        // Restore full volume and step through low/high nibbles: 8 ticks for
        // the first step (6-cycle delay + 2), then 2 ticks per step.
        channel.write(
            NR32_ADDRESS,
            NR32_OUTPUT_LEVEL_FULL << NR32_OUTPUT_LEVEL_SHIFT,
        );
        let mut samples = Vec::new();
        for _ in 0..8 {
            channel.tick();
        }
        samples.push(channel.get_output());
        for _ in 0..3 {
            for _ in 0..2 {
                channel.tick();
            }
            samples.push(channel.get_output());
        }
        assert_eq!(samples, [0x0B, 0x0C, 0x0D, 0x0E]);
    }

    #[test]
    fn frequency_period_bounds_determine_wave_step_rate() {
        let mut slow = triggered(0); // period 4096 + 6 delay
        for _ in 0..4101 {
            slow.tick();
        }
        assert_eq!(slow.wave_position, 0);
        slow.tick();
        assert_eq!(slow.wave_position, 1);

        let mut fast = triggered(MAX_FREQUENCY); // period 2 + 6 delay
        for _ in 0..7 {
            fast.tick();
        }
        assert_eq!(fast.wave_position, 0);
        fast.tick();
        assert_eq!(fast.wave_position, 1);
        for _ in 0..2 {
            fast.tick();
        }
        assert_eq!(fast.wave_position, 2);
        for _ in 0..64 {
            fast.tick(); // 32 steps: wraps back to position 2
        }
        assert_eq!(fast.wave_position, 2);
    }

    #[test]
    fn length_counter_disables_channel_only_when_length_enabled() {
        let mut with_length = triggered(0);
        with_length.write(NR31_ADDRESS, 0xFF); // 1 step left
        with_length.write(NR34_ADDRESS, NR34_TRIGGER_MASK | NR34_LENGTH_ENABLE_MASK);
        assert!(with_length.is_active());
        with_length.clock_length();
        assert!(!with_length.is_active());

        let mut without_length = triggered(0);
        without_length.write(NR31_ADDRESS, 0xFF);
        without_length.write(NR34_ADDRESS, NR34_TRIGGER_MASK);
        without_length.clock_length();
        assert!(without_length.is_active());
    }

    #[test]
    fn extra_length_clock_on_length_enable_and_trigger() {
        let mut channel = Channel3::new();
        channel.write_with_extra_length_clock(NR31_ADDRESS, 0xFF, false); // 1 step left
        channel.write_with_extra_length_clock(NR34_ADDRESS, NR34_LENGTH_ENABLE_MASK, true);
        assert_eq!(channel.get_length_counter_for_test(), 0);
        assert!(!channel.is_active());

        channel.write(NR30_ADDRESS, DAC_ENABLED);
        channel.write_with_extra_length_clock(
            NR34_ADDRESS,
            NR34_TRIGGER_MASK | NR34_LENGTH_ENABLE_MASK,
            true,
        );
        assert!(channel.is_active());
        assert_eq!(
            channel.get_length_counter_for_test(),
            CHANNEL3_LENGTH_COUNTER_MAX - 1
        );
    }

    #[test]
    fn retrigger_corrupts_wave_ram_when_fetch_is_imminent() {
        let wave = wave_pattern();

        // Without ticking the timer is far above the lookahead window.
        let mut no_corruption = Channel3::new();
        load_wave_ram(&mut no_corruption, wave);
        no_corruption.write(NR30_ADDRESS, DAC_ENABLED);
        no_corruption.write(NR33_ADDRESS, 0x00);
        no_corruption.write(NR34_ADDRESS, NR34_TRIGGER_MASK | 0x07);
        no_corruption.write(NR34_ADDRESS, NR34_TRIGGER_MASK | 0x07);
        no_corruption.write(NR30_ADDRESS, 0);
        assert_eq!(read_wave_ram(&no_corruption), wave);

        // At wave position 5 the next fetch is byte 3 (< 4): copies byte 3 to 0.
        // At position 9 the next fetch is byte 5 (>= 4): copies bytes 4..=7 to 0..=3.
        let mut wave = wave;
        wave[4] = 0x44;
        wave[5] = 0x55;
        wave[6] = 0x66;
        wave[7] = 0x77;
        for (target_steps, expected_wave) in [
            (5u16, {
                let mut expected = wave;
                expected[0] = wave[3];
                expected
            }),
            (9u16, {
                let mut expected = wave;
                expected[..4].copy_from_slice(&wave[4..8]);
                expected
            }),
        ] {
            let mut channel = Channel3::new();
            load_wave_ram(&mut channel, wave);
            channel.write(NR30_ADDRESS, DAC_ENABLED);
            channel.write(NR33_ADDRESS, 0x00);
            channel.write(NR34_ADDRESS, NR34_TRIGGER_MASK | 0x07);

            // Trigger delay 6 + initial 512 period, then 512 ticks per step.
            for _ in 0..518 + (target_steps - 1) * 512 + 510 {
                channel.tick();
            }
            assert_eq!(u16::from(channel.wave_position), target_steps);

            channel.write(NR34_ADDRESS, NR34_TRIGGER_MASK | 0x07);
            channel.write(NR30_ADDRESS, 0); // inactive for direct wave RAM reads

            assert_eq!(
                read_wave_ram(&channel),
                expected_wave,
                "steps {target_steps}"
            );
        }
    }

    #[test]
    fn reset_clears_state_but_preserves_length_counter_and_wave_ram() {
        let wave = wave_pattern();
        let mut channel = Channel3::new();
        load_wave_ram(&mut channel, wave);
        channel.write(NR31_ADDRESS, 100);
        channel.write(NR30_ADDRESS, DAC_ENABLED);
        channel.write(NR34_ADDRESS, NR34_TRIGGER_MASK | 0x07);
        assert!(channel.is_active());

        channel.reset();

        assert!(!channel.is_active());
        assert_eq!(
            channel.get_length_counter_for_test(),
            CHANNEL3_LENGTH_COUNTER_MAX - 100
        );
        assert_eq!(channel.read(NR30_ADDRESS), 0x7F);
        assert_eq!(channel.read(NR31_ADDRESS), 0xFF);
        assert_eq!(channel.read(NR32_ADDRESS), 0x9F);
        assert_eq!(channel.read(NR33_ADDRESS), 0xFF);
        assert_eq!(channel.read(NR34_ADDRESS), 0xBF);
        assert_eq!(read_wave_ram(&channel), wave);
    }

    #[test]
    fn length_counter_can_be_written_when_apu_is_disabled() {
        let mut apu = Apu::new();

        apu.write(0xFF26, 0x00); // NR52: APU off
        apu.write(NR31_ADDRESS, 100);

        assert_eq!(
            apu.channel3.get_length_counter_for_test(),
            CHANNEL3_LENGTH_COUNTER_MAX - 100
        );
        assert_eq!(apu.read(0xFF26), 0x70);
    }
}
