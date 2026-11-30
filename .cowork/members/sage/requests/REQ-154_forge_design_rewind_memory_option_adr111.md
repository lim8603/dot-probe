# REQ-154 Forge — 설계 리뷰: 되감기 메모리 방식 옵션 (ADR-111)

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #516 |
| 종류 | **설계 리뷰** — 코드 변경 없음. 구현(TASK-258) 전에 설계의 결함 · 빠진 경우 · 더 단순한 길을 찾는다 |
| 범위 | 설계 = `.cowork/03_design_artifacts/adrs/ADR-111_Rewind_Plays_Recent_Hours_From_Memory.md`(Proposed) · Task = `.cowork/04_implementation/tasks/TASK-258.md`. 대조할 지금 코드 = `servers/fleet/src/serve.rs`(`rewind_window_handler` · `rewind_manifest_handler` · `/config/retention` 핸들러 · `REWIND_WINDOW_*` 상수) · `servers/fleet/src/replay.rs`(`resolve_window` · `read_closed_window` · `window_source`) · `servers/fleet/src/recorder.rs` · `servers/fleet/src/retention_config.rs` · `servers/fleet/src/bin/serve.rs`(`event_stream` · `stream_retention` · `live_since`) · `ports/probe-event-stream/src/lib.rs`(`EventStream` · `read_range` · 순서 불변식) · `plugins/adapters/eventstream/probe-event-stream-redis/src/lib.rs`(`XADD MINID` Lua) · `deploy/docker-compose.yml`(redis) · `deploy/run-local-stack.ps1`(Redis 크기 검사). 관련 ADR = ADR-003 · ADR-042(#464 · #496 보강) · ADR-077 ⑤ |
| 렌즈 | ① 두 방식의 답이 같은가(같은 창 요청 → 같은 프레임 · 실행 경계 · H 경계 · Redis 재시작 · 관제 재시작) ② 실행 가르기(sim 시각이 실행마다 0 부터 · 벽시계 · `read_range_between` 의 위쪽 경계가 충분한가) ③ 메모리 산정과 실패 모드(noeviction · `rewind_memory_short` 알람 · 기동을 막지 않는 판단 · RDB 끔의 부작용) ④ 압축의 위치 · 비용(어댑터 안 · 발행 태스크 · 평문/압축 혼재 읽기) ⑤ 설정 계약(`/config/retention` 두 칸 · 다음 기동부터 · `rewind_memory_hours` ≤ `rewind_retention_hours`) ⑥ 도메인 원칙(무언정지 금지 · 부하는 느려짐 · 되감기가 관제를 멈추지 않음) ⑦ 더 단순한 대안이 있는가 |
| 배경 | ADR-003 원안의 Live Rewind(최근 N 분을 Redis 에서 즉시 재생)를 #134(ADR-042)가 MCAP 파일 중심으로 바꿨고, 그 매체 변경은 확인 없이 넘어간 AI 해석이었다(ADR-111 §맥락 ②). Master #516 = 기존 파일 방식은 지우지 않고 `rewind_source = memory | file` 옵션으로. 실측 = 비압축 300 대 3.42 MB/s(24 h 289 GB) · MCAP zstd 1/15 → 압축 저장 300 대 24 h ≈ 20 GB(추정) |
| 기준점 | `1e1a6d77` — develop · ADR-111 옵션 판(이 요청 커밋 직전) |

## 의심

- **E1 「같은 답」이 정말 성립하는가** — 녹화기와 Redis 발행이 같은 배치를 받는가(어느 쪽만 빠지는 경로 · 녹화기 채널이 넘쳐 버리는 프레임 · Redis 발행 실패 · ledger 사본 `seq` 항목의 필터). 다르면 방식에 따라 화면이 달라진다.
- **C4 의 `oldest` 판단** — Redis 의 가장 오래된 항목을 몇 초마다 읽어 둘 때, 그사이 잘라내기로 사라진 구간을 Redis 에 묻는 경우(빈 창 또는 반쪽 창). 경계에서 파일 · Redis 잇기가 프레임을 빠뜨리거나 겹치는가.
- **C2 위쪽 경계** — 지금 실행은 `until = 지금`, 이전 실행은 그 실행의 마지막 벽시계. 관제가 크래시해 마지막 조각이 `.part` 로 남은 실행의 벽시계 끝을 어떻게 아는가(ADR-042 #496 W1 의 `.part` 선형 읽기).
- **C5 알람만 세우고 가동** — 기동 검사를 관제가 할 때 「대수」를 무엇으로 아는가(명단 · 연결 수) · 압축률 상수가 현장 프레임(알람 · 주문 수)에 따라 크게 달라질 때.
- **RDB 끔** — 같은 Redis 에 다른 키(시험 키 · 향후 용도)가 있을 때의 영향 · AOF 는 이미 꺼져 있음.
- **창 전송량(범위 밖으로 둠)** — 300 대 30 s 창 ≈ 100 MB 가 32 MB 에서 잘리는 지금, 메모리 방식으로 읽어도 체감 속도가 달라지지 않을 수 있다. 이 ADR 을 먼저 하는 것이 맞는 순서인지 의견.

## 알려진 한계

- 압축률 1/15 은 MCAP 청크(≈ 프레임 한두 장) 기준 · 항목 단위 압축은 S2 에서 실측한다.
- 대수별 MB/s 는 판 끝 정상 상태 한 시점의 값(판 초반은 더 작다).
- Master 결정 대기 = 현장 기본 H(권고 24 시간).
