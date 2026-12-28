//! Running a file shipped inside an installed, signed release. See ADR-083.
//!
//! This is the agent's one general way to act on a host: the caller names a package, a file
//! in its installed version and the arguments, and reads what it prints. What the file does
//! is the release's business and what the output means is the caller's; the agent knows
//! neither.
//!
//! # The line between this and running any command is the signature
//!
//! - The path is an archive entry, relative to the installed version's folder; an absolute
//!   path or one that climbs out is refused like an archive entry would be.
//! - Right before the run, the artifact the version was installed from is verified again
//!   (hash and signature) and the file on disk must equal that entry byte for byte. A file
//!   changed after the install, or one the release never shipped, does not run.
//! - Nothing goes through a shell. `.ps1` and `.sh` get their interpreter picked by
//!   extension and receive the file path, never a command string; arguments stay separate.
//!
//! A run is delegated work: once started it goes on when the caller disconnects, and only
//! its time limit stops it, taking the whole process tree down.
//!
//! The file and everything it starts share one job object (Windows) or process group, so the
//! tree can be killed even after a process in the middle of it has ended. What the file
//! started is left running when the file ends, unless the command asks for it to end too
//! ([`pb::ExecDescendants`]).

use std::collections::BTreeMap;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use probe_proto::agent as pb;
use tokio::io::AsyncReadExt as _;

use crate::manifest::{InstallSite, ManifestError, safe_entry_path};
use crate::store::{ReleaseStore, StoreError};
use crate::supervise::ManagedEntry;
use crate::trust::{self, TrustError, TrustedKeys};

/// Time limit when the command names none.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_mins(10);

/// Longest time limit a command may ask for.
pub const MAX_TIMEOUT: Duration = Duration::from_hours(24);

/// Output kept across both streams; the rest is read and dropped so the program never blocks
/// on a full pipe.
pub const OUTPUT_CAP: usize = 1 << 20;

/// How long output is still read after the started process has ended.
///
/// A process it started can inherit the output pipes and keep them open for as long as it
/// lives. Waiting for that would hold the end frame and the package's busy mark with it, so
/// reading stops after this and the end frame says so.
pub const OUTPUT_GRACE: Duration = Duration::from_secs(2);

/// Where the frames of one run go.
pub type OutputSink = tokio::sync::mpsc::Sender<Result<pb::ExecOutput, tonic::Status>>;

/// Why a run was refused before it started.
#[derive(Debug, thiserror::Error)]
pub enum ExecError {
    /// The command is malformed.
    #[error("{0}")]
    Invalid(String),
    /// The package is not in this host's managed registry.
    #[error("`{0}` is not in this host's managed registry")]
    Unknown(String),
    /// The installed version cannot be tied to a signed release on this host.
    #[error("`{package}` cannot be verified: {reason}")]
    Unverified {
        /// Package asked for.
        package: String,
        /// What is missing or does not match.
        reason: String,
    },
    /// The path is not a file of the signed release, or the file on disk differs from it.
    #[error("`{path}` is not the file the signed release shipped: {reason}")]
    NotShipped {
        /// Path asked for.
        path: String,
        /// How it differs.
        reason: String,
    },
    /// Could not read what the check needs.
    #[error("{0}")]
    Io(String),
}

impl From<ManifestError> for ExecError {
    fn from(e: ManifestError) -> Self {
        Self::Invalid(e.to_string())
    }
}

impl From<StoreError> for ExecError {
    fn from(e: StoreError) -> Self {
        Self::Io(e.to_string())
    }
}

/// A run that passed every check and may start.
#[derive(Debug, Clone)]
pub struct Prepared {
    /// Program to start: the file itself, or its interpreter.
    pub program: PathBuf,
    /// Arguments after the program, the file path first when an interpreter runs it.
    pub args: Vec<String>,
    /// The installed version's folder.
    pub working_dir: PathBuf,
    /// The package's instance values, as its own process gets them.
    pub env: BTreeMap<String, String>,
    /// How long it may run.
    pub timeout: Duration,
    /// Whether the processes the file started are killed once the file has ended.
    pub end_descendants: bool,
}

