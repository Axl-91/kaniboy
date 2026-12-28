//! MBC1 memory bank controller.
//!
//! Control registers:
//!
//! | Range | Effect |
//! |---|---|
//! | `$0000..=$1FFF` | RAM enable when `(value & 0x0F) == 0x0A` |
//! | `$2000..=$3FFF` | Low 5 bits of the ROM bank; `0` is remapped to `1` |
//! | `$4000..=$5FFF` | High 2 bits of the bank number |
//! | `$6000..=$7FFF` | Banking mode: bit 0 = `0` ROM mode, `1` RAM mode |
//!
//! In ROM mode, `$0000..=$3FFF` is fixed to bank 0 and RAM stays on bank 0;
//! in RAM mode, the high 2 bits select the fixed ROM bank and the RAM bank.
//! RAM addresses wrap modulo the actual installed RAM size.

use crate::{
    cartridge::mbc::Mbc,
    memory::map::{CARTRIDGE_RAM_START, RAM_BANK_SIZE, ROM_BANK_SIZE},
};

// Addresses ranges for read
const FIXED_ROM_BANK_START: u16 = 0x0000;
const FIXED_ROM_BANK_END: u16 = 0x3FFF;

const SWITCHABLE_ROM_BANK_START: u16 = 0x4000;
const SWITCHABLE_ROM_BANK_END: u16 = 0x7FFF;

// MBC1 control ranges
pub(crate) const RAM_ENABLE_START: u16 = 0x0000;
pub(crate) const RAM_ENABLE_END: u16 = 0x1FFF;

const ROM_BANK_LOW_START: u16 = 0x2000;
const ROM_BANK_LOW_END: u16 = 0x3FFF;

pub(crate) const BANK_HIGH_START: u16 = 0x4000;
pub(crate) const BANK_HIGH_END: u16 = 0x5FFF;

pub(crate) const BANKING_MODE_START: u16 = 0x6000;
pub(crate) const BANKING_MODE_END: u16 = 0x7FFF;

pub(crate) const RAM_ENABLE_VALUE: u8 = 0x0A;

/// MBC1 banking mode, selected by bit 0 of `$6000..=$7FFF`.
enum BankingMode {
    Rom,
    Ram,
}

/// An MBC1 controller with optional battery-backed external RAM.
pub struct Mbc1 {
    has_battery: bool,
    rom_bank_low: u8,
    bank_high: u8,
    ram_enabled: bool,
    banking_mode: BankingMode,
    ram: Vec<u8>,
}

impl Mbc1 {
    /// Creates a new MBC1 with ROM banking mode and the default ROM bank selected.
    pub(crate) fn new(has_battery: bool, ram_size: usize) -> Self {
        Self {
            has_battery,
            rom_bank_low: 1,
            bank_high: 0,
            ram_enabled: false,
            banking_mode: BankingMode::Rom,
            ram: vec![0; ram_size],
        }
    }

    /// Computes byte offsets for the fixed (`$0000..=$3FFF`) and switchable
    /// (`$4000..=$7FFF`) ROM windows, taking the banking mode into account.
    fn get_rom_offsets(&self) -> (usize, usize) {
        let high_bits = self.bank_high << 5;
        let low_bits = self.rom_bank_low;

        let fixed_offset = match self.banking_mode {
            BankingMode::Rom => 0,
            BankingMode::Ram => high_bits as usize,
        };
        let switchable_offset = (high_bits | low_bits) as usize;

        (
            ROM_BANK_SIZE * fixed_offset,
            ROM_BANK_SIZE * switchable_offset,
        )
    }
}

impl Mbc for Mbc1 {
    /// Translates a cartridge address into a physical ROM address.
    fn read(&self, address: u16) -> usize {
        match address {
            FIXED_ROM_BANK_START..=FIXED_ROM_BANK_END => {
                let (init_bank, _) = self.get_rom_offsets();
                init_bank + address as usize
            }
            SWITCHABLE_ROM_BANK_START..=SWITCHABLE_ROM_BANK_END => {
                let (_, init_address) = self.get_rom_offsets();
                let offset = address - SWITCHABLE_ROM_BANK_START;
                init_address + offset as usize
            }
            _ => unreachable!("Invalid cartridge address: {address:#06X}"),
        }
    }

