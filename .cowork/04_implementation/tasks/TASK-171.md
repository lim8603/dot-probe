# TASK-171 — `conduit` 네이티브 로봇 프로토콜 (Phase 1 MVP tracer)

| 항목 | 값 |
|---|---|
| 상태 | **Phase 1 착지 (#162)** — 신설 `probe-fleet-interface-conduit` + 실 gRPC loopback tracer + fleet-server 재시작 복구 tracer. 잔여 = Phase 2(전송 확정·port dispatch 확장·매처 집행·MQTT·실3프로세스) |
| 담당 | Forge |
| Milestone | MS-005 + MS-008 |
| Intent | INT-002 · INT-006 · INT-007 |
| 선행 | ADR-052 Phase 0 심 (#162) · ADR-051 D2 (재시작 복구) |
| ADR | [ADR-052](../03_design_artifacts/adrs/ADR-052_Conduit_Native_Robot_Protocol.md) (Proposed) |
| 설계 노트 | [design_decisions_conduit_native_protocol.md](../03_design_artifacts/design_decisions_conduit_native_protocol.md) §8 Phase 1 |

---

## 배경

ADR-052 Phase 0 (#162)이 conduit 축을 타입·결정에 박았다(`Grain`·상수 3종·`VDA5050_CEILING`·
`recovery_policy_for` — 전부 미호출 계약조각). Phase 1 은 그 축을 **실물 gRPC 왕복으로 실증**한다:
`conduit` 로봇이 **완전 충실도** 실행 상태를 보고하고, Fleet 이 재시작 후 **로봇 보고만으로** 실행을
재구성해 `FleetPersist` 없이 복구되는 것 — **삼각모순을 실증으로 녹이는 가장 작은 슬라이스**.

VDA5050 매퍼는 태스크 1개 = flat Order 1개로 투영해 미션 그룹핑·DAG·오더 래퍼를 전선에서 잃는다
(ADR-051 §D2). conduit 의 dispatch 는 미션 맥락(`mission_id`·`mission_source` verbatim)을 싣고,
state 스트림은 `executing_task`(+`executing_mission`)를 실어 그 손실이 없음을 보인다.

## 슬라이스 (Phase 1)

```mermaid
sequenceDiagram
    participant Core as FleetCore (재시작 후)
    participant Ad as ConduitAdapter<br/>(FleetInterfacePort)
    participant Wire as gRPC (loopback 127.0.0.1:0)
    participant Rob as ConduitRobotServer<br/>(conduit 로봇)
    Ad->>Wire: Dispatch(task_id, mission_id, mission_source)
    Wire->>Rob: 완전 충실도 (VDA5050 이 잃는 것)
    Rob-->>Wire: stream RobotState(executing_task=task_id)
    Wire-->>Ad: RobotStateUpdated{ executing_task }
    Note over Core: 바인딩 소실 (재시작)
    Ad->>Core: reported_task = executing_task
    Core->>Core: begin_tick → reconcile_binding
    Note over Core: recovery_policy_for(caps)=UpstreamResubmit<br/>→ FleetPersist 불요
```

**신설 `probe-fleet-interface-conduit` 크레이트** (vda5050·stub 형제 슬롯):
- `proto/conduit.proto` — **공개 스펙**. `Conduit` 서비스: `Dispatch`(미션 맥락 실음) + `StreamState`(→ stream `RobotState`).
- `build.rs` — tonic-build (server+client).
- `ConduitAdapter` — `FleetInterfacePort` 구현. 자체 tokio 런타임으로 gRPC 왕복을 sync mpsc 로 브리지.
  `capabilities()` 에 `full_fidelity_state` 를 실어 VDA5050 이 못 하는 왕복을 선언.
- `ConduitRobotServer` — loopback 로봇(tonic 서버). Dispatch 를 받고 `executing_task` 를 실은 state 를 스트림.

**Fleet-server tracer** (conduit = serve 옵셔널 dep, stub 형제):
- loopback conduit 로봇 기동 → adapter dispatch → 실 gRPC 로 `executing_task` 수신 → 재시작 코어에
  `reported_task` 로 먹여 `reconcile_binding` 복구 → `recovery_policy_for(caps)==UpstreamResubmit` 단언.

## 범위 밖 (Phase 2+)
- 프로덕션 전송 확정(A 순수 gRPC vs B MQTT+protobuf — 현장 토폴로지 사실) · 포트 `dispatch` 확장(잎→미션/DAG) ·
  매처 게이트 집행(선언만→강제) · MQTT 배선(B2) · 실 3프로세스(TASK-067) · adapter I/O 전용 스레드
  (지금은 tracer 라 자체 런타임 block_on) · 공개 스키마 배포 형태.

## 검증
- 크레이트 자체: 실 gRPC loopback 왕복 테스트(`executing_task` 왕복).
- fleet-server: 재시작 복구 tracer(conduit 보고 → reconcile → 정책 파생).
