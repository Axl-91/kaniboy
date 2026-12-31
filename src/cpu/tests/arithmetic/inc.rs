use super::common::*;
use super::*;

use crate::memory::map::{OAM_END, OAM_START, UNUSABLE_MEMORY_END, UNUSABLE_MEMORY_START};

const INC_REGISTER_T_CYCLES: u8 = 4;
const INC_MEMORY_T_CYCLES: u8 = 12;
const INC_16BIT_T_CYCLES: u8 = 8;

const MEMORY_ADDRESSES: [u16; 2] = [test_wram_address(), 0xC1D2];

const INC_16BIT_OPERATIONS: [(u8, Register16); 4] = [
    (0x03, Register16::BC),
    (0x13, Register16::DE),
    (0x23, Register16::HL),
    (0x33, Register16::SP),
];

const CORRUPTION_ADDRESSES: [u16; 4] = [
    OAM_START,
    OAM_END,
    UNUSABLE_MEMORY_START,
    UNUSABLE_MEMORY_END,
];
const NON_CORRUPTION_ADDRESSES: [u16; 5] = [
    0x0000,
    0x1234,
    OAM_START - 1,
    UNUSABLE_MEMORY_END + 1,
    0xFFFF,
];

#[test]
fn inc_8bit_register_operands_update_target_and_flags() {
    for (code, target) in REGISTER_CODES {
        let opcode = 0x04 | (code << 3);

        for value in TEST_VALUES_8 {
            for carry in [false, true] {
                let (expected_value, expected_flags) = inc_with_flags(value, carry);
                let context =
                    format!("opcode {opcode:#04x} {target:?} value {value:#04x} carry {carry}");

                let mut cpu = create_cpu(opcode, None, None);
                init_sentinel_registers(&mut cpu);
                cpu.set_register8(&target, value);
                set_flags(
                    &mut cpu,
                    CpuFlags {
                        zero: !expected_flags.zero,
                        subtract: !expected_flags.subtract,
                        half_carry: !expected_flags.half_carry,
                        carry,
                    },
                );

                let cycles = cpu.step();

                assert_eq!(cycles, INC_REGISTER_T_CYCLES, "{context}");
                assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 1, "{context}");
                assert_flags(&cpu, expected_flags, &context);
                assert_single_register8_changed(&cpu, target, expected_value, &context);
            }
        }
    }
}

#[test]
fn inc_8bit_from_hl_updates_memory_and_flags() {
    for address in MEMORY_ADDRESSES {
        for value in TEST_VALUES_8 {
            for carry in [false, true] {
                let (expected_value, expected_flags) = inc_with_flags(value, carry);
                let context = format!("address {address:#06x} value {value:#04x} carry {carry}");

                let mut cpu = create_cpu(0x34, None, None);
                init_sentinel_registers(&mut cpu);
                let initial_a = cpu.registers.get_a();
                cpu.registers.set_hl(address);
                cpu.bus.write(address, value);
                cpu.bus.write(address.wrapping_add(1), !value);
                set_flags(
                    &mut cpu,
                    CpuFlags {
                        zero: !expected_flags.zero,
                        subtract: !expected_flags.subtract,
                        half_carry: !expected_flags.half_carry,
                        carry,
                    },
                );

                let cycles = cpu.step();

                assert_eq!(cycles, INC_MEMORY_T_CYCLES, "{context}");
                assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 1, "{context}");
                assert_flags(&cpu, expected_flags, &context);
                assert_eq!(cpu.bus.read(address), expected_value, "{context}");
                assert_eq!(cpu.bus.read(address.wrapping_add(1)), !value, "{context}");
                assert_registers_with_hl(&cpu, initial_a, address, &context);
            }
        }
    }
}

#[test]
fn inc_16bit_register_operands_wrap_and_preserve_flags() {
    for (opcode, target) in INC_16BIT_OPERATIONS {
        for value in TEST_VALUES_16 {
            let expected_value = value.wrapping_add(1);

            for flag_value in [false, true] {
                let expected_flags = CpuFlags {
                    zero: flag_value,
                    subtract: flag_value,
                    half_carry: flag_value,
                    carry: flag_value,
                };
                let context = format!(
                    "opcode {opcode:#04x} {target:?} value {value:#06x} flags {flag_value}"
                );

                let mut cpu = create_cpu(opcode, None, None);
                init_sentinel_register16_pairs(&mut cpu);
                cpu.set_register16(&target, value);
                set_flags(&mut cpu, expected_flags);

                let cycles = cpu.step();

                assert_eq!(cycles, INC_16BIT_T_CYCLES, "{context}");
                assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 1, "{context}");
                assert_flags(&cpu, expected_flags, &context);
                assert_single_register16_changed(&cpu, target, expected_value, &context);
            }
        }
    }
}

#[test]
fn inc_16bit_corrupts_oam_for_corruption_addresses_during_oam_search() {
    for (opcode, target) in INC_16BIT_OPERATIONS {
        for value in CORRUPTION_ADDRESSES {
            let expected_value = value.wrapping_add(1);
            let context = format!("opcode {opcode:#04x} {target:?} value {value:#06x}");

            let mut cpu = create_cpu(opcode, None, None);
            setup_oam_search_corruption(&mut cpu);
            init_sentinel_register16_pairs(&mut cpu);
            cpu.set_register16(&target, value);

            let cycles = cpu.step();

            assert_eq!(cycles, INC_16BIT_T_CYCLES, "{context}");
            assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 1, "{context}");
            assert_single_register16_changed(&cpu, target, expected_value, &context);
            assert_oam_corruption_rows(&cpu, &OAM_WRITE_CORRUPTED_ROW_2, &context);
        }
    }
}

#[test]
fn inc_16bit_does_not_corrupt_oam_outside_corruption_range_during_oam_search() {
    for (opcode, target) in INC_16BIT_OPERATIONS {
        for value in NON_CORRUPTION_ADDRESSES {
            let expected_value = value.wrapping_add(1);
            let context = format!("opcode {opcode:#04x} {target:?} value {value:#06x}");

            let mut cpu = create_cpu(opcode, None, None);
            setup_oam_search_corruption(&mut cpu);
            init_sentinel_register16_pairs(&mut cpu);
            cpu.set_register16(&target, value);

            let cycles = cpu.step();

            assert_eq!(cycles, INC_16BIT_T_CYCLES, "{context}");
            assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 1, "{context}");
            assert_single_register16_changed(&cpu, target, expected_value, &context);
            assert_oam_corruption_rows(&cpu, &OAM_CORRUPTION_ROW_2, &context);
        }
    }
}
