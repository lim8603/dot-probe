# TASK-172 — 운영현황 하루 이력 (서버측 보존·집계, 달력일)

| 항목 | 값 |
|---|---|
| 상태 | **S0·S1·S2 Done (#169). 다음 = S3 보존·프루닝 정착** |
| 담당 | Forge + Lux |
| Milestone | MS-008 |
| Intent | INT-002 · INT-007 |
| 선행 | #169 타임라인 축 기동(접속 시드) · Live Rewind 녹화(`recorder.rs`/`replay.rs`) |
| ADR | [ADR-056](../03_design_artifacts/adrs/ADR-056_Ops_History_Daily_Index.md) (Accepted #169) — 원천=SQLite 이벤트 인덱스·달력일·30일 |

---

## 배경

운영현황(관제 뷰) 패널의 심각/경고/정보 카운트와 그 목록은 지금 **클라 `state.fleet.timeline`
(200개 cap)** 에서 파생한다. 축이 **시간이 아니라 개수**라, 카운트가 세션 내내 오르기만 하고 안
내려간다(해소된 알람도 계속 집계) — "지금/최근"이 아니라 누적 집계처럼 보인다. #168 에서 fleet
누적 카운터를 **숫자≠목록**으로 revert 한 것과 같은 냄새다(교훈 = **카운트=목록, 한 원천**).

하루 스케일에서는 하루치 이벤트를 클라 store 에 raw 로 들 수 없다(200 cap 무의미·메모리·렌더·
접속 백필 요청 폭증). 그래서 **카운트도 목록도 서버 녹화 이력에서 "오늘"(달력일) 창으로 질의**한다.
Live Rewind 가 이미 읽는 그 녹화 이력을 재사용한다.

## 확정된 설계 축 (Master #169)

- **경계 = 달력일** — 자정 리셋, **서버 로컬 시간대** 벽시계(`wall_time_ms`) 기준. 롤링 24h 아님.
- **원천 = 서버 녹화 이력**(mcap `recorder.rs`/`replay.rs`) — 클라가 하루치 raw 를 들지 않는다.
- **보존 기간 기본 = 30일** — 목록을 며칠까지 되돌아 볼지. config 값, 녹화 mcap 보존과 한 축.
- **설정 페이지 제공** — 보존 기간/경계를 사용자가 조절(S4).
- **리와인드 범위와 무관** — 라이브 패널 창을 짧게 잡아도 리와인드 스크럽 범위는 안 줄어든다.
- **활성(active-now)은 그대로** — 상시 집합(`FleetUpdate.alarms`), 이번 변경 밖.

## 슬라이스

- **S0 — 설계 (ADR). ✅ Done (#169, [ADR-056](../03_design_artifacts/adrs/ADR-056_Ops_History_Daily_Index.md)).**
  원천 = **SQLite 이벤트 인덱스**(recorder 두 싱크 mcap+SQLite, 이벤트만) · 경계 = 달력일(서버 로컬 TZ·`wall_time_ms`) ·
  카운트+목록 한 인덱스 · 보존 30일 프루닝 · 녹화 결속(FleetPersist blob 과 분리·자기 파일). 실사: mcap 은
  재생 최적화(하루 집계=프레임 해제 비쌈)·Redis 옵션 유일원천 불가·FleetPersist 는 단일행 blob 질의 불가.
- **S1 — 서버 집계 엔드포인트. ✅ Done (#169).**
  **S1a** = 인덱스 SQLite 모듈(`timeline_index.rs` — `ops_events` wall_ms 인덱스·summary/list/prune) + 전용
  writer 스레드(recorder 패턴·bounded mpsc·try_record·시간당 프루닝) + serve 틱 루프 세 번째 sink(`update.events`
  →`IndexRow`·`update.wall_time_ms`) + bin 배선(녹화 dir 결속·`OPS_HISTORY_RETENTION_DAYS` 기본 30). 커밋(feat S1a).
  **S1b** = `GET /timeline/summary?day=…`(count by category/grade + wall 창) · `GET /timeline/list?day=…&cursor=…&limit=`
  (페이지드·newest-first·id 커서). 달력일 경계 = `chrono::Local` 로컬 자정(서버 TZ). WsState `timeline_db`·bearer
  게이트·503·spawn_blocking 읽기 연결·openapi+client 재생성. **실 소켓 통합 테스트 3**(401·503·오늘 카운트·페이징).
  검증 fleet serve **241**+통합·clippy/fmt 0. 커밋(feat S1b).
- **S2 — 클라 배선.**
  **S2a ✅ Done (#169) — 카운트.** 심각/경고/정보를 `/timeline/summary`(오늘)에서 소비 — `fleetOpsHistory.ts`
  (`timelineBaseFrom`·`fetchTimelineSummary`·`foldSeverityCounts`=severityOf 동일 규칙)·`opsCounts` 상태+`opsCountsLoaded`
  리듀서·FleetView 훅(접속 1회+15s 주기+알람 시 즉시·503/되감기=null 폴백)·OperationsPanel 소비(없으면 200-cap 파생).
  활성은 그대로. 검증 vitest 227·**fleet-monitor e2e 22/22**(서버 심각 7 이 라이브 파생 1 을 이김·실 스택 브라우저)·tsc/eslint 0.
  **S2b ✅ Done (#169) — 목록 페이징(더 보기).** 카운트=목록 틈 닫음: 패널 피드가 `timeline`(최근) + 서버
  `/timeline/list` older 를 dedup 병합(`opsMore` 상태·`opsRowToEvent`·접속 시 첫 페이지 자동+커서 확보·「더 보기」
  버튼이 id 커서로 older 페이지·소진 시 사라짐·라이브 전용, 되감기는 rewound 유지). 로케일 ko/en/zh(`control.loadMore`).
  검증 vitest **231**·**e2e 23/23**(접속 1페이지→더 보기 2페이지→소진·실 스택). ⚠ 교차 run 벽시계 정밀도(재시작 시
  sim 리셋) 후속. 커밋(feat S2b).
- **S3 — 보존·프루닝.** 녹화 mcap 보존 기간(달력일 30일 기본)과 한 축 — 오래된 세그먼트 정리.
- **S4 — 설정 페이지.** 보존 기간/경계 조절 UI.

## #169 접속 시드와의 관계

접속 시드(#169)는 **"즉시 최근 표시"** 층으로 남긴다(붙자마자 최근 활동). 이 태스크는 그 위에
**"오늘 집계·전체 목록"** 층을 얹는다(서버 질의). 둘 다 실 데이터 그대로(합성 없음).

## 정합 원칙

- **카운트 = 목록, 한 원천** (#168 revert 교훈) — 숫자를 열면 서버가 같은 오늘치 목록을 준다.
- **모니터링은 진짜 타임라인 축·실 데이터 그대로** (메모리 `monitoring-timeline-axis-raw-data`).
