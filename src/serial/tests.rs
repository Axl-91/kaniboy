use super::*;

fn serial_with_data(data: u8) -> Serial {
    let mut serial = Serial::new();
    serial.write_data(data);
    serial
}

#[test]
fn starts_with_clean_sb_sc_and_no_output() {
    let serial = Serial::new();
    let default = Serial::default();

    for mut serial in [serial, default] {
        assert_eq!(serial.read_data(), 0);
        assert_eq!(serial.read_control(), 0x7E);
        assert_eq!(serial.take_output(), None);
    }
}

#[test]
fn writing_sb_updates_data_without_producing_output() {
    let mut serial = Serial::new();

    for value in [0x00, 0x5A, 0xFF] {
        serial.write_data(value);
        assert_eq!(serial.read_data(), value);
        assert_eq!(serial.take_output(), None);
    }
}

#[test]
fn writing_sc_without_start_bit_does_not_produce_output() {
    for control in [0x00, 0x01, 0x7F] {
        let mut serial = serial_with_data(0x5A);
        serial.write_control(control);

        assert_eq!(serial.read_control(), control);
        assert_eq!(serial.take_output(), None);
    }
}

#[test]
fn start_bit_captures_current_sb_and_clears_output_on_take() {
    let mut serial = serial_with_data(0x5A);

    serial.write_control(0x80);

    assert_eq!(serial.read_control(), 0x80);
    assert_eq!(serial.take_output(), Some(0x5A));
    assert_eq!(serial.take_output(), None);
}

#[test]
fn start_bit_captures_zero_data_as_some_zero() {
    let mut serial = serial_with_data(0x00);
    serial.write_control(0x80);

    assert_eq!(serial.take_output(), Some(0x00));
    assert_eq!(serial.take_output(), None);
}

#[test]
fn output_is_sb_at_start_time_not_after_later_writes() {
    let mut serial = serial_with_data(0x11);
    serial.write_control(0x81);
    serial.write_data(0x22);

    assert_eq!(serial.read_data(), 0x22);
    assert_eq!(serial.take_output(), Some(0x11));
}

#[test]
fn new_transfer_replaces_unread_output() {
    let mut serial = serial_with_data(0xAA);
    serial.write_control(0x80);
    serial.write_data(0xBB);
    serial.write_control(0x80);

    assert_eq!(serial.take_output(), Some(0xBB));
    assert_eq!(serial.take_output(), None);
}
