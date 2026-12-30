//! Game Boy CPU registers and flags.
//!
//! [`Registers`] holds the 8-bit registers `A, F, B, C, D, E, H, L` and the
//! 16-bit `SP` and `PC`. `F` stores the four DMG flags in its upper nibble:
//! `Z` (bit 7), `N` (bit 6), `H` (bit 5), and `C` (bit 4); the lower nibble is
//! always read as zero on real hardware.

/// Architectural register file of the SM83 CPU.
///
/// Accessors follow `get_<name>` / `set_<name>` naming for each 8-bit
/// register, 16-bit register pair (`af`, `bc`, `de`, `hl`), flag (`zero`,
/// `subtract`, `half_carry`, `carry`), and `pc`/`sp`.
pub struct Registers {
    a: u8,
    f: u8,
    b: u8,
    c: u8,
    d: u8,
    e: u8,
    h: u8,
    l: u8,
    sp: u16,
    pc: u16,
}

/// Bit position of the zero flag in `F`.
const SHIFT_ZERO: u8 = 7;
/// Bit position of the subtract flag in `F`.
const SHIFT_SUB: u8 = 6;
/// Bit position of the half-carry flag in `F`.
const SHIFT_HCARRY: u8 = 5;
/// Bit position of the carry flag in `F`.
const SHIFT_CARRY: u8 = 4;

impl Registers {
    /// State at power-on: everything zeroed, execution starts at `$0000`
    /// (the boot ROM sets up the rest).
    pub(crate) fn power_on() -> Self {
        Self {
            a: 0x00,
            f: 0x00,
            b: 0x00,
            c: 0x00,
            d: 0x00,
            e: 0x00,
            h: 0x00,
            l: 0x00,
            sp: 0x0000,
            pc: 0x0000,
        }
    }

    /// State after the DMG boot ROM hands control to the cartridge
    /// (`AF=01B0`, `BC=0013`, `DE=00D8`, `HL=014D`, `SP=FFFE`, `PC=0100`;
    /// values as documented in Pan Docs).
    pub(crate) fn post_boot() -> Self {
        Self {
            a: 0x01,
            f: 0xB0,
            b: 0x00,
            c: 0x13,
            d: 0x00,
            e: 0xD8,
            h: 0x01,
            l: 0x4D,
            sp: 0xFFFE,
            pc: 0x0100,
        }
    }

    /// Default state used when the boot ROM is skipped.
    pub(crate) fn new() -> Self {
        Self::post_boot()
    }

    /// Returns the `A` (accumulator) register.
    pub(crate) fn get_a(&self) -> u8 {
        self.a
    }

    /// Sets the `A` (accumulator) register.
    pub(crate) fn set_a(&mut self, value: u8) {
        self.a = value
    }

    /// Returns the `B` register.
    pub(crate) fn get_b(&self) -> u8 {
        self.b
    }

    /// Sets the `B` register.
    pub(crate) fn set_b(&mut self, value: u8) {
        self.b = value
    }

    /// Returns the `C` register.
    pub(crate) fn get_c(&self) -> u8 {
        self.c
    }

    pub(crate) fn set_c(&mut self, value: u8) {
        self.c = value
    }

    pub(crate) fn get_d(&self) -> u8 {
        self.d
    }

    pub(crate) fn set_d(&mut self, value: u8) {
        self.d = value
    }

    pub(crate) fn get_e(&self) -> u8 {
        self.e
    }

    pub(crate) fn set_e(&mut self, value: u8) {
        self.e = value
    }

    pub(crate) fn get_h(&self) -> u8 {
        self.h
    }

    pub(crate) fn set_h(&mut self, value: u8) {
        self.h = value
    }

    pub(crate) fn get_l(&self) -> u8 {
        self.l
    }

    pub(crate) fn set_l(&mut self, value: u8) {
        self.l = value
    }

    pub(crate) fn get_af(&self) -> u16 {
        ((self.a as u16) << 8) | self.f as u16
    }

    /// Writes the `AF` pair.
    ///
    /// The low nibble of `F` is stored as given here; `POP AF` masks it to
    /// `0xFFF0` before calling this method so the unused flag bits stay zero.
    pub(crate) fn set_af(&mut self, value: u16) {
        self.a = (value >> 8) as u8;
        self.f = (value & 0x00FF) as u8;
    }

