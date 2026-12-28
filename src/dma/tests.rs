use super::*;

/// Drives one T-cycle in bus order: consume delay counters, report the source
/// address if a byte is due, then advance the state machine.
fn cycle(dma: &mut Dma) -> Option<u16> {
    dma.consume_cycle();
    let transfer = dma.can_transfer_byte().then(|| dma.source_address());
    dma.tick();
    transfer
}

fn step_n(dma: &mut Dma, cycles: u32) {
    for _ in 0..cycles {
        let _ = cycle(dma);
    }
}

/// Runs an already-started DMA until it becomes inactive, returning the number
/// of T-cycles elapsed and the source address of every byte transferred.
fn finish_transfer(dma: &mut Dma) -> (u32, Vec<u16>) {
    let mut cycles = 0;
    let mut addresses = Vec::new();

    loop {
        assert!(cycles < 1000, "DMA did not finish");
        cycles += 1;
        if let Some(address) = cycle(dma) {
            addresses.push(address);
        }
        if !addresses.is_empty() && !dma.is_transferring() {
            return (cycles, addresses);
        }
    }
}

fn run_transfer(dma: &mut Dma, source: u8) -> (u32, Vec<u16>) {
    dma.start(source);
    finish_transfer(dma)
}

fn expected_addresses(source: u8) -> Vec<u16> {
    let base = (source as u16) << 8;
    (0..=LAST_INDEX as u16).map(|index| base + index).collect()
}

const FULL_TRANSFER_CYCLES: u32 = (LAST_INDEX as u32 + 1) * TRANSFER_DELAY as u32;

#[test]
fn starts_inactive() {
    let dma = Dma::new();
    let default = Dma::default();

    for dma in [dma, default] {
        assert!(!dma.is_transferring());
        assert!(!dma.can_transfer_byte());
        assert_eq!(dma.source_address(), 0);
        assert_eq!(dma.get_index(), 0);
    }
}

#[test]
fn startup_delay_prevents_transfer_for_eight_cycles() {
    let mut dma = Dma::new();
    dma.start(0x80);

    for _ in 0..START_DELAY - 1 {
        assert_eq!(cycle(&mut dma), None);
        assert!(!dma.is_transferring());
    }

    // On the 8th cycle the transfer begins, but the first byte is still
    // TRANSFER_DELAY cycles away.
    assert_eq!(cycle(&mut dma), None);
    assert!(dma.is_transferring());
    assert_eq!(dma.get_index(), 0);
    assert_eq!(dma.source_address(), 0x8000);
    assert!(!dma.can_transfer_byte());
}

#[test]
fn transfers_contiguous_source_page_in_648_t_cycles() {
    for source in [0x00_u8, 0x3F, 0x80, 0xC0, 0xFF] {
        let mut dma = Dma::new();
        let (cycles, addresses) = run_transfer(&mut dma, source);

        assert_eq!(
            addresses,
            expected_addresses(source),
            "source {source:#04X}"
        );
        assert_eq!(
            cycles,
            START_DELAY as u32 + FULL_TRANSFER_CYCLES,
            "source {source:#04X}"
        );
        assert!(!dma.is_transferring());
        assert!(!dma.can_transfer_byte());
        assert_eq!(dma.source_address(), 0);
    }
}

#[test]
fn four_t_cycles_between_consecutive_bytes() {
    let mut dma = Dma::new();
    dma.start(0x42);

    step_n(&mut dma, START_DELAY as u32 + TRANSFER_DELAY as u32 - 1);
    assert_eq!(cycle(&mut dma), Some(0x4200));
    assert_eq!(dma.get_index(), 1);

    for index in 1..=3_u16 {
        for _ in 0..TRANSFER_DELAY - 1 {
            assert_eq!(cycle(&mut dma), None);
        }
        assert!(!dma.can_transfer_byte());
        assert_eq!(dma.source_address(), 0x4200 + index);
        assert_eq!(cycle(&mut dma), Some(0x4200 + index));
        assert_eq!(dma.get_index(), index as u8 + 1);
    }
}

#[test]
fn restart_during_startup_copies_all_bytes_from_new_source() {
    for (first, second) in [(0x10_u8, 0x90_u8), (0xFF, 0x00)] {
        let mut dma = Dma::new();
        dma.start(first);
        step_n(&mut dma, START_DELAY as u32 / 2);

        dma.start(second);
        // No byte from the first source may be copied while the restart is pending.
        for _ in 0..RESTART_DELAY - 1 {
            assert_eq!(cycle(&mut dma), None);
        }
        assert_eq!(cycle(&mut dma), None);
        assert_eq!(dma.source_address(), (second as u16) << 8);
        assert_eq!(dma.get_index(), 0);
        assert!(!dma.can_transfer_byte());

        let (cycles, addresses) = finish_transfer(&mut dma);
        assert_eq!(
            addresses,
            expected_addresses(second),
            "second {second:#04X}"
        );
        assert_eq!(cycles, FULL_TRANSFER_CYCLES);
    }
}

#[test]
fn restart_during_transfer_continues_old_source_then_copies_new_source() {
    for (first, second) in [(0x10_u8, 0x90_u8), (0xFF, 0x00)] {
        let mut dma = Dma::new();
        dma.start(first);
        step_n(&mut dma, START_DELAY as u32 + 2 * TRANSFER_DELAY as u32);
        let base = (first as u16) << 8;
        assert_eq!(dma.source_address(), base + 2);

        dma.start(second);
        let mut old_addresses = Vec::new();
        for _ in 0..RESTART_DELAY {
            old_addresses.extend(cycle(&mut dma));
        }
        assert!(!old_addresses.is_empty());
        assert!(
            old_addresses
                .iter()
                .all(|address| (*address >> 8) == first as u16)
        );
        assert_eq!(dma.source_address(), (second as u16) << 8);
        assert_eq!(dma.get_index(), 0);
        assert!(!dma.can_transfer_byte());

        let (cycles, addresses) = finish_transfer(&mut dma);
        assert_eq!(
            addresses,
            expected_addresses(second),
            "second {second:#04X}"
        );
        assert_eq!(cycles, FULL_TRANSFER_CYCLES);
    }
}

#[test]
fn latest_restart_overwrites_earlier_pending_source() {
    let mut dma = Dma::new();
    dma.start(0x10);
    step_n(&mut dma, START_DELAY as u32 + 2 * TRANSFER_DELAY as u32);

    dma.start(0x20);
    step_n(&mut dma, RESTART_DELAY as u32 / 2);
    dma.start(0x30);
    step_n(&mut dma, RESTART_DELAY as u32);

    assert_eq!(dma.source_address(), 0x3000);
    assert_eq!(dma.get_index(), 0);

    let (cycles, addresses) = finish_transfer(&mut dma);
    assert_eq!(addresses, expected_addresses(0x30));
    assert_eq!(cycles, FULL_TRANSFER_CYCLES);
}

#[test]
fn can_start_again_after_completion() {
    let mut dma = Dma::new();
    run_transfer(&mut dma, 0x10);

    let (cycles, addresses) = run_transfer(&mut dma, 0x80);
    assert_eq!(cycles, START_DELAY as u32 + FULL_TRANSFER_CYCLES);
    assert_eq!(addresses, expected_addresses(0x80));
}
