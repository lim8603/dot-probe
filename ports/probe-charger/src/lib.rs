//! Charge-station port: [`ChargerPort`] and [`WirelessChargerPort`].
//!
//! The Fleet server talks to charge stations as *facility* infrastructure, not
//! robot devices: it reads a station's [`ChargerReadout`] and declares a desired
//! [`ChargeCommand`]. The command surface is **state-based and idempotent**: the
//! Fleet re-asserts the desired state each tick and the driver drives the station
//! toward it. This follows the `ContactorPort` design (ISO 13849: a missed edge
//! must never strand the station in the wrong state) and keeps the synchronous
//! fleet decision core free of async plumbing; a charger is reconciled like a
//! robot snapshot, not wrapped in a per-station actor.
//!
//! Scope: the trait surface, the state contract and an in-memory [`StubCharger`].
//! Hardware drivers (e.g. `FINETECH` TCP, `In2Power` wireless) do not exist yet; the
//! Fleet server registers a [`StubCharger`] per charger equipment.

use std::sync::Mutex;

use thiserror::Error;

/// Identifier for a charge station (vendor- or layout-assigned).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ChargerId(pub String);

impl ChargerId {
    /// Borrow the id string.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for ChargerId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl From<&str> for ChargerId {
    fn from(s: &str) -> Self {
        Self(s.to_owned())
    }
}

impl From<String> for ChargerId {
    fn from(s: String) -> Self {
        Self(s)
    }
}

/// Observed lifecycle state of a charge station.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ChargerStatus {
    /// Idle and free to accept a robot.
    Available,
    /// Held for an inbound robot (the fleet reserved it); not yet delivering.
    Reserved,
    /// Delivering power to a docked robot.
    Charging,
    /// Hardware fault — not usable until cleared.
    Fault,
    /// Not reachable (driver disconnected, station powered off).
    Offline,
}

impl ChargerStatus {
    /// Whether the station can be reserved for a new robot right now.
    #[must_use]
    pub fn is_assignable(self) -> bool {
        matches!(self, Self::Available)
    }

    /// Whether the station is in a terminal-unusable state.
    #[must_use]
    pub fn is_unusable(self) -> bool {
        matches!(self, Self::Fault | Self::Offline)
    }
}

/// Desired end state declared by the fleet (state-based command).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ChargeCommand {
    /// Release / keep idle — no robot assigned.
    Idle,
    /// Hold the station for an inbound robot (no power yet).
    Reserve,
    /// Deliver power (robot is docked).
    Charge,
}

/// Live readout from a charge station.
///
/// `#[non_exhaustive]`: semver-stable ports API (ADR-019 §4) — drivers
/// construct via [`new`](Self::new) / [`idle`](Self::idle).
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct ChargerReadout {
    /// Observed lifecycle state.
    pub status: ChargerStatus,
    /// Instantaneous delivered power (W); `0.0` when not charging.
    pub delivered_power_w: f64,
    /// Energy delivered in the current session (Wh); resets when a new
    /// session starts.
    pub session_energy_wh: f64,
    /// Whether the connector / wireless pad is physically coupled to a robot.
    pub connector_engaged: bool,
}

impl ChargerReadout {
    /// A full readout — the construction path for charger drivers.
    #[must_use]
    pub fn new(
        status: ChargerStatus,
        delivered_power_w: f64,
        session_energy_wh: f64,
        connector_engaged: bool,
    ) -> Self {
        Self {
            status,
            delivered_power_w,
            session_energy_wh,
            connector_engaged,
        }
    }

    /// A readout for an idle, disengaged station.
    #[must_use]
    pub fn idle(status: ChargerStatus) -> Self {
        Self {
            status,
            delivered_power_w: 0.0,
            session_energy_wh: 0.0,
            connector_engaged: false,
        }
    }
}

/// Failure from a [`ChargerPort`] command.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum ChargerError {
    /// Station is offline / driver not ready — retry after it reports health.
    #[error("charger unavailable: {0}")]
    Unavailable(String),
    /// The command is invalid from the observed state (e.g. `Charge` while
    /// `Fault`, or `Charge` without a prior `Reserve`).
    #[error("charger cannot accept command from state {status:?}")]
    InvalidState {
        /// Observed status that blocks the command.
        status: ChargerStatus,
    },
}

