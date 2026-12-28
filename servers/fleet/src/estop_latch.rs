//! The emergency stops the fleet raised, of itself whole or of one robot, from when each was
//! set until a person lets the robots go on.
//!
//! A stop stays in force until an administrator releases it on purpose: a robot that missed
//! it, joins later or was reset at the vehicle is stopped again. Releasing it lets the robots
//! out of their emergency stop and moves none: they stand on, and nothing is dispatched to
//! them, until an administrator resumes. Then each sets off when it finds it safe. One robot's
//! stop holds that robot alone. See ADR-088 and ADR-015.
//!
//! The stops outlive a restart and a takeover by the standby: each is a row in the fleet
//! database, read back once the database is reached, with who set, released and resumed it
//! and which robots have not been seen to go on yet. What is read back only adds stops, so a
//! row read late never releases one. Until then the fleet does not know whether a stop
//! stands, so it holds as if one did: nothing is dispatched or resumed. It sends no stop for
//! it, though: an unread latch is not a stop.
//!
//! Neither wait is silent: a latch still unread past a grace, and a change the database has
//! not taken, each stand as a fleet alarm until they end (`FleetCore::judge_estop_latch`).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::sync::watch;
use uuid::Uuid;

#[cfg(feature = "serve")]
mod store;
#[cfg(feature = "serve")]
pub use store::{await_stored, spawn_keeper};

/// Why a stop was set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LatchCause {
    /// A robot went into emergency stop and an earlier build stopped every robot
    /// for it. Kept so such a stop reads back from the fleet database; a robot's
    /// emergency stop no longer stops the others.
    RobotEmergencyStop {
        /// The robot that stopped first.
        robot_id: Uuid,
    },
    /// A solution stopped the fleet immediately.
    ImmediateStop {
        /// The solution that stopped it.
        solution: String,
    },
    /// A person stopped one robot from the fleet.
    RobotStoppedByPerson,
    /// Read back from the fleet database with a cause this build cannot read.
    Unknown,
}

impl LatchCause {
    /// The name it has in the frame and in the operations history.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::RobotEmergencyStop { .. } => "robot_emergency_stop",
            Self::ImmediateStop { .. } => "immediate_stop",
            Self::RobotStoppedByPerson => "robot_stopped_by_person",
            Self::Unknown => "unknown",
        }
    }
}

/// Which robots a stop stops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopScope {
    Fleet,
    Robot(Uuid),
}

impl StopScope {
    #[must_use]
    pub fn covers(self, robot: Uuid) -> bool {
        match self {
            Self::Fleet => true,
            Self::Robot(one) => one == robot,
        }
    }

    /// The name it has in the frame and in the operations history.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Fleet => "fleet",
            Self::Robot(_) => "robot",
        }
    }

    /// The one robot it stops; `None` where it stops all.
    #[must_use]
    pub const fn robot(self) -> Option<Uuid> {
        match self {
            Self::Fleet => None,
            Self::Robot(robot) => Some(robot),
        }
    }
}

/// What kind of actor set a stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum StopActorKind {
    Person,
    Robot,
    Equipment,
    /// Nobody said, or an earlier build kept the stop without it.
    Unknown,
}

impl StopActorKind {
    const ALL: [Self; 4] = [Self::Person, Self::Robot, Self::Equipment, Self::Unknown];

    /// The name it has in the frame, the fleet database and the operations history.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::Robot => "robot",
            Self::Equipment => "equipment",
            Self::Unknown => "unknown",
        }
    }

    /// The kind `name` names; [`Unknown`](Self::Unknown) where it is none of these.
    #[must_use]
    pub fn from_name(name: &str) -> Self {
        let mut all = Self::ALL.into_iter();
        all.find(|kind| kind.name() == name)
            .unwrap_or(Self::Unknown)
    }
}

/// Who set a stop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoppedBy {
    pub kind: StopActorKind,
    /// User id of a person.
    pub sub: Option<String>,
    pub role: Option<String>,
}

impl StoppedBy {
    #[must_use]
    pub const fn unknown() -> Self {
        Self {
            kind: StopActorKind::Unknown,
            sub: None,
            role: None,
        }
    }
}

impl From<Person> for StoppedBy {
    fn from(person: Person) -> Self {
        Self {
            kind: StopActorKind::Person,
            sub: Some(person.sub),
            role: Some(person.role),
        }
    }
}

