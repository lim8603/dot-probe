# TASK-123F: Clippy Drift Cleanup — Phase F (probe-navigation-hierarchical-mppi + probe-runtime)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-123F |
| 시리즈 | TASK-123A ~ TASK-123H |
| 관련 Milestone | MS-004 (Infra/Quality) |
| 담당 | Forge |
| 상태 | Planned |
| 의존 | TASK-123A (Policy), TASK-123B (auto-fix pass) |
| 세션 | (미착수) |

---

## 의도

2번째 큰 크레이트 쌍 정리.

- `plugins/navigations/probe-navigation-hierarchical-mppi` (90 warnings, auto-fix 57)
- `core/probe-runtime` (79 warnings, auto-fix 36)

### 예상 주요 lint

- navigation (MPPI): 대량의 수치 연산 + SIMD/loop → `cast_*`, `similar_names` (k, n, m 등 수학 표기), `needless_range_loop` (이미 일부는 기존 세션에서 수정), `many_single_char_names`
- runtime: thread / async 코드 → `uninlined_format_args`, `redundant_closure_for_method_calls`, `must_use_candidate`, `single_match_else`, `missing_errors_doc`

### 범위

- 해당 2 크레이트의 lib + tests

### 범위 외

- MPPI 알고리즘 변경, runtime 스레드 구조 변경

---

## 성공 기준

- `cargo clippy -p probe-navigation-hierarchical-mppi --all-targets` 0 warnings
- `cargo clippy -p probe-runtime --all-targets` 0 warnings
- 테스트 회귀 0
- 모든 `#[allow]` 에 rationale 주석 존재

---

## 리스크

- MPPI 의 `similar_names` 는 수식 기호 관례 강함 → `#[allow]` 다수 발생 예상. 모듈 레벨 `#![allow]` 유혹 가능하나 Policy 에 따라 최소 단위 유지.
- runtime 의 format_args inline 이 가독성 저하 (복잡한 `tracing` 매크로) 경우 `#[allow(clippy::uninlined_format_args)]` 허용.

---

## 참조

- TASK-123A (Appendix C)
