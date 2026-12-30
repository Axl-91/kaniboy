use super::*;

#[test]
fn rlca_rotates_accumulator_left_and_clears_zero_flag() {
    assert_accumulator_rotation(0x07, |a, _carry| {
        let new_carry = a & 0x80 != 0;
        (a.rotate_left(1), new_carry)
    });
}
