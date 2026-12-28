//! Fieldbus Port — a bus master whose one cyclic exchange carries every slave's
//! process data, and the devices that sit on it.
//!
//! A slave device does not own a connection: the bus master owns the link, and
//! each cycle hands every slave its inputs from the process image and takes its
//! outputs back (read → distribute → collect → write, ADR-006). One exchange is
//! one moment on the whole bus, so the values the robot acts on belong together.
//!
//! The master is [`Connectable`]: connecting brings the bus up and its slaves into
//! operation, and the runtime recovers it like any other device. Its
//! [`DeviceDriver`] cycle is the exchange: `read` takes in
//! what a protocol reads before the slaves decode, and `write` sends the outputs
//! the slaves encoded. A protocol whose exchange does both at once (`EtherCAT`'s
//! LRW) sends and receives in `write` and leaves `read` empty, so the slaves
//! decode the inputs of the previous exchange.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::device_info::DeviceInfo;
use crate::driver::{Connectable, DeviceDriver, DeviceError};
use crate::types::{SensorHealth, SensorStatus};

/// A fieldbus master.
///
/// # Contract
///
/// - Slaves are addressed by their position on the bus, from 0.
/// - [`slave_ok`](Self::slave_ok) is `true` only when the last exchange carried
///   that slave's process data with the slave in operation (`EtherCAT`: its state
///   is OP and the working counter counted it). A slave's values are its own only
///   then; the runtime beats that slave's heartbeat on it, so a slave that drops
///   out goes silent on its own while the rest of the bus runs on.
/// - [`slave_io`](Self::slave_io) gives slave `index`'s inputs from the last
///   exchange and the outputs the next one sends; both are empty for a slave the
///   bus does not have.
pub trait FieldbusPort: Connectable {
    /// How many slaves the bus carries; 0 until it is connected.
    fn slave_count(&self) -> usize;

    /// Whether the last exchange carried slave `index` in operation.
    fn slave_ok(&self, index: usize) -> bool;

    /// Slave `index`'s inputs and outputs in the process image.
    fn slave_io(&mut self, index: usize) -> (&[u8], &mut [u8]);
}

/// A device on a fieldbus. It reads its inputs from, and writes its outputs into,
/// the master's process image, and serves its own port (a BMS, a brake bank) from
/// what it decoded.
pub trait BusSlave: DeviceInfo {
    /// Takes this slave's inputs from the last exchange.
    ///
    /// # Errors
    /// [`DeviceError::Protocol`] when the inputs do not decode, for instance a
    /// process image shorter than the slave's mapping.
    fn decode(&mut self, inputs: &[u8]) -> Result<(), DeviceError>;

    /// Writes the outputs the next exchange sends: the commands staged through
    /// this slave's port.
    fn encode(&mut self, outputs: &mut [u8]);
}

// ── Stub ───────────────────────────────────────────────────────────────

/// One slave in the stub bus's shared image.
#[derive(Debug, Clone, Default)]
struct StubSlave {
    inputs: Vec<u8>,
    outputs: Vec<u8>,
    ok: bool,
}

#[derive(Debug, Default)]
struct StubImage {
    slaves: Vec<StubSlave>,
    /// The link is down: connecting and exchanging fail.
    down: bool,
    exchanges: u64,
}

/// Test bus: an in-memory process image that the test drives through a
/// [`StubFieldbusHandle`] while the runtime owns the bus.
///
/// `write` is the exchange, as on `EtherCAT`: it publishes the outputs the slaves
/// encoded to the handle and takes in the inputs the handle set.
#[derive(Debug)]
pub struct StubFieldbus {
    id: String,
    shared: Arc<Mutex<StubImage>>,
    local: Vec<StubSlave>,
    connected: bool,
}

/// The test's side of a [`StubFieldbus`].
#[derive(Debug, Clone)]
pub struct StubFieldbusHandle {
    shared: Arc<Mutex<StubImage>>,
}

impl StubFieldbus {
    /// A bus with one slave per entry of `image_sizes` (input bytes, output bytes),
    /// every slave in operation, and the handle that drives it.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        image_sizes: &[(usize, usize)],
    ) -> (Self, StubFieldbusHandle) {
        let slaves = image_sizes
            .iter()
            .map(|&(inputs, outputs)| StubSlave {
                inputs: vec![0; inputs],
                outputs: vec![0; outputs],
                ok: true,
            })
            .collect::<Vec<_>>();
        let shared = Arc::new(Mutex::new(StubImage {
            slaves: slaves.clone(),
            down: false,
            exchanges: 0,
        }));
        // Nothing is carried before the first exchange.
        let local = slaves
            .into_iter()
            .map(|slave| StubSlave { ok: false, ..slave })
            .collect();
        (
            Self {
                id: id.into(),
                shared: shared.clone(),
                local,
                connected: false,
            },
            StubFieldbusHandle { shared },
        )
    }
}

