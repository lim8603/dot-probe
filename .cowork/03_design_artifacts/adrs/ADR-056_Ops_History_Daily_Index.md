# ADR-056 — 운영현황 하루 이력은 SQLite 이벤트 인덱스에서 (달력일)

## ADR ID
`ADR-056`

## 제목
운영현황 카운트·목록의 원천을 **클라 200-cap 타임라인**에서 **서버측 SQLite 이벤트 인덱스**로
옮긴다: recorder 가 이벤트 배치를 mcap(재생)과 **컴팩트 시간-인덱스 테이블**(집계)에 함께 흘리고,
카운트·페이지드 목록을 **"오늘"(달력일·서버 로컬 TZ·`wall_time_ms`) 창**으로 질의한다. 보존 기본
**30일**, 설정으로 조절. 리와인드 스크럽 범위와 무관.

## 상태
**Accepted (#169)** — Master 결정: 원천=SQLite 이벤트 인덱스 · 경계=달력일(서버 로컬 TZ) ·
보존 30일 config · 설정 페이지 제공.
**매체 변경 (2026-09-25 #217)** — 이벤트 인덱스는 SQLite 대신 관제 TimescaleDB `history` hypertable(달력일은 쿼리에 시간대 명시) → [ADR-077](ADR-077_Fleet_Order_Ledger_Never_Loses_An_Order.md) ⑥.

## 날짜
2026-08-23

---

## ADR 필요성 판단
- [x] **제약**: 운영현황 심각/경고/정보 카운트·목록이 클라 `state.fleet.timeline`(200개 cap)에서 파생 — 축이 시간이 아니라 **개수**라 카운트가 세션 내내 오르기만 하고 안 내려간다(해소된 알람도 계속 집계). 하루 스케일은 클라 raw 보유 불가(200 무의미·메모리·렌더·접속 백필 폭증).
- [x] **번복 방지**: *"왜 mcap 을 그대로 안 쓰나"* — mcap 은 **재생 헤드 시킹**에 최적화된 프레임 스토어라, 하루 집계는 이벤트를 골라내려 해도 **프레임 스냅샷까지 청크를 해제**해야 해 비싸다(패널 새로고침마다 불가). *"왜 Redis 스트림이 아닌가"* — Fleet Redis 는 **옵션**(없는 배치 존재)이고 30일 보존은 메모리 부담이라 유일 원천 불가. *"왜 FleetPersist blob 에 안 넣나"* — 그건 단일-행 blob 통째 재적재(ADR-051 S3b)라 **시간 범위 질의 불가**하고 접근 패턴이 반대다.
- [x] **경계**: 활성(active-now, `FleetUpdate.alarms`)은 밖 — 이건 상시 집합이지 이력이 아니다. 리와인드 재생(mcap)·라이브 팬아웃(Redis)의 역할도 그대로. 설정 UI 는 S4(후속).
- [x] **계약**: 신설 = SQLite 이벤트 인덱스 테이블 + `GET /timeline/summary` · `GET /timeline/list`. 재사용 = recorder 쓰기 경로(`StreamEvent` 배치)·rusqlite(이미 fleet 빌드, `persist-sqlite`)·세그먼트 보존 선례.

---

## Context (맥락)
실사(#169):
- recorder(`recorder.rs`)는 매 틱 fanout 배치(도메인 이벤트 + 프레임 스냅샷)를 mcap 에 **kind별 채널
  메시지**로 기록하고, 세그먼트에 `wall_start_ms` 를 담으며 보존 메커니즘도 있다 — **재생용**.
- 하지만 하루 집계를 mcap 로 하면 프레임 스냅샷까지 청크를 해제해야 해 비싸다(잘못된 도구).
- Redis 이벤트 스트림(`probe:fleet:events`)은 있으나 Redis 는 옵션이고 30일 보존은 메모리 부담.
- SQLite 는 이미 fleet 빌드에 있다(`SqlitePersist`, ADR-051 S3b — 단, 그건 단일-행 blob 스냅샷이라
  질의 대상이 아니다). `probe-maintenance-sqlite` 는 로봇 로컬 디바이스별 1행(무관).

`#169` 접속 시드가 라이브 패널의 **즉시 최근 표시**를 세웠고, 이 ADR 은 그 위의 **오늘 집계·전체 목록**
층을 정한다.

---

## Decision (결정)

**D1 — 집계 원천 = SQLite 이벤트 인덱스(새 테이블, 시간-인덱스).**
recorder 가 이벤트 배치를 **한 쓰기 경로에서 두 싱크**로 흘린다: mcap(재생) + SQLite 컴팩트 인덱스(집계).
레코드 = `wall_ms · sim_ms · kind · category · grade · robot_id · detail`(프레임 스냅샷은 제외 —
이벤트만). mcap 은 리와인드 재생 그대로, Redis 는 라이브 팬아웃 그대로 — **역할 분리**.

**D2 — 경계 = 달력일 (서버 로컬 TZ, `wall_time_ms`).**
"오늘"은 sim 이 아니라 **벽시계** 개념이라 자정 리셋을 **서버 로컬 시간대** `wall_time_ms` 로 판정한다.
롤링 24h 아님(Master #169: *"오늘 몇 건"*).

**D3 — 카운트와 목록은 한 인덱스 원천 (#168 교훈).**
`GET /timeline/summary?day=…` → `{counts by grade·category, window_from/to(wall)}` ·
`GET /timeline/list?day=…&cursor=…` 페이지드. 숫자를 열면 **같은 인덱스**가 같은 오늘치 목록을 준다
(#168 fleet 누적 카운터가 숫자≠목록으로 revert 된 것을 스케일에서도 방지).

**D4 — 보존 = 30일, 달력일 프루닝, config.**
`DELETE WHERE wall_ms < now − 30d`(또는 day 단위). 기본 30일, 설정으로 조절(S4). 기존 mcap 세그먼트
보존과 **한 축**으로 운영.

**D5 — 인덱스는 녹화(recording)에 결속, FleetPersist 와 분리.**
이벤트 인덱스는 **녹화가 켜진 조건**(REWIND_DIR)에서 살고 recording 디렉터리에 **자기 SQLite 파일**로
둔다 — `RecoveryPolicy=FleetPersist`(opt-in) 와 다른 생애주기라 blob 스냅샷과 파일/테이블을 섞지 않는다.

**D6 — 클라는 집계를 소비, 라이브는 오늘창 증분.**
심각/경고/정보 카운트를 집계 엔드포인트에서 받는다(현 200-cap 파생 대체). 라이브 스트림은 오늘 창 안에서
증분해 정합을 유지. 200-cap 타임라인은 **"최근" 렌더 버퍼**로 축소되고 "더 보기"가 서버로 페이지.
활성 필터는 그대로. #169 접속 시드(즉시 최근)와 층 분리.

---

## Consequences (결과)
### 긍정적
- 카운트가 **오르고 내려간다**(오늘 창) — 누적 착시 제거. 숫자=목록 한 원천.
- 하루 집계가 **인덱스 질의**로 싸다(프레임 스냅샷 해제 회피).
- 리와인드 스크럽 범위와 **독립** — 라이브 패널 창을 좁혀도 재생 범위 안 준다.
- rusqlite 가 이미 빌드에 있어 **스키마 추가**로 성립(인프라 신규 아님).

### 부정적 / Trade-off
- 이벤트를 **두 곳에 쓴다**(mcap + 인덱스) — recorder 쓰기 경로가 하나 늘고, 두 싱크 정합을 지켜야.
- SQLite 인덱스가 녹화와 함께 커진다 — 30일 프루닝이 이를 막지만 프루닝 잡이 돌아야 한다.
- 달력일 경계가 **서버 로컬 TZ** 에 의존 — 배치의 TZ 설정이 곧 자정 기준(문서화 필요).

### 후속 (등재)
- S1 서버 집계 엔드포인트 · S2 클라 배선 · S3 보존·프루닝 잡 · **S4 설정 페이지**(보존 기간/경계).
- 인덱스 파일 vs 테이블 배치 상세(같은 파일 별 테이블 vs 별 파일)는 S1.

## Amendment — 보존 설정은 관제 DB 에 둔다 (2026-10-03 #237, TASK-199 S2)

보존 설정은 녹화 디렉터리의 `retention_config.json` 에 있었다. 이중화 짝에서는 호스트마다 파일이 따로라, 백업이 넘겨받으면 백업 호스트의 값으로 바뀌었다.

- 관제가 운영 중 바꾸는 설정은 관제 DB 의 `ledger.fleet_settings`(키 하나 = 한 행 · JSON)에 둔다. 짝이 DB 를 동기 복제하므로 넘겨받은 관제도 같은 값으로 돈다. 첫 키 = 보존(`retention`) · Offline 판정 시간(`comms`, ADR-052 Amendment 3).
- 원장에 닿으면 저장된 값을 덮어 적용한다. 보존 값이 아직 저장된 적 없으면 이 호스트의 값(파일 또는 환경 변수 씨앗)을 저장해 그때부터 짝이 같이 쓴다.
- 파일은 원장이 없는 구성(개발 · `FLEET_LEDGER` 없음)의 저장소로 남는다. 원장이 설정돼 있지만 아직 닿지 않았으면 `PUT` 은 `503` 이다 — 잃을 값을 받지 않는다.
- 새 표는 추가만 하므로 `ledger.compat` 의 `min_reader` 는 그대로다. 한 버전 뒤 대기 관제는 표를 읽지 않고 기본값 · 파일 값으로 돈다.

## 관련 문서
- [TASK-172](../../04_implementation/tasks/TASK-172.md) · ADR-051(FleetPersist SQLite 선례) · ADR-042(Live Rewind 녹화·재생) · ADR-050(오더 알람=이벤트) · #169 접속 시드
- `servers/fleet/src/recorder.rs`·`replay.rs`·`persist.rs` · `ports/probe-event-stream` · 메모리 `monitoring-timeline-axis-raw-data`
