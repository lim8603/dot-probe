//! 관리 대상 소프트웨어의 기동·정지·재시작 (AGT-006, TASK-064 슬라이스 ②-a).
//!
//! # 원장은 파일이다
//!
//! agent 가 *"내가 무엇을 관리하는가"* 를 아는 곳은 데이터 디렉터리의
//! [`REGISTRY_FILE`] 하나다. 지금은 사람이 손으로 놓지만, **슬라이스 ③ 의
//! `Install` 이 쓰게 될 자리가 바로 이 파일**이다 — 그래서 형식이 매니페스트와
//! 같은 것을 담는다(실행파일·인자·작업 디렉터리·아래 축 포트).
//!
//! # 무엇을 관측이라 부르는가
//!
//! [`Supervisor`] 는 **자기가 띄운 프로세스만** 안다. 그 밖은
//! [`SoftwareState::Unreachable`] 이다 — *"안 돈다"* 가 아니라 *"내가 못 본다"*
//! 이고, 그 둘을 같은 칸에 적으면 사람이 손으로 띄워 둔 SW 를 죽은 것으로 보고
//! 다시 띄운다. 못 보는 것을 돌고 있다고 승격시킬 수 있는 것은 아래 축뿐이다
//! (`Alive` 가 답하면 돌고 있다 — [`crate::control`] 이 그 합성을 한다).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// 관리 대상 원장 파일 이름 (데이터 디렉터리 기준).
pub const REGISTRY_FILE: &str = "managed.json";

/// 이 호스트가 관리하는 소프트웨어 하나.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManagedEntry {
    /// 패키지 이름 — 위 축(`ControlCommand.package_name`)이 부르는 이름.
    pub package_name: String,
    /// 지금 깔려 있는 버전.
    pub version: String,
    /// 기동할 실행파일.
    pub executable: PathBuf,
    /// 인자.
    #[serde(default)]
    pub args: Vec<String>,
    /// 자식에게 얹을 환경변수. agent 의 환경을 물려받은 위에 덮는다.
    ///
    /// ⚠ 슬라이스 ③ 의 `InstallManifest` 에는 **이 칸이 없다** — 설정을
    /// 환경변수로 받는 SW 는 흔하므로(우리 서버 전부가 그렇다) 그때 계약을
    /// 넓혀야 한다. 지금 원장에만 두는 것은 아직 쓰는 쪽이 하나뿐이라서다.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// 작업 디렉터리. 없으면 agent 의 것을 물려받는다.
    #[serde(default)]
    pub working_dir: Option<PathBuf>,
    /// 아래 축을 듣는 포트. **0 = 계약을 구현하지 않겠다는 선언**이고, 그것은
    /// 침묵이 아니라 답이다 ([`crate::peers::safety`] 모듈 문서).
    #[serde(default)]
    pub peer_port: u16,
    /// 아래 축을 부를 호스트. 기본값은 같은 기계 — agent 는 자기 호스트의
    /// SW 만 관리한다.
    #[serde(default = "loopback")]
    pub peer_host: String,
    /// 아래 축 주소를 통째로 덮는다. 비어 있으면 `peer_host`/`peer_port` 로
    /// 만든다.
    ///
    /// 이 칸이 있는 이유 — 슬라이스 ③ 의 매니페스트는 **포트만** 든다
    /// (`InstallManifest.peer_port`). 그래서 어떤 현장이 이 축에 TLS 를 걸고
    /// 싶어도 매니페스트로는 말할 방법이 없다. 여기에 `https://…` 를 적으면
    /// 코드 변경 없이 걸린다.
    #[serde(default)]
    pub peer_url: Option<String>,
}

fn loopback() -> String {
    "127.0.0.1".to_owned()
}

