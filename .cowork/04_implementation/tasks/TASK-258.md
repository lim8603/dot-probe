# TASK-258 — 되감기 메모리 방식 옵션 (최근 H 시간 = Redis · 오래된 구간 = 파일 · ADR-111)

| 항목 | 값 |
|---|---|
| 상태 | **Planned (#516)** — 설계 = ADR-111 Proposed · Sage 설계 리뷰 REQ-154 요청 · Master 결정(#516) = 메모리 보관 최대 24 시간 · 메모리 설치는 사용자 몫 · 표는 운영 문서에 · 압축 항상(옵션 없음) |
| Milestone | MS-007 Solution Client |
| Intent | INT-005 |
| 담당 | Forge(관제 · 스트림 어댑터 · 스택) · Lux(설정 칸 · 알람 번역) · 검증 = Sage |
| 근거 | Master #516 「레디스를 사용하는 이유가 없잖아?」 → 「파일에서 되돌리기 구현하라고 시킨 적이 없잖아」 → 「원안대로 되돌리는 설계안」 → 「기존꺼 지우는 설계가 아니라 메모리로 처리할지 파일로 처리할지 옵션으로」 → 「설계 끝나면 잘 기록해서 리뷰 세션에 설계 리뷰 요청」 |
| 연결 | ADR-111(이 Task 의 설계) · ADR-042 · ADR-003 · ADR-077 ⑤ · TASK-157(파일 방식 · Done #134) · `servers/fleet/src/{serve.rs,replay.rs,recorder.rs,retention_config.rs,wire.rs}` · `ports/probe-event-stream` · `plugins/adapters/eventstream/probe-event-stream-redis` · `deploy/{docker-compose.yml,run-local-stack.ps1}` |

## 1. 왜

ADR-003 원안의 Live Rewind 는 「최근 N 분을 Redis 메모리에서 즉시 재생」이었다. #134(ADR-042)가 재생 매체를 MCAP 파일로 옮겼는데, 이 매체 변경은 Master 의 지시가 아니라 AI 의 해석이었다(ADR-111 §맥락 ②). 이미 구현한 파일 방식은 지우지 않고, 메모리 방식을 옵션으로 되살린다.

## 2. 실측 (ADR-111 표의 근거)

판 끝 Redis 덤프(최근 600 s) ÷ 시간 폭 · 300a 실제 메모리 비 0.95 · 정상 상태(주문 큐 포화):
- 비압축 MB/s = 50 대 0.43 · 100 대 1.27 · 200 대 2.52 · 300 대 3.42 → 300 대 24 시간 289 GB
- MCAP zstd(300a 조각 67 – 72 MB / 5 분) = 0.23 MB/s ≈ 1/15 → 압축 저장 시 300 대 24 시간 ≈ 20 GB(추정 · S2 에서 확정)
- Redis 기본 `save 60 10000` = 큰 버퍼면 1 분마다 fork(메모리 최대 2 배) → 끔

## 3. 슬라이스

| | 내용 | 확인 |
|---|---|---|
| S0 | 설계 리뷰(Sage REQ-154) 반영 · ADR-111 Accepted(Master 결정은 #516 에 받음) | 리뷰 처리 절 |
| S1 | 설정 `rewind_source` · `rewind_memory_hours`(C1) · 기본 `file` · openapi · 콘솔 생성물 | 설정 왕복 시험 · `file` 회귀 0 |
| S2 | 포트 `read_range_between`(C2) · Redis 어댑터 프레임 압축(C3) | E2 · E3 · 압축률 실측으로 표 갱신 |
| S3 | `memory` 창 읽기 · 경계 잇기 · 실패 대체(C4) | E1 · E4 |
| S4 | 잘라내기 · 기동 검사 · 알람 `rewind_memory_short` · compose `--save ""`(C5) · **운영 문서에 대수 × 보관 시간별 메모리 표**(`deploy/README.md`) | E5 · 표 = S2 실측 압축률 |
| S5 | 판 확인(E6 · 두 방식 창 응답 시간 · 뒤로 연속 누름) · 콘솔 설정 칸 · 알람 번역 = Lux | 판정 기록 |

## 4. 범위 밖

- 창 하나의 전송량(300 대 30 s ≈ 100 MB · 응답 상한 32 MB) — 되감기 체감 속도의 주원인 후보 · 300b 에서 측정 뒤 별도 결정.
