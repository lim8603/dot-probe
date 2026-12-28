# MS-008: Agent, OTA & Host Sim

> 에지 디바이스 관리 에이전트, OTA 배포 파이프라인, 상위 시스템 시뮬레이터.

---

## 개요

| 항목 | 내용 |
|------|------|
| Milestone ID | MS-008 |
| 관련 Intent | INT-006 (SW Agent & OTA), INT-007 (Host Simulation) |
| 관련 ADR | ADR-006 (Robot Port Architecture — probe-system OS 모니터링, §1.7 HostInterfacePort) |
| 의존 | MS-003 |
| 상태 | **In Progress (#141 정정)** |
| Task 범위 | TASK-064 ~ TASK-067 |

---

## 배경 및 의도

### Agent (INT-006)

로봇/엣지 디바이스에 상주하는 경량 에이전트. 디바이스 등록, 헬스 체크, OTA 펌웨어 설치를 수행한다. Solution Server의 OTA API(TASK-017)와 연동.

ADR-006 논의에서 추가된 범위:
- **OS 리소스 모니터링**: CPU, 메모리, 디스크 등 — `sysinfo` 크레이트 래핑 (`probe-system`)
- Agent가 시스템 헬스를 주기적으로 수집하여 서버에 보고 (본업)

### Host Simulator (INT-007)

실제 MES/WMS 없이 현실적인 주문 패턴을 생성하여 Fleet Server를 테스트한다.

- **`HostInterfacePort`를 통해 Fleet Server와 통신** (ADR-006 §1.7)
- `builtins/`의 간이 MCS/WMS도 같은 `HostInterfacePort`를 사용하지만, Host Simulator는 **시뮬레이션 전용** (패턴 실험, sim_time 기반)이고 간이 서버는 **실환경 운영용**
- 배포 경로: `servers/host-sim/`

---

## Task 요약

| Task | 제목 | 담당 | 상태 | 핵심 산출물 |
|------|------|------|------|------------|
| TASK-064 | servers/agent (등록, 헬스, OTA 실행) | Forge | Planned | 경량 에이전트 바이너리 |
| TASK-065 | OTA 배포 파이프라인 | Forge | Planned | Safety Check → Install → Health Check |
| TASK-066 | servers/host-sim (Host 시뮬레이션, Order 패턴 생성) | Forge | Planned | 시간대별/패턴별 주문 생성기 |
| TASK-067 | Agent/HostSim E2E 테스트 | Sage | Planned | 전체 플로우 검증 |

---

## 참고

- TASK-017 (OTA API)이 선행되어야 Agent의 OTA 실행 가능
- probe-system (OS 모니터링 유틸)은 Agent 외에 Robot Server에서도 자기 보호용으로 사용