/// Checks `command` against the installed version of its package and the signed release it
/// came from.
///
/// # Errors
///
/// See [`ExecError`]; every check fails closed.
pub async fn prepare(
    store: &ReleaseStore,
    keys: &TrustedKeys,
    entry: Option<&ManagedEntry>,
    command: &pb::ExecCommand,
) -> Result<Prepared, ExecError> {
    let package = command.package_name.trim();
    if package.is_empty() {
        return Err(ExecError::Invalid("package_name is required".to_owned()));
    }
    let timeout = timeout_of(command.timeout_secs)?;
    let entry = entry.ok_or_else(|| ExecError::Unknown(package.to_owned()))?;
    // An empty path is the package's own executable, so a caller need not know its name on
    // this host's OS.
    let relative = if command.path.trim().is_empty() {
        entry
            .working_dir
            .as_deref()
            .and_then(|dir| entry.executable.strip_prefix(dir).ok())
            .map(Path::to_path_buf)
            .ok_or_else(|| ExecError::Invalid("the package has no executable to run".to_owned()))?
    } else {
        safe_entry_path(&command.path)?
    };
    let unverified = |reason: String| ExecError::Unverified {
        package: package.to_owned(),
        reason,
    };

    // The version folder sits under `<site>/versions/`, next to the pointer that names the
    // release it was installed from.
    let version_dir = entry
        .working_dir
        .clone()
        .ok_or_else(|| unverified("it was not installed from a release".to_owned()))?;
    let site_root = version_dir
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| unverified("its folder is not an install site".to_owned()))?;
    let current = InstallSite::new(site_root)
        .current()?
        .ok_or_else(|| unverified("no install pointer".to_owned()))?;
    if current.version != entry.version {
        return Err(unverified(format!(
            "the pointer names {} but {} is registered",
            current.version, entry.version
        )));
    }
    let staged = store.staged(&current.release_id)?.ok_or_else(|| {
        unverified(format!(
            "release {} is no longer on this host",
            current.release_id
        ))
    })?;
    let artifact_path = store
        .release_dir(&staged.release_id)?
        .join(crate::store::ARTIFACT_FILE);
    let artifact = tokio::fs::read(&artifact_path)
        .await
        .map_err(|e| ExecError::Io(format!("{}: {e}", artifact_path.display())))?;
    trust::expect_hash(&staged.package_hash, &trust::sha256_hex(&artifact))
        .and_then(|()| keys.verify(&artifact, &staged.signature))
        .map_err(|e: TrustError| unverified(e.to_string()))?;

    let shipped = archive_entry(&artifact, &relative).map_err(|reason| ExecError::NotShipped {
        path: relative.display().to_string(),
        reason,
    })?;
    let file = version_dir.join(&relative);
    let on_disk = tokio::fs::read(&file)
        .await
        .map_err(|e| ExecError::NotShipped {
            path: relative.display().to_string(),
            reason: format!("cannot read {}: {e}", file.display()),
        })?;
    if trust::sha256_hex(&on_disk) != trust::sha256_hex(&shipped) {
        return Err(ExecError::NotShipped {
            path: relative.display().to_string(),
            reason: "the file changed after the install".to_owned(),
        });
    }

    let (program, args) = launcher(&file, &command.args);
    Ok(Prepared {
        program,
        args,
        working_dir: version_dir,
        env: entry.launch_env(),
        timeout,
        end_descendants: command.descendants == pb::ExecDescendants::End as i32,
    })
}

fn timeout_of(secs: u32) -> Result<Duration, ExecError> {
    if secs == 0 {
        return Ok(DEFAULT_TIMEOUT);
    }
    let asked = Duration::from_secs(u64::from(secs));
    if asked > MAX_TIMEOUT {
        return Err(ExecError::Invalid(format!(
            "timeout_secs is at most {}",
            MAX_TIMEOUT.as_secs()
        )));
    }
    Ok(asked)
}

/// Most bytes the file to run may inflate to. It is held in memory, and the archive's claim
/// of its size is not to be trusted.
const MAX_FILE_BYTES: u64 = 512 << 20;