/// A person who sets, releases or resumes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    /// Token subject.
    pub sub: String,
    /// Token role.
    pub role: String,
}

/// Who did something, and when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deed {
    pub by: Person,
    /// Wall clock, Unix ms, UTC.
    pub at_ms: u64,
}

/// One emergency stop, from when it was set until the robots are resumed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stop {
    pub id: Uuid,
    pub scope: StopScope,
    pub by: StoppedBy,
    pub cause: LatchCause,
    /// Wall clock, Unix ms, UTC.
    pub since_ms: u64,
    /// Who released it; `None` while it is in force.
    pub released: Option<Deed>,
    /// The robots of the fleet since it was set, by this run or one before; empty on a stop
    /// of one robot. Each may stand by it, also one this run has not been named yet.
    pub robots: BTreeSet<Uuid>,
    /// Its place among the stops this run knows of, from 1: the later the higher.
    number: u64,
}

/// Where the fleet stands with one robot. Each holds the number of the last stop of it, which
/// tells one stop from the next however quickly they follow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// No stop of the fleet's is about it.
    Clear,
    /// A stop is in force on it.
    Stopped(u64),
    /// Its stops are released, and it stands until the fleet resumes.
    Released(u64),
    /// The fleet resumed it, and has not seen it free of the stop yet.
    Resumed(u64),
}

impl Stage {
    /// Whether nothing is to set the robot going: it is stopped, or waits for the resume.
    #[must_use]
    pub const fn holds(self) -> bool {
        matches!(self, Self::Stopped(_) | Self::Released(_))
    }
}

/// The stops as they stand.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LatchState {
    /// The stops in force and those released that wait for the resume, oldest first.
    pub stops: Vec<Stop>,
    /// The last release.
    pub released: Option<Deed>,
    /// The last resume.
    pub resumed: Option<Deed>,
    /// The robots resumed and not seen free of the stop since, each with that stop's number.
    /// One that never comes back stays here, and holds up nobody: the next stop of it ends
    /// that, as its going on does.
    owed: BTreeMap<Uuid, u64>,
    /// The number of the last stop.
    last: u64,
}

impl LatchState {
    /// The stops in force.
    pub fn in_force(&self) -> impl Iterator<Item = &Stop> {
        self.stops.iter().filter(|stop| stop.released.is_none())
    }

    /// Whether a stop of the whole fleet is in force.
    #[must_use]
    pub fn fleet_stopped(&self) -> bool {
        self.in_force().any(|stop| stop.scope == StopScope::Fleet)
    }

    /// Whether a released stop waits for the resume.
    #[must_use]
    pub fn awaits_resume(&self) -> bool {
        self.stops.iter().any(|stop| stop.released.is_some())
    }

    /// Where the fleet stands with `robot`.
    #[must_use]
    pub fn stage_of(&self, robot: Uuid) -> Stage {
        let covering = || self.stops.iter().filter(|stop| stop.scope.covers(robot));
        let last = covering().map(|stop| stop.number).max();
        match last {
            Some(number) if covering().any(|stop| stop.released.is_none()) => {
                Stage::Stopped(number)
            }
            Some(number) => Stage::Released(number),
            None => self
                .owed
                .get(&robot)
                .map_or(Stage::Clear, |number| Stage::Resumed(*number)),
        }
    }

    /// The robots resumed and not seen free of the stop since.
    pub fn owed(&self) -> impl Iterator<Item = Uuid> {
        self.owed.keys().copied()
    }

    fn next_number(&mut self) -> u64 {
        self.last += 1;
        self.last
    }

    /// Notes that each stop of the whole fleet is one of `robots` too, and returns the change
    /// to keep, if any.
    fn reach(&mut self, robots: &BTreeSet<Uuid>) -> Option<LatchWrite> {
        let mut stops = Vec::new();
        let mut reached = BTreeSet::new();
        for stop in &mut self.stops {
            if stop.scope == StopScope::Fleet && !robots.is_subset(&stop.robots) {
                reached.extend(robots.difference(&stop.robots));
                stop.robots.extend(robots);
                stops.push(stop.id);
            }
        }
        (!stops.is_empty()).then(|| LatchWrite::Reached {
            stops,
            robots: reached.into_iter().collect(),
        })
    }
}

