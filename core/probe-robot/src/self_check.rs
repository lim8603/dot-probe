//! What the robot checks of itself at set times, and how far it has got.
//!
//! The robot checks itself as it starts and, on a model that asks for it, after a
//! charge before it leaves the charger. A check is a list of steps in the order the
//! robot runs them. A model lists only the steps it runs: a step it does not run is
//! absent, never shown as skipped.
//!
//! The loops that judge a check publish it every cycle, so every value here is `Copy`
//! and of fixed size and building one never allocates. Names, such as those of the
//! devices a step waits for, are looked up off those loops.
//!
//! What fails, or cannot be confirmed, raises its alarm as it would anyway; a step
//! carries that alarm's code only to say which step raised it. The alarms are what
//! grade and clear, not the check. See ADR-090.

use crate::alarm::AlarmCode;

/// When a check runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckOccasion {
    /// As the robot starts: a new process checks again from the beginning.
    Boot,
    /// After a charge, on the charger, before the robot leaves it or stays there.
    AfterCharge,
}

/// What a step checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckItem {
    /// Every fitted device's first answer.
    DevicesAnswer,
    /// The protective-stop device's own test.
    SafetySelfTest,
    /// The main contactor seen open since the robot started.
    MainContactorOpen,
    /// The brakes reported held by their release switches.
    BrakeHold,
    /// The brakes released and held again.
    BrakeReleaseTest,
    /// The localization's first pose.
    FirstPose,
    /// The charge contactor read open, its auxiliary contact agreeing, after a charge.
    ChargeContactorOpen,
    /// Each steering wheel turned either way and back as asked, its switches
    /// agreeing, after a charge.
    SteerDirection,
}

/// How many steps a check can hold: one for each [`CheckItem`].
pub const MAX_CHECK_STEPS: usize = 8;

/// Where a step stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepState {
    /// Not started: it waits for the steps before it.
    Waiting,
    Running,
    Passed,
    /// It could not be done, or its outcome was not seen.
    Unconfirmed,
    Failed,
}

/// Devices a step names, one bit for each device the robot watches, by its place
/// among them. The robot watches at most [`DeviceSet::PLACES`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DeviceSet(u16);

impl DeviceSet {
    pub const NONE: Self = Self(0);

    /// How many devices it can tell apart.
    pub const PLACES: usize = u16::BITS as usize;

    /// The set with the device at `place` added. A place past the last adds nothing.
    #[must_use]
    pub const fn with(self, place: usize) -> Self {
        if place < Self::PLACES {
            Self(self.0 | (1 << place))
        } else {
            self
        }
    }

    #[must_use]
    pub const fn contains(self, place: usize) -> bool {
        place < Self::PLACES && self.0 & (1 << place) != 0
    }

    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The places in the set, lowest first.
    pub fn places(self) -> impl Iterator<Item = usize> {
        (0..Self::PLACES).filter(move |&place| self.contains(place))
    }
}

/// One step of a check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheckStep {
    pub item: CheckItem,
    pub state: StepState,
    /// The alarm the step raised, when it failed or could not be confirmed.
    pub code: Option<AlarmCode>,
    /// The devices that have not answered yet, for [`CheckItem::DevicesAnswer`].
    pub waiting_for: DeviceSet,
    /// How long the step has run, in ms, while it runs against a time.
    pub elapsed_ms: Option<u32>,
    /// How long it may run before it ends otherwise, in ms. A running step past it
    /// is one that goes on waiting, as the search for the first pose does.
    pub limit_ms: Option<u32>,
}

impl CheckStep {
    /// A step of `item` at `state`, naming no alarm, no device and no time.
    #[must_use]
    pub const fn new(item: CheckItem, state: StepState) -> Self {
        Self {
            item,
            state,
            code: None,
            waiting_for: DeviceSet::NONE,
            elapsed_ms: None,
            limit_ms: None,
        }
    }

    /// The step naming `code` as the alarm it raised.
    #[must_use]
    pub const fn raised(self, code: AlarmCode) -> Self {
        Self {
            code: Some(code),
            ..self
        }
    }

    /// The step waiting for `devices`.
    #[must_use]
    pub const fn waiting_for(self, devices: DeviceSet) -> Self {
        Self {
            waiting_for: devices,
            ..self
        }
    }

    /// The step having run `elapsed_ms` of `limit_ms`. Lengths past `u32` read as its
    /// largest value.
    #[must_use]
    pub fn timed(self, elapsed_ms: u64, limit_ms: u64) -> Self {
        let clamp = |ms: u64| u32::try_from(ms).unwrap_or(u32::MAX);
        Self {
            elapsed_ms: Some(clamp(elapsed_ms)),
            limit_ms: Some(clamp(limit_ms)),
            ..self
        }
    }
}

/// A check: the one running, or the last one finished, which stands until the next
/// one starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelfCheck {
    pub occasion: CheckOccasion,
    /// `false` while it runs.
    pub finished: bool,
    steps: [CheckStep; MAX_CHECK_STEPS],
    len: usize,
}

impl SelfCheck {
    /// A check at `occasion` with no steps yet, running.
    #[must_use]
    pub const fn new(occasion: CheckOccasion) -> Self {
        Self {
            occasion,
            finished: false,
            steps: [CheckStep::new(CheckItem::DevicesAnswer, StepState::Waiting); MAX_CHECK_STEPS],
            len: 0,
        }
    }

    /// Adds `step` after the others. A check holds each item once, so a full one
    /// cannot be added to; the step is dropped then.
    pub fn push(&mut self, step: CheckStep) {
        debug_assert!(self.len < MAX_CHECK_STEPS, "a check holds each item once");
        if let Some(slot) = self.steps.get_mut(self.len) {
            *slot = step;
            self.len += 1;
        }
    }

    /// The steps, in the order the robot runs them.
    #[must_use]
    pub fn steps(&self) -> &[CheckStep] {
        &self.steps[..self.len]
    }

    /// The step of `item`, if the check has one.
    #[must_use]
    pub fn step(&self, item: CheckItem) -> Option<&CheckStep> {
        self.steps().iter().find(|step| step.item == item)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alarm::codes;

    #[test]
    fn steps_keep_the_order_they_were_added_in() {
        let mut check = SelfCheck::new(CheckOccasion::Boot);
        check.push(CheckStep::new(CheckItem::DevicesAnswer, StepState::Passed));
        check.push(
            CheckStep::new(CheckItem::BrakeHold, StepState::Failed)
                .raised(codes::BRAKE_ENGAGE_TIMEOUT),
        );
        let items: Vec<_> = check.steps().iter().map(|s| s.item).collect();
        assert_eq!(items, [CheckItem::DevicesAnswer, CheckItem::BrakeHold]);
        assert_eq!(
            check.step(CheckItem::BrakeHold).and_then(|s| s.code),
            Some(codes::BRAKE_ENGAGE_TIMEOUT)
        );
        assert!(check.step(CheckItem::FirstPose).is_none());
    }

    #[test]
    fn a_device_set_names_its_places() {
        let set = DeviceSet::NONE.with(0).with(5).with(15).with(16);
        assert_eq!(set.places().collect::<Vec<_>>(), [0, 5, 15]);
        assert!(!set.contains(16), "a place past the last is not held");
        assert!(DeviceSet::NONE.is_empty());
    }

    #[test]
    fn a_time_past_u32_reads_as_its_largest_value() {
        let step = CheckStep::new(CheckItem::FirstPose, StepState::Running).timed(u64::MAX, 30_000);
        assert_eq!(step.elapsed_ms, Some(u32::MAX));
        assert_eq!(step.limit_ms, Some(30_000));
    }
}
