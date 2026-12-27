//! Starting, stopping and restarting managed software.
//!
//! # The ledger is a file
//!
//! The agent knows *what it manages* from one file in the data directory, [`REGISTRY_FILE`].
//! A person can place it by hand, and `Install` writes it, so its shape carries what a
//! manifest does (executable, arguments, working directory, lower-axis port).
//!
//! # What counts as observation
//!
//! `Supervisor` holds a handle only to what it started itself, and an agent that starts again
//! holds none: the programs outlive it. So whether one runs is told by three things
//! ([`Supervisor::presence`]): the handle, an answer to `Alive`, and the pid an earlier run of
//! the agent recorded. A program none of them could speak for is
//! [`SoftwareState::Unreachable`], *I cannot see it*, which is not *it is not running*.
//!
//! What runs is stopped before anything takes its place, held or not. A second copy beside it
//! could not open its port and would end, while the first went on answering for it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub use crate::restart::RestartPolicy;

#[cfg(feature = "serve")]
use crate::peers::client::PeerClient;
#[cfg(feature = "serve")]
use crate::peers::safety::{PeerAnswer, PeerVerdict, SafetyDecision, SafetyIntent, decide};
#[cfg(feature = "serve")]
use crate::restart::{Ended, RestartBook, Verdict};
#[cfg(feature = "serve")]
use std::time::Duration;

/// File name of the managed ledger, under the data directory.
pub const REGISTRY_FILE: &str = "managed.json";

/// One program this host manages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManagedEntry {
    /// Package name: the name the upper axis (`ControlCommand.package_name`) uses.
    pub package_name: String,
    /// Version installed now.
    pub version: String,
    /// Executable to start.
    pub executable: PathBuf,
    /// Arguments.
    #[serde(default)]
    pub args: Vec<String>,
    /// Environment variables for the child, laid over the environment inherited from the agent.
    ///
    /// An install fills this from the operator's instance values (`instance_config`); the
    /// manifest itself carries no environment.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// Working directory. When absent, the agent's is inherited.
    #[serde(default)]
    pub working_dir: Option<PathBuf>,
    /// Port the lower axis listens on. 0 declares the contract is not implemented, which is an
    /// answer rather than silence (see the [`crate::peers::safety`] module docs).
    #[serde(default)]
    pub peer_port: u16,
    /// Host to call the lower axis on. Defaults to this machine: the agent manages only
    /// software on its own host.
    #[serde(default = "loopback")]
    pub peer_host: String,
    /// Overrides the lower-axis address entirely. When empty, it is built from
    /// `peer_host`/`peer_port`.
    ///
    /// It exists because the manifest carries only a port (`InstallManifest.peer_port`), so a
    /// site that wants TLS on this axis has no way to say so through the manifest. Writing
    /// `https://...` here turns it on without a code change.
    #[serde(default)]
    pub peer_url: Option<String>,
    /// How long a graceful stop (`RequestStop`) may take before the agent kills. Manifest data
    /// (ADR-048); when absent, [`DEFAULT_STOP_GRACE_SECS`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_grace_secs: Option<u32>,
    /// What to do when it dies on its own: the operator's option, sent by Solution.
    #[serde(default)]
    pub restart: RestartPolicy,
    /// Exit codes that ask to be started again rather than report a failure: restarted
    /// at once when restarting is on, and not counted toward a crash loop. Manifest data
    /// (ADR-048 Am.4).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub respawn_exit_codes: Vec<i32>,
    /// Spared by the kernel's out-of-memory killer as the agent is. Manifest data; see
    /// [`crate::oom`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub memory_protected: bool,
    /// This install's id on Solution's ledger, sent with `Configure`. The program gets it as
    /// [`SW_INSTANCE_ID_ENV`], so it can name its install to Solution without its host name,
    /// which changes and is shared by every install on the host.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sw_instance_id: Option<String>,
    /// Whether and how the agent starts it without being told to: Solution's option, sent with
    /// `Configure`. Off when absent.
    #[serde(
        default,
        skip_serializing_if = "crate::autostart::AutostartOptions::is_off"
    )]
    pub autostart: crate::autostart::AutostartOptions,
}

/// The variable a managed program reads its manifest's `respawn_exit_codes` from,
/// comma separated: a program that ends with one of them to be started again learns
/// from it that an agent will (ADR-048 Amendment 9).
pub const RESPAWN_EXIT_CODES_ENV: &str = "PROBE_RESPAWN_EXIT_CODES";

/// The variable a managed program reads its install's ledger id from.
pub const SW_INSTANCE_ID_ENV: &str = "PROBE_SW_INSTANCE_ID";

/// Grace for a graceful stop when the manifest names none.
pub const DEFAULT_STOP_GRACE_SECS: u32 = 30;

/// How long a killed process may take to leave the OS process list.
#[cfg(feature = "serve")]
const KILL_BOUND: Duration = Duration::from_secs(10);

/// How often a process this agent holds no handle to is looked for while it ends.
#[cfg(feature = "serve")]
const GONE_POLL: Duration = Duration::from_millis(500);

fn loopback() -> String {
    "127.0.0.1".to_owned()
}

impl ManagedEntry {
    /// An entry with every optional field at the value an absent field deserializes to.
    #[must_use]
    pub fn new(
        package_name: impl Into<String>,
        version: impl Into<String>,
        executable: impl Into<PathBuf>,
    ) -> Self {
        Self {
            package_name: package_name.into(),
            version: version.into(),
            executable: executable.into(),
            args: Vec::new(),
            env: BTreeMap::new(),
            working_dir: None,
            peer_port: 0,
            peer_host: loopback(),
            peer_url: None,
            stop_grace_secs: None,
            restart: RestartPolicy::default(),
            respawn_exit_codes: Vec::new(),
            memory_protected: false,
            sw_instance_id: None,
            autostart: crate::autostart::AutostartOptions::default(),
        }
    }

    /// The environment the program starts with: the instance values, the exit codes
    /// it is started again on, and the install's ledger id once Solution has sent it.
    #[must_use]
    pub fn launch_env(&self) -> BTreeMap<String, String> {
        let mut env = self.env.clone();
        if !self.respawn_exit_codes.is_empty() {
            let codes: Vec<String> = self
                .respawn_exit_codes
                .iter()
                .map(ToString::to_string)
                .collect();
            env.insert(RESPAWN_EXIT_CODES_ENV.to_owned(), codes.join(","));
        }
        if let Some(id) = &self.sw_instance_id {
            env.insert(SW_INSTANCE_ID_ENV.to_owned(), id.clone());
        }
        env
    }

