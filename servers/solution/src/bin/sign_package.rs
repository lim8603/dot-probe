//! `solution-sign-package` — 릴리즈에 서명하는 쪽 (TASK-149).
//!
//! 지금까지 이 리포에는 **서명을 검증하는 쪽만** 있었다: Solution 이 업로드와
//! 배포에서 `OTA_PUBLIC_KEY` 로 확인하고(BR-SOL-04), agent 가 설치 직전에 다시
//! 확인한다(ADR-047). 만드는 쪽이 없으면 **검증 경로가 테스트 픽스처에서만 참**이
//! 된다 — 실제로 서명된 물건이 하나도 없기 때문이다. 그래서 ③-a 와 한 몸이다.
//!
//! ```text
//! solution-sign-package keygen --out deploy/keys/ota-signing.key
//! solution-sign-package sign --key deploy/keys/ota-signing.key probe-robot-1.2.0.zip
//! solution-sign-package verify --public <hex> --signature <hex> probe-robot-1.2.0.zip
//! ```
//!
//! # 개인키는 배포물이 아니다
//!
//! `keygen` 은 개인키를 **파일로만** 쓴다(표준출력으로 흘리지 않는다 — 셸 이력과
//! CI 로그에 남는다). 확장자를 `.key` 로 두는 것은 리포의 `.gitignore` 가 이미 그
//! 확장자를 막고 있기 때문이고, 이미 있는 파일은 **덮지 않는다**: 서명 키를 잃으면
//! 그 키로 서명한 릴리즈 전부의 계보가 끊긴다.
//!
//! # 회전
//!
//! agent 는 `OTA_PUBLIC_KEY` 를 **목록**으로 읽는다(쉼표 구분). 새 키를 만들어
//! 두 개를 동시에 신뢰시키고, 새 키로 서명한 릴리즈가 전부 깔린 뒤 옛 키를 뺀다.
//! 한 개만 신뢰하면 회전이 재설치 순서에 의존한다 (TASK-064 §착수 결정 3).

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

/// `--name value` 를 찾는다. 없으면 `None`, 값이 빠졌으면 오류.
fn flag(argv: &[String], name: &str) -> anyhow::Result<Option<String>> {
    let Some(index) = argv.iter().position(|arg| arg == name) else {
        return Ok(None);
    };
    argv.get(index + 1)
        .cloned()
        .with_context(|| format!("{name} needs a value"))
        .map(Some)
}

/// 이름 없는 인자 하나 — 명령 이름과 `--flag value` 쌍을 걷어낸 나머지.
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
        // 덮어쓰기를 막는 것이 이 도구의 유일한 파괴적 동작 방어선이다. 서명 키를
        // 잃으면 그 키로 서명한 릴리즈들의 계보가 끊기고, 되돌릴 방법이 없다.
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

    // 서명 대상은 **원본 바이트 전부**다. Solution 의 업로드 검증과 agent 의 설치 전
    // 재검증이 같은 것을 본다 — 어느 한쪽이 해시에 서명했다면 두 검증은 영영 어긋난다.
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
        // 종료 코드로도 말한다. 스크립트가 이 도구를 게이트로 쓸 수 있어야 한다.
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

/// 새 키의 씨앗. **OS 엔트로피만 쓴다** — 시드를 받는 생성기를 두면 언젠가 고정
/// 시드로 불리고(테스트가 그렇게 부른다), 그 키로 서명한 물건이 출하된다.
fn random_seed() -> [u8; 32] {
    use rand::RngCore as _;
    let mut seed = [0_u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut seed);
    seed
}

/// 개인키 파일의 권한을 좁힌다. **최선 노력**이다 — 못 좁혀도 키는 이미 쓰였고,
/// 여기서 실패시키면 키만 남고 안내는 안 나온 상태가 된다.
fn restrict(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    {
        // Windows 의 ACL 은 표준 라이브러리로 좁힐 수 없다. 대신 말한다 — 조용히
        // 넘어가면 운영자는 좁혀졌다고 믿는다.
        let _ = path;
        eprintln!(
            "note: file permissions were not narrowed on this platform — keep the signing key \
             out of shared folders"
        );
    }
}
