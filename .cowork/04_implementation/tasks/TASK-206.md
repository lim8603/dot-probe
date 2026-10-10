# TASK-206 — 로봇 부팅 자가 검증 단계

| 항목 | 값 |
|---|---|
| 상태 | **Planned (#277)** — 등재만. 계획 착수 = TASK-205 뒤 · Master 「권고대로」(#277) |
| 담당 | Forge + Sage · 로봇 쪽 = Pulse |
| Milestone | MS-005 · MS-010 |
| Intent | INT-003 |
| 유래 | Pulse #276 → 메인 전할 말 A-1 · Master 「부팅 자가 검증 단계도 따로 계획 · 메인에서 계획하도록」 |
| 관련 | ADR-079 D3 · D4 · ADR-011 · TASK-204(ADR-079 Am.8 · `initializing` 거절 사유) · TASK-193(관제 부팅 시퀀스 — 이름만 비슷) · Pulse 커밋 `4b84dd61`(`pulse/docking-motion` · develop 미합류) |

## 0. 유래

Pulse #276 에서 Critical 고장은 **재기동으로만** 풀기로 정했다(`4b84dd61` — Emergency 하나라도 = `EmergencyStop` · Critical 만 = `Fault` + `CRITICAL_FAULT` 래치 · E-Stop 리셋은 Critical 을 풀지 않는다). ADR-079 D4 표 「Critical 해제 = 점검 · 재시작」과 일치해 ADR 변경은 없었다.

Master 근거(#276): *「SW 는 HW 조치가 어떻게 됐는지 모르니 부팅 때 자가검증 단계를 다시 거치게 하는 것이 최소한의 선택」.* 그런데 그 자가 검증 단계가 로봇 SW 에 없다.

## 1. 있는 것 · 없는 것 (#276 Pulse 조사 · #277 대조)

- **지금 재기동이 하는 일** = 래치 비움 · 장치 다시 읽기 · 초기화(첫 위치 · ADR-011). 초기화 → 준비 사이에 장치 점검 관문이 없다.
- **없다**: 브레이크 체결 시험 · 컨택터 개방(융착) 확인 · 안전 센서 응답 확인 같은 부팅 단계. 이름(`self_test` · `selftest` · 자가 진단)과 동작(브레이크 · 컨택터 시험) 둘 다로 찾았다. 스캐너 스텁 주석에 「self-test failure」라는 낱말이 한 번 나올 뿐 단계는 아니다. 프리차지는 PLC 몫이다.
- **있는 재료**: `SafetyMonitor::report_critical_fault` · `clear_critical_fault`(호출처 없음 · `CRITICAL_FAULT` 래치) · 장치 `DeviceInfo` 연결 상태 · 통신 끊김 알람(Critical · Emergency) · TASK-204 수락 판정의 `initializing` 사유.
- **Critical 코드의 성질**: 대부분 한 순간에만 관측된다(융착 = 열 때만 · 브레이크 체결 시한 = 체결 명령 때만 · BMS 플래그 유지는 펌웨어마다). 그래서 「센서가 풀림 = 원인 해결」을 SW 가 보장하지 못하고, 부팅 때 능동 시험으로 다시 확인할 자리가 필요하다.

## 2. 계획 때 정할 쟁점

1. **무엇을 검증하나** — 브레이크 체결 · 컨택터 융착 · 안전 센서(스캐너 · 범퍼 · 비상 스위치) · BMS · 구동기 응답. 모델마다 장착이 다르므로 장착 능력에서 목록을 만든다.
2. **현장 물리 절차** — 브레이크 체결 시험 중 구동 토크를 거는가 · 컨택터를 열고 닫는 순서 · 사람이 곁에 있어야 하는가. **추론하지 않고 Master 에게 묻는다.**
3. **실패하면** — Critical 유지(재기동 반복 = 같은 시험) · 어떤 실패가 Emergency 인가 · 알람 코드.
4. **순서** — 자가 검증 → 초기화(첫 위치)인가, 병행인가. 첫 위치 찾기에 주행이 필요한 모델과의 관계.
5. **관제가 보는 상태** — 실행 축 `Initializing` 의 하위 단계인가 별도 사유인가(TASK-204 `initializing` · conduit `RobotState.run_state`) · 콘솔 표시.
6. **ADR** — 승격 판단(안전 · 운영 영향이 길다 → ADR-079 Amendment 또는 새 ADR).
