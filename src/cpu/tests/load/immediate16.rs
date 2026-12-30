use super::*;

const LOAD_SP_TO_MEMORY_T_CYCLES: u8 = 20;
const LOAD_SP_FROM_HL_T_CYCLES: u8 = 8;

/// Destinations whose high-byte write falls into a readable region.
const SP_STORE_ADDRESSES: [u16; 2] = [test_wram_address(), 0xFFFE];

#[test]
fn load_sp_to_memory_writes_little_endian_and_preserves_flags() {
    for address in SP_STORE_ADDRESSES {
        let [low_address, high_address] = address.to_le_bytes();

        for value in TEST_VALUES_16 {
            for flag_value in [false, true] {
                let context =
                    format!("address {address:#06x} value {value:#06x} flags {flag_value}");

                let mut cpu = create_cpu(0x08, Some(low_address), Some(high_address));
                cpu.registers.set_sp(value);
                set_all_flags(&mut cpu, flag_value);

                let cycles = cpu.step();

                assert_eq!(cycles, LOAD_SP_TO_MEMORY_T_CYCLES, "{context}");
                assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 3, "{context}");
                assert_all_flags(&cpu, flag_value, &context);
                assert_eq!(cpu.registers.get_sp(), value, "{context}");

                let [low_value, high_value] = value.to_le_bytes();
                assert_eq!(cpu.bus.read(address), low_value, "{context}");
                assert_eq!(
                    cpu.bus.read(address.wrapping_add(1)),
                    high_value,
                    "{context}"
                );
            }
        }
    }
}

#[test]
fn load_sp_from_hl_copies_hl_and_preserves_flags() {
    for value in TEST_VALUES_16 {
        for flag_value in [false, true] {
            let context = format!("value {value:#06x} flags {flag_value}");

            let mut cpu = create_cpu(0xF9, None, None);
            cpu.registers.set_hl(value);
            set_all_flags(&mut cpu, flag_value);

            let cycles = cpu.step();

            assert_eq!(cycles, LOAD_SP_FROM_HL_T_CYCLES, "{context}");
            assert_eq!(cpu.registers.get_pc(), GAME_ENTRY_POINT + 1, "{context}");
            assert_all_flags(&cpu, flag_value, &context);
            assert_eq!(cpu.registers.get_sp(), value, "{context}");
            assert_eq!(cpu.registers.get_hl(), value, "{context}");
        }
    }
}
