//! Game Boy DMG Audio Processing Unit (APU).
//!
//! The APU owns the four sound channels (CH1 pulse+sweep, CH2 pulse, CH3 wave,
//! CH4 noise), the frame sequencer, and the NR50/NR51 mixer registers. It is
//! ticked once per T-cycle by the memory bus.
//!
//! Timing/quirks modeled here:
//! - The frame sequencer advances every 8192 T-cycles and clocks length,
//!   envelope, and sweep units on the DMG step pattern.
//! - NR52 powers the APU on/off; disabling clears channel registers and
//!   NR50/NR51 but preserves wave RAM, while re-enabling resets the sequencer
//!   phase as on DMG power-on.
//! - While powered off, only length-counter writes (NRx1/NR41) are accepted.
//! - Samples are downsampled to 44.1 kHz stereo `f32` pairs and buffered for
//!   the frontend.

mod channel1;
mod channel2;
mod channel3;
mod channel4;
mod envelope;
mod frame_sequencer;
mod length_counter;
mod pulse;

use channel1::Channel1;
use frame_sequencer::FrameSequencer;

use crate::apu::{
    channel1::NR11_ADDRESS,
    channel2::{Channel2, NR21_ADDRESS},
    channel3::{Channel3, NR31_ADDRESS},
    channel4::{Channel4, NR41_ADDRESS},
};

const NR52_ADDRESS: u16 = 0xFF26;
const NR50_ADDRESS: u16 = 0xFF24;
const NR51_ADDRESS: u16 = 0xFF25;

const NR52_UNUSED_BITS: u8 = 0b0111_0000;
const APU_ENABLE_MASK: u8 = 0b1000_0000;

const CHANNEL1_REGISTERS_START: u16 = 0xFF10;
const CHANNEL1_REGISTERS_END: u16 = 0xFF14;

const CHANNEL2_REGISTERS_START: u16 = 0xFF16;
const CHANNEL2_REGISTERS_END: u16 = 0xFF19;

const CHANNEL3_REGISTERS_START: u16 = 0xFF1A;
const CHANNEL3_REGISTERS_END: u16 = 0xFF1E;

const CHANNEL4_REGISTERS_START: u16 = 0xFF20;
const CHANNEL4_REGISTERS_END: u16 = 0xFF23;

const WAVE_RAM_START: u16 = 0xFF30;
const WAVE_RAM_END: u16 = 0xFF3F;

const SWEEP_STEP_1: u8 = 2;
const SWEEP_STEP_2: u8 = 6;
const ENVELOPE_STEP: u8 = 7;

const NR51_RIGHT_SHIFT: u8 = 0;
const NR51_LEFT_SHIFT: u8 = 4;

const NR50_VOLUME_MASK: u8 = 0b0000_0111;
const NR50_LEFT_VOLUME_SHIFT: u32 = 4;

const APU_CLOCK_HZ: u32 = 4_194_304;
const AUDIO_SAMPLE_RATE: u32 = 44_100;

/// Game Boy Audio Processing Unit.
pub struct Apu {
    enabled: bool,

    nr50: u8,
    nr51: u8,

    frame_sequencer: FrameSequencer,
    channel1: Channel1,
    channel2: Channel2,
    channel3: Channel3,
    channel4: Channel4,

    sample_cycles: u32,
    sample_buffer: Vec<(f32, f32)>,
}

impl Apu {
    /// State at power-on: the APU is off with every register cleared.
    /// A boot ROM (or software) switches it on through NR52.
    pub(crate) fn power_on() -> Self {
        Self {
            enabled: false,

            nr50: 0x00,
            nr51: 0x00,

            frame_sequencer: FrameSequencer::new(),
            channel1: Channel1::new(),
            channel2: Channel2::new(),
            channel3: Channel3::new(),
            channel4: Channel4::new(),

            sample_cycles: 0,
            sample_buffer: Vec::new(),
        }
    }