/// The bytes of `relative` in the release archive. Archive names use `/`; one written with
/// `\` on Windows matches too, the same leniency as unpacking.
fn archive_entry(artifact: &[u8], relative: &Path) -> Result<Vec<u8>, String> {
    let mut archive =
        zip::ZipArchive::new(std::io::Cursor::new(artifact)).map_err(|e| e.to_string())?;
    let wanted: Vec<String> = relative
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    for index in 0..archive.len() {
        let file = archive.by_index(index).map_err(|e| e.to_string())?;
        if file.is_dir() {
            continue;
        }
        let name = file.name().map_err(|e| e.to_string())?.into_owned();
        let parts: Vec<&str> = name.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
        if parts == wanted {
            let mut bytes = Vec::new();
            file.take(MAX_FILE_BYTES + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())?;
            if bytes.len() as u64 > MAX_FILE_BYTES {
                return Err(format!("the file inflates past {MAX_FILE_BYTES} bytes"));
            }
            return Ok(bytes);
        }
    }
    Err("the release has no such file".to_owned())
}

/// The program that runs `file` and its arguments. Scripts get their interpreter by
/// extension and only the file path, so no argument is ever parsed as a command.
#[must_use]
pub fn launcher(file: &Path, args: &[String]) -> (PathBuf, Vec<String>) {
    let extension = file
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase());
    let path = file.to_string_lossy().into_owned();
    let with = |program: &str, head: &[&str]| {
        let mut all: Vec<String> = head.iter().map(|s| (*s).to_owned()).collect();
        all.push(path.clone());
        all.extend(args.iter().cloned());
        (PathBuf::from(program), all)
    };
    match extension.as_deref() {
        Some("ps1") => with(
            if cfg!(windows) { "powershell" } else { "pwsh" },
            &[
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ],
        ),
        Some("sh") => with("sh", &[]),
        // Executables and `.bat`/`.cmd` start directly; the standard library quotes batch
        // arguments safely or refuses them.
        _ => (file.to_path_buf(), args.to_vec()),
    }
}

/// Runs `prepared`, sending its output and then the end frame to `sink`.
pub async fn run(prepared: Prepared, sink: &OutputSink) {
    let mut command = tokio::process::Command::new(&prepared.program);
    command
        .args(&prepared.args)
        .current_dir(&prepared.working_dir)
        .envs(&prepared.env)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut command = process_wrap::tokio::CommandWrap::from(command);
    #[cfg(windows)]
    command.wrap(process_wrap::tokio::JobObject);
    #[cfg(unix)]
    command.wrap(process_wrap::tokio::ProcessGroup::leader());
    // The shipped file was written a moment ago and may be held busy for a moment.
    let mut child = match crate::spawn_busy::spawn_unbusy(|| command.spawn()).await {
        Ok(child) => child,
        Err(e) => {
            let _ = sink
                .send(Ok(end_frame(pb::ExecEnd {
                    error: format!("could not start {}: {e}", prepared.program.display()),
                    ..Default::default()
                })))
                .await;
            return;
        }
    };

    let budget = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(OUTPUT_CAP));
    let truncated = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let pumps = [
        child.stdout().take().map(|out| {
            tokio::spawn(pump(
                out,
                sink.clone(),
                true,
                budget.clone(),
                truncated.clone(),
            ))
        }),
        child.stderr().take().map(|err| {
            tokio::spawn(pump(
                err,
                sink.clone(),
                false,
                budget.clone(),
                truncated.clone(),
            ))
        }),
    ];

    let mut end = pb::ExecEnd::default();
    // The started process alone: the wrapper's own wait also waits for everything it started.
    match tokio::time::timeout(prepared.timeout, child.inner_mut().wait()).await {
        Ok(Ok(status)) => {
            end.exit_code = status.code();
            if prepared.end_descendants {
                end_the_rest(child.as_mut());
            }
        }
        Ok(Err(e)) => end.error = format!("could not wait for it: {e}"),
        Err(_) => {
            kill_tree(child.as_mut()).await;
            end.timed_out = true;
            end.error = format!(
                "no end within {}s — the process tree was killed",
                prepared.timeout.as_secs()
            );
        }
    }
    let deadline = tokio::time::Instant::now() + OUTPUT_GRACE;
    let mut held_open = false;
    for mut pump in pumps.into_iter().flatten() {
        if tokio::time::timeout_at(deadline, &mut pump).await.is_err() {
            pump.abort();
            held_open = true;
        }
    }
    if held_open {
        let note = format!(
            "output was still held open {}s after the end, by a process it started — \
             stopped reading",
            OUTPUT_GRACE.as_secs()
        );
        end.error = if end.error.is_empty() {
            note
        } else {
            format!("{}; {note}", end.error)
        };
    }
    end.truncated = truncated.load(std::sync::atomic::Ordering::Acquire);
    let _ = sink.send(Ok(end_frame(end))).await;
}

