//! 받아 둔 릴리즈가 사는 곳 (TASK-064 ③-a).
//!
//! ```text
//! <data_dir>/releases/
//!   staging/<release_id>.part     ← 받는 중. 여기 있는 것은 **아직 아무것도 아니다**
//!   <release_id>/artifact.bin     ← 해시·서명이 맞은 것만 여기로 온다
//!   <release_id>/meta.json        ← 무엇을 받아 뒀는지
//! ```
//!
//! # 왜 받는 자리와 보관하는 자리가 다른가
//!
//! 전송은 끊긴다. 같은 자리에 쓰면 **반쯤 받은 파일이 받아 둔 릴리즈처럼 보이고**,
//! 다음 설치가 그것을 푼다. 검증을 통과한 순간에만 자리를 옮기므로, `releases/<id>/`
//! 에 있다는 사실 자체가 *"이건 검증됐다"* 를 뜻한다.
//!
//! ⚠ 그래도 **설치 직전에 또 검증한다** — 디스크에 있던 사이에 바뀌었을 수 있고,
//! 우리는 우리 자신의 디렉터리도 증거로 삼지 않는다 (ADR-047).
//!
//! # 설치 자리는 여기가 아니다
//!
//! 설치본은 매니페스트의 `install_dir` 아래 **버전 디렉터리 + `current` 포인터**로
//! 선다(③-b, D3). 롤백이 파일 복사가 아니라 포인터 되돌리기가 되게 하려는 것이고,
//! 심링크를 안 쓰는 이유는 Windows 에서 권한이 필요해서다 — 설치가 OS 정책에
//! 걸리면 그 호스트는 고칠 수단까지 잃는다.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// 받아 둔 릴리즈들이 사는 디렉터리 이름 (데이터 디렉터리 기준).
pub const RELEASES_DIR: &str = "releases";

/// 받는 중인 것이 머무는 곳.
pub const STAGING_DIR: &str = "staging";

/// 릴리즈 하나의 메타 파일 이름.
pub const META_FILE: &str = "meta.json";

/// 릴리즈 하나의 실물 이름.
pub const ARTIFACT_FILE: &str = "artifact.bin";

/// 받아 둔 릴리즈 하나.
///
/// **서명을 함께 보관한다.** 설치 직전 재검증이 이것을 쓰고, 그때 Solution 이
/// 닿지 않을 수도 있다 — 대리인은 상위와 끊겨도 위임 범위를 끝낸다(ADR-048).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StagedRelease {
    /// 어느 릴리즈인지.
    pub release_id: String,
    /// 어느 관리 대상의 새 판인지. 비어 있으면 설치 때 명령이 정한다.
    #[serde(default)]
    pub package_name: String,
    /// 받아 둔 판의 버전.
    #[serde(default)]
    pub version: String,
    /// SHA-256 (hex).
    pub package_hash: String,
    /// Ed25519 서명 (hex).
    pub signature: String,
    /// 크기.
    pub size_bytes: u64,
    /// 받은 시각 (RFC 3339). 같은 패키지가 둘 받아져 있을 때 최신을 고른다.
    pub staged_at: String,
}

/// 저장소를 다루다 생긴 문제.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// 파일 계층을 만들거나 옮기지 못했다.
    #[error("release store at {path}: {source}")]
    Io {
        /// 어느 경로인지.
        path: PathBuf,
        /// 원인.
        source: std::io::Error,
    },
    /// 메타가 읽히지 않는다.
    #[error("release metadata at {path} is not valid JSON: {source}")]
    Malformed {
        /// 어느 파일인지.
        path: PathBuf,
        /// 원인.
        source: serde_json::Error,
    },
    /// 릴리즈 식별자가 경로가 될 수 없다.
    #[error("release id `{0}` cannot be used as a directory name")]
    BadReleaseId(String),
}

/// 받아 둔 릴리즈들.
#[derive(Debug, Clone)]
pub struct ReleaseStore {
    root: PathBuf,
}

impl ReleaseStore {
    /// 데이터 디렉터리 아래에 연다. 디렉터리는 필요할 때 만든다.
    #[must_use]
    pub fn new(data_dir: &Path) -> Self {
        Self {
            root: data_dir.join(RELEASES_DIR),
        }
    }

    /// 뿌리 경로.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 받는 중인 파일이 놓일 자리.
    ///
    /// # Errors
    ///
    /// 식별자가 경로 조각으로 쓸 수 없으면 [`StoreError::BadReleaseId`].
    pub fn staging_path(&self, release_id: &str) -> Result<PathBuf, StoreError> {
        let id = safe_id(release_id)?;
        Ok(self.root.join(STAGING_DIR).join(format!("{id}.part")))
    }

    /// 검증을 통과한 릴리즈가 사는 디렉터리.
    ///
    /// # Errors
    ///
    /// 식별자가 경로 조각으로 쓸 수 없으면 [`StoreError::BadReleaseId`].
    pub fn release_dir(&self, release_id: &str) -> Result<PathBuf, StoreError> {
        Ok(self.root.join(safe_id(release_id)?))
    }