    /// State after the DMG boot ROM hands control to the cartridge.
    /// Used when the boot ROM is skipped.
    pub(crate) fn post_boot() -> Self {
        Self {
            enabled: true,

            nr50: 0x77,
            nr51: 0xF3,

            ..Self::power_on()
        }
    }

    pub(crate) fn new() -> Self {
        Self::post_boot()
    }

    pub(crate) fn read(&self, address: u16) -> u8 {
        match address {
            CHANNEL1_REGISTERS_START..=CHANNEL1_REGISTERS_END => self.channel1.read(address),
            CHANNEL2_REGISTERS_START..=CHANNEL2_REGISTERS_END => self.channel2.read(address),
            CHANNEL3_REGISTERS_START..=CHANNEL3_REGISTERS_END => self.channel3.read(address),
            CHANNEL4_REGISTERS_START..=CHANNEL4_REGISTERS_END => self.channel4.read(address),
            NR50_ADDRESS if self.enabled => self.nr50,
            NR51_ADDRESS if self.enabled => self.nr51,
            NR50_ADDRESS | NR51_ADDRESS => 0,
            NR52_ADDRESS => {
                let enabled = if self.enabled { APU_ENABLE_MASK } else { 0 };

                enabled | NR52_UNUSED_BITS | self.get_channel_status()
            }
            WAVE_RAM_START..=WAVE_RAM_END => self.channel3.read(address),
            _ => 0xFF,
        }
    }

    pub(crate) fn write(&mut self, address: u16, value: u8) {
        match address {
            CHANNEL1_REGISTERS_START..=CHANNEL1_REGISTERS_END if self.enabled => {
                let extra_length_clock = self.frame_sequencer.next_step_skips_length_clock();

                self.channel1
                    .write_with_extra_length_clock(address, value, extra_length_clock);
            }
            CHANNEL1_REGISTERS_START..=CHANNEL1_REGISTERS_END
                if !self.enabled && address == NR11_ADDRESS =>
            {
                self.channel1.write_length_counter(value);
            }
            CHANNEL2_REGISTERS_START..=CHANNEL2_REGISTERS_END if self.enabled => {
                let extra_length_clock = self.frame_sequencer.next_step_skips_length_clock();
                self.channel2
                    .write_with_extra_length_clock(address, value, extra_length_clock);
            }
            CHANNEL2_REGISTERS_START..=CHANNEL2_REGISTERS_END
                if !self.enabled && address == NR21_ADDRESS =>
            {
                self.channel2.write_length_counter(value);
            }
            CHANNEL3_REGISTERS_START..=CHANNEL3_REGISTERS_END if self.enabled => {
                let extra_length_clock = self.frame_sequencer.next_step_skips_length_clock();

                self.channel3
                    .write_with_extra_length_clock(address, value, extra_length_clock);
            }
            CHANNEL3_REGISTERS_START..=CHANNEL3_REGISTERS_END
                if !self.enabled && address == NR31_ADDRESS =>
            {
                self.channel3.write_length_counter(value);
            }
            CHANNEL4_REGISTERS_START..=CHANNEL4_REGISTERS_END if self.enabled => {
                let extra_length_clock = self.frame_sequencer.next_step_skips_length_clock();

                self.channel4
                    .write_with_extra_length_clock(address, value, extra_length_clock);
            }
            CHANNEL4_REGISTERS_START..=CHANNEL4_REGISTERS_END
                if !self.enabled && address == NR41_ADDRESS =>
            {
                self.channel4.write_length_counter(value);
            }
            WAVE_RAM_START..=WAVE_RAM_END if self.enabled => {
                self.channel3.write(address, value);
            }
            NR50_ADDRESS if self.enabled => self.nr50 = value,
            NR51_ADDRESS if self.enabled => self.nr51 = value,
            NR52_ADDRESS => {
                let should_enable = value & APU_ENABLE_MASK != 0;

                if self.enabled && !should_enable {
                    self.channel1.reset();
                    self.channel2.reset();
                    self.channel3.reset();
                    self.channel4.reset();

                    self.nr50 = 0x00;
                    self.nr51 = 0x00;
                }

                if !self.enabled && should_enable {
                    self.frame_sequencer.power_on();
                }

                self.enabled = should_enable;
            }
            _ => {}
        }
    }

