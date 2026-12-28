//! What the robot's IMU last read, handed from its device thread to the
//! localization thread.
//!
//! The device thread publishes each reading through a latest-value channel and
//! marks the IMU silent when what it published stops being current; neither side
//! waits on the other. A robot without an IMU reads as none fitted, so the
//! localization runs on without it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use probe_device::{ImuData, ImuPort, SensorHealth, SensorStatus};

use crate::control_thread::{WatchReceiver, WatchSender, watch_channel};

/// One IMU reading with the device's health when it was read.
#[derive(Debug, Clone, Copy, PartialEq)]
struct ImuSample {
    data: Option<ImuData>,
    health: SensorHealth,
}

/// A channel from an IMU's device thread to the localization thread.
#[must_use]
pub fn imu_channel() -> (ImuFeed, ImuInput) {
    let (tx, rx) = watch_channel();
    let silent = Arc::new(AtomicBool::new(false));
    (
        ImuFeed {
            tx,
            silent: Arc::clone(&silent),
        },
        ImuInput { rx, silent },
    )
}

/// The device thread's end, taken by the one IMU a robot fits.
pub struct ImuFeed {
    tx: WatchSender<ImuSample>,
    silent: Arc<AtomicBool>,
}

impl ImuFeed {
    /// The work after each good cycle, and the one when its reading stops being
    /// current. Both run on the device thread.
    /// Each also tells `safety` how far from level the robot stands, for the brake
    /// release test.
    pub(crate) fn into_publishers<D: ImuPort>(
        self,
        safety: Arc<crate::safety_thread::SafetyInputs>,
    ) -> (
        impl FnMut(&mut D) + Send + 'static,
        impl FnMut() + Send + 'static,
    ) {
        let Self { mut tx, silent } = self;
        let lost = Arc::clone(&silent);
        let lost_safety = Arc::clone(&safety);
        (
            move |imu: &mut D| {
                let data = imu.latest_reading().copied();
                safety.store_imu_tilt(data.as_ref().and_then(tilt));
                tx.send_latest(ImuSample {
                    data,
                    health: imu.health(),
                });
                // After the reading: a reader between the two sees the new reading
                // as silent for one cycle, never an old one as current.
                silent.store(false, Ordering::Release);
            },
            move || {
                lost.store(true, Ordering::Release);
                lost_safety.store_imu_tilt(None);
            },
        )
    }
}

/// How far from level `data` reads the robot, in rad: the angle between its up axis
/// and the vertical, by the fused orientation, else by gravity in the accelerometer
/// of a robot standing still. `None` when the reading tells neither.
fn tilt(data: &ImuData) -> Option<f64> {
    if let Some([w, x, y, z]) = data.orientation {
        let norm = w * w + x * x + y * y + z * z;
        if norm > f64::EPSILON {
            // The up axis's vertical component: the rotation matrix's (2, 2) term.
            let up = 1.0 - 2.0 * (x * x + y * y) / norm;
            return Some(up.clamp(-1.0, 1.0).acos());
        }
    }
    let [ax, ay, az] = data.linear_acceleration?;
    let g = (ax * ax + ay * ay + az * az).sqrt();
    (g > 1.0).then(|| (az / g).clamp(-1.0, 1.0).acos())
}

/// The localization thread's end.
pub struct ImuInput {
    rx: WatchReceiver<ImuSample>,
    silent: Arc<AtomicBool>,
}

impl ImuInput {
    /// The latest reading and the IMU's health: both `None` until an IMU has
    /// answered, and no reading with an error health while it is silent.
    pub fn latest(&mut self) -> (Option<ImuData>, Option<SensorHealth>) {
        let silent = self.silent.load(Ordering::Acquire);
        match self.rx.latest() {
            None => (None, None),
            Some(sample) if silent => (
                None,
                Some(SensorHealth {
                    status: SensorStatus::Error,
                    ..sample.health
                }),
            ),
            Some(sample) => (sample.data, Some(sample.health)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_device::StubImu;

    fn reading(timestamp_ms: u64) -> ImuData {
        ImuData {
            angular_velocity: Some([0.0; 3]),
            linear_acceleration: Some([0.0, 0.0, 9.8]),
            magnetic_field: None,
            orientation: None,
            timestamp_ms,
        }
    }

    #[test]
    fn nothing_is_read_before_the_imu_answers() {
        let (_feed, mut input) = imu_channel();
        assert_eq!(input.latest(), (None, None));
    }

    /// The tilt is the angle between the robot's up axis and the vertical: by the
    /// fused orientation when the IMU gives one, else by gravity in its accelerometer.
    #[test]
    fn the_tilt_is_read_from_the_orientation_else_from_gravity() {
        let at = |orientation: Option<[f64; 4]>, acceleration: Option<[f64; 3]>| ImuData {
            angular_velocity: None,
            linear_acceleration: acceleration,
            magnetic_field: None,
            orientation,
            timestamp_ms: 0,
        };
        let close = |tilt: Option<f64>, deg: f64| {
            tilt.is_some_and(|rad| (rad - deg.to_radians()).abs() < 1e-9)
        };
        let half = 3.0_f64.to_radians() / 2.0;
        // A 3 degree roll, with a yaw that must not count.
        let (yaw_s, yaw_c) = (0.4_f64).sin_cos();
        let rolled = [
            half.cos() * yaw_c,
            half.sin() * yaw_c,
            -half.sin() * yaw_s,
            half.cos() * yaw_s,
        ];
        assert!(
            close(tilt(&at(Some(rolled), Some([0.0, 0.0, 9.81]))), 3.0),
            "the orientation first"
        );
        assert!(close(tilt(&at(Some([1.0, 0.0, 0.0, 0.0]), None)), 0.0));
        let g = 9.81;
        let pitched = [
            g * 2.0_f64.to_radians().sin(),
            0.0,
            g * 2.0_f64.to_radians().cos(),
        ];
        assert!(close(tilt(&at(None, Some(pitched))), 2.0));
        assert_eq!(
            tilt(&at(None, Some([0.0, 0.0, 0.1]))),
            None,
            "no gravity to read"
        );
        assert_eq!(tilt(&at(None, None)), None);
    }

    #[test]
    fn a_reading_reaches_the_localization_and_a_silent_imu_reads_as_none() {
        let (feed, mut input) = imu_channel();
        let (safety, _feeds) = crate::safety_thread::SafetyInputs::new(1.0);
        let safety = Arc::new(safety);
        let (mut publish, mut lost) = feed.into_publishers::<StubImu>(Arc::clone(&safety));
        let mut imu = StubImu::new_6dof("imu", 50.0);
        imu.set_reading(reading(20));
        publish(&mut imu);
        assert_eq!(
            input.latest(),
            (Some(reading(20)), Some(SensorHealth::ok(20)))
        );
        assert_eq!(
            safety.imu_tilt(),
            Some(0.0),
            "level, for the brake release test"
        );

        lost();
        assert_eq!(safety.imu_tilt(), None, "a silent IMU tells no tilt");
        let (data, health) = input.latest();
        assert_eq!(data, None, "a silent IMU's last reading is not current");
        let health = health.expect("the IMU is fitted");
        assert_eq!(health.status, SensorStatus::Error);
        assert_eq!(health.last_update_ms, 20, "when it last answered");

        imu.set_reading(reading(40));
        publish(&mut imu);
        assert_eq!(
            input.latest(),
            (Some(reading(40)), Some(SensorHealth::ok(40)))
        );
    }
}
