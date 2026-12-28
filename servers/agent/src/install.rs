//! The install phase: the one that spends the robot's time. See ADR-048.
//!
//! This is why it is separate from the transfer phase: it stops software and replaces it.
//! So safety comes first, and on failure the agent rolls back on its own (BR-AGT-02).
//!
//! # The order is the safety
//!
//! ```text
//! safety query -> signature re-check -> unpack -> post-install -> safety query -> stop
//!              -> start -> Alive -> pointer move
//!                                   ^ "installed" only from here
//! ```
//!
//! What runs is seen gone before the new version is started, whoever started it, and the
//! answer that counts is that of the process the install started. A copy left running would
//! keep the port and answer in its place.
//!
//! The pointer moving last is the backbone of rollback. A failure before it leaves the old
//! version running, and what to go back to is already on disk ([`crate::manifest`]).
//!
//! # Two owners of safety, and two kinds of silence
//!
//! Installable = (fleet) position, power, work and mode AND (the software itself) errors,
//! backup and logs (ADR-048). The software side is asked through `QuerySafety`, but *nobody
//! to ask* means two different things:
//!
//! | Silence | Meaning | Decision |
//! |---|---|---|
//! | `peer_port = 0` | *the lower axis is not implemented*: a declaration | proceed |
//! | not in the ledger at all (first install) | *not got that far yet*: not reached | only a person's click counts |
//!
//! That is why the command carries a [`SafetyBasis`](probe_proto::agent::SafetyBasis).
//! Safety prepared by the fleet (`FLEET_PREPARED`) holds only when replacing something
//! already running: on a first install the fleet does not know the robot yet.

use std::collections::BTreeMap;
use std::path::Path;

use probe_proto::agent as pb;

use crate::manifest::{CurrentInstall, InstallSite, Manifest, ManifestError, safe_entry_path};
use crate::peers::client::PeerClient;
use crate::peers::safety::{ReasonCode, SafetyDecision, SafetyIntent};
use crate::store::{ReleaseStore, StagedRelease, StoreError};
use crate::supervise::{self, ManagedEntry, Presence, SoftwareState, SuperviseError, Supervisor};
use crate::trust::{self, TrustError, TrustedKeys};

/// Why an install stopped.
#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    /// The command is empty or inconsistent.
    #[error("{0}")]
    Invalid(String),
    /// Nothing staged. Transfer comes first.
    #[error("release {0} is not staged on this host — run Stage first")]
    NotStaged(String),
    /// Safety is not met. A refusal is an answer, not an error.
    #[error("held: {reason}")]
    Held {
        /// Reason, read by the operator as is.
        reason: String,
        /// Seconds until asking again.
        retry_after_secs: u32,
        /// The refusal as a code and values, when the running software gave one.
        code: Option<ReasonCode>,
    },
    /// The manifest cannot be followed.
    #[error(transparent)]
    Manifest(#[from] ManifestError),
    /// The staged release could not be read.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// Signature or hash does not match; it may have changed while on disk.
    #[error(transparent)]
    Trust(#[from] TrustError),
    /// The archive could not be unpacked.
    #[error("unpacking the release: {0}")]
    Unpack(String),
    /// The post-install script failed.
    #[error("post-install script `{script}` {outcome}")]
    PostInstall {
        /// What was run.
        script: String,
        /// How it ended.
        outcome: String,
    },
    /// Could not start.
    #[error(transparent)]
    Supervise(#[from] SuperviseError),
    /// Started but does not answer.
    #[error("{package} started but never answered Alive — the install did not take")]
    NotAlive {
        /// Which package.
        package: String,
    },
    /// Something else answers where the program would.
    #[error(
        "something that is not managed here answers where {package} would ({endpoint}) — stop it \
         first"
    )]
    Occupied {
        /// Which package.
        package: String,
        /// Its lower axis.
        endpoint: String,
    },
    /// A file operation failed.
    #[error("{0}")]
    Io(String),
}

/// Facts after an install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    /// What was installed.
    pub package_name: String,
    /// Which version.
    pub version: String,
    /// What to roll back to. Absent on a first install.
    pub previous_version: Option<String>,
    /// The line that went into the supervisor ledger.
    pub entry: ManagedEntry,
}

/// Who established safety for this install.
///
/// Not the proto enum as is: the decision must sit in the socket-free layer, so that the
/// combination *first install, but the fleet says it prepared* is testable without a
/// network.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SafetyBasis {
    /// Nobody said.
    Unstated,
    /// A person on site.
    HumanAtSite,
    /// The fleet: it sent the robot away and holds back task assignment.
    FleetPrepared,
}

impl From<i32> for SafetyBasis {
    fn from(raw: i32) -> Self {
        match pb::SafetyBasis::try_from(raw) {
            Ok(pb::SafetyBasis::HumanAtSite) => Self::HumanAtSite,
            Ok(pb::SafetyBasis::FleetPrepared) => Self::FleetPrepared,
            _ => Self::Unstated,
        }
    }
}

/// Separates the two kinds of lower-axis silence.
///
/// `known` = whether this package is already in the ledger. If not, this is a first install,
/// and silence then means not reached, not declared.
///
/// # Errors
///
/// [`InstallError::Held`] when the basis is insufficient; a refusal is an answer, not an
/// error.
// The two passing arms are not merged: same answer, different basis (a machine judged it
// versus a person was there), and that difference is why the function exists.
#[allow(clippy::match_same_arms)]
pub fn admit(known: bool, basis: SafetyBasis) -> Result<(), InstallError> {
    match (known, basis) {
        // Replacing something already running: the lower axis can answer and the fleet knows the
        // robot.
        (true, _) => Ok(()),
        // First install. A person standing at the machine is the only basis.
        (false, SafetyBasis::HumanAtSite) => Ok(()),
        (false, SafetyBasis::FleetPrepared) => Err(InstallError::Held {
            reason: "first install on this host: the fleet cannot have prepared safety for a \
                     machine it does not know yet — a person has to click (ADR-046 §3)"
                .to_owned(),
            retry_after_secs: 0,
            code: None,
        }),
        (false, SafetyBasis::Unstated) => Err(InstallError::Held {
            reason: "first install on this host and the command does not say who made the safety \
                     — set safety_basis"
                .to_owned(),
            retry_after_secs: 0,
            code: None,
        }),
    }
}

