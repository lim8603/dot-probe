# 하드웨어 (Hardwares)

주행 서버와 로봇 PC 의 하드웨어 선택 · 구성 기준을 모아 두는 폴더.

| 문서 | 내용 |
|------|------|
| [realtime_cpu_core_planning.md](realtime_cpu_core_planning.md) | 실시간 주행 SW 의 CPU 코어 활용 계획 — 코어 역할 · 선택 규칙 · 격리 개수(최소 · 증가 · 최대) · 코어 개수별 배정 · 시판 로봇 CPU 별 권장 배정 · 최소 CPU 요구사항(잠정) |
| [virtual_devices_and_ports.md](virtual_devices_and_ports.md) | 가상 장치와 장치 포트 구현 현황 — 포트마다 가상 구현 · 흉내 내는 동작 · 고장 주입 · 실제 드라이버 · 런타임 연결 · 쓰는 모델 · 설비 쪽 시뮬레이션 · 모델별 장치(기준 시점 develop `84ae57e6`) |
| [representative_devices_survey.md](representative_devices_survey.md) | 로봇 하드웨어 대표 제품 조사(TASK-249 S0) — 감지 · 안전 센서 · 구동 · 전원 · 안전 제어 · 설비 연동 · 표시 · 식별 · 이재 장치 · 나머지 장치마다 대표 제품 · 통신 · 드라이버 생태계(ROS 2 · Rust crate) · 근거 URL · 네 갈래 전송 · 공통 결론 · 포트 계약과 어긋날 자리 · #019 30 종 대응표 · AMR 1 대 기본 구성(조사 시점 2026-11-16) |
| [safety_scanner_requirements.md](safety_scanner_requirements.md) | 안전 스캐너 요구사항(TASK-249 S1) — 로봇에 보이는 보호 정지 장치는 하나(여러 스캐너는 안전 컨트롤러가 묶음) · 하드웨어가 닫는 안전 기능(PL d · OSSD → STO · 안전 경로 필드 세트 전환) · 필수 상태 보고 · 권장 항목 · 필드 크기와 시간 · 포트 계약과 어긋나는 자리 · 공급사 자료(잠정) |
| [servo_drive_requirements.md](servo_drive_requirements.md) | 서보 드라이브 요구사항(TASK-249 S2) — 로봇에 보이는 것은 바퀴 구동기 하나 · EtherCAT CiA 402 기본(CANopen 보급형) · 하드웨어가 닫는 안전 기능(STO · SBC · 정지 감속 · 통신 끊김 정지 · 회생) · 필수 객체 · 권장 항목 · 주기와 시간 · 런타임 계약과 어긋나는 자리 · 공급사 자료 · CANopen 스택 · CiA 402 / ESI 판단 자료(잠정) |
| [imu_requirements.md](imu_requirements.md) | IMU 요구사항(TASK-249 S3) — 로봇에 보이는 IMU 는 하나 · 안전 장치가 아니라 없으면 수평 판정이 안전한 쪽으로 물러남 · 필수 항목(중력 포함 가속도 · 자이로 · 출력률 · 표본 시각) · 권장 항목(자기장 없는 자세 · 증분 각) · 정밀도와 시간 · 포트 계약과 어긋나는 자리 · 공급사 자료(잠정) |
| [safety_power_path_requirements.md](safety_power_path_requirements.md) | 안전 경로 요구사항(TASK-249 S4) — 안전 컨트롤러 · 메인 컨택터와 프리차지 · 브레이크를 한 고리로(로봇에 보이는 포트 넷) · 정지 순서 · 로봇 SW 는 메인 컨택터를 닫지 않음 · 수동 리셋 · 융착 감지 · 필수 상태 보고 · 권장 항목(브레이크 해제 스위치) · 시간 · 포트 계약과 어긋나는 자리 · 공급사 자료(잠정) |
| [pio_module_requirements.md](pio_module_requirements.md) | PIO 모듈 요구사항(TASK-249 S5) — 모듈 하나 = 상대 하나와 선 8 + 8(광 = 주소 없음 · 무선 = 주소) · 규약은 모듈이 아니라 핸드셰이크 실행기가 읽음 · 안전 쪽 기본값(짐이 움직이는 동안 링크가 끊기면 정지 · 상대를 바꾸면 출력 0) · 필수 항목(링크 신호) · 권장 항목 · 시간 · 포트 계약과 어긋나는 자리 · 공급사 · 설비 쪽 자료(잠정) |
| [indicator_lift_conveyor_requirements.md](indicator_lift_conveyor_requirements.md) | 표시등 · 리프트 · 컨베이어 요구사항(TASK-249 S6) — 뜻은 로봇 SW · 출력은 장치 · 표시(뜻 → 패턴 · 24 V DIO · 색만으로 뜻 금지) · 리프트(하드웨어 끝 리밋 · 전원이 끊겨도 떨어지지 않음) · 컨베이어(짐 센서로 스스로 멈춤 · 막힘 · 주행 중 짐 고정) · 포트 계약과 어긋나는 자리 · 공급사 자료(잠정) |
| [bms_requirements.md](bms_requirements.md) | BMS 가 최소한 보고해야 하는 데이터 — 보고 주기 · 필수 항목(SoC · 팩 전압 · 전류 · 충방전 상태 · 온도 · 보호 차단) · 권장 항목 · 보호 · 알람 정보 · 공개 표준 · 공급사에서 받을 자료(잠정) |

---

## 이 폴더를 읽는 법

**결정은 ADR 에, 실측은 구축 가이드에, 이 폴더는 그 둘을 하드웨어 선택의 눈으로 정리한 것이다.**

- 결정 = [ADR-078](../../.cowork/03_design_artifacts/adrs/ADR-078_Robot_Drive_Server_Targets_Linux_PREEMPT_RT.md)(주행 서버의 주 타겟 = Linux + PREEMPT_RT) Amendment 1 — 플랫폼 인증 · 코어 선택 규칙 · 로봇 메모리 정책.
- 실측 = [실시간 타겟 PC 구축 가이드](../../.cowork/04_implementation/rt_target_pc_guide.md) — 플랫폼마다 무엇을 어떻게 쟀고 어떤 값이 나왔는가.
- 적용 스크립트 = [`deploy/rt-target/`](../../deploy/rt-target/README.md).

⚠ 코어 개수별 배정과 최소 CPU 요구사항은 **잠정**이다 — 실제 주행 서버 스레드와 알고리즘 부하를 잰 뒤 확정한다. 시판 CPU 구성은 조사 결과이므로 도입할 때 제조사 사양서로 다시 확인한다.
