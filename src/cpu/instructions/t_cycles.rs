//! Nominal T-cycle costs for decoded CPU instructions.
//!
//! Each `t_cycles` method returns the documented execution time of an
//! instruction, including its opcode fetch (and the `0xCB` prefix fetch for
//! [`CbInstruction`] / [`CbRotation`]). Executors return these values from
//! `execute_*` while issuing `tick_read`, `tick_write`, and `tick_internal`
//! calls for the extra M-cycles beyond the opcode fetch, so the CPU and bus
//! advance in lockstep.
//!
//! Conditional control-flow instructions use [`ControlInstruction::t_cycles_conditional`]
//! to distinguish taken and untaken branches; calling `t_cycles` on a
//! conditional variant is a programming error.

use super::*;

/// Timing for 8-bit and 16-bit loads and stores.
impl LoadInstruction {
    /// Returns the nominal T-cycle cost of this load instruction.
    pub(crate) fn t_cycles(&self) -> u8 {
        match self {
            LoadInstruction::Load8Immediate(_) => 8,
            LoadInstruction::Load8Register(_, _) => 4,
            LoadInstruction::Load8FromHl(_) => 8,
            LoadInstruction::Load8ToHl(_) => 8,
            LoadInstruction::Load8ToHlImmediate => 12,
            LoadInstruction::Load8FromBc => 8,
            LoadInstruction::Load8FromDe => 8,
            LoadInstruction::Load8ToBc => 8,
            LoadInstruction::Load8ToDe => 8,
            LoadInstruction::Load8FromAddress => 16,
            LoadInstruction::Load8ToAddress => 16,

            LoadInstruction::Load16Immediate(_) => 12,
            LoadInstruction::Load16ToAddress(_) => 20,
            LoadInstruction::LoadSpFromHl => 8,
            LoadInstruction::LoadHlFromSpPlusImmediate => 12,

            LoadInstruction::Load8ToHighAddress => 12,
            LoadInstruction::Load8FromHighAddress => 12,
            LoadInstruction::Load8ToHighRegister => 8,
            LoadInstruction::Load8FromHighRegister => 8,

            LoadInstruction::Load8ToAddressHlIncrement => 8,
            LoadInstruction::Load8ToAddressHlDecrement => 8,
            LoadInstruction::Load8FromAddressHlIncrement => 8,
            LoadInstruction::Load8FromAddressHlDecrement => 8,
        }
    }
}

/// Timing for arithmetic, logical, increment/decrement, and flag instructions.
impl ArithmeticInstruction {
    /// Returns the nominal T-cycle cost of this arithmetic instruction.
    pub(crate) fn t_cycles(&self) -> u8 {
        match self {
            ArithmeticInstruction::Inc(_) => 4,
            ArithmeticInstruction::Dec(_) => 4,

            ArithmeticInstruction::Inc16(_) => 8,
            ArithmeticInstruction::Dec16(_) => 8,
            ArithmeticInstruction::AddHl(_) => 8,
            ArithmeticInstruction::AddSpImmediate => 16,

            ArithmeticInstruction::Add(_) => 4,
            ArithmeticInstruction::AddFromHl => 8,
            ArithmeticInstruction::AddImmediate => 8,

            ArithmeticInstruction::Adc(_) => 4,
            ArithmeticInstruction::AdcFromHl => 8,
            ArithmeticInstruction::AdcImmediate => 8,

            ArithmeticInstruction::Sub(_) => 4,
            ArithmeticInstruction::SubFromHl => 8,
            ArithmeticInstruction::SubImmediate => 8,

            ArithmeticInstruction::Sbc(_) => 4,
            ArithmeticInstruction::SbcFromHl => 8,
            ArithmeticInstruction::SbcImmediate => 8,

            ArithmeticInstruction::And(_) => 4,
            ArithmeticInstruction::AndFromHl => 8,
            ArithmeticInstruction::AndImmediate => 8,

            ArithmeticInstruction::Or(_) => 4,
            ArithmeticInstruction::OrFromHl => 8,
            ArithmeticInstruction::OrImmediate => 8,

            ArithmeticInstruction::Xor(_) => 4,
            ArithmeticInstruction::XorFromHl => 8,
            ArithmeticInstruction::XorImmediate => 8,

            ArithmeticInstruction::Cp(_) => 4,
            ArithmeticInstruction::CpFromHl => 8,
            ArithmeticInstruction::CpImmediate => 8,

            ArithmeticInstruction::Daa => 4,
            ArithmeticInstruction::Cpl => 4,
            ArithmeticInstruction::Scf => 4,
            ArithmeticInstruction::Ccf => 4,

            ArithmeticInstruction::IncFromHl => 12,
            ArithmeticInstruction::DecFromHl => 12,
        }
    }
}