impl ManagedEntry {
    /// 아래 축 주소. 포트가 0 이고 `peer_url` 도 없으면 없다.
    ///
    /// **기본 스킴이 `http` 인 것은 이 축이 같은 호스트 안에서만 도는 축이기
    /// 때문이다** — 신뢰 경계는 호스트 자체이고, loopback 을 나가지 않는다.
    /// 위 축(ADR-041 · mTLS)과 규칙이 다른 것은 부주의가 아니라 청중이 달라서다:
    /// 이 축을 구현하는 쪽은 타사이고, 우리 CA 를 요구하는 순간 계약 세 줄짜리
    /// 통합이 인증서 배포 사업이 된다. 걸어야 하는 현장은 [`Self::peer_url`] 로
    /// 건다.
    #[must_use]
    pub fn peer_endpoint(&self) -> Option<String> {
        if let Some(url) = self.peer_url.as_ref().filter(|u| !u.trim().is_empty()) {
            return Some(url.trim().to_owned());
        }
        (self.peer_port != 0).then(|| format!("http://{}:{}", self.peer_host, self.peer_port))
    }
}

/// 원장을 읽다 생긴 문제.
#[derive(Debug, thiserror::Error)]
pub enum RegistryError {
    /// 파일은 있는데 읽히지 않는다.
    #[error("managed registry at {path}: {source}")]
    Io {
        /// 어느 파일인지.
        path: PathBuf,
        /// 원인.
        source: std::io::Error,
    },
    /// 파일은 읽히는데 형식이 아니다.
    #[error("managed registry at {path} is not valid JSON: {source}")]
    Malformed {
        /// 어느 파일인지.
        path: PathBuf,
        /// 원인.
        source: serde_json::Error,
    },
    /// 같은 이름이 둘 있다 — 어느 쪽을 멈추라는 것인지 알 수 없다.
    #[error("managed registry at {path} lists `{package_name}` more than once")]
    Duplicate {
        /// 어느 파일인지.
        path: PathBuf,
        /// 겹친 이름.
        package_name: String,
    },
}

/// 이 호스트가 관리하는 것들.
#[derive(Debug, Clone, Default)]
pub struct Registry {
    entries: BTreeMap<String, ManagedEntry>,
}

impl Registry {
    /// 목록에서 만든다. 이름이 겹치면 거부한다.
    ///
    /// # Errors
    ///
    /// 같은 `package_name` 이 둘 이상이면 [`RegistryError::Duplicate`].
    pub fn from_entries(entries: Vec<ManagedEntry>, path: &Path) -> Result<Self, RegistryError> {
        let mut map = BTreeMap::new();
        for entry in entries {
            let name = entry.package_name.clone();
            if map.insert(name.clone(), entry).is_some() {
                return Err(RegistryError::Duplicate {
                    path: path.to_path_buf(),
                    package_name: name,
                });
            }
        }
        Ok(Self { entries: map })
    }

    /// 데이터 디렉터리에서 읽는다. **파일이 없으면 빈 원장**이다 — 아직 아무것도
    /// 안 깐 호스트가 정상 상태이고, 그것을 기동 실패로 만들면 갓 심은 agent 가
    /// 서지 못한다.
    ///
    /// # Errors
    ///
    /// 파일이 있는데 읽히지 않거나([`RegistryError::Io`]) JSON 이 아니거나
    /// ([`RegistryError::Malformed`]) 이름이 겹치면([`RegistryError::Duplicate`]).
    pub fn load(data_dir: &Path) -> Result<Self, RegistryError> {
        let path = data_dir.join(REGISTRY_FILE);
        let raw = match std::fs::read_to_string(&path) {
            Ok(raw) => raw,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(source) => return Err(RegistryError::Io { path, source }),
        };
        let entries: Vec<ManagedEntry> =
            serde_json::from_str(&raw).map_err(|source| RegistryError::Malformed {
                path: path.clone(),
                source,
            })?;
        Self::from_entries(entries, &path)
    }

    /// 이름으로 찾는다.
    #[must_use]
    pub fn get(&self, package_name: &str) -> Option<&ManagedEntry> {
        self.entries.get(package_name)
    }

    /// 전부, 이름 순.
    pub fn entries(&self) -> impl Iterator<Item = &ManagedEntry> {
        self.entries.values()
    }

    /// 관리 대상 수.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 비었는가.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 한 줄을 넣거나 갈아 끼운다 — **설치가 이것을 부른다** (③-b).
    ///
    /// 갈아 끼우기가 정상 경로다: 업데이트는 같은 이름의 새 판이고, 이름이 같은
    /// 두 줄은 애초에 [`RegistryError::Duplicate`] 로 거절된다.
    pub fn upsert(&mut self, entry: ManagedEntry) {
        self.entries.insert(entry.package_name.clone(), entry);
    }