    fn get_channel_status(&self) -> u8 {
        u8::from(self.channel1.is_active())
            | (u8::from(self.channel2.is_active()) << 1)
            | (u8::from(self.channel3.is_active()) << 2)
            | (u8::from(self.channel4.is_active()) << 3)
    }

    /// Advances the APU by one T-cycle.
    pub(crate) fn tick(&mut self) {
        // Always runs: its phase follows the system divider, not the APU power.
        let frame_step_elapsed = self.frame_sequencer.tick();

        if self.enabled {
            self.channel1.tick();
            self.channel2.tick();
            self.channel3.tick();
            self.channel4.tick();

            if frame_step_elapsed {
                let step = self.frame_sequencer.get_step();

                if step.is_multiple_of(2) {
                    self.channel1.clock_length();
                    self.channel2.clock_length();
                    self.channel3.clock_length();
                    self.channel4.clock_length();
                }

                if step == SWEEP_STEP_1 || step == SWEEP_STEP_2 {
                    self.channel1.clock_sweep();
                }

                if step == ENVELOPE_STEP {
                    self.channel1.clock_envelope();
                    self.channel2.clock_envelope();
                    self.channel4.clock_envelope();
                }
            }
        }

        self.sample_cycles += AUDIO_SAMPLE_RATE;

        if self.sample_cycles >= APU_CLOCK_HZ {
            self.sample_cycles -= APU_CLOCK_HZ;

            let (left, right) = if self.enabled {
                self.get_mixed_output()
            } else {
                (0, 0)
            };

            self.sample_buffer
                .push((left as f32 / 960.0, right as f32 / 960.0));
        }
    }

    /// Returns the generated audio samples and clears the internal buffer.
    pub(crate) fn take_samples(&mut self) -> Vec<(f32, f32)> {
        std::mem::take(&mut self.sample_buffer)
    }

    fn get_channel_outputs(&self) -> [u8; 4] {
        [
            self.channel1.get_output(),
            self.channel2.get_output(),
            self.channel3.get_output(),
            self.channel4.get_output(),
        ]
    }

    fn get_mixed_output(&self) -> (u16, u16) {
        let outputs = self.get_channel_outputs();
        let mut left = 0_u16;
        let mut right = 0_u16;

        for (channel, output) in outputs.into_iter().enumerate() {
            let mask = 1 << channel;

            if self.nr51 & (mask << NR51_LEFT_SHIFT) != 0 {
                left += u16::from(output);
            }

            if self.nr51 & (mask << NR51_RIGHT_SHIFT) != 0 {
                right += u16::from(output);
            }
        }

        let left_volume = u16::from((self.nr50 >> NR50_LEFT_VOLUME_SHIFT) & NR50_VOLUME_MASK);
        let right_volume = u16::from(self.nr50 & NR50_VOLUME_MASK);

        (left * (left_volume + 1), right * (right_volume + 1))
    }
}

impl Default for Apu {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use crate::apu::length_counter::LENGTH_COUNTER_MAX;

    use super::*;

    const NR10_ADDRESS: u16 = 0xFF10;
    const NR11_ADDRESS: u16 = 0xFF11;
    const NR12_ADDRESS: u16 = 0xFF12;
    const NR13_ADDRESS: u16 = 0xFF13;
    const NR14_ADDRESS: u16 = 0xFF14;
    const NR21_ADDRESS: u16 = 0xFF16;
    const NR22_ADDRESS: u16 = 0xFF17;
    const NR23_ADDRESS: u16 = 0xFF18;
    const NR24_ADDRESS: u16 = 0xFF19;
    const NR30_ADDRESS: u16 = 0xFF1A;
    const NR31_ADDRESS: u16 = 0xFF1B;
    const NR32_ADDRESS: u16 = 0xFF1C;
    const NR34_ADDRESS: u16 = 0xFF1E;
    const NR41_ADDRESS: u16 = 0xFF20;
    const NR42_ADDRESS: u16 = 0xFF21;
    const NR44_ADDRESS: u16 = 0xFF23;

