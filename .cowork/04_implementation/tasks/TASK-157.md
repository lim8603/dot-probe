# TASK-157 — 되감기 재생기 전환 (MCAP 세그먼트 녹화 + 서버 시킹 + 창 스트리밍)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-157 |
| 관련 Milestone | MS-007 (Solution Client — 관제) · Fleet 서버 동반 |
| 관련 ADR | **ADR-042** (되감기는 다운로드가 아니라 재생기다) · ADR-026 (sans-IO) |
| 담당 | Forge(서버) + Lux(클라) |
| 상태 | **Done (#134 — ①·②·③·④ 완료, ⓪ 은 진단 정정으로 보류·독립 이월. ADR-042 Accepted)** |
| 의존 | ADR-042 · 이월 B35(발원) · B10(파일 자산/배포 형상 — 보존 정책 공유) |
| 발원 | #132 Master 실화면 — *"몇 대 없는데 되감기 누르면 반응이 5초 뒤에 와, 못쓸 수준"* (실측 351 MB · 8.08초) |

---

## 개요

되감기를 **"전 이력 다운로드 후 재생"** 에서 **"서버가 녹화를 들고 클라는 창만 받는 재생기"** 로 바꾼다.
녹화 매체를 Redis(RAM 링)에서 **MCAP 세그먼트 파일**(zstd 청크 압축 + summary 인덱스)로 옮기고,
서버가 시킹(청크 선택·해제)을 담당하며, 클라는 manifest + 재생 헤드 주변 창만 받는다.
구조의 출처는 동영상(GOP/세그먼트) · 게임 리플레이(키프레임 복원) · MCAP(rosbag2) — ADR-042 §Context.

## 현재 형상 (#132~#133 실사)

| 지점 | 파일 | 내용 |
|------|------|------|
| 프레임 생산 | `servers/fleet/src/wire.rs:472` `FleetUpdate` | 매 틱 **전체 스냅샷**. orders 66 KB + missions 21.6 KB, robots 768 B. **⚠ #134 정정**: 220건 = live 대기열 200(`MAX_LIVE_ORDERS` 만석) + 종결 20(`TERMINAL_ORDER_RETENTION` 캡, #123부터) — "종결분 영구 재방송"이 아니라 **적체 재직렬화**가 무게다. 상세 = 조사 문서 §1 정정 |
| 녹화 | fleet `serve` — Redis Stream (`REDIS_URL`) | RAM 링, `REWIND_MAX_ENTRIES = 20_000` (건수만 검사) |
| 재생 API | `servers/fleet/src/serve.rs:1383` `rewind_handler` | `from_ms/to_ms` 범위를 한 JSON 응답으로 |
| 클라 진입 | `client/src/features/fleet/FleetView.tsx:242` `enterRewind` | **`from=0..MAX_SAFE_INTEGER` 전 이력 요청** → 단일 `JSON.parse` |
| 클라 소비 | `fleetRewind.ts` (`frames`, `frameAt`, `playheadMs`) | 전체 프레임 배열을 메모리에 들고 스크럽 |
| 표시 표면 | `FleetView.tsx` `displayRobots/Zones/Chargers/Missions/Orders` | **프레임 소비 계약은 유지된다** — 재생기가 창을 채우는 방식만 바뀜 |

## 기술 조사 확정 사항 (#133)

- **`mcap` 크레이트 v0.25.0** (Foxglove 공식, MIT, 2026-06 릴리즈): `Writer` + `WriteOptions`(zstd/lz4 청크 압축) · `Summary`(summary 섹션 파싱 = 청크 인덱스) · `ChunkReader`(청크 단위 해제) · `MessageStream`(선형) · `sans_io` 모듈.
- **완제품 "시간 시킹 API"는 없다** — `Summary` 의 청크 인덱스(청크별 시작/끝 시각)에서 재생 시각을 덮는 청크를 골라 `ChunkReader` 로 그 청크만 해제하는 **얇은 조립이 우리 몫**(슬라이스 ② 핵심).
- **열린 파일(녹화 중)은 summary 가 없다** — append-only 포맷의 성질. → **세그먼트 회전이 설계 답**: 닫힌 세그먼트 = 시킹 가능, 열린 세그먼트 구간 = Redis 꼬리로 잇는다(HLS 의 라이브 엣지와 동일 구조).
- 메시지 인코딩 = JSON(현 `FleetUpdate` serde 그대로) → Foxglove Studio 에서 원시 검사·플롯 가능(3D 장면은 스키마 작업 후속).
- 타임라인 개요 축은 픽셀 이상 보내지 않는다(M4/LTTB 계열). 1차는 세그먼트 메타(구간·이벤트 수)로 충분.

## 슬라이스 (구현 순서)

**⓪ 프레임 다이어트 — ⚠ 보류 (#134, 진단 정정으로 재분류)**
- 원안("종결분은 프레임을 떠난다")은 진단 오판독 위에 서 있었다 — 종결분은 이미 20건
  캡이라 빼도 ~6 KB. 유효하려면 **대기열 live 행이 떠나야** 하는데 그것은 프레임 계약
  변경이라 별도 안건이다. #134 실사 = 콘솔은 프레임 오더·미션 행을 **개수 집계에만**
  쓰고 행은 그리지 않는다(상세 필드 소비처 0곳) — 행 전체 퇴장 + 집계 카운터가 안전함은
  확인됨. **라이브 WS 경량화 독립 안건으로 이월**(Master 방향 #134: 구조 본체 직행,
  zstd 청크 압축이 적체 중복을 저장 층에서 지우므로 재생기 수락 기준은 ⓪ 없이 성립).

**① MCAP 세그먼트 녹화기 (fleet 서버) — ✅ 완료 (#134)**
- `recorder.rs` 신설: 틱 팬아웃 배치(이벤트+Frame)를 전용 OS 스레드가 받아 열린
  세그먼트에 append. 채널 = kind 별(topic `Frame`/`MissionStarted`…, encoding json),
  `log_time` = sim_ms(ns 환산) — ② 시킹 축. **5분 회전**(`REWIND_SEGMENT_SECS`),
  zstd 청크 압축, 닫힘 = summary 기록 후 `.part`→`.mcap` rename(닫힘 선언), 보존 =
  `REWIND_RETENTION_HOURS`(기본 24 h) 파일명 기준 삭제(우리가 명명한 파일만),
  크래시 잔재 `.part` 는 다음 기동이 입양(선형 판독 가능, summary 만 부재).
  틱 루프는 `try_record` 논블로킹 + 전이 로깅(#130 관용구) — 녹화가 관제를 못 세운다(R4).
- 배선: `spawn_fleet_loop` 4번째 인자 + `bin/serve.rs` env(`REWIND_DIR` 기본
  `./storages/rewind`) + 기동 배너 `rewind: recording to … (MCAP+zstd, segment Ns,
  retention Nh)` / `recording DISABLED (사유)`.
- Redis 스트림은 유지(열린 구간 꼬리) — **MAX 축소는 ② 에서** 창 API 가 닫힌 구간을
  세그먼트로 읽게 될 때 함께.
- 게이트 실적: 단위 4종(회전·왕복·보존 안전·입양) + fleet(serve) **186**/0 + clippy 0 ·
  fmt 클린 + **실기동**(배너 · 15 s 회전 4회 · MCAP 매직 · 강제 종료→재기동 입양).
  R1 해소(mcap 0.25 + zstd, Windows 빌드 그린). **Foxglove 육안 ✅ (#134 Master)** —
  `rewind-1785843506193.mcap` 이 Topics `Frame` 5.07 Hz · 72건 · start 43.4/end 57.6 으로
  열림(manifest 값과 자릿수까지 일치, 5.07 Hz = 72÷14.2 s = 틱 200 ms 정합).

**② 재생 API — 시킹은 서버가 한다 — ✅ 완료 (#134)**
- `replay.rs` 신설 + 라우터 2경로: `GET /rewind/manifest`(세그먼트 구간·건수·**run 인덱스** —
  sim 시계가 재시작마다 반복되므로 sim 역행 = run 경계로 그룹, 스캔은 **footer 만 읽음**) ·
  `GET /rewind/window?at_ms&span_secs`(최신 run 우선 해석 → `Summary` 청크 인덱스가 지목한
  청크만 해제 → 봉인 끝 너머는 Redis 꼬리 이음 → **바이트 상한 32 MB 는 `truncated` 로 선언**,
  침묵 절단 금지). 입양(무 summary) 파일은 선형 폴백으로 재생에 남는다.
- **전송 압축**(tower-http gzip/zstd 협상) — 저장의 zstd 와 같은 구조를 전송에도. 구 `/rewind`
  도 즉시 수혜.
- **계획과 다른 2건(사유 기록)**: 구 `rewind_handler` 대체와 Redis MAXLEN 축소는 **③으로
  이월** — 유일 소비자(콘솔)가 이주하기 전에 계약을 자르면 인터림 UX 후퇴만 생긴다. 전 이력
  경로 소멸은 ③에서 핸들러 소거로 완성.
- 게이트 실적: replay 단위 5종(스캔·run 분리·최신 run 해석·이음새·바이트 상한·입양 선형) +
  실소켓 통합 3종(manifest · 봉인→꼬리 이음 · 503/401) + fleet(serve) **194**/0 + clippy 0 ·
  fmt 클린 + openapi 재생성·클라 코드젠(tsc 0 · vitest 189) + **실기동**(① 세그먼트 4개
  manifest · sim 29 s 창 26건 시킹 · gzip 협상 · 401 게이트).

**③ 클라 재생기 전환 — ✅ 완료 (#134)**
- `enterRewind` = **manifest 한 장**(`rewindEntered` 가 타임라인·헤드를 프레임 없이 세운다 —
  진입의 재료는 녹화의 모양이다). 재생/스크럽 = FleetView 프리페치 효과가 헤드 주변 창을
  당겨 버퍼 통째 교체(`at = head−5s`, span = manifest 계약값, 같은 시작점 재요청 키 차단 —
  녹화 공백 무한 재요청 방지). 타임라인 = **최신 run 만**(`timelineFromManifest` — sim 반복
  축은 섞을 수 없다). 빈 창 = 오류가 아니라 사실. 표시 표면 소비 계약 불변.
- **구 `/rewind` 소거 완료**(핸들러·라우트·openapi·`RewindResponse` — **404 가드 테스트**로
  351 MB 요청이 계약에서 표현 불가) + **Redis MAXLEN = 세그먼트 2×**(열린 꼬리만) +
  `REWIND_WINDOW_MIN` 설정 시 기동 거부(조용한 무시 금지, #113).
- 게이트 실적: vitest **192**(+3) · eslint 0 error · E2E **66/66**(모킹 = manifest/window
  2분기) · fleet(serve) **193**/0 · **실환경 브라우저 실측**(아래 ④).

**④ 마감 — ✅ 완료 (#134)**
- **수락 실측(실스택 브라우저 — vite + fleet TLS + Redis + 실세그먼트)**:
  진입 **114 ms**(기준 1초, 종전 8,080 ms) · 진입+스크럽 총 전송 **278 KB**(종전 351 MB,
  manifest 1.5 KB + 창 2개) · 스크럽 = 창 1회 페치 · 라이브 복귀 정상 · zstd 협상 실동작.
- **8h+ 녹화 실측 근거**: 60 s 세그먼트 ≈ 20–22.5 KB(데모 부하 2로봇+패트롤) → **~1.3 MB/h**,
  24 h ≈ ~30 MB. 적체 만석(#132급 100 KB 프레임) 가정도 zstd ~20:1 → ~18 MB/h.
- ADR-042 **Accepted** 전환 · `deploy/README.md` §Live Rewind 재작성 · B35 종결 ·
  B10 에 디스크 관측 기록.

## 수락 기준 (Master #132 지적의 반증)

1. 되감기 진입이 **1초 이내** 에 화면을 세운다 (실측 8.08초 → ).
2. 전송량이 **재생한 구간에만 비례**한다 (가동 시간 무관 — "단조 증가" 소멸).
3. 교대 근무 길이(8 h+) 녹화가 성립한다 (디스크 실측 동반 — zstd 후 목표: 1 h ≤ 수십 MB).
4. 스크럽이 어느 시각으로든 즉각 이동한다 (시킹 = 청크 1개 해제).
5. ~~라이브 WS 프레임이 다이어트된다~~ **⓪ 보류로 기준에서 제외 (#134)** — 라이브 WS 경량화는 독립 이월 안건.

## 범위 경계 (ADR-042 §범위 밖과 동일)

- 라이브 WS **델타 계약**(키프레임+변경분) = 후속 별도 ADR — zstd 창 압축 후에도 전송이 병목일 때.
- WS 서버-푸시 재생 스트림(배속 연속 재생) = 창 방식과 배타 아님, 후속.
- 정밀 다운샘플(M4/LTTB) · Foxglove 스키마 정식화(3D) · 오브젝트 스토리지(B10) = 후속.

## 리스크 / 확인 필요

| # | 항목 | 대응 |
|---|------|------|
| R1 | `mcap` 크레이트가 우리 워크스페이스 정책(clippy pedantic·MSRV 1.96)과 충돌 | 착수 첫 커밋에서 컴파일·audit 확인. 대안 = 자체 세그먼트 JSON+zstd(인덱스만 자작 — Foxglove 호환 포기) |
| R2 | 열린 세그먼트 ↔ 닫힌 세그먼트 이음새(라이브 엣지) 결함 | 이음새 전용 테스트 + 실환경 라이브 엣지 스크럽 확인 |
| R3 | ⓪ 다이어트로 화면이 잃는 상세(패널 stats·최근 발행) | 착수 시 소비처 전수 실사 → 잃는 것이 있으면 **Master 확인 선행** |
| R4 | 디스크 회전 실패(가득 참)가 녹화를 조용히 세움 | 배너 + 헬스 표면 경고(B31 ⓑ 관용구), 녹화 실패는 관제 기능을 막지 않음 |
