use super::common::*;
use super::*;

const SBC_REGISTER_T_CYCLES: u8 = 4;
const SBC_MEMORY_T_CYCLES: u8 = 8;
const SBC_IMMEDIATE_T_CYCLES: u8 = 8;

const MEMORY_ADDRESSES: [u16; 2] = [test_wram_address(), 0xC1D2];

#[test]
fn sbc_a_register_operands_respect_borrow_in() {
    for (code, source) in REGISTER_CODES {
        let opcode = 0x98 | code;

        for carry in [false, true] {
            let borrow_in = u8::from(carry);

            for a in TEST_VALUES_8 {
                for value in TEST_VALUES_8 {
                    let operand = if source == Register8::A { a } else { value };
                    let (expected_a, expected_flags) = sub_with_flags(a, operand, borrow_in);
                    let context = format!(
                        "opcode {opcode:#04x} A {a:#04x} source {source:?} value {operand:#04x} carry {carry}"
                    );

                    let mut cpu = create_cpu(opcode, None, None);
                    init_sentinel_registers(&mut cpu);
                    cpu.registers.set_a(a);
                    if source != Register8::A {
                        cpu.set_register8(&source, value);
                    }
                    // Keep the input borrow while inverting the flags that are
                    // fully determined by the result.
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

                    assert_eq!(cycles, SBC_REGISTER_T_CYCLES, "{context}");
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
}

#[test]
fn sbc_a_from_hl_reads_memory_and_respects_borrow_in() {
    for address in MEMORY_ADDRESSES {
        for carry in [false, true] {
            let borrow_in = u8::from(carry);

            for a in TEST_VALUES_8 {
                for value in TEST_VALUES_8 {
                    let (expected_a, expected_flags) = sub_with_flags(a, value, borrow_in);
                    let context = format!(
                        "address {address:#06x} A {a:#04x} value {value:#04x} carry {carry}"
                    );

                    let mut cpu = create_cpu(0x9E, None, None);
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
                            carry,
                        },
                    );

                    let cycles = cpu.step();

                    assert_eq!(cycles, SBC_MEMORY_T_CYCLES, "{context}");
                    assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 1, "{context}");
                    assert_flags(&cpu, expected_flags, &context);
                    assert_eq!(cpu.bus.read(address), value, "{context}");
                    assert_eq!(cpu.bus.read(address.wrapping_add(1)), !value, "{context}");
                    assert_registers_with_hl(&cpu, expected_a, address, &context);
                }
            }
        }
    }
}

#[test]
fn sbc_a_immediate_respects_borrow_in() {
    for carry in [false, true] {
        let borrow_in = u8::from(carry);

        for a in TEST_VALUES_8 {
            for value in TEST_VALUES_8 {
                let (expected_a, expected_flags) = sub_with_flags(a, value, borrow_in);
                let context = format!("A {a:#04x} value {value:#04x} carry {carry}");

                let mut cpu = create_cpu(0xDE, Some(value), None);
                init_sentinel_registers(&mut cpu);
                cpu.registers.set_a(a);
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

                assert_eq!(cycles, SBC_IMMEDIATE_T_CYCLES, "{context}");
                assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 2, "{context}");
                assert_flags(&cpu, expected_flags, &context);
                assert_accumulator_and_registers(&cpu, expected_a, None, &context);
            }
        }
    }
}