/// Runs the install phase once.
///
/// Progress flows through `progress`; the result is returned because the caller needs a
/// place to update the ledger.
///
/// # Errors
///
/// Any [`InstallError`]. A failure after the start step rolls back before returning the
/// error.
#[allow(clippy::too_many_arguments)]
pub async fn run(
    store: &ReleaseStore,
    keys: &TrustedKeys,
    supervisor: &Supervisor,
    install_root: &Path,
    peers: &BTreeMap<String, PeerClient>,
    command: &pb::InstallCommand,
    progress: &ProgressSink,
) -> Result<Installed, InstallError> {
    let release_id = command.release_id.trim().to_owned();
    if release_id.is_empty() {
        return Err(InstallError::Invalid("release_id is required".to_owned()));
    }
    let staged = store
        .staged(&release_id)?
        .ok_or_else(|| InstallError::NotStaged(release_id.clone()))?;
    let package = staged.package_name.clone();
    if package.is_empty() {
        return Err(InstallError::Invalid(format!(
            "staged release {release_id} carries no package name"
        )));
    }

    if let Some(installed) = runs_as_asked(supervisor, install_root, command, &staged).await {
        report(
            progress,
            pb::InstallState::InstallCompleted,
            "it runs on these values already",
        )
        .await;
        return Ok(installed);
    }

    // (1) Safety: both owners, ANDed (ADR-048).
    report(
        progress,
        pb::InstallState::InstallSafetyCheck,
        "checking safety",
    )
    .await;
    let known = supervisor.registry().get(&package).is_some();
    admit(known, SafetyBasis::from(command.safety_basis))?;
    if let Some(peer) = peers.get(&package) {
        ask_before_replacing(supervisor, peer, &package).await?;
    }

    // (2) Signature re-check. The agent installs because the signature is valid, not because
    // it trusts the sender (ADR-047). It was checked on receipt, but it may have changed on disk.
    report(
        progress,
        pb::InstallState::InstallVerifying,
        "verifying the artifact",
    )
    .await;
    let artifact = read_artifact(store, &staged).await?;
    trust::expect_hash(&staged.package_hash, &trust::sha256_hex(&artifact))?;
    keys.verify(&artifact, &staged.signature)?;

    // (3) The manifest is inside the release (ADR-048). It is read before unpacking: without
    // this file it is not a Probe release, and reading one entry is enough to decide.
    let manifest = read_manifest(&artifact)?;
    reconcile_with_command(&manifest, &package, command.manifest.as_ref())?;
    let site = InstallSite::new(&manifest.site_dir(install_root, &package)?);
    let previous = site.current()?;
    let values_only = is_for_the_current_version(
        command,
        previous.as_ref(),
        supervisor.registry().get(&package),
        &staged.version,
    );
    if !values_only {
        refuse_current_version(&package, previous.as_ref(), &staged.version)?;
        // (4) Unpack, and (5) the post-install step.
        let version_dir = site.version_dir(&staged.version)?;
        lay_out(&artifact, &version_dir, &manifest, progress).await?;
    }

    // Asked again: steps 2 to 5 can take minutes, and the software may have taken work since.
    if let Some(peer) = peers.get(&package) {
        ask_before_replacing(supervisor, peer, &package).await?;
    }
    // The rollback material is taken now: the ledger's old line is overwritten below.
    let before = Before {
        entry: supervisor.registry().get(&package).cloned(),
        was_up: known && is_up(supervisor, &package).await,
    };
    let values = instance_values(command, before.entry.as_ref());
    let entry = match &before.entry {
        Some(running) if values_only => ManagedEntry {
            env: values,
            ..running.clone()
        },
        _ => crate::manifest::to_entry(&package, &staged.version, &manifest, &values, &site)?,
    };

    // (6) Stop and start, and (7) `Alive`. A failure rolls back.
    let before = swap(supervisor, &entry, before, progress).await?;

    // (8) Pointer move. Only after this line is it *installed*. A version started again on
    // new values stays the one the pointer names, with the one behind it still behind it.
    if !values_only {
        let moved = site.set_current(&CurrentInstall {
            version: staged.version.clone(),
            release_id: release_id.clone(),
            installed_at: chrono::Utc::now().to_rfc3339(),
            previous_version: previous.as_ref().map(|p| p.version.clone()),
        });
        // Not installed, so it may not stay: the caller is told that it failed.
        if let Err(e) = moved {
            roll_back(supervisor, &package, before, progress).await;
            return Err(e.into());
        }
    }
    report(progress, pb::InstallState::InstallCompleted, "installed").await;

    Ok(Installed {
        package_name: package,
        version: staged.version,
        previous_version: previous.and_then(|p| {
            if values_only {
                p.previous_version
            } else {
                Some(p.version)
            }
        }),
        entry,
    })
}

/// Unpacks a new version into its own folder — overwriting would leave nothing to roll back
/// to — and runs the one-shot step the vendor declared.
async fn lay_out(
    artifact: &[u8],
    version_dir: &Path,
    manifest: &Manifest,
    progress: &ProgressSink,
) -> Result<(), InstallError> {
    report(progress, pb::InstallState::InstallExtracting, "unpacking").await;
    unpack(artifact, version_dir)?;
    if let Some(script) = &manifest.post_install_script {
        report(
            progress,
            pb::InstallState::InstallPostScript,
            "post-install",
        )
        .await;
        run_post_install(version_dir, script).await?;
    }
    Ok(())
}

