//! A fieldbus on the robot: one bus thread, one exchange per cycle, every slave
//! served from it (read → distribute → collect → write, ADR-006).
//!
//! The bus master runs as a device task in the bus real-time class, on the bus
//! core, and recovers like any device: off real time while the bus comes up, back
//! on once it is up. Each slave is a [`SlaveBinding`] — its position on the bus,
//! the alarm raised when it stays silent, and its work for the cycle. That work is
//! the same a device thread does for the same port, so the safety thread cannot
//! tell a BMS on a bus from one on a serial line: it reads the same snapshots and
//! watches the same kind of heartbeat. See `RobotProcess::attach_fieldbus`.
//!
//! A slave whose inputs cannot be trusted — they do not decode, the exchange did not
//! carry it, or the bus has just come back and nothing was exchanged yet — does its
//! hold work instead (a brake: told to hold, not reported released) and still
//! encodes, so a live output path carries the safe command rather than the last one.
//! It does not beat, so its silence still raises its code.

use probe_device::{
    BusSlave, Connectable, DeviceDriver, DeviceError, DeviceInfo, FieldbusPort, SensorHealth,
};
use probe_robot::AlarmCode;

use crate::safety_thread::FirstReport;
use crate::thread::Heartbeat;

/// The work a slave's process data drives, decoded and encoded around it: inputs,
/// outputs, and whether the last exchange carried the slave. Returns whether the
/// inputs were the slave's own.
type SlaveCycle = Box<dyn FnMut(&[u8], &mut [u8], bool) -> bool + Send + Sync>;

/// A slave bound to a fieldbus: built by `RobotProcess::bus_*` and handed to
/// `RobotProcess::attach_fieldbus`.
pub struct SlaveBinding {
    index: usize,
    code: AlarmCode,
    heartbeat: Heartbeat,
    first_report: Option<FirstReport>,
    /// Whether the slave confirms the field sets the control loop asks for, so the bus's
    /// cycle must leave the confirmation room within the model's timeout.
    confirms_field_sets: bool,
    cycle: SlaveCycle,
}

impl SlaveBinding {
    /// Slave `index` on the bus: each cycle the exchange carried it, `slave` decodes,
    /// `publish` does its work, and `slave` encodes. `code` is raised when it stays
    /// silent. A slave without commands of its own holds nothing.
    pub(crate) fn new<S, P>(index: usize, code: AlarmCode, slave: S, publish: P) -> Self
    where
        S: BusSlave + Send + 'static,
        P: FnMut(&mut S) + Send + Sync + 'static,
    {
        Self::holding(index, code, slave, publish, |_: &mut S| {})
    }

    /// As [`new`](Self::new), with `hold`: what the slave does instead of `publish`
    /// whenever its inputs cannot be trusted. It encodes after either.
    pub(crate) fn holding<S, P, H>(
        index: usize,
        code: AlarmCode,
        mut slave: S,
        mut publish: P,
        mut hold: H,
    ) -> Self
    where
        S: BusSlave + Send + 'static,
        P: FnMut(&mut S) + Send + Sync + 'static,
        H: FnMut(&mut S) + Send + Sync + 'static,
    {
        Self {
            index,
            code,
            heartbeat: Heartbeat::new(),
            first_report: None,
            confirms_field_sets: false,
            cycle: Box::new(move |inputs, outputs, carried| {
                let decoded = carried
                    && slave.decode(inputs).map_or_else(
                        |e| {
                            tracing::debug!(slave = %slave.device_id(), error = %e, "slave inputs do not decode");
                            false
                        },
                        |()| true,
                    );
                if decoded {
                    publish(&mut slave);
                } else {
                    hold(&mut slave);
                }
                // A slave the bus does not have has no outputs to write.
                if !outputs.is_empty() {
                    slave.encode(outputs);
                }
                decoded
            }),
        }
    }

    /// The slave's position on the bus.
    #[must_use]
    pub fn index(&self) -> usize {
        self.index
    }

    /// Has the slave's first answer wait for `first`, which its work marks on its
    /// first report. See [`WatchedDevice::first_report`](crate::safety_thread::WatchedDevice::first_report).
    pub(crate) fn reporting(mut self, first: FirstReport) -> Self {
        self.first_report = Some(first);
        self
    }

    pub(crate) fn first_report(&self) -> Option<FirstReport> {
        self.first_report.clone()
    }

    /// Marks the slave as one that confirms the field sets asked of it.
    pub(crate) fn confirming_field_sets(mut self) -> Self {
        self.confirms_field_sets = true;
        self
    }

