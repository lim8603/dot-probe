# TASK-123C: Clippy Drift Cleanup — Phase C (probe-device + probe-math)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-123C |
| 시리즈 | TASK-123A ~ TASK-123H |
| 관련 Milestone | MS-004 (Infra/Quality) |
| 담당 | Forge |
| 상태 | Planned |
| 의존 | TASK-123A (Policy), TASK-123B (auto-fix pass) |
| 세션 | (미착수) |

---

## 의도

`probe-device` (34 warnings, auto-fix 후 잔여 ~5 추정) + `probe-math` (6 warnings, auto-fix 후 잔여 ~3 추정) 에 남은 수동 판단 warning 을 Policy (Appendix C) 기준으로 해결.

### 이 세션에서 처음 사용될 가능성이 있는 항목

- **`approx = "0.5"` 를 workspace `[dev-dependencies]` 로 추가** — `probe-math` 의 float 수학 테스트에서 첫 사용 예상 (`assert_relative_eq!`).

### 범위

- probe-device: BMS/Contactor 관련 `cast_*`, `similar_names`, `must_use_candidate` 등
- probe-math: `similar_names` (수학 관용 표기 — `sinr_cosp` vs `siny_cosp` 은 `#[allow]` + 공식 주석), `many_single_char_names` (쿼터니언 `w, x, y, z` — `#[allow]` + 관용 주석), `float_cmp` in tests → `approx` 전환
- 회귀 테스트 (해당 2 크레이트 단위) + workspace 전체 빌드

### 범위 외

- 다른 크레이트의 warning (Phase D~G)
- `approx` 외 추가 의존성 도입

---

## 성공 기준

- `cargo clippy -p probe-device --all-targets` 0 warnings
- `cargo clippy -p probe-math --all-targets` 0 warnings
- 해당 크레이트 테스트 회귀 0
- 모든 `#[allow]` 에 rationale 주석 존재

---

## 참조

- TASK-123A (Appendix C Lint Triage Matrix)