/// The fleet's interface to a charge station.
///
/// Read [`readout`](Self::readout) each tick and declare the desired state with
/// [`set_desired`](Self::set_desired). Commands operate through interior
/// mutability (`&self`) so a station can be shared across the tick loop and
/// command handlers without external synchronisation.
pub trait ChargerPort: Send + Sync {
    /// Stable identifier.
    fn id(&self) -> &ChargerId;

    /// World position `(x, y)` in metres. The fleet snaps it to the nearest
    /// route node to send a robot there.
    fn position(&self) -> (f64, f64);

    /// Latest readout (synchronous snapshot of the last driver update).
    fn readout(&self) -> ChargerReadout;

    /// Declare the desired end state. Idempotent — re-asserting the same
    /// command is a no-op success. The driver drives the station toward it and
    /// reports progress through [`readout`](Self::readout).
    ///
    /// # Errors
    ///
    /// - [`ChargerError::Unavailable`] — station offline / driver not ready.
    /// - [`ChargerError::InvalidState`] — command rejected from the observed
    ///   state (e.g. `Charge` while `Fault`).
    fn set_desired(&self, command: ChargeCommand) -> Result<(), ChargerError>;

    /// Currently declared desired command.
    fn desired(&self) -> ChargeCommand;
}

/// A wireless (inductive) charge station. Power transfer additionally requires
/// the robot's pad to be aligned with the station's pad.
pub trait WirelessChargerPort: ChargerPort {
    /// Pad alignment quality in `[0.0, 1.0]`; `1.0` is perfectly centred.
    /// Power only flows at or above [`min_alignment`](Self::min_alignment).
    fn alignment(&self) -> f64;

    /// Minimum alignment required to deliver power. Default `0.8`.
    fn min_alignment(&self) -> f64 {
        0.8
    }

    /// Whether the pad is aligned well enough to charge.
    fn is_aligned(&self) -> bool {
        self.alignment() >= self.min_alignment()
    }
}

/// In-memory [`ChargerPort`] for tests and for the Fleet server until hardware
/// drivers exist. Models the `desired → status` state machine directly:
/// `set_desired` transitions the observed status synchronously (no driver lag),
/// so tests can assert the full reserve → charge → release cycle deterministically.
#[derive(Debug)]
pub struct StubCharger {
    id: ChargerId,
    position: (f64, f64),
    inner: Mutex<StubState>,
}

#[derive(Debug)]
struct StubState {
    desired: ChargeCommand,
    readout: ChargerReadout,
    /// Steady-state delivered power while `Charging` (W).
    charge_power_w: f64,
    /// Forced fault (driver / test injected) — overrides the desired-driven
    /// status until cleared.
    faulted: bool,
}

#[expect(
    clippy::expect_used,
    reason = "in-memory simulation stub: the poisoned-mutex arm is unreachable unless another thread already panicked mid-update, and the port's readout()/desired() are infallible by contract, so there is no Result to return. RSK-014 (3) / TASK-140"
)]
impl StubCharger {
    /// Create an `Available` stub at `position` delivering `charge_power_w`
    /// while charging.
    #[must_use]
    pub fn new(id: impl Into<ChargerId>, position: (f64, f64), charge_power_w: f64) -> Self {
        Self {
            id: id.into(),
            position,
            inner: Mutex::new(StubState {
                desired: ChargeCommand::Idle,
                readout: ChargerReadout::idle(ChargerStatus::Available),
                charge_power_w,
                faulted: false,
            }),
        }
    }

    /// Inject a hardware fault — subsequent commands are rejected until
    /// [`clear_fault`](Self::clear_fault).
    ///
    /// # Panics
    /// Panics if the internal mutex is poisoned.
    pub fn inject_fault(&self) {
        let mut s = self.inner.lock().expect("StubCharger poisoned");
        s.faulted = true;
        s.readout = ChargerReadout::idle(ChargerStatus::Fault);
    }

