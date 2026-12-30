use super::*;

/// Register indices as encoded in CB opcodes: B, C, D, E, H, L, (HL), A.
const REGISTER_INDICES: [u8; 7] = [0, 1, 2, 3, 4, 5, 7];
const HL_INDEX: u8 = 6;

const VALUES: [u8; 6] = [0x00, 0x01, 0x7F, 0x80, 0xA5, 0xFF];

const REGISTER_T_CYCLES: u8 = 8;
const HL_T_CYCLES: u8 = 16;
const CB_INSTRUCTION_SIZE: u16 = 2;

struct RotationOperation {
    name: &'static str,
    base_opcode: u8,
    expected: fn(u8, bool) -> (u8, bool),
}

fn rlc(value: u8, _carry: bool) -> (u8, bool) {
    (value.rotate_left(1), value & 0x80 != 0)
}

fn rrc(value: u8, _carry: bool) -> (u8, bool) {
    (value.rotate_right(1), value & 0x01 != 0)
}

fn rl(value: u8, carry: bool) -> (u8, bool) {
    ((value << 1) | u8::from(carry), value & 0x80 != 0)
}

fn rr(value: u8, carry: bool) -> (u8, bool) {
    ((value >> 1) | (u8::from(carry) << 7), value & 0x01 != 0)
}

fn sla(value: u8, _carry: bool) -> (u8, bool) {
    (value << 1, value & 0x80 != 0)
}

fn sra(value: u8, _carry: bool) -> (u8, bool) {
    ((value >> 1) | (value & 0x80), value & 0x01 != 0)
}

fn swap(value: u8, _carry: bool) -> (u8, bool) {
    (value.rotate_left(4), false)
}

fn srl(value: u8, _carry: bool) -> (u8, bool) {
    (value >> 1, value & 0x01 != 0)
}

const OPERATIONS: [RotationOperation; 8] = [
    RotationOperation {
        name: "RLC",
        base_opcode: 0x00,
        expected: rlc,
    },
    RotationOperation {
        name: "RRC",
        base_opcode: 0x08,
        expected: rrc,
    },
    RotationOperation {
        name: "RL",
        base_opcode: 0x10,
        expected: rl,
    },
    RotationOperation {
        name: "RR",
        base_opcode: 0x18,
        expected: rr,
    },
    RotationOperation {
        name: "SLA",
        base_opcode: 0x20,
        expected: sla,
    },
    RotationOperation {
        name: "SRA",
        base_opcode: 0x28,
        expected: sra,
    },
    RotationOperation {
        name: "SWAP",
        base_opcode: 0x30,
        expected: swap,
    },
    RotationOperation {
        name: "SRL",
        base_opcode: 0x38,
        expected: srl,
    },
];

fn get_register(cpu: &Cpu, index: u8) -> u8 {
    match index {
        0 => cpu.registers.get_b(),
        1 => cpu.registers.get_c(),
        2 => cpu.registers.get_d(),
        3 => cpu.registers.get_e(),
        4 => cpu.registers.get_h(),
        5 => cpu.registers.get_l(),
        7 => cpu.registers.get_a(),
        _ => unreachable!(),
    }
}

fn set_register(cpu: &mut Cpu, index: u8, value: u8) {
    match index {
        0 => cpu.registers.set_b(value),
        1 => cpu.registers.set_c(value),
        2 => cpu.registers.set_d(value),
        3 => cpu.registers.set_e(value),
        4 => cpu.registers.set_h(value),
        5 => cpu.registers.set_l(value),
        7 => cpu.registers.set_a(value),
        _ => unreachable!(),
    }
}

#[test]
fn cb_rotations_operate_on_every_register_with_flags_and_timing() {
    for operation in OPERATIONS {
        for index in REGISTER_INDICES {
            let opcode = operation.base_opcode | index;

            for value in VALUES {
                for carry_in in [false, true] {
                    let (expected_value, expected_carry) = (operation.expected)(value, carry_in);
                    let expected_zero = expected_value == 0;
                    let context = format!(
                        "{} index={index} value={value:#04x} carry_in={carry_in}",
                        operation.name
                    );

                    let mut cpu = create_cpu(0xCB, Some(opcode), None);
                    set_register(&mut cpu, index, value);
                    cpu.registers.set_zero(!expected_zero);
                    cpu.registers.set_subtract(true);
                    cpu.registers.set_half_carry(true);
                    cpu.registers.set_carry(carry_in);

                    let cycles = cpu.step();

                    assert_eq!(cycles, REGISTER_T_CYCLES, "{context}");
                    assert_eq!(
                        cpu.registers.get_pc(),
                        GAME_ENTRY_POINT + CB_INSTRUCTION_SIZE,
                        "{context}"
                    );
                    assert_eq!(get_register(&cpu, index), expected_value, "{context}");
                    assert_eq!(cpu.registers.get_zero(), expected_zero, "{context}");
                    assert!(!cpu.registers.get_subtract(), "{context}");
                    assert!(!cpu.registers.get_half_carry(), "{context}");
                    assert_eq!(cpu.registers.get_carry(), expected_carry, "{context}");
                }
            }
        }
    }
}

#[test]
fn cb_rotations_operate_on_hl_memory_with_flags_and_timing() {
    let address = test_wram_address();

    for operation in OPERATIONS {
        let opcode = operation.base_opcode | HL_INDEX;

        for value in VALUES {
            for carry_in in [false, true] {
                let (expected_value, expected_carry) = (operation.expected)(value, carry_in);
                let expected_zero = expected_value == 0;
                let context = format!("{} value={value:#04x} carry_in={carry_in}", operation.name);

                let mut cpu = create_cpu(0xCB, Some(opcode), None);
                cpu.registers.set_hl(address);
                cpu.bus.write(address, value);
                cpu.registers.set_zero(!expected_zero);
                cpu.registers.set_subtract(true);
                cpu.registers.set_half_carry(true);
                cpu.registers.set_carry(carry_in);

                let cycles = cpu.step();

                assert_eq!(cycles, HL_T_CYCLES, "{context}");
                assert_eq!(
                    cpu.registers.get_pc(),
                    GAME_ENTRY_POINT + CB_INSTRUCTION_SIZE,
                    "{context}"
                );
                assert_eq!(cpu.bus.read(address), expected_value, "{context}");
                assert_eq!(cpu.registers.get_zero(), expected_zero, "{context}");
                assert!(!cpu.registers.get_subtract(), "{context}");
                assert!(!cpu.registers.get_half_carry(), "{context}");
                assert_eq!(cpu.registers.get_carry(), expected_carry, "{context}");
            }
        }
    }
}
