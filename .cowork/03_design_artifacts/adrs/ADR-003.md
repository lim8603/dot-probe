# ADR-003: Event Log 저장 파이프라인 — Append-only File + Redis Stream + TimescaleDB 3계층 아키텍처

> 아키텍처 의사결정 기록 — 왜 이 결정을 했는가를 미래의 우리에게 남기는 문서

---

## ADR ID
`ADR-003`

## 제목
Event Log 저장 파이프라인을 Append-only File(SSOT) + Redis Stream(버퍼/실시간) + TimescaleDB(영구 인덱스) 3계층으로 구성

## 상태
`Accepted` · **Amendment 1 (2026-09-05 #186, Master)** — 아래 §Amendment 1. TimescaleDB 는 **관제 서버 인스턴스마다 1:1 전용**이고 솔루션 RDB 와 인스턴스를 **공유하지 않는다**. 본문 §배포 구성의 "기존 PostgreSQL 이미지 교체" 문구는 이 개정으로 대체된다.
· **Amendment 2 (2026-09-25 #217, Master)** — 관제 TimescaleDB 에 `ledger`(권위 주문 원장) 역할이 더해지고, 3계층으로 가는 길이 Redis(2계층)를 거치지 않고 틱에서 나란히 간다 · Redis = Live Rewind 꼬리(시간 기준 trim · 재시작에도 키 유지) → [ADR-077](ADR-077_Fleet_Order_Ledger_Never_Loses_An_Order.md).

## 날짜
2026-04-03

---

## ADR 필요성 판단

- [x] 제약: 이 결정이 이후 선택 가능 범위를 장기적으로 좁히는가?
  — Event Log 2차 저장소와 실시간 캐시 계층은 모든 분석·모니터링·Replay 기능의 데이터 소스를 결정한다.
- [x] 비용: 외부 인프라 의존성(Redis, TimescaleDB)이 추가되며, 배포·운영 구성에 영향을 준다.
- [x] 확장성: 이벤트 쓰기 처리량, 실시간 조회 레이턴시, 데이터 수명 관리 전략이 이 결정에 의존한다.
- [x] 위 축 중 하나라도 장기적이고 되돌리기 어렵거나, 두 축 이상이 함께 얽혀 있어 ADR로 남길 가치가 있다.

---

## Context (맥락)

Probe의 Event Log는 이중 저장(Dual Write) 구조를 전제한다 (INT-002, BR-FLT-05):

- **1차 저장**: Append-only 파일 (fdatasync, crash-safe) — SSOT 원본
- **2차 저장**: CON-006에서 "Design Phase에서 확정"으로 남겨 둠 (개념설계 기준 TimescaleDB)

여기에 더해 다음 운영 요구가 있다:

- 초당 10,000 이벤트 쓰기 (NFR-PERF-004)
- 300대 × 1Hz State Time-series (NFR-PERF-005)
- 90일 활성 보관 → zstd 압축 아카이브 → 1년 후 삭제
- 다수 클라이언트(WebSocket)에 실시간 이벤트 팬아웃
- 이벤트 타입, 로봇, 시간 범위 필터 검색 (CLI-ANA-009)

단순히 "2차 저장소를 무엇으로 할까"를 넘어, **이벤트가 발생한 순간부터 영구 저장까지의 전체 파이프라인**을 하나의 결정으로 다룬다.

## Decision Drivers (결정 요인)

1. **쓰기 부하 평탄화**: 초당 10,000 이벤트를 DB에 직접 INSERT하면 피크 시 병목. 중간 버퍼가 마이크로배치로 평탄화해야 한다.
2. **실시간 팬아웃**: 다수 WebSocket 클라이언트에 이벤트를 즉시 전달할 허브가 필요하다.
3. **Live Rewind**: 운영 모니터링 중 "최근 N분 되감기"를 DB 조회 없이 인메모리에서 즉시 제공하고 싶다.
4. **인덱스 검색**: 시간 범위·이벤트 타입·로봇 ID 기반 장기 데이터 질의에 SQL이 유리하다.
5. **데이터 수명 자동화**: retention policy, 압축, 아카이브가 자동화되어야 한다.
6. **SSOT 무영향**: 어떤 계층이 장애를 겪더라도 Append-only 파일(SSOT)은 독립적으로 보존된다.
7. **배포 단순성**: 온프레미스 Docker Compose로 원클릭 구성 가능해야 한다.

---

## Options Considered (검토한 옵션)

### 2차 영구 저장소 비교

| 옵션 | 장점 | 단점 |
|------|------|------|
| **A. TimescaleDB (채택)** | PostgreSQL 확장 → 기존 CON-002 인스턴스와 동일 엔진, 표준 SQL, Continuous Aggregation, 자동 retention/압축, Rust sqlx 호환, Docker 이미지 교체만으로 적용 | PostgreSQL 종속, 확장 라이선스 확인 필요 (Apache-2.0 OSS) |
| B. 순수 PostgreSQL | 추가 확장 없음, 관리 단순 | 대량 시계열 쓰기 성능 열세, 파티셔닝·압축·retention 수동 구현 |
| C. InfluxDB | 시계열 특화, 고성능 쓰기 | SQL 미지원(Flux/InfluxQL), 별도 프로세스, 로봇 측에 이미 사용 중(CON-004)이므로 관제에 중복, Rust 클라이언트 생태계 약함 |
| D. QuestDB | 초고성능 시계열, SQL 지원 | Rust 생태계 미성숙, 커뮤니티 소규모, 별도 프로세스 |
| E. SQLite 파티셔닝 | 무의존성, 경량 | 동시 쓰기 제한, 대량 검색 성능 열세, 시계열 특화 기능 없음 |

### 실시간 버퍼/캐시 비교

| 옵션 | 장점 | 단점 |
|------|------|------|
| **F. Redis Stream (채택)** | 인메모리 고속, Stream 자료구조(시간 기반 ID, XRANGE, Consumer Group), Pub/Sub 내장, MAXLEN 자동 트리밍, Live Rewind 자연 구현, Docker Alpine 30MB | 프로세스 1개 추가, 메모리 소비(bounded) |
| G. Tokio in-process (broadcast + DashMap) | 외부 의존성 없음 | Live Rewind 직접 구현 필요, 서버 재시작 시 버퍼 유실, 범용 시간 범위 질의 없음 |
| H. Apache Kafka | 대규모 이벤트 스트리밍 표준 | Probe 규모(300대)에 과잉, JVM 의존, 온프레미스 설치 복잡 |

---

## Decision (결정)

**Option A + F 채택.** Append-only File + Redis Stream + TimescaleDB 3계층 파이프라인.

### 파이프라인 아키텍처

```
이벤트 발생 (ProbeEvent)
  │
  ├──→ [1계층] Append-only 파일 (fdatasync) ── 동기, SSOT
  │
  └──→ bounded channel (Tokio mpsc)
         │
         └──→ Redis Stream (XADD, MAXLEN ~= 버퍼 크기)
                │
                ├──→ 실시간 구독: XREAD BLOCK → WebSocket 팬아웃
                │
                ├──→ Live Rewind: XRANGE {start} {end} → 최근 N분 즉시 재생
                │
                ├──→ 로봇 최신 상태: Redis Hash (robot:{id}) 덮어쓰기
                │
                └──→ 마이크로배치 Consumer: XREADGROUP → 배치 INSERT
                       │
                       └──→ [2계층] TimescaleDB hypertable
                              │
                              ├── Continuous Aggregation (KPI 집계)
                              ├── 자동 압축 (7일 이후)
                              └── Retention Policy (90일 활성 → 아카이브 → 삭제)
```

### 3계층 역할 분담

| 계층 | 기술 | 역할 | 데이터 수명 | 장애 시 |
|------|------|------|------------|---------|
| **1계층 — File** | Append-only (fdatasync) | SSOT 원본, crash-safe | 90일 → zstd 아카이브 → 1년 삭제 | 다른 계층과 독립 |
| **2계층 — Redis** | Redis Stream + Hash | 쓰기 버퍼, 실시간 팬아웃, Live Rewind, 로봇 현재 상태 캐시 | 최근 N분 (MAXLEN bounded) | 파일 SSOT 무영향. 복구 후 live 재개 |
| **3계층 — TimescaleDB** | PostgreSQL + TimescaleDB 확장 | 인덱스 검색, 시간 범위 질의, KPI 집계, 장기 보관 | 90일 활성 → 압축 → retention policy | 파일에서 재구축 가능 (BR-FLT-05) |

### Live Rewind 시나리오

```
운영자가 300대 모니터링 중 로봇 #42 이상 동작 감지
  → 해당 영역에서 "2분 전부터 보기" 선택
  → 클라이언트 → WebSocket → 관제 서버 → Redis XRANGE (2분 범위)
  → 버퍼 내 이벤트 즉시 반환 (sub-ms, DB 조회 없음)
  → 맵 위에서 로봇 이동 재생
  → 원인 파악 후 "현재로 복귀" → XREAD BLOCK 재구독 (live)
```

기존 Full Replay(INT-002: Run Bundle 기반, 결정론적)와는 별개 기능이다.

| | Full Replay (INT-002) | Live Rewind (본 ADR) |
|--|----------------------|---------------------|
| 데이터 소스 | Event Log 파일 + Snapshot | Redis Stream 버퍼 |
| 범위 | 전체 Run Bundle (수 시간) | 최근 N분 (버퍼 크기) |
| 목적 | Benchmark, 결정론적 재현 | 운영 모니터링 중 즉시 확인 |
| 레이턴시 | DB/파일 로드 필요 | 인메모리, sub-ms |
| 결정론 보장 | Level 0 보장 | 불필요 |

### 배포 구성

```yaml
# docker-compose.yml (관제 서버 인프라)
services:
  timescaledb:
    image: timescale/timescaledb:latest-pg16
    ports:
      - "5432:5432"
    environment:
      POSTGRES_DB: probe
      POSTGRES_USER: probe
      POSTGRES_PASSWORD: ${DB_PASSWORD}
    volumes:
      - tsdb_data:/var/lib/postgresql/data

  redis:
    image: redis:7-alpine
    ports:
      - "6379:6379"
    command: redis-server --maxmemory 512mb --maxmemory-policy allkeys-lru
    volumes:
      - redis_data:/data

volumes:
  tsdb_data:
  redis_data:
```

- ~~TimescaleDB: 기존 CON-002 PostgreSQL 이미지를 `timescale/timescaledb`로 교체. SQL/드라이버 동일.~~ **→ Amendment 1 로 대체**: 관제 전용 `timescaledb` 서비스를 **따로** 둔다(위 스니펫이 이미 「관제 서버 인프라」다). 솔루션 RDB 는 `postgres:16` 그대로.
- Redis: Alpine 이미지 (~30MB). 서비스 1개 추가. **(#350 정정 — 위 스니펫의 `--maxmemory-policy allkeys-lru` 는 낡았다: 실제 compose 는 `noeviction` + `REDIS_MAXMEMORY`(`deploy/docker-compose.yml` · #119) — 되감기 스트림 하나를 든 Redis 에서 LRU 는 키째 축출해 창 전체를 조용히 지우므로, 쓰기가 요란하게 실패하는 쪽을 골랐다)**
- **(#404 정정 — 「요란하게 실패」의 실체)** 쓰기 실패는 #403 ⑱-40 까지 관제 로그 한 줄(배치마다 `warn!`)뿐이라 22 분 동안 말없이 끊겼다. 이제 관제가 `fleet_rewind_tail_stalled`(Warning · 자동 해제)를 세우고, 녹화 · 운영 이력 색인도 `fleet_recording_stalled` · `fleet_ops_index_stalled` 로 같은 꼴이다(한 번 놓치면 바로 서고 10 s 동안 전부 받으면 풀림). 용량 = 로봇당 ≈ 0.55 MB/분 → `data_model.md` §4.4.

### Rust 크레이트 의존성

| 용도 | 크레이트 | 비고 |
|------|---------|------|
| TimescaleDB (PostgreSQL) | `sqlx` (with `postgres` feature) | 비동기, 컴파일 타임 쿼리 검증 |
| Redis | `redis-rs` (with `tokio-comp`, `streams` feature) | Stream XADD/XRANGE/XREADGROUP 지원 |

---

## Consequences (결과)

### 긍정적

- 이벤트 쓰기 경로가 **파일(동기) + Redis(비동기)**로 분리되어 DB 부하와 무관하게 SSOT 기록 보장
- Redis Stream의 마이크로배치가 TimescaleDB 쓰기를 평탄화하여 피크 부하 흡수
- 다수 클라이언트 WebSocket 팬아웃을 Redis Pub/Sub + Stream으로 처리 (서버 코드 단순화)
- **Live Rewind**: DB 조회 없이 인메모리에서 최근 N분 즉시 재생 — Full Replay와 별개의 운영 편의 기능
- TimescaleDB의 Continuous Aggregation으로 KPI 집계 뷰 자동 갱신
- 데이터 수명 정책이 TimescaleDB retention policy + 압축으로 자동화
- Docker Compose 서비스 1개 추가(Redis)로 구현 — TimescaleDB는 PostgreSQL 이미지 교체

### 부정적 / Trade-off

- 외부 인프라 의존성 2개 추가 (Redis, TimescaleDB 확장) — 단, 둘 다 Docker 이미지로 배포 단순
- Redis 장애 시 실시간 팬아웃 + Live Rewind 일시 불능 — SSOT(파일)과 TimescaleDB 쓰기는 fallback 경로로 유지 가능
- 이벤트 파이프라인 디버깅 시 3개 계층을 모두 확인해야 함
- TimescaleDB 라이선스: Apache-2.0 (커뮤니티 에디션) — 상용 기능(멀티노드 등)은 Timescale License이나 Probe 규모에서 불필요

---

## 관련 문서

| 항목 | 참조 |
|------|------|
| 관련 Intent | `INT-002` (Probe Core Framework — Event Log, RunBundle) |
| 관련 Intent | `INT-004` (Fleet Management — Orchestrator 이벤트 발행) |
| 관련 Intent | `INT-005` (Solution Client — 모니터링 뷰, Live Rewind) |
| 요구사항 | NFR-PERF-004 (초당 10,000 이벤트), NFR-PERF-005 (300대 × 1Hz) |
| 비즈니스 규칙 | BR-FLT-05 (파일이 SSOT, DB는 캐시/인덱스) |
| 제약 조건 | CON-005 (1차: Append-only 파일), CON-006 (2차: 본 ADR에서 확정) |
| 기능 시나리오 | S-FLT-04 (Event Log 이중 저장) |
| 기존 ADR | ADR-001 (RobotAdapter Trait), ADR-002 (Capability 모델) |
| 개념설계 원안 | `imported_context/probe_concept_design.md` §16.7 |
| 결정 세션 | `session_2026-04-03_001.md` |

---

## Amendment 1 — TimescaleDB 는 관제 인스턴스 전용, 솔루션 RDB 와 분리 (2026-09-05 #186, Master)

**발견**: `deploy/docker-compose.yml` 이 원문 §배포 구성의 "기존 PostgreSQL 이미지를 `timescale/timescaledb` 로 교체" 문구를 따라
**솔루션 서버 RDB 컨테이너(`probe-postgres`)를 timescale 이미지로** 세웠고, 그 이미지의 초기화 스크립트가 `probe_solution` DB 에
`timescaledb` 확장을 설치해 두었다(주석: "같은 이미지가 솔루션 서버와 관제 서버를 함께 섬긴다"). 반면 `data_model.md` §3 은 관제 DB 를
솔루션 DB 와 **별도 인스턴스**로 못박고 있었고, 관제 서버(Fleet)는 #186 현재 PostgreSQL 에 붙어 있지도 않다(Event Log 2차 저장 미구현 ·
운영현황 이력은 ADR-056 SQLite 인덱스 + mcap).

**Master 판단**: 관제는 **수평 확장되는 서비스**라 TimescaleDB 는 **관제 인스턴스마다 1:1** 로 붙어야 한다. 솔루션 RDB 와 인스턴스를
공유하는 안이었다면 승인하지 않았을 것 — 원문 문구가 이 점을 흐렸다.

**결정**
1. 솔루션 RDB 는 **`postgres:16`**(순정). timescale 확장을 싣지 않는다.
2. 관제 TimescaleDB 는 **관제 인스턴스 1:1 전용 서비스**(`probe-timescale`, 별도 볼륨·포트)로 둔다. 컨테이너·볼륨을 공유하지 않는다.
3. 그 서비스는 **소비자가 생길 때**(관제 서버가 Event Log 2차 저장·하이퍼테이블을 구현하는 작업) 함께 세운다 — 지금은 선언만
   하고 만들지 않는다([[abstraction-needs-a-second-consumer]] 와 같은 규율: 소비자 없는 컨테이너를 미리 두지 않는다).
4. 3계층 파이프라인 자체(파일 SSOT · Redis Stream · TimescaleDB 인덱스)는 그대로다. 바뀐 것은 **어느 인스턴스에 사는가**뿐이다.

**조치(#186)**: compose `postgres` → `postgres:16`(볼륨 유지 — 기존 볼륨의 `shared_preload_libraries = 'timescaledb'` 와 세 DB 의
확장을 걷어낸 뒤 재기동) · `deploy/README.md` 표 · 이 ADR §배포 구성 문구 · `adr_registry` 비고. `data_model.md` §3 은 이미 맞다.

