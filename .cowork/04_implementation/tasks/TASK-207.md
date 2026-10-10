# TASK-207 — 로봇 누적 데이터 (라이프타임 카운터)

| 항목 | 값 |
|---|---|
| 상태 | **Planned (#277)** — 등재만. 계획 착수 = TASK-205 뒤 · Master 「권고대로」(#277) |
| 담당 | Forge + Lux + Sage · 로봇 쪽 = Pulse |
| Milestone | MS-010 · MS-005 |
| Intent | INT-003 |
| 유래 | Pulse #276 → 메인 전할 말 A-2 · Master 질문 「로봇 누적 데이터(누적 운영 · 충전 시간 · 주행거리 · 작업 횟수) 계획 여부」 → 「따로 계획 · 메인에서」 |
| 관련 | ADR-006 §7 · TASK-089 · `design_decisions_robot_state_axes.md` §6-1 · MS-010 결선 트리거 표(Maintenance 행) |

## 0. 유래

출고 · SW 설치 이후의 누적 운영 시간 · 충전 시간 · 주행거리 · 작업 횟수 같은 값을 관리하고 조회에 답하는 계획이 있는지 Master 가 물었다(#276). 조각은 있으나 하나로 묶인 계획은 없었다.

## 1. 있는 것 · 없는 것 (#276 Pulse 조사 · #277 대조)

- **① 장치 단위 누적 = 저장 경로만**(ADR-006 §7 · TASK-089 Done #065) — `ports/probe-recording` `MaintenanceStore` · `core/probe-runtime/src/maintenance.rs` `MaintenanceTask` · `plugins/adapters/maintenance/probe-maintenance-sqlite`(로봇 로컬 SQLite). **생산자가 없다**: `maintenance.rs` 모듈 문서가 「No producer is wired yet」라고 적고, `RobotProcess::attach_maintenance` 를 부르는 로봇 서버가 없다(호출처 = 시험뿐). 가상 장치는 `MaintenanceCounters::ZERO` 만 낸다.
- **MS-010 결선 트리거**(MS-010 문서 Maintenance 행): 「MS-005 와 묶어 — 가상 장치 카운터 누적 + Fleet 보고 동시」. **이월 표에 없었다** → 이 Task 가 그 트리거를 흡수한다.
- **② 부품 수명 KPI**(`design_decisions_robot_state_axes.md` §6-1 · #148) — `HealthGrade` 재정의(배터리 SoH · 사이클 · 모터 가동 시간 · 소모품 교체 주기 · 기준정보 「부품」 축 · 시계열 + 원장 · 프레임엔 revision 만). Task · 이월에 없었다 → 이 Task 의 범위로 묶는다.
- **없다**: 로봇 단위 누적(운영 · 충전 시간 · 주행거리 · 작업 횟수) · SW 재설치를 넘는 보존 · 관제 · 솔루션의 조회 경로 · 요구사항 항목(운반물 「사용 이력」 SOL-LOAD-002 뿐). 에이전트 `host_uptime_secs` 는 부팅 이후 값이다.

## 2. 계획 때 정할 쟁점

1. **정본 위치** — 권고 출발점(Pulse): 로봇 로컬이 정본(로봇은 관제 · 현장을 옮겨 다닌다) · 관제 · 솔루션은 사본으로 조회에 답한다.
2. **SW 재설치 · 교체를 넘는 보존** — 저장 위치(설치 디렉터리 밖) · 장치 교체 때 부품 단위 값의 이관 · 초기화는 누가.
3. **항목 목록** — 로봇 단위(가동 · 충전 · 주행거리 · 작업 · 비상정지 횟수) · 장치 단위(①) · 부품 수명(②)의 경계.
4. **생산자** — 주기 표본(장치 `maintenance()`) · 이벤트 누적(작업 완료 · 충전 종료) · 단조 시계(도메인 원칙).
5. **보고 · 조회 계약** — conduit 상태에 싣는가 별도 조회인가 · 관제 · 솔루션 저장 · 콘솔 화면(디자인 요청).
6. **ADR** — 승격 판단(저장 · 계약 · 보존 정책이 얽힌다).
