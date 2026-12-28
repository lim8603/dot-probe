# Team Board

> 팀 전체 역할·Task 할당 현황 — 누가 무엇을 하고 있는지, 의존 관계는 무엇인지

---

## 목적

프로젝트의 모든 Task가 누구(또는 어떤 역할)에게 배정되었는지,
현재 진행 상태와 의존 관계가 어떤지를 팀 전체가 공유하기 위한 보드다.

- `project_state.md`는 프로젝트 수준의 상태 요약이고
- 이 문서는 **팀원 수준의 할당과 진행**을 추적한다

---

## 팀 구성 모드

- [x] **확정팀**: 실제 팀원이 존재 → 직접 역할 배정
- [ ] **사전배분**: 팀 미확정 → AI가 역할 슬롯과 Task 할당 제안 → Human 승인 후 등록 → 이후 실제 팀원 매칭

> 확정팀이더라도 AI가 업무량 분석 결과 추가 인력이 필요하다고 판단하면,
> 가상 역할 슬롯을 추가 제안할 수 있다. Human 승인 후 등록한다.

---

## 역할 등록부 (Role Registry)

| Role ID | 역할명 | 필요 역량 | 담당 영역 | 배정 팀원 | 상태 |
|---------|--------|----------|----------|----------|------|
| Master | 프로젝트 오너 | 의사결정, 도메인 지식 | 전체 승인·방향 | lim8603 | 배정완료 |
| Forge | Backend 개발 | Rust, gRPC, DB | Core/Server 크레이트, 서버 구현 | AI (Claude Code) | 배정완료 |
| Lux | Frontend 개발 | React, TypeScript, MUI | 클라이언트(`client/`) · 디자인 왕복(`design/`) — 서버 · 계약 · 생성물은 메인에 요청([profile](lux/profile.md)) | AI (Claude Code · worktree `dot-probe-lux`) | 배정완료 · 별도 세션 #439(TASK-246) |
| Sage | Reviewer | 코드 리뷰, 테스트 | 리뷰, E2E/통합 테스트, 검증 | AI (Claude Code) | 배정완료 |
| Pulse | 로봇 측 실시간 개발 | Rust 실시간 · PREEMPT_RT · 장치 I/O | 로봇 실행 코드(`servers/robot` · `core/probe-runtime` · `core/probe-robot` · 장치 · 드라이버) · RT PC 설정 · 측정 · ADR-078. 공유 크레이트 · Fleet ↔ 로봇 계약은 요청으로 넘긴다([profile](pulse/profile.md)) | AI (Claude Code · worktree `dot-probe-pulse`) | 배정완료 (#243) |

> **사전배분 모드**: AI가 기술 스택·기능 분석을 바탕으로 역할 슬롯을 제안하고, Human 승인 후 등록한다.
> **확정팀 모드**: 실제 팀원의 역량에 맞춰 역할을 직접 배정한다.

---

## 활성 Task 할당

| Task ID | 상위 Milestone | 담당 역할 | 상태 | 비고 |
|---------|----------------|----------|------|------|
| TASK-001~007 | MS-001 | Forge | Planned | Core Framework |
| TASK-008 | MS-001 | Sage | Planned | Core 통합 테스트 |
| TASK-009~012 | MS-002 | Forge | Planned | Robot Adapter Layer |
| TASK-013 | MS-002 | Sage | Planned | Adapter 단위 테스트 |
| TASK-014~018 | MS-003 | Forge | Planned | Solution Server MVP |
| TASK-019 | MS-003 | Sage | Planned | Solution E2E 테스트 |
| TASK-020~025 | MS-004 | Forge | Planned | Fleet Server MVP |
| TASK-026 | MS-004 | Sage | Planned | Fleet E2E 테스트 |
| TASK-027~030 | MS-005 | Forge | Planned | Simulation & Replay |
| TASK-031 | MS-005 | Sage | Planned | Determinism 검증 |
| TASK-032~038 | MS-006 | Lux | Planned | Solution Client |
| TASK-039~041 | MS-008 | Forge | Planned | Agent, OTA, Host Sim |
| TASK-042 | MS-008 | Sage | Planned | Agent/HostSim E2E |

---

## 의존 관계 요약

- MS-001 (Core) → MS-002 (Adapter), MS-003 (Solution), MS-004 (Fleet)
- MS-002 + MS-004 → MS-005 (Simulation)
- MS-003 + MS-004 → MS-006 (Client)
- MS-003 → MS-008 (Agent/OTA/HostSim)
- 상세 Task 의존은 `task_registry.md` 참조

---

## 역할 매칭 이력

| 날짜 | 변경 | 이전 | 이후 | 사유 |
|------|------|------|------|------|
| 2026-04-04 | 전 역할 초기 배정 | (미배정) | Master/Forge/Lux/Sage | 프로젝트 팀 구성 확정 |
| 2026-10-03 | Pulse 신설 · TASK-195 P5 ~ P7 · TASK-199 S9 배정 | Forge(S9) | Pulse | #243 Master — RT 리눅스 쪽 로봇 실행 코드만 |
| 2026-11-15 | Lux 별도 세션 · TASK-247 배정 | 메인(Forge 겸임) | Lux | #439 Master(TASK-246) — `client/` · `design/` 만 |

---

## 업무량 분석 메모

- Forge: 30 Tasks (Core/Server 구현 전담)
- Lux: 7 Tasks (Client 전담)
- Sage: 5 Tasks (리뷰/테스트 전담)
- 1인(Master) + AI 3역할 구조이므로 실제 병렬 작업은 불가하며, 순차 진행

---

## 작업 분배 가능 시점 (Task Distribution Readiness)

팀 프로젝트에서 작업을 여러 사람(또는 역할)에게 나눌 수 있는 시점은
**아키텍처와 모듈 경계가 확정된 이후**다.

### 전제 조건

| 조건 | 근거 | 확인 방법 |
|------|------|----------|
| Intent 승인 완료 | 프로젝트 목표와 범위가 합의됨 | `INT-NNN` 상태: Approved |
| 아키텍처 ADR 승인 | 모듈 경계, 계층 구조, 통신 방식이 확정됨 | 관련 ADR 상태: Approved |
| 모듈/기능 분해 완료 | 독립적으로 할당 가능한 작업 단위가 식별됨 | `task_registry.md`에 Task 목록 존재 |
| 인터페이스 계약 정의 | 모듈 간 의존 관계와 인터페이스가 명확함 | `interface_contract.md` 초안 이상 |

### Phase별 작업 분배 가능 범위

| Phase | 분배 가능 여부 | 설명 |
|-------|-------------|------|
| **Define** | 제한적 | 요구사항 수집은 영역별로 나눌 수 있으나, 전체 방향이 먼저 합의되어야 함 |
| **Design** | 부분 가능 | 아키텍처 확정 후 모듈별 상세 설계를 병렬로 진행 가능 |
| **Build** | **최적 시점** | 모듈 분해 + 인터페이스 계약이 있으면 독립적 구현이 가능 |
| **Verify** | 가능 | 기능별/모듈별 테스트를 병렬 수행 가능 |
| **Deliver** | 가능 | 산출물별로 담당자를 나눌 수 있음 |

### AI 자동 판단 기준

AI는 다음 조건이 **모두** 충족되면 "작업 분배 가능" 상태로 판단하고 Human에게 알린다:

1. 최소 1개 이상의 아키텍처 ADR이 Approved 상태
2. `task_registry.md`에 2개 이상의 독립 Task가 존재
3. 각 Task의 의존 관계가 명시되어 있음

> **1인 프로젝트**: 이 섹션은 해당하지 않으나, 추후 팀 확장 시 참조한다.

---

## 진행 규칙

- 담당자가 Task 상태를 변경하면 이 문서와 개인 `my_state.md`를 함께 갱신한다
- AI는 세션 시작 시 이 보드를 읽어 팀 전체 진행 상황을 파악한다
- 담당자 변경, Task 추가/분할은 Master 승인이 필요하다
- 역할 매칭 변경 시 해당 역할의 모든 Task 담당자가 자동 갱신된다
