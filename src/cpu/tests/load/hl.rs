use super::*;

use crate::memory::map::{OAM_END, OAM_START};

const LCDC_ADDRESS: u16 = 0xFF40;
const LCDC_ENABLE: u8 = 0x91;
const OAM_SIZE: usize = (OAM_END - OAM_START + 1) as usize;

const HL_T_CYCLES: u8 = 8;
const HL_IMMEDIATE_T_CYCLES: u8 = 12;

const HL_ADDRESSES: [u16; 3] = [test_wram_address(), 0xC1D2, 0xD2C1];

struct HlOperation {
    name: &'static str,
    opcode: u8,
    increments: bool,
    stores: bool,
}

const HL_OPERATIONS: [HlOperation; 4] = [
    HlOperation {
        name: "LD (HL+),A",
        opcode: 0x22,
        increments: true,
        stores: true,
    },
    HlOperation {
        name: "LD (HL-),A",
        opcode: 0x32,
        increments: false,
        stores: true,
    },
    HlOperation {
        name: "LD A,(HL+)",
        opcode: 0x2A,
        increments: true,
        stores: false,
    },
    HlOperation {
        name: "LD A,(HL-)",
        opcode: 0x3A,
        increments: false,
        stores: false,
    },
];

fn adjusted_hl(address: u16, increments: bool) -> u16 {
    if increments {
        address.wrapping_add(1)
    } else {
        address.wrapping_sub(1)
    }
}

#[test]
fn load8_from_hl_loads_every_register_and_updates_hl_for_h_or_l() {
    for (code, destination) in REGISTER_CODES {
        let opcode = 0x46 | (code << 3);

        for address in HL_ADDRESSES {
            for value in TEST_VALUES_8 {
                let flag_value = value % 2 == 0;
                let context = format!(
                    "opcode {opcode:#04x} destination {destination:?} address {address:#06x} value {value:#04x}"
                );

                let mut cpu = create_cpu(opcode, None, None);
                for (other_code, register) in REGISTER_CODES {
                    if !matches!(register, Register8::H | Register8::L) {
                        cpu.set_register8(&register, 0x30 + other_code);
                    }
                }
                cpu.registers.set_hl(address);
                cpu.bus.write(address, value);
                set_all_flags(&mut cpu, flag_value);

                let cycles = cpu.step();

                assert_eq!(cycles, HL_T_CYCLES, "{context}");
                assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 1, "{context}");
                assert_all_flags(&cpu, flag_value, &context);
                assert_eq!(cpu.get_register8(&destination), value, "{context}");

                let expected_hl = match destination {
                    Register8::H => (u16::from(value) << 8) | (address & 0x00FF),
                    Register8::L => (address & 0xFF00) | u16::from(value),
                    _ => address,
                };
                assert_eq!(cpu.registers.get_hl(), expected_hl, "{context}");
                assert_eq!(cpu.bus.read(address), value, "{context}");
                for (other_code, register) in REGISTER_CODES {
                    if register != destination && !matches!(register, Register8::H | Register8::L) {
                        assert_eq!(cpu.get_register8(&register), 0x30 + other_code, "{context}");
                    }
                }
            }
        }
    }
}

#[test]
fn load8_to_hl_stores_every_register_and_preserves_hl() {
    for (code, source) in REGISTER_CODES {
        let opcode = 0x70 | code;

        for address in HL_ADDRESSES {
            let values: &[u8] = match source {
                Register8::H | Register8::L => &[0],
                _ => &TEST_VALUES_8,
            };

            for &value in values {
                let expected = match source {
                    Register8::H => (address >> 8) as u8,
                    Register8::L => address as u8,
                    _ => value,
                };
                let flag_value = expected % 2 == 0;
                let context = format!(
                    "opcode {opcode:#04x} source {source:?} address {address:#06x} expected {expected:#04x}"
                );

                let mut cpu = create_cpu(opcode, None, None);
                for (other_code, register) in REGISTER_CODES {
                    cpu.set_register8(&register, 0x30 + other_code);
                }
                cpu.registers.set_hl(address);
                if !matches!(source, Register8::H | Register8::L) {
                    cpu.set_register8(&source, value);
                }
                cpu.bus.write(address, !expected);
                cpu.bus.write(address.wrapping_add(1), !expected);
                set_all_flags(&mut cpu, flag_value);

                let cycles = cpu.step();

                assert_eq!(cycles, HL_T_CYCLES, "{context}");
                assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 1, "{context}");
                assert_all_flags(&cpu, flag_value, &context);
                assert_eq!(cpu.bus.read(address), expected, "{context}");
                assert_eq!(
                    cpu.bus.read(address.wrapping_add(1)),
                    !expected,
                    "{context}"
                );
                assert_eq!(cpu.registers.get_hl(), address, "{context}");
                assert_eq!(cpu.get_register8(&source), expected, "{context}");
                for (other_code, register) in REGISTER_CODES {
                    if register != source && !matches!(register, Register8::H | Register8::L) {
                        assert_eq!(cpu.get_register8(&register), 0x30 + other_code, "{context}");
                    }
                }
            }
        }
    }
}

#[test]
fn load8_to_hl_immediate_writes_value_and_preserves_hl() {
    for address in HL_ADDRESSES {
        for value in TEST_VALUES_8 {
            for flag_value in [false, true] {
                let context =
                    format!("address {address:#06x} value {value:#04x} flags {flag_value}");

                let mut cpu = create_cpu(0x36, Some(value), None);
                cpu.registers.set_hl(address);
                cpu.bus.write(address, !value);
                cpu.bus.write(address.wrapping_add(1), !value);
                set_all_flags(&mut cpu, flag_value);

                let cycles = cpu.step();

                assert_eq!(cycles, HL_IMMEDIATE_T_CYCLES, "{context}");
                assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 2, "{context}");
                assert_all_flags(&cpu, flag_value, &context);
                assert_eq!(cpu.bus.read(address), value, "{context}");
                assert_eq!(cpu.bus.read(address.wrapping_add(1)), !value, "{context}");
                assert_eq!(cpu.registers.get_hl(), address, "{context}");
            }
        }
    }
}

