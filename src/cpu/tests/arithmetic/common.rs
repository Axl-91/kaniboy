use super::*;

/// Representative 8-bit values covering zero, low-nibble boundaries, and
/// high-bit/full-byte overflow.
pub(super) const TEST_VALUES_8: [u8; 8] = [0x00, 0x01, 0x0F, 0x10, 0x7F, 0x80, 0xA5, 0xFF];

/// Encodable 8-bit register operands and their 3-bit opcode codes.
pub(super) const REGISTER_CODES: [(u8, Register8); 7] = [
    (0, Register8::B),
    (1, Register8::C),
    (2, Register8::D),
    (3, Register8::E),
    (4, Register8::H),
    (5, Register8::L),
    (7, Register8::A),
];

#[derive(Clone, Copy)]
pub(super) struct CpuFlags {
    pub(super) zero: bool,
    pub(super) subtract: bool,
    pub(super) half_carry: bool,
    pub(super) carry: bool,
}

pub(super) fn set_flags(cpu: &mut Cpu, flags: CpuFlags) {
    cpu.registers.set_zero(flags.zero);
    cpu.registers.set_subtract(flags.subtract);
    cpu.registers.set_half_carry(flags.half_carry);
    cpu.registers.set_carry(flags.carry);
}

pub(super) fn assert_flags(cpu: &Cpu, expected: CpuFlags, context: &str) {
    assert_eq!(cpu.registers.get_zero(), expected.zero, "{context}: Z");
    assert_eq!(
        cpu.registers.get_subtract(),
        expected.subtract,
        "{context}: N"
    );
    assert_eq!(
        cpu.registers.get_half_carry(),
        expected.half_carry,
        "{context}: H"
    );
    assert_eq!(cpu.registers.get_carry(), expected.carry, "{context}: C");
}

/// Computes the wrapped result and all four flags for an 8-bit addition with
/// an optional carry-in (`carry_in` is 0 or 1).
pub(super) fn add_with_flags(a: u8, value: u8, carry_in: u8) -> (u8, CpuFlags) {
    let result = a.wrapping_add(value).wrapping_add(carry_in);
    let carry_in = u16::from(carry_in);
    let half_carry = u16::from(a & 0x0F) + u16::from(value & 0x0F) + carry_in > 0x0F;
    let carry = u16::from(a) + u16::from(value) + carry_in > 0xFF;

    (
        result,
        CpuFlags {
            zero: result == 0,
            subtract: false,
            half_carry,
            carry,
        },
    )
}

/// Computes the wrapped result and all four flags for an 8-bit subtraction
/// with an optional borrow-in (`borrow_in` is 0 or 1).
pub(super) fn sub_with_flags(a: u8, value: u8, borrow_in: u8) -> (u8, CpuFlags) {
    let result = a.wrapping_sub(value).wrapping_sub(borrow_in);
    let borrow_in = u16::from(borrow_in);
    let half_carry = u16::from(a & 0x0F) < u16::from(value & 0x0F) + borrow_in;
    let carry = u16::from(a) < u16::from(value) + borrow_in;

    (
        result,
        CpuFlags {
            zero: result == 0,
            subtract: true,
            half_carry,
            carry,
        },
    )
}

pub(super) fn sentinel_value(code: u8) -> u8 {
    0x30 + code
}

pub(super) fn init_sentinel_registers(cpu: &mut Cpu) {
    for (code, register) in REGISTER_CODES {
        cpu.set_register8(&register, sentinel_value(code));
    }
}

/// Checks `A` and every other 8-bit register after an accumulator operation.
/// When `operand_register` is provided, that non-`A` register keeps its
/// operand value; every other non-`A` register keeps its sentinel value.
pub(super) fn assert_accumulator_and_registers(
    cpu: &Cpu,
    expected_a: u8,
    operand_register: Option<(Register8, u8)>,
    context: &str,
) {
    for (code, register) in REGISTER_CODES {
        let expected = if register == Register8::A {
            expected_a
        } else if let Some((operand_register, operand_value)) = operand_register
            && register == operand_register
        {
            operand_value
        } else {
            sentinel_value(code)
        };

        assert_eq!(
            cpu.get_register8(&register),
            expected,
            "{context}: {register:?}"
        );
    }
}

/// Checks `A` and every other 8-bit register after an operation addressing
/// `(HL)`, where `HL` must remain equal to `hl`.
pub(super) fn assert_registers_with_hl(cpu: &Cpu, expected_a: u8, hl: u16, context: &str) {
    for (code, register) in REGISTER_CODES {
        let expected = match register {
            Register8::A => expected_a,
            Register8::H => (hl >> 8) as u8,
            Register8::L => hl as u8,
            _ => sentinel_value(code),
        };

        assert_eq!(
            cpu.get_register8(&register),
            expected,
            "{context}: {register:?}"
        );
    }
}
