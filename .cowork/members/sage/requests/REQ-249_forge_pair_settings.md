# REQ-249 관제 이중화의 설정과 막음 · 에이전트의 설치 · 저장되는 설정 (TASK-272)

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #666 (orca_session_id:33cfbe8d-f10b-4c2a-97e2-e9ab1b5dc26b) |
| 범위 | `git diff 04f5b03b9..8f57074f5` 의 제품 코드(시험 제외) 가운데: `servers/solution/src/{fleet_pair_guard,fleet_pair_settings,fleet_witness,fleet_robot_settings,fleet_client,config}.rs` · `servers/solution/src/entities/{fleet_pairs,sw_operations,solutions,robot_settings,robot_models,robot_instances,robot_alarm_catalog,settings}.rs` · `servers/solution/migrations/` · `servers/agent/src/{control,install,supervise}.rs` · `servers/fleet/src/{lease,pair,other_run,witness,fleet_settings,robot_settings,network_config}.rs` · `servers/fleet/src/bin/serve.rs` · 포트 `probe-fleet-interface/src/{pair_settings,robot_settings,policy}.rs`. |
| 배경 | 이중화의 설정(끔 · 내장 · 임대 길이)과 로봇 모델의 설정을 콘솔에서 저장하고, 앞의 것은 에이전트의 설치에 실어 각 호스트로, 뒤의 것은 관제를 거쳐 로봇으로 보낸다. 짝의 한쪽 설정을 바꾸는 동안 두 관제가 함께 로봇을 몰면 안 된다. 정본 = `TASK-272.md` S1 · S2 · `design_notes/TASK-272_S2_contract.md` · ADR-048 · 081 · 082. |
| 먼저 볼 커밋 | `bd30231c0`(설치 · 시작 · 다시 시작의 막음) · `adeb5b77d`(감시자의 거절) · `b1d2628ec`(실패한 설치) · `a079ada4c`(배정된 로봇의 삭제 거절). |
| 렌즈 | ① **두 관제가 함께 로봇을 모는 길**: 설정을 바꾸는 순서 · 설치의 실패 · 에이전트나 Solution 의 재시작 · 정전 뒤의 자동 시작 · 옛 버전과 섞임 · DB 가 함께일 때와 각자일 때 ② 기록된 값과 실제로 도는 값이 어긋나는 길 ③ 아무 관제도 켤 수 없게 되는 길. 거절이 안내한 조치가 실제로 가능한가 ④ 한 짝에 두 조작이 겹치거나, 조작 도중 콘솔이 끊길 때 ⑤ 저장된 설정이 옛 자료 · 마이그레이션 · 옛 버전에서 사라지거나 틀리게 읽히는 길 ⑥ 로봇의 안전 쪽을 낮추는 값이 통과하는 길 ⑦ 권한과 비밀 ⑧ ADR 의 문장과 코드의 차이. |
| 이미 확인한 것 | 닿는 시험 묶음과 clippy. 이 묶음의 두 OS 전체 게이트 · e2e 전체 · 실제 관제 둘을 띄운 드릴은 아직 하지 않았다. 서브 에이전트의 교차 검토를 따로 했다. **이 요청은 그 검토를 전제하지 않는다.** |
| 산출 | 지적마다 심각도 · 위치 · 일어나는 차례(어떤 상태에서 무엇이 오면 무엇이 잘못되는가) · 언제부터. 높음과 중간만 이 묶음에서 고치고 낮음은 적어 둔다. 보고서는 요청 하나에 하나. |
| 리뷰어 | 보고서에 모델을 적는다. REQ-248 다음에 본다. |
| 검증 제약 | **정적 리뷰만** 하고 `cargo` · 서버 · 도커 · 브라우저를 띄우지 않으며 `.rs` 파일을 쓰지 않는다. `review.py sync` 는 요청을 받은 자리에서 한 번만 한다. |
