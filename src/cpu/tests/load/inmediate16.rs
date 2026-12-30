use super::*;

const LOAD16_IMMEDIATE_T_CYCLES: u8 = 12;
const LOAD_HL_SP_OFFSET_T_CYCLES: u8 = 12;

const REGISTER16_OPCODES: [(u8, Register16); 4] = [
    (0x01, Register16::BC),
    (0x11, Register16::DE),
    (0x21, Register16::HL),
    (0x31, Register16::SP),
];

fn sentinel16(index: usize) -> u16 {
    0x1100 * (index as u16 + 1)
}

#[test]
fn load16_immediate_loads_little_endian_into_every_register_pair() {
    for (destination_index, (opcode, destination)) in REGISTER16_OPCODES.iter().enumerate() {
        for value in TEST_VALUES_16 {
            for flag_value in [false, true] {
                let context = format!(
                    "opcode {opcode:#04x} {destination:?} value {value:#06x} flags {flag_value}"
                );
                let [low, high] = value.to_le_bytes();

                let mut cpu = create_cpu(*opcode, Some(low), Some(high));
                for (index, (_, register)) in REGISTER16_OPCODES.iter().enumerate() {
                    cpu.set_register16(register, sentinel16(index));
                }
                set_all_flags(&mut cpu, flag_value);

                let cycles = cpu.step();

                assert_eq!(cycles, LOAD16_IMMEDIATE_T_CYCLES, "{context}");
                assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 3, "{context}");
                assert_all_flags(&cpu, flag_value, &context);

                for (index, (_, register)) in REGISTER16_OPCODES.iter().enumerate() {
                    let expected = if index == destination_index {
                        value
                    } else {
                        sentinel16(index)
                    };
                    assert_eq!(cpu.get_register16(register), expected, "{context}");
                }
            }
        }
    }
}

#[test]
fn load_hl_from_sp_plus_immediate_wraps_and_sets_flags_from_offset_byte() {
    // (SP, e8, expected HL, expected H, expected C)
    let cases: [(u16, i8, u16, bool, bool); 10] = [
        (0x1234, 0, 0x1234, false, false),
        (0x1234, 1, 0x1235, false, false),
        (0x120F, 1, 0x1210, true, false),
        (0x12FF, 1, 0x1300, true, true),
        (0x1200, -1, 0x11FF, false, false),
        (0x1235, -16, 0x1225, false, true),
        (0x0000, -1, 0xFFFF, false, false),
        (0xFFFF, 1, 0x0000, true, true),
        (0x1280, -128, 0x1200, false, true),
        (0x12F1, 127, 0x1370, true, true),
    ];

    for (sp, offset, expected_hl, expected_half_carry, expected_carry) in cases {
        let context = format!("sp {sp:#06x} offset {offset}");

        let mut cpu = create_cpu(0xF8, Some(offset as u8), None);
        cpu.registers.set_sp(sp);
        // Set Z/N and invert H/C to confirm all four flags are overwritten.
        cpu.registers.set_zero(true);
        cpu.registers.set_subtract(true);
        cpu.registers.set_half_carry(!expected_half_carry);
        cpu.registers.set_carry(!expected_carry);

        let cycles = cpu.step();

        assert_eq!(cycles, LOAD_HL_SP_OFFSET_T_CYCLES, "{context}");
        assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 2, "{context}");
        assert_eq!(cpu.registers.get_sp(), sp, "{context}");
        assert_eq!(cpu.registers.get_hl(), expected_hl, "{context}");
        assert!(!cpu.registers.get_zero(), "{context}");
        assert!(!cpu.registers.get_subtract(), "{context}");
        assert_eq!(
            cpu.registers.get_half_carry(),
            expected_half_carry,
            "{context}"
        );
        assert_eq!(cpu.registers.get_carry(), expected_carry, "{context}");
    }
}