    /// Seconds a graceful stop may take before the kill.
    #[must_use]
    pub fn stop_grace_secs(&self) -> u32 {
        self.stop_grace_secs.unwrap_or(DEFAULT_STOP_GRACE_SECS)
    }

    /// Lower-axis address. None when the port is 0 and there is no `peer_url`.
    ///
    /// The default scheme is `http` because this axis runs only inside one host: the trust
    /// boundary is the host itself, and traffic stays on loopback. The rule differs from the
    /// upper axis (ADR-041, mTLS) not by carelessness but because the audience differs: third
    /// parties implement this axis, and the moment it demanded our CA a three-RPC integration
    /// would turn into a certificate distribution business. A site that needs TLS sets it
    /// through [`Self::peer_url`].
    #[must_use]
    pub fn peer_endpoint(&self) -> Option<String> {
        if let Some(url) = self.peer_url.as_ref().filter(|u| !u.trim().is_empty()) {
            return Some(url.trim().to_owned());
        }
        (self.peer_port != 0).then(|| format!("http://{}:{}", self.peer_host, self.peer_port))
    }
}

/// A problem while reading the ledger.
#[derive(Debug, thiserror::Error)]
pub enum RegistryError {
    /// The file exists but cannot be read.
    #[error("managed registry at {path}: {source}")]
    Io {
        /// Which file.
        path: PathBuf,
        /// Cause.
        source: std::io::Error,
    },
    /// The file can be read but is not valid.
    #[error("managed registry at {path} is not valid JSON: {source}")]
    Malformed {
        /// Which file.
        path: PathBuf,
        /// Cause.
        source: serde_json::Error,
    },
    /// The same name appears twice; there is no telling which one to stop.
    #[error("managed registry at {path} lists `{package_name}` more than once")]
    Duplicate {
        /// Which file.
        path: PathBuf,
        /// The duplicated name.
        package_name: String,
    },
}

/// What this host manages.
#[derive(Debug, Clone, Default)]
pub struct Registry {
    entries: BTreeMap<String, ManagedEntry>,
}

impl Registry {
    /// Builds from a list, refusing duplicate names.
    ///
    /// # Errors
    ///
    /// [`RegistryError::Duplicate`] when a `package_name` appears more than once.
    pub fn from_entries(entries: Vec<ManagedEntry>, path: &Path) -> Result<Self, RegistryError> {
        let mut map = BTreeMap::new();
        for entry in entries {
            let name = entry.package_name.clone();
            if map.insert(name.clone(), entry).is_some() {
                return Err(RegistryError::Duplicate {
                    path: path.to_path_buf(),
                    package_name: name,
                });
            }
        }
        Ok(Self { entries: map })
    }

    /// Reads from the data directory. No file means an empty ledger: a host with nothing
    /// installed yet is a normal state, and failing startup over it would keep a freshly placed
    /// agent from coming up.
    ///
    /// # Errors
    ///
    /// When the file exists but cannot be read ([`RegistryError::Io`]), is not JSON
    /// ([`RegistryError::Malformed`]), or repeats a name ([`RegistryError::Duplicate`]).
    pub fn load(data_dir: &Path) -> Result<Self, RegistryError> {
        let path = data_dir.join(REGISTRY_FILE);
        let raw = match std::fs::read_to_string(&path) {
            Ok(raw) => raw,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(source) => return Err(RegistryError::Io { path, source }),
        };
        let entries: Vec<ManagedEntry> =
            serde_json::from_str(&raw).map_err(|source| RegistryError::Malformed {
                path: path.clone(),
                source,
            })?;
        Self::from_entries(entries, &path)
    }

    /// Looks up by name.
    #[must_use]
    pub fn get(&self, package_name: &str) -> Option<&ManagedEntry> {
        self.entries.get(package_name)
    }

    /// All entries, by name.
    pub fn entries(&self) -> impl Iterator<Item = &ManagedEntry> {
        self.entries.values()
    }

    /// Number of managed programs.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether it manages nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Inserts or replaces one entry, as an install does.
    ///
    /// Replacing is the normal path: an update is a new version under the same name, and two
    /// lines with the same name are refused as [`RegistryError::Duplicate`] in the first place.
    pub fn upsert(&mut self, entry: ManagedEntry) {
        self.entries.insert(entry.package_name.clone(), entry);
    }

    /// Removes one entry: the rollback when a first install failed.
    ///
    /// Left in place, the agent would believe something that never came up is managed and
    /// report it every tick.
    pub fn remove(&mut self, package_name: &str) -> Option<ManagedEntry> {
        self.entries.remove(package_name)
    }

    /// Writes the ledger to disk.
    ///
    /// A record of an install must survive restarts. Without this file the agent would not see
    /// what it installed as managed on the next start, and that software would become *running,
    /// but nobody knows*.
    ///
    /// # Errors
    ///
    /// [`RegistryError::Io`] when it cannot be written.
    pub fn save(&self, data_dir: &Path) -> Result<(), RegistryError> {
        let path = data_dir.join(REGISTRY_FILE);
        let entries: Vec<&ManagedEntry> = self.entries.values().collect();
        let body =
            serde_json::to_string_pretty(&entries).map_err(|source| RegistryError::Malformed {
                path: path.clone(),
                source,
            })?;
        std::fs::create_dir_all(data_dir).map_err(|source| RegistryError::Io {
            path: data_dir.to_path_buf(),
            source,
        })?;
        crate::files::write_atomic(&path, body.as_bytes())
            .map_err(|source| RegistryError::Io { path, source })
    }
}

/// State of a program as the agent sees it. One-to-one with `SoftwareState` in `agent.proto`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoftwareState {
    /// Started by the agent and still alive.
    Running,
    /// Started by the agent and then stopped, or it exited on its own.
    Stopped,
    /// The process is alive in the OS but does not answer `Alive`. The agent lost its handle
    /// to its own restart and found the process again in the OS process list. Unlike
    /// `Unreachable` (not there at all) it is recoverable, which is what enables force-stop.
    Unresponsive,
    /// The agent cannot tell: nothing to ask, and no record of a process. That does not mean
    /// it is not running.
    Unreachable,
    /// It kept dying and the agent stopped restarting it.
    CrashLoop,
}

