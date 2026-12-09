# TASK-172 — 운영현황 하루 이력 (서버측 보존·집계, 달력일)

| 항목 | 값 |
|---|---|
| 상태 | **Done (#170)** — **S0~S3 + S9·S10 Done (#169·#170). TASK 완주** |
| 담당 | Forge + Lux |
| Milestone | MS-008 |
| Intent | INT-002 · INT-007 |
| 선행 | #169 타임라인 축 기동(접속 시드) · Live Rewind 녹화(`recorder.rs`/`replay.rs`) |
| ADR | [ADR-056](../../03_design_artifacts/adrs/ADR-056_Ops_History_Daily_Index.md) (Accepted #169) — 원천=SQLite 이벤트 인덱스·달력일·30일 |

---


> **#545 번호 다시 매김 — 끝난 조각까지(Master 「이미 지나간것도 고쳐놓고」)** — 옛 S1a = **S5** · 옛 S1b = **S6** · 옛 S2a = **S7** · 옛 S2b = **S8** · 옛 S4a = **S9** · 옛 S4b = **S10**. 커밋 메시지 · 세션 로그 · 리뷰 · 요청서는 옛 이름 그대로다(기록).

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

- **S0 — 설계 (ADR). ✅ Done (#169, [ADR-056](../../03_design_artifacts/adrs/ADR-056_Ops_History_Daily_Index.md)).**
  원천 = **SQLite 이벤트 인덱스**(recorder 두 싱크 mcap+SQLite, 이벤트만) · 경계 = 달력일(서버 로컬 TZ·`wall_time_ms`) ·
  카운트+목록 한 인덱스 · 보존 30일 프루닝 · 녹화 결속(FleetPersist blob 과 분리·자기 파일). 실사: mcap 은
  재생 최적화(하루 집계=프레임 해제 비쌈)·Redis 옵션 유일원천 불가·FleetPersist 는 단일행 blob 질의 불가.
- **S1 — 서버 집계 엔드포인트. ✅ Done (#169).**
  **S5** = 인덱스 SQLite 모듈(`timeline_index.rs` — `ops_events` wall_ms 인덱스·summary/list/prune) + 전용
  writer 스레드(recorder 패턴·bounded mpsc·try_record·시간당 프루닝) + serve 틱 루프 세 번째 sink(`update.events`
  →`IndexRow`·`update.wall_time_ms`) + bin 배선(녹화 dir 결속·`OPS_HISTORY_RETENTION_DAYS` 기본 30). 커밋(feat S5).
  **S6** = `GET /timeline/summary?day=…`(count by category/grade + wall 창) · `GET /timeline/list?day=…&cursor=…&limit=`
  (페이지드·newest-first·id 커서). 달력일 경계 = `chrono::Local` 로컬 자정(서버 TZ). WsState `timeline_db`·bearer
  게이트·503·spawn_blocking 읽기 연결·openapi+client 재생성. **실 소켓 통합 테스트 3**(401·503·오늘 카운트·페이징).
  검증 fleet serve **241**+통합·clippy/fmt 0. 커밋(feat S6).
- **S2 — 클라 배선.**
  **S7 ✅ Done (#169) — 카운트.** 심각/경고/정보를 `/timeline/summary`(오늘)에서 소비 — `fleetOpsHistory.ts`
  (`timelineBaseFrom`·`fetchTimelineSummary`·`foldSeverityCounts`=severityOf 동일 규칙)·`opsCounts` 상태+`opsCountsLoaded`
  리듀서·FleetView 훅(접속 1회+15s 주기+알람 시 즉시·503/되감기=null 폴백)·OperationsPanel 소비(없으면 200-cap 파생).
  활성은 그대로. 검증 vitest 227·**fleet-monitor e2e 22/22**(서버 심각 7 이 라이브 파생 1 을 이김·실 스택 브라우저)·tsc/eslint 0.
  **S8 ✅ Done (#169) — 목록 페이징(더 보기).** 카운트=목록 틈 닫음: 패널 피드가 `timeline`(최근) + 서버
  `/timeline/list` older 를 dedup 병합(`opsMore` 상태·`opsRowToEvent`·접속 시 첫 페이지 자동+커서 확보·「더 보기」
  버튼이 id 커서로 older 페이지·소진 시 사라짐·라이브 전용, 되감기는 rewound 유지). 로케일 ko/en/zh(`control.loadMore`).
  검증 vitest **231**·**e2e 23/23**(접속 1페이지→더 보기 2페이지→소진·실 스택). ⚠ 교차 run 벽시계 정밀도(재시작 시
  sim 리셋) 후속. 커밋(feat S8).
- **S3 — 보존·프루닝. ✅ Done (#170).** writer 는 이미 30일 프루닝 중이었으나 **이벤트 흐름에 결속**돼 있었다
  (배치 도착 시에만·cutoff=관측된 최신 이벤트 wall_ms). S3 는 이를 **실 벽시계 기반·유휴 안전**으로 정착:
  - **채널 교체** `tokio::mpsc`→`std::sync::mpsc`(`recv_timeout`) — writer 가 배치 없이도 10분마다 깨어 프루닝 시계를 본다.
  - **startup 프루닝** — 기동 즉시 1회(장기 다운타임 후 복귀한 fleet 이 「오늘」을 stale 행으로 답하지 않게).
  - **시간 기반 주기 프루닝** — 실 `SystemTime::now()` 기준 시간당 1회(이벤트 흐름 무관). `spawn_with`(clock·wake·interval 주입)로 단위 검증 가능화.
  - **기본값 SSOT** — `RETENTION_DAYS_DEFAULT=30` 을 lib 에 두고 bin fallback 이 참조(드리프트 제거).
  - **Master 결정(#170, AskUserQuestion) — mcap↔ops 두 축 유지 + 관계 문서화**: mcap 녹화 보존(`REWIND_RETENTION_HOURS` 24h,
    리와인드 스크럽용)과 ops 인덱스 보존(30d, 하루 이력용)은 **목적·값이 다른 별개 축**. ADR-056 D4 「한 축」 =
    하나의 보존 **관심사**(S4 설정 페이지에서 함께 노출)이지 하나의 **값**이 아니다. ops 인덱스가 mcap 프레임보다
    오래 이벤트 행을 보유하는 것이 인덱스 존재 이유(집계 vs 재생). 관계는 `timeline_index.rs` writer 노트에 명문화.
  - **검증**: writer_tests 3(startup·유휴시계·배치경로, 실 스레드+주입 시계+실 SQLite 파일) — fleet serve **244**(241+3)·clippy/fmt 0.
    **실 바이너리 구동**(verify-by-running): 시드한 stale 행(wall=1000)이 기동 후 프루닝 → 0 · 라이브 patrol 이벤트 4행
    (`MissionStarted`/`TaskStarted`/`ZoneEntryGranted`)이 신규 std-mpsc 채널로 인덱스 적재 · 배너 두 축(mcap 24h/ops 30d) 각각 노출.
- **S4 — 설정 페이지.** 보존 기간 조절 UI. **두 보존 축(`REWIND_RETENTION_HOURS`·`OPS_HISTORY_RETENTION_DAYS`)을 한 화면에 함께 노출**(S3 관계 문서화의 UI 귀결). Master 결정(#170): **fleet 소유·영속·런타임 실효**(콘솔↔fleet 직결, Solution DB/SyncFleet 미경유).
  - **S9 — 백엔드. ✅ Done (#170).** fleet-local `retention_config.json`(파일=SSOT·env=폴백) + 두 라이브 원자값(`Arc<AtomicU64>` ms — recorder·index writer가 프루닝마다 읽어 재시작 없이 반영) + REST:
    - `retention_config.rs`(load_or_init·set·persist temp+rename·dir 보장). recorder/index writer 를 `u64`→`Arc<AtomicU64>` 라이브 읽기로 전환.
    - `GET /config/retention`(any access token) · `PUT /config/retention`(**Administrator+** — `ws_auth::role_at_least_administrator` 사다리) → 두 값 + 읽기전용 경계(`calendar-day` + `boundary_utc_offset_minutes`). 검증 ≥1 → 400, 저장실패 → 500. WsState `retention` 필드(None=녹화 꺼짐 → 503).
    - openapi+client 재생성. 검증: retention_config 유닛 4·ws_auth 사다리 1·rewind 통합 4(503/401/403/200+영속/400)·serve **249**·clippy/fmt 0. **실 바이너리 왕복**(verify-by-running): seed 파일 {30,24} 생성 → GET 200(offset 540) → operator PUT 403 → admin PUT {7,12} 200 → GET·파일 {7,12} 영속 → PUT 0 400.
  - **S10 — UI. ✅ Done (#170).** **⚠ 시안 회신이 자리를 옮겼다 (Master 개입 3건)** — 전역 설정 페이지가 아니라
    **되감기 바 오른쪽 끝 톱니 → 보존 다이얼로그**로 갔다(보존값은 관제[fleet]마다 다르므로 어느 관제를 고치는지가
    화면에 서야 하고, 그 맥락은 라이브 솔루션 셀렉트가 있는 관제 뷰뿐이다). 디자인이 `SettingsView.dc.html` 회수 +
    `RetentionSettings.dc.html`(다이얼로그) 신설.
    - **구현**: `RetentionSettings.tsx`(신규 MUI 다이얼로그 — 스코프 줄·두 필드 스텝퍼·읽기전용 경계·적용됨/실패 칩) ·
      `RewindBar` 톱니 버튼(`onOpenSettings`) · `FleetView` 배선(`opsBase`+`live?.name`) · `fleetOpsHistory` `getRetention`/`putRetention` ·
      `fleetTypes` 타입 재노출 · RBAC `fleet:configRetention`(administrator, 서버 `role_at_least_administrator` 대응 — **시안의
      `role==="administrator"` 대신 등급 사다리로 구현**해 developer 포함) · 아이콘 배럴 `FastRewind`(icon-map §3·§7 ⓐ) · 로케일 ko/en/zh `retention.*` 25키.
    - **검증**: tsc/eslint/vite build 0 · vitest **235**(+4 get/putRetention) · **fleet-monitor e2e 24/24**(신규: 톱니→다이얼로그→
      30/24 표시→7 수정→저장→PUT{7,24}→적용됨→저장 재잠금, 실 Solution 스택+브라우저 verify-by-running).

## #169 접속 시드와의 관계

접속 시드(#169)는 **"즉시 최근 표시"** 층으로 남긴다(붙자마자 최근 활동). 이 태스크는 그 위에
**"오늘 집계·전체 목록"** 층을 얹는다(서버 질의). 둘 다 실 데이터 그대로(합성 없음).

## 정합 원칙

- **카운트 = 목록, 한 원천** (#168 revert 교훈) — 숫자를 열면 서버가 같은 오늘치 목록을 준다.
- **모니터링은 진짜 타임라인 축·실 데이터 그대로** (메모리 `monitoring-timeline-axis-raw-data`).
