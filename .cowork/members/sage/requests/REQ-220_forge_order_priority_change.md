# REQ-220 대기 주문의 우선순위 바꾸기 · 기다리면 저절로 올리기 (TASK-215 S2 · S3)

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #600 |
| 범위 | `149adb39e..e81ec4cc0`(브랜치 `forge/order-priority` · 리뷰 클론에서는 `main/forge/order-priority`). 커밋 하나. 설계 = 같은 커밋의 `ADR-114` D6. |
| 렌즈 | ① 공개 뒤에 바꾸기 어려운 계약: `ChangeOrderPriority` 의 답과 거절 사유 넷 · `POST /orders/{id}/priority` 의 상태 코드 · `OrderLive.priority_by` · 정책 키 `orders.waiting` · `orders.raise_after_s` ② 「배정을 기다리는 주문」의 판정(`orders_awaiting_robot`)이 로봇을 지정한 주문 · 소프트웨어 업데이트 · 보류 · 되돌린 배차 · 재시작 복원에서 맞는가 ③ 답하기 전에 원장에 쓴다는 약속이 지켜지는가 — 바뀐 것이 없는 요청의 기다림(`Act.event = None`) · 원장이 잠깐 끊긴 때 · 한 주문의 행만 실패한 때 · 관제가 답 전에 죽은 때 ④ 상위 · 사람 · 저절로 올리기가 겹칠 때의 순서와 기록 ⑤ 기다린 시간이 배속 · 일시 정지 · 재시작에서 맞게 이어지는가(`LevelWait`) ⑥ 로봇을 지정한 일의 정렬(`pinned_by_urgency`)이 하던 일보다 새 일을 먼저 내보내는 경우가 있는가 ⑦ 시험이 결함을 잡는가 · 주석 규칙 |
| 배경 | 콘솔 화면은 Lux 가 따로 만드는 중이라 대상이 아니다(이 커밋만으로는 `fleetSlice.test.ts` 의 `tsc` 가 멈춘다). 급한 주문에 의한 충전 조기 종료(S13)는 다음 일이다. 옛 판과 섞이는 조합은 다루지 않는다(출시 전 · ADR-113). |
| 검증 제약 | 같은 PC 에서 시험과 e2e 가 돈다. **정적 리뷰만** 하고 `cargo` · e2e · 도커 · 서버를 띄우지 않는다. |