/// Why a start or stop failed.
#[cfg(feature = "serve")]
#[derive(Debug, thiserror::Error)]
pub enum SuperviseError {
    /// Not in the ledger. What is not managed is not touched.
    #[error("`{0}` is not in this host's managed registry")]
    Unknown(String),
    /// Already running. Starting it twice means a fight over the port.
    #[error("`{0}` is already running")]
    AlreadyRunning(String),
    /// A stop is already under way; it ends in stopped or in a kill failure.
    #[error("`{0}` is already stopping")]
    Stopping(String),
    /// This agent did not start it, and it did not stop when asked to.
    #[error(
        "this agent did not start `{0}` — it holds no handle to that process. Start it through \
         the agent, or stop it where it was started."
    )]
    NotOurs(String),
    /// Stopped by someone else between the stop and the start of a restart.
    #[error("`{0}` was stopped while it was being started again")]
    StoppedMeanwhile(String),
    /// The executable could not be started.
    #[error("starting `{package_name}` ({executable}): {source}")]
    Spawn {
        /// Which package.
        package_name: String,
        /// What it tried to start. A mismatched relative path is the most common cause, so
        /// without the path in the reason a person would have to look twice.
        executable: String,
        /// Cause.
        source: std::io::Error,
    },
    /// Could not kill it.
    #[error("stopping `{package_name}`: {source}")]
    Kill {
        /// Which package.
        package_name: String,
        /// Cause.
        source: std::io::Error,
    },
}

/// Whether a program runs, by all the agent can tell.
#[cfg(feature = "serve")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    /// This agent holds its process, and it is alive.
    Held,
    /// It runs, and this agent holds no handle to it.
    Unheld {
        /// The process, when an earlier run of the agent started it.
        pid: Option<u32>,
        /// Whether it answers `Alive`.
        answers: bool,
    },
    /// Nothing of it runs.
    Gone,
    /// Cannot be told: it was not started by this run of the agent, has no lower axis to ask
    /// and left no record of a process, or the record cannot be read.
    Unseen,
}

/// What became of the process an agent recorded for a program.
#[cfg(feature = "serve")]
enum Recorded {
    /// The OS still runs it.
    Runs(u32),
    /// It is gone, or there never was one.
    Gone {
        /// Whether one was on record.
        was: bool,
    },
    /// The record or the process list cannot be read.
    Unknown,
}

/// How a program is ended.
#[cfg(feature = "serve")]
#[derive(Clone, Copy)]
enum Way {
    /// Asked to stop cleanly first, for this reason.
    Asked(SafetyIntent),
    /// Killed.
    Forced,
}

/// The hand that starts and stops managed programs on this host.
///
/// A program an earlier run of the agent started is stopped as one it holds a handle to. One a
/// person started by hand is asked to stop and never killed: a remote command reaches only as
/// far as what was started remotely, or as the program itself agrees to.
#[cfg(feature = "serve")]
pub struct Supervisor {
    /// Installs change this ledger, hence the lock.
    registry: std::sync::RwLock<Registry>,
    /// Where the ledger is written back, since installs must survive restarts.
    data_dir: PathBuf,
    children: tokio::sync::Mutex<BTreeMap<String, Slot>>,
    /// Restarts per package within the window.
    restarts: std::sync::Mutex<RestartBook>,
    /// Held while the pid file is read and written back.
    pids: std::sync::Mutex<()>,
}

/// A program that died on its own, found by [`Supervisor::reap`].
#[cfg(feature = "serve")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Death {
    /// Which package.
    pub package_name: String,
    /// Its exit code; `None` when a signal ended it or a restart failed to start it.
    pub code: Option<i32>,
    /// What the agent does about it.
    pub verdict: Verdict,
}

/// What the agent knows first-hand about one package.
///
/// [`Slot::Stopped`] exists because emptying the slot would make the next query answer
/// *I cannot see it* for a process the agent just killed. That is not true: it was not
/// unseen but stopped by the agent itself, and the difference changes what the operator
/// should press next.
#[cfg(feature = "serve")]
enum Slot {
    /// Started by this agent, handle held.
    Running(Box<tokio::process::Child>),
    /// Being stopped: the handle is out with the stop, and the process still runs.
    Stopping,
    /// Died on its own; started again at `at`.
    Restarting {
        /// When.
        at: std::time::Instant,
    },
    /// Stopped by a restart that is about to start it.
    Starting,
    /// Kept dying; left for a person once `settled`: until then it may still go back a version.
    CrashLoop {
        /// Whether the watch is done with it.
        settled: bool,
    },
    /// Stopped by this agent (or what it started exited on its own).
    Stopped,
}

#[cfg(feature = "serve")]
impl Slot {
    /// The slot of a program that died and is to be treated as `verdict` says.
    fn after(verdict: Verdict, policy: RestartPolicy, now: std::time::Instant) -> Self {
        match verdict {
            Verdict::RestartAfter(delay) | Verdict::Respawn(delay) => {
                Self::Restarting { at: now + delay }
            }
            Verdict::CrashLoop => Self::CrashLoop {
                settled: !policy.rolls_back(),
            },
            Verdict::Leave => Self::Stopped,
        }
    }
}

#[cfg(feature = "serve")]
impl Supervisor {
    /// Stands up with the ledger. `data_dir` is where installs write the ledger back.
    #[must_use]
    pub fn new(registry: Registry, data_dir: &Path) -> Self {
        Self {
            registry: std::sync::RwLock::new(registry),
            data_dir: data_dir.to_path_buf(),
            children: tokio::sync::Mutex::new(BTreeMap::new()),
            restarts: std::sync::Mutex::new(RestartBook::default()),
            pids: std::sync::Mutex::new(()),
        }
    }

    fn book(&self) -> std::sync::MutexGuard<'_, RestartBook> {
        self.restarts
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Finds the programs that died on their own since the last call and settles each by
    /// its restart option: left stopped, due for a restart, or in a crash loop.
    pub async fn reap(&self) -> Vec<Death> {
        let registry = self.registry();
        let now = std::time::Instant::now();
        let mut deaths = Vec::new();
        let mut children = self.children.lock().await;
        for (package_name, slot) in children.iter_mut() {
            let Slot::Running(child) = slot else {
                continue;
            };
            let Ok(Some(status)) = child.try_wait() else {
                continue;
            };
            let entry = registry.get(package_name);
            let policy = entry.map_or(RestartPolicy::Off, |e| e.restart);
            let ended = Ended::of(
                status.code(),
                entry.map_or(&[][..], |e| &e.respawn_exit_codes),
            );
            let verdict = self.book().on_exit(package_name, ended, policy, now);
            *slot = Slot::after(verdict, policy, now);
            deaths.push(Death {
                package_name: package_name.clone(),
                code: status.code(),
                verdict,
            });
        }
        drop(children);
        // A dead process is not something to recover; a restart records its new pid.
        for death in &deaths {
            self.clear_pid(&death.package_name);
        }
        deaths
    }

