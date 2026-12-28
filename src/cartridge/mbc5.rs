//! MBC5 memory bank controller.
//!
//! Control registers:
//!
//! | Range | Effect |
//! |---|---|
//! | `$0000..=$1FFF` | RAM enable when `value == 0x0A` |
//! | `$2000..=$2FFF` | Low 8 bits of the 9-bit ROM bank |
//! | `$3000..=$3FFF` | Bit 8 of the ROM bank (`value & 0x01`) |
//! | `$4000..=$5FFF` | Low 4 bits of the RAM bank |
//!
//! ROM bank `0` is selectable (no MBC1-style remap). Unlike MBC1, RAM
//! addresses are not mirrored modulo the installed RAM size; out-of-range
//! accesses return `0xFF` / are ignored. Rumble is not modeled, though rumble
//! cartridge type codes are accepted.

use crate::{
    cartridge::mbc::Mbc,
    memory::map::{CARTRIDGE_RAM_START, RAM_BANK_SIZE, ROM_BANK_SIZE},
};

const FIXED_ROM_BANK_START: u16 = 0x0000;
const FIXED_ROM_BANK_END: u16 = 0x3FFF;

const SWITCHABLE_ROM_BANK_START: u16 = 0x4000;
const SWITCHABLE_ROM_BANK_END: u16 = 0x7FFF;

const RAM_ENABLE_START: u16 = 0x0000;
const RAM_ENABLE_END: u16 = 0x1FFF;

const ROM_BANK_LOW_START: u16 = 0x2000;
const ROM_BANK_LOW_END: u16 = 0x2FFF;

const ROM_BANK_HIGH_START: u16 = 0x3000;
const ROM_BANK_HIGH_END: u16 = 0x3FFF;

const RAM_BANK_SELECT_START: u16 = 0x4000;
const RAM_BANK_SELECT_END: u16 = 0x5FFF;

const RAM_ADDRESS_END: u16 = 0xBFFF;

const RAM_ENABLE_VALUE: u8 = 0x0A;
const ROM_BANK_LOW_MASK: u16 = 0x00FF;
const ROM_BANK_HIGH_MASK: u8 = 0x01;
const RAM_BANK_MASK: u8 = 0x0F;

const DEFAULT_ROM_BANK: u16 = 1;
const DEFAULT_RAM_BANK: u8 = 0;
const DISABLED_RAM_VALUE: u8 = 0xFF;

/// An MBC5 controller with 9-bit ROM banking and optional battery-backed RAM.
pub struct Mbc5 {
    has_battery: bool,
    rom_bank: u16,
    ram_bank: u8,
    ram_enabled: bool,
    ram: Vec<u8>,
}

impl Mbc5 {
    /// Creates a new MBC5 with ROM bank 1 selected and RAM disabled.
    pub(crate) fn new(has_battery: bool, ram_size: usize) -> Self {
        Self {
            has_battery,
            rom_bank: DEFAULT_ROM_BANK,
            ram_bank: DEFAULT_RAM_BANK,
            ram_enabled: false,
            ram: vec![0; ram_size],
        }
    }

    fn get_rom_bank_offset(&self) -> usize {
        ROM_BANK_SIZE * self.rom_bank as usize
    }

    /// Computes the physical RAM index, or `None` if no RAM is installed or
    /// the bank/address exceeds the RAM size (no mirroring).
    fn get_ram_offset(&self, address: u16) -> Option<usize> {
        if self.ram.is_empty() {
            return None;
        }

        let address_offset = (address - CARTRIDGE_RAM_START) as usize;
        let bank_offset = self.ram_bank as usize * RAM_BANK_SIZE;
        let ram_address = bank_offset + address_offset;

        (ram_address < self.ram.len()).then_some(ram_address)
    }
}

impl Mbc for Mbc5 {
    /// Translates a `$0000..=$7FFF` address into a physical ROM byte offset.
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

    /// Updates RAM enable, the split 9-bit ROM bank register, or the RAM bank.
    fn write(&mut self, address: u16, value: u8) {
        match address {
            RAM_ENABLE_START..=RAM_ENABLE_END => {
                self.ram_enabled = value == RAM_ENABLE_VALUE;
            }
            ROM_BANK_LOW_START..=ROM_BANK_LOW_END => {
                self.rom_bank = (self.rom_bank & !ROM_BANK_LOW_MASK) | value as u16;
            }
            ROM_BANK_HIGH_START..=ROM_BANK_HIGH_END => {
                let high_bit = (value & ROM_BANK_HIGH_MASK) as u16;
                self.rom_bank = (self.rom_bank & ROM_BANK_LOW_MASK) | (high_bit << 8);
            }
            RAM_BANK_SELECT_START..=RAM_BANK_SELECT_END => {
                self.ram_bank = value & RAM_BANK_MASK;
            }
            _ => {}
        }
    }

