# ADR-013: Port Slot Layout & Directory Convention — 슬롯 단위 룰 + 책임 카테고리 그룹화

| 항목 | 내용 |
|------|------|
| 상태 | Accepted |
| 날짜 | 2026-04-10 |
| 관련 Intent | INT-001 ~ INT-008 |
| 관련 Milestone | MS-004, MS-005, MS-009, MS-010, MS-011, MS-012, MS-013 |
| 선행 ADR | ADR-004 (Hexagonal), ADR-006 (Robot Port Architecture), ADR-011 (LocalizationPort), ADR-012 (2-Layer Device) |
| 결정자 | lim8603 (Master) |
| 제안자 | Forge (AI) |

---

> **Amendment 2026-04-16 (세션 #026)**: 루트 디렉토리 구조 개선 — C-2 카테고리들을 루트에서 `plugins/` 하위로 이동. `algorithms/` 그룹을 해체하여 `localizations/`, `navigations/`, `perceptions/`를 `plugins/` 직속으로 승격. 크레이트 명명 패턴을 `probe-{slot}-{name}`으로 통일 (`{name}` = free-form: 알고리즘명, 벤더, 벤더-모델, sim 등). core 크레이트 명명은 `core/probe-{slot}/`으로 확정 (`-port-` 접두사는 세션 #025에서 이미 제거됨). **핵심 룰 (1 Port = 1 슬롯 = 1 core 크레이트 = 1 구현체 폴더), C-2 책임 카테고리 분류, 슬롯 단위 매칭 원칙은 모두 유효.** 변경된 것은 (1) 카테고리들의 루트 배치 → `plugins/` 하위 배치, (2) `algorithms/` 해체, (3) `{name}` free-form 통일뿐임.

> **Amendment 2026-04-25 (세션 #055)**: device 카테고리 크레이트 해체 계획 **철회**. `core/probe-device` 단일 크레이트 + `src/{slot}/` 모듈 구조를 **영구 유지**한다. 핵심 룰 "1 Port = 1 슬롯 = 1 core 크레이트"에서 **device 카테고리를 예외로 명시**: device 슬롯은 `probe-device` 크레이트 내 모듈로 유지하며, 슬롯별 core 크레이트를 만들지 않는다. **근거**: (1) `probe-device`는 trait 정의 + 공유 타입 전용 크레이트로 영구 경량 — heavy dependency 유입 경로 없음 (벤더 구현은 `plugins/devices/{slot}/`에 별도 크레이트로 존재). (2) 12 slot을 개별 크레이트로 분리하면 `core/` 디렉토리 오염 (16→29) + Cargo.toml 13개 유지 비용이 발생하나 실질적 이득(컴파일 격리, 벤더 최소 의존 등)이 없음 — monorepo 운영, 외부 퍼블리시 계획 없음, 빌드 1초대. (3) 현재 12 slot × 4-file 모듈 구조가 이미 충분한 책임 경계를 제공하며, `pub mod` + re-export로 API 캡슐화 제어 중. (4) YAGNI — 분리 필요 시점에 해당 slot만 점진적으로 분리 가능. §3 표·§10 표의 `probe-{slot}/` (⏳ MS-010) 표기는 본 amendment로 **삭제된 것으로 간주**. TASK-081D Cancelled.

> **Amendment 2026-04-18 (세션 #030)**: device 카테고리 Port 슬롯의 신설 시점 명문화. **기존 `core/probe-device` 가 살아 있는 동안에는, 새로운 device 카테고리 슬롯(scanner / imu / bms / vision / iomap / joystick / mcu)이 등장하더라도 슬롯별 신규 core 크레이트를 만들지 않고 `core/probe-device/src/{slot}/` 모듈로 추가한다.** §10 표가 명시한 "MS-010 시점에 `core/probe-device` 해체 + 카테고리별 core 크레이트 분리" 계획은 그대로 유효 — 일괄 해체 시점에 모든 device 슬롯이 한꺼번에 자체 core 크레이트로 분리된다. 이번 amendment 는 그 시점 *전까지의* 작업 패턴만 정한다. **근거 3가지**: (1) TASK-034 (sensor 인터페이스) 가 이미 `core/probe-device/src/sensor.rs` 단일 모듈에 5종 스캐너 + IMU 카테고리를 모은 precedent 를 만듦 — 추가 device 카테고리는 동일 패턴을 따르는 것이 일관됨. (2) `SensorHealth`, `MountingPosition`, `ValidationError` 같은 공통 타입을 `probe-device` 안에서 그대로 재사용 가능 — 슬롯별 크레이트로 즉시 분리하면 공통 타입 위치/복제 문제가 발생. (3) 슬롯 단위 룰의 핵심은 *1 Port = 1 슬롯 = 1 구현체 폴더* 매칭이며, 그 슬롯의 trait 정의가 *물리적으로 어느 크레이트 파일에 있는지* 와는 직교. `plugins/devices/bms/probe-bms-{name}/` (별도 크레이트) ↔ `core/probe-device::bms` (모듈) 의 단위 비대칭은 import 경로(`use probe_device::bms::*`)로 자연 흡수되며 슬롯 매칭을 깨지 않음. **첫 적용 사례**: TASK-101 (BmsPort) — `core/probe-device/src/bms/{mod,types,port,stub}.rs`. **§3 표·§10 표·§4 디렉토리 구조의 `probe-{slot}/` (⏳ MS-010) 표기는 일괄 해체 후의 *최종 상태* 를 가리키는 것으로 해석한다.**

## 컨텍스트

세션 #020 (2026-04-09) 에서 ADR-006 의 알고리즘 크레이트 분리 결정을 실행하면서 ADR 없이 즉흥적으로 `algorithms/probe-localization/`, `algorithms/probe-navigation/` 두 크레이트를 만들었다. 세션 #021 (2026-04-10) 에서 이 결정에 대한 사용자 의문 — "이게 맞는 위치인가? plugins/ 로 가야 하는 것 아닌가?" — 으로 시작하여 plugin 아키텍처 본질을 다시 검토하는 과정에서 다음 사실들이 드러났다.

### 발견된 모순

1. **ADR-006 의 비대칭** — §1.1~§1.6 에 정의된 Port trait 카테고리들이 §4 의 디렉토리 구조와 정확히 매칭되지 않음. Robot 영역은 책임 카테고리 축으로 분리(devices/attachments/adapters), Fleet 영역은 영역 축으로 한 데 묶임(plugins/). 어제 만든 algorithms/ 는 이 비대칭의 즉흥적 패치였다.

2. **ADR-004 ↔ ADR-006 plugins/ 정의 모순** — ADR-004 §4 는 plugins/ 를 "알고리즘 플러그인 (core Trait 구현)" 으로 *넓게* 정의했으나, ADR-006 §4 는 "Fleet 확장 플러그인" 으로 *좁게* 재정의. 이 의미 변화가 명문화되지 않음.

3. **카테고리가 너무 거칠다** — algorithms/ 안에 LocalizationPort, NavigationPort, PerceptionPort 3 개의 별개 슬롯이 들어감. devices/ 도 마찬가지로 6 개 trait 묶음. *한 시점에 한 구현체만 활성화되는 단위* = 슬롯 = Port trait 1 개.

4. **Run Bundle 매트릭스 매칭 문제** — ADR-006 §5 toml 설정 (`[algorithms.localization]`) 이 이미 슬롯 단위 매트릭스. 폴더 구조와 config 키가 1:1 매칭되어야 깔끔하다.

5. **이름 충돌** — `missions/` 같은 직관적 카테고리 이름이 우리 도메인의 Mission 개념과 충돌. mcs/wms 를 missions/ 로 묶을 수 없음.

### Framing — SDx + 오픈소스 생태계

이 결정의 framing 으로 두 가지 가정을 받아들인다:

- **SDx (Software Defined Everything)** — Port/Interface = 우리가 정의한 계약, 외부 이행자가 그 계약을 구현. 코드베이스의 1차 사용자는 *계약 이행자* (외부 vendor, 알고리즘 개발자, 시설 엔지니어). 디렉토리 구조는 이행자가 보기 편해야 한다.
- **오픈소스 생태계** — 외부 참여자가 다수 등장하는 시나리오를 가정. 단, 모든 슬롯이 동등하게 활발한 것은 아님 (예: facilities/door 는 거의 in-tree only). 슬롯별 활발도 차이는 그룹화로 흡수.

성공한 SDV/SDF 프로젝트들 (Apollo, Autoware, AUTOSAR Classic, ROS 2, OpenStack, Kubernetes) 은 모두 **책임 카테고리 축**으로 디렉토리를 1차 분류한다. 영역 축 (front/back, robot/fleet) 은 거의 사용되지 않는다 — 외부 이행자가 *책임* 으로 사고하지 *영역* 으로 사고하지 않기 때문이다.

---

## 결정

### 핵심 룰

> **1 Port trait = 1 슬롯 = 1 core 크레이트 = 1 구현체 폴더**

- **슬롯**: 한 시점에 한 구현체만 활성화되는 단위. Port trait 1 개에 대응.
- **core 크레이트**: 슬롯의 trait 정의 + I/O 타입 + Stub + conformance test. 이름은 `core/probe-{slot}/`.
- **구현체 폴더**: `plugins/` 아래에 위치하며, 그 trait 의 in-tree builtin 구현체들을 포함. 폴더 안에 평탄하게 여러 구현 변형 (vendor, algorithm 종류 등) 이 들어갈 수 있다.
- **버전 표기**: SemVer 는 Cargo.toml `version`. 폴더/패키지 이름에는 알고리즘 종류만 (cargo/ROS 표준).

### 그룹화 축 — C-2 (책임 카테고리)

모든 구현체 카테고리는 **`plugins/`** 아래에 배치한다. 카테고리 내부는 **책임 카테고리**로 분류한다. Robot/Fleet 영역 정보는 메타데이터 (toml config, README, Cargo features) 로 표현하고 디렉토리 구조에는 반영하지 않는다.

#### plugins/ 하위 구조

`plugins/` 아래 폴더는 두 종류로 나뉜다:

- **슬롯 폴더** — 구현체 크레이트를 직접 포함 (예: `localizations/probe-localization-reflector/`)
- **카테고리 폴더** — 하위에 슬롯 폴더를 포함 (예: `devices/bms/probe-bms-sim/`)

단일 슬롯이면서 도메인에서 독립적 개념인 경우 `plugins/` 직속 슬롯 폴더로 배치한다. 동종 슬롯이 여러 개이면 카테고리 폴더로 묶는다.

| plugins/ 하위 폴더 | 유형 | 슬롯 (Port trait) | 영역 |
|-------------------|------|-----------------|------|
| `localizations/` | 슬롯 폴더 | localization | Robot |
| `navigations/` | 슬롯 폴더 | navigation | Robot |
| `perceptions/` | 슬롯 폴더 | perception | Robot |
| `devices/` | 카테고리 폴더 | scanner, imu, bms, vision, iomap, joystick, mcu | Robot |
| `attachments/` | 카테고리 폴더 | conveyor, lift, manipulator | Robot |
| `kinematics/` | 슬롯 폴더 | kinematics | Robot |
| `orchestration/` | 카테고리 폴더 | scheduler, router, traffic | Fleet |
| `facilities/` | 슬롯 폴더 | facility (door, elevator, charger, autogate) | Fleet |
| `builtins/` | 카테고리 폴더 | mcs, wms (간이 상위 시스템 서버) | Fleet |
| `services/` | 슬롯 폴더 | service (opcua, mqtt-pub, rest, custom) | Fleet |
| `streams/` | 카테고리 폴더 | video, cctv | Robot ↔ Fleet (양쪽) |
| `interfaces/` | 카테고리 폴더 | fleet-interface, host-interface, hmi-remote, hmi-panel | 통신 |

기존 톱-레벨 `adapters/` 는 `plugins/interfaces/` 로 통합되어 사라진다 (점진).

### 명명 패턴

- **core 크레이트**: `core/probe-{slot}/` (예: `core/probe-localization`, `core/probe-device`)
- **구현체 크레이트**: `probe-{slot}-{name}` — `{name}` 은 슬롯 안에서 고유한 **free-form 문자열**
- **폴더는 복수형**: `localizations/`, `scanners/`, ... (슬롯 안에 여러 구현체가 들어가는 의미 자연)
- **슬롯 폴더 직속 배치**: `plugins/` 직속 슬롯 폴더는 슬롯 폴더명 = 복수형 (예: `plugins/localizations/probe-localization-reflector/`)
- **카테고리 폴더 내 배치**: `plugins/{category}/{slot}s/probe-{slot}-{name}/` (예: `plugins/devices/bms/probe-bms-sim/`)

#### {name} free-form 규칙

| 상황 | {name} 예시 | 전체 크레이트명 |
|------|------------|---------------|
| 시뮬레이션 | `sim` | `probe-bms-sim` |
| 알고리즘 | `reflector`, `lio-slam` | `probe-localization-reflector` |
| 모델명으로 유일 | `r2000` | `probe-scanner-r2000` |
| 벤더 구분 필요 | `pepperl-r2000` | `probe-scanner-pepperl-r2000` |
| 프로토콜 | `vda5050`, `grpc` | `probe-fleet-interface-vda5050` |
| 단일 구현 | 접미사 없음 | `probe-host-interface` |

### 디렉토리 구조 (최종)

```
probe/
├── core/                                Port trait 정의 + 도메인 모델
│   ├── probe-world/, probe-event/, probe-clock/, probe-math/
│   ├── probe-adapter/, probe-alarm/, probe-filter/, probe-device/
│   ├── probe-runtime/, probe-tests/
│   ├── probe-robot/                     Robot 도메인 모델 + 공통 제어 골격
│   ├── probe-localization/              LocalizationPort
│   ├── probe-navigation/                NavigationPort
│   ├── probe-perception/                PerceptionPort
│   ├── probe-profile/                   ControlProfile (ADR-014)
│   ├── probe-kinematics/               ⏳ (MS-009)
│   ├── probe-scanner/, -imu/, -bms/, ...   ⏳ (MS-010)
│   ├── probe-conveyor/, -lift/, -manipulator/ ⏳ (MS-010)
│   ├── probe-scheduler/, -traffic/, -router/ ⏳ (MS-005)
│   ├── probe-facility/, -service/, -video/, -cctv/ ⏳ (MS-011)
│   └── probe-fleet-interface/, -host-interface/, -hmi-remote/, -hmi-panel/ ⏳ (MS-011)
│
├── plugins/                             Port trait 구현체 (C-2 책임 카테고리)
│   ├── localizations/                   슬롯 폴더 — LocalizationPort 구현체
│   │   └── probe-localization-reflector/
│   ├── navigations/                     슬롯 폴더 — NavigationPort 구현체
│   │   └── probe-navigation-hierarchical-mppi/
│   ├── perceptions/                     슬롯 폴더 — PerceptionPort 구현체
│   │   └── probe-perception-traversal-grid/
│   ├── devices/                         카테고리 폴더 ⏳ (MS-010)
│   │   └── bms/, scanners/, imus/, visions/, joysticks/, iomaps/, mcus/
│   ├── attachments/                     카테고리 폴더 ⏳ (MS-010)
│   │   └── conveyors/, lifts/, manipulators/
│   ├── kinematics/                      슬롯 폴더 ⏳ (MS-009)
│   ├── orchestration/                   카테고리 폴더 ⏳ (MS-005)
│   │   └── schedulers/, routers/, traffics/
│   ├── facilities/                      슬롯 폴더 ⏳ (MS-011)
│   ├── builtins/                        카테고리 폴더 ⏳ (MS-011)
│   │   └── mcs/, wms/
│   ├── services/                        슬롯 폴더 ⏳ (MS-011)
│   ├── streams/                         카테고리 폴더 ⏳ (MS-011)
│   │   └── videos/, cctvs/
│   ├── interfaces/                      카테고리 폴더 ⏳ (MS-011)
│   │   └── fleet-interfaces/, host-interfaces/, hmi-remotes/, hmi-panels/
│   └── adapters/                        (Deprecated — interfaces/ 로 점진 통합)
│       ├── probe-adapter-sim/
│       └── probe-adapter-vda5050/
│
├── servers/                             서버 바이너리 (fleet, solution)
├── client/                              React/TypeScript 프론트엔드
├── proto/                               Protobuf API 정의
│   └── probe-proto/
├── bundles/                             배포 번들 (ADR-014)
└── docs/                                문서
```

⏳ = 점진 마이그레이션 (해당 MS/TASK 진입 시점에 구현)

### Run Bundle Config 매칭

폴더 구조와 toml 설정의 슬롯 단위 1:1 매칭:

```toml
# 예시 robot config
[robot.algorithms.localization]
impl = "probe-localization-reflector"

[robot.algorithms.navigation]
impl = "probe-navigation-astar"

[robot.devices.scanner]
impl = "probe-scanner-r2000"

[robot.kinematics]
impl = "probe-kinematics-doublesteer"

[fleet.orchestration.scheduler]
impl = "probe-scheduler-greedy"

[fleet.builtins.mcs]
impl = "probe-mcs-builtin-simple"
```

영역 (robot/fleet) 은 toml top-level 에서, 책임 카테고리는 그 아래에서, 슬롯과 구현체가 1:1 매칭.

### 마이그레이션 전략

- **Phase 1 (2026-04-10, 세션 #021)** — 알고리즘 3 슬롯 trait 분리 + 폴더 구조화 + 빈 청사진 폴더
- **Phase 2 (2026-04-10, 세션 #021)** — ADR-014 작성 + bundles/ 디렉토리 + ControlProfile trait
- **Phase 3 (2026-04-16, 세션 #026)** — `plugins/` 상위 디렉토리 도입:
  - 루트의 C-2 카테고리 폴더 12개를 `plugins/` 아래로 이동
  - `algorithms/` 그룹 해체 → `localizations/`, `navigations/`, `perceptions/` 직속 승격
  - `adapters/`를 `plugins/adapters/`로 이동 (Deprecated 유지)
  - Cargo.toml workspace members 경로 갱신
- **점진 (TASK 진입 시점)** — 나머지 슬롯들은 해당 MS/TASK 시작 시 룰에 따라 신설

### 슬롯 폴더 직속 배치 규칙

`plugins/` 직속 배치 (슬롯 폴더) 대상:
- `localizations/` — LocalizationPort 1 개
- `navigations/` — NavigationPort 1 개
- `perceptions/` — PerceptionPort 1 개
- `kinematics/` — ForwardKinematics 1 개
- `facilities/` — FacilityPort 1 개 (door/elevator/charger 등은 같은 trait 의 구현체)
- `services/` — ServicePort 1 개

이외의 카테고리 (devices, attachments, orchestration, builtins, streams, interfaces) 는 카테고리 폴더로 묶어 내부에 `{slot}s/probe-{slot}-{name}/` 형태로 배치.

---

## 이전 ADR 과의 관계

본 ADR 은 다음 이전 ADR 의 디렉토리/위치 디테일을 갱신한다. 핵심 결정은 모두 유효하며, 각 ADR 의 충돌 섹션에 amendment box 가 추가된다 (옵션 B — ADR immutability 보존).

| ADR | 갱신되는 부분 | 유효한 핵심 결정 |
|------|------------|--------------|
| ADR-004 (Hexagonal Architecture) | §4 폴더 구조 — `plugins/` 의 좁은 정의, core 크레이트 목록 | Hexagonal 패턴, core/plugin/adapter 분리 원칙, DDD 전술 패턴 |
| ADR-006 (Robot Port Architecture) | §1.1~§1.6 trait 위치 (`core/probe-robot/src/port.rs` 등), §4 크레이트 구조 | Port trait 패턴, 6 카테고리 Port, 설정 기반 조립, RT/tokio 분리, ControlRuntime 패턴 |
| ADR-011 (LocalizationPort 계약) | LocalizationPort *위치* (probe-robot → probe-port-localization) | PoseQuality 필수 + CovarianceProvider 선택 (내용 그대로) |
| ADR-012 (2-Layer Device) | Layer 1 trait 들이 어디에 분산되는지 (한 곳 → core/probe-port-X 로 분산) | 2-Layer 패턴 (행동 계약 + 하드웨어 supertrait) |

ADR-006 §3 의 ControlProfile 위치/구조는 ADR-014 (Bundle Architecture) 에서 다룬다.

ADR-001/002/003/005/007/008/009/010 은 본 ADR 과 직교하므로 amend 불필요.

---

## 점진 마이그레이션 매핑

각 미래 슬롯이 어느 TASK/MS 진입 시점에 신설되는지:

| 슬롯 신설 | 등장 시점 | 비고 |
|---------|---------|------|
| `kinematics/` 4종 + `core/probe-port-kinematics/` | MS-009 (TASK-068+) | ForwardKinematics trait 이동, motor/motion 일부 분리 검토 |
| `devices/scanners/, imus/, bms/, visions/, joysticks/, iomaps/` + 각 core | MS-010 (TASK-081+) | 기존 `core/probe-device` 해체 |
| `attachments/conveyors/, lifts/, manipulators/` + 각 core | MS-010 | Attachment Port trait 정의 |
| `orchestration/schedulers/, traffics/, routers/` + 각 core | MS-005 (TASK-044+) | Fleet Orchestrator Port trait 신설 |
| `builtins/mcs/, wms/` | MS-011 (TASK-095) | 간이 상위 시스템 서버 (MCS/WMS) |
| `facilities/, services/, streams/videos/, cctvs/` + 각 core | MS-011 (TASK-090+) | Fleet 시설/서비스/스트리밍 |
| `interfaces/fleet-interfaces/, host-interfaces/, hmi-remotes/, hmi-panels/` + 각 core | MS-011 | 통신 인터페이스 (Fleet↔Robot, Fleet↔Host, HMI) |
| `bundles/robot-bundle-*`, `bundles/fleet-bundle-*` 첫 instance | MS-005 / MS-009 진입 시 | 실제 robot 모델 등장과 함께 |

---

## 대안 검토

| 대안 | 장점 | 단점 | 판정 |
|------|------|------|------|
| 길 X (그룹화 없이 평탄) | 1:1 매칭 절대, step 2 일관 | 톱-레벨 25+ 폴더, 비활발 슬롯도 노출 | **기각** (인지 부담) |
| C-1 (영역 축 robot/fleet) | 영역 의존성 명시, 서버 매칭 자연 | 외부 이행자가 영역으로 사고 안 함, 영역 모호 슬롯 존재 | **기각** (SDx framing 약함) |
| C-2 (루트에 카테고리 평탄 배치) | SDV/SDF 표준, 외부 이행자 친화 | 루트 18+ 폴더로 혼잡, core/client/servers와 분류 축 혼재 | **기각** (Amendment 2026-04-16) |
| C-3 (plugins/ 한 겹, 카테고리 없음) | 가장 깔끔한 톱-레벨 | plugins/ 비대, 슬롯 간 구분 약함 | **기각** (한 폴더 비대) |
| **C-2' (plugins/ + 내부 C-2 카테고리)** | 루트 7개로 깔끔, 카테고리 구조 보존, 헥사고날 아키텍처 시각화 (core=중심, plugins=외곽) | plugins/ 1단계 깊어짐 | **채택** (Amendment 2026-04-16) |

---

## 결과

1. Phase 1 (세션 #021): algorithms/ 정리 + trait 분리 + odometry/path_follower 이름 변경 + 빈 청사진 폴더
2. Phase 2 (세션 #021): ADR-014 (Bundle Architecture) + bundles/ + ControlProfile
3. Phase 3 (세션 #026): `plugins/` 도입 — 루트 카테고리 12개 → `plugins/` 하위 이동, `algorithms/` 해체, 네이밍 규칙 `{name}` free-form 통일
4. ADR-004/006/011/012 amend box 추가 (옵션 B)
5. 점진 마이그레이션은 각 MS/TASK 진입 시점에 룰 따라 자연스럽게 적용
