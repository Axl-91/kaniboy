use crate::{
    bootrom::{BOOT_ROM_SIZE, BootRom},
    cartridge::{Cartridge, mbc::create_mbc1},
    joypad::Button,
    memory::{
        MemoryBus,
        map::{
            BOOT_ROM_DISABLE_ADDRESS, CARTRIDGE_RAM_START, CARTRIDGE_ROM_END, CARTRIDGE_ROM_START,
            DMA_ADDRESS, ECHO_RAM_END, ECHO_RAM_START, HRAM_END, HRAM_START,
            INTERRUPT_ENABLE_ADDRESS, INTERRUPT_FLAG_ADDRESS, JOYPAD_ADDRESS, OAM_END, OAM_START,
            RAM_BANK_SIZE, ROM_BANK_SIZE, UNUSABLE_MEMORY_END, UNUSABLE_MEMORY_START, VRAM_END,
            VRAM_START, WRAM_END, WRAM_START,
        },
    },
};

fn bus_with_rom(rom: Vec<u8>) -> MemoryBus {
    let mbc = create_mbc1(false, RAM_BANK_SIZE);
    MemoryBus::new(Cartridge::new(rom, mbc))
}

fn test_bus() -> MemoryBus {
    bus_with_rom(vec![0; ROM_BANK_SIZE * 4])
}

/// Ticks the bus in chunks accepted by `MemoryBus::tick` (`u8`).
fn tick(bus: &mut MemoryBus, t_cycles: u32) {
    let mut remaining = t_cycles;
    while remaining > 0 {
        let chunk = remaining.min(u32::from(u8::MAX)) as u8;
        bus.tick(chunk);
        remaining -= u32::from(chunk);
    }
}

fn pattern(offset: usize) -> u8 {
    (offset as u8).wrapping_mul(0x2B).wrapping_add(0x17)
}

mod cartridge {
    use super::*;

    #[test]
    fn reads_fixed_and_switchable_rom_banks() {
        let mut rom = vec![0; ROM_BANK_SIZE * 4];
        for (bank, chunk) in rom.chunks_mut(ROM_BANK_SIZE).enumerate() {
            chunk.fill(bank as u8 + 1);
        }
        let mut bus = bus_with_rom(rom);

        assert_eq!(bus.read(CARTRIDGE_ROM_START), 1);
        assert_eq!(bus.read(0x3FFF), 1);
        assert_eq!(bus.read(0x4000), 2);

        for (bank, expected) in [(2, 3), (3, 4)] {
            bus.write(0x2000, bank);
            assert_eq!(bus.read(0x4000), expected);
            assert_eq!(bus.read(CARTRIDGE_ROM_END), expected);
            assert_eq!(
                bus.read(CARTRIDGE_ROM_START),
                1,
                "fixed bank must not change"
            );
        }
    }

    #[test]
    fn external_ram_requires_mbc_enable() {
        let mut bus = test_bus();

        assert_eq!(bus.read(CARTRIDGE_RAM_START), 0xFF);
        bus.write(CARTRIDGE_RAM_START, 0x5A); // ignored while disabled
        assert_eq!(bus.read(CARTRIDGE_RAM_START), 0xFF);

        bus.write(0x0000, 0x0A); // enable RAM
        bus.write(CARTRIDGE_RAM_START, 0x5A);
        bus.write(CARTRIDGE_RAM_START + RAM_BANK_SIZE as u16 - 1, 0xA5);
        assert_eq!(bus.read(CARTRIDGE_RAM_START), 0x5A);
        assert_eq!(
            bus.read(CARTRIDGE_RAM_START + RAM_BANK_SIZE as u16 - 1),
            0xA5
        );

        bus.write(0x0000, 0x00); // disable RAM again
        assert_eq!(bus.read(CARTRIDGE_RAM_START), 0xFF);
    }
}

mod vram {
    use super::*;

    #[test]
    fn write_and_read_vram_at_boundaries() {
        let mut bus = test_bus();

        assert_eq!(bus.read(VRAM_START), 0);
        assert_eq!(bus.read(VRAM_END), 0);

        for (address, value) in [(VRAM_START, 0x3C), (0x9000, 0x81), (VRAM_END, 0xFF)] {
            bus.write(address, value);
            assert_eq!(bus.read(address), value);
        }
    }
}

mod wram {
    use super::*;

    #[test]
    fn write_and_read_wram_at_boundaries() {
        let mut bus = test_bus();

        for (address, value) in [(WRAM_START, 0x00), (0xD000, 0x7E), (WRAM_END, 0xFF)] {
            bus.write(address, value);
            assert_eq!(bus.read(address), value);
        }
    }

