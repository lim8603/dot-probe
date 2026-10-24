# ADR-014: Bundle Architecture — robot-bundle/fleet-bundle 빌드/배포 단위 + 이기종 fleet 지원

| 항목 | 내용 |
|------|------|
| 상태 | Accepted |
| 날짜 | 2026-04-10 |
| 관련 Intent | INT-001 ~ INT-008 |
| 관련 Milestone | MS-004, MS-005, MS-009, MS-010 |
| 선행 ADR | ADR-006 (Robot Port Architecture, §3 ControlRuntime), ADR-013 (Port Slot Layout & Directory Convention) |
| 결정자 | lim8603 (Master) |
| 제안자 | Forge (AI) |

---

## 컨텍스트

ADR-013 은 plugin (Port trait 구현체) 의 디렉토리/명명/카테고리 룰을 확정했지만, **여러 plugin 을 한 robot 모델 또는 한 fleet deployment 로 *조립* 하는 단위** 는 정의하지 않았다. 세션 #021 토론에서 사용자가 다음 통찰을 던졌다:

> "fleet-bundle에 이기종 로봇이라면 robot-bundle이 개별적으로 필요하잖아?"

이 한 마디가 두 가지 사실을 드러냈다:

1. **Fleet 은 robot 의 컨테이너가 아니라 운영 단위다.** Fleet 안에 robot 들이 "들어있는" 것이 아니라, Fleet 가 robot 들을 "운영"한다. 각 robot 모델은 자기만의 plugin set (kinematics, devices, algorithms) 을 가지며, Fleet server 는 그 모델들을 조정한다.

2. **현실의 AGV 현장은 이기종이 일반적이다.** 한 창고에 doublesteer warehouse AGV + 차동구동 pallet jack + (미래에) quadruped inspector 가 같은 fleet 에서 함께 운영되는 시나리오는 흔하다. 각 모델은 완전히 다른 plugin set 을 필요로 한다.

ADR-006 §3 의 `ControlRuntime<T: ControlProfile>` 패턴은 이미 robot 모델별 차이의 추상화를 정의했지만 (MobileProfile / AttachmentProfile / ManipulatorProfile), **여러 ControlProfile 을 한 시스템에서 동시 운영** 하는 단위는 명시되지 않았다. ADR-014 는 그 빈 자리를 채운다.

### Bundle 의 본질

- **`ControlProfile` (ADR-006 §3)** — robot 모델의 plugin set 을 type-level 로 추상화하는 trait. 예: `MobileProfile<Kinematics=DoubleSteer, Scanner=R2000, Localization=Reflector, ...>`
- **`bundle`** — 그 ControlProfile + Cargo dependencies + default config 를 묶은 빌드/배포 단위. 한 robot server 또는 한 fleet server 가 빌드하는 cargo crate.

bundle 과 ControlProfile 은 같은 것의 두 표현이다 — bundle 은 빌드/배포 측면, ControlProfile 은 런타임 측면.

---

## 결정

### 1. Bundle 의 분류

| Bundle 종류 | 내용 | 빌드 단위 |
|-----------|------|---------|
| **`robot-bundle-{model}`** | 한 robot 모델의 plugin set (kinematics + scanner + imu + bms + localization + navigation + perception + ...) | 한 robot server 바이너리 |
| **`fleet-bundle-{deployment}`** | Fleet 측 plugin set (scheduler + traffic + mcs + wms + facilities + ...) + 운영하는 robot-bundle 들에 대한 의존 | Fleet server 바이너리 |

### 2. 이기종 fleet 운영 시나리오

```
한 창고 운영 = fleet-bundle-warehouse-default
                 + robot-bundle-doublesteer-warehouse-v1   (3대)
                 + robot-bundle-pallet-jack-v2              (5대)
                 + robot-bundle-quadruped-inspector         (1대)
```

