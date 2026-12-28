//! Game Boy SM83 CPU implementation.
//!
//! [`Cpu`] owns the register file (`registers::Registers` — private to this
//! module) and the [`MemoryBus`]. Its execution loop is driven by [`Cpu::step`],
//! which fetches an opcode, decodes it via `instructions::decode` (or
//! `instructions::decode_cb` after a `0xCB` prefix), and dispatches execution
//! to the instruction family modules under `instructions`.
//!
//! Timing is expressed in T-cycles (4 per M-cycle). Every CPU memory access
//! advances the bus by 4 T-cycles through `tick_read`/`tick_write`, and internal
//! delays use `tick_internal`, keeping the PPU, APU, timer, and DMA in sync.
//! `step` debug-asserts that the number of cycles actually ticked matches the
//! value returned to the caller.
//!
//! Hardware quirks implemented here include the delayed `EI` interrupt enable,
//! the `HALT` bug when interrupts are pending with `IME` off, interrupt
//! servicing with `IE` corruption at `$FFFF`, and OAM corruption hooks for
//! CPU accesses during the PPU's OAM search.

mod instructions;
mod interrupt;
mod registers;

#[cfg(test)]
mod tests;

use crate::{
    cpu::instructions::*, joypad::Button, memory::MemoryBus, ppu::oam_corrupt::OamCorruption,
};
use log::debug;
use registers::Registers;
use std::io;

/// Cycles consumed when `STOP` is active or a HALT wakes without IME.
const NON_CYCLES: u8 = 0x00;
/// Cycles consumed by one idle M-cycle while halted.
const HALT_CYCLES: u8 = 0x04;
/// T-cycles per memory access (one M-cycle).
const TICK_CYCLES: u8 = 0x04;

/// Start of the OAM region whose CPU accesses can trigger OAM corruption.
const OAM_START_ADDRESS: u16 = 0xFE00;
/// End of the OAM region (includes unusable memory up to `$FEFF`).
const OAM_END_ADDRESS: u16 = 0xFEFF;

/// Represents the Game Boy CPU and its connection to the memory bus.
pub struct Cpu {
    registers: Registers,
    bus: MemoryBus,
    /// Interrupt master enable; gates interrupt dispatch.
    ime: bool,
    /// Delayed IME enable scheduled by `EI`, applied before the next instruction.
    ime_schedule: bool,
    /// True while executing in low-power HALT state.
    halted: bool,
    /// HALT bug active: the next opcode fetch skips the PC increment once.
    halt_bug: bool,
    /// True after `STOP` (no cycles are consumed until a wake-up is modeled).
    stopped: bool,
    /// Total T-cycles produced by CPU-ticked operations.
    total_t_cycles: u64,
}

impl Cpu {
    /// Creates a CPU using power-on registers when a boot ROM is enabled, or
    /// DMG post-boot registers (`PC = $0100`) otherwise.
    pub(crate) fn new(bus: MemoryBus) -> Self {
        let registers = if bus.is_boot_rom_enabled() {
            Registers::power_on()
        } else {
            Registers::post_boot()
        };

        Self {
            registers,
            bus,
            ime: false,
            ime_schedule: false,
            halted: false,
            halt_bug: false,
            stopped: false,
            total_t_cycles: 0,
        }
    }

    /// Returns the completed 160×144 shade-index framebuffer from the PPU.
    pub(crate) fn get_framebuffer(&self) -> &[u8] {
        self.bus.get_framebuffer()
    }

    /// Drains queued stereo audio samples from the APU.
    pub(crate) fn take_audio_samples(&mut self) -> Vec<(f32, f32)> {
        self.bus.take_audio_samples()
    }

    /// Persists battery-backed cartridge RAM, if any.
    pub(crate) fn save(&self) -> io::Result<()> {
        self.bus.save()
    }

    /// Reads a byte from the bus without ticking any hardware clocks.
    pub(crate) fn peek(&self, address: u16) -> u8 {
        self.bus.read(address)
    }

    /// Reports a button press to the joypad on the bus.
    pub(crate) fn joypad_press(&mut self, button: Button) {
        self.bus.joypad_press(button)
    }

    /// Reports a button release to the joypad on the bus.
    pub(crate) fn joypad_release(&mut self, button: Button) {
        self.bus.joypad_release(button)
    }

