# TASK-123E: Clippy Drift Cleanup — Phase E (probe-localization-reflector + probe-perception-traversal-grid)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-123E |
| 시리즈 | TASK-123A ~ TASK-123H |
| 관련 Milestone | MS-004 (Infra/Quality) |
| 담당 | Forge |
| 상태 | **Done** |
| 의존 | TASK-123A (Policy), TASK-123B (auto-fix pass), TASK-123C/D (triage 인사이트) |
| 세션 | session_2026-04-20_006 (#043) |

---

## 의도

plugins 카테고리의 2 크레이트 (localization, perception) 의 남은 pedantic warning 을 Policy 기준으로 해결.

- `plugins/localizations/probe-localization-reflector`
- `plugins/perceptions/probe-perception-traversal-grid`

### 범위

- 해당 2 크레이트의 lib + tests
- plugins/ 하위의 다른 크레이트는 Phase G 에서 처리

### 범위 외

- 다른 plugin 카테고리 (navigations → Phase F)
- 알고리즘 변경 (SVD / 인플레이션 커널 구현 변경 등)

---

## 성공 기준 (충족 확인)

- ✅ `cargo clippy -p probe-localization-reflector --all-targets` 0 warnings
- ✅ `cargo clippy -p probe-perception-traversal-grid --all-targets` 0 warnings
- ✅ `cargo test --workspace` 회귀 0 (1162 passed / 0 failed / 2 ignored, baseline 동일)
- ✅ 모든 `#[allow]` 에 rationale 주석 존재 (Appendix C.2 의 5원칙 준수)
- ✅ SAFETY 주석 형식 일관성 (cast_*) — Appendix C.3 템플릿

---

## 실행 결과 (세션 #043)

### Baseline Pin

`cargo clippy -p probe-localization-reflector -p probe-perception-traversal-grid --all-targets`:

| 크레이트 | lib | test 전용 | 합계 |
|----------|-----|-----------|------|
| probe-perception-traversal-grid | 25 | 0 | 25 |
| probe-localization-reflector | 13 | 5 | 18 |
| **합계** | 38 | 5 | **43** |

(TASK-123B 집계 42 = localization 17 기준이었음. 실측 localization 18 로 +1 — 테스트 중복 집계 보정)

### Lint 분포

**probe-perception-traversal-grid (25)**:

| Lint | 건수 | 위치 |
|------|------|------|
| `cast_possible_wrap` (usize → isize) | 5 | lib.rs (InflationLayer build_kernel/apply) |
| `cast_possible_truncation` (f64 → usize) | 4 | lib.rs compute_window_meta × 3, InflationLayer::new |
| `cast_sign_loss` (f64 → usize) | 4 | 위 4건과 동일 위치 (double lint) |
| `cast_sign_loss` (isize → usize) | 3 | build_kernel 1건 + apply 2건 |
| `cast_precision_loss` (usize → f64) | 2 | center (width/height) |
| `cast_precision_loss` (isize → f64) | 2 | build_kernel (dx/dy) |
| `similar_names` | 2 | polygon_grid_bounds (min_wx/min_wy/max_wx/max_wy 페어) |
| `missing_fields_in_debug` | 1 | `impl Debug for TraversalGrid` (cells 필드 생략) |
| `cast_possible_truncation` (f64 → u8) | 1 | cost_at_distance (decay) |
| `cast_sign_loss` (f64 → u8) | 1 | 위와 동일 위치 |

**probe-localization-reflector (18)**:

| Lint | 건수 | 위치 |
|------|------|------|
| `cast_precision_loss` (usize → f64) | 6 | pose_solver(n), reflector(residuals, n, test), reflector_detector(count, i, test) |
| `similar_names` | 4 | pose_solver (cx_d/cy_d + cx_l/cy_l), reflector_detector (wx_sum/wy_sum), reflector_matcher (d_ik/d_jk) |
| `manual_let_else` | 2 | reflector.rs:97 (scan extract), reflector_matcher.rs:79 (dist_hash.get) |
| `cast_possible_truncation` (usize → u32) | 2 | reflector_detector.rs:40 (hit_count) × lib+test |
| `cast_possible_truncation` (f64 → i64) | 2 | reflector_matcher.rs (55, 74 — distance-hash key) |
| `cast_possible_truncation` (f64 → usize) | 1 | reflector.rs (scan_with_reflectors_at test) |
| `cast_sign_loss` (f64 → usize) | 1 | 위와 동일 위치 |

### Triage & 적용

| 파일 | lint | 대응 | 이유 |
|------|------|------|------|
| `perception-traversal-grid/lib.rs` Debug impl | `missing_fields_in_debug` | `#[allow]` on impl + RATIONALE | `cells: Vec<u8>` 최대 10^5 bytes, 덤프 시 로그 오염 |
| `perception-traversal-grid/lib.rs` `center` | `cast_precision_loss` (usize→f64) × 2 | fn-level `#[allow]` + SAFETY | grid size ≤ 10^6, f64 mantissa 내 |
| `perception-traversal-grid/lib.rs` `compute_window_meta` | `cast_possible_truncation` + `cast_sign_loss` × 3 | fn-level `#[allow]` + SAFETY | `.ceil()` on 비음수 meter-scale, ≤ 10^5 cells |
| `perception-traversal-grid/lib.rs` `InflationLayer::new` | 2 lints | fn-level `#[allow]` + SAFETY | inflation_radius/resolution 비음수 |
| `perception-traversal-grid/lib.rs` `build_kernel` | `cast_possible_wrap` + `cast_sign_loss` + `cast_precision_loss` | fn-level `#[allow]` + SAFETY | `cell_radius ≤ 10^3`, isize/f64 안전 |
| `perception-traversal-grid/lib.rs` `InflationLayer::apply` | `cast_possible_wrap` + `cast_sign_loss` × 6 | fn-level `#[allow]` + SAFETY | grid 왕복 + 명시적 `gx>=0 && gy>=0` 가드 |
| `perception-traversal-grid/lib.rs` `cost_at_distance` | `cast_possible_truncation` + `cast_sign_loss` | fn-level `#[allow]` + SAFETY | `decay ∈ (0,1]`, 252*decay ∈ (0,252] |
| `perception-traversal-grid/lib.rs` `polygon_grid_bounds` | `similar_names` × 2 | fn-level `#[allow]` + RATIONALE | AABB 관례 (`w` = world prefix) |
| `localization-reflector/pose_solver.rs` `solve_pose` | `similar_names` × 2 + `cast_precision_loss` | fn-level `#[allow]` + RATIONALE | 2D Procrustes 중심점 관례 (`_d`/`_l` suffix) |
| `localization-reflector/reflector.rs` scan extract | `manual_let_else` | **실제 fix** (let-else 변환) | semantic 등가, 표현 개선 |
| `localization-reflector/reflector.rs` rms 계산 | `cast_precision_loss` | line-level `#[allow]` + SAFETY | residual count ≡ matches.len() < 100 |
| `localization-reflector/reflector.rs` `scan_with_reflectors_at` test | 3 lints | fn-level `#[allow]` + SAFETY | test fixture, n=360 constant |
| `localization-reflector/reflector_detector.rs` `detect_reflectors` | `cast_possible_truncation` | fn-level `#[allow]` + SAFETY | hit_count (group size) < 10^4 |
| `localization-reflector/reflector_detector.rs` `compute_center` | `similar_names` + `cast_precision_loss` × 2 | fn-level `#[allow]` + RATIONALE | weighted sum 관례 (`wx_sum`/`wy_sum`) |
| `localization-reflector/reflector_detector.rs` `make_scan` test | `cast_precision_loss` | fn-level `#[allow]` + SAFETY | test fixture, small constant n |
| `localization-reflector/reflector_matcher.rs` `match_by_triangle` | `similar_names` + `cast_possible_truncation` × 2 | fn-level `#[allow]` + RATIONALE | 삼각 거리 관례 (`d_ik`/`d_jk`) + 거리 해시 key |
| `localization-reflector/reflector_matcher.rs` dist_hash lookup | `manual_let_else` | **실제 fix** (let-else 변환) | semantic 등가 |

### 실제 fix 항목 (#[allow] 미사용)

- `reflector.rs:97` — `if let Some(ScanData::Scan2D(s)) = &input.scan { s } else { ...; return; };` → `let Some(ScanData::Scan2D(scan)) = &input.scan else { ...; return; };` (let-else 패턴)
- `reflector_matcher.rs:79` — `match dist_hash.get(&key) { Some(v) => v, None => continue, };` → `let Some(candidates) = dist_hash.get(&key) else { continue };`

두 건 모두 TASK-123B auto-fix 에서 semantic-touching 으로 간주되어 제외되었으나, Phase B 의 mppi.rs 선례 (동일 패턴 수동 변환 + 회귀 0 검증) 와 동일 구조로 안전하게 적용 가능.

### approx 크레이트 도입 3차 연기

Phase E 에는 **`float_cmp` 가 0건**. Phase C/D 의 "bit-exact sentinel vs. tolerance" 분기 판단 자체가 필요 없음. Appendix C.3 상 `approx` 도입은 Phase F/G 로 재이월.

(Phase C·D·E 세 차례 연기 → 패턴 상 production 코드는 sentinel 반환 위주, tolerance-필요 비교는 거의 test 코드에 존재. `approx` 필요성은 Phase F (navigation) 또는 Phase G (tests + 소형 크레이트) 에서 재평가.)

### 변경 규모

`git diff --stat -- plugins/`:

```
plugins/localizations/probe-localization-reflector/src/pose_solver.rs      |  ~11 +
plugins/localizations/probe-localization-reflector/src/reflector.rs        |  ~15 +/-
plugins/localizations/probe-localization-reflector/src/reflector_detector.rs | ~20 +
plugins/localizations/probe-localization-reflector/src/reflector_matcher.rs |  ~15 +/-
plugins/perceptions/probe-perception-traversal-grid/src/lib.rs              |  ~50 +
```

(최종 커밋 시 `git diff --stat` 로 확정)

### 검증

- `cargo clippy -p probe-perception-traversal-grid --all-targets` → **0 warnings** ✓
- `cargo clippy -p probe-localization-reflector --all-targets` → **0 warnings** ✓
- `cargo test -p probe-perception-traversal-grid` → 26/0 passed ✓
- `cargo test -p probe-localization-reflector` → 23/0 passed ✓
- `cargo test --workspace` → **1162 passed / 0 failed / 2 ignored** (baseline 동일) ✓
- `cargo clippy --workspace --all-targets` 잔여: perception + localization 0 확인, Phase F/G 대상 = navigation 40 / runtime 45 / tests 9 / vda5050 8 / adapter 5 / adapter-sim 5 / event 2 = **114 warnings** (이전 157 대비 -43)

---

## 관측 (Phase E 특이점)

1. **`float_cmp` 0건** — Phase C/D 의 주력 lint 가 Phase E 에는 등장하지 않음. 반사판 알고리즘은 `.abs() < TOL` 패턴으로 이미 표현되어 있어 clippy 가 `float_cmp` 를 트리거하지 않음 (production 코드). test 에서도 `.abs() < TOL` 사용.
2. **`manual_let_else` 실제 fix 적용** — semantic-touching 이라 TASK-123B auto-fix 에서 제외되었으나, Phase B 의 mppi.rs 선례와 동일 안전성. 2건 모두 변환 (표현 개선, 코드 품질 향상).
3. **`missing_fields_in_debug`** — Phase E 에 신규 등장. `TraversalGrid::cells: Vec<u8>` (최대 10^5 bytes) 의 의도적 생략. impl-level `#[allow]` 로 처리. `finish_non_exhaustive()` 대안도 고려되었으나 diagnostic UX 변화 최소화를 위해 `.finish()` 유지.
4. **`cast_possible_wrap`** — Phase D 미등장 lint. grid 좌표 `usize ↔ isize` 왕복에 집중 발생. Appendix C.3 SAFETY 패턴 자연 확장 (grid size ≤ 10^5 cells bound).
5. **`similar_names` 도메인 확장** — Phase C 의 Euler `sinr_cosp/siny_cosp` 패턴과 동일 논리 확장: AABB 관례 (`min_wx/max_wx`), Procrustes 중심점 (`cx_d/cx_l`), weighted sum (`wx_sum/wy_sum`), 삼각 거리 (`d_ik/d_jk`). 전부 fn-level `#[allow]` + RATIONALE.

---

## 리스크 (회고)

- 2건의 실제 fix (`manual_let_else` 변환) 는 semantic 등가 검증을 `cargo test` 회귀 0 으로 확인. Phase B 의 mppi.rs 선례와 동일 패턴이라 재검증 코스트 최소.
- `missing_fields_in_debug` 처리에서 Debug output 포맷은 무변경 (필드 추가 X). 이 Debug 에 의존하는 로그 파서가 있다면 영향 없음.
- `InflationLayer::apply` 의 fn-level `#[allow(cast_possible_wrap, cast_sign_loss)]` 는 함수 내 6건을 일괄 커버. 향후 apply 에 새로운 cast 가 추가될 경우 SAFETY 주석 갱신 필요.

---

## 참조

- TASK-123A (Appendix C Lint Triage Matrix)
- TASK-123B (auto-fix 후 잔여 집계)
- TASK-123C (Phase C 인사이트 — `float_cmp` bit-exact sentinel 패턴)
- TASK-123D (Phase D 확장 — 5 sentinel 패턴 + quadsteer FK `similar_names`)
- `knowledge_base.md` 인사이트 #5 (float_cmp triage)
- session_2026-04-20_006 (실행 세션 로그)
