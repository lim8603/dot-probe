//! The roster: which virtual robots one simulator runs, and how each reaches its
//! fleet. See ADR-070.
//!
//! ```toml
//! # The fleet's brokers, a redundant pair's two tried in turn, and the CA their
//! # certificate is checked against. Without `[fleet]` the robots run unlinked;
//! # without `ca` they speak plaintext, which a fleet's broker takes only in a test
//! # build.
//! [fleet]
//! brokers = ["127.0.0.1:1883"]
//! ca = "certs/ca.crt"
//!
//! # Each robot keeps what outlasts a run in `<data_dir>/<robot id>/`; nothing is
//! # kept when absent.
//! data_dir = "robot-sim-data"
//!
//! [[robots]]
//! id = "11111111-1111-1111-1111-111111111111"  # its id in the fleet's roster
//! model = "models/amr.toml"       # a simulated model; the virtual default when absent
//! start = { x = 14.0, y = 30.0 }  # where it starts; the model's own when absent
//! start_soc = 0.55                # its battery's charge at start, 0 to 1; the
//!                                 # model's own when absent
//! cert = "certs/robot-1111.crt"   # its own certificate: the broker reads the
//! key = "certs/robot-1111.key"    # robot's tenant from it
//! ```
//!
//! A relative path is read from the roster file's folder, so the roster means the
//! same whatever folder the simulator is started in.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use probe_robot_server::fleet_link::mqtt::Brokers;
use probe_runtime::config::StartPose;
use serde::Deserialize;

/// What the roster file holds.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RosterFile {
    #[serde(default)]
    fleet: Option<FleetFile>,
    #[serde(default)]
    data_dir: Option<PathBuf>,
    robots: Vec<RobotFile>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FleetFile {
    brokers: Vec<String>,
    #[serde(default)]
    ca: Option<PathBuf>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RobotFile {
    id: uuid::Uuid,
    #[serde(default)]
    model: Option<PathBuf>,
    #[serde(default)]
    start: Option<StartPose>,
    #[serde(default)]
    start_soc: Option<f64>,
    #[serde(default)]
    body: Option<BodyFile>,
    #[serde(default)]
    side_margin_m: Option<f64>,
    #[serde(default)]
    cert: Option<PathBuf>,
    #[serde(default)]
    key: Option<PathBuf>,
}

/// A robot's body as the roster gives it, m.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BodyFile {
    length_m: f64,
    width_m: f64,
}

/// How far a robot's safety fields reach past its body's sides when the roster
/// leaves it out, m: the wider end of what sites set, so a drill is not more
/// lenient than the site. See ADR-101.
pub const DEFAULT_SIDE_MARGIN_M: f64 = 0.3;

/// One virtual robot, its paths resolved.
#[derive(Debug, Clone, PartialEq)]
pub struct RosterRobot {
    pub id: uuid::Uuid,
    /// Its model file; the virtual default when `None`.
    pub model: Option<PathBuf>,
    pub start: Option<StartPose>,
    /// Its battery's charge at start, `[0, 1]`; the model's own when `None`.
    pub start_soc: Option<f64>,
    /// Its body, for the world to place; without one the world does not see it.
    pub body: Option<probe_robot::Body>,
    /// How far its safety fields reach past its body's sides, m.
    pub side_margin_m: f64,
    /// Its certificate and key.
    pub identity: Option<(PathBuf, PathBuf)>,
    /// Where it keeps what outlasts a run.
    pub data_dir: Option<PathBuf>,
}

/// Where the fleet's brokers are, paths resolved.
#[derive(Debug, Clone, PartialEq)]
pub struct RosterFleet {
    pub brokers: Vec<(String, u16)>,
    pub ca: Option<PathBuf>,
}

/// A roster read and checked.
#[derive(Debug, Clone, PartialEq)]
pub struct Roster {
    pub fleet: Option<RosterFleet>,
    pub robots: Vec<RosterRobot>,
}