    /// Reads external RAM, returning `0xFF` when disabled or out of range.
    fn read_ram(&self, address: u16) -> u8 {
        if !self.ram_enabled || !(CARTRIDGE_RAM_START..=RAM_ADDRESS_END).contains(&address) {
            return DISABLED_RAM_VALUE;
        }

        match self.get_ram_offset(address) {
            Some(offset) => self.ram[offset],
            None => DISABLED_RAM_VALUE,
        }
    }

    /// Writes external RAM; ignored when disabled or out of range.
    fn write_ram(&mut self, address: u16, value: u8) {
        if !self.ram_enabled || !(CARTRIDGE_RAM_START..=RAM_ADDRESS_END).contains(&address) {
            return;
        }

        if let Some(offset) = self.get_ram_offset(address) {
            self.ram[offset] = value;
        }
    }

    fn has_battery(&self) -> bool {
        self.has_battery
    }

    fn is_ram_enabled(&self) -> bool {
        self.ram_enabled
    }

    fn get_ram_bank(&self) -> u8 {
        self.ram_bank
    }

    /// Returns a copy of external RAM if the cartridge has a battery.
    fn get_save_data(&self) -> Option<Vec<u8>> {
        if !self.has_battery || self.ram.is_empty() {
            return None;
        }

        Some(self.ram.clone())
    }

    /// Loads a save file whose length matches the installed RAM exactly.
    fn load_save_data(&mut self, data: &[u8]) -> bool {
        if !self.has_battery || data.len() != self.ram.len() {
            return false;
        }

        self.ram.copy_from_slice(data);
        true
    }
}

impl Default for Mbc5 {
    fn default() -> Self {
        Self::new(false, RAM_BANK_SIZE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::map::CARTRIDGE_RAM_END;

    fn mbc5(ram_size: usize) -> Mbc5 {
        Mbc5::new(false, ram_size)
    }

    fn battery_mbc5(ram_size: usize) -> Mbc5 {
        Mbc5::new(true, ram_size)
    }

    fn enable_ram(mbc: &mut Mbc5) {
        mbc.write(0x0000, 0x0A);
    }

    fn select_rom_bank(mbc: &mut Mbc5, bank: u16) {
        mbc.write(0x2000, bank as u8);
        mbc.write(0x3000, (bank >> 8) as u8);
    }

    fn assert_fixed_bank(mbc: &Mbc5) {
        assert_eq!(mbc.read(FIXED_ROM_BANK_START), 0);
        assert_eq!(mbc.read(FIXED_ROM_BANK_END), FIXED_ROM_BANK_END as usize);
    }

    fn assert_switchable_bank(mbc: &Mbc5, bank: usize) {
        assert_eq!(mbc.read(SWITCHABLE_ROM_BANK_START), ROM_BANK_SIZE * bank);
        assert_eq!(
            mbc.read(SWITCHABLE_ROM_BANK_END),
            ROM_BANK_SIZE * bank + ROM_BANK_SIZE - 1
        );
    }

    #[test]
    fn default_starts_with_rom_bank_1_and_disabled_ram() {
        let mbc = Mbc5::default();

        assert_fixed_bank(&mbc);
        assert_switchable_bank(&mbc, 1);
        assert!(!mbc.has_battery());
        assert!(!mbc.is_ram_enabled());
        assert_eq!(mbc.get_ram_bank(), 0);
        assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START), DISABLED_RAM_VALUE);
    }

    #[test]
    #[should_panic(expected = "Invalid cartridge address")]
    fn rejects_out_of_range_rom_address() {
        Mbc5::default().read(CARTRIDGE_RAM_END + 1);
    }

    #[test]
    fn control_registers_span_their_full_windows() {
        let mut mbc = mbc5(RAM_BANK_SIZE * 4);

        for address in [RAM_ENABLE_START, 0x1000, RAM_ENABLE_END] {
            mbc.write(address, 0x0A);
            assert!(mbc.is_ram_enabled(), "enable at {address:#06X}");
            mbc.write(address, 0x00);
            assert!(!mbc.is_ram_enabled(), "disable at {address:#06X}");
        }

        for address in [ROM_BANK_LOW_START, 0x2800, ROM_BANK_LOW_END] {
            mbc.write(address, 0x34);
            assert_switchable_bank(&mbc, 0x34);
        }

        for address in [ROM_BANK_HIGH_START, 0x3800, ROM_BANK_HIGH_END] {
            mbc.write(address, 0x01);
            assert_switchable_bank(&mbc, 0x134); // high bit already set
            mbc.write(address, 0x00);
            assert_switchable_bank(&mbc, 0x34);
        }
        mbc.write(ROM_BANK_HIGH_START, 0x01);

        for address in [RAM_BANK_SELECT_START, 0x5000, RAM_BANK_SELECT_END] {
            mbc.write(address, 2);
            assert_eq!(mbc.get_ram_bank(), 2, "RAM bank at {address:#06X}");
        }
        assert_fixed_bank(&mbc);
    }

