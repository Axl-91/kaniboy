use super::*;

use crate::memory::map::OAM_START;

/// Representative 8-bit values covering zero, low-nibble boundaries, and
/// high-bit/full-byte overflow.
pub(super) const TEST_VALUES_8: [u8; 8] = [0x00, 0x01, 0x0F, 0x10, 0x7F, 0x80, 0xA5, 0xFF];

/// Representative 16-bit values covering zero, byte boundaries, and overflow.
pub(super) const TEST_VALUES_16: [u16; 7] =
    [0x0000, 0x0001, 0x00FF, 0x0100, 0x1234, 0xABCD, 0xFFFF];

/// Distinct sentinel values for 16-bit register pairs that must not change.
const REGISTER16_SENTINELS: [(Register16, u16); 4] = [
    (Register16::BC, 0x1357),
    (Register16::DE, 0x2468),
    (Register16::HL, 0x9BDF),
    (Register16::SP, 0xACE0),
];

/// LCD control register and value used to enable the LCD with BG enabled.
const LCDC_ADDRESS: u16 = 0xFF40;
const LCDC_ENABLE: u8 = 0x91;

/// Synthetic OAM rows used to distinguish write corruption from read
/// corruption during OAM search.
///
/// Row 1 supplies `b = 0x1234` and `c = 0x0F0F`; row 2 supplies
/// `a = 0x00FF`. Write corruption computes `((a ^ c) & (b ^ c)) ^ c =
/// 0x023F`, while read corruption would produce `b | (a & c) = 0x123F`.
const OAM_CORRUPTION_ROW_1: [u8; 8] = [0x34, 0x12, 0xA0, 0xA1, 0x0F, 0x0F, 0xA4, 0xA5];
pub(super) const OAM_CORRUPTION_ROW_2: [u8; 8] = [0xFF, 0x00, 0xB0, 0xB1, 0xB2, 0xB3, 0xB4, 0xB5];
pub(super) const OAM_WRITE_CORRUPTED_ROW_2: [u8; 8] =
    [0x3F, 0x02, 0xA0, 0xA1, 0x0F, 0x0F, 0xA4, 0xA5];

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

/// Checks a single changed 8-bit register and that every other 8-bit register
/// keeps its sentinel value.
pub(super) fn assert_single_register8_changed(
    cpu: &Cpu,
    target: Register8,
    expected: u8,
    context: &str,
) {
    for (code, register) in REGISTER_CODES {
        let expected = if register == target {
            expected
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

pub(super) fn init_sentinel_register16_pairs(cpu: &mut Cpu) {
    for (register, value) in REGISTER16_SENTINELS {
        cpu.set_register16(&register, value);
    }
}

/// Checks a single changed 16-bit register and that every other 16-bit
/// register pair keeps its sentinel value.
pub(super) fn assert_single_register16_changed(
    cpu: &Cpu,
    target: Register16,
    expected: u16,
    context: &str,
) {
    for (register, sentinel) in REGISTER16_SENTINELS {
        let expected = if register == target {
            expected
        } else {
            sentinel
        };

        assert_eq!(
            cpu.get_register16(&register),
            expected,
            "{context}: {register:?}"
        );
    }
}

/// Computes the wrapped result and flags for `INC` while preserving `C`.
pub(super) fn inc_with_flags(value: u8, carry: bool) -> (u8, CpuFlags) {
    let result = value.wrapping_add(1);

    (
        result,
        CpuFlags {
            zero: result == 0,
            subtract: false,
            half_carry: value & 0x0F == 0x0F,
            carry,
        },
    )
}

/// Computes the wrapped result and flags for `DEC` while preserving `C`.
pub(super) fn dec_with_flags(value: u8, carry: bool) -> (u8, CpuFlags) {
    let result = value.wrapping_sub(1);

    (
        result,
        CpuFlags {
            zero: result == 0,
            subtract: true,
            half_carry: value & 0x0F == 0x00,
            carry,
        },
    )
}

/// Prepares OAM search on the first scanline with synthetic OAM content that
/// makes write corruption produce [`OAM_WRITE_CORRUPTED_ROW_2`].
pub(super) fn setup_oam_search_corruption(cpu: &mut Cpu) {
    cpu.bus.write(LCDC_ADDRESS, 0x00);

    for (offset, value) in OAM_CORRUPTION_ROW_1.into_iter().enumerate() {
        cpu.bus.write(OAM_START + 8 + offset as u16, value);
    }
    for (offset, value) in OAM_CORRUPTION_ROW_2.into_iter().enumerate() {
        cpu.bus.write(OAM_START + 16 + offset as u16, value);
    }

    cpu.bus.write(LCDC_ADDRESS, LCDC_ENABLE);
}

/// Checks row 1 stayed intact and row 2 matches `expected_row2`.
pub(super) fn assert_oam_corruption_rows(cpu: &Cpu, expected_row2: &[u8; 8], context: &str) {
    for (offset, expected) in OAM_CORRUPTION_ROW_1.into_iter().enumerate() {
        assert_eq!(
            cpu.bus.read(OAM_START + 8 + offset as u16),
            expected,
            "{context}: OAM row 1 byte {offset}"
        );
    }
    for (offset, expected) in expected_row2.iter().copied().enumerate() {
        assert_eq!(
            cpu.bus.read(OAM_START + 16 + offset as u16),
            expected,
            "{context}: OAM row 2 byte {offset}"
        );
    }
}
