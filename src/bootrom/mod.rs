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
    use std::path::PathBuf;

    /// Distinct value per address so mis-indexing is detected.
    fn test_data() -> [u8; BOOT_ROM_SIZE] {
        core::array::from_fn(|i| (i as u8).wrapping_mul(0x2B).wrapping_add(0x17))
    }

    struct TempFile(PathBuf);

    impl TempFile {
        fn new(name: &str, data: &[u8]) -> Self {
            let path =
                std::env::temp_dir().join(format!("kaniboy_bootrom_{}_{name}", std::process::id()));
            fs::write(&path, data).expect("write temporary boot ROM");
            Self(path)
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    #[test]
    fn enabled_by_default_and_reads_every_address() {
        let data = test_data();
        let boot_rom = BootRom::new(data);

        assert!(boot_rom.is_enabled());
        for address in 0..BOOT_ROM_SIZE {
            assert_eq!(boot_rom.read(address as u16), data[address]);
        }
    }

    #[test]
    fn disable_is_permanent_and_preserves_data() {
        let data = test_data();
        let mut boot_rom = BootRom::new(data);

        boot_rom.disable();
        boot_rom.disable();

        assert!(!boot_rom.is_enabled());
        assert_eq!(boot_rom.read(0), data[0]);
        assert_eq!(
            boot_rom.read(BOOT_ROM_SIZE as u16 - 1),
            data[BOOT_ROM_SIZE - 1]
        );
    }

    #[test]
    fn from_file_loads_exact_size_image() {
        let data = test_data();
        let file = TempFile::new("valid", &data);

        let boot_rom = BootRom::from_file(&file.0).expect("valid boot ROM");

        assert!(boot_rom.is_enabled());
        assert_eq!(boot_rom.read(0), data[0]);
        assert_eq!(boot_rom.read(0x80), data[0x80]);
        assert_eq!(
            boot_rom.read(BOOT_ROM_SIZE as u16 - 1),
            data[BOOT_ROM_SIZE - 1]
        );
    }

    #[test]
    fn from_file_rejects_wrong_size() {
        for (name, size) in [
            ("empty", 0),
            ("short", BOOT_ROM_SIZE - 1),
            ("long", BOOT_ROM_SIZE + 1),
        ] {
            let file = TempFile::new(name, &vec![0xAA; size]);
            let error = BootRom::from_file(&file.0)
                .err()
                .expect("invalid size must fail");
            assert_eq!(error.kind(), ErrorKind::InvalidData);
        }
    }

    #[test]
    fn from_file_propagates_missing_file_error() {
        let path =
            std::env::temp_dir().join(format!("kaniboy_bootrom_{}_missing", std::process::id()));
        let error = BootRom::from_file(path)
            .err()
            .expect("missing file must fail");
        assert_eq!(error.kind(), ErrorKind::NotFound);
    }
}
