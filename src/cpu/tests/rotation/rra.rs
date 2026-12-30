use super::*;

#[test]
fn rra_rotates_accumulator_right_through_carry() {
    assert_accumulator_rotation(0x1F, |a, carry| {
        let new_carry = a & 0x01 != 0;
        ((a >> 1) | (u8::from(carry) << 7), new_carry)
    });
}
