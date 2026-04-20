# TASK-123B: Clippy Drift Cleanup — Phase B (Workspace Auto-fix Pass)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-123B |
| 시리즈 | TASK-123A ~ TASK-123H |
| 관련 Milestone | MS-004 (Infra/Quality) |
| 담당 | Forge |
| 상태 | Planned |
| 의존 | **TASK-123A** (Policy 확정) |
| 세션 | (미착수) |

---

## 의도

`cargo clippy --fix --workspace --allow-dirty --all-targets` 를 안전하게 일괄 실행하여 auto-fix 가능한 ~250건의 pedantic warning 을 선행 처리. Phase C~G 에서는 수동 판단 필요한 warning 만 남겨 리뷰 집중도를 높임.

### 범위

- workspace 전체 auto-fix 실행 (실험적 보수/회귀 방지 포함)
- 회귀 검증: `cargo test --workspace` (1162 tests 유지)
- `cargo clippy --workspace --all-targets 2>&1` 재집계 → 크레이트별 남은 warning 수 기록
- TASK-123A 의 Appendix C 와 대조하여, auto-fix 결과가 policy 에 위배되는 항목이 있으면 rollback 후 별도 세션에서 수동 처리 (예: `doc_markdown` 은 auto-fix 로도 안전하지만, `manual_let_else` 같은 구조 변경은 신중)
- Commit 2건 분리: (1) `refactor(clippy-1.94): workspace auto-fix pass` + (2) `docs(cowork): TASK-123B complete — N warnings → M`

### 범위 외

- `#[allow]` 추가 (Phase C~G)
- 수동 리팩터링 (Phase C~G)
- CI 설정 변경 (Phase H)

---

## 실행 프로세스 (체크리스트)

1. baseline pin: `cargo clippy --workspace --all-targets > baseline_before.txt`
2. baseline 테스트: `cargo test --workspace` → 1162 passed 확인
3. auto-fix 실행: `cargo clippy --fix --workspace --allow-dirty --all-targets`
4. fmt: `cargo fmt --all`
5. post pin: `cargo clippy --workspace --all-targets > baseline_after.txt`
6. 회귀 테스트: `cargo test --workspace` → **여전히 1162 passed** 확인
7. diff 리뷰: `git diff --stat` + 의심 파일 개별 확인
8. Policy 위배 점검: Appendix C triage matrix 대조 (auto-fix 결과가 의도와 다르면 rollback 후 메모)
9. 커밋 2건 분리
10. 남은 warning 크레이트별 수치 기록 → Phase C 착수 시 참조

---

## 성공 기준

- `cargo test --workspace` 회귀 0 (1162 tests 유지)
- `cargo clippy --workspace --all-targets` warning count 이 baseline 대비 최소 200 이상 감소
- Policy 위배 변경 0 (또는 rollback 완료)
- 남은 warning 크레이트별 집계표 세션 로그 / my_state 에 기록

---

## 리스크

- auto-fix 가 semantic 변경을 일으킬 가능성 — `manual_let_else`, `single_match_else` 등은 의도적으로 보수적으로 처리 필요. `--fix` 가 변환한 결과가 원본과 등가인지 git diff 로 반드시 개별 확인.
- `doc_markdown` 의 백틱 추가가 doc 내부에 의도한 plain text (예: 사람 이름, URL) 를 망가뜨릴 수 있음 — diff 확인.

---

## 참조

- TASK-123A: Policy & Convention (Appendix C)
- `coding_convention.md` Appendix C (Lint Triage Matrix)
