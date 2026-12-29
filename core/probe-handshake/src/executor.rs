//! The state machine that runs one handshake.
//!
//! [`Executor::step`] is called on every cycle with what the robot knows now and
//! returns what it should be doing: the PIO peer and lines, the drive and transfer
//! orders, and whether the payload is moving. It never blocks, reads no clock and
//! owns no device, so the robot server and a simulated robot drive it alike.
//!
//! # Where a handshake stands
//!
//! - **Before the transfer** a failure is not dangerous: the robot backs out to the
//!   entry node with its lines held, drops them, waits for the equipment to drop
//!   its own, and either starts again from step 1 (a retry) or reports the failure.
//!   Dropping the lines inside the equipment would re-arm a muted light curtain
//!   around the robot, which is why the way out comes first, from wherever the
//!   docking got to. Only a failure the docking caused is retried, and only while
//!   both load sensors still read as they started.
//! - **During the transfer** (either side's load sensor has left its starting
//!   state) a failure is an emergency: the executor reports a transfer fault for
//!   the safety path to latch and holds everything as it is for people to sort out.
//!   The equipment's material signal answers late, so a failure once the transfer
//!   device has run, both sensors still at their start, first stops the device
//!   and waits [`MOVE_SETTLE_MS`] with the lines held: a sensor that leaves its
//!   start meanwhile makes it a failure during the transfer, and only both still
//!   at their start after the wait make it one before.
//! - **After the transfer** the payload has arrived; a failure is reported, with
//!   the lines held while the robot is still docked.
//!
//! # Begun in the dock
//!
//! A pick or drop done over finds the robot docked where the one before left it
//! ([`Executor::come_out_first`]). With its lines down it puts its transfer device back
//! to where it drives in with it, drives out to the entry node and begins at step 1 from
//! there. It does so only while the load sensors read as before a transfer: a payload
//! seen anywhere else may hang between the robot and the equipment, and driving would
//! drag it. A sensor that cannot be read holds it only where whoever carries the run out
//! knows of a payload that may hang there ([`Executor::hold_in_dock`]). The run then ends
//! where the robot stands ([`Event::PayloadAstray`]), and so does one whose device does not
//! get back.
//!
//! # Followed on in the dock
//!
//! A pick or drop that another follows at the same port may leave the robot docked
//! ([`Executor::stay_docked`]): the drive out is left out, and the run goes on through the
//! steps after it. The one that follows begins where the robot stands
//! ([`Executor::start_docked`]), from the first step and with no drive in. One that fails
//! before its payload moves comes out of the dock as any other does, unless a payload may
//! hang there ([`Executor::hold_in_dock`]).
//!
//! # Begun midway
//!
//! A pick or drop may also be finished from where its payload stopped, part way between
//! the robot and the equipment, for a person who says that it did
//! ([`Executor::finish_midway`]). The robot, docked, runs every step from the first
//! without going in, its payload counted as moving from the start: any failure is one
//! during the transfer, and none is retried. The load sensors are not asked where the
//! payload starts; where it ends they tell as ever. The payload is not reported moving
//! until the link is up, as there is no link to lose before.
//!
//! # The robot out of automatic
//!
//! The robot drives only on automatic, and a switch turned away for a while ends no
//! work: a drive in, out or through waits for automatic, the step's clock stopped, and
//! so does the first step past the docking.
//!
//! The drive into the dock and the one backing out of it are ordered all the same, and
//! whoever carries them out waits: it knows whether the robot has to move for them at
//! all, and one still at the entry node backs out by staying there.
//!
//! From the step past the docking until the payload has arrived the equipment may be
//! moving it, so:
//!
//! - **People turning the switch** ([`Mode::People`]) make an operating error: every
//!   motor of the robot follows their input from then on, and it cannot finish the
//!   transfer. It stops its device and raises its error signal at once, over the
//!   lines it holds, for the equipment to stop by, and the run ends as a failure
//!   during the transfer, whatever the load sensors read. So does one that waits to
//!   tell whether a transfer that failed moved the payload.
//! - **Where the protocol lets them finish it** ([`Plan::waits_for_people`]) the robot
//!   stops its device and holds its lines with no error signal while they move the
//!   payload. Back on automatic within the step's time, which runs on, with its load
//!   sensor and its device where the transfer was to leave them, the run goes on
//!   without its device. Back with anything less, or not back in time, it is the
//!   operating error above.
//! - **A switch that cannot be read** ([`Mode::Unknown`]) is nobody's hand on the
//!   robot: the transfer goes on to its end.
//!
//! Once the payload has arrived they may still move it while the robot stands docked: a
//! drive out ordered before they took it over is let go, and back on automatic the robot
//! stays, as with a payload astray, where a load sensor sees the payload gone back.
//!
//! A charge ends on people's hands as [`Executor::stop_charge_for_people`] says. See
//! ADR-018 and ADR-085.
//!
//! The executor stops nothing itself: it only says the payload is moving, and the
//! safety thread, which watches the PIO link at its own rate, stops the robot when
//! the link drops in that window.
//!
//! # The robot's error signal
//!
//! The robot shows its error, over the lines it holds, while it is in an emergency stop
//! and once its run halts for people: standing in the dock or a door it cannot leave by
//! itself, or with the payload moved. A run that backs out, waits to tell whether the
//! payload moved, or ends at the entry node shows none, as the robot sees to that by
//! itself. See ADR-085.
//!
//! # Answers
//!
//! Equipment answers late: right after the robot's lines change, it still shows
//! its answer to the lines before. So a step counts as answered only on a sample
//! read after the robot's lines for it were written ([`Inputs::pio_current`]),
//! and only once [`ANSWER_ROUND_TRIP_MS`] has passed since the first such sample,
//! the time equipment takes to act on what it reads
//! ([`Executor::with_answer_round_trip_ms`]). The answer is then a sample read
//! after that time ([`Inputs::pio_read`]): one read before it and seen again later
//! still shows the equipment before it acted. The equipment's error and pause,
//! which it raises of its own accord, count at once. See ADR-108.
//!
//! # A charge
//!
//! A run's first step at a charger waits, besides what the protocol lists, for
//! the charger's output off and the robot's charge contactor open: the run may begin with the robot already at the charger, and nothing of
//! an earlier charge it lost may be left live. A contactor found closed stays
//! closed until the charger's output is off, as every charge opens it.
//!
//! The robot's charge contactor closes once the charger's contacts touch the robot
//! and before power is asked for, and opens once the charger's output is off,
//! before the robot asks to be released. Once the
//! contacts have touched, every end goes the same way out, whether the charger
//! finished, the charge was stopped early ([`Executor::stop_charge`]) or a step
//! failed: the robot drops its request for power, opens the contactor once the
//! output is off (or the disconnecting step's time has run out), asks to be
//! released and leaves only once the charger lets it. A step of that way out that
//! fails leaves the robot where it stands for people. Before the contacts touch, a
//! stop or a failure backs out as before a transfer. A robot that people moved off
//! the charger ([`Executor::moved_off`]) ends at once instead: the contacts are
//! already apart, and nothing drives. See ADR-085.
//!
//! # A door
//!
//! A run that moves no payload and charges nothing passes a door on the robot's
//! route. The steps before its pass run at the node before the door, the pass
//! drives through, and the steps after run at the node past it. Where the robot
//! stands decides how a failure ends, never by backing out:
//!
//! - **Before the door** nothing has moved: the robot drops its lines there,
//!   waits for the door to drop its own, and starts again or reports the failure.
//! - **In the door** the lines stay up whatever happens, or the door would close
//!   on the robot. A door seen not open while the robot drives through says so
//!   ([`Outputs::door_shut`]) for the robot to stand still until it opens again;
//!   a pass that fails or outlasts its time halts the run there for people.
//! - **Past the door** the robot is clear of it: a door that will not close is
//!   reported, the lines drop and the robot goes on.
//!
//! A run called off before its pass ([`Executor::call_off_door`]) asks the door
//! closed again from where the robot stands, if it saw the door open, and else
//! just drops its lines; one called off while passing or past goes on to its
//! end, as the robot must not stop inside the door. See ADR-085.
//!
//! # Equipment that trades no signals
//!
//! A plan with no PIO peer runs against equipment that never answers, such as a
//! plain rack: every step is answered as soon as the robot's own action is done,
//! and the upstream's word, or the robot's own payload sensors, stand in for the
//! equipment's. Only the robot's load sensor tells that the payload moves, and
//! nothing watches a link while it does. A sensor that finds no payload to pick or
//! the place to drop on taken fails the run before the payload moves: found from
//! the entry node, the robot never went in. See ADR-085.

use probe_device::{PioLink, PioPeer, PioSample};

use crate::plan::{Direction, Plan, PlanError, Step, StepAction};

/// Where the handshake stood when it failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// No payload has moved.
    Before,
    /// The payload is moving.
    During,
    /// The payload has arrived.
    After,
}

/// Why the handshake failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// A step timed out with nothing heard from the equipment: no link, or every
    /// line low.
    NoSignal,
    /// A step timed out while the equipment was talking but not as the step waits.
    EquipmentDelay,
    /// The robot docked outside its tolerance.
    PoseTolerance,
    /// The equipment raised its error signal.
    Interlock,
    /// The robot's own drive or transfer device failed.
    RobotAction,
    /// The equipment asked to move the payload the other way than the task.
    DirectionMismatch,
    /// People moved the robot off the charger while its contacts touched.
    MovedOff,
    /// The lift stood short of the height to work the port at.
    LiftHeight,
    /// The robot's sensors found no payload to pick, before it was lifted.
    PayloadAbsent,
    /// The robot's sensors found the place to drop on taken, before the drop.
    PlaceOccupied,
    /// After the transfer, the robot's payload sensor says otherwise than the
    /// order: a pick left it empty, or a drop left the payload on it.
    LoadMismatch,
}

/// Where the payload is, as the sensors tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Payload {
    /// The robot's own load sensor reads loaded.
    Robot,
    /// The robot reads empty and the equipment reports its material.
    Equipment,
    /// The sensors cannot tell: no load sensor, no link, or the two disagree.
    Unknown,
}

/// A failed handshake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Failure {
    /// Where it stood.
    pub phase: Phase,
    /// The step it failed in, 0-based, a branch's steps numbered on from the shared.
    pub step: u16,
    /// The branch it had taken, if any.
    pub branch: Option<u16>,
    /// Why.
    pub cause: Cause,
    /// Retries already spent.
    pub retries_used: u8,
    /// Where the payload is.
    pub payload: Payload,
}

/// Where a drive order sends the robot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveTo {
    /// Along the entry link into the contact node.
    Dock,
    /// Back out to the entry node, where the handshake started.
    EntryNode,
    /// Along the route through the door, to the node past it.
    Pass,
}

/// What a transfer order asks of the transfer device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferCommand {
    /// Run until the robot's own load sensor reads its goal.
    Run,
    /// Stop now.
    Stop,
    /// Go back to where the robot drives into the dock with it, and stand still there.
    Home,
}

/// An order with the id its reports answer to. A new order gets a new id, so a
/// report about an earlier order is never taken for this one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Order<K> {
    /// Unique within one executor.
    pub id: u32,
    /// What is ordered.
    pub kind: K,
}

