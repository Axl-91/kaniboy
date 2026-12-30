use super::*;

const ACCUMULATOR_VALUES: [u8; 6] = [0x00, 0x01, 0x7F, 0x80, 0xA5, 0xFF];
const ACCUMULATOR_T_CYCLES: u8 = 4;
const ACCUMULATOR_INSTRUCTION_SIZE: u16 = 1;

fn assert_accumulator_rotation(opcode: u8, expected: fn(u8, bool) -> (u8, bool)) {
    for value in ACCUMULATOR_VALUES {
        for carry_in in [false, true] {
            let mut cpu = create_cpu(opcode, None, None);
            cpu.registers.set_a(value);
            // Z/N/H are set to ensure the instruction always clears them.
            cpu.registers.set_zero(true);
            cpu.registers.set_subtract(true);
            cpu.registers.set_half_carry(true);
            cpu.registers.set_carry(carry_in);

            let (expected_a, expected_carry) = expected(value, carry_in);
            let cycles = cpu.step();

            assert_eq!(
                cycles, ACCUMULATOR_T_CYCLES,
                "opcode {opcode:#04x} a={value:#04x} carry_in={carry_in}"
            );
            assert_eq!(
                cpu.registers.get_pc(),
                GAME_ENTRY_POINT + ACCUMULATOR_INSTRUCTION_SIZE
            );
            assert_eq!(
                cpu.registers.get_a(),
                expected_a,
                "opcode {opcode:#04x} a={value:#04x} carry_in={carry_in}"
            );
            assert!(
                !cpu.registers.get_zero(),
                "accumulator rotations always clear Z (opcode {opcode:#04x}, a={value:#04x})"
            );
            assert!(!cpu.registers.get_subtract());
            assert!(!cpu.registers.get_half_carry());
            assert_eq!(
                cpu.registers.get_carry(),
                expected_carry,
                "opcode {opcode:#04x} a={value:#04x} carry_in={carry_in}"
            );
        }
    }
}

mod cb;
mod rla;
mod rlca;
mod rra;
mod rrca;
