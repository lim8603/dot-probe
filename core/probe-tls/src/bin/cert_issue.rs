//! `probe-cert-issue`: issues the site CA and the server and client certificates.
//!
//! See [`probe_tls::issue`] for why each site gets its own CA.
//!
//! ```text
//! probe-cert-issue --out deploy/certs --host probe.site.local --host 10.0.0.5
//! probe-cert-issue --out deploy/certs --host probe.site.local --reissue   # rotate
//! probe-cert-issue --out deploy/certs --robot <UUID>                      # add a robot
//! ```
//!
//! Output: `ca.crt`, `ca.key`, `server.crt`, `server.key`, one client pair per kind of
//! service caller (`solution-client`, `fleet-client`, `agent-client`, `order-client`, each
//! naming its role), and `robot-<id>.crt`, `robot-<id>.key` for each `--robot`.
//!
//! `ca.key` is not a deployment artifact. It lands next to the others, but the
//! installation must move it away: whoever holds it can mint any identity for the site.

use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use probe_tls::issue::{LeafKind, new_ca, new_leaf, new_robot_leaf, robot_tenant, write_pair};

struct Args {
    out: PathBuf,
    hosts: Vec<String>,
    site: String,
    leaf_days: u32,
    ca_days: u32,
    reissue: bool,
    /// Broker tenants of the robots to issue for, already validated.
    robots: Vec<String>,
}

const USAGE: &str = "\
probe-cert-issue — issue a site CA and the certificates Probe servers present

USAGE:
    probe-cert-issue --out <DIR> [--host <NAME>]... [OPTIONS]

OPTIONS:
    --out <DIR>        where to write the certificates (required)
    --host <NAME>      a DNS name or IP the servers are reached by; repeatable.
                       Defaults to localhost/127.0.0.1, which is only useful for
                       local development.
    --site <NAME>      name recorded in the CA subject (default: \"local\")
    --days <N>         leaf validity in days (default: 397)
    --ca-days <N>      CA validity in days (default: 3650)
    --reissue          rotate leaves under the CA already in <DIR>
    --robot <UUID>     also issue robot-<id>.crt for this robot; repeatable. A robot
                       reaches the conduit broker only with its own certificate.
                       Given alone on a <DIR> that holds a CA, issues just the
                       robot certificates and leaves the others as they are.
    -h, --help         print this message
";

fn parse_args() -> anyhow::Result<Option<Args>> {
    let mut out = None;
    let mut hosts = Vec::new();
    let mut site = "local".to_owned();
    let mut leaf_days = 397_u32; // CA/Browser Forum maximum for server certificates
    let mut ca_days = 3650_u32;
    let mut reissue = false;
    let mut robots = Vec::new();

    let mut argv = std::env::args().skip(1);
    while let Some(arg) = argv.next() {
        let mut value = |name: &str| -> anyhow::Result<String> {
            argv.next().with_context(|| format!("{name} needs a value"))
        };
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "--out" => out = Some(PathBuf::from(value("--out")?)),
            "--host" => hosts.push(value("--host")?),
            "--site" => site = value("--site")?,
            "--days" => {
                leaf_days = value("--days")?
                    .parse()
                    .context("--days must be a number")?;
            }
            "--ca-days" => {
                ca_days = value("--ca-days")?
                    .parse()
                    .context("--ca-days must be a number")?;
            }
            "--reissue" => reissue = true,
            // Checked here so a mistyped id stops the run before anything is written.
            "--robot" => robots.push(robot_tenant(&value("--robot")?)?),
            other => bail!("unknown argument `{other}`\n\n{USAGE}"),
        }
    }

    let out = out.context("--out is required")?;
    if hosts.is_empty() && (robots.is_empty() || reissue || !holds_ca(&out)) {
        // Warn loudly: a silent localhost default could ship to a site unnoticed.
        eprintln!(
            "warning: no --host given; issuing for localhost/127.0.0.1 only. \
             A server reached by any other name will fail verification."
        );
        hosts = vec!["localhost".to_owned(), "127.0.0.1".to_owned()];
    }
    Ok(Some(Args {
        out,
        hosts,
        site,
        leaf_days,
        ca_days,
        reissue,
        robots,
    }))
}

fn holds_ca(dir: &Path) -> bool {
    dir.join("ca.crt").exists() && dir.join("ca.key").exists()
}

/// Fails when `dir` holds one of `ca.crt` and `ca.key` but not the other.
///
/// A running site holds `ca.crt` without `ca.key`, since the installation moves the
/// key away. Issuing there would mint a new CA over the one every machine trusts, so
/// half a CA stops the run before anything is written.
fn refuse_half_a_ca(dir: &Path) -> anyhow::Result<()> {
    match (dir.join("ca.crt").exists(), dir.join("ca.key").exists()) {
        (true, false) => bail!(
            "{} holds ca.crt but not ca.key. Put the site's ca.key back next to it to \
             issue under that CA; nothing was written.",
            dir.display()
        ),
        (false, true) => bail!(
            "{} holds ca.key but not ca.crt. Restore ca.crt, or choose a different \
             --out; nothing was written.",
            dir.display()
        ),
        _ => Ok(()),
    }
}

