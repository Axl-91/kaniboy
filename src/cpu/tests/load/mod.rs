use super::*;

const TEST_VALUES_8: [u8; 6] = [0x00, 0x01, 0x7F, 0x80, 0xA5, 0xFF];
const TEST_VALUES_16: [u16; 7] = [0x0000, 0x0001, 0x00FF, 0x0100, 0x1234, 0xABCD, 0xFFFF];

/// Encodable 8-bit register operands and their 3-bit opcode codes.
const REGISTER_CODES: [(u8, Register8); 7] = [
    (0, Register8::B),
    (1, Register8::C),
    (2, Register8::D),
    (3, Register8::E),
    (4, Register8::H),
    (5, Register8::L),
    (7, Register8::A),
];

fn set_all_flags(cpu: &mut Cpu, value: bool) {
    cpu.registers.set_zero(value);
    cpu.registers.set_subtract(value);
    cpu.registers.set_half_carry(value);
    cpu.registers.set_carry(value);
}

fn assert_all_flags(cpu: &Cpu, expected: bool, context: &str) {
    assert_eq!(cpu.registers.get_zero(), expected, "{context}: Z");
    assert_eq!(cpu.registers.get_subtract(), expected, "{context}: N");
    assert_eq!(cpu.registers.get_half_carry(), expected, "{context}: H");
    assert_eq!(cpu.registers.get_carry(), expected, "{context}: C");
}

mod address;
mod high;
mod hl;
mod immediate;
mod immediate16;
mod inmediate16;
mod register;
