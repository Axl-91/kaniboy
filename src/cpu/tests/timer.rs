use super::*;

const TIMER_DIV_ADDRESS: u16 = 0xFF04;
const TIMER_TIMA_ADDRESS: u16 = 0xFF05;
const TIMER_TAC_ADDRESS: u16 = 0xFF07;
const TAC_ENABLE_262144_HZ: u8 = 0b101; // enable + counter bit 3 (16 T-cycles)
const NOP_T_CYCLES: u8 = 4;
const DIV_PERIOD_T_CYCLES: u32 = 256;

fn step_nops(cpu: &mut Cpu, count: u32) {
    for _ in 0..count {
        assert_eq!(cpu.step(), NOP_T_CYCLES);
    }
}

#[test]
fn cpu_steps_advance_divider_every_256_t_cycles() {
    let mut cpu = create_cpu(0x00, None, None);
    cpu.bus.write(TIMER_DIV_ADDRESS, 0x00);

    let nops_per_div_tick = DIV_PERIOD_T_CYCLES / u32::from(NOP_T_CYCLES);
    step_nops(&mut cpu, nops_per_div_tick - 1); // 252 T-cycles
    assert_eq!(cpu.bus.read(TIMER_DIV_ADDRESS), 0);

    step_nops(&mut cpu, 1); // 256th T-cycle
    assert_eq!(cpu.bus.read(TIMER_DIV_ADDRESS), 1);

    step_nops(&mut cpu, nops_per_div_tick);
    assert_eq!(cpu.bus.read(TIMER_DIV_ADDRESS), 2);
}

#[test]
fn cpu_steps_clock_tima_at_tac_period() {
    let mut cpu = create_cpu(0x00, None, None);
    cpu.bus.write(TIMER_DIV_ADDRESS, 0x00);
    cpu.bus.write(TIMER_TAC_ADDRESS, TAC_ENABLE_262144_HZ);

    step_nops(&mut cpu, 3); // 12 T-cycles
    assert_eq!(cpu.bus.read(TIMER_DIV_ADDRESS), 0);
    assert_eq!(cpu.bus.read(TIMER_TIMA_ADDRESS), 0);

    step_nops(&mut cpu, 1); // 16 T-cycles: falling edge
    assert_eq!(cpu.bus.read(TIMER_TIMA_ADDRESS), 1);

    step_nops(&mut cpu, 3); // 28 T-cycles total
    assert_eq!(cpu.bus.read(TIMER_TIMA_ADDRESS), 1);

    step_nops(&mut cpu, 1); // 32 T-cycles total
    assert_eq!(cpu.bus.read(TIMER_TIMA_ADDRESS), 2);
}

#[test]
fn writing_div_resets_counter_and_phase() {
    let mut cpu = create_cpu(0x00, None, None);
    cpu.bus.write(TIMER_DIV_ADDRESS, 0x00);

    step_nops(&mut cpu, 64); // 256 T-cycles
    assert_eq!(cpu.bus.read(TIMER_DIV_ADDRESS), 1);

    cpu.bus.write(TIMER_DIV_ADDRESS, 0xAB); // any value resets
    assert_eq!(cpu.bus.read(TIMER_DIV_ADDRESS), 0);

    let nops_per_div_tick = DIV_PERIOD_T_CYCLES / u32::from(NOP_T_CYCLES);
    step_nops(&mut cpu, nops_per_div_tick - 1);
    assert_eq!(cpu.bus.read(TIMER_DIV_ADDRESS), 0);

    step_nops(&mut cpu, 1);
    assert_eq!(cpu.bus.read(TIMER_DIV_ADDRESS), 1);
}

#[test]
fn writing_div_clocks_tima_only_with_active_timer_signal() {
    let mut cpu = create_cpu(0x00, None, None);
    cpu.bus.write(TIMER_DIV_ADDRESS, 0x00);
    cpu.bus.write(TIMER_TAC_ADDRESS, TAC_ENABLE_262144_HZ);

    // Selected counter bit 3 is low at counter 0: resetting creates no edge.
    cpu.bus.write(TIMER_DIV_ADDRESS, 0x00);
    assert_eq!(cpu.bus.read(TIMER_TIMA_ADDRESS), 0);

    step_nops(&mut cpu, 2); // 8 T-cycles: bit 3 is now high
    cpu.bus.write(TIMER_DIV_ADDRESS, 0x00);
    assert_eq!(cpu.bus.read(TIMER_TIMA_ADDRESS), 1);
}
