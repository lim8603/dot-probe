# Live Rewind 재생기 아키텍처 — MCAP 세그먼트 녹화 · 서버 시킹 · 창 스트리밍

> **작성**: 2026-08-04 (#133 조사) · **구현·개정**: 2026-08-05 (#134, 전 슬라이스 완료)
> **성격**: 기술 문서 — 구조·구현·검증의 기록. 결정 SSOT = ADR-042 (Accepted) · 구현 이력 = TASK-157 (Done)
> **발원**: 관제 되감기 성능 문제 (B35 — 실측 351 MB · 8.08초, #132 Master 실화면 지적)

---

## 1. 문제 정의

관제 화면의 Live Rewind 가 실사용 불가 수준이었다 (버튼 → 첫 반응 8.08초).

| 단계 | 실측 (#132) | 원인 |
|------|------|------|
| 클라이언트 요청 | `from_ms=0 & to_ms=MAX` | 창(window) 없이 **전 이력 요청** |
| 서버 응답 | 351 MB (3,600 프레임) | 상한이 건수만 검사 (바이트 무력) |
| 프레임 크기 | ~100 KB/프레임 | 매 틱 전체 스냅샷 재직렬화 |
| 브라우저 | 8.08초 | 351 MB 다운로드 + 메인 스레드 단일 `JSON.parse` |

근본 원인은 **전송 구조**다 — 재생하기 전에 녹화 전체를 클라이언트로 옮긴다.
동영상으로 치면 "2시간짜리를 보려고 2시간 분량을 먼저 다 받는" 구조. 초기 검토안
(프레임 다이어트 / 서버 샘플링 / 델타 인코딩)은 증상 축이었고, 방향은 Master 가
재정의했다: *"동영상처럼 재생하는 구조 또는 이에 준하는 기술적 해법이 있을 것."*

**프레임 크기의 정정 (#134 코드 실사)** — 프레임 ~100 KB 의 정체는 "종결 개체의
영구 재방송"이 아니라 **대기열 재직렬화**다. 실측 220건 = live 적체 200
(`MAX_LIVE_ORDERS` 만석) + 종결 20 (`TERMINAL_ORDER_RETENTION` 캡, #123부터 존재) —
두 상수의 합과 정확히 일치한다. 프레임 한 장은 가동 시간이 아니라 적체에 비례하고
큐 가드가 ~100 KB 에서 상한을 만든다. 가동 시간에 비례하는 것은 **녹화 총량**
(351 MB/h)이다. 이 정정으로 프레임 다이어트는 되감기와 분리된 독립 안건(이월 B38 —
라이브 WS 대역)이 되었고, 재생기 구조는 다이어트 없이 자립한다 (§4 압축 실측 참조).

## 2. 선례 조사 — 네 갈래가 같은 구조로 수렴한다 (#133)

- **동영상 스트리밍 (GOP · HLS/DASH)** — 저장 = 키프레임 + 델타, 재생 = 세그먼트
  단위 온디맨드, 시킹 = 인덱스로 근처 키프레임 탐색. 전송은 "본 만큼"에만 비례.
- **게임 리플레이 / 넷코드** — 링 버퍼 스냅샷 + 델타 압축, 재생 = *"가장 가까운
  키프레임에서 세계를 복원하고 기록을 전진 적용"* (US6699127 에 명문화).
- **이벤트 소싱 / DB 복구 (WAL · PITR)** — 로그가 진실, 스냅샷은 최적화. 전제는
  재생 결정론 — Probe 는 ADR-026 (sans-IO) 으로 이미 보유.
- **로보틱스 실물 — MCAP (rosbag2 기본 포맷)** — 청크 단위 · 인덱스 보유 ·
  append-only 컨테이너. 청크별 zstd/lz4 압축, 타임스탬프 시킹 (파일 끝 summary 의
  청크 인덱스). Master 현장 실증: *"rosbag2 몇십 GB 도 잘 표현했었어."* 몇십 GB 를
  견딘 것은 RAM 링이 아니라 **압축 + 인덱스를 가진 파일**이다.

수렴 구조:

```
저장:   시간 인덱스를 가진 압축 세그먼트 파일        ← MCAP / rosbag2
전송:   재생 헤드 주변 창(window)만 온디맨드          ← 동영상 세그먼트
시킹:   인덱스 → 해당 청크만 해제                     ← GOP / 게임 리플레이
전제:   재생의 결정론                                  ← 이벤트 소싱 (ADR-026 보유)
```

Probe 에 유리한 성질 하나 — 프레임이 이미 **매 틱 전체 스냅샷**이라 모든 프레임이
키프레임(I-frame)이다. GOP 의 "키프레임 찾고 델타 전진 적용" 중 **델타 복원 단계가
통째로 필요 없고**, 시킹은 청크 하나를 해제해 프레임을 집는 것으로 끝난다. 프레임 간
중복(대기열 재직렬화)은 zstd 청크 압축이 저장 층에서 지운다 — 델타 인코딩을 후속으로
미룰 수 있는 근거다.

## 3. 핵심 구조

### 3.1 컴포넌트 배치

```mermaid
flowchart LR
  subgraph FLEET["probe-fleet-server (serve 엣지)"]
    TICK["틱 루프 — FleetUpdate 조립"]
    PUB["퍼블리셔 태스크 (기존)"]
    REC["녹화기 스레드 — recorder.rs"]
    API["재생 API — replay.rs + serve.rs\nGET /rewind/manifest\nGET /rewind/window?at_ms&span_secs"]
  end
  REDIS[("Redis Stream\n= 라이브 꼬리 (열린 세그먼트 구간만)")]
  STORE[("storages/rewind/\nrewind-&lt;wall_ms&gt;.mcap 세그먼트\nzstd 청크 + summary 인덱스")]
  CLIENT["클라 재생기 (fleetRewind/fleetSlice/FleetView)\nmanifest → 타임라인 · window → 창 버퍼"]

  TICK -->|"batch = 이벤트들 + Frame(JSON)"| PUB
  TICK -->|"같은 batch (논블로킹 try_send)"| REC
  PUB -->|XADD| REDIS
  REC -->|"append → 회전 → 봉인"| STORE
  API --> STORE
  API --> REDIS
  CLIENT --> API
```

선례 대응:

| 구성 | 선례 | 역할 |
|---|---|---|
| 5분 세그먼트 + 회전 | HLS 세그먼트 / rosbag2 파일 분할 | 전송·시킹·보존의 단위 |
| `.mcap.part` → 봉인 시 summary 기록 후 `.mcap` rename | MCAP append-only 성질 | "닫힘 = 시킹 가능"을 파일명이 선언 |
| Redis 꼬리 | HLS 라이브 엣지 | 열린 세그먼트엔 인덱스가 없으므로 최근 구간은 RAM 이 잇는다 |
| 시간 기준 보존 삭제 (24h) | 링 버퍼 | 교대 길이(8h+) 녹화가 디스크에서 성립 |
| 매 프레임 = 키프레임 | GOP I-frame | 델타 복원 없음 — 시킹이 청크 1개 해제로 종료 |
| gzip/zstd 전송 협상 | HTTP content negotiation | 저장 압축의 전송판 — 반복 JSON ~20:1 |

녹화기는 포트/플러그인이 아니라 serve 엣지 모듈이다 — Redis 어댑터는 `EventStream`
포트 뒤의 교체 가능한 드라이버지만, 녹화기의 계약은 **MCAP 파일 포맷 그 자체**
(Foxglove 로 열리는 것이 가치)라 추상화할 두 번째 구현이 없다.

### 3.2 시퀀스 — 녹화

```mermaid
sequenceDiagram
  participant T as 틱 루프
  participant R as 녹화기 스레드
  participant FS as storages/rewind/

  T->>R: try_send(batch) — 백프레셔 시 드롭, 틱은 절대 안 막힘
  R->>FS: 열린 세그먼트에 append (zstd 청크)
  Note over R: 벽시계 5분 경과 = 회전
  R->>FS: finish() — summary(청크 인덱스) 기록
  R->>FS: rename .part → .mcap (봉인 선언)
  R->>FS: 보존 스윕 — 24h 지난 세그먼트 삭제
  R->>FS: 새 .part 열기
```

### 3.3 시퀀스 — 재생 진입과 시킹

```mermaid
sequenceDiagram
  participant C as 클라 재생기
  participant A as 재생 API
  participant S as 세그먼트 파일들
  participant RD as Redis 꼬리

  C->>A: GET /rewind/manifest
  A->>S: 파일명 + summary 풋터만 훑기
  A-->>C: 세그먼트 목록(구간·건수·run) — 수 KB, 타임라인 즉시 성립
  C->>A: GET /rewind/window?at_ms=t&span_secs=30
  alt t ∈ 봉인 세그먼트
    A->>S: 청크 인덱스 → t 를 덮는 청크만 zstd 해제
    A-->>C: 그 창의 프레임들 (+truncated 플래그)
  else t ∈ 열린 구간 (라이브 엣지)
    A->>RD: XRANGE
    A-->>C: 그 창의 프레임들
  end
  C->>C: 창 버퍼로 스크럽/재생 + 헤드 접근 시 프리페치
```

"전체 선전송"은 이 구조에서 경로 자체가 소멸한다 — 클라가 받는 최대치는
(manifest 수 KB) + (재생한 창들)이고, 구 `GET /rewind` (전 이력)는 계약에서
삭제되어 404 가드 테스트가 재발을 막는다.

## 4. 구현

### 4.1 녹화기 — `servers/fleet/src/recorder.rs` (슬라이스 ①)

- **입력**: 틱 루프의 팬아웃 배치(도메인 이벤트들 + `Frame` = `FleetUpdate` JSON)를
  Redis 퍼블리셔와 **같은 배치로** 수신 (한 번 조립, 두 싱크). 전용 OS 스레드 +
  유계 채널(`try_send`) — 디스크가 밀려도 틱 루프는 절대 막히지 않는다 (R4).
- **MCAP 매핑**: 채널 topic = 엔트리 kind (`Frame`, `MissionStarted`, …) ·
  encoding `json` · `log_time` = sim ms → ns (시킹 축) · `publish_time` = 벽시계.
- **세그먼트**: 파일명 `rewind-<wall_ms 13자리>.mcap` (사전순 = 시간순). 쓰는 동안
  `.mcap.part`, 봉인 = `finish()` 로 summary(청크 인덱스) 기록 + flush + rename.
  회전 주기는 벽시계 기준 `REWIND_SEGMENT_SECS` (기본 300 s).
- **보존**: 회전 시마다 파일명 스탬프 기준 `REWIND_RETENTION_HOURS` (기본 24 h)
  초과분 삭제. **우리가 명명한 파일만** 후보 — 파싱 불가 이름은 남의 파일이다.
- **크래시 복구**: kill -9 급은 `.part` 를 남긴다 (flush 된 청크는 온전, summary 만
  부재). 다음 기동이 `.mcap` 으로 입양 — 선형 판독으로 재생에 남는다. 정상 종료는
  채널 닫힘 → 마지막 세그먼트 봉인. 참고: `mcap::Writer` 는 `Drop` 에서도
  `finish()` 를 부르므로 summary 없는 파일은 진짜 크래시에서만 생긴다.
- **가시성**: 기동 배너가 녹화 상태를 말한다 (`rewind: recording to … (MCAP+zstd,
  segment Ns, retention Nh)` / `recording DISABLED (사유)`) — 조용한 미녹화 금지
  (#132 포트 배너 교훈). 싱크 실패는 전이 시에만 로그 (#130 관용구).
- **의존성**: `mcap` v0.25.0 (Foxglove 공식, MIT), zstd feature 만 (lz4 off — 코덱
  하나만 바이너리에). `tower-http` compression (기존 전이 의존의 feature 승격).

### 4.2 재생 읽기 — `servers/fleet/src/replay.rs` + `serve.rs` (슬라이스 ②)

- **스캔 (manifest 의 재료)**: 세그먼트마다 **풋터만** 읽는다 — mcap sans-IO
  `SummaryReader` 가 요청하는 범위만 파일에서 시킹 (녹화 본문은 읽지 않음). 288개
  (24h/5min) 세그먼트도 싸다. summary 없는 입양 파일은 선형 스캔 폴백으로 범위·건수
  산출, `seekable: false` 로 표기.
- **run 그룹** — sim 시계는 서버 재시작마다 0부터 반복되므로 세그먼트 sim 범위가
  run 간 겹친다. 벽시계 순서에서 **sim 역행 = run 경계**로 그룹하고, 창 해석은
  요청 구간을 덮는 **최신 run 우선** (같은 "sim 00:05"를 주장하는 두 녹화 중 새것).
- **시킹 조립** (크레이트에 완제품 없음 — 우리 몫): 대상 run 의 세그먼트에서
  `Summary` 청크 인덱스 중 `[at, at+span]` 과 교차하는 청크만 `stream_chunk` 로
  해제 → `log_time` 필터. 봉인 끝 너머는 Redis `read_range` 로 이음 — 단
  `sim > 봉인 끝` 필터가 이전 run 창에 현재 run 꼬리가 섞이는 것을 구조적으로 막는다.
- **API 계약** (openapi 등재, 클라 코드젠 소비):
  - `GET /rewind/manifest` → `{ segments: [{file, wall_start_ms, sim_from_ms,
    sim_to_ms, entries, seekable, run}], has_live_tail, default_span_secs,
    max_span_secs }`
  - `GET /rewind/window?at_ms&span_secs` → `{ entries: [{sim_time_ms, kind,
    payload}], truncated }` — 바이트 예산(32 MB pre-compression)이 자르면
    `truncated: true` 로 **선언**한다 (침묵 절단 금지).
  - 인증 = `/ws` 와 같은 bearer (ADR-029) · CORS + preflight · **gzip/zstd 전송
    협상** (반복 프레임 JSON ~20:1).
- **구 표면 정리**: `GET /rewind` 소거 (404 가드 테스트) · Redis MAXLEN =
  `REWIND_SEGMENT_SECS` × 5 fps × 2 (열린 꼬리만) · `REWIND_WINDOW_MIN` 은
  설정돼 있으면 **기동 거부** (운영자가 믿는 노브를 조용히 무시하지 않는다).

### 4.3 클라 재생기 — `fleetRewind.ts` / `fleetSlice.ts` / `FleetView.tsx` (슬라이스 ③)

- **진입 = manifest 한 장**: `rewindEntered` 가 타임라인(최신 run 범위 +
  라이브 꼬리면 "지금"까지)과 재생 헤드(우단 −6 s 또는 트랙 클릭 지점)를 프레임
  없이 세운다. 진입의 재료는 녹화의 **모양**이지 프레임이 아니다.
- **창 버퍼**: `frames` 는 전체 이력이 아니라 헤드 주변 창이다. FleetView 프리페치
  효과가 헤드가 버퍼 밖이거나 앞 여유가 얇아지면 `window(at = head − 5 s)` 로 버퍼를
  통째로 교체한다. 같은 시작점 재요청은 키로 차단 — 녹화 공백(일시정지 구간)에서
  빈 응답을 두고 무한 재요청하지 않는다. 빈 창은 오류가 아니라 사실이다.
- **표시 계약 불변**: `frameAt(버퍼, 헤드)` → 표시 표면(`displayRobots/…`)의 소비
  계약은 그대로 — 재생기가 창을 채우는 방식만 바뀌었다.

## 5. 검증·테스트 결과 (#134)

### 5.1 수락 기준 실측 — 실스택 브라우저 (vite + fleet TLS + Redis + 실세그먼트)

| 기준 (TASK-157) | 목표 | 실측 | 종전 (#132) |
|---|---|---|---|
| 되감기 진입 | 1초 이내 | **114 ms** (manifest 1.5 KB) | 8,080 ms |
| 전송량 | 재생 구간 비례 | 진입+스크럽 총 **278 KB** (창 2개) | 351 MB (전 이력) |
| 스크럽 | 즉각 | 창 1회 페치 = 시킹 완료 | 클라 전체 배열 탐색 |
| 8h+ 녹화 | 성립 | **~1.3 MB/h** (60 s 세그먼트 20–22.5 KB, 데모 부하) → 24 h ≈ 30 MB | RAM 351 MB/h — 불성립 |

적체 만석(#132급 100 KB 프레임) 가정도 zstd ~20:1 → ~18 MB/h. 라이브 복귀·zstd
전송 협상·bearer 게이트까지 브라우저에서 실측 확인.

### 5.2 테스트 스위트

| 층 | 내용 | 결과 |
|---|---|---|
| recorder 단위 (4) | 회전이 이전 세그먼트를 봉인(summary 존재) · kind/payload/log_time 왕복 · 보존이 자기 파일만 삭제 · 크래시 `.part` 입양 | 그린 |
| replay 단위 (5) | 스캔 wall 정렬 + run 분리 · 모호한 sim 은 최신 run · 세그먼트 이음새 관통 · 바이트 예산 truncated 선언 · summary-less 선형 재생 | 그린 |
| HTTP 통합 (실소켓, 6) | manifest 형상 · 봉인→라이브 꼬리 이음 · 401 게이트 · 503 (녹화 미구성) · CORS/preflight · **구 `/rewind` 404** | 그린 |
| 전체 게이트 | fleet(serve) **193**/0 · clippy 0 (workspace `-D warnings`) · vitest **192** · eslint 0 err · **E2E 66/66** | 그린 |
| 실기동 | 배너 · 15 s 회전 ×4 · MCAP 매직 · 강제 종료 → 재기동 입양 · manifest 가 이전 run 을 run 인덱스로 분리 | 확인 |
| **Foxglove Studio** | `rewind-1785843506193.mcap` → Topics `Frame` 5.07 Hz · 72건 · start 43.4 / end 57.6 — manifest 값과 전항 일치 (5.07 Hz = 72÷14.2 s = 틱 200 ms 정합) | **Master 육안 확인** |

### 5.3 구현이 가르쳐 준 것

- **진단은 상수와 대조하라** — 실측 220 = `MAX_LIVE_ORDERS`(200) +
  `TERMINAL_ORDER_RETENTION`(20). 구성 숫자가 상수 합과 일치하면 그 상수들이 진단이다.
- **`Writer::drop` 은 `finish()` 를 부른다** — "크래시 시뮬레이션"을 drop 으로 만들면
  summary 가 생겨 버린다. 진짜 크래시 형상(청크 뒤 절단)은 풋터 읽기가 **Err** 를
  내므로(None 아님), Err 를 죽은 파일로 읽으면 입양분이 재생에서 빠진다 — 선형 폴백.
- **크래시는 버퍼링 중이던 마지막 청크(≤ chunk size)를 잃는다** — 실기동에서 강제
  종료 잔재가 94 B (헤더만)였고, 스캔이 "메시지 0건"으로 정당하게 걸렀다.

## 6. 운영

| 환경 변수 | 기본 | 의미 |
|---|---|---|
| `REWIND_DIR` | `./storages/rewind` | 세그먼트 디렉터리 (#115 자산 루트 관례) |
| `REWIND_SEGMENT_SECS` | 300 | 세그먼트 회전 주기 — Redis 꼬리 MAXLEN 도 이 값을 따른다 |
| `REWIND_RETENTION_HOURS` | 24 | 봉인 세그먼트 보존 시간 |
| `REDIS_URL` | (없음) | 라이브 꼬리 — 없으면 봉인 이력만 재생, 라이브 엣지 없음 |
| `REWIND_WINDOW_MIN` | **은퇴** | 설정 시 기동 거부 (ADR-042 ③) |

기동·재생 절차 원문 = `deploy/README.md` §Live Rewind. 디스크 관측은 이월 B10 에
기록 (오브젝트 스토리지 이관 판단 시 함께).

## 7. 남긴 것 (범위 밖 · 이월)

- **B38 — 라이브 WS 프레임 경량화** (⓪ 의 후신): 오더·미션 행 전체 퇴장 + 집계
  카운터. 되감기와 무관한 순수 대역 안건 (콘솔이 행을 집계에만 씀은 실사 확인).
- **녹화 공백 앵커**: sim 일시정지 구간으로 스크럽하면 창이 앵커 프레임 없이 빌 수
  있다 (플레이어는 최근접 프레임 폴백). 필요 시 서버가 `at` 직전 프레임을 동봉.
- ADR-042 §범위 밖: 라이브 WS 델타 계약 (별도 ADR) · WS 서버-푸시 연속 재생 ·
  M4/LTTB 정밀 다운샘플 · Foxglove 3D 스키마 정식화 · 오브젝트 스토리지 (B10).
- 교차 run 탐색 UI (지난 기동의 녹화 열람) — 파일·manifest 는 이미 담고 있고,
  타임라인이 최신 run 만 그린다.

## 8. 출처

- 게임 리플레이 키프레임·시킹 특허: [US6699127 — Real-time replay system for video game](https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/6699127)
- 넷코드 스냅샷·델타 압축: [Netcode Series Part 2 — Data Channels](https://medium.com/@geretti/netcode-series-part-2-data-channels-c12e9a238800)
- 이벤트 소싱 재생·스냅샷: [Event Sourcing in Backend Systems](https://thebackenddevelopers.substack.com/p/event-sourcing-in-backend-systems-3e7)
- MCAP 포맷 평가: [Evaluation of robotics data recording file formats (Hurliman, 2021)](https://mcap.dev/files/evaluation.pdf)
- MCAP 제품 페이지: [MCAP | Foxglove](https://foxglove.dev/product/mcap) · [MCAP vs ROS1 bag index performance](https://foxglove.dev/blog/mcap-vs-ros1-bag-index-performance)
- rosbag2 MCAP 스토리지: [rosbag2_storage_mcap (ROS docs)](https://docs.ros.org/en/iron/p/rosbag2_storage_mcap/)
- Rust 크레이트: [docs.rs/mcap (v0.25.0)](https://docs.rs/mcap/latest/mcap/)
- M4 논문: [M4: A Visualization-Oriented Time Series Data Aggregation (VLDB 2014)](http://www.vldb.org/pvldb/vol7/p797-jugel.pdf)
- LTTB 계열: [MinMaxLTTB (arXiv 2305.00332)](https://arxiv.org/pdf/2305.00332) · [tsdownsample (arXiv 2307.05389)](https://ar5iv.labs.arxiv.org/html/2307.05389)
- 기록·재생 디버깅 일반론: [Record and replay debugging (Wikipedia)](https://en.wikipedia.org/wiki/Record_and_replay_debugging)
- SCADA VCR 재생 사례: [Ignition SCADA — Historical Data Animation and VCR Playback](https://industrialmonitordirect.com/blogs/knowledgebase/implementing-historical-data-animation-and-vcr-playback-in-ignition-scada)
