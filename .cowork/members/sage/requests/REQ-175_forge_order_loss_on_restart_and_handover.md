# REQ-175 Forge — 재시작 · 관제 인계 동안 주문이 사라지거나 두 번 실행되는 길 (오더 유실)

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #538 (Master 「Sage 도 우리 취약한 부분 리뷰」 · 처리 = Forge) |
| 범위 | 주제 감사. 관제 원장 · 복원 · 인계: `servers/fleet/src/ledger.rs` · `ledger_outbox.rs` · `ledger_restore.rs` · `ledger_stream.rs` · `handover.rs` · `lease.rs` · `order_manager.rs` · `mission_book.rs` · 시험 `servers/fleet/tests/ledger_restart.rs` · `ledger_endings.rs` · `ledger_intake.rs` · `handover.rs` · `conduit_handover.rs` · `held_missions.rs`. Solution 쪽은 주문을 관제에 넘기는 접수 · 재전송 자리만(`servers/solution` 의 관제 주문 전송) |
| 렌즈 | 도메인 원칙 P1 오더 유실 금지 · 이중화. 주문 하나의 수명(접수 → 원장 기록 → 배정 → 로봇 전송 → 완료 · 취소 · 실패 → 원장 끝맺음) 각 경계에서 ① 관제가 죽거나 재시작하면(기록 전 · 기록 뒤 · 로봇 전송 직후) 주문이 사라지는가 ② 같은 주문 · 임무가 두 번 실행되는가(재시작 뒤 재전송 · 인계 뒤 앞 관제의 늦은 전송 · 로봇의 늦은 완료 보고) ③ 원장과 로봇 · Solution 의 생각이 어긋난 채 아무도 모르는가(알람 없음) ④ 인계(활성 ↔ 대기 · 리스) 중 두 관제가 함께 쓰거나 아무도 안 쓰는 틈 ⑤ 기존 시험이 덮지 못하는 경계(위 목록과 시험 대조) — 경계마다 「시험 있음 · 없음」 |
| 배경 | 리뷰 007 R4(#535 받음): 상태 보고만으로 끝나는 완료 경로의 회귀 시험이 없다 → Forge 몫으로 남았다(TASK-244 S0 과 함께). 원장 재시작은 `ledger_restart.rs` 가 정상 상태를 심고 재시작 뒤 같은 끝을 단언하는 방식이다. #512 남은 위험 = 예외 대기 뒤에 받은 새 취소가 재시작 전 적용되지 못하면 복원하지 않음(사람에게 넘김 · 안전 쪽). 이 감사로 빈 경계를 세어 R4 시험의 장면 목록을 정한다. |
| 기준점 | `17054fb2` (develop) |

## 알려진 한계

- 관제 원장 시험은 `TEST_FLEET_DATABASE_URL`(5433 TimescaleDB · `docker compose up -d timescale`)도 있어야 돈다 — 없으면 대량 실패한다(결함 아님).
- 이전 보고서에서 처리 절이 있는 지적은 다시 내지 않는다. 수용 종결된 것(007 C2 · 비상정지 뒤 늦은 실패 증거)은 빼고 본다.
- 실제 두 호스트 이중화 드릴은 TASK-211 S2 몫이다 — 필요하면 재현 장면만 적는다. 측정 창이 열리면(메일로 알림) `cargo` 를 멈춘다.
- **보고서는 요청 하나에 하나** — REQ-174 와 같은 회차 · 따로 쓴다. 순서 = REQ-174 먼저(Forge 설계 입력).
