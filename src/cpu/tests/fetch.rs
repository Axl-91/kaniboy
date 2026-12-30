use super::*;

const FETCH_T_CYCLES: u64 = 4;

#[test]
fn fetch_reads_opcode_advances_pc_and_ticks_one_m_cycle() {
    for opcode in [0x00u8, 0x3E, 0x76, 0xAF, 0xCB, 0xFF] {
        let mut cpu = create_cpu(opcode, None, None);
        let ticks_before = cpu.get_total_ticks();

        let fetched = cpu.fetch();

        assert_eq!(fetched, opcode);
        assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 1);
        assert_eq!(cpu.get_total_ticks() - ticks_before, FETCH_T_CYCLES);
    }
}

#[test]
fn fetch_wraps_program_counter_at_top_of_address_space() {
    let mut cpu = create_cpu(0x00, None, None);
    cpu.registers.set_pc(0xFFFF);
    cpu.bus.write(0xFFFF, 0xA5);

    let fetched = cpu.fetch();

    assert_eq!(fetched, 0xA5);
    assert_eq!(cpu.registers.get_pc(), 0x0000);
}

#[test]
fn fetch_with_halt_bug_leaves_pc_unchanged_once() {
    let mut cpu = create_cpu(0x3E, None, None);
    cpu.halt_bug = true;
    let ticks_before = cpu.get_total_ticks();

    let first = cpu.fetch();
    assert_eq!(first, 0x3E);
    assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT);
    assert!(!cpu.halt_bug);

    let second = cpu.fetch();
    assert_eq!(second, 0x3E);
    assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 1);
    assert_eq!(cpu.get_total_ticks() - ticks_before, FETCH_T_CYCLES * 2);
}