    #[test]
    fn ninth_rom_bank_bit_uses_only_bit_zero_and_keeps_low_bits() {
        // Bank 0 is selectable on MBC5; high bit selects banks 0x100..=0x1FF.
        for low in [0x00, 0x01, 0x55, 0xFF] {
            for (high_value, high_bit) in [(0x00, 0), (0x01, 1), (0xFE, 0), (0xFF, 1)] {
                let mut mbc = Mbc5::default();
                mbc.write(0x2000, low);
                mbc.write(0x3000, high_value);
                assert_switchable_bank(&mbc, (high_bit << 8) | low as usize);
                assert_fixed_bank(&mbc);
            }
        }

        let mut mbc = Mbc5::default();
        select_rom_bank(&mut mbc, 0x1AB);
        mbc.write(0x2000, 0x10); // changing low bits preserves bit 8
        assert_switchable_bank(&mbc, 0x110);
        mbc.write(0x3000, 0x00); // clearing bit 8 preserves low bits
        assert_switchable_bank(&mbc, 0x10);
    }

    #[test]
    fn ram_enable_requires_exact_value_0x0a() {
        for value in 0..=u8::MAX {
            let mut mbc = mbc5(RAM_BANK_SIZE);
            mbc.write(0x0000, value);
            let enabled = value == 0x0A;
            assert_eq!(mbc.is_ram_enabled(), enabled, "value {value:#04X}");
            assert_eq!(
                mbc.read_ram(CARTRIDGE_RAM_START),
                if enabled { 0 } else { DISABLED_RAM_VALUE }
            );
        }
    }

    #[test]
    fn ram_bank_uses_lower_four_bits_and_banks_are_independent() {
        let mut mbc = mbc5(RAM_BANK_SIZE * 16);
        enable_ram(&mut mbc);

        for value in 0..=u8::MAX {
            let bank = value & 0x0F;
            mbc.write(0x4000, value);
            assert_eq!(mbc.get_ram_bank(), bank, "value {value:#04X}");
            mbc.write_ram(CARTRIDGE_RAM_START, 0x10 + bank);
            assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START), 0x10 + bank);
        }

        for bank in 0..16u8 {
            mbc.write(0x4000, bank);
            assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START), 0x10 + bank);
            assert_eq!(mbc.read_ram(CARTRIDGE_RAM_END), 0);
        }
    }

    #[test]
    fn ram_access_outside_installed_size_is_ignored() {
        let mut mbc = mbc5(0x100);
        enable_ram(&mut mbc);

        mbc.write_ram(CARTRIDGE_RAM_START, 0x5A);
        mbc.write_ram(CARTRIDGE_RAM_START + 0x100, 0xA5);
        assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START), 0x5A);
        assert_eq!(
            mbc.read_ram(CARTRIDGE_RAM_START + 0x100),
            DISABLED_RAM_VALUE
        );
        assert_eq!(mbc.read_ram(CARTRIDGE_RAM_END), DISABLED_RAM_VALUE);

        mbc.write(0x4000, 1); // bank 1 is beyond installed RAM
        assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START), DISABLED_RAM_VALUE);
        mbc.write_ram(CARTRIDGE_RAM_START, 0x33);
        mbc.write(0x4000, 0);
        assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START), 0x5A);

        let mut absent = mbc5(0);
        enable_ram(&mut absent);
        absent.write_ram(CARTRIDGE_RAM_START, 0x5A);
        assert_eq!(absent.read_ram(CARTRIDGE_RAM_START), DISABLED_RAM_VALUE);
    }

    #[test]
    fn disabling_ram_preserves_its_content() {
        let mut mbc = mbc5(RAM_BANK_SIZE);
        mbc.write_ram(CARTRIDGE_RAM_START, 0x42); // ignored while disabled
        enable_ram(&mut mbc);
        mbc.write_ram(CARTRIDGE_RAM_START, 0x42);

        mbc.write(0x0000, 0x00);
        assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START), DISABLED_RAM_VALUE);
        enable_ram(&mut mbc);
        assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START), 0x42);
    }

    #[test]
    fn save_data_requires_battery_and_exact_ram_size() {
        let mut mbc = mbc5(RAM_BANK_SIZE);
        assert_eq!(mbc.get_save_data(), None);
        assert!(!mbc.load_save_data(&vec![0; RAM_BANK_SIZE]));

        let mut mbc = battery_mbc5(0);
        assert!(mbc.has_battery());
        assert_eq!(mbc.get_save_data(), None);
        assert!(mbc.load_save_data(&[]));

        let mut mbc = battery_mbc5(4);
        assert_eq!(mbc.get_save_data(), Some(vec![0; 4]));
        assert!(!mbc.load_save_data(&[1, 2, 3]));
        assert!(!mbc.load_save_data(&[1, 2, 3, 4, 5]));
        assert!(mbc.load_save_data(&[0xAA, 0xBB, 0xCC, 0xDD]));

        enable_ram(&mut mbc);
        assert_eq!(
            [0, 1, 2, 3].map(|i| mbc.read_ram(CARTRIDGE_RAM_START + i)),
            [0xAA, 0xBB, 0xCC, 0xDD]
        );
        assert_eq!(mbc.get_save_data(), Some(vec![0xAA, 0xBB, 0xCC, 0xDD]));
    }
}