/// Why nothing is released.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ReleaseRefused {
    /// No stop is in force, or not the one named.
    #[error("no emergency stop is latched")]
    NotEngaged,
    /// None that this run knows of, and the stored stops are not read yet.
    #[error("the stored emergency stops are not read yet")]
    Unread,
}

/// Why the fleet is not resumed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ResumeRefused {
    /// A stop of the whole fleet is in force, or one robot's and nothing is released.
    #[error("an emergency stop is not released yet")]
    NotReleased,
    /// The stored stops are not read, so whether one is in force is not known.
    #[error("the stored emergency stops are not read yet")]
    Unread,
    #[error("no released emergency stop waits to be resumed")]
    NothingReleased,
}

/// A change to keep in the fleet database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LatchWrite {
    Stopped(Stop),
    /// These stops are those robots' too.
    Reached {
        stops: Vec<Uuid>,
        robots: Vec<Uuid>,
    },
    Released {
        stops: Vec<Uuid>,
        by: Deed,
    },
    Resumed {
        stops: Vec<Uuid>,
        by: Deed,
        /// The robots to be seen going on.
        owed: Vec<Uuid>,
    },
    /// A resumed robot was seen free of the stop.
    WentOn(Uuid),
}

/// What a person or a solution did, for the operations history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LatchAct {
    /// The stop as it is set, or with another person who stopped what it stops already.
    Stopped(Stop),
    /// The stop as it is released, with who released it.
    Released(Stop),
    Resumed(Person),
}

/// What the fleet database holds of the stops.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stored {
    /// Not resumed yet, oldest first.
    pub stops: Vec<StoredStop>,
    /// The robots resumed and not seen free of the stop since.
    pub owed: Vec<Uuid>,
    pub released: Option<Deed>,
    pub resumed: Option<Deed>,
}

/// One stop as the fleet database holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredStop {
    pub id: Uuid,
    pub scope: StopScope,
    pub by: StoppedBy,
    pub cause: LatchCause,
    pub since_ms: u64,
    pub released: Option<Deed>,
    pub robots: BTreeSet<Uuid>,
}

/// The stops, shared by the fast path, every robot actor, the tick and the REST
/// surface.
#[derive(Debug)]
pub struct EstopLatch {
    /// The stored stops are read, or there are none to read.
    read: AtomicBool,
    /// Monotonic time the fleet began waiting for the stored stops, while it
    /// waits.
    unread_since: Mutex<Option<Instant>>,
    /// The last write of a change failed and none has gone in since: a restart
    /// now would not see it.
    not_kept: AtomicBool,
    state: Mutex<LatchState>,
    /// The robots of the fleet: whom a stop of the whole fleet stops.
    robots: Mutex<BTreeSet<Uuid>>,
    /// Every change of this run not kept yet, oldest first, each with its number:
    /// a release made while the database was away is not lost under the stop that
    /// followed it.
    unkept: Mutex<VecDeque<(u64, LatchWrite)>>,
    /// What was done and is not in the operations history yet, oldest first.
    acts: Mutex<Vec<LatchAct>>,
    /// The number of the last change of this run.
    changed: watch::Sender<u64>,
}

impl Default for EstopLatch {
    fn default() -> Self {
        Self {
            read: AtomicBool::new(true),
            unread_since: Mutex::new(None),
            not_kept: AtomicBool::new(false),
            state: Mutex::default(),
            robots: Mutex::default(),
            unkept: Mutex::default(),
            acts: Mutex::default(),
            changed: watch::channel(0).0,
        }
    }
}

impl EstopLatch {
    /// Whether a stop is in force, on the fleet or on one robot.
    #[must_use]
    pub fn is_engaged(&self) -> bool {
        self.lock().in_force().next().is_some()
    }

    /// Whether dispatch and resume wait for the whole fleet: a stop of all of it is
    /// in force or waits for the resume, or the stored ones are not read yet.
    #[must_use]
    pub fn holds(&self) -> bool {
        let all = |stop: &Stop| stop.scope == StopScope::Fleet;
        self.is_unread() || self.lock().stops.iter().any(all)
    }

    /// Whether dispatch and resume wait for `robot`.
    #[must_use]
    pub fn holds_robot(&self, robot: Uuid) -> bool {
        self.is_unread() || self.stage_of(robot).holds()
    }

