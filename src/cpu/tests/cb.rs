use super::*;

/// Register indices as encoded in CB opcodes: B, C, D, E, H, L, (HL), A.
const REGISTER_INDICES: [u8; 7] = [0, 1, 2, 3, 4, 5, 7];
const HL_INDEX: u8 = 6;
const ALL_FLAGS: u8 = 0xF0;

const BIT_BASE_OPCODE: u8 = 0x40;
const RES_BASE_OPCODE: u8 = 0x80;
const SET_BASE_OPCODE: u8 = 0xC0;

const REGISTER_T_CYCLES: u8 = 8;
const BIT_HL_T_CYCLES: u8 = 12;
const MODIFY_HL_T_CYCLES: u8 = 16;
const CB_INSTRUCTION_SIZE: u16 = 2;

const TEST_VALUE: u8 = 0xA5;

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

fn opcode_for(base: u8, bit: u8, index: u8) -> u8 {
    base | (bit << 3) | index
}

fn flags_nibble(cpu: &Cpu) -> u8 {
    (cpu.registers.get_af() & 0x00FF) as u8
}

#[test]
fn bit_register_checks_each_bit_and_updates_flags() {
    for index in REGISTER_INDICES {
        for bit in 0u8..8 {
            let opcode = opcode_for(BIT_BASE_OPCODE, bit, index);
            let mut cpu = create_cpu(0xCB, Some(opcode), None);

            // Start with flags that must be overwritten (Z, N, H) except C,
            // which must be preserved; alternate C across bits.
            let carry = bit % 2 == 1;
            let expected_zero = TEST_VALUE & (1 << bit) == 0;
            cpu.registers.set_zero(!expected_zero);
            cpu.registers.set_subtract(true);
            cpu.registers.set_half_carry(false);
            cpu.registers.set_carry(carry);
            set_register(&mut cpu, index, TEST_VALUE);

            let cycles = cpu.step();

            assert_eq!(cycles, REGISTER_T_CYCLES, "index {index} bit {bit}");
            assert_eq!(
                cpu.registers.get_pc(),
                GAME_ENTRY_POINT + CB_INSTRUCTION_SIZE
            );
            assert_eq!(
                cpu.registers.get_zero(),
                expected_zero,
                "index {index} bit {bit}"
            );
            assert!(!cpu.registers.get_subtract());
            assert!(cpu.registers.get_half_carry());
            assert_eq!(cpu.registers.get_carry(), carry);
            assert_eq!(get_register(&cpu, index), TEST_VALUE);
        }
    }
}

#[test]
fn bit_from_hl_reads_memory_and_updates_flags() {
    let address = test_wram_address();

    for bit in 0u8..8 {
        let opcode = opcode_for(BIT_BASE_OPCODE, bit, HL_INDEX);
        let mut cpu = create_cpu(0xCB, Some(opcode), None);
        cpu.registers.set_hl(address);
        cpu.bus.write(address, TEST_VALUE);

        let carry = bit % 2 == 1;
        let expected_zero = TEST_VALUE & (1 << bit) == 0;
        cpu.registers.set_zero(!expected_zero);
        cpu.registers.set_subtract(true);
        cpu.registers.set_half_carry(false);
        cpu.registers.set_carry(carry);

        let cycles = cpu.step();

        assert_eq!(cycles, BIT_HL_T_CYCLES, "bit {bit}");
        assert_eq!(
            cpu.registers.get_pc(),
            GAME_ENTRY_POINT + CB_INSTRUCTION_SIZE
        );
        assert_eq!(cpu.registers.get_zero(), expected_zero, "bit {bit}");
        assert!(!cpu.registers.get_subtract());
        assert!(cpu.registers.get_half_carry());
        assert_eq!(cpu.registers.get_carry(), carry);
        assert_eq!(cpu.bus.read(address), TEST_VALUE);
    }
}

