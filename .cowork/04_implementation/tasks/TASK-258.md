# TASK-258 — 되감기 메모리 방식 옵션 (최근 H 시간 = Redis · 오래된 구간 = 파일 · ADR-111)

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#519)** — ADR-111 Accepted · S1 앞 막힘 고침 = 300b 꼬리 정지 원인(응답 기한 없는 Redis 연결) `e7090f96` · S1 서버 몫 = 300c `rewind_probe` 30 s 창 ≈ 180 – 250 ms(#521 · 판 안정 `6ecf766c` #525) · 남음 = S1 콘솔 파싱 시간(Lux) → S2 설정(#528 대조) |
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

## 3. 슬라이스 (리뷰 004 반영 판 · ADR-111 §구현 분해)

| | 내용 | 확인 |
|---|---|---|
| S0 | 설계 리뷰 004(R1 – R7) · 확인 리뷰 005(R1 – R5) 모두 설계 개정으로 처리 · 개정 판 승인 → Accepted | 처리 절 |
| S1 | 기준선 — ~~300b~~ 300c `rewind_probe`(서버 시간 · 바이트) + 콘솔 파싱 시간(Lux) · 300b 는 꼬리 연결이 20:15:33 에 묶여 못 잼 → #519 고침(쓰기 · 읽기 차선 · 기한 · 초과 시 다시 연결) | E7 ① |
| S2 | 설정 활성 · 예약 · 옛 PUT · 파일 보관 하한 · 원장 저장 · 기본 `file` | E6 |
| S3 | `redis-rewind` · 계보 · 봉인 조각 복사기(임시 키 → 검증 → `RENAME`) · 조각 목록 · 프레임 zstd · 정리 분리 · 고아 수거 · 알람 `rewind_memory_short` | E3 · E4 · E5 |
| S4 | 메모리 창 읽기(공개된 조각만 · 읽은 뒤 키 확인 · 같은 예산 · 대체 · 상한 · 적중 계측) | E1 · E2 |
| S5 | `memory` 판 · 운영 문서 표(`deploy/README.md`) · 콘솔 설정 칸 · 알람 번역 = Lux | E7 ② |

## 4. 범위 밖

- 창 하나의 전송량(300 대 30 s ≈ 100 MB · 응답 상한 32 MB) — 되감기 체감 속도의 주원인 후보 · 300b 에서 측정 뒤 별도 결정.
