//! `solution-sign-package` — the side that signs releases.
//!
//! Verification happens twice: the Solution checks uploads and deploys against
//! `OTA_PUBLIC_KEY` (BR-SOL-04), and the agent checks again just before
//! installing (ADR-047). Without a signer, **the verification path would only be
//! true of test fixtures** — nothing actually signed would exist.
//!
//! ```text
//! solution-sign-package keygen --out deploy/keys/ota-signing.key
//! solution-sign-package sign --key deploy/keys/ota-signing.key probe-robot-1.2.0.zip
//! solution-sign-package verify --public <hex> --signature <hex> probe-robot-1.2.0.zip
//! ```
//!
//! # The private key is not a deliverable
//!
//! `keygen` writes the private key **to a file only** (never to stdout — that
//! ends up in shell history and CI logs). The `.key` extension is suggested
//! because the repository's `.gitignore` already blocks it, and an existing file
//! is **never overwritten**: losing a signing key breaks the lineage of every
//! release signed with it.
//!
//! # Rotation
//!
//! The agent reads `OTA_PUBLIC_KEY` as a **list** (commas or whitespace). Create a new
//! key, trust both at once, and drop the old one after every release signed with
//! the new key is installed. Trusting a single key would make rotation depend on
//! reinstall order. The Solution server's `OTA_PUBLIC_KEY` holds one key.

use std::path::{Path, PathBuf};

use anyhow::{Context as _, bail};
use ed25519_dalek::{Signer as _, SigningKey, VerifyingKey};
use sha2::{Digest as _, Sha256};

const USAGE: &str = "\
solution-sign-package — sign OTA release artifacts (TASK-149)

USAGE:
    solution-sign-package keygen --out <FILE>
    solution-sign-package sign --key <FILE> <ARTIFACT>
    solution-sign-package public --key <FILE>
    solution-sign-package verify --public <HEX> --signature <HEX> <ARTIFACT>

COMMANDS:
    keygen     create a new Ed25519 signing key; prints the PUBLIC key
    sign       print the signature (and SHA-256) of an artifact
    public     print the public key of an existing signing key
    verify     check a signature — the same judgement the server makes

NOTES:
    The private key is written to <FILE> and never printed. Set the printed
    public key as OTA_PUBLIC_KEY on the Solution server and on every agent.
    OTA_PUBLIC_KEY accepts a comma-separated list so two keys can be trusted
    at once while rotating.
";

fn main() -> anyhow::Result<()> {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let Some(command) = argv.first().map(String::as_str) else {
        print!("{USAGE}");
        return Ok(());
    };

    match command {
        "-h" | "--help" | "help" => print!("{USAGE}"),
        "keygen" => keygen(&flag(&argv, "--out")?.map(PathBuf::from).context(
            "keygen needs --out <FILE> — the private key is written there, never printed",
        )?)?,
        "sign" => {
            let key = flag(&argv, "--key")?.context("sign needs --key <FILE>")?;
            let artifact = positional(&argv).context("sign needs an artifact path")?;
            sign(Path::new(&key), Path::new(&artifact))?;
        }
        "public" => {
            let key = flag(&argv, "--key")?.context("public needs --key <FILE>")?;
            println!(
                "{}",
                hex::encode(load_key(Path::new(&key))?.verifying_key())
            );
        }
        "verify" => {
            let public = flag(&argv, "--public")?.context("verify needs --public <HEX>")?;
            let signature =
                flag(&argv, "--signature")?.context("verify needs --signature <HEX>")?;
            let artifact = positional(&argv).context("verify needs an artifact path")?;
            verify(&public, &signature, Path::new(&artifact))?;
        }
        other => bail!("unknown command `{other}`\n\n{USAGE}"),
    }
    Ok(())
}

/// Finds `--name value`. `None` when absent, an error when the value is missing.
fn flag(argv: &[String], name: &str) -> anyhow::Result<Option<String>> {
    let Some(index) = argv.iter().position(|arg| arg == name) else {
        return Ok(None);
    };
    argv.get(index + 1)
        .cloned()
        .with_context(|| format!("{name} needs a value"))
        .map(Some)
}