    const DAC_ENABLED: u8 = 0xF0; // volume 15, decreasing, period 0
    const TRIGGER: u8 = 0x80;
    const LENGTH_ENABLE: u8 = 0x40;
    const DUTY_3: u8 = 0b1100_0000;
    const MAX_FREQUENCY_HIGH: u8 = 0x07;
    const WAVE_OUTPUT_LEVEL_FULL: u8 = 1 << 5;
    const WAVE_RAM_FULL_SAMPLE: u8 = 0xFF;

    const FRAME_SEQUENCER_PERIOD: u32 = 8192;
    const APU_DISABLED_STATUS: u8 = NR52_UNUSED_BITS;
    const APU_ENABLED_STATUS: u8 = APU_ENABLE_MASK | NR52_UNUSED_BITS;
    const ACTIVE_CHANNELS_MASK: u8 = 0b0000_1111;
    const MAX_CHANNEL_OUTPUT: u16 = 0x0F; // every setup helper leaves its channel at 15

    fn setup_channel1(apu: &mut Apu) {
        apu.write(NR11_ADDRESS, DUTY_3);
        apu.write(NR12_ADDRESS, DAC_ENABLED);
        apu.write(NR13_ADDRESS, 0xFF);
        apu.write(NR14_ADDRESS, TRIGGER | MAX_FREQUENCY_HIGH);

        // Max frequency -> period 4: four T-cycles reach duty step 1 (high).
        for _ in 0..4 {
            apu.tick();
        }
    }

    fn setup_channel2(apu: &mut Apu) {
        apu.write(NR21_ADDRESS, DUTY_3);
        apu.write(NR22_ADDRESS, DAC_ENABLED);
        apu.write(NR23_ADDRESS, 0xFF);
        apu.write(NR24_ADDRESS, TRIGGER | MAX_FREQUENCY_HIGH);

        for _ in 0..4 {
            apu.tick();
        }
    }

    fn setup_channel3(apu: &mut Apu) {
        apu.write(NR30_ADDRESS, 0x80);
        apu.write(NR32_ADDRESS, WAVE_OUTPUT_LEVEL_FULL);
        apu.write(WAVE_RAM_START, WAVE_RAM_FULL_SAMPLE);
        apu.write(NR34_ADDRESS, TRIGGER);
    }

    fn setup_channel4(apu: &mut Apu) {
        apu.write(NR42_ADDRESS, DAC_ENABLED);
        apu.write(NR44_ADDRESS, TRIGGER);

        // Force the LFSR output bit clear so get_output() exposes the volume.
        apu.channel4.lfsr &= !1;
    }

    fn apu_with_all_channels_active() -> Apu {
        let mut apu = Apu::new();
        setup_channel1(&mut apu);
        setup_channel2(&mut apu);
        setup_channel3(&mut apu);
        setup_channel4(&mut apu);
        apu
    }

    #[test]
    fn power_on_and_post_boot_constructors_set_expected_state() {
        let power_on = Apu::power_on();
        assert_eq!(power_on.read(NR52_ADDRESS), APU_DISABLED_STATUS);
        assert_eq!(power_on.read(NR50_ADDRESS), 0x00);
        assert_eq!(power_on.read(NR51_ADDRESS), 0x00);

        for apu in [Apu::post_boot(), Apu::new(), Apu::default()] {
            assert_eq!(apu.read(NR52_ADDRESS), APU_ENABLED_STATUS);
            assert_eq!(apu.read(NR50_ADDRESS), 0x77);
            assert_eq!(apu.read(NR51_ADDRESS), 0xF3);
        }
    }