/// The values the program of `command` gets in place of `previous`, the ledger's line.
///
/// Instance values are facts of the host, not of the version: a command that carries none
/// keeps the ones the host already has. Its overrides are laid over either, so what they do
/// not name stays.
fn instance_values(
    command: &pb::InstallCommand,
    previous: Option<&ManagedEntry>,
) -> BTreeMap<String, String> {
    let mut values: BTreeMap<String, String> = match previous {
        Some(previous) if command.instance_config.is_empty() => previous.env.clone(),
        _ => command.instance_config.clone().into_iter().collect(),
    };
    values.extend(command.instance_overrides.clone());
    values
}

/// Whether `command` sets values of the version that is already current: the program is then
/// started again on them, from the files it runs on.
fn is_for_the_current_version(
    command: &pb::InstallCommand,
    current: Option<&CurrentInstall>,
    entry: Option<&ManagedEntry>,
    version: &str,
) -> bool {
    !command.instance_overrides.is_empty()
        && current.is_some_and(|c| c.version == version)
        && entry.is_some_and(|entry| entry.version == version)
}

/// What an install of `staged` would come to when the program already runs and answers as
/// `command` asks: the current version on the values it sets. Nothing is stopped for it, so
/// work in progress does not hold it.
///
/// This is how a caller that never heard how an install ended learns that it did: it asks for
/// the same again. A copy started by hand does not count, as nobody knows its values.
async fn runs_as_asked(
    supervisor: &Supervisor,
    install_root: &Path,
    command: &pb::InstallCommand,
    staged: &StagedRelease,
) -> Option<Installed> {
    let package = &staged.package_name;
    let entry = supervisor.registry().get(package).cloned()?;
    let current = site_of(install_root, package, &entry)
        .ok()?
        .current()
        .ok()??;
    let unchanged = command
        .instance_overrides
        .iter()
        .all(|(name, value)| entry.env.get(name) == Some(value));
    if !unchanged
        || !command.instance_config.is_empty()
        || !is_for_the_current_version(command, Some(&current), Some(&entry), &staged.version)
    {
        return None;
    }
    let up = match supervisor.presence(package).await {
        Presence::Held => entry.peer_endpoint().is_none() || supervise::answers(&entry).await,
        Presence::Unheld {
            pid: Some(_),
            answers,
        } => entry.peer_endpoint().is_none() || answers,
        Presence::Unheld { pid: None, .. } | Presence::Gone | Presence::Unseen => false,
    };
    up.then(|| Installed {
        package_name: package.clone(),
        version: staged.version.clone(),
        previous_version: current.previous_version,
        entry,
    })
}

/// Operator-requested rollback to the previous version.
///
/// It uses the same material as the automatic rollback on a failed install (the old version
/// still on disk plus one ledger line), for a different reason: that one is *what was just
/// installed did not come up*, this one is *it installed, but on site it turned out wrong*.
///
/// The artifact is not read again. The old version's folder is intact and the ledger line
/// has the executable path, so this works without Solution (ADR-048).
///
/// # Errors
///
/// When there is no previous version ([`InstallError::Invalid`]), its folder is gone, or it
/// fails to start.
pub async fn roll_back_to_previous(
    supervisor: &Supervisor,
    install_root: &Path,
    package: &str,
    progress: &ProgressSink,
) -> Result<ManagedEntry, InstallError> {
    report(
        progress,
        pb::InstallState::InstallRollingBack,
        "rolling back",
    )
    .await;

    let current = supervisor
        .registry()
        .get(package)
        .cloned()
        .ok_or_else(|| InstallError::Invalid(format!("`{package}` is not managed here")))?;
    let site = site_of(install_root, package, &current)?;
    // `site_of` proved it is there.
    let version_dir = current.working_dir.clone().unwrap_or_default();

    let pointer = site
        .current()?
        .ok_or_else(|| InstallError::Invalid(format!("`{package}` has no install pointer")))?;
    let previous_version = pointer.previous_version.clone().ok_or_else(|| {
        InstallError::Invalid(format!(
            "`{package}` {} is the first install on this host — there is nothing behind it",
            pointer.version
        ))
    })?;
    let previous_dir = site.version_dir(&previous_version)?;
    if !previous_dir.exists() {
        return Err(InstallError::Invalid(format!(
            "version {previous_version} is gone from disk at {} — reinstall it instead",
            previous_dir.display()
        )));
    }

    // The old line comes back with only the paths changed. Arguments, environment and the
    // lower-axis port stay: instance values (`instance_config`) are facts of the host, not of
    // the version.
    let relative = current
        .executable
        .strip_prefix(&version_dir)
        .map_err(|_| {
            InstallError::Invalid(format!(
                "`{package}` executable is not inside its version directory"
            ))
        })?
        .to_path_buf();
    let restored = ManagedEntry {
        version: previous_version.clone(),
        executable: previous_dir.join(relative),
        working_dir: Some(previous_dir),
        ..current
    };

    let before = Before {
        entry: supervisor.registry().get(package).cloned(),
        was_up: is_up(supervisor, package).await,
    };
    put_down(supervisor, package).await?;
    if let Err(e) = supervisor.register(restored.clone()) {
        roll_back(supervisor, package, before, progress).await;
        return Err(InstallError::Io(e.to_string()));
    }
    supervisor.start_stopped(package).await?;

    // The pointer remembers only one step back. What preceded the restored version is unknown,
    // so `previous_version` is cleared: recording the version just left would make the next
    // rollback ping-pong forward.
    site.set_current(&CurrentInstall {
        version: previous_version,
        release_id: String::new(),
        installed_at: chrono::Utc::now().to_rfc3339(),
        previous_version: None,
    })?;
    report(progress, pb::InstallState::InstallCompleted, "rolled back").await;
    Ok(restored)
}

