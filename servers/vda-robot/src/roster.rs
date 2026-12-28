//! The roster: which virtual robots one process runs, how each reaches the
//! broker, and what each does differently.
//!
//! ```toml
//! [fleet]
//! broker = "127.0.0.1:1883"
//! ca = "certs/ca.crt"         # plaintext without it
//!
//! [[robots]]
//! id = "11111111-1111-1111-1111-111111111111"  # its topics' part of the broker
//! serial_number = "VDA-01"
//! start = { x = 14.0, y = 30.0, theta = 0.0, map = "floor-1" }
//! maps = [{ id = "floor-1", version = "1" }]
//! cert = "certs/robot-1111.crt"
//! key = "certs/robot-1111.key"
//! ```
//!
//! Every other key of a robot is one of [`RobotConfig`]'s and has a default. A
//! relative path is read from the roster file's folder.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Deserialize;

use crate::catalogue::{self, Scope};
use crate::message::{Map, MapStatus, OperatingMode};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Roster {
    pub fleet: Fleet,
    pub robots: Vec<RobotConfig>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fleet {
    /// The broker, `host:port`.
    pub broker: String,
    #[serde(default)]
    ca: Option<PathBuf>,
}

/// One virtual robot.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each is a key of the roster of its own, on or off"
)]
pub struct RobotConfig {
    /// Names its topics, `/tenants/<id>/vda5050/<topic>`, and its certificate.
    pub id: uuid::Uuid,
    pub serial_number: String,
    #[serde(default = "default_manufacturer")]
    pub manufacturer: String,
    pub start: Start,
    /// The maps it holds. An order on any other is refused.
    pub maps: Vec<HeldMap>,
    #[serde(default)]
    pub cert: Option<PathBuf>,
    #[serde(default)]
    pub key: Option<PathBuf>,

    /// Drives at most this fast, m/s.
    #[serde(default = "default_speed")]
    pub maximum_speed: f64,
    /// Speeds up and brakes by this much, m/s².
    #[serde(default = "default_acceleration")]
    pub acceleration: f64,
    /// Turns at most this fast, rad/s.
    #[serde(default = "default_angular_speed")]
    pub maximum_angular_speed: f64,
    /// How long a pick or a drop takes, s.
    #[serde(default = "default_transfer")]
    pub transfer_s: f64,

    /// Its charge at the start, %.
    #[serde(default = "default_charge")]
    pub start_charge: f64,
    /// Whether it carries a load at the start, as after a power cut with one aboard.
    /// It knows no more of the load than that it is there.
    #[serde(default)]
    pub start_loaded: bool,
    /// Whether it does not know where it is at the start: it says so, and neither
    /// drives nor takes an order until an `initializePosition` has it find itself.
    #[serde(default)]
    pub start_lost: bool,
    /// How near where it stands an `initializePosition` must be, m. A robot that knows
    /// its pose refuses one farther off, and a lost one does not find itself by it.
    #[serde(default = "default_finds")]
    pub finds_itself_within_m: f64,
    /// Charge used by each metre driven, %.
    #[serde(default = "default_drain")]
    pub drain_per_metre: f64,
    /// Charge gained in each second on a charger, %.
    #[serde(default = "default_gain")]
    pub charge_per_second: f64,

