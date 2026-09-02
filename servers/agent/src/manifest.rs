//! 설치 절차는 **코드가 아니라 데이터**다 (ADR-048 §Decision 5, TASK-064 ③-b).
//!
//! 타사 SW 가 구현할 것은 아래 축 3 RPC 뿐이고, *"어디에 풀고 무엇을 실행하고 어떻게
//! 살아 있는지 확인하는가"* 는 **매니페스트가 선언**한다. 그래서 이 파일에는 특정
//! 소프트웨어의 이름이 하나도 없다.
//!
//! # 자리 배치 — 롤백이 복사가 아니라 포인터 되돌리기가 되게
//!
//! ```text
//! <install_dir>/
//!   versions/1.2.0/…        ← 압축을 푼 그대로
//!   versions/1.3.0/…        ← 새 판. 옛 판을 지우지 않는다
//!   current.json            ← 지금 도는 것이 무엇이고 **직전이 무엇이었는지**
//! ```
//!
//! 덮어쓰기로 설치하면 롤백이 *"옛 판을 다시 받아서 다시 푼다"* 가 되고, 그 경로는
//! **Solution 이 닿지 않을 때 쓸 수 없다.** 대리인은 상위와 끊겨도 위임 범위를
//! 끝내야 하므로(ADR-048 §Decision 4) 되돌릴 것은 **이미 디스크에 있어야** 한다.
//!
//! 심링크를 쓰지 않는 이유는 Windows 에서 권한(개발자 모드 또는 관리자)이 필요해서다.
//! 설치가 OS 정책에 걸리면 **그 호스트는 고칠 수단까지 잃는다.**
//!
//! # 매니페스트는 릴리즈 **안에** 산다 (Master #144, ADR-048 Amendment 1)
//!
//! 압축물의 루트에 **`probe-manifest.json` 이 정확히 하나** 있어야 하고, 없으면
//! *"이건 Probe 릴리즈가 아니다"* 로 **풀기 전에** 거절한다(zip 은 항목 하나만 골라
//! 읽을 수 있어 실제로 그 순서가 가능하다).
//!
//! 이름을 고정하는 이유 — 찾아다니게 만들면 두 개가 있을 때 어느 것인지 정하는
//! 규칙이 필요해지고, **그 규칙이 곧 두 번째 계약**이 된다.
//!
//! 안에 두는 이유 셋:
//!
//! | | 왜 |
//! |---|---|
//! | **서명이 절차까지 덮는다** | 원장 칸으로 나르면 설치 절차는 **서명 밖**이다. 안에 있으면 위조가 불가능하다 |
//! | 벤더가 우리 스키마를 안 배운다 | 자기 물건에 자기 절차를 적는다 (ADR-048 §5 — *"타사가 구현할 것은 작아야 한다"*) |
//! | 원장에 칸이 없다 | 실제로 `sw_packages` 에는 설치 절차를 담을 칸이 **하나도 없다**(#144 실사) |
//!
//! **누가 무엇을 정하는가**
//!
//! | 정하는 쪽 | 무엇 |
//! |---|---|
//! | **벤더** (아티팩트 안 · 서명됨) | 실행파일 · 인자 · post-install · `peer_port` · 폴더 **이름**(상대) |
//! | **호스트** (agent 설정) | 설치 **루트** — 벤더가 절대 경로로 호스트 아무 데나 쓰지 못하게 |
//! | **운영자** (명령 · 서명 밖) | 개체값 `instance_config` (TASK-065) |
//!
//! # 이 층은 소켓도 프로세스도 모른다
//!
//! 경로 계산 · 압축 항목 검사 · 포인터 읽고 쓰기는 전부 순수하다. 그래서 **경로
//! 탈출 판정을 네트워크 없이 시험**할 수 있고, 그 판정이 zip 해제에서 가장 중요하다.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::supervise::ManagedEntry;

/// 지금 무엇이 깔려 있는지를 적는 파일.
pub const POINTER_FILE: &str = "current.json";

/// 판별로 나뉘는 디렉터리.
pub const VERSIONS_DIR: &str = "versions";