/// The install site `current` lives in, traced back from its working directory.
fn site_of(
    install_root: &Path,
    package: &str,
    current: &ManagedEntry,
) -> Result<InstallSite, InstallError> {
    // Traced back from the layout: `<site>/versions/<version>` is the working directory.
    let version_dir = current.working_dir.clone().ok_or_else(|| {
        InstallError::Invalid(format!(
            "`{package}` has no working directory — it was not installed by this agent"
        ))
    })?;
    let site_root = version_dir
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| InstallError::Invalid(format!("`{package}` is not in an install site")))?;
    if !site_root.starts_with(install_root) {
        // The ledger path points outside this host's install root. A hand-written
        // `managed.json` can do that, and that place is not ours to handle.
        return Err(InstallError::Invalid(format!(
            "`{package}` lives outside this host's install root — rollback is for what the agent installed"
        )));
    }
    Ok(InstallSite::new(site_root))
}

/// Asks the running software whether it may be replaced now; a hold ends the install.
async fn ask_before_replacing(
    supervisor: &Supervisor,
    peer: &PeerClient,
    package: &str,
) -> Result<(), InstallError> {
    match supervisor
        .clearance(peer, package, SafetyIntent::Update)
        .await
    {
        SafetyDecision::Hold {
            reason,
            retry_after_secs,
            code,
        } => Err(InstallError::Held {
            reason,
            retry_after_secs,
            code,
        }),
        SafetyDecision::Proceed => Ok(()),
    }
}

/// Whether a crash loop of `current` may go back a version on its own: the install pointer
/// names the running version, there is one to go back to, and the running version was
/// installed within [`crate::restart::ROLLBACK_RECENT`]. A version that ran long before it
/// began to die is not blamed on its install.
///
/// A pointer naming another version means an install is still under way: its own failure
/// path restores the version before it, and a rollback from the old pointer would race it and
/// land one version further back.
#[must_use]
pub fn may_roll_back_on_its_own(
    install_root: &Path,
    package: &str,
    current: &ManagedEntry,
) -> bool {
    let Ok(site) = site_of(install_root, package, current) else {
        return false;
    };
    let Ok(Some(pointer)) = site.current() else {
        return false;
    };
    let recent = chrono::DateTime::parse_from_rfc3339(&pointer.installed_at).is_ok_and(|at| {
        (chrono::Utc::now() - at.with_timezone(&chrono::Utc))
            .to_std()
            .is_ok_and(|age| age <= crate::restart::ROLLBACK_RECENT)
    });
    pointer.version == current.version && pointer.previous_version.is_some() && recent
}

/// The restart option, the install's ledger id and the start options are Solution's, not the
/// release's: a new version keeps them.
fn keep_operator_options(entry: &mut ManagedEntry, previous: Option<&ManagedEntry>) {
    if let Some(previous) = previous {
        entry.restart = previous.restart;
        entry.sw_instance_id.clone_from(&previous.sw_instance_id);
        entry.autostart = previous.autostart;
    }
}

/// Where progress reports flow.
pub type ProgressSink = tokio::sync::mpsc::Sender<Result<pb::InstallProgress, tonic::Status>>;

async fn report(progress: &ProgressSink, state: pb::InstallState, message: &str) {
    // The install goes on even if nobody is watching: it was delegated, and stopping halfway
    // (half-installed software) is the worst state.
    let _ = progress
        .send(Ok(pb::InstallProgress {
            envelope: None,
            state: state as i32,
            message: message.to_owned(),
            ..Default::default()
        }))
        .await;
}

/// Sends a failure as the last frame of the stream. Ending with a `Status` would lose how
/// far the install got. A safety hold also carries its retry hint and, when the software gave
/// one, its code and values.
pub async fn report_failure(progress: &ProgressSink, error: &InstallError) {
    let _ = progress.send(Ok(failure_frame(error))).await;
}

fn failure_frame(error: &InstallError) -> pb::InstallProgress {
    let mut frame = pb::InstallProgress {
        envelope: None,
        state: pb::InstallState::InstallFailed as i32,
        message: error.to_string(),
        ..Default::default()
    };
    if let InstallError::Held {
        retry_after_secs,
        code,
        ..
    } = error
    {
        frame.retry_after_secs = *retry_after_secs;
        if let Some(code) = code {
            frame.reason_code.clone_from(&code.code);
            frame.reason_params = code.params.clone().into_iter().collect();
        }
    }
    frame
}

async fn read_artifact(
    store: &ReleaseStore,
    staged: &StagedRelease,
) -> Result<Vec<u8>, InstallError> {
    let path = store
        .release_dir(&staged.release_id)?
        .join(crate::store::ARTIFACT_FILE);
    tokio::fs::read(&path)
        .await
        .map_err(|e| InstallError::Io(format!("{}: {e}", path.display())))
}

/// Reads only `probe-manifest.json` at the archive root.
fn read_manifest(artifact: &[u8]) -> Result<Manifest, InstallError> {
    use std::io::Read as _;

    let cursor = std::io::Cursor::new(artifact);
    let mut archive =
        zip::ZipArchive::new(cursor).map_err(|e| InstallError::Unpack(e.to_string()))?;
    let file = archive
        .by_name(crate::manifest::MANIFEST_FILE)
        .map_err(|_| ManifestError::NoManifest(crate::manifest::MANIFEST_FILE))?;
    let mut raw = Vec::new();
    file.take(MAX_MANIFEST_BYTES + 1)
        .read_to_end(&mut raw)
        .map_err(|e| InstallError::Unpack(e.to_string()))?;
    if raw.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(InstallError::Unpack(format!(
            "{} inflates past {MAX_MANIFEST_BYTES} bytes",
            crate::manifest::MANIFEST_FILE
        )));
    }
    Ok(Manifest::parse(&raw)?)
}

