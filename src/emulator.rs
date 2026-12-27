//! High-level facade over the emulated Game Boy hardware.
//!
//! [`Emulator`] hides the internal [`crate::cpu::Cpu`] and
//! [`crate::memory::MemoryBus`] wiring behind the operations a frontend or test
//! runner needs: stepping the machine, reading the framebuffer and audio
//! samples, forwarding joypad events, inspecting memory, and persisting
//! battery-backed cartridge RAM.

use crate::{bootrom::BootRom, cartridge::Cartridge, cpu::Cpu, joypad::Button, memory::MemoryBus};
use std::io;

/// An initialized Game Boy DMG system, ready to execute instructions.
///
/// The title comes from the cartridge header and is used by the frontend for
/// the window title and screenshot names.
pub struct Emulator {
    title: String,
    cpu: Cpu,
}

impl Emulator {
    /// Starts at the cartridge entry point (`$0100`), skipping the boot ROM.
    ///
    /// All hardware components are initialized to their DMG post-boot state.
    pub fn new(cartridge: Cartridge) -> Self {
        Self::from_bus(cartridge.get_title(), MemoryBus::new(cartridge))
    }

    /// Runs `boot_rom` first, as on real hardware.
    ///
    /// Hardware components start in their power-on state and the boot ROM
    /// overlays `$0000..=$00FF` until the guest writes a nonzero value to
    /// `$FF50`.
    pub fn with_boot_rom(cartridge: Cartridge, boot_rom: BootRom) -> Self {
        Self::from_bus(
            cartridge.get_title(),
            MemoryBus::with_boot_rom(cartridge, boot_rom),
        )
    }

    fn from_bus(title: String, bus: MemoryBus) -> Self {
        Self {
            title,
            cpu: Cpu::new(bus),
        }
    }

    /// Returns the game title extracted from the cartridge header.
    pub fn get_title(&self) -> String {
        self.title.clone()
    }

    /// Executes one CPU instruction (or one interrupt service) and returns the
    /// number of T-cycles it consumed.
    ///
    /// While the CPU is halted, this advances the halted state by 4 T-cycles;
    /// while stopped via `STOP`, it returns `0`.
    pub fn step(&mut self) -> u8 {
        self.cpu.step()
    }

    /// Takes the next byte written to the serial data register (`SB`) with
    /// transfer start (`SC` bit 7) set, if any.
    ///
    /// Used by the test ROM runners to read pass/fail messages.
    pub fn take_serial_output(&mut self) -> Option<u8> {
        self.cpu.take_serial_output()
    }

    /// Reads a byte at `address` without advancing any hardware clocks or
    /// triggering side effects.
    ///
    /// Useful for inspecting HRAM test results from headless runners.
    pub fn peek(&self, address: u16) -> u8 {
        self.cpu.peek(address)
    }

    /// Reports a button press to the joypad, potentially raising a joypad
    /// interrupt on a `1 -> 0` transition of the selected lines.
    pub fn press_button(&mut self, button: Button) {
        self.cpu.joypad_press(button);
    }

    /// Reports a button release to the joypad.
    pub fn release_button(&mut self, button: Button) {
        self.cpu.joypad_release(button);
    }

    /// Returns the completed 160×144 framebuffer as row-major 2-bit DMG shade
    /// indices (`0` lightest through `3` darkest), after palette mapping.
    pub fn get_framebuffer(&self) -> &[u8] {
        self.cpu.get_framebuffer()
    }

    /// Drains the stereo `(left, right)` audio samples produced since the last
    /// call, at 44,100 Hz.
    pub fn take_audio_samples(&mut self) -> Vec<(f32, f32)> {
        self.cpu.take_audio_samples()
    }

    /// Writes battery-backed cartridge RAM to its `.sav` file, if the loaded
    /// cartridge has a battery.
    pub fn save(&self) -> io::Result<()> {
        self.cpu.save()
    }
}