    pub(crate) fn get_bc(&self) -> u16 {
        ((self.b as u16) << 8) | self.c as u16
    }

    pub(crate) fn set_bc(&mut self, value: u16) {
        self.b = (value >> 8) as u8;
        self.c = (value & 0x00FF) as u8;
    }

    pub(crate) fn get_de(&self) -> u16 {
        ((self.d as u16) << 8) | self.e as u16
    }

    pub(crate) fn set_de(&mut self, value: u16) {
        self.d = (value >> 8) as u8;
        self.e = (value & 0x00FF) as u8;
    }

    pub(crate) fn get_hl(&self) -> u16 {
        ((self.h as u16) << 8) | self.l as u16
    }

    pub(crate) fn set_hl(&mut self, value: u16) {
        self.h = (value >> 8) as u8;
        self.l = (value & 0x00FF) as u8;
    }

    /// Returns the zero flag (`Z`, bit 7 of `F`).
    pub(crate) fn get_zero(&self) -> bool {
        ((self.f >> SHIFT_ZERO) & 0b1) != 0
    }

    /// Returns the subtract flag (`N`, bit 6 of `F`).
    pub(crate) fn get_subtract(&self) -> bool {
        ((self.f >> SHIFT_SUB) & 0b1) != 0
    }

    /// Returns the half-carry flag (`H`, bit 5 of `F`).
    pub(crate) fn get_half_carry(&self) -> bool {
        ((self.f >> SHIFT_HCARRY) & 0b1) != 0
    }

    /// Returns the carry flag (`C`, bit 4 of `F`).
    pub(crate) fn get_carry(&self) -> bool {
        ((self.f >> SHIFT_CARRY) & 0b1) != 0
    }

    /// Sets or clears `Z`, preserving the other flag bits.
    pub(crate) fn set_zero(&mut self, is_enable: bool) {
        let mask: u8 = 1 << SHIFT_ZERO;
        if is_enable {
            self.f |= mask
        } else {
            self.f &= !mask
        }
    }

    /// Sets or clears `N`, preserving the other flag bits.
    pub(crate) fn set_subtract(&mut self, is_enable: bool) {
        let mask: u8 = 1 << SHIFT_SUB;
        if is_enable {
            self.f |= mask
        } else {
            self.f &= !mask
        }
    }

    /// Sets or clears `H`, preserving the other flag bits.
    pub(crate) fn set_half_carry(&mut self, is_enable: bool) {
        let mask: u8 = 1 << SHIFT_HCARRY;
        if is_enable {
            self.f |= mask
        } else {
            self.f &= !mask
        }
    }

    /// Sets or clears `C`, preserving the other flag bits.
    pub(crate) fn set_carry(&mut self, is_enable: bool) {
        let mask: u8 = 1 << SHIFT_CARRY;
        if is_enable {
            self.f |= mask
        } else {
            self.f &= !mask
        }
    }
    pub(crate) fn get_pc(&self) -> u16 {
        self.pc
    }

    pub(crate) fn set_pc(&mut self, value: u16) {
        self.pc = value;
    }

    pub(crate) fn get_sp(&self) -> u16 {
        self.sp
    }

    pub(crate) fn set_sp(&mut self, value: u16) {
        self.sp = value;
    }
}

impl Default for Registers {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPRESENTATIVE_U16: [u16; 5] = [0x0000, 0x0001, 0x00FF, 0x1234, 0xFFFF];
    const REPRESENTATIVE_U8: [u8; 6] = [0x00, 0x01, 0x7F, 0x80, 0xA5, 0xFF];
    const ALL_FLAGS: u8 = 0xF0;

    #[test]
    fn power_on_starts_with_zeroed_registers() {
        let regs = Registers::power_on();

        assert_eq!(regs.get_af(), 0x0000);
        assert_eq!(regs.get_bc(), 0x0000);
        assert_eq!(regs.get_de(), 0x0000);
        assert_eq!(regs.get_hl(), 0x0000);
        assert_eq!(regs.get_sp(), 0x0000);
        assert_eq!(regs.get_pc(), 0x0000);
    }

