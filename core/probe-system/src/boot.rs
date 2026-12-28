//! Whether the host booted since a program last asked.
//!
//! A program started by the OS at boot and the same program restarted within one boot must act
//! differently: the agent starts its managed programs after a boot, but must not revive, after
//! its own restart, a program a person stopped. The answer comes only from a value the OS keeps
//! per boot:
//!
//! | Platform | Per-boot value |
//! |---|---|
//! | Linux | `/proc/sys/kernel/random/boot_id`, compared with the one recorded last time |
//! | macOS | `kern.bootsessionuuid`, compared the same way |
//! | Windows | a volatile registry key, which the OS drops at shutdown: present = same boot |
//!
//! A boot time computed from the wall clock (now minus uptime) is not used: a time sync that
//! steps the wall clock would make the same boot read as a new one.

use std::path::Path;

/// What [`check_boot`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BootCheck {
    /// The host booted since the last check under this name, or this is the first check ever.
    NewBoot,
    /// Same boot as the last check under this name.
    SameBoot,
    /// The per-boot value could not be read or recorded; the reason. A caller treats it as the
    /// safer of the two for what it does.
    Unknown(String),
}

/// Checks whether the host booted since the last call under `name`, and records this boot.
///
/// `marker_dir` holds the recorded value where the platform compares one (Linux, macOS); it must
/// survive a restart of the caller. `name` keeps two programs on one host apart: each asks about
/// its own last check. It becomes part of a file or registry key name, so it is kept to ASCII
/// letters, digits, `-` and `_`.
#[must_use]
pub fn check_boot(marker_dir: &Path, name: &str) -> BootCheck {
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return BootCheck::Unknown(format!("'{name}' is not a usable marker name"));
    }
    platform::check(marker_dir, name)
}

/// The OS's identity of the current boot, where the platform keeps one as a string (Linux,
/// macOS): the same across restarts of a program within one boot, another after the host boots.
///
/// A caller that keeps the identity in its own store, beside the data it belongs to, can tell a
/// boot from what it committed instead of from a marker file of its own.
///
/// # Errors
/// The value cannot be read or is empty, or the platform keeps none: Windows marks a boot with a
/// volatile registry key instead, which [`check_boot`] reads.
pub fn boot_identity() -> Result<String, String> {
    let id = platform::identity()?;
    let id = id.trim();
    if id.is_empty() {
        return Err("the platform returned an empty boot identity".to_owned());
    }
    Ok(id.to_owned())
}

/// Compares `id` with the one recorded at `path` and records `id`.
///
/// Only a record that is not there, or one holding another identity, is a new boot. A record
/// that is there but cannot be read is `Unknown`: being unable to read it is no evidence that the
/// host booted. A record that cannot be written is `Unknown` as well: telling the next check
/// "new boot" again would be wrong once this boot is past.
#[cfg_attr(
    not(any(target_os = "linux", target_os = "macos", test)),
    allow(dead_code)
)]
fn compare_and_record(path: &Path, id: &str) -> BootCheck {
    let id = id.trim();
    if id.is_empty() {
        return BootCheck::Unknown("the platform returned an empty boot identity".to_owned());
    }
    match std::fs::read_to_string(path) {
        Ok(last) if last.trim() == id => return BootCheck::SameBoot,
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            return BootCheck::Unknown(format!("reading the last boot at {}: {e}", path.display()));
        }
    }
    match std::fs::write(path, id) {
        Ok(()) => BootCheck::NewBoot,
        Err(e) => BootCheck::Unknown(format!("recording the boot at {}: {e}", path.display())),
    }
}

/// What looking for the volatile boot key in one registry hive found.
#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq)]
enum KeyLook {
    Present,
    Absent,
    /// Neither there nor absent for sure; the reason.
    Unreadable(String),
}