/// **릴리즈 압축물의 루트에 반드시 있어야 하는 파일 이름** (Master #144).
///
/// 벤더가 받는 계약의 일부다 — `managed_sw.proto` 의 3 RPC 와 이 파일 하나가
/// *"Probe 배포 체계에 올라타려면 무엇을 해야 하는가"* 의 전부다.
pub const MANIFEST_FILE: &str = "probe-manifest.json";

/// 이 agent 가 읽을 수 있는 매니페스트 판.
///
/// 모르는 판을 **조용히 최선 추측으로 읽지 않는다** — 새 칸이 생겼는데 옛 agent 가
/// 그것을 무시하고 설치하면, 벤더는 자기가 적은 절차가 지켜졌다고 믿는다.
pub const SCHEMA_VERSION: u32 = 1;

/// 릴리즈가 선언한 설치 절차 — **압축물 안의 `probe-manifest.json`**.
///
/// `agent.proto` 의 `InstallManifest` 와 같은 것을 말하되 **proto 타입이 아니다**:
/// 이 층은 `serve` 없이 서야 하고, 무엇보다 **정본은 아티팩트 안**이다.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// 매니페스트 판. 모르는 판은 거절한다.
    pub schema_version: u32,
    /// 이 릴리즈가 자기를 부르는 이름. 원장이 부르는 이름과 **다르면 거절**한다
    /// (③-a 의 해시 대조와 같은 규칙 — 어긋나면 고르지 않는다). 비어 있으면
    /// 원장의 이름을 쓴다.
    #[serde(default)]
    pub package_name: String,
    /// 설치 루트 **아래**에 쓸 폴더 이름. **상대 경로만** — 절대 경로를 허용하면
    /// 벤더 매니페스트 한 줄이 호스트의 아무 데나 쓸 수 있게 된다. 비어 있으면
    /// 패키지 이름을 쓴다.
    #[serde(default)]
    pub install_dir: PathBuf,
    /// 압축을 푼 뒤 한 번 실행할 것 (버전 디렉터리 기준 상대 경로). 없으면 건너뛴다.
    #[serde(default)]
    pub post_install_script: Option<PathBuf>,
    /// 기동할 실행파일. **버전 디렉터리 기준 상대 경로**다.
    pub executable: PathBuf,
    /// 실행 인자.
    #[serde(default)]
    pub args: Vec<String>,
    /// 아래 축(`managed_sw.proto`)을 들을 포트. **0 = 구현하지 않겠다는 선언**이고
    /// 그것은 침묵이 아니라 답이다 (KB #48).
    #[serde(default)]
    pub peer_port: u16,
}

impl Manifest {
    /// 아티팩트에서 읽은 바이트를 매니페스트로.
    ///
    /// # Errors
    ///
    /// JSON 이 아니거나, 모르는 판이거나, 필수 칸이 비었거나, 경로가 탈출하면.
    pub fn parse(raw: &[u8]) -> Result<Self, ManifestError> {
        let manifest: Self =
            serde_json::from_slice(raw).map_err(|source| ManifestError::Malformed {
                path: PathBuf::from(MANIFEST_FILE),
                source,
            })?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// 읽은 매니페스트가 쓸 수 있는 것인지.
    ///
    /// # Errors
    ///
    /// 모르는 판([`ManifestError::UnknownSchema`]) · 실행파일 없음
    /// ([`ManifestError::Invalid`]) · 경로 탈출([`ManifestError::Escapes`]).
    pub fn validate(&self) -> Result<(), ManifestError> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(ManifestError::UnknownSchema {
                found: self.schema_version,
                supported: SCHEMA_VERSION,
            });
        }
        if self.executable.as_os_str().is_empty() {
            return Err(ManifestError::Invalid(
                "executable is required — the agent has to know what to start".to_owned(),
            ));
        }
        safe_entry_path(&self.executable.to_string_lossy())?;
        if let Some(script) = &self.post_install_script {
            safe_entry_path(&script.to_string_lossy())?;
        }
        if !self.install_dir.as_os_str().is_empty() {
            safe_entry_path(&self.install_dir.to_string_lossy())?;
        }
        Ok(())
    }

    /// 이 릴리즈가 설치 루트 아래에서 쓸 폴더.
    ///
    /// # Errors
    ///
    /// 이름이 경로를 탈출하면 [`ManifestError::Escapes`].
    pub fn site_dir(
        &self,
        install_root: &Path,
        package_name: &str,
    ) -> Result<PathBuf, ManifestError> {
        let relative = if self.install_dir.as_os_str().is_empty() {
            safe_entry_path(package_name)?
        } else {
            safe_entry_path(&self.install_dir.to_string_lossy())?
        };
        Ok(install_root.join(relative))
    }
}

