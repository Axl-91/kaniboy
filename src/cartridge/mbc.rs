//! Common interface for the memory bank controllers, plus the enum that wraps
//! the concrete controller used by a cartridge.
//!
//! [`Mbc`] separates ROM address translation (`read`/`write`, returning an
//! offset into the ROM image) from external RAM access and battery save
//! handling. [`CartridgeMbc`] provides dynamic dispatch over the supported
//! controllers via a `match`, avoiding trait objects.

use crate::cartridge::{mbc1::Mbc1, mbc2::Mbc2, mbc3::Mbc3, mbc5::Mbc5};

/// Behavior shared by any memory bank controller.
pub trait Mbc {
    /// Translates a `$0000..=$7FFF` address into a physical ROM byte offset.
    fn read(&self, address: u16) -> usize;
    /// Handles a control register write in `$0000..=$7FFF`.
    fn write(&mut self, address: u16, value: u8);

    /// Reads a byte from the cartridge RAM window (`$A000..=$BFFF`).
    fn read_ram(&self, address: u16) -> u8;
    /// Writes a byte to the cartridge RAM window (`$A000..=$BFFF`).
    fn write_ram(&mut self, address: u16, value: u8);

    /// Returns whether this cartridge has a battery for persistent saves.
    fn has_battery(&self) -> bool;

    /// Returns whether external RAM is currently enabled by the MBC.
    fn is_ram_enabled(&self) -> bool;

    /// Returns the currently selected RAM bank (defaults to `0` for MBCs
    /// without RAM banking, such as MBC2).
    fn get_ram_bank(&self) -> u8 {
        0
    }

    /// Returns the raw bytes to persist in a `.sav` file, or `None` if this
    /// cartridge should not be saved.
    fn get_save_data(&self) -> Option<Vec<u8>>;
    /// Loads raw `.sav` bytes into cartridge RAM; returns `false` if the data
    /// is not valid for this controller (e.g. wrong length or no battery).
    fn load_save_data(&mut self, data: &[u8]) -> bool;
}

/// Wraps a cartridge's concrete MBC. Each variant carries the actual
/// struct; `Cartridge` only ever knows this type, never `Mbc1` or `Mbc2`
/// directly.
pub enum CartridgeMbc {
    Mbc1(Box<Mbc1>),
    Mbc2(Box<Mbc2>),
    Mbc3(Box<Mbc3>),
    Mbc5(Box<Mbc5>),
}

/// Creates an MBC1 with the given battery flag and external RAM size in bytes.
pub(crate) fn create_mbc1(has_battery: bool, ram_size: usize) -> CartridgeMbc {
    CartridgeMbc::Mbc1(Box::new(Mbc1::new(has_battery, ram_size)))
}

/// Creates an MBC2 with the given battery flag and built-in 512×4-bit RAM.
pub(crate) fn create_mbc2(has_battery: bool) -> CartridgeMbc {
    CartridgeMbc::Mbc2(Box::new(Mbc2::new(has_battery)))
}

/// Creates an MBC3 with the given battery flag and external RAM size in bytes.
pub(crate) fn create_mbc3(has_battery: bool, ram_size: usize) -> CartridgeMbc {
    CartridgeMbc::Mbc3(Box::new(Mbc3::new(has_battery, ram_size)))
}

/// Creates an MBC5 with the given battery flag and external RAM size in bytes.
pub(crate) fn create_mbc5(has_battery: bool, ram_size: usize) -> CartridgeMbc {
    CartridgeMbc::Mbc5(Box::new(Mbc5::new(has_battery, ram_size)))
}

impl Mbc for CartridgeMbc {
    fn read(&self, address: u16) -> usize {
        match self {
            CartridgeMbc::Mbc1(m) => m.read(address),
            CartridgeMbc::Mbc2(m) => m.read(address),
            CartridgeMbc::Mbc3(m) => m.read(address),
            CartridgeMbc::Mbc5(m) => m.read(address),
        }
    }

    fn write(&mut self, address: u16, value: u8) {
        match self {
            CartridgeMbc::Mbc1(m) => m.write(address, value),
            CartridgeMbc::Mbc2(m) => m.write(address, value),
            CartridgeMbc::Mbc3(m) => m.write(address, value),
            CartridgeMbc::Mbc5(m) => m.write(address, value),
        }
    }

    fn read_ram(&self, address: u16) -> u8 {
        match self {
            CartridgeMbc::Mbc1(m) => m.read_ram(address),
            CartridgeMbc::Mbc2(m) => m.read_ram(address),
            CartridgeMbc::Mbc3(m) => m.read_ram(address),
            CartridgeMbc::Mbc5(m) => m.read_ram(address),
        }
    }

    fn write_ram(&mut self, address: u16, value: u8) {
        match self {
            CartridgeMbc::Mbc1(m) => m.write_ram(address, value),
            CartridgeMbc::Mbc2(m) => m.write_ram(address, value),
            CartridgeMbc::Mbc3(m) => m.write_ram(address, value),
            CartridgeMbc::Mbc5(m) => m.write_ram(address, value),
        }
    }

    fn has_battery(&self) -> bool {
        match self {
            CartridgeMbc::Mbc1(m) => m.has_battery(),
            CartridgeMbc::Mbc2(m) => m.has_battery(),
            CartridgeMbc::Mbc3(m) => m.has_battery(),
            CartridgeMbc::Mbc5(m) => m.has_battery(),
        }
    }

    fn is_ram_enabled(&self) -> bool {
        match self {
            CartridgeMbc::Mbc1(m) => m.is_ram_enabled(),
            CartridgeMbc::Mbc2(m) => m.is_ram_enabled(),
            CartridgeMbc::Mbc3(m) => m.is_ram_enabled(),
            CartridgeMbc::Mbc5(m) => m.is_ram_enabled(),
        }
    }

    fn get_ram_bank(&self) -> u8 {
        match self {
            CartridgeMbc::Mbc1(m) => m.get_ram_bank(),
            CartridgeMbc::Mbc2(m) => m.get_ram_bank(),
            CartridgeMbc::Mbc3(m) => m.get_ram_bank(),
            CartridgeMbc::Mbc5(m) => m.get_ram_bank(),
        }
    }

    fn get_save_data(&self) -> Option<Vec<u8>> {
        match self {
            Self::Mbc1(mbc) => mbc.get_save_data(),
            Self::Mbc2(mbc) => mbc.get_save_data(),
            Self::Mbc3(mbc) => mbc.get_save_data(),
            Self::Mbc5(mbc) => mbc.get_save_data(),
        }
    }

    fn load_save_data(&mut self, data: &[u8]) -> bool {
        match self {
            Self::Mbc1(mbc) => mbc.load_save_data(data),
            Self::Mbc2(mbc) => mbc.load_save_data(data),
            Self::Mbc3(mbc) => mbc.load_save_data(data),
            Self::Mbc5(mbc) => mbc.load_save_data(data),
        }
    }
}
