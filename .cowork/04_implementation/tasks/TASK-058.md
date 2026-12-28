# TASK-058: 솔루션 관리 뷰 (CRUD 화면, 솔루션 라이프사이클)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-058 |
| 관련 Milestone | MS-007 |
| 담당 | Lux |
| 상태 | Done (#092) |

- 의존: TASK-057 · TASK-136
- 비고: ui_spec §3.1. 과대범위라 TASK-058 §A–E 로 분해, OTA · Order 시뮬 · 작업지시서 · 레이아웃 CRUD 는 범위 밖. 솔루션↔레이아웃 관계는 ADR-020(하이브리드 · 현장당 단일 라이브)으로 재정의, 반영은 TASK-141. 상세 = #078 세션 로그

## 스텝

| 스텝 | 제목 | 담당 | 상태 | 의존 | 결과 |
|---|---|---|---|---|---|
| §A (옛 번호 `TASK-058A`) | 공통 CRUD 프레임 + 기준정보 셸 | Lux | Done (#087) — Sage Review Pass | TASK-057 · TASK-136 · TASK-141 | 스키마 우선 계약(utoipa → openapi.json → gen:api) · `/master/*` · 서버 Paged/ETag/If-Match 412 · 클라 useCrudResource 등 공용 프레임 + 3섹션 셸 + 장비 레퍼런스 뷰. 상세 = #087 세션 로그 |
| §B (옛 번호 `TASK-058B`) | 사용자 관리 뷰 | Lux | Done (#088) — Sage Review 반영 | TASK-058 §A | 사용자 뷰 + users:manage 권한 + useCrudEditDialog + Playwright E2E 신설 + 부트스트랩 admin 계정 · 예약명. 상세 = #088 세션 로그 |
| §C (옛 번호 `TASK-058C`) | 장비 / SW 패키지 뷰 | Lux | Done (#089) — Sage Review 반영 | TASK-058 §A | 장비 동적 폼(서버 스키마 SSOT `GET /equipment-types`) + SW 업로드(Ed25519 검증) + 공통 훅 3종. 상세 = #089 세션 로그 |
| §D (옛 번호 `TASK-058D`) | 로봇 모델·인스턴스 / 페이로드 뷰 | Lux | Done (#090) | TASK-058 §A | 로봇 · 페이로드 Pattern B 마스터-디테일(순수 클라) + CrudTable 행 선택 + InstanceRuntimeLink. 이월 = seed_pose 서버 필드 · 레이아웃 공통화. 상세 = #090 세션 로그 |
| §E (옛 번호 `TASK-058E`) | 솔루션 라이프사이클 뷰 | Lux + Forge | Done (#092) — Sage Review 반영 | TASK-058 §A · TASK-058 §B–D | 서버(승격 축 · 배경당 단일 라이브 · promote 원자 스위칭 · clone · audit) + 클라(J5 탭 · J6 게이트 · J2 계보). 상세 = #092 세션 로그 |
