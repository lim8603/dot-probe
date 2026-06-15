# Architecture Decision Record (ADR)

---

## ADR ID
`ADR-016`

## 제목
Probe Variant Hexagonal Architecture — 시스템 최상위 분류(hexagon) + 계약/구현/커널 3분리 + YAGNI 크레이트 승격

## 상태
Accepted — 얇은 수직 슬라이스(robot hexagon) 컴파일 검증 완료 (2026-06-15 #061). ADR-004/006 hard reset 완료 (위치 정본 일원화), ADR-013 Superseded. ADR-001: trait `RobotAdapter` → `FleetInterfacePort`, 크레이트 `probe-adapter` → `ports/probe-fleet-interface` (DD-002, 2026-06-15).

> **검증 기록 (2026-06-15 #061)**: `servers/robot`(probe-robot-server) 가 `ports/probe-localization` 계약을 통해 `plugins/strategies/localizations/probe-localization-reflector` 를 `Box<dyn LocalizationPort>` 로 물려 빌드 + 1 tick 구동 성공. `cargo build -p probe-robot-server` Finished / `cargo run` exit 0 / 영향 크레이트(probe-localization·reflector·probe-runtime·probe-robot-server) `cargo test` 0 failed → R1~R4 컴파일러 증명. **전체 워크스페이스 테스트(1432)는 `protoc` 미설치(probe-proto build.rs)로 미실행 — 본 결정과 무관한 환경 의존성, 별도 해소 예정.**

## 날짜
2026-06-15

---

## ADR 필요성 판단

- [x] 제약: 전 디렉토리/크레이트/명명 구조를 장기적으로 규정 — 이후 모든 hexagon·port·plugin 추가가 이 룰을 따른다.
- [x] 확장성: 외부 이행자(vendor / 알고리즘 개발자 / 시설 엔지니어)의 확장 경험을 직접 결정.
- [x] 운영 영향: ADR-001/004/006/013 의 hard reset 과 코드 정합화(mv/rename) 를 촉발.
- [x] 두 축 이상이 얽혀 있어 ADR 로 남길 가치가 있다.

---

## Context (맥락)

세션 #060 에서 두 본질 발견(① Hexagonal 정통/변종 의식화 누락, ② Probe = 비대칭 다(多)-hexagon 시스템)으로 긴급 스프린트가 전면 취소되고 TASK-128 (Architecture Refactoring, long-running) 이 신설되었다. 세션 #061 진단으로 churn 의 원인이 **틀린 결정이 아니라 잘못된 시공 순서·잘못된 층의 고정**임이 드러났다:

1. **Middle-out 시공** — `core/`(계약)는 23 크레이트로 빽빽하나 `servers/`(hexagon, 구조의 주인공)는 비어 있고 `plugins/` 슬롯 대부분이 빈 `README.md`. 구조를 검증하는 **돌아가는 end-to-end 슬라이스가 없어** "이게 맞는 모양인가"가 반복 재점화.
2. **층 안정성 역전** — 최상위 구조(고정해야 함)는 액체로 재논쟁, 개별 Port(유연해야 함)는 ADR+amendment 로 콘크리트화. probe-device 분리(4/18)→유지(4/25) 7일 번복 두 박스 잔존이 흉터.
3. **"박스 개수" 드리프트** — #060 의 "5 hexagon" 조차 개념설계서 §6.1 의 **7 컴포넌트**(Solution 관리 서버 + Client 누락)의 단순화 과잉. 정답 일부는 이미 §7 트리에 존재.
4. **4단 동치 과명세** — `1 Port = 1 슬롯 = 1 core 크레이트 = 1 구현체 폴더` 가 첫 적용(probe-device 12 port)에서 즉시 예외 요구 → YAGNI 충돌 + 크레이트 난립.

본 ADR 은 PROP-001 (Master 승인 2026-06-15, D1~D6 권고대로 승인) 을 근거로 한다.

## Decision Drivers (결정 요인)

- **트리가 아키텍처를 가르쳐야 한다** — 신규 개발자/외부 이행자가 폴더 트리만 보고 시스템 구조를 이해. (SDx, 오픈소스 생태계 확장 — ADR-013 framing 계승)
- **종이가 아니라 컴파일러로 룰북을 검증** — middle-out 으로 인한 검증 부재 해소.
- **메타 부채 청산** — amendment trail 누적 방지.
- **YAGNI** — 존재할 필요 없는 크레이트를 강제하지 않는다.

## Options Considered (검토한 옵션)

### Option A: 정통 Hexagonal (Cockburn, driving/driven 이분법)
- 장점: 표준, 널리 이해됨.
- 단점: Probe 의 양방향 메시지 도메인(host ↔ fleet ↔ robot)에 부적합. 다(多)-hexagon 비대칭을 표현 못함. (#060 발견 1)

### Option B: 항목별 연역 룰북 (기존 TASK-128 방식)
- 장점: 철저함.
- 단점: paper-only — 검증 수단 없음. N개 항목 연역 결정이 또 다른 amendment trail 의 씨앗. churn 재발.

### Option C: 최소 룰북 + 아키텍처를 가르치는 트리 + 얇은 슬라이스 검증 (채택)
- 장점: 룰을 4개로 압축. 트리가 자기설명적. 슬라이스가 룰을 컴파일러로 증명. 하위는 액체로 유지(YAGNI).
- 단점: 슬라이스 구현 선투자 필요. 최소 룰북이 후속 케이스에서 보강될 여지(단, R0 로 hard reset 처리).

## Decision (결정)

**Option C 채택.** Probe 는 정통 Hexagonal 의 *변종*임을 명시하고, 아래 최소 룰북(R0~R4) + 목표 트리 + D1~D6 결정값을 채택한다.

### 룰북 (R0~R4)

| 규칙 | 내용 |
|------|------|
| **R0 (메타)** | 최상위 구조는 한 번 정하고 붙든다. 결정 변경 시 amendment 누적이 아니라 **hard reset**(원래 그랬던 것처럼 재작성). decision_authority_matrix Rule 1 과 일치 — 재확인. |
| **R1** | **트리 최상위 = 시스템(hexagon).** `servers/` 가 주인공. 시스템의 **비대칭(도메인 / 관리 / 운영 / 외부시뮬)을 트리에 그대로 노출**. 대칭 강요 금지. |
| **R2** | **계약·구현·커널 3분리.** `ports/`(Port trait 계약) ≠ `plugins/`(구현) ≠ `core/`(공유 커널). |
| **R3** | **plugins 는 "종류"로 1차 분류**: `strategies/`(정책 교체) · `adapters/`(외부 기술 어댑트) · `devices/`(하드웨어). ADR-013 의 책임 카테고리축은 각 종류 *내부*의 2차 분류로 계승. |
| **R4** | **크레이트는 필요할 때만 승격(YAGNI).** 기본은 `1 Port = 1 모듈`. 별도 크레이트는 실제 이유(무거운 의존성 격리 / 독립 버전 / 외부 퍼블리시)가 생길 때만. → 4단 동치 약화. **probe-device 는 예외가 아니라 기본값.** |

### D1~D6 결정값 (PROP-001, 권고대로 승인)

| ID | 결정 |
|----|------|
| **D1** | hexagon = **6** (`servers/` 에 solution 포함) + client 별도. (개념설계서 §6.1 근거) |
| **D2** | `ports/` 를 `core/` 에서 **물리 분리**. `probe-robot`/`probe-runtime`(도메인 모델+제어 골격) 위치는 슬라이스에서 확정(잠정: `servers/robot/` 또는 robot 도메인 코어). |
| **D3** | plugins 종류 분류(strategies/adapters/devices) **채택**. |
| **D4** | 4단 동치 약화(R4) **채택**. |
| **D5** | 검증 방식을 **"얇은 슬라이스 먼저"** 로 전환. |
| **D6** | 첫 슬라이스 대상 hexagon = **robot**. |

### 목표 디렉토리 트리 (룰북 정합 목표 — 정합화는 슬라이스 후)

```
probe/
├─ servers/                 R1: hexagon (비대칭 노출)
│   ├─ robot/               도메인 (주행)
│   ├─ simulation/          도메인 (robot 코드 공유)
│   ├─ fleet/               도메인 (관제)
│   ├─ solution/            관리 (기준정보/OTA/사용자)
│   ├─ agent/               운영 (장치 SW 관리)
│   └─ order-sim/           외부시뮬 (MES/MCS 대역)
├─ ports/                   R2: 계약(Port trait)만
│   ├─ probe-localization/  probe-navigation/  probe-perception/
│   ├─ probe-device/        (12 slot = 12 모듈, R4 단일 크레이트 기본값)
│   └─ probe-fleet-interface/  probe-host-interface/  ...
├─ core/                    R2: 공유 커널만
│   └─ probe-world/  probe-event/  probe-clock/  probe-math/  probe-filter/
├─ plugins/                 R3: 종류로 1차 분류
│   ├─ strategies/          localizations/  navigations/  perceptions/  kinematics/
│   ├─ adapters/            vda5050/  ...
│   └─ devices/             bms/  scanners/  imus/  ...
├─ client/                  솔루션 통합 클라이언트 (TS + React + WASM)
└─ proto/   docs/           (worlds/  tools/ — 개념설계서 §7, 후속)
```

#### R3 카테고리 → 종류(kind) 매핑 (2026-06-15 확정)

ADR-013 의 책임 카테고리들을 R3 의 3 종류(kind) 안으로 배치한다 (plugins/ 최상위 = 정확히 3 디렉토리):

| kind | 포함 카테고리 (2차 분류) | 근거 |
|------|------------------------|------|
| **strategies/** | localizations, navigations, perceptions, kinematics, orchestration(schedulers/routers/traffics) | 정책/알고리즘 — 한 시점 한 구현체로 교체되는 swappable 로직 |
| **adapters/** | (vda5050, sim), interfaces(fleet/host/hmi), services(opcua/mqtt/rest), streams(video/cctv), facilities(door/elevator/charger), builtins(mcs/wms) | 외부 기술·프로토콜·시스템과의 경계 어댑트 |
| **devices/** | bms, scanners, imus, visions, iomaps, joysticks, mcus, attachments(conveyors/lifts/manipulators) | 하드웨어 드라이버 |

> **판단 유보(Master 검토 가능)**: `facilities` / `builtins` 는 "외부 시스템 연동"으로 보아 adapters/ 에 두었으나, builtins(간이 MCS/WMS)는 향후 `servers/order-sim` 과의 관계에 따라 재분류 여지 있음. `orchestration`(Fleet 스케줄링)을 strategies/ 로 둔 것도 robot 알고리즘과 동거 — 필요 시 분리 가능.

### 검증 (Part C — 얇은 수직 슬라이스)

룰북 항목을 더 결정하기 *전에*, robot hexagon 하나를 목표 트리 위에 세운다: `servers/robot/` 최소 `main` + 1 Port 소비 + 기존 구현 1종을 `ports/`+`plugins/` 위치에서 물려 **컴파일 + 1 tick 구동**. `core → ports → plugins → servers` 배선이 목표 레이아웃에서 성립하면 R1~R4 가 가설에서 사실로 승격 → 본 ADR 을 Accepted 로 전환.

## Consequences (결과)

### 긍정적
- 트리가 자기설명적 — 신규/외부 개발자 onboarding 비용 감소.
- 룰이 4개로 압축 — 후속 결정의 인지 부하 감소.
- YAGNI 정합 — 크레이트 난립 중단, probe-device 가 예외에서 기본값으로.
- 슬라이스 검증으로 "맞는 모양인가" 재점화 종료.

### 부정적 / Trade-off
- 슬라이스 구현 + 후속 전면 정합화(mv/rename)의 선투자.
- `ports/` 분리로 import 경로 일괄 변경(`probe_device::` 등 경로 유지 가능성은 슬라이스에서 확인).
- 최소 룰북이 후속 케이스에서 보강될 수 있음 — 단 R0(hard reset)로 처리하여 amendment trail 재발 방지.

## 관련 문서
| 항목 | 참조 |
|------|------|
| 관련 Intent | `INT-001` ~ `INT-008` (아키텍처 토대) |
| 관련 Milestone | 전 Milestone (특히 MS-005 / MS-010 / MS-011 직접) |
| 관련 ADR | `ADR-013` (Superseded by 본 ADR), `ADR-004` / `ADR-006` (hard reset 완료 — 위치 정본 본 ADR 로 일원화), `ADR-001` (FleetInterfacePort rename), `ADR-017` (Simulation Architecture — D2 Robot↔Simulator 관련), `ADR-014` / `ADR-015` (영향 평가 대상) |
| 근거 Proposal | `members/lim8603/proposals/PROP-001_minimal_rulebook_target_tree.md` (Approved 2026-06-15) |
| 관련 Task | `TASK-128` (Architecture Refactoring) |
