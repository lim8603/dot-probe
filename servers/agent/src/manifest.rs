//! Install procedures are data, not code. See ADR-048.
//!
//! Third-party software implements only the three lower-axis RPCs; *where to unpack, what
//! to run and how to confirm it is alive* is declared by the manifest. So this file names no
//! particular software.
//!
//! # Layout: rollback as a pointer move, not a copy
//!
//! ```text
//! <install_root>/<install_dir>/
//!   versions/1.2.0/...      <- unpacked as is
//!   versions/1.3.0/...      <- the new version; the old one is not deleted
//!   current.json            <- what runs now and what ran before it
//! ```
//!
//! Installing by overwriting would make rollback *download the old version and unpack it
//! again*, and that path is unusable when Solution is unreachable. The delegate must finish
//! what it was delegated even when cut off from above (ADR-048), so what it rolls back to
//! must already be on disk.
//!
//! Symlinks are not used because Windows needs privileges for them (developer mode or
//! administrator). If installing tripped over OS policy, the host would lose its means of
//! repair.
//!
//! # The manifest lives inside the release
//!
//! The archive root must hold `probe-manifest.json`; without it the release is refused as
//! *not a Probe release* before anything is unpacked (zip can read one entry on its own, so
//! that order is actually possible).
//!
//! The name is fixed because searching for it would need a rule for picking one of two, and
//! that rule would be a second contract.
//!
//! Three reasons for keeping it inside:
//!
//! | | Why |
//! |---|---|
//! | The signature covers the procedure | Carried in a ledger column, the install procedure would sit outside the signature. Inside, it cannot be forged |
//! | Vendors do not learn our schema | They write their own procedure into their own artifact (ADR-048: what a third party implements must stay small) |
//! | The ledger has no column for it | `sw_packages` has no column that could hold an install procedure |
//!
//! **Who decides what**
//!
//! | Decided by | What |
//! |---|---|
//! | Vendor (inside the artifact, signed) | executable, arguments, post-install, `peer_port`, folder name (relative) |
//! | Host (agent configuration) | install root, so a vendor cannot write anywhere on the host with an absolute path |
//! | Operator (command, outside the signature) | instance values, `instance_config` |
//!
//! # This layer knows neither sockets nor processes
//!
//! Path computation, archive entry checks and pointer reads and writes are all pure. That
//! makes the path-escape check, the most important one in unpacking a zip, testable without
//! a network.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::supervise::ManagedEntry;

/// File that records what is installed now.
pub const POINTER_FILE: &str = "current.json";

/// Directory split by version.
pub const VERSIONS_DIR: &str = "versions";

/// File name that must sit at the root of every release archive.
///
/// Part of the vendor contract: the three RPCs of `managed_sw.proto` and this one file are
/// all it takes to ride on Probe deployment.
pub const MANIFEST_FILE: &str = "probe-manifest.json";

/// Manifest schema version this agent can read.
///
/// An unknown version is never read by best guess: if a new field appeared and an old agent
/// ignored it while installing, the vendor would believe its procedure had been followed.
pub const SCHEMA_VERSION: u32 = 1;

