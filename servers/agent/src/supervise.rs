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
//! `Supervisor` knows only the processes it started itself. Anything else is
//! [`SoftwareState::Unreachable`]: *I cannot see it*, not *it is not running*. Writing both
//! into the same cell would treat software a person started by hand as dead and start it
//! again. Only the lower axis can promote something unseen to running (if `Alive` answers,
//! it runs; `crate::control` does that combining).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub use crate::restart::RestartPolicy;

#[cfg(feature = "serve")]
use crate::peers::client::PeerClient;
#[cfg(feature = "serve")]
use crate::peers::safety::SafetyIntent;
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
    /// The agent cannot see it. That does not mean it is not running.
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
    /// This agent did not start it; with no handle, it cannot be stopped.
    #[error(
        "this agent did not start `{0}` — it holds no handle to that process. Start it through \
         the agent, or stop it where it was started."
    )]
    NotOurs(String),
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

/// The hand that starts and stops managed programs on this host.
///
/// It holds on only to what it started itself. It does not take over processes a person
/// started by hand because it was never delegated to stop them: a remote command reaches
/// only as far as what was started remotely.
#[cfg(feature = "serve")]
pub struct Supervisor {
    /// Installs change this ledger, hence the lock.
    registry: std::sync::RwLock<Registry>,
    /// Where the ledger is written back, since installs must survive restarts.
    data_dir: PathBuf,
    children: tokio::sync::Mutex<BTreeMap<String, Slot>>,
    /// Restarts per package within the window.
    restarts: std::sync::Mutex<RestartBook>,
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
    /// Kept dying; left for a person.
    CrashLoop,
    /// Stopped by this agent (or what it started exited on its own).
    Stopped,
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
            *slot = match verdict {
                Verdict::RestartAfter(delay) | Verdict::Respawn(delay) => {
                    Slot::Restarting { at: now + delay }
                }
                Verdict::CrashLoop => Slot::CrashLoop,
                Verdict::Leave => Slot::Stopped,
            };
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
                        children.insert(
                            package_name.clone(),
                            match verdict {
                                Verdict::RestartAfter(delay) | Verdict::Respawn(delay) => {
                                    Slot::Restarting { at: now + delay }
                                }
                                Verdict::CrashLoop => Slot::CrashLoop,
                                Verdict::Leave => Slot::Stopped,
                            },
                        );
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
    /// ([`SuperviseError::AlreadyRunning`]), or the executable fails to start
    /// ([`SuperviseError::Spawn`]).
    pub async fn start(&self, package_name: &str) -> Result<(), SuperviseError> {
        self.book().clear(package_name);
        self.launch(package_name, false).await.map(|_| ())
    }