`fleet-bundle-warehouse-default` 의 Cargo.toml 은 Fleet 측 plugin 외에 **여러 robot-bundle-* 크레이트에 의존** 한다. Fleet server 가 운영해야 할 이기종 robot 모델 수만큼 robot-bundle-* 를 알고 있어야 한다. 새 robot 모델 추가 = 새 robot-bundle-* 크레이트 추가.

> **#350 근거 정정** — 위 인용(「이기종 로봇이라면 robot-bundle 이 개별적으로 필요하잖아?」)은 *모델마다 로봇 번들이 따로 있어야 한다*는 말이고, *관제 번들이 로봇 번들에 컴파일 의존한다*는 말은 없다. 이 절은 Master 질문보다 넓게 옮겼다. 컴파일 의존은 ADR-006 핵심 원칙 3(「새 로봇 모델 = 새 toml, 서버 재빌드 불필요」)과 긴장한다 — 모델 하나를 더할 때마다 관제를 다시 빌드한다. 결정은 이 정정으로 바뀌지 않는다(바꿀지는 결정 사항 · `bundles/` 는 아직 README 뿐이다).

### 3. 디렉토리 구조 — 옵션 4 (bundles/ 일급 시민)

```
bundles/                                  ⏳ (Phase 2 신설, 첫 instance 는 점진)
├── robot-bundle-warehouse-agv/
│   ├── Cargo.toml          (의존성: 필요한 plugin crate 들)
│   ├── src/lib.rs          (ControlProfile 등록 + register())
│   └── config.toml         (기본 파라미터, override 가능)
├── robot-bundle-pallet-jack/
├── robot-bundle-quadruped-inspector/
├── fleet-bundle-warehouse-default/
└── fleet-bundle-port-mixed/
```

bundles/ 는 cargo workspace member 로 참여하고, 각 bundle 자체가 작은 cargo 크레이트다. 그 안에 ControlProfile 구현체 + default config 가 함께 위치한다.

### 4. ControlProfile trait 의 위치

> **`core/probe-port-control-profile/`** — 별도 trait 크레이트.

ADR-013 의 룰 ("1 Port trait = 1 슬롯 = 1 core 크레이트") 을 일관되게 적용한다. ControlProfile 도 contract 이므로 trait 으로서 1급 시민이며, 외부 이행자가 custom robot model framework 을 구현할 수 있다.

이 크레이트가 정의하는 것:

```rust
// core/probe-port-control-profile/src/lib.rs
pub trait ControlProfile: Send + Sync + 'static {
    /// Profile name for diagnostics / config matching.
    fn name(&self) -> &str;

    /// Robot model family (Mobile, Attachment, Manipulator, ...).
    fn family(&self) -> ProfileFamily;
}

pub enum ProfileFamily {
    Mobile,         // 이동체 (Kinematics, Localization, Navigation)
    Attachment,     // 액추에이터 (PID, 센서 피드백)
    Manipulator,    // 협동로봇 (관절 기구학)
}
```

구체 type-level 조립은 각 bundle 의 ControlProfile 구현체에서 한다 (예: `MobileProfile<K, L, N, P>` 같은 generic struct).

### 5. Bundle 등록 예시 (개념)

```rust
// bundles/robot-bundle-warehouse-agv/src/lib.rs
use probe_port_control_profile::{ControlProfile, ProfileFamily};

pub struct WarehouseAgvProfile;

impl ControlProfile for WarehouseAgvProfile {
    fn name(&self) -> &str { "warehouse-agv-v1" }
    fn family(&self) -> ProfileFamily { ProfileFamily::Mobile }
}

// 구체 plugin 조립은 Cargo.toml 의 dependencies 와
// 이 register() 함수의 type binding 으로 표현
pub fn register() -> WarehouseAgvProfile {
    WarehouseAgvProfile
}
```