fn issue_robots(args: &Args, ca_cert_pem: &str, ca_key_pem: &str) -> anyhow::Result<()> {
    for tenant in &args.robots {
        let stem = format!("robot-{tenant}");
        let robot = new_robot_leaf(ca_cert_pem, ca_key_pem, tenant, args.leaf_days)?;
        write_pair(&args.out, &stem, &robot)?;
        println!("issued robot       {stem}.crt  ({} days)", args.leaf_days);
    }
    if !args.robots.is_empty() {
        let dir = args.out.display();
        println!(
            "\nEach robot, to reach the conduit broker (a robot gets no other robot's topics):\n\
             \x20 PROBE_TLS_CA={dir}/ca.crt\n\
             \x20 PROBE_TLS_CLIENT_CERT={dir}/robot-<id>.crt\n\
             \x20 PROBE_TLS_CLIENT_KEY={dir}/robot-<id>.key\n"
        );
    }
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let Some(args) = parse_args()? else {
        print!("{USAGE}");
        return Ok(());
    };

    std::fs::create_dir_all(&args.out)
        .with_context(|| format!("cannot create {}", args.out.display()))?;

    let ca_cert_path = args.out.join("ca.crt");
    let ca_key_path = args.out.join("ca.key");
    refuse_half_a_ca(&args.out)?;
    let ca_exists = holds_ca(&args.out);

    // Adding a robot to a running site must not rotate the certificates the servers
    // already present.
    if ca_exists && !args.reissue && !args.robots.is_empty() {
        return issue_robots(
            &args,
            &std::fs::read_to_string(&ca_cert_path)?,
            &std::fs::read_to_string(&ca_key_path)?,
        );
    }

    // Overwriting an existing CA silently cuts off every machine that trusts it, so
    // rotation requires an explicit --reissue.
    let (ca_cert_pem, ca_key_pem) = if ca_exists {
        if !args.reissue {
            bail!(
                "{} already holds a CA. Pass --reissue to rotate the leaves under it, \
                 or choose a different --out. Overwriting a CA breaks every machine \
                 that already trusts it.",
                args.out.display()
            );
        }
        println!("reusing the existing CA in {}", args.out.display());
        (
            std::fs::read_to_string(&ca_cert_path)?,
            std::fs::read_to_string(&ca_key_path)?,
        )
    } else {
        let ca = new_ca(&args.site, args.ca_days)?;
        write_pair(&args.out, "ca", &ca)?;
        println!("issued CA          ca.crt  ({} days)", args.ca_days);
        (ca.cert_pem, ca.key_pem)
    };

    let server = new_leaf(
        &ca_cert_pem,
        &ca_key_pem,
        LeafKind::Server,
        &args.hosts,
        args.leaf_days,
    )?;
    write_pair(&args.out, "server", &server)?;
    println!(
        "issued server      server.crt  ({} days)  hosts: {}",
        args.leaf_days,
        args.hosts.join(", ")
    );

    // One certificate per kind of caller, each naming its role: a surface takes only its
    // own kind, so a key that leaks speaks only for that kind.
    for (kind, stem) in [
        (LeafKind::SolutionClient, "solution-client"),
        (LeafKind::FleetClient, "fleet-client"),
        (LeafKind::AgentClient, "agent-client"),
        (LeafKind::OrderClient, "order-client"),
    ] {
        let leaf = new_leaf(&ca_cert_pem, &ca_key_pem, kind, &[], args.leaf_days)?;
        write_pair(&args.out, stem, &leaf)?;
        println!("issued {stem:<17} {stem}.crt  ({} days)", args.leaf_days);
    }

    let dir = args.out.display();
    println!(
        "\nServers (each process that listens):\n\
         \x20 PROBE_TLS_CERT={dir}/server.crt\n\
         \x20 PROBE_TLS_KEY={dir}/server.key\n\
         \nFleet gRPC additionally, to require client certificates (mTLS):\n\
         \x20 PROBE_TLS_CLIENT_CA={dir}/ca.crt\n\
         \nEvery caller: PROBE_TLS_CA={dir}/ca.crt, and the client pair of its kind as\n\
         PROBE_TLS_CLIENT_CERT / PROBE_TLS_CLIENT_KEY. Each surface takes only its kind:\n\
         \x20 Solution             solution-client  (agents' control, Fleet's FleetService)\n\
         \x20 Fleet                fleet-client     (the pair's beat, Solution's fleet-signal)\n\
         \x20 agent                agent-client     (Solution's health reports and releases)\n\
         \x20 order-sim, upstream  order-client     (Fleet's OrderService)\n\
         \nRobots use none of them: issue each its own with --robot <UUID>.\n\
         \nBrowsers reach the web client over https, so ca.crt must be installed\n\
         as a trusted root on each operator machine. Move ca.key somewhere else —\n\
         whoever holds it can mint any identity for this site.\n"
    );
    issue_robots(&args, &ca_cert_pem, &ca_key_pem)
}
