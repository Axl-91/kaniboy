use super::*;

const INDIRECT_PAIR_T_CYCLES: u8 = 8;
const ABSOLUTE_ADDRESS_T_CYCLES: u8 = 16;

const INDIRECT_PAIR_ADDRESSES: [u16; 2] = [test_wram_address(), 0xC1D2];

/// Absolute addresses chosen so byte-swapping the immediate operands would
/// hit a different, writable WRAM location (0xC1D2 <-> 0xD2C1) or ROM.
const ABSOLUTE_ADDRESSES: [u16; 3] = [test_wram_address(), 0xC1D2, 0xD2C1];

struct IndirectPairOperation {
    name: &'static str,
    opcode: u8,
    pair: Register16,
    stores: bool,
}

const INDIRECT_PAIR_OPERATIONS: [IndirectPairOperation; 4] = [
    IndirectPairOperation {
        name: "LD A,(BC)",
        opcode: 0x0A,
        pair: Register16::BC,
        stores: false,
    },
    IndirectPairOperation {
        name: "LD A,(DE)",
        opcode: 0x1A,
        pair: Register16::DE,
        stores: false,
    },
    IndirectPairOperation {
        name: "LD (BC),A",
        opcode: 0x02,
        pair: Register16::BC,
        stores: true,
    },
    IndirectPairOperation {
        name: "LD (DE),A",
        opcode: 0x12,
        pair: Register16::DE,
        stores: true,
    },
];

#[test]
fn load8_indirect_bc_de_reads_and_writes_a() {
    for operation in INDIRECT_PAIR_OPERATIONS {
        let other_pair = match operation.pair {
            Register16::BC => Register16::DE,
            Register16::DE => Register16::BC,
            _ => unreachable!(),
        };

        for address in INDIRECT_PAIR_ADDRESSES {
            for value in TEST_VALUES_8 {
                for flag_value in [false, true] {
                    let context = format!(
                        "{} address {address:#06x} value {value:#04x} flags {flag_value}",
                        operation.name
                    );

                    let mut cpu = create_cpu(operation.opcode, None, None);
                    cpu.set_register16(&Register16::BC, 0x1111);
                    cpu.set_register16(&Register16::DE, 0x2222);
                    cpu.set_register16(&operation.pair, address);
                    let other_before = cpu.get_register16(&other_pair);
                    set_all_flags(&mut cpu, flag_value);

                    let (expected_a, expected_memory) = if operation.stores {
                        cpu.registers.set_a(value);
                        cpu.bus.write(address, !value);
                        let neighbor = address.wrapping_add(1);
                        cpu.bus.write(neighbor, !value);
                        (value, value)
                    } else {
                        cpu.registers.set_a(!value);
                        cpu.bus.write(address, value);
                        (value, value)
                    };

                    let cycles = cpu.step();

                    assert_eq!(cycles, INDIRECT_PAIR_T_CYCLES, "{context}");
                    assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 1, "{context}");
                    assert_all_flags(&cpu, flag_value, &context);
                    assert_eq!(cpu.registers.get_a(), expected_a, "{context}");
                    assert_eq!(cpu.bus.read(address), expected_memory, "{context}");
                    if operation.stores {
                        assert_eq!(cpu.bus.read(address.wrapping_add(1)), !value, "{context}");
                    }
                    assert_eq!(cpu.get_register16(&operation.pair), address, "{context}");
                    assert_eq!(cpu.get_register16(&other_pair), other_before, "{context}");
                }
            }
        }
    }
}

#[test]
fn load8_absolute_address_loads_a_from_memory() {
    for address in ABSOLUTE_ADDRESSES {
        let [low, high] = address.to_le_bytes();

        for value in TEST_VALUES_8 {
            for flag_value in [false, true] {
                let context =
                    format!("address {address:#06x} value {value:#04x} flags {flag_value}");

                let mut cpu = create_cpu(0xFA, Some(low), Some(high));
                cpu.registers.set_a(!value);
                cpu.bus.write(address, value);
                // If the immediate bytes were swapped, the read would land
                // here instead of at `address` for the WRAM swap pair.
                cpu.bus.write(address.swap_bytes(), value ^ 0xFF);
                set_all_flags(&mut cpu, flag_value);

                let cycles = cpu.step();

                assert_eq!(cycles, ABSOLUTE_ADDRESS_T_CYCLES, "{context}");
                assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 3, "{context}");
                assert_all_flags(&cpu, flag_value, &context);
                assert_eq!(cpu.registers.get_a(), value, "{context}");
                assert_eq!(cpu.bus.read(address), value, "{context}");
            }
        }
    }
}

#[test]
fn load8_absolute_address_stores_a_to_memory() {
    for address in ABSOLUTE_ADDRESSES {
        let [low, high] = address.to_le_bytes();

        for value in TEST_VALUES_8 {
            for flag_value in [false, true] {
                let context =
                    format!("address {address:#06x} value {value:#04x} flags {flag_value}");

                let mut cpu = create_cpu(0xEA, Some(low), Some(high));
                cpu.registers.set_a(value);
                cpu.bus.write(address, !value);
                cpu.bus.write(address.wrapping_add(1), !value);
                set_all_flags(&mut cpu, flag_value);

                let cycles = cpu.step();

                assert_eq!(cycles, ABSOLUTE_ADDRESS_T_CYCLES, "{context}");
                assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 3, "{context}");
                assert_all_flags(&cpu, flag_value, &context);
                assert_eq!(cpu.registers.get_a(), value, "{context}");
                assert_eq!(cpu.bus.read(address), value, "{context}");
                assert_eq!(cpu.bus.read(address.wrapping_add(1)), !value, "{context}");
            }
        }
    }
}