impl Roster {
    /// Reads the roster at `path`.
    ///
    /// # Errors
    /// The file cannot be read, or [`Self::parse`] refuses it.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text =
            std::fs::read_to_string(path).map_err(|e| format!("roster {}: {e}", path.display()))?;
        let base = path.parent().unwrap_or_else(|| Path::new("."));
        Self::parse(&text, base).map_err(|e| format!("roster {}: {e}", path.display()))
    }

    /// Reads a roster from `text`, its relative paths taken from `base`.
    ///
    /// # Errors
    /// Not TOML of the roster's shape; no robot; a robot listed twice; a broker not
    /// `host:port`; a certificate without its key or the other way round; or, with a
    /// CA, a robot without its own certificate, which the broker would refuse.
    pub fn parse(text: &str, base: &Path) -> Result<Self, String> {
        let file: RosterFile = toml::from_str(text).map_err(|e| e.to_string())?;
        if file.robots.is_empty() {
            return Err("lists no robot".to_owned());
        }
        let at = |p: PathBuf| if p.is_absolute() { p } else { base.join(p) };
        let fleet = file
            .fleet
            .map(|fleet| {
                if fleet.brokers.is_empty() {
                    return Err("[fleet] names no broker".to_owned());
                }
                let brokers = fleet
                    .brokers
                    .iter()
                    .map(|a| parse_addr(a))
                    .collect::<Result<_, _>>()?;
                Ok(RosterFleet {
                    brokers,
                    ca: fleet.ca.map(at),
                })
            })
            .transpose()?;
        let data_dir = file.data_dir.map(at);
        let tls = fleet.as_ref().is_some_and(|f| f.ca.is_some());
        let mut seen = HashSet::new();
        let robots = file
            .robots
            .into_iter()
            .map(|robot| {
                if !seen.insert(robot.id) {
                    return Err(format!("robot {} is listed twice", robot.id));
                }
                let identity = match (robot.cert, robot.key) {
                    (Some(cert), Some(key)) => Some((at(cert), at(key))),
                    (None, None) => None,
                    _ => return Err(format!("robot {}: cert and key go together", robot.id)),
                };
                if tls && identity.is_none() {
                    return Err(format!(
                        "robot {}: the fleet's broker takes a robot only with its own \
                         certificate (cert, key)",
                        robot.id
                    ));
                }
                let positive = |v: f64| v.is_finite() && v > 0.0;
                let body = robot
                    .body
                    .map(|b| {
                        if positive(b.length_m) && positive(b.width_m) {
                            Ok(probe_robot::Body {
                                length_m: b.length_m,
                                width_m: b.width_m,
                            })
                        } else {
                            Err(format!("robot {}: body sides must be above 0", robot.id))
                        }
                    })
                    .transpose()?;
                if robot
                    .start_soc
                    .is_some_and(|soc| !(soc.is_finite() && (0.0..=1.0).contains(&soc)))
                {
                    return Err(format!("robot {}: start_soc must be 0 to 1", robot.id));
                }
                let side_margin_m = robot.side_margin_m.unwrap_or(DEFAULT_SIDE_MARGIN_M);
                if !(side_margin_m.is_finite() && side_margin_m >= 0.0) {
                    return Err(format!(
                        "robot {}: side_margin_m must not be negative",
                        robot.id
                    ));
                }
                Ok(RosterRobot {
                    id: robot.id,
                    model: robot.model.map(at),
                    start: robot.start,
                    start_soc: robot.start_soc,
                    body,
                    side_margin_m,
                    identity,
                    data_dir: data_dir.as_ref().map(|d| d.join(robot.id.to_string())),
                })
            })
            .collect::<Result<_, _>>()?;
        Ok(Self { fleet, robots })
    }
}