/// Install procedure a release declares: `probe-manifest.json` inside the archive.
///
/// Says the same as `InstallManifest` in `agent.proto` but is not a proto type: this layer
/// must build without `serve`, and above all the authoritative copy is inside the artifact.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Manifest schema version. Unknown versions are refused.
    pub schema_version: u32,
    /// The name this release calls itself. Refused when it differs from the ledger's name
    /// (the same rule as the hash comparison when staging: on disagreement nothing is picked).
    /// When empty, the ledger's name is used.
    #[serde(default)]
    pub package_name: String,
    /// Folder name under the install root. Relative paths only: allowing absolute ones would
    /// let one line in a vendor manifest write anywhere on the host. When empty, the package
    /// name is used.
    #[serde(default)]
    pub install_dir: PathBuf,
    /// Run once after unpacking (relative to the version directory). Skipped when absent.
    #[serde(default)]
    pub post_install_script: Option<PathBuf>,
    /// Executable to start, relative to the version directory.
    pub executable: PathBuf,
    /// Arguments.
    #[serde(default)]
    pub args: Vec<String>,
    /// Port the lower axis (`managed_sw.proto`) listens on. 0 declares the axis is not
    /// implemented, which is an answer rather than silence.
    #[serde(default)]
    pub peer_port: u16,
    /// Seconds a graceful stop (`RequestStop`) may take before the agent kills. When absent,
    /// the agent's default applies.
    #[serde(default)]
    pub stop_grace_secs: Option<u32>,
    /// Exit codes that mean "start me again" rather than a failure: restarted when the
    /// operator's restart option is on, never counted toward a crash loop. Not 0 — code 0
    /// is an end the agent does not override.
    #[serde(default)]
    pub respawn_exit_codes: Vec<i32>,
    /// A program the robot cannot do without, such as the drive server: the kernel's
    /// out-of-memory killer spares it as it spares the agent. See [`crate::oom`].
    #[serde(default)]
    pub memory_protected: bool,
}

impl Manifest {
    /// Parses bytes read from the artifact into a manifest.
    ///
    /// # Errors
    ///
    /// When it is not JSON, has an unknown version, lacks a required field, or a path escapes.
    pub fn parse(raw: &[u8]) -> Result<Self, ManifestError> {
        let manifest: Self =
            serde_json::from_slice(raw).map_err(|source| ManifestError::Malformed {
                path: PathBuf::from(MANIFEST_FILE),
                source,
            })?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// Whether a parsed manifest is usable.
    ///
    /// # Errors
    ///
    /// Unknown version ([`ManifestError::UnknownSchema`]), no executable
    /// ([`ManifestError::Invalid`]), or a path that escapes ([`ManifestError::Escapes`]).
    pub fn validate(&self) -> Result<(), ManifestError> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(ManifestError::UnknownSchema {
                found: self.schema_version,
                supported: SCHEMA_VERSION,
            });
        }
        if self.executable.as_os_str().is_empty() {
            return Err(ManifestError::Invalid(
                "executable is required — the agent has to know what to start".to_owned(),
            ));
        }
        safe_entry_path(&self.executable.to_string_lossy())?;
        if let Some(script) = &self.post_install_script {
            safe_entry_path(&script.to_string_lossy())?;
        }
        if !self.install_dir.as_os_str().is_empty() {
            safe_entry_path(&self.install_dir.to_string_lossy())?;
        }
        if self.respawn_exit_codes.contains(&0) {
            return Err(ManifestError::Invalid(
                "respawn_exit_codes must not list 0 — a program that ends with 0 ended itself, \
                 and the agent does not start it again"
                    .to_owned(),
            ));
        }
        Ok(())
    }

    /// Folder this release uses under the install root.
    ///
    /// # Errors
    ///
    /// [`ManifestError::Escapes`] when the name escapes.
    pub fn site_dir(
        &self,
        install_root: &Path,
        package_name: &str,
    ) -> Result<PathBuf, ManifestError> {
        let relative = if self.install_dir.as_os_str().is_empty() {
            safe_entry_path(package_name)?
        } else {
            safe_entry_path(&self.install_dir.to_string_lossy())?
        };
        Ok(install_root.join(relative))
    }
}