    /// Updates the MBC1 state according to a cartridge control write.
    fn write(&mut self, address: u16, value: u8) {
        match address {
            RAM_ENABLE_START..=RAM_ENABLE_END => {
                // We check for the lower 4 bits
                self.ram_enabled = (value & 0x0F) == RAM_ENABLE_VALUE;
            }

            ROM_BANK_LOW_START..=ROM_BANK_LOW_END => {
                let bank = value & 0x1F;
                self.rom_bank_low = if bank == 0 { 1 } else { bank };
            }

            BANK_HIGH_START..=BANK_HIGH_END => {
                // We check for the lower 2 bits
                self.bank_high = value & 0x03;
            }

            BANKING_MODE_START..=BANKING_MODE_END => {
                // We check for the lower bit
                self.banking_mode = if value & 0x01 == 0 {
                    BankingMode::Rom
                } else {
                    BankingMode::Ram
                };
            }
            _ => {}
        }
    }

    /// Reads RAM from the selected bank (bank 0 in ROM mode), returning `0xFF`
    /// when RAM is disabled or absent. Addresses wrap within installed RAM.
    fn read_ram(&self, address: u16) -> u8 {
        if !self.ram_enabled || self.ram.is_empty() {
            return 0xFF;
        }

        let bank_selected = self.get_ram_bank() as usize;
        let offset = (address - CARTRIDGE_RAM_START) as usize;
        let ram_address = (bank_selected * RAM_BANK_SIZE + offset) % self.ram.len();

        self.ram[ram_address]
    }

    /// Writes RAM at the selected bank; ignored when RAM is disabled or absent.
    fn write_ram(&mut self, address: u16, value: u8) {
        if !self.ram_enabled || self.ram.is_empty() {
            return;
        }

        let bank_selected = self.get_ram_bank() as usize;
        let offset = (address - CARTRIDGE_RAM_START) as usize;
        let ram_address = (bank_selected * RAM_BANK_SIZE + offset) % self.ram.len();

        self.ram[ram_address] = value;
    }

    fn has_battery(&self) -> bool {
        self.has_battery
    }

    fn is_ram_enabled(&self) -> bool {
        self.ram_enabled
    }

    /// Returns RAM bank 0 in ROM mode, or `bank_high` in RAM mode.
    fn get_ram_bank(&self) -> u8 {
        match self.banking_mode {
            BankingMode::Rom => 0,
            BankingMode::Ram => self.bank_high,
        }
    }

    /// Returns a copy of RAM for saving if the cartridge has a battery.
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

impl Default for Mbc1 {
    fn default() -> Self {
        Self::new(false, 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::map::{CARTRIDGE_RAM_END, CARTRIDGE_RAM_START};

    fn mbc1(ram_size: usize) -> Mbc1 {
        Mbc1::new(false, ram_size)
    }

    fn battery_mbc1(ram_size: usize) -> Mbc1 {
        Mbc1::new(true, ram_size)
    }

    fn assert_fixed_bank(mbc: &Mbc1, bank: usize) {
        assert_eq!(mbc.read(FIXED_ROM_BANK_START), ROM_BANK_SIZE * bank);
        assert_eq!(
            mbc.read(FIXED_ROM_BANK_END),
            ROM_BANK_SIZE * bank + (FIXED_ROM_BANK_END - FIXED_ROM_BANK_START) as usize
        );
    }

    fn assert_switchable_bank(mbc: &Mbc1, bank: usize) {
        assert_eq!(
            mbc.read(SWITCHABLE_ROM_BANK_START),
            ROM_BANK_SIZE * bank,
            "start of switchable window"
        );
        assert_eq!(
            mbc.read(SWITCHABLE_ROM_BANK_END),
            ROM_BANK_SIZE * bank + ROM_BANK_SIZE - 1,
            "end of switchable window"
        );
    }

    #[test]
    fn default_starts_in_rom_mode_with_bank_1_and_no_ram() {
        let mbc = Mbc1::default();

        assert_fixed_bank(&mbc, 0);
        assert_switchable_bank(&mbc, 1);
        assert!(!mbc.has_battery());
        assert!(!mbc.is_ram_enabled());
        assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START), 0xFF);
    }

    #[test]
    #[should_panic(expected = "Invalid cartridge address")]
    fn rejects_out_of_range_rom_address() {
        Mbc1::default().read(CARTRIDGE_RAM_END + 1);
    }