    pub(crate) fn confirms_field_sets(&self) -> bool {
        self.confirms_field_sets
    }

    pub(crate) fn code(&self) -> AlarmCode {
        self.code
    }

    pub(crate) fn heartbeat(&self) -> Heartbeat {
        self.heartbeat.clone()
    }
}

impl std::fmt::Debug for SlaveBinding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SlaveBinding")
            .field("index", &self.index)
            .field("code", &self.code)
            .finish_non_exhaustive()
    }
}

/// One bus cycle's distribute and collect: every slave the last exchange carried
/// decodes, does its work and encodes, and beats; every other one holds and encodes.
pub(crate) fn serve_slaves<F: FieldbusPort + ?Sized>(bus: &mut F, slaves: &mut [SlaveBinding]) {
    for slave in slaves {
        let carried = bus.slave_ok(slave.index);
        let (inputs, outputs) = bus.slave_io(slave.index);
        if (slave.cycle)(inputs, outputs, carried) {
            slave.heartbeat.beat();
        }
    }
}

/// A bus master with the slaves bound to it, as its device thread runs them. Every
/// connect ends with each slave holding and encoding, so the first exchange after the
/// bus comes back carries the held commands, not the ones from before it went down.
pub(crate) struct ServedBus<F> {
    bus: F,
    slaves: Vec<SlaveBinding>,
}

impl<F: FieldbusPort> ServedBus<F> {
    pub(crate) fn new(bus: F, slaves: Vec<SlaveBinding>) -> Self {
        Self { bus, slaves }
    }

    /// One cycle's distribute and collect. See [`serve_slaves`].
    pub(crate) fn serve(&mut self) {
        serve_slaves(&mut self.bus, &mut self.slaves);
    }
}

impl<F: FieldbusPort> DeviceInfo for ServedBus<F> {
    fn device_id(&self) -> &str {
        self.bus.device_id()
    }
    fn update_rate_hz(&self) -> f64 {
        self.bus.update_rate_hz()
    }
    fn health(&self) -> SensorHealth {
        self.bus.health()
    }
}

impl<F: FieldbusPort> DeviceDriver for ServedBus<F> {
    fn read(&mut self) -> Result<(), DeviceError> {
        self.bus.read()
    }
    fn write(&mut self) -> Result<(), DeviceError> {
        self.bus.write()
    }
}

impl<F: FieldbusPort> Connectable for ServedBus<F> {
    fn connect(&mut self, timeout: std::time::Duration) -> Result<(), DeviceError> {
        self.bus.connect(timeout)?;
        for slave in &mut self.slaves {
            let (_, outputs) = self.bus.slave_io(slave.index);
            (slave.cycle)(&[], outputs, false);
        }
        Ok(())
    }
    fn disconnect(&mut self, timeout: std::time::Duration) -> Result<(), DeviceError> {
        self.bus.disconnect(timeout)
    }
    fn is_connected(&self) -> bool {
        self.bus.is_connected()
    }
    fn reset(&mut self) -> Result<(), DeviceError> {
        self.bus.reset()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_device::{
        Connectable, DeviceDriver, DeviceError, DeviceInfo, SensorHealth, SensorStatus,
        StubFieldbus,
    };
    use probe_robot::alarm::codes;

    /// A slave that copies its first input byte, plus one, to its first output byte,
    /// and refuses inputs whose first byte is 0xFF.
    struct Echo {
        last: u8,
    }

    impl DeviceInfo for Echo {
        fn device_id(&self) -> &'static str {
            "echo"
        }
        fn update_rate_hz(&self) -> f64 {
            1000.0
        }
        fn health(&self) -> SensorHealth {
            SensorHealth {
                status: SensorStatus::Ok,
                last_update_ms: 0,
                error_count: 0,
            }
        }
    }

    impl BusSlave for Echo {
        fn decode(&mut self, inputs: &[u8]) -> Result<(), DeviceError> {
            match inputs.first() {
                Some(&0xFF) | None => Err(DeviceError::Protocol("bad inputs".into())),
                Some(&b) => {
                    self.last = b;
                    Ok(())
                }
            }
        }
        fn encode(&mut self, outputs: &mut [u8]) {
            outputs[0] = self.last + 1;
        }
    }

    /// A brake on the bus: input byte 0xFF does not decode, 2 reads it released and
    /// any other held; output byte 0 is 1 while the bank is told to hold.
    struct BusBrake {
        inner: probe_device::brake::StubBrake,
        stamp_ms: u64,
    }

