//! The value a computer's hardware names it by, apart from what its disk holds.
//!
//! A program that keeps its data on disk cannot tell from the data alone whether
//! the disk was copied to another computer: the copy holds the same files. The
//! firmware's system UUID (SMBIOS type 1) belongs to the board, so a copied disk
//! reads another one:
//!
//! | Platform | Where it is read |
//! |---|---|
//! | Linux | `/sys/class/dmi/id/product_uuid`, readable by root only |
//! | Windows | the SMBIOS table, as `Win32_ComputerSystemProduct.UUID` shows it |
//! | other | not read |
//!
//! `/etc/machine-id` is not used: it is a file on the disk and follows a copy.
//! A process that cannot read the value itself, as one run by a plain user on
//! Linux, may be given it by whoever starts it, in [`HOST_ID_ENV`]; nothing writes
//! it to disk.
//!
//! The value is a UUID, lowercase and hyphenated, or empty when it cannot be read
//! or the firmware gives none: all zeros ("present but not set") or all ones
//! ("not present") are read as empty, as two computers would share them.

/// The environment variable a starter that can read the value passes it in, for
/// a process that cannot read it itself. Set and not empty, it is taken in place
/// of reading the hardware.
pub const HOST_ID_ENV: &str = "PROBE_HOST_ID";

/// The computer's hardware value, lowercase and hyphenated; empty when it cannot
/// be read or the firmware gives none. Read once at start: the value does not
/// change while the computer runs.
#[must_use]
pub fn host_id() -> String {
    match std::env::var(HOST_ID_ENV) {
        Ok(given) if !given.trim().is_empty() => normalized(&given),
        _ => platform::read().map_or_else(String::new, |raw| normalized(&raw)),
    }
}

/// `raw` as a host value: a UUID in its lowercase hyphenated form, empty for one
/// that does not read as a UUID or that the firmware sets when it gives none.
#[must_use]
pub fn normalized(raw: &str) -> String {
    let raw = raw.trim();
    let hex: String = raw.chars().filter(|c| *c != '-').collect();
    let shaped = raw.len() == 36
        && raw
            .char_indices()
            .all(|(i, c)| matches!(i, 8 | 13 | 18 | 23) == (c == '-'));
    if !shaped || hex.len() != 32 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return String::new();
    }
    if hex.chars().all(|c| c == '0') || hex.chars().all(|c| c.eq_ignore_ascii_case(&'f')) {
        return String::new();
    }
    raw.to_ascii_lowercase()
}

/// The system UUID in an SMBIOS structure table, as the OS shows it: from
/// SMBIOS 2.6 on, its first three fields are stored least significant byte
/// first and are turned around for display. `None` when the table holds no
/// system information structure long enough to carry one.
#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
fn smbios_system_uuid(table: &[u8], version: (u8, u8)) -> Option<String> {
    const SYSTEM_INFORMATION: u8 = 1;
    const END_OF_TABLE: u8 = 127;
    const UUID_AT: usize = 8;
    let mut at = 0;
    while at + 4 <= table.len() {
        let (kind, length) = (table[at], usize::from(table[at + 1]));
        if length < 4 || at + length > table.len() {
            return None;
        }
        if kind == SYSTEM_INFORMATION && length >= UUID_AT + 16 {
            let b = &table[at + UUID_AT..at + UUID_AT + 16];
            let order: [usize; 16] = if version >= (2, 6) {
                [3, 2, 1, 0, 5, 4, 7, 6, 8, 9, 10, 11, 12, 13, 14, 15]
            } else {
                [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]
            };
            let hex: Vec<String> = order.iter().map(|&i| format!("{:02x}", b[i])).collect();
            return Some(format!(
                "{}-{}-{}-{}-{}",
                hex[0..4].concat(),
                hex[4..6].concat(),
                hex[6..8].concat(),
                hex[8..10].concat(),
                hex[10..16].concat()
            ));
        }
        if kind == END_OF_TABLE {
            return None;
        }
        // The formatted part, then its strings, ended by two zero bytes.
        let mut next = at + length;
        while next + 1 < table.len() && (table[next] != 0 || table[next + 1] != 0) {
            next += 1;
        }
        at = next + 2;
    }
    None
}

#[cfg(target_os = "linux")]
mod platform {
    pub(super) fn read() -> Option<String> {
        std::fs::read_to_string("/sys/class/dmi/id/product_uuid").ok()
    }
}