/// 매니페스트를 따르다 생긴 문제.
#[derive(Debug, thiserror::Error)]
pub enum ManifestError {
    /// 필수 칸이 비었다.
    #[error("{0}")]
    Invalid(String),
    /// 압축물에 `probe-manifest.json` 이 없다 — **이건 Probe 릴리즈가 아니다.**
    #[error(
        "the archive has no `{0}` at its root — a Probe release declares its install procedure \
         there (ADR-048 Amendment 1)"
    )]
    NoManifest(&'static str),
    /// 우리가 모르는 매니페스트 판이다.
    #[error(
        "manifest schema_version {found} is not supported (this agent reads {supported}) — \
         refusing rather than guessing which fields it meant"
    )]
    UnknownSchema {
        /// 아티팩트가 말한 판.
        found: u32,
        /// 이 agent 가 읽는 판.
        supported: u32,
    },
    /// 아티팩트와 명령이 다른 말을 한다.
    #[error("the release and the command disagree on {field} (`{in_release}` vs `{in_command}`)")]
    Disagreement {
        /// 어느 칸인지.
        field: &'static str,
        /// 아티팩트가 말한 것.
        in_release: String,
        /// 명령이 말한 것.
        in_command: String,
    },
    /// 경로가 설치 폴더 밖을 가리킨다.
    #[error("`{path}` escapes the install directory — refusing to write outside it")]
    Escapes {
        /// 문제의 경로.
        path: String,
    },
    /// 포인터를 읽고 쓰지 못했다.
    #[error("install pointer at {path}: {source}")]
    Io {
        /// 어느 파일인지.
        path: PathBuf,
        /// 원인.
        source: std::io::Error,
    },
    /// 포인터가 JSON 이 아니다.
    #[error("install pointer at {path} is not valid JSON: {source}")]
    Malformed {
        /// 어느 파일인지.
        path: PathBuf,
        /// 원인.
        source: serde_json::Error,
    },
}

/// 지금 도는 판과 **직전 판**.
///
/// 직전을 함께 적는 이유가 이 파일의 존재 이유다 — 롤백은 *"무엇으로 되돌릴 것인가"*
/// 를 알아야 하고, 그 답을 상위에 물어야 한다면 **끊긴 상태에서 롤백할 수 없다.**
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurrentInstall {
    /// 지금 도는 판.
    pub version: String,
    /// 그 판의 릴리즈 식별자.
    pub release_id: String,
    /// 언제 이 판으로 바뀌었는지 (RFC 3339).
    pub installed_at: String,
    /// 직전 판. 첫 설치면 없다.
    #[serde(default)]
    pub previous_version: Option<String>,
}

/// 한 소프트웨어가 사는 자리.
#[derive(Debug, Clone)]
pub struct InstallSite {
    root: PathBuf,
}

impl InstallSite {
    /// 설치 뿌리로 연다.
    #[must_use]
    pub fn new(install_dir: &Path) -> Self {
        Self {
            root: install_dir.to_path_buf(),
        }
    }

    /// 뿌리.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 이 판이 풀릴 자리.
    ///
    /// # Errors
    ///
    /// 버전 문자열이 경로 조각이 될 수 없으면 [`ManifestError::Escapes`].
    pub fn version_dir(&self, version: &str) -> Result<PathBuf, ManifestError> {
        let version = version.trim();
        let bad = version.is_empty()
            || version
                .chars()
                .any(|c| c == '/' || c == '\\' || c == ':' || c.is_control())
            || version == "."
            || version == "..";
        if bad {
            return Err(ManifestError::Escapes {
                path: version.to_owned(),
            });
        }
        Ok(self.root.join(VERSIONS_DIR).join(version))
    }

    /// 포인터 파일 경로.
    #[must_use]
    pub fn pointer_path(&self) -> PathBuf {
        self.root.join(POINTER_FILE)
    }

