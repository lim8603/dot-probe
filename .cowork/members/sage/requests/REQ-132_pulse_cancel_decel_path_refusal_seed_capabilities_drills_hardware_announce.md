# REQ-132 Pulse — 취소 감속 중 새 경로 거절 · 드릴 시드 능력 · 레이아웃 드릴 재읽기 · 하드웨어 상한 신고

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #496 (Pulse #494 · #497 몫 · 메인이 merge 때 작성) |
| 범위 | Pulse 커밋 — `5b30c09b`(REQ-129 R1) · `908aeaff` · `5b6cceaa`(REQ-129 R2) · `8ec52db1` · `46c96780` · 경로 `core/probe-robot/src/{runtime,payload_limits}.rs` · `servers/robot/src/{assembly,fleet_link}.rs` · `servers/robot/src/fleet_link/{tests,mqtt/tests}.rs` · `deploy/seed-protocol-port.ps1` · `deploy/drills/{layout_rollout_drill,fleet_restart_drill}.py` · `deploy/drills/tests/*`. 대조 기준 = ADR-099 Am.7 · ADR-087 D3 · 리뷰 `review_2026-11-25_002.md` 처리 절 |
| 렌즈 | 안전(감속 중 새 경로 · 비상정지 우선) · 신고 값이 로봇이 실제로 따르는 상한과 같은가 · 드릴 판정의 거짓 PASS · 거짓 FAIL |
| 배경 | `5b30c09b` · `5b6cceaa` = REQ-129 고침(처리 절 기록) · `908aeaff` = 월드 교체 틱 `capability_missing` 깜빡임의 원인(시드가 없는 능력을 선언) · 스택 두 판 PASS · `46c96780` = REQ-131 `87ff652d` 계약의 로봇 몫. 리뷰 2026-11-26 001(장애 · 복구)은 별도 처리 중 |
| 기준점 | `a68c0ba4` — develop · 메인 #493 마감 (REQ-131 · REQ-133 과 같음) |

## 의심

- **① `5b30c09b`**: 취소 감속 중 새 경로를 `NotDispatchable` 로 거절할 때 관제가 그 거절을 어떻게 다시 시도하는가(재계획 · B58 · 돌아가기가 모두 이 길) · 회전 대기 취소만 넘기는 조건.
- **② `46c96780`**: `DriveComposer::hardware()` 가 런타임 설정 기준이라 실행 중 바뀌는 상한(배터리 · 알람)이 아님을 확인 · 축 단위(rad · m) 변환 · 묶지 않는 축.
- **③ 드릴(`908aeaff` · `5b6cceaa` · `8ec52db1`)**: 시드 능력 집합이 스위치 집합과 어긋날 때 시작 FAIL 이 확실히 나는가 · 30 s 재읽기가 실제 실패를 늦게 PASS 로 바꾸지 않는가 · Redis 없이 도는 오프라인 시험이 실제 판정 경로를 덮는가.

## 알려진 한계

- B58 실스택 드릴(`pulse/b58-drill`)은 이 요청 밖(merge 전).
</content>
