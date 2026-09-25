# Change Proposal

> 공유 영역 변경 제안 — 관제(Fleet) 서버의 SQLite 두 자리를 관제 전용 TimescaleDB 로 옮긴다. 로봇 쪽 SQLite 는 남긴다

---

| 항목 | 내용 |
| --- | --- |
| ID | `PROP-005` |
| 제안자 | Master 구상(2026-09-25) · AI(Opus 5.5, 데스크톱 논의 세션 · 세션 로그 없음) 정리 — Master 검토용 |
| 대상 파일 | `servers/fleet/src/{persist.rs,timeline_index.rs,retention_config.rs,recorder.rs,bin/serve.rs}`, `servers/fleet/Cargo.toml`(`persist-sqlite`), `deploy/docker-compose.yml`(`probe-timescale`), `03_design_artifacts/adrs/ADR-003 · 051 · 056` |
| 상태 | Pending |
| 제안일 | 2026-09-25 |
| 처리일 | |
| 처리자 | |
| 사유 | |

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

## 처리 결과

<!-- Master 권한자가 처리 후 기록 -->
