//! MBC2 memory bank controller.
//!
//! Unlike other MBCs, MBC2 control registers are selected by address bit 8
//! within `$0000..=$3FFF`: writes with A8 clear enable RAM (`(value & 0x0F)
//! == 0x0A`), and writes with A8 set select the 4-bit ROM bank (`0` is
//! remapped to `1`).
//!
//! MBC2 has 512 bytes of built-in 4-bit RAM mirrored across `$A000..=$BFFF`.
//! Only the low nibble is stored; reads return `0xF0 | nibble` when enabled
//! and `0xFF` when disabled.

use crate::{cartridge::mbc::Mbc, memory::map::ROM_BANK_SIZE};

const FIXED_ROM_BANK_START: u16 = 0x0000;
const FIXED_ROM_BANK_END: u16 = 0x3FFF;

const SWITCHABLE_ROM_BANK_START: u16 = 0x4000;
const SWITCHABLE_ROM_BANK_END: u16 = 0x7FFF;

const CONTROL_START: u16 = 0x0000;
const CONTROL_END: u16 = 0x3FFF;
const ADDRESS_BIT_8: u16 = 0x0100;

const RAM_ENABLE_VALUE: u8 = 0x0A;

const ROM_BANK_MASK: u8 = 0x0F;
const RAM_ADDRESS_MASK: u16 = 0x01FF;
const RAM_VALUE_MASK: u8 = 0x0F;
const RAM_READ_MASK: u8 = 0xF0;

const DEFAULT_ROM_BANK: u8 = 1;
const RAM_SIZE: usize = 0x0200;

/// An MBC2 controller with built-in 512×4-bit RAM and optional battery.
pub struct Mbc2 {
    has_battery: bool,
    rom_bank: u8,
    ram_enabled: bool,
    ram: [u8; RAM_SIZE],
}

impl Mbc2 {
    /// Creates a new MBC2 with RAM disabled and ROM bank 1 selected.
    pub(crate) fn new(has_battery: bool) -> Self {
        Self {
            has_battery,
            rom_bank: DEFAULT_ROM_BANK,
            ram_enabled: false,
            ram: [0; RAM_SIZE],
        }
    }

    fn get_rom_bank_offset(&self) -> usize {
        ROM_BANK_SIZE * self.rom_bank as usize
    }
}

impl Mbc for Mbc2 {
    /// Translates a cartridge address into a physical ROM address.
    fn read(&self, address: u16) -> usize {
        match address {
            FIXED_ROM_BANK_START..=FIXED_ROM_BANK_END => address as usize,

            SWITCHABLE_ROM_BANK_START..=SWITCHABLE_ROM_BANK_END => {
                let offset = address - SWITCHABLE_ROM_BANK_START;

                self.get_rom_bank_offset() + offset as usize
            }

            _ => unreachable!("Invalid cartridge address: {address:#06X}"),
        }
    }

    /// Updates RAM enable or the 4-bit ROM bank based on address bit 8.
    fn write(&mut self, address: u16, value: u8) {
        match address {
            CONTROL_START..=CONTROL_END if address & ADDRESS_BIT_8 == 0 => {
                self.ram_enabled = (value & 0x0F) == RAM_ENABLE_VALUE;
            }

            CONTROL_START..=CONTROL_END if address & ADDRESS_BIT_8 != 0 => {
                self.write_rom_bank(value);
            }

            _ => {}
        }
    }

    /// Reads a 4-bit nibble mirrored every 512 bytes, with upper bits set;
    /// returns `0xFF` when RAM is disabled.
    fn read_ram(&self, address: u16) -> u8 {
        if !self.ram_enabled {
            return 0xFF;
        }

        let index = (address & RAM_ADDRESS_MASK) as usize;
        RAM_READ_MASK | (self.ram[index] & RAM_VALUE_MASK)
    }

    /// Stores the low nibble of `value` at the mirrored 512-byte RAM index.
    fn write_ram(&mut self, address: u16, value: u8) {
        if !self.ram_enabled {
            return;
        }

        let index = (address & RAM_ADDRESS_MASK) as usize;
        self.ram[index] = value & RAM_VALUE_MASK;
    }

    fn has_battery(&self) -> bool {
        self.has_battery
    }

    fn is_ram_enabled(&self) -> bool {
        self.ram_enabled
    }

    fn get_ram_bank(&self) -> u8 {
        0
    }

    /// Returns all 512 bytes of internal RAM if the cartridge has a battery.
    fn get_save_data(&self) -> Option<Vec<u8>> {
        if !self.has_battery || self.ram.is_empty() {
            return None;
        }

        Some(self.ram.to_vec().clone())
    }

    /// Loads a 512-byte save file into internal RAM.
    fn load_save_data(&mut self, data: &[u8]) -> bool {
        if !self.has_battery || data.len() != self.ram.len() {
            return false;
        }

        self.ram.copy_from_slice(data);
        true
    }
}

impl Mbc2 {
    fn write_rom_bank(&mut self, value: u8) {
        let bank = value & ROM_BANK_MASK;

        self.rom_bank = if bank == 0 { DEFAULT_ROM_BANK } else { bank };
    }
}