    /// Starts a program; with `only_if_due`, only while its slot still waits for a restart
    /// (a person may have stopped it meanwhile) — false when it no longer does.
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
        if only_if_due && !matches!(children.get(package_name), Some(Slot::Restarting { .. })) {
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
    /// killed (ADR-048). Already stopped by us counts as success; without idempotence a
    /// restart would trip on its first call.
    ///
    /// Safety is kept by the lower-axis veto, not here: `QuerySafety` is asked first, and a
    /// refusal never gets this far.
    ///
    /// # Errors
    ///
    /// When it is not in the ledger ([`SuperviseError::Unknown`]), this agent never started it
    /// ([`SuperviseError::NotOurs`]), a stop is already under way ([`SuperviseError::Stopping`])
    /// or the kill fails ([`SuperviseError::Kill`]).
    pub async fn stop_for(
        &self,
        package_name: &str,
        intent: SafetyIntent,
    ) -> Result<(), SuperviseError> {
        let entry = self
            .registry()
            .get(package_name)
            .cloned()
            .ok_or_else(|| SuperviseError::Unknown(package_name.to_owned()))?;
        // The lock is let go while the process winds down, so status queries are not held for
        // the grace; the slot reads `Stopping` meanwhile.
        let mut child = {
            let mut children = self.children.lock().await;
            match children.remove(package_name) {
                Some(Slot::Running(child)) => {
                    children.insert(package_name.to_owned(), Slot::Stopping);
                    child
                }
                // Nothing runs: settle it as stopped, and a pending restart is off.
                Some(Slot::Stopped | Slot::Restarting { .. } | Slot::CrashLoop) => {
                    children.insert(package_name.to_owned(), Slot::Stopped);
                    drop(children);
                    self.book().clear(package_name);
                    return Ok(());
                }
                Some(Slot::Stopping) => {
                    children.insert(package_name.to_owned(), Slot::Stopping);
                    return Err(SuperviseError::Stopping(package_name.to_owned()));
                }
                // Never started by us. Not answered as success: a person may have started it by
                // hand, the lower axis reports it `Running` through `Alive`, and a stop that did
                // nothing but answered *done* would leave the operator believing it stopped.
                None => return Err(SuperviseError::NotOurs(package_name.to_owned())),
            }
        };

        let outcome = if stop_gracefully(&entry, &mut child, intent).await {
            Ok(())
        } else {
            child.kill().await
        };

        let mut children = self.children.lock().await;
        match outcome {
            Ok(()) => {
                // Not emptied: the next query must not answer *I cannot see it* for something
                // this agent just stopped. What we stopped is not something to recover, so the
                // pid record goes.
                children.insert(package_name.to_owned(), Slot::Stopped);
                self.clear_pid(package_name);
                Ok(())
            }
            Err(source) => {
                // Not killed means still running. Unless the handle is put back, a failed stop
                // would lose hold of that process for good.
                children.insert(package_name.to_owned(), Slot::Running(child));
                Err(SuperviseError::Kill {
                    package_name: package_name.to_owned(),
                    source,
                })
            }
        }
    }

    /// Stops and starts again.
    ///
    /// # Errors
    ///
    /// As [`Self::stop`] and [`Self::start`].
    pub async fn restart(&self, package_name: &str) -> Result<(), SuperviseError> {
        self.stop_for(package_name, SafetyIntent::Restart).await?;
        self.start(package_name).await
    }

    /// Kills by pid, bypassing both the safety query and the handle.
    ///
    /// Two reasons it stands apart from [`Self::stop`]. The target is `Unresponsive`: the
    /// process runs but does not answer `Alive`, so safety cannot be asked, and an agent
    /// restart has already lost the handle (`children`); all that remains is the pid recorded
    /// on disk. So it goes through the OS process list instead of the handle, passing through
    /// the pid-reuse guard (the name must match, in [`probe_system`]).
    ///
    /// Safety is not kept here: the caller (Solution) narrows the gate with the developer role
    /// and a refusal while bound to an instance. Reaching this function means that gate passed.
    ///
    /// Succeeds even when nothing was killed (already gone, or the pid now belongs to another
    /// process): either way the managed program is not running, so it is recorded `Stopped` and
    /// the pid record is cleared.
    ///
    /// # Errors
    ///
    /// When it is not in the ledger ([`SuperviseError::Unknown`]) or this agent never started it
    /// and has no pid to recover ([`SuperviseError::NotOurs`]).
    pub async fn force_stop(&self, package_name: &str) -> Result<(), SuperviseError> {
        let entry = self
            .registry()
            .get(package_name)
            .cloned()
            .ok_or_else(|| SuperviseError::Unknown(package_name.to_owned()))?;
        // The pid to recover; by definition there is no handle. Without one this agent never
        // started it, answered with the same `NotOurs` as `stop`: a process that is not ours is not
        // killed, not even by force.
        let pid = self
            .persisted_pid(package_name)
            .ok_or_else(|| SuperviseError::NotOurs(package_name.to_owned()))?;
        let name = entry
            .executable
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| SuperviseError::NotOurs(package_name.to_owned()))?
            .to_owned();

        // Pokes the OS and blocks, hence `spawn_blocking`. The name-reuse guard lives inside
        // probe-system.
        let killed = tokio::task::spawn_blocking(move || {
            use probe_system::SystemMonitorPort as _;
            let mut backend = probe_system::SysinfoBackend::new().ok()?;
            backend.kill_matching(pid, &name).ok()
        })
        .await
        .ok()
        .flatten()
        .unwrap_or(false);
        tracing::info!(%package_name, pid, killed, "agent: force-stopped");

        // Killed (true) or already gone (false), the program is not running. Record the slot as
        // `Stopped` and clear the pid: it is no longer something to recover, and the next query
        // must not turn it back into `Unresponsive` or `Unreachable`.
        let mut children = self.children.lock().await;
        children.insert(package_name.to_owned(), Slot::Stopped);
        self.clear_pid(package_name);
        Ok(())
    }