    /// Triggers read+write OAM corruption if `value` is an OAM address and the
    /// PPU is in OAM search mode (e.g. `LD (HL+),A` / `LD A,(HL+)`).
    fn handle_oam_read_write_corruption(&mut self, value: u16) {
        let is_oam_address = (OAM_START_ADDRESS..=OAM_END_ADDRESS).contains(&value);

        if is_oam_address && self.bus.is_oam_search() {
            self.bus.oam_corrupt(OamCorruption::ReadWrite);
        }
    }

    /// Triggers write OAM corruption if `value` is an OAM address and the PPU
    /// is in OAM search mode (e.g. stack and 16-bit INC/DEC accesses).
    fn handle_oam_write_corruption(&mut self, value: u16) {
        let is_oam_address = (OAM_START_ADDRESS..=OAM_END_ADDRESS).contains(&value);

        if is_oam_address && self.bus.is_oam_search() {
            self.bus.oam_corrupt(OamCorruption::Write);
        }
    }

    /// Performs a bus read and advances both the CPU and bus by one M-cycle.
    fn tick_read(&mut self, address: u16) -> u8 {
        self.total_t_cycles = self.total_t_cycles.wrapping_add(TICK_CYCLES as u64);

        let value = self.bus.read(address);

        self.bus.tick(TICK_CYCLES);
        value
    }

    /// Performs a bus write and advances both the CPU and bus by one M-cycle.
    fn tick_write(&mut self, address: u16, value: u8) {
        self.total_t_cycles = self.total_t_cycles.wrapping_add(TICK_CYCLES as u64);

        self.bus.write(address, value);
        self.bus.tick(TICK_CYCLES);
    }

    /// Advances the CPU and bus by `m_cycles` M-cycles without a memory access.
    fn tick_internal(&mut self, m_cycles: u8) {
        let amount_t_cycles = TICK_CYCLES * m_cycles;
        self.total_t_cycles = self.total_t_cycles.wrapping_add(amount_t_cycles as u64);

        self.bus.tick(amount_t_cycles);
    }

    /// Returns the total number of T-cycles produced by CPU-ticked operations.
    pub(crate) fn get_total_ticks(&self) -> u64 {
        self.total_t_cycles
    }

    /// Fetches the next opcode from memory and advances the program counter.
    ///
    /// When the HALT bug is active, the PC is not incremented for this fetch
    /// and the bug flag is cleared.
    fn fetch(&mut self) -> u8 {
        let pc = self.registers.get_pc();
        let opcode = self.tick_read(pc);

        if self.halt_bug {
            self.halt_bug = false;
        } else {
            let next_pc = pc.wrapping_add(1);
            self.registers.set_pc(next_pc);
        }
        opcode
    }

    fn get_register8(&self, register: &Register8) -> u8 {
        match register {
            Register8::A => self.registers.get_a(),
            Register8::B => self.registers.get_b(),
            Register8::C => self.registers.get_c(),
            Register8::D => self.registers.get_d(),
            Register8::E => self.registers.get_e(),
            Register8::H => self.registers.get_h(),
            Register8::L => self.registers.get_l(),
        }
    }

    fn set_register8(&mut self, register: &Register8, value: u8) {
        match register {
            Register8::A => self.registers.set_a(value),
            Register8::B => self.registers.set_b(value),
            Register8::C => self.registers.set_c(value),
            Register8::D => self.registers.set_d(value),
            Register8::E => self.registers.set_e(value),
            Register8::H => self.registers.set_h(value),
            Register8::L => self.registers.set_l(value),
        }
    }

    fn get_register16(&self, register: &Register16) -> u16 {
        match register {
            Register16::BC => self.registers.get_bc(),
            Register16::DE => self.registers.get_de(),
            Register16::HL => self.registers.get_hl(),
            Register16::SP => self.registers.get_sp(),
        }
    }

    fn set_register16(&mut self, register: &Register16, value: u16) {
        match register {
            Register16::BC => self.registers.set_bc(value),
            Register16::DE => self.registers.set_de(value),
            Register16::HL => self.registers.set_hl(value),
            Register16::SP => self.registers.set_sp(value),
        }
    }