/// The one unnamed argument — what remains after the command name and the
/// `--flag value` pairs are removed.
fn positional(argv: &[String]) -> Option<String> {
    let mut rest = Vec::new();
    let mut index = 1;
    while index < argv.len() {
        if argv[index].starts_with("--") {
            index += 2;
        } else {
            rest.push(argv[index].clone());
            index += 1;
        }
    }
    rest.into_iter().next()
}

fn keygen(out: &Path) -> anyhow::Result<()> {
    if out.exists() {
        // Refusing to overwrite is this tool's only guard against a destructive act.
        // Losing a signing key breaks the lineage of the releases it signed, with no
        // way back.
        bail!(
            "{} already exists — refusing to overwrite a signing key. Move it aside if you \
             really mean to replace it.",
            out.display()
        );
    }
    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }

    let seed = random_seed();
    let signing = SigningKey::from_bytes(&seed);
    std::fs::write(out, hex::encode(seed)).with_context(|| format!("writing {}", out.display()))?;
    restrict(out);

    println!("private key written to {}", out.display());
    println!("public  key (set as OTA_PUBLIC_KEY):");
    println!("{}", hex::encode(signing.verifying_key()));
    Ok(())
}

fn sign(key_path: &Path, artifact: &Path) -> anyhow::Result<()> {
    let signing = load_key(key_path)?;
    let bytes =
        std::fs::read(artifact).with_context(|| format!("reading {}", artifact.display()))?;

    // The signature covers **the raw bytes in full**. The Solution's upload check
    // and the agent's pre-install check verify the same thing — had either side
    // signed a hash, the two checks would never agree.
    println!("artifact:  {}", artifact.display());
    println!("size:      {} bytes", bytes.len());
    println!("sha256:    {}", hex::encode(Sha256::digest(&bytes)));
    println!(
        "signature: {}",
        hex::encode(signing.sign(&bytes).to_bytes())
    );
    println!("public:    {}", hex::encode(signing.verifying_key()));
    Ok(())
}

fn verify(public_hex: &str, signature_hex: &str, artifact: &Path) -> anyhow::Result<()> {
    use ed25519_dalek::{Signature, Verifier as _};

    let public: [u8; 32] = hex::decode(public_hex.trim())
        .context("--public is not hex")?
        .try_into()
        .map_err(|_| anyhow::anyhow!("--public must be 32 bytes"))?;
    let signature: [u8; 64] = hex::decode(signature_hex.trim())
        .context("--signature is not hex")?
        .try_into()
        .map_err(|_| anyhow::anyhow!("--signature must be 64 bytes"))?;
    let key = VerifyingKey::from_bytes(&public).context("--public is not an Ed25519 point")?;
    let bytes =
        std::fs::read(artifact).with_context(|| format!("reading {}", artifact.display()))?;

    match key.verify(&bytes, &Signature::from_bytes(&signature)) {
        Ok(()) => {
            println!("OK — {} verifies against that key", artifact.display());
            Ok(())
        }
        // Also reported by exit code, so scripts can use this tool as a gate.
        Err(_) => bail!("REFUSED — {} does not verify", artifact.display()),
    }
}

fn load_key(path: &Path) -> anyhow::Result<SigningKey> {
    let raw =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let seed: [u8; 32] = hex::decode(raw.trim())
        .with_context(|| format!("{} is not a hex signing key", path.display()))?
        .try_into()
        .map_err(|_| anyhow::anyhow!("{} must hold 32 bytes of hex", path.display()))?;
    Ok(SigningKey::from_bytes(&seed))
}

/// Seed for a new key. **OS entropy only** — a generator that takes a seed
/// would one day be called with a fixed one (tests do exactly that), and
/// something signed with that key would ship.
fn random_seed() -> [u8; 32] {
    use rand::RngCore as _;
    let mut seed = [0_u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut seed);
    seed
}

/// Narrows the private key file's permissions. **Best-effort** — the key is
/// already written, and failing here would leave the key without the
/// instructions that follow.
fn restrict(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    {
        // Windows ACLs cannot be narrowed with the standard library. Say so instead —
        // passing silently would make the operator believe they were narrowed.
        let _ = path;
        eprintln!(
            "note: file permissions were not narrowed on this platform — keep the signing key \
             out of shared folders"
        );
    }
}