/// Most bytes the manifest may inflate to; a real one is a few kilobytes.
const MAX_MANIFEST_BYTES: u64 = 1 << 20;

/// Most bytes a release may unpack to, all entries together.
///
/// The archive itself is bounded by Solution's upload limit, but an entry's inflated size is
/// whatever the archive claims, so a damaged or hostile one could fill the host's disk. Each
/// entry is streamed to its file, never held whole in memory.
const MAX_UNPACKED_BYTES: u64 = 4 << 30;

/// Refuses when the artifact and the command disagree, the same rule as the hash
/// comparison when staging.
///
/// A command may carry a manifest, but the authoritative one is inside the signature. If
/// overriding were allowed, a single authenticated caller could run any executable on this
/// host, and the signature would protect nothing.
fn reconcile_with_command(
    manifest: &Manifest,
    ledger_name: &str,
    from_command: Option<&pb::InstallManifest>,
) -> Result<(), InstallError> {
    if !manifest.package_name.is_empty() && manifest.package_name != ledger_name {
        return Err(ManifestError::Disagreement {
            field: "package_name",
            in_release: manifest.package_name.clone(),
            in_command: ledger_name.to_owned(),
        }
        .into());
    }
    let Some(command) = from_command else {
        return Ok(());
    };
    let check = |field: &'static str, in_release: String, in_command: &str| {
        let in_command = in_command.trim();
        if in_command.is_empty() || in_command == in_release {
            Ok(())
        } else {
            Err(ManifestError::Disagreement {
                field,
                in_release,
                in_command: in_command.to_owned(),
            })
        }
    };
    check(
        "executable",
        manifest.executable.to_string_lossy().into_owned(),
        &command.executable,
    )?;
    check(
        "post_install_script",
        manifest
            .post_install_script
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default(),
        &command.post_install_script,
    )?;
    if command.peer_port != 0 && command.peer_port != u32::from(manifest.peer_port) {
        return Err(ManifestError::Disagreement {
            field: "peer_port",
            in_release: manifest.peer_port.to_string(),
            in_command: command.peer_port.to_string(),
        }
        .into());
    }
    Ok(())
}

/// Refuses to install the version that is already current.
///
/// Unpacking clears the version folder, so the same version would wipe the running copy and
/// leave nothing to roll back to. The pointer moves only after `Alive`, so a version that
/// failed to start is not current and can be installed again. A command for the current
/// version is carried out only when it sets values ([`is_for_the_current_version`]).
fn refuse_current_version(
    package: &str,
    current: Option<&CurrentInstall>,
    version: &str,
) -> Result<(), InstallError> {
    match current {
        Some(c) if c.version == version => Err(InstallError::Invalid(format!(
            "{package} {version} is already the current version — install a different version or roll back"
        ))),
        _ => Ok(()),
    }
}

/// Unpacks the archive. Every entry is checked to stay inside the install folder.
fn unpack(artifact: &[u8], version_dir: &Path) -> Result<(), InstallError> {
    unpack_within(artifact, version_dir, MAX_UNPACKED_BYTES)
}

/// [`unpack`] with the most bytes the release may inflate to.
fn unpack_within(artifact: &[u8], version_dir: &Path, limit: u64) -> Result<(), InstallError> {
    use std::io::Read as _;

    // The same version can be installed again (say, after an install failed to start).
    // The folder is cleared first so leftover files do not mix with the new ones.
    if version_dir.exists() {
        std::fs::remove_dir_all(version_dir)
            .map_err(|e| InstallError::Io(format!("{}: {e}", version_dir.display())))?;
    }
    let cursor = std::io::Cursor::new(artifact);
    let mut archive =
        zip::ZipArchive::new(cursor).map_err(|e| InstallError::Unpack(e.to_string()))?;

    let mut left = limit;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| InstallError::Unpack(e.to_string()))?;
        let name = entry
            .name()
            .map_err(|e| InstallError::Unpack(e.to_string()))?
            .into_owned();
        if name.ends_with('/') || name.ends_with('\\') {
            continue; // Directory entries are created along with their files.
        }
        let relative = safe_entry_path(&name)?;
        let target = version_dir.join(relative);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| InstallError::Io(format!("{}: {e}", parent.display())))?;
        }
        let mut file = std::fs::File::create(&target)
            .map_err(|e| InstallError::Io(format!("{}: {e}", target.display())))?;
        let written = std::io::copy(&mut (&mut entry).take(left + 1), &mut file)
            .map_err(|e| InstallError::Unpack(format!("{name}: {e}")))?;
        if written > left {
            return Err(InstallError::Unpack(format!(
                "the release inflates past {limit} bytes (at {name})"
            )));
        }
        left -= written;
        drop(file);
        set_executable_bit(&target, entry.unix_mode());
    }
    Ok(())
}

/// Sets the Unix execute permission.
///
/// Zip carries permission bits only optionally, and archives made on Windows have none. When
/// missing, the agent sets them: without the execute bit on a Linux host, the install
/// succeeds and only the start fails.
///
/// Only the read, write and execute bits are taken from the archive: a release never
/// installs a setuid, setgid or sticky file.
#[cfg(unix)]
fn set_executable_bit(path: &Path, mode: Option<u32>) {
    use std::os::unix::fs::PermissionsExt as _;
    // Best effort: failing the start with a clear reason beats failing the install here.
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(unpacked_mode(mode)));
}