    #[test]
    fn echo_ram_mirrors_wram_in_both_directions() {
        let mut bus = test_bus();
        // Echo RAM covers the first 0x1E00 bytes of WRAM; the last 0x200
        // bytes of WRAM have no echo mirror.
        let echo_length = ECHO_RAM_END - ECHO_RAM_START + 1;
        let last_mirrored_wram = WRAM_START + echo_length - 1;

        bus.write(WRAM_START, 0x5A);
        bus.write(last_mirrored_wram, 0xA5);
        assert_eq!(bus.read(ECHO_RAM_START), 0x5A);
        assert_eq!(bus.read(ECHO_RAM_END), 0xA5);

        bus.write(ECHO_RAM_START + 0x100, 0x33);
        assert_eq!(bus.read(WRAM_START + 0x100), 0x33);
    }

    #[test]
    fn wram_vram_and_hram_are_independent() {
        let mut bus = test_bus();

        bus.write(VRAM_START, 0x11);
        bus.write(WRAM_START, 0x22);
        bus.write(HRAM_START, 0x33);

        assert_eq!(bus.read(VRAM_START), 0x11);
        assert_eq!(bus.read(WRAM_START), 0x22);
        assert_eq!(bus.read(HRAM_START), 0x33);
    }
}

mod hram {
    use super::*;

    #[test]
    fn write_and_read_hram_at_boundaries() {
        let mut bus = test_bus();

        for (address, value) in [(HRAM_START, 0x00), (0xFFC0, 0x6B), (HRAM_END, 0xFF)] {
            bus.write(address, value);
            assert_eq!(bus.read(address), value);
        }
    }
}

mod unmapped {
    use super::*;

    #[test]
    fn unusable_memory_reads_zero_and_ignores_writes() {
        let mut bus = test_bus();

        for address in [UNUSABLE_MEMORY_START, 0xFED0, UNUSABLE_MEMORY_END] {
            bus.write(address, 0xFF);
            assert_eq!(bus.read(address), 0);
        }
    }

    #[test]
    fn unmapped_io_reads_ff_and_ignores_writes() {
        let mut bus = test_bus();

        for address in [0xFE50, 0xFF27, 0xFF2F, 0xFF4C, 0xFF7F] {
            bus.write(address, 0x00);
            assert_eq!(bus.read(address), 0xFF);
        }
    }
}

mod registers {
    use super::*;

    #[test]
    fn interrupt_flag_always_reads_high_bits_set() {
        let mut bus = test_bus();

        // Bits 5-7 of IF always read as 1 on DMG.
        for written in [0x00, 0x1F, 0xA5] {
            bus.write(INTERRUPT_FLAG_ADDRESS, written);
            assert_eq!(bus.read(INTERRUPT_FLAG_ADDRESS), 0xE0 | (written & 0x1F));
        }
    }

    #[test]
    fn interrupt_enable_is_readable_and_writable() {
        let mut bus = test_bus();

        assert_eq!(bus.read(INTERRUPT_ENABLE_ADDRESS), 0);
        for value in [0x01, 0x1F, 0xFF] {
            bus.write(INTERRUPT_ENABLE_ADDRESS, value);
            assert_eq!(bus.read(INTERRUPT_ENABLE_ADDRESS), value);
        }
    }
}

mod boot_rom {
    use super::*;

    #[test]
    fn overlays_cartridge_until_lockout_write() {
        let data = core::array::from_fn::<u8, BOOT_ROM_SIZE, _>(|i| (i as u8) ^ 0xA5);
        let mut rom = vec![0x33; ROM_BANK_SIZE * 2];
        rom[BOOT_ROM_SIZE] = 0x7C;
        let cartridge = Cartridge::new(rom, create_mbc1(false, RAM_BANK_SIZE));
        let mut bus = MemoryBus::with_boot_rom(cartridge, BootRom::new(data));

        assert_eq!(bus.read(CARTRIDGE_ROM_START), data[0]);
        assert_eq!(bus.read(BOOT_ROM_SIZE as u16 - 1), data[BOOT_ROM_SIZE - 1]);
        assert_eq!(bus.read(BOOT_ROM_SIZE as u16), 0x7C);

        bus.write(BOOT_ROM_DISABLE_ADDRESS, 0x00); // zero does not disable
        assert_eq!(bus.read(CARTRIDGE_ROM_START), data[0]);

        bus.write(BOOT_ROM_DISABLE_ADDRESS, 0x01);
        assert_eq!(bus.read(CARTRIDGE_ROM_START), 0x33);
        assert_eq!(bus.read(BOOT_ROM_SIZE as u16 - 1), 0x33);

        bus.write(BOOT_ROM_DISABLE_ADDRESS, 0x00); // one-way latch
        assert_eq!(bus.read(CARTRIDGE_ROM_START), 0x33);
    }

