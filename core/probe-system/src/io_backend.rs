//! Platform-specific I/O saturation backend for [`crate::SysinfoBackend`].
//!
//! `sysinfo` 0.38 does not expose I/O saturation metrics, so this module
//! issues direct platform queries:
//!
//! - **Linux**: parse `/proc/pressure/io` (PSI, kernel 4.20+) and return the
//!   `some avg10` figure as a `[0.0, 1.0]` fraction.
//! - **Windows**: open a PDH query on `\PhysicalDisk(_Total)\% Disk Time`
//!   and normalize to `[0.0, 1.0]`.
//! - **macOS / others**: report `None` (unsupported).
//!
//! Any platform-level failure (missing PSI file, PDH open error) degrades
//! gracefully to `None` so the rest of [`crate::SystemSnapshot`] remains
//! populated.
//!
//! This module is `pub(crate)` — consumers interact via
//! [`crate::SystemSnapshot::io`], never with the backend directly.

use crate::IoIndicators;

/// Platform-gated backend that produces [`IoIndicators`] on demand.
pub(crate) struct IoBackend {
    inner: IoBackendImpl,
}

enum IoBackendImpl {
    #[cfg(target_os = "linux")]
    Psi(linux_psi::PsiBackend),
    #[cfg(target_os = "windows")]
    Pdh(windows_pdh::PdhBackend),
    /// Placeholder for macOS / BSD / any target without a supported I/O
    /// saturation source. `sample()` always returns `None`.
    Unsupported,
}

impl IoBackend {
    pub(crate) fn new() -> Self {
        #[cfg(target_os = "linux")]
        {
            if let Some(psi) = linux_psi::PsiBackend::try_new() {
                return Self {
                    inner: IoBackendImpl::Psi(psi),
                };
            }
        }
        #[cfg(target_os = "windows")]
        {
            if let Some(pdh) = windows_pdh::PdhBackend::try_new() {
                return Self {
                    inner: IoBackendImpl::Pdh(pdh),
                };
            }
        }
        Self {
            inner: IoBackendImpl::Unsupported,
        }
    }

    /// Sample the current I/O saturation. `None` means the platform is
    /// unsupported, the source has not yet warmed up (PDH needs two
    /// collection rounds), or a transient read failed.
    pub(crate) fn sample(&mut self) -> Option<IoIndicators> {
        match &mut self.inner {
            #[cfg(target_os = "linux")]
            IoBackendImpl::Psi(psi) => psi.sample(),
            #[cfg(target_os = "windows")]
            IoBackendImpl::Pdh(pdh) => pdh.sample(),
            IoBackendImpl::Unsupported => None,
        }
    }
}

/// The `some avg10` share of a Linux PSI file (`/proc/pressure/<resource>`) as a `[0.0, 1.0]`
/// fraction; `None` without PSI or on a malformed file.
#[cfg(target_os = "linux")]
pub(crate) fn psi_some_fraction(path: &str) -> Option<f64> {
    let content = std::fs::read_to_string(path).ok()?;
    Some((linux_psi::parse_some_avg10(&content)? / 100.0).clamp(0.0, 1.0))
}

#[cfg(target_os = "linux")]
mod linux_psi {
    use crate::IoIndicators;
    use std::fs;
    use std::path::PathBuf;

    const PSI_PATH: &str = "/proc/pressure/io";

    pub(super) struct PsiBackend {
        path: PathBuf,
    }

    impl PsiBackend {
        pub(super) fn try_new() -> Option<Self> {
            let path = PathBuf::from(PSI_PATH);
            // Only succeed if the file exists AND is readable at creation
            // time. On kernels without PSI or when PSI is disabled in the
            // kernel config, the file is absent; we fall back to Unsupported.
            let _probe = fs::read_to_string(&path).ok()?;
            Some(Self { path })
        }

        pub(super) fn sample(&mut self) -> Option<IoIndicators> {
            let content = fs::read_to_string(&self.path).ok()?;
            let some_avg10 = parse_some_avg10(&content)?;
            let saturation = (some_avg10 / 100.0).clamp(0.0, 1.0);
            Some(IoIndicators { saturation })
        }
    }

    /// Parse `some avg10=XX.XX` out of a PSI file.
    ///
    /// Exposed at module scope so the parser is unit-testable without a
    /// real `/proc/pressure/io`.
    pub(super) fn parse_some_avg10(psi_text: &str) -> Option<f64> {
        for line in psi_text.lines() {
            // PSI files carry both a `some` and a `full` line; skip anything
            // that is not the `some` line we want.
            let Some(rest) = line.strip_prefix("some ") else {
                continue;
            };
            // After "some " the tokens look like: `avg10=0.12 avg60=... avg300=... total=...`
            for token in rest.split_whitespace() {
                if let Some(v) = token.strip_prefix("avg10=") {
                    return v.parse::<f64>().ok();
                }
            }
            return None;
        }
        None
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn parses_well_formed_psi_some_line() {
            let text = "some avg10=12.34 avg60=5.67 avg300=1.23 total=987654\n\
                        full avg10=0.00 avg60=0.00 avg300=0.00 total=0\n";
            let v = parse_some_avg10(text).expect("parsed");
            assert!((v - 12.34).abs() < 1e-9);
        }

        #[test]
        fn returns_none_on_missing_some_line() {
            let text = "full avg10=0.00 avg60=0.00 avg300=0.00 total=0\n";
            assert!(parse_some_avg10(text).is_none());
        }

        #[test]
        fn returns_none_on_malformed_avg10() {
            let text = "some avg10=not_a_number avg60=0.00 avg300=0.00 total=0\n";
            assert!(parse_some_avg10(text).is_none());
        }

        #[test]
        fn returns_none_on_empty_input() {
            assert!(parse_some_avg10("").is_none());
        }

        #[test]
        fn handles_zero_saturation() {
            let text = "some avg10=0.00 avg60=0.00 avg300=0.00 total=0\n";
            let v = parse_some_avg10(text).expect("parsed");
            assert!(v.abs() < f64::EPSILON);
        }

        #[test]
        fn handles_saturated_reading() {
            let text = "some avg10=100.00 avg60=99.50 avg300=80.00 total=1\n";
            let v = parse_some_avg10(text).expect("parsed");
            assert!((v - 100.0).abs() < f64::EPSILON);
        }
    }
}