    /// Clear an injected fault back to `Available`.
    ///
    /// # Panics
    /// Panics if the internal mutex is poisoned.
    pub fn clear_fault(&self) {
        let mut s = self.inner.lock().expect("StubCharger poisoned");
        s.faulted = false;
        s.desired = ChargeCommand::Idle;
        s.readout = ChargerReadout::idle(ChargerStatus::Available);
    }

    /// Advance one simulated charge step: accumulate `dt_ms` of energy at the
    /// current delivered power. Lets the example/E2E grow `session_energy_wh`
    /// over time without a real driver.
    ///
    /// # Panics
    /// Panics if the internal mutex is poisoned.
    pub fn advance(&self, dt_ms: u64) {
        let mut s = self.inner.lock().expect("StubCharger poisoned");
        if s.readout.status == ChargerStatus::Charging {
            #[allow(
                clippy::cast_precision_loss,
                reason = "dt_ms is a tick period (<= seconds); Wh accumulation needs no sub-ms precision"
            )]
            let hours = (dt_ms as f64) / 3_600_000.0;
            s.readout.session_energy_wh += s.readout.delivered_power_w * hours;
        }
    }
}

#[expect(
    clippy::expect_used,
    reason = "in-memory simulation stub: the poisoned-mutex arm is unreachable unless another thread already panicked mid-update, and the port's readout()/desired() are infallible by contract, so there is no Result to return. RSK-014 (3) / TASK-140"
)]
impl ChargerPort for StubCharger {
    fn id(&self) -> &ChargerId {
        &self.id
    }

    fn position(&self) -> (f64, f64) {
        self.position
    }

    fn readout(&self) -> ChargerReadout {
        self.inner.lock().expect("StubCharger poisoned").readout
    }

    fn set_desired(&self, command: ChargeCommand) -> Result<(), ChargerError> {
        let mut s = self.inner.lock().expect("StubCharger poisoned");
        if s.faulted {
            return Err(ChargerError::InvalidState {
                status: ChargerStatus::Fault,
            });
        }
        // Charge requires the station to have been reserved first (a robot is
        // docked) — reject a cold Charge to model the docking handshake.
        if command == ChargeCommand::Charge && s.desired == ChargeCommand::Idle {
            return Err(ChargerError::InvalidState {
                status: s.readout.status,
            });
        }
        s.desired = command;
        // Stub has no driver lag: reflect the command into the status now.
        s.readout = match command {
            ChargeCommand::Idle => ChargerReadout::idle(ChargerStatus::Available),
            ChargeCommand::Reserve => ChargerReadout {
                status: ChargerStatus::Reserved,
                connector_engaged: false,
                delivered_power_w: 0.0,
                ..s.readout
            },
            ChargeCommand::Charge => ChargerReadout {
                status: ChargerStatus::Charging,
                connector_engaged: true,
                delivered_power_w: s.charge_power_w,
                ..s.readout
            },
        };
        Ok(())
    }