    /// 받을 준비 — `staging/` 을 만들고 남아 있던 조각을 치운다.
    ///
    /// **남은 조각을 이어받지 않는다.** 이어받기는 중단 지점이 어디였는지를 믿는
    /// 일인데, 그 믿음이 틀리면 해시는 마지막에야 그 사실을 말한다. 다시 받는
    /// 비용은 대역폭이고, 틀리게 이어받는 비용은 **설치된 잘못된 바이트**다.
    ///
    /// # Errors
    ///
    /// 디렉터리를 만들지 못하면 [`StoreError::Io`].
    pub fn begin(&self, release_id: &str) -> Result<PathBuf, StoreError> {
        let staging = self.root.join(STAGING_DIR);
        std::fs::create_dir_all(&staging).map_err(|source| StoreError::Io {
            path: staging.clone(),
            source,
        })?;
        let path = self.staging_path(release_id)?;
        if path.exists() {
            std::fs::remove_file(&path).map_err(|source| StoreError::Io {
                path: path.clone(),
                source,
            })?;
        }
        Ok(path)
    }

    /// 검증이 끝난 조각을 제자리로 옮기고 메타를 남긴다.
    ///
    /// # Errors
    ///
    /// 옮기지 못하거나 메타를 쓰지 못하면 [`StoreError::Io`].
    pub fn commit(&self, meta: &StagedRelease) -> Result<PathBuf, StoreError> {
        let staged = self.staging_path(&meta.release_id)?;
        let dir = self.release_dir(&meta.release_id)?;
        std::fs::create_dir_all(&dir).map_err(|source| StoreError::Io {
            path: dir.clone(),
            source,
        })?;

        let artifact = dir.join(ARTIFACT_FILE);
        // 같은 릴리즈를 다시 받는 경우가 있다(앞의 설치가 실패했다든지).
        // `rename` 은 대상이 있으면 Windows 에서 실패하므로 먼저 치운다.
        if artifact.exists() {
            std::fs::remove_file(&artifact).map_err(|source| StoreError::Io {
                path: artifact.clone(),
                source,
            })?;
        }
        std::fs::rename(&staged, &artifact).map_err(|source| StoreError::Io {
            path: artifact.clone(),
            source,
        })?;

        let meta_path = dir.join(META_FILE);
        let body = serde_json::to_string_pretty(meta).map_err(|source| StoreError::Malformed {
            path: meta_path.clone(),
            source,
        })?;
        std::fs::write(&meta_path, body).map_err(|source| StoreError::Io {
            path: meta_path,
            source,
        })?;
        Ok(artifact)
    }

    /// 받다 만 것을 치운다. **실패해도 조용하다** — 이미 실패를 보고하는 중이고,
    /// 그 위에 청소 실패를 얹으면 원래 사유가 묻힌다.
    pub fn discard(&self, release_id: &str) {
        if let Ok(path) = self.staging_path(release_id) {
            let _ = std::fs::remove_file(path);
        }
    }

    /// 이 릴리즈를 받아 뒀는가.
    ///
    /// # Errors
    ///
    /// 메타가 읽히지 않으면 [`StoreError::Malformed`].
    pub fn staged(&self, release_id: &str) -> Result<Option<StagedRelease>, StoreError> {
        let dir = self.release_dir(release_id)?;
        read_meta(&dir.join(META_FILE))
    }

    /// 받아 둔 것 전부. 읽히지 않는 항목은 **건너뛰되 남긴다** — 하나가 깨졌다고
    /// 나머지를 못 보면 그 호스트는 설치도 진단도 못 한다.
    #[must_use]
    pub fn all(&self) -> Vec<StagedRelease> {
        let Ok(entries) = std::fs::read_dir(&self.root) else {
            return Vec::new();
        };
        let mut staged = Vec::new();
        for entry in entries.flatten() {
            if entry.file_name() == STAGING_DIR {
                continue;
            }
            let meta_path = entry.path().join(META_FILE);
            match read_meta(&meta_path) {
                Ok(Some(meta)) => staged.push(meta),
                Ok(None) => {}
                Err(e) => {
                    tracing::warn!(path = %meta_path.display(), error = %e, "agent: unreadable staged release");
                }
            }
        }
        staged.sort_by(|a, b| a.staged_at.cmp(&b.staged_at));
        staged
    }

    /// 이 패키지 이름으로 받아 둔 것 중 **가장 최근**.
    ///
    /// `GetStatus`·헬스 프레임의 `staged_version` 이 여기서 나온다.
    #[must_use]
    pub fn latest_for(&self, package_name: &str) -> Option<StagedRelease> {
        self.all()
            .into_iter()
            .rfind(|meta| meta.package_name == package_name)
    }
}