#[cfg(target_os = "windows")]
#[allow(
    unsafe_code,
    reason = "Windows PDH FFI for \\PhysicalDisk(_Total)\\% Disk Time — all \
              calls operate on handles owned by PdhBackend with documented \
              safety invariants. See the Cargo.toml lints note."
)]
mod windows_pdh {
    use crate::IoIndicators;
    use std::mem::MaybeUninit;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Performance::{
        PDH_FMT_COUNTERVALUE, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PdhAddEnglishCounterW,
        PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterValue, PdhOpenQueryW,
    };
    use windows::core::{PCWSTR, w};

    pub(super) struct PdhBackend {
        query: PDH_HQUERY,
        counter: PDH_HCOUNTER,
        warmed: bool,
    }

    impl PdhBackend {
        pub(super) fn try_new() -> Option<Self> {
            let mut query = PDH_HQUERY::default();
            // SAFETY: PdhOpenQueryW is FFI; we pass valid outputs and check
            // the return code. On failure we abort construction and caller
            // falls back to `Unsupported`.
            let status = unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &raw mut query) };
            if status != ERROR_SUCCESS.0 {
                return None;
            }

            let mut counter = PDH_HCOUNTER::default();
            // SAFETY: FFI call with valid query handle and a wide string
            // literal ending in NUL; output pointer is valid.
            let status = unsafe {
                PdhAddEnglishCounterW(
                    query,
                    w!("\\PhysicalDisk(_Total)\\% Disk Time"),
                    0,
                    &raw mut counter,
                )
            };
            if status != ERROR_SUCCESS.0 {
                // SAFETY: `query` was opened above and nothing else holds it;
                // closing it once here keeps a failed counter-add from leaking it.
                unsafe {
                    let _ = PdhCloseQuery(query);
                }
                return None;
            }

            // The first collect primes the rate counter, whose first formatted
            // value is always zero.
            // SAFETY: `query` is a valid handle opened above.
            let _ = unsafe { PdhCollectQueryData(query) };

            Some(Self {
                query,
                counter,
                warmed: false,
            })
        }

        pub(super) fn sample(&mut self) -> Option<IoIndicators> {
            // SAFETY: FFI with valid query handle established in `try_new`.
            let status = unsafe { PdhCollectQueryData(self.query) };
            if status != ERROR_SUCCESS.0 {
                return None;
            }

            if !self.warmed {
                self.warmed = true;
                // First real data point after warmup; discard and let the
                // caller retry on the next tick. PDH rate counters need two
                // samples before producing meaningful values.
                return None;
            }

            let mut value = MaybeUninit::<PDH_FMT_COUNTERVALUE>::uninit();
            // SAFETY: FFI with valid counter handle; output pointer is a
            // stack `MaybeUninit` we initialize on ERROR_SUCCESS.
            let status = unsafe {
                PdhGetFormattedCounterValue(self.counter, PDH_FMT_DOUBLE, None, value.as_mut_ptr())
            };
            if status != ERROR_SUCCESS.0 {
                return None;
            }

            // SAFETY: PDH signaled success, so the union is populated; we
            // read the `doubleValue` arm as documented by PDH_FMT_DOUBLE.
            let percent = unsafe { value.assume_init().Anonymous.doubleValue };
            let saturation = (percent / 100.0).clamp(0.0, 1.0);
            Some(IoIndicators { saturation })
        }
    }

    impl Drop for PdhBackend {
        fn drop(&mut self) {
            // SAFETY: FFI; query handle is owned by this struct and the
            // counter is released together with the query.
            unsafe {
                let _ = PdhCloseQuery(self.query);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_never_panics() {
        let _b = IoBackend::new();
    }

    /// A kernel with PSI gives a fraction; one without gives nothing rather than a 0.
    #[cfg(target_os = "linux")]
    #[test]
    fn psi_fraction_is_in_unit_interval_or_absent() {
        if std::path::Path::new("/proc/pressure/memory").exists() {
            let v = psi_some_fraction("/proc/pressure/memory").expect("PSI is there");
            assert!((0.0..=1.0).contains(&v), "{v}");
        }
        assert_eq!(psi_some_fraction("/proc/pressure/no-such-resource"), None);
    }

    #[test]
    fn sample_returns_option_consistently() {
        let mut backend = IoBackend::new();
        // Two calls — on Windows first is None (warmup), second may be
        // Some. On Linux both can be Some if PSI is present. On macOS
        // both are None. In all cases the function must not panic.
        let _ = backend.sample();
        let _ = backend.sample();
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    #[test]
    fn sample_value_is_in_unit_interval_when_present() {
        let mut backend = IoBackend::new();
        // Call a few times to allow Windows warmup.
        let mut observed = None;
        for _ in 0..5 {
            if let Some(io) = backend.sample() {
                observed = Some(io);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        if let Some(io) = observed {
            assert!(
                (0.0..=1.0).contains(&io.saturation),
                "saturation out of [0,1]: {}",
                io.saturation
            );
        }
        // If no sample was ever produced (e.g. Linux without PSI, or slow
        // CI host), we do not fail — the None path is a legitimate result.
    }
}
