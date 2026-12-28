# REQ-010 TASK-169 예외 대기 조작(재개 · 정리 · 다시 운반) · 현장 옵션 · 원장 집계 검토

| 항목 | 내용 |
| --- | --- |
| 요청자 | 주 세션 #223 (Master 「리뷰 올려야 할 게 있으면 올리고」) |
| 범위 | 커밋 `7e9fefdd`(조작 입구 = 미션 · `GET /missions/held` · `POST /missions/{id}/resume` · `/settle`) · `cc02f9cc`(현장 옵션 = `policy_json` · `POST /missions/{id}/redirect` · `GET /orders/endings`) 의 `servers/fleet` · `proto/order.proto` · `ports/probe-host-interface` · `servers/solution/src/fleet_client.rs` · `servers/order-sim` 변경. 클라 커밋(`d664cde4` · `36cd36f4` · `386c2681` · `5d9b9ea2` · `869a4864`)은 권한 게이트와 서버 응답 처리만 본다. 설계 = `04_implementation/tasks/TASK-169_design.md` · PROP-007 · ADR-077 |
| 렌즈 | 정확성 · 오더 보존(사람 조치가 주문을 잃거나 두 번 끝내는가) · 동시성(조치와 로봇 보고 · 틱의 경합) · 권한 · 계약(상위 상태 `ORDER_EXCEPTION` · 에러 코드) · 테스트 계약 |
| 배경 | ① **미션 키 입구** — 조작은 미션 id 로 받고 원장 기록은 여전히 주문 id 로 한다(`order_of_mission`) · `hold_scope` 는 지금 그 미션만(결합 그룹이 넓힐 자리). 미션 ↔ 주문 매핑이 틀어지는 경로(재시작 뒤 복원된 미션 · 이미 끝난 미션에 조치). ② **다시 운반** — 남은 일이 이동 하나일 때만 받고(적재 · 하역이 남으면 `409`), 월드에 없는 자리는 `400`. 도착은 정리와 같은 규칙(원래 도착지 = 완료 · 그 밖 = 보류 종결 + 운반물 위치 = 그 자리). **상위가 취소했거나 기한을 넘긴 주문도 된다**(되돌려 놓기). 도중에 다시 멈추면 같은 예외 대기로 돌아온다. 이 상태 전이가 상위에 두 번 종결을 보내거나, 취소된 주문을 다시 살아 있는 것처럼 보이게 하는지. ③ **현장 옵션** — Solution 이 저장된 정책을 `InitFleet` 에 싣고 Fleet 이 `payload_hold`(`min_grade` · `exception_report` · `on_stop`)를 읽는다. 모르는 키 무시 · 없는 키 기본값 · 아는 키의 어휘 밖 값 = `INVALID_ARGUMENT`. Fleet 단독 재시작 때는 인계 전까지 기본값이 도는 알려진 공백이 있다 — 그 사이 판정이 주문을 다르게 다루는지. ④ **원장 집계** — `GET /orders/endings?days=N` 이 상태 × 사유 × 단계 × 운반물 위치 종류, 사람 조치 × 원인(`HeldAct.cause`)을 센다. 보존 기간(90일)과 `days` 경계 · 같은 주문의 여러 조치 중복 계산 · 인덱스 없는 스캔. ⑤ **권한** — 조치 입구의 역할 게이트가 클라 게이트와 같은지(역할 = 4단계 전순서 포함 관계). |
| 알려진 한계 | 「다시 운반」 입구 · 사유 통계 화면은 디자인 회신 31 을 반입했지만 아직 구현하지 않았다(계약 `redirect: { place, by }` 도 화면과 함께). 결합 그룹 단위 보류(`hold_scope` 확장)는 없다. |