/// The permission bits an unpacked file gets from the mode its archive entry carries.
#[cfg(any(unix, test))]
fn unpacked_mode(mode: Option<u32>) -> u32 {
    (mode.unwrap_or(0o755) & 0o777) | 0o755
}

#[cfg(not(unix))]
fn set_executable_bit(_path: &Path, _mode: Option<u32>) {}

async fn run_post_install(version_dir: &Path, script: &Path) -> Result<(), InstallError> {
    let relative = safe_entry_path(&script.to_string_lossy())?;
    let target = version_dir.join(relative);
    let display = target.display().to_string();

    let status = tokio::process::Command::new(&target)
        .current_dir(version_dir)
        .status()
        .await
        .map_err(|e| InstallError::PostInstall {
            script: display.clone(),
            outcome: format!("could not run: {e}"),
        })?;
    if status.success() {
        Ok(())
    } else {
        Err(InstallError::PostInstall {
            script: display,
            outcome: format!("exited with {status}"),
        })
    }
}

/// Ends whatever runs of the program before another takes its place, whoever started it.
///
/// # Errors
///
/// When it runs on: it was started by hand and does not stop when asked, or cannot be killed.
async fn put_down(supervisor: &Supervisor, package: &str) -> Result<(), InstallError> {
    match supervisor.stop_for(package, SafetyIntent::Update).await {
        // Nothing to ask and no record: whether a copy runs will not be told by waiting either.
        Err(SuperviseError::NotOurs(_))
            if supervisor.presence(package).await == Presence::Unseen =>
        {
            tracing::warn!(
                %package,
                "install: whether a copy started by hand runs cannot be told — going on"
            );
            Ok(())
        }
        ended => ended.map_err(Into::into),
    }
}

/// Stops what runs, starts `entry` in its place and waits for its answer. When it does not
/// come up the agent goes back to what `before` says it found.
async fn swap(
    supervisor: &Supervisor,
    entry: &ManagedEntry,
    before: Before,
    progress: &ProgressSink,
) -> Result<Before, InstallError> {
    let package = &entry.package_name;
    report(progress, pb::InstallState::InstallStarting, "starting").await;
    // What cannot be stopped goes on as it was, and nothing has changed yet: no rollback.
    if before.entry.is_some() {
        put_down(supervisor, package).await?;
    }
    let failed = if let Err(e) = bring_up(supervisor, entry.clone()).await {
        e
    } else {
        // The install counts only once the software talks to the agent (ADR-048).
        report(
            progress,
            pb::InstallState::InstallHealthCheck,
            "waiting for Alive",
        )
        .await;
        if confirm_alive(supervisor, entry).await {
            return Ok(before);
        }
        InstallError::NotAlive {
            package: package.clone(),
        }
    };
    roll_back(supervisor, package, before, progress).await;
    Err(failed)
}

/// Swaps in the new line and starts it, where nothing answers yet.
async fn bring_up(supervisor: &Supervisor, mut entry: ManagedEntry) -> Result<(), InstallError> {
    let package = entry.package_name.clone();
    if let Some(endpoint) = entry.peer_endpoint()
        && supervise::answers(&entry).await
    {
        return Err(InstallError::Occupied { package, endpoint });
    }
    keep_operator_options(&mut entry, supervisor.registry().get(&package));
    supervisor
        .register(entry)
        .map_err(|e| InstallError::Io(e.to_string()))?;
    supervisor.start_stopped(&package).await?;
    Ok(())
}

/// What an install finds and goes back to when it fails.
struct Before {
    /// The ledger's line; `None` on a first install.
    entry: Option<ManagedEntry>,
    /// Whether the program ran, or was about to be started again.
    was_up: bool,
}

/// Whether the program runs as an install finds it, or is about to be started again by this
/// agent.
async fn is_up(supervisor: &Supervisor, package: &str) -> bool {
    matches!(
        supervisor.presence(package).await,
        Presence::Held | Presence::Unheld { .. }
    ) || supervisor.standing(package).await.1
}

/// Whether the process this install started runs and answers `Alive`. Software that declared
/// no lower axis is taken as alive when it is still there after [`ALIVE_INTERVAL`].
async fn confirm_alive(supervisor: &Supervisor, entry: &ManagedEntry) -> bool {
    let package = &entry.package_name;
    let peer = match entry.peer_endpoint() {
        None => None,
        Some(endpoint) => match PeerClient::connect_lazy(package, &endpoint) {
            Ok(peer) => Some(peer),
            Err(_) => return false,
        },
    };
    // A freshly started process needs time to open its socket. Declaring it dead after one
    // question would roll back a good install on a slow host.
    for attempt in 0..ALIVE_ATTEMPTS {
        let answered = match &peer {
            Some(peer) => peer.alive().await.is_some(),
            None => attempt > 0,
        };
        // Asked after the answer: one that ended meanwhile did not give it.
        if answered && supervisor.holds(package).await {
            return true;
        }
        if matches!(
            supervisor.standing(package).await,
            (SoftwareState::Stopped | SoftwareState::CrashLoop, false)
        ) {
            return false;
        }
        tokio::time::sleep(ALIVE_INTERVAL).await;
        tracing::debug!(package = %entry.package_name, attempt, "install: still waiting for Alive");
    }
    false
}

/// How many times to ask `Alive`.
const ALIVE_ATTEMPTS: u32 = 10;

/// Interval between asks. About 10 seconds in total when connections are refused quickly
/// (each ask can also wait out the call timeout): enough for a fresh server to open its
/// socket, short enough not to hold on to a dead install.
const ALIVE_INTERVAL: std::time::Duration = std::time::Duration::from_secs(1);