/// A problem while following the manifest.
#[derive(Debug, thiserror::Error)]
pub enum ManifestError {
    /// A required field is empty.
    #[error("{0}")]
    Invalid(String),
    /// The archive has no `probe-manifest.json`: this is not a Probe release.
    #[error(
        "the archive has no `{0}` at its root — a Probe release declares its install procedure \
         there (ADR-048)"
    )]
    NoManifest(&'static str),
    /// A manifest version this agent does not know.
    #[error(
        "manifest schema_version {found} is not supported (this agent reads {supported}) — \
         refusing rather than guessing which fields it meant"
    )]
    UnknownSchema {
        /// Version the artifact declared.
        found: u32,
        /// Version this agent reads.
        supported: u32,
    },
    /// The artifact and the command say different things.
    #[error("the release and the command disagree on {field} (`{in_release}` vs `{in_command}`)")]
    Disagreement {
        /// Which field.
        field: &'static str,
        /// What the artifact said.
        in_release: String,
        /// What the command said.
        in_command: String,
    },
    /// A path points outside the install folder.
    #[error("`{path}` escapes the install directory — refusing to write outside it")]
    Escapes {
        /// The offending path.
        path: String,
    },
    /// The pointer could not be read or written.
    #[error("install pointer at {path}: {source}")]
    Io {
        /// Which file.
        path: PathBuf,
        /// Cause.
        source: std::io::Error,
    },
    /// The pointer is not valid JSON.
    #[error("install pointer at {path} is not valid JSON: {source}")]
    Malformed {
        /// Which file.
        path: PathBuf,
        /// Cause.
        source: serde_json::Error,
    },
}

/// The version running now and the one before it.
///
/// Recording the previous one is why this file exists: rollback must know *what to go back
/// to*, and if it had to ask upward for that it could not roll back while cut off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurrentInstall {
    /// The version running now.
    pub version: String,
    /// Release id of that version.
    pub release_id: String,
    /// When it switched to this version (RFC 3339).
    pub installed_at: String,
    /// The previous version. Absent on a first install.
    #[serde(default)]
    pub previous_version: Option<String>,
}

/// Where one program lives.
#[derive(Debug, Clone)]
pub struct InstallSite {
    root: PathBuf,
}

impl InstallSite {
    /// Opens at the program's site directory.
    #[must_use]
    pub fn new(install_dir: &Path) -> Self {
        Self {
            root: install_dir.to_path_buf(),
        }
    }

    /// Site directory.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Where this version is unpacked.
    ///
    /// # Errors
    ///
    /// [`ManifestError::Escapes`] when the version string cannot be a path segment.
    pub fn version_dir(&self, version: &str) -> Result<PathBuf, ManifestError> {
        let version = version.trim();
        let bad = version.is_empty()
            || version
                .chars()
                .any(|c| c == '/' || c == '\\' || c == ':' || c.is_control())
            || version == "."
            || version == "..";
        if bad {
            return Err(ManifestError::Escapes {
                path: version.to_owned(),
            });
        }
        Ok(self.root.join(VERSIONS_DIR).join(version))
    }

    /// Path of the pointer file.
    #[must_use]
    pub fn pointer_path(&self) -> PathBuf {
        self.root.join(POINTER_FILE)
    }

    /// What runs now. No file means a first install.
    ///
    /// # Errors
    ///
    /// When it cannot be read ([`ManifestError::Io`]) or is not JSON
    /// ([`ManifestError::Malformed`]).
    pub fn current(&self) -> Result<Option<CurrentInstall>, ManifestError> {
        let path = self.pointer_path();
        let raw = match std::fs::read_to_string(&path) {
            Ok(raw) => raw,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(source) => return Err(ManifestError::Io { path, source }),
        };
        serde_json::from_str(&raw)
            .map(Some)
            .map_err(|source| ManifestError::Malformed { path, source })
    }

    /// Moves the pointer. It is the last step of an install: failing before it leaves the old
    /// version running, which is the default state for rollback.
    ///
    /// # Errors
    ///
    /// [`ManifestError::Io`] when it cannot be written.
    pub fn set_current(&self, pointer: &CurrentInstall) -> Result<(), ManifestError> {
        let path = self.pointer_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|source| ManifestError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let body =
            serde_json::to_string_pretty(pointer).map_err(|source| ManifestError::Malformed {
                path: path.clone(),
                source,
            })?;
        crate::files::write_atomic(&path, body.as_bytes())
            .map_err(|source| ManifestError::Io { path, source })
    }
}

