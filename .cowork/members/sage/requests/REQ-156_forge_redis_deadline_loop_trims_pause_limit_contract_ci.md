# REQ-156 Forge — Redis 응답 기한 · loop 줄임 셋 · 포트 pause 상한 계약 · CI 두 개 · seat.py 마감 읽기

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #521 (처리 = 메인) |
| 범위 | `e7090f96`(Redis 호출이 응답 없으면 기한 안에 실패하고 다음 호출이 다시 연결 · `core/probe-event-stream-redis`) · `d102f25a`(충전 로봇 풀기가 문턱 넘은 충전 로봇이 없으면 즉시 끝) · `d0b46a89`(충전 알람 등급을 키로 조회 · 낼 때만) · `a7eafa86`(추정 로봇이 갈 수 없는 자리의 대기 작업을 자리마다 한 번 조회) · `89606a0a`(TASK-222 S7 계약: 포트 `direct_comm.pause_limit_s` → `ProtocolBody.pause_limit_s` · Solution 검증 · 생성물) · `310dc594`(CI `--no-fail-fast` · 실패 뒤에도 server edges) · `833814b7`(CI macOS 레그가 robot · robot-sim 시험을 뺌) · `6514c5a3` 의 `.cowork/tools/seat.py`(채팅 이름의 「마감」을 읽어 닫힌 세션을 고르지 않음) |
| 렌즈 | ① 정확성 — `e7090f96` 기한 초과 뒤 재연결이 진행 중이던 쓰기 · 읽기 차선의 메시지를 잃거나 두 번 보내지 않는가 · 기한이 정상 지연(큰 창 읽기)을 끊지 않는가 ② loop 줄임 셋이 동작 불변인가(줄인 조건이 옛 결과와 다른 경우가 있는가) ③ 계약 — 비움 = 로봇 기본 300 s · 0 거절 · 설비 단계와 문 통과 둘 다 실리는가 · 옛 포트(키 없음) 호환 ④ CI — macOS 에서 뺀 묶음이 정말 macOS 와 무관한가 · 식이 Windows(pwsh)에서 빈 문자열로 펼쳐지는가 ⑤ seat.py — 「마감」 판정이 오판할 이름 |
| 배경 | 300b 판의 되감기 꼬리 정지 원인(Redis 연결 관리자 응답 기한 없음)과 loop 넘침 고침 · TASK-222 S7 계약은 Pulse(`478dc791`) · Lux(`d9e8c676`)가 이 계약을 소비. 효과 실측은 300c 판에서 |
| 기준점 | `5fdf65f1` — 이 앞의 코드 커밋은 REQ-156 · 157 · 158 로 모두 보냈다 |

## 의심

- `e7090f96`: 기한 초과를 오류로 돌린 뒤 같은 연결의 다른 차선이 그 연결을 계속 쓰는 순간 · 재연결 중 들어온 발행의 순서.
- `a7eafa86`: 대기 5,000 틱 317 → 49 ms 로 줄었는데, 자리 조회로 바꾸며 「갈 수 없음」 판정이 로봇 상태 변화(충전 끝 · 기종 추가)를 따라가는가.
- `833814b7`: `${{ … && '--exclude …' || '' }}` 가 Linux · Windows 에서 정말 빈 인자가 되는가.

## 알려진 한계

- 게이트 = #519 관제 lib 983 / 0 · probe-alarm 30 · probe-event-stream-redis 8(임시 Redis) · clippy(fleet lib · alarm · event-stream-redis) · CI `46655833864` ubuntu · windows 초록. WSL 전체는 미확인.
- `833814b7` 은 아직 CI 에서 돈 적이 없다(Pulse 고침과 함께 macOS · WASM 만 다시 돌릴 예정).