    /// Longest it goes without a state message, s. The standard's upper limit is
    /// 30: a robot set to that says where it is only as often, and at events.
    #[serde(default = "default_state_interval")]
    pub state_interval_s: f64,
    /// Shortest time between two state messages, s, as its factsheet says. A change
    /// that comes sooner waits, and one undone meanwhile is never told: set to
    /// `state_interval_s`, the robot speaks at that interval and at no event.
    #[serde(default = "default_minimum_state_interval")]
    pub minimum_state_interval_s: f64,
    /// Shortest time it asks for between two orders or updates sent to it, s, as its
    /// factsheet says. It takes one that comes sooner all the same.
    #[serde(default)]
    pub minimum_order_interval_s: f64,
    /// Whether it follows an edge's `trajectory`. It refuses one otherwise.
    #[serde(default = "yes")]
    pub trajectories: bool,
    /// Whether `cancelOrder` stops it only at the next node of its base, not where
    /// it is.
    #[serde(default)]
    pub cancels_at_node: bool,
    /// The mode it starts in, which only `person` takes it out of. In one that takes
    /// no orders it refuses each.
    #[serde(default = "default_mode")]
    pub operating_mode: OperatingMode,
    /// The types of the loads its factsheet says it handles; empty, it names none. It takes
    /// on whatever it is told to pick.
    #[serde(default)]
    pub load_types: Vec<String>,
    /// Predefined actions it does not support, by name. Its factsheet leaves them
    /// out. `cancelOrder`, `startPause` and `stopPause` are every robot's.
    #[serde(default)]
    pub lacks: Vec<String>,
    /// How many times it fails to do an instant action it supports, by the action's
    /// name. After those it does it; with more than will ever come, it never does.
    #[serde(default)]
    pub refuses: BTreeMap<String, u32>,
    /// What each instant action goes through before it takes effect.
    #[serde(default)]
    pub instant_action_phases: Phases,
    /// Somebody at its panel, who pauses it and lets it go on. No instant action
    /// comes of that: only `paused` tells.
    #[serde(default)]
    pub panel: Panel,
    /// Somebody who takes it out of automatic with its key, over and over.
    #[serde(default)]
    pub person: Option<Person>,
    /// How far off the way of its order a person may leave it for it to go on by
    /// itself, m. Farther off it cannot.
    #[serde(default = "default_rejoin")]
    pub rejoins_within_m: f64,
    /// Nodes it cannot reach: it refuses an order with one.
    #[serde(default)]
    pub unreachable_nodes: Vec<String>,
    /// Loses every n-th order message as a weak radio would: nothing it sends tells
    /// the message came. 1 loses all, 0 none.
    #[serde(default)]
    pub lose_order_every: u32,
    /// Leaves out how much charge it has. The standard requires the field, so its
    /// states break the standard there and nowhere else.
    #[serde(default)]
    pub hide_charge: bool,
    /// Drops its connection without a word, over and over.
    #[serde(default)]
    pub drop_link: Option<DropLink>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Start {
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub theta: f64,
    pub map: String,
    /// The node it stands on, when it knows.
    #[serde(default)]
    pub node: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeldMap {
    pub id: String,
    pub version: String,
    #[serde(default = "yes")]
    pub enabled: bool,
}

impl HeldMap {
    #[must_use]
    pub fn reported(&self) -> Map {
        Map {
            map_id: self.id.clone(),
            map_version: self.version.clone(),
            map_status: if self.enabled {
                MapStatus::Enabled
            } else {
                MapStatus::Disabled
            },
        }
    }
}

/// How long an instant action is in each status before it takes effect, s. Without
/// any of them it takes effect as it comes, and is not reported before.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Phases {
    pub waiting_s: f64,
    pub initializing_s: f64,
    /// Only for the actions the standard gives something to do while 'RUNNING'
    /// (Table 5). The robot goes on as before meanwhile: it does not yet slow down
    /// for a `startPause` or a `cancelOrder`.
    pub running_s: f64,
}

/// When the pause button on the robot is pressed.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Panel {
    /// Pauses the robot each time it has gone this long without a pause, s.
    pub pauses_after_s: Option<f64>,
    /// Ends each pause after this long, s, whoever began it.
    pub resumes_after_s: Option<f64>,
    /// Whether a `stopPause` ends a pause begun at the panel. It fails otherwise.
    pub yields: bool,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            pauses_after_s: None,
            resumes_after_s: None,
            yields: true,
        }
    }
}

/// Somebody who turns the robot's key out of automatic and back.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Person {
    /// Takes the robot over each time it has been in automatic this long, s.
    pub takes_over_after_s: f64,
    /// Turns the key back this long after taking the robot over, s, or once it has
    /// been driven where it is wanted where that takes longer.
    pub gives_back_after_s: f64,
    /// 'INTERVENED', in which the robot keeps its order, or 'MANUAL', in which it
    /// clears it.
    pub mode: OperatingMode,
    /// Where the robot is driven, straight over the floor, one place each time the
    /// person takes it over and the first again after the last. It is left where it
    /// stands without any.
    #[serde(default)]
    pub drives_to: Vec<Place>,
}

