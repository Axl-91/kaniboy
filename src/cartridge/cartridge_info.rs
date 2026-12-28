//! Cartridge header parsing for the startup banner.
//!
//! Reads the title (`$0134..=$0143`), cartridge type (`$0147`), ROM size
//! (`$0148`), and RAM size (`$0149`) from a ROM image and formats a
//! human-readable summary via [`CartridgeInfo`]. Display-only: actual MBC
//! selection happens in [`Cartridge::from_file`](super::Cartridge::from_file).

use std::fmt;

const TITLE_START: usize = 0x134;
const TITLE_END: usize = 0x143;
const CARTRIDGE_TYPE: usize = 0x147;
const ROM_SIZE: usize = 0x148;
const RAM_SIZE: usize = 0x149;
const HEADER_END: usize = 0x14F;

const KIB_PER_MIB: usize = 1024;

/// Human-readable summary of the cartridge header.
///
/// Printed when a ROM is loaded via [`Cartridge::from_file`](super::Cartridge::from_file).
pub struct CartridgeInfo {
    title: String,
    cartridge_type: String,
    rom_kib: usize,
    ram: Option<String>,
}

impl CartridgeInfo {
    /// Returns the sanitized cartridge title, or `"UNTITLED"` if empty.
    pub(crate) fn title(&self) -> &str {
        &self.title
    }

    /// Parses the header. Returns `None` if the ROM is too small to have one.
    ///
    /// The title stops at a NUL byte and drops non-printable bytes, which also
    /// filters out the CGB compatibility flag that may occupy the last title
    /// byte. Unknown ROM size codes fall back to the actual file size.
    pub(crate) fn parse(rom: &[u8]) -> Option<Self> {
        if rom.len() <= HEADER_END {
            return None;
        }

        // The last title byte can hold the CGB flag (0x80/0xC0), which is not
        // ASCII graphic and gets filtered out here.
        let title: String = rom[TITLE_START..=TITLE_END]
            .iter()
            .take_while(|&&byte| byte != 0)
            .filter(|byte| byte.is_ascii_graphic() || **byte == b' ')
            .map(|&byte| char::from(byte))
            .collect();
        let title = title.trim();
        let title = if title.is_empty() { "UNTITLED" } else { title };

        let type_code = rom[CARTRIDGE_TYPE];

        let rom_kib = match rom[ROM_SIZE] {
            code @ 0..=8 => 32 << code,
            // Unknown code: fall back to the real file size.
            _ => rom.len() / 1024,
        };

        let ram = if matches!(type_code, 0x05 | 0x06) {
            // MBC2 has built-in RAM and the header reports 0 for it.
            Some("512 x 4 bits".to_string())
        } else {
            match rom[RAM_SIZE] {
                0x01 => Some(2),
                0x02 => Some(8),
                0x03 => Some(32),
                0x04 => Some(128),
                0x05 => Some(64),
                _ => None,
            }
            .map(format_kib)
        };

        Some(Self {
            title: title.to_string(),
            cartridge_type: cartridge_type_name(type_code),
            rom_kib,
            ram,
        })
    }
}

impl fmt::Display for CartridgeInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "NAME: {}\nTYPE: {}\nROM: {}",
            self.title,
            self.cartridge_type,
            format_kib(self.rom_kib)
        )?;

        if let Some(ram) = &self.ram {
            write!(f, "\nRAM: {ram}")?;
        }
        Ok(())
    }
}

/// Formats a size in KiB, switching to MiB for exact multiples of 1024 KiB.
fn format_kib(kib: usize) -> String {
    if kib >= KIB_PER_MIB && kib.is_multiple_of(KIB_PER_MIB) {
        format!("{} MiB", kib / KIB_PER_MIB)
    } else {
        format!("{kib} KiB")
    }
}

