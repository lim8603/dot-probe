//! Pointing the OS time service where the server says (ADR-080).
//!
//! The agent does not discipline the clock itself: chrony (Linux) and w32time (Windows) slew,
//! step and learn the drift. The agent only writes their configuration, asks for an immediate
//! resync and reads their state. This module decides *what* to write and run and how to read
//! the answers; running it is [`apply`], which needs the rights to change the host's time
//! settings (root, or an administrator service account).

use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::Command;

/// What this host does for time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Role {
    /// The server's own host: serve NTP to the others, following `upstream` (the site NTP) or,
    /// when empty, its own clock.
    Serve {
        /// Site NTP servers; empty = this host's clock is the reference.
        upstream: Vec<String>,
    },
    /// Any other host: follow the server's host and nothing else.
    Follow {
        /// The server's host.
        server: String,
    },
}

impl Role {
    /// Refuses a host that is not a bare name or address.
    ///
    /// Hosts are written into chrony's configuration one per line and handed to `w32tm` as
    /// one space-separated list, so a newline or a space would add directives or peers of the
    /// caller's choosing to a file the time service runs as root.
    ///
    /// # Errors
    ///
    /// The first host that is empty, too long for a DNS name, or holds anything but ASCII
    /// letters, digits, `.`, `-`, `_` and `:` (an IPv6 literal).
    pub fn check_hosts(&self) -> Result<(), String> {
        let hosts: &[String] = match self {
            Self::Serve { upstream } => upstream,
            Self::Follow { server } => std::slice::from_ref(server),
        };
        for host in hosts {
            let bare = !host.is_empty()
                && host.len() <= 253
                && host
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b':'));
            if !bare {
                return Err(format!(
                    "`{}` is not a host name or address",
                    host.escape_debug()
                ));
            }
        }
        Ok(())
    }
}

/// The OS time service's view.
#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    /// The service says it is synchronised to a source.
    pub synced: bool,
    /// What it follows, as the service names it.
    pub source: String,
    /// Distance from a reference clock, as NTP counts it.
    pub stratum: Option<u32>,
    /// How far the system clock is from the source, when the service says.
    pub offset_ms: Option<f64>,
}

/// One thing to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Replace a file.
    Write {
        /// Where.
        path: PathBuf,
        /// Everything it holds.
        contents: String,
    },
    /// Run a tool; a non-zero exit fails the step.
    Run {
        /// The tool.
        program: String,
        /// Its arguments.
        args: Vec<String>,
    },
}

fn run(program: &str, args: &[&str]) -> Step {
    Step::Run {
        program: program.to_owned(),
        args: args.iter().map(|a| (*a).to_owned()).collect(),
    }
}

// ── chrony ──────────────────────────────────────────────────────────────

/// Where the agent's chrony drop-in goes; `PROBE_AGENT_CHRONY_CONF` overrides.
pub const CHRONY_CONF: &str = "/etc/chrony/conf.d/probe.conf";

/// The drop-in for `role`.
///
/// The site's own `pool` or `server` lines in the main file are not ours to delete; a host that
/// still has them follows two references, which [`chrony_status`] cannot tell apart, so the
/// install procedure removes them (T3e).
#[must_use]
pub fn chrony_conf(role: &Role) -> String {
    let mut out =
        String::from("# Written by probe-agent (ADR-080); changes here are overwritten.\n");
    match role {
        Role::Serve { upstream } => {
            for host in upstream {
                let _ = writeln!(out, "server {host} iburst");
            }
            if upstream.is_empty() {
                // No outside reference: this clock is the site's.
                out.push_str("local stratum 10\n");
            }
            out.push_str("allow\n");
        }
        Role::Follow { server } => {
            let _ = writeln!(out, "server {server} iburst prefer");
        }
    }
    // Step once at start-up when far off; slew afterwards.
    out.push_str("makestep 1.0 3\n");
    out
}

/// Marks a line this module turned off in the main file.
const DISABLED: &str = "# disabled by probe-agent (ADR-080): ";

