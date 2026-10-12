# TASK-210 — 주행 시뮬레이션 서버 (가상 로봇 N대 · ADR-070 단계 C)

| 항목 | 값 |
|---|---|
| 상태 | **Planned (#288)** — Master 「지금이라도 주행 시뮬레이터 서버 얼른 계획에 넣자 · 없을 줄이야」 |
| 담당 | Forge + Sage · 가상 로봇 조립(로봇 서버 라이브러리) = Pulse 와 경계 협의 |
| Milestone | MS-006 |
| Intent | INT-002 · INT-003 |
| 유래 | #288 진행도 점검 — Solution 에는 설치본 자리(`sim_robot_sw_instance_id` · 「한 서버가 가상 로봇 N 대」)가 있고 ADR-070 이 「MS-006 이 단계 C 를 든다 — `servers/simulation`(SIM-001 – 009) + 솔루션의 기동 요청」으로 정했는데, **그 서버를 만드는 Task 가 없었다**. 지금 시뮬레이션 로봇 = `robot-serve` + 가상 장치(한 프로세스 한 대) · 관제의 `FLEET_STUB_ROBOTS`(개발용 스텁) |
| 근거 | 컨셉 디자인 §1.1.4 · §13.6 SIM-001 – 009 · `imported_context/probe_simulation_scope_discussion.md`(Three-Tier · §8.2 Tier 1 장치 범위 · §9 Phase) · `functional_spec.md` BR-SIM-01 – · ADR-017 · ADR-070(단계 C · Am.4 「시뮬레이터의 로봇 = 로봇 서버와 같은 조립」) · ADR-073(시뮬레이션과 실물은 접속 주소만 다르다) · ADR-043 |

## 1. 목표 (컨셉 디자인 그대로)

- 주행 서버와 **같은 Rust 코드**로 가상 로봇을 만든다(SIM-001 · ADR-070 Am.4 = `RobotProcess` + 가상 장치 + 규약 실행기 + 관제 링크).
- **한 서버가 가상 로봇 N 대**를 동시에 돌린다(SIM-002). 목표 규모 = Tier 1(관제 검증) 100 – 300 대 · 일반 PC.
- 관제와 **실로봇과 같은 프로토콜**로 통신한다(SIM-005 · 지금 = conduit · VDA5050 = TASK-142 뒤).
- Solution 이 시작 · 정지한다(ADR-070 단계 C `SimulatorSwitchService` · TASK-129 의 관리 평면).

## 2. 이미 있는 것 · 묶을 것

| 있는 것 | 이 Task 와의 관계 |
|---|---|
| `servers/robot` 조립 + `plugins/devices/*-virtual` · `models/virtual_*.toml` | 한 대 단위 재료 — 라이브러리로 N 번 조립 |
| Solution `sim_robot_sw_instance_id`(설치본 하나 = 서버 하나) · ADR-073 결정 4 접속 주소 | 기동 대상 · **주소는 규칙만 있고 계약(Solution 칸 · 소스)은 없다** — S0 에서 세운다(TASK-186 S3 · 이월 B64 흡수 #291 · #288 판의 「주소 계약은 있다」는 오기) |
| TASK-129 SimulatorControlPort(Planned) | 관리 평면 — 이 Task 의 S2 로 흡수 검토 |
| TASK-052 Three-Tier 엔진(Planned) | **Tier 1(Low)만** 이 Task 범위 · Tier 2 · 3 은 TASK-052 · MS-013 |
| TASK-139 결정론 게이트(Done) · TASK-056(Cancelled #290 → 이월 B6) | SIM-003 결정론 = 뒤 조각 |
| TASK-163 가상 로봇 화면 · TASK-164 가상 환경 화면(Planned) | 콘솔 = 뒤 조각 |

## 3. 계획 초안 (조각 · tracer bullet 먼저)

- **S0 설계** — ADR-070 단계 C 를 구체화(ADR 또는 Amendment): 프로세스 모양(한 프로세스 N 대 ↔ 대수만큼 프로세스) · 한 대의 비용(로봇마다 안전 · 제어 스레드를 그대로 둘지 · 시뮬 시계로 묶을지 — 실시간 경로 ADR-078 은 실로봇 몫) · Tier 1 운동 모델(이상적 포즈 + 노이즈 + 키네마틱스) · Tier 1 장치 범위(§8.2 = 배터리 SOC · 포크/그리퍼 시간 · 충전기 · 위치/속도) · 로봇 id 와 인증서(로봇마다 mTLS 신원 · ADR-053) · Solution 기동 계약 · **접속 주소 계약**(ADR-073 결정 4 · 시뮬과 실물은 주소만 다르다 — TASK-186 S3 · B64 #291).
- **S1 tracer** — 선행 확인(#291) = ADR-070 Am.4 D11 `run-local-stack` 의 로봇을 `robot-serve` 로(지금 `conduit-robot` · `deploy/run-local-stack.ps1` · 로봇 서버 N4 통과 여부부터). `servers/simulation` 한 프로세스에서 가상 로봇 2 대가 관제에 붙어 주문 하나씩 수행(로컬 스택 · e2e 한 시나리오).
- **S2 기동** — Solution 시뮬레이션 시작 → 시뮬레이터 켜짐 · 정지 → 꺼짐(`SimulatorSwitchService` · 에이전트 설치본). #291 받음 = **초안도 월드를 보낸다**(ADR-020 §4 「초안 · 라이브 모두 묶음이라 재현 균일」 — 지금 초안은 월드를 보내지 않고 관제에 남은 월드 위에서 돈다 · `fleet_client.rs`).
- **S3 규모** — 100 대 측정(CPU · 메모리 · 관제 틱 지연) · 대수 상한 문서화. 착수 전에 TASK-212 S1 · S2(옛 이월 B111 — 피크 · 물동량 변화)와 TASK-215(우선순위)를 먼저 한다 — 고정 주기 주문으로는 몰릴 때를 못 본다(#291 순서). #291 받은 측정 = 로봇마다 포트 N 개의 **네트워크 처리**(ADR-070 Am.2 D8 = ADR-073 D5 의 되돌림 트리거) · **관제 지도 fps**(ADR-023 렌더 구조 — 지금 전부 `VectorLayer` · 300 대 · 노드 40k 실측 없음).
- **뒤** — 결정론(SIM-003 · TASK-056) · Fidelity 선택(SIM-004 · TASK-052) · VDA5050(SIM-005 · TASK-142) · 콘솔(TASK-163 · 164).

## 4. 열린 것 (S0 때 Master)

- ~~순서~~ → **TASK-209 다음에 S0 – S1, 그 뒤 TASK-203 · 202 · 201 · S2 · S3 은 뒤**(#288 Master 「권고대로」 — 교통 · 충전 · 인계 · 이중화가 여러 대에서 검증된다).
- 한 대의 조립을 그대로 쓰면 로봇마다 스레드가 여럿이다 — 300 대에서의 비용은 S0 에서 재고 정한다(추측하지 않는다).
