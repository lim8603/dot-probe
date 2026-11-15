# Change Proposal

> 공유 영역 변경 제안 — 관제(Fleet) 서버의 SQLite 두 자리를 관제 전용 TimescaleDB 로 옮긴다. 로봇 쪽 SQLite 는 남긴다

---

| 항목 | 내용 |
| --- | --- |
| ID | `PROP-005` |
| 제안자 | Master 구상(2026-09-25) · AI(Opus 5.5, 데스크톱 논의 세션 · 세션 로그 없음) 정리 — Master 검토용 |
| 대상 파일 | `servers/fleet/src/{persist.rs,timeline_index.rs,retention_config.rs,recorder.rs,bin/serve.rs}`, `servers/fleet/Cargo.toml`(`persist-sqlite`), `deploy/docker-compose.yml`(`probe-timescale`), `03_design_artifacts/adrs/ADR-003 · 051 · 056` |
| 상태 | **Approved (#217)** |
| 제안일 | 2026-09-25 |
| 처리일 | 2026-09-25 (#217) |
| 처리자 | Master |
| 사유 | 「오더를 잃지 않는다」 원칙(#217) — 주문을 받는 순간부터 DB 원장에 적어야 하므로 TASK-169 S0 의 선행 |

---

## 제안 내용

### 배경

Master 가 「관제 서버는 TimescaleDB 를 쓸 예정이니, SQLite 를 걷어내고 TimescaleDB(PostgreSQL)를 쓰면 어떤가」를 제기했다. 아직 계획에는 반영되지 않았다. ADR-003 Amendment 1(#186)은 이미 **관제 서버 인스턴스마다 1:1 전용 TimescaleDB**(`probe-timescale`)를 두기로 했지만, 그 인스턴스를 쓰는 코드는 아직 없다.

### 실사: SQLite 를 쓰는 자리 셋

| 자리 | 성격 | 근거 | 판정 |
| --- | --- | --- | --- |
| 운영 이력 이벤트 인덱스 | 시간순 이벤트 · 달력일 집계 · 30일 프루닝을 직접 구현 · 녹화 켜짐(`REWIND_DIR`) 조건에서 자기 SQLite 파일 | ADR-056 · `servers/fleet/src/timeline_index.rs` · `retention_config.rs` | ✅ **옮긴다 — 가장 잘 맞는다.** 전형적 시계열. hypertable + retention policy 가 프루닝을, continuous aggregate 가 일별 카운트를 대신한다. ADR-003 이 2차 저장소로 의도한 자리다 |
| 큐 오더 최소 영속 `SqlitePersist` | 단일 행 JSON blob · WAL · `persist-sqlite` feature(`serve` 가 켬) | ADR-051 · `servers/fleet/src/persist.rs` | ✅ **옮긴다.** 테이블 하나면 되고, 엔진 통일 이득이 크다 |
| 로봇 예지보전 저장소 | **로봇 로컬** 내장 저장소 · 외부 서비스 없음이 선택 이유 | ADR-006 §7 · `plugins/adapters/maintenance/probe-maintenance-sqlite` | ❌ **남긴다.** 로봇 PC 에 DB 서버를 두지 않는다는 이유가 여전히 유효 |

따라서 범위는 「SQLite 제거」가 아니라 **「관제 서버에서 SQLite 제거」**다.

### 얻는 것

- 서버 쪽 저장 엔진이 PostgreSQL 계열 하나로 통일된다. PROP-002 의 sqlx 개선(`#[sqlx::test]` · 풀 설정 · `query!` 검토)이 Fleet 에도 그대로 적용된다.
- 관제 바이너리에서 `rusqlite` `bundled`(C 컴파일)가 빠진다 — 빌드 시간 · 크로스 OS 빌드 · SBOM(ADR-040) 감소.
- 프루닝 · 일별 집계 자작 코드가 DB 기능으로 대체된다.
- 백업 대상이 여러 파일에서 DB 하나로 준다(PROP-004 D3 와 연결 — 백업 실사는 이 결정 뒤에).

---

## 구체적 변경 사항

### D1. 범위 (권고: 위 판정대로)

관제 서버의 두 자리(운영 이력 인덱스 · 큐 오더 영속)만 옮기고, 로봇 쪽 `probe-maintenance-sqlite` 는 유지한다. `persist-sqlite` feature 는 은퇴하거나 테스트 전용으로 남긴다.

### D2. DB 가 없을 때 Fleet 기동 (Master 결정)

- 사실: 지금 Fleet 은 Redis · 녹화 없이도 뜬다(기능을 끄고 배너로 알림).
- 선택지: ① TimescaleDB 가 없으면 기동 거부 ② 영속 · 이력을 끄고 기동(현행 관용구).
- **권고: ②.** 관제가 멈추면 현장이 멈춘다. 영속이 꺼진 상태는 헬스 · 배너로 드러낸다. 기동 뒤 DB 가 돌아오면 재연결한다.

### D3. `PersistPort` 동기 경계 (구현 설계)

- 사실: `PersistPort` 의 `save` · `load` 는 blocking 이다(`persist.rs:145`). sqlx 는 async 다.
- 선택지: 포트를 async 로 바꾼다 ↔ 어댑터 경계에서 변환한다.
- 결정 전에 호출 지점(코어 틱 · 복구 경로)을 실사한다.

### D4. 틱 경로 격리 (필수 조건)

- 녹화기가 틱마다 로컬 파일에 쓰던 이력 쓰기가 네트워크 쓰기로 바뀐다.
- **모아서 쓰는 비동기 싱크**(bounded 채널 + 배치 insert)로 분리한다. DB 가 느리거나 죽어도 제어 틱은 막히지 않고, 넘치는 이력은 버리되 버린 건수를 남긴다.
- MCAP 녹화(재생 원천)는 이번 범위 밖 — 파일 그대로 둔다(ADR-042).

### D5. 달력일 의미 보존

- ADR-056 경계 = **서버 로컬 시간대 기준 자정** · `wall_time_ms`.
- PostgreSQL 에서는 `timestamptz` 로 저장하고, 일 경계 계산의 시간대를 세션 설정에 기대지 말고 **쿼리에 명시**한다(`AT TIME ZONE` · continuous aggregate 의 `time_bucket` 원점).

### D6. 테스트 · 로컬 스택 · CI

- Fleet 테스트 중 SQLite 파일 · in-memory 를 쓰던 것은 `TEST_DATABASE_URL` + `PROBE_REQUIRE_DB=1` 관용구(또는 PROP-002 D1 `#[sqlx::test]`)로 옮긴다.
- `run-local-stack.ps1` 과 e2e 설정에 `probe-timescale` 을 켠다(도커 필수 정책과 일치).
- CI `solution-db` 잡과 같은 모양의 Fleet DB 잡이 필요한지, 기존 잡에 합칠지 정한다 — 월 CI 분 소모를 먼저 말한다.

### D7. Redis Stream 의 거취 (별도 판단 · 이번 범위 밖)

- 지금 Redis Stream 은 아직 봉인되지 않은 녹화 구간 tail 을 들고 있다(쓰는 쪽 · 읽는 쪽 모두 Fleet).
- TimescaleDB 가 흡수하면 관제 인프라가 하나 준다. 다만 저지연 tail 과 시계열 저장은 성격이 달라 따로 판단한다 — 이 PROP 채택 뒤 후속 질문으로 남긴다.

### 기록 경로

채택되면 Master 의 「~로 가자」로 ADR(ADR-003 Amendment 2 또는 신규 ADR)을 만들고, ADR-051 · 056 에 저장 매체 변경을 한 줄 포인터로 잇는다.

---

## #217 개정 — 「오더를 잃지 않는다」가 이 제안의 무게중심을 옮긴다

> Master(#217): *"중요한 건 오더를 잃어버리지만 않으면 돼. 잃어버리는 게 가장 큰 문제거든. 오더는 왔는데 DB 든 메모리든 삭제돼서 응답 안 하거나 왔는지도 모르게 되거나 — 상위 시스템과 계약(신뢰) 위반이거든."*
>
> 계기: TASK-169 설계(`design_notes/TASK-169_design.md` F11 · S0) — 재시작 복구 기본값이 무영속이라 Fleet 재시작 때 주문이 보고 없이 사라진다. Master 가 「들어온 주문을 DB 에 넣는 것부터라면 이 PROP 부터」라고 순서를 잡았다. 아래는 원문 D1 · D2 · D4 · D7 을 **대체**한다.

### 실사 추가 (#217)

| 사실 | 근거 |
|---|---|
| 지금 영속 = 틱마다 원장 전체를 JSON 한 덩어리로 만들어 **틱 스레드에서 동기 저장**, 끝난 미션을 지우지 않아 크기가 끝없이 는다 | `fleet_core.rs` `save_now` · 이월 B82 |
| 기본값은 무영속(`UpstreamResubmit`) — `FLEET_PERSIST_PATH` 없으면 재시작 때 주문이 **보고 없이 사라진다**. ADR-051 D1 은 기본값 확정을 Master 에게 남겼다 | `persist.rs` `RecoveryPolicy` · `bin/serve.rs` |
| `GetOrderStatus` 의 원천(호스트 큐 상태 맵)은 **영속되지 않는다** — 재시작 뒤 이미 끝난 주문을 물으면 모른다고 답한다 | `host_queue.rs` `State.status` |
| gRPC 가 「수락」으로 답한 뒤 다음 틱이 가져갈 때까지 **한 틱 동안 주문이 메모리에만** 있다 | `host_queue.rs` `submit` · ADR-034 「큐에 넣음 = 수용」 |
| Redis 는 관제와 TimescaleDB **사이에 있지 않다**(ADR-003 원안과 다름). 틱이 한 묶음을 세 싱크에 나란히 보낸다 — MCAP 파일(SSOT) · Redis Stream(열린 구간 꼬리 · MAXLEN · 실행마다 비움 · 밀리면 버림) · 운영 이력 SQLite 인덱스 | `serve.rs` `spawn_fleet_loop` · `bin/serve.rs` `event_stream` |

### D1′. 범위와 모양 — 관제 인스턴스당 TimescaleDB 하나 · 두 역할

| 스키마 | 담는 것 | 성격 | 보존 · 백업 |
|---|---|---|---|
| `ledger` (일반 테이블) | 주문 원장(한 건 = 한 행) · 미션 · 결속 · 예외 대기 · 끝난 주문과 그 최종 보고(`end_reason` · `payload_location` 포함) | **권위 원장 — 유일한 사본** | 보존 기간 명시 · **백업 필수** |
| `history` (hypertable) | 운영 이력 이벤트 · 일별 집계(ADR-056) | **파일(SSOT)에서 재구축 가능한 인덱스**(ADR-003 BR-FLT-05) | retention · 압축 · 백업 선택 |

- **한 인스턴스**인 이유: 관제는 수평 확장되고 DB 는 인스턴스마다 1:1(ADR-003 Am.1)이라, RDB 를 따로 두면 인프라가 곱절이 된다. 주문 행과 그 이벤트를 한 트랜잭션으로 묶을 수 있다. Solution RDB 는 쓰지 않는다(Solution 이 멈춰도 관제는 주문을 받고 기록해야 한다).
- **나눌 문은 열어 둔다** — 접속 URL 을 원장용 · 이력용 둘로 받고 기본값은 같은 인스턴스를 가리킨다. 부하가 큰 현장은 설정만으로 인스턴스를 둘로 나눈다.
- **연결 풀을 나눈다** — 이력 쓰기가 폭주해도 원장 풀은 기아에 빠지지 않는다. 이력 쿼리에는 `statement_timeout`.
- 로봇 쪽 `probe-maintenance-sqlite` 는 남긴다(원문 그대로).

### D2′. DB 가 없을 때 — 로봇 제어는 계속, 주문 접수는 거절 (원문 권고 ② 수정)

영속이 꺼진 채 받은 주문은 **잃을 수 있는 주문**이다. 그래서:
- 로봇 제어 · 진행 중 작업 · 관제 화면은 계속한다(관제가 멈추면 현장이 멈춘다 — 원문의 이유는 유효).
- **새 주문 접수는 `FleetNotReady` 로 거절**한다 — 받지 않은 주문은 상위가 알고 다시 보내므로 계약 위반이 아니다. 헬스 · 배너에 드러낸다.
- DB 가 돌아오면 접수를 다시 연다.

### D3′. 원장 기록의 자리 — 틱이 아니라 접수 경로

- **주문은 gRPC · REST 핸들러가 `ledger` 에 한 행으로 기록한 뒤에 「수락」으로 답한다.** 핸들러는 async 이고 sqlx 도 async 라 경계 변환이 필요 없다. 한 틱 창이 사라진다.
- 상태 변화(진행 · 예외 대기 · 종결 보고)는 틱이 만든다 → **원장 쓰기 전용 비동기 작업자**에 넘기되 **버리지 않는다.** 큐가 아니라 **「바뀐 주문 집합」**으로 넘긴다 — 같은 주문의 변화는 최신 상태 하나로 합쳐지므로 DB 가 느리거나 잠시 끊겨도 메모리는 진행 중 주문 수를 넘지 않고, 틱은 막히지 않으며, 다시 이어지면 최신 상태가 기록된다(실패는 재시도 · 경보). 이것이 이력 싱크와의 결정적 차이다.
- 재시작: 원장에서 끝나지 않은 주문 · 미션을 다시 싣고(ADR-051 D2 로봇 보고 재결속은 그대로), **끝나지 않은 주문의 현재 상태를 상위에 다시 보고**하고, 보존 기간 안의 끝난 주문으로 `GetOrderStatus` 를 채운다.
- 끝난 주문은 메모리 원장에서 빠진다(이월 B82 해소) — 원장 테이블에 남아 보존 기간 동안 조회 · 중복 판정 · 통계의 원천이 된다.
- 기존 `PersistPort`(동기 · 한 덩어리 JSON)는 이 모양으로 대체된다. `persist-sqlite` 는 은퇴.

### D4′. 틱 경로 격리 — 이력에만 「버림」을 허용한다

- 이력(`history`)은 원문 D4 그대로: 모아서 쓰는 비동기 싱크 · 넘치면 버리고 버린 건수를 남긴다. 파일에서 재구축할 수 있기 때문이다.
- **원장(`ledger`)은 버리는 경로에 태우지 않는다**(D3′).
- **통계의 원천은 원장이다** — 주문 사유 통계(TASK-169 `end_reason`)는 끝난 주문 행에서 정확하게 센다. 이력은 버릴 수 있으므로 타임라인 표시용.

### D7′. Redis — 지금의 한 가지 일만

- 원장 경로에 Redis 를 두지 않는다 — Stream 은 잘리고(MAXLEN) · 실행마다 비워지고 · 밀리면 버리는 설계다.
- 이력도 Redis 를 거치지 않고 **틱 → 제한 채널 → 묶음 insert → `history`** 로 직결한다(지금 SQLite 인덱스 싱크와 같은 모양 · 엔진만 교체). 이력은 파일에서 재구축할 수 있어 Redis 버퍼가 주는 내구성 이득이 없다.
- Redis 는 **Live Rewind 꼬리**를 계속 맡는다. Redis → 소비자 → TimescaleDB(ADR-003 원안)로 바꿀 조건 = 관제 수평 확장으로 읽는 쪽(WS 게이트웨이)이 여럿이 되거나 TimescaleDB 쓰기 피크가 실측으로 문제가 될 때 — 싱크가 포트(`EventStream`) 뒤에 있어 그때 바꾼다.
- ADR-003 개정: 3계층은 그대로, **3계층으로 가는 길이 2계층을 거치지 않고 나란히**.

```
주문 접수 ──동기(기록 뒤 수락)──▶ TimescaleDB ledger   (권위 원장 · 백업 필수)
틱 상태 변화 ──버리지 않는 작업자──▶ TimescaleDB ledger
틱 이벤트 ─┬─▶ MCAP 파일                      (SSOT)
           ├─▶ Redis Stream                   (Live Rewind 꼬리 · best-effort)
           └─▶ 제한 채널 → 묶음 insert ─▶ TimescaleDB history (재구축 가능 인덱스)
```

### D8. 원장과 Redis 는 어긋나지 않는다 — 원장에 먼저, 적힌 것만 밖으로 (Master #217 질문)

실사: 주문 이벤트(`OrderReceived` 등)도 Redis 로 간다. 지금 설계로는 보관 기간 안에서도 어긋난다 — ① 발행이 best-effort(채널이 차거나 Redis 가 끊기면 묶음을 버림) ② 보관이 시간이 아니라 **개수**(`MAXLEN = 구간 초 × 틱/초 × 2`) ③ **재시작마다 키를 비움**(스트림 id = 재시작 때 0 으로 돌아가는 sim 시각) ④ 원장을 비동기로 쓰면 Redis · 상위 보고가 원장보다 **앞선다** — 그 사이 죽으면 상위가 「완료」 뒤 「진행」을 받는다.

| 자리 | 모양 |
|---|---|
| `ledger.orders` | 주문 한 건 = 한 행 · 상태 · 사유 · 짐 위치 = 컬럼 · 상태가 바뀌면 갱신 |
| `ledger.order_events` | 상태 변화 한 번 = 한 행(추가만) · 번호 · 시각 · 내용 · 주체(`sub` · `role`) · 「내보냄」 표시 — **`orders` 갱신과 같은 트랜잭션** |
| Redis · 상위 보고 | `order_events` 행이 **커밋된 뒤에만** 내보낸다(outbox) |

- ④ → 커밋 뒤에만 내보내므로 Redis · 상위는 원장을 앞설 수 없다. 주문과 무관한 이벤트(로봇 위치 등)는 지금처럼 틱에서 바로.
- ① → 「내보냄」 표시 없는 행을 다시 내보낸다(Redis · 상위 모두) · 번호로 한 번만 들어가게(멱등).
- ② → 시간 기준 trim(`XADD MINID`).
- ③ → 스트림 id 를 재시작에도 줄지 않는 값(벽시계 기준)으로 · 키를 비우지 않는다 · sim 시각은 이벤트 내용에.
- 남는 한계 = Redis 가 **보관 기간보다 오래** 죽으면 그 구간은 Redis 에 없다(원장 · MCAP 에는 있다) — 어긋남이 아니라 보관 기간 밖. 헬스에 미발행 건수 · 가장 오래된 미발행 나이.
- 통계: 사유별 건수 = `orders` 종결 컬럼 · 과정 통계(재개 건수 등) = `order_events`. 보존 90일이 지나면 둘 다 함께 정리.

### 딸려 오는 결정

- **ADR-051 D1 기본값 = 영속**(Master #217 원칙) — 무영속(`UpstreamResubmit`)은 상위 재전송 계약이 있는 현장의 선택지로만 남긴다(기동 배너에 크게).
- D5(달력일) · D6(테스트 · 로컬 스택 · CI)은 원문 그대로.

### Master 결정 요청 (#217)

| # | 질문 | 권고 |
| --- | --- | --- |
| 1 | 채택 여부 · 범위 = D1′(관제 인스턴스당 하나 · 두 스키마 · URL 둘 · 로봇 SQLite 유지) | 채택 |
| 2 | D2′ DB 없을 때 = 제어 계속 · 주문 접수 거절 | 채택 |
| 3 | 원장 보존 기간 기본값(끝난 주문 조회 · 중복 판정 · 통계) | 90일(ADR-003 활성 보존과 맞춤) · 현장 설정 |

---

## 처리 결과

<!-- Master 권한자가 처리 후 기록 -->

- **Master 결정 (#217) — 모두 승인.** #217 개정 D1′ · D2′ · D3′ · D4′ · D7′ · D8 + 결정 요청 셋(채택 · DB 없으면 제어 계속 · 접수 거절 · 원장 보존 90일 현장 설정). 원문 D5 · D6 은 그대로.
- Master 확인: 「RDB 는 원장(행)이 적히고 상태(컬럼)가 변경되는 형태, Redis 에는 상태가 변경될 때마다 이벤트로 간다」 — 맞다, 여기에 RDB 이벤트 행(`order_events`)이 같은 트랜잭션으로 더해진다(재발행 · 감사의 원천).
- 기록 = [ADR-077](../../../03_design_artifacts/adrs/ADR-077_Fleet_Order_Ledger_Never_Loses_An_Order.md) · ADR-003 Am.2 · ADR-051 D1 기본값 확정 · ADR-056 저장 매체 포인터. 구현 = TASK-169 S0.
