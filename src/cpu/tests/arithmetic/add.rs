use super::common::*;
use super::*;

const ADD_HL_T_CYCLES: u8 = 8;
const ADD_SP_IMMEDIATE_T_CYCLES: u8 = 16;
const ACCUMULATOR_REGISTER_T_CYCLES: u8 = 4;
const ACCUMULATOR_MEMORY_T_CYCLES: u8 = 8;
const ACCUMULATOR_IMMEDIATE_T_CYCLES: u8 = 8;

const ADD_HL_OPERATIONS: [(u8, Register16); 4] = [
    (0x09, Register16::BC),
    (0x19, Register16::DE),
    (0x29, Register16::HL),
    (0x39, Register16::SP),
];

const ADD_HL_CASES: [(u16, u16); 9] = [
    (0x0000, 0x0000),
    (0x0001, 0x0001),
    (0x0FFF, 0x0001),
    (0x1000, 0x0FFF),
    (0xF000, 0x0FFF),
    (0xFFFF, 0x0001),
    (0x8000, 0x8000),
    (0x1234, 0x1111),
    (0x1234, 0xEDCC),
];

const ADD_SP_CASES: [(u16, i8); 10] = [
    (0x1234, 0),
    (0x1234, 1),
    (0x120F, 1),
    (0x12FF, 1),
    (0x1200, -1),
    (0x1235, -16),
    (0x0000, -1),
    (0xFFFF, 1),
    (0x1280, -128),
    (0x12F1, 127),
];

const MEMORY_ADDRESSES: [u16; 2] = [test_wram_address(), 0xC1D2];

#[test]
fn add_hl_register16_adds_source_and_preserves_zero_flag() {
    for (opcode, source) in ADD_HL_OPERATIONS {
        for (hl, table_value) in ADD_HL_CASES {
            let value = if source == Register16::HL {
                hl
            } else {
                table_value
            };
            let expected_hl = hl.wrapping_add(value);
            let expected_half_carry = u32::from(hl & 0x0FFF) + u32::from(value & 0x0FFF) > 0x0FFF;
            let expected_carry = u32::from(hl) + u32::from(value) > 0xFFFF;

            for initial_zero in [false, true] {
                let context = format!(
                    "opcode {opcode:#04x} {source:?} hl {hl:#06x} value {value:#06x} Z {initial_zero}"
                );
                let expected_flags = CpuFlags {
                    zero: initial_zero,
                    subtract: false,
                    half_carry: expected_half_carry,
                    carry: expected_carry,
                };

                let mut cpu = create_cpu(opcode, None, None);
                cpu.registers.set_bc(0x1111);
                cpu.registers.set_de(0x2222);
                cpu.registers.set_sp(0x3333);
                cpu.registers.set_hl(hl);
                if source != Register16::HL {
                    cpu.set_register16(&source, value);
                }

                let bc_before = cpu.registers.get_bc();
                let de_before = cpu.registers.get_de();
                let sp_before = cpu.registers.get_sp();
                set_flags(
                    &mut cpu,
                    CpuFlags {
                        zero: initial_zero,
                        subtract: !expected_flags.subtract,
                        half_carry: !expected_flags.half_carry,
                        carry: !expected_flags.carry,
                    },
                );

                let cycles = cpu.step();

                assert_eq!(cycles, ADD_HL_T_CYCLES, "{context}");
                assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 1, "{context}");
                assert_flags(&cpu, expected_flags, &context);
                assert_eq!(cpu.registers.get_hl(), expected_hl, "{context}");
                assert_eq!(cpu.registers.get_bc(), bc_before, "{context}");
                assert_eq!(cpu.registers.get_de(), de_before, "{context}");
                assert_eq!(cpu.registers.get_sp(), sp_before, "{context}");
            }
        }
    }
}

#[test]
fn add_sp_immediate_adjusts_sp_and_sets_flags_from_offset() {
    for (sp, offset) in ADD_SP_CASES {
        let offset_byte = offset as u8;
        let expected_sp = sp.wrapping_add_signed(i16::from(offset));
        let expected_flags = CpuFlags {
            zero: false,
            subtract: false,
            half_carry: (sp & 0x0F) + u16::from(offset_byte & 0x0F) > 0x0F,
            carry: (sp & 0xFF) + u16::from(offset_byte) > 0xFF,
        };
        let context = format!("sp {sp:#06x} offset {offset}");

        let mut cpu = create_cpu(0xE8, Some(offset_byte), None);
        init_sentinel_registers(&mut cpu);
        cpu.registers.set_sp(sp);
        set_flags(
            &mut cpu,
            CpuFlags {
                zero: !expected_flags.zero,
                subtract: !expected_flags.subtract,
                half_carry: !expected_flags.half_carry,
                carry: !expected_flags.carry,
            },
        );

        let cycles = cpu.step();

        assert_eq!(cycles, ADD_SP_IMMEDIATE_T_CYCLES, "{context}");
        assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 2, "{context}");
        assert_eq!(cpu.registers.get_sp(), expected_sp, "{context}");
        assert_flags(&cpu, expected_flags, &context);
        for (code, register) in REGISTER_CODES {
            assert_eq!(
                cpu.get_register8(&register),
                sentinel_value(code),
                "{context}: {register:?}"
            );
        }
    }
}

