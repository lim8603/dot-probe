# 작업 명령 하위 도메인 — 도메인 모델 (초안, pre-TASK-141)

> **근거 노트(번호 없는 문서)** — 현재 결정의 정본 = ADR-002 · ADR-021 · ADR-022 · ADR-060. 이 문서는 그 결정에 이른 논의 기록이며, 정본과 다르면 정본이 맞다.

> **역할:** Design 초안. TASK-141 게이트가 열리면 캐노니컬 `domain_model.md`에 정식 편입한다(직접 수정하지 않음).
> **방식:** **델타(delta)** — 이미 Approved된 `domain_model.md`(v1.1)에 상당수 조각이 존재하므로, **재작성이 아니라 (재사용 / 확장 / 신규)로 구분**해 얹는다.
> **원천:** #083 작업명령 논의 + 폭발반경 스캔 + VDA5050 3.0. 결정: `design_decisions_task_command.md`. 회귀: `task_command_use_cases.md`.
> **상태 태그:** 🟢 재사용(이미 존재) · 🟡 확장(구조 있음, 필드/로직 추가) · 🔴 신규.

---

## 0. 핵심 발견 — 캐노니컬 모델이 이미 ~80% 담고 있다

`domain_model.md`(Approved v1.1)에 이미 존재:
`Order`·`Mission`·`Task`·`TaskDag`(§3.6) · `Capabilities`/`CapabilityId`(§3.4) · `WorkInstructionPack`/`InstructionStep`(§3.7) · **`ResourceLease`**(Charger/**Elevator**/NarrowPassage/DockingPoint, §3.8) · `EnergySchedule`(§3.8) · `TrafficIncident`(§3.8) · `OrderPattern`(§3.10) · `Zone.work_instruction_ref`(§3.1) · `Pose(+optional z/floor)`(§3.1).

> **따라서 이 하위 도메인은 대부분 "이미 있는 것을 명시적으로 연결"하고, 신규는 3개 애그리거트뿐이다.**

---

## 1. L0~L4 렌즈 ↔ 기존 자산 매핑

| 층 | 개념 | 캐노니컬 자산 | 상태 |
|----|------|--------------|:---:|
| **L0 VDA5050 경계** | 능력 선언·주행지시·표준/커스텀 action | `RobotAdapter`·`Capabilities`·`Vda5050Order`(코드) | 🟡 factsheet·3.0 실기능 |
| **L1 Mission** | 다중스텝 잡·스텝·의존 | `Mission`·`Task`·`TaskDag` | 🟢 / 🟡 스텝 타이핑 |
| **L2 조율** | 자원 예약·교통·에너지·**다중로봇 결합** | `ResourceLease`·`TrafficIncident`·`EnergySchedule` / **결합=없음** | 🟢 / 🔴 결합 |
| **L3 작업정의/워크플로우** | 지시서·**템플릿**·분기 | `WorkInstructionPack`/`InstructionStep` / **템플릿=없음** | 🟢 / 🔴 템플릿 |
| **L4 원천/클라이언트** | 상위계·상시규칙·수동 | `Order`·`OrderPattern` / 수동=Mission 직접 | 🟢 / 🟡 수동 |
| **가로지름** | 운반물 인스턴스·에너지·능력매칭 | 능력=🟢 / **운반물 인스턴스=solution 스키마만** | 🟡 / 🔴 애그리거트화 |

---

## 2. 델타 — 기존 애그리거트 확장 (🟡)

### E1. `Task` — 스텝 타이핑 + 기준정보 바인딩
현재: `task_type: String`, `target: Option<String>`, `required_capabilities`, `parameters`, `depends_on`.
확장:
- **`StepKind`** 추가 — `Primitive(action)` (고정작업, 시스템 인지) | `PackRef(pack_id, hash)` (지시작업 → `WorkInstructionPack`). ← 고정/지시 이원화의 도메인 자리.
- **`target`을 구조화 바인딩으로** — `TaskBinding { node?, zone?, equipment_id?, payload?, slot? }` (문자열 → 타입드). UC-B1 슬롯별 운반물, UC-I3 혼적.
- 불변식: `PackRef` Task의 `required_capabilities` ⊇ Pack.`required_capabilities`(매칭 계약); Primitive Task는 VDA5050 표준 action에 매핑.

