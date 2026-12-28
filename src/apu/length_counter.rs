//! Shared APU length counter.
//!
//! Each channel has a length counter that counts down when clocked by the frame
//! sequencer. When it reaches zero the channel is disabled. Writing NRx1 loads
//! `max_length - value`; a trigger reloads a zero counter to `max_length`.

/// Default maximum length for pulse/noise channels (64 steps).
pub(super) const LENGTH_COUNTER_MAX: u16 = 64;

/// Countdown length counter used by APU channels.
pub(super) struct LengthCounter {
    max_length: u16,
    counter: u16,
}

impl LengthCounter {
    pub(super) fn new(max_length: u16) -> Self {
        Self {
            max_length,
            counter: max_length,
        }
    }

    pub(super) fn load(&mut self, value: u16) {
        self.counter = self.max_length - value;
    }

    pub(super) fn reload(&mut self) {
        if self.is_zero() {
            self.counter = self.max_length;
        }
    }

    pub(super) fn tick(&mut self) -> bool {
        if self.counter == 0 {
            return true;
        }

        self.counter -= 1;
        self.counter == 0
    }

    pub(super) fn is_zero(&self) -> bool {
        self.counter == 0
    }

    pub(super) fn get_counter(&self) -> u16 {
        self.counter
    }

    pub(super) fn set_counter(&mut self, counter: u16) {
        self.counter = counter;
    }
}

impl Default for LengthCounter {
    fn default() -> Self {
        Self::new(LENGTH_COUNTER_MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAX_LENGTH: u16 = 64;

    #[test]
    fn starts_at_max_length() {
        let counter = LengthCounter::new(MAX_LENGTH);
        assert_eq!(counter.get_counter(), MAX_LENGTH);
        assert!(!counter.is_zero());

        let default = LengthCounter::default();
        assert_eq!(default.get_counter(), LENGTH_COUNTER_MAX);
    }

    #[test]
    fn load_sets_counter_from_length_value() {
        for (max_length, length) in [
            (MAX_LENGTH, 20),
            (MAX_LENGTH, 0),
            (MAX_LENGTH, MAX_LENGTH),
            (256, 100),
        ] {
            let mut counter = LengthCounter::new(max_length);
            counter.load(length);
            assert_eq!(counter.get_counter(), max_length - length);
            assert_eq!(counter.is_zero(), length == max_length);
        }
    }

    #[test]
    fn tick_counts_down_and_reports_completion_only_at_zero() {
        let mut counter = LengthCounter::new(MAX_LENGTH);
        counter.load(MAX_LENGTH - 3); // 3 steps remaining

        assert_eq!(counter.get_counter(), 3);
        assert!(!counter.tick());
        assert!(!counter.tick());
        assert_eq!(counter.get_counter(), 1);
        assert!(counter.tick());
        assert!(counter.is_zero());
        assert!(counter.tick()); // stays at zero
        assert_eq!(counter.get_counter(), 0);
    }

    #[test]
    fn reload_only_resets_a_zero_counter() {
        let mut counter = LengthCounter::new(MAX_LENGTH);
        counter.load(MAX_LENGTH - 10);
        counter.set_counter(5);
        counter.reload();
        assert_eq!(counter.get_counter(), 5);

        counter.set_counter(0);
        counter.reload();
        assert_eq!(counter.get_counter(), MAX_LENGTH);
    }
}
