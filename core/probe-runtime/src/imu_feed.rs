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
    pub(crate) fn into_publishers<D: ImuPort>(
        self,
    ) -> (
        impl FnMut(&mut D) + Send + 'static,
        impl FnMut() + Send + 'static,
    ) {
        let Self { mut tx, silent } = self;
        let lost = Arc::clone(&silent);
        (
            move |imu: &mut D| {
                tx.send_latest(ImuSample {
                    data: imu.latest_reading().copied(),
                    health: imu.health(),
                });
                // After the reading: a reader between the two sees the new reading
                // as silent for one cycle, never an old one as current.
                silent.store(false, Ordering::Release);
            },
            move || lost.store(true, Ordering::Release),
        )
    }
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

    #[test]
    fn a_reading_reaches_the_localization_and_a_silent_imu_reads_as_none() {
        let (feed, mut input) = imu_channel();
        let (mut publish, mut lost) = feed.into_publishers::<StubImu>();
        let mut imu = StubImu::new_6dof("imu", 50.0);
        imu.set_reading(reading(20));
        publish(&mut imu);
        assert_eq!(
            input.latest(),
            (Some(reading(20)), Some(SensorHealth::ok(20)))
        );

        lost();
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
