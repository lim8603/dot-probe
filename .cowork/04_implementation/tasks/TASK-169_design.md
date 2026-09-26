# TASK-169 설계 — 예외 대기 · 짐 위치 · 사람 종결 (PROP-007 구현)

> **문서 역할:** TASK-169 의 작업 설계 파일(#217). 근거 = [PROP-007](../../members/lim8603/proposals/PROP-007_payload_exception_resolution.md) · [ADR-035](../../03_design_artifacts/adrs/ADR-035_Payload_Presence_Determination.md) · [TASK-169](TASK-169.md).
> 코드 사실은 HEAD `5a779487` 실사(#217)다. 줄 번호는 그 시점 기준이다.
> **Master 확정(#217)**: Q1 ⓐ · Q2 · Q3 재판단안 전부 동의 — 아래 본문에 반영했다.

## 최상위 원칙 — 오더를 잃지 않는다 (Master #217)

> *"중요한 건 오더를 잃어버리지만 않으면 돼. 잃어버리는 게 가장 큰 문제거든. 오더는 왔는데 DB 든 메모리든 삭제돼서 응답 안 하거나 왔는지도 모르게 되거나 — 상위 시스템과 계약(신뢰) 위반이거든."*

- 받은 오더는 **반드시 보고로 닫힌다.** 예외 대기는 「끝내지 않되 잃지도 않는」 상태다.
- 기본값 · 원장 정리 · 재시작 복구는 **「이 경로에서 오더가 보고 없이 사라지는가」로 먼저 판정**한다. 사라지면 기본값이 될 수 없다.
- 이 원칙이 실사 F11 을 범위 안으로 끌어온다(§8 S0).

---

## 0. 실사가 PROP-007 에 더한 것

| # | 사실 | 설계에 주는 뜻 |
|---|---|---|
| F1 | **태스크 실패 한 번이면 주문이 끝난다.** `finish_tick` 이 태스크 하나라도 `Failed` 면 미션을 실패로 닫고, 결속을 풀고, 주문을 `Failed` 로 보고한다 | 경로마다 막지 않는다. **미션이 끝나는 한 곳**에서 가른다 |
| F2 | **비상정지가 차량 전체로 퍼진다.** 한 로봇의 E-stop → 모든 로봇에 `EmergencyStop` → 진행 중 태스크 전부 `TaskFailed` → 진행 중 주문 전부 `Failed` | PROP-007 목록에 없던 가장 큰 경로. 예외 대기가 이것을 「비상정지가 풀리면 재개」로 바꾼다 |
| F3 | **circuit breaker 는 풀리는 길이 없다.** 해제는 `TaskCompleted` 한 곳뿐인데 trip 된 로봇은 작업을 못 받는다. 운영자 취소 · E-stop 도 실패 횟수를 올린다 | 재개가 breaker 를 풀어야 한다. E-stop · 취소는 로봇 탓이 아니므로 세지 않는다 |
| F4 | **기본 운반 주문 = navigate 둘**(출발 포트 → 도착 포트). 적재 · 하역 태스크가 없다(상위가 단계를 지정한 주문에만 `pick` · `drop`) | 짐 판단은 「첫 구간이 끝났는가」로 선다. 「인계 도중」은 기본 운반에서 구분할 수 없다 |
| F5 | **충전이 미션 결속을 보지 않는다.** 구간 사이(현재 태스크 없음)에 짐을 든 로봇도 SoC 가 낮으면 충전하러 간다 | 곁가지 결함 — 이번에 고친다 |
| F6 | **운영자 미션 취소는 생산 경로에 호출자가 없다.** 불리면 주문이 `Cancelled` 가 아니라 `Failed` 로 나간다 | 사람 종결이 그 자리를 대신한다 |
| F7 | **예외 대기 미션이 「진행 중」으로 남으면** 월드 교체와 GRACEFUL 정지를 무기한 막는다 | §5 에서 정한다 |
| F8 | Fleet 에 **감사 저장소가 없다**(Solution 에만 `audit_log`). REST 핸들러는 JWT 의 `sub` · `role` 을 안다 | 누가 종결했는지는 Fleet 이벤트로 남긴다(§4) |
| F9 | 현장 옵션을 둘 자리 = env(선례 `FLEET_STOP_UNSTARTED`) 또는 `InitFleet.policy_json`(Solution 에 칸이 있고 **아무도 읽지 않는다** = 이월 B12 `policy`) | §6 |
| **F11** | **재시작 복구의 기본값이 무영속(`UpstreamResubmit`)이다.** `FLEET_PERSIST_PATH` 가 없으면 Fleet 재시작 때 주문 · 미션이 **보고 없이 사라진다** — 상위는 다시 보내야 하는지도 모른다. ADR-051 D1 은 기본값을 「무영속 권고 · 확정은 Master」로 남겼고 확정된 적이 없다. 영속을 켜면 매 틱 원장 전체를 틱 스레드에서 동기 저장하고, 끝난 미션을 지우지 않아 크기가 끝없이 는다(이월 B82) | **최상위 원칙 위반.** 기본값 = 영속(ADR-051 D1 확정) + 저장 비용 · 원장 정리를 함께(§8 S0) |
| F10 | 상위 보고에 위치 칸이 없다. 포트 타입은 `#[non_exhaustive]` · proto3 라 **필드 추가는 비파괴**. 상태값 추가는 `serve.rs` 가 모르는 값을 `ORDER_FAILED` 로 보내는 폴백과 order-sim 의 exhaustive match 를 함께 고쳐야 한다 | P5 기본값(알리지 않음)은 **보고를 안 보내는 것만으로 성립**한다 |

---

## 1. 구성

```mermaid
flowchart LR
  subgraph Fleet["Fleet (FleetCore)"]
    FT["finish_tick / cancel_mission<br/>미션이 끝나는 한 곳"]
    PJ["짐 판단<br/>PayloadJudgement<br/>(태스크 진행으로 추론 · 근거 L3)"]
    EH["예외 대기<br/>Mission.hold = cause + 짐 판단"]
    LK["짐 잠금 집합<br/>(off_graph 와 같은 core 소유)"]
    RS["재개 판정<br/>원인 해소 감시"]
    ST["사람 종결<br/>settle(outcome, place)"]
    RP["상위 보고<br/>+ payload_location"]
    EV["이벤트 레인<br/>PayloadHeld / Resumed / Settled<br/>(sub · role)"]
  end
  Robot["로봇 보고<br/>fault · mode · 알람 · E-stop"] --> RS
  FT -->|"결속 로봇 있음"| PJ
  PJ -->|"없음(출발지)"| RP
  PJ -->|"있음 · 모름"| EH
  EH --> LK
  LK -.->|"제외"| SCH["할당 · 충전 · 교체 전 이동"]
  RS -->|"원인 풀림 + 확인(옵션)"| EH
  EH -->|"재개 = 같은 로봇 · 짐 그대로"| SCH
  Console["콘솔<br/>예외 대기 목록 · 정리 다이얼로그 · 재개"] -->|"REST + JWT"| ST
  Console -->|"재개 확인"| RS
  ST --> RP
  ST --> EV
  EH --> EV
  RP --> Host["상위 (MES · order-sim)"]
```

- **판단은 한 곳** — 미션이 실패 · 취소로 끝나려는 순간 결속 로봇이 있으면 짐을 판단한다. 경로(태스크 실패 · breaker · 기한 · 상위 취소 · 복원 미회수 · 정지 IMMEDIATE · 비상정지)는 **원인(cause)** 으로만 남는다.
- **잠금은 원장의 사실** — 로봇 보고층(`is_available`)이 아니라 FleetCore 가 소유한다(`off_graph` 와 같은 모양). 할당 · 충전 · 교체 전 이동에서 뺀다. **그 미션 자신의 재개는 막지 않는다**(TASK-169 ④ 회수 예외).

---

## 2. 주문 · 미션 상태

```mermaid
stateDiagram-v2
  [*] --> 진행
  진행 --> 완료: 마지막 구간 끝
  진행 --> 자동종결: 실패·취소 + 짐 없음(첫 구간 전)
  진행 --> 예외대기: 실패·취소 + 짐 있음/모름
  state 예외대기 {
    [*] --> 원인대기
    원인대기 --> 재개확인대기: 원인이 풀림 · 근거 < 최저 등급
    원인대기 --> 재개: 원인이 풀림 · 근거 ≥ 최저 등급
    재개확인대기 --> 재개: 콘솔 「짐 그대로 → 재개」
  }
  재개 --> 진행: 같은 로봇이 실패한 태스크부터
  예외대기 --> 사람종결: 콘솔 정리 (결과 + 위치)
  예외대기 --> 진행: 콘솔 「다시 운반」(새 도착지)
  사람종결 --> [*]: 종결 보고 + 짐 최종 위치
  자동종결 --> [*]: 종결 보고 + 짐 위치(출발지)
  완료 --> [*]: 완료 보고 + 짐 위치(도착지)
```

**짐 판단 (지금 데이터로 · 근거 = L3 추론)**

| 미션 진행 | 판단 | 짐 위치 |
|---|---|---|
| 첫 구간(출발 포트로 가는 navigate)이 끝나지 않음 | 없음 | 출발 포트 |
| 첫 구간 끝 · 둘째 구간 시작 전(로봇이 출발 포트에 서 있음) | **모름** — 싣는 중일 수 있다 | 모름(로봇 · 출발 포트 중 하나) |
| 둘째 구간 진행 중 | 있음(추론) | 로봇 위 + 로봇이 선 노드 |
| 지정 단계 주문의 `pick` · `drop` 진행 중 | 모름 | 모름 |

**원인과 재개 조건**

| 원인 | 재개 조건 (자동 감시) | 조건이 안 서면 |
|---|---|---|
| 태스크 실패 · 로봇 고장 | 로봇 fault 해소 + 자동 모드 | 사람 종결 |
| 비상정지(전체 · 개별) | E-stop 해제 + fault 해소 + 자동 모드 | 사람 종결 |
| circuit breaker | 없음 — 사람이 재개를 누르면 breaker 도 풀린다 | 사람 종결 |
| 복원 미회수(ADR-051 Am.1) | 그 로봇이 돌아와 미션을 보고(늦게 되찾음 — 신설) | 사람 종결 |
| 정지 IMMEDIATE | 다음 솔루션 기동 + E-stop 해제 | 사람 종결 |
| 상위 취소 · 기한 초과 · 운영자 취소 | 없음 — 일을 원하지 않는다 | 사람 종결(또는 「다시 운반」으로 반납) |

- 「재개」 = 실패한 태스크를 다시 `Pending` 으로(이미 있는 `Failed → Assigned` 전이) · 결속 유지 · `allocate_pinned` 가 같은 로봇에 준다.
- 재개 여부는 **ADR-035 「사실로 인정할 최저 등급」 축 하나**가 정한다(Master #217 — PROP-007 재개 확인 옵션과 같은 축이다). 「짐이 그대로 있다」는 판단의 근거가 최저 등급 이상이면 자동 재개, 미만이면 「재개 확인 대기」 → 콘솔에서 한 번. **기본 L2** = 센서 없는 현장(L3)은 확인 대기(PROP-007 기본과 같다) · L3 허용 = 자동 재개 · L1 센서 = 등급 충족으로 자동. 1차에는 L1 · L2 보고 경로가 없으므로 등급 비교만 세운다. 설비 단위 덮어쓰기는 설비 선언(L2)이 생길 때.
- **「첫 구간 전 = 짐 없음」은 등급과 무관**하다 — 출발 포트에 간 적이 없으면 인계가 일어날 수 없다. 자동 종결.
- 원인 · 종결 사유는 **`EndReason` 코드 하나**로 쓴다(§3-b) — 예외 대기의 원인과 상위 보고의 사유가 같은 값이다.

---

## 3. 사람 종결 (정리 다이얼로그)

| 콘솔 선택 | 상위 보고 | 짐 최종 위치 | 로봇 |
|---|---|---|---|
| 목적지로 전달됨(사람이 가져감) | **`COMPLETED`**(Master #217 Q1 — 위치 칸을 모르는 MES 도 옳은 물리 상태를 본다) · 사유 = 사람 정리 | 도착 포트 | 잠금 해제 |
| 출발지로 되돌림 | 원래 종결 상태 | 출발 포트 | 잠금 해제 |
| 다른 위치(지정) | 원래 종결 상태 | 지정 위치(포트 > 설비 > 자유 글) | 잠금 해제 |
| 모름으로 종결 | 원래 종결 상태 | 모름 | 잠금 해제 |
| 다시 운반(관제) | 보고 없음(진행 계속) | — | 남은 구간을 새 도착지로 바꿔 같은 로봇이 이어 간다 → 정상 완료 흐름 |
| (상위 취소가 보류 중 주문에 옴) | 취소됨 | 모름(상위가 처리) | 잠금 해제 |

「원래 종결 상태」 = 예외 대기로 들어올 때 보류해 둔 것(태스크 실패 → `Failed` · 상위 취소 → `Cancelled` · 기한 → `DeadlineExceeded`).

### 3-b. 끝난 주문의 세 사실 — 세 칸 (Master #217 Q2)

| 사실 | 칸 | 값 |
|---|---|---|
| **왜** 끝났나 | **`EndReason` 신설** (상위 보고 · 이벤트 레인 · 예외 대기 원인) | 상위 취소 · 기한 초과 · 운영자 취소 · 로봇 태스크 실패 · 비상정지 · breaker · 복원 미회수 · 솔루션 정지 · 월드 교체 · 사람 정리 · … (`#[non_exhaustive]`) |
| **언제** 끝났나 | `CancelKind` 그대로 | 배차 전 / 배차 뒤 — 단계는 늘 안다, `Unknown` 불필요 |
| 짐은 **어디** | **`payload_location` 신설** | 출발 포트 · 로봇 위 + 노드 · 도착 포트 · 지정 위치(포트 > 설비 > 자유 글) · 모름 |

- 지금 사유는 자유 글 `error_message` 뿐이라 집계가 안 된다. `EndReason` 이 사유 통계의 원천이다 — **원장(끝난 주문 기록)** 에서 사유 × 단계 × 짐 위치를 교차 집계한다(「비상정지 뒤 재개된 건수」 · 「breaker 로 사람이 정리한 건수」 포함). 이력 싱크는 밀리면 버리므로 통계 원천이 될 수 없다 — 이벤트 레인은 타임라인 표시용(#217 PROP-005 논의).
- ADR-035 승인 3(`CancelKind::Unknown`)은 한 칸에 단계와 짐을 섞는 것이었다 → 짐은 위치 칸 · 사유는 사유 코드로 정정.

---

## 4. 시퀀스 — 비상정지로 멈췄다가 재개 / 사람이 정리

```mermaid
sequenceDiagram
  participant R as 로봇 (짐 실음)
  participant F as Fleet
  participant C as 콘솔 (JWT)
  participant H as 상위
  R->>F: TaskFailed (E-stop)
  F->>F: 미션 끝내려는 순간 — 결속 로봇 있음 · 둘째 구간 중 → 짐 있음
  F->>F: 미션 = 예외대기(cause=EStop) · 로봇 잠금 · 이벤트 PayloadHeld
  Note over F,H: 기본(옵션 ⓑ) — 상위에는 보내지 않는다. 상위는 PROCESSING 을 본다
  R->>F: E-stop 해제 · fault 없음 · 자동 모드
  F->>F: 원인 풀림 → 근거 L3 < 최저 등급 L2 → 재개확인대기
  alt 짐 그대로
    C->>F: POST /orders/{id}/resume (sub)
    F->>F: 실패 태스크 → Pending · breaker 초기화 · 이벤트 PayloadResumed(sub)
    F->>R: 같은 로봇에 이어서 할당
    R->>F: 도착
    F->>H: COMPLETED + payload_location = 도착 포트
  else 작업자가 짐을 가져감
    C->>F: POST /orders/{id}/settle {outcome, place} (sub)
    F->>F: 이벤트 PayloadSettled(sub, outcome, place) · 로봇 잠금 해제
    F->>H: 종결 상태(목적지로 전달 = COMPLETED) + end_reason + payload_location
  end
```

**누가 했는지** — Fleet 이벤트 레인(되감기 · 타임라인이 이미 읽는 곳)에 `sub` · `role` 과 함께 남긴다. Solution `audit_log` 는 Solution API 의 기록이고 콘솔은 이 조작을 Fleet 에 직접 보낸다(주문 제출 `POST /orders` 와 같은 길). 권한 = 운반 · 이동과 같은 operator 이상.

---

## 5. 정지 · 월드 교체와의 관계 (F7 · Master #217 Q3)

- **짐 잠금은 물리적 사실이다** — 솔루션이 바뀌어도 로봇 위의 짐은 그대로다. 잠금과 예외 대기는 솔루션 정지 · 교체를 넘어 남는다.
- **정지 때 예외 대기 = 옵션**(미시작 작업의 `FLEET_STOP_UNSTARTED` 「쥐고 다음 솔루션」과 같은 기계):

| 값 | 동작 |
|---|---|
| **승계 (기본)** | 정지는 기다리지 않는다. 다음 솔루션이 그 주문을 이어받아 재개 · 정리한다. 상위 보고는 같은 Fleet 호스트 큐로 계속 나간다 |
| 대기 | 정리될 때까지 `Stopping`. 콘솔 「막는 미션」에 뜬다 · Administrator 정지 확정(ADR-070 Am.3 S4)도 쓸 수 있고 그때도 잠금은 남는다 |

  기본이 승계인 이유 = 라이브 솔루션은 GRACEFUL 고정이라, 대기가 기본이면 사람이 정리할 때까지 솔루션 전환이 무기한 멈춘다.
- **IMMEDIATE** — 옵션과 무관하게 늘 승계.
- **월드 교체도 같은 규칙** — 교체는 예외 대기를 기다리지 않는다. 예외 대기 로봇은 교체 전 이동 대상이 아니다. 새 월드에 그 주문의 목적지와 로봇 위치가 있으면 재개 가능, 없으면 정리만(짐이 있으므로 자동 취소하지 않는다 — 대기 미션 취소 규칙의 예외).

---

## 6. 현장 옵션 (F9)

| 옵션 | 값 | 기본 | 근거 |
|---|---|---|---|
| 사실로 인정할 최저 등급 (= 재개 확인) | L1 · L2 · L3 | **L2** — 센서 없으면 재개 확인 대기 | ADR-035 ⑦ · PROP-007 재개 확인 (Master #217: 같은 축) |
| 예외 상태 상위 보고 | 알리지 않음 / `ORDER_EXCEPTION` 으로 알림 | 알리지 않음 | PROP-007 Q3 |
| 정지 때 예외 대기 | 승계 / 대기 | 승계 | §5 (Master #217 Q3) |

자리 = **`InitFleet.policy_json`**(Solution 이 이미 저장하는 칸 · 지금 빈 문자열을 보낸다) — 현장 성질이므로 솔루션 정책이다(ADR-035 옵션 4 판정과 같다). 이 옵션들이 `policy_json` 의 첫 소비자가 되어 이월 **B12 `policy`** 를 푼다. 모르는 키는 무시 · 없으면 기본값. 「정지 때 예외 대기」는 정지하는 솔루션의 정책을 따른다.

---

## 7. ADR-035 나머지 재논의 (Master #216 Q4 → #217 확정)

| 축 | ADR-035(#125) | 결정(#217) | 이유 |
|---|---|---|---|
| 3값 + 근거 등급 + 관측 시각 | 채택 | **유지** | `Unknown` 이 곧 「예외 대기로 간다」의 근거다. 근거 등급은 보고 · 화면에 싣는다(1차는 전부 L3) |
| 증거 사다리 L1 · L2 · L2h · L3 | 채택 | **유지 · 배선은 후속**(L1 = 첫 실어댑터 B2 · L2 = 설비 연동 · L2h = 로봇 UI) | 더 높은 층이 오면 판단이 정확해질 뿐 흐름은 같다 |
| 최저 등급 정책 축(기본 L2 · 설비 덮어쓰기) | 승인 1 · 2 | **유지 — PROP-007 재개 확인 옵션과 하나로 합친다** | 「L3 만으로 짐이 그대로라고 믿고 재개해도 되나」 = 「L3 를 사실로 인정하나」. 기본값도 일치(L2 = 확인 대기). ⑦ 의 확인 큐 = 예외 대기 목록 |
| `CancelKind::Unknown` 추가 | 승인 3 | **정정 — 추가하지 않는다** | `CancelKind` 는 사유도 짐도 아닌 「배차 전 / 뒤」 단계다. 짐은 `payload_location` · 사유는 `EndReason` — 세 사실을 세 칸으로(§3-b) |
| 판정 단위 (로봇 × 설비) · 이송 개시 pin | 채택 | **유지 · 후속** | L2 가 올 때 의미가 생긴다 |
| 신원 축 | 별개 · 선택 | **유지 · 보류** | 오더가 짐 종류만 나르고 개체 id 자리가 없다. 트리거 = 신원 추적 현장 |
| 모션 프로파일 연결(3-b) | 화면보다 먼저 | **유지 · 후속** | 적재 판정 L1 이 먼저 와야 의미가 있다 |
| 기본 운반의 완료 = 도착(하역 확인 없음) | ③ 「가장 위험한 거짓말」 | **기록만** | 지금 하역은 설비가 한다는 모드 A 가정이다. L2 설비 연동 때 푼다 |

ADR-035 는 **Amendment 1**(PROP-007 흐름 편입 · 최저 등급 축 = 재개 판정 · `CancelKind::Unknown` → 세 칸 정정)로 개정한다.

---

## 8. 슬라이스

| S | 무엇 | 게이트 |
|---|---|---|
| **S0** | **오더를 잃지 않는다(F11) = [ADR-077](../../03_design_artifacts/adrs/ADR-077_Fleet_Order_Ledger_Never_Loses_An_Order.md) 구현** — 관제 TimescaleDB `ledger`(`orders` · `order_events`) · 적고 나서 수락 · 「바뀐 주문 집합」 원장 작업자 · outbox(커밋된 이벤트만 Redis · 상위 · 재발행) · 재시작 재적재 + 현재 상태 재보고 · 끝난 주문 메모리 퇴장(B82) · DB 없으면 접수 거절 · `history` 이관 · Redis 시간 trim · 키 유지. 세부 조각은 착수 때 | 재시작 드릴에서 진행 · 대기 · 끝난 주문이 모두 보고 · 조회된다 · DB 끊김 중 접수 거절 · 복귀 뒤 미발행 재발행 |
| **S1** ✅ `ad74f681` · `54c8c036` (#218) | Fleet 판단 + 예외 대기 + 잠금 — 미션이 끝나는 한 곳 · `EndReason` · 할당 · 충전 · 교체 전 이동 제외 · 곁가지 F5(충전이 결속 무시) · `Dispatched` 에서 온 실패가 조용히 버려지는 구멍(실사 10번) 확인 · 영속 스냅샷에 실림 | TASK-169 DoD 음성 둘 · 회수 예외 |
| **S2** ✅ #218 | 상위 보고 두 칸 — proto `OrderStatus.payload_location` · `end_reason` · 포트 `OrderStatusReport` · Fleet 매핑(모르는 상태 폴백 점검) · order-sim 소비 · 원장 `end_reason` · `payload_location` 열 채움. 콘솔 `OrderLive` 표시는 S5 로 | 완료 · 자동종결 · 사람 종결 보고에 위치와 사유 |
| **S3** ✅ `0db3bdc7` (#218 · `policy_json` 소비는 남음 — 최저 등급은 코어 설정만) | 재개 — 원인 해소 감시 · 최저 등급 판정 · breaker 초기화 · E-stop · 운영자 취소는 breaker 에 세지 않음(F3) · `policy_json` 첫 소비 | 비상정지 → 해제 → 재개 → 완료 e2e |
| **S4** ✅ `0db3bdc7` (#218 · 「다시 운반」 · 정지 대기 옵션은 남음) | 사람 종결 · 다시 운반 — REST 두 개(`resume` · `settle`) · 이벤트(`sub` · `role`) · 상위 취소가 보류 주문에 올 때 · 정지 승계 / 대기 · 월드 교체(§5) | DoD 양성 · 해소 경로 · 주체 기록 · 승계 |
| **S5** | 콘솔 — 예외 대기 목록 · 정리 다이얼로그 · 잠금 표시 · 재개 버튼 · 사유 통계. **디자인 요청 먼저** | tsc · eslint · vitest · e2e |
| **S6** | 문서 — ADR-035 Am.1 · ADR-051 D1 기본값 확정 기록 · ADR-034 정정 · order-sim `InFlight` 주석 둘(`lib.rs:425` · `:835`) · 콘솔 주석 「bulk mission cancel exists only over gRPC」 정정 | — |

### S0 조각 (ADR-077 구현 · #217)

| 조각 | 무엇 | 동작 변화 |
|---|---|---|
| **S0-a 기반** ✅ `7e9978b9` | `probe-timescale` 서비스(compose · 로컬 스택 · doctor) · Fleet `sqlx`(`serve` 피처) · `servers/fleet/migrations` 의 `ledger` 스키마(`orders` · `order_events`) · `FLEET_LEDGER_DATABASE_URL` · `FLEET_HISTORY_DATABASE_URL`(기본 = 원장과 같음) · 테스트 픽스처(`TEST_FLEET_DATABASE_URL` + `PROBE_REQUIRE_DB`) | 없음 — 접속 · 마이그레이션 · 배너까지 |
| **S0-bc 접수 + 상태 변화 (#217 합침)** ✅ `cca6e11e` · `9e5c8a67` · `5787f38f` · `ae8c9912` | 핸들러(gRPC `SubmitOrder` · REST `POST /orders`)가 Probe 주문 id 를 발급하고 `orders` 행 + `OrderReceived` 이벤트를 적은 뒤 수락 · 중복 = 같은 내용이면 같은 영수증(멱등) · 다른 내용이면 그 제출만 동기 거절(Master #217) · 원장을 쓸 수 없으면 `UNAVAILABLE` · 틱 뒤 진행 중 주문 스냅샷을 비교해 「바뀐 주문 집합」 · 상위 보고는 호스트 포트를 감싸 가로채고 원장 작업자가 커밋한 **뒤에** 호스트 큐로(outbox · `upstream_sent_at`) · DB 장애 = 쥐고 재시도 · 경보 · URL 없으면 접수 거절, `FLEET_LEDGER=off` 일 때만 휘발성 접수(개발 · 테스트 탈출구 · 큰 경고) | 수락 = 원장에 적음 · 보고 = 커밋 뒤 · 재전송 멱등 |
| **S0-d 재시작** ✅ `154d97fe` · `157d59bc` · `bcce95ca` | 원장에서 끝나지 않은 주문 · 미션 · 결속 재적재 · 현재 상태 재보고 · 미발행 재발행 · `SqlitePersist` · `persist-sqlite` 은퇴 · 재시작 드릴 | 기본이 영속 |
| **S0-e 정리** ✅ `6862bfcc` | 끝난 주문 메모리 퇴장(B82) · 호스트 큐 상태 맵 퇴장 · 보존 90일 정리 작업 | 장시간 메모리 상한 |
| **S0-f Redis** ✅ `6862bfcc` | 시간 기준 trim(`MINID`) · 벽시계 스트림 id · 재시작에도 키 유지 · 주문 이벤트는 outbox 에서만 | Live Rewind 꼬리가 재시작을 넘는다 |
| **S0-g 재개 커서** ✅ `0ddc63bc` (#218 · Master 승인) | `OrderStatus.seq`(필드 9 · 원장 `order_events.seq` · 0 = 원장 밖 휘발성 접수) · `StreamOrderStatusRequest.after_seq`(필드 3 · 0 = 커서 없음 = 지금처럼 여는 스냅샷). 커서가 있으면 구독 → 원장에서 `seq > after_seq` 인 상태 이벤트를 차례로 다시 보냄 → 라이브(이미 보낸 번호 이하는 건너뜀). 구독자가 밀리면(`Lagged`) 스냅샷 대신 마지막 번호부터 원장을 다시 읽는다. 커서가 원장 보존 창보다 오래됐거나 원장이 없으면 여는 스냅샷으로 돌아간다. order-sim 이 첫 소비자(재접속마다 마지막 번호) | 재접속 사이 · 1024 창 밖 · 재시작을 넘어도 보고가 빠지지 않는다 |

**S0 뒤 남은 것 (#217)** — ~~① `FleetCore.event_log` 무한 증가~~ → serve 루프가 팬아웃 뒤 가져간다(`51130bb6` · #218) ~~② 전체 스트림 구독자가 같은 epoch 에서 오래 끊기면 종결 1024 창 밖을 못 듣는다~~ → S0-g 재개 커서로 해소(#218 · 남은 한계: 개발 원장을 비우면(`-ResetLedger`) 상위가 쥔 커서가 새 번호와 섞일 수 있다 — 개발 전용 조작이라 둔다) ③ 틱 `Frame` 안의 주문 이벤트는 원장보다 앞설 수 있다 — 화면 표시용이라 두고, ADR-077 ⑤ 동등성은 주문 항목에 대한 것 ④ 미발행 · 원장 상태의 헬스 노출 자리(Fleet 에 헬스 면 없음) — S5 콘솔과 함께 ⑤ `OrderReceived` 의 `sim_time_ms` NULL — 소비자 0(콘솔 · 타임라인 색인 모두 원장 사본 `OrderReceived` 를 읽지 않는다 · #218 확인) → 소비자가 생길 때 인입에 틱 시각을 싣는다 ⑥ CI: timescale · Redis 서비스 레그(10/1 리셋 뒤 `.github` 와 함께) ⑦ 원장 복원 작업양식 주문이 InitFleet 전 틱에 `UnknownJobTemplate` 판정될 틈 — #218 실사: 더 큰 공백의 한 면이다. **Fleet 이 재시작하면 Solution 이 인계(`InitFleet` · 로스터 · 작업양식 · 오버라이드 · 적재물 기한 · 월드 팩)를 다시 보내지 않는다**(`InitFleet` 은 솔루션 시작 때만). Master 결정 대기(권고 = Solution 이 Fleet epoch 변화를 보고 실행 중 솔루션의 `InitFleet` 을 다시 보냄 → 그 뒤 복원 주문을 판정).

Solution `map_versions` 병렬 경합(#217 기록) — #218 에 Solution 스위트를 세 번 연달아 돌려 재현되지 않았다(363 × 3 통과). 운영 경로의 번호 할당은 이미 `lock_map` 안이고 재현 조건 기록이 없어 **관찰로 둔다** — 다시 보이면 테스트 이름과 함께 적는다.

운영 이력 SQLite → `history` hypertable(ADR-056 매체 변경)은 주문 유실과 무관하므로 TASK-169 뒤 별도 조각으로 둔다.

### S1~S4 코드 설계 (#218)

실사(#218) — 미션 · 태스크 FSM 은 fleet 크레이트(`mission.rs` · `task.rs`)에 있다. `Dispatched` 에서 실패 · 완료가 막혀 미션이 영구히 `Running` 으로 남던 구멍(실사 10번)은 먼저 고쳤다(`ad74f681`).

| 결정 | 내용 | 이유 |
|---|---|---|
| 예외 대기의 자리 | 새 `MissionState` 를 만들지 않는다. `FleetCore.held: BTreeMap<MissionId, Hold>` — 미션은 `Running` 그대로 | 상태를 늘리면 미션 FSM · 직렬화 · 화면 매칭이 모두 따라 바뀐다. 「끝내지 않는다」는 `Running` 이 이미 말한다 |
| `Hold` | 로봇 · 원인(`EndReason`) · 짐 판단(없음 / 모름 / 있음 + 근거 L3) · 짐 위치 · 보류한 종결(`Failed` · `Cancelled(kind)` · `DeadlineExceeded`) · 시작 시각 · 재개 확인 대기 | §2 · §3 의 사실을 한 곳에 |
| 한 곳 | `end_mission(mission, cause)` — 결속 로봇이 있고 첫 구간이 끝났으면 예외 대기, 아니면 지금처럼 끝낸다. `finish_tick`(태스크 실패 · breaker) · `withdraw_order`(상위 취소) · `expire_overdue_orders`(기한) · `cancel_mission`(운영자) · `fail_unclaimed_mission`(복원 미회수) · `begin_stop` IMMEDIATE(솔루션 정지)가 모두 이 함수를 지난다 | 경로마다 막지 않는다(F1) |
| 주문 쪽 | 예외 대기 미션이 있는 주문은 종결하지 않고 보고도 보내지 않는다(기본 「알리지 않음」). 취소 · 기한은 판단 뒤에 주문을 닫는다 | 지금은 주문을 먼저 닫고 미션을 취소한다 → 순서를 바꾼다 |
| 잠금 | 예외 대기 로봇 = 할당 후보 · `allocate_pinned` · 새 충전 · 교체 전 이동에서 뺀다. 예외 대기 미션의 태스크는 할당에 내놓지 않는다 | §1 |
| F5 | 끝나지 않은 미션에 결속된 로봇은 새 충전 주기를 시작하지 않는다 | 구간 사이에 짐을 든 채 충전하러 가던 곁가지 |
| 정지 · 교체 | 예외 대기 미션은 `swap_blockers` · `stop_drained` 에 세지 않는다(기본 = 승계) | §5 |
| 영속 | `bindings` JSON 에 `holds` 를 늘 싣는다(자기 복구 로봇이어도) — 재시작 뒤에도 잠금 · 보류 종결이 남는다 | 「잃지 않는다」 |
| 재개(S3) | 원인이 풀리면(로봇 가용 · 고장 없음 · breaker 아님) 최저 등급과 비교 — 기본 L2 > L3 이므로 재개 확인 대기. 재개 = 실패 · 취소된 태스크를 `Pending` 으로 · 예외 대기 해제 · breaker 초기화 | §2 |
| 사람 종결(S4) | REST `POST /orders/{id}/resume` · `POST /orders/{id}/settle {outcome, place}` · 이벤트에 `sub` · `role` | §3 · §4 |

**`ledger` 스키마 초안**

- `orders` — `order_id uuid PK` · `host_system` · `external_id` · `source` · `state` · `end_reason` · `cancel_kind` · `payload_location jsonb` · `record jsonb`(Fleet 이 쥔 `OrderRecord` 그대로) · `missions jsonb`(그 주문의 미션 DAG) · `bindings jsonb`(자기 복구 못 하는 로봇의 결속만 — ADR-052) · `received_at` · `updated_at` · `finished_at`. 부분 unique `(host_system, external_id) WHERE state <> 'rejected'` · 미종결 · 종결 시각 인덱스.
- `order_events` — `seq bigserial PK` · `order_id` FK(주문과 함께 정리) · `at` · `sim_time_ms` · `kind` · `body jsonb` · `actor_sub` · `actor_role` · `upstream_sent_at` · `stream_sent_at`(둘 다 NULL = 미발행 · 부분 인덱스).

S0 → S1 → S2 → S3 → S4 차례로, S5 디자인 요청은 S1 과 함께 보낸다.

---

## 9. 범위 밖 (기록)

- 로봇 쪽 UI 의 「짐 그대로 → 재개」 · 「짐 꺼냄」 한 번 — 로봇 쪽 표면이 없다. 1차는 관제 UI 만.
- 연결 끊김 감지(liveness) — VDA5050 `connection` 소비자 0(이월 B54).
- 보류 뒤 재개 표식 · 확인 필요 목록 · 사후 정정(PROP-007 ④) — S4 뒤 후속.