    /// 한 줄을 뺀다 — **첫 설치가 실패했을 때**의 롤백이다.
    ///
    /// 남겨 두면 agent 는 뜨지 않는 것을 관리 대상이라 믿고 매 틱 보고한다.
    pub fn remove(&mut self, package_name: &str) -> Option<ManagedEntry> {
        self.entries.remove(package_name)
    }

    /// 원장을 디스크에 남긴다.
    ///
    /// **설치의 기록은 재시작을 넘어야 한다** — 이 파일이 없으면 agent 는 다음
    /// 기동에서 자기가 깐 것을 관리 대상으로 보지 못하고, 그 소프트웨어는
    /// *"돌고 있는데 아무도 모르는 것"* 이 된다.
    ///
    /// # Errors
    ///
    /// 쓰지 못하면 [`RegistryError::Io`].
    pub fn save(&self, data_dir: &Path) -> Result<(), RegistryError> {
        let path = data_dir.join(REGISTRY_FILE);
        let entries: Vec<&ManagedEntry> = self.entries.values().collect();
        let body =
            serde_json::to_string_pretty(&entries).map_err(|source| RegistryError::Malformed {
                path: path.clone(),
                source,
            })?;
        std::fs::create_dir_all(data_dir).map_err(|source| RegistryError::Io {
            path: data_dir.to_path_buf(),
            source,
        })?;
        std::fs::write(&path, body).map_err(|source| RegistryError::Io { path, source })
    }
}

/// agent 가 보는 소프트웨어의 상태. `agent.proto` 의 `SoftwareState` 와 1:1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoftwareState {
    /// agent 가 띄웠고 아직 살아 있다.
    Running,
    /// agent 가 띄웠다가 멈췄거나, 띄운 것이 스스로 끝났다.
    Stopped,
    /// 프로세스는 OS 에 살아 있는데 `Alive` 에 답하지 않는다 (B46). agent 가
    /// 자기 재시작으로 손잡이를 잃은 뒤 **OS 프로세스 목록**에서 되찾은 자리다 —
    /// `Unreachable`(아예 없음)과 달리 되살릴 수 있어 **강제 종료**가 열린다.
    Unresponsive,
    /// **agent 가 보지 못한다.** 안 돈다는 뜻이 아니다.
    Unreachable,
}

/// 기동·정지가 실패한 이유.
#[cfg(feature = "serve")]
#[derive(Debug, thiserror::Error)]
pub enum SuperviseError {
    /// 원장에 없는 이름 — 관리하지 않는 것은 만지지 않는다.
    #[error("`{0}` is not in this host's managed registry")]
    Unknown(String),
    /// 이미 돌고 있다. 두 번 띄우면 포트를 두고 싸운다.
    #[error("`{0}` is already running")]
    AlreadyRunning(String),
    /// **이 agent 가 띄운 것이 아니다.** 손잡이가 없으니 내릴 수 없다.
    #[error(
        "this agent did not start `{0}` — it holds no handle to that process. Start it through \
         the agent, or stop it where it was started."
    )]
    NotOurs(String),
    /// 실행파일을 띄우지 못했다.
    #[error("starting `{package_name}` ({executable}): {source}")]
    Spawn {
        /// 어느 패키지인지.
        package_name: String,
        /// 무엇을 띄우려 했는지 — 상대 경로가 어긋나는 것이 가장 흔한 원인이라
        /// 사유에 경로가 없으면 사람이 두 번 찾는다.
        executable: String,
        /// 원인.
        source: std::io::Error,
    },
    /// 죽이지 못했다.
    #[error("stopping `{package_name}`: {source}")]
    Kill {
        /// 어느 패키지인지.
        package_name: String,
        /// 원인.
        source: std::io::Error,
    },
}

/// 이 호스트에서 관리 대상을 띄우고 내리는 손 (AGT-006).
///
/// **자기가 띄운 것만 붙잡는다.** 사람이 손으로 띄워 둔 프로세스를 가로채지
/// 않는 이유는 그것을 내릴 권한을 위임받은 적이 없기 때문이다 — 원격에서
/// 내려온 명령의 사거리는 원격에서 올린 것까지다.
#[cfg(feature = "serve")]
pub struct Supervisor {
    /// **설치가 이 원장을 바꾼다** (③-b). 기동 시점의 파일이 전부이던 ②에서,
    /// 지금은 `Install` 이 줄을 더한다 — 그래서 잠금 뒤에 있다.
    registry: std::sync::RwLock<Registry>,
    /// 원장을 남길 곳. 설치가 재시작을 넘어야 하므로 파일로 되쓴다.
    data_dir: PathBuf,
    children: tokio::sync::Mutex<BTreeMap<String, Slot>>,
}

