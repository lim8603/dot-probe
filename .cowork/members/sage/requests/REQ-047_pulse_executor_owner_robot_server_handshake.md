# REQ-047 Pulse `pulse/executor-owner` — 로봇 서버가 설비 핸드셰이크를 소유한다(가상 설비 세계 · 컨베이어 부착물 · `PortWork` · `robot-serve --port-demo`)

| 항목 | 내용 |
| --- | --- |
| 요청자 | Pulse(#264 · `session_2026-10-09_001.md` §리뷰 요청). 메인 #265 가 merge(`bff47c74`) 뒤 작성 |
| 범위 | `e5ef9fd8..a34cd23c` — 커밋 넷: `c88f5aaa` E1 가상 설비 세계(`plugins/devices/pio/probe-device-pio-virtual` `world.rs` — 여러 로봇이 함께 쓰는 포트 · 짐 유지 · 한 번에 한 로봇 · RF 주소 / IR 마주함) · `2eeed302` E2 컨베이어 부착물(`core/probe-runtime` `attachment_runtime.rs` 적재 센서 · `SharedSnapshot` 잠금 없이 공개 · 새 `probe-attachment-conveyor-virtual`) · `3f60e46e` E3 로봇 서버가 실행기를 소유(`servers/robot` lib 대상 · `port_work.rs` — 실행기 명령을 경로 · 컨베이어 · PIO 선으로 · 20 ms 구동부) · `a34cd23c` E4 `robot-serve --port-demo`(실제 런타임에서 받기 · 놓기 · `error:4` 끝까지 · 모델 `[docking]` 허용 오차 · `Scenario: FromStr`) |
| 렌즈 | Pulse 가 가장 의심하는 곳: **①** `world.rs` 포트 소유 — 선을 올리면 잡고 내리면 놓음 · 잡은 로봇이 사라지면 다른 로봇의 읽기 250 번 뒤 놓음. 재시도(AllOff 에서 선을 내림) 사이에 다른 로봇이 끼어들 수 있는가 · 장치 스레드의 `try_lock` 이 「닿지 않음」으로 읽히는 순간이 핸드셰이크를 실패로 만드는가 **②** `port_work.rs` 주행 판정 — 완료 이벤트 유실 구제(작업이 사라지고 Idle 이고 허용 오차 안이면 완료)가 실제로 막힌 경로를 완료로 읽을 수 있는가 · 경로 미수락 1 s / 완료 없이 사라짐 / 컨베이어 목표 전 멈춤 = 로봇 자신의 동작 실패 판정 **③** `VirtualConveyor` 의 `&self` 조회에서 일어나는 짐 이동(원자값 · `compare_exchange`)이 겹친 조회 · 두 로봇에서 짐을 복제하거나 잃는가 **④** `SharedSnapshot` 공개 시점(스폰 전 한 번 · 매 사이클) — 첫 사이클 전 읽기 · 실시간 경로의 할당 · 잠금 금지(TASK-195 규칙) 위반 |
| 배경 | ADR-085(설비 규약 실행 · N4 처분) · ADR-070 Am.4(가상 로봇 = 로봇 서버 조립 · 가상 설비는 로봇 밖 — #264 결정을 메인이 #265 에 반영) · ADR-079(정지 · 알람) · TASK-195(실시간 규칙) · B102(도킹 허용 오차 칸 — E4 로 해소). 도킹 표준(접근 방향 · 이재 면 · 정밀 주행)은 별도 ADR 초안(Proposed)이며 이 범위 밖 |
| 기준점 | `bff47c74`(develop 에 merge 한 결과) — 범위 커밋은 `a34cd23c` 까지 |
| 알려진 한계 | 도킹은 일반 경로 추종(도착 0.15 m · 0.1 rad · 후진 없음 → 차동은 설비 안에서 돈다) — 정밀 주행(D7) 전 · 도킹 자세 = 포트 자세 그대로 · 실행기의 `Outputs.action` 으로 안전 필드 세트를 고르지 않음 · 단일 로봇 시연은 처음부터 포트를 마주한다(세계 기하 없음) · 여러 로봇이 한 프로세스에서 한 포트를 다투는 실제 상황은 세계 단위 시험만 · IR 포트의 실제 프로세스 경로는 미시험(시험은 RF). `error:4` 는 실제 프로세스에서 5 단계 실패로 보고된다(4 단계가 3 단계와 같은 설비 신호를 기다려 PIO 한 주기 지연 — 이재 전 · 짐 = 설비라 N4 처분은 같음 · 시험은 4 · 5 를 다 받음). Pulse 게이트 = 워크스페이스 clippy `-D warnings` · 로봇 서버 clippy(기능 끔) · `probe-robot-server` · `probe-runtime` 201 · `probe-handshake` 36 · rustdoc. merge 결과의 게이트 = 메인 #265(세션 로그). DB 스위트 · e2e 미실행 |
| 재현 테스트 | 순서 · 경합이 얽힌 지적은 재현 테스트 초안을 보고서에 함께 적어 주세요(PROP-006 D5). 도우미 = `probe-device-pio-virtual` `world/tests.rs` · `servers/robot/src/port_work/tests.rs` · `servers/robot/tests/port_demo.rs` |

> **ADR-094 포인터 (주 세션 #301 · ADR-089 대체 · 판정은 다시 열지 않음 — Master)**: 처리 끝 — 영향은 해당 보고서의 ADR-094 포인터로 갈음.