/// How a drive or transfer order failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionFailure {
    /// The robot docked outside its tolerance.
    PoseTolerance,
    /// The robot could not carry the order out.
    Blocked,
    /// The lift stood short of the height to work the port at.
    LiftHeight,
    /// No payload to pick, found before it was lifted.
    PayloadAbsent,
    /// The place to drop on is taken, found before the drop.
    PlaceOccupied,
    /// After the transfer, the payload sensor says otherwise than the order.
    LoadMismatch,
}

impl ActionFailure {
    /// What the handshake reports for a drive that failed so.
    fn cause(self) -> Cause {
        match self {
            Self::PoseTolerance => Cause::PoseTolerance,
            Self::Blocked => Cause::RobotAction,
            Self::LiftHeight => Cause::LiftHeight,
            Self::PayloadAbsent => Cause::PayloadAbsent,
            Self::PlaceOccupied => Cause::PlaceOccupied,
            Self::LoadMismatch => Cause::LoadMismatch,
        }
    }
}

/// How far an order has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    /// Under way.
    Running,
    /// Carried out.
    Done,
    /// Given up.
    Failed(ActionFailure),
}

/// A report about the order with `id`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Report {
    /// The order this report is about.
    pub id: u32,
    /// How far it has got.
    pub progress: Progress,
}

/// Who moves the robot, as its operating switch reads. See ADR-018.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// The robot itself.
    Automatic,
    /// People: every motor of it follows their input, and no drive or transfer of the
    /// robot's own goes on.
    People,
    /// The switch cannot be read. Nobody is known to have taken the robot over, and it
    /// starts no drive.
    Unknown,
}

/// What the robot knows on one cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is a separate fact the robot senses"
)]
pub struct Inputs {
    /// Monotonic time, in ms.
    pub now_ms: u64,
    /// The PIO module's latest sample, or `None` when it has fallen silent.
    pub pio: Option<PioSample>,
    /// The sample was read after the lines the executor last returned were
    /// written. Until it is, the sample shows the equipment's answer to the lines
    /// before. A caller that reads the equipment's answer to the very lines it
    /// gives says `true`.
    pub pio_current: bool,
    /// Which of the PIO module's reads the sample came from: a count that moves on
    /// with every read, so a sample that keeps it is the same one seen again.
    pub pio_read: u64,
    /// The robot's own load sensor, or `None` when the robot has none.
    pub own_load: Option<bool>,
    /// The latest report about a drive order.
    pub drive: Option<Report>,
    /// The latest report about a transfer order.
    pub transfer: Option<Report>,
    /// The transfer device stands where a transfer of this run leaves it, as its own
    /// height sensor tells; `true` for a device with nothing to read. Asked where a
    /// person moved the payload, the device having reported nothing.
    pub device_at_goal: bool,
    /// The robot stands where a docking leaves it, as far as anything tells: `false` for
    /// one people moved since. Asked before the payload may move.
    pub docked: bool,
    /// The robot is stopped until a person clears it: in an emergency stop, or for a
    /// critical fault.
    pub full_stop: bool,
    /// Who moves the robot.
    pub mode: Mode,
    /// The robot's charge contactor reads closed (`true`) or open; `None` when the
    /// robot has none.
    pub charge_contactor: Option<bool>,
}

/// What the robot should be doing after one cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is a separate word to a separate part of the robot"
)]
pub struct Outputs {
    /// The PIO peer to talk to.
    pub peer: Option<PioPeer>,
    /// The robot's lines, as wired.
    pub lines: u8,
    /// The drive order in force.
    pub drive: Option<Order<DriveTo>>,
    /// The transfer order in force.
    pub transfer: Option<Order<TransferCommand>>,
    /// The payload is moving: the safety thread stops the robot if the PIO link drops.
    pub transferring: bool,
    /// The step the handshake is in.
    pub step: Option<u16>,
    /// What the robot does in that step, for choosing the scanner's field set.
    pub action: Option<StepAction>,
    /// Asks for the robot's charge contactor closed.
    pub charge: bool,
    /// The charger's contacts may be out against the robot: from their touch until
    /// the robot leaves on the charger's release, or for good once the run halts
    /// there. Nothing may move the robot meanwhile.
    pub at_charger: bool,
    /// The equipment pauses the step under way.
    pub paused: bool,
    /// The run stands where it drives out or ends, the charger done with the
    /// robot, and only [`Executor::hold_departure`] keeps it there.
    pub departing: bool,
    /// The robot drives through a door that does not show what the pass waits
    /// for: it must stand still where it is until the door does again. A door
    /// that cannot be heard does not count, as silence is no sign it closes.
    pub door_shut: bool,
    /// The robot's charge contactor stays closed past the time it was given for
    /// the charger's output to read off: opening it under power would arc, so the
    /// robot stands at the charger until the output reads off. Raised while it
    /// lasts, so people see to a charger that does not stop. See ADR-108.
    pub charger_live: bool,
}

/// How long equipment takes to act on the robot's lines, in ms: a step's answer
/// counts only on a sample read this long after the first sample read after its
/// lines were written.
/// Two cycles of a PIO module at 50 Hz, a starting value for every port until sites
/// tell what theirs need. See ADR-108.
// TODO: take each port's own round trip once the fleet sends one.
pub const ANSWER_ROUND_TRIP_MS: u64 = 40;

/// How long a run that failed once the transfer device ran, both load sensors
/// still at their start, waits with the device stopped and the lines held before
/// it takes the payload as unmoved, in ms. Long enough for the slowest material
/// signal to show a payload that did move: the wait comes only on a failure, so
/// it costs little and backing out with the payload between the robot and the
/// equipment costs much. See ADR-108.
pub const MOVE_SETTLE_MS: u64 = 1_000;

/// How long one pause of the equipment may hold a step up, in ms: past it the step
/// times out as on its own clock, with the equipment's delay for its cause. The
/// limit at a port whose protocol copy names none of its own
/// ([`Plan::pause_limit_ms`]). See ADR-085.
pub const PAUSE_LIMIT_MS: u64 = 300_000;

/// Something that happened on a cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// A step began.
    StepEntered(u16),
    /// A failure before the transfer is being retried from step 1.
    Retrying {
        /// Retries spent, this one included.
        attempt: u8,
    },
    /// The payload was moving when the handshake failed: an emergency.
    TransferFault(Cause),
    /// Asked to come out of the dock first, the robot found the payload elsewhere than
    /// where the transfer starts from, and stays. So it does where people had it after its
    /// transfer and left the payload elsewhere than the transfer took it.
    PayloadAstray,
    /// People had the robot after its transfer and left its transfer device elsewhere than
    /// the transfer did: the robot stays in the dock.
    DeviceAstray,
    /// A step outlasted its time, numbered as a failure numbers its step: waiting
    /// for the link, in the step, opening a charge contactor, backing out of the
    /// dock, or waiting for the equipment's lines to drop at the end. Each is that
    /// step's own alarm. See ADR-085.
    TimedOut(u16),
    /// The handshake is over.
    Finished(Result<(), Failure>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// Waiting for the PIO link, since the given time.
    Connect { since: u64 },
    /// Coming out of the dock the run began in, since the given time, the lines down.
    ComeOut { stage: ComingOut, since: u64 },
    /// In a step.
    Run {
        index: usize,
        entered: u64,
        /// Time the equipment held its pause, already over.
        paused_ms: u64,
        /// When the pause in progress began.
        pause_from: Option<u64>,
        /// The step's action has been ordered.
        acted: bool,
    },
    /// Driving back to the entry node with the lines held, after a failure before
    /// the transfer or a charge stopped before the charger's contacts touched.
    Retreat {
        failure: Failure,
        then: Then,
        since: u64,
    },
    /// At the entry node with the lines down, waiting for the equipment's.
    AllOff {
        failure: Failure,
        then: Then,
        since: u64,
    },
    /// A charge ending with the request for power dropped, waiting to open the
    /// charge contactor before going on from the step after the disconnecting one.
    /// `let_go` is when the contactor was asked open, once the output read off.
    WindDown { since: u64, let_go: Option<u64> },
    /// Step `index` failed for `cause` once the transfer device ran, both load
    /// sensors still at their start: the device is stopped and the lines held
    /// until a sensor leaves its start or [`MOVE_SETTLE_MS`] passes.
    Settle {
        index: usize,
        cause: Cause,
        since: u64,
    },
    /// Failed where the lines must stay as they are; nothing changes until the
    /// executor is dropped.
    Halted,
    /// Over with `result`, but for a contactor found closed and held so: the lines
    /// are down and the run ends once the charger's output reads off.
    LetGo { result: Result<(), Failure> },
    /// Over; the lines are down and the peer released.
    Finished,
}

/// How far a robot that comes out of the dock first has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ComingOut {
    /// Reading where the payload is.
    Look,
    /// Its transfer device goes back to where the robot drives in with it.
    Home,
    /// It drives out.
    Drive,
}

/// What follows once the robot is back at the entry node with the lines down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Then {
    /// Start again from step 1 if both load sensors still read as they started,
    /// else report the failure.
    Retry,
    /// Report the failure.
    Fail,
    /// End as asked: the charge was stopped.
    Stop,
}

/// What a charge run found of the robot's charge contactor before the charger's
/// contacts touched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Found {
    /// No report of it yet.
    Unread,
    /// Found closed at `since`, and held so until the charger's output reads off.
    Held { since: u64 },
    /// Found open, or let go.
    Settled,
}

/// How far a charge has got with the charger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Contact {
    /// The charger's contacts have not touched the robot.
    Apart,
    /// They have: from here the robot leaves only once the charger releases it.
    Touched,
    /// And the charge contactor has read closed.
    Closed,
}

/// What the caller asks of a charge between two cycles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ask {
    /// Stop it early; `drive` says whether the robot drives itself out.
    Stop { drive: bool },
    /// The robot was moved off the charger.
    MovedOff,
    /// Call a door run off.
    CallOff,
    /// The robot stands in the door's way before its pass.
    InTheDoor,
    /// The robot has left the work.
    Leave,
}

/// Whether a charge is ending early, and how it ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wind {
    /// The charge runs its course.
    Running,
    /// Stopped: the request for power is dropped and the run ends as done; `drive`
    /// says whether the robot drives itself out once released.
    Stopped { drive: bool },
    /// A step failed: the request for power is dropped and the run ends with the
    /// failure.
    Failed(Failure),
}

/// How far the payload has got in the current attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Carry {
    /// The transfer device has not been told to run.
    Idle,
    /// The device runs; neither load sensor has left its starting state yet.
    Started,
    /// A load sensor has left its starting state: the payload is moving.
    Moving,
    /// The device has stopped with the robot's sensor at its goal.
    Arrived,
}

/// Where a docked robot goes once the equipment lets it go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Release {
    /// Back out to the entry node, as the charge protocol ends.
    DriveOut,
    /// Nowhere: people took the robot over, whoever stopped the charge and however
    /// it ends, and they move it.
    People,
    /// Nowhere: the fleet keeps it docked, and its next move leaves by the link out.
    Stay,
    /// As [`Self::Stay`], once the undocking step has let the robot go: the drive is
    /// left out, and the steps after it go on where the robot stands.
    Stayed,
}