impl Default for Mbc2 {
    fn default() -> Self {
        Self::new(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::map::{CARTRIDGE_RAM_END, CARTRIDGE_RAM_START};

    fn assert_fixed_bank(mbc: &Mbc2) {
        assert_eq!(mbc.read(FIXED_ROM_BANK_START), 0);
        assert_eq!(mbc.read(FIXED_ROM_BANK_END), FIXED_ROM_BANK_END as usize);
    }

    fn assert_switchable_bank(mbc: &Mbc2, bank: usize) {
        assert_eq!(mbc.read(SWITCHABLE_ROM_BANK_START), ROM_BANK_SIZE * bank);
        assert_eq!(
            mbc.read(SWITCHABLE_ROM_BANK_END),
            ROM_BANK_SIZE * bank + ROM_BANK_SIZE - 1
        );
    }

    #[test]
    fn default_starts_with_bank_1_and_disabled_ram() {
        let mbc = Mbc2::default();

        assert_fixed_bank(&mbc);
        assert_switchable_bank(&mbc, 1);
        assert!(!mbc.has_battery());
        assert!(!mbc.is_ram_enabled());
        assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START), 0xFF);
        assert_eq!(mbc.get_ram_bank(), 0);
    }

    #[test]
    #[should_panic(expected = "Invalid cartridge address")]
    fn rejects_out_of_range_rom_address() {
        Mbc2::default().read(CARTRIDGE_RAM_END + 1);
    }

    #[test]
    fn control_writes_are_decoded_by_address_bit_8() {
        let mut mbc = Mbc2::default();

        // A8 = 0 enables/disables RAM regardless of the other address bits.
        for address in [0x0000, 0x00FF, 0x0200, 0x3EFF] {
            mbc.write(address, 0x5A);
            assert!(mbc.is_ram_enabled(), "enable at {address:#06X}");
            mbc.write(address, 0x00);
            assert!(!mbc.is_ram_enabled(), "disable at {address:#06X}");
        }

        // A8 = 1 selects the ROM bank regardless of the other address bits.
        for address in [0x0100, 0x01FF, 0x0300, 0x3FFF] {
            mbc.write(address, 0x07);
            assert_switchable_bank(&mbc, 7);
            assert_fixed_bank(&mbc);
            assert!(
                !mbc.is_ram_enabled(),
                "bank write must not affect RAM enable"
            );
        }

        // Writes in the switchable window are ignored by the controller.
        mbc.write(0x0000, 0x0A);
        mbc.write(SWITCHABLE_ROM_BANK_START, 0x0F);
        mbc.write(SWITCHABLE_ROM_BANK_END, 0x00);
        assert_switchable_bank(&mbc, 7);
        assert!(mbc.is_ram_enabled());
    }

    #[test]
    fn rom_bank_uses_lower_four_bits_and_remaps_zero_to_one() {
        for value in 0..=u8::MAX {
            let mut mbc = Mbc2::default();
            mbc.write(0x0100, value);
            let expected = match value & 0x0F {
                0 => 1,
                bank => bank,
            };
            assert_switchable_bank(&mbc, expected as usize);
            assert_fixed_bank(&mbc);
        }
    }

    #[test]
    fn ram_enable_checks_only_lower_nibble() {
        for value in 0..=u8::MAX {
            let mut mbc = Mbc2::default();
            mbc.write(0x0000, value);
            let enabled = value & 0x0F == 0x0A;
            assert_eq!(mbc.is_ram_enabled(), enabled, "value {value:#04X}");
            assert_eq!(
                mbc.read_ram(CARTRIDGE_RAM_START),
                if enabled { 0xF0 } else { 0xFF }
            );
        }
    }

    #[test]
    fn ram_stores_low_nibble_and_mirrors_every_512_bytes() {
        let mut mbc = Mbc2::default();

        mbc.write_ram(CARTRIDGE_RAM_START, 0xAB); // ignored while disabled
        assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START), 0xFF);

        mbc.write(0x0000, 0x0A);
        mbc.write_ram(CARTRIDGE_RAM_START, 0xAB);
        assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START), 0xFB);
        assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START + 0x1FF), 0xF0);

        // Aliases every 0x200 bytes across the 8 KiB RAM window.
        for offset in [0x200, 0x400, 0x1E00] {
            assert_eq!(
                mbc.read_ram(CARTRIDGE_RAM_START + offset),
                0xFB,
                "alias {offset:#06X}"
            );
        }
        mbc.write_ram(CARTRIDGE_RAM_START + 0x200, 0x04);
        assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START), 0xF4);

        mbc.write(0x0000, 0x00);
        assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START), 0xFF);
        mbc.write(0x0000, 0x0A);
        assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START), 0xF4);
    }

    #[test]
    fn save_data_requires_battery_and_exact_512_bytes() {
        let mut mbc = Mbc2::default();
        assert_eq!(mbc.get_save_data(), None);
        assert!(!mbc.load_save_data(&[0; RAM_SIZE]));

        let mut mbc = Mbc2::new(true);
        assert!(mbc.has_battery());
        assert_eq!(mbc.get_save_data(), Some(vec![0; RAM_SIZE]));
        assert!(!mbc.load_save_data(&[0; RAM_SIZE - 1]));
        assert!(!mbc.load_save_data(&[0; RAM_SIZE + 1]));

        let mut data = vec![0; RAM_SIZE];
        data[0] = 0x0A;
        data[RAM_SIZE - 1] = 0x0F;
        assert!(mbc.load_save_data(&data));
        assert_eq!(mbc.get_save_data(), Some(data));

        mbc.write(0x0000, 0x0A);
        assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START), 0xFA);
        assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START + 0x1FF), 0xFF);
    }
}
