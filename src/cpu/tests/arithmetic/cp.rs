use super::common::*;
use super::*;

const CP_REGISTER_T_CYCLES: u8 = 4;
const CP_MEMORY_T_CYCLES: u8 = 8;
const CP_IMMEDIATE_T_CYCLES: u8 = 8;

const MEMORY_ADDRESSES: [u16; 2] = [test_wram_address(), 0xC1D2];

#[test]
fn cp_a_register_operands_set_flags_without_changing_a() {
    for (code, source) in REGISTER_CODES {
        let opcode = 0xB8 | code;

        for a in TEST_VALUES_8 {
            for value in TEST_VALUES_8 {
                let operand = if source == Register8::A { a } else { value };
                let (_, expected_flags) = sub_with_flags(a, operand, 0);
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

                assert_eq!(cycles, CP_REGISTER_T_CYCLES, "{context}");
                assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 1, "{context}");
                assert_eq!(cpu.registers.get_a(), a, "{context}");
                assert_flags(&cpu, expected_flags, &context);
                assert_accumulator_and_registers(
                    &cpu,
                    a,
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
fn cp_a_from_hl_reads_memory_without_changing_a_or_hl() {
    for address in MEMORY_ADDRESSES {
        for a in TEST_VALUES_8 {
            for value in TEST_VALUES_8 {
                let (_, expected_flags) = sub_with_flags(a, value, 0);
                let context = format!("address {address:#06x} A {a:#04x} value {value:#04x}");

                let mut cpu = create_cpu(0xBE, None, None);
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

                assert_eq!(cycles, CP_MEMORY_T_CYCLES, "{context}");
                assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 1, "{context}");
                assert_eq!(cpu.registers.get_a(), a, "{context}");
                assert_flags(&cpu, expected_flags, &context);
                assert_eq!(cpu.bus.read(address), value, "{context}");
                assert_eq!(cpu.bus.read(address.wrapping_add(1)), !value, "{context}");
                assert_registers_with_hl(&cpu, a, address, &context);
            }
        }
    }
}

#[test]
fn cp_a_immediate_sets_flags_without_changing_a() {
    for a in TEST_VALUES_8 {
        for value in TEST_VALUES_8 {
            let (_, expected_flags) = sub_with_flags(a, value, 0);
            let context = format!("A {a:#04x} value {value:#04x}");

            let mut cpu = create_cpu(0xFE, Some(value), None);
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

            assert_eq!(cycles, CP_IMMEDIATE_T_CYCLES, "{context}");
            assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 2, "{context}");
            assert_eq!(cpu.registers.get_a(), a, "{context}");
            assert_flags(&cpu, expected_flags, &context);
            assert_accumulator_and_registers(&cpu, a, None, &context);
        }
    }
}
