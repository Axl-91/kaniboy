use super::*;

#[test]
fn rrca_rotates_accumulator_right_and_clears_zero_flag() {
    assert_accumulator_rotation(0x0F, |a, _carry| {
        let new_carry = a & 0x01 != 0;
        (a.rotate_right(1), new_carry)
    });
}
