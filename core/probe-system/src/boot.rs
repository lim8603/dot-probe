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

/// Compares `id` with the one recorded at `path` and records `id`. A record that cannot be
/// written is `Unknown`: telling the next check "new boot" again would be wrong once this boot
/// is past.
#[cfg_attr(
    not(any(target_os = "linux", target_os = "macos", test)),
    allow(dead_code)
)]
fn compare_and_record(path: &Path, id: &str) -> BootCheck {
    let id = id.trim();
    if id.is_empty() {
        return BootCheck::Unknown("the platform returned an empty boot identity".to_owned());
    }
    if std::fs::read_to_string(path).is_ok_and(|last| last.trim() == id) {
        return BootCheck::SameBoot;
    }
    match std::fs::write(path, id) {
        Ok(()) => BootCheck::NewBoot,
        Err(e) => BootCheck::Unknown(format!("recording the boot at {}: {e}", path.display())),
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
    fn identity() -> Result<String, String> {
        std::fs::read_to_string("/proc/sys/kernel/random/boot_id")
            .map_err(|e| format!("reading /proc/sys/kernel/random/boot_id: {e}"))
    }

    #[cfg(target_os = "macos")]
    fn identity() -> Result<String, String> {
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
    use super::BootCheck;
    use std::path::Path;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_CREATE_KEY_DISPOSITION,
        REG_CREATED_NEW_KEY, REG_OPTION_VOLATILE, RegCloseKey, RegCreateKeyExW,
    };
    use windows::core::{HSTRING, PCWSTR};

    pub(super) fn subkey(name: &str) -> HSTRING {
        HSTRING::from(format!("SOFTWARE\\Probe\\Boot\\{name}"))
    }

    /// The machine-wide hive first, as a service runs with the right to write it; the user's
    /// hive when it may not (a program run by a person), whose volatile keys last until logoff.
    pub(super) fn check(_marker_dir: &Path, name: &str) -> BootCheck {
        let subkey = subkey(name);
        let mut failures = Vec::new();
        for (root, hive) in [(HKEY_LOCAL_MACHINE, "HKLM"), (HKEY_CURRENT_USER, "HKCU")] {
            let mut key = HKEY::default();
            let mut disposition = REG_CREATE_KEY_DISPOSITION::default();
            // SAFETY: `subkey` outlives the call, the class is null, and both out-pointers point
            // at locals that live across it.
            let status = unsafe {
                RegCreateKeyExW(
                    root,
                    &subkey,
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
                return if disposition == REG_CREATED_NEW_KEY {
                    BootCheck::NewBoot
                } else {
                    BootCheck::SameBoot
                };
            }
            failures.push(format!("{hive}: {status:?}"));
        }
        BootCheck::Unknown(format!(
            "creating the volatile boot key failed ({})",
            failures.join(", ")
        ))
    }

    /// Drops the key, so a test can check twice from a clean state.
    #[cfg(test)]
    pub(super) fn forget(name: &str) {
        use windows::Win32::System::Registry::RegDeleteKeyW;
        let subkey = subkey(name);
        for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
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
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "probe-boot-{}-{}",
            std::process::id(),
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