/// agent 가 한 패키지에 대해 **직접 아는 것**.
///
/// [`Slot::Stopped`] 가 따로 있는 이유 — 자리를 통째로 비우면 방금 자기가 죽인
/// 프로세스를 다음 조회에서 *"내가 못 본다"* 라고 답하게 된다. 그것은 사실이
/// 아니다: 못 본 것이 아니라 **자기가 내린 것**이고, 둘의 차이는 운영자가
/// 다음에 무엇을 눌러야 하는지를 바꾼다.
#[cfg(feature = "serve")]
enum Slot {
    /// 이 agent 가 띄웠고 손잡이를 들고 있다.
    Running(Box<tokio::process::Child>),
    /// 이 agent 가 내렸다(또는 띄운 것이 스스로 끝났다).
    Stopped,
}

#[cfg(feature = "serve")]
impl Supervisor {
    /// 원장을 들고 선다. `data_dir` 은 설치가 원장을 되쓸 곳이다.
    #[must_use]
    pub fn new(registry: Registry, data_dir: &Path) -> Self {
        Self {
            registry: std::sync::RwLock::new(registry),
            data_dir: data_dir.to_path_buf(),
            children: tokio::sync::Mutex::new(BTreeMap::new()),
        }
    }

    /// 관리 대상 원장의 지금 사본.
    ///
    /// 참조가 아니라 **사본**을 주는 이유 — 설치가 원장을 바꾸므로 참조를 들고
    /// 있으면 그 사이에 바뀐다. 원장은 관리 대상 수만큼이라 복사가 싸다.
    ///
    /// **잠금이 오염돼도 세우지 않는다** — 담긴 것은 평범한 맵이라 값이 깨질 일이
    /// 없고, 여기서 agent 를 죽이면 그 호스트는 고칠 수단까지 잃는다.
    #[must_use]
    pub fn registry(&self) -> Registry {
        self.registry
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// 설치가 원장에 한 줄을 남긴다 (③-b).
    ///
    /// **파일에도 함께 쓴다** — 재시작을 넘지 못하면 방금 깐 소프트웨어가 다음
    /// 기동에서 *"돌고 있는데 아무도 모르는 것"* 이 된다.
    ///
    /// # Errors
    ///
    /// 파일을 쓰지 못하면 [`RegistryError`]. **메모리 원장은 이미 바뀐 뒤**다 —
    /// 되돌리지 않는 이유는 지금 도는 프로세스가 실재하기 때문이고, 사라져야 할
    /// 것은 기록이 아니라 그 사실을 못 남겼다는 경고다.
    pub fn register(&self, entry: ManagedEntry) -> Result<(), RegistryError> {
        let snapshot = {
            let mut registry = self
                .registry
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            registry.upsert(entry);
            registry.clone()
        };
        snapshot.save(&self.data_dir)
    }

    /// 원장에서 한 줄을 뺀다 — **첫 설치가 실패했을 때**.
    ///
    /// # Errors
    ///
    /// 파일을 쓰지 못하면 [`RegistryError`].
    pub fn unregister(&self, package_name: &str) -> Result<(), RegistryError> {
        let snapshot = {
            let mut registry = self
                .registry
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            registry.remove(package_name);
            registry.clone()
        };
        snapshot.save(&self.data_dir)
    }

    /// 띄운다.
    ///
    /// # Errors
    ///
    /// 원장에 없거나([`SuperviseError::Unknown`]) 이미 돌고 있거나
    /// ([`SuperviseError::AlreadyRunning`]) 실행파일이 안 뜨면
    /// ([`SuperviseError::Spawn`]).
    pub async fn start(&self, package_name: &str) -> Result<(), SuperviseError> {
        let entry = self
            .registry()
            .get(package_name)
            .cloned()
            .ok_or_else(|| SuperviseError::Unknown(package_name.to_owned()))?;

        let mut children = self.children.lock().await;
        if let Some(Slot::Running(child)) = children.get_mut(package_name) {
            // `try_wait` 가 None 이면 아직 살아 있다. Some 이면 끝난 시체라
            // 자리를 비켜 준다.
            if matches!(child.try_wait(), Ok(None)) {
                return Err(SuperviseError::AlreadyRunning(package_name.to_owned()));
            }
        }

        let mut command = tokio::process::Command::new(&entry.executable);
        command.args(&entry.args);
        command.envs(&entry.env);
        if let Some(dir) = &entry.working_dir {
            command.current_dir(dir);
        }
        // 부모가 죽어도 자식은 남는다 — 그게 맞다. agent 를 업데이트한다고
        // 관리 대상이 함께 죽으면 대리인이 자기 위임 대상을 인질로 잡는 셈이다.
        command.kill_on_drop(false);

        let child = command.spawn().map_err(|source| SuperviseError::Spawn {
            package_name: package_name.to_owned(),
            executable: entry.executable.display().to_string(),
            source,
        })?;
        // Persist the pid before storing the handle (B46): it is what lets a
        // restarted agent find this process in the OS list and tell "running but
        // unresponsive" from "gone".
        let pid = child.id();
        children.insert(package_name.to_owned(), Slot::Running(Box::new(child)));
        if let Some(pid) = pid {
            self.record_pid(package_name, pid);
        }
        Ok(())
    }

    /// 내린다. **이미 안 돌고 있으면 성공이다** — 멱등이 아니면 재시작이
    /// 첫 호출에서 걸린다.
    ///
    /// ⚠ 지금은 강제 종료다. 안전은 종료 신호가 아니라 **아래 축의 거부권**이
    /// 지킨다(`QuerySafety` 를 먼저 묻고, 거부하면 여기까지 오지 않는다).
    /// 우아한 종료 신호는 크로스 OS 형상이 걸려 있어 슬라이스 ③ 에서 본다.
    ///
    /// # Errors
    ///
    /// 원장에 없거나([`SuperviseError::Unknown`]) 종료가 실패하면
    /// ([`SuperviseError::Kill`]).
    pub async fn stop(&self, package_name: &str) -> Result<(), SuperviseError> {
        if self.registry().get(package_name).is_none() {
            return Err(SuperviseError::Unknown(package_name.to_owned()));
        }
        let mut children = self.children.lock().await;
        match children.remove(package_name) {
            Some(Slot::Running(mut child)) => match child.kill().await {
                Ok(()) => {
                    // **자리를 비우지 않는다.** 방금 자기가 내린 것을 다음 조회에서
                    // "내가 못 본다"라고 답하면 안 된다.
                    children.insert(package_name.to_owned(), Slot::Stopped);
                    // 우리가 내린 것은 되찾을 대상이 아니다 — pid 기록을 지운다 (B46).
                    self.clear_pid(package_name);
                    Ok(())
                }
                Err(source) => {
                    // 못 죽였으면 아직 돌고 있다. 손잡이를 되돌려 놓지 않으면
                    // 실패한 정지가 그 프로세스를 영영 놓아 버린다.
                    children.insert(package_name.to_owned(), Slot::Running(child));
                    Err(SuperviseError::Kill {
                        package_name: package_name.to_owned(),
                        source,
                    })
                }
            },
            // 이미 우리가 내려 둔 것. 멱등이 아니면 재시작이 첫 호출에서 걸린다.
            Some(Slot::Stopped) => {
                children.insert(package_name.to_owned(), Slot::Stopped);
                Ok(())
            }
            // 우리가 띄운 적이 없다. **성공이라 답하지 않는다** — 실기동에서
            // 드러난 자리다(#143): 사람이 손으로 띄워 둔 order-sim 을 agent 가
            // `Alive` 로 보고 `Running` 이라 보고하는데, 그 화면에서 정지를 누르면
            // 아무 일도 안 하고 "됐다"고 답했다. 운영자는 멈춘 줄 안다.
            //
            // `Stopped` 로 적지도 않는다 — 그 프로세스는 이 호출로 죽지 않았다.
            None => Err(SuperviseError::NotOurs(package_name.to_owned())),
        }
    }

    /// 내렸다 띄운다.
    ///
    /// # Errors
    ///
    /// [`Self::stop`] · [`Self::start`] 와 같다.
    pub async fn restart(&self, package_name: &str) -> Result<(), SuperviseError> {
        self.stop(package_name).await?;
        self.start(package_name).await
    }

    /// **강제로 죽인다** (B46-B) — 안전 질의도, 손잡이도 거치지 않고 pid 로 내린다.
    ///
    /// [`Self::stop`] 과 다른 자리에 서는 이유 둘. ① 대상이 `Unresponsive` 다:
    /// 프로세스는 도는데 `Alive` 에 답하지 않아 안전을 **물을 수 없고**, agent
    /// 재시작이 손잡이(`children`)를 이미 잃었다 — 남은 것은 디스크에 적어 둔 pid
    /// 뿐이다. ② 그래서 손잡이가 아니라 **OS 프로세스 목록으로** 내린다,
    /// pid 재사용 가드(이름 일치)를 그대로 지나서([`probe_system`]).
    ///
    /// 안전은 여기서 지키지 않는다 — 부르는 쪽(Solution)이 등급(developer)과 개체
    /// 결속 거절로 문을 좁힌다. 이 함수까지 온 것은 그 문을 통과했다는 뜻이다.
    ///
    /// **못 죽여도(이미 사라졌거나 pid 를 남이 물려받았어도) 성공이다** — 어느
    /// 경우든 그 관리 대상은 안 돌고 있으므로 `Stopped` 로 적고 pid 기록을 지운다.
    ///
    /// # Errors
    ///
    /// 원장에 없거나([`SuperviseError::Unknown`]) 이 agent 가 띄운 적이 없어
    /// 되찾을 pid 가 없으면([`SuperviseError::NotOurs`]).
    pub async fn force_stop(&self, package_name: &str) -> Result<(), SuperviseError> {
        let entry = self
            .registry()
            .get(package_name)
            .cloned()
            .ok_or_else(|| SuperviseError::Unknown(package_name.to_owned()))?;
        // 되찾을 pid — 손잡이는 (정의상) 없다. 없으면 이 agent 가 띄운 적이 없는
        // 것이라 `stop` 과 같은 `NotOurs` 로 답한다: 우리 것이 아닌 프로세스는
        // 강제로도 안 죽인다.
        let pid = self
            .persisted_pid(package_name)
            .ok_or_else(|| SuperviseError::NotOurs(package_name.to_owned()))?;
        let name = entry
            .executable
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| SuperviseError::NotOurs(package_name.to_owned()))?
            .to_owned();

        // OS 를 찌르는 일이라 블로킹 → `spawn_blocking`(control 의 `get_host_info`·
        // `managed_snapshot` 과 같은 관용구). 이름 재사용 가드는 probe-system 안에 있다.
        let killed = tokio::task::spawn_blocking(move || {
            use probe_system::SystemMonitorPort as _;
            let mut backend = probe_system::SysinfoBackend::new().ok()?;
            backend.kill_matching(pid, &name).ok()
        })
        .await
        .ok()
        .flatten()
        .unwrap_or(false);
        tracing::info!(%package_name, pid, killed, "agent: force-stopped");

        // 죽였든(true) 이미 사라졌든(false) 그 대상은 안 돈다. 자리를 `Stopped` 로
        // 적고 pid 기록을 지운다 — 되찾을 대상이 아니라, 다음 조회가 이것을
        // `Unresponsive`/`Unreachable` 로 되돌리지 않게 한다.
        let mut children = self.children.lock().await;
        children.insert(package_name.to_owned(), Slot::Stopped);
        self.clear_pid(package_name);
        Ok(())
    }

