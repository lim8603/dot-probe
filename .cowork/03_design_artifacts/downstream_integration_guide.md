# Downstream Integration Guide — Building an AMR Project on Probe

> ADR-019 의 실행 companion. Probe 를 `.probe` 서브모듈로 vendor 하여 신규 AMR
> 프로젝트를 구성하는 단계별 가이드. **`.probe` 는 절대 수정하지 않는다.**
> 예시 벤더명은 `acme` (실제론 자사명으로 치환).

---

## 0. 멘탈 모델

- **`.probe`** = 만드는 토대 (core 커널 / ports 계약 / plugins 구현 / servers 헥사곤). 무수정.
- **`.cowork`** = 일하는 방식 (방법론·문서). 무수정.
- **내 레포** = `.probe` 위에 얹는 *자사 고유분*만: HW 드라이버, 번들, server 조립, 모델 config.
- 네임스페이스: `{vendor}-{slot}-{name}`. `probe-*` 는 프레임워크(불변), `acme-*` 는 자사. 한 그래프에 공존.

---

## 소비 프로파일 — 무엇을(헥사곤) × 어떻게(모드)

먼저 *어떤 소비자인지* 고른다 (ADR-019 §0). 헥사곤은 독립 소비 가능하고, 모드는
**Extend**(자사 코드 작성) / **Adopt**(바이너리 배포 + config 만) 둘이다.

| 프로파일 | 헥사곤 | 모드 | 진입점 | 본체 |
|---|---|---|---|---|
| **A. 로봇 통합사** | robot | extend | **이 가이드 §1~§5** | 부분구현 |
| B. 관제 통합사 | fleet | extend | fleet ports/server + 자사 scheduler/traffic | 포트 심 가용(MS-005 Done) — 절차 문서화 잔여 |
| C. 풀스택 | robot+fleet | extend | A + B | — |
| D. 솔루션만 | solution | adopt | Probe solution 서버 배포 + config | 본체 가용(MS-003 Done) — 절차 문서화 잔여 |
| E. 데이터 수집만 | agent | adopt | Probe data agent + 엔드포인트 config | 계획 |
| F. 안전 자동업데이트만 | agent | adopt | Probe OTA agent + 롤백/단계배포 정책 | 계획 |