    /// Starts again what is due. A start that fails counts as another death and is returned
    /// like one, so a crash loop it ends in is settled the same way as one [`Self::reap`] finds.
    pub async fn restart_due(&self) -> Vec<Death> {
        let now = std::time::Instant::now();
        let due: Vec<String> = self
            .children
            .lock()
            .await
            .iter()
            .filter(|(_, slot)| matches!(slot, Slot::Restarting { at } if *at <= now))
            .map(|(name, _)| name.clone())
            .collect();
        let mut failed = Vec::new();
        for package_name in due {
            match self.launch(&package_name, true).await {
                Ok(true) => {
                    tracing::warn!(package = %package_name, "agent: restarted after it died");
                }
                Ok(false) => {}
                Err(e) => {
                    tracing::error!(package = %package_name, error = %e, "agent: restart failed");
                    let policy = self
                        .registry()
                        .get(&package_name)
                        .map_or(RestartPolicy::Off, |e| e.restart);
                    let verdict = self
                        .book()
                        .on_exit(&package_name, Ended::Failed, policy, now);
                    let mut children = self.children.lock().await;
                    if matches!(children.get(&package_name), Some(Slot::Restarting { .. })) {
                        children.insert(package_name.clone(), Slot::after(verdict, policy, now));
                        failed.push(Death {
                            package_name,
                            code: None,
                            verdict,
                        });
                    }
                }
            }
        }
        failed
    }

    /// Notes that the watch is done with a program in a crash loop: it stays down.
    pub(crate) async fn settle_crash_loop(&self, package_name: &str) {
        if let Some(Slot::CrashLoop { settled }) = self.children.lock().await.get_mut(package_name)
        {
            *settled = true;
        }
    }

    /// Sets what Solution owns about a program — its restart option, its install's ledger id,
    /// its start options, each only when given — and writes the ledger. The id reaches the program at its next
    /// start.
    ///
    /// # Errors
    ///
    /// [`SuperviseError::Unknown`] when it is not managed here; the ledger write failing is
    /// logged, not returned — the option holds in memory until the next write.
    pub fn configure(
        &self,
        package_name: &str,
        restart: Option<RestartPolicy>,
        sw_instance_id: Option<&str>,
        autostart: Option<crate::autostart::AutostartOptions>,
    ) -> Result<(), SuperviseError> {
        let mut entry = self
            .registry()
            .get(package_name)
            .cloned()
            .ok_or_else(|| SuperviseError::Unknown(package_name.to_owned()))?;
        let before = (entry.restart, entry.sw_instance_id.clone(), entry.autostart);
        if let Some(restart) = restart {
            entry.restart = restart;
        }
        if let Some(id) = sw_instance_id {
            entry.sw_instance_id = Some(id.to_owned());
        }
        if let Some(autostart) = autostart {
            entry.autostart = autostart;
        }
        if (entry.restart, entry.sw_instance_id.clone(), entry.autostart) == before {
            return Ok(());
        }
        if let Err(e) = self.register(entry) {
            tracing::warn!(%package_name, error = %e, "agent: the options were not written");
        }
        Ok(())
    }

