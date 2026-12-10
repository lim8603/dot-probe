# REQ-184 Forge — TASK-207 S11 제어기 교체 복구 · 리뷰 002 고침 · 콘솔(S10 · C5 · PickField)

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #549 (처리 = Forge · 로봇 쪽은 Pulse · 콘솔은 Lux 몫으로 넘김) |
| 범위 | ① S11 로봇 쪽 = Pulse merge `f863dd6d`(`f863dd6d^1..f863dd6d`) · 관제 · Solution 쪽 = `18a2b051` ② 리뷰 2026-12-10 002 고침 = Forge `446f8304` · Pulse merge `daae718f` ③ 콘솔 = S10 `88248232`(`88248232^1..88248232`) · C5 `2cce3f3a` · `7fcb6ee8` · PickField `5552fb06`. 근거 = `.cowork/04_implementation/tasks/TASK-207.md` §9 · §10 · ADR-091 D5 · **Am.2**(Master 결정: 복구 관문을 「새 PC 가 스스로 시작한 사슬」로 넓힘) |
| 렌즈 | **기록 유실 · 위조 금지 · 두 번 세지 않음 · 되돌릴 수 없는 쓰기** — ① 로봇 복구 관문: 이미 세던 저장소 · 같은 계보(디스크 복제) · 사람 명령을 받은 사슬을 모두 거절하는가 · 더하기(특히 `pc_on_boot_base_s` · 시리얼이 갈린 부품)가 두 번 세거나 잃지 않는가 · 트랜잭션 하나인가 · 옮긴 행(`chain_before_restore`)이 지워지지 않는가 ② Solution: 사본 = 옛 사슬 머리(새 PC 의 `chain_restarted` 행이 아님) · 복구 뒤 `chain_restarted` 만 다시 여는 것이 다른 불일치를 덮지 않는가 · `restorable` 판정 · `restored` 행에서 부품 키 변화를 허용한 것(`parts_mismatch`) ③ 리뷰 002 고침이 지적을 닫았는가(특히 감사를 묻기 전에 남기는 것 · 답 검증 · `fill_row` 경로) ④ 콘솔: 쓰기 창의 `request_id` 수명 — Lux 가 꼽은 의심 = 실패 뒤 부품 · 시리얼을 바꾸면 새 id 가 되어, 로봇에 닿고 답만 잃은 첫 시도가 두 번째 교체로 남을 수 있음(Lux 다음 조각에서 고칠 예정 · 그 판단이 맞는지) · PickField 가 빈 값 · 키보드 · 300 대 목록에서 맞게 고르는가 |
| 배경 | 도메인 원칙 = 「기록 유실 · 위조 금지」(ADR-091 정본 = 로봇) · 무언정지 금지 · 화면 결함은 Lux 몫. |
| 기준점 | `88248232` (develop) |

## 알려진 한계

- 실제 conduit 로봇까지 끝에서 끝으로 가는 복구 왕복 시험은 없다(Solution = 대역 관제 · 관제 = 종류 왕복 단위 시험 · 로봇 = 저장소 · 링크 · conduit 왕복). 실기 = S12.
- 콘솔 e2e = Lux 쪽 실행(robot-counters 9/9 · 전체 257/0 은 PickField 때).
- 측정 창이 열리면(메일로 알림) `cargo` 를 멈춘다.