    #[test]
    fn post_boot_matches_documented_dmg_state_and_is_default() {
        for regs in [
            Registers::post_boot(),
            Registers::new(),
            Registers::default(),
        ] {
            assert_eq!(regs.get_a(), 0x01);
            assert_eq!(regs.get_af(), 0x01B0);
            assert_eq!(regs.get_bc(), 0x0013);
            assert_eq!(regs.get_de(), 0x00D8);
            assert_eq!(regs.get_hl(), 0x014D);
            assert_eq!(regs.get_sp(), 0xFFFE);
            assert_eq!(regs.get_pc(), 0x0100);
        }
    }

    #[test]
    fn eight_bit_register_accessors_round_trip() {
        let accessors: [(fn(&mut Registers, u8), fn(&Registers) -> u8); 7] = [
            (Registers::set_a, Registers::get_a),
            (Registers::set_b, Registers::get_b),
            (Registers::set_c, Registers::get_c),
            (Registers::set_d, Registers::get_d),
            (Registers::set_e, Registers::get_e),
            (Registers::set_h, Registers::get_h),
            (Registers::set_l, Registers::get_l),
        ];

        for (set, get) in accessors {
            for value in REPRESENTATIVE_U8 {
                let mut regs = Registers::power_on();
                set(&mut regs, value);

                assert_eq!(get(&regs), value);
            }
        }
    }

    #[test]
    fn sixteen_bit_pairs_round_trip_and_split_into_bytes() {
        let pairs: [(fn(&mut Registers, u16), fn(&Registers) -> u16); 4] = [
            (Registers::set_af, Registers::get_af),
            (Registers::set_bc, Registers::get_bc),
            (Registers::set_de, Registers::get_de),
            (Registers::set_hl, Registers::get_hl),
        ];

        for (set, get) in pairs {
            for value in REPRESENTATIVE_U16 {
                let mut regs = Registers::power_on();
                set(&mut regs, value);

                assert_eq!(get(&regs), value);
            }
        }

        let mut regs = Registers::power_on();
        regs.set_af(0xDEF0);
        regs.set_bc(0x1234);
        regs.set_de(0x5678);
        regs.set_hl(0x9ABC);

        assert_eq!((regs.get_a(), regs.get_af() & 0xFF), (0xDE, 0xF0));
        assert_eq!((regs.get_b(), regs.get_c()), (0x12, 0x34));
        assert_eq!((regs.get_d(), regs.get_e()), (0x56, 0x78));
        assert_eq!((regs.get_h(), regs.get_l()), (0x9A, 0xBC));
    }

    #[test]
    fn flags_map_to_documented_bits_and_preserve_each_other() {
        let flags: [(&str, u8, fn(&mut Registers, bool), fn(&Registers) -> bool); 4] = [
            ("Z", 0x80, Registers::set_zero, Registers::get_zero),
            ("N", 0x40, Registers::set_subtract, Registers::get_subtract),
            (
                "H",
                0x20,
                Registers::set_half_carry,
                Registers::get_half_carry,
            ),
            ("C", 0x10, Registers::set_carry, Registers::get_carry),
        ];

        for &(name, mask, set_flag, get_flag) in &flags {
            let mut regs = Registers::power_on();

            set_flag(&mut regs, true);
            assert!(get_flag(&regs), "{name} was not set");
            assert_eq!(regs.get_af() & 0xFF, u16::from(mask), "{name} bit position");

            set_flag(&mut regs, false);
            assert!(!get_flag(&regs), "{name} was not cleared");
            assert_eq!(regs.get_af() & 0xFF, 0, "{name} bit after clear");
        }

        for &(name, mask, set_flag, _) in &flags {
            let mut regs = Registers::power_on();
            regs.set_af(u16::from(ALL_FLAGS));

            set_flag(&mut regs, false);
            assert_eq!(
                regs.get_af() & 0xFF,
                u16::from(ALL_FLAGS & !mask),
                "clearing {name} changed another flag"
            );

            set_flag(&mut regs, true);
            assert_eq!(
                regs.get_af() & 0xFF,
                u16::from(ALL_FLAGS),
                "setting {name} changed another flag"
            );
        }
    }
}
