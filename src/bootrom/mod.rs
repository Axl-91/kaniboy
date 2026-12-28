//! Optional DMG boot ROM overlay.
//!
//! On real hardware the boot ROM maps at `$0000..=$00FF` at power-on and
//! executes before the cartridge. Once the boot code writes a nonzero value to
//! `$FF50`, the boot ROM is locked out and the cartridge is mapped at `$0000`.
//! [`crate::memory::MemoryBus`] checks [`BootRom::is_enabled`] before reading
//! cartridge ROM in that range and calls [`BootRom::disable`] on the lockout
//! write.

use std::{
    fs,
    io::{self, ErrorKind},
    path::Path,
};

/// Size of the DMG boot ROM in bytes (`$100`).
pub const BOOT_ROM_SIZE: usize = 0x100;

/// A 256-byte boot ROM image plus its one-way enable latch.
pub struct BootRom {
    data: [u8; BOOT_ROM_SIZE],
    enabled: bool,
}

impl BootRom {
    /// Creates a boot ROM from a 256-byte image, enabled by default.
    pub(crate) fn new(data: [u8; BOOT_ROM_SIZE]) -> Self {
        Self {
            data,
            enabled: true,
        }
    }

    /// Loads a boot ROM from `path`, failing with [`ErrorKind::InvalidData`]
    /// if the file is not exactly [`BOOT_ROM_SIZE`] bytes long.
    pub fn from_file(path: impl AsRef<Path>) -> io::Result<Self> {
        let data = fs::read(path)?;

        if data.len() != BOOT_ROM_SIZE {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                format!("boot ROM must be {BOOT_ROM_SIZE} bytes, got {}", data.len()),
            ));
        }

        let mut boot_rom = [0; BOOT_ROM_SIZE];
        boot_rom.copy_from_slice(&data);

        Ok(Self::new(boot_rom))
    }

    /// Reads a byte from the boot ROM image. Callers must pass an address in
    /// `0..BOOT_ROM_SIZE` (the bus only calls this for `$0000..=$00FF`).
    pub(crate) fn read(&self, address: u16) -> u8 {
        self.data[address as usize]
    }

    /// Returns whether the boot ROM is currently overlaying cartridge ROM.
    pub(crate) fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Permanently disables the boot ROM overlay.
    pub(crate) fn disable(&mut self) {
        self.enabled = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::RngExt;

    fn random_data() -> [u8; BOOT_ROM_SIZE] {
        let mut rng = rand::rng();
        rng.random()
    }

    #[test]
    fn boot_rom_is_enabled_by_default() {
        let data = random_data();
        let boot_rom = BootRom::new(data);

        assert!(boot_rom.is_enabled());
    }

    #[test]
    fn reads_data_at_address() {
        let mut rng = rand::rng();
        let data = random_data();
        let address = rng.random_range(0..BOOT_ROM_SIZE) as u16;
        let expected = data[address as usize];

        let boot_rom = BootRom::new(data);

        assert_eq!(boot_rom.read(address), expected);
    }

    #[test]
    fn disable_turns_off_boot_rom() {
        let data = random_data();
        let mut boot_rom = BootRom::new(data);

        boot_rom.disable();

        assert!(!boot_rom.is_enabled());
    }
}