/// The main chrony file with every other time source turned off and the drop-in included;
/// `None` when it already is.
///
/// One reference per host (ADR-080 D1): a distribution's `pool`, `server`, `peer` or
/// `sourcedir` (DHCP-provided servers) would give the host a second one. Lines are commented,
/// not deleted, so a person can see what was there. Red Hat family files read no `conf.d`, so
/// the drop-in is included by path when no `confdir` or `include` already reaches it.
#[must_use]
pub fn chrony_main(text: &str, drop_in: &std::path::Path) -> Option<String> {
    let dir = drop_in
        .parent()
        .map(|d| d.to_string_lossy().into_owned())
        .unwrap_or_default();
    let file = drop_in.to_string_lossy();
    let glob = format!("{dir}/*.conf");
    let mut reached = false;
    let mut out = String::new();
    for line in text.lines() {
        let mut words = line.split_whitespace();
        match words.next() {
            Some("pool" | "server" | "peer" | "sourcedir") => out.push_str(DISABLED),
            Some("confdir") if words.any(|d| d.trim_end_matches('/') == dir) => reached = true,
            Some("include") if words.next().is_some_and(|p| p == file || p == glob) => {
                reached = true;
            }
            _ => {}
        }
        out.push_str(line);
        out.push('\n');
    }
    if !reached {
        let _ = writeln!(out, "include {file}");
    }
    (out != text).then_some(out)
}

/// Reads `chronyc -n -c tracking`: CSV, reference address second, stratum third, system time offset
/// (seconds) fifth, leap status last.
#[must_use]
pub fn chrony_status(csv: &str) -> Option<Status> {
    let fields: Vec<&str> = csv.lines().next()?.split(',').collect();
    if fields.len() < 14 {
        return None;
    }
    let leap = fields[fields.len() - 1].trim();
    Some(Status {
        synced: !leap.eq_ignore_ascii_case("Not synchronised"),
        source: fields[1].to_owned(),
        stratum: fields[2].parse().ok(),
        offset_ms: fields[4].parse::<f64>().ok().map(|s| s * 1000.0),
    })
}

// ── w32time ─────────────────────────────────────────────────────────────

const NTP_SERVER_KEY: &str =
    r"HKLM\SYSTEM\CurrentControlSet\Services\W32Time\TimeProviders\NtpServer";

const W32TIME_CONFIG_KEY: &str = r"HKLM\SYSTEM\CurrentControlSet\Services\W32Time\Config";

/// Rule name for the NTP port the server's host opens.
const FIREWALL_RULE: &str = "name=Probe NTP (ADR-080)";

/// Steps that set w32time for `role`.
///
/// Both roles take Microsoft's high-accuracy settings (poll every 64 s, update often, correct
/// frequency fast); the defaults drift by seconds. The server's host opens UDP 123.
#[must_use]
pub fn w32time_steps(role: &Role) -> Vec<Step> {
    let mut steps = w32time_accuracy();
    if matches!(role, Role::Serve { .. }) {
        steps.extend(ntp_port_open());
    }
    match role {
        Role::Serve { upstream } => {
            steps.push(run(
                "reg",
                &[
                    "add",
                    NTP_SERVER_KEY,
                    "/v",
                    "Enabled",
                    "/t",
                    "REG_DWORD",
                    "/d",
                    "1",
                    "/f",
                ],
            ));
            if upstream.is_empty() {
                // Own clock as the reference, announced as reliable.
                steps.push(run(
                    "w32tm",
                    &["/config", "/syncfromflags:NO", "/reliable:YES", "/update"],
                ));
            } else {
                let peers = peer_list(upstream);
                steps.push(run(
                    "w32tm",
                    &[
                        "/config",
                        &format!("/manualpeerlist:{peers}"),
                        "/syncfromflags:MANUAL",
                        "/reliable:YES",
                        "/update",
                    ],
                ));
            }
        }
        Role::Follow { server } => {
            steps.push(run(
                "reg",
                &[
                    "add",
                    NTP_SERVER_KEY,
                    "/v",
                    "Enabled",
                    "/t",
                    "REG_DWORD",
                    "/d",
                    "0",
                    "/f",
                ],
            ));
            steps.push(run(
                "w32tm",
                &[
                    "/config",
                    &format!(
                        "/manualpeerlist:{}",
                        peer_list(std::slice::from_ref(server))
                    ),
                    "/syncfromflags:MANUAL",
                    "/reliable:NO",
                    "/update",
                ],
            ));
        }
    }
    // Workstations ship with the service on demand-start; it must run to serve or follow. The
    // NTP server provider is read at service start. `w32tm` answers 0 even when it fails, so
    // success is judged by reading the status afterwards, not by these exits.
    steps.push(run("sc", &["config", "w32time", "start=", "auto"]));
    steps.push(run("net", &["stop", "w32time"]));
    steps.push(run("net", &["start", "w32time"]));
    steps
}