    /// A copy of the managed ledger as it is now.
    ///
    /// A copy, not a reference, because installs change the ledger and a held reference would
    /// change underneath. The ledger has one line per managed program, so copying is cheap.
    ///
    /// A poisoned lock does not stop the agent: it holds a plain map that cannot be left broken,
    /// and killing the agent here would cost the host its means of repair.
    #[must_use]
    pub fn registry(&self) -> Registry {
        self.registry
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Records one ledger line for an install.
    ///
    /// It is written to the file too: if it did not survive a restart, the software just
    /// installed would become *running, but nobody knows* on the next start.
    ///
    /// # Errors
    ///
    /// [`RegistryError`] when the file cannot be written. The in-memory ledger has already
    /// changed by then; it is not reverted because the running process is real, and what must
    /// surface is the warning that the fact could not be recorded, not the record's removal.
    pub fn register(&self, entry: ManagedEntry) -> Result<(), RegistryError> {
        let snapshot = {
            let mut registry = self
                .registry
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            registry.upsert(entry);
            registry.clone()
        };
        snapshot.save(&self.data_dir)
    }

    /// Removes one ledger line, when a first install failed.
    ///
    /// # Errors
    ///
    /// [`RegistryError`] when the file cannot be written.
    pub fn unregister(&self, package_name: &str) -> Result<(), RegistryError> {
        let snapshot = {
            let mut registry = self
                .registry
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            registry.remove(package_name);
            registry.clone()
        };
        snapshot.save(&self.data_dir)
    }

    /// Starts a program.
    ///
    /// # Errors
    ///
    /// When it is not in the ledger ([`SuperviseError::Unknown`]), is already running
    /// ([`SuperviseError::AlreadyRunning`]) — also as a copy this agent holds no handle to — or
    /// the executable fails to start ([`SuperviseError::Spawn`]).
    pub async fn start(&self, package_name: &str) -> Result<(), SuperviseError> {
        if matches!(self.presence(package_name).await, Presence::Unheld { .. }) {
            return Err(SuperviseError::AlreadyRunning(package_name.to_owned()));
        }
        self.start_stopped(package_name).await
    }

    /// [`Self::start`] for a caller that has just seen that nothing of the program runs.
    pub(crate) async fn start_stopped(&self, package_name: &str) -> Result<(), SuperviseError> {
        self.book().clear(package_name);
        self.launch(package_name, false).await.map(|_| ())
    }

    /// Starts a program; with `only_if_due`, only while its slot still waits to be started
    /// again (a person may have stopped it meanwhile) — false when it no longer does.
    async fn launch(&self, package_name: &str, only_if_due: bool) -> Result<bool, SuperviseError> {
        let entry = self
            .registry()
            .get(package_name)
            .cloned()
            .ok_or_else(|| SuperviseError::Unknown(package_name.to_owned()))?;

        let mut children = self.children.lock().await;
        if let Some(Slot::Running(child)) = children.get_mut(package_name) {
            // `try_wait` returning None means it is still alive. Some means it has exited, so the
            // slot is given up.
            if matches!(child.try_wait(), Ok(None)) {
                return Err(SuperviseError::AlreadyRunning(package_name.to_owned()));
            }
        }
        if matches!(children.get(package_name), Some(Slot::Stopping)) {
            return Err(SuperviseError::Stopping(package_name.to_owned()));
        }
        if only_if_due
            && !matches!(
                children.get(package_name),
                Some(Slot::Restarting { .. } | Slot::Starting)
            )
        {
            return Ok(false);
        }

        let mut command = tokio::process::Command::new(&entry.executable);
        command.args(&entry.args);
        command.envs(entry.launch_env());
        if let Some(dir) = &entry.working_dir {
            command.current_dir(dir);
        }
        // The child outlives the parent, as it should. If updating the agent killed the managed
        // programs with it, the delegate would be holding what it manages hostage.
        command.kill_on_drop(false);

        // A program an install has just written may be held busy for a moment.
        let child = crate::spawn_busy::spawn_unbusy(|| command.spawn())
            .await
            .map_err(|source| SuperviseError::Spawn {
                package_name: package_name.to_owned(),
                executable: entry.executable.display().to_string(),
                source,
            })?;
        // Persist the pid before storing the handle: it is what lets a restarted agent find this
        // process in the OS list and tell *running but unresponsive* from *gone*.
        let pid = child.id();
        children.insert(package_name.to_owned(), Slot::Running(Box::new(child)));
        if let Some(pid) = pid {
            self.record_pid(package_name, pid);
            let adj = crate::oom::score_adj(entry.memory_protected);
            if let Err(e) = crate::oom::set_score_adj(Some(pid), adj) {
                tracing::warn!(
                    package = package_name,
                    adj,
                    error = %e,
                    "the program runs without its out-of-memory score"
                );
            }
        }
        Ok(true)
    }

    /// Stops a program; see [`Self::stop_for`].
    ///
    /// # Errors
    ///
    /// As [`Self::stop_for`].
    pub async fn stop(&self, package_name: &str) -> Result<(), SuperviseError> {
        self.stop_for(package_name, SafetyIntent::Stop).await
    }

    /// Stops a program. When its lower axis offers `RequestStop` it is asked to stop cleanly and
    /// given its grace to exit; when it declines, does not answer or outstays the grace, it is
    /// killed (ADR-048). A copy an earlier run of the agent started is ended the same way, and
    /// its process seen gone. One that does not run counts as success; without idempotence a
    /// restart would trip on its first call.
    ///
    /// Safety is kept by the lower-axis veto, not here: `QuerySafety` is asked first, and a
    /// refusal never gets this far.
    ///
    /// # Errors
    ///
    /// When it is not in the ledger ([`SuperviseError::Unknown`]), a copy started by hand did
    /// not stop when asked, or whether one runs cannot be told ([`SuperviseError::NotOurs`]), a
    /// stop is already under way ([`SuperviseError::Stopping`]) or the kill fails
    /// ([`SuperviseError::Kill`]).
    pub async fn stop_for(
        &self,
        package_name: &str,
        intent: SafetyIntent,
    ) -> Result<(), SuperviseError> {
        self.end(package_name, Way::Asked(intent), Slot::Stopped)
            .await
    }

    /// Ends whatever runs of a program and leaves its slot as `after`.
    async fn end(&self, package_name: &str, way: Way, after: Slot) -> Result<(), SuperviseError> {
        let entry = self
            .registry()
            .get(package_name)
            .cloned()
            .ok_or_else(|| SuperviseError::Unknown(package_name.to_owned()))?;
        // The lock is let go while the process winds down, so status queries are not held for
        // the grace; the slot reads `Stopping` meanwhile, which also keeps a start out.
        let (held, known) = {
            let mut children = self.children.lock().await;
            if matches!(children.get(package_name), Some(Slot::Stopping)) {
                return Err(SuperviseError::Stopping(package_name.to_owned()));
            }
            let was = children.insert(package_name.to_owned(), Slot::Stopping);
            let known = was.is_some();
            // One that has ended is no longer what a copy that still answers would be.
            let held = match was {
                Some(Slot::Running(mut child)) => {
                    let alive = matches!(child.try_wait(), Ok(None));
                    alive.then_some(child)
                }
                _ => None,
            };
            (held, known)
        };

        if let Some(mut child) = held {
            let clean = match way {
                Way::Asked(intent) => stop_gracefully(&entry, &mut child, intent).await,
                Way::Forced => false,
            };
            if !clean && let Err(source) = child.kill().await {
                // Not killed means still running. Unless the handle is put back, a failed stop
                // would lose hold of that process for good.
                self.children
                    .lock()
                    .await
                    .insert(package_name.to_owned(), Slot::Running(child));
                return Err(SuperviseError::Kill {
                    package_name: package_name.to_owned(),
                    source,
                });
            }
        } else {
            let ended = match self.unheld(&entry, known, true).await {
                Presence::Unheld { pid, .. } => self.end_unheld(&entry, pid, way).await,
                Presence::Unseen => Err(SuperviseError::NotOurs(package_name.to_owned())),
                Presence::Held | Presence::Gone => Ok(()),
            };
            if let Err(e) = ended {
                // An empty slot: what runs is told by its answer and its process again.
                self.children.lock().await.remove(package_name);
                return Err(e);
            }
        }

        // Not emptied: the next query must not answer *I cannot see it* for something this agent
        // just stopped. What we stopped is not something to recover, so the pid record goes.
        let mut children = self.children.lock().await;
        children.insert(package_name.to_owned(), after);
        self.clear_pid(package_name);
        self.book().clear(package_name);
        Ok(())
    }

    /// Ends a program this agent holds no handle to and sees it gone. Killed only when `pid`
    /// says that an earlier run of the agent started it.
    async fn end_unheld(
        &self,
        entry: &ManagedEntry,
        pid: Option<u32>,
        way: Way,
    ) -> Result<(), SuperviseError> {
        let package_name = &entry.package_name;
        if let Way::Asked(intent) = way {
            let grace = Duration::from_secs(entry.stop_grace_secs().into());
            if ask_to_stop(entry, intent).await && self.gone_within(entry, grace).await {
                tracing::info!(package = %package_name, "agent: stopped cleanly");
                return Ok(());
            }
        }
        let Some(pid) = pid else {
            return Err(SuperviseError::NotOurs(package_name.clone()));
        };
        self.kill_recorded(entry, pid).await;
        if self.gone_within(entry, KILL_BOUND).await {
            return Ok(());
        }
        Err(SuperviseError::Kill {
            package_name: package_name.clone(),
            source: std::io::Error::other("it is still running"),
        })
    }

    /// Waits until nothing of a program that is not held runs any more; false at `bound`.
    async fn gone_within(&self, entry: &ManagedEntry, bound: Duration) -> bool {
        let deadline = tokio::time::Instant::now() + bound;
        while matches!(
            self.unheld(entry, true, false).await,
            Presence::Unheld { .. }
        ) {
            if tokio::time::Instant::now() >= deadline {
                return false;
            }
            tokio::time::sleep(GONE_POLL).await;
        }
        true
    }

    /// Kills the recorded process `pid`, guarded by its name against a pid that passed to
    /// another program.
    async fn kill_recorded(&self, entry: &ManagedEntry, pid: u32) {
        let Some(name) = exe_name(entry) else {
            return;
        };
        // Pokes the OS and blocks, hence `spawn_blocking`.
        let killed = tokio::task::spawn_blocking(move || {
            use probe_system::SystemMonitorPort as _;
            let mut backend = probe_system::SysinfoBackend::new().ok()?;
            backend.kill_matching(pid, &name).ok()
        })
        .await
        .ok()
        .flatten()
        .unwrap_or(false);
        tracing::info!(package = %entry.package_name, pid, killed, "agent: killed by its pid");
    }

    /// Stops and starts again. Until it is started the program reads as one about to be, not as
    /// one that stays down.
    ///
    /// # Errors
    ///
    /// As [`Self::stop`] and [`Self::start`]; [`SuperviseError::StoppedMeanwhile`] when
    /// someone stopped it in between.
    pub async fn restart(&self, package_name: &str) -> Result<(), SuperviseError> {
        self.end(
            package_name,
            Way::Asked(SafetyIntent::Restart),
            Slot::Starting,
        )
        .await?;
        match self.launch(package_name, true).await {
            Ok(true) => Ok(()),
            Ok(false) if self.holds(package_name).await => Ok(()),
            Ok(false) => Err(SuperviseError::StoppedMeanwhile(package_name.to_owned())),
            Err(e) => {
                let mut children = self.children.lock().await;
                if matches!(children.get(package_name), Some(Slot::Starting)) {
                    children.insert(package_name.to_owned(), Slot::Stopped);
                }
                Err(e)
            }
        }
    }

    /// Kills without the safety query and without asking it to stop.
    ///
    /// It stands apart from [`Self::stop`] for an `Unresponsive` target: the process runs but
    /// does not answer `Alive`, so safety cannot be asked. It also ends one that is winding
    /// down and does not come to an end.
    ///
    /// Safety is not kept here: the caller (Solution) narrows the gate with the developer role
    /// and a refusal while bound to an instance. Reaching this function means that gate passed.
    ///
    /// Succeeds when nothing runs (already gone, or the pid now belongs to another process):
    /// the program is not running, so it is recorded `Stopped` and the pid record is cleared.
    ///
    /// # Errors
    ///
    /// When it is not in the ledger ([`SuperviseError::Unknown`]), this agent never started it
    /// ([`SuperviseError::NotOurs`]: a process that is not ours is not killed, not even by
    /// force), or it survives the kill ([`SuperviseError::Kill`]).
    pub async fn force_stop(&self, package_name: &str) -> Result<(), SuperviseError> {
        match self.end(package_name, Way::Forced, Slot::Stopped).await {
            // The stop under way holds the handle and settles the slot once the process is gone.
            Err(SuperviseError::Stopping(_)) => {
                let entry = self.registry().get(package_name).cloned();
                if let Some(entry) = entry
                    && let Recorded::Runs(pid) = self.recorded(&entry).await
                {
                    self.kill_recorded(&entry, pid).await;
                }
                Ok(())
            }
            ended => ended,
        }
    }

    /// State judged only from what this run of the agent did itself.
    ///
    /// Neither the lower axis nor the OS is asked, so a program this run did not start reads as
    /// [`SoftwareState::Unreachable`]; [`Self::presence`] says more.
    pub async fn tracked_state(&self, package_name: &str) -> SoftwareState {
        self.standing(package_name).await.0
    }

    /// [`Self::tracked_state`], and whether this agent is about to start the program again: it
    /// died and is due for it, or a restart is between its stop and its start.
    ///
    /// One reading, so that a restart cannot fall between the two.
    pub async fn standing(&self, package_name: &str) -> (SoftwareState, bool) {
        let mut children = self.children.lock().await;
        match children.get_mut(package_name) {
            Some(Slot::Running(child)) => match child.try_wait() {
                // Still alive.
                Ok(None) => (SoftwareState::Running, false),
                // Dead, and the watch has not come round to it yet.
                Ok(Some(status)) => {
                    let entry = self.registry().get(package_name).cloned();
                    let again = entry.is_some_and(|entry| {
                        Ended::of(status.code(), &entry.respawn_exit_codes)
                            .is_started_again(entry.restart)
                    });
                    (SoftwareState::Stopped, again)
                }
                // Cannot be asked: not running.
                Err(_) => (SoftwareState::Stopped, false),
            },
            // Winding down: it still runs until the stop ends.
            Some(Slot::Stopping) => (SoftwareState::Running, false),
            Some(Slot::CrashLoop { settled }) => (SoftwareState::CrashLoop, !*settled),
            Some(Slot::Restarting { .. } | Slot::Starting) => (SoftwareState::Stopped, true),
            Some(Slot::Stopped) => (SoftwareState::Stopped, false),
            // Never started by us. That does not mean it is not running.
            None => (SoftwareState::Unreachable, false),
        }
    }

    /// Whether this agent holds the program's process and it is alive.
    pub(crate) async fn holds(&self, package_name: &str) -> bool {
        match self.children.lock().await.get_mut(package_name) {
            Some(Slot::Running(child)) => matches!(child.try_wait(), Ok(None)),
            Some(Slot::Stopping) => true,
            _ => false,
        }
    }

    /// Whether a program runs, by the handle this agent holds, its answer on the lower axis and
    /// the process an earlier run of the agent recorded.
    pub async fn presence(&self, package_name: &str) -> Presence {
        self.look(package_name, true).await
    }

    /// [`Self::presence`] for a report made every few seconds: one that answers is not looked
    /// up in the OS process list, and its `pid` is left out.
    pub(crate) async fn presence_at_a_glance(&self, package_name: &str) -> Presence {
        self.look(package_name, false).await
    }

    async fn look(&self, package_name: &str, whole: bool) -> Presence {
        if self.holds(package_name).await {
            return Presence::Held;
        }
        let Some(entry) = self.registry().get(package_name).cloned() else {
            return Presence::Unseen;
        };
        let known = self.children.lock().await.contains_key(package_name);
        self.unheld(&entry, known, whole).await
    }

    /// [`Self::presence`] of a program that is not held. `known` = this run of the agent has
    /// handled it, so with nothing to tell otherwise it does not run. `whole` = the pid of one
    /// that answers matters too.
    async fn unheld(&self, entry: &ManagedEntry, known: bool, whole: bool) -> Presence {
        let answers = answers(entry).await;
        if answers && !whole {
            return Presence::Unheld { pid: None, answers };
        }
        match self.recorded(entry).await {
            Recorded::Runs(pid) => Presence::Unheld {
                pid: Some(pid),
                answers,
            },
            _ if answers => Presence::Unheld { pid: None, answers },
            Recorded::Unknown if !known => Presence::Unseen,
            Recorded::Gone { was: false } if !known && entry.peer_endpoint().is_none() => {
                Presence::Unseen
            }
            _ => Presence::Gone,
        }
    }

    /// Asks the program behind `peer` whether it may be stopped, restarted or replaced now. One
    /// that does not run has nobody to answer and no work to endanger: its silence is no
    /// refusal.
    pub(crate) async fn clearance(
        &self,
        peer: &PeerClient,
        package_name: &str,
        intent: SafetyIntent,
    ) -> SafetyDecision {
        let verdict = peer.query_safety(intent, 0).await;
        if matches!(verdict, PeerVerdict::Unreachable { .. })
            && self.presence(package_name).await == Presence::Gone
        {
            return SafetyDecision::Proceed;
        }
        decide(&[PeerAnswer {
            package_name: package_name.to_owned(),
            verdict,
        }])
    }

    /// Whether the process recorded for the program is still there. One that is not is struck
    /// off, so the process list is not read for it again.
    async fn recorded(&self, entry: &ManagedEntry) -> Recorded {
        let pid = match self.load_pids() {
            Ok(pids) => match pids.get(&entry.package_name) {
                Some(pid) => *pid,
                None => return Recorded::Gone { was: false },
            },
            Err(e) => {
                tracing::warn!(error = %e, "agent: the record of what it started cannot be read");
                return Recorded::Unknown;
            }
        };
        let Some(name) = exe_name(entry) else {
            return Recorded::Unknown;
        };
        // Off the runtime threads, as reading the process list blocks. The pid alone could be
        // another program's by now; the name guards that.
        let runs = tokio::task::spawn_blocking(move || {
            use probe_system::SystemMonitorPort as _;
            probe_system::SysinfoBackend::new()
                .ok()?
                .process_matches(pid, &name)
                .ok()
        })
        .await
        .ok()
        .flatten();
        match runs {
            Some(true) => Recorded::Runs(pid),
            Some(false) => {
                self.strike_pid(&entry.package_name, |recorded| recorded == pid);
                Recorded::Gone { was: true }
            }
            None => Recorded::Unknown,
        }
    }

    /// File path of the running-pid map, which survives agent restarts.
    /// Where this host's agent keeps what must outlive it.
    pub(crate) fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    fn pids_path(&self) -> PathBuf {
        self.data_dir.join("running-pids.json")
    }

    fn load_pids(&self) -> std::io::Result<BTreeMap<String, u32>> {
        match std::fs::read(self.pids_path()) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(std::io::Error::other),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
            Err(e) => Err(e),
        }
    }

