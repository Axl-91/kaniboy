use super::*;

#[test]
fn rla_rotates_accumulator_left_through_carry() {
    assert_accumulator_rotation(0x17, |a, carry| {
        let new_carry = a & 0x80 != 0;
        ((a << 1) | u8::from(carry), new_carry)
    });
}
