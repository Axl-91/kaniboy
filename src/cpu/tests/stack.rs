use super::*;

const PUSH_OPCODES: [u8; 4] = [0xC5, 0xD5, 0xE5, 0xF5];
const POP_OPCODES: [u8; 4] = [0xC1, 0xD1, 0xE1, 0xF1];
const REPRESENTATIVE_U16: [u16; 6] = [0x0000, 0x0001, 0x00FF, 0x1234, 0xABCD, 0xFFFF];
const PUSH_T_CYCLES: u8 = 16;
const POP_T_CYCLES: u8 = 12;

fn set_stack_register(cpu: &mut Cpu, opcode: u8, value: u16) {
    match opcode {
        0xC1 | 0xC5 => cpu.registers.set_bc(value),
        0xD1 | 0xD5 => cpu.registers.set_de(value),
        0xE1 | 0xE5 => cpu.registers.set_hl(value),
        0xF1 | 0xF5 => cpu.registers.set_af(value & 0xFFF0),
        _ => unreachable!(),
    }
}

fn get_stack_register(cpu: &Cpu, opcode: u8) -> u16 {
    match opcode {
        0xC1 | 0xC5 => cpu.registers.get_bc(),
        0xD1 | 0xD5 => cpu.registers.get_de(),
        0xE1 | 0xE5 => cpu.registers.get_hl(),
        0xF1 | 0xF5 => cpu.registers.get_af(),
        _ => unreachable!(),
    }
}

#[test]
fn push_writes_high_then_low_byte_and_updates_sp_pc_and_timing() {
    for opcode in PUSH_OPCODES {
        for raw in REPRESENTATIVE_U16 {
            let value = if opcode == 0xF5 { raw & 0xFFF0 } else { raw };
            let mut cpu = create_cpu(opcode, None, None);
            let sp = test_wram_address();
            set_stack_register(&mut cpu, opcode, value);
            cpu.registers.set_sp(sp);
            let ticks_before = cpu.get_total_ticks();

            let cycles = cpu.step();

            assert_eq!(cycles, PUSH_T_CYCLES, "opcode {opcode:#04x}");
            assert_eq!(
                cpu.get_total_ticks() - ticks_before,
                u64::from(PUSH_T_CYCLES)
            );

            let [low, high] = value.to_le_bytes();
            assert_eq!(
                cpu.bus.read(sp - 1),
                high,
                "opcode {opcode:#04x} value {value:#06x}"
            );
            assert_eq!(
                cpu.bus.read(sp - 2),
                low,
                "opcode {opcode:#04x} value {value:#06x}"
            );
            assert_eq!(cpu.registers.get_sp(), sp - 2);
            assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 1);
        }
    }
}

#[test]
fn pop_reads_little_endian_value_and_updates_sp_pc_and_timing() {
    for opcode in POP_OPCODES {
        for raw in REPRESENTATIVE_U16 {
            let mut cpu = create_cpu(opcode, None, None);
            let sp = test_wram_address();
            cpu.registers.set_sp(sp);
            let [low, high] = raw.to_le_bytes();
            cpu.bus.write(sp, low);
            cpu.bus.write(sp + 1, high);
            let ticks_before = cpu.get_total_ticks();

            let cycles = cpu.step();

            assert_eq!(cycles, POP_T_CYCLES, "opcode {opcode:#04x}");
            assert_eq!(
                cpu.get_total_ticks() - ticks_before,
                u64::from(POP_T_CYCLES)
            );

            let expected = if opcode == 0xF1 { raw & 0xFFF0 } else { raw };
            assert_eq!(
                get_stack_register(&cpu, opcode),
                expected,
                "opcode {opcode:#04x} value {raw:#06x}"
            );
            assert_eq!(cpu.registers.get_sp(), sp + 2);
            assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 1);
        }
    }
}

#[test]
fn pop_af_restores_accumulator_flags_and_clears_unused_bits() {
    let cases = [
        (0x12F0u16, 0x12u8, true, true, true, true),
        (0x3480, 0x34, true, false, false, false),
        (0x5640, 0x56, false, true, false, false),
        (0x7820, 0x78, false, false, true, false),
        (0x9A10, 0x9A, false, false, false, true),
        (0xBC0F, 0xBC, false, false, false, false),
    ];

    for (raw, expected_a, zero, subtract, half_carry, carry) in cases {
        let mut cpu = create_cpu(0xF1, None, None);
        let sp = test_wram_address();
        cpu.registers.set_sp(sp);
        let [low, high] = raw.to_le_bytes();
        cpu.bus.write(sp, low);
        cpu.bus.write(sp + 1, high);

        assert_eq!(cpu.step(), POP_T_CYCLES);

        assert_eq!(cpu.registers.get_a(), expected_a);
        assert_eq!(cpu.registers.get_af(), raw & 0xFFF0);
        assert_eq!(cpu.registers.get_zero(), zero);
        assert_eq!(cpu.registers.get_subtract(), subtract);
        assert_eq!(cpu.registers.get_half_carry(), half_carry);
        assert_eq!(cpu.registers.get_carry(), carry);
    }
}

#[test]
fn push_and_pop_instructions_round_trip_in_lifo_order() {
    // PUSH BC; PUSH DE; POP HL; POP DE.
    let mut cpu = create_cpu_with_program(&[0xC5, 0xD5, 0xE1, 0xD1]);
    let sp = test_wram_address();
    cpu.registers.set_sp(sp);
    cpu.registers.set_bc(0x1234);
    cpu.registers.set_de(0x5678);

    for expected_cycles in [PUSH_T_CYCLES, PUSH_T_CYCLES, POP_T_CYCLES, POP_T_CYCLES] {
        assert_eq!(cpu.step(), expected_cycles);
    }

    assert_eq!(cpu.registers.get_hl(), 0x5678);
    assert_eq!(cpu.registers.get_de(), 0x1234);
    assert_eq!(cpu.registers.get_bc(), 0x1234);
    assert_eq!(cpu.registers.get_sp(), sp);
    assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 4);
}

#[test]
fn stack_helpers_wrap_sp_around_address_space() {
    // Pushing from SP=0x0000 writes high byte to 0xFFFF (IE) and low to 0xFFFE.
    let mut cpu = create_cpu(0x00, None, None);
    cpu.registers.set_sp(0x0000);
    cpu.push_into_sp(0x1234);

    assert_eq!(cpu.registers.get_sp(), 0xFFFE);
    assert_eq!(cpu.bus.read(0xFFFF), 0x12);
    assert_eq!(cpu.bus.read(0xFFFE), 0x34);

    // Popping from SP=0xFFFF reads 0xFFFF as low byte and wraps the next read
    // to 0x0000 (ROM byte 0x00 from the test cartridge).
    let mut cpu = create_cpu(0x00, None, None);
    cpu.registers.set_sp(0xFFFF);
    cpu.bus.write(0xFFFF, 0x56);

    let value = cpu.pop_from_sp();

    assert_eq!(value, 0x0056);
    assert_eq!(cpu.registers.get_sp(), 0x0001);
}
