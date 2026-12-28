# REQ-003 PROP-003 D3 채널 capability · D4 OTA 이어받기 · 리뷰 003/004 수정 검토

| 항목 | 내용 |
| --- | --- |
| 요청자 | 주 세션 #215 |
| 범위 | 커밋 `389382a1` · `49595904` · `d8ff6b1b` · `c1d1ca26` · `4330c8a4` (각 diff 와, 바뀐 함수 · 메시지를 쓰는 곳) |
| 렌즈 | 정확성 · 보안 · 동시성과 실패 경로(끊김 · 재시도 · 중복 연결) · 계약 호환 |
| 배경 | `389382a1` 은 로봇 채널(`vda5050` · `conduit`)을 capability 로 선언하게 하고, Fleet 이 roster 에서 conduit 로봇을 master-data id 로 연결한다(ADR-052 Amendment). `49595904` 는 `DownloadRelease.offset` 과 agent 의 이어받기다: 조각은 `staging/<id>.part` + `<id>.hash`, 같은 실행 안에서 백오프 재시도, 링크가 포기하면 조각을 남기고 그 밖의 실패는 지운다, 이어받은 조각이 해시에 실패하면 처음부터 한 번 더. `d8ff6b1b` 은 `getBlob` 과 Fleet 주문 제출의 401 갱신. `c1d1ca26` · `4330c8a4` 는 리뷰 004 R1 · R3 · R2 의 수정이다. 의심 가는 곳: 이어받기가 설치까지 잘못된 바이트를 들여보낼 경로(해시 파일과 조각이 어긋나는 순간 · 동시에 같은 릴리즈를 두 번 `Stage` 할 때), 재시도 루프가 끝나지 않는 조건, 다른 릴리즈의 조각이 staging 에 쌓이는 것, roster 연결이 같은 로봇에 채널을 두 번 여는 경로(env 오버라이드와 roster · 재동기화 반복), `connect_declared_channels` 가 blocking 연결 중 tick 을 붙드는지, 소프트웨어 업데이트 주문을 여전히 받는 다른 입구가 남았는지. |
