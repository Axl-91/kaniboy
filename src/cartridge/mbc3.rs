//! MBC3 memory bank controller.
//!
//! Control registers:
//!
//! | Range | Effect |
//! |---|---|
//! | `$0000..=$1FFF` | RAM/RTC enable when `(value & 0x0F) == 0x0A` |
//! | `$2000..=$3FFF` | 7-bit ROM bank; `0` is remapped to `1` |
//! | `$4000..=$5FFF` | RAM bank (`0..=3`) or RTC register select |
//! | `$6000..=$7FFF` | RTC latch (ignored) |
//!
//! RTC registers and latching, as well as cartridge type codes `0x0F`/`0x10`
//! (MBC3+TIMER), are not implemented. RAM accesses outside the installed RAM
//! size return `0xFF` / are ignored rather than mirroring.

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

const ROM_BANK_SELECT_START: u16 = 0x2000;
const ROM_BANK_SELECT_END: u16 = 0x3FFF;

const RAM_BANK_SELECT_START: u16 = 0x4000;
const RAM_BANK_SELECT_END: u16 = 0x5FFF;

const RAM_ENABLE_VALUE: u8 = 0x0A;
const ROM_BANK_MASK: u8 = 0x7F;

const DEFAULT_ROM_BANK: u8 = 1;
const DEFAULT_RAM_BANK: u8 = 0;

const LAST_RAM_BANK: u8 = 3;

const RAM_ADDRESS_END: u16 = 0xBFFF;
const DISABLED_RAM_VALUE: u8 = 0xFF;

/// An MBC3 controller with optional battery-backed external RAM.
pub struct Mbc3 {
    has_battery: bool,
    rom_bank: u8,
    ram_bank: u8,
    ram_enabled: bool,
    ram: Vec<u8>,
}

impl Mbc3 {
    /// Creates an MBC3 with the RAM size specified by the cartridge header.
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

    /// Computes the physical RAM index, or `None` if no RAM is installed,
    /// the selected bank is above 3, or the address exceeds the RAM size.
    fn get_ram_offset(&self, address: u16) -> Option<usize> {
        if self.ram.is_empty() || self.ram_bank > LAST_RAM_BANK {
            return None;
        }

        let address_offset = (address - CARTRIDGE_RAM_START) as usize;
        let bank_offset = self.ram_bank as usize * RAM_BANK_SIZE;
        let ram_address = bank_offset + address_offset;

        (ram_address < self.ram.len()).then_some(ram_address)
    }
}

impl Mbc for Mbc3 {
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

