//! Game Boy DMG memory map constants.
//!
//! Address ranges:
//!
//! | Range | Region |
//! |---|---|
//! | `$0000..=$7FFF` | Cartridge ROM (boot ROM overlays `$0000..=$00FF`) |
//! | `$8000..=$9FFF` | PPU VRAM |
//! | `$A000..=$BFFF` | Cartridge external RAM |
//! | `$C000..=$DFFF` | Work RAM (WRAM) |
//! | `$E000..=$FDFF` | Echo RAM (mirrors WRAM) |
//! | `$FE00..=$FE9F` | PPU OAM (sprite attribute table) |
//! | `$FEA0..=$FEFF` | Unusable memory |
//! | `$FF00..=$FF7F` | I/O registers |
//! | `$FF80..=$FFFE` | High RAM (HRAM) |
//! | `$FFFF` | Interrupt enable (IE) |
//!
//! Cartridge type constants correspond to header byte `$0147`; see
//! <https://gbdev.io/pandocs/The_Cartridge_Header.html#0147--cartridge-type>.

// SIZES
/// Size of one cartridge RAM bank (8 KiB).
pub const RAM_BANK_SIZE: usize = 0x2000;
/// Size of one cartridge ROM bank (16 KiB).
pub const ROM_BANK_SIZE: usize = 0x4000;

// Cartridge type ranges (address 0x0147), grouped by MBC family.
pub const ROM_ONLY: u8 = 0x00;

pub const MBC1_SIMPLE_START: u8 = 0x01;
pub const MBC1_SIMPLE_END: u8 = 0x02;
pub const MBC1_BATTERY: u8 = 0x03;

pub const MBC2_SIMPLE: u8 = 0x05;
pub const MBC2_BATTERY: u8 = 0x06;

/// MBC3 with real-time clock (recognized in the map, not yet supported).
pub const MBC3_RTC_START: u8 = 0x0F;
/// MBC3 with real-time clock (recognized in the map, not yet supported).
pub const MBC3_RTC_END: u8 = 0x10;

pub const MBC3_SIMPLE_START: u8 = 0x11;
pub const MBC3_SIMPLE_END: u8 = 0x12;
pub const MBC3_BATTERY: u8 = 0x13;

pub const MBC5_START: u8 = 0x19;
pub const MBC5_END: u8 = 0x1D;
pub const MBC5_BATTERY: u8 = 0x1B;
pub const MBC5_RUMBLE_BATTERY: u8 = 0x1E;

// ADDRESSES
/// Start of the cartridge ROM / boot ROM window.
pub const CARTRIDGE_ROM_START: u16 = 0x0000;
/// End of the switchable cartridge ROM window.
pub const CARTRIDGE_ROM_END: u16 = 0x7FFF;

/// Start of PPU video RAM.
pub const VRAM_START: u16 = 0x8000;
/// End of PPU video RAM.
pub const VRAM_END: u16 = 0x9FFF;

/// Start of cartridge external RAM.
pub const CARTRIDGE_RAM_START: u16 = 0xA000;
/// End of cartridge external RAM.
pub const CARTRIDGE_RAM_END: u16 = 0xBFFF;

/// Start of internal work RAM.
pub const WRAM_START: u16 = 0xC000;
/// End of internal work RAM.
pub const WRAM_END: u16 = 0xDFFF;

/// Start of echo RAM (mirrors WRAM).
pub const ECHO_RAM_START: u16 = 0xE000;
/// End of echo RAM (mirrors WRAM).
pub const ECHO_RAM_END: u16 = 0xFDFF;

/// Start of PPU object attribute memory.
pub const OAM_START: u16 = 0xFE00;
/// End of PPU object attribute memory.
pub const OAM_END: u16 = 0xFE9F;

/// Start of the unusable memory region.
pub const UNUSABLE_MEMORY_START: u16 = 0xFEA0;
/// End of the unusable memory region.
pub const UNUSABLE_MEMORY_END: u16 = 0xFEFF;

/// Last address overlapped by the boot ROM.
pub const BOOT_ROM_END: u16 = 0x00FF;
/// Write any nonzero value here to disable the boot ROM overlay (`$FF50`).
pub const BOOT_ROM_DISABLE_ADDRESS: u16 = 0xFF50;

// I/O Ranges START ->

/// Joypad register (`P1`/`JOYP`).
pub const JOYPAD_ADDRESS: u16 = 0xFF00;

/// Serial data register (`SB`).
pub const SERIAL_DATA_ADDRESS: u16 = 0xFF01;
/// Serial control register (`SC`).
pub const SERIAL_CONTROL_ADDRESS: u16 = 0xFF02;

/// Start of the timer registers (`DIV` through `TAC`).
pub const TIMER_ADDRESS_START: u16 = 0xFF04;
/// End of the timer registers (`DIV` through `TAC`).
pub const TIMER_ADDRESS_END: u16 = 0xFF07;

/// Interrupt flag register (`IF`).
pub const INTERRUPT_FLAG_ADDRESS: u16 = 0xFF0F;

/// Start of the APU registers (`NR10` through `NR52`).
pub const APU_REGISTERS_START: u16 = 0xFF10;
/// End of the APU registers (`NR10` through `NR52`).
pub const APU_REGISTERS_END: u16 = 0xFF26;

/// Start of wave RAM (`FF30..=FF3F`).
pub const WAVE_RAM_START: u16 = 0xFF30;
/// End of wave RAM (`FF30..=FF3F`).
pub const WAVE_RAM_END: u16 = 0xFF3F;

/// OAM DMA start register (`DMA`).
pub const DMA_ADDRESS: u16 = 0xFF46;

/// Start of the PPU registers (`LCDC` through `WX`).
pub const PPU_REGISTERS_START: u16 = 0xFF40;
/// End of the PPU registers (`LCDC` through `WX`).
pub const PPU_REGISTERS_END: u16 = 0xFF4B;

// I/O Ranges END <-

/// Start of high RAM.
pub const HRAM_START: u16 = 0xFF80;
/// End of high RAM.
pub const HRAM_END: u16 = 0xFFFE;

/// Interrupt enable register (`IE`).
pub const INTERRUPT_ENABLE_ADDRESS: u16 = 0xFFFF;