    #[test]
    fn control_registers_span_their_full_windows() {
        let mut mbc = mbc1(RAM_BANK_SIZE * 4);

        for address in [RAM_ENABLE_START, 0x1000, RAM_ENABLE_END] {
            mbc.write(address, 0x0A);
            assert!(mbc.is_ram_enabled(), "enable at {address:#06X}");
        }
        for address in [RAM_ENABLE_START, 0x1000, RAM_ENABLE_END] {
            mbc.write(address, 0x00);
            assert!(!mbc.is_ram_enabled(), "disable at {address:#06X}");
        }

        for address in [0x2000, 0x3000, 0x3FFF] {
            mbc.write(address, 0x05);
            assert_switchable_bank(&mbc, 5);
        }

        for address in [BANK_HIGH_START, 0x5000, BANK_HIGH_END] {
            mbc.write(address, 0x02);
            assert_switchable_bank(&mbc, 0x40 | 5);
        }
        assert_fixed_bank(&mbc, 0); // ROM mode keeps fixed bank 0

        for address in [BANKING_MODE_START, 0x7000, BANKING_MODE_END] {
            mbc.write(address, 0x01);
            assert_fixed_bank(&mbc, 2 << 5);
            mbc.write(address, 0x00);
            assert_fixed_bank(&mbc, 0);
        }
    }

    #[test]
    fn rom_bank_low_masks_five_bits_and_remaps_zero_to_one() {
        let cases = [
            (0x00, 1),
            (0x01, 1),
            (0x05, 5),
            (0x1F, 31),
            (0x20, 1),
            (0x7F, 31),
            (0xA0, 1),
            (0xFF, 31),
        ];

        for (value, expected_bank) in cases {
            let mut mbc = Mbc1::default();
            mbc.write(0x2000, value);
            assert_switchable_bank(&mbc, expected_bank);
            assert_fixed_bank(&mbc, 0);
        }
    }

    #[test]
    fn bank_high_masks_two_bits_in_rom_mode() {
        let cases = [(0x00, 0), (0x01, 1), (0x03, 3), (0x04, 0), (0xFF, 3)];

        for (value, high) in cases {
            let mut mbc = Mbc1::default();
            mbc.write(0x4000, value);
            assert_switchable_bank(&mbc, (high << 5) | 1);
            assert_fixed_bank(&mbc, 0);
        }
    }

    #[test]
    fn low_bank_zero_with_high_bits_selects_high_bank_plus_one() {
        let mut mbc = Mbc1::default();
        mbc.write(0x4000, 0x03);
        mbc.write(0x2000, 0x00);
        assert_switchable_bank(&mbc, (3 << 5) | 1);
        assert_fixed_bank(&mbc, 0);

        mbc.write(0x4000, 0x00);
        assert_switchable_bank(&mbc, 1);
    }

    #[test]
    fn banking_mode_switches_fixed_rom_and_ram_banks() {
        let mut mbc = mbc1(RAM_BANK_SIZE * 4);
        mbc.write(0x2000, 0x05);
        mbc.write(0x4000, 0x02);
        mbc.write(0x0000, 0x0A);

        // ROM mode: fixed bank 0 and RAM bank 0.
        mbc.write(0x6000, 0x00);
        assert_fixed_bank(&mbc, 0);
        assert_switchable_bank(&mbc, 0x45);
        mbc.write_ram(CARTRIDGE_RAM_START, 0x11);

        // RAM mode: fixed bank 0x40 (high bits << 5) and RAM bank 2.
        mbc.write(0x6000, 0x01);
        assert_fixed_bank(&mbc, 2 << 5);
        assert_switchable_bank(&mbc, 0x45);
        assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START), 0);
        mbc.write_ram(CARTRIDGE_RAM_START, 0x22);