    /// Updates the MBC3 registers.
    fn write(&mut self, address: u16, value: u8) {
        match address {
            RAM_ENABLE_START..=RAM_ENABLE_END => {
                self.ram_enabled = (value & 0x0F) == RAM_ENABLE_VALUE;
            }

            ROM_BANK_SELECT_START..=ROM_BANK_SELECT_END => {
                let bank = value & ROM_BANK_MASK;

                self.rom_bank = if bank == 0 { DEFAULT_ROM_BANK } else { bank };
            }

            RAM_BANK_SELECT_START..=RAM_BANK_SELECT_END => {
                self.ram_bank = value;
            }

            // RTC latch writes are not implemented yet.
            0x6000..=0x7FFF => {}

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

impl Default for Mbc3 {
    fn default() -> Self {
        Self::new(false, RAM_BANK_SIZE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::map::CARTRIDGE_RAM_END;

    fn mbc3(ram_size: usize) -> Mbc3 {
        Mbc3::new(false, ram_size)
    }

    fn battery_mbc3(ram_size: usize) -> Mbc3 {
        Mbc3::new(true, ram_size)
    }

    fn enable_ram(mbc: &mut Mbc3) {
        mbc.write(0x0000, 0x0A);
    }

    fn assert_fixed_bank(mbc: &Mbc3) {
        assert_eq!(mbc.read(FIXED_ROM_BANK_START), 0);
        assert_eq!(mbc.read(FIXED_ROM_BANK_END), FIXED_ROM_BANK_END as usize);
    }

    fn assert_switchable_bank(mbc: &Mbc3, bank: usize) {
        assert_eq!(mbc.read(SWITCHABLE_ROM_BANK_START), ROM_BANK_SIZE * bank);
        assert_eq!(
            mbc.read(SWITCHABLE_ROM_BANK_END),
            ROM_BANK_SIZE * bank + ROM_BANK_SIZE - 1
        );
    }

    #[test]
    fn default_starts_with_rom_bank_1_and_disabled_ram() {
        let mbc = Mbc3::default();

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
        Mbc3::default().read(CARTRIDGE_RAM_END + 1);
    }

    #[test]
    fn control_registers_span_their_full_windows() {
        let mut mbc = mbc3(RAM_BANK_SIZE * 4);

        for address in [RAM_ENABLE_START, 0x1000, RAM_ENABLE_END] {
            mbc.write(address, 0x0A);
            assert!(mbc.is_ram_enabled(), "enable at {address:#06X}");
            mbc.write(address, 0x00);
            assert!(!mbc.is_ram_enabled(), "disable at {address:#06X}");
        }

        for address in [ROM_BANK_SELECT_START, 0x3000, ROM_BANK_SELECT_END] {
            mbc.write(address, 0x05);
            assert_switchable_bank(&mbc, 5);
        }

        for address in [RAM_BANK_SELECT_START, 0x5000, RAM_BANK_SELECT_END] {
            mbc.write(address, 2);
            assert_eq!(mbc.get_ram_bank(), 2);
        }

        // RTC latch writes are ignored and must not disturb ROM/RAM banking.
        enable_ram(&mut mbc);
        mbc.write_ram(CARTRIDGE_RAM_START, 0x5A);
        for address in [0x6000, 0x7000, 0x7FFF] {
            mbc.write(address, 0x01);
            assert_eq!(mbc.get_ram_bank(), 2);
            assert!(mbc.is_ram_enabled());
            assert_switchable_bank(&mbc, 5);
            assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START), 0x5A);
        }
    }

    #[test]
    fn rom_bank_uses_seven_bits_and_remaps_zero_to_one() {
        for value in 0..=u8::MAX {
            let mut mbc = Mbc3::default();
            mbc.write(0x2000, value);
            let expected = match value & ROM_BANK_MASK {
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
            let mut mbc = mbc3(RAM_BANK_SIZE);
            mbc.write(0x0000, value);
            let enabled = value & 0x0F == RAM_ENABLE_VALUE;
            assert_eq!(mbc.is_ram_enabled(), enabled, "value {value:#04X}");
            assert_eq!(
                mbc.read_ram(CARTRIDGE_RAM_START),
                if enabled { 0 } else { DISABLED_RAM_VALUE }
            );
        }
    }

    #[test]
    fn ram_banks_are_independent_and_selectable() {
        let mut mbc = mbc3(RAM_BANK_SIZE * 4);
        enable_ram(&mut mbc);

        for bank in 0..4u8 {
            mbc.write(0x4000, bank);
            assert_eq!(mbc.get_ram_bank(), bank);
            mbc.write_ram(CARTRIDGE_RAM_START, 0x10 + bank);
            mbc.write_ram(CARTRIDGE_RAM_END, 0x20 + bank);
        }
        for bank in 0..4u8 {
            mbc.write(0x4000, bank);
            assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START), 0x10 + bank);
            assert_eq!(mbc.read_ram(CARTRIDGE_RAM_END), 0x20 + bank);
        }
    }

    #[test]
    fn ram_bank_values_above_three_block_ram_access() {
        let mut mbc = mbc3(RAM_BANK_SIZE * 4);
        enable_ram(&mut mbc);
        mbc.write(0x4000, 0);
        mbc.write_ram(CARTRIDGE_RAM_START, 0x42);

        // Values 0x04..=0x07 are out of range; 0x08..=0x0C select RTC registers.
        for bank in [0x04, 0x07, 0x08, 0x0C, 0xFF] {
            mbc.write(0x4000, bank);
            mbc.write_ram(CARTRIDGE_RAM_START, 0x99);
            assert_eq!(
                mbc.read_ram(CARTRIDGE_RAM_START),
                DISABLED_RAM_VALUE,
                "bank {bank:#04X}"
            );
        }

        mbc.write(0x4000, 0);
        assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START), 0x42);
    }

    #[test]
    fn ram_access_outside_installed_size_is_ignored() {
        let mut mbc = mbc3(0x100);
        enable_ram(&mut mbc);

        mbc.write_ram(CARTRIDGE_RAM_START, 0x5A);
        mbc.write_ram(CARTRIDGE_RAM_START + 0x100, 0xA5);
        assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START), 0x5A);
        assert_eq!(
            mbc.read_ram(CARTRIDGE_RAM_START + 0x100),
            DISABLED_RAM_VALUE
        );
        assert_eq!(mbc.read_ram(CARTRIDGE_RAM_END), DISABLED_RAM_VALUE);

        let mut absent = mbc3(0);
        enable_ram(&mut absent);
        absent.write_ram(CARTRIDGE_RAM_START, 0x5A);
        assert_eq!(absent.read_ram(CARTRIDGE_RAM_START), DISABLED_RAM_VALUE);
    }

    #[test]
    fn disabling_ram_preserves_its_content() {
        let mut mbc = mbc3(RAM_BANK_SIZE);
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
        let mut mbc = mbc3(RAM_BANK_SIZE);
        assert_eq!(mbc.get_save_data(), None);
        assert!(!mbc.load_save_data(&vec![0; RAM_BANK_SIZE]));

        let mut mbc = battery_mbc3(0);
        assert!(mbc.has_battery());
        assert_eq!(mbc.get_save_data(), None);
        assert!(mbc.load_save_data(&[]));

        let mut mbc = battery_mbc3(4);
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
