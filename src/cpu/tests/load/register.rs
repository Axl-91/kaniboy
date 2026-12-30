use super::*;

const LOAD8_REGISTER_T_CYCLES: u8 = 4;
const SENTINEL_BASE: u8 = 0x10;

#[test]
fn load8_register_copies_source_to_destination_for_all_encodings() {
    for (destination_code, destination) in REGISTER_CODES {
        for (source_code, source) in REGISTER_CODES {
            let opcode = 0x40 | (destination_code << 3) | source_code;
            let value = TEST_VALUES_8[(opcode as usize) % TEST_VALUES_8.len()];
            let context =
                format!("opcode {opcode:#04x} ({destination:?} <- {source:?}) value {value:#04x}");

            let mut cpu = create_cpu(opcode, None, None);
            for (code, register) in REGISTER_CODES {
                cpu.set_register8(&register, SENTINEL_BASE + code);
            }
            let flag_value = opcode % 2 == 0;
            set_all_flags(&mut cpu, flag_value);
            cpu.set_register8(&source, value);

            let cycles = cpu.step();

            assert_eq!(cycles, LOAD8_REGISTER_T_CYCLES, "{context}");
            assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 1, "{context}");
            assert_all_flags(&cpu, flag_value, &context);

            for (code, register) in REGISTER_CODES {
                let expected = if register == destination || register == source {
                    value
                } else {
                    SENTINEL_BASE + code
                };
                assert_eq!(cpu.get_register8(&register), expected, "{context}");
            }
        }
    }
}