    /// Changes the pid map and writes it back. A failure stops nothing: the program runs, and
    /// what is lost is only that a later run of the agent finds one that hangs.
    fn change_pids(&self, change: impl FnOnce(&mut BTreeMap<String, u32>) -> bool) {
        let _held = self
            .pids
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut pids = self.load_pids().unwrap_or_default();
        if !change(&mut pids) {
            return;
        }
        let written = serde_json::to_vec_pretty(&pids)
            .map_err(std::io::Error::other)
            .and_then(|body| crate::files::write_atomic(&self.pids_path(), &body));
        if let Err(e) = written {
            tracing::warn!(error = %e, "agent: the record of what it started was not written");
        }
    }

    /// Records the pid of a started process. The `children` map is in memory and dies with
    /// the agent, but children started with `kill_on_drop(false)` survive, so whether that
    /// process still runs after a restart can only be recovered from the pid on disk.
    fn record_pid(&self, package_name: &str, pid: u32) {
        self.change_pids(|pids| pids.insert(package_name.to_owned(), pid) != Some(pid));
    }

    /// Clears the pid record: a process we stopped is not something to recover.
    fn clear_pid(&self, package_name: &str) {
        self.strike_pid(package_name, |_| true);
    }

    fn strike_pid(&self, package_name: &str, which: impl Fn(u32) -> bool) {
        self.change_pids(|pids| {
            let struck = pids.get(package_name).is_some_and(|pid| which(*pid));
            if struck {
                pids.remove(package_name);
            }
            struck
        });
    }

