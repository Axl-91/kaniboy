//! Game Boy CPU arithmetic and logical instructions.
//!
//! Implements 8-bit and 16-bit increments/decrements, accumulator arithmetic
//! (`ADD`, `ADC`, `SUB`, `SBC`, `CP`), bitwise logic (`AND`, `OR`, `XOR`), and
//! flag instructions (`DAA`, `CPL`, `SCF`, `CCF`). All operations wrap on
//! overflow and follow DMG flag rules: `N` is `0` for addition and `1` for
//! subtraction, `H` signals a low-nibble carry/borrow, and `C` signals a
//! full-byte/word carry/borrow. `CP` computes the same flags as `SUB` without
//! writing `A`; `AND` sets `H = 1`, while `OR`/`XOR` clear `H` and `C`.
//!
//! `INC16`/`DEC16` spend one internal M-cycle and check for OAM write
//! corruption at the original 16-bit register value during OAM search.

use crate::cpu::{Cpu, instructions::ArithmeticInstruction};

impl Cpu {
    /// Increments an 8-bit value, updating `Z`, `N = 0`, and `H` (carry from
    /// the low nibble) while preserving `C`.
    fn increment_8bit(&mut self, register: u8) -> u8 {
        let new_register = register.wrapping_add(1);

        self.registers.set_half_carry(register & 0x0F == 0x0F);
        self.registers.set_zero(new_register == 0x00);
        self.registers.set_subtract(false);

        new_register
    }

    /// Decrements an 8-bit value, updating `Z`, `N = 1`, and `H` (borrow from
    /// the low nibble) while preserving `C`.
    fn decrement_8bit(&mut self, register: u8) -> u8 {
        let new_register = register.wrapping_sub(1);

        self.registers.set_half_carry(register & 0x0F == 0x00);
        self.registers.set_zero(new_register == 0x00);
        self.registers.set_subtract(true);

        new_register
    }

    /// Sets `H` and `C` for an 8-bit addition (`A + value`).
    fn set_add_carry_flags8(&mut self, register: u8, value: u8) {
        self.registers
            .set_half_carry((register & 0x0F) + (value & 0x0F) > 0x0F);
        self.registers
            .set_carry((register as u16) + (value as u16) > 0xFF);
    }

    /// Sets `H` and `C` for an 8-bit subtraction (`A - value`).
    fn set_sub_borrow_flags8(&mut self, register: u8, value: u8) {
        self.registers
            .set_half_carry((register & 0x0F) < (value & 0x0F));
        self.registers.set_carry(register < value);
    }

    /// Sets `H` and `C` for a 16-bit addition (`HL + value`).
    fn set_add_carry_flags16(&mut self, register: u16, value: u16) {
        self.registers
            .set_half_carry((register & 0x0FFF) + (value & 0x0FFF) > 0x0FFF);
        self.registers
            .set_carry((register as u32) + (value as u32) > 0xFFFF);
    }

    /// Sets `H` and `C` for an 8-bit addition with carry-in (`ADC`).
    fn set_add_carry_flags_with_carry_in(&mut self, register: u8, value: u8, carry: u8) {
        let has_half_carry = (register & 0x0F) + (value & 0x0F) + carry > 0x0F;
        let has_carry = (register as u16) + (value as u16) + (carry as u16) > 0xFF;

        self.registers.set_half_carry(has_half_carry);
        self.registers.set_carry(has_carry);
    }

    /// Sets `H` and `C` for an 8-bit subtraction with borrow-in (`SBC`).
    fn set_sub_borrow_flags_with_borrow_in(&mut self, register: u8, value: u8, borrow: u8) {
        let has_half_borrow = (register & 0x0F) < (value & 0x0F) + borrow;
        let has_borrow = (register as u16) < (value as u16) + (borrow as u16);

        self.registers.set_half_carry(has_half_borrow);
        self.registers.set_carry(has_borrow);
    }

    /// Sets flags after `AND`: `Z` from the result, `N = 0`, `H = 1`, `C = 0`.
    fn set_and_flags(&mut self, value: u8) {
        self.registers.set_zero(value == 0);
        self.registers.set_subtract(false);
        self.registers.set_half_carry(true);
        self.registers.set_carry(false);
    }

