//! `probe-cert-issue`: issues the site CA and the server and client certificates.
//!
//! See [`probe_tls::issue`] for why each site gets its own CA.
//!
//! ```text
//! probe-cert-issue --out deploy/certs --host probe.site.local --host 10.0.0.5
//! probe-cert-issue --out deploy/certs --host probe.site.local --reissue   # rotate
//! ```
//!
//! Output: `ca.crt`, `ca.key`, `server.crt`, `server.key`, `client.crt`, `client.key`,
//! `solution-client.crt`, `solution-client.key`.
//!
//! `ca.key` is not a deployment artifact. It lands next to the other five, but the
//! installation must move it away: whoever holds it can mint any identity for the site.

use std::path::PathBuf;

use anyhow::{Context, bail};
use probe_tls::issue::{LeafKind, new_ca, new_leaf, write_pair};

struct Args {
    out: PathBuf,
    hosts: Vec<String>,
    site: String,
    leaf_days: u32,
    ca_days: u32,
    reissue: bool,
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
    -h, --help         print this message
";

fn parse_args() -> anyhow::Result<Option<Args>> {
    let mut out = None;
    let mut hosts = Vec::new();
    let mut site = "local".to_owned();
    let mut leaf_days = 397_u32; // CA/Browser Forum maximum for server certificates
    let mut ca_days = 3650_u32;
    let mut reissue = false;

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
            other => bail!("unknown argument `{other}`\n\n{USAGE}"),
        }
    }

    let out = out.context("--out is required")?;
    if hosts.is_empty() {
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
    }))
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
    let ca_exists = ca_cert_path.exists() && ca_key_path.exists();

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

    let client = new_leaf(
        &ca_cert_pem,
        &ca_key_pem,
        LeafKind::Client,
        &[],
        args.leaf_days,
    )?;
    write_pair(&args.out, "client", &client)?;
    println!("issued client      client.crt  ({} days)", args.leaf_days);

    let solution_client = new_leaf(
        &ca_cert_pem,
        &ca_key_pem,
        LeafKind::SolutionClient,
        &[],
        args.leaf_days,
    )?;
    write_pair(&args.out, "solution-client", &solution_client)?;
    println!(
        "issued solution    solution-client.crt  ({} days)",
        args.leaf_days
    );

    let dir = args.out.display();
    println!(
        "\nServers (each process that listens):\n\
         \x20 PROBE_TLS_CERT={dir}/server.crt\n\
         \x20 PROBE_TLS_KEY={dir}/server.key\n\
         \nFleet gRPC additionally, to require client certificates (mTLS):\n\
         \x20 PROBE_TLS_CLIENT_CA={dir}/ca.crt\n\
         \nSolution, to reach Fleet and its agents over mTLS (agents take an\n\
         enrollment only from this certificate):\n\
         \x20 PROBE_TLS_CA={dir}/ca.crt\n\
         \x20 PROBE_TLS_CLIENT_CERT={dir}/solution-client.crt\n\
         \x20 PROBE_TLS_CLIENT_KEY={dir}/solution-client.key\n\
         \nOther callers (order-sim, robots):\n\
         \x20 PROBE_TLS_CLIENT_CERT={dir}/client.crt\n\
         \x20 PROBE_TLS_CLIENT_KEY={dir}/client.key\n\
         \nBrowsers reach the web client over https, so ca.crt must be installed\n\
         as a trusted root on each operator machine. Move ca.key somewhere else —\n\
         whoever holds it can mint any identity for this site.\n"
    );
    Ok(())
}
