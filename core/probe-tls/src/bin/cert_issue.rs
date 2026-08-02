//! `probe-cert-issue` — 사이트 CA 와 서버·클라이언트 인증서를 발급한다.
//!
//! 현장망에는 공인 CA 도 인터넷도 없을 수 있다. 설치 시점에 **사이트 하나짜리 CA**
//! 를 만들고, 브라우저와 서비스는 그 CA 를 한 번 신뢰한다. 회전은 같은 CA 아래
//! 잎사귀만 다시 발급하면 되므로 신뢰 설정을 다시 하지 않는다.
//!
//! ```text
//! probe-cert-issue --out deploy/certs --host probe.site.local --host 10.0.0.5
//! probe-cert-issue --out deploy/certs --host probe.site.local --reissue   # 회전
//! ```
//!
//! 산출물: `ca.crt` · `ca.key` · `server.crt` · `server.key` · `client.crt` · `client.key`
//!
//! **`ca.key` 는 배포물이 아니다.** 다른 다섯과 같은 폴더에 떨어지지만, 설치
//! 절차는 이것을 옮겨 보관해야 한다 — 그 키를 가진 사람은 이 사이트에서
//! 아무 신원이나 만들 수 있다.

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
    let mut leaf_days = 397_u32; // CA/Browser Forum 이 서버 인증서에 두는 상한선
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
        // 조용히 localhost 를 넣으면 현장에 그대로 나갈 수 있다. 말은 하고 넣는다.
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

    // 있는 CA 를 말없이 덮어쓰면 **이미 그 CA 를 신뢰하도록 설정된 모든 기계**가
    // 조용히 연결을 잃는다. 회전은 의도를 밝혀야 한다.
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

    let dir = args.out.display();
    println!(
        "\nServers (each process that listens):\n\
         \x20 PROBE_TLS_CERT={dir}/server.crt\n\
         \x20 PROBE_TLS_KEY={dir}/server.key\n\
         \nFleet gRPC additionally, to require client certificates (mTLS):\n\
         \x20 PROBE_TLS_CLIENT_CA={dir}/ca.crt\n\
         \nSolution, to reach Fleet over mTLS:\n\
         \x20 PROBE_TLS_CA={dir}/ca.crt\n\
         \x20 PROBE_TLS_CLIENT_CERT={dir}/client.crt\n\
         \x20 PROBE_TLS_CLIENT_KEY={dir}/client.key\n\
         \nBrowsers reach the web client over https, so ca.crt must be installed\n\
         as a trusted root on each operator machine. Move ca.key somewhere else —\n\
         whoever holds it can mint any identity for this site.\n"
    );
    Ok(())
}
