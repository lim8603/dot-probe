# ADR-001: RobotAdapter Trait API 재설계 — dispatch/interrupt 이원 구조

> 아키텍처 의사결정 기록 — 왜 이 결정을 했는가를 미래의 우리에게 남기는 문서

---

## ADR ID
`ADR-001`

## 제목
RobotAdapter Trait API를 `send_task`+`cancel_task`+`interrupt` 3개에서 `dispatch`+`interrupt(Interrupt)` 2개로 재설계

## 상태
`Accepted`

## 날짜
2026-03-30

> **2026-06-15 (ADR-016 / DD-002)**: 본 trait 은 `RobotAdapter` → **`FleetInterfacePort`** 로 리네임, 크레이트는 `ports/probe-fleet-interface` (구 `probe-adapter`). "adapter" 단어가 hexagonal Adapter / `plugins/adapters/` KIND 와 충돌하여 정리. **아래 dispatch/interrupt 이원 설계 자체는 불변** — 이름만 변경. 구현체(vda5050/sim)는 `plugins/adapters/` 의 adapter 로 남는다.

---

## ADR 필요성 판단

- [x] 제약: 이 결정이 이후 선택 가능 범위를 장기적으로 좁히는가?
  — 모든 Adapter 구현체(SimAdapter, VDA5050Adapter, ROS2Adapter, CustomAdapter)가 이 Trait을 구현해야 하므로, API 형태가 전체 Adapter 생태계를 규정한다.
- [x] 확장성: 이후 기능 확장, 성능 확장, 구조 분리에 장기 영향을 주는가?
  — 새 로봇 유형(Humanoid, Quadruped 등) 추가 시 Adapter 구현 계약이 이 Trait으로 고정된다.
- [x] 위 축 중 하나라도 장기적이고 되돌리기 어렵거나, 두 축 이상이 함께 얽혀 있어 ADR로 남길 가치가 있다.

---

## Context (맥락)

개념설계(V1.5) §11.4에서 RobotAdapter Trait은 세 가지 Core→Robot 메서드를 정의했다:

```rust
// 개념설계 원안
fn send_task(&mut self, task: &TaskSpec) -> AdapterAck;
fn cancel_task(&mut self, task_id: Uuid) -> AdapterAck;
fn interrupt(&mut self, interrupt: InterruptType) -> AdapterAck;
```

INT-003 상세 등록 과정에서 이 API의 의미적 중복과 방향성 모호함이 드러났다.

## Decision Drivers (결정 요인)

- **의미적 중복 제거**: `cancel_task`는 `interrupt`의 부분집합(특정 Task 취소)이다. 별도 메서드로 분리할 기술적 이유가 없다.
- **방향성 대칭**: Core→Robot 명령은 "정방향(작업 부여)"과 "역방향(진행 중 개입)" 두 축으로 완전히 분류된다. 세 메서드는 이 두 축을 깔끔하게 표현하지 못한다.
- **네이밍 명확성**: `send_task`는 "전송"이라는 구현 행위를 기술하지만, `dispatch`는 "작업 배정"이라는 도메인 의도를 기술한다.
- **확장 안전성**: 향후 새 개입 유형(예: `ReduceSpeed`, `ChangeRoute`) 추가 시 `Interrupt` enum에 variant만 추가하면 된다. 메서드를 늘릴 필요 없음.

## Options Considered (검토한 옵션)

### Option A: 개념설계 원안 유지 (`send_task` + `cancel_task` + `interrupt`)
- 장점: 개념설계와 일관성 유지, 변경 비용 없음
- 단점: `cancel_task`와 `interrupt`의 역할 경계 모호, 새 개입 유형 추가 시 메서드 증가 위험

### Option B: `dispatch` + `interrupt(Interrupt)` 이원 구조 (채택)
- 장점: 정방향/역방향 대칭 명확, cancel은 `Interrupt::CancelTask`로 표현, enum 확장만으로 새 개입 유형 추가 가능
- 단점: 개념설계 원문과 불일치 발생 (imported_context는 수정하지 않으므로 읽을 때 주의 필요)

### Option C: 단일 메서드 (`execute(Command)`)
- 장점: 최대한 단순한 인터페이스
- 단점: 정방향(작업 부여)과 역방향(개입)의 의미 구분이 타입 수준에서 사라짐, Adapter 구현 시 match 분기가 항상 필요

## Decision (결정)

**Option B 채택.** `dispatch` + `interrupt(Interrupt)` 이원 구조.

```rust
trait FleetInterfacePort: Send + Sync {
    fn adapter_id(&self) -> Uuid;
    fn robot_id(&self) -> Uuid;
    fn capabilities(&self) -> &Capabilities;

    // Core → Robot (정방향: 작업 부여)
    fn dispatch(&mut self, task: &TaskSpec) -> AdapterAck;
    // Core → Robot (역방향: 진행 중 개입)
    fn interrupt(&mut self, interrupt: &Interrupt) -> AdapterAck;

    // Robot → Core (이벤트 스트림)
    fn subscribe_state(&self) -> mpsc::Receiver<RobotStateUpdated>;
    fn subscribe_events(&self) -> mpsc::Receiver<RobotTaskEvent>;
}

enum Interrupt {
    CancelTask { task_id: Uuid },
    EmergencyStop,
    Pause,
    Resume,
}
```

- `dispatch` = 정방향 명령 (작업 배정)
- `interrupt` = 역방향 개입 (진행 중 간섭)
- `cancel`은 `Interrupt::CancelTask`로 표현되어 별도 메서드 불필요

## Consequences (결과)

### 긍정적
- API가 도메인 의도(정방향/역방향)를 명확히 표현한다
- `Interrupt` enum 확장만으로 새 개입 유형을 추가할 수 있다 (Trait 변경 없음)
- Adapter 구현체 수가 줄어들어 실수 가능성 감소

### 부정적 / Trade-off
- 개념설계 원문(imported_context)과 불일치 — 원문은 수정하지 않으므로 참조 시 이 ADR을 함께 확인해야 한다
- `cancel_task`가 독립 메서드가 아니므로, 호출 코드에서 `interrupt(&Interrupt::CancelTask { task_id })`로 작성해야 하는 약간의 장황함

## 관련 문서
| 항목 | 참조 |
|------|------|
| 관련 Intent | `INT-003` (Robot Control & Simulation) |
| 관련 Intent | `INT-004` (Fleet Management — Orchestrator가 dispatch/interrupt 호출) |
| 개념설계 원안 | `imported_context/probe_concept_design.md` §11.4 |
| 결정 세션 | `session_2026-03-30_002.md` |
