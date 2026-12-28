//! Game Boy cartridge ROM, external RAM, and memory bank controllers.
//!
//! [`Cartridge`] owns the ROM image and a [`mbc::CartridgeMbc`] selected from
//! the cartridge header at `$0147` (type) and `$0149` (RAM size). ROM reads in
//! `$0000..=$7FFF` and RAM reads in `$A000..=$BFFF` are translated through the
//! active MBC; writes to `$0000..=$7FFF` configure banking rather than ROM
//! contents. Supported controllers are MBC1, MBC2, MBC3 (without RTC), and
//! MBC5; ROM-only cartridges use an MBC1 instance with banking disabled in
//! practice.
//!
//! Battery-backed cartridges load a sibling `.sav` file on
//! [`Cartridge::from_file`] and can persist it again via [`Cartridge::save`].

mod cartridge_info;
pub mod mbc;
pub mod mbc1;
pub mod mbc2;
pub mod mbc3;
pub mod mbc5;

use std::fs;
use std::io;
use std::path::Path;
use std::path::PathBuf;

use crate::cartridge::cartridge_info::CartridgeInfo;
use crate::cartridge::mbc::create_mbc1;
use crate::cartridge::mbc::create_mbc2;
use crate::cartridge::mbc::create_mbc3;
use crate::cartridge::mbc::create_mbc5;
use crate::cartridge::mbc::{CartridgeMbc, Mbc};
use crate::memory::map::MBC1_BATTERY;
use crate::memory::map::MBC2_BATTERY;
use crate::memory::map::MBC2_SIMPLE;
use crate::memory::map::MBC3_BATTERY;
use crate::memory::map::MBC3_SIMPLE_END;
use crate::memory::map::MBC3_SIMPLE_START;
use crate::memory::map::MBC5_BATTERY;
use crate::memory::map::MBC5_END;
use crate::memory::map::MBC5_RUMBLE_BATTERY;
use crate::memory::map::MBC5_START;
use crate::memory::map::{
    CARTRIDGE_RAM_END, CARTRIDGE_RAM_START, CARTRIDGE_ROM_END, CARTRIDGE_ROM_START,
    MBC1_SIMPLE_END, MBC1_SIMPLE_START, RAM_BANK_SIZE, ROM_ONLY,
};

/// Header byte encoding the cartridge RAM size.
const RAM_SIZE_CODE_ADDRESS: usize = 0x0149;
/// Header byte encoding the cartridge type / MBC.
const CARTRIDGE_TYPE_ADDRESS: usize = 0x0147;

/// Builds an `InvalidData` error for cartridge type codes not supported here.
fn unsupported_type(mbc_type: u8) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("Unsupported cartridge type: {mbc_type:#04X}"),
    )
}

/// Maps a header cartridge-type code to its MBC implementation.
///
/// Battery-backed variants enable `.sav` persistence. MBC3 RTC cartridges
/// (`0x0F`/`0x10`) and other less common controllers are rejected.
fn select_mbc(mbc_type: u8, ram_size: usize) -> io::Result<CartridgeMbc> {
    match mbc_type {
        // ROM-only cartridges don't have an MBC, but we can reuse the MBC1
        // implementation because no banking writes are performed.
        ROM_ONLY => Ok(create_mbc1(false, ram_size)),

        MBC1_BATTERY => Ok(create_mbc1(true, ram_size)),
        MBC1_SIMPLE_START..=MBC1_SIMPLE_END => Ok(create_mbc1(false, ram_size)),

        MBC2_BATTERY => Ok(create_mbc2(true)),
        MBC2_SIMPLE => Ok(create_mbc2(false)),

        MBC3_BATTERY => Ok(create_mbc3(true, ram_size)),
        MBC3_SIMPLE_START..=MBC3_SIMPLE_END => Ok(create_mbc3(false, ram_size)),

        MBC5_BATTERY | MBC5_RUMBLE_BATTERY => Ok(create_mbc5(true, ram_size)),
        MBC5_START..=MBC5_END => Ok(create_mbc5(false, ram_size)),

        _ => Err(unsupported_type(mbc_type)),
    }
}