/// Runs one handshake. See the module documentation.
#[derive(Debug, Clone)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is a separate fact of the run"
)]
pub struct Executor {
    plan: Plan,
    state: State,
    branch: Option<usize>,
    retries_used: u8,
    /// The robot may stand away from the entry node: a docking has been ordered
    /// and no drive back to the node has finished since. A docking that fails or
    /// stops partway still leaves the robot inside the equipment.
    away: bool,
    /// See [`come_out_first`](Self::come_out_first).
    out_first: bool,
    carry: Carry,
    /// The transfer order the device has reported running or done for: it ran,
    /// whatever it reports after.
    ran: Option<u32>,
    peer: Option<PioPeer>,
    /// The robot's signals, as meanings.
    bits: u8,
    drive: Option<Order<DriveTo>>,
    transfer: Option<Order<TransferCommand>>,
    next_id: u32,
    /// Asks for the charge contactor closed.
    charge: bool,
    contact: Contact,
    found: Found,
    wind: Wind,
    /// Where the robot goes once the equipment lets it go.
    release: Release,
    /// See [`hold_departure`](Self::hold_departure).
    departure_held: bool,
    /// See [`Executor::hold_in_dock`].
    held_in_dock: bool,
    /// The robot was taken over as it was told out of the dock, its transfer done, and has
    /// yet to look at its payload again.
    looks_again: bool,
    /// People have had the robot since its payload arrived, and it has not looked at the
    /// payload since.
    people_had_it: bool,
    /// Since when the port's material signal has stood on after people gave the robot back,
    /// in ms. See [`given_back_astray`](Self::given_back_astray).
    port_reads_since: Option<u64>,
    /// What the robot's own wait has done to the step in progress.
    held: HeldStep,
    /// Only [`hold_departure`](Self::hold_departure) kept the run from driving out or
    /// ending on this cycle.
    departing: bool,
    by_hand: ByHand,
    /// What the caller asked for and the next cycle takes up.
    asked: Option<Ask>,
    /// What the run has seen of a door it passes.
    door: DoorSeen,
    /// The peer and lines last returned, since when the samples have answered
    /// them, and the read seen once the round trip after that had passed: only a
    /// later read answers them.
    returned: (Option<PioPeer>, u8),
    current_since: Option<u64>,
    read_at_round_trip: Option<u64>,
    /// See [`ANSWER_ROUND_TRIP_MS`].
    round_trip_ms: u64,
}

/// Whether people move the payload in the robot's place. See
/// [`Plan::waits_for_people`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ByHand {
    No,
    /// They have the robot, and the run waits for them.
    Moving,
    /// They moved it all the way: the robot's device has nothing left to do. Whether the
    /// payload is still there is for the sensors to say.
    Moved,
}

/// What one cycle saw of the equipment.
#[derive(Debug, Clone, Copy)]
struct Seen {
    /// The equipment's signals as meanings; `0` without a link.
    bits: u8,
    link_up: bool,
}

impl Executor {
    /// Starts a handshake at the entry node, at `now_ms`. The PIO module is told to
    /// pick its peer at once.
    ///
    /// # Errors
    /// [`PlanError`] when the plan's shape is refused.
    pub fn new(plan: Plan, now_ms: u64) -> Result<Self, PlanError> {
        plan.check()?;
        let peer = plan.peer;
        Ok(Self {
            plan,
            state: State::Connect { since: now_ms },
            branch: None,
            retries_used: 0,
            away: false,
            out_first: false,
            carry: Carry::Idle,
            ran: None,
            peer,
            bits: 0,
            drive: None,
            transfer: None,
            next_id: 1,
            charge: false,
            contact: Contact::Apart,
            found: Found::Unread,
            wind: Wind::Running,
            release: Release::DriveOut,
            departure_held: false,
            held_in_dock: false,
            looks_again: false,
            people_had_it: false,
            port_reads_since: None,
            held: HeldStep::default(),
            departing: false,
            by_hand: ByHand::No,
            asked: None,
            door: DoorSeen::default(),
            returned: (None, 0),
            current_since: None,
            read_at_round_trip: None,
            round_trip_ms: ANSWER_ROUND_TRIP_MS,
        })
    }

    /// Has a run that has yet to begin come out of the dock first, the robot standing
    /// docked there. See the module documentation. Changes nothing in a run that moves no
    /// payload.
    pub fn come_out_first(&mut self) {
        if self.plan.direction.is_some() && matches!(self.state, State::Connect { .. }) {
            self.out_first = true;
            self.away = true;
        }
    }

    /// Has a run that has yet to begin finish a transfer whose payload stopped part way,
    /// the robot standing docked. See the module documentation. Changes nothing in a run
    /// that moves no payload.
    pub fn finish_midway(&mut self) {
        if self.plan.direction.is_some() && matches!(self.state, State::Connect { .. }) {
            self.carry = Carry::Moving;
            self.away = true;
        }
    }

    /// Has a run that has yet to begin start where the robot stands docked, left there by the
    /// one before: whoever carries out its drive in finds it done. Changes nothing in a run
    /// that moves no payload.
    pub fn start_docked(&mut self) {
        if self.plan.direction.is_some() && matches!(self.state, State::Connect { .. }) {
            self.away = true;
        }
    }

    /// Fails the step of a pick or drop under way, on the next cycle, as the robot's own
    /// action, for a robot that has left the work: no step is entered after, or its lines
    /// would have the equipment go on with the payload. One yet to come out of the dock it
    /// began in ends where it stands. Changes nothing in a run that is
    /// ending already or that moves no payload.
    pub fn leave(&mut self) {
        if self.plan.direction.is_some() {
            self.asked = Some(Ask::Leave);
        }
    }

    /// Counts a step's answer on a sample read once `round_trip_ms` has passed since
    /// the first sample read after its lines were written, in place of
    /// [`ANSWER_ROUND_TRIP_MS`]; `0` counts it on that first sample.
    #[must_use]
    pub fn with_answer_round_trip_ms(mut self, round_trip_ms: u64) -> Self {
        self.round_trip_ms = round_trip_ms;
        self
    }

    /// Stops a charge early, on the next cycle: the run ends the way every charge
    /// ends once the charger's contacts have touched the robot, and before that it
    /// backs out to the entry node. The run then finishes as done. Changes
    /// nothing in a run that does not charge, or once the contactor is being opened
    /// on the way out anyway.
    pub fn stop_charge(&mut self) {
        if self.plan.charges() && self.asked.is_none() {
            self.asked = Some(Ask::Stop { drive: true });
        }
    }

    /// Stops a charge early for people who took the robot over: as
    /// [`stop_charge`](Self::stop_charge), but the robot drives nowhere. It does
    /// not back out before the charger's contacts touch, and once the charger lets
    /// it go it leaves the robot where it stands, for people to move. That holds
    /// however the charge is ending already, stopped by someone else first or past
    /// its disconnecting step, as long as the drive out has not been ordered.
    pub fn stop_charge_for_people(&mut self) {
        if !self.plan.charges() || self.release == Release::People {
            return;
        }
        self.release = Release::People;
        if self.asked.is_none() {
            self.asked = Some(Ask::Stop { drive: false });
        }
    }

    /// Has a run end with the robot docked, as the fleet asks for a charge of a site that
    /// keeps charged robots on the charger, and for a transfer another follows at the same
    /// port: the run ends as every one does, a charge with the contactor opened, and goes on
    /// through the protocol's steps with the undocking drive left out: a step after it that
    /// fails halts the robot where it stands. The robot's next move leaves by the link out.
    /// Changes nothing in a run that passes a door. See ADR-095.
    pub fn stay_docked(&mut self) {
        let docks = self.plan.charges() || self.plan.direction.is_some();
        if docks && self.release == Release::DriveOut {
            self.release = Release::Stay;
        }
    }

    /// Holds the robot on the charger, or lets it go: while held, a check of its own
    /// runs there, and the run waits before the drive out and before it ends,
    /// whether at its undocking step or at a last step of a protocol that has none.
    /// Changes nothing in a run that does not charge.
    pub fn hold_departure(&mut self, held: bool) {
        self.departure_held = held && self.plan.charges();
    }

    /// Whether a payload may hang between the robot and the equipment, for all that is
    /// known: a run that is to come out of the dock first stays there while it may, as it
    /// does with a payload seen astray, and so does one that began docked and fails before
    /// its own payload moves. Changes nothing once the robot drives out.
    pub fn hold_in_dock(&mut self, held: bool) {
        self.held_in_dock = held;
    }

    /// The robot no longer stands where it docked for a charge: people moved it off
    /// the charger, as when one takes the robot under manual control and pulls it
    /// away without ending the charge. On the next cycle the run ends with the
    /// contactor asked open, the lines down and no drive ordered, reported as docked
    /// outside the tolerance. Changes nothing in a run that does not charge, before
    /// the charger's contacts have touched, or once the run is over.
    pub fn moved_off(&mut self) {
        if self.plan.charges() {
            self.asked = Some(Ask::MovedOff);
        }
    }

    /// Calls a door run off, on the next cycle. Before its pass the run asks the
    /// door closed again where the robot stands, if it has seen it open, and else
    /// drops its lines; either way it ends as done. While passing or past the door
    /// it goes on to its end: the robot must not stop inside the door, and a run
    /// past it is only closing it. Changes nothing in a run that passes no door.
    pub fn call_off_door(&mut self) {
        if self.plan.pass_index().is_some() {
            self.asked = Some(Ask::CallOff);
        }
    }

    /// Ends a door run whose robot stands in the door though it never drove in: people
    /// left it there. The run halts for people with its lines as they are, or the door
    /// would shut on the robot. Changes nothing once the pass is ordered, nor in a run
    /// that passes no door.
    pub fn halt_in_door(&mut self) {
        if self.plan.pass_index().is_some() {
            self.asked = Some(Ask::InTheDoor);
        }
    }

    /// What the robot does in step `number`, as [`Event::StepEntered`] numbers it,
    /// on the branch the run has taken; `None` for a step with no action or one
    /// the plan does not have.
    #[must_use]
    pub fn action_of(&self, number: u16) -> Option<StepAction> {
        self.plan
            .step(usize::from(number), self.branch)
            .and_then(|step| step.action)
    }

    /// Whether the handshake is over or halted for people.
    #[must_use]
    pub fn is_over(&self) -> bool {
        matches!(self.state, State::Finished | State::Halted)
    }

    /// Whether the handshake halted for people, its lines left as they are.
    #[must_use]
    pub fn is_halted(&self) -> bool {
        self.state == State::Halted
    }

    /// Whether the payload has landed: on the robot at a pick, off it at a drop.
    #[must_use]
    pub fn landed(&self) -> bool {
        self.carry == Carry::Arrived
    }

    /// Runs one cycle and pushes what happened to `events`.
    pub fn step(&mut self, inputs: &Inputs, events: &mut Vec<Event>) -> Outputs {
        if inputs.pio_current {
            let since = *self.current_since.get_or_insert(inputs.now_ms);
            if self.read_at_round_trip.is_none()
                && inputs.now_ms >= since.saturating_add(self.round_trip_ms)
            {
                self.read_at_round_trip = Some(inputs.pio_read);
            }
        }
        let out = self.advance(inputs, events);
        if (out.peer, out.lines) != self.returned {
            self.returned = (out.peer, out.lines);
            self.current_since = None;
            self.read_at_round_trip = None;
        }
        out
    }