    /// Pid of `package_name` as this agent last started it, recovered across restarts.
    #[must_use]
    pub fn persisted_pid(&self, package_name: &str) -> Option<u32> {
        self.load_pids().ok()?.get(package_name).copied()
    }
}

/// File name of a program's executable: what guards its recorded pid against reuse.
#[cfg(feature = "serve")]
fn exe_name(entry: &ManagedEntry) -> Option<String> {
    Some(entry.executable.file_name()?.to_str()?.to_owned())
}

#[cfg(feature = "serve")]
fn peer_of(entry: &ManagedEntry) -> Option<PeerClient> {
    PeerClient::connect_lazy(&entry.package_name, &entry.peer_endpoint()?).ok()
}

/// Whether something answers `Alive` where the program's lower axis is.
#[cfg(feature = "serve")]
pub(crate) async fn answers(entry: &ManagedEntry) -> bool {
    match peer_of(entry) {
        Some(peer) => peer.alive().await.is_some(),
        None => false,
    }
}

/// Asks for a clean stop. False when there is no lower axis, or it declined or did not answer.
#[cfg(feature = "serve")]
async fn ask_to_stop(entry: &ManagedEntry, intent: SafetyIntent) -> bool {
    match peer_of(entry) {
        Some(peer) => peer.request_stop(intent, entry.stop_grace_secs()).await,
        None => false,
    }
}

