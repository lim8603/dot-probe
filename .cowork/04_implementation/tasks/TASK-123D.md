# TASK-123D: Clippy Drift Cleanup — Phase D (probe-robot)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-123D |
| 시리즈 | TASK-123A ~ TASK-123H |
| 관련 Milestone | MS-004 (Infra/Quality) |
| 담당 | Forge |
| 상태 | Planned |
| 의존 | TASK-123A (Policy), TASK-123B (auto-fix pass) |
| 세션 | (미착수) |

---

## 의도

`probe-robot` (95 warnings — 시리즈 최대) 의 수동 판단 warning 을 해결. auto-fix 후 잔여 ~15건 예상 (실제는 TASK-123B 완료 후 재집계).

probe-robot 은 safety / kinematics / motion / health / envelope / mapping / power_envelope / charge_progress 등 모듈이 많고 float 비교 / 수치 cast / 도메인 네이밍이 빈번 → Appendix C 의 `cast_*` SAFETY 주석과 `float_cmp` 테스트 전환 패턴이 가장 많이 적용되는 크레이트.

### 범위

- `core/probe-robot/src/` 전체 (kinematics, motion, safety, snapshot, health, envelope, mapping, power_envelope, charge_progress, smoother, astar, traversal, path_follower, odometry, runtime, motor, types, lib)
- test files 포함 (`#[cfg(test)]` 모듈)
- TASK-103 에서 도입된 새 모듈들의 `cast_*` / `similar_names` 처리

### 범위 외

- probe-robot 외 크레이트
- probe-robot 의 API 변경 (공개 타입 rename 등)

---

## 성공 기준

- `cargo clippy -p probe-robot --all-targets` 0 warnings
- `cargo test -p probe-robot` 회귀 0
- 모든 `#[allow]` 에 rationale 주석 존재
- SAFETY 주석 형식 일관성 (Appendix C 기준)

---

## 리스크

- probe-robot 은 workspace 에서 가장 많은 소비자를 가짐 (probe-runtime / probe-tests / plugins). `#[must_use]` 추가 또는 함수 시그니처 변경은 호환성 영향 확인 필요.
- float_cmp 테스트 전환 시 기존 assertion 의 tolerance 가 암시적이므로 `approx` epsilon 선택 신중.

---

## 참조

- TASK-123A (Appendix C Lint Triage Matrix)
- TASK-123B (auto-fix 후 잔여 warning 집계)
