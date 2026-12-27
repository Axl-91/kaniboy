//! KaniBoy — a Game Boy DMG emulator written in Rust.
//!
//! The crate is organized around the hardware components of the original
//! Game Boy. [`Emulator`] is the main facade used by frontends and test
//! runners: it owns a [`cpu::Cpu`], which in turn owns the [`memory::MemoryBus`]
//! that routes every read and write to the appropriate device.
//!
//! # Modules
//!
//! - [`emulator`] — high-level facade for stepping the machine and exchanging
//!   frames, audio, input, and cartridge saves.
//! - [`cpu`] — SM83 CPU, registers, interrupts, and instruction decoding/execution.
//! - [`memory`] — address map and memory bus connecting all components.
//! - [`cartridge`] — ROM header parsing, memory bank controllers, and battery saves.
//! - [`bootrom`] — optional 256-byte boot ROM overlay.
//! - [`ppu`] — pixel processing unit: modes, fetchers, FIFOs, sprites, and framebuffer.
//! - [`apu`] — audio processing unit: four sound channels and stereo mixing.
//! - [`timer`] — divider and programmable timer registers.
//! - [`dma`] — OAM DMA controller.
//! - [`joypad`] — active-low button matrix.
//! - [`serial`] — serial transfer register capture for test ROMs.
//! - [`frontend`] — winit/pixels window, input handling, and cpal audio output.
//!
//! # Execution model
//!
//! Time advances in T-cycles (4,194,304 per second). Calling [`Emulator::step`]
//! executes one CPU instruction or interrupt service routine and returns the
//! number of T-cycles it consumed. Every memory access made by the CPU ticks
//! the bus by the same amount, so the PPU, APU, timer, and DMA stay synchronized
//! with the CPU without a separate global clock loop.
//!
//! The PPU exposes a 160×144 framebuffer of 2-bit DMG shade indices (already
//! palette-mapped); the APU exposes stereo floating-point samples. Both are
//! consumed by the frontend through [`Emulator::get_framebuffer`] and
//! [`Emulator::take_audio_samples`].
//!
//! # Binaries
//!
//! Besides the graphical emulator (`src/main.rs`), the crate ships headless
//! runners for the Blargg, Mooneye, and gbmicrotest ROM suites under `src/bin/`.

pub mod apu;
pub mod bootrom;
pub mod cartridge;
pub mod cpu;
pub mod dma;
pub mod emulator;
pub mod frontend;
pub mod joypad;
pub mod memory;
pub mod ppu;
pub mod serial;
pub mod timer;

pub use emulator::Emulator;