#[test]
fn res_register_clears_selected_bit_without_touching_flags() {
    for index in REGISTER_INDICES {
        for bit in 0u8..8 {
            let opcode = opcode_for(RES_BASE_OPCODE, bit, index);
            let mut cpu = create_cpu(0xCB, Some(opcode), None);
            let flags = if bit % 2 == 0 { ALL_FLAGS } else { 0x00 };
            cpu.registers.set_af(u16::from(flags));
            set_register(&mut cpu, index, TEST_VALUE);

            let cycles = cpu.step();

            assert_eq!(cycles, REGISTER_T_CYCLES, "index {index} bit {bit}");
            assert_eq!(
                cpu.registers.get_pc(),
                GAME_ENTRY_POINT + CB_INSTRUCTION_SIZE
            );
            assert_eq!(
                get_register(&cpu, index),
                TEST_VALUE & !(1 << bit),
                "index {index} bit {bit}"
            );
            assert_eq!(flags_nibble(&cpu), flags, "index {index} bit {bit}");
        }
    }
}

#[test]
fn res_from_hl_clears_selected_bit_without_touching_flags() {
    let address = test_wram_address();

    for bit in 0u8..8 {
        let opcode = opcode_for(RES_BASE_OPCODE, bit, HL_INDEX);
        let mut cpu = create_cpu(0xCB, Some(opcode), None);
        cpu.registers.set_hl(address);
        cpu.bus.write(address, TEST_VALUE);
        let flags = if bit % 2 == 0 { ALL_FLAGS } else { 0x00 };
        cpu.registers.set_af(u16::from(flags));

        let cycles = cpu.step();

        assert_eq!(cycles, MODIFY_HL_T_CYCLES, "bit {bit}");
        assert_eq!(
            cpu.registers.get_pc(),
            GAME_ENTRY_POINT + CB_INSTRUCTION_SIZE
        );
        assert_eq!(cpu.bus.read(address), TEST_VALUE & !(1 << bit));
        assert_eq!(flags_nibble(&cpu), flags, "bit {bit}");
    }
}

#[test]
fn set_register_sets_selected_bit_without_touching_flags() {
    for index in REGISTER_INDICES {
        for bit in 0u8..8 {
            let opcode = opcode_for(SET_BASE_OPCODE, bit, index);
            let mut cpu = create_cpu(0xCB, Some(opcode), None);
            let flags = if bit % 2 == 0 { ALL_FLAGS } else { 0x00 };
            cpu.registers.set_af(u16::from(flags));
            set_register(&mut cpu, index, TEST_VALUE);

            let cycles = cpu.step();

            assert_eq!(cycles, REGISTER_T_CYCLES, "index {index} bit {bit}");
            assert_eq!(
                cpu.registers.get_pc(),
                GAME_ENTRY_POINT + CB_INSTRUCTION_SIZE
            );
            assert_eq!(
                get_register(&cpu, index),
                TEST_VALUE | (1 << bit),
                "index {index} bit {bit}"
            );
            assert_eq!(flags_nibble(&cpu), flags, "index {index} bit {bit}");
        }
    }
}

#[test]
fn set_from_hl_sets_selected_bit_without_touching_flags() {
    let address = test_wram_address();

    for bit in 0u8..8 {
        let opcode = opcode_for(SET_BASE_OPCODE, bit, HL_INDEX);
        let mut cpu = create_cpu(0xCB, Some(opcode), None);
        cpu.registers.set_hl(address);
        cpu.bus.write(address, TEST_VALUE);
        let flags = if bit % 2 == 0 { ALL_FLAGS } else { 0x00 };
        cpu.registers.set_af(u16::from(flags));

        let cycles = cpu.step();

        assert_eq!(cycles, MODIFY_HL_T_CYCLES, "bit {bit}");
        assert_eq!(
            cpu.registers.get_pc(),
            GAME_ENTRY_POINT + CB_INSTRUCTION_SIZE
        );
        assert_eq!(cpu.bus.read(address), TEST_VALUE | (1 << bit));
        assert_eq!(flags_nibble(&cpu), flags, "bit {bit}");
    }
}