    #[test]
    fn post_boot_starts_with_vblank_flag_set_while_boot_starts_clean() {
        let booting = MemoryBus::with_boot_rom(
            Cartridge::new(vec![0; ROM_BANK_SIZE * 2], create_mbc1(false, 0)),
            BootRom::new([0; BOOT_ROM_SIZE]),
        );

        assert_eq!(booting.read(INTERRUPT_FLAG_ADDRESS) & 0x1F, 0x00);
        assert_eq!(test_bus().read(INTERRUPT_FLAG_ADDRESS) & 0x1F, 0x01);
    }
}

mod interrupts {
    use super::*;

    #[test]
    fn joypad_press_raises_if_bit4_on_new_selected_transition() {
        let mut bus = test_bus();
        bus.write(INTERRUPT_FLAG_ADDRESS, 0x00);
        bus.write(JOYPAD_ADDRESS, 0x20); // d-pad selected

        bus.joypad_press(Button::A); // action group unselected
        assert_eq!(bus.read(INTERRUPT_FLAG_ADDRESS) & 0x1F, 0x00);

        bus.write(JOYPAD_ADDRESS, 0x10); // selecting action exposes the press
        assert_eq!(bus.read(INTERRUPT_FLAG_ADDRESS) & 0x1F, 0x10);

        bus.write(INTERRUPT_FLAG_ADDRESS, 0x00);
        bus.joypad_press(Button::A); // already pressed: no new transition
        assert_eq!(bus.read(INTERRUPT_FLAG_ADDRESS) & 0x1F, 0x00);

        bus.joypad_release(Button::A);
        bus.joypad_press(Button::A);
        assert_eq!(bus.read(INTERRUPT_FLAG_ADDRESS) & 0x1F, 0x10);
    }

    #[test]
    fn vblank_interrupt_raised_after_one_frame() {
        // Starting at LY = 0, VBlank begins after the 144 visible scanlines.
        const VISIBLE_SCANLINES_T_CYCLES: u32 = 144 * 456;
        let mut bus = test_bus();
        bus.write(INTERRUPT_FLAG_ADDRESS, 0x00);

        tick(&mut bus, VISIBLE_SCANLINES_T_CYCLES - 1);
        assert_eq!(bus.read(INTERRUPT_FLAG_ADDRESS) & 0x01, 0x00);

        bus.tick(1);
        assert_eq!(bus.read(INTERRUPT_FLAG_ADDRESS) & 0x01, 0x01);
    }
}

mod dma {
    use super::*;

    const DMA_TRANSFER_BYTES: usize = 160;
    const DMA_STARTUP_CYCLES: u32 = 8;
    const DMA_TRANSFER_CYCLES: u32 = 4;

    fn bus_with_wram_data() -> MemoryBus {
        let mut bus = test_bus();
        bus.write(0xFF40, 0); // LCD off: OAM is accessible to the CPU outside DMA
        for offset in 0..DMA_TRANSFER_BYTES {
            bus.write(WRAM_START + offset as u16, pattern(offset));
        }
        bus
    }

    #[test]
    fn dma_transfers_wram_to_oam() {
        let mut bus = bus_with_wram_data();
        bus.write(DMA_ADDRESS, (WRAM_START >> 8) as u8);

        tick(
            &mut bus,
            DMA_STARTUP_CYCLES + DMA_TRANSFER_BYTES as u32 * DMA_TRANSFER_CYCLES,
        );

        for offset in 0..DMA_TRANSFER_BYTES {
            assert_eq!(
                bus.read(OAM_START + offset as u16),
                pattern(offset),
                "OAM offset {offset:#04X}"
            );
        }
        assert_eq!(bus.read(OAM_END), pattern(DMA_TRANSFER_BYTES - 1));
    }

    #[test]
    fn oam_is_inaccessible_to_cpu_during_dma() {
        let mut bus = bus_with_wram_data();
        bus.write(OAM_START, 0x11);
        assert_eq!(bus.read(OAM_START), 0x11);

        bus.write(DMA_ADDRESS, (WRAM_START >> 8) as u8);
        tick(&mut bus, DMA_STARTUP_CYCLES);

        assert_eq!(bus.read(OAM_START), 0xFF);
        bus.write(OAM_START, 0x22); // ignored during DMA

        tick(&mut bus, DMA_TRANSFER_BYTES as u32 * DMA_TRANSFER_CYCLES);
        assert_eq!(bus.read(OAM_START), pattern(0));
    }
}