/// A place on the robot's map.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    /// Without one the robot is left as it came.
    pub theta: Option<f64>,
}

/// A connection that breaks `after_s` s into it and stays broken for `for_s` s.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DropLink {
    pub after_s: f64,
    pub for_s: f64,
}

fn default_manufacturer() -> String {
    "Probe".to_owned()
}
const fn default_speed() -> f64 {
    1.5
}
const fn default_acceleration() -> f64 {
    0.5
}
const fn default_angular_speed() -> f64 {
    1.0
}
const fn default_transfer() -> f64 {
    5.0
}
const fn default_charge() -> f64 {
    80.0
}
const fn default_drain() -> f64 {
    0.01
}
const fn default_gain() -> f64 {
    0.1
}
const fn default_state_interval() -> f64 {
    1.0
}
const fn default_minimum_state_interval() -> f64 {
    0.1
}
const fn default_finds() -> f64 {
    2.0
}
const fn default_rejoin() -> f64 {
    0.5
}
const fn default_mode() -> OperatingMode {
    OperatingMode::Automatic
}
const fn yes() -> bool {
    true
}

impl Roster {
    /// Reads the roster at `path`.
    ///
    /// # Errors
    /// The file cannot be read, or [`Self::parse`] refuses it.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text =
            std::fs::read_to_string(path).map_err(|e| format!("roster {}: {e}", path.display()))?;
        Self::parse(&text, path.parent().unwrap_or(Path::new(".")))
            .map_err(|e| format!("roster {}: {e}", path.display()))
    }

    /// Reads a roster from `text`, its relative paths taken from `base`.
    ///
    /// # Errors
    /// Not TOML of the roster's shape; no robot, or one listed twice; a number no
    /// robot can have; an action the robot would do without that is none of its own
    /// or that every robot has; a person who takes a robot over into a mode that is
    /// not theirs to choose, or one that is never in automatic; more than one version
    /// of a map enabled; or a robot whose certificate and key do not come together,
    /// or are missing beside a CA.
    pub fn parse(text: &str, base: &Path) -> Result<Self, String> {
        let mut roster: Self = toml::from_str(text).map_err(|e| e.to_string())?;
        if roster.robots.is_empty() {
            return Err("lists no robot".to_owned());
        }
        let place = |p: &mut Option<PathBuf>| {
            if let Some(p) = p.as_mut() {
                *p = base.join(&*p);
            }
        };
        place(&mut roster.fleet.ca);
        let mut seen = HashSet::new();
        for robot in &mut roster.robots {
            place(&mut robot.cert);
            place(&mut robot.key);
            if !seen.insert(robot.id) {
                return Err(format!("robot {} is listed twice", robot.id));
            }
            robot
                .check(roster.fleet.ca.is_some())
                .map_err(|e| format!("robot {}: {e}", robot.serial_number))?;
        }
        Ok(roster)
    }
}

impl Person {
    fn check(&self) -> Result<(), String> {
        if !matches!(self.mode, OperatingMode::Intervened | OperatingMode::Manual) {
            return Err("person: mode must be INTERVENED or MANUAL".to_owned());
        }
        let times = [self.takes_over_after_s, self.gives_back_after_s];
        if !times.iter().all(|s| s.is_finite() && *s >= 0.0) {
            return Err("person: the times must not be negative".to_owned());
        }
        let finite = |p: &Place| {
            [p.x, p.y, p.theta.unwrap_or(0.0)]
                .iter()
                .all(|v| v.is_finite())
        };
        if !self.drives_to.iter().all(finite) {
            return Err("person: drives_to must be finite".to_owned());
        }
        Ok(())
    }
}

