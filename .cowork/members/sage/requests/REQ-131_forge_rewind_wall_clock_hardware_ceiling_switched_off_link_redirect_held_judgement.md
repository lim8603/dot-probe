# REQ-131 Forge — 되감기 벽시계 계약 · 하드웨어 상한 신고 · 꺼진 링크 피하기(B58) · 다시 운반 표시 칸 · 예외 대기 로봇 짐 판정 · 늦은 사본

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #496 |
| 범위 | Forge 커밋 여섯 — `f0951244` · `bac2fc69` · `87ff652d` · `15a451b2` · `6a1a5610` · `48408ca8`(아래 표) · 경로 `servers/fleet/src/{fleet_core,recorder,replay,serve,wire,openapi,runtime,timeline_index,payload_hold,readiness,robot_handover,snapshot}.rs` · `servers/fleet/src/fleet_core/wait_bench.rs` · `servers/fleet/tests/{rewind,held_missions}.rs` · `ports/probe-fleet-interface/src/{handover,lib}.rs` · `plugins/adapters/interfaces/probe-fleet-interface-conduit/{proto/conduit.proto,src/handover.rs,src/lib.rs}` · `servers/robot/src/fleet_link.rs`(자리만) · `servers/fleet/openapi.json` · `client/src/api/generatedFleet.ts`(생성물). 대조 기준 = ADR-042 #496 보강(W1 – W4) · ADR-099 Am.7 · ADR-068 결정 6 #496 개정 · ADR-103 · ADR-106 D3 · ADR-056 · 리뷰 `review_2026-11-25_001.md` 처리 절 |
| 렌즈 | 안전(꺼진 링크를 지나는 로봇 · 정지 거리 판정 · 급정지 없음) · 오더 유실(취소가 재계획으로 이어지는가 · 실패로 세지 않는가) · 무언정지(꺼진 링크 뒤 길이 없을 때) · 결정론 · 녹화 파일 형식 호환(옛 이름 · 크래시 `.part`) · 벽시계 ↔ 시뮬레이션 환산 정확성 · 비용(틱마다 도는 판정 · 녹화기) |
| 배경 | 되감기 = Master 가 여러 번 지적한 「진행바 늘 10 분」의 서버 몫(콘솔 = REQ-133 · 실화면 증거 `storages/e2e/shots/498-rewind/`). 하드웨어 상한 = 「속도 게이지가 0.6 – 0.8 m/s 에 꽉 참」의 계약(로봇 값 = REQ-132 `46c96780`). B58 = Master 가 링크를 껐는데 로봇이 지나간 일(#493) · 결론 = 좌석 논의 → Master 승인. 실스택 B58 드릴은 Pulse 진행 중(`pulse/b58-drill`) |
| 기준점 | `a68c0ba4` — develop · 메인 #493 마감 (REQ-132 Pulse · REQ-133 Lux 와 같은 기준점) |

## 커밋

| 커밋 | 무엇 | 결정 |
| --- | --- | --- |
| `f0951244` | REQ-128 R1 = 예외 대기 미션은 보류의 판정으로(진행 판정을 다시 하지 않음) · `laden` 만 present · `carrying_robots` = 판정 ∪ 보류 로봇 / R2 = 정상 종료한 충전 · 파크 · 대기 · 재진입의 태스크를 `ended_tasks` 에 | ADR-035 · 리뷰 처리 절 |
| `bac2fc69` | 녹화기 = 배치 + 프레임 벽시계 · 봉인 이름 `-r<run>-<from>-<to>` · 메타데이터 `probe.rewind` 대응표 · `scan` run_id · 벽시계 범위 · `seek_wall` · `resolve_window` · `RunClock` · manifest `current_run` · `retention_secs` · window `at_wall_ms` · 응답 `run_id` · `sim_from_ms` · `GET /rewind/marks`(운영 이력 색인 칸 묶기) | ADR-042 #496 |
| `87ff652d` · `15a451b2` | `AnnouncedLimits`(축 일곱 · 천분의 일 u32) · `RobotAnnounce.hardware` · proto 9 · `GET /robots/{id}/drive-limits` 의 `hardware` · 시험 분리 | ADR-099 Am.7 |
| `6a1a5610` | `steer_off_switched` · `switched_off_ahead` · `grow_release` 가 켜진 그래프에 없는 구간으로 늘지 않음 · 충전 여정 취소 = 실패 충전 아님 · `robot_passed_switched_off` | ADR-068 결정 6 #496 |
| `48408ca8` | `Redirect.by`(토큰 sub) · `redirect_of` · `RobotLive.redirect` | TASK-214 A1-3 |

## 의심

- **① `6a1a5610` 정지 거리 판정**: `way < stopping_way_by(speed, decel)` 의 속도 · 감속 출처(보고가 없으면 0.5 m/s²) · 경로 진행을 모를 때(`Unsaid`) 다음 노드 추정 · 시작 노드에 선 로봇 판정(`node_at`) · 꺼진 링크 뒤 다른 길이 없을 때 로봇이 어디서 멈추고 무엇이 알리는가 · 같은 틱에 돌아가기(`reroute_blocked`)와 겹치는가 · 다시 보낸 태스크가 같은 링크로 다시 계획되는 길(오버라이드가 켜졌다 꺼짐).
- **② `6a1a5610` 창 상한**: `grow_release` 가 `world.drives` 로 자르는 자리 — 문 통과 · 정지 금지 노드 규칙(`release_end`)과 순서 · 처음 창(`attach_route`)은 계획 때 그래프라 안전한가.
- **③ `bac2fc69` 환산**: 대응표 1 초 표본 · 세그먼트 사이 틈 · 시계를 뒤로 돌린 경우(두 실행이 같은 벽시계를 주장) · 옛 이름 세그먼트의 근사 벽시계 · `.part` 의 `publish_time` · 지금 실행의 최근 900 쌍 밖 · `RunClock` 잠금이 틱 루프를 막는가.
- **④ `bac2fc69` marks**: SQLite 의 단일 `MAX()` 와 bare column 의존 · `RANK_STEP` 곱셈 범위 · 칸 경계 · 큰 구간(수 일)의 질의 비용.
- **⑤ `f0951244`**: 보류 · 진행 판정이 갈리는 경우 프레임 · 충전 보호 집합 · `ended_tasks` 가 재접속 판정(`reported_task_variant`)을 `unknown` → `ended` 로 바꾸는 효과.
- **⑥ `48408ca8`**: `by` 에 실리는 토큰 sub 가 화면에 나가도 되는 정보인가 · 다시 운반이 끝나는 모든 길(정리 · 취소)에서 칸이 비는가.

## 알려진 한계

- WSL 게이트 · 원장 DB 시험은 이 커밋들 뒤 돌지 않았다(Windows `probe-fleet-server --features serve` 1,329/0 · workspace clippy 두 모양 깨끗).
- 안전 구역(켬)이 경로를 막는 경우 · 재진입 이동은 B58 범위 밖(이월 B58 남은 몫).
</content>
