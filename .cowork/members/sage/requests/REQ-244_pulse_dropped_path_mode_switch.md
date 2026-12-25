# REQ-244 로봇이 버린 경로의 사건 · 끊긴 모드 스위치 · 감독 스레드 (TASK-237)

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #641 (orca_session_id:31918f9f-cb56-4ff3-b550-882d30b2352e) (만든 좌석 = Pulse) |
| 범위 | 커밋 `db77efccd`(버린 경로를 언제나 말함 · `core/probe-robot/src/{runtime,state}.rs`) · `dcd4511c9`(모드 스위치가 끊기면 자동이라고 말하지 않음 · `core/probe-runtime/src/safety_thread.rs` · `core/probe-runtime/src/process.rs` · `servers/robot/src/{port_work,door_work,fleet_link}.rs` · `fleet_link/mqtt.rs`) · `387a6723b`(호스트가 멈췄다 깬 감독 스레드 · `core/probe-runtime/src/supervisor.rs`). |
| 배경 | 관제는 로봇이 일을 놓았다는 말을 들어야 주문을 끝내고, 모드가 자동이 아니라는 말을 들어야 세운 로봇을 푼다. 정본 = ADR-034 ④ · ADR-051 Am.2 · 로봇 쪽 규칙 = `domain_principles.md`. |
| 렌즈 | ① 로봇이 일을 끝내거나 버리고도 사건을 내지 않는 길 · 같은 사건을 두 번 내는 길 ② 모드 스위치가 끊긴 동안 로봇이 움직이거나, 충전기 · 포트에서 끌려 나오거나, 비상정지가 늦어지는 길 ③ 감독 스레드가 진짜로 멈춘 스레드를 놓치는 길 ④ RT 경로에서 할당 · 잠금 · 긴 일이 새로 생겼는가. |
| 이미 확인한 것 | 두 OS 전체 게이트. 실제 장치로는 확인하지 않았다. |
| 산출 | 지적마다 심각도 · 위치 · 일어나는 차례(어떤 상태에서 무엇이 오면 무엇이 잘못되는가) · 언제부터. 높음과 중간만 이 묶음에서 고치고 낮음은 적어 둔다. 보고서는 요청 하나에 하나. |
| 리뷰어 | 보고서에 모델을 적는다. |
| 검증 제약 | 같은 PC 에서 긴 주행이 돈다. **정적 리뷰만** 하고 `cargo` · 서버 · 도커 · 브라우저를 띄우지 않으며 `.rs` 파일을 쓰지 않는다. `review.py sync` 는 요청을 받은 자리에서 한 번만 한다. |