/// Whether one archive entry stays inside the install folder.
///
/// This is where the classic zip-extraction accident happens (`../../windows/system32/...`).
/// The check is needed even when the signature is valid: a signature says *we made this*,
/// not *the contents are safe*. It also stops our own build pipeline from accidentally
/// emitting a relative path that leaves the folder.
///
/// # Errors
///
/// [`ManifestError::Escapes`] for an absolute path, a drive letter or `..`.
pub fn safe_entry_path(entry: &str) -> Result<PathBuf, ManifestError> {
    let escaped = || ManifestError::Escapes {
        path: entry.to_owned(),
    };
    // Zip speaks `/`, but archives made on Windows sometimes mix in `\`. Both count as
    // separators; checking only one would let an entry escape through the other.
    let normalized = entry.replace('\\', "/");
    if normalized.trim().is_empty() {
        return Err(escaped());
    }
    let path = PathBuf::from(&normalized);
    let mut safe = PathBuf::new();
    for component in path.components() {
        match component {
            // A drive prefix (`C:`) parses as `Prefix` only on Windows; on Unix it becomes a plain
            // `Normal("C:")` that would pass the arm below. An entry with a drive escapes wherever
            // the archive is unpacked, so a `Normal` containing a colon is refused on every OS
            // (NTFS alternate data streams, `name:stream`, too).
            Component::Normal(part) if part.to_string_lossy().contains(':') => {
                return Err(escaped());
            }
            Component::Normal(part) => safe.push(part),
            // Drive (`C:`), root (`/`), `..` and `.` are all refused. `.` is not skipped silently:
            // once it is allowed the line between normal and not blurs, and a normal archive never
            // has it.
            _ => return Err(escaped()),
        }
    }
    Ok(safe)
}

