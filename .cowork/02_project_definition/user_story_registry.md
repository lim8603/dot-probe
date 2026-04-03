# User Story Registry

> User Story 인덱스 — 요구사항 흐름과 구현 추적의 연결 지점을 관리한다

---

## 목적

- User Story의 상태와 우선순위를 짧게 관리한다
- Story 상세는 `user_stories/US-*.md`에서 관리한다
- Intent, Milestone, Task를 연결하는 추적 인덱스로 사용한다

---

## 기록 규칙

- registry에는 `US-000` 같은 더미 ID를 남기지 않는다.
- 항목이 없을 때는 표에 예시 행을 넣지 않고 `현재 등록 User Story 없음`만 남긴다.
- `관련 Intent`, `관련 Milestone`은 실제 연결된 ID만 기록하고, 미연결 항목은 `없음`으로 적거나 비운다.
- `문서 경로`는 상세 Story 문서를 만들었을 때만 채운다.

---

## 공통 Precondition

- 인증된 사용자 로그인 (SOL-USR-006, SOL-USR-007). 역할에 따라 접근 가능 기능이 제한됨.

## User Story 목록

| User Story ID | 제목 | 관련 Intent | 관련 Milestone | 우선순위 | 상태 | 문서 경로 | 비고 |
|---------------|------|-------------|----------------|----------|------|----------|------|
| US-001 | 기준정보 등록 (로봇 모델, 장비, 페이로드, SW 패키지) | INT-001 | 없음 | Must | Draft | `user_stories/US-001.md` | |
| US-002 | 레이아웃 설정 및 World Pack 생성 | INT-001 | 없음 | Must | Draft | `user_stories/US-002.md` | |
| US-003 | 솔루션 생성 및 시뮬레이션 실행 | INT-001, INT-002, INT-003 | 없음 | Must | Draft | `user_stories/US-003.md` | |
| US-004 | 주문 시뮬레이터로 주문 발생 및 전달 | INT-007 | 없음 | Must | Draft | `user_stories/US-004.md` | |
| US-005 | Order → Task 자동 할당 및 실행 | INT-002, INT-004 | 없음 | Must | Draft | `user_stories/US-005.md` | |
| US-006 | 실시간 관제 모니터링 및 긴급 제어 | INT-004, INT-005 | 없음 | Must | Draft | `user_stories/US-006.md` | |
| US-007 | 물동량 시나리오별 운영 사전 검증 | INT-007 | 없음 | Should | Draft | `user_stories/US-007.md` | |
| US-008 | Replay 및 KPI 비교 분석 | INT-002 | 없음 | Should | Draft | `user_stories/US-008.md` | |
| US-009 | 시뮬레이션 → Live 승격 및 OTA 운영 | INT-001, INT-006 | 없음 | Must | Draft | `user_stories/US-009.md` | |

- `우선순위`: `Must` / `Should` / `Could` / `Won't`
- `상태`: `Draft` / `Approved` / `Implemented` / `Deferred`

---

## 워크플로 순서

```
US-001 기준정보 등록
  → US-002 레이아웃 · World Pack
    → US-003 솔루션 생성 · 시뮬레이션 실행
      → US-004 주문 시뮬레이터로 주문 투입
        → US-005 Task 할당 · 실행
          → US-006 실시간 관제 · 긴급 제어
            → US-007 물동량 시나리오 검증
              → US-008 Replay · KPI 분석
                → US-009 Live 승격 · OTA
```

---

## 운영 규칙

- Story가 생기면 `user_stories/US-*.md`를 생성하고 여기에 등록한다.
- Story 상태는 구현 진행과 함께 갱신한다.
- 상세 Acceptance Criteria는 개별 Story 문서에 기록한다.