    /// 지금 무엇이 도는지. 파일이 없으면 **첫 설치**다.
    ///
    /// # Errors
    ///
    /// 읽히지 않거나([`ManifestError::Io`]) JSON 이 아니면([`ManifestError::Malformed`]).
    pub fn current(&self) -> Result<Option<CurrentInstall>, ManifestError> {
        let path = self.pointer_path();
        let raw = match std::fs::read_to_string(&path) {
            Ok(raw) => raw,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(source) => return Err(ManifestError::Io { path, source }),
        };
        serde_json::from_str(&raw)
            .map(Some)
            .map_err(|source| ManifestError::Malformed { path, source })
    }

    /// 포인터를 옮긴다. **설치의 마지막 동작**이다 — 이 줄 앞에서 실패하면 도는 것은
    /// 여전히 옛 판이고, 그것이 롤백의 기본 상태다.
    ///
    /// # Errors
    ///
    /// 쓰지 못하면 [`ManifestError::Io`].
    pub fn set_current(&self, pointer: &CurrentInstall) -> Result<(), ManifestError> {
        let path = self.pointer_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|source| ManifestError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let body =
            serde_json::to_string_pretty(pointer).map_err(|source| ManifestError::Malformed {
                path: path.clone(),
                source,
            })?;
        std::fs::write(&path, body).map_err(|source| ManifestError::Io { path, source })
    }
}

/// 압축 항목 하나가 **설치 폴더 안에 머무는지**.
///
/// zip 해제의 고전적 사고가 이 자리다(`../../windows/system32/…`). 서명이 맞아도
/// 이 검사는 필요하다 — **서명은 "우리가 만든 것"을 말할 뿐 "안전한 내용"을 말하지
/// 않는다.** 우리 빌드 파이프라인이 실수로 상대 경로를 밖으로 낸 경우도 같이 막힌다.
///
/// # Errors
///
/// 절대 경로 · 드라이브 문자 · `..` 이 섞이면 [`ManifestError::Escapes`].
pub fn safe_entry_path(entry: &str) -> Result<PathBuf, ManifestError> {
    let escaped = || ManifestError::Escapes {
        path: entry.to_owned(),
    };
    // zip 은 `/` 로 말한다. Windows 에서 만들어진 물건이 `\` 를 섞는 경우가 있어
    // 둘 다 구분자로 본다 — 한쪽만 보면 다른 쪽으로 탈출한다.
    let normalized = entry.replace('\\', "/");
    if normalized.trim().is_empty() {
        return Err(escaped());
    }
    let path = PathBuf::from(&normalized);
    let mut safe = PathBuf::new();
    for component in path.components() {
        match component {
            // 드라이브 접두사(`C:`)는 **Windows 에서만** `Prefix` 로 파싱된다 —
            // Unix 에서는 평범한 `Normal("C:")` 가 되어 아래 arm 을 그냥 통과한다.
            // 아카이브가 어디서 풀리든 드라이브가 붙은 항목은 탈출이므로, 콜론을
            // 문 `Normal` 을 전 OS 에서 명시적으로 거절한다(ADS `name:stream` 도 함께).
            Component::Normal(part) if part.to_string_lossy().contains(':') => {
                return Err(escaped());
            }
            Component::Normal(part) => safe.push(part),
            // 드라이브(`C:`) · 루트(`/`) · `..` · `.` 전부 거절한다. `.` 을 조용히
            // 건너뛰지 않는 이유 — 그것을 허용하기 시작하면 어디까지가 정상인지
            // 판단이 흐려지고, 정상 압축물에는 애초에 없다.
            _ => return Err(escaped()),
        }
    }
    Ok(safe)
}