    #[test]
    fn nr52_reflects_power_and_active_channels() {
        let mut apu = Apu::new();
        assert_eq!(apu.read(NR52_ADDRESS), APU_ENABLED_STATUS);

        apu.write(NR52_ADDRESS, 0x00);
        assert_eq!(apu.read(NR52_ADDRESS), APU_DISABLED_STATUS);

        // Writing the read-only channel status bits must not alter them.
        apu.write(NR52_ADDRESS, 0x8F);
        assert_eq!(apu.read(NR52_ADDRESS), APU_ENABLED_STATUS);

        let setups: [(fn(&mut Apu), u8); 4] = [
            (setup_channel1, 0b0001),
            (setup_channel2, 0b0010),
            (setup_channel3, 0b0100),
            (setup_channel4, 0b1000),
        ];
        for (setup, expected_bit) in setups {
            let mut apu = Apu::new();
            setup(&mut apu);
            assert_eq!(apu.read(NR52_ADDRESS) & ACTIVE_CHANNELS_MASK, expected_bit);
        }
    }

    #[test]
    fn unmapped_apu_addresses_read_ff_and_ignore_writes() {
        let mut apu = Apu::new();

        for address in [0xFF15, 0xFF1F, 0xFF27] {
            apu.write(address, 0x00);
            assert_eq!(apu.read(address), 0xFF, "address {address:#06x}");
        }

        assert_eq!(apu.read(NR52_ADDRESS), APU_ENABLED_STATUS);
        assert_eq!(apu.read(NR50_ADDRESS), 0x77);
        assert_eq!(apu.read(NR51_ADDRESS), 0xF3);
    }

    #[test]
    fn mixer_registers_round_trip_when_enabled_and_ignore_writes_when_disabled() {
        let mut apu = Apu::new();
        apu.write(NR50_ADDRESS, 0x52);
        apu.write(NR51_ADDRESS, 0x3C);
        assert_eq!(apu.read(NR50_ADDRESS), 0x52);
        assert_eq!(apu.read(NR51_ADDRESS), 0x3C);

        apu.write(NR52_ADDRESS, 0x00);
        assert_eq!(apu.read(NR50_ADDRESS), 0x00);
        assert_eq!(apu.read(NR51_ADDRESS), 0x00);

        apu.write(NR50_ADDRESS, 0x77);
        apu.write(NR51_ADDRESS, 0xF3);
        assert_eq!(apu.read(NR50_ADDRESS), 0x00);
        assert_eq!(apu.read(NR51_ADDRESS), 0x00);

        apu.write(NR52_ADDRESS, APU_ENABLE_MASK);
        assert_eq!(apu.read(NR50_ADDRESS), 0x00);
        assert_eq!(apu.read(NR51_ADDRESS), 0x00);
    }

    #[test]
    fn nr51_routes_each_channel_to_independent_left_and_right_bits() {
        let setups: [fn(&mut Apu); 4] = [
            setup_channel1,
            setup_channel2,
            setup_channel3,
            setup_channel4,
        ];

        for (channel, setup) in setups.into_iter().enumerate() {
            let channel = channel as u8;
            let mut apu = Apu::new();
            setup(&mut apu);
            apu.write(NR50_ADDRESS, 0x00);

            for bit in 0u8..8 {
                apu.write(NR51_ADDRESS, 1 << bit);

                let expected = (
                    if bit == channel + 4 {
                        MAX_CHANNEL_OUTPUT
                    } else {
                        0
                    },
                    if bit == channel {
                        MAX_CHANNEL_OUTPUT
                    } else {
                        0
                    },
                );

                assert_eq!(
                    apu.get_mixed_output(),
                    expected,
                    "channel {} bit {bit}",
                    channel + 1
                );
            }

            let both = (1 << channel) | (1 << (channel + 4));
            apu.write(NR51_ADDRESS, both);
            assert_eq!(
                apu.get_mixed_output(),
                (MAX_CHANNEL_OUTPUT, MAX_CHANNEL_OUTPUT)
            );
        }
    }