    /// Whether what the equipment shows now is its answer to the lines the robot
    /// shows from this cycle on; always, for equipment that trades no signals.
    /// Lines that change on this cycle have no answer yet. See the module
    /// documentation.
    fn answers_lines(&self, inputs: &Inputs) -> bool {
        !self.plan.signalled()
            || (self.lines(inputs) == self.returned
                && inputs.pio_current
                && self
                    .read_at_round_trip
                    .is_some_and(|read| self.round_trip_ms == 0 || inputs.pio_read > read))
    }

    /// The peer and the lines the robot shows, as things stand.
    fn lines(&self, inputs: &Inputs) -> (Option<PioPeer>, u8) {
        let mut bits = self.bits;
        if self.wind != Wind::Running {
            bits &= !self.plan.power_request();
        }
        if self.driving(inputs) {
            bits &= !self.plan.roles.robot_mirror;
        }
        // Halted, the run waits for people with its lines up, and on the cycle it ends no
        // stop stands yet: whoever drives the run shows these lines on, and no later ones.
        if (inputs.full_stop || self.state == State::Halted) && self.peer.is_some() {
            bits |= self.plan.roles.robot_error;
        }
        let lines = if self.peer.is_some() {
            self.plan.to_lines(bits)
        } else {
            0
        };
        (self.peer, lines)
    }

    /// [`Executor::step`], before telling whether the lines changed.
    fn advance(&mut self, inputs: &Inputs, events: &mut Vec<Event>) -> Outputs {
        self.held.cycle(inputs.now_ms);
        self.departing = false;
        let seen = self.see(inputs);
        self.watch_load(inputs, seen);
        self.note_touch(inputs, seen);
        self.hold_found_closed(inputs, seen);
        self.door.shut = false;
        if seen.link_up
            && seen.bits & self.plan.roles.door_open != 0
            && matches!(self.state, State::Run { .. })
        {
            self.door.opened = true;
        }
        let entered = match self.asked.take() {
            Some(Ask::Stop { drive }) => {
                self.take_stop(inputs, seen, drive, events);
                false
            }
            Some(Ask::MovedOff) => {
                self.take_moved_off(inputs, seen, events);
                false
            }
            Some(Ask::CallOff) => self.take_call_off(inputs, seen, events),
            Some(Ask::InTheDoor) => {
                self.take_in_door(inputs, seen, events);
                false
            }
            Some(Ask::Leave) => {
                match self.state {
                    State::Run { index, .. } => {
                        self.fail(inputs, seen, index, Cause::RobotAction, events);
                    }
                    State::Connect { .. } if self.carry == Carry::Moving => {
                        self.fail(inputs, seen, 0, Cause::RobotAction, events);
                    }
                    // Begun in the dock and yet to do anything: it stays where it stands.
                    State::Connect { .. } | State::ComeOut { .. } if self.away => {
                        let failure = self.failure(inputs, seen, 0, Cause::RobotAction);
                        self.halt(failure, events);
                    }
                    _ => {}
                }
                false
            }
            None => false,
        };
        // A step entered on a call-off shows its lines before it reads an answer:
        // what the equipment shows now answers the lines before.
        if entered {
            return self.outputs(inputs);
        }
        match self.state {
            State::Connect { since } => self.connect(inputs, seen, since, events),
            State::ComeOut { stage, since } => {
                self.come_out(inputs, seen, stage, since, events);
            }
            State::Run { .. } => self.run(inputs, seen, events),
            State::Retreat {
                failure,
                then,
                since,
            } => self.retreat(inputs, failure, then, since, events),
            State::AllOff {
                failure,
                then,
                since,
            } => self.all_off(inputs, seen, failure, then, since, events),
            State::WindDown { since, let_go } => {
                self.wind_down(inputs, seen, since, let_go, events);
            }
            State::LetGo { result } => {
                if self.found == Found::Settled {
                    self.finish(result, events);
                }
            }
            State::Settle {
                index,
                cause,
                since,
            } => {
                if inputs.mode == Mode::People {
                    self.stop_for_people(inputs, seen, index, events);
                } else if self.carry == Carry::Moving
                    || inputs.now_ms >= since.saturating_add(MOVE_SETTLE_MS)
                {
                    self.fail(inputs, seen, index, cause, events);
                }
            }
            State::Halted | State::Finished => {}
        }
        self.outputs(inputs)
    }

    /// What the equipment shows this cycle. Equipment that trades no signals is
    /// always there and always silent.
    fn see(&self, inputs: &Inputs) -> Seen {
        if !self.plan.signalled() {
            return Seen {
                bits: 0,
                link_up: true,
            };
        }
        match inputs.pio {
            Some(PioSample {
                inputs: lines,
                link: PioLink::Connected,
            }) => Seen {
                bits: self.plan.from_lines(lines),
                link_up: true,
            },
            _ => Seen {
                bits: 0,
                link_up: false,
            },
        }
    }

    /// Marks the charger's contacts touching the robot as soon as the robot, docked,
    /// sees the charger's answer to its docking: from then on a stop or a failure
    /// waits for the charger's release, even on the cycle that first sees the
    /// answer, before the step closing the contactor has been entered.
    fn note_touch(&mut self, inputs: &Inputs, seen: Seen) {
        if self.contact != Contact::Apart || !seen.link_up {
            return;
        }
        let State::Run { index, .. } = self.state else {
            return;
        };
        let Some(connect) = self.plan.action_index(StepAction::ChargeConnect, None) else {
            return;
        };
        if index + 1 == connect
            && !self.driving(inputs)
            && self.plan.steps[connect].matches(seen.bits)
        {
            self.contact = Contact::Touched;
        }
    }

    /// Marks the payload moving once the transfer device has run and either load
    /// sensor has left its starting state. Before the device runs a sensor reading
    /// means nothing about this transfer; a sensor that cannot be read counts as moved.
    /// Equipment that trades no signals has no material signal to look at.
    ///
    /// The device has run once its report has shown it running or done for this
    /// order, and stays so through a failure reported after, and while the run
    /// settles after it ([`State::Settle`]): the equipment's material signal answers
    /// late, so the sample that shows the payload moved may come after the one that
    /// brings the failure. An order the robot holds back, waiting on its payload
    /// sensors, is not reported, and one they fail is reported failed at once:
    /// either leaves the payload unmoved. See ADR-085 and ADR-108.
    fn watch_load(&mut self, inputs: &Inputs, seen: Seen) {
        if matches!(
            self.transfer_progress(inputs),
            Some(Progress::Running | Progress::Done)
        ) {
            self.ran = self.transfer.map(|order| order.id);
        }
        let ran = matches!(self.state, State::Settle { .. })
            || self
                .transfer
                .is_some_and(|order| self.ran == Some(order.id));
        if self.carry != Carry::Started || !ran {
            return;
        }
        let Some(direction) = self.plan.direction else {
            return;
        };
        let own_moved = inputs
            .own_load
            .is_none_or(|loaded| loaded != direction.loaded_before());
        let material_moved = self.plan.signalled()
            && (!seen.link_up
                || (seen.bits & self.plan.roles.material != 0) != direction.material_before());
        if own_moved || material_moved {
            self.carry = Carry::Moving;
        }
    }

    /// Whether both load sensors read as they did before the transfer: the robot's
    /// own and the equipment's material signal. A sensor that cannot be read does not,
    /// and a protocol whose signals give no material role leaves the equipment's
    /// unread. Equipment that trades no signals leaves the robot's sensor alone to
    /// tell. A charge is at its start until the charger's contacts touch.
    fn at_start(&self, inputs: &Inputs, seen: Seen) -> bool {
        let Some(direction) = self.plan.direction else {
            return self.contact == Contact::Apart;
        };
        inputs.own_load == Some(direction.loaded_before())
            && (!self.plan.signalled()
                || (self.plan.roles.material != 0
                    && seen.link_up
                    && (seen.bits & self.plan.roles.material != 0) == direction.material_before()))
    }

    /// Where the run stands, by the payload; for a door run, by where the robot
    /// stands: before the door until its pass is ordered, in the door while that
    /// drive is under way, past it after.
    fn phase(&self) -> Phase {
        if let Some(pass) = self.plan.pass_index() {
            return match self.state {
                State::Run { index, acted, .. } if index == pass && acted => Phase::During,
                State::Run { index, .. } if index > pass => Phase::After,
                _ => Phase::Before,
            };
        }
        if self.plan.direction.is_none() {
            return match (self.contact, self.charge) {
                (Contact::Closed, true) => Phase::During,
                (Contact::Closed, false) => Phase::After,
                _ => Phase::Before,
            };
        }
        match self.carry {
            Carry::Idle | Carry::Started => Phase::Before,
            Carry::Moving => Phase::During,
            Carry::Arrived => Phase::After,
        }
    }

    /// Where the payload is as the run ends: where a sensor sees it, and once it has landed
    /// where the transfer took it, unless a sensor read now says it is not there. A port
    /// that trades no signals, names no material signal or is out of reach reads nothing.
    fn payload(&self, inputs: &Inputs, seen: Seen) -> Payload {
        let material = self.plan.roles.material;
        let at_port = (self.plan.signalled() && material != 0 && seen.link_up)
            .then_some(seen.bits & material != 0);
        let landed = self.plan.direction.filter(|_| self.landed());
        match (inputs.own_load, at_port, landed) {
            (Some(true), ..) | (None, None | Some(false), Some(Direction::Receive)) => {
                Payload::Robot
            }
            (Some(false), Some(true), _) | (_, None | Some(true), Some(Direction::Deliver)) => {
                Payload::Equipment
            }
            _ => Payload::Unknown,
        }
    }

    /// Waits on the charger for the robot's own check there, the step's clock stopped.
    fn wait_to_depart(&mut self) {
        self.held.now = true;
        self.departing = true;
    }

    /// Whether the robot may set off or drive on this cycle; off automatic it waits,
    /// the step's clock stopped.
    fn may_drive(&mut self, inputs: &Inputs) -> bool {
        let automatic = inputs.mode == Mode::Automatic;
        self.held.now |= !automatic;
        automatic
    }

    /// Whether the transfer device is done and the robot's load sensor reads the goal.
    /// A robot without one, at equipment that trades no signals, has nothing to read
    /// and trusts the upstream; with signals it is no robot to hand a payload to. After a
    /// person moved it the device has nothing to report: where it stands is asked instead,
    /// each time anew, as they may take the robot over again.
    fn lands(&self, inputs: &Inputs) -> bool {
        if self.by_hand == ByHand::Moved {
            return self.moved_all_the_way(inputs);
        }
        self.transfer_progress(inputs) == Some(Progress::Done)
            && self.plan.direction.is_some_and(|d| {
                inputs
                    .own_load
                    .map_or(!self.plan.signalled(), |loaded| loaded != d.loaded_before())
            })
    }