/// 매니페스트 + 개체값으로 감독자 원장 한 줄을 만든다.
///
/// **개체값(`instance_config`)은 서명 밖에서 온다**(TASK-065 결정 2) — 매니페스트에
/// 넣으면 호스트 수만큼 서로 다른 서명이 필요해지고, 릴리즈 하나에 서명 하나라는
/// 전제가 깨진다. 여기서 환경변수로 흘려 자식에게 준다.
///
/// # Errors
///
/// 실행파일이 비었거나 버전이 경로가 될 수 없으면.
pub fn to_entry(
    package_name: &str,
    version: &str,
    manifest: &Manifest,
    instance_config: &BTreeMap<String, String>,
    site: &InstallSite,
) -> Result<ManagedEntry, ManifestError> {
    if package_name.trim().is_empty() {
        return Err(ManifestError::Invalid(
            "package_name is required".to_owned(),
        ));
    }
    if manifest.executable.as_os_str().is_empty() {
        return Err(ManifestError::Invalid(
            "manifest.executable is required — the agent has to know what to start".to_owned(),
        ));
    }
    let version_dir = site.version_dir(version)?;
    let relative = safe_entry_path(&manifest.executable.to_string_lossy())?;

    Ok(ManagedEntry {
        package_name: package_name.trim().to_owned(),
        version: version.trim().to_owned(),
        executable: version_dir.join(relative),
        args: manifest.args.clone(),
        env: instance_config.clone(),
        // 작업 디렉터리는 **그 판의 폴더**다. 상대 경로로 자기 자원을 읽는
        // 프로그램이 흔하고, agent 의 작업 디렉터리를 물려주면 그 경로가 어긋난다.
        working_dir: Some(version_dir),
        peer_port: manifest.peer_port,
        peer_host: "127.0.0.1".to_owned(),
        peer_url: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(tag: &str) -> (InstallSite, PathBuf) {
        let dir = std::env::temp_dir().join(format!("probe-agent-site-{tag}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        (InstallSite::new(&dir), dir)
    }

    fn manifest() -> Manifest {
        Manifest {
            schema_version: SCHEMA_VERSION,
            package_name: "probe-robot".to_owned(),
            install_dir: PathBuf::new(),
            post_install_script: None,
            executable: PathBuf::from("bin/app.exe"),
            args: vec!["--serve".to_owned()],
            peer_port: 51091,
        }
    }

    /// 벤더가 쓸 최소 매니페스트가 실제로 읽히는가 — **계약 문서의 예시가 곧 이것**이다.
    #[test]
    fn the_smallest_manifest_a_vendor_can_write_parses() {
        let raw = br#"{ "schema_version": 1, "executable": "bin/app.exe" }"#;
        let manifest = Manifest::parse(raw).expect("minimal manifest");
        assert_eq!(manifest.executable, PathBuf::from("bin/app.exe"));
        assert_eq!(
            manifest.peer_port, 0,
            "no lower axis is a valid declaration"
        );
        assert!(manifest.args.is_empty());
    }

    /// 모르는 판은 **최선 추측으로 읽지 않는다** — 새 칸이 생겼는데 옛 agent 가
    /// 무시하고 설치하면 벤더는 자기 절차가 지켜졌다고 믿는다.
    #[test]
    fn an_unknown_schema_version_is_refused() {
        let raw = br#"{ "schema_version": 99, "executable": "app" }"#;
        assert!(matches!(
            Manifest::parse(raw),
            Err(ManifestError::UnknownSchema { found: 99, .. })
        ));
    }

    /// 모르는 칸도 거절한다 — 오타(`excutable`)가 조용히 기본값이 되면 그 릴리즈는
    /// **다른 것을 실행한다**.
    #[test]
    fn an_unknown_field_is_refused_rather_than_ignored() {
        let raw = br#"{ "schema_version": 1, "executable": "app", "excutable": "typo" }"#;
        assert!(matches!(
            Manifest::parse(raw),
            Err(ManifestError::Malformed { .. })
        ));
    }

    #[test]
    fn a_vendor_cannot_point_the_install_anywhere_on_the_host() {
        for evil in [
            br#"{ "schema_version": 1, "executable": "/usr/bin/sh" }"#.as_slice(),
            br#"{ "schema_version": 1, "executable": "app", "install_dir": "../../elsewhere" }"#,
            br#"{ "schema_version": 1, "executable": "app", "post_install_script": "../x.bat" }"#,
        ] {
            assert!(
                matches!(Manifest::parse(evil), Err(ManifestError::Escapes { .. })),
                "must be refused: {}",
                String::from_utf8_lossy(evil)
            );
        }
    }

    #[test]
    fn the_site_folder_defaults_to_the_package_name() {
        let root = Path::new("apps");
        let mut m = manifest();
        assert_eq!(
            m.site_dir(root, "probe-robot").expect("ok"),
            root.join("probe-robot")
        );
        m.install_dir = PathBuf::from("robot-runtime");
        assert_eq!(
            m.site_dir(root, "probe-robot").expect("ok"),
            root.join("robot-runtime")
        );
    }

    /// 경로 탈출은 **한 형태만 막으면 다른 형태로 들어온다.**
    #[test]
    fn an_archive_entry_cannot_leave_the_install_directory() {
        for evil in [
            "../outside.txt",
            "a/../../outside.txt",
            r"..\outside.txt",
            "/etc/passwd",
            r"C:\windows\system32\evil.dll",
            "./relative.txt",
            "   ",
        ] {
            assert!(
                matches!(safe_entry_path(evil), Err(ManifestError::Escapes { .. })),
                "`{evil}` must be refused"
            );
        }
    }

    #[test]
    fn an_ordinary_entry_survives_normalization() {
        assert_eq!(
            safe_entry_path("bin/app.exe").expect("ok"),
            PathBuf::from("bin").join("app.exe")
        );
        // Windows 에서 만들어진 zip 이 역슬래시를 싣는 경우.
        assert_eq!(
            safe_entry_path(r"bin\app.exe").expect("ok"),
            PathBuf::from("bin").join("app.exe")
        );
    }

    #[test]
    fn a_version_cannot_be_a_path() {
        let (site, _dir) = site("version");
        for evil in ["..", "../x", r"..\x", "a/b", "", "  "] {
            assert!(
                matches!(site.version_dir(evil), Err(ManifestError::Escapes { .. })),
                "`{evil}` must be refused"
            );
        }
        assert!(
            site.version_dir("1.2.0")
                .expect("ok")
                .ends_with(Path::new("versions").join("1.2.0"))
        );
    }

    #[test]
    fn no_pointer_means_first_install() {
        let (site, _dir) = site("first");
        assert!(site.current().expect("read").is_none());
    }

    /// 포인터는 **직전 판을 함께** 든다 — 그것이 없으면 끊긴 상태에서 롤백할 수 없다.
    #[test]
    fn the_pointer_remembers_what_it_replaced() {
        let (site, _dir) = site("pointer");
        site.set_current(&CurrentInstall {
            version: "1.3.0".to_owned(),
            release_id: "rel-2".to_owned(),
            installed_at: "2026-08-08T00:00:00Z".to_owned(),
            previous_version: Some("1.2.0".to_owned()),
        })
        .expect("write");

        let current = site.current().expect("read").expect("present");
        assert_eq!(current.version, "1.3.0");
        assert_eq!(current.previous_version.as_deref(), Some("1.2.0"));
    }

    #[test]
    fn the_entry_points_at_the_version_directory_not_the_root() {
        let (site, dir) = site("entry");
        let mut config = BTreeMap::new();
        config.insert("ROBOT_SERIAL".to_owned(), "SN-00123".to_owned());

        let entry = to_entry("probe-robot", "1.2.0", &manifest(), &config, &site).expect("entry");

        let expected = dir.join("versions").join("1.2.0");
        assert_eq!(entry.working_dir.as_deref(), Some(expected.as_path()));
        assert_eq!(entry.executable, expected.join("bin").join("app.exe"));
        // 개체값이 자식 환경으로 흐른다 (TASK-065 결정 2).
        assert_eq!(
            entry.env.get("ROBOT_SERIAL").map(String::as_str),
            Some("SN-00123")
        );
        assert_eq!(entry.peer_port, 51091);
    }

    #[test]
    fn an_executable_that_escapes_is_refused_like_an_archive_entry() {
        let (site, _dir) = site("escape-exe");
        let mut m = manifest();
        m.executable = PathBuf::from("../../elsewhere.exe");
        assert!(matches!(
            to_entry("p", "1.0.0", &m, &BTreeMap::new(), &site),
            Err(ManifestError::Escapes { .. })
        ));
    }

    #[test]
    fn a_manifest_without_an_executable_is_refused() {
        let (site, _dir) = site("no-exe");
        let mut m = manifest();
        m.executable = PathBuf::new();
        assert!(matches!(
            to_entry("p", "1.0.0", &m, &BTreeMap::new(), &site),
            Err(ManifestError::Invalid(_))
        ));
    }
}