    #[test]
    fn nr51_mixes_all_routed_channels() {
        let mut apu = apu_with_all_channels_active();
        apu.write(NR50_ADDRESS, 0x00);

        for nr51 in [0x00, 0xA5, 0x5A, 0xFF] {
            apu.write(NR51_ADDRESS, nr51);

            let left_channels = u16::from((nr51 >> 4).count_ones() as u8);
            let right_channels = u16::from((nr51 & 0x0F).count_ones() as u8);
            let expected = (
                MAX_CHANNEL_OUTPUT * left_channels,
                MAX_CHANNEL_OUTPUT * right_channels,
            );

            assert_eq!(apu.get_mixed_output(), expected, "nr51 {nr51:#04x}");
        }
    }

    #[test]
    fn nr50_scales_left_and_right_outputs_independently() {
        let mut apu = apu_with_all_channels_active();
        apu.write(NR51_ADDRESS, 0x11); // only channel 1 on both sides

        for (nr50, left_volume, right_volume) in [
            (0x00u8, 0u8, 0u8),
            (0x77, 7, 7),
            (0x70, 7, 0),
            (0x07, 0, 7),
            (0x16, 1, 6),
        ] {
            apu.write(NR50_ADDRESS, nr50);

            let expected = (
                MAX_CHANNEL_OUTPUT * u16::from(left_volume + 1),
                MAX_CHANNEL_OUTPUT * u16::from(right_volume + 1),
            );

            assert_eq!(apu.get_mixed_output(), expected, "nr50 {nr50:#04x}");
        }
    }

    #[test]
    fn channel_register_writes_and_triggers_are_ignored_when_apu_is_disabled() {
        let mut apu = Apu::new();
        apu.write(NR52_ADDRESS, 0x00);

        apu.write(NR12_ADDRESS, DAC_ENABLED);
        apu.write(NR14_ADDRESS, TRIGGER);
        apu.write(NR22_ADDRESS, DAC_ENABLED);
        apu.write(NR24_ADDRESS, TRIGGER);
        apu.write(NR30_ADDRESS, 0x80);
        apu.write(NR34_ADDRESS, TRIGGER);
        apu.write(NR42_ADDRESS, DAC_ENABLED);
        apu.write(NR44_ADDRESS, TRIGGER);

        assert_eq!(apu.read(NR52_ADDRESS), APU_DISABLED_STATUS);
        assert_eq!(apu.read(NR12_ADDRESS), 0x00);
        assert_eq!(apu.read(NR22_ADDRESS), 0x00);
        assert_eq!(apu.read(NR30_ADDRESS), 0x7F);
        assert_eq!(apu.read(NR42_ADDRESS), 0x00);
    }

    #[test]
    fn length_counter_writes_are_accepted_when_apu_is_disabled() {
        let mut apu = Apu::new();
        apu.write(NR52_ADDRESS, 0x00);

        // Each write leaves one length-counter step remaining.
        apu.write(NR11_ADDRESS, 0xFF);
        apu.write(NR21_ADDRESS, 0xFF);
        apu.write(NR31_ADDRESS, 0xFF);
        apu.write(NR41_ADDRESS, 0xFF);

        assert_eq!(apu.read(NR52_ADDRESS), APU_DISABLED_STATUS);

        apu.write(NR52_ADDRESS, APU_ENABLE_MASK);
        apu.write(NR12_ADDRESS, DAC_ENABLED);
        apu.write(NR14_ADDRESS, TRIGGER | LENGTH_ENABLE);
        apu.write(NR22_ADDRESS, DAC_ENABLED);
        apu.write(NR24_ADDRESS, TRIGGER | LENGTH_ENABLE);
        apu.write(NR30_ADDRESS, 0x80);
        apu.write(NR34_ADDRESS, TRIGGER | LENGTH_ENABLE);
        apu.write(NR42_ADDRESS, DAC_ENABLED);
        apu.write(NR44_ADDRESS, TRIGGER | LENGTH_ENABLE);

        let active_mask = apu.read(NR52_ADDRESS) & ACTIVE_CHANNELS_MASK;
        assert_eq!(active_mask, ACTIVE_CHANNELS_MASK);

        // Enabling the APU resets the sequencer to the step before step 0, so
        // the first elapsed frame step is even and clocks every length counter.
        for _ in 0..FRAME_SEQUENCER_PERIOD - 1 {
            apu.tick();
        }
        assert_eq!(
            apu.read(NR52_ADDRESS) & ACTIVE_CHANNELS_MASK,
            ACTIVE_CHANNELS_MASK
        );

        apu.tick();
        assert_eq!(apu.read(NR52_ADDRESS) & ACTIVE_CHANNELS_MASK, 0x00);
    }