/// Asks for a clean stop and waits out the grace. True when the process exited by itself;
/// false when it was not to be asked ([`ask_to_stop`]) or outstayed the grace.
#[cfg(feature = "serve")]
async fn stop_gracefully(
    entry: &ManagedEntry,
    child: &mut tokio::process::Child,
    intent: SafetyIntent,
) -> bool {
    if !ask_to_stop(entry, intent).await {
        return false;
    }
    let package = &entry.package_name;
    let grace = entry.stop_grace_secs();
    if let Ok(Ok(_)) = tokio::time::timeout(Duration::from_secs(grace.into()), child.wait()).await {
        tracing::info!(%package, "agent: stopped cleanly");
        return true;
    }
    tracing::warn!(%package, grace, "agent: did not exit within its grace — killing");
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, port: u16) -> ManagedEntry {
        ManagedEntry {
            peer_port: port,
            ..ManagedEntry::new(name, "0.1.0", "./x")
        }
    }

    /// A program is told the codes it is started again on, and a program whose
    /// manifest lists none is told nothing, so it knows no agent will (ADR-048 Am.9).
    #[test]
    fn a_program_is_told_the_exit_codes_it_is_started_again_on() {
        let mut robot = entry("probe-robot", 0);
        assert!(!robot.launch_env().contains_key(RESPAWN_EXIT_CODES_ENV));
        robot.respawn_exit_codes = vec![75, 3];
        assert_eq!(
            robot
                .launch_env()
                .get(RESPAWN_EXIT_CODES_ENV)
                .map(String::as_str),
            Some("75,3")
        );
    }

    #[test]
    fn missing_file_is_an_empty_registry_not_a_failure() {
        let dir = std::env::temp_dir().join("probe-agent-registry-absent");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let registry = Registry::load(&dir).unwrap();
        assert!(registry.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn duplicate_names_are_refused() {
        let err = Registry::from_entries(
            vec![entry("order-sim", 1), entry("order-sim", 2)],
            Path::new("x"),
        )
        .unwrap_err();
        assert!(matches!(err, RegistryError::Duplicate { .. }));
    }

    #[test]
    fn zero_port_declares_no_lower_axis() {
        assert_eq!(entry("silent", 0).peer_endpoint(), None);
        assert_eq!(
            entry("talker", 51091).peer_endpoint().as_deref(),
            Some("http://127.0.0.1:51091")
        );
    }

    #[test]
    fn an_explicit_url_wins_over_host_and_port() {
        // The manifest carries only a port, so a site that wants TLS sets it here.
        let mut e = entry("secured", 51091);
        e.peer_url = Some("https://wcs.internal:8443".to_owned());
        assert_eq!(
            e.peer_endpoint().as_deref(),
            Some("https://wcs.internal:8443")
        );
    }

    #[test]
    fn peer_host_defaults_to_this_machine() {
        // A ledger without a host must still read: the agent manages only software on its own
        // host, so that is the default.
        let parsed: Vec<ManagedEntry> = serde_json::from_str(
            r#"[{"package_name":"a","version":"1","executable":"./a","peer_port":9}]"#,
        )
        .unwrap();
        assert_eq!(parsed[0].peer_host, "127.0.0.1");
    }

    /// A started process's pid is persisted, so a new Supervisor on the same data dir (an
    /// agent that restarted) recovers it even though its in-memory `children` map is empty.
    /// That recovered pid lets the agent find the process in the OS list and report
    /// `Unresponsive` (running but silent) instead of `Unreachable` (gone).
    #[cfg(feature = "serve")]
    #[test]
    fn a_launched_pid_survives_a_new_supervisor_on_the_same_data_dir() {
        let dir = std::env::temp_dir().join("probe-agent-pid-persist");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let reg = Registry::from_entries(vec![entry("hung-sw", 0)], &dir).unwrap();
        let sup = Supervisor::new(reg, &dir);
        assert_eq!(sup.persisted_pid("hung-sw"), None);
        sup.record_pid("hung-sw", 4242);
        assert_eq!(sup.persisted_pid("hung-sw"), Some(4242));

        // Agent restart: a fresh Supervisor, empty children map, same data dir.
        let reg2 = Registry::from_entries(vec![entry("hung-sw", 0)], &dir).unwrap();
        let sup2 = Supervisor::new(reg2, &dir);
        assert_eq!(
            sup2.persisted_pid("hung-sw"),
            Some(4242),
            "the pid must survive the agent restart on disk"
        );

        // Stopping clears it — a process we brought down is not one to recover.
        sup2.clear_pid("hung-sw");
        assert_eq!(sup2.persisted_pid("hung-sw"), None);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Force-stop is idempotent bookkeeping even when the OS process is already gone: it marks
    /// the slot `Stopped` and clears the persisted pid, so a later snapshot no longer tries to
    /// recover it as `Unresponsive`. The recovered pid points at one nothing holds, so the real
    /// OS scan finds no match and kills nothing.
    #[cfg(feature = "serve")]
    #[tokio::test]
    async fn force_stop_marks_stopped_and_clears_pid_even_when_process_is_gone() {
        let dir = std::env::temp_dir().join("probe-agent-force-stop-gone");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let reg = Registry::from_entries(vec![entry("hung-sw", 0)], &dir).unwrap();
        let sup = Supervisor::new(reg, &dir);
        // A restarted agent's recovered pid, pointing at a pid nothing holds.
        sup.record_pid("hung-sw", u32::MAX - 1);
        assert_eq!(
            sup.tracked_state("hung-sw").await,
            SoftwareState::Unreachable
        );

        sup.force_stop("hung-sw")
            .await
            .expect("force-stop is idempotent when the process is already gone");

        assert_eq!(
            sup.tracked_state("hung-sw").await,
            SoftwareState::Stopped,
            "force-stop leaves the slot Stopped — a later snapshot won't reclassify it Unresponsive"
        );
        assert_eq!(
            sup.persisted_pid("hung-sw"),
            None,
            "a force-stopped process is not one to recover"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// force-stop refuses what this agent never launched — the same `NotOurs`
    /// guard as graceful stop. Force is not licence to kill a process we have no
    /// pid for; an unknown package is `Unknown`, not `NotOurs`.
    #[cfg(feature = "serve")]
    #[tokio::test]
    async fn force_stop_refuses_what_this_agent_never_launched() {
        let dir = std::env::temp_dir().join("probe-agent-force-stop-not-ours");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let reg = Registry::from_entries(vec![entry("never-ours", 0)], &dir).unwrap();
        let sup = Supervisor::new(reg, &dir);

        let err = sup.force_stop("never-ours").await.unwrap_err();
        assert!(
            matches!(err, SuperviseError::NotOurs(_)),
            "no persisted pid → NotOurs, got {err:?}"
        );
        let err = sup.force_stop("not-in-registry").await.unwrap_err();
        assert!(
            matches!(err, SuperviseError::Unknown(_)),
            "not in the registry → Unknown, got {err:?}"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
