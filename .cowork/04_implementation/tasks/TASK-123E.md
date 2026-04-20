# TASK-123E: Clippy Drift Cleanup — Phase E (probe-localization-reflector + probe-perception-traversal-grid)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-123E |
| 시리즈 | TASK-123A ~ TASK-123H |
| 관련 Milestone | MS-004 (Infra/Quality) |
| 담당 | Forge |
| 상태 | Planned |
| 의존 | TASK-123A (Policy), TASK-123B (auto-fix pass) |
| 세션 | (미착수) |

---

## 의도

plugins 카테고리의 2 크레이트 (localization, perception) 의 남은 pedantic warning 을 Policy 기준으로 해결.

- `plugins/localizations/probe-localization-reflector` (22 warnings, auto-fix 9)
- `plugins/perceptions/probe-perception-traversal-grid` (29 warnings, auto-fix 4 — auto-fix 적용률 낮음, 수동 비중 높음)

### 예상 주요 lint

- traversal-grid: grid 좌표 캐스트 (`cast_possible_truncation` 의 전형적 산지) → Appendix C SAFETY 주석 일괄 적용
- reflector: 수학 연산 (SVD 포즈, HDOP) → `similar_names` / `float_cmp` / `cast_precision_loss`

### 범위

- 해당 2 크레이트의 lib + tests
- plugins/ 하위의 다른 크레이트는 Phase G 에서 처리

### 범위 외

- 다른 plugin 카테고리 (navigations → Phase F)
- 알고리즘 변경 (SVD 구현 변경 등)

---

## 성공 기준

- `cargo clippy -p probe-localization-reflector --all-targets` 0 warnings
- `cargo clippy -p probe-perception-traversal-grid --all-targets` 0 warnings
- 테스트 회귀 0
- 모든 `#[allow]` 에 rationale 주석 존재

---

## 참조

- TASK-123A (Appendix C)