### E2. `Capabilities` — 이산/정량 2층 명시
현재: `entries: HashSet<CapabilityId>` + `parameters: HashMap<CapabilityId, Value>` (parameters는 매칭에서 미소비).
확장:
- **`Capacity`/`Attribute` 층 형식화** — `parameters`를 통해 슬롯 수·최대 무게·치수·환경등급·배터리·`supportedZones`(VDA5050 3.0) 표현.
- **매칭 계약 2단:** `required.capabilities ⊆ robot.capabilities` **∧** `∀c∈constraints: c(robot.attributes)`. (현행 `can_perform`은 전자만 — AB-2.)

### E3. `Adapter` BC — factsheet 수집 (VDA5050 3.0)
현재: 능력은 코드에서 수기 선언, factsheet 미존재.
확장:
- **`Factsheet` 값객체**(VDA5050 3.0: typeSpecification·physicalParameters·protocolFeatures.agvActions·loadSpecification·battery·supportedZones).
- **`FactsheetIngest` 도메인 서비스** — factsheet → `Capabilities`(agvActions→CapabilityId 매핑 + `custom:<vendor>`) + `Capacity`(loadSpec/physicalParams/battery→attributes) 정규화. B1 하이브리드 거버넌스.

### E4. `Order`/`Mission` — 원천·크로스맵
- **`OrderSource`에 `Manual`/`Template` 추가**(선택, 통합 demand 원장 시). 기본은 수동=Mission 직접(A절).
- **크로스맵**: `Mission`/`Task`가 단일 맵에 고정되지 않는다(D1). 맵 전환은 **`ResourceLease{Elevator}`** 경유. 라이브 경계는 관제 뷰 축(§ui), 임무 소유는 플릿 전역.

---

## 3. 델타 — 신규 애그리거트 (🔴, 딱 3개)

### N1. `JobTemplate` — 저장된 Mission 골격 (L3)
| 타입 | 이름 | 설명 |
|------|------|------|
| Root | `JobTemplate` | 재사용 가능한 명명 작업정의 |
| VO | `TemplateId` | UUID |
| VO | `ParameterizedTaskDag` | `TaskDag` 골격 + 파라미터 슬롯(payload/equipment/zone 미확정) |
| VO | `ParamSlot` | 인스턴스화 시 채울 바인딩 구멍 |

- **불변식:** 인스턴스화 = `JobTemplate` + 파라미터 바인딩 → `Mission`(TaskDag 확정). 템플릿은 실행 상태를 갖지 않음. (C3: 선택 — ad-hoc Mission도 허용.)

### N2. `MissionGroup` / `CompositeRobot` — 다중로봇 결합 (L2)
| 타입 | 이름 | 설명 |
|------|------|------|
| Root | `MissionGroup` | 결합된 임무들의 조율 단위 |
| VO | `CouplingConstraint` | `Formation`(군집·실시간 동기) / `Handoff`(릴레이 인계) / `Rendezvous`(만남 동기) |
| VO | `GroupMembership` | 참여 임무·로봇 (동적 — 편대 재구성 UC-D5) |
| Entity | `CompositeRobot` | 협동 그룹을 **상위엔 단일 논리 AGV**로 표현(C2). 위로 하나의 factsheet/주행지시, 내부 N대 동기 |

- **불변식:** `Formation` 그룹의 멤버는 실시간 대형 제약 하에 이동(구현 후속 ⓓ); `CompositeRobot`은 `RobotAdapter` 계약을 상위에 그대로 제시(임무 층 단순성 유지). 창발 Capability = 그룹 요구를 멤버 합집합/전용 로직으로 충족.
- **구현 경계(C4):** 모델엔 그룹/결합 필드 포함(포괄), **코어 구현은 1임무=단일로봇**부터.