    fn desired(&self) -> ChargeCommand {
        self.inner.lock().expect("StubCharger poisoned").desired
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_classifiers() {
        assert!(ChargerStatus::Available.is_assignable());
        assert!(!ChargerStatus::Reserved.is_assignable());
        assert!(ChargerStatus::Fault.is_unusable());
        assert!(ChargerStatus::Offline.is_unusable());
        assert!(!ChargerStatus::Charging.is_unusable());
    }

    #[test]
    fn stub_reports_id_and_position() {
        let c = StubCharger::new("dock-1", (10.0, 20.0), 7_000.0);
        assert_eq!(c.id().as_str(), "dock-1");
        assert_eq!(c.position(), (10.0, 20.0));
        assert_eq!(c.readout().status, ChargerStatus::Available);
        assert_eq!(c.desired(), ChargeCommand::Idle);
    }

    #[test]
    fn reserve_then_charge_then_release_cycle() {
        let c = StubCharger::new("dock-1", (0.0, 0.0), 7_000.0);

        c.set_desired(ChargeCommand::Reserve).unwrap();
        assert_eq!(c.readout().status, ChargerStatus::Reserved);
        assert!(!c.readout().connector_engaged);

        c.set_desired(ChargeCommand::Charge).unwrap();
        let r = c.readout();
        assert_eq!(r.status, ChargerStatus::Charging);
        assert!(r.connector_engaged);
        assert!((r.delivered_power_w - 7_000.0).abs() < f64::EPSILON);

        c.set_desired(ChargeCommand::Idle).unwrap();
        assert_eq!(c.readout().status, ChargerStatus::Available);
        assert!(!c.readout().connector_engaged);
    }

    #[test]
    fn charge_requires_prior_reserve() {
        let c = StubCharger::new("dock-1", (0.0, 0.0), 7_000.0);
        // Cold Charge (no Reserve) is rejected.
        assert!(matches!(
            c.set_desired(ChargeCommand::Charge),
            Err(ChargerError::InvalidState { .. })
        ));
    }

    #[test]
    fn set_desired_is_idempotent() {
        let c = StubCharger::new("dock-1", (0.0, 0.0), 7_000.0);
        c.set_desired(ChargeCommand::Reserve).unwrap();
        for _ in 0..3 {
            c.set_desired(ChargeCommand::Reserve).unwrap();
        }
        assert_eq!(c.desired(), ChargeCommand::Reserve);
        assert_eq!(c.readout().status, ChargerStatus::Reserved);
    }

    #[test]
    fn faulted_charger_rejects_commands_until_cleared() {
        let c = StubCharger::new("dock-1", (0.0, 0.0), 7_000.0);
        c.inject_fault();
        assert_eq!(c.readout().status, ChargerStatus::Fault);
        assert!(c.set_desired(ChargeCommand::Reserve).is_err());

        c.clear_fault();
        assert_eq!(c.readout().status, ChargerStatus::Available);
        c.set_desired(ChargeCommand::Reserve).unwrap();
    }

    #[test]
    fn advance_accumulates_session_energy_only_while_charging() {
        let c = StubCharger::new("dock-1", (0.0, 0.0), 3_600.0);
        // Not charging → no accumulation.
        c.advance(1_000);
        assert!((c.readout().session_energy_wh - 0.0).abs() < f64::EPSILON);

        c.set_desired(ChargeCommand::Reserve).unwrap();
        c.set_desired(ChargeCommand::Charge).unwrap();
        // 3600 W for 1 s = 1 Wh.
        c.advance(1_000);
        assert!((c.readout().session_energy_wh - 1.0).abs() < 1e-9);
    }

    #[test]
    fn charger_port_is_object_safe() {
        let c: Box<dyn ChargerPort> = Box::new(StubCharger::new("d", (1.0, 2.0), 100.0));
        assert_eq!(c.id().as_str(), "d");
        assert_eq!(c.position(), (1.0, 2.0));
    }

    // ── Wireless variant ──────────────────────────────────────────────

    struct StubWireless {
        base: StubCharger,
        alignment: f64,
    }

    impl ChargerPort for StubWireless {
        fn id(&self) -> &ChargerId {
            self.base.id()
        }
        fn position(&self) -> (f64, f64) {
            self.base.position()
        }
        fn readout(&self) -> ChargerReadout {
            self.base.readout()
        }
        fn set_desired(&self, command: ChargeCommand) -> Result<(), ChargerError> {
            self.base.set_desired(command)
        }
        fn desired(&self) -> ChargeCommand {
            self.base.desired()
        }
    }

    impl WirelessChargerPort for StubWireless {
        fn alignment(&self) -> f64 {
            self.alignment
        }
    }

    #[test]
    fn wireless_alignment_gate() {
        let aligned = StubWireless {
            base: StubCharger::new("pad-1", (0.0, 0.0), 5_000.0),
            alignment: 0.9,
        };
        assert!(aligned.is_aligned());

        let misaligned = StubWireless {
            base: StubCharger::new("pad-2", (0.0, 0.0), 5_000.0),
            alignment: 0.5,
        };
        assert!(!misaligned.is_aligned());
        assert!((misaligned.min_alignment() - 0.8).abs() < f64::EPSILON);
    }
}
