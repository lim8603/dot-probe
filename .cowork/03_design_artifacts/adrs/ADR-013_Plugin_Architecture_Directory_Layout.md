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
- **core 크레이트**: 슬롯의 trait 정의 + I/O 타입 + Stub + conformance test. 이름은 `core/probe-port-{slot}/`.
- **구현체 폴더**: 그 trait 의 in-tree builtin 구현체들. 폴더 안에 평탄하게 여러 구현 변형 (vendor, algorithm 종류 등) 이 들어갈 수 있다.
- **버전 표기**: SemVer 는 Cargo.toml `version`. 폴더/패키지 이름에는 알고리즘 종류만 (cargo/ROS 표준).

### 그룹화 축 — C-2 (책임 카테고리)

톱-레벨 카테고리는 **책임 카테고리**로 분류한다. Robot/Fleet 영역 정보는 메타데이터 (toml config, README, Cargo features) 로 표현하고 디렉토리 구조에는 반영하지 않는다.

#### 카테고리 세트 (10개)

| 카테고리 | 슬롯 (Port trait) | 영역 |
|---------|-----------------|------|
| `algorithms/` | localization, navigation, perception | Robot |
| `devices/` | scanner, imu, bms, vision, iomap, joystick, mcu | Robot |
| `attachments/` | attachment(base), conveyor, lift, manipulator | Robot |
| `kinematics/` | kinematics (=슬롯, step 2 예외) | Robot |
| `orchestration/` | scheduler, fleet-planner, traffic | Fleet |
| `facilities/` | facility (door, elevator, charger, autogate) | Fleet |
| `builtins/` | mcs, wms (간이 상위 시스템 서버) | Fleet |
| `services/` | service (opcua, mqtt-pub, rest, custom) | Fleet |
| `streams/` | video, cctv | Robot ↔ Fleet (양쪽) |
| `interfaces/` | fleet-interface (= RobotAdapter 진화), host-interface, hmi-remote, hmi-panel | 통신 |

기존 톱-레벨 `adapters/` 는 `interfaces/` 로 통합되어 사라진다 (점진).

### 명명 패턴

- **core 크레이트**: `core/probe-port-{slot}/` (예: `core/probe-port-localization`)
- **구현체 크레이트**: `probe-{slot}-{name}` (예: `probe-localization-reflector`, `probe-scanner-r2000`)
- **폴더는 복수형**: `localizations/`, `scanners/`, ... (슬롯 안에 여러 구현체가 들어가는 의미 자연)
- **카테고리=슬롯 예외 (step 2)**: 카테고리 안에 슬롯이 1 개뿐이면 슬롯 폴더 생략. 예: `kinematics/probe-kinematics-doublesteer/`. 후보: kinematics, facilities, services.

### 디렉토리 구조 (최종)