    #[test]
    fn disabling_apu_resets_channels_registers_and_mixer() {
        let mut apu = apu_with_all_channels_active();
        apu.write(NR50_ADDRESS, 0x77);
        apu.write(NR51_ADDRESS, 0xFF);
        assert_eq!(
            apu.read(NR52_ADDRESS) & ACTIVE_CHANNELS_MASK,
            ACTIVE_CHANNELS_MASK
        );

        apu.write(NR52_ADDRESS, 0x00);

        assert_eq!(apu.read(NR52_ADDRESS), APU_DISABLED_STATUS);
        assert_eq!(apu.read(NR50_ADDRESS), 0x00);
        assert_eq!(apu.read(NR51_ADDRESS), 0x00);
        assert_eq!(apu.read(NR12_ADDRESS), 0x00);
        assert_eq!(apu.read(NR22_ADDRESS), 0x00);
        assert_eq!(apu.read(NR30_ADDRESS), 0x7F);
        assert_eq!(apu.read(NR32_ADDRESS), 0x9F);
        assert_eq!(apu.read(NR42_ADDRESS), 0x00);

        apu.write(NR52_ADDRESS, APU_ENABLE_MASK);

        assert_eq!(apu.read(NR52_ADDRESS), APU_ENABLED_STATUS);
        assert_eq!(apu.read(NR50_ADDRESS), 0x00);
        assert_eq!(apu.read(NR51_ADDRESS), 0x00);
        assert_eq!(apu.read(NR12_ADDRESS), 0x00);
        assert_eq!(apu.read(NR22_ADDRESS), 0x00);
        assert_eq!(apu.read(NR30_ADDRESS), 0x7F);
        assert_eq!(apu.read(NR42_ADDRESS), 0x00);
    }

    #[test]
    fn wave_ram_reads_survive_disable_but_writes_are_ignored_while_disabled() {
        let mut apu = Apu::new();
        apu.write(WAVE_RAM_START, 0xA5);

        apu.write(NR52_ADDRESS, 0x00);
        assert_eq!(apu.read(WAVE_RAM_START), 0xA5);

        apu.write(WAVE_RAM_START, 0x00);
        assert_eq!(apu.read(WAVE_RAM_START), 0xA5);
    }

    #[test]
    fn frame_sequencer_clocks_sweep_on_steps_2_and_6() {
        const NR10_PERIOD_1_ADD_SHIFT_1: u8 = 0b0001_0001;
        const FREQUENCY: u16 = 0x200;

        let mut apu = Apu::new();
        apu.write(NR10_ADDRESS, NR10_PERIOD_1_ADD_SHIFT_1);
        apu.write(NR12_ADDRESS, DAC_ENABLED);
        apu.write(NR13_ADDRESS, FREQUENCY as u8);
        apu.write(NR14_ADDRESS, TRIGGER | ((FREQUENCY >> 8) as u8 & 0x07));

        assert_eq!(apu.channel1.get_frequency_for_test(), FREQUENCY);

        for _ in 0..2 * FRAME_SEQUENCER_PERIOD - 1 {
            apu.tick();
        }
        assert_eq!(apu.channel1.get_frequency_for_test(), FREQUENCY);

        apu.tick(); // step 2
        assert_eq!(apu.channel1.get_frequency_for_test(), 0x300);

        for _ in 0..3 * FRAME_SEQUENCER_PERIOD {
            apu.tick(); // steps 3, 4 and 5 do not clock sweep
        }
        assert_eq!(apu.channel1.get_frequency_for_test(), 0x300);

        for _ in 0..FRAME_SEQUENCER_PERIOD {
            apu.tick(); // step 6
        }
        assert_eq!(apu.channel1.get_frequency_for_test(), 0x480);
    }

