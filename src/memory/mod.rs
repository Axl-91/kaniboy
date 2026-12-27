//! Game Boy memory system.
//!
//! [`MemoryBus`] is the single entry point for CPU reads, writes, and
//! cycle advancement. It owns the cartridge, PPU, timer, APU, DMA controller,
//! joypad, serial interface, WRAM, HRAM, and interrupt flag/enable registers,
//! routing each address according to [`map`]. Each call to
//! [`MemoryBus::tick`] advances every time-driven component by one T-cycle in
//! hardware order (timer, PPU, APU, DMA).

pub mod bus;
pub mod map;

#[cfg(test)]
mod tests;

pub use bus::MemoryBus;