/// Microsoft's high-accuracy w32time values.
fn w32time_accuracy() -> Vec<Step> {
    [
        ("MinPollInterval", "6"),
        ("MaxPollInterval", "6"),
        ("UpdateInterval", "100"),
        ("FrequencyCorrectRate", "2"),
    ]
    .into_iter()
    .map(|(name, value)| {
        let args = [
            "add",
            W32TIME_CONFIG_KEY,
            "/v",
            name,
            "/t",
            "REG_DWORD",
            "/d",
            value,
            "/f",
        ];
        run("reg", &args)
    })
    .collect()
}

/// UDP 123 inbound; deleted first so repeated roles leave one rule.
fn ntp_port_open() -> [Step; 2] {
    [
        run(
            "netsh",
            &["advfirewall", "firewall", "delete", "rule", FIREWALL_RULE],
        ),
        run(
            "netsh",
            &[
                "advfirewall",
                "firewall",
                "add",
                "rule",
                FIREWALL_RULE,
                "dir=in",
                "action=allow",
                "protocol=UDP",
                "localport=123",
            ],
        ),
    ]
}

/// `host,0x8 host,0x8`: client mode, one space-separated list.
fn peer_list(hosts: &[String]) -> String {
    hosts
        .iter()
        .map(|h| format!("{h},0x8"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Reads `w32tm /query /status`.
///
/// The labels are translated with the OS language, so the lines are read by position, which
/// the tool keeps: leap indicator first, stratum second, source eighth. The leap indicator 3
/// means not synchronised.
#[must_use]
pub fn w32time_status(text: &str) -> Option<Status> {
    let values: Vec<&str> = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.split_once(':').map_or("", |(_, v)| v.trim()))
        .collect();
    let number = |v: &str| {
        v.chars()
            .take_while(char::is_ascii_digit)
            .collect::<String>()
            .parse::<u32>()
            .ok()
    };
    let leap = number(values.first()?)?;
    Some(Status {
        synced: leap != 3,
        source: values.get(7).map(|s| (*s).to_owned()).unwrap_or_default(),
        stratum: values.get(1).and_then(|v| number(v)),
        offset_ms: None,
    })
}

// ── running ─────────────────────────────────────────────────────────────

/// Why the time service could not be set or read.
#[derive(Debug, thiserror::Error)]
pub enum TimeError {
    /// Neither chrony nor w32time: the OS named.
    #[error("this OS has no time service the agent knows ({0})")]
    Unsupported(String),
    /// A step failed, with what the tool said.
    #[error("{0}")]
    Failed(String),
}

/// Runs `steps`, stopping at the first failure with what the tool said.
///
/// # Errors
///
/// The first step that fails, with its output (a missing right reads as the tool's own
/// "access denied").
pub fn execute(steps: &[Step]) -> Result<(), TimeError> {
    for step in steps {
        match step {
            Step::Write { path, contents } => {
                if let Some(dir) = path.parent() {
                    std::fs::create_dir_all(dir).map_err(|e| {
                        TimeError::Failed(format!("cannot create {}: {e}", dir.display()))
                    })?;
                }
                std::fs::write(path, contents).map_err(|e| {
                    TimeError::Failed(format!("cannot write {}: {e}", path.display()))
                })?;
            }
            // Stopping a service that is not running, or deleting a rule that is not there, is
            // not a failure of the plan.
            Step::Run { program, args }
                if (program == "net" && args.first().is_some_and(|a| a == "stop"))
                    || (program == "netsh" && args.get(2).is_some_and(|a| a == "delete")) =>
            {
                let _ = output(program, args);
            }
            Step::Run { program, args } => {
                output(program, args)?;
            }
        }
    }
    Ok(())
}

fn output(program: &str, args: &[String]) -> Result<String, TimeError> {
    let out = Command::new(program)
        .args(args)
        .output()
        .map_err(|e| TimeError::Failed(format!("cannot run {program}: {e}")))?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    if out.status.success() {
        Ok(text)
    } else {
        Err(TimeError::Failed(format!(
            "{program} {} failed: {}{}",
            args.join(" "),
            text.trim(),
            String::from_utf8_lossy(&out.stderr).trim()
        )))
    }
}

/// The distribution's main chrony file: Debian family first, then Red Hat family.
fn chrony_main_path() -> Option<PathBuf> {
    ["/etc/chrony/chrony.conf", "/etc/chrony.conf"]
        .into_iter()
        .map(PathBuf::from)
        .find(|p| p.exists())
}

fn chrony_conf_path() -> PathBuf {
    std::env::var_os("PROBE_AGENT_CHRONY_CONF")
        .map_or_else(|| PathBuf::from(CHRONY_CONF), PathBuf::from)
}

/// `chronyd` on Red Hat family systems, `chrony` on Debian family.
fn chrony_unit() -> &'static str {
    let rhel = [
        "/usr/lib/systemd/system/chronyd.service",
        "/lib/systemd/system/chronyd.service",
    ];
    if rhel.iter().any(|p| std::path::Path::new(p).exists()) {
        "chronyd"
    } else {
        "chrony"
    }
}

/// Where the time settings go: the OS for the agent binary, a stand-in for tests. A surface
/// built without one refuses, so no test can touch the machine's clock settings.
pub trait Backend: Send + Sync {
    /// See [`apply`].
    ///
    /// # Errors
    ///
    /// Why the role could not be set.
    fn apply(&self, role: &Role) -> Result<(), TimeError>;
    /// See [`resync`].
    ///
    /// # Errors
    ///
    /// Why the service could not be asked.
    fn resync(&self) -> Result<(), TimeError>;
    /// See [`status`].
    ///
    /// # Errors
    ///
    /// Why the state could not be read.
    fn status(&self) -> Result<Status, TimeError>;
    /// How long a change may take to show as synchronised to its source.
    fn settle_within(&self) -> std::time::Duration {
        SETTLE_WITHIN
    }
}

/// How long the OS service gets to show a change as synchronised: restarted, chrony polls
/// its source a few times before it trusts it.
pub const SETTLE_WITHIN: std::time::Duration = std::time::Duration::from_secs(15);

/// Whether `source`, as the service names it, is one of `names`. w32time adds the peer's
/// mode flags (`host,0x8`).
#[must_use]
pub fn is_source(source: &str, names: &[String]) -> bool {
    let seen = source.split(',').next().unwrap_or_default().trim();
    !seen.is_empty() && names.iter().any(|n| n.eq_ignore_ascii_case(seen))
}

/// `hosts` with every address they resolve to, for [`is_source`]: chrony names its source
/// by address. Blocking.
#[must_use]
pub fn source_names(hosts: &[String]) -> Vec<String> {
    use std::net::ToSocketAddrs as _;
    let mut names = hosts.to_vec();
    for host in hosts {
        if let Ok(addresses) = (host.as_str(), 123).to_socket_addrs() {
            names.extend(addresses.map(|a| a.ip().to_string()));
        }
    }
    names
}

/// The host's own time service (chrony, w32time).
#[derive(Debug, Default)]
pub struct Os;

impl Backend for Os {
    fn apply(&self, role: &Role) -> Result<(), TimeError> {
        apply(role)
    }
    fn resync(&self) -> Result<(), TimeError> {
        resync()
    }
    fn status(&self) -> Result<Status, TimeError> {
        status()
    }
}

/// No backend: every call refuses with the reason.
#[derive(Debug, Default)]
pub struct Unset;

impl Backend for Unset {
    fn apply(&self, _role: &Role) -> Result<(), TimeError> {
        Err(Self::refusal())
    }
    fn resync(&self) -> Result<(), TimeError> {
        Err(Self::refusal())
    }
    fn status(&self) -> Result<Status, TimeError> {
        Err(Self::refusal())
    }
}

impl Unset {
    fn refusal() -> TimeError {
        TimeError::Failed("this agent was started without access to the time service".to_owned())
    }
}

/// Points this host's time service according to `role`. Blocking.
///
/// # Errors
///
/// [`TimeError::Unsupported`] off Linux and Windows; otherwise the first failing step.
pub fn apply(role: &Role) -> Result<(), TimeError> {
    match std::env::consts::OS {
        "linux" => {
            let drop_in = chrony_conf_path();
            let main = chrony_main_path().ok_or_else(|| {
                TimeError::Failed("chrony is not installed (no chrony.conf)".to_owned())
            })?;
            let text = std::fs::read_to_string(&main)
                .map_err(|e| TimeError::Failed(format!("cannot read {}: {e}", main.display())))?;
            let mut steps = Vec::new();
            if let Some(contents) = chrony_main(&text, &drop_in) {
                steps.push(Step::Write {
                    path: main,
                    contents,
                });
            }
            steps.push(Step::Write {
                path: drop_in,
                contents: chrony_conf(role),
            });
            steps.push(run("systemctl", &["restart", chrony_unit()]));
            execute(&steps)
        }
        "windows" => execute(&w32time_steps(role)),
        other => Err(TimeError::Unsupported(other.to_owned())),
    }
}

/// Asks the service to measure again and step to it now. Blocking.
///
/// # Errors
///
/// As [`apply`].
pub fn resync() -> Result<(), TimeError> {
    match std::env::consts::OS {
        "linux" => {
            execute(&[run("chronyc", &["-a", "burst", "4/4"])])?;
            // The burst's four samples arrive over a few seconds.
            std::thread::sleep(std::time::Duration::from_secs(6));
            execute(&[run("chronyc", &["-a", "makestep"])])
        }
        "windows" => execute(&[run("w32tm", &["/resync", "/force"])]),
        other => Err(TimeError::Unsupported(other.to_owned())),
    }
}

/// The service's state. Blocking.
///
/// # Errors
///
/// As [`apply`], or when the answer cannot be read.
pub fn status() -> Result<Status, TimeError> {
    let (text, parse): (String, fn(&str) -> Option<Status>) = match std::env::consts::OS {
        "linux" => (
            output(
                "chronyc",
                &["-n".to_owned(), "-c".to_owned(), "tracking".to_owned()],
            )?,
            chrony_status,
        ),
        "windows" => (
            output("w32tm", &["/query".to_owned(), "/status".to_owned()])?,
            w32time_status,
        ),
        other => return Err(TimeError::Unsupported(other.to_owned())),
    };
    parse(&text)
        .ok_or_else(|| TimeError::Failed(format!("cannot read the time service: {}", text.trim())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_host_that_would_add_a_line_or_a_peer_is_refused() {
        for bad in [
            "10.0.0.1\ncmdallow all",
            "10.0.0.1 iburst",
            "a\rb",
            "",
            "ntp;x",
        ] {
            let follow = Role::Follow {
                server: bad.to_owned(),
            };
            assert!(follow.check_hosts().is_err(), "{bad:?}");
            let serve = Role::Serve {
                upstream: vec!["ntp.site.local".to_owned(), bad.to_owned()],
            };
            assert!(serve.check_hosts().is_err(), "{bad:?}");
        }
        for good in ["10.0.0.1", "fd00::1", "ntp-1.site.local", "time_server"] {
            let follow = Role::Follow {
                server: good.to_owned(),
            };
            assert_eq!(follow.check_hosts(), Ok(()), "{good}");
        }
        assert_eq!(Role::Serve { upstream: vec![] }.check_hosts(), Ok(()));
    }

    #[test]
    fn a_follower_follows_only_the_server() {
        let conf = chrony_conf(&Role::Follow {
            server: "10.0.0.2".to_owned(),
        });
        assert!(conf.contains("server 10.0.0.2 iburst prefer\n"));
        assert!(!conf.contains("allow"), "a follower serves nobody");
        assert!(!conf.contains("local stratum"));
        assert_eq!(conf.matches("server ").count(), 1);
    }

    #[test]
    fn the_server_host_follows_the_site_ntp_or_its_own_clock_and_serves_either_way() {
        let site = chrony_conf(&Role::Serve {
            upstream: vec!["ntp1".to_owned(), "ntp2".to_owned()],
        });
        assert!(site.contains("server ntp1 iburst\nserver ntp2 iburst\n"));
        assert!(!site.contains("local stratum"));
        assert!(site.contains("allow\n"));

        let own = chrony_conf(&Role::Serve { upstream: vec![] });
        assert!(own.contains("local stratum 10\n") && own.contains("allow\n"));
        assert!(!own.contains("server "));
    }

    #[test]
    fn the_main_chrony_file_keeps_one_reference_and_reaches_the_drop_in() {
        let drop_in = std::path::Path::new("/etc/chrony/conf.d/probe.conf");
        let debian = "pool 2.debian.pool.ntp.org iburst\nsourcedir /run/chrony-dhcp\nconfdir /etc/chrony/conf.d\ndriftfile /var/lib/chrony/chrony.drift\n";
        let out = chrony_main(debian, drop_in).unwrap();
        assert!(
            out.contains(
                "# disabled by probe-agent (ADR-080): pool 2.debian.pool.ntp.org iburst\n"
            )
        );
        assert!(out.contains("# disabled by probe-agent (ADR-080): sourcedir /run/chrony-dhcp\n"));
        assert!(out.contains("driftfile /var/lib/chrony/chrony.drift\n"));
        assert!(!out.contains("include "), "confdir already reaches it");
        assert_eq!(
            chrony_main(&out, drop_in),
            None,
            "a second pass changes nothing"
        );

        let rhel = "server 0.rhel.pool.ntp.org iburst\nmakestep 1.0 3\n";
        let out = chrony_main(rhel, drop_in).unwrap();
        assert!(out.ends_with("include /etc/chrony/conf.d/probe.conf\n"));
        assert_eq!(chrony_main(&out, drop_in), None);
    }

    #[test]
    fn chrony_tracking_reads_source_offset_and_leap() {
        let line = "0A000002,10.0.0.2,3,1727300000.123,-0.000123456,0.0001,0.0002,-12.3,0.01,0.2,0.001,0.002,64.5,Normal\n";
        let s = chrony_status(line).unwrap();
        assert!(s.synced);
        assert_eq!(s.source, "10.0.0.2");
        assert_eq!(s.stratum, Some(3));
        assert!((s.offset_ms.unwrap() + 0.123_456).abs() < 1e-9);

        let lost = line.replace("Normal", "Not synchronised");
        assert!(!chrony_status(&lost).unwrap().synced);
        assert_eq!(chrony_status("garbage"), None);
    }

    #[test]
    fn w32time_is_read_by_position_whatever_the_language() {
        let english = "Leap Indicator: 0(no warning)\nStratum: 4 (secondary reference - syncd by (S)NTP)\nPrecision: -23 (119.209ns per tick)\nRoot Delay: 0.0312500s\nRoot Dispersion: 7.7766s\nReferenceId: 0x0A000002 (source IP:  10.0.0.2)\nLast Successful Sync Time: 9/26/2026 9:00:00 PM\nSource: 10.0.0.2,0x8\nPoll Interval: 10 (1024s)\n";
        let korean = "윤초 표시기: 3(마지막 분이 61초임)\n계층: 0 (지정되지 않음)\n정밀도: -23 (틱당 119.209ns)\n루트 지연: 0.0000000s\n루트 분산: 0.0000000s\n참조 ID: 0x00000000 (지정되지 않음)\n마지막으로 성공한 동기화 시간: 지정되지 않음\n원본: Local CMOS Clock\n폴링 간격: 10 (1024s)\n";
        let s = w32time_status(english).unwrap();
        assert!(s.synced);
        assert_eq!(s.stratum, Some(4));
        assert_eq!(s.source, "10.0.0.2,0x8");
        let k = w32time_status(korean).unwrap();
        assert!(!k.synced);
        assert_eq!(k.source, "Local CMOS Clock");
    }

    #[test]
    fn w32time_follows_one_peer_and_only_the_server_host_serves() {
        let follow = w32time_steps(&Role::Follow {
            server: "10.0.0.2".to_owned(),
        });
        let flat = format!("{follow:?}");
        assert!(flat.contains("/manualpeerlist:10.0.0.2,0x8"));
        assert!(flat.contains("\"Enabled\", \"/t\", \"REG_DWORD\", \"/d\", \"0\""));
        let own = format!("{:?}", w32time_steps(&Role::Serve { upstream: vec![] }));
        assert!(own.contains("/syncfromflags:NO") && own.contains("/reliable:YES"));
        assert!(own.contains("\"/d\", \"1\""));
        let site = format!(
            "{:?}",
            w32time_steps(&Role::Serve {
                upstream: vec!["a".to_owned(), "b".to_owned()]
            })
        );
        assert!(site.contains("/manualpeerlist:a,0x8 b,0x8"));
        assert!(
            matches!(follow.last(), Some(Step::Run { program, args }) if program == "net" && args[0] == "start")
        );
        assert!(
            flat.contains("MinPollInterval"),
            "high accuracy on every host"
        );
        assert!(!flat.contains("netsh"), "a follower opens no port");
        assert!(own.contains("localport=123"), "the server's host opens NTP");
    }
}
