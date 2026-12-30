use rand::RngExt;

use crate::cartridge::Cartridge;
use crate::cartridge::mbc::create_mbc1;
use crate::memory::MemoryBus;
use crate::memory::map::{ROM_BANK_SIZE, WRAM_END, WRAM_START};

use super::*;

/// Address where the Game Boy starts executing the game after the boot sequence.
const GAME_ENTRY_POINT: u16 = 0x0100;

/// Stable WRAM address with room on both sides for 16-bit stack/pointer tests.
const TEST_WRAM_ADDRESS: u16 = WRAM_START + 0x0100;

fn create_cpu_with_program(program: &[u8]) -> Cpu {
    let mut rom = vec![0; ROM_BANK_SIZE * 2];
    let start = GAME_ENTRY_POINT as usize;
    rom[start..start + program.len()].copy_from_slice(program);

    let mbc = create_mbc1(false, 0);
    let cartridge = Cartridge::new(rom, mbc);
    let bus = MemoryBus::new(cartridge);

    Cpu::new(bus)
}

fn create_cpu(opcode: u8, low_value: Option<u8>, high_value: Option<u8>) -> Cpu {
    let mut program = vec![opcode];

    if let Some(value) = low_value {
        program.push(value);
    }

    if let Some(value) = high_value {
        program.push(value);
    }

    create_cpu_with_program(&program)
}

fn test_wram_address() -> u16 {
    TEST_WRAM_ADDRESS
}

mod arithmetic;
mod cb;
mod control;
mod fetch;
mod load;
mod rotation;
mod stack;
mod timer;