    /// **agent 가 직접 본 것만으로** 판정한 상태.
    ///
    /// 아래 축을 묻지 않는다 — 여기서 물으면 상태 조회 하나가 관리 대상 수만큼
    /// 네트워크 왕복을 낳는다. `Alive` 로 [`SoftwareState::Unreachable`] 을
    /// 승격시키는 합성은 부르는 쪽([`crate::control`])이 한다.
    pub async fn tracked_state(&self, package_name: &str) -> SoftwareState {
        let mut children = self.children.lock().await;
        match children.get_mut(package_name) {
            Some(Slot::Running(child)) => match child.try_wait() {
                // 아직 살아 있다.
                Ok(None) => SoftwareState::Running,
                // 끝났거나(Some) 물어볼 수 없다(Err). 둘 다 "안 돈다".
                _ => SoftwareState::Stopped,
            },
            // 우리가 내렸다.
            Some(Slot::Stopped) => SoftwareState::Stopped,
            // 우리가 띄운 적이 없다. 안 돈다는 뜻이 아니다.
            None => SoftwareState::Unreachable,
        }
    }

    /// 실행 중 pid 지도의 파일 경로 — agent 재시작을 넘긴다.
    fn pids_path(&self) -> PathBuf {
        self.data_dir.join("running-pids.json")
    }