impl RosterFleet {
    /// The brokers as `robot` reaches them: over mutual TLS with its own certificate
    /// when the roster names a CA.
    ///
    /// # Errors
    /// A CA, certificate or key that cannot be read or does not make a TLS
    /// identity.
    pub fn brokers_for(&self, robot: &RosterRobot) -> Result<Brokers, String> {
        let tls = match &self.ca {
            None => None,
            Some(ca) => {
                let material = probe_tls::ClientTlsMaterial {
                    ca_pem: read(ca)?,
                    identity: match &robot.identity {
                        Some((cert, key)) => Some((read(cert)?, read(key)?)),
                        None => None,
                    },
                };
                Some(
                    probe_tls::rustls_client_config(&material)
                        .map_err(|e| format!("robot {}: TLS: {e:#}", robot.id))?,
                )
            }
        };
        Ok(Brokers {
            addrs: self.brokers.clone(),
            tls,
        })
    }
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn parse_addr(addr: &str) -> Result<(String, u16), String> {
    let (host, port) = addr
        .rsplit_once(':')
        .ok_or_else(|| format!("broker `{addr}`: expected host:port"))?;
    let port = port.parse().map_err(|e| format!("broker `{addr}`: {e}"))?;
    Ok((host.to_owned(), port))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID_A: &str = "11111111-1111-1111-1111-111111111111";
    const ID_B: &str = "22222222-2222-2222-2222-222222222222";

    fn parse(text: &str) -> Result<Roster, String> {
        Roster::parse(text, Path::new("/site"))
    }

    #[test]
    fn a_roster_resolves_its_paths_from_its_own_folder() {
        let abs_key = std::env::temp_dir().join("a.key");
        let roster = parse(&format!(
            r#"
data_dir = "data"
[fleet]
brokers = ["10.0.0.1:1883", "10.0.0.2:1883"]
ca = "certs/ca.crt"
[[robots]]
id = "{ID_A}"
model = "models/amr.toml"
start = {{ x = 14.0, y = 30.0 }}
start_soc = 0.55
cert = "certs/a.crt"
key = {abs_key:?}
"#
        ))
        .unwrap();
        let fleet = roster.fleet.unwrap();
        assert_eq!(
            fleet.brokers,
            vec![("10.0.0.1".to_owned(), 1883), ("10.0.0.2".to_owned(), 1883)]
        );
        assert_eq!(fleet.ca, Some(Path::new("/site").join("certs/ca.crt")));
        let robot = &roster.robots[0];
        assert_eq!(
            robot.model,
            Some(Path::new("/site").join("models/amr.toml"))
        );
        assert_eq!(
            robot.identity,
            Some((Path::new("/site").join("certs/a.crt"), abs_key))
        );
        assert_eq!(
            robot.data_dir,
            Some(Path::new("/site").join("data").join(ID_A))
        );
        assert_eq!(
            robot.start.map(|s| (s.x, s.y, s.theta)),
            Some((14.0, 30.0, 0.0))
        );
        assert_eq!(robot.start_soc, Some(0.55));
    }

    #[test]
    fn a_robot_without_a_fleet_runs_unlinked_and_keeps_nothing() {
        let roster = parse(&format!("[[robots]]\nid = \"{ID_A}\"\n")).unwrap();
        assert_eq!(roster.fleet, None);
        assert_eq!(roster.robots[0].data_dir, None);
        assert_eq!(roster.robots[0].identity, None);
        assert_eq!(roster.robots[0].start_soc, None, "the model's own charge");
    }

    #[test]
    fn a_roster_refuses_what_would_fail_later() {
        let tls = "[fleet]\nbrokers = [\"127.0.0.1:1883\"]\nca = \"ca.crt\"\n";
        for (text, why) in [
            ("robots = []\n".to_owned(), "lists no robot"),
            (
                format!("[[robots]]\nid = \"{ID_A}\"\n[[robots]]\nid = \"{ID_A}\"\n"),
                "listed twice",
            ),
            (
                format!("[[robots]]\nid = \"{ID_A}\"\ncert = \"a.crt\"\n"),
                "go together",
            ),
            (
                format!("{tls}[[robots]]\nid = \"{ID_A}\"\n"),
                "its own certificate",
            ),
            (
                format!("[fleet]\nbrokers = []\n[[robots]]\nid = \"{ID_A}\"\n"),
                "names no broker",
            ),
            (
                format!("[fleet]\nbrokers = [\"nowhere\"]\n[[robots]]\nid = \"{ID_A}\"\n"),
                "host:port",
            ),
            (
                format!("[[robots]]\nid = \"{ID_A}\"\nmodle = \"x\"\n"),
                "unknown field",
            ),
            (
                format!("[[robots]]\nid = \"{ID_A}\"\nstart_soc = 1.2\n"),
                "start_soc must be 0 to 1",
            ),
            (
                format!("[[robots]]\nid = \"{ID_A}\"\nstart_soc = -0.1\n"),
                "start_soc must be 0 to 1",
            ),
        ] {
            let err = parse(&text).unwrap_err();
            assert!(err.contains(why), "{why}: {err}");
        }
    }

    #[test]
    fn plaintext_robots_need_no_certificate() {
        let roster = parse(&format!(
            "[fleet]\nbrokers = [\"127.0.0.1:1883\"]\n[[robots]]\nid = \"{ID_A}\"\n[[robots]]\nid = \"{ID_B}\"\n"
        ))
        .unwrap();
        let fleet = roster.fleet.unwrap();
        let brokers = fleet.brokers_for(&roster.robots[1]).unwrap();
        assert!(brokers.tls.is_none());
        assert_eq!(brokers.addrs, vec![("127.0.0.1".to_owned(), 1883)]);
    }
}
