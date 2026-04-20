# TASK-123H: Clippy Drift Cleanup — Phase H (Final Verification + CI Gate Strengthening)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-123H |
| 시리즈 | TASK-123A ~ TASK-123H (최종) |
| 관련 Milestone | MS-004 (Infra/Quality) |
| 담당 | Forge + Sage (검증) |
| 상태 | Planned |
| 의존 | TASK-123A ~ TASK-123G (전부 완료) |
| 세션 | (미착수) |

---

## 의도

전체 정리 완료 후 **workspace 전체 0 warnings 기준선 확정** + **CI 에서 -D warnings 로 regression 방지 gate 수립**.

### 범위

1. **최종 검증**:
   - `cargo clippy --workspace --all-targets` **0 warnings, 0 errors**
   - `cargo test --workspace` 전 테스트 pass (1162 + 이 시리즈에서 증감 반영)
   - `cargo fmt --all -- --check` clean
   - `cargo build --workspace --release` clean
2. **CI 강화**:
   - `.github/workflows/ci.yml` 의 clippy 단계에 `-D warnings` (또는 `--deny warnings`) 추가 검토
   - 3-OS matrix 모두에서 strict mode 통과 확인
   - 기존 "0 errors" 체크를 "0 warnings" 로 승격
3. **문서 정합성**:
   - `coding_convention.md` Appendix C 에 "Verified — workspace clean at <commit-hash>" pin
   - `project_state.md` 활성 Task 제거
   - `MS-004` milestone 에 Infra/Quality 완료 표시
4. **메모리 업데이트**:
   - `project_probe_init.md` 에 "pedantic drift cleanup 완료" 기록
   - `feedback_review_findings_pattern.md` 와 유사한 "lint drift 시리즈 처리 패턴" memory 추가 검토 (재사용 가능성 — 다음 rustc/clippy 업그레이드 시 동일 패턴)

### 범위 외

- 별도 의존성 업그레이드
- 전체 rustc 버전 업그레이드 (별도 TASK)

---

## 성공 기준

- 위 "최종 검증" 4항목 전부 pass
- CI `-D warnings` 도입 후 3-OS matrix 전부 green
- Human Review 승인 (TASK 시리즈 close-out)

---

## 리스크

- `-D warnings` 도입 후 다음 clippy 업그레이드에서 CI 가 갑자기 fail → 대응: upgrade TASK 를 별도 등록 (예: `TASK-clippy-drift-1.95` 패턴 재사용). Appendix C 가 재사용 기반이므로 policy 재확정은 불필요.

---

## 참조

- TASK-123A (Appendix C 기준)
- 이전 phase 들의 세션 로그
- `.github/workflows/ci.yml`
