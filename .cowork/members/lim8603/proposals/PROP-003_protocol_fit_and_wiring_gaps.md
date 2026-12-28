# Change Proposal

> 공유 영역 변경 제안 — 기능별 통신 프로토콜 매칭은 맞다. 남은 것은 배선 · 보안 적용 · 동기화 범위다

---

| 항목 | 내용 |
| --- | --- |
| ID | `PROP-003` |
| 제안자 | AI (Opus 5.5, 데스크톱 논의 세션 · 세션 로그 없음) — Master 검토용 |
| 대상 파일 | `servers/fleet/src/{serve.rs,bin/serve.rs}`, `servers/agent/src/stage.rs`, `servers/solution/src/fleet_client.rs`, `proto/{fleet,solution,simulation,agent}.proto`, `deploy/run-local-stack.ps1`, `03_design_artifacts/adrs/ADR-017 · 039 · 041 · 048 · 052` |
| 상태 | Approved (#215 · 구현 대기) |
| 제안일 | 2026-09-25 |
| 처리일 | 2026-09-25 |
| 처리자 | Master (lim8603) |
| 사유 | |

---

## 제안 내용

### 배경: 2026-09-25 실사

Master 가 「아키텍처상 통신 프로토콜들이 기능에 맞게 매칭되었는가」를 물었다. 서브에이전트(analyst-opus)가 **코드 기준**으로 프로세스 간 경로를 전수 목록화했고, 본 세션이 ADR-017 · 025 · 029 · 047 · 048 · 049 · 052 · 053 의 의도와 대조했다. 판단에 영향이 큰 주장 다섯(A1~A3 · B1 · C1)은 본 세션이 코드에서 직접 재확인했다. 빌드 · 실행 확인은 하지 않았다.

### 결론

**프로토콜 선택은 기능에 맞다.** 고칠 것은 선택이 아니라 배선 · 보안 적용 · 동기화 범위다.

| 기능 | 프로토콜 | 판정 |
| --- | --- | --- |
| Fleet ↔ 로봇 명령 · 상태 | MQTT + protobuf(conduit) · Fleet 내장 rumqttd · state retained | ✅ 로봇 → 브로커 방향 역전 · QoS · retained 가 로밍 로봇에 맞다(ADR-052 D6 · 053) |
| 서버 간 제어(Solution → Fleet · order-sim → Fleet · Solution → agent) | gRPC + mTLS | ✅ 타입 계약 · 스트림 · 서비스 신원 |
| 주문 상태 구독(order-sim) | gRPC server-stream | ✅ |
| 브라우저 기준정보 | REST(axum) + OpenAPI 코드젠 | ✅ |
| 브라우저 실시간 관제 | WS JSON · 틱마다 전체 스냅샷(약 5 Hz) | ✅ 현 규모 충분. 재평가 트리거는 ADR-025 가 이미 선언 |
| Live Rewind | REST 창 조회 · 서버 MCAP 시킹 | ✅ |
| OTA 대용량 전송 | gRPC server-stream · 256 KiB 청크 | 🟡 이어받기 없음(D4) → ✅ #215 |
| agent 발견 | UDP 브로드캐스트 + mDNS | ✅ 서로의 사각을 메운다 |
| agent 헬스 | gRPC client-stream · 15 s | ✅ |

폴링 자리(order-sim `/state` 1 s · 지도 발행 job 500 ms · 설치기 DB 5 s · 운영 이력 15 s)는 빈도가 낮고 단순해서 **바꾸지 않는다.**

---

## 구체적 변경 사항

### 즉시 수정 — 결정 불필요, 구현 세션에 인계

곁가지 결함 규칙(발견은 그 자리에서 고친다)에 해당한다. 본 세션은 논의 전용이라 코드를 고치지 않았다. 구현 세션이 **테스트로 먼저 실패를 확인한 뒤** 고친다.

| # | 결함 | 근거 | 방향 |
| --- | --- | --- | --- |
| A1 | Fleet `POST /orders` 가 JWT 만 보고 **역할을 검사하지 않는다** — 최하위 역할이 `software_update` 주문을 낼 수 있다 | `servers/fleet/src/serve.rs` `submit_order_handler`(2049~) | 주문 종류별 최소 역할 게이트. `/config/retention` PUT 의 Administrator 게이트와 같은 관용구 |
| A2 | MQTT 브로커가 TLS 재료(cert · key · client CA) 중 하나라도 없으면 **조용히 평문 + `auth: None`** 으로 뜬다. `insecure-plaintext` feature 게이트 밖이다 | `servers/fleet/src/bin/serve.rs:276-305` | ADR-041 「평문은 feature 뒤에만」으로 맞춘다 — 재료가 없으면 TLS 빌드에서는 기동 실패 |
| A3 | agent `DownloadRelease` 만 `probe_tls` 를 거치지 않고 문자열 URL 로 `connect` 한다. 같은 주소로 가는 `ReportHealth` 는 거친다 → 27420 이 mTLS 를 요구하면 **다운로드만 실패**할 것으로 보인다(평문 테스트에서는 안 드러난다) | `servers/agent/src/stage.rs:214` vs `reporting.rs:180` | `probe_tls::grpc::endpoint` 로 통일 + mTLS 경로 테스트 |
| B1 | Fleet gRPC(21061) · HTTP/WS(8081) 바인드 주소가 `127.0.0.1` **하드코딩 · env 없음**. 다른 서버는 모두 env 가 있다. Fleet 을 별도 호스트에 두거나 다른 PC 브라우저가 붙을 수 없다 | `servers/fleet/src/bin/serve.rs:69-70` | 기본값 유지 + env 오버라이드 |
| B2 | 로컬 스택이 Solution ↔ Fleet 경로를 켜지 않는다(`FLEET_GRPC_URL` · `FLEET_SOLUTION_SIGNAL_ADDR` 없음) → `InitFleet` · `SyncFleet` · OTA 신호가 로컬 · e2e 에서 한 번도 안 돈다 | `deploy/run-local-stack.ps1:208-234, 274-296` | 스크립트에 두 env 추가 · e2e 한 경로 |

### D1. 운영 중 기준정보 동기화 범위 (Master 결정)

- 사실: `SyncFleet` scope 는 `robots` · `overrides` 둘뿐이다. **작업양식 · 적재물 기한은 `InitFleet` 으로만** 가서, 운영 중 수정이 Fleet 재시작 전까지 반영되지 않는다(`job_templates.rs` · `payloads.rs` 에 fleet push 호출 없음).
- 질문: 「운영 중에는 안 바뀐다」는 결정인가, 빠진 것인가.
- 권고: 빠진 것이라면 `SyncFleet` oneof 에 scope 두 개 추가(해시 no-op 관용구 그대로, ADR-039 의 「정합은 계속」과 맞는다). 결정이라면 ADR-039 에 한 줄로 명시하고 화면에서 「재시작 후 반영」을 알린다.

### D2. 월드(지도)의 전달 경로 (Master 결정)

- 사실: Solution 은 월드팩을 만들어 두지만 `InitFleet.world_pack` 을 **빈 값**으로 보낸다(`fleet_client.rs:279`). Fleet 은 `WORLD_IR_PATH` 파일만 읽는다. `GetWorldPack` 미구현. proto 주석은 「world scope 없음」을 명시한다(`fleet.proto:204-207`).
- 질문: 월드는 설치 · 배포 단계의 파일로 가는 것이 목표 설계인가, 네트워크 인계가 아직 안 된 것인가.
- 권고: 목표가 네트워크 인계라면 크기 때문에 unary bytes 가 아니라 OTA 와 같은 **청크 스트림**(또는 해시 + 끌어가기)으로 설계한다. 파일이 목표라면 빈 `world_pack` 필드와 `GetWorldPack` 을 걷는다.

#### D2 구현 설계안 (#215 · 승인 대기)

**실측**
- 현재 Fleet 은 프로세스가 시작할 때 `WORLD_IR_PATH` 파일 하나만 읽는다. 라우터 그래프 · 구역 · 포트 · 충전기가 그때 고정된다. 로컬 스택은 데모 파일을 주므로 **Solution 이 승격한 월드와 Fleet 이 도는 월드가 다를 수 있다**(해시 대조도 없다).
- Fleet 코어는 월드를 제자리에서 바꿀 수 있다(`set_world_with_ports_and_equipment`). 경로 계획기는 자기 그래프를 따로 들고 있어 함께 바꿔야 한다. 충전기(스텁)도 월드의 설비에서 파생되므로 다시 등록해야 한다.
- **크기 (Master 지적: 월드만이 아니라 `InitFleet` 전체가 4 MiB 를 넘을 수 있다)** — gRPC 기본 수신 한도는 4 MiB 다.

| `InitFleet` 요소 | 무엇에 비례하나 | 추정 |
| --- | --- | --- |
| 월드 | 현장 면적(노드 약 126 B · 링크 약 51 B, 데모 IR 실측) | 노드 2만 · 링크 6만 ≈ 5.6 MB |
| 오버라이드 | 끈 객체 수(최악 = 월드 전체) | 행 약 60 B · 평소 수 행, 최악 8만 행 ≈ 4.8 MB |
| 작업양식 | 양식 수 × 단계 수 | 1,000 × 20단계 ≈ 1.2 MB |
| 로봇 목록 | 로봇 수 | 1,000대 ≈ 0.45 MB |
| 적재물 기한 | 종류 수 | 수 KB |

월드를 따로 빼도 오버라이드 · 작업양식만으로 한도를 넘을 수 있고, 같은 세트를 운영 중에 보내는 `SyncFleet` 도 같다.

**흐름**

```mermaid
sequenceDiagram
    participant S as Solution (start)
    participant F as Fleet
    Note over S: 보내기 전에 인코딩 크기를 잰다<br/>한도 초과 = 무엇이 컸는지 이름 붙인 오류
    S->>F: InitFleet(world_pack + world_pack_hash, roster, 작업양식, 적재물, 오버라이드)
    Note over F: manifest + IR + meta_mapping 으로 해시를 다시 계산<br/>(보낸 쪽 해시를 믿지 않는다 · ADR-047 과 같은 규율)
    alt 해시 불일치 · IR 불량
        F-->>S: INVALID_ARGUMENT (아무것도 적용하지 않는다)
    else 들고 있는 월드와 같은 해시
        F-->>S: 월드 교체 없이 나머지만 적용
    else 진행 중인 주문 · 미션이 있음
        F-->>S: FAILED_PRECONDITION (돌고 있는 일 밑에서 월드를 바꾸지 않는다)
    else 유휴
        Note over F: 그래프 · 구역 · 포트 · 설비 · 경로 계획기 · 충전기 교체 후 나머지 적용
        F-->>S: success
    end
```

**결정할 것**

| # | 질문 | 권고 | 대안 |
| --- | --- | --- | --- |
| W1 | 크기 한도와 전달 모양 | **한 번의 인계 + 한도 명시.** FleetService 수신 한도를 64 MiB 로 올리고(노드 약 20만 규모), Solution 은 보내기 전에 크기를 재 한도 초과를 이름 붙인 오류로 알린다. 월드도 `InitFleet.world_pack`(이미 있는 필드)에 싣는다 → 월드와 로봇 목록이 **원자적으로** 적용되고 새 RPC · 두 호출 사이의 중간 상태가 없다. 그보다 큰 현장이 실제로 나오면 그때 스트림으로 간다 | **전부 청크 스트림** — 한도가 사라지지만 `InitFleet` · `SyncFleet` 이 모두 스트림 계약으로 바뀌고 조립 상태 기계가 생긴다 |
| W2 | 월드 교체 조건 | **아래 「W2 재설계」로 다시 논의 중(Master #215)** | — |
| W3 | `WORLD_IR_PATH` | 개발용 **부팅 월드**로 남긴다(Solution 없이 혼자 도는 Fleet · 데모). `InitFleet` 이 다른 월드를 보내면 그것으로 바뀐다 | 걷는다 |

**W1 · W3 승인(Master #215).**

#### W2 재설계 — 교체 예약 + 조건을 만들어 이끈다 (Master #215)

Master: *"교체 예약을 하고, 교체 조건을 만들어서 교체를 이끌어야 하는 게 아닌가."* — ADR-039 결정 ⑧ `APPLY_QUIESCE`(새 할당 중단 → 진행 중인 일이 빠지면 일괄 교체)가 바로 이것이고, ADR-039 는 그 장치(할당 게이트 · 지연 적용 · 타임아웃)를 **world scope 가 생길 때 정한다**고 남겨 두었다. 여기서 정한다.

```mermaid
stateDiagram-v2
    [*] --> Running: 월드 v1 로 운행
    Running --> Reserved: 다른 해시의 월드 도착(InitFleet · SyncFleet world)
    Reserved --> Reserved: 더 새 월드 도착 = 예약 교체(마지막 것이 이긴다)
    state Reserved {
        [*] --> Gate: 새 미션 시작을 멈춘다(주문은 계속 받아 줄 세움)
        Gate --> Drain: 진행 중 미션 · 충전은 v1 로 끝까지
        Drain --> Park: v2 에 없는 자리에 선 로봇을 v1 · v2 공통 노드로 옮긴다
        Park --> Ready
    }
    Reserved --> Running: 예약 철회(사람) → 게이트 다시 열고 v1 계속
    Ready --> Swapped: 한 tick 안에서 그래프 · 구역 · 포트 · 설비 · 경로 계획기 · 충전기 교체
    Swapped --> Running: 게이트를 열고 줄 선 주문을 v2 로 할당
```

- **유휴면 예약이 곧바로 충족**되어 그 자리에서 바뀐다. 같은 해시는 아무 일도 하지 않는다.
- **진행 상황이 보인다**: 응답과 팬아웃이 예약된 해시 · 남은 미션 수(`deferred`) · 막고 있는 미션 목록을 말한다(ADR-039 ⑧: 이 숫자가 「짧게」를 운영자가 볼 수 있게 하는 유일한 수단).
- **world 에는 `DRAIN`(두 월드 동시 운행)을 두지 않는다** — 그래프 두 벌을 함께 들어야 하고, 한 로봇이 옛 노드로 가는 동안 다른 로봇이 새 노드로 가는 창에서 교통 관리가 무엇을 믿는지 답이 없다. world 는 `QUIESCE` 만 받는다.
- 재시작하면 예약은 사라진다. Solution 이 시작할 때 다시 보내므로 따로 저장하지 않는다.

**정할 것**

| # | 질문 | 권고 | 대안 |
| --- | --- | --- | --- |
| W2-a | 예약 중 들어온 새 주문 | **받아서 줄 세운다** — 접수 판정(목적지 유무 · ADR-034)은 **예약된 새 월드** 기준. 교체 뒤 새 월드로 할당된다. 상위 시스템은 거절이 아니라 지연만 본다 | 교체가 끝날 때까지 거절한다 |
| W2-b | 새 월드에 없는 자리에 선 로봇 | **Fleet 이 v1 · v2 공통 노드 중 가장 가까운 곳으로 옮긴 뒤 교체한다**(조건을 만든다). 공통 노드가 닿지 않는 로봇은 예약을 막는 항목으로 보인다 | 그대로 교체하고 새 월드의 가장 가까운 노드로 간주한다(경로 밖 로봇이 생길 수 있다) |
| W2-c | 끝나지 않는 미션(막힘) | **자동 강제 취소는 하지 않는다.** 막는 미션을 보여 주고, 사람이 그 미션을 취소하거나 예약을 철회한다. 예약에 기한(기본 없음)을 줄 수 있고, 기한이 지나면 **교체가 아니라 철회**한다(옛 월드로 계속 운행) | 기한이 지나면 막는 미션을 취소하고 교체한다 |

**W2-a · W2-c 권고대로 승인(Master #215).** W2-b 는 Master 보완: *"가장 가까운 노드가 일정 거리 이상 너무 멀면, 교체 뒤 로봇을 경로 이탈 · 위치 오류로 나타내고 교체 후 조치하게."*

#### W2-b 구체안 — 거리로 가른다

| 로봇의 자리 (새 월드 기준) | 교체 전 | 교체 뒤 |
| --- | --- | --- |
| 새 경로망 위(가장 가까운 노드 · 링크까지 **허용 거리**(로봇 크기 × 1.5) 이내) | 아무것도 안 한다 | 그대로 운행 |
| 경로망 밖, 옛 · 새 공통 노드까지 **옛 월드 경로 길이**가 **이동 한도** 이내 | 그 노드로 옮긴다(조건을 만든다) | 그대로 운행 |
| 경로망 밖, 공통 노드가 한도보다 멀거나 닿지 않음 | 옮기지 않는다 · **교체를 막지 않는다** | **경로 이탈 알람** + 할당 제외 → 사람이 조치 |

- **경로 이탈은 교체 전용이 아니라 상시 판정으로 둔다.** tick 이 로봇 위치를 현재 경로망과 대조해, 허용 거리를 넘으면 알람을 세우고 돌아오면 내린다. 교체는 그 판정이 처음 걸리는 한 경우일 뿐이다. 수동 주행으로 경로 밖에 세워 둔 로봇, 기동 직후 위치가 틀린 로봇도 같은 판정을 받는다(소비처 둘 이상 = 장치를 세울 이유).
- **알람**: 관제가 판정한 상시 알람(ADR-055 `AlarmOrigin::Control`, ADR-054 `AlarmManager`). 코드 `OFF_GRAPH`, 메시지에 가장 가까운 노드와 거리를 싣는다. 등급은 **경고**다. 로봇은 멀쩡하고 관제가 쓸 수 없을 뿐이다.
- **할당 제외**: `is_available` 에 「경로망 위」 항을 더한다. 경로 밖 로봇에게 경로를 계획하면 가장 가까운 노드로 곧장 가로질러 가는 경로가 나온다.
- **조치 = 로봇을 경로망 안으로 들이는 것**: 수동 주행 또는 위치 재추정. 로봇이 보고하는 위치가 허용 거리 안으로 들어오면 알람이 저절로 내려가고 할당으로 돌아간다. 로봇이 자기 위치의 권위다(ADR-054 와 같은 규율). 별도 「해제」 버튼은 두지 않는다. 눌러도 로봇은 여전히 경로 밖이기 때문이다.
- **허용 거리는 로봇 크기에 비례한다(Master #215)**: 허용 거리 = **로봇 크기 × 1.5**, 로봇 크기 = 모델 기준정보의 `width_mm` · `depth_mm` 중 큰 값(긴 변). 예: 1.2 m × 0.8 m 로봇 → 1.8 m. 거리는 로봇 기준점에서 가장 가까운 노드 · 링크까지 잰다.
  - 크기는 이미 기준정보에 있다(`robot_models.width_mm` · `depth_mm`). 지금은 Fleet 으로 가지 않으므로 `RobotConfig` 에 두 필드를 더한다(새 필드 번호 · wire 호환). 모델 수정은 이미 robots scope 재동기화를 부르므로 따로 배선할 것이 없다.
  - 크기가 비어 있는 모델은 Fleet 설정의 기본 허용 거리(`FLEET_OFF_GRAPH_TOLERANCE_M`, 기본 1.0 m)를 쓰고, 기동 로그에 「크기 미입력 모델」을 알린다.
  - 배수 1.5 도 Fleet 설정(`FLEET_OFF_GRAPH_SIZE_FACTOR`)으로 바꿀 수 있다.
- **이동 한도**(공통 노드까지의 경로 길이)는 로봇이 들어갈 자리가 아니라 교체 전에 움직일 거리의 문제라 절대값으로 둔다: 기본 **10 m**, `FLEET_WORLD_SWAP_PARK_LIMIT_M`.

범위 밖: 솔루션끼리의 파일 익스포트 · 임포트(D2 의 파일 경로)는 이 다음 단계다. 월드 디스크 캐시는 Solution 이 시작할 때마다 다시 보내므로 지금은 만들지 않는다.

### D3. 로봇 목록의 원천 하나로 (권고: 채택)

- 사실: conduit 로봇은 `CONDUIT_MQTT_ROBOTS` env 로 따로 등록되고 serial 을 `CONDUIT-NN` 순번으로 받는다(`bin/serve.rs:413-431`). Solution roster 와는 serial 이 우연히 같을 때만 이어진다.
- 권고: 어댑터 생성의 원천을 `InitFleet` / `SyncFleet` roster(로봇별 인터페이스 종류)로 옮기고 env 는 개발용 오버라이드로만 남긴다.

### D4. OTA 이어받기 (권고: 채택)

- 사실: `DownloadRelease` 는 처음부터 끝까지 한 스트림이다. 5G · Wi-Fi 로봇에서 끊기면 전부 다시 받는다.
- 권고: 요청에 `offset` 필드 하나 + agent 가 받은 바이트 수에서 재개. 서명 검증은 지금처럼 전체를 받은 뒤 설치 직전에(ADR-047).

### D5. 쓰이지 않는 계약 정리 (권고: 채택)

| 대상 | 상태 | 권고 |
| --- | --- | --- |
| `SolutionService`(`solution.proto`) | 서버 · 클라 없음 | 걷거나 「예약」 주석 |
| `SimulationService`(`simulation.proto`) · ADR-017 `SimulatorControlPort` | 코드 없음. 실제 역할은 `SyncSimulation` + order-sim `/control` 이 나눠 맡는다 | ADR-017 평면 ② 를 현재 실물 기준으로 개정하고 proto 를 맞춘다 |
| Fleet `ShutdownFleet` · `SubmitMission` · `CancelMission` · `GetFleetStatus` · `GetMissionStatus` | 구현만 있고 호출자 없음 | 쓸 계획이 있으면 유지, 아니면 걷는다 |
| `GetRunBundle` · `ListRunBundles` · `FetchWorkInstructionPack` | `unimplemented` | 걷거나 해당 TASK 에 연결 |
| `AgentControlService.Rollback` | agent 에 구현 · Solution 이 부르지 않음 | ADR-048 롤백 흐름에서 쓸지 결정 |
| VDA5050 어댑터 I/O | 타입 · 매퍼만, MQTT 배선 없음 | ADR-052 D1 「호환 하한선」은 선언 상태. 첫 VDA5050 로봇 요구가 트리거 — 의도된 대기로 명시 |
| `probe-recording-influxdb` | 의존하는 곳 없음(compose 에 컨테이너만) | 걷거나 트리거 명시 |

걷기 전에 결정 이력(archive · 세션 로그)을 먼저 grep 한다.

#### D5 정지 순서 구현 설계안 (#216 · 승인 대기)

**실측**
- Solution 의 정지는 DB 상태를 `Stopped` 로 바꾸고, 시뮬레이션이면 order-sim 시나리오를 회수한다(①). **Fleet 에는 아무것도 보내지 않는다** — 정지한 라이브 솔루션의 Fleet 은 계속 주문을 받고 로봇을 움직인다.
- Fleet 의 `ShutdownFleet` 은 `mode` 를 읽지 않고 **tick 루프를 끝낸다**. 프로세스는 남지만 이후 모든 명령이 `unavailable` 이고, 다시 쓰려면 프로세스를 재시작해야 한다. D5 의 「해제 후 대기」와 다르다.
- Fleet 은 로스터만 솔루션별로 들고, 월드 · 작업양식 · 적재물 기한 · 오버라이드는 Fleet 에 하나씩 둔다(마지막 `InitFleet` 이 이긴다).
- 로봇 시뮬레이터를 켜고 끄는 계약(③)은 아직 없다 — `SimulatorSwitchService` 는 MS-006 단계 C 에서 만든다.

**흐름**

```mermaid
sequenceDiagram
    participant C as 콘솔
    participant S as Solution
    participant O as order-sim
    participant F as Fleet
    C->>S: POST /solutions/{id}/stop (시뮬이면 mode)
    S->>S: 상태 = Stopping
    opt 시뮬레이션
        S->>O: ① 시나리오 회수 (새 주문 발행 중지)
    end
    S->>F: ② ShutdownFleet(solution_id, mode) — 라이브는 GRACEFUL 고정
    F-->>S: 접수 (곧바로 응답)
    Note over F: Draining — 새 주문 거절(FleetNotReady) · 월드 예약 철회
    alt GRACEFUL
        Note over F: 시작하지 않은 미션 취소(주문 = 취소, 사유 「솔루션 정지」)<br/>시작한 미션 · 충전은 끝까지
    else IMMEDIATE (시뮬만)
        Note over F: 모든 미션 취소 + 모든 로봇 비상정지(관제 E-Stop 과 같은 경로) · 복귀 이동 없음
    end
    Note over F: Released — 그 솔루션의 로스터 회수 · 다음 InitFleet 까지 대기
    F->>S: FleetReleased 신호 (기존 Fleet→Solution 신호 채널)
    S->>S: 상태 = Stopped
    opt 시뮬레이션 (MS-006 단계 C)
        S->>S: ③ 로봇 시뮬레이터 끄기 (SimulatorSwitchService)
    end
```

**정할 것**

| # | 질문 | 권고 | 대안 |
| --- | --- | --- | --- |
| S1 | GRACEFUL 에서 시작하지 않은 일(대기 미션 · 큐의 주문) | **취소하고 상위에 알린다**(주문 = 취소, 사유 「솔루션 정지」). 시작한 미션과 충전만 끝까지 간다 — 정지가 대기열 길이만큼 늘어나지 않는다 | 줄 선 일까지 전부 끝낸다 |
| S2 | 정지를 기다리는 방식 | **Solution 에 `Stopping` 상태를 둔다.** `ShutdownFleet` 은 곧바로 접수만 답하고, Fleet 이 해제되면 신호를 보내 `Stopped` 가 된다. 콘솔은 `Stopping` 과 남은 미션을 보인다 | stop API 가 해제될 때까지 기다린다(HTTP 타임아웃 · 콘솔 멈춤) / Solution 이 폴링한다 |
| S3 | 해제의 뜻 | **그 솔루션의 로스터를 회수**(로봇은 등록을 유지하고 보고 능력으로 돌아간다 · ADR-039 ⑩)하고, **다음 `InitFleet` 까지 주문을 `FleetNotReady` 로 거절**한다. 월드 · 작업양식 · 적재물 · 오버라이드는 다음 `InitFleet` 이 덮으므로 그대로 둔다 | 월드 · 작업양식까지 비운다(해제 뒤 부팅 월드로 돌아간다) |
| S4 | Fleet 이 응답하지 않을 때 | **정지를 막지 않는다** — `Stopped` 로 두고 경고를 남긴다(콘솔 · 감사). 사람이 멈추려는 것을 통신 장애가 막으면 안 된다. Fleet 이 다시 붙으면 Solution 이 `ShutdownFleet` 을 다시 보낸다 | 409 로 거절하고 `Running` 을 유지한다 |
| S5 | GRACEFUL 이 끝나지 않을 때(막힌 미션) | **기한을 두지 않는다.** `Stopping` 동안 막는 미션을 보이고, 사람이 그 미션을 취소한다. 시뮬레이션은 IMMEDIATE 로 다시 정지할 수 있다 — W2-c(예약 교체)와 같은 규율 | 기한이 지나면 남은 미션을 취소한다 |

`Stopping` 중인 솔루션이 묶인 Fleet 에 다른 솔루션을 시작하면 409(「이전 솔루션이 정지하는 중」)로 거절한다.

**Master 결정 (#216)** — S2 · S3 · S5 권고대로.
- **S1 = 관제 옵션** — 상위 시스템마다 원하는 처리가 달랐다(Master 현장 경험). GRACEFUL 에서 시작하지 않은 일을 ⓐ **취소하고 상위에 알린다**(기본) 또는 ⓑ **취소하지 않고 수행도 하지 않는다** — 관제가 오더를 쥐고 있다가 다음 솔루션이 시작하면(`InitFleet`) 이어서 수행한다. 새 주문은 두 경우 모두 `FleetNotReady` 로 거절한다. ⓑ 에서 쥐고 있는 오더도 상위의 취소 · 적재물 노출 기한은 그대로 적용된다.
- **S4 = 검토 요청** → 아래.

**S4 검토 — Fleet 이 응답하지 않는 상황을 별개 상태로 둘 것인가**
- 「정지 요청을 받았는가」(생명주기)와 「Fleet 에 닿는가」(관측)는 다른 축이다. 한 상태 칸에 섞으면 `Running` · `Stopping` · `Stopped` 마다 「응답 없음」 짝이 생긴다. 게다가 Fleet 이 죽는 때는 정지 순간만이 아니다 — **`Running` 중에 Fleet 이 응답하지 않는 경우**가 더 흔한데, 정지 전용 상태로는 그것을 보일 수 없다.
- 권고: **생명주기는 `Stopping` 에 머문다**(`Stopped` 로 넘어가지 않는다 — Fleet 이 아직 로봇을 움직이고 주문을 받고 있을 수 있으므로 `Stopped` 는 거짓 기록이다). **Fleet 연결은 별도 관측 축**으로 둔다(`응답함` / `응답 없음` + 마지막 응답 시각) — `Running` 중에도 같은 축으로 보인다. 정지 요청 자체는 막지 않는다(S4 원안의 이유 그대로). Fleet 이 다시 닿으면 Solution 이 `ShutdownFleet` 을 다시 보낸다.
- escape hatch: Fleet 이 영영 돌아오지 않는 경우(호스트 폐기 등) Administrator 가 「Fleet 확인 없이 정지 확정」으로 `Stopped` 로 넘길 수 있다(감사 기록).

**S4 보완 — 에이전트로 우회 (Master #216 제안)**

Solution 이 Fleet 에 직접 닿지 않을 때, Fleet 호스트의 에이전트가 본 프로세스 상태로 원인을 가른다. 에이전트는 이미 `Running` · `Stopped` · `Unreachable` · **`Unresponsive`(OS 에는 살아 있고 `Alive` 에 답하지 않음)** 를 가르고, `CONTROL_STOP`(`QuerySafety` 거부를 존중) · `CONTROL_FORCE_STOP`(pid 강제 종료)을 할 수 있다.

| Solution → Fleet 직접 | 에이전트가 본 Fleet | 판정 | 조치 |
| --- | --- | --- | --- |
| 응답함 | — | 정상 | `ShutdownFleet` |
| 응답 없음 | `Stopped` | Fleet 이 꺼져 있다 — 로봇을 움직이는 주체가 없다 | `Stopped` 로 확정(자동) |
| 응답 없음 | `Unresponsive` | Fleet 이 멈췄다(hang) | 콘솔에 「Fleet 멈춤」 + **사람이 강제 종료**(에이전트 `CONTROL_FORCE_STOP`) → `Stopped` |
| 응답 없음 | `Running` | Solution 과 Fleet 사이 경로만 끊겼다 | `Stopping` 유지 · 재시도. 사람이 에이전트 정지(`CONTROL_STOP` — Fleet 의 `QuerySafety` 가 일이 도는 동안 거부)를 고를 수 있다 |
| 응답 없음 | `Unreachable` · 모름 | 호스트째 알 수 없다 | `Stopping` 유지 · Administrator 「Fleet 확인 없이 정지 확정」 |

**전제 조건 (지금 없음)**
- **P1 — Solution 이 자기 Fleet 의 설치본을 안다.** 지금 Fleet 은 `FLEET_GRPC_URL` 환경 변수 하나로만 가리켜지고 설치본(`sw_instances`)과 이어져 있지 않다. B87(에이전트 패키지를 가리키는 기준 없음)과 같은 뿌리다.
- **P2 — Fleet 이 `ManagedSoftwareService` 를 구현한다.** `Alive` 가 없으면 에이전트가 띄운 Fleet 이 멈춰도 `Running` 으로 보인다(`Unresponsive` 판정 불가). `QuerySafety`(= 도는 미션 · 충전이 없을 때만 안전)가 있어야 에이전트 정지가 진행 중인 일을 끊지 않는다.

**Master 결정 (#216) — 둘로 나눈다.** ① 이번 = 정지 순서 본체(S1 옵션 · S2 · S3 · S5 · `Stopping` · 재전송 · Administrator 정지 확정). ② 다음 조각 = 에이전트 우회(위 판정표). ② 의 전제는 Master 계획으로 풀린다:
- Fleet 은 에이전트에게 **주기적으로 호스트 자원 사용량을 물어** 하트비트처럼 가져간다. Solution 도 에이전트와 주기적으로 주고받으므로, 양쪽 모두 **마지막 갱신 시각**을 안다.
- Solution 은 에이전트가 관리하는 SW 목록에 **관제 SW 를 넘겨준다** → Solution 이 어느 에이전트를 거쳐 관제가 연결돼 있는지 안다(P1).
- 참고(② 설계 때 맞출 것): 지금 계약은 방향이 반대다 — 에이전트가 관리 SW 에 `PushHostHealth` 로 민다(`managed_sw.proto`).

---

## 처리 결과

<!-- Master 권한자가 처리 후 기록 -->

- **A1 · A2 · A3 (#214)** — `43d54a46` · `d0b322c5` · `5d84302a`. 테스트로 실패를 먼저 확인한 뒤 고쳤다.
- **B1 (#215)** — `e4145213`. `FLEET_GRPC_ADDR` · `FLEET_HTTP_ADDR` 를 추가했다(기본값은 루프백 그대로). 잘못된 값을 주면 변수 이름을 담은 오류로 기동을 거절한다. 단위 테스트 3.
- **B2 (#215)** — `a266a8c6`. 로컬 스택에서 Solution 에는 `FLEET_GRPC_URL`, Fleet 에는 `FLEET_SOLUTION_SIGNAL_ADDR` 를 넣었고, mTLS 일 때는 양쪽에 클라이언트 인증서를 준다. mTLS 스택을 실제로 띄워 `POST /solutions/{id}/sync-fleet` 이 Fleet 까지 가는 것을 확인했다(`applied=true added=2`). Fleet→Solution 신호는 설정과 인증서까지만 확인했다. 제안의 「e2e 한 경로」는 Playwright e2e 가 Fleet 을 띄우지 않고 WS 를 가로채는 구조라서 넣지 않고, 로컬 스택 실행 확인으로 대신했다.
- 독립 리뷰 요청 = `members/sage/requests/REQ-001`.
- **Master 결정 (#215)**
  - **D1 채택** — 운영 중 작업양식 · 적재물 설정 변경도 Fleet 에 동기화한다. 옛 결정(「런타임 갱신은 후속」 · `design_decisions_sw_update_order.md` D1)의 후속이 이것이다.
  - **D2 = 번들 하나, 운반 수단 둘** — 단위는 ADR-020 Run Bundle(World Pack), 검증은 `world_pack_hash`. 파일은 **Solution 끼리**(익스포트 → 물리적으로 떨어진 시스템의 Solution 에 임포트), Solution → 자기 Fleet 은 **네트워크**. Fleet 이 파일만으로 도는 경로는 목표가 아니다.
  - **D3 채택(수정안)** — 채널을 capability 로 선언한다. `vda5050` · `conduit` 를 Fidelity 등급 채널 capability 로 카탈로그에 넣고, Fleet 은 선언된 채널 중 가장 풍부한 것으로 어댑터를 만든다. conduit 등급 능력은 `conduit` 를 선언한 로봇만 쓴다. `RobotConfig.capabilities` 가 이미 인계되므로 새 기준정보 칸 · proto 변경이 필요 없다. `CONDUIT_MQTT_ROBOTS` 는 개발용 오버라이드로만 남긴다.
  - **D4 채택** — OTA 이어받기는 기본 편의 기능이다.
  - **D5**
    - `SolutionService` — 지금 걷는다. 필요해지면 뜻이 분명한 이름으로 다시 만든다.
    - `SimulationService` — 걷고, MS-006 단계 C(ADR-070 「주행 시뮬레이터 기동 요청」 격차)에서 뜻이 분명한 이름으로 다시 만든다.
    - `ShutdownFleet` — **솔루션 정지 = 그 솔루션에 묶인 Fleet 을 내린다.** 시뮬레이션 솔루션이면 연결된 시뮬레이터(order-sim · 로봇 시뮬레이터)까지 순서대로 안전하게 내린다. Fleet SW 자체의 업데이트는 이 RPC 가 아니라 agent 의 `ManagedSoftwareService.QuerySafety`(ADR-048) 몫이다.
    - **정지 순서** — ① order-sim 시나리오 회수(새 주문 발행 중지) → ② `ShutdownFleet(mode)`(주문 접수 중지 → 진행 중인 일 정리 → 솔루션 해제 후 대기, 프로세스는 끝내지 않는다) → ③ 로봇 시뮬레이터 끄기(시뮬레이션일 때만). 라이브는 ② 만.
    - **정지 모드** — 라이브는 **무조건 GRACEFUL**(선택지 없음). 시뮬레이션은 GRACEFUL · IMMEDIATE 를 옵션으로 고른다. IMMEDIATE = **가장 빠르게 안전한 상태로 정지**(관제 E-Stop 과 같은 뜻 · 복귀 이동 없음).
    - 새 시뮬레이터 켜고 끄기 계약의 이름 = **`SimulatorSwitchService`**(`SwitchOn` · `SwitchOff` · `GetSwitch`) — MS-006 단계 C 에서 만든다.
    - `SubmitMission` · `CancelMission` · `GetMissionStatus` · `GetFleetStatus` — **gRPC 에서 걷고 Fleet 내부 함수는 그대로 쓴다.** 외부 입구는 오더 하나다. 관제의 미션 스위칭(재스케줄링)은 내부 함수 위에 얹는다 → 이월 B89.
- **상태** — D1 ~ D5 결정 완료. D5 정리 · D1 · D3 · D4 구현 완료. D2 는 C1 · C2 완료(아래), 남은 것 = D2 C3(경로 이탈 · 로봇 이동 · 크기 전달) · 정지 순서.
- **D5 정리 (#215)** — `solution.proto` · `simulation.proto` 삭제(`EnvironmentProfile` · `StopMode` 는 `fleet.proto` 로 · 값 · 필드 번호 그대로라 wire 호환), Fleet gRPC 의 `SubmitMission` · `CancelMission` · `GetFleetStatus` · `GetMissionStatus` 와 그 메시지 · 핸들러 제거(내부 `submit_mission` · `cancel_mission` · `Status` 명령은 유지). `interface_contract.md` §3.2 · §3.4 퇴역 안내 · ADR-017 포인터. `GetRunBundle` · `ListRunBundles`(TASK-054) · `FetchWorkInstructionPack` 은 이번 범위 밖이라 그대로 둔다.
- **D1 구현 (#215)** — `SyncFleet` 에 `job_templates` · `payloads` scope(ADR-039 Amendment 3). 작업양식 생성 · 수정 · 삭제 · 복원과 적재물 생성 · 수정 · 삭제가 running 솔루션에 재동기화하고, `sync-fleet` 수동 복구도 세 scope 를 다시 보낸다. Fleet 테스트 3(바뀐 세트 적용 · 같은 세트 no-op · Init 과 같은 경로). mTLS 로컬 스택에서 API 로 작업양식을 만들고 지우고 적재물 기한을 바꿨다 되돌려 Fleet 로그로 반영을 확인했다. 전 스위트 `PROBE_REQUIRE_DB=1` 그린(워크스페이스 2,522 · fleet serve 331 · agent serve 96, Solution DB 통합 193건 실제 실행).
- **D3 구현 (#215)** — 채널 capability `vda5050` · `conduit`(ADR-052 Amendment). conduit 등급 능력은 `conduit` 선언 로봇만, Fleet 은 roster 가 `conduit` 를 선언한 개체를 그 id 로 연결해 serial 로 등록(`CONDUIT_MQTT_ROBOTS` 는 개발용 오버라이드). 테스트 = 포트 3 · runtime 2 · serve 2. mTLS 로컬 스택에서 개체 선언 → Fleet 채널 개통 → 같은 id 의 conduit 로봇이 붙어 작업 할당 수신까지 확인. 전 스위트 그린(워크스페이스 2,527 · fleet serve 335).
- **D4 구현 (#215)** — `DownloadReleaseRequest.offset`(필드 4). Solution 은 그 바이트부터 보내고, 첫 청크는 여전히 전체 크기 · 해시 · 서명을 싣는다(끝을 넘으면 `OUT_OF_RANGE`). agent 는 끊긴 조각을 `staging/<id>.part` 에 두고 옆의 `<id>.hash` 로 어느 빌드의 조각인지 묶는다.
  - 같은 실행 안에서는 끊기면 백오프(1초부터 두 배 · 최대 30초)를 두고 이어받는다. 바이트를 받은 시도는 횟수를 되돌리고, 한 바이트도 못 받은 시도가 연속 5번이면 포기한다.
  - 링크가 포기한 조각은 남겨 두고 다음 `Stage` 명령이 이어받는다. 그 밖의 실패(서명 · 해시 · 디스크 · 불일치)는 조각을 지운다.
  - 해시가 조각 전체를 덮으므로 잘못 이어받으면 해시에서 걸린다. 그때는 처음부터 한 번 더 받는다(설치로 가지 않는다). 빌드가 다른 조각(해시 파일 불일치 · 끝을 넘는 offset)은 처음부터 받는다. 서명 검증은 그대로 전체를 받은 뒤다(ADR-047).
  - 테스트 = Solution 실물 offset 1(DB) · agent 각본 서버 4 · store 1. 변이 3종(이어받기 끄기 · 링크 실패에도 조각 삭제 · 해시 실패 재시작 끄기)을 각각 해당 테스트가 잡는 것을 확인했다. TASK-064 판단 ⓑ 의 「이어받기는 하지 않는다」를 뒤집는다.
- **D2 구현 (#215 · 진행 중)** — 설계 = 위 「D2 구현 설계안」 · ADR-039 Amendment 4.
  - **C1** `ae2ffbd8` — `InitFleet.world_pack` 에 승격 월드. Solution 은 저장된 팩을 다시 만들어 해시가 재현되는지 확인(`world_packs::pack_for` · 소수 좌표 포함 DB 테스트)하고, 보내기 전에 크기를 64 MiB 한도(`probe_proto::fleet::MAX_MESSAGE_BYTES`)와 대조해 넘으면 부분별 크기를 담아 거절. Fleet 은 수신 한도 64 MiB · 해시를 다시 계산해 불일치면 아무것도 적용하지 않고 `INVALID_ARGUMENT` · 부팅 월드와 같은 설치 경로(`world_install`).
  - **C2** `49a387d8` · `74a54e2d` — 예약 교체. 새 미션 시작 · 새 충전 주기 중단, 시작한 미션(작업 하나라도 `Pending` 을 벗어난 것)과 충전은 소진, 예약 중 주문은 예약된 월드로 판정, tick 시작에서 교체, 새 월드에 목적지가 없는 대기 미션은 취소, 지금 월드를 다시 요청하면 예약 철회. HTTP `GET /world`(상태 · 막는 미션 · 충전 로봇) · `POST /world/withdraw`(Administrator). 테스트 = 코어 5 · 런타임 3 · serve 2 · HTTP 2, 게이트 셋(할당 · 충전 · 접수 판정)은 변이로 확인.
  - **실행 확인(mTLS 스택)**: order-sim 이 주문을 넣는 중에 라이브 솔루션을 다시 시작 → C1 때는 `FAILED_PRECONDITION`(92 미션 · 1 충전), C2 뒤에는 `InitFleet reserved its world`(시작한 미션 26) — **30초 동안 26 → 25 로만 줄었다.** 「시작한 미션」 26건이 실제로 진행 중인지, 멈춘 채 남은 것인지(B82 미션 누적과 같은 축일 수 있다) 다음 세션에서 먼저 가린다. 이 판별이 W2-c(막는 미션 표시 · 철회)의 실효를 정한다.
  - **막힘 판별 (#216)** — 시작한 미션 26건 가운데 23건은 **지금 없는 로봇에 결속된 복원 미션**이었다(로컬 스택의 스텁 로봇은 기동마다 새 id). 2건은 결속 없는 진행 중 미션(full-fidelity 로봇 결속은 저장하지 않는다). 실제로 진행 중인 것은 약 3건. **Master 결정 = 되찾지 않은 복원 작업은 실패 처리** → ADR-051 Amendment 1(`032b86af` · 유예 sim 60초 `FLEET_RECOVERY_CLAIM_S`). 재실측: 솔루션 재시작 → 예약 → **약 37초 만에 교체 완료**, 새 월드에서 작업 · 주문 완료. 로컬 스택 전체 기동은 저장소를 비운다(`47599725` · order-sim 번호와 스텁 id 가 새로 시작하므로 `DuplicateOrder` 가 났다).
  - **C3a (#216)** `08d6b081` · `eba6a8a2` — `RobotConfig.width_mm` · `depth_mm`(필드 6 · 7, 0 = 미입력, 로스터 해시에 포함). 상시 판정 `off_graph`(관제 판정 · 경고 · 저절로 풀림) + 할당 · 충전 시작 제외. 허용 = 긴 변 × 1.5(`FLEET_OFF_GRAPH_SIZE_FACTOR`), 크기 미입력 = 1.0 m(`FLEET_OFF_GRAPH_TOLERANCE_M`) · 기동 로그에 크기 없는 모델. 위치를 확인하지 않은 로봇은 판정하지 않는다. 거리 = `RouteGraph::distance_to_network`(노드 · 직선 링크).
  - **C3b (#216)** — 예약 중 한가한 로봇이 새 경로망에서 허용 거리 밖이면, 옛 월드 경로로 가장 가까운 **공통 노드(새 경로망 위에 서 있는 옛 월드 노드)** 가 이동 한도(10 m · `FLEET_WORLD_SWAP_PARK_LIMIT_M`) 안일 때 그리로 보내고 교체는 도착을 기다린다(`GET /world` 의 `parking_robots`). 한도 밖이면 옮기지 않고 교체를 막지 않으며, 교체 뒤 `off_graph` 가 받는다. 이동 중인 로봇은 다른 일 · 충전을 받지 않는다.
  - **남은 것** — 콘솔 표시(예약 상태 · 막는 항목 · 철회 버튼 · `off_graph` 알람 문구)는 디자인 요청이 필요하다.
- **D5 정지 순서 (#216)** — 설계 = 위 「D5 정지 순서 구현 설계안」 · ADR-070 Amendment 3. 첫 조각(본체) 구현:
  - Fleet: `ShutdownFleet(fleet_id = 솔루션, mode)` 가 루프를 끝내지 않고 Draining → Released. 응답에 `released` · `blocking_missions`(필드 4 · 5). 해제 = 로스터 회수 + `FleetReleased` 신호(`fleet_signal.proto`). `FLEET_STOP_UNSTARTED = cancel | hold`. IMMEDIATE = 전 미션 취소 + 비상정지 방송. `InitFleet` 은 Draining 이면 거절, 적용을 마친 뒤 접수를 연다. 명령 채널이 닫히면 루프가 끝난다(프로세스 종료 정리 경로 유지).
  - Solution: `Stopping` 상태 · 정지 본문 `{"mode": "graceful" | "immediate"}`(라이브 `immediate` = 422) · 10초 재확인 작업자(`solution_stop`) · `FleetReleased` 처리 · `POST /solutions/{id}/confirm-stop`(Administrator · 감사) · `Stopping` 동안 삭제 · 프로필 · 승격 거절 · 관제가 연결된 경우 다른 솔루션 시작 거절.
  - 콘솔: 상태 「정지 중」 · 정지 중 시작 버튼 비활성 + 이유 · 토스트 「솔루션 정지를 요청했습니다」. 모드 선택 · 정지 확정 버튼 · 막는 미션 표시는 디자인 요청.
  - 실측(mTLS 스택): 라이브 정지 → `Stopping` → 미시작 미션 3건 취소 · 상위 통보 → 약 10초 뒤 해제 → 신호 7 ms 뒤 `Stopped` · 정지 동안 주문 4건 `FleetNotReady` · 재시작 → `InitFleet installed its world` → 작업 재개. 첫 실측에서 재개가 적용보다 먼저여서 옛 월드로 주문이 들어온 경합을 발견하고 순서를 고쳤다.
  - 다음 조각 = 에이전트 우회(위 「S4 보완」 판정표 · P1 · P2).
  - 독립 리뷰 요청 = `members/sage/requests/REQ-004`.