    /// Whether the payload may be changing hands in step `index`: past the docking the
    /// equipment may move it on the robot's lines alone, before the robot's own device
    /// runs, and until it has landed either side may. One a person moved is theirs to
    /// move again until the equipment is told that it arrived.
    fn hands_over(&self, inputs: &Inputs, index: usize) -> bool {
        let first = self.plan.dock_index(self.branch).map(|dock| dock + 1);
        let first = first.or_else(|| self.plan.action_index(StepAction::Transfer, self.branch));
        self.plan.direction.is_some()
            && self.carry != Carry::Arrived
            && first.is_some_and(|first| index >= first)
            && (self.by_hand == ByHand::Moved || !self.lands(inputs))
    }

    /// Leaves the payload to the people who took the robot over: its device is told to
    /// stop, and from here on the payload counts as between the two.
    fn leave_to_people(&mut self) {
        if self.by_hand == ByHand::Moving {
            return;
        }
        self.stop_transfer();
        self.carry = Carry::Moving;
        self.by_hand = ByHand::Moving;
    }

    /// Whether a load sensor sees the payload of a transfer that is done elsewhere than the
    /// transfer took it. A port that reads empty after a drop does not: its equipment may
    /// have taken the payload on.
    fn went_back(&self, inputs: &Inputs, seen: Seen) -> bool {
        let at_port = self.plan.signalled() && seen.bits & self.plan.roles.material != 0;
        self.plan.direction.is_some_and(|direction| {
            inputs.own_load == Some(direction.loaded_before())
                || (direction.material_before() && at_port)
        })
    }

    /// What keeps the robot in the dock after a transfer since which people had it: its
    /// payload seen elsewhere than the transfer took it, or its device elsewhere than the
    /// transfer left it, as a fork's lift that would touch the payload or the port on the
    /// way out.
    fn left_astray(&self, inputs: &Inputs, seen: Seen) -> Option<Cause> {
        if self.went_back(inputs, seen) {
            Some(Cause::LoadMismatch)
        } else {
            (!inputs.device_at_goal).then_some(Cause::LiftHeight)
        }
    }

    /// [`left_astray`](Self::left_astray) for a robot people have just given back, which the
    /// equipment has yet to let go. It is not asked for that first: with the payload back at
    /// the port it lets no robot go, and the robot would stand the step out unsaid.
    ///
    /// The robot's own sensors tell at once. The port's material signal may be slow to go off
    /// after a transfer nobody touched, and tells once it has stood on for
    /// [`MOVE_SETTLE_MS`]. Of a robot that stays docked it tells nothing: the next payload may
    /// stand at the port.
    fn given_back_astray(&mut self, inputs: &Inputs, seen: Seen) -> Option<Cause> {
        let direction = self.plan.direction?;
        if inputs.own_load == Some(direction.loaded_before()) {
            return Some(Cause::LoadMismatch);
        }
        if self.release == Release::Stayed {
            return None;
        }
        if !inputs.device_at_goal {
            return Some(Cause::LiftHeight);
        }
        let at_port = seen.link_up && self.answers_lines(inputs) && self.went_back(inputs, seen);
        if !at_port {
            self.port_reads_since = None;
            return None;
        }
        let since = *self.port_reads_since.get_or_insert(inputs.now_ms);
        (inputs.now_ms.saturating_sub(since) >= MOVE_SETTLE_MS).then_some(Cause::LoadMismatch)
    }

    /// Whether the payload and the robot's device are where the transfer was to leave
    /// them, by the robot's own sensors. One it cannot read tells nothing.
    fn moved_all_the_way(&self, inputs: &Inputs) -> bool {
        inputs.device_at_goal
            && self
                .plan
                .direction
                .is_some_and(|d| inputs.own_load == Some(!d.loaded_before()))
    }

    /// Tells a transfer device that was told to run to stop.
    fn stop_transfer(&mut self) {
        if self
            .transfer
            .is_some_and(|order| order.kind == TransferCommand::Run)
        {
            self.order_transfer(TransferCommand::Stop);
        }
    }

    /// Ends the run for people who took the robot over in step `index` with the payload
    /// changing hands: the device is told to stop, the error signal goes up over the
    /// lines as they are, and the failure is one during the transfer whatever the load
    /// sensors read, as nobody has seen the payload to its place.
    fn stop_for_people(
        &mut self,
        inputs: &Inputs,
        seen: Seen,
        index: usize,
        events: &mut Vec<Event>,
    ) {
        self.stop_transfer();
        self.carry = Carry::Moving;
        let failure = self.failure(inputs, seen, index, Cause::RobotAction);
        events.push(Event::TransferFault(failure.cause));
        self.halt(failure, events);
    }

    fn order_drive(&mut self, to: DriveTo) {
        self.drive = Some(Order {
            id: self.next_id,
            kind: to,
        });
        self.next_id += 1;
    }

    fn order_transfer(&mut self, command: TransferCommand) {
        self.transfer = Some(Order {
            id: self.next_id,
            kind: command,
        });
        self.next_id += 1;
    }

    /// The latest report about the drive order in force.
    fn drive_progress(&self, inputs: &Inputs) -> Option<Progress> {
        let order = self.drive?;
        inputs
            .drive
            .filter(|r| r.id == order.id)
            .map(|r| r.progress)
    }

    /// The latest report about the transfer order in force.
    fn transfer_progress(&self, inputs: &Inputs) -> Option<Progress> {
        let order = self.transfer?;
        inputs
            .transfer
            .filter(|r| r.id == order.id)
            .map(|r| r.progress)
    }