    /// See [`LatchState::stage_of`].
    #[must_use]
    pub fn stage_of(&self, robot: Uuid) -> Stage {
        self.lock().stage_of(robot)
    }

    /// Whether stored stops are still to be read.
    #[must_use]
    pub fn is_unread(&self) -> bool {
        !self.read.load(Ordering::Acquire)
    }

    /// How long the fleet has waited for the stored stops, while it waits.
    #[must_use]
    pub fn unread_for(&self) -> Option<Duration> {
        if !self.is_unread() {
            return None;
        }
        lock(&self.unread_since).map(crate::clock::since)
    }

    /// Whether a change is not in the fleet database because its last write failed.
    #[must_use]
    pub fn is_not_kept(&self) -> bool {
        self.not_kept.load(Ordering::Acquire)
    }

    /// Marks stored stops as still to be read. Called before the fleet starts
    /// work, so its first tick already holds.
    pub fn await_stored(&self) {
        lock(&self.unread_since).get_or_insert_with(crate::clock::now);
        self.read.store(false, Ordering::Release);
    }

    /// The stops as they stand.
    #[must_use]
    pub fn state(&self) -> LatchState {
        self.lock().clone()
    }

    /// Notes that `robot` is one of the fleet's.
    pub fn add_robot(&self, robot: Uuid) {
        let mut state = self.lock();
        lock(&self.robots).insert(robot);
        if let Some(reached) = state.reach(&BTreeSet::from([robot])) {
            self.keep(reached);
        }
    }

    /// Whether `robot` is one of the fleet's.
    #[must_use]
    pub fn has_robot(&self, robot: Uuid) -> bool {
        lock(&self.robots).contains(&robot)
    }

    /// Sets a stop, and returns its id and whether it is new: one of the same scope in
    /// force already stands as it is, with its first cause. Another person who stops it is
    /// told to the history with that stop.
    pub fn stop(&self, scope: StopScope, cause: LatchCause, by: StoppedBy) -> (Uuid, bool) {
        let mut state = self.lock();
        let same = state.in_force().find(|stop| stop.scope == scope);
        if let Some(stop) = same {
            if by.kind == StopActorKind::Person && by != stop.by {
                let joined = Stop {
                    by,
                    cause,
                    ..stop.clone()
                };
                lock(&self.acts).push(LatchAct::Stopped(joined));
            }
            return (stop.id, false);
        }
        let robots = match scope {
            StopScope::Fleet => lock(&self.robots).clone(),
            StopScope::Robot(_) => BTreeSet::new(),
        };
        let stop = Stop {
            id: Uuid::new_v4(),
            scope,
            by,
            cause,
            since_ms: now_ms(),
            released: None,
            robots,
            number: state.next_number(),
        };
        let id = stop.id;
        state.owed.retain(|robot, _| !scope.covers(*robot));
        state.stops.push(stop.clone());
        lock(&self.acts).push(LatchAct::Stopped(stop.clone()));
        self.keep(LatchWrite::Stopped(stop));
        (id, true)
    }

    /// Releases the stop `id`, or every one in force where none is named, on a person's
    /// explicit act. Nobody moves for it.
    ///
    /// # Errors
    /// Why not: see [`ReleaseRefused`].
    pub fn release(&self, id: Option<Uuid>, by: Person) -> Result<(), ReleaseRefused> {
        let mut state = self.lock();
        let deed = Deed {
            by,
            at_ms: now_ms(),
        };
        let mut stops = Vec::new();
        for stop in &mut state.stops {
            if stop.released.is_none() && id.is_none_or(|id| id == stop.id) {
                stop.released = Some(deed.clone());
                stops.push(stop.id);
                lock(&self.acts).push(LatchAct::Released(stop.clone()));
            }
        }
        if stops.is_empty() {
            return Err(if self.is_unread() {
                ReleaseRefused::Unread
            } else {
                ReleaseRefused::NotEngaged
            });
        }
        state.released = Some(deed.clone());
        self.keep(LatchWrite::Released { stops, by: deed });
        Ok(())
    }