/// Builds a supervisor ledger entry from the manifest plus instance values.
///
/// Instance values (`instance_config`) come from outside the signature. In the manifest they
/// would need one signature per host, breaking the premise of one signature per release.
/// They are handed to the child as environment variables.
///
/// # Errors
///
/// When the executable is empty or the version cannot be a path.
pub fn to_entry(
    package_name: &str,
    version: &str,
    manifest: &Manifest,
    instance_config: &BTreeMap<String, String>,
    site: &InstallSite,
) -> Result<ManagedEntry, ManifestError> {
    if package_name.trim().is_empty() {
        return Err(ManifestError::Invalid(
            "package_name is required".to_owned(),
        ));
    }
    if manifest.executable.as_os_str().is_empty() {
        return Err(ManifestError::Invalid(
            "manifest.executable is required — the agent has to know what to start".to_owned(),
        ));
    }
    let version_dir = site.version_dir(version)?;
    let relative = safe_entry_path(&manifest.executable.to_string_lossy())?;

    Ok(ManagedEntry {
        package_name: package_name.trim().to_owned(),
        version: version.trim().to_owned(),
        executable: version_dir.join(relative),
        args: manifest.args.clone(),
        env: instance_config.clone(),
        // The working directory is that version's folder. Programs often read their own resources
        // by relative path, and inheriting the agent's working directory would break them.
        working_dir: Some(version_dir),
        peer_port: manifest.peer_port,
        peer_host: "127.0.0.1".to_owned(),
        peer_url: None,
        stop_grace_secs: manifest.stop_grace_secs,
        restart: crate::supervise::RestartPolicy::default(),
        respawn_exit_codes: manifest.respawn_exit_codes.clone(),
        memory_protected: manifest.memory_protected,
        sw_instance_id: None,
        autostart: crate::autostart::AutostartOptions::default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(tag: &str) -> (InstallSite, PathBuf) {
        let dir = std::env::temp_dir().join(format!("probe-agent-site-{tag}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        (InstallSite::new(&dir), dir)
    }

    fn manifest() -> Manifest {
        Manifest {
            schema_version: SCHEMA_VERSION,
            package_name: "probe-robot".to_owned(),
            install_dir: PathBuf::new(),
            post_install_script: None,
            executable: PathBuf::from("bin/app.exe"),
            args: vec!["--serve".to_owned()],
            peer_port: 51091,
            stop_grace_secs: None,
            respawn_exit_codes: Vec::new(),
            memory_protected: false,
        }
    }

    /// A program says it is one the robot cannot do without; one that says nothing is not.
    #[test]
    fn memory_protection_is_read_and_off_unless_asked() {
        let raw = br#"{ "schema_version": 1, "executable": "bin/app", "memory_protected": true }"#;
        assert!(Manifest::parse(raw).unwrap().memory_protected);
        let raw = br#"{ "schema_version": 1, "executable": "bin/app" }"#;
        assert!(!Manifest::parse(raw).unwrap().memory_protected);
    }

    /// The drive server's release manifest parses and is memory protected. It starts on the
    /// robot's own model file, kept outside the package so an update or a rollback leaves it
    /// alone; without that file the drive server refuses to start.
    #[test]
    fn the_drive_server_manifest_is_protected_and_names_the_robot_model() {
        let manifest = Manifest::parse(include_bytes!("../../robot/probe-manifest.json")).unwrap();
        assert!(manifest.memory_protected);
        assert_eq!(manifest.args, ["/etc/probe/robot/model.toml"]);
    }

    /// A program lists the codes that ask for a restart; 0 is never one of them.
    #[test]
    fn respawn_exit_codes_are_read_and_zero_is_refused() {
        let raw = br#"{ "schema_version": 1, "executable": "bin/app", "respawn_exit_codes": [3] }"#;
        assert_eq!(Manifest::parse(raw).unwrap().respawn_exit_codes, [3]);
        let zero =
            br#"{ "schema_version": 1, "executable": "bin/app", "respawn_exit_codes": [0] }"#;
        assert!(matches!(
            Manifest::parse(zero),
            Err(ManifestError::Invalid(_))
        ));
    }

    /// The smallest manifest a vendor can write must parse.
    #[test]
    fn the_smallest_manifest_a_vendor_can_write_parses() {
        let raw = br#"{ "schema_version": 1, "executable": "bin/app.exe" }"#;
        let manifest = Manifest::parse(raw).expect("minimal manifest");
        assert_eq!(manifest.executable, PathBuf::from("bin/app.exe"));
        assert_eq!(
            manifest.peer_port, 0,
            "no lower axis is a valid declaration"
        );
        assert!(manifest.args.is_empty());
    }

    /// An unknown version is not read by best guess: if a new field appeared and an old agent
    /// ignored it while installing, the vendor would believe its procedure had been followed.
    #[test]
    fn an_unknown_schema_version_is_refused() {
        let raw = br#"{ "schema_version": 99, "executable": "app" }"#;
        assert!(matches!(
            Manifest::parse(raw),
            Err(ManifestError::UnknownSchema { found: 99, .. })
        ));
    }

    /// Unknown fields are refused too: if a typo (`excutable`) silently fell back to a default,
    /// the release would run something else.
    #[test]
    fn an_unknown_field_is_refused_rather_than_ignored() {
        let raw = br#"{ "schema_version": 1, "executable": "app", "excutable": "typo" }"#;
        assert!(matches!(
            Manifest::parse(raw),
            Err(ManifestError::Malformed { .. })
        ));
    }

    #[test]
    fn a_vendor_cannot_point_the_install_anywhere_on_the_host() {
        for evil in [
            br#"{ "schema_version": 1, "executable": "/usr/bin/sh" }"#.as_slice(),
            br#"{ "schema_version": 1, "executable": "app", "install_dir": "../../elsewhere" }"#,
            br#"{ "schema_version": 1, "executable": "app", "post_install_script": "../x.bat" }"#,
        ] {
            assert!(
                matches!(Manifest::parse(evil), Err(ManifestError::Escapes { .. })),
                "must be refused: {}",
                String::from_utf8_lossy(evil)
            );
        }
    }

    #[test]
    fn the_site_folder_defaults_to_the_package_name() {
        let root = Path::new("apps");
        let mut m = manifest();
        assert_eq!(
            m.site_dir(root, "probe-robot").expect("ok"),
            root.join("probe-robot")
        );
        m.install_dir = PathBuf::from("robot-runtime");
        assert_eq!(
            m.site_dir(root, "probe-robot").expect("ok"),
            root.join("robot-runtime")
        );
    }

    /// Path escapes come in many forms; blocking one lets another in.
    #[test]
    fn an_archive_entry_cannot_leave_the_install_directory() {
        for evil in [
            "../outside.txt",
            "a/../../outside.txt",
            r"..\outside.txt",
            "/etc/passwd",
            r"C:\windows\system32\evil.dll",
            "./relative.txt",
            "   ",
        ] {
            assert!(
                matches!(safe_entry_path(evil), Err(ManifestError::Escapes { .. })),
                "`{evil}` must be refused"
            );
        }
    }

    #[test]
    fn an_ordinary_entry_survives_normalization() {
        assert_eq!(
            safe_entry_path("bin/app.exe").expect("ok"),
            PathBuf::from("bin").join("app.exe")
        );
        // A zip made on Windows carrying backslashes.
        assert_eq!(
            safe_entry_path(r"bin\app.exe").expect("ok"),
            PathBuf::from("bin").join("app.exe")
        );
    }

    #[test]
    fn a_version_cannot_be_a_path() {
        let (site, _dir) = site("version");
        for evil in ["..", "../x", r"..\x", "a/b", "", "  "] {
            assert!(
                matches!(site.version_dir(evil), Err(ManifestError::Escapes { .. })),
                "`{evil}` must be refused"
            );
        }
        assert!(
            site.version_dir("1.2.0")
                .expect("ok")
                .ends_with(Path::new("versions").join("1.2.0"))
        );
    }

    #[test]
    fn no_pointer_means_first_install() {
        let (site, _dir) = site("first");
        assert!(site.current().expect("read").is_none());
    }

    /// The pointer carries the previous version too; without it, rollback while cut off is
    /// impossible.
    #[test]
    fn the_pointer_remembers_what_it_replaced() {
        let (site, _dir) = site("pointer");
        site.set_current(&CurrentInstall {
            version: "1.3.0".to_owned(),
            release_id: "rel-2".to_owned(),
            installed_at: "2026-08-08T00:00:00Z".to_owned(),
            previous_version: Some("1.2.0".to_owned()),
        })
        .expect("write");

        let current = site.current().expect("read").expect("present");
        assert_eq!(current.version, "1.3.0");
        assert_eq!(current.previous_version.as_deref(), Some("1.2.0"));
    }

    #[test]
    fn the_entry_points_at_the_version_directory_not_the_root() {
        let (site, dir) = site("entry");
        let mut config = BTreeMap::new();
        config.insert("ROBOT_SERIAL".to_owned(), "SN-00123".to_owned());

        let entry = to_entry("probe-robot", "1.2.0", &manifest(), &config, &site).expect("entry");

        let expected = dir.join("versions").join("1.2.0");
        assert_eq!(entry.working_dir.as_deref(), Some(expected.as_path()));
        assert_eq!(entry.executable, expected.join("bin").join("app.exe"));
        // Instance values flow into the child's environment.
        assert_eq!(
            entry.env.get("ROBOT_SERIAL").map(String::as_str),
            Some("SN-00123")
        );
        assert_eq!(entry.peer_port, 51091);
    }

    #[test]
    fn an_executable_that_escapes_is_refused_like_an_archive_entry() {
        let (site, _dir) = site("escape-exe");
        let mut m = manifest();
        m.executable = PathBuf::from("../../elsewhere.exe");
        assert!(matches!(
            to_entry("p", "1.0.0", &m, &BTreeMap::new(), &site),
            Err(ManifestError::Escapes { .. })
        ));
    }

    #[test]
    fn a_manifest_without_an_executable_is_refused() {
        let (site, _dir) = site("no-exe");
        let mut m = manifest();
        m.executable = PathBuf::new();
        assert!(matches!(
            to_entry("p", "1.0.0", &m, &BTreeMap::new(), &site),
            Err(ManifestError::Invalid(_))
        ));
    }
}
