# TASK-128 — Architecture Refactoring (Probe Variant Hexagonal 룰북 정합화)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-128 |
| 관련 Milestone | 전 Milestone (특히 MS-005 / MS-010 / MS-011 직접 영향, MS-003 간접) |
| 관련 Intent | 전 Intent (아키텍처 토대) |
| 담당 | Master(lim8603) + Forge + Sage (룰북 결정은 Master 단독) |
| 상태 | **Done (2026-06-15 #062, Human Review Pass)** — 룰북 확립 + 슬라이스 검증 + ADR reset + 구조 정합 + 보류 milestone 정합화. 잔여 이주는 per-MS |
| 의존 | 없음 (백지 재고) |
| 시작 시점 | 2026-04-25 #060 |
| 종결 조건 | (a) Probe Variant Hexagonal 룰북 ADR 확정 (b) 룰북 기반 ADR-001/004/006/013 hard reset (c) 코드/디렉토리/명명 룰북 정합 |
| 참조 세션 | **#060 (착수, 본질 발견)** |

---

## 배경 — 왜 본 TASK 가 신설되었나

**세션 #060 진행 중 두 가지 본질 발견**:

### 발견 1 — Hexagonal 정통/변종 의식화 누락

`probe-adapter*` → `probe-interface*` 리네임 (긴급 스프린트 TASK-127 §B Phase B2) 진입 직전에 다음 사실들이 한꺼번에 드러남:

1. **AI(이전 세션들) 와 Human 이 "Adapter / Interface / Port" 단어의 사전적 정의를 다르게 사용**해 왔음. 같은 단어로 다른 그림을 그리고 있었음 → ADR/코드/디렉토리에 두 모델이 섞여 stale precedent 누적.
2. **Hexagonal 정통 (Cockburn 2005, driving/driven 이분법) 은 Probe 의 양방향 메시지 도메인 (host ↔ fleet ↔ robot) 에 정합하지 않음**. Probe 는 양방향 Actor Port 변종을 사용해야 하지만 그게 *변종*임을 의식적으로 명시한 적 없음.
3. **Strategy Pattern (정책 교체 plugin — localization/navigation/perception 등) 과 Adapter Pattern (외부 기술 어댑트) 이 본질적으로 다른 패턴인데** plugins 분류축에 섞여 있었음.
4. **정통이 안 맞는다면 자체 규칙을 명문화해야 미래에 같은 충돌 재발 안 됨** (Human 통찰, #060).

### 발견 2 — 5 Hexagon 시스템 (직전 세션들이 2 hexagon 으로 단순화 과잉)

`.cowork/06_evolution/imported_context/probe_concept_design.md` §6 (line 322-330) + §7 (line 481-488) 재확인 결과, Probe 는 사실 **5 hexagon 시스템**:

| Hexagon | 정식 이름 (concept design) | servers/ 디렉토리 | 성격 |
|---------|---------------------------|-------------------|------|
| Fleet | 관제 서버 (Fleet Management Server) | `servers/fleet/` | 도메인 hexagon |
| Robot | 주행 서버 (Robot Control Server) | `servers/robot/` | 도메인 hexagon |
| Simulator | 주행 시뮬레이션 서버 (Robot Simulation Server, **주행 서버와 동일 Rust 코드 공유**) | `servers/simulation/` | 도메인 hexagon (Robot 코드 공유) |
| Host | 상위 시뮬레이션 서버 (Order Simulation Server, MES/MCS 시뮬) | `servers/order-sim/` | 외부 시뮬 hexagon |
| Agent | SW 에이전트 (Software Agent, OTA/장치 SW 관리) | `servers/agent/` | 운영 hexagon (도메인 그래프 외) |

5 hexagon 의 성격이 **균일하지 않음** (도메인 3 + 외부시뮬 1 + 운영 1) → 분류축 자체가 비대칭 인정해야 함.

### 메타 발견

- 직전까지 진행한 긴급 스프린트 TASK-127 §A–D 의 전제 (단순 명명 정정 + ADR amendment trail hard reset) 가 본 발견들로 **기반 부족** 상태.
- 아키텍처 룰북이 미정인 상태에서 코드 mv/rename 을 강행하면 새 stale precedent 만 만들 위험 (`feedback_yagni_deferred_decisions.md` 가 정확히 막으려는 함정).
- → **긴급 스프린트 전면 취소 + 본 TASK 신설**.

---

## 목적

**Probe 의 아키텍처 룰북 (Probe Variant Hexagonal Architecture) 을 백지에서 의식적으로 결정하고, 그에 맞춰 기존 코드/문서/디렉토리를 정합화한다.**

세부:
1. Hexagonal 정통/변종을 의식적으로 분리하고, Probe 가 채택하는 변종을 명시
2. 5 hexagon 모델의 비대칭 (도메인/외부시뮬/운영) 을 분류축에 반영
3. Adapter Pattern vs Strategy Pattern 을 분류축에서 명확히 분리
4. 4단 동치 (1 Port trait = 1 슬롯 = 1 core 크레이트 = 1 구현체 폴더, ADR-013 §52) 의 적용 범위 + 예외 (probe-device 12 port 통합) 를 룰북에 명시
5. 도메인 코어 vs Ports 의 디렉토리 구조 결정
6. 명명 규칙 (`probe-port-{name}` core / `probe-{경계면}-adapter-{프로토콜}` plugin) 을 룰북 명시 + 예외 0
7. 위 룰북 → 새 ADR (가칭 "Probe Variant Hexagonal Architecture") 으로 박음
8. 룰북 기반 ADR-001/004/006/013 hard reset (Amendment trail 누적 X — 본질 재작성)
9. 룰북 기반 기존 코드/디렉토리/명명 일괄 정렬

---

## 본 TASK 가 *하지 않는* 것 (범위 명확화)

- **본 TASK 진행 중 다른 TASK 신규 진행 금지** — 모든 Planned TASK (TASK-014 / TASK-086 / MS-005~MS-013 의 미시작 TASK) 는 룰북 확정까지 보류
- **기존 코드 재작성 금지** (룰북 미정 상태) — 기존 산출물은 보존, 룰북 확정 후 일괄 재정렬
- **ADR 새 amendment 추가 금지** — 룰북 ADR + ADR-001/004/006/013 hard reset 외 ADR 변경 보류

---

## 보류 영향 받는 것들

| 항목 | 영향 | 처리 |
|------|------|------|
| 긴급 스프린트 TASK-127 §A | Done 유지 | 산출물 (`deferred_decisions_inventory.md`(#327 삭제 · git 이력)) 보존 — 룰북 확정 시 재참고 |
| 긴급 스프린트 TASK-127 §B | **Cancelled** | B0/B1/B4 부분 산출물 (decision_authority_matrix Rule 1+2, TASK-081 §D stale 정리, slot_common 메모리 갱신) 보존 — 룰북 결정 시 재흡수 |
| 긴급 스프린트 TASK-127 §C, 127D | **Cancelled** | TASK-127 §C 의 device 크레이트 결정은 룰북 확정 후 본 TASK 산하로 재정의. TASK-127 §D (DeviceFactory) 도 동일 |
| MS-005 (Fleet Server) | 진행 보류 | 룰북 확정 후 Actor Port 정의에 맞춰 재계획 |
| MS-010 Phase 2~3 (Device & Attachment Framework) | 진행 보류 | Layer 2 supertrait 패턴 (TASK-082 후속) + DeviceFactory (TASK-086) 모두 룰북 영향 |
| MS-011 (External Integration Framework) | 진행 보류 | adapter→interface 리네임이 룰북의 직접 산물 |
| MS-003 (External Database) | 부분 보류 | TASK-014 (PostgreSQL 마이그레이션) 자체는 룰북 무영향 가능성 — 룰북 확정 시 재평가 |
| 진행 중이던 TASK-082 후속 (Layer 2 supertrait) | 보류 | TASK-082 Phase B~D 까지의 Done 산출물은 보존 |

기존 작업 산출물 (probe-adapter, probe-runtime, probe-robot, probe-device 12 port, ADR-012 Layer 1 5종, MS-004 Phase 5 종결, TASK-123 시리즈 종결 등) 은 **모두 보존**. 룰북 확정 후 명명/위치만 정합화될 가능성.

---

## 산출물 (룰북 확정 시)

1. **새 ADR** — "Probe Variant Hexagonal Architecture" (가칭) — 정통/변종 분리, 5 hexagon 모델, 분류축, 명명 규칙, 4단 동치 적용 범위, 예외 정책 등 명문화
2. **ADR-001 hard reset** — RobotAdapter trait 의 새 명명/위치
3. **ADR-004 hard reset** — Hexagonal Architecture 의 Probe 변종 명시
4. **ADR-006 hard reset** — Robot Port Architecture 의 새 분류축 적용
5. **ADR-013 hard reset** — Plugin Architecture 의 새 디렉토리 구조 + 4단 동치 + 예외 명시
6. **코드/디렉토리 재정렬 commit(s)** — 룰북 정합 mv/rename
7. **기존 ADR 들의 amendment trail 정리** — Decision authority Rule 1 (ADR Hard Reset 원칙, TASK-127 §B B0 산출) 적용

---

## 실행 옵션 (룰북 확정 후 코드 정합화 방식)

룰북이 확정되면 기존 코드/디렉토리를 새 룰북에 정합시키는 방식을 선택해야 함. 옵션:

| 옵션 | 명칭 | 의미 | 코드/cowork/git 처리 |
|------|------|------|--------------------|
| **E1** | **In-place Big Bang** | 한 번에 일괄 mv/rename | 코드 mv + ADR amend + git history 보존 |
| **E2** | **Strangler Fig** (Martin Fowler) | 기존 옆에 신 디렉토리 신설, 점진 이사, 기존 비어가면 삭제 | 신 crate 들이 workspace 에 공존, dependents 점진 갱신, history 보존 |
| **E3** | **Branch by Abstraction** (Jez Humble) | abstraction layer 추가 후 내부 교체 | 디렉토리 구조 유지, 명명만 점진 변경 |
| **E4** | **Hard Reset (코드만 보존)** | git log / 세션 / ADR 모두 폐기, 코드만 새 cowork 위에 정착 | `legacy/` 격리 또는 신 repo, 코드 cherry-pick, cowork/ADR 0부터 재구성 |
| **E5** | **Strangler Fig + cowork Hard Reset** (E2 + E4) | 코드는 점진 이사 + cowork/ADR 만 새로 시작 | 코드 history 보존 + 메타 부채 청산 |

**옵션 결정 시점**: 룰북 ADR 확정 후. 룰북이 정의하는 새 구조의 영향 범위를 본 다음에 옵션 선택.

**Human 이 본 시점에 검토 중인 옵션** (#060): E2 (Strangler Fig) + E4 (Hard Reset) 또는 그 변형. 결정은 룰북 항목 결정 진행하면서 자연스럽게 가닥 잡힐 예정.

---

## 진행 방식

**세션 단위 결정 누적**. 세션마다 룰북의 일부 항목 결정 → 다음 세션이 그 결정 위에 다음 항목 결정. 모든 룰북 항목 결정될 때까지 본 TASK 는 In Progress.

**Human 단독 결정 영역**:
- 분류축 (정통 driving/driven 이분법 / Actor+Driven+Strategy 3분류 / 그 외)
- 5 hexagon 의 디렉토리 구조 (단일 core/ vs core/{hexagon}/ 분리)
- Robot ↔ Simulator 코드 공유 처리 (S1/S2/S3)
- Agent / Host 의 분류축 위치
- 4단 동치 예외 정책 (probe-device 12 port 처리)

**AI 의 역할**: 정통 hexagonal 안내 / 변종 옵션 제시 / 정합/위배 사례 짚기 / Human 결정 후 코드/문서 정합화 실행. **AI 가 끌려가지 않고 정통/변종 의식적으로 매번 짚을 것** (#060 핵심 학습).

---

## 검증 기준

- [x] 룰북 ADR 확정 (ADR-016 Probe Variant Hexagonal Architecture, Accepted)
- [x] ADR-001/004/006/013 hard reset 완료 (ADR-013 Superseded, 004/006 amendment 청산, 001 직교 무변경)
- [x] 룰북 + **이주 완료분** 코드/디렉토리/명명 100% 정합 (ports/ 6종, plugins/strategies 3종, servers/robot, FleetInterfacePort — RobotAdapter/probe-adapter 잔존 0). 나머지 22 크레이트는 E2 Strangler Fig per-MS 잔여 — 본 TASK 범위 외 (L216 종결 조건 재정의)
- [x] ports/ 6 Port trait crate 정합 + R4 YAGNI 예외(probe-device 단일 크레이트) 명시
- [x] 보류 milestone(MS-005/010/011/003) 룰북 영향 평가 + #062 문서 정합화 수정 반영
- [x] Human Review Pass (2026-06-15 #062)

---

## 진행 로그

### 세션 #061 (2026-06-15) — 진행 방식 전환 + ADR-016 신설

기존 "룰북 항목 하나씩 연역 결정" 방식이 또 다른 amendment trail 의 씨앗이 된다는 진단(#061)으로 **방식을 전환**. AI(4.8) 진단 4건(middle-out 시공 / 층 안정성 역전 / 박스 개수 드리프트 / 4단 동치 과명세) → **PROP-001** (최소 룰북 + 목표 트리 + 얇은 슬라이스 검증) 작성 → Master "권고대로 다 승인" (D1~D6 전량).

산출물:
- **PROP-001** Approved (`members/lim8603/proposals/PROP-001_minimal_rulebook_target_tree.md`)
- **ADR-016** Proposed 신설 — 룰북 R0~R4 + 목표 트리 + D1~D6 결정값. **얇은 슬라이스 검증 후 Accepted** 전환.

결정값 요약: D1=6 hexagon(solution 포함)+client / D2=ports/ 물리 분리 / D3=plugins strategies·adapters·devices 분류 / D4=4단 동치 약화 / D5=슬라이스 먼저 / D6=robot 첫 슬라이스.

### 세션 #061 (이어서) — 슬라이스 코드 완료 / 빌드 검증 BLOCKED

robot hexagon LocalizationPort 수직 슬라이스 코드 전량 적용 (git mv 히스토리 보존):
- `core/probe-localization` → `ports/probe-localization` (R2)
- `plugins/localizations/probe-localization-reflector` → `plugins/strategies/localizations/probe-localization-reflector` (R3)
- `servers/robot/` 신규 (`probe-robot-server`, R1) — 1 tick 구동 main
- 루트 Cargo.toml members + probe-runtime path dep 갱신

**검증 완료 (2026-06-15 #061)**: 신규 PC Rust 툴체인 설치(winget Rustlang.Rustup, stable-msvc) 후 — `cargo build -p probe-robot-server` Finished + `cargo run` exit 0 (1 tick) + 영향 4 크레이트 `cargo test` 0 failed. **R1~R4 컴파일러 증명 → ADR-016 Accepted 승격.** E2(Strangler Fig) 첫 씨앗 — 나머지 22 크레이트 기존 위치 유지, 회귀 0. ⚠️ 전체 워크스페이스(1432)는 `protoc` 미설치로 미실행 (무관 환경 의존성).

### 세션 #061 (이어서) — 환경 셋업 + Strategy 3종 이주

- protoc 설치(`winget Google.Protobuf`, libprotoc 35.0) → 전체 워크스페이스 빌드/테스트 복구. **1432 tests 전부 통과 (0 failed)**.
- 슬라이스 + #060 문서 commit `4e2397c`.
- **Strategy 카테고리 이주 완료** (E2 2차 증분): `core/probe-navigation`·`core/probe-perception` → `ports/`, `plugins/{navigations,perceptions}/*` → `plugins/strategies/{navigations,perceptions}/`. path dep 갱신. 전체 워크스페이스 0 failed 재확인. → **`ports/{localization,navigation,perception}` + `plugins/strategies/{localizations,navigations,perceptions}` 정렬 완료.**

## E2 이주 진행 현황

| 대상 | 상태 |
|------|------|
| ports/: localization, navigation, perception (Strategy 포트) | ✅ 완료 |
| ports/: probe-device, probe-adapter, probe-profile | ✅ 완료 (#061, 1432 tests 0 failed) |
| plugins/strategies/: localizations, navigations, perceptions | ✅ 완료 |
| servers/robot (hexagon 슬라이스) | ✅ 완료 |
| core/ 잔류: world·event·clock·math·filter·alarm·robot·runtime·system·tests (커널+도메인) | ✅ 정리됨 (D2: robot/runtime/system 은 도메인 코어로 core/ 유지) |
| plugins/ 나머지: adapters/(위치 OK), devices/·attachments/·interfaces/·streams/·orchestration/·facilities/·services/·builtins/ — R3 종류 재배치 | ⏳ (대부분 빈 scaffold) |
| servers/: fleet, simulation, solution, agent, order-sim (나머지 5 hexagon) | ⏳ (해당 코드 미존재 — MS 진입 시) |

> **ports/ 6종 이주 완료** (#061). 모든 Port trait 계약이 `ports/`에 정렬, `core/`는 공유 커널+robot 도메인만 잔류. blast radius 큰 device/adapter 도 1432 tests 0 failed 로 검증.

### 세션 #061 (이어서) — ADR hard reset (R0)

- **ADR-013** → **Superseded by ADR-016** (디렉토리 룰북 대체, amendment trail 3건 제거 — device 분리↔유지 번복 포함).
- **ADR-004** → §4 구 디렉토리 트리 + amendment box 제거, 디렉토리 정본 = ADR-016. Hexagonal/DDD/ES 핵심 결정 유지.
- **ADR-006** → amendment 5건 제거. trait/크레이트 위치 정본 = ADR-016, ControlProfile 조립 = ADR-014. **TASK-082 device runtime 설계는 §2 본문으로 흡수** (amendment 프레이밍만 제거, 내용 보존).
- **ADR-001** → 구조와 직교(amend 이력 0) → **변경 없음**. probe-adapter 최종 명명(adapter↔interface)은 미결 룰북 항목.
- adr_registry + ADR-016 status/관련ADR 동기화. 순수 문서 변경(코드 0).

### 세션 #061 (이어서) — plugins R3 재그룹 + probe-adapter rename (DD-002)

- **plugins/ 최상위 = 정확히 3종**(strategies/adapters/devices): kinematics·orchestration → strategies/, interfaces·services·streams·facilities·builtins → adapters/, attachments → devices/. 카테고리→종류 매핑 ADR-016 R3 에 명시. (빈 scaffold, Cargo.toml 이동 0)
- **DD-002 Resolved**: Master 결정(crate+trait 모두 rename) — `probe-adapter` → `ports/probe-fleet-interface`, trait `RobotAdapter` → `FleetInterfacePort`. .rs/Cargo.toml 전 참조 갱신, ADR-001/registry/ADR-016 동기화. **1432 tests 통과**. (재부팅으로 중단됐다가 #061 재개분에서 Cargo.toml 잔여 처리 후 완료)

## 보류 Milestone 룰북 영향 재평가 (#061)

**핵심 결론: 보류 사유(룰북 미정)가 ADR-016 확정으로 해소됨 → 보류 milestone 전부 UNBLOCK. 구조적 재설계(replan) 필요 없음 — 위치/명명만 ADR-016 정합하면 진행 가능.**

| Milestone | ADR-016 영향 | 재계획 필요? |
|-----------|-------------|-------------|
| **MS-005 (Fleet Server)** | Fleet = hexagon(`servers/fleet/`). Plugin Port(scheduler/router/traffic) → `ports/`, 구현 → `plugins/strategies/orchestration/`. `FleetInterfacePort` 이미 존재(rename 완료). | ❌ 불필요 — TASK-045 가 trait 을 `ports/`, 구현을 `plugins/strategies/orchestration/` 에 두도록 위치만 정합. ADR-015 내부 아키텍처는 유효 |
| **MS-010 Phase 2~3 (Device/Attachment)** | R4 로 4단 동치 약화 → `probe-device` 단일 크레이트가 예외가 아닌 기본. Attachment Port(TASK-084)는 `ports/`(모듈 or 별도), 구현 → `plugins/devices/attachments/`. DeviceFactory(TASK-086) 설정 조립은 ADR-016 정합 | ❌ 불필요 — 위치 정합만. 구 "MS-010 시점 probe-device 해체" 계획은 ADR-013 supersede 로 소멸 |
| **MS-011 (External Integration)** | **가장 직접 수혜** — adapter↔interface 명명(DD-002) 해소. `FleetInterfacePort` 존재. HostInterface/HmiRemote/HmiPanel Port → `ports/`, 구현 → `plugins/adapters/interfaces/`. service/stream/facility → `plugins/adapters/` | ❌ 불필요 — 명명 확정으로 오히려 진입 장벽 제거 |
| **MS-003 (External DB, TASK-014)** | 룰북 무영향 (DB 스키마) | ❌ 불필요 — 언제든 진행 가능 |

→ **Yellow 보류 해제.** TASK-128 종결 조건 3개 ((a) 룰북 ADR (b) ADR hard reset (c) 코드/디렉토리/명명 정합) 충족. 잔여는 per-MS 진입 시 자연 적용 + 선택적 impl 크레이트 rename.

## 다음 단계

1. **TASK-128 → Review/Done 전환 가능** (Human Review Pass 후). 룰북 확립 + 슬라이스 검증 + ADR reset + 구조 정합 완료.
2. (follow-up, 선택) impl 크레이트 정리: `probe-adapter-vda5050` → `probe-fleet-interface-vda5050` (규약 정합). `probe-adapter-sim` 은 **ADR-017 에서 테스트 stub 으로 재분류 결정** → TASK-130 (de-sim, retire 아님).
3. 보류 해제된 milestone 중 우선순위 선택 (MS-003 TASK-014 / MS-005 / MS-010 Phase 2~3 / MS-011).

---

## 세션 #062 (2026-06-15) — 보류 milestone 정합화 + Review Pass → Done

**보류 MS/TASK 문서를 ADR-016/017 룰북에 대조(5문서 병렬 감사) → 정합화 수정**:

- **MS-010**: 핵심원칙/§3.2 크레이트 구조를 R4(`ports/probe-device` 단일 크레이트) + R3(`plugins/devices/<category>/`)로, ADR-013→ADR-016 인용 이관, probe-device-virtual ADR-017 연계, 관련 ADR 보강.
- **MS-011**: "별도 크레이트"→`ports/` 모듈 + `plugins/adapters/`, `probe-adapter*`/`RobotAdapter`→`probe-fleet-interface`/`FleetInterfacePort`, `builtins/`→`plugins/adapters/builtins/`, Phase preamble ADR-016 보강.
- **MS-005**: `core/`→`ports/` Trait, orchestration→`plugins/strategies/orchestration/`, Fleet sim-agnostic 명시.
- **MS-003**: ADR-017 Solution=`SimulatorControlPort` driver 책임 본문 + 연계노트 신설 (GAP 해소).
- **task_registry / milestone_registry**: TASK-080/081 umbrella naming, TASK-081 §D ADR-016 인용, Done행 현재-진실 주석, MS-005/010/011/003 unblock 노트.

**Review (Sage) — 실측 검증**: `ports/` 6종 · `RobotAdapter`/`probe-adapter` 잔존 0 · ADR-013 Superseded(L5) · git 9커밋 일관 · 워크스페이스 Cargo.toml R1/R2/R3 정합. 검증 기준 **6/6 충족** (#3은 "이주 완료분 정합 + per-MS 잔여"로 재해석). Findings: **F1** (Cargo.toml:23 주석 `plugins/interfaces/`→`plugins/adapters/interfaces/` 정정 — 반영), **F2** (기준 #3 범위 명료화), **F3** (정합화는 docs-only, 코드 0).

**→ Human Review Pass (2026-06-15 #062) → TASK-128 Done.** 종결 조건 (a)(b)(c) 전부 충족. 잔여 22 크레이트 이주는 E2 Strangler Fig per-MS 진입 시 자연 적용.