    #[test]
    fn frame_sequencer_clocks_envelope_on_step_7() {
        const NR42_VOLUME_5_INCREASING_PERIOD_1: u8 = 0x59;

        let mut apu = Apu::new();
        apu.write(NR42_ADDRESS, NR42_VOLUME_5_INCREASING_PERIOD_1);
        apu.write(NR44_ADDRESS, TRIGGER);
        apu.channel4.lfsr = 0;
        assert_eq!(apu.channel4.get_output(), 5);

        for _ in 0..7 * FRAME_SEQUENCER_PERIOD - 1 {
            apu.tick();
        }
        apu.channel4.lfsr = 0;
        assert_eq!(apu.channel4.get_output(), 5);

        apu.tick(); // step 7
        apu.channel4.lfsr = 0;
        assert_eq!(apu.channel4.get_output(), 6);
    }

    #[test]
    fn frame_sequencer_step_controls_extra_length_clock_on_trigger() {
        // Post-boot step 0 has an odd next step (1), which skips the length
        // clock, so triggering applies an extra length clock.
        let mut apu = Apu::new();
        apu.write(NR12_ADDRESS, DAC_ENABLED);
        apu.write(NR14_ADDRESS, TRIGGER | LENGTH_ENABLE);
        assert_eq!(
            apu.channel1.get_length_counter_for_test(),
            LENGTH_COUNTER_MAX - 1
        );

        // Re-enabling the APU resets the step to 7, whose next step (0) clocks
        // length, so no extra clock is applied on trigger.
        let mut reenabled = Apu::new();
        reenabled.write(NR52_ADDRESS, 0x00);
        reenabled.write(NR52_ADDRESS, APU_ENABLE_MASK);
        reenabled.write(NR12_ADDRESS, DAC_ENABLED);
        reenabled.write(NR14_ADDRESS, TRIGGER | LENGTH_ENABLE);
        assert_eq!(
            reenabled.channel1.get_length_counter_for_test(),
            LENGTH_COUNTER_MAX
        );
    }

    #[test]
    fn sample_generation_matches_rate_and_drains_buffer() {
        let mut apu = Apu::new();
        setup_channel3(&mut apu);
        apu.write(NR50_ADDRESS, 0x00);
        apu.write(NR51_ADDRESS, 0x40); // channel 3 on the left only

        // 44_100 * 95 < 4_194_304: no sample is produced yet.
        for _ in 0..95 {
            apu.tick();
        }
        assert!(apu.take_samples().is_empty());

        apu.tick();

        let samples = apu.take_samples();
        assert_eq!(samples.len(), 1);
        assert_eq!(samples[0], (15.0 / 960.0, 0.0));
        assert!(apu.take_samples().is_empty());
    }

    #[test]
    fn generates_expected_number_of_samples() {
        const EXPECTED_SAMPLES: usize = 44_100;

        let mut apu = Apu::new();

        for _ in 0..APU_CLOCK_HZ {
            apu.tick();
        }

        assert_eq!(apu.take_samples().len(), EXPECTED_SAMPLES);
    }

    #[test]
    fn disabled_apu_generates_silent_samples() {
        let mut apu = Apu::new();
        setup_channel3(&mut apu);
        apu.write(NR52_ADDRESS, 0x00);

        for _ in 0..1_000 {
            apu.tick();
        }

        let samples = apu.take_samples();
        assert!(!samples.is_empty());
        assert!(
            samples
                .iter()
                .all(|&(left, right)| left == 0.0 && right == 0.0)
        );
    }
}