        mbc.write(0x6000, 0x00);
        assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START), 0x11);
        mbc.write(0x6000, 0x01);
        assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START), 0x22);
    }

    #[test]
    fn banking_mode_uses_only_bit_zero() {
        let cases = [
            (0x00, 0),
            (0x01, 32),
            (0x02, 0),
            (0x03, 32),
            (0xFE, 0),
            (0xFF, 32),
        ];

        for (value, fixed_bank) in cases {
            let mut mbc = Mbc1::default();
            mbc.write(0x4000, 0x01);
            mbc.write(0x6000, value);
            assert_fixed_bank(&mbc, fixed_bank);
        }
    }

    #[test]
    fn ram_enable_checks_only_lower_nibble() {
        for value in 0..=u8::MAX {
            let mut mbc = mbc1(RAM_BANK_SIZE);
            mbc.write(0x0000, value);
            let enabled = value & 0x0F == 0x0A;
            assert_eq!(mbc.is_ram_enabled(), enabled, "value {value:#04X}");
            assert_eq!(
                mbc.read_ram(CARTRIDGE_RAM_START),
                if enabled { 0 } else { 0xFF }
            );
        }
    }

    #[test]
    fn ram_banks_have_independent_content_in_ram_mode() {
        let mut mbc = mbc1(RAM_BANK_SIZE * 4);
        mbc.write(0x0000, 0x0A);
        mbc.write(0x6000, 0x01);

        for bank in 0..4u8 {
            mbc.write(0x4000, bank);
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
    fn ram_bank_high_bits_are_masked_to_two_bits() {
        let mut mbc = mbc1(RAM_BANK_SIZE * 4);
        mbc.write(0x0000, 0x0A);
        mbc.write(0x6000, 0x01);

        for (high_value, bank) in [
            (0x00, 0),
            (0x01, 1),
            (0x03, 3),
            (0x04, 0),
            (0x07, 3),
            (0xFF, 3),
        ] {
            mbc.write(0x4000, high_value);
            mbc.write_ram(CARTRIDGE_RAM_START, 0x5A + bank as u8);
            assert_eq!(
                mbc.read_ram(CARTRIDGE_RAM_START),
                0x5A + bank as u8,
                "high {high_value:#04X}"
            );
            mbc.write(0x4000, bank as u8);
            assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START), 0x5A + bank as u8);
        }
    }

    #[test]
    fn ram_requires_enable_and_wraps_installed_size() {
        let mut mbc = mbc1(0x100);

        assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START), 0xFF);
        mbc.write_ram(CARTRIDGE_RAM_START, 0x11);
        assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START), 0xFF);

        mbc.write(0x0000, 0x0A);
        mbc.write_ram(CARTRIDGE_RAM_START, 0x11);
        mbc.write_ram(CARTRIDGE_RAM_START + 0x100, 0x22); // wraps to offset 0
        assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START), 0x22);

        mbc.write(0x0000, 0x00);
        assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START), 0xFF);
        mbc.write(0x0000, 0x0A);
        assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START), 0x22);
    }

    #[test]
    fn absent_ram_always_reads_ff() {
        let mut mbc = mbc1(0);
        mbc.write(0x0000, 0x0A);
        mbc.write_ram(CARTRIDGE_RAM_START, 0x5A);

        assert!(mbc.is_ram_enabled());
        assert_eq!(mbc.read_ram(CARTRIDGE_RAM_START), 0xFF);
    }

    #[test]
    fn save_data_requires_battery_and_exact_ram_size() {
        let mut mbc = mbc1(RAM_BANK_SIZE);
        assert!(!mbc.has_battery());
        assert_eq!(mbc.get_save_data(), None);
        assert!(!mbc.load_save_data(&vec![0; RAM_BANK_SIZE]));

        let mut mbc = battery_mbc1(0);
        assert!(mbc.has_battery());
        assert_eq!(mbc.get_save_data(), None);
        assert!(mbc.load_save_data(&[])); // empty save matches empty RAM

        let mut mbc = battery_mbc1(4);
        assert_eq!(mbc.get_save_data(), Some(vec![0; 4]));
        assert!(!mbc.load_save_data(&[1, 2, 3]));
        assert!(!mbc.load_save_data(&[1, 2, 3, 4, 5]));
        assert!(mbc.load_save_data(&[0xAA, 0xBB, 0xCC, 0xDD]));

        mbc.write(0x0000, 0x0A);
        assert_eq!(
            [0, 1, 2, 3].map(|i| mbc.read_ram(CARTRIDGE_RAM_START + i)),
            [0xAA, 0xBB, 0xCC, 0xDD]
        );
        assert_eq!(mbc.get_save_data(), Some(vec![0xAA, 0xBB, 0xCC, 0xDD]));
    }
}