async fn pump<R: tokio::io::AsyncRead + Unpin>(
    mut from: R,
    sink: OutputSink,
    stdout: bool,
    budget: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    truncated: std::sync::Arc<std::sync::atomic::AtomicBool>,
) {
    use std::sync::atomic::Ordering;

    let mut buffer = vec![0_u8; 8192];
    loop {
        let n = match from.read(&mut buffer).await {
            Ok(0) | Err(_) => return,
            Ok(n) => n,
        };
        let granted = budget
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |left| {
                Some(left.saturating_sub(n))
            })
            .map_or(0, |left| left.min(n));
        if granted < n {
            truncated.store(true, Ordering::Release);
        }
        if granted == 0 {
            continue;
        }
        let chunk = buffer[..granted].to_vec();
        let frame = if stdout {
            pb::ExecOutput {
                stdout: chunk,
                ..Default::default()
            }
        } else {
            pb::ExecOutput {
                stderr: chunk,
                ..Default::default()
            }
        };
        // A caller that went away does not stop the run; its output is simply not delivered.
        let _ = sink.send(Ok(frame)).await;
    }
}

fn end_frame(end: pb::ExecEnd) -> pb::ExecOutput {
    pb::ExecOutput {
        end: Some(end),
        ..Default::default()
    }
}

/// Kills `child` and everything it started.
async fn kill_tree(child: &mut dyn process_wrap::tokio::ChildWrapper) {
    if let Err(e) = child.start_kill() {
        tracing::warn!("exec: could not kill the process tree: {e}");
    }
    let _ = child.inner_mut().wait().await;
}

/// Kills what the ended `child` started. A group already empty is no error.
fn end_the_rest(child: &mut dyn process_wrap::tokio::ChildWrapper) {
    if let Err(e) = child.start_kill() {
        tracing::debug!("exec: nothing left to end: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_gets_its_interpreter_and_only_the_file_path() {
        let args = vec!["a; rm -rf /".to_owned(), "$(x)".to_owned()];
        let (program, all) = launcher(Path::new("/v/1/tools/go.sh"), &args);
        assert_eq!(program, PathBuf::from("sh"));
        assert_eq!(all, ["/v/1/tools/go.sh", "a; rm -rf /", "$(x)"]);

        let (program, all) = launcher(Path::new("/v/1/tools/Go.PS1"), &args);
        assert!(program.to_string_lossy().contains("pwsh") || program.ends_with("powershell"));
        assert_eq!(
            &all[..5],
            [
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File"
            ]
        );
        assert_eq!(&all[5..], ["/v/1/tools/Go.PS1", "a; rm -rf /", "$(x)"]);
    }

    #[test]
    fn a_program_starts_as_itself() {
        let args = vec!["--x".to_owned()];
        let (program, all) = launcher(Path::new("/v/1/fleet-serve"), &args);
        assert_eq!(program, PathBuf::from("/v/1/fleet-serve"));
        assert_eq!(all, args);
    }

    #[test]
    fn the_time_limit_defaults_and_is_bounded() {
        assert_eq!(timeout_of(0).unwrap(), DEFAULT_TIMEOUT);
        assert_eq!(timeout_of(5).unwrap(), Duration::from_secs(5));
        assert!(timeout_of(86_401).is_err());
    }
}