/// Decides from what each hive holds, creating the key when none has it.
///
/// The key may sit in either hive: a run without the right to write the machine-wide one leaves
/// it in the user's. Any hive that has it means the same boot, so a later run that may write the
/// machine-wide hive does not read its own new key there as a host boot. A hive that cannot be
/// looked into leaves the answer `Unknown`. `create` returns whether it made a new key.
#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
fn decide_volatile(
    looks: &[(&str, KeyLook)],
    create: impl FnOnce() -> Result<bool, String>,
) -> BootCheck {
    if looks.iter().any(|(_, look)| *look == KeyLook::Present) {
        return BootCheck::SameBoot;
    }
    let unreadable: Vec<String> = looks
        .iter()
        .filter_map(|(hive, look)| match look {
            KeyLook::Unreadable(why) => Some(format!("{hive}: {why}")),
            _ => None,
        })
        .collect();
    if !unreadable.is_empty() {
        return BootCheck::Unknown(format!(
            "looking for the volatile boot key failed ({})",
            unreadable.join(", ")
        ));
    }
    match create() {
        Ok(true) => BootCheck::NewBoot,
        Ok(false) => BootCheck::SameBoot,
        Err(why) => BootCheck::Unknown(why),
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod platform {
    use super::{BootCheck, compare_and_record};
    use std::path::Path;

    pub(super) fn check(marker_dir: &Path, name: &str) -> BootCheck {
        match identity() {
            Ok(id) => compare_and_record(&marker_dir.join(format!("{name}.boot-id")), &id),
            Err(reason) => BootCheck::Unknown(reason),
        }
    }

    #[cfg(target_os = "linux")]
    pub(super) fn identity() -> Result<String, String> {
        std::fs::read_to_string("/proc/sys/kernel/random/boot_id")
            .map_err(|e| format!("reading /proc/sys/kernel/random/boot_id: {e}"))
    }

    #[cfg(target_os = "macos")]
    pub(super) fn identity() -> Result<String, String> {
        let out = std::process::Command::new("/usr/sbin/sysctl")
            .args(["-n", "kern.bootsessionuuid"])
            .output()
            .map_err(|e| format!("running sysctl: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "sysctl kern.bootsessionuuid exited with {}",
                out.status
            ));
        }
        String::from_utf8(out.stdout).map_err(|e| format!("sysctl output: {e}"))
    }
}

#[cfg(target_os = "windows")]
#[allow(
    unsafe_code,
    reason = "Windows registry FFI to create a volatile key — every call passes valid \
              pointers and closes the handle it opened. See the Cargo.toml lints note."
)]
mod platform {
    use super::{BootCheck, KeyLook, decide_volatile};
    use std::path::Path;
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_CREATE_KEY_DISPOSITION,
        REG_CREATED_NEW_KEY, REG_OPTION_VOLATILE, RegCloseKey, RegCreateKeyExW, RegOpenKeyExW,
    };
    use windows::core::{HSTRING, PCWSTR};

    const HIVES: [(HKEY, &str); 2] = [(HKEY_LOCAL_MACHINE, "HKLM"), (HKEY_CURRENT_USER, "HKCU")];

    pub(super) fn identity() -> Result<String, String> {
        Err("Windows keeps no boot identity string".to_owned())
    }

    pub(super) fn subkey(name: &str) -> HSTRING {
        HSTRING::from(format!("SOFTWARE\\Probe\\Boot\\{name}"))
    }

    /// Looks for the key in both hives first, then creates it in the machine-wide hive, as a
    /// service runs with the right to write it, or in the user's hive when it may not (a program
    /// run by a person), whose volatile keys last until logoff.
    pub(super) fn check(_marker_dir: &Path, name: &str) -> BootCheck {
        let subkey = subkey(name);
        let looks: Vec<(&str, KeyLook)> = HIVES
            .iter()
            .map(|(root, hive)| (*hive, look(*root, &subkey)))
            .collect();
        decide_volatile(&looks, || create(&subkey))
    }

    fn look(root: HKEY, subkey: &HSTRING) -> KeyLook {
        let mut key = HKEY::default();
        // SAFETY: `subkey` outlives the call and the out-pointer points at a local that lives
        // across it.
        let status = unsafe { RegOpenKeyExW(root, subkey, None, KEY_READ, &raw mut key) };
        if status == ERROR_SUCCESS {
            // SAFETY: `key` was opened by the call above and is closed once, here.
            unsafe {
                let _ = RegCloseKey(key);
            }
            KeyLook::Present
        } else if status == ERROR_FILE_NOT_FOUND {
            KeyLook::Absent
        } else {
            KeyLook::Unreadable(format!("{status:?}"))
        }
    }

    /// Whether a new key was made; the failures when no hive would take it.
    fn create(subkey: &HSTRING) -> Result<bool, String> {
        let mut failures = Vec::new();
        for (root, hive) in HIVES {
            let mut key = HKEY::default();
            let mut disposition = REG_CREATE_KEY_DISPOSITION::default();
            // SAFETY: `subkey` outlives the call, the class is null, and both out-pointers point
            // at locals that live across it.
            let status = unsafe {
                RegCreateKeyExW(
                    root,
                    subkey,
                    None,
                    PCWSTR::null(),
                    REG_OPTION_VOLATILE,
                    KEY_READ,
                    None,
                    &raw mut key,
                    Some(&raw mut disposition),
                )
            };
            if status == ERROR_SUCCESS {
                // SAFETY: `key` was opened by the call above and is closed once, here.
                unsafe {
                    let _ = RegCloseKey(key);
                }
                return Ok(disposition == REG_CREATED_NEW_KEY);
            }
            failures.push(format!("{hive}: {status:?}"));
        }
        Err(format!(
            "creating the volatile boot key failed ({})",
            failures.join(", ")
        ))
    }

    /// Drops the key, so a test can check twice from a clean state.
    #[cfg(test)]
    pub(super) fn forget(name: &str) {
        use windows::Win32::System::Registry::RegDeleteKeyW;
        let subkey = subkey(name);
        for (root, _) in HIVES {
            // SAFETY: `subkey` outlives the call; deleting a key that is not there is an error
            // code, not undefined behaviour.
            let _ = unsafe { RegDeleteKeyW(root, &subkey) };
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
mod platform {
    use super::BootCheck;
    use std::path::Path;

    pub(super) fn check(_marker_dir: &Path, _name: &str) -> BootCheck {
        BootCheck::Unknown("no per-boot value on this platform".to_owned())
    }

    pub(super) fn identity() -> Result<String, String> {
        Err("no per-boot value on this platform".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A directory of its own for each call. The clock alone is not enough:
    /// tests run in parallel in one process, and on a clock as coarse as
    /// Windows' two could take one directory and one remove it under the other.
    fn temp_dir() -> std::path::PathBuf {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "probe-boot-{}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("temp dir: {e}"));
        dir
    }

    #[test]
    fn a_recorded_identity_reads_as_the_same_boot_and_a_changed_one_as_a_new_boot() {
        let dir = temp_dir();
        let path = dir.join("x.boot-id");
        assert_eq!(compare_and_record(&path, "aaa\n"), BootCheck::NewBoot);
        assert_eq!(compare_and_record(&path, "aaa"), BootCheck::SameBoot);
        assert_eq!(compare_and_record(&path, "bbb"), BootCheck::NewBoot);
        assert_eq!(compare_and_record(&path, "bbb"), BootCheck::SameBoot);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_empty_identity_or_an_unwritable_record_is_unknown() {
        let dir = temp_dir();
        assert!(matches!(
            compare_and_record(&dir.join("x.boot-id"), "  "),
            BootCheck::Unknown(_)
        ));
        let missing = dir.join("no-such-dir").join("x.boot-id");
        assert!(matches!(
            compare_and_record(&missing, "aaa"),
            BootCheck::Unknown(_)
        ));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_existing_marker_that_cannot_be_read_is_not_evidence_of_a_new_boot() {
        let dir = temp_dir();
        let path = dir.join("x.boot-id");
        std::fs::write(&path, [0xff]).unwrap_or_else(|e| panic!("write: {e}"));
        assert!(matches!(
            compare_and_record(&path, "same-boot"),
            BootCheck::Unknown(_)
        ));
        assert_eq!(
            std::fs::read(&path).ok(),
            Some(vec![0xff]),
            "left as it was"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_volatile_key_in_either_hive_is_the_same_boot() {
        let never = || -> Result<bool, String> { panic!("must not create") };
        // Recorded in the user's hive by a run that could not write the machine-wide one.
        let looks = [("HKLM", KeyLook::Absent), ("HKCU", KeyLook::Present)];
        assert_eq!(decide_volatile(&looks, never), BootCheck::SameBoot);
        let looks = [("HKLM", KeyLook::Present), ("HKCU", KeyLook::Absent)];
        assert_eq!(decide_volatile(&looks, never), BootCheck::SameBoot);
    }

    #[test]
    fn a_volatile_key_in_no_hive_is_a_new_boot_once_made_and_unknown_otherwise() {
        let absent = [("HKLM", KeyLook::Absent), ("HKCU", KeyLook::Absent)];
        assert_eq!(decide_volatile(&absent, || Ok(true)), BootCheck::NewBoot);
        assert_eq!(decide_volatile(&absent, || Ok(false)), BootCheck::SameBoot);
        assert!(matches!(
            decide_volatile(&absent, || Err("denied".to_owned())),
            BootCheck::Unknown(_)
        ));
        let unreadable = [
            ("HKLM", KeyLook::Unreadable("denied".to_owned())),
            ("HKCU", KeyLook::Absent),
        ];
        assert!(matches!(
            decide_volatile(&unreadable, || panic!("must not create")),
            BootCheck::Unknown(_)
        ));
    }

    #[test]
    fn a_marker_name_that_could_escape_its_place_is_refused() {
        let dir = temp_dir();
        for name in ["", "../x", "a\\b", "a b"] {
            assert!(
                matches!(check_boot(&dir, name), BootCheck::Unknown(_)),
                "{name:?}"
            );
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The real platform's boot identity: a trimmed, non-empty string that reads the same twice
    /// within one boot where the platform keeps one, and an error on Windows.
    #[test]
    fn the_boot_identity_is_stable_within_a_boot_where_the_platform_keeps_one() {
        if cfg!(any(target_os = "linux", target_os = "macos")) {
            let first = boot_identity().expect("the platform keeps a boot identity");
            assert!(!first.is_empty());
            assert_eq!(first, first.trim());
            assert_eq!(boot_identity().expect("read again"), first);
        } else {
            assert!(boot_identity().is_err());
        }
    }

    /// The real platform value: the first check under a fresh name is a new boot, the next the
    /// same boot.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    #[test]
    fn the_platform_tells_a_first_check_from_a_second_in_the_same_boot() {
        let dir = temp_dir();
        let name = format!("probe-system-test-{}", std::process::id());
        #[cfg(target_os = "windows")]
        platform::forget(&name);
        assert_eq!(check_boot(&dir, &name), BootCheck::NewBoot);
        assert_eq!(check_boot(&dir, &name), BootCheck::SameBoot);
        #[cfg(target_os = "windows")]
        platform::forget(&name);
        let _ = std::fs::remove_dir_all(dir);
    }
}
