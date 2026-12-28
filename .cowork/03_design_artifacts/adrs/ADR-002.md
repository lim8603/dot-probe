# ADR-002: Capability 동적 Set 모델 — HashSet + Well-Known 상수

> 아키텍처 의사결정 기록 — 왜 이 결정을 했는가를 미래의 우리에게 남기는 문서

---

## ADR ID
`ADR-002`

## 제목
Capability 모델을 고정 bool 필드 struct에서 동적 `HashSet<CapabilityId>` + Well-Known 상수 패턴으로 변경

## 상태
`Accepted`

## 날짜
2026-03-30

---

## ADR 필요성 판단

- [x] 제약: 이 결정이 이후 선택 가능 범위를 장기적으로 좁히는가?
  — Capability 모델은 Task 할당(INT-004), Adapter 등록(INT-003), 기준정보 관리(INT-001) 전반에 걸쳐 사용되는 핵심 도메인 타입이다.
- [x] 확장성: 이후 기능 확장, 성능 확장, 구조 분리에 장기 영향을 주는가?
  — 새 로봇 유형(Humanoid, Quadruped) 추가, Device Provider 커스텀 Capability 등록 방식을 규정한다.
- [x] 운영 영향: 배포, 장애 대응, 관측성, 롤백, 운영 절차를 바꾸는가?
  — DB 스키마(PostgreSQL JSONB)와 기준정보 API 형태에 직접 영향.
- [x] 위 축 중 하나라도 장기적이고 되돌리기 어렵거나, 두 축 이상이 함께 얽혀 있어 ADR로 남길 가치가 있다.

---

## Context (맥락)

개념설계(V1.5) §11.3에서 Capability 모델은 고정 bool 필드 struct로 정의되었다:

```rust
// 개념설계 원안
struct Capabilities {
    can_navigate: bool,
    can_dock: bool,
    can_manipulate: bool,
    can_execute_work_instruction: bool,
    // ...
}
```

INT-003 상세 등록 과정에서, 초기 개발 단계에서 로봇 유형과 Capability가 빈번하게 추가·변경될 것이 예상되었고, Device Provider가 자사 로봇 고유 Capability를 선언할 수 있어야 한다는 요구가 확인되었다.

## Decision Drivers (결정 요인)

- **잦은 변경 대응**: 초기 단계에서 Capability 항목이 자주 추가·삭제된다. bool 필드 struct는 항목 변경마다 struct 재정의 + 마이그레이션이 필요하다.
- **Device Provider 확장**: 서드파티 Device Provider가 Probe에 정의되지 않은 커스텀 Capability를 등록할 수 있어야 한다. 고정 struct로는 불가능.
- **타입 안전성 유지**: 동적 구조로 전환하더라도 Well-Known Capability는 상수로 정의하여 컴파일 타임 검증과 자동 완성을 보장해야 한다.
- **DB 저장 호환**: PostgreSQL JSONB에 자연스럽게 직렬화 가능해야 한다.

## Options Considered (검토한 옵션)

### Option A: 고정 bool 필드 struct 유지 (개념설계 원안)
- 장점: 구조가 명시적, 컴파일 타임에 모든 Capability가 보임, 패턴 매칭 가능
- 단점: 항목 추가/삭제마다 struct 변경 + DB 마이그레이션 필요, 커스텀 Capability 표현 불가, 로봇 유형 추가 시 struct 비대화

### Option B: 동적 `HashSet<CapabilityId>` + Well-Known 상수 (채택)
- 장점: struct 변경 없이 상수 추가/삭제만으로 확장, 커스텀 네임스페이스(`custom:<vendor>`) 지원 가능, JSONB 직렬화 자연스러움, `parameters` HashMap으로 부가 정보 첨부 가능
- 단점: 오타 방지가 상수 사용에 의존 (컴파일 타임 강제력이 bool 필드보다 약함), 전체 Capability 목록을 struct 정의만으로 파악 불가

### Option C: Enum 기반 (`enum Capability { Navigation, Docking, ... }`)
- 장점: 패턴 매칭 가능, exhaustive match로 누락 방지
- 단점: 커스텀 Capability 추가 시 enum 변경 필요 (Device Provider가 Probe 코드 수정 없이 확장 불가), `Custom(String)` variant 추가 시 exhaustive match 장점 상실

## Decision (결정)

**Option B 채택.** 동적 `HashSet<CapabilityId>` + Well-Known 상수 + `parameters` HashMap.

```rust
struct Capabilities {
    entries: HashSet<CapabilityId>,
    parameters: HashMap<CapabilityId, Value>,
}

impl CapabilityId {
    pub const NAVIGATION: Self = Self("navigation");
    pub const DOCKING: Self = Self("docking");
    pub const MANIPULATION: Self = Self("manipulation");
    pub const WORK_INSTRUCTION_EXECUTION: Self = Self("work_instruction_execution");
    pub const BIPEDAL_LOCOMOTION: Self = Self("bipedal_locomotion");
    pub const QUADRUPEDAL_LOCOMOTION: Self = Self("quadrupedal_locomotion");
    pub const TERRAIN_ADAPTATION: Self = Self("terrain_adaptation");
    pub const PERCEPTION: Self = Self("perception");
    pub const IO_CONTROL: Self = Self("io_control");
    pub const SAFETY: Self = Self("safety");
}
```