impl RobotConfig {
    fn check(&self, tls: bool) -> Result<(), String> {
        for (name, value) in [
            ("maximum_speed", self.maximum_speed),
            ("acceleration", self.acceleration),
            ("maximum_angular_speed", self.maximum_angular_speed),
            ("state_interval_s", self.state_interval_s),
        ] {
            if !(value.is_finite() && value > 0.0) {
                return Err(format!("{name} must be above 0"));
            }
        }
        for (name, value) in [
            ("transfer_s", self.transfer_s),
            ("drain_per_metre", self.drain_per_metre),
            ("charge_per_second", self.charge_per_second),
            ("minimum_state_interval_s", self.minimum_state_interval_s),
            ("minimum_order_interval_s", self.minimum_order_interval_s),
            ("waiting_s", self.instant_action_phases.waiting_s),
            ("initializing_s", self.instant_action_phases.initializing_s),
            ("running_s", self.instant_action_phases.running_s),
            ("pauses_after_s", self.panel.pauses_after_s.unwrap_or(0.0)),
            ("resumes_after_s", self.panel.resumes_after_s.unwrap_or(0.0)),
            ("rejoins_within_m", self.rejoins_within_m),
            ("finds_itself_within_m", self.finds_itself_within_m),
        ] {
            if !(value.is_finite() && value >= 0.0) {
                return Err(format!("{name} must not be negative"));
            }
        }
        if !(0.0..=100.0).contains(&self.start_charge) {
            return Err("start_charge must be 0 to 100".to_owned());
        }
        if ![self.start.x, self.start.y, self.start.theta]
            .iter()
            .all(|v| v.is_finite())
        {
            return Err("start must be finite".to_owned());
        }
        if let Some(person) = &self.person {
            person.check()?;
            if !self.operating_mode.runs_orders() {
                return Err("person: the robot is never in automatic".to_owned());
            }
        }
        if self
            .drop_link
            .is_some_and(|d| !(d.after_s > 0.0 && d.for_s >= 0.0 && (d.after_s + d.for_s) < 1e9))
        {
            return Err("drop_link needs after_s above 0 and for_s not negative".to_owned());
        }
        for name in &self.lacks {
            if !catalogue::known(name) {
                return Err(format!("lacks: no action {name}"));
            }
            if catalogue::MANDATORY.contains(&name.as_str()) {
                return Err(format!("lacks: every robot supports {name}"));
            }
        }
        if let Some(name) = self
            .refuses
            .keys()
            .find(|name| !catalogue::known_in(name, Scope::Instant))
        {
            return Err(format!("refuses: no instant action {name}"));
        }
        let mut enabled = HashSet::new();
        if let Some(twice) = self
            .maps
            .iter()
            .find(|m| m.enabled && !enabled.insert(&m.id))
        {
            return Err(format!("two versions of map {} are enabled", twice.id));
        }
        match (&self.cert, &self.key) {
            (None, None) if tls => {
                Err("a broker over TLS takes a robot only with its cert and key".to_owned())
            }
            (Some(_), Some(_)) | (None, None) => Ok(()),
            _ => Err("cert and key go together".to_owned()),
        }
    }

    /// The robot's topic `name`.
    ///
    /// A broker that keeps each robot to its own topics reads the robot from its
    /// certificate and takes only topics under `/tenants/<robot>/`.
    #[must_use]
    pub fn topic(&self, name: &str) -> String {
        format!("/tenants/{}/vda5050/{name}", self.id.simple())
    }
}

impl Fleet {
    /// The broker's host and port.
    ///
    /// # Errors
    /// It is not `host:port`.
    pub fn address(&self) -> Result<(String, u16), String> {
        self.broker
            .rsplit_once(':')
            .and_then(|(host, port)| Some((host.to_owned(), port.parse().ok()?)))
            .ok_or_else(|| format!("broker `{}`: expected host:port", self.broker))
    }