```
probe/
├── core/                                Port trait 정의 + 도메인 모델
│   ├── probe-world/, probe-event/, probe-clock/, probe-math/, probe-runtime/, probe-tests/
│   ├── probe-robot/                     Robot 도메인 모델 + 공통 제어 골격
│   ├── probe-port-localization/         🆕 LocalizationPort
│   ├── probe-port-navigation/           🆕 NavigationPort
│   ├── probe-port-perception/           🆕 PerceptionPort
│   ├── probe-port-kinematics/           ⏳ (MS-009)
│   ├── probe-port-scanner/, -imu/, -bms/, ...   ⏳ (MS-010)
│   ├── probe-port-conveyor/, -lift/, -manipulator/ ⏳ (MS-010)
│   ├── probe-port-scheduler/, -traffic/, -fleet-planner/ ⏳ (MS-005)
│   ├── probe-port-facility/, -service/, -video/, -cctv/ ⏳ (MS-011)
│   ├── probe-port-fleet-interface/, -host-interface/, -hmi-remote/, -hmi-panel/ ⏳ (MS-011)
│   └── probe-port-control-profile/      🆕 (ADR-014)
│
├── algorithms/                          Robot 알고리즘
│   ├── localizations/probe-localization-reflector/
│   ├── navigations/probe-navigation-astar/
│   └── perceptions/probe-perception-traversal-grid/
│
├── devices/                             ⏳ (MS-010)
│   └── scanners/, imus/, bms/, visions/, joysticks/, iomaps/, mcus/
│
├── attachments/                         ⏳ (MS-010)
│   └── conveyors/, lifts/, manipulators/
│
├── kinematics/                          ⏳ (MS-009) — 카테고리=슬롯
│
├── orchestration/                       ⏳ (MS-005)
│   └── schedulers/, fleet-planners/, traffics/
│
├── facilities/                          ⏳ (MS-011) — 카테고리=슬롯
├── builtins/                            ⏳ (MS-011) — 간이 상위 시스템 서버
│   └── mcs/, wms/
├── services/                            ⏳ (MS-011) — 카테고리=슬롯
├── streams/                             ⏳ (MS-011)
│   └── videos/, cctvs/
├── interfaces/                          ⏳ (MS-011)
│   └── fleet-interfaces/, host-interfaces/, hmi-remotes/, hmi-panels/
│
├── bundles/                             ⏳ (ADR-014, Phase 2)
│
├── adapters/                            (Deprecated — interfaces/ 로 점진 통합)
│   ├── probe-adapter-sim/
│   └── probe-adapter-vda5050/
│
├── servers/, client/, proto/, docs/, .cowork/
└── ...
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

### 마이그레이션 전략 — Option D (하이브리드)

큰 폭의 일괄 마이그레이션은 리스크가 크고 진행 중 작업과 충돌. 하이브리드 전략:

- **Phase 1 (즉시)** — 사용자가 "찜찜하다" 고 느끼는 algorithms/ 핵심만 정리:
  - 알고리즘 3 슬롯 (localization, navigation, perception) 의 trait 분리 + 폴더 변형
  - probe-robot 잔여 모듈 이름 명료화 (localization.rs → odometry.rs, planner.rs → path_follower.rs)
  - 빈 미래 슬롯 폴더 + .gitkeep + README (청사진 시각화)
  - 이전 ADR amend 표시
- **Phase 2 (Phase 1 commit 후)** — ADR-014 작성 + bundles/ 디렉토리 + ControlProfile trait
- **점진 (TASK 진입 시점)** — 나머지 슬롯들 (kinematics, devices, attachments, orchestration, facilities, builtins, services, streams, interfaces) 은 해당 MS/TASK 시작 시 룰에 따라 신설

### 카테고리=슬롯 예외 (step 2)

카테고리 안에 슬롯이 1 개뿐이면 슬롯 폴더를 생략한다. 예외 적용 카테고리:
- `kinematics/` — ForwardKinematics 1 개
- `facilities/` — FacilityPort 1 개 (door/elevator/charger 등은 같은 trait 의 구현체)
- `services/` — ServicePort 1 개

이외의 카테고리는 모두 `{category}/{slot}s/probe-{slot}-{name}` 형태로 step 3.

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
| `orchestration/schedulers/, traffics/, fleet-planners/` + 각 core | MS-005 (TASK-044+) | Fleet Orchestrator Port trait 신설 |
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
| **C-2 (책임 카테고리 축)** | SDV/SDF 표준, ADR-006 §5 toml 매칭, 외부 이행자 친화 | 톱-레벨 약간 증가, 카테고리 분류 자율성 (강점이자 약점) | **채택** |
| C-3 (plugins/ 한 겹) | 가장 깔끔한 톱-레벨 | plugins/ 비대, Robot/Fleet 영역 불명 | **기각** (한 폴더 비대) |

---

## 결과

1. Phase 1 즉시 마이그레이션 (algorithms/ 정리 + trait 분리 + odometry/path_follower 이름 변경 + 빈 청사진 폴더)
2. ADR-004/006/011/012 amend box 추가 (옵션 B)
3. ADR registry 갱신
4. ADR-014 (Bundle Architecture) 후속 작성 (Phase 2)
5. 점진 마이그레이션은 각 MS/TASK 진입 시점에 룰 따라 자연스럽게 적용