- **Extend** 프로파일(A/B/C): §1~§5 의 "서브모듈 + 자사 plugin/bundle/server" 패턴을 해당 헥사곤의 ports/server 에 적용.
- **Adopt** 프로파일(D/E/F): 코드 작성 없이 Probe 헥사곤 바이너리를 배포하고 `*.toml` 로 설정만. (standalone agent 는 port adapter 로 비-Probe 로봇에도 연결 — ADR-019 §0 원칙 3.)
- B/D 는 본체 MVP가 구현됨(MS-005/MS-003 Done) — **상세 소비 절차 문서화가 잔여**(#091 정정: "계획" 표기는 stale였음). E/F 는 agent 헥사곤 본체가 구현되는 milestone(MS-008)에서 확정. 아래는 현존하는 **Profile A(robot)** 의 완전한 절차다.

---

## 1. 레포 스캐폴드 (Profile A — robot, extend)

```
acme-amr/
├── .gitmodules                       # .probe, .cowork 서브모듈
├── .probe/                           # git submodule (무수정)
├── .cowork/                          # git submodule
├── Cargo.toml                        # [workspace], exclude = [".probe"]
├── crates/
│   ├── acme-device-mylidar/          # ScannerPort 구현 (자사 LiDAR)
│   └── acme-attachment-fork/         # LiftPort 구현 (자사 유압 포크 실드라이버)
├── bundles/
│   └── acme-bundle-warehouse-v1/     # ControlProfile + 의존 plugin set
├── servers/
│   └── acme-robot/                   # main + 자사 Factory 레지스트리
└── models/
    └── warehouse-v1.toml             # ModelConfig
```

서브모듈 추가:
```bash
git submodule add <probe-repo-url> .probe
git submodule add <cowork-repo-url> .cowork
git -C .probe checkout <pinned-tag>     # 프레임워크 버전 고정
```

---

## 2. 워크스페이스 Cargo.toml

```toml
# acme-amr/Cargo.toml
[workspace]
resolver = "3"
members = ["crates/*", "bundles/*", "servers/*"]
exclude = [".probe"]          # .probe 는 자체 워크스페이스 — 멤버로 흡수하지 않음

[workspace.package]
edition = "2024"
# ... 자사 메타
```

Probe 크레이트는 **개별 path-dep** 으로 참조 (각 크레이트의 Cargo.toml 에서):
```toml
probe-runtime  = { path = "../../.probe/core/probe-runtime" }
probe-device   = { path = "../../.probe/ports/probe-device" }
probe-attachment = { path = "../../.probe/ports/probe-attachment" }
# 재사용할 plugin
probe-localization-reflector = { path = "../../.probe/plugins/strategies/localizations/probe-localization-reflector" }
```
> Cargo.lock 은 내 레포와 `.probe` 가 각각 가진다(2개). 정상이다.

---

## 3. 단계별

### 3.1 자사 디바이스 드라이버 — `probe_*` Port 구현

```rust
// crates/acme-device-mylidar/src/lib.rs
use probe_device::{ScannerPort, DeviceInfo, DeviceDriver, Connectable, /* ... */};

pub struct AcmeLidar { /* transport, buffers */ }

impl DeviceInfo for AcmeLidar { /* device_id / update_rate_hz / health */ }
impl DeviceDriver for AcmeLidar { /* read() = 실 스캔 수신, write() */ }
impl Connectable for AcmeLidar { /* connect/disconnect/is_connected/reset */ }
impl ScannerPort for AcmeLidar { /* latest_scan 등 */ }
```
어태치먼트 실드라이버도 동일하게 `probe_attachment::LiftPort` 등을 구현
(`acme-attachment-fork`). Direct-Control 이면 `AttachmentRuntime` 이 구동한다.

### 3.2 번들 — ControlProfile + 의존 set (ADR-014)

```rust
// bundles/acme-bundle-warehouse-v1/src/lib.rs
use probe_profile::{ControlProfile, ProfileFamily};

pub struct WarehouseV1Profile;
impl ControlProfile for WarehouseV1Profile {
    fn name(&self) -> &str { "acme-warehouse-v1" }
    fn family(&self) -> ProfileFamily { ProfileFamily::Mobile }
}
```
`Cargo.toml` 의 dependencies 가 이 모델의 plugin set 을 결정한다 (probe plugin + acme plugin).

### 3.3 자사 server + Factory 레지스트리

ModelConfig **스키마/메커니즘은 재사용**, **레지스트리(문자열→생성자)는 자사 작성**
(ADR-019 §6). Probe 의 `servers/robot/src/factory.rs` 패턴을 복제해 자사 arm 추가:

```rust
// servers/acme-robot/src/factory.rs
use probe_runtime::config::DeviceSection;
use probe_device::Connectable;

pub fn build_device(s: &DeviceSection) -> Result<Box<dyn Connectable + Send>, Error> {
    match s.kind.as_str() {
        // 재사용: Probe 가상 디바이스 (sim)
        "virtual_battery" => Ok(Box::new(probe_device_bms_virtual::VirtualBattery::new(/* ... */))),
        // 자사 실드라이버
        "acme_lidar"      => Ok(Box::new(acme_device_mylidar::AcmeLidar::new(/* from s.params */))),
        other => Err(unknown(other)),
    }
}
```
```rust
// servers/acme-robot/src/main.rs
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cfg = probe_runtime::config::ModelConfig::from_toml_str(&load()?)?;
    let loc = factory::build_localization(&cfg.algorithms.localization)?;
    // ... RobotProcess::spawn + device_manager + attach_attachment_runtime (probe_runtime 재사용)
    Ok(())
}
```

### 3.4 모델 config

```toml
# models/warehouse-v1.toml
[robot]
name = "acme-warehouse-v1"

[algorithms.localization]
type = "reflector"            # Probe plugin 재사용

[[devices]]
id = "scanner_front"
type = "acme_lidar"           # 자사 드라이버 (3.3 에서 등록)

[attachment]
id = "fork"
type = "acme_fork"            # 자사 실드라이버
control = "direct"
```

---

## 4. Simulation-First → 실HW 전환 (ADR-017)

```
1) sim:  [[devices]] type = "virtual_battery", [attachment] type = "virtual_lift"
         → 하드웨어 0대로 acme 모델 부팅·검증 (control/safety/attachment 런타임 실구동)
2) real: type 를 "acme_lidar" / "acme_fork" 로 교체 + factory 에 자사 생성자 등록
         → 동일 런타임, 디바이스 계층만 스왑
```
`type` 문자열 + factory 등록 두 곳만 바뀐다. 런타임/알고리즘/안전 로직은 불변.

---

## 5. 규칙 / 주의

- **`.probe` 무수정**: 모든 자사 코드는 내 레포에. Probe 수정이 필요하면 업스트림에 기여(PR) 후 서브모듈 bump.
- **네임스페이스**: 자사 크레이트는 전부 `{vendor}-{slot}-{name}`. 프레임워크 것(`probe-*`)과 충돌하지 않는다.
- **ports 안정성**: `.probe` 를 bump 할 때 `ports/` 변경이 자사 드라이버를 깨뜨릴 수 있다 — 릴리스 노트/semver 확인.
- **디렉토리 규약**(`<group>/<category>/<package>`)을 자사 crates/ 에도 동일 적용하면 일관성 유지.

---

## 부록: 최소 의존 매트릭스

| 만들려는 것 | 의존하는 `.probe` 크레이트 |
|---|---|
| 디바이스 드라이버 | `ports/probe-device` (또는 `ports/probe-attachment`) |
| 번들(ControlProfile) | `ports/probe-profile` + 선택한 plugin 크레이트들 |
| server | `core/probe-runtime` (RobotProcess/ModelConfig/AttachmentRuntime) + ports + plugins |
| 알고리즘 교체 | 해당 `ports/probe-{localization,navigation,perception}` |