/// Rolls back on its own, without asking upward (BR-AGT-02).
///
/// The material is the ledger's old line. It already carries the executable path, arguments
/// and environment, so the manifest need not be read again, and rollback works even when
/// Solution is unreachable (ADR-048: finish what was delegated even when cut off).
///
/// With nothing to go back to (a first install), the state before the install is *nothing*:
/// the line just added is withdrawn from the ledger. Left in place, the agent would believe
/// something that never came up is managed and report it every tick.
///
/// The pointer is not touched. It still names the old version, and moving it is the last
/// step of an install, which was never reached.
///
/// A program that did not run before the install (`was_up`) is left stopped: someone stopped
/// it for a reason. One fleet of a redundant pair may be down so that the other can run on
/// new settings, and started again on its old ones it would drive the robots beside it.
async fn roll_back(
    supervisor: &Supervisor,
    package: &str,
    before: Before,
    progress: &ProgressSink,
) {
    report(
        progress,
        pb::InstallState::InstallRollingBack,
        "rolling back",
    )
    .await;
    // The new version may be running; it just did not answer. Unless it is stopped, the old
    // version fights it for the same port.
    if let Err(e) = supervisor.stop(package).await {
        tracing::warn!(%package, error = %e, "install: could not stop the failed version");
    }

    let Some(previous) = before.entry else {
        if let Err(e) = supervisor.unregister(package) {
            tracing::error!(%package, error = %e, "install: could not withdraw the failed entry");
        }
        tracing::warn!(%package, "install: nothing to roll back to — the entry was withdrawn");
        return;
    };

    let version = previous.version.clone();
    // The ledger holds the line again whether or not the file does, and the file most likely
    // never lost it: what could not be written now could not be written before either. So the
    // program is started all the same.
    if let Err(e) = supervisor.register(previous) {
        tracing::error!(%package, error = %e, "install: could not write the previous entry back");
    }
    if !before.was_up {
        tracing::warn!(%package, %version, "install: rolled back, and left stopped as it was found");
        return;
    }
    match supervisor.start_stopped(package).await {
        Ok(()) => tracing::warn!(%package, %version, "install: rolled back"),
        // Never pretend it went fine: the operator must learn this host needs hands, and the
        // ledger will soon show `Stopped`.
        Err(e) => {
            tracing::error!(%package, %version, error = %e, "install: rollback could not start the previous version");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// A zip of `(name, bytes)` entries, deflated so zeros shrink as a bomb's would.
    fn zipped(entries: &[(&str, &[u8])]) -> Vec<u8> {
        use std::io::Write as _;
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, bytes) in entries {
            writer.start_file(*name, options).unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    /// The bound holds across entries, and an archive within it unpacks whole.
    #[test]
    fn a_release_that_inflates_past_the_bound_is_refused() {
        let dir = std::env::temp_dir().join(format!("probe-unpack-{}", uuid::Uuid::new_v4()));
        let zeros = vec![0_u8; 3000];
        let bomb = zipped(&[("a.bin", &zeros), ("b.bin", &zeros)]);
        assert!(bomb.len() < 1000, "zeros deflate small: {}", bomb.len());

        let refused = unpack_within(&bomb, &dir, 5000).expect_err("6000 bytes past 5000");
        assert!(refused.to_string().contains("b.bin"), "{refused}");

        unpack_within(&bomb, &dir, 6000).expect("6000 bytes within 6000");
        assert_eq!(std::fs::read(dir.join("b.bin")).unwrap().len(), 3000);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An entry's special bits are dropped, and every unpacked file can be run.
    #[test]
    fn an_unpacked_file_never_gets_setuid_setgid_or_sticky() {
        assert_eq!(unpacked_mode(Some(0o104_755)), 0o755, "setuid");
        assert_eq!(unpacked_mode(Some(0o102_755)), 0o755, "setgid");
        assert_eq!(unpacked_mode(Some(0o101_777)), 0o777, "sticky");
        assert_eq!(unpacked_mode(Some(0o100_644)), 0o755);
        assert_eq!(unpacked_mode(None), 0o755);
    }

    /// A hold the software gave a code for reaches the stream with it and its retry hint.
    #[test]
    fn a_coded_hold_carries_its_code_in_the_failure_frame() {
        let frame = failure_frame(&InstallError::Held {
            reason: "2 mission(s) under way".to_owned(),
            retry_after_secs: 30,
            code: Some(ReasonCode {
                code: "fleet_busy".to_owned(),
                params: [("missions".to_owned(), "2".to_owned())].into(),
            }),
        });
        assert_eq!(frame.state, pb::InstallState::InstallFailed as i32);
        assert!(
            frame.message.contains("2 mission(s) under way"),
            "{}",
            frame.message
        );
        assert_eq!(frame.reason_code, "fleet_busy");
        assert_eq!(
            frame.reason_params.get("missions").map(String::as_str),
            Some("2")
        );
        assert_eq!(frame.retry_after_secs, 30);

        let plain = failure_frame(&InstallError::Unpack("bad zip".to_owned()));
        assert!(plain.reason_code.is_empty() && plain.retry_after_secs == 0);
    }

    /// Where a declared absence and not-reached part ways.
    #[test]
    fn the_first_install_admits_only_a_person() {
        assert!(admit(false, SafetyBasis::HumanAtSite).is_ok());
        assert!(matches!(
            admit(false, SafetyBasis::FleetPrepared),
            Err(InstallError::Held { .. })
        ));
        assert!(matches!(
            admit(false, SafetyBasis::Unstated),
            Err(InstallError::Held { .. })
        ));
    }

    /// Replacing something already running accepts either basis: the fleet prepared the robot,
    /// or a person stands by it (a canary, ADR-048).
    #[test]
    fn an_update_admits_either_basis() {
        for basis in [
            SafetyBasis::HumanAtSite,
            SafetyBasis::FleetPrepared,
            SafetyBasis::Unstated,
        ] {
            assert!(admit(true, basis).is_ok(), "{basis:?} on a known package");
        }
    }

    #[test]
    fn the_proto_enum_maps_and_unknown_values_are_unstated() {
        assert_eq!(
            SafetyBasis::from(pb::SafetyBasis::HumanAtSite as i32),
            SafetyBasis::HumanAtSite
        );
        assert_eq!(
            SafetyBasis::from(pb::SafetyBasis::FleetPrepared as i32),
            SafetyBasis::FleetPrepared
        );
        assert_eq!(SafetyBasis::from(9999), SafetyBasis::Unstated);
    }

    fn manifest() -> Manifest {
        Manifest {
            schema_version: crate::manifest::SCHEMA_VERSION,
            package_name: "probe-robot".to_owned(),
            install_dir: PathBuf::new(),
            post_install_script: None,
            executable: PathBuf::from("bin/app"),
            args: Vec::new(),
            peer_port: 51091,
            stop_grace_secs: None,
            respawn_exit_codes: Vec::new(),
            memory_protected: false,
        }
    }

    fn command_manifest(executable: &str, peer_port: u32) -> pb::InstallManifest {
        pb::InstallManifest {
            install_dir: String::new(),
            post_install_script: String::new(),
            executable: executable.to_owned(),
            args: Vec::new(),
            peer_port,
        }
    }

    #[test]
    fn a_command_that_says_nothing_defers_to_the_release() {
        assert!(reconcile_with_command(&manifest(), "probe-robot", None).is_ok());
        assert!(
            reconcile_with_command(&manifest(), "probe-robot", Some(&command_manifest("", 0)))
                .is_ok()
        );
    }

    /// The authoritative manifest is inside the signature. A command naming another
    /// executable is refused: if overriding were allowed, one authenticated caller could run any
    /// file on this host, and the signature would protect nothing.
    #[test]
    fn a_command_cannot_swap_the_executable() {
        let err = reconcile_with_command(
            &manifest(),
            "probe-robot",
            Some(&command_manifest("bin/something-else", 0)),
        )
        .expect_err("must refuse");
        assert!(
            matches!(err, InstallError::Manifest(ManifestError::Disagreement { field, .. }) if field == "executable"),
            "{err}"
        );
    }

    #[test]
    fn a_release_that_calls_itself_something_else_is_refused() {
        let err = reconcile_with_command(&manifest(), "probe-fleet", None).expect_err("refuse");
        assert!(
            matches!(err, InstallError::Manifest(ManifestError::Disagreement { field, .. }) if field == "package_name"),
            "{err}"
        );
    }

    /// A site under a fresh install root with the pointer set as given, and the ledger line
    /// that lives in it.
    fn installed(
        installed_at: chrono::DateTime<chrono::Utc>,
        previous: Option<&str>,
    ) -> (PathBuf, ManagedEntry) {
        let root =
            std::env::temp_dir().join(format!("probe-agent-rollback-{}", uuid::Uuid::new_v4()));
        let site = InstallSite::new(&root.join("fleet"));
        let version_dir = site.version_dir("2.0.0").unwrap();
        std::fs::create_dir_all(&version_dir).unwrap();
        site.set_current(&CurrentInstall {
            version: "2.0.0".to_owned(),
            release_id: String::new(),
            installed_at: installed_at.to_rfc3339(),
            previous_version: previous.map(str::to_owned),
        })
        .unwrap();
        let entry = ManagedEntry {
            working_dir: Some(version_dir.clone()),
            restart: crate::supervise::RestartPolicy::OnFailureRollback,
            ..ManagedEntry::new("fleet", "2.0.0", version_dir.join("fleet-serve"))
        };
        (root, entry)
    }

    #[test]
    fn a_new_version_keeps_what_solution_sent() {
        let (_, mut previous) = installed(chrono::Utc::now(), None);
        previous.restart = crate::supervise::RestartPolicy::Off;
        previous.sw_instance_id = Some("3fc175f8".to_owned());
        previous.autostart = crate::autostart::AutostartOptions {
            enabled: true,
            start_delay_secs: 5,
            start_order: 10,
            after_agent_restart: true,
            ask_first: true,
        };
        let (_, mut entry) = installed(chrono::Utc::now(), None);
        keep_operator_options(&mut entry, Some(&previous));
        assert_eq!(entry.restart, crate::supervise::RestartPolicy::Off);
        assert_eq!(entry.sw_instance_id.as_deref(), Some("3fc175f8"));
        assert_eq!(entry.autostart, previous.autostart);
    }

    #[test]
    fn a_crash_loop_right_after_an_install_may_go_back() {
        let (root, entry) = installed(chrono::Utc::now(), Some("1.9.0"));
        assert!(may_roll_back_on_its_own(&root, "fleet", &entry));
    }

    #[test]
    fn a_version_that_ran_long_before_it_died_is_not_blamed_on_its_install() {
        let (root, entry) = installed(
            chrono::Utc::now() - chrono::Duration::hours(2),
            Some("1.9.0"),
        );
        assert!(!may_roll_back_on_its_own(&root, "fleet", &entry));
    }

    #[test]
    fn nothing_behind_it_means_no_rollback() {
        let (root, entry) = installed(chrono::Utc::now(), None);
        assert!(!may_roll_back_on_its_own(&root, "fleet", &entry));
    }

    /// Mid-install the ledger already names the new version while the pointer still names the
    /// one before it; going back from that pointer would land two versions back.
    #[test]
    fn a_version_the_pointer_does_not_name_yet_is_left_to_its_install() {
        let (root, mut entry) = installed(chrono::Utc::now(), Some("1.9.0"));
        entry.version = "2.1.0".to_owned();
        assert!(!may_roll_back_on_its_own(&root, "fleet", &entry));
    }
}