```toml
# bundles/robot-bundle-warehouse-agv/Cargo.toml
[package]
name = "robot-bundle-warehouse-agv"
version = "0.1.0"

[dependencies]
probe-profile = { path = "../../core/probe-profile" }
probe-kinematics-doublesteer = { path = "../../plugins/kinematics/probe-kinematics-doublesteer" }   # MS-009
probe-scanner-r2000          = { path = "../../plugins/devices/scanners/probe-scanner-r2000" }       # MS-010
probe-localization-reflector = { path = "../../plugins/localizations/probe-localization-reflector" }
probe-navigation-hierarchical-mppi = { path = "../../plugins/navigations/probe-navigation-hierarchical-mppi" }
probe-perception-traversal-grid = { path = "../../plugins/perceptions/probe-perception-traversal-grid" }
# ... 등등
```

Robot server 는 이 bundle 을 import 해서 `WarehouseAgvProfile` 를 `ControlRuntime` 에 binding.

### 6. Fleet bundle — 이기종 운영

```toml
# bundles/fleet-bundle-warehouse-default/Cargo.toml
[package]
name = "fleet-bundle-warehouse-default"
version = "0.1.0"

[dependencies]
probe-port-control-profile = { path = "../../core/probe-port-control-profile" }
# Fleet plugin
probe-scheduler-greedy     = { path = "../../orchestration/schedulers/probe-scheduler-greedy" }    # MS-005
probe-traffic-default      = { path = "../../orchestration/traffics/probe-traffic-default" }      # MS-005
probe-mcs-builtin-simple   = { path = "../../builtins/mcs/probe-mcs-builtin-simple" }             # MS-011
probe-wms-builtin-simple   = { path = "../../builtins/wms/probe-wms-builtin-simple" }             # MS-011
# 운영하는 이기종 robot bundle 들
robot-bundle-warehouse-agv         = { path = "../robot-bundle-warehouse-agv" }
robot-bundle-pallet-jack           = { path = "../robot-bundle-pallet-jack" }
robot-bundle-quadruped-inspector   = { path = "../robot-bundle-quadruped-inspector" }
```

Fleet server 의 binary 는 이 bundle 을 import 해서 운영하는 모든 ControlProfile 을 등록한다. Fleet 차원의 plugin (scheduler/traffic/mcs/wms) + 각 robot 모델의 ControlProfile 이 한 빌드에 모인다.

### 7. 명명 패턴

- **Robot bundle**: `robot-bundle-{model}` 또는 `robot-bundle-{model}-{variant}`
  - 예: `robot-bundle-warehouse-agv`, `robot-bundle-pallet-jack-v2`, `robot-bundle-quadruped-inspector`
- **Fleet bundle**: `fleet-bundle-{deployment}`
  - 예: `fleet-bundle-warehouse-default`, `fleet-bundle-port-mixed`, `fleet-bundle-customer-acme`

`{model}`, `{deployment}` 는 자유 형식의 짧은 식별자. SemVer 는 Cargo.toml `version` 에. 폴더 이름에 v1/v2 같은 버전 표기는 하지 않는다 (ADR-013 의 명명 룰과 일관).

### 8. Run Bundle Config (toml override)

bundle 자체는 *컴파일된* plugin set 이고, 런타임 파라미터 override 는 별도 toml config 로 한다:

```toml
# deployments/warehouse-customer-acme.toml
[fleet]
bundle = "fleet-bundle-warehouse-default"

# Override fleet plugin params
[fleet.scheduler]
max_concurrent_tasks = 50

[fleet.mcs]
priority_levels = 5

# Robot 인스턴스 별
[[robot]]
id = "agv-01"
bundle = "robot-bundle-warehouse-agv"
[robot.kinematics]
wheelbase = 0.52

[[robot]]
id = "pallet-01"
bundle = "robot-bundle-pallet-jack"
```

같은 bundle 로 여러 deployment 가능 (config 만 다르게).

---

## 마이그레이션 정책

ADR-014 자체는 룰 + 디렉토리 + ControlProfile trait 만 즉시 정의한다. 첫 bundle 인스턴스는 실제 robot 모델이 등장하는 시점에 자연 신설된다 (Option D 점진).

### Phase 2 즉시 작업