#[expect(
    clippy::expect_used,
    reason = "test stub: a poisoned lock means the test thread panicked holding it, and the test has failed already"
)]
impl StubFieldbusHandle {
    fn image(&self) -> std::sync::MutexGuard<'_, StubImage> {
        self.shared.lock().expect("stub bus image")
    }

    /// Sets the inputs slave `index` sends from the next exchange on.
    ///
    /// # Panics
    /// When the bus has no slave `index`.
    pub fn set_inputs(&self, index: usize, inputs: &[u8]) {
        self.image().slaves[index].inputs.copy_from_slice(inputs);
    }

    /// The outputs slave `index` received on the last exchange.
    ///
    /// # Panics
    /// When the bus has no slave `index`.
    #[must_use]
    pub fn outputs(&self, index: usize) -> Vec<u8> {
        self.image().slaves[index].outputs.clone()
    }

    /// Takes slave `index` in or out of operation from the next exchange on.
    ///
    /// # Panics
    /// When the bus has no slave `index`.
    pub fn set_slave_ok(&self, index: usize, ok: bool) {
        self.image().slaves[index].ok = ok;
    }

    /// Takes the whole link down or brings it back.
    pub fn set_link_down(&self, down: bool) {
        self.image().down = down;
    }

    /// Exchanges done so far.
    #[must_use]
    pub fn exchanges(&self) -> u64 {
        self.image().exchanges
    }
}

impl DeviceInfo for StubFieldbus {
    fn device_id(&self) -> &str {
        &self.id
    }

    fn update_rate_hz(&self) -> f64 {
        1000.0
    }

    fn health(&self) -> SensorHealth {
        SensorHealth {
            status: if self.connected {
                SensorStatus::Ok
            } else {
                SensorStatus::Error
            },
            last_update_ms: 0,
            error_count: 0,
        }
    }
}

#[expect(
    clippy::expect_used,
    reason = "test stub: a poisoned lock means the test thread panicked holding it, and the test has failed already"
)]
impl DeviceDriver for StubFieldbus {
    fn read(&mut self) -> Result<(), DeviceError> {
        Ok(())
    }

    fn write(&mut self) -> Result<(), DeviceError> {
        let mut image = self.shared.lock().expect("stub bus image");
        if image.down {
            for slave in &mut self.local {
                slave.ok = false;
            }
            return Err(DeviceError::Timeout);
        }
        image.exchanges += 1;
        for (local, shared) in self.local.iter_mut().zip(image.slaves.iter_mut()) {
            local.ok = shared.ok;
            if shared.ok {
                shared.outputs.copy_from_slice(&local.outputs);
                local.inputs.copy_from_slice(&shared.inputs);
            }
        }
        Ok(())
    }
}

#[expect(
    clippy::expect_used,
    reason = "test stub: a poisoned lock means the test thread panicked holding it, and the test has failed already"
)]
impl Connectable for StubFieldbus {
    fn connect(&mut self, _timeout: Duration) -> Result<(), DeviceError> {
        if self.shared.lock().expect("stub bus image").down {
            return Err(DeviceError::Timeout);
        }
        self.connected = true;
        Ok(())
    }

    fn disconnect(&mut self, _timeout: Duration) -> Result<(), DeviceError> {
        self.connected = false;
        for slave in &mut self.local {
            slave.ok = false;
        }
        Ok(())
    }

    fn is_connected(&self) -> bool {
        self.connected
    }

    fn reset(&mut self) -> Result<(), DeviceError> {
        Ok(())
    }
}

impl FieldbusPort for StubFieldbus {
    fn slave_count(&self) -> usize {
        if self.connected { self.local.len() } else { 0 }
    }

    fn slave_ok(&self, index: usize) -> bool {
        self.connected && self.local.get(index).is_some_and(|s| s.ok)
    }

    fn slave_io(&mut self, index: usize) -> (&[u8], &mut [u8]) {
        match self.local.get_mut(index) {
            Some(slave) => (&slave.inputs, &mut slave.outputs),
            None => (&[], &mut []),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_exchange_swaps_the_image_of_every_slave_in_operation() {
        let (mut bus, handle) = StubFieldbus::new("bus", &[(2, 1), (1, 1)]);
        bus.connect(Duration::ZERO).unwrap();
        assert_eq!(bus.slave_count(), 2);
        assert!(
            !bus.slave_ok(0),
            "nothing is carried before the first exchange"
        );
        handle.set_inputs(0, &[1, 2]);
        handle.set_inputs(1, &[9]);
        handle.set_slave_ok(1, false);

        bus.slave_io(0).1.copy_from_slice(&[7]);
        bus.slave_io(1).1.copy_from_slice(&[8]);
        bus.write().unwrap();

        assert_eq!(bus.slave_io(0).0, [1, 2]);
        assert_eq!(handle.outputs(0), [7]);
        assert!(bus.slave_ok(0));
        assert!(!bus.slave_ok(1), "out of operation");
        assert_eq!(
            handle.outputs(1),
            [0],
            "nothing reaches a slave out of operation"
        );
        assert_eq!(bus.slave_io(1).0, [0]);
        assert_eq!(handle.exchanges(), 1);
    }

    #[test]
    fn a_link_down_fails_the_exchange_and_no_slave_is_ok() {
        let (mut bus, handle) = StubFieldbus::new("bus", &[(1, 1)]);
        bus.connect(Duration::ZERO).unwrap();
        bus.write().unwrap();
        assert!(bus.slave_ok(0));
        handle.set_link_down(true);
        assert!(bus.write().is_err());
        assert!(!bus.slave_ok(0));
        bus.disconnect(Duration::ZERO).unwrap();
        assert!(bus.connect(Duration::ZERO).is_err());
        assert_eq!(bus.slave_count(), 0);
        assert!(bus.slave_io(5).0.is_empty(), "no such slave");
    }
}
