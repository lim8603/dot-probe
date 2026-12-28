# REQ-001 PROP-003 보안 수정 · Solution↔Fleet 배선 검토

| 항목 | 내용 |
| --- | --- |
| 요청자 | 주 세션 #215 |
| 범위 | 커밋 `5d84302a` · `d0b322c5` · `43d54a46` · `e4145213` · `a266a8c6` (각 커밋의 diff 와, 바뀐 함수를 부르는 곳) |
| 렌즈 | 보안(권한 게이트 · 평문 폴백 · mTLS 신원) · 설정 오류 시 동작(기동 실패 vs 조용한 강등) · 크로스 OS |
| 배경 | `.cowork/members/lim8603/proposals/PROP-003_protocol_fit_and_wiring_gaps.md` 의 A1~A3 · B1 · B2 를 고친 커밋들이다. A1 = Fleet 주문 종류별 최소 역할, A2 = MQTT 브로커가 TLS 재료 없이 평문으로 뜨지 않게, A3 = agent 다운로드 채널의 TLS 통일, B1 = Fleet 바인드 주소 env, B2 = 로컬 스택의 Solution↔Fleet 배선. 의심 가는 곳: A1 에서 역할 게이트를 우회하는 다른 주문 입구(gRPC `SubmitOrder` 등)가 남았는지, A2 에서 재료 일부만 있을 때의 판정, B1 에서 `0.0.0.0` 으로 열었을 때 인증 없이 노출되는 경로가 있는지. |