    /// Applies the decimal-adjust algorithm to `A` based on `N`, `H`, and `C`.
    ///
    /// On addition it may also set `C` when a BCD overflow correction is
    /// applied; on subtraction it preserves `C`.
    fn apply_daa(&mut self, a: u8) -> u8 {
        let mut result = a;

        if self.registers.get_subtract() {
            if self.registers.get_half_carry() {
                result = result.wrapping_sub(0x06);
            }
            if self.registers.get_carry() {
                result = result.wrapping_sub(0x60);
            }
        } else {
            if self.registers.get_half_carry() || ((a & 0x0F) > 0x09) {
                result = result.wrapping_add(0x06);
            }
            if self.registers.get_carry() || (a > 0x99) {
                result = result.wrapping_add(0x60);
                self.registers.set_carry(true);
            }
        }
        result
    }

    /// Sets flags after `OR`/`XOR`: `Z` from the result, `N = H = C = 0`.
    fn set_or_flags(&mut self, value: u8) {
        self.registers.set_zero(value == 0);
        self.registers.set_subtract(false);
        self.registers.set_half_carry(false);
        self.registers.set_carry(false);
    }

    /// Executes an arithmetic, logical, or flag instruction and returns its
    /// T-cycle cost.
    ///
    /// `(HL)` operands are read/written via `tick_read`/`tick_write`, and
    /// 16-bit register updates use internal M-cycles/OAM corruption hooks as
    /// required by the timing model.
    pub(crate) fn execute_arithmetic(&mut self, instruction: ArithmeticInstruction) -> u8 {
        let t_cycles = instruction.t_cycles();

        match instruction {
            ArithmeticInstruction::Inc(register) => {
                let register_value = self.get_register8(&register);
                let value = self.increment_8bit(register_value);

                self.set_register8(&register, value);
            }
            ArithmeticInstruction::Dec(register) => {
                let register_value = self.get_register8(&register);
                let value = self.decrement_8bit(register_value);

                self.set_register8(&register, value);
            }
            ArithmeticInstruction::Inc16(register) => {
                let value = self.get_register16(&register);

                self.set_register16(&register, value.wrapping_add(1));
                self.tick_internal(1);

                self.handle_oam_write_corruption(value);
            }
            ArithmeticInstruction::Dec16(register) => {
                let value = self.get_register16(&register);

                self.set_register16(&register, value.wrapping_sub(1));
                self.tick_internal(1);

                self.handle_oam_write_corruption(value);
            }
            ArithmeticInstruction::AddHl(register) => {
                let hl = self.registers.get_hl();
                let register_value = self.get_register16(&register);

                self.tick_internal(1);
                let value = hl.wrapping_add(register_value);

                self.registers.set_subtract(false);
                self.set_add_carry_flags16(hl, register_value);

                self.registers.set_hl(value);
            }
            ArithmeticInstruction::AddSpImmediate => {
                let sp = self.registers.get_sp();
                let offset = self.fetch() as i8;
                let value = sp.wrapping_add_signed(offset as i16);

                self.set_flags_sp_plus_immediate(sp, offset);
                self.tick_internal(2);

                self.registers.set_sp(value);
            }

            ArithmeticInstruction::Add(register) => {
                let a = self.registers.get_a();
                let value = self.get_register8(&register);

                let new_a = a.wrapping_add(value);

                self.registers.set_zero(new_a == 0);
                self.registers.set_subtract(false);
                self.set_add_carry_flags8(a, value);

                self.registers.set_a(new_a);
            }
            ArithmeticInstruction::AddFromHl => {
                let hl = self.registers.get_hl();
                let a = self.registers.get_a();

                let value = self.tick_read(hl);

                let new_a = a.wrapping_add(value);

                self.registers.set_zero(new_a == 0);
                self.registers.set_subtract(false);
                self.set_add_carry_flags8(a, value);

                self.registers.set_a(new_a);
            }
            ArithmeticInstruction::AddImmediate => {
                let a = self.registers.get_a();
                let value = self.fetch();

                let new_a = a.wrapping_add(value);

                self.registers.set_zero(new_a == 0);
                self.registers.set_subtract(false);
                self.set_add_carry_flags8(a, value);

                self.registers.set_a(new_a);
            }
            ArithmeticInstruction::Adc(register) => {
                let a = self.registers.get_a();
                let value = self.get_register8(&register);
                let carry = self.registers.get_carry() as u8;

                let new_a = a.wrapping_add(value).wrapping_add(carry);

                self.registers.set_zero(new_a == 0);
                self.registers.set_subtract(false);
                self.set_add_carry_flags_with_carry_in(a, value, carry);

                self.registers.set_a(new_a);
            }
            ArithmeticInstruction::AdcFromHl => {
                let a = self.registers.get_a();
                let hl = self.registers.get_hl();
                let carry = self.registers.get_carry() as u8;

                let value = self.tick_read(hl);

                let new_a = a.wrapping_add(value).wrapping_add(carry);

                self.registers.set_zero(new_a == 0);
                self.registers.set_subtract(false);
                self.set_add_carry_flags_with_carry_in(a, value, carry);

                self.registers.set_a(new_a);
            }
            ArithmeticInstruction::AdcImmediate => {
                let a = self.registers.get_a();
                let value = self.fetch();
                let carry = self.registers.get_carry() as u8;

                let new_a = a.wrapping_add(value).wrapping_add(carry);

                self.registers.set_zero(new_a == 0);
                self.registers.set_subtract(false);
                self.set_add_carry_flags_with_carry_in(a, value, carry);

                self.registers.set_a(new_a);
            }
            ArithmeticInstruction::Sub(register) => {
                let a = self.registers.get_a();
                let value = self.get_register8(&register);

                let new_a = a.wrapping_sub(value);

                self.registers.set_zero(new_a == 0);
                self.registers.set_subtract(true);
                self.set_sub_borrow_flags8(a, value);

                self.registers.set_a(new_a);
            }
            ArithmeticInstruction::SubFromHl => {
                let hl = self.registers.get_hl();
                let a = self.registers.get_a();

                let value = self.tick_read(hl);

                let new_a = a.wrapping_sub(value);

                self.registers.set_zero(new_a == 0);
                self.registers.set_subtract(true);
                self.set_sub_borrow_flags8(a, value);

                self.registers.set_a(new_a);
            }
            ArithmeticInstruction::SubImmediate => {
                let a = self.registers.get_a();
                let value = self.fetch();

                let new_a = a.wrapping_sub(value);

                self.registers.set_zero(new_a == 0);
                self.registers.set_subtract(true);
                self.set_sub_borrow_flags8(a, value);

                self.registers.set_a(new_a);
            }
            ArithmeticInstruction::Sbc(register) => {
                let a = self.registers.get_a();
                let value = self.get_register8(&register);
                let borrow = self.registers.get_carry() as u8;

                let new_a = a.wrapping_sub(value).wrapping_sub(borrow);

                self.registers.set_zero(new_a == 0);
                self.registers.set_subtract(true);
                self.set_sub_borrow_flags_with_borrow_in(a, value, borrow);

                self.registers.set_a(new_a);
            }
            ArithmeticInstruction::SbcFromHl => {
                let a = self.registers.get_a();
                let hl = self.registers.get_hl();
                let borrow = self.registers.get_carry() as u8;

                let value = self.tick_read(hl);

                let new_a = a.wrapping_sub(value).wrapping_sub(borrow);

                self.registers.set_zero(new_a == 0);
                self.registers.set_subtract(true);
                self.set_sub_borrow_flags_with_borrow_in(a, value, borrow);

                self.registers.set_a(new_a);
            }
            ArithmeticInstruction::SbcImmediate => {
                let a = self.registers.get_a();
                let value = self.fetch();
                let borrow = self.registers.get_carry() as u8;

                let new_a = a.wrapping_sub(value).wrapping_sub(borrow);

                self.registers.set_zero(new_a == 0);
                self.registers.set_subtract(true);
                self.set_sub_borrow_flags_with_borrow_in(a, value, borrow);

                self.registers.set_a(new_a);
            }
            ArithmeticInstruction::And(register) => {
                let a = self.registers.get_a();
                let value = self.get_register8(&register) & a;

                self.set_and_flags(value);
                self.registers.set_a(value);
            }
            ArithmeticInstruction::AndFromHl => {
                let a = self.registers.get_a();
                let hl = self.registers.get_hl();

                let value = self.tick_read(hl) & a;

                self.set_and_flags(value);
                self.registers.set_a(value);
            }
            ArithmeticInstruction::AndImmediate => {
                let a = self.registers.get_a();
                let value = self.fetch() & a;

                self.set_and_flags(value);
                self.registers.set_a(value);
            }
            ArithmeticInstruction::Or(register) => {
                let a = self.registers.get_a();
                let value = self.get_register8(&register) | a;

                self.set_or_flags(value);
                self.registers.set_a(value);
            }
            ArithmeticInstruction::OrFromHl => {
                let a = self.registers.get_a();
                let hl = self.registers.get_hl();

                let value = self.tick_read(hl) | a;

                self.set_or_flags(value);
                self.registers.set_a(value);
            }
            ArithmeticInstruction::OrImmediate => {
                let a = self.registers.get_a();
                let value = self.fetch() | a;

                self.set_or_flags(value);
                self.registers.set_a(value);
            }
            ArithmeticInstruction::Xor(register) => {
                let a = self.registers.get_a();
                let value = self.get_register8(&register) ^ a;

                self.set_or_flags(value);
                self.registers.set_a(value);
            }
            ArithmeticInstruction::XorFromHl => {
                let a = self.registers.get_a();
                let hl = self.registers.get_hl();

                let value = self.tick_read(hl) ^ a;

                self.set_or_flags(value);
                self.registers.set_a(value);
            }
            ArithmeticInstruction::XorImmediate => {
                let a = self.registers.get_a();
                let value = self.fetch() ^ a;

                self.set_or_flags(value);
                self.registers.set_a(value);
            }
            ArithmeticInstruction::Cp(register) => {
                let a = self.registers.get_a();
                let value = self.get_register8(&register);

                let result = a.wrapping_sub(value);

                self.registers.set_zero(result == 0);
                self.registers.set_subtract(true);
                self.set_sub_borrow_flags8(a, value);
            }
            ArithmeticInstruction::CpFromHl => {
                let hl = self.registers.get_hl();
                let a = self.registers.get_a();

                let value = self.tick_read(hl);

                let result = a.wrapping_sub(value);

                self.registers.set_zero(result == 0);
                self.registers.set_subtract(true);
                self.set_sub_borrow_flags8(a, value);
            }
            ArithmeticInstruction::CpImmediate => {
                let a = self.registers.get_a();
                let value = self.fetch();

                let result = a.wrapping_sub(value);

                self.registers.set_zero(result == 0);
                self.registers.set_subtract(true);
                self.set_sub_borrow_flags8(a, value);
            }
            ArithmeticInstruction::Daa => {
                let a = self.registers.get_a();

                let new_a = self.apply_daa(a);

                self.registers.set_zero(new_a == 0);
                self.registers.set_half_carry(false);
                self.registers.set_a(new_a);
            }
            ArithmeticInstruction::Cpl => {
                let a = self.registers.get_a();

                self.registers.set_subtract(true);
                self.registers.set_half_carry(true);

                self.registers.set_a(!a);
            }
            ArithmeticInstruction::Scf => {
                self.registers.set_subtract(false);
                self.registers.set_half_carry(false);
                self.registers.set_carry(true);
            }
            ArithmeticInstruction::Ccf => {
                let carry = self.registers.get_carry();

                self.registers.set_subtract(false);
                self.registers.set_half_carry(false);
                self.registers.set_carry(!carry);
            }
            ArithmeticInstruction::IncFromHl => {
                let hl = self.registers.get_hl();
                let value = self.tick_read(hl).wrapping_add(1);

                self.registers.set_zero(value == 0);
                self.registers.set_subtract(false);
                self.registers.set_half_carry(value & 0x0F == 0x00);

                self.tick_write(hl, value);
            }
            ArithmeticInstruction::DecFromHl => {
                let hl = self.registers.get_hl();
                let value = self.tick_read(hl).wrapping_sub(1);

                self.registers.set_zero(value == 0);
                self.registers.set_subtract(true);
                self.registers.set_half_carry(value & 0x0F == 0x0F);

                self.tick_write(hl, value);
            }
        }
        t_cycles
    }
}
