# 의사결정 권한 매트릭스 (Decision Authority Matrix)

> 누가 무엇을 결정하는가 — Human/AI/Joint 의사결정 경계 정의

---

## 목적

AI와 Human이 협업할 때, 모든 결정에 동일한 수준의 검증이 필요한 것은 아니다.
이 문서는 의사결정의 권한 수준을 명확히 하여 **불필요한 대기를 줄이고, 중요한 결정에 집중**할 수 있도록 한다.

---

## 권한 수준 (Authority Levels)

| Level | 이름 | 설명 |
|-------|------|------|
| **H** | Human Decides | Human이 최종 결정. AI는 옵션과 근거를 제시 |
| **J** | Joint Decision | AI가 제안하고 Human이 검토·승인 후 진행 |
| **A** | AI Autonomous | AI가 자율 판단하여 진행. 사후 리뷰 가능 |

---

## 의사결정 매트릭스 (Decision Matrix)

| 영역 | 결정 사항 | Level | 비고 |
|------|----------|-------|------|
| **아키텍처** | 핵심 기술 스택 선정 | H | |
| | 설계 패턴 선택 | J | AI가 trade-off 분석 제시 |
| | 모듈 내부 구조 | A | 컨벤션 범위 내 |
| **요구사항** | 기능 범위 확정 | H | |
| | 요구사항 상세화 | J | AI가 초안, Human 검증 |
| | 수락 기준 작성 | J | |
| **구현** | 알고리즘/로직 선택 | J | |
| | 변수명/함수 시그니처 | A | 컨벤션 준수 전제 |
| | 에러 핸들링 전략 | J | |
| | 리팩토링 | A | 기능 변경 없는 경우 |
| **테스트** | 테스트 전략 | J | |
| | 테스트 코드 작성 | A | |
| **문서** | 산출물 구조 변경 / 목록 문서 승격 | H | Human 승인 후 진행 |
| | 문서 내용 작성/수정 | A | Human 리뷰 전제 |
| **형상관리** | 브랜치 전략 | H | |
| | 커밋 메시지 | A | 컨벤션 준수 |

---

## 운영 룰 (Operational Rules)

> 의사결정 매트릭스를 보완하는 cowork 운영상 강제 룰. 모든 멤버 (Human + AI) 가 준수.

### Rule 1 — ADR Hard Reset 원칙 (2026-04-25 #059, TASK-127B 등록)

**ADR 본문 변경 시 amendment 박스를 누적시키지 않는다. Hard reset 방식으로 처리한다.**

- **Hard reset 방식**: 변경된 결정을 **"원래부터 그 결정이었던 것처럼"** ADR 본문에 통합 재작성. 기존 amendment 박스는 제거.
- **결정 이력 보존 경로**: ADR 본문이 아니라 (a) commit 히스토리, (b) 세션 로그, (c) 관련 TASK 문서. 본문은 항상 "현 시점 결정" 만 표상.
- **이유**:
  - Amendment 누적이 stale precedent 로 잘못 인용되어 새 결정의 토대를 무너뜨리는 메타 패턴 (#057 발견) 방지.
  - 외부 독자가 ADR 을 읽을 때 "현 결정" 을 즉시 파악 가능.
- **예외 없음**: 도메인 본질이 진화한 amendment (예: ADR-005 #1~#3 의 5-grade → MotionEnvelope → Thermal) 도 본문 통합. 진화 이력은 commit/세션 로그로 충분히 추적 가능.
- **신규 ADR 부터 즉시 적용**. 기존 amendment trail 누적 ADR 은 TASK-127B Phase B3 + TASK-127C 에서 일괄 정리.

### Rule 2 — Deferred Precedent 인용 금지 (2026-04-25 #059, TASK-127B 등록)

**deferred 상태로 미실행된 결정은 새 결정의 precedent (선례) 로 인용 금지.**

- **Precedent 자격**: **실행 완료된 결정만** precedent 로 인용 가능. "결정만 되고 실행 미뤄진" 상태는 precedent 가 아님.
- **deferred 결정의 위치**: 처리 우선순위와 트리거 조건이 명시된 인벤토리 (`deferred_decisions_inventory.md`) 또는 ADR 본문에 명시적 deferred 박스로 보존.
- **새 결정 시 검증 절차** (AI):
  1. 인용하려는 선례가 **실행 완료** 상태인지 우선 확인 (코드/문서 실태 점검).
  2. 상태가 deferred 또는 미실행이면 **선례로 사용하지 말고**, 결정 자체를 다시 펼쳐 검토.
- **이유**: stale precedent 가 새 결정의 토대를 무너뜨리는 메타 패턴 (#057 TASK-081D Cancelled 잔재 인용 / adapter→interface deferred 인용) 방지.