#[test]
fn load8_hl_auto_increment_and_decrement_access_old_hl_then_adjust() {
    for operation in HL_OPERATIONS {
        for address in HL_ADDRESSES {
            let next_hl = adjusted_hl(address, operation.increments);

            for value in TEST_VALUES_8 {
                for flag_value in [false, true] {
                    let context = format!(
                        "{} address {address:#06x} value {value:#04x} flags {flag_value}",
                        operation.name
                    );

                    let mut cpu = create_cpu(operation.opcode, None, None);
                    cpu.registers.set_hl(address);
                    set_all_flags(&mut cpu, flag_value);

                    let expected_a = if operation.stores {
                        cpu.registers.set_a(value);
                        cpu.bus.write(address, !value);
                        value
                    } else {
                        cpu.registers.set_a(!value);
                        cpu.bus.write(address, value);
                        value
                    };
                    cpu.bus.write(address.wrapping_add(1), !value);

                    let cycles = cpu.step();

                    assert_eq!(cycles, HL_T_CYCLES, "{context}");
                    assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 1, "{context}");
                    assert_all_flags(&cpu, flag_value, &context);
                    assert_eq!(cpu.registers.get_a(), expected_a, "{context}");
                    assert_eq!(cpu.bus.read(address), value, "{context}");
                    assert_eq!(cpu.bus.read(address.wrapping_add(1)), !value, "{context}");
                    assert_eq!(cpu.registers.get_hl(), next_hl, "{context}");
                }
            }
        }
    }
}

#[test]
fn load8_hl_auto_address_operations_corrupt_oam_during_oam_search() {
    // corrupt_oam_read for row 2 (mode_cycles=10 -> row 2) computes:
    // word0 = b | (a & c) = 0x1234 | (0xFFFF & 0x0F0F) = 0x1F3F,
    // then copies row 1 bytes 2..8 into row 2 bytes 2..8.
    let expected_row1 = [0x34, 0x12, 0xA0, 0xA1, 0x0F, 0x0F, 0xA4, 0xA5];
    let expected_row2 = [0x3F, 0x1F, 0xA0, 0xA1, 0x0F, 0x0F, 0xA4, 0xA5];

    for operation in HL_OPERATIONS {
        let mut cpu = create_cpu(operation.opcode, None, None);
        cpu.registers.set_hl(OAM_START);

        // Turn the LCD off to write OAM directly, then turn it back on so the
        // PPU enters OAM search on the first scanline.
        cpu.bus.write(LCDC_ADDRESS, 0x00);
        let mut oam = [0u8; OAM_SIZE];
        // Row 1 (bytes 8..16): b = 0x1234 at word 0, c = 0x0F0F at word 2.
        oam[8..10].copy_from_slice(&0x1234u16.to_le_bytes());
        oam[10..16].copy_from_slice(&[0xA0, 0xA1, 0x0F, 0x0F, 0xA4, 0xA5]);
        // Row 2 (bytes 16..24): a = 0xFFFF at word 0.
        oam[16..18].copy_from_slice(&0xFFFFu16.to_le_bytes());
        for (offset, value) in oam.into_iter().enumerate() {
            cpu.bus.write(OAM_START + offset as u16, value);
        }
        cpu.bus.write(LCDC_ADDRESS, LCDC_ENABLE);

        let cycles = cpu.step();

        let context = operation.name;
        assert_eq!(cycles, HL_T_CYCLES, "{context}");
        assert_eq!(
            cpu.registers.get_hl(),
            adjusted_hl(OAM_START, operation.increments),
            "{context}"
        );

        for (offset, expected) in expected_row1.into_iter().enumerate() {
            assert_eq!(
                cpu.bus.read(OAM_START + 8 + offset as u16),
                expected,
                "{context}"
            );
        }
        for (offset, expected) in expected_row2.into_iter().enumerate() {
            assert_eq!(
                cpu.bus.read(OAM_START + 16 + offset as u16),
                expected,
                "{context}"
            );
        }
    }
}

#[test]
fn load8_hl_auto_operations_wrap_around_address_space() {
    for operation in HL_OPERATIONS {
        let address = if operation.increments { 0xFFFF } else { 0x0000 };
        let expected_hl = adjusted_hl(address, operation.increments);

        for value in TEST_VALUES_8 {
            let context = format!(
                "{} address {address:#06x} value {value:#04x}",
                operation.name
            );

            let mut cpu = create_cpu(operation.opcode, None, None);
            cpu.registers.set_hl(address);
            set_all_flags(&mut cpu, true);

            let expected_a = if operation.stores {
                cpu.registers.set_a(value);
                value
            } else if operation.increments {
                // 0xFFFF is the IE register, which can be written and read back.
                cpu.bus.write(address, value);
                value
            } else {
                // 0x0000 is ROM in the test cartridge and reads as 0.
                cpu.registers.set_a(!value);
                0
            };

            let cycles = cpu.step();

            assert_eq!(cycles, HL_T_CYCLES, "{context}");
            assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 1, "{context}");
            assert_all_flags(&cpu, true, &context);
            assert_eq!(cpu.registers.get_a(), expected_a, "{context}");
            assert_eq!(cpu.registers.get_hl(), expected_hl, "{context}");

            if operation.increments && operation.stores {
                assert_eq!(cpu.bus.read(0xFFFF), value, "{context}");
            }
        }
    }
}