    /// Sets Z=0, N=0, H and C for `ADD SP,e8` and `LD HL,SP+e8`.
    ///
    /// Half-carry and carry are computed from the low nibble/byte of the signed
    /// offset treated as an unsigned byte, as on DMG hardware.
    fn set_flags_sp_plus_immediate(&mut self, sp: u16, offset: i8) {
        let offset = offset as u8;

        self.registers.set_zero(false);
        self.registers.set_subtract(false);
        self.registers
            .set_half_carry((sp & 0x000F) + (offset as u16 & 0x000F) > 0x000F);

        self.registers
            .set_carry((sp & 0x00FF) + offset as u16 > 0x00FF);
    }

    /// Enables IME at the start of the instruction following `EI`.
    fn check_ime(&mut self, pending_ime: bool) {
        if pending_ime {
            self.ime = true;
            self.ime_schedule = false;
        }
    }

    /// Applies scheduled IME and dispatches a decoded instruction to its
    /// family executor, returning the consumed T-cycles.
    fn execute(&mut self, instruction: Instruction) -> u8 {
        self.check_ime(self.ime_schedule);

        match instruction {
            Instruction::Nop => 4,

            Instruction::Load(instruction) => self.execute_load(instruction),

            Instruction::Arithmetic(instruction) => self.execute_arithmetic(instruction),

            Instruction::Stack(instruction) => self.execute_stack(instruction),

            Instruction::Rotation(instruction) => self.execute_rotation(instruction),

            Instruction::Control(instruction) => self.execute_control(instruction),
            Instruction::Cb => {
                let opcode = self.fetch();
                let instruction = decode_cb(opcode);

                self.execute_cb(instruction)
            }
        }
    }

    /// Takes the next captured serial byte from the bus, if any.
    pub(crate) fn take_serial_output(&mut self) -> Option<u8> {
        self.bus.take_serial_output()
    }

    /// Executes one CPU step and returns the number of T-cycles consumed.
    ///
    /// Priority: `STOP` (0 cycles) → `HALT` wait/wake → enabled interrupt with
    /// `IE & IF != 0` → fetch, decode, and execute one instruction.
    pub(crate) fn step(&mut self) -> u8 {
        let pc = self.registers.get_pc();
        debug!(
            target: "CPU",
            "PC: {:#06x} | T-Cycles: {} | Executing: {:#04x}",
            pc,
            self.total_t_cycles,
            self.bus.read(pc)
        );

        let prev_ticks = self.get_total_ticks();

        if self.stopped {
            return NON_CYCLES;
        }
        if self.halted {
            return self.step_halted();
        }

        if self.ime
            && let Some(interruption) = self.check_interruption()
        {
            let t_cycles_interrupt = self.handle_interruption(interruption);

            let current_ticks = self.get_total_ticks();
            debug_assert_eq!(current_ticks - prev_ticks, t_cycles_interrupt as u64);

            return t_cycles_interrupt;
        }
        let opcode = self.fetch();
        let instruction = decode(opcode);

        let real_t = self.execute(instruction);

        let current_ticks = self.get_total_ticks();

        debug_assert_eq!(current_ticks - prev_ticks, real_t as u64);

        real_t
    }

    /// Advances one M-cycle while halted, waking when an interrupt in
    /// `IE & IF` appears; services it only when `IME` is enabled.
    fn step_halted(&mut self) -> u8 {
        debug!(target: "Halt Mode", "Starting...");
        let prev_ticks = self.get_total_ticks();

        let Some(interruption) = self.check_interruption() else {
            debug!(target: "Halt Mode", "Interruption not founded");

            // HALT without interruptions consumes 4 T-Cycles.
            self.tick_internal(1);
            let current_ticks = self.get_total_ticks();
            debug_assert_eq!(current_ticks - prev_ticks, HALT_CYCLES as u64);

            return HALT_CYCLES;
        };

        debug!(
            target: "Halt Mode",
            "Interruption found: {:?}, halted Mode Goes Off",
            interruption
        );

        self.halted = false;

        if self.ime {
            let t_cycles_interrupt = self.handle_interruption(interruption);
            let current_ticks = self.get_total_ticks();

            debug_assert_eq!(current_ticks - prev_ticks, t_cycles_interrupt as u64);

            t_cycles_interrupt
        } else {
            NON_CYCLES
        }
    }
}