    #[expect(
        clippy::expect_used,
        reason = "callers enter only an index below the plan's length with the branch chosen"
    )]
    fn enter(&mut self, index: usize, now: u64, events: &mut Vec<Event>) {
        let step = *self
            .plan
            .step(index, self.branch)
            .expect("entered steps exist");
        self.bits = step.outputs;
        self.held = HeldStep::default();
        self.state = State::Run {
            index,
            entered: now,
            paused_ms: 0,
            pause_from: None,
            acted: false,
        };
        events.push(Event::StepEntered(number(index)));
    }

    fn connect(&mut self, inputs: &Inputs, seen: Seen, since: u64, events: &mut Vec<Event>) {
        if seen.link_up && self.out_first {
            self.held = HeldStep::default();
            self.state = State::ComeOut {
                stage: ComingOut::Look,
                since: inputs.now_ms,
            };
        } else if seen.link_up {
            self.enter(0, inputs.now_ms, events);
        } else if inputs.now_ms >= since.saturating_add(self.plan.steps[0].timeout_ms) {
            events.push(Event::TimedOut(0));
            if self.carry == Carry::Moving {
                return self.fail(inputs, seen, 0, Cause::NoSignal, events);
            }
            let failure = self.failure(inputs, seen, 0, Cause::NoSignal);
            // One that starts docked stands in the equipment with nothing begun.
            if self.away && !self.out_first {
                if self.held_in_dock {
                    return self.stay_astray(inputs, seen, 0, Cause::LoadMismatch, events);
                }
                return self.back_out(inputs, failure, Then::Fail);
            }
            self.finish(Err(failure), events);
        }
    }

    /// Whether no load sensor sees the payload elsewhere than before the transfer. One
    /// the robot or the protocol does not have sees nothing.
    fn none_astray(&self, inputs: &Inputs, seen: Seen) -> bool {
        let material = self.plan.roles.material;
        self.plan.direction.is_none_or(|direction| {
            inputs
                .own_load
                .is_none_or(|loaded| loaded == direction.loaded_before())
                && (material == 0
                    || !self.plan.signalled()
                    || (seen.bits & material != 0) == direction.material_before())
        })
    }

    /// Comes out of the dock the run began in. See [`Executor::come_out_first`].
    ///
    /// People taking the robot over have its transfer device, which is told to stop, and
    /// may move the payload: once it is back on automatic it looks again, the drive out
    /// ordered anew, unless it has left the place it docked at.
    fn come_out(
        &mut self,
        inputs: &Inputs,
        seen: Seen,
        stage: ComingOut,
        since: u64,
        events: &mut Vec<Event>,
    ) {
        let now = inputs.now_ms;
        let mut failed = None;
        let next = match stage {
            // One that still stands docked has not set off: its drive is let go.
            ComingOut::Drive if inputs.docked && !self.may_drive(inputs) => {
                self.drive = None;
                ComingOut::Look
            }
            _ if stage != ComingOut::Drive && !self.may_drive(inputs) => {
                if stage == ComingOut::Home && inputs.mode == Mode::People {
                    self.order_transfer(TransferCommand::Stop);
                    ComingOut::Look
                } else {
                    stage
                }
            }
            // Without an answer to the lines as they are now, the material signal may be
            // the one of the run before.
            ComingOut::Look | ComingOut::Home if !(seen.link_up && self.answers_lines(inputs)) => {
                stage
            }
            ComingOut::Look | ComingOut::Home
                if self.held_in_dock || !self.none_astray(inputs, seen) =>
            {
                return self.stay_astray(inputs, seen, 0, Cause::LoadMismatch, events);
            }
            ComingOut::Look => {
                self.order_transfer(TransferCommand::Home);
                ComingOut::Home
            }
            ComingOut::Home => match self.transfer_progress(inputs) {
                Some(Progress::Done) => {
                    self.transfer = None;
                    self.order_drive(DriveTo::EntryNode);
                    ComingOut::Drive
                }
                Some(Progress::Failed(ActionFailure::PayloadAbsent)) => {
                    return self.stay_astray(inputs, seen, 0, Cause::LoadMismatch, events);
                }
                Some(Progress::Failed(why)) => {
                    failed = Some(why.cause());
                    stage
                }
                Some(Progress::Running) | None => stage,
            },
            ComingOut::Drive => match self.drive_progress(inputs) {
                Some(Progress::Done) => {
                    self.away = false;
                    self.out_first = false;
                    return self.enter(0, now, events);
                }
                Some(Progress::Failed(why)) => {
                    failed = Some(why.cause());
                    stage
                }
                Some(Progress::Running) | None => {
                    self.may_drive(inputs);
                    stage
                }
            },
        };
        let ours = self.plan.branches.iter().position(|b| !b.opposite);
        let limit = self.plan.retreat_timeout_ms(ours) + self.held.ms(now);
        if failed.is_none() && !self.held.now && now >= since.saturating_add(limit) {
            events.push(Event::TimedOut(0));
            failed = Some(if seen.link_up {
                Cause::RobotAction
            } else {
                Cause::NoSignal
            });
        }
        if let Some(cause) = failed {
            let failure = self.failure(inputs, seen, 0, cause);
            return self.halt(failure, events);
        }
        self.state = State::ComeOut { stage: next, since };
    }

    /// Ends a run that was to drive out of the dock, in step `index`, where the robot
    /// stands: nobody knows where the payload is, or for [`Cause::LiftHeight`], the device
    /// under it is not where a transfer leaves it.
    fn stay_astray(
        &mut self,
        inputs: &Inputs,
        seen: Seen,
        index: usize,
        cause: Cause,
        events: &mut Vec<Event>,
    ) {
        let failure = Failure {
            phase: Phase::During,
            payload: Payload::Unknown,
            ..self.failure(inputs, seen, index, cause)
        };
        events.push(if cause == Cause::LiftHeight {
            Event::DeviceAstray
        } else {
            Event::PayloadAstray
        });
        self.halt(failure, events);
    }

    #[allow(
        clippy::too_many_lines,
        reason = "one step's rules read best in one place"
    )]
    #[expect(
        clippy::expect_used,
        reason = "the run state holds only an index that `enter` found in the plan"
    )]
    fn run(&mut self, inputs: &Inputs, seen: Seen, events: &mut Vec<Event>) {
        let State::Run {
            index,
            entered,
            mut paused_ms,
            mut pause_from,
            mut acted,
        } = self.state
        else {
            return;
        };
        let now = inputs.now_ms;
        let step = *self
            .plan
            .step(index, self.branch)
            .expect("the step in progress exists");

        if inputs.mode == Mode::People && self.hands_over(inputs, index) {
            if !self.plan.waits_for_people {
                return self.stop_for_people(inputs, seen, index, events);
            }
            self.leave_to_people();
        }
        // The payload has arrived, and is theirs to move all the same.
        self.people_had_it |= inputs.mode == Mode::People
            && self.carry == Carry::Arrived
            && self.plan.direction.is_some();
        if self.by_hand == ByHand::Moving && inputs.mode == Mode::Automatic {
            if !self.moved_all_the_way(inputs) {
                return self.stop_for_people(inputs, seen, index, events);
            }
            self.by_hand = ByHand::Moved;
        }
        if seen.link_up && seen.bits & self.plan.roles.error != 0 {
            return self.fail(inputs, seen, index, Cause::Interlock, events);
        }
        if let Some(Progress::Failed(failed)) = self.transfer_progress(inputs) {
            let cause = match failed {
                ActionFailure::PayloadAbsent
                | ActionFailure::PlaceOccupied
                | ActionFailure::LoadMismatch
                | ActionFailure::LiftHeight => failed.cause(),
                ActionFailure::PoseTolerance | ActionFailure::Blocked => Cause::RobotAction,
            };
            return self.fail(inputs, seen, index, cause, events);
        }
        // People gave it back docked, its payload arrived. On its way out it has looked, and
        // looks again where it still stood docked as they took it over.
        if self.people_had_it && inputs.mode == Mode::Automatic {
            let undock = self.plan.action_index(StepAction::Undock, self.branch);
            let docked = undock.is_some_and(|out| index < out || index == out && !acted);
            if (docked || self.release == Release::Stayed)
                && !self.looks_again
                && let Some(cause) = self.given_back_astray(inputs, seen)
            {
                return self.stay_astray(inputs, seen, index, cause, events);
            }
        } else {
            self.port_reads_since = None;
        }
        // Safety opened the contactor under the charge.
        if self.charge && self.contact == Contact::Closed && inputs.charge_contactor != Some(true) {
            return self.fail(inputs, seen, index, Cause::RobotAction, events);
        }

        // The equipment's pause stops the step's clock. A pause is measured from the
        // cycle that first sees it to the cycle that sees it gone, and held to the
        // limit by that same length: one the robot sees end only past the limit
        // was too long, though it is over now.
        let mut pause_ended_ms = 0;
        if seen.link_up && seen.bits & self.plan.roles.pause != 0 {
            pause_from.get_or_insert(now);
        } else if let Some(from) = pause_from.take() {
            pause_ended_ms = now.saturating_sub(from);
            paused_ms += pause_ended_ms;
        }
        let paused_now =
            paused_ms + pause_from.map_or(0, |from| now.saturating_sub(from)) + self.held.ms(now);
        let paused_too_long = pause_ended_ms >= self.plan.pause_limit_ms
            || pause_from.is_some_and(|from| now.saturating_sub(from) >= self.plan.pause_limit_ms);
        // Driving through a door, the robot waits only on the door showing it is
        // not open: what the pass waits for gone, or the door's closed signal on
        // whether the pass names it or not. Silence is no such sign.
        let passing = step.action == Some(StepAction::Pass)
            && acted
            && self.drive_progress(inputs) != Some(Progress::Done);
        self.door.shut = passing
            && seen.link_up
            && (!step.matches(seen.bits) || seen.bits & self.plan.roles.door_closed != 0);
        if paused_too_long || now >= entered + step.timeout_ms + paused_now {
            // Without signals only the robot's own action can hold a step up, and
            // a pass the door does not hold up is the robot's own drive.
            let cause = if paused_too_long {
                Cause::EquipmentDelay
            } else if !self.plan.signalled()
                || (index == 0 && self.contactor_stuck(inputs, seen))
                || (passing && !self.door.shut)
            {
                Cause::RobotAction
            } else if seen.link_up && seen.bits != 0 {
                Cause::EquipmentDelay
            } else {
                Cause::NoSignal
            };
            events.push(Event::TimedOut(number(index)));
            if self.by_hand == ByHand::Moving {
                return self.stop_for_people(inputs, seen, index, events);
            }
            return self.fail(inputs, seen, index, cause, events);
        }
        if self.by_hand == ByHand::Moving {
            self.state = State::Run {
                index,
                entered,
                paused_ms,
                pause_from,
                acted,
            };
            return;
        }

        // The equipment may answer a step's outputs before the robot looks again: its
        // bits then already match the next step, which counts as this one's answer.
        // Waiting for this step's own match would wait for a moment that has passed.
        // Where the shared steps end the next step is a branch's first, so the answer
        // is the one that picks a branch. Once a charger's contacts have touched, a
        // next step that waits for nothing to be on is no answer: a quiet charger
        // matches it, and the robot must not leave on a release it never saw.
        // Whatever it shows, it is no answer until it answers this step's lines.
        let at_fork = index + 1 == self.plan.steps.len() && !self.plan.branches.is_empty();
        let mut fork = None;
        let answered = if !self.answers_lines(inputs) {
            false
        } else if at_fork {
            fork = self.plan.pick_branch(seen.bits, step.matches(seen.bits));
            fork.is_some()
        } else {
            step.matches(seen.bits)
                || self.plan.step(index + 1, self.branch).is_some_and(|next| {
                    (self.contact == Contact::Apart || next.must_on != 0) && next.matches(seen.bits)
                })
        };
        let mut ready = seen.link_up && answered && (index != 0 || self.settled(inputs, seen));
        if let Some(picked) = fork
            && seen.link_up
            && self.plan.branches[picked].opposite
        {
            self.branch = fork;
            return self.fail(inputs, seen, index, Cause::DirectionMismatch, events);
        }
        // The equipment let the robot go already, and may have taken the payload on since:
        // its answer is not asked for anew.
        if self.looks_again && self.may_drive(inputs) {
            (self.looks_again, self.people_had_it) = (false, false);
            if let Some(cause) = self.left_astray(inputs, seen) {
                return self.stay_astray(inputs, seen, index, cause, events);
            }
            self.order_drive(DriveTo::EntryNode);
            acted = true;
        }
        match step.action {
            // One that still stands docked has not set off: its drive is let go, and it
            // looks at its payload before the next.
            Some(StepAction::Undock)
                if acted
                    && inputs.docked
                    && self.plan.direction.is_some()
                    && !self.may_drive(inputs) =>
            {
                self.drive = None;
                self.looks_again = true;
                (ready, acted) = (false, false);
            }
            Some(StepAction::Undock) if self.looks_again => ready = false,
            Some(action @ (StepAction::Dock | StepAction::Undock)) => {
                if acted {
                    match self.drive_progress(inputs) {
                        Some(Progress::Done) => {
                            if action == StepAction::Undock {
                                self.away = false;
                            }
                        }
                        Some(Progress::Failed(failed)) => {
                            // Found from the entry node: the robot never went in,
                            // and has nothing to back out of.
                            if action == StepAction::Dock
                                && matches!(
                                    failed,
                                    ActionFailure::PayloadAbsent | ActionFailure::PlaceOccupied
                                )
                            {
                                self.away = false;
                            }
                            return self.fail(inputs, seen, index, failed.cause(), events);
                        }
                        Some(Progress::Running) | None => {
                            ready = false;
                            self.may_drive(inputs);
                        }
                    }
                } else {
                    // The robot's own check on the charger goes first.
                    if action == StepAction::Undock && self.departure_held {
                        ready = false;
                        self.wait_to_depart();
                    }
                    // Nor does it leave a payload unlooked at that people may have moved
                    // since it arrived, or end its work with it while they have it still.
                    if ready
                        && action == StepAction::Undock
                        && self.people_had_it
                        && !self.may_drive(inputs)
                    {
                        ready = false;
                    } else if ready && action == StepAction::Undock && self.people_had_it {
                        self.people_had_it = false;
                        if let Some(cause) = self.left_astray(inputs, seen) {
                            return self.stay_astray(inputs, seen, index, cause, events);
                        }
                    }
                    if ready && action == StepAction::Undock {
                        if self.release == Release::People
                            || self.wind == (Wind::Stopped { drive: false })
                        {
                            // Released: the people who took the robot over move it.
                            return self.finish(Ok(()), events);
                        }
                        // Released, to stay docked for its next move: the drive is
                        // left out, and the steps after it go on.
                        if self.release == Release::Stay {
                            self.release = Release::Stayed;
                        }
                    }
                    let drives = !(action == StepAction::Undock && self.release == Release::Stayed);
                    // A docking may find the robot docked already, which takes no
                    // drive: whoever carries the order out waits with one that does.
                    let sets_off = drives && action == StepAction::Undock;
                    if ready && drives && (!sets_off || self.may_drive(inputs)) {
                        if action == StepAction::Dock {
                            self.away = true;
                            self.order_drive(DriveTo::Dock);
                        } else {
                            self.order_drive(DriveTo::EntryNode);
                        }
                        acted = true;
                    }
                    ready &= !drives;
                }
            }
            Some(StepAction::Transfer) => {
                if ready && !acted {
                    if self.by_hand != ByHand::Moved {
                        self.order_transfer(TransferCommand::Run);
                        // A payload part way moves already.
                        if self.carry != Carry::Moving {
                            self.carry = Carry::Started;
                        }
                    }
                    acted = true;
                }
            }
            // Once through, the robot stands past the door whatever the door
            // shows now: what it shows from here is for the closing steps.
            Some(StepAction::Pass) => {
                if acted {
                    match self.drive_progress(inputs) {
                        Some(Progress::Done) => ready = true,
                        Some(Progress::Failed(failed)) => {
                            return self.fail(inputs, seen, index, failed.cause(), events);
                        }
                        Some(Progress::Running) | None => {
                            ready = false;
                            self.may_drive(inputs);
                        }
                    }
                } else if ready {
                    if self.may_drive(inputs) {
                        self.order_drive(DriveTo::Pass);
                        acted = true;
                    }
                    ready = false;
                }
            }
            Some(
                StepAction::TransferDone | StepAction::ChargeConnect | StepAction::ChargeDisconnect,
            )
            | None => {}
        }

        self.state = State::Run {
            index,
            entered,
            paused_ms,
            pause_from,
            acted,
        };
        if !ready {
            return;
        }
        // The step after the docking may have the equipment move the payload. Whoever
        // had the robot meanwhile may have moved it off where it docked.
        if step.action == Some(StepAction::Dock) && self.plan.direction.is_some() {
            if !self.may_drive(inputs) {
                return;
            }
            if !inputs.docked {
                return self.fail(inputs, seen, index, Cause::PoseTolerance, events);
            }
        }

        let next = index + 1;
        if at_fork {
            self.branch = fork;
        }
        if next >= self.plan.len(self.branch) {
            // The robot's own check on the charger holds the end as it holds the
            // drive out.
            if self.departure_held {
                self.wait_to_depart();
                return;
            }
            // Let go and still docked, people may have moved its payload since. The next
            // one may stand at the port already: only the robot's own sensor tells.
            if self.release == Release::Stayed && self.people_had_it {
                if !self.may_drive(inputs) {
                    return;
                }
                let before = self.plan.direction.map(Direction::loaded_before);
                if before.is_some() && inputs.own_load == before {
                    return self.stay_astray(inputs, seen, index, Cause::LoadMismatch, events);
                }
            }
            return self.finish(Ok(()), events);
        }
        let gate = *self
            .plan
            .step(next, self.branch)
            .expect("a step below the run's length exists");
        if !self.gate_open(gate, inputs, seen) {
            return;
        }
        self.enter(next, now, events);
    }

    /// Whether the robot may enter `next`: what its action waits for before its
    /// signals rise has happened. Orders the charge contactor on the way.
    fn gate_open(&mut self, next: Step, inputs: &Inputs, seen: Seen) -> bool {
        match next.action {
            Some(StepAction::TransferDone) => {
                let landed = self.lands(inputs);
                if landed {
                    self.carry = Carry::Arrived;
                }
                landed
            }
            Some(StepAction::ChargeConnect) => {
                if !(seen.link_up && next.matches(seen.bits)) {
                    return false;
                }
                self.charge = true;
                self.contact = if inputs.charge_contactor == Some(true) {
                    Contact::Closed
                } else {
                    Contact::Touched
                };
                self.contact == Contact::Closed
            }
            Some(StepAction::ChargeDisconnect) => {
                if !(seen.link_up && seen.bits & self.plan.roles.charging == 0) {
                    return false;
                }
                self.charge = false;
                inputs.charge_contactor != Some(true)
            }
            _ => true,
        }
    }

    /// Takes up a stop of the charge: before the charger's contacts touch, backs out;
    /// after, winds down. A run already past the disconnecting step goes on as it is.
    fn take_stop(&mut self, inputs: &Inputs, seen: Seen, drive: bool, events: &mut Vec<Event>) {
        let index = match self.state {
            State::Connect { .. } => return self.finish(Ok(()), events),
            State::Run { index, .. } => index,
            _ => return,
        };
        let disconnect = self.plan.action_index(StepAction::ChargeDisconnect, None);
        if disconnect.is_none_or(|d| index >= d) {
            return;
        }
        if self.contact == Contact::Apart && !drive {
            self.drive = None;
            self.finish(Ok(()), events);
        } else if self.contact == Contact::Apart {
            let failure = self.failure(inputs, seen, index, Cause::RobotAction);
            self.back_out(inputs, failure, Then::Stop);
        } else {
            self.wind = Wind::Stopped { drive };
            self.state = State::WindDown {
                since: inputs.now_ms,
                let_go: None,
            };
        }
    }

    /// The failure the run ends with, if a charge is winding down with one.
    const fn ending(&self) -> Option<Failure> {
        match self.wind {
            Wind::Failed(failure) => Some(failure),
            Wind::Running | Wind::Stopped { .. } => None,
        }
    }

    /// Ends a charge whose robot was moved off the charger, at once and without a
    /// drive.
    fn take_moved_off(&mut self, inputs: &Inputs, seen: Seen, events: &mut Vec<Event>) {
        let index = match self.state {
            State::Run { index, .. } => index,
            State::WindDown { .. } => self
                .plan
                .action_index(StepAction::ChargeDisconnect, None)
                .unwrap_or_default(),
            _ => return,
        };
        if self.contact == Contact::Apart {
            return;
        }
        let failure = self.failure(inputs, seen, index, Cause::MovedOff);
        self.drive = None;
        self.finish(Err(failure), events);
    }

    /// Takes up calling a door run off. See [`Executor::call_off_door`]. Returns
    /// whether it entered a step.
    fn take_call_off(&mut self, inputs: &Inputs, seen: Seen, events: &mut Vec<Event>) -> bool {
        let Some(pass) = self.plan.pass_index() else {
            return false;
        };
        match self.state {
            State::Connect { .. } => self.finish(Ok(()), events),
            State::Run { index, acted, .. } if index < pass || (index == pass && !acted) => {
                if self.door.opened && pass + 1 < self.plan.steps.len() {
                    self.enter(pass + 1, inputs.now_ms, events);
                    return true;
                }
                let failure = self.failure(inputs, seen, index, Cause::RobotAction);
                self.back_out(inputs, failure, Then::Stop);
            }
            State::Retreat { failure, since, .. } => {
                self.state = State::Retreat {
                    failure,
                    then: Then::Stop,
                    since,
                };
            }
            State::AllOff { failure, since, .. } => {
                self.state = State::AllOff {
                    failure,
                    then: Then::Stop,
                    since,
                };
            }
            _ => {}
        }
        false
    }

    /// Takes up the robot standing in the door before its pass. See
    /// [`Executor::halt_in_door`].
    fn take_in_door(&mut self, inputs: &Inputs, seen: Seen, events: &mut Vec<Event>) {
        let pass = self.plan.pass_index().unwrap_or_default();
        let index = match self.state {
            State::Run { index, acted, .. } if index > pass || (index == pass && acted) => return,
            State::Run { index, .. } => index,
            State::Halted | State::Finished => return,
            _ => 0,
        };
        let failure = Failure {
            phase: Phase::During,
            ..self.failure(inputs, seen, index, Cause::RobotAction)
        };
        self.halt(failure, events);
    }

    /// Drives back to the entry node, if the robot may stand away from it, and
    /// then does `then`.
    fn back_out(&mut self, inputs: &Inputs, failure: Failure, then: Then) {
        self.held = HeldStep::default();
        if self.away {
            self.order_drive(DriveTo::EntryNode);
        }
        self.state = State::Retreat {
            failure,
            then,
            since: inputs.now_ms,
        };
    }

    /// Winds a charge down: the request for power is dropped; once the charger's
    /// output reads off the contactor opens, and once it reads open the run goes on
    /// from the step after the disconnecting one. The disconnecting step's time is
    /// no sign the output is off: past it the contactor stays closed and the robot
    /// stands, raising [`Outputs::charger_live`], until the output does read off.
    /// A contactor that will not open within that time after it was asked to
    /// leaves the robot where it stands for people. See ADR-108.
    #[expect(
        clippy::expect_used,
        reason = "a checked charge plan has a disconnecting step"
    )]
    fn wind_down(
        &mut self,
        inputs: &Inputs,
        seen: Seen,
        since: u64,
        let_go: Option<u64>,
        events: &mut Vec<Event>,
    ) {
        let disconnect = self
            .plan
            .action_index(StepAction::ChargeDisconnect, None)
            .expect("a charge plan opens its contactor");
        let limit = self.plan.steps[disconnect].timeout_ms;
        let now = inputs.now_ms;
        // Off as read after the request for power went down: the charger may be
        // turning its output on for the request before, however briefly it stood.
        let output_off =
            self.answers_lines(inputs) && seen.link_up && seen.bits & self.plan.roles.charging == 0;
        let mut let_go = let_go;
        if output_off && self.charge {
            self.charge = false;
            let_go = Some(now);
            self.state = State::WindDown { since, let_go };
        }
        if !self.charge && inputs.charge_contactor != Some(true) {
            let next = disconnect + 1;
            if next >= self.plan.len(None) {
                if self.departure_held {
                    self.wait_to_depart();
                } else {
                    self.finish(Ok(()), events);
                }
            } else {
                self.enter(next, now, events);
            }
        } else if !self.charge && now >= let_go.unwrap_or(since).saturating_add(limit) {
            events.push(Event::TimedOut(number(disconnect)));
            let failure = self.failure(inputs, seen, disconnect, Cause::RobotAction);
            self.halt(failure, events);
        }
    }

    /// Stops where the robot stands, for people, reporting `failure` or the failure
    /// the charge was winding down with.
    fn halt(&mut self, failure: Failure, events: &mut Vec<Event>) {
        self.state = State::Halted;
        events.push(Event::Finished(Err(self.ending().unwrap_or(failure))));
    }

    fn failure(&self, inputs: &Inputs, seen: Seen, index: usize, cause: Cause) -> Failure {
        Failure {
            phase: self.phase(),
            step: number(index),
            branch: self.branch.map(number),
            cause,
            retries_used: self.retries_used,
            payload: self.payload(inputs, seen),
        }
    }

    /// Fails the step at `index`.
    fn fail(
        &mut self,
        inputs: &Inputs,
        seen: Seen,
        index: usize,
        cause: Cause,
        events: &mut Vec<Event>,
    ) {
        let ran = self
            .transfer
            .is_some_and(|order| order.kind == TransferCommand::Run && self.ran == Some(order.id));
        let stopped = self
            .transfer
            .is_some_and(|order| order.kind == TransferCommand::Stop);
        if matches!(self.carry, Carry::Started | Carry::Moving) && !stopped {
            self.order_transfer(TransferCommand::Stop);
        }
        // The robot's own sensors finding no payload to pick or the place taken
        // say the payload stayed where it was; anything else waits for readings
        // taken after the device stopped.
        if self.carry == Carry::Started
            && ran
            && !matches!(self.state, State::Settle { .. })
            && !matches!(cause, Cause::PayloadAbsent | Cause::PlaceOccupied)
        {
            self.state = State::Settle {
                index,
                cause,
                since: inputs.now_ms,
            };
            return;
        }
        let failure = self.failure(inputs, seen, index, cause);
        if self.plan.pass_index().is_some() {
            return match failure.phase {
                // Nothing has moved, and the robot stands outside the door.
                Phase::Before => {
                    let then = if self.retries_used < self.plan.retries {
                        Then::Retry
                    } else {
                        Then::Fail
                    };
                    self.back_out(inputs, failure, then);
                }
                // Dropped here, the lines would let the door close on the robot.
                // The drive through is withdrawn: the robot stays where it stands.
                Phase::During => {
                    self.drive = None;
                    self.halt(failure, events);
                }
                Phase::After => self.finish(Err(failure), events),
            };
        }
        if self.contact != Contact::Apart {
            // The charger's contacts have touched: out only by its release.
            let past = self
                .plan
                .action_index(StepAction::ChargeDisconnect, None)
                .is_none_or(|d| index > d);
            if past || self.wind != Wind::Running {
                return self.halt(failure, events);
            }
            self.wind = Wind::Failed(failure);
            self.state = State::WindDown {
                since: inputs.now_ms,
                let_go: None,
            };
            return;
        }
        // A lift short of its height, on the way in or on the transfer, stays where
        // it stands: backing out drives a robot whose lift a person must lower and
        // inspect first, its fork perhaps caught under the payload. See ADR-094.
        // So does a payload sensor that disagrees after the transfer: the payload
        // may hang between the fork and the place. See ADR-085.
        if matches!(cause, Cause::LiftHeight | Cause::LoadMismatch) {
            return self.halt(failure, events);
        }
        match failure.phase {
            Phase::During => {
                events.push(Event::TransferFault(cause));
                self.state = State::Halted;
                events.push(Event::Finished(Err(failure)));
            }
            Phase::After if self.away => {
                self.state = State::Halted;
                events.push(Event::Finished(Err(failure)));
            }
            Phase::After => self.finish(Err(failure), events),
            // Begun where it stood docked, it has yet to come out past what may hang there.
            Phase::Before if self.away && self.held_in_dock => {
                self.stay_astray(inputs, seen, index, Cause::LoadMismatch, events);
            }
            Phase::Before => {
                // Docked: past the docking step, or on it with its drive in done, as
                // when the equipment drops a signal once the robot is in.
                let past_docking = self.plan.dock_index(self.branch).is_some_and(|d| {
                    index > d
                        || (index == d
                            && self.away
                            && self.drive_progress(inputs) == Some(Progress::Done))
                });
                let entry_related = match cause {
                    Cause::PoseTolerance => true,
                    Cause::NoSignal | Cause::EquipmentDelay => past_docking,
                    Cause::Interlock
                    | Cause::RobotAction
                    | Cause::DirectionMismatch
                    | Cause::MovedOff
                    | Cause::LiftHeight
                    | Cause::PayloadAbsent
                    | Cause::PlaceOccupied
                    | Cause::LoadMismatch => false,
                };
                let retry = entry_related
                    && self.at_start(inputs, seen)
                    && self.retries_used < self.plan.retries;
                let then = if retry { Then::Retry } else { Then::Fail };
                self.back_out(inputs, failure, then);
            }
        }
    }

    fn retreat(
        &mut self,
        inputs: &Inputs,
        failure: Failure,
        then: Then,
        since: u64,
        events: &mut Vec<Event>,
    ) {
        if self.away {
            match self.drive_progress(inputs) {
                Some(Progress::Done) => self.away = false,
                Some(Progress::Failed(_)) => {
                    self.state = State::Halted;
                    events.push(Event::Finished(Err(failure)));
                    return;
                }
                Some(Progress::Running) | None => {
                    if self.may_drive(inputs)
                        && inputs.now_ms
                            >= since
                                .saturating_add(self.plan.retreat_timeout_ms(self.branch))
                                .saturating_add(self.held.ms(inputs.now_ms))
                    {
                        events.push(Event::TimedOut(failure.step));
                        self.state = State::Halted;
                        events.push(Event::Finished(Err(failure)));
                    }
                    return;
                }
            }
        }
        self.bits = 0;
        self.state = State::AllOff {
            failure,
            then,
            since: inputs.now_ms,
        };
    }

    fn all_off(
        &mut self,
        inputs: &Inputs,
        seen: Seen,
        failure: Failure,
        then: Then,
        since: u64,
        events: &mut Vec<Event>,
    ) {
        let ended = if then == Then::Stop {
            Ok(())
        } else {
            Err(failure)
        };
        let first = self.plan.steps[0];
        if seen.link_up && first.matches(seen.bits) && self.settled(inputs, seen) {
            // The payload may have moved while the robot backed out.
            if then == Then::Retry && self.at_start(inputs, seen) {
                self.retries_used += 1;
                self.branch = None;
                self.carry = Carry::Idle;
                self.door.opened = false;
                events.push(Event::Retrying {
                    attempt: self.retries_used,
                });
                // The lines just seen down answer a first step that only waits for
                // them; a first step that acts, as a docking does at equipment
                // that trades no signals, is run again.
                let restart = if first.action.is_some() {
                    0
                } else {
                    1.min(self.plan.steps.len() - 1)
                };
                self.enter(restart, inputs.now_ms, events);
            } else {
                self.finish(ended, events);
            }
        } else if inputs.now_ms >= since.saturating_add(first.timeout_ms) {
            events.push(Event::TimedOut(0));
            self.finish(ended, events);
        }
    }

    /// Ends the handshake with the lines down and the peer released, as `result`
    /// says or with the failure a charge wound down with.
    fn finish(&mut self, result: Result<(), Failure>, events: &mut Vec<Event>) {
        if matches!(self.found, Found::Held { .. }) && self.charge && self.contact == Contact::Apart
        {
            self.bits = 0;
            self.drive = None;
            self.state = State::LetGo { result };
            return;
        }
        self.bits = 0;
        self.peer = None;
        self.charge = false;
        self.state = State::Finished;
        events.push(Event::Finished(match self.ending() {
            Some(failure) => Err(failure),
            None => result,
        }));
    }

    /// Whether nothing is left of an earlier charge for the first step to start on:
    /// the charger's output off, whatever the protocol lists for the step, and the
    /// robot's charge contactor open. A charge may start with the robot already at
    /// the charger, as after a restart there, the charger's contacts perhaps still
    /// out against it.
    fn settled(&self, inputs: &Inputs, seen: Seen) -> bool {
        !self.plan.charges()
            || (seen.bits & self.plan.roles.charging == 0 && inputs.charge_contactor != Some(true))
    }

    /// Keeps a charge contactor found closed before the charger's contacts touch,
    /// as after a restart mid-charge, closed until the charger's output is off: it
    /// opens as at the end of every charge, never under power while that can be
    /// told. Lowering the lines comes first, and asks the charger to stop. Past the
    /// first step's time the robot stands, raising [`Outputs::charger_live`], and a
    /// run that ends meanwhile ends only once the output reads off.
    ///
    /// The first report of the contactor decides once whether there is one to
    /// hold, and an output read off after the lines went down lets it go for
    /// good: a request made from the reports themselves would open and close the
    /// contactor as they flicker. See ADR-108.
    fn hold_found_closed(&mut self, inputs: &Inputs, seen: Seen) {
        let starting = matches!(
            self.state,
            State::Connect { .. }
                | State::Run { index: 0, .. }
                | State::AllOff { .. }
                | State::LetGo { .. }
        );
        if !self.plan.charges() || self.contact != Contact::Apart || !starting {
            return;
        }
        match (self.found, inputs.charge_contactor) {
            (Found::Unread, Some(closed)) => {
                self.found = if closed {
                    Found::Held {
                        since: inputs.now_ms,
                    }
                } else {
                    Found::Settled
                };
                self.charge = closed;
            }
            (Found::Held { .. }, _)
                if self.answers_lines(inputs)
                    && seen.link_up
                    && seen.bits & self.plan.roles.charging == 0 =>
            {
                self.found = Found::Settled;
                self.charge = false;
            }
            _ => {}
        }
    }

    /// The robot's charge contactor reads closed with the charger's output off and
    /// nothing asking for it closed: the robot's own contactor will not open.
    fn contactor_stuck(&self, inputs: &Inputs, seen: Seen) -> bool {
        self.plan.charges()
            && !self.charge
            && inputs.charge_contactor == Some(true)
            && seen.link_up
            && seen.bits & self.plan.roles.charging == 0
    }

    /// Whether the robot is driving in or out, or about to: it does not stand
    /// docked, whatever the step's signals say.
    fn driving(&self, inputs: &Inputs) -> bool {
        match self.state {
            State::Retreat { .. } => self.away,
            State::Run { index, acted, .. } => {
                match self.plan.step(index, self.branch).and_then(|s| s.action) {
                    Some(StepAction::Dock) => self.drive_progress(inputs) != Some(Progress::Done),
                    Some(StepAction::Undock) => acted,
                    Some(StepAction::Pass) => {
                        acted && self.drive_progress(inputs) != Some(Progress::Done)
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }

    fn outputs(&self, inputs: &Inputs) -> Outputs {
        let (peer, lines) = self.lines(inputs);
        let (step, action, acted, paused) = match self.state {
            State::Run {
                index,
                acted,
                pause_from,
                ..
            } => (
                Some(number(index)),
                self.plan.step(index, self.branch).and_then(|s| s.action),
                acted,
                pause_from.is_some(),
            ),
            State::Settle { index, .. } => (
                Some(number(index)),
                self.plan.step(index, self.branch).and_then(|s| s.action),
                true,
                false,
            ),
            _ => (None, None, false, false),
        };
        Outputs {
            peer,
            lines,
            drive: self.drive,
            transfer: self.transfer,
            // No link to watch at equipment that trades no signals. While the run
            // settles the payload may be moving unseen.
            transferring: (self.carry == Carry::Moving
                || matches!(self.state, State::Settle { .. }))
                && !matches!(self.state, State::Connect { .. } | State::Finished)
                && self.plan.signalled(),
            step,
            action,
            charge: self.charge,
            // At the charger until the drive out is ordered, which waits for
            // the charger's release, not merely until the undocking step begins.
            at_charger: self.contact != Contact::Apart
                && self.state != State::Finished
                && !(action == Some(StepAction::Undock) && acted),
            paused,
            departing: self.departing,
            door_shut: self.door.shut,
            charger_live: self.charger_live(inputs.now_ms),
        }
    }

    /// See [`Outputs::charger_live`].
    fn charger_live(&self, now: u64) -> bool {
        if !self.charge {
            return false;
        }
        match (self.state, self.found) {
            (State::WindDown { since, .. }, _) => self
                .plan
                .action_index(StepAction::ChargeDisconnect, None)
                .is_some_and(|d| now >= since.saturating_add(self.plan.steps[d].timeout_ms)),
            (_, Found::Held { since }) if self.contact == Contact::Apart => {
                now >= since.saturating_add(self.plan.steps[0].timeout_ms)
            }
            _ => false,
        }
    }
}

/// What a door run has seen of its door.
#[derive(Debug, Clone, Copy, Default)]
struct DoorSeen {
    /// The door has shown itself open since the run last started from its first
    /// step.
    opened: bool,
    /// See [`Outputs::door_shut`].
    shut: bool,
}

/// What a wait of the robot's own has done to the step in progress: for its check on
/// the charger, or for its operating switch to read automatic. It stops the step's
/// clock while it holds the run, as the equipment's pause does, for the step then
/// waits on the robot, not the equipment.
#[derive(Debug, Clone, Copy, Default)]
struct HeldStep {
    /// The robot kept the run waiting on this cycle.
    now: bool,
    /// How long it held the step before, in ms.
    total_ms: u64,
    /// Since when it holds it, in ms.
    from: Option<u64>,
}

impl HeldStep {
    /// Begins the cycle at `now_ms`: a hold the last cycle saw starts counting, one
    /// it did not see stops.
    fn cycle(&mut self, now_ms: u64) {
        let was = std::mem::take(&mut self.now);
        match self.from {
            None if was => self.from = Some(now_ms),
            Some(from) if !was => {
                self.total_ms += now_ms.saturating_sub(from);
                self.from = None;
            }
            _ => {}
        }
    }

    /// How long it has held the step as of `now_ms`, in ms.
    fn ms(&self, now_ms: u64) -> u64 {
        self.total_ms + self.from.map_or(0, |from| now_ms.saturating_sub(from))
    }
}

/// A step index as reports carry it; a checked plan keeps it in range.
fn number(index: usize) -> u16 {
    u16::try_from(index).unwrap_or(u16::MAX)
}
