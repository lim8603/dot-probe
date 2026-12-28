# MS-007: Solution Client

> React + TypeScript + WASM 웹 클라이언트 — 4개 뷰 + 레이아웃 편집기 + WebGL 공통 렌더링.

---

## 개요

| 항목 | 내용 |
|------|------|
| Milestone ID | MS-007 |
| 관련 Intent | INT-005 (Solution Client) |
| 관련 ADR | ADR-006 (Robot Port Architecture — WebGL 공통, 키오스크 뷰, 라이브 뷰) |
| 의존 | MS-003, MS-005 |
| 상태 | **In Progress (#076)** |
| Task 범위 | TASK-057 ~ TASK-063 + TASK-105, TASK-106 + TASK-058 §A–E + TASK-141 |
| 프론트엔드 스택 | React 19 + Vite + MUI 7 + Storybook 10 (세션 #007~008에서 확정) |

---

## 배경 및 의도

Probe의 모든 사용자 인터페이스를 하나의 웹앱으로 통합한다. ui_spec v1.0 (세션 #007)에서 4개 뷰 구조가 확정되었다.

> **개발·검증 방식 (ADR-032, #116 갱신).** 착수 당시(#007~#008)는 **Storybook 기반 컴포넌트 퍼스트**를 채택했으나, 실제로는 #109 이후 모든 UI 개발·시안 대조·결함 적발이 **실앱 기동 + Playwright E2E**로 이뤄졌다(스토리는 56개 컴포넌트 중 5개에서 멈췄다). #116 에서 Storybook 을 은퇴시키고 검증 표면을 E2E 로 단일화했다. 아래 본문의 "Storybook" 언급은 **당시 기록**이다.

현재 MS-007은 #076에서 착수되어 Slice 0(Fleet WS 실시간 로봇 뷰 + 초기 위치 지정)과 Foundation Sprint(P1~P4: AppShell, API client, auth/RBAC, i18n/Storybook 기반)가 완료된 상태다. #078에서 TASK-058을 TASK-058 §A~E로 분해했고, #080 ADR-020 결정으로 TASK-141(레이아웃/솔루션/번들 스펙·IA 정합)을 신설했다. #081 이후는 TASK-141 정식 반영 전 디자인 이터레이션 게이트 상태다.

ADR-006 논의에서 추가된 범위:
- **WebGL 공통 렌더링 엔진**: 맵 편집기, 시뮬레이션, 모니터링이 동일 렌더러 공유
- **키오스크 뷰** → TASK-060 §A: 구역별 대형 스크린 — 작업 현황 전체화면 표시
- **관제 라이브 뷰** → TASK-060 §B: WebRTC로 로봇 카메라 영상 온디맨드 시청

---

## Task 요약

| Task | 제목 | 담당 | 상태 | 핵심 산출물 |
|------|------|------|------|------------|
| TASK-057 | AppShell + 라우팅 + Redux Store | Lux | **Done (#076)** | AppShell, routing, Redux store, API client, auth/RBAC, i18n, Storybook 기반 완료 |
| TASK-058 | 솔루션 관리 뷰 | Lux | **Decomposed (#078)** | ui_spec §3.1 → TASK-058 §A~E로 분해 |
| TASK-058 §A | 공통 CRUD 프레임 + 기준정보 셸 | Lux | Planned | ⓪ IA 1장 + 핵심 화면 와이어프레임(선행) → 서버 페이지네이션 계약 + `useCrudResource` + 폼 프레임 + `/solutions` 허브. 기반 |
| TASK-058 §B | 사용자 관리 뷰 | Lux | Planned | users CRUD(역할·논리삭제·admin-only), ui_spec §3.1.1 |
| TASK-058 §C | 설비 / SW 패키지 뷰 | Lux | Planned | 단순 CRUD 2종(JSON 동적 폼·파일 업로드), §3.1.1 |
| TASK-058 §D | 로봇 모델·인스턴스 / 운반물 뷰 | Lux | Planned | 마스터-디테일 2종, §3.1.1 |
| TASK-058 §E | 솔루션 라이프사이클 뷰 | Lux | Planned | 목록/상세/로봇배정/Promotion Gate, §3.1.2 |
| TASK-141 | ADR-020 반영 — 레이아웃/솔루션/번들 스펙·IA 정합 | Master + Lux | Planned | #081 디자인 이터레이션 게이트 후 canonical 문서 반영 |
| TASK-059 | 레이아웃 편집기 | Lux | Planned | CAD 임포트, Zone/Route 편집, ui_spec §4 |
| TASK-060 | 관제 뷰 | Lux | Planned | 실시간 맵, KPI 대시보드, Live Rewind |
| TASK-105 | 키오스크 뷰 (구역별 대형 스크린, 전체화면, 자동 새로고침) | Lux | Planned | ADR-006 §6, WebGL 공통 엔진 활용 (구 TASK-060 §A) |
| TASK-106 | 관제 라이브 뷰 (WebRTC 플레이어 컴포넌트, 온디맨드 영상) | Lux | Planned | ADR-006 §6, MS-011 Phase 4 연계 (구 TASK-060 §B) |
| TASK-061 | 주행 뷰 | Lux | Planned | 로봇 상태, 수동 제어, E-Stop, 새 창 전략 |
| TASK-062 | 분석 뷰 | Lux | Planned | Replay, Benchmark, Event Log 검색 |
| TASK-063 | WASM 통합 | Lux | Planned | probe-world, probe-event |

---

## 참고

- ui_spec v1.0: 세션 #007에서 작성, #008에서 6건 리뷰 완료
- Storybook 세팅: 세션 #008에서 완료
- 크로스플랫폼 규칙 확정 (세션 #008)
- WebGL 공통 컴포넌트는 TASK-060 내부에서 구현, 키오스크 뷰(TASK-060 §A)와 라이브 뷰(TASK-060 §B)는 ADR-006에 따라 MS-007에 배치
- 📌 **구현 전 ADR-006 §6 (클라이언트 WebGL 공통 렌더링) 참조 필수**