### N3. `PayloadInstance` — 런타임 운반물 개체 (가로지름)
| 타입 | 이름 | 설명 |
|------|------|------|
| Root | `PayloadInstance` | 특정 개체(팔레트 #123). solution 스키마 `payload_instances` 존재 → 도메인 애그리거트화 |
| VO | `InstanceId`/`SerialNumber` | 개체 식별 |
| VO | `InstanceState` | 위치·상태 |
| VO | `Genealogy` | last_known_zone / last_robot / last_tracked_at (계보·WIP) |
| VO | `SlotBinding` | 로봇 슬롯 ↔ 인스턴스 ↔ 목적지 (혼적 무결성 UC-I3) |

- **불변식:** 타입(`Payload` 기준정보)과 인스턴스 분리; 계보는 task-completion 이벤트로 전진(현재 수동 → AB-5). 한 로봇의 슬롯당 최대 1 인스턴스.

---

## 4. 관계도 (Mermaid)

```mermaid
flowchart TB
  subgraph L4[L4 원천/클라이언트]
    Order[Order 🟢<br/>Mes/Wms/Sim/+Manual]
    OrderPattern[OrderPattern 🟢<br/>상시규칙]
    JobTemplate[JobTemplate 🔴<br/>저장된 골격]
  end
  subgraph L3[L3 작업정의]
    Mission[Mission 🟢<br/>다중스텝 잡]
    WIP[WorkInstructionPack 🟢<br/>+InstructionStep]
  end
  subgraph L1[L1 실행]
    Task[Task 🟡<br/>StepKind+Binding]
    TaskDag[TaskDag 🟢]
  end
  subgraph L2[L2 조율]
    MissionGroup[MissionGroup 🔴<br/>Coupling]
    Composite[CompositeRobot 🔴]
    ResourceLease[ResourceLease 🟢<br/>Elevator/Charger]
    Traffic[TrafficIncident 🟢]
    Energy[EnergySchedule 🟢]
  end
  subgraph L0[L0 VDA5050 3.0 경계]
    Adapter[RobotAdapter 🟢]
    Factsheet[Factsheet 🟡<br/>→Capabilities/Capacity]
    Vda[Vda5050Order 🟢]
  end
  Payload[PayloadInstance 🔴<br/>계보/슬롯]

  Order -->|분해| Mission
  JobTemplate -->|인스턴스화+파라미터| Mission
  OrderPattern -->|생성| Order
  Mission --> TaskDag --> Task
  Task -->|PackRef| WIP
  Mission -.결합.-> MissionGroup
  MissionGroup --> Composite
  Task -->|자원 필요| ResourceLease
  Task --> Adapter
  Adapter --> Factsheet
  Adapter -->|주행지시| Vda
  Task -->|슬롯 바인딩| Payload
  Composite -.단일 factsheet.-> Adapter
```

---

## 5. UC 커버리지 재확인 (요약)

| UC 그룹 | 도메인 대응 | 상태 |
|---------|------------|:---:|
| A·B 기본/복합 이송 | Mission+TaskDag+Task(StepKind.Primitive)+Binding | 🟢/🟡 |
| C 고정/지시 | StepKind Primitive/PackRef + WorkInstructionPack | 🟢/🟡 |
| D1 다중 병렬 | Order→N Mission | 🟢 |
| D2~D5 결합/핸드오프/편대 | MissionGroup + CompositeRobot + CouplingConstraint | 🔴 |
| E 분기/보상 | TaskDag → 제어흐름 확장(스텝 그래프) | 🟡/🔴 |
| F 자원/크로스맵/에너지 | ResourceLease(Elevator)·크로스맵 Mission·EnergySchedule | 🟢/🟡 |
| G 취소/선점/복구 | Task/Mission 상태머신 + interrupt(기존) + 선점/이관(확장) | 🟢/🟡 |
| H 원천/attended/승인 | Order·OrderPattern·수동 Mission·Pack ApprovalState | 🟢/🟡 |
| I 인스턴스/계보 | PayloadInstance | 🔴(스키마 존재) |

---

## 6. 미해결 / 후속 (모델 상세화 대상)

- 스텝 그래프의 제어흐름(분기·루프·보상) 표현 형식 — TaskDag(의존만)에 어떻게 얹을지(E그룹).
- `CouplingConstraint.Formation`의 실시간 동기 계약(구현 후속, ⓓ).
- 선점/재개/임무 이관(G2/G3) 상태 확장.
- factsheet actionType → CapabilityId **매핑 테이블** 상세(B2 2단 granularity).
- 크로스맵 임무 ↔ 관제 라이브 경계(#081 정정)의 ui/ia 반영은 TASK-141.
- ADR 승격: ADR-002 Amendment(E2/E3) · 신규 작업명령 도메인 ADR(전체) · 크로스맵 ADR(E4).