    /// Lets the robots of every released stop go on, on a person's explicit act. A robot
    /// whose own stop is still in force stands on, and keeps nobody else from going. One the
    /// fleet has not been named yet goes on once it comes, if it stands by one of them.
    ///
    /// # Errors
    /// Why not: see [`ResumeRefused`].
    pub fn resume(&self, by: Person) -> Result<(), ResumeRefused> {
        let mut state = self.lock();
        if self.is_unread() {
            return Err(ResumeRefused::Unread);
        }
        if state.fleet_stopped() || !state.awaits_resume() {
            return Err(if state.stops.is_empty() {
                ResumeRefused::NothingReleased
            } else {
                ResumeRefused::NotReleased
            });
        }
        let mut robots = lock(&self.robots).clone();
        for stop in &state.stops {
            robots.extend(&stop.robots);
            robots.extend(stop.scope.robot());
        }
        let mut owed = Vec::new();
        for robot in robots {
            if let Stage::Released(number) = state.stage_of(robot) {
                state.owed.insert(robot, number);
                owed.push(robot);
            }
        }
        let released = state.stops.extract_if(.., |stop| stop.released.is_some());
        let stops = released.map(|stop| stop.id).collect();
        let deed = Deed {
            by,
            at_ms: now_ms(),
        };
        state.resumed = Some(deed.clone());
        lock(&self.acts).push(LatchAct::Resumed(deed.by.clone()));
        self.keep(LatchWrite::Resumed {
            stops,
            by: deed,
            owed,
        });
        Ok(())
    }

    /// Notes that `robot`, resumed from the stop `number`, was seen free of it: another it
    /// reports from now on is not the fleet's.
    pub fn went_on(&self, robot: Uuid, number: u64) {
        let mut state = self.lock();
        if state.stage_of(robot) == Stage::Resumed(number) {
            state.owed.remove(&robot);
            self.keep(LatchWrite::WentOn(robot));
        }
    }

    /// Adds what the fleet database holds. It takes nothing back: a stop set or released in
    /// this run stays as it is.
    pub fn restore(&self, stored: Stored) {
        let mut state = self.lock();
        let mut earlier = Vec::new();
        for stop in stored.stops {
            if state.stops.iter().any(|known| known.id == stop.id) {
                continue;
            }
            let number = state.next_number();
            earlier.push(Stop {
                id: stop.id,
                scope: stop.scope,
                by: stop.by,
                cause: stop.cause,
                since_ms: stop.since_ms,
                released: stop.released,
                robots: stop.robots,
                number,
            });
        }
        earlier.append(&mut state.stops);
        state.stops = earlier;
        let robots = lock(&self.robots).clone();
        if let Some(reached) = state.reach(&robots) {
            self.keep(reached);
        }
        for robot in stored.owed {
            let number = state.next_number();
            state.owed.entry(robot).or_insert(number);
        }
        state.released = state.released.take().or(stored.released);
        state.resumed = state.resumed.take().or(stored.resumed);
    }

    /// The stored stops are read: applied by [`restore`](Self::restore). Dispatch no
    /// longer waits on them.
    pub fn mark_read(&self) {
        self.read.store(true, Ordering::Release);
        *lock(&self.unread_since) = None;
    }

    /// Records whether the last write of a change went in.
    pub fn note_saved(&self, saved: bool) {
        self.not_kept.store(!saved, Ordering::Release);
    }

    /// Ticks once per change: for the writer that keeps them, and for the robots' actors.
    #[must_use]
    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.changed.subscribe()
    }

    /// The oldest change not kept yet, with its number.
    #[must_use]
    pub fn next_unkept(&self) -> Option<(u64, LatchWrite)> {
        lock(&self.unkept).front().cloned()
    }

    /// The oldest change not kept yet, numbered `number`, is kept now.
    pub fn kept(&self, number: u64) {
        lock(&self.unkept).pop_front_if(|(oldest, _)| *oldest == number);
    }

    /// Hands over what was done since the last call, for the operations history.
    #[must_use]
    pub fn take_acts(&self) -> Vec<LatchAct> {
        std::mem::take(&mut lock(&self.acts))
    }

    /// Queues `write` for the writer. Called under the state lock, so the queue keeps
    /// the order of the changes.
    fn keep(&self, write: LatchWrite) {
        let number = *self.changed.borrow() + 1;
        lock(&self.unkept).push_back((number, write));
        self.changed.send_replace(number);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, LatchState> {
        lock(&self.state)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn now_ms() -> u64 {
    u64::try_from(crate::clock::wall_ms()).unwrap_or(0)
}

#[cfg(test)]
mod tests;