    /// How `robot` proves itself to the broker; `None` in plaintext.
    ///
    /// # Errors
    /// A file cannot be read, or holds no usable certificate or key.
    pub fn tls_for(
        &self,
        robot: &RobotConfig,
    ) -> Result<Option<Arc<rustls::ClientConfig>>, String> {
        let Some(ca) = &self.ca else {
            return Ok(None);
        };
        let read = |p: &PathBuf| std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()));
        let identity = match (&robot.cert, &robot.key) {
            (Some(cert), Some(key)) => Some((read(cert)?, read(key)?)),
            _ => None,
        };
        probe_tls::rustls_client_config(&probe_tls::ClientTlsMaterial {
            ca_pem: read(ca)?,
            identity,
        })
        .map(Some)
        .map_err(|e| format!("robot {}: TLS: {e:#}", robot.serial_number))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROBOT: &str = r#"
[[robots]]
id = "11111111-1111-1111-1111-111111111111"
serial_number = "V1"
start = { x = 1.0, y = 2.0, map = "m" }
maps = [{ id = "m", version = "1" }]
"#;

    fn parse(text: &str) -> Result<Roster, String> {
        Roster::parse(text, Path::new("site"))
    }

    fn plain(more: &str) -> String {
        format!("[fleet]\nbroker = \"127.0.0.1:1883\"\n{ROBOT}{more}")
    }

    #[test]
    fn a_robot_needs_only_its_name_place_and_maps() {
        let roster = parse(&plain("")).unwrap();
        assert_eq!(
            roster.fleet.address().unwrap(),
            ("127.0.0.1".to_owned(), 1883)
        );
        let robot = &roster.robots[0];
        assert!(roster.fleet.tls_for(robot).unwrap().is_none());
        assert_eq!(
            robot.topic("order"),
            "/tenants/11111111111111111111111111111111/vda5050/order"
        );
        assert!(robot.trajectories && !robot.hide_charge && robot.lose_order_every == 0);
    }

    #[test]
    fn the_example_roster_is_one() {
        let roster = parse(include_str!("../example-roster.toml")).unwrap();
        assert_eq!(roster.robots.len(), 5);
    }

    #[test]
    fn a_roster_refuses_what_would_fail_later() {
        let tls = format!("[fleet]\nbroker = \"b:1\"\nca = \"ca.crt\"\n{ROBOT}");
        for (text, why) in [
            (plain(ROBOT), "listed twice"),
            (plain("maximum_speed = 0.0\n"), "maximum_speed"),
            (plain("start_charge = 101.0\n"), "start_charge"),
            (plain("modle = 1\n"), "unknown field"),
            (plain("cert = \"a.crt\"\n"), "go together"),
            (
                plain("minimum_state_interval_s = -1.0\n"),
                "minimum_state_interval_s",
            ),
            (
                plain("instant_action_phases = { running_s = -1.0 }\n"),
                "running_s",
            ),
            (
                plain("panel = { pauses_after_s = nan }\n"),
                "pauses_after_s",
            ),
            (
                plain(
                    "person = { takes_over_after_s = 1.0, gives_back_after_s = 1.0, mode = \"SERVICE\" }\n",
                ),
                "INTERVENED or MANUAL",
            ),
            (
                plain(
                    "operating_mode = \"MANUAL\"\nperson = { takes_over_after_s = 1.0, gives_back_after_s = 1.0, mode = \"MANUAL\" }\n",
                ),
                "never in automatic",
            ),
            (plain("lacks = [\"dance\"]\n"), "no action dance"),
            (plain("lacks = [\"stopPause\"]\n"), "every robot"),
            (plain("refuses = { pick = 1 }\n"), "no instant action pick"),
            (
                plain("drop_link = { after_s = 0.0, for_s = 1.0 }\n"),
                "drop_link",
            ),
            (tls, "cert and key"),
        ] {
            let err = parse(&text).unwrap_err();
            assert!(err.contains(why), "{why}: {err}");
        }
        let two = plain("").replace(
            "maps = [{ id = \"m\", version = \"1\" }]",
            "maps = [{ id = \"m\", version = \"1\" }, { id = \"m\", version = \"2\" }]",
        );
        assert!(parse(&two).unwrap_err().contains("two versions"));
    }
}
