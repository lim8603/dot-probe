//! `VirtualImu` — behavioural virtual [`ImuPort`].
//!
//! Models the IMU of a robot that stands still: gravity on the accelerometer and
//! the orientation it stands at, level unless a [`Tilt`] leans it, from outside the
//! device thread. It declares no gyroscope: no simulated world turns it, and a
//! yaw rate of zero while the robot turns would mislead whatever fuses it.
//!
//! Its [`LinkCause`] makes it go silent or drop off. See ADR-101.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use probe_device::{
    Connectable, DeviceDriver, DeviceError, DeviceInfo, ImuCapability, ImuData, ImuPort,
    SensorHealth, SensorStatus,
};
use probe_device_link_virtual::LinkCause;

/// Standard gravity, in m/s².
const GRAVITY: f64 = 9.806_65;

/// How far a [`VirtualImu`] leans, held outside its device thread: a roll about
/// the robot's forward axis, in radians.
#[derive(Debug, Clone, Default)]
pub struct Tilt(Arc<AtomicU64>);

impl Tilt {
    /// Leans the robot by `roll` radians about its forward axis.
    pub fn set(&self, roll: f64) {
        self.0.store(roll.to_bits(), Ordering::Release);
    }

    fn get(&self) -> f64 {
        f64::from_bits(self.0.load(Ordering::Acquire))
    }
}

/// Behavioural virtual IMU.
#[derive(Debug)]
pub struct VirtualImu {
    id: String,
    tilt: Tilt,
    /// What the last cycle read; `None` before the first read.
    reading: Option<ImuData>,
    /// Cycles read, which stamp each reading in place of a clock.
    reads: u64,
    connected: bool,
    link: LinkCause,
}

impl VirtualImu {
    /// An IMU leaning as `tilt` says.
    #[must_use]
    pub fn new(id: impl Into<String>, tilt: Tilt) -> Self {
        Self {
            id: id.into(),
            tilt,
            reading: None,
            reads: 0,
            connected: false,
            link: LinkCause::default(),
        }
    }

    /// The IMU with its link `link`.
    #[must_use]
    pub fn with_link(mut self, link: LinkCause) -> Self {
        self.link = link;
        self
    }

    /// The reading of a robot standing still, rolled by `roll` radians.
    fn standing(roll: f64, timestamp_ms: u64) -> ImuData {
        let (sin, cos) = roll.sin_cos();
        let (half_sin, half_cos) = (roll / 2.0).sin_cos();
        ImuData {
            angular_velocity: None,
            linear_acceleration: Some([0.0, GRAVITY * sin, GRAVITY * cos]),
            magnetic_field: None,
            orientation: Some([half_cos, half_sin, 0.0, 0.0]),
            timestamp_ms,
        }
    }
}

impl DeviceInfo for VirtualImu {
    fn device_id(&self) -> &str {
        &self.id
    }
    fn update_rate_hz(&self) -> f64 {
        50.0
    }
    fn health(&self) -> SensorHealth {
        SensorHealth {
            status: if self.connected {
                SensorStatus::Ok
            } else {
                SensorStatus::Error
            },
            last_update_ms: self.reading.map_or(0, |r| r.timestamp_ms),
            error_count: 0,
        }
    }
}

impl DeviceDriver for VirtualImu {
    fn read(&mut self) -> Result<(), DeviceError> {
        if !self.connected {
            return Err(DeviceError::NotConnected);
        }
        self.link.request(&mut self.connected)?;
        self.reads += 1;
        self.reading = Some(Self::standing(self.tilt.get(), self.reads * 20));
        Ok(())
    }

    fn write(&mut self) -> Result<(), DeviceError> {
        Ok(())
    }
}

impl Connectable for VirtualImu {
    fn connect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
        self.link.connect()?;
        self.connected = true;
        Ok(())
    }
    fn disconnect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
        self.connected = false;
        Ok(())
    }
    fn is_connected(&self) -> bool {
        self.connected
    }
    fn reset(&mut self) -> Result<(), DeviceError> {
        self.connected = false;
        self.reading = None;
        Ok(())
    }
}

impl ImuPort for VirtualImu {
    fn capabilities(&self) -> ImuCapability {
        ImuCapability::ACCELEROMETER | ImuCapability::ORIENTATION
    }
    fn latest_reading(&self) -> Option<&ImuData> {
        self.reading.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn connected(tilt: Tilt) -> VirtualImu {
        let mut imu = VirtualImu::new("imu-v", tilt);
        imu.connect(Duration::from_millis(1)).unwrap();
        imu
    }

    #[test]
    fn a_level_robot_feels_gravity_straight_down_and_stands_upright() {
        let mut imu = connected(Tilt::default());
        assert_eq!(imu.latest_reading(), None, "nothing read yet");
        imu.read().unwrap();
        let reading = *imu.latest_reading().unwrap();
        reading
            .validate_for_capabilities(imu.capabilities())
            .unwrap();
        assert_eq!(reading.linear_acceleration, Some([0.0, 0.0, GRAVITY]));
        assert_eq!(reading.orientation, Some([1.0, 0.0, 0.0, 0.0]));
        assert_eq!(reading.angular_velocity, None, "no gyroscope declared");
    }

    #[test]
    fn a_tilt_set_outside_shows_from_the_next_read() {
        let tilt = Tilt::default();
        let mut imu = connected(tilt.clone());
        imu.read().unwrap();
        let roll = 3_f64.to_radians();
        tilt.set(roll);
        assert_eq!(
            imu.latest_reading().unwrap().orientation,
            Some([1.0, 0.0, 0.0, 0.0]),
            "until the next read"
        );
        imu.read().unwrap();
        let reading = imu.latest_reading().unwrap();
        let [_, ay, az] = reading.linear_acceleration.unwrap();
        assert!(
            (ay.atan2(az) - roll).abs() < 1e-12,
            "gravity leans by the roll"
        );
        let [w, x, _, _] = reading.orientation.unwrap();
        assert!(
            (2.0 * x.atan2(w) - roll).abs() < 1e-12,
            "so does the orientation"
        );
    }

    #[test]
    fn each_read_is_stamped_later_than_the_last() {
        let mut imu = connected(Tilt::default());
        imu.read().unwrap();
        let first = imu.latest_reading().unwrap().timestamp_ms;
        imu.read().unwrap();
        assert!(imu.latest_reading().unwrap().timestamp_ms > first);
        assert_eq!(
            imu.health().last_update_ms,
            imu.latest_reading().unwrap().timestamp_ms
        );
    }

    #[test]
    fn a_reset_imu_is_read_again() {
        let mut imu = connected(Tilt::default());
        imu.read().unwrap();
        imu.reset().unwrap();
        assert_eq!(imu.latest_reading(), None);
        assert_eq!(imu.read().unwrap_err(), DeviceError::NotConnected);
        assert_eq!(imu.health().status, SensorStatus::Error);
    }
}
