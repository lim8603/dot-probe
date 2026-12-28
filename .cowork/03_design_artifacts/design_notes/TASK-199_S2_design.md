# TASK-199 S2 설계 — 연결 끊김 · 액터 죽음 (H9)

> #237 · 근거 = [TASK-199.md](../../04_implementation/tasks/TASK-199.md) §2 S2 · 감사 H9 · ADR-015 §1 · §4 · §11 · ADR-055 D3 · ADR-033 ⑥ · ADR-052
> Master #237: **판정 시간 기본 10 s · 옵션 · 관제 설정 화면에서 변경**.

## 1. 지금의 구멍 (실사 #237)

| 자리 | 지금 | 결과 |
|---|---|---|
| 마지막 보고 시각 | Fleet 어디에도 없다. 액터는 새 보고가 없어도 40 ms 마다 같은 스냅샷을 다시 올린다(`runtime.rs` poll) | 「보고 나이」를 잴 재료가 없다 |
| `Offline` | `!snapshot.reported` 일 때만(「한 번도 보고 안 함」). `reported` 를 되돌리는 코드 0 | 한 번 보고한 로봇은 끊겨도 Ready · `is_available()` 참 · 작업이 계속 할당된다 |
| `SafetyKind::ConnectionLost` | 정의만 · 발행자 0. `fast_path_loop` 는 kind 와 무관하게 **함대 전체 EmergencyStop** | 그대로 보내면 한 대 끊김에 전 함대가 선다 |
| `robot_comms_lost` | 문서(ADR-055)에만 · 코드 · 로케일 0 | 알람이 없다 |
| conduit 로봇 보고 | **바뀔 때만**(retained). 서 있는 로봇은 아무것도 안 보낸다 · LWT 0 · 허브는 접속 끊김을 모른다 · gRPC 는 `WatchStream`(바뀔 때만) · stub 만 40 ms | 보고 나이만으로 판정하면 **멀쩡히 서 있는 로봇이 10 s 뒤 Offline** |
| 액터 panic | `JoinHandle` 을 shutdown 때만 본다 · 재시작 없음 | 액터가 죽어도 watch 의 마지막 값이 계속 읽힌다 |
| 닫힌 채널로 보낸 명령 | dispatch `Closed => continue` · cancel `let _ =` · 교통은 Timeout 만 셈 | 조용히 버려진다 |
| 판정 시간 옵션 | 없음. 현장 옵션(`policy_json`)은 draft 에서만 편집 · 운영 중 Fleet 으로 가는 경로 없음(B12) · 화면은 날 JSON | — |
| 〔곁가지〕 보존 설정 | 관제 호스트 로컬 파일 `retention_config.json` | 이중화 짝에서 백업으로 넘어가면 백업 호스트의 값으로 바뀐다 |

## 2. 구조

```mermaid
flowchart LR
  subgraph Robot[conduit 로봇]
    rb[상태 발행<br/>바뀔 때 + 1 s 마다]
  end
  subgraph Fleet
    adp[conduit 어댑터<br/>MQTT · 허브 · gRPC]
    actor[Robot Session Actor<br/>last_report: Instant]
    core[FleetCore 틱<br/>detect_comms_lost]
    cfg[관제 설정<br/>offline_after = 10 s]
    sup[액터 감시<br/>panic → 그 로봇만 재시작]
    db[(관제 DB<br/>짝이 복제)]
  end
  console[콘솔 관제 뷰<br/>기어 = 관제 설정]
  rb -- RobotState --> adp --> actor
  actor -- "RobotReport + 보고 나이" --> core
  cfg --> core
  core -- "Offline · robot_comms_lost(Control 알람)" --> console
  console -- "PUT /config/…" --> cfg --> db
  sup -. 감시 .-> actor
```

```mermaid
sequenceDiagram
  participant R as 로봇
  participant A as 액터
  participant C as FleetCore 틱
  R->>A: RobotState (바뀔 때 + 1 s 마다)
  A->>A: try_recv Ok → last_report = now (Instant)
  Note over R,A: 통신 끊김
  loop 매 틱
    A->>C: RobotReport { age = now - last_report }
    C->>C: age ≥ offline_after(10 s)?
  end
  C->>C: Offline · 할당 제외 · robot_comms_lost 올림
  C->>C: 든 작업 = 결속 대기(ADR-033 ⑥) · 비상정지 아님
  R->>A: RobotState (다시 붙음)
  C->>C: Offline 해제 · 알람 내림 · 재접속 대조(ADR-051)
```

## 3. 조각

| # | 할 일 | 비고 |
|---|---|---|
| 1 | **박동** — conduit 로봇이 바뀔 때에 더해 1 s 마다 상태를 다시 보낸다(MQTT · gRPC 둘 다) | 계약 변경 → ADR-052 Am.3. 판정 하한 = 박동 × 3 = 3 s |
| 2 | **보고 나이** — 액터가 `try_recv` 가 실제로 받은 때만 `last_report`(Instant) 갱신 · 채널이 끊기면(`Disconnected`) 즉시 나이 무한대 | 단조 시계(벽시계 금지) |
| 3 | **판정** — 틱이 `age ≥ offline_after` 면 Offline · `is_available()` 거짓 · Control 상시 알람 `robot_comms_lost`(`detect_off_graph` 와 같은 꼴) · 다시 붙으면 해제 | `safety_tx` 를 쓰지 않는다(함대 전체 정지 방지) |
| 4 | **든 작업** — 끊긴 로봇의 작업은 결속 대기로 둔다(다른 로봇에 다시 주지 않는다 · ADR-033 ⑥) | 짐을 든 로봇 = 오더 유실 금지 |
| 5 | **액터 감시** — `JoinHandle` 이 panic 으로 끝나면 그 로봇 액터만 다시 띄운다 · 알람 | ADR-015 §4 |
| 6 | **닫힌 채널** — dispatch · cancel · 교통 전달이 닫힌 채널을 만나면 실패로 돌려준다(경고 로그 + 다음 틱 재시도 대상) | S1 의 교통 재전송 꼴 |
| 7 | **옵션 · 화면** — §4 결정에 따라 | |
| 8 | **드릴** — 허브 + MQTT 로봇: 로봇을 끊으면 10 s 뒤 Offline · 알람 · 할당 제외 · 다시 붙으면 해제 · 서 있는 로봇은 Offline 이 안 된다 · 값을 3 s 로 바꾸면 3 s | 옛 코드 실패 확인 |

## 4. 옵션을 둘 자리 (Master 결정 #237 = A · 화면은 기존 관용구로 바로)

| | A. 관제 설정 (권고) | B. 솔루션 현장 옵션 |
|---|---|---|
| 저장 | 관제 DB(짝이 동기 복제 → 전환 뒤에도 같은 값) · DB 없는 개발 모드는 기본값 | Solution `solutions.policy_json` |
| 편집 | 관제 뷰 기어 다이얼로그(지금 보존 설정)에 「통신」 칸 · Fleet REST `/config/…` · Administrator 이상 | live 정책 편집 API 신설(지금 draft 전용) + 폼 화면 |
| 반영 | 재시작 없이 다음 틱 | `SyncFleet` 정책 scope(B12) 신설 |
| 맞는 점 | 현장 네트워크의 성질이지 솔루션 버전의 성질이 아니다 · 「live 솔루션은 움직이지 않는다」를 깨지 않는다 · 보존 설정과 한 채널 | 현장 옵션이 한 문서에 모인다 |
| 곁가지 | 보존 설정도 같은 저장소로 옮기면 짝 전환 문제가 함께 풀린다 | — |
