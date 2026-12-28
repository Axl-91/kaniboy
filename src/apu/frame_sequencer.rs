//! APU frame sequencer (8192 T-cycle step clock).
//!
//! The sequencer advances one step every 8192 T-cycles (8 steps total) and is
//! used by the APU to clock length, sweep, and envelope units on DMG's schedule.
//! Its phase follows the system divider, so `tick()` keeps running even when
//! the APU is powered off; only the step position is reset on power-on.

const FRAME_SEQUENCER_PERIOD: u16 = 8192;
const FRAME_SEQUENCER_STEPS: u8 = 8;

/// Step stored on power-on. The first tick after power-on advances to
/// step 0, which clocks the length counters.
const POWER_ON_STEP: u8 = FRAME_SEQUENCER_STEPS - 1;

/// 8-step APU frame sequencer.
pub(super) struct FrameSequencer {
    cycles: u16,
    step: u8,
}

impl FrameSequencer {
    /// Creates a frame sequencer at the beginning of its cycle.
    pub(crate) fn new() -> Self {
        Self { cycles: 0, step: 0 }
    }

    /// Resets the step on APU power-on.
    ///
    /// The cycle counter is left untouched: on hardware it is driven by the
    /// system divider, so the phase is not affected by the APU power state.
    pub(crate) fn power_on(&mut self) {
        self.step = POWER_ON_STEP;
    }

    pub(crate) fn get_step(&self) -> u8 {
        self.step
    }

    pub(super) fn next_step_skips_length_clock(&self) -> bool {
        let next_step = (self.step + 1) % FRAME_SEQUENCER_STEPS;
        !next_step.is_multiple_of(2)
    }

    /// Advances the sequencer by one T-cycle.
    ///
    /// Returns `true` when a frame-sequencer step has elapsed.
    pub(crate) fn tick(&mut self) -> bool {
        self.cycles += 1;

        if self.cycles == FRAME_SEQUENCER_PERIOD {
            self.cycles = 0;
            self.step = (self.step + 1) % FRAME_SEQUENCER_STEPS;
            return true;
        }

        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_starts_at_step_zero_which_skips_next_length_clock() {
        let sequencer = FrameSequencer::new();
        assert_eq!(sequencer.get_step(), 0);
        assert!(sequencer.next_step_skips_length_clock());
    }

    #[test]
    fn ticks_advance_one_step_every_8192_cycles_and_wrap() {
        let mut sequencer = FrameSequencer::new();

        for step in 0..FRAME_SEQUENCER_STEPS {
            assert_eq!(sequencer.get_step(), step);
            assert_eq!(
                sequencer.next_step_skips_length_clock(),
                !((step + 1) % FRAME_SEQUENCER_STEPS).is_multiple_of(2)
            );
            for _ in 1..FRAME_SEQUENCER_PERIOD {
                assert!(!sequencer.tick());
            }
            assert!(sequencer.tick());
        }
        assert_eq!(sequencer.get_step(), 0);
    }

    #[test]
    fn power_on_resets_step_but_not_cycle_phase() {
        let mut sequencer = FrameSequencer::new();
        for _ in 0..FRAME_SEQUENCER_PERIOD - 1 {
            sequencer.tick();
        }

        sequencer.power_on();
        assert_eq!(sequencer.get_step(), POWER_ON_STEP);
        assert!(!sequencer.next_step_skips_length_clock()); // next step 0 clocks length

        assert!(sequencer.tick());
        assert_eq!(sequencer.get_step(), 0);
    }
}
