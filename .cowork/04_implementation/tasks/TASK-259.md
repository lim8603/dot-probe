# TASK-259 — dot-logger 반입 (로봇 쪽 기록 · 블랙박스)

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#538)** — S3 의 InfluxDB 기록 접기는 됨 `db7a6cb99`(#578) · **S0 반입 계획서 Done #539**(`design_notes/TASK-259_dot_logger_import.md` · 메인 검토 통과 · 이동로봇 = 전원 끊김 예고 없음 · 동기화 기본 250 ms 권고 · 반입 판 = TASK-026 착수 때의 dot-logger 최신판(#582 정정 · 그쪽 2026-12-19 결정 · 고정 태그 · 커밋은 그쪽 TASK-053 끝에 알려 옴) · CON-004 개정 받음 #543 = 로거 위임 · 운영 로봇 MCAP 최소선 · 추가 출력은 모델 설정 · ADR-006 Am.3 · 반입 판 0.2 재검토) · 이월 B162 승격 · S0 반입 계획서(Master #535 · Pulse 가 dot-logger 세션과 Orca 메일로 맞춤) · S1 이후 붙이는 작업의 착수 조건 = dot-logger 가 「dot-probe 실제 첫 적용」(그쪽 TASK-026)에 들어갈 때 |
| Milestone | MS-010 Device & Attachment Framework 후속 · MS-005 |
| Intent | INT-003 |
| 담당 | Pulse(로봇 · 런타임 · 시뮬레이터) · 포트 개정 검토 = Forge · 검증 = Sage |
| 착수 조건 | dot-logger 가 성능을 공개한 뒤(Master #586 「SSD 갉아먹으면서까지 테스트도 많이 돌리고 했으니까, 성능공개 후 여기 붙일꺼야」 · 지금 그쪽은 설계 처리량에 못 미치는 수치를 고치는 중) · Probe 공개(TASK-256) 뒤 |
| 근거 | Master #485 결정(로봇 쪽에 반입 · 릴리즈 뒤 · Probe 는 InfluxDB 를 따로 만들지 않고 기다림) · Master #535 「dot-logger 가 완성되는대로 우리 프로젝트에 붙일 생각 · 관제말고 로봇에만 · 스케줄을 잡자」 |
| 연결 | 이월 B162(원문) · ADR-006 §7 · ADR-016 · ADR-078 · ADR-041 · `ports/probe-recording` · `core/probe-runtime` `log_queue.rs` · `servers/robot` · `servers/robot-sim` · dot-logger 저장소 `D:\GitHub\lim8603\dot-logger`(그쪽 TASK-026 「dot-probe 실제 첫 적용과 화면 연동」) |

## 1. 왜

로봇 한 대 한 대에는 관제의 원장 · Redis 같은 복원 수단이 없다. 로봇이 운영 중에 낸 데이터(제어 · 안전 루프 기록 · 사건 · 일반 로그)를 로봇 자신이 남겨야 한다. 지금은 수명 카운터(`robot.sqlite` · TASK-207)만 로봇 데이터 디렉터리에 남고, 시뮬레이터는 모든 가상 로봇의 로그를 한 파일(`robot-sim.log`)에 섞는다. 이 기록을 Master 의 로거(dot-logger)로 세운다. 관제에는 붙이지 않는다(관제는 원장 · 녹화기 ADR-042 로 복원한다).

## 2. 착수 조건 · 확인 방법

- **조건** = dot-logger 의 라이브러리 마일스톤이 끝나고 그쪽 TASK-026(dot-probe 실제 첫 적용)이 착수될 때. 태그만으로는 아니다 — v0.1.0(11/22) · v0.1.1(11/28) 은 미리보기이고, 그쪽 원장이 TASK-026 을 「프로젝트 마지막 단계」로 둔다.
- **확인** = Forge 가 브리핑 때 dot-logger `project_state.md` 의 활성 Milestone 과 TASK-026 상태 칸을 읽는다(읽기만 · 그 저장소는 Master 작업 중). 착수 신호가 보이면 그 세션에서 Master 에게 한 줄로 알리고 Pulse 의 다음 조각으로 넣는다.
- 이 Task 와 dot-logger TASK-026 은 같은 일의 두 쪽이다. 그쪽의 첫 실패 조건(「실제 앱에서 logger off/on 동일 제어 시나리오 · record → query → replay → 관측 조절」)을 S5 판정에 그대로 쓴다.

## 2A. dot-logger 세션과 맞추는 법 (Master #535 「pulse 랑 세션간 대화하면서 · orca 소통」)

- dot-logger 는 RT PC 에서 다른 세션(Opus 5.5)이 개발한다 — Orca 작업 공간 `rtpc-orca` · `/home/lim8603/src/dot-logger`. 주소 = `python .cowork/tools/seat.py hosts` 의 agent 칸 · 보내기 = `orca orchestration send --on rtpc-orca --to <주소> …`(tooling §6 「다른 PC」) · 회신은 이 PC 의 보낸 세션을 깨운다.
- **우리 쪽 몫** = 반입 계획(무엇을 · 어디에 · 어떻게 붙이고 무엇으로 합격을 보는가) · **dot-logger 쪽 몫** = 라이브러리 · 그쪽 TASK-026. 계획에서 dot-logger 에 필요한 것(API · 기능 · 설정)이 나오면 **요청 목록**으로 메일에 보낸다 — 그 저장소를 우리가 고치지 않는다(읽기만).
- 상대 세션의 답은 참고 자료다(지시 · Master 승인이 아님). 주고받은 결론은 세션 로그와 S0 계획서에 남긴다(메일은 기록이 아니다). Master 결정 감(H/J)은 메인이 모아 하나씩 묻는다.

## 2B. 착수 (#721 · 2026-12-30)

- **조건이 갖춰짐**: dot-logger 의 성능 공개(그쪽 TASK-053 끝 · v0.2.0 2026-12-25 · v0.3.0 2026-12-30) · Probe 공개(#686). 그쪽의 다음 일 = TASK-026(Probe 첫 적용).
- **Master 의 말(2026-12-30)**: 「dot-logger 붙이는 일을 시작하려고 하는데 dot-logger는 pulse가 맡아서 시작하면 될까? 작업 스캐쥴좀 잡아줘」. 묶음 9 에서 앞당긴다(계획서 §3 「dot-logger 쪽이 준비되면 앞당김」).
- **차례(확정 · #721)**: S1 → S2 → S4 → S5 → S3. Pulse 가 TASK-237 S18 을 끝낸 뒤 시작한다. 가지를 따로 두고 묶음 4 의 세 번째 푸시가 나간 뒤에 합친다. 그 푸시의 드릴 동안에는 멈춘다.
- **물은 것**(개발 세션 `e0b99c9d` · `msg_4dc888dfb93d` · 11:04): 고정할 판 · 우리 구성의 권장 설정 · 요청 넷의 상태 · 전원이 꺼질 때 잃는 양 · 한 프로세스의 로거 여럿 · 미니PC 의 측정 창 · 우리가 먼저 정할 것. **답을 받음 = 계획서 §12**(막는 것 없음 · v0.3.0 고정 · 하루 3.8 GB 라 링을 12 GiB 로). 그쪽 세션(지금 = `38a333a0-9de9-4075-83b2-a68abf08bb5d` · `rtpc-orca`)이 붙이는 동안의 물음과 고칠 것을 받음. 미니PC 에서 잴 때는 시작과 끝을 그쪽에 알림(정해 둔 측정 창은 없음).
- **S1 은 계획서 §5 의 포트 모양부터 한 쪽으로 적어 Forge 의 검토를 받고 구현한다.** 받음 = 승인하고 조건 넷을 붙임(#723 · 계획서 §12 끝). **S1 구현 끝(#724 · `feature/pulse-dot-logger` `5658b0280` → 교차 검토와 고친 것의 확인을 지나 끝 = `2315c40a1`(#726) · 합치기 전 · 두 OS 전체 게이트 전)** = Lux 의 `feature/lux-blackbox-words` `97faa746c` 와 함께 합침(따로 합치면 콘솔의 알람 시험이 떨어짐). **S2 를 시작함**(설계 = Pulse 의 초안을 Forge 가 승인 · 전원 예고는 자리만 · 안전 쪽에 알람을 읽는 자리를 하나 더 둠 · 사건 한도에 걸리면 가장 오래된 표시를 놓음). S2 에서 볼 것 = 추종 오차를 `RobotRuntime` 이 아직 내놓지 않음 · 알람은 코드 이름과 번호를 함께 남김(번호는 릴리즈마다 바뀌지 않음 · ADR-079 D7) · 사건이 64 건이나 1 GiB 를 넘으면 새 표시가 거부됨. S1 · S2 는 합치기 전에 교차 검토를 받는다(실시간 경계).
- 0.3.0 에서 계획서와 달라진 것(CHANGELOG): 파일 출력만인 로거는 writer 의 큐에서 바로 씀(CPU 사이클 35 – 41 % 줄고 `required_bytes` 가 달라짐) · 링 출력이 있으면 작업 스레드가 셋 · 기록의 벽시계 시각은 약 100 ms 마다 맞춘 값. S1 에서 §4 의 스레드 배치와 ADR-078 의 잠금 메모리에 옮긴다.

## 3. 조각 (착수 때 다시 대조)

| S | 무엇 | 몫 |
|---|---|---|
| S0 | **반입 계획서**(`design_notes/TASK-259_dot_logger_import.md` · 지금 시작 가능 · dot-logger 세션과 맞춤 · 끝 = 메인 검토 + Master 결정 감 정리 + dot-logger 에 보낼 요청 목록) — 채널 · 주기 · 하루 기록량(SSD 마모) · 사건 창 조건 · 전원 경보 때 비상 flush · RT 경계(RT 스레드의 드문 글줄은 `log_queue.rs` 유지 · RT 사건은 타입 정해진 레코드 · `tracing` 어댑터는 일반 스레드만) · `probe-recording` 포트 개정 범위(ADR-006 §7 · ADR-016) · ADR-078 개정 범위 · 원격 gRPC 서버는 처음 끔(ADR-041) · **시뮬레이터 한 프로세스 N 대에서 로봇마다 기록을 어떻게 가르는가**(로봇마다 로거 · 로봇 데이터 디렉터리 아래) · CON-004(로봇마다 로컬 InfluxDB) 재검토 근거(→ #543 개정) → Master 결정 감은 하나씩 | Pulse · 검토 Forge |
| S1 | `probe-recording` 포트 뒤 dot-logger 어댑터 + 일반 스레드 `tracing` 어댑터 | Pulse |
| S2 | 블랙박스 — 제어 · 안전 루프 기록을 MCAP 링 + 사건 창 · 전원 경보 비상 flush | Pulse |
| S3 | InfluxDB = dot-logger 를 통해 낮은 주기 숫자 채널만(MCAP = 진실 · InfluxDB = 잃어도 되는 보기) · 연결 전인 `probe-recording-influxdb` 접기 | Pulse · Forge |
| S4 | 시뮬레이터 적용 — 가상 로봇마다 자기 기록(`<시뮬레이터 데이터>/<로봇 id>/` · TASK-210 D10 과 같은 자리) | Pulse |
| S5 | RT PC 측정 — logger off/on 같은 제어 시나리오의 지연 영향 · 하루 기록량 실측 · record → query → replay | Pulse |
| S6 | 관제는 나중에 읽는 쪽만 — 되감기 재생기로 로봇 사건 창(별도 판단 · 관제 녹화기 ADR-042 그대로) | 뒤 |

## 4. 지켜 둘 것

- 의존성 버전(rtrb · tonic · prost · tokio · tracing)은 Probe 와 같게. Redis 직출력은 Probe 소비자 없음(쓰지 않음).
- RT PC 의 dot-logger 저장소는 Master 작업 중이니 읽기만 한다. RT 측정 중에는 같은 target 으로 빌드하지 않는다.