#[test]
fn add_a_register_operands_update_a_and_flags() {
    for (code, source) in REGISTER_CODES {
        let opcode = 0x80 | code;

        for a in TEST_VALUES_8 {
            for value in TEST_VALUES_8 {
                let operand = if source == Register8::A { a } else { value };
                let (expected_a, expected_flags) = add_with_flags(a, operand, 0);
                let context = format!(
                    "opcode {opcode:#04x} A {a:#04x} source {source:?} value {operand:#04x}"
                );

                let mut cpu = create_cpu(opcode, None, None);
                init_sentinel_registers(&mut cpu);
                cpu.registers.set_a(a);
                if source != Register8::A {
                    cpu.set_register8(&source, value);
                }
                set_flags(
                    &mut cpu,
                    CpuFlags {
                        zero: !expected_flags.zero,
                        subtract: !expected_flags.subtract,
                        half_carry: !expected_flags.half_carry,
                        carry: !expected_flags.carry,
                    },
                );

                let cycles = cpu.step();

                assert_eq!(cycles, ACCUMULATOR_REGISTER_T_CYCLES, "{context}");
                assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 1, "{context}");
                assert_flags(&cpu, expected_flags, &context);
                assert_accumulator_and_registers(
                    &cpu,
                    expected_a,
                    if source == Register8::A {
                        None
                    } else {
                        Some((source, value))
                    },
                    &context,
                );
            }
        }
    }
}

#[test]
fn add_a_from_hl_reads_memory_and_preserves_registers() {
    for address in MEMORY_ADDRESSES {
        for a in TEST_VALUES_8 {
            for value in TEST_VALUES_8 {
                let (expected_a, expected_flags) = add_with_flags(a, value, 0);
                let context = format!("address {address:#06x} A {a:#04x} value {value:#04x}");

                let mut cpu = create_cpu(0x86, None, None);
                init_sentinel_registers(&mut cpu);
                cpu.registers.set_a(a);
                cpu.registers.set_hl(address);
                cpu.bus.write(address, value);
                cpu.bus.write(address.wrapping_add(1), !value);
                set_flags(
                    &mut cpu,
                    CpuFlags {
                        zero: !expected_flags.zero,
                        subtract: !expected_flags.subtract,
                        half_carry: !expected_flags.half_carry,
                        carry: !expected_flags.carry,
                    },
                );

                let cycles = cpu.step();

                assert_eq!(cycles, ACCUMULATOR_MEMORY_T_CYCLES, "{context}");
                assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 1, "{context}");
                assert_flags(&cpu, expected_flags, &context);
                assert_eq!(cpu.bus.read(address), value, "{context}");
                assert_eq!(cpu.bus.read(address.wrapping_add(1)), !value, "{context}");
                assert_registers_with_hl(&cpu, expected_a, address, &context);
            }
        }
    }
}

#[test]
fn add_a_immediate_updates_a_and_flags() {
    for a in TEST_VALUES_8 {
        for value in TEST_VALUES_8 {
            let (expected_a, expected_flags) = add_with_flags(a, value, 0);
            let context = format!("A {a:#04x} value {value:#04x}");

            let mut cpu = create_cpu(0xC6, Some(value), None);
            init_sentinel_registers(&mut cpu);
            cpu.registers.set_a(a);
            set_flags(
                &mut cpu,
                CpuFlags {
                    zero: !expected_flags.zero,
                    subtract: !expected_flags.subtract,
                    half_carry: !expected_flags.half_carry,
                    carry: !expected_flags.carry,
                },
            );

            let cycles = cpu.step();

            assert_eq!(cycles, ACCUMULATOR_IMMEDIATE_T_CYCLES, "{context}");
            assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 2, "{context}");
            assert_flags(&cpu, expected_flags, &context);
            assert_accumulator_and_registers(&cpu, expected_a, None, &context);
        }
    }
}