/// Timing for `PUSH` and `POP`.
impl StackInstruction {
    /// Returns the nominal T-cycle cost (`16` for `PUSH`, `12` for `POP`).
    pub(crate) fn t_cycles(&self) -> u8 {
        match self {
            StackInstruction::Push(_) => 16,
            StackInstruction::Pop(_) => 12,
        }
    }
}

/// Timing for accumulator-only rotations (`RLCA`, `RLA`, `RRCA`, `RRA`).
impl RotationInstruction {
    /// Returns the nominal T-cycle cost (always `4`).
    pub(crate) fn t_cycles(&self) -> u8 {
        match self {
            RotationInstruction::Rlca => 4,
            RotationInstruction::Rla => 4,
            RotationInstruction::Rrca => 4,
            RotationInstruction::Rra => 4,
        }
    }
}

/// Timing for jumps, calls, returns, restarts, and CPU control instructions.
impl ControlInstruction {
    /// Returns the T-cycle cost of an unconditional control instruction.
    ///
    /// Conditional variants require [`Self::t_cycles_conditional`] instead.
    pub(crate) fn t_cycles(&self) -> u8 {
        match self {
            ControlInstruction::Rst(_) => 16,
            ControlInstruction::JpHl => 4,
            ControlInstruction::Stop => 4,
            ControlInstruction::Halt => 4,
            ControlInstruction::DisableInterrupts => 4,
            ControlInstruction::EnableInterrupts => 4,
            ControlInstruction::Reti => 16,
            ControlInstruction::Ret(None) => 16,

            _ => unreachable!("Conditional instruction requires a condition result"),
        }
    }

    /// Returns the T-cycle cost of a conditional `JR`, `JP`, `CALL`, or `RET`
    /// based on whether its condition was met (taken branches cost more).
    pub(crate) fn t_cycles_conditional(&self, condition_met: bool) -> u8 {
        match self {
            ControlInstruction::Jr(_) => {
                if condition_met {
                    12
                } else {
                    8
                }
            }
            ControlInstruction::Jp(_) => {
                if condition_met {
                    16
                } else {
                    12
                }
            }
            ControlInstruction::Call(_) => {
                if condition_met {
                    24
                } else {
                    12
                }
            }
            ControlInstruction::Ret(_) => {
                if condition_met {
                    20
                } else {
                    8
                }
            }
            _ => unreachable!("Instruction is not conditional"),
        }
    }
}

/// Timing for CB-prefixed rotate and shift operations.
impl CbRotation {
    /// Returns the nominal T-cycle cost (`8` for register operands,
    /// `16` for `(HL)` variants).
    pub(crate) fn t_cycles(&self) -> u8 {
        match self {
            CbRotation::Rlc(_) => 8,
            CbRotation::Rrc(_) => 8,
            CbRotation::Rl(_) => 8,
            CbRotation::Rr(_) => 8,
            CbRotation::Sla(_) => 8,
            CbRotation::Sra(_) => 8,
            CbRotation::Swap(_) => 8,
            CbRotation::Srl(_) => 8,
            _ => 16,
        }
    }
}

/// Timing for all CB-prefixed instructions.
impl CbInstruction {
    /// Returns the nominal T-cycle cost, delegating rotations to
    /// [`CbRotation::t_cycles`].
    pub(crate) fn t_cycles(&self) -> u8 {
        match self {
            CbInstruction::Bit(_, _) => 8,
            CbInstruction::BitFromHl(_) => 12,

            CbInstruction::Res(_, _) => 8,
            CbInstruction::ResFromHl(_) => 16,

            CbInstruction::Set(_, _) => 8,
            CbInstruction::SetFromHl(_) => 16,

            CbInstruction::Rotation(instruction) => instruction.t_cycles(),
        }
    }
}