    impl BusBrake {
        fn new() -> Self {
            use probe_device::brake::{BrakeCapability, BrakeId, StubBrake};
            let ids = [BrakeId::Parking];
            let mut inner =
                StubBrake::new("bus-brake", BrakeCapability::empty(), ids.to_vec(), 50.0);
            inner
                .try_set_telemetry(StubBrake::idle_frame(BrakeCapability::empty(), &ids, 0))
                .unwrap();
            Self { inner, stamp_ms: 0 }
        }
    }

    impl DeviceInfo for BusBrake {
        fn device_id(&self) -> &str {
            self.inner.device_id()
        }
        fn update_rate_hz(&self) -> f64 {
            self.inner.update_rate_hz()
        }
        fn health(&self) -> SensorHealth {
            self.inner.health()
        }
    }

    impl BusSlave for BusBrake {
        fn decode(&mut self, inputs: &[u8]) -> Result<(), DeviceError> {
            use probe_device::brake::{BrakeCapability, BrakeId, BrakeState, StubBrake};
            match inputs.first() {
                Some(&0xFF) | None => Err(DeviceError::Protocol("bad inputs".into())),
                Some(&input) => {
                    self.stamp_ms += 1;
                    let mut frame = StubBrake::idle_frame(
                        BrakeCapability::empty(),
                        &[BrakeId::Parking],
                        self.stamp_ms,
                    );
                    if input == 2 {
                        frame.snapshots[0].state = BrakeState::Released;
                    }
                    self.inner.try_set_telemetry(frame).unwrap();
                    Ok(())
                }
            }
        }
        fn encode(&mut self, outputs: &mut [u8]) {
            use probe_device::brake::{BrakeId, BrakePort, RequestableBrakeState};
            outputs[0] = u8::from(
                self.inner.desired_state(BrakeId::Parking) == Some(RequestableBrakeState::Engaged),
            );
        }
    }

    impl probe_device::brake::BrakePort for BusBrake {
        fn capabilities(&self) -> probe_device::brake::BrakeCapability {
            self.inner.capabilities()
        }
        fn supported_ids(&self) -> &[probe_device::brake::BrakeId] {
            self.inner.supported_ids()
        }
        fn latest_telemetry(&self) -> Option<&probe_device::brake::BrakeTelemetry> {
            self.inner.latest_telemetry()
        }
        fn set_desired_state(
            &mut self,
            id: probe_device::brake::BrakeId,
            state: probe_device::brake::RequestableBrakeState,
        ) -> Result<(), probe_device::brake::BrakeCommandError> {
            self.inner.set_desired_state(id, state)
        }
        fn desired_state(
            &self,
            id: probe_device::brake::BrakeId,
        ) -> Option<probe_device::brake::RequestableBrakeState> {
            self.inner.desired_state(id)
        }
    }

    /// A released brake on a connected bus: its output byte 0 went out on the last
    /// exchange.
    fn released_bus_brake() -> (
        ServedBus<StubFieldbus>,
        probe_device::StubFieldbusHandle,
        std::sync::Arc<crate::safety_thread::SafetyInputs>,
        crate::thread::ShutdownSignal,
    ) {
        let inputs = std::sync::Arc::new(crate::safety_thread::SafetyInputs::new(1.0).0);
        let shutdown = crate::thread::ShutdownSignal::new();
        assert!(inputs.fit_brake());
        inputs.want_brake_released(true);
        inputs.decide_full_stop(false, inputs.estop_clears());
        let (bus, handle) = StubFieldbus::new("bus", &[(1, 1)]);
        let mut bus = ServedBus::new(
            bus,
            vec![crate::brake_binding::bus_slave(
                0,
                BusBrake::new(),
                inputs.clone(),
                shutdown.clone(),
                std::sync::Arc::default(),
            )],
        );
        bus.connect(std::time::Duration::ZERO).unwrap();
        handle.set_inputs(0, &[0]);
        bus.write().unwrap();
        bus.serve();
        bus.write().unwrap();
        assert_eq!(handle.outputs(0), [0], "released");
        (bus, handle, inputs, shutdown)
    }