fn read_meta(path: &Path) -> Result<Option<StagedRelease>, StoreError> {
    let raw = match std::fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(StoreError::Io {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    serde_json::from_str(&raw)
        .map(Some)
        .map_err(|source| StoreError::Malformed {
            path: path.to_path_buf(),
            source,
        })
}

/// 경로 조각으로 쓸 수 있는 식별자인지.
///
/// **원격에서 온 문자열이 경로가 되는 자리**라 여기가 관문이다. `..` 하나면
/// 데이터 디렉터리 밖에 파일을 떨어뜨릴 수 있고, 그 명령을 보내는 쪽이 인증돼
/// 있다는 사실은 이 검사를 면제해 주지 않는다 — 인증된 쪽의 실수도 실수다.
fn safe_id(release_id: &str) -> Result<&str, StoreError> {
    let id = release_id.trim();
    let bad = id.is_empty()
        || id == "."
        || id == ".."
        || id == STAGING_DIR
        || id
            .chars()
            .any(|c| c == '/' || c == '\\' || c == ':' || c.is_control());
    if bad {
        return Err(StoreError::BadReleaseId(release_id.to_owned()));
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("probe-agent-store-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    fn meta(release_id: &str, package: &str, version: &str, at: &str) -> StagedRelease {
        StagedRelease {
            release_id: release_id.to_owned(),
            package_name: package.to_owned(),
            version: version.to_owned(),
            package_hash: "abc".to_owned(),
            signature: "def".to_owned(),
            size_bytes: 3,
            staged_at: at.to_owned(),
        }
    }

    #[test]
    fn a_committed_release_is_readable_and_the_staging_slot_is_empty() {
        let dir = temp_dir("commit");
        let store = ReleaseStore::new(&dir);

        let part = store.begin("rel-1").expect("staging");
        std::fs::write(&part, b"abc").expect("write");
        let artifact = store
            .commit(&meta(
                "rel-1",
                "probe-robot",
                "1.2.0",
                "2026-08-08T00:00:00Z",
            ))
            .expect("commit");

        assert_eq!(std::fs::read(&artifact).expect("artifact"), b"abc");
        assert!(!part.exists(), "staging slot must be empty after a commit");
        let staged = store.staged("rel-1").expect("meta").expect("present");
        assert_eq!(staged.version, "1.2.0");
    }

    #[test]
    fn nothing_staged_is_not_an_error() {
        let dir = temp_dir("empty");
        let store = ReleaseStore::new(&dir);
        assert!(store.staged("rel-x").expect("read").is_none());
        assert!(store.all().is_empty());
        assert!(store.latest_for("probe-robot").is_none());
    }

    #[test]
    fn the_latest_staged_release_wins_for_a_package() {
        let dir = temp_dir("latest");
        let store = ReleaseStore::new(&dir);

        for (id, version, at) in [
            ("rel-old", "1.0.0", "2026-08-01T00:00:00Z"),
            ("rel-new", "1.1.0", "2026-08-07T00:00:00Z"),
        ] {
            std::fs::write(store.begin(id).expect("staging"), b"x").expect("write");
            store
                .commit(&meta(id, "probe-robot", version, at))
                .expect("commit");
        }

        assert_eq!(
            store.latest_for("probe-robot").expect("staged").version,
            "1.1.0"
        );
        // 다른 패키지의 것을 섞어 오지 않는다.
        assert!(store.latest_for("probe-fleet").is_none());
    }

    #[test]
    fn a_half_received_file_never_looks_staged() {
        let dir = temp_dir("partial");
        let store = ReleaseStore::new(&dir);
        std::fs::write(store.begin("rel-2").expect("staging"), b"half").expect("write");

        assert!(store.staged("rel-2").expect("read").is_none());
        store.discard("rel-2");
        assert!(!store.staging_path("rel-2").expect("path").exists());
    }

    /// 원격 문자열이 데이터 디렉터리 밖으로 나가지 못한다.
    #[test]
    fn a_release_id_cannot_escape_the_data_directory() {
        let dir = temp_dir("escape");
        let store = ReleaseStore::new(&dir);
        for evil in ["..", "../outside", r"..\outside", "a/b", "", "staging"] {
            assert!(
                matches!(store.release_dir(evil), Err(StoreError::BadReleaseId(_))),
                "`{evil}` must be refused"
            );
        }
    }

    #[test]
    fn re_receiving_the_same_release_replaces_it() {
        let dir = temp_dir("replace");
        let store = ReleaseStore::new(&dir);

        std::fs::write(store.begin("rel-3").expect("staging"), b"first").expect("write");
        store
            .commit(&meta("rel-3", "p", "1.0.0", "2026-08-01T00:00:00Z"))
            .expect("commit");
        std::fs::write(store.begin("rel-3").expect("staging"), b"second").expect("write");
        let artifact = store
            .commit(&meta("rel-3", "p", "1.0.1", "2026-08-02T00:00:00Z"))
            .expect("commit again");

        assert_eq!(std::fs::read(artifact).expect("artifact"), b"second");
        assert_eq!(
            store
                .staged("rel-3")
                .expect("meta")
                .expect("present")
                .version,
            "1.0.1"
        );
    }
}
