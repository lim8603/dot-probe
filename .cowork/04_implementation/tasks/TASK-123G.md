# TASK-123G: Clippy Drift Cleanup — Phase G (probe-tests + 나머지 작은 크레이트)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-123G |
| 시리즈 | TASK-123A ~ TASK-123H |
| 관련 Milestone | MS-004 (Infra/Quality) |
| 담당 | Forge |
| 상태 | Planned |
| 의존 | TASK-123A (Policy), TASK-123B (auto-fix pass) |
| 세션 | (미착수) |

---

## 의도

남은 작은 크레이트들의 warning 을 일괄 정리하여 workspace 0 warnings 에 도달.

### 대상 크레이트 (합산 ~63건)

- `probe-tests` (31 warnings, test-only)
- `probe-adapter-vda5050` (~8, test)
- `probe-adapter-sim` (~5, test)
- `probe-event` (~2, test)
- `probe-filter` (~1, test)
- `probe-profile` (~2, test)
- `probe-adapter` (~1, lib)
- 기타 plugins (확인 필요)

### 범위

- 해당 크레이트들의 lib + tests
- 각 크레이트 cargo clippy 0 warnings 확인

### 범위 외

- workspace 전체 재검증 (TASK-123H)

---

## 성공 기준

- 위 크레이트들 개별로 `cargo clippy -p <crate> --all-targets` 0 warnings
- 테스트 회귀 0
- 모든 `#[allow]` 에 rationale 주석 존재

---

## 참조

- TASK-123A (Appendix C)
- TASK-123B (auto-fix 후 잔여 집계)