/// Converts the header RAM size code (`$0149`) into a byte count.
/// Unknown codes are treated as no RAM.
fn select_ram_size(ram_type: u8) -> usize {
    match ram_type {
        0x00 => 0,
        0x01 => RAM_BANK_SIZE / 4,
        0x02 => RAM_BANK_SIZE,
        0x03 => RAM_BANK_SIZE * 4,
        0x04 => RAM_BANK_SIZE * 16,
        0x05 => RAM_BANK_SIZE * 8,
        _ => 0,
    }
}

/// A Game Boy cartridge: ROM image, external RAM, and memory bank controller.
///
/// The `path` is `Some` only when created via [`Cartridge::from_file`]; it is
/// used to derive the sibling `.sav` path for battery-backed saves.
pub struct Cartridge {
    title: String,
    rom: Vec<u8>,
    mbc: CartridgeMbc,
    path: Option<PathBuf>,
}

impl Cartridge {
    /// Creates a cartridge directly from a ROM image and an MBC.
    ///
    /// Used by tests to build synthetic cartridges without a backing file.
    #[cfg(test)]
    pub(crate) fn new(rom: Vec<u8>, mbc: CartridgeMbc) -> Self {
        Self {
            title: "UNTITLED".to_owned(),
            rom,
            mbc,
            path: None,
        }
    }

    pub(super) fn get_title(&self) -> String {
        self.title.clone()
    }

