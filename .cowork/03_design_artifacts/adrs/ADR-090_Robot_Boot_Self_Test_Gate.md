# ADR-090 — 로봇 부팅 자가 검증: 첫 위치와 함께 지나는 기동 관문

## ADR ID
`ADR-090`

## 제목
로봇은 기동할 때마다 **장착 장치에서 만든 점검 목록**을 지나야 `Idle` 이 된다. 움직이지 않는 **수동 점검**은 언제나 하고, 브레이크 · 주 컨택터 · 위치 찾기 움직임 같은 **능동 단계는 모델 설정대로만** 한다(할 수 없는 설정은 기동 때 거절 · 시험한 척 넘어가지 않는다). 불합격 = Critical 래치 + 관문이 실행 축을 `Idle` 로 내림(재기동 = 같은 관문) · 응답 없음 = 초기화에 머묾 + 알람 · 할 수 없던 능동 단계 = ADR-079 Am.10 의 「확인되지 않음」 경고.

## 상태
**Proposed (#285)** — TASK-206 S0 초안. 근거 = Master 답 Q1 – Q9(#284 · [TASK-206.md](../../04_implementation/tasks/TASK-206.md) §4) · 로봇 쪽 사실 = Pulse #286 조사(같은 문서 §5 · 줄 번호 `5df6f1e8` 기준). Pulse 검토 · Master 승인 대기.

## 날짜
2026-10-11

---

## 맥락

- Critical 고장은 **재기동으로만** 풀린다(Pulse #276 · ADR-079 D4 「점검 · 재시작」). Master 근거: *「SW 는 HW 조치가 어떻게 됐는지 모르니 부팅 때 자가검증 단계를 다시 거치게 하는 것이 최소한의 선택」.*
- 지금 재기동은 래치를 비우고(새 프로세스 = 새 `SafetyMonitor`) 장치를 붙인 뒤 **기다리지 않고** `Initialize` 를 보내, 첫 위치만 잡히면 `Idle` 이 된다. 장치가 한 번도 응답하지 않아도 `Idle` 이고 통신 끊김 알람(카탈로그 기본 Danger)만 남는다.
- Critical 원인 대부분은 한 순간에만 관측된다(융착 = 열 때 · 브레이크 체결 시한 = 체결 명령 때 · BMS 플래그 유지는 펌웨어마다). 「센서가 풀렸다 = 원인이 해결됐다」를 SW 가 보장하지 못하므로, 기동 때 다시 확인할 자리가 필요하다.
- 로봇마다 장착이 다르고, 현장 절차도 모델마다 다르다(Master Q1 · Q3 「로봇 모델마다 다를 것 · 설정으로」).
- 기동 경로는 셋이다: 사람 · 관제 · 에이전트 자동 시작(TASK-208 · ADR-048 Am.8).
- **로봇 쪽 사실(Pulse §5)**: 관문 자리 = `control_thread.rs` 명령 루프의 보류 조건과 매 tick `wait_for_pose()` · 실패 → Critical 은 새 장치 없이 기존 전체 정지 경로(`latch_critical` → 고장 축 `Fault` + `CRITICAL_FAULT`)로 간다 · **`stop_and_latch` 는 실행 축이 동작 중(`Navigating · Working · Avoiding`)일 때만 `Idle` 로 내리므로, 시험 중(`Initializing`) 실패는 실행 축이 `Initializing` 에 남고 거절 사유가 `initializing` 이 된다** · 주 컨택터 차단 요청의 입력은 전체 정지일 때만이다 · 안전 센서 포트에 자체 시험 칸이 없다 · IMU 는 부착 경로가 없다 · 기동 중 움직임 명령이 없다(`can_dispatch()` 가 `Initializing` 을 거절) · 로봇 서버에 영속 저장이 없다.

## 결정

### D1. 관문 = 첫 위치 ∧ 자가 검증 판정 (Pulse)
- 제어 스레드의 기동 관문을 넓힌다: 명령 루프의 `Initialize` 보류 조건과 매 tick 첫 위치 확인 두 곳의 「찾았다」를 **첫 위치 ∧ 자가 검증 판정**으로 바꾼다(ADR-011 「초기화 = 별도 단계」를 잇는다). 보류 조건은 지금 `pose_timeout_ms` 가 있을 때만 서고 `InitialPose::Immediate` 는 `Initialize` 를 곧바로 처리한다(`control_thread.rs:583` · `:263-272`) — **`Immediate` 경로도 같은 관문을 지난다**(주행 서버는 늘 `Wait` 라 지금은 닿지 않지만 우회로로 남기지 않는다 · #288 대조).
- **판정자 = 실시간 경로 밖 점검기**가 장치 요약을 보고 판정을 낸다. 판정 전달 = `SafetyInputs` 의 원자 하나 — 불합격 코드가 여럿이므로 bool 이 아니라 **`brake_fault: AtomicU8` 꼴**(대기 · 합격 · 불합격 + 코드 인코딩 · `safety_thread.rs:143`)이다. 제어 tick 은 `assert_no_alloc` 아래라 원자 하나만 읽는다. 불합격이면 **안전 루프가 Critical 코드를 올린다**(브레이크 고장과 같은 꼴) → 전체 정지 → 브레이크 체결 · 주 컨택터 차단 요청이 함께 걸린다.
- 실행 축 enum 은 늘리지 않는다 — 검증 중 = `Initializing`. 진행 단계는 `RobotState` 의 선택 칸으로 관제에 싣는다(D8).

### D2. 목록 = 장착 장치에서 자동 · 수동 점검은 언제나 (Pulse)
- 점검 목록은 모델의 장착 장치(ADR-088 장착 능력)에서 만든다. 사람이 목록을 쓰지 않는다.
- **수동 점검**(움직이지 않음 · 장치마다):

| 장치 | 합격 |
|---|---|
| 모든 장치 | 첫 응답 · 보호 플래그 깨끗함 |
| 스캐너 | 필드 세트 반송 확인 · 첫 필드 프레임 수신(`UNKNOWN` 을 비어 있음으로 읽지 않는다) · 자체 시험 결과(D4) |
| BMS | 첫 상태 보고 ∧ `protection_flags` 비어 있음(Q9) — 「첫 보고」를 가를 **발행 시퀀스 표식**을 런타임에 더한다(heartbeat · `timestamp_ms` 로는 가를 수 없다) |
| 충전 컨택터 | 열림 명령 상태에서 보조 접점이 열림을 보고(`AUX_FEEDBACK` 능력이 있을 때 · Q4) — 지금 안전 스레드로 가는 요약 `any_aux_mismatch: bool` 은 「일치 확인됨」과 「보고 안 함」을 가르지 못하므로 요약에 세 값(일치 · 불일치 · 보고 안 함)을 둔다 |
| 브레이크 | D3 `brake` 대로 |

- 수동 점검은 첫 위치 찾기와 **병행**한다.

### D3. 능동 단계 = 모델 설정 `[self_test]` (Pulse)
| 칸 | 값 | 뜻 · 거절 |
|---|---|---|
| `brake` | `none` \| `feedback` \| `holding_torque` | `feedback` = 능력 `RELEASE_SWITCH_FEEDBACK` 확인 + 체결 명령 뒤 `release_switch_feedback == Some(false)`(`TransitionResult` 는 쓰지 않는다 — 런타임이 읽지 않는 값이다). 능력 없는 모델이 `feedback` 이면 기동 때 거절 · 피드백 없는 모델 = `none`(시험할 것이 없다). `holding_torque` 는 구동기 포트(TASK-195 P7) 전에는 **기동 때 거절**(Q1) |
| `brake_release_test` | `false` \| `true` | 풀었다 다시 잡는 시험 · **장착 IMU 모델에서만**(Q2) — IMU 부착 경로가 생기기 전에는 `true` 를 기동 때 거절 |
| `main_contactor` | `plc` \| `open_request` \| `none` | `plc` = PLC 가 검사 · 로봇은 결과만 읽음 · `none` = 확인하지 않음 · `open_request` = 로봇이 부팅 때 차단을 요청해 열림 확인(Q3) — D3-1 |
| `main_contactor_reclose` | `plc_auto` \| `manual_reset` | `open_request` 일 때 필수 |
| `localization_motion` | `none` \| `rotate_in_place` | 위치 찾기 움직임(Q7) — D5 |
| `block_work_until_tested` | `false`(기본) \| `true` | 현장 옵션 · 능동 단계를 마칠 때까지 작업 거절(Q2) |

- **강제 수준**: 장착 장치가 있는 모델은 `[self_test]` 절이 **필수**이고, 절 안의 칸은 `block_work_until_tested` 말고 기본값이 없다(serde 필수 필드 · ADR-079 Am.3 선례). 의미 검증(능력 교차 · 아직 없는 경로)은 `from_toml_str` 의 검증 자리에서 한다. 최상위 `ModelConfig` 에 `deny_unknown_fields` 를 붙인다 — `[self_tset]` 같은 오타 절이 조용히 무시되지 않게(저장소 모델 파일 2 개(`virtual_default` · `virtual_safety_fields` · 최상위 키 7 종) + RT 로컬 드릴 파일 4 개(`storages/` · 저장소 밖 · `docking` · `transfer_sides` 를 더해 9 종)는 모두 `ModelConfig` 필드라 깨지지 않는다 · Pulse 대조 #286 · 메인 대조 #288 · 현장 파일은 거절 메시지가 키 이름을 알린다). `[self_test]` 필수로 고칠 곳 = 저장소 모델 파일 2 개(`include_str!` 로 쓰는 시험 · `certify.sh` 는 함께 해결) · `config.rs` 인라인 시험 1 · `factory.rs` 의 `model()` · `attach()` 도우미 · 로컬 드릴 4 개 — `tests/fleet_port_work.rs` 는 `[attachment]` 앞에서 모델 문자열을 자르므로 `[self_test]` 를 그 앞에 둔다.
- **D3-1 `open_request` 는 새 입력이다** — 지금 차단 요청은 전체 정지일 때만 나간다(Am.5). 부팅 때의 차단 요청은 「전체 정지가 아닌 차단 요청」이라는 **새 안전 입력 + 계약 변경**이고 ADR-079 Am.5 의 「SW 가 컨택터 순서 · 진단을 따로 만들지 않는다」에 예외를 연다. 투입은 여전히 PLC · 사람이다. **그런 모델 · 현장이 생길 때 구현한다** — 그 전에는 `open_request` 를 기동 때 거절한다(`plc` · `none` 으로 시작). `manual_reset` 이면 원격 재기동 뒤 기존 `CONTACTOR_MAIN_OPEN`(Danger · 「리셋 버튼을 눌러 주 컨택터를 붙여 주세요」)에서 선다 — 새 알람 없음 · 자동 시작이 서버를 띄워도 사람이 리셋할 때까지 작업을 받지 않는다(ADR-079 Am.8).
- 충전 컨택터는 부팅 때 닫았다 열지 않는다(Q4 — 첫 위치 전에는 충전기 접점에 닿았는지 모른다 · 정상 충전 순서가 곧 시험 · ADR-079 Am.7 도통 인터록). 충전 전까지 위험으로 이어지지 않으므로 Am.10 경고도 두지 않는다.

### D4. 안전 장치는 자체 시험 결과만 읽는다 (Pulse · 포트 = 메인 계약 검토)
- 비상 스위치 · 범퍼 · 스캐너를 사람이 눌러 보지 않는다(Q5).
- `ProtectiveStopPort` 에 기본 구현 메서드 `self_test() -> SelfTest { Passed | Failed | NotReported }`(기본 `NotReported` → 기존 드라이버 무변경) + 능력 비트 `SELF_TEST` + 요약 `ProtectiveFieldStatus` 한 칸.
- `Failed` = 새 코드 `SAFETY_SELF_TEST_FAILED`(Critical) · `NotReported` = 수동 점검만(경고 없음 — 확인할 길이 없는 것을 경고로 두면 영원히 남는다 · Am.10).
- BMS 에는 진단 명령을 더하지 않는다(Q9).

### D5. 순서 = 움직이지 않는 것 먼저 (Pulse)
1. 수동 점검 ∥ 첫 위치 찾기(움직이지 않는 방법).
2. 움직이는 단계(`localization_motion` · `brake_release_test`)는 **수동 점검을 모두 통과한 뒤에만**. 시작 조건 = 안전 필드 비어 있음(첫 프레임 확인 포함) · 짐 없음 · (브레이크 시험) IMU 수평(범위 = 모델 설정). 회전 중 = 안전 필드 평소대로(들어오면 멈추고 비면 이어서) · 시한 = 기존 `LOCALIZATION_INIT_TIMEOUT`(ADR-011).
3. `Idle` = 둘 다 끝났을 때.
- **예정된 구현(선행 작업)**: `rotate_in_place` = 기동 중 허용 움직임(지금 움직임 명령은 `StartNavigation` 하나 · `Initializing` 거절) + 위치 찾기 입력 배선(`scan` · `imu` 가 비어 있다) + 회전 필드 세트. `brake_release_test` = IMU 부착. 둘 다 그 작업이 서기 전에는 D3 대로 기동 때 거절한다.

### D6. 판정 (Pulse)
| 결과 | 판정 |
|---|---|
| 시험 불합격(같은 관측이면 **기존 코드** · 예: `BRAKE_ENGAGE_TIMEOUT` · `CONTACTOR_WELD_DETECTED`) | Critical 래치 → **관문이 실행 축을 `Initializing` 에서 `Idle` 로 내린다** + 고장 축 `Fault` · 재기동 = 같은 관문 |
| 장치가 응답하지 않음 | 시한 전에는 오류 아님 · 초기화에 머묾 + 통신 끊김 알람 · 시한 뒤 = 기존 등급 |
| 기동 때 이미 선 E-Stop · 필드 침범 | 시험 실패가 아니다 — 기존 Emergency · 경고 |
| 능동 단계를 할 수 없었다(경사 · 짐 · 필드 · 꺼지기 전 「도킹 중」) | 건너뛰고 Am.10 「확인되지 않음」 경고 · 작업은 받는다(`block_work_until_tested` 가 켜졌으면 거절) · 해제 증거 = 정상 작업의 첫 출발 · 정지에서 풀림 · 재체결이 제시간 안에 끝남 |
- 불합격 때 실행 축을 내리는 것은 **관문의 동작으로 명시**한다 — 기존 `stop_and_latch` 는 동작 중일 때만 `Idle` 로 내리므로, 내리지 않으면 수락 판정이 `run == Initializing` 을 먼저 보고 사유가 고장 코드가 아니라 `initializing` 이 된다(ADR-079 Am.8). 내려야 자동 시작(TASK-208)의 준비 대기에도 걸리지 않는다.

### D7. 기동 경로를 가리지 않는다 · 사람 확인 없음 · 마지막 상태 (Pulse)
- 사람 · 관제 · 에이전트 자동 시작 어느 경로든 **같은 설정대로** 돈다(Q6). 사람 확인 단계를 두지 않는다 — 움직이는 단계의 안전은 D5 의 시작 조건이 진다.
- **꺼지기 전 마지막 상태**가 「도킹 중」이면 움직이는 단계를 건너뛰고 Am.10 경고(Q8). 저장 = ADR-091 의 로봇 데이터 디렉터리 · **도킹 단계에 들어갈 때 쓰고 나올 때 · 정상 종료 때 지운다** → 기동 때 남아 있으면 「도킹 중에 꺼졌다」. 이 표지는 **그 자리에서 동기 기록**(쓰기 + fsync)한다 — ADR-091 D1 의 60 초 묶음 쓰기에 실으면 정전 때 사라져, 도킹 중에 꺼진 로봇이 기동 때 제자리 회전을 시도한다(#288 대조).
- 짐 · 작업 정리는 새로 만들지 않는다 — 관제가 새 부팅으로 돌아온 로봇이 작업을 모르면 「작업을 잃음」으로 판정해 예외 대기 또는 실패로 끝낸다(ADR-051 · PROP-007 · `end_unclaimed_mission`).

### D8. 관제 · 콘솔 (메인)
- `RobotState` 선택 칸 **22** = 자가 검증 진행 하위 메시지(단계 · 통과 · 건너뜀 · 실패 코드) · 섞인 버전 = 칸 없음은 「모름」. 번호는 ADR-091 `counters_revision = 21` 과 함께 배정한다(지금 마지막 = `run_state = 20` · 예약 없음 · #288 대조).
- 새 코드 = `SAFETY_SELF_TEST_FAILED` · Am.10 경고(「브레이크 재체결 확인되지 않음」 등) · 설정 오류 — 콘솔 번역 · 디자인 요청.

## 이 ADR 밖

- 장치 통신의 재요청(깨진 프레임을 같은 주기 안에서 다시 요청) — Pulse `a78a2837` 로 끝났다(TASK-206 §4 현장 사실).
- 구동기 응답 점검 = 구동기 포트(TASK-195 P7)가 생길 때.
- 가상 장치 고장 주입 = B99.

## 결과

- **얻는 것**: Critical 뒤 재기동이 원인 확인을 거친다 · 장치가 응답하지 않는 로봇이 `Idle` 이 되지 않고 초기화에 머문다(작업 거절 자체는 지금도 끊김 알람 Danger 가 한다 — 예외 = `PIO_DEVICE_COMM_LOSS` Warning) · 모델마다 다른 절차를 코드 갈래가 아니라 설정 한 곳이 정한다 · 할 수 없는 시험을 했다고 하지 않는다.
- **치르는 것**: 모델 설정 절 하나(필수) · 최상위 설정 오타가 기동 거절이 된다 · 런타임 표식 둘(BMS 발행 시퀀스 · 컨택터 요약 세 값) · 안전 포트 메서드 하나 · 기동 시간이 수동 점검만큼 늘 수 있다(첫 위치와 병행이라 대개 겹친다) · 브레이크 · 컨택터 작동 횟수가 는다(ADR-091 누적 항목).
- **되돌림**: 능동 단계는 설정으로 끌 수 있다(`none` · `false`). 수동 점검은 끄지 않는다.

## 관련

ADR-079(D4 · Am.3 · Am.4 · Am.5 · Am.7 · Am.8 · Am.10) · ADR-011 · ADR-088 · ADR-048 Am.8 · ADR-051 · ADR-091 · TASK-206(§4 · §5) · TASK-204 · TASK-208 · TASK-195 P7 · B97 · B98 · B99.