    /// Inputs that do not decode break the brake's engagement count: read released,
    /// then not read, then read held is no engagement; released and held again is one.
    #[test]
    fn a_brake_engagement_is_not_counted_across_inputs_that_do_not_decode() {
        let inputs = std::sync::Arc::new(crate::safety_thread::SafetyInputs::new(1.0).0);
        assert!(inputs.fit_brake());
        let tally = std::sync::Arc::new(crate::tally::Tally::default());
        tally.name_brake("bus-brake");
        let (bus, handle) = StubFieldbus::new("bus", &[(1, 1)]);
        let mut bus = ServedBus::new(
            bus,
            vec![crate::brake_binding::bus_slave(
                0,
                BusBrake::new(),
                inputs,
                crate::thread::ShutdownSignal::new(),
                std::sync::Arc::clone(&tally),
            )],
        );
        bus.connect(std::time::Duration::ZERO).unwrap();
        let mut frame = |input: u8| {
            handle.set_inputs(0, &[input]);
            bus.write().unwrap();
            bus.serve();
        };
        for input in [2, 0xFF, 0] {
            frame(input);
        }
        assert_eq!(tally.brake_engagements(), Some(("bus-brake", 0)));
        for input in [2, 0] {
            frame(input);
        }
        assert_eq!(tally.brake_engagements(), Some(("bus-brake", 1)));
    }

    #[test]
    fn a_brake_whose_inputs_do_not_decode_is_held_and_stays_silent() {
        let (mut bus, handle, inputs, _shutdown) = released_bus_brake();
        handle.set_inputs(0, &[0xFF]);
        bus.write().unwrap();
        let before = bus.slaves[0].heartbeat.count();
        bus.serve();
        bus.write().unwrap();
        assert_eq!(
            bus.slaves[0].heartbeat.count(),
            before,
            "bad inputs stay silent"
        );
        assert_eq!(
            handle.outputs(0),
            [1],
            "a live output path still carries the hold"
        );
        assert_eq!(
            inputs.brake_report(),
            Some(false),
            "a brake whose state is unknown is not reported released"
        );
    }

    #[test]
    fn shutdown_holds_a_brake_whose_inputs_do_not_decode() {
        let (mut bus, handle, _inputs, shutdown) = released_bus_brake();
        handle.set_inputs(0, &[0xFF]);
        bus.write().unwrap();
        shutdown.trigger();
        bus.serve();
        bus.write().unwrap();
        assert_eq!(handle.outputs(0), [1], "the last write leaves it held");
    }

    #[test]
    fn the_first_exchange_after_the_bus_comes_back_carries_the_hold() {
        let (mut bus, handle, _inputs, _shutdown) = released_bus_brake();
        handle.set_link_down(true);
        assert!(bus.write().is_err());
        bus.disconnect(std::time::Duration::ZERO).unwrap();
        handle.set_link_down(false);
        bus.connect(std::time::Duration::ZERO).unwrap();
        bus.write().unwrap();
        assert_eq!(
            handle.outputs(0),
            [1],
            "not the release from before the bus went down"
        );
    }

    #[test]
    fn each_slave_the_exchange_carried_is_served_and_beats() {
        let (mut bus, handle) = StubFieldbus::new("bus", &[(1, 1), (1, 1)]);
        bus.connect(std::time::Duration::ZERO).unwrap();
        let mut published = 0;
        let counter = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let mut slaves = vec![
            SlaveBinding::new(0, codes::BRAKE_CONTROLLER_COMM_LOSS, Echo { last: 0 }, {
                let counter = counter.clone();
                move |_: &mut Echo| {
                    counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
            }),
            SlaveBinding::new(1, codes::BMS_COMMUNICATION_LOST, Echo { last: 0 }, |_| {}),
        ];
        let beats = |slaves: &[SlaveBinding]| {
            slaves
                .iter()
                .map(|s| s.heartbeat.count())
                .collect::<Vec<_>>()
        };

        // Before any exchange no slave is carried.
        serve_slaves(&mut bus, &mut slaves);
        assert_eq!(beats(&slaves), [0, 0]);

        handle.set_inputs(0, &[4]);
        handle.set_inputs(1, &[0xFF]);
        bus.write().unwrap();
        serve_slaves(&mut bus, &mut slaves);
        published += 1;
        assert_eq!(
            beats(&slaves),
            [1, 0],
            "inputs that do not decode do not beat"
        );
        bus.write().unwrap();
        assert_eq!(handle.outputs(0), [5], "the slave's outputs go out");

        handle.set_slave_ok(0, false);
        bus.write().unwrap();
        serve_slaves(&mut bus, &mut slaves);
        assert_eq!(
            beats(&slaves),
            [1, 0],
            "a slave out of operation is not served"
        );
        assert_eq!(
            counter.load(std::sync::atomic::Ordering::Relaxed),
            published
        );
    }
}
