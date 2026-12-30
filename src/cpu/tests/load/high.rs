use super::*;

use crate::memory::map::{HRAM_END, HRAM_START};

// These tests use HRAM only because they verify the load instructions,
// not the specific behavior of I/O registers. Other high-memory addresses
// may have register-specific read/write behavior that belongs to separate tests.
const HRAM_OFFSETS: [u8; 4] = [
    (HRAM_START - 0xFF00) as u8,
    0x90,
    0xA5,
    (HRAM_END - 0xFF00) as u8,
];

const HIGH_ADDRESS_T_CYCLES: u8 = 12;
const HIGH_REGISTER_T_CYCLES: u8 = 8;

fn high_address(offset: u8) -> u16 {
    0xFF00 | u16::from(offset)
}

#[test]
fn load8_high_address_immediate_reads_and_writes_expected_bytes() {
    for offset in HRAM_OFFSETS {
        let address = high_address(offset);

        for value in TEST_VALUES_8 {
            for flag_value in [false, true] {
                let context = format!("offset {offset:#04x} value {value:#04x}");

                // LDH (a8),A: stores A at $FF00+a8.
                let mut cpu = create_cpu(0xE0, Some(offset), None);
                cpu.registers.set_a(value);
                set_all_flags(&mut cpu, flag_value);
                let cycles = cpu.step();

                assert_eq!(cycles, HIGH_ADDRESS_T_CYCLES, "{context}");
                assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 2, "{context}");
                assert_all_flags(&cpu, flag_value, &context);
                assert_eq!(cpu.registers.get_a(), value, "{context}");
                assert_eq!(cpu.bus.read(address), value, "{context}");

                // LDH A,(a8): loads A from $FF00+a8.
                let mut cpu = create_cpu(0xF0, Some(offset), None);
                cpu.registers.set_a(!value);
                cpu.bus.write(address, value);
                set_all_flags(&mut cpu, flag_value);
                let cycles = cpu.step();

                assert_eq!(cycles, HIGH_ADDRESS_T_CYCLES, "{context}");
                assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 2, "{context}");
                assert_all_flags(&cpu, flag_value, &context);
                assert_eq!(cpu.registers.get_a(), value, "{context}");
                assert_eq!(cpu.bus.read(address), value, "{context}");
            }
        }
    }
}

#[test]
fn load8_high_register_reads_and_writes_expected_bytes() {
    for offset in HRAM_OFFSETS {
        let address = high_address(offset);

        for value in TEST_VALUES_8 {
            for flag_value in [false, true] {
                let context = format!("offset {offset:#04x} value {value:#04x}");

                // LD (C),A: stores A at $FF00+C.
                let mut cpu = create_cpu(0xE2, None, None);
                cpu.registers.set_c(offset);
                cpu.registers.set_a(value);
                set_all_flags(&mut cpu, flag_value);
                let cycles = cpu.step();

                assert_eq!(cycles, HIGH_REGISTER_T_CYCLES, "{context}");
                assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 1, "{context}");
                assert_all_flags(&cpu, flag_value, &context);
                assert_eq!(cpu.registers.get_a(), value, "{context}");
                assert_eq!(cpu.registers.get_c(), offset, "{context}");
                assert_eq!(cpu.bus.read(address), value, "{context}");

                // LD A,(C): loads A from $FF00+C.
                let mut cpu = create_cpu(0xF2, None, None);
                cpu.registers.set_c(offset);
                cpu.registers.set_a(!value);
                cpu.bus.write(address, value);
                set_all_flags(&mut cpu, flag_value);
                let cycles = cpu.step();

                assert_eq!(cycles, HIGH_REGISTER_T_CYCLES, "{context}");
                assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 1, "{context}");
                assert_all_flags(&cpu, flag_value, &context);
                assert_eq!(cpu.registers.get_a(), value, "{context}");
                assert_eq!(cpu.registers.get_c(), offset, "{context}");
                assert_eq!(cpu.bus.read(address), value, "{context}");
            }
        }
    }
}