    fn load_pids(&self) -> BTreeMap<String, u32> {
        std::fs::read(self.pids_path())
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// pid 지도를 되쓴다. **실패해도 세우지 않는다** — 이 지도는 복구 편의이지
    /// 정확성 계약이 아니다. 못 적으면 재시작 뒤 그 프로세스가 `Unreachable` 로
    /// 보일 뿐이고, 그것은 안전한 쪽의 오차다(있는데 없다고 보는 것보다 낫다).
    fn write_pids(&self, pids: &BTreeMap<String, u32>) {
        if let Ok(body) = serde_json::to_vec_pretty(pids) {
            let _ = std::fs::write(self.pids_path(), body);
        }
    }

    /// 띄운 프로세스의 pid 를 남긴다 (B46). `children` 맵은 인메모리라 agent 가
    /// 죽으면 사라지지만 `kill_on_drop(false)` 로 띄운 자식은 살아남으므로,
    /// 재시작 뒤 그 프로세스가 아직 도는지는 디스크에 적어 둔 pid 로만 되찾는다.
    fn record_pid(&self, package_name: &str, pid: u32) {
        let mut pids = self.load_pids();
        pids.insert(package_name.to_owned(), pid);
        self.write_pids(&pids);
    }

    /// pid 기록을 지운다 — 우리가 내린 프로세스는 되찾을 대상이 아니다.
    fn clear_pid(&self, package_name: &str) {
        let mut pids = self.load_pids();
        if pids.remove(package_name).is_some() {
            self.write_pids(&pids);
        }
    }

    /// 이 agent 가 마지막으로 띄운 `package_name` 의 pid — 재시작을 넘겨 되찾는다 (B46).
    #[must_use]
    pub fn persisted_pid(&self, package_name: &str) -> Option<u32> {
        self.load_pids().get(package_name).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, port: u16) -> ManagedEntry {
        ManagedEntry {
            package_name: name.to_owned(),
            version: "0.1.0".to_owned(),
            executable: PathBuf::from("./x"),
            args: Vec::new(),
            working_dir: None,
            peer_port: port,
            peer_host: loopback(),
            peer_url: None,
            env: BTreeMap::new(),
        }
    }

    #[test]
    fn missing_file_is_an_empty_registry_not_a_failure() {
        let dir = std::env::temp_dir().join("probe-agent-registry-absent");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let registry = Registry::load(&dir).unwrap();
        assert!(registry.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn duplicate_names_are_refused() {
        let err = Registry::from_entries(
            vec![entry("order-sim", 1), entry("order-sim", 2)],
            Path::new("x"),
        )
        .unwrap_err();
        assert!(matches!(err, RegistryError::Duplicate { .. }));
    }

    #[test]
    fn zero_port_declares_no_lower_axis() {
        assert_eq!(entry("silent", 0).peer_endpoint(), None);
        assert_eq!(
            entry("talker", 51091).peer_endpoint().as_deref(),
            Some("http://127.0.0.1:51091")
        );
    }

    #[test]
    fn an_explicit_url_wins_over_host_and_port() {
        // 매니페스트가 포트만 나르므로, TLS 를 거는 현장은 이 칸으로 건다.
        let mut e = entry("secured", 51091);
        e.peer_url = Some("https://wcs.internal:8443".to_owned());
        assert_eq!(
            e.peer_endpoint().as_deref(),
            Some("https://wcs.internal:8443")
        );
    }

    #[test]
    fn peer_host_defaults_to_this_machine() {
        // 원장에 host 를 안 적어도 읽혀야 한다 — agent 는 자기 호스트의 SW 만
        // 관리하므로 그것이 기본값이다.
        let parsed: Vec<ManagedEntry> = serde_json::from_str(
            r#"[{"package_name":"a","version":"1","executable":"./a","peer_port":9}]"#,
        )
        .unwrap();
        assert_eq!(parsed[0].peer_host, "127.0.0.1");
    }

    /// B46 — a launched process's pid is persisted to disk, so a **new**
    /// Supervisor on the same data dir (an agent that restarted) recovers it even
    /// though its in-memory `children` map is empty. That recovered pid is what
    /// lets the agent find the process in the OS list and report `Unresponsive`
    /// (running-but-silent) instead of `Unreachable` (gone).
    #[cfg(feature = "serve")]
    #[test]
    fn a_launched_pid_survives_a_new_supervisor_on_the_same_data_dir() {
        let dir = std::env::temp_dir().join("probe-agent-b46-pid");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let reg = Registry::from_entries(vec![entry("hung-sw", 0)], &dir).unwrap();
        let sup = Supervisor::new(reg, &dir);
        assert_eq!(sup.persisted_pid("hung-sw"), None);
        sup.record_pid("hung-sw", 4242);
        assert_eq!(sup.persisted_pid("hung-sw"), Some(4242));

        // Agent restart: a fresh Supervisor, empty children map, same data dir.
        let reg2 = Registry::from_entries(vec![entry("hung-sw", 0)], &dir).unwrap();
        let sup2 = Supervisor::new(reg2, &dir);
        assert_eq!(
            sup2.persisted_pid("hung-sw"),
            Some(4242),
            "the pid must survive the agent restart on disk"
        );

        // Stopping clears it — a process we brought down is not one to recover.
        sup2.clear_pid("hung-sw");
        assert_eq!(sup2.persisted_pid("hung-sw"), None);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// B46-B — force-stop is idempotent bookkeeping even when the OS process is
    /// already gone: it marks the slot `Stopped` and clears the persisted pid, so
    /// a later snapshot no longer tries to recover it as `Unresponsive`. The
    /// recovered pid points at one nothing holds, so the real OS scan finds no
    /// match and kills nothing.
    #[cfg(feature = "serve")]
    #[tokio::test]
    async fn force_stop_marks_stopped_and_clears_pid_even_when_process_is_gone() {
        let dir = std::env::temp_dir().join("probe-agent-b46b-force");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let reg = Registry::from_entries(vec![entry("hung-sw", 0)], &dir).unwrap();
        let sup = Supervisor::new(reg, &dir);
        // A restarted agent's recovered pid, pointing at a pid nothing holds.
        sup.record_pid("hung-sw", u32::MAX - 1);
        assert_eq!(
            sup.tracked_state("hung-sw").await,
            SoftwareState::Unreachable
        );

        sup.force_stop("hung-sw")
            .await
            .expect("force-stop is idempotent when the process is already gone");

        assert_eq!(
            sup.tracked_state("hung-sw").await,
            SoftwareState::Stopped,
            "force-stop leaves the slot Stopped — a later snapshot won't reclassify it Unresponsive"
        );
        assert_eq!(
            sup.persisted_pid("hung-sw"),
            None,
            "a force-stopped process is not one to recover"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// force-stop refuses what this agent never launched — the same `NotOurs`
    /// guard as graceful stop. Force is not licence to kill a process we have no
    /// pid for; an unknown package is `Unknown`, not `NotOurs`.
    #[cfg(feature = "serve")]
    #[tokio::test]
    async fn force_stop_refuses_what_this_agent_never_launched() {
        let dir = std::env::temp_dir().join("probe-agent-b46b-notours");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let reg = Registry::from_entries(vec![entry("never-ours", 0)], &dir).unwrap();
        let sup = Supervisor::new(reg, &dir);

        let err = sup.force_stop("never-ours").await.unwrap_err();
        assert!(
            matches!(err, SuperviseError::NotOurs(_)),
            "no persisted pid → NotOurs, got {err:?}"
        );
        let err = sup.force_stop("not-in-registry").await.unwrap_err();
        assert!(
            matches!(err, SuperviseError::Unknown(_)),
            "not in the registry → Unknown, got {err:?}"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
