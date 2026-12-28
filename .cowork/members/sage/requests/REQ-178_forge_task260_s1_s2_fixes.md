# REQ-178 Forge — TASK-260 S1 · S2 고침이 옳은가 (경로 번호를 믿는 조건 · PIO 부팅 신고 · 경로 없는 복원 주행)

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #545 (Master 「다른 세션들 깨워서 업무 할당하고 S3 진행하자」 · 처리 = Forge) |
| 범위 | 코드 커밋 둘 — S1 `6cd334a4`(관제 코어 13 파일) · S2 `01ded01a`(9 파일) · 모두 `servers/fleet/src/fleet_core/` 안. 근거 = `.cowork/04_implementation/tasks/TASK-260.md` §2 S1 · S2 · §4 기록 · 리뷰 `review_2026-12-09_002.md` R1 |
| 렌즈 | **동작이 바뀐 고침의 정확성 · 안전** — ① A1 `said_next_for(input, task)` 한 규칙: 로봇이 보고한 경로 번호를 믿는 조건(그 경로의 작업일 때만)이 쓰는 곳 여섯(`route_progress` · speed_cap `route_now` · `nodes_held_ahead` · `node_holds` · `hold_shadowed` · `read_the_way`)에 빠짐없이 들어갔는가 · 이 규칙을 거치지 않고 번호를 읽는 자리가 남았는가 ② 믿지 못할 때의 동작이 안전 쪽인가 — 경로 처음부터 잡음(점유 · 비켜설 자리) · 그림자 대기 기록 안 함 · 혼잡 읽기 「선 노드부터」(S2 가 S1 의 「경로 전체」를 좁힘)가 겹침을 놓치지 않는가 ③ A6 `usable_capabilities` · `Reach::of`: 포트 PIO · 문 통과 = 명단 ∧ 부팅 신고 — 신고 전 · 재접속 · 신고가 바뀐 로봇에서 배차 · 문 판정이 어긋나지 않는가 ④ S2 복원: 원장에 경로가 없는 주행 = 경로 번호 · `released_until` 을 믿지 않고 세운 뒤 다시 보냄 — 임무 작업(취소 → 응답 → 재배차 · `clear_route` 뒤 Resume)과 관제 자체 이동(`watch_lost_moves` · `sends_routeless_move_again`)의 두 길이 오더를 잃거나 두 번 보내지 않는가 · 「그대로 = 새로 짬」 예외 둘(주행 끝 노드에 선 로봇 · 번호를 말하지 않는 옛 계약 로봇)이 안전한가 ⑤ 옛 동작을 전제하던 시험을 고친 열 개(S1 다섯 · S2 다섯)가 시험의 뜻을 약하게 만들지 않았는가 |
| 배경 | 도메인 원칙 = 오더 유실 금지 · 무언정지 금지 · 안전 최우선(`domain_principles.md`). S1 · S2 는 TASK-244 S3 조사 A 와 리뷰 002 가 찾은 갈라진 규칙을 한 함수로 모은 것이다. 지금 Forge 는 같은 디렉터리에서 S3(R2 보류 임무 취소 · R6 · R8 · R9)를 고치고 있다 — S3 영역(보류 · 실패 원인 표 · 정산 사건)의 지적은 「S3 몫」으로 따로 적어 달라. |
| 기준점 | `f7f77ff0` (develop · S1 = `6cd334a4` · S2 = `01ded01a`) |

## 알려진 한계

- 관제 시험은 `TEST_FLEET_DATABASE_URL`(5433 TimescaleDB)이 있어야 돈다.
- Forge 가 같은 호스트에서 관제 스위트를 돌린다. 무거운 빌드는 `laptop` 호스트로 옮겨도 된다(`tooling_environment_guide.md` §다른 PC).
- 측정 창이 열리면(메일로 알림) `cargo` 를 멈춘다.
