//! Game Boy CPU interrupt definitions and interrupt servicing.
//!
//! There are five maskable interrupts, ordered by the bit index in `IE`/`IF`
//! (which is also their hardware priority order). [`Cpu::check_interruption`]
//! selects the highest-priority enabled and requested interrupt, and
//! [`Cpu::handle_interruption`] spends 20 T-cycles clearing `IME`, pushing `PC`,
//! clearing the served `IF` bit, and jumping to the interrupt vector.

use crate::{
    cpu::Cpu,
    memory::map::{INTERRUPT_ENABLE_ADDRESS, INTERRUPT_FLAG_ADDRESS},
};

/// Represents a Game Boy hardware interrupt, in ascending priority order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interruption {
    /// End of the visible screen (`IF`/`IE` bit 0).
    VBlank,
    /// PPU STAT conditions (`IF`/`IE` bit 1).
    LcdStat,
    /// Timer overflow (`IF`/`IE` bit 2).
    Timer,
    /// Serial transfer complete (`IF`/`IE` bit 3).
    Serial,
    /// Joypad button transition (`IF`/`IE` bit 4).
    Joypad,
}

impl Interruption {
    /// Returns the interrupt handler vector in high memory (`$0040..=$0060`).
    pub(crate) fn vector(&self) -> u16 {
        match self {
            Interruption::VBlank => 0x0040,
            Interruption::LcdStat => 0x0048,
            Interruption::Timer => 0x0050,
            Interruption::Serial => 0x0058,
            Interruption::Joypad => 0x0060,
        }
    }
    /// Returns the bit index in `IE`/`IF`, which also defines priority order.
    pub(crate) fn bit(&self) -> u8 {
        match self {
            Interruption::VBlank => 0,
            Interruption::LcdStat => 1,
            Interruption::Timer => 2,
            Interruption::Serial => 3,
            Interruption::Joypad => 4,
        }
    }
    /// Returns the 20 T-cycles (5 M-cycles) spent dispatching any interrupt.
    pub(crate) fn t_cycles(&self) -> u8 {
        20
    }
}

/// Maps an `IE`/`IF` bit index (`0..=4`) to its interrupt.
fn interruption_bit(bit: u8) -> Interruption {
    match bit {
        0 => Interruption::VBlank,
        1 => Interruption::LcdStat,
        2 => Interruption::Timer,
        3 => Interruption::Serial,
        4 => Interruption::Joypad,
        _ => unreachable!("No interruption for this bit"),
    }
}

impl Cpu {
    /// Returns the highest-priority interrupt enabled in `IE` and requested
    /// in `IF`, or `None` if there is none.
    pub(crate) fn check_interruption(&mut self) -> Option<Interruption> {
        let interrupt_enable = self.bus.read(INTERRUPT_ENABLE_ADDRESS);
        let interrupt_flag = self.bus.read(INTERRUPT_FLAG_ADDRESS);

        let mut offset: u8 = 0;

        while offset <= 4 {
            let is_enabled = (interrupt_enable >> offset) & 0x01;
            let is_requested = (interrupt_flag >> offset) & 0x01;

            if (is_enabled == 1) && (is_requested == 1) {
                return Some(interruption_bit(offset));
            }
            offset += 1;
        }
        None
    }

    /// Services a pending interrupt.
    ///
    /// Real hardware spends 5 M-Cycles here: 3 internal cycles (the CPU begins
    /// fetching the next opcode before deciding to dispatch an interrupt
    /// instead, then spends two more cycles on internal decision-making) plus
    /// the 2 M-Cycles of the PC push.
    ///
    /// The high-byte push can hit `IE` (`0xFFFF`) if `SP` lands there, so the
    /// interrupt actually serviced is re-decided right after that write, not
    /// before it. If the corrupted `IE` no longer has any interrupt pending
    /// against `IF`, dispatch is cancelled entirely: PC jumps to `0x0000` and
    /// `IF` is left untouched. Otherwise the (possibly different) interrupt is
    /// serviced as normal.
    pub(crate) fn handle_interruption(&mut self, interruption: Interruption) -> u8 {
        self.ime = false;

        self.tick_internal(3);

        let pc = self.registers.get_pc();
        let sp = self.registers.get_sp();

        // Push the high byte first. This is the write that can corrupt IE.
        let sp_high = sp.wrapping_sub(1);
        self.tick_write(sp_high, (pc >> 8) as u8);

        // Re-evaluate which interrupt (if any) is still pending now that IE
        // may have changed. This is the vector that actually gets serviced.
        let final_interruption = self.check_interruption();

        // Push the low byte. This can also hit IE, but it's too late to
        // affect the decision we just made above.
        let sp_low = sp.wrapping_sub(2);
        self.tick_write(sp_low, pc as u8);
        self.registers.set_sp(sp_low);

        match final_interruption {
            Some(final_interruption) => {
                // Clear only the bit for the interrupt we're actually servicing.
                let interrupt_flag = self.bus.read(INTERRUPT_FLAG_ADDRESS);
                let clear_mask = !(0x01 << final_interruption.bit());

                self.bus
                    .write(INTERRUPT_FLAG_ADDRESS, interrupt_flag & clear_mask);
                self.registers.set_pc(final_interruption.vector());
            }
            None => {
                // The IE corruption cancelled the dispatch entirely: IF is
                // left untouched, and PC jumps to the null vector instead.
                self.registers.set_pc(0x0000);
            }
        }

        interruption.t_cycles()
    }
}