1. ADR-014 작성
2. `core/probe-port-control-profile/` 신설 (ControlProfile trait + ProfileFamily enum + tests)
3. `bundles/` 디렉토리 + README + .gitkeep (빈 청사진)
4. ADR-006 §3 위에 amendment box 추가 (ControlProfile 위치 명시 + ADR-014 참조)
5. ADR registry, project_state, my_state 갱신
6. cargo build/test 검증 (변경 폭 최소 — 새 trait 크레이트 1 개만)
7. Phase 2 commit

### 점진 작업 (TASK 진입 시점)

- **MS-005** 진입 시: 첫 `fleet-bundle-*` 등장 가능 (orchestration plugin 들과 함께)
- **MS-009** 진입 시: 첫 `robot-bundle-*` 등장 가능 (kinematics/* 신설과 함께). 사용자가 시뮬용/실로봇 모델 선택 시점에.
- **MS-010 / MS-011** 후속: 더 많은 device/external plugin 이 추가되면서 bundle 들의 dependency 매트릭스가 풍성해짐.

각 bundle 인스턴스는 ADR-014 의 룰을 그대로 적용하면 된다. 추가 의사결정 불필요.

---

## 이전 ADR 과의 관계

| ADR | 갱신/연결되는 부분 | 유효한 핵심 결정 |
|------|------------|--------------|
| ADR-006 (Robot Port Architecture) | §3 `ControlRuntime<T: ControlProfile>` — ControlProfile 의 구체 위치/구조 가 ADR-014 에 의해 정의됨 | ControlRuntime 패턴, MobileProfile/AttachmentProfile/ManipulatorProfile 분류, RT/tokio 분리 |
| ADR-013 (Port Slot Layout & Directory Convention) | bundle 은 ADR-013 의 plugin 카테고리 위에 조립됨. ControlProfile 자체도 ADR-013 의 슬롯 단위 룰을 따른다 (`core/probe-port-control-profile/`) | 슬롯 단위 룰, C-2 카테고리, 명명 패턴 모두 그대로 |

ADR-006 §3 에는 ADR-014 amendment box 가 추가되어 ControlProfile 의 구체 위치/구조 가 ADR-014 에 정의됨을 명시한다.

---

## 대안 검토

| 대안 | 장점 | 단점 | 판정 |
|------|------|------|------|
| Cargo features 만으로 표현 | cargo 표준, 별도 디렉토리 불필요 | features 비대, runtime 동적 전환 안 됨, ControlProfile 등록 위치 불명확 | **기각** |
| toml config only (코드 X) | 빌드 단위와 운영 단위 분리, 같은 빌드로 여러 deployment | 빌드 시 어떤 plugin 을 포함할지 결정하는 메커니즘 별도 필요, type-level ControlProfile 표현 어려움 | **기각** |
| **bundles/ 디렉토리 + workspace member + 안에 ControlProfile + default config (옵션 4)** | bundle 일급 시민, 발견성 좋음, ControlProfile 등록 위치 자연, Cargo features 와 toml config 을 함께 사용 가능, ROS 2 launch package 패턴과 유사 | 디렉토리 한 단계 추가 (다만 미사용 시 bundles/ 만 빈 폴더) | **채택** |
| ControlProfile 을 `core/probe-runtime/` 안에 | 별도 크레이트 안 만듦 | ADR-013 룰 일관성 깨짐, 외부 이행자가 custom profile framework 만들기 어려움 | **기각** |

---

## 결과

1. Phase 2 즉시: ControlProfile trait 크레이트 신설 + bundles/ 빈 디렉토리 + ADR-006 §3 amend
2. 첫 bundle 인스턴스는 MS-005 (fleet-bundle) 또는 MS-009 (robot-bundle) 진입 시 자연 신설
3. ADR-013 의 슬롯 단위 룰과 ADR-014 의 bundle 단위 룰이 함께 plugin 생태계의 두 축을 이룬다 — slot (개별 trait 구현체) + bundle (조립 단위)
4. 이기종 fleet 운영은 fleet-bundle 의 cargo dependencies 에 여러 robot-bundle 을 추가하는 것으로 자연스럽게 표현된다