#[cfg(target_os = "windows")]
#[allow(
    unsafe_code,
    reason = "Windows firmware table FFI: the buffer passed is a live slice of the \
              length the call is told. See the Cargo.toml lints note."
)]
mod platform {
    use windows::Win32::System::SystemInformation::{GetSystemFirmwareTable, RSMB};

    /// The header `GetSystemFirmwareTable` puts before the SMBIOS structures:
    /// a calling method, the major and minor version, the DMI revision and the
    /// structures' length.
    const HEADER: usize = 8;

    pub(super) fn read() -> Option<String> {
        // SAFETY: no buffer is passed; the call only returns the size it needs.
        let size = unsafe { GetSystemFirmwareTable(RSMB, 0, None) };
        if size == 0 {
            return None;
        }
        let mut raw = vec![0u8; usize::try_from(size).ok()?];
        // SAFETY: `raw` is a live, writable slice; the call is told its length.
        let written = unsafe { GetSystemFirmwareTable(RSMB, 0, Some(raw.as_mut_slice())) };
        let written = usize::try_from(written).ok()?;
        if written < HEADER || written > raw.len() {
            return None;
        }
        let length = usize::try_from(u32::from_le_bytes(raw[4..8].try_into().ok()?)).ok()?;
        // The header's length is the firmware's word: a table it claims past what
        // was written is no table, not one read on into the zeroed tail.
        let table = raw[..written].get(HEADER..HEADER.checked_add(length)?)?;
        super::smbios_system_uuid(table, (raw[1], raw[2]))
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
mod platform {
    pub(super) fn read() -> Option<String> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_read_as_a_lowercase_uuid() {
        assert_eq!(
            normalized(" 4C4C4544-0042-3510-8051-B4C04F4E3332\n"),
            "4c4c4544-0042-3510-8051-b4c04f4e3332"
        );
    }

    #[test]
    fn what_the_firmware_sets_when_it_gives_none_reads_empty() {
        assert_eq!(normalized("00000000-0000-0000-0000-000000000000"), "");
        assert_eq!(normalized("FFFFFFFF-FFFF-FFFF-FFFF-FFFFFFFFFFFF"), "");
        assert_eq!(normalized("ffffffff-ffff-ffff-ffff-ffffffffffff"), "");
    }

    #[test]
    fn what_is_not_a_uuid_reads_empty() {
        for raw in [
            "",
            "Not Settable",
            "4c4c4544004235108051b4c04f4e3332",
            "4c4c4544-0042-3510-8051-b4c04f4e333",
            "4c4c4544-0042-3510-8051-b4c04f4e333g",
            "4c4c45440-042-3510-8051-b4c04f4e3332",
        ] {
            assert_eq!(normalized(raw), "", "{raw:?}");
        }
    }

    /// An SMBIOS table: a BIOS structure with one string, then a system
    /// information structure with the UUID bytes 00 01 .. 0f, then the end.
    fn table() -> Vec<u8> {
        let mut t = vec![0, 4, 0, 0];
        t.extend(b"bios\0\0");
        let mut system = vec![1, 0x1b, 1, 0, 1, 2, 3, 4];
        system.extend(0u8..16);
        system.extend([6, 5, 6]);
        t.extend(system);
        t.extend(b"maker\0\0");
        t.extend([127, 4, 2, 0, 0, 0]);
        t
    }

    #[test]
    fn the_system_uuid_is_found_past_the_structures_before_it() {
        assert_eq!(
            smbios_system_uuid(&table(), (3, 4)).as_deref(),
            Some("03020100-0504-0706-0809-0a0b0c0d0e0f")
        );
        assert_eq!(
            smbios_system_uuid(&table(), (2, 4)).as_deref(),
            Some("00010203-0405-0607-0809-0a0b0c0d0e0f"),
            "before 2.6 the bytes are shown as stored"
        );
    }

    #[test]
    fn a_table_without_a_system_uuid_gives_none() {
        let mut t = vec![0, 4, 0, 0];
        t.extend(b"\0\0");
        t.extend([127, 4, 2, 0, 0, 0]);
        assert_eq!(smbios_system_uuid(&t, (3, 4)), None);
        assert_eq!(smbios_system_uuid(&[1, 0x1b, 1], (3, 4)), None, "cut short");
        assert_eq!(
            smbios_system_uuid(&[1, 2, 0, 0, 0, 0], (3, 4)),
            None,
            "bad length"
        );
    }
}
