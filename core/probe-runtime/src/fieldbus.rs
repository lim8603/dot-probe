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

use probe_device::{BusSlave, FieldbusPort};
use probe_robot::AlarmCode;

use crate::thread::Heartbeat;

/// The work a slave's process data drives, decoded and encoded around it.
type SlaveCycle = Box<dyn FnMut(&[u8], &mut [u8]) -> bool + Send>;

/// A slave bound to a fieldbus: built by `RobotProcess::bus_*` and handed to
/// `RobotProcess::attach_fieldbus`.
pub struct SlaveBinding {
    index: usize,
    code: AlarmCode,
    heartbeat: Heartbeat,
    cycle: SlaveCycle,
}

impl SlaveBinding {
    /// Slave `index` on the bus: each cycle the exchange carried it, `slave` decodes,
    /// `publish` does its work, and `slave` encodes. `code` is raised when it stays
    /// silent.
    pub(crate) fn new<S, P>(index: usize, code: AlarmCode, mut slave: S, mut publish: P) -> Self
    where
        S: BusSlave + Send + 'static,
        P: FnMut(&mut S) + Send + 'static,
    {
        Self {
            index,
            code,
            heartbeat: Heartbeat::new(),
            cycle: Box::new(move |inputs, outputs| {
                // Inputs that do not decode are not this slave's values: no publish,
                // no beat, and the silence raises the slave's code.
                if let Err(e) = slave.decode(inputs) {
                    tracing::debug!(slave = %slave.device_id(), error = %e, "slave inputs do not decode");
                    return false;
                }
                publish(&mut slave);
                slave.encode(outputs);
                true
            }),
        }
    }

    /// The slave's position on the bus.
    #[must_use]
    pub fn index(&self) -> usize {
        self.index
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
/// decodes, does its work and encodes; only those beat.
pub(crate) fn serve_slaves<F: FieldbusPort + ?Sized>(bus: &mut F, slaves: &mut [SlaveBinding]) {
    for slave in slaves {
        if !bus.slave_ok(slave.index) {
            continue;
        }
        let (inputs, outputs) = bus.slave_io(slave.index);
        if (slave.cycle)(inputs, outputs) {
            slave.heartbeat.beat();
        }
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
