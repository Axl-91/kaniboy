use super::*;

const LOAD8_IMMEDIATE_T_CYCLES: u8 = 8;
const SENTINEL_BASE: u8 = 0x20;

#[test]
fn load8_immediate_loads_every_register_with_flags_preserved() {
    for (code, destination) in REGISTER_CODES {
        let opcode = 0x06 | (code << 3);

        for value in TEST_VALUES_8 {
            let context = format!("opcode {opcode:#04x} value {value:#04x}");

            let mut cpu = create_cpu(opcode, Some(value), None);
            for (other_code, register) in REGISTER_CODES {
                cpu.set_register8(&register, SENTINEL_BASE + other_code);
            }
            let flag_value = value % 2 == 0;
            set_all_flags(&mut cpu, flag_value);

            let cycles = cpu.step();

            assert_eq!(cycles, LOAD8_IMMEDIATE_T_CYCLES, "{context}");
            assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 2, "{context}");
            assert_all_flags(&cpu, flag_value, &context);

            for (other_code, register) in REGISTER_CODES {
                let expected = if register == destination {
                    value
                } else {
                    SENTINEL_BASE + other_code
                };
                assert_eq!(cpu.get_register8(&register), expected, "{context}");
            }
        }
    }
}