    /// State judged only from what the agent saw itself.
    ///
    /// The lower axis is not asked: asking here would turn one status query into one network
    /// round trip per managed program. Promoting [`SoftwareState::Unreachable`] through `Alive`
    /// is done by the caller ([`crate::control`]).
    pub async fn tracked_state(&self, package_name: &str) -> SoftwareState {
        let mut children = self.children.lock().await;
        match children.get_mut(package_name) {
            Some(Slot::Running(child)) => match child.try_wait() {
                // Still alive.
                Ok(None) => SoftwareState::Running,
                // Exited (Some) or cannot be asked (Err); both mean *not running*.
                _ => SoftwareState::Stopped,
            },
            // Winding down: it still runs until the stop ends.
            Some(Slot::Stopping) => SoftwareState::Running,
            Some(Slot::CrashLoop) => SoftwareState::CrashLoop,
            // We stopped it, or it is dead until its restart comes due.
            Some(Slot::Stopped | Slot::Restarting { .. }) => SoftwareState::Stopped,
            // Never started by us. That does not mean it is not running.
            None => SoftwareState::Unreachable,
        }
    }

    /// Whether the program died and waits to be started again by this agent.
    pub async fn restart_pending(&self, package_name: &str) -> bool {
        matches!(
            self.children.lock().await.get(package_name),
            Some(Slot::Restarting { .. })
        )
    }

    /// The pid this agent recorded for the program, while the OS still runs that process: how
    /// a program is found that this agent holds no handle to.
    pub async fn recorded_process(&self, package_name: &str) -> Option<u32> {
        let entry = self.registry().get(package_name).cloned()?;
        let pid = self.persisted_pid(package_name)?;
        let name = entry.executable.file_name()?.to_str()?.to_owned();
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
        .flatten()
        .unwrap_or(false);
        runs.then_some(pid)
    }

    /// File path of the running-pid map, which survives agent restarts.
    fn pids_path(&self) -> PathBuf {
        self.data_dir.join("running-pids.json")
    }

    fn load_pids(&self) -> BTreeMap<String, u32> {
        std::fs::read(self.pids_path())
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// Writes the pid map back. A failure does not stop anything: the map is a recovery aid,
    /// not a correctness contract. Failing to write means the process shows as `Unreachable`
    /// after a restart, an error on the safe side (better than seeing something that is not
    /// there).
    fn write_pids(&self, pids: &BTreeMap<String, u32>) {
        if let Ok(body) = serde_json::to_vec_pretty(pids) {
            let _ = std::fs::write(self.pids_path(), body);
        }
    }

    /// Records the pid of a started process. The `children` map is in memory and dies with
    /// the agent, but children started with `kill_on_drop(false)` survive, so whether that
    /// process still runs after a restart can only be recovered from the pid on disk.
    fn record_pid(&self, package_name: &str, pid: u32) {
        let mut pids = self.load_pids();
        pids.insert(package_name.to_owned(), pid);
        self.write_pids(&pids);
    }

    /// Clears the pid record: a process we stopped is not something to recover.
    fn clear_pid(&self, package_name: &str) {
        let mut pids = self.load_pids();
        if pids.remove(package_name).is_some() {
            self.write_pids(&pids);
        }
    }

    /// Pid of `package_name` as this agent last started it, recovered across restarts.
    #[must_use]
    pub fn persisted_pid(&self, package_name: &str) -> Option<u32> {
        self.load_pids().get(package_name).copied()
    }
}

/// Asks for a clean stop and waits out the grace. True when the process exited by itself;
/// false when there is no lower axis, it declined or did not answer, or it outstayed the grace.
#[cfg(feature = "serve")]
async fn stop_gracefully(
    entry: &ManagedEntry,
    child: &mut tokio::process::Child,
    intent: SafetyIntent,
) -> bool {
    let Some(endpoint) = entry.peer_endpoint() else {
        return false;
    };
    let Ok(peer) = PeerClient::connect_lazy(&entry.package_name, &endpoint) else {
        return false;
    };
    let grace = entry.stop_grace_secs();
    if !peer.request_stop(intent, grace).await {
        return false;
    }
    let package = &entry.package_name;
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
