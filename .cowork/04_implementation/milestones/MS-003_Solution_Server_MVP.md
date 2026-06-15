# MS-003: Solution Server MVP

> 솔루션(현장) 관리 서버 — 기준정보 CRUD, 솔루션 라이프사이클, OTA, World Pack 생성, sim 인스턴스화(`SimulatorControlPort` driver).

---

## 개요

| 항목 | 내용 |
|------|------|
| Milestone ID | MS-003 |
| 관련 Intent | INT-001 (Solution Management) |
| 관련 ADR | ADR-017 (Simulation — Solution = SimulatorControlPort driver) |
| 의존 | MS-001 |
| 상태 | Planned |
| Task 범위 | TASK-014 ~ TASK-019 |
| 세션 | 미착수 |

---

## 배경 및 의도

### 해결하려는 문제

Probe 시스템의 마스터 서버. 현장(솔루션)을 생성하고, 기준정보(로봇 모델, 맵, 장비)를 관리하고, 솔루션 라이프사이클(Draft → Active → Archived)을 운영한다. OTA 펌웨어 배포와 World Pack(맵 데이터) 생성도 이 서버가 담당한다.

또한 ADR-017(평면 ②)에 따라 Solution 서버는 **`SimulatorControlPort` 의 driver** 다 — sim 모드 솔루션 인스턴스화(로봇 roster·모델·per-robot 통신 인터페이스 선택·world·fidelity), start/stop/reset, speed/scenario 제어, sim 준비상태(preparing→ready→running→stopped) 보고를 담당한다. 단 인스턴스화 **이후** 로봇 주행 제어·텔레메트리는 Fleet↔(sim)로봇이 평면 ①(`FleetInterfacePort`)로 처리한다. **Solution 은 *띄우고*, Fleet 은 *운전*한다.**

### 핵심 기술

- PostgreSQL (data_model.md 기반 스키마)
- Axum REST API
- Ed25519 서명 검증 (OTA)
- probe-world 활용 World Pack 생성
- `SimulatorControlPort` driver (ADR-017, sim 인스턴스화 — 포트 메서드 설계는 TASK-129)

---

## Task 요약

| Task | 제목 | 담당 | 상태 | 핵심 산출물 |
|------|------|------|------|------------|
| TASK-014 | PostgreSQL 스키마 마이그레이션 | Forge | Planned | data_model.md → SQL DDL |
| TASK-015 | REST API (기준정보 CRUD) | Forge | Planned | servers/solution, Axum |
| TASK-016 | 솔루션 라이프사이클 | Forge | Planned | Draft→Active→Archived, Promotion Gate |
| TASK-017 | OTA API (업로드, 서명, 배포) | Forge | Planned | Ed25519 서명 검증 |
| TASK-018 | World Pack 생성 파이프라인 | Forge | Planned | probe-world IR → 배포 패키지 |
| TASK-019 | Solution Server E2E 테스트 | Sage | Planned | 전체 플로우 검증 |

---

## 참고

- MS-004 Phase 3+와 **병렬 진행 가능** (의존 관계 없음)
- MS-005 (Fleet), MS-007 (Client), MS-008 (Agent)이 이 서버에 의존
- ADR-017 평면 ②: Solution 의 `SimulatorControlPort` driver 역할은 TASK-016(라이프사이클)/TASK-018(World Pack)의 자연 확장이며, 포트 메서드 설계는 **TASK-129** 에서 확정 → MS-006(Simulation) 연계
- 환경 준비 필요: Docker (PostgreSQL), protoc 로컬 설치