/// Returns the human-readable name of a cartridge type code.
/// Includes controllers not yet implemented by the emulator.
fn cartridge_type_name(code: u8) -> String {
    let name = match code {
        0x00 => "ROM ONLY",
        0x01 => "MBC1",
        0x02 => "MBC1+RAM",
        0x03 => "MBC1+RAM+BATTERY",
        0x05 => "MBC2",
        0x06 => "MBC2+BATTERY",
        0x08 => "ROM+RAM",
        0x09 => "ROM+RAM+BATTERY",
        0x0B => "MMM01",
        0x0C => "MMM01+RAM",
        0x0D => "MMM01+RAM+BATTERY",
        0x0F => "MBC3+TIMER+BATTERY",
        0x10 => "MBC3+TIMER+RAM+BATTERY",
        0x11 => "MBC3",
        0x12 => "MBC3+RAM",
        0x13 => "MBC3+RAM+BATTERY",
        0x19 => "MBC5",
        0x1A => "MBC5+RAM",
        0x1B => "MBC5+RAM+BATTERY",
        0x1C => "MBC5+RUMBLE",
        0x1D => "MBC5+RUMBLE+RAM",
        0x1E => "MBC5+RUMBLE+RAM+BATTERY",
        0x20 => "MBC6",
        0x22 => "MBC7+SENSOR+RUMBLE+RAM+BATTERY",
        0xFC => "POCKET CAMERA",
        0xFD => "BANDAI TAMA5",
        0xFE => "HuC3",
        0xFF => "HuC1+RAM+BATTERY",
        _ => return format!("UNKNOWN ({code:#04X})"),
    };
    name.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Minimal ROM with just enough bytes to contain the header.
    fn header_rom() -> Vec<u8> {
        vec![0; HEADER_END + 1]
    }

    fn set_title(rom: &mut [u8], bytes: &[u8]) {
        rom[TITLE_START..=TITLE_END].fill(0);
        rom[TITLE_START..TITLE_START + bytes.len()].copy_from_slice(bytes);
    }

    fn info(rom: &[u8]) -> CartridgeInfo {
        CartridgeInfo::parse(rom).expect("valid header")
    }

    #[test]
    fn parse_requires_full_header() {
        assert!(CartridgeInfo::parse(&[]).is_none());
        assert!(CartridgeInfo::parse(&header_rom()[..HEADER_END]).is_none());
        assert!(CartridgeInfo::parse(&header_rom()).is_some());
    }

    #[test]
    fn title_stops_at_nul_and_drops_non_printable_bytes() {
        let mut rom = header_rom();
        set_title(&mut rom, b"KANI\0IGNORED");
        assert_eq!(info(&rom).title(), "KANI");

        // CGB flag in the last title byte and control bytes are filtered out.
        set_title(&mut rom, b"  POK\x01MON  \x80");
        assert_eq!(info(&rom).title(), "POKMON");
    }

    #[test]
    fn empty_title_falls_back_to_untitled() {
        let mut rom = header_rom();
        for bytes in [
            b"\0\0\0".as_slice(),
            b"   ".as_slice(),
            b"\x01\x80\xFF".as_slice(),
        ] {
            set_title(&mut rom, bytes);
            assert_eq!(info(&rom).title(), "UNTITLED");
        }
    }

    #[test]
    fn rom_size_codes_and_unknown_fallback() {
        let mut rom = header_rom();
        let cases = [
            (0, "32 KiB"),
            (1, "64 KiB"),
            (2, "128 KiB"),
            (3, "256 KiB"),
            (4, "512 KiB"),
            (5, "1 MiB"),
            (6, "2 MiB"),
            (7, "4 MiB"),
            (8, "8 MiB"),
        ];

        for (code, expected) in cases {
            rom[ROM_SIZE] = code;
            assert_eq!(
                info(&rom).to_string(),
                format!("NAME: UNTITLED\nTYPE: ROM ONLY\nROM: {expected}"),
                "code {code:#04X}"
            );
        }

        // Unknown code falls back to the actual file size (128 KiB here).
        rom[ROM_SIZE] = 0xFF;
        rom.resize(128 * 1024, 0);
        assert_eq!(
            info(&rom).to_string(),
            "NAME: UNTITLED\nTYPE: ROM ONLY\nROM: 128 KiB"
        );
    }

    #[test]
    fn ram_size_codes_control_the_ram_line() {
        let mut rom = header_rom();
        let cases = [
            (0x00, None),
            (0x01, Some("2 KiB")),
            (0x02, Some("8 KiB")),
            (0x03, Some("32 KiB")),
            (0x04, Some("128 KiB")),
            (0x05, Some("64 KiB")),
            (0x06, None),
            (0xFF, None),
        ];

        for (code, expected_ram) in cases {
            rom[RAM_SIZE] = code;
            let display = info(&rom).to_string();
            let ram_line = match expected_ram {
                Some(size) => format!("\nRAM: {size}"),
                None => String::new(),
            };
            assert_eq!(
                display,
                format!("NAME: UNTITLED\nTYPE: ROM ONLY\nROM: 32 KiB{ram_line}"),
                "code {code:#04X}"
            );
        }
    }

    #[test]
    fn mbc2_reports_built_in_ram_even_with_zero_ram_code() {
        let mut rom = header_rom();
        for (code, type_name) in [(0x05, "MBC2"), (0x06, "MBC2+BATTERY")] {
            rom[CARTRIDGE_TYPE] = code;
            rom[RAM_SIZE] = 0x00;
            assert_eq!(
                info(&rom).to_string(),
                format!("NAME: UNTITLED\nTYPE: {type_name}\nROM: 32 KiB\nRAM: 512 x 4 bits")
            );
        }
    }

    #[test]
    fn unknown_cartridge_type_is_reported_in_display() {
        let mut rom = header_rom();
        set_title(&mut rom, b"KANIBOY");
        rom[CARTRIDGE_TYPE] = 0xAA;
        rom[RAM_SIZE] = 0x02;

        assert_eq!(
            info(&rom).to_string(),
            "NAME: KANIBOY\nTYPE: UNKNOWN (0xAA)\nROM: 32 KiB\nRAM: 8 KiB"
        );
    }
}