    /// Loads a ROM from `path`, parses the header to select the MBC and RAM
    /// size, prints a summary banner, and loads any existing `.sav` file.
    ///
    /// Fails if the file is too small to contain the header, if the cartridge
    /// type is unsupported, or if an existing save file has the wrong size.
    pub fn from_file<P: AsRef<Path>>(path: P) -> io::Result<Self> {
        let path = path.as_ref();
        let mut title = "UNTITLED".to_owned();
        let rom = fs::read(path)?;

        if rom.len() <= RAM_SIZE_CODE_ADDRESS {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "ROM is too small to contain the cartridge header",
            ));
        }

        if let Some(info) = CartridgeInfo::parse(&rom) {
            println!("{info}");
            title = info.title().to_owned();
        }

        let ram_size = select_ram_size(rom[RAM_SIZE_CODE_ADDRESS]);
        let mbc = select_mbc(rom[CARTRIDGE_TYPE_ADDRESS], ram_size)?;

        let mut cartridge = Self {
            title,
            rom,
            mbc,
            path: Some(path.to_path_buf()),
        };

        cartridge.load_save()?;

        Ok(cartridge)
    }

    /// Reads a byte from `$0000..=$7FFF` (ROM) or `$A000..=$BFFF` (RAM).
    ///
    /// ROM offsets produced by the MBC are wrapped with `% self.rom.len()`, so
    /// small ROMs mirror safely instead of panicking. Other addresses are a
    /// caller error (the bus only routes cartridge ranges here).
    pub(crate) fn read(&self, address: u16) -> u8 {
        match address {
            CARTRIDGE_ROM_START..=CARTRIDGE_ROM_END => {
                let real_address = self.mbc.read(address) % self.rom.len();
                self.rom[real_address]
            }
            CARTRIDGE_RAM_START..=CARTRIDGE_RAM_END => self.mbc.read_ram(address),
            _ => unreachable!("Invalid cartridge address: {address:#06X}"),
        }
    }

    /// Routes a write to the MBC control registers (`$0000..=$7FFF`) or to
    /// cartridge RAM (`$A000..=$BFFF`). Other addresses are a caller error.
    pub(crate) fn write(&mut self, address: u16, value: u8) {
        match address {
            CARTRIDGE_ROM_START..=CARTRIDGE_ROM_END => {
                self.mbc.write(address, value);
            }
            CARTRIDGE_RAM_START..=CARTRIDGE_RAM_END => {
                self.mbc.write_ram(address, value);
            }
            _ => unreachable!("Invalid cartridge address: {address:#06X}"),
        }
    }

    /// Returns the ROM path with its extension replaced by `.sav`.
    fn save_path(&self) -> Option<PathBuf> {
        self.path.as_ref().map(|path| path.with_extension("sav"))
    }

    /// Loads cartridge RAM from the sibling `.sav` file, if present.
    fn load_save(&mut self) -> io::Result<()> {
        let Some(save_path) = self.save_path() else {
            return Ok(());
        };

        if !save_path.exists() {
            return Ok(());
        }

        let data = fs::read(&save_path)?;

        if !self.mbc.load_save_data(&data) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Save file has an invalid size",
            ));
        }

        Ok(())
    }

    /// Saves battery-backed cartridge RAM to the sibling `.sav` file.
    ///
    /// Does nothing when the cartridge has no file path, no battery, or no RAM.
    pub(crate) fn save(&self) -> io::Result<()> {
        let Some(save_path) = self.save_path() else {
            return Ok(());
        };

        let Some(data) = self.mbc.get_save_data() else {
            return Ok(());
        };

        fs::write(save_path, data)?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::mbc1::{BANK_HIGH_START, BANKING_MODE_START, RAM_ENABLE_START, RAM_ENABLE_VALUE};
    use crate::memory::map::ROM_BANK_SIZE;

    use super::*;

    fn test_cartridge(rom: Option<Vec<u8>>, ram_size: usize) -> Cartridge {
        Cartridge::new(
            rom.unwrap_or_else(|| vec![0; ROM_BANK_SIZE * 4]),
            create_mbc1(false, ram_size),
        )
    }

    fn pattern(offset: usize) -> u8 {
        (offset as u8).wrapping_mul(0x2B).wrapping_add(0x17)
    }

    /// Temporary ROM (and sibling `.sav`) removed automatically on drop.
    struct TempRom(PathBuf);

    impl TempRom {
        fn new(name: &str, rom: &[u8]) -> Self {
            let path =
                std::env::temp_dir().join(format!("kaniboy_cart_{}_{name}.gb", std::process::id()));
            fs::write(&path, rom).expect("write temporary ROM");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }

        fn save_path(&self) -> PathBuf {
            self.0.with_extension("sav")
        }
    }

    impl Drop for TempRom {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
            let _ = fs::remove_file(self.save_path());
        }
    }

    fn header_rom(mbc_type: u8, ram_code: u8) -> Vec<u8> {
        let mut rom = vec![0; ROM_BANK_SIZE * 2];
        for (offset, byte) in rom.iter_mut().enumerate() {
            *byte = pattern(offset);
        }
        rom[0x134..=0x143].fill(0); // empty title
        rom[CARTRIDGE_TYPE_ADDRESS] = mbc_type;
        rom[RAM_SIZE_CODE_ADDRESS] = ram_code;
        rom
    }

    mod rom {
        use super::*;

        #[test]
        fn reads_fixed_and_switchable_banks() {
            let mut rom = vec![0; ROM_BANK_SIZE * 4];
            for (bank, chunk) in rom.chunks_mut(ROM_BANK_SIZE).enumerate() {
                chunk.fill(bank as u8 + 1);
            }
            let mut cartridge = test_cartridge(Some(rom), 0);

            assert_eq!(cartridge.read(CARTRIDGE_ROM_START), 1);
            assert_eq!(cartridge.read(0x3FFF), 1);
            assert_eq!(cartridge.read(0x4000), 2);

            cartridge.write(0x2000, 3);
            assert_eq!(cartridge.read(0x4000), 4);
            assert_eq!(cartridge.read(CARTRIDGE_ROM_END), 4);
            assert_eq!(cartridge.read(CARTRIDGE_ROM_START), 1);
        }

        #[test]
        fn small_rom_wraps_mbc_offsets() {
            let cartridge = test_cartridge(Some(vec![0xAA, 0xBB]), 0);

            assert_eq!(cartridge.read(0x0000), 0xAA);
            assert_eq!(cartridge.read(0x0001), 0xBB);
            assert_eq!(cartridge.read(0x4000), 0xAA);
            assert_eq!(cartridge.read(CARTRIDGE_ROM_END), 0xBB);
        }
    }

    mod ram {
        use super::*;

        #[test]
        fn disabled_ram_reads_ff_and_ignores_writes() {
            let mut cartridge = test_cartridge(None, RAM_BANK_SIZE);

            cartridge.write(CARTRIDGE_RAM_START, 0x5A);
            assert_eq!(cartridge.read(CARTRIDGE_RAM_START), 0xFF);
            assert_eq!(cartridge.read(CARTRIDGE_RAM_END), 0xFF);
        }

        #[test]
        fn enabled_ram_roundtrip_and_preserved_when_disabled() {
            let mut cartridge = test_cartridge(None, RAM_BANK_SIZE);

            cartridge.write(RAM_ENABLE_START, RAM_ENABLE_VALUE);
            cartridge.write(CARTRIDGE_RAM_START, 0x5A);
            cartridge.write(CARTRIDGE_RAM_END, 0xA5);
            assert_eq!(cartridge.read(CARTRIDGE_RAM_START), 0x5A);
            assert_eq!(cartridge.read(CARTRIDGE_RAM_END), 0xA5);

            cartridge.write(RAM_ENABLE_START, 0x00);
            assert_eq!(cartridge.read(CARTRIDGE_RAM_START), 0xFF);

            cartridge.write(RAM_ENABLE_START, RAM_ENABLE_VALUE);
            assert_eq!(cartridge.read(CARTRIDGE_RAM_START), 0x5A);
            assert_eq!(cartridge.read(CARTRIDGE_RAM_END), 0xA5);
        }

        #[test]
        fn ram_banks_are_independent_in_ram_mode() {
            let mut cartridge = test_cartridge(None, RAM_BANK_SIZE * 4);

            cartridge.write(RAM_ENABLE_START, RAM_ENABLE_VALUE);
            cartridge.write(BANKING_MODE_START, 0x01);

            cartridge.write(BANK_HIGH_START, 0);
            cartridge.write(CARTRIDGE_RAM_START, 0x11);
            cartridge.write(BANK_HIGH_START, 1);
            cartridge.write(CARTRIDGE_RAM_START, 0x22);

            cartridge.write(BANK_HIGH_START, 0);
            assert_eq!(cartridge.read(CARTRIDGE_RAM_START), 0x11);
            cartridge.write(BANK_HIGH_START, 1);
            assert_eq!(cartridge.read(CARTRIDGE_RAM_START), 0x22);
        }

        #[test]
        fn rom_mode_always_uses_ram_bank_zero() {
            let mut cartridge = test_cartridge(None, RAM_BANK_SIZE * 4);

            cartridge.write(RAM_ENABLE_START, RAM_ENABLE_VALUE);
            cartridge.write(BANK_HIGH_START, 2);
            cartridge.write(CARTRIDGE_RAM_START, 0x77);
            cartridge.write(BANK_HIGH_START, 0);

            assert_eq!(cartridge.read(CARTRIDGE_RAM_START), 0x77);
        }
    }

    mod header_selection {
        use super::*;

        #[test]
        fn select_ram_size_maps_header_codes() {
            let codes = [
                (0x00, 0),
                (0x01, RAM_BANK_SIZE / 4),
                (0x02, RAM_BANK_SIZE),
                (0x03, RAM_BANK_SIZE * 4),
                (0x04, RAM_BANK_SIZE * 16),
                (0x05, RAM_BANK_SIZE * 8),
                (0xFF, 0),
            ];

            for (code, expected) in codes {
                assert_eq!(select_ram_size(code), expected, "code {code:#04X}");
            }
        }

        #[test]
        fn select_mbc_maps_supported_types_and_rejects_others() {
            for code in [
                ROM_ONLY, 0x01, 0x02, 0x03, 0x05, 0x06, 0x11, 0x12, 0x13, 0x19, 0x1A, 0x1B, 0x1C,
                0x1D, 0x1E,
            ] {
                assert!(
                    select_mbc(code, RAM_BANK_SIZE).is_ok(),
                    "type {code:#04X} should be supported"
                );
            }

            for code in [0x03, 0x06, 0x13, 0x1B, 0x1E] {
                assert!(select_mbc(code, RAM_BANK_SIZE).unwrap().has_battery());
            }
            for code in [0x00, 0x01, 0x02, 0x05, 0x11, 0x12, 0x19] {
                assert!(!select_mbc(code, RAM_BANK_SIZE).unwrap().has_battery());
            }

            for code in [0x0F, 0x10, 0x20, 0x22, 0xFF] {
                let error = select_mbc(code, RAM_BANK_SIZE)
                    .err()
                    .expect("unsupported type must fail");
                assert_eq!(error.kind(), io::ErrorKind::InvalidData);
            }
        }
    }

    mod from_file {
        use super::*;

        #[test]
        fn loads_rom_and_title_from_file() {
            let mut rom = header_rom(0x01, 0x02);
            rom[0x134..0x134 + 7].copy_from_slice(b"KANIBOY");
            let file = TempRom::new("loads", &rom);

            let cartridge = Cartridge::from_file(file.path()).unwrap();

            assert_eq!(cartridge.get_title(), "KANIBOY");
            assert_eq!(cartridge.read(CARTRIDGE_ROM_START), pattern(0));
            assert_eq!(cartridge.read(0x4000), pattern(0x4000));
        }

        #[test]
        fn rejects_too_small_rom_missing_file_and_unsupported_type() {
            let small = TempRom::new("small", &[0; RAM_SIZE_CODE_ADDRESS]);
            let error = Cartridge::from_file(small.path()).err().unwrap();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData);

            let missing = std::env::temp_dir()
                .join(format!("kaniboy_cart_{}_missing.gb", std::process::id()));
            let error = Cartridge::from_file(missing).err().unwrap();
            assert_eq!(error.kind(), io::ErrorKind::NotFound);

            let unsupported = TempRom::new("unsupported", &header_rom(0x0F, 0x02));
            let error = Cartridge::from_file(unsupported.path()).err().unwrap();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        }

        #[test]
        fn loads_existing_save_and_rejects_wrong_size_save() {
            let rom = header_rom(0x03, 0x02); // MBC1 + RAM + battery, 8 KiB RAM
            let file = TempRom::new("load_save", &rom);
            let save_data: Vec<u8> = (0..RAM_BANK_SIZE).map(|i| pattern(i)).collect();
            fs::write(file.save_path(), &save_data).unwrap();

            let mut cartridge = Cartridge::from_file(file.path()).unwrap();
            cartridge.write(RAM_ENABLE_START, RAM_ENABLE_VALUE);
            assert_eq!(cartridge.read(CARTRIDGE_RAM_START), save_data[0]);
            assert_eq!(
                cartridge.read(CARTRIDGE_RAM_END),
                save_data[RAM_BANK_SIZE - 1]
            );

            fs::write(file.save_path(), &save_data[..RAM_BANK_SIZE - 1]).unwrap();
            let error = Cartridge::from_file(file.path()).err().unwrap();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        }

        #[test]
        fn battery_save_roundtrip_and_skips_non_battery() {
            let file = TempRom::new("roundtrip", &header_rom(0x03, 0x02));
            let mut cartridge = Cartridge::from_file(file.path()).unwrap();
            cartridge.write(RAM_ENABLE_START, RAM_ENABLE_VALUE);
            cartridge.write(CARTRIDGE_RAM_START, 0x5A);
            cartridge.write(CARTRIDGE_RAM_END, 0xA5);
            cartridge.save().unwrap();

            let saved = fs::read(file.save_path()).unwrap();
            assert_eq!(saved.len(), RAM_BANK_SIZE);
            assert_eq!(saved[0], 0x5A);
            assert_eq!(saved[RAM_BANK_SIZE - 1], 0xA5);

            let reloaded = Cartridge::from_file(file.path()).unwrap();
            assert_eq!(reloaded.get_title(), "UNTITLED");
            let mut reloaded = reloaded;
            reloaded.write(RAM_ENABLE_START, RAM_ENABLE_VALUE);
            assert_eq!(reloaded.read(CARTRIDGE_RAM_START), 0x5A);
            assert_eq!(reloaded.read(CARTRIDGE_RAM_END), 0xA5);

            let no_battery = TempRom::new("no_battery", &header_rom(0x02, 0x02));
            Cartridge::from_file(no_battery.path())
                .unwrap()
                .save()
                .unwrap();
            assert!(!no_battery.save_path().exists());

            test_cartridge(None, RAM_BANK_SIZE).save().unwrap();
        }
    }
}