**설계 원칙:**
- `entries`로 보유 Capability 선언, `parameters`로 부가 정보(attachment 목록 등) 첨부
- Well-Known ID는 상수로 정의 → 타입 안전성 + 자동 완성
- Device Provider 커스텀: `CapabilityId("custom:<vendor_specific>")` 네임스페이스 컨벤션
- Orchestrator는 `entries.contains(&CapabilityId::NAVIGATION)` 등으로 Task 할당 가능 여부 판단

## Consequences (결과)

### 긍정적
- Capability 항목 추가/삭제 시 struct 변경·DB 마이그레이션 없이 상수만 관리
- Device Provider가 Probe 코드 수정 없이 커스텀 Capability를 등록·사용 가능
- `parameters`로 Capability별 부가 정보(attachment 종류 목록, 최대 적재량 등) 표현 가능
- PostgreSQL JSONB, Serde 직렬화와 자연스럽게 호환

### 부정적 / Trade-off
- Well-Known 상수를 사용하지 않고 문자열 리터럴을 직접 쓰면 오타 위험 — 코딩 컨벤션과 린트로 방지 필요
- 전체 Capability 목록을 파악하려면 상수 정의 위치를 찾아야 함 (struct 필드 목록처럼 한눈에 보이지 않음)
- 개념설계 원문(imported_context)과 불일치 — 원문은 수정하지 않으므로 참조 시 이 ADR을 함께 확인해야 한다

## 관련 문서
| 항목 | 참조 |
|------|------|
| 관련 Intent | `INT-003` (Robot Control — Capability 모델 정의) |
| 관련 Intent | `INT-004` (Fleet Management — Capability 기반 Task 할당) |
| 관련 Intent | `INT-001` (Solution Management — Capability 기준정보 CRUD) |
| 관련 ADR | `ADR-001` (RobotAdapter Trait — `capabilities()` 반환 타입) |
| 개념설계 원안 | `imported_context/probe_concept_design.md` §11.3 |
| 결정 세션 | `session_2026-03-30_002.md` |

---

## Amendment 2026-07-08 (#083) — Capability 원천 = Factsheet + Capacity 정량 층

### 배경
작업 명령 도메인 설계(#083)에서 VDA5050 3.0을 로봇↔관제 경계로 확정하며 능력 선언의 **원천**과 **정량 매칭**을 정식화할 필요가 생겼다. 폭발반경 스캔 결과: 현재 `Capabilities.parameters`는 저장되나 매칭(`can_perform`, `probe-orchestration/scheduler.rs:32`)에서 소비되지 않고, factsheet 수집 경로가 부재하다.

### 결정
1. **능력 원천 = VDA5050 3.0 Factsheet (하이브리드 거버넌스).** CapabilityId 어휘/의미는 기준정보로 관리하되, 로봇의 *보유* 능력은 factsheet(`protocolFeatures.agvActions`·`typeSpecification`·`supportedZones`)에서 자동 수집·정규화한다. 수기 선언 대체. 매핑: `actionType → CapabilityId`(Well-Known + `custom:<vendor>`).
2. **Capacity / Attribute 정량 층 형식화.** 〔ADR-114 D4 가 좁힘: 무게 · 슬롯 · 주행 한계처럼 계약에 칸이 있는 것은 그 칸으로만 가고, `parameters` 는 칸이 없는 능력의 범위만 말한다〕 기존 `parameters: HashMap<CapabilityId, Value>`를 슬롯 수·최대 무게·치수·환경등급·battery·supportedZones 등 정량 속성 채널로 정식 사용(loadSpecification·physicalParameters·battery에서 급전).
3. **매칭 계약 2단.** 배정 가능 ⟺ `required.capabilities ⊆ robot.capabilities` **∧** `∀c∈constraints: c(robot.attributes)`. 이산 부분집합 매칭에 정량 제약 만족을 추가.
4. **매칭 granularity 2단.** 작업 배정 = coarse Capability, 실제 디스패치 = VDA5050 action 레벨.

### 결과
- ADR-002의 동적 HashSet + `custom:<vendor>` 설계가 VDA5050 custom action 확장 모델과 구조적으로 정합함이 확인됨(사후 정당화).
- `parameters` 채널이 dead weight에서 정량 매칭 입력으로 승격.
- 정합 백로그: AB-1(VDA5050 3.0 factsheet 실구현), AB-2(capacity 매칭 로직). 상세 = `task_command_domain_model.md` §2 E2/E3, `design_decisions_task_command.md` §B.
