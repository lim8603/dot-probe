# ADR-021: 작업 명령 도메인 & L0~L4 레이어링 — VDA5050 3.0 경계 + 기존 3-tier 채택

> 아키텍처 의사결정 기록 — 왜 이 결정을 했는가를 미래의 우리에게 남기는 문서

---

## ADR ID
`ADR-021`

## 제목
작업 명령(Order/Mission/Task) 도메인을 VDA5050 3.0 경계 위 L0~L4 계층으로 구조화하고, 기존 fleet 3-tier를 캐노니컬 척추로 채택한다

## 상태
`Accepted`

## 날짜
2026-07-08

---

## ADR 필요성 판단

- [x] 제약: 작업 명령 모델은 이송/복합/협동 전 시나리오와 Fleet·Robot·Solution·Client 전반에 걸치는 핵심 계약이다.
- [x] 확장성: 다중로봇 협동, 지시작업(Pack), 크로스맵 등 향후 확장의 골격을 규정한다.
- [x] 운영 영향: VDA5050 3.0 채택은 로봇 통신 경계·어댑터·매칭 로직을 규정한다.

---

## Context (맥락)

#083에서 관제 메뉴 검토를 계기로 "작업/작업지시서"를 도메인에 어떻게 앉힐지 논의가 시작되어, 일반 이송 → 복합 다중스텝 → 협동 군집까지 커버하는 작업 명령 도메인을 설계했다. 유즈케이스 31종(`task_command_use_cases.md`)과 폭발반경 스캔(`task_command_blast_radius.md`)을 근거로 다음이 확인되었다:

- 기존 fleet에 이미 3-tier가 존재: **`Order`**(상위계 트리거, thin) → **`Mission`**(operator 의도, `TaskDag` 소유) → **`Task`**(원자 스텝, `required_capabilities`+`depends_on`). (`servers/fleet/src/{order,mission,task}.rs`)
- 캐노니컬 `domain_model.md`(v1.1)에 `ResourceLease`(Elevator 포함)·`EnergySchedule`·`WorkInstructionPack`·`TrafficIncident`가 이미 존재.
- VDA5050 크레이트는 "3.0" 스탬프이나 3.0 실기능(factsheet·zones·supportedZones·loads)은 미구현.

## Decision Drivers (결정 요인)

- **경계 표준 준수**: 로봇↔관제는 국제 표준 VDA5050 3.0(2026-03-19)로 통일(개념설계·tech_stack 정합).
- **기존 자산 재사용**: 진행 중 프로젝트라 재작성 최소화. 이미 있는 3-tier·자원/에너지 애그리거트를 살린다.
- **포괄 모델 요구**: Master 결정 — v1 최소화가 아니라 거의 전부를 커버하는 모델을 지금 수립.
- **조율의 소재지**: VDA5050은 단일 로봇·메커니즘 프로토콜이라 다중로봇 조율·워크플로우를 담지 못한다.

## Options Considered (검토한 옵션)

### Option A: 새 `JobOrder` 최상위 타입 신설
- 장점: 개념적으로 깨끗한 출발.
- 단점: 기존 `Order`/`Mission`/`Task`와 의미 중복·이름 충돌. 진행 중 코드 대량 리네임/재작업.

### Option B: 기존 3-tier 채택 + L0~L4 계층 (채택)
- 장점: 대화의 "작업오더" = 기존 `Mission`, "스텝" = 기존 `Task`, 상위계 트리거 = 기존 `Order`로 그대로 매핑 → 신규 최상위 타입 불필요. VDA5050을 L0 경계로, 조율/워크플로우를 그 위 계층으로 분리.
- 단점: 기존 thin `Order`와 리치 시나리오 간 정합(수동 저작 등) 설계 필요.

### Option C: 조율까지 VDA5050에 확장
- 단점: VDA5050은 다중로봇 조율 개념이 없어 프로토콜을 왜곡. 표준 이탈.

## Decision (결정)

**Option B 채택.**

1. **계층 L0~L4:** L0 VDA5050 3.0 경계(로봇 통신·factsheet·표준/커스텀 action) / L1 Mission(다중스텝 잡, TaskDag) / L2 조율(자원·교통·에너지·**다중로봇 결합**) / L3 작업정의·워크플로우(지시서·**템플릿**·분기) / L4 원천·클라이언트(상위계·상시규칙·수동). 가로지름: Capability&매칭 · 페이로드 인스턴스 · 에너지.
2. **기존 3-tier 채택:** `Order`(트리거) / `Mission`(잡) / `Task`(스텝)를 캐노니컬 척추로 유지. 새 최상위 타입 신설 안 함. VDA5050 것은 `Vda5050Order`로 이미 분리.
3. **스텝 이원화:** `Task`에 `StepKind{Primitive|PackRef}` 도입 — 고정작업(VDA5050 표준 action) vs 지시작업(Work Instruction Pack 참조). **스텝 시퀀스는 Fleet에 항상 열려 있고, 불투명은 Pack 내부에만 허용**한다.
4. **신규 애그리거트는 딱 둘:** `JobTemplate`(저장된 Mission 골격, 사용 선택) + `MissionGroup`/`CompositeRobot`(다중로봇 결합; 협동 그룹을 상위엔 단일 논리 AGV로 캡슐화).
5. **원칙:** (a) 경계에서 VDA5050과 싸우지 않는다(표준 action·factsheet·base/horizon 재사용) (b) 조율을 VDA5050에 욱여넣지 않는다 (c) **포괄 모델 ≠ 포괄 구현** — 모델엔 그룹/의존 포함(포괄), 코어 구현은 1미션=단일로봇부터.

## Consequences (결과)

### 긍정적
- 진행 중 코드(Mission/Task/scheduler/충전/ResourceLease)가 그대로 살아있고, 신규는 빈 공간(L2/L3)에 집중.
- Capability 원천은 factsheet(ADR-002 Amendment)로, 지시작업은 WorkInstructionPack으로 연결되어 계약이 한 곳에 모임.

### 부정적 / Trade-off
- thin `Order`와 리치 수동 저작의 정합(`OrderSource::Manual` 도입 여부)은 후속 상세.
- `MissionGroup`/`CompositeRobot`의 실시간 결합 제어는 모델에만 자리를 두고 구현은 후속(ⓓ).

## 관련 문서
| 항목 | 참조 |
|------|------|
| 관련 Intent | INT-004(Fleet), INT-003(Robot), INT-001(Solution) |
| 관련 ADR | ADR-002 Amendment(Capability/Factsheet), ADR-020(Layout/Bundle), ADR-022(크로스맵), ADR-015(Fleet 내부), ADR-001(어댑터 계약) |
| 설계 산출물 | `task_command_use_cases.md`, `task_command_blast_radius.md`, `task_command_domain_model.md`, `design_decisions_task_command.md` |
| 결정 세션 | `session_2026-07-08_002.md` (#083) |
